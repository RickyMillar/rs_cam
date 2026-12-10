# Waterline ring direction: design (2026-12-11)

Author: rs-cam-designer agent, read-only, HEAD `be80c5d45`. No cargo ran.
Marks: [C] read in the code, [M] measured in a campaign file, [I] inferred.

## 1. Recommendation (five lines)

1. Orient the waterline weave: every segment keeps the blocked side (the material) on its RIGHT; chain by global lattice edge id, not by eps.
2. With an M3 spindle, material on the right is climb; so the raw weave is climb for a boss ring, a hole ring and a split run alike.
3. Add `climb: bool` (the Pocket/Profile/Bore owner type) to `WaterlineParams`, `WaterlineConfig` and `UnifiedFinishConfig` (`waterline_climb`); `false` reverses the ring and keeps its start.
4. Order: orient, bless, then the run sort (byte-equal to the oriented reference), then the window (byte-equal to the sort step).
5. The default (climb or conventional) is an operator question; the repo has no waterline source; until the ruling the implementer uses `true`, the repo convention.

## 2. The decided design

### 2.1 One convention, one owner

- The rule: "a weave segment runs with the blocked node side on its right".
  Owner: `geometry/marching_squares.rs`, a new `pub(crate) const
  ORIENTED_CASES`, DERIVED at compile time from `MS_CASES` by a `const fn`
  (no second hand-typed table).
- The rule "climb = material on the right of the travel, M3 spindle". Owner:
  the doc of `ops::waterline::in_cut_order` (new). The same sentence already
  stands in `BoreConfig.climb` (`compute/operation_configs.rs:658-660`) [C].
- The rule "a ring starts at `p1` of its first segment in row-major cell
  order". Owner: the new chainer `chain_oriented` (doc). It is a ring-only
  rule: it reads integer cell indices, not floats.
- `MS_CASES` and `chain_segments` stay as they are. Their other callers do
  not move: `contour_extract::ms_bool_segments` (the adaptive3d slice grid,
  `adaptive3d/clearing.rs:2566` `marching_squares_bool_grid`),
  `geometry/boundary.rs:1228` (silhouette), `finish/scallop_isofield.rs`
  (73-74, 461, 517) [C].

### 2.2 Types and functions

In `geometry/marching_squares.rs`:

```rust
/// The cases of `MS_CASES`, each pair turned so that the blocked corners
/// (and the saddle centre, which counts as inside) lie on the RIGHT of
/// p1 -> p2. Derived from MS_CASES; never typed by hand.
pub(crate) const ORIENTED_CASES: [[Option<(u8, u8)>; 2]; 16] = orient_all(&MS_CASES);

/// The side test of one pair in one case. The test corner is the corner
/// that the two edges cut off (L-B: bl, B-R: br, R-T: tr, T-L: tl); for an
/// opposite pair (L-R, B-T) it is bl. The pair keeps its order when
/// "corner is blocked" equals "corner is right of p1 -> p2".
const fn orient_pair(case: u8, a: u8, b: u8) -> (u8, u8);
const fn orient_all(cases: &[&[(u8, u8)]; 16]) -> [[Option<(u8, u8)>; 2]; 16];
```

The result, for the review only (the code derives it) [I, derived in
Evidence E1]: cases 1, 2, 3, 4, 6 keep their pair; cases 5, 7, 8, 9, 10, 11,
12, 13, 14 reverse each pair.

In `geometry/contour_extract.rs`:

