# Design: a 3D Rough takes no layer deeper than one pass (2026-12-23)

Marks: [C] read in the code, [M] measured, [I] inferred. HEAD is `68ec27cac`.
`ONE` = `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/onepass` (scripts and programs of this design).
"Limit" = Depth/Pass + stay-down clearance = `OnePass::limit_mm` (`one_pass.rs`, `OnePass::new`) [C].

## 0. What the operator can do now (question 7)

Set `depth_per_pass = 3.4` in toolpath 1 "Back bulk rough 18 mm". Change nothing else.

| Short copy [M] | path deeper than 4.7 mm | wide (> 6 mm) and deep | deepest | tp 1 time | rapid through stock |
|---|---|---|---|---|---|
| 4.125, helix (now) | 717 mm | 47 mm | 7.50 mm | 1795 s | 0 |
| **3.4, helix** | **0** | **0** | **4.60 mm** | **1920 s (+125 s)** | **0** |
| 3.3, ramp entry | 0 | 0 | 4.20 mm | 1894 s (+98 s) | 0 |

- 3.4 lowers the steps. It does not repair the rule. Over its own limit (3.95 mm) 343 mm of path stays, nearly all narrow; 1 mm of it is wide (4.51 mm deep).
- "3.3 with ramp" is the second choice. Over its own limit (3.85 mm) 464 mm stays, 2 mm of it wide (4.20 mm deep).
- The result depends on where the levels meet the plateau at Z 15.75. 3.5 leaves 9 mm of wide deep cut and 2.75 leaves 11 mm. Measure each other value and each other job again.
- The front rough needs no change. At its present `depth_per_pass = 4.0` (limit 4.5 mm) it has no cut over 4.5 mm: deepest 4.00 mm, 0.5 mm grid (`ONE/ref/nearf.py` on `lead/w/full34/all.nc`) [M].
- Another entry style, ramp angle, region order or `contour_parallel` at 4.125 does not remove the wide cuts (table in the evidence).

## 1. Recommendation

1. Cause 1 of the brief is not the cause on this job. The run logs hold no refused entry [M]. The core descent clamp makes the wood: it raises a cut that leaves the plateau, and no path of that level cuts the wedge under it.
2. First make the planner stock true (S1 the replay record, S2 the boundary). No depth rule works on a stock that has lost the wood.
3. Then add ONE rule, `complete_level`: a level is complete only when no cell that a centre can reach stands over the limit above the cutter of the next level. It cuts such a place at once, in steps of one Depth/Pass, from the open low end up.
4. The rule reads the height of the wood and not its cause. So it covers the wedge, the entry bowl, the skipped box, the wall strip and the band that a mesh contour cuts (cause 4), for both strategies, on fresh and remaining stock.
5. It replaces the P42/P43 wall pass, the P44 region contour, the P45 strip pass and the `NoCoreEntry` hold. A place that no legal path can cut is held off and reported.

## 2. The decided design

### 2.1 Owners

| Rule | Owner |
|---|---|
| How much one toolpath removes from a partly covered cell | `dexel_stock/stamping.rs::cut_cell` (no change). The planner opens the record that it reads |
| Which stock a centre can reach | `path.rs::tool_reach_cells`, on the centre polygons |
| Is this stock too tall | `one_pass.rs::OnePass::over_limit` (no change) |
| Cut the stock that is too tall | NEW `adaptive3d/complete_level.rs::complete_level` |
| Keep off what cannot be cut | `one_pass.rs::OnePass::hold_off` and `blocks`, on the residue only |

### 2.2 S1: the replay record

This is the first code stage. The design agrees with group G1-A of `planning/green_gate_2026-12-23/triage.md`: the planner and the simulation must hold the same stock. The maker of the stock is `path.rs`, not `clearing.rs` as the triage says [C].

**Open.** `path.rs::adaptive_3d_segments_probed` makes `material_stock` (`let mut material_stock = match &params.initial_stock`). Call `material_stock.z_grid.begin_toolpath(..)` one time. The argument is the value of the simulation for a cut from the top: `StockCutDirection::FromTop.cuts_from_high_side()`.
- Call it AFTER `stock.clone()`. A clone does not copy the record [C]. So no later code may clone the planner stock and stamp the clone.
- Call it AFTER the border clear and the boundary clear. `ToolpathCell::start` takes the end of the ray as its base [C], so the base must hold the cleared rays.
- Call it BEFORE the first stamp.

**Close.** Call `end_toolpath` after the last stamp and the last read of `left_stock`. The stock is local to the function, so an early return also drops the record.

**One record for the toolpath, not one for each level.** The simulation has one for each toolpath. A new record at each level takes the area mean as its base, so the true top of the strip is lost again.

**Small pieces.** They are harmless. Each of the 16 sub-samples keeps the lowest cut, and a minimum does not depend on the number, the order or the length of the stamps [C].

**Trial stamps.** There are none [C]. The only stock clone in `adaptive3d` outside the tests is the one above. `OutlineRecords::restore` takes back lists and counters, not stock. `refused_first_entry` reads the stock before the plan is stamped. If a later stage adds a trial stamp, it must work on a read and not on an undo: the record has no undo.

