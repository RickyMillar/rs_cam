"""Tabulate the wide finish sweep, write RESULTS.md and assert every number in it.

Use: python3 tabulate.py           (asserts; writes RESULTS.md from RESULTS.template.md; prints ALL ASSERTED)
     python3 tabulate.py --check   (asserts; fails if RESULTS.md differs from the render)

Inputs: metrics/<batch>.json (extract.py writes them from the CLI output). RESULTS.template.md holds the
prose with placeholders. Every number in RESULTS.md is a placeholder that this script fills from the metrics,
or a project input that the template names (feeds, ids, dials). The asserts below check the claims of the
prose (the recommendation is the fastest in-row variant, the a_* surfaces are equal, and more).
"""

import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
M: dict[str, dict] = {}
for f in sorted((HERE / "metrics").glob("*.json")):
    d = json.loads(f.read_text())
    if "variants" not in d:
        continue
    for name, v in d["variants"].items():
        if v["status"] == "ok":
            M[name] = v

FACE, ROUGH, OUTLINE = "18", "20", "24"


def mins(s: float) -> float:
    return s / 60.0


def tier_ops(v: dict) -> list[str]:
    return [k for k, o in v["ops"].items() if k not in (FACE, ROUGH, OUTLINE) and "scallop" in o["name"].lower()]


def rest_ops(v: dict) -> list[str]:
    return [k for k in v["ops"] if k not in (FACE, ROUGH, OUTLINE) and k not in tier_ops(v)]


def front(v: dict) -> float:
    return mins(sum(o["runtime_s"] for o in v["ops"].values()))


def finish(v: dict) -> float:
    return mins(sum(v["ops"][k]["runtime_s"] for k in tier_ops(v)))


def tier_bites(v: dict) -> list[float]:
    """Bite peak per tier op, in tier order. The sim_triage lines carry no op name: the tiers run from
    the largest tool to the smallest, and the line with the larger median bite belongs to the larger tool."""
    lines = sorted(v["crosses_standing"], key=lambda c: -c["median_mm"])
    assert len(lines) == len(tier_ops(v)), (v["ops"].keys(), lines)
    return [c["peak_mm"] for c in lines]


def in_rows(v: dict) -> bool:
    return all(b <= v["ops"][k]["vendor_row_mm"] + 1e-9 for k, b in zip(tier_ops(v), tier_bites(v)))


def fields(name: str) -> dict[str, str]:
    v = M[name]
    ops, s, t = v["ops"], v["surface"], tier_ops(v)
    f = {
        "front": f"{front(v):.1f}", "finish": f"{finish(v):.1f}",
        "t0": f"{mins(ops[t[0]]['runtime_s']):.1f}", "rough": f"{mins(ops[ROUGH]['runtime_s']):.1f}",
        "bite": f"{max(tier_bites(v)):.2f}", "bite0": f"{tier_bites(v)[0]:.2f}",
        "row": f"{ops[t[0]]['vendor_row_mm']:.1f}", "chip": f"{ops[t[0]]['chip_max']:.4f}",
        "chip_bound": f"{ops[t[0]]['chip_bound']:.4f}",
        "contact": f"{max(ops[k]['contact_height_mm'] for k in t):.2f}",
        "rapid0": f"{ops[t[0]]['rapid_distance_mm']:.0f}",
        "u02": f"{s['over_model_0.2_mm2']:.0f}", "u05": f"{s['over_model_0.5_mm2']:.0f}",
        "ur1": f"{s['over_r1_0.2_mm2']:.0f}", "gouge": f"{s['gouge_0.05_mm2']:.1f}",
    }
    if rest_ops(v):
        f["rest"] = f"{sum(mins(ops[k]['runtime_s']) for k in rest_ops(v)):.1f}"
    return f


def row(name: str) -> str:
    v = M[name]
    ops, s, t = v["ops"], v["surface"], tier_ops(v)
    tiers = " / ".join(f"{mins(ops[k]['runtime_s']):.1f}" for k in t)
    rest = " / ".join(f"{mins(ops[k]['runtime_s']):.1f}" for k in rest_ops(v)) or "-"
    bites = " / ".join(f"{b:.2f}" for b in tier_bites(v))
    contact = " / ".join(f"{ops[k]['contact_height_mm']:.2f} ({ops[k]['vendor_row_mm']:.1f})" for k in t)
    tools = " / ".join(ops[k]["tool"].split(",")[0].split(" (")[0] for k in t)
    return (f"| {name} | {mins(ops[ROUGH]['runtime_s']):.1f} | {rest} | {tiers} | {front(v):.1f} | {bites} | "
            f"{contact} | {v['collision_count']}/{v['rapid_collision_count']} | "
            f"{s['over_model_0.2_mm2']:.0f} / {s['over_model_0.5_mm2']:.0f} / {s['over_r1_0.2_mm2']:.0f} | "
            f"{s['max_over_model_mm']:.2f} | {s['gouge_0.05_mm2']:.1f} | {'yes' if in_rows(v) else 'no'} | {tools} |")


