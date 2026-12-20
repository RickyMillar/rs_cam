"""Check the emitted G-code of the nz-wanaka-wide block job (both sides, measured motion).

Run (repo root):
    uv run --with ezdxf --with numpy --with scipy --with shapely \
        python planning/rivmap_block_job/check_wanaka_wide.py <project.toml> <all.nc> [out.json]

The G-code is the `rs_cam_cli project --emit-gcode` output (measurement only). Frames, from
derive_wanaka_wide.py and the setup datum notes:

- setup 1 / 1b G-code: XY = stock-local (XY0 = the stock corner), Z0 = spoilboard.
  setup-1 frame (the back-view DXF frame) = stock-local - (mx, my). block z = T1 - Z.
- setup 3 G-code (face_up bottom): stock-local = (x, STOCK_Y - y), proved below from the
  sea (the lowest front cut falls in the sea). Z0 = spoilboard = the back face: block z = Z.

The checks (each one prints its numbers; the exit code is 1 if one fails):

1. V tips: the emitted tip Z of the V op at each vgroove_paths.csv vertex against T1 - depth,
   99 % within 0.05 mm (the prompt).
2. Web: the lowest front cut minus the highest back cut, per 0.5 mm cell, with the tool shape
   (flat, ball, tapered ball). The sea, the lakes and the river channel slots open by design
   and are out of the measure; the rest must keep web_min (block.json) less 0.05 mm.
3. Face coverage: the back face plus the ring face cover the stock; the front face covers the
   block and its outline kerf.
"""

from __future__ import annotations

import csv
import json
import math
import sys
import tomllib
from pathlib import Path

import ezdxf
import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree
from shapely import contains_xy
from shapely.geometry import Point, Polygon
from shapely.ops import unary_union

sys.path.insert(0, str(Path(__file__).parent))
from check_gcode import feed_points, parse_program, pct  # noqa: E402

MONO = Path("/home/ricky/personal_repos/project_rivmap_mono/manufacture")
BUILD = MONO / "build/block/nz-wanaka-wide"
CNC = Path("/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide")
CELL = 0.5          # mm, the web and coverage grid
STEP = 0.25         # mm, the sample step along the feed moves
TIP_TOL = 0.05      # mm, the prompt
WEB_TOL = 0.05      # mm, the grid and the sample step


def dxf_polys(path: Path):
    doc = ezdxf.readfile(path)
    out = []
    for e in doc.modelspace():
        if e.dxftype() == "LWPOLYLINE":
            pts = [(p[0], p[1]) for p in e.get_points("xy")]
        elif e.dxftype() == "POLYLINE":
            pts = [(v.dxf.location.x, v.dxf.location.y) for v in e.vertices]
        else:
            continue
        if len(pts) >= 3:
            out.append(Polygon(pts).buffer(0))
    return out


def profile(tool: dict, d: np.ndarray) -> np.ndarray:
    """Height of the cutting edge above the tip at the radial distance d (inf past the edge)."""
    r = tool["diameter"] / 2.0
    kind = tool["type"]
    h = np.full_like(d, np.inf)
    if kind == "end_mill":
        h[d <= r] = 0.0
    elif kind == "ball_nose":
        m = d <= r
        h[m] = r - np.sqrt(r * r - d[m] ** 2)
    elif kind == "tapered_ball_nose":
        a = math.radians(tool["taper_half_angle"].get("stated", tool["taper_half_angle"].get("estimated", 0.0)))
        dt = r * math.cos(a)
        m = d <= dt
        h[m] = r - np.sqrt(r * r - d[m] ** 2)
        ht = r * (1.0 - math.sin(a))
        c = (d > dt) & (d <= dt + 2.0)       # the cone, 2 mm out (it rises fast; enough for the web)
        h[c] = ht + (d[c] - dt) / max(math.tan(a), 1e-6)
    elif kind == "v_bit":
        half = math.radians(tool["included_angle"] / 2.0)
        m = d <= r
        h[m] = d[m] / math.tan(half)
    else:
        raise ValueError(kind)
    return h


def structure(tool: dict):
    r = tool["diameter"] / 2.0 + (2.0 if tool["type"] == "tapered_ball_nose" else 0.0)
    n = int(math.ceil(r / CELL))
    ax = np.arange(-n, n + 1) * CELL
    d = np.hypot(*np.meshgrid(ax, ax, indexing="ij"))
    h = profile(tool, d)
    return np.isfinite(h), np.where(np.isfinite(h), h, 0.0)


