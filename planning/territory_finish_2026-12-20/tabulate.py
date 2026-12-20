"""Stage 1 tables and claims, from the JSON metrics only.

Usage:
  tabulate.py          print the tables
  tabulate.py --check  assert that STAGE1.md holds each table block unchanged, and assert each claim

Sources (each from the named script):
  metrics/t20.json, t20c.json, t18.json   extract_t.py (sweep extract.py on summary.json + deviations.bin)
  metrics/gcode_<batch>.json              analyse.py (op split in/out of the sea, border bands)
  metrics/sea_depth.json                  sea_depth.py
  metrics/gouge.json                      gouge_look.py
  metrics/logfacts.json                   logfacts.py
"""
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
M = HERE / "metrics"


def load(name: str) -> dict:
    f = M / name
    return json.loads(f.read_text()) if f.exists() else {}


BATCHES = [b for b in ("t20", "t20c", "t18") if (M / f"{b}.json").exists()]
EX = {b: load(f"{b}.json")["variants"] for b in BATCHES}
GC = {b: load(f"gcode_{b}.json") for b in BATCHES}
DEPTH = load("sea_depth.json")
GOUGE = load("gouge.json")
LOGF = load("logfacts.json")


def opmin(b: str, v: str, oid: int) -> float | None:
    o = EX[b][v]["ops"].get(str(oid))
    return round(o["runtime_s"] / 60, 1) if o else None


def front(b: str, v: str) -> float:
    return round(sum(o["runtime_s"] for o in EX[b][v]["ops"].values()) / 60, 1)


def insea(b: str, v: str, oid: int) -> tuple[float, float] | None:
    o = GC[b].get(v, {}).get("ops", {}).get(str(oid))
    return (o["runtime_min_in_sea_scaled"], round(o["runtime_min"] - o["runtime_min_in_sea_scaled"], 2)) if o else None


def bites(b: str, v: str) -> str:
    return " / ".join(f"{c['median_mm']:g} ({c['peak_mm']:g})" for c in EX[b][v]["crosses_standing"])


def f(x) -> str:
    return "-" if x is None else f"{x:g}"


def main_table() -> str:
    head = ("| batch | variant | front min | op 20 | op 44 | op 45 | op 45 in sea | >0.2 mm2 | >0.5 mm2 "
            "| gouge mm2 | collisions | bite median (peak) per tier |")
    rows = [head, "|" + "---|" * 12]
    for b in BATCHES:
        for v, r in EX[b].items():
            if r["status"] != "ok":
                rows.append(f"| {b} | {v} | {r['status']} |" + " |" * 9)
                continue
            s = r["surface"]
            i45 = insea(b, v, 45)
            rows.append(f"| {b} | {v} | {front(b, v):g} | {f(opmin(b, v, 20))} | {f(opmin(b, v, 44))} | {f(opmin(b, v, 45))} "
                        f"| {f(i45[0] if i45 else None)} | {s['over_model_0.2_mm2']:g} | {s['over_model_0.5_mm2']:g} "
                        f"| {s['gouge_0.05_mm2']:g} | {r['collision_count']}/{r['rapid_collision_count']} | {bites(b, v)} |")
    return "\n".join(rows)


def border_table() -> str:
    rows = ["| batch | variant | sea band 0-6 >0.2 | sea band >0.5 | sea band gouge | land band 0-6 >0.2 "
            "| mean uncut 0-1 mm inside the coast |", "|" + "---|" * 7]
    for b in BATCHES:
        for v, g in GC[b].items():
            bd = g.get("border")
            if not bd:
                continue
            prof = dict((p[0], p[1]) for p in bd["profile_mean_uncut_by_distance"])
            rows.append(f"| {b} | {v} | {bd['sea_band_0_6']['over_0.2_mm2']:g} | {bd['sea_band_0_6']['over_0.5_mm2']:g} "
                        f"| {bd['sea_band_0_6']['gouge_0.05_mm2']:g} | {bd['land_band_0_6']['over_0.2_mm2']:g} | {f(prof.get(0.5))} |")
    return "\n".join(rows)


def split_table() -> str:
    rows = ["| batch | variant | op | in sea min | out of sea min |", "|---|---|---|---|---|"]
    for b in BATCHES:
        for v in GC[b]:
            for oid in (20, 44, 45):
                s = insea(b, v, oid)
                if s:
                    rows.append(f"| {b} | {v} | {oid} | {s[0]:g} | {s[1]:g} |")
    return "\n".join(rows)


BLOCKS = {"main": main_table, "border": border_table, "split": split_table}