```rust
/// One lattice edge: `Horizontal { row, col }` joins node (row, col) and
/// (row, col + 1); `Vertical { row, col }` joins (row, col) and (row + 1, col).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum LatticeEdge { Horizontal { row: usize, col: usize }, Vertical { row: usize, col: usize } }

/// One oriented weave segment with the lattice edges of its two ends.
struct OrientedSegment { from: LatticeEdge, to: LatticeEdge, p1: P2, p2: P2 }

/// `fiber_marching_squares` changes to push `OrientedSegment`s from
/// `ORIENTED_CASES`. Cell (r, c): LEFT = Vertical{r, c}, RIGHT =
/// Vertical{r, c+1}, BOTTOM = Horizontal{r, c}, TOP = Horizontal{r+1, c}.
fn fiber_marching_squares(..) -> Vec<OrientedSegment>;

/// Chain by topology. On a bool grid each crossed edge holds one crossing
/// point, one segment that ends on it and one that starts on it, so the
/// successor of a segment is the ONE segment whose `from` is its `to`.
/// No eps, no float hash. Rings come out in the push order of their first
/// segment and start at its `p1`. Then remove each point that is
/// bit-equal to the point before it (and a last point equal to the first).
/// A chain whose successor is missing (an edge on the grid border; the pad
/// makes this unreachable) stays open: `debug_assert!` plus the open chain,
/// started at its segment with no predecessor.
fn chain_oriented(segments: &[OrientedSegment]) -> Vec<Vec<P2>>;
```

`weave_contours` (contour_extract.rs:34-63) calls `chain_oriented` in
place of `chain_segments`. Its doc states the convention: "material on the
right; a boss ring is clockwise, a hole ring counter-clockwise".

In `ops/waterline.rs`:

```rust
pub struct WaterlineParams { ..., /// true: climb with an M3 spindle
    pub climb: bool }

/// THE waterline cut-order rule. The weave gives material on the right,
/// which is climb with an M3 (clockwise) spindle. `climb == false`
/// reverses the ring and rotates it by one, so the ring keeps its first
/// point: [p0, pn-1, .., p1].
fn in_cut_order(contour: Vec<P3>, climb: bool) -> Vec<P3>;
```

`waterline_level_rings` (531-643) calls `in_cut_order` on each contour
BEFORE `split_runs` (611-616) and before `floor_contour`. Thus a split run,
a whole ring and a helical chain all inherit one direction. No later stage
reverses a fragment [C: GEN_PUSHCUTTER_REPORT section 10(a)].

### 2.3 The parameter (decision and reason)

- Decision: a parameter, `climb: bool`. Reason: the operator said "we
  cannot assume the existing cut profile is the best" (brief, 2026-12-11).
  A fixed rule repeats that assumption.
- Owner type: `climb: bool`, as `PocketConfig.climb` (operation_configs.rs
  991), `ProfileConfig.climb` (1087) and `BoreConfig.climb` (660) [C].
  Not `CutDirection` (`finish/ramp_finish.rs:45`): its `BothWays` variant
  has no meaning for a ring, and a type with an invalid state breaks the
  type rule. Do not call `ops::profile::profile_ring`: it reverses by
  winding for a CCW input (`ops/profile.rs:557`), but the waterline rule
  reads the material side, which differs for a boss and a hole.
- `WaterlineConfig.climb`: `#[serde(default = "default_waterline_climb")]`,
  `#[param(help = HELP_WATERLINE_CLIMB)]`, as the `helical` field
  (operation_configs.rs:2076-2119) [C]. A file without the key loads the
  default. No migration warning: no old key exists.
- `UnifiedFinishConfig.waterline_climb`: the same type and default. The name
  says that only the VerySteep (waterline) band reads it. It reaches
  `band_kernels.rs:118` `WaterlineParams { .. }`.
- Why the emitter does not own it (`toolpath.rs:468-471` asks for that):
  open runs go through `emit_path_segment_with_intent`, not
  `emit_closed_contour_with_intent`, and the waterline emits
  `RingMaterial::NotStated` (waterline.rs:667-679). The direction must act
  before the split, so its owner is in the op.

### 2.4 The other weave consumers (they move with the weave)

