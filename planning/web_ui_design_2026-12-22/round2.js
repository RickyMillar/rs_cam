/* Round two: the parts that r2a.html and r2b.html share.
   Results per operation, the run order strip, the preview card, the explained speed chart, the fields. */
'use strict';
const R = (() => {
  const I = S.icon, $ = (q, e = document) => e.querySelector(q), $$ = (q, e = document) => [...e.querySelectorAll(q)], M = '−';

  // ---------- results: an operation without a result never gets an invented picture ----------
  const has = (id) => !!S.st.res[id] || ['current', 'stale'].includes(S.st.gen[id]);
  const resVals = (id) => ({ ...S.V0[id], ...(S.st.res[id] || S.st.vals[id] || {}) }); // the values of the last result
  const nowVals = (id) => ({ ...S.V0[id], ...(S.st.vals[id] || {}) });
  const pack = (o, v) => { const f = S.OPS.find((p) => p.base === 1 && p.setup === o.setup), q = { 1: resVals(f.id), 2: S.V0[S.OPS.find((p) => p.base === 2).id] }; q[o.base] = v; return q; };
  const surfs = new Map(), sigOf = (o) => { const v = resVals(o.id), t = pack(o, v)[1].h_top; return [o.id, o.base, { 1: t, 2: `${t}/${v.dpp}/${v.leave}`, 3: v.leave, 4: v.depth }[o.base]].join(':'); };
  const inR = (r, x, y) => !r || ((!r.x || (x >= r.x[0] && x < r.x[1])) && (!r.y || (y >= r.y[0] && y < r.y[1])));
  const chain = (ids) => { const key = ids.map((i) => sigOf(S.op(i))).join('|'); if (surfs.has(key)) return surfs.get(key); let out;
    if (!ids.length) out = new Float32Array(V3.NN).fill(V3.TOP);
    else { const o = S.op(ids[ids.length - 1]), a = chain(ids.slice(0, -1)), c = V3.cutOnly(o.base, pack(o, resVals(o.id))); out = a.slice(); for (let j = 0, k = 0; j < V3.N; j++) for (let i = 0; i < V3.N; i++, k++) if (c[k] < out[k] && inR(o.region, V3.at(i), V3.at(j))) out[k] = c[k]; }
    if (surfs.size > 60) surfs.delete(surfs.keys().next().value); surfs.set(key, out); return out; };
  const stock = (id) => { const q = S.st.order, i = q.indexOf(id), before = q.slice(0, i).filter(has), ok = has(id); return { ok, ids: ok ? [...before, id] : before, last: before[before.length - 1], get prev() { return chain(before); }, get surf() { return chain(ok ? [...before, id] : before); } }; };
  const clips = new WeakMap(), clip = (P, r) => { if (!r || !P.length) return P; let m = clips.get(P); if (!m) clips.set(P, m = new Map()); const k = JSON.stringify(r); if (m.has(k)) return m.get(k); const out = [];
    for (let i = 0; i < P.length; i += 6) { let t0 = 0, t1 = 1; for (const [ax, lim] of [[0, r.x], [1, r.y]]) { if (!lim) continue; const a = P[i + ax], d = P[i + 3 + ax] - a; if (Math.abs(d) < 1e-9) { if (a < lim[0] || a >= lim[1]) t1 = -1; continue; } let u = (lim[0] - a) / d, w = (lim[1] - a) / d; if (u > w) [u, w] = [w, u]; t0 = Math.max(t0, u); t1 = Math.min(t1, w); }
      if (t1 > t0) for (const t of [t0, t1]) for (let c = 0; c < 3; c++) out.push(P[i + c] + (P[i + 3 + c] - P[i + c]) * t); } m.set(k, out); return out; };
  const path = (id) => { const o = S.op(id), p = V3.paths(o.base, pack(o, resVals(id))); return { cut: clip(p.cut, o.region), rap: clip(p.rap, o.region), curve: o.base === 4 }; };

  // ---------- words ----------
  const lower = (t) => t[0].toLowerCase() + t.slice(1);
  const changed = (id) => { if (!has(id)) return []; const a = resVals(id), b = nowVals(id); return Object.keys(b).filter((k) => a[k] !== b[k] && S.field(id, k)); };
  const why = (id) => { const g = S.st.gen[id]; if (g !== 'stale') return ''; const c = changed(id); return c.length ? `${lower(S.field(id, c[0]).label)} changed${c.length > 1 ? `, and ${c.length - 1} more` : ''}` : 'the stock before it changed'; };
  const stateLine = (id) => { const [t, w] = S.STATE[S.st.gen[id]], y = why(id); return `<span class="state t-${t}">${I(t)}<span>${w}${y ? ': ' + y : ''}</span></span>`; };
  const work = () => { const n = (g) => S.OPS.filter((o) => S.st.gen[o.id] === g).length, s = n('stale'), z = n('none'), b = n('busy'), t = [];
    if (b) return ['busy', `Generating, ${s + z + b} to go`]; if (s) t.push(`${s} out of date`); if (z) t.push(`${z} not generated`); return t.length ? ['warn', t.join(', ')] : ['ok', 'All toolpaths current']; };
  const status = () => { const f = S.finding(), [t, w] = work(), r = S.ready(), sim = r.rows[2], nx = r.next[0], done = t === 'ok';
    return `${f ? `<button class="find" data-act="finding" title="Go to the field">${I('bad')}<b>${S.op(f.op).name} runs above its feed rate</b></button>` : ''}<span class="state t-${t}">${I(t)}<span>${w}</span></span><span class="state sim t-${sim.tone}">${I(sim.tone)}<span>${sim.text}</span></span>` +
      `<button class="${nx === 'finding' || nx === 'generate' && !done ? 'quiet' : 'pri'}" data-act="${done && !f ? nx : done ? 'simulate' : 'generate'}">${done ? (nx === 'export' ? 'Export G-code' : 'Run Simulation') : 'Generate All'}</button>`; };

  // ---------- fields, with the AI mark and the finding at the field ----------
  const cell = (o, f) => { const st = S.st, fi = S.finding(); let sub = '', wide = '';
    if (o.id === S.AI.op && f.k === S.AI.k && st.ai === 'new') sub = `<div class="aim" title="The AI changed this value">${I('ai')}<span>was ${S.AI.a.toFixed(2)}</span><button data-act="ai-undo">Undo</button><button data-act="ai-keep">Keep</button></div>`;
    if (fi && o.id === fi.op && f.k === fi.k) wide = `<div class="fix">${I('bad')}<span>Runs ${fi.more}</span><button data-act="fix-feed" title="Set the feed rate to the highest feed of the program">Set ${fi.hi}</button></div>`;
    return `<div class="cell"><span class="lb">${f.label}</span>${S.fld(o.id, f.k, { menu: 1 })}${sub}</div>${wide ? `\u0001${wide}` : ''}`; };
  const cells = (o, list) => { const q = list.map((f) => cell(o, f).split('\u0001')); return `<div class="cells">${q.map((c, i) => c[0] + (i % 2 && q[i - 1][1] || '')).join('')}</div>`; }; // a finding takes a full line under its pair
  const tabs = () => `<div class="tabs" role="tablist">${S.TABS.map(([k, t]) => `<button role="tab" data-tab="${k}" aria-selected="${S.st.tab === k}">${t}</button>`).join('')}</div>`;
  const KEY = [['a', 'This operation'], ['b', 'Other operations'], ['c', 'Equal chipload']];
  const inspector = (el) => { const st = S.st, o = S.op(st.sel), y = el.scrollTop, busy = st.gen[o.id] === 'busy', fs = o[st.tab], by = (g) => fs.filter((f) => f.g === g), f = S.finding();
    el.innerHTML = `<div class="ih"><h1><i>${st.order.indexOf(o.id) + 1}</i>${o.name}</h1><button class="quiet" data-act="regen" ${busy ? 'disabled' : ''}>${has(o.id) ? 'Regenerate' : 'Generate'}</button><p>${S.TOOLS[o.tool].label}</p>${stateLine(o.id)}</div>${tabs()}` +
      (st.tab === 'passes' ? `<section><h2>Section of the cut</h2><div class="dg"></div>${cells(o, by('Cut'))}</section><section><h2>Feed rate and spindle</h2><div class="ch"></div><div class="keys">${KEY.map(([k, t]) => `<span><i class="k-${k}"></i>${t}</span>`).join('')}${f && f.op === o.id ? '<span><i class="k-r"></i>Feed rate in the program</span>' : ''}</div>${cells(o, by('Speed'))}</section>` : `<section class="one">${cells(o, fs)}</section>`);
    el.scrollTop = y; };
  const diagrams = (el, h1, h2) => { const d = $('.dg', el), c = $('.ch', el); if (d) d.innerHTML = Diagram(S.st.sel, d.clientWidth, h1, { names: true, ny: 15, cx: h1 < 150 ? 0.4 : 0.34 }); if (c) chart(c, h2); };

  // ---------- feed rate against spindle: every mark has a name in the key or beside it ----------
  const chart = (el, H) => { const W = el.clientWidth, L = 46, Rr = 76, T = 26, B = 34, x0 = 8000, x1 = 24000, st = S.st, o = S.op(st.sel), id = o.id, fi = S.finding(), F = S.val(id, 'feed'), N = S.val(id, 'spindle');
    const y1 = Math.max(3000, Math.ceil(Math.max(...S.OPS.map((p) => S.val(p.id, 'feed'))) * 1.05 / 1000) * 1000), X = (r) => L + (r - x0) / (x1 - x0) * (W - L - Rr), Y = (f) => H - B - f / y1 * (H - T - B), px = X(N), py = Y(F), chip = S.calc(id, 'chip'); let b = '';
    const ys = y1 > 6000 ? 2000 : 1000; for (let f = 0; f <= y1; f += ys) b += `<path class="grid" d="M${L} ${Y(f)}H${W - Rr}"/><text class="ax" x="${L - 7}" y="${Y(f) + 4}" text-anchor="end">${f}</text>`;
    for (const r of [8000, 12000, 16000, 20000, 24000]) b += `<text class="ax" x="${X(r)}" y="${H - 19}" text-anchor="middle">${r}</text>`;
    b += `<text class="ax" x="0" y="11">mm/min</text>`; b += `<text class="ax" x="${(L + W - Rr) / 2}" y="${H - 4}" text-anchor="middle">Spindle, RPM</text>`;
    const line = (c) => { const f1 = c * 2 * x1, xe = f1 > y1 ? y1 / (2 * c) : x1; return [X(x0), Y(c * 2 * x0), X(xe), Y(Math.min(f1, y1)), xe === x1]; };
    const step = y1 > 6000 ? 0.05 : y1 > 3000 ? 0.04 : 0.02, lab = []; for (let c = step; c < step * 5.5; c += step) { if (c * 2 * x0 > y1) break; const q = line(c); b += `<path class="iso" d="M${q[0]} ${q[1]}L${q[2]} ${q[3]}"/>`; if (q[4]) lab.push([q[3], c.toFixed(2)]); }
    lab.forEach(([y, t], i) => { b += `<text class="ax" x="${W - Rr + 12}" y="${y + 4}">${t}${i === lab.length - 1 ? ' mm/t' : ''}</text>`; });
    const q = line(chip); if (chip > 0) b += `<g data-dim="chip" class="now-l"><path d="M${q[0]} ${q[1]}L${q[2]} ${q[3]}"/></g>`;
    b += `<g data-dim="feed" class="lead"><path d="M${L} ${py}H${px}"/></g><g data-dim="spindle" class="lead"><path d="M${px} ${py}V${H - B}"/></g>`;
    // dots at one place share one label; a label near the dot of this operation goes to its right side
    const G = []; S.OPS.filter((p) => p.id !== id).forEach((p) => { const x = X(S.val(p.id, 'spindle')), y = Y(S.val(p.id, 'feed')); let g = G.find((q) => Math.hypot(q.x - x, q.y - y) < 16); if (!g) G.push(g = { x, y, ps: [], at: new Map() }); g.ps.push(p); if (!g.at.has(`${x}|${y}`)) g.at.set(`${x}|${y}`, p.id); });
    if (fi && fi.op === id) b += `<g class="runs" data-dim="feed"><rect x="${px - 34}" y="${Y(fi.hi)}" width="68" height="${Math.max(4, Y(fi.lo) - Y(fi.hi))}"/><text x="${px - 38}" y="${Y(fi.hi) + 5}" text-anchor="end">runs ${fi.lo} to ${fi.hi}</text></g>`;
    G.forEach((g) => { const n = g.ps.map((p) => st.order.indexOf(p.id) + 1).sort((a, c) => a - c), near = Math.hypot(g.x - px, g.y - py) < 26, right = g.x > W - Rr - 30, t = n.reduce((q, v) => { const l = q[q.length - 1]; l && v === l[1] + 1 ? l[1] = v : q.push([v, v]); return q; }, []).map(([a, c]) => (a === c ? a : a + 1 === c ? `${a}, ${c}` : `${a} to ${c}`)).join(', ');
      g.at.forEach((pid, k) => { const [x, y] = k.split('|'); b += `<g data-sel="${pid}" class="pt"><title>${g.ps.map((p) => `${p.name}: ${S.fmt(p.id, 'feed')} mm/min, ${S.fmt(p.id, 'spindle')} RPM`).join('\n')}</title><circle r="11" class="hit" cx="${x}" cy="${y}"/><circle r="4.5" cx="${x}" cy="${y}"/></g>`; });
      b += `<text class="pl2" x="${(near ? px : g.x) + (right ? 4 : near ? 12 : 9)}" y="${near ? Math.max(g.y, py) + (right ? 21 : 17) : g.y + (right ? 18 : 4)}" text-anchor="${right ? 'end' : 'start'}">${t}</text>`; });
    b += `<g class="pt now" tabindex="-1"><circle r="17" class="hit" cx="${px}" cy="${py}"/><circle r="7" cx="${px}" cy="${py}"/></g>`;
    el.innerHTML = `<svg class="chart" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img" aria-label="Feed rate against spindle speed. This operation: ${F} mm/min at ${N} RPM, chipload ${S.fmt(id, 'chip')} mm per tooth.">${b}</svg>`;
    $('.now', el).addEventListener('pointerdown', (e) => { e.preventDefault(); e.stopPropagation(); const box = el.getBoundingClientRect(), dx = e.clientX - box.left - px, dy = e.clientY - box.top - py; drag = ['feed', 'spindle', 'chip'];
      S.drag(e, { back: () => { drag = null; }, move: (m) => { S.write(id, 'spindle', Math.round((x0 + (m.clientX - dx - box.left - L) / (W - L - Rr) * (x1 - x0)) / 100) * 100, { live: true }); S.write(id, 'feed', Math.round(Math.min(y1, (H - B - (m.clientY - dy - box.top)) / (H - T - B) * y1) / 10) * 10, { live: true }); },
      end: (on) => { drag = null; if (on) { S.write(id, 'spindle', S.val(id, 'spindle'), { from: N }); S.write(id, 'feed', S.val(id, 'feed'), { from: F }); } relight(); } }); }); };

  // ---------- one light for a field and its part of the drawings ----------
  let over = null, foc = null, drag = null; const lit = [];
  const keys = () => drag || (document.body.classList.contains('dragging') ? [foc || over] : [over || foc]).filter(Boolean);
  const relight = () => { const k = keys(); $$('[data-f],[data-dim]').forEach((e) => { const on = k.includes(e.dataset.f || e.dataset.dim); if (e.classList.contains('hot') !== on) e.classList.toggle('hot', on); }); lit.forEach((f) => f(k)); };
  const keyOf = (e) => { const t = e && e.closest && e.closest('.cell,[data-f],[data-dim]'), q = t && (t.classList.contains('cell') ? $('[data-f]', t) : t); return q ? q.dataset.f || q.dataset.dim : null; };
  document.addEventListener('pointerover', (e) => { const k = keyOf(e.target); if (k !== over) { over = k; if (!document.body.classList.contains('dragging')) relight(); } });
  document.addEventListener('focusin', (e) => { foc = keyOf(e.target); relight(); }); document.addEventListener('focusout', () => { foc = null; requestAnimationFrame(relight); });
  document.addEventListener('pointerup', () => setTimeout(relight, 30));

  // ---------- pictures: one hidden view draws each stock once ----------
  const PW = 330, PH = 206; let pv = null; const pics = new Map(), wait = new Map(); let pt = 0;
  const picKey = (id) => { const s = stock(id); return s.ids.map((i) => sigOf(S.op(i))).join('|') + (s.ok ? '+' : '-'); };
  const shoot = (id) => { if (!pv) { const box = document.createElement('div'); box.style.cssText = `position:fixed;left:-9999px;top:0;width:${PW}px;height:${PH}px`; document.body.append(box); const cam = S.st.cam; S.st.cam = null; pv = new V3.View(box, { ...theme, clear: true, stockBox: false, zoom: 1.34, keepMeshes: 2 }); S.st.cam = cam; pv.gridL = []; pv.keep = () => {}; pv.cam = { yaw: -0.5, pit: 0.62, dist: 330, t: [50, 50, 0] }; }
    const s = stock(id), c = document.createElement('canvas'); pv.scenes = [{ surf: s.surf, prev: s.ok ? s.prev : null, vals: S.V0, section: 0 }]; pv.draw(true); c.width = pv.c.width; c.height = pv.c.height; c.getContext('2d').drawImage(pv.c, 0, 0); return c; };
  const put = (cv, id) => { const k = picKey(id), p = pics.get(k), g = cv.getContext('2d'), d = Math.min(2, devicePixelRatio || 1), w = cv.clientWidth, h = cv.clientHeight; if (!w) return; cv.dataset.pic = has(id) ? 'result' : 'before';
    if (p) { cv.width = w * d; cv.height = h * d; g.imageSmoothingQuality = 'high'; const s = Math.max(cv.width / p.width, cv.height / p.height); g.drawImage(p, (cv.width - p.width * s) / 2, (cv.height - p.height * s) / 2, p.width * s, p.height * s); return; }
    wait.set(cv, id); if (!pt) pt = setTimeout(pump, 0); };
  const pump = () => { pt = 0; const [cv, id] = wait.entries().next().value || []; if (!cv) return document.body.classList.add('pics'); wait.delete(cv); if (cv.isConnected) { const k = picKey(id); if (!pics.has(k)) { if (pics.size > 60) pics.delete(pics.keys().next().value); pics.set(k, shoot(id)); } put(cv, id); } if (!pt) pt = setTimeout(pump, 0); };

  // ---------- the run order strip ----------
  let theme = {}, bar = null, opt = {}, lastSel = 0;
  const itemState = (id) => { const f = S.finding(); return f && f.op === id && S.st.gen[id] === 'current' ? ['bad', '1 to act on'] : S.STATE[S.st.gen[id]]; };
  const item = (id, i) => { const o = S.op(id), st = S.st, [t, w] = itemState(id), off = st.hidden[id]; return `<div class="it ${id === st.sel ? 'on' : ''} ${has(id) ? '' : 'nores'} ${off ? 'off' : ''}" data-sel="${id}" data-op-id="${id}" tabindex="${id === st.sel ? 0 : -1}" role="option" aria-selected="${id === st.sel}" aria-label="${i + 1} ${o.name}, ${w}${off ? ', toolpath hidden' : ''}"><canvas></canvas><i class="n">${i + 1}</i><button class="eye" data-eye="${id}" tabindex="-1" title="${off ? 'Show' : 'Hide'} the toolpath (V)">${I(off ? 'eyeoff' : 'eye')}</button><b>${o.name}</b><span class="state t-${t}">${I(t)}<span>${w}</span></span></div>`; };
  const sum = (ids) => { const m = new Map(); ids.forEach((id) => { const [t, w] = itemState(id); m.set(t, [w, (m.get(t) || [w, 0])[1] + 1]); }); return ['bad', 'busy', 'warn', 'unk', 'ok'].filter((t) => m.has(t)).map((t) => `<span class="state t-${t}" title="${m.get(t)[0]}">${I(t)}<span>${m.get(t)[1]}</span></span>`).join(''); };
  const strip = () => { const st = S.st, x = bar.scrollLeft, many = S.SETUPS.length > 1; bar.classList.toggle('many', many);
    bar.innerHTML = S.SETUPS.map((n, s) => { const ids = st.order.filter((i) => S.op(i).setup === s), fold = many && st.fold[s]; return `<div class="grp ${fold ? 'fold' : ''}" data-setup="${s}">${many ? `<button class="gh" data-fold="${s}" aria-expanded="${!fold}">${I(fold ? 'right' : 'down')}<b>${n}</b>${fold ? `<span>${ids.length} operations</span>` : ''}<span class="sum">${sum(ids)}</span></button>` : ''}${fold ? '' : `<div class="its" role="listbox" aria-label="Run order, ${n}">${ids.map((id) => item(id, st.order.indexOf(id))).join('')}</div>`}</div>`; }).join('') + `<button class="plus" data-act="na" title="Add toolpath" aria-label="Add toolpath">${I('plus')}</button>`;
    bar.scrollLeft = x; $$('.it', bar).forEach((e) => put($('canvas', e), +e.dataset.opId));
    if (lastSel !== st.sel) { lastSel = st.sel; const e = $('.it.on', bar); if (e) { const a = e.getBoundingClientRect(), b = bar.getBoundingClientRect(); if (a.left < b.left + 30) bar.scrollLeft -= b.left + 60 - a.left; if (a.right > b.right - 30) bar.scrollLeft += a.right - b.right + 60; } } edges();
    if (shown && !$(`.it[data-op-id="${shown}"]`, bar)) hide(true); else if (shown) card(shown); };
  const edges = () => { bar.classList.toggle('more-l', bar.scrollLeft > 4); bar.classList.toggle('more-r', bar.scrollLeft + bar.clientWidth < bar.scrollWidth - 4); };

  // ---------- the preview card ----------
  let shown = 0, t0 = 0, t1 = 0, mute = 0, cardEl = null;
  const KV = { 1: ['stepover', 'dpp'], 2: ['stepover', 'dpp', 'leave'], 3: ['scallop', 'step'], 4: ['depth'] };
  const card = (id) => { const o = S.op(id), s = stock(id), st = S.st, f = S.finding(), ch = changed(id), e = $(`.it[data-op-id="${id}"]`, bar); if (!e) return; if (!cardEl) { cardEl = document.createElement('div'); cardEl.id = 'card'; cardEl.setAttribute('role', 'tooltip'); document.body.append(cardEl); }
    const last = s.last ? `after ${st.order.indexOf(s.last) + 1} ${S.op(s.last).name}` : 'before the first cut', cap = s.ok ? '' : `No result. ${opt.follow ? 'The view' : 'The picture'} shows the stock ${last}.`;
    cardEl.className = `on ${opt.follow ? 'text' : ''} ${s.ok ? '' : 'nores'}`; cardEl.dataset.id = id;
    cardEl.innerHTML = `${opt.follow ? '' : '<div class="pic"><canvas></canvas></div>'}<div class="ct"><h2><i>${st.order.indexOf(id) + 1}</i>${o.name}</h2><p>${S.TOOLS[o.tool].label}</p>${f && f.op === id ? `<p class="t-bad bigf">${I('bad')}<span>Runs ${f.more}</span></p>` : ''}${stateLine(id)}${cap ? `<p class="cap">${cap}</p>` : ''}<dl>${[...KV[o.base], 'feed', 'spindle'].map((k) => { const fd = S.field(id, k); return `<dt>${fd.label}</dt><dd>${S.fmt(id, k)} ${fd.unit}${ch.includes(k) ? `<small>result: ${S.fmt(id, k, resVals(id)[k])}</small>` : ''}</dd>`; }).join('')}</dl></div>`;
    const a = e.getBoundingClientRect(), b = bar.getBoundingClientRect(), w = cardEl.offsetWidth, x = Math.max(8, Math.min(innerWidth - w - 8, (Math.max(a.left, b.left) + Math.min(a.right, b.right)) / 2 - w / 2)); cardEl.style.left = x + 'px'; cardEl.style.bottom = innerHeight - a.top + 12 + 'px'; cardEl.style.setProperty('--ax', Math.max(14, Math.min(w - 14, a.left + a.width / 2 - x)) + 'px');
    const c = $('canvas', cardEl); if (c) put(c, id); if (shown !== id) { shown = id; if (opt.onSweep) opt.onSweep(id); } $$('.it', bar).forEach((q) => q.classList.toggle('peek', q === e)); };
  const show = (id, now) => { clearTimeout(t1); clearTimeout(t0); if (shown || now) return card(id); t0 = setTimeout(() => card(id), 220); };
  const hide = (now) => { clearTimeout(t0); clearTimeout(t1); const f = () => { if (cardEl) cardEl.className = ''; $$('.it.peek').forEach((q) => q.classList.remove('peek')); if (shown) { shown = 0; if (opt.onSweep) opt.onSweep(0); } }; now ? f() : t1 = setTimeout(f, 140); };

  // ---------- reorder and hide ----------
  let past = null;
  const move = (id, to) => { const st = S.st, from = st.order.indexOf(id); if (to === from) return; const g = st.order.filter((i) => S.op(i).setup === S.op(id).setup), lo = st.order.indexOf(g[0]), hi = lo + g.length - 1; to = Math.max(lo, Math.min(hi, to)); if (to === from) return;
    past = { order: [...st.order], gen: { ...st.gen }, n: st.hist.length }; const q = st.order.filter((i) => i !== id); q.splice(to, 0, id); st.order = q; q.slice(Math.min(from, to), hi + 1).forEach((i) => { if (st.gen[i] !== 'none') st.gen[i] = 'stale'; }); if (st.sim === 'done') st.sim = 'none'; S.emit('all'); S.say(`${S.op(id).name} is now number ${to + 1}. Ctrl Z puts it back.`); };
  addEventListener('keydown', (e) => { if ((e.ctrlKey || e.metaKey) && e.key === 'z' && past && past.n === S.st.hist.length && !e.target.matches('input')) { e.preventDefault(); e.stopImmediatePropagation(); S.st.order = past.order; S.st.gen = past.gen; past = null; S.emit('all'); } }, true);
  const eye = (id) => { const h = S.st.hidden; h[id] ? delete h[id] : h[id] = 1; S.emit('all'); };
  const mount = (el, o) => { bar = el; opt = o; theme = o.theme; bar.addEventListener('scroll', () => { edges(); if (shown) hide(true); }); let block = false;
    bar.addEventListener('wheel', (e) => { if (bar.scrollWidth > bar.clientWidth && !e.deltaX) { e.preventDefault(); bar.scrollLeft += e.deltaY; } }, { passive: false });
    bar.addEventListener('pointerover', (e) => { const t = e.target.closest('.it'); if (!t || bar.classList.contains('sorting')) return; const id = +t.dataset.opId; if (id === mute) return; mute = 0; show(id); });
    bar.addEventListener('pointerout', (e) => { const t = e.relatedTarget && e.relatedTarget.closest && e.relatedTarget.closest('.it'); if (!t) { if (e.target.isConnected) mute = 0; hide(); } });
    bar.addEventListener('focusin', (e) => { const t = e.target.closest('.it'); if (t && t.matches(':focus-visible') && !mute) show(+t.dataset.opId, true); }); bar.addEventListener('focusout', () => hide());
    bar.addEventListener('click', (e) => { if (block) { e.stopPropagation(); e.preventDefault(); return; } const y = e.target.closest('[data-eye]'), g = e.target.closest('[data-fold]'), t = e.target.closest('.it'); if (y) { e.stopPropagation(); return eye(+y.dataset.eye); } if (g) { e.stopPropagation(); const k = g.dataset.fold; S.st.fold[k] = !S.st.fold[k]; hide(true); return S.emit('all'); } if (t) { mute = +t.dataset.opId; hide(true); } });
    bar.addEventListener('keydown', (e) => { const t = e.target.closest('.it'); if (!t || e.target !== t) return; const id = +t.dataset.opId, d = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (d && e.altKey) { e.preventDefault(); e.stopPropagation(); return move(id, S.st.order.indexOf(id) + d); } if (d) { e.preventDefault(); const all = $$('.it', bar), n = all[all.indexOf(t) + d]; if (n) { mute = 0; n.scrollIntoView({ block: 'nearest', inline: 'nearest' }); n.focus({ preventScroll: true }); } return; }
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); return S.select(id); } if (e.key === 'v' || e.key === 'V') { e.stopPropagation(); return eye(id); } if (e.key === 'Escape') hide(true); });
    bar.addEventListener('pointerdown', (e) => { const t = e.target.closest('.it'); block = false; if (!t || e.button || e.target.closest('.eye')) return; const id = +t.dataset.opId, its = $$('.it', t.parentNode), rs = its.map((q) => q.getBoundingClientRect()), from = its.indexOf(t), X = e.clientX, base = S.st.order.indexOf(+its[0].dataset.opId); let to = from, on = false;
      const mv = (m) => { const d = m.clientX - X; if (!on) { on = true; hide(true); bar.classList.add('sorting'); t.classList.add('lift'); } const c = rs[from].left + rs[from].width / 2 + d; to = rs.filter((r, i) => i !== from && r.left + r.width / 2 < c).length; const wd = rs[from].width + (rs[1] ? rs[1].left - rs[0].right : 0); its.forEach((q, i) => { if (q === t) q.style.transform = `translate(${d}px,-4px)`; else q.style.transform = i > from && i <= to ? `translateX(${-wd}px)` : i < from && i >= to ? `translateX(${wd}px)` : ''; }); };
      const up = (ok) => { if (!on) return; block = true; setTimeout(() => { block = false; }, 60); bar.classList.remove('sorting'); its.forEach((q) => { q.style.transform = ''; q.classList.remove('lift'); }); mute = id; if (ok) move(id, base + to); };
      S.drag(e, { keep: [], min: 7, axis: 'x', cls: '', move: mv, end: () => up(true), back: () => up(false) }); }); };

  // ---------- the 3D scene of one operation, the section handle, the height planes ----------
  const scene = (id, o = {}) => { const st = S.st, op = S.op(id), s = stock(id), draw = !o.sweep, ok = draw && s.ok && !st.hidden[id], look = o.sweep ? 'stock' : st.look, p = ok ? path(id) : null, y0 = V3.LO + st.section / 100 * (V3.HI - V3.LO), r = op.region || {}, yy = (r.y || [0, 100]), xx = (r.x || [0, 100]);
    const pos = p && p.cut.length ? V3.near(p.cut, Math.max(xx[0] + 8, Math.min(xx[1] - 8, 70)), Math.max(y0 + 14, Math.min(yy[1] - 8, Math.max(yy[0] + 10, 50))), y0 + 3) : [70, Math.max(y0 + 20, 50), V3.TOP + 7], kind = S.TOOLS[op.tool].kind;
    const paths = draw ? S.OPS.filter((q) => (q.id === id || st.draw === 'all') && has(q.id) && !st.hidden[q.id]).sort((a) => (a.id === id ? 1 : -1)).map((q) => ({ ...path(q.id), rap: q.id === id ? path(q.id).rap : null, color: q.id === id ? theme.line : theme.other })) : [];
    return { surf: look === 'before' ? s.prev : s.surf, prev: o.sweep && s.ok ? s.prev : null, part: look === 'part', vals: S.V0, section: st.section, paths, tool: draw && look !== 'part' ? { kind, pos } : null, pos, y0 }; };
  const viewNote = () => { const id = S.st.sel, s = stock(id); if (S.st.look === 'part') return ''; if (!s.ok) return `${I('unk')}No toolpath yet. The view shows the stock before.`; if (S.st.gen[id] === 'stale') return `${I('warn')}The view shows the last result.`; return S.st.hidden[id] ? `${I('eyeoff')}The toolpath is hidden.` : ''; };
  const tools = () => { const st = S.st, seg = (k, l) => `<span class="seg">${l.map(([v, t]) => `<button data-set="${k}=${v}" aria-pressed="${st[k] === v}">${t}</button>`).join('')}</span>`; return `<span class="tg">Show${seg('look', [['stock', 'Cut stock'], ['part', 'Part'], ['before', 'Stock before']])}</span><span class="tg">Toolpaths${seg('draw', [['selected', 'Selected'], ['all', 'All']])}</span><button class="hidep" data-clean>Hide panels<kbd>H</kbd></button>`; };
  const clean = (on) => { document.body.classList.toggle('clean', on); hide(true); if (on) S.say('Press H to show the panels.'); setTimeout(() => dispatchEvent(new Event('resize')), 0); };
  document.addEventListener('click', (e) => { if (e.target.closest('[data-clean]')) clean(true); });
  document.addEventListener('keydown', (e) => { if (e.target.matches('input,select') || e.ctrlKey || e.metaKey || e.altKey) return; const c = document.body.classList.contains('clean'); if (e.key === 'h' || e.key === 'H') clean(!c); else if (c && e.key === 'Escape') clean(false); });
  const grip = (el, view) => { el.innerHTML = '<svg class="i" viewBox="0 0 16 16"><path d="M5 4.5L1.8 8 5 11.5M11 4.5L14.2 8 11 11.5M2 8h12"/></svg>'; el.setAttribute('aria-label', 'Section position'); const L = V3.HI - V3.LO, set = (v) => { S.st.section = Math.min(92, Math.max(0, v)); S.emit('value'); }, P = (y) => view.project([V3.LO, y, V3.BOT]);
    view.listeners.push(() => { const g = P(V3.LO + S.st.section / 100 * L); el.style.left = g[0] + 'px'; el.style.top = g[1] + 'px'; });
    el.addEventListener('pointerdown', (e) => { e.preventDefault(); const s0 = S.st.section, y0 = V3.LO + s0 / 100 * L, a = P(y0), b = P(y0 + 10), d = [(b[0] - a[0]) / 10, (b[1] - a[1]) / 10], l = d[0] ** 2 + d[1] ** 2, X = e.clientX, Y = e.clientY; S.drag(e, { keep: ['section'], cls: '', move: (m) => set(s0 + ((m.clientX - X) * d[0] + (m.clientY - Y) * d[1]) / l / L * 100), end: () => {} }); });
    el.addEventListener('keydown', (e) => { const d = { ArrowUp: 3, ArrowRight: 3, ArrowDown: -3, ArrowLeft: -3 }[e.key]; if (d) { e.preventDefault(); set(S.st.section + d); } }); };
  const planes = (view) => { const st = S.st, o = S.op(st.sel); if (st.tab !== 'heights') return ''; const at = [], k = keys(); let h = ''; o.heights.forEach((f) => { const z = S.val(o.id, f.k); if (z === null) return; const q = [[V3.LO, V3.LO], [V3.HI, V3.LO], [V3.HI, V3.HI], [V3.LO, V3.HI]].map(([a, b]) => view.project([a, b, z]).map((m) => m.toFixed(1)).join()), e = view.project([V3.LO, V3.LO, z]); h += `<polygon class="pl ${k.includes(f.k) ? 'hot' : ''}" data-dim="${f.k}" points="${q.join(' ')}"/>`; at.push([e, f]); });
    let py = -99; at.sort((a, b) => a[0][1] - b[0][1]).forEach(([e, f]) => { const y = Math.max(py + 20, e[1]); py = y; h += `<path class="ld" d="M${e[0]} ${e[1]}L${e[0] - 14} ${y}H${e[0] - 20}"/><text class="pn ${k.includes(f.k) ? 'hot' : ''}" data-dim="${f.k}" x="${e[0] - 25}" y="${y + 4}" text-anchor="end">${f.label}</text>`; }); return h; };
  const nav = () => `<nav class="ws">${['Setup', 'Toolpaths', 'Simulation', 'Readiness'].map((w, i) => `<button data-act="${i === 1 ? '' : 'na'}" ${i === 1 ? 'aria-current="page"' : ''}>${w}</button>`).join('')}</nav>`;
  return { $, $$, has, stock, path, scene, status, nav, inspector, diagrams, chart, relight, lit, keys, mount, strip, tools, viewNote, grip, planes, hide, get shown() { return shown; } };
})();
