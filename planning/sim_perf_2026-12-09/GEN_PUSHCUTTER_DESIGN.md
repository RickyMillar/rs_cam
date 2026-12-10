# GEN_PUSHCUTTER_DESIGN — the push cutter of the very steep waterline (finish tier 1)

HEAD `a56704889`. Read-only design. Marks: [C] read in the code, [M] measured
(campaign file named), [I] inferred.

## 1. Recommendation (five lines)

1. Each VerySteep region pushes the fibers of the WHOLE mesh grid at each level and keeps only its own points. Push only the fibers near the region.
2. The window keeps the global lattice and the global fiber ends. The in-region runs are then the same bit for bit. Only the run order can change.
3. To get byte-equal G-code, first sort the runs of a region level by their first point (one bless, order only). Then add the window (byte-equal to the sorted output).
4. The push phase is about 12 s wall at 11.7 busy cores [M]. The window removes about 92 % of its fiber work [I]. Expected saving: 8 to 10 s of the 44.6 s `generate_s` [I].
5. Do not do the hull hoists, the `width_at_height` table or the reach filter. After the window each saves less than 1 s.

## 2. The decided design

### 2.1 Rules and owners

| Rule | One owner | File |
|---|---|---|
| The fiber lattice: `bbox ± (r + sampling)`, node `i` at `min + i · sampling` | new `FiberGrid` (moved out of `waterline_contours_with_cancel`, lines 1193-1199) | `ops/waterline.rs` |
| Which lattice nodes a region level reads | new `NodeWindow::around(&FiberGrid, &RegionSet)` | `ops/waterline.rs` |
| Which triangles a fiber queries | `FiberWindow::of` (existing), with a new optional `ReadRect` | `surface/pushcutter.rs` |
| The order of the runs of a windowed level | new `run_order_key` | `ops/waterline.rs` |
| When the window applies | `RunFilter::grid` (new field, enum `GridScope`) | `ops/waterline.rs` |

### 2.2 Types and functions

`ops/waterline.rs`:

```rust
/// The waterline fiber lattice. THE one rule for the grid extent and the
/// node coordinates (R9 pad: one sampling cell outside bbox ± r).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FiberGrid {
    x_min: f64, x_max: f64, y_min: f64, y_max: f64,
    sampling: f64,
    ny: usize, // X fibers (rows)
    nx: usize, // Y fibers (columns)
}
impl FiberGrid {
    pub(crate) fn over(bbox: &BoundingBox3, r: f64, sampling: f64) -> Self;
    fn row_y(&self, i: usize) -> f64 { self.y_min + i as f64 * self.sampling }
    fn col_x(&self, j: usize) -> f64 { self.x_min + j as f64 * self.sampling }
    fn x_fiber(&self, i: usize, z: f64) -> Fiber { Fiber::new_x(self.row_y(i), z, self.x_min, self.x_max) }
    fn y_fiber(&self, j: usize, z: f64) -> Fiber { Fiber::new_y(self.col_x(j), z, self.y_min, self.y_max) }
}

/// The lattice nodes a region level reads. Global indices, inclusive.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NodeWindow { rows: RangeInclusive<usize>, cols: RangeInclusive<usize> }
impl NodeWindow {
    /// rows: [i0 - 2, i1 + 2] clamped to [0, ny - 1], with
    /// i0 = floor((y_lo - y_min) / s), i1 = ceil((y_hi - y_min) / s),
    /// (y_lo, y_hi) from the union of `Polygon2::bbox` over the regions.
    /// The same for the columns. None when the regions are empty.
    pub(crate) fn around(grid: &FiberGrid, regions: &RegionSet<'_>) -> Option<Self>;
    /// An edge row or column of the window that is NOT an edge of the grid.
    /// Its fiber is not pushed: its nodes read free, so every loop closes.
    fn is_free_ring_row(&self, i: usize, grid: &FiberGrid) -> bool;
    fn is_free_ring_col(&self, j: usize, grid: &FiberGrid) -> bool;
    /// The XY rect of the pushed nodes (ring excluded), for `ReadRect`.
    fn read_rect(&self, grid: &FiberGrid) -> ReadRect;
}

/// Where a level pushes its fibers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridScope {
    /// The whole mesh grid; runs keep the weave order. Standalone Waterline,
    /// steep_shallow, ramp_finish, adaptive3d: unchanged.
    Whole,
    /// Only the nodes near `boundary_regions`; runs sorted by `run_order_key`.
    AroundBoundary,
}

/// The run order of an `AroundBoundary` level: the first point (y, then x,
/// by `f64::total_cmp`), then the second point, then the length.
fn run_order_key(a: &LevelRun, b: &LevelRun) -> Ordering;
```

