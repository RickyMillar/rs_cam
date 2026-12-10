# GEN_PUSHCUTTER report (steps 0 to 3)

Status: **STOPPED at step 3.** The step 3 G-code is not byte-equal to step 2.
The design premise "only the loop start differs" is false: the loop
DIRECTION also differs. Steps 0, 1 and 2 are green. The lead decides.

Base: HEAD 35c7d7293. Scratch evidence: `~/.cache/rs_cam_simperf/pcw/`
(`step0/`, `step2/`, `step3/`, `order_only.py`, `orig/` = the HEAD copies of
the 4 edited files).

## 1. Files and line ranges (the tree as it is now)

- `crates/rs_cam_core/src/ops/waterline.rs`
  - 318 `log_push_work` (step 0 debug counter, target `rs_cam_core::ops::waterline`).
  - 368 `GridScope { Whole (default), AroundBoundary }`; 384 `run_order_key`.
  - `RunFilter::grid` (new field). `waterline_toolpath_at_levels` sets
    `AroundBoundary` when `boundary_regions` is `Some`.
  - 640 `waterline_level_rings`: the `around` flag; the step 3 window
    (`NodeWindow::around`); `runs.sort_by(run_order_key)` when `around`.
  - 1320 `FiberGrid`; 1382 `NodeWindow`; 1486 `waterline_contours_with_cancel`
    (new `window` parameter; whole branch and windowed branch).
  - Tests: 1754 `pedestal_mesh`, 1821 `a_sorted_level_keeps_its_run_set`,
    1947 `a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow`.
- `crates/rs_cam_core/src/surface/pushcutter.rs`: 173 `ReadRect`; 194
  `FiberWindow::of(.., read)`; 152 `fiber_query_candidates_in`; 246
  `push_cutter_fiber_in`; 321 `batch_push_cutter_with_cancel(.., read, cancel)`.
- `crates/rs_cam_core/src/compute/execute/finish_raster.rs`: the 2
  `RunFilter` sites add `grid: GridScope::Whole`.
- `crates/rs_cam_core/src/adaptive3d/clearing.rs`: the contour call passes
  `None` as the window.

## 2. Step 0 counts (rivmap100 benchmark)

Grid 215 x 215 nodes, 430 fibers per level (the design assumed 430 fibers of
107 mm: confirmed). 5 VerySteep regions, 88 levels.

| levels | window rows | window cols | pushed fibers | work share | region bbox |
|---|---|---|---|---|---|
| 20 | 98..=154 | 77..=107 | 84 | 4.23 % | [36.375,46.625,48.875,72.125] |
| 21 | 164..=201 | 145..=180 | 70 | 3.31 % | [70.125,79.625,85.375,95.875] |
| 20 | 75..=120 | 99..=133 | 77 | 3.86 % | [47.375,35.375,61.625,55.125] |
| 13 | 175..=202 | 114..=150 | 61 | 2.56 % | [54.875,85.375,70.375,96.125] |
| 14 | 81..=114 | 30..=65 | 66 | 2.99 % | [12.875,38.375,27.875,52.125] |

Work share = window work / whole work. The work of one fiber is its queried
length + 2 x reach. The waste is about 96 % of the push work (rule: stop
under 50 %). The design assumed a window of 4 to 11 %; the real window is
2.6 to 4.2 %. Region 2 has bbox x 70.1..85.4; the design table gave
26.91..85.18.

## 3. Step 2 (the sort): what moved

Nothing moved. The sort gives the order that the level already had.

- `compare_runs.py band/full4b pcw/step2`: `IDENTICAL`.
- `cmp step0/job.nc step2/job.nc`: equal. `simulation.json` sha256
  `37a077db2e06e4663031bcc63b7783be2bf0b1f5ebfa3a44c6165181bda94625`
  (equal to step 0 and to `band/full4b`).
- `tp_*.json`: equal except the `*_us` timing fields.
- `order_only.py band/full4b/job.nc pcw/step2/job.nc`:
  `bytes_equal=True g1_base=135915 g1_new=135915`,
  `multiset_equal=True only_base=0 only_new=0`. The script reads only lines
  with an explicit `G1`; byte equality covers the rest. Moved runs: 0.
- G1 opgolden: the same 36 change lines as step 0 (the diff of the two logs
  shows only the step 0 `run_order_key` dead-code warning and the thread id).
  The sort adds no row. So the sort needs no bless.

## 4. Step 3 (the window): NOT byte-equal — stop

### The cause

