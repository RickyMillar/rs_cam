/**
 * The driver of the checks. It starts a headless Chrome with its own empty profile, and it sends real pointer and
 * key input through the debugging protocol. No window opens on the screen, and the page can reach only this PC.
 */
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const CODES = { Enter: 13, Escape: 27, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Tab: 9, Delete: 46, Home: 36, End: 35, F2: 113, ' ': 32 };
const MODS = { alt: 1, ctrl: 2, shift: 8 };

export async function browser({ width = 1920, height = 1080 } = {}) {
  const profile = mkdtempSync(join(tmpdir(), 'rs-web-check-'));
  const chrome = spawn(
    'google-chrome',
    ['--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run', '--hide-scrollbars',
      '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--disable-background-networking',
      '--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', `--window-size=${width},${height}`, 'about:blank'],
    { stdio: 'ignore' },
  );
  let url;
  for (let i = 0; i < 150 && !url; i++) {
    await wait(100);
    try {
      const port = readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0];
      const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      url = pages.find((p) => p.type === 'page')?.webSocketDebuggerUrl;
    } catch {
      // Chrome is not ready.
    }
  }
  if (!url) throw new Error('Chrome did not start');
  const socket = new WebSocket(url);
  await new Promise((r) => {
    socket.onopen = r;
  });

  const answers = new Map();
  const errors = [];
  const requests = [];
  /** Each answer that is not good. A missing door of the engine shows here. */
  const refused = [];
  let id = 0;
  socket.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id) {
      answers.get(d.id)?.(d.result ?? d.error);
      answers.delete(d.id);
    } else if (d.method === 'Runtime.exceptionThrown') {
      errors.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text);
    } else if (d.method === 'Runtime.consoleAPICalled' && d.params.type === 'error') {
      errors.push(d.params.args.map((a) => a.value ?? a.description).join(' '));
    } else if (d.method === 'Network.requestWillBeSent') requests.push(d.params.request.url);
    else if (d.method === 'Network.responseReceived' && d.params.response.status >= 400) refused.push(`${d.params.response.status} ${new URL(d.params.response.url).pathname}`);
  };
  const send = (method, params = {}) =>
    new Promise((r) => {
      answers.set(++id, r);
      socket.send(JSON.stringify({ id, method, params }));
    });
  for (const d of ['Page', 'Runtime', 'Network']) await send(`${d}.enable`);
  await send('Emulation.setFocusEmulationEnabled', { enabled: true });
  const size = (w, h) => send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await size(width, height);

  const run = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(`${expression.slice(0, 200)}: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`);
    return r.result?.value;
  };
  const frame = () => run('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>setTimeout(r,8))))');
  const until = async (expression, ms = 20000) => {
    for (const end = Date.now() + ms; Date.now() < end; await wait(60)) if (await run(expression)) return true;
    return false;
  };
  /** The middle of the first visible element. `text` selects the element with this text, or that starts with it. */
  const place = async (q, text) => {
    if (Array.isArray(q)) return q;
    const at = await run(`(()=>{const t=${JSON.stringify(text ?? '')},all=[...document.querySelectorAll(${JSON.stringify(q)})].filter(e=>e.getBoundingClientRect().width);
      const e=t===''?all[0]:all.find(e=>e.textContent.trim()===t)??all.find(e=>e.textContent.trim().startsWith(t))??all.find(e=>e.textContent.includes(t));
      if(!e)return null;e.scrollIntoView({block:'nearest',inline:'nearest'});const r=e.getBoundingClientRect();return[r.x+r.width/2,r.y+r.height/2]})()`);
    if (!at) throw new Error(`There is no ${q}${text ? ` with the text ${text}` : ''}`);
    return at;
  };
  const mouse = (type, [x, y], o = {}) =>
    send('Input.dispatchMouseEvent', { type, x, y, button: o.up ? 'none' : (o.button ?? 'left'), buttons: o.up ? 0 : o.button === 'right' ? 2 : 1, clickCount: o.up ? 0 : 1, modifiers: o.mods ?? 0 });
  const click = async (q, text, o = {}) => {
    await frame();
    const at = await place(q, text);
    await mouse('mouseMoved', at, { up: true });
    await mouse('mousePressed', at, o);
    await mouse('mouseReleased', at, o);
    await frame();
  };
  const grab = async (q, dx, dy = 0, o = {}) => {
    const at = await place(q);
    await mouse('mouseMoved', at, { up: true });
    await mouse('mousePressed', at, o);
    const steps = 8;
    for (let i = 1; i <= steps; i++) {
      await mouse('mouseMoved', [at[0] + (dx * i) / steps, at[1] + (dy * i) / steps], o);
      await wait(12);
    }
    await frame();
    return [at[0] + dx, at[1] + dy];
  };
  const drop = async (at, o = {}) => {
    await mouse('mouseReleased', at, o);
    await frame();
  };
  const key = async (name, ...mods) => {
    const modifiers = mods.reduce((a, m) => a + MODS[m], 0);
    const text = !mods.includes('ctrl') && (name.length === 1 || name === 'Enter') ? (name === 'Enter' ? '\r' : name) : undefined;
    const code = CODES[name] ?? ({ '[': 219, ']': 221, '?': 191, '.': 190 }[name] ?? name.toUpperCase().charCodeAt(0));
    await send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', key: name, text, windowsVirtualKeyCode: code, modifiers });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', key: name, windowsVirtualKeyCode: code, modifiers });
    await frame();
  };

  return {
    errors,
    requests,
    refused,
    size,
    run,
    frame,
    until,
    place,
    mouse,
    click,
    grab,
    drop,
    key,
    drag: async (q, dx, dy, o) => drop(await grab(q, dx, dy, o), o),
    hover: async (q, text) => mouse('mouseMoved', await place(q, text), { up: true }),
    /** Opens a number field, writes a value and applies it. */
    put: async (q, value) => {
      await click(q);
      await run('document.activeElement.select?.()');
      await send('Input.insertText', { text: String(value) });
      await key('Enter');
    },
    type: (text) => send('Input.insertText', { text }),
    text: (q) => run(`document.querySelector(${JSON.stringify(q)})?.innerText ?? ''`),
    count: (q) => run(`document.querySelectorAll(${JSON.stringify(q)}).length`),
    open: async (address) => {
      await send('Page.navigate', { url: address });
      if (!(await until("!!document.querySelector('.page')", 30000))) throw new Error('The page did not start');
      await run('document.fonts.ready.then(()=>1)');
      await frame();
    },
    shot: async (file) => {
      const r = await send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(file, Buffer.from(r.data, 'base64'));
    },
    close: async () => {
      socket.close();
      const gone = new Promise((r) => chrome.once('exit', r));
      chrome.kill();
      await gone;
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
    },
  };
}