- `finish/ramp_finish.rs`: `CutDirection::Climb` means "do not reverse"
  (910-925) [C]. With material on the right, that is now a TRUE climb for
  every ring. Today it is climb only for a boss ring (Evidence E2) [I].
  No code change; add a sentry (section 4).
- `finish/steep_shallow.rs:200` and `adaptive3d/clearing.rs:2230`
  (`waterline_cleanup`, run at the last level of each adaptive3d op,
  `adaptive3d/path.rs:1665-1676`) [C]: no direction field. Their hole rings
  turn to climb; their boss rings keep their direction (Evidence E2) [I].
- The window patch edits `adaptive3d/clearing.rs` and
  `compute/execute/finish_raster.rs` only to pass `window: None`
  (`pcw/step3_full.patch` lines 1-34) [C].

### 2.5 The run order and the window (last)

- The sort `run_order_key` and `GridScope` come from `pcw/step3_full.patch`
  (lines 140-240), unchanged. The sort acts only on AroundBoundary levels.
- The old proof "step 2 IDENTICAL to `band/full4b`" [M] is STALE after the
  orientation step: run starts move, so the sort can reorder runs. The sort
  step gets its own byte gate against the new oriented reference.
- With one direction rule, a window run and a whole-grid run are the same
  point sequence (Evidence E3) [I]. The window step is then byte-equal.

## 3. Edit list, in order, with a gate after each step

Gate commands: see `crates/rs_cam_core/CLAUDE.md` and `ops/CLAUDE.md`. Use
`scripts/cargo_lane.sh` and `timeout`. Bench: the rivmap100 benchmark in
`planning/fixtures/`, as `GEN_PUSHCUTTER_REPORT.md` ran it.

S1. Oriented table. Add `orient_pair`, `orient_all`, `ORIENTED_CASES` to
`geometry/marching_squares.rs`. Lib tests:
`each_oriented_pair_has_the_material_on_its_right` (all 16 cases: a point
a quarter cell to the right of the segment midpoint lies on the blocked
side; saddles use the centre-inside convention) and
`the_oriented_table_has_the_pairs_of_ms_cases` (unordered pairs equal).
Gate: `--lib geometry::marching_squares` green. No output moves.

S2. Directed chainer. `LatticeEdge`, `OrientedSegment`, `chain_oriented` in
`geometry/contour_extract.rs`; `fiber_marching_squares` and `weave_contours`
use them. Lib tests:
`a_boss_ring_and_a_hole_ring_run_with_the_material_on_the_right` (3x3 grids
of Evidence E1, the field and its complement);
`a_ring_on_lattice_nodes_keeps_its_direction` (the pedestal, sampling 0.5,
walls on nodes, z 5.0: the case that gave CCW, `pcw/step3_lib.log` [M]).
Gate:
- `--lib geometry::contour_extract ops::waterline` green;
- the undirected-segment multiset of every level equals HEAD (instrument
  test, section 6.1);
- the counter `reversed_rings` and `split_or_joined_rings` (section 6.1)
  written for the opgolden model, the pedestal and the rivmap100 VerySteep
  levels. This is the share of loops that the rule changes.

S3. Bless. Run the proof script (section 6). Then
`RS_CAM_BLESS_OPGOLDEN=1` for the opgolden, the perf golden bless for the
3D metrics, and a new bench reference `band/wldir` (do not overwrite
`band/full4b`). Gate: the proof script passes every pre-registered rule;
the lead reads the drawn rings of `waterline/fresh` and `unified_finish/fresh`.

