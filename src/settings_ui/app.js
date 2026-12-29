'use strict';

// ============================================================================
// Global State
// ============================================================================
let CFG = null;
let PRESETS = null;
let CATALOG = null;
let STATS = null;
let TYPING_STATS = null;
let PHASE3_AI_CFG = null;
let PHASE3_AI_STATUS = null;

let ACTIVE_TAB = 'home';
let ACTIVE_RES_SUB = 'core';
let ACTIVE_KB_SUB = 'sp';
let ACTIVE_SMART_SUB = 'ai';
let ACTIVE_CTX_SUB = 'ctx';
let ACTIVE_DL_FILTER = 'all';

const UI_STATE_KEY = 'zime_settings_ui_state_v1';
const VALID_RES_SUBS = ['core', 'models', 'schemes', 'domains', 'games', 'skins', 'mounted'];
const VALID_KB_SUBS = ['sp', 'num', 'sym'];
const VALID_SMART_SUBS = ['ai', 'typo', 'user'];
const VALID_CTX_SUBS = ['ctx', 'spatial'];
const VALID_DL_FILTERS = ['all', 'active', 'done', 'error'];
let UI_SCROLL_BY_TAB = {};
let UI_SCROLL_SAVE_TIMER = null;
let UI_RESTORE_ACTIVE = false;
let UI_RESTORE_TIMERS = [];

let selectedSpKey = null;
let SAVED_CFG_SNAPSHOT = '';
let INITIAL_UI_HASH = '';
let UPDATE_LOCATE_IDX = -1;

let AUTO_SYNC_TIMER = null;
let AUTO_SYNC_IN_FLIGHT = false;
let AUTO_SYNC_QUEUED = false;
let TOAST_TIMER = null;
let STATS_POLL_TIMER = null;
let TOOLBOX_DATA = null;
let TB_EDITING_PHRASE_ID = null;
let EVENT_SOURCE = null;
let SSE_HAD_ERROR = false;
let LIVE_LOG_LINES = [];

const ACTIVE_DOWNLOADS = new Set();
const ACTIVE_LOCAL_OPS = new Set();

// Download manager state
let DOWNLOAD_LIST = [];
let DOWNLOAD_SUMMARY = {
  active_count: 0,
  queued_count: 0,
  applying_count: 0,
  done_count: 0,
  error_count: 0,
  cancelled_count: 0,
  total_speed_bps: 0,
  total_bytes_downloaded: 0,
  total_bytes_expected: null,
  overall_pct: null,
  eta_seconds: null,
};
let SPEED_HISTORY = [];
let PEAK_SESSION_SPEED = 0;
let DOCK_DISMISSED = false;
let DOCK_AUTO_HIDE_TIMER = null;
const RETRY_ACTIONS = new Map(); // relPath -> () => void

let LAST_SERVER_INPUT = {
  punctuation_mode: 'chinese',
  numpad_decimal_always_english: false,
  period_after_digit_english: true,
  script_mode: 'simplified',
  inline_setting_candidates: true,
  show_corrected_preedit: true,
  expand_on_page: false,
  commit_on_symbol_while_composing: false,
  commit_raw_on_interrupt: false,
};

const TAB_TITLES = {
  home: '总览',
  stats: '打字统计',
  toolbox: '小工具',
  habits: '输入习惯',
  keyboard: '双拼与键位',
  smart: '智能与记忆',
  skins: '外观与皮肤',
  resources: '资源中心',
  downloads: '下载管理',
  engine: '混输与解码',
  context: '上下文与空间',
  system: '存储与高级',
};

const SCHEME_LABELS = {
  xiaohe: '小鹤双拼',
  ziranma: '自然码',
  microsoft: '微软双拼',
  sougou: '搜狗双拼',
  abc: '智能ABC',
};

const NUM_PRESET_LABELS = {
  default_qwerty_top: '顶行数字 qwertyuiop',
  home_row: '主行数字 asdfghjkl;',
};

const SYM_PRESET_LABELS = {
  default_symbols: '55 符号全集',
  minimal_zh: '精简中文标点',
  programming: '编程高频符号',
  baidu_symbols: '百度风格符号',
  sougou_symbols: '搜狗风格符号',
  google_symbols: '谷歌风格符号',
};

const LAYOUT_LABELS = {
  mobile: '手机 26 键布局',
  qwerty: 'PC 错排布局',
  t9_numpad: 'T9 九键小键盘',
};

const MIRROR_LABELS = {
  github: 'GitHub 源',
  jsdelivr: 'jsDelivr CDN',
  proxy: '代理镜像',
  custom: '自定义镜像',
};

const CHANNEL_META = [
  { key: 'shuangpin', name: '双拼 (Shuangpin)', color: '#5b82ff' },
  { key: 'quanpin', name: '全拼 (Quanpin)', color: '#0ea5e9' },
  { key: 'jianpin', name: '简拼 (Jianpin)', color: '#14b8a6' },
  { key: 'number', name: '数字 (Number)', color: '#f59e0b' },
  { key: 'english', name: '英文 (English)', color: '#10b981' },
  { key: 'symbol', name: '符号 (Symbol)', color: '#ec4899' },
];

// ============================================================================
// Utilities & Formatting
// ============================================================================
function escHtml(s) {
  return String(s ?? '').replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
}
function escAttr(s) { return escHtml(s).replace(/'/g, '&#39;'); }
function jsArg(v) { return escAttr(JSON.stringify(v)); }

function canonicalJson(val) {
  if (val === null || typeof val !== 'object') return JSON.stringify(val);
  if (Array.isArray(val)) return '[' + val.map(canonicalJson).join(',') + ']';
  const keys = Object.keys(val).sort();
  return '{' + keys.map(k => JSON.stringify(k) + ':' + canonicalJson(val[k])).join(',') + '}';
}

function normPath(p) {
  return String(p || '').replace(/\\/g, '/').toLowerCase();
}

function fmtBytes(n) {
  if (!n || n <= 0) return '0 B';
  if (n >= 1024 * 1024 * 1024) return (n / (1024 * 1024 * 1024)).toFixed(2) + ' GB';
  if (n >= 1024 * 1024) return (n / (1024 * 1024)).toFixed(1) + ' MB';
  if (n >= 1024) return (n / 1024).toFixed(1) + ' KB';
  return Math.round(n) + ' B';
}

function fmtSpeed(bps) {
  if (!bps || bps <= 1) return '0 B/s';
  if (bps >= 1024 * 1024) return (bps / (1024 * 1024)).toFixed(2) + ' MB/s';
  if (bps >= 1024) return (bps / 1024).toFixed(1) + ' KB/s';
  return Math.round(bps) + ' B/s';
}

function fmtEta(sec) {
  if (sec === null || sec === undefined || !isFinite(sec) || sec < 0) return '--';
  if (sec < 1) return '< 1 秒';
  const s = Math.ceil(sec);
  if (s < 60) return s + ' 秒';
  const m = Math.floor(s / 60);
  const rem = s % 60;
  if (m < 60) return `${m} 分 ${String(rem).padStart(2, '0')} 秒`;
  const h = Math.floor(m / 60);
  return `${h} 小时 ${m % 60} 分`;
}

function fmtDurationMs(ms) {
  if (!ms || ms < 0) return '0s';
  if (ms < 1000) return ms + 'ms';
  const s = ms / 1000;
  if (s < 60) return s.toFixed(1) + 's';
  return Math.floor(s / 60) + 'm ' + Math.round(s % 60) + 's';
}

function fmtClock(unixMs) {
  if (!unixMs) return '';
  const d = new Date(unixMs);
  return [d.getHours(), d.getMinutes(), d.getSeconds()]
    .map(v => String(v).padStart(2, '0')).join(':');
}

function toast(msg, isErr = false) {
  const el = document.getElementById('toast');
  if (!el) return;
  if (TOAST_TIMER) { clearTimeout(TOAST_TIMER); TOAST_TIMER = null; }
  el.textContent = msg;
  el.className = 'toast show' + (isErr ? ' err' : '');
  TOAST_TIMER = setTimeout(() => {
    el.classList.remove('show');
    TOAST_TIMER = null;
  }, isErr ? 4200 : 2800);
}

// ============================================================================
// Navigation & Sub-tabs
// ============================================================================
function loadUiState() {
  try {
    const raw = localStorage.getItem(UI_STATE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return null;
    return parsed;
  } catch (_) {
    return null;
  }
}

function saveUiState() {
  try {
    const scroller = document.getElementById('mainScroll');
    if (scroller && !UI_RESTORE_ACTIVE) {
      UI_SCROLL_BY_TAB[ACTIVE_TAB] = Math.max(0, Math.round(scroller.scrollTop || 0));
    }
    const payload = {
      tab: ACTIVE_TAB,
      resSub: ACTIVE_RES_SUB,
      kbSub: ACTIVE_KB_SUB,
      smartSub: ACTIVE_SMART_SUB,
      ctxSub: ACTIVE_CTX_SUB,
      dlFilter: ACTIVE_DL_FILTER,
      scrollByTab: UI_SCROLL_BY_TAB,
    };
    localStorage.setItem(UI_STATE_KEY, JSON.stringify(payload));
  } catch (_) {}
}

function cancelPendingScrollRestore() {
  if (!UI_RESTORE_ACTIVE && UI_RESTORE_TIMERS.length === 0) return;
  UI_RESTORE_ACTIVE = false;
  for (const tid of UI_RESTORE_TIMERS) clearTimeout(tid);
  UI_RESTORE_TIMERS = [];
}

function scheduleScrollRestore(targetTop) {
  cancelPendingScrollRestore();
  const top = Math.max(0, Number(targetTop) || 0);
  if (top <= 0) return;
  const scroller = document.getElementById('mainScroll');
  if (!scroller) return;

  UI_RESTORE_ACTIVE = true;
  const apply = () => {
    if (!UI_RESTORE_ACTIVE) return;
    const maxTop = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
    scroller.scrollTop = Math.min(top, maxTop);
  };

  requestAnimationFrame(() => {
    apply();
    requestAnimationFrame(apply);
  });
  // Re-apply briefly after async tab content (skins, logs, user words, downloads) expands height
  for (const delay of [120, 320, 650]) {
    UI_RESTORE_TIMERS.push(setTimeout(() => {
      apply();
      if (delay === 650) {
        UI_RESTORE_ACTIVE = false;
        UI_RESTORE_TIMERS = [];
      }
    }, delay));
  }
}

function restoreUiState() {
  const saved = loadUiState();
  if (!saved) return;

  if (saved.scrollByTab && typeof saved.scrollByTab === 'object') {
    UI_SCROLL_BY_TAB = {};
    for (const [k, v] of Object.entries(saved.scrollByTab)) {
      if (Object.prototype.hasOwnProperty.call(TAB_TITLES, k) && Number.isFinite(Number(v))) {
        UI_SCROLL_BY_TAB[k] = Math.max(0, Math.round(Number(v)));
      }
    }
  }

  // Restore sub-tabs before switching main tab so lazy loaders read the restored sub-tab
  if (VALID_RES_SUBS.includes(saved.resSub)) setResourceSubTab(saved.resSub, { skipSave: true });
  if (VALID_KB_SUBS.includes(saved.kbSub)) setKeyboardSubTab(saved.kbSub, { skipSave: true });
  if (VALID_SMART_SUBS.includes(saved.smartSub)) setSmartSubTab(saved.smartSub, { skipSave: true });
  if (VALID_CTX_SUBS.includes(saved.ctxSub)) setContextSubTab(saved.ctxSub, { skipSave: true });
  if (VALID_DL_FILTERS.includes(saved.dlFilter)) setDownloadFilter(saved.dlFilter, { skipSave: true });

  const targetTab = (saved.tab && Object.prototype.hasOwnProperty.call(TAB_TITLES, saved.tab))
    ? saved.tab
    : 'home';
  const savedTop = UI_SCROLL_BY_TAB[targetTab] || 0;
  switchTab(targetTab, { preserveScroll: true, skipSave: true });
  scheduleScrollRestore(savedTop);
}

function switchTab(tab, opts = {}) {
  if (!Object.prototype.hasOwnProperty.call(TAB_TITLES, tab)) return;
  const scroller = document.getElementById('mainScroll');
  if (!opts.preserveScroll) {
    cancelPendingScrollRestore();
    if (scroller) UI_SCROLL_BY_TAB[ACTIVE_TAB] = Math.max(0, Math.round(scroller.scrollTop || 0));
  }

  ACTIVE_TAB = tab;
  document.querySelectorAll('.nav-btn').forEach(b => b.classList.toggle('active', b.dataset.tab === tab));
  document.querySelectorAll('.section').forEach(s => s.classList.remove('active'));
  const sec = document.getElementById('tab-' + tab);
  if (sec) sec.classList.add('active');
  const titleEl = document.getElementById('pageTitle');
  if (titleEl) titleEl.textContent = TAB_TITLES[tab] || tab;

  if (!opts.preserveScroll && scroller) scroller.scrollTop = 0;

  if (tab === 'system') refreshRawJson();
  if (tab === 'smart') { loadUserWords(); refreshPhase3Ai(); }
  if (tab === 'skins') { loadSkinsTab(); }
  if (tab === 'toolbox') { loadToolboxOverview(); }
  if (tab === 'context') refreshLogs();
  if (tab === 'stats') {
    refreshTypingStats(false);
    renderTypingStatsPage();
    startStatsIdleTimer();
  } else {
    stopStatsIdleTimer();
  }
  if (tab === 'downloads') {
    fetchDownloadSnapshot();
    renderDownloadManager();
  }
  renderFloatingDownloadDock();
  if (!opts.skipSave) saveUiState();
}

function setResourceSubTab(sub, opts = {}) {
  ACTIVE_RES_SUB = sub;
  document.querySelectorAll('#packsSubTabs .seg-tab').forEach(b => b.classList.toggle('active', b.dataset.sub === sub));
  for (const k of VALID_RES_SUBS) {
    const el = document.getElementById('packsPanel-' + k);
    if (el) el.style.display = (k === sub) ? 'flex' : 'none';
  }
  if (sub === 'skins') loadCloudSkins();
  if (!opts.skipSave) saveUiState();
}

function setKeyboardSubTab(sub, opts = {}) {
  ACTIVE_KB_SUB = sub;
  document.querySelectorAll('#keyboardSubTabs .seg-tab').forEach(b => b.classList.toggle('active', b.dataset.sub === sub));
  for (const k of VALID_KB_SUBS) {
    const el = document.getElementById('kbPanel-' + k);
    if (el) el.style.display = (k === sub) ? 'flex' : 'none';
  }
  if (!opts.skipSave) saveUiState();
}

function setSmartSubTab(sub, opts = {}) {
  ACTIVE_SMART_SUB = sub;
  document.querySelectorAll('#smartSubTabs .seg-tab').forEach(b => b.classList.toggle('active', b.dataset.sub === sub));
  for (const k of VALID_SMART_SUBS) {
    const el = document.getElementById('smartPanel-' + k);
    if (el) el.style.display = (k === sub) ? 'flex' : 'none';
  }
  if (sub === 'user') loadUserWords();
  if (sub === 'ai') refreshPhase3Ai();
  if (!opts.skipSave) saveUiState();
}

function setContextSubTab(sub, opts = {}) {
  ACTIVE_CTX_SUB = sub;
  document.querySelectorAll('#contextSubTabs .seg-tab').forEach(b => b.classList.toggle('active', b.dataset.sub === sub));
  for (const k of VALID_CTX_SUBS) {
    const el = document.getElementById('ctxPanel-' + k);
    if (el) el.style.display = (k === sub) ? 'flex' : 'none';
  }
  if (sub === 'ctx') refreshLogs();
  if (!opts.skipSave) saveUiState();
}

function setDownloadFilter(filter, opts = {}) {
  ACTIVE_DL_FILTER = filter;
  document.querySelectorAll('#dlFilterTabs .seg-tab').forEach(b => b.classList.toggle('active', b.dataset.filter === filter));
  renderDownloadManager();
  if (!opts.skipSave) saveUiState();
}

document.querySelectorAll('.nav-btn').forEach(btn => {
  btn.addEventListener('click', () => switchTab(btn.dataset.tab));
});

const _mainScrollerEl = document.getElementById('mainScroll');
if (_mainScrollerEl) {
  for (const evt of ['wheel', 'pointerdown', 'touchstart', 'keydown']) {
    _mainScrollerEl.addEventListener(evt, cancelPendingScrollRestore, { passive: true });
  }
  _mainScrollerEl.addEventListener('scroll', () => {
    if (UI_RESTORE_ACTIVE) return;
    if (UI_SCROLL_SAVE_TIMER) clearTimeout(UI_SCROLL_SAVE_TIMER);
    UI_SCROLL_SAVE_TIMER = setTimeout(() => {
      UI_SCROLL_SAVE_TIMER = null;
      saveUiState();
    }, 150);
  }, { passive: true });
}
window.addEventListener('beforeunload', () => saveUiState());
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') saveUiState();
});

// ============================================================================
// Auto-Sync & Server State
// ============================================================================
function setSyncStateUI(state, errMsg) {
  const pill = document.getElementById('saveState');
  if (!pill) return;
  pill.className = 'sync-pill' + (state === 'syncing' ? ' syncing' : (state === 'error' ? ' error' : ''));
  const textSpan = pill.querySelector('span:last-child');
  if (!textSpan) return;
  if (state === 'syncing') textSpan.textContent = '同步中…';
  else if (state === 'error') textSpan.textContent = errMsg ? ('失败：' + errMsg) : '同步失败';
  else textSpan.textContent = '已同步';
}

function isDirty() {
  return !!CFG && canonicalJson(CFG) !== SAVED_CFG_SNAPSHOT;
}

function recordServerInputState(cfg) {
  if (!cfg || !cfg.input) return;
  LAST_SERVER_INPUT = {
    punctuation_mode: cfg.input.punctuation_mode || 'chinese',
    numpad_decimal_always_english: !!cfg.input.numpad_decimal_always_english,
    period_after_digit_english: cfg.input.period_after_digit_english !== false,
    script_mode: cfg.input.script_mode || 'simplified',
    inline_setting_candidates: cfg.input.inline_setting_candidates !== false,
    show_corrected_preedit: cfg.input.show_corrected_preedit !== false,
    expand_on_page: !!cfg.input.expand_on_page,
    commit_on_symbol_while_composing: !!cfg.input.commit_on_symbol_while_composing,
    commit_raw_on_interrupt: !!cfg.input.commit_raw_on_interrupt,
  };
}

function patchSavedSnapshotInput(field, val) {
  if (!SAVED_CFG_SNAPSHOT) return;
  try {
    const snap = JSON.parse(SAVED_CFG_SNAPSHOT);
    if (!snap.input) snap.input = {};
    snap.input[field] = val;
    SAVED_CFG_SNAPSHOT = canonicalJson(snap);
  } catch (_) {}
}

function markDirty(debounceMs = 150) {
  updateChannelPresetButtons();
  const dirty = isDirty();
  if (!dirty) {
    if (!AUTO_SYNC_IN_FLIGHT) setSyncStateUI('synced');
    return;
  }
  setSyncStateUI('syncing');
  if (AUTO_SYNC_TIMER) { clearTimeout(AUTO_SYNC_TIMER); AUTO_SYNC_TIMER = null; }
  if (debounceMs <= 0) {
    flushAutoSync();
  } else {
    AUTO_SYNC_TIMER = setTimeout(() => {
      AUTO_SYNC_TIMER = null;
      flushAutoSync();
    }, debounceMs);
  }
}

async function flushAutoSync() {
  if (!CFG) return;
  if (AUTO_SYNC_IN_FLIGHT) { AUTO_SYNC_QUEUED = true; return; }
  const sentCanon = canonicalJson(CFG);
  if (sentCanon === SAVED_CFG_SNAPSHOT) { setSyncStateUI('synced'); return; }
  AUTO_SYNC_IN_FLIGHT = true;
  AUTO_SYNC_QUEUED = false;
  setSyncStateUI('syncing');
  try {
    const res = await fetch('/api/config', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(CFG),
    });
    const data = await res.json();
    if (data && data.ok) {
      if (data.stats) STATS = data.stats;
      const serverCanon = data.config ? canonicalJson(data.config) : sentCanon;
      if (canonicalJson(CFG) === sentCanon) {
        if (data.config) CFG = data.config;
        SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
        recordServerInputState(CFG);
      } else {
        SAVED_CFG_SNAPSHOT = serverCanon;
        AUTO_SYNC_QUEUED = true;
      }
      renderHome();
      renderContextStatsOnly();
      updateStatsBadgesOnly();
      updateChannelPresetButtons();
      const rawEl = document.getElementById('rawJsonBox');
      if (rawEl && document.activeElement !== rawEl) refreshRawJson();
      runSandbox();
    } else {
      const err = (data && data.error) || '同步失败';
      setSyncStateUI('error', err);
      toast(err, true);
    }
  } catch (e) {
    setSyncStateUI('error', e.message);
    toast('实时同步失败: ' + e.message, true);
  } finally {
    AUTO_SYNC_IN_FLIGHT = false;
    if (AUTO_SYNC_QUEUED || isDirty()) {
      AUTO_SYNC_QUEUED = false;
      markDirty(120);
    } else {
      setSyncStateUI('synced');
    }
  }
}

// ============================================================================
// SSE Event Stream
// ============================================================================
function applyServerInputState(data) {
  if (!CFG || !data) return;
  if (data.ui_hash && INITIAL_UI_HASH && data.ui_hash !== INITIAL_UI_HASH && !isDirty()) {
    location.reload();
    return;
  }
  if (STATS && STATS.loading && data.loading === false) {
    reloadConfigAfterReconnect();
    return;
  }
  const modePill = document.getElementById('topbarModePill');
  if (modePill && data.mode_badge) {
    modePill.textContent = data.passthrough ? '英文透传' : data.mode_badge;
  }
  ensureInputCfg();
  let changed = false;
  for (const field of ['punctuation_mode', 'script_mode']) {
    const srvVal = data[field];
    if (!srvVal) continue;
    if (srvVal !== LAST_SERVER_INPUT[field]) {
      LAST_SERVER_INPUT[field] = srvVal;
      CFG.input[field] = srvVal;
      patchSavedSnapshotInput(field, srvVal);
      changed = true;
    }
  }
  for (const field of ['numpad_decimal_always_english', 'period_after_digit_english', 'inline_setting_candidates', 'show_corrected_preedit', 'expand_on_page', 'commit_on_symbol_while_composing', 'commit_raw_on_interrupt']) {
    if (typeof data[field] === 'boolean' && data[field] !== LAST_SERVER_INPUT[field]) {
      LAST_SERVER_INPUT[field] = data[field];
      CFG.input[field] = data[field];
      patchSavedSnapshotInput(field, data[field]);
      changed = true;
    }
  }
  if (changed) {
    renderHome();
    renderInputHabits();
    const rawEl = document.getElementById('rawJsonBox');
    if (rawEl && document.activeElement !== rawEl) refreshRawJson();
    if (!AUTO_SYNC_IN_FLIGHT && !AUTO_SYNC_TIMER && !isDirty()) setSyncStateUI('synced');
  }
}

function applyServerConfigPush(data, isBootReady) {
  if (!data || !data.ok) return;
  const wasLoading = !!(STATS && STATS.loading);
  if (data.stats) STATS = data.stats;
  if (data.typing_stats) TYPING_STATS = data.typing_stats;
  if (data.presets) PRESETS = data.presets;
  if (data.catalog) CATALOG = data.catalog;

  const incomingCanon = data.config ? canonicalJson(data.config) : '';
  if (!isBootReady && !wasLoading && incomingCanon && incomingCanon === SAVED_CFG_SNAPSHOT) {
    renderHome();
    renderContextStatsOnly();
    updateStatsBadgesOnly();
    return;
  }

  if (data.config && (isBootReady || wasLoading || (!isDirty() && !AUTO_SYNC_IN_FLIGHT && !AUTO_SYNC_TIMER))) {
    CFG = data.config;
    SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
    recordServerInputState(CFG);
    renderAll();
    if (isBootReady || wasLoading) {
      loadUserWords();
      if (ACTIVE_TAB === 'skins') loadSkinsTab();
      if (CATALOG && CATALOG.manifest_exists) checkCloudUpdatesSilent();
    }
  } else {
    if (data.input_state) applyServerInputState(data.input_state);
    renderContextStatsOnly();
  }
}

function applyLogPush(data) {
  if (!data) return;
  if (data.stats) {
    const wasLoading = !!(STATS && STATS.loading);
    STATS = data.stats;
    if (wasLoading && !STATS.loading) {
      reloadConfigAfterReconnect();
    } else {
      renderContextStatsOnly();
    }
  }
  const auto = document.getElementById('autoRefreshLog');
  if (auto && !auto.checked) return;
  const incoming = Array.isArray(data.lines) ? data.lines : (data.line ? [data.line] : []);
  if (!incoming.length) return;
  LIVE_LOG_LINES.push(...incoming);
  if (LIVE_LOG_LINES.length > 200) LIVE_LOG_LINES = LIVE_LOG_LINES.slice(-200);
  const box = document.getElementById('liveLogBox');
  if (box) {
    const nearBottom = (box.scrollHeight - box.scrollTop - box.clientHeight) < 40;
    box.textContent = LIVE_LOG_LINES.join('\n');
    if (nearBottom) box.scrollTop = box.scrollHeight;
  }
}

async function reloadConfigAfterReconnect() {
  try {
    const res = await fetch('/api/config');
    const data = await res.json();
    if (!data || !data.config) return;
    if (data.ui_hash && INITIAL_UI_HASH && data.ui_hash !== INITIAL_UI_HASH && !isDirty()) {
      location.reload();
      return;
    }
    applyServerConfigPush({ ok: true, ...data, input_state: data.config.input }, false);
    fetchDownloadSnapshot();
  } catch (_) {}
}

