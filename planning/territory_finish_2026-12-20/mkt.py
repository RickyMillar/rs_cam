"""Write the variant projects of stage 1 (territory finish, 2026-12-20).

Run:  uv run --with tomli-w --with ezdxf --with shapely python mkt.py <batch>
- Writes the variant DXFs (sea insets, board minus sea) to ~/.cache/rs_cam_wide/territory/dxf/
  (variant-only: not in ~/cnc_jobs).
- Writes base_territory.toml: the fixture nz_wanaka_wide_r3_r1_auto.toml plus the variant DXF models
  (the CLI `variants` refuses a variant whose models differ from the base, so the base holds them).
- Writes variants/<batch>/<name>.toml and variants/<batch>/variants.json.
The tier helpers come from the sweep script mkv.py (tier_set, feeds, R3_CHART, R3_CHART_DEPTH).
"""
from __future__ import annotations

import copy
import json
import sys
import tomllib
from pathlib import Path

import ezdxf
import tomli_w
from shapely import segmentize
from shapely.geometry import MultiPolygon, Polygon, box

HERE = Path(__file__).resolve().parent
SWEEP = HERE.parent / "rivmap_block_job" / "wide_finish_sweep_2026-12-19"
sys.path.insert(0, str(SWEEP))
import mkv  # noqa: E402

FIXTURE = HERE.parents[1] / "planning" / "fixtures" / "nz_wanaka_wide" / "nz_wanaka_wide_r3_r1_auto.toml"
BASE = HERE / "base_territory.toml"
CNC = Path("/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide")
DXF = Path.home() / ".cache/rs_cam_wide/territory/dxf"
T_R1, T_R3, CAT_R2 = mkv.T_R1, mkv.T_R3, 10
# Tip radius of each big bit: the R2 catalogue tool diameter 4.0 (tapered_ball.toml), the R3 ball 6.0
# (tool 7 of the fixture). The inset of the big-bit region from the sea edge = the tip radius, so the
# ball stays on the sea in XY.
TIP_R = {CAT_R2: 2.0, T_R3: 3.0}
# The cut of the split R1 region: a vertical line through the sea (sea x 143.5..457.6 in the model
# frame, sea_pocket.dxf bounds); the slit is narrower than the R1 tip (diameter 2.0), so the ball
# shapes it from both sides.
SPLIT_X, SPLIT_GAP = 300.0, 0.1
# Vertex spacing of the dense sea loops: the 0.2 mm cell of deviations.bin times 2.5.
DENSE_MM = 0.5
SEA_MODEL = 6          # sea_pocket.dxf in the fixture
EDGE_MODEL = 3         # edge_outer.dxf (op 20's boundary)


def sea() -> Polygon:
    (e,) = list(ezdxf.readfile(CNC / "sea_pocket.dxf").modelspace())
    return Polygon([(v.dxf.location.x, v.dxf.location.y) for v in e.vertices])


def polys(g) -> list[Polygon]:
    return list(g.geoms) if isinstance(g, MultiPolygon) else ([g] if not g.is_empty else [])


def write_dxf(name: str, loops: list) -> Path:
    doc = ezdxf.new("R2010")
    doc.header["$INSUNITS"] = 4
    msp = doc.modelspace()
    for ring in loops:
        msp.add_polyline2d(list(ring.coords)[:-1], close=True)
    f = DXF / name
    doc.saveas(f)
    return f


def edge_outer() -> Polygon:
    """The relief rectangle (edge_outer.dxf, op 20's boundary); it equals the relief mesh XY bounds."""
    (e,) = list(ezdxf.readfile(CNC / "edge_outer.dxf").modelspace())
    return Polygon([(v.dxf.location.x, v.dxf.location.y) for v in e.vertices])


