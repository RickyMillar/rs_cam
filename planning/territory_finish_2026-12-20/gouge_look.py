"""Gouge look: where op 44 (the big bit in the sea) cuts below the model.

Picture of uncut depth (deviations.bin) with the op 44 feed moves on it, over the
window where the gouge cells (uncut < -0.05 mm) lie. Usage: gouge_look.py <variant dir>.
"""
import json
import sys
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

import analyse as A

d = Path(sys.argv[1]); v = d.name
s = json.loads((d / "summary.json").read_text())
names = {t["name"].replace("(", "[").replace(")", "]"): t["id"] for t in s["per_toolpath"]}
j = json.loads((d / "deviations.json").read_text()); r, c, cell = j["rows"], j["cols"], j["cell_mm"]
up = -np.fromfile(d / "deviations.bin", "<f4")[: r * c].reshape(r, c)
g = up < -0.05
ys, xs = np.nonzero(g)
X, Y = xs * cell, A.SY - ys * cell
x0, x1 = np.percentile(X, 1) - 8, np.percentile(X, 99) + 8
y0, y1 = np.percentile(Y, 1) - 12, min(np.percentile(Y, 99) + 8, A.SY)

state = (0.0, 0.0, 0.0, 1000.0, 0)
m44 = None
for oid, lines in A.op_sections(d / f"{v}.nc", names):
    m, state = A.moves(lines, state)
    if oid == 44:
        m44 = m
cut = m44[:, 0] >= 1
mx0, my0 = m44[:, 1], A.SY - m44[:, 2]
mx1, my1 = m44[:, 4], A.SY - m44[:, 5]
inwin = cut & (np.minimum(mx0, mx1) < x1) & (np.maximum(mx0, mx1) > x0) & (np.minimum(my0, my1) < y1) & (np.maximum(my0, my1) > y0)
# The longest feed moves in the window: a long straight move across raised ground is a gouge candidate.
L = np.hypot(mx1 - mx0, my1 - my0)
top = np.argsort(-(L * inwin))[:8]
rows = [{"x0": round(mx0[i], 2), "y0": round(my0[i], 2), "z0": m44[i, 3], "x1": round(mx1[i], 2), "y1": round(my1[i], 2),
         "z1": m44[i, 6], "len_mm": round(float(L[i]), 2), "f": m44[i, 7]} for i in top if inwin[i]]
cs = slice(int(x0 / cell), int(x1 / cell) + 1); rs = slice(int((A.SY - y1) / cell), int((A.SY - y0) / cell) + 1)
fig, ax = plt.subplots(figsize=(14, 6), dpi=120)
im = ax.imshow(np.clip(up[rs, cs], -0.5, 0.5), extent=(int(x0 / cell) * cell, (int(x1 / cell) + 1) * cell,
               A.SY - (int((A.SY - y0) / cell) + 1) * cell, A.SY - int((A.SY - y1) / cell) * cell), cmap="RdBu", vmin=-0.5, vmax=0.5)
for i in np.nonzero(inwin)[0]:
    ax.plot([mx0[i], mx1[i]], [my0[i], my1[i]], color="k", lw=0.25)
bx, by = A.SEA.exterior.xy
ax.plot(bx, by, color="#00a000", lw=1.0, label="sea_pocket.dxf")
ax.set_xlim(x0, x1); ax.set_ylim(y0, y1); ax.set_aspect("equal"); ax.legend(fontsize=7)
fig.colorbar(im, ax=ax, shrink=0.7, label="uncut mm (red < 0: below the model)")
ax.set_title(f"{v}: op 44 feed moves (black) over uncut depth; gouge cells {int(g.sum())} ({g.sum() * cell * cell:.0f} mm2)", fontsize=8)
fig.savefig(A.HERE / "figs" / f"gouge_{v}.png", bbox_inches="tight"); plt.close(fig)
out = A.HERE / "metrics" / "gouge.json"
res = json.loads(out.read_text()) if out.exists() else {}
res[v] = {"gouge_mm2": round(float(g.sum() * cell * cell), 1), "min_uncut_mm": round(float(np.nanmin(up)), 3),
          "window_stock_local": [round(x0, 1), round(x1, 1), round(y0, 1), round(y1, 1)], "longest_op44_feeds_in_window": rows}
out.write_text(json.dumps(res, indent=1) + "\n")
print(json.dumps(res[v], indent=0)[:1500])