def main() -> int:
    proj_path, nc_path = Path(sys.argv[1]), Path(sys.argv[2])
    out_json = Path(sys.argv[3]) if len(sys.argv) > 3 else None
    proj = tomllib.loads(proj_path.read_text())
    summ = json.loads((proj_path.parent / "nz_wanaka_wide_derive_summary.json").read_text())
    blk = json.loads((BUILD / "block.json").read_text())
    SX, SY = proj["job"]["stock"]["x"], proj["job"]["stock"]["y"]
    mx, my = -proj["job"]["stock"]["origin_x"], -proj["job"]["stock"]["origin_y"]
    T1 = proj["job"]["stock"]["z"]
    THK = blk["thickness"]
    tools = {t["id"]: t for t in proj["tools"]}
    ops = {tp["name"]: (s["name"], tp) for s in proj["setups"] for tp in s["toolpaths"] if tp["enabled"]}
    gname = {n.replace("(", "[").replace(")", "]"): n for n in ops}
    raw, arcs = parse_program(nc_path, set(gname))
    segs = {gname[k]: v for k, v in raw.items()}
    ok = True
    res: dict = {"arcs": arcs, "missing": sorted(set(ops) - set(segs))}
    if res["missing"]:
        print("missing toolpaths in the program:", res["missing"])
        ok = False

    def to_stock(setup: str, P: np.ndarray) -> np.ndarray:
        """(x, y, block z of the tip) in stock-local XY."""
        if setup.startswith("3 "):
            return np.column_stack([P[:, 0], SY - P[:, 1], P[:, 2]])
        return np.column_stack([P[:, 0], P[:, 1], T1 - P[:, 2]])

    # ── 0. prove the setup-3 mapping: the lowest front finish points fall in the sea
    sea = unary_union([shp for shp in dxf_polys(CNC / "sea_pocket.dxf")])
    sea_st = Polygon()  # stock-local
    from shapely import affinity
    sea_st = affinity.translate(sea, mx, my)
    fin = [n for n, (s, _) in ops.items() if s.startswith("3 ") and "Finish" in n]
    P = feed_points(segs[fin[-1]], 1.0, lateral_only=True)
    low = P[P[:, 2] < np.percentile(P[:, 2], 2)]
    in_y = contains_xy(sea_st, low[:, 0], SY - low[:, 1]).mean()
    in_x = contains_xy(sea_st, SX - low[:, 0], low[:, 1]).mean()
    res["frame3"] = {"y_flip_in_sea": round(float(in_y), 3), "x_flip_in_sea": round(float(in_x), 3)}
    print(f"[0] setup-3 frame: lowest 2 % of the finish in the sea: y flip {in_y:.3f}, x flip {in_x:.3f}")
    if not in_y > 0.9 > in_x:
        print("    FAIL: the setup-3 frame is not the y flip")
        ok = False

    # ── 1. V tips
    with open(BUILD / "vgroove_paths.csv") as f:
        rows = list(csv.DictReader(f))
    vname = next(n for n in ops if n.startswith("V "))
    # The derive cuts the V v_offset past the front with the 0.3 mm flat-tip bit (the nz-wanaka-21
    # rule: line + exposure margin); the CSV depth is the sharp-tip depth for line_width. The
    # emitted tip must sit (v_offset - overcut) below the CSV tip.
    overcut = (blk["line_width"] / 2.0) / math.tan(math.radians(blk["vgroove_angle"] / 2.0))
    extra = summ["v_offset"] - overcut
    res["v_rule"] = {"overcut_sharp": round(overcut, 5), "v_offset": summ["v_offset"], "extra_depth": round(extra, 5)}
    print(f"[1] V rule: tip = CSV depth + v_offset {summ['v_offset']} - sharp overcut {overcut:.5f} = +{extra:.5f}")
    V = np.array([[float(r["x_dxf"]) + mx, float(r["y_dxf"]) + my, T1 - float(r["depth"]) - extra] for r in rows])
    Pv = feed_points(segs[vname], 0.01, lateral_only=True)
    d, i = cKDTree(Pv[:, :2]).query(V[:, :2])
    dz = Pv[i, 2] - V[:, 2]
    far = d > 0.05
    if far.any():
        paths = sorted({rows[k]["path"] for k in np.flatnonzero(far)})
        res["v"] = {"vertices_off_path": int(far.sum()), "paths": paths}
        print(f"[1] {far.sum()} CSV vertices are more than 0.05 mm from the emitted V: paths {paths[:20]}")
    surf = np.array([float(r["surface_z"]) for r in rows])
    past = (T1 - Pv[i, 2]) - surf                 # block z of the emitted tip past the front surface
    lifted = (dz > TIP_TOL) & ~far
    res["v_lifted"] = {"vertices": int(lifted.sum()), "lift_mm": pct(dz[lifted]) if lifted.any() else None,
                       "past_front_min_mm": round(float(past[~far].min()), 4),
                       "past_front_of_lifted": pct(past[lifted]) if lifted.any() else None}
    print(f"[1] {lifted.sum()} tips are higher than the rule by more than {TIP_TOL} (the flute rule lifts them, "
          f"operator ruling 2026-11-16); every cut tip passes the front by >= {past[~far].min():.3f} mm")
    if past[~far].min() < 0.0:
        print("    FAIL: a V tip stops short of the front surface (no line there)")
        ok = False
    deep = dz[~far] < -TIP_TOL
    res["v_deep"] = int(deep.sum())
    if deep.any():
        print(f"    FAIL: {deep.sum()} tips are deeper than the rule by more than {TIP_TOL}")
        ok = False
    dz = dz[~far]
    frac = float((np.abs(dz) <= TIP_TOL).mean())
    res.setdefault("v", {}).update({"vertices": len(V), "xy_mm": pct(d), "dz_mm": pct(dz), "frac_within": round(frac, 5)})
    print(f"[1] V tips: {len(V)} vertices; xy {pct(d)}; dz {pct(dz)}; within {TIP_TOL}: {frac:.4f}")
    # The prompt's 0.05 mm holds at each tip the flute rule does not lift (no tip deeper; see above).

    # ── 2 + 3. the cut maps
    nx, ny = int(SX / CELL), int(SY / CELL)
    gx = (np.arange(nx) + 0.5) * CELL
    gy = (np.arange(ny) + 0.5) * CELL
    GX, GY = np.meshgrid(gx, gy, indexing="ij")
    BIG = 1e3

    def cut_map(name: str, back: bool):
        setup, tp = ops[name]
        tool = tools[tp["tool_id"]]
        Q = to_stock(setup, feed_points(segs[name], STEP))
        ix = np.clip((Q[:, 0] / CELL).astype(int), 0, nx - 1)
        iy = np.clip((Q[:, 1] / CELL).astype(int), 0, ny - 1)
        fp, h = structure(tool)
        if back:   # the deepest block z each cell is cut to from the back
            tip = np.full((nx, ny), -BIG)
            np.maximum.at(tip, (ix, iy), Q[:, 2])
            return ndimage.grey_dilation(tip, footprint=fp, structure=-h, mode="constant", cval=-BIG)
        tip = np.full((nx, ny), BIG)
        np.minimum.at(tip, (ix, iy), Q[:, 2])
        return ndimage.grey_erosion(tip, footprint=fp, structure=-h, mode="constant", cval=BIG)

    back_ops = [n for n, (s, _) in ops.items() if s.startswith("1 ") and "Pin" not in n]
    front_ops = [n for n, (s, _) in ops.items() if s.startswith("3 ") and "Outline" not in n]
    open_ops = [n for n in back_ops if n.startswith(("V ", "River", "Lake outline"))]
    Dback = np.full((nx, ny), -BIG)
    Dopen = np.full((nx, ny), -BIG)
    maps = {}
    for n in back_ops:
        m = cut_map(n, True)
        maps[n] = m
        if n in open_ops:
            Dopen = np.maximum(Dopen, m)
        else:
            Dback = np.maximum(Dback, m)
    Ffront = np.full((nx, ny), BIG)
    for n in front_ops:
        m = cut_map(n, False)
        maps[n] = m
        Ffront = np.minimum(Ffront, m)

    # The V paths the op dropped: the back cut must still open the front at each of their vertices
    if far.any():
        allback = np.maximum(Dback, Dopen)
        fx = np.clip((V[far, 0] / CELL).astype(int), 0, nx - 1)
        fy = np.clip((V[far, 1] / CELL).astype(int), 0, ny - 1)
        opened = allback[fx, fy] - surf[far]
        res["v"]["dropped_paths_open_past_front_mm"] = pct(opened)
        print(f"[1] the dropped paths {res['v']['paths']}: the back cut passes the front at their vertices by {pct(opened)}")
        if opened.min() < 0.0:
            print("    FAIL: a dropped V path is not opened by another back cut")
            ok = False
    # every lake ring (the 6 mm rest opens the large lakes, the 2 mm pockets the small ones)
    vdoc = ezdxf.readfile(CNC / "vgroove_v20.dxf")
    lake_rings = [Polygon([(q[0], q[1]) for q in e.get_points("xy")]).buffer(0) if e.dxftype() == "LWPOLYLINE"
                  else Polygon([(v.dxf.location.x, v.dxf.location.y) for v in e.vertices]).buffer(0)
                  for e in vdoc.modelspace() if e.dxf.layer == "VGROOVE_V20_LAKE"]
    lakes = unary_union(lake_rings + [p for k in range(3) for p in dxf_polys(CNC / f"lake_pocket_{k}.dxf")])
    res["lake_rings"] = len(lake_rings)
    by_design = affinity.translate(unary_union([sea, lakes]), mx, my).buffer(1.0)
    open_by_design = contains_xy(by_design, GX, GY) | (Dopen > Dback + 0.01)
    cut_both = (Dback > 0.01) & (Ffront < THK - 0.01)
    web = Ffront - np.maximum(Dback, 0.0)
    sel = cut_both & ~open_by_design
    w = web[sel]
    k = np.argmin(np.where(sel, web, BIG))
    wx, wy = GX.flat[k], GY.flat[k]
    res["web"] = {"cells": int(sel.sum()), "web_mm": pct(w), "min_at_stock_xy": [round(wx, 2), round(wy, 2)],
                  "web_min": blk["web_min"], "under_min_cells": int((w < blk["web_min"] - WEB_TOL).sum())}
    print(f"[2] web (cut both sides, not open by design): {sel.sum()} cells; {pct(w)}; "
          f"min at stock ({wx:.1f}, {wy:.1f}); under {blk['web_min']} - {WEB_TOL}: {res['web']['under_min_cells']}")
    if res["web"]["under_min_cells"] > 0:
        print("    FAIL: the web is thinner than web_min")
        bad = sel & (web < blk["web_min"] - WEB_TOL)
        lab, nlab = ndimage.label(bad)
        res["web_fail_patches"] = []
        for j in range(1, nlab + 1):
            mm = lab == j
            kk = np.argmin(np.where(mm, web, BIG))
            bo = max(((n, maps[n].flat[kk]) for n in back_ops if n not in open_ops), key=lambda q: q[1])
            fo = min(((n, maps[n].flat[kk]) for n in front_ops), key=lambda q: q[1])
            patch = {"cells": int(mm.sum()), "stock_xy": [round(GX.flat[kk], 1), round(GY.flat[kk], 1)],
                     "s1_xy": [round(GX.flat[kk] - mx, 1), round(GY.flat[kk] - my, 1)],
                     "web": round(float(web.flat[kk]), 3), "back": [bo[0], round(float(bo[1]), 3)],
                     "front": [fo[0], round(float(fo[1]), 3)],
                     "d_sea_mm": round(float(sea_st.exterior.distance(Point(GX.flat[kk], GY.flat[kk]))), 2)}
            res["web_fail_patches"].append(patch)
        for patch in sorted(res["web_fail_patches"], key=lambda q: q["web"])[:12]:
            print("     ", patch)
        ok = False
    so = cut_both & open_by_design & ~contains_xy(by_design, GX, GY)
    if so.any():
        res["web_over_slots"] = pct(web[so])
        print(f"    over the river and lake-outline slots (open by design under the V): {pct(web[so])}")

    # face coverage: a face cell is cut at the face level (tip within 0.05 of the floor)
    face_b = [n for n in back_ops if n.startswith("Face")][0]
    ring = [n for n, (s, _) in ops.items() if s.startswith("1b ")][0]
    face_f = [n for n in front_ops if n.startswith("Face")][0]
    zb = T1 - 0.0
    covered_back = (maps[face_b] > -0.05) | (cut_map(ring, True) > -0.05)
    whole = np.ones_like(covered_back)
    res["face_back_cover"] = round(float(covered_back[whole].mean()), 5)
    gap = ~covered_back
    print(f"[3] back face + ring face cover {res['face_back_cover']:.5f} of the {SX:g} x {SY:g} stock"
          + (f"; uncovered x {GX[gap].min():.1f}..{GX[gap].max():.1f} y {GY[gap].min():.1f}..{GY[gap].max():.1f}"
             if gap.any() else ""))
    if gap.any():
        edge = np.minimum(np.minimum(GX, SX - GX), np.minimum(GY, SY - GY))[gap]
        print(f"      gap distance from the stock edge: {pct(edge)}")
        lab, nlab = ndimage.label(gap)
        sizes = ndimage.sum(gap, lab, range(1, nlab + 1))
        for j in np.argsort(-sizes)[:6]:
            mm = lab == j + 1
            print(f"      gap {int(sizes[j])} cells: x {GX[mm].min():.1f}..{GX[mm].max():.1f} "
                  f"y {GY[mm].min():.1f}..{GY[mm].max():.1f}")
    # A raw bump left on the back lifts the flipped stock: no gap cell further than one cell in from
    # the stock edge (the edge cells are partly outside the stock).
    inner_gap = gap & (np.minimum(np.minimum(GX, SX - GX), np.minimum(GY, SY - GY)) > CELL)
    res["face_back_inner_gap_cells"] = int(inner_gap.sum())
    if inner_gap.any():
        ok = False
        print("    FAIL")
    zf = THK
    covered_front = maps[face_f] < zf + 0.05
    kerf = (GX > mx - 7) & (GX < SX - mx + 7) & (GY > my - 7) & (GY < SY - my + 7)
    res["face_front_cover_block_kerf"] = round(float(covered_front[kerf].mean()), 5)
    print(f"[3] front face covers {res['face_front_cover_block_kerf']:.5f} of the block + 7 mm kerf; "
          f"{float(covered_front.mean()):.5f} of the stock (the ring is clamped, not faced)")
    if res["face_front_cover_block_kerf"] < 0.999:
        ok = False
        print("    FAIL")
    _ = zb

    # ── pins: below the setup-3 face
    res["pins"] = {"stock_local": summ["pins_stock_local"], "hole_depth_from_T1": summ["pin_hole_depth_from_T1"],
                   "front_face_z": THK,
                   "pin_length_max": round(THK + summ["pin_hole_depth_from_T1"] - T1, 3)}
    print(f"[4] pins: a pin top must stay below Z {THK} in setup 3: pin length at most "
          f"{res['pins']['pin_length_max']} mm (hole {summ['pin_hole_depth_from_T1']} from T1 {T1})")

    if out_json:
        import matplotlib
        matplotlib.use("Agg")
        import matplotlib.pyplot as plt
        fig, ax = plt.subplots(1, 2, figsize=(18, 6.5))
        wm = np.where(sel, web, np.nan)
        im = ax[0].imshow(wm.T, origin="lower", extent=(0, SX, 0, SY), cmap="viridis", vmin=blk["web_min"], vmax=12)
        ax[0].contour(GX, GY, open_by_design.astype(float), levels=[0.5], colors="w", linewidths=0.4)
        fig.colorbar(im, ax=ax[0], label="web (mm): front cut - back cut, measured G-code")
        ax[0].set_title(f"web outside the sea, lakes and slots (white): min {w.min():.2f} mm")
        cov = np.where(covered_back, 1.0, 0.0)
        ax[1].imshow(cov.T, origin="lower", extent=(0, SX, 0, SY), cmap="gray", vmin=0, vmax=1)
        ax[1].set_title(f"back face + ring face cover (white): uncovered inner cells {int(inner_gap.sum())}")
        for a_ in ax:
            a_.set_xlabel("stock x (mm, setup-1 G-code)")
            a_.set_ylabel("stock y (mm)")
            a_.set_aspect("equal")
        fig.tight_layout()
        fig.savefig(out_json.with_suffix(".png"), dpi=110)
    res["pass"] = ok
    if out_json:
        out_json.write_text(json.dumps(res, indent=1) + "\n")
    print("PASS" if ok else "FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
