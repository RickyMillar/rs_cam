"""Derive the rs_cam two-sided job of the wide RivMap oak block nz-wanaka-wide (first hand-off).

Run:  uv run --with ezdxf --with numpy --with shapely --with scikit-image --with tomli-w \
          python planning/rivmap_block_job/derive_wanaka_wide.py

The brief is project_rivmap_mono/manufacture/docs/rs_cam_wide_block_prompt.md (2026-12-19). The
monorepo is read only. The script writes:

- the models (setup-1 frame = the back-view DXF frame) to /home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide/;
- the project planning/rivmap_block_job/nz_wanaka_wide.toml.

Method: the operations are the ones of the job that was cut (nz-wanaka-21, 2026-11-23 and -25) in
their last reviewed state (nz_wanaka_21_front_planner_review.toml: Suggest feeds, the measured tools,
the multi-tool planner tiers for the front finish). This script changes only what the new block and
the new stock change, and the shop lessons since the cut:

- the 18 mm bit runs at 18000 rpm (it stalled at the 9233-11096 rpm of the feed cap, 2026-11-25);
- the front planner tiers take "max depth of cut = auto" (the finish preparation, G-MAXDEPTH);
- the clamps sit in a ring around the stock edge on both faces (operator 2026-11-25: the front was
  clamped around the whole edge); each face pass stays inside the ring; setup 1b faces the ring;
- the sea is one resin pocket (operator 2026-12-19; design_wide_dial_2026-12.md section 4 item 1):
  from the cavity ceiling to 1 mm past the highest wave top, inside the edge band. The light holes go.
  The block stage does not write the pocket yet: this script derives it from island_mask.png
  (255 = sea) and EDGE_INNER. The back rough target holds the pocket floor, so the 18 mm bulk rough
  and the 6 mm rest cut it; a 2 mm pocket cuts the bays that the 6 mm cannot reach.

Not in this job (not final in the brief): the front board REV C pockets, the dial island, the
octagon outline and the chamfers. The mech block back has only CAVITY_D9.00 and the outline.
"""

from __future__ import annotations

import copy
import json
import math
import tomllib
from pathlib import Path

import ezdxf
import numpy as np
import shapely
import shapely.affinity
import tomli_w
from PIL import Image
from shapely import contains_xy
from shapely.geometry import LineString as ShLine, Polygon as ShPolygon, box
from shapely.ops import unary_union
from skimage import measure

from derive import Dxf, entity_points, flat_polys, layer_entities, read_stl, write_if_changed, write_stl

MONO = Path("/home/ricky/personal_repos/project_rivmap_mono/manufacture")
BUILD = MONO / "build"
NAME = "nz-wanaka-wide"
BLOCK = BUILD / "block" / NAME
TERRAIN = BUILD / "terrain" / NAME
MECH = BUILD / "mech" / NAME
HERE = Path(__file__).resolve().parent
RS_CAM = HERE.parents[1]
OUT = Path("/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide")
TEMPLATE = HERE / "nz_wanaka_21_front_planner_review.toml"
MACHINE_LIB = Path.home() / ".config/rs_cam/machines/shapeoko_pro_xxl_scylla.toml"
# The tier-0 finish bit (operator, 2026-12-19: "use a 3r ball from the library"): the operator's
# R3 ball replaces the template's experimental R3.175 tapered ball; it keeps project tool id 7, so
# the planner tier list [7, 4] holds.
ROUGH_LIB = Path.home() / ".config/rs_cam/tools/my_roughing.toml"
BALL_BIT = "6 mm ball (R3)"
PROJECT_OUT = HERE / "nz_wanaka_wide.toml"

# ── The operator's stock (2026-12-19) ─────────────────────────────────────────
# Planed oak 610 x 400, grain along the 610 mm length = block x (the 484 mm length). The operator:
# "lets say its actually 26mm stock" (raw top 26; block.json cam.raw_top_max is 25.5: the back face
# pass takes 26 - T1). The block is centred (operator 2026-12-19).
STOCK_X, STOCK_Y, RAW_TOP_MM = 610.0, 400.0, 26.0
# The clamp ring (both faces): a clamp goes at most CLAMP_ONTO onto the stock edge, anywhere round
# the edge; each face pass stays CLAMP_ONTO + CLAMP_CLEARANCE inside the edge. Clamp tops stay below
# CLAMP_TOP_MAX (the rapids run at RAW_TOP_MM + SAFE_Z_CLEARANCE_MM).
CLAMP_ONTO, CLAMP_CLEARANCE = 10.0, 1.0
# Setup 1b faces the ring: the tool runs RING_OUTSIDE past the stock edge and RING_OVERLAP over the
# faced area. The clamps then sit on the faced strip between the ring and the block.
# The overlap must reach the corners of the inner face, which the 18 mm bit rounds:
# RING_OVERLAP >= r (1 - 1/sqrt 2) = 2.64 (asserted below), plus a margin.
RING_OUTSIDE, RING_OVERLAP = 12.0, 3.0
# Pins: in the end margins (the 63 mm the centred block leaves at each end), mirror-symmetric about
# the flip axis (stock y = STOCK_Y / 2), keyed: three at the left end, two at the right end.
PIN_LEFT_OFFSETS = (0.0, -40.0, 40.0)
PIN_RIGHT_OFFSETS = (-120.0, 120.0)
# The 18 mm bit: the operator ran it at 18000 rpm by hand on 2026-11-25 (it stalled at the lower
# rpm of the feed cap; the constant-torque VFD gives 0.58-0.69 kW there). Open defect: Suggest does
# not check the spindle power at the rpm it lowers to.
RPM_18 = 18000
# A sea bay narrower than this (the 6 mm rest cannot enter it) stays oak at the shore.
BAY_MIN_WIDTH = 0.6