HEADER = ("| variant | rough op 20 | rest op | tiers | front total | bite peak per tier (mm) | "
          "contact height peak (vendor row) mm | coll. / rapid coll. | uncut mm²: >0.2 / >0.5 / R1-reachable >0.2 | "
          "max uncut mm | gouge mm² | bites in rows | tier tools |\n"
          "|---|---|---|---|---|---|---|---|---|---|---|---|---|")


def table() -> str:
    return "\n".join([HEADER] + [row(n) for n in M])


def asserts() -> None:
    a = M["a_base"]
    # 1. Max depth does not change the surface: the a_* surfaces are equal.
    assert len({json.dumps(M[n]["surface"], sort_keys=True) for n in M if n.startswith("a_")}) == 1
    # 2. No collision in any variant.
    assert all(v["collision_count"] == 0 and v["rapid_collision_count"] == 0 for v in M.values())
    # 3. The recommendation: its bites are in its row, it is the fastest variant whose bites are in rows
    #    among those that leave no more R1-reachable material (a faster plan that leaves more stock is not
    #    a better plan: i_r2_r15_r1, the starved middle tier, batch i), and it leaves less uncut material
    #    over 0.5 mm and less R1-reachable material than now.
    r = M["c_r1only"]
    assert in_rows(r)
    as_clean = [n for n in M if in_rows(M[n]) and M[n]["surface"]["over_r1_0.2_mm2"] <= r["surface"]["over_r1_0.2_mm2"]]
    fastest = min(as_clean, key=lambda n: front(M[n]))
    assert fastest == "c_r1only", fastest
    assert r["surface"]["over_model_0.5_mm2"] < a["surface"]["over_model_0.5_mm2"]
    assert r["surface"]["over_r1_0.2_mm2"] < a["surface"]["over_r1_0.2_mm2"]
    assert r["ops"]["45"]["vendor_row_id"] == "spetool-tapered-hardwood-parallel-2000-2f"
    assert r["ops"]["45"]["chip_max"] <= r["ops"]["45"]["chip_bound"]
    # 4. The contact height peak is above the row in every variant of batches a-d. Not a ladder claim: a
    #    middle tier after a bigger bit stays under its row (f_r3c_r2_r1, i_r3c_*, i_r2_r15_r1, k_r2_r15_r1, k3_r3_r* op 45).
    abcd = [v for n, v in M.items() if n[0] in "abcd"]
    assert all(v["ops"][k]["contact_height_mm"] > v["ops"][k]["vendor_row_mm"] for v in abcd for k in tier_ops(v))
    # Only a middle tier (not the first, not the last) of a ladder of 3 or more tiers sits under its row.
    under = [(n, k) for n, v in M.items() for k in tier_ops(v) if v["ops"][k]["contact_height_mm"] <= v["ops"][k]["vendor_row_mm"]]
    assert under and all(len(tier_ops(M[n])) >= 3 and k not in (tier_ops(M[n])[0], tier_ops(M[n])[-1]) for n, k in under), under
    # 5. The runner-up: faster than now, the same surface as now, and the fastest two-tier [R3, R1] at 3 mm or less.
    u = M["d_t0md3_f1680"]
    assert u["surface"] == a["surface"] and front(u) < front(a)
    assert a["ops"]["44"]["vendor_row_id"] == "amana-ball-hardwood-scallop-6000-2f"
    assert abs(u["ops"]["44"]["chip_max"] - 0.04) < 1e-9          # the top of the row chip band
    # 6. Findings: the rough and the rest op do not help; the dials change tier 1 by less than 2 min.
    assert front(M["b_d2"]) > front(a) and front(M["b_r6d2"]) > front(M["a_t0off"])
    assert tier_bites(M["b_d2"])[0] >= 0.8 and tier_bites(M["b_r6d2"])[0] > 0.8
    base_t1 = mins(M["a_t0off"]["ops"]["45"]["runtime_s"])
    assert all(abs(mins(M[n]["ops"]["45"]["runtime_s"]) - base_t1) < 2.0 for n in ("c_ov05", "c_ov10", "c_cell02"))
    assert min(("a_t0off", "c_ov05", "c_ov10", "c_cell02"), key=lambda n: M[n]["surface"]["over_model_0.5_mm2"]) == "c_ov05"
    assert M["c_t0sc10"]["surface"]["over_model_0.2_mm2"] > a["surface"]["over_model_0.2_mm2"]
    assert M["c_t0sc10"]["surface"]["over_r1_0.2_mm2"] > a["surface"]["over_r1_0.2_mm2"]
    for n in ("d_r2_r1", "d_r15_r1"):
        assert not in_rows(M[n]) and M[n]["surface"]["over_model_0.2_mm2"] > a["surface"]["over_model_0.2_mm2"]
    assert front(M["d_r2_r1"]) > front(r) and front(M["d_r15_r1"]) < front(r)
    assert tier_bites(M["d_r1only_off"])[0] > M["d_r1only_off"]["ops"]["45"]["vendor_row_mm"]
    # The base safety line (op 20) is the same in every variant that keeps the base rough;
    # every variant has one safety line, on op 20.
    # Batches a-h ran a binary from before 29f1ddeff (the 18 mm core entry): TP20 pushes its centre into
    # wood 9 times. Batches i, j and k run da4ed5efd: no safety line at all (the fix, on the real job).
    old_bin = {n: v for n, v in M.items() if n[0] not in "ijkmn"}
    assert all(v["safety_lines"] == a["safety_lines"] for n, v in old_bin.items() if not n.startswith(("b_d2", "b_d3")))
    assert all(len(v["safety_lines"]) == 1 and v["safety_lines"][0].startswith("TP20 ") for v in old_bin.values())
    assert all(v["safety_lines"] == [] for n, v in M.items() if n[0] in "ijkmn")
    # 7. Most of the extra time of tier 0 "auto" is links: the rapid distance grows by more than 10 times.
    assert a["ops"]["44"]["rapid_distance_mm"] > 10 * M["a_t0off"]["ops"]["44"]["rapid_distance_mm"]


