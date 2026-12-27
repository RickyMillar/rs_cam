# Design 5l: a core tool starts a wall line at the level

Row 5l of `QUEUE.md`. Base: the working tree of 2026-12-27, with rows 29, 30
and 36 not committed. No repair code exists yet.

Marks: [C] read in the code, [M] measured, [I] inferred. Paths without a root
start at `crates/rs_cam_core/src/`. Find a site by its name; a line number can
move.

## 1. Recommendation

1. Do not add an overlap. Start the wall line at the level: when the tool
   already stands beside the start of the line, feed to it at depth.
2. The tool stands 0.4 to 0.6 mm from the start, at the level, in all four
   defect lines of the present tree. Today it retracts and enters again [M].
3. The rule removes the wedge (549.4 mm3 in `base` op 01) and removes 18.5 s of
   entries. The result is an emulation on G-code, not a build [M, I].
4. The link test exists: `side_link_ok`. The contour-parallel style uses it and
   has no wedge. The wall lines do not use it.
5. Land stage S1 alone. "Leave it and name it with a finding" is not better: it
   keeps the 18.5 s, and it needs S3 first (section E3, "Seconds against harm").

## 2. The decided design

### 2.1 The rule (S1)

One owner: a new function `run_start` in `adaptive3d/level_contour.rs`. Only
`emit_runs` calls it.

```rust
/// How the tool reaches the first point of a run.
pub(super) enum RunStart {
    /// Retract, then the entry of the operation at this point.
    Entry(P3),
    /// Feed to `first` at depth. `climb`: first go up in place to `first.z`.
    Link { climb: Option<P3>, first: P3 },
}

fn run_start(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    cursor: &PlannerCursor,
    first: P3,
) -> RunStart
```

`run_start` returns `Link` only when each of these conditions is true:

- `crate::tool::body::core_of(ctx.cutter)` is `Some`.
- `cursor.clip_gap` and `cursor.core_blocked` are both false.
- `cursor.tool_pos` is `Some(at)`. Use `tool_pos`, not `last_pos`: `tool_pos` is
  where the emitter leaves the tool.
- `at.z <= first.z + 1e-6`. The link is level or it climbs. It never descends.
- `side_link_ok(ctx, material_stock, surface_hm, P3::new(at.x, at.y, first.z), first)`.

`climb` is `Some(P3::new(at.x, at.y, first.z))` when `at.z < first.z - 1e-6`,
else `None`. The climb goes up through the column that the tool just cut.
`routed_entry` in `clearing.rs` already emits such a link. In every other case
`run_start` returns `Entry(first)`, which is the present behaviour.

### 2.2 The changes of signature

| Function | File | Change |
|---|---|---|
| `side_link_ok` | `adaptive3d/clearing.rs` | `pub(super)`. No change of its body. No copy of its rule |
| `emit_runs` | `adaptive3d/level_contour.rs` | new parameter `surface_hm: &SurfaceHeightmap`; calls `run_start` after the rotation of the ring |
| `emit_run` | same | the parameter `entry: P3` becomes `start: RunStart` |
| `complete_level` | `adaptive3d/complete_level.rs` | passes `RunStart::Entry(entry)`; its motion does not change |

`emit_run` pushes `Rapid(entry)` for `Entry`. For `Link` it pushes the climb (if
any) and `Link(first)`. All go through `push_segment_with_stamp`, so the planner
stamps what the emitter writes. The push comes before `FeedCapStart`, as today.

### 2.3 The strip pass keeps its entry

When `hold.is_some()`, `emit_runs` uses `RunStart::Entry(first)`. Reason:
`StripTops::scan` ignores a `Link`, and its doc states that the strip pass ships
cuts and entries only [C]. No defect is measured there. `BandEdge::scan` (C4)
reads links already [C].

### 2.4 Later stages, not for now

- **S2, open column.** For a run with no link: find the nearest point P inward
  of `first` where the disc of `ctx.entry_floor_radius` is free at the level.
  Enter at P, then cut `[P, first, ..]`. Use one shared function for the open
  test of `Walk::way_in` (`complete_level.rs`) and this one.
- **S3, true end of the entry.** The planner stamps an `EntryBore::OpStyle` helix
  as a vertical column and reads its end at the level. Stamp the emitted helix, as
  the bore and the planned ramp do. Then record a wedge that stays (section Q6).
- **S4, overlap.** For a closed ring with no link and no open column: repeat the
  start of the ring for `h / CoreZone::max_descent_slope()`. S4 needs S3, because
  the planner does not know `h` today.

