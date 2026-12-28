# Row 55 and row 57: report

Base: `cf40a53bc`. Contract: `brief_55.md`, then the lead's message "Build the stated-slope law". Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/55/`. Nothing is committed.

## 1. Result

- The stated-slope law is built and proved. No ramp or helix move of the six jobs goes down faster than the plunge rate.
  On `riv8_geo` the count goes from 702 to 0, and the highest Z rate of an entry goes from 1879 to 500 mm/min.
- Added time: `riv8_geo` +2.3 s, the other five jobs 0.0 s with the same bytes. Two of the 22 gate programs change: +1.0 s and 0.0 s.
- **One stop rule needs a ruling: "a move gets faster".** No planner move gets faster. In the G-code of `riv8_geo`, five arc ends move by one chord, and
  that chord of about 0.1 mm leaves an arc that the base ran at 500 mm/min. Section 5 gives the numbers.
- Row 57: the test is repaired, it can now fail, and it runs in the gate.

## 2. The law

`z_rate_limit = max(plunge rate, ramp feed x sin(min(planned slope, stated slope)))`

**Why the first law was not enough.** The first law used only the planned slope. The Geodesic Adaptive bore keeps the stated pitch and shrinks its radius to
fit the region (I saw 0.34 mm). The bore then PLANS up to 45.9 degrees, with a ramp feed of 2400 that the op made for 10 degrees. That law permits about 1700 mm/min.
It took the count on `riv8_geo` only from 702 to 692. The bore also shrinks near the wall of a wide slot, not only in a narrow place.

## 3. What I built

| File (in `crates/rs_cam_core/`) | Change |
|---|---|
| `src/feeds/ramp.rs` | `EntryRampFeed`: the feed and its stated `EntryGeometry`, both private. `stated_geometry` is the one map from `ResolvedEntry`; Suggest and `EntryRampFeed::of_entry` both use it |
| `src/feeds/mod.rs` | exports the type |
| `src/feeds/entry_rule.rs` | `descent_feed`, the ONE home of the arithmetic (moved from `adaptive3d/path.rs`) |
| `src/dressup/mod.rs`, `src/adaptive3d/path.rs`, `src/adaptive3d/mod.rs` | `EntrySafety::ramp_feed`, `EntryFrame::ramp_feed` and `Adaptive3dParams::ramp_feed_rate` are `Option<EntryRampFeed>`. `None` = the op has no ramp feed |
| `src/compute/execute/rough_3d.rs`, `dressup_apply.rs` | the two doors build it from the `ResolvedEntry` that also makes the entry |
| `src/dressup/entry_descent.rs` | `EntryDescentLaw`; `shipped_slope` is the one conversion of both slopes |
| `src/adaptive3d/clearing.rs` | imports `descent_feed` |
| `src/dressup/tests.rs` | `an_entry_move_steeper_than_its_plan_holds_the_z_rate_row55`, eight cases |
| `tests/an_entry_holds_its_vertical_rate_row55.rs` | new: a lifted ramp and a bore near a wall, through the session, planned and modulated |
| `tests/geodesic_adaptive_holds_the_pass_load_c12.rs` | row 57 |
| `src/dressup/CLAUDE.md` | invariant and sentry of row 55 (3999 bytes; I shortened other lines to make space) |

Design points:

1. **Stated slope.** `tan_theta` is the only source. A helix ships as 10 degree chords, about 0.13 % steeper than the arc. `shipped_slope` applies that
   factor to the planned and to the stated helix, so equal entries keep the full ramp feed. There is no typed tolerance.
2. **Plunge entry with a typed ramp feed.** The stated slope is the fallback ramp angle.
3. **No honest slope.** A geometry with no valid `tan_theta` (radius 0) gets the plunge rate. No shipping job showed it; the unit test holds it.
4. **One feed for one slope (an addition).** The arc fit joins only bit-equal caps. My first build gave each chord of a bore its own float noise, so
   bores shipped as chords: 604 more blocks, and five bores went from F500 to about F900. A held move now takes the feed of the held move before it
   when the slopes are equal within the float slack. The unit test was red before this repair.
5. `DressupContext::ramp_feed_rate_mm_min` stays `Option<f64>`. Files outside the permitted folders fill it (`session/compute.rs`, `compute/obstacle.rs`,
   `clip_entry.rs`). `entry_safety()` joins it with the slope, so no emitter gets the feed alone.