# ── rs_cam source constants (asserted below) ─────────────────────────────────
PIN_WALL_MM = 2.0                    # compute/alignment_pins/mod.rs
SAFE_Z_CLEARANCE_MM = 5.0            # compute/config.rs

# Tool ids of the template (nz_wanaka_21_front_planner_review.toml).
T_FLAT6, T_V20, T_V45, T_R1, T_DSP2, T_ROUGH18, T_R3175 = 0, 1, 2, 4, 5, 6, 7


def assert_rs_cam_constants() -> None:
    src = RS_CAM / "crates/rs_cam_core/src"
    assert f"pub const PIN_WALL_MM: f64 = {PIN_WALL_MM};" in (src / "compute/alignment_pins/mod.rs").read_text()
    assert f"pub const SAFE_Z_CLEARANCE_MM: f64 = {SAFE_Z_CLEARANCE_MM};" in (src / "compute/config.rs").read_text()


def val(v):
    """A tool dimension: a bare number or a {stated | estimated} record (K3)."""
    return v if isinstance(v, (int, float)) else v.get("stated", v.get("estimated"))


def rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def tri_flat(poly, z: float) -> np.ndarray:
    """A polygon (with holes) as flat triangles at z (constrained Delaunay: inside the polygon only)."""
    tris = []
    for g in getattr(poly, "geoms", [poly]):
        for t in shapely.constrained_delaunay_triangles(g).geoms:
            c = np.asarray(t.exterior.coords)[:3]
            tris.append(np.column_stack([c, np.full(3, z)]))
    return np.asarray(tris)


def split_by_poly(tris: np.ndarray, poly) -> tuple[np.ndarray, np.ndarray]:
    """Split sheet triangles EXACTLY at the polygon outline: (inside, outside).

    A triangle that the outline crosses is cut at the outline; each piece keeps the Z of its
    triangle's plane. (A whole-triangle rule by the centroid moves the outline by up to one
    triangle, 1.4 mm on the terrain sheet: the back cut then opens the front past a lake ring.)"""
    geoms = shapely.polygons(tris[:, :, :2])
    cross = shapely.intersects(geoms, poly.boundary)
    c = tris[~cross].mean(axis=1)
    whole_in = contains_xy(poly, c[:, 0], c[:, 1])
    inside, outside = [tris[~cross][whole_in]], [tris[~cross][~whole_in]]
    for tri, g in zip(tris[cross], geoms[cross]):
        a, b, cc = tri
        n = np.cross(b - a, cc - a)
        if abs(n[2]) < 1e-12:                    # vertical: no area in XY, nothing to cut
            continue

        def z_of(xy):
            return a[2] - (n[0] * (xy[:, 0] - a[0]) + n[1] * (xy[:, 1] - a[1])) / n[2]

        for piece, out in ((g.intersection(poly), inside), (g.difference(poly), outside)):
            for part in getattr(piece, "geoms", [piece]):
                if part.geom_type != "Polygon" or part.area < 1e-9:
                    continue
                for s in shapely.constrained_delaunay_triangles(part).geoms:
                    xy = np.asarray(s.exterior.coords)[:3]
                    out.append(np.column_stack([xy, z_of(xy)])[None])
    return np.concatenate(inside), np.concatenate(outside)


