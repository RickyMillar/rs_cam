"""Write the variant project files of the wide-block front finish sweep (2026-12-19).

Run:  uv run --with tomli-w python mkv.py <batch>
Each variant is the base project with another tail in setup "3 Front" (the ops after the prefix).
The script writes variants/<batch>/<name>.toml and variants/<batch>/variants.json
(the --variants-file of `rs_cam_cli variants`).
"""
from __future__ import annotations

import copy
import json
import re
import sys
import tomllib
from pathlib import Path

import tomli_w

HERE = Path(__file__).resolve().parent
BASE = HERE.parent / "nz_wanaka_wide.toml"  # NOTE 2026-12-20: now the R1-only derive; batches a-d used the two-tier file (= fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml)
FRONT = "3 Front"
T_FLAT6, T_R1, T_FLAT2, T_ROUGH18, T_R3 = 0, 4, 5, 6, 7


def load(base: Path = BASE) -> dict:
    return tomllib.loads(base.read_text())


def front(p: dict) -> dict:
    return next(s for s in p["setups"] if s["name"] == FRONT)


def op(p: dict, op_id: int) -> dict:
    return next(t for t in front(p)["toolpaths"] if t["id"] == op_id)


def next_id(p: dict) -> int:
    """The id `AddToolpath` gives a new operation: one more than the largest id of the project."""
    return 1 + max(t["id"] for s in p["setups"] for t in s["toolpaths"])


def set_md(p: dict, op_id: int, md) -> None:
    """max_depth_of_cut: "auto", "off" or a stated depth (mm)."""
    op(p, op_id)["dressups"]["max_depth_of_cut"] = md


def tiers(p: dict, tool_ids: list[int], **dials) -> None:
    """Rewrite the planner tiers: one scallop op per tool, cloned from op 45 (tier >= 1) or 44 (tier 0)."""
    ops = front(p)["toolpaths"]
    t0, t1 = copy.deepcopy(op(p, 44)), copy.deepcopy(op(p, 45))
    keep = [t for t in ops if t["id"] not in (44, 45)]
    i24 = next(i for i, t in enumerate(keep) if t["id"] == 24)
    new = []
    for k, tid in enumerate(tool_ids):
        src = t0 if k == 0 else t1
        t = copy.deepcopy(src)
        t["id"] = 44 + k if k < 2 else max([next_id(p)] + [1 + n["id"] for n in new])
        t["tool_id"] = tid
        t["name"] = f"Finish tier {k} scallop (tool {tid})"
        t["planner_origin"] = {"plan_id": 0, "tier": k, "tier_count": len(tool_ids)}
        if k > 0:
            b = t["boundary"]["source"]["planned_tier_regions"]
            b["tool_ids"] = list(tool_ids)
            b["tier"] = k
            for key, v in dials.items():
                if key in ("overlap_mm", "max_regions_per_tier", "coarseness", "rim_erosion_mm", "fill_holes_below_mm2"):
                    b["islands"][key] = v
                else:
                    b[key] = v
        new.append(t)
    front(p)["toolpaths"] = keep[:i24] + new + keep[i24:]


def feeds(p: dict, op_id: int, feed: float, plunge: float, rpm: int) -> None:
    op(p, op_id)["operation"]["params"].update({"feed_rate": feed, "plunge_rate": plunge, "spindle_rpm": rpm})


def scallop(p: dict, op_id: int, h: float) -> None:
    op(p, op_id)["operation"]["params"]["scallop_height"] = h


def write(batch: str, variants: dict) -> None:
    d = HERE / "variants" / batch
    d.mkdir(parents=True, exist_ok=True)
    rows = []
    for name, p in variants.items():
        f = d / f"{name}.toml"
        f.write_text(tomli_w.dumps(p))
        rows.append({"name": name, "project": str(f)})
    (d / "variants.json").write_text(json.dumps(rows, indent=1) + "\n")
    print(d / "variants.json")


def batch_a() -> dict:
    """Max depth of cut on the base prefix (rough dpp 4)."""
    v = {}
    v["a_base"] = load()
    p = load(); set_md(p, 44, "off"); v["a_t0off"] = p
    p = load(); set_md(p, 44, 2.0); v["a_t0md2"] = p
    p = load(); set_md(p, 44, 3.0); v["a_t0md3"] = p
    p = load(); set_md(p, 44, "off"); set_md(p, 45, "off"); v["a_off_off"] = p
    return v


def rough_dpp(p: dict, dpp: float) -> None:
    op(p, 20)["operation"]["params"]["depth_per_pass"] = dpp


