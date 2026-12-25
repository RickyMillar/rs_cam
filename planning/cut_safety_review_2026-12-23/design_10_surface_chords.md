# Design 10: the straight moves between two surface points (E-1, E-2, E-3, E-5, E-4, E-8)

Marks: [C] read in the code, [M] measured, [I] inferred. Paths without a crate are under
`crates/rs_cam_core/src/`. Row 10a (E-7) is done and does not change.

## 1. Recommendation

1. Add ONE stage to `DRESSUP_PIPELINE`, `HoldSurfaceChords`, after `LinkMoves` and before `ArcFit`. It closes E-1, E-2, E-3 and one more fault, the `apply_link_moves` bridge.
2. The rule lives in a new file `surface/chord_hold.rs`. The queue proposed `chord_refine.rs`; its test is a vertical error with one tool, and that test cannot measure the depth of a cut.
3. The stage inserts a point only where the tool is in the part by more than the operation tolerance. The point goes the SHORTEST way out: sideways or up. A path with no fault keeps its bytes.
4. Machine time on the real terrain: `ramp_finish` +6 s of 398 min, `radial_finish` +1 s, `pencil` -9 s [M].
5. Then repair E-5 in `geometry/contour_extract.rs`. Park E-4 and E-8: they leave stock or refuse, they do not cut the part.

## 2. The decided design
### 2.1 The rule (`surface/chord_hold.rs`, new)

```rust
/// What the hold reads. Built once per generation by the session.
#[derive(Clone, Copy)]
pub struct SurfaceChordHold<'a> {
    pub mesh: &'a TriangleMesh,
    pub index: &'a SpatialIndex,
    pub cutter: &'a dyn MillingCutter,   // the full tool: where a point goes
    pub reduced: &'a dyn MillingCutter,  // the tool less `tolerance_mm` on its radius: the test
    pub stock_to_leave: f64,
    pub tolerance_mm: f64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChordHoldStats { pub chords_split: usize, pub points_inserted: usize, pub unresolved: usize }

pub fn hold_surface_chords(at: AnnotatedToolpath, hold: &SurfaceChordHold<'_>)
    -> (Transformed, ChordHoldStats);
```

**Which moves.** `MoveType::Linear` with the intent `FinishingCut` or `Linking`. Every other move
passes through. Entries and leads have their own owner (row 10a, `hold_chords_over_probe`).

**The test.** At a sample the tool tip is at `z`. The tool is in the part by more than `t` when
`z < drop(reduced) + stock_to_leave - t`, with `t = tolerance_mm`. This is the 3D depth, not the
vertical depth. It is exact for a ball, a tapered ball and a flat tool [I, geometry]. A sample off
the mesh is clean.

**The free test first.** For a ball or a tapered ball with tip radius `R`, a move with two clean
ends and a 3D length of at most `2*sqrt(R^2 - (R - t)^2)` cannot be deeper than `t`. Copy such a
move with no drop. (`refute_E.md` tested 115,318 moves.) For each other tool shape, sample every move.

**The sample step.** Round tip: `2*sqrt(R^2 - (R - g)^2)`, `g = MODEL_GOUGE_TOL_MM`
(`compute/model_gouge.rs:114`). Other shapes: `max(t, CHORD_REFINE_MIN_SPLIT_MM)`. Use at least
8 intervals, as `refine_chord` does.

**The repair.** Take the worst sample. Put the new point at the nearest clear place of the FULL tool:
- `lift` = `drop(cutter) + stock_to_leave - z`, straight up;
- `push` = the smallest distance at right angles to the chord in XY, at the same `z`, where the full
  tool is clear. Search only while the distance is less than `lift`.
- Use the push if one exists. If not, use the lift.

Then test the two halves again with an explicit stack.

**The end of the bisection.** Stop when the XY length of a piece is `t` or less. No new number is
necessary. Reason: a raise from a clean point is always clean, so each point of the piece is at most
`t` sideways from a clean point [I, geometry]. Keep the depth cap 16 of `chord_lift.rs`
(`MAX_DEPTH`, move it to one shared constant). Count a chord that reaches the cap in `unresolved`.

**What an inserted point carries.** The feed, the intent and the `feed_cap` of its move. The original
end point stays last and unchanged. Return `Transformed::from_remap` with `Some(n..n + k + 1)` for a
split move, so the spans, the barriers and the semantic trace follow. With no split, return
`Transformed::index_preserving` and the input.

**A bad end point.** The hold does not move an end point. It is the fault of the generator (E-5, stage 2).
Do not lift it: on a steep wall the lift goes to the top of the wall.

