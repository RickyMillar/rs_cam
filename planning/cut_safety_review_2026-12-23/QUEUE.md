# Repair queue of the search for cutting errors

One implementer at a time. The lead reviews, repeats and commits each stage. Operator, 2026-12-23: improve the tool only,
no tuning of a project.

| # | Repair | Design | State |
|---|---|---|---|
| 1 | B-1: a Profile cuts every ring | `refute_B.md` 1 | done, fb7e666e9 |
| 2 | A dropped offset loop ends a pocket (since da4ed5efd) | `fix_ringdrop_report.md` | done, 964bf6919 |
| 3 | B-2: an SVG imports with +Y up, everywhere | `fix_B2_svg_report.md`, ruling below | done, 9ae09188f |
| 3b | Feed smoothing measures an arc by its chord, so an almost full circle runs at the feed of the plunge before it (541 in place of 1500 mm/min over 107 mm) | `dressup/feedopt.rs`, `move_distance`; the owner of the length is `machine::kinematics::move_length` | done with 3c |
| 3c | The feed optimisation reads the load only at the END of a move. A 182 mm full slot that ends in an open hole runs at 4000 mm/min, stated 1500 (the lead repeated it with a straight line, on the program before 3b) | read along the path, stamp along the path; same commit as 3b | done, the commit with G-FEEDPATH; report `fix_3b_arc_feed_report.md` |
| 3d | The slope of a helix turn comes from its chord, so a full turn counts as a straight plunge and a Bore turn runs at the plunge feed: slow, not unsafe | `feeds/entry_rule.rs`, `dressup/feed_modulation.rs`, `compute/feasibility.rs` | after 3c, saves machine time |
| 3e | The feed optimisation runs BEFORE the boundary clip, so it counts rows as cut that the clip removes (rivmap100 Face 5, one row at 2333, chip law 2202) | a feed is written after the last stage that changes a move: `JobPhases::run_stages`, before the entry feed rule | done with 3f (G-FEEDCLIP) |
| 3f | The feed optimisation lifts the op feed, but the op feed holds the lift for the stepover already (P23d, operator ruling 2026-11-10), so a light cut gets the lift two times. Keeps `a_pocket_feeds_its_slot_first_ring_unlifted_p23d` red until it is in | feed = max(op feed, unlifted feed x lift of the wood) | done with 3e (G-FEEDLIFT) |
| 3g | The first line of a Zigzag raster is a full slot at the op feed: at a stepover of 0.1 D the chip is 1.67 times the top of the band. A Pocket feeds its first ring at the unlifted feed (P23d); Zigzag has no such rule. Older than this work | the same owner, `UnliftedFeed`, for the first line of a Zigzag | done, the commit with G-ZIGZAGSLOT; report `fix_4b_3g_feeds_report.md` |
| 3h | The first ring round an island of a contour Pocket is a full slot at the op feed: 19.7 mm for each level in the test job at 0.1 D and at 0.25 D (`fix-feeds`, measured on the emitted program with the default dressups; an open item of P23d). The first outer ring keeps its cap after the reorder | read the width from the final order, as 3g does (`FeedByWidth`); measure the added seconds first | ready |
| 3i | A raster on remaining stock: its slot lines keep the op feed (3g reads fresh stock only). The declaration of the raster slot must know the stock source; then Suggest can print the slot feed. Today the row "first slot, chip max" stays red at small stepovers, also where 3g caps the line: too strict, not unsafe | `OperationConfig::cuts` has no stock source; the trial of `fix-feeds` gave a deeper proposal and new advisories (list C in `fix_4b_3g_feeds_report.md`) | ready |
| 3j | Speed: where the machine ceiling (4000 mm/min) already holds the op feed, the slot feed is lower than necessary. Example D22 at 0.1 D: 0.15 mm chip in the slot, the source prints 0.2025 mm. The contour Pocket has the same | `UnliftedFeed::of_op` divides the held feed by the lift | after 3g, saves time |
| 3k | Speed: the helix entry repeats the same turn when the model holds the tool higher: `emit_helix` stops only at the target Z or at four times the planned steps (`dressup/entry_descent.rs:1234`) | `design_3k_helix_repeat.md`; the lead read the loop and agrees with the proof. Machine clock: rivmap100 -147 s, back rough 3.4 -62 s, 4.125 -96 s | done 2026-12-25, `fix_3k_report.md`. Only whole equal turns go away: the first equal step moves the plan of Geodesic Adaptive (up to 25 mm3 of wood more and less). Measured: rivmap100 -173 s, back rough 3.4 -64 s, 4.125 -95 s, front rough 0. The lead replayed the programs with his own code: same stock in the back rough, 0.03 mm3 more at walls in rivmap100 |
| 3l | Speed: the start angle of the spiral after a held helix is arbitrary (it comes from the bound of the loop). Another angle saves up to one turn for each entry, about 12 s in rivmap100 | it moves the plan, so it needs its own proof on the stock (`fix_3k_report.md` section 8) | open, low |
| 3m | A helix whose spiral the model also holds ends with a straight fall at the centre (2.3 and 2.6 mm in the test fixture, 0.002 mm at most in the three real programs) | first find a real program that has it, then look at a bit with a core | open, low |
| 4 | C-8: no rapid enters the space below the stock bottom, except where the same op cut before with the full tool. Five places wrote such a rapid | `brief_4_board.md`, `fix_4_board_report.md` | done, the commit with G-BOARDRAPID |
| 4b | A cut in the board beside the block runs at 3000 in place of 1000 mm/min when the feed optimisation is on: the board is not in the stock grid, so the optimiser reads air | `fix_4_board_report.md`, open point 1; owner `session/compute/feed_opt.rs`, the same law as row 4 (unknown space is not air) | done, the commit with G-BOARDFEED; report `fix_4b_3g_feeds_report.md` |
| 4c | An op on remaining stock gives no proof for its own cut below the bottom, because its grid ends at the block. It feeds down again: 19.7 s over 24 jobs, 0.26 to 1.15 s for each | `fix_4_board_report.md`, open point 2 | small; do it if a deeper grid costs no memory |
| 5 | 3D Rough: one pass per layer (D-2, D-4, D-6, descent wedge) | `design_one_pass.md`, section A4 and A5 at the end | S0 done (`8b5b613c1`, `aeafa5068`). Lead ruling 2026-12-24: the landing of S1 to S5 is refused. It costs 90 to 425 s in three board jobs (estimate), and S1 does not remove the wide cuts of the back rough. **S3-small on HEAD** replaces it, after 3k: it cuts each wide place before the next level. Estimate for the back rough at 4.125: about 2268 s, 2333 s today. The patches stay in `~/.cache/rs_cam_lead_scratch_2026-12/repair5/` |
| 5b | `axial_engagement_mm` of the simulation reads 8.98 mm where no point loses more than 3.00 mm (the P43 fixture, `axial_layer_mm` also says 3.00): its top and its low can come from different cells. Find which gates read it: a gate can then warn of a depth that is not there | `fix_5_s0_s1_report.md`, difference 1; the tests `_p43`, `_p44`, `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4` | measure after S1 |
| 5c | Two more replays stamp a full toolpath with the public stamp, which ends the replay record: the live-stock links (`dressup/mod.rs:462`) and the feed optimisation (`dressup/feedopt.rs:386`; also `project_curve_chaining.rs:525`). A thin strip can then read as cut: a link or a high feed can go through it. From the code, not measured | use the stamp of S1 that keeps the record; measure a link and a feed over a strip first | after S1, safety |
| 5d | The rapid check of the simulation gives a false hit where a wall touches the cell of the tool rim but not the tool: wall at 3.010 mm, tool radius 3.000 mm (`clip_4adaptive3d_helix_-17.0_center`, and the wanaka short copy at 3.3 and 3.2) | the exact footprint for the high channel of the cutter check, P4 in `fix_5_s0_s1_report.md` | after 5; removes a false warning only |
| 5e | A 3D Rough deeper than the stick-out puts the collet nut in wood: 12 rapids up to 3.50 mm in `clip_4adaptive3d_helix_-9.3_center` on `afaf2d163`, and also fed moves | first: does each contact give a line in the G-code header? (asked) | open; a missing line is a safety fault |
| 5f | Thin strips of full height that one move cuts: up to 1.43 mm wide and 24 mm deep in `9.3_center` on HEAD, about 34 mm2 of section where a normal cut has 4 mm2. S3-small does not find a strip narrower than 2.8 cells for sure | cause: the planner stock blends a partly covered cell; S1 shows them, at a cost in time | open, after S3-small; first measure the load on the tool |
| 6a | K6 is not kept: a `warn(..)` finding reaches the G-code header only when its id has its own `Gate` arm (85 ids warn, 17 gates). One general gate walks the current findings of each emitted op; an id that a gate raises already is not repeated. Covers B-7, `geom.profile_loop_split`, `geom.standing_material`, `geom.offset_library_failure`, C-6 | `brief_6a_header.md` | done, the commit with G-HEADERWARN; report `fix_6a_header_report.md` |
| 6a-2 | The walk of 6a makes the diagnosis of each op, and `verdict_findings` makes it again: 137 ms for one edit on rivmap100, 60 ms before 6a. A dragged value walks in each frame | the profile: 97 % is `SafeEnvelope::for_cut`, 12 calls before 6a and 16 after. One memo of the envelope replaces `UnmodulatedRowMemo`; the key is the text of `EnvelopeInput` | done, the commit with G-ENVMEMO: 345 to 48 ms with a held simulation; report `fix_6a2_envelope_memo_report.md` |
| 6b | B-1 rest: a hand tab goes on the nearest ring | `fix_B1_report.md` | ready |
| 6a-3 | On an edit that keeps the simulation, the GUI also waits for `simulation_triage_with_report`: 540 to 750 ms on rivmap100 (profile of 6a-2) | profile first; read the envelope memo of 6a-2 | after 6a-2, app speed only |
| 6c | A holder strike that only the mesh sweep of the caller finds (GUI, CLI, no fresh simulation) is in the GUI verdict and not in the header: the result belongs to the caller, not to the session | give the holder checks to the export door; evidence in `fix_6a_header_report.md` | ready |
| 6d | Five warnings that only the simulation triage makes never reach the header: `project.link_cuts_stock`, `project.entry_load`, `project.rough_leaves_islands`, `project.crosses_standing_material`, `project.plunge_class_load`. A broken tool or a wrong part can result with no header line | the export walk reads the triage of a fresh simulation too; no new simulation; speed as 6a-2 | after 6a-2 |
| 6e | The machining boundary drops a drill hole with no message. The lead repeated it: with a stock boundary of -24 mm the program drills 0 of 2 holes, the summary says "2 of 2 holes", and no warning comes | `lead_check_6e.py`; `drill_op()` filters by the boundary as it does by the obstacles, and a finding names each lost hole | done, the commit with G-BOUNDARYHOLE; report `fix_6e_boundary_holes_report.md` |
| 6f | A Bore on the edge of the machining boundary is cut in part with no message: the clip keeps an arc only when both ends are inside, so the program ramps down a part of the circle and leaves the rest. An arc with both ends inside and its middle outside stays whole (from the code, not repeated) | `geometry/boundary.rs`; first a finding, then decide with A-7 (boundary as clip or as area) | ready, not urgent |
| 7 | A-1, A-3, A-8/A-9: helix containment, a far region, dogbone only at a wall corner | `refute_A.md` 1-3 | ready |
| 8 | A-2, A-4, A-5: the first row, the last strip, the remainder of the ring cascade | `refute_A.md` 4-6 | ready |
| 9 | C-3, C-1, C-2, C-6/C-9: pins, table datum, run book text, reports near a clamp | `refute_C.md` ; also: `geom.depth_beyond_stock` comes for an op that cuts nothing; a Bore with no stock over it gives only a log line | ready |
| 10 | E-7 (a lead that cuts the rim), then E-1, E-2, E-3: `surface/chord_refine.rs` owns each straight move between two surface points; then E-5, E-4, E-8 | `refute_E.md`; the lead repeated it, `lead_check_E.py` | ready |
| 11 | B-4, B-5, B-6, A-6, C-5, C-7: V-bit fit and small warnings | `refute_*.md` | ready |

