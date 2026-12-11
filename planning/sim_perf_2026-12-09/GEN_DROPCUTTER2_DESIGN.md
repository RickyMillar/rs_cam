# GEN-DROPCUTTER-2: the next exact step after the tapered-ball skip

Date: 2026-12-12. Author: rs-cam-designer. Status: design, no code changed.
Base: commit 2274ddea4 (exact tapered-ball drop skip, 31.0 s to 24.8 s, bit-identical).

Marks: [C] read in the code (file:line, function); [M] measured (campaign file named);
[I] inferred. Every saving in this file is [I], NOT MEASURED.

## 1. Recommendation (five lines)

1. The next exact step is NOT in the drop cutter. It is the serial ray cast `point_in_polygon` (candidate f).
2. Build one exact y-slab edge index per ring (`RingSlabs`, `polygon.rs`). It gives the same parity bit as the full ray cast.
3. `RegionSet::contains` and the three adaptive3d grid loops read it. Every other caller stays as it is.
4. Expected saving: about 2.7 s of `generate_s` = 24.34 s (about 11 %) [I, not measured]. Stop line: under 1.0 s.
5. Stage 2 (a zero floor for the flat end mill plus a seed probe) waits for a counter probe and a call-graph profile.

## 2. The decided design (Stage 1)

### 2.1 Premise in one paragraph

Two serial windows of the profile spend almost all their samples in
`Polygon2::contains_point`: the Z-level window (234 of 259 samples, 1.08 s) and
the tier-1 toolpath window (367 of 389 samples, 1.75 s)
[M `~/.cache/rs_cam_simperf/prof2/perf.data`, table E2]. In a serial window one
wall-equivalent second is one second of `generate_s`. `can_raise` and
`query_rect_into` are larger in total, but most of their samples are in parallel
windows. There, a wall-equivalent second is a share of the CPU, not a share of the
wall, so their saving in `generate_s` is smaller and not derivable (E1). Thus Stage 1 is the ray cast.

### 2.2 Types and owners

All new types live in `crates/rs_cam_core/src/polygon.rs`, beside `point_in_polygon`
(polygon.rs:1888) [C].

1. `fn crosses(point: &P2, pi: &P2, pj: &P2) -> bool` (private, `#[inline]`).
   - THE owner of the crossing test. It holds the exact expression that is now
     inline in `point_in_polygon` (polygon.rs:1888-1908) [C]:
     `((pi.y > point.y) != (pj.y > point.y)) && (point.x < (pj.x - pi.x) * (point.y - pi.y) / (pj.y - pi.y) + pi.x)`.
   - `point_in_polygon` calls it. Do not change one operator or the operand order.
     Do not use `mul_add`: bit identity needs the separate multiply and add.
   - pi = vertex `i`, pj = vertex `(i + n - 1) % n` (the previous vertex), as now.

2. `pub(crate) struct RingSlabs` (owns indices only; it borrows no ring).
   - Fields: `y0: f64`, `inv_h: f64`, `slab_count: usize`, `starts: Box<[u32]>`
     (CSR, length `slab_count + 1`), `edges: Box<[u32]>` (edge index `i`, ascending
     inside each slab), `ring_len: usize`.
   - `fn slab_of(&self, y: f64) -> usize`: `((y - y0) * inv_h).floor()`, clamped in
     f64 to `[0, slab_count - 1]`, then cast. THE one slab rule. The build and the
     query call this same function. No second copy.
   - `pub(crate) fn new(ring: &[P2]) -> RingSlabs`.
   - `pub(crate) fn contains(&self, ring: &[P2], point: &P2) -> bool`.

3. `pub(crate) struct PolygonSlabs { exterior: RingSlabs, holes: Box<[RingSlabs]> }`.
   - `pub(crate) fn new(poly: &Polygon2) -> PolygonSlabs`.
   - `pub(crate) fn contains(&self, poly: &Polygon2, p: &P2) -> bool`. It is the
     same sequence as `Polygon2::contains_point` (polygon.rs:301-309) [C]:
     `bbox_may_contain` reject, the exterior parity, then no hole parity.

4. `pub(crate) struct IndexedPolygon<'p> { poly: &'p Polygon2, slabs: PolygonSlabs }`.
   - `new(poly)`, `contains(&self, p) -> bool`. The borrow ties the index to its
     polygon, so a caller cannot pass the wrong polygon. Local grid loops use this type.

