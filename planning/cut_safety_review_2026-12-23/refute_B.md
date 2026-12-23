# Refutation of findings_B (2026-12-23)

I tried to disprove six findings. None falls. One is smaller than stated (B-7). Two are larger in one part
(B-5, B-6). Marks: [C] read in the code, [M] measured by me, [I] inferred.

| Id | Verdict | Severity | Reason in two sentences |
|---|---|---|---|
| B-1 | STAYS | part | My own part with three lobes cuts one ring of three, and it is the smallest one. The lead ruling of 2026-11-16 (P35 D) wants each ring cut and the split reported, but the code applies it only with a radial leave. |
| B-2 | STAYS | part | Three asymmetric marks come out mirrored from an SVG and correct from the same DXF. No doc, test or ruling states an intention, but a change moves existing jobs, so the operator must rule. |
| B-4 | STAYS | quality | An exact section gives a flat ledge of `r_tip - tip_offset` in each case, and the help text says that the tip does not cut. The top width is correct, and a tip of 0.2 mm or less has no ledge at the default offset. |
| B-5 | STAYS | quality | An exact envelope gives the formula of the finding within 0.043 mm. The defect also occurs at a reflex corner, where the plug (not the pocket) keeps the material. |
| B-6 | STAYS | quality | The ride-up at the default stepover is real (0.082 mm on 90 degrees, 0.172 mm on 40 degrees) and is not grid noise. The help text is also false for a straight plug wall, not only for a corner. |
| B-7 | STAYS SMALLER | part, a warning only | `cli project`, the GUI inspector and MCP name the cut; the export result, the G-code header, the GUI pre-flight and `cli run` do not. One case is silent on each surface: a 60 degree chamfer. |

## Changes, in the order I recommend

### 1. B-1: profile cuts each ring of a split offset

- Change: `ops/profile.rs`, `profile_path_reported`. With no leave, use every ring of the offset and make the
  note with `RadialLeaveSplit::of`. Delete the `.next()` rule of `profile_contour_reported`. No ring stays
  "no ring"; it must not become the `Collapsed` refusal of `moved_rings`.
- `dressup/tabs.rs`, `plan_profile_tabs` already loops over `rings.rings` and reads `rings.split` [C].
- Reword `geom.profile_loop_split`: its text names a radial stock to leave. Correct the doc of
  `ProfileRings.rings` ("More than one only with a radial stock to leave").
- Tests that can move: `a_profile_leaves_radial_stock_p35`, `an_offset_never_cuts_inside_its_corner_p6_0`,
  `tabs_sit_on_straight_sides_p5`, `selection/tests.rs`, `tests/common/kernels.rs`. A golden moves only where a loop splits.
- Sentry: the dumbbell of `a_split_loop_cuts_each_ring_and_warns_p35d`, side Inside, no leave, a tool wider than the
  neck. Expect two rings and one `SplitLoop` note. It is red today.
- Injections: take the first ring only; drop the note; sort by area and take the largest.

### 2. B-7: a cut below the stock reaches the export

- Change A: `diagnostics/consequence.rs`, a new `Gate` for `geom.depth_beyond_stock` in `Gate::ALL`, and its arm in
  `ProjectSession::export_warnings` (`session/compute/export.rs`). The arm calls the existing `depth_beyond_stock`.
  It stays a warning (K6: no finding refuses).
- Change B: the depth of a Chamfer comes from `chamfer_depth_mm`, not from `chamfer_width`
  (`depth_semantics: Explicit(chamfer_width)`, `compute/operation_configs.rs`).
- Tests that can move: `a_job_with_each_finding_exports_and_names_it_k6`, `the_summary_names_each_finding_k6`,
  `depth_beyond_stock_core_g_depthstockcore`, `depth_beyond_stock_cautions_g_depthstock`,
  `one_depth_caution_g_depthstockgui`, a count of `Gate::ALL`, and the header of each job that cuts below its stock.
- Sentry: a trace of depth 16 in 10 mm stock; `export_warnings` and the header hold the id. Second arm: a 60 degree
  chamfer of width 7 in 10 mm stock. Both are red today.
- Injections: remove the gate; read the width as the depth; make an exact through cut (excess 0) warn.

### 3. B-4: the tip offset starts at the rim of the flat tip

- Rule: the tool centre runs `r_tip + tip_offset` from the edge. The depth is then `(w + tip_offset) / tan a` for each
  tip. A sharp bit does not change.
- One owner function in `ops/chamfer.rs` gives this centre offset. Its readers: `rings_for_side` callers and the depth
  in `ops/chamfer.rs`, `ChamferPass` (`compute/execute/curve_engrave.rs`), `compute/edge_clear.rs`,
  `compute/catalog/cuts.rs`, `selection/op_items.rs`, `bevel_reach_mm`, and `bevel_depth_mm` (its second branch goes away).