**A later level.** A covered sub-sample takes the lower of its height and the new cut. A sub-sample that no cut covered keeps the old height. So the strip stays in the cell. But the ray still holds the area MEAN: a strip that fills a small share of the cell reads low. For that reason `complete_level` reads the `StripTops` bound and not the mean.

**Cost** (calculated from 8 B for each cell and 64 B for each partly cut cell [C]; not measured):

| Planner stock of rivmap100 (110 x 110 mm) | cells | record, least | record, most |
|---|---|---|---|
| cell = 6 mm tool radius / 6 = 0.5 mm | 48.8 k | 0.39 MB | 3.5 MB |
| cell 0.1 mm, an assumed fine machined stock | 1.21 M | 9.7 MB | 87 MB |

The rough of rivmap100 cuts remaining stock, so it keeps the cell of the machined stock. I did not find that cell size. Time: one linear pass to open, and at most 16 compares for each partly covered cell of a stamp. No campaign file has a time for it. S1 measures both (stop rule 2).

**What stays after S1.**
- The clamp wedge (cause 1) stays in full. The stamp uses the clamped path, so the planner already knows this wood. No path cuts it. S3 is necessary.
- D-6 (cause 3) stays in full. The boundary clear removes the wood before the record opens. S2 is necessary.
- The refused bowl and the skipped box stay. The planner knows them too. S3 and S4 cut or report them.

### 2.3 S2: one boundary for the planner

- New function in `outer_band.rs`: `centre_polygons(geometry) -> Cow<[Polygon2]>`. It gives `centre_boundary`; if that is empty, it gives `boundary` as one polygon; if both are empty, none.
- The boundary clear in `path.rs` keeps each cell of `tool_reach_cells(stock, centre_polygons, tool_radius)`. It clears each other cell, as now.
- `RegionClip` is built from `centre_polygons`, not from `boundary`.
- Both apply to both strategies and both orderings. Delete `boundary_reach` and the test of strategy and ordering at the call site.
- For containment `outside` the region then ends at the polygon grown by the radius, where the centre limit is. So each level cuts the band that a disc can reach.

### 2.4 S3 to S5: `complete_level`

```rust
/// The level that the pass completes.
pub(super) struct LevelStep {
    pub z_level: f64,
    /// The next level of this plan. `None`: the last level.
    pub next_z: Option<f64>,
}

pub(super) fn complete_level(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &mut TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    step: LevelStep,
    region: Option<&AreaMask>,
    segments: &mut Vec<Adaptive3dSegment>,
    cursor: &mut PlannerCursor,
    cancel: &dyn CancelCheck,
) -> Result<LevelContourStats, Cancelled>
```

**One call site.** The end of `path.rs::clear_planned_level`, after `level_contour_pass`, for both strategies and both orderings. `waterline_cleanup` runs after it, so the mesh contour never meets a tall strip. Before the first level, call it one time with `z_level = z0 + depth_per_pass` and `next_z = Some(z0)`. On a fresh block this call finds nothing.

**The cells.**
1. `StripTops::new` gives the upper bound of the stock at each cell. Do not read `stock_top_z_at` here: a partly covered cell reads too low.
2. With a next level: a cell counts when `over_limit(bound - lowest_cutter_over(cell, next_z))`.
3. At the last level: a cell counts by the present rule of `standing.rs::standing_cells` with `strips = true`.
4. A cell counts only when a legal centre covers it in full: inside the centre clip, inside the area mask, at its own level floor. The other cells are the wall or belong to another job.
5. A cell of a piece that `rest_region_filter` skipped does not count. That piece is for another tool. It is residue (below).

**The lines.** Take the outlines of the cells as `strip_pass` does (marching squares, then `grow_open_side`). The first line is `contour_line_inset` inside the outline. Add more lines, one stepover apart, until the inset is empty. The present passes cut one line only, so a place wider than the tool would keep a core.

**The cut.** Use `contour_rounds` with the reads of `ContourRule::Region` and the `StripTops` state: one Depth/Pass per round, then read again. Change `emit_runs` in three points:
1. A run starts at the end with the lower disc top (the bound), not at the nearest end. A closed ring starts at its point with the lowest disc top. A tie goes to the nearest.
2. When the disc at the start is open at the target Z, the tool goes down there with no cut and cuts UP into the wedge. A climb has no core limit (`CoreZone::clamp_descents` raises descents only [C]).
3. When no point is open and the tool has a core (`tool::body::core_of` is `Some`), the run starts at the disc top and goes along the line. The clamp gives the legal slope. The next round starts again from the lowest point. This is the longer ramp that the brief asks for.

The entry still goes through `routed_entry`. The path still goes through `push_segment_with_stamp` and `emitted_cut_path`. Add no depth rule there.

**The dial.** `min_region_cut_length_mm` does not drop a place that is over the limit. It still drops a place at the last level. This is a behaviour break; state it in the commit and in `FEATURE_CATALOG.md` if the dial is listed there.