| 12 | Core tests, the sure rows of `green_gate_2026-12-23/triage.md` (cause and commit named) | `triage.md` group 4, G2-C, G3-F | ready, a short stage between two repairs |
| 13 | Core tests, the rows that wait for repair 2 or 5 | `triage.md` G1-A, G2, G3 | after 2 and 5 |
| 14 | Scallop spacing: the smallest step of a region comes from ONE slope sample in a map cell. A move of 0.00001 mm can change the cell, the step (0.3551 to 0.3501 mm) and the ring count (200 to 201). A rule with no such edge can save machine time | `fix_ringdrop_report.md`, "Machine time" | needs a design; measure time and scallop height |
| 15 | Feeds review F1 and F3: a plain bit takes the chip of another bit type. Profile, birch ply, 6 mm: 0.333 mm per tooth, Onsrud prints 0.152-0.203 for the plain spiral 52-200. 2D Adaptive, 18 mm oak: 0.333 from the 3-flute rougher 60-000. Oak Profile, same bit: 3.5 mm gives 1045 mm/min, 4.0 mm gives 3999 mm/min | one cause in two parts: the store has no 52-200 row, although `sources/onsrud_*_cutting_data.txt` prints them; and `series.rs` uses the series only to break a tie (open item of P24a, ruling of 2026-10-31: a specialty row only when no standard row exists) | done, with 15b (`fix_15_series_report.md`, `raised.md`). Scope: flat end mills in wood. 745 of 9653 Suggest cases go up, 184 go down; the 20 gate programs keep their time |
| 15b | With the correct chip of row 15, 64 of 728 plain-bit cases lose feed (birch ply 6 mm: 4000 to 3395 mm/min), because a row with no printed rpm takes its rpm from an unsourced surface speed (`SPEED_PLYWOOD`, `material/mod.rs`) | at constant chip the rpm goes up to the feed ceiling, inside the power check, the machine and the highest rpm that a stored row prints for the same material, shape and size range | done, lands with 15 |
| 15c | A stated spindle ceiling is ignored when the chart row prints an rpm: 8000 stated, 15429 rpm suggested (`fix-feeds`, on HEAD) | the owner of the ceiling, `feeds/calculator/spindle.rs` | open, after 15 |
| 15d | Series-first outside flat end mills in wood: a plain bull nose or an acrylic job can still read a row of another bit type. No fault is proved there. Bull nose bits read the 52-200 rows through the old score rule (lead ruling C, 2026-12-25) | `fix_15_series_report.md` | open, low |
| 15e | 2D Adaptive, pine, 2 flutes: 3.0 mm gives 0.1801 mm per tooth and 3.175 mm gives 0.1048. At 3.175 both plain rows are band members and the lower chip serves. At 3.0 the size rule refuses both, the band is empty, and the score winner serves alone | `fix_15_series_report.md`, "Open points"; a band that is empty for a size reason must not raise the chip | open, after 17 |
| 15f | No check covers the breakage of a small bit. With row 15, 3 to 3.5 mm bits in oak and maple get up to 4.5 times the old chip (the printed one) | first find a printed breakage or load limit; no number from memory | open |
| 15g | 84 more rows make the envelope search about 18 % slower (debug, alone in turn: 440 to 520 ms; its limit is 300 ms and HEAD is above it too on this PC today) | index the rows by material and shape; then count evaluations in the test, not time (`triage.md`, group 4) | open, low |
| 16a | Drill and Pin drill with a bit that does not cut at its centre: no warning. The lead repeated it: the 18 mm bit goes 20 mm into oak in 3 mm pecks and the header has no `WARNING` line | a generation warning, `design_16_centre_core_descent.md` section 6; no move changes, 0 s | in work since 2026-12-25 (`fix-onepass`) |
| 16b | The ramp of a bit with a core tests the LENGTH of its path (9 mm) and not its extent, so a curled cut leaves a post under the core. 2D Adaptive, entry `none` or `ramp`: 51 moves with the core in wood, up to 10 mm; Profile On on a 6 mm circle: 7 moves and no warning at generation | Part A of the design. If the first entry of 2D Adaptive stays bad, its fallback is the helix (0 such moves, 30 s in place of 66 s) | in work since 2026-12-25 (`fix-onepass`) |
| 16c | Feeds review F2: Trace with that bit and entry `none` writes `G1 Z-3.000 F2162` straight into oak, with a warning | Part B: Trace takes the shared ramp on its own line, +1.8 s for each entry deeper than 1 mm. The k5 test at line 263 then changes (list for the operator): `b9bf55844`, 2026-11-04, set it from plan rule K4 and removed the ramp that Trace had before; no operator ruling names Trace | accepted, after 16b |
| 16d | Bore: the core does not limit the helix pitch. 18 mm bit, 20 mm hole: 119 moves in wood, a warning from the simulation only | design section 6 | open |
| 16e | Speed: the ramp of the second pass starts at the stock top and runs through air in its own groove, about 3.3 s for a 3 mm pass, in Pocket and Profile with a core bit | design section 7, `rapid_to_entry_top`, `core_top` | open, saves time |
| 17 | Feeds review F4: the straight plunge and the drill feed read the Amana "Ramp Down" cell as a straight plunge: 6 mm drill 2286 mm/min. IDC prints 1016 for 1/4 in; Cadence prints ramp 2286 and straight plunge 838 for one bit | `feeds/plunge.rs`, `feeds/extrapolation/{plunge,drill}.rs`; a lower plunge adds time, so the operator sees the seconds first | the lead repeated the program number, not the IDC and Cadence cells |
| 18 | Feeds review F6 to F9: V-bit flute count, old Amana v24 values for 3 mm and 1.5 mm, the 6 mm ball too slow (0.032), labels that say "a vendor row prints this cell" and are wrong | `/home/ricky/rs_cam_reviews/feeds_2026-12-24/work/REPORT.md` | the lead repeated the numbers of the 3 mm bit and the ball; the rest is not repeated |

