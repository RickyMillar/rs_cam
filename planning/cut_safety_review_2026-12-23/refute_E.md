# Refutation of findings_E (2026-12-23)

I tried to disprove eight findings. None falls. Three are smaller than stated (E-4, E-5, E-6). E-1, E-2 and E-3
have ONE cause. E-7 is a different fault: the move is checked, but the code then discards the result.
Marks: [C] read in the code, [M] measured by me with my own models and my own checker, [I] inferred.

| Id | Verdict | Severity | Reason in two sentences |
|---|---|---|---|
| E-7 | STAYS | part | Flat 6 mm, default values: 0.59 to 1.63 mm on 8 of 8 random pockets, 0.97 mm on a plain pocket. `apply_lead_in_out` lifts the last lead point over the rim and then puts the deep point back. |
| E-1 | STAYS | part, on a pocket with sides on the sampling lattice; small elsewhere | 0.861 mm on a 24 x 24 pocket with sides on whole millimetres, 0.156 mm on the same pocket moved by 0.13 mm. The message "The toolpath is safe" is false, because the clamp checks points and not moves. |
| E-2 | STAYS | quality at the default spacing, part with a coarse spacing | 0.08 to 0.45 mm at defaults, with both ends of each move clean. On terrain it is 0.17 mm or less. |
| E-3 | STAYS | part with offset passes | 0.28 to 0.37 mm on random pockets at defaults, 1.50 to 2.06 mm with 3 offset passes of 1 mm. The cause is the cause of E-2. |
| E-5 | STAYS SMALLER | quality | At defaults 4 vertices of about 5,500 are inside the wall on 2 of 9 models, 0.196 mm at most. The other 7 models are clean; the cause is a half-cell fallback in the contour code. |
| E-6 | STAYS SMALLER | quality, no cut into the part | The skin is real with the default ring rule, but `iso_field = true` removes nearly all of it. `unified_finish` with a tapered ball leaves almost none on a block. |
| E-4 | STAYS SMALLER | quality | 2 of 10 blocks stop one tool radius below the rim, 0 of 10 pockets do. It depends on the position of the wall on the sampling lattice. |
| E-8 | STAYS | quality | Ball 5.9 or 3 mm gives 1 `G1` line where ball 6 gives 465 to 768. The job reports "no cutting move", so it is not silent. |

**The operator's job.** Its scallops already use the chord check and all have `iso_field = true` [C].
- E-2 in `scallop`: does not occur at a relevant size. Terrain: 0.042 mm at most, no move above 0.05 mm [M].
  A sharp vertical box edge: 0.04 to 0.10 mm [M].
- E-6 in `scallop`: practically does not occur. With the rivmap100 values the skin is 0.52 mm or less at isolated
  points, and 0 % of the floor band is above 0.5 mm, even beside a vertical wall [M].
- `project_curve` has no chord check [C], so E-2 can occur. Along the rivmap100 rivers it is 0.081 mm at most at
  spacing 0.5, and 0.062 mm at 0.25 [M]. The cut itself is 1.0 mm deep. The config doc states this error.
  No change is necessary.

## Changes, in the order I recommend

### 1. E-7: a lead that cannot reach the cut start safely is not made

- Change: `dressup/mod.rs`, `apply_lead_in_out`, the `closing` block. `held.pop()` gives the lifted end. If its Z is
  above `plunge_end.z` by more than `ChordLift::SURFACE_OP.tolerance_mm`, skip the lead and keep the plunge of the
  generator. The function already does this when the probe loses contact.
- Apply the same test to the lead-out: a lifted `cut_end` keeps the retract.
- Do not remove `held.push(plunge_end)`. P48b (commit `1d168f71c`) needs the cut start for the arc fit and the clip.
- Sentry: `steep_shallow`, flat 6 mm, defaults, a pocket with vertical walls. No feed goes more than 0.05 mm into the
  solid, measured between the ends of each move. Red today (0.97 mm).
- Injections: remove the test; compare with the lifted lead start and not the lifted end; test the lead-in only.
- Tests that can move: `a_lead_arc_over_a_surface_holds_the_leave_p48`, `steep_shallow_cuts_only_the_rest_w6_4_6`,
  `a_pass_with_no_stated_side_gets_no_lead_without_a_probe_p6_0c`, the `steep_shallow` golden.