**The residue.** After the rounds, a counted cell that still stands is residue: its entry is refused, its line has no room, or the filter skipped it. Record it in `ctx.unplanned` with its `LeftWhy`, and in a new `OnePass::residue: RefCell<BTreeMap<(usize, usize), f64>>` (cell, bound). `hold_off` and `blocks` read ONLY the residue, on fresh and remaining stock. `OnePass::on` goes away.

### 2.5 What goes away

`region_wall_pass`, `region_contour_pass`, `strip_pass`, `WallRule`, `ContourRule`, `wall_point_ships`, `fresh_line_shift`, `leave_no_core_entry_parts`, `OnePassHold::{RemainingStock, FreshStock}` and `OnePass::on`. The dial becomes `one_pass: Option<LinkKinematics>` only if `run_feed_cap` or the run join still needs the timing; else delete it. `unleave_cut_pieces` moves to `complete_level.rs`. `StripTops` and `contour_rounds` move there too.

## 3. Stages, in order

One implementer does one stage. The lead commits each stage. No golden is re-blessed before S6, but each stage lists the goldens that move.

| Stage | Owned files | Proof (gate) |
|---|---|---|
| **S0** sentry, red | `tests/a_rough_takes_one_pass_per_layer.rs`, `tests/common/deepest_layer.rs` | Red today on at least: bowl or plateau with core, wall strip, boundary `outside`. The controls of section 4 are green |
| **S1** replay record | `adaptive3d/path.rs`, `tests.rs` (parity tests only) | The four `planner_sim_dexel_parity_*` lib tests are green. Report `_p43`, `_p44`, `_p22f2`, `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4`: the number before and after. `--lib _p39` to `_p46` |
| **S2** boundary | `adaptive3d/path.rs`, `outer_band.rs` | The `outside` cases of S0 are green for both strategies. `adaptive3d_boundary_clear_parity`, `adaptive3d_boundary_clip_leaves_no_phantom_stock_g_boundaryphantom`, viz `new_3d_op_boundary_is_silhouette_plus_tool_r2`. Containment `inside` and `center`: compare the program before and after, and report each change |
| **S3** `complete_level`, Geodesic, all levels but the last | new `complete_level.rs`; `path.rs`, `level_contour.rs`, `clearing.rs` | S0 green for Geodesic on fresh stock. `region_wall_pass` and its rules are deleted. The run of section 5 |
| **S4** last level, residue, remaining stock | `complete_level.rs`, `one_pass.rs`, `standing.rs`, `left_stock.rs`, `clearing.rs`, `compute/execute/rough_3d.rs`, `mod.rs` | S0 green on remaining stock. `strip_pass`, `region_contour_pass`, `leave_no_core_entry_parts` and `OnePass::on` are deleted. `a_rough_publishes_the_regions_it_leaves_d44`, `a_derived_rest_rough_cuts_only_the_leftovers_d44`, `a_rest_consumer_stays_inside_the_source_boundary_d48` |
| **S5** Contour Parallel | `path.rs`, `clearing.rs` | S0 green for Contour Parallel. D-4 (`findings_D.md`): the 1155 mm² ring is cut or is reported |
| **S6** close | goldens, `adaptive3d/CLAUDE.md`, `planning/folder_notes/rs_cam_core__adaptive3d.md` | The lead re-blesses after it reads each delta. The full gate of the lead |

Each stage also runs: `adaptive3d_planner_never_ahead_of_emitted_path`, `adaptive3d_plan_matches_merged_path_g_plansimgap`, `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`, viz `--lib`, then clippy.

## 4. The sentry

**The measure.** Use a grid of POINTS, not of dexel cells. A point is cut or it is not, so no blend can hide a strip. The P45 fixture in `adaptive3d/tests.rs` (`wall_strip_fixture_p45`) already measures this way; move that measure to `tests/common/deepest_layer.rs`. Read the emitted `Toolpath`, not the planner stock.

- For each fed move, a point under the disc loses `height - cutter Z`. A vertical descent counts as one move, also when it has many pieces.
- Helix and ramp entries have their own rule (`a_rough_plans_its_cut_and_link_descents_...`). Leave their spans out, but keep their cut in the grid.
- Assert: no point loses more than `limit + cut tolerance`. Take the limit from the parameters of the fixture.
- Assert also: the wood that stands at the end is not more than before the stage, or it is in `left_stock`. Without this assert a rule that only holds off is green.

**The cases** (each with Geodesic Adaptive and Contour Parallel):