S4. Direction parameter. `WaterlineParams.climb`, `in_cut_order`,
`WaterlineConfig.climb`, `UnifiedFinishConfig.waterline_climb`, every
`WaterlineParams { .. }` literal (finish_raster.rs:316, band_kernels.rs:118,
waterline.rs:1301 and 1373, benches `hot_paths.rs:483`, tests listed in
Evidence E6). Surfaces: GUI row next to `helical`
(`rs_cam_viz/src/ui/properties/operations/surface_3d.rs:369-374`), the MCP
`set_toolpath_param` text (`rs_cam_viz/src/mcp_server.rs:1188`),
`FEATURE_CATALOG.md` Waterline and Unified Finish rows. Gate: the opgolden stays green with NO bless
(the S3 rows are the reference); the bench output is `cmp`-equal to
`band/wldir`; new sentry green; viz `--lib`, mcp, cli tests green. The
`gcode_hash` hashes the exported program (opgolden doc, lines 69-71). If it
moves, dump both programs with `RS_CAM_OPGOLDEN_DUMP_GCODE` and show that
only header lines differ; then bless `gcode_hash` alone with
`RS_CAM_BLESS_OPGOLDEN_FIELDS=gcode_hash`. `moves_hash` and `spans_hash`
must not move.

S5. Sort. Apply `FiberGrid`, `GridScope`, `run_order_key` and the
`runs.sort_by(run_order_key)` lines of `pcw/step3_full.patch` WITHOUT the
window (`window` stays `None`). Gate: bench byte-equal to `band/wldir`;
opgolden unchanged. If not byte-equal: the sort reorders; stop (section 5).

S6. Window. Apply the rest of `pcw/step3_full.patch` (`NodeWindow`, the
windowed push). Gate: bench G-code `cmp`-equal to S5 and simulation
sha256 equal; `a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow` green.
The patch test `a_sorted_level_keeps_its_run_set` compares sorted against
unsorted runs of one weave; under the window it compares two weaves, so
rewrite it as "window runs == sorted whole-grid runs" or delete it in
favour of `g_pcwindow`.

S7. Timing. Measure S5 against S6 under low load (the step 3 timings of
the report are invalid, `GEN_PUSHCUTTER_REPORT.md` "load was high" [M]).

## 4. Sentry and injections

New sentry (integration, light, no heavy-tests):
`a_waterline_ring_cuts_with_the_material_on_the_right_g_wlclimb`.
- Fixture: a flat end mill (exact Minkowski offset), a block with a boss
  and a pocket, sizes off the 0.5 lattice; one level that cuts both.
- Material test, independent of the weave: for each fed segment, the
  point at a quarter `sampling` to its right lies in the analytic blocked
  set (box grown by the tool radius) when `climb == true`, and outside it
  when `climb == false`.
- Cases: whole grid; a boundary region that splits both rings (open runs);
  `helical` on and off; `climb` true and false (the first point of a ring
  is equal for both).
- A Ramp case: `ramp_finish` with `CutDirection::Climb` on the same block
  passes the same material test.

Injections (each must go red; run each, record the red, revert):
1. Swap one pair of `ORIENTED_CASES` back (for example case 11 to
   `(RIGHT, TOP)` by an override): S1 table test red; `g_wlclimb` red on the
   pocket ring.
2. Let `chain_oriented` accept a successor whose `to` matches (a reversed
   match): `a_ring_on_lattice_nodes_keeps_its_direction` red.
3. Invert `in_cut_order` (reverse when `climb`): `g_wlclimb` red.
4. Drop the `rotate_right(1)` after the reverse: the `g_wlclimb` start-point
   assertion red.
5. Reverse Ramp's `CutDirection::Climb` mapping: the Ramp case of
   `g_wlclimb` red.
6. Drop `runs.sort_by(run_order_key)` in S6: `g_pcwindow` red.

## 5. Stop rules

- Stop at S2 when the undirected-segment multiset of any level differs from
  HEAD. The table derivation is then wrong.
- Stop at S2 when a ring of HEAD is neither equal nor reversed (cyclically)
  in the new output and is not in a named degenerate split/join.
- Stop at S4 when `moves_hash` or `spans_hash` of any row moves, or when a
  `gcode_hash` change is more than header lines.