- Ruling: not necessary. Some passes lose the lead arc and start with a plunge.

### 2. E-1, E-2, E-3: one owner for the straight move between two surface points

The owner exists: `surface/chord_refine.rs`. `scallop` and `unified_finish` use it, and they are the clean ones.
`finish/CLAUDE.md` already states the rule for "every straight feed". Six operations do not call it.

**Design**

- New `refine_path(points: &[P3], ctx: &ChordRefineCtx) -> Vec<P3>` in `chord_refine.rs`. Input points stay; the
  function only inserts points. `refine_fed_cut_chords` and `refine_path` share one kernel.
- **Free pre-check, new.** Let `r` be the corner radius of the tool. A move with clean ends and a 3D length `L` cannot
  go deeper than `r - sqrt(r^2 - L^2/4)`. If that is within the accepted error, do not probe the move. The proof is in
  the evidence. It held on each of the 115,318 moves that I tested. For a flat end mill `r = 0`, so each move is probed.
- **Detect with the reduced tool, insert with the full tool.** A tool that touches a vertical wall reads the top of the
  wall. The full tool would put false points along each wall. The reduced tool is `model_gouge::reduced_tool_config`
  with `MODEL_GOUGE_TOL_MM`. The doc of `ChordLift` gives the reason for the full tool at the insert.
- **Wall jump.** `CHORD_REFINE_MAX_DEPTH` 5 stops at 1/32 of the move, which is too coarse for a long move over a wall.
  Use the bisection of `chord_lift::lift_chords_to_leave` (`samples_of`). Move it to one shared function that both
  files call; do not copy it.
- **Tolerance.** `ramp_finish` and `steep_shallow` use their `tolerance`. The operations with no such field use one
  named constant, equal to the 0.05 that `ScallopConfig`, `UnifiedFinishConfig`, `SteepShallowConfig` and
  `RampFinishConfig` share today; those defaults then read the constant. Do not use 0.02 (`SURFACE_OP`): it adds 57 %
  and not 11 % moves on the rivmap100 terrain.

**Edits, with a gate after each step**

1. `chord_refine.rs`: `refine_path`, the pre-check, the reduced probe, the shared jump search. Gate: the `--lib`
   tests of `surface`, `fed_chords_ride_the_surface_g_tierburial`, `scallop_isofield_gouge_m4`; the scallop and
   unified goldens. If a golden moves, read the reason before you continue.
2. `ramp_finish.rs`: call `refine_path` after `simplify_path_3d` and before `emit_path_segment_with_intent`. The
   annotations hold move indices, so the call must be before the emit. Gate: the sentry, ball and flat.
3. `finish/pencil/chain_paths.rs`, `paths_from_sampled`: centre line and offset passes. Gate: the sentry with 3 offset passes.
4. `steep_shallow.rs` (`emit_steep_passes` with `level_check`, `emit_shallow_run`), `radial_finish.rs`,
   `spiral_finish.rs`: the point list before the emit. Gate: the sentry for each.
5. `compute/execute/finish_raster.rs` (`drop_cutter`) and `horizontal_finish.rs`. Use `refine_fed_cut_chords` only
   where no annotation holds an index yet. Gate: the sentry for each.
6. Correct the texts: `geom.ramp_reach_clamp` (`diagnostics/adapters/from_generation.rs`), `trace/narrate.rs`, and the
   list of operations in `finish/CLAUDE.md`. Until step 2 ships, "The toolpath is safe" must go from both messages.

- Sentry (red today): one table over the six operations, with a ball and a flat tool, on a 24 x 24 pocket with sides on
  whole millimetres and on the same pocket moved by 0.13 mm. Measure the 3D penetration at 0.05 mm steps along each
  feed. Limit: the tolerance. Do not measure a vertical gap; beside a wall it gives false values.
- Injections: return the input from `refine_path`; set the pre-check to "always clear"; set the depth cap back to 5;
  insert with the reduced tool; probe the ends only. Each must go red. A sixth: detect with the full tool. A count of
  the inserted points along a straight wall must go red.