def r05_text() -> str:
    if "d_r3_r1_r05" not in M:
        return ("The run [R3, R1, R0.5] at a 0.1 mm cell did not give a result in the time box "
                "(see \"Defects and traps\" 4). Its cost is not measured.")
    f = fields("d_r3_r1_r05")
    v = M["d_r3_r1_r05"]
    t = tier_ops(v)
    assert v["surface"]["cell_mm"] == 0.1 and not in_rows(v) and front(v) > front(M["c_r1only"])
    return (f"The run [R3, R1, R0.5] (`d_r3_r1_r05`, 0.1 mm cell, needs a bit you may not own) takes "
            f"{mins(v['ops'][t[2]]['runtime_s']):.1f} min for the R0.5 tier (bite peak {tier_bites(v)[2]:.2f} mm, "
            f"vendor row `{v['ops'][t[2]]['vendor_row_id']}`, {v['ops'][t[2]]['vendor_row_mm']:.1f} mm). The front "
            f"total is {f['front']} min. It leaves {f['u05']} mm² over 0.5 mm and {f['u02']} mm² over 0.2 mm. "
            f"Its deviation grid has a 0.1 mm cell, the other rows 0.2 mm: compare the areas with care.")


def render() -> str:
    md = (HERE / "RESULTS.template.md").read_text()
    a, off = M["a_base"], M["a_t0off"]
    s = a["surface"]
    special = {
        "relief": f"{s['relief_mm2']:.0f}",
        "r1.extra": f"{finish(M['c_r1only']) - finish(M['d_r1only_off']):.1f}",
        "t0.extra": f"{mins(a['ops']['44']['runtime_s'] - off['ops']['44']['runtime_s']):.1f}",
        "safety.moves": re.search(r"and (\d+) move\(s\) push the centre", a["safety_lines"][0])[1],
        "safety.worst": re.search(r"([\d.]+) mm of wood over the tip", a["safety_lines"][0])[1],
        "maxuncut.min": f"{min(v['surface']['max_over_model_mm'] for v in M.values()):.2f}",
        "r1.unreach": f"{s['r1_unreachable_0.2_mm2']:.0f}", "r05.unreach": f"{s['r05_unreachable_0.2_mm2']:.0f}",
    }

    def sub(m: re.Match) -> str:
        key = m.group(1)
        if key in special:
            return special[key]
        name, field = key.rsplit(".", 1)
        return fields(name)[field]

    md = re.sub(r"\{([a-z0-9_.]+)\}", sub, md)
    return md.replace("TABLE", table()).replace("R05_RESULT", r05_text())


if __name__ == "__main__":
    asserts()
    out = render()
    path = HERE / "RESULTS.md"
    if "--check" in sys.argv:
        ok = path.read_text() == out
        print("ALL ASSERTED" if ok else "RESULTS.md differs from the render")
        sys.exit(0 if ok else 1)
    path.write_text(out)
    print("ALL ASSERTED")