5. `RegionSet` (geometry/region_set.rs:29) gets one private field:
   `slabs: OnceLock<Box<[PolygonSlabs]>>`.
   - `new` and `from_slice` (region_set.rs:35, :44) set it to `OnceLock::new()`.
     These are the only two struct literals [C, `rg "RegionSet *\{"`].
   - `contains` (region_set.rs:71-73) becomes: get or build the slab list, then
     `regions.iter().zip(slabs).any(|(r, s)| s.contains(r, p))`. The `.any` order
     and the short-circuit stay.
   - `RegionSet` has no `&mut self` method [C, region_set.rs:33-117], so the
     regions cannot change after the build. Do not add a `&mut self` method.
   - `RegionSet` derives `Debug` (region_set.rs:28) [C]. Write `Debug` by hand and
     leave out `slabs`, so that no log or snapshot prints the index.
   - Do not add a cache to `Polygon2`. It has public mutation; a cache there grows its contract.

### 2.3 The build rule (all counts derived, no typed constant)

For a ring of `n` points:

1. `n < 3`: no edges, `slab_count = 1`. The query returns `false`, as
   `point_in_polygon` does (polygon.rs:1890-1892, guard `if n < 3 { return false; }`) [C].
2. Edge `i` joins vertex `i` and vertex `(i + n - 1) % n`.
3. Skip an edge whose `pi.y` or `pj.y` is NaN. Proof: both comparisons in `crosses`
   are false for NaN, so `false != false` is false. The edge never toggles.
4. `y_min`, `y_max` over the finite y values; `range = y_max - y_min`;
   `sum_dy = sum of |pi.y - pj.y|` over the kept edges with two finite y values.
5. Slab count: `m = max(1, floor(n * range / (range + sum_dy)))`. With
   `range = 0`, or a non-finite `range`, `sum_dy` or `inv_h`: `m = 1` (one slab
   holds every kept edge; the query is the full ray cast).
6. `inv_h = m / range`. `y0 = y_min`.
7. An edge goes into every slab from `slab_of(min(pi.y, pj.y))` to
   `slab_of(max(pi.y, pj.y))`, both included. An edge with an infinite y goes into
   all slabs `0 ..= m - 1`.
8. Memory bound: a finite edge spans at most `2 + |dy| * inv_h` slabs. With `k`
   edges that have an infinite y, the entry total is at most
   `2n + m * sum_dy / range + k * m <= 3n + k * m` [I, from step 5]. The index is linear in `n` when `k = 0`.

### 2.4 The query rule

1. If `point.y` is not finite: return the full `point_in_polygon(point, ring)`.
2. Else `s = slab_of(point.y)`; toggle `inside` with `crosses(point, pi, pj)` for each
   edge index in slab `s`.
3. Exactness [I, proof]:
   - `crosses` is true only if `min(pi.y, pj.y) <= point.y <= max(pi.y, pj.y)`.
   - `slab_of` is monotone (non-decreasing) in `y` under IEEE rounding:
     subtraction of `y0`, product with `inv_h > 0` and `floor` are each monotone, and the clamp is monotone.
   - Thus `slab_of(point.y)` is in `[slab_of(min), slab_of(max)]`, and the edge is in slab `s`.
   - Each edge that can toggle is visited once. Each visit calls the same `crosses`.
     The parity is a XOR, so the order of the visits does not change it.
   - An edge that is not in slab `s` returns `false` from `crosses`. Leaving it out changes no bit.
4. `debug_assert_eq!(ring.len(), self.ring_len)`.

### 2.5 The readers that change (and only these)

| Site | Now [C] | After |
|---|---|---|
| `geometry/region_set.rs:71` `RegionSet::contains` | `regions.iter().any(contains_point)` | slab list (2.2 item 5) |
| `adaptive3d/path.rs:1296` boundary clip | `boundary.contains_point(&p)` | `IndexedPolygon::new(&boundary)` before the row loop |
| `adaptive3d/path.rs:1302` same loop, reach | `reach.iter().any(contains_point)` | `Vec<IndexedPolygon>` before the loop |
| `adaptive3d/path.rs:580` `rest_ceiling_keeps_doc` | same `.any` | same `Vec<IndexedPolygon>` |
| `adaptive3d/path.rs:622` `tool_reach_cells` | same `.any` | same `Vec<IndexedPolygon>` |