- Tests that can move: `ramp_reach_clamp_pr8b`, `chord_refinement_lifts_path_over_sharp_ridge`, `pencil/tests.rs`,
  `steep_shallow_min_segment_pr8d`, `shipped_raster_spacing_b1`, `finish_resolution_policy_pr3`, `param_sweep`,
  `end_to_end`, `every_op_keeps_its_toolpath_g_opgolden` for the six operations.
- Ruling: not necessary for the correction. It holds a written invariant and adds no flag. Tell the operator that
  `ramp_finish` gets more moves and more time.

**Cost** [M], tolerance 0.05. "Moves" is an estimate from the emitted G-code; the arc fit runs later and can reduce it.

| Model, tool | Operation | Feeds today | CLI time today | Moves that need a probe | Added moves | Drops for each move |
|---|---|---|---|---|---|---|
| rivmap100 terrain, taper tip 2 mm | drop_cutter | 2,774,332 | 15.3 s | 0 % | 0 % | 0 |
| | radial_finish | 8,822 | 0.5 s | 70 % | +10.7 % | 6.4 |
| | ramp_finish | 84,755 | 51.0 s | 31 % | +9.1 % | 5.2 |
| terrain_small, ball 6 | drop_cutter | 324,817 | 2.1 s | 1.5 % | +0.05 % | 0.11 |
| | radial_finish | 7,465 | 0.3 s | 18 % | +6.7 % | 2.2 |
| | spiral_finish | 86,832 | 7.0 s | 9.4 % | +0.2 % | 0.7 |
| | steep_shallow | 86,196 | 14.8 s | 3.6 % | +0.2 % | 0.3 |
| | ramp_finish | 27,296 | 6.7 s | 48 % | +55 % | 11.4 |
| | pencil | 126,672 | 2.3 s | 18 % | +17 % | 3.7 |

- One drop takes about 6 microseconds of wall time in the parallel raster. At that rate the check adds about 4 s to
  the 51 s of `ramp_finish` on rivmap100, and about 3 s to the 6.7 s on terrain_small [I]. A serial loop is slower,
  so run the paths in parallel.
- Without the pre-check, the raster on rivmap100 needs 7 or more drops for each of 2.8 million moves. That is about
  2 minutes [I]. The pre-check makes it zero.
- A flat end mill gets no help from the pre-check. I did not measure its cost on terrain.
- `steep_shallow` on rivmap100 did not finish in my limit of 65 s, so it has no row. `horizontal_finish` has no row
  either.

### 3. E-5: a contour vertex never falls inside the wall

- Cause [C]: `geometry/contour_extract.rs`, `build_boolean_grid` calls a point inside only when BOTH fibres are blocked.
  `edge_point_x` and `edge_point_y` then look for the boundary in ONE fibre. If that fibre has none in the cell,
  `find_interval_boundary_x/_y` return the middle of the cell. No commit or doc gives a reason for the middle.
- Change: call a point inside when EITHER fibre is blocked, and return the end of the cell that is in the air in place
  of the middle. Both changes move the tool away from the part.
- Then pass the `waterline` contour through `ChordRefineCtx::level_check`, as `unified_finish` does.
- Caution: "either fibre" can close a gap that is exactly one tool wide. The gate must include a slot of the tool width.
- Sentry: a rib with its end tangent to a lattice line, ball 6, defaults. No vertex is more than 0.02 mm inside. Red
  today (0.196 mm).
- Injections: return the middle; go back to `&&`; return the blocked end.
- Tests that can move: `a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow`,
  `a_conventional_ring_is_the_exact_reverse_g_wlclimb`, `waterline_respects_a_vertical_wall_r9`, the goldens of
  `waterline`, `steep_shallow` and `unified_finish`.
- Ruling: not necessary.

### 4. E-4: ramp_finish goes down to the floor beside a block

- Smallest change: `ramp_finish.rs`, the clamp loop. Read the floor with the reduced tool (`MODEL_GOUGE_TOL_MM`). A
  point that only touches the wall then does not read the top of the wall. Do this after change 2.