- Stop at S3 when a rule of section 6.2 fails. Do not bless a row by hand.
- Stop at S5 or S6 at the first byte difference. Report; do not adjust.
- Stop when an injection stays green. Report the injection and the test.
- Stop and ask when the operator rules conventional as the default: the
  default then moves every boss ring, and the bless of S3 needs a new
  pre-registration.

## 6. Bless proof plan (pre-registered)

### 6.1 Before the dressups (exact)

An instrument test (kept, `#[ignore]` with an env switch to write JSON,
in an integration binary behind `heavy-tests`, because it loads the
rivmap100 fixture) runs on each level of: the opgolden model, the pedestal, the
rivmap100 VerySteep levels. For each level it builds both:
- HEAD path: `MS_CASES` segments, `chain_segments`;
- new path: `ORIENTED_CASES` segments, `chain_oriented`.
It asserts:
- the undirected segment multisets are equal (bit-equal endpoint pairs);
- each HEAD ring maps to a new ring that is equal, or equal reversed, as a
  cyclic sequence (after the bit-equal dedup);
- each other ring is in a named list of degenerate splits or joins.
It writes the counters: `rings`, `reversed_rings`, `split_or_joined_rings`.

### 6.2 After the dressups (per opgolden row and bench)

Rows that may move: `waterline/{fresh,rest}`, `unified_finish/*` (5 rows),
`steep_shallow/*` (4), `ramp_finish/*` (3), `adaptive3d/*` (4; the cleanup
runs at the last level) [C: `tests/fixtures/op_golden_g_opgolden.toml`].
Every other row must stay byte-equal.
For a row that moves:
- `bbox_min`, `bbox_max`, `rapid_count`: equal;
- `cutting_length_mm`: equal within 1e-3 relative (decision, set here,
  before the run: the arc fit and the floor work greedily from the start,
  so the length after them is not exact) [I];
- `moves_hash`, `spans_hash`, `gcode_hash`, `linear_count`, `arc_count`,
  `move_count`: may move;
- link moves: the count of links per level is equal, and each link end
  moves by at most one cell diagonal (`sampling` times the square root of
  2), because a ring start moves at most from one edge of its first cell to
  the other edge (Evidence E2) [I].
- Simulation (bench): the removed volume per toolpath is equal within the
  same 1e-3 relative; the sha256 is expected to move [I].

## 7. Operator questions

1. The waterline default: climb (`true`) or conventional (`false`)? The repo
   holds no waterline source (Evidence E5). Facts for the choice: every
   other direction field defaults to climb (Pocket, Profile, Bore,
   RampFinish) [C]; with climb, the boss rings of every waterline op keep
   their direction today and only the hole rings turn [I]. `steep_shallow`,
   the adaptive3d `waterline_cleanup` and Ramp read the raw weave, so they
   cut climb whatever this default is. With a conventional default, the
   waterline op and the weave consumers disagree [I].
2. Expose `waterline_climb` on `unified_finish` (the decided design), or
   let the VerySteep band take the `WaterlineConfig` default with no field?

## Evidence (for the lead)

### E1. What the code does today

Code path [C]:
- `contour_extract.rs:112-152` `fiber_marching_squares`: cells row-major
  (row r = X-fiber index, y up; column c = Y-fiber index, x right);
  `bl = grid[r][c]`, `br = grid[r][c+1]`, `tr = grid[r+1][c+1]`,
  `tl = grid[r+1][c]`; `pts = [left, bottom, right, top]`; a segment is
  `(pts[a], pts[b])` from `MS_CASES` (`marching_squares.rs:105-122`).
- `MS_CASES` is not oriented: case 1 and case 14 both give
  `(LEFT, BOTTOM)`; 4 and 11 give `(RIGHT, TOP)`; 3 and 12 `(LEFT, RIGHT)`;
  6 and 9 `(BOTTOM, TOP)`; 2 and 13 `(BOTTOM, RIGHT)`; 7 `(TOP, LEFT)` and
  8 `(LEFT, TOP)`.