6. This session has no advisor tool, so I did not call the advisor.

## 4. Injections (each restored, `cmp` equal)

I repeated the first one on the final code: RED in both, same numbers. The others ran before point 4 of section 3, which changes only the last bits of a held feed.

| Injection | Unit test | Session tests |
|---|---|---|
| **planned slope only (the first law)** | RED, 1658.6 against 450.8 mm/min | RED, bore: 257 of 261 steep moves, peak 1710 (modulated 236, 1494) |
| stated slope only | RED, 1090.3 against 450.8 | green, not claimed |
| stated slope with no chord factor | RED, a planned helix got 2397.0 | green, not claimed |
| no valid stated slope takes the planned slope | RED, 450.8 against 300.0 | green, not claimed |
| helix does not call the law | RED, 1090.3 | RED, bore, 257 of 261 |
| ramp legs do not call it | RED, 1267.9 against 416.8 | RED, ramp, 10 of 10, peak 1758 |
| rest ladder does not call it | RED, 499.0 | not claimed |
| fold does not call it | RED, 855.7 | not claimed |
| limit = plunge rate only | RED, a planned move got 1918 | not claimed |
| limit reads the drop, not the length | RED | RED, both |
| no `feed_cap` | RED | RED, both, only at the modulated stage |

With the good code: bore 2375 entry moves, 261 steep, 0 too fast, peak 500. Ramp 134, 10 steep, 0 too fast, peak 500.

## 5. Measure

Base: `27/F`. The planned counts come from an instrumented build whose `riv8_geo` G-code equalled the build of that time.

| Job | Fed time | Entry moves over the plunge rate, planned | Highest Z rate of an entry, mm/min |
|---|---|---|---|
| `riv8_geo` | +2.3 s (1338.1 to 1340.4) | 702 to 0 | 1879 to 500 (plunge 500) |
| `rest`, `front` | 0.0 s, same bytes | 22 to 0 in each plan | 3441 to 1781 in the plan (plunge 1781); a later stage already held them in the G-code |
| `riv2_geo`, `riv2_cp` | 0.0 s, same bytes | 0 to 0 | 500 (plunge 500) |
| `shelf` | 0.0 s, same bytes | 0 to 0 | 52 (plunge 300) |

Gate programs: `adaptive_star` +1.0 s (299.3 to 300.2), same points, 585 moves slower, 0 faster; its descents over 500 go from 585 to 0.
`rivmap100_live_0925` 0.0 s, 6140 to 6143 blocks. The other 20 have the same bytes.

**Positions and rapids.** All rapids are equal.

- `riv8_geo` with `arc_fitting = false`: 11506 moves on both sides, the same points, 702 slower, 0 faster, +3.0 s (the calculated cost was +2.99 s).
- With arc fitting: 8678 to 8848 blocks. 35 blocks have another split; the largest distance is 0.0492 mm (fit tolerance 0.05).
  `rivmap100_live_0925`: 3 blocks, 0.0279 mm.

**The five arc ends.** A later rule holds a near vertical block at the plunge rate, and it reads a full helix arc as one block. In the base that arc
includes the last chord of the bore. Now the chord has another feed or cap, so it leaves the arc: four go at 2400 inside the next arc, one goes at 869.
In the arc-off base all five go at 2400. The four at 2400 go down at 200 to 296 mm/min, and the one at 869 goes down at 503 (rounded coordinates).
The gain is 0.03 s in total, 0.007 s at most for one.

**What stays over 500 mm/min on `riv8_geo`: 29 G-code blocks, none of them an entry that breaks the law.**

- 27 blocks are the same block at the same feed as in the base, peak 2159. They are cuts and links of the planner (depth levels and the Waterline cleanup).
  They have no descent cap of row 25, so the planner read no wood there. I did not check the wood with a second instrument.
- 2 blocks are one bore chord of 0.063 mm that ships twice (F1474). The plan is 500; the three decimals of the G-code make it read 516.

I did not repeat the planning time, as you asked.

## 6. Row 57