- Sentry: a block with sides on whole millimetres, ball 6. The deepest feed is within 0.35 mm of the floor. Red today
  (-8.0 against a floor of -14).
- Injections: use the full tool; reduce by zero; remove the clamp (the sentry of change 2 must go red).
- Tests that can move: `ramp_reach_clamp_pr8b`, the `ramp_finish` golden. Ruling: not necessary.
- I did not test this change. The cause is inferred from the dependence on the position.

### 5. E-8: pencil with a small ball

- Cause [C]: `finish/pencil.rs`, `polyline_passes_depth`. Rest = reference gap minus pencil gap, both vertical at the
  centre line. At the foot of a vertical wall both balls rest on the rim, so the rest is 0 and the pass is dropped.
- Smallest change: the message in `compute/generated_empty.rs` ("this surface has none of that feature"). It must say that the rest test dropped it.
- Full change: measure the rest beside the wall and not at the centre line. That needs its own design.
- Sentry: ball 3, reference 6, a pocket with vertical walls: the pass has cutting moves. Red today.
- Injections for the message: drop the count; report it for a model with no valley; report it for ball 6.
- Ruling: not necessary for the message.

### 6. E-6: the skin on vertical walls

- **An operator ruling is necessary.** The smallest change is `iso_field = true` as the default of `ScallopConfig`.
  It changes the path of each new scallop and adds moves. The question for the operator: "Shall a new scallop use the
  iso rings by default? It removes the skin beside a wall and takes more moves."
- Sentry: the default scallop, tapered ball, a pocket. Less than 1 % of the floor band has a skin above 0.5 mm.
  Red today (8.6 %).
- Injections: default off; ignore the flag; use the iso rings with a doubled spacing.
- Tests that can move: the scallop tests that read the default, the `scallop` golden, `param_sweep`.

## Stop rules

- Stop if a golden of `scallop` or `unified_finish` moves in step 1 of change 2 for a reason other than the jump
  search or the reduced probe.
- Stop if the added moves on the rivmap100 terrain are above 20 % for `radial_finish` or `ramp_finish`.
- Stop if points appear along a straight vertical wall. The detection then uses the full tool.
- Stop if a pocket or a slot that `waterline` cuts today loses its contour after change 3.
- Do not type a new tolerance. Do not add a flag. Do not add a second chord check.

## Evidence (for the lead)

Work folder: `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/refute_E`. Models: `solids.py` (box unions, exact).
Checkers: `chk.py` (exact distance to boxes), `skin.py`, `pen3.py` (3D penetration on a mesh), `bound.py` (pre-check
and cost), `e5.py` (vertices), `pc3.py` (`project_curve`). I did not use a script of the finder.

**The mesh is not the cause.** `chk.py` reads the boxes and no triangle. `pen3.py` on the mesh of the same pocket gives
0.845 mm against 0.861 mm, at the same line. The small rest is the sample step.

**One correction of my own method.** A vertical gap beside a vertical wall gave values up to 34 mm. They are false. All
values here are the 3D penetration: the largest `t` for which a ball of radius `R - t` still touches the model.

### E-1, E-2, E-3, E-7: worst penetration, default values (mm)

| Operation | Ball 6 | Flat 6 |
|---|---|---|
| ramp_finish | 0.128 to 0.156 | 0.028 to 0.090 |
| drop_cutter, horizontal_finish | 0.084 to 0.127 | 0.098 to 0.175 |
| radial_finish | 0.340 to 0.379 | 0.424 to 0.453 |
| spiral_finish | 0.076 to 0.117 | not measured |
| steep_shallow | 0.186 to 0.230 | 0.283 to 0.972 (E-7 in the pocket) |
| waterline | 0.043 to 0.196 | 0.043 or less |
| pencil | 0.165 to 0.306 | not applicable |
| scallop (has the chord check) | 0.078 or less | not applicable |
| unified_finish (has the chord check) | 0.037 or less | not applicable |

E-1 against the position of the pocket (ball / flat): sides on whole millimetres 0.861 / 0.229; the same pocket moved
0.156 / 0.032; 30 mm pocket 0.280 / 0.414; 20 mm pocket 0.226 / 0.318; rectangle 0.378 / 0.441. With `sampling=0.1`:
0.093 to 0.102. Sixteen random models: 0.17 at most with the ball.