## 3. Edit list

Run cargo only through `scripts/cargo_lane.sh`, with `timeout`.

| Step | Edit | Gate |
|---|---|---|
| 0 | Record the red tests of the present tree (list in Q7) | the list is in the report |
| 1 | Write the sentry of section 4 | it is red, and the red cases are the two core and helix cases |
| 2 | `side_link_ok` to `pub(super)`; add `RunStart`; `emit_run` takes it; every caller passes `Entry` | all tests as in step 0; the motion is byte-identical |
| 3 | Pass `surface_hm` to `emit_runs` (three callers: `level_contour_pass`, `contour_rounds`, one unit test); add `run_start` and call it | the sentry is green |
| 4 | Add the lib unit tests of `run_start` (section 4) | green |
| 5 | Run the injections, one at a time | each one is red; restore the file from a copy outside the repository |
| 6 | Run the sentries of Q7, `--lib adaptive3d`, viz `--lib`, clippy | no new red against step 0 |
| 7 | `adaptive3d/CLAUDE.md`: one line for `run_start`. The file has 3987 characters of 4000, so replace text | under the limit |
| 8 | Lead: generate `base` op 01 and the full program, then run `closes.py` and `speed_gate.py` | no defect line stays; op 01 is not slower |

## 4. The sentry

New file: `tests/a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge.rs`.

Fixture: a rectangular pocket in a flat block. Stock top 24.75, pocket floor
8.25, margin 30 mm on each side. The tool is `bulk_18` of the `k5_centrecut`
sentry (18 mm, core 8 mm, protrusion 1 mm). The parameters are those of `base` op
01: stepover 5.5, depth per pass 4.125, helix, `helix_radius_factor` 0.3,
`helix_pitch` 2.0, tolerance 0.1, `GeodesicAdaptive`.

| Case | Pocket (mm) | Tool, style, entry | Wedge on the present tree [M] |
|---|---|---|---|
| 1 | 137.3 x 101.9 | core, geodesic, helix | 206.4 mm3, 15.14 mm high: red |
| 2 | 200 x 120 | core, geodesic, helix | 268.5 mm3, 15.25 mm high: red |
| 3 | 137.3 x 101.9 | centre-cutting, geodesic, helix | 0 |
| 4 | 137.3 x 101.9 | core, contour-parallel, helix | 0 |
| 5 | 137.3 x 101.9 | core, geodesic, ramp | 0 |

Do not use a 140 x 100 pocket: laps on the rim change its result.

Assertions:

1. Replay the emitted toolpath in a fresh stock. Then replay a copy that cuts
   each closed line once more at its closing Z. The difference is the wedge.
   Derive the limit from the cell size and state the derivation in the test.
2. The fixture emits at least one closed line per level. This keeps the test from
   a pass with no line.
3. The simulation reports no core contact (`non_centre_cutting_descents`).
4. In cases 1 and 2, each wall line starts with a link, not with an entry.

Lib unit tests of `run_start`: a level link; a climb; a tool above `first` gives
`Entry`; wood over one Depth/Pass on the way gives `Entry`; `clip_gap` gives
`Entry`; a centre-cutting tool gives `Entry`.

Injections. Each must go red:

| # | Injection | Test that goes red |
|---|---|---|
| 1 | `run_start` always returns `Entry(first)` | cases 1 and 2, assertions 1 and 4 |
| 2 | remove the condition `at.z <= first.z + 1e-6` | unit test, tool above `first` |
| 3 | remove the call of `side_link_ok` | unit test, wood on the way |
| 4 | remove the climb: link from `at` direct to `first` | unit test, climb |
| 5 | remove the condition on `clip_gap` | unit test, `clip_gap` |
| 6 | remove the condition on `core_of` | unit test, centre-cutting tool |

## 5. Stop rules

Stop and report to the lead when one of these occurs:

- The sentry is green before step 3.
- A core contact, a planner and simulation parity test, or a sentry of Q7 goes
  red and is not in the list of step 0.
- `base` op 01 becomes slower.
- `closes.py` still finds one of the four defect lines in `base` op 01.
- Op 01 leaves wood in a new place, other than the rim wood of section E4.
- The repair needs a change in `src/adaptive/` or `src/finish/surface_link.rs`.

## 6. Open decisions for the lead

1. **Centre-cutting tools.** They have no wedge, but they make the same short
   retract. The same rule can save time there. It moves pinned motion.
   Recommendation: not in S1.