**The push search has one owner.** `push_to_level` (`surface/chord_refine.rs:451`) already does it. Move
it to `chord_hold.rs` with plain arguments (a `clear(x, y)` closure, the reach). 1c deletes the old caller.

### 2.2 The tolerance

`OperationConfig::surface_chord_tolerance_mm(&self) -> Option<f64>` in `compute/catalog.rs`, beside
`model_gouge_allowance` (:1750). An exhaustive `match`, no `_` arm:
- `Scallop`, `UnifiedFinish`, `SteepShallow`, `RampFinish`: the `tolerance` field of the config.
- `DropCutter`, `Waterline`, `Pencil`, `SpiralFinish`, `RadialFinish`, `HorizontalFinish` have no
  such field [C]. They read ONE named constant, `SURFACE_CHORD_TOLERANCE_MM`, in
  `compute/operation_configs.rs`. Its value is the default that the configs with a field have today
  (0.05 at :1370, :1511, :3277, :3378 [C]). Those defaults read the constant too.
- Every other operation: `None`.

Clamp the value with the existing `allowance_probe_radial_tolerance_mm` (`compute/model_gouge.rs:173`).

### 2.3 The wiring

- `session/compute/clip_entry.rs`: `surface_chord_hold()` beside `entry_surface_probe()` (:95). It
  gives `Some` when `entry_surface_probe()` gives `Some` and the tolerance is `Some`. These are the
  10 surface-riding operations (`EntryProbeRule::SurfaceFixed` and `SurfaceFromConfig` in
  `registry.rs`). Build the reduced tool with `reduced_tool_config` + `build_cutter`; the caller
  `apply_dressups` (`session/compute.rs`) owns the value, because the hold borrows it.
- `DressupContext` (`compute/execute/dressup_apply.rs`) gets `chord_hold: Option<SurfaceChordHold<'a>>`.
  Do not put it in `EntrySurfaceProbe`: that struct has other meanings (off-mesh rule, rest stock).
- `DressupStep::HoldSurfaceChords` + `DressupStage::HOLD_SURFACE_CHORDS` (new distinct labels) + the
  arm in `apply_dressups_with_entry`. The gate is `ctx.chord_hold.is_some()`. No config switch: an
  operator must not be able to turn off this rule.
- Trace parameter: `SemanticKey::Tolerance`.

### 2.4 The order

| Stage | Relation to the hold |
|---|---|
| Rapid order, entries, dogbones, leads | before; row 10a holds the entries and the leads |
| `LinkMoves` | before: it makes the bridge that the hold must repair |
| `ArcFit` | after. An arc stays within its own tolerance of a source that is now within `t` |
| `SegmentMerge` | after. Off by default for a finish pass; at most `FlattenPolicy::UNTOLERANCED_MM` (0.010) |
| `AirCutFilter`, boundary clip, obstacle clip, feed split, feed modulation | after. They cut a chord in pieces on the same line or change feeds only |

So the bound of the emitted path is `t` for a line and `t` + the arc tolerance for an arc.

## 3. The edit list

One stage = one implementer = one commit. The order is the order of damage.

**Stage 1a: the rule, no caller.** Files: `surface/chord_hold.rs`, `surface/mod.rs`, `surface/chord_lift.rs` (shared depth constant only).
1. Write the test, the free test, the repair and the bisection.
2. Unit tests in the file: a chord over a ridge; a chord past a convex corner of a vertical wall (the point goes
   sideways and Z does not change); a jump at a step; a clean path returns the same moves; a split
   move keeps feed, intent and `feed_cap`; the remap covers each move.
3. Gate: `cargo test -p rs_cam_core -q --lib chord_hold`, then clippy.

**Stage 1b: the pipeline stage (closes E-1, E-2, E-3, the bridge).** Files: `compute/catalog.rs`,
`compute/operation_configs.rs`, `compute/execute/dressup_apply.rs`, `compute/execute.rs` (export),
`session/compute.rs`, `session/compute/clip_entry.rs`, the tests that construct `DressupContext`
(add `chord_hold: None`), the new sentry, `surface/CLAUDE.md`.
1. Add the tolerance accessor and the constant. Gate: `--lib` of core.
2. Add the step, the stage and the context field. Gate: `--test dressup_span_invariants`, `--test transform_provenance_fingerprints`.
3. Wire the session. Write the sentry (section 4). Gate: the sentry, then the injections.
4. Regenerate the goldens that move (section 4.3). Read each difference before you accept it.
5. Gate: core `--lib`, viz `--lib`, mcp, the `finish/`, `dressup/` and `surface/` sentries, clippy. Then the lead runs section 4.4.

