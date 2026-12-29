# Row 44: the 3D Rough planner keeps one sub-sample record for the op

State, 2026-12-29: the code and the proof list are complete on the final tree (record + centre read, "Lead decisions 3").
Nothing is committed. Base: HEAD `0099071d6`, CLI `cut/speed/cli_r51`. Scripts and logs:
`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/44/`. "Row 44 alone" is the tree with the record and without the centre
read; its numbers are here only where they explain a decision.

## 1. Result

- The planner stock is now the replay of the emitted cuts (section 3).
- Machine time and wood per op: section 10. `rest` +0.9 s in total, `riv2_geo` +77.3 s (accepted by the lead).
- Collisions 0. The load over 1.5 and 2 ceilings changes by at most 2 mm of path.
- The lead accepted the rows of the one-pass test that get worse (section 11).

## 2. What I built

- `dexel_stock/mod.rs`: `begin_planned_cut`, `end_planned_cut`, `stamp_planned_segment` (all `pub(crate)`).
- `adaptive3d/path.rs`: the record starts after the two clears and before the levels. It ends after `left_stock`.
- `adaptive3d/clearing.rs`: the four planner stamps use `stamp_planned_segment`. The doc of `step_load_on_with` also says that the clearance drops wood at the floor.
- `adaptive3d/standing.rs`, `level_contour.rs`: the centre read (section 10).
- Sentry `tests/the_planner_stock_is_the_replay_of_its_cuts.rs`. Lib tests `a_clear_before_the_plan_is_not_a_cut_of_the_record_row44` and `a_sliver_at_the_cell_edge_is_no_strip_row44`.
- The sentry of the wall line is the existing `a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge`: 4 failed with row 44 alone (`t_p1/`), 4 passed on the final tree (`t_c1/`).

Stamps outside the record: the border clear and the boundary clear (`subtract_above`). Stamps inside: Contour Parallel cuts, links and entries; the Geodesic Adaptive slice with its delayed entries and routed links; the waterline cleanup; the level contour; the region wall pass; `complete_level`; the strip pass. All go through `stamp_emitted_segment`. The one clone is `initial_stock.clone()`, before the record.

Differences from the design:

- Injection 6 does not show in the heights. A lib test reads the live record through a `cfg(test)` field.
- Injection 5 needs two levels that cut wood, so the fixture has a depth per pass of 2 mm.
- Entries of a core tool keep the vertical envelope stamp (row 42).
- The centre read is not in the design. The lead ordered it.

## 3. The planner stock against the replay (final tree)

`pb2.sh` builds the final tree with a dump switch; its three programs are equal to the product (`cmp`). Cells where the
planner is below the replay by more than 0.05 mm: count / largest value / volume in mm3.

| Op | `cells.c`, base | `cells.c`, final | Product stamps, base | Product stamps, final |
|---|---|---|---|---|
| `riv2_cp` | 3073 / 0.414 / 80.75 | 785 / 0.228 / 14.21 | 2586 / 0.465 / 73.26 | 3 / 0.093 / 0.05 |
| `riv2_geo` | 5535 / 0.750 / 195.74 | 1090 / 0.162 / 18.79 | 4870 / 0.792 / 191.68 | 18 / 0.151 / 0.34 |
| Back rest 6 mm | 22053 / 4.716 / 1071.16 | 2251 / 1.451 / 21.63 | 21189 / 4.716 / 1053.29 | 27 / 0.312 / 0.18 |
| Back bulk 18 mm (core) | 1404 / 5.359 / 5263.62 | 155 / 0.708 / 59.07 | not run | not run |

- `cells.c` shares no code with the product and samples the disc rim in another way. The product stamps (`logs/cells_ctr_product.log`) show the planner itself.
- With the product stamps, 10, 548 and 1216 cells stay below by more than 0.0011 mm. On the sentry fixture, before the dressups, the number is 0.
- A part of the cause is the rounding of the G-code to 3 decimals (`edge44.py`, run on row 44 alone): it explains all cells of `riv2_cp` and 23 of 34 cells of Back rest over 0.02 mm. 11 cells of Back rest are not explained. The lead accepted these cells.
- No cell is below because of an entry stamp in these four ops.

## 4. Time, wood and warnings

See the table of section 10.

## 5. Why the centre read is in the tree

