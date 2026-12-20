#!/usr/bin/env python3
"""Entry feeds in the plan, Stage 2: the R1 minutes table.

Reads four `summary.json` files of `rs_cam_cli project` (R1, setup
"3 Front": before and after, modulation cap_only and off) and prints the
total runtime and the runtime of each toolpath whose time moved, in
minutes. `per_toolpath[].runtime_s` is the closing simulation time
(`session::cycle_time::toolpath_cycle_time`).

Usage:
  r1_minutes.py BEFORE_CAP AFTER_CAP BEFORE_OFF AFTER_OFF
"""

import json
import sys


def runtimes(path):
    with open(path) as f:
        summary = json.load(f)
    rows = {}
    for tp in summary["per_toolpath"]:
        rows[f"{tp['id']} {tp['name']}"] = (tp.get("runtime_s"), tp.get("move_count"))
    return rows, summary.get("total_runtime_s")


def table(label, before, after):
    (b, sb), (a, sa) = runtimes(before), runtimes(after)
    assert b.keys() == a.keys(), f"{label}: the toolpath sets differ"
    for key in b:
        assert b[key][1] == a[key][1], f"{label} {key}: move count {b[key][1]} -> {a[key][1]}"
    b = {k: v[0] for k, v in b.items()}
    a = {k: v[0] for k, v in a.items()}
    tb = sum(v for v in b.values() if v is not None)
    ta = sum(v for v in a.values() if v is not None)
    print(f"## {label}")
    print("| toolpath | before min | after min | delta min |")
    print("|---|---|---|---|")
    for key in b:
        vb, va = b[key], a[key]
        if vb is None or va is None:
            if vb != va:
                print(f"| {key} | {vb} | {va} | - |")
            continue
        if abs(va - vb) >= 0.005 * 60:
            print(f"| {key} | {vb / 60:.2f} | {va / 60:.2f} | {(va - vb) / 60:+.2f} |")
    print(f"| **sum of toolpaths** | {tb / 60:.2f} | {ta / 60:.2f} | {(ta - tb) / 60:+.2f} |")
    print(f"| **total_runtime_s** | {sb / 60:.2f} | {sa / 60:.2f} | {(sa - sb) / 60:+.2f} |")
    print("(move counts of every toolpath equal before and after)")
    print()


def main():
    bc, ac, bo, ao = sys.argv[1:5]
    table("cap_only", bc, ac)
    table("off", bo, ao)


if __name__ == "__main__":
    main()