def add_rest6(p: dict, dpp: float, leave_axial: float, stepover: float = 1.5) -> None:
    """A front rest rough with the 6 mm flat (tool 0) on the remaining stock, after op 20.

    The op is op 20 (adaptive3d on the relief, the edge boundary) with tool 0; the speeds are the
    ones of the project's back rest op 2 (the same bit, the same op kind, Suggest of this project)."""
    back_rest = next(t for s in p["setups"] for t in s["toolpaths"] if t["id"] == 2)
    r = copy.deepcopy(op(p, 20))
    r["id"] = next_id(p)
    r["name"] = f"Front rest 6 mm (dpp {dpp:g}, leave {leave_axial:g})"
    r["tool_id"] = T_FLAT6
    r["stock_source"] = "from_remaining_stock"
    pr = r["operation"]["params"]
    bp = back_rest["operation"]["params"]
    for k in ("feed_rate", "plunge_rate", "ramp_feed_rate", "spindle_rpm", "region_ordering", "detect_flat_areas"):
        pr[k] = bp[k]
    pr.update({"stepover": stepover, "depth_per_pass": dpp, "stock_to_leave_axial": leave_axial})
    ops = front(p)["toolpaths"]
    i = next(k for k, t in enumerate(ops) if t["id"] == 20)
    ops.insert(i + 1, r)


def batch_b() -> dict:
    """The prior stock: the front rough at depth per pass 2 or 3 (run with keep-through 18)."""
    v = {}
    p = load(); rough_dpp(p, 2.0); v["b_d2"] = p
    p = load(); rough_dpp(p, 3.0); v["b_d3"] = p
    return v


def batch_b2() -> dict:
    """The prior stock: a 6 mm rest rough after op 20, before the tiers (run with keep-through 20)."""
    v = {}
    p = load(); add_rest6(p, 2.0, 0.3); v["b_r6d2"] = p
    p = load(); add_rest6(p, 1.0, 0.3); v["b_r6d1"] = p
    return v


CATALOGUE = Path.home() / ".config/rs_cam/tools/tapered_ball.toml"
# New tapered balls (catalogue only: the operator may not own them). Project id -> catalogue name.
NEW_TOOLS = {8: "R0.5mm x 6mm x 20mm 2F Tapered Ball", 9: "R1.5mm x 6mm x 20mm 2F Tapered Ball",
             10: "R2.0mm x 6mm x 20mm 2F Tapered Ball"}


def add_catalogue_tool(p: dict, tid: int) -> int:
    """Add catalogue tool `tid` (a NEW_TOOLS key) with the id `AddTool` gives it (one more than the largest)."""
    cat = tomllib.loads(CATALOGUE.read_text())["tools"]
    c = next(t for t in cat if t["name"] == NEW_TOOLS[tid])
    t = copy.deepcopy(next(t for t in p["tools"] if t["id"] == T_R1))
    t.update({"id": 1 + max(x["id"] for x in p["tools"]), "name": c["name"] + " (catalogue: you may not own it)", "tool_number": 100 + tid,
              "diameter": c["diameter"], "shaft_diameter": c["shaft_diameter"], "vendor": c["vendor"],
              "product_id": c["product_id"]})
    t["taper_half_angle"] = {"estimated": c["taper_half_angle"]["estimated"], "basis": "catalogue tapered_ball.toml"}
    t["cutting_length"] = {"estimated": c["cutting_length"]["estimated"], "basis": "catalogue tapered_ball.toml"}
    # The stick-out stays the one of the owned R1 (tool 4), the same holder.
    p["tools"].append(t)
    return t["id"]


def feeds_probe() -> dict:
    """One small scallop op per new tool on fresh stock inside lake_pocket_0 (model 10), setup 3 only."""
    p = load()
    for tid in NEW_TOOLS:
        add_catalogue_tool(p, tid)
    s3 = front(p)
    p["setups"] = [s3]
    t1 = op(p, 45)
    rest = []
    for k, tid in enumerate(NEW_TOOLS):
        t = copy.deepcopy(t1)
        t["id"], t["tool_id"], t["name"], t["stock_source"] = 70 + k, tid, f"probe tool {tid}", "fresh"
        t.pop("planner_origin", None)
        t["boundary"] = copy.deepcopy(op(p, 20)["boundary"])
        t["boundary"]["source"]["selection"]["selection"]["rules"][0]["source"]["model"] = 10
        rest.append(t)
    s3["toolpaths"] = rest
    return {"feeds_probe": p}


