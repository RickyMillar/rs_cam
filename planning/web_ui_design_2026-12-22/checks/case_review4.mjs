/* The faults of REVIEW4.md. Each fault has one case or more. */
import fs from 'node:fs'; import { DIR } from './lib.mjs';
const CROSS = fs.readFileSync(DIR + '/cross.js', 'utf8');
export default (b) => {
  const { open, U, T, ev, click, put, type, key, mod, hover, has, txt, inc, size, done, fast, M, frame, until, sl } = b;
  const R = { 1: {}, 2: {}, 3: {}, 4: {} }, cur = { 1: 'current', 2: 'current', 3: 'current', 4: 'current' }, ran = { res: R, gen: cur, sim: 'done' }, su = 'S.st.su', why = txt('#why');
  // one refused value: the project does not change, and one line says why
  const no = async (name, q, v, text, get) => { const a = await ev(get); await put(q, v); await T(`${name}: ${v}`, `[JSON.stringify(${get}),${why}.includes(${JSON.stringify(text)}),document.querySelectorAll('#why').length]`, [JSON.stringify(a), true, 1]); };
  // each number field of the page takes three wrong values. No value of the state can change.
  const sweep = `(async()=>{const w=t=>new Promise(r=>setTimeout(r,t)),f=()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))),bad=[],snap=()=>JSON.stringify([S.st.vals,S.st.su,S.st.simres,S.st.pw]),n=()=>[...document.querySelectorAll('.insp .fld[data-f],.insp .fld[data-p]')];let c=0;for(let i=0;i<n().length;i++){for(const v of ['abc','-1e9','1e9']){const e=n()[i];if(!e||e.matches('[aria-disabled=true]'))continue;const nm=(e.dataset.f||e.dataset.p)+' '+v,a=snap();e.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));const x=document.activeElement;if(!x||x.tagName!=='INPUT'){if(e.matches('.info,.pickc'))continue;bad.push('no input '+nm);continue}x.value=v;x.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));await f();if(snap()!==a)bad.push('changed '+nm);if(!document.getElementById('why'))bad.push('no reason '+nm);c++}}return [c>5,bad]})()`;
  // a change of state in the open page is much faster than a new page
  const go = async (st) => { await ev(`Object.assign(S.st,${JSON.stringify({ ws: 'tool', ...st })});S.emit('all')`); await frame(); };
  return [
    ['G1 a wrong value in Setup', async () => {
      await open(U({ ws: 'setup' })); await click('[data-u="it:stock"]'); const f = (p) => `.fld[data-p="${p}"]`;
      for (const [v, t] of [['-5', 'X must be more than 0. It stays 110.00 mm.'], ['0', 'X must be more than 0'], ['abc', 'X must be a number'], ['99999', 'X must be 5000 mm or less']]) await no('Stock X', f('stock.x'), v, t, `${su}?${su}.stock.x:110`);
      await T('no undo step appears', 'P.past.length', 0); await M('mousePressed', 900, 500); await M('mouseReleased', 900, 500, 0); await frame(); await T('a click removes the line', `!${has('#why')}`); await put(f('stock.x'), '120,5'); await T('a good value applies, with a comma also', `[${su}.stock.x,!!document.querySelector('#why')]`, [120.5, false]);
    }],
    ['G1 a wrong value in Toolpaths and Simulation', async () => {
      await open(U({ sel: 2 })); const f = (k) => `.fld[data-f="${k}"]`;
      await no('Stepover', f('stepover'), '-1', 'Stepover must be more than 0', "S.val(2,'stepover')"); await no('Feed rate', f('feed'), 'abc', 'Feed rate must be a number', "S.val(2,'feed')"); await no('Spindle', f('spindle'), '70000', 'Spindle must be 60000 RPM or less', "S.val(2,'spindle')");
      await put(f('plunge'), '4000'); await T('a real value above the old field limit applies', "S.val(2,'plunge')", 4000);
      await open(U({ sel: 2, ws: 'sim', simtab: 'project', ...ran })); await ev(`document.querySelectorAll('.insp .fh').forEach(e=>e.getAttribute('aria-expanded')==='false'&&/esolution|etting/.test(e.textContent)&&e.click())`); if (await ev(has('[data-num="simres"]'))) { await ev(`(()=>{const e=document.querySelector('[data-num=simres]');e.value='9';e.dispatchEvent(new Event('change',{bubbles:true}))})()`); await T('Simulation resolution', `[S.st.simres===9,${why}.includes('Resolution must be 5 mm or less')]`, [false, true]); }
    }],
    ...[['passes 1', { sel: 1 }], ['passes 2', { sel: 2 }], ['passes 3', { sel: 3 }], ['passes 4', { sel: 4 }], ['heights', { sel: 2, tab: 'heights' }], ['linking', { sel: 2, tab: 'linking', vals: { 2: { entry: 'Helix', lead: true } } }], ['geometry', { sel: 4, tab: 'geometry' }], ['stock', { ws: 'setup', it: 'stock' }], ['machine', { ws: 'setup', it: 'machine' }], ['output', { ws: 'setup', it: 'post' }], ['tool', { ws: 'setup', it: 'tool.1' }], ['pins', { ws: 'setup', big: true, it: 'pins', fs: 1 }]].map(([n, st]) => [`G1 each number field: ${n}`, async () => { await open(U(st)); const r = await ev(sweep); await T('no field takes a wrong value', JSON.stringify(r[1].slice(0, 8)), []); if (!/geometry|heights|pins/.test(n)) await T('the case has fields', `${r[0]}`, true); }]),
    ['G2 messages have names', async () => {
      await open(U({ ws: 'setup', big: true, it: 'setup.1', fs: 1 })); await click('[data-w="setups.1.face=Front"]'); await mod('z', 90, 2); await T('undo of the face', txt('#say'), 'Undone: face up of Setup 2.');
      // each kind of value gives a name for a person. No message has a path in it.
      const r = await ev(`(()=>{const s=P.norm?P.norm():0,q=S.st.su||s,out=[],walk=(o,p)=>{for(const k in o){const v=o[k],n=p?p+'.'+k:k;if(v&&typeof v==='object')walk(v,n);else out.push(n)}};walk(S.st.su,'');return out.filter(p=>!/^(libs|machs)/.test(p)).map(p=>[p,P.what(p).replace(/\\.(stl|dxf|svg|step)\\b/g,'')]).filter(([p,w])=>/[a-z]\\.[a-z0-9]|undefined|null|NaN/.test(w)||w===p).map(a=>a.join(' = '))})()`); await T('no path in a name', JSON.stringify(r), []);
      await click('.insp [aria-label="Z rotation"] button:nth-child(2)'); await mod('z', 90, 2); await T('no message of the page shows a path', `S.said.filter(t=>/\\b[a-z]+\\.\\w+\\.\\w+/.test(t))`, []);
    }],
    ['G3 one owner of the findings', async () => {
      const facts = `(()=>{const q=X.all(),n=q.length,ids=S.st.order,bad=ids.filter(i=>X.finds(i).length);return[n,bad]})()`;
      await open(U(ran)); await T('four things to act on', facts, [4, [1, 2, 3, 4]]); await T('the top bar', txt('.find b'), '4 to act on'); await T('each thumbnail has its state and its number', `[...document.querySelectorAll('.it[data-op-id]')].map(e=>[e.querySelector('.state:not(.fnd)').textContent.trim(),e.querySelector('.fnd span').textContent])`, [['Current', '1'], ['Current', '1'], ['Current', '1'], ['Current', '2']]);
      await T('the panel shows the two facts', `[...document.querySelectorAll('.st2 .state')].map(e=>e.textContent.trim())`, ['Current', '1 to act on']);
      await hover('.it[data-op-id="4"]'); await until(has('#card.on')); await T('the hover card lists them', `document.querySelectorAll('#card .bigf').length`, 2);
      await open(U({ ...ran, ws: 'sim' })); await T('the timeline has the same marks', `[...document.querySelectorAll('.op[data-sid]')].filter(e=>e.querySelector('.t-ok')).length`, 0); await T('the count on the timeline', txt('[data-x="mark:ex"] b'), '4'); await T('the Warnings count', `[...document.querySelectorAll('.insp [role=tab]')].find(e=>/Warnings/.test(e.textContent)).textContent.replace(/\\D/g,'')`, '4');
      await open(U({ ...ran, ws: 'ready' })); await T('Readiness has the same list', `X.all().every(z=>document.querySelector('.insp').textContent.includes(X.findName(z)))`);
      await click('[data-x="show:0"]'); await open(U({ ...ran, ws: 'tool', sel: 1 })); await put('.fld[data-f="feed"]', 2400); await T('the correct feed removes one finding everywhere', `[X.finds(1).length,${txt('.find b')}]`, [0, '2 to act on']);
    }],
    ['G3 the findings after a run', async () => {
      await open(U({ gen: cur, res: R })); await ev(`S.st.simr.res={};S.emit('all')`); await T('a simulation finding needs a simulation of the same values', `[X.all().length,X.finds(3).length]`, [1, 0]); await fast(); await click('[data-x="simall"]'); await done(); await T('after the simulation', `[X.all().length,X.finds(3).length,${txt('.find b')}]`, [4, 1, '4 to act on']);
      await open(U({ ...ran, ws: 'tool', sel: 3 })); await put('.fld[data-f="feed"]', 2000); await T('an out of date operation has no findings, and each place says out of date', `[X.finds(3).length,document.querySelector('.it[data-op-id="3"] .state').textContent.trim(),!!document.querySelector('.it[data-op-id="3"] .fnd')]`, [0, 'Out of date', false]); await click('[data-set="ws=sim"]'); await T('the timeline mark is a warning', `[!!document.querySelector('.op[data-sid="3"] .t-warn'),!!document.querySelector('.op[data-sid="3"] .t-ok')]`, [true, false]);
    }],
    ['G3 the setup cards say the same', async () => { await open(U({ ...ran, ws: 'setup' })); await T('a good face has no mark', `document.querySelectorAll('.it.su .t-bad').length`, 0); }],
    ['G4 G5 G6 the setup', async () => {
      await open(U({ ws: 'setup', big: true, it: 'setup.1', fs: 1 })); await T('G4 the mark has its own words, the face has no mark', `[...document.querySelectorAll('.it.su')].map(e=>[/current/.test(e.querySelector('.state').textContent),e.querySelector('.fu1').textContent,!!e.querySelector('.fu1 .i')])`, [[true, 'Top face up', false], [true, 'Bottom face up', false]]);
      await click('[data-w="setups.1.face=Front"]'); await T('G5 the project row keeps the size of the project', `${inc('[data-u="it:stock"]', '140 × 140 × 25')}&&${inc('.insp', 'lies 140 × 25 × 140 mm')}`);
      await T('G6 a finding beside the field, on the card and in the list', `[${inc('.fnd1', 'Front face up has none')},${inc('.it.su.on', 'No work zero')},P.finds().length,P.datum(1)]`, [true, true, 1, null]); await click('.fnd1 [data-u^="zero:"]'); await T('the button gives another zero', `[P.finds().length,!!document.querySelector('.fnd1'),!!P.datum(1)]`, [0, false, true]);
      await open(U({ ws: 'ready', big: true })); await T('no setup finding for a good project', `X.all().filter(z=>z.k==='zero').length`, 0);
    }],
    ['G7 toolpaths of the finished part', async () => {
      await open(U({ ...ran, look: 'fin' })); await T('no choice is lit', `document.querySelectorAll('.offc [aria-pressed=true]').length+','+document.querySelectorAll('.offc').length`, '0,1'); await T('no toolpath in the view', '!S.st.look||S.st.look==="fin"'); await click('.offc button:last-child'); await T('a click shows the toolpaths', `[S.st.look,S.st.draw,document.querySelectorAll('.offc').length]`, ['stock', 'all', 0]);
    }],
    ...[1, 2, 3, 4].map((sel) => [`G8 no label touches a line, operation ${sel}`, async () => {
      for (const [w, h] of [[1920, 1080], [1500, 1000], [1280, 720]]) { await size(w, h); await open(U({ ...ran, sel })); await T(`Toolpaths at ${w}`, CROSS, []); await go({ ws: 'sim', sel, ph: [0.02, 0.3, 0.7, 0.995][sel - 1] }); await T(`Simulation at ${w}`, CROSS, []); for (const q of ['heat', 'met-chip', 'met-defl', 'met-power', 'met-force']) if (await ev(has(`[data-x="big:${q}"]`))) { await click(`[data-x="big:${q}"]`); await T(`larger ${q} at ${w}`, CROSS, []); await key('Escape'); } }
    }, 9]),
    ['G9 labels stay clear of the panels', async () => {
      for (const [w, h] of [[1920, 1080], [1500, 1000], [1280, 720]]) for (const st of [{ ws: 'setup', it: 'stock' }, { ws: 'setup' }, { ws: 'setup', big: true, it: 'setup.1', fs: 1 }]) { await size(w, h); await open(U(st)); await T(`${w} ${JSON.stringify(st)}`, `(()=>{const r=e=>e.getBoundingClientRect(),p=['#top','#vb','.insp','#setupp'].map(q=>document.querySelector(q)).filter(e=>e&&e.offsetWidth).map(e=>[e.id||'insp',r(e)]);return[...document.querySelectorAll('#ov text')].filter(t=>r(t).width&&/face up/.test(t.textContent)).flatMap(t=>p.filter(([,q])=>{const a=r(t);return a.left<q.right&&a.right>q.left&&a.top+2<q.bottom&&a.bottom-2>q.top}).map(([n])=>t.textContent+' under '+n))})()`, []); }
    }],
    ['G10 the hover text goes away', async () => {
      await open(U({ sel: 2 })); const on = `document.querySelector('#tip').classList.contains('on')`; await hover('.find'); await until(on, 1500); await T('a hover shows it', on); await key('j'); await T('a key press removes it', `!(${on})`); await sl(700); await T('it does not come back by itself', `!(${on})`); await hover('.find'); await M('mouseMoved', 800, 500, 0); await hover('.find'); await until(on, 1500); await T('it comes back after a move', on); await click('.find'); await T('a click removes it', `!(${on})`);
    }],
    ...[1280, 1366, 1500, 1600, 1920, 2560].map((w) => [`F11 each workspace and tab at ${w}`, async () => {
      await size(w, w === 1500 ? 1000 : Math.round(w * 9 / 16)); await open(U(ran)); for (const st of [...['geometry', 'passes', 'heights', 'linking'].flatMap((tab) => [1, 2, 3, 4].map((sel) => ({ tab, sel }))), ...['metrics', 'warn', 'nav', 'project'].map((simtab) => ({ ws: 'sim', simtab, sel: 2, ph: 0.4, ...ran })), { ws: 'ready', ...ran }, ...['stock', 'machine', 'post', 'pins', 'tool.1', 'setup.0'].map((it) => ({ ws: 'setup', it }))]) { await go(st); await T(JSON.stringify([st.ws, st.tab || st.simtab || st.it, st.sel]), `(()=>{const p=document.querySelector('.insp'),s=[...p.querySelectorAll('*'),p].filter(e=>e.scrollWidth>e.clientWidth+1&&/auto|scroll/.test(getComputedStyle(e).overflowX)&&e.clientWidth>0).map(e=>e.className),R=p.getBoundingClientRect().right,c=[...p.querySelectorAll('.fld,.dd,button')].filter(e=>e.getBoundingClientRect().width&&e.getBoundingClientRect().right>R+0.5).map(e=>e.className);return[...s,...c]})()`, []); }
    }, 8]),
  ];
};