2. **Rim wood.** Today the helix also cuts some wood on the wall rim by accident.
   With the link, 33.9 mm3 more stays in `base` op 01 (section E4).
   Recommendation: accept it, and look at the 1.0 mm2 place of step 8.
3. **S2 to S4.** The present tree has no line that needs them. Recommendation:
   open one queue row for S3, because no finding can name a wedge without it.

## Evidence (for the lead)

### E0. What was run

All numbers come from existing G-code, from the replay program
`lead/cut/30/pit/hf2`, and from seven small jobs with the prebuilt
`lead/cut/36/cli_after`. "Link" results are an emulation: a script edits the
G-code and replays it. Nobody has built the repair.

Scripts are in `~/.cache/rs_cam_lead_scratch_2026-12/design5l/`: `closes.py`
(defect lines), `opencol.py` (tool position and free columns), `variants.py`
(overlap variants), `box/mk.py`, `box/run.sh`, `box/wedge.py`, `box/link.py`,
`box/var.py`, `box/meet2.py` and `box/rim.py` (later operations). Seconds are length divided by feed. They do not include
acceleration.

### E1. The defect lines [M, `closes.txt`]

Only "Back bulk rough 18 mm" has them. h is the start Z less the closing Z.

| Program | Line | Start XY | Start Z | Closing Z | h | Ring mm |
|---|---|---|---|---|---|---|
| `g_n30/base` | 8723 | 509.51, 55.95 | 24.187 | 20.625 | 3.56 | 1364.2 |
| `g_n30/base` | 17374 | same | 23.899 | 16.5 | 7.40 | 1364.2 |
| `g_n30/base` | 23922 | same | 23.750 | 15.75 | 8.00 | 1364.2 |
| `g_n30/base` | 33136 | 226.95, 339.50 | 15.058 | 10.992 | 4.07 | 882.0 |
| `g_r29d/base` | 8871 | 119.00, 344.55 | 24.524 | 20.625 | 3.90 | 1364.2 |
| `g_r29d/base` | 18057 | same | 24.205 | 16.5 | 7.71 | 1364.2 |
| `g_r29d/base` | 24686 | same | 24.421 | 15.75 | 8.67 | 1364.2 |
| `g_r29d/base` | 31302 | 501.43, 154.27 | 14.75 | 8.708 | 6.04 | 882.0 |

The full programs `head` and `r36` hold the same four lines each. One more line
per program (`g_n30` 23284, `g_r29d` 23955, full `r36` 23310) is not a defect: it
follows the terrain, so its Z changes along the ring.

### E2. Where the tool stands before the line [M, `opencol.py`, `box/link.py`]

| Program | Lines | Distance to the start | Tool Z less closing Z | Link possible |
|---|---|---|---|---|
| `g_n30` | three wall lines | 0.57 mm | 0.000 | yes |
| `g_n30` | 33136 | 0.49 mm | -2.742 | yes, with the climb |
| `g_r29d` | three wall lines | 0.41 mm | 0.000 | yes |
| `g_r29d` | 31302 | 314.57 mm | -0.458 | no |

### E3. Answers

**Q1. Which code.**

- The close: `emit_runs`, `adaptive3d/level_contour.rs:597`. The block after the
  comment "A closed ring starts at its point nearest the tool" rotates the ring
  and pushes the first point again. It adds no overlap [C].
- The entry height: `emit_helix`, `dressup/entry_descent.rs:1428`, holds each
  point over the floor probe. `hold_chords_over_probe` (1174) then holds the core
  rule, so the last point stays above the target [C]. The helix runs over the
  wall rim, so it ends about one protrusion below the rim top [M: about Z 23.75
  in the boxes, rim 24.75].
- The descent along the line: `clamp_descents_to_limit`,
  `adaptive3d/path.rs:2391`, calls `CoreZone::clamp_descents`
  (`tool/body.rs:690`). It raises vertices only and inserts none. One long side
  is one chord, so the tool descends over the full side [C].

| Operation | Defect | Evidence |
|---|---|---|
| 3D Rough, geodesic, core tool, helix: wall lines | yes | [M] op 01, boxes 1 and 2 |
| 3D Rough, level contour (C4) and region contour, same tool and entry | same code path, not measured | [C] `emit_runs` |
| 3D Rough, strip pass of a rest rough | same code path, no case found | [C]; [M] `closes.txt` |
| 3D Rough, contour-parallel, core tool | no | [M] box; [C] it uses `side_link_ok` |
| 3D Rough, core tool, ramp or plunge entry | no | [M] box only |
| 3D Rough, centre-cutting tool | no | [M] box |
| 2D Adaptive, Pocket, Profile | not found | [C]; [M] `closes.txt` |
| Waterline | no wedge of this type | [C] `emit_chain` ends a chain with a flat lap. A terrace ring in a chain keeps a wedge of one step by design |