def claims() -> list[tuple[str, bool]]:
    """Each claim of STAGE1.md that is a number, as (text, holds)."""
    c = []
    t = EX["t20"]
    c.append(("the t20 control c_r1only is 244.1 +- 0.2 min (the sweep R1-alone, RESULTS.md)",
              abs(front("t20", "c_r1only") - 244.1) <= 0.2))
    c.append(("op 45 of the control spends 30-35 min in the sea (runtime scaled by feed time)",
              30 <= insea("t20", "c_r1only", 45)[0] <= 35))
    for v in ("T_sea_R2__R1all", "T_sea_R3__R1all"):
        c.append((f"{v} is slower than the control", front("t20", v) > front("t20", "c_r1only")))
        c.append((f"{v} has the surface of the control (>0.2 equal)",
                  t[v]["surface"]["over_model_0.2_mm2"] == t["c_r1only"]["surface"]["over_model_0.2_mm2"]))
    for v in ("T_sea_R2__R1rest_ov1", "T_sea_R2__R1rest_ovr", "T_sea_R3__R1rest_ov1", "T_sea_R3__R1rest_ovr"):
        d = front("t20", v) - front("t20", "c_r1only_iso")
        c.append((f"{v} is within 7 min of c_r1only_iso ({d:+.1f})", abs(d) <= 7))
        c.append((f"{v} is slower than c_r1only", front("t20", v) > front("t20", "c_r1only")))
    c.append(("iso_field costs the R1 more than 80 min on the whole board",
              opmin("t20", "c_r1only_iso", 45) - opmin("t20", "c_r1only", 45) > 80))
    for v in ("T_plan_R2_R1", "T_plan_R3_R1"):
        c.append((f"{v} is slower than the control by more than 100 min", front("t20", v) - front("t20", "c_r1only") > 100))
        c.append((f"{v} op 44 runs more feed time outside the sea than inside",
                  GC["t20"][v]["ops"]["44"]["feed_min_out_sea"] > GC["t20"][v]["ops"]["44"]["feed_min_in_sea"]))
    for v in ("T_sea_R2__R1all", "T_sea_R3__R1all"):
        g = GOUGE.get(v)
        c.append((f"{v}: op 44 gouges the north coast deeper than 0.5 mm", g is not None and g["min_uncut_mm"] < -0.5))
    c.append(("the sea is 10-12 mm of material after op 18 (p5..max)",
              10.0 <= DEPTH["sea_depth_p5_p50_p95_max"][0] and DEPTH["sea_depth_p5_p50_p95_max"][3] < 12.0))
    c.append(("the land holds twice the sea volume, or more", DEPTH["land_volume_cm3"] >= 2 * DEPTH["sea_volume_cm3"]))
    lf = LOGF.get("t20b", {})
    c.append(("the split R1 region ov1 refuses at the ring limit",
              any("ring limit" in x for x in lf.get("T_sea_R2__R1split_ov1", {}).get("failures", []))))
    c.append(("the split R1 region ovr logs more than 20000 cavalier panics",
              lf.get("T_sea_R2__R1split_ovr", {}).get("cavalier_panics", 0) > 20000))
    # The upper bound of the H1 saving: the R1 time in the sea that a big bit can take over.
    r1_sea = insea("t20", "c_r1only", 45)[0]
    for big in ("R2", "R3"):
        c.append((f"the R1 sea time of the control less op 44 {big} is under 11 min",
                  r1_sea - opmin("t20", f"T_sea_{big}__R1all", 44) < 11))
    # The dense sea loop and the max-depth dressup do not change the gouge.
    for big in ("R2", "R3"):
        a, d = EX["t20"][f"T_sea_{big}__R1all"]["surface"], EX["t20c"][f"T_sea_{big}__R1all_dense"]["surface"]
        c.append((f"{big}: the dense sea loop leaves the gouge unchanged", a["gouge_0.05_mm2"] == d["gouge_0.05_mm2"]))
    c.append(("R3: op 44 max depth off leaves the gouge unchanged",
              EX["t18"]["T_sea_R3__R1all_md44off_k18"]["surface"]["gouge_0.05_mm2"]
              == EX["t20"]["T_sea_R3__R1all"]["surface"]["gouge_0.05_mm2"]))
    gd = load("gouge_drop.json")
    c.append(("the ball drop on the STL puts the north-coast feed more than 1.4 mm under the tip Z",
              gd.get("max_tip_minus_feed_mm", 0) > 1.4))
    # The roughing axis (keep-through 18).
    c.append(("the k18 control equals the k20 control", front("t18", "c_r1only_k18") == front("t20", "c_r1only")))
    c.append(("op 20 with the sea as a hole has no feed in the sea",
              GC["t18"]["R_seaoff_R2__R1rest_ov1"]["ops"]["20"]["feed_min_in_sea"] == 0))
    op20_sea = insea("t18", "c_r1only_k18", 20)[0]
    for big in ("R2", "R3"):
        seaoff = f"R_seaoff_{big}__R1rest_ov1"
        kept = f"T_sea_{big}__R1rest_ov1_k18"
        c.append((f"{seaoff}: op 44 takes longer than op 20 in the sea plus the sea finish of {kept}",
                  opmin("t18", seaoff, 44) > op20_sea + opmin("t18", kept, 44)))
        c.append((f"{seaoff}: op 45 is more than 30 min slower than in {kept}",
                  opmin("t18", seaoff, 45) - opmin("t18", kept, 45) > 30))
        c.append((f"{seaoff} is slower than {kept}", front("t18", seaoff) > front("t18", kept)))
        off = f"R_seaoff_{big}_off__R1rest_ov1"
        c.append((f"{off}: the big bit bites past 10 mm with max depth off",
                  max(x["peak_mm"] for x in EX["t18"][off]["crosses_standing"]) > 10))
    return c


def main() -> None:
    tables = {k: fn() for k, fn in BLOCKS.items()}
    cl = claims()
    if "--check" not in sys.argv:
        for k, s in tables.items():
            print(f"<!-- table:{k} -->\n{s}\n<!-- /table:{k} -->\n")
        for text, ok in cl:
            print("OK  " if ok else "FAIL", text)
        return
    md = (HERE / "STAGE1.md").read_text()
    bad = 0
    for k, s in tables.items():
        a, z = f"<!-- table:{k} -->\n", f"\n<!-- /table:{k} -->"
        i, j = md.find(a), md.find(z)
        got = md[i + len(a): j] if i >= 0 and j > i else None
        if got != s:
            print(f"FAIL table {k}: STAGE1.md does not hold the generated block"); bad += 1
    for text, ok in cl:
        if not ok:
            print("FAIL claim:", text); bad += 1
    print(f"{len(tables)} tables, {len(cl)} claims, {bad} failures")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