- Row 44 alone made Back rest 55.1 s longer (1176.3 to 1231.4 s) and `riv2_geo` 24.5 s longer.
- The first hypothesis (the 0.01 mm test of `cell_has_material`) was refuted: it gives 0 of the 2440 new standing cells of Back rest (`trig44.py`).
- The trigger is a sliver. A former cut took most of the cell, and the record keeps the 1 to 4 of 16 columns that the disc did not reach. The strip read took the mean of the cell, and `StripTops` its old bound, as wood of the cell.
- The same sliver lifted a wall line, so row 44 alone left up to +352.6 mm3 at pocket walls (section 9). The centre read repairs both.

## 6. Injections (final tree: `inj.sh`, `logs/inj_fin.out`)

| Injection | Sentry | Lib tests (6 with the names of the row) |
|---|---|---|
| None | 2 passed, 0 unequal cells | 6 passed |
| 4: public stamp in `stamp_along_path` | **Not a safe result; repeated by the lead.** My run: 2 failed, 380 and 458 cells, up to 1.012 mm | **Not valid**, see below |
| 5: new record at each level | 2 failed; 45 and 44 cells, up to 0.0998 mm | 3 failed |
| 6: record before the border clear | green, as expected | row 44 test red: "6400 cells that only the clear lowered read as a cut" |

Injection 4: the lead had the base source in the tree from 17:15:35 to 17:16:36, during my run. The lib run
(`logs/inj4.b`) has 10 tests in place of 12: the two lib tests of row 44 are absent. So it compiled the base, and its 4
failures say nothing about injection 4. The sentry run (`logs/inj4.a`, end 17:15:50) gives the same cell numbers as my
earlier run with row 44 alone, but it touches the same window. Injections 5 and 6 started after the window (17:17:13 and
17:19:23), and each ran all 12 lib tests.

The files are restored and equal to the final tree (`cmp`). The injections of the centre read are in section 10.

## 7. Gates

All results are in section 11, all on the final tree.

## 8. Breaks

- No public API changes. The G-code of 3D Rough changes.
- The two folder `CLAUDE.md` files name the record and the sentry (3983 and 3984 bytes).

## 9. Row 44 alone leaves wood at pocket walls; the centre read repairs it

The sentry `a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge`: base 4 passed, row 44 alone 4 failed, final tree
4 passed. Six ring jobs (`mk_ring.py`, `ring.sh`, `ring44.py`), wood more than the base:

| Pocket, entry | Core tool, row 44 alone | Centre-cutting tool, row 44 alone | Final tree, both |
|---|---|---|---|
| 137 x 102, helix | +301.5 mm3, 5.64 mm | +89.9 mm3, 4.66 mm | 0.0 |
| 137 x 102, ramp | +112.9 mm3, 2.21 mm | +30.7 mm3, 2.17 mm | 0.0 |
| 200 x 120, helix | +352.6 mm3, 5.64 mm | +74.8 / -1.3 mm3, 4.66 mm | 0.0 |

Cause: a wall line at Z 13.921875 = 18.046875 - 4.125, and 18.046875 = 16.5 + 3/16 x (24.75 - 16.5). One cell has 3 of
16 sub-samples at the stock top. `wall_read` pass 1 (`WallRule::FreshStock`) reads the mean as wood and lifts the line.

## 10. The centre read

One owner in `standing.rs` (`known_centre_top`, `centre_top_at`) gives the wood at the cell centre to `standing_cells`,
`wall_read` (pass 1 and the `FreshStock` strip top) and `StripTops::new`. No new constant. Lib sentry:
`a_sliver_at_the_cell_edge_is_no_strip_row44`. `cli_fin`, built from the final tree, is byte-identical to `cli_ctr`
(`cmp`), so these numbers hold for the tree (`tab44.py base ctr`, `cmp44.py base ctr`, `warn44.py base ctr`):