- `chain_segments` (`marching_squares.rs:154-238`) starts a ring at the
  first unused segment in push order, `chain = [p1, p2]` (184), grows only
  at the tail, and accepts the next segment by EITHER end within
  `CHAIN_EPS` (213-214), first hit in HashMap and 3x3 order.

Material side of each `MS_CASES` pair, p1 -> p2 [I, by the right-normal
test on the unit cell]: RIGHT in cases 1, 2, 3, 4, 6; LEFT in cases 5 (both
segments), 7, 8, 9, 10 (both), 11, 12, 13, 14.

The sense of a ring [I]. Let r0 be the lowest cell row of a ring and c0 its
leftmost cell in that row. A segment of the ring in row r0 cannot use a
BOTTOM edge (the ring would then also cross row r0-1), and the cell c0
cannot use its LEFT edge. So the first segment uses RIGHT and TOP only: case
4, case 11, or the second pair of case 10. All three are `(RIGHT, TOP)`:
the travel goes up and left at the lower-left of the ring, which is
clockwise. So in the generic case EVERY waterline ring is clockwise.

Worked examples (nodes at integer x = c, y = r; crossings at edge
midpoints for the drawing):
- Boss ring: 3x3 nodes, only (1,1) blocked. Push order: cell (0,0) case 4
  `(1,.5)->(.5,1)`; cell (0,1) case 8 `(1,.5)->(1.5,1)`; cell (1,0) case 2
  `(.5,1)->(1,1.5)`; cell (1,1) case 1 `(1,1.5)->(1.5,1)`. Chain:
  `(1,.5) (.5,1) (1,1.5) (1.5,1)`: bottom, left, top, right = clockwise.
  Material inside = on the right = CLIMB.
- Pocket wall (hole) ring: the complement, only (1,1) free. Cell (0,0) is
  case 11, the same pair `(RIGHT, TOP)`; every cell gives the same pair as
  above. The same clockwise ring, but the material is outside = on the
  left = CONVENTIONAL.
- Open run at the region edge: the hole ring above with a region that
  keeps x >= 1 keeps indices 0, 2, 3. `split_runs` Closed
  (`geometry/point_runs.rs:65-96`) joins across the seam: run
  `(1,1.5) (1.5,1) (1,.5)` keeps the ring direction, and is pushed last
  [C]. An open run at the GRID edge does not occur: the grid pad of one
  `sampling` keeps the border nodes free (`waterline.rs:1183-1196`) [C].
- When the sense flips [I]: (a) the window: a hole ring cut by the window
  edge becomes a boss-like piece that the free ring closes; the piece is
  clockwise with material on the right, the whole ring clockwise with
  material on the left, so the same wall runs the other way. (b) lattice
  coincidence: an interval end on a node gives bit-equal crossing points on
  two edges and zero-length segments; `chain_segments` then takes the first
  eps hit and can run backwards. The pedestal at z 5.0 shows (b): the
  whole-grid boss runs at x = 8.0 go y -3.0 -> 4.5 and at x = -8.0 go
  y 3.0 -> -2.5 (counter-clockwise), the window runs the reverse
  (`~/.cache/rs_cam_simperf/pcw/step3_lib.log`) [M].
- The share that a fixed climb rule changes: all hole rings plus the
  degenerate rings. No campaign file counts it. Counter: `reversed_rings`
  (section 6.1, gate S2).

### E2. Climb and conventional for a ring