| Case | Stock | Tool | Shows |
|---|---|---|---|
| Plateau that ends between two levels, with a drop of 0.8 of one pass | fresh | with core | the clamp wedge (cause 1) |
| The same | fresh | centre cutting | control: green for the wide cut today |
| Bowl with no legal helix at its floor, with one more level below it | fresh | with core | the refused entry |
| Block 60 x 60 x 20 mm in stock 70 x 70 x 25 mm (`ONE/ref/small.stl`), 6 mm tool | fresh | with core, centre cutting | the mesh contour in a band that the levels left (cause 4). Wide with Geodesic Adaptive; at most 1.34 mm wide with Contour Parallel today |
| `sweep_wall_fixture_p43`, `slot_fixture_p44` | fresh, remaining | their own | wall band, slot |
| Island and slot 6 mm wide, as in `findings_D.md` D-2 | fresh | flat | wall strips (cause 2) |
| Boundary with containment `outside`, stock wider than polygon + 2 radii | fresh | flat | cause 3 |
| Boundary `inside` and `center` | fresh | flat | control |
| `deepest_cut_on_rib_fixture_p41` | remaining | flat | a level that starts under tall stock |

**Injections. Each must go red.**
1. Remove the `begin_toolpath` call: the parity tests and the island case.
2. Give the boundary clear `boundary` in place of `centre_polygons`: the `outside` case.
3. Start each run at its high end: the plateau case with the core tool. The control stays green.
4. Read `stock_top_z_at` in place of the `StripTops` bound: the wall band case.
5. Return from `complete_level` with no cut: the plateau, bowl and island cases.
6. Hold off all counted cells and cut none: the depth assert stays green, the standing wood assert goes red.

If an injection stays green, the fixture is wrong. Correct the fixture before the next stage.

## 5. Stop rules

Stop and report to the lead when one of these is true.

1. S1: a parity test stays red. Then the record is not the full cause of G1-A.
2. S1: planner memory or time on the back rough grows by more than 10 %. The record adds one `ToolpathCell` per ray.
3. S3: tp 1 of the short copy (`lead/w/base.toml`, 4.125) takes more than 1920 s. That is the time of the workaround with no code change. A slower correction has no value over 3.4.
4. S3: the short copy has a wide cut over 4.7 mm, or `ONE/wedge.py` finds a place of 25 mm² or more over the limit.
5. S3 or S4: the deepest cut of a case goes UP. This occurred in P41 on fresh stock (10.0 to 14.5 mm).
6. S4: the standing wood of the wanaka back or of rivmap100 goes up.
7. The rounds of one place do not end after `ceil(height / Depth/Pass) + 1` rounds plus the ramp rounds of point 3 in 2.4. Do not add a constant to end them.
8. A stage needs a change in `CoreZone`, in `emitted_cut_path` or in a segment door.

---

## Evidence (for the lead)

### E1. Question 1: the path of each cause

**Cause 1: the core descent clamp, not the refused entry.**

Code path [C]: `path.rs::emitted_cut_path` drapes the cut, then `clamp_descents_to_limit` calls `CoreZone::clamp_descents` (`tool/body.rs`). The slope limit is protrusion / core = 1.0 / 8.0. The emitter and the stamp use the same function, so the planner stock knows about the wood. No code reads it before the next level cuts.

Numbers [M]: levels are 20.625, 16.5, 12.375 and 8.25. The plateau is at Z 15.75. At level 12.375 the tool must go down 3.375 mm, which needs 27 mm of path. The wood under that slope stays. The last level takes up to 15.75 - 8.25 = 7.5 mm. The measured maximum is 7.50 mm.

Proof 1, `lead/w/base.nc` [M]: lines 21195-21207 go down from Z 15.750 to 12.375 from (381.89, 238.72). Line 28919 then cuts from 14.811 to 8.25 at (387, 240), and line 28914 from 14.393 to 8.25 at (387, 248). This is the first place in the list of the lead.

Proof 2, `ONE/prov.py`: the area cut over 4.7 mm, by the move that left the wood [M].

| Left by | base | cc (centre cutting) | contour_parallel |
|---|---|---|---|
| a descent at the clamp slope | 848 mm² (max 7.42) | none | 270 mm² (7.41) |
| flat at Z 12.4 | 244 (7.26) | - | - |
| plateau edge, Z 15.8 | 124 (7.50) | 85 | 1262 (7.50) |
| a climb | 38 | 46 | 51 |
| other | 42 | 52 | 61 |

I did not find why Contour Parallel leaves the 1262 mm² at the plateau edge. S5 must find it before it changes code.

Refused entries: the short-copy logs hold none [M]. The log of the full job at 3.4 (`lead/w/full34/log.txt`) holds one, for the toolpath at index 14, at X309.28 Y260.09 Z18.30 [M]. The front rough leaves 344.7 mm² as `NoCoreEntry` (keepdown report of 2026-12-19). They do not explain the back rough. The end of E1 says what they do on other jobs.

**Cause 2: the planner stock loses thin strips (D-2).** `adaptive3d/` never calls `begin_toolpath` [C]. The simulation does (`dexel_stock/simulation.rs`). So each planner stamp blends a partly covered cell again, and the strip goes to zero in the planner and stays in the wood. `planning/green_gate_2026-12-23/triage.md` (G1-A) measures this: four parity tests are red, worst cell 8.516 mm; the p43 fixture falls from 8.98 to 3.75 mm when the wall line reads `conservative_top_at`. That the record alone is the full cause is [I]. S1 decides it.

