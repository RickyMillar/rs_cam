/* The browser driver of the checks. It starts a headless Chrome with its own empty profile and no network,
   and it sends real pointer and key input through the debugging protocol. No window opens on the screen. */
import { spawn } from 'node:child_process'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { fileURLToPath, pathToFileURL } from 'node:url';
export const DIR = path.dirname(fileURLToPath(import.meta.url)), ROOT = process.env.PAGES || path.dirname(DIR), BASE = pathToFileURL(ROOT + '/').href;
export const sl = (t) => new Promise((r) => setTimeout(r, t));
const FRAME = 'new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>setTimeout(r,4))))';

export async function browser(w = 1920, h = 1080) {
  const ud = fs.mkdtempSync(path.join(os.tmpdir(), 'web-check-'));
  const c = spawn('google-chrome', ['--headless=new', `--user-data-dir=${ud}`, '--remote-debugging-port=0', '--no-first-run', '--hide-scrollbars', '--disable-gpu-compositing', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--disable-background-networking', '--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', `--window-size=${w},${h}`, 'about:blank'], { stdio: 'ignore' });
  let ws; const pf = path.join(ud, 'DevToolsActivePort');
  for (let i = 0; i < 100 && !ws; i++) { await sl(100); try { const port = fs.readFileSync(pf, 'utf8').split('\n')[0]; ws = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === 'page')?.webSocketDebuggerUrl; } catch { /* Chrome is not ready */ } }
  if (!ws) throw Error('Chrome did not start');
  const s = new WebSocket(ws); await new Promise((r) => { s.onopen = r; }); let id = 0; const p = new Map(), errs = [], net = [];
  s.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) { p.get(d.id)(d.result || d.error); p.delete(d.id); } else if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text + ' at ' + (d.params.exceptionDetails.stackTrace?.callFrames || []).slice(0, 4).map((c) => `${c.functionName} ${c.url.split('/').pop().split('#')[0]}:${c.lineNumber + 1}:${c.columnNumber}`).join(' < ')); else if (d.method === 'Runtime.consoleAPICalled' && /error|warn/.test(d.params.type)) errs.push(d.params.args.map((a) => a.value).join(' ')); else if (d.method === 'Network.requestWillBeSent' && !/^(file|data|blob|about):/.test(d.params.request.url)) net.push(d.params.request.url); };
  const S = (method, params = {}) => new Promise((r) => { p.set(++id, r); s.send(JSON.stringify({ id, method, params })); });
  const ev = async (e) => { const r = await S('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) errs.push('EVAL ' + e.slice(0, 160) + ' ' + (r.exceptionDetails.exception?.description || r.exceptionDetails.text)); return r.result?.value; };
  for (const d of ['Page', 'Runtime', 'Network']) await S(d + '.enable'); await S('Emulation.setFocusEmulationEnabled', { enabled: true });
  // the checks draw the 3D view with few pixels, because the drawing runs on the processor. PIXELS=1 gives the full picture.
  const fine = (q) => S('Page.addScriptToEvaluateOnNewDocument', { source: `window.V3Q=${q}` }); await fine(+process.env.PIXELS || 0.2);
  const size = (a, b) => S('Emulation.setDeviceMetricsOverride', { width: a, height: b, deviceScaleFactor: 1, mobile: false }); await size(w, h);
  const frame = () => ev(FRAME);
  const ready = async () => { for (let i = 0; i < 480; i++) { await sl(25); if (await ev('!!document.body&&document.body.classList.contains("loaded")')) break; } await sl(50); await frame(); };
  const open = async (f) => { await S('Page.navigate', { url: 'about:blank' }); await S('Page.navigate', { url: BASE + f }); await ready(); };
  const U = (st) => 'r3.html#' + encodeURIComponent(JSON.stringify(st));
  // the middle of the first visible element
  const pos = (q) => ev(`(()=>{const e=[...document.querySelectorAll(${JSON.stringify(q)})].find(e=>e.getBoundingClientRect().width);if(!e)return null;e.scrollIntoView({block:'nearest',inline:'nearest'});const r=e.getBoundingClientRect();return[r.x+r.width/2,r.y+r.height/2]})()`);
  const M = (type, x, y, b = 1, modifiers = 0) => S('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' && !b ? 'none' : 'left', buttons: b, clickCount: 1, modifiers });
  const at = async (q) => { const a = typeof q === 'string' ? await pos(q) : q; if (!a) errs.push('no ' + q); return a; };
  const click = async (q) => { await frame(); const a = await at(q); if (!a) return; await M('mouseMoved', ...a, 0); await M('mousePressed', ...a); await M('mouseReleased', ...a, 0); await sl(15); await frame(); };
  const grab = async (q, dx, dy = 0, n = 6) => { const a = await at(q); if (!a) return null; await M('mouseMoved', ...a, 0); await M('mousePressed', ...a); for (let i = 1; i <= n; i++) { await M('mouseMoved', a[0] + dx * i / n, a[1] + dy * i / n); await sl(12); } await frame(); return [a[0] + dx, a[1] + dy]; };
  const drop = async (a) => { await M('mouseReleased', ...a, 0); await sl(20); await frame(); };
  const drag = async (q, dx, dy = 0) => { const a = await grab(q, dx, dy); if (a) await drop(a); };
  const hover = async (q) => { const a = await at(q); if (a) await M('mouseMoved', ...a, 0); return a; };
  const key = async (k, code) => { const t = k.length === 1 ? k : undefined; await S('Input.dispatchKeyEvent', { type: t || k === 'Enter' ? 'keyDown' : 'rawKeyDown', key: k, text: t || (k === 'Enter' ? '\r' : undefined), windowsVirtualKeyCode: code || ({ Enter: 13, Escape: 27, ArrowRight: 39, ArrowDown: 40, ArrowUp: 38, ArrowLeft: 37, Tab: 9 }[k]) || (k === '.' ? 190 : k.toUpperCase().charCodeAt(0)) }); await S('Input.dispatchKeyEvent', { type: 'keyUp', key: k }); await sl(50); };
  const type = async (t) => { for (const k of t) await key(k); };
  const mod = async (k, code, m) => { await S('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: k, windowsVirtualKeyCode: code, modifiers: m }); await S('Input.dispatchKeyEvent', { type: 'keyUp', key: k, windowsVirtualKeyCode: code, modifiers: m }); await sl(80); await frame(); };
  // put a value in a field: a click opens it, the text replaces the value, Enter applies it
  const put = async (q, v) => { await click(q); await ev('document.activeElement.select&&document.activeElement.select()'); await S('Input.insertText', { text: String(v) }); await key('Enter'); await frame(); };
  const shot = async (f) => { const r = await S('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(f, Buffer.from(r.data, 'base64')); };
  // a number for the picture that the 3D view shows
  const px = () => ev(`(()=>{const c=document.createElement('canvas');c.width=192;c.height=108;const g=c.getContext('2d');view.draw(true);g.drawImage(view.c,0,0,192,108);return[...g.getImageData(0,0,192,108).data].reduce((a,b,i)=>(a*31+b)>>>0,7)})()`);
  const has = (q) => `!!document.querySelector(${JSON.stringify(q)})`, txt = (q) => `(document.querySelector(${JSON.stringify(q)})||{textContent:''}).textContent`, inc = (q, t) => `${txt(q)}.includes(${JSON.stringify(t)})`, it = (n) => `.it[data-op-id="${n}"]`;
  const until = async (e, ms = 20000) => { const t = Date.now(); while (Date.now() - t < ms) { if (await ev(e)) return true; await sl(60); } return false; };
  const close = async () => { s.close(); c.kill(); await sl(250); fs.rmSync(ud, { recursive: true, force: true }); };
  const res = []; let e0 = 0; const quiet = () => { e0 = errs.length; };
  // each step also fails when the page has a new error, so the report names the step that made it
  const T = async (n, e, want) => { await frame(); if (errs.length > e0) { res.push([false, `page error before or in "${n}"`, errs.slice(e0).map((x) => String(x).split('\n')[0]).join('; ').slice(0, 300)]); e0 = errs.length; } const g = await ev(e), y = want === undefined ? !!g : JSON.stringify(g) === JSON.stringify(want); res.push([y, n, y ? '' : JSON.stringify(g)]); };
  // a click with the right button
  const rclick = async (q) => { const [x, y] = await at(q); for (const type of ['mousePressed', 'mouseReleased']) await S('Input.dispatchMouseEvent', { type, x, y, button: 'right', clickCount: 1 }); await frame(); };
  return { quiet, rclick, fine, S, ev, sl, size, frame, ready, open, U, pos, M, click, grab, drop, drag, hover, key, type, mod, put, shot, px, has, txt, inc, it, until, T, res, errs, net, close, fast: () => ev('X.speed.k=.04;1'), done: () => until('!X.run'), away: () => M('mouseMoved', 900, 420, 0) };
}
