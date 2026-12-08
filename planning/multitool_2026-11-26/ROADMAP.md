# Multi-tool finishing: roadmap and hand-off (2026-12-07)

Read this file first. `FINDINGS.md` in this folder holds the measurements, in date order.
This file holds the state, the decisions, the open work in priority order and how to
reproduce each number. Every number here is simulation only. Nothing of this work has
run on the machine.

## 0. This is product work, not a fix for one job

The goal is a PRODUCT capability: rs_cam's multi-tool finishing (the planner, the tier
ops, the links, the finish preparation, the safety checks) must give a fast, clean finish
on ANY relief, by default, without hand edits. The wanaka front is the TEST CASE, not the
deliverable.

- A change is done when the planner (GUI dialog, MCP, CLI) produces the result by itself.
  Hand edits to a job file are allowed only as a prototype, to prove an idea before the
  product change (for example the finish-prep step 0).
- No wanaka-specific numbers in product code. Every constant is derived or printed in a
  source in the repo (CLAUDE.md rule).
- Before a default changes, measure it on a SECOND relief as well (rivmap100 is the
  roughing benchmark in `planning/fixtures/`; find a second finishing relief, or ask the
  operator). One relief has already misled this campaign once (scallop vs unified).
- Every new behaviour gets a sentry test, and the GUI, MCP and CLI give the same answer.

## 1. Goal and current state

**End goal (operator, 2026-12-08):** "prove the system with a r3>r1>r0.5 sequence of bits. Where
the bits only hit the things they really need to, and never cut too deep." Expected shape: the R3
does most of the work; the R1 pre-digs a few small places; the R0.5 makes small rest cuts in some
tiny lake areas. It must come from GENERIC parts (the max depth of cut option, the planner
regions, the shared links), so that it is "one generic tool that lets us optimise finishing".
Note: the review job has no R0.5 tool and the R0.5 pencil rest finish was dropped on 2026-12-07
for no visible gain; the three-tier proof needs an R0.5 tool with a vendor row, as a planner
tier (not a pencil op).

Job: nz-wanaka-21 block, setup "3 Front" (white oak relief, 360 x 443 mm). The operator
runs the machine at 500/500/270 mm/s² (X/Y/Z). The finish time is set by acceleration,
not by cutting load.

The review job is `planning/rivmap_block_job/nz_wanaka_21_front_planner_review.toml`. It is
the proposal job with these changes:

- Tool 7 added: "R3.175 tapered ball 2F, 6.35 tip (experiment)". Centre cutting is stated
  (yes). Cutting length and stickout are NOT known: the operator must measure them.
- The old 6 mm "Front 3D rough" (op 21) and the old R1 "Front scallop finish" (op 23) are
  disabled, not deleted.
- Two planner tiers, before the outline profile: tier 0 = big ball over the whole board,
  iso-scallop (`iso_field = true`), cusp 0.05, F3999 S12000; tier 1 = R1 in the planner
  regions (residual `formed`, hole fill 6 400 mm²), scallop cascade, cusp 0.05, F3657
  S24000, link cap 40 mm, no lead arcs.
- Machine kinematics 500/500/270 inline in the file (the saved machine profile is unchanged).

Measured on this job (binary at 51098ca7a core, 0.2 mm cell, 500/500/270):

| | Front setup | Big ball | R1 | Over 0.1 mm (R1 reach) |
|---|---|---|---|---|
| As cut 2026-11-25 (6 mm rough + R1 everywhere, cusp 0.075) | 192.7 min | (6 mm rough 53.0) | 108.6 | 7.2 % |
| Review job, corrected (big ball iso-scallop) | 169.4 min | 55.8 | 79.4 | not measured yet |

Collisions 0. The R1 still meets thick stock: about 2.9 m of R1 path is deeper than 1 mm
(maximum 2.92 mm, width about 1.1 mm). About half of it is at the board edge wall and the
coastline wall (wall-foot corners), half on the floors of valleys narrower than the big
ball. Map: `$S/deep/r1_deep_wide_map.png`. The operator wants these thick spots cleared
before the finish (section 4, P1).

## 2. Operator rulings in this campaign

- 2026-11-27: a lifted link clears machined ground by 0.5 mm (`MACHINED_GROUND_CLEARANCE_MM`).
- 2026-12-06: planner defaults: hole fill, no lead arcs and a 40 mm link cap on per-island
  tiers; the `formed` residual is the plan default (a860b5ca6).
- 2026-12-06: the planner ASKS for the feeds of each tier: Suggest, or Set (no preset).
- 2026-12-06: `reorder_toolpath` is exposed on MCP.
- 2026-12-07: a scallop cascade that cannot cover its region must FAIL, never leave stock.
- 2026-12-07: prefer clearing thick stock BEFORE the finish, so the final iso-scallop path
  stays clean (section 5).
- 2026-12-07: the Unified Finish op's scallop band uses the iso-scallop rings (never refuses,
  never leaves stock); the RingLimit refusal stays for a plain Scallop op with iso_field off.