`geometry/marching_squares.rs` `MS_CASES` emits UNORIENTED segments: case 1
(bl only) and case 14 (bl out) both give `(EDGE_LEFT, EDGE_BOTTOM)`.
`chain_segments` starts each loop at its first segment in scan order and
takes that segment's `p1 -> p2` as the loop direction. In the whole grid,
the first segment of a loop that crosses the region edge can be in a cell
outside the window. In the window, the free ring closes the loop in another
place, so the first segment is a different cell. The loop can then run in
the opposite direction. `split_runs` and the minimum-segment floor keep that
direction, so a partial run has its points in reverse order. The floor also
starts from the other end, so the point count changes.

A closed ring that is fully inside the region is not affected: its first
cell is the same in both grids. Only partial runs are affected.

### Evidence

- Sentry `g_pcwindow`, case "a wall ring crosses the region edge", z 2.5,
  run 0: `point count left: 12 right: 16`. The window run starts at
  y 4.5 and goes to lower Y; the whole-grid run starts near y -3.1 and goes
  to higher Y (the bits in `pcw/step3_lib.log`).
- `a_sorted_level_keeps_its_run_set` is also red after step 3, because the
  AroundBoundary level now reads the window: "the sort changed the run set".
- Benchmark `pcw/step3` (one run) against `pcw/step2`: `NOT IDENTICAL`
  (the `semantic_trace` move ends move, 91105 -> 91289); `cmp` differs at
  byte 2547025, line 71998; simulation sha256
  `dc71706083e7081168a7f746d3dfec199e7d1ba3560abbd2002f4e87339354e7`;
  `order_only.py`: `g1_base=135915 g1_new=136091 multiset_equal=False
  only_base=1489 only_new=1665`.

### The possible fixes (the lead decides; I made none)

1. Orient the marching-squares segments (blocked side on the left in every
   case). The loop direction is then a property of the loop, not of its
   start cell. This changes the direction of about half the loops of EVERY
   waterline op, the whole grid included: a G-code change and an opgolden
   bless for each waterline row. Step 3 can then be byte-equal to a new
   step 2 that has the oriented segments.
2. Give each partial run a canonical direction after the split (for
   example: blocked side on the left, from the fiber intervals). This also
   changes the whole-grid output.

The brief requires step 3 byte-equal to step 2 and a stop at any byte
difference, so I did not try either fix. A fix moves the weave or the
chainer, which the design did not give me.

## 5. Timings and load

`generate_s` from the `generation plan counts` line. The load was NOT low
at any run, so no timing is valid as a measurement.

| run | generate_s | simulate_s | wall | load before -> after |
|---|---|---|---|---|
| step 0 | 45.49 | 9.60 | 1:07.48 | 5.87 -> 10.17 |
| step 2 | 47.42 | 10.22 | 1:10.65 | 4.65 -> 6.77 |
| step 3 (output wrong) | 38.46 | 10.26 | 1:01.16 | 6.20 -> 10.62 |

The step 3 figure suggests a saving of 7 to 9 s, but the run is not valid:
the output differs and the load was high. I did not do the second step 3
run.

## 6. Gate result lines (verbatim)

- Step 0 bench: `IDENTICAL` vs `band/full4b`; `job.nc` cmp equal.
- Step 0 G1: `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 7.09s` (36 change lines, the known base red).
- Step 0 G3: `test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 2959 filtered out; finished in 0.12s`
- Step 0 G4 (flutetop, r9, pushcutter_band_query_g1, perf5, c3):
  - `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.30s`
  - `test result: ok. 7 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 9.85s`
  - `test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.02s`
  - `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s`
  - `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.63s`
- Step 2 `--lib -- ops::waterline` (with both new tests, before the step 3
  edit): `test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 2973 filtered out; finished in 0.47s`
- Step 2 bench: `IDENTICAL` vs `band/full4b`.
- Step 2 G1: `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 8.33s` (the same 36 change lines).
- Step 3 `--lib -- ops::waterline surface::pushcutter`: `test result: FAILED. 22 passed; 2 failed; 0 ignored; 0 measured; 2959 filtered out; finished in 0.09s`
- Step 3 bench: `NOT IDENTICAL` vs `pcw/step2`.
- rustfmt `--edition 2024 --check`: clean on `waterline.rs` after the step 3 edit.

Not run, because of the stop: the six injections, the second step 3 run,
step 2 and step 3 G4, step 3 G1, core `--lib` whole, viz `--lib`, mcp, cli,
full clippy, `folder_maps_name_real_files_f140`.

## 7. Goldens that need a bless

None for steps 0 to 2. A fix of section 4 (either option) changes the
G-code of every waterline op: then every waterline and unified_finish row of
`every_op_keeps_its_toolpath_g_opgolden` needs a bless, and the benchmark
reference moves.

## 8. Differences between the design and the code

- Steps 0 and 1 were built and gated together. The step 0 build also held
  the windowed branch (not reached) and the `read = None` plumbing.
- `run_order_key` is a total order: first point, second point, length, all
  points, then `whole`.
