#!/usr/bin/env python3
"""G-SEEDEDGE (2026-12-20, lead ruling): where are the "lower than before"
points of the 5 `unified_finish` golden arms?

Usage: classify_lower.py BEFORE_DIR AFTER_DIR PROBE_DIR

- BEFORE_DIR: `RS_CAM_OPGOLDEN_DUMP_GCODE` dump of the tree with the
  half-open rule put back (`seed && false || region_ok(p)` in
  `finish/scallop/research.rs`). AFTER_DIR: the same dump of option A.
- PROBE_DIR: `unified_finish__<arm>.skipped_seed.tsv`, written by a
  temporary probe in `keep_point`: every seed point that option A keeps
  and that `RegionSet::contains` refuses (a formerly-skipped seed point).
  The header holds the move count of the probe run and the flat stepover
  `stepover_from_scallop_flat(tool radius, scallop_height)`.

A point is "lower than before" when a before FinishingCut segment passes
over its XY (within 1e-3 mm) at a Z more than LOWER_MM above it. The
script samples the after FinishingCut segments every 0.05 mm, as
`diff_golden.py` does, and also checks the move targets alone. Each lower
point is "at a skipped edge" when a formerly-skipped seed point is within
one stepover in XY, else "elsewhere".

Second count ("changed segments only"): the same test on the after
FinishingCut segments that are NOT in the before program (both end points
within 1e-3 mm of a before segment). A segment that is in both programs
can lie under ANOTHER segment that is also in both programs (two passes
that cross at one XY, or an arc that the chord test reads as a line); that
is no change.
"""
import math
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from diff_golden import bins, finishing_segments, read_moves, samples, z_on_segment, SAMPLE_MM  # noqa: E402

LOWER_MM = 0.01


def seg_index(segs):
    idx = {}
    for k, (a, b) in enumerate(segs):
        for q in samples([(a, b)]):
            idx.setdefault((math.floor(q[0] / SAMPLE_MM), math.floor(q[1] / SAMPLE_MM)), set()).add(k)
    return idx


def lower_by(p, segs_b, idx):
    cx, cy = math.floor(p[0] / SAMPLE_MM), math.floor(p[1] / SAMPLE_MM)
    worst = None
    for dx in (-1, 0, 1):
        for dy in (-1, 0, 1):
            for k in idx.get((cx + dx, cy + dy), ()):
                z = z_on_segment(segs_b[k], p)
                if z is not None and (worst is None or z - p[2] > worst):
                    worst = z - p[2]
    return worst


def main():
    before_dir, after_dir, probe_dir = (pathlib.Path(a) for a in sys.argv[1:4])
    total_elsewhere = 0
    for arm in ["claims", "claims_rest_clip", "fresh", "no_c2_no_hookup", "rest"]:
        name = f"unified_finish__{arm}"
        mb = read_moves(before_dir / f"{name}.moves.tsv")
        ma = read_moves(after_dir / f"{name}.moves.tsv")
        lines = (probe_dir / f"{name}.skipped_seed.tsv").read_text().splitlines()
        n_probe = int(lines[0].split("\t")[1])
        stepover = float(lines[1].split("\t")[1])
        assert n_probe == len(ma), f"{arm}: probe run {n_probe} moves, dump {len(ma)}"
        seeds = sorted({(round(float(x), 9), round(float(y), 9)) for x, y in (l.split("\t") for l in lines[2:])})
        assert seeds, f"{arm}: no formerly-skipped seed point"
        grid = bins([(x, y, 0.0) for x, y in seeds], stepover)

        def near_seed(p):
            cx, cy = math.floor(p[0] / stepover), math.floor(p[1] / stepover)
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    for q in grid.get((cx + dx, cy + dy), ()):
                        if math.hypot(q[0] - p[0], q[1] - p[1]) <= stepover:
                            return True
            return False

        segs_b = finishing_segments(mb)
        idx = seg_index(segs_b)
        segs_a = finishing_segments(ma)
        before_keys = {
            (tuple(round(v, 3) for v in a), tuple(round(v, 3) for v in b)) for a, b in segs_b
        }
        changed = [
            (a, b)
            for a, b in segs_a
            if (tuple(round(v, 3) for v in a), tuple(round(v, 3) for v in b)) not in before_keys
        ]
        c_near = c_else = 0
        for p in samples(changed):
            d = lower_by(p, segs_b, idx)
            if d is None or d <= LOWER_MM:
                continue
            if near_seed(p):
                c_near += 1
            else:
                c_else += 1
        # Samples of the after FinishingCut segments.
        s_near = s_else = 0
        worst_else = None
        for p in samples(segs_a):
            d = lower_by(p, segs_b, idx)
            if d is None or d <= LOWER_MM:
                continue
            if near_seed(p):
                s_near += 1
            else:
                s_else += 1
                if worst_else is None or d > worst_else[0]:
                    worst_else = (d, p)
        # Move targets alone (the end point of each FinishingCut segment).
        t_near = t_else = 0
        for _, b in segs_a:
            d = lower_by(b, segs_b, idx)
            if d is None or d <= LOWER_MM:
                continue
            if near_seed(b):
                t_near += 1
            else:
                t_else += 1
        total_elsewhere += s_else + t_else
        print(
            f"{arm}: moves {len(mb)} -> {len(ma)}; {len(seeds)} skipped seed points; "
            f"stepover {stepover:.4f} mm; lower > {LOWER_MM} mm: targets {t_near} at a skipped "
            f"edge, {t_else} elsewhere; samples {s_near} at a skipped edge, {s_else} elsewhere"
            + (f"; worst elsewhere {worst_else[0]:.4f} mm at {worst_else[1]}" if worst_else else "")
            + f"; changed segments only ({len(changed)} of {len(segs_a)}): samples {c_near} at a "
            f"skipped edge, {c_else} elsewhere"
        )
    print(f"TOTAL elsewhere (targets + samples): {total_elsewhere}")


if __name__ == "__main__":
    main()
