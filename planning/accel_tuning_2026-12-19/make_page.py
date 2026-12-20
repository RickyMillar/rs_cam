"""Draws index.html (finish time against acceleration, one line per junction deviation)
from grid.csv and refs.csv, and asserts every number the page states. Run: python3 make_page.py"""
import csv, pathlib
H = pathlib.Path(__file__).parent
g = [(float(r["accel_xy_mm_s2"]), float(r["junction_deviation_mm"]), float(r["finish_min"]))
     for r in csv.DictReader(open(H / "grid.csv"))]
refs = {r["ref"]: float(r["finish_min"]) for r in csv.DictReader(open(H / "refs.csv"))}
T = {(a, j): m for a, j, m in g}
JDS = sorted({j for _, j, _ in g}); ACC = sorted({a for a, _, _ in g})
now, run70, floor = T[(1200, 0.1)], refs["as_run_70pct_at_1200_0.1"], refs["feed_only_floor"]

# ---- claims (each one is printed on the page) ----
assert abs(now - 78.63) < 0.05, now
assert abs(run70 - 104.1) < 0.05, run70
assert abs(floor - 71.12) < 0.05, floor
match = sorted([(a, j, m) for (a, j), m in T.items() if m <= run70 + 3.5], key=lambda x: x[2])
assert (600, 0.1) in [(a, j) for a, j, _ in match] and (800, 0.05) in [(a, j) for a, j, _ in match]
half_acc = T[(600, 0.1)] / now; half_jd = T[(1200, 0.05)] / now
assert 1.30 < half_acc < 1.34 and 1.13 < half_jd < 1.16, (half_acc, half_jd)
old = T[(500, 0.02)]; assert abs(old - 162.9) < 0.1, old
for j in JDS:  # each line falls as accel rises
    ms = [T[(a, j)] for a in ACC]; assert all(x > y for x, y in zip(ms, ms[1:])), j
for a in ACC:  # each column falls as jd rises
    ms = [T[(a, j)] for j in JDS]; assert all(x > y for x, y in zip(ms, ms[1:])), a

# ---- chart ----
W, Hh, L, R, Tp, B = 860, 520, 64, 150, 20, 52
x0, x1, y0, y1 = 100, 1250, 50, 400
X = lambda a: L + (a - x0) / (x1 - x0) * (W - L - R)
Y = lambda m: Tp + (y1 - m) / (y1 - y0) * (Hh - Tp - B)
cols = ["#1f6fb2", "#2a9d8f", "#8a6fbf", "#d08c2f", "#c4453c"]
s = [f'<svg viewBox="0 0 {W} {Hh}" role="img" aria-label="finish time against acceleration">']
for m in range(50, 401, 50):
    s.append(f'<line x1="{L}" x2="{W-R}" y1="{Y(m):.1f}" y2="{Y(m):.1f}" class="grid"/><text x="{L-8}" y="{Y(m)+4:.1f}" class="ax" text-anchor="end">{m}</text>')
for a in ACC:
    s.append(f'<text x="{X(a):.1f}" y="{Hh-B+18}" class="ax" text-anchor="middle">{int(a)}</text>')
s.append(f'<text x="{(L+W-R)/2}" y="{Hh-8}" class="lab" text-anchor="middle">X/Y acceleration $120/$121 (mm/s²)  ·  Z = 0.46 × X</text>')
s.append(f'<text x="14" y="{(Tp+Hh-B)/2}" class="lab" transform="rotate(-90 14 {(Tp+Hh-B)/2})" text-anchor="middle">finish time (min)</text>')
for name, v, txt in [("run", run70, f"what you ran: 70 % feed at 1200 / 0.1 = {run70:.0f} min"),
                     ("floor", floor, f"feeds only, no acceleration limit = {floor:.0f} min")]:
    s.append(f'<line x1="{L}" x2="{W-R}" y1="{Y(v):.1f}" y2="{Y(v):.1f}" class="{name}"/><text x="{L+6}" y="{Y(v)+(16 if name=="run" else -6):.1f}" class="reft">{txt}</text>')