The brief names helix or ramp. The ramp is not confirmed: the one ramp box has no
wedge. The rule of S1 does not read the entry style, so it covers both.

**Q2a. What sets the size of the wedge.** The wedge is a triangle:
volume = 0.5 x h x L x w. Rows 29 and 30 do not make it larger as a rule. They
move the end of the clearing, so the ring starts at another corner. Each program
cuts the strip that the other one leaves [M, `fix_30_report.md` 10.1].

| Program, side | h (mm) | L (mm) | w, mean (mm) | Formula (mm3) | Measured (mm3) |
|---|---|---|---|---|---|
| `g_n30`, high X | 8.00 | 291.5 | 0.44 | 513 | 549.4 |
| `g_r29d`, low X | 8.67 | 288.6 | 0.24 | 300 | 302.6 |

- **h**: the end of the entry less the level. The helix runs over the rim of the
  wall, so it ends near the rim top at each level. h grows with the depth of the
  level. It is 9 % larger on the low X side.
- **L**: the first side of the ring, from the start corner to the next vertex. The
  descent rule moves vertices only, so one chord descends over the full side [C].
  The stock corner has no other effect than to set the start and the rim.
- **w**: the strip between the clearing and the wall line. It is the cause of the
  difference: the ratio of w is 1.83, and the ratio of the volumes is 1.82.

**Q2b. The harm.** `box/meet2.py` carves the moves of the two 6 mm operations over
the stock after op 01, with and without the wedge. Steps are 1 mm, cells 0.2 mm [M].

| "Back rest 6 mm", steps that touch the wedge | full `r36` | full `head` |
|---|---|---|
| Time in these steps | 19.9 s | 18.6 s |
| Time in steps that cut only wedge wood | 0.0 s | 0.1 s |
| Largest depth, with the wedge | 6.00 mm | 6.00 mm |
| Steps where the wedge adds more than 0.5 mm of depth | 0 | 3 (largest depth 0.77 mm) |
| Largest share of the wedge, wood per mm | 7.08 mm2 | 5.87 mm2 |
| Largest wood per mm, with / without the wedge | 37.18 / 35.20 mm2 | 13.08 / 7.75 mm2 |

- **A later rest operation exists.** The harm is small. The wedge adds width, not
  depth: at the same steps the tool has the same depth without it. The 5.85 mm of
  `fix_30_report.md` is inside the Depth/Pass of 6.0 mm. The replay
  uses the same moves for both stocks, and almost no step cuts wedge wood only. So the
  wedge costs almost no time there. A new generation can change the moves [I]. The report finds the same
  peak power, 0.146 kW. "Cavity rest pocket 6 mm" meets no wedge cell. No wood of
  the wedge stays after the two operations.
- **No later operation cuts there.** The wedge stays on the wall: up to 7.6 mm high
  in this job and up to 15.3 mm in the boxes. The part is wrong, and no finding
  says it. In `base.toml` each operation after op 01 is disabled, so that job
  ends in this state.
- **A later `Fresh` operation.** It does not read the machined stock [C,
  `reads_machined_stock` in `compute/config.rs`]. It can meet the wedge at a depth
  that its plan does not hold [I]. No job shows this case.

**Seconds against harm.**

| Option | Machine time, `base` op 01 | Wedge | Needs |
|---|---|---|---|
| S1, link at depth | -18.5 s | removed | the test and one new function |
| Leave it, name it | 0 | stays | S3, a new finding |
| Overlap of the limit length | about +3.4 s | removed | S3, an inserted vertex |

The harm alone does not justify added seconds in a job with a rest operation. An
overlap is thus a weak choice, and "leave it and name it" is better than an
overlap there. S1 adds no seconds, so the comparison does not depend on the harm.
S1 remains the choice. If the build of S1 does not hold the saving, or if it trips
a stop rule, use "leave it and name it": S3, then the finding.

**Q3. The smallest rule.** Another start. The alternatives:

| Rule | Added time, `g_n30` base | Result |
|---|---|---|
| Link at depth (S1) | -18.5 s | no wedge, no retract |
| Overlap of the limit length | about +2.4 s, and about +1 s for line 33136 | no wedge; the entry over the rim stays |
| Overlap of the whole first side | +13.8 s for the three wall lines | no wedge; most of the overlap is in air |
| Lower end of the entry | not possible | the rim and the core rule hold the helix [C] |
| Another vertex of the ring | not measured | the whole line lies in the standing strip, so the entry has the same problem [I] |

Overlap length, for S4 only. The limit slope is
`max_descent_slope() = protrusion / core diameter` [C, `tool/body.rs:569`]. The
wedge height at a distance x from the start is `h - slope * x`. It is zero at
`x = h / slope`. With the stated facts of this bit (8 mm, 1 mm) that is 8 h: 28.5,
59.2 and 64.0 mm for the three wall lines. The emitter must insert a vertex at
that distance. Without it the tool descends over the full side (291.5 mm).

**Q4. Useful cutting only.** S1 adds no cut. It replaces a retract, a rapid and a
helix with a move of 0.4 to 0.6 mm.

| Program | Entries removed | Seconds removed |
|---|---|---|
| `g_n30/base` op 01 | 4 | 18.5 |
| full program `r36` | 4 (the same op) | 18.5 |
| `g_r29d/base` op 01 | 3 | 11.6 |
| boxes 1 and 2 | 4 each | 19.9 each |

A centre-cutting tool keeps its present motion. An open line also gets the link
when the test admits it, and it never gets an overlap.

**Q5. Load.** The link is level or it climbs, so the descent limit of the core
holds by construction [C]. The line then cuts the strip, 0.24 to 0.44 mm wide on
average, at the depth of its level: 0.75 or 4.125 mm [M]. 4.125 mm is the depth
per pass. `side_link_ok` admits one depth per pass plus 0.5 mm on a level link
[C]. Q2b gives the load of the wedge on later cuts.

**Q6. Does anything see the wedge.** The simulation removes the correct wood, so
its stock holds the wedge. No finding reads it [C]. `geom.rough_left_stock` reads
the planner stock (`adaptive3d/left_stock.rs:217`). The planner stamps the helix
as a vertical column down to the level, so its stock has no wedge.
`emitted_entry_end` in `clearing.rs` states this limit in its doc [C]. S3 repairs
it: stamp the emitted helix, then `tool_pos` is the true end. A new `LeftWhy`
variant can then name a wedge that stays.

**Q7. Sentries and pins.** Run these in step 6:

- Planner and emitter: `adaptive3d_plan_matches_merged_path_g_plansimgap`,
  `adaptive3d_planner_never_ahead_of_emitted_path`,
  `adaptive3d_boundary_clip_leaves_no_phantom_stock_g_boundaryphantom`,
  lib `planner_sim_dexel_parity_*`.
- Core tool: `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`,
  `a_core_tool_goes_down_only_beside_its_core_g_coredescent`,
  `a_helix_inside_the_core_leaves_a_post_g_simcore`,
  `a_turning_descent_holds_the_core_dwell_rule_p22_0c`.
- Entries and passes: `a_ramp_entry_keeps_to_its_planned_footprint_p39`,
  `one_entry_rule_two_emitters_p29_8`, `a_rough_takes_one_pass_per_layer`,
  `contour_each_level_is_off_by_default_c4`,
  `by_area_walls_cut_each_region_level_c4b`.
- Pins: `adaptive3d_emission_byte_parity`,
  `geodesic_adaptive_keeps_the_research_geometry_s7_4`,
  `the_geodesic_preset_keeps_its_plan_s7_3`.

`adaptive3d_emission_byte_parity` holds no `CentreCutting::No` [C, `rg`], so S1
must not move it. Pinned counts can move where a test runs a core tool through a
wall line: entries, time and left area in `k5_centrecut` and
`a_rough_takes_one_pass_per_layer` [I].

These tests are red on the present tree without 5l [M, `fix_30_report.md` section
12]: `--lib adaptive` (6 failed: four `planner_sim_dexel_parity_*`, `_p43`,
`_p44`), `g_adaptpassload` (1), `adaptive3d_emission_byte_parity` (5),
`g_boardrapid` (`a_3d_rough_entry_goes_down_in_its_own_cut_only`),
`k5_centrecut::a_refused_later_entry_moves_along_its_cut` (row 41). Compare the
failure text, not only the count: a red test cannot show a second fault.

### E4. Result of the emulated link [M, `box/link.py`, cell 0.2 mm]

