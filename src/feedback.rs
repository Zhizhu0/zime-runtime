//! Unified commit feedback & retype tracking for `zime-runtime`.
//!
//! Solves two real-world typing feedback gaps cleanly in memory (zero pollution of `zime-core`):
//! 1. **Delayed Commit Learning (`PendingCommit` buffer)**: commits wait briefly in memory before
//!    updating `UserProfile` (`unigrams`/`bigrams`/`trigrams`/`code_prefs`/`zh_words`/
//!    `en_words`/`custom_phrases`) and before applying `demote_rejected_top1`. If the user
//!    immediately hits `Backspace` and deletes a mistaken commit, it is dropped cleanly before
//!    ever contaminating the dictionary.
//! 2. **Aborted & Post-Commit Retype Tracking (`AbortedAttempt`)**: captures both:
//!    - long compositions aborted via `Backspace`/`Escape` and retyped as shorter chunks
//!      (`retype_stitched`),
//!    - mistaken commits deleted immediately and retyped with the same keys (`post_commit_retype`),
//!    - physical neighbor / single-edit typos retyped cleanly (`typo_neighbor_retype`, e.g.
//!      `nohx` -> `nihc` for `你好`), strictly logged to `hard_examples.jsonl` and **never**
//!      added to `UserProfile.code_prefs`.
//!    Far-key multi-error recall slips (e.g. `jpcu` vs `jqco` for `纠错`) are intentionally
//!    excluded from `hard_examples.jsonl` so they never push the engine toward over-correction.

use std::collections::VecDeque;
use std::time::{Duration, Instant};
use zime_core::{KeyboardLayout, SegmentDetail};

/// How long a committed chunk waits in memory before flushing into `UserProfile`.
pub const PENDING_COMMIT_TTL: Duration = Duration::from_secs(12);
/// Maximum number of buffered pending commits before oldest ones auto-flush.
pub const PENDING_COMMIT_MAX_ITEMS: usize = 6;
/// Maximum total buffered characters before oldest pending commits auto-flush.
pub const PENDING_COMMIT_MAX_CHARS: usize = 32;
/// How long an aborted/deleted attempt stays alive waiting for the user's retype.
pub const ABORT_TTL: Duration = Duration::from_secs(20);
/// Physical neighbor radius in normalized keyboard key units (matches `zime-core/src/typo.rs`).
pub const NEIGHBOR_KEY_RADIUS: f64 = 1.32;

/// Immutable candidate snapshot captured right before commit or composition abort.
#[derive(Debug, Clone)]
pub struct HardExampleSnapshot {
    pub page: String,
    pub left: String,
    pub right: String,
    pub keys: String,
    pub compressed_candidates: String,
    pub top1: String,
    pub ai_suggestion: String,
    pub ai_shown: bool,
    pub ai_margin: Option<f64>,
}

/// A recent commit held briefly in memory so immediate `Backspace` cancels dictionary learning.
#[derive(Debug, Clone)]
pub struct PendingCommit {
    pub orig_text: String,
    pub remaining_chars: usize,
    pub orig_chars: usize,
    pub raw_keys: String,
    pub segments: Vec<SegmentDetail>,
    pub left_context: String,
    pub from_partial_selection: bool,
    pub rejected_top1s: Vec<(String, String)>,
    pub is_ai_completion: bool,
    pub snapshot: Option<HardExampleSnapshot>,
    pub created_at: Instant,
    pub now_ts: u64,
}

/// Verified learning payload popped from the pending buffer when safe to persist into `UserProfile`.
#[derive(Debug, Clone)]
pub struct ReadyCommit {
    pub segments: Vec<SegmentDetail>,
    pub left_context: String,
    pub from_partial_selection: bool,
    pub rejected_top1s: Vec<(String, String)>,
    pub is_ai_completion: bool,
    pub now_ts: u64,
}

/// Classification of an aligned aborted/deleted attempt followed by a retype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetypeKind {
    /// Same keys (or near-identical split) retyped across 2+ shorter commits (e.g. long sentence split).
    RetypeStitched,
    /// Post-commit deletion followed by retype with the same keys yielding a different target text.
    PostCommitRetype,
    /// Physical neighbor substitutions (e.g. `nohx` -> `nihc`) or single-edit typo retyped cleanly.
    TypoNeighborRetype,
}

