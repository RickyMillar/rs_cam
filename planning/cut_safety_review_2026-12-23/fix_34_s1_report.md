# Row 34, stage 1: report

## Result

**Stopped at a stop rule. Nothing is committed.** The rule works and the six hollows of the Wanaka back are cut.
But the 6 mm rest operation becomes **75 s longer** on the machine of the project (18:23 to 19:38). The limit is 60 s.
The built-in timer preset, a slower machine, gives +92 s. The code and the tests are in the tree as they were at the stop.
I made no fix attempt: the only one that I see needs a rule that the design does not hold (see "Decision").

About 17 s of the 75 s goes to two new cuts that take wood which a later, longer cut took before. They leave no less wood.

## What the code does

- `contour_cut_worth_mm` (`level_contour.rs`): the worth of a contour cut is the larger of its line length and the plan area
  of the wood that its disc removes, divided by the stepover. Both compare with `min_region_cut_length_mm`. No new dial.
- Two readers: the F-038 forecast (`clearing.rs`, `clear_one_region`) and the run filter in `contour_rounds`.
- The rule acts only on remaining stock (`ctx.one_pass.on`). On fresh stock the worth is the line length.
- `contour_line_rings` builds the rings one time. The inline copy in the forecast is gone.

## Where the code differs from the design

1. Signature: the caller gives its line length and a slice of lines. A cell counts once over all rings of a region.
2. The forecast keeps the OPEN ring length and `contour_line_length` the CLOSED one, as before. One length would change
   results on fresh stock near the dial.
3. The worth counts in the forecast only when it reaches the dial. Wood and dry-run lengths are not added together.
4. The strip pass calls `contour_rounds` too. It keeps the length alone (design: `strip_pass` "Not changed").
5. The crescent control uses wood 1 mm x 1.6 mm from Z 7, not a crescent 0.5 mm wide. A 0.5 mm region has no contour line,
   so injection 3 could not turn that test red.
6. `toolpath_stats.rs` is not changed. Its text "a cut there is shorter than Min Region Cut Length" is true on both kinds
   of stock. A text about little wood would be false on fresh stock.
7. No advisor tool exists in this session, so I did not call one.

## Measurements

Job: a copy of the Wanaka project with the face, the 18 mm bulk rough and "Back rest 6 mm (cavity, hollow, lakes, pockets)",
resolution 0.2 mm. "Before" is `cli_r23`, "after" is the tree of this report.

| 6 mm rest operation | before | after |
|---|---|---|
| Time, machine of the project (`nc-time`) | 18:23 | 19:38 (+75 s) |
| Time, built-in preset (`nc-time`) | 21:49 | 23:21 (+92 s) |
| Feed distance | 32504 mm | 34343 mm |
| Rapid distance | 6344 mm | 7757 mm |
| Entries (from a retract to the next) | 35 | 42 |
| Collisions, rapid collisions | 0, 0 | 0, 0 |
| Deepest sample in the class "cleanup" | 6.00 mm | 6.01 mm |

The G-code of the face and of the 18 mm bulk rough is byte-identical.

### The wood

I replayed both programs with flat discs on a 0.2 mm height grid. After the change the block holds 1168 mm3 less wood at some
places and 19 mm3 more at others. The design estimated 993 to 1102 mm3. X and Y are in the G-code frame.

| Hollow | Extra wood | Floor after | Cut |
|---|---|---|---|
| X159..170 Y162..174 | 343 mm3 | Z11.45 | new entry |
| X425..436 Y59..70 | 341 mm3 | Z11.73 | new entry |
| X451..460 Y139..149 | 262 mm3 | Z12.45 | new entry |
| X132..140 Y133..146 | 79 mm3 | Z7.18 | new entry |
| X316..325 Y84..98 | 73 mm3 | Z7.37 | inside a present entry |
| X119..129 Y87..95 | 62 mm3 | Z7.39 | inside a present entry |

The deepest step in a new hollow is 4.5 mm. One Depth/Pass is 6.0 mm.

### Where the 75 s goes (machine of the project)

I took entries out of the "after" program and timed the whole file again.

| Part | Time |
|---|---|
| The four new hollow entries | 33 s |
| The two displaced cuts | 17 s |
| The rest: the two hollows inside present entries, and a changed order of regions | 27 s |

The parts overlap by 2 s. By the time of each entry, the two inside hollows are about 21 s of the last row [estimate].

**The two displaced cuts.** They start at X492.8 Y152.9 (152 mm3) and X387.4 Y233.4 (204 mm3). At the end of the operation the
stock at both places is the same as before, to 0.2 mm3. Before, the long last cut at Z8.25 took this wood. The rule reads the
wood that stands at that moment. It does not know that a later cut takes it.

**Cuts with almost no wood.** The entry at X266.8 Y289.5 removes 0.13 mm3 in 32 mm of feed. It was not a separate entry before.
I did not find its origin. Four other such entries exist before and after.

### Findings that move

- The depth advisory of the class "cleanup" goes from 4.54 mm (limit 3.79 mm) to 6.01 mm (limit 4.78 mm). The new sample is in
  the displaced cut at X492.8 Y152.9, not in a hollow. It is 0.01 mm over one Depth/Pass. It does not stop an export.
