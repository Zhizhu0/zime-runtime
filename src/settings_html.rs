pub const SETTINGS_HTML: &str = r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>ZIME 输入法设置</title>
<link rel="icon" type="image/svg+xml" href="/favicon.svg" />
<link rel="icon" type="image/x-icon" sizes="16x16 32x32 48x48 64x64" href="/favicon.ico" />
<link rel="shortcut icon" type="image/x-icon" href="/favicon.ico" />
<style>
:root {
  --bg: #f4f6fb;
  --sidebar: #eef1f8;
  --card: #ffffff;
  --card-border: rgba(15, 23, 42, 0.08);
  --text: #0f172a;
  --muted: #64748b;
  --accent: #4f46e5;
  --accent-hover: #4338ca;
  --accent-soft: rgba(79, 70, 229, 0.10);
  --danger: #ef4444;
  --success: #10b981;
  --input-bg: #f8fafc;
  --input-border: rgba(15, 23, 42, 0.14);
  --shadow: 0 6px 24px rgba(15, 23, 42, 0.06);
  --radius: 14px;
}
@media (prefers-color-scheme: dark) {
  :root {
    --bg: #0f131f;
    --sidebar: #141927;
    --card: #1a2032;
    --card-border: rgba(255, 255, 255, 0.08);
    --text: #f1f5f9;
    --muted: #94a3b8;
    --accent: #6366f1;
    --accent-hover: #818cf8;
    --accent-soft: rgba(99, 102, 241, 0.18);
    --input-bg: #111624;
    --input-border: rgba(255, 255, 255, 0.13);
    --shadow: 0 10px 28px rgba(0, 0, 0, 0.35);
  }
}
* { box-sizing: border-box; margin: 0; padding: 0; }
body {
  font-family: "Microsoft YaHei UI", "Segoe UI", system-ui, sans-serif;
  background: var(--bg);
  color: var(--text);
  display: flex;
  height: 100vh;
  overflow: hidden;
  user-select: none;
}
/* Sidebar */
.sidebar {
  width: 228px;
  background: var(--sidebar);
  border-right: 1px solid var(--card-border);
  display: flex;
  flex-direction: column;
  padding: 20px 14px 16px;
  flex-shrink: 0;
}
.brand {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 4px 8px 18px;
}
.brand-logo {
  width: 36px; height: 36px; border-radius: 10px;
  background: linear-gradient(135deg, #3b82f6, #6366f1 55%, #8b5cf6);
  color: #fff; font-weight: 800; font-size: 20px;
  display: flex; align-items: center; justify-content: center;
  box-shadow: 0 4px 14px rgba(99,102,241,0.38);
}
.brand-title { font-size: 16px; font-weight: 700; letter-spacing: 0.2px; }
.brand-sub { font-size: 11px; color: var(--muted); }
.nav { display: flex; flex-direction: column; gap: 4px; flex: 1; overflow-y: auto; }
.nav-btn {
  display: flex; align-items: center; gap: 10px;
  padding: 10px 12px; border-radius: 10px; border: none;
  background: transparent; color: var(--text); cursor: pointer;
  font-size: 13.5px; font-weight: 500; text-align: left;
  transition: background 0.15s, color 0.15s;
}
.nav-btn:hover { background: var(--accent-soft); }
.nav-btn.active {
  background: var(--accent); color: #fff;
  box-shadow: 0 4px 12px rgba(79,70,229,0.30);
}
.nav-dot { width: 8px; height: 8px; border-radius: 50%; background: currentColor; opacity: 0.7; }
.sidebar-foot {
  border-top: 1px solid var(--card-border);
  padding-top: 12px; display: flex; flex-direction: column; gap: 8px;
}
/* Main area */
.main { flex: 1; display: flex; flex-direction: column; min-width: 0; }
.topbar {
  height: 60px; padding: 0 26px;
  border-bottom: 1px solid var(--card-border);
  display: flex; align-items: center; justify-content: space-between;
  background: var(--card);
}
.topbar h1 { font-size: 17px; font-weight: 700; }
.topbar-actions { display: flex; gap: 10px; align-items: center; }
.content { flex: 1; overflow-y: auto; padding: 22px 26px 26px; }
.section { display: none; flex-direction: column; gap: 18px; max-width: 920px; }
.section.active { display: flex; }

.card {
  background: var(--card);
  border: 1px solid var(--card-border);
  border-radius: var(--radius);
  padding: 18px 20px;
  box-shadow: var(--shadow);
}
.card-head {
  display: flex; align-items: center; justify-content: space-between;
  margin-bottom: 14px;
}
.card-title { font-size: 15px; font-weight: 700; }
.card-desc { font-size: 12.5px; color: var(--muted); margin-top: 2px; }
@keyframes updateLocateFlash {
  0%   { box-shadow: 0 0 0 0 rgba(245, 158, 11, 0.72); border-color: #f59e0b; }
  35%  { box-shadow: 0 0 0 6px rgba(245, 158, 11, 0.35); border-color: #f59e0b; }
  70%  { box-shadow: 0 0 0 3px rgba(245, 158, 11, 0.25); border-color: #f59e0b; }
  100% { box-shadow: 0 0 0 0 rgba(245, 158, 11, 0); }
}
.update-locate-flash {
  animation: updateLocateFlash 2.2s ease-out;
  border-color: #f59e0b !important;
}

/* Buttons & inputs */
.btn {
  padding: 8px 15px; border-radius: 9px; border: 1px solid var(--input-border);
  background: var(--card); color: var(--text); font-size: 13px; font-weight: 600;
  cursor: pointer; transition: all 0.15s;
}
.btn:hover { border-color: var(--accent); color: var(--accent); }
.btn-primary {
  background: var(--accent); color: #fff; border-color: transparent;
  box-shadow: 0 3px 10px rgba(79,70,229,0.28);
}
.btn-primary:hover { background: var(--accent-hover); color: #fff; }
.btn-danger { color: var(--danger); border-color: rgba(239,68,68,0.3); }
.btn-danger:hover { background: rgba(239,68,68,0.1); color: var(--danger); border-color: var(--danger); }
.btn-sm { padding: 5px 10px; font-size: 12px; border-radius: 7px; }
.btn:disabled {
  opacity: 0.56; cursor: not-allowed; pointer-events: none; box-shadow: none;
}
.btn-active, .btn-active:disabled {
  background: rgba(16,185,129,0.14);
  border-color: rgba(16,185,129,0.45);
  color: #10b981;
  opacity: 0.92;
  font-weight: 700;
}
.dl-banner {
  margin-top: 10px; padding: 10px 14px; border-radius: 10px;
  border: 1px solid rgba(79,70,229,0.32); background: rgba(79,70,229,0.08);
  font-size: 12.5px; display: flex; flex-direction: column; gap: 6px;
}
.dl-banner.done {
  border-color: rgba(16,185,129,0.45); background: rgba(16,185,129,0.10); color: #059669;
}
.dl-banner.err {
  border-color: rgba(239,68,68,0.45); background: rgba(239,68,68,0.10); color: var(--danger);
}
.dl-bar-track {
  width: 100%; height: 6px; border-radius: 999px;
  background: rgba(148,163,184,0.28); overflow: hidden;
}
.dl-bar-fill {
  height: 100%; border-radius: 999px; background: var(--accent);
  transition: width 0.2s ease;
}

input[type="text"], input[type="number"], select, textarea {
  background: var(--input-bg);
  color: var(--text);
  border: 1px solid var(--input-border);
  border-radius: 8px;
  padding: 7px 10px;
  font-size: 13px;
  font-family: inherit;
  outline: none;
  transition: border-color 0.15s;
}
input:focus, select:focus, textarea:focus { border-color: var(--accent); }
input[type="range"] { accent-color: var(--accent); cursor: pointer; }

/* Toggle Switch */
.switch { position: relative; display: inline-block; width: 42px; height: 24px; flex-shrink: 0; }
.switch input { opacity: 0; width: 0; height: 0; }
.slider {
  position: absolute; cursor: pointer; inset: 0; border-radius: 24px;
  background: rgba(148,163,184,0.35); transition: 0.2s;
}
.slider:before {
  position: absolute; content: ""; height: 18px; width: 18px;
  left: 3px; bottom: 3px; border-radius: 50%; background: #fff;
  box-shadow: 0 1px 4px rgba(0,0,0,0.25); transition: 0.2s;
}
.switch input:checked + .slider { background: var(--accent); }
.switch input:checked + .slider:before { transform: translateX(18px); }

/* Grids */
.grid-2 { display: grid; grid-template-columns: repeat(2, 1fr); gap: 14px; }
.grid-3 { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; }
.field-row {
  display: flex; align-items: center; justify-content: space-between;
  gap: 14px; padding: 9px 0; border-bottom: 1px solid var(--card-border);
}
.field-row:last-child { border-bottom: none; }
.field-label { font-size: 13.5px; font-weight: 600; }
.field-hint { font-size: 11.5px; color: var(--muted); margin-top: 2px; }
.ctrl-pair { display: flex; align-items: center; gap: 10px; }
.ctrl-pair input[type="number"] { width: 86px; text-align: right; }

/* Channel Cards */
.ch-card {
  border: 1px solid var(--card-border); border-radius: 12px;
  padding: 14px 16px; background: var(--input-bg);
  display: flex; flex-direction: column; gap: 10px;
}
.ch-head { display: flex; align-items: center; justify-content: space-between; }
.ch-tag {
  display: inline-flex; align-items: center; gap: 7px; font-weight: 700; font-size: 14px;
}
.ch-pill { width: 10px; height: 10px; border-radius: 50%; }

/* Chips & Symbol Table */
.chip-list { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
.chip {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 3px 9px; border-radius: 7px; font-size: 12.5px;
  background: var(--accent-soft); color: var(--text); font-weight: 500;
}
.chip button {
  background: none; border: none; color: var(--muted); cursor: pointer;
  font-size: 13px; line-height: 1; padding: 0 2px;
}
.chip button:hover { color: var(--danger); }

.map-table { width: 100%; border-collapse: collapse; font-size: 13px; }
.map-table th, .map-table td {
  padding: 8px 10px; border-bottom: 1px solid var(--card-border); text-align: left; vertical-align: middle;
}
.map-table th { font-size: 12px; color: var(--muted); font-weight: 600; }

/* Visual Shuangpin & Spatial Keyboard */
.kb-visual {
  display: flex; flex-direction: column; gap: 6px; padding: 12px;
  background: var(--input-bg); border-radius: 12px; border: 1px solid var(--card-border);
}
.kb-row { display: flex; gap: 6px; justify-content: center; }
.kb-key {
  flex: 1; max-width: 78px; min-height: 54px; border-radius: 9px;
  background: var(--card); border: 1px solid var(--card-border);
  padding: 5px 6px; display: flex; flex-direction: column; justify-content: space-between;
  cursor: pointer; transition: border-color 0.15s, transform 0.1s;
}
.kb-key:hover { border-color: var(--accent); transform: translateY(-1px); }
.kb-key.selected { border-color: var(--accent); background: var(--accent-soft); }
.kb-key-top { display: flex; justify-content: space-between; font-size: 13px; font-weight: 700; }
.kb-key-init { font-size: 11px; color: var(--accent); font-weight: 700; }
.kb-key-fin { font-size: 10.5px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

/* Spatial SVG canvas */
.spatial-canvas-wrap {
  position: relative; width: 100%; height: 240px;
  background: var(--input-bg); border-radius: 12px; border: 1px solid var(--card-border);
  overflow: hidden; cursor: crosshair;
}
.spatial-canvas-wrap svg { width: 100%; height: 100%; display: block; }

/* Bottom Sandbox Bar */
.sandbox {
  border-top: 1px solid var(--card-border);
  background: var(--card);
  padding: 12px 26px;
  display: flex; flex-direction: column; gap: 8px;
}
.sandbox-row { display: flex; gap: 10px; align-items: center; }
.sandbox-input { flex: 1; font-family: Consolas, "Microsoft YaHei UI", monospace; }
.sandbox-results { display: flex; flex-wrap: wrap; gap: 8px; min-height: 28px; align-items: center; }
.cand-pill {
  display: inline-flex; align-items: center; gap: 6px;
  padding: 4px 10px; border-radius: 8px; font-size: 13px;
  background: var(--input-bg); border: 1px solid var(--card-border);
}
.cand-pill.top { background: var(--accent); color: #fff; border-color: transparent; }
.cand-score { font-size: 11px; opacity: 0.72; }

.toast {
  position: fixed; top: 18px; right: 22px; z-index: 999;
  padding: 10px 16px; border-radius: 10px; font-size: 13px; font-weight: 600;
  background: #10b981; color: #fff; box-shadow: 0 8px 24px rgba(0,0,0,0.22);
  opacity: 0; transform: translateY(-10px); pointer-events: none; transition: all 0.22s;
}
.toast.show { opacity: 1; transform: translateY(0); }
.toast.err { background: #ef4444; }
.stat-badge {
  display: inline-flex; align-items: center; gap: 6px;
  padding: 6px 11px; border-radius: 9px; background: var(--input-bg);
  border: 1px solid var(--card-border); font-size: 12px; color: var(--muted);
}
.stat-badge strong { color: var(--text); }
</style>
</head>
<body>
<aside class="sidebar">
  <div class="brand">
    <div class="brand-logo">Z</div>
    <div>
      <div class="brand-title">ZIME 设置</div>
      <div class="brand-sub">无模式智能混输核心</div>
    </div>
  </div>
  <nav class="nav" id="nav">
    <button class="nav-btn active" data-tab="packs"><span class="nav-dot"></span>扩展包资源中心</button>
    <button class="nav-btn" data-tab="input"><span class="nav-dot"></span>输入习惯与快捷键</button>
    <button class="nav-btn" data-tab="channels"><span class="nav-dot"></span>混输通道与权重</button>
    <button class="nav-btn" data-tab="shuangpin"><span class="nav-dot"></span>双拼方案</button>
    <button class="nav-btn" data-tab="maps"><span class="nav-dot"></span>数字与符号映射</button>
    <button class="nav-btn" data-tab="decoder"><span class="nav-dot"></span>解码器参数</button>
    <button class="nav-btn" data-tab="typo"><span class="nav-dot"></span>纠错与模糊音</button>
    <button class="nav-btn" data-tab="context"><span class="nav-dot"></span>上下文感知</button>
    <button class="nav-btn" data-tab="spatial"><span class="nav-dot"></span>空间模型与软键盘</button>
    <button class="nav-btn" data-tab="user"><span class="nav-dot"></span>个性化与用户画像</button>
    <button class="nav-btn" data-tab="dicts"><span class="nav-dot"></span>词库、模型与 JSON</button>
  </nav>
  <div class="sidebar-foot">
    <button class="btn" onclick="openSoftKb()">打开 / 隐藏软键盘</button>
    <button class="btn btn-danger" onclick="resetDefaults()">清空配置（恢复初始状态）</button>
  </div>
</aside>

<main class="main">
  <header class="topbar">
    <h1 id="pageTitle">扩展包资源中心</h1>
    <div class="topbar-actions">
      <span id="saveState" style="font-size:12px;font-weight:600;color:#10b981">● 实时已同步</span>
    </div>
  </header>

  <div class="content">
    <div id="setupBanner" style="display:none;margin-bottom:16px;padding:14px 16px;border-radius:14px;border:1px solid rgba(245,158,11,0.45);background:rgba(245,158,11,0.10)">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
        <div>
          <div style="font-size:14.5px;font-weight:700;color:#d97706">输入法尚未完成资源配置（当前为待配置状态，按键自动透传）</div>
          <div style="font-size:12.5px;color:var(--text);opacity:0.86;margin-top:3px">本程序不内置词库、N-gram 模型、双拼方案与键位映射，且不自动下载。请先点击「拉取 GitHub 清单」，再按需下载并启用所需组件。</div>
        </div>
        <div style="display:flex;gap:8px;flex-shrink:0">
          <button class="btn btn-sm btn-primary" onclick="syncRemotePacks()">拉取 GitHub 资源清单</button>
          <button class="btn btn-sm" onclick="switchTab('packs')">前往资源中心</button>
        </div>
      </div>
      <div id="setupChecklistRow" style="display:flex;flex-wrap:wrap;gap:6px;margin-top:10px"></div>
    </div>

    <!-- 0. Input Habits, Punctuation, Script & Shortcuts -->
    <section class="section" id="tab-input">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">标点符号与繁简输出模式</div>
            <div class="card-desc">直接控制打符号键输出中文/英文标点、输出简体/繁体字，以及是否允许通过打字候选快速切换</div>
          </div>
        </div>
        <div class="grid-2" style="gap:14px">
          <div class="ch-card">
            <div class="ch-head">
              <span class="ch-tag"><span class="ch-pill" style="background:#ec4899"></span>符号键输出模式</span>
            </div>
            <div style="font-size:12px;color:var(--muted);margin-bottom:10px">
              设置直接敲击符号键（如 , . ; ' " [ ] ? ! : 等）时输出中文全角标点还是英文半角符号
            </div>
            <div style="display:flex;gap:8px">
              <button class="btn btn-sm" id="btnPunctZh" onclick="setInputMode('punctuation_mode','chinese')">中文符号（，。？！）</button>
              <button class="btn btn-sm" id="btnPunctEn" onclick="setInputMode('punctuation_mode','english')">英文符号（,.?!）</button>
            </div>
          </div>
          <div class="ch-card">
            <div class="ch-head">
              <span class="ch-tag"><span class="ch-pill" style="background:#6366f1"></span>简繁体输出模式</span>
            </div>
            <div style="font-size:12px;color:var(--muted);margin-bottom:10px">
              在核心解码之后自动转换候选与上屏字形（简体/繁体），词库与用户习惯仍保持统一不分裂
            </div>
            <div style="display:flex;gap:8px">
              <button class="btn btn-sm" id="btnScriptSimp" onclick="setInputMode('script_mode','simplified')">简体中文</button>
              <button class="btn btn-sm" id="btnScriptTrad" onclick="setInputMode('script_mode','traditional')">繁體中文</button>
            </div>
          </div>
        </div>
        <div class="ch-card" style="margin-top:14px">
          <div class="ch-head" style="margin-bottom:4px">
            <span class="ch-tag"><span class="ch-pill" style="background:#f59e0b"></span>小键盘区域句号始终使用英文符号（.）</span>
            <label class="switch">
              <input type="checkbox" id="chkNumpadDecimalEn" onchange="setInputModeInstant('numpad_decimal_always_english', this.checked)" />
              <span class="slider"></span>
            </label>
          </div>
          <div style="font-size:12px;color:var(--muted);line-height:1.6">
            默认关闭（跟随上方符号键中英文输出模式）；开启后，即使当前处于中文符号模式，按下小键盘区域句号（NumPad <code>.</code>）也始终直接输出英文半角句号 <code>.</code>，便于连续输入小数与版本号（切换后立即生效）
          </div>
        </div>
        <div class="ch-card" style="margin-top:14px">
          <div class="ch-head" style="margin-bottom:4px">
            <span class="ch-tag"><span class="ch-pill" style="background:#10b981"></span>打字快速修改设置（内联设置候选）</span>
            <label class="switch">
              <input type="checkbox" id="chkInlineSettingCands" onchange="setInputModeInstant('inline_setting_candidates', this.checked)" />
              <span class="slider"></span>
            </label>
          </div>
          <div style="font-size:12px;color:var(--muted);line-height:1.6">
            开启后，仅当与当前模式不同时自动在对应单字候选的<strong>下一位</strong>插入切换操作候选（选中后仅切换设置，不上屏文字）：<br />
            • 当前为中文符号时打「英」→ 下一位显示「⚙ 切换为英文符号」；英文符号时打「中」→ 显示「⚙ 切换为中文符号」<br />
            • 当前为简体输出时打「繁」→ 下一位显示「⚙ 切换为繁体输出」；繁体输出时打「简」→ 显示「⚙ 切换为简体输出」
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">端侧神经语言模型（Phase 3 · 13 MB 纯 Rust 零卡顿引擎）</div>
            <div class="card-desc">内置 AVX2+FMA 量化神经语言模型（<code>.znlm</code>），无需外部进程，后台异步运行晶格 Beam Search 并在拼音行右侧以独立 <strong><code>Tab ✦</code> 建议条</strong>呈现（<strong>按键 0 阻塞、永不抢占 1 号空格、按 Tab 一键上屏</strong>）</div>
          </div>
          <span id="phase3AiBadge" class="ch-tag" style="font-size:12px">未启用</span>
        </div>
        <div class="ch-card" style="margin-bottom:12px">
          <div class="ch-head" style="margin-bottom:4px">
            <span class="ch-tag"><span class="ch-pill" style="background:#6366f1"></span>启用端侧神经语言模型（Tab ✦ 建议）</span>
            <label class="switch">
              <input type="checkbox" id="chkPhase3Enabled" onchange="savePhase3Ai()" />
              <span class="slider"></span>
            </label>
          </div>
          <div id="phase3AiStatusText" style="font-size:12px;color:var(--muted);line-height:1.6">
            留空路径时将自动加载资源中心从 GitHub 下载的 <code>zime_nlm_14m_int8.znlm</code> 模型与词表
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;margin-top:8px">
            <button class="btn btn-sm btn-primary" id="btnGoPhase3Resource" onclick="switchTab('packs');setPacksSubTab('core')">前往资源中心从 GitHub 下载模型（13.3 MB）</button>
          </div>
        </div>
        <div style="margin-bottom:10px">
          <div style="font-size:12px;color:var(--muted);margin-bottom:4px">自定义 <code>.znlm</code> 模型路径（可选，留空自动使用 GitHub 下载模型）</div>
          <input type="text" id="inpPhase3Model" placeholder="留空自动探测已下载的 zime_nlm_14m_int8.znlm" style="width:100%;font-family:monospace;font-size:12px" />
        </div>
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
          <label style="font-size:12px;color:var(--muted);display:flex;align-items:center;gap:6px;cursor:pointer">
            <input type="checkbox" id="chkPhase3CollectHard" onchange="savePhase3Ai()" />
            本地脱敏难例收集（翻页选词或 Tab 采纳 AI 建议纠偏时写入 <code>data/hard_examples.jsonl</code>，默认关闭）
          </label>
          <div style="display:flex;gap:8px">
            <button class="btn btn-sm" onclick="refreshPhase3Ai()">刷新状态</button>
            <button class="btn btn-sm btn-primary" onclick="savePhase3Ai()">保存并应用 AI 设置</button>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">模式切换快捷键</div>
            <div class="card-desc">支持<strong>单按修饰键</strong>（如 <code>ctrl</code>、<code>lctrl</code>、<code>rctrl</code>、<code>shift</code>、<code>alt</code>）或<strong>组合键</strong>（如 <code>ctrl+.</code>、<code>ctrl+shift+f</code>）；留空表示不启用快捷键</div>
          </div>
        </div>
        <div style="display:flex;flex-direction:column;gap:12px" id="shortcutListBox">
          <div class="ch-card" style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
            <div>
              <div style="font-weight:600;font-size:13.5px">切换中英文输入（透传模式）</div>
              <div style="font-size:12px;color:var(--muted)">默认 <code>shift</code>（单按 Shift 键切换）</div>
            </div>
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
              <input type="text" id="scToggleInput" placeholder="未设置（留空禁用）" style="width:160px;font-family:monospace"
                oninput="setShortcutValue('toggle_input_mode', this.value)" />
              <button class="btn btn-sm" id="recToggleInput" onclick="startShortcutRecord('toggle_input_mode','scToggleInput','recToggleInput')">点击录制</button>
              <button class="btn btn-sm" onclick="setShortcutValue('toggle_input_mode','',true);renderInputHabits()">清空</button>
            </div>
          </div>
          <div class="ch-card" style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
            <div>
              <div style="font-weight:600;font-size:13.5px">切换中英文符号输入模式</div>
              <div style="font-size:12px;color:var(--muted)">默认为空；例如设为 <code>ctrl</code> 后，单按 Ctrl 即可切换中英文符号</div>
            </div>
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
              <input type="text" id="scTogglePunct" placeholder="未设置（留空禁用）" style="width:160px;font-family:monospace"
                oninput="setShortcutValue('toggle_punctuation_mode', this.value)" />
              <button class="btn btn-sm" id="recTogglePunct" onclick="startShortcutRecord('toggle_punctuation_mode','scTogglePunct','recTogglePunct')">点击录制</button>
              <button class="btn btn-sm" onclick="setShortcutValue('toggle_punctuation_mode','',true);renderInputHabits()">清空</button>
            </div>
          </div>
          <div class="ch-card" style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">
            <div>
              <div style="font-weight:600;font-size:13.5px">切换简体 / 繁体输出模式</div>
              <div style="font-size:12px;color:var(--muted)">默认为空；支持单按修饰键或组合键（如 <code>ctrl+shift+f</code>）</div>
            </div>
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
              <input type="text" id="scToggleScript" placeholder="未设置（留空禁用）" style="width:160px;font-family:monospace"
                oninput="setShortcutValue('toggle_script_mode', this.value)" />
              <button class="btn btn-sm" id="recToggleScript" onclick="startShortcutRecord('toggle_script_mode','scToggleScript','recToggleScript')">点击录制</button>
              <button class="btn btn-sm" onclick="setShortcutValue('toggle_script_mode','',true);renderInputHabits()">清空</button>
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- 1. Channels -->
    <section class="section" id="tab-channels">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">六大无模式混输通道</div>
            <div class="card-desc">自由开关任意通道，调节每字符优先级权重（weight）与每词边偏置（edge_bias）</div>
          </div>
          <div style="display:flex;gap:6px">
            <button class="btn btn-sm" id="chPreset-all" onclick="channelPreset('all')">全部开启</button>
            <button class="btn btn-sm" id="chPreset-sp" onclick="channelPreset('sp')">仅双拼+符号</button>
            <button class="btn btn-sm" id="chPreset-qp" onclick="channelPreset('qp')">仅全拼+英文</button>
          </div>
        </div>
        <div class="grid-2" id="channelsGrid"></div>
      </div>
    </section>

    <!-- 2. Shuangpin -->
    <section class="section" id="tab-shuangpin">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">双拼键位方案</div>
            <div class="card-desc">选择已下载的双拼方案，或启用自定义方案可视化修改声母、韵母与零声母键位</div>
          </div>
          <div style="display:flex;gap:8px;align-items:center">
            <select id="spSchemeSelect" onchange="onSchemeSelectChange()">
              <option value="xiaohe">小鹤双拼 (xiaohe)</option>
              <option value="ziranma">自然码 (ziranma)</option>
              <option value="microsoft">微软双拼 (microsoft)</option>
            </select>
            <label style="display:flex;align-items:center;gap:6px;font-size:13px;cursor:pointer">
              <input type="checkbox" id="useCustomSp" onchange="toggleCustomSp()" /> 自定义方案
            </label>
          </div>
        </div>
        <div class="kb-visual" id="spKeyboard"></div>
        <div id="spKeyEditor" style="margin-top:14px;display:none;padding:12px;background:var(--input-bg);border-radius:10px;border:1px solid var(--card-border)">
          <div style="display:flex;gap:12px;align-items:center;flex-wrap:wrap">
            <strong id="spEditKeyLabel">按键 Q</strong>
            <label style="font-size:12.5px">声母: <input type="text" id="spEditInit" style="width:76px" placeholder="空" /></label>
            <label style="font-size:12.5px">韵母 (逗号分隔): <input type="text" id="spEditFinals" style="width:200px" placeholder="如 uai,ing" /></label>
            <button class="btn btn-sm btn-primary" onclick="applySpKeyEdit()">更新此键</button>
          </div>
        </div>
      </div>
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">零声母双键映射（zero_initial）</div>
            <div class="card-desc">例如 aa→a, ah→ang, eg→eng（勾选“自定义方案”后可自由增删改）</div>
          </div>
          <div style="display:flex;gap:6px">
            <input type="text" id="newZeroKey" placeholder="双键 如 ah" style="width:96px" />
            <input type="text" id="newZeroVal" placeholder="音节 如 ang" style="width:100px" />
            <button class="btn btn-sm" onclick="addZeroInitial()">添加</button>
          </div>
        </div>
        <div class="chip-list" id="zeroInitialList"></div>
      </div>
    </section>

    <!-- 3. Number & Symbol Maps -->
    <section class="section" id="tab-maps">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">数字键位映射（number_map）</div>
            <div class="card-desc">允许字母键无模式输入连续数字，可一键套用 zime-packs 预设</div>
          </div>
          <div style="display:flex;gap:10px;align-items:center;flex-wrap:wrap">
            <div id="numberPresetBtns" style="display:flex;gap:6px;flex-wrap:wrap"></div>
            <label style="display:flex;align-items:center;gap:8px;font-size:13px">
              <span>允许实体数字键直出 (allow_literal_digits)</span>
              <label class="switch"><input type="checkbox" id="allowLiteralDigits" onchange="CFG.allow_literal_digits=this.checked;markDirty();renderMaps()" /><span class="slider"></span></label>
            </label>
          </div>
        </div>
        <div style="display:flex;gap:8px;margin-bottom:12px">
          <input type="text" id="newNumKey" maxlength="1" placeholder="按键 (如 q)" style="width:100px" />
          <input type="text" id="newNumVal" maxlength="1" placeholder="数字 (如 1)" style="width:100px" />
          <button class="btn btn-sm" onclick="addNumberMap()">添加 / 更新</button>
        </div>
        <div class="chip-list" id="numberMapList"></div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">符号映射表（symbol_map）</div>
            <div class="card-desc">支持字母键或标点键映射单个或多个重码符号（由 3-gram 消歧），可一键套用 zime-packs 预设</div>
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
            <div id="symbolPresetBtns" style="display:flex;gap:6px;flex-wrap:wrap"></div>
            <input type="text" id="newSymKey" placeholder="按键 如 ;" style="width:88px" />
            <input type="text" id="newSymVals" placeholder="符号，空格分隔 如 ， 。 ？" style="width:200px" />
            <button class="btn btn-sm" onclick="addSymbolKey()">添加键位</button>
          </div>
        </div>
        <table class="map-table">
          <thead><tr><th style="width:80px">按键</th><th>候选符号列表</th><th style="width:170px">追加符号 / 删除</th></tr></thead>
          <tbody id="symbolTableBody"></tbody>
        </table>
      </div>
    </section>

    <!-- 4. Decoder -->
    <section class="section" id="tab-decoder">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">词/字双轨 3-gram 解码器权重与搜索参数（decoder）</div>
            <div class="card-desc">实时调节 Beam Search 宽度、词级/字级语言模型权重与兜底策略</div>
          </div>
        </div>
        <div id="decoderFields"></div>
      </div>
    </section>

    <!-- 5. Typo & Fuzzy -->
    <section class="section" id="tab-typo">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">键盘物理纠错与模糊音（typo）</div>
            <div class="card-desc">基于 QWERTY 2D 键距的邻键误触、颠倒纠错，以及 zh/z, ch/c, sh/s, n/l, f/h, 前后鼻音模糊音</div>
          </div>
        </div>
        <div id="typoFields"></div>
      </div>
    </section>

    <!-- 5.5 Context Awareness -->
    <section class="section" id="tab-context">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">上下文感知与“所见即所打”</div>
            <div class="card-desc">实时融合输入框光标前后文与当前窗口可见文本，提升热词、专名与多音词命中率</div>
          </div>
          <button class="btn btn-sm btn-danger" onclick="clearLiveContext()">清空当前上下文缓存</button>
        </div>
        <div id="contextStatsRow" style="display:flex;flex-wrap:wrap;gap:8px;margin-bottom:10px"></div>
        <div id="contextHotwordsRow" class="chip-list" style="margin-bottom:14px"></div>
        <div id="contextFields"></div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">上下文感知快速验证（可选注入到当前会话 / 沙盒）</div>
            <div class="card-desc">填写模拟上文、下文、页面文本或热词，点击“测试”即可在底部沙盒实时观察消歧效果</div>
          </div>
          <div style="display:flex;gap:6px">
            <button class="btn btn-sm" onclick="applyManualContext()">注入到引擎</button>
            <button class="btn btn-sm btn-primary" onclick="runSandbox()">在沙盒测试</button>
          </div>
        </div>
        <div class="grid-2" style="margin-bottom:10px">
          <input type="text" id="ctxLeftInput" placeholder="光标上文 left_context（如：我今天去）" />
          <input type="text" id="ctxRightInput" placeholder="光标下文 right_context（如：吃饭）" />
        </div>
        <div style="display:flex;flex-direction:column;gap:8px">
          <input type="text" id="ctxHotwordsInput" placeholder="页面热词 hotwords（空格分隔，如：neon Conformer 叶文洁）" />
          <textarea id="ctxPageTextInput" rows="3" placeholder="长文章 / 页面文本（自动索引中英文词、代码标识符与专名）"></textarea>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">实时上下文与解码日志</div>
            <div class="card-desc" id="logPathLabel">日志文件：logs/zime.log（实时追踪 [FOCUS] / [CTX-TSF] / [CTX-UIA] / [DECODE] / [COMMIT]）</div>
          </div>
          <div style="display:flex;gap:8px;align-items:center">
            <label style="font-size:12px;display:flex;align-items:center;gap:4px;cursor:pointer">
              <input type="checkbox" id="autoRefreshLog" checked /> 自动刷新
            </label>
            <button class="btn btn-sm" onclick="refreshLogs()">刷新</button>
            <button class="btn btn-sm btn-danger" onclick="clearLogs()">清空日志</button>
          </div>
        </div>
        <pre id="liveLogBox" style="background:#0b1020;color:#cbd5e1;padding:12px;border-radius:10px;font-family:Consolas,monospace;font-size:11.5px;line-height:1.55;max-height:260px;overflow:auto;white-space:pre-wrap;word-break:break-all;user-select:text">加载中...</pre>
      </div>
    </section>

    <!-- 6. Spatial & Soft Keyboard -->
    <section class="section" id="tab-spatial">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">空间键盘布局与归一化坐标预览（spatial）</div>
            <div class="card-desc">点击下方键盘任意位置测试归一化坐标 @(x, y) 注入；支持手机 26 键、PC 错排或自定义布局</div>
          </div>
          <div style="display:flex;gap:8px;align-items:center">
            <select id="layoutSelect" onchange="onLayoutSelectChange()">
              <option value="mobile">手机 26 键布局 (mobile)</option>
              <option value="qwerty">PC 错排布局 (qwerty)</option>
            </select>
            <label style="display:flex;align-items:center;gap:6px;font-size:13px;cursor:pointer">
              <input type="checkbox" id="useCustomLayout" onchange="toggleCustomLayout()" /> 自定义布局
            </label>
          </div>
        </div>
        <div class="spatial-canvas-wrap" id="spatialWrap" onclick="onSpatialPreviewClick(event)">
          <svg id="spatialSvg" viewBox="0 0 1000 320" preserveAspectRatio="none"></svg>
        </div>
        <div style="margin-top:8px;display:flex;justify-content:space-between;font-size:12px;color:var(--muted)">
          <span id="spatialCoordHint">点击键盘区域可生成归一化坐标 @(x, y) 并自动填入底部测试沙盒</span>
          <span id="spatialUnitInfo">unit_x = 0.10, unit_y = 0.30</span>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">高斯空间概率与高维向量编码参数</div>
            <div class="card-desc">控制触控坐标的键距容错宽度 σ、对数似然权重、候选键上限与傅里叶位置编码维度</div>
          </div>
        </div>
        <div id="spatialFields"></div>
      </div>

      <div class="card" id="customLayoutCard" style="display:none">
        <div class="card-head">
          <div>
            <div class="card-title">自定义键盘几何坐标编辑器（custom_layout）</div>
            <div class="card-desc">直接编辑 unit_x / unit_y 与每个按键的归一化 [0,1] 中心坐标 (x, y) 及宽高</div>
          </div>
          <div style="display:flex;gap:8px;align-items:center">
            <label style="font-size:12px">unit_x <input type="number" step="0.01" id="clUnitX" style="width:76px" onchange="syncCustomLayoutMeta()" /></label>
            <label style="font-size:12px">unit_y <input type="number" step="0.01" id="clUnitY" style="width:76px" onchange="syncCustomLayoutMeta()" /></label>
            <button class="btn btn-sm" onclick="addCustomKey()">+ 添加按键</button>
          </div>
        </div>
        <div style="max-height:260px;overflow-y:auto">
          <table class="map-table">
            <thead><tr><th>键</th><th>x</th><th>y</th><th>width</th><th>height</th><th>操作</th></tr></thead>
            <tbody id="customLayoutBody"></tbody>
          </table>
        </div>
      </div>
    </section>

    <!-- 7. User Model -->
    <section class="section" id="tab-user">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">多用户画像隔离与纯内存临时模式</div>
            <div class="card-desc">可为工作/游戏/生活切换独立 JSON 画像文件（词库与记忆完全隔离），或切换至纯内存临时模式（绝不落盘，同时保留上下文感知与词典包）</div>
          </div>
          <button class="btn btn-sm" id="inMemoryProfileBtn" onclick="switchToInMemoryProfile()">切换至纯内存临时模式（不落盘）</button>
        </div>
        <div id="userProfileModeRow" style="display:flex;flex-wrap:wrap;gap:8px;margin-bottom:10px"></div>
        <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;margin-bottom:10px">
          <input type="text" id="switchProfilePathInput" placeholder="输入画像名或 JSON 路径（如 user_profile.json、work.json、game.json）" style="flex:1;min-width:260px" />
          <label style="font-size:12px;display:flex;align-items:center;gap:4px;cursor:pointer">
            <input type="checkbox" id="savePrevProfileChk" checked /> 切换前保存当前画像
          </label>
          <button class="btn btn-sm btn-primary" onclick="switchUserProfileFromInput()">切换 / 新建画像</button>
        </div>
        <div id="availableProfilesRow" class="chip-list"></div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">个性化指数衰减模型（user_model）</div>
            <div class="card-desc">上屏词组自动强化并随时间指数衰减 w(t) = w0 · 2^(-(t-t0)/H)</div>
          </div>
          <button class="btn btn-sm btn-danger" onclick="resetUserProfile()">清空当前画像记录</button>
        </div>
        <div id="userStatsRow" style="display:flex;flex-wrap:wrap;gap:8px;margin-bottom:12px"></div>
        <div id="userModelFields"></div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">用户自定义词典管理</div>
            <div class="card-desc">热添加中/英文新词，立即生效（持久化模式下写入当前画像 JSON，纯内存模式下仅在内存中生效）</div>
          </div>
        </div>
        <div class="grid-2" style="margin-bottom:14px">
          <div style="display:flex;gap:6px">
            <input type="text" id="addZhWord" placeholder="中文词 如 智媒引擎" style="flex:1" />
            <input type="text" id="addZhPy" placeholder="全拼空格分隔 如 zhi mei yin qing" style="flex:1.2" />
            <button class="btn btn-sm btn-primary" onclick="addUserZh()">添加中文词</button>
          </div>
          <div style="display:flex;gap:6px">
            <input type="text" id="addEnWord" placeholder="英文词 如 Antigravity" style="flex:1" />
            <button class="btn btn-sm btn-primary" onclick="addUserEn()">添加英文词</button>
          </div>
        </div>
        <div id="userWordsView" class="chip-list"></div>
      </div>
    </section>

    <!-- 7.5 Resource Center (GitHub zime-packs) -->
    <section class="section active" id="tab-packs">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">扩展包与核心资源中心</div>
            <div class="card-desc">基础词库、语言模型、双拼方案、数字/符号映射、键盘布局与领域/游戏词典包均支持按需下载（不自动下载）</div>
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap">
            <button class="btn btn-sm btn-primary" id="syncRemoteBtn" onclick="syncRemotePacks()">检查云端更新 / 刷新清单</button>
            <button class="btn btn-sm" id="reloadPacksBtn" onclick="reloadAllPacks(false)">热重载已挂载词典包</button>
          </div>
        </div>
        <div id="packIndexStatsRow" style="display:flex;flex-wrap:wrap;gap:8px;margin-bottom:12px"></div>
        <div id="mirrorCardBox" style="padding:10px 12px;border:1px solid var(--card-border);border-radius:10px;background:var(--input-bg);margin-bottom:10px">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap">
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
              <strong style="font-size:13px">下载镜像源</strong>
              <select id="mirrorPresetSelect" onchange="onMirrorPresetChange()" style="min-width:210px">
                <option value="github">GitHub 官方源（默认）</option>
                <option value="jsdelivr">jsDelivr CDN（文本词库加速）</option>
                <option value="proxy">GitHub 镜像代理前缀（自定义）</option>
                <option value="custom">完全自定义镜像源（Raw + Release）</option>
              </select>
              <label style="font-size:12px;color:var(--muted);display:flex;align-items:center;gap:4px">
                <input type="checkbox" id="mirrorFallbackChk" checked onchange="saveMirrorConfig(true)" /> 失败自动回退 GitHub
              </label>
            </div>
          </div>
          <div id="mirrorProxyRow" style="display:none;margin-top:8px;gap:6px;align-items:center">
            <span style="font-size:12px;color:var(--muted);width:92px">代理前缀 URL</span>
            <input type="text" id="mirrorProxyInput" placeholder="例如 https://gh-proxy.com/ 或自建加速前缀" style="flex:1" onchange="saveMirrorConfig(true)" />
          </div>
          <div id="mirrorCustomRows" style="display:none;margin-top:8px;flex-direction:column;gap:6px">
            <div style="display:flex;gap:6px;align-items:center">
              <span style="font-size:12px;color:var(--muted);width:92px">Raw 仓库根地址</span>
              <input type="text" id="mirrorRawInput" placeholder="例如 https://mirror.example.com/zime-packs/main" style="flex:1" onchange="saveMirrorConfig(true)" />
            </div>
            <div style="display:flex;gap:6px;align-items:center">
              <span style="font-size:12px;color:var(--muted);width:92px">Release 根地址</span>
              <input type="text" id="mirrorReleaseInput" placeholder="例如 https://mirror.example.com/zime-packs/releases" style="flex:1" onchange="saveMirrorConfig(true)" />
            </div>
          </div>
          <div id="mirrorEffectiveHint" style="font-size:11.5px;color:var(--muted);margin-top:6px;word-break:break-all"></div>
        </div>
        <div id="downloadProgressBanner" class="dl-banner" style="display:none"></div>
        <div id="packsSubTabs" style="display:flex;gap:6px;flex-wrap:wrap;margin-top:8px">
          <button class="btn btn-sm btn-primary" data-sub="core" onclick="setPacksSubTab('core')">核心词库与语言模型</button>
          <button class="btn btn-sm" data-sub="schemes" onclick="setPacksSubTab('schemes')">双拼 / 映射 / 布局</button>
          <button class="btn btn-sm" data-sub="domains" onclick="setPacksSubTab('domains')">领域词典包</button>
          <button class="btn btn-sm" data-sub="games" onclick="setPacksSubTab('games')">游戏黑话词典</button>
          <button class="btn btn-sm" data-sub="mounted" onclick="setPacksSubTab('mounted')">已挂载与自定义</button>
        </div>
      </div>

      <!-- Sub-panel: Core Base Dicts & N-gram -->
      <div id="packsPanel-core">
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">直接指定本地基础词库与 N-gram 模型（免下载）</div>
              <div class="card-desc">如果你本机已有 .tsv / .dict.yaml 基础词库或 .bin 3-gram 语言模型，可直接浏览选择或粘贴本地绝对路径，立即生效</div>
            </div>
            <button class="btn btn-sm" onclick="switchTab('dicts')">查看全部已配置路径</button>
          </div>
          <div style="display:flex;flex-direction:column;gap:8px">
            <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
              <span style="width:110px;font-size:12.5px;font-weight:600">本地中文词库</span>
              <input type="text" id="localZhDictInput" placeholder="选择或输入本地中文词库路径 (.tsv / .dict.yaml)" style="flex:1;min-width:220px" />
              <button class="btn btn-sm" onclick="pickFileInto('localZhDictInput','选择本地中文基础词库','dict')">浏览...</button>
              <button class="btn btn-sm btn-primary" onclick="addLocalBaseDict('zh','localZhDictInput')">添加并重载</button>
            </div>
            <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
              <span style="width:110px;font-size:12.5px;font-weight:600">本地英文词库</span>
              <input type="text" id="localEnDictInput" placeholder="选择或输入本地英文词库路径 (.tsv / .txt)" style="flex:1;min-width:220px" />
              <button class="btn btn-sm" onclick="pickFileInto('localEnDictInput','选择本地英文基础词库','dict')">浏览...</button>
              <button class="btn btn-sm btn-primary" onclick="addLocalBaseDict('en','localEnDictInput')">添加并重载</button>
            </div>
            <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
              <span style="width:110px;font-size:12.5px;font-weight:600">本地词级 3-gram</span>
              <input type="text" id="localLmBinInput" placeholder="选择或输入本地 zh_trigram.bin 路径" style="flex:1;min-width:220px" />
              <button class="btn btn-sm" onclick="pickFileInto('localLmBinInput','选择本地词级 3-gram 模型','ngram')">浏览...</button>
              <button class="btn btn-sm btn-primary" onclick="setLocalNgram('lm_bin','localLmBinInput')">设为词级模型</button>
            </div>
            <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
              <span style="width:110px;font-size:12.5px;font-weight:600">本地字级 3-gram</span>
              <input type="text" id="localCharLmBinInput" placeholder="选择或输入本地 zh_char_trigram.bin 路径" style="flex:1;min-width:220px" />
              <button class="btn btn-sm" onclick="pickFileInto('localCharLmBinInput','选择本地字级 3-gram 模型','ngram')">浏览...</button>
              <button class="btn btn-sm btn-primary" onclick="setLocalNgram('char_lm_bin','localCharLmBinInput')">设为字级模型</button>
            </div>
          </div>
        </div>

        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">基础中文 / 英文词库（dicts/base/）</div>
              <div class="card-desc">输入法解码的基础词库；点击「下载并启用」将文件拉取至本地 packs 目录并自动重载引擎</div>
            </div>
          </div>
          <div id="catalogBaseDictsList" style="display:flex;flex-direction:column;gap:10px"></div>
        </div>
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">语言模型（N-gram）</div>
              <div class="card-desc">词级与字级三元语言模型用于提升整句和上下文准确率（基础词库二进制缓存 .zlex 由本地自动编译，无需云端下载）</div>
            </div>
          </div>
          <div id="catalogNgramList" style="display:flex;flex-direction:column;gap:10px"></div>
        </div>
      </div>

      <!-- Sub-panel: Shuangpin, Number/Symbol Maps, Layouts -->
      <div id="packsPanel-schemes" style="display:none">
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">双拼键位方案（shuangpin/）</div>
              <div class="card-desc">从 GitHub 按需下载并应用（小鹤、自然码、微软、搜狗、智能ABC 等）</div>
            </div>
          </div>
          <div id="catalogShuangpinList" style="display:flex;flex-direction:column;gap:8px"></div>
        </div>
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">数字键位映射（mappings/numbers/）与符号映射（mappings/symbols/）</div>
              <div class="card-desc">下载并一键套用至当前配置，随后可在「数字与符号映射」页继续微调</div>
            </div>
          </div>
          <div id="catalogMappingsList" style="display:flex;flex-direction:column;gap:8px"></div>
        </div>
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">空间键盘布局（layouts/）</div>
              <div class="card-desc">用于软键盘与触控归一化坐标解码的键盘几何定义</div>
            </div>
          </div>
          <div id="catalogLayoutsList" style="display:flex;flex-direction:column;gap:8px"></div>
        </div>
      </div>

      <!-- Sub-panel: Domain Dict Packs -->
      <div id="packsPanel-domains" style="display:none">
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">专业与生活领域词典包</div>
              <div class="card-desc">支持按需热挂载的分类领域词典包，启用后立即生效</div>
            </div>
            <input type="text" id="domainSearchInput" placeholder="搜索领域词包名称/关键词..." style="width:220px" oninput="renderDictPacks()" />
          </div>
          <div id="catalogDomainsList" style="display:flex;flex-direction:column;gap:10px"></div>
        </div>
      </div>

      <!-- Sub-panel: Game Dict Packs (genres + titles) -->
      <div id="packsPanel-games" style="display:none">
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">热门游戏词典包</div>
              <div class="card-desc">按「游戏品类通用词」与「单款游戏专属词」分类管理，支持一键挂载单款游戏及推荐品类</div>
            </div>
            <input type="text" id="gameSearchInput" placeholder="搜索游戏名/品类..." style="width:220px" oninput="renderDictPacks()" />
          </div>
          <div id="catalogGamesList" style="display:flex;flex-direction:column;gap:10px"></div>
        </div>
      </div>

      <!-- Sub-panel: Mounted Packs & Custom -->
      <div id="packsPanel-mounted" style="display:none">
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">外部词典包全局参数</div>
              <div class="card-desc">控制所有外部词典包的开关、全局加分上限与默认权重</div>
            </div>
          </div>
          <div id="dictPacksGlobalFields"></div>
        </div>
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">已挂载词典包</div>
              <div class="card-desc">挂载路径为下载后的本地绝对路径；开关、调权、拉取更新或卸载均实时热生效并写入 zime_config.json</div>
            </div>
          </div>
          <table class="map-table">
            <thead>
              <tr>
                <th>包 ID / 下载后的本地路径</th>
                <th style="width:170px">词条统计</th>
                <th style="width:105px">包级 Boost</th>
                <th style="width:60px">启用</th>
                <th style="width:175px">操作</th>
              </tr>
            </thead>
            <tbody id="loadedPacksBody"></tbody>
          </table>
        </div>
        <div class="card">
          <div class="card-head">
            <div>
              <div class="card-title">示例词典包与自定义本地词典包</div>
              <div class="card-desc">支持纯词、词+拼音、词+权重、词+拼音+权重与 Rime .dict.yaml</div>
            </div>
          </div>
          <div id="catalogDemosList" style="display:flex;flex-direction:column;gap:10px;margin-bottom:14px"></div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">
            <input type="text" id="customPackId" placeholder="包 ID (如 my_dict)" style="width:150px" />
            <input type="text" id="customPackPath" placeholder="本地绝对路径 或 仓库路径 (如 dicts/domains/cs_ai_dev.dict.yaml)" style="flex:1;min-width:240px" />
            <button class="btn btn-sm" onclick="pickFileInto('customPackPath','选择本地词典包文件','dict')">浏览...</button>
            <input type="number" id="customPackBoost" step="0.1" value="3.6" style="width:84px" title="包级 boost" />
            <button class="btn btn-sm btn-primary" onclick="mountCustomPack()">热挂载</button>
          </div>
        </div>
      </div>
    </section>

    <!-- 8. Dicts & Raw JSON -->
    <section class="section" id="tab-dicts">
      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">安装目录与用户数据目录（数据与程序分离）</div>
            <div class="card-desc">程序二进制目录与用户数据目录（config / data / packs / logs）完全分离；修改用户数据目录后立即生效并写入当前用户注册表，旧目录文件绝不会被删除</div>
          </div>
        </div>
        <div id="dirPathsRow" style="display:flex;flex-wrap:wrap;gap:8px;margin-bottom:10px"></div>
        <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">
          <input type="text" id="userDataDirInput" placeholder="用户数据目录，如 C:\Users\...\AppData\Local\ZIME" style="flex:1;min-width:280px" />
          <button class="btn btn-sm" onclick="pickFolderInto('userDataDirInput','选择 ZIME 用户数据目录')">浏览...</button>
          <button class="btn btn-sm btn-primary" onclick="changeUserDataDir()">切换用户数据目录</button>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">词库与 3-gram 语言模型文件</div>
            <div class="card-desc">修改文件路径或简拼词频门槛后失焦自动生效并重载；若手动改过磁盘词库可点击右侧立即重载</div>
          </div>
          <button class="btn btn-sm" onclick="saveConfig(true)">重新加载词库与模型</button>
        </div>
        <div id="statsRow" style="display:flex;flex-wrap:wrap;gap:8px;margin-bottom:14px"></div>
        <div id="dictFields"></div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <div class="card-title">完整配置 JSON（直接导入 / 导出）</div>
            <div class="card-desc">高级用户可直接查看、导入或导出完整 JSON 配置</div>
          </div>
          <div style="display:flex;gap:8px">
            <button class="btn btn-sm" onclick="refreshRawJson()">同步表单到 JSON</button>
            <button class="btn btn-sm btn-primary" onclick="applyRawJson()">从 JSON 应用</button>
          </div>
        </div>
        <textarea id="rawJsonBox" rows="14" style="width:100%;font-family:Consolas,monospace;font-size:12px"></textarea>
      </div>
    </section>
  </div>

  <!-- Live Decode Sandbox -->
  <div class="sandbox">
    <div class="sandbox-row">
      <span style="font-size:12.5px;font-weight:700;color:var(--accent)">实时解码测试</span>
      <input type="text" id="sandboxInput" class="sandbox-input" placeholder="输入双拼/全拼/混输或归一化坐标，如 nihcnnizdzoufmem 或 ni@(0.515,0.50)c" oninput="runSandbox()" />
      <button class="btn btn-sm" onclick="document.getElementById('sandboxInput').value='nihcnnizdzoufmem';runSandbox()">示例：混输整句</button>
      <button class="btn btn-sm" onclick="document.getElementById('sandboxInput').value='ni@(0.515,0.50)c';runSandbox()">示例：坐标纠错</button>
    </div>
    <div class="sandbox-results" id="sandboxResults">
      <span style="font-size:12px;color:var(--muted)">修改上方任意参数均自动实时生效，此处可即时验证解码效果</span>
    </div>
  </div>
</main>

<div class="toast" id="toast"></div>

<script>
let CFG = null;
let PRESETS = null;
let CATALOG = null;
let STATS = null;
let selectedSpKey = null;
let activePacksSubTab = 'core';

const TAB_TITLES = {
  packs: '扩展包资源中心',
  input: '输入习惯与快捷键',
  channels: '混输通道与权重',
  shuangpin: '双拼方案',
  maps: '数字与符号映射',
  decoder: '解码器参数',
  typo: '纠错与模糊音',
  context: '上下文感知',
  spatial: '空间模型与软键盘',
  user: '个性化与用户画像',
  dicts: '词库、模型与 JSON',
};

const SCHEME_LABELS = {
  xiaohe: '小鹤双拼 (xiaohe)',
  ziranma: '自然码 (ziranma)',
  microsoft: '微软双拼 (microsoft)',
  sougou: '搜狗双拼 (sougou)',
  abc: '智能ABC (abc)',
};
const NUM_PRESET_LABELS = {
  default_qwerty_top: '顶行数字 qwertyuiop',
  home_row: '主行数字 asdfghjkl;',
};
const SYM_PRESET_LABELS = {
  default_symbols: '默认 55 符号全集',
  minimal_zh: '精简中文标点',
  programming: '编程开发高频符号',
};
const LAYOUT_LABELS = {
  mobile: '手机 26 键布局 (mobile)',
  qwerty: 'PC 错排布局 (qwerty)',
};

const CHANNEL_META = [
  { key: 'shuangpin', name: '双拼 (Shuangpin)', color: '#6366f1' },
  { key: 'quanpin', name: '全拼 (Quanpin)', color: '#0ea5e9' },
  { key: 'jianpin', name: '简拼 (Jianpin)', color: '#14b8a6' },
  { key: 'number', name: '数字 (Number)', color: '#f59e0b' },
  { key: 'english', name: '英文 (English)', color: '#10b981' },
  { key: 'symbol', name: '符号 (Symbol)', color: '#ec4899' },
];

function switchTab(tab) {
  document.querySelectorAll('.nav-btn').forEach(b => b.classList.toggle('active', b.dataset.tab === tab));
  document.querySelectorAll('.section').forEach(s => s.classList.remove('active'));
  const sec = document.getElementById('tab-' + tab);
  if (sec) sec.classList.add('active');
  document.getElementById('pageTitle').textContent = TAB_TITLES[tab] || tab;
  if (tab === 'dicts') refreshRawJson();
  if (tab === 'user') loadUserWords();
  if (tab === 'context') refreshLogs();
}

function setPacksSubTab(sub) {
  activePacksSubTab = sub;
  document.querySelectorAll('#packsSubTabs button').forEach(b => {
    b.classList.toggle('btn-primary', b.dataset.sub === sub);
  });
  for (const k of ['core', 'schemes', 'domains', 'games', 'mounted']) {
    const el = document.getElementById('packsPanel-' + k);
    if (el) el.style.display = (k === sub) ? 'block' : 'none';
  }
}

document.querySelectorAll('.nav-btn').forEach(btn => {
  btn.addEventListener('click', () => switchTab(btn.dataset.tab));
});

function fmtBytes(n) {
  if (!n || n <= 0) return '';
  if (n >= 1024 * 1024) return (n / (1024 * 1024)).toFixed(1) + ' MB';
  if (n >= 1024) return (n / 1024).toFixed(1) + ' KB';
  return n + ' B';
}

function renderSetupBanner() {
  const banner = document.getElementById('setupBanner');
  const row = document.getElementById('setupChecklistRow');
  if (!banner || !STATS) return;
  const ready = !!STATS.ready;
  banner.style.display = ready ? 'none' : 'block';
  const st = STATS.setup_status || {};
  const items = [
    ['基础中文词库', !!st.zh_dicts],
    ['基础英文词库', !!st.en_dicts],
    ['词级 N-gram', !!st.word_lm],
    ['字级 N-gram', !!st.char_lm],
    ['双拼方案', !!st.shuangpin],
    ['数字映射', !!st.number_map],
    ['符号映射', !!st.symbol_map],
    ['空间布局', !!st.layout],
  ];
  if (row) {
    row.innerHTML = items.map(([label, ok]) =>
      `<span class="stat-badge" style="${ok ? 'border-color:rgba(16,185,129,0.45);color:#10b981' : ''}">${ok ? '✓' : '○'} <strong>${label}</strong></span>`
    ).join('');
  }
}

let TOAST_TIMER = null;
let SAVED_CFG_SNAPSHOT = '';
const ACTIVE_DOWNLOADS = new Set();
const ACTIVE_LOCAL_OPS = new Set();
let UPDATE_LOCATE_IDX = -1;
let LAST_DL_BANNER = null; // { kind: 'downloading'|'done'|'err', text: string, pct: number|null, detail: string }
let ACTIVE_DL_FALLBACK_TITLE = '';
let EVENT_SOURCE = null;
let SSE_HAD_ERROR = false;
let LIVE_LOG_LINES = [];
let INITIAL_UI_HASH = '';

function canonicalJson(val) {
  if (val === null || typeof val !== 'object') return JSON.stringify(val);
  if (Array.isArray(val)) return '[' + val.map(canonicalJson).join(',') + ']';
  const keys = Object.keys(val).sort();
  return '{' + keys.map(k => JSON.stringify(k) + ':' + canonicalJson(val[k])).join(',') + '}';
}

function toast(msg, isErr = false) {
  const el = document.getElementById('toast');
  if (!el) return;
  if (TOAST_TIMER) {
    clearTimeout(TOAST_TIMER);
    TOAST_TIMER = null;
  }
  el.textContent = msg;
  el.className = 'toast show' + (isErr ? ' err' : '');
  TOAST_TIMER = setTimeout(() => {
    el.classList.remove('show');
    TOAST_TIMER = null;
  }, isErr ? 4500 : 3200);
}

let AUTO_SYNC_TIMER = null;
let AUTO_SYNC_IN_FLIGHT = false;
let AUTO_SYNC_QUEUED = false;

function setSyncStateUI(state, errMsg) {
  const stateEl = document.getElementById('saveState');
  if (!stateEl) return;
  if (state === 'syncing') {
    stateEl.textContent = '● 正在同步...';
    stateEl.style.color = '#f59e0b';
  } else if (state === 'error') {
    stateEl.textContent = errMsg ? ('● 同步失败：' + errMsg) : '● 同步失败';
    stateEl.style.color = '#ef4444';
  } else {
    stateEl.textContent = '● 实时已同步';
    stateEl.style.color = '#10b981';
  }
}

function updateStatsBadgesOnly() {
  const sr = document.getElementById('statsRow');
  if (sr && STATS) {
    sr.innerHTML = `
      <span class="stat-badge">中文词条 <strong>${STATS.lexicon.zh_words.toLocaleString()}</strong></span>
      <span class="stat-badge">英文词条 <strong>${STATS.lexicon.en_words.toLocaleString()}</strong></span>
      <span class="stat-badge">词级 3-gram <strong>${STATS.word_lm.trigrams.toLocaleString()}</strong></span>
      <span class="stat-badge">字级 3-gram <strong>${STATS.char_lm ? STATS.char_lm.trigrams.toLocaleString() : 0}</strong></span>
      <span class="stat-badge">扩展包根目录 <strong>${escHtml(STATS.packs_root || '')}</strong></span>
      <span class="stat-badge">配置文件 <strong>${escHtml(STATS.config_path)}</strong></span>
    `;
  }
}

function syncSavedSnapshot() {
  SAVED_CFG_SNAPSHOT = CFG ? canonicalJson(CFG) : '';
  recordServerInputState(CFG);
  setSyncStateUI('synced');
  updateChannelPresetButtons();
}

function markDirty(debounceMs = 150) {
  updateChannelPresetButtons();
  const dirty = !!CFG && canonicalJson(CFG) !== SAVED_CFG_SNAPSHOT;
  if (!dirty) {
    if (!AUTO_SYNC_IN_FLIGHT) setSyncStateUI('synced');
    return;
  }
  setSyncStateUI('syncing');
  if (AUTO_SYNC_TIMER) {
    clearTimeout(AUTO_SYNC_TIMER);
    AUTO_SYNC_TIMER = null;
  }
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
  if (AUTO_SYNC_IN_FLIGHT) {
    AUTO_SYNC_QUEUED = true;
    return;
  }
  const sentCanon = canonicalJson(CFG);
  if (sentCanon === SAVED_CFG_SNAPSHOT) {
    setSyncStateUI('synced');
    return;
  }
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
      renderSetupBanner();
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
    if (AUTO_SYNC_QUEUED || (CFG && canonicalJson(CFG) !== SAVED_CFG_SNAPSHOT)) {
      AUTO_SYNC_QUEUED = false;
      markDirty(120);
    } else {
      setSyncStateUI('synced');
    }
  }
}

function isNumberPresetActive(p) {
  if (!CFG || !p || !p.number_map) return false;
  const mapEq = canonicalJson(CFG.number_map || {}) === canonicalJson(p.number_map || {});
  if (!mapEq) return false;
  if (typeof p.allow_literal_digits === 'boolean') {
    return !!CFG.allow_literal_digits === !!p.allow_literal_digits;
  }
  return true;
}

function isSymbolPresetActive(p) {
  if (!CFG || !p || !p.symbol_map) return false;
  return canonicalJson(CFG.symbol_map || {}) === canonicalJson(p.symbol_map || {});
}

function updateChannelPresetButtons() {
  if (!CFG || !CFG.channels) return;
  const check = pred => CHANNEL_META.every(m => !!(CFG.channels[m.key] && CFG.channels[m.key].enabled) === pred(m.key));
  const states = {
    all: check(() => true),
    sp: check(k => k === 'shuangpin' || k === 'symbol'),
    qp: check(k => k === 'quanpin' || k === 'english' || k === 'symbol'),
  };
  const labels = { all: '全部开启', sp: '仅双拼+符号', qp: '仅全拼+英文' };
  for (const [k, active] of Object.entries(states)) {
    const btn = document.getElementById('chPreset-' + k);
    if (!btn) continue;
    btn.disabled = active;
    btn.className = active ? 'btn btn-sm btn-active' : 'btn btn-sm';
    btn.textContent = active ? (labels[k] + '（当前生效）') : labels[k];
  }
}

let LAST_SERVER_INPUT = {
  punctuation_mode: 'chinese',
  numpad_decimal_always_english: false,
  script_mode: 'simplified',
  inline_setting_candidates: true,
};

function isDirty() {
  return !!CFG && canonicalJson(CFG) !== SAVED_CFG_SNAPSHOT;
}

function recordServerInputState(cfg) {
  if (!cfg || !cfg.input) return;
  LAST_SERVER_INPUT = {
    punctuation_mode: cfg.input.punctuation_mode || 'chinese',
    numpad_decimal_always_english: !!cfg.input.numpad_decimal_always_english,
    script_mode: cfg.input.script_mode || 'simplified',
    inline_setting_candidates: cfg.input.inline_setting_candidates !== false,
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

function applyServerInputState(data) {
  if (!CFG || !data) return;
  if (data.ui_hash && INITIAL_UI_HASH && data.ui_hash !== INITIAL_UI_HASH && !isDirty()) {
    location.reload();
    return;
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
  for (const field of ['numpad_decimal_always_english', 'inline_setting_candidates']) {
    if (typeof data[field] === 'boolean') {
      const srvVal = data[field];
      if (srvVal !== LAST_SERVER_INPUT[field]) {
        LAST_SERVER_INPUT[field] = srvVal;
        CFG.input[field] = srvVal;
        patchSavedSnapshotInput(field, srvVal);
        changed = true;
      }
    }
  }
  if (changed) {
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
  if (data.presets) PRESETS = data.presets;
  if (data.catalog) CATALOG = data.catalog;

  // Suppress our own SSE echo after auto-sync so active slider drags & focused inputs never lose focus.
  const incomingCanon = data.config ? canonicalJson(data.config) : '';
  if (!isBootReady && !wasLoading && incomingCanon && incomingCanon === SAVED_CFG_SNAPSHOT) {
    renderSetupBanner();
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
      if (CATALOG && CATALOG.manifest_exists) {
        checkCloudUpdatesSilent();
      }
    }
  } else {
    if (data.input_state) applyServerInputState(data.input_state);
    renderContextStatsOnly();
  }
}

function applyLogPush(data) {
  if (!data) return;
  if (data.stats) {
    STATS = data.stats;
    renderContextStatsOnly();
  }
  const auto = document.getElementById('autoRefreshLog');
  if (auto && !auto.checked) return;
  const incoming = Array.isArray(data.lines) ? data.lines : (data.line ? [data.line] : []);
  if (!incoming.length) return;
  LIVE_LOG_LINES.push(...incoming);
  if (LIVE_LOG_LINES.length > 200) {
    LIVE_LOG_LINES = LIVE_LOG_LINES.slice(-200);
  }
  const box = document.getElementById('liveLogBox');
  if (box) {
    const nearBottom = (box.scrollHeight - box.scrollTop - box.clientHeight) < 40;
    box.textContent = LIVE_LOG_LINES.join('\n');
    if (nearBottom) box.scrollTop = box.scrollHeight;
  }
}

function applyDownloadProgress(downloads) {
  if (!Array.isArray(downloads)) return;
  const active = downloads.find(d => d.status === 'downloading');
  if (active) {
    const dlStr = fmtBytes(active.bytes_downloaded) || '0 B';
    const totStr = active.total_bytes ? fmtBytes(active.total_bytes) : '';
    const pct = active.total_bytes ? Math.round((active.bytes_downloaded * 100) / active.total_bytes) : null;
    LAST_DL_BANNER = {
      kind: 'downloading',
      text: `正在下载：${active.key}`,
      pct,
      detail: totStr ? `${dlStr} / ${totStr} (${pct}%)` : `已下载 ${dlStr}...`,
    };
    renderDownloadBanner();
  } else if (ACTIVE_DOWNLOADS.size > 0 && ACTIVE_DL_FALLBACK_TITLE && (!LAST_DL_BANNER || LAST_DL_BANNER.kind === 'downloading')) {
    LAST_DL_BANNER = { kind: 'downloading', text: ACTIVE_DL_FALLBACK_TITLE, pct: null, detail: '正在处理中，请稍候...' };
    renderDownloadBanner();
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
  } catch (_) {}
}

function connectEventStream() {
  if (EVENT_SOURCE) return;
  const es = new EventSource('/api/events');
  EVENT_SOURCE = es;

  es.addEventListener('open', () => {
    if (SSE_HAD_ERROR) {
      SSE_HAD_ERROR = false;
      reloadConfigAfterReconnect();
    }
  });
  es.addEventListener('error', () => {
    SSE_HAD_ERROR = true;
  });
  es.addEventListener('input_state', (e) => {
    try { applyServerInputState(JSON.parse(e.data)); } catch (_) {}
  });
  es.addEventListener('config_changed', (e) => {
    try { applyServerConfigPush(JSON.parse(e.data), false); } catch (_) {}
  });
  es.addEventListener('boot_ready', (e) => {
    try { applyServerConfigPush(JSON.parse(e.data), true); } catch (_) {}
  });
  es.addEventListener('log', (e) => {
    try { applyLogPush(JSON.parse(e.data)); } catch (_) {}
  });
  es.addEventListener('logs_cleared', () => {
    LIVE_LOG_LINES = [];
    const box = document.getElementById('liveLogBox');
    if (box) box.textContent = '（日志已清空）';
  });
  es.addEventListener('download_progress', (e) => {
    try {
      const data = JSON.parse(e.data);
      if (data && Array.isArray(data.downloads)) applyDownloadProgress(data.downloads);
    } catch (_) {}
  });
}

async function init() {
  const res = await fetch('/api/config');
  const data = await res.json();
  CFG = data.config;
  PRESETS = data.presets;
  CATALOG = data.catalog || {};
  STATS = data.stats;
  INITIAL_UI_HASH = data.ui_hash || '';
  SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
  recordServerInputState(CFG);
  connectEventStream();
  renderAll();
  loadUserWords();
  // If opened right during cold-start background preload, wait for real-time SSE `boot_ready` event.
  if (STATS && STATS.loading) {
    return;
  }
  // Silently refresh cloud manifest.json in background when already initialized (never downloads packs)
  if (CATALOG && CATALOG.manifest_exists) {
    checkCloudUpdatesSilent();
  }
}

async function checkCloudUpdatesSilent() {
  try {
    const res = await fetch('/api/packs/sync', { method: 'POST' });
    const data = await res.json();
    if (data.ok && data.catalog) {
      if (data.presets) PRESETS = data.presets;
      CATALOG = data.catalog;
      if (data.stats) STATS = data.stats;
      renderDictPacks();
      if (CATALOG.updates_available > 0) {
        toast(`检测到 ${CATALOG.updates_available} 项云端资源有可用更新！`);
      }
    }
  } catch (_) {}
}

function renderAll() {
  renderSetupBanner();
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
  if (!AUTO_SYNC_IN_FLIGHT && !AUTO_SYNC_TIMER && !isDirty()) setSyncStateUI('synced');
}

function ensureInputCfg() {
  if (!CFG.input) {
    CFG.input = {
      punctuation_mode: 'chinese',
      numpad_decimal_always_english: false,
      script_mode: 'simplified',
      inline_setting_candidates: true,
      shortcuts: {
        toggle_input_mode: 'shift',
        toggle_punctuation_mode: '',
        toggle_script_mode: '',
      },
    };
  }
  if (typeof CFG.input.numpad_decimal_always_english !== 'boolean') {
    CFG.input.numpad_decimal_always_english = false;
  }
  if (!CFG.input.shortcuts) {
    CFG.input.shortcuts = {
      toggle_input_mode: 'shift',
      toggle_punctuation_mode: '',
      toggle_script_mode: '',
    };
  }
}

function renderInputHabits() {
  ensureInputCfg();
  const inp = CFG.input;
  const pz = document.getElementById('btnPunctZh');
  const pe = document.getElementById('btnPunctEn');
  if (pz && pe) {
    pz.classList.toggle('btn-primary', inp.punctuation_mode !== 'english');
    pe.classList.toggle('btn-primary', inp.punctuation_mode === 'english');
  }
  const ss = document.getElementById('btnScriptSimp');
  const st = document.getElementById('btnScriptTrad');
  if (ss && st) {
    ss.classList.toggle('btn-primary', inp.script_mode !== 'traditional');
    st.classList.toggle('btn-primary', inp.script_mode === 'traditional');
  }
  const chkNumDot = document.getElementById('chkNumpadDecimalEn');
  if (chkNumDot) chkNumDot.checked = !!inp.numpad_decimal_always_english;
  const chk = document.getElementById('chkInlineSettingCands');
  if (chk) chk.checked = inp.inline_setting_candidates !== false;

  const sc = inp.shortcuts || {};
  const elIn = document.getElementById('scToggleInput');
  const elPu = document.getElementById('scTogglePunct');
  const elSc = document.getElementById('scToggleScript');
  if (elIn) elIn.value = sc.toggle_input_mode || '';
  if (elPu) elPu.value = sc.toggle_punctuation_mode || '';
  if (elSc) elSc.value = sc.toggle_script_mode || '';
  refreshPhase3Ai();
}

let PHASE3_DOWNLOADING = false;
let PHASE3_AI_CFG = null;
let PHASE3_AI_STATUS = null;

function getPhase3CatalogAsset() {
  const arr = (CATALOG && CATALOG.release_assets) || [];
  return arr.find(it => it && (it.id === 'zime_nlm_14m_int8' || String(it.path || '').endsWith('.znlm'))) || null;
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
    const inpM = document.getElementById('inpPhase3Model');
    const chkH = document.getElementById('chkPhase3CollectHard');
    const badge = document.getElementById('phase3AiBadge');
    const info = document.getElementById('phase3AiStatusText');
    const btnGo = document.getElementById('btnGoPhase3Resource');
    const downloaded = !!(st.model_downloaded && st.vocab_downloaded);
    const catAsset = getPhase3CatalogAsset();
    const hasUpdate = downloaded && !!(catAsset && catAsset.has_update);
    if (chkEn) chkEn.checked = !!ai.enabled;
    if (inpM && document.activeElement !== inpM) inpM.value = ai.model_path || '';
    if (chkH) chkH.checked = !!ai.collect_hard_examples;
    if (badge) {
      if (!downloaded && !st.ready) { badge.textContent = '未下载'; }
      else if (!ai.enabled) { badge.textContent = '已下载 · 未启用'; }
      else if (st.ready) {
        const sz = st.model_size_mb ? `${st.model_size_mb} MB` : '就绪';
        badge.textContent = `已加载 · ${st.last_latency_ms ? st.last_latency_ms + 'ms' : sz}`;
      }
      else if (st.last_error) { badge.textContent = '异常'; }
      else { badge.textContent = '加载模型中…'; }
    }
    if (btnGo) {
      if (!downloaded) {
        btnGo.textContent = '前往资源中心从 GitHub 下载模型（13.3 MB）';
        btnGo.className = 'btn btn-sm btn-primary';
      } else if (hasUpdate) {
        btnGo.textContent = '发现模型新版本 · 前往资源中心更新';
        btnGo.className = 'btn btn-sm btn-primary';
      } else {
        btnGo.textContent = '在资源中心管理模型';
        btnGo.className = 'btn btn-sm';
      }
    }
    if (info) {
      const mShow = st.resolved_model || '(尚未下载，请前往资源中心从 GitHub 获取)';
      const errPart = st.last_error ? ` ｜ <span style="color:#ef4444">${escHtml(st.last_error)}</span>` : '';
      const szPart = st.model_size_mb ? ` (${st.model_size_mb} MB)` : '';
      info.innerHTML = `模型：<code>${escHtml(mShow)}</code>${szPart} ｜ 建议次数 ${st.requests_ok || 0}${errPart}`;
    }
    renderDictPacks();
  } catch (_) {}
}

async function togglePhase3AiFromCatalog(enable) {
  const base = PHASE3_AI_CFG || {};
  const payload = {
    enabled: !!enable,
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
      toast(enable ? '已启用端侧神经语言模型（Tab ✦ 建议）' : '已停用端侧神经语言模型', false);
      await refreshPhase3Ai();
    } else {
      toast('操作失败: ' + (d.error || '未知错误'), true);
    }
  } catch (e) {
    toast('请求失败: ' + (e.message || e), true);
  }
}

async function downloadPhase3Ai(force) {
  if (PHASE3_DOWNLOADING) return;
  PHASE3_DOWNLOADING = true;
  const key = 'models/zime_nlm_14m_int8.znlm';
  ACTIVE_DOWNLOADS.add(key);
  LAST_DL_BANNER = { kind: 'downloading', text: '正在从 GitHub 下载端侧神经语言模型（13.3 MB）...', pct: null, detail: '连接中...' };
  renderDictPacks();
  renderDownloadBanner();
  startProgressTracking('正在从 GitHub 下载端侧神经语言模型...');
  try {
    const r = await fetch('/api/ai/download', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ force: !!force, enable: true }),
    });
    const d = await r.json();
    if (d.ok) {
      if (d.catalog) CATALOG = d.catalog;
      LAST_DL_BANNER = { kind: 'ok', text: '✓ 端侧神经语言模型已从 GitHub 下载并启用', pct: 100, detail: d.model_path || '' };
      renderDownloadBanner();
      toast('端侧神经语言模型已下载并启用', false);
    } else {
      const err = d.error || '下载失败';
      LAST_DL_BANNER = { kind: 'err', text: '✗ 模型下载失败', pct: null, detail: err };
      renderDownloadBanner();
      toast('模型下载失败: ' + err, true);
    }
  } catch (e) {
    LAST_DL_BANNER = { kind: 'err', text: '✗ 模型下载请求失败', pct: null, detail: e.message || String(e) };
    renderDownloadBanner();
    toast('模型下载请求失败: ' + (e.message || e), true);
  } finally {
    PHASE3_DOWNLOADING = false;
    ACTIVE_DOWNLOADS.delete(key);
    if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
    await refreshPhase3Ai();
  }
}

async function deletePhase3Ai() {
  if (PHASE3_DOWNLOADING) return;
  try {
    const r = await fetch('/api/ai/delete', { method: 'POST' });
    const d = await r.json();
    if (d.ok) {
      if (d.catalog) CATALOG = d.catalog;
      toast('已删除本地下载的端侧神经语言模型', false);
      await refreshPhase3Ai();
    } else {
      toast('删除失败: ' + (d.error || '未知错误'), true);
    }
  } catch (e) {
    toast('删除请求失败: ' + (e.message || e), true);
  }
}

async function savePhase3Ai() {
  const payload = {
    enabled: !!(document.getElementById('chkPhase3Enabled') || {}).checked,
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
      toast(payload.enabled ? '已启用纯 Rust 端侧神经语言模型' : '已关闭端侧神经语言模型', false);
      setTimeout(refreshPhase3Ai, 200);
    } else {
      toast('保存失败: ' + (d.error || '未知错误'), true);
    }
  } catch (e) {
    toast('请求失败: ' + e, true);
  }
}

async function setInputModeInstant(field, val) {
  ensureInputCfg();
  const prevVal = CFG.input[field];
  CFG.input[field] = val;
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
      renderInputHabits();
      setSyncStateUI('error', (data && data.error) || '应用设置失败');
      toast((data && data.error) || '应用设置失败', true);
    }
  } catch (e) {
    CFG.input[field] = prevVal;
    renderInputHabits();
    setSyncStateUI('error', e.message);
    toast('连接后台失败：' + e.message, true);
  }
}

function setInputMode(field, val) {
  setInputModeInstant(field, val);
}

function setShortcutValue(field, val, immediate = false) {
  ensureInputCfg();
  CFG.input.shortcuts[field] = (val || '').trim().toLowerCase();
  markDirty(immediate ? 0 : 350);
}

let activeShortcutCleanup = null;
function startShortcutRecord(field, inputId, btnId) {
  if (activeShortcutCleanup) {
    activeShortcutCleanup();
    activeShortcutCleanup = null;
  }
  const btn = document.getElementById(btnId);
  const inp = document.getElementById(inputId);
  if (!btn || !inp) return;

  btn.textContent = '请按键… (Esc 取消)';
  btn.classList.add('btn-primary');

  let loneMod = null;
  const modKeyName = (e) => {
    if (e.key === 'Control') return 'ctrl';
    if (e.key === 'Shift') return 'shift';
    if (e.key === 'Alt') return 'alt';
    return null;
  };
  const normMainKey = (e) => {
    if (e.key === ' ') return 'space';
    if (e.key.length === 1) return e.key.toLowerCase();
    const map = {
      ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right',
      PageUp: 'pageup', PageDown: 'pagedown', Tab: 'tab', Enter: 'enter', Backspace: 'backspace',
    };
    if (map[e.key]) return map[e.key];
    if (/^F([1-9]|1[0-2])$/i.test(e.key)) return e.key.toLowerCase();
    return null;
  };

  const cleanup = () => {
    window.removeEventListener('keydown', onDown, true);
    window.removeEventListener('keyup', onUp, true);
    btn.textContent = '点击录制';
    btn.classList.remove('btn-primary');
    activeShortcutCleanup = null;
  };

  const onDown = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      cleanup();
      return;
    }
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
    toast('已录制快捷键: ' + combo + '（已实时生效）');
  };

  const onUp = (e) => {
    const mk = modKeyName(e);
    if (mk && loneMod === mk) {
      e.preventDefault();
      e.stopPropagation();
      setShortcutValue(field, mk, true);
      renderInputHabits();
      cleanup();
      toast('已录制单按快捷键: ' + mk + '（已实时生效）');
    }
  };

  window.addEventListener('keydown', onDown, true);
  window.addEventListener('keyup', onUp, true);
  activeShortcutCleanup = cleanup;
}

function renderChannels() {
  const grid = document.getElementById('channelsGrid');
  grid.innerHTML = '';
  for (const m of CHANNEL_META) {
    const ch = CFG.channels[m.key];
    const div = document.createElement('div');
    div.className = 'ch-card';
    div.innerHTML = `
      <div class="ch-head">
        <span class="ch-tag"><span class="ch-pill" style="background:${m.color}"></span>${m.name}</span>
        <label class="switch"><input type="checkbox" ${ch.enabled ? 'checked' : ''} onchange="CFG.channels.${m.key}.enabled=this.checked;markDirty()" /><span class="slider"></span></label>
      </div>
      <div class="ctrl-pair">
        <span style="font-size:12px;color:var(--muted);width:88px">权重 weight</span>
        <input type="range" min="0" max="8" step="0.1" value="${ch.weight}" style="flex:1"
          oninput="CFG.channels.${m.key}.weight=+this.value;this.nextElementSibling.value=this.value;markDirty()" />
        <input type="number" step="0.1" value="${ch.weight}"
          onchange="CFG.channels.${m.key}.weight=+this.value;this.previousElementSibling.value=this.value;markDirty()" />
      </div>
      <div class="ctrl-pair">
        <span style="font-size:12px;color:var(--muted);width:88px">边偏置 bias</span>
        <input type="range" min="-8" max="4" step="0.1" value="${ch.edge_bias}" style="flex:1"
          oninput="CFG.channels.${m.key}.edge_bias=+this.value;this.nextElementSibling.value=this.value;markDirty()" />
        <input type="number" step="0.1" value="${ch.edge_bias}"
          onchange="CFG.channels.${m.key}.edge_bias=+this.value;this.previousElementSibling.value=this.value;markDirty()" />
      </div>
    `;
    grid.appendChild(div);
  }
  updateChannelPresetButtons();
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
    sel.innerHTML = '<option value="">（尚未下载双拼方案）</option>';
    sel.value = '';
  } else {
    sel.innerHTML = ordered.map(k => `<option value="${escAttr(k)}">${escHtml(SCHEME_LABELS[k] || (k + ' (zime-packs)'))}</option>`).join('');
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
    kb.innerHTML = `<div style="padding:20px;text-align:center;color:var(--muted);font-size:13px">
      尚未下载或应用任何双拼方案。<br/>
      <button class="btn btn-sm btn-primary" style="margin-top:10px" onclick="switchTab('packs');setPacksSubTab('schemes')">前往资源中心从 GitHub 下载双拼方案</button>
    </div>`;
    document.getElementById('zeroInitialList').innerHTML = '<span style="font-size:12px;color:var(--muted)">暂无零声母映射</span>';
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
      el.innerHTML = `<div class="kb-key-top"><span>${k.toUpperCase()}</span><span class="kb-key-init">${init}</span></div><div class="kb-key-fin">${fins || '—'}</div>`;
      el.onclick = () => selectSpKey(k);
      rdiv.appendChild(el);
    }
    kb.appendChild(rdiv);
  }

  // Zero initial list
  const zlist = document.getElementById('zeroInitialList');
  zlist.innerHTML = '';
  Object.entries(scheme.zero_initial || {}).sort().forEach(([k, v]) => {
    const span = document.createElement('span');
    span.className = 'chip';
    span.innerHTML = `<strong>${k}</strong> → ${v}` + (isCustom ? ` <button onclick="delZeroInitial('${k}')">×</button>` : '');
    zlist.appendChild(span);
  });
}