impl RetypeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RetypeKind::RetypeStitched => "retype_stitched",
            RetypeKind::PostCommitRetype => "post_commit_retype",
            RetypeKind::TypoNeighborRetype => "typo_neighbor_retype",
        }
    }
}

/// Resolved feedback event emitted when a retype matches a recent abort/deletion.
#[derive(Debug, Clone)]
pub struct ResolvedRetype {
    pub kind: RetypeKind,
    pub snapshot: HardExampleSnapshot,
    pub aborted_keys: String,
    pub retyped_keys: String,
    pub target: String,
    /// When the user deleted an already-committed word and immediately retyped a different word
    /// with the same keys, demote that deleted word so stale dirty entries stop hijacking rank #1.
    pub demote_deleted_word: Option<(String, String)>,
}

/// Reasons a retype candidate was discarded (useful for lightweight debug logging).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetypeSkipReason {
    SameTargetNoError,
    FarKeyMultiError,
    Unrelated,
}

#[derive(Debug, Clone)]
struct AbortedAttempt {
    snapshot: HardExampleSnapshot,
    keys: String,
    deleted_text: Option<String>,
    aborted_at: Instant,
    retyped_keys: String,
    retyped_target: String,
    commit_count: usize,
}

/// Result of feeding one subsequent commit into the active `AbortedAttempt`.
#[derive(Debug, Clone)]
pub enum RetypeResolution {
    Matched(ResolvedRetype),
    Skipped {
        reason: RetypeSkipReason,
        aborted_keys: String,
        retyped_keys: String,
        target: String,
    },
}

/// Effect of an idle `Backspace` on the speculative `PendingCommit` buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackspaceOutcome {
    /// No pending commit was touched.
    None,
    /// Deleted one char from the trailing pending commit (tail segment may now be trimmed).
    Trimmed,
    /// Deleted the last remaining char of the trailing pending commit and removed it.
    DroppedEntry,
}

/// Coordinates delayed persistence / undoable `PendingCommit` tracking and aborted/deleted retype alignment.
#[derive(Debug, Default)]
pub struct CommitFeedbackTracker {
    pending: VecDeque<PendingCommit>,
    peak_comp_snap: Option<HardExampleSnapshot>,
    aborted: Option<AbortedAttempt>,
    had_tail_trim: bool,
}