| Op | Machine time, s | With / without wood, s | Over 1.5 / 2 ceilings, mm | Wood net, mm3 |
|---|---|---|---|---|
| Back bulk | 1755.5 to 1774.2 (+18.7) | +12.1 / -3.9 | 11 to 10 / 0 | `rest` in total +6.47 |
| Back rest | 1176.3 to 1158.5 (-17.8) | +4.8 / -8.5 | 0 / 0 | |
| Front bulk | 1540.7 to 1547.0 (+6.3) | +6.4 / -0.7 | 319 to 318 / 85 to 87 | -18.15 |
| `riv2_cp` | 2011.8 to 2006.7 (-5.2) | -0.8 / -4.4 | 2680 / 1637 | +1.30 |
| `riv2_geo` | 1738.3 to 1815.7 (+77.3) | +36.6 / +34.4 | 113 to 112 / 37 to 36 | -73.81 |
| `riv8_geo` | 523.0 to 526.6 (+3.5) | +4.6 / -2.3 | 2 / 0 | -4.01 |
| `shelf` | 811.7 to 812.6 (+0.9) | +0.9 / 0.0 | 2 / 0 | -0.40 |

Collisions and rapid collisions: 0 in each job. Warnings: `project.link_cuts_stock` of Back bulk is gone (section 12). No
new type. Islands `riv2_cp` 52 to 53, `riv2_geo` 90 to 84, `riv8_geo` 33 to 31. Places of `rough_left_stock`: Back rest
393 to 273, Front 87 to 89, `riv2_geo` 172 to 240, `riv8_geo` 144 to 159. So `riv2_geo` names more small places, and less
wood stays.

**Injections (`injc.sh`, `logs/injc.out`), each restored and compared:**

| Injection | Result of the lib sentry |
|---|---|
| None | green |
| a: `standing_cells` reads the ray top | red: "a sliver at the cell edge gives no strip cell", 2828 cells |
| b: `wall_read` pass 1 reads the ray top | red: "the cut goes one Depth/Pass under the wood at the centre", 1.5 |
| c: `StripTops::new` reads the conservative top | red: "the strip state: 9" |
| d: outer columns in place of the four at the centre | red, 2828 cells |

**The new wood of `rest` at (510.45, 132.15)** (`fine.py` at 0.01 mm, `thick.py`, `later44.py`): a sliver on a wall that
stands in the base too. Length 0.90 mm (Y 131.89 to 132.73), width 0.044 mm in the mean and 0.081 mm at most, 7.5 mm high
(Z 8.25 to 15.75), 0.16 mm3. **No later Back op meets it.** The nearest are the 6 mm River channel (0.81 mm away) and the V
rivers (1.38 mm). It stays as a wall that is about 0.05 mm thicker at that place. A like place at X 501.72 to 502.62,
Y 140.28 to 141.52: 1.53 mm long, 0.021 mm wide, 0.25 mm3; the 2 mm Sea bay pocket cuts 22 % of it. The largest new
place of `rest` is the known chance strip at X 520.2 to 520.5, Y 309.9 to 344.1 (31.19 mm3, `nw.py`).

**Reads that keep a rapid or an entry out of wood.** All stay on the conservative top; none calls the new owner:
`plan_entry` (rapid floor and `rapid_limit_z`), `routed_entry` (two reads), `stamp_fed_moves` (`meets_wood`),
`step_axial_depth` (two calls in `plan_and_emit_region`), `keep_down::disc_tops`, `keep_down::keep_down_route`,
`complete_level::way_in`, and the entry height in `complete_level`. One indirect link: `complete_level::start_on_wood`
counts ramp legs from `StripTops`; the entry height there still comes from the conservative top.

## 11. Tests of the final tree (`tests.sh`, `red44.py`; base = r51 logs of the lead)

I ran 154 3D Rough test programs in two groups and 2 heavy ones.

- Core `--lib`: `test result: FAILED. 3126 passed; 2 failed; 15 ignored`; with `heavy-tests` 3158 passed, 2 failed. Both are
  base reds: `a_fresh_level_cuts_the_band_of_a_sweep_region_p43` and `column_deviations_pointwise_against_flat_model`.
  One `_p43` test, one `_p44` test and the four `planner_sim_dexel_parity_*` tests were red in the base and are green.
- `adaptive3d_interior_cell_parity_f029`, `adaptive3d_planner_stock_xy_f027`: 2 passed each.
- `the_planner_stock_is_the_replay_of_its_cuts`: 2 passed.
- viz `--lib`: `test result: ok. 797 passed; 0 failed; 4 ignored`. `folder_maps_name_real_files_f140`: 4 passed.
- Core clippy with `heavy-tests,research,test-support`: rc 0. `rustfmt --check`: clean.
- 22 gate programs (`gate.sh fin`): 3 differ (`adaptive3d.nc`, `base.nc`, `rivmap100_live_0925.nc`), the same three as with row 44 alone.

