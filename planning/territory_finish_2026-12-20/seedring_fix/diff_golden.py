#!/usr/bin/env python3
"""G-SEEDRING: the golden diff proof of the scallop arms that the seed-ring
sample bound moves.

Claims, for each arm named on the command line:

1. The arm has more moves after the fix than before.
2. Each FinishingCut target of the after path that is not a FinishingCut
   target of the before path (XY within 1e-3 mm) lies on the seed ring: on
   an edge of the rectangle given for the arm (within 1e-3 mm).
3. The surface check (lead ruling 2026-12-20): at each NEW fed target of
   the after path (a target with no before target of any intent within
   1e-3 mm in XY), the tool tip is not below the drop-cutter tip height of
   the arm's own mesh and tool at that XY by more than 1e-3 mm
   (`SURFACE_TOL_MM`).

Information only (no claim): the "never lower" reading. At each sample
(every 0.05 mm) of an after FinishingCut move that lies on a before
FinishingCut move (XY distance at most 1e-3 mm), the script prints the worst
depth of the after Z under the before Z of that move at the same XY. An old
chord can sit above the surface, so a lower after Z is not a defect.

Inputs:
- the move dumps of `every_op_keeps_its_toolpath_g_opgolden` with
  `RS_CAM_OPGOLDEN_DUMP_GCODE=<dir>` (`<dir>/<op>__<arm>.moves.tsv`), once
  with the seed flatten call removed (before) and once with the fix (after);
- SURFACE_DIR: `<op>__<arm>.surface.tsv` of the temporary instrument
  `surface_instrument.rs` of this folder (copy it to
  `crates/rs_cam_core/tests/tmp_seedring_golden_surface_check.rs`, run it
  with `SEEDRING_SURFACE_DIR=<dir>`, delete it) on the fixed tree
  (`idx x y z drop_z fed`, one row per move of the after path; `drop_z` is
  `point_drop_cutter` on the cap mesh with the registry Scallop tool).

Usage:
  diff_golden.py BEFORE_DIR AFTER_DIR SURFACE_DIR ARM=X0,Y0,X1,Y1 ..
  diff_golden.py BEFORE_DIR AFTER_DIR SURFACE_DIR ARM=surface ..

`ARM=surface` (G-SEEDEDGE, for the unified finish arms) checks claim 3
only: those arms have band regions with holes, not one rectangle, and a
rest arm can lose moves.

Exit 0 when every claim holds; an AssertionError names the first break.
"""

import ast
import math
import pathlib
import sys

SAMPLE_MM = 0.05
NEAR_MM = 1e-3
SURFACE_TOL_MM = 1e-3
INDEX_MATCH_MM = 1e-5
ON_EPS_MM = 1e-3


def read_moves(path):
    moves = []
    for line in path.read_text().splitlines()[1:]:
        f = line.split("\t")
        moves.append((ast.literal_eval(f[1]), f[2].split("(")[0].split(" ")[0].split("{")[0], f[4]))
    return moves


def finishing_segments(moves):
    segs = []
    for prev, cur in zip(moves, moves[1:]):
        if cur[2] == "FinishingCut" and cur[1] != "Rapid":
            segs.append((prev[0], cur[0]))
    return segs


def samples(segs):
    out = []
    for a, b in segs:
        n = max(1, math.ceil(math.dist(a[:2], b[:2]) / SAMPLE_MM))
        for k in range(n + 1):
            t = k / n
            out.append(tuple(a[i] + (b[i] - a[i]) * t for i in range(3)))
    return out


def bins(points, cell):
    grid = {}
    for p in points:
        grid.setdefault((math.floor(p[0] / cell), math.floor(p[1] / cell)), []).append(p)
    return grid


def nearest(grid, cell, p, radius):
    cx, cy = math.floor(p[0] / cell), math.floor(p[1] / cell)
    best = None
    for dx in (-1, 0, 1):
        for dy in (-1, 0, 1):
            for q in grid.get((cx + dx, cy + dy), ()):
                d = math.hypot(q[0] - p[0], q[1] - p[1])
                if d <= radius and (best is None or d < best[0]):
                    best = (d, q)
    return best


def z_on_segment(seg, p):
    """Z of `seg` at the XY of `p`, or None when `p` is off `seg` in XY."""
    a, b = seg
    dx, dy = b[0] - a[0], b[1] - a[1]
    ll = dx * dx + dy * dy
    if ll == 0.0:
        return None
    t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / ll
    if t < 0.0 or t > 1.0:
        return None
    if math.hypot(a[0] + dx * t - p[0], a[1] + dy * t - p[1]) > NEAR_MM:
        return None
    return a[2] + (b[2] - a[2]) * t