impl CommitFeedbackTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Update the peak-length snapshot of the currently active composition.
    /// Kept across repeated `Backspace` presses so we still know the full abandoned keys
    /// when the composition finally shrinks to empty.
    pub fn observe_active_composition(&mut self, snap: HardExampleSnapshot) {
        if snap.keys.chars().count() < 2 {
            return;
        }
        let cur_len = self
            .peak_comp_snap
            .as_ref()
            .map(|s| s.keys.chars().count())
            .unwrap_or(0);
        if snap.keys.chars().count() >= cur_len {
            self.peak_comp_snap = Some(snap);
        }
    }

    /// Clear peak composition snapshot without recording an abort (e.g. normal commit completed).
    pub fn clear_peak_comp(&mut self) {
        self.peak_comp_snap = None;
    }

    /// Promote the peak active composition snapshot into an `AbortedAttempt` (called when a
    /// composition is cancelled via `Escape` or backspaced all the way down to empty).
    pub fn record_comp_abort(&mut self, now: Instant) {
        if let Some(snap) = self.peak_comp_snap.take() {
            if snap.keys.chars().count() >= 2 {
                self.aborted = Some(AbortedAttempt {
                    keys: snap.keys.to_ascii_lowercase(),
                    snapshot: snap,
                    deleted_text: None,
                    aborted_at: now,
                    retyped_keys: String::new(),
                    retyped_target: String::new(),
                    commit_count: 0,
                });
            }
        }
    }

    /// Push a newly committed text chunk into the delayed learning buffer, returning any older
    /// entries that aged out or exceeded buffer capacity and are now safe to flush into `UserProfile`.
    /// Also feeds the commit into any active `AbortedAttempt` for retype alignment.
    #[allow(clippy::too_many_arguments)]
    pub fn push_commit(
        &mut self,
        entry: PendingCommit,
        layout: &KeyboardLayout,
        now: Instant,
    ) -> (Vec<ReadyCommit>, Option<RetypeResolution>) {
        self.peak_comp_snap = None;
        let retype_res = self.observe_retype_commit(&entry.raw_keys, &entry.orig_text, layout, now);
        self.pending.push_back(entry);
        let ready = self.drain_ready(now, false);
        (ready, retype_res)
    }

    /// Handle one idle `Backspace` (1 Unicode scalar deleted before the caret).
    /// Returns `true` if a buffered `PendingCommit` was fully deleted and promoted to `AbortedAttempt`.
    pub fn on_idle_backspace(&mut self, now: Instant) -> bool {
        self.on_idle_backspace_outcome(now) == BackspaceOutcome::DroppedEntry
    }

    /// Handle one idle `Backspace` and report whether the speculative pending buffer changed
    /// so `ZimeRuntime` can immediately roll back or trim the in-memory `UserProfile`.
    pub fn on_idle_backspace_outcome(&mut self, now: Instant) -> BackspaceOutcome {
        let Some(last) = self.pending.back_mut() else {
            return BackspaceOutcome::None;
        };
        if last.remaining_chars > 0 {
            last.remaining_chars -= 1;
        }
        if last.remaining_chars == 0 {
            let deleted = self.pending.pop_back().unwrap();
            self.had_tail_trim = true;
            if deleted.raw_keys.chars().count() >= 2 {
                let snap = deleted.snapshot.unwrap_or_else(|| HardExampleSnapshot {
                    page: String::new(),
                    left: deleted.left_context.clone(),
                    right: String::new(),
                    keys: deleted.raw_keys.clone(),
                    compressed_candidates: String::new(),
                    top1: deleted.orig_text.clone(),
                    ai_suggestion: String::new(),
                    ai_shown: false,
                    ai_margin: None,
                });
                self.aborted = Some(AbortedAttempt {
                    keys: deleted.raw_keys.to_ascii_lowercase(),
                    snapshot: snap,
                    deleted_text: Some(deleted.orig_text),
                    aborted_at: now,
                    retyped_keys: String::new(),
                    retyped_target: String::new(),
                    commit_count: 0,
                });
            }
            return BackspaceOutcome::DroppedEntry;
        }
        self.had_tail_trim = true;
        BackspaceOutcome::Trimmed
    }

    /// Return the speculative ready-commit preview for the most recently pushed pending entry.
    pub fn last_pending_ready_preview(&self) -> Option<ReadyCommit> {
        self.pending.back().cloned().and_then(trim_pending_to_ready)
    }

    /// Return trimmed ready-commit snapshots for all currently buffered `PendingCommit` entries
    /// in insertion order, used to materialize speculative in-memory learning immediately.
    pub fn pending_ready_preview(&self) -> Vec<ReadyCommit> {
        self.pending
            .iter()
            .cloned()
            .filter_map(trim_pending_to_ready)
            .collect()
    }

    /// True when no speculative `PendingCommit` entries are waiting in memory.
    pub fn is_pending_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// True if any pending commit was trimmed or dropped via `Backspace` since the last flush.
    pub fn had_tail_trim(&self) -> bool {
        self.had_tail_trim
    }

    /// Reset the tail-trim dirty marker after reconciling the confirmed baseline.
    pub fn clear_tail_trim_flag(&mut self) {
        self.had_tail_trim = false;
    }

    /// Flush entries that expired by TTL or pushed the queue past capacity limits.
    pub fn drain_ready(&mut self, now: Instant, force_all: bool) -> Vec<ReadyCommit> {
        let mut ready = Vec::new();
        while let Some(front) = self.pending.front() {
            let expired = now.duration_since(front.created_at) >= PENDING_COMMIT_TTL;
            let over_items = self.pending.len() > PENDING_COMMIT_MAX_ITEMS;
            let total_chars: usize = self.pending.iter().map(|e| e.remaining_chars).sum();
            let over_chars = total_chars > PENDING_COMMIT_MAX_CHARS && self.pending.len() > 1;
            if force_all || expired || over_items || over_chars {
                let entry = self.pending.pop_front().unwrap();
                if let Some(rc) = trim_pending_to_ready(entry) {
                    ready.push(rc);
                }
            } else {
                break;
            }
        }
        if force_all {
            self.aborted = None;
        } else if self
            .aborted
            .as_ref()
            .is_some_and(|a| now.duration_since(a.aborted_at) >= ABORT_TTL)
        {
            self.aborted = None;
        }
        ready
    }

    /// Finalize any pending `AbortedAttempt` on an explicit utterance boundary (e.g. `Enter` send).
    pub fn finalize_aborted(
        &mut self,
        layout: &KeyboardLayout,
        now: Instant,
    ) -> Option<RetypeResolution> {
        let attempt = self.aborted.take()?;
        if now.duration_since(attempt.aborted_at) >= ABORT_TTL || attempt.commit_count == 0 {
            return None;
        }
        Some(evaluate_attempt(attempt, layout))
    }

    /// Discard pending aborted state without emitting (e.g. context cleared).
    pub fn clear_aborted(&mut self) {
        self.aborted = None;
        self.peak_comp_snap = None;
    }

    /// Clear all pending delayed commits and aborted retype state (e.g. on profile switch).
    pub fn clear_all(&mut self) {
        self.pending.clear();
        self.aborted = None;
        self.peak_comp_snap = None;
        self.had_tail_trim = false;
    }

    #[cfg(test)]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    fn observe_retype_commit(
        &mut self,
        raw_keys: &str,
        committed_text: &str,
        layout: &KeyboardLayout,
        now: Instant,
    ) -> Option<RetypeResolution> {
        let mut attempt = self.aborted.take()?;
        if now.duration_since(attempt.aborted_at) >= ABORT_TTL {
            return None;
        }
        let clean_keys = raw_keys.trim().to_ascii_lowercase();
        if clean_keys.is_empty() || committed_text.is_empty() {
            self.aborted = Some(attempt);
            return None;
        }

        attempt.retyped_keys.push_str(&clean_keys);
        attempt.retyped_target.push_str(committed_text);
        attempt.commit_count += 1;

        let target_len = attempt.keys.len();
        let cur_len = attempt.retyped_keys.len();

        // Still accumulating shorter chunks of a longer aborted sentence?
        if cur_len < target_len {
            let prefix_len = cur_len.min(target_len);
            let dist = levenshtein_ascii(&attempt.keys[..prefix_len], &attempt.retyped_keys);
            let max_prefix_dist = (prefix_len / 2).clamp(1, 3);
            if dist <= max_prefix_dist {
                // Looks plausibly like the first chunk(s) of the aborted sentence — keep waiting.
                self.aborted = Some(attempt);
                return None;
            }
            // Diverged early -> unrelated topic change.
            return Some(RetypeResolution::Skipped {
                reason: RetypeSkipReason::Unrelated,
                aborted_keys: attempt.keys,
                retyped_keys: attempt.retyped_keys,
                target: attempt.retyped_target,
            });
        }

        Some(evaluate_attempt(attempt, layout))
    }
}