- The stroke is now measured from `min(from.z, top of the board)`. The two old fixtures give 5.500 mm at a Depth/Pass of 6 mm.
- The old metric gives 7.001 and 7.500 mm on the tree. With the row 22 input undone (`measured: true` in `clearing.rs`) it gives 6.000 mm.
  So the change of `659e0e609` moved the value. This is a one-line toggle on the present tree, not a build of the parent commit.
- With only that repair the test could not fail: its ladder has one step, and the injection that skips a step stayed green.
  I added `no_entry_plunges_more_than_a_pass_into_a_high_board` (145 strokes, 6.000 mm). With the injection it is RED at 7.500 mm.
- `#[ignore]` is removed. The file: `test result: ok. 4 passed; 0 failed; 4 ignored; finished in 16.49s`.

## 7. What I read

**Doors.** The `feed_rate` of both emitters is the plunge rate at each shipping door: `apply_entry` and `apply_entry_at` in `dressup/mod.rs`, and
`emit_bore_helix`, `emit_helix` and `entry_ramp::emit` in `adaptive3d/path.rs`. The planner stamps in `clearing.rs` pass 0.0 and ship no feed.

**Not changed.** Leads (your row 58). `optimize_entry_descents` (its ladder is 12 degrees at most) and `finish/pencil/emission.rs` write `EntryRamp` without the law.
The Bore op reads the entry feed by itself (`helix_feed` in `compute/execute/bore.rs`), so it does not use the law.
The GUI shows a held entry as a "load cap"; the number is correct, the name is not exact.

## 8. Tests

Core clippy (`--all-targets`, the three features, `-D warnings`): rc 0. `rustfmt --check`: clean on the 13 Rust files.

**The final tree:**

- Core `--lib`: `FAILED. 3141 passed; 8 failed; 16 ignored`. Seven are the known failures of the base. The eighth is the clock test
  `the_envelope_meets_its_time_budget`, "327 ms over the budget" in the full run. Alone it is green: `1 passed; 0 failed`.
- `an_entry_holds_its_vertical_rate_row55`: `2 passed; 0 failed`.
- `geodesic_adaptive_holds_the_pass_load_c12`: `4 passed; 0 failed; 4 ignored`.
- `no_rapid_ends_below_the_stock_bottom_g_boardrapid`: `11 passed; 1 failed`. `a_3d_rough_entry_goes_down_in_its_own_cut_only` is the known red (`fix_23_report.md`, `fix_27_report.md`).
- 12 more files are green: `a_feed_cap_binds_every_feed_stage_c38`, `a_geodesic_layer_opens_with_a_helix_bore_p22b`, `g10`, `g6ramp`, `g_nominaltop`,
  `capability_link_moves_safety`, `dressup_span_invariants`, `g_wanaka_drill_ramp`, `g_rampterrain`, `folder_maps_name_real_files_f140`,
  `no_limit_reads_the_op_type_p29_last`, `one_entry_rule_two_emitters_p29_8`.

**Only on the tree of the first law, NOT repeated on the final tree:** 195 listed test files (174 green, 21 red) and 4 heavy files (3 green, 1 red).
Each red was also red at the base or with the law off. Five of the 21 were in no log at this base: `a_clearing_cut_holds_the_pass_load_g_adaptpassload`,
`a_job_with_each_finding_exports_and_names_it_k6`, `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`, `perf_golden_sim_metrics` and
`pocket_lift_bridge_b1`. The heavy red is `machine_kinematics_cycle_time_f034` (1103.9 s against 1207.0 s); I found no record of it.
Your full check must cover these. `strategy_advisor_smoke` did not run. Also not run: viz, cli, mcp, workspace clippy.

No golden moved because of the first law, and no expected value changed except row 57.

**Breaks.** `EntrySafety::ramp_feed` and `Adaptive3dParams::ramp_feed_rate` have the type `Option<EntryRampFeed>`, not `Option<f64>`.
`adaptive3d::path::descent_feed` is gone; it was crate-private. No file format and no parameter changes.

## 9. Decisions and open points

1. **Accept the five arc ends of section 5?** I recommend yes: it is the same class as the arc splits that you accepted, and each chord goes at its planned feed.
   To remove them, the arc fit or the near vertical rule must change, and that is not row 55.
2. The Bore op and the two other `EntryRamp` writers do not use the law. A new row, or not?
3. `machine_kinematics_cycle_time_f034` needs a row or a new record.
