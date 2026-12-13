use std::collections::HashSet;
use std::sync::{Arc, Mutex, RwLock};
use zime_core::{stable_hash_bytes, ContextIndex, EmojiMapper, ZimeEngine};

/// Platform-agnostic page/UI element emitted by a frontend context capturer (Windows UIA,
/// macOS AXUIElement, Linux AT-SPI, etc.).
#[derive(Debug, Clone)]
pub struct PageElement {
    /// Stable element identifier / path hash from the platform accessibility tree.
    pub id: u64,
    /// Visible element text.
    pub text: String,
    /// True for window chrome / toolbar / navigation items (indexed in page text, not promoted as hotwords).
    pub is_chrome: bool,
}

/// Summary of an incremental page context ingestion batch.
#[derive(Debug, Clone, Default)]
pub struct IncrementalIngestReport {
    pub skipped_prefix: usize,
    pub skipped_seen: usize,
    pub ingested_elements: usize,
    pub total_seen: usize,
}

#[derive(Default)]
struct IncrementalState {
    scope_key: u64,
    /// Ordered fingerprints of already-parsed elements for O(1) leading-prefix skipping.
    parsed_prefix: Vec<u64>,
    /// Set of all element fingerprints ingested in the current scope.
    seen_keys: HashSet<u64>,
    /// Active hotwords snapshot (for Settings UI display).
    hotwords: Vec<String>,
    /// Owned mutable working index cloned/swapped into the lock-free `RwLock<Arc<ContextIndex>>`.
    working_index: ContextIndex,
}

const MAX_SEEN_KEYS: usize = 16_384;
const MAX_HOTWORDS_RETAINED: usize = 360;
const MAX_PAGE_EXCERPT_CHARS: usize = 180;

fn is_page_chrome_noise(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "restore"
            | "minimize"
            | "maximize"
            | "close"
            | "system"
            | "back"
            | "forward"
            | "reload"
            | "refresh"
            | "new tab"
            | "search"
            | "settings"
            | "menu"
            | "more"
            | "extensions"
            | "downloads"
            | "bookmarks"
            | "history"
            | "chrome legacy window"
            | "address and search bar"
            | "minimize ribbon"
    ) {
        return true;
    }
    if matches!(
        s,
        "最小化"
            | "最大化"
            | "还原"
            | "关闭"
            | "后退"
            | "前进"
            | "刷新"
            | "重新加载"
            | "新标签页"
            | "地址和搜索栏"
            | "同时转发到我的动态"
            | "转发到我的动态"
            | "按热度排序"
            | "按时间排序"
            | "展开更多回复"
            | "查看更多回复"
            | "刚刚"
    ) {
        return true;
    }
    // Filter relative timestamps like "8小时前", "12分钟前", "3天前", "2026-12-13"
    if (s.ends_with("小时前") || s.ends_with("分钟前") || s.ends_with("秒前") || s.ends_with("天前"))
        && s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
    {
        return true;
    }
    false
}

fn append_excerpt(buf: &mut String, text: &str) {
    let trimmed = text.trim();
    if trimmed.chars().count() < 4 || is_page_chrome_noise(trimmed) {
        return;
    }
    // Skip pure ASCII single-word UI labels when they are very short (e.g. "File", "Edit", "View")
    if trimmed.is_ascii() && !trimmed.contains(' ') && trimmed.len() <= 10 {
        return;
    }
    if !buf.is_empty() {
        buf.push(' ');
    }
    buf.push_str(trimmed);
    // Keep a sliding tail window of the latest visible body text (e.g. recent chat/document
    // messages at the bottom of the viewport) rather than freezing on top-of-tree chrome.
    let total_chars = buf.chars().count();
    if total_chars > MAX_PAGE_EXCERPT_CHARS {
        let drop_chars = total_chars - MAX_PAGE_EXCERPT_CHARS;
        if let Some((byte_idx, _)) = buf.char_indices().nth(drop_chars) {
            buf.drain(..byte_idx);
        }
    }
}

/// Thread-safe incremental page context manager.
///
/// Key guarantees:
/// 1. Leading identical elements (`parsed_prefix`) and previously parsed elements (`seen_keys`)
///    are skipped directly without re-parsing.
/// 2. Incremental parsing runs on `IncrementalState` using a read-only `Arc<ZimeEngine>` — NEVER
///    blocking the foreground typing lock!
/// 3. Typing reads only an `Arc<ContextIndex>` snapshot from a fast `RwLock`.
pub struct ContextManager {
    state: Mutex<IncrementalState>,
    published: RwLock<Arc<ContextIndex>>,
    emoji: RwLock<Option<Arc<EmojiMapper>>>,
    page_excerpt: RwLock<String>,
}