/// Drop trailing segments that were deleted by idle `Backspace` before flushing into `UserProfile`.
fn trim_pending_to_ready(mut entry: PendingCommit) -> Option<ReadyCommit> {
    if entry.remaining_chars == 0 || entry.segments.is_empty() {
        return None;
    }
    if entry.remaining_chars < entry.orig_chars {
        let mut keep = entry.remaining_chars;
        let mut kept_segs = Vec::with_capacity(entry.segments.len());
        for seg in entry.segments {
            let seg_len = seg.text.chars().count();
            if seg_len == 0 {
                continue;
            }
            if seg_len <= keep {
                keep -= seg_len;
                kept_segs.push(seg);
            } else {
                // User deleted into the middle of the trailing segment — drop the damaged tail segment.
                break;
            }
        }
        if kept_segs.is_empty() {
            return None;
        }
        entry.segments = kept_segs;
        // User edited the tail, so do not penalize the original top-1 candidate.
        entry.rejected_top1s.clear();
    }
    Some(ReadyCommit {
        segments: entry.segments,
        left_context: entry.left_context,
        from_partial_selection: entry.from_partial_selection,
        rejected_top1s: entry.rejected_top1s,
        is_ai_completion: entry.is_ai_completion,
        now_ts: entry.now_ts,
    })
}