Rule for 12 and 13: no expected value changes before its commit is named and the new value is proved. The operator sees
the Ipe chip (0.049 to 0.082 mm per tooth) and the Waterline depth reading (3.93 to 6.72 mm) before those two change.

Open question to the operator, not urgent (E-6): shall a new Scallop use the iso rings by default? They remove a skin
beside vertical walls and take more moves. The lead measures the extra time first.

## Operator condition on speed (2026-12-23)

"the fixes shouldnt really slow down any cut. only if its useful cutting."

- Each repair gives the machine time of the same jobs before and after it, per toolpath, from the same estimator.
- Added time is accepted only when it removes wood that must go, or when a safe path needs it. The report names the wood
  or the edge for each toolpath that gets slower.
- Added time from air moves, extra retracts, slower junctions from inserted points, or a pass over cleared wood is a
  fault of the repair. The implementer removes it before the lead accepts the stage.
- A toolpath that does not have the error keeps its time.
- Instrument: `speed_gate.py` (24 toolpaths, one `nc-time` machine for both sides). First result, before and after
  repair 1: 16267 s and 16267 s, no toolpath changes. Its dense pocket does not show the ring drop; repair 2 also needs
  the shapes of the ring-drop sentry.
- Repair 2: 16267 s and 16267 s. A dense pocket that stopped early takes 25 to 209 s more and clears 606 to 6368 mm2.
  In the full test job (35769 s), `Finish tier 1 scallop` takes 50 s more (0.45 %) and removes no useful wood. The repair
  is not the cause: the OLD program gives the same longer path (201 rings, 246466 mm) when its start step changes by
  0.00001 mm. The cause is row 14. The operator has this number.
  Operator, 2026-12-25: "50s is ok". The repair stays. Row 14 can still remove this time.