impl Default for ContextManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ContextManager {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(IncrementalState::default()),
            published: RwLock::new(Arc::new(ContextIndex::default())),
            emoji: RwLock::new(None),
            page_excerpt: RwLock::new(String::new()),
        }
    }

    /// Lock-free snapshot of the recent non-chrome page text excerpt for Phase 3 AI `<PAGE>`.
    pub fn page_excerpt_snapshot(&self) -> String {
        self.page_excerpt
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Update the shared read-only `EmojiMapper` used for reverse-indexing emoji/symbol phrases
    /// (e.g. `斗⬆️`, `big🥚`) during context ingestion.
    pub fn set_emoji_mapper(&self, emoji: Option<Arc<EmojiMapper>>) {
        if let Ok(mut g) = self.emoji.write() {
            *g = emoji;
        }
    }

    fn emoji_snapshot(&self) -> Option<Arc<EmojiMapper>> {
        self.emoji.read().ok().and_then(|g| g.clone())
    }

    /// Lock-free / read-lock snapshot of the current compiled `ContextIndex` for decoding.
    pub fn snapshot(&self) -> Arc<ContextIndex> {
        self.published
            .read()
            .map(|g| Arc::clone(&g))
            .unwrap_or_else(|_| Arc::new(ContextIndex::default()))
    }

    pub fn hotwords_snapshot(&self) -> Vec<String> {
        self.state
            .lock()
            .map(|st| st.hotwords.clone())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.scope_key = 0;
            st.parsed_prefix.clear();
            st.seen_keys.clear();
            st.hotwords.clear();
            st.working_index.clear();
        }
        if let Ok(mut pub_idx) = self.published.write() {
            *pub_idx = Arc::new(ContextIndex::default());
        }
        if let Ok(mut ex) = self.page_excerpt.write() {
            ex.clear();
        }
    }

    /// Replace the entire page context from raw text + hotwords (e.g. manual sandbox/settings test
    /// or full window switch).
    pub fn set_full(
        &self,
        scope_key: u64,
        page_text: &str,
        hotwords: &[String],
        engine: &ZimeEngine,
    ) {
        let emoji_snap = self.emoji_snapshot();
        let built = ContextIndex::build_with_emoji(
            page_text,
            hotwords,
            engine.lexicon(),
            emoji_snap.as_deref(),
            &engine.config().context,
        );
        if let Ok(mut st) = self.state.lock() {
            st.scope_key = scope_key;
            st.parsed_prefix.clear();
            st.seen_keys.clear();
            st.hotwords = hotwords
                .iter()
                .take(MAX_HOTWORDS_RETAINED)
                .cloned()
                .collect();
            st.working_index = built.clone();
        }
        if let Ok(mut pub_idx) = self.published.write() {
            *pub_idx = Arc::new(built);
        }
        if let Ok(mut ex) = self.page_excerpt.write() {
            ex.clear();
            append_excerpt(&mut ex, page_text);
        }
    }

    /// Incrementally ingest page elements for `scope_key`:
    /// - If `replace == true` or `scope_key` changed, starts fresh.
    /// - Otherwise skips leading identical elements (`parsed_prefix`) AND any previously seen
    ///   element (`seen_keys`), parses ONLY the unseen delta into `ContextIndex::ingest_incremental`,
    ///   and publishes the updated `Arc<ContextIndex>`.
    pub fn ingest_page_elements(
        &self,
        scope_key: u64,
        elements: &[PageElement],
        extra_hotwords: &[String],
        replace: bool,
        engine: &ZimeEngine,
    ) -> IncrementalIngestReport {
        if !engine.config().context.enabled {
            return IncrementalIngestReport::default();
        }

        let Ok(mut st) = self.state.lock() else {
            return IncrementalIngestReport::default();
        };

        let reset = replace || st.scope_key != scope_key || st.seen_keys.len() > MAX_SEEN_KEYS;
        if reset {
            st.scope_key = scope_key;
            st.parsed_prefix.clear();
            st.seen_keys.clear();
            st.hotwords.clear();
            st.working_index = ContextIndex::new_for_lexicon(engine.lexicon());
            if let Ok(mut ex) = self.page_excerpt.write() {
                ex.clear();
            }
        }

        // Compute deterministic fingerprint for each incoming element
        let fingerprints: Vec<u64> = elements.iter().map(element_fingerprint).collect();

        // 1. Fast leading-prefix skip: jump straight past unchanged prefix elements
        let mut start_idx = 0usize;
        if !reset && !st.parsed_prefix.is_empty() {
            let max_prefix = st.parsed_prefix.len().min(fingerprints.len());
            while start_idx < max_prefix && st.parsed_prefix[start_idx] == fingerprints[start_idx] {
                start_idx += 1;
            }
        }

        let mut report = IncrementalIngestReport {
            skipped_prefix: start_idx,
            skipped_seen: 0,
            ingested_elements: 0,
            total_seen: st.seen_keys.len(),
        };

        // 2. Collect only unseen elements from `start_idx..`
        let mut new_text = String::new();
        let mut new_hotwords: Vec<String> = Vec::new();
        for idx in start_idx..elements.len() {
            let fp = fingerprints[idx];
            if !st.seen_keys.insert(fp) {
                report.skipped_seen += 1;
                continue;
            }
            if st.parsed_prefix.len() < MAX_SEEN_KEYS {
                st.parsed_prefix.push(fp);
            }
            let el = &elements[idx];
            let trimmed = el.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !new_text.is_empty() {
                new_text.push('\n');
            }
            new_text.push_str(trimmed);
            if !el.is_chrome && trimmed.chars().count() <= 48 {
                new_hotwords.push(trimmed.to_string());
            }
            if !el.is_chrome {
                if let Ok(mut ex) = self.page_excerpt.write() {
                    append_excerpt(&mut ex, trimmed);
                }
            }
            report.ingested_elements += 1;
        }

        // Also ingest any explicit extra hotwords (e.g. extracted from document text or window titles)
        for hw in extra_hotwords {
            let trimmed = hw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let fp = stable_hash_bytes(format!("hw:{}", trimmed).as_bytes());
            if st.seen_keys.insert(fp) {
                new_hotwords.push(trimmed.to_string());
            }
        }

        report.total_seen = st.seen_keys.len();

        if new_text.is_empty() && new_hotwords.is_empty() {
            if reset {
                if let Ok(mut pub_idx) = self.published.write() {
                    *pub_idx = Arc::new(st.working_index.clone());
                }
            }
            return report;
        }

        // Retain recent hotwords for Settings UI inspection
        for hw in &new_hotwords {
            if st.hotwords.len() < MAX_HOTWORDS_RETAINED && !st.hotwords.iter().any(|x| x == hw) {
                st.hotwords.push(hw.clone());
            }
        }

        // 3. Incrementally update ContextIndex ONLY with the new delta!
        let emoji_snap = self.emoji_snapshot();
        st.working_index.ingest_incremental_with_emoji(
            &new_text,
            &new_hotwords,
            engine.lexicon(),
            emoji_snap.as_deref(),
            &engine.config().context,
        );
        let next_arc = Arc::new(st.working_index.clone());
        drop(st);

        if let Ok(mut pub_idx) = self.published.write() {
            *pub_idx = next_arc;
        }
        report
    }
}

