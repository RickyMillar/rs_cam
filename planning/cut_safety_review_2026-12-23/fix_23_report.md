# Row 23: the rapid check reads known wood with no tolerance (G-RAPIDRIM2)

Base: HEAD `66baffc26`. Nothing is committed and nothing is blessed. No motion changes.
Scratch: `N = ~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/23/`. "Before" is HEAD (`cli_s342`). "After" is the final code (`N/cli_23f`).

## 1. What the code does

| Rule | Owner |
|---|---|
| The height of one sample: `Uncut`, `Cut(z)` or `Unknown` | `DexelGrid::sub_sample_tops` (`src/stock/dexel.rs`) |
| The block extent: `Block`, `Added(z)` or `Outside` | `TriDexelStock::wood_place` (`src/dexel_stock/mod.rs`) |
| The wood in the footprint: `None`, `Unknown` or `Known` | `TriDexelStock::wood_in_footprint` (`src/dexel_stock/mod.rs`) |
| Strike, undecided or clear | `RapidClearanceCheck::verdict` (`src/stock/collision.rs`) |
| The text of the information line | `undecided_rapid_row` (`src/compute/simulate.rs`) |

- `Known` wood over the tool is a strike, with no tolerance.
- `Unknown` wood is a strike only over the tolerance. Under it, the rapid is undecided. `RAPID_CLEARANCE_TOLERANCE_CELLS` has this one reader.
- `None` with a high cell top is undecided.
- An undecided rapid has a cause, `NarrowWood` or `UnknownHeight`. Each cause has its own text and hint.
- Cause A: a sample that is cut to the block bottom or lower holds no wood (`level > bottom`).
- Curved tool: an uncut sample that only the lower of the two tool heights clears is `Unknown`, not `Known`.
- Block edge: a sample outside the block holds no wood of the block. Added material there reads `Unknown`, because the grid does not keep where it ends.
- Low channel, "wide": `low` skips a cell square that reaches past the block. It keeps added material. The doc comment gives the reason: `ray_top` is
  a mean over the square, so a cut along the edge leaves the part outside the block in the mean. The footprint read decides these cells.

**`low` has one reader.** `rg` finds two callers of `clearance_scan`. `max_clearance_tip_z_for_profile` returns only `high`, and the generators read it
(`project_curve_chaining.rs`, `curve.rs`, `dressup/air_cut.rs`, `dressup/mod.rs`, `finish/surface_link.rs`). `clearance_bounds_for_profile` returns `low`,
and its only caller in `src` is `stock/collision.rs:918`. The code of `high` does not change.

## 2. Silent true contacts (334 readings, truth from exact geometry)

| Cell | True contacts | Before: strike / line / silent | After: strike / line / silent | False strikes after |
|---|---|---|---|---|
| 0.2 mm | 167 | 165 / 0 / **2** | 167 / 0 / **0** | 0 |
| 0.5 mm | 167 | 140 / 3 / **24** | 163 / 4 / **0** | 0 |

## 3. The block edge

**A groove along the edge: false strikes of a rapid beside the block, 240 readings each.** "Level" is a test of the height in place of the place.

| Groove edge at | Cell | Before | Narrow | **Wide (final)** | Level |
|---|---|---|---|---|---|
| 30.0 | 0.2 | 76 | 69 | **0** | 0 |
| 30.0 | 0.5 | 74 | 54 | **0** | 0 |
| 30.1 | 0.5 | 219 | 29 | **0** | 0 |
| 30.3 | 0.5 | 147 | 92 | **0** | 8 |
| 29.9 | 0.5 | 110 | 75 | **0** | 0 |
| 30.1, 30.3, 29.9 | 0.2 | 171 | 0 | **0** | 0 |

- An uncut block: outside, 0 false strikes (before: 240 of 240 at 5 mm deep). Inside, 0 silent (before: 179 of 240 at 0.3 mm deep, 117 turned).
- Inside and shallow, the plain block gives 224 strikes and 16 undecided. The turned block gives 201 and 39. Deep, all 240 are strikes.
- A strip of 0.05, 0.3 or 1.0 mm that stays at the near or far edge is never clear: 0.3 and 5 mm deep, at both cells.
- **Limit, not repaired:** added material that ends exactly on the block edge. Inside it, 18 of 80 shallow readings are clear. Outside it, 36 of 80
  deep readings are strikes. The outline node test of the grid does not take the far edge nodes.