function connectEventStream() {
  if (EVENT_SOURCE) return;
  const es = new EventSource('/api/events');
  EVENT_SOURCE = es;

  es.addEventListener('open', () => {
    const needCatchup = SSE_HAD_ERROR || !!(STATS && STATS.loading);
    SSE_HAD_ERROR = false;
    if (needCatchup) { reloadConfigAfterReconnect(); }
  });
  es.addEventListener('error', () => { SSE_HAD_ERROR = true; });
  es.addEventListener('input_state', e => {
    try { applyServerInputState(JSON.parse(e.data)); } catch (_) {}
  });
  es.addEventListener('config_changed', e => {
    try { applyServerConfigPush(JSON.parse(e.data), false); } catch (_) {}
  });
  es.addEventListener('boot_ready', e => {
    try { applyServerConfigPush(JSON.parse(e.data), true); } catch (_) {}
  });
  es.addEventListener('log', e => {
    try { applyLogPush(JSON.parse(e.data)); } catch (_) {}
  });
  es.addEventListener('logs_cleared', () => {
    LIVE_LOG_LINES = [];
    const box = document.getElementById('liveLogBox');
    if (box) box.textContent = '（日志已清空）';
  });
  es.addEventListener('download_progress', e => {
    try { applyDownloadSnapshot(JSON.parse(e.data)); } catch (_) {}
  });
  es.addEventListener('live_stats', e => {
    try { applyLiveStatsPush(JSON.parse(e.data)); } catch (_) {}
  });
  es.addEventListener('skin_changed', e => {
    try { applySkinChangedPush(JSON.parse(e.data)); } catch (_) {}
  });
}

function applySkinChangedPush(data) {
  if (!data || !data.ok) return;
  if (CFG && data.settings) {
    CFG.skin = data.settings;
    if (SAVED_CFG_SNAPSHOT) {
      try {
        const snap = JSON.parse(SAVED_CFG_SNAPSHOT);
        snap.skin = data.settings;
        SAVED_CFG_SNAPSHOT = canonicalJson(snap);
      } catch (_) {}
    }
  }
  renderSkinsFromData(data);
  if (ACTIVE_TAB === 'resources' && ACTIVE_RES_SUB === 'skins') {
    loadCloudSkins();
  }
}

function applyLiveStatsPush(data) {
  if (!data || !data.ok) return;
  if (data.typing_stats) {
    TYPING_STATS = data.typing_stats;
  }
  if (data.ai_status) {
    PHASE3_AI_STATUS = data.ai_status;
    renderPhase3AiStatusOnly();
  }
  renderHome();
  if (ACTIVE_TAB === 'stats') renderTypingStatsPage();
}

// ============================================================================
// Init & Master Render
// ============================================================================
async function init() {
  const res = await fetch('/api/config');
  const data = await res.json();
  CFG = data.config;
  PRESETS = data.presets;
  CATALOG = data.catalog || {};
  STATS = data.stats;
  if (data.typing_stats) TYPING_STATS = data.typing_stats;
  if (data.ai_status) PHASE3_AI_STATUS = data.ai_status;
  if (CFG && CFG.ai) PHASE3_AI_CFG = CFG.ai;
  INITIAL_UI_HASH = data.ui_hash || '';
  SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
  recordServerInputState(CFG);

  connectEventStream();
  renderAll();
  restoreUiState();
  loadUserWords();
  refreshPhase3Ai();
  fetchDownloadSnapshot();

  if (STATS && STATS.loading) return;
  if (CATALOG && CATALOG.manifest_exists) checkCloudUpdatesSilent();
}

async function checkCloudUpdatesSilent() {
  try {
    const res = await fetch('/api/packs/sync', { method: 'POST' });
    const data = await res.json();
    if (data.ok && data.catalog) {
      if (data.presets) PRESETS = data.presets;
      CATALOG = data.catalog;
      if (data.stats) STATS = data.stats;
      renderHome();
      renderDictPacks();
      if (CATALOG.updates_available > 0) {
        toast(`发现 ${CATALOG.updates_available} 项资源有新版本`);
      }
    }
  } catch (_) {}
}

function renderAll() {
  renderHome();
  renderInputHabits();
  renderChannels();
  renderShuangpin();
  renderMaps();
  renderDecoder();
  renderTypo();
  renderContext();
  renderSpatial();
  renderUserModel();
  renderDictPacks();
  renderDicts();
  refreshRawJson();
  updateChannelPresetButtons();
  renderDownloadManager();
  renderFloatingDownloadDock();
  if (!AUTO_SYNC_IN_FLIGHT && !AUTO_SYNC_TIMER && !isDirty()) setSyncStateUI('synced');
}

// ============================================================================
// 1. HOME / OVERVIEW (Visual Readiness & Zero-Jargon Guidance)
// ============================================================================
function renderHome() {
  if (!CFG || !STATS) return;
  ensureInputCfg();

  const ready = !!STATS.ready;
  const loading = !!STATS.loading;
  const manifestExists = !!(CATALOG && CATALOG.manifest_exists);
  const st = STATS.setup_status || {};
  const lex = STATS.lexicon || {};
  const mountedCnt = ((STATS.dict_packs && STATS.dict_packs.packs) || []).filter(p => p.enabled).length;
  const aiOn = !!(PHASE3_AI_CFG && PHASE3_AI_CFG.enabled);
  const aiReady = !!(PHASE3_AI_STATUS && PHASE3_AI_STATUS.ready);
  const aiDl = !!(PHASE3_AI_STATUS && PHASE3_AI_STATUS.model_downloaded && PHASE3_AI_STATUS.vocab_downloaded);

  // Sidebar status dot & sub
  const homeDot = document.getElementById('navHomeStatusDot');
  if (homeDot) {
    homeDot.className = 'nav-dot-status ' + (ready ? 'ok' : 'warn');
  }
  const sideSub = document.getElementById('sidebarStatusSub');
  if (sideSub) {
    sideSub.textContent = loading ? '正在加载词库…' : (ready ? '引擎就绪 · 实时同步' : '待下载核心词库');
  }

  // Hero Card
  const hero = document.getElementById('homeHeroCard');
  const orb = document.getElementById('homeHeroOrb');
  const hTitle = document.getElementById('homeHeroTitle');
  const hSub = document.getElementById('homeHeroSub');
  const hActions = document.getElementById('homeHeroActions');

  if (hero) {
    hero.className = 'hero-card ' + (ready ? 'ready' : 'needs-setup');
  }
  if (orb) {
    orb.innerHTML = ready
      ? '<svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="2.3"><path d="M5 13l4 4L19 7" stroke-linecap="round" stroke-linejoin="round"/></svg>'
      : '<svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="2.1"><path d="M12 4v10m0 0l-4-4m4 4l4-4M5 18h14" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  }
  if (hTitle) {
    if (loading) hTitle.textContent = '正在加载本地词库与模型…';
    else if (ready) hTitle.textContent = 'ZIME 已就绪，可流畅打字';
    else hTitle.textContent = '只需两步，下载基础词库即可开始使用';
  }
  if (hSub) {
    if (loading) {
      hSub.textContent = '正在从本地读取已安装的词库与语言模型，加载完成后会自动刷新…';
    } else if (ready) {
      hSub.textContent = `中文 ${(lex.zh_words || 0).toLocaleString()} 词 · 英文 ${(lex.en_words || 0).toLocaleString()} 词 · 已启扩展包 ${mountedCnt} 个`;
    } else {
      hSub.textContent = '安装包纯净不含大体积资源，全部按需下载';
    }
  }
  if (hActions) {
    if (loading) {
      hActions.innerHTML = `<button class="btn" disabled>加载中…</button>`;
    } else if (!manifestExists) {
      hActions.innerHTML = `
        <button class="btn btn-primary" onclick="syncRemotePacks()">获取云端资源目录</button>
        <button class="btn" onclick="switchTab('resources');setResourceSubTab('mounted')">导入本地词库</button>
      `;
    } else if (!ready) {
      hActions.innerHTML = `
        <button class="btn btn-primary" onclick="downloadRecommendedStarter()">一键安装推荐基础包</button>
        <button class="btn" onclick="switchTab('resources');setResourceSubTab('core')">手动挑选</button>
      `;
    } else {
      const upd = (CATALOG && CATALOG.updates_available) || 0;
      hActions.innerHTML = `
        ${upd > 0 ? `<button class="btn btn-amber" onclick="locateNextUpdate()">更新 ${upd} 项资源</button>` : ''}
        <button class="btn btn-soft" onclick="switchTab('resources')">扩展资源中心</button>
      `;
    }
  }

  // Visual 3-Step Guide (only when not ready and not still loading)
  const stepper = document.getElementById('homeStepperCard');
  if (stepper) {
    stepper.style.display = (ready || loading) ? 'none' : 'block';
    const b1 = document.getElementById('stepBox1');
    const t1 = document.getElementById('stepTag1');
    const b2 = document.getElementById('stepBox2');
    const t2 = document.getElementById('stepTag2');
    const b3 = document.getElementById('stepBox3');
    const t3 = document.getElementById('stepTag3');
    if (b1 && t1) {
      b1.classList.toggle('done', manifestExists);
      t1.textContent = manifestExists ? '已完成' : '点击获取';
    }
    const hasDict = !!(st.zh_dicts || st.en_dicts);
    if (b2 && t2) {
      b2.classList.toggle('done', hasDict);
      t2.textContent = hasDict ? '已安装' : '☁ 需下载';
    }
    const hasModel = !!(st.word_lm || st.char_lm || st.shuangpin);
    if (b3 && t3) {
      b3.classList.toggle('done', hasModel);
      t3.textContent = hasModel ? '已安装' : '☁ 推荐下载';
    }
  }

  // 6-Card Capability Matrix
  const capGrid = document.getElementById('homeCapGrid');
  if (capGrid) {
    const spName = st.shuangpin ? (SCHEME_LABELS[CFG.shuangpin_scheme] || CFG.shuangpin_scheme || '已配置') : '未安装';
    const caps = [
      {
        ico: '中', bg: 'var(--accent-soft)', color: 'var(--accent)',
        name: '中文词库',
        ok: !!st.zh_dicts,
        pill: st.zh_dicts
          ? { cls: 'ok', txt: '已就绪' }
          : (loading ? { cls: 'active', txt: '加载中…' } : { cls: 'cloud', txt: '☁ 需下载' }),
        stat: st.zh_dicts
          ? `${(lex.zh_words || 0).toLocaleString()} 词条`
          : (loading ? '正在从本地读取…' : '核心必备 · 点击前往安装'),
        action: `switchTab('resources');setResourceSubTab('core')`,
      },
      {
        ico: 'En', bg: 'var(--emerald-soft)', color: 'var(--emerald)',
        name: '英文词库',
        ok: !!st.en_dicts,
        pill: st.en_dicts
          ? { cls: 'ok', txt: '已就绪' }
          : (loading ? { cls: 'active', txt: '加载中…' } : { cls: 'cloud', txt: '☁ 需下载' }),
        stat: st.en_dicts
          ? `${(lex.en_words || 0).toLocaleString()} 词条`
          : (loading ? '正在从本地读取…' : '中英混输推荐下载'),
        action: `switchTab('resources');setResourceSubTab('core')`,
      },
      {
        ico: '语', bg: 'var(--amber-soft)', color: 'var(--amber)',
        name: '3-gram 语义模型',
        ok: !!(st.word_lm || st.char_lm),
        pill: (st.word_lm && st.char_lm)
          ? { cls: 'ok', txt: '双轨就绪' }
          : ((st.word_lm || st.char_lm)
            ? { cls: 'active', txt: '已装 1 项' }
            : (loading ? { cls: 'active', txt: '加载中…' } : { cls: 'cloud', txt: '☁ 推荐下载' })),
        stat: (st.word_lm || st.char_lm)
          ? '整句语义消歧已开启'
          : (loading ? '正在从本地读取…' : '大幅提升整句准确率'),
        action: `switchTab('resources');setResourceSubTab('models')`,
      },
      {
        ico: '✦', bg: 'var(--violet-soft)', color: 'var(--violet)',
        name: '端侧 AI 建议',
        ok: aiOn && aiReady,
        pill: aiOn
          ? (aiReady ? { cls: 'ai', txt: '运行中' } : { cls: 'active', txt: '已启用' })
          : (aiDl ? { cls: 'muted', txt: '已下载' } : { cls: 'cloud', txt: `☁ 可选 ${phase3MetaForVariant(PHASE3_AI_CFG && PHASE3_AI_CFG.model_variant).sizeHint}` }),
        stat: aiOn ? '按 Tab 一键采纳智能建议' : `${phase3MetaForVariant(PHASE3_AI_CFG && PHASE3_AI_CFG.model_variant).label} 本地神经模型`,
        action: `switchTab('smart');setSmartSubTab('ai')`,
      },
      {
        ico: '拼', bg: 'rgba(14,165,233,0.12)', color: '#0ea5e9',
        name: '双拼与键位',
        ok: !!st.shuangpin,
        pill: st.shuangpin ? { cls: 'ok', txt: spName } : { cls: 'muted', txt: '全拼默认' },
        stat: st.shuangpin ? '点击查看或微调键位图' : '可选下载小鹤 / 自然码等',
        action: st.shuangpin ? `switchTab('keyboard');setKeyboardSubTab('sp')` : `switchTab('resources');setResourceSubTab('schemes')`,
      },
      {
        ico: '词', bg: 'rgba(236,72,153,0.12)', color: '#ec4899',
        name: '领域与游戏词典',
        ok: mountedCnt > 0,
        pill: mountedCnt > 0 ? { cls: 'active', txt: `${mountedCnt} 包生效` } : { cls: 'muted', txt: '按需选装' },
        stat: '编程 / 医学 / 金融 / 31 款游戏词包',
        action: `switchTab('resources');setResourceSubTab('domains')`,
      },
      (() => {
        const ts = TYPING_STATS || {};
        const todayChars = Number(ts.today_chars_all_devices || 0);
        const totalChars = Number(ts.total_chars_all_devices || 0);
        const liveCpm = Number(ts.live_cpm || 0);
        const pillTxt = liveCpm > 0
          ? `${liveCpm} 字/分`
          : `今日 ${todayChars.toLocaleString()} 字`;
        return {
          ico: '⌨', bg: 'rgba(16,185,129,0.12)', color: '#10b981',
          name: '打字统计',
          ok: todayChars > 0 || totalChars > 0,
          pill: { cls: liveCpm > 0 ? 'active' : (totalChars > 0 ? 'ok' : 'muted'), txt: pillTxt },
          stat: `累计 ${totalChars.toLocaleString()} 字 · 点击查看速度与趋势`,
          title: '打开打字统计页面',
          action: `switchTab('stats')`,
        };
      })(),
    ];

    capGrid.innerHTML = caps.map(c => `
      <div class="cap-card ${c.pill.cls === 'cloud' ? 'need-dl' : ''}" title="${escHtml(c.title || '')}" onclick="${c.action}">
        <div class="cap-top">
          <div class="cap-ico" style="background:${c.bg};color:${c.color}">${c.ico}</div>
          <span class="status-pill ${c.pill.cls}">${escHtml(c.pill.txt)}</span>
        </div>
        <div>
          <div class="cap-name">${escHtml(c.name)}</div>
          <div class="cap-stat">${escHtml(c.stat)}</div>
        </div>
      </div>
    `).join('');
  }

  // Quick toggles on Home
  const inp = CFG.input;
  const isEnPunct = inp.punctuation_mode === 'english';
  const isTrad = inp.script_mode === 'traditional';

  const qPG = document.getElementById('quickPunctGlyph');
  const qPV = document.getElementById('quickPunctVal');
  if (qPG) qPG.textContent = isEnPunct ? ',.' : '，。';
  if (qPV) qPV.textContent = isEnPunct ? '英文标点' : '中文标点';

  const qSG = document.getElementById('quickScriptGlyph');
  const qSV = document.getElementById('quickScriptVal');
  if (qSG) qSG.textContent = isTrad ? '繁' : '简';
  if (qSV) qSV.textContent = isTrad ? '繁體中文' : '简体中文';

  const qAiTile = document.getElementById('quickAiTile');
  const qAiVal = document.getElementById('quickAiVal');
  if (qAiTile) qAiTile.classList.toggle('active', aiOn);
  if (qAiVal) qAiVal.textContent = aiOn ? '已开启' : (aiDl ? '已关闭' : '前往下载');
}

function toggleQuickPunct() {
  ensureInputCfg();
  const next = CFG.input.punctuation_mode === 'english' ? 'chinese' : 'english';
  setInputMode('punctuation_mode', next);
}

function toggleQuickScript() {
  ensureInputCfg();
  const next = CFG.input.script_mode === 'traditional' ? 'simplified' : 'traditional';
  setInputMode('script_mode', next);
}

function toggleQuickAi() {
  const aiDl = !!(PHASE3_AI_STATUS && PHASE3_AI_STATUS.model_downloaded && PHASE3_AI_STATUS.vocab_downloaded);
  if (!aiDl) {
    switchTab('smart');
    setSmartSubTab('ai');
    return;
  }
  togglePhase3AiFromCatalog(!(PHASE3_AI_CFG && PHASE3_AI_CFG.enabled));
}

function getRecommendedStarterStatus() {
  const bases = (CATALOG && CATALOG.dicts && CATALOG.dicts.base) || [];
  const zhRec = bases.find(b => b.id === 'rime_ice_zh') || bases.find(b => !String(b.id || '').startsWith('en_'));
  const enRec = bases.find(b => b.id === 'en_wanxiang') || bases.find(b => String(b.id || '').startsWith('en_'));
  const ngrams = [...((CATALOG && CATALOG.release_assets) || []), ...((CATALOG && CATALOG.ngram) || [])];
  const wordLm = ngrams.find(n => n.id === 'zh_trigram');

  const zhSet = new Set(((CFG && CFG.zh_dicts) || []).map(normPath));
  const enSet = new Set(((CFG && CFG.en_dicts) || []).map(normPath));
  const matchesList = (set, item) => {
    if (!item) return false;
    const lp = normPath(item.local_path);
    const rp = normPath(item.path);
    for (const v of set) if (v === lp || v === rp || v.endsWith('/' + rp)) return true;
    return false;
  };
  const matchesSlot = (slotVal, item) => {
    if (!item || !slotVal) return false;
    const cur = normPath(slotVal);
    const lp = normPath(item.local_path);
    const rp = normPath(item.path);
    return cur === lp || cur === rp || cur.endsWith('/' + rp);
  };

  const pending = [];
  if (zhRec && !matchesList(zhSet, zhRec)) {
    pending.push({
      item: zhRec,
      downloaded: !!zhRec.downloaded,
      run: () => toggleBaseDict(String(zhRec.path || '').replace(/\\/g, '/'), 'zh', true, false, !!zhRec.downloaded),
    });
  }
  if (enRec && !matchesList(enSet, enRec)) {
    pending.push({
      item: enRec,
      downloaded: !!enRec.downloaded,
      run: () => toggleBaseDict(String(enRec.path || '').replace(/\\/g, '/'), 'en', true, false, !!enRec.downloaded),
    });
  }
  if (wordLm && !matchesSlot(CFG && CFG.lm_bin, wordLm)) {
    pending.push({
      item: wordLm,
      downloaded: !!wordLm.downloaded,
      run: () => configNgram(String(wordLm.path || '').replace(/\\/g, '/'), 'lm_bin', true, false, !!wordLm.downloaded),
    });
  }

  const totalFound = (zhRec ? 1 : 0) + (enRec ? 1 : 0) + (wordLm ? 1 : 0);
  const needDownload = pending.filter(p => !p.downloaded).length;
  const needEnableOnly = pending.filter(p => p.downloaded).length;
  return { totalFound, pending, needDownload, needEnableOnly };
}

async function downloadRecommendedStarter() {
  if (!CATALOG || !CATALOG.manifest_exists) {
    await syncRemotePacks();
  }
  const { totalFound, pending, needDownload, needEnableOnly } = getRecommendedStarterStatus();
  if (totalFound === 0) {
    toast('未在目录中找到推荐资源，请先刷新云端清单', true);
    return;
  }
  if (!pending.length) {
    toast('推荐基础包已全部安装并启用，无需重复下载');
    return;
  }
  if (needDownload > 0) {
    DOCK_DISMISSED = false;
    toast(needEnableOnly > 0
      ? `正在下载 ${needDownload} 项缺失资源并启用 ${needEnableOnly} 项本地缓存`
      : `已将 ${needDownload} 项未下载的推荐资源加入下载队列`);
  } else {
    toast(`已跳过下载，正在启用 ${needEnableOnly} 项本地已缓存的推荐资源`);
  }
  pending.forEach(t => t.run());
}

// ============================================================================
// 2. INPUT HABITS & SHORTCUTS
// ============================================================================
function ensureInputCfg() {
  if (!CFG.input) {
    CFG.input = {
      punctuation_mode: 'chinese',
      numpad_decimal_always_english: false,
      period_after_digit_english: true,
      script_mode: 'simplified',
      inline_setting_candidates: true,
      show_corrected_preedit: true,
      expand_on_page: false,
      commit_on_symbol_while_composing: false,
      commit_raw_on_interrupt: false,
      shortcuts: { toggle_input_mode: 'shift', toggle_punctuation_mode: '', toggle_script_mode: '', open_toolbox: '' },
    };
  }
  if (typeof CFG.input.numpad_decimal_always_english !== 'boolean') {
    CFG.input.numpad_decimal_always_english = false;
  }
  if (typeof CFG.input.period_after_digit_english !== 'boolean') {
    CFG.input.period_after_digit_english = true;
  }
  if (typeof CFG.input.expand_on_page !== 'boolean') {
    CFG.input.expand_on_page = false;
  }
  if (typeof CFG.input.commit_on_symbol_while_composing !== 'boolean') {
    CFG.input.commit_on_symbol_while_composing = false;
  }
  if (typeof CFG.input.commit_raw_on_interrupt !== 'boolean') {
    CFG.input.commit_raw_on_interrupt = false;
  }
  if (!CFG.input.shortcuts) {
    CFG.input.shortcuts = { toggle_input_mode: 'shift', toggle_punctuation_mode: '', toggle_script_mode: '', open_toolbox: '' };
  }
}

function renderKeycapsHtml(combo) {
  const s = String(combo || '').trim();
  if (!s) return '<span style="font-size:11.5px;color:var(--muted)">未绑定</span>';
  const pretty = k => {
    const map = { ctrl: 'Ctrl', lctrl: 'Left Ctrl', rctrl: 'Right Ctrl', shift: 'Shift', lshift: 'Left Shift', rshift: 'Right Shift', alt: 'Alt', lalt: 'Left Alt', ralt: 'Right Alt', space: 'Space' };
    return map[k.toLowerCase()] || k.toUpperCase();
  };
  return s.split('+').filter(Boolean).map(p => `<kbd>${escHtml(pretty(p))}</kbd>`).join('<span style="color:var(--muted);font-size:11px;font-weight:700">+</span>');
}

function renderInputHabits() {
  ensureInputCfg();
  const inp = CFG.input;
  const pz = document.getElementById('btnPunctZh');
  const pe = document.getElementById('btnPunctEn');
  if (pz && pe) {
    pz.classList.toggle('active', inp.punctuation_mode !== 'english');
    pe.classList.toggle('active', inp.punctuation_mode === 'english');
  }
  const ss = document.getElementById('btnScriptSimp');
  const st = document.getElementById('btnScriptTrad');
  if (ss && st) {
    ss.classList.toggle('active', inp.script_mode !== 'traditional');
    st.classList.toggle('active', inp.script_mode === 'traditional');
  }
  const chkNumDot = document.getElementById('chkNumpadDecimalEn');
  if (chkNumDot) chkNumDot.checked = !!inp.numpad_decimal_always_english;
  const chkDigitDot = document.getElementById('chkPeriodAfterDigitEn');
  if (chkDigitDot) chkDigitDot.checked = inp.period_after_digit_english !== false;
  const chk = document.getElementById('chkInlineSettingCands');
  if (chk) chk.checked = inp.inline_setting_candidates !== false;
  const chkCorr = document.getElementById('chkShowCorrectedPreedit');
  if (chkCorr) chkCorr.checked = inp.show_corrected_preedit !== false;
  const chkExpand = document.getElementById('chkExpandOnPage');
  if (chkExpand) chkExpand.checked = !!inp.expand_on_page;
  const chkCommitSym = document.getElementById('chkCommitOnSymbol');
  if (chkCommitSym) chkCommitSym.checked = !!inp.commit_on_symbol_while_composing;
  const chkCommitInt = document.getElementById('chkCommitRawOnInterrupt');
  if (chkCommitInt) chkCommitInt.checked = !!inp.commit_raw_on_interrupt;

  const sc = inp.shortcuts || {};
  const setSc = (inId, prevId, val) => {
    const el = document.getElementById(inId);
    if (el && document.activeElement !== el) el.value = val || '';
    const pv = document.getElementById(prevId);
    if (pv) pv.innerHTML = renderKeycapsHtml(val);
  };
  setSc('scToggleInput', 'scPreviewInput', sc.toggle_input_mode);
  setSc('scTogglePunct', 'scPreviewPunct', sc.toggle_punctuation_mode);
  setSc('scToggleScript', 'scPreviewScript', sc.toggle_script_mode);
  setSc('scOpenToolbox', 'scPreviewToolbox', sc.open_toolbox);
  updateToolboxShortcutHints();
}

async function setInputModeInstant(field, val) {
  ensureInputCfg();
  const prevVal = CFG.input[field];
  CFG.input[field] = val;
  renderHome();
  renderInputHabits();
  setSyncStateUI('syncing');
  try {
    const res = await fetch('/api/input_state', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ [field]: val }),
    });
    const data = await res.json();
    if (data && data.ok) {
      LAST_SERVER_INPUT[field] = val;
      patchSavedSnapshotInput(field, val);
      const rawEl = document.getElementById('rawJsonBox');
      if (rawEl && document.activeElement !== rawEl) refreshRawJson();
      if (!AUTO_SYNC_IN_FLIGHT && !AUTO_SYNC_TIMER && !isDirty()) setSyncStateUI('synced');
    } else {
      CFG.input[field] = prevVal;
      renderHome();
      renderInputHabits();
      setSyncStateUI('error', (data && data.error) || '应用设置失败');
      toast((data && data.error) || '应用设置失败', true);
    }
  } catch (e) {
    CFG.input[field] = prevVal;
    renderHome();
    renderInputHabits();
    setSyncStateUI('error', e.message);
    toast('连接后台失败：' + e.message, true);
  }
}