**Stage 1c: delete the second owner.** Files: `finish/unified_finish.rs`, `surface/chord_refine.rs`, their tests.
`refine_band_chords` (`unified_finish.rs:225`), `refine_fed_cut_chords` (`chord_refine.rs:516`) and
`level_check` hold the same rule for the unified bands only, with the vertical test. The new stage
covers those bands. Delete the three and `ChordInsert::Push`. KEEP `from_cell` (the scallop ring
follows the surface on BOTH sides, a quality rule) and `gouge_check` (`finish/surface_link.rs:70`
uses it to build or refuse a link).
Gate: `--test fed_chords_ride_the_surface_g_tierburial` through the product path, and `nc-time`
before and after on `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`. Not measured by me.

**Stage 2: E-5, the contour vertex.** File: `geometry/contour_extract.rs`.
1. `build_boolean_grid`: a node is blocked when EITHER fiber is blocked (`||`, today `&&`).
2. `find_interval_boundary_x` / `_y`: get the air end of the edge as an argument. Return the interval
   end nearest to the air end. With no interval end in the edge, return the AIR END, not the middle.
3. Result: each vertex is on a fiber boundary or on a node that both fibers call clear [I].
4. Gate: a unit test where the two fibers disagree; a slot exactly one tool wide (state the result:
   the slot may now stay uncut, which is stock left and not a cut); the waterline, ramp and
   steep_shallow sentries; the arc-free waterline measure: 29 bad end points become 0.

**Stage 3: the texts.** `diagnostics/adapters/from_generation.rs` `ramp_reach_clamp` and
`trace/narrate.rs` `append_ramp_reach_clamp` say that the pass is safe. That is false today and true
after 1b. Check the words, add a test that the emitted path is clean where the text appears.
**Parked (quality, no damage):** E-4, E-8, and the contour pairing of `ramp_finish` (section E4).

## 4. Proof
### 4.1 The sentry

`tests/a_finish_chord_stays_out_of_the_part_g_surfchord.rs`. It runs the PRODUCT path (session
generate, default dressups) and measures the emitted moves with `dressup/entry_audit.rs`
`buried_fed_chords` and a probe of the reduced tool. Cases:
- E-1 `ramp_finish` on the pocket block of `findings_E.md`; E-2 `radial_finish`; E-3 `steep_shallow` and `pencil`;
- the link bridge: `pencil` with `link_moves` on;
- a flat tool on `waterline`;
- a plane and a straight wall: the moves are the same with and without the hold (0 points);
- `unresolved == 0` in each case.

Assert: no line deeper than the tolerance plus `MODEL_GOUGE_TOL_MM`. With `chord_hold: None` each faulty case must show its fault.

### 4.2 Injections that must go red

| Injection | Red test |
|---|---|
| Put `HoldSurfaceChords` before `LinkMoves` | the link bridge |
| Skip the intent `Linking` | the link bridge |
| Give the full tool as `reduced` and drop the `- t` | the straight wall (it gets points) |
| Make the free test always true | E-1, E-2, E-3 |
| Always lift, never push | the unit test of the wall corner (Z changes) |
| Insert the point on the chord | E-1, and `unresolved` |
| Stage 2: put `&&` back, or the middle back | the test where the fibers disagree |

### 4.3 Tests and goldens that move

- `every_op_keeps_its_toolpath_g_opgolden` + `fixtures/op_golden_g_opgolden.toml`: only the surface
  operations with a fault on that fixture. A prism operation that moves is a defect.
- `transform_provenance_fingerprints`, `dressup_span_invariants`: one more stage in the list.
- `ramp_reach_clamp_pr8b`, `param_sweep`, `checkpoint_b_resolution_ab`: move counts of a session run can grow.
- Stage 1c: the unified finish counts. Stage 2: the waterline, ramp and steep_shallow vertices.
- Tests that call a generator directly do not move in stage 1b.

### 4.4 The independent measure

`lead_check_E.py` measures a synthetic pocket with exact walls. Keep it. Add the mesh method of my
scratch programs in `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/design10/` (`arcs.py`, `pen3.py`): read the emitted G-code, sample each move, compute the
distance of the tool to the STL triangles with no `rs_cam` code. Print four rows: lines, line ends,
arcs, arc ends. Print `nc-time` before and after. Programs: `ramp_finish`, `radial_finish`, `pencil`,
`steep_shallow` and `waterline` on the rivmap100 terrain; `ramp_finish` and `pencil` on `terrain_small`.
First compare the extents of the program and the mesh: a wrong shift reads 0.000 on all moves.