fn element_fingerprint(el: &PageElement) -> u64 {
    let mut buf = Vec::with_capacity(el.text.len() + 10);
    buf.extend_from_slice(&el.id.to_le_bytes());
    buf.push(u8::from(el.is_chrome));
    buf.extend_from_slice(el.text.as_bytes());
    stable_hash_bytes(&buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zime_core::{EngineConfig, Lexicon, TrigramLM};

    #[test]
    fn test_incremental_prefix_skip_and_delta_ingest() {
        let lex = Lexicon::load_from_str("你\tni\t5000\n好\thao\t5000\n", "hello\t5000\n");
        let engine = ZimeEngine::new(EngineConfig::default(), lex, TrigramLM::new(), None);
        let mgr = ContextManager::new();

        let batch1 = vec![
            PageElement {
                id: 1,
                text: "NeonEngine".to_string(),
                is_chrome: false,
            },
            PageElement {
                id: 2,
                text: "ZimeRuntime".to_string(),
                is_chrome: false,
            },
        ];
        let r1 = mgr.ingest_page_elements(100, &batch1, &[], false, &engine);
        assert_eq!(r1.skipped_prefix, 0);
        assert_eq!(r1.ingested_elements, 2);

        // Second scan has the exact same first 2 elements + 1 new element at the end
        let batch2 = vec![
            batch1[0].clone(),
            batch1[1].clone(),
            PageElement {
                id: 3,
                text: "IncrementalContext".to_string(),
                is_chrome: false,
            },
        ];
        let r2 = mgr.ingest_page_elements(100, &batch2, &[], false, &engine);
        assert_eq!(r2.skipped_prefix, 2);
        assert_eq!(r2.ingested_elements, 1);

        let snap = mgr.snapshot();
        assert!(snap.en_boost.contains_key("neonengine"));
        assert!(snap.en_boost.contains_key("incrementalcontext"));
    }
}