function setInputMode(field, val) { setInputModeInstant(field, val); }

function setShortcutValue(field, val, immediate = false) {
  ensureInputCfg();
  CFG.input.shortcuts[field] = (val || '').trim().toLowerCase();
  const prevMap = { toggle_input_mode: 'scPreviewInput', toggle_punctuation_mode: 'scPreviewPunct', toggle_script_mode: 'scPreviewScript', open_toolbox: 'scPreviewToolbox' };
  const pv = document.getElementById(prevMap[field]);
  if (pv) pv.innerHTML = renderKeycapsHtml(CFG.input.shortcuts[field]);
  if (field === 'open_toolbox') updateToolboxShortcutHints();
  markDirty(immediate ? 0 : 350);
}

let activeShortcutCleanup = null;
function startShortcutRecord(field, inputId, btnId) {
  if (activeShortcutCleanup) { activeShortcutCleanup(); activeShortcutCleanup = null; }
  const btn = document.getElementById(btnId);
  const inp = document.getElementById(inputId);
  if (!btn || !inp) return;

  btn.textContent = '请按键…';
  btn.classList.add('btn-primary');

  let loneMod = null;
  const modKeyName = e => (e.key === 'Control' ? 'ctrl' : e.key === 'Shift' ? 'shift' : e.key === 'Alt' ? 'alt' : null);
  const normMainKey = e => {
    if (e.key === ' ') return 'space';
    if (e.key.length === 1) return e.key.toLowerCase();
    const map = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', PageUp: 'pageup', PageDown: 'pagedown', Tab: 'tab', Enter: 'enter', Backspace: 'backspace' };
    if (map[e.key]) return map[e.key];
    if (/^F([1-9]|1[0-2])$/i.test(e.key)) return e.key.toLowerCase();
    return null;
  };

  const cleanup = () => {
    window.removeEventListener('keydown', onDown, true);
    window.removeEventListener('keyup', onUp, true);
    btn.textContent = '录制';
    btn.classList.remove('btn-primary');
    activeShortcutCleanup = null;
  };

  const onDown = e => {
    e.preventDefault(); e.stopPropagation();
    if (e.key === 'Escape') { cleanup(); return; }
    const mk = modKeyName(e);
    if (mk) {
      if (!e.repeat) {
        const modsHeld = (e.ctrlKey ? 1 : 0) + (e.shiftKey ? 1 : 0) + (e.altKey ? 1 : 0);
        loneMod = (modsHeld === 1) ? mk : null;
      }
      return;
    }
    loneMod = null;
    const k = normMainKey(e);
    if (!k) return;
    const parts = [];
    if (e.ctrlKey) parts.push('ctrl');
    if (e.altKey) parts.push('alt');
    if (e.shiftKey) parts.push('shift');
    parts.push(k);
    const combo = parts.join('+');
    setShortcutValue(field, combo, true);
    renderInputHabits();
    cleanup();
    toast('已绑定快捷键：' + combo);
  };

  const onUp = e => {
    const mk = modKeyName(e);
    if (mk && loneMod === mk) {
      e.preventDefault(); e.stopPropagation();
      setShortcutValue(field, mk, true);
      renderInputHabits();
      cleanup();
      toast('已绑定单按快捷键：' + mk);
    }
  };

  window.addEventListener('keydown', onDown, true);
  window.addEventListener('keyup', onUp, true);
  activeShortcutCleanup = cleanup;
}

// ============================================================================
// 3. SHUANGPIN & NUMBER / SYMBOL MAPS
// ============================================================================
function activeSpScheme() {
  if (CFG.custom_shuangpin) return CFG.custom_shuangpin;
  if (PRESETS && PRESETS.shuangpin && PRESETS.shuangpin[CFG.shuangpin_scheme]) {
    return PRESETS.shuangpin[CFG.shuangpin_scheme];
  }
  return { name: '', initials: {}, finals: {}, zero_initial: {} };
}

function renderShuangpin() {
  const sel = document.getElementById('spSchemeSelect');
  const spPresets = (PRESETS && PRESETS.shuangpin) || {};
  const presetKeys = Object.keys(spPresets);
  const ordered = ['xiaohe', 'ziranma', 'microsoft', 'sougou', 'abc', ...presetKeys.filter(k => !['xiaohe', 'ziranma', 'microsoft', 'sougou', 'abc'].includes(k))]
    .filter(k => spPresets[k]);

  if (!ordered.length) {
    sel.innerHTML = '<option value="">尚未下载双拼方案</option>';
    sel.value = '';
  } else {
    sel.innerHTML = ordered.map(k => `<option value="${escAttr(k)}">${escHtml(SCHEME_LABELS[k] || k)}</option>`).join('');
    const curName = (CFG.custom_shuangpin && spPresets[CFG.custom_shuangpin.name])
      ? CFG.custom_shuangpin.name
      : (spPresets[CFG.shuangpin_scheme] ? CFG.shuangpin_scheme : ordered[0]);
    sel.value = curName;
  }

  const scheme = activeSpScheme();
  const hasScheme = scheme && scheme.initials && Object.keys(scheme.initials).length > 0;
  const isCustom = !!CFG.custom_shuangpin && hasScheme && (!spPresets[CFG.custom_shuangpin.name] || String(CFG.custom_shuangpin.name).startsWith('custom'));
  document.getElementById('useCustomSp').checked = isCustom;

  const kb = document.getElementById('spKeyboard');
  kb.innerHTML = '';
  if (!hasScheme) {
    kb.innerHTML = `
      <div class="empty-card" style="border:none;background:transparent;padding:22px 12px">
        <div class="empty-title">尚未安装双拼方案</div>
        <div class="empty-sub">支持小鹤、自然码、微软、搜狗与智能ABC，按需下载</div>
        <button class="btn btn-sm btn-primary" onclick="switchTab('resources');setResourceSubTab('schemes')">前往下载双拼方案</button>
      </div>`;
    document.getElementById('zeroInitialList').innerHTML = '<span style="font-size:12px;color:var(--muted)">暂无</span>';
    return;
  }

  const rows = [
    ['q','w','e','r','t','y','u','i','o','p'],
    ['a','s','d','f','g','h','j','k','l',';'],
    ['z','x','c','v','b','n','m'],
  ];
  for (const row of rows) {
    const rdiv = document.createElement('div');
    rdiv.className = 'kb-row';
    for (const k of row) {
      const init = (scheme.initials && scheme.initials[k]) || '';
      const fins = ((scheme.finals && scheme.finals[k]) || []).join(' ');
      const el = document.createElement('div');
      el.className = 'kb-key' + (selectedSpKey === k ? ' selected' : '');
      el.innerHTML = `<div class="kb-key-top"><span>${k.toUpperCase()}</span><span class="kb-key-init">${escHtml(init)}</span></div><div class="kb-key-fin">${escHtml(fins || '—')}</div>`;
      el.onclick = () => selectSpKey(k);
      rdiv.appendChild(el);
    }
    kb.appendChild(rdiv);
  }

  const zlist = document.getElementById('zeroInitialList');
  zlist.innerHTML = '';
  Object.entries(scheme.zero_initial || {}).sort().forEach(([k, v]) => {
    const span = document.createElement('span');
    span.className = 'chip';
    span.innerHTML = `<strong>${escHtml(k)}</strong> → ${escHtml(v)}` + (isCustom ? ` <button onclick="delZeroInitial(${jsArg(k)})">×</button>` : '');
    zlist.appendChild(span);
  });
}

function onSchemeSelectChange() {
  const val = document.getElementById('spSchemeSelect').value;
  if (!val || !PRESETS || !PRESETS.shuangpin || !PRESETS.shuangpin[val]) return;
  CFG.shuangpin_scheme = val;
  CFG.custom_shuangpin = structuredClone(PRESETS.shuangpin[val]);
  if (document.getElementById('useCustomSp').checked) CFG.custom_shuangpin.name = 'custom_' + val;
  markDirty();
  renderShuangpin();
}

function toggleCustomSp() {
  const checked = document.getElementById('useCustomSp').checked;
  if (checked) {
    CFG.custom_shuangpin = structuredClone(activeSpScheme());
    CFG.custom_shuangpin.name = 'custom_' + (CFG.shuangpin_scheme || 'scheme');
  } else {
    if (PRESETS && PRESETS.shuangpin && PRESETS.shuangpin[CFG.shuangpin_scheme]) {
      CFG.custom_shuangpin = structuredClone(PRESETS.shuangpin[CFG.shuangpin_scheme]);
    }
    document.getElementById('spKeyEditor').style.display = 'none';
  }
  markDirty();
  renderShuangpin();
}

function selectSpKey(k) {
  selectedSpKey = k;
  const scheme = activeSpScheme();
  if (!CFG.custom_shuangpin) {
    CFG.custom_shuangpin = structuredClone(scheme);
    CFG.custom_shuangpin.name = 'custom';
    document.getElementById('useCustomSp').checked = true;
  }
  document.getElementById('spKeyEditor').style.display = 'flex';
  document.getElementById('spEditKeyLabel').textContent = '按键 ' + k.toUpperCase();
  document.getElementById('spEditInit').value = CFG.custom_shuangpin.initials[k] || '';
  document.getElementById('spEditFinals').value = (CFG.custom_shuangpin.finals[k] || []).join(',');
  renderShuangpin();
}

function applySpKeyEdit() {
  if (!selectedSpKey || !CFG.custom_shuangpin) return;
  const init = document.getElementById('spEditInit').value.trim();
  const fins = document.getElementById('spEditFinals').value.split(',').map(s => s.trim()).filter(Boolean);
  if (init) CFG.custom_shuangpin.initials[selectedSpKey] = init;
  else delete CFG.custom_shuangpin.initials[selectedSpKey];
  if (fins.length) CFG.custom_shuangpin.finals[selectedSpKey] = fins;
  else delete CFG.custom_shuangpin.finals[selectedSpKey];
  markDirty();
  renderShuangpin();
}

function addZeroInitial() {
  const k = document.getElementById('newZeroKey').value.trim().toLowerCase();
  const v = document.getElementById('newZeroVal').value.trim().toLowerCase();
  if (k.length !== 2 || !v) return toast('请输入 2 位键码与目标音节', true);
  if (!CFG.custom_shuangpin) {
    CFG.custom_shuangpin = structuredClone(activeSpScheme());
    CFG.custom_shuangpin.name = 'custom';
  }
  CFG.custom_shuangpin.zero_initial[k] = v;
  document.getElementById('newZeroKey').value = '';
  document.getElementById('newZeroVal').value = '';
  markDirty();
  renderShuangpin();
}

function delZeroInitial(k) {
  if (!CFG.custom_shuangpin) return;
  delete CFG.custom_shuangpin.zero_initial[k];
  markDirty();
  renderShuangpin();
}

function isNumberPresetActive(p) {
  if (!CFG || !p || !p.number_map) return false;
  if (canonicalJson(CFG.number_map || {}) !== canonicalJson(p.number_map || {})) return false;
  if (typeof p.allow_literal_digits === 'boolean') return !!CFG.allow_literal_digits === !!p.allow_literal_digits;
  return true;
}

function isSymbolPresetActive(p) {
  if (!CFG || !p || !p.symbol_map) return false;
  return canonicalJson(CFG.symbol_map || {}) === canonicalJson(p.symbol_map || {});
}

function applyNumberPreset(id) {
  const p = PRESETS.number_maps && PRESETS.number_maps[id];
  if (!p) return;
  CFG.number_map = structuredClone(p.number_map);
  if (typeof p.allow_literal_digits === 'boolean') CFG.allow_literal_digits = p.allow_literal_digits;
  markDirty();
  renderMaps();
  toast('已套用：' + (NUM_PRESET_LABELS[id] || id));
}

function applySymbolPreset(id) {
  const p = PRESETS.symbol_maps && PRESETS.symbol_maps[id];
  if (!p) return;
  CFG.symbol_map = structuredClone(p.symbol_map);
  markDirty();
  renderMaps();
  toast('已套用：' + (SYM_PRESET_LABELS[id] || id));
}

function renderMaps() {
  const npWrap = document.getElementById('numberPresetBtns');
  if (npWrap) {
    const nmaps = (PRESETS && PRESETS.number_maps) || {};
    const entries = Object.entries(nmaps);
    npWrap.innerHTML = entries.length
      ? entries.map(([id, p]) => {
          const active = isNumberPresetActive(p);
          const lbl = NUM_PRESET_LABELS[id] || id;
          return active
            ? `<button class="btn btn-xs btn-active" disabled>${escHtml(lbl)} ✓</button>`
            : `<button class="btn btn-xs" onclick="applyNumberPreset(${jsArg(id)})">${escHtml(lbl)}</button>`;
        }).join('')
      : `<button class="btn btn-xs btn-soft" onclick="switchTab('resources');setResourceSubTab('schemes')">☁ 下载预设</button>`;
  }

  const spWrap = document.getElementById('symbolPresetBtns');
  if (spWrap) {
    const smaps = (PRESETS && PRESETS.symbol_maps) || {};
    const entries = Object.entries(smaps);
    spWrap.innerHTML = entries.length
      ? entries.map(([id, p]) => {
          const active = isSymbolPresetActive(p);
          const lbl = SYM_PRESET_LABELS[id] || id;
          return active
            ? `<button class="btn btn-xs btn-active" disabled>${escHtml(lbl)} ✓</button>`
            : `<button class="btn btn-xs" onclick="applySymbolPreset(${jsArg(id)})">${escHtml(lbl)}</button>`;
        }).join('')
      : `<button class="btn btn-xs btn-soft" onclick="switchTab('resources');setResourceSubTab('schemes')">☁ 下载预设</button>`;
  }

  document.getElementById('allowLiteralDigits').checked = !!CFG.allow_literal_digits;
  const nlist = document.getElementById('numberMapList');
  nlist.innerHTML = '';
  const numEntries = Object.entries(CFG.number_map || {}).sort();
  if (!numEntries.length) {
    nlist.innerHTML = '<span style="font-size:12px;color:var(--muted)">暂未配置字母数字映射</span>';
  } else {
    numEntries.forEach(([k, v]) => {
      const chip = document.createElement('span');
      chip.className = 'chip';
      chip.innerHTML = `<strong>${escHtml(k)}</strong> → ${escHtml(v)} <button onclick="delete CFG.number_map[${jsArg(k)}];markDirty();renderMaps()">×</button>`;
      nlist.appendChild(chip);
    });
  }

  const tbody = document.getElementById('symbolTableBody');
  tbody.innerHTML = '';
  const symEntries = Object.entries(CFG.symbol_map || {}).sort();
  if (!symEntries.length) {
    tbody.innerHTML = '<tr><td colspan="3" style="text-align:center;color:var(--muted);padding:18px">暂未配置符号映射</td></tr>';
  } else {
    symEntries.forEach(([k, arr]) => {
      const tr = document.createElement('tr');
      const chipsHtml = arr.map((sym, idx) =>
        `<span class="chip">${escHtml(sym)}<button onclick="removeSymItem(${jsArg(k)}, ${idx})">×</button></span>`
      ).join('');
      tr.innerHTML = `
        <td><kbd>${escHtml(k)}</kbd></td>
        <td><div class="chip-list">${chipsHtml}</div></td>
        <td>
          <div style="display:flex;gap:5px">
            <input type="text" placeholder="+符号" style="width:74px;padding:4px 7px" onkeydown="if(event.key==='Enter') appendSymItem(${jsArg(k)}, this)" />
            <button class="btn btn-xs btn-danger" onclick="delete CFG.symbol_map[${jsArg(k)}];markDirty();renderMaps()">删除</button>
          </div>
        </td>`;
      tbody.appendChild(tr);
    });
  }
}

function addNumberMap() {
  const k = document.getElementById('newNumKey').value.trim().toLowerCase();
  const v = document.getElementById('newNumVal').value.trim();
  if (k.length !== 1 || v.length !== 1) return toast('请输入单字符按键与数字', true);
  CFG.number_map[k] = v;
  document.getElementById('newNumKey').value = '';
  document.getElementById('newNumVal').value = '';
  markDirty();
  renderMaps();
}

function addSymbolKey() {
  const k = document.getElementById('newSymKey').value.trim().toLowerCase();
  const vals = document.getElementById('newSymVals').value.trim().split(/\s+/).filter(Boolean);
  if (!k || !vals.length) return toast('请输入按键和至少一个符号', true);
  CFG.symbol_map[k] = vals;
  document.getElementById('newSymKey').value = '';
  document.getElementById('newSymVals').value = '';
  markDirty();
  renderMaps();
}

function removeSymItem(k, idx) {
  CFG.symbol_map[k].splice(idx, 1);
  if (CFG.symbol_map[k].length === 0) delete CFG.symbol_map[k];
  markDirty();
  renderMaps();
}

function appendSymItem(k, input) {
  const v = input.value.trim();
  if (!v) return;
  if (!CFG.symbol_map[k].includes(v)) CFG.symbol_map[k].push(v);
  input.value = '';
  markDirty();
  renderMaps();
}

// ============================================================================
// 4. SMART: PHASE 3 AI, TYPO & USER PROFILE
// ============================================================================
function normalizePhase3Variant(v) {
  const low = String(v || '').trim().toLowerCase();
  const is28 = low.includes('28m');
  const isQ4 = low.includes('q4');
  if (is28 && isQ4) return '28m_q4';
  if (is28) return '28m_int8';
  if (isQ4) return '14m_q4';
  return '14m_int8';
}

function splitPhase3Variant(v) {
  const norm = normalizePhase3Variant(v);
  return {
    size: norm.startsWith('28m') ? '28m' : '14m',
    quant: norm.endsWith('q4') ? 'q4' : 'int8',
  };
}

function phase3MetaForVariant(v) {
  const norm = normalizePhase3Variant(v);
  const table = {
    '14m_int8': { id: 'zime_nlm_14m_int8', rel: 'models/zime_nlm_14m_int8.znlm', sizeHint: '13.0 MB', label: '14M INT8' },
    '14m_q4':   { id: 'zime_nlm_14m_q4',   rel: 'models/zime_nlm_14m_q4.znlm',   sizeHint: '8.3 MB',  label: '14M Q4_0' },
    '28m_int8': { id: 'zime_nlm_28m_int8', rel: 'models/zime_nlm_28m_int8.znlm', sizeHint: '27.1 MB', label: '28M INT8' },
    '28m_q4':   { id: 'zime_nlm_28m_q4',   rel: 'models/zime_nlm_28m_q4.znlm',   sizeHint: '16.3 MB', label: '28M Q4_0' },
  };
  const base = table[norm] || table['14m_int8'];
  const arr = (typeof CATALOG !== 'undefined' && CATALOG && CATALOG.release_assets) || [];
  const cat = arr.find(it => it && (it.id === base.id || normPath(it.path) === base.rel));
  if (cat) {
    const dynSize = cat.size_bytes ? `${(cat.size_bytes / (1024 * 1024)).toFixed(1)} MB` : base.sizeHint;
    const verMatch = String(`${cat.title || ''} ${cat.description || ''}`).match(/\bv\d+(?:\.\d+)+\b/i);
    const verSuffix = verMatch ? ` ${verMatch[0]}` : '';
    return { ...base, sizeHint: dynSize, label: `${base.label}${verSuffix}`, title: cat.title || base.label, description: cat.description || '' };
  }
  return base;
}

function getSelectedPhase3Variant() {
  const selSize = document.getElementById('selPhase3Size');
  const selQuant = document.getElementById('selPhase3Quant');
  if (selSize && selQuant) {
    return normalizePhase3Variant(`${selSize.value}_${selQuant.value}`);
  }
  return normalizePhase3Variant(PHASE3_AI_CFG && PHASE3_AI_CFG.model_variant);
}

function phase3VariantForItem(item) {
  const id = String((item && item.id) || '').toLowerCase();
  const path = String((item && item.path) || '').toLowerCase();
  const s = `${id} ${path}`;
  return normalizePhase3Variant(s);
}

function phase3RelPathForVariant(variant) {
  return phase3MetaForVariant(variant).rel;
}

function isPhase3VariantDownloading(variant) {
  const rel = phase3RelPathForVariant(variant);
  return ACTIVE_DOWNLOADS.has(rel) || !!activeDownloadForRel(rel);
}

function getPhase3CatalogAsset(variant) {
  const meta = phase3MetaForVariant(variant || getSelectedPhase3Variant());
  const arr = (CATALOG && CATALOG.release_assets) || [];
  return arr.find(it => it && (it.id === meta.id || normPath(it.path) === meta.rel)) || null;
}

async function refreshPhase3Ai() {
  try {
    const r = await fetch('/api/ai');
    const d = await r.json();
    if (!d.ok) return;
    const ai = d.ai || {};
    const st = d.status || {};
    PHASE3_AI_CFG = ai;
    PHASE3_AI_STATUS = st;

    const chkEn = document.getElementById('chkPhase3Enabled');
    const selSize = document.getElementById('selPhase3Size');
    const selQuant = document.getElementById('selPhase3Quant');
    const inpM = document.getElementById('inpPhase3Model');
    const chkH = document.getElementById('chkPhase3CollectHard');
    const badge = document.getElementById('phase3AiBadge');
    const info = document.getElementById('phase3AiStatusText');
    const btnGo = document.getElementById('btnGoPhase3Resource');

    const variant = normalizePhase3Variant(ai.model_variant);
    const { size, quant } = splitPhase3Variant(variant);
    const sizeHint = phase3MetaForVariant(variant).sizeHint;
    const downloaded = !!(st.model_downloaded && st.vocab_downloaded);
    const catAsset = getPhase3CatalogAsset(variant);
    const hasUpdate = downloaded && !!(catAsset && catAsset.has_update);
    const varDownloading = isPhase3VariantDownloading(variant);

    if (chkEn) chkEn.checked = !!ai.enabled;
    if (selSize && document.activeElement !== selSize) selSize.value = size;
    if (selQuant && document.activeElement !== selQuant) selQuant.value = quant;
    if (inpM && document.activeElement !== inpM) inpM.value = ai.model_path || '';
    if (chkH) chkH.checked = !!ai.collect_hard_examples;

    if (badge) {
      if (!downloaded && !st.ready) { badge.className = 'status-pill cloud'; badge.textContent = `☁ 需下载 ${sizeHint}`; }
      else if (!ai.enabled) { badge.className = 'status-pill muted'; badge.textContent = '已下载 · 未启用'; }
      else if (st.ready) {
        badge.className = 'status-pill ai';
        const recent = Array.isArray(st.recent_latencies_ms) ? st.recent_latencies_ms : [];
        const hasAvg = recent.length > 0;
        badge.textContent = `运行中 · ${hasAvg ? '近5次均耗 ' + st.avg_latency_ms + 'ms' : (st.model_size_mb ? st.model_size_mb + ' MB' : '就绪')}`;
        badge.title = hasAvg ? `最近 ${recent.length} 次推理耗时: [${recent.join(', ')}] ms` : '等待首次推理';
      }
      else if (st.last_error) { badge.className = 'status-pill err'; badge.textContent = '异常'; }
      else { badge.className = 'status-pill active'; badge.textContent = '加载中…'; }
    }
    if (btnGo) {
      if (!downloaded) {
        btnGo.textContent = varDownloading ? '下载中…' : `☁ 下载并启用模型 (${sizeHint})`;
        btnGo.className = 'btn btn-sm btn-primary';
        btnGo.disabled = varDownloading;
      } else if (hasUpdate) {
        btnGo.textContent = varDownloading ? '更新中…' : '发现新版本 · 立即更新';
        btnGo.className = 'btn btn-sm btn-amber';
        btnGo.disabled = varDownloading;
      } else {
        btnGo.textContent = '在资源中心管理';
        btnGo.className = 'btn btn-sm btn-soft';
        btnGo.disabled = false;
      }
    }
    if (info) {
      const mShow = st.resolved_model || '尚未下载模型';
      const recent = Array.isArray(st.recent_latencies_ms) ? st.recent_latencies_ms : [];
      const latPart = recent.length > 0
        ? ` · 近${recent.length}次均耗 ${st.avg_latency_ms}ms（末次 ${st.last_latency_ms}ms）`
        : '';
      const errPart = st.last_error ? ` · <span style="color:var(--danger)">${escHtml(st.last_error)}</span>` : '';
      info.innerHTML = `${escHtml(mShow)} · 累计建议 ${st.requests_ok || 0} 次${latPart}${errPart}`;
    }
    renderHome();
    renderDictPacks();
  } catch (_) {}
}