fn evaluate_attempt(attempt: AbortedAttempt, layout: &KeyboardLayout) -> RetypeResolution {
    let a = attempt.keys.as_str();
    let b = attempt.retyped_keys.as_str();
    let target = attempt.retyped_target.clone();
    let deleted = attempt.deleted_text.as_deref();

    if a == b {
        if let Some(d) = deleted {
            if d == target {
                return RetypeResolution::Skipped {
                    reason: RetypeSkipReason::SameTargetNoError,
                    aborted_keys: attempt.keys,
                    retyped_keys: attempt.retyped_keys,
                    target,
                };
            }
            return RetypeResolution::Matched(ResolvedRetype {
                kind: RetypeKind::PostCommitRetype,
                snapshot: attempt.snapshot,
                aborted_keys: attempt.keys.clone(),
                retyped_keys: attempt.retyped_keys,
                target,
                demote_deleted_word: Some((attempt.keys, d.to_string())),
            });
        }
        if attempt.commit_count >= 2 {
            return RetypeResolution::Matched(ResolvedRetype {
                kind: RetypeKind::RetypeStitched,
                snapshot: attempt.snapshot,
                aborted_keys: attempt.keys,
                retyped_keys: attempt.retyped_keys,
                target,
                demote_deleted_word: None,
            });
        }
        return RetypeResolution::Skipped {
            reason: RetypeSkipReason::SameTargetNoError,
            aborted_keys: attempt.keys,
            retyped_keys: attempt.retyped_keys,
            target,
        };
    }

    // Keys differ: distinguish physical neighbor / single-edit typos (e.g. `nohx` -> `nihc`)
    // from far-key multi-error recall slips (e.g. `jpcu` -> `jqco`).
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    let dist = levenshtein_ascii(a, b);
    let max_len = a_bytes.len().max(b_bytes.len());

    if is_neighbor_or_single_typo(a_bytes, b_bytes, dist, layout) {
        return RetypeResolution::Matched(ResolvedRetype {
            kind: RetypeKind::TypoNeighborRetype,
            snapshot: attempt.snapshot,
            aborted_keys: attempt.keys,
            retyped_keys: attempt.retyped_keys,
            target,
            demote_deleted_word: None,
        });
    }

    let reason = if dist <= 2.max(max_len / 2) && a_bytes.len().abs_diff(b_bytes.len()) <= 1 {
        RetypeSkipReason::FarKeyMultiError
    } else {
        RetypeSkipReason::Unrelated
    };
    RetypeResolution::Skipped {
        reason,
        aborted_keys: attempt.keys,
        retyped_keys: attempt.retyped_keys,
        target,
    }
}

/// Returns true iff `(a, b)` is:
/// - a single-character edit (1 insertion/deletion/transposition/substitution) when `len >= 3`, OR
/// - same-length substitutions where **every** mismatched pair is physically adjacent on `layout`
///   (`<= NEIGHBOR_KEY_RADIUS`, e.g. `nohx` <-> `nihc`: `o↔i` and `x↔c`).
fn is_neighbor_or_single_typo(
    a: &[u8],
    b: &[u8],
    dist: usize,
    layout: &KeyboardLayout,
) -> bool {
    if a.len() < 2 || b.len() < 2 || dist == 0 {
        return false;
    }
    let max_len = a.len().max(b.len());
    // Same-length pure neighbor substitutions (covers 1 or 2 adjacent slips like `nohx` -> `nihc`).
    if a.len() == b.len() {
        let mut diffs = 0usize;
        let mut all_neighbor = true;
        for (&ca, &cb) in a.iter().zip(b.iter()) {
            if ca != cb {
                diffs += 1;
                let d = layout.key_distance(ca as char, cb as char);
                if d > NEIGHBOR_KEY_RADIUS {
                    all_neighbor = false;
                }
            }
        }
        let max_allowed_diffs = (max_len / 2).clamp(1, 3);
        if all_neighbor && diffs <= max_allowed_diffs {
            return true;
        }
        // Adjacent transposition (e.g. `fujain` <-> `fujian`, `nihc` <-> `nhic`).
        if diffs == 2 && max_len >= 3 {
            let idxs: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
            if idxs.len() == 2
                && idxs[1] == idxs[0] + 1
                && a[idxs[0]] == b[idxs[1]]
                && a[idxs[1]] == b[idxs[0]]
            {
                return true;
            }
        }
        return false;
    }
    // Single insertion or deletion (e.g. `wozhidaoo` <-> `wozhidao`, `meiyu` <-> `meiyou`).
    dist == 1 && max_len >= 3
}