def r1_only(p: dict) -> None:
    """One tier: the R1 (tool 4) machines the whole relief (op 45 with the boundary of op 44)."""
    t0 = op(p, 44)
    t1 = op(p, 45)
    t1["boundary"] = copy.deepcopy(t0["boundary"])
    t1["planner_origin"] = {"plan_id": 0, "tier": 0, "tier_count": 1}
    t1["name"] = "Finish one tier scallop (R1.0)"
    front(p)["toolpaths"] = [t for t in front(p)["toolpaths"] if t["id"] != 44]


def batch_c() -> dict:
    """Tier sets and dials on the base prefix (keep-through 20). The finish pass time is read
    with max depth off on tier 0 (the extra cuts do not change the final surface, batch a)."""
    v = {}
    p = load(); r1_only(p); v["c_r1only"] = p
    p = load(); set_md(p, 44, "off"); scallop(p, 44, 0.1); v["c_t0sc10"] = p
    p = load(); set_md(p, 44, "off"); tiers(p, [7, 4], overlap_mm=0.5); v["c_ov05"] = p
    p = load(); set_md(p, 44, "off"); tiers(p, [7, 4], overlap_mm=1.0); v["c_ov10"] = p
    p = load(); set_md(p, 44, "off"); tiers(p, [7, 4], cell_mm=0.2); v["c_cell02"] = p
    return v


def new_tool_feeds() -> dict[int, tuple[float, float, int]]:
    """Speeds that `project --apply-suggest` wrote for each catalogue tool. Source: the table
    "Applying LUT-suggested feeds/speeds" in metrics/feeds_probe_stderr.log (probe op 70 + k = tool 8 + k)."""
    out = {}
    for line in (HERE / "metrics" / "feeds_probe_stderr.log").read_text().splitlines():
        m = re.match(r"(7[0-2]) probe tool (\d+)\s+\d+→(\d+)\s+\d+→(\d+)\s+\S+\s+\S+\s+\d+→(\d+)", line)
        if m:
            out[int(m[2])] = (float(m[3]), float(m[4]), int(m[5]))
    assert set(out) == set(NEW_TOOLS), out
    return out


def tier_set(p: dict, tool_ids: list[int], resolution_mm: float | None = None, **dials) -> None:
    """tiers() plus the catalogue tools and their probe speeds; tier 0 max depth off (see batch_c).
    `tool_ids` holds owned project ids or NEW_TOOLS keys."""
    nf = new_tool_feeds()
    # The feeds of each owned tool, read from the op of the base that already runs it (before tiers()
    # replaces the planner ops). tiers() clones tier 0 from op 44 (the R3 op), so without this an owned
    # tool in tier 0 ran at the R3 feeds (defect 2 of batch g, 2026-12-20).
    own = {t["tool_id"]: {k: t["operation"]["params"][k] for k in ("feed_rate", "plunge_rate", "spindle_rpm")}
           for t in front(p)["toolpaths"] if t.get("planner_origin")}
    pid = {tid: (add_catalogue_tool(p, tid) if tid in NEW_TOOLS else tid) for tid in tool_ids}
    tiers(p, [pid[t] for t in tool_ids], **dials)
    for t in front(p)["toolpaths"]:
        if t.get("planner_origin") and t["tool_id"] in own and t["tool_id"] not in NEW_TOOLS:
            t["operation"]["params"].update(own[t["tool_id"]])
    set_md(p, 44, "off")
    for tid in tool_ids:
        if tid in NEW_TOOLS:
            for t in front(p)["toolpaths"]:
                if t["tool_id"] == pid[tid]:
                    feeds(p, t["id"], *nf[tid])
    if resolution_mm is not None:
        p["job"]["simulation"]["resolution_mm"] = resolution_mm


def batch_d() -> dict:
    v = {}
    # The R0.5 rest needs a 0.1 mm cell (the CLI refuses 0.2: TIP radius / 5).
    p = load(); tier_set(p, [7, 4, 8], resolution_mm=0.1); v["d_r3_r1_r05"] = p
    p = load(); tier_set(p, [10, 4]); v["d_r2_r1"] = p
    p = load(); tier_set(p, [9, 4]); v["d_r15_r1"] = p
    p = load(); tier_set(p, [7, 9, 4]); v["d_r3_r15_r1"] = p
    # Tier 0 at the top of the chip band of row amana-ball-hardwood-scallop-6000-2f (0.025-0.04 mm,
    # observations/amana_ball_nose.json): feed = 0.04 x 2 flutes x 21000 rpm = 1680; plunge keeps the
    # ratio 682/1365 of the applied feeds.
    p = load(); set_md(p, 44, 3.0); feeds(p, 44, 0.04 * 2 * 21000, round(0.04 * 2 * 21000 * 682 / 1365), 21000)
    v["d_t0md3_f1680"] = p
    # The one-tier R1 (c_r1only) with max depth off: the bite that the auto layers hold back.
    p = load(); r1_only(p); set_md(p, 45, "off"); v["d_r1only_off"] = p
    return v