function renderPhase3AiStatusOnly() {
  const ai = PHASE3_AI_CFG || {};
  const st = PHASE3_AI_STATUS || {};
  const badge = document.getElementById('phase3AiBadge');
  const info = document.getElementById('phase3AiStatusText');
  const variant = normalizePhase3Variant(ai.model_variant);
  const sizeHint = phase3MetaForVariant(variant).sizeHint;
  const downloaded = !!(st.model_downloaded && st.vocab_downloaded);
  if (badge) {
    if (!downloaded && !st.ready) { badge.className = 'status-pill cloud'; badge.textContent = `☁ 需下载 ${sizeHint}`; }
    else if (!ai.enabled) { badge.className = 'status-pill muted'; badge.textContent = '已下载 · 未启用'; }
    else if (st.ready) {
      badge.className = 'status-pill ai';
      const recent = Array.isArray(st.recent_latencies_ms) ? st.recent_latencies_ms : [];
      const hasAvg = recent.length > 0;
      badge.textContent = `运行中 · ${hasAvg ? '近5次均耗 ' + st.avg_latency_ms + 'ms' : (st.model_size_mb ? st.model_size_mb + ' MB' : '就绪')}`;
      badge.title = hasAvg ? `最近 ${recent.length} 次推理耗时: [${recent.join(', ')}] ms` : '等待首次推理';
    }
    else if (st.last_error) { badge.className = 'status-pill err'; badge.textContent = '异常'; }
    else { badge.className = 'status-pill active'; badge.textContent = '加载中…'; }
  }
  if (info) {
    const mShow = st.resolved_model || '尚未下载模型';
    const recent = Array.isArray(st.recent_latencies_ms) ? st.recent_latencies_ms : [];
    const latPart = recent.length > 0
      ? ` · 近${recent.length}次均耗 ${st.avg_latency_ms}ms（末次 ${st.last_latency_ms}ms）`
      : '';
    const errPart = st.last_error ? ` · <span style="color:var(--danger)">${escHtml(st.last_error)}</span>` : '';
    info.innerHTML = `${escHtml(mShow)} · 累计建议 ${st.requests_ok || 0} 次${latPart}${errPart}`;
  }
}

function startStatsIdleTimer() {
  stopStatsIdleTimer();
  STATS_POLL_TIMER = setInterval(() => {
    if (ACTIVE_TAB === 'stats') refreshTypingStats(false);
  }, 3000);
}

function stopStatsIdleTimer() {
  if (STATS_POLL_TIMER) {
    clearInterval(STATS_POLL_TIMER);
    STATS_POLL_TIMER = null;
  }
}

function formatActiveDuration(secs) {
  const s = Math.max(0, Math.floor(Number(secs || 0)));
  if (s < 60) return `${s} 秒`;
  const m = Math.floor(s / 60);
  const rs = s % 60;
  if (m < 60) return rs > 0 ? `${m} 分 ${rs} 秒` : `${m} 分钟`;
  const h = Math.floor(m / 60);
  const rm = m % 60;
  return rm > 0 ? `${h} 小时 ${rm} 分` : `${h} 小时`;
}

function formatStatsDateTime(ts) {
  const n = Number(ts || 0);
  if (!n) return '—';
  const d = new Date(n * 1000);
  const pad = v => String(v).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function renderTypingStatsPage() {
  const ts = TYPING_STATS || {};
  const todayDate = ts.today_date || '';
  const todayChars = Number(ts.today_chars_all_devices || 0);
  const todayCommits = Number(ts.today_commits_all_devices || 0);
  const totalChars = Number(ts.total_chars_all_devices || 0);
  const totalCommits = Number(ts.total_commits_all_devices || 0);
  const devCnt = Number(ts.device_count || 1);
  const activeSecs = Number(ts.today_active_secs || 0);
  const liveCpm = Number(ts.live_cpm || 0);
  const avgCpm = Number(ts.today_avg_cpm || 0);
  const peakCpm = Number(ts.today_peak_cpm || 0);

  const setText = (id, txt) => { const el = document.getElementById(id); if (el) el.textContent = txt; };
  setText('statsDateSub', todayDate ? `${todayDate} · 实时统计本机与全设备输入情况` : '实时统计本机与全设备输入情况');
  setText('statsTodayChars', todayChars.toLocaleString());
  setText('statsTodayCommits', `今日上屏 ${todayCommits.toLocaleString()} 次`);
  setText('statsLiveCpm', liveCpm.toLocaleString());
  setText('statsLiveMeta', liveCpm > 0 ? '近 60 秒滑动窗口实时计算' : '停顿超过 15 秒自动归零');
  setText('statsAvgCpm', avgCpm.toLocaleString());
  setText('statsActiveDur', `活跃时长 ${formatActiveDuration(activeSecs)}`);
  setText('statsPeakCpm', peakCpm.toLocaleString());
  setText('statsTotalSub', `全设备累计 ${totalChars.toLocaleString()} 字`);
  setText('statsAllTotalPill', `累计 ${totalChars.toLocaleString()} 字`);
  setText('statsDeviceSummary', `共 ${devCnt} 台设备 · 累计上屏 ${totalCommits.toLocaleString()} 次`);

  const livePill = document.getElementById('statsLiveStatePill');
  if (livePill) {
    livePill.className = liveCpm > 0 ? 'status-pill active' : 'status-pill muted';
    livePill.textContent = liveCpm > 0 ? '打字中' : '空闲';
  }

  const chart = document.getElementById('statsTrendChart');
  const days = Array.isArray(ts.recent_days) ? ts.recent_days : [];
  if (chart) {
    if (!days.length) {
      chart.innerHTML = `<div class="stats-empty">暂无每日趋势数据</div>`;
    } else {
      const maxChars = Math.max(1, ...days.map(d => Number(d.chars || 0)));
      const sum14 = days.reduce((acc, d) => acc + Number(d.chars || 0), 0);
      const peakDay = days.reduce((best, d) => Number(d.chars || 0) > Number(best.chars || 0) ? d : best, days[0]);
      setText('statsTrendPeak', `单日最高 ${Number(peakDay.chars || 0).toLocaleString()} 字`);
      setText('statsTrendSummary', `近 ${days.length} 天合计 ${sum14.toLocaleString()} 字 · 日均 ${Math.round(sum14 / days.length).toLocaleString()} 字`);
      chart.innerHTML = `<div class="stats-bars">${days.map(d => {
        const c = Number(d.chars || 0);
        const hPct = c > 0 ? Math.max(6, Math.round((c / maxChars) * 100)) : 2;
        const isToday = d.date === todayDate;
        const shortDate = String(d.date || '').slice(5);
        const tip = `${d.date}\n输入: ${c.toLocaleString()} 字\n上屏: ${Number(d.commits || 0).toLocaleString()} 次\n活跃: ${formatActiveDuration(d.active_secs)}\n均速: ${Number(d.avg_cpm || 0)} 字/分\n峰值: ${Number(d.peak_cpm || 0)} 字/分`;
        return `
          <div class="stats-bar-col ${isToday ? 'today' : ''} ${c === 0 ? 'zero' : ''}" title="${escHtml(tip)}">
            <div class="stats-bar-val mono">${c > 0 ? (c >= 1000 ? `${(c / 1000).toFixed(1)}k` : c) : ''}</div>
            <div class="stats-bar-track">
              <div class="stats-bar-fill" style="height:${hPct}%"></div>
            </div>
            <div class="stats-bar-label mono">${isToday ? '今日' : escHtml(shortDate)}</div>
          </div>`;
      }).join('')}</div>`;
    }
  }

  const devList = document.getElementById('statsDeviceList');
  if (devList) {
    const devMap = ts.devices || {};
    const entries = Object.entries(devMap).sort((a, b) => {
      const aCur = a[0] === ts.current_device_id ? 1 : 0;
      const bCur = b[0] === ts.current_device_id ? 1 : 0;
      if (aCur !== bCur) return bCur - aCur;
      return Number((b[1] || {}).total_chars || 0) - Number((a[1] || {}).total_chars || 0);
    });
    if (!entries.length) {
      devList.innerHTML = `<div class="stats-empty">暂无设备统计记录</div>`;
    } else {
      devList.innerHTML = entries.map(([id, d]) => {
        const isCur = id === ts.current_device_id;
        const tb = (d.daily && todayDate && d.daily[todayDate]) ? d.daily[todayDate] : {};
        const dToday = Number(tb.chars || 0);
        const dTotal = Number(d.total_chars || 0);
        const dCommits = Number(d.total_commits || 0);
        const plat = String(d.platform || 'unknown').toUpperCase();
        return `
          <div class="stats-device-item ${isCur ? 'current' : ''}">
            <div class="stats-dev-left">
              <div class="stats-dev-title">
                <span>${escHtml(d.device_name || id)}</span>
                ${isCur ? '<span class="status-pill ok">当前设备</span>' : ''}
                <span class="chip-muted mono">${escHtml(plat)}</span>
              </div>
              <div class="stats-dev-meta mono">ID: ${escHtml(id)} · 最近活跃 ${escHtml(formatStatsDateTime(d.updated_ts))}</div>
            </div>
            <div class="stats-dev-metrics mono">
              <div class="stats-dev-metric">
                <div class="stats-dev-num">${dToday.toLocaleString()}</div>
                <div class="stats-dev-lbl">今日字数</div>
              </div>
              <div class="stats-dev-metric">
                <div class="stats-dev-num">${dTotal.toLocaleString()}</div>
                <div class="stats-dev-lbl">累计字数</div>
              </div>
              <div class="stats-dev-metric">
                <div class="stats-dev-num">${dCommits.toLocaleString()}</div>
                <div class="stats-dev-lbl">累计上屏</div>
              </div>
            </div>
          </div>`;
      }).join('');
    }
  }
}

async function refreshTypingStats(showToast = false) {
  try {
    const r = await fetch('/api/typing_stats');
    const d = await r.json();
    if (d && d.ok && d.typing_stats) {
      TYPING_STATS = d.typing_stats;
      renderHome();
      if (ACTIVE_TAB === 'stats') renderTypingStatsPage();
      if (showToast) {
        const ts = TYPING_STATS;
        toast(`今日 ${Number(ts.today_chars_all_devices || 0).toLocaleString()} 字 · 累计 ${Number(ts.total_chars_all_devices || 0).toLocaleString()} 字`);
      }
    }
  } catch (_) {}
}

function downloadOrManagePhase3() {
  const st = PHASE3_AI_STATUS || {};
  const variant = getSelectedPhase3Variant();
  const downloaded = !!(st.model_downloaded && st.vocab_downloaded);
  const catAsset = getPhase3CatalogAsset(variant);
  const hasUpdate = downloaded && !!(catAsset && catAsset.has_update);
  if (!downloaded) { downloadPhase3Ai(false, variant, true); return; }
  if (hasUpdate) { downloadPhase3Ai(true, variant, true); return; }
  switchTab('resources');
  setResourceSubTab('models');
}

async function togglePhase3AiFromCatalog(enable, variantArg) {
  const base = PHASE3_AI_CFG || {};
  const variant = variantArg
    ? normalizePhase3Variant(variantArg)
    : normalizePhase3Variant(base.model_variant);
  const payload = {
    enabled: !!enable,
    model_variant: variant,
    model_path: (base.model_path || '').trim(),
    server_bin_path: '',
    endpoint_url: '',
    threads: 1,
    debounce_ms: 0,
    collect_hard_examples: !!base.collect_hard_examples,
  };
  try {
    const r = await fetch('/api/ai', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    const d = await r.json();
    if (d.ok) {
      toast(enable ? (variantArg ? `已启用 ${variant.toUpperCase()} 端侧 AI 模型` : '已启用端侧 AI 建议') : '已停用端侧 AI 建议');
      await refreshPhase3Ai();
    } else {
      toast(d.error || '操作失败', true);
    }
  } catch (e) {
    toast('请求失败: ' + e.message, true);
  }
}

async function downloadPhase3Ai(force, variantArg, enableAfter = true) {
  const variant = normalizePhase3Variant(variantArg || getSelectedPhase3Variant());
  const key = phase3RelPathForVariant(variant);
  if (ACTIVE_DOWNLOADS.has(key)) return;
  DOCK_DISMISSED = false;
  RETRY_ACTIONS.set(key, () => downloadPhase3Ai(force, variant, enableAfter));
  ACTIVE_DOWNLOADS.add(key);
  renderDictPacks();
  refreshPhase3Ai();
  try {
    const r = await fetch('/api/ai/download', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ force: !!force, enable: !!enableAfter, variant }),
    });
    const d = await r.json();
    if (d.ok) {
      if (d.catalog) CATALOG = d.catalog;
      const label = variant.toUpperCase();
      toast(force
        ? (enableAfter ? `${label} 端侧神经语言模型已更新并重载` : `${label} 端侧神经语言模型已更新至最新版`)
        : `${label} 端侧神经语言模型已下载并启用`);
    } else {
      toast('模型下载失败: ' + (d.error || '未知错误'), true);
    }
  } catch (e) {
    toast('模型下载失败: ' + e.message, true);
  } finally {
    ACTIVE_DOWNLOADS.delete(key);
    await refreshPhase3Ai();
    fetchDownloadSnapshot();
  }
}

async function deletePhase3Ai(variantArg) {
  const variant = normalizePhase3Variant(variantArg || getSelectedPhase3Variant());
  if (isPhase3VariantDownloading(variant)) return;
  try {
    const r = await fetch('/api/ai/delete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ variant }),
    });
    const d = await r.json();
    if (d.ok) {
      if (d.catalog) CATALOG = d.catalog;
      toast(`已删除本地 ${variant.toUpperCase()} AI 模型`);
      await refreshPhase3Ai();
    } else {
      toast(d.error || '删除失败', true);
    }
  } catch (e) {
    toast('删除请求失败: ' + e.message, true);
  }
}

async function savePhase3Ai() {
  const payload = {
    enabled: !!(document.getElementById('chkPhase3Enabled') || {}).checked,
    model_variant: getSelectedPhase3Variant(),
    model_path: ((document.getElementById('inpPhase3Model') || {}).value || '').trim(),
    server_bin_path: '',
    endpoint_url: '',
    threads: 1,
    debounce_ms: 0,
    collect_hard_examples: !!(document.getElementById('chkPhase3CollectHard') || {}).checked,
  };
  try {
    const r = await fetch('/api/ai', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    const d = await r.json();
    if (d.ok) {
      toast(payload.enabled ? '已启用端侧 AI 建议' : '已关闭端侧 AI 建议');
      setTimeout(refreshPhase3Ai, 200);
    } else {
      toast(d.error || '保存失败', true);
    }
  } catch (e) {
    toast('请求失败: ' + e.message, true);
  }
}

function buildFieldList(containerId, targetObj, specs) {
  const el = document.getElementById(containerId);
  if (!el) return;
  el.innerHTML = '';
  for (const s of specs) {
    const row = document.createElement('div');
    row.className = 'field-row';
    const val = targetObj[s.key];
    let ctrl = '';
    if (s.type === 'bool') {
      ctrl = `<label class="switch"><input type="checkbox" ${val ? 'checked' : ''} /><span class="slider"></span></label>`;
    } else if (s.type === 'string') {
      ctrl = `<input type="text" value="${escAttr(val ?? '')}" style="width:260px" />`;
    } else {
      ctrl = `<div class="ctrl-pair">
        <input type="range" min="${s.min}" max="${s.max}" step="${s.step}" value="${val}" style="width:155px" />
        <input type="number" step="${s.step}" value="${val}" />
      </div>`;
    }
    row.innerHTML = `<div><div class="field-label">${escHtml(s.label)}</div>${s.hint ? `<div class="field-hint">${escHtml(s.hint)}</div>` : ''}</div>${ctrl}`;
    if (s.type === 'bool') {
      row.querySelector('input').onchange = e => { targetObj[s.key] = e.target.checked; markDirty(); };
    } else if (s.type === 'string') {
      row.querySelector('input').onchange = e => { targetObj[s.key] = s.nullable && !e.target.value.trim() ? null : e.target.value; markDirty(); };
    } else {
      const [rng, num] = row.querySelectorAll('input');
      const parse = v => s.int ? Math.round(+v) : +v;
      rng.oninput = () => { targetObj[s.key] = parse(rng.value); num.value = rng.value; markDirty(); };
      num.onchange = () => { targetObj[s.key] = parse(num.value); rng.value = num.value; markDirty(); };
    }
    el.appendChild(row);
  }
}

function renderTypo() {
  buildFieldList('typoFields', CFG.typo, [
    { key: 'enabled', label: '启用键盘纠错', hint: '邻键误触、相邻颠倒与连击去重', type: 'bool' },
    { key: 'fuzzy_enabled', label: '启用模糊音', hint: 'zh/z, ch/c, sh/s, n/l, f/h, 前后鼻音', type: 'bool' },
    { key: 'sub_penalty', label: '邻键替换惩罚 (sub_penalty)', hint: '默认 -6.2', min: -12, max: 0, step: 0.2 },
    { key: 'transpose_penalty', label: '相邻颠倒惩罚 (transpose_penalty)', hint: '默认 -5.2', min: -12, max: 0, step: 0.2 },
    { key: 'fuzzy_penalty', label: '模糊音惩罚 (fuzzy_penalty)', hint: '负值越大越保守', min: -8, max: 0, step: 0.2 },
    { key: 'max_word_typos', label: '单词最大纠错次数', hint: '每词允许纠错上限', min: 0, max: 3, step: 1, int: true },
  ]);
}

function renderUserModel() {
  const modeRow = document.getElementById('userProfileModeRow');
  const availRow = document.getElementById('availableProfilesRow');
  const usr = document.getElementById('userStatsRow');
  if (STATS && STATS.user_profile) {
    const u = STATS.user_profile;
    const isMem = !!u.is_in_memory;
    const memBtn = document.getElementById('inMemoryProfileBtn');
    if (memBtn) {
      memBtn.disabled = isMem;
      memBtn.className = isMem ? 'btn btn-sm btn-active' : 'btn btn-sm';
      memBtn.textContent = isMem ? '纯内存模式 ✓' : '纯内存临时模式';
    }
    if (modeRow) {
      modeRow.innerHTML = (isMem
        ? '<span class="status-pill warn">纯内存临时模式（不落盘）</span>'
        : '<span class="status-pill ok">持久化画像</span>')
        + `<span class="stat-badge">文件 <strong>${escHtml(u.profile_path || '内存')}</strong></span>`;
    }
    if (availRow) {
      const files = u.available_profiles || [];
      availRow.innerHTML = files.length
        ? '<span style="font-size:12px;color:var(--muted)">已有画像:</span> ' + files.map(f => {
            const name = f.split(/[\\/]/).pop();
            const isCur = !isMem && u.profile_path && u.profile_path.toLowerCase() === f.toLowerCase();
            return isCur
              ? `<button class="btn btn-xs btn-active" disabled>${escHtml(name)} ✓</button>`
              : `<button class="btn btn-xs" onclick="switchUserProfile(${jsArg(f)})">${escHtml(name)}</button>`;
          }).join('')
        : '<span style="font-size:12px;color:var(--muted)">暂无其他画像文件</span>';
    }
    if (usr) {
      usr.innerHTML = `
        <span class="stat-badge">中文词 <strong>${u.zh_words}</strong></span>
        <span class="stat-badge">英文词 <strong>${u.en_words}</strong></span>
        <span class="stat-badge">1-gram <strong>${u.unigrams}</strong></span>
        <span class="stat-badge">2-gram <strong>${u.bigrams}</strong></span>
        <span class="stat-badge">3-gram <strong>${u.trigrams}</strong></span>
        <span class="stat-badge">按键偏好 <strong>${u.code_prefs ?? 0}</strong></span>`;
    }
  }
  buildFieldList('userModelFields', CFG.user_model, [
    { key: 'enabled', label: '启用个性化时间衰减', hint: '近期高频词自动提权', type: 'bool' },
    { key: 'profile_path', label: '画像文件路径 (profile_path)', hint: '留空即纯内存临时模式', type: 'string' },
    { key: 'half_life_hours', label: '衰减半衰期（小时）', hint: '默认 168 小时（7 天）', min: 1, max: 720, step: 1 },
    { key: 'uni_weight', label: '1-gram 增益权重', min: 0, max: 10, step: 0.1 },
    { key: 'bi_weight', label: '2-gram 增益权重', min: 0, max: 10, step: 0.1 },
    { key: 'tri_weight', label: '3-gram 增益权重', min: 0, max: 12, step: 0.1 },
    { key: 'max_boost', label: '单步最大加分上限', min: 1, max: 30, step: 0.5 },
  ]);
}

async function switchUserProfile(pathStr) {
  const savePrev = !!document.getElementById('savePrevProfileChk')?.checked;
  const res = await fetch('/api/user/profile/switch', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ path: pathStr, save_previous: savePrev }),
  });
  const data = await res.json();
  if (data.ok) {
    if (data.config) CFG = data.config;
    if (data.stats) STATS = data.stats;
    SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
    recordServerInputState(CFG);
    renderUserModel();
    loadUserWords();
    refreshRawJson();
    markDirty();
    toast(pathStr ? ('已切换画像: ' + pathStr) : '已切换至纯内存临时模式');
  } else {
    toast(data.error || '切换画像失败', true);
  }
}

function switchUserProfileFromInput() {
  const p = (document.getElementById('switchProfilePathInput')?.value || '').trim();
  if (!p) return toast('请输入画像名或路径', true);
  switchUserProfile(p);
  document.getElementById('switchProfilePathInput').value = '';
}
function switchToInMemoryProfile() { switchUserProfile(''); }

async function loadUserWords() {
  try {
    const res = await fetch('/api/user');
    const data = await res.json();
    const wrap = document.getElementById('userWordsView');
    if (!wrap) return;
    const items = [];
    (data.zh_words || []).forEach(w => items.push(`<span class="chip">中 <strong>${escHtml(w.word)}</strong> <span style="opacity:.7">${escHtml(w.pinyin)}</span></span>`));
    (data.en_words || []).forEach(w => items.push(`<span class="chip">EN <strong>${escHtml(w.word)}</strong></span>`));
    wrap.innerHTML = items.length ? items.join('') : '<span style="font-size:12px;color:var(--muted)">暂无自定义词条</span>';
  } catch (_) {}
}

async function addUserZh() {
  const word = document.getElementById('addZhWord').value.trim();
  const pinyin = document.getElementById('addZhPy').value.trim();
  if (!word || !pinyin) return toast('请填写中文词和全拼', true);
  const res = await fetch('/api/user/zh', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ word, pinyin }) });
  const data = await res.json();
  if (data.ok) {
    document.getElementById('addZhWord').value = '';
    document.getElementById('addZhPy').value = '';
    toast('已添加：' + word);
    loadUserWords();
  } else toast(data.error || '添加失败', true);
}

async function addUserEn() {
  const word = document.getElementById('addEnWord').value.trim();
  if (!word) return;
  const res = await fetch('/api/user/en', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ word }) });
  const data = await res.json();
  if (data.ok) {
    document.getElementById('addEnWord').value = '';
    toast('已添加：' + word);
    loadUserWords();
  }
}

async function resetUserProfile() {
  if (!confirm('确定清空当前画像的所有用户词条与记忆？')) return;
  await fetch('/api/user/reset', { method: 'POST' });
  toast('已清空当前画像');
  loadUserWords();
}

// ============================================================================
// 5. RESOURCE CENTER (Visual Cloud Badges, Inline Progress, Mirror Drawer)
// ============================================================================
function toggleMirrorDrawer() {
  const d = document.getElementById('mirrorDrawer');
  if (!d) return;
  d.style.display = (d.style.display === 'none') ? 'flex' : 'none';
}

function renderMirrorCard() {
  const m = (CATALOG && CATALOG.mirror) || { preset: 'github', proxy_prefix: '', custom_raw_base_url: '', custom_release_base_url: '', fallback_to_github: true };
  const sel = document.getElementById('mirrorPresetSelect');
  const chk = document.getElementById('mirrorFallbackChk');
  const pIn = document.getElementById('mirrorProxyInput');
  const rIn = document.getElementById('mirrorRawInput');
  const relIn = document.getElementById('mirrorReleaseInput');
  const hint = document.getElementById('mirrorEffectiveHint');
  const pillLbl = document.getElementById('mirrorPillLabel');
  if (pillLbl) pillLbl.textContent = MIRROR_LABELS[m.preset] || 'GitHub 源';
  if (!sel) return;
  if (document.activeElement !== sel) sel.value = m.preset || 'github';
  if (chk && document.activeElement !== chk) chk.checked = m.fallback_to_github !== false;
  if (pIn && document.activeElement !== pIn) pIn.value = m.proxy_prefix || '';
  if (rIn && document.activeElement !== rIn) rIn.value = m.custom_raw_base_url || '';
  if (relIn && document.activeElement !== relIn) relIn.value = m.custom_release_base_url || '';
  updateMirrorRowVisibility();
  if (hint && CATALOG) {
    hint.textContent = `Raw: ${CATALOG.raw_base_url || ''}  |  Release: ${CATALOG.release_base_url || ''}`;
  }
}

function updateMirrorRowVisibility() {
  const sel = document.getElementById('mirrorPresetSelect');
  const proxyRow = document.getElementById('mirrorProxyRow');
  const customRows = document.getElementById('mirrorCustomRows');
  if (!sel) return;
  const v = sel.value;
  if (proxyRow) proxyRow.style.display = (v === 'proxy') ? 'flex' : 'none';
  if (customRows) customRows.style.display = (v === 'custom' || v === 'jsdelivr') ? 'flex' : 'none';
}

function onMirrorPresetChange() { updateMirrorRowVisibility(); saveMirrorConfig(true); }