- `warn_bevel_inside_the_tip` can then not fire for a positive width. Delete it.
- Caution: the centre moves farther into the air by `r_tip`. An inside chamfer in a narrow opening can lose its ring,
  and a step chamfer needs more space to a wall. The reach over the flute grows too.
- Tests that can move: `chamfer_bevel_sits_on_the_edge_g_chamferside`,
  `chamfer_inside_edge_bevels_into_the_material_g_chamferinside`, `a_step_chamfer_stops_short_of_a_wall_chamferclear`,
  `a_step_chamfer_cuts_convex_edges_only_rc`, `every_op_declares_its_cuts_p29_3`; only the arms with a flat tip.
- Sentry: tip 1.5 mm, 90 degrees, width 2, default offset. The section has no flat floor inside the edge, and the depth
  at the edge is 2.0. Today the floor is 0.649 and the depth 1.35.
- Injections: use `tip_offset` alone; change the rings but not the depth; change the depth but not `edge_clear`.

### 4. B-6: a pass along each wall and each corner of the inlay

I tested this change on the emitted G-code (table E3). The ride-up of a sharp bit falls to 0.001 mm at stepover
default, 0.5 and 1.0.

- Pocket (`inlay_pocket_toolpath_with_cancel`): one stroke for each convex corner, from the corner of the first floor
  ring up along the bisector to the outline corner.
- Plug (`inlay_plug_toolpath_with_cancel`): one ring at the full background depth, on the outline moved out by
  `r_tip + F tan a`, after the last level. Then one stroke for each reflex corner, up to the corner at the depth `S`.
- A narrow feature has a wall ridge that is not a corner bisector (two walls meet before the foot). I did not test it.
  There the stroke must follow the medial line, or the scan lines stay the only cut.
- If the lead does not want new motion: correct the two help texts of `stepover` and the comment in
  `InlayPlugConfig::default`. That is the smallest correct change.
- Tests that can move: `inlay_pocket_and_plug_fit_g_inlaysplit`, the unit tests of `ops/inlay.rs`,
  `every_op_declares_its_cuts_p29_3`, `param_sweep`, the inlay goldens.
- Sentry: extend `fit_case` to an L at stepover 0.5, with points at corners and on a wall parallel to Y. Limit: the
  op tolerance. Today the corner gives 0.331 and the wall 0.141.
- Injections: remove the pocket stroke; remove the plug ring; remove the reflex stroke.

### 5. B-5: the flat tip leaves a corner that the mating part does not have

- A cone with a flat tip cannot cut a sharp inner corner. No added pass corrects this (table E3, tip 1.0: 0.254 stays).
  A larger `glue_gap` does not help either: the walls touch first [I].
- Smallest change: a finding (Warn, never a refusal) on Inlay and Inlay plug when `r_tip > 0`. It states the ride-up
  `r_tip (1 - sin h) / tan a` for the sharpest corner, with `h` half the corner angle. Give it a `Gate`, so that the
  export names it. Correct the module doc of `ops/inlay.rs` ("the fit above holds for each tip"): true for a
  straight wall only.
- A full correction must relieve the plug at convex corners and the pocket at reflex corners. That changes the
  visible joint, so it needs an operator ruling.
- Tests that can move: the lists of ids and gates; no motion.
- Sentry: a square with a 1.0 mm tip at 60 degrees gives one finding with 0.254 mm. A sharp bit gives none. The first
  arm is red today.
- Injections: read the tip diameter as the radius; use the full corner angle; ignore reflex corners (use an L whose
  sharpest corner is reflex).

### 6. B-2: SVG Y direction (operator ruling first)

- Question for the operator: does an SVG import show the picture as a browser shows it? If yes, each existing SVG job
  turns over.
- Change: `io/svg_input.rs`, `root_to_mm`, both branches: `y' = H - y`, with `H` the page height in mm. Do it before the
  flatten and the join. `ensure_winding` already normalises the rings. State the rule in the module doc and in
  `FEATURE_CATALOG.md`. A file with no page height needs a stated rule for `H`.
- Precedent: commit 0458a5865 (O-2) changed the size of SVG imports with no migration and stated the break.
- Sentry: three marks (left-low, right, above) as SVG and as DXF; the cross product of their centres has the same sign.
  Red today (-2700 against +2700).
- Injections: remove the turn; turn X instead; turn only the branch with a viewBox.

What depends on the present direction:

| Kind | Place | Effect of a turn about the page height |
|---|---|---|
| Symmetric fixture | the `square.svg` files (40 mm page, rectangle 5..35) | none |
| Moves in Y | `fixtures/demo_pocket.svg` | y 5..55 goes to 25..75 |
| Moves and turns over | `fixtures/demo_star.svg` | y 5..91 goes to 9..95 |
| Asymmetric | `crates/rs_cam_core/tests/fixtures/selection_p2_1/groups.svg` | each item moves |
| Projects | `test_data/ux_*.toml`, `fixtures/demo_job.toml`, `fixtures/debug_adaptive/job.toml`, `sample_2d_project.toml`, `planning/feed_modulation_calibration/bench_batch_2026-05-27/`, `planning/feeds_review_2026-11-06/recheck_bd72997c9/` | as their SVG |
| Tests with positions | `svg_input.rs` unit tests, `import_reports_joins_and_open_shapes_p4_8`, `default_selection_equals_the_old_lists_p2_2`, `selection/tests.rs`, `selection/item.rs`, `end_to_end`, `post_format_round_trip_p1`, `profile_side_survives_setup_flip_g_profile_flip`, `model_path_round_trip_g_modelrelink`; viz `import.rs`, `undo.rs`, `model_refresh_carries_targets_g_reloadtargets`, `model_refresh_invalidates_results_g_rescalestale` | candidates; check each expected value |
| Saved user data | `drawing_edits` (keys in file units), item picks, hand tabs, boundaries, a stated stock | picks and edits can become lost; positions stay while the drawing moves |
| GUI | Top view has +Y up (`render/camera.rs`) | today it shows the mirrored picture, with no text |
| Opposite direction | `viz::toolpath_to_svg` and `maps/tier_islands.rs` turn Y when they WRITE an SVG | none; the import is the one that differs |

## Stop rules

- Stop if a golden with no split loop moves in step 1.
- Stop if a sharp-bit chamfer moves in step 3.
- Stop if a pocket stroke of step 4 cuts outside the design by more than the op tolerance.
- Do not start step 6 without the operator ruling.

## Evidence (for the lead)

Inputs, scripts, programs and logs are in
`/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/refute_B`. I used no script of the first agent and did not use
`nc_check.py`, so I make no statement about it.

### B-1 (`b1.py`) [M]

Three lobes (30x16, 18x18, 40x24) with two 5 mm necks; 8 mm end mill, side Inside.

| Case | Lobe 1, ring 466.2 mm2 | Lobe 2, ring 306.2 | Lobe 3, ring 754.2 |
|---|---|---|---|
| plain | 0.0 | 305.1 | 0.0 |
| other start vertex | 0.0 | 305.1 | 0.0 |
| reversed order | 0.0 | 305.1 | 0.0 |
| `stock_to_leave_radial=0.05` | 461.5 | 302.2 | 747.6 |

The exit code is 0, and no text names the split, also not with the leave. The behaviour at leave 0 is recorded in
`P35_OFFSET_REST_ADVISOR_2026-11-16.md` ("it cuts the first ring of the offset and reports nothing"). That is a scope limit
of P35, not a ruling that it is correct. The comment in the code, "first (largest)", is false here.
I did not repeat the related case (side Outside, a C with a 4 mm gap).

### B-2 (`b2.py`) [M]

O is left-low, R is right of O, U is above O in the picture.

| Input | O | R | U | Cross product |
|---|---|---|---|---|
| SVG with viewBox | (12, 57) | (72, 57) | (12, 12) | -2700, mirror image |
| SVG with px, no viewBox | (12, 57) | (72, 57) | (12, 12) | -2700, mirror image |
| DXF | (12, 11) | (72, 11) | (12, 56) | +2700, correct |

The module doc of `svg_input.rs` lists each step of the transform and does not name Y [C]. The O-2 options in
`P4_DESIGN.md` are about scale only [C]. My search in `planning/`, the catalog and the docs found no other word on it.

### B-4 (`b4.py`) [M]

50x30 block, side Outside, 12 mm V-bit. The section is exact (no grid).

| Tip | Angle | Width | `tip_offset` | Ledge | `r_tip - tip_offset` | Depth at the edge | Ideal |
|---|---|---|---|---|---|---|---|
| 0.2 | 90 | 2 | default 0.1 | 0.000 | 0.000 | 2.000 | 2.000 |
| 0.5 | 90 | 2 | default | 0.150 | 0.150 | 1.850 | 2.000 |
| 1.0 | 60 | 2 | default | 0.400 | 0.400 | 2.771 | 3.464 |
| 1.5 | 90 | 2 | default | 0.649 | 0.650 | 1.350 | 2.000 |
| 3.0 | 90 | 2 | default | 1.399 | 1.400 | 0.600 | 2.000 |
| 1.5 | 90 | 2 | 0.75 and 1.0 | 0.000 | 0.000 | 2.000 | 2.000 |

The only tip text for the 1.5 mm, width 2 default case is `tool.v_tip_unmodelled`. It is about the cone height, not about the ledge.
`UNDERIVED_DEFAULTS.md` marks the 0.1 as underived. The VBIT_FLAT_TIP design and report do not name the ledge.

