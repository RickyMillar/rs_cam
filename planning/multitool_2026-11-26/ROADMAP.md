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
- Pencil R0.5 rest finish: dropped for now (no visible gain; see FINDINGS night 2).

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

## 6. How to reproduce

S = `/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad/mt`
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
  --sim-artifact`; the artifact is about 2.7 GB of JSON; stream it (see the parser used on
  2026-12-07 in this session: regex over the `samples` array).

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