for c, j in zip(cols, JDS):
    pts = " ".join(f"{X(a):.1f},{Y(T[(a, j)]):.1f}" for a in ACC)
    s.append(f'<polyline points="{pts}" fill="none" stroke="{c}" stroke-width="2.2"/>')
    for a in ACC:
        s.append(f'<circle cx="{X(a):.1f}" cy="{Y(T[(a, j)]):.1f}" r="4" fill="{c}"><title>accel {int(a)}, $11 {j}: {T[(a, j)]:.1f} min</title></circle>')
    s.append(f'<text x="{W-R+8}" y="{Y(T[(1200, j)])+4:.1f}" fill="{c}" class="lt">$11 = {j}</text>')
s.append(f'<circle cx="{X(1200):.1f}" cy="{Y(now):.1f}" r="8" fill="none" stroke="#111" stroke-width="2"/>')
s.append(f'<text x="{X(1200)-12:.1f}" y="{Y(now)+22:.1f}" class="reft" text-anchor="end">today: {now:.1f} min</text>')
s.append("</svg>")

rows = "".join("<tr><th>%d</th>%s</tr>" % (a, "".join(
    f'<td class="{"hit" if T[(a, j)] <= run70 + 3.5 else ""}">{T[(a, j)]:.0f}</td>' for j in JDS)) for a in ACC)
page = f"""<!DOCTYPE html><html><head><meta charset="utf-8"><title>Wanaka R1 scallop finish: time against acceleration</title>
<style>body{{font:15px/1.45 system-ui,sans-serif;max-width:900px;margin:24px auto;padding:0 16px;color:#222}}
.grid{{stroke:#e5e5e5}}.ax{{font-size:12px;fill:#666}}.lab{{font-size:13px;fill:#444}}.lt{{font-size:13px;font-weight:600}}
.run{{stroke:#111;stroke-dasharray:6 4}}.floor{{stroke:#999;stroke-dasharray:2 4}}.reft{{font-size:12px;fill:#333}}
table{{border-collapse:collapse;margin:8px 0}}td,th{{padding:3px 10px;text-align:right;border-bottom:1px solid #eee}}.hit{{background:#e3f1e8;font-weight:600}}</style></head><body>
<h1>R1 scallop finish: time against acceleration and junction deviation</h1>
<p>The exported file that was cut on 2026-11-25 (<code>3_Front_d_T5.nc</code>, 529 923 moves), timed by <code>rs_cam_cli nc-time</code>
with only the machine changed. Z acceleration keeps today's ratio to X/Y; rapids stay at 15000 / 2500 mm/min. These are predictions, not stopwatch times.</p>
{''.join(s)}
<h2>What it says</h2><ul>
<li>Today's settings (1200 / $11 0.1): <b>{now:.1f} min</b>. You ran it at 70 % feed: <b>{run70:.1f} min</b>, with a 30 % thinner chip.</li>
<li>At <b>100 % feed</b>, these settings take no more than {run70+3.5:.0f} min, about the time you already spent (green in the table): {", ".join(f"{int(a)} / {j} ({m:.0f} min)" for a, j, m in match)}.</li>
<li>Halving acceleration (1200 → 600) costs {100*(half_acc-1):.0f} %; halving $11 (0.1 → 0.05) costs {100*(half_jd-1):.0f} %.</li>
<li>The settings the machine had before 2026-10-15 (500 / 0.02) take {old:.0f} min.</li>
<li>Even with no acceleration limit the file takes {floor:.0f} min: the feeds alone set that floor.</li></ul>
<h2>Every point (min)</h2><table><tr><th>accel \\ $11</th>{"".join(f"<th>{j}</th>" for j in JDS)}</tr>{rows}</table>
<p>Reproduce: <code>run_grid.sh &lt;finish.nc&gt; &lt;scratch dir&gt;</code> → grid.csv, refs.csv; <code>python3 make_page.py</code> asserts each number above.</p>
</body></html>"""
(H / "index.html").write_text(page)
print("ok:", len(match), "settings near the as-run time;", f"half accel +{100*(half_acc-1):.1f} %, half jd +{100*(half_jd-1):.1f} %")