## 5. Stop rules

Stop and report to the lead if:
1. a path with no chord over the tolerance changes a byte, or a prism operation changes;
2. machine time grows by more than 1 % on any program of table E2 (the largest growth there is 0.2 %);
3. the added moves pass table E2 by more than a quarter;
4. `unresolved` is not 0 on a real terrain;
5. an arc is deeper than `t` + the arc tolerance after 1b. Do not change the arc fit in this row;
6. `ramp_finish` on rivmap100 takes over 10 % more generation time (today 81.6 s [M]);
7. the repair needs a number that this file does not name.

## Evidence (for the lead)
### E1. How deep, on what

No saved operator job that I found uses `ramp_finish`, `radial_finish`, `spiral_finish`,
`steep_shallow` or `pencil`. The operator scallops hold their chords today. `corne_job.toml` has a
`waterline` (E-5 family); I did not measure it. So "real" below = the finisher on the real rivmap100
terrain with a 2 mm tapered ball. The cap 0.999 means that the ball centre is at the surface or below it. [M]

| Finding | Fixture | rivmap100 terrain | `terrain_small`, 6 mm ball | Group |
|---|---|---|---|---|
| E-1 `ramp_finish` | 0.84 to 0.86 | **0.999 (cap)**; 5,110 moves > 0.05, 123 > 0.2; vertical to 2.7 | 2.999 (cap); 120 > 0.2 | damage |
| E-2 `radial_finish` | 0.08 to 0.45 at defaults, 2.7 at worst | 0.182; 62 > 0.1 | 0.164 | damage |
| E-3 `pencil` | 0.28 to 0.61 | 0.261 (generator), **0.999 (link bridge)** | 1.284; 691 > 0.2 | damage |
| E-3 `steep_shallow` | 0.738 (`lead_check_E.py`) | 0.060; 0.216 at a bad vertex (E-5) | 57 chords (`refute_E`) | damage |
| E-5 contour vertex | 0.156 to 0.217 at defaults | 0.216; 29 bad end points of 104,239 moves | 0.217 | damage, small |
| E-4 reach clamp | stock left, 7 of 10 mm of wall | not seen as a cut | not measured | park |
| E-8 empty result | 1 cutting line in place of 465 or more, with a message | no cut | no cut | park |

`refute_E.md` called E-1 small on real terrain. It is the deepest fault there: single lines of 6 to 35 mm between contours that do not correspond.

### E2. The cost, with the shortest way out (tolerance 0.05)

Emulation on the emitted G-code (`design10/emu_push.py`); `cli_s1 nc-time`, built-in machine preset. Arcs are not repaired. [M]

| Program | Chords repaired | Points added | Depth after | Time before | Time after | Drops |
|---|---|---|---|---|---|---|
| rivmap100 `ramp_finish` | 5,133 of 63,748 | 5,384 (+6.35 %) | 0.053 | 398m30s | 398m36s | 695,076 |
| rivmap100 `radial_finish` | 174 of 8,780 | 254 (+2.88 %) | 0.050 | 9m57s | 9m58s | 31,530 |
| rivmap100 `pencil` | 1,146 of 33,286 | 1,181 (+2.50 %) | 0.051 | 31m33s | 31m24s | 54,840 |
| `terrain_small` `ramp_finish` | 6,080 of 23,877 | 6,511 (+23.85 %) | 0.058 | 186m04s | 185m40s | 351,486 |
| `terrain_small` `radial_finish` | 113 of 7,435 | 118 (+1.58 %) | 0.051 | 12m04s | 12m05s | 10,611 |
| `terrain_small` `pencil` | 6,573 of 107,037 | 8,328 (+6.57 %) | 0.057 | 114m54s | 114m55s | 376,357 |

"Depth after" is the larger of the push run (repaired chords) and the lift run (all sampled chords).
The emulation used a step of 0.2 mm and a gap of 0.005 mm, not the derived values of 2.1: counts can differ.
Lift only, rivmap100 [M]: `steep_shallow` 54 points in 745,722 lines, 563m03s before and after;
`waterline` 50 points, 63m60s before and after. `refute_E` `bound.log`: `drop_cutter` 0 chords on
rivmap100 and 11 on `terrain_small`; `spiral_finish` 85; `horizontal_finish` 15.
Generation: about 6 microseconds for a drop (`refute_E`): about 4 s on the 81.6 s of rivmap100 `ramp_finish` [I]. Not measured: a flat tool.

