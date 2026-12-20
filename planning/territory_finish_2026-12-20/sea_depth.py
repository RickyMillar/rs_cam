"""Material depth over the sea and over the land in setup "3 Front", after the front face (op 18).

Run:  uv run --with ezdxf --with numpy --with shapely --with trimesh python sea_depth.py
Frame: relief_sheet_s1.stl is in the setup-1 frame (back up). Setup 3 is flipped: Z3 = stock z - z1
(extract.py docstring: z' = 24.75 - z). The front face op 18 removes `depth` from the stock top.
So the material over the relief after op 18 is (stock_z - face_depth) - (stock_z - z1) = z1 - face_depth.
Writes metrics/sea_depth.json.
"""
import json, tomllib
from pathlib import Path
import numpy as np, trimesh, ezdxf
from shapely.geometry import Polygon
from shapely import contains_xy

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
P = tomllib.loads((ROOT / "planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml").read_text())
CNC = Path("/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide")
face = next(t for s in P["setups"] for t in s["toolpaths"] if t["id"] == 18)["operation"]["params"]["depth"]
SZ = P["job"]["stock"]["z"]


def sea() -> Polygon:
    d = ezdxf.readfile(CNC / "sea_pocket.dxf")
    (e,) = list(d.modelspace())
    return Polygon([(v.dxf.location.x, v.dxf.location.y) for v in e.vertices])


m = trimesh.load(CNC / "relief_sheet_s1.stl")
# A regular grid of 0.5 mm on the relief; the surface z by a ray down the -z axis... the sheet is one
# height field, so the face centroids weighted by area give the height distribution.
c = m.triangles_center
a = m.area_faces
S = sea()
ins = contains_xy(S, c[:, 0], c[:, 1])
depth = c[:, 2] - face


def wq(v, w, qs):
    o = np.argsort(v); v, w = v[o], w[o]; cw = np.cumsum(w) / w.sum()
    return [round(float(np.interp(q, cw, v)), 2) for q in qs]


out = {"stock_z": SZ, "face_depth": face, "faced_top_z3": SZ - face,
       "sea_area_mm2": round(S.area, 1),
       "sea_depth_p5_p50_p95_max": wq(depth[ins], a[ins], (0.05, 0.5, 0.95, 1.0)),
       "land_depth_p5_p50_p95_max": wq(depth[~ins], a[~ins], (0.05, 0.5, 0.95, 1.0)),
       "sea_volume_cm3": round(float((depth[ins] * a[ins]).sum() / 1000), 1),
       "land_volume_cm3": round(float((depth[~ins] * a[~ins]).sum() / 1000), 1)}
# Check of the frame: the sea tip Z of the R1 G-code (CAMPAIGN.md: p5-p95 13.0-15.9) is Z3 = SZ - z1.
out["sea_z3_p5_p95"] = wq(SZ - c[ins, 2], a[ins], (0.05, 0.95))
print(json.dumps(out, indent=1))
(HERE / "metrics").mkdir(exist_ok=True)
(HERE / "metrics/sea_depth.json").write_text(json.dumps(out, indent=1) + "\n")