- Repair 3 (SVG): 16267 s and 16267 s. The turn of an SVG changes the first point of a ring. So Pocket `demo_pocket` goes
  from 166 to 187 s and Adaptive `demo_star` from 399 to 444 s, and Adaptive on an L goes from 238 to 197 s. The equal DXF
  gives the same times. The Pocket part comes from the fault in row 3b.
- Repair 3b and 3c (feeds): 16267 s to 16245 s (`Face 5` -22 s). With the feed option on, the nine 2.5D programs go from
  6142 to 6197 s: the old feeds were over the chip limit by up to 1.78 times (the lead's own rim check: 66 % of the path of
  `pocket_dense`), the new ones 0 moves. The 24 SVG jobs go from 3783 to 3691 s.
- Repair 3e and 3f (feeds): 16267 s to 16273 s against the program before all feed repairs. Only `Face 5` changes
  (+6 s). The lead's own check of `Face 5`: 0 of 77 cuts over the limit; the version of 3c had 76, up to 15.5 % over.
- Repair 4 (board): 16273 s to 16273 s, all 22 programs byte-equal (the lead ran it). In the 91 jobs that cut the board, 45 are
  byte-equal and the sum of the 46 changes is +8.2 s; a Pocket past the stock takes 12.7 s more, for cuts that the old
  filter removed. The first version cost 40 s in a 3D Rough; the lead sent it back, and now that job is byte-equal.
  The lead's own replay: 0 rapids without proof in 22 flat-tool programs, 11 in 5 of them before.
- The 3.4 mm workaround of the wanaka back rough costs 94 s. Repair 5 must remove the need for it at a lower cost.
- Watch: repair 5 (extra passes, only where wood stands), repair 10 (inserted points: `radial_finish` +11 %,
  `ramp_finish` +9 % moves on the rivmap100 terrain, +55 % on `terrain_small`; moves are not time, so measure time).

## Operator ruling on B-2 (2026-12-23): "fix that everywhere"

- Each SVG import turns Y, for new imports and for saved projects. No option, no version flag, no old rule.
- A saved project with an SVG turns over at its next load. The commit and `FEATURE_CATALOG.md` state this break.
- The operator says that there were workarounds. The lead searched `crates`, `web`, `scripts`, `planning/*.py` and
  `~/cnc_jobs`: no import workaround exists. The Y turns in `export/viz.rs`, `maps/tier_islands.rs`,
  `finish/finish_planner.rs` and `adaptive/mod.rs` belong to code that WRITES an SVG. They are correct and stay. The
  implementer checks each of them again, and also each place that draws an imported drawing (egui, web, run book).
- Expected values in tests and fixtures change because of this ruling. The report lists each one, with the hand
  calculation `y' = H - y`.