async function saveMirrorConfig(silent = false) {
  const payload = {
    preset: document.getElementById('mirrorPresetSelect')?.value || 'github',
    proxy_prefix: document.getElementById('mirrorProxyInput')?.value || '',
    custom_raw_base_url: document.getElementById('mirrorRawInput')?.value || '',
    custom_release_base_url: document.getElementById('mirrorReleaseInput')?.value || '',
    fallback_to_github: !!document.getElementById('mirrorFallbackChk')?.checked,
  };
  setSyncStateUI('syncing');
  try {
    const res = await fetch('/api/mirror', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload) });
    const data = await res.json();
    if (data.ok) {
      if (data.catalog) CATALOG = data.catalog;
      renderMirrorCard();
      setSyncStateUI('synced');
      if (!silent) toast('镜像源已更新');
    } else {
      setSyncStateUI('error', data.error || '失败');
      toast(data.error || '镜像源同步失败', true);
    }
  } catch (e) {
    setSyncStateUI('error', e.message);
    toast('镜像源保存失败: ' + e.message, true);
  }
}

function activeDownloadForRel(rel) {
  const target = normPath(rel);
  return DOWNLOAD_LIST.find(d =>
    (d.status === 'downloading' || d.status === 'queued' || d.status === 'applying')
    && (normPath(d.key) === target || normPath(d.key).endsWith('/' + target))
  ) || null;
}

function inlineProgressHtml(rel) {
  const dl = activeDownloadForRel(rel);
  if (!dl) return '';
  const pct = dl.total_bytes ? Math.min(100, Math.round((dl.bytes_downloaded * 100) / dl.total_bytes)) : null;
  const label = dl.status === 'queued'
    ? '排队等待下载…'
    : (dl.status === 'applying'
      ? (dl.message || '加载生效中…')
      : `${pct !== null ? pct + '%' : fmtBytes(dl.bytes_downloaded)} · ${fmtSpeed(dl.speed_bps)}${dl.eta_seconds ? ' · 剩 ' + fmtEta(dl.eta_seconds) : ''}`);
  return `
    <div style="margin-top:6px;display:flex;align-items:center;gap:8px;cursor:pointer" onclick="switchTab('downloads')">
      <div class="res-inline-bar" style="flex:1;margin:0"><div class="res-inline-fill" style="width:${pct !== null ? Math.max(4, pct) : 32}%"></div></div>
      <span class="mono" style="font-size:11px;color:var(--accent);font-weight:700">${escHtml(label)}</span>
    </div>`;
}

