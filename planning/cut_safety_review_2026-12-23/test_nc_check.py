"""The self-test of nc_check.py: a slab with known cuts, and each kind of injected error must show with its known size."""
import math, tempfile
from pathlib import Path
import numpy as np, trimesh
from nc_check import check, tool, height, TAPER

def run(lines, tools=("1:flat,d=6,cut=10,shank=6",), stl=None, **kw):
    f = Path(tempfile.mkstemp(suffix=".nc")[1]); f.write_text("(Op A)\nM6 T1\n" + "\n".join(lines))
    r, H, M = check(f, (0, 0, -10, 40, 40, 0), dict(tool(t) for t in tools), stl, cell=0.2, **kw); f.unlink()
    return list(r["toolpaths"].values())[0], r["end"], H

near = lambda a, b, e=0.03: abs(a - b) <= e
slab = Path(tempfile.mkdtemp()) / "slab.stl"
m = trimesh.creation.box((40, 40, 7)); m.apply_translation((20, 20, -6.5)); m.export(slab)  # the top is at Z -3
ok = ["G0 X-5 Y20 Z5", "G0 Z-2", "G1 X45 F1000"]
r, _, H = run(ok, stl=slab)
assert r["gouge_mm"] == 0 and r["rapid_mm"] == 0 and near(r["layer_mm"], 2), r
assert near(float((H < -1).sum()) * 0.04, 6 * 40, 8), "the slot is 6 mm wide"
r, _, _ = run(["G0 X-5 Y20 Z5", "G0 Z-3.5", "G1 X45 F1000"], stl=slab); assert near(r["gouge_mm"], 0.5), r
r, _, _ = run(["G0 X-5 Y20 Z5", "G0 Z-1", "G0 X45"]); assert near(r["rapid_mm"], 1) and r["rapid_at"][0] == 5, r
r, _, _ = run(["G0 X20 Y20 Z5", "G1 Z-4 F700"]); assert near(r["plunge_mm"], 4) and r["plunge_feed_max"] == 700, r
r, _, _ = run(["G0 X10 Y20 Z0", "G1 X20 Z-10 F700"]); assert near(r["descent_deg"], 45), r
r, _, _ = run(["G0 X-15 Y20 Z5", "G0 Z-8", "G1 X45 F1000"], tools=("1:flat,d=6,cut=5,shank=12",)); assert near(r["shank_mm"], 3), r
r, _, H = run(["G0 X10 Y20 Z-2", "G3 X10 Y20 I10 J0 F900"]); assert H[100, 100] == 0 and H[100, 50] == -2 and H[100, 149] == -2, "a full circle"
r, _, _ = run(["G0 X20 Y20 Z5", "G81 X20 Y20 Z-6 R1 F300", "X30", "G80"]); assert r["low_z"] == -6 and near(r["plunge_mm"], 6), r
R, a = 0.5, math.radians(5.0)  # the tapered ball: smooth where the ball meets the cone
j = R * math.cos(a); assert near(height(TAPER, j - 1e-6, 3, R, a), height(TAPER, j + 1e-6, 3, R, a), 1e-4)
assert near((height(TAPER, 2.0, 3, R, a) - height(TAPER, 1.0, 3, R, a)), 1 / math.tan(a), 1e-6)
print("nc_check: 10 known cases are right")
