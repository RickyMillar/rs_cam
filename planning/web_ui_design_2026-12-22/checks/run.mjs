/* One command runs all checks:  node checks/run.mjs
   Options:  node checks/run.mjs run_order        only the cases whose name holds this text
             PAGES=/path/to/pages node checks/run.mjs     the pages of another folder
             WORKERS=6  VERBOSE=1
   Each worker has its own headless Chrome. The exit code is 1 when a check fails. */
import { spawnSync } from 'node:child_process'; import fs from 'node:fs'; import os from 'node:os';
import { browser, DIR, ROOT } from './lib.mjs';
const want = process.argv[2], files = fs.readdirSync(DIR).filter((f) => /^case_.*\.mjs$/.test(f)).sort(), mods = []; for (const f of files) mods.push([f.slice(5, -4), (await import('./' + f)).default]);
const t0 = Date.now(), probe = Object.fromEntries(mods.map(([f, m]) => [f, m(new Proxy({}, { get: () => () => '' }))])), jobs = mods.flatMap(([f]) => probe[f].map(([n, , slow], i) => ({ f, i, n: `${f}: ${n}`, slow: slow || 0 }))).filter((j) => !want || j.n.includes(want)).sort((a, b) => b.slow - a.slow);
let ok = 0, bad = 0; const say = (n, r, e, ms) => { const f = r.filter((x) => !x[0]); ok += r.length - f.length; bad += f.length + e.length; if (f.length || e.length || process.env.VERBOSE) { console.log(`${f.length || e.length ? 'FAIL' : 'ok  '} ${n} (${r.length - f.length} ok, ${(ms / 1000).toFixed(1)} s)`); f.forEach((x) => console.log(`       ${x[1]}: ${x[2]}`)); e.forEach((x) => console.log(`       error: ${String(x).slice(0, 400)}`)); } };
// the checks that need no browser
for (const [n, cmd, args] of [['data of the engine', 'python3', ['-B', `${ROOT}/make_data.py`, '--check']], ['coverage table', 'node', [`${DIR}/coverage.mjs`]]]) { if (want && !n.includes(want)) continue; const r = spawnSync(cmd, args, { encoding: 'utf8' }); say(n, [[r.status === 0, (r.stdout + r.stderr).trim().slice(-900), 'exit ' + r.status]], [], 0); }
const worker = async () => { let b = null; for (let j; (j = jobs.shift());) { b = b || await browser(); const e0 = b.errs.length, r0 = b.res.length, n0 = b.net.length, t = Date.now(); try { await b.size(1920, 1080); await mods.find((m) => m[0] === j.f)[1](b)[j.i][1](); } catch (x) { b.errs.push('threw ' + (x.stack || x)); } say(j.n, b.res.slice(r0), [...b.errs.slice(e0), ...b.net.slice(n0).map((u) => 'network ' + u)], Date.now() - t); } if (b) await b.close(); };
await Promise.all(Array.from({ length: Math.min(+process.env.WORKERS || Math.max(2, Math.min(6, os.cpus().length >> 1)), jobs.length) }, worker));
console.log(`${ok} checks ok, ${bad} failed, ${Math.round((Date.now() - t0) / 1000)} s`); process.exit(bad ? 1 : 0);