function renderDictPacks() {
  if (!CFG.dict_packs) {
    CFG.dict_packs = { enabled: true, max_boost_per_edge: 6.0, default_boost: 3.6, packs: [] };
  }
  const st = (STATS && STATS.dict_packs) || { packs: [], index: { zh: 0, en: 0, mixed: 0, jianpin: 0 } };
  const loadedPacks = st.packs || [];
  const idx = st.index || { zh: 0, en: 0, mixed: 0, jianpin: 0 };
  const manifestExists = !!(CATALOG && CATALOG.manifest_exists);

  const updatables = collectUpdatableItems();
  const updCnt = updatables.length;

  // Sidebar & topbar update badges
  const navResBadge = document.getElementById('navResourcesBadge');
  if (navResBadge) {
    navResBadge.style.display = updCnt > 0 ? 'inline-block' : 'none';
    navResBadge.textContent = String(updCnt);
  }
  const topUpdPill = document.getElementById('topbarUpdatePill');
  const topUpdTxt = document.getElementById('topbarUpdateText');
  if (topUpdPill && topUpdTxt) {
    topUpdPill.style.display = updCnt > 0 ? 'inline-flex' : 'none';
    topUpdTxt.textContent = `${updCnt} 项更新`;
  }
  updatePacksSubTabBadges(updatables);

  const sr = document.getElementById('packIndexStatsRow');
  if (sr) {
    const enCnt = loadedPacks.filter(p => p.enabled).length;
    sr.innerHTML = `
      ${STATS && STATS.ready ? '<span class="status-pill ok">✓ 引擎就绪</span>' : '<span class="status-pill warn">☁ 待安装词库</span>'}
      ${manifestExists ? '<span class="stat-badge">云端清单 <strong>已同步</strong></span>' : '<span class="status-pill cloud">清单未获取</span>'}
      ${updCnt > 0 ? `<button class="btn btn-xs btn-amber" onclick="locateNextUpdate()">${updCnt} 项可更新 ↗</button>` : ''}
      <span class="stat-badge">扩展包 <strong>${enCnt}/${loadedPacks.length}</strong></span>
      <span class="stat-badge">索引 <strong>${(idx.zh + idx.en + idx.mixed).toLocaleString()} 词</strong></span>`;
  }

  buildFieldList('dictPacksGlobalFields', CFG.dict_packs, [
    { key: 'enabled', label: '启用全部外部词典包', type: 'bool' },
    { key: 'max_boost_per_edge', label: '单边最大加分上限 (max_boost_per_edge)', min: 0, max: 15, step: 0.2 },
    { key: 'default_boost', label: '新包默认权重 (default_boost)', min: 0, max: 12, step: 0.2 },
  ]);

  const emptyManifestHtml = `
    <div class="empty-card" style="padding:28px 16px">
      <div class="empty-title">尚未获取云端资源目录</div>
      <div class="empty-sub">点击下方按钮拉取官方词库、语言模型与双拼方案清单（不会自动下载大文件）</div>
      <button class="btn btn-sm btn-primary" onclick="syncRemotePacks()">立即获取目录</button>
    </div>`;

  const pillsHtml = (downloaded, active, hasUpdate, sizeBytes) => {
    const sz = fmtBytes(sizeBytes);
    let out = '';
    if (active) out += '<span class="status-pill active">✓ 使用中</span>';
    else if (downloaded) out += '<span class="status-pill ok">本地已缓存</span>';
    else out += `<span class="status-pill cloud">☁ 需下载${sz && sz !== '0 B' ? ' · ' + sz : ''}</span>`;
    if (hasUpdate) out += '<span class="status-pill warn">↑ 有新版</span>';
    return out;
  };

  // ---- 1. Base Dicts ----
  const starterBtn = document.getElementById('btnOneClickStarter');
  if (starterBtn) {
    const stInfo = getRecommendedStarterStatus();
    if (stInfo.totalFound > 0 && stInfo.pending.length === 0) {
      starterBtn.disabled = true;
      starterBtn.className = 'btn btn-sm btn-active';
      starterBtn.textContent = '推荐基础包已全部启用 ✓';
    } else if (stInfo.totalFound > 0 && stInfo.needDownload === 0) {
      starterBtn.disabled = false;
      starterBtn.className = 'btn btn-sm btn-primary';
      starterBtn.textContent = `一键启用本地推荐包（${stInfo.needEnableOnly} 项）`;
    } else if (stInfo.totalFound > 0 && stInfo.pending.length < stInfo.totalFound) {
      starterBtn.disabled = false;
      starterBtn.className = 'btn btn-sm btn-primary';
      starterBtn.textContent = `一键安装剩余推荐包（${stInfo.pending.length} 项）`;
    } else {
      starterBtn.disabled = false;
      starterBtn.className = 'btn btn-sm btn-primary';
      starterBtn.textContent = '一键安装推荐基础包';
    }
  }
  const baseEl = document.getElementById('catalogBaseDictsList');
  if (baseEl) {
    const bases = (CATALOG && CATALOG.dicts && CATALOG.dicts.base) || [];
    if (!bases.length) {
      baseEl.innerHTML = emptyManifestHtml;
    } else {
      const zhSet = new Set((CFG.zh_dicts || []).map(normPath));
      const enSet = new Set((CFG.en_dicts || []).map(normPath));
      const matchesList = (set, item) => {
        const lp = normPath(item.local_path);
        const rp = normPath(item.path);
        for (const v of set) if (v === lp || v === rp || v.endsWith('/' + rp)) return true;
        return false;
      };
      baseEl.innerHTML = bases.map(item => {
        const isEn = String(item.id || '').startsWith('en_') || String(item.path || '').includes('/en_');
        const kind = isEn ? 'en' : 'zh';
        const active = isEn ? matchesList(enSet, item) : matchesList(zhSet, item);
        const hasUpd = !!item.downloaded && !!item.has_update;
        const rel = String(item.path || '').replace(/\\/g, '/');
        const dlBusy = ACTIVE_DOWNLOADS.has(rel) || !!activeDownloadForRel(rel);
        const opBusy = ACTIVE_LOCAL_OPS.has(rel);
        const busy = dlBusy || opBusy;
        const updBtn = hasUpd
          ? (active
              ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="toggleBaseDict(${jsArg(rel)}, ${jsArg(kind)}, true, true, true)">更新</button>`
              : `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="downloadPackAsset(${jsArg(rel)}, true)">更新</button>`)
          : '';
        return `
          <div class="res-card ${active ? 'is-active' : (!item.downloaded ? 'need-dl' : '')}" data-update-path="${escAttr(rel)}">
            <div class="res-card-left">
              <div class="res-ico">${isEn ? 'En' : '中'}</div>
              <div class="res-body">
                <div class="res-title-row">
                  <span class="res-title">${escHtml(item.title || item.id)}</span>
                  <span class="res-meta">${(item.entries || 0).toLocaleString()} 词</span>
                  ${pillsHtml(!!item.downloaded, active, hasUpd, item.size_bytes)}
                </div>
                <div class="res-desc">${escHtml(item.description || '')}</div>
                ${inlineProgressHtml(rel)}
              </div>
            </div>
            <div class="res-actions">
              ${updBtn}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="toggleBaseDict(${jsArg(rel)}, ${jsArg(kind)}, false, false, true)">停用</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="toggleBaseDict(${jsArg(rel)}, ${jsArg(kind)}, true, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中…' : (opBusy ? '加载中…' : (item.downloaded ? '启用' : '下载并启用'))}</button>`}
              ${item.downloaded && !active ? `<button class="btn btn-sm btn-ghost" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删除</button>` : ''}
            </div>
          </div>`;
      }).join('');
    }
  }

  // ---- 2. Models & AI ----
  const ngEl = document.getElementById('catalogNgramList');
  if (ngEl) {
    const rawRelease = (CATALOG && CATALOG.release_assets) || [];
    const rawNgrams = (CATALOG && CATALOG.ngram) || [];
    const seenIds = new Set();
    const combined = [];
    for (const item of [...rawRelease, ...rawNgrams]) {
      const id = String(item.id || item.path || '');
      if (id && !seenIds.has(id)) { seenIds.add(id); combined.push(item); }
    }
    if (!combined.length) {
      ngEl.innerHTML = emptyManifestHtml;
    } else {
      const slotFor = item => {
        const id = String(item.id || '');
        const p = String(item.path || '');
        if (p.toLowerCase().endsWith('.znlm') || id.startsWith('zime_nlm_')) return ['phase3_nlm', '✦', 'AI 模型'];
        if (id.includes('char')) return ['char_lm_bin', '字', '字级 3-gram'];
        if (id.includes('corpus') || p.endsWith('.txt')) return ['corpus_path', '文', '文本回退'];
        return ['lm_bin', '词', '词级 3-gram'];
      };
      const activeAiVariant = normalizePhase3Variant(PHASE3_AI_CFG && PHASE3_AI_CFG.model_variant);
      ngEl.innerHTML = combined.map(item => {
        const [slot, ico, slotLbl] = slotFor(item);
        const rel = String(item.path || '').replace(/\\/g, '/');
        const isPhase3Nlm = slot === 'phase3_nlm';
        const nlmVariant = isPhase3Nlm ? phase3VariantForItem(item) : null;
        const lp = normPath(item.local_path);
        const curVal = !isPhase3Nlm ? normPath(CFG[slot] || '') : '';
        const active = isPhase3Nlm
          ? (!!item.downloaded && !!(PHASE3_AI_CFG && PHASE3_AI_CFG.enabled) && activeAiVariant === nlmVariant)
          : (!!curVal && (curVal === lp || curVal === normPath(rel) || curVal.endsWith('/' + normPath(rel))));
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel) || !!activeDownloadForRel(rel);
        const opBusy = ACTIVE_LOCAL_OPS.has(rel);
        const busy = dlBusy || opBusy;
        const updBtn = hasUpd
          ? (isPhase3Nlm
              ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="downloadPhase3Ai(true, ${jsArg(nlmVariant)}, ${active ? 'true' : 'false'})">更新</button>`
              : (active
                  ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="configNgram(${jsArg(rel)}, ${jsArg(slot)}, true, true, true)">更新</button>`
                  : `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="downloadPackAsset(${jsArg(rel)}, true)">更新</button>`))
          : '';
        const actionBtns = isPhase3Nlm
          ? `${updBtn}
             ${active
               ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="togglePhase3AiFromCatalog(false, ${jsArg(nlmVariant)})">停用</button>`
               : (item.downloaded
                   ? `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="togglePhase3AiFromCatalog(true, ${jsArg(nlmVariant)})">启用</button>`
                   : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="downloadPhase3Ai(false, ${jsArg(nlmVariant)}, true)">${dlBusy ? '下载中…' : '下载并启用'}</button>`)}
             ${item.downloaded && !active ? `<button class="btn btn-sm btn-ghost" ${busy ? 'disabled' : ''} onclick="deletePhase3Ai(${jsArg(nlmVariant)})">删除</button>` : ''}`
          : `${updBtn}
             ${active
               ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="configNgram(${jsArg(rel)}, ${jsArg(slot)}, false, false, true)">停用</button>`
               : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="configNgram(${jsArg(rel)}, ${jsArg(slot)}, true, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中…' : (opBusy ? '加载中…' : (item.downloaded ? '启用' : '下载并启用'))}</button>`}
             ${item.downloaded && !active ? `<button class="btn btn-sm btn-ghost" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删除</button>` : ''}`;
        return `
          <div class="res-card ${active ? 'is-active' : (!item.downloaded ? 'need-dl' : '')}" data-update-path="${escAttr(rel)}">
            <div class="res-card-left">
              <div class="res-ico">${ico}</div>
              <div class="res-body">
                <div class="res-title-row">
                  <span class="res-title">${escHtml(item.title || item.id)}</span>
                  <span class="chip-muted">${slotLbl}</span>
                  ${pillsHtml(!!item.downloaded, active, hasUpd, item.size_bytes)}
                </div>
                <div class="res-desc">${escHtml(item.description || '')}</div>
                ${inlineProgressHtml(rel)}
              </div>
            </div>
            <div class="res-actions">${actionBtns}</div>
          </div>`;
      }).join('');
    }
  }

  // ---- 3. Schemes, Mappings & Layouts ----
  const spEl = document.getElementById('catalogShuangpinList');
  if (spEl) {
    const list = (CATALOG && CATALOG.shuangpin) || [];
    spEl.innerHTML = !list.length ? emptyManifestHtml : list.map(item => {
      const rel = String(item.path || '').replace(/\\/g, '/');
      const configured = CFG.shuangpin_scheme === item.id && CFG.custom_shuangpin && Object.keys(CFG.custom_shuangpin.initials || {}).length > 0;
      const spChOn = !!(CFG.channels && CFG.channels.shuangpin && CFG.channels.shuangpin.enabled);
      const active = configured && spChOn;
      const hasUpd = !!item.downloaded && !!item.has_update;
      const dlBusy = ACTIVE_DOWNLOADS.has(rel) || !!activeDownloadForRel(rel);
      const opBusy = ACTIVE_LOCAL_OPS.has(rel) || ACTIVE_LOCAL_OPS.has('clear_shuangpin');
      const busy = dlBusy || opBusy;
      return `
        <div class="res-card ${active ? 'is-active' : (!item.downloaded ? 'need-dl' : '')}" data-update-path="${escAttr(rel)}">
          <div class="res-card-left">
            <div class="res-ico">拼</div>
            <div class="res-body">
              <div class="res-title-row">
                <span class="res-title">${escHtml(SCHEME_LABELS[item.id] || item.id)}</span>
                <span class="res-meta">${item.covered_syllables || 412} 音节</span>
                ${pillsHtml(!!item.downloaded, active, hasUpd, item.size_bytes)}
                ${configured && !spChOn ? '<span class="status-pill muted">双拼通道已关</span>' : ''}
              </div>
              ${inlineProgressHtml(rel)}
            </div>
          </div>
          <div class="res-actions">
            ${hasUpd ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="applySpPack(${jsArg(item.id)}, ${jsArg(rel)}, true, true)">更新</button>` : ''}
            ${configured
              ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="clearSpPack()">停用</button>`
              : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="applySpPack(${jsArg(item.id)}, ${jsArg(rel)}, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中…' : (item.downloaded ? '应用' : '下载并应用')}</button>`}
            ${item.downloaded && !configured ? `<button class="btn btn-sm btn-ghost" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删除</button>` : ''}
          </div>
        </div>`;
    }).join('');
  }

  const mpEl = document.getElementById('catalogMappingsList');
  if (mpEl) {
    const nums = (CATALOG && CATALOG.mappings && CATALOG.mappings.numbers) || [];
    const syms = (CATALOG && CATALOG.mappings && CATALOG.mappings.symbols) || [];
    const emojis = (CATALOG && CATALOG.mappings && CATALOG.mappings.emoji) || [];
    if (!nums.length && !syms.length && !emojis.length) {
      mpEl.innerHTML = emptyManifestHtml;
    } else {
      const renderMapRow = (item, kind) => {
        const rel = String(item.path || '').replace(/\\/g, '/');
        const lbl = kind === 'num' ? (NUM_PRESET_LABELS[item.id] || item.id) : (SYM_PRESET_LABELS[item.id] || item.id);
        const fn = kind === 'num' ? 'applyNumPack' : 'applySymPack';
        const presetObj = kind === 'num' ? (PRESETS && PRESETS.number_maps && PRESETS.number_maps[item.id]) : (PRESETS && PRESETS.symbol_maps && PRESETS.symbol_maps[item.id]);
        const active = kind === 'num' ? isNumberPresetActive(presetObj) : isSymbolPresetActive(presetObj);
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel) || !!activeDownloadForRel(rel);
        const clearKey = kind === 'num' ? 'clear_number_map' : 'clear_symbol_map';
        const clearFn = kind === 'num' ? 'clearNumPack()' : 'clearSymPack()';
        const busy = dlBusy || ACTIVE_LOCAL_OPS.has(rel) || ACTIVE_LOCAL_OPS.has(clearKey);
        return `
          <div class="res-card ${active ? 'is-active' : (!item.downloaded ? 'need-dl' : '')}" data-update-path="${escAttr(rel)}">
            <div class="res-card-left">
              <div class="res-ico">${kind === 'num' ? '12' : '?!'}</div>
              <div class="res-body">
                <div class="res-title-row">
                  <span class="res-title">${escHtml(lbl)}</span>
                  <span class="chip-muted">${kind === 'num' ? '数字' : '符号'} · ${item.key_count || 0} 键</span>
                  ${pillsHtml(!!item.downloaded, active, hasUpd, item.size_bytes)}
                </div>
                <div class="res-desc">${escHtml(item.description || '')}</div>
                ${inlineProgressHtml(rel)}
              </div>
            </div>
            <div class="res-actions">
              ${hasUpd ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="${fn}(${jsArg(rel)}, true, true)">更新</button>` : ''}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="${clearFn}">停用</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="${fn}(${jsArg(rel)}, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中…' : (item.downloaded ? '应用' : '下载并应用')}</button>`}
              ${item.downloaded && !active ? `<button class="btn btn-sm btn-ghost" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删除</button>` : ''}
            </div>
          </div>`;
      };
      const emojiPaths = ((CFG && CFG.emoji && CFG.emoji.dict_paths) || []).map(normPath);
      const renderEmojiRow = item => {
        const rel = String(item.path || '').replace(/\\/g, '/');
        const lp = normPath(item.local_path);
        const active = !!(CFG && CFG.emoji && CFG.emoji.enabled) && emojiPaths.some(p => p === lp || p === normPath(rel) || p.endsWith('/' + normPath(rel)));
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel) || !!activeDownloadForRel(rel);
        const busy = dlBusy || ACTIVE_LOCAL_OPS.has(rel);
        return `
          <div class="res-card ${active ? 'is-active' : (!item.downloaded ? 'need-dl' : '')}" data-update-path="${escAttr(rel)}">
            <div class="res-card-left">
              <div class="res-ico">☺</div>
              <div class="res-body">
                <div class="res-title-row">
                  <span class="res-title">${escHtml(item.title || item.id)}</span>
                  <span class="chip-muted">Emoji · ${item.entries || 0} 词</span>
                  ${pillsHtml(!!item.downloaded, active, hasUpd, item.size_bytes)}
                </div>
                <div class="res-desc">${escHtml(item.description || '')}</div>
                ${inlineProgressHtml(rel)}
              </div>
            </div>
            <div class="res-actions">
              ${hasUpd ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="toggleEmojiPack(${jsArg(rel)}, true, true, true)">更新</button>` : ''}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="toggleEmojiPack(${jsArg(rel)}, false, false, true)">停用</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="toggleEmojiPack(${jsArg(rel)}, true, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中…' : (item.downloaded ? '启用' : '下载并启用')}</button>`}
              ${item.downloaded && !active ? `<button class="btn btn-sm btn-ghost" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删除</button>` : ''}
            </div>
          </div>`;
      };
      mpEl.innerHTML = nums.map(it => renderMapRow(it, 'num')).join('') + syms.map(it => renderMapRow(it, 'sym')).join('') + emojis.map(renderEmojiRow).join('');
    }
  }
  renderMirrorCard();

  const lyEl = document.getElementById('catalogLayoutsList');
  if (lyEl) {
    const list = (CATALOG && CATALOG.layouts) || [];
    lyEl.innerHTML = !list.length ? emptyManifestHtml : list.map(item => {
      const rel = String(item.path || '').replace(/\\/g, '/');
      const active = CFG.spatial && CFG.spatial.layout_name === item.id && CFG.spatial.custom_layout && (CFG.spatial.custom_layout.keys || []).length > 0;
      const hasUpd = !!item.downloaded && !!item.has_update;
      const dlBusy = ACTIVE_DOWNLOADS.has(rel) || !!activeDownloadForRel(rel);
      const busy = dlBusy || ACTIVE_LOCAL_OPS.has(rel) || ACTIVE_LOCAL_OPS.has('clear_layout');
      return `
        <div class="res-card ${active ? 'is-active' : (!item.downloaded ? 'need-dl' : '')}" data-update-path="${escAttr(rel)}">
          <div class="res-card-left">
            <div class="res-ico">⌨</div>
            <div class="res-body">
              <div class="res-title-row">
                <span class="res-title">${escHtml(LAYOUT_LABELS[item.id] || item.id)}</span>
                <span class="res-meta">${item.key_count || 29} 键</span>
                ${pillsHtml(!!item.downloaded, active, hasUpd, item.size_bytes)}
              </div>
              ${inlineProgressHtml(rel)}
            </div>
          </div>
          <div class="res-actions">
            ${hasUpd ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="applyLayoutPack(${jsArg(item.id)}, ${jsArg(rel)}, true, true)">更新</button>` : ''}
            ${active
              ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="clearLayoutPack()">停用</button>`
              : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="applyLayoutPack(${jsArg(item.id)}, ${jsArg(rel)}, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中…' : (item.downloaded ? '应用' : '下载并应用')}</button>`}
            ${item.downloaded && !active ? `<button class="btn btn-sm btn-ghost" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删除</button>` : ''}
          </div>
        </div>`;
    }).join('');
  }

  // ---- 4. Mounted Table + Domain / Game / Demo Cards ----
  const allCatalogDicts = [
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.domains) || []),
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.demos) || []),
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.genres) || []),
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.titles) || []),
  ];
  const catalogById = new Map(allCatalogDicts.map(it => [it.id, it]));
  const catalogByPath = new Map(allCatalogDicts.map(it => [normPath(it.local_path || it.path), it]));

  const tbody = document.getElementById('loadedPacksBody');
  if (tbody) {
    if (!loadedPacks.length) {
      tbody.innerHTML = '<tr><td colspan="5" style="color:var(--muted);text-align:center;padding:18px">暂未挂载外部词典包</td></tr>';
    } else {
      tbody.innerHTML = loadedPacks.map(p => {
        const catItem = catalogById.get(p.id) || catalogByPath.get(normPath(p.path));
        const hasUpd = !!(catItem && catItem.downloaded && catItem.has_update);
        return `
        <tr>
          <td>
            <div style="font-weight:700;display:flex;align-items:center;gap:6px;flex-wrap:wrap">
              <span>${escHtml((catItem && catItem.title) || p.id)}</span>
              ${hasUpd ? '<span class="status-pill warn">有新版</span>' : ''}
            </div>
            <div class="dl-task-path">${escHtml(p.path || '(内存包)')}</div>
          </td>
          <td style="font-size:12px">
            <strong>${p.total_entries}</strong> 词<br/>
            <span style="color:var(--muted)">中 ${p.zh_entries} · 英 ${p.en_entries} · 混 ${p.mixed_entries}</span>
          </td>
          <td><input type="number" step="0.2" min="0" max="15" value="${p.boost}" style="width:74px" onchange="updatePackBoost(${jsArg(p.id)}, +this.value)" /></td>
          <td><label class="switch"><input type="checkbox" ${p.enabled ? 'checked' : ''} onchange="togglePack(${jsArg(p.id)}, this.checked)" /><span class="slider"></span></label></td>
          <td>
            <div class="btn-group">
              <button class="btn btn-xs" onclick="reloadOnePack(${jsArg(p.id)}, false)">重载</button>
              ${hasUpd ? `<button class="btn btn-xs btn-amber" onclick="reloadOnePack(${jsArg(p.id)}, true)">更新</button>` : ''}
              <button class="btn btn-xs btn-danger" onclick="removePack(${jsArg(p.id)})">卸载</button>
            </div>
          </td>
        </tr>`;
      }).join('');
    }
  }

  const loadedById = new Map(loadedPacks.map(p => [p.id, p]));
  const loadedByPath = new Map((CFG.dict_packs.packs || []).map(p => [normPath(p.path), p.id]));

  const renderDictCard = (item, allowExtendsBtn) => {
    const normRel = String(item.path || '').replace(/\\/g, '/');
    const localPath = String(item.local_path || normRel);
    const matchedId = loadedById.has(item.id)
      ? item.id
      : (loadedByPath.get(normPath(localPath)) || loadedByPath.get(normPath(normRel)));
    const isLoaded = !!matchedId;
    const isDownloaded = !!item.downloaded;
    const hasUpd = isDownloaded && !!item.has_update;
    const busy = ACTIVE_DOWNLOADS.has(normRel) || ACTIVE_DOWNLOADS.has(item.id) || (matchedId && ACTIVE_DOWNLOADS.has(matchedId)) || !!activeDownloadForRel(normRel);
    const samples = (item.sample_words || []).slice(0, 6);
    const exts = item.extends || [];
    const updBtn = hasUpd
      ? (isLoaded
          ? `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="reloadOnePack(${jsArg(matchedId)}, true)">更新</button>`
          : `<button class="btn btn-sm btn-amber" ${busy ? 'disabled' : ''} onclick="downloadPackAsset(${jsArg(normRel)}, true)">更新</button>`)
      : '';
    const btns = isLoaded
      ? `${updBtn}<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="removePack(${jsArg(matchedId)})">卸载</button>`
      : (allowExtendsBtn && exts.length
          ? `<div style="display:flex;flex-direction:column;gap:5px">
               ${updBtn}
               <button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="mountCatalogPack(${jsArg(item.id)}, ${jsArg(normRel)}, ${isDownloaded ? 'true' : 'false'}, true)">${busy ? '处理中…' : '含品类安装'}</button>
               <button class="btn btn-xs btn-soft" ${busy ? 'disabled' : ''} onclick="mountCatalogPack(${jsArg(item.id)}, ${jsArg(normRel)}, ${isDownloaded ? 'true' : 'false'}, false)">仅本游戏</button>
             </div>`
          : `${updBtn}<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="mountCatalogPack(${jsArg(item.id)}, ${jsArg(normRel)}, ${isDownloaded ? 'true' : 'false'}, false)">${busy ? '处理中…' : (isDownloaded ? '挂载' : '下载并挂载')}</button>`);

    return `
      <div class="res-card ${isLoaded ? 'is-active' : (!isDownloaded ? 'need-dl' : '')}" data-update-path="${escAttr(normRel)}">
        <div class="res-card-left">
          <div class="res-ico">${allowExtendsBtn ? '🎮' : '词'}</div>
          <div class="res-body">
            <div class="res-title-row">
              <span class="res-title">${escHtml(item.title || item.id)}</span>
              <span class="res-meta">${(item.entries || 0).toLocaleString()} 词</span>
              ${pillsHtml(isDownloaded, isLoaded, hasUpd, item.size_bytes)}
            </div>
            <div class="res-desc">${escHtml(item.description || '')}</div>
            ${samples.length ? `<div class="chip-list" style="margin-top:6px">${samples.map(w => `<span class="chip" style="font-size:11px;padding:1px 7px">${escHtml(w)}</span>`).join('')}</div>` : ''}
            ${inlineProgressHtml(normRel)}
          </div>
        </div>
        <div class="res-actions">${btns}</div>
      </div>`;
  };

  const domEl = document.getElementById('catalogDomainsList');
  if (domEl) {
    const domains = (CATALOG && CATALOG.dicts && CATALOG.dicts.domains) || [];
    const q = (document.getElementById('domainSearchInput')?.value || '').trim().toLowerCase();
    const filtered = domains.filter(it => !q || `${it.id} ${it.title || ''} ${it.description || ''} ${(it.sample_words || []).join(' ')}`.toLowerCase().includes(q));
    domEl.innerHTML = !domains.length ? emptyManifestHtml : (filtered.length ? filtered.map(it => renderDictCard(it, false)).join('') : '<div style="color:var(--muted);padding:12px">未找到匹配词典</div>');
  }

  const gameEl = document.getElementById('catalogGamesList');
  if (gameEl) {
    const genres = (CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.genres) || [];
    const titles = (CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.titles) || [];
    const q = (document.getElementById('gameSearchInput')?.value || '').trim().toLowerCase();
    const match = it => !q || `${it.id} ${it.title || ''} ${it.description || ''} ${(it.sample_words || []).join(' ')} ${(it.extends || []).join(' ')}`.toLowerCase().includes(q);
    const ft = titles.filter(match);
    const fg = genres.filter(match);
    if (!genres.length && !titles.length) {
      gameEl.innerHTML = emptyManifestHtml;
    } else {
      let html = '';
      if (ft.length) html += `<div class="section-kicker" style="margin:2px 0">单款游戏（${ft.length}）</div>` + ft.map(it => renderDictCard(it, true)).join('');
      if (fg.length) html += `<div class="section-kicker" style="margin:10px 0 2px">通用游戏品类（${fg.length}）</div>` + fg.map(it => renderDictCard(it, false)).join('');
      gameEl.innerHTML = html || '<div style="color:var(--muted);padding:12px">未找到匹配游戏</div>';
    }
  }

  const demoEl = document.getElementById('catalogDemosList');
  if (demoEl) {
    const demos = (CATALOG && CATALOG.dicts && CATALOG.dicts.demos) || [];
    demoEl.innerHTML = demos.map(it => renderDictCard(it, false)).join('');
  }
}

function collectUpdatableItems() {
  if (!CATALOG) return [];
  const items = [];
  const pushIf = (subTab, arr, titleFn) => {
    for (const it of (arr || [])) {
      if (it && it.downloaded && it.has_update) {
        const rel = String(it.path || '').replace(/\\/g, '/');
        items.push({ subTab, path: rel, id: it.id || rel, title: titleFn ? titleFn(it) : (it.title || it.id || rel) });
      }
    }
  };
  pushIf('core', CATALOG.dicts && CATALOG.dicts.base);
  const rawRelease = CATALOG.release_assets || [];
  const rawNgrams = CATALOG.ngram || [];
  const seenNg = new Set();
  const ngCombined = [];
  for (const it of [...rawRelease, ...rawNgrams]) {
    const k = String((it && (it.id || it.path)) || '');
    if (k && !seenNg.has(k)) { seenNg.add(k); ngCombined.push(it); }
  }
  pushIf('models', ngCombined);
  pushIf('schemes', CATALOG.shuangpin, it => SCHEME_LABELS[it.id] || it.id);
  pushIf('schemes', CATALOG.mappings && CATALOG.mappings.numbers, it => NUM_PRESET_LABELS[it.id] || it.id);
  pushIf('schemes', CATALOG.mappings && CATALOG.mappings.symbols, it => SYM_PRESET_LABELS[it.id] || it.id);
  pushIf('schemes', CATALOG.mappings && CATALOG.mappings.emoji);
  pushIf('schemes', CATALOG.layouts, it => LAYOUT_LABELS[it.id] || it.id);
  pushIf('domains', CATALOG.dicts && CATALOG.dicts.domains);
  pushIf('games', CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.titles);
  pushIf('games', CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.genres);
  pushIf('mounted', CATALOG.dicts && CATALOG.dicts.demos);
  return items;
}

function updatePacksSubTabBadges(updatables) {
  const counts = { core: 0, models: 0, schemes: 0, domains: 0, games: 0, mounted: 0 };
  for (const it of (updatables || [])) if (counts[it.subTab] !== undefined) counts[it.subTab] += 1;
  const labels = { core: '核心词库', models: '语言与 AI 模型', schemes: '双拼 / 映射 / 布局', domains: '领域词典', games: '游戏黑话', mounted: '已挂载与本地' };
  document.querySelectorAll('#packsSubTabs .seg-tab[data-sub]').forEach(btn => {
    const sub = btn.getAttribute('data-sub');
    const c = counts[sub] || 0;
    const base = labels[sub] || btn.textContent;
    btn.innerHTML = c > 0 ? `${escHtml(base)} <span class="nav-badge warn">${c}</span>` : escHtml(base);
  });
}

function locateNextUpdate() {
  const items = collectUpdatableItems();
  if (!items.length) return toast('当前全部资源均为最新版');
  UPDATE_LOCATE_IDX = (UPDATE_LOCATE_IDX + 1) % items.length;
  const target = items[UPDATE_LOCATE_IDX];
  switchTab('resources');
  setResourceSubTab(target.subTab);
  if (target.subTab === 'domains') {
    const inp = document.getElementById('domainSearchInput');
    if (inp && inp.value.trim()) { inp.value = ''; renderDictPacks(); }
  } else if (target.subTab === 'games') {
    const inp = document.getElementById('gameSearchInput');
    if (inp && inp.value.trim()) { inp.value = ''; renderDictPacks(); }
  }
  requestAnimationFrame(() => {
    const panel = document.getElementById('packsPanel-' + target.subTab);
    if (!panel) return;
    let el = null;
    for (const cand of panel.querySelectorAll('[data-update-path]')) {
      if (cand.getAttribute('data-update-path') === target.path) { el = cand; break; }
    }
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
      el.classList.remove('update-locate-flash');
      void el.offsetWidth;
      el.classList.add('update-locate-flash');
      setTimeout(() => el.classList.remove('update-locate-flash'), 2400);
    }
    toast(`可更新 (${UPDATE_LOCATE_IDX + 1}/${items.length})：${target.title}`);
  });
}

// ============================================================================
// 6. DOWNLOAD MANAGER & FLOATING PROGRESS DOCK
// ============================================================================
async function fetchDownloadSnapshot() {
  try {
    const res = await fetch('/api/downloads');
    const data = await res.json();
    if (data && data.ok) applyDownloadSnapshot(data);
  } catch (_) {}
}

function applyDownloadSnapshot(payload) {
  if (!payload) return;
  const prevInFlight = (DOWNLOAD_SUMMARY.active_count || 0) + (DOWNLOAD_SUMMARY.queued_count || 0) + (DOWNLOAD_SUMMARY.applying_count || 0);
  if (Array.isArray(payload.downloads)) DOWNLOAD_LIST = payload.downloads;
  if (payload.summary) DOWNLOAD_SUMMARY = payload.summary;

  const inFlight = (DOWNLOAD_SUMMARY.active_count || 0) + (DOWNLOAD_SUMMARY.queued_count || 0) + (DOWNLOAD_SUMMARY.applying_count || 0);
  const spd = DOWNLOAD_SUMMARY.total_speed_bps || 0;
  if (spd > PEAK_SESSION_SPEED) PEAK_SESSION_SPEED = spd;

  if (inFlight > 0) {
    DOCK_DISMISSED = false;
    if (DOCK_AUTO_HIDE_TIMER) { clearTimeout(DOCK_AUTO_HIDE_TIMER); DOCK_AUTO_HIDE_TIMER = null; }
    SPEED_HISTORY.push(spd);
    if (SPEED_HISTORY.length > 36) SPEED_HISTORY.shift();
  } else if (prevInFlight > 0 && inFlight === 0) {
    SPEED_HISTORY.push(0);
    if (SPEED_HISTORY.length > 36) SPEED_HISTORY.shift();
  }

  // Update sidebar Downloads badge
  const navDlBadge = document.getElementById('navDownloadsBadge');
  if (navDlBadge) {
    navDlBadge.style.display = inFlight > 0 ? 'inline-block' : 'none';
    navDlBadge.textContent = String(inFlight);
  }

  renderFloatingDownloadDock();
  if (ACTIVE_TAB === 'downloads') renderDownloadManager();
  if (ACTIVE_TAB === 'resources') renderDictPacks();
}

function openDownloadCenterFromDock() {
  switchTab('downloads');
}

function dismissFloatingDock(ev) {
  ev.stopPropagation();
  DOCK_DISMISSED = true;
  renderFloatingDownloadDock();
}

function renderFloatingDownloadDock() {
  const dock = document.getElementById('floatingDownloadDock');
  if (!dock) return;

  const s = DOWNLOAD_SUMMARY || {};
  const active = DOWNLOAD_LIST.filter(d => d.status === 'downloading' || d.status === 'applying');
  const queued = DOWNLOAD_LIST.filter(d => d.status === 'queued');
  const inFlight = active.length + queued.length;
  const recentErr = DOWNLOAD_LIST.find(d => d.status === 'error' && (Date.now() - (d.updated_ms || 0)) < 25000);
  const recentDone = DOWNLOAD_LIST.find(d => d.status === 'done' && (Date.now() - (d.updated_ms || 0)) < 9000);

  // Hide dock when already viewing the full Download Manager page, or when idle & dismissed
  if (ACTIVE_TAB === 'downloads' || DOCK_DISMISSED || (inFlight === 0 && !recentErr && !recentDone)) {
    dock.style.display = 'none';
    return;
  }

  dock.style.display = 'flex';
  const ring = document.getElementById('floatDlRingFg');
  const pctEl = document.getElementById('floatDlPct');
  const titleEl = document.getElementById('floatDlTitle');
  const qBadge = document.getElementById('floatDlQueueBadge');
  const barFill = document.getElementById('floatDlBarFill');
  const speedEl = document.getElementById('floatDlSpeed');
  const etaEl = document.getElementById('floatDlEta');
  const closeBtn = document.getElementById('floatDlCloseBtn');
  const chevron = document.getElementById('floatDlChevron');
  const circ = 100.53;

  if (inFlight > 0) {
    dock.className = 'float-dl';
    const primary = active[0] || queued[0];
    const pct = s.overall_pct !== null && s.overall_pct !== undefined
      ? Math.round(s.overall_pct)
      : (primary && primary.total_bytes ? Math.round((primary.bytes_downloaded * 100) / primary.total_bytes) : null);

    if (ring) ring.style.strokeDashoffset = String(pct !== null ? circ * (1 - Math.min(100, pct) / 100) : circ * 0.65);
    if (pctEl) pctEl.textContent = pct !== null ? `${pct}%` : '…';
    if (titleEl) {
      const baseName = primary ? (primary.title || primary.file_name || primary.key) : '正在下载…';
      titleEl.textContent = inFlight > 1 ? `总进度 · ${baseName}` : baseName;
    }
    const extraCnt = Math.max(0, inFlight - 1);
    if (qBadge) {
      qBadge.style.display = extraCnt > 0 ? 'inline-block' : 'none';
      qBadge.textContent = `共 ${inFlight} 项`;
    }
    if (barFill) barFill.style.width = `${pct !== null ? Math.max(4, Math.min(100, pct)) : 35}%`;
    if (speedEl) {
      speedEl.textContent = primary && primary.status === 'applying' ? '正在加载生效' : fmtSpeed(s.total_speed_bps);
    }
    if (etaEl) {
      etaEl.textContent = s.eta_seconds !== null && s.eta_seconds !== undefined
        ? '剩余 ' + fmtEta(s.eta_seconds)
        : (primary && primary.total_bytes ? `${fmtBytes(primary.bytes_downloaded)} / ${fmtBytes(primary.total_bytes)}` : fmtBytes(s.total_bytes_downloaded));
    }
    if (closeBtn) closeBtn.style.display = 'none';
    if (chevron) chevron.style.display = 'block';
  } else if (recentErr) {
    dock.className = 'float-dl state-error';
    if (ring) ring.style.strokeDashoffset = '0';
    if (pctEl) pctEl.textContent = '!';
    if (titleEl) titleEl.textContent = '下载异常：' + (recentErr.title || recentErr.file_name);
    if (qBadge) qBadge.style.display = 'none';
    if (barFill) barFill.style.width = '100%';
    if (speedEl) speedEl.textContent = '点击查看详情';
    if (etaEl) etaEl.textContent = '可一键重试';
    if (closeBtn) closeBtn.style.display = 'flex';
    if (chevron) chevron.style.display = 'none';
  } else if (recentDone) {
    dock.className = 'float-dl state-done';
    if (ring) ring.style.strokeDashoffset = '0';
    if (pctEl) pctEl.textContent = '✓';
    if (titleEl) titleEl.textContent = '下载完成：' + (recentDone.title || recentDone.file_name);
    if (qBadge) qBadge.style.display = 'none';
    if (barFill) barFill.style.width = '100%';
    if (speedEl) speedEl.textContent = fmtBytes(recentDone.bytes_downloaded);
    if (etaEl) etaEl.textContent = '点击查看记录';
    if (closeBtn) closeBtn.style.display = 'flex';
    if (chevron) chevron.style.display = 'none';
    if (!DOCK_AUTO_HIDE_TIMER) {
      DOCK_AUTO_HIDE_TIMER = setTimeout(() => {
        DOCK_AUTO_HIDE_TIMER = null;
        renderFloatingDownloadDock();
      }, 9500);
    }
  }
}

function renderSparklineSvg() {
  const svg = document.getElementById('dlSparkline');
  if (!svg) return;
  const pts = SPEED_HISTORY.length >= 2 ? SPEED_HISTORY : [0, 0];
  const maxV = Math.max(1024, ...pts);
  const w = 200;
  const h = 34;
  const coords = pts.map((v, i) => {
    const x = (i / (pts.length - 1)) * w;
    const y = h - 3 - ((v / maxV) * (h - 7));
    return [x.toFixed(1), y.toFixed(1)];
  });
  const line = coords.map(c => c.join(',')).join(' ');
  const area = `0,${h} ${line} ${w},${h}`;
  svg.innerHTML = `
    <defs>
      <linearGradient id="dlSpkGrad" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.32"/>
        <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.02"/>
      </linearGradient>
    </defs>
    <polygon points="${area}" fill="url(#dlSpkGrad)" />
    <polyline points="${line}" fill="none" stroke="var(--accent)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />`;
}

function renderDownloadManager() {
  const s = DOWNLOAD_SUMMARY || {};
  const inFlightCount = (s.active_count || 0) + (s.queued_count || 0) + (s.applying_count || 0);

  // Telemetry Cards
  const mSpeed = document.getElementById('dlMetricSpeed');
  const mPeak = document.getElementById('dlMetricPeak');
  const mPct = document.getElementById('dlMetricPct');
  const mBytes = document.getElementById('dlMetricBytes');
  const mFill = document.getElementById('dlOverallFill');
  const mQueue = document.getElementById('dlMetricQueue');
  const mDone = document.getElementById('dlMetricDoneCount');
  const mQSub = document.getElementById('dlMetricQueueSub');
  const mEta = document.getElementById('dlMetricEta');
  const mMirror = document.getElementById('dlMetricMirror');
  const mEtaSub = document.getElementById('dlMetricEtaSub');

  if (mSpeed) mSpeed.textContent = fmtSpeed(s.total_speed_bps || 0);
  if (mPeak) mPeak.textContent = PEAK_SESSION_SPEED > 0 ? ('峰值 ' + fmtSpeed(PEAK_SESSION_SPEED)) : '峰值 --';
  renderSparklineSvg();

  const overallPct = (s.overall_pct !== null && s.overall_pct !== undefined) ? Math.round(s.overall_pct) : null;
  if (mPct) mPct.textContent = inFlightCount > 0 ? (overallPct !== null ? overallPct + '%' : '进行中') : (DOWNLOAD_LIST.length ? '100%' : '--');
  if (mBytes) {
    mBytes.textContent = inFlightCount > 0
      ? (s.total_bytes_expected ? `${fmtBytes(s.total_bytes_downloaded)} / ${fmtBytes(s.total_bytes_expected)}` : fmtBytes(s.total_bytes_downloaded))
      : `共 ${DOWNLOAD_LIST.length} 项记录`;
  }
  if (mFill) mFill.style.width = `${inFlightCount > 0 ? (overallPct !== null ? overallPct : 30) : (DOWNLOAD_LIST.length ? 100 : 0)}%`;

  if (mQueue) mQueue.textContent = inFlightCount > 0 ? `${s.active_count + (s.applying_count || 0)} 进行 · ${s.queued_count || 0} 排队` : '空闲';
  if (mDone) mDone.textContent = `已完成 ${s.done_count || 0}`;
  if (mQSub) mQSub.textContent = s.error_count > 0 ? `${s.error_count} 项失败可重试` : '最多 2 项并行下载';

  if (mEta) mEta.textContent = inFlightCount > 0 ? fmtEta(s.eta_seconds) : '--';
  const mirPreset = (CATALOG && CATALOG.mirror && CATALOG.mirror.preset) || 'github';
  if (mMirror) mMirror.textContent = MIRROR_LABELS[mirPreset] || 'GitHub 源';
  if (mEtaSub) mEtaSub.textContent = inFlightCount > 0 ? '根据当前实时速率动态估算' : '等待新下载任务';

  const cancelAllBtn = document.getElementById('btnCancelAllDl');
  if (cancelAllBtn) cancelAllBtn.style.display = inFlightCount > 0 ? 'inline-flex' : 'none';

  // Filter & Partition
  const filtered = DOWNLOAD_LIST.filter(d => {
    if (ACTIVE_DL_FILTER === 'active') return d.status === 'downloading' || d.status === 'queued' || d.status === 'applying';
    if (ACTIVE_DL_FILTER === 'done') return d.status === 'done';
    if (ACTIVE_DL_FILTER === 'error') return d.status === 'error' || d.status === 'cancelled';
    return true;
  });

  const activeItems = filtered.filter(d => d.status === 'downloading' || d.status === 'queued' || d.status === 'applying');
  const historyItems = filtered.filter(d => d.status !== 'downloading' && d.status !== 'queued' && d.status !== 'applying');

  const actSec = document.getElementById('dlActiveSection');
  const actList = document.getElementById('dlActiveList');
  const actHead = document.getElementById('dlActiveHeading');
  const histSec = document.getElementById('dlHistorySection');
  const histList = document.getElementById('dlHistoryList');
  const histHead = document.getElementById('dlHistoryHeading');
  const emptyEl = document.getElementById('dlEmptyState');

  const renderTaskCard = d => {
    const pct = d.status === 'done'
      ? 100
      : (d.total_bytes ? Math.min(100, Math.round((d.bytes_downloaded * 100) / d.total_bytes)) : null);
    const barW = d.status === 'done' ? 100 : (d.status === 'queued' ? 12 : (pct !== null ? Math.max(3, pct) : 35));
    const statusMap = {
      downloading: { cls: 'active', txt: '下载中', ico: '↓' },
      applying: { cls: 'ai', txt: '加载生效中', ico: '⚙' },
      queued: { cls: 'warn', txt: '排队中', ico: '◷' },
      done: { cls: 'ok', txt: '已完成', ico: '✓' },
      error: { cls: 'err', txt: '失败', ico: '!' },
      cancelled: { cls: 'muted', txt: '已取消', ico: '×' },
    };
    const st = statusMap[d.status] || statusMap.queued;
    const isInFlight = d.status === 'downloading' || d.status === 'queued' || d.status === 'applying';
    const dur = d.finished_ms && d.started_ms ? fmtDurationMs(d.finished_ms - d.started_ms) : '';
    const retryFn = RETRY_ACTIONS.has(d.key);

    let actions = '';
    if (d.status === 'downloading' || d.status === 'queued') {
      actions = `<button class="btn btn-xs btn-danger" onclick="cancelSingleDownload(${jsArg(d.id)})">取消</button>`;
    } else if (!isInFlight) {
      actions = `
        ${d.status === 'error' || d.status === 'cancelled'
          ? `<button class="btn btn-xs btn-primary" onclick="retryDownloadTask(${jsArg(d.key)})">${retryFn ? '重试' : '重新下载'}</button>` : ''}
        <button class="btn btn-xs btn-ghost" onclick="removeDownloadRecord(${jsArg(d.id)})">移除</button>`;
    }

    return `
      <div class="dl-task-card ${escAttr(d.status)}">
        <div class="dl-task-top">
          <div class="dl-task-title-wrap">
            <div class="dl-file-ico">${st.ico}</div>
            <div style="flex:1;min-width:0">
              <div class="dl-task-name">
                <span>${escHtml(d.title || d.file_name || d.key)}</span>
                <span class="status-pill ${st.cls}">${st.txt}</span>
                ${d.mirror_label ? `<span class="chip-muted">${escHtml(d.mirror_label)}</span>` : ''}
                ${d.attempt > 1 ? `<span class="status-pill warn">重试 ${d.attempt}/${d.max_attempts || 3}</span>` : ''}
              </div>
              <div class="dl-task-path">${escHtml(d.key)}${d.file_name && d.key !== d.file_name ? '' : ''}</div>
            </div>
          </div>
          <div class="btn-group">${actions}</div>
        </div>

        <div class="dl-progress-track">
          <div class="dl-progress-fill" style="width:${barW}%"></div>
        </div>

        <div class="dl-task-stats">
          <div class="dl-stat-chips mono">
            <span class="dl-stat-item">进度 <strong>${pct !== null ? pct + '%' : (isInFlight ? '拉流中' : '--')}</strong></span>
            <span class="dl-stat-item">大小 <strong>${fmtBytes(d.bytes_downloaded)}${d.total_bytes ? ' / ' + fmtBytes(d.total_bytes) : ''}</strong></span>
            ${d.status === 'downloading' ? `<span class="dl-stat-item">速度 <strong style="color:var(--accent)">${fmtSpeed(d.speed_bps)}</strong></span>` : ''}
            ${d.status === 'downloading' ? `<span class="dl-stat-item">剩余 <strong>${fmtEta(d.eta_seconds)}</strong></span>` : ''}
            ${d.status === 'done' && dur ? `<span class="dl-stat-item">耗时 <strong>${dur}</strong> · 均速 <strong>${fmtSpeed(d.speed_bps)}</strong></span>` : ''}
            ${d.finished_ms ? `<span class="dl-stat-item">${fmtClock(d.finished_ms)}</span>` : ''}
          </div>
          <div style="${d.status === 'error' ? 'color:var(--danger);font-weight:600' : ''}">${escHtml(d.message || '')}</div>
        </div>
      </div>`;
  };

  if (actSec && actList) {
    actSec.style.display = activeItems.length ? 'flex' : 'none';
    if (actHead) actHead.textContent = `正在下载与队列（${activeItems.length}）`;
    actList.innerHTML = activeItems.map(renderTaskCard).join('');
  }
  if (histSec && histList) {
    histSec.style.display = historyItems.length ? 'flex' : 'none';
    if (histHead) histHead.textContent = `历史记录（${historyItems.length}）`;
    histList.innerHTML = historyItems.map(renderTaskCard).join('');
  }
  if (emptyEl) {
    emptyEl.style.display = (!activeItems.length && !historyItems.length) ? 'flex' : 'none';
  }
}

async function cancelSingleDownload(id) {
  await fetch('/api/downloads/cancel', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id }),
  });
  toast('已取消下载任务');
  fetchDownloadSnapshot();
}

async function cancelAllDownloads() {
  await fetch('/api/downloads/cancel', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ all: true }),
  });
  toast('已取消全部活跃与排队下载');
  fetchDownloadSnapshot();
}

async function clearFinishedDownloads() {
  await fetch('/api/downloads/clear', { method: 'POST' });
  fetchDownloadSnapshot();
}

async function removeDownloadRecord(id) {
  await fetch('/api/downloads/remove', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id }),
  });
  fetchDownloadSnapshot();
}