# Batches f and g (2026-12-20): ladders of the owned bits (operator: "we have a r2 a r1.5 a r1 and a r3
# and a r0.5"), every tier inside its own row. Base: the fixture with tiers [R3, R1] (ops 44, 45).
LADDER_BASE = HERE.parents[1] / "fixtures" / "nz_wanaka_wide" / "nz_wanaka_wide_r3_r1_auto.toml"
# The R3 ball (tool 7) at the printed Amana v7 row, Hardwood, 1/4 in: 0.005-0.007 in/tooth at 18,000 rpm,
# depth 1 x D (crates/rs_cam_core/data/vendor_lut/sources/amana_ball_nose_v7.txt lines 3, 14). Feed at the
# middle chip: (0.127 + 0.1778) / 2 x 2 flutes x 18000; plunge half. The stated depth 6 mm is under 1 x D.
R3_CHART = (round((0.127 + 0.1778) / 2 * 2 * 18000), round((0.127 + 0.1778) / 2 * 18000), 18000)
R3_CHART_DEPTH = 6.0


def ladder(tool_ids: list[int], resolution_mm: float | None = None) -> dict:
    """tier_set() on the ladder base, then every tier "auto" (each bit reads its own row), and the R3
    tier (tool 7) at the printed chart feed and a stated depth."""
    p = load(LADDER_BASE)
    tier_set(p, tool_ids, resolution_mm=resolution_mm)
    for t in front(p)["toolpaths"]:
        if t.get("planner_origin"):
            t["dressups"]["max_depth_of_cut"] = "auto"
            if t["tool_id"] == T_R3:
                t["dressups"]["max_depth_of_cut"] = R3_CHART_DEPTH
                feeds(p, t["id"], *R3_CHART)
    return p


def batch_f() -> dict:
    """Two- and three-tier ladders at the 0.2 mm cell (keep-through 20)."""
    return {"f_r2_r1": ladder([10, 4]), "f_r15_r1": ladder([9, 4]), "f_r2_r15_r1": ladder([10, 9, 4]),
            "f_r3c_r2_r1": ladder([7, 10, 4]), "f_r3c_r15_r1": ladder([7, 9, 4])}


def batch_g() -> dict:
    """Ladders that end at the R0.5 (the CLI needs a 0.1 mm cell for it)."""
    return {"g_r1_r05": ladder([4, 8], 0.1), "g_r15_r1_r05": ladder([9, 4, 8], 0.1),
            "g_r2_r1_r05": ladder([10, 4, 8], 0.1)}


def batch_h() -> dict:
    """The simulation cell and the extra cuts: R1 alone (c_r1only) at 0.1 mm, max depth auto and off
    (keep-through 20; the base is h_r1_01 itself, so the prefix runs at 0.1 mm too)."""
    v = {}
    p = load(LADDER_BASE); r1_only(p); p["job"]["simulation"]["resolution_mm"] = 0.1; v["h_r1_01"] = p
    p = load(LADDER_BASE); r1_only(p); set_md(p, 45, "off"); p["job"]["simulation"]["resolution_mm"] = 0.1; v["h_r1_01_off"] = p
    return v


def batch_i() -> dict:
    """Re-run of the 0.2 mm ladders on one binary after the fixes of 2026-12-20 (seed ring, entry feeds,
    no retry cap, inverted offset ring): R1 alone and every f ladder."""
    p = load(LADDER_BASE); r1_only(p)
    return {"i_r1only": p, **{"i" + k[1:]: v for k, v in batch_f().items()}}


def batch_j() -> dict:
    """The 0.1 mm ladders (the R0.5 needs it), base = j_r1only (R1 alone at 0.1 mm), with the owned-tool
    feeds fixed in tier_set(); g_r1_r05 is valid again."""
    p = load(LADDER_BASE); r1_only(p); p["job"]["simulation"]["resolution_mm"] = 0.1
    return {"j_r1only": p, **{"j" + k[1:]: v for k, v in batch_g().items()}}


