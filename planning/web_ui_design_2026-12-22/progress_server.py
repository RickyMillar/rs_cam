#!/usr/bin/env python3
"""Local progress page for the web UI prototype. It listens on this PC only.
Run: python3 progress_server.py   Open: http://127.0.0.1:8765/"""
import html, os, re, time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent
# Optional: the folder where the design agent works before it publishes. Only its top-level .png files are served.
BENCH = Path(os.environ["BENCH"]).resolve() if os.environ.get("BENCH") else None


def bench_shots():
    if not BENCH or not BENCH.is_dir():
        return []
    found = [p for p in BENCH.glob("*.png") if p.stat().st_size > 20000]
    return sorted(found, key=lambda p: p.stat().st_mtime, reverse=True)[:9]
CSS = """body{background:#1c2227;color:#e8ecef;font:15px/1.5 Ubuntu,system-ui,sans-serif;margin:0 auto;max-width:1500px;padding:24px}
a{color:#ffd37a}h1{font-size:22px;margin:0 0 4px}h2{font-size:16px;margin:28px 0 8px}.go{display:flex;gap:12px;margin:16px 0}
.go a{background:#2c3841;border-radius:8px;padding:10px 16px;text-decoration:none;color:#fff}.go a:first-child{background:#fff;color:#111}
table{border-collapse:collapse}td,th{text-align:left;padding:4px 16px 4px 0;vertical-align:top;border-bottom:1px solid #333d45}
.shots{display:grid;grid-template-columns:repeat(auto-fill,minmax(430px,1fr));gap:16px}.shots img{width:100%;border-radius:8px}
small{color:#aab4bc}li{margin:4px 0}"""


def ago(t):
    s = int(time.time() - t)
    return f"{s} s ago" if s < 90 else f"{s // 60} min ago" if s < 5400 else time.strftime("%H:%M", time.localtime(t))


def md(text):
    return re.sub(r"`([^`]+)`", r"<code>\1</code>", html.escape(text))


def guide():
    """TEST_GUIDE.md as a page that does not reload. The ticks stay in the browser."""
    out, table = [], False
    fmt = lambda t: re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", md(t))
    for line in (ROOT / "TEST_GUIDE.md").read_text().splitlines():
        row = line.startswith("|")
        if table and not row:
            out.append("</table>")
        if row and not table:
            out.append("<table>")
        table = row
        if row:
            cells = [c.strip() for c in line.strip("|").split("|")]
            if not set(line) <= set("|- "):
                out.append("<tr>" + "".join(f"<td>{fmt(c)}</td>" for c in cells) + "</tr>")
        elif line.startswith("#"):
            n = len(line) - len(line.lstrip("#"))
            out.append(f"<h{n}>{fmt(line[n:].strip())}</h{n}>")
        elif m := re.match(r"(\d+)\. (.*)", line):
            out.append(f'<p><label><input type=checkbox data-n="{m[1]}"> {m[1]}. {fmt(m[2])}</label></p>')
        elif line.startswith("- "):
            out.append(f"<li>{fmt(line[2:])}</li>")
        elif line:
            out.append(f"<p>{fmt(line)}</p>")
    if table:
        out.append("</table>")
    js = "document.querySelectorAll('input').forEach(e=>{const k='guide'+e.dataset.n;e.checked=!!localStorage[k];e.onchange=()=>e.checked?localStorage[k]=1:localStorage.removeItem(k)})"
    return (f"<!doctype html><meta charset=utf-8><title>Test guide</title><style>{CSS}body{{max-width:900px}}</style>"
            f'<div class=go><a href="/stable/r3.html" target=_blank>Open the sketch</a></div>{"".join(out)}<script>{js}</script>')


def page():
    project = (ROOT / "PROJECT.md").read_text()
    rows = [r for r in project.split("## Stages")[1].split("##")[0].splitlines() if re.match(r"\| \d", r)]
    stages = "".join("<tr>" + "".join(f"<td>{md(c.strip())}</td>" for c in r.strip("|").split("|")) + "</tr>" for r in rows)
    log = [l[2:] for l in project.split("## Log")[1].splitlines() if l.startswith("- ")]
    files = [p for p in ROOT.rglob("*") if p.is_file() and "stable" not in p.parts and "__pycache__" not in p.parts]
    files.sort(key=lambda p: p.stat().st_mtime, reverse=True)
    shots = [p for p in files if p.suffix == ".png" and p.parent.name == "shots"][:12]
    recent = "".join(f"<li>{html.escape(str(p.relative_to(ROOT)))} <small>{ago(p.stat().st_mtime)}</small></li>" for p in files[:10])
    pics = "".join(
        f'<a href="/shots/{p.name}"><img loading="lazy" src="/shots/{p.name}?{int(p.stat().st_mtime)}"><br>{p.stem} <small>{ago(p.stat().st_mtime)}</small></a>'
        for p in shots)
    bench = "".join(
        f'<a href="/bench/{p.name}"><img src="/bench/{p.name}?{int(p.stat().st_mtime)}"><br>{html.escape(p.stem)} <small>{ago(p.stat().st_mtime)}</small></a>'
        for p in bench_shots())
    live = f"<h2>On the workbench: pictures of unfinished work</h2><div class=shots>{bench}</div>" if bench else ""
    return f"""<!doctype html><meta charset=utf-8><meta http-equiv=refresh content=20><title>Web UI progress</title><style>{CSS}</style>
<h1>Web UI prototype</h1><small>This page reloads every 20 s. Now {time.strftime('%H:%M:%S')}.</small>
<div class=go><a href="/stable/r3.html" target=_blank>Open the last checked version</a><a href="/guide" target=_blank>Test guide</a><a href="/r3.html" target=_blank>Open the work in progress</a><a href="/index.html" target=_blank>All sketches</a></div>
<h2>Log, newest first</h2><ul>{''.join(f'<li>{md(l)}</li>' for l in reversed(log))}</ul>
{live}
<h2>Files that changed last</h2><ul>{recent}</ul>
<h2>Stages</h2><table><tr><th>Stage<th>Content<th>Done when</tr>{stages}</table>
<h2>Newest pictures</h2><div class=shots>{pics}</div>"""


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=str(ROOT), **k)

    def do_GET(self):
        path = self.path.split("?")[0]
        if path.startswith("/bench/"):
            match = next((p for p in bench_shots() if p.name == path[7:]), None)
            if match is None:
                return self.send_error(404)
            return self.reply(match.read_bytes(), "image/png")
        if path == "/guide":
            return self.reply(guide().encode(), "text/html; charset=utf-8")
        if path not in ("/", "/progress"):
            return super().do_GET()
        self.reply(page().encode(), "text/html; charset=utf-8")

    def reply(self, body, kind):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, *a):
        pass


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", int(os.environ.get("PORT", "8765"))), Handler).serve_forever()