fn levenshtein_ascii(a: &str, b: &str) -> usize {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.is_empty() {
        return bb.len();
    }
    if bb.is_empty() {
        return ab.len();
    }
    let mut prev: Vec<usize> = (0..=bb.len()).collect();
    let mut curr = vec![0usize; bb.len() + 1];
    for (i, &ca) in ab.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bb.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bb.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use zime_core::ChannelKind;

    fn make_seg(raw: &str, text: &str) -> SegmentDetail {
        SegmentDetail {
            raw: raw.to_string(),
            raw_parts: Vec::new(),
            text: text.to_string(),
            display_text: None,
            channel: ChannelKind::Shuangpin,
            syl_ids: Vec::new(),
            lm_score: 0.0,
            char_lm_score: 0.0,
            user_score: 0.0,
            ctx_score: 0.0,
            pack_score: 0.0,
            typo_score: 0.0,
            is_typo: false,
            is_abbr: false,
            lex_score: 0.0,
            channel_score: 0.0,
            switch_score: 0.0,
        }
    }

    fn make_pending(raw: &str, text: &str, now: Instant) -> PendingCommit {
        let len = text.chars().count();
        PendingCommit {
            orig_text: text.to_string(),
            remaining_chars: len,
            orig_chars: len,
            raw_keys: raw.to_string(),
            segments: vec![make_seg(raw, text)],
            left_context: String::new(),
            from_partial_selection: false,
            rejected_top1s: Vec::new(),
            is_ai_completion: false,
            snapshot: None,
            created_at: now,
            now_ts: 1000,
        }
    }

    #[test]
    fn neighbor_typo_nohx_recorded_but_far_key_jpcu_skipped() {
        let layout = KeyboardLayout::qwerty_staggered();
        let t0 = Instant::now();

        // 1. `nohx` -> abort -> `nihc` ("你好"): o↔i and x↔c are both adjacent QWERTY neighbors.
        let mut tracker = CommitFeedbackTracker::new();
        tracker.observe_active_composition(HardExampleSnapshot {
            page: String::new(),
            left: String::new(),
            right: String::new(),
            keys: "nohx".to_string(),
            compressed_candidates: String::new(),
            top1: "喏".to_string(),
            ai_suggestion: String::new(),
            ai_shown: false,
            ai_margin: None,
        });
        tracker.record_comp_abort(t0);
        let (_ready, res) = tracker.push_commit(make_pending("nihc", "你好", t0), &layout, t0);
        match res {
            Some(RetypeResolution::Matched(m)) => {
                assert_eq!(m.kind, RetypeKind::TypoNeighborRetype);
                assert_eq!(m.aborted_keys, "nohx");
                assert_eq!(m.retyped_keys, "nihc");
                assert_eq!(m.target, "你好");
            }
            other => panic!("expected TypoNeighborRetype for nohx->nihc, got {:?}", other),
        }

        // 2. `jpcu` -> abort -> `jqco` ("纠错"): p↔q is distance 9, o↔u is distance 2 -> skip!
        let mut tracker2 = CommitFeedbackTracker::new();
        tracker2.observe_active_composition(HardExampleSnapshot {
            page: String::new(),
            left: String::new(),
            right: String::new(),
            keys: "jpcu".to_string(),
            compressed_candidates: String::new(),
            top1: "借醋".to_string(),
            ai_suggestion: String::new(),
            ai_shown: false,
            ai_margin: None,
        });
        tracker2.record_comp_abort(t0);
        let (_ready, res2) = tracker2.push_commit(make_pending("jqco", "纠错", t0), &layout, t0);
        match res2 {
            Some(RetypeResolution::Skipped {
                reason: RetypeSkipReason::FarKeyMultiError,
                ..
            }) => {}
            other => panic!("expected FarKeyMultiError skip for jpcu->jqco, got {:?}", other),
        }
    }

    #[test]
    fn long_sentence_aborted_and_stitched_from_short_commits() {
        let layout = KeyboardLayout::qwerty_staggered();
        let t0 = Instant::now();
        let mut tracker = CommitFeedbackTracker::new();
        tracker.observe_active_composition(HardExampleSnapshot {
            page: String::new(),
            left: "测试".to_string(),
            right: String::new(),
            keys: "nihcuvjp".to_string(),
            compressed_candidates: String::new(),
            top1: "你好世界".to_string(),
            ai_suggestion: String::new(),
            ai_shown: false,
            ai_margin: None,
        });
        tracker.record_comp_abort(t0);

        let (_r1, res1) = tracker.push_commit(make_pending("nihc", "你好", t0), &layout, t0);
        assert!(res1.is_none());
        let (_r2, res2) = tracker.push_commit(make_pending("uvjp", "时间", t0), &layout, t0);
        match res2 {
            Some(RetypeResolution::Matched(m)) => {
                assert_eq!(m.kind, RetypeKind::RetypeStitched);
                assert_eq!(m.aborted_keys, "nihcuvjp");
                assert_eq!(m.target, "你好时间");
                assert!(m.demote_deleted_word.is_none());
            }
            other => panic!("expected RetypeStitched, got {:?}", other),
        }
    }

    #[test]
    fn pending_commit_cancelled_by_idle_backspace_and_triggers_post_commit_retype() {
        let layout = KeyboardLayout::qwerty_staggered();
        let t0 = Instant::now();
        let mut tracker = CommitFeedbackTracker::new();

        let (ready, _) = tracker.push_commit(make_pending("boli", "玻璃", t0), &layout, t0);
        assert!(ready.is_empty());
        assert_eq!(tracker.pending_len(), 1);

        // User deletes both chars of `玻璃` immediately
        assert!(!tracker.on_idle_backspace(t0));
        assert!(tracker.on_idle_backspace(t0));
        assert_eq!(tracker.pending_len(), 0);
        // Never flushed into UserProfile!
        assert!(tracker.drain_ready(t0 + PENDING_COMMIT_TTL, false).is_empty());

        // User immediately retypes `boli` -> `剥离`
        let (_r, res) = tracker.push_commit(make_pending("boli", "剥离", t0), &layout, t0);
        match res {
            Some(RetypeResolution::Matched(m)) => {
                assert_eq!(m.kind, RetypeKind::PostCommitRetype);
                assert_eq!(m.target, "剥离");
                assert_eq!(
                    m.demote_deleted_word,
                    Some(("boli".to_string(), "玻璃".to_string()))
                );
            }
            other => panic!("expected PostCommitRetype, got {:?}", other),
        }
    }

    #[test]
    fn partial_tail_backspace_keeps_prefix_segment_and_clears_rejected_top1() {
        let t0 = Instant::now();
        let mut tracker = CommitFeedbackTracker::new();
        let layout = KeyboardLayout::qwerty_staggered();
        let entry = PendingCommit {
            orig_text: "你好啊".to_string(),
            remaining_chars: 3,
            orig_chars: 3,
            raw_keys: "nihca".to_string(),
            segments: vec![make_seg("nihc", "你好"), make_seg("a", "啊")],
            left_context: String::new(),
            from_partial_selection: false,
            rejected_top1s: vec![("nihca".to_string(), "尼好啊".to_string())],
            is_ai_completion: false,
            snapshot: None,
            created_at: t0,
            now_ts: 1000,
        };
        tracker.push_commit(entry, &layout, t0);
        assert!(!tracker.on_idle_backspace(t0)); // deletes trailing `啊`
        let ready = tracker.drain_ready(t0, true);
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].segments.len(), 1);
        assert_eq!(ready[0].segments[0].text, "你好");
        assert!(ready[0].rejected_top1s.is_empty());
    }
}
