(() => {
  const state = {
    skins: [],
    widgets: [],
    assets: [],
    skin: null,
    surface: 'candidate',
    selectedId: null,
    editorTheme: localStorage.getItem('zime_skin_editor_theme') === 'light' ? 'light' : 'dark',
    darkPreview: false,
    viewMode: 'design', // default to interactive draggable canvas!
    tokenVariant: 'base',
    undoStack: [],
    redoStack: [],
    pendingSnap: null,
    previewTimer: null,
    previewAbort: null,
  };

  const PALETTE = {
    containers: [
      { type: 'row', name: '横排容器', ico: '↔', tpl: { type: 'row', name: '横排容器', layout: { gap: 6, align: 'center', padding: [4, 6, 4, 6] }, children: [] } },
      { type: 'column', name: '竖排容器', ico: '↕', tpl: { type: 'column', name: '竖排容器', layout: { gap: 4, padding: [4, 6, 4, 6] }, children: [] } },
      { type: 'box', name: '色块容器', ico: '□', tpl: { type: 'box', name: '色块', layout: { position: 'absolute', anchor: 'top_right', x: -8, y: -8, width: 42, height: 22 }, style: { background: '$colors.accent_soft', radius: 6 } } },
      { type: 'divider', name: '分隔线', ico: '—', tpl: { type: 'divider', name: '分隔线', layout: { height: 1, margin: [2, 0, 2, 0] }, style: { background: '$colors.divider' } } },
      { type: 'shape', name: '圆点图形', ico: '●', tpl: { type: 'shape', name: '装饰圆点', layout: { position: 'absolute', anchor: 'top_right', x: 6, y: -6, width: 14, height: 14, pointer_events: 'none' }, style: { background: '$colors.accent', radius: 7 }, props: { shape: 'ellipse' } } },
    ],
    media: [
      {
        type: 'svg', name: '动态 SVG', ico: '✦',
        tpl: {
          type: 'svg', name: '动态星标',
          layout: { position: 'absolute', anchor: 'top_right', x: 10, y: -10, width: 24, height: 24, pointer_events: 'none' },
          props: {
            svg: "<svg viewBox='0 0 24 24' xmlns='http://www.w3.org/2000/svg'><path d='M12 2l2.6 6.4L21 11l-6.4 2.6L12 20l-2.6-6.4L3 11l6.4-2.6z' fill='{{accent}}'/></svg>",
            svg_vars: { accent: '$colors.accent' }
          },
          animations: [{ prop: 'rotate', kind: 'linear', from: 0, to: 360, duration_ms: 6000, repeat: true, alternate: false }]
        }
      },
      { type: 'image', name: '静态图片', ico: '图', tpl: { type: 'image', name: '图片挂件', layout: { position: 'absolute', anchor: 'top_right', x: 10, y: -18, width: 38, height: 38, pointer_events: 'none' }, props: { src: '', fit: 'contain' } } },
      { type: 'animated_image', name: '动图挂件', ico: '动', tpl: { type: 'animated_image', name: '动图挂件', layout: { position: 'absolute', anchor: 'top_right', x: 12, y: -24, width: 44, height: 44, pointer_events: 'none' }, props: { src: '', fit: 'contain' } } },
      { type: 'text', name: '文本标签', ico: 'T', tpl: { type: 'text', name: '自定义文本', layout: { height: 20 }, font: { family: '$fonts.main', size: 12, weight: 500, color: '$colors.text_muted' }, props: { text: 'ZIME' } } },
      { type: 'clock', name: '实时时钟', ico: '时', tpl: { type: 'clock', name: '时钟', layout: { height: 20, padding: [0, 6, 0, 6] }, font: { family: '$fonts.main', size: 11.5, weight: 600, color: '$colors.text_muted' }, props: { format: 'HH:mm' } } },
      { type: 'stat', name: '打字统计', ico: '字', tpl: { type: 'stat', name: '打字统计', layout: { height: 20, padding: [0, 6, 0, 6] }, font: { family: '$fonts.main', size: 11.5, weight: 600, color: '$colors.accent_fg' }, props: { stat_key: 'today_chars', text: '{{value}}字' } } },
    ],
    ime: [
      { type: 'scheme_badge', name: '方案徽章', ico: '拼', tpl: { type: 'scheme_badge', name: '方案徽章', layout: { height: 22, padding: [0, 8, 0, 8], min_width: 40 }, style: { background: '$colors.badge_bg', radius: 7 }, font: { family: '$fonts.main', size: 11, weight: 700, color: '$colors.badge_fg', align: 'center' } } },
      { type: 'single_char_badge', name: '单字徽章', ico: '单', tpl: { type: 'single_char_badge', name: '单字徽章', visible: '$state.single_char_only', layout: { height: 22, width: 40 }, style: { background: '$colors.warn_bg', radius: 7 }, font: { family: '$fonts.main', size: 11, weight: 700, color: '$colors.warn_fg', align: 'center' }, props: { text: '单字' } } },
      { type: 'committed_prefix', name: '已上屏前缀', ico: '✓', tpl: { type: 'committed_prefix', name: '已上屏前缀', visible: "$state.committed_prefix != ''", layout: { height: 26 }, font: { family: '$fonts.main', size: 14.5, weight: 600, color: '$colors.committed_fg' } } },
      { type: 'preedit', name: '预编辑串', ico: 'ab', tpl: { type: 'preedit', name: '预编辑串', layout: { height: 26 }, font: { family: '$fonts.main', size: 14.5, weight: 600, color: '$colors.text_secondary' } } },
      { type: 'segment_bar', name: '分段着色', ico: '═', tpl: { type: 'segment_bar', name: '通道分段', layout: { height: 26, gap: 4 }, font: { family: '$fonts.main', size: 14.5, weight: 600 }, props: { underline_height: 1.8 } } },
      { type: 'ai_suggestion', name: 'AI 建议', ico: '✧', tpl: { type: 'ai_suggestion', name: 'AI 建议', visible: "$state.ai_suggestion != ''", layout: { height: 22, padding: [0, 9, 0, 9] }, style: { background: '$colors.accent_soft', border: { width: 1, color: '$colors.accent_border' }, radius: 6 }, font: { family: '$fonts.main', size: 11, weight: 700, color: '$colors.ai_fg', align: 'center' }, props: { text: 'Tab ✦ {{state.ai_suggestion}}' } } },
      { type: 'page_controls', name: '翻页控件', ico: '‹›', tpl: { type: 'page_controls', name: '翻页控件', visible: '$state.total_pages > 1', layout: { height: 22, width: 74 }, font: { family: '$fonts.main', size: 12, weight: 400, color: '$colors.text_muted', align: 'center' } } },
      { type: 'candidate_list', name: '候选词表', ico: '▤', tpl: { type: 'candidate_list', name: '候选词表', layout: { direction: 'horizontal', gap: 6, height: 34 }, props: { show_index: true, index_width: 22 }, font: { family: '$fonts.main', size: 16, weight: 500, color: '$colors.text_primary', enable_color_emoji: true }, style: { radius: 8.5, color: '$colors.text_muted' }, states: { selected: { background: '$colors.accent_pill', color: '$colors.accent_pill_idx', radius: 8.5, font: { color: '$colors.accent_pill_text' } }, hover: { background: '$colors.hover_bg', radius: 8.5 } } } },
    ],
    actions: [
      { type: 'status_toggle', name: '中英开关', ico: '中', tpl: { type: 'status_toggle', name: '中英开关', layout: { width: 28, height: 26 }, style: { radius: 8, background: '$colors.accent_soft' }, font: { family: '$fonts.main', size: 12.5, weight: 700, color: '$colors.accent_fg', align: 'center' }, props: { action: 'toggle_input_mode', label_on: '中', label_off: '英' } } },
      { type: 'button', name: '功能按钮', ico: '◉', tpl: { type: 'button', name: '功能按钮', layout: { width: 26, height: 26 }, style: { radius: 8 }, font: { family: '$fonts.main', size: 13, weight: 500, color: '$colors.text_muted', align: 'center' }, props: { action: 'open_settings', text: '⚙' } } },
    ],
  };

  const $ = (id) => document.getElementById(id);
  const clone = (o) => JSON.parse(JSON.stringify(o));
  const uid = (p = 'n') => `${p}-${Math.random().toString(36).slice(2, 7)}`;

  function toast(msg, isErr = false) {
    const el = $('toast');
    el.textContent = msg;
    el.style.borderColor = isErr ? 'rgba(248,113,113,0.55)' : 'rgba(99,102,241,0.55)';
    el.style.display = 'block';
    clearTimeout(toast._t);
    toast._t = setTimeout(() => { el.style.display = 'none'; }, 2200);
  }

  function pushUndo(explicitSnap = null) {
    if (!state.skin) return;
    const snap = explicitSnap !== null ? explicitSnap : JSON.stringify(state.skin);
    if (state.undoStack.length && state.undoStack[state.undoStack.length - 1] === snap) return;
    state.undoStack.push(snap);
    if (state.undoStack.length > 50) state.undoStack.shift();
    state.redoStack = [];
  }

  function beginGesture() {
    if (!state.skin || state.pendingSnap !== null) return;
    state.pendingSnap = JSON.stringify(state.skin);
  }

  function commitGesture() {
    if (state.pendingSnap === null || !state.skin) return;
    const now = JSON.stringify(state.skin);
    if (now !== state.pendingSnap) {
      pushUndo(state.pendingSnap);
    }
    state.pendingSnap = null;
  }

  function currentRoot() { return state.skin?.surfaces?.[state.surface]?.root || null; }

  function findNode(root, id, parent = null, idx = -1) {
    if (!root) return null;
    if (root.id === id) return { node: root, parent, idx };
    const kids = root.children || [];
    for (let i = 0; i < kids.length; i++) {
      const hit = findNode(kids[i], id, root, i);
      if (hit) return hit;
    }
    return null;
  }

  function assignIds(node) {
    if (!node.id) node.id = uid(node.type || 'n');
    (node.children || []).forEach(assignIds);
    return node;
  }

  async function api(url, opts = {}) {
    const r = await fetch(url, opts);
    const ct = r.headers.get('content-type') || '';
    return ct.includes('application/json') ? r.json() : r;
  }

  function applyEditorTheme(theme) {
    state.editorTheme = theme === 'light' ? 'light' : 'dark';
    document.body.dataset.theme = state.editorTheme;
    const btn = $('btnEditorTheme');
    if (btn) btn.textContent = state.editorTheme === 'light' ? '深色界面' : '浅色界面';
    try { localStorage.setItem('zime_skin_editor_theme', state.editorTheme); } catch (_) {}
  }

  async function loadInitial() {
    applyEditorTheme(state.editorTheme);
    renderPalette();
    bindEvents();
    const res = await api('/api/skin/list');
    if (!res.ok) return toast('加载皮肤列表失败', true);
    state.skins = res.skins || [];
    state.widgets = res.widgets || [];
    const params = new URLSearchParams(window.location.search);
    const requestedId = (params.get('id') || '').trim();
    const activeId = res.settings?.active_skin_id || 'zime-default-glass';
    const targetId =
      requestedId && state.skins.some(s => s.id === requestedId)
        ? requestedId
        : activeId;
    populateSkinSelect(targetId);
    renderWidgetList();
    await loadSkin(targetId);
  }

  function populateSkinSelect(selectedId) {
    const sel = $('skinSelect');
    sel.innerHTML = '';
    for (const s of state.skins) {
      const opt = document.createElement('option');
      opt.value = s.id;
      opt.textContent = `${s.name}${s.builtin ? ' (内置)' : ''}`;
      if (s.id === selectedId) opt.selected = true;
      sel.appendChild(opt);
    }
  }

  async function loadSkin(id) {
    const res = await api(`/api/skin/get?id=${encodeURIComponent(id)}`);
    if (!res.ok) return toast(res.error || '加载皮肤失败', true);
    state.skin = res.skin;
    state.assets = res.assets || [];
    state.undoStack = [];
    state.redoStack = [];
    state.selectedId = currentRoot()?.id || null;
    syncAllViews();
  }

  function syncAllViews() {
    renderLayerTree();
    renderInspector();
    renderTokens();
    renderAssetList();
    syncJsonEditor();
    renderDesignCanvas();
    if (state.viewMode !== 'design') scheduleD2dPreview();
  }

  function renderPalette() {
    const map = [
      ['paletteContainers', PALETTE.containers],
      ['paletteMedia', PALETTE.media],
      ['paletteIme', PALETTE.ime],
      ['paletteActions', PALETTE.actions],
    ];
    for (const [elId, items] of map) {
      const box = $(elId);
      box.innerHTML = '';
      for (const item of items) {
        const div = document.createElement('div');
        div.className = 'se-pal-item';
        div.draggable = true;
        div.innerHTML = `<span class="se-pal-ico">${item.ico}</span><span>${item.name}</span>`;
        div.addEventListener('dragstart', (e) => {
          e.dataTransfer.setData('application/x-zime-node', JSON.stringify(item.tpl));
        });
        div.addEventListener('click', () => addNodeFromTemplate(item.tpl));
        box.appendChild(div);
      }
    }
  }

  function addNodeFromTemplate(tpl) {
    const root = currentRoot();
    if (!root) return toast('当前表面缺少根节点', true);
    pushUndo();
    const node = assignIds(clone(tpl));
    let target = root;
    if (state.selectedId) {
      const hit = findNode(root, state.selectedId);
      if (hit && ['row', 'column', 'box', 'stack'].includes(hit.node.type)) target = hit.node;
    }
    target.children = target.children || [];
    target.children.push(node);
    state.selectedId = node.id;
    syncAllViews();
    toast(`已添加 ${node.name || node.type}`);
  }

  function renderAssetList() {
    const box = $('assetList');
    box.innerHTML = '';
    if (!state.assets.length) {
      box.innerHTML = '<div class="se-empty">暂无素材，可直接拖入图片/动图/SVG/字体</div>';
      return;
    }
    for (const a of state.assets) {
      const row = document.createElement('div');
      row.className = 'se-asset-item';
      const isVisual = ['image', 'animated_image', 'svg'].includes(a.kind);
      const thumb = isVisual
        ? `<img class="se-asset-thumb" src="/api/skin/asset?id=${encodeURIComponent(state.skin.id)}&path=${encodeURIComponent(a.rel_path)}" />`
        : `<span class="se-pal-ico">Aa</span>`;
      row.innerHTML = `<div style="display:flex;align-items:center;gap:6px;overflow:hidden;min-width:0">${thumb}<span class="se-asset-name" title="${escAttr(a.rel_path)}">${escHtml(a.name)}</span></div><button class="se-btn se-btn-sm">插入</button>`;
      row.querySelector('button').onclick = () => {
        if (a.kind === 'font') {
          const fam = a.name.replace(/\.(ttf|otf)$/i, '');
          pushUndo();
          state.skin.fonts = state.skin.fonts || [];
          state.skin.fonts.push({ family: fam, src: a.rel_path });
          state.skin.tokens = state.skin.tokens || { colors: {}, fonts: {}, numbers: {} };
          state.skin.tokens.fonts.main = fam;
          syncAllViews();
          toast(`已切换主字体: ${fam}`);
        } else {
          addNodeFromTemplate({
            type: a.kind === 'svg' ? 'svg' : a.kind === 'animated_image' ? 'animated_image' : 'image',
            name: a.name,
            layout: { position: 'absolute', anchor: 'top_right', x: 8, y: -18, width: 42, height: 42, pointer_events: 'none' },
            props: { src: a.rel_path, fit: 'contain' },
          });
        }
      };
      box.appendChild(row);
    }
  }

  function renderWidgetList() {
    const box = $('widgetList');
    box.innerHTML = '';
    if (!state.widgets.length) {
      box.innerHTML = '<div class="se-empty">选中图层点击「存组件」或拖入 .json 组件包</div>';
      return;
    }
    for (const w of state.widgets) {
      const row = document.createElement('div');
      row.className = 'se-asset-item';
      row.innerHTML = `<span class="se-asset-name">${escHtml(w.name)}</span><button class="se-btn se-btn-sm">添加</button>`;
      row.querySelector('button').onclick = () => addNodeFromTemplate(w.root);
      box.appendChild(row);
    }
  }

  function renderLayerTree() {
    const box = $('layerTree');
    box.innerHTML = '';
    const root = currentRoot();
    if (!root) {
      box.innerHTML = '<div class="se-empty">该表面暂无内容</div>';
      return;
    }
    function walk(node, depth) {
      const row = document.createElement('div');
      row.className = `se-layer-row${node.id === state.selectedId ? ' selected' : ''}`;
      row.style.paddingLeft = `${7 + depth * 12}px`;
      const isHidden = node.visible === false;
      row.innerHTML = `
        <div class="se-layer-left">
          <span class="se-layer-tag">${escHtml(node.type)}</span>
          <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escHtml(node.name || node.id)}</span>
        </div>
        <button class="se-layer-eye" title="切换显隐">${isHidden ? '○' : '●'}</button>`;
      row.onclick = (e) => {
        if (e.target.classList.contains('se-layer-eye')) return;
        state.selectedId = node.id;
        renderLayerTree();
        renderInspector();
        renderDesignCanvas();
      };
      row.querySelector('.se-layer-eye').onclick = () => {
        pushUndo();
        node.visible = node.visible === false ? true : false;
        syncAllViews();
      };
      box.appendChild(row);
      (node.children || []).forEach((ch) => walk(ch, depth + 1));
    }
    walk(root, 0);
  }

  function renderColorControl(val, onChange) {
    const wrap = document.createElement('div');
    wrap.className = 'se-color-wrap';
    const sw = document.createElement('div');
    sw.className = 'se-color-swatch';
    const tokens = resolveTokens();
    const resolved = resolveColor(val, tokens) || '#6366f1';
    sw.style.background = resolved;
    const cp = document.createElement('input');
    cp.type = 'color';
    cp.value = toHexColor(resolved);
    sw.appendChild(cp);
    const txt = document.createElement('input');
    txt.className = 'se-color-text';
    txt.value = val || '';
    txt.placeholder = '$colors.bg';
    cp.onpointerdown = () => beginGesture();
    cp.oninput = () => {
      beginGesture();
      sw.style.background = cp.value;
      txt.value = cp.value;
      onChange(cp.value, false);
    };
    cp.onchange = () => {
      onChange(cp.value, true);
      commitGesture();
    };
    txt.onchange = () => {
      const r = resolveColor(txt.value, resolveTokens());
      sw.style.background = r || 'transparent';
      cp.value = toHexColor(r);
      pushUndo();
      onChange(txt.value, true);
    };
    wrap.appendChild(sw);
    wrap.appendChild(txt);
    return wrap;
  }

  function renderTokens() {
    const cBox = $('tokenColorsList');
    const fBox = $('tokenFontsList');
    cBox.innerHTML = '';
    fBox.innerHTML = '';
    if (!state.skin) return;
    state.skin.tokens = state.skin.tokens || { colors: {}, fonts: {}, numbers: {} };
    state.skin.variants = state.skin.variants || {};
    const target = state.tokenVariant === 'dark'
      ? (state.skin.variants.dark = state.skin.variants.dark || { colors: {}, fonts: {}, numbers: {} })
      : state.skin.tokens;

    for (const k of Object.keys(state.skin.tokens.colors || {})) {
      const val = target.colors?.[k] ?? state.skin.tokens.colors[k] ?? '#ffffff';
      const row = document.createElement('div');
      row.className = 'se-token-row';
      const lbl = document.createElement('span');
      lbl.className = 'se-token-key';
      lbl.textContent = k;
      lbl.title = k;
      row.appendChild(lbl);
      row.appendChild(renderColorControl(val, (nv, commit) => {
        target.colors = target.colors || {};
        target.colors[k] = nv;
        renderDesignCanvas();
        if (commit) { syncJsonEditor(); if (state.viewMode !== 'design') scheduleD2dPreview(); }
      }));
      cBox.appendChild(row);
    }
    for (const k of Object.keys(state.skin.tokens.fonts || {})) {
      const val = state.skin.tokens.fonts[k];
      const row = document.createElement('div');
      row.className = 'se-token-row';
      row.innerHTML = `<span class="se-token-key">${escHtml(k)}</span><input class="se-input" value="${escAttr(val)}" />`;
      row.querySelector('input').onchange = (e) => {
        pushUndo();
        state.skin.tokens.fonts[k] = e.target.value;
        syncJsonEditor();
        if (state.viewMode !== 'design') scheduleD2dPreview();
      };
      fBox.appendChild(row);
    }
  }

  function numTag(label, id, val, placeholder = '') {
    return `<div class="se-num-tag"><span>${label}</span><input class="se-input" type="number" step="1" id="${id}" value="${val ?? ''}" placeholder="${placeholder}"/></div>`;
  }

  function renderInspector() {
    const body = $('inspectorBody');
    const root = currentRoot();
    const hit = state.selectedId ? findNode(root, state.selectedId) : null;
    if (!hit) {
      $('inspectorTitle').textContent = '属性检查器';
      $('inspectorType').textContent = '未选中';
      body.innerHTML = '<div class="se-empty">点击画布或图层树中的控件开始编辑</div>';
      return;
    }
    const n = hit.node;
    n.layout = n.layout || {};
    n.style = n.style || {};
    n.font = n.font || {};
    n.props = n.props || {};
    n.animations = n.animations || [];

    $('inspectorTitle').textContent = n.name || n.id;
    $('inspectorType').textContent = n.type;

    const pad = n.layout.padding || [0, 0, 0, 0];
    const visStr = typeof n.visible === 'boolean' ? String(n.visible) : (n.visible ?? 'true');
    const isAbs = n.layout.position === 'absolute';
    const isRoot = !hit.parent;
    const radVal = typeof n.style.radius === 'number' ? n.style.radius : (Array.isArray(n.style.radius) ? n.style.radius[0] : 0);
    const opVal = n.style.opacity ?? 1;
    const rotVal = n.layout.rotate ?? 0;

    body.innerHTML = `
      <div class="se-card">
        <div class="se-card-title"><span>基础</span></div>
        <div class="se-field"><label>名称</label><input class="se-input" id="ip-name" value="${escAttr(n.name || '')}"/></div>
        <div class="se-field"><label>显隐条件</label><input class="se-input" id="ip-visible" value="${escAttr(visStr)}" placeholder="true / false / $state.xxx"/></div>
        <div class="se-field"><label>鼠标交互</label><select class="se-select" id="ip-pe">
          <option value="auto" ${n.layout.pointer_events !== 'none' ? 'selected' : ''}>正常可点击</option>
          <option value="none" ${n.layout.pointer_events === 'none' ? 'selected' : ''}>鼠标穿透</option>
        </select></div>
      </div>

      <div class="se-card">
        <div class="se-card-title"><span>位置与尺寸</span></div>
        ${!isRoot ? `
        <div class="se-seg" id="posModeSeg">
          <button class="se-seg-btn ${!isAbs ? 'active' : ''}" data-pos="flow">流式排序</button>
          <button class="se-seg-btn ${isAbs ? 'active' : ''}" data-pos="absolute">自由定位</button>
        </div>` : ''}
        ${isAbs ? `
        <div class="se-field"><label>锚点</label><select class="se-select" id="ip-anchor">
          ${[['top_left','左上'],['top_center','上中'],['top_right','右上'],['center_left','左中'],['center','居中'],['center_right','右中'],['bottom_left','左下'],['bottom_center','下中'],['bottom_right','右下']]
            .map(([a,lbl]) => `<option value="${a}" ${(n.layout.anchor||'top_left')===a?'selected':''}>${lbl}</option>`).join('')}
        </select></div>
        <div class="se-field"><label>偏移</label><div class="se-row2">${numTag('X','ip-x',n.layout.x ?? 0)}${numTag('Y','ip-y',n.layout.y ?? 0)}</div></div>
        ` : ''}
        <div class="se-field"><label>尺寸</label><div class="se-row2">${numTag('W','ip-w',n.layout.width,'自动')}${numTag('H','ip-h',n.layout.height,'自动')}</div></div>
        <div class="se-field"><label>内边距</label><div class="se-row4">
          ${numTag('上','ip-pt',pad[0])}${numTag('右','ip-pr',pad[1])}${numTag('下','ip-pb',pad[2])}${numTag('左','ip-pl',pad[3])}
        </div></div>
        <div class="se-field"><label>间距</label><input class="se-input" type="number" id="ip-gap" value="${n.layout.gap ?? ''}" placeholder="0"/></div>
        <div class="se-field"><label>旋转</label><div class="se-range-wrap"><input class="se-range" type="range" min="-180" max="180" step="1" id="ip-rot" value="${rotVal}"/><input class="se-range-input" type="number" step="1" min="-360" max="360" id="ip-rot-v" value="${rotVal}"/><span class="se-range-unit">°</span></div></div>
        ${n.type === 'candidate_list' ? `<div class="se-field"><label>排列</label><select class="se-select" id="ip-dir"><option value="horizontal" ${n.layout.direction !== 'vertical' ? 'selected' : ''}>横向排列</option><option value="vertical" ${n.layout.direction === 'vertical' ? 'selected' : ''}>竖向排列</option></select></div>` : ''}
      </div>

      <div class="se-card">
        <div class="se-card-title"><span>外观</span></div>
        <div class="se-field"><label>背景</label><div id="ip-bg-slot"></div></div>
        <div class="se-field"><label>圆角</label><div class="se-range-wrap"><input class="se-range" type="range" min="0" max="32" step="0.5" id="ip-rad" value="${radVal}"/><input class="se-range-input" type="number" step="0.5" min="0" max="100" id="ip-rad-v" value="${radVal}"/></div></div>
        <div class="se-field"><label>透明</label><div class="se-range-wrap"><input class="se-range" type="range" min="0" max="1" step="0.01" id="ip-op" value="${opVal}"/><input class="se-range-input" type="number" step="0.01" min="0" max="1" id="ip-op-v" value="${Number(opVal).toFixed(2)}"/></div></div>
        <div class="se-field"><label>边框宽</label><div class="se-range-wrap"><input class="se-range" type="range" min="0" max="6" step="0.5" id="ip-bw" value="${n.style.border?.width ?? 0}"/><input class="se-range-input" type="number" step="0.5" min="0" max="20" id="ip-bw-v" value="${n.style.border?.width ?? 0}"/></div></div>
        <div class="se-field"><label>边框色</label><div id="ip-bc-slot"></div></div>
      </div>

      <div class="se-card">
        <div class="se-card-title"><span>字体</span></div>
        <div class="se-field"><label>字体族</label><input class="se-input" id="ip-ff" value="${escAttr(n.font.family ?? '')}" placeholder="$fonts.main"/></div>
        <div class="se-field"><label>字号/重</label><div class="se-row2">${numTag('S','ip-fs',n.font.size,'14')}${numTag('W','ip-fw',n.font.weight,'500')}</div></div>
        <div class="se-field"><label>文字色</label><div id="ip-fc-slot"></div></div>
        <div class="se-field"><label>对齐</label><select class="se-select" id="ip-fa">
          <option value="" ${!n.font.align ? 'selected' : ''}>默认</option>
          <option value="left" ${n.font.align === 'left' ? 'selected' : ''}>左对齐</option>
          <option value="center" ${n.font.align === 'center' ? 'selected' : ''}>居中</option>
          <option value="right" ${n.font.align === 'right' ? 'selected' : ''}>右对齐</option>
        </select></div>
      </div>

      <div class="se-card">
        <div class="se-card-title"><span>内容与交互</span></div>
        <div class="se-field"><label>文本</label><input class="se-input" id="ip-text" value="${escAttr(n.props.text ?? '')}" placeholder="静态或 {{变量}}"/></div>
        <div class="se-field"><label>资源</label><input class="se-input" id="ip-src" value="${escAttr(n.props.src ?? '')}" placeholder="assets/xxx.svg"/></div>
        <div class="se-field"><label>动作</label><input class="se-input" id="ip-action" value="${escAttr(n.props.action ?? '')}" placeholder="toggle_input_mode"/></div>
        ${(n.type === 'svg' || n.props.svg) ? `
        <div class="se-field-col"><label>动态 SVG 源码（支持 {{变量}}）</label><textarea class="se-textarea" rows="4" id="ip-svg">${escHtml(n.props.svg ?? '')}</textarea></div>
        <div class="se-field-col"><label>SVG 变量 JSON</label><input class="se-input" id="ip-svgvars" value="${escAttr(JSON.stringify(n.props.svg_vars || {}))}"/></div>
        ` : ''}
      </div>

      <div class="se-card">
        <div class="se-card-title">
          <span>动画</span>
          <button class="se-btn se-btn-sm" id="btnAddAnim">＋ 添加</button>
        </div>
        <div id="animList"></div>
      </div>
    `;

    // Mount sleek custom color controls (undo already handled by renderColorControl)
    $('ip-bg-slot').appendChild(renderColorControl(typeof n.style.background === 'string' ? n.style.background : '', (v, commit) => {
      n.style.background = v || undefined;
      renderDesignCanvas();
      if (commit) { syncJsonEditor(); if (state.viewMode !== 'design') scheduleD2dPreview(); }
    }));
    $('ip-bc-slot').appendChild(renderColorControl(n.style.border?.color || '', (v, commit) => {
      const w = Number($('ip-bw').value) || 0;
      n.style.border = w > 0 && v ? { width: w, color: v } : undefined;
      renderDesignCanvas();
      if (commit) { syncJsonEditor(); if (state.viewMode !== 'design') scheduleD2dPreview(); }
    }));
    $('ip-fc-slot').appendChild(renderColorControl(n.font.color || '', (v, commit) => {
      n.font.color = v || undefined;
      renderDesignCanvas();
      if (commit) { syncJsonEditor(); if (state.viewMode !== 'design') scheduleD2dPreview(); }
    }));

    // Position mode toggle (flow <-> absolute)
    document.querySelectorAll('#posModeSeg .se-seg-btn').forEach(btn => {
      btn.onclick = () => {
        pushUndo();
        n.layout.position = btn.dataset.pos;
        if (n.layout.position === 'absolute') {
          n.layout.anchor = n.layout.anchor || 'top_right';
          n.layout.x = n.layout.x ?? 8;
          n.layout.y = n.layout.y ?? -8;
        }
        syncAllViews();
      };
    });

    const bind = (id, fn) => {
      const el = $(id);
      if (!el) return;
      el.onchange = () => { pushUndo(); fn(el.value); syncJsonEditor(); renderLayerTree(); renderDesignCanvas(); if (state.viewMode !== 'design') scheduleD2dPreview(); };
    };
    const bindRange = (id, numId, fmtVal, fn) => {
      const slider = $(id);
      const numInput = $(numId);
      if (!slider || !numInput) return;
      slider.onpointerdown = () => beginGesture();
      slider.oninput = () => {
        beginGesture();
        const v = Number(slider.value);
        numInput.value = fmtVal(v);
        fn(v);
        renderDesignCanvas();
      };
      slider.onchange = () => {
        commitGesture();
        syncJsonEditor();
        if (state.viewMode !== 'design') scheduleD2dPreview();
      };
      numInput.onchange = () => {
        const raw = Number(numInput.value);
        if (Number.isNaN(raw)) return;
        const min = numInput.min !== '' ? Number(numInput.min) : -Infinity;
        const max = numInput.max !== '' ? Number(numInput.max) : Infinity;
        const v = Math.max(min, Math.min(max, raw));
        pushUndo();
        numInput.value = fmtVal(v);
        slider.value = String(Math.max(Number(slider.min), Math.min(Number(slider.max), v)));
        fn(v);
        syncJsonEditor();
        renderDesignCanvas();
        if (state.viewMode !== 'design') scheduleD2dPreview();
      };
    };

    bind('ip-name', v => n.name = v);
    bind('ip-visible', v => { n.visible = v === 'true' ? true : v === 'false' ? false : v; });
    bind('ip-pe', v => n.layout.pointer_events = v);
    bind('ip-anchor', v => n.layout.anchor = v);
    bind('ip-x', v => n.layout.x = v === '' ? 0 : Number(v));
    bind('ip-y', v => n.layout.y = v === '' ? 0 : Number(v));
    bind('ip-w', v => n.layout.width = v === '' ? undefined : Number(v));
    bind('ip-h', v => n.layout.height = v === '' ? undefined : Number(v));
    const updPad = () => {
      n.layout.padding = [+$('ip-pt').value||0, +$('ip-pr').value||0, +$('ip-pb').value||0, +$('ip-pl').value||0];
    };
    ['ip-pt','ip-pr','ip-pb','ip-pl'].forEach(id => bind(id, updPad));
    bind('ip-gap', v => n.layout.gap = v === '' ? undefined : Number(v));
    bind('ip-dir', v => n.layout.direction = v);
    bindRange('ip-rot', 'ip-rot-v', v => `${Math.round(v)}`, v => n.layout.rotate = v);
    bindRange('ip-rad', 'ip-rad-v', v => `${v}`, v => n.style.radius = v);
    bindRange('ip-op', 'ip-op-v', v => v.toFixed(2), v => n.style.opacity = v);
    bindRange('ip-bw', 'ip-bw-v', v => `${v}`, v => {
      const col = n.style.border?.color || '$colors.card_border';
      n.style.border = v > 0 ? { width: v, color: col } : undefined;
    });
    bind('ip-ff', v => n.font.family = v || undefined);
    bind('ip-fs', v => n.font.size = v === '' ? undefined : Number(v));
    bind('ip-fw', v => n.font.weight = v === '' ? undefined : Number(v));
    bind('ip-fa', v => n.font.align = v || undefined);
    bind('ip-text', v => n.props.text = v || undefined);
    bind('ip-src', v => n.props.src = v || undefined);
    bind('ip-action', v => n.props.action = v || undefined);
    bind('ip-svg', v => n.props.svg = v || undefined);
    bind('ip-svgvars', v => { try { n.props.svg_vars = JSON.parse(v || '{}'); } catch { toast('SVG 变量 JSON 格式错误', true); } });

    const animList = $('animList');
    if (!n.animations.length) {
      animList.innerHTML = '<div style="font-size:11px;color:var(--muted)">暂无动画</div>';
    }
    n.animations.forEach((a, i) => {
      const card = document.createElement('div');
      card.className = 'se-anim-card';
      card.innerHTML = `
        <div class="se-row2" style="margin-bottom:5px">
          <select class="se-select" data-k="prop">
            ${[['rotate','旋转'],['scale','缩放'],['opacity','透明'],['offset_x','横移'],['offset_y','纵移']].map(([p,lbl]) => `<option value="${p}" ${a.prop===p?'selected':''}>${lbl}</option>`).join('')}
          </select>
          <select class="se-select" data-k="kind">
            ${[['sine','正弦'],['linear','匀速'],['ease_in_out','缓动'],['bounce','弹跳']].map(([p,lbl]) => `<option value="${p}" ${a.kind===p?'selected':''}>${lbl}</option>`).join('')}
          </select>
        </div>
        <div class="se-row4">
          <input class="se-input" type="number" step="0.1" data-k="from" value="${a.from}" title="起始"/>
          <input class="se-input" type="number" step="0.1" data-k="to" value="${a.to}" title="结束"/>
          <input class="se-input" type="number" data-k="duration_ms" value="${a.duration_ms}" title="周期ms"/>
          <button class="se-btn se-btn-sm se-btn-danger">删</button>
        </div>`;
      card.querySelectorAll('[data-k]').forEach(el => {
        el.onchange = () => {
          pushUndo();
          const k = el.dataset.k;
          a[k] = ['from','to','duration_ms'].includes(k) ? Number(el.value) : el.value;
          syncJsonEditor();
          if (state.viewMode !== 'design') scheduleD2dPreview();
        };
      });
      card.querySelector('button').onclick = () => {
        pushUndo(); n.animations.splice(i, 1); renderInspector(); syncJsonEditor();
      };
      animList.appendChild(card);
    });
    $('btnAddAnim').onclick = () => {
      pushUndo();
      n.animations.push({ prop: 'rotate', kind: 'linear', from: 0, to: 360, duration_ms: 6000, repeat: true, alternate: false });
      renderInspector(); syncJsonEditor();
    };
  }

  function renderDesignCanvas() {
    const root = currentRoot();
    const wrap = $('designRoot');
    wrap.innerHTML = '';
    if (!root) return;
    const tokens = resolveTokens();

    const build = (n, parent = null, idx = -1) => {
      if (n.visible === false) return null;
      const el = document.createElement('div');
      const isSel = n.id === state.selectedId;
      el.className = `se-dnode${isSel ? ' selected' : ''}`;
      el.dataset.nodeId = n.id;

      const l = n.layout || {};
      const st = n.style || {};
      const isAbs = l.position === 'absolute';
      const isFlowChild = parent && !isAbs;

      el.style.flexDirection = n.type === 'column' ? 'column' : 'row';
      if (l.gap != null) el.style.gap = `${l.gap}px`;
      if (l.padding) el.style.padding = `${l.padding[0]}px ${l.padding[1]}px ${l.padding[2]}px ${l.padding[3]}px`;
      if (l.margin) el.style.margin = `${l.margin[0]}px ${l.margin[1]}px ${l.margin[2]}px ${l.margin[3]}px`;
      if (l.width) el.style.width = `${l.width}px`;
      if (l.height) el.style.height = `${l.height}px`;
      if (l.min_width) el.style.minWidth = `${l.min_width}px`;
      if (l.align === 'center') el.style.alignItems = 'center';
      if (l.flex) el.style.flex = String(l.flex);
      if (n.type === 'divider') {
        el.style.width = parent?.type === 'row' ? `${l.width || 1}px` : '100%';
        el.style.height = parent?.type === 'row' ? `${l.height || 16}px` : `${l.height || 1}px`;
      }

      if (isAbs) {
        el.style.position = 'absolute';
        const anc = l.anchor || 'top_left';
        const ox = l.x || 0, oy = l.y || 0;
        if (anc.includes('right')) el.style.right = `${-ox}px`; else el.style.left = `${ox}px`;
        if (anc.includes('bottom')) el.style.bottom = `${-oy}px`; else el.style.top = `${oy}px`;
        el.style.zIndex = String((l.z_index || 5) + 10);
      }

      if (typeof st.background === 'string') el.style.background = resolveColor(st.background, tokens);
      if (typeof st.radius === 'number') el.style.borderRadius = `${st.radius}px`;
      if (st.border?.width > 0) el.style.border = `${st.border.width}px solid ${resolveColor(st.border.color, tokens)}`;
      if (st.opacity != null) el.style.opacity = st.opacity;
      if (l.rotate) el.style.transform = `rotate(${l.rotate}deg)`;

      const labelMap = {
        scheme_badge: '小鹤', single_char_badge: '单字', committed_prefix: '今天',
        preedit: 'ni hc', segment_bar: '你好', ai_suggestion: 'Tab ✦ 世界',
        page_controls: '‹ 1/3 ›',
        kb_header: 'ZIME 软键盘 · 小鹤',
        kb_candidate_strip: '你好   拟好   泥号   世界',
        kb_canvas: 'Q  W  E  R  T  Y  U  I  O  P',
        kb_action_bar: '清空   |   空格 / 上屏   |   ⌫   |   回车',
        clock: '10:24', stat: (n.props?.text || '{{value}}字').replace('{{value}}', '1280'),
        status_toggle: n.props?.label_on || '中', button: n.props?.text || '⚙',
        text: n.props?.text || '文本',
      };
      if (n.type === 'candidate_list') {
        const vert = l.direction === 'vertical';
        el.style.flexDirection = vert ? 'column' : 'row';
        el.style.gap = `${l.gap ?? 6}px`;
        el.style.height = 'auto';
        const items = ['你好', '拟好', '泥号', '世界'];
        items.forEach((txt, i) => {
          const pill = document.createElement('div');
          const sel = i === 0;
          pill.style.cssText = `display:flex;align-items:center;gap:5px;padding:4px 10px;height:${l.height || 32}px;border-radius:${typeof st.radius === 'number' ? st.radius : 8}px;font-size:${n.font?.size || 15}px;font-weight:${n.font?.weight || 500};white-space:nowrap;`;
          const bg = sel ? resolveColor(n.states?.selected?.background || '$colors.accent_pill', tokens) : 'transparent';
          const fg = sel ? resolveColor(n.states?.selected?.font?.color || '#fff', tokens) : resolveColor(n.font?.color || '$colors.text_primary', tokens);
          pill.style.background = typeof bg === 'string' && !bg.startsWith('[') ? bg : resolveColor('$colors.accent_pill', tokens);
          pill.style.color = fg;
          pill.innerHTML = `${n.props?.show_index !== false ? `<span style="opacity:.75;font-size:12px">${i+1}</span>` : ''}<span>${txt}</span>`;
          el.appendChild(pill);
        });
      } else if (labelMap[n.type]) {
        el.style.alignItems = 'center';
        el.style.justifyContent = n.font?.align === 'center' ? 'center' : 'flex-start';
        el.style.fontSize = `${n.font?.size || 13}px`;
        el.style.fontWeight = n.font?.weight || 500;
        el.style.color = resolveColor(n.font?.color || '$colors.text_primary', tokens);
        el.style.whiteSpace = 'nowrap';
        el.textContent = labelMap[n.type];
      } else if (n.type === 'svg' && n.props?.svg) {
        let s = n.props.svg;
        for (const [k, v] of Object.entries(n.props.svg_vars || {})) {
          s = s.replaceAll(`{{${k}}}`, resolveColor(v, tokens));
        }
        el.innerHTML = s;
        const svgEl = el.querySelector('svg');
        if (svgEl) { svgEl.style.width = '100%'; svgEl.style.height = '100%'; svgEl.style.pointerEvents = 'none'; }
      } else if ((n.type === 'image' || n.type === 'animated_image') && n.props?.src) {
        el.innerHTML = `<img draggable="false" src="/api/skin/asset?id=${encodeURIComponent(state.skin.id)}&path=${encodeURIComponent(n.props.src)}" style="width:100%;height:100%;object-fit:contain;pointer-events:none;-webkit-user-drag:none"/>`;
      }

      // Selection label pill & resize handle
      if (isSel) {
        const tag = document.createElement('div');
        tag.className = 'se-node-tag';
        tag.textContent = isAbs ? `${n.name || n.type} (${l.x || 0}, ${l.y || 0})` : (n.name || n.type);
        el.appendChild(tag);

        if (parent) {
          const rh = document.createElement('div');
          rh.className = 'se-resize-handle';
          rh.title = '拖动调整宽高';
          rh.onmousedown = (ev) => {
            ev.stopPropagation();
            ev.preventDefault();
            beginGesture();
            const sx = ev.clientX, sy = ev.clientY;
            const sw = el.offsetWidth, sh = el.offsetHeight;
            const onMove = (me) => {
              n.layout.width = Math.max(8, Math.round(sw + (me.clientX - sx)));
              n.layout.height = Math.max(4, Math.round(sh + (me.clientY - sy)));
              renderDesignCanvas();
              renderInspector();
            };
            const onUp = () => {
              window.removeEventListener('mousemove', onMove);
              window.removeEventListener('mouseup', onUp);
              commitGesture();
              syncJsonEditor();
              if (state.viewMode !== 'design') scheduleD2dPreview();
            };
            window.addEventListener('mousemove', onMove);
            window.addEventListener('mouseup', onUp);
          };
          el.appendChild(rh);
        }
      }

      // Drag flow siblings to reorder OR drag absolute nodes freely!
      if (isFlowChild) {
        el.draggable = true;
        el.addEventListener('dragstart', (e) => {
          e.stopPropagation();
          e.dataTransfer.setData('application/x-zime-reorder', JSON.stringify({ parentId: parent.id, idx }));
          state.selectedId = n.id;
        });
        el.addEventListener('dragover', (e) => {
          if (!e.dataTransfer.types.includes('application/x-zime-reorder')) return;
          e.preventDefault();
          e.stopPropagation();
          const rect = el.getBoundingClientRect();
          const vert = parent.type === 'column';
          const before = vert ? (e.clientY < rect.top + rect.height / 2) : (e.clientX < rect.left + rect.width / 2);
          el.classList.remove('drop-before', 'drop-after', 'drop-before-v', 'drop-after-v');
          el.classList.add(vert ? (before ? 'drop-before-v' : 'drop-after-v') : (before ? 'drop-before' : 'drop-after'));
        });
        el.addEventListener('dragleave', () => el.classList.remove('drop-before', 'drop-after', 'drop-before-v', 'drop-after-v'));
        el.addEventListener('drop', (e) => {
          const raw = e.dataTransfer.getData('application/x-zime-reorder');
          if (!raw) return;
          e.preventDefault();
          e.stopPropagation();
          el.classList.remove('drop-before', 'drop-after', 'drop-before-v', 'drop-after-v');
          const { parentId, idx: fromIdx } = JSON.parse(raw);
          if (parentId !== parent.id || fromIdx === idx) return;
          pushUndo();
          const arr = parent.children;
          const [moved] = arr.splice(fromIdx, 1);
          const rect = el.getBoundingClientRect();
          const vert = parent.type === 'column';
          const before = vert ? (e.clientY < rect.top + rect.height / 2) : (e.clientX < rect.left + rect.width / 2);
          let targetIdx = idx;
          if (fromIdx < idx) targetIdx--;
          if (!before) targetIdx++;
          arr.splice(Math.max(0, Math.min(arr.length, targetIdx)), 0, moved);
          syncAllViews();
          toast('已调整控件顺序');
        });
      }

      el.addEventListener('mousedown', (e) => {
        if (e.target.classList.contains('se-resize-handle')) return;
        e.stopPropagation();
        state.selectedId = n.id;
        renderLayerTree();
        renderInspector();
        if (!isAbs) { renderDesignCanvas(); return; }
        beginGesture();
        const sx = e.clientX, sy = e.clientY;
        const ox = l.x || 0, oy = l.y || 0;
        const anc = l.anchor || 'top_left';
        const onMove = (ev) => {
          const dx = ev.clientX - sx;
          const dy = ev.clientY - sy;
          n.layout.x = Math.round(ox + dx);
          n.layout.y = Math.round(oy + dy);
          // Smooth inline preview update without full DOM rebuild jitter
          if (anc.includes('right')) el.style.right = `${-n.layout.x}px`; else el.style.left = `${n.layout.x}px`;
          if (anc.includes('bottom')) el.style.bottom = `${-n.layout.y}px`; else el.style.top = `${n.layout.y}px`;
          const tg = el.querySelector('.se-node-tag');
          if (tg) tg.textContent = `${n.name || n.type} (${n.layout.x}, ${n.layout.y})`;
        };
        const onUp = () => {
          window.removeEventListener('mousemove', onMove);
          window.removeEventListener('mouseup', onUp);
          commitGesture();
          renderInspector();
          syncJsonEditor();
          if (state.viewMode !== 'design') scheduleD2dPreview();
        };
        window.addEventListener('mousemove', onMove);
        window.addEventListener('mouseup', onUp);
      });

      (n.children || []).forEach((ch, ci) => { const c = build(ch, n, ci); if (c) el.appendChild(c); });
      return el;
    };

    const dom = build(root, null, 0);
    if (dom) wrap.appendChild(dom);
  }

  function resolveTokens() {
    const base = clone(state.skin?.tokens || { colors: {}, fonts: {}, numbers: {} });
    if (state.darkPreview && state.skin?.variants?.dark?.colors) {
      Object.assign(base.colors, state.skin.variants.dark.colors);
    }
    return base;
  }

  function resolveColor(val, tokens) {
    if (!val || typeof val !== 'string') return '';
    if (val.startsWith('$colors.')) return tokens.colors[val.slice(8)] || val;
    if (val.startsWith('$')) return tokens.colors[val.slice(1)] || val;
    return val;
  }

  function syncJsonEditor() {
    if (!state.skin) return;
    $('jsonEditor').value = JSON.stringify(state.skin, null, 2);
  }

  function scheduleD2dPreview() {
    clearTimeout(state.previewTimer);
    state.previewTimer = setTimeout(fetchD2dPreview, 140);
  }

  async function fetchD2dPreview() {
    if (!state.skin) return;
    if (state.previewAbort) state.previewAbort.abort();
    state.previewAbort = new AbortController();
    $('previewStatus').textContent = 'Direct2D 渲染中...';
    try {
      const resp = await fetch('/api/skin/preview', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        signal: state.previewAbort.signal,
        body: JSON.stringify({ skin_id: state.skin.id, skin: state.skin, surface: state.surface, dark: state.darkPreview }),
      });
      if (!resp.ok) {
        const err = await resp.json().catch(() => ({ error: resp.statusText }));
        $('previewStatus').textContent = `预览失败: ${err.error || '未知错误'}`;
        return;
      }
      const blob = await resp.blob();
      const url = URL.createObjectURL(blob);
      const img = $('d2dPreviewImg');
      if (img.dataset.url) URL.revokeObjectURL(img.dataset.url);
      img.dataset.url = url;
      img.src = url;
      $('previewStatus').textContent = `Direct2D · ${state.darkPreview ? '暗色' : '亮色'}`;
    } catch (e) {
      if (e.name !== 'AbortError') $('previewStatus').textContent = `预览失败: ${e.message}`;
    }
  }

  function setViewMode(mode) {
    state.viewMode = mode;
    $('btnViewDesign').classList.toggle('active', mode === 'design');
    $('btnViewSplit').classList.toggle('active', mode === 'split');
    $('btnViewD2d').classList.toggle('active', mode === 'd2d');
    $('designWrap').style.display = mode === 'd2d' ? 'none' : 'flex';
    $('d2dWrap').style.display = mode === 'design' ? 'none' : 'flex';
    if (mode !== 'design') scheduleD2dPreview();
  }

  async function uploadFiles(files) {
    if (!state.skin) return;
    for (const f of files) {
      if (f.name.toLowerCase().endsWith('.json')) {
        const text = await f.text();
        try {
          const obj = JSON.parse(text);
          if (obj.root && obj.id) {
            await api('/api/skin/widget/save', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: text });
            addNodeFromTemplate(obj.root);
            state.widgets.push(obj);
            renderWidgetList();
            toast(`已导入外部组件: ${obj.name}`);
            continue;
          }
        } catch {}
      }
      const buf = await f.arrayBuffer();
      const res = await api(`/api/skin/upload_asset?id=${encodeURIComponent(state.skin.id)}&name=${encodeURIComponent(f.name)}`, { method: 'POST', body: buf });
      if (res.ok) {
        toast(`已导入: ${res.asset.name}`);
        state.assets.push(res.asset);
        renderAssetList();
        if (['image', 'animated_image', 'svg'].includes(res.asset.kind)) {
          addNodeFromTemplate({
            type: res.asset.kind === 'svg' ? 'svg' : res.asset.kind === 'animated_image' ? 'animated_image' : 'image',
            name: res.asset.name,
            layout: { position: 'absolute', anchor: 'top_right', x: 8, y: -18, width: 42, height: 42, pointer_events: 'none' },
            props: { src: res.asset.rel_path, fit: 'contain' },
          });
        }
      } else toast(res.error || '上传失败', true);
    }
  }

  function bindEvents() {
    document.querySelectorAll('#surfaceTabs .se-tab').forEach(btn => {
      btn.onclick = () => {
        document.querySelectorAll('#surfaceTabs .se-tab').forEach(b => b.classList.remove('active'));
        btn.classList.add('active');
        state.surface = btn.dataset.surface;
        state.selectedId = currentRoot()?.id || null;
        syncAllViews();
      };
    });
    document.querySelectorAll('.se-ptab').forEach(btn => {
      btn.onclick = () => {
        document.querySelectorAll('.se-ptab').forEach(b => b.classList.remove('active'));
        document.querySelectorAll('.se-pane').forEach(p => p.classList.remove('active'));
        btn.classList.add('active');
        $(`left-${btn.dataset.left}`).classList.add('active');
      };
    });
    document.querySelectorAll('#tokenVariantSeg .se-seg-btn').forEach(btn => {
      btn.onclick = () => {
        document.querySelectorAll('#tokenVariantSeg .se-seg-btn').forEach(b => b.classList.remove('active'));
        btn.classList.add('active');
        state.tokenVariant = btn.dataset.variant;
        renderTokens();
      };
    });

    $('skinSelect').onchange = (e) => loadSkin(e.target.value);
    $('btnEditorTheme').onclick = () => {
      applyEditorTheme(state.editorTheme === 'light' ? 'dark' : 'light');
    };
    $('btnThemeToggle').onclick = () => {
      state.darkPreview = !state.darkPreview;
      $('btnThemeToggle').textContent = state.darkPreview ? '预览: 亮色' : '预览: 暗色';
      renderDesignCanvas();
      if (state.viewMode !== 'design') scheduleD2dPreview();
    };
    $('btnViewDesign').onclick = () => setViewMode('design');
    $('btnViewSplit').onclick = () => setViewMode('split');
    $('btnViewD2d').onclick = () => setViewMode('d2d');
    $('btnRefreshPreview').onclick = fetchD2dPreview;

    $('btnSaveApply').onclick = async () => {
      const res = await api('/api/skin/save', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ skin: state.skin, activate: true }),
      });
      if (res.ok) {
        toast('已保存并应用到输入法');
        const list = await api('/api/skin/list');
        if (list.ok) { state.skins = list.skins; populateSkinSelect(state.skin.id); }
      } else toast(res.error || '保存失败', true);
    };
    $('btnNewSkin').onclick = async () => {
      const newId = prompt('新皮肤 ID（字母/数字/连字符）:', `custom-${Date.now().toString(36)}`);
      if (!newId) return;
      const newName = prompt('新皮肤名称:', '我的皮肤') || newId;
      const res = await api('/api/skin/duplicate', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ source_id: state.skin.id, new_id: newId.trim(), new_name: newName.trim() }),
      });
      if (res.ok) {
        const list = await api('/api/skin/list');
        if (list.ok) { state.skins = list.skins; populateSkinSelect(newId.trim()); }
        await loadSkin(newId.trim());
        toast('已新建皮肤');
      } else toast(res.error || '新建失败', true);
    };
    $('btnImportSkin').onclick = async () => {
      const res = await api('/api/skin/import_zskin', { method: 'POST' });
      if (res.ok && !res.cancelled) {
        const list = await api('/api/skin/list');
        if (list.ok) { state.skins = list.skins; populateSkinSelect(res.id); }
        await loadSkin(res.id);
        toast(`已导入: ${res.id}`);
      } else if (!res.ok) toast(res.error || '导入失败', true);
    };
    $('btnExportSkin').onclick = async () => {
      const res = await api('/api/skin/export_zskin', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id: state.skin.id }),
      });
      if (res.ok && !res.cancelled) toast(`已导出: ${res.path}`);
      else if (!res.ok) toast(res.error || '导出失败', true);
    };

    $('btnUndo').onclick = () => {
      if (!state.undoStack.length) return;
      state.redoStack.push(JSON.stringify(state.skin));
      state.skin = JSON.parse(state.undoStack.pop());
      syncAllViews();
    };
    $('btnRedo').onclick = () => {
      if (!state.redoStack.length) return;
      state.undoStack.push(JSON.stringify(state.skin));
      state.skin = JSON.parse(state.redoStack.pop());
      syncAllViews();
    };

    $('btnLayerUp').onclick = () => moveLayer(-1);
    $('btnLayerDown').onclick = () => moveLayer(1);
    $('btnLayerDup').onclick = () => {
      const hit = findNode(currentRoot(), state.selectedId);
      if (!hit || !hit.parent) return;
      pushUndo();
      const copy = assignIds(clone(hit.node));
      copy.id = uid(copy.type);
      hit.parent.children.splice(hit.idx + 1, 0, copy);
      state.selectedId = copy.id;
      syncAllViews();
    };
    $('btnLayerDel').onclick = () => {
      const hit = findNode(currentRoot(), state.selectedId);
      if (!hit || !hit.parent) return toast('不能删除根节点', true);
      pushUndo();
      hit.parent.children.splice(hit.idx, 1);
      state.selectedId = hit.parent.id;
      syncAllViews();
    };
    $('btnSaveWidget').onclick = async () => {
      const hit = findNode(currentRoot(), state.selectedId);
      if (!hit) return;
      const wid = prompt('组件 ID:', hit.node.id || uid('widget'));
      if (!wid) return;
      const wname = prompt('组件名称:', hit.node.name || wid) || wid;
      const w = { schema_version: 1, id: wid, name: wname, version: '1.0.0', root: clone(hit.node) };
      const res = await api('/api/skin/widget/save', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(w) });
      if (res.ok) { state.widgets.push(res.widget); renderWidgetList(); toast('已存入组件库'); }
      else toast(res.error || '保存失败', true);
    };

    $('btnApplyJson').onclick = async () => {
      try {
        const pkg = JSON.parse($('jsonEditor').value);
        const vr = await api('/api/skin/validate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(pkg) });
        if (!vr.report?.valid) {
          $('validationMsg').className = 'se-valid-err';
          $('validationMsg').textContent = vr.report?.errors?.[0] || '校验失败';
          return toast('JSON 校验失败', true);
        }
        $('validationMsg').className = 'se-valid-ok';
        $('validationMsg').textContent = '校验通过';
        pushUndo(); state.skin = pkg; syncAllViews(); toast('已同步 JSON');
      } catch (e) {
        $('validationMsg').className = 'se-valid-err';
        $('validationMsg').textContent = e.message;
      }
    };
    $('btnToggleJson').onclick = () => {
      const b = $('jsonDrawer');
      b.classList.toggle('collapsed');
      $('btnToggleJson').textContent = b.classList.contains('collapsed') ? '展开' : '折叠';
    };

    const stage = $('canvasStage');
    stage.addEventListener('dragover', (e) => {
      const types = Array.from(e.dataTransfer?.types || []);
      const canDrop = types.includes('application/x-zime-node') || types.includes('Files');
      if (!canDrop) return;
      e.preventDefault();
      stage.classList.add('drag-over');
    });
    stage.addEventListener('dragleave', () => stage.classList.remove('drag-over'));
    stage.addEventListener('drop', (e) => {
      stage.classList.remove('drag-over');
      const tpl = e.dataTransfer.getData('application/x-zime-node');
      if (tpl) { e.preventDefault(); addNodeFromTemplate(JSON.parse(tpl)); }
      else if (e.dataTransfer.files?.length) { e.preventDefault(); uploadFiles(e.dataTransfer.files); }
    });
    const dz = $('assetDropzone');
    dz.addEventListener('dragover', (e) => { e.preventDefault(); dz.classList.add('over'); });
    dz.addEventListener('dragleave', () => dz.classList.remove('over'));
    dz.addEventListener('drop', (e) => { e.preventDefault(); dz.classList.remove('over'); if (e.dataTransfer.files?.length) uploadFiles(e.dataTransfer.files); });
    $('btnPickAsset').onclick = () => $('assetFileInput').click();
    $('assetFileInput').onchange = (e) => { if (e.target.files?.length) uploadFiles(e.target.files); };

    window.addEventListener('keydown', (e) => {
      const tag = document.activeElement?.tagName;
      if (e.ctrlKey && e.key.toLowerCase() === 's') { e.preventDefault(); $('btnSaveApply').click(); return; }
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (e.ctrlKey && e.key.toLowerCase() === 'z') { e.preventDefault(); $('btnUndo').click(); return; }
      if (e.ctrlKey && e.key.toLowerCase() === 'y') { e.preventDefault(); $('btnRedo').click(); return; }
      const hit = state.selectedId ? findNode(currentRoot(), state.selectedId) : null;
      if (!hit) return;
      if (e.key === 'Delete' && hit.parent) { $('btnLayerDel').click(); return; }
      if (hit.node.layout?.position === 'absolute' && ['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(e.key)) {
        e.preventDefault();
        const step = e.shiftKey ? 10 : 1;
        hit.node.layout.x = (hit.node.layout.x || 0) + (e.key === 'ArrowRight' ? step : e.key === 'ArrowLeft' ? -step : 0);
        hit.node.layout.y = (hit.node.layout.y || 0) + (e.key === 'ArrowDown' ? step : e.key === 'ArrowUp' ? -step : 0);
        renderDesignCanvas(); renderInspector(); syncJsonEditor();
      }
    });
  }

  function moveLayer(delta) {
    const hit = findNode(currentRoot(), state.selectedId);
    if (!hit || !hit.parent) return;
    const arr = hit.parent.children;
    const ni = hit.idx + delta;
    if (ni < 0 || ni >= arr.length) return;
    pushUndo();
    const [item] = arr.splice(hit.idx, 1);
    arr.splice(ni, 0, item);
    syncAllViews();
  }

  function toHexColor(s) {
    if (!s) return '#6366f1';
    if (/^#[0-9a-fA-F]{6}/.test(s)) return s.slice(0, 7);
    const m = s.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
    if (m) return '#' + [m[1], m[2], m[3]].map(v => Number(v).toString(16).padStart(2, '0')).join('');
    return '#6366f1';
  }
  function escAttr(s) { return String(s).replace(/&/g,'&amp;').replace(/"/g,'&quot;').replace(/</g,'&lt;'); }
  function escHtml(s) { return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;'); }

  loadInitial();
})();