- `RunFilter` gets `pub grid: GridScope`. `waterline_toolpath_at_levels` (280-302) sets `AroundBoundary` when `boundary_regions` is `Some`, else `Whole`. The two `RunFilter` sites in `compute/execute/finish_raster.rs` (579, 633) set `Whole`. `AroundBoundary` with `boundary_regions == None` is a contract error: `debug_assert!` and fall back to `Whole`.
- `waterline_contours_with_cancel(mesh, index, cutter, z, sampling, window: Option<NodeWindow>, cancel)`. The `waterline_contours` wrapper (65-73) and `adaptive3d/clearing.rs` 2230 pass `None`.
- With `Some(window)`: build the X fibers for `window.rows` and the Y fibers for `window.cols` with `FiberGrid::x_fiber` / `y_fiber`. Each fiber keeps the GLOBAL ends (`x_min..x_max`, `y_min..y_max`). Push every fiber that is not a free-ring fiber, in one `batch_push_cutter_with_cancel` call with `Some(window.read_rect(grid))`. Leave the free-ring fibers empty. Weave the sub-grid with `weave_contours` (no change in `geometry/contour_extract.rs`).
- `waterline_level_rings` (531-640): with `AroundBoundary`, compute the window once per call and sort `runs` with `run_order_key` before return. Nothing else changes in the run filter.

`surface/pushcutter.rs`:

```rust
/// The XY rect of the grid nodes that a caller reads from a fiber batch.
/// A triangle farther than the fiber reach from this rect cannot set an
/// interval end at a node inside it, so the query skips it.
#[derive(Debug, Clone, Copy)]
pub struct ReadRect { pub x_lo: f64, pub x_hi: f64, pub y_lo: f64, pub y_hi: f64 }
```

- `FiberWindow::of(fiber, cutter, read: Option<ReadRect>)` (155-170): the window is the fiber bbox ± reach, intersected with `read` ± reach. `reach` stays `fiber_lateral_reach_mm(cutter)` (89-104). `admits` (179-184) does not change.
- `fiber_query_candidates` (140-149), `push_cutter_fiber_into` (193-203), `push_cutter_fiber_over` (215-242) and `batch_push_cutter_with_cancel` (255-289) take `read: Option<ReadRect>` and pass it to `FiberWindow::of`. The public `batch_push_cutter` (245-253) and the `pub fn fiber_query_candidates` door that `tests/pushcutter_band_query_g1.rs` uses keep their signature and pass `None`. If a `pub` signature must change, change every caller in the same edit (no second door).

No legacy path: `GridScope::Whole` is the general path for the callers with no region. It is not a copy of the windowed path. Both use `FiberGrid`.

## 3. Edit list (in order; gate after each step)

Common gates: G1 = `cargo test -p rs_cam_core -q --test every_op_keeps_its_toolpath_g_opgolden`; G2 = the benchmark G-code of `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml` byte-equal to the step reference; G3 = `--lib ops::waterline` and `--lib surface::pushcutter`; G4 = `--test waterline_sees_material_above_the_flute_top_g_flutetop --test waterline_respects_a_vertical_wall_r9 --test pushcutter_band_query_g1 --test an_off_grid_query_reads_no_band_perf5 --test waterline_shared_finish_setup_c3`. Then `viz --lib` and `mcp` (memory rule).