- M3 turns clockwise seen from above. The spindle word is fixed: the emitter
  writes `"M3 S{rpm}"` (`gcode/emitter.rs:239`, `Statement::SpindleSet` arm)
  and each post preamble writes `M3 S{spindle_rpm}` (`gcode/emitter.rs:555`,
  `gcode/post.rs:687`). A search of `gcode/`, `machine/` and `compute/` for
  `M03|M04|M4|spindle_dir|reverse_spindle` finds no spindle direction field
  [C]. If a later change adds M4, the rule of section 2.1 must read it. Climb puts the wall on the right of the
  travel: `BoreConfig.climb` doc (`operation_configs.rs:658-660`, "the wall
  is on the right of the travel (a climb cut with a clockwise spindle)")
  [C].
- Formula: signed area A (A > 0 counter-clockwise), s = +1 for material
  inside, s = -1 for material outside. Climb <=> sign(A) * s < 0. With the
  oriented weave, "material on the right" holds by construction for every
  segment, so the formula is not needed at run time, and it also covers
  open runs, which have no area.
- Where the code knows the blocked side: the bool node grid
  (`build_boolean_grid`, `contour_extract.rs:70-95`, a node is blocked when
  both fibers are blocked) [C]. The case index carries it per cell; today
  the table drops it.
- Ring starts: in the oriented weave a boss ring starts at the RIGHT point
  of its first cell (case 4 keeps `(R,T)`), a hole ring at the TOP point
  (case 11 becomes `(T,R)`). A hole ring start moves within one cell [I].

### E3. Window byte-equality with one rule [I]

Points inside the regions are the same `f64` in both grids (patch doc of
`waterline_contours_with_cancel`, `pcw/step3_full.patch` 413-420) [C]. With
material on the right, a wall piece runs the same way in both. `split_runs`
Closed joins at the seam, so a run inside the region is the same maximal
sequence; the floor (`drop_sub_minimum_segments`, `toolpath.rs:642-668`,
greedy from the run start) then gives the same points. A ring fully in the
region has the same first cell in both grids, so the same start. Only the
run order differs; the sort removes that.

The 12 against 16 points (item 5d) [M, `pcw/step3_lib.log`]: run 0 of the
window is the left run (12 points, x = -8.0, from y -2.5); run 0 of the whole
grid is the right run (16 points, x = 8.0, from y -3.0). The first-point sort
paired two different runs because the directions differ. It is not a floor
effect. No new minimum-segment floor is needed: with one direction the
floor input is equal.

### E4. Direction fields in `crates/rs_cam_core/src` [C]

| Op | Field | Type | Default | Line |
|---|---|---|---|---|
| Pocket | `climb` | `bool` | `true` | operation_configs.rs:991, 1044 |
| Profile | `climb` | `bool` | `true` | 1087, 1172 |
| Bore | `climb` | `bool` | `true` | 660, 721 |
| RampFinish | `direction` | `CutDirection` | `Climb` | 3282, 3317 |
| Waterline, UnifiedFinish, SteepShallow, Adaptive3d | none | - | - | - |

Not climb rules: `ScallopDirection`, `FaceDirection`, `SpiralDirection`,
`ProjectCurveDirection`, `RunDirection`, `BitCutDirection` (flute form,
`compute/tool_config.rs:165`), `StockCutDirection` (dexel).

### E5. References in the repository

- `CREDITS.md:529`: a chip-thickness formula for conventional cutting
  (Curti); no waterline direction default.
- `FEATURE_CATALOG.md:30` (Bore, "counter-clockwise for `climb`") and 170
  (Profile On keeps climb). No waterline direction claim.
- `planning/finishing_stack_review_2026-07.md:124` ("this is also where
  climb/conventional orientation should live ONCE"), 290 ("P3.4 waterline:
  ... no climb/conventional control").
- `GEN_PUSHCUTTER_REPORT.md` section 10. No other planning file ties
  waterline to climb or conventional (`rg -l` over `planning/`).
- So no repository source states a waterline default: operator question 1.

### E6. Blast radius

| Item | Moves? | Note |
|---|---|---|
| opgolden `waterline/*`, `unified_finish/*`, `steep_shallow/*`, `ramp_finish/*` | yes where a hole ring or a lattice coincidence occurs [I] | bless S3 |
| opgolden `adaptive3d/*` | possible: `waterline_cleanup` runs at the last level | bless S3 |
| other opgolden rows | no | must stay byte-equal |
| `perf_golden_sim_metrics` (3D, Waterline dome arm) | probably not: a dome gives boss rings [I] | the proof decides |
| `perf_golden_depth_fingerprints.json` | no waterline entry (`rg -c`) [C] | - |
| emission parity (`adaptive3d_emission_byte_parity`, boundary/interior parity) | possible through the cleanup | run them |
| bench `band/full4b` (rivmap100, unified finish, 5 VerySteep regions, 88 levels [M]) | yes | new reference `band/wldir` |
| wanaka (`finish_planner_wanaka_*`, `p1_headless_ab_wanaka`, `wanaka_region_capture_f1`, `wanaka_z_layer_render`) | possible through unified finish | run them |
| `WaterlineParams` literals | compile | `tests/param_sweep.rs:407`, `waterline_shared_finish_setup_c3.rs:91`, `a_helical_waterline_cuts_a_stack_with_one_entry_d69.rs:263`, `waterline_sees_material_above_the_flute_top_g_flutetop.rs:117`, `a_turning_descent_holds_the_core_dwell_rule_p22_0c.rs:286`, `a_waterline_widens_its_step_on_a_vertical_wall_w2.rs:39` |

### E7. Effects on feeds, tool_load and the simulation [C]

- No product metric reads climb against conventional.
  `tool_load/power.rs:67-68, 419` and `tool_load/deflection.rs:383` say the
  split is "not modeled". The simulation calls `chip_geometry` with
  `EngagementMode::Slot` (`dexel_stock/simulation.rs:1935`,
  `compute/sim_prefix.rs:748`); `EngagementMode::Climb` occurs only in tool
  tests (`tool/flat.rs:162`, `ball.rs:232`, `vbit.rs`).
- The stock: the swept union of a ring does not depend on its direction,
  but the stamp of a segment reversed can differ in the last bits, and arc
  fitting from the other end gives other arcs [I]. So the stock bits move;
  the volume stays within the section 6.2 tolerance.

### E8. Link stage and the start rule (item 5c) [C]

- `finish/surface_link.rs:1473` rotates only a `FragmentKind::ClosedLoop`,
  to the point nearest the previous exit, and never reverses one;
  `rotate_closed_loop` (940-965) refuses a loop that holds an arc.
- The waterline declares no fragment kind
  (`compute/execute/finish_raster.rs:708-718`) and ships `hookup_mm = 0.0`
  (OFF). Declaring `ClosedLoop` is not part of this design: it does not set
  a direction, and an arc-fitted ring does not rotate.
- The helical chain enters a lower ring at `nearest_vertex`
  (waterline.rs:897) and `chain_links` is topological (`ring_inside`,
  `contains_point_eps`, 701-713), so neither reads the direction.
- The start rule kept: `p1` of the first segment in row-major order. It is
  exact (integer cells) and a ring property. A least-vertex rule was
  rejected: it compares floats and moves every ring start for no gain.

### E9. Alternatives rejected

- Orient after the chain by signed area: needs the material side per ring
  (a point test) and fails for open runs; the old chainer still runs
  backwards at degenerate nodes.
- Only orient `MS_CASES` in place: moves the silhouette, the scallop
  isofield and the adaptive3d slice grid (whose doc,
  `adaptive3d/clearing.rs:2580-2583`, already assumes a winding).
- Material on the left (the `Polygon2` CCW convention): makes Ramp's
  `Climb` false for every ring and moves every boss ring of every weave
  consumer.
- `CutDirection` as the owner: `BothWays` is invalid for a ring.
- Follow-up, not decided here: the oriented weave knows each ring's side,
  so the waterline could state `RingMaterial::Inside`/`Outside` in place of
  `NotStated` (toolpath.rs:183-196).
