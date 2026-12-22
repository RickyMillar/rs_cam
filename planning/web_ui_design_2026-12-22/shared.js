/* Shared state, 3D view, diagram and field behaviour of the five design sketches.
   Each page owns its layout and its style. This file owns no layout. */
'use strict';
const S = (() => {
  // ---------- project data: rivmap100.toml (NOTES.md lists the sample values) ----------
  const TOOLS = {
    1: { n: 'T1', name: 'End mill', d: 6, label: 'T1 End mill Ø6.00', kind: 'flat' },
    8: { n: 'T8', name: 'Ball R1.0', d: 2, label: 'T8 Ball R1.0', kind: 'ball' },
    10: { n: 'T10', name: 'V-bit 20°', d: 5.5, label: 'T10 V-bit 20°', kind: 'v' },
  };
  const num = (k, label, unit, step, dec, min, max, x = {}) => ({ k, label, unit, step, dec, min, max, t: 'num', ...x });
  // round three takes the ranges of the app for the speeds: ui/properties/feeds_speeds.rs. A value past a machine limit is a caution, not an error.
  const pick = (k, label, opts, x = {}) => ({ k, label, opts, t: 'pick', ...x });
  const flag = (k, label, x = {}) => ({ k, label, t: 'bool', ...x });
  const info = (k, label, x = {}) => ({ k, label, t: 'info', ...x });
  const speeds = (sp) => [
    num('feed', 'Feed rate', 'mm/min', 10, 0, 50, 10000, { g: 'Speed' }),
    num('plunge', 'Plunge rate', 'mm/min', 10, 0, 50, 3000, { g: 'Speed' }),
    num('spindle', 'Spindle', 'RPM', 100, 0, 8000, 24000, { g: 'Speed', sug: sp }),
    info('chip', 'Chipload', { unit: 'mm/t', g: 'Speed', calc: 1 }),
  ];
  const heights = () => ['clearance|Clearance height', 'retract|Retract height', 'feedz|Feed height', 'top|Top', 'bottom|Bottom']
    .map((s) => { const [k, l] = s.split('|'); return num('h_' + k, l, 'mm', 0.1, 1, -40, 60, { auto: 1 }); });
  const linking = () => [
    pick('entry', 'Entry style', ['None', 'Ramp', 'Helix']), num('rampang', 'Ramp angle', '°', 0.5, 1, 0.5, 45),
    flag('link', 'Link moves'), num('linkmax', 'Max link distance', 'mm', 0.5, 1, 0, 60), num('linkfeed', 'Link feed rate', 'mm/min', 10, 0, 50, 5000),
    flag('arc', 'Arc fitting'), num('arctol', 'Arc tolerance', 'mm', 0.005, 3, 0.001, 0.5), flag('feedopt', 'Feed optimisation'),
  ];
  const geometry = (m) => [info('model', 'Model', { text: m }), pick('bound', 'Boundary', ['Stock', 'Model silhouette']),
    pick('contain', 'Containment', ['Inside', 'Center', 'Outside']), num('boff', 'Offset', 'mm', 0.1, 1, -20, 20)];
  const OPS4 = [
    { id: 1, name: 'Face 5', kind: 'Face', tool: 1, needs: null, passes: [
      pick('dir', 'Direction', ['One way', 'Zigzag'], { g: 'Cut' }),
      num('stepover', 'Stepover', 'mm', 0.01, 3, 0.2, 6, { g: 'Cut', sug: 1 }), num('depth', 'Depth', 'mm', 0.1, 1, 0, 10, { g: 'Cut' }),
      num('dpp', 'Depth/pass', 'mm', 0.01, 3, 0.1, 6, { g: 'Cut', sug: 1 }), num('off', 'Stock offset', 'mm', 0.1, 1, 0, 20, { g: 'Cut' }), ...speeds(1)] },
    { id: 2, name: '3D Rough', kind: 'Adaptive 3D', tool: 1, needs: 1, passes: [
      num('stepover', 'Stepover', 'mm', 0.01, 2, 0.4, 6, { g: 'Cut' }), num('dpp', 'Depth/pass', 'mm', 0.05, 2, 0.5, 8, { g: 'Cut' }),
      num('leave', 'Stock to leave', 'mm', 0.05, 2, 0, 3, { g: 'Cut' }), pick('strat', 'Clearing', ['Contour Parallel', 'Zigzag'], { g: 'Cut' }), ...speeds(1)] },
    { id: 3, name: 'Scallop Finish', kind: 'Scallop', tool: 8, needs: 2, passes: [
      num('scallop', 'Scallop height', 'mm', 0.001, 3, 0.001, 0.2, { g: 'Cut' }), info('step', 'Stepover', { unit: 'mm', g: 'Cut', calc: 1 }),
      num('leave', 'Stock to leave', 'mm', 0.05, 2, 0, 3, { g: 'Cut' }), pick('dir', 'Direction', ['Outside in', 'Inside out'], { g: 'Cut' }), ...speeds(1)] },
    { id: 4, name: 'Project Curve', kind: 'Project Curve', tool: 10, needs: null, passes: [
      num('depth', 'Depth', 'mm', 0.05, 2, 0.05, 5, { g: 'Cut' }), info('groove', 'Groove width', { unit: 'mm', g: 'Cut', calc: 1 }),
      num('space', 'Point spacing', 'mm', 0.05, 2, 0.1, 5, { g: 'Cut' }), pick('side', 'Side', ['Left', 'Center', 'Right'], { g: 'Cut' }), ...speeds(1)] },
  ];
  OPS4[3].passes.find((f) => f.k === 'spindle').sug = 0;
  OPS4[2].passes.find((f) => f.k === 'spindle').sug = 0;
  OPS4.forEach((o) => { o.heights = heights(); o.linking = linking(); o.geometry = geometry(o.id === 4 ? 'rivers_aligned.dxf' : 'terrain.stl'); });
  const TABS = [['geometry', 'Geometry'], ['passes', 'Passes'], ['heights', 'Heights'], ['linking', 'Linking']];
  const link = { rampang: 3, link: true, linkmax: 10, linkfeed: 500, arc: true, arctol: 0.05, feedopt: true, contain: 'Center' };
  const autoH = { h_clearance: null, h_retract: null, h_feedz: null, h_top: null, h_bottom: null };
  let V0 = {
    1: { dir: 'One way', stepover: 1.422, depth: 0, dpp: 0.812, off: 5, feed: 2200, plunge: 500, spindle: 18000, ...link, entry: 'Ramp', bound: 'Stock', boff: 0, ...autoH, h_retract: 20, h_feedz: 19, h_top: 12, h_bottom: -13.1 },
    2: { stepover: 1.2, dpp: 2, leave: 0.5, strat: 'Contour Parallel', feed: 2400, plunge: 500, spindle: 18000, ...link, entry: 'Helix', bound: 'Model silhouette', boff: 1, ...autoH },
    3: { scallop: 0.01, leave: 0, dir: 'Outside in', feed: 1000, plunge: 240, spindle: 24000, ...link, entry: 'None', bound: 'Model silhouette', boff: 1, ...autoH },
    4: { depth: 1, space: 0.5, side: 'Center', feed: 1000, plunge: 300, spindle: 24000, ...link, link: false, entry: 'None', bound: 'Model silhouette', boff: 1, ...autoH },
  };
  // ---------- the state in the address, and the larger test job of round two ----------
  let h0 = null; try { const h = decodeURIComponent(location.hash.slice(1)); if (h[0] === '{') h0 = JSON.parse(h); } catch (e) { /* a bad hash starts a fresh state */ }
  const swapJob = (s) => { const t = { ...s }, o = {}, was = s.other || {}; ['sel', 'vals', 'gen', 'hist', 'ai', 'prop', 'sim', 'res', 'order', 'hidden', 'base', 'dep', 'off', 'fail', 'lock', 'hauto', 'href', 'snap', 'pics', 'simr', 'note', 'held', 'ph', 'su', 'it', 'fs', 'pw', 'wseen', 'add', 'del', 'nm', 'tl', 'mv', 'nid', 'geo', 'rest', 'pl', 'made', 'rpmc', 'shoe', 'exp', 'chk', 'sh', 'nw', 'net'].forEach((k) => { if (k in s) o[k] = s[k]; delete t[k]; if (k in was) t[k] = was[k]; }); t.other = o; t.big = !s.big; return t; };
  if (h0 && h0.big && !window.R2) h0 = swapJob(h0); // round one pages hold 4 operations only
  const BIG = !!(h0 && h0.big), OPS = [...OPS4];
  OPS.forEach((o) => { o.base = o.id; o.setup = 0; });
  if (BIG) { // a sample job: the same relief, cut in two setups. The clamps move between them.
    const b = [...OPS4], v4 = V0, V = {}, out = []; [['front', { y: [-9, 50] }], ['back', { y: [50, 109] }]].forEach(([w, r], s) => [
      [1, `Face ${w}`, r, {}], [2, `Rough ${w}`, r, { dpp: 4 }], [2, `Fine rough ${w}`, r, {}], [3, `Semi-finish ${w}`, r, { scallop: 0.05, leave: 0.2 }],
      [3, `Finish ${w} left`, { ...r, x: [-9, 50] }, {}], [3, `Finish ${w} right`, { ...r, x: [50, 109] }, {}], [4, `Rivers ${w}`, r, {}],
    ].forEach(([k, name, region, d]) => { const id = out.length + 1; out.push({ ...b[k - 1], id, base: k, name, region, setup: s, needs: k === 1 ? null : id - 1 }); V[id] = { ...v4[k], ...d }; }));
    OPS.length = 0; OPS.push(...out); V0 = V; }
  const SETUPS = BIG ? ['Setup 1', 'Setup 2'] : ['Setup 1'];
  const AI = { op: BIG ? 3 : 2, k: 'stepover', a: 1.42, b: 1.2 };          // the "a" value is a sample
  const EMIT = { op: BIG ? 8 : 1, lo: 2272, hi: 2333, moves: 77 };          // tp_passes.png, readiness.png
  const PROP = { op: EMIT.op, k: 'feed', a: 2200, b: 2333 };
  let st = null;
  const fresh = () => ({
    sel: 2, tab: 'passes', look: 'stock', draw: 'selected', section: 34, base: null,
    vals: {}, gen: { 1: 'current', 2: 'stale', 3: 'none', 4: 'none' }, ai: 'new', prop: 'open', sim: 'none', cam: null, step: 'passes',
    hist: [
      { who: 'you', op: 1, k: 'h_retract', a: null, b: 20 }, { who: 'you', op: 2, k: 'strat', a: 'Zigzag', b: 'Contour Parallel' },
      { who: 'you', op: 2, k: 'feed', a: 2200, b: 2400 }, { who: 'you', op: 3, k: 'scallop', a: 0.02, b: 0.01 },
      { who: 'ai', op: 2, k: 'stepover', a: 1.42, b: 1.2 },
    ],
    ...(BIG ? { sel: 3, gen: Object.fromEntries(OPS.map((o) => [o.id, o.id < 3 || [8, 9, 10].includes(o.id) ? 'current' : o.id < 8 ? 'stale' : 'none'])), hist: [{ who: 'ai', op: 3, k: 'stepover', a: 1.42, b: 1.2 }] } : {}),
    res: BIG ? Object.fromEntries(OPS.filter((o) => o.id < 11).map((o) => [o.id, o.id === 3 ? { stepover: 1.42 } : {}])) : { 1: {}, 2: { stepover: 1.42 } }, order: OPS.map((o) => o.id), hidden: {}, fold: {}, big: BIG, ...(st && st.other ? { other: st.other } : {}),
  });
  st = fresh();
  if (h0) st = { ...st, ...h0 };
  // The list of operations follows the state: an operation that a person adds, removes, renames or moves is in the address also.
  const BASE = OPS.map((o) => ({ ...o })), ALL = new Map(OPS.map((o) => [o.id, o])), PROTO = {}; BASE.forEach((o) => { if (!PROTO[o.base]) PROTO[o.base] = { op: o, v: { ...V0[o.id] } }; });
  const regroup = () => { const gone = new Set(st.del || []); OPS.length = 0; [...BASE, ...(st.add || [])].forEach((a) => { if (gone.has(a.id)) return; const p = PROTO[a.base].op, o = ALL.get(a.id) || { ...p, region: null, needs: null, ...a }; ALL.set(a.id, o); if (!V0[a.id]) V0[a.id] = { ...PROTO[a.base].v, ...(a.v || {}) }; o.name = (st.nm || {})[a.id] || a.name; o.tool = (st.tl || {})[a.id] ?? a.tool; o.setup = (st.mv || {})[a.id] ?? a.setup; OPS.push(o); }); const have = new Set(OPS.map((o) => o.id)); st.order = st.order.filter((i) => have.has(i)); OPS.forEach((o) => { if (!st.order.includes(o.id)) st.order.push(o.id); if (!st.gen[o.id]) st.gen[o.id] = 'none'; }); if (!have.has(+st.sel)) st.sel = st.order[0]; };
  if (window.R2) regroup(); else { const have = new Set(OPS.map((o) => o.id)); st.order = st.order.filter((i) => have.has(i)); }
  if (!OPS.some((o) => o.id === st.sel)) st.sel = 2;

  // ---------- reads ----------
  const prevOf = (o) => { if (!o || !o.needs) return null; const q = st.order, i = q.indexOf(o.id); return i > 0 ? op(q[i - 1]) : null; };
  const op = (id) => OPS.find((o) => o.id === +id);
  const val = (id, k) => { const v = st.vals[id]; return v && k in v ? v[k] : V0[id][k]; };
  const valsAt = (rev) => { // project values after the first `rev` history rows
    const out = {}; OPS.forEach((o) => { out[o.id] = { ...V0[o.id], ...(st.vals[o.id] || {}) }; });
    for (let i = st.hist.length - 1; i >= rev; i--) { const h = st.hist[i]; out[h.op][h.k] = h.a; }
    return out;
  };
  const field = (id, k) => { const o = op(id); return [...o.passes, ...o.heights, ...o.linking, ...o.geometry].find((f) => f.k === k); };
  const tabOf = (id, k) => TABS.map((t) => t[0]).find((t) => op(id)[t].some((f) => f.k === k));
  const calc = (id, k, v) => {
    v = v || { ...V0[id], ...(st.vals[id] || {}) };
    if (k === 'chip') return v.feed / (v.spindle * 2);            // feed / (RPM x 2 flutes)
    if (k === 'step') return 2 * Math.sqrt(2 * 1 * v.scallop - v.scallop ** 2); // ball R1.0
    if (k === 'groove') return 2 * Math.tan(10 * Math.PI / 180) * v.depth;       // 20 degree V
    return null;
  };
  const CALCDEC = { chip: 4, step: 3, groove: 2 };
  const fmt = (id, k, v) => {
    const f = field(id, k);
    if (f.t === 'info') return f.text || calc(id, k).toFixed(CALCDEC[k]);
    if (v === undefined) v = val(id, k);
    if (f.t === 'bool') return v ? 'On' : 'Off';
    if (f.t === 'pick') return String(v);
    if (v === null) return 'Auto';
    return (+v).toFixed(f.dec).replace('-', '−');
  };
  const finding = () => {
    const open = !(st.off && st.off[EMIT.op]) && val(EMIT.op, 'feedopt') && val(EMIT.op, 'feed') < EMIT.hi;
    return open ? { op: EMIT.op, k: 'feed', title: 'Runs above the stated feed', more: `${EMIT.lo} to ${EMIT.hi} mm/min`, cause: 'Feed optimisation sets it', ...EMIT } : null;
  };
  const STATE = { current: ['ok', 'Current'], stale: ['warn', 'Out of date'], none: ['unk', 'Not generated'], busy: ['busy', 'Generating'] };
  const ready = () => {
    const f = finding(), g = OPS.filter((o) => st.gen[o.id] !== 'current').length, busy = OPS.some((o) => st.gen[o.id] === 'busy');
    const rows = [
      { k: 'find', tone: f ? 'bad' : 'ok', text: f ? '1 to act on' : 'Nothing to act on', act: 'finding' },
      { k: 'gen', tone: busy ? 'busy' : g ? 'warn' : 'ok', text: `${OPS.length - g} of ${OPS.length} current`, act: 'generate' },
      { k: 'sim', tone: st.sim === 'done' ? 'ok' : st.sim === 'busy' ? 'busy' : 'unk', text: st.sim === 'done' ? 'Simulation done' : st.sim === 'busy' ? 'Simulation runs' : 'Simulation not run', act: 'simulate' },
    ];
    const done = !f && !g && st.sim === 'done';
    const next = f ? ['finding', 'Show the finding'] : g ? ['generate', 'Generate All'] : st.sim !== 'done' ? ['simulate', 'Run Simulation'] : ['export', 'Export G-code'];
    return { done, tone: f ? 'bad' : done ? 'ok' : 'warn', word: done ? 'Ready' : 'Not ready', rows, next };
  };

  // ---------- events and writes ----------
  const subs = [];
  const on = (fn) => { subs.push(fn); };
  let queued = null;
  const emit = (why) => { queued = queued === 'all' || why === 'all' ? 'all' : why; if (emit.t) return; emit.t = requestAnimationFrame(() => { emit.t = 0; const w = queued, a = document.activeElement, q = a && a.dataset && (a.dataset.f ? `[data-f="${a.dataset.f}"][data-op="${a.dataset.op}"]` : a.dataset.sel ? `[data-sel="${a.dataset.sel}"]` : a.dataset.tab ? `[data-tab="${a.dataset.tab}"]` : ['o', 'ov', 'opt', 'ops', 'opd', 'opk', 'opo', 'opc', 'rp'].filter((k) => k in a.dataset).map((k) => `[data-${k}="${CSS.escape(a.dataset[k])}"]`)[0] || ''); queued = null; sync(); subs.forEach((f) => f(w)); if (q && !a.isConnected && document.activeElement === document.body) { const n = [...document.querySelectorAll(q)].find((x) => x.tabIndex >= 0); if (n) n.focus({ preventScroll: true }); } later(); }); };
  // the browser accepts about 20 changes of the address in one second, so a drag saves at most 10 times in one second, and always at its end
  let saveT = 0, saveAt = 0; const later = () => { const w = saveAt + 100 - performance.now(); if (w <= 0) save(); else if (!saveT) saveT = setTimeout(save, w); }; addEventListener('pagehide', () => saveT && save());
  const save = () => { clearTimeout(saveT); saveT = 0; saveAt = performance.now(); try { history.replaceState(null, '', '#' + encodeURIComponent(JSON.stringify(st))); } catch (e) { saveT = setTimeout(save, 1000); /* the state stays in memory, and the page tries again */ } };
  // a typed value that a field cannot hold changes nothing, and one line says why. No limit replaces the typed value.
  const refuse = (f, x, name = f.label) => { x = String(x).trim(); const v = +x, u = f.unit === '°' ? '°' : f.unit ? ` ${f.unit}` : '', t = (n) => `${+(+n).toFixed(4)}`.replace('-', '−') + u; return x === '' || !isFinite(v) ? `${name} must be a number` : f.min > 0 && v <= 0 ? `${name} must be more than 0` : v < f.min ? `${name} must be ${t(f.min)} or more` : v > f.max ? `${name} must be ${t(f.max)} or less` : ''; };
  let whyE = null; const why = (el, t, kept) => { unwhy(); if (!t) return false; const r = Array.isArray(el) ? { left: el[0], bottom: el[1] + 12, top: el[1] - 12, width: 0 } : el.getBoundingClientRect(), b = document.createElement('div'); b.id = 'why'; b.setAttribute('role', 'alert'); b.innerHTML = `${icon('warn')}<span>${t}.${kept ? ` It stays ${kept}.` : ''}</span>`; document.body.append(b); const w = b.offsetWidth, h = b.offsetHeight; b.style.left = Math.max(6, Math.min(innerWidth - w - 6, r.left + r.width / 2 - w / 2)) + 'px'; b.style.top = (r.bottom + h + 10 > innerHeight ? r.top - h - 6 : r.bottom + 6) + 'px'; if (el.classList) { el.classList.add('wrongv'); whyE = el; } said.push(b.textContent); return true; };
  const unwhy = () => { const b = document.getElementById('why'); if (b) b.remove(); if (whyE) whyE.classList.remove('wrongv'); whyE = null; }, said = []; ['pointerdown', 'keydown', 'wheel'].forEach((n) => addEventListener(n, unwhy, { capture: true, passive: true }));
  const markStale = (id) => { OPS.forEach((o) => { let n = o, hit = o.id === id; while ((n = prevOf(n))) if (n.id === id) hit = true; if (hit && st.gen[o.id] !== 'none') st.gen[o.id] = 'stale'; }); if (st.sim === 'done') st.sim = 'none'; };
  const write = (id, k, v, o = {}) => {
    id = +id; write.last = { id, k }; const f = field(id, k), a = o.from !== undefined ? o.from : val(id, k);
    if (f.t === 'num' && v !== null) v = Math.min(f.max, Math.max(f.min, +(+v).toFixed(f.dec)));
    (st.vals[id] = st.vals[id] || {})[k] = v;
    if (o.live) return emit('value');
    if (a !== v) { const last = st.hist[st.hist.length - 1], who = o.who || 'you'; if (last && last.who === who && last.op === id && last.k === k && who === 'you') { last.b = v; } else st.hist.push({ who, op: id, k, a, b: v }); markStale(id); }
    emit('all');
  };
  const undo = () => { const h = st.hist.pop(); if (!h) return; (st.vals[h.op] = st.vals[h.op] || {})[h.k] = h.a; if (h.op === AI.op && h.k === AI.k && h.who === 'ai') st.ai = 'undone'; markStale(h.op); emit('all'); };
  const select = (id) => { st.sel = +id; emit('all'); };
  const setTab = (t) => { st.tab = t; if (t !== 'passes') st.step = t; else st.step = 'passes'; emit('all'); };
  const focusField = (id, k) => { st.sel = +id; st.tab = tabOf(id, k); st.step = ['feed', 'plunge', 'spindle', 'chip'].includes(k) ? 'speed' : st.tab; emit('all');
    requestAnimationFrame(() => requestAnimationFrame(() => { document.querySelectorAll(`[data-f="${k}"][data-op="${id}"]`).forEach((e) => { if (e.tabIndex >= 0) { e.focus({ preventScroll: false }); e.scrollIntoView({ block: 'nearest' }); } e.classList.remove('flash'); void e.getBoundingClientRect(); e.classList.add('flash'); }); })); };
  let gt = 0;
  const generate = (ids) => { ids = ids || st.order.filter((i) => st.gen[i] !== 'current'); clearTimeout(gt);
    const next = () => { const id = ids.shift(); if (!id) return emit('all'); st.gen[id] = 'busy'; emit('all'); gt = setTimeout(() => { st.gen[id] = 'current'; st.res[id] = { ...(st.vals[id] || {}) }; emit('all'); next(); }, BIG ? 380 : 750); }; next(); };
  const ACTS = {
    finding: () => { const f = finding(); if (f) focusField(f.op, f.k); }, generate: () => generate(),
    regen: () => { const need = []; let o = op(st.sel); while (o) { if (st.gen[o.id] !== 'current' || o.id === st.sel) need.unshift(o.id); o = prevOf(o); } generate(need); },
    simulate: () => { st.sim = 'busy'; emit('all'); setTimeout(() => { st.sim = 'done'; emit('all'); }, 1100); },
    export: () => say('This sketch writes no G-code.'),
    'ai-keep': () => { st.ai = 'kept'; emit('all'); },
    'ai-undo': () => { st.ai = 'undone'; write(AI.op, AI.k, AI.a); }, 'ai-show': () => focusField(AI.op, AI.k),
    'prop-keep': () => { st.prop = 'kept'; write(PROP.op, PROP.k, PROP.b, { who: 'ai' }); }, 'prop-drop': () => { st.prop = 'dropped'; emit('all'); }, 'prop-show': () => focusField(PROP.op, PROP.k),
    'fix-feed': () => { st.prop = 'kept'; write(EMIT.op, 'feed', EMIT.hi); }, 'fix-opt': () => write(EMIT.op, 'feedopt', false),
    undo, reset: () => { st = fresh(); emit('all'); }, na: () => say('This part is not in the sketch.'),
  };
  const act = (n) => (ACTS[n] ? ACTS[n]() : null);
  let sayT = 0;
  const say = (t) => { said.push(t); let e = document.getElementById('say'); if (!e) { e = document.createElement('div'); e.id = 'say'; e.setAttribute('role', 'status'); document.body.append(e); } e.textContent = t; e.className = 'on'; clearTimeout(sayT); sayT = setTimeout(() => { e.className = ''; }, 2200); };

  // ---------- HTML helpers ----------
  const P = {
    ok: '<circle cx="8" cy="8" r="6.2"/><path d="M5.2 8.2l2 2 3.6-4.2"/>', warn: '<path d="M8 2.2l6.2 11.2H1.8z"/><path d="M8 6.6v3.2M8 11.6v.2"/>',
    bad: '<path d="M5.4 1.8h5.2l3.6 3.6v5.2l-3.6 3.6H5.4l-3.6-3.6V5.4z"/><path d="M8 4.8v4M8 11v.2"/>', unk: '<circle cx="8" cy="8" r="6.2" stroke-dasharray="2.2 2.1"/><path d="M5.6 8h4.8"/>',
    busy: '<path d="M8 1.8a6.2 6.2 0 1 1-6.2 6.2"/>', eye: '<path d="M1.4 8S4 3.8 8 3.8 14.6 8 14.6 8 12 12.2 8 12.2 1.4 8 1.4 8z"/><circle cx="8" cy="8" r="1.9"/>',
    eyeoff: '<path d="M1.4 8S4 3.8 8 3.8 14.6 8 14.6 8 12 12.2 8 12.2 1.4 8 1.4 8z"/><path d="M3 13L13 3"/>', bolt: '<path d="M9 1.8L3.8 9H8l-1 5.2L12.2 7H8z"/>',
    undo: '<path d="M5.6 3L2.4 6.2l3.2 3.2"/><path d="M2.6 6.2h6.6a3.9 3.9 0 0 1 0 7.8H6"/>', plus: '<path d="M8 3v10M3 8h10"/>', dots: '<path d="M3.4 8h.1M8 8h.1M12.6 8h.1" stroke-width="2.4"/>',
    right: '<path d="M6 3.4L10.6 8 6 12.6"/>', left: '<path d="M10 3.4L5.4 8 10 12.6"/>', down: '<path d="M3.4 6L8 10.6 12.6 6"/>', x: '<path d="M4 4l8 8M12 4l-8 8"/>', send: '<path d="M8 13V3.4M4 7.2l4-4 4 4"/>',
    you: '<circle cx="8" cy="5.4" r="2.7"/><path d="M2.8 14c.5-3 2.6-4.4 5.2-4.4s4.7 1.4 5.2 4.4"/>', ai: '<rect x="2.6" y="4.6" width="10.8" height="8.4" rx="2"/><path d="M8 4.6V2M6 8.2v1.4M10 8.2v1.4"/>',
    check: '<path d="M3.2 8.6l3.2 3.2 6.4-7.4"/>',
  };
  const icon = (n, c = '') => `<svg class="i i-${n} ${c}" viewBox="0 0 16 16" aria-hidden="true">${P[n]}</svg>`;
  const stateTag = (id) => { const [t, w] = STATE[st.gen[id]]; return `<span class="state t-${t}">${icon(t)}<span>${w}</span></span>`; };
  const fld = (id, k, o = {}) => {
    const f = field(id, k), v = val(id, k), at = `data-f="${k}" data-op="${id}"`;
    if (f.t === 'info') return `<span class="fld info" ${at} title="${f.calc ? 'Calculated' : ''}"><span class="v">${fmt(id, k)}</span>${f.unit && !o.nounit ? `<span class="u">${f.unit}</span>` : ''}</span>`;
    if (f.t === 'bool') return `<button class="sw" ${at} role="switch" aria-checked="${!!v}" aria-label="${f.label}"><i></i><span class="v">${v ? 'On' : 'Off'}</span></button>`;
    if (f.t === 'pick') {
      if (o.cycle) return `<button class="fld pickc" ${at} aria-label="${f.label}: ${v}"><span class="v">${v}</span></button>`;
      if (f.opts.join('').length > 24 || o.menu) return `<select class="dd" ${at} aria-label="${f.label}">${f.opts.map((x) => `<option${x === v ? ' selected' : ''}>${x}</option>`).join('')}</select>`;
      return `<span class="seg" ${at} role="radiogroup" aria-label="${f.label}">${f.opts.map((x) => `<button role="radio" aria-checked="${x === v}" data-o="${x}">${x}</button>`).join('')}</span>`;
    }
    return `<span class="fld" ${at} tabindex="0" role="spinbutton" aria-label="${f.label}" aria-valuemin="${f.min}" aria-valuemax="${f.max}"><span class="v">${fmt(id, k)}</span>${o.nounit ? '' : `<span class="u">${f.unit}</span>`}</span>`;
  };
  const sync = () => document.querySelectorAll('[data-f]').forEach((e) => {
    const id = +e.dataset.op, k = e.dataset.f, v = e.querySelector('.v'); if (e.classList.contains('editing') || !op(id)) return;
    if (v && !e.classList.contains('sw')) { const t = fmt(id, k); if (v.textContent !== t) v.textContent = t; }
    if (e.getAttribute('role') === 'spinbutton') { const n = val(id, k); n === null ? e.removeAttribute('aria-valuenow') : e.setAttribute('aria-valuenow', n); e.classList.toggle('auto', n === null); }
  });

  // ---------- number fields: drag, type, arrow keys ----------
  const edit = (e) => {
    if (e.classList.contains('editing')) return; const id = +e.dataset.op, k = e.dataset.f, v = e.querySelector('.v'), i = document.createElement('input');
    const cur = val(id, k); i.value = cur === null ? '' : +(+cur).toFixed(field(id, k).dec); i.className = 'in'; i.setAttribute('aria-label', field(id, k).label); i.placeholder = 'Auto';
    e.classList.add('editing'); v.hidden = true; v.after(i); i.focus(); i.select(); let done = false;
    const end = (ok) => { if (done) return; done = true; const x = i.value.trim().replace('−', '-').replace(',', '.'); i.remove(); v.hidden = false; e.classList.remove('editing');
      const no = ok && !(x === '' && field(id, k).auto) && refuse(field(id, k), x); if (ok) { if (x === '' && field(id, k).auto) write(id, k, null); else if (!no) write(id, k, +x); } sync(); if (no) why(e, no, `${fmt(id, k)}${cur === null ? '' : ` ${field(id, k).unit}`}`); };
    i.addEventListener('keydown', (ev) => { ev.stopPropagation(); if (ev.key === 'Enter') { end(true); if (e.isConnected) e.focus(); } else if (ev.key === 'Escape') { end(false); e.focus(); } else if (ev.key === 'Tab') end(true); });
    i.addEventListener('blur', () => end(true));
  };
  const dimEdit = (id, k, x, y) => { // a click on a dimension of a drawing opens a small input at the pointer
    const f = field(id, k), b = document.createElement('label'); b.id = 'dimedit'; b.style.left = Math.min(innerWidth - 190, x + 10) + 'px'; b.style.top = Math.min(innerHeight - 50, y - 16) + 'px';
    b.innerHTML = `<input aria-label="${f.label}" value="${+(+(val(id, k) || 0)).toFixed(f.dec)}"><span>${f.unit}</span>`; document.body.append(b); const i = b.firstChild; i.focus(); i.select(); let done = false;
    const end = (ok) => { if (done) return; done = true; const v = i.value.trim().replace(',', '.'); b.remove(); const no = ok && refuse(f, v); if (no) why([x, y], no, `${fmt(id, k)} ${f.unit}`); else if (ok) write(id, k, +v); };
    i.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.key === 'Enter') end(true); if (e.key === 'Escape') end(false); }); i.addEventListener('blur', () => end(true)); };
  // ONE RULE FOR EVERY DRAG. `keep` names the parts of the state that the drag may change. Esc, or a lost pointer, puts them back at once: no step for Undo, nothing out of date.
  // From the press to the release the keys do nothing else, and after Esc the release makes no click.
  //   keep: names in the state   min, axis: the drag starts after this distance   move(event)   end(moved, event)   back(moved): what is not in the state   cls: classes of the page   el: the mark
  let held = null; const EDIT = ['vals', 'hauto'], drag = (e, o) => { const was = new Map([...(o.keep || EDIT), 'net'].map((k) => [k, JSON.stringify(st[k])])), cls = (o.cls ?? 'dragging').split(' ').filter(Boolean), h = held = { on: false, spent: false, move: (m) => { if (!h.on) { const x = Math.abs(m.clientX - e.clientX), y = Math.abs(m.clientY - e.clientY); if ((o.axis === 'x' ? x : o.axis === 'y' ? y : Math.hypot(x, y)) < (o.min ?? 1)) return; h.on = true; mark(true); } o.move(m); }, end: (m) => { mark(false); o.end(h.on, m); }, back: () => { h.spent = true; mark(false); was.forEach((v, k) => { if (v === undefined) delete st[k]; else st[k] = JSON.parse(v); }); if (o.back) o.back(h.on); emit('all'); } }, mark = (on) => { cls.forEach((c) => document.body.classList.toggle(c, on)); if (o.el) o.el.classList.toggle('drag', on); }; };
  const letGo = (h) => setTimeout(() => { if (held === h) held = null; }, 0); // the click comes directly after the release
  addEventListener('pointerdown', (e) => { if (held && e.isPrimary) { if (!held.spent) held.back(); held = null; } }, true);
  addEventListener('pointermove', (e) => { if (held && !held.spent) held.move(e); });
  addEventListener('pointerup', (e) => { const h = held; if (!h) return; if (h.spent) return letGo(h); held = null; h.end(e); });
  addEventListener('pointercancel', () => { const h = held; if (!h) return; if (!h.spent) h.back(); letGo(h); });
  addEventListener('keydown', (e) => { if (!held) return; e.stopImmediatePropagation(); if (!/^F\d/.test(e.key)) e.preventDefault(); if (e.key === 'Escape' && !held.spent) held.back(); }, true);
  addEventListener('click', (e) => { if (held && held.spent) { held = null; e.preventDefault(); e.stopImmediatePropagation(); } }, true);
  document.addEventListener('pointerdown', (ev) => {
    const e = ev.target.closest('[data-f]'); if (!e || ev.button) return; const id = +e.dataset.op, k = e.dataset.f, f = field(id, k);
    if (f.t !== 'num' || e.classList.contains('editing')) return;
    const from = val(id, k), base = from === null ? 0 : from, x0 = ev.clientX, y0 = ev.clientY, vert = e.dataset.axis === 'y', mm = +e.dataset.mm || 0;
    ev.preventDefault(); if (e.focus) e.focus({ preventScroll: true });
    drag(ev, { min: 3, axis: vert ? 'y' : 'x', el: e, move: (m) => { const d = vert ? (m.clientY - y0) * (mm < 0 ? -1 : 1) : m.clientX - x0; write(id, k, mm ? base + d * Math.abs(mm) : base + Math.round(d / 4) * f.step * (m.shiftKey ? 0.2 : 1), { live: true }); },
      end: (on) => { if (on) write(id, k, val(id, k), { from }); else if (e.classList.contains('fld')) edit(e); else dimEdit(id, k, x0, y0); } });
  });
  document.addEventListener('click', (ev) => {
    const q = (s) => ev.target.closest(s); let e;
    if ((e = q('.seg [data-o]'))) { const p = e.closest('[data-f]'); return write(p.dataset.op, p.dataset.f, e.dataset.o); }
    if ((e = q('.sw[data-f]'))) { const on = val(+e.dataset.op, e.dataset.f); e.setAttribute('aria-checked', !on); return write(e.dataset.op, e.dataset.f, !on); }
    if ((e = q('.pickc[data-f]'))) { const f = field(e.dataset.op, e.dataset.f); return write(e.dataset.op, e.dataset.f, f.opts[(f.opts.indexOf(val(e.dataset.op, e.dataset.f)) + 1) % f.opts.length]); }
    if ((e = q('[data-act]'))) return act(e.dataset.act);
    if ((e = q('[data-tab]'))) return setTab(e.dataset.tab);
    if ((e = q('[data-set]'))) { const [k, v] = e.dataset.set.split('='); st[k] = v; return emit('all'); }
    if ((e = q('[data-f]'))) return; if ((e = q('[data-sel]'))) { if (e.dataset.opId) st.look = 'stock'; return select(e.dataset.sel); }
  });
  document.addEventListener('change', (ev) => { const e = ev.target.closest('select[data-f]'); if (e) write(e.dataset.op, e.dataset.f, e.value); });
  const hot = (k, on) => document.querySelectorAll(`[data-f="${k}"],[data-dim="${k}"]`).forEach((x) => x.classList.toggle('hot', on));
  document.addEventListener('pointerover', (ev) => { const e = ev.target.closest('[data-f],[data-dim]'), k = e && (e.dataset.f || e.dataset.dim); if (k === hot.k) return; if (hot.k) hot(hot.k, false); hot.k = k; if (k) hot(k, true); });
  document.addEventListener('keydown', (ev) => {
    const t = ev.target; if (t.matches('input,textarea') || ev.ctrlKey || ev.metaKey || ev.altKey) { if ((ev.ctrlKey || ev.metaKey) && ev.key === 'z' && !t.matches('input')) { ev.preventDefault(); undo(); } return; }
    const e = t.closest && t.closest('.fld[role=spinbutton]');
    if (e && (ev.key === 'Enter' || ev.key === 'F2')) { ev.preventDefault(); return edit(e); }
    if (e && !e.dataset.cell && (ev.key === 'ArrowUp' || ev.key === 'ArrowDown')) { ev.preventDefault(); const f = field(e.dataset.op, e.dataset.f); return write(e.dataset.op, e.dataset.f, (val(e.dataset.op, e.dataset.f) || 0) + (ev.key === 'ArrowUp' ? 1 : -1) * f.step * (ev.shiftKey ? 10 : 1)); }
    if (window.R3) return; if (/^[1-5abcABC]$/.test(ev.key)) return go(ev.key.toUpperCase()); if (ev.key === '0') { save(); location.href = 'index.html' + location.hash; }
  });
  const FILES = { C: 'r3.html', A: 'r2a.html', B: 'r2b.html', 1: 'd1_refined.html', 2: 'd2_table.html', 3: 'd3_on_the_part.html', 4: 'd4_guided.html', 5: 'd5_change_line.html' };
  const NAMES = { C: 'Floating, all charts', A: 'Docked', B: 'Floating', 1: 'Refined present', 2: 'Table', 3: 'On the part', 4: 'Guided', 5: 'Change line' };
  const go = (n) => { save(); location.href = FILES[n] + location.hash; };
  const strip = (n) => { const e = document.createElement('nav'); e.id = 'strip'; e.innerHTML = window.R3 ? `<b>Sketch ${n}: ${NAMES[n]}</b><span class="sp"></span><button id="tst" data-sh="tst" aria-haspopup="true">Test states</button><div id="tstm" hidden></div><button data-act="reset">Reset</button>` : `<b>Sketch ${n}: ${NAMES[n]}</b><span class="sp"></span><span class="h">Keys C, A, B and 1 to 5 keep the same state</span>${window.R2 ? `<button id="job" aria-pressed="${BIG}">${BIG ? 'Show 4 operations' : 'Show 14 operations'}</button>` : ''}${['C', 'A', 'B', 1, 2, 3, 4, 5].map((i) => `<button data-go="${i}" ${i === n ? 'aria-current="page"' : ''} title="${NAMES[i]}">${i}</button>`).join('')}<a href="index.html">All sketches</a><button data-act="reset">Reset</button>`;
    e.addEventListener('click', (ev) => { const g = ev.target.closest('[data-go]'); if (g) go(g.dataset.go); if (ev.target.closest('#job') && !window.R3) { history.replaceState(null, '', '#' + encodeURIComponent(JSON.stringify(swapJob(st)))); location.reload(); } const h = ev.target.closest('a'); if (h) { ev.preventDefault(); save(); location.href = 'index.html' + location.hash; } }); document.body.prepend(e); };

  const start = () => { requestAnimationFrame(() => { sync(); subs.forEach((f) => f('all')); save(); document.body.classList.add('loaded'); }); };
  return { drag, get held() { return !!held; }, get spent() { return !!held && held.spent; }, swapJob, regroup, PROTO, get st() { return st; }, BIG, SETUPS, prevOf, markStale, OPS, TOOLS, TABS, AI, EMIT, PROP, V0, op, val, valsAt, field, tabOf, calc, fmt, finding, ready, STATE, on, emit, write, undo, select, setTab, focusField, generate, act, say, refuse, why, unwhy, said, icon, stateTag, fld, sync, edit, strip, start, FILES, NAMES, go };
})();