**Cause 3: the boundary clear (D-6).** `path.rs`, block "Boundary clip on the internal stock" [C]. Contour Parallel and By Area clear every cell outside the polygon. Geodesic with Global keeps polygon + radius, but `RegionClip` stops the regions at the polygon. With containment `outside` the centre limit is polygon + radius, so a disc reaches polygon + 2 radii. No level cuts that band. A later contour goes there at full depth: 19.5 mm deep, 2.42 mm wide (`findings_D.md`, `b_outside.nc` lines 2482-2485) [M]. That `waterline_cleanup` writes that contour is [I].

**Cause 4 (new): a mesh contour cuts a band that the levels left.** The stock band round the block is 5 mm wide and the tool is 6 mm, so Geodesic Adaptive leaves it at seven levels, from Z 16 down, with `why="no field"` [M]. `waterline_cleanup` has no hold on fresh stock, because `OnePass::on` is false [C]. In `small_plunge_yes_geodesic_adaptive.nc`, lines 2449-2450, the contour goes from Z 20.5 to Z 7 and cuts along Y 39.5 to 64.25: 13.5 mm deep and 6.0 mm wide at Depth/Pass 3.0 [M]. Contour Parallel writes the same contour (lines 576-577), but its levels leave no such band: over the whole program its cuts over 3.6 mm are at most 1.34 mm wide [M]. So the wide cut is shown for Geodesic Adaptive only. The tool there has centre cutting, so the core is not the cause. The contours of the levels before and after it stay at Z 20.5. That contour line is one radius from the block wall, so the lift can change between the block top and the level by a rounding step [I]. This tie is a finding of its own. `complete_level` cuts the band, and `blocks` on the residue holds the contour off. S4 must show this case green.

**Can the refused entries of 29f1ddeff and 363f39f98 leave double depth on another job? Yes, the code permits it.** I did not see it in the back rough or the front rough of this job. The refusal at index 14 of the full job is not measured.

- [C] At the level of the refusal, `plan_and_emit_region` takes the bowl (a disc of R round the seed) out of the outline. The disc stays whole.
- [C] At each lower level, `leave_no_core_entry_parts` takes the bowl out of the REGION. The outline then grows, and the plan sets in by R again. So a centre can stand at the edge of the bowl, and its disc reaches into the bowl. The wood there is two passes high or more.
- [C] On fresh stock no hold is active. Contour Parallel does not call `leave_no_core_entry_parts` at all, and it records nothing (D-4).
- [M] I ran 24 programs (two parts, three entry styles, core and centre cutting, two strategies; `ONE/ref`). The helix gives no refusal. Plunge and ramp give 7 to 11 with Geodesic and 2118 to 2429 with Contour Parallel. Centre cutting gives none.
- [M] Nine refused places have a level below them: seven on the small block, one on the islands part, one on the front rough of the full job (G-code X372.28 Y281.09).

| Result at the nine places [M] | places |
|---|---|
| The disc never comes down to its level: the wood stays | 5 (one is the front rough) |
| A lower cut takes the bowl over the limit | 1: 3.82 mm deep, 5.24 mm wide, limit 3.5 (`small_plunge_no_geodesic_adaptive.nc` line 6821) |
| Cut with no excess of the bowl itself | 3 (two have thin strips over the limit) |

The one deep cut is the contour of cause 4 and not a region pass. So the reach of a region pass into a bowl is read in the code and is not shown in a program. The usual result is standing wood. S0 needs a bowl fixture with a level below it.

### E2. Question 2: the three options

| | A: go back up each clamped descent | B: hold off and report | C: complete each level (recommended) |
|---|---|---|---|
| Depth | Corrects the wedge only | Holds the limit where the read is true | Holds the limit for all causes, after S1 and S2 |
| Unfinished stock | None from the wedge. Bowl and strip stay | Grows at each lower level: a pillar with a held disc round it | Only what no legal path reaches. It is reported |
| Time [I] | At most 28 s on this job (2 x 934 mm at 3999 mm/min) | Less than now, plus a second operation | Few entries (46 places), short lines (343 mm). Not measured |
| Risk | Low. It cuts back also where the next pass clears the wedge | High. P41 on fresh stock: 10.0 to 14.5 mm deep | Medium. A new pass on all roughs. S0 and the stop rules bound it |

C uses the cut of A (from the low end up) and keeps B for the true residue.

The size of the work, `ONE/wedge.py` [M]:

| Program | limit | places over the limit | area | places of 25 mm² or more | sum of extents, places of 5 mm² or more | clamped descents |
|---|---|---|---|---|---|---|
| base 4.125 | 4.675 | 46 | 1312 mm² | 8 | 343 mm | 125 |
| 3.4 | 3.95 | 40 | 270 mm² | 1 | 155 mm | 126 |
| 3.3 + ramp | 3.85 | 42 | 363 mm² | 4 | 246 mm | 131 |
| contour_parallel 4.125 | 4.675 | 13 | 1676 mm² | 3 | 372 mm | 111 |