# Variant DXF models: name -> (file, loops). sea_in<d>: the sea inset by d mm (the big-bit region).
# board_minus_sea_in<d>: the relief rectangle (edge_outer) with the sea inset by d mm as holes (the R1
# region). A first try with the stock rectangle as the outer loop ran the R1 offset cascade for 29 min
# with 1601 cavalier panics and no end (STAGE1.md, "The R1 region with a hole").
def variant_models(p: dict) -> dict[str, list]:
    S = sea()
    out = {}
    for d in (2, 3):
        out[f"sea_in{d}"] = [q.exterior for q in polys(S.buffer(-d))]
    rect = edge_outer()
    for d in (3, 4, 5, 6):
        out[f"board_minus_sea_in{d}"] = [rect.exterior] + [q.exterior for q in polys(S.buffer(-d))]
    # The same R1 region cut in two at model x = SPLIT_X with a SPLIT_GAP slit, so each piece has no
    # hole and the R1 keeps the offset cascade of the control (iso_field false). The selection union
    # (generation.rs resolve_boundary_selection_polys) does not join two pieces that do not touch.
    for d in (3, 4, 5, 6):
        R = rect.difference(S.buffer(-d))
        pieces = polys(R.intersection(box(-1e4, -1e4, SPLIT_X - SPLIT_GAP / 2, 1e4))) + \
            polys(R.intersection(box(SPLIT_X + SPLIT_GAP / 2, -1e4, 1e4, 1e4)))
        assert len(pieces) == 2 and all(len(q.interiors) == 0 for q in pieces), d
        out[f"board_minus_sea_in{d}_split"] = [q.exterior for q in pieces]
    # The sea region with a vertex at least every DENSE_MM along each edge. The outer scallop ring of
    # op 44 follows the boundary loop and is a straight feed between two loop vertices: a 70 mm edge
    # along the north coast cut up to 1.5 mm below the model (figs/gouge_*.png, gouge_look.py).
    for d in (2, 3):
        out[f"sea_in{d}_dense"] = [segmentize(q, DENSE_MM).exterior for q in polys(S.buffer(-d))]
    return out


def make_base() -> dict[str, int]:
    """Write base_territory.toml; return model name -> id."""
    p = mkv.load(FIXTURE)
    ids = {}
    for name, loops in variant_models(p).items():
        f = write_dxf(f"{name}.dxf", loops)
        mid = 1 + max(m["id"] for m in p["models"])
        p["models"].append({"id": mid, "path": str(f), "name": f"{name}.dxf (territory variant)", "kind": "dxf",
                            "units": {"kind": "millimeters"}})
        ids[name] = mid
    head = FIXTURE.read_text().split("\n", 1)[0]
    assert head.startswith("format_version"), head
    BASE.write_text(tomli_w.dumps(p))
    return ids


def sel(*models: int) -> dict:
    return {"enabled": True, "containment": "center", "offset": 0.0,
            "source": {"selection": {"holes": False, "selection": {"rules": [
                {"source": {"model": m}, "filter": {"kinds": {"only": ["loop", "circle"]}}} for m in models]}}}}


STOCK_BOUNDARY = {"enabled": False, "source": "stock", "containment": "center", "offset": 0.0}


def ladder2(tool_ids: list[int]) -> dict:
    """mkv.ladder() on base_territory.toml: tiers [big, R1], every tier "auto", the R3 at its chart feed
    and stated depth."""
    p = mkv.load(BASE)
    mkv.tier_set(p, tool_ids)
    for t in mkv.front(p)["toolpaths"]:
        if t.get("planner_origin"):
            t["dressups"]["max_depth_of_cut"] = "auto"
            if t["tool_id"] == T_R3:
                t["dressups"]["max_depth_of_cut"] = mkv.R3_CHART_DEPTH
                mkv.feeds(p, t["id"], *mkv.R3_CHART)
    return p


def sea_variant(ids: dict, big: int, r1_hole_inset: float | None, tag: str, split: bool = False,
                dense: bool = False) -> dict:
    """Op 44 = the big bit on the sea (inset by its tip radius). Op 45 = the R1 on the whole board
    (r1_hole_inset None) or on the board minus the sea inset by r1_hole_inset."""
    p = ladder2([big, T_R1])
    r = TIP_R[big]
    t0, t1 = mkv.op(p, 44), mkv.op(p, 45)
    t0["boundary"] = sel(ids[f"sea_in{int(r)}" + ("_dense" if dense else "")])
    t0["name"] = f"Finish sea scallop (tool {t0['tool_id']}, sea inset {r:g})"
    if r1_hole_inset is None:
        t1["boundary"] = copy.deepcopy(STOCK_BOUNDARY)
        t1["name"] = "Finish board scallop (R1.0)"
    else:
        if split:
            t1["boundary"] = sel(ids[f"board_minus_sea_in{int(r1_hole_inset)}_split"])
        else:
            t1["boundary"] = sel(ids[f"board_minus_sea_in{int(r1_hole_inset)}"])
            # The offset cascade does not end on a region with a hole (see above): the iso-scallop field.
            t1["operation"]["params"]["iso_field"] = True
        t1["name"] = f"Finish board minus sea scallop (R1.0, hole inset {r1_hole_inset:g})"
    return p


def plan_variant(big: int) -> dict:
    """Planner territory: op 44 (the big bit) bounded to tier 0 of the ladder = the complement of the
    finer tiers' owned islands (session/multitool.rs, the `recipe.tier == 0` arm). Op 45 = tier 1."""
    p = ladder2([big, T_R1])
    t0, t1 = mkv.op(p, 44), mkv.op(p, 45)
    b = copy.deepcopy(t1["boundary"])
    b["source"]["planned_tier_regions"]["tier"] = 0
    t0["boundary"] = b
    t0["name"] = f"Finish tier 0 territory scallop (tool {t0['tool_id']})"
    return p


