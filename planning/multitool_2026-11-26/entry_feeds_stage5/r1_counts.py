#!/usr/bin/env python3
"""Entry feeds in the plan, Stage 5: the R1 minutes and retract counts.

Reads two runs of `rs_cam_cli project` (R1, setup "3 Front", cap-only),
before and after the stage. Each run directory holds `summary.json` and the
program `r1.nc` (`--emit-gcode`). For each toolpath it prints the runtime in
minutes (`per_toolpath[].runtime_s`) and the retract count of its program
section. A retract is a G0 move that raises Z. A program section starts at
the comment line that is the toolpath name (round brackets of the name
become square brackets in G-code) and ends at the next section.

It asserts that op 45 is at most 2 % slower after the stage (the stop rule
of the lead brief).

Usage:
  r1_counts.py BEFORE_DIR AFTER_DIR
"""

import json
import pathlib
import re
import sys

WORD = re.compile(r"([XYZF])(-?[0-9]+(?:\.[0-9]*)?)")
OP45_LIMIT = 1.02


def retracts(nc_path, names):
    """Retract count per toolpath name, read from the program."""
    heads = {f"({n.replace('(', '[').replace(')', ']')})": n for n in names}
    counts = {n: 0 for n in names}
    current = None
    z = None
    for line in pathlib.Path(nc_path).read_text().splitlines():
        if line in heads:
            current = heads[line]
            continue
        if not line.startswith("G0"):
            if line.startswith("G1") or line.startswith("G2") or line.startswith("G3"):
                for k, v in WORD.findall(line):
                    if k == "Z":
                        z = float(v)
            continue
        new_z = z
        for k, v in WORD.findall(line):
            if k == "Z":
                new_z = float(v)
        if current is not None and z is not None and new_z is not None and new_z > z + 1e-9:
            counts[current] += 1
        z = new_z
    return counts


def run(path):
    path = pathlib.Path(path)
    with open(path / "summary.json") as f:
        summary = json.load(f)
    rows = {t["id"]: (t["name"], t.get("runtime_s")) for t in summary["per_toolpath"]}
    names = [n for n, _ in rows.values()]
    return rows, retracts(path / "r1.nc", names), summary["total_runtime_s"]


def main():
    (rb, cb, tb), (ra, ca, ta) = run(sys.argv[1]), run(sys.argv[2])
    assert rb.keys() == ra.keys(), "the toolpath sets differ"
    print("| toolpath | before min | after min | delta min | before retracts | after retracts |")
    print("|---|---|---|---|---|---|")
    for tid, (name, sb) in rb.items():
        sa = ra[tid][1]
        print(
            f"| {tid} {name} | {sb / 60:.2f} | {sa / 60:.2f} | {(sa - sb) / 60:+.2f} "
            f"| {cb[name]} | {ca[name]} |"
        )
    print(f"| **total_runtime_s** | {tb / 60:.2f} | {ta / 60:.2f} | {(ta - tb) / 60:+.2f} | | |")
    b45, a45 = rb[45][1], ra[45][1]
    print(f"op 45: after / before = {a45 / b45:.4f} (limit {OP45_LIMIT})")
    assert a45 <= OP45_LIMIT * b45, f"op 45 is {100 * (a45 / b45 - 1):.2f} % slower"


if __name__ == "__main__":
    main()