**New red (green in the base), before a change of the test:**

| Test | Final tree | Cause and proof |
|---|---|---|
| `a_geodesic_layer_opens_with_a_helix_bore_p22b` | 0 passed, 2 failed; the ramp case has 10 cells "planner ahead", expected 0 | The replay in the test stamps with the old blend per stamp. A scratch copy that replays with `simulate_toolpath` gives 2 passed and 0 cells ahead (`logs/zz_bore.fin.log`, final tree). **The replay is now changed in the shared tree, not by me.** With that change: 2 passed, clippy rc 0 (`logs/p22b_new.log`, `logs/p22b_clippy.log`). |
| `no_rapid_ends_below_the_stock_bottom_g_boardrapid`, case `a_3d_rough_entry_goes_down_in_its_own_cut_only` | Helix: "no rapid goes down into the own cut below the bottom" | The non-vacuity condition. The Helix op has one entry (rapid Z 29 to 26), so it has no such rapid (`logs/zz_board.fin.log`, final tree). **The fixture is now changed in the shared tree by the lead** (Helix at Depth/Pass 3). With that change: 12 passed (`logs/board_new.log`). |

**Rows of the one-pass test** (`a_rough_takes_one_pass_per_layer`, red in the base too; `onepass.py`). The base, row 44
alone, and the final tree. These rows get worse against the base:

| Case | Deepest layer, mm (limit 3.5) | Path over the limit, mm | Widest layer over the limit, mm | Wood that stands, mm3 |
|---|---|---|---|---|
| sweep wall / Geodesic | 3.00 / 5.62 / **6.16** | 0 / 3 / 1 | 0 / 8.0 / 1.0 | 14600 / 14478 / 14579 |
| boundary center / Geodesic | 3.28 / 3.28 / **7.50** | 0 / 0 / under 0.5 | 0 / 0 / 1.0 | 1074 / 1086 / 1077 |
| small, core / Geodesic | 9.00 / 10.50 / **13.68** | 20 / 7 / 37 | 0.50 / 0.50 / 0.51 | 7349 / 8027 / 7611 |
| slot 6 mm, remaining / Geodesic | 3.00 / 3.00 / 3.06 | 0 | 0 | 3462 / 6563 / **6563** |
| island, remaining / Contour | 5.00 / 5.00 / 5.00 | 39 | 1.00 / 1.25 / 1.25 | 2046 / 2323 / **2323** |
| slot, remaining stock / Geodesic | 3.00 | 0 | 0 | 332 / 462 / 462 |

- `sweep wall` was a Green row, so the final tree breaks the statement of the test there. An upper bound of the section
  (deepest x widest, against stepover x Depth/Pass) is 0.37 for sweep wall, 1.67 for boundary center and 1.55 for small,
  core (base 1.00). These are bounds from the test print, not loads of the product model. I did not run the load model here.
- `slot 6 mm, remaining`: a slot of the tool diameter. The place that `left_stock` names goes from 83 to 432 mm2, and the
  part that the one-pass rule holds off from 40 to 263 mm2. The table still permits it (9754.7), so the panic text does not
  show it. The record is the cause, not the centre read. The mechanism is a guess: the record keeps slivers at the slot wall, and
  the one-pass rule holds the tool off them.
- Better against the base: small, centre cutting 16.5 to 13.5 mm; boundary inside, widest 1.32 to 0.35 mm; sweep wall, wide
  stock, path over the limit 118 to 20 mm.
- I made no change for these rows ("No further attempt, and no tuning").

**Red in both, with other numbers (base to final):**

- `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`: uncut area 11.25 to 20.25 mm2, tallest 0.867 to 0.871 mm.
- `a_sample_states_its_cut_kind_p29_3` (shelf): counts only, Body 6084 to 5971.
- `every_op_keeps_its_toolpath_g_opgolden`: 295 to 298 changes.
- `every_wide_step_has_a_named_source_p22a`: items 318 to 392, capped 350 to 422, capped twice 2 to 6.
- `geodesic_adaptive_keeps_the_research_geometry_s7_4`: island pocket 1031 to 1129 points (one level) and 2216 to 2611 (two levels), shelf 1101 to 1197.

