#!/usr/bin/env python3
"""Entry feeds in the plan, Stage 5: the golden diff proof.

Stage 5 (option A) makes the link planner cost a leg of the plunge class at
the op plunge rate. A hop that then costs more than a retract becomes a
retract, so an arm can move (a hop/retract choice).

For each arm, the script compares the move dump before the stage with the
move dump after it. An arm is MOVED when its `.moves.tsv` differs. For
each moved arm it:

1. prints the hop and the retract counts before and after. A retract is a
   `Rapid` move with intent `Retract`. A hop is a maximal run of fed
   (not `Rapid`) moves with intent `Linking`.
2. asserts the surface check of
   `planning/territory_finish_2026-12-20/seedring_fix/diff_golden.py`
   (claim 3, reused): at each NEW fed target of the after path (no before
   target of any intent within 1e-3 mm in XYZ), the tool tip is not below
   the drop-cutter tip height of the arm's mesh and tool at that XY by more
   than 1e-3 mm. The drop heights come from SURFACE_DIR
   (`<op>__<arm>.surface.tsv`, `idx x y z drop_z fed`, one row per move of
   the after path), made by the temporary instrument
   `seedring_fix/surface_instrument.rs` adapted to the moved arms.

An arm that did not move needs no surface file. When no arm moved, the
script prints "0 arms moved" and exits 0.

Inputs: the move dumps of `every_op_keeps_its_toolpath_g_opgolden` with
`RS_CAM_OPGOLDEN_DUMP_GCODE=<dir>`, once before and once after the stage.

Usage:
  diff_golden.py BEFORE_DIR AFTER_DIR [SURFACE_DIR]

Exit 0 when every claim holds; an AssertionError names the first break.
"""

import ast
import math
import pathlib
import sys

NEAR_MM = 1e-3
SURFACE_TOL_MM = 1e-3
INDEX_MATCH_MM = 1e-5


def read_moves(path):
    """(target, move type, intent) of each move. Line 0 is the rule line."""
    moves = []
    for line in path.read_text().splitlines()[1:]:
        f = line.split("\t")
        kind = f[2].split("(")[0].split(" ")[0].split("{")[0]
        moves.append((ast.literal_eval(f[1]), kind, f[4]))
    return moves


def counts(moves):
    retracts = sum(1 for m in moves if m[1] == "Rapid" and m[2] == "Retract")
    hops = 0
    in_hop = False
    for m in moves:
        linking = m[1] != "Rapid" and m[2] == "Linking"
        if linking and not in_hop:
            hops += 1
        in_hop = linking
    return hops, retracts


def bins(points, cell):
    grid = {}
    for p in points:
        grid.setdefault((math.floor(p[0] / cell), math.floor(p[1] / cell)), []).append(p)
    return grid


def has_near(grid, cell, p, radius):
    cx, cy = math.floor(p[0] / cell), math.floor(p[1] / cell)
    for dx in (-1, 0, 1):
        for dy in (-1, 0, 1):
            for q in grid.get((cx + dx, cy + dy), ()):
                if math.dist(q, p) <= radius:
                    return True
    return False


def read_surface(path):
    rows = []
    for line in path.read_text().splitlines()[1:]:
        f = line.split("\t")
        rows.append((float(f[1]), float(f[2]), float(f[3]), float(f[4]), f[5] == "1"))
    return rows


def surface_check(arm, mb, ma, surface_dir):
    assert surface_dir is not None, f"{arm}: moved, but no SURFACE_DIR is given"
    surface = read_surface(surface_dir / f"{arm}.surface.tsv")
    assert len(surface) == len(ma), f"{arm}: surface rows {len(surface)} != moves {len(ma)}"
    before = bins([m[0] for m in mb], 0.01)
    checked = 0
    worst, worst_at = -math.inf, None
    for m, row in zip(ma, surface):
        assert math.hypot(m[0][0] - row[0], m[0][1] - row[1]) < INDEX_MATCH_MM, (
            f"{arm}: surface row {row} does not match move {m}"
        )
        if not row[4] or has_near(before, 0.01, m[0], NEAR_MM):
            continue
        assert math.isfinite(row[3]), f"{arm}: new fed target {m[0]} is off the mesh"
        checked += 1
        under = row[3] - row[2]
        if under > worst:
            worst, worst_at = under, m[0]
    assert worst <= SURFACE_TOL_MM, (
        f"{arm}: new target {worst_at} is {worst:.4f} mm under the drop-cutter tip"
    )
    return checked, worst


def main():
    before_dir, after_dir = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    surface_dir = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else None
    names_b = sorted(p.name for p in before_dir.glob("*.moves.tsv"))
    names_a = sorted(p.name for p in after_dir.glob("*.moves.tsv"))
    assert names_b == names_a, "the arm sets differ"
    assert names_b, "no move dump found"
    moved = 0
    for name in names_b:
        b, a = before_dir / name, after_dir / name
        if b.read_bytes() == a.read_bytes():
            continue
        moved += 1
        arm = name.removesuffix(".moves.tsv")
        mb, ma = read_moves(b), read_moves(a)
        (hb, rb), (ha, ra) = counts(mb), counts(ma)
        checked, worst = surface_check(arm, mb, ma, surface_dir)
        print(
            f"{arm}: moves {len(mb)} -> {len(ma)}; hops {hb} -> {ha}; retracts {rb} -> {ra}; "
            f"surface: {checked} new fed targets, worst {worst:+.4f} mm under the "
            f"drop-cutter tip (limit {SURFACE_TOL_MM})"
        )
    print(f"{len(names_b)} arms compared; {moved} arms moved")


if __name__ == "__main__":
    main()