function retryDownloadTask(relKey) {
  const fn = RETRY_ACTIONS.get(relKey);
  if (fn) { fn(); return; }
  downloadPackAsset(relKey, true);
}

// ============================================================================
// Resource & Pack API Actions
// ============================================================================
async function syncRemotePacks() {
  const key = '__sync__';
  if (ACTIVE_DOWNLOADS.has(key)) return;
  ACTIVE_DOWNLOADS.add(key);
  const btn = document.getElementById('syncRemoteBtn');
  if (btn) { btn.disabled = true; btn.textContent = '刷新中…'; }
  try {
    const res = await fetch('/api/packs/sync', { method: 'POST' });
    const data = await res.json();
    if (data.ok) {
      if (data.presets) PRESETS = data.presets;
      if (data.catalog) CATALOG = data.catalog;
      if (data.stats) STATS = data.stats;
      const updCnt = (CATALOG && CATALOG.updates_available) || 0;
      renderAll();
      toast(updCnt > 0 ? `清单已更新：发现 ${updCnt} 项可更新` : '云端资源目录已同步');
    } else {
      toast(data.error || '同步失败', true);
    }
  } catch (e) {
    toast('同步请求失败: ' + e.message, true);
  } finally {
    ACTIVE_DOWNLOADS.delete(key);
    if (btn) { btn.disabled = false; btn.textContent = '刷新云端清单'; }
    renderDictPacks();
    fetchDownloadSnapshot();
  }
}

async function callResourceAction(url, payload, okMsg, isDownload = true) {
  const lockKey = String(payload.path || payload.id || payload._lock || url).replace(/\\/g, '/');
  if (ACTIVE_DOWNLOADS.has(lockKey) || ACTIVE_LOCAL_OPS.has(lockKey)) return false;
  if (isDownload) {
    DOCK_DISMISSED = false;
    ACTIVE_DOWNLOADS.add(lockKey);
    if (payload.path) RETRY_ACTIONS.set(lockKey, () => callResourceAction(url, payload, okMsg, true));
    renderDictPacks();
  } else {
    ACTIVE_LOCAL_OPS.add(lockKey);
    renderDictPacks();
  }
  try {
    const res = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    const data = await res.json();
    if (data.ok) {
      if (data.config) {
        CFG = data.config;
        SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
        recordServerInputState(CFG);
      }
      if (data.stats) STATS = data.stats;
      if (data.presets) PRESETS = data.presets;
      if (data.catalog) CATALOG = data.catalog;
      ACTIVE_DOWNLOADS.delete(lockKey);
      ACTIVE_LOCAL_OPS.delete(lockKey);
      renderAll();
      if (okMsg) toast(okMsg);
      runSandbox();
      return true;
    } else {
      ACTIVE_DOWNLOADS.delete(lockKey);
      ACTIVE_LOCAL_OPS.delete(lockKey);
      renderDictPacks();
      if (data.error && !String(data.error).includes('取消')) toast(data.error, true);
      return false;
    }
  } catch (e) {
    ACTIVE_DOWNLOADS.delete(lockKey);
    ACTIVE_LOCAL_OPS.delete(lockKey);
    renderDictPacks();
    toast('请求失败: ' + e.message, true);
    return false;
  } finally {
    fetchDownloadSnapshot();
  }
}

function toggleBaseDict(path, kind, enable, force = false, downloaded = false) {
  const isDl = enable && (!!force || !downloaded);
  callResourceAction('/api/packs/base_dict', { path, kind, enable, force: !!force }, enable ? '基础词库已生效' : '已停用该词库', isDl);
}
function configNgram(path, slot, enable, force = false, downloaded = false) {
  const isDl = enable && (!!force || !downloaded);
  callResourceAction('/api/packs/ngram', { path, slot, enable, force: !!force }, enable ? '语言模型已生效' : '已停用语言模型', isDl);
}
function downloadPackAsset(path, force) {
  callResourceAction('/api/packs/download', { path, force: !!force }, force ? '已更新至最新版' : '资源已下载到本地', true);
}
function applySpPack(id, path, force, downloaded = false) {
  callResourceAction('/api/packs/apply_shuangpin', { id, path, force: !!force }, '已应用双拼方案：' + (SCHEME_LABELS[id] || id), !!force || !downloaded);
}
function applyNumPack(path, force, downloaded = false) {
  callResourceAction('/api/packs/apply_number_map', { path, force: !!force }, '已应用数字映射', !!force || !downloaded);
}
function applySymPack(path, force, downloaded = false) {
  callResourceAction('/api/packs/apply_symbol_map', { path, force: !!force }, '已应用符号映射', !!force || !downloaded);
}
function applyLayoutPack(id, path, force, downloaded = false) {
  callResourceAction('/api/packs/apply_layout', { id, path, force: !!force }, '已应用布局：' + (LAYOUT_LABELS[id] || id), !!force || !downloaded);
}
function toggleEmojiPack(relPath, enable, force = false, downloaded = false) {
  callResourceAction('/api/packs/emoji', { path: relPath, enable, force: !!force }, enable ? '已启用 Emoji 映射' : '已停用 Emoji 映射', enable && (!!force || !downloaded));
}
function clearSpPack() { callResourceAction('/api/packs/clear_shuangpin', { _lock: 'clear_shuangpin' }, '已停用双拼方案', false); }
function clearNumPack() { callResourceAction('/api/packs/clear_number_map', { _lock: 'clear_number_map' }, '已停用数字映射', false); }
function clearSymPack() { callResourceAction('/api/packs/clear_symbol_map', { _lock: 'clear_symbol_map' }, '已停用符号映射', false); }
function clearLayoutPack() { callResourceAction('/api/packs/clear_layout', { _lock: 'clear_layout' }, '已停用键盘布局', false); }

function deleteLocalAsset(path) {
  if (!confirm('确定删除本地缓存文件 ' + path + '？')) return;
  callResourceAction('/api/packs/delete', { path }, '已删除本地缓存', false);
}

async function mountCatalogPack(id, path, alreadyDownloaded, includeExtends = false) {
  const boost = (CFG.dict_packs && CFG.dict_packs.default_boost) || 3.6;
  await callPackApi('/api/packs/add', { id, path, boost, include_extends: !!includeExtends }, includeExtends ? `已安装 ${id} 及关联品类` : `已挂载：${id}`, !alreadyDownloaded);
}

async function mountCustomPack() {
  const id = document.getElementById('customPackId').value.trim();
  const path = document.getElementById('customPackPath').value.trim();
  const boost = +document.getElementById('customPackBoost').value || 3.6;
  if (!id || !path) return toast('请填写包 ID 与路径', true);
  const ok = await callPackApi('/api/packs/add', { id, path, boost }, `已挂载：${id}`, false);
  if (ok) {
    document.getElementById('customPackId').value = '';
    document.getElementById('customPackPath').value = '';
  }
}

async function removePack(id) { await callPackApi('/api/packs/remove', { id }, `已卸载：${id}`, false); }
async function togglePack(id, enabled) { await callPackApi('/api/packs/toggle', { id, enabled }, enabled ? `已启用：${id}` : `已停用：${id}`, false); }
async function updatePackBoost(id, boost) { await callPackApi('/api/packs/boost', { id, boost }, `已更新权重 = ${boost}`, false); }
async function reloadOnePack(id, refreshRemote) { await callPackApi('/api/packs/reload', { id, refresh_remote: !!refreshRemote }, refreshRemote ? `已更新：${id}` : `已重载：${id}`, !!refreshRemote); }
async function reloadAllPacks(refreshRemote) { await callPackApi('/api/packs/reload', { refresh_remote: !!refreshRemote }, '已重载全部词典包', !!refreshRemote); }

async function callPackApi(url, payload, okMsg, isDownload = true) {
  const lockKey = String(payload.path || payload.id || url).replace(/\\/g, '/');
  if (ACTIVE_DOWNLOADS.has(lockKey)) return false;
  if (isDownload) DOCK_DISMISSED = false;
  ACTIVE_DOWNLOADS.add(lockKey);
  if (payload.path) RETRY_ACTIONS.set(lockKey, () => callPackApi(url, payload, okMsg, true));
  renderDictPacks();
  try {
    const res = await fetch(url, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload) });
    const data = await res.json();
    if (data.ok) {
      if (data.config) { CFG = data.config; SAVED_CFG_SNAPSHOT = canonicalJson(CFG); recordServerInputState(CFG); }
      if (data.stats) STATS = data.stats;
      if (data.catalog) CATALOG = data.catalog;
      ACTIVE_DOWNLOADS.delete(lockKey);
      renderAll();
      toast(okMsg);
      runSandbox();
      return true;
    } else {
      ACTIVE_DOWNLOADS.delete(lockKey);
      renderDictPacks();
      if (data.error && !String(data.error).includes('取消')) toast(data.error, true);
      return false;
    }
  } catch (e) {
    ACTIVE_DOWNLOADS.delete(lockKey);
    renderDictPacks();
    toast('请求失败: ' + e.message, true);
    return false;
  } finally {
    fetchDownloadSnapshot();
  }
}

// ============================================================================
// 7. MIXED CHANNELS & DECODER
// ============================================================================
function renderChannels() {
  const grid = document.getElementById('channelsGrid');
  if (!grid) return;
  grid.innerHTML = '';
  for (const m of CHANNEL_META) {
    const ch = CFG.channels[m.key];
    const div = document.createElement('div');
    div.className = 'ch-card';
    div.innerHTML = `
      <div class="ch-head">
        <span class="ch-tag"><span class="ch-pill" style="background:${m.color}"></span>${m.name}</span>
        <label class="switch"><input type="checkbox" ${ch.enabled ? 'checked' : ''} onchange="CFG.channels.${m.key}.enabled=this.checked;updateToolboxShortcutHints();markDirty()" /><span class="slider"></span></label>
      </div>
      <div class="ctrl-pair">
        <span style="font-size:12px;color:var(--muted);width:74px">权重</span>
        <input type="range" min="0" max="8" step="0.1" value="${ch.weight}" style="flex:1"
          oninput="CFG.channels.${m.key}.weight=+this.value;this.nextElementSibling.value=this.value;markDirty()" />
        <input type="number" step="0.1" value="${ch.weight}"
          onchange="CFG.channels.${m.key}.weight=+this.value;this.previousElementSibling.value=this.value;markDirty()" />
      </div>
      <div class="ctrl-pair">
        <span style="font-size:12px;color:var(--muted);width:74px">边偏置</span>
        <input type="range" min="-8" max="4" step="0.1" value="${ch.edge_bias}" style="flex:1"
          oninput="CFG.channels.${m.key}.edge_bias=+this.value;this.nextElementSibling.value=this.value;markDirty()" />
        <input type="number" step="0.1" value="${ch.edge_bias}"
          onchange="CFG.channels.${m.key}.edge_bias=+this.value;this.previousElementSibling.value=this.value;markDirty()" />
      </div>`;
    grid.appendChild(div);
  }
  updateChannelPresetButtons();
  updateToolboxShortcutHints();
}

function updateChannelPresetButtons() {
  if (!CFG || !CFG.channels) return;
  const check = pred => CHANNEL_META.every(m => !!(CFG.channels[m.key] && CFG.channels[m.key].enabled) === pred(m.key));
  const states = {
    all: check(() => true),
    sp: check(k => k === 'shuangpin' || k === 'symbol'),
    qp: check(k => k === 'quanpin' || k === 'english' || k === 'symbol'),
  };
  const labels = { all: '全部开启', sp: '双拼+符号', qp: '全拼+英文' };
  for (const [k, active] of Object.entries(states)) {
    const btn = document.getElementById('chPreset-' + k);
    if (!btn) continue;
    btn.disabled = active;
    btn.className = active ? 'btn btn-sm btn-active' : 'btn btn-sm';
    btn.textContent = active ? (labels[k] + ' ✓') : labels[k];
  }
}

function channelPreset(kind) {
  for (const m of CHANNEL_META) {
    if (kind === 'all') CFG.channels[m.key].enabled = true;
    else if (kind === 'sp') CFG.channels[m.key].enabled = (m.key === 'shuangpin' || m.key === 'symbol');
    else if (kind === 'qp') CFG.channels[m.key].enabled = (m.key === 'quanpin' || m.key === 'english' || m.key === 'symbol');
  }
  renderChannels();
  markDirty();
}

function renderDecoder() {
  buildFieldList('decoderFields', CFG.decoder, [
    { key: 'lm_weight', label: '词级 3-gram 权重 (lm_weight)', min: 0, max: 3, step: 0.05 },
    { key: 'char_lm_weight', label: '字级 3-gram 权重 (char_lm_weight)', min: 0, max: 3, step: 0.05 },
    { key: 'lex_weight', label: '词典词频先验 (lex_weight)', min: 0, max: 2, step: 0.05 },
    { key: 'switch_penalty', label: '跨通道切换惩罚 (switch_penalty)', min: 0, max: 5, step: 0.05 },
    { key: 'allow_raw_fallback', label: '允许原串兜底 (allow_raw_fallback)', type: 'bool' },
    { key: 'raw_char_penalty', label: '原串单字符罚分 (raw_char_penalty)', min: -30, max: 0, step: 0.5 },
    { key: 'raw_edge_bias', label: '原串边偏置 (raw_edge_bias)', min: -10, max: 0, step: 0.2 },
    { key: 'beam_size', label: 'Beam Search 宽度 (beam_size)', min: 16, max: 256, step: 8, int: true },
    { key: 'max_per_state', label: '单状态假设上限 (max_per_state)', min: 2, max: 20, step: 1, int: true },
    { key: 'jianpin_min_len', label: '简拼最小长度 (jianpin_min_len)', min: 2, max: 6, step: 1, int: true },
    { key: 'english_min_len', label: '英文最小长度 (english_min_len)', min: 1, max: 6, step: 1, int: true },
    { key: 'max_number_len', label: '连续数字最大长度 (max_number_len)', min: 4, max: 32, step: 1, int: true },
    { key: 'max_single_char_candidates', label: '单字最大候选数', min: 4, max: 40, step: 1, int: true },
    { key: 'max_word_candidates', label: '多字词最大候选数', min: 4, max: 30, step: 1, int: true },
  ]);
}

// ============================================================================
// 8. CONTEXT & SPATIAL
// ============================================================================
function renderContext() {
  if (!CFG.context) {
    CFG.context = {
      enabled: true, left_window_chars: 32, right_window_chars: 16, use_right_context: true,
      hotword_boost: 7.5, doc_word_boost: 4.5, doc_en_boost: 5.0, doc_num_boost: 3.2,
      doc_bigram_boost: 2.2, max_doc_terms: 8192, max_boost_per_edge: 12.0,
    };
  }
  renderContextStatsOnly();
  buildFieldList('contextFields', CFG.context, [
    { key: 'enabled', label: '启用上下文感知', type: 'bool' },
    { key: 'use_right_context', label: '启用光标下文边界打分', type: 'bool' },
    { key: 'left_window_chars', label: '上文窗口字数', min: 0, max: 128, step: 4, int: true },
    { key: 'right_window_chars', label: '下文窗口字数', min: 0, max: 64, step: 2, int: true },
    { key: 'hotword_boost', label: '热词增益 (hotword_boost)', min: 0, max: 20, step: 0.5 },
    { key: 'doc_word_boost', label: '页面中文词增益', min: 0, max: 15, step: 0.2 },
    { key: 'doc_en_boost', label: '页面英文/标识符增益', min: 0, max: 15, step: 0.2 },
    { key: 'doc_num_boost', label: '页面数字增益', min: 0, max: 12, step: 0.2 },
    { key: 'doc_bigram_boost', label: '专名汉字二元对增益', min: 0, max: 10, step: 0.2 },
    { key: 'max_doc_terms', label: '单类最大索引词数', min: 512, max: 32768, step: 512, int: true },
    { key: 'max_boost_per_edge', label: '单边最大加分上限', min: 1, max: 30, step: 0.5 },
  ]);
}

function renderContextStatsOnly() {
  const sr = document.getElementById('contextStatsRow');
  const hr = document.getElementById('contextHotwordsRow');
  if (sr && STATS && STATS.context) {
    const c = STATS.context;
    sr.innerHTML = `
      <span class="stat-badge">上文 <strong>${escHtml(c.left_context || '空')}</strong></span>
      <span class="stat-badge">下文 <strong>${escHtml(c.right_context || '空')}</strong></span>
      <span class="stat-badge">页面字符 <strong>${c.source_chars}</strong></span>
      <span class="stat-badge">热词 <strong>${c.hotword_count}</strong></span>
      <span class="stat-badge">中文词 <strong>${c.zh_terms}</strong></span>
      <span class="stat-badge">英文词 <strong>${c.en_terms}</strong></span>
      <span class="stat-badge">专名对 <strong>${c.char_bigrams}</strong></span>`;
    if (hr) {
      const hws = c.hotwords_preview || [];
      hr.innerHTML = hws.length
        ? '<span style="font-size:12px;color:var(--muted)">已抓热词:</span> ' + hws.map(w => `<span class="chip">${escHtml(w)}</span>`).join('')
        : '<span style="font-size:12px;color:var(--muted)">暂无热词</span>';
    }
  }
}

async function applyManualContext() {
  const res = await fetch('/api/context', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      left_context: document.getElementById('ctxLeftInput').value,
      right_context: document.getElementById('ctxRightInput').value,
      hotwords: document.getElementById('ctxHotwordsInput').value,
      page_text: document.getElementById('ctxPageTextInput').value,
    }),
  });
  const data = await res.json();
  if (data.ok) { STATS = data.stats; renderContext(); toast('已注入上下文'); runSandbox(); }
}

async function clearLiveContext() {
  const res = await fetch('/api/context/clear', { method: 'POST' });
  const data = await res.json();
  if (data.ok) { STATS = data.stats; renderContext(); toast('已清空上下文缓存'); }
}

async function refreshLogs() {
  try {
    const res = await fetch('/api/logs');
    const data = await res.json();
    if (!data.ok) return;
    if (data.log_path) document.getElementById('logPathLabel').textContent = data.log_path;
    if (data.stats) { STATS = data.stats; renderContextStatsOnly(); }
    const box = document.getElementById('liveLogBox');
    if (box) {
      LIVE_LOG_LINES = Array.isArray(data.logs) ? data.logs.slice(-200) : [];
      box.textContent = LIVE_LOG_LINES.length ? LIVE_LOG_LINES.join('\n') : '（暂无日志）';
      box.scrollTop = box.scrollHeight;
    }
  } catch (_) {}
}

async function clearLogs() {
  const res = await fetch('/api/logs/clear', { method: 'POST' });
  const data = await res.json();
  if (data.ok) {
    LIVE_LOG_LINES = [];
    const box = document.getElementById('liveLogBox');
    if (box) box.textContent = '（日志已清空）';
    toast('日志已清空');
  }
}

function activeLayout() {
  if (CFG.spatial.custom_layout) return CFG.spatial.custom_layout;
  if (PRESETS && PRESETS.layouts && PRESETS.layouts[CFG.spatial.layout_name]) return PRESETS.layouts[CFG.spatial.layout_name];
  return { name: '', unit_x: 0.1, unit_y: 0.3, keys: [] };
}

function renderSpatial() {
  const lsel = document.getElementById('layoutSelect');
  const lmap = (PRESETS && PRESETS.layouts) || {};
  const lkeys = Object.keys(lmap);
  const orderedLayouts = ['mobile', 'qwerty', ...lkeys.filter(k => k !== 'mobile' && k !== 'qwerty')].filter(k => lmap[k]);
  if (!orderedLayouts.length) {
    lsel.innerHTML = '<option value="">尚未下载布局</option>';
    lsel.value = '';
  } else {
    lsel.innerHTML = orderedLayouts.map(k => `<option value="${escAttr(k)}">${escHtml(LAYOUT_LABELS[k] || k)}</option>`).join('');
    lsel.value = lmap[CFG.spatial.layout_name] ? CFG.spatial.layout_name : orderedLayouts[0];
  }

  const layout = activeLayout();
  const hasKeys = layout && Array.isArray(layout.keys) && layout.keys.length > 0;
  const isCustom = !!CFG.spatial.custom_layout && hasKeys && !lmap[CFG.spatial.custom_layout.name];
  document.getElementById('useCustomLayout').checked = isCustom;
  document.getElementById('customLayoutCard').style.display = isCustom ? 'block' : 'none';
  document.getElementById('spatialUnitInfo').textContent = `unit_x=${layout.unit_x} · unit_y=${layout.unit_y} · ${(layout.keys || []).length} 键`;

  const svg = document.getElementById('spatialSvg');
  if (!hasKeys) {
    svg.innerHTML = `<text x="500" y="160" text-anchor="middle" fill="var(--muted)" font-size="16">尚未下载空间键盘布局，请前往「资源中心 → 双拼 / 映射 / 布局」下载</text>`;
  } else {
    let html = '';
    for (const k of layout.keys) {
      const x = (k.x - k.width / 2) * 1000 + 4;
      const y = (k.y - k.height / 2) * 320 + 6;
      const w = k.width * 1000 - 8;
      const h = k.height * 320 - 12;
      html += `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="12" fill="var(--surface)" stroke="var(--border-strong)" stroke-width="1.5"/>
        <text x="${k.x * 1000}" y="${k.y * 320 - 2}" text-anchor="middle" dominant-baseline="central" fill="var(--text)" font-size="22" font-weight="700">${escHtml(k.key.toUpperCase())}</text>
        <text x="${k.x * 1000}" y="${k.y * 320 + 24}" text-anchor="middle" fill="var(--muted)" font-size="11">${k.x.toFixed(2)},${k.y.toFixed(2)}</text>`;
    }
    svg.innerHTML = html;
  }

  buildFieldList('spatialFields', CFG.spatial, [
    { key: 'default_sigma', label: '触控不确定度 σ (default_sigma)', min: 0.15, max: 1.5, step: 0.05 },
    { key: 'spatial_weight', label: '空间对数似然权重 (spatial_weight)', min: 0.5, max: 8.0, step: 0.1 },
    { key: 'max_touch_candidates', label: '单次触控最大候选键数', min: 1, max: 8, step: 1, int: true },
    { key: 'touch_radius', label: '触控搜索半径 (touch_radius)', min: 0.5, max: 3.0, step: 0.05 },
    { key: 'embedding_rbf_sigma', label: '向量 RBF 核带宽', min: 0.2, max: 2.5, step: 0.05 },
    { key: 'embedding_fourier_freqs', label: '傅里叶位置编码频带', min: 0, max: 16, step: 1, int: true },
  ]);

  if (isCustom) {
    document.getElementById('clUnitX').value = layout.unit_x;
    document.getElementById('clUnitY').value = layout.unit_y;
    const tb = document.getElementById('customLayoutBody');
    tb.innerHTML = '';
    layout.keys.forEach((k, idx) => {
      const tr = document.createElement('tr');
      tr.innerHTML = `
        <td><input type="text" maxlength="1" value="${escAttr(k.key)}" style="width:48px" onchange="CFG.spatial.custom_layout.keys[${idx}].key=this.value||'a';markDirty();renderSpatial()" /></td>
        <td><input type="number" step="0.01" value="${k.x}" style="width:74px" onchange="CFG.spatial.custom_layout.keys[${idx}].x=+this.value;markDirty();renderSpatial()" /></td>
        <td><input type="number" step="0.01" value="${k.y}" style="width:74px" onchange="CFG.spatial.custom_layout.keys[${idx}].y=+this.value;markDirty();renderSpatial()" /></td>
        <td><input type="number" step="0.01" value="${k.width}" style="width:74px" onchange="CFG.spatial.custom_layout.keys[${idx}].width=+this.value;markDirty();renderSpatial()" /></td>
        <td><input type="number" step="0.01" value="${k.height}" style="width:74px" onchange="CFG.spatial.custom_layout.keys[${idx}].height=+this.value;markDirty();renderSpatial()" /></td>
        <td><button class="btn btn-xs btn-danger" onclick="CFG.spatial.custom_layout.keys.splice(${idx},1);markDirty();renderSpatial()">删</button></td>`;
      tb.appendChild(tr);
    });
  }
}