### B-5 and B-6 (`b56.py`, `b56fix.py`) [M]

6 mm 60 degree V-bit, `pocket_depth` 2, `glue_gap` 0.1, `proud_height` 0.6, tolerance 0.01. L: 20x16 with 8 mm arms. Triangle:
corners of 40, 50 and 90 degrees. The envelope is a minimum over the G-code segments at each point, with no height map.
Ride-up = maximum of `S - plug depth - pocket depth`. A straight wall gives 0.001 at stepover 0.05, so the method has no
visible noise.

E1, flat tip, stepover 0.05 (the minimum of the app):

| Shape | Tip | Convex corner | Formula | Reflex corner |
|---|---|---|---|---|
| L | 0 | 0.041 | 0 | 0.001 |
| L | 0.2 | 0.084 | 0.051 | 0.063 |
| L | 0.5 | 0.155 | 0.127 | 0.131 |
| L | 1.0 | 0.277 | 0.254 | 0.240 |
| triangle, 40 degrees | 0 | 0.073 | 0 | no such corner |
| triangle, 40 degrees | 1.0 | 0.612 | 0.570 | no such corner |

At a convex corner the pocket keeps the material (0.278 of 0.277 for tip 1.0). At the reflex corner the plug keeps it
(0.259, pocket 0.001).

E2, sharp tip, both parts at the same stepover:

| Shape | Stepover | Ride-up | Convex | Reflex | Wall parallel to X | Wall parallel to Y |
|---|---|---|---|---|---|---|
| L | 0.05 | 0.041 | 0.041 | 0.001 | 0.000 | 0.001 |
| L | 0.1 | 0.047 | 0.047 | 0.035 | 0.000 | 0.005 |
| L | default | 0.082 | 0.082 | 0.038 | 0.000 | 0.010 |
| L | 0.25 | 0.155 | 0.155 | 0.110 | 0.001 | 0.040 |
| L | 0.5 | 0.331 | 0.331 | 0.166 | 0.001 | 0.141 |
| L | 1.0 | 0.793 | 0.793 | 0.684 | 0.532 | 0.451 |
| triangle | default | 0.172 | 0.172 | no such corner | below 0 | 0.009 |
| triangle | 0.5 | 0.720 | 0.720 | no such corner | 0.000 | 0.139 |

The default pitch in the G-code is 0.12 mm (Y 5.130, then Y 5.250). The straight pocket walls are correct at each
stepover (0.001), so that part of the pocket help text is true. The straight plug walls are not. At the default
stepover the 90 degree value is near the stated glue gap of 0.1, and the 40 degree value is above it.

E3, the emulated change of step 4:

| Shape | Tip | Stepover | Before | After |
|---|---|---|---|---|
| L | 0 | default, 0.5, 1.0 | 0.082, 0.331, 0.793 | 0.001 each |
| triangle | 0 | default, 0.5 | 0.172, 0.720 | 0.001 each |
| L | 1.0 | 0.5 | not run | 0.254 convex, 0.358 reflex |
| triangle | 1.0 | 0.5 | not run | 0.569 |

For a flat tip my reflex stroke stops too early. It must continue until the tool centre is `r_tip` from the corner [I].
The existing sentry `inlay_pocket_and_plug_fit_g_inlaysplit` uses `tip_flat: 0.0`, stepover 0.25 and the middle of one wall
parallel to X. That is the one place where the fit is exact. I did not model how much the wood gives at a corner.

### B-7 (`b7.py`, `b7p.py`) [M]

`cli run`: trace 16 in 10 mm, v_carve 9 in 5, a 60 degree chamfer of width 3 in 4 and a 90 degree chamfer of width 5 in 4
go 6.000, 4.000, 1.196 and 1.000 mm below the stock. No log or header names it. A trace of 10 in 10 has no excess.

`cli project` with my own project files, 10 mm stock:

| Operation | Lowest Z | Console and summary | Header and export warnings |
|---|---|---|---|
| trace, depth 16 | -16.0 | "Cuts below the stock" | absent |
| pocket, floor 13 | -13.0 | "Cuts below the stock" | absent |
| v_carve, `max_depth` 14 | -14.0 | "Cuts below the stock" | absent |
| chamfer 60 degrees, width 7 | -12.124 | absent | absent |

The last row confirms by measurement what the first agent inferred. I read the GUI and MCP behaviour in the code and
did not run it. The doc of `Consequence::Warn` says that the export result, the header and the pre-flight name each
warning, so the omission breaks a written contract [C]. A cut into a spoilboard on purpose also gives this caution
(`Floor::StockBottom`), and `max_depth` of a V-carve is a cap, so the new export line can report more than the real
cut. It is a warning, so that is acceptable.