def same_strategy(p: dict, r3: bool = False) -> dict:
    """Tier 0 runs the strategy of the R1 alone: tiers() clones tier 0 from op 44 (the R3 op, iso_field on,
    lead in/out on, hookup 3 mm), which is not the strategy of op 45 (2026-12-21: j_r1_r05 R1 tier 340.1
    min against 201.0 alone). The three keys come from op 45 of the ladder base."""
    src = op(load(LADDER_BASE), 45)
    for t in front(p)["toolpaths"]:
        if t.get("planner_origin", {}).get("tier") == 0 and (r3 or t["tool_id"] != T_R3):
            for k in ("iso_field", "intra_pass_hookup_mm"):
                t["operation"]["params"][k] = src["operation"]["params"][k]
            t["dressups"]["lead_in_out"] = src["dressups"]["lead_in_out"]
    return p


def batch_k() -> dict:
    """Batches i and j with tier 0 at the strategy of the R1 alone (same_strategy); the R3 tier 0 keeps its own."""
    v = {"k" + k[1:]: same_strategy(p) for k, p in batch_i().items() if "r3c" not in k and k != "i_r1only"}
    v.update({"k" + k[1:] + "_01": same_strategy(p) for k, p in batch_j().items() if k != "j_r1only"})
    return v


def batch_k3() -> dict:
    """The R3 ladders with the R3 tier 0 at the strategy of the R1 alone too (same_strategy(r3=True));
    the R3 at the printed chart feed and a stated 6 mm (ladder())."""
    return {"k3_r3_r1": same_strategy(ladder([7, 4]), r3=True),
            "k3_r3_r2_r1": same_strategy(ladder([7, 10, 4]), r3=True),
            "k3_r3_r15_r1": same_strategy(ladder([7, 9, 4]), r3=True),
            "k3_r3_r1_iso": ladder([7, 4])}


def set_cusp(p: dict, h: float) -> dict:
    """Every planner tier at cusp h: the op scallop height and the tier map tolerance (the cusp the
    reach labels use)."""
    for t in front(p)["toolpaths"]:
        if t.get("planner_origin"):
            t["operation"]["params"]["scallop_height"] = h
            src = t["boundary"].get("source")
            if isinstance(src, dict) and "planned_tier_regions" in src:
                src["planned_tier_regions"]["tolerance_mm"] = h
    return p


def batch_m() -> dict:
    """Half cusp (operator 2026-12-21: the flats of the last wanaka cut had visible cusps). The R1 alone
    and R2->R1 (tier 0 at the R1-alone strategy) at cusp 0.05 and 0.025, 0.1 mm cell (base
    variants/j/j_base_ladder_01.toml) so the measure resolves the finer cusp."""
    v = {}
    for h, tag in ((0.05, "c050"), (0.025, "c025")):
        p = load(LADDER_BASE); r1_only(p); p["job"]["simulation"]["resolution_mm"] = 0.1
        v[f"m_r1only_{tag}"] = set_cusp(p, h)
        v[f"m_r2_r1_{tag}"] = set_cusp(same_strategy(ladder([10, 4], 0.1)), h)
    return v


def batch_n() -> dict:
    """The R3 ladders at the half cusp (0.025), 0.1 mm cell: R3->R1 with the R3 tier on the planner's iso
    field (the better R3 strategy, batch k3) and on the R1-alone strategy, and R3->R2->R1 (iso on the R3)."""
    return {"n_r3_r1_iso_c025": set_cusp(ladder([7, 4], 0.1), 0.025),
            "n_r3_r1_off_c025": set_cusp(same_strategy(ladder([7, 4], 0.1), r3=True), 0.025),
            "n_r3_r2_r1_iso_c025": set_cusp(same_strategy(ladder([7, 10, 4], 0.1)), 0.025)}


BATCHES = {"a": batch_a, "b": batch_b, "b2": batch_b2, "c": batch_c, "d": batch_d, "d2": lambda: {k: v for k, v in batch_d().items() if k in ("d_r2_r1", "d_r15_r1", "d_r3_r15_r1")},
            "d3": lambda: {k: v for k, v in batch_d().items() if k == "d_r3_r1_r05"}, "probe": feeds_probe, "f": batch_f, "g": batch_g, "h": batch_h, "i": batch_i, "j": batch_j, "k": batch_k, "k3": batch_k3, "m": batch_m, "n": batch_n}

if __name__ == "__main__":
    write(sys.argv[1], BATCHES[sys.argv[1]]())