### The pre-check: proof and test

A tool body with corner radius `r` is a convex shape that a ball of radius `r` can fill (a Minkowski sum with that
ball). If a model point is at depth `e` in the body, one such ball holds the point at depth `e` or more. The tool moves
on a straight line, so the point crosses that ball on a chord of `2 sqrt(r^2 - (r - e)^2)` or more. Both ends of the move
are clean, so the move is at least that long. Thus `e` is at most `r - sqrt(r^2 - L^2/4)`. The body here includes the
space above the tip, as the drop-cutter does. The proof holds for ball, tapered ball and bull nose.

Test: 115,318 moves with clean ends, from 9 runs on two terrains and two radii. The bound was never broken. The worst
penetration in a skipped move was 0.035 mm, which is the accepted error at tolerance 0.05.

Tolerance 0.02 in place of 0.05: radial_finish +57 % (rivmap100) and +32 % (terrain_small).

After the emulated correction the worst value was 0.03 to 0.04 mm on `radial_finish`, `spiral_finish` and `drop_cutter`.
It was higher where an end point or an emitted arc was already inside: `ramp_finish` 0.145 (rivmap100) and 0.242
(terrain_small), `pencil` 0.142, `steep_shallow` 0.093. An emulation on the G-code cannot correct those. The implementer must measure
them again after step 2.

### E-5

Ball 6, defaults, vertices inside by more than 0.02 mm: rib model 4 of 5,441 (worst 0.196), block 4 of 5,698 (worst
0.065), pocket and six random models 0. The bad vertices are in the middle of a 0.5 mm cell, where the tool is tangent
to the end of a wall. terrain_small: worst 0.196, worst end point 0.217. I did not repeat the coarse `sampling` cases of
the finder (0.29 to 1.84).

### E-6: skin above the best reach of the tool (share of the floor band above 0.5 mm)

| Tool | Setting | Pocket | Block | Random pocket | Random block |
|---|---|---|---|---|---|
| taper tip 2 mm | scallop, defaults | 8.6 % | 5.6 % | 13.2 % | 3.9 % |
| | scallop, `iso_field` | 2.1 % | 0 % | 3.0 % | 0 % |
| | scallop, rivmap100 values | 0 % | 0 % | | |
| | unified_finish | 0.4 % | 0 % | 0.5 % | 0 % |
| ball 6 | scallop, defaults | 4.8 % | 8.0 % | | |
| | scallop, `iso_field` | 2.7 % | 0.2 % | 1.0 % | 0.1 % |
| | unified_finish | 23.7 % | 9.8 % | | |
| | drop_cutter (control) | 1.4 % | 0.6 % | | |

### E-4 and E-8

- E-4, ball 6: two aligned blocks stop at -8.0 (floors -14 and -15). Eight random blocks reach within 0.02 to 0.33 mm of
  the floor. Ball 3 on the aligned block reaches -13.87.
- E-8, `G1` lines on block, pocket, random pocket: ball 6: 465, 768, 598. Ball 5.9, ball 3, and ball 3 with
  `reference_tool_diameter = 3.2`: 1 each.

### project_curve along the rivmap100 rivers

I used the river curves and the terrain of the fixture, with contact at the tip (a 20 degree V-bit is steeper than almost
all of the terrain). Spacing 0.25: 1,915 moves, 3D error 0.062 at most, 3 moves above 0.05. Spacing 0.5 (the fixture
value): 969 moves, 0.081 at most, 12 above 0.05. In the Wanaka job the river channel runs 4 mm above the sheet, so
there the error only takes from the 4 mm web.

### Rulings and docs

I found no operator ruling, doc or test that permits a cut into the part. `finish/CLAUDE.md` states the opposite. The
doc of `refine_fed_cut_chords` already names the raster and the waterline contour as moves "with no chord check"; that
correction reached `unified_finish` only. `ModelGougeRule::Exempt` ("the op follows the surface itself") is the reason
that no product check reports these cuts.