### E3. Question 3: one owner

One rule covers all causes for the CUT. It is not enough alone. The rule reads the planner stock, and causes 2 and 3 are errors of that stock: the wood is not in it. So S1 and S2 correct the input, each at its one owner. After them the rule needs no case for a cause, a strategy or a stock kind.

Fresh and remaining stock still have different cells (fresh: tool radius / 6, 1.5 mm here). The `StripTops` bound is safe on both: a coarse cell can only read too high. The cost is a cut in air along some walls. The P43 wall line already pays this on fresh stock [I]. Stop rule 3 bounds it.

### E4. Question 5: goldens, tests and time

Tests that touch the changed paths (from `rg`; that they move is [I]):

- S1, all roughs: `every_op_keeps_its_toolpath_g_opgolden` (cells `adaptive3d/fresh`, `/rest`, `/ramp_geodesic`, `/by_area_helix_cp`; 52 cells are red now for another reason), `adaptive3d_emission_byte_parity`, `adaptive3d_interior_cell_parity_f029`, `adaptive3d_by_area_matches_global_stock`, `geodesic_adaptive_*`, `a_geodesic_*`, `wanaka_*`.
- S2: the three boundary tests in section 3, `adaptive3d_planner_stock_xy_f027`.
- S3 to S5: lib `_p41` to `_p46`. Tests of a deleted function go; their fixtures move to S0. `the_one_pass_dial_off_keeps_the_plan_without_the_rule_p41` goes with the dial. The `_p44` tests of the length dial change, because the dial no longer drops a place over the limit. `air_ladder_emitted_z_levels_g_airladder`, `adaptive3d_commanded_ladder` and `adaptive3d_post_tsp_z_monotonicity` can move, because the pass adds cuts at Z values between levels.

Do S1 and S2 before any re-bless of an `adaptive3d` golden.

Time: I ran no code of this design, so there is no measured effect. The wanaka back rough has room for 125 s before the workaround is better. I did not run rivmap100. Measure both before S1 and after S1, S3 and S4, with one program each.

### E5. Question 7: all runs of the short copy

All runs ended with code 0. Toolpath 0 takes 440 s in each. "Wide" is the length wider than 6 mm and deeper than 4.7 mm. A dash is not recorded here.

| Variant | path > 4.7 mm | wide | tp 1 | total | rapid through stock |
|---|---|---|---|---|---|
| 4.125 (base) | 717 mm, max 7.50 | 47 mm | 1795 s | 2236 s | 0 |
| ramp entry | - | 58 | - | 2151 | 0 |
| by_area | - | 47 | - | 2158 | 0 |
| ramp angle 7 | - | 47 | - | 2217 | 0 |
| contour_parallel | - | 28 | - | 2139 | 0 |
| 3.5 | about 220 mm, max 6.02 | 9 | 1955 | 2395 | 0 |
| **3.4** | 0, max 4.60 | 0 | 1920 | 2361 | 0 |
| 3.3 | 10 mm, max 5.62 | 0 | 1928 | 2368 | 1 |
| 3.3 + ramp | 0, max 4.20 | 0 | 1894 | 2334 | 0 |
| 3.3 + stepover 5.0 | 3 mm | 0 | 1982 | 2422 | 0 |
| 3.2 | 7 mm, max 5.03 | 0 | 2117 | 2557 | 1 |
| 2.75 | 219 mm, max 6.17 | 11 | - | 2878 | 0 |

3.4 leaves the same stock as the base: the same finding (3 places, 141.8 mm²), and 2644.3 against 2645.5 cm³ over Z 8.25 [M].
Do not use 3.3 or 3.2 with the helix entry: each has one rapid through stock.

### E6. Not proven

- No code of this design ran. Section 2 is a design from the code and from the measured programs.
- rivmap100 is not measured, and neither is the time of `complete_level` or of the replay record.
- The front rough is measured for depth only, at 0.5 mm, with Depth/Pass 4.0.
- The measuring grid is 0.5 mm. A cut one cell wide can be an effect of the grid.
- The effect of S2 on containment `inside` is not known: the regions then end at the inset polygon, not at the outline.

## Lead rulings (2026-12-23)

1. Accepted: the order S0, S1, S2, then one rule `complete_level` that replaces the P42 to P45 passes.
2. After S2 the lead measures the wanaka back rough, the front rough and rivmap100 again before S3 starts. S3 stays
   necessary for the wedge of the descent clamp, but its size can change.
3. S1 also answers one more question: with the helix entry, Depth/Pass 3.2 and 3.3 give one rapid through stock on the
   short copy. A wrong planner stock can cause that. Run both values before and after S1, and name the place of the rapid.
   If it stays, it is a finding of its own.
4. S5 does not start before the cause of the 1262 mm2 at the plateau edge (Contour Parallel) is known.
5. An expected value changes only in S6, with the commit that moved it and the proof that the new value is correct.
6. S0 starts after the repair of the dropped offset loops (`fix_ringdrop_report.md`) is committed: the front rough logs
   55 dropped loops, so its planner regions change with that repair.

