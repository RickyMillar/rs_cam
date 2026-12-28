# Fix 27 report: links that go down into wood (A) and the perimeter sweep (B)

Base: `1fc45cfb6`. Contract: `brief_27.md`, with the lead decision of 2026-12-28. Nothing is committed and nothing is blessed.

## 1. Result

- **A (row 53) and B (row 27) are built, proven and measured.** The stop rules hold with the new limits (section 4).
- **The tests show no new red against the logs of row 25.** Two of the reds have another proof (section 6).
- The permitted change of B stays: `riv2_geo` has 154 mm of area x feed over 1.5 times the ceiling (limit 160 mm).
- **Open fault, older than this work:** an entry plunges 7.5 mm into wood at a Depth/Pass of 6 mm (section 7, item 1).

Scratch folder: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/27/`. It has `final_AB.patch` (the tree), `cli_F` (the final CLI) and the logs `t_B/`, `t_F/`.

## 2. What I built

**A.** `Adaptive3dSegment::Link { target, descents }`. `stamp_fed_moves` marks the moves of a cut and of a link. `emit_fed_moves` writes the feeds
of both. The intent of a link stays `Linking`.

**B.** `Cut` has the field `load: Option<PassLoadRead>` (ceiling, Depth/Pass, one factor for each fed move). Only the two sweep sites ask.
The centre clip and `reenter_cut` keep the ask. `ClearZLevelContext::pass_ceiling` is the one owner of the ceiling; `plan_and_emit_region`,
`run_feed_cap` and the sweep use it. The emitter takes the lowest of the open cap, the load feed (`StockRead3d`) and the descent feed
(`DescentRate3d`). If the counts differ, the lowest factor of the cut holds on each move, with the warning.

**`shipped_loads`** (`clearing.rs`) reads the shipped polyline on the stock before the cut. It takes the wood of each step out of a local copy.
It divides the wood of a window of 2 cells by the 3D travel, and it uses `chip_load_fraction`. A window counts for the move that holds the largest
part of its travel. A move with no window of its own takes the highest load of the windows that it lies in.

**Differences from the design**

- B does not use `step_load`, because `step_load` reads a full slot too low (row 56). The lead accepts `shipped_loads`.
- `U-PerimeterSweep` stays. The row also carries the `MayOccur` declaration in `cuts.rs`.

**Break.** The shapes of `Cut` and `Link` changed (`pub(super)` only). There is no alias.

## 3. Measurements

Fed time in seconds, whole job. The front runs at 0.2 mm.

| Job | base | A | A and B | B adds | nc-time A | nc-time A and B |
|---|---|---|---|---|---|---|
| shelf | 805.6 | same bytes | same bytes | 0 | 13m41 | 13m41 |
| `riv2_geo` | 2397.4 | same bytes | 2431.8 | **+34.4** | 49m15 | 49m47 |
| `riv8_geo` | 1338.1 | same bytes | same bytes | 0 | 28m50 | 28m50 |
| `riv2_cp` | 2609.3 | 2609.4 | same bytes as A | 0 | 54m38 | 54m38 |
| Wanaka back | 2878.9 | same bytes | same bytes | 0 | 61m15 | 61m15 |
| Wanaka front | 4662.2 | same bytes | 4706.4 | **+44.2** | 95m37 | 96m19 |

Wood split of the time that B adds:

| Job | wood over 0.5 mm | wood to 0.5 mm | no wood |
|---|---|---|---|
| `riv2_geo` | 32.6 s | 1.0 s | 0 |
| Wanaka front | 43.95 s (296 moves) | 0.27 s (20 moves) | 0 |

The split of `riv2_geo` leaves out 11 moves at the arcs that changed. Their sum is about 0.8 s. No move of the front is faster.

| `riv2_geo`, 3D Rough | A | A and B |
|---|---|---|
| length with area x feed over 1.5 x ceiling | 549 mm | 154 mm |
| length with area x feed over 1.02 x ceiling | 1224 mm | 931 mm |
| mean feed where the area is over 4 x ceiling | 1881 | 557 |

- **Positions.** The same on the front. On `riv2_geo` 10 arcs are now chords, because the feed changes inside the arc. I measured all of them:
  the worst distance is 0.0466 mm (tolerance 0.1 mm; arc tolerance 0.05 mm). The ends are equal.
- **Planner moves on `riv2_geo`:** 37539 in A and 37539 in A and B.
- **Fast link descents of `riv2_cp` in wood over 0.5 mm:** 4 at base, 0 now.
- **The 22 gate programs:** 20 are byte-equal to the base. `adaptive3d.nc` has 1 slower move and `rivmap100_live_0925.nc` has 2, all from A. B changes none.

**Planning time**, alternating pairs (base, then A and B):

| Job | pairs | median | mean | standard error |
|---|---|---|---|---|
| `riv2_cp` | 13 | +0.50 % | +0.12 % | 0.33 |
| `riv2_geo` | 8 | -0.40 % | -0.31 % | 0.26 |
| Wanaka back | 4 | -0.17 % | -0.24 % | 0.31 |

I discarded pair 4 of the Wanaka back, because my gate programs ran at the same time.

After these measurements clippy asked for a named type in `shipped_loads` (`LoadStep`). The final CLI gives byte-equal G-code for the 6 jobs and
the 22 programs. I did not repeat the planning times.

## 4. Stop rules

| Stop rule | State |
|---|---|
| 1. positions 0.1 mm, planner moves | holds: 0.0466 mm, same count |
| 2. added time | holds: A +0.1 s (5); `riv2_geo` +34.4 s (50); front +44.2 s (60) |
| 3. caps with no wood | holds: 0 s in air on both jobs; in the sentry no move under the ceiling has a cap |
| 4. planning time, 2 % | holds |
| 5. goldens that are not a 3D Rough | holds: the text of each red golden equals its log of row 25 |

## 5. Proof

**Probe of `shipped_loads`**, now the unit test `a_cut_reads_its_true_load_at_each_heading` (D 6, 46 headings, moves of 0.3, 0.8 and 5 mm):

| Tool, cell | slot: true | slot: read | 1.2 mm pass: true | 1.2 mm pass: read |
|---|---|---|---|---|
| flat, 0.5 | 1.000 | 0.774 to 1.146 | 0.200 | 0.047 to 0.289 |
| flat, 0.25 | 1.000 | 0.833 to 1.135 | 0.200 | 0.107 to 0.267 |
| ball, 0.5 | 0.688 | 0.650 to 0.700 | 0.198 | 0.169 to 0.207 |
| ball, 0.25 | 0.688 | 0.674 to 0.689 | 0.198 | 0.188 to 0.200 |

The tolerance comes from the cell size. Over: three standard deviations of the whole-cell count of the strips. Under: the same plus one cell/D.

**Caution:** the read of a flat tool has a spread of about 0.1 to 0.2. A thin pass can read low by more than half of its load.

**Sweep sentry** `a_perimeter_sweep_holds_the_pass_load_row27` (18 mm tool, two rooms and a 19.5 mm throat, own column replay):

- `a_sweep_move_over_the_ceiling_goes_at_the_load_feed`: 15880 windows, 15104 over the ceiling with the slack, 0 too fast.
- `a_sweep_move_under_the_ceiling_keeps_the_op_feed`: 12 moves under the ceiling, 0 capped.

**Other new unit tests:** `a_short_descent_does_not_give_its_load_to_the_next_move`, `a_cut_with_a_load_read_holds_the_lower_feed_row27`,
`each_piece_of_a_cut_keeps_the_load_read_row27`, `a_link_that_goes_down_into_wood_is_slowed`.

| Injection of B (each restored, `cmp` clean) | Sentry | Unit |
|---|---|---|
| the sweep does not ask | red, both claims | green |
| the read comes after the stamp | red | red |
| the emitter ignores the factor | red | red |
| the read uses the planner path, not the shipped polyline | red (12 light moves capped) | red |

| Injection of A (each restored, `cmp` clean) | Sentry | Unit |
|---|---|---|
| the stamp clears the link marks | red | red |
| the emitter ignores the link marks | red | red |
| the read comes after its own stamp | green | red |
| no wood read | red | red |
| a link takes the open cap | green | red |

I made the injections before the lint repair, on code with the same behaviour.

## 6. Tests

| Run | Result |
|---|---|
| core `--lib` | `test result: FAILED. 3141 passed; 7 failed; 16 ignored`; the 7 names of row 25 |
| 129 core test files (each file that names a 3D Rough, plus the list of row 25) | 16 red; list below |
| 4 test files with `heavy-tests` | `f027`, `f029` and `w5bf4` green; `strategy_advisor_smoke`: no result, it did not end in 40 minutes (debug build). `fix_29_report.md` records more than 800 s at its base too |
| 5 ignored `c12` tests | 4 passed; 1 failed (section 7, item 1) |
| `p22f`, `p22f2`, exemption list `p29_3`, `c12` | green |
| `p22a` | red, same text as in row 25 |
| A sentry, sweep sentry | `test result: ok. 2 passed; 0 failed` each |
| core clippy, all targets, all test features | clean |
| `rustfmt --check`, 7 files | clean |

After the lint repair I ran again: the two sentries, `c12` with its ignored tests, `p22f`, `p22f2`, opgolden and the `adaptive3d` unit tests.
The results are the same. The heavy tests ran only after it. The rest of the list ran before it. Not run, by your order: viz, cli, mcp, workspace clippy.

**The 16 red files.** 15 have the same failed names and the same text as the logs of row 25:
`a_buried_project_curve_is_named_w6_5`, `a_derived_rest_rough_cuts_only_the_leftovers_d44`, `a_rest_entry_does_not_peck_through_cleared_air_d55`,
`a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`, `a_rough_takes_one_pass_per_layer`,
`a_sample_states_its_cut_kind_p29_3`, `adaptive3d_emission_byte_parity`, `adaptive3d_entry_coalescing_f038`, `every_op_conforms_w4`,
`every_op_keeps_its_toolpath_g_opgolden`, `every_wide_step_has_a_named_source_p22a`, `geodesic_adaptive_keeps_the_research_geometry_s7_4`,
`no_rapid_ends_below_the_stock_bottom_g_boardrapid`, `simulation_issue_channel_m1`, `transform_provenance_fingerprints`.

`the_test_doors_are_gated_fld0405` has no log of row 25. `triage.md` line 55 lists it: a local variable `label_at` in `export/runbook/scene.rs`.

No expected value of an existing test changed. The sentry of G-DROPFEED has a new fixture, `waves_rough`, for the links of A.

**Text of `adaptive3d/CLAUDE.md`** (3995 characters):

| Old | New |
|---|---|
| "No link feeds down into stock." | "A link down 0.5 mm or less can meet wood (`link_footprint_ok`)." |
| "G-DROPFEED: the stamp marks a descent into wood; `emit_cut_moves` slows it" | the stamp reads each shipped move; `emit_fed_moves` slows a descent into wood and a sweep over the ceiling |
| - | the sweep sentry and the filter `row27` |

To hold the limit I cut some names from other lines, and the line of the `Adaptive3dParams` groups. No rule is lost.

## 7. Open points

1. **`no_entry_plunges_more_than_a_pass_into_stock` is red (ignored test, so no gate runs it).** Entries plunge 7.001 and 7.500 mm into wood at a
   Depth/Pass of 6 mm, on the shelf and the stepped face. The two programs in `cut/25/ab_c12` give the same text, so A and B are not the cause.
   `d65/README.md` records it as green. I did not search for the commit that broke it.
2. **Row 56:** `step_load` reads a full slot as 0.03 to 0.58. I did not touch it.
3. **`reenter_cut` keeps the load ask, but no test of its own holds that.**
4. By mistake I ran `sed -i` on `scripts/cargo_lane.sh` in the first part. Its content and mode equal HEAD. Only the file time changed.
5. This session has no advisor tool, so I did not call the advisor.