- `NodeWindow` is `pub` with private fields (it appears in the `pub`
  signature of `waterline_contours_with_cancel`).
- `NodeWindow::around` gives `None` when the regions are empty or their bbox
  does not meet the grid; the level then reads the whole grid.
- Breaks: `batch_push_cutter_with_cancel` has a new `read: Option<ReadRect>`
  parameter; `waterline_contours_with_cancel` has a new
  `window: Option<&NodeWindow>` parameter. All callers are updated.
- The debug line "waterline push work" has the fields `levels`, `grid_ny`,
  `grid_nx`, `grid_fibers`, `window_rows`, `window_cols`, `window_fibers`,
  `pushed_per_level`, `work_share`, `region_bbox`.
- `ops/CLAUDE.md` is at 4000 characters; the new sentry name is not added.

## 9. Open points

- The lead picks a fix for the loop direction (section 4), or drops step 3.
  To return to the green step 2 state, remove the `window` computation in
  `waterline_level_rings` and pass `None` (the windowed branch is then not
  reached again).
- After a fix: the six injections, two timed runs at low load, and the full
  gate list.

## 10. State after the stop

- The whole work is in `~/.cache/rs_cam_simperf/pcw/step3_full.patch`
  (`git diff` of the 4 files, 946 lines). Full copies of the 4 edited files
  are in `~/.cache/rs_cam_simperf/pcw/step3_files/`. I made no new file under
  `crates/`, so `~/.cache/rs_cam_simperf/pcw/new_files/` is not made.
- The 4 files are back at HEAD (`git show HEAD:<path> > <path>`). Each one is
  `cmp`-equal to its copy in `pcw/orig/`. `git status --short crates/` is
  empty. `git diff --stat` on the 4 paths is empty. No cargo ran after the
  restore.

### (a) Does a later stage set the cut direction of a ring?

No. Nothing after `waterline_level_rings` sets climb or conventional, reads
a `cut_direction` parameter, or reverses a ring by signed area. A search of
`ops/waterline.rs`, `finish/unified_finish.rs`, `finish/unified_finish/` and
`compute/execute/finish_raster.rs` for `cut_direction`, `CutDirection`,
`climb`, `signed_area` and `reverse()` finds none (the only hit is the word
"climbed" in a message at `finish/unified_finish.rs:599`). The stages that
follow keep the point order:

- `ops/waterline.rs:1128` (HEAD): the emit walks `level.runs` in order and chains whole rings; no reversal.
- `finish/unified_finish/region_routing.rs:351` `route_greedy` orders
  regions only; its one `.rev()` (line 325) counts trailing retracts.
- `finish/surface_link.rs:767` and `:852`: the link stage never reverses a
  fragment ("that would flip climb/conventional"). It can rotate only a
  `FragmentKind::ClosedLoop` (`:1473`), and the waterline op declares no
  fragment kind (`compute/execute/finish_raster.rs:712-718`).

So the cut direction of a waterline ring today is the direction that
`chain_segments` gives it, and only that.

### (b) The rule today (whole grid)

1. `geometry/contour_extract.rs:123-147` `fiber_marching_squares` visits
   the cells row by row (row = X fiber index, Y up), column by column
   inside a row. It pushes the segments of each cell as `(pts[a], pts[b])`
   from `MS_CASES`, where `pts = [left, bottom, right, top]`.
2. `MS_CASES` (`geometry/marching_squares.rs:105-122`) is not oriented by
   the blocked side: complementary cases share one pair (1 and 14:
   `(LEFT, BOTTOM)`; 4 and 11: `(RIGHT, TOP)`, and so on).
3. `chain_segments` (`geometry/marching_squares.rs:154`, loop at about
   178-228) starts a loop at the first unused segment in push order. The
   chain is `[p1, p2]` and grows only at its tail, so the loop starts at
   `p1` of that segment and runs in its `p1 -> p2` direction.
4. Thus the start of a loop is `p1` of the first segment in its first cell
   in row-major order. The direction is the edge-pair order of that cell's
   case. I did not prove which rotation sense that gives for each loop
   kind. The sentry shows that the window loop and the whole-grid loop
   can have opposite senses along the same wall.
5. `split_runs` with `RunTopology::Closed` (`geometry/point_runs.rs:41`)
   keeps this order and joins the run across the seam.

### (c) The two fixes

1. Orient `MS_CASES`: every pair puts the blocked side on the left, so
   the case and its complement get reversed pairs. Each loop then has one
   rotation sense, whatever its start cell, but about half the loops of
   every waterline op change direction (an opgolden bless and a new
   benchmark reference).
2. Keep the weave, and give each contour a canonical direction after
   `chain_segments` (for example, the blocked side on the left, read from
   the fiber intervals of one segment). It fixes the same problem in one
   place, and it changes the whole-grid output in the same way as fix 1.