function onSchemeSelectChange() {
  const val = document.getElementById('spSchemeSelect').value;
  if (!val || !PRESETS || !PRESETS.shuangpin || !PRESETS.shuangpin[val]) return;
  CFG.shuangpin_scheme = val;
  CFG.custom_shuangpin = structuredClone(PRESETS.shuangpin[val]);
  if (document.getElementById('useCustomSp').checked) {
    CFG.custom_shuangpin.name = 'custom_' + val;
  }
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
  document.getElementById('spKeyEditor').style.display = 'block';
  document.getElementById('spEditKeyLabel').textContent = '编辑按键 ' + k.toUpperCase();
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

function applyNumberPreset(id) {
  const p = PRESETS.number_maps && PRESETS.number_maps[id];
  if (!p) return;
  CFG.number_map = structuredClone(p.number_map);
  if (typeof p.allow_literal_digits === 'boolean') {
    CFG.allow_literal_digits = p.allow_literal_digits;
  }
  markDirty();
  renderMaps();
  toast('已套用数字映射预设: ' + (NUM_PRESET_LABELS[id] || id));
}

function applySymbolPreset(id) {
  const p = PRESETS.symbol_maps && PRESETS.symbol_maps[id];
  if (!p) return;
  CFG.symbol_map = structuredClone(p.symbol_map);
  markDirty();
  renderMaps();
  toast('已套用符号映射预设: ' + (SYM_PRESET_LABELS[id] || id));
}

function renderMaps() {
  const npWrap = document.getElementById('numberPresetBtns');
  if (npWrap) {
    const nmaps = (PRESETS && PRESETS.number_maps) || {};
    const nkeys = Object.entries(nmaps);
    npWrap.innerHTML = nkeys.length
      ? nkeys.map(([id, p]) => {
          const active = isNumberPresetActive(p);
          const lbl = NUM_PRESET_LABELS[id] || id;
          return active
            ? `<button class="btn btn-sm btn-active" title="${escAttr(p.description || id)}" disabled>${escHtml(lbl)}（当前生效）</button>`
            : `<button class="btn btn-sm" title="${escAttr(p.description || id)}" onclick="applyNumberPreset(${jsArg(id)})">${escHtml(lbl)}</button>`;
        }).join('')
      : `<button class="btn btn-sm" onclick="switchTab('packs');setPacksSubTab('schemes')">从资源中心下载数字映射预设</button>`;
  }
  const spWrap = document.getElementById('symbolPresetBtns');
  if (spWrap) {
    const smaps = (PRESETS && PRESETS.symbol_maps) || {};
    const skeys = Object.entries(smaps);
    spWrap.innerHTML = skeys.length
      ? skeys.map(([id, p]) => {
          const active = isSymbolPresetActive(p);
          const lbl = SYM_PRESET_LABELS[id] || id;
          return active
            ? `<button class="btn btn-sm btn-active" title="${escAttr(p.description || id)}" disabled>${escHtml(lbl)}（当前生效）</button>`
            : `<button class="btn btn-sm" title="${escAttr(p.description || id)}" onclick="applySymbolPreset(${jsArg(id)})">${escHtml(lbl)}</button>`;
        }).join('')
      : `<button class="btn btn-sm" onclick="switchTab('packs');setPacksSubTab('schemes')">从资源中心下载符号映射预设</button>`;
  }
  document.getElementById('allowLiteralDigits').checked = !!CFG.allow_literal_digits;
  const nlist = document.getElementById('numberMapList');
  nlist.innerHTML = '';
  Object.entries(CFG.number_map).sort().forEach(([k, v]) => {
    const chip = document.createElement('span');
    chip.className = 'chip';
    chip.innerHTML = `<strong>${escHtml(k)}</strong> → ${escHtml(v)} <button onclick="delete CFG.number_map[${jsArg(k)}];markDirty();renderMaps()">×</button>`;
    nlist.appendChild(chip);
  });

  const tbody = document.getElementById('symbolTableBody');
  tbody.innerHTML = '';
  Object.entries(CFG.symbol_map).sort().forEach(([k, arr]) => {
    const tr = document.createElement('tr');
    const chipsHtml = arr.map((sym, idx) =>
      `<span class="chip">${escHtml(sym)}<button onclick="removeSymItem(${jsArg(k)}, ${idx})">×</button></span>`
    ).join('');
    tr.innerHTML = `
      <td><strong>${escHtml(k)}</strong></td>
      <td><div class="chip-list">${chipsHtml}</div></td>
      <td>
        <div style="display:flex;gap:5px">
          <input type="text" placeholder="+符号" style="width:76px;padding:4px 7px" onkeydown="if(event.key==='Enter') appendSymItem(${jsArg(k)}, this)" />
          <button class="btn btn-sm btn-danger" onclick="delete CFG.symbol_map[${jsArg(k)}];markDirty();renderMaps()">删键</button>
        </div>
      </td>
    `;
    tbody.appendChild(tr);
  });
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

function buildFieldList(containerId, targetObj, specs) {
  const el = document.getElementById(containerId);
  el.innerHTML = '';
  for (const s of specs) {
    const row = document.createElement('div');
    row.className = 'field-row';
    const val = targetObj[s.key];
    let ctrl = '';
    if (s.type === 'bool') {
      ctrl = `<label class="switch"><input type="checkbox" ${val ? 'checked' : ''} /><span class="slider"></span></label>`;
    } else if (s.type === 'string') {
      ctrl = `<input type="text" value="${escAttr(val ?? '')}" style="width:280px" />`;
    } else {
      ctrl = `<div class="ctrl-pair">
        <input type="range" min="${s.min}" max="${s.max}" step="${s.step}" value="${val}" style="width:170px" />
        <input type="number" step="${s.step}" value="${val}" />
      </div>`;
    }
    row.innerHTML = `<div><div class="field-label">${s.label}</div><div class="field-hint">${s.hint}</div></div>${ctrl}`;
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

function renderDecoder() {
  buildFieldList('decoderFields', CFG.decoder, [
    { key: 'lm_weight', label: '词级 3-gram 权重 (lm_weight)', hint: '词级语言模型对数概率权重', min: 0, max: 3, step: 0.05 },
    { key: 'char_lm_weight', label: '字级 3-gram 权重 (char_lm_weight)', hint: '字级语言模型权重，消除跨词边界歧义', min: 0, max: 3, step: 0.05 },
    { key: 'lex_weight', label: '词典词频先验权重 (lex_weight)', hint: '词库静态频率权重', min: 0, max: 2, step: 0.05 },
    { key: 'switch_penalty', label: '跨通道切换惩罚 (switch_penalty)', hint: '相邻词在不同通道之间切换的平滑惩罚', min: 0, max: 5, step: 0.05 },
    { key: 'allow_raw_fallback', label: '允许原串兜底 (allow_raw_fallback)', hint: '无法匹配词库时保留原始字符路径', type: 'bool' },
    { key: 'raw_char_penalty', label: '原串每字符惩罚 (raw_char_penalty)', hint: '兜底路径单字符罚分（负值）', min: -30, max: 0, step: 0.5 },
    { key: 'raw_edge_bias', label: '原串边偏置 (raw_edge_bias)', hint: '兜底边常数偏置', min: -10, max: 0, step: 0.2 },
    { key: 'beam_size', label: 'Beam Search 宽度 (beam_size)', hint: '越大解码越全，延迟略增', min: 16, max: 256, step: 8, int: true },
    { key: 'max_per_state', label: '单状态假设上限 (max_per_state)', hint: '每个 3-gram 历史状态保留的最大路径数', min: 2, max: 20, step: 1, int: true },
    { key: 'jianpin_min_len', label: '简拼最小长度 (jianpin_min_len)', hint: '触发简拼匹配的最少声母数', min: 2, max: 6, step: 1, int: true },
    { key: 'english_min_len', label: '英文最小长度 (english_min_len)', hint: '英文词匹配的最小字母长度', min: 1, max: 6, step: 1, int: true },
    { key: 'max_number_len', label: '连续数字最大长度 (max_number_len)', hint: '单条数字边最多匹配的按键数', min: 4, max: 32, step: 1, int: true },
    { key: 'max_single_char_candidates', label: '单字最大候选数 (max_single_char_candidates)', hint: '每个单音节在词图中展开的汉字上限', min: 4, max: 40, step: 1, int: true },
    { key: 'max_word_candidates', label: '多字词最大候选数 (max_word_candidates)', hint: '每个拼音串在词图中展开的词条上限', min: 4, max: 30, step: 1, int: true },
  ]);
}

function renderTypo() {
  buildFieldList('typoFields', CFG.typo, [
    { key: 'enabled', label: '启用键盘纠错 (enabled)', hint: '支持邻键误触、相邻颠倒与连击去重，同时保护精确拼写不被误改', type: 'bool' },
    { key: 'fuzzy_enabled', label: '启用模糊音 (fuzzy_enabled)', hint: 'zh/z, ch/c, sh/s, n/l, f/h 及前后鼻音模糊匹配', type: 'bool' },
    { key: 'sub_penalty', label: '邻键替换惩罚 (sub_penalty)', hint: '邻键误触的对数罚分（默认 -6.2）', min: -12, max: 0, step: 0.2 },
    { key: 'transpose_penalty', label: '相邻颠倒惩罚 (transpose_penalty)', hint: '双键顺序打反的罚分（默认 -5.2）', min: -12, max: 0, step: 0.2 },
    { key: 'fuzzy_penalty', label: '模糊音惩罚 (fuzzy_penalty)', hint: '模糊音匹配的罚分（负值）', min: -8, max: 0, step: 0.2 },
    { key: 'max_word_typos', label: '单词最大纠错次数 (max_word_typos)', hint: '单个词内允许的最大按键纠错次数', min: 0, max: 3, step: 1, int: true },
  ]);
}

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
    { key: 'enabled', label: '启用上下文感知 (enabled)', hint: '总开关：控制光标前后文与当前窗口页面热词索引', type: 'bool' },
    { key: 'use_right_context', label: '启用光标下文边界打分 (use_right_context)', hint: '句中编辑时结合光标右侧文字进行连贯消歧', type: 'bool' },
    { key: 'left_window_chars', label: '上文窗口字数 (left_window_chars)', hint: '取光标前最多 N 字恢复上下文语境', min: 0, max: 128, step: 4, int: true },
    { key: 'right_window_chars', label: '下文窗口字数 (right_window_chars)', hint: '取光标后最多 N 字提取右边界目标', min: 0, max: 64, step: 2, int: true },
    { key: 'hotword_boost', label: '显式热词增益 (hotword_boost)', hint: '当前页面热词的提权幅度', min: 0, max: 20, step: 0.5 },
    { key: 'doc_word_boost', label: '页面中文词增益 (doc_word_boost)', hint: '前台页面/长文匹配中文词的提权基准', min: 0, max: 15, step: 0.2 },
    { key: 'doc_en_boost', label: '页面英文/标识符增益 (doc_en_boost)', hint: '所见即所打英文与驼峰/下划线代码标识符提权', min: 0, max: 15, step: 0.2 },
    { key: 'doc_num_boost', label: '页面数字增益 (doc_num_boost)', hint: '页面中出现的数字串（如版本号/年份/端口）提权', min: 0, max: 12, step: 0.2 },
    { key: 'doc_bigram_boost', label: '专名汉字二元对增益 (doc_bigram_boost)', hint: '覆盖词库外专名（如人名/新术语）的相邻字连贯提权', min: 0, max: 10, step: 0.2 },
    { key: 'max_doc_terms', label: '单类最大索引词数 (max_doc_terms)', hint: '超长文章每类词保留上限，兼顾召回率与流畅度', min: 512, max: 32768, step: 512, int: true },
    { key: 'max_boost_per_edge', label: '单边上下文最大加分上限 (max_boost_per_edge)', hint: '防止单条边上下文提权过度压制语言模型', min: 1, max: 30, step: 0.5 },
  ]);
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
  if (data.ok) {
    STATS = data.stats;
    renderContext();
    toast('已注入上下文到实时引擎');
    runSandbox();
  }
}

async function clearLiveContext() {
  const res = await fetch('/api/context/clear', { method: 'POST' });
  const data = await res.json();
  if (data.ok) {
    STATS = data.stats;
    renderContext();
    toast('已清空实时上下文缓存');
  }
}

async function refreshLogs() {
  try {
    const res = await fetch('/api/logs');
    const data = await res.json();
    if (!data.ok) return;
    if (data.log_path) {
      document.getElementById('logPathLabel').textContent = '日志文件：' + data.log_path;
    }
    if (data.stats) {
      STATS = data.stats;
      renderContextStatsOnly();
    }
    const box = document.getElementById('liveLogBox');
    if (box) {
      LIVE_LOG_LINES = Array.isArray(data.logs) ? data.logs.slice(-200) : [];
      box.textContent = LIVE_LOG_LINES.length ? LIVE_LOG_LINES.join('\n') : '（暂无日志，请在任意输入框打字或切换窗口后刷新）';
      box.scrollTop = box.scrollHeight;
    }
  } catch (e) {
    const box = document.getElementById('liveLogBox');
    if (box) box.textContent = '无法连接后台服务（如刚重启过 zime-server，请关闭本窗口后重新右键打开设置）';
  }
}

function renderContextStatsOnly() {
  const sr = document.getElementById('contextStatsRow');
  const hr = document.getElementById('contextHotwordsRow');
  if (sr && STATS && STATS.context) {
    const c = STATS.context;
    sr.innerHTML = `
      <span class="stat-badge">光标上文 <strong>${escHtml(c.left_context || '（空）')}</strong></span>
      <span class="stat-badge">光标下文 <strong>${escHtml(c.right_context || '（空）')}</strong></span>
      <span class="stat-badge">页面索引字符 <strong>${c.source_chars}</strong></span>
      <span class="stat-badge">热词数 <strong>${c.hotword_count}</strong></span>
      <span class="stat-badge">中文词 <strong>${c.zh_terms}</strong></span>
      <span class="stat-badge">英文/标识符 <strong>${c.en_terms}</strong></span>
      <span class="stat-badge">专名二元对 <strong>${c.char_bigrams}</strong></span>
    `;
    if (hr) {
      const hws = c.hotwords_preview || [];
      hr.innerHTML = hws.length
        ? '<span style="font-size:12px;color:var(--muted)">已抓热词:</span> ' + hws.map(w => `<span class="chip">${escHtml(w)}</span>`).join('')
        : '<span style="font-size:12px;color:var(--muted)">已抓热词:（暂无）</span>';
    }
  }
}

async function clearLogs() {
  try {
    const res = await fetch('/api/logs/clear', { method: 'POST' });
    const data = await res.json();
    if (data.ok) {
      const box = document.getElementById('liveLogBox');
      if (box) box.textContent = '（日志已清空）';
      toast('日志已清空');
      refreshLogs();
    } else {
      toast('清空日志失败', true);
    }
  } catch (e) {
    toast('连接后台失败：若刚重启服务请重新打开设置窗口', true);
  }
}

function activeLayout() {
  if (CFG.spatial.custom_layout) return CFG.spatial.custom_layout;
  if (PRESETS && PRESETS.layouts && PRESETS.layouts[CFG.spatial.layout_name]) {
    return PRESETS.layouts[CFG.spatial.layout_name];
  }
  return { name: '', unit_x: 0.1, unit_y: 0.3, keys: [] };
}

function renderSpatial() {
  const lsel = document.getElementById('layoutSelect');
  const lmap = (PRESETS && PRESETS.layouts) || {};
  const lkeys = Object.keys(lmap);
  const orderedLayouts = ['mobile', 'qwerty', ...lkeys.filter(k => k !== 'mobile' && k !== 'qwerty')]
    .filter(k => lmap[k]);
  if (!orderedLayouts.length) {
    lsel.innerHTML = '<option value="">（尚未下载键盘布局）</option>';
    lsel.value = '';
  } else {
    lsel.innerHTML = orderedLayouts.map(k => `<option value="${escAttr(k)}">${escHtml(LAYOUT_LABELS[k] || (k + ' (zime-packs)'))}</option>`).join('');
    lsel.value = lmap[CFG.spatial.layout_name] ? CFG.spatial.layout_name : orderedLayouts[0];
  }

  const layout = activeLayout();
  const hasKeys = layout && Array.isArray(layout.keys) && layout.keys.length > 0;
  const isCustom = !!CFG.spatial.custom_layout && hasKeys && !lmap[CFG.spatial.custom_layout.name];
  document.getElementById('useCustomLayout').checked = isCustom;
  document.getElementById('customLayoutCard').style.display = isCustom ? 'block' : 'none';

  document.getElementById('spatialUnitInfo').textContent = `unit_x = ${layout.unit_x}, unit_y = ${layout.unit_y}, 按键数 = ${(layout.keys || []).length}`;

  // Draw normalized SVG keyboard
  const svg = document.getElementById('spatialSvg');
  if (!hasKeys) {
    svg.innerHTML = `<text x="500" y="160" text-anchor="middle" fill="var(--muted)" font-size="18">尚未下载空间键盘布局，请前往「扩展包资源中心 → 双拼/映射/布局」从 GitHub 下载</text>`;
  } else {
    let html = '';
    for (const k of layout.keys) {
      const x = (k.x - k.width / 2) * 1000 + 4;
      const y = (k.y - k.height / 2) * 320 + 6;
      const w = k.width * 1000 - 8;
      const h = k.height * 320 - 12;
      html += `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="12" fill="var(--card)" stroke="var(--card-border)" stroke-width="1.5"/>
        <text x="${k.x * 1000}" y="${k.y * 320 - 2}" text-anchor="middle" dominant-baseline="central" fill="var(--text)" font-size="22" font-weight="700">${escHtml(k.key.toUpperCase())}</text>
        <text x="${k.x * 1000}" y="${k.y * 320 + 24}" text-anchor="middle" fill="var(--muted)" font-size="11">${k.x.toFixed(2)},${k.y.toFixed(2)}</text>`;
    }
    svg.innerHTML = html;
  }

  buildFieldList('spatialFields', CFG.spatial, [
    { key: 'default_sigma', label: '触控不确定度 σ (default_sigma)', hint: '键宽单位下的高斯标准差，越大容错范围越宽', min: 0.15, max: 1.5, step: 0.05 },
    { key: 'spatial_weight', label: '空间对数似然权重 (spatial_weight)', hint: '控制偏离键中心时的惩罚斜率', min: 0.5, max: 8.0, step: 0.1 },
    { key: 'max_touch_candidates', label: '单次触控最大候选键数 (max_touch_candidates)', hint: '每次坐标点击展开的邻键数量', min: 1, max: 8, step: 1, int: true },
    { key: 'touch_radius', label: '触控搜索半径 (touch_radius)', hint: '键宽单位下的最大邻键半径', min: 0.5, max: 3.0, step: 0.05 },
    { key: 'embedding_rbf_sigma', label: '向量 RBF 核带宽 (embedding_rbf_sigma)', hint: '高维连续向量编码的锚点核宽度', min: 0.2, max: 2.5, step: 0.05 },
    { key: 'embedding_fourier_freqs', label: '傅里叶位置编码频带 (embedding_fourier_freqs)', hint: '2D 多尺度傅里叶编码频率数', min: 0, max: 16, step: 1, int: true },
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
        <td><button class="btn btn-sm btn-danger" onclick="CFG.spatial.custom_layout.keys.splice(${idx},1);markDirty();renderSpatial()">删</button></td>
      `;
      tb.appendChild(tr);
    });
  }
}

function onLayoutSelectChange() {
  const name = document.getElementById('layoutSelect').value;
  if (!name || !PRESETS || !PRESETS.layouts || !PRESETS.layouts[name]) return;
  CFG.spatial.layout_name = name;
  CFG.spatial.custom_layout = structuredClone(PRESETS.layouts[name]);
  // Clear T9 key_groups when switching to a non-T9 layout preset (e.g. qwerty/mobile)
  if (name !== 't9_numpad') {
    CFG.spatial.key_groups = {};
  }
  markDirty();
  renderSpatial();
}

function toggleCustomLayout() {
  const checked = document.getElementById('useCustomLayout').checked;
  if (checked && !CFG.spatial.custom_layout) {
    CFG.spatial.custom_layout = structuredClone(activeLayout());
    CFG.spatial.custom_layout.name = 'custom';
  } else if (!checked) {
    CFG.spatial.custom_layout = null;
  }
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
  document.getElementById('spatialCoordHint').textContent = `最近点击归一化坐标: ${tok}`;
  const sb = document.getElementById('sandboxInput');
  sb.value += tok;
  runSandbox();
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
      memBtn.textContent = isMem ? '当前生效（纯内存临时模式）' : '切换至纯内存临时模式（不落盘）';
    }
    if (modeRow) {
      const modeBadge = isMem
        ? '<span class="stat-badge" style="border-color:rgba(245,158,11,0.5);color:#d97706">当前模式 <strong>纯内存临时模式（绝不落盘）</strong></span>'
        : `<span class="stat-badge" style="border-color:rgba(16,185,129,0.5);color:#10b981">当前模式 <strong>持久化画像文件</strong></span>`;
      const pathBadge = `<span class="stat-badge">绑定文件 <strong>${escHtml(u.profile_path || '（无 · 纯内存）')}</strong></span>`;
      modeRow.innerHTML = modeBadge + pathBadge;
    }
    if (availRow) {
      const files = u.available_profiles || [];
      availRow.innerHTML = files.length
        ? '<span style="font-size:12px;color:var(--muted)">快速切换已有画像:</span> ' + files.map(f => {
            const name = f.split(/[\\/]/).pop();
            const isCur = !isMem && u.profile_path && u.profile_path.toLowerCase() === f.toLowerCase();
            return isCur
              ? `<button class="btn btn-sm btn-active" disabled>${escHtml(name)}（当前生效）</button>`
              : `<button class="btn btn-sm" onclick="switchUserProfile(${jsArg(f)})">${escHtml(name)}</button>`;
          }).join('')
        : '<span style="font-size:12px;color:var(--muted)">data/ 目录下暂无已保存画像文件，可直接在上方输入名称新建</span>';
    }
    if (usr) {
      usr.innerHTML = `
        <span class="stat-badge">自定义中文词 <strong>${u.zh_words}</strong></span>
        <span class="stat-badge">自定义英文词 <strong>${u.en_words}</strong></span>
        <span class="stat-badge">1-gram <strong>${u.unigrams}</strong></span>
        <span class="stat-badge">2-gram <strong>${u.bigrams}</strong></span>
        <span class="stat-badge">3-gram <strong>${u.trigrams}</strong></span>
        <span class="stat-badge">按键条件偏好 (code_prefs) <strong>${u.code_prefs ?? 0}</strong></span>
      `;
    }
  }
  buildFieldList('userModelFields', CFG.user_model, [
    { key: 'enabled', label: '启用个性化时间衰减模型 (enabled)', hint: '根据近期上屏习惯动态提权', type: 'bool' },
    { key: 'profile_path', label: '用户画像文件路径 (profile_path)', hint: '留空即进入纯内存临时不落盘模式；填入独立 JSON 路径可实现多场景画像隔离', type: 'string' },
    { key: 'half_life_hours', label: '衰减半衰期/小时 (half_life_hours)', hint: '默认 168 小时（7 天权重减半）', min: 1, max: 720, step: 1 },
    { key: 'uni_weight', label: '1-gram 增益权重 (uni_weight)', hint: '单词习惯加分权重', min: 0, max: 10, step: 0.1 },
    { key: 'bi_weight', label: '2-gram 增益权重 (bi_weight)', hint: '双词搭配习惯加分权重', min: 0, max: 10, step: 0.1 },
    { key: 'tri_weight', label: '3-gram 增益权重 (tri_weight)', hint: '三词连贯习惯加分权重', min: 0, max: 12, step: 0.1 },
    { key: 'max_boost', label: '单步最大加分上限 (max_boost)', hint: '防止个性化得分过度压制语言模型', min: 1, max: 30, step: 0.5 },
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
    toast(pathStr ? ('已切换用户画像: ' + pathStr) : '已切换至纯内存临时模式（绝不落盘）');
  } else {
    toast(data.error || '切换画像失败', true);
  }
}

function switchUserProfileFromInput() {
  const p = (document.getElementById('switchProfilePathInput')?.value || '').trim();
  if (!p) return toast('请输入画像文件名或路径（留空请点右上角纯内存按钮）', true);
  switchUserProfile(p);
  document.getElementById('switchProfilePathInput').value = '';
}

function switchToInMemoryProfile() {
  switchUserProfile('');
}

function renderDictPacks() {
  if (!CFG.dict_packs) {
    CFG.dict_packs = { enabled: true, max_boost_per_edge: 6.0, default_boost: 3.6, packs: [] };
  }
  const st = (STATS && STATS.dict_packs) || { packs: [], index: { zh: 0, en: 0, mixed: 0, jianpin: 0 } };
  const loadedPacks = st.packs || [];
  const idx = st.index || { zh: 0, en: 0, mixed: 0, jianpin: 0 };
  const manifestExists = !!(CATALOG && CATALOG.manifest_exists);

  const sr = document.getElementById('packIndexStatsRow');
  if (sr) {
    const enCnt = loadedPacks.filter(p => p.enabled).length;
    const repoUrl = (STATS && STATS.packs_repo_url) || (CATALOG && CATALOG.repo_url) || 'https://github.com/Zhizhu0/zime-packs';
    const localRoot = (STATS && STATS.packs_root) || (CATALOG && CATALOG.local_packs_root) || '';
    const readyBadge = (STATS && STATS.ready)
      ? '<span class="stat-badge" style="border-color:rgba(16,185,129,0.5);color:#10b981">引擎状态 <strong>已就绪</strong></span>'
      : '<span class="stat-badge" style="border-color:rgba(245,158,11,0.5);color:#d97706">引擎状态 <strong>待下载配置</strong></span>';
    const manBadge = manifestExists
      ? '<span class="stat-badge">远端清单 <strong>已拉取</strong></span>'
      : '<span class="stat-badge" style="color:#d97706">远端清单 <strong>未拉取（请先点击上方同步）</strong></span>';
    const updatables = collectUpdatableItems();
    const updCnt = updatables.length;
    const updBadge = updCnt > 0
      ? `<button type="button" class="stat-badge" onclick="locateNextUpdate()" title="点击自动定位到需要更新的资源" style="cursor:pointer;color:#d97706;border-color:rgba(245,158,11,0.55);background:rgba(245,158,11,0.12);font-family:inherit">云端更新 <strong>${updCnt} 项可更新</strong> ↗</button>`
      : '';
    updatePacksSubTabBadges(updatables);
    sr.innerHTML = `
      ${readyBadge}
      ${manBadge}
      ${updBadge}
      <span class="stat-badge">远端源 <strong>${escHtml(repoUrl)}</strong></span>
      <span class="stat-badge">本地目录 <strong>${escHtml(localRoot)}</strong></span>
      <span class="stat-badge">已挂载词典包 <strong>${loadedPacks.length}</strong>（启用 ${enCnt}）</span>
      <span class="stat-badge">索引词数 <strong>中 ${idx.zh} · 英 ${idx.en} · 混 ${idx.mixed}</strong></span>
    `;
  }

  buildFieldList('dictPacksGlobalFields', CFG.dict_packs, [
    { key: 'enabled', label: '启用外部词典包总开关 (dict_packs.enabled)', hint: '关闭后所有外部词典包立即静默，不卸载文件', type: 'bool' },
    { key: 'max_boost_per_edge', label: '单边全局最大加分上限 (max_boost_per_edge)', hint: '硬上限防劫持保护（默认 6.0，低于上下文热词权威）', min: 0, max: 15, step: 0.2 },
    { key: 'default_boost', label: '新挂载词典包默认 Boost (default_boost)', hint: '挂载未指定权重的新词典包时使用的包级上限', min: 0, max: 12, step: 0.2 },
  ]);

  const emptyManifestHtml = `
    <div style="padding:20px;text-align:center;color:var(--muted);font-size:13px;border:1px dashed var(--card-border);border-radius:10px">
      尚未从 GitHub 拉取资源清单（manifest.json）。本程序不会自动下载任何文件。<br/>
      <button class="btn btn-sm btn-primary" style="margin-top:10px" onclick="syncRemotePacks()">立即拉取 GitHub 资源清单</button>
    </div>
  `;

  const normPath = p => String(p || '').replace(/\\/g, '/').toLowerCase();
  const statusPill = (downloaded, active, hasUpdate = false) => {
    const dl = downloaded
      ? '<span style="font-size:11px;padding:2px 7px;border-radius:6px;background:rgba(16,185,129,0.14);color:#10b981;font-weight:600">已下载</span>'
      : '<span style="font-size:11px;padding:2px 7px;border-radius:6px;background:var(--accent-soft);color:var(--accent);font-weight:600">GitHub 远端</span>';
    const ac = active
      ? '<span style="font-size:11px;padding:2px 7px;border-radius:6px;background:rgba(99,102,241,0.18);color:var(--accent);font-weight:700">当前生效</span>'
      : '';
    const up = hasUpdate
      ? '<span style="font-size:11px;padding:2px 7px;border-radius:6px;background:rgba(245,158,11,0.18);color:#d97706;font-weight:700">有更新</span>'
      : '';
    return dl + ac + up;
  };
  const updateBtnStyle = 'background:rgba(245,158,11,0.16);border-color:rgba(245,158,11,0.5);color:#d97706;font-weight:700';

  // ---- 1. Base Dicts & N-gram ----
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
        for (const v of set) {
          if (v === lp || v === rp || v.endsWith('/' + rp)) return true;
        }
        return false;
      };
      baseEl.innerHTML = bases.map(item => {
        const isEn = String(item.id || '').startsWith('en_') || String(item.path || '').includes('/en_');
        const kind = isEn ? 'en' : 'zh';
        const active = isEn ? matchesList(enSet, item) : matchesList(zhSet, item);
        const hasUpd = !!item.downloaded && !!item.has_update;
        const rel = String(item.path || '').replace(/\\/g, '/');
        const dlBusy = ACTIVE_DOWNLOADS.has(rel);
        const opBusy = ACTIVE_LOCAL_OPS.has(rel);
        const busy = dlBusy || opBusy;
        const sz = fmtBytes(item.size_bytes);
        const updBtn = hasUpd
          ? (active
              ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="toggleBaseDict(${jsArg(rel)}, ${jsArg(kind)}, true, true, true)">${dlBusy ? '更新中...' : '更新'}</button>`
              : `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="downloadPackAsset(${jsArg(rel)}, true)">${dlBusy ? '更新中...' : '更新'}</button>`)
          : '';
        return `
          <div data-update-path="${escAttr(rel)}" style="display:flex;align-items:center;justify-content:space-between;gap:12px;padding:11px 14px;border:1px solid var(--card-border);border-radius:11px;background:var(--input-bg)">
            <div style="flex:1;min-width:0">
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <span style="font-size:13.5px;font-weight:700">${escHtml(item.title || item.id)}</span>
                <span style="font-size:11px;padding:1px 6px;border-radius:5px;border:1px solid var(--card-border);color:var(--muted)">${isEn ? '英文基础库' : '中文基础库'}</span>
                <span style="font-size:11.5px;color:var(--muted)">${(item.entries || 0).toLocaleString()} 词${sz ? ' · ' + sz : ''}</span>
                ${statusPill(!!item.downloaded, active, hasUpd)}
              </div>
              <div style="font-size:12px;color:var(--muted);margin-top:3px">${escHtml(item.description || '')}</div>
            </div>
            <div style="display:flex;gap:6px;flex-shrink:0">
              ${updBtn}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="toggleBaseDict(${jsArg(rel)}, ${jsArg(kind)}, false, false, true)">${opBusy ? '处理中...' : '移出配置'}</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="toggleBaseDict(${jsArg(rel)}, ${jsArg(kind)}, true, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中...' : (opBusy ? '重载中...' : (item.downloaded ? '启用并重载' : '下载并启用'))}</button>`
              }
              ${item.downloaded && !active ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删本地</button>` : ''}
            </div>
          </div>
        `;
      }).join('');
    }
  }

  const ngEl = document.getElementById('catalogNgramList');
  if (ngEl) {
    const rawRelease = (CATALOG && CATALOG.release_assets) || [];
    const rawNgrams = (CATALOG && CATALOG.ngram) || [];
    const seenIds = new Set();
    const combined = [];
    for (const item of [...rawRelease, ...rawNgrams]) {
      const id = String(item.id || item.path || '');
      if (id && !seenIds.has(id)) {
        seenIds.add(id);
        combined.push(item);
      }
    }
    if (!combined.length) {
      ngEl.innerHTML = emptyManifestHtml;
    } else {
      const slotFor = item => {
        const id = String(item.id || '');
        const p = String(item.path || '');
        if (p.toLowerCase().endsWith('.znlm') || id === 'zime_nlm_14m_int8') return ['phase3_nlm', '端侧神经模型 (Phase 3)'];
        if (id.includes('char')) return ['char_lm_bin', '字级 3-gram'];
        if (id.includes('corpus') || p.endsWith('.txt')) return ['corpus_path', '文本回退语料'];
        return ['lm_bin', '词级 3-gram'];
      };
      ngEl.innerHTML = combined.map(item => {
        const [slot, slotLbl] = slotFor(item);
        const rel = String(item.path || '').replace(/\\/g, '/');
        const isPhase3Nlm = slot === 'phase3_nlm';
        const lp = normPath(item.local_path);
        const curVal = slot && !isPhase3Nlm ? normPath(CFG[slot] || '') : '';
        const active = isPhase3Nlm
          ? (!!item.downloaded && !!(PHASE3_AI_CFG && PHASE3_AI_CFG.enabled))
          : (slot
              ? (!!curVal && (curVal === lp || curVal === normPath(rel) || curVal.endsWith('/' + normPath(rel))))
              : !!item.downloaded);
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel) || (isPhase3Nlm && PHASE3_DOWNLOADING);
        const opBusy = ACTIVE_LOCAL_OPS.has(rel);
        const busy = dlBusy || opBusy;
        const sz = fmtBytes(item.size_bytes);
        const updBtn = hasUpd
          ? (isPhase3Nlm
              ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="downloadPhase3Ai(true)">${dlBusy ? '更新中...' : '更新'}</button>`
              : (slot && active
                  ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="configNgram(${jsArg(rel)}, ${jsArg(slot)}, true, true, true)">${dlBusy ? '更新中...' : '更新'}</button>`
                  : `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="downloadPackAsset(${jsArg(rel)}, true)">${dlBusy ? '更新中...' : '更新'}</button>`))
          : '';
        const actionBtns = isPhase3Nlm
          ? `
              ${updBtn}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="togglePhase3AiFromCatalog(false)">${opBusy ? '处理中...' : '停用'}</button>`
                : (item.downloaded
                    ? `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="togglePhase3AiFromCatalog(true)">启用</button>`
                    : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="downloadPhase3Ai(false)">${dlBusy ? '下载中...' : '下载并启用'}</button>`)
              }
              ${item.downloaded && !active ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deletePhase3Ai()">删本地</button>` : ''}
            `
          : (slot
              ? `
                  ${updBtn}
                  ${active
                    ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="configNgram(${jsArg(rel)}, ${jsArg(slot)}, false, false, true)">${opBusy ? '处理中...' : '停用'}</button>`
                    : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="configNgram(${jsArg(rel)}, ${jsArg(slot)}, true, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中...' : (opBusy ? '重载中...' : (item.downloaded ? '启用并重载' : '下载并启用'))}</button>`
                  }
                  ${item.downloaded && !active ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删本地</button>` : ''}
                `
              : `
                  ${updBtn}
                  ${!item.downloaded ? `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="downloadPackAsset(${jsArg(rel)}, false)">${dlBusy ? '下载中...' : '下载缓存'}</button>` : ''}
                  ${item.downloaded ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删本地</button>` : ''}
                `);
        return `
          <div data-update-path="${escAttr(rel)}" style="display:flex;align-items:center;justify-content:space-between;gap:12px;padding:11px 14px;border:1px solid var(--card-border);border-radius:11px;background:var(--input-bg)">
            <div style="flex:1;min-width:0">
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <span style="font-size:13.5px;font-weight:700">${escHtml(item.title || item.id)}</span>
                <span style="font-size:11px;padding:1px 6px;border-radius:5px;border:1px solid var(--card-border);color:var(--muted)">${slotLbl}</span>
                ${sz ? `<span style="font-size:11.5px;color:var(--muted)">${sz}</span>` : ''}
                ${statusPill(!!item.downloaded, active, hasUpd)}
              </div>
              <div style="font-size:12px;color:var(--muted);margin-top:3px">${escHtml(item.description || '')}</div>
            </div>
            <div style="display:flex;gap:6px;flex-shrink:0">
              ${actionBtns}
            </div>
          </div>
        `;
      }).join('');
    }
  }

  // ---- 2. Shuangpin, Mappings, Layouts ----
  const spEl = document.getElementById('catalogShuangpinList');
  if (spEl) {
    const list = (CATALOG && CATALOG.shuangpin) || [];
    if (!list.length) {
      spEl.innerHTML = emptyManifestHtml;
    } else {
      spEl.innerHTML = list.map(item => {
        const rel = String(item.path || '').replace(/\\/g, '/');
        const configured = CFG.shuangpin_scheme === item.id && CFG.custom_shuangpin && Object.keys(CFG.custom_shuangpin.initials || {}).length > 0;
        const spChOn = !!(CFG.channels && CFG.channels.shuangpin && CFG.channels.shuangpin.enabled);
        const active = configured && spChOn;
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel);
        const opBusy = ACTIVE_LOCAL_OPS.has(rel) || ACTIVE_LOCAL_OPS.has('clear_shuangpin');
        const busy = dlBusy || opBusy;
        const mutedNote = configured && !spChOn
          ? '<span style="font-size:11px;padding:2px 7px;border-radius:6px;background:rgba(148,163,184,0.16);color:var(--muted);font-weight:600">已配置（双拼通道已关）</span>'
          : '';
        return `
          <div data-update-path="${escAttr(rel)}" style="display:flex;align-items:center;justify-content:space-between;gap:12px;padding:10px 14px;border:1px solid var(--card-border);border-radius:10px;background:var(--input-bg)">
            <div>
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <strong>${escHtml(SCHEME_LABELS[item.id] || item.id)}</strong>
                <span style="font-size:11.5px;color:var(--muted)">覆盖音节 ${item.covered_syllables || 412}/${item.total_syllables || 412}</span>
                ${statusPill(!!item.downloaded, active, hasUpd)}${mutedNote}
              </div>
            </div>
            <div style="display:flex;gap:6px">
              ${hasUpd ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="applySpPack(${jsArg(item.id)}, ${jsArg(rel)}, true, true)">${dlBusy ? '更新中...' : '更新'}</button>` : ''}
              ${configured
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="clearSpPack()">${opBusy ? '处理中...' : '停用'}</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="applySpPack(${jsArg(item.id)}, ${jsArg(rel)}, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中...' : (opBusy ? '应用中...' : (item.downloaded ? '应用方案' : '下载并应用'))}</button>`
              }
              ${item.downloaded && !configured ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删本地</button>` : ''}
            </div>
          </div>
        `;
      }).join('');
    }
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
        const presetObj = kind === 'num'
          ? (PRESETS && PRESETS.number_maps && PRESETS.number_maps[item.id])
          : (PRESETS && PRESETS.symbol_maps && PRESETS.symbol_maps[item.id]);
        const active = kind === 'num' ? isNumberPresetActive(presetObj) : isSymbolPresetActive(presetObj);
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel);
        const clearKey = kind === 'num' ? 'clear_number_map' : 'clear_symbol_map';
        const clearFn = kind === 'num' ? 'clearNumPack()' : 'clearSymPack()';
        const opBusy = ACTIVE_LOCAL_OPS.has(rel) || ACTIVE_LOCAL_OPS.has(clearKey);
        const busy = dlBusy || opBusy;
        return `
          <div data-update-path="${escAttr(rel)}" style="display:flex;align-items:center;justify-content:space-between;gap:12px;padding:10px 14px;border:1px solid var(--card-border);border-radius:10px;background:var(--input-bg)">
            <div style="flex:1;min-width:0">
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <strong>${escHtml(lbl)}</strong>
                <span style="font-size:11px;padding:1px 6px;border-radius:5px;border:1px solid var(--card-border);color:var(--muted)">${kind === 'num' ? '数字映射' : '符号映射'} · ${item.key_count || 0} 键</span>
                ${statusPill(!!item.downloaded, active, hasUpd)}
              </div>
              <div style="font-size:12px;color:var(--muted);margin-top:2px">${escHtml(item.description || '')}</div>
            </div>
            <div style="display:flex;gap:6px;flex-shrink:0">
              ${hasUpd ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="${fn}(${jsArg(rel)}, true, true)">${dlBusy ? '更新中...' : '更新'}</button>` : ''}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="${clearFn}">${opBusy ? '处理中...' : '停用'}</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="${fn}(${jsArg(rel)}, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中...' : (opBusy ? '应用中...' : (item.downloaded ? '应用预设' : '下载并应用'))}</button>`
              }
              ${item.downloaded && !active ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删本地</button>` : ''}
            </div>
          </div>
        `;
      };
      const emojiPaths = ((CFG && CFG.emoji && CFG.emoji.dict_paths) || []).map(normPath);
      const renderEmojiRow = item => {
        const rel = String(item.path || '').replace(/\\/g, '/');
        const lp = normPath(item.local_path);
        const active = !!(CFG && CFG.emoji && CFG.emoji.enabled) && emojiPaths.some(p => p === lp || p === normPath(rel) || p.endsWith('/' + normPath(rel)));
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel);
        const opBusy = ACTIVE_LOCAL_OPS.has(rel);
        const busy = dlBusy || opBusy;
        return `
          <div data-update-path="${escAttr(rel)}" style="display:flex;align-items:center;justify-content:space-between;gap:12px;padding:10px 14px;border:1px solid var(--card-border);border-radius:10px;background:var(--input-bg)">
            <div style="flex:1;min-width:0">
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <strong>${escHtml(item.title || item.id)}</strong>
                <span style="font-size:11px;padding:1px 6px;border-radius:5px;border:1px solid var(--card-border);color:var(--muted)">Emoji 映射 · ${item.entries || 0} 词</span>
                ${statusPill(!!item.downloaded, active, hasUpd)}
              </div>
              <div style="font-size:12px;color:var(--muted);margin-top:2px">${escHtml(item.description || '')}</div>
            </div>
            <div style="display:flex;gap:6px;flex-shrink:0">
              ${hasUpd ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="toggleEmojiPack(${jsArg(rel)}, true, true, true)">${dlBusy ? '更新中...' : '更新'}</button>` : ''}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="toggleEmojiPack(${jsArg(rel)}, false, false, true)">${opBusy ? '处理中...' : '停用'}</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="toggleEmojiPack(${jsArg(rel)}, true, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中...' : (opBusy ? '应用中...' : (item.downloaded ? '启用 Emoji' : '下载并启用'))}</button>`
              }
              ${item.downloaded && !active ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删本地</button>` : ''}
            </div>
          </div>
        `;
      };
      mpEl.innerHTML =
        nums.map(it => renderMapRow(it, 'num')).join('') +
        syms.map(it => renderMapRow(it, 'sym')).join('') +
        emojis.map(it => renderEmojiRow(it)).join('');
    }
  }
  renderMirrorCard();

  const lyEl = document.getElementById('catalogLayoutsList');
  if (lyEl) {
    const list = (CATALOG && CATALOG.layouts) || [];
    if (!list.length) {
      lyEl.innerHTML = emptyManifestHtml;
    } else {
      lyEl.innerHTML = list.map(item => {
        const rel = String(item.path || '').replace(/\\/g, '/');
        const active = CFG.spatial && CFG.spatial.layout_name === item.id && CFG.spatial.custom_layout && (CFG.spatial.custom_layout.keys || []).length > 0;
        const hasUpd = !!item.downloaded && !!item.has_update;
        const dlBusy = ACTIVE_DOWNLOADS.has(rel);
        const opBusy = ACTIVE_LOCAL_OPS.has(rel) || ACTIVE_LOCAL_OPS.has('clear_layout');
        const busy = dlBusy || opBusy;
        return `
          <div data-update-path="${escAttr(rel)}" style="display:flex;align-items:center;justify-content:space-between;gap:12px;padding:10px 14px;border:1px solid var(--card-border);border-radius:10px;background:var(--input-bg)">
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
              <strong>${escHtml(LAYOUT_LABELS[item.id] || item.id)}</strong>
              <span style="font-size:11.5px;color:var(--muted)">${item.key_count || 29} 键</span>
              ${statusPill(!!item.downloaded, active, hasUpd)}
            </div>
            <div style="display:flex;gap:6px">
              ${hasUpd ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="applyLayoutPack(${jsArg(item.id)}, ${jsArg(rel)}, true, true)">${dlBusy ? '更新中...' : '更新'}</button>` : ''}
              ${active
                ? `<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="clearLayoutPack()">${opBusy ? '处理中...' : '停用'}</button>`
                : `<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="applyLayoutPack(${jsArg(item.id)}, ${jsArg(rel)}, false, ${item.downloaded ? 'true' : 'false'})">${dlBusy ? '下载中...' : (opBusy ? '应用中...' : (item.downloaded ? '应用布局' : '下载并应用'))}</button>`
              }
              ${item.downloaded && !active ? `<button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="deleteLocalAsset(${jsArg(rel)})">删本地</button>` : ''}
            </div>
          </div>
        `;
      }).join('');
    }
  }

  // Index catalog dict packs by id/path for mounted-table update detection
  const allCatalogDicts = [
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.domains) || []),
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.demos) || []),
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.genres) || []),
    ...((CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.titles) || []),
  ];
  const catalogById = new Map(allCatalogDicts.map(it => [it.id, it]));
  const catalogByPath = new Map(allCatalogDicts.map(it => [normPath(it.local_path || it.path), it]));

  // ---- 3. Mounted Packs Table ----
  const tbody = document.getElementById('loadedPacksBody');
  if (tbody) {
    if (!loadedPacks.length) {
      tbody.innerHTML = '<tr><td colspan="5" style="color:var(--muted);text-align:center;padding:16px">暂未挂载任何外部词典包，可在「领域词典包 / 游戏黑话词典」中按需拉取挂载</td></tr>';
    } else {
      tbody.innerHTML = loadedPacks.map(p => {
        const catItem = catalogById.get(p.id) || catalogByPath.get(normPath(p.path));
        const hasUpd = !!(catItem && catItem.downloaded && catItem.has_update);
        return `
        <tr>
          <td>
            <div style="font-weight:700;display:flex;align-items:center;gap:6px;flex-wrap:wrap">
              <span>${escHtml(p.id)}</span>
              ${hasUpd ? '<span style="font-size:11px;padding:1px 6px;border-radius:5px;background:rgba(245,158,11,0.18);color:#d97706;font-weight:700">有更新</span>' : ''}
            </div>
            <div style="font-size:11.5px;color:var(--muted);font-family:Consolas,monospace;word-break:break-all">${escHtml(p.path || '(内存包)')}</div>
          </td>
          <td style="font-size:12px">
            共 <strong>${p.total_entries}</strong> 词<br/>
            <span style="color:var(--muted)">中 ${p.zh_entries} · 英 ${p.en_entries} · 混 ${p.mixed_entries}${p.skipped_entries ? ` · 跳过 ${p.skipped_entries}` : ''}</span>
          </td>
          <td>
            <input type="number" step="0.2" min="0" max="15" value="${p.boost}" style="width:76px"
              onchange="updatePackBoost(${jsArg(p.id)}, +this.value)" />
          </td>
          <td>
            <label class="switch">
              <input type="checkbox" ${p.enabled ? 'checked' : ''} onchange="togglePack(${jsArg(p.id)}, this.checked)" />
              <span class="slider"></span>
            </label>
          </td>
          <td>
            <div style="display:flex;gap:4px;flex-wrap:wrap">
              <button class="btn btn-sm" title="重新读取本地文件" onclick="reloadOnePack(${jsArg(p.id)}, false)">重载</button>
              ${hasUpd ? `<button class="btn btn-sm" style="${updateBtnStyle}" title="从 GitHub 拉取最新版并重载" onclick="reloadOnePack(${jsArg(p.id)}, true)">更新</button>` : ''}
              <button class="btn btn-sm btn-danger" onclick="removePack(${jsArg(p.id)})">卸载</button>
            </div>
          </td>
        </tr>
      `;
      }).join('');
    }
  }

  const loadedById = new Map(loadedPacks.map(p => [p.id, p]));
  const loadedByPath = new Map((CFG.dict_packs.packs || []).map(p => [normPath(p.path), p.id]));

  const BD_LABELS = { PureChinese: '中文', PureEnglish: '英文', Mixed: '中英混排', CodeCompound: '代码词条', Unsupported: '跳过' };
  const renderDictCard = (item, allowExtendsBtn) => {
    const normRel = String(item.path || '').replace(/\\/g, '/');
    const localPath = String(item.local_path || normRel);
    const matchedId = loadedById.has(item.id)
      ? item.id
      : (loadedByPath.get(normPath(localPath)) || loadedByPath.get(normPath(normRel)));
    const isLoaded = !!matchedId;
    const isDownloaded = !!item.downloaded;
    const hasUpd = isDownloaded && !!item.has_update;
    const busy = ACTIVE_DOWNLOADS.has(normRel) || ACTIVE_DOWNLOADS.has(item.id) || (matchedId && ACTIVE_DOWNLOADS.has(matchedId));
    const bd = item.breakdown || {};
    const bdStr = Object.entries(bd).map(([k, v]) => `${BD_LABELS[k] || k} ${v}`).join(' · ');
    const sz = fmtBytes(item.size_bytes);
    const samples = item.sample_words || [];
    const exts = item.extends || [];
    const extHtml = exts.length
      ? `<div style="margin-top:4px;font-size:11.5px;color:var(--accent)">推荐搭配品类: ${exts.map(e => `<span class="chip" style="font-size:11px;padding:1px 6px">${escHtml(e)}</span>`).join(' ')}</div>`
      : '';
    const samplesHtml = samples.length
      ? `<div class="chip-list" style="margin-top:6px"><span style="font-size:11.5px;color:var(--muted)">示例词:</span>${samples.map(w => `<span class="chip" style="font-size:11.5px;padding:2px 7px">${escHtml(w)}</span>`).join('')}</div>`
      : '';
    const updBtn = hasUpd
      ? (isLoaded
          ? `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="reloadOnePack(${jsArg(matchedId)}, true)">${busy ? '更新中...' : '更新'}</button>`
          : `<button class="btn btn-sm" style="${updateBtnStyle}" ${busy ? 'disabled' : ''} onclick="downloadPackAsset(${jsArg(normRel)}, true)">${busy ? '更新中...' : '更新'}</button>`)
      : '';
    const btns = isLoaded
      ? `<div style="display:flex;gap:6px;align-items:center">${updBtn}<button class="btn btn-sm btn-danger" ${busy ? 'disabled' : ''} onclick="removePack(${jsArg(matchedId)})">已挂载 · 卸载</button></div>`
      : (allowExtendsBtn && exts.length
          ? `<div style="display:flex;flex-direction:column;gap:5px">
               ${updBtn}
               <button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="mountCatalogPack(${jsArg(item.id)}, ${jsArg(normRel)}, ${isDownloaded ? 'true' : 'false'}, true)">${busy ? '下载挂载中...' : '含大类一键挂载'}</button>
               <button class="btn btn-sm" ${busy ? 'disabled' : ''} onclick="mountCatalogPack(${jsArg(item.id)}, ${jsArg(normRel)}, ${isDownloaded ? 'true' : 'false'}, false)">${busy ? '处理中...' : '仅挂本游'}</button>
             </div>`
          : `<div style="display:flex;gap:6px;align-items:center">${updBtn}<button class="btn btn-sm btn-primary" ${busy ? 'disabled' : ''} onclick="mountCatalogPack(${jsArg(item.id)}, ${jsArg(normRel)}, ${isDownloaded ? 'true' : 'false'}, false)">${busy ? '下载挂载中...' : (isDownloaded ? '一键挂载' : '下载并挂载')}</button></div>`
        );
    return `
      <div data-update-path="${escAttr(normRel)}" style="display:flex;align-items:flex-start;justify-content:space-between;gap:14px;padding:12px 14px;border:1px solid var(--card-border);border-radius:11px;background:var(--input-bg)">
        <div style="flex:1;min-width:0">
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
            <span style="font-size:14px;font-weight:700">${escHtml(item.title || item.id)}</span>
            <span style="font-size:11.5px;color:var(--muted);font-family:Consolas,monospace">${escHtml(item.id)}</span>
            <span style="font-size:11.5px;color:var(--muted)">(${(item.entries || 0).toLocaleString()} 词${sz ? ' · ' + sz : ''}${bdStr ? ' · ' + escHtml(bdStr) : ''})</span>
            ${statusPill(isDownloaded, isLoaded, hasUpd)}
          </div>
          <div style="font-size:12.5px;color:var(--text);opacity:0.86;margin-top:4px;line-height:1.45">${escHtml(item.description || '')}</div>
          ${extHtml}
          ${samplesHtml}
        </div>
        <div style="flex-shrink:0;padding-top:2px">${btns}</div>
      </div>
    `;
  };

  // ---- 4. Domain Packs ----
  const domEl = document.getElementById('catalogDomainsList');
  if (domEl) {
    const domains = (CATALOG && CATALOG.dicts && CATALOG.dicts.domains) || [];
    const q = (document.getElementById('domainSearchInput')?.value || '').trim().toLowerCase();
    const filtered = domains.filter(it => !q || `${it.id} ${it.title || ''} ${it.description || ''} ${(it.sample_words || []).join(' ')}`.toLowerCase().includes(q));
    domEl.innerHTML = !domains.length
      ? emptyManifestHtml
      : (filtered.length ? filtered.map(it => renderDictCard(it, false)).join('') : '<div style="color:var(--muted);font-size:12.5px;padding:12px">未匹配到符合条件的领域词典包</div>');
  }

  // ---- 5. Game Packs (genres + titles) ----
  const gameEl = document.getElementById('catalogGamesList');
  if (gameEl) {
    const genres = (CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.genres) || [];
    const titles = (CATALOG && CATALOG.dicts && CATALOG.dicts.games && CATALOG.dicts.games.titles) || [];
    const q = (document.getElementById('gameSearchInput')?.value || '').trim().toLowerCase();
    const match = it => !q || `${it.id} ${it.title || ''} ${it.description || ''} ${(it.sample_words || []).join(' ')} ${(it.extends || []).join(' ')}`.toLowerCase().includes(q);
    const fg = genres.filter(match);
    const ft = titles.filter(match);
    if (!genres.length && !titles.length) {
      gameEl.innerHTML = emptyManifestHtml;
    } else {
      let html = '';
      if (ft.length) {
        html += `<div style="font-size:12.5px;font-weight:700;color:var(--muted);margin-top:2px">单款游戏专属词典（共 ${ft.length} 包）</div>` + ft.map(it => renderDictCard(it, true)).join('');
      }
      if (fg.length) {
        html += `<div style="font-size:12.5px;font-weight:700;color:var(--muted);margin-top:10px">游戏品类通用词典（共 ${fg.length} 包）</div>` + fg.map(it => renderDictCard(it, false)).join('');
      }
      gameEl.innerHTML = html || '<div style="color:var(--muted);font-size:12.5px;padding:12px">未匹配到符合条件的游戏词典包</div>';
    }
  }

  // ---- 6. Demo Packs ----
  const demoEl = document.getElementById('catalogDemosList');
  if (demoEl) {
    const demos = (CATALOG && CATALOG.dicts && CATALOG.dicts.demos) || [];
    demoEl.innerHTML = demos.map(it => renderDictCard(it, false)).join('');
  }
  renderDownloadBanner();
}

function renderDownloadBanner() {
  const el = document.getElementById('downloadProgressBanner');
  if (!el) return;
  if (!LAST_DL_BANNER) {
    el.style.display = 'none';
    return;
  }
  el.style.display = 'flex';
  el.className = 'dl-banner' + (LAST_DL_BANNER.kind === 'done' ? ' done' : (LAST_DL_BANNER.kind === 'err' ? ' err' : ''));
  const pct = LAST_DL_BANNER.pct;
  const barHtml = LAST_DL_BANNER.kind === 'downloading'
    ? `<div class="dl-bar-track"><div class="dl-bar-fill" style="width:${pct !== null ? Math.max(4, Math.min(100, pct)) : 35}%"></div></div>`
    : '';
  el.innerHTML = `
    <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap">
      <strong>${escHtml(LAST_DL_BANNER.text)}</strong>
      <span style="font-size:12px;opacity:0.88">${escHtml(LAST_DL_BANNER.detail || '')}</span>
    </div>
    ${barHtml}
  `;
}

function startProgressTracking(fallbackTitle) {
  ACTIVE_DL_FALLBACK_TITLE = fallbackTitle || '正在处理中...';
}

function stopProgressTracking() {
  ACTIVE_DL_FALLBACK_TITLE = '';
}

function renderMirrorCard() {
  const m = (CATALOG && CATALOG.mirror) || { preset: 'github', proxy_prefix: '', custom_raw_base_url: '', custom_release_base_url: '', fallback_to_github: true };
  const sel = document.getElementById('mirrorPresetSelect');
  const chk = document.getElementById('mirrorFallbackChk');
  const pIn = document.getElementById('mirrorProxyInput');
  const rIn = document.getElementById('mirrorRawInput');
  const relIn = document.getElementById('mirrorReleaseInput');
  const hint = document.getElementById('mirrorEffectiveHint');
  if (!sel) return;
  if (document.activeElement !== sel) sel.value = m.preset || 'github';
  if (chk && document.activeElement !== chk) chk.checked = m.fallback_to_github !== false;
  if (pIn && document.activeElement !== pIn) pIn.value = m.proxy_prefix || '';
  if (rIn && document.activeElement !== rIn) rIn.value = m.custom_raw_base_url || '';
  if (relIn && document.activeElement !== relIn) relIn.value = m.custom_release_base_url || '';
  updateMirrorRowVisibility();
  if (hint && CATALOG) {
    hint.textContent = `当前 Raw: ${CATALOG.raw_base_url || ''}  |  Release: ${CATALOG.release_base_url || ''}`;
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

function onMirrorPresetChange() {
  updateMirrorRowVisibility();
  saveMirrorConfig(true);
}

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
    const res = await fetch('/api/mirror', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    const data = await res.json();
    if (data.ok) {
      if (data.catalog) CATALOG = data.catalog;
      renderMirrorCard();
      setSyncStateUI('synced');
      if (!silent) toast('镜像源配置已实时生效');
    } else {
      setSyncStateUI('error', data.error || '镜像源同步失败');
      toast(data.error || '镜像源同步失败', true);
    }
  } catch (e) {
    setSyncStateUI('error', e.message);
    toast('镜像源同步请求失败: ' + e.message, true);
  }
}

async function toggleEmojiPack(relPath, enable, force = false, downloaded = false) {
  const isDl = enable && (!!force || !downloaded);
  return callResourceAction(
    '/api/packs/emoji',
    { path: relPath, enable, force: !!force },
    enable
      ? (force ? '正在更新 Emoji 映射表...' : (isDl ? '正在下载并启用 Emoji 映射表...' : '正在启用本地 Emoji 映射表...'))
      : '正在停用 Emoji 映射表...',
    enable ? 'Emoji 候选映射表已启用' : 'Emoji 候选映射表已停用',
    isDl
  );
}

async function syncRemotePacks() {
  const key = '__sync__';
  if (ACTIVE_DOWNLOADS.has(key)) return;
  ACTIVE_DOWNLOADS.add(key);
  const btn = document.getElementById('syncRemoteBtn');
  if (btn) { btn.disabled = true; btn.textContent = '正在检查更新...'; }
  LAST_DL_BANNER = { kind: 'downloading', text: '正在检查云端资源清单更新...', pct: null, detail: '连接中...' };
  renderDownloadBanner();
  startProgressTracking('正在同步云端清单...');
  try {
    const res = await fetch('/api/packs/sync', { method: 'POST' });
    const data = await res.json();
    if (data.ok) {
      if (data.presets) PRESETS = data.presets;
      if (data.catalog) CATALOG = data.catalog;
      if (data.stats) STATS = data.stats;
      const updCnt = (CATALOG && CATALOG.updates_available) || 0;
      const msg = updCnt > 0 ? `清单已更新：发现 ${updCnt} 项云端资源可更新` : '清单已同步：本地已下载资源均为最新版';
      LAST_DL_BANNER = { kind: 'done', text: '✓ ' + msg, pct: 100, detail: '' };
      renderAll();
      toast(msg);
    } else {
      const err = data.error || '同步失败';
      LAST_DL_BANNER = { kind: 'err', text: '✗ 同步失败', pct: null, detail: err };
      renderDownloadBanner();
      toast(err, true);
    }
  } catch (e) {
    LAST_DL_BANNER = { kind: 'err', text: '✗ 同步请求失败', pct: null, detail: e.message };
    renderDownloadBanner();
    toast('同步请求失败: ' + e.message, true);
  } finally {
    ACTIVE_DOWNLOADS.delete(key);
    if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
    if (btn) { btn.disabled = false; btn.textContent = '检查云端更新 / 刷新清单'; }
    renderDictPacks();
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
    if (k && !seenNg.has(k)) {
      seenNg.add(k);
      ngCombined.push(it);
    }
  }
  pushIf('core', ngCombined);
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
  const counts = { core: 0, schemes: 0, domains: 0, games: 0, mounted: 0 };
  for (const it of (updatables || [])) {
    if (counts[it.subTab] !== undefined) counts[it.subTab] += 1;
  }
  const labels = {
    core: '核心词库与语言模型',
    schemes: '双拼 / 映射 / 布局',
    domains: '领域词典包',
    games: '游戏黑话词典',
    mounted: '已挂载与自定义',
  };
  document.querySelectorAll('#packsSubTabs button[data-sub]').forEach(btn => {
    const sub = btn.getAttribute('data-sub');
    const c = counts[sub] || 0;
    const base = labels[sub] || btn.textContent;
    btn.innerHTML = c > 0
      ? `${escHtml(base)} <span style="display:inline-block;margin-left:4px;padding:0 5px;border-radius:999px;background:#f59e0b;color:#fff;font-size:10.5px;font-weight:700;line-height:1.45">${c}</span>`
      : escHtml(base);
  });
}

function locateNextUpdate() {
  const items = collectUpdatableItems();
  if (!items.length) {
    toast('当前没有可更新的云端资源');
    return;
  }
  UPDATE_LOCATE_IDX = (UPDATE_LOCATE_IDX + 1) % items.length;
  const target = items[UPDATE_LOCATE_IDX];
  switchTab('packs');
  setPacksSubTab(target.subTab);
  if (target.subTab === 'domains') {
    const inp = document.getElementById('domainSearchInput');
    if (inp && inp.value.trim()) {
      inp.value = '';
      renderDictPacks();
    }
  } else if (target.subTab === 'games') {
    const inp = document.getElementById('gameSearchInput');
    if (inp && inp.value.trim()) {
      inp.value = '';
      renderDictPacks();
    }
  }
  requestAnimationFrame(() => {
    const panel = document.getElementById('packsPanel-' + target.subTab);
    if (!panel) return;
    let el = null;
    for (const cand of panel.querySelectorAll('[data-update-path]')) {
      if (cand.getAttribute('data-update-path') === target.path) {
        el = cand;
        break;
      }
    }
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
      el.classList.remove('update-locate-flash');
      void el.offsetWidth;
      el.classList.add('update-locate-flash');
      setTimeout(() => el.classList.remove('update-locate-flash'), 2400);
    }
    toast(`已定位更新 (${UPDATE_LOCATE_IDX + 1}/${items.length}): ${target.title}`);
  });
}

async function callResourceAction(url, payload, pendingMsg, okMsg, isDownload = true) {
  const lockKey = String(payload.path || payload.id || payload._lock || url).replace(/\\/g, '/');
  if (ACTIVE_DOWNLOADS.has(lockKey) || ACTIVE_LOCAL_OPS.has(lockKey)) return false;
  if (isDownload) {
    ACTIVE_DOWNLOADS.add(lockKey);
    LAST_DL_BANNER = { kind: 'downloading', text: pendingMsg || '正在下载并应用资源...', pct: null, detail: lockKey };
    renderDictPacks();
    startProgressTracking(pendingMsg || '正在处理中...');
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
      if (isDownload) {
        LAST_DL_BANNER = { kind: 'done', text: '✓ ' + (okMsg || '操作已完成'), pct: 100, detail: lockKey };
        ACTIVE_DOWNLOADS.delete(lockKey);
        if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
      } else {
        ACTIVE_LOCAL_OPS.delete(lockKey);
      }
      renderAll();
      toast(okMsg);
      runSandbox();
      return true;
    } else {
      const err = data.error || '操作失败';
      if (isDownload) {
        LAST_DL_BANNER = { kind: 'err', text: '✗ 操作失败', pct: null, detail: err };
        ACTIVE_DOWNLOADS.delete(lockKey);
        if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
      } else {
        ACTIVE_LOCAL_OPS.delete(lockKey);
      }
      renderDictPacks();
      toast(err, true);
      return false;
    }
  } catch (e) {
    if (isDownload) {
      LAST_DL_BANNER = { kind: 'err', text: '✗ 请求失败', pct: null, detail: e.message };
      ACTIVE_DOWNLOADS.delete(lockKey);
      if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
    } else {
      ACTIVE_LOCAL_OPS.delete(lockKey);
    }
    renderDictPacks();
    toast('请求失败: ' + e.message, true);
    return false;
  }
}

function toggleBaseDict(path, kind, enable, force = false, downloaded = false) {
  const isDl = enable && (!!force || !downloaded);
  callResourceAction(
    '/api/packs/base_dict',
    { path, kind, enable, force: !!force },
    force
      ? '正在从 GitHub 更新基础词库并重载...'
      : (isDl ? '正在下载并重载基础词库（大词库首次编译需数秒）...' : (enable ? '正在重载本地基础词库...' : '正在移出词库并重载...')),
    force
      ? '基础词库已更新至最新版并重载！'
      : (enable ? '基础词库已启用并完成重载！' : '已从配置移出该词库'),
    isDl
  );
}

function configNgram(path, slot, enable, force = false, downloaded = false) {
  const isDl = enable && (!!force || !downloaded);
  callResourceAction(
    '/api/packs/ngram',
    { path, slot, enable, force: !!force },
    force
      ? '正在从 GitHub Releases 更新 N-gram 语言模型（约 47~57 MB，请稍候）...'
      : (isDl ? '正在从 GitHub Releases 下载 N-gram 语言模型（约 47~57 MB，请稍候）...' : (enable ? '正在加载本地语言模型...' : '正在停用语言模型并重载...')),
    force
      ? 'N-gram 语言模型已更新至最新版并重载！'
      : (enable ? 'N-gram 语言模型已启用并重载生效！' : '已停用该语言模型'),
    isDl
  );
}

function downloadPackAsset(path, force) {
  callResourceAction(
    '/api/packs/download',
    { path, force: !!force },
    force ? '正在从 GitHub 拉取最新文件...' : '正在从 GitHub 下载资源文件（请稍候）...',
    force ? '已更新至云端最新版！' : '资源文件已下载至本地 packs 目录！',
    true
  );
}

function applySpPack(id, path, force, downloaded = false) {
  const isDl = !!force || !downloaded;
  callResourceAction('/api/packs/apply_shuangpin', { id, path, force: !!force }, isDl ? '正在下载并应用双拼方案...' : '正在应用本地双拼方案...', '已应用双拼方案: ' + id, isDl);
}

function applyNumPack(path, force, downloaded = false) {
  const isDl = !!force || !downloaded;
  callResourceAction('/api/packs/apply_number_map', { path, force: !!force }, isDl ? '正在下载并应用数字映射...' : '正在应用本地数字映射...', '已应用数字键位映射！', isDl);
}

function applySymPack(path, force, downloaded = false) {
  const isDl = !!force || !downloaded;
  callResourceAction('/api/packs/apply_symbol_map', { path, force: !!force }, isDl ? '正在下载并应用符号映射...' : '正在应用本地符号映射...', '已应用符号映射表！', isDl);
}

function applyLayoutPack(id, path, force, downloaded = false) {
  const isDl = !!force || !downloaded;
  callResourceAction('/api/packs/apply_layout', { id, path, force: !!force }, isDl ? '正在下载并应用空间键盘布局...' : '正在应用本地空间键盘布局...', '已应用键盘布局: ' + id, isDl);
}

function clearSpPack() {
  callResourceAction('/api/packs/clear_shuangpin', { _lock: 'clear_shuangpin' }, '正在停用双拼方案...', '已停用当前双拼方案', false);
}

function clearNumPack() {
  callResourceAction('/api/packs/clear_number_map', { _lock: 'clear_number_map' }, '正在停用数字映射...', '已停用数字键位映射', false);
}

function clearSymPack() {
  callResourceAction('/api/packs/clear_symbol_map', { _lock: 'clear_symbol_map' }, '正在停用符号映射...', '已停用符号映射表', false);
}

function clearLayoutPack() {
  callResourceAction('/api/packs/clear_layout', { _lock: 'clear_layout' }, '正在停用键盘布局...', '已停用当前空间键盘布局', false);
}

function deleteLocalAsset(path) {
  if (!confirm('确定删除本地缓存文件 ' + path + '？')) return;
  callResourceAction('/api/packs/delete', { path }, '', '已删除本地缓存文件', false);
}

async function mountCatalogPack(id, path, alreadyDownloaded, includeExtends = false) {
  const boost = (CFG.dict_packs && CFG.dict_packs.default_boost) || 3.6;
  if (!alreadyDownloaded) toast(`正在从 GitHub 拉取并挂载 ${id}...`);
  await callPackApi('/api/packs/add', { id, path, boost, include_extends: !!includeExtends }, includeExtends ? `已挂载 ${id} 及推荐品类大类！` : `已挂载词典包: ${id}`);
}

async function mountCustomPack() {
  const id = document.getElementById('customPackId').value.trim();
  const path = document.getElementById('customPackPath').value.trim();
  const boost = +document.getElementById('customPackBoost').value || 3.6;
  if (!id || !path) return toast('请填写包 ID 与文件路径', true);
  const ok = await callPackApi('/api/packs/add', { id, path, boost }, `已热挂载词典包: ${id}`);
  if (ok) {
    document.getElementById('customPackId').value = '';
    document.getElementById('customPackPath').value = '';
  }
}

async function removePack(id) {
  await callPackApi('/api/packs/remove', { id }, `已卸载词典包: ${id}`);
}

async function togglePack(id, enabled) {
  await callPackApi('/api/packs/toggle', { id, enabled }, enabled ? `已启用词典包: ${id}` : `已停用词典包: ${id}`);
}

async function updatePackBoost(id, boost) {
  await callPackApi('/api/packs/boost', { id, boost }, `已更新 ${id} Boost = ${boost}`);
}

async function reloadOnePack(id, refreshRemote) {
  if (refreshRemote) toast(`正在从 GitHub 拉取更新 ${id}...`);
  await callPackApi('/api/packs/reload', { id, refresh_remote: !!refreshRemote }, refreshRemote ? `已从 GitHub 更新并重载: ${id}` : `已热重载词典包: ${id}`);
}

async function reloadAllPacks(refreshRemote) {
  if (refreshRemote) toast('正在从 GitHub 拉取更新全部词典包...');
  await callPackApi('/api/packs/reload', { refresh_remote: !!refreshRemote }, '已热重载全部外部词典包');
}

async function callPackApi(url, payload, okMsg) {
  const lockKey = String(payload.path || payload.id || url).replace(/\\/g, '/');
  if (ACTIVE_DOWNLOADS.has(lockKey)) return false;
  ACTIVE_DOWNLOADS.add(lockKey);
  LAST_DL_BANNER = { kind: 'downloading', text: '正在处理词典包...', pct: null, detail: lockKey };
  renderDictPacks();
  startProgressTracking('正在下载或重载词典包...');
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
      if (data.catalog) CATALOG = data.catalog;
      LAST_DL_BANNER = { kind: 'done', text: '✓ ' + (okMsg || '词典包操作成功'), pct: 100, detail: lockKey };
      ACTIVE_DOWNLOADS.delete(lockKey);
      if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
      renderDictPacks();
      refreshRawJson();
      markDirty();
      toast(okMsg);
      runSandbox();
      return true;
    } else {
      const err = data.error || '操作失败';
      LAST_DL_BANNER = { kind: 'err', text: '✗ 词典包操作失败', pct: null, detail: err };
      ACTIVE_DOWNLOADS.delete(lockKey);
      if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
      renderDictPacks();
      toast(err, true);
      return false;
    }
  } catch (e) {
    LAST_DL_BANNER = { kind: 'err', text: '✗ 请求失败', pct: null, detail: e.message };
    ACTIVE_DOWNLOADS.delete(lockKey);
    if (ACTIVE_DOWNLOADS.size === 0) stopProgressTracking();
    renderDictPacks();
    toast('请求失败: ' + e.message, true);
    return false;
  }
}

function renderDicts() {
  const dr = document.getElementById('dirPathsRow');
  const dInput = document.getElementById('userDataDirInput');
  if (STATS) {
    if (dr) {
      dr.innerHTML = `
        <span class="stat-badge">程序安装目录 <strong>${escHtml(STATS.install_dir || '')}</strong></span>
        <span class="stat-badge">用户数据目录 <strong>${escHtml(STATS.user_data_dir || '')}</strong></span>
      `;
    }
    if (dInput && !dInput.matches(':focus')) {
      dInput.value = STATS.user_data_dir || '';
    }
  }
  const sr = document.getElementById('statsRow');
  if (STATS) {
    sr.innerHTML = `
      <span class="stat-badge">中文词条 <strong>${STATS.lexicon.zh_words.toLocaleString()}</strong></span>
      <span class="stat-badge">英文词条 <strong>${STATS.lexicon.en_words.toLocaleString()}</strong></span>
      <span class="stat-badge">词级 3-gram <strong>${STATS.word_lm.trigrams.toLocaleString()}</strong></span>
      <span class="stat-badge">字级 3-gram <strong>${STATS.char_lm ? STATS.char_lm.trigrams.toLocaleString() : 0}</strong></span>
      <span class="stat-badge">扩展包根目录 <strong>${escHtml(STATS.packs_root || '')}</strong></span>
      <span class="stat-badge">配置文件 <strong>${escHtml(STATS.config_path)}</strong></span>
    `;
  }
  const el = document.getElementById('dictFields');
  el.innerHTML = '';
  const cleanP = s => String(s || '').trim().replace(/^["']+|["']+$/g, '').trim();
  const addRow = (label, hint, value, onChange, opts = {}) => {
    const type = opts.type || 'text';
    const row = document.createElement('div');
    row.className = 'field-row';
    const browseHtml = opts.filter
      ? `<button class="btn btn-sm" type="button">${opts.append ? '+ 浏览追加' : '浏览...'}</button>`
      : '';
    row.innerHTML = `<div><div class="field-label">${label}</div><div class="field-hint">${hint}</div></div>
      <div style="display:flex;gap:6px;align-items:center">
        <input type="${type}" value="${escAttr(value)}" style="width:340px" />
        ${browseHtml}
      </div>`;
    const inp = row.querySelector('input');
    inp.oninput = () => { onChange(inp.value); };
    inp.onchange = () => { onChange(inp.value); markDirty(0); };
    if (opts.filter) {
      row.querySelector('button').onclick = async () => {
        const picked = await pickNativePath(false, opts.title || label, opts.filter, cleanP(inp.value.split(',')[0] || ''));
        if (!picked) return;
        if (opts.append) {
          const items = inp.value.split(',').map(cleanP).filter(Boolean);
          if (!items.some(x => x.toLowerCase() === picked.toLowerCase())) items.push(picked);
          inp.value = items.join(', ');
        } else {
          inp.value = picked;
        }
        onChange(inp.value);
        markDirty(0);
      };
    }
    el.appendChild(row);
  };
  addRow('中文词库列表 (zh_dicts)', '支持任意本机绝对路径（逗号分隔，.tsv / Rime .dict.yaml）', (CFG.zh_dicts || []).join(', '), v => {
    CFG.zh_dicts = v.split(',').map(cleanP).filter(Boolean);
  }, { filter: 'dict', append: true, title: '选择本地中文基础词库' });
  addRow('英文词库列表 (en_dicts)', '支持任意本机绝对路径（逗号分隔）', (CFG.en_dicts || []).join(', '), v => {
    CFG.en_dicts = v.split(',').map(cleanP).filter(Boolean);
  }, { filter: 'dict', append: true, title: '选择本地英文基础词库' });
  addRow('词级 3-gram 二进制模型 (lm_bin)', '支持任意本机绝对路径；留空则回退至文本语料', CFG.lm_bin || '', v => {
    CFG.lm_bin = cleanP(v) || null;
  }, { filter: 'ngram', title: '选择本地词级 3-gram 模型 (.bin)' });
  addRow('字级 3-gram 二进制模型 (char_lm_bin)', '支持任意本机绝对路径；留空则关闭字级 3-gram', CFG.char_lm_bin || '', v => {
    CFG.char_lm_bin = cleanP(v) || null;
  }, { filter: 'ngram', title: '选择本地字级 3-gram 模型 (.bin)' });
  addRow('回退文本语料路径 (corpus_path)', '无二进制模型时加载的本地文本语料', CFG.corpus_path || '', v => {
    CFG.corpus_path = cleanP(v) || null;
  }, { filter: 'corpus', title: '选择本地回退文本语料 (.txt)' });
  addRow('简拼词频门槛 (jianpin_min_freq)', '过滤低频词减少简拼噪声', CFG.jianpin_min_freq, v => {
    CFG.jianpin_min_freq = Math.max(0, Math.round(+v || 0));
  }, { type: 'number' });

  // Sync local N-gram preview inputs on Resource Center core tab
  const lmInp = document.getElementById('localLmBinInput');
  if (lmInp && !lmInp.matches(':focus')) lmInp.value = CFG.lm_bin || '';
  const clmInp = document.getElementById('localCharLmBinInput');
  if (clmInp && !clmInp.matches(':focus')) clmInp.value = CFG.char_lm_bin || '';
}

async function pickNativePath(isFolder, title, filter = 'all', initial = '') {
  try {
    const res = await fetch(isFolder ? '/api/pick_folder' : '/api/pick_file', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ title, filter, initial }),
    });
    const data = await res.json();
    if (data.ok && data.path) return data.path;
    if (data.error) toast(data.error, true);
  } catch (e) {
    toast('打开系统文件选择器失败: ' + e.message, true);
  }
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
  if (!p) return toast('请先选择或输入本地词库文件路径', true);
  const key = kind === 'en' ? 'en_dicts' : 'zh_dicts';
  const prev = [...(CFG[key] || [])];
  if (!CFG[key].some(x => x.toLowerCase() === p.toLowerCase())) {
    CFG[key].push(p);
  }
  const ok = await saveConfig(true);
  if (ok) {
    if (inp) inp.value = '';
  } else {
    CFG[key] = prev;
    renderDicts();
  }
}

async function setLocalNgram(slot, inputId) {
  const inp = document.getElementById(inputId);
  const p = String(inp?.value || '').trim().replace(/^["']+|["']+$/g, '').trim();
  if (!p) return toast('请先选择或输入本地 N-gram 模型文件路径', true);
  const prev = CFG[slot];
  CFG[slot] = p;
  const ok = await saveConfig(true);
  if (!ok) {
    CFG[slot] = prev;
    renderDicts();
  }
}

function refreshRawJson() {
  document.getElementById('rawJsonBox').value = JSON.stringify(CFG, null, 2);
}

async function applyRawJson() {
  try {
    CFG = JSON.parse(document.getElementById('rawJsonBox').value);
    renderAll();
    await saveConfig(false);
  } catch (e) {
    toast('JSON 语法错误: ' + e.message, true);
  }
}

async function saveConfig(reload) {
  const ep = reload ? '/api/reload' : '/api/config';
  const res = await fetch(ep, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(CFG),
  });
  const data = await res.json();
  if (data.ok) {
    if (data.config) CFG = data.config;
    STATS = data.stats;
    SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
    recordServerInputState(CFG);
    renderAll();
    toast(reload ? '配置已保存并重载词库与模型！' : '配置已实时生效并保存！');
    runSandbox();
    return true;
  } else {
    toast(data.error || '保存失败', true);
    return false;
  }
}

async function resetDefaults() {
  if (!confirm('确定清空全部配置并恢复至初始空白状态？（不会自动下载任何词库或模型，也不会删除已下载的本地 packs 文件）')) return;
  const res = await fetch('/api/reset', { method: 'POST' });
  const data = await res.json();
  if (data.ok) {
    CFG = data.config;
    STATS = data.stats;
    SAVED_CFG_SNAPSHOT = canonicalJson(CFG);
    recordServerInputState(CFG);
    renderAll();
    toast('已清空配置，当前处于初始待配置状态');
  }
}

async function loadUserWords() {
  const res = await fetch('/api/user');
  const data = await res.json();
  const wrap = document.getElementById('userWordsView');
  const items = [];
  (data.zh_words || []).forEach(w => items.push(`<span class="chip">中 <strong>${escHtml(w.word)}</strong> (${escHtml(w.pinyin)})</span>`));
  (data.en_words || []).forEach(w => items.push(`<span class="chip">EN <strong>${escHtml(w.word)}</strong></span>`));
  wrap.innerHTML = items.length ? items.join('') : '<span style="font-size:12.5px;color:var(--muted)">暂无自定义词条</span>';
}

async function addUserZh() {
  const word = document.getElementById('addZhWord').value.trim();
  const pinyin = document.getElementById('addZhPy').value.trim();
  if (!word || !pinyin) return toast('请填写中文词和全拼', true);
  const res = await fetch('/api/user/zh', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ word, pinyin }),
  });
  const data = await res.json();
  if (data.ok) {
    document.getElementById('addZhWord').value = '';
    document.getElementById('addZhPy').value = '';
    toast('已添加中文用户词: ' + word);
    loadUserWords();
  } else toast(data.error || '添加失败', true);
}

async function addUserEn() {
  const word = document.getElementById('addEnWord').value.trim();
  if (!word) return;
  const res = await fetch('/api/user/en', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ word }),
  });
  const data = await res.json();
  if (data.ok) {
    document.getElementById('addEnWord').value = '';
    toast('已添加英文用户词: ' + word);
    loadUserWords();
  }
}

async function resetUserProfile() {
  if (!confirm('确定清空全部用户词典与个性化衰减记录？')) return;
  await fetch('/api/user/reset', { method: 'POST' });
  toast('已清空个性化记录');
  loadUserWords();
}

async function openSoftKb() {
  await fetch('/api/open_soft_keyboard', { method: 'POST' });
}

function changeUserDataDir() {
  const dir = (document.getElementById('userDataDirInput')?.value || '').trim();
  if (!dir) return toast('请输入有效的用户数据目录路径', true);
  callResourceAction('/api/data_dir', { dir }, '正在切换用户数据目录并重载...', '已切换用户数据目录！（旧目录文件已完整保留）');
}

let sbTimer = null;
function runSandbox() {
  clearTimeout(sbTimer);
  sbTimer = setTimeout(async () => {
    const input = document.getElementById('sandboxInput').value;
    const out = document.getElementById('sandboxResults');
    if (STATS && !STATS.ready) {
      out.innerHTML = '<span style="font-size:12px;color:#d97706">当前尚未启用任何词库或映射，请先在「扩展包资源中心」从 GitHub 下载并启用核心资源</span>';
      return;
    }
    if (!input.trim()) {
      out.innerHTML = '<span style="font-size:12px;color:var(--muted)">修改上方任意参数均自动实时生效，此处可即时验证解码效果</span>';
      return;
    }
    const res = await fetch('/api/decode', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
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
    if (!data.ok) {
      out.innerHTML = `<span style="color:var(--danger);font-size:12.5px">${escHtml(data.error)}</span>`;
      return;
    }
    out.innerHTML = (data.candidates || []).map((c, i) => {
      const segs = (c.segments || []).map(s => `${s.text}[${s.channel}${s.is_typo ? ':纠错' : ''}${s.pack_score > 0 ? `+pack:${s.pack_score.toFixed(1)}` : ''}]`).join(' · ');
      const kindMap = { full: '整句', prefixword: '词', singlechar: '单字' };
      const kLbl = kindMap[c.kind] ? `[${kindMap[c.kind]}]` : '';
      return `<span class="cand-pill ${i === 0 ? 'top' : ''}" title="${escAttr(segs)}">
        <span>${i + 1}. ${escHtml(c.text)}</span>
        <span class="cand-score">${kLbl} ${c.score.toFixed(1)}</span>
      </span>`;
    }).join('');
  }, 80);
}

function escHtml(s) {
  return String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
}
function escAttr(s) { return escHtml(s).replace(/'/g, '&#39;'); }
function jsArg(v) { return escAttr(JSON.stringify(v)); }

init();
</script>
</body>
</html>
"##;