Every other `contains_point` caller stays. `contains_point_eps` (polygon.rs:353) stays.
No legacy path: the three adaptive loops lose their direct `contains_point` calls.

## 3. Edit list (in order, a gate after each step)

Each gate runs through `scripts/cargo_lane.sh`, under `timeout`.

1. `polygon.rs`: extract `crosses`; `point_in_polygon` calls it. No other change.
   - Gate: `cargo test -p rs_cam_core -q --lib polygon`.
2. `polygon.rs`: add `RingSlabs`, `PolygonSlabs`, `IndexedPolygon` (2.2, 2.3, 2.4).
   Add the sentry module `g_raycastslab` (Section 4) in the same step.
   - Gate: `cargo test -p rs_cam_core -q --lib g_raycastslab`, then `--lib polygon`.
3. `geometry/region_set.rs`: the `OnceLock` field, the hand-written `Debug`, the new `contains`.
   - Gate: `--lib region_set`; `--lib g_raycastslab`; the geometry folder sentries
     (geometry/CLAUDE.md); the scallop sentries (finish/CLAUDE.md).
4. `adaptive3d/path.rs`: the three loops (2.5).
   - Gate: `--test adaptive3d_boundary_clip_leaves_no_phantom_stock_g_boundaryphantom`
     and the other sentries in `adaptive3d/CLAUDE.md`.
5. Wide gates: `cargo test -p rs_cam_core -q --lib`; `cargo test -p rs_cam_viz -q --lib`;
   `cargo test -p rs_cam_mcp -q`; the full clippy line of the root `CLAUDE.md`.
6. Bench (lead): `~/.cache/rs_cam_simperf/bench.sh` with `BASE=band/wlwin`, the
   profiling build of `gates.sh` lines 9-12, on an idle machine.
   - Gate: `job.nc` byte-identical to `~/.cache/rs_cam_simperf/mesh/lead_01/job.nc`
     (`cmp`), the compare prints IDENTICAL, two runs.
   - Gate on the window wall, read from the stage lines of the log (not on one symbol):
     - Z-level window ("Surface heightmap complete" to "Z levels computed"):
       now 1.20 s [M prof2]. It must be at most 1.20 - 0.8 x 1.08 = 0.34 s.
     - Tier-1 toolpath window ("Scallop rings generated" to "Scallop toolpath complete",
       index 5): now 1.86 s [M prof2]. It must be at most 1.86 - 0.8 x 1.75 = 0.46 s.
   - Reason: after the edit, the samples move from `contains_point` to the new
     symbols. A gate on `contains_point` alone passes even if the new query is slow.

## 4. The sentry and the injections

Sentry: a `#[cfg(test)] mod g_raycastslab` inside `crates/rs_cam_core/src/polygon.rs`.
The types are `pub(crate)`, so a file under `tests/` cannot see them. Run it with
`cargo test -p rs_cam_core -q --lib g_raycastslab`.

1. A frozen test-local copy of today's `point_in_polygon` and `contains_point` is the
   oracle. Copy the text from polygon.rs:1888-1908 and :301-309 at the base commit.
   The copy inlines the crossing expression; it does not call `crosses`.
2. A seeded generator (the seed is in the failure text) makes rings with:
   holes; horizontal edges; collinear runs; duplicate vertices; rings of 0, 1, 2 and 3 points;
   one NaN x, one NaN y, one infinite coordinate; thin spikes (one tall edge).
3. Query points: every vertex; points at each vertex y with x left, on and right of
   each vertex; random points in the box grown by one box width; NaN and infinite points.
4. Assert `PolygonSlabs::contains == oracle contains_point`, `RingSlabs::contains ==
   oracle point_in_polygon`, and `RegionSet::contains == oracle any` for each point.
5. Assert the entry total `<= 3n + 3 + k * m` for every ring (2.3 step 8).

Injections (each must go red with `--lib g_raycastslab`; the implementer runs each
and reports the red line):

1. Build: leave out the slab of `max(pi.y, pj.y)` (range `..` in place of `..=`).
   Red on a query at a vertex y.
2. `slab_of`: clamp to `slab_count - 2`. Red on a query in the top slab.
3. `PolygonSlabs::contains`: skip the hole test. Red on a point in a hole.
4. `crosses`: `>=` in place of the first `>`. The frozen oracle goes red; the
   shared helper alone cannot catch it.
5. `RegionSet::contains`: use the slabs of region 0 for every region. Red on a point
   in region 1.