## 4. Lines on real programs

No program has other motion, and no set has a new strike.

| Set | Programs | Strikes | Undecided rapids, before to after |
|---|---|---|---|
| design17 and design16k, own cell (0.2 mm) | 51 | 0 to 0 | 0 to 0 |
| The same at 0.5 mm | 51 | 0 to 0 | **33 to 48** (programs 1 to 3) |
| Board projects (176, 163 make a program) | 163 | **11 gone**, 0 new | 0 to 0 |
| Edge jobs: facing, pocket, zigzag, profile, adaptive; 6 blocks; 0.2 and 0.5 mm | 84 | 0 to 0 | 0 to 0 |
| Edge jobs: adaptive with slot clearing, 0.2 mm | 6 | 0 to 0 | 0 to 0 |
| Edge jobs: adaptive with slot clearing, 0.5 mm | 6 | 0 to 0 | **132 to 192** (programs 4 to 6) |

**Condition 4: an open pocket job gets a new row.** Facing, normal pocket, zigzag and profile jobs get none. But in those edge programs no rapid goes
below the block top, so they cannot give a row. The adaptive pocket with slot clearing does:
- `ads_past3_0.5` and `ads_past3f_0.5` (the pocket goes past all block edges): **a new row on each run, 0 to 8 rapids**.
- `ads_at`, `ads_in1`, `ads_one`, `ads_onef` at 0.5 mm: they had a row, 33 to 44 rapids.
- `m_adaptive_slot` at 0.5 mm: 33 to 44. `rough3d_3_plunge_now` and `_sienci` at 0.5 mm: a new row, 0 to 2 rapids each.

Example: "Rapid beside a wall: not decided on 8 rapids, first at X49.817 Y-1.260 Z-1.000 (G-code frame): wood at the tool edge (0.13 mm or less) is
too narrow for the 0.50 mm cell".

**There is no wood at these rapids.** I replayed all nine programs with exact discs (`N/exact_down.py`). It reads each vertical rapid that ends below the
block top: 797 in each adaptive program, 89 in each `rough3d` program. No one has wood over the tool. The control, the same rapids 0.7 mm lower,
finds wood on 758 to 791 of 797 and on 81 of 89. So each of these rows is a caution with no wood behind it. At a 0.2 mm cell there is no row.

**Gone strikes.** All 11 are in five `clip_1pocket_ramp` / `clip_2pocket_helix` projects. Each is a vertical rapid that ends 1.3 to 4.6 mm below the block
bottom, in the groove that the same toolpath cut through (cause A). The exact replay (0.05 mm raster, `N/truth_board.py`) finds no wood on all 11.
A control rapid into wood gives a line.

**`clip` strikes that stay (28).**
- 18 of `clip_4adaptive3d` are true: the 20 mm collet nut enters the wood 1.0 to 3.5 mm deep. I replayed two of the four projects. The other two have equal motion.
- 10 of `clip_2pocket_helix_-17.0_center`: the simulated move is diagonal, and the wood is 0.02 mm or less inside the rim. That is less than one
  replay pixel, so I do not call these lines true or false. The emitted G-code lifts vertically first and is clear.

I did not replay the lines of the `m2b`/`m2c` ball projects. They do not change.

## 5. Motion and simulation cost

21 gate programs and `base.toml` (`--resolution 0.5`) are byte-equal to `g_s342`.

User instructions of the whole `project` command (`perf stat`, one core, two runs each):

| Program | Before (1e9) | After (1e9) | Change |
|---|---|---|---|
| `rivmap100` | 58.757, 58.759 | 58.751, 58.758 | -0.01 % |
| Largest board job (`clip_2pocket_helix_-17.0_center`) | 65.082, 65.086 | 65.044, 65.050 | -0.06 % |

- The first form of "wide" cost +0.58 % on the board job. Now `low` asks for the place only when a cell raises it, and the footprint read asks for each
  sample only in a cell across the edge. The verdicts of the 334 readings and of the edge matrix are identical to the first form.
- The count is for the whole command, not for the simulation alone, and it is not a time. Times on this machine spread by 3 to 24 %, so they prove nothing.