---

## Addition of `fix-onepass` (2026-12-24): the plan for S3, and its price

I wrote this section. It does not change the text above. No code of S3 ran.
[M] measured, [C] read in the code, [E] estimate: extra visits that I put in a program, on the clock of `cli_3g nc-time`. [I] inferred.
Scripts: `od.py` (places over the limit), `vis.py` (time of the visits), in `cut/onepass5`.
"S1 + P1" is `s1_entry.patch`. "Visit" is one extra cut at one place on one level, with its retract and rapid.

### A1. Answer

- **The design on `s1_entry.patch` is too expensive for what it repairs.** I recommend a smaller S3 on HEAD, after row 3k.
- The wide deep cuts are only in the back rough. rivmap100 has none, and the front rough has none.
- S1 + P1 does not remove these wide cuts: 841 of 1255 mm2 stay. It adds 97 to 659 s to three board jobs before S3 cuts anything.
- The smaller S3 costs about 23 to 31 s on the back rough. It needs no S1, P1 or P2, so it does not bring their posts, entries or nut rapid.

### A2. Where the deep cuts are

A place is an area that one fed move lowers by more than the limit. "Width" is the largest circle inside the place. I leave out places under 0.3 mm: many are single grid cells at the tool rim. Limits: back rough 4.625 mm (4.125 + 0.5), board jobs 2.5 mm, rivmap100 8.5 mm. [M]

| Program | HEAD: places, area, widest | S1 + P1: places, area, widest |
|---|---|---|
| back rough 4.125, 3 mm and wider | **7, 1255 mm2, 17.4 mm** | 5, 841 mm2, 17.4 mm |
| back rough 4.125, 0.3 to 3 mm | 16, 80 mm2 | 19, 96 mm2 |
| rivmap100 | 0 | 0 |
| `-17.0_center` | 0 | 0 |
| `-9.3_center` | 5, 8.9 mm2, 0.75 mm | 5, 5.2 mm2, 0.55 mm |
| `9.3_center` | 4, 40.6 mm2, 1.43 mm | 7, 21.5 mm2, 1.12 mm |
| `-17.0_inside` | 2, 5.0 mm2, 0.95 mm | 2, 5.1 mm2, 0.95 mm |
| `-9.3_inside` | 0 | 0 |

- The board strips have the full height, 22 to 24 mm. A strip of 1.43 x 24 mm is about 34 mm2 of section. A normal cut of that job is 2 x 2 = 4 mm2. So a thin strip is not harmless.
- `m4_adaptive3d_*` also shows one place of 2.90 mm over 1214 mm2. That job has a second op with Depth/Pass 3.0. I did not trace which op cuts the place.

### A3. The full S3 on `s1_entry.patch`

One rule for all: after each level, `complete_level` cuts each place that is over the limit above the cutter of the next level. A visit takes 3.3 to 3.6 s on the board jobs [E].

| Item | Rule that owns it | Level | Expected seconds |
|---|---|---|---|
| Posts of 22 and 24 mm | `over_limit` against the next level. At the last level, the rule of `standing_cells` | each level from the first; at most 11 visits per post at Depth/Pass 2.0 | about 37 s per post. `9.3_center`: 4 posts, 150 s. `-17.0_center`: 75 s for the two large posts, 410 s for all 11 |
| Added entries (+82, +635, +408 s) | No cut. `complete_level` runs before the next level, so the entry read finds one level of wood and not the full strip | each level | at best back to the base: -82, -635, -408 s [I] |
| `sweep wall` 5.62 mm | `over_limit` on the wall band | the level above the 5.62 mm cut | one visit; not timed |
| Strip at (6.93, 5.58) | `over_limit` | each level, -2 to -24 | at most 37 s; it is a part of the visits below |
| `deep_cell` (P2) | P2, the highest covered sample less the cutter. No cut | each hold test | 0 s. `slot 6 mm, remaining` must go from 20496 to 9755 mm3 or less |
| d55, 3 strokes | Not S3. Remaining stock keeps no samples, so the read can not tell a cell that is 1/16 cut from a full one. Owner: S4 | the first entry | one extra stroke in air. The value of the test stays 1, and the test stays red until S4 |
| Nut on rapids, 0 to 1 | No rule for the nut. The strip at (6.93, 5.58) goes down with each level, so the rapid at (16.412, 8.713) finds no wood | each level | 0 s |

**Not covered:** the nut on fed moves also goes up with S1 + P1: 1039 to 1105 in `9.3_center`, 953 to 973 in `-9.3_center` and 262 to 266 in `-17.0_center`. I do not know if S3 brings it back to the base. The landing condition needs that.

The posts are all of the wood that S1 leaves. In `-17.0_center`, 20.5 mm2 x 22 mm = 451 mm3, and S1 leaves 448 mm3 more. In `9.3_center`, 21.1 x 24 = 506 mm3 against 494 mm3. So the seconds for the posts have wood.

Balance, with all added entries gone (the best case):