6. Control (must stay GREEN): put NaN-y edges into slab 0 in place of the skip.
   If it goes red, the proof item 2.3 step 3 is wrong: stop.

## 5. Stop rules

- Stop if a gate is red. Report the red gate before any edit.
- Stop if `job.nc` differs in one byte. Do not tune; report.
- Stop if a window wall of step 6 is above its limit.
- Stop line: if the measured saving is under 1.0 s of `generate_s` (two idle runs),
  revert Stage 1. Bench noise is 0.3 to 0.8 s [M GEN_DROPCUTTER_REPORT.md §10].
- Do not touch `surface/dropcutter.rs` or `tool/mod.rs` in Stage 1.
- Do not add a cache to `Polygon2`. Do not change a `contains_point_eps` caller.

## 6. Stage 2 (conditional; do not start without the probe)

Design: a zero profile floor for the flat end mill, so that `drop_over_candidates`
runs the seed probe for it too.

- `FlatEndmill::profile_floor` returns `ProfileFloor::Off` (tool/flat.rs:34) [C],
  so `drop_over_candidates` leaves the threshold at `NEG_INFINITY` (dropcutter.rs:63-87) [C].
- A flat end mill has `h(rho) = 0` on the disc. A floor `h >= 0` is
  `ProfileFloor::Line { tan_alpha: 0, offset: 0 }`, and the `can_raise` proof
  (tool/mod.rs:259-300, items 1-4) holds with `L = 0` [I].
- Gain needs a seed threshold above the G3-pass triangles. Report §11 gives, for
  floor-Off shapes: 842.4 candidates, 47.2 G3-pass, 47.2 evaluated per query
  [M GEN_DROPCUTTER_REPORT.md §11]. No count says how many would fall below a seed.
- Gate before any code: a counter run that shows evaluated per flat query drops by 50 %
  or more, and a `perf record -g` run that names the serial adaptive drop caller.
- Bound: the adaptive window is serial (1.1 busy threads) and holds 1108 samples
  in 5.22 s [M prof2]. The flat drop and edge symbols there are 257 samples, about 1.3 s.
  The derived gain at 47.2 to 15 evaluated is about 0.86 s [I].
- Stop line for Stage 2: under 1.0 s derived from the probe counters: do not start.

## 7. Operator questions

1. The summary window (40.98 to 43.75 s, the depth gate and `reachable_floor`
   diagnostic) is outside `generate_s` but holds about 7.5 % of the samples [M prof2].
   Is it in the scope of this campaign?
2. Do you allow one `perf record -g` run on the bench to attribute the serial
   flat drop in the adaptive window? Stage 2 cannot be ranked without it.

## Evidence (for the lead)

### E1. Method of the window split

- Source: `~/.cache/rs_cam_simperf/prof2/perf.data` (dumped with `perf script`),
  `stdout.log`, `top_self.txt` [M]. The run is 43.806 s on 24 CPUs at `-F 199`,
  without call chains. The stage times are in `stdout.log`, not in `stderr.log`.
- `generate_s` = 24.344865443 s, `carve_s` = 5.30012395 s, `simulate_s` = 10.292952522 s
  (stdout.log, line "generation plan counts") [M].
- Clock: log uptime = perf time - 223760.604 s [M, matched on the stage lines].
- Windows are the gaps between consecutive stage lines of stdout.log (table E2).
- Wall-equivalent seconds of a symbol in a window = window wall x (symbol samples / window samples).
- Busy threads = window samples / (199 x window wall).
- Conversion to `generate_s`: in a window with about 1 busy thread, wall-eq s = seconds of
  `generate_s`, one to one. In a parallel window, a removed symbol frees CPU but the
  wall falls only if the critical thread loses it; that share is not derivable without
  call chains, so I count it as an upper bound only.
- Windows `carve1` and `carve2` are `carve_s`, not `generate_s`. The summary window
  40.98-43.75 s is after `generate_s`. I exclude all three from the saving.
- Script: `/tmp/claude-1001/s/707812270604/scratchpad/g2w/win.py` (scratchpad; not kept).

### E2. Phase split of `can_raise`, `query_rect_into`, `contains_point` [M prof2]

Counts are samples; the value after `=` is wall-equivalent seconds.