0. **Counter (no bit change).** In `waterline_toolpath_at_levels`, add one `tracing::debug!` per call: level count, fibers pushed per level, fibers of the whole grid. Gate: G1 same rows as HEAD, G2 byte-equal to HEAD. Run the benchmark once with debug on and record the five regions in the step report. This replaces the [I] level counts of E2.
1. **`FiberGrid` (no bit change).** Move lines 1193-1215 into `FiberGrid::over`, `x_fiber`, `y_fiber`. Keep the expression order: `y_min + i as f64 * sampling`. Gate: G1 same rows as HEAD, G2 byte-equal to HEAD, G3, G4.
2. **`GridScope` and the run sort (moves bits: run order only).** Add `GridScope`, `RunFilter::grid`, `run_order_key`. `AroundBoundary` still pushes the whole grid in this step. Gate:
   - G3, G4 green.
   - The new lib test `a_sorted_level_keeps_its_run_set` (section 4) green: the multiset of runs (points by `to_bits`, `whole` flag) is the same before and after the sort.
   - G1: only `UnifiedFinish` rows can move. A moved row of any other op is a red. Bless the moved rows once, with the lead. Read the step 0 debug line in the G1 run first. If no G1 row reaches `AroundBoundary`, write in the report that G1 does not test the window; G2 and `g_pcwindow` then carry the proof of step 3.
   - G4 must stay green with no bless: `waterline_shared_finish_setup_c3` (126, 213), `waterline_sees_material_above_the_flute_top_g_flutetop` (125) and `param_sweep` (978-1073) pass `None` as the region, so they stay on `GridScope::Whole` [C].
   - The `UnifiedFinish` sentries of `finish/CLAUDE.md` run. A test that asserts an exact move order of a VerySteep region can move; the lead blesses it by name. A test that asserts a physical property (burial, clearance, depth, coverage) must stay green.
   - G2: a new reference G-code R2. The lead renders finish tier 1 (VerySteep regions) and compares the cut length and the air time with HEAD before the bless.
   - Expected time change: none (a sort of about 10 to 100 runs per level) [I].
3. **The window (no bit change against step 2).** Add `ReadRect`, `NodeWindow`, the `read` argument, the windowed branch of `waterline_contours_with_cancel`. Gate:
   - G1 same rows as step 2. G2 byte-equal to R2.
   - G3, G4, and the sentry `a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow` (section 4).
   - Expected saving: 8 to 10 s of `generate_s` [I] (E3, E4). Measure `generate_s` with the STATUS.md benchmark run.
4. **Conditional: one batch for all levels of a region (no bit change).** Do this step only if the step 0 line after step 3 shows a push phase over 2 s wall. Build the fibers of all levels in one `Vec`, push them in one `batch_push_cutter_with_cancel` call, then weave each level in level order. This keeps the cancel poll per chunk (`&dyn CancelCheck` is not `Sync`, comment at 1203-1206, so a rayon loop over the levels is not possible). Gate: G1 same rows as step 3, G2 byte-equal to R2. Expected saving: under 0.5 s [I, E5]; the stop rule probably drops it.

## 4. The sentry and the injections

New lib tests in `ops/waterline.rs` `mod tests` (1229ff):

- `a_sorted_level_keeps_its_run_set` (step 2): one level with a boundary region; the runs before and after `run_order_key` hold the same multiset.
- `a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow` (step 3). The oracle is `GridScope::Whole` plus the same `run_order_key` sort; it is test-only use of the general path. Cases:
  - a mesh with a vertical wall ring that crosses the region edge (a loop leaves the window; its first scan segment lies outside the window);
  - a region that touches the grid edge (the window clamps; the edge row is pushed);
  - a region whose bbox edge lies on a lattice line (`x0 == col_x(i0)`);
  - two cutters: `BallEndmill` and `TaperedBallEndmill` with shaft wider than the tip (the reach is the shaft envelope, G-FLUTETOP);
  - at least three Z levels.
  The test asserts that the run lists are equal: the same order, `whole` flags, point count and each coordinate by `to_bits`.