**Red in both, same text (12):** `a_body_zone_meets_the_stock_p22_0c`, `a_clearing_cut_holds_the_pass_load_g_adaptpassload`,
`a_derived_rest_rough_cuts_only_the_leftovers_d44`, `a_flat_end_plunge_is_the_side_chip_over_z_g6`,
`a_job_with_each_finding_exports_and_names_it_k6`, `a_rest_entry_does_not_peck_through_cleared_air_d55`,
`a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`, `adaptive3d_entry_coalescing_f038`, `every_op_conforms_w4`,
`fresh_generation_ignores_simulation_b19`, `simulation_issue_channel_m1`, `the_test_doors_are_gated_fld0405`.

**Red with no base log.** I have no base result for these three. The lead has the base binaries:

- `adaptive3d_emission_byte_parity`: 1 passed, 5 failed. Moves, pin to final: geodesic 1455 to 2031, geodesic boundary 864 to 1286, contour parallel 421 to 411, by area 382 to 372, flat 1124 to 1123.
- `a_buried_project_curve_is_named_w6_5`: 1.4442 mm against 1.5 (a known red by name in `fix_27_report.md`).
- `transform_provenance_fingerprints`: 1 passed, 2 failed; the same fingerprints with row 44 alone and on the final tree.

I changed no pin and no golden file.

## 12. The two moves of the brief

- **Move 31339 of `rest` (row 62), `link44.py`.** Row 44 alone does not change the link: 13.26 mm3, 7.48 mm high. With the
  centre read the plan lifts first: the link from (227.398, 339.706) to (226.950, 339.497) runs at Z 11.364 in place of 8.250.
  It still cuts 5.13 mm3, up to 4.37 mm high, of which 0.64 mm2 is more than 4.33 mm. The warning is gone. **The link
  still cuts wood, so row 62 stays open.**
- **`shelf` envelope warning, `shelf44.py`.** It is not a new load. Move 371 is move 322 of the base: same end point,
  166.9 mm3, depth 17.5 mm, mean width 6.35 mm. The text says 634 % because one sample reads a width of exactly 6.0 mm, the
  stated stepover. `SafeEnvelope::judged_ceiling` (`feeds/envelope.rs`, `ExactRole::Pick`) then uses a limit of 2.384 mm.
  At 5.999 and 6.001 mm the limit is 5.89 mm. This jump exists in the base.

## 13. Planning time and memory of the final tree (alternating pairs, base CLI and `cli_fin`, `timefin.sh`)

| Job | Pairs | Planner, s, base to final (mean) | Peak RSS, MB, base; final |
|---|---|---|---|
| `rivmap100` (0.2 mm) | 4 | 5.083 to 5.194 (+2.2 %) | 792-799; 795-802 |
| `front` | 2 | 36.534 to 37.772 (+3.4 %) | 2120-2128; 2123-2126 |

The limits are +5 % and +10 %. Other programs used the machine during the runs.

## 14. Open points

1. The rows of the one-pass test (section 11): `sweep wall`, `boundary center`, `small, core`, `slot 6 mm, remaining`. The lead accepted them after a load replay.
2. The lead changed the tests `p22b` and `g_boardrapid` in the tree during my work. I did not edit these files. Both are green on the final tree (section 11). I did not check that the changed tests go red on an injection.
3. The base numbers of the three files with no r51 log.
4. `SafeEnvelope::judged_ceiling` jumps at a width equal to the stepover (section 12). This is outside row 44.
5. Text that I removed from the `CLAUDE.md` files to stay under 4000 characters. `adaptive3d`: the name `clear_one_region`, "to judge it", "a centre-cutting tool keeps its path", "(row 56)" and the cargo command of the sentries. `dexel_stock`: "They differ only in what they record", "it is not a depth of cut and" and "It runs ONLY under `--lib`"; the axis table line is shorter. The files do not name `known_centre_top`; its doc comment states the rule.
6. One `sort -o` wrote six small list files to the shared `/tmp` scratchpad, against the brief. I moved them to `cut/44/lists/`. I cannot prove that no lead file with the same name was overwritten (`all`, `have`, `heavy`, `plain`, `red`, `research`).