| Window (log s) | Stage | Wall s | Busy | Samples | `can_raise` | `query_rect_into` | `contains_point` | Caller attributed? |
|---|---|---|---|---|---|---|---|---|
| 0.51-1.89 | rough: surface heightmap | 1.38 | 16.6 | 4558 | 878 = 0.27 | 1078 = 0.33 | 0 | yes (heightmap drop) |
| 1.89-3.09 | rough: Z levels | 1.20 | 1.1 | 259 | 0 | 0 | 234 = 1.08 | partly (E3) |
| 3.09-8.31 | rough: adaptive walk | 5.22 | 1.1 | 1108 | 115 = 0.54 | 201 = 0.95 | 0 | no (many drop callers) |
| 8.31-12.53 | carve 1 | 4.22 | 8.4 | 7091 | 6 | 19 | 6 | excluded |
| 12.53-12.78 | tier 0: plan | 0.25 | 8.1 | 401 | 112 = 0.07 | 55 = 0.03 | 1 | no |
| 12.78-13.58 | tier 0: rings | 0.80 | 19.7 | 3131 | 1025 = 0.26 | 310 = 0.08 | 16 = 0.00 | yes (ring drop) |
| 13.58-13.72 | tier 0: toolpath | 0.14 | 1.5 | 41 | 6 = 0.02 | 2 = 0.01 | 25 = 0.09 | yes (`keep_point`) |
| 13.72-14.08 | tier 0: link | 0.36 | 1.1 | 79 | 10 = 0.05 | 2 = 0.01 | 1 | no |
| 14.08-15.87 | carve 2 | 1.79 | 11.7 | 4173 | 0 | 0 | 0 | excluded |
| 15.87-17.56 | tier 1: plan | 1.69 | 6.9 | 2330 | 951 = 0.69 | 359 = 0.26 | 67 = 0.05 | no |
| 17.56-21.70 | tier 1: rings | 4.14 | 5.2 | 4295 | 1763 = 1.70 | 518 = 0.50 | 499 = 0.48 | partly |
| 21.70-23.56 | tier 1: toolpath | 1.86 | 1.1 | 389 | 0 | 0 | 367 = 1.75 | yes (`keep_point`) |
| 23.56-27.69 | tier 1: link | 4.13 | 3.6 | 2930 | 255 = 0.36 | 120 = 0.17 | 6 = 0.01 | no |
| 27.69-29.81 | after tier 1 | 2.12 | 1.0 | 441 | 0 | 0 | 42 = 0.20 | no (beside `clearance_scan` 179, `maximal_inside_intervals` 102) |

Sums over the non-carve windows: `can_raise` 3.96 s, `query_rect_into` 2.34 s,
`contains_point` 3.66 s wall-eq. Of these, the serial share (busy below 1.6) is:
`can_raise` 0.61 s, `query_rect_into` 0.97 s, `contains_point` 3.12 s.
An earlier pass of this study used slightly different window edges and got 4.05 s,
2.37 s and 3.38 s; the order of the three does not change.

Stage 1 targets the Z-level (1.08 s) and the tier-0 and tier-1 toolpath windows
(0.09 s + 1.75 s): 2.92 s serial. With a residual of about 0.1 to 0.2 s for the
slab queries [I], the saving is about 2.7 s. The `contains_point` samples in the
tier-1 rings window (0.48 s, parallel) and after tier 1 (0.20 s, caller not found)
are not in the estimate.

### E3. What I could and could not attribute

- Z levels: the boundary clip at `path.rs:1296` runs for certain on the bench.
  `rest_ceiling_keeps_doc` (`path.rs:580`) runs only if `capped < anchor`
  (path.rs:1379-1383) [C]. The split between the two is NOT attributable without call
  chains. Both sites change in Stage 1, so the estimate does not depend on the split.
- `tool_reach_cells` (path.rs:603-626) does not run on the bench: `PriorStockTops::read`
  needs `level_contour`, and the fixture sets no `contour_each_level` (default false,
  operation_configs.rs:2034) [C, fixture `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`].
- The Z-level window holds no `subtract_above` or offset symbol; only `SlopeMap::from_z_grid`
  (3) and `adaptive_3d_segments_probed` (2) [M].
- Cost per call [I]: the 3D Rough tool is a 6.0 mm end mill, the cell is
  `tool_radius / 6.0` = 0.5 mm (path.rs:1092), and the stock is 110 x 110 (fixture),
  so about 220 x 220 = 48,400 calls. 1.08 s / 48,400 = about 22 us per call.
  That fits a silhouette ring of 1000 or more vertices (`SILHOUETTE_CELL_SIZE = 0.5`,
  geometry/boundary.rs:1081, then the 1.0 mm offset).