| Program | Base | S1 + P1 | Visits [E] | After S3, best case |
|---|---|---|---|---|
| `-9.3_center` | 3591 | 4250 | +162 | about 3780 (+190) |
| `9.3_center` | 5969 | 6401 | +247, posts +150 | about 6390 (+420) |
| `-17.0_center` | 1147 | 1244 | posts +75 to +410 | about 1240 to 1570 (+90 to +425) |
| back rough 4.125 | 2333 | 2283 | +84 or less | 2367 or less; 2315 with row 3k |

A visit at a retract is the expensive case. A visit with a stay-down link costs less; I did not time it.

**The smallest set that can land together: S1, P1, P2, S3, and the stages S4 and S5.**
- S4: S1 changes roughs on remaining stock too (`slot 6 mm, remaining`, d55).
- S5: S1 + P1 makes the extra Contour Parallel job with containment `inside` slower, 2372 to 3624 s. That breaks the time rule, and S3 is for Geodesic only.
- Only S2 and S6 stay out. So this is nearly the full design in one commit, and three board jobs can still be slower.

### A4. The cheaper choice

1. **Row 3k first**, on HEAD (`design_3k_helix_repeat.md`).
2. **S3-small on HEAD**: `complete_level` for the wide places, for Geodesic, at each level but the last.
3. The thin strips stay as they are today. They get their own row, with their cost, for a decision of the lead.

**Why S3-small needs no S1.** The planner stock of HEAD has two reads [C]:
- `stock_top_z_at` is the cell mean. It can only be too low. So a cell that it shows over the limit is really over it, and no visit cuts air.
- `StripTops` starts from `conservative_top_at`, which only a full cover lowers. It can only be too high. So it is the safe height for the entry and for the depth of the run.

The rule uses the first read to FIND a place and the second read to CUT it.

**What it finds.** A cell that no disc touched is exact on HEAD. A place holds such a cell for sure when its width is 2.8 cells or more. The cell is one sixth of the tool radius (`path.rs:1106`): 4.2 mm for the 18 mm bit and 1.4 mm for a 6 mm bit. A narrower place is found only where a full cell falls inside it.

| Back rough 4.125, short copy, machine clock | Seconds |
|---|---|
| HEAD, 4.125 | 2333 |
| HEAD, 3.4 (the workaround today) | 2458 |
| 3.4 with row 3k | 2396 |
| 4.125 with row 3k | 2237 |
| 4.125 with row 3k and S3-small: 5 places, 1072 mm2 (certain) | about 2260 (+23) [E] |
| the same with all 7 places of 3 mm and wider, 1255 mm2 | about 2268 (+31) [E] |
| the same with all 23 places | about 2321 (+84) [E] |

- With row 3k and S3-small, the back rough at 4.125 is about 130 s faster than the workaround with row 3k. It is also faster than the program of today.
- On the board jobs S3-small finds at most the widest strips: `9.3_center` two places, 39.8 of 40.6 mm2, +103 s [E]; `-9.3_center` one place, +38 s [E]. The other board jobs, rivmap100 and the front rough keep their moves.
- These seconds have wood: the place that today comes off in one deep cut.

**What S3-small does not repair:**
- Strips that no full cell shows: in the back rough up to 16 places, 80 mm2 in total, up to 7.50 mm deep.
- Depth in Contour Parallel, on remaining stock and at the last level.
- The wrong planner stock (group G1-A of the triage). Its parity tests stay red.

**Until S3-small lands,** the workaround stays the safe setting. I replayed the 3.4 program again: over 4.7 mm it has only single grid cells at the rim, 1.3 mm2 in total.

### A5. S3-small: the stage

| Point | Rule |
|---|---|
| Files | new `adaptive3d/complete_level.rs`; `path.rs` (one call at the end of `clear_planned_level`); `level_contour.rs` (`StripTops`, `contour_rounds` and `emit_runs` become shared) |
| Cells | `over_limit(stock_top_z_at - lowest_cutter_over(cell, next_z))`, and only where a legal centre covers the cell in full |
| Cut | section 2.4: from the open low end up, one Depth/Pass per round, `StripTops` for the depth |
| Not now | no deletion of the P42 to P45 passes, no change in `one_pass.rs`, no residue map |
| Red first | the plateau case with the core tool. Injections 3 and 5 of section 4 |
| Speed gate | short copy at 4.125 with row 3k: 2321 s or less in total (the estimate for all 23 places). rivmap100, the front rough and the board jobs with no place: equal programs |
| Safety gate | contacts of the cutter, shank and nut not higher than the base; standing wood not higher |
| Stop | a place of 4.2 mm or wider stays over the limit; or a visit cuts no wood |

The refused-entry bowl and the band of cause 4 have the same trigger. I did not measure if S3-small cuts them. The sentry decides.

**Risk.** A new cut changes the stock, so the later levels can take another path. The times above do not hold that effect.

**Questions to the lead.**
1. Is S3-small on HEAD accepted in place of the landing of A3?
2. Do the thin strips of the board jobs get their own row? They are up to 1.43 mm wide and 24 mm deep.