def r1_only() -> dict:
    p = mkv.load(BASE)
    mkv.r1_only(p)
    return p


def rough_off_sea(p: dict) -> None:
    """Op 20 keeps out of the sea: its selection names edge_outer AND the sea; the sea loop nests in the
    edge loop, so it is a hole of the union (generation.rs resolve_boundary_selection_polys). Containment
    stays Inside: the 18 mm tool stays out of the sea."""
    b = mkv.op(p, 20)["boundary"]
    rule = copy.deepcopy(b["source"]["selection"]["selection"]["rules"][0])
    rule["source"]["model"] = SEA_MODEL
    b["source"]["selection"]["selection"]["rules"].append(rule)


def batch_t20(ids: dict) -> dict:
    v = {"c_r1only": r1_only()}
    p = r1_only(); mkv.set_md(p, 45, "off"); v["c_r1only_off"] = p
    p = r1_only(); mkv.op(p, 45)["operation"]["params"]["iso_field"] = True; v["c_r1only_iso"] = p
    for big, tag in ((CAT_R2, "R2"), (T_R3, "R3")):
        r = TIP_R[big]
        v[f"T_sea_{tag}__R1all"] = sea_variant(ids, big, None, tag)
        v[f"T_sea_{tag}__R1rest_ov1"] = sea_variant(ids, big, r + 1, tag)
        v[f"T_sea_{tag}__R1rest_ovr"] = sea_variant(ids, big, 2 * r, tag)
        v[f"T_plan_{tag}_R1"] = plan_variant(big)
    p = sea_variant(ids, CAT_R2, 3, "R2"); mkv.set_md(p, 45, "off"); v["T_sea_R2__R1rest_ov1_r1off"] = p
    return v


def batch_t18(ids: dict) -> dict:
    """Keep-through 18 (op 20 in the tail): the rough with and without the sea."""
    v = {"c_r1only_k18": r1_only(), "T_sea_R2__R1rest_ov1_k18": sea_variant(ids, CAT_R2, 3, "R2"),
         "T_sea_R3__R1rest_ov1_k18": sea_variant(ids, T_R3, 4, "R3")}
    for big, tag in ((CAT_R2, "R2"), (T_R3, "R3")):
        p = sea_variant(ids, big, TIP_R[big] + 1, tag); rough_off_sea(p); v[f"R_seaoff_{tag}__R1rest_ov1"] = p
    p = sea_variant(ids, CAT_R2, 3, "R2"); rough_off_sea(p); mkv.set_md(p, 44, "off"); v["R_seaoff_R2_off__R1rest_ov1"] = p
    p = sea_variant(ids, T_R3, 4, "R3"); rough_off_sea(p); mkv.set_md(p, 44, "off"); v["R_seaoff_R3_off__R1rest_ov1"] = p
    # The north-coast gouge of op 44 (gouge_look.py): does it go with the max-depth extra cuts off?
    p = sea_variant(ids, T_R3, None, "R3"); mkv.set_md(p, 44, "off"); v["T_sea_R3__R1all_md44off_k18"] = p
    return v


def batch_t20b(ids: dict) -> dict:
    """The R1 rest region in two hole-free pieces (offset cascade, as the control)."""
    v = {}
    for big, tag in ((CAT_R2, "R2"), (T_R3, "R3")):
        r = TIP_R[big]
        v[f"T_sea_{tag}__R1split_ov1"] = sea_variant(ids, big, r + 1, tag, split=True)
        v[f"T_sea_{tag}__R1split_ovr"] = sea_variant(ids, big, 2 * r, tag, split=True)
    return v


def batch_t20c(ids: dict) -> dict:
    """Op 44 on the dense sea loop: does the gouge along the north coast go?"""
    return {f"T_sea_{tag}__R1all_dense": sea_variant(ids, big, None, tag, dense=True)
            for big, tag in ((CAT_R2, "R2"), (T_R3, "R3"))}


BATCHES = {"t20": batch_t20, "t20b": batch_t20b, "t20c": batch_t20c, "t18": batch_t18}


def write(batch: str, variants: dict) -> None:
    d = HERE / "variants" / batch
    d.mkdir(parents=True, exist_ok=True)
    rows = []
    for name, p in variants.items():
        f = d / f"{name}.toml"
        f.write_text(tomli_w.dumps(p))
        rows.append({"name": name, "project": str(f)})
    (d / "variants.json").write_text(json.dumps(rows, indent=1) + "\n")
    print(d / "variants.json", len(rows))


if __name__ == "__main__":
    ids = make_base()
    write(sys.argv[1], BATCHES[sys.argv[1]](ids))
