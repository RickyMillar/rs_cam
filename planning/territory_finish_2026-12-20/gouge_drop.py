"""Independent check of the op 44 north-coast gouge (gouge_look.py), without the simulator.

The G-code feed X300.178 -> X370.268 at Y50.432, Z13.585 -> Z12.847 (T_sea_R3__R1all.nc, the R3 ball,
tip radius 3.0 = tool 7 diameter 6.0 / 2) is checked against a ball drop on relief_sheet_s1.stl:
  stock-local (x, y) = (gx, 400 - gy)   (setup 3 is flipped, analyse.py)
  model (x, y) = stock-local - (63, 21) (the stock origin is (-63, -21))
  Z3 = 24.75 - z1                       (sea_depth.py; stock top 24.75)
The ball drop: the lowest tip Z at which the ball touches no surface point, from a 0.25 mm height grid
(ray cast). A feed Z under that tip Z cuts into the model.
Writes metrics/gouge_drop.json.
"""
import json
from pathlib import Path

import numpy as np
import trimesh

HERE = Path(__file__).resolve().parent
CNC = Path("/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide")
R = 3.0
GX0, GX1, GY, Z0, Z1 = 300.178, 370.268, 50.432, 13.585, 12.847
SX0, SY0, ZTOP, SY = 63.0, 21.0, 24.75, 400.0

m = trimesh.load(CNC / "relief_sheet_s1.stl")
cell = 0.25
ys_local = SY - GY
xs = np.arange(GX0 - R, GX1 + R + cell, cell)
ys = np.arange(ys_local - R, ys_local + R + cell, cell)
gx, gy = np.meshgrid(xs, ys)
mx, my = gx.ravel() - SX0, gy.ravel() - SY0
top = m.bounds[1][2] + 5
orig = np.column_stack([mx, my, np.full(mx.shape, top)])
loc, idx, _ = m.ray.intersects_location(orig, np.tile([0, 0, -1.0], (len(mx), 1)), multiple_hits=False)
z1 = np.full(len(mx), np.nan)
z1[idx] = loc[:, 2]
# The front face is the setup-1 bottom: the first hit from above is the back. Cast from below instead.
orig_b = np.column_stack([mx, my, np.full(mx.shape, m.bounds[0][2] - 5)])
loc_b, idx_b, _ = m.ray.intersects_location(orig_b, np.tile([0, 0, 1.0], (len(mx), 1)), multiple_hits=False)
z1b = np.full(len(mx), np.nan)
z1b[idx_b] = loc_b[:, 2]
z3 = (ZTOP - z1b).reshape(gy.shape)
z3_from_top = (ZTOP - z1).reshape(gy.shape)

rows = []
worst = 0.0
for t in np.linspace(0, 1, 281):
    px, pz = GX0 + t * (GX1 - GX0), Z0 + t * (Z1 - Z0)
    d2 = (gx - px) ** 2 + (gy - ys_local) ** 2
    k = d2 <= R * R
    tip = np.nanmax(z3[k] - (R - np.sqrt(R * R - d2[k])))
    worst = max(worst, tip - pz)
    rows.append([round(px, 2), round(pz, 3), round(float(tip), 3)])
res = {"move_gcode": [GX0, GY, Z0, GX1, GY, Z1], "ball_r": R, "grid_mm": cell,
       "max_tip_minus_feed_mm": round(float(worst), 3),
       "z3_grid_range_from_below": [round(float(np.nanmin(z3)), 3), round(float(np.nanmax(z3)), 3)],
       "z3_grid_range_from_above": [round(float(np.nanmin(z3_from_top)), 3), round(float(np.nanmax(z3_from_top)), 3)],
       "samples_x_feedz_tipz": rows[::20]}
(HERE / "metrics" / "gouge_drop.json").write_text(json.dumps(res, indent=1) + "\n")
print(json.dumps({k: v for k, v in res.items() if k != "samples_x_feedz_tipz"}), rows[::28])