Injections that must go red (run each on a scratch copy, revert, record in the report):

1. `NodeWindow` places a node at `x_lo + k · sampling` (window origin), not at `FiberGrid::col_x(j)`. Red: `g_pcwindow` (coordinates move).
2. A windowed fiber takes the window ends as `p1` / `p2`, not the global ends. Red: `g_pcwindow` (`tval` and `point(t)` move bits).
3. The window pad is one cell (`i0 - 1`, ring at `i0 - 1`), not two. Red: `g_pcwindow`, the "bbox edge on a lattice line" case.
4. The free ring is pushed like the other fibers. Red: `g_pcwindow` (a loop at the window edge stays open; `chain_segments` chains forward only, `marching_squares.rs` 179-234, so the open path splits into two runs).
5. `ReadRect` uses the tip radius (`TaperedBallEndmill` ball radius) as the reach, not `fiber_lateral_reach_mm`. Red: `g_pcwindow` (tapered case) and `waterline_sees_material_above_the_flute_top_g_flutetop` if the edit reaches `FiberWindow::of` for every caller.
6. The sort is removed from the `AroundBoundary` branch. Red: `g_pcwindow` (the wall-ring case changes the loop order).

## 5. Stop rules

- Step 3 is not byte-equal to step 2 (G1 or G2): stop. Report the first level and the first run that differ. No tolerance, no re-bless.
- Step 3 saves less than 1 s of `generate_s` on the benchmark: stop and report the step 0 numbers. The premise then fails.
- Step 2 moves a G1 row of an op other than `UnifiedFinish`: stop.
- Any step turns G4 red: stop.
- Do not do an item whose derived saving is under 1 s (section 2 of the evidence lists them).
- Do not change `weave_contours`, `chain_segments`, `split_runs`, the push contact tests or `width_at_height`.
- Do not change the callers that pass no region (`steep_shallow.rs` 200, `ramp_finish.rs` 715, `adaptive3d/clearing.rs` 2230, the standalone Waterline in `finish_raster.rs`).

## 6. Operator question (one real choice)

Q1. Step 2 changes the run order of each VerySteep level once (the first point order replaces the weave scan order). The finish tier 1 G-code moves once; the cut points do not move. The other choice: skip step 2 and accept that step 3 moves the order by itself, with only the multiset test as proof. The design takes step 2, because it gives a byte-equal gate for the window.

## Evidence (for the lead)

### E1. The caller chain [C]

1. `finish/composed.rs` `compose` (about 134-160): a serial `for region in 0..op.region_count(..)` loop calls `op.cut_region`, then `op.route`. The regions do not run in parallel.
2. `finish/finish_planner.rs` 368 `BAND_ORDER = [Shallow, MidSteep, VerySteep]`; 530 and 797 loop over it. The cut order is all Shallow, the MidSteep region, then all VerySteep.
3. `finish/unified_finish.rs` 2060-2296 `cut_region`; 2079 `RegionSet::new(vec![region.polygon.clone()])`; 2101 VerySteep calls `cut_very_steep`.
4. `finish/unified_finish/band_kernels.rs` 59-152 `cut_very_steep`; 86-87 `waterline_z_levels`; 133-143 `waterline_toolpath_with_cancel(.., Some(region_set), cancel)`; 148 `refine_band_chords(.., true)` (drop cutter, not push cutter: `surface/chord_refine.rs` 451-489 `push_to_level` uses `surface_at`).
5. `ops/waterline.rs` 248-273 `waterline_toolpath_with_cancel` → 280-302 `waterline_toolpath_at_levels` (serial loop over levels, `RunFilter { boundary_regions, keep: None, split_timing: None, outer_floor_z: None }`) → 473-493 `waterline_level` → 531-640 `waterline_level_rings` → 543 `waterline_contours_with_cancel`.
6. `ops/waterline.rs` 1172-1221: the grid covers the WHOLE mesh bbox ± (r + sampling); `r = cutter.radius()`. `ny` X fibers and `nx` Y fibers, each over the full span; one `batch_push_cutter_with_cancel` call; `weave_contours`.
7. The region filter acts only after the contours: `RunFilter::inside` (348-351), point by point (585), then `split_runs` Closed (611-616).
8. `surface/pushcutter.rs` 255-289 `batch_push_cutter_with_cancel`: chunks of 64, `par_iter_mut().for_each_init` per chunk → 193-203 `push_cutter_fiber_into` → 140-149 `fiber_query_candidates` (`FiberWindow::of`, `query_rect_into`) → 215-242 `push_cutter_fiber_over` (`FiberWindow::of` again, `admits`, Z reject `tri_z_max < z` only, no upper reject: G-FLUTETOP) → 34-48 `push_cutter_triangle_hull` (`vertex_push` 300-345, `facet_push` 348-443, `edge_push` 614-620 → `edge_push_single` 658-806).
9. In this op only `ops/waterline` calls the push cutter. The perf slice before "Scallop toolpath complete" holds no push cutter symbol [M, E3].