- Tier-1 toolpath: `keep_point` -> `region_ok` -> `RegionSet::contains`
  (finish/scallop/research.rs:503-514) [C]. The MidSteep branch is continuous
  (`band_kernels.rs:176`); it calls `keep_point` on the full ring twice
  (`closest_kept_point_idx`, ring_generation.rs:795-808, and `split_run_ranges`,
  research.rs:608-612) and again on connector points (:633) [C].
  Tier 1 has 14 regions at a 0.25 mm cell, dilated 2 mm (stdout.log) [M].
- The adaptive walk window (serial, 5.22 s) holds the flat drop: `query_rect_into` 201,
  `can_raise` 115, `drop_cutter_can_contact` 109, flat edge 126, flat drop 86, flat facet 45
  samples [M]. The caller is one of many `point_drop_cutter` sites in adaptive3d
  (path.rs:1853, :2188, :2209, entry_ramp.rs:132 and others) [C]. Not attributable.

### E4. Candidates a to f (the brief's list)

| Id | Candidate | Exact? | Derived saving | Verdict |
|---|---|---|---|---|
| a | per-triangle record at index build (bbox max z, acceptance margin, sliver flag), so `can_raise` reads an array, not `face.v` in `point_acceptance` (mesh.rs:920-939) | yes: the same arithmetic on the same values | upper bound: all `can_raise` 3.96 s wall-eq, serial share 0.61 s; the real gain is a cache share, not derivable from flat samples | fold into b |
| b | per-cell bound in `SpatialIndex`: `CellBound` (max z, union of the margin-grown boxes, all-`Within` flag), test `can_skip_cell` beside `can_raise` | yes: the bar only rises in a pass, so the start bar is safe; an evaluated triangle never lies only in a skipped cell, so the cell-major first-occurrence order of `query_rect_into` (bitset dedup, mesh.rs:783-831) stays for the survivors | bound: `query_rect_into` + `can_raise` = 6.3 s wall-eq, serial share 1.58 s; the fraction of skipped cells is unknown | defer behind a counter probe; it needs the seed probe before the query (a new `with_query_cells`) |
| c | a tighter query rect from the reach at the threshold height | yes in principle: the seed threshold is known before the query, and the rect radius from the global max z, the floor inverse and the largest margin bounds every skip | smaller than b: b uses the max z per cell, c only the global max z | subsumed by b |
| d | the threshold of the previous query as a start bound | NO: it is not a proven lower bound at the new point | - | reject; the previous winning triangle as one more seed is exact but small |
| e | a floor for the flat end mill and the ball | yes (2.3 of `can_raise`, L = 0 for flat) | ball: 0 on the bench (no ball tool). Flat: needs a seed threshold, about 0.86 s [I] | Stage 2, behind a probe |
| f | `Polygon2::contains_point` hot callers: a grid or a row scan | yes: the y-slab index (2.4 item 3) is a row scan per slab with the same crossing expression | 2.92 s serial in scope, about 2.7 s after the residual [I] | DECIDED, Stage 1 |

### E5. Alternatives to the slab index

- Per-ring keep mask in scallop (compute `keep_point` once per ring point):
  exact, the predicate is pure. It saves the duplicate calls only, about 0.88 s [I].
  It leaves the Z-level window as it is.
- Per-row intercept list in the adaptive grid loops: exact (each intercept uses
  the same `point.y`), but it is a second ray-cast owner and does not help scallop.
- Rayon over the grid loops: exact, but it moves the work to other threads; total CPU stays.
- The 2D `EdgeGrid` (geometry/edge_grid.rs): it is THE edge grid of the distance field
  and the clip, with `MAX_DIM` / `MAX_CELLS` caps; a ray cast through it needs a
  harder exactness proof than one y-slab. Rejected.

### E6. Risks

- A `RegionSet` built for a few queries (for example `band_kernels.rs:433`, one
  region per cell) pays the build, at most about 3n entries, at its first query.
  That costs a few ray casts [I]. The build is lazy, so a set with no query pays nothing.
- A cloned `RegionSet` clones its `OnceLock`. The index stays correct, because the
  regions do not change.
- The after-tier-1 window (0.20 s `contains_point`) runs beside `clearance_scan` and
  `maximal_inside_intervals` (geometry/boundary.rs); its caller is not in Stage 1.