| Program | Lines linked | Wood that no longer stays | Highest | Wood that stays in addition |
|---|---|---|---|---|
| `g_n30/base` op 01 | 4 of 4 | 590.3 mm3 | 7.63 mm | 33.9 mm3 |
| `g_r29d/base` op 01 | 3 of 4 | 302.7 mm3 | 8.38 mm | 2.1 mm3 |
| box 1 | 4 of 4 | 206.4 mm3 (all) | 15.14 mm | 41.2 mm3 |
| box 2 | 4 of 4 | 268.5 mm3 (all) | 15.25 mm | 41.2 mm3 |

The three wall lines of `g_n30` alone give 550.2 mm3 [M, `variants.py`]. The
report of row 30 gives 549.4 mm3 for the same strip.

The wood that stays in addition is wood that the old helix cut on the wall rim. In
`g_n30` it has two parts:

- 25.3 mm3, up to 1.00 mm high, along the rim.
- 8.6 mm3 on 1.0 mm2 at X 224.6 to 229.2, Y 353.6. The stock top is 24.75 there,
  against 15.75 today. It is a row one cell wide, outside the wall line, that the
  helix of line 33136 cut.

**The rim wood after the rest operations** [M, `box/rim.py`, full `r36`, emulated
link]. "Back rest 6 mm" and "Cavity rest pocket 6 mm" cut it: 1.3 mm3 of 33.9 stays,
at most 0.79 mm high, and no cell is over 1 mm. The place at Y 353.6 is cut also.
The rim wood gives "Back rest 6 mm" a largest depth of 6.75 mm (line 49096, 3.41 mm2
per mm). At the same steps it is 6.00 mm today, and the Depth/Pass is 6.0 mm. Measure both in step 8.

In the boxes h grows with each level: 3.44, 7.25, 11.38 and 15.50 mm. The entry
ends at nearly the same Z each time. A deeper pocket gives a higher wedge.

### E5. Limits of this evidence

- The emulation does not run the planner. After a link the planner stock differs,
  so later moves of the op can differ. Only step 8 measures this.
- One real job and two boxes show the defect. The C4 and region contour lines are
  read in the code, not measured.
- The box wall lines stand up to about 1.95 mm inside the line that touches the
  wall; the planner cell is 1.5 mm. This is a separate observation, not row 5l.

## Lead rulings, 2026-12-27

1. **S1 is accepted: the link at depth, not the overlap.** The lead read three defect lines in the G-code (`g_n30` 17374 and
   33136, `g_r29d` 18057). Example: the line falls from Z 23.525 to Z 16.500 along the side of 289 mm, closes, and does not
   cut that side again.
2. Centre-cutting tools: not in S1. They have no wedge.
3. The rim wood of 33.9 mm3 is accepted as an estimate. The real run must show the places, their height, and if a later
   operation of the same setup cuts them. A place over 1 mm high that no later operation cuts stops the commit.
4. S3 is row 42 of `QUEUE.md`. S2 and S4 are not planned: no line needs them now.
5. The base is now `e9f8607cc`: rows 29, 30 and 36 are committed. `cli_after` in `lead/cut/36/` is that code.
6. Depth of "Back rest 6 mm" in the rim wood (6.75 mm in the emulation, 6.00 mm today). Accepted in step 8 only when all
   three are true in the real run: the depth is at most 6.75 mm; the wood per mm of path at that place is below the largest
   value of the same operation today; and the operation gets no new warning. If one is false, stop.
7. **Results of the real code are accepted (2026-12-27).** `base` op 01: 1845 to 1821 s. Full program: 597m39s to 597m09s.
   The four defect lines are gone. 21 of 22 gate programs are byte-identical.
8. Decision A, the bay tip at X 514.4..520.4, Y 120.4..124.2: accepted. The lead replayed the 6 mm bit there. The wall of
   the bay stands up to 0.7 mm further in, over about 6 mm. Before, the steps of a helix entry cut that place by accident
   (levels 0.5 mm apart). It is no thin strip. Wood over 1 mm above the target: 307 places before and after, +0.16 %. The
   places themselves belong to row 34.
9. Decision B: `a_rough_takes_one_pass_per_layer`, "plateau, core / GeodesicAdaptive", deepest layer 6.98 to 7.02 mm. The
   widest deep cut falls from 1.06 to 0.50 mm. The new value goes on the list for the operator with the other moved values.
10. Decision C is row 43 of `QUEUE.md`.