### E2. The work count

Inputs:
- Mesh `planning/fixtures/rivmap100/rivmap_export/terrain.stl`: 131,962 triangles, bbox (0, 0, 0) to (100, 100, 12) [M, a read of the STL file on 2026-12-10]. Density 13.2 triangles/mm² [I].
- Tool 6 of the fixture TOML: `TaperedBall`, ball diameter 2.0, `shaft_diameter` 6.0, taper 5.7° [C, `rivmap100_tiered_finish.toml`]. `diameter()` returns the shaft (`tool/tapered_ball.rs` 130-131), so `radius()` = envelope = 3.0 mm (`tool/mod.rs` 317-332) [C].
- Toolpath "Finish tier 1 (R1.0)": `sampling` 0.5, `z_step` 0.4862098312457287, waterline threshold 75° [C, fixture TOML 628ff].
- `PUSH_QUERY_SLACK_MM = 1e-3` (`pushcutter.rs` 73); reach = max(envelope, `xy_normal_length + normal_length`) + slack = 3.001 mm (`fiber_lateral_reach_mm` 89-104; `tapered_ball.rs` 224-233: normal_length = ball radius 1.0, xy_normal_length 0) [C].

Grid per level [I from C]: x from -3.5 to 103.5, span 107 mm, `ny = nx = steps(107, 0.5) + 1 = 215`. 430 fibers per level. The query band is 6.002 mm wide; triangles exist on about 100 mm of each fiber, so about 6 × 100 × 13.2 ≈ 7,900 admitted candidates per fiber, and about 3.4 million hull calls per level.

The fibers cover the whole bbox, not the region. Every VerySteep region repeats the whole grid at its own levels. The level ladders start at `band_max.min(top_z)` of each region, so two regions rarely share a level value [I].

The five VerySteep regions (bbox of the routed moves, `tp_9_Finish_tier_1__R1_0_.json` semantic trace) [M]:

| id | x range | y range | move z_min | levels, upper bound (12 − z_min)/0.486 + 1 [I] |
|---|---|---|---|---|
| 773 | 36.50-48.50 | 46.91-71.62 | 1.030 | 23 |
| 775 | 47.50-61.56 | 35.50-57.17 | 2.502 | 20 (move z_max 9.88 gives 16) |
| 777 | 13.50-33.44 | 38.50-51.69 | 2.432 | 20 |
| 780 | 26.91-85.18 | 80.00-95.50 | 3.513 | 18 |
| 781 | 55.00-77.00 | 81.82-95.76 | 4.363 | 16 (move z_max 10.22 gives 13) |

The z_max 19.0 in the trace is the retract height, not the band top. The mesh top is 12.0. Step 0 gives the real counts.