- 2026-12-08 (after step 0 in the GUI): finish preparation is an OPTION ON EVERY 3D FINISHING
  OP, not a separate op and not three lifted copies. The op has a "max depth" of cut and
  makes as many cuts as the stock needs to get down ("the multi tool finish could even be a
  3r with 2 steps and a 1r with 4 steps"). It is "not a simple offset like some software":
  it clears only the places that need it, from the stock that is there. The cuts are linked
  "by area instead of by layer": all levels of one place, then the next place.
- 2026-12-08: the finish-depth check should read "what is there at the time of the cut" (the
  operator asked for the most logical reading). Lead recommendation: the layer removed per
  cell, beside the contact height; a gate changes only after a measurement on two reliefs.
- 2026-12-08: gates and tests run in batches, not after each small change.
- 2026-12-08: the design `prep_design/index.html` and its six recommendations are approved: the
  option is off by default at first; "Auto" is the vendor depth; a fresh-stock op warns in
  phase 1; the layer reading goes beside the contact height; Project Curve is not in phase 1;
  the name is "Max depth of cut".
- 2026-12-08 (evening): THE PROOF JOB USES THE TOOL RADIUS AS THE MAX DEPTH OF CUT ("lets use
  the radius as the max cutting depth"). Lead reading: each tier takes a stated value equal
  to its tip radius (R3.175: 3.175 mm; R1: 1.0 mm; R0.5: 0.5 mm). The rule is generic (no
  job number). It is a setting of the proof job, not yet a default: whether the planner
  writes it per tier, or "Auto" means it, is a ruling after the measurement on two reliefs.
  Known cost from the prototype: the R1 at 1.0 mm takes 9 211 points and about +10.4 min on
  wanaka ("Auto", 2.0 mm, took +0.5 min). The R3 and R0.5 costs are not measured.
- Pencil R0.5 rest finish: dropped for now (no visible gain; see FINDINGS night 2). The
  R0.5 returns as the third PLANNER TIER of the end goal (section 1).

## 3. Committed work (master, not pushed)

| Commit | What |
|---|---|
| c073291da | `rs_cam_cli variants`: N variants of a setup tail on one shared prefix |
| 226db817b | G-LIVELINK: cheap links (0.5 mm lift over machined ground, taut string) |
| d19ab812b | G-HOLEFILL: a fine tier fills small enclosed holes |
| f15c18842 | planner defaults (hole fill, no leads, 40 mm hookup) |
| be77472b6 | a re-plan keeps the old chain's slot in the setup |
| 28a993585 | G-LINKKEEP: segment merge and arc fit keep a recorded link whole |
| 7f0413060 | G-PLANFEEDS: the planner asks Suggest or Set per tier (MCP break) |
| 5ff808a10 | G-FORMED: `ResidualTreatment::Formed` (formed-surface residual) |
| 51098ca7a | G-CLIPEDGE: the clip keeps a move that lies on a boundary edge |
| a860b5ca6 | `formed` is the plan default |
| e62466d24 | MCP `reorder_toolpath` |
| 246cbc217 | the simulation jump finds its toolpath by id |

## 4. Open work, in priority order

Operator priority (2026-12-07): a CLEAN, correct cut first; speed later. The campaign
already gives large speed gains.

### P0: safety (state at hand-off, 2026-12-07)

Both safety changes are COMMITTED; the code tree was clean at hand-off.

1. **G-RINGLIMIT, 3f56065c9.** A scallop cascade that reaches `max_rings` with interior left
   refuses (`OperationError::RingLimit`). The planner's whole-board scallop tier and the
   Unified Finish mid-steep band use the iso-field rings (they cannot refuse or leave stock).
   Cause of the original defect: the cascade budget in `finish/scallop/research.rs` is too
   small on terrain; every planner big-ball number before 2026-12-07 is void. Note: on
   success the cascade's `untouched_mm2` is now always 0. `geom.standing_material` is NOT
   dead code (checked 2026-12-07): the adaptive, layered, 2D clearing and composed paths
   still produce it.
2. **G-FINISHDEPTH, dc3ae5cfb.** A finishing pass is judged on the vendor depth ceiling
   (`cutter_constraints::vendor_ap_ceiling_mm`; R1 = 2 mm). Critical finding
   `load.vendor_depth.exceeds` and an export warning. Only cuts with no force-budget depth
   are judged (operator option A). Entries of a finish op stay judged (lead decision: a
   finish entry plunging into thick stock is the signal the operator wants; ask the
   operator if it is too noisy). The drawn depth line now uses the LUT key diameter (the
   tip), not a tapered tool's shaft.
   - **FM1: ATTRIBUTED (2026-12-07 night), NOT re-blessed; the re-bless needs the operator.**
     The simulated subset differs from the blessed file in 59 values. Every value has a
     source commit (`fm1_attribution/ATTRIBUTION.md`, one row per value; the outputs per
     commit are beside it):
     - bd7769144 (P48, the cycle-time walk plans the junction speeds, 2026-11-22): 5 values
       (EndMill Profile mdf `depth_cap_mm`; four Scallop peaks, 1 to 4 %).
     - 73b6142d8 (the engaged depth is the wood over the cutter, 2026-11-25): 40 values
       (`depth_peak_mm` and the power, force and deflection peaks that follow it; bull nose
       Pocket and Adaptive, ball and tapered Scallop, ball DropCutter). 4 of them are the
       Scallop values of bd7769144 again, so 41 numeric cells differ.
     - 3f56065c9 (G-RINGLIMIT): 0 values.
     - dc3ae5cfb (G-FINISHDEPTH): 18 values, all `diagnostic_ids_after_sim` /
       `diagnostic_severities_after_sim` (the new `load.vendor_depth.*` rows; intended).
     Neither P0 commit moved a number. Both source commits of the 41 are older than this
     campaign and did not re-bless FM1. The pre-simulation matrix (1000 cells) equals the
     blessed file at every commit. To read before a re-bless: each Scallop cell gets THREE
     `load.vendor_depth.exceeds` Critical rows (`from_tool_load.rs`: one for the op and one
     for each cut group that exceeds; the operator can rule that this is noise),
     and at 73b6142d8 the tapered Scallop power peak falls while its force peak rises.
     The op golden `every_op_keeps_its_toolpath_g_opgolden` had 33 known moved rows before
     this work (not re-blessed either).
   - A peer session ran `cargo test --workspace` on this machine during the work: use
     `scripts/cargo_lane.sh` and expect contention.
3. **Review job after P0.** Rebuild the GUI from the committed tree, load
   `planning/rivmap_block_job/nz_wanaka_21_front_planner_review.toml`, generate all, simulate,
   then: the new check should flag the R1 tier (op 45) as Critical where it cuts deeper than
   2 mm (about 2.9 mm at the board edge wall, the coastline wall and narrow valley floors;
   map `$S/deep/r1_deep_wide_map.png`). It may also flag the big-ball tier (peak ~5.3 mm).
   Look at the simulated stock in the GUI (the uncut centre was found only that way).
   Re-time at a500 (corrected front: 169.4 min). The operator runs an air or scrap test
   before any real cut.
   - **DONE 2026-12-07 night** (GUI built from b1eaf66a6; Generate All: 35 steps, 13
     simulations, 0 errors; collisions 0, rapid collisions 0). Pictures:
     `/home/ricky/.cache/rs_cam_mt/step2/` (`gui_r1_metrics_zoom.png`, `gui_r1_closeup.png`,
     `gui_sim_warnings.png`, `sim_final_6view.png`). The simulated relief shows no uncut
     centre and no visible step.
   - The check FIRES on the R1 tier (op 45): `load.vendor_depth.exceeds`, Critical, "Finishing
     pass cuts 2.92 mm deep (vendor depth ceiling 2.00 mm)". The limit row is `vendor_axial`,
     group `body`: 2.92 against 2.00 mm, "depth 46 % over vendor depth cap". The entry group
     (0.56 mm) and the link group (0.06 mm) are inside. Op 45 `truncated_core_mm2` 0,
     `untouched_material_mm2` 0. Its width peak is 108 % of the tip diameter.
   - The big ball (op 44) is INSIDE its vendor depth (5.84 against 6.35 mm). It has another
     Critical: `project.entry_load`, 235 of 9 474 entry samples remove more than 1.72 mm, peak
     3.25 mm at (49.5, 37.3). Emitted feeds warning on op 44: plunge entries run to 2 500 and
     ramp entries to 2 293 mm/min against a stated 762 mm/min. On op 45: ramp entries run to
     1 780 mm/min against a stated 240 mm/min ("set at generation"). NOT examined yet.
   - **What the check does NOT do (operator to rule):**
     (a) It names ONE sample (the peak). It gives no count and no map of the deep spots; the
     operator cannot see WHERE in the GUI. (The 11 739 samples deeper than 1 mm come from the
     sample file, not from the product.)
     (b) It is absent from the project triage (`run_simulation` / `get_diagnostics` `triage`)
     and from the Simulation "Warnings" list. The triage reads the project verdicts only
     (`triage_from_parts`); no load gate (chip, power, deflection, vendor depth) enters it.
     The finding shows on the op's Metrics tab ("1 outside limit"), in the "exceeds 6/22"
     chip, in `get_toolpath_diagnostics`, in the limit rows and as an export warning.
     (c) The face of `project.crosses_standing_material` reads "Link crosses uncut stock" for
     a body cut (op 45: 13.9 % of the cutting samples remove more than 0.50 mm).

### P1: finish preparation (operator wants it; design first, then build)

4. **Finish preparation op.** Design in section 5. Write the design for the operator's
   approval before code. Measure first how many levels this job needs.
   - **Step 0, a prototype with job edits only (hours, not days; do this first).** Each
     toolpath has `rest_analysis` (`enabled`, `cell_mm`, `min_valley_depth`,
     `region_margin_mm`). VERIFY first what it does (the lead believes it confines an op to
     where stock stands above a depth on the remaining stock; not checked). If it does: in a
     copy of the review job, put 2 or 3 copies of the R1 tier before the real R1 tier, each
     with rest analysis on and `stock_to_leave` 1.5 / 1.0 / 0.5 mm (deepest first), same
     tool (no tool change). Run the five acceptance tests below and look at the pictures.
     This tells the operator whether the clean, low-link finish is real before the product
     op is built. Full product op estimate: several days (most of it in the derived-op
     lifecycle across session, project file, GUI and MCP).
   - **`rest_analysis` VERIFIED from the code (2026-12-07 night): it does NOT confine its own
     op.** The stage `attach_generic_rest_analysis` (`compute/execute/dressup_apply.rs`) runs
     AFTER the op generates. It attaches `rest_grid` and `rest_regions` to the result of the
     op. With a stock reference: rest(x, y) = top of the stock BEFORE the op, minus the drop
     surface of the op's own tool. The mask is rest > `min_valley_depth`; the regions are the
     mask grown by the valley radius plus `region_margin_mm`, at most 64 regions
     (`MAX_REST_REGIONS`, the largest by area; a finding records the cut). ANOTHER op uses
     them through the boundary source `derived_rest_regions { source_toolpath_id }`. On load,
     `normalise_rest_analysis_demand` sets `enabled` from "an enabled consumer names this op".
     A consumer with a larger tool than the source refuses (D53).
   - **So the prototype has two forms** (`make_prep_proto.py`; both are job edits only):
     `prep_a`: three copies of the R1 tier (leave 1.5 / 1.0 / 0.5 mm) with the planner tier
     boundary; the air-cut filter (`dressup::filter_air_cuts`, every op from remaining stock)
     drops the fed moves in air. `prep_b`: level 1 as `prep_a` with rest analysis on; level 2
     takes the rest regions of level 1 as its boundary, level 3 those of level 2. `prep_c`: a
     probe op (a copy with a 4 mm leave) gives the regions of level 1 too. `prep_d`: as
     `prep_c` with a 2 mm region margin.
   - **Step 0 RESULT (2026-12-08, CLI b1eaf66a6; nothing ran on the machine).** Page:
     `prep_proto/index.html` (figures and `measure.json` beside it; `prep_report.py check
     prep_proto` asserts 15 claims). "Layer" = the stock before the R1 tier minus the stock
     after it, per 0.2 mm cell of the R1 territory (744 cm²); it reads two stock maps and no
     engagement model.

     | Variant | Prep time (min) | Prep lifts | Front (min) | Thickest layer the R1 tier removes | Cells over 0.6 / 1.0 mm |
     |---|---|---|---|---|---|
     | no preparation | 0 | 0 | 169.1 | 2.40 mm | 115 744 / 17 979 |
     | prep A | 133.3 | 1 489 | 302.4 | **0.50 mm** | 0 / 0 |
     | prep B | 41.3 | 491 | 210.5 | 1.50 mm | 62 269 / 3 135 |
     | prep C | 33.6 | 380 | 202.8 | 1.71 mm | 61 382 / 3 123 |

     1. **The idea works on the stock.** After prep A the final R1 pass removes at most the
        0.50 mm skin in every cell. The finished stock is the same as without preparation
        (0 cells differ by more than 0.05 mm); collisions 0 in every variant.
     2. **The product's depth check does NOT see it.** The R1 tier's `vendor_axial` body row
        reads 2.9209 mm "exceeds" in EVERY variant, at the same sample (166.2, 75.6). The
        reading is the height of the contact along the cutter (73b6142d8: the highest material
        top over a cut cell minus the lowest cutter surface). In a narrow valley the FINISHED
        wall stands beside the cutter: at the 268 samples over 2.0 mm after prep A the finished
        surface within 1.2 mm stands 2.38 mm (median) over the tip, and the thickest layer
        removed there is 0.50 mm. So acceptance test 1 as written (section 5) cannot pass on
        this relief with any preparation. Power peak 0.0399 -> 0.0348 kW; the lineage peak
        2.41 x 2.14 -> 2.37 x 1.99 mm. OPERATOR TO RULE: the finish-depth check needs a
        removal measure (the layer above is one, and it gives a map), or a width clause.
     3. **The air-cut filter is the wrong confinement** (prep A): 133 min, 1 489 lifts to the
        safe plane, 137 m of rapids; most of the fed length is in air (the filter feeds through
        an air run when a lift is not faster).
     4. **The generic rest regions are fast but not complete** (prep B, C): levels on regions
        take 1.0 / 4.9 / 20.6 min with 4 / 15 / 16 lifts, but half of the cells over 0.6 mm
        stay. Causes seen: `MAX_REST_REGIONS` = 64 (level 3 keeps 64 of 354 regions) and whole
        valleys with no level 2 or 3 pass (`prep_proto/fig_paths.png`). A product op needs a
        thickness mask that is complete by construction. The probe is not free (7.2 min, 345
        lifts): at a 4 mm leave the path still side-cuts the frame wall at the relief edge.
     5. **Prep D is void**: the 2 mm margin merges the regions into 3, and level 1 refuses with
        G-RINGLIMIT (268 rings, 21 mm² would stay uncut). `variants` still says `status: ok`.
     6. **The final finish does not change**: 729 link runs, 729 fed runs, 9 lifts, 79.4 min in
        every variant. Its path does not depend on the stock. The preparation removes the
        thick cuts; it does not remove links from the final finish.
     7. In the scallop op `stock_to_leave` is an AXIAL offset (`ring_generation.rs`: `cl.z +
        stock_to_leave`), so a level is the finish path lifted in Z. A level reaches every
        place the finish reaches.
     8. The vendor depth of the R1 is 2.0 mm; the thickest layer is 2.40 mm (17 979 cells of
        1.86 million are over 1.0 mm). The prototype's 0.5 mm step is far below the vendor
        row; a product rule (section 5: step from the vendor row) needs fewer levels.
   - **Shown in the GUI (2026-12-08 morning, GUI from b1eaf66a6).** The GUI holds the prep A job
     (`$R/jobs/prep_a.toml`, R = `~/.cache/rs_cam_mt/prep`): 25 ops generated, simulated at
     0.2 mm, collisions 0. The GUI and the CLI agree: the R1 tier depth row is 2.92 mm
     "exceeds" (same sample); level 1 reads 1.74 mm and level 2 reads 1.97 mm (within 2.00);
     level 3 (leave 0.5 mm) reads 2.46 mm "exceeds", so the chip says "exceeds 7/25" (the
     review job: 6/22). A level has the contact-height reading of the finish, less its lift.
     Pictures (looked at): `$R/gui/prepA_before_r1_close.png` shows the 0.5 mm terraces of the
     levels on each slope before the R1 tier; `prepA_final_close.png` shows the same place
     smooth after it; `prepA_stock_before_r1_top.png` is the full board. The review job
     pictures of step 2 are in `~/.cache/rs_cam_mt/step2/`.
   - Found on the way: `summary.json` `per_toolpath` of a `variants` run listed the new ops
     last, not in run order; a variant with a failed op reported `status: ok`. Both FIXED by
     G-FAILEDOP (b9a0eaa1f; sentry `a_failed_operation_is_listed_not_dropped_g_failedop`).
     Not fixed: `cavalier_contours panicked tidying a ring` (caught, one warning).
5. **6 mm rest before the big ball: REJECTED (measured 2026-12-07).** Variant
   `$S/deep/rest6.toml` (op 21, 6 mm 3D adaptive from remaining stock, confined to the
   planner tier-1 regions, before the big ball): 69.1 min at a500 (the tier-1 regions cover
   most of the land; the old full-board 6 mm rough was 53.0). The R1's worst cut did not
   move (ap 2.41 x ae 2.14 mm, same place): those spots are too tight for a 6 mm. Only the
   big ball's peak fell (ap 5.31 -> 4.30 mm). Front 238.1 min. This supports the same-tool
   finish preparation (section 5).
6. **Big-ball tier time: DEFERRED (operator, 2026-12-07).** "We want a clean cut before we
   re-optimise for speed." Do not tune speed until the review job cuts clean (P0 and the
   finish preparation done, an air or scrap test run). Data for later: iso-scallop tier 0 =
   55.8 min at a500; unified tier 0 = 3 078 s on the base profile (not yet timed at a500);
   raster 1.00 = 28.3 min on the base profile at the quality of scallop 0.075.

### P2: planner and product

7. A FIRST plan still appends its tiers at the end of the setup (after an outline profile);
   only a re-plan keeps the slot. A placement rule is open (`session/multitool.rs`).
8. Fine-tier default strategy: scallop beat unified by about 40 % in the R1 tier on this
   relief; an older study on another part found the opposite. Measure a second relief
   before a default changes.
9. The new planner feeds row in the GUI dialog has not been seen on screen.
10. Pencil reach policy: `surface/reach.rs` subtracts the cutter width twice at a fine rest
    cell (19 590 valley branches refused at 0.1 mm). Needs an operator ruling. Low priority.
11. The scallop cascade spaces rings in plan, so the cusp grows by about 1/cos²θ on slopes
    (measured: over 0.1 mm 3.6 % on 0-10°, 9.7 % on 20-30°). Iso-scallop uses the correct law.

### P3: links and instruments

12. Ramp, spiral, radial and horizontal finishes do not use the shared link kernel; pencil
    has its own link stage. Tidy-up, no gain on this job.
13. Taut-string hull vertices are not rounded (measured: links are about 4 % of R1 time).
14. DONE 2026-12-07 (G-DEVMODEL): `rs_cam_cli variants --deviations` compares with the one mesh
    model that the simulated toolpaths of the setup name (on wanaka front: the relief). It
    writes `written: false` with the reason when they name no mesh model or more than one.
    Before, it compared with the project's FIRST mesh (the back target). `quality.py` still
    works: it reads only the `top_z` grid.
15. DONE 2026-12-07: the a500 machine profile is in the repo (section 6).

## 5. Design sketch: finish preparation (operator, 2026-12-07)

**DESIGN FOR APPROVAL (2026-12-08): `prep_design/index.html`** ("Max depth of cut for 3D finishing
ops"). It follows the operator ruling of 2026-12-08 (section 2) and REPLACES the shape of the
sketch below (a separate derived op with lifted copies on region boundaries). In short: one
option on every 3D finishing op; for each point of the finish path the op measures the layer on
the stock before the op, and cuts the same point higher first where the layer is over the max
depth; all cuts of one area run before the next area; links through `finish/surface_link.rs`;
the finish path does not change. The numbers behind it (`prep_design.py build / check / page`,
12 claims): the three lifted copies of step 0 removed 1.57 cm3 from 8 % of the cells in 133 min;
the layer is over 1.0 mm on 0.97 % of the R1 territory (224 regions, 221 of them need one extra
cut; estimate 4.8 min) and over the vendor depth 2.0 mm on 4 mm2 (3 regions). Six decisions wait
for the operator (page section 5): the default (off at first), what "Auto" means (the vendor
depth), fresh-stock ops, the depth-check reading (add the per-cell layer beside the contact
height; G-VDEPTH stays), Project Curve, the name. APPROVED by the operator 2026-12-08 ("your decisions look good!"): the design and the six
recommendations. No product code exists yet.

**Phase 0b DONE (2026-12-08): the rule on the real finish path, offline** (page section 3b;
`prep_points.py build <root> prep_design`, then `check prep_design`: 14 claims; about 2 min,
under 1 GB). The script takes the 929 266 stamps of the R1 tier and the stock before it, makes
the runs, areas and links, and cuts a virtual stock in order. Two forms:
- `before`: a point gets extra cuts when its layer D(p) on the stock BEFORE the op is over d.
  Order-free. At d = 1.0: 9 211 points, 222 areas, 3.66 m, +10.4 min.
- `live` ("at the time of the cut", the operator's reading): a point gets extra cuts only
  where the finish, in its own order, would remove a layer over d; the count still comes from
  D(p). At d = 1.0: 391 points, 53 areas, 0.26 m, +1.19 min. It costs 4 to 10 times less at
  every d (0.5 mm: +15.3 min against +84.6).
- The rule holds in both forms at every d (no extra cut and no finish stamp over d). `live`
  needs one repair round at d = 0.5 and 0.6 (a lead point with no flag met thick stock; it
  then gets the full count of `before`; 4 and 8 points).
- The finish alone peaks at a 2.06 mm STAMP layer; 391 stamps are over 1.0 mm and one is over
  the vendor depth (2.0 mm). CORRECTED the same day: the stamp layer reads low (next block), so
  these counts are not the number of deep cuts.
- At d = 1.0, 85 % of the `live` points lie in a 5 mm band at the rim of the board. This is
  geometry: a narrow groove at the foot of the frame wall. The big ball passed within 1 mm of
  all 330 of these points and its tip stayed 2.1 mm (median) over the R1 tip (claim (n),
  `prep_points.py rim`). The R1 is the first tool that enters the groove.
- Links: a 0.5 mm lift over cut ground is not always sufficient (up to 1.66 mm more at
  d = 1.0, 3.93 mm at d = 0.5 in `before`); the stage must read the live stock on each link.
  A fed no-lift link between neighbour runs helps little.
- The estimate of 4.8 min at d = 1.0 was low for `before`: short runs cost more link time
  than cut time.

**CORRECTION (2026-12-08, lead): the `live` flag is NOT safe; phase B builds `before`.** The
lead first chose `live` and told the operator that the R1 tier is not too deep at "Auto". Both
were wrong. Measured (`prep_points.py sound`, claims (o) and (p), page section 3b):
- The `live` flag is what ONE stamp removes from one cell. The finish moves are 0.18 mm
  (median), so a ball that goes forward or sideways into thick stock removes each column in
  many small steps. Where D (the stock over the cutter surface, before the op) is over 1.0 mm,
  the stamp layer is 0.36 of D (median). This is the fault that G-VDEPTH removed from the
  depth gate (the V-bit that read 2.24 mm in 6.4 mm of wood).
- A side pass in stock of thickness T has a depth of cut of T, whatever its stepover. The
  vendor depth limits that depth. `live` gives such a pass no extra cut.
- Of the 8 820 points that only `before` flags at d = 1.0, 3 599 read a product depth over
  1.0 mm together with a width over 20 % of the diameter. On the finish with no extra cuts,
  452 samples read a depth over 2.0 mm with that width. The rim groove is 2.6 mm deep at the
  examined section. So the "Critical 2.92 mm" of the product is not only a skim on walls.
- `before` uses D: no stamp length, no order. The rule holds by construction. Price on this
  job: +0.5 min at 2.0 mm ("Auto": 241 points, 11 areas), +10.4 min at 1.0 mm, +84.6 min at
  0.5 mm (finish 79.4 min).
- CONSEQUENCE for the phase A field `axial_layer_mm` (5594fccad): it is a per-stamp reading
  and depends on the stamp length for a ball or a cone. It is not a candidate for the depth
  gate as it is. The question "which reading does the depth gate use" stays open; D on the
  stock at the time the cutter arrives is the candidate to examine (not started).

**Phase B plan (lead, 2026-12-08; from the code facts of agent `prep-design-facts`).** These
points refine page section 3.5; the operator has not seen them yet.
- PLACE: one stage in `JobPhases::run_stages` (`session/compute.rs`), AFTER the dressups and
  the boundary clip / entry split, BEFORE `cap_feeds_at_axis_rates`. At this place the finish
  of "option on" is the toolpath of "option off", move for move; the stage only puts moves
  before it. GUI, MCP and CLI all go through `run_stages`, so they agree by construction.
- MEASURE (after the correction above): the `before` form. D(p) = the stock over the cutter
  surface at a path point, on the prior stock. The query exists:
  `TriDexelStock::max_clearance_tip_z_for_profile` gives the lowest tip Z that clears the
  stock; D = that Z minus the tip Z of the point. The link code uses the same query. A point
  with D over d gets n = ceil(D / d) - 1 extra cuts; extra cut k is the point lifted k x d.
  No simulation runs at generation. A descent onto a run start is at most d deep by the rule.
- ORDER: areas; in an area all levels top-down; a `RapidOrderBarrier` span at each run start.
  Links through `relink_fragments_reading` with `reorder: false` and the `Snapshot` read (the
  prior stock is never lower than the live stock, so the link height is safe).
- INSERT: through the C1 `Transformed` door (`trace/transform_provenance.rs`), because moves
  before the finish shift every move index that the generator bound.
- SETTING: ONE field on `DressupConfig` (per toolpath, shared by every op), not nine fields on
  nine configs. Type after the template of `feeds::entry_rule::EntryAngle` (hand serde, hand
  `ParamType`): `Off` (default) / `Auto` / a value in mm. A capability flag on the nine
  finishing rows gates it. MCP `set_dressup_field`, the project TOML and the CLI follow.
- AUTO: `tool_load::chip_envelope_row` then `feeds::cutter_constraints::vendor_ap_ceiling_mm`
  (both public, the same row as the vendor depth gate). No row or `Material::Custom`: the
  option warns and does nothing.
- FRESH STOCK: `prior_stock` is `None` for an op that does not read the remaining stock. The
  option then warns and the op cuts as today (decision 3).
- GUARD for "off = no change": G-OPGOLDEN (`every_op_keeps_its_toolpath_g_opgolden`; 46 rows
  are known red, diff against `planning/feeds_contract_2026-11-03/opgolden_known_46_rows.txt`).
- Two steps, one Opus implementer: B1 the pure kernel (`finish/` module: final toolpath +
  prior stock + cutter + d gives the extra cuts) with synthetic sentries; B2 the wiring, the
  setting, Auto, the diagnostics and the surface sentries.

**Phase B1 DONE (3a8cdac55, 2026-12-08):** the pure kernel `finish/depth_steps.rs`
(`plan_depth_steps`, `extra_cuts_toolpath`, `push_run`) and the read-only query
`TriDexelStock::standing_layer_mm` (`dexel_stock/layer_query.rs`: full-coverage cells only,
the `pre_fresh` of the stamp kernel; it does not read an outer rim of 1.24 cells). Sentry
`a_finish_through_thick_stock_takes_depth_steps_g_maxdepth` (6 tests; red with
`ceil(D / d) - 2`). No product path calls the kernel yet.
Operator, 2026-12-08: the setting is ONE control per toolpath beside the link and dressup
settings (yes to the lead's plan); the trial for the two red depth sentries may run.
**Phase B2a DONE (2c7cec918, 2026-12-08):** `LayerProbe` (the pruned query, same bits; the
R1 at a 0.2 mm cell reads 198 cells per point, not 1 090; 100 000 points in 1.9 s debug).
A B1 defect fixed: under the stock bottom the query read the material length, so a 45 deg
slope was planned 8.2 mm short; the query now reads the stock top over the cutter surface
(safe side). Sentry `a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth`:
with point stamps no cut meets more than d on slopes 0.25 / 0.577 / 1.0 and on `terrain.stl`;
each run entry meets at most d; 0 of 40 870 check points need more levels (between samples,
at the rim).
FOUND AND MEASURED (not fixed; the fix is the operator's call): G-SWEPTSLOPE. The product
simulation leaves stock on slopes that the real tool removes. Report by agent `phase-a-layer`;
the lead ran the instrument again and read the same numbers (2026-12-08). Instrument:
`tests/a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope.rs` (two `#[ignore]` tests,
82 s and 105 s debug; the reference is point stamps, and the test asserts that the reference
meets the analytic envelope).
  - CAUSE: each stamp kernel reads the tip depth of a cell at the XY projection of the cell on
    the move (`depth = sd + t_center * seg_dd`: `stamping.rs:1214`, `:1505`, `:2260`,
    `swept.rs:632`). The lowest cutter surface over the cell is ahead of that point on a
    descent. The 0.02 mm Z cap (`fb1185f2c`, 2026-07-09) bounded the error. The swept kernel
    stamps a whole ramp chunk with the rule, and `StampDispatch::Auto` resolves to `Swept`
    since `34d8917ae` (2026-08-21). The playback route never had the cap. The doc at
    `swept.rs:38-41` ("more accurate") is false.
  - SIZE: one 20 mm move leaves `r (sec theta - 1)` for a ball and `slope * r` for a flat end
    mill. At 45 deg: 0.621 mm (ball D3), 0.414 mm (R1), 3.000 mm (flat D6). Short moves reduce
    it: a round tip leaves about `sec^3(theta) L^2 / (8 r)`, a flat about `0.87 slope L`.
    At 0.2 mm moves and 45 deg: 0.010, 0.015 and 0.173 mm. `PerStamp` and `WholeToolpath`
    leave at most 0.015 mm.
  - RELIEF (terrain window, R1 finish, 0.3 mm moves, against point stamps): max 0.211 mm on a
    68 deg wall, p99 0.063 mm, median 0; 288 of 14 641 cells over 0.05 mm. With 3 mm moves:
    max 0.340 mm, p99 0.311 mm, 36 % of the cells over 0.05 mm.
  - WANAKA (an ESTIMATE from the step 0 samples with the two formulas, not a simulation): about
    11 % of the R3.2 finish length and 23 % of the R1 finish length leave over 0.05 mm at the
    centre line; 3 % and 8 % leave over 0.10 mm.
  - WHO READS IT: every `FromRemainingStock` reader of `prior_stocks` (rest territory, pencil
    rest depth, `regions_per_level`, the entry replay, the air-cut filter, the links, the
    G-MAXDEPTH plan), the deviation map (phantom under-cut on steep walls), the playback
    stock, and the cut trace of the NEXT op (depth, width and volume read high). The cut
    trace of the op ITSELF reads low on a descent. The direction for a rest plan is the safe
    one (more stock than real), but the pictures and the worst-cut numbers of this roadmap
    read high on steep walls.
  - FIX PROPOSAL (not built): the per-cell surface is the minimum of `sd + t seg_dd + h(d(t))`
    along the (sub)segment; convex for every profile with `h` convex, so one stationary
    point, from a small table per segment; a level move is bit-identical. It moves: the 18
    hashes of `the_six_cell_loops_write_the_bits_they_wrote_before_the_driver`, the rest rows
    of G-OPGOLDEN, FM1 (so bless FM1 ONCE, after this fix), and the wanaka rest chains. It
    makes the slope allowance of the G-MAXDEPTH S-SLOPE sentry stale.
  - RULED (operator, 2026-12-08): "yes to fix the sim. if its an issue then maybe first do a
    quick scan for other issues in this area as its been a while since it was built. should
    be a solid effort to fix. pinned tests I dont care to much, if they where based off non
    good code." Lead reading: the fix is approved; a pin that moves because the old stamp was
    wrong is re-blessed with the fix, and the lead reports each moved pin; every other
    re-bless still asks.
  - ORDER: (1) DONE: the accuracy scan of the stamping (agent `phase-a-layer`, measurement
    only). Report: `~/.cache/rs_cam_mt/sim_scan_report.md`; instruments (9, ignored) in
    `tests/the_simulation_meets_the_swept_volume_g_simscan.rs`. (2) The fix, ONE shared
    per-cell rule in `dexel_stock/`, after B2b is committed (B2b needs G-OPGOLDEN unmoved to
    prove "off = no change"). B2B IS COMMITTED (80d06a666, 2026-12-08): the simulation session may
    edit `dexel_stock/` now. (3) The re-bless of the pins that the fix moves, FM1 included, once.
  - SCAN RESULT (agent report; the lead confirmed the slope part, and runs cases 4 and 9):
    two families. (A) the `t_center` rule: F1 a near-vertical move (XY 0.02 mm, 2 mm down)
    leaves the full 2 mm, 50 % of the hole volume (the degenerate test `seg_len_sq < 1e-20`,
    `stamping.rs:1956`, takes only an exact plunge); F2 the slope error in every tool shape
    (one 22 mm flat ramp removes 11 % less volume than `PerStamp`); F3 the end of a path
    (0.10 mm with 0.2 mm moves). (B) rim compounding in `ray_blend_above` (`prod(1 - f_i)`
    after repeated partial stamps): F4 a flat slot cut in 0.2 mm moves overcuts each wall by
    0.185 mm at the wanaka cell (0.4 mm), 0 as one move; F5 the playback stock and the
    metric stock (`prior_stocks`) differ at 170 of 40 401 cells, by up to 2.6 mm, after two
    ops on the relief. CLEAN: FromBottom, band and tile seams, level cuts of five tool
    shapes, arc chords (0.006 mm), volume conservation (0.000 %). Proposed design: the
    per-cell minimum along the segment, and an order-free blend against the cell top at the
    start of the toolpath. OPEN in that design: `max f` against the union when two passes of
    one toolpath each cover a part of a cell (not measured).
  - SPLIT (operator, 2026-12-08: done): the fix is with a second session (`rs-cam-a4`).
    That session owns `crates/rs_cam_core/src/dexel_stock/`, the stamp pins, the rest rows of
    G-OPGOLDEN and FM1. This session keeps `compute/`, `session/`, `finish/`, `rs_cam_viz`,
    `rs_cam_cli`, `rs_cam_mcp` and this folder. Sync points: (a) no product edit in
    `dexel_stock/` and no G-OPGOLDEN re-bless before B2b is committed; (b) the phase D
    numbers and pictures wait for the fix, because they read the simulated stock; (c) both
    sessions use the cargo lane with `CARGO_LANE_SLOTS=1`, and no tree-wide git.
Phase B2b DONE (80d06a666, 2026-12-08; agent `b2b-wiring`, gated by the lead): the wiring in
`rs_cam_core`. Report: `~/.cache/rs_cam_mt/phase_b2b_report.md`.
  - BUILT: `DressupConfig::max_depth_of_cut` (`MaxDepthOfCut`: Off default / Auto / Stated;
    wire: absent, null or "off"; "auto"; a number; Off writes no key); `DressupKey::
    MaxDepthOfCut`; the capability `takes_max_depth_of_cut` on the nine rows; the stage
    `session/compute/max_depth.rs` in `run_stages` after `clip_and_split_entries`; findings
    `load.max_depth.steps` (info), `.no_prior_stock`, `.no_vendor_depth`, `.not_taken`
    (warnings; none refuses). A stated value that is not finite and positive is refused at
    the domain door (`validate_dressups`), at the setters and at load (the W6b rule).
  - PROVEN: S-TAIL (1256 extra moves, then the 700 moves of "off" unchanged); S-RULE (the
    finish alone meets 5.75 mm; with the extra cuts the worst layer is 2.000000 mm = d);
    S-WALK, S-FRESH, S-AUTO, S-SET; two red-on-injection proofs. "Off = no change" on the
    goldens: `every_op_keeps_its_toolpath_g_opgolden` and `transform_provenance_fingerprints`
    print the same output at HEAD (6205b7f0a, a separate checkout) and with B2b.
  - RED ON MASTER BEFORE B2B (not caused by it; baselines in `~/.cache/rs_cam_mt/
    opgolden_at_6205b7f0a.out` and `provenance_fingerprints_at_6205b7f0a.out`): G-OPGOLDEN
    has 78 red rows, and the known-rows file (46, dated 2026-11-03) is stale: the
    `unified_finish/*` rows moved with G-RINGLIMIT (3f56065c9), rest rows with G-LIVELINK
    (226db817b). `transform_provenance_fingerprints`: 2 pins (`three_pass` 42 against 41
    moves, `arc_raster` 65 against 62). `every_op_conforms_w4` `check6` (known).
  - FOUND: S-GATE. The vendor depth finding does NOT clear with the option on. On the
    fixture (R1 tapered ball beside a 5.75 mm wall of stock) it reads 5.75 mm with Off and
    with Auto: the layer of each cut is 2.0 mm, but the finding reads the contact height,
    and the taper flank touches the full wall as a thin sliver. This is the open ruling
    "which reading the depth gate uses". Measure it on wanaka in phase D, then ask.
  - FOLLOW-UPS (accepted for now by the lead; none is a default): (1) Ramp, Spiral, Radial
    and Horizontal finish have no link ceiling (`LinkCeilingNeed::NoLink`), so their extra
    runs link with a retract (safe, slower); (2) the extra cuts enter with a plunge, not the
    ramp or helix of the op; (3) Scallop, Unified Finish, Ramp and Radial state no stepover,
    so their runs join at one cutter diameter; (4) the fresh twin cycle time does not hold
    the extra cuts; (5) S-RULE through the session runs on a flat plate, so its slope
    allowance is not exercised there (the kernel sentries cover slopes).
Between-sample bound DONE (9fc92f284, 2026-12-08; agent `phase-a-layer`, gated by the lead).
  The relief sentry asserted the strict limit between two sample points. That held only on
  the old stock, which is too high on steep walls (G-SWEPTSLOPE): with the simulation fix a
  point between two samples reads 0.00076 mm over `d`. Now the rule is strict at each sample
  point and `d + G` between two neighbour samples of a straight move
  (`finish::depth_steps::between_sample_gap_mm`: the largest chord gap of the tool profile
  over one sample spacing; `full_coverage_radius_mm` = `R - (3/8) cell`). Report:
  `~/.cache/rs_cam_mt/between_gap_report.md`.
  - G IS LOOSE (a worst case of the tool shape). R1 tapered ball: 0.146 / 0.338 / 0.765 mm
    at cells 0.1 / 0.2 / 0.4 (the cone starts at a kink at radius 0.995 mm). Ball D6: 0.035
    / 0.050 / 0.074 mm. The relief at cell 0.2 reads 0.00076 mm, 1/450 of G. The worst case
    needs a move that descends at about 80 degrees with the kink over a stock edge.
  - LEAD DECISION: the tolerance. A finer sample step lowers G only linearly at the kink.
    PHASE D: measure the real excess between samples on wanaka (the ignored instruments
    `instrument_between_samples_and_rim` and `instrument_between_gap_table` of the sentry).
  - Outside the bound, stated in the doc: a cell that enters full coverage between two
    samples (the rim), and an arc move.
Phase C DONE (c13a72aba, 2026-12-08; agent `b2b-wiring`, gated by the lead in a separate
checkout of HEAD plus the diff): the surfaces. Report: `~/.cache/rs_cam_mt/phase_c_report.md`.
  - BUILT: (C1) `session/max_depth_state.rs`: `resolve_auto_depth` and `resolve_max_depth`,
    THE resolution that the stage calls, and the `Peek` read
    `ProjectSession::max_depth_of_cut_state` (takes the option, the setting, what Auto
    resolves to, reads the remaining stock; `warning()` in the rule order of the stage).
    (C2) ONE row "Max depth of cut", the first row of Links on the Linking tab: a dropdown
    Off / Auto / Value; Auto shows the resolved depth ("2.00 mm", the vendor row on hover);
    Value is a number in mm. A warning is the row state (Caution outline) with the reason on
    hover, before a generation too; the row prints no sentence. It draws where the op takes
    the option, or where a value is stored. The three warnings anchor to the field. (C3)
    MCP: `set_dressup_field` and `set_dressup_config` take a number, "auto", "off" or null;
    the help text names the field. (C4) CLI: the `project` command gives the session moves;
    the job key is checked. (C6) `FEATURE_CATALOG.md`, `toolpath_stress_test/SHARED_SYSTEMS.md`.
  - PROVEN: (C5) `three_doors_give_one_max_depth_toolpath_g_maxdepth` (viz lib): 2 mm
    through the GUI draft write, the MCP field row and the project file give one toolpath,
    move for move, and it ends with the option-off toolpath. Viz `--lib g_maxdepth` (6),
    cli `the_cli_takes_the_max_depth_of_cut_g_maxdepth` (2), core lib
    `the_stage_and_the_read_resolve_auto_alike_c1`.
  - THE TEXT CAP MOVED: `the_inspector_text_is_bounded_ic1`, 3D Finish Linking 14 -> 15
    lines (the one approved row; lead decision, told to the operator).
  - OPEN, FOR THE OPERATOR: (a) the `job` command generates each op alone as a Fresh op, so
    a job file takes the key but only warns (`load.max_depth.no_prior_stock`); `project`
    cuts the extra passes. This is a gap against "GUI, MCP and CLI give the same answer" for
    the job door. (b) MCP `get_toolpath_params` has no dressups block, so a client reads the
    field only in the two setter replies. (c) "Reset to recommended" sets the row to Off.
  - NOT DONE: the look at the running GUI (7 checks, report section 6). It needs a GUI
    build; it waits until the simulation session has the machine free.
  - RED ON MASTER, viz (seen in the clean checkout; not caused by phase C; log
    `~/.cache/rs_cam_mt/viz_tests_head_plus_phase_c_2026-12-08.log`):
    `component_contracts_up2` (4 tests: `ui/multitool_planner.rs` holds 9 raw `DragValue`
    sites against 8 and 13 hand-rolled header chains against 12, since G-PLANFEEDS
    7f0413060: a debt of THIS campaign); `effects_are_stamped_wp19` (2: 44 test module files
    against a bar of 43); `production_writes_go_through_apply_wp15a` (1: `rs_cam_cli`
    `variants.rs` constructs rows that the table marks as not reached by the CLI).
  - MOVES WITH THE SIMULATION FIX (the other session's pin list): `rest_cascade_parity_
    g_restres` in `rs_cam_cli` and in the viz lib (the stock digest of "Rest pocket").
Simulation fix COMMITTED (e038bb5d2, 2026-12-08; session `rs-cam-a4`): G-SWEPTSLOPE (the
stamp cuts the swept envelope, `stamping::SegmentSurface`) and G-SIMSCAN F4/F5 (16 sub-samples
per cell keep their lowest cut, once per toolpath). That commit re-blessed the level pin, the
six-cell rows, the rest cascade digest, 100 fields in 23 arms of G-OPGOLDEN and 25 FM1 values.
STILL RED after it and not from it: G-OPGOLDEN 36 rows, FM1 50 values (G-VDEPTH, see below),
`transform_provenance_fingerprints` 2 pins. The split of files with that session is over.
Planner panel kit debt FIXED (7da92129f): `component_contracts_up2` is green again. Viz reds
that stay on master, not from this campaign: `effects_are_stamped_wp19` (2),
`production_writes_go_through_apply_wp15a` (1).
GUI look DONE (2026-12-08, GUI binary built from 7da92129f): the row reads Off, Auto
("2.00 mm"), Value ("1.0 mm"), and an op that does not take the option shows the Caution
outline. One line each, no sentence. Pictures: `~/.cache/rs_cam_mt/phase_c_gui/`.

**Phase D, first measurement (2026-12-08, rivmap100, 7da92129f, cell 0.2 mm, the two tiers
of `rivmap100_tiered_finish.toml`; the option set in the GUI session, not saved).** Rule of
the ruling: max depth = tip radius (R2.0: 2.0 mm; R1.0: 1.0 mm). Replies:
`~/.cache/rs_cam_mt/rivmap100_{baseline,radius_depth}_sim_7da92129f.json`; pictures and
scripts: `~/.cache/rs_cam_mt/radius_depth_riv/`.

| | Off | radius rule |
|---|---|---|
| total run time (s) | 5 334 | 6 373 (+17.3 min) |
| tier 0 (R2.0): moves / cut mm / rapid mm | 49 982 / 26 436 / 446 | 57 411 / 30 232 / 24 531 |
| tier 0: thickest bite of the finish (mm) | 2.31 | 1.96 |
| tier 1 (R1.0): moves / cut mm / rapid mm | 90 646 / 37 313 / 693 | 91 107 / 37 530 / 1 410 |
| tier 1: thickest bite of the finish (mm) | 1.03 | 0.96 |
| untouched / truncated area (mm2), each tier | 0 / 0 | 0 / 0 |

  - THE RULE HOLDS in the simulation: the thickest bite of each finish is under its radius.
    Tier 0 plans 838 runs in 15 areas (1 level, 1 619 mm fed; thickest layer 3.388 mm);
    tier 1 plans 57 runs in 9 areas (59.5 mm fed; thickest layer 1.610 mm). The extra cuts
    sit only on the ridges that the rough left (picture `riv_tier0_extra_cuts_plan.png`).
  - DEFECT FOUND: the order of the extra cuts. `plan_depth_steps` cuts one area in the
    finish order. An area is a single-linkage group and can span much of the relief, and a
    scallop ring visits distant places of it in turn. Result on tier 0: 543 fed chains,
    542 full retracts, 23 990 mm of rapid moves (the finish alone has 541 mm); the hop
    between two chains has a median of 16.2 mm and none is under the link cap (4.69 mm). A
    nearest-start order of the same chains (a what-if, `riv_extra_order.py`) gives a hop sum
    of 2 046 mm against 10 972 mm, and 400 of 542 hops under the link cap. The added
    17.3 min is link time, not cut time. This breaks "link by area" and "without many
    links".
  - FIXED (aad3a41f6, agent `extra-cut-order`, gated by the lead): in one (area, level)
    group the runs go by place (`depth_steps::order_by_place` on the shared
    `nn_order::NearestPicker`); the key (area, level descending) stays, so each higher
    level of an area is complete before a lower level. The link step keeps `reorder:
    false` (its picker reads no level). Report: `~/.cache/rs_cam_mt/extra_cut_order_report.md`.
    MEASURED AGAIN (GUI built from aad3a41f6; reply `rivmap100_radius_depth_sim_aad3a41f6.
    json`; pictures `riv_tier0_extra_cuts_plan{,_after}.png`, `riv_tier0_radius_paths{,
    _after}.png`):

    | tier 0 (R2.0), radius rule | before the fix | after the fix |
    |---|---|---|
    | fed chains / full retracts of the extra cuts | 543 / 542 | 67 / 66 |
    | rapid mm of the op | 24 531 | 3 212 |
    | total run time (s); added to Off | 6 373; +17.3 min | 5 746; +6.9 min |
    | thickest bite of the finish (mm) | 1.96 | 1.96 |
    | untouched / truncated (mm2) | 0 / 0 | 0 / 0 |

    Tier 1 (R1.0): rapid 1 410 -> 1 257 mm; bite 0.96 mm. What is left of the added time:
    about 213 s of fed moves at constant feed (510 mm of plunges at 480 mm/min = 64 s) plus
    acceleration. LEFT FOR THE SPEED WORK (deferred by the brief): the 66 hops have a
    median of 9.75 mm; the area order is still "as the finish first meets them"; the extra
    cuts enter with a plunge.
  - SEEN, NOT ANALYSED, NOT FROM THE OPTION: the export warns `export.feed_above_stated`,
    "ramp entries run up to 1938 mm/min, the stated ramp feed is 480 mm/min" (tier 1: 3000
    against 240), "set at generation". The wanaka base job has the same warning with the
    option off (`~/.cache/rs_cam_mt/prep/project_base.log`: tier 0 plunge entries 2500
    against 762, tier 1 ramp entries 1780 against 240). A question for the feeds stream.
  - SECOND RELIEF (2026-12-09, the wanaka front, the review job, Scallop Finish tiers 44
    (R3.175, max depth 3.175 mm) and 45 (R1, 1.0 mm); CLI `project` built from aad3a41f6,
    cell 0.2 mm; all files and scripts in `~/.cache/rs_cam_mt/radius_depth_wanaka/`:
    `make_jobs.py`, `run.sh`, `extra_hops.py`, `extra_time.py`, `extra_whatif.py`). Times at
    the a500 profile (`nc-time`, one tool file per tier):

    | | Off | radius rule |
    |---|---|---|
    | tier 0 (R3.175): thickest bite of the finish (mm) | 4.56 | 3.18 |
    | tier 0: moves / cut mm / rapid mm | 147 012 / 118 782 / 3 252 | 175 932 / 140 851 / 30 510 |
    | tier 0: time | 55 min 48 s | 84 min 39 s (+28 min 51 s) |
    | tier 1 (R1): thickest bite of the finish (mm) | 2.31 | 1.00 |
    | tier 1: moves / cut mm / rapid mm | 338 383 / 182 402 / 833 | 348 346 / 188 246 / 18 928 |
    | tier 1: time | 79 min 26 s | 93 min 44 s (+14 min 18 s) |
    | untouched / truncated (mm2), each tier | 0 / 0 | 0 / 0 |

    THE RULE HOLDS on the second relief too. THE COST IS LINKS AGAIN: tier 0 has 769 fed
    chains of extra cuts (20 537 mm fed, 713 s at constant feed) and 26 932 mm of rapid
    moves; tier 1 has 237 chains (5 339 mm fed, 451 s) and 17 765 mm of rapid moves. No hop
    is at or under the link cap (the area join: 6.35 mm and 2.0 mm). Two causes, measured:
    (a) THE AREA ORDER. Tier 1: hop sum 13 017 mm in plan order (median 19.0, p90 150.6 mm)
    against 4 057 mm for a global nearest-start order; tier 0: 14 784 against 10 518 mm.
    Many small areas, cut "as the finish first meets them", go back and forth over the
    relief. FIXED (f4e7ee7c9, `depth_steps::cut_order`: the next area is the area nearest
    to the end of the last run). Measured again (`project/radius2`): tier 1 hop sum 13 017
    -> 3 880 mm, rapid 18 928 -> 9 625 mm, 93 min 44 s -> 93 min 01 s; tier 0 hop sum
    14 784 -> 11 352 mm, rapid 30 510 -> 27 211 mm, 84 min 39 s -> 84 min 27 s; the bites
    do not change. THE TIME GAIN IS SMALL: the count of retracts does not change.
    rivmap100 at f4e7ee7c9 (GUI, reply `rivmap100_radius_depth_sim_f4e7ee7c9.json`): total
    5 744 s (5 746 before); tier 0 rapid 3 212 -> 2 798 mm, tier 1 1 257 -> 1 167 mm; bites
    1.96 mm and 0.96 mm; untouched and truncated 0.
    (b) ONE-WAY RUNS (picture `wanaka_tier0_extra.png`). The extra cuts lie in bands of
    parallel short runs. Each run keeps the finish direction, so the hop to the next run
    goes back over the run length. Tier 0: 501 of 772 hops are between one and two cutter
    diameters, over the link cap, so each is a full retract. A run cut against the finish
    direction (zigzag) makes that hop one stepover. OPERATOR QUESTION (asked 2026-12-09):
    the cut direction of half of the extra cuts then changes between climb and
    conventional; the finish does not change. (c) THE RETRACT HEIGHT. Each such hop goes to
    the safe plane (Z 30.5; the cuts are at Z 16 to 25.5). A lifted link over the stock is
    the other lever. NOT STARTED: link policy (speed work, deferred by the brief).
    WHERE THE TIME GOES (tier 0, `extra_time.py`): 713 s of fed moves at constant feed
    (lateral 524 s, plunges 162 s) of the added 1 731 s; the rest is the rapid moves of the
    retracts with their acceleration.
  - TWO READINGS OF "DEPTH" (the S-GATE question, now with relief numbers): with the rule on,
    the thickest bite of tier 0 is 1.96 mm, but the contact height at the same sample is
    3.49 mm (`load.depth.reported`; 3.96 mm with Off; inside the 4.00 mm vendor row). The option limits the
    layer thickness; a flank on a slope still touches higher. Tier 1: 0.96 mm against
    1.91 mm. ASK THE OPERATOR which reading "never cut too deep" means.
  - THREE-TIER PREVIEW (R2 > R1 > R0.5, default dials, `preview_tier_map`): R1 owns
    2 774 mm2 and machines 8 915 mm2 (the 2 mm overlap band: 3.2 times); R0.5 owns 829 mm2
    and machines 3 930 mm2 (4.7 times); the island cap gave 630 mm2 of R0.5 back to R1 (97 ->
    24 islands). The band is in tension with "bits only hit the things they really need
    to". TOLD THE OPERATOR (2026-12-09). The same preview at a smaller band (machined
    area and its ratio to the owned area; R1 / R0.5): 2.0 mm: 8 915 (3.2) / 3 930 (4.7);
    1.0 mm: 6 473 (2.33) / 2 358 (2.84); 0.5 mm: 4 559 (1.64) / 1 511 (1.82). The
    advisory of the tool names 0.58 mm for R1 and 0.24 mm for R0.5 (half of the median
    sliver width of the tier), so a band per tier fits better than one value. The seam
    quality at a smaller band is NOT measured; the default does not change without that
    measurement on two reliefs and the operator's yes. The three-tier plan also needs the operator's `tier_feeds`
    choice per tier (ruling 2026-12-06: the tool does not pick).
The stale slope allowance of the `Swept` arm of S-SLOPE and of S-RULE is REMOVED (c89398fcc,
agent `phase-a-layer`): the swept cut has the limits of the point cut; the largest reading
is 4.8e-7 mm over `d`.
OPERATOR RULING 2026-12-09 ("ill take your leads on these"; "+42 min seems like a lot at the
moment. but lets keep chugging here"). The lead's answers to the four questions, now in force:
  1. FEEDS of the three-tier proof job: `"suggest"` for each tier.
  2. DEPTH READING: the option limits the layer thickness (the thickest bite). The contact
     height stays the subject of the vendor depth finding (`load.depth.reported`). No change.
  3. OVERLAP BAND: measure the seam at a smaller band (a band per tier) on both reliefs,
     AFTER the proof job. No default changes before that measurement and a new yes.
  4. ZIGZAG: an extra cut may run against the finish direction. Reason: the extra cut is not
     the final surface; the unchanged finish cuts each point again. No new control.
     DONE: 6df9289ec.
THE +42 MIN ON WANAKA, SPLIT (`project/radius2`, script `extra_runs.py` in `~/.cache/rs_cam_mt/radius_depth_wanaka/`, feeds as
emitted, the rapid share by difference from the a500 time):

  | | R3.175 tier (+1 719 s) | R1 tier (+815 s) |
  |---|---|---|
  | retracts to the safe plane | about 1 007 s (770) | about 361 s (238) |
  | the runs | 499 s (1 720 runs, 18.5 m, median 7.9 mm) | 119 s (1 325 runs, 3.2 m, median 1.65 mm) |
  | plunges at the plunge feed | 162 s (1 443) | 272 s (1 094) |
  | fed links and lifts | 51 s | 63 s |

  What-if for the zigzag (`extra_flip.py`, chains of the exported program): R3.175
  tier, hops at or under the 6.35 mm cap: 0 of 769 today; 463 with a flip in the plan order;
  568 with a greedy order with a flip. R1 tier (cap 2.0 mm): 0 of 238 today; 12; 23. So the
  zigzag serves the coarse tier (estimate: 8 to 9 min). The R1 tier has many small places
  about 10 mm apart: its levers are (c) a lifted link in place of the retract and (d) the
  entry (1 094 plunges of about 1 mm at 240 mm/min). (c) and (d) are speed work, NOT STARTED.
ZIGZAG COMMITTED (6df9289ec, agent `extra-cut-order`, report
`~/.cache/rs_cam_mt/extra_cut_zigzag_report.md`): `depth_steps::PlacePicker` reads the two
end points of each run; `ExtraRun::reverse` is the one reverse; sentry S-ZIGZAG (a band of
8 runs has exactly 1 retract; 5 with the flip off). Lead gates green. MEASURED on wanaka
(`project/radius3`, CLI built from 6df9289ec, a500 times, the two-tier job):

  | | Off | area order (f4e7ee7c9) | zigzag (6df9289ec) |
  |---|---|---|---|
  | R3.175 tier: time | 55 min 48 s | 84 min 27 s | 72 min 41 s (+16 min 53 s over Off) |
  | R3.175 tier: retracts of the extra cuts / rapid mm | none | 769 / 23 084 | 194 / 7 257 |
  | R1 tier: time | 79 min 26 s | 93 min 01 s | 91 min 46 s (+12 min 20 s over Off) |
  | R1 tier: retracts of the extra cuts / rapid mm | none | 238 / 8 547 | 197 / 7 729 |
  | thickest bite, R3.175 / R1 (mm) | 4.56 / 2.31 | 3.18 / 1.00 | 3.18 / 1.00 |
  | untouched / truncated (mm2), each tier | 0 / 0 | 0 / 0 | 0 / 0 |

  The option now adds 29 min 13 s to the two tiers (42 min before). What is left on the
  R1 tier: 1 135 plunges (259 s at 240 mm/min) and 197 retracts between small places.
  SEEN ON WANAKA TOO: the R1 tier has `load.vendor_depth.exceeds`, contact height 2.92 mm
  against the 2.00 mm vendor row, the SAME value with the option off, with the area order
  and with the zigzag. The peak sample is in the finish, and the extra cuts do not change
  it. See the open point of the three-tier proof below.
THREE-TIER PROOF, FIRST RELIEF (2026-12-09, rivmap100, R2 > R1 > R0.5, GUI built from
f4e7ee7c9, `plan_multitool_finishing` with default dials and `"suggest"` feeds, Unified Finish
tiers, cell 0.1 mm: the R0.5 tier refuses a coarser cell. Evidence in
`~/.cache/rs_cam_mt/three_tier_riv/`: `sim_off_f4e7ee7c9.json`, `sim_radius_f4e7ee7c9.json`,
`sim_table.py`, `three_tier_radius_sim.png`, `tier2_r05_radius_paths.png`, the project
`rivmap100_three_tier_radius.toml`):

  | | Off | max depth = tip radius |
  |---|---|---|
  | R2: thickest bite / contact height (mm) | 2.39 / 3.93 | 1.99 / 3.81 (vendor row 4.00) |
  | R1: thickest bite / contact height (mm) | 1.18 / 1.82 | 1.00 / 1.82 (vendor row 2.00) |
  | R0.5: thickest bite / contact height (mm) | 1.08 / 1.68 | 0.50 / 1.83 (vendor row 1.00: EXCEEDS) |
  | extra cuts: runs / areas / levels / fed mm | none | R2 831 / 15 / 1 / 1 564; R1 67 / 12 / 1 / 55; R0.5 362 / 21 / 4 / 428 |
  | rapid mm, R2 / R1 / R0.5 | 446 / 606 / 1 280 | 2 853 / 1 223 / 2 415 |
  | untouched / truncated (mm2), each tier | 0 / 0 | 0 / 0 |
  | simulated time of the job | 8 464 s | 9 076 s (+10 min 12 s) |

  AT 6df9289ec (zigzag; `sim_radius_6df9289ec.json`): 9 027 s (+9 min 23 s over Off); the
  bites stay 1.99 / 1.00 / 0.50 mm; untouched and truncated 0; R2 rapid 2 853 -> 2 484 mm.
  The gain is small here: the raster rows of Unified Finish were zigzag before.
  THE R0.5 TIER CUTS AIR FOR 87 % OF ITS TIME (`get_cut_trace`, toolpath 12: 2 739 s total,
  air 2 396 s, removed volume 275 mm3; its extra cuts are 155 s of that). It owns 829 mm2
  and machines 3 930 mm2 (the 2.0 mm overlap band). This is the largest time cost of the
  three-tier job and the overlap-band question (3) decides it.
  THE LAYER RULE HOLDS ON EACH TIER: no tier meets a layer over its tip radius. OPEN, FOR
  THE OPERATOR: the R0.5 tier keeps the critical finding `load.vendor_depth.exceeds` with
  the rule on and off. The contact height is 1.83 mm against the 1.00 mm of the vendor row
  (move 2388, an extra cut: depth 1.83 mm, width 0.54 mm). Cause (lead reading, not yet
  proved by a test): an extra cut is the finish point lifted along Z; on a steep wall a
  lift of `d` moves the cutter surface only `d / tan(slope)` to the side, so the taper flank
  touches a thin layer over the full height of the wall. The loads are low at that sample
  (deflection 10 of 200 um, power 0.01 kW). The layer reading alone does not clear this
  finding. Choices: (i) accept the flank contact where the width of cut is small, and make
  the vendor depth finding read the width too; (ii) clear a steep wall by Z levels or by a
  normal offset before the R0.5 finish. Not decided.
THREE-TIER PROOF, SECOND RELIEF: BLOCKED BY MEMORY (2026-12-09). The plan is made (GUI at
6df9289ec, the review job, setup "3 Front", tools 7 > 4 > the library R0.5, Scallop tiers,
`"suggest"` feeds; job files `~/.cache/rs_cam_mt/three_tier_wanaka/jobs/{off,radius}.toml`,
`run.sh`, logs beside them). The R0.5 tier needs a 0.1 mm cell (tip radius / 5). On the
395 x 460 mm stock the CLI stops at the first simulation after tier 0: "the job needs about
12.85 GiB, but the memory budget is 12.00 GiB" (12.01 GiB with the option off). The machine
had 14 GB available: `/tmp` is RAM and held 14.6 GB of temp files of two other sessions
(`/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-...` 8.0 GB,
`/tmp/claude-1001/s/640759471866` 6.6 GB). NOT RUN with a larger limit: the operator
decides (this machine has crashed from memory).
  - SEEN: the dexel grid cap (16 M cells) changes the requested 0.1 mm cell to 0.1066 mm,
    which is coarser than the 0.1 mm that the R0.5 tier needs; the cell check reads the
    stored 0.1 mm and passes. Not analysed.
  - PARITY: at a stored 0.2 mm cell the CLI refuses the job with the text of the GUI and
    MCP ("coarser than the 0.1 mm the rest this project machines needs").
OVERLAP BAND, IN WORK: agent `seam-step` writes an ignored instrument: for each band (0,
0.25, 0.5, 1.0, 2.0 mm) the machined area and the height step at the seam (the residual of
the coarser tool on the outer boundary of the fine territory), on both reliefs. Report
`~/.cache/rs_cam_mt/seam_step_report.md`. No product change, no default change.
THREE-TIER PROOF ON WANAKA: MEASURED 2026-12-09 (R3.175 > R1 > R0.5, Scallop per tier,
Suggest feeds, cell 0.1 mm asked, 0.1066 mm used (the 16 M cell cap); CLI built from
6df9289ec; `--memory-limit 16GiB` under an 18 GB cap; peak memory 17.2 GB; 10 to 11.5 min per
run; evidence `~/.cache/rs_cam_mt/three_tier_wanaka/` (`run2.log`, `project/{radius,off}/`,
`time_{radius,off}.log`)). Times at the a500 profile, per tool file:
  | tier (tool)   | Off: time, thickest bite | max depth = tip radius: time, thickest bite |
  | R3.175 (T7)   | 68 min 26 s, 4.38 mm     | 89 min 10 s (+20 min 44 s), 3.18 mm         |
  | R1 (T5)       | 124 min 10 s, 2.13 mm    | 137 min 46 s (+13 min 36 s), 1.00 mm        |
  | R0.5 (T43)    | 59 min 44 s, 1.30 mm     | 68 min 15 s (+8 min 31 s), 0.51 mm          |
  The option adds 42 min 51 s to 252 min 20 s (17 %). Untouched and truncated material: 0 / 0
  on each tier, in both runs. No failed step, no collision. The 0.51 mm of the R0.5 tier is
  the rule plus the between-sample gap (`between_sample_gap_mm`), not a break of the rule.
  The vendor depth finding stays critical on R1 (2.94 mm against 2.00) and R0.5 (2.74 mm
  against 1.00): the DEFERRED point. Each run logs one caught panic of `cavalier_contours`
  in the offset cascade of toolpath index 22 ("treating it as a ring that collapsed to a
  point"); it is in both runs and is not from the option. The engagement of the two fine
  tiers is NOT MEASURED at this cell (70 % and 83 % of the samples read zero engagement).
  This job is not the two-tier job of the zigzag table above; do not compare the tier times
  across the two tables.
OPERATOR RULING 2026-12-09, second ("soudns like its worth looking at 4, the links. the vendor
row stuff we can leave for another session. you can free ram if you want! overlap band. thats
just tuning in-the-app right? im more focused on the code right now. happy for default to be
based on tool size or simmilar to make that a smaller overlap"):
  - LINKS OF THE EXTRA CUTS: GO (speed work, now in scope). IN WORK: agent `extra-cut-order`,
    task 4: (c) the hop cap of the extra cuts comes from the hookup of the op's own finish
    links, and the kinematics test decides link or retract; (d) the links read the live stock
    of the op if `LinkStockRead::LiveChain` is valid there; (e) the link report goes to the
    log. Design first; report `~/.cache/rs_cam_mt/extra_cut_links_report.md`.
  - VENDOR DEPTH FINDING ON THE FINE TIERS: DEFERRED to another session (the open point of
    the three-tier proof above holds the numbers and the two choices).
  - RAM: the old evidence moved from `/tmp` to `~/.cache/rs_cam_mt/scratch_ce846d39_mt`;
    one rebuildable cargo cache of another project's session removed
    (`/tmp/claude-1001/s/640759471866/scratchpad/target-host`, 4.9 GB). 25 GB available after.
  - OVERLAP BAND: the operator accepts a DEFAULT from the tool size that makes the band
    smaller. Lead plan: read the seam instrument on both reliefs, then propose the rule (first
    candidate: the tip radius of the finer tool), with a sentry, through the one planner door.
STATE AFTER THE RESTART OF 2026-12-09 09:54 (a clean reboot; the operator freed the disk and
RAM the same morning): the agents `extra-cut-order` and `seam-step` are gone, and the RAM
scratchpad of the lead is empty. Their edits are in the working tree, NOT committed:
  - task 4, links (`session/compute/max_depth.rs`, `compute/catalog.rs`, `catalog/tests.rs`,
    `compute/operation_configs.rs`, `compute/execute/{curve_engrave,finish_3d,finish_raster}.rs`,
    `session/CLAUDE.md`, the two `*_g_maxdepth` test files with S-HOP and S-LIVE). The old
    agent stopped inside an injection proof: `max_depth.rs` held `true ||` in the argument
    of `extra_cut_link_read`. The new agent `links-finish` removes it first, then runs the
    sentries, the injection proofs, the relief instrument and clippy. Its notes:
    `~/.cache/rs_cam_mt/task4/progress.md`; report `~/.cache/rs_cam_mt/extra_cut_links_report.md`.
  - the seam instrument (`maps/tier_map.rs` `formed_surfaces`, `session/multitool.rs`
    `preview_formed_surfaces`, `tests/tier_band_overlap_g_overlapfill.rs` the ignored
    `seam_step_per_band_f2`). It ran green twice; its gates (fmt, clippy) are NOT yet
    confirmed. The tables of run 1: `~/.cache/rs_cam_mt/seam_step/run1_tables.md`.
SEAM STEP PER BAND, FIRST READING (cell 0.4 mm; the step is `formed[coarser] - formed[fine]`
on the seam cells; share of seam cells over the 0.05 mm tolerance / machined area over owned):
  | fine tier, relief       | band 0        | tip radius    | tip diameter  | 2.0 mm (today) |
  | R0.5, rivmap100         | 100 % / 1.00x | 16.7 % / 1.82x | 14.3 % / 2.84x | 13.9 % / 4.74x |
  | R0.5, wanaka three-tier | 100 % / 1.00x | 2.4 % / 1.55x  | 6.0 % / 2.19x  | 10.8 % / 3.41x |
  | R1, rivmap100           | 83 % / 1.00x  | 19.5 % / 2.33x | 18.7 % / 3.21x | = diameter     |
  | R1, wanaka three-tier   | 84.5 % / 1.00x | 17.1 % / 1.30x | 10.1 % / 1.46x | = diameter     |
  A band is necessary. Most of the gain comes in the first tip radius. For R1 on wanaka the
  p95 of the step is 0.770 mm at 1.0 mm and 0.095 mm at 2.0 mm, so R1 keeps 2.0 mm.
  LEAD PROPOSAL (not yet built, not yet a default): per fine tier, band = min(2.0 mm, the tip
  diameter of the tier's tool). 2.0 mm is the present default (`DEFAULT_OVERLAP_MM`), so no
  tier gets a larger band than today; R0.5 gets 1.0 mm (40 % less machined area on rivmap100,
  36 % less on wanaka, the seam equal or better). A stated `overlap_mm` stays one value for
  every tier. The resolution goes in core behind the one planner command, so the GUI, MCP
  and CLI agree by construction. Limit of the evidence: the 0.4 mm cell (a 0.5 mm band is
  about one cell); a simulation of both reliefs at the new default must confirm it.
LINKS OF THE EXTRA CUTS: DONE AND MEASURED 2026-12-09 (commit 7e63ac24a; agents
`extra-cut-order` then `links-finish`; report `~/.cache/rs_cam_mt/extra_cut_links_report.md`).
  - The cap of the extra-cut links = max(the op's own link dial, the area join);
    `OperationConfig::link_hookup_mm` is THE read of the dial. With no obstacle the links read
    the live stock of their chain. Sentries S-HOP and S-LIVE, each with an injection proof.
  - Wanaka three-tier job, max depth = tip radius, a500 (CLI from the tree of 7e63ac24a,
    `~/.cache/rs_cam_mt/bin/rs_cam_cli_1b11d28b7_task4`; `three_tier_wanaka/project/radius_t4/`):
    | tier (tool) | Off          | before the link work | after the link work | retract links |
    | R3.175 (T7) | 68 min 26 s  | 89 min 10 s          | 87 min 56 s         | 204 (dial 3 mm: the cap stays the join 6.35) |
    | R1 (T5)     | 124 min 10 s | 137 min 46 s         | 134 min 07 s        | 14 (dial 40 mm)  |
    | R0.5 (T43)  | 59 min 44 s  | 68 min 15 s          | 67 min 16 s         | 10 (dial 40 mm)  |
    The option now adds 36 min 59 s (42 min 51 s before). Bites 3.18 / 1.00 / 0.51 mm;
    untouched and truncated 0 / 0; no collision. Peak memory 17.0 GB (17.2 before); the link
    steps take 23.6 s, 12.8 s and 3.9 s of a 15 min run.
  - LEAD DECISION: the live read stays. It is the true stock, it is safe, memory does not
    move, and on the coarse tier (cap unchanged) it alone takes the plunges from 1 543 to
    1 021 and the vertical lifts from 1 356 to 528.
  - WHAT THE REMAINING +37 min IS (time at the emitted feeds, extra moves only):
    | tier   | extra cut (lateral)  | plunges             | lifts |
    | R3.175 | 22 242 mm, 648 s     | 1 021, 995 mm, 78 s | 21 s  |
    | R1     | 6 986 mm, 229 s      | 1 269, 775 mm, 194 s | 37 s |
    | R0.5   | 2 161 mm, 143 s      | 659, 539 mm, 215 s  | 33 s  |
    On the coarse tier the cost is the extra CUT itself, not the links. On the fine tiers the
    link landings are the largest part: each is about 0.6 to 0.8 mm at the plunge feed
    (240 and 150 mm/min).
  - NEXT LEVERS (not started; each needs the operator, because each changes a rule):
    (1) The extra cuts repeat at the stepover of the finish. A run one stepover `s` beside a
    cut run finds a layer of only `d + s^2 / (2 R)` (0.04 mm for s 0.5, R 3.175). With a
    stated tolerance on `d` the plan could take each n-th run. This is the lever for the
    22 m of extra cut on the coarse tier. (2) A link landing onto ground that the chain
    cleared still plunges on a production cell, because the stock read errs high by up to
    half a cell diagonal against the 0.15 mm skim (`FLUSH_EPS_MM`); the report has the bound
    per cell. (3) The area join reads `Tool::diameter`, the 6 mm shaft of a tapered ball,
    not the cutting width at the depth of the cut (seen as `area_join_mm=6.0` on R1 and R0.5).
SEAM INSTRUMENT: committed as 56d495ab1 (test door behind `test-support`; no product change).
OPERATOR 2026-12-09 12:10: pause large jobs after the wanaka run; the machine is needed for
other work. No build, test run, CLI job or GUI job until the operator says so. The overlap
default (the proposal above) is NOT started for that reason.
MACHINE HAZARD FOUND 2026-12-09: the operator's global hook `~/.claude/hooks/pre-compact.sh`
(lines 55 to 63) runs a bare `cargo test --no-run` at each context compaction in a Rust
project. In this repo that is a workspace-wide build outside the cargo lane (91 `rustc`
processes seen; free memory fell 7 GB in one minute; the disk loses space at each run). The
lead stopped that one process with SIGTERM and told the operator. RESOLVED 2026-12-09: the
operator said to remove the hook; its entry in `~/.claude/settings.json` and the script are gone
(backup `~/.claude/settings.json.bak_2026-12-09`).
NEXT: (1) the links of the extra cuts (task 4, in work). (2) The three-tier proof job on wanaka (R3.175 > R1 >
R0.5; rivmap100 is done at f4e7ee7c9, measure it again at 6df9289ec); measure phase 0b again on the fixed simulation. (3) The
seam at a smaller overlap band, on both reliefs. (4) Speed work in this order: the lifted
link for a hop over the cap (c), the entry of an extra cut (d).
COMMITTED (972af2092, operator's yes 2026-12-08): `tests/engagement_denominator_m3.rs`, the
restated censoring fixture (the R1 tapered ball between two rims of a 0.10 mm skim); green.
- Trial DONE (agent `phase-a-layer`, 2026-12-08; nothing committed). Result:
  - TRIAGE HALF (the three bite rules of `stock/sim_triage.rs` read `axial_layer_mm`):
    `a_link_through_stock_is_flagged_g_linkplough` is green (5/5); no other sentry and no FM1
    value moves. The layer is the old per-cell depth within 5.3 % (`old <= layer <= old /
    0.95`; equal except on edge cells with coverage 0.95 to 1). The edits are in the working
    tree (`stock/sim_triage.rs`, one fixture line in `..._g_overcutref.rs`), marked TRIAL.
    COMMITTED 6446397a0 (operator: "you can commit", 2026-12-08).
  - DENOMINATOR HALF (the radial denominator reads the layer): `engagement_denominator_m3`
    goes green (with its precondition on `axial_layer_mm`), BUT FM1 moves AWAY from its golden:
    61 values differ against 59 at HEAD, 0 return, 12 move further (tapered Scallop softwood
    power 0.0913 blessed / 0.0863 HEAD / 0.1576 kW trial), and the four `with_metrics` hashes
    of `the_six_cell_loops` move. Cause: power, force and deflection still read the contact
    height as their depth, so a large depth meets a width read at a small depth. The lead
    REVERTED this half in the tree. It is not a fix by itself.
  - RULED (lead, 2026-12-08; the operator left it to the lead: "if you think it's an
    improvement, run it ... could spiral ... I want shared code as much as possible"): the
    load models (power, force, deflection, chip, the feed modulator) and the radial
    denominator KEEP the contact height. No second trial. Reason: the per-cell bite depends
    on the stamp length for a ball or a cone (0.36 of the stock thickness on the R1 finish
    with 0.18 mm moves), so a load from it depends on the simulation resolution; the switch
    would only move numbers back to an old golden. One stamp kernel gives both readings; a
    consumer takes "depth" (contact height: limits and load) or "bite" (per cell: only the
    self-relative triage rules, through `sim_triage::bite_mm`). No code path is double.
    A sound later improvement (feeds stream, not started): take the load from the removed
    cross-section (volume per path length), which has no stamp length in it.
  - CONSEQUENCE: FM1 stays 59 values off its golden by G-VDEPTH. The re-bless is the
    operator's call (attribution: `fm1_attribution/ATTRIBUTION.md`). The lead recommends the
    re-bless, because the cause is known and accepted.
  - `engagement_denominator_m3`: agent `phase-a-layer` restates the fixture of the censoring
    claim under the contact-height denominator (test only, red-on-injection proof).
  - Patch and report (scratch, may be lost at a reboot): `<scratchpad>/trial_bite.patch`,
    `trial_bite_report.md`. One FM1 run takes 84 s.
NEXT: B2b, the wiring (the stage in `run_stages`, the `DressupConfig` field, the capability
flag, Auto, the links, the C1 provenance, the surface sentries), then phase C and D.

**Phase A DONE (5594fccad, 2026-12-08):** the reading `axial_layer_mm` beside the contact
height in the simulation samples (kernels `dexel_stock/stamping.rs`, `swept.rs`), sentry
`a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer`; no gate reads it. See the
correction above for its limit. Gates: format, the new sentry, G-VDEPTH, G-FINISHDEPTH, the
core lib tests (2919 pass; `the_envelope_meets_its_time_budget` fails only under load and
passes alone), workspace clippy.

**FOUND RED ON MASTER (2026-12-08), not from phase A:**
- `material_per_segment_s1:300` and `memory_budget_core_b1_b2_b3:44`: a dexel cell is 29
  bytes, the pins say 28 (G-LIVELINK 226db817b added the `machined` byte). The sample pin at
  `:302` is 280 against 288 now. The operator approved the three pin changes (2026-12-08).
- `engagement_denominator_m3:438` ("measured axial DOC 1.05 is not the 0.1 mm skim") and
  `a_link_through_stock_is_flagged_g_linkplough:413` (pass bar 6.76 mm over the 5.70 mm link
  peak): both read the depth that G-VDEPTH (73b6142d8) changed to the contact height. Not
  changed yet. Examined (read only, 2026-12-08): G-VDEPTH changed the input of more than the
  depth gate. (1) The radial fraction denominator in `StampPartial::finish`
  (`cutter.engagement_radius_mm(engaged_depth_mm)`) was defined by M3 on the per-cell
  penetration (a 0.10 mm skim gives 0.87 mm); it now gets the contact height (1.05 mm).
  (2) The three "bite" rules of `stock/sim_triage.rs` (standing material, entry load, link
  cut) read `axial_engagement_mm` as what a pass removes; their bars (3 x the own median
  bite) now come from contact heights, so the link rule is silent where its control expects
  it to fire. PROPOSAL for the operator: give these consumers the per-cell reading back
  (`axial_layer_mm` / `StampPartial::layer_mm`, which is the reading they were calibrated
  on); the vendor depth gate keeps the contact height. First a trial by one implementer:
  the two sentries, then the FM1 diff (FM1 moved with G-VDEPTH and was not re-blessed; the
  trial shows if it moves back). This makes a gate read the new field, so it needs the
  operator's yes.
- DONE (62773ce71): the three size pins (cell 29, sample 288), approved by the operator.
- Lesson: the focused gates of this campaign did not run these four. Run the folder sentries
  of `stock/` and `dexel_stock/` after a change to the simulation readings.

Problem: a finishing op (scallop, iso-scallop) has no depth steps; every pass cuts to the
final surface. Where the incoming stock is thick, a finish pass becomes a side cut at full
depth. Rest-first keeps the final iso-scallop path clean (constant engagement, the path the
operator reviewed).

Shape: a separate op, derived from a finishing op, placed directly before it, with the SAME
tool (no tool change). It regenerates when the finish or the upstream stock changes (like the
planner tiers).

1. Thickness map: the incoming simulated stock minus the finish surface (reuse the rest
   detector, `finish/rest_detector.rs` / `surface/rest_field.rs`; do not build a second one).
2. Level step d: derived from the finish tool's vendor depth row (no typed number).
3. Levels k = K .. 1, deepest first: the finish pattern with `stock_to_leave = k·d`, clipped
   to the cells thicker than k·d (a boundary source like `PlannedTierRegions`). Links through
   the shared kernel.
4. Then the normal finish, unchanged.

Alternatives considered: a separate prep op with a larger tool (faster on much stock, but a
tool choice and a tool change; a 6 mm cannot reach the narrow valley floors); "max depth,
then a rest pass" (same result, but needs an in-op re-simulation).

Open questions for the operator: the switch name and default; whether levels use the finish
pattern or an adaptive pattern in the clipped regions.

Operator goal (2026-12-07): "the final finish happens on a well-prepared surface, without
millions of links". The preparation and the link programme belong together: the prep cuts
small, scattered patches, so it MUST be linked through the shared kernel from the start
(G-LIVELINK: 0.5 mm lift over machined ground, taut string, recorded links kept by merge,
arc fit and clip). The final finish then meets a uniform skin and runs as long, continuous
iso-scallop rings.

Acceptance tests (measure on the review job, before and after; draw every result):

1. The final finish: the new finish-depth check is clean (no Critical row), its worst depth
   is about the skin (the prep's leave), and its width stays near the nominal stepover
   (no samples near full width).
2. The final finish: its retract count and its link count are not higher than the finish on
   the unprepared stock, and its path is not fragmented (count the fed runs).
3. The prep: retracts per patch, link time share, and its time at a500.
4. The simulated stock after the prep: no cell thicker than the skin plus one level step on
   the R1 territory (picture: thickness map before and after).
5. Collisions 0; surface quality (`quality.py`) not worse than without the prep.

State after step 0 (2026-12-08, P1.4): tests 2 and 5 pass in every prototype. Test 4 passes for
prep A when it is read as "the layer that the final finish removes" (the stock before the
finish minus the stock after it); the thickness over the R1-reachable surface is not a good
measure, because some rim cells stay thick with and without the finish. Test 1 cannot pass as
written: the depth check reads the contact height, which the finished valley walls set. Test 3
separates the forms: the air-cut filter (prep A) is slow and lifts 1 489 times; levels on
regions are fast but the generic rest regions are not complete.

## 6. How to reproduce

S = `~/.cache/rs_cam_mt/scratch_ce846d39_mt` (moved on 2026-12-09 from the RAM scratchpad
`/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad/mt`; 1 283 files)
(the scratchpad can be wiped by a reboot; rebuild what you need).

- Build: `scripts/cargo_lane.sh build --release -p rs_cam_cli`; copy the binary out of
  `target/` before you run it (another agent's build replaces `target/release/rs_cam_cli`).
- Variants on one shared prefix (base and variant differ only in the tail of the setup):
  `rs_cam_cli variants --base <base.toml> --setup "3 Front" --keep-through <last prefix op id>
  --variant name=file.toml --output-dir <dir> --jobs 1 --emit-gcode --deviations --summary
  --memory-limit 16GiB`. Run it in the background, under `flock $S/variants.lock`. With the
  review job as the base, use `--keep-through 19`. `--jobs 3` once ran out of memory.
- Scripts in this folder: `mkvariant.py` (variant files), `score.py <variant dir>` (time per
  tool file; the last column is the a500 profile), `quality.py <variant dirs>` (share over
  0.05/0.1/0.2 mm of the R1-reachable surface; its cache `ref_cache.npz` is for the 0.2 mm
  grid only), `draw_paths.py <gap.npy> <png> x0,x1,y0,y1 label=file.nc ...`, `census.py`.
- a500 profile: `a500_cfg/rs_cam/machines/scylla_a500_j01.toml` in this folder (in the repo since
  2026-12-07). `make_a500_profile.py` rebuilds it from the saved profile and checks the parsed
  array (a single-line regex once missed the multi-line array and voided every a500 column for
  a day). `score.py` reads it. Time a file with
  `XDG_CONFIG_HOME=planning/multitool_2026-11-26/a500_cfg rs_cam_cli nc-time --machine scylla_a500_j01 <file.nc>`.
- `reach_gap.npy` (stock the big ball cannot reach): from `census.py`.
- Cut samples of one op: run `rs_cam_cli project <file> --setup "3 Front" --summary
  --sim-artifact`; the artifact is about 2.7 GB of JSON. `sim_samples.py <simulation.json>
  <out.npz> [op ids]` streams it. `run_prep_proto.sh` makes `simulation.json` a FIFO, so the
  file never touches the disk. In a sample, `cutting` marks a fed move; a sample removes
  material when its depth is above zero. The sample x, y are in the setup frame; the
  deviation grid of the front setup is mirrored in y (`prep_measure.to_grid` finds the mirror).
- Finish preparation prototype (P1.4 step 0), heavy output in `R = ~/.cache/rs_cam_mt/prep`:
  `make_prep_proto.py R/jobs` (the jobs and their `_pre` twins), `run_prep_proto.sh <cli> R`
  (variants, then the sample runs; stop the GUI first), `prep_measure.py R`, `prep_draw.py R`,
  `prep_report.py build R prep_proto` and `prep_report.py check prep_proto`. The prep C and
  prep D variants ran as a second `variants` call into `R/variants2`.

## 7. Traps and lessons (each one cost time in this campaign)

- Look at pictures every round: paths over the reach map, the simulated stock in the GUI.
  Two defects in this campaign showed only in a picture (the uncut centre, empty rings).
- Read `untouched_material_mm2` / `truncated_core_mm2` in every summary. 4 914 mm² sat in
  the report for a night unread.
- Measure the planner's REAL output, at its own dials (cell 0.4, tol 0.05, overlap 2.0).
  Two retract defects showed only there.
- Time and surface quality hid the uncut centre: the R1 cleaned it up. Also check the
  worst cut of each op (depth and width), not only the totals.
- A GUI or CLI binary built during another agent's edits holds those edits. Check
  `git status` before a build you will measure with.
- The GUI exits when a build replaces its binary; the saved project survives.
- MCP clients cache tool schemas: a changed tool description shows only after a reconnect.
- `cp` is aliased to `cp -i`: use `\cp -f`. zsh does not word-split `$VAR`.
- No cargo job while the GUI generates or simulates a large job. On 2026-12-08 00:36
  `systemd-oomd` killed the tmux scope (session, agent, GUI) on memory pressure: the GUI
  generated the prep A job (11.7 GB) and an agent started one `cargo build -p rs_cam_cli`.
  `/tmp` is a tmpfs that holds about 17 GB of RAM, and other sessions build too. Put the jobs
  in sequence. An agent that works during a GUI run writes code only; the lead runs the gates.
- A second checkout that shares `target/` gives wrong binaries in BOTH directions
  (2026-12-08). Cargo gives a workspace crate one artefact hash in each checkout and reads
  "fresh" from file times. A binary that one checkout builds after the last edit in the
  other checkout reads as fresh there. Confirmed: a test in the shared tree ran a binary
  from the clean checkout and did not see its own edit. Rules: (1) no other cargo job in
  the shared tree while a second checkout builds; (2) after the last build of the second
  checkout, remove it and `touch` the root file of each workspace crate in the shared tree;
  (3) or give the second checkout its own target directory on the real disk (not `/tmp`),
  still through the lane.
- Three builders on one tree fill the disk in hours (37 GB free to 208 MB in two hours,
  2026-12-08). `cargo sweep --time 1` finds nothing when the bloat is from the same day;
  `cargo sweep --maxsize 165GB` (dry run first) removes the oldest artefacts. Put a `df`
  line in each gate script.
- Run the WHOLE crate once before a commit (`cargo test -p rs_cam_viz --no-fail-fast`).
  The named sentries of a phase passed while two scan tests of the crate were red from it
  (the text cap, and a second `fn label` that a scan read in place of the tab labels).