## 6. Cause B: stopped, not repaired

Cause B is the tool in a groove that a second pass of the same toolpath made wider. It is on HEAD: 27 of 80 false strikes at 0.5 mm and 31 of 80 at 0.2 mm
(`N/cause_b.rs`). `union_cut_height_above` writes no slot when the new floor is not lower than the ray top, so the record holds no fact that the footprint
read can use. The lead makes a queue row. There is no injection, because there is no repair.

## 7. Tests and injections

New sentry: `tests/a_rapid_reads_known_wood_with_no_tolerance_g_rapidrim2.rs`, 13 tests, all green. Its first form gave 1 passed and 6 failed on HEAD.
The tests that I added later have no run on HEAD. The injections prove most of them. `a_whole_cell_is_known_wood_in_the_next_toolpath_too` and
`the_information_line_names_the_cause` are red on no injection.

Each injection ran on the final code against the sentry, `g_rapidrim` (9 tests) and `g_rapidplungetol` (7 tests). `cmp` proved each restore.

| Injection | Red |
|---|---|
| 1. The tolerance back on the candidate | 7 of the sentry |
| 2. `Uncut` for `Unknown` | 1 of the sentry, 1 of `g_rapidplungetol` |
| 3. `Unknown` gives clear | 4 of the sentry |
| 4. `None` gives clear | 2 of the sentry, 4 of `g_rapidrim` |
| A. No `level > bottom` | `a_rapid_in_its_own_through_groove_is_no_strike_below_the_block` |
| V. No curved tool rule | `a_curved_tool_in_its_own_shallow_groove_is_no_strike` |
| E. No block edge in the footprint read | `a_rapid_beside_the_block_...`, `a_rapid_over_a_block_edge_that_is_cut_away_...` |
| L. No skip in `low` | the same two |
| W. Narrow in place of wide | the same two |
| M. Added material not read in the footprint | `added_material_past_the_block_edge_is_not_clear` |
| N. Added material not read in `low` | `the_low_channel_reads_added_material_past_the_block_edge` |
| T. No tolerance on `Unknown` | 2 of the sentry, 1 of `g_rapidplungetol` |

**Injection M.** It removes the read of added material outside the block in `wood_in_footprint`, so the read gives `None` there, not `Unknown`.
The rule is needed: a rapid 5 mm deep into added material past the edge must be a strike, and with M it is only an undecided line.
M was green in its first run, when the sentry had 12 tests and accepted any answer that is not clear. I then made
`added_material_past_the_block_edge_is_not_clear` ask for a strike at 5 mm, and added the test of injection N. `N/logs/inj_M.log` now holds the last run:
`g_rapidrim` 9 passed, the sentry 12 passed and **1 failed**, `g_rapidplungetol` 7 passed.

**Moved expectations** (the design names both):

| Test | Old | New |
|---|---|---|
| `sub_sample_tops_name_the_cuts_of_the_running_replay_only`, after the second `begin_toolpath` | `Uncut` | `Unknown` |
| `wood_in_footprint_reads_the_samples_of_the_running_cut`, after `end_toolpath` | `true` | `Unknown` |

**Moved fixture** (ruling 4): `wall_state` of `g_rapidplungetol` leaves a cell whole only when all of it is past the wall (`x - 0.5*cs >= face_x`, was
`x >= face_x`). No assertion and no expected value changes. The file is green on the HEAD source and on the final code (7 passed), and red on injection T.

**Own groove of a curved tool** (80 phases; I did not repeat this probe after the last cost edit):
- A ball, and a taper 0.5 mm deep: 0 false strikes in the shallow grooves. A ball groove 0.2 mm deep: 9 and 7, as on HEAD.
- **A taper groove 0.2 mm deep, when the rapid stops exactly on the floor: 14 (HEAD 4) at floor 7.5, and 1 (HEAD 0) at floor 7.9.**
  From 0.001 mm over the floor it is 4, as on HEAD.
- A deep taper groove (floor 6.5 or lower): 49 to 74, as on HEAD. This change does not repair that class.

### Final gates