Fiber work per level, with the window (bbox + 2 cells each side, query ± 3 mm along the fiber) [I]. Work unit: fiber rows × queried length, summed over X and Y fibers. Whole grid: 2 × 215 × 106 ≈ 45,600.

| id | window (mm) | work | share of the whole grid |
|---|---|---|---|
| 773 | 14.0 × 26.7 | 1,984 | 4.4 % |
| 775 | 16.1 × 23.7 | 2,004 | 4.4 % |
| 777 | 21.9 × 15.2 | 1,777 | 3.9 % |
| 780 | 60.3 × 17.5 | 5,155 | 11.3 % |
| 781 | 24.0 × 15.9 | 2,005 | 4.4 % |

Weighted by the level bounds: 5.6 %. The region polygon is dilated 2.0 mm (decompose log line, `stdout.log` 19) and its bbox can be wider than the move bbox. With 4 mm more on each window the share is about 8 % [I]. The design uses 92 % as the removed share.

### E3. The time split of the window [M]

Source: `~/.cache/rs_cam_simperf/gen_prof/perf.data` (STATUS.md section "Generation profile", HEAD `05d391263`, `-F 199`, 24 CPUs). Read with `perf report --time <abs>,<abs>` in 1 s slices on 2026-12-10. Recording time = log time + about 2.8 s (link line: log 46.72 s, last serial sample near 49.5 s).

| Recording time | Samples/s | Busy cores | Top symbols |
|---|---|---|---|
| 26-31 s | about 210 | 1 | `contains_point` 28 %, tapered `edge_drop_by_profile` 24 %, `clearance_scan` 10 % (MidSteep relink, `shape_under_ceiling`) |
| 31-43 s (push) | 29,081 in 30.5-43 s | 11.7 | `push_cutter_triangle_hull` 58.9 %, tapered `width_at_height` 17.6 %, `add_interval` 3.8 % |
| 43-49.5 s | about 210 | 1 | `edge_drop_by_profile` 26 %, `maximal_inside_intervals` 19 %, `clearance_scan` 12 % (the route and link stage) |

- The push phase is about 12 s wall. Push symbols are about 85 % of its samples. The dips at 33, 34 and 37 s are the per-region serial refine and relink. They use fewer cores, so their wall share is larger than their 15 % sample share. The push wall is therefore about 9 to 11 s [I].
- The 19.7 s window of STATUS.md therefore holds about 1 s of MidSteep relink, 12 s of push and 6.5 s of a serial route. The window can save only from the 12 s.
- Saving of step 3: (9 to 11 s) × 0.92 ≈ 8 to 10 s [I]. Each chunk keeps 64 fibers, so the parallel use per chunk does not fall [I]. Step 0 and the step 3 benchmark run replace this estimate.

### E4. Why the window keeps the in-region runs bit for bit [I, from C]