def main() -> None:
    assert_rs_cam_constants()
    blk = json.loads((BLOCK / "block.json").read_text())
    cam = blk["cam"]
    mapt = tomllib.loads((MONO / "block/map.toml").read_text())
    export = tomllib.loads((TERRAIN / "export.toml").read_text())
    margin = float(tomllib.loads((MONO / "design/rivmap.toml").read_text())["paths"]["exposure_margin"])
    R = tomllib.loads(TEMPLATE.read_text())

    T1 = cam["T1"]
    T = blk["thickness"]
    web = blk["web_min"]
    bx0, by0, bx1, by1 = blk["block"]
    BW, BD = bx1 - bx0, by1 - by0                               # 484 x 358
    assert cam["frame"].startswith("back view") and f"x = {bx1} - X, y = Y + {-by0}" in cam["frame"]
    assert abs(T1 - (T + cam["face_front"])) < 1e-9, (T1, T, cam["face_front"])
    mx, my = (STOCK_X - BW) / 2.0, (STOCK_Y - BD) / 2.0         # 63, 21
    assert RAW_TOP_MM >= T1 + cam["face_front"], "the stock must hold T1 and the front face pass"

    def s1(X, Y):            # block frame -> setup-1 frame (a mirror in x: the back view)
        return bx1 - X, Y - by0

    def zs1(z_block):        # block z (depth from the back face) -> setup-1 Z
        return T1 - z_block

    cav_floor = zs1(blk["cavity_depth"])                         # 15.75
    sea_floor_block = export["z"]["wave_peak"] + 1.0             # design doc: 1 mm past the highest wave top
    sea_floor = zs1(sea_floor_block)                             # 8.25
    retract = RAW_TOP_MM + SAFE_Z_CLEARANCE_MM                   # 31

    files: dict[str, Path] = {}

    def write_polys(fname: str, layer: str, polys) -> None:
        d = Dxf()
        n = 0
        for p in polys:
            for g in getattr(p, "geoms", [p]):
                d.polyline(layer, list(g.exterior.coords)[:-1], True)
                n += 1
                for h in g.interiors:
                    d.polyline(layer, list(h.coords)[:-1], True)
        assert n > 0, fname
        write_if_changed(OUT / fname, d.text().encode())
        files[fname] = OUT / fname

    def write_dxf(fname: str, doc, layers: list[str], conv=None) -> None:
        d = Dxf()
        n = 0
        for layer in layers:
            for e in layer_entities(doc, layer):
                pts, bul, closed, _ = entity_points(e)
                if conv:
                    pts = [conv(x, y) for x, y in pts]
                d.polyline(layer, pts, closed, bul)
                n += 1
        assert n > 0, layers
        write_if_changed(OUT / fname, d.text().encode())
        files[fname] = OUT / fname

    # ── 2D files from the block stage (back-view frame = setup-1 frame)
    bc = ezdxf.readfile(BLOCK / "back_channels.dxf")
    write_dxf("block_outline.dxf", bc, ["BLOCK_OUTLINE"])
    write_dxf("cavity_d9.00.dxf", bc, ["CAVITY_SKIM_D9.00"])
    write_dxf("vgroove_v20.dxf", bc, ["VGROOVE_V20_RIVER", "VGROOVE_V20_LAKE"])
    eb = ezdxf.readfile(TERRAIN / "machinable_edge_band.dxf")
    write_dxf("edge_outer.dxf", eb, ["EDGE_OUTER"], conv=s1)
    outline_poly = unary_union(flat_polys(bc, "BLOCK_OUTLINE", 0.01))
    cavity_poly = unary_union(flat_polys(bc, "CAVITY_SKIM_D9.00", 0.01))
    assert abs(outline_poly.area - BW * BD) < 1.0, outline_poly.bounds
    edge_inner = ShPolygon([s1(x, y) for x, y in entity_points(layer_entities(eb, "EDGE_INNER")[0])[0]]).buffer(0)

    # The mech block back has the cavity and the outline only (check.txt: the column pockets are
    # not built). Assert it, so a later hand-off with more layers stops this script.
    mech_layers = {e.dxf.layer for e in ezdxf.readfile(MECH / "block_back.dxf").modelspace()}
    assert mech_layers == {"CAVITY_D9.00", f"THROUGH_D{T:.2f}"}, mech_layers

    # ── The sea pocket (derived; see the module text)
    tx = export["surface"]
    sea_px = np.array(Image.open(TERRAIN / "island_mask.png")) > 0
    surf = np.load(TERRAIN / "surface_mm.npy")
    assert surf[sea_px].max() <= export["z"]["front_face"] and np.percentile(surf[sea_px], 50) <= export["z"]["sea_surface_max"]
    assert surf[~sea_px].min() >= export["z"]["water_level"] - 0.01, "a land pixel lies below the water level"
    pad = np.pad(sea_px.astype(float), 1)
    rings = []
    for c in measure.find_contours(pad, 0.5):
        rows, cols = c[:, 0] - 1.0, c[:, 1] - 1.0
        X = tx["origin_x"] + cols * tx["spacing"]
        Y = tx["origin_y"] - rows * tx["spacing"]
        pts = [s1(x, y) for x, y in zip(X, Y)]
        if len(pts) >= 4:
            rings.append(ShPolygon(pts).buffer(0))
    sea_all = ShPolygon()
    for p in sorted(rings, key=lambda p: -p.area):            # even-odd: the islands in the sea are holes
        sea_all = sea_all.symmetric_difference(p)
    sea = sea_all.intersection(edge_inner).simplify(0.03).buffer(0)
    # Pieces and islands under 1 mm2 are raster noise (no cutter leaves or cuts them).
    sea = unary_union([ShPolygon(g.exterior, [h for h in g.interiors if ShPolygon(h).area >= 1.0])
                       for g in getattr(sea, "geoms", [sea]) if g.area >= 1.0])
    assert cavity_poly.contains(sea), "the sea pocket leaves the cavity"
    write_polys("sea_pocket.dxf", "SEA_POCKET", [sea])
    # The bays the 6 mm rest cannot reach (the sea less its opening at r 3), grown 1.5 mm for an
    # overlap; a 2 mm pocket cuts them. A bay narrower than 2 mm stays oak (counted).
    opened = sea.buffer(-3.0).buffer(3.0)
    bays_raw = sea.difference(opened)
    # The coast is a 0.1 mm raster trace: most of bays_raw is pixel-step slivers along the whole coast.
    # A bay counts where it is BAY_MIN_WIDTH wide or more; a narrower sliver stays oak at the shore.
    raw_parts = list(getattr(bays_raw, "geoms", [bays_raw]))
    real = [g for g in raw_parts if not g.buffer(-BAY_MIN_WIDTH / 2.0).is_empty]
    narrow_left = sum(g.area for g in raw_parts) - sum(g.area for g in real)
    bays = unary_union([g.buffer(1.5) for g in real]).intersection(sea)
    bay_parts = [g for g in getattr(bays, "geoms", [bays]) if not g.buffer(-1.0).is_empty]
    write_polys("sea_bays.dxf", "SEA_BAYS", bay_parts)

    # The light holes are all in the sea: the sea pocket replaces them (design doc, section 4).
    hole_layers = sorted(l for l in {e.dxf.layer for e in bc.modelspace()} if l.startswith("HOLE_"))
    holes = [(e.dxf.center.x, e.dxf.center.y) for l in hole_layers for e in layer_entities(bc, l)]
    assert len(holes) == blk["paths"]["holes"]
    holes_in_sea = int(contains_xy(sea, [h[0] for h in holes], [h[1] for h in holes]).sum())
    assert holes_in_sea == len(holes), (holes_in_sea, len(holes))

    # ── The relief sheet (the front-surface triangles of terrain_back.stl, setup-1 frame)
    tb = read_stl(BLOCK / "terrain_back.stl")
    nz = np.cross(tb[:, 1] - tb[:, 0], tb[:, 2] - tb[:, 0])[:, 2]
    sheet = tb[nz < 0.0]
    zr = (sheet[..., 2].min(), sheet[..., 2].max())
    assert abs(zr[0] - zs1(T)) < 0.02 and abs(zr[1] - zs1(export["z"]["relief_floor"])) < 0.02, zr
    write_stl(OUT / "relief_sheet_s1.stl", sheet, "rivmap nz-wanaka-wide front relief sheet, setup-1 frame")
    files["relief_sheet_s1.stl"] = OUT / "relief_sheet_s1.stl"

    # ── The back target: ONE surface for the back bulk rough and the 6 mm rest (as nz-wanaka-21,
    # "trace" hollow): the faced back outside the cavity; the cavity floor; the hollow (web_min
    # under the relief) in a band round the closed lakes; the lakes opened exposure_margin past the
    # front; the sea pocket floor.
    t_half = math.tan(math.radians(blk["vgroove_angle"] / 2.0))
    v20_tip = 0.3                                                # the operator's V-bit (template tool 1)
    v_line = blk["line_width"] + 2.0 * margin * t_half
    v_offset = (v_line - v20_tip) / (2.0 * t_half)
    lake_rings = [entity_points(e) for e in layer_entities(bc, "VGROOVE_V20_LAKE")]
    cav_edge = cavity_poly.boundary

    def ends_on_cavity(pts) -> bool:
        from shapely.geometry import Point
        (x0, y0), (x1, y1) = pts[0], pts[-1]
        d = [cav_edge.distance(Point(p)) for p in ((x0, y0), (x1, y1), ((x0 + x1) / 2, (y0 + y1) / 2))]
        return d[0] < 5.0 and max(d) - min(d) < 0.05

    lake_rings = [(pts, bul, closed or ends_on_cavity(pts), zz) for pts, bul, closed, zz in lake_rings]
    lakes_poly = unary_union([ShPolygon(pts).buffer(0) for pts, _, closed, _ in lake_rings if closed])
    n_open_lakes = sum(1 for _, _, closed, _ in lake_rings if not closed)
    # The sheet split EXACTLY at the cavity, the sea and the lake outlines (split_by_poly).
    cav_sheet, _ = split_by_poly(sheet, cavity_poly)
    sea_sheet, land = split_by_poly(cav_sheet, sea)
    lake_sheet, rest = split_by_poly(land, lakes_poly)
    band_half = 3.0 + (web + v_offset) * t_half
    c_r = rest.mean(axis=1)
    in_band = contains_xy(lakes_poly.buffer(band_half), c_r[:, 0], c_r[:, 1])
    hollow = rest.copy()
    hollow[..., 2] += web
    hollow[~in_band, :, 2] = cav_floor
    hollow[..., 2] = np.minimum(hollow[..., 2], cav_floor)
    lakes = lake_sheet.copy()
    lakes[..., 2] -= margin
    sea_tris = sea_sheet.copy()
    sea_tris[..., 2] = sea_floor
    split_area = sum(float(shapely.area(shapely.polygons(x[:, :, :2])).sum()) for x in (hollow, lakes, sea_tris))
    assert abs(split_area - cavity_poly.area) < 1e-3 * cavity_poly.area, (split_area, cavity_poly.area)
    top = tri_flat(outline_poly.difference(cavity_poly), T1)
    target = np.concatenate([top, hollow, lakes, sea_tris])
    write_stl(OUT / "back_target_s1.stl", target, "rivmap nz-wanaka-wide back rough target, setup-1 frame")
    files["back_target_s1.stl"] = OUT / "back_target_s1.stl"

    # ── The lake pockets (as nz-wanaka-21): a flat floor = the deepest lake of a group - 2 x
    # exposure_margin; each wall inside the 2 mm flute less body_margin.
    dsp = next(t for t in R["tools"] if t["id"] == T_DSP2)
    wall_cap = val(dsp["cutting_length"]) - mapt["vgroove"]["body_margin"]
    lake_list = []
    n_raised = 0
    c_sh = sheet.mean(axis=1)                    # whole triangles: the floor and wall tops (conservative)
    for pts, _, closed, _ in lake_rings:
        if not closed:
            continue
        poly = ShPolygon(pts).buffer(0)
        if poly.buffer(-dsp["diameter"] / 2.0).is_empty or poly.intersects(sea):
            continue
        near = contains_xy(poly.buffer(1.0), c_sh[:, 0], c_sh[:, 1])
        inside = contains_xy(poly, c_sh[:, 0], c_sh[:, 1])
        z_lo = float(sheet[inside if inside.any() else near][..., 2].min())
        wall_top = float(sheet[near][..., 2].max()) + web
        # A floor 2 x exposure_margin past the front, raised where the wall would pass the 2 mm flute
        # less body_margin; the lake must still open at least one exposure_margin past the front.
        lk_floor = max(z_lo - 2.0 * margin, wall_top - wall_cap)
        assert lk_floor <= z_lo - margin + 1e-9, (z_lo, wall_top, wall_cap)
        n_raised += lk_floor > z_lo - 2.0 * margin
        lake_list.append({"pts": pts, "floor": lk_floor, "wall_top": wall_top})
    lake_list.sort(key=lambda l: -l["floor"])
    groups: list[list[dict]] = []
    for lk in lake_list:
        for g in groups:
            f = min(lk["floor"], min(m["floor"] for m in g))
            if all(m["wall_top"] - f <= wall_cap for m in g + [lk]):
                g.append(lk)
                break
        else:
            assert lk["wall_top"] - lk["floor"] <= wall_cap, (lk["floor"], lk["wall_top"], wall_cap)
            groups.append([lk])
    lake_pockets = []
    for gi, g in enumerate(groups):
        fname = f"lake_pocket_{gi}.dxf"
        write_polys(fname, "LAKE_POCKET", [ShPolygon(lk["pts"]) for lk in g])
        lake_pockets.append({"file": fname, "n": len(g), "floor": min(m["floor"] for m in g),
                             "wall_top": max(m["wall_top"] for m in g)})
    n_lakes_closed = sum(1 for _, _, c, _ in lake_rings if c)
    assert cav_floor - sea_floor <= wall_cap + 1e-9, (cav_floor - sea_floor, wall_cap)

    # ── The clamp ring (stock-local, then the setup-1 frame: x = stock x - mx). Symmetric about the
    # stock centre, so the flipped setup 3 uses the same numbers.
    inset = CLAMP_ONTO + CLAMP_CLEARANCE
    face_in = box(inset - mx, inset - my, STOCK_X - inset - mx, STOCK_Y - inset - my)
    write_polys("face_inside_clamp_ring.dxf", "FACE_INSIDE_CLAMP_RING", [face_in])
    o, i = RING_OUTSIDE, inset + RING_OVERLAP           # the strip reaches RING_OVERLAP over the faced area
    clamp_1b = i + CLAMP_CLEARANCE                      # the 1b clamps sit past the strip
    # ONE frame (outer box less the inner box): a pocket of four separate strips leaves each strip's
    # inner corner uncut (the bit rounds a convex corner); the frame's island corners it reaches.
    frame = box(-o, -o, STOCK_X + o, STOCK_Y + o).difference(box(i, i, STOCK_X - i, STOCK_Y - i))
    write_polys("clamp_ring_strips.dxf", "CLAMP_RING", [shapely.affinity.translate(frame, -mx, -my)])
    rough18 = next(t for t in R["tools"] if t["id"] == T_ROUGH18)
    assert i + o >= rough18["diameter"], "the ring is narrower than the 18 mm bit"
    assert RING_OVERLAP >= rough18["diameter"] / 2.0 * (1.0 - 1.0 / math.sqrt(2.0)), "the face corners stay uncut"
    assert clamp_1b + 5.0 <= my and clamp_1b + 5.0 <= mx, "no room for a clamp between the ring strip and the block"

    # ── Pins (stock-local)
    pin_d = cam["pins"][0]["d"]
    band_lo = max(PIN_WALL_MM + pin_d / 2.0, inset + pin_d / 2.0 + PIN_WALL_MM)
    band_hi = mx - 6.0 - PIN_WALL_MM - pin_d / 2.0              # the 6 mm outline cut beside the block
    assert band_hi >= band_lo, (band_lo, band_hi)
    edge_off = (band_lo + band_hi) / 2.0
    axis_y = STOCK_Y / 2.0
    pins = ([(edge_off, axis_y + d) for d in PIN_LEFT_OFFSETS] + [(STOCK_X - edge_off, axis_y + d) for d in PIN_RIGHT_OFFSETS])
    for _, py in pins:
        assert inset + pin_d / 2.0 <= py <= STOCK_Y - inset - pin_d / 2.0
    pin_pen = round(cam["pin_depth"] - T1, 6)

    # ── The project, from the template
    tool_by_id = {t["id"]: t for t in R["tools"]}
    ops = {tp["id"]: tp for s in R["setups"] for tp in s.get("toolpaths", [])}

    def op(tid: int, **over) -> dict:
        d = copy.deepcopy(ops[tid])
        for k, v in over.items():
            d[k] = v
        d.pop("feeds_provenance", None)
        return d

    def params(d: dict) -> dict:
        return d["operation"]["params"]

    def manual(v: float) -> dict:
        return {"mode": "manual", "value": round(v, 4)}

    model_names = (["back_target_s1.stl", "relief_sheet_s1.stl", "block_outline.dxf", "edge_outer.dxf",
                    "cavity_d9.00.dxf", "vgroove_v20.dxf", "sea_pocket.dxf", "sea_bays.dxf",
                    "face_inside_clamp_ring.dxf", "clamp_ring_strips.dxf"] + [lp["file"] for lp in lake_pockets])
    assert sorted(model_names) == sorted(files), (sorted(model_names), sorted(files))
    mid = {n: k for k, n in enumerate(model_names)}
    models = [{"id": mid[n], "path": str(files[n]), "name": n, "kind": "stl" if n.endswith(".stl") else "dxf",
               "units": {"kind": "millimeters"}} for n in model_names]

    lib = tomllib.loads(MACHINE_LIB.read_text())
    machine = copy.deepcopy(R["job"]["machine"])
    machine["name"] = lib["name"]
    machine["max_feed_mm_min"] = lib["max_feed_mm_min"]
    machine["kinematics"] = copy.deepcopy(lib["kinematics"])

    job = {
        "name": "rivmap nz-wanaka-wide block (two-sided, first hand-off)",
        "stock": {"x": STOCK_X, "y": STOCK_Y, "z": T1, "origin_x": -mx, "origin_y": -my, "origin_z": 0.0,
                  "padding": 0.0, "auto_from_model": False, "material": {"SolidWood": {"species": "WhiteOak"}},
                  "alignment_pins": [{"x": round(x, 4), "y": round(y, 4), "diameter": pin_d} for x, y in pins],
                  # The pins keep their wall to the block outline only. The face, ring and pocket drawings
                  # are cut regions, not the part (the default rule reads each drawing as a part).
                  "pin_part_models": [mid["block_outline.dxf"]]},
        "post": {**R["job"]["post"], "safe_z": retract},
        "machine": machine,
        "simulation": R["job"]["simulation"],
    }
    tools = [copy.deepcopy(t) for t in R["tools"] if t["id"] not in (T_V45, T_R3175)]   # the V45 cut the slit and the labels: not in this hand-off
    ball = copy.deepcopy(next(t for t in tomllib.loads(ROUGH_LIB.read_text())["tools"] if t["name"].startswith(BALL_BIT)))
    ball["type"] = ball.pop("tool_type")
    ball["id"] = T_R3175
    for k in ("shank_length", "holder_diameter"):
        ball.pop(k, None)
    tools.append(ball)

    def by_selection(model_id: int, containment: str = "inside") -> dict:
        return {"enabled": True, "containment": containment, "offset": 0.0,
                "source": {"selection": {"holes": False, "selection": {"rules": [
                    {"source": {"model": model_id}, "filter": {"kinds": {"only": ["loop", "circle"]}}}]}}}}

    # Setup 1: Back
    s1_ops = []
    face_back = op(18, id=0, name="Face back to T1 (inside the clamp ring)", model_id=mid["face_inside_clamp_ring.dxf"])
    params(face_back).update({"depth": round(RAW_TOP_MM - T1, 4), "depth_per_pass": round(RAW_TOP_MM - T1, 4), "spindle_rpm": RPM_18})
    face_back["heights"]["top_z"] = manual(RAW_TOP_MM)
    s1_ops.append(face_back)
    span = T1 - sea_floor
    n_big = math.ceil(span / params(ops[1])["depth_per_pass"])
    bulk = op(1, model_id=mid["back_target_s1.stl"], boundary=by_selection(mid["block_outline.dxf"]))
    params(bulk).update({"depth_per_pass": round(span / n_big, 4), "spindle_rpm": RPM_18})
    bulk["heights"]["bottom_z"] = manual(sea_floor)
    s1_ops.append(bulk)
    s1_ops.append(op(2, model_id=mid["back_target_s1.stl"], boundary=by_selection(mid["block_outline.dxf"])))
    cav_rest = op(40, model_id=mid["cavity_d9.00.dxf"])
    params(cav_rest)["floor"] = {"from": "z", "z": cav_floor}
    s1_ops.append(cav_rest)
    pin = op(3, model_id=mid["block_outline.dxf"])
    params(pin)["spoilboard_penetration"] = pin_pen
    s1_ops.append(pin)
    for tid in (11, 28):
        ch = op(tid, model_id=mid["vgroove_v20.dxf"], name=("River channel 6 mm" if tid == 11 else "Lake outline channel 6 mm"))
        params(ch)["surface_model_id"] = mid["relief_sheet_s1.stl"]
        ch["heights"]["top_z"] = manual(cav_floor)
        ch["heights"]["retract_z"] = manual(retract)
        s1_ops.append(ch)
    next_id = 46
    for lp in lake_pockets:
        lk = op(12, id=next_id, model_id=mid[lp["file"]],
                name=f"Lake pocket 2 mm, {lp['n']} lake{'s' if lp['n'] > 1 else ''} to Z {lp['floor']:.2f}")
        next_id += 1
        params(lk)["floor"] = {"from": "z", "z": round(lp["floor"], 4)}
        lk["heights"]["top_z"] = manual(math.ceil((lp["wall_top"] + params(ops[2])["depth_per_pass"]) * 100.0) / 100.0
                                        if lp["wall_top"] + params(ops[2])["depth_per_pass"] - lp["floor"] <= wall_cap
                                        else lp["floor"] + wall_cap)
        lk["heights"]["retract_z"] = manual(retract)
        s1_ops.append(lk)
    bay = op(12, id=next_id, model_id=mid["sea_bays.dxf"],
             name=f"Sea bay pocket 2 mm, {len(bay_parts)} bays to Z {sea_floor:.2f}")
    next_id += 1
    params(bay)["floor"] = {"from": "z", "z": round(sea_floor, 4)}
    bay["heights"]["top_z"] = manual(cav_floor)
    bay["heights"]["retract_z"] = manual(retract)
    s1_ops.append(bay)
    v = op(15, model_id=mid["vgroove_v20.dxf"])
    params(v).update({"depth": round(-v_offset, 9), "surface_model_id": mid["relief_sheet_s1.stl"]})
    v["heights"]["top_z"] = manual(cav_floor)
    v["heights"]["retract_z"] = manual(retract)
    s1_ops.append(v)

    ring_note = (f"Clamps anywhere round the edge, at most {CLAMP_ONTO:g} mm onto the stock, tops below Z {retract - 1:g}; "
                 f"the face pass stays {inset:g} mm inside the edge.")
    setups = [{
        "id": 0, "name": "1 Back", "face_up": "top", "z_rotation": "0", "xy_datum": "pins", "z_datum": "table",
        "datum_notes": f"Back up. Z0 = spoilboard. XY0 = stock corner (pin 1 is at ({pins[0][0]:.2f}, {pins[0][1]:.2f})). {ring_note}",
        "toolpaths": s1_ops}]
    # Setup 1b: face the clamp ring
    ring = op(17, model_id=mid["clamp_ring_strips.dxf"], name="Face the clamp ring 18 mm")
    params(ring).update({"floor": {"from": "z", "z": T1}, "depth_per_pass": round(RAW_TOP_MM - T1, 4), "spindle_rpm": RPM_18})
    ring["heights"]["top_z"] = manual(RAW_TOP_MM)
    ring["heights"]["retract_z"] = manual(retract)
    setups.append({"id": 3, "name": "1b Clamp ring", "face_up": "top", "z_rotation": "0", "xy_datum": "pins", "z_datum": "table",
                   "datum_notes": (f"Pins in. Move the clamps onto the faced strip between {clamp_1b:g} mm from the stock edge and the "
                                   f"block ({my:g} mm on the long sides, {mx:g} mm at the ends), never onto the block. Face the ring, "
                                   "so the flipped back sits flat. Same zero."),
                   "toolpaths": [ring]})
    # Setup 2: the pour (the cavity, the channels, the lakes and the sea pocket, one pour)
    overfill = mapt["paths"]["overfill"]
    setups.append({"id": 1, "name": "2 Epoxy pour", "face_up": "top", "z_rotation": "0", "xy_datum": "pins", "z_datum": "table",
                   "datum_notes": ("The pour and the cure: the channels, the lakes and the sea pocket in one pour (no cut; the "
                                   "operator removed the back skim on nz-wanaka-21, 2026-11-01)."),
                   "stock_changes": [{"id": 0, "name": "epoxy", "enabled": True, "op": "add", "cut_as": "stock_material",
                                      "geometry": {"kind": "outline_fill", "model_ids": [mid["cavity_d9.00.dxf"]],
                                                   "level_z": round(cav_floor + overfill, 4)},
                                      "material": {"Custom": {"name": "Epoxy", "feed_scale_factor": 1.0}}}],
                   "toolpaths": []})
    # Setup 3: Front
    s3_ops = []
    face_front = op(18, model_id=mid["face_inside_clamp_ring.dxf"], name="Face front to T (inside the clamp ring)")
    params(face_front).update({"depth": cam["face_front"], "depth_per_pass": cam["face_front"], "spindle_rpm": RPM_18})
    s3_ops.append(face_front)
    relief_depth = T - export["z"]["relief_floor"]
    fb = op(20, model_id=mid["relief_sheet_s1.stl"], boundary=by_selection(mid["edge_outer.dxf"]))
    params(fb).update({"depth_per_pass": round(relief_depth / math.ceil(relief_depth / params(ops[20])["depth_per_pass"]), 4),
                       "spindle_rpm": RPM_18})
    s3_ops.append(fb)
    # ONE tier (wide_finish_sweep_2026-12-19/RESULTS.md, variant c_r1only): the R1 tapered ball
    # finishes the whole relief; front 244.1 min against 511.7 with [R3 ball, R1], bite peak 2.00 mm
    # inside its finishing row, less uncut area. The runner-up there keeps the R3 tier at max depth 3.
    for tid in (45,):
        tier = op(tid, model_id=mid["relief_sheet_s1.stl"])
        tier["boundary"] = {"enabled": False, "source": "stock", "containment": "center", "offset": 0.0}
        tier["planner_origin"] = {"plan_id": 0, "tier": 0, "tier_count": 1}
        tier["name"] = "Finish one tier scallop (R1.0)"
        tier["heights"]["bottom_z"] = manual(export["z"]["relief_floor"] - 0.2)
        tier["dressups"]["max_depth_of_cut"] = "auto"
        if tid == 44:
            # The R3 ball: the GUI "Apply feeds" (MCP apply_feeds, no pick) on this project, 2026-12-19.
            params(tier).update({"feed_rate": 1365.0, "plunge_rate": 682.0, "spindle_rpm": 21000})
        s3_ops.append(tier)
    prof = op(24, model_id=mid["block_outline.dxf"])
    params(prof)["floor"] = {"from": "top", "depth": T}
    prof["heights"]["top_z"] = manual(T)
    s3_ops.append(prof)
    setups.append({"id": 2, "name": "3 Front", "face_up": "bottom", "z_rotation": "0", "xy_datum": "pins", "z_datum": "table",
                   "datum_notes": (f"Front up, flipped on the pins. Z0 = spoilboard = the back face. CAUTION: the pins must stay "
                                   f"below {cam['pin_top_max']} (the face pass crosses them). {ring_note}"),
                   "toolpaths": s3_ops})

    project = {"format_version": R["format_version"], "job": job, "tools": tools, "models": models, "setups": setups}
    head = ("# rs_cam two-sided job: RivMap oak block nz-wanaka-wide (28 x 21 LEDs, block 484 x 358 x 24.5).\n"
            "# GENERATED by planning/rivmap_block_job/derive_wanaka_wide.py (first hand-off, 2026-12-19).\n"
            f"# Setup-1 frame = the back-view DXF frame: x = {bx1} - X_block, y = Y_block + {-by0}, z = T1 - z_block, T1 = {T1}.\n"
            f"# Stock {STOCK_X:g} x {STOCK_Y:g} x {RAW_TOP_MM:g}, the block centred ({mx:g} at each end, {my:g} on each long side).\n\n")
    write_if_changed(PROJECT_OUT, (head + tomli_w.dumps(project)).encode())

    summary = {
        "project": str(PROJECT_OUT), "stock": [STOCK_X, STOCK_Y, RAW_TOP_MM], "margins": {"ends": mx, "long_sides": my},
        "pins_stock_local": [[round(x, 2), round(y, 2)] for x, y in pins], "pin_hole_depth_from_T1": round(T1 + pin_pen, 3),
        "T1": T1, "cavity_floor_z": cav_floor, "sea_floor_z": sea_floor, "v_offset": round(v_offset, 6),
        "sea_area_mm2": round(sea.area, 1), "sea_parts": len(getattr(sea, "geoms", [sea])),
        "sea_pocket_ml": round(sea.area * (cav_floor - sea_floor) / 1000.0, 1),
        "bays": len(bay_parts), "bay_area_mm2": round(sum(g.area for g in bay_parts), 1),
        "sea_slivers_left_oak_mm2": round(narrow_left, 2), "holes_dropped": len(holes),
        "lakes_closed": n_lakes_closed, "lake_floors_raised_to_flute": int(n_raised), "lakes_open": n_open_lakes, "lake_pocket_groups": [(lp["n"], round(lp["floor"], 3)) for lp in lake_pockets],
        "target_triangles": int(len(target)), "bulk_levels": n_big,
        "ops": [(s["name"], [(t["id"], t["name"], t["tool_id"]) for t in s["toolpaths"]]) for s in setups],
    }
    (HERE / "nz_wanaka_wide_derive_summary.json").write_text(json.dumps(summary, indent=1) + "\n")
    print(json.dumps(summary, indent=1))


if __name__ == "__main__":
    main()