- Left stock: 356 places with 682.6 mm2 become 393 places with 666.2 mm2.
- Thin, tall wood: 4 places before and after. The place at X321 Y89.6 grows from 3.6 mm to 4.0 mm tall.

### Gate programs

After step 1 and after step 2, 22 of 22 are byte-identical to `g_r23`. No gate program holds a cut of the new rule, so they
do not test it on a real job.

## Decision for the lead

1. **Accept +75 s.** About 54 s of it cuts the hollows [estimate]. This needs a new limit from the operator.
2. **Remove the displaced cuts first (my recommendation).** The operation then takes about 58 s more [estimate], which is just
   under the limit. The rule must then not count wood that a later region of the same plan takes. That is a design change,
   because the forecast of a region does not see the later regions.
3. Drop the stage.

The full program can differ: a later operation can save time where the hollow is now empty. I did not measure that.

## Injections

Each file was saved outside the repository first. `cmp` proved each restore.

| Injection | Red test |
|---|---|
| 1. The worth is the line length | `a_pocket_with_a_short_line_and_much_wood_is_cut_row34` (wood stands at Z 10.00) |
| 2. Only the forecast uses the worth | the same test (Z 10.00) |
| 3. Count each cell of the disc, with no stock test | `a_thin_crescent_stays_dropped_row34` (stands at Z 0.50) |

## Moved expectations

`the_forecast_reads_a_slot_region_in_its_own_frame_p44`: old: the square pocket stays, more than 9 mm tall, and the record says
`ShortForecast`. New: this test makes no claim about the pocket. The pocket test claims that it is cut; the crescent control
holds the text assertion. Reason: section 4 of the design. No golden value moved.

## Tests run on the final code

- Core `--lib` (`research,test-support`): `3131 passed; 8 failed; 16 ignored`. The 8 are the known reds: `_p43`, `_p44` (the slot),
  four `planner_sim_dexel_parity_*`, `column_deviations_pointwise_against_flat_model`, `the_envelope_meets_its_time_budget`.
- 12 test files of `adaptive3d`: 8 green. Red, all known: `d55` (1), `k5_centrecut` (1), `a_rough_takes_one_pass_per_layer` (1),
  `adaptive3d_emission_byte_parity` (5). The failure texts equal those after step 1.
- The base texts come from the logs of row 43. I did not run the committed tree.
- `rustfmt --check`: clean on the five changed Rust files. `adaptive3d/CLAUDE.md`: 3989 characters.

## Tests not run, because of the stop

viz `--lib`, mcp, cli, clippy, and the other test files that read the dial (`adaptive3d_entry_coalescing_f038`,
`adaptive3d_planner_never_ahead_of_emitted_path`, `adaptive3d_boundary_clip_leaves_no_phantom_stock_g_boundaryphantom`).
I also did not compare the floor of each hollow with the model. The program has no new collision and no new kind of finding.

## Open points

- `adaptive3d/mod.rs:279-286` has a stale doc ("GeodesicAdaptive strategy only", "Default 5.0 mm"). It is not my file.
- The open and closed ring lengths of the forecast and of `contour_line_length` still differ.

## Evidence

`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/34s1/`: `before/`, `after/`, `replay/` (`replay.c`, `cmp.py`, `remove.py`), `logs/`.

## Lead check, 2026-12-28

**Decision: accepted with +75 s.** The operator's rule of 2026-12-28: added time that cuts wood is accepted; ask only when a job gets much longer.
The limit of 60 s was the lead's own. The two displaced cuts (17 s) stay: they are row 52, parked, because a repair changes the plan order.
I read the diff and corrected the stale doc of `Adaptive3dLinking::min_region_cut_length_mm` in `adaptive3d/mod.rs`.

The complete Wanaka program (copy, 18 operations, 0.2 mm cell), `cli_r23` against this code:

| Operation | Before | After |
|---|---|---|
| Back rest 6 mm | 1101.2 s | 1176.4 s (+75.1) |
| Lake outline channel 6 mm | 276.8 s | 271.1 s (-5.7) |
| Lake pocket 2 mm, 11 lakes | 3672.0 s | 3680.5 s (+8.5) |
| **Complete program** | **29,327 s** | **29,405 s (+77.6 s, 0.3 %)** |

- Collisions 0 and rapid collisions 0. The findings are the same in number (38 to act on, 115 notes). Only the depth advisory of the class
  "cleanup" moves (4.54 to 6.01 mm). The programs of the setups "1b Clamp ring" and "3 Front" are byte-identical.
- **No cut in the model.** I compared the replayed stock with the back model on a 0.2 mm grid: 1 of 11,845 new cells is more than 0.02 mm
  under it (0.195 mm), on the edge of a 4.4 mm wall. The median is 0.04 mm over the model.
- My full check (`s34a`, against `r23`): clippy 0, fmt 0, demo 0, 22 programs with equal motion, 200 named tests, viz 1801, cli 130, mcp 43.
  One red that no list names: `entry_plunge_count_bounded_by_terrain_area_f038`. It is red on the HEAD source too, with the same numbers
  (197 entries without the filter, 178 with it), so it is not from this stage. It goes to the green plan.
