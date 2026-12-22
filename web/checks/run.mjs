/**
 * The checks of the page against the real engine. `npm run check` runs all parts, and `npm run check export` runs one.
 *
 * Each part has its own engine, its own browser and its own copy of the project in a temporary folder. The engine gets
 * a temporary home folder, so no check reads or writes the libraries and the settings of a person.
 */
import { spawn, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { browser, wait } from './browser.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../..');
const ENGINE = process.env.RS_CAM_WEB ?? join(REPO, 'target/release-fast/rs_cam_web');
const PAGE = process.env.RS_CAM_PAGE ?? join(REPO, 'web/dist');
const SHOTS = process.env.RS_CAM_SHOTS;

async function open(name, withProject = true) {
  const home = mkdtempSync(join(tmpdir(), `rs-web-${name}-`));
  const job = join(home, 'job');
  cpSync(join(HERE, 'fixture'), job, { recursive: true });
  mkdirSync(join(home, 'out'));
  const env = { ...process.env, HOME: home, XDG_CONFIG_HOME: join(home, '.config'), XDG_DATA_HOME: join(home, '.local/share') };
  const start = (port) =>
    new Promise((ok, no) => {
      const args = [...(withProject ? [join(job, 'testpiece_mini.toml')] : []), '--port', String(port), '--page', PAGE];
      const engine = spawn(ENGINE, args, { cwd: home, env, stdio: ['ignore', 'pipe', 'pipe'] });
      let log = '';
      const read = (d) => {
        log += d;
        const at = /open http:\/\/127\.0\.0\.1:(\d+)/.exec(log);
        if (at) ok({ engine, port: Number(at[1]) });
      };
      engine.stdout.on('data', read);
      engine.stderr.on('data', read);
      engine.once('exit', () => no(new Error(`The engine stopped: ${log.slice(-600)}`)));
    });
  let { engine, port } = await start(0);
  const url = `http://127.0.0.1:${port}`;
  const b = await browser();
  const lines = [];
  let bad = 0;

  const t = {
    b,
    home,
    job,
    url,
    ok: (fact, text) => {
      if (!fact) bad++;
      lines.push(`  ${fact ? 'ok  ' : 'FAIL'} ${text}`);
    },
    json: async (path, body) => {
      const r = await fetch(url + path, body === undefined ? {} : { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
      return r.json();
    },
    state: () => t.json('/api/state'),
    /** Waits until the state of the engine is as `test` wants. */
    settle: async (test, ms = 40000) => {
      for (const end = Date.now() + ms; Date.now() < end; await wait(80)) {
        const s = await t.state();
        if (test(s)) return s;
      }
      return null;
    },
    idle: (ms) => t.settle((s) => !s.jobs.plan && s.jobs.lanes.every((l) => !l.active && l.queued === 0), ms),
    generate: async () => {
      await b.click('nav.ws button', 'Toolpaths');
      if (await b.until("[...document.querySelectorAll('#top button')].some(e=>e.textContent==='Generate All')", 5000)) await b.click('#top button', 'Generate All');
      return t.settle((s) => !s.jobs.plan && s.sim.status === 'current');
    },
    stop: async () => {
      const gone = new Promise((r) => engine.once('exit', r));
      engine.removeAllListeners('exit');
      const end = new Promise((r) => engine.once('exit', r));
      engine.kill('SIGKILL');
      await Promise.race([gone, end]);
    },
    restart: async () => {
      ({ engine, port } = await start(port));
    },
    shot: (file) => (SHOTS ? b.shot(join(SHOTS, `${name}_${file}.png`)) : null),
    end: async () => {
      // A HEAD of a run book that the engine writes gives 404 until it is ready.
      const missing = [...new Set(b.refused.filter((r) => !r.startsWith('404 /api/run-book/')))];
      t.ok(missing.length === 0, `the engine has each door that the page asks${missing.length ? `: ${missing.slice(0, 6).join(' | ')}` : ''}`);
      t.ok(b.errors.length === 0, `no error in the console${b.errors.length ? `: ${b.errors.slice(0, 3).join(' | ').slice(0, 600)}` : ''}`);
      await b.close();
      engine.removeAllListeners('exit');
      engine.kill();
      rmSync(home, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
      return { name, lines, bad };
    },
  };
  return t;
}

const card = (id) => `.it[data-id="${id}"]`;

const PARTS = {
  /** Selection, one edit, undo and redo, on and off, and the run. */
  async toolpaths(t) {
    const { b } = t;
    await b.open(t.url);
    const done = await t.generate();
    t.ok(done && done.toolpaths.filter((p) => p.enabled).every((p) => p.state === 'done'), 'Generate All makes each toolpath and the simulation');
    const [first, , third] = done.toolpaths;
    await b.click(card(third.id));
    const after = await t.state();
    t.ok(after.toolpaths.every((p, i) => p.enabled === done.toolpaths[i].enabled), 'a click in the middle of a card selects and changes nothing');
    t.ok((await b.run("document.querySelector('.insp input.nm').value")) === third.name, 'the panel shows the toolpath of the card');
    await b.click('.tabs button', 'Passes');
    t.ok(await b.until("document.querySelectorAll('.insp svg,.insp canvas').length>=2", 5000), 'Passes shows its charts');
    await t.shot('passes');
    for (const tab of ['Heights', 'Linking', 'Geometry']) {
      await b.click('.tabs button', tab);
      t.ok(await b.until("document.querySelectorAll('.insp .cell').length>0&&!document.querySelector('.insp .late')", 8000), `${tab} shows its values`);
      await t.shot(tab);
    }
    const steps = after.undo.steps.length;
    await b.click(card(first.id));
    await b.click('.tabs button', 'Passes');
    const was = (await t.state()).toolpaths[0];
    await b.put('.insp [role="spinbutton"][aria-label="Feed rate"]', 1111);
    const changed = await t.settle((s) => s.toolpaths[0].result_key !== was.result_key || s.toolpaths[0].state !== 'done', 8000);
    t.ok(changed && changed.undo.steps.length > steps, 'the edit makes the result old, and it is one undo step');
    await b.key('z', 'ctrl');
    const back = await t.settle((s) => s.toolpaths[0].state === 'done' && s.toolpaths[0].result_key === was.result_key, 8000);
    t.ok(changed && back && (await b.until("!document.querySelector('.insp').innerText.includes('1111')", 5000)), 'Ctrl Z puts the value and the finished path back');
  },

  /** The timeline, the playback and the charts of the simulation. */
  async simulation(t) {
    const { b } = t;
    await b.open(t.url);
    const s = await t.generate();
    t.ok(s, 'the run is complete');
    await b.click('nav.ws button', 'Simulation');
    t.ok(await b.until("document.querySelectorAll('#timep .op').length>0", 8000), 'the timeline shows the toolpaths');
    const clock = () => b.text('#timep');
    await b.key('Home');
    await wait(500);
    const start = await clock();
    await b.key(' ');
    await wait(1500);
    await b.key(' ');
    t.ok((await clock()) !== start, 'Space plays');
    await b.key('End');
    t.ok(await b.until("!document.querySelector('.vn .late')", 15000), 'End shows the finished stock');
    await t.shot('end');
    for (const tab of await b.run("[...document.querySelectorAll('.insp .tabs button')].map(e=>e.textContent)")) {
      await b.click('.insp .tabs button', tab);
      await wait(700);
      t.ok((await b.text('.insp')).length > 60, `${tab} shows its data`);
      await t.shot(tab.replace(/\W/g, ''));
    }
  },

  /** Readiness, the options of the export, the text, and the files on the disk. */
  async export(t) {
    const { b } = t;
    await b.open(t.url);
    await t.generate();
    await b.click('nav.ws button', 'Readiness');
    t.ok(await b.until("document.querySelectorAll('.gall>div').length>10", 10000), 'the panel shows the G-code');
    await b.click('.xf .seg button', 'One file');
    t.ok(await b.until("document.querySelectorAll('.fli').length===1", 8000), 'one file for the full job');
    await b.click('.xl button', 'Coordinates');
    await b.click('.xf .tg,.xf [aria-label="Dry run"]');
    t.ok(await b.until("document.querySelector('.xf').innerText.includes('cuts nothing')", 5000), 'the dry run warns');
    await b.click('.xf .tg,.xf [aria-label="Dry run"]');
    await b.until("!document.querySelector('.xf').innerText.includes('cuts nothing')", 5000);
    const view = await t.json('/api/export');
    const text = await (await fetch(`${t.url}/api/export/text/0?key=${view.key}`)).text();
    await b.run("document.querySelector('.gc').scrollTo(0,1e9)");
    await wait(200);
    t.ok((await b.text('.gall>div:last-child')).includes(text.trimEnd().split('\n').at(-1).trim()), 'the last line of the text is the last line of the program');
    await b.click('#outp .xt button', 'Export G-code');
    t.ok(await b.until("[...document.querySelectorAll('#shd .foot button')].some(e=>e.textContent.startsWith('Export here'))", 8000), 'the question opens');
    await t.shot('ask');
    const save = async (label) => {
      await b.click('#shd .foot button', label);
      return b.until("document.querySelector('#shd').getAttribute('aria-label').includes('exported')", 15000);
    };
    t.ok(await save('Export here'), 'the export writes');
    await t.shot('written');
    const name = view.files[0].name;
    const file = join(t.job, name);
    t.ok(existsSync(file) && readFileSync(file, 'utf8') === text, 'the file holds the text of the panel');
    await b.until("!!document.querySelector('#shd a.lnk')", 20000);
    t.ok(readdirSync(t.job).some((f) => f.endsWith('.html')), 'the run book is beside the file');
    await b.click('#shd .foot button', 'Close');
    await b.click('#outp .xt button', 'Export G-code');
    await b.until("[...document.querySelectorAll('#shd .foot button')].some(e=>e.textContent.startsWith('Export here'))", 8000);
    await b.click('#shd .foot button', 'Export here');
    t.ok(await b.until("[...document.querySelectorAll('#shd .foot button')].some(e=>e.textContent==='Replace')", 8000), 'a second export asks before it replaces the file');
    await b.key('Escape');
    const cli = join(REPO, 'target/release-fast/rs_cam');
    if (existsSync(cli)) {
      const r = spawnSync(cli, ['project', join(t.job, 'testpiece_mini.toml'), '--output-dir', join(t.home, 'out')], { encoding: 'utf8', timeout: 60000 });
      const all = existsSync(join(t.home, 'out')) ? readdirSync(join(t.home, 'out'), { recursive: true }).filter((f) => /\.(nc|ngc|gcode)$/.test(f)) : [];
      t.ok(r.status === 0 && all.length > 0, `the command line also exports (${all.join(', ')})`);
    }
  },

  /** Each operation of the engine: it is in the Add menu, and each tab shows it. */
  async operations(t) {
    const { b } = t;
    const tools = await t.json('/api/tools');
    const text = JSON.stringify(tools.tools.find((q) => q.name === 'add_toolpath'));
    const schema = JSON.parse(text);
    const find = (o) => (o && typeof o === 'object' ? (o.operation_type ?? Object.values(o).map(find).find(Boolean)) : undefined);
    const one = find(schema);
    const kinds = one.enum ?? one.oneOf?.map((q) => q.const) ?? [];
    t.ok(kinds.length > 20, `the engine has ${kinds.length} operations`);
    await b.open(t.url);
    await b.click('nav.ws button', 'Toolpaths');
    await b.click('[aria-label="Add a toolpath"]');
    const shown = await b.count('.adds .tile');
    // The Pins item adds the pin drill.
    t.ok(shown === kinds.length - 1, `the Add menu shows ${shown} operations`);
    await t.shot('menu');
    await b.key('Escape');
    const pair = async () => {
      await b.click('[aria-label="Add a toolpath"]');
      await b.click('.adds .quiet', 'Geodesic');
    };
    const count = (await t.state()).toolpaths.length;
    await pair();
    t.ok(await t.settle((q) => q.toolpaths.length === count + 2, 6000), 'the menu adds the body and the edges');
    await wait(300);
    await t.json('/api/undo', {});
    const files = (await t.state()).models.map((m) => m.name);
    const bad = [];
    for (const kind of kinds) {
      const made = await t.json('/api/tool/add_toolpath', { args: { operation_type: kind, setup_index: 0 } });
      if (!made.ok) {
        bad.push(`${kind}: ${made.error}`);
        continue;
      }
      const last = (await t.state()).setups[0].toolpath_ids.at(-1);
      if (!(await b.until(`!!document.querySelector('.it[data-id="${last}"]')`, 5000))) bad.push(`${kind}: no card`);
      await b.click(`.it[data-id="${last}"]`);
      for (const tab of ['Geometry', 'Passes', 'Heights', 'Linking']) {
        await b.click('.insp .tabs button', tab);
        const full = await b.until("document.querySelectorAll('.insp .cell,.insp .cells,.insp .msg').length>0&&!document.querySelector('.insp .late')", 6000);
        const words = files.reduce((q, f) => q.replaceAll(f, ''), await b.text('.insp'));
        const wrong = /undefined|NaN|\[object|fault|precondition\.|\b[a-z]+_[a-z]+_?[a-z]*\b/.exec(words);
        if (!full || wrong) bad.push(`${kind}/${tab}: ${wrong ? wrong[0] : 'the values do not come'}`);
      }
      await t.shot(kind);
      await t.json('/api/undo', {});
      await b.until(`!document.querySelector('.it[data-id="${last}"]')`, 5000);
    }
    t.ok(bad.length === 0, `each tab shows each operation${bad.length ? `: ${bad.join('; ')}` : ''}`);
  },

  /** The lines of a drawing in the view, and a click on one. */
  async drawing(t) {
    const { b } = t;
    await b.open(t.url);
    const s = await t.state();
    const id = s.toolpaths.find((q) => q.name.includes('Z22')).id;
    await b.click('nav.ws button', 'Toolpaths');
    await b.click(`.it[data-id="${id}"]`);
    await b.click('.insp .tabs button', 'Geometry');
    const on = `document.querySelectorAll('.selb[aria-checked="true"]').length`;
    t.ok(await b.until(`${on}===4`, 8000), 'the list shows the four loops');
    await wait(900);
    await t.shot('geometry');
    // The pointer goes over the stock until a line takes it.
    const hot = `document.getElementById('gl').style.cursor==='pointer'`;
    let at = null;
    for (let y = 250; y < 700 && !at; y += 12) {
      await b.hover([690, y]);
      await b.frame();
      if (await b.run(hot)) at = [690, y];
    }
    t.ok(at !== null, 'the pointer finds a line in the view');
    if (at) {
      await b.click(at);
      t.ok(await b.until(`${on}===3`, 6000), 'a click on the line takes the loop out of the cut');
      await wait(500);
      await b.hover([at[0] + 1, at[1]]);
      await b.click(at);
      t.ok(await b.until(`${on}===4`, 6000), 'a second click puts it back');
    }
    await b.click('.insp .tabs button', 'Passes');
    await b.hover([690, 400]);
    t.ok(!(await b.run(hot)), 'the other tabs do not select');
  },

  /** A solid: a click on a face in the view selects it. */
  async solid(t) {
    const { b } = t;
    const tool = (name, args) => t.json(`/api/tool/${name}`, { args });
    const made = await tool('import_model', { path: join(REPO, 'fixtures/gui_step/stepped_block.step') });
    t.ok(made.ok, 'the STEP file is in the project');
    await tool('add_tool', { name: '6 mm', tool_type: 'end_mill', diameter: 6 });
    await tool('add_toolpath', { operation_type: 'pocket', setup_index: 0 });
    await b.open(t.url);
    await b.click('nav.ws button', 'Toolpaths');
    await b.click('.it');
    await b.click('.insp .tabs button', 'Geometry');
    await b.click('#vb button', 'Model');
    await b.click('#cube button,[aria-label="Top"]', 'Top').catch(() => undefined);
    await b.until("document.querySelectorAll('.selb').length>0", 8000);
    await wait(900);
    const hot = `document.getElementById('gl').style.cursor==='pointer'`;
    const on = `[...document.querySelectorAll('.selb[aria-checked="true"]')].map(e=>e.innerText).join()`;
    let at = null;
    for (let y = 300; y < 800 && !at; y += 40) {
      for (let x = 400; x < 1200 && !at; x += 40) {
        await b.hover([x, y]);
        if (!(await b.run(hot))) continue;
        await b.click([x, y]);
        if (await b.until(`${on}.includes('Face')`, 1500)) at = [x, y];
        else await t.json('/api/undo', {});
      }
    }
    await wait(400);
    await t.shot('face');
    t.ok(at !== null, 'a click on a face selects it');
    if (at) {
      await b.click(at);
      t.ok(await b.until(`${on}===''`, 4000), 'a second click takes it out');
    }
  },

  /** An agent changes the project through `/mcp` while the page is open. */
  async agent(t) {
    const { b } = t;
    let session;
    const rpc = async (method, params, id) => {
      const headers = { 'content-type': 'application/json', accept: 'application/json, text/event-stream', ...(session ? { 'mcp-session-id': session } : {}) };
      const r = await fetch(`${t.url}/mcp`, { method: 'POST', headers, body: JSON.stringify({ jsonrpc: '2.0', method, params, id }) });
      session = r.headers.get('mcp-session-id') ?? session;
      const text = await r.text();
      const line = text.split('\n').find((l) => l.startsWith('data:') && l.length > 7);
      return line ? JSON.parse(line.slice(5)) : null;
    };
    const feed = (value) => rpc('tools/call', { name: 'set_toolpath_param', arguments: { index: 0, param: 'feed_rate', value } }, 3);
    await rpc('initialize', { protocolVersion: '2025-03-26', capabilities: {}, clientInfo: { name: 'check', version: '1' } }, 1);
    await rpc('notifications/initialized');
    const list = await rpc('tools/list', {}, 2);
    t.ok(list.result.tools.length > 90, `the agent has ${list.result.tools.length} tools`);
    await b.open(t.url);
    await b.click('nav.ws button', 'Toolpaths');
    await b.click('.it');
    await b.click('.insp .tabs button', 'Passes');
    await feed(1234);
    t.ok(await b.until("document.querySelector('.insp').innerText.includes('1234')&&!!document.querySelector('.insp .aim')", 6000), 'the page shows the change of the agent and its mark');
    await t.shot('mark');
    await b.click('.aim button', 'Undo');
    t.ok(await b.until("!document.querySelector('.insp').innerText.includes('1234')&&!document.querySelector('.aim')", 6000), 'Undo in the mark takes the change back');
    await feed(1235);
    await b.until("!!document.querySelector('.insp .aim')", 6000);
    await b.click('.aim button', 'Keep');
    t.ok(await b.until("document.querySelector('.insp').innerText.includes('1235')&&!document.querySelector('.aim')", 6000), 'Keep takes the mark away and keeps the change');
  },

  /** Each item of the Setup page, and an edit of each kind with its undo. */
  async setup(t) {
    const { b } = t;
    await b.open(t.url);
    await b.click('nav.ws button', 'Setup');
    const field = (name) => `.insp [role="spinbutton"][aria-label="${name}"]`;
    const item = (name) => b.click('#setupp button', name);
    for (const [name, words] of [['Stock', 'Material'], ['Pins', 'Dowel'], ['Machine', 'Acceleration'], ['Output', 'Controller'], ['front_surface', 'Triangles'], ['stock_outline', 'Units'], ['T5', 'Cuts at its centre'], ['Back channels', 'Work zero']]) {
      await item(name);
      t.ok(await b.until(`document.querySelector('.insp').innerText.includes(${JSON.stringify(words)})`, 6000), `${name} shows its values`);
    }
    /** Makes an edit, waits for its effect in the engine, and takes it back. */
    const both = async (what, make, test) => {
      const steps = (await t.state()).undo.steps.length;
      await make();
      const made = await t.settle((s) => test(s) && s.undo.steps.length > steps, 6000);
      await b.run('document.activeElement.blur()');
      await b.key('z', 'ctrl');
      const back = await t.settle((s) => !test(s), 6000);
      t.ok(made && back, `${what}, and Ctrl Z takes it back${made ? '' : ' (no change came)'}`);
    };
    await item('Stock');
    await both('a new stock size', () => b.put(field('Stock Thickness'), 30), (s) => s.project.stock[2] === 30);
    await item('T5');
    await both('a new tool diameter', () => b.put(field('Diameter'), 5), (s) => s.tools[4].diameter === 5);
    await both('a new tool name', () => b.put('.insp input.nm', 'Mine'), (s) => s.tools[4].name === 'Mine');
    await both('a new tool number', () => b.put(field('Tool number'), 9), (s) => s.tools[4].number === 9);
    const choose = (label, value) =>
      b.run(`(()=>{const e=document.querySelector('select[aria-label="${label}"]');Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(e,'${value}');e.dispatchEvent(new Event('change',{bubbles:true}))})()`);
    await both('another tool type', () => choose('Type', 'v_bit'), (s) => s.tools[4].kind === 'v_bit');
    await item('Machine');
    const machine = () => t.json('/api/tool/inspect_machine', {}).then((r) => r.result);
    await b.put(field('Highest feed rate'), 9000);
    await wait(500);
    t.ok((await machine()).max_feed_mm_min === 9000, 'the machine takes a new limit');
    await b.click('.insp .lnk', 'Add a part');
    await b.put(field('Diameter of the new part'), 44);
    await b.put(field('Height of the new part'), 12);
    await b.click('.newp button', 'Add');
    await wait(500);
    t.ok((await machine()).head.parts.some((q) => q.diameter_mm === 44), 'the head takes a new part');
    await item('stock_outline');
    await b.click('.insp .fh', 'Use another file');
    await b.until("document.querySelectorAll('.flst button').length>1", 5000);
    const other = join(t.job, 'front_3d_boundary.dxf');
    await b.click('.flst button', 'front_3d_boundary.dxf').catch(() => undefined);
    t.ok(await t.settle((q) => q.models.some((m) => m.name.includes('stock_outline') && m.path === other) || q.models.filter((m) => m.path === other).length === 2, 6000), 'a model reads another file');
    await b.key('z', 'ctrl');
    await item('Back cavity');
    await both('another face up', () => b.click('.insp button', 'Left'), (s) => s.setups[1].face_up === 'left');
    await both('a new setup', () => b.click('#setupp [aria-label="Add a setup"]'), (s) => s.setups.length === 4);
    await item('Back channels');
    const own = async () => (await (await fetch(`${t.url}/api/setup/${(await t.state()).setups[0].id}`)).json()).obstacles.length;
    const had = await own();
    await b.click('.insp button', 'Add');
    await wait(900);
    t.ok((await own()) === had + 1, 'a new clamp is in the setup');
    await b.run('document.activeElement.blur()');
    await b.key('z', 'ctrl');
    await wait(900);
    t.ok((await own()) === had, 'Ctrl Z takes the clamp away');
    await b.size(1280, 800);
    await wait(500);
    t.ok(await b.run("[...document.querySelectorAll('.p')].every(e=>{const r=e.getBoundingClientRect();return r.right<=innerWidth+1&&r.bottom<=innerHeight+1})"), 'each panel is in a window of 1280 x 800');
    await t.shot('small');
    // The undo takes a setup away while the page still loads its data.
    b.refused.splice(0, b.refused.length, ...b.refused.filter((r) => !/^404 .api.(bulk|setup)/.test(r)));
  },

  /** The acts of the Setup page that a person seldom needs. */
  async setupRest(t) {
    const { b } = t;
    const item = (name) => b.click('#setupp button', name);
    const field = (name) => `.insp [role="spinbutton"][aria-label="${name}"]`;
    const seen = (text) => b.until(`document.querySelector('.insp').innerText.includes(${JSON.stringify(text)})`, 6000);
    const models = () => t.json('/api/tool/inspect_model', {}).then((r) => r.result);
    /** Writes a drawing: each line is a list of points. */
    const drawing = (file, ...paths) => {
      const out = ['0', 'SECTION', '2', 'ENTITIES'];
      for (const [closed, ...points] of paths) {
        out.push('0', 'LWPOLYLINE', '8', '0', '100', 'AcDbEntity', '100', 'AcDbPolyline', '90', String(points.length), '70', closed ? '1' : '0');
        for (const [x, y] of points) out.push('10', String(x), '20', String(y));
      }
      writeFileSync(join(t.job, file), [...out, '0', 'ENDSEC', '0', 'EOF', ''].join('\n'));
      return join(t.job, file);
    };
    await b.open(t.url);
    // The view Model of Toolpaths follows the corner of the stock.
    await b.click('nav.ws button', 'Toolpaths');
    await b.click('.it', 'Front');
    await b.click('#vb button', 'Model');
    const asks = () => b.requests.filter((u) => /bulk.model/.test(u)).length;
    await wait(1500);
    const before = asks();
    await t.json('/api/tool/set_stock_config', { args: { origin_x: -7 } });
    const moved = await t.settle((s) => s.project.stock_origin[0] === -7, 4000);
    for (let i = 0; i < 60 && asks() === before; i++) await wait(80);
    t.ok(moved && asks() > before, 'the model in Toolpaths moves with the stock corner');
    await b.key('z', 'ctrl');
    await t.settle((s) => s.project.stock_origin[0] !== -7, 4000);

    await b.click('nav.ws button', 'Setup');
    const tools = (await t.state()).tools.length;
    await item('T5');
    await b.click('.insp button', 'Duplicate tool');
    t.ok(await t.settle((s) => s.tools.length === tools + 1, 5000), 'a tool is duplicated');
    await b.key('z', 'ctrl');
    t.ok(await t.settle((s) => s.tools.length === tools, 5000), 'Ctrl Z takes the copy away');

    await item('Machine');
    await b.click('.insp .fh', 'Read the controller settings');
    const machine = () => t.json('/api/tool/inspect_machine', {}).then((r) => JSON.stringify(r.result));
    const old = await machine();
    await b.run(`(()=>{const e=document.querySelector('textarea[aria-label="Controller settings"]');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(e,'$110=4321\\n$111=4321\\n$112=1234\\n$120=321\\n$121=321\\n$122=99');e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
    await b.click('.insp button', 'Read the settings');
    await wait(700);
    const now = await machine();
    t.ok(now !== old && now.includes('321'), 'the machine reads the settings of the controller');

    // A drawing from the disk: open lines, a new version of the file, and a delete.
    const square = [[0, 0], [20, 0], [20, 20], [0, 20]];
    const path = drawing('open.dxf', [false, ...square]);
    await t.json('/api/tool/import_model', { args: { path } });
    const s = await t.settle((q) => q.models.some((m) => m.path === path), 6000);
    const id = s?.models.find((m) => m.path === path)?.id;
    await item('open');
    t.ok(await seen('Open lines'), 'the page shows the open line of a drawing');
    await t.shot('open');
    const open = async () => (await models()).find?.((m) => m.id === id)?.open_shapes.length;
    await b.click('.insp .shp button', 'Close');
    let shut = false;
    for (let i = 0; i < 50 && !shut; i++, await wait(100)) shut = (await open()) === 0;
    t.ok(shut, 'Close repairs the open line');
    const items = () => t.state().then((q) => q.models.find((m) => m.id === id)?.items);
    const had = await items();
    drawing('open.dxf', [true, ...square], [true, ...square.map(([x, y]) => [x + 40, y])], [true, ...square.map(([x, y]) => [x + 80, y])]);
    await b.click('.insp button', 'Load again');
    t.ok(await t.settle((q) => q.models.find((m) => m.id === id)?.items > had, 6000), 'Load again reads the new file');
    await b.click('.insp button', 'Delete model');
    t.ok(await t.settle((q) => !q.models.some((m) => m.id === id), 6000), 'a model is deleted');
    await b.key('z', 'ctrl');
    t.ok(await t.settle((q) => q.models.some((m) => m.id === id), 6000), 'Ctrl Z puts the model back');

    // The order of the stock changes.
    const setup = (await t.state()).setups[0];
    const changes = async () => (await t.json('/api/tool/inspect_stock', {})).result.stock_changes.map((c) => c.name).filter((n) => ['One', 'Two'].includes(n));
    for (const name of ['One', 'Two']) await t.json('/api/tool/add_stock_change', { args: { setup_index: setup.index, name, op: 'remove', kind: 'outline_extrude', model_ids: [id], z_bottom: 5, z_top: 8 } });
    await item(setup.name);
    await seen('Two');
    await b.click('.insp button', 'One');
    await seen('Apply it later');
    const first = await changes();
    await b.click('.insp button', 'Apply it later');
    let turned = false;
    for (let i = 0; i < 50 && !turned; i++, await wait(100)) turned = (await changes()).join() === [...first].reverse().join();
    t.ok(first.length === 2 && turned, `a stock change goes to a later place (${first.join(', ')})`);

    for (const q of (await t.state()).setups.slice(1)) await t.json('/api/edit', { edit: 'remove_setup', id: q.id });
    await t.settle((q) => q.setups.length === 1, 5000);
    await item(setup.name);
    await b.click('.insp button', 'Make the job two-sided');
    t.ok(await t.settle((q) => q.setups.length === 2 && q.setups[1].face_up === 'bottom', 6000), 'the job becomes two-sided');
    await wait(600);
    await t.shot('two');
    // A deleted item goes away while the page still loads its data.
    b.refused.splice(0, b.refused.length, ...b.refused.filter((r) => !/^404 .api.(bulk|setup)/.test(r)));
  },

  /** A person makes a job with an empty project: model, stock, tool, toolpath, run and export. */
  async fromZero(t) {
    const { b } = t;
    await b.open(t.url);
    await b.click('.nx button', 'Import a model');
    await b.until("document.querySelectorAll('.flst [role=option],.flst button').length>0", 8000);
    if (!(await b.run("[...document.querySelectorAll('.flst button')].some(e=>e.textContent.includes('front_surface'))"))) {
      await b.click('.flst button', 'job');
      await b.until("[...document.querySelectorAll('.flst button')].some(e=>e.textContent.includes('front_surface'))", 8000);
    }
    await b.click('.flst button', 'front_surface');
    let s = await t.settle((q) => q.models.length === 1, 10000);
    t.ok(s && s.project.stock.every((v) => v > 0), `the import brings the model and a stock (${s?.project.stock.map((v) => v.toFixed(1)).join(' x ')})`);
    await t.shot('model');
    await b.click('nav.ws button', 'Toolpaths');
    await b.click('.nx button', 'Choose a tool');
    await b.click('#shd .seg button', 'New tool');
    await b.put('#shd [role="spinbutton"][aria-label="Diameter"]', 6);
    await b.put('#shd [role="spinbutton"][aria-label="Flutes"]', 2);
    await b.put('#shd [role="spinbutton"][aria-label="Cutting length"]', 25);
    await b.put('#shd [role="spinbutton"][aria-label="Shank diameter"]', 6);
    await b.put('#shd [role="spinbutton"][aria-label="Stick-out"]', 32);
    await b.run("(()=>{const e=document.querySelector('#shd select[aria-label=\"Cuts at its centre\"]');e.value='yes';e.dispatchEvent(new Event('change',{bubbles:true}))})()");
    await t.shot('tool');
    await b.click('#shd button.pri', 'Add tool');
    s = await t.settle((q) => q.tools.length === 1, 8000);
    t.ok(s, 'the new tool is in the project');
    await b.click('nav.ws button', 'Toolpaths');
    await b.click('.nx button', 'Add a toolpath');
    await b.click('#pop .tile', 'Adaptive 3D');
    s = await t.settle((q) => q.toolpaths.length === 1, 8000);
    t.ok(s, 'the toolpath is in the run order');
    await b.until("document.querySelectorAll('.it').length===1", 5000);
    const done = await t.generate();
    t.ok(done && done.toolpaths[0].state === 'done', `Generate All makes the path (${done?.sim.total_moves} moves, ${done?.sim.total_s?.toFixed(0)} s)`);
    await t.shot('done');
    await b.click('#top button', 'Export G-code');
    t.ok(await b.until("[...document.querySelectorAll('#shd .foot button')].some(e=>e.textContent.startsWith('Export here'))", 8000), 'the export opens from the top bar');
    await t.shot('export');
    await b.click('#shd .foot button', 'Export here');
    await wait(1500);
    await t.shot('exported');
    t.ok(await b.until("document.querySelector('#shd h2,#shd h1')?.textContent.includes('exported')||document.querySelector('#shd')?.textContent.includes('exported')", 15000), 'the page says that the file is written');
    const files = readdirSync(t.home, { recursive: true }).filter((f) => f.endsWith('.nc') || f.endsWith('.gcode'));
    t.ok(files.length === 1, `the program is on the disk (${files.join(', ')})`);
    // The batch program makes the same job from the saved file, without the page and its engine.
    const cli = process.env.RS_CAM_CLI ?? join(HERE, '../../target/release-fast/rs_cam_cli');
    if (existsSync(cli)) {
      const [job, nc] = [join(t.home, 'zero.toml'), join(t.home, 'out/cli.txt')];
      await t.json('/api/tool/save_project', { args: { path: job } });
      const end = spawnSync(cli, ['project', job, '--output-dir', join(t.home, 'out/cli'), '--emit-gcode', nc], { env: { ...process.env, HOME: t.home, XDG_CONFIG_HOME: join(t.home, '.config') }, encoding: 'utf8' });
      const same = end.status === 0 && readFileSync(nc, 'utf8') === readFileSync(join(t.home, files[0]), 'utf8');
      t.ok(same, `the G-code is the same as the G-code of the CLI${end.status === 0 ? '' : `: ${end.stderr.slice(-300)}`}`);
    }
    const undo = (await t.state()).undo.steps.length;
    t.ok(undo >= 3, `the undo list holds ${undo} steps`);
  },

  /** The page keeps its state when the engine stops, and it reads the new engine. */
  async connection(t) {
    const { b } = t;
    await b.open(t.url);
    await t.idle();
    const errors = b.errors.length;
    await t.stop();
    t.ok(await b.until("/connection|reconnect/i.test(document.body.innerText)", 12000), 'the page says that the engine is gone');
    await t.shot('gone');
    await t.restart();
    t.ok(await b.until("!/no connection|reconnect/i.test(document.body.innerText)", 15000), 'the page finds the engine again');
    await b.click('nav.ws button', 'Toolpaths');
    t.ok((await b.count('.it')) === 10, 'the run strip is there');
    // A refused connection writes a line of Chrome, not of the page.
    b.errors.splice(errors);
    b.refused.length = 0;
  },
};

PARTS.fromZero.project = false;
PARTS.solid.project = false;

const wanted = process.argv.slice(2);
const names = Object.keys(PARTS).filter((n) => !wanted.length || wanted.includes(n));
if (!existsSync(ENGINE)) throw new Error(`Build the engine first (scripts/web_ui.sh): ${ENGINE}`);
const results = await Promise.all(
  names.map(async (name) => {
    const from = Date.now();
    const t = await open(name, PARTS[name].project !== false);
    try {
      await PARTS[name](t);
    } catch (e) {
      t.ok(false, `the part stopped: ${e.message}`);
      await t.shot('stopped').catch(() => null);
    }
    return { ...(await t.end()), s: (Date.now() - from) / 1000 };
  }),
);
for (const r of results) console.log(`${r.name} (${r.s.toFixed(0)} s)\n${r.lines.join('\n')}`);
const bad = results.reduce((a, r) => a + r.bad, 0);
console.log(bad ? `${bad} failed` : 'all passed');
process.exit(bad ? 1 : 0);
