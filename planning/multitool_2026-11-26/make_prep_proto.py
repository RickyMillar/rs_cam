"""Finish preparation, step 0 (ROADMAP section 4 P1.4): prototype job files, by job edits only.

Base: the review job. Each variant puts three copies of the R1 tier (op 45) between the big ball
(op 44) and the R1 tier, with stock_to_leave 1.5, 1.0 and 0.5 mm (deepest first). Same tool, so
no tool change.

  prep_a   Each copy keeps the boundary of the R1 tier (the planner tier-1 regions). The air-cut
           filter of the dressup pipeline confines each copy: an op from remaining stock drops its
           fed moves in air. The bridge over a dropped run is a retract to the safe plane.
  prep_b   Level 1 as in prep_a, with rest analysis on (threshold 1.0 mm). Level 2 takes the
           boundary "rest regions of level 1"; its rest analysis is on (threshold 0.5 mm).
           Level 3 takes the boundary "rest regions of level 2". The region clip and the shared
           link kernel confine and link level 2 and level 3.

`rest_analysis` on a toolpath does NOT confine that toolpath. It publishes regions (the stock
before the toolpath stands more than `min_valley_depth` over the surface its own tool reaches),
and another toolpath reads them through the boundary source `derived_rest_regions`.

Use: make_prep_proto.py <output dir>
"""
import pathlib, sys
import mkvariant as mk

REVIEW = pathlib.Path(__file__).resolve().parent.parent / 'rivmap_block_job' / 'nz_wanaka_21_front_planner_review.toml'
R1_TIER, BIG_BALL = 45, 44
LEVELS = ((46, 1.5), (47, 1.0), (48, 0.5))      # op id (`variants` wants the next free ids), stock to leave (mm), deepest first
REST_CELL_MM = 0.4                               # the planner's cell (the tier map of the R1 tier)


def strip_section(job, op_id, prefix):
    """Remove every section of op `op_id` whose table name starts with `prefix`."""
    s, e = job._op_block(op_id)
    keep, skip = [], False
    for line in job.lines[s:e]:
        if line.startswith('['):
            skip = line.lstrip('[').startswith(prefix)
        if not skip:
            keep.append(line)
    job.lines[s:e] = keep


def rest_analysis(threshold_mm):
    return ('[setups.toolpaths.rest_analysis]\nenabled = true\n'
            f'cell_mm = {REST_CELL_MM}\nmin_valley_depth = {threshold_mm}\nregion_margin_mm = 0.5\n')


def derived_boundary(source_id):
    return ('[setups.toolpaths.boundary]\nenabled = true\ncontainment = "center"\noffset = 0.0\n\n'
            f'[setups.toolpaths.boundary.source.derived_rest_regions]\nsource_toolpath_id = {source_id}\n')


def build(kind):
    job = mk.Job(base=REVIEW)
    after = BIG_BALL
    for n, (op_id, leave) in enumerate(LEVELS):
        boundary = tail = None
        if kind == 'prep_b':
            if n > 0:
                boundary = derived_boundary(LEVELS[n - 1][0])
            if n + 1 < len(LEVELS):
                tail = rest_analysis(LEVELS[n + 1][1])     # the next level cuts where stock stands over its leave
        job.clone_op(R1_TIER, op_id, f'Finish prep R1, leave {leave} mm', after_id=after,
                     params={'stock_to_leave': leave}, boundary=boundary, tail=tail)
        strip_section(job, op_id, 'setups.toolpaths.planner_origin')
        after = op_id
    return job


if __name__ == '__main__':
    out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
    mk.Job(base=REVIEW).write(out / 'base.toml')
    for kind in ('prep_a', 'prep_b'):
        build(kind).write(out / f'{kind}.toml')
        print('wrote', out / f'{kind}.toml')