def on_rect(p, r):
    x0, y0, x1, y1 = r
    on_x = abs(p[0] - x0) < ON_EPS_MM or abs(p[0] - x1) < ON_EPS_MM
    on_y = abs(p[1] - y0) < ON_EPS_MM or abs(p[1] - y1) < ON_EPS_MM
    in_x = x0 - ON_EPS_MM <= p[0] <= x1 + ON_EPS_MM
    in_y = y0 - ON_EPS_MM <= p[1] <= y1 + ON_EPS_MM
    return (on_x and in_y) or (on_y and in_x)


def read_surface(path):
    rows = []
    for line in path.read_text().splitlines()[1:]:
        f = line.split("\t")
        rows.append((float(f[1]), float(f[2]), float(f[3]), float(f[4]), f[5] == "1"))
    return rows


def check(before_dir, after_dir, surface_dir, arm, rect):
    mb = read_moves(before_dir / f"{arm}.moves.tsv")
    ma = read_moves(after_dir / f"{arm}.moves.tsv")
    if rect is None:
        new_points = []
    else:
        assert len(ma) > len(mb), f"{arm}: move count {len(mb)} -> {len(ma)} is not more"

        before_targets = bins([m[0] for m in mb if m[2] == "FinishingCut"], 0.01)
        new_points = [
            m[0]
            for m in ma
            if m[2] == "FinishingCut" and nearest(before_targets, 0.01, m[0], ON_EPS_MM) is None
        ]
        off = [p for p in new_points if not on_rect(p, rect)]
        assert not off, f"{arm}: {len(off)} new FinishingCut targets off the seed ring, first {off[0]}"

    surface = read_surface(surface_dir / f"{arm}.surface.tsv")
    assert len(surface) == len(ma), f"{arm}: surface rows {len(surface)} != moves {len(ma)}"
    all_before = bins([m[0] for m in mb], 0.01)
    checked = 0
    worst_under = -math.inf
    worst_under_at = None
    for m, row in zip(ma, surface):
        assert math.hypot(m[0][0] - row[0], m[0][1] - row[1]) < INDEX_MATCH_MM, (
            f"{arm}: surface row {row} does not match move {m}"
        )
        if not row[4] or nearest(all_before, 0.01, m[0], ON_EPS_MM) is not None:
            continue
        assert math.isfinite(row[3]), f"{arm}: new fed target {m[0]} is off the mesh"
        checked += 1
        under = row[3] - row[2]
        if under > worst_under:
            worst_under, worst_under_at = under, m[0]
    assert checked > 0, f"{arm}: no new fed target"
    assert worst_under <= SURFACE_TOL_MM, (
        f"{arm}: new target {worst_under_at} is {worst_under:.4f} mm under the drop-cutter tip"
    )

    segs_b = finishing_segments(mb)
    seg_index = {}
    for k, (a, b) in enumerate(segs_b):
        for q in samples([(a, b)]):
            seg_index.setdefault((math.floor(q[0] / SAMPLE_MM), math.floor(q[1] / SAMPLE_MM)), set()).add(k)
    compared = 0
    worst = 0.0
    worst_at = None
    for p in samples(finishing_segments(ma)):
        cx, cy = math.floor(p[0] / SAMPLE_MM), math.floor(p[1] / SAMPLE_MM)
        cands = set()
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                cands |= seg_index.get((cx + dx, cy + dy), set())
        for k in cands:
            z = z_on_segment(segs_b[k], p)
            if z is None:
                continue
            compared += 1
            drop = z - p[2]
            if drop > worst:
                worst, worst_at = drop, p
    assert compared > 0, f"{arm}: no after sample has a before sample near it"
    print(
        f"{arm}: moves {len(mb)} -> {len(ma)}; {len(new_points)} new FinishingCut targets, "
        f"on the seed ring: {rect if rect else 'not checked'}; surface: {checked} new fed targets, worst "
        f"{worst_under:+.4f} mm under the drop-cutter tip (limit {SURFACE_TOL_MM}) at "
        f"{worst_under_at}; info only, never lower: {compared} samples, worst "
        f"{worst:.4f} mm under before at {worst_at}"
    )


def main():
    before_dir, after_dir, surface_dir = (pathlib.Path(a) for a in sys.argv[1:4])
    for spec in sys.argv[4:]:
        arm, rect = spec.split("=")
        rect = None if rect == "surface" else tuple(float(v) for v in rect.split(","))
        check(before_dir, after_dir, surface_dir, arm, rect)


if __name__ == "__main__":
    main()