| Run | Result |
|---|---|
| 70 test files of the folder maps, the rapid checks and `f140` | 338 passed, 3 failed, 6 ignored |
| core `--lib` | `test result: FAILED. 3097 passed; 8 failed; 15 ignored` |
| viz `--lib` | `test result: ok. 792 passed; 0 failed; 3 ignored` |
| mcp, cli | 43 passed, 0 failed; 130 passed, 0 failed |
| Workspace clippy, three features, `-D warnings` | clean |
| `rustfmt --check`, 8 changed Rust files | clean |
| Folder maps | `stock/CLAUDE.md` 3,999 characters, `dexel_stock/CLAUDE.md` 3,987 |

The failures, none from this change:
- Core `--lib`, the 8 known reds: `..._p43`, `..._p44`, four `planner_sim_dexel_parity_*`, `column_deviations_pointwise_against_flat_model`,
  `the_envelope_meets_its_time_budget`.
- `p22_0c` `a_shank_wider_than_the_cutter_meets_standing_wood`: in the list of known reds.
- `g_boardrapid` `a_3d_rough_entry_goes_down_in_its_own_cut_only`: known red, and red on the HEAD source files.
- `pocket_lift_bridge_b1` `one_mm_cells_flag_only_the_known_coverage_union_residue`: **not in the list**, but red on the HEAD source files with the same
  result (`[]`, not `[113, 267, 422]`). The test text asks for a new pin when the set empties. I did not change it.

## 8. Breaks

- `WalkFindings.undecided_rapids`, `ToolpathUndecidedRapid.rapid` and `UndecidedRapidRow.first` hold `UndecidedRapidMove`.
- `UndecidedRapidRow` has a new field, `hint`. `UndecidedWhy` is new.
- `SubSampleTop` has a new variant, `Unknown`. `wood_in_footprint` returns `FootprintWood`, not `bool`.

## 9. Open points for the lead

1. The new row on open adaptive pockets with slot clearing at a 0.5 mm cell, with no wood there (section 4).
2. Cause B (section 6), a queue row.
3. The taper that stops exactly on the floor of its own 0.2 mm groove (section 7), and the deep taper class of HEAD.
4. Added material that ends exactly on the block edge (section 3).
5. The old pin of `pocket_lift_bridge_b1` (section 7).

## 10. Not run

- The core full gate, the GUI, and the false lines of the parked 16k patch.
- Heavy or long test files that name rapids: `adaptive3d_lift_bridge_b1`, `adaptive3d_planner_never_ahead_of_emitted_path`,
  `adaptive3d_planner_stock_xy_f027`, `checkpoint_b_resolution_ab`, `end_to_end`, `p1_headless_ab_wanaka`, `perf_golden_sim_metrics`,
  `ramp_contained_in_region_g_rampcontain`, `strategy_comparison_h4`, `swept_wanaka_ab_s1`, `tier_trial_350`.
- My tool list has no advisor tool, so I made no advisor call.

## Lead check, 2026-12-28

I read the complete diff. My full check (`r23`, against `s342`): clippy 0, fmt 0, demo 0, 22 programs with equal motion, 193 named
tests, viz 1801, cli 130, mcp 43. No new red.

My own probe: 12,000 random rapids into one to three random grooves, truth from the capsules and not from the grid, cells 0.5 and 0.2 mm.
I ran the same cases on the HEAD source and on this code.

| Truth | HEAD | This code |
|---|---|---|
| Wood 0.3 mm or more inside the rim, 2,945 cases | 43 clear | **0 clear**, all are strikes |
| Thinner contact, 2,149 cases | 210 clear | **0 clear**: 2,049 strikes, 100 undecided |
| No wood in the disc, 6,906 cases | 364 strikes, 1,508 undecided | 361 strikes, 1,762 undecided |

- Two of the 361 false strikes are new. A truth grid of 0.005 mm finds no wood there. I accept them.
- **The other 359 were there before.** 360 of the 361 are in a groove of an EARLIER toolpath: a cell that it cut in part keeps only an upper limit
  for its height. In a groove of the same toolpath the probe finds 1. This has the same source as cause B, so one queue row (50) holds both.

Rulings: the new information lines at a 0.5 mm cell stay (section 9, 1). The taper on the exact floor of a 0.2 mm groove stays: it errs to the
safe side, and no real program shows it. Added material that ends on the block edge is row 51.