1. Coordinates. `Fiber::tval` and `Fiber::point` (`geometry/fiber.rs` 111-128) measure against `p1` / `p2`. `build_boolean_grid` (`contour_extract.rs` 66-95) and `edge_point_x` / `edge_point_y` (160-200) read node and crossing positions through them. A windowed fiber with the global ends and the global node formula gives the same `f64` at every node and every crossing.
2. Intervals. A triangle sets a contact only where the cutter touches it, inside `fiber_lateral_reach_mm` of its XY bbox. The hull interval of one triangle (`push_cutter_triangle_hull` 34-48) spans its first to its last contact, so it lies inside that reach. A triangle outside `ReadRect` ± reach gives an interval that does not reach a pushed node. `add_interval` (`fiber.rs` 135ff) merges by min and max; the query of a smaller rect visits the kept triangles in the same relative order. So the interval ends at the pushed nodes are the same bits.
3. Nodes and cells. Region points have x ≥ x0 ≥ `col_x(i0)`. A cell that holds such a point has both corners in `[i0 - 1, i1 + 1]`, all pushed. The cells that touch the free ring lie at x < `col_x(i0 - 1)`, outside the bbox, so `RunFilter::inside` drops their points.
4. Loops. With the free ring every loop in the window closes. A loop that is inside the region in the window is made of exact cells only, so it is the same loop as in the whole grid, with the same first scan segment. A loop that leaves the region keeps the same in-region points in the same direction (the cell case sets the direction). `split_runs` Closed (`point_runs.rs` 41-90) cuts the runs at the dropped points and merges across the seam, so the runs do not depend on the loop start.
5. Order. `fiber_marching_squares` emits segments in row-major cell order (123-149) and `chain_segments` starts each loop at its first unused segment (179-184). A loop that crosses the window edge can start at another segment, and the loop list order can change. `run_order_key` makes the order a function of the runs only. Hence step 2 before step 3.
6. Grid edge. When the window reaches the grid edge, the edge row is pushed, as in the whole grid. No ring is forced there.
7. Crossing fallback. `find_interval_boundary_x` / `_y` (`contour_extract.rs` 202-240) return the first interval end inside the edge, else the midpoint `(xa + xb) * 0.5`. On a free-ring edge the fallback is common. It is finite, and the two cells that share the edge call it with the same arguments, so they get the same point and the loop closes. These points lie outside the bbox; the filter drops them. An excluded triangle can change only an interval end beyond `ReadRect` (E4.2), so the first end inside an in-window edge does not change.
8. Contour index. The window renumbers the contours (`LevelRun::contour`). Only `helical_waterline` (`waterline.rs` 1075-1141) and the standalone level merge (`finish_raster.rs` 656-659) read it. Both are on `GridScope::Whole`. The band path (`waterline_level` → `emit_run`) reads `whole` and `path` only [C].

### E5. The savings ranked by derived gain

Ceiling: the push phase, 12 s wall [M, E3].

| Item | Derived gain | Bits | Decision |
|---|---|---|---|
| a. Redundant work: the window per region | 0.92 × (9 to 11 s) ≈ 8 to 10 s | same run set; order fixed by step 2, then byte-equal | DO (steps 2, 3) |
| a'. A cache of whole-grid levels across regions | near 0: the region ladders start at different `band_max` values | same | NO |
| a''. Replay of the row candidates across levels (doc `pushcutter.rs` 207-210) | query is 3.4 % of the slice; after the window about 0.03 s | same | NO (under 1 s) |
| b. A reach filter by height (`width_at_height(tri_z_max − z)` against the fiber distance) | the hull already rejects far triangles; at most the 17.6 % width share of the residual 1 s, about 0.1 s | same if exact | NO (under 1 s) |
| c. Hull hoists (fiber length per vertex and per edge, `FiberWindow::of` per fiber), the second `eval_at(u_mid)` in the bisection | at most 20 % of the residual push, about 0.2 s | same if the arithmetic order holds | NO (under 1 s) |
| c'. A `width_at_height` table, or a devirtualised width call | at most the 17.6 % + 2.3 % share of the residual, about 0.2 s | table: near only | NO |
| d. Parallelism: one batch for all levels (step 4) | the residual is about 1 s at 11.7 of 24 cores; at most about 0.5 s | same | CONDITIONAL (step 4) |

The `debug_assert` in `fiber_lateral_reach_mm` is not in a release build, so it is not a saving.

### E6. Alternatives rejected

- Short windowed fibers (window ends): simpler code, but every crossing moves in the last bits (E4.1). No exact sentry is then possible.
- A window from the region bbox with its own origin: the nodes move off the lattice (injection 1).
- A parallel loop over levels: `&dyn CancelCheck` is not `Sync` (`waterline.rs` 1203-1206). Step 4 gets the same effect with one batch.
- A change in `weave_contours` or `chain_segments` (for example a backward chain extension) to make the order independent: it moves the bits of every waterline caller.

### E7. A finding outside this design [M]

The route and link stage of finish tier 1 runs 6.5 s on one core after the last region (E3, 43-49.5 s), with `maximal_inside_intervals` 19 % and the tapered drop cutter. After step 3 it is the largest part of the window. It needs its own design.