function onLayoutSelectChange() {
  const name = document.getElementById('layoutSelect').value;
  if (!name || !PRESETS || !PRESETS.layouts || !PRESETS.layouts[name]) return;
  CFG.spatial.layout_name = name;
  CFG.spatial.custom_layout = structuredClone(PRESETS.layouts[name]);
  if (name !== 't9_numpad') CFG.spatial.key_groups = {};
  markDirty();
  renderSpatial();
}
function toggleCustomLayout() {
  const checked = document.getElementById('useCustomLayout').checked;
  if (checked && !CFG.spatial.custom_layout) {
    CFG.spatial.custom_layout = structuredClone(activeLayout());
    CFG.spatial.custom_layout.name = 'custom';
  } else if (!checked) CFG.spatial.custom_layout = null;
  markDirty();
  renderSpatial();
}
function syncCustomLayoutMeta() {
  if (!CFG.spatial.custom_layout) return;
  CFG.spatial.custom_layout.unit_x = +document.getElementById('clUnitX').value || 0.1;
  CFG.spatial.custom_layout.unit_y = +document.getElementById('clUnitY').value || 0.3;
  markDirty();
  renderSpatial();
}
function addCustomKey() {
  if (!CFG.spatial.custom_layout) return;
  CFG.spatial.custom_layout.keys.push({ key: '?', x: 0.5, y: 0.5, width: 0.1, height: 0.3 });
  markDirty();
  renderSpatial();
}
function onSpatialPreviewClick(ev) {
  const rect = document.getElementById('spatialWrap').getBoundingClientRect();
  const x = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
  const y = Math.max(0, Math.min(1, (ev.clientY - rect.top) / rect.height));
  const tok = `@(${x.toFixed(3)},${y.toFixed(3)})`;
  document.getElementById('spatialCoordHint').textContent = '已注入坐标：' + tok;
  const sb = document.getElementById('sandboxInput');
  sb.value += tok;
  runSandbox();
}

// ============================================================================
// 9. SYSTEM, STORAGE & JSON
// ============================================================================
function updateStatsBadgesOnly() {
  const sr = document.getElementById('statsRow');
  if (sr && STATS) {
    sr.innerHTML = `
      <span class="stat-badge">中文词 <strong>${STATS.lexicon.zh_words.toLocaleString()}</strong></span>
      <span class="stat-badge">英文词 <strong>${STATS.lexicon.en_words.toLocaleString()}</strong></span>
      <span class="stat-badge">词级 3-gram <strong>${STATS.word_lm.trigrams.toLocaleString()}</strong></span>
      <span class="stat-badge">字级 3-gram <strong>${STATS.char_lm ? STATS.char_lm.trigrams.toLocaleString() : 0}</strong></span>`;
  }
}

function renderDicts() {
  const dr = document.getElementById('dirPathsRow');
  const dInput = document.getElementById('userDataDirInput');
  if (STATS) {
    if (dr) {
      dr.innerHTML = `
        <span class="stat-badge">程序目录 <strong>${escHtml(STATS.install_dir || '')}</strong></span>
        <span class="stat-badge">数据目录 <strong>${escHtml(STATS.user_data_dir || '')}</strong></span>
        <span class="stat-badge">配置文件 <strong>${escHtml(STATS.config_path || '')}</strong></span>`;
    }
    if (dInput && !dInput.matches(':focus')) dInput.value = STATS.user_data_dir || '';
  }
  updateStatsBadgesOnly();

  const el = document.getElementById('dictFields');
  if (!el) return;
  el.innerHTML = '';
  const cleanP = s => String(s || '').trim().replace(/^["']+|["']+$/g, '').trim();
  const addRow = (label, value, onChange, opts = {}) => {
    const type = opts.type || 'text';
    const row = document.createElement('div');
    row.className = 'field-row';
    const browseHtml = opts.filter ? `<button class="btn btn-xs" type="button">${opts.append ? '+ 浏览' : '浏览'}</button>` : '';
    row.innerHTML = `<div class="field-label">${escHtml(label)}</div>
      <div style="display:flex;gap:6px;align-items:center">
        <input type="${type}" value="${escAttr(value)}" style="width:320px" />
        ${browseHtml}
      </div>`;
    const inp = row.querySelector('input');
    inp.oninput = () => onChange(inp.value);
    inp.onchange = () => { onChange(inp.value); markDirty(0); };
    if (opts.filter) {
      row.querySelector('button').onclick = async () => {
        const picked = await pickNativePath(false, opts.title || label, opts.filter, cleanP(inp.value.split(',')[0] || ''));
        if (!picked) return;
        if (opts.append) {
          const items = inp.value.split(',').map(cleanP).filter(Boolean);
          if (!items.some(x => x.toLowerCase() === picked.toLowerCase())) items.push(picked);
          inp.value = items.join(', ');
        } else inp.value = picked;
        onChange(inp.value);
        markDirty(0);
      };
    }
    el.appendChild(row);
  };
  addRow('中文词库 (zh_dicts)', (CFG.zh_dicts || []).join(', '), v => { CFG.zh_dicts = v.split(',').map(cleanP).filter(Boolean); }, { filter: 'dict', append: true, title: '选择本地中文词库' });
  addRow('英文词库 (en_dicts)', (CFG.en_dicts || []).join(', '), v => { CFG.en_dicts = v.split(',').map(cleanP).filter(Boolean); }, { filter: 'dict', append: true, title: '选择本地英文词库' });
  addRow('词级 3-gram (lm_bin)', CFG.lm_bin || '', v => { CFG.lm_bin = cleanP(v) || null; }, { filter: 'ngram', title: '选择词级 3-gram 模型' });
  addRow('字级 3-gram (char_lm_bin)', CFG.char_lm_bin || '', v => { CFG.char_lm_bin = cleanP(v) || null; }, { filter: 'ngram', title: '选择字级 3-gram 模型' });
  addRow('回退文本语料 (corpus_path)', CFG.corpus_path || '', v => { CFG.corpus_path = cleanP(v) || null; }, { filter: 'corpus', title: '选择文本语料' });
  addRow('简拼词频门槛 (jianpin_min_freq)', CFG.jianpin_min_freq, v => { CFG.jianpin_min_freq = Math.max(0, Math.round(+v || 0)); }, { type: 'number' });

  const lmInp = document.getElementById('localLmBinInput');
  if (lmInp && !lmInp.matches(':focus')) lmInp.value = CFG.lm_bin || '';
  const clmInp = document.getElementById('localCharLmBinInput');
  if (clmInp && !clmInp.matches(':focus')) clmInp.value = CFG.char_lm_bin || '';
}

async function pickNativePath(isFolder, title, filter = 'all', initial = '') {
  try {
    const res = await fetch(isFolder ? '/api/pick_folder' : '/api/pick_file', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ title, filter, initial }),
    });
    const data = await res.json();
    if (data.ok && data.path) return data.path;
    if (data.error) toast(data.error, true);
  } catch (e) { toast('无法打开系统选择器: ' + e.message, true); }
  return null;
}
async function pickFileInto(inputId, title, filter) {
  const inp = document.getElementById(inputId);
  if (!inp) return;
  const picked = await pickNativePath(false, title, filter, inp.value || '');
  if (picked) inp.value = picked;
}
async function pickFolderInto(inputId, title) {
  const inp = document.getElementById(inputId);
  if (!inp) return;
  const picked = await pickNativePath(true, title, 'all', inp.value || '');
  if (picked) inp.value = picked;
}

async function addLocalBaseDict(kind, inputId) {
  const inp = document.getElementById(inputId);
  const p = String(inp?.value || '').trim().replace(/^["']+|["']+$/g, '').trim();
  if (!p) return toast('请先选择本地词库文件', true);
  const key = kind === 'en' ? 'en_dicts' : 'zh_dicts';
  const prev = [...(CFG[key] || [])];
  if (!CFG[key].some(x => x.toLowerCase() === p.toLowerCase())) CFG[key].push(p);
  const ok = await saveConfig(true);
  if (ok) { if (inp) inp.value = ''; } else { CFG[key] = prev; renderDicts(); }
}

async function setLocalNgram(slot, inputId) {
  const inp = document.getElementById(inputId);
  const p = String(inp?.value || '').trim().replace(/^["']+|["']+$/g, '').trim();
  if (!p) return toast('请先选择本地模型文件', true);
  const prev = CFG[slot];
  CFG[slot] = p;
  const ok = await saveConfig(true);
  if (!ok) { CFG[slot] = prev; renderDicts(); }
}

function refreshRawJson() {
  const box = document.getElementById('rawJsonBox');
  if (box && CFG) box.value = JSON.stringify(CFG, null, 2);
}

async function applyRawJson() {
  try {
    CFG = JSON.parse(document.getElementById('rawJsonBox').value);
    renderAll();
    await saveConfig(false);
  } catch (e) { toast('JSON 语法错误: ' + e.message, true); }
}

async function saveConfig(reload) {
  const res = await fetch(reload ? '/api/reload' : '/api/config', {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(CFG),
  });
  const data = await res.json();
  if (data.ok) {
    if (data.config) CFG = data.config;
    STATS = data.stats;
    SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
    recordServerInputState(CFG);
    renderAll();
    toast(reload ? '配置已保存并重载' : '配置已保存');
    runSandbox();
    return true;
  }
  toast(data.error || '保存失败', true);
  return false;
}

async function resetDefaults() {
  if (!confirm('确定清空全部配置并恢复初始空白状态？（已下载的 packs 文件会被保留）')) return;
  const res = await fetch('/api/reset', { method: 'POST' });
  const data = await res.json();
  if (data.ok) {
    CFG = data.config;
    STATS = data.stats;
    SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
    recordServerInputState(CFG);
    renderAll();
    toast('已恢复初始空白状态');
  }
}

async function openToolboxWindow(tab = 'calc') {
  try {
    const r = await fetch('/api/toolbox/open', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ tab }),
    });
    const d = await r.json();
    if (!d || !d.ok) toast('打开小工具失败', true);
  } catch (_) {}
}

async function loadToolboxOverview() {
  try {
    const r = await fetch('/api/toolbox');
    const d = await r.json();
    if (d && d.ok && d.toolbox) {
      TOOLBOX_DATA = d.toolbox;
      renderToolboxOverview();
    }
  } catch (_) {}
}

function renderToolboxOverview() {
  const tb = TOOLBOX_DATA || { calc_history: [], clipboard: [], phrases: [], symbol_categories: [] };
  const clipCnt = Array.isArray(tb.clipboard) ? tb.clipboard.length : 0;
  const phraseCnt = Array.isArray(tb.phrases) ? tb.phrases.length : 0;
  const symCatCnt = Array.isArray(tb.symbol_categories) ? tb.symbol_categories.length : 6;
  const calcCnt = Array.isArray(tb.calc_history) ? tb.calc_history.length : 0;

  const grid = document.getElementById('toolboxOverviewGrid');
  if (grid) {
    const cards = [
      {
        tab: 'calc',
        ico: '算',
        bg: 'rgba(59,102,245,0.12)',
        color: '#3b66f5',
        name: '计算器',
        pill: { cls: 'active', txt: '极简悬浮' },
        stat: calcCnt > 0 ? `随输随算 · 近期 ${calcCnt} 条记录` : '随输随算 · 回车直接上屏',
      },
      {
        tab: 'clipboard',
        ico: '剪',
        bg: 'rgba(16,185,129,0.12)',
        color: '#10b981',
        name: '剪切板',
        pill: { cls: clipCnt > 0 ? 'ok' : 'muted', txt: `${clipCnt} 条记录` },
        stat: '自动捕获文本 · 点击即上屏',
      },
      {
        tab: 'phrases',
        ico: '语',
        bg: 'rgba(124,58,237,0.12)',
        color: '#7c3aed',
        name: '常用语',
        pill: { cls: phraseCnt > 0 ? 'ok' : 'muted', txt: `${phraseCnt} 条` },
        stat: '小窗内直接增删改 · 点击直发',
      },
      {
        tab: 'symbols',
        ico: '符',
        bg: 'rgba(245,158,11,0.14)',
        color: '#d97706',
        name: '符号',
        pill: { cls: 'ok', txt: `${symCatCnt} 大分类` },
        stat: '标点 / 拼音 / 箭头 / 数学 / 颜文字',
      },
    ];
    grid.innerHTML = cards.map(c => `
      <div class="cap-card tb-launch-card" onclick="openToolboxWindow('${c.tab}')">
        <div class="cap-top">
          <div class="cap-ico" style="background:${c.bg};color:${c.color}">${c.ico}</div>
          <span class="status-pill ${c.pill.cls}">${escHtml(c.pill.txt)}</span>
        </div>
        <div>
          <div class="cap-name">${escHtml(c.name)}</div>
          <div class="cap-stat">${escHtml(c.stat)}</div>
        </div>
      </div>
    `).join('');
  }

  updateToolboxShortcutHints();
}

function updateToolboxShortcutHints() {
  const sc = String((((CFG && CFG.input && CFG.input.shortcuts) || {}).open_toolbox) || '').trim().toLowerCase();
  const spOn = !!(CFG && CFG.channels && CFG.channels.shuangpin && CFG.channels.shuangpin.enabled);
  const qpOn = !!(CFG && CFG.channels && CFG.channels.quanpin && CFG.channels.quanpin.enabled);
  const isUnmodLetter = /^[a-z]$/.test(sc);
  const inlineOn = !(CFG && CFG.input && CFG.input.inline_setting_candidates === false);

  let modeNote = '';
  let warnColor = 'var(--muted)';
  if (isUnmodLetter) {
    if (spOn) {
      modeNote = `当前双拼通道已开启，单键 ${sc.toUpperCase()} 已自动让位给双拼声母；关闭双拼切到纯全拼时生效，或改用 Alt+${sc.toUpperCase()}`;
      warnColor = '#d97706';
    } else if (qpOn) {
      modeNote = `纯全拼空闲态可用（不影响 lvse/nv 等输入）`;
      warnColor = 'var(--ok, #059669)';
    } else {
      modeNote = `请先开启全拼通道，或改用 Alt+${sc.toUpperCase()} 等组合键`;
      warnColor = '#d97706';
    }
  }

  const scHint = document.getElementById('scToolboxHint');
  if (scHint) {
    scHint.textContent = modeNote;
    scHint.style.color = warnColor;
  }

  const scText = document.getElementById('tbShortcutStatusText');
  if (scText) {
    let scPart = '快捷键：未绑定';
    if (sc) {
      scPart = isUnmodLetter && modeNote
        ? `快捷键：${sc.toUpperCase()}（${modeNote}）`
        : `快捷键：${sc.toUpperCase()}（呼出 1-4 选择栏）`;
    }
    const inPart = inlineOn ? '打字快切：已开启（打「计算器/剪切板/常用语/符号/小工具」）' : '打字快切：已关闭';
    scText.textContent = `${scPart} · ${inPart}`;
  }
}

async function openSoftKb() { await fetch('/api/open_soft_keyboard', { method: 'POST' }); }

function changeUserDataDir() {
  const dir = (document.getElementById('userDataDirInput')?.value || '').trim();
  if (!dir) return toast('请输入有效的目录路径', true);
  callResourceAction('/api/data_dir', { dir }, '已切换用户数据目录', false);
}

// ============================================================================
// Live Decode Sandbox
// ============================================================================
function setSandboxSample(val) {
  const inp = document.getElementById('sandboxInput');
  if (inp) { inp.value = val; runSandbox(); }
}

let sbTimer = null;
function runSandbox() {
  clearTimeout(sbTimer);
  sbTimer = setTimeout(async () => {
    const input = document.getElementById('sandboxInput')?.value || '';
    const out = document.getElementById('sandboxResults');
    if (!out) return;
    if (STATS && !STATS.ready) {
      out.innerHTML = '<span style="font-size:12px;color:var(--amber)">请先下载基础词库即可在此实时试打</span>';
      return;
    }
    if (!input.trim()) {
      out.innerHTML = '<span style="font-size:11.5px;color:var(--muted)">任意修改均自动实时同步，直接输入即可检验效果</span>';
      return;
    }
    const res = await fetch('/api/decode', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        input,
        top_k: 7,
        left_context: document.getElementById('ctxLeftInput')?.value || '',
        right_context: document.getElementById('ctxRightInput')?.value || '',
        hotwords: document.getElementById('ctxHotwordsInput')?.value || '',
        page_text: document.getElementById('ctxPageTextInput')?.value || '',
      }),
    });
    const data = await res.json();
    if (!data.ok) { out.innerHTML = `<span style="color:var(--danger);font-size:12px">${escHtml(data.error)}</span>`; return; }
    out.innerHTML = (data.candidates || []).map((c, i) => {
      const segs = (c.segments || []).map(s => `${s.text}[${s.channel}${s.is_typo ? ':纠错' : ''}${s.pack_score > 0 ? `+pack:${s.pack_score.toFixed(1)}` : ''}]`).join(' · ');
      return `<span class="cand-pill ${i === 0 ? 'top' : ''}" title="${escAttr(segs)}"><span>${i + 1}. ${escHtml(c.text)}</span><span class="cand-score">${c.score.toFixed(1)}</span></span>`;
    }).join('');
  }, 80);
}

init();

// ============================================================================
// Skin System & Cloud Skin Center (uses app.js escHtml / toast helpers)
// ============================================================================
function goToResourceSkins() {
  switchTab('resources');
  setResourceSubTab('skins');
}

function renderSkinsFromData(data) {
  const grid = document.getElementById('installedSkinsGrid');
  if (!data || !data.ok) {
    if (grid) grid.innerHTML = `<div class="card-sub">读取失败: ${escHtml((data && data.error) || '未知错误')}</div>`;
    return;
  }
  const st = data.settings || {};
  const modeEl = document.getElementById('skinThemeMode');
  const sbEl = document.getElementById('skinStatusBarToggle');
  const fpsEl = document.getElementById('skinMaxFps');
  if (modeEl) modeEl.value = st.theme_mode || 'system';
  if (sbEl) sbEl.checked = !!st.status_bar_enabled;
  if (fpsEl) fpsEl.value = String(st.max_animation_fps || 30);

  if (!grid) return;
  grid.innerHTML = '';
  const skins = data.skins || [];
  if (!skins.length) {
    grid.innerHTML = '<div class="card-sub">暂无本地皮肤</div>';
    return;
  }
  const activeId = st.active_skin_id || 'zime-default-glass';
  for (const s of skins) {
    const isAct = s.id === activeId;
    const card = document.createElement('div');
    card.style.cssText = `border:1.5px solid ${isAct ? 'var(--accent)' : 'var(--border)'};border-radius:14px;padding:14px;background:var(--surface-subtle);display:flex;flex-direction:column;gap:9px;transition:border-color .15s`;
    const badges = [
      s.builtin ? '内置' : '已安装',
      s.has_dark_variant ? '双色' : '',
      s.has_animation ? '动效' : '',
    ].filter(Boolean).map(b => `<span style="font-size:10px;padding:2px 7px;border-radius:999px;background:var(--accent-soft);color:var(--accent);font-weight:600">${b}</span>`).join(' ');
    card.innerHTML = `
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
          <div style="font-weight:700;font-size:13.5px">${escHtml(s.name || s.id)}</div>
          <div style="display:flex;gap:4px;flex-wrap:wrap">${badges}</div>
        </div>
        <div class="card-sub" style="font-size:11.5px;line-height:1.45;min-height:32px">${escHtml(s.description || s.id)}</div>
        <div style="display:flex;gap:6px;margin-top:auto">
          <button class="btn btn-sm ${isAct ? 'btn-primary' : ''}" onclick="activateSkin('${escAttr(s.id)}')">${isAct ? '使用中' : '启用'}</button>
          <button class="btn btn-sm" onclick="openSkinEditorWindow('${escAttr(s.id)}')">编辑</button>
          ${s.builtin ? '' : `<button class="btn btn-sm btn-danger" onclick="deleteSkin('${escAttr(s.id)}')">删除</button>`}
        </div>
      `;
    grid.appendChild(card);
  }
}

async function loadSkinsTab() {
  const grid = document.getElementById('installedSkinsGrid');
  try {
    const resp = await fetch('/api/skin/list');
    const data = await resp.json();
    renderSkinsFromData(data);
  } catch (e) {
    if (grid) grid.innerHTML = `<div class="card-sub">加载皮肤失败: ${escHtml(String(e))}</div>`;
  }
}

async function saveSkinQuickSettings() {
  const mode = document.getElementById('skinThemeMode')?.value || 'system';
  const sb = !!document.getElementById('skinStatusBarToggle')?.checked;
  const fps = Number(document.getElementById('skinMaxFps')?.value || 30);
  await fetch('/api/skin/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ theme_mode: mode, status_bar_enabled: sb, max_animation_fps: fps }),
  });
  toast('皮肤设置已更新');
}

async function activateSkin(id) {
  await fetch('/api/skin/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ active_skin_id: id }),
  });
  toast('已切换皮肤');
  loadSkinsTab();
  if (ACTIVE_TAB === 'resources' && ACTIVE_RES_SUB === 'skins') loadCloudSkins();
}

async function deleteSkin(id) {
  if (!confirm(`确定删除皮肤 ${id} 吗？`)) return;
  await fetch('/api/skin/delete', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id }),
  });
  toast('已删除皮肤');
  loadSkinsTab();
  if (ACTIVE_TAB === 'resources' && ACTIVE_RES_SUB === 'skins') loadCloudSkins();
}

async function importLocalZskin() {
  const resp = await fetch('/api/skin/import_zskin', { method: 'POST' });
  const data = await resp.json();
  if (data.ok && !data.cancelled) {
    toast(`已导入皮肤: ${data.id}`);
    loadSkinsTab();
    if (ACTIVE_TAB === 'resources' && ACTIVE_RES_SUB === 'skins') loadCloudSkins();
  } else if (!data.ok) {
    toast(data.error || '导入失败', true);
  }
}

function openSkinEditorWindow(skinId) {
  const id = typeof skinId === 'string' ? skinId.trim() : '';
  const body = id ? JSON.stringify({ id }) : '{}';
  fetch('/api/skin/open_editor', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body,
  });
}

async function loadCloudSkins() {
  const grid = document.getElementById('cloudSkinsGrid');
  if (!grid) return;
  grid.innerHTML = '<div class="card-sub">正在从 GitHub 拉取皮肤清单...</div>';
  try {
    const [localRes, cloudRes] = await Promise.all([
      fetch('/api/skin/list').then(r => r.json()).catch(() => ({ skins: [], settings: {} })),
      fetch('/api/skin/cloud_catalog').then(r => r.json()),
    ]);
    const installedIds = new Set((localRes.skins || []).map(x => x.id));
    const activeId = localRes.settings?.active_skin_id || 'zime-default-glass';
    const list = cloudRes.skins || [];
    if (!list.length) {
      grid.innerHTML = `<div class="card-sub">${cloudRes.error ? '获取失败: ' + escHtml(cloudRes.error) : '云端暂无可下载皮肤'}</div>`;
      return;
    }
    grid.innerHTML = '';
    for (const s of list) {
      const installed = installedIds.has(s.id);
      const isAct = s.id === activeId;
      const tags = (s.tags || []).slice(0, 3).map(t => `<span style="font-size:10px;padding:2px 6px;border-radius:999px;background:var(--accent-soft);color:var(--accent)">${escHtml(t)}</span>`).join(' ');
      const card = document.createElement('div');
      card.style.cssText = `border:1.5px solid ${isAct ? 'var(--accent)' : 'var(--border)'};border-radius:14px;padding:14px;background:var(--surface-subtle);display:flex;flex-direction:column;gap:9px`;
      card.innerHTML = `
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
          <div style="font-weight:700;font-size:13.5px">${escHtml(s.name || s.id)}</div>
          <span class="card-sub" style="font-size:10.5px">v${escHtml(s.version || '1.0.0')}</span>
        </div>
        <div style="display:flex;gap:4px;flex-wrap:wrap">${tags}</div>
        <div class="card-sub" style="font-size:11.5px;line-height:1.45;min-height:32px">${escHtml(s.description || '')}</div>
        <div style="display:flex;gap:6px;margin-top:auto">
          ${installed
            ? `<button class="btn btn-sm ${isAct ? 'btn-primary' : ''}" onclick="activateSkin('${escAttr(s.id)}')">${isAct ? '使用中' : '立即启用'}</button>
               <button class="btn btn-sm" onclick="downloadCloudSkin('${escAttr(s.id)}', '${escAttr(s.path || '')}')">重新下载</button>`
            : `<button class="btn btn-sm btn-primary" onclick="downloadCloudSkin('${escAttr(s.id)}', '${escAttr(s.path || '')}')">下载安装</button>`
          }
        </div>
      `;
      grid.appendChild(card);
    }
  } catch (e) {
    grid.innerHTML = `<div class="card-sub">拉取失败: ${escHtml(String(e))}</div>`;
  }
}

async function downloadCloudSkin(id, path) {
  toast(`正在下载皮肤 ${id}...`);
  const resp = await fetch('/api/skin/download_cloud', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id, path }),
  });
  const data = await resp.json();
  if (data.ok) {
    toast(`皮肤 ${data.id} 安装完成！`);
    loadCloudSkins();
    loadSkinsTab();
  } else {
    toast(data.error || '下载失败', true);
  }
}