### E3. Why the shortest way out, and not the lift

| `terrain_small` `ramp_finish` | Lift only | Shortest way out |
|---|---|---|
| Machine time | +3m44s | -24 s |
| Points more than 1 mm above their chord | 410 | 10 |
| Highest climb | 23.93 mm, on a chord of 1.48 mm | 2.96 mm |

A chord that cuts a wall by 0.1 mm has its drop height at the top of the wall. The lift climbs the wall for no useful cut.

### E4. Findings outside this row

- `ramp_finish` pairs contours by the nearest centroid. On terrain it makes lines to 35 mm. The hold makes them safe, but they finish badly. Park.
- Arcs with clean ends reach 0.184 (rivmap100 ramp), 0.251 and 0.361 (`terrain_small`) [M]. With the
  arc fit off, `terrain_small` ramp has the same deep chords, so the chords are not made by the arc fit
  [M]. I infer that the deep arcs come from deep sources; measure again after 1b (stop rule 5).
- `ModelGougeRule::Exempt` covers the 3D finishers, so the product check does not report these cuts [C].

### E5. Every place that emits or joins a straight cutting move [C]

| Place | Holds the chord today? |
|---|---|
| `finish/radial_finish.rs` ~:163, `finish/spiral_finish.rs` ~:271, `finish/horizontal_finish.rs` :319 | no |
| `finish/steep_shallow.rs` `emit_steep_passes` :162, contour runs :354, `emit_shallow_run` :479 | no; `tolerance` sets the resolution only |
| `finish/ramp_finish.rs` `ramp_between_contours` ~:441, clamp ~:824, `simplify_path_3d` ~:909 | points only (full tool); the simplification adds `tolerance` |
| `finish/pencil/chain_paths.rs` `lift_to_surface` :128; `finish/pencil/emission.rs` body ~:979 | points only |
| `finish/pencil/emission.rs` links :810 | no ("the link is not refined") |
| `toolpath.rs` `raster_toolpath_from_grid` :808, `.._with_slope_filter` :977 (Drop Cutter); `ops/waterline.rs` `emit_run` ~:825 | no |
| Scallop ring, `ring_generation.rs:320` | yes: full tool, vertical, both sides, op tolerance |
| Unified bands, `unified_finish.rs:225` (deleted in 1c); unified links, `region_routing.rs:624` | yes: full tool, vertical, op tolerance |
| 3D Rough and its entries, `surface/chord_lift.rs` | yes: reduced tool, op chord tolerance |
| Leads and entries, `hold_chords_over_probe` (`dressup/entry_descent.rs:1106`) | yes: 2 x `MODEL_GOUGE_TOL_MM` |
| Link bridge, `apply_link_moves` (`dressup/mod.rs:2339`) | no: it compares the two end heights only |
| Arc fit, `dressup/arcfit.rs:93`; segment merge, `dressup/condition.rs:54` | against the source, not the surface; the merge at most 0.010 for a finish |
| Boundary clip, obstacle clip, feed split | the pieces stay on the parent line |
| `ops/project_curve.rs` | a prism operation; 0.081 at most on the rivers (`refute_E`); no change |

### E6. Alternatives that I rejected

- **`hold_chords_over_probe` (row 10a) for the cuts.** It drops on every point, lifts end points and
  changes clean paths. With its tolerance (0.02) the terrain pass gets +57 % moves (`refute_E`). The
  two rules do not overlap: they divide the moves by intent.
- **A call in each generator.** About ten sites and many signatures, and the generators hold move
  indices in their annotations. It also misses the link bridge, which a later stage makes.
- **Extend `chord_refine.rs` in place.** Its vertical test reads a wall of 0.05 mm depth as a large
  error, so clean steep paths get points. That is part of the +11 % / +9 % / +55 % of the first trial [I].
- **Refuse the link bridge.** A refusal puts the retract back. The inserted points keep the link.

## Lead rulings, 2026-12-26

1. Accepted: one pipeline stage after `LinkMoves`, the shortest way out, and no byte of a clean path changes.
2. The six operations without a tolerance field take the one named constant (0.05, the default of the other finishers).
3. E-4 and E-8 are parked: they leave stock and do not cut the part. The contour pairing of `ramp_finish` is parked.
4. Order: after the app build of rows 17, 5d and 16k, and after the warnings stage S1. No saved job that the designer
   found uses the operations of E-1 to E-3, so these rows do not hold the build.
5. The lead measures a flat tool, and the deep arcs again after stage 1b (stop rule 5).
6. All costs here come from an emulation on G-code. The stage is accepted on the real programs only.
