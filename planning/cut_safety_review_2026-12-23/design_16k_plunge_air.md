# Design 16k: a straight plunge does not feed through its own cut

Date 2026-12-26. Base: HEAD `affd71440` plus the uncommitted diff of rows 15c/15e/17. Marks: [C] read in the code, [M] measured, [I] inferred.
Measured data: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/design16k/` (scripts, rewritten programs).
Paths below start at `crates/rs_cam_core/`.

## 1. Recommendation

1. Do it. With the lower plunge of row 17, the row returns 10.2 s of the 11.0 s that the 3 mm pocket loses [M].
2. The owner is the entry-descent split pass (`optimize_entry_descents_with_provenance`), not `rapid_to_entry_top`.
3. The proof is the tool's own vertical path at the same XY, not a stock read. It has no cell error.
4. The air move is a rapid. It stops `MACHINED_GROUND_CLEARANCE_MM` (0.5 mm) above the lowest proved Z.
5. A time rule refuses each split that is not shorter. No proof, or no gain: the program stays as it is today.

## 2. The design

### 2.1 The proof: `SweptColumns` (new file `src/dressup/swept_column.rs`, `pub(crate)`)

For each XY it holds one Z interval `[lo, hi]` that the tool went through at exactly that XY.
At each Z of the interval the whole tool (cutter, shank, holder) was there. A second pass meets nothing.

- `record(&mut self, emitted: &Move)`: call it once for each EMITTED move, in order.
- `floor_below(&self, x, y, z) -> Option<f64>`: the proved floor, `Some(lo)` only when `lo < z <= hi`.

Rules of `record`:

- Only `MoveType::Linear` and `MoveType::Rapid` with the same XY at both ends (`XY_EPS_MM`) count.
  **SAFETY: a full-circle arc also ends at its start XY. It is not a vertical move. Never count an arc.**
- Two events can set or lower `lo`:
  a fed vertical move down, or a move straight up that starts at the end of a cutting move.
- A rapid down never lowers `lo`. A rapid is not a proof of its own floor.
- An interval that touches or overlaps the old one joins it. Any other interval replaces the old one.
- The key is the XY rounded to `XY_EPS_MM`. Two points on two sides of a key limit give no proof, the safe result.

### 2.2 The split pass (`src/dressup/mod.rs`)

`optimize_entry_descents_with_provenance` and `optimize_entry_descents_annotated` change:

- New parameter `timing: Option<&LinkKinematics>`.
- The returned count becomes `EntrySplitReport { splits: usize, read_timing: bool }`.
- The pass owns one `SweptColumns` and calls `record` for each move that it pushes.

For a rapid that ends at `(x, y, rapid_z)`, with a `Linear` `EntryPlunge` or `EntryApproach` next at the same XY:

1. `stock_z` = today's `entry_split_z(..)`, only when `column_already_cut` is false.
2. `own_z` = `floor_below(x, y, rapid_z) + MACHINED_GROUND_CLEARANCE_MM`.
   Keep it only when `own_z <= rapid_z - MIN_SPLIT_MM` and `own_z > plunge.target.z`.
3. If `own_z` is lower than `stock_z` (or `stock_z` is `None`), ask the time rule (2.3). Yes: the target is `own_z`.
4. In each other case the target is `stock_z`, as today.

To write `own_z`: if the incoming rapid is itself vertical and goes down, lower its target in place (no added stop).
Otherwise push one `Rapid`, `MoveIntent::Linking`, as the pass does today.

The SAFETY rule G-PECKSPLIT stays: `column_already_cut` still forbids the STOCK ceiling. It does not forbid `own_z`.
The rest-ramp arm (`RestEntryRamp`) keeps its gate of today and never reads `own_z`.

### 2.3 The time rule (`src/machine/kinematics.rs`, beside `retract_saves_time`)
`lower_rapid_saves_time(before: &[Move], after: &[Move], timing: &LinkKinematics) -> bool`

- It times the two forms of the same descent with `compute_cycle_time`, rest to rest.
- It returns true only when `after` is SHORTER. A tie keeps the form of today, as in `retract_saves_time`.
- With `timing` = `None`, the pass can lower a rapid that exists. It never inserts one.

Reason: the time model makes a full stop beside each rapid (`junction_velocity`) [C].
Without this rule three 3D Rough jobs become 0.05 to 0.49 s slower [M].

### 2.4 Stale results after a machine edit
The emitted program now depends on the kinematics where the time rule had a choice.
- Add `entry_split_read_timing: bool` to `ToolpathStats`. The session sets it from `EntrySplitReport::read_timing`.
- `drop_link_readers_if_moved` (`src/session/mutation/config.rs`) also drops a result with this flag.
- Do not change `Capabilities::reads_link_kinematics`. It is a property of the operation; this is a fact of one result.

### 2.5 What is deleted, and what is not added
- Deleted: the rule "a rapid in a column that this op cut is never lowered", in the code and in the two doc texts
  of the pass, and the `usize` count return.
- No new constant, no new `MoveIntent`, no change of a feed or an RPM.
- `rapid_to_entry_top`, `emit_stock_aware_plunge` and `OwnStockReplay` do not change.

## 3. Edit list
Order against other rows: **row 5d first**, or hold the gate of step 7 (no new `project.rapid_collision` line).
Start only after the lead commits the diff of rows 15c/15e/17.

| Step | Edit | Gate |
|---|---|---|
| 1 | `swept_column.rs` with unit tests: seed, join, replace, arc refused, rapid down does not lower `lo`, `hi < z` gives `None` | `--lib swept_column` |
| 2 | `lower_rapid_saves_time` with unit tests on both sides of the break-even (section E4) | `--lib lower_rapid` |
| 3 | The pass, the report type, the two session calls (`session/compute.rs`, `session/compute/max_depth.rs`, each with `self.context.link_kinematics.as_ref()`), the call in `session/compute/tests.rs`, and the test callers in section 6 | `--test a_peck_ladder_is_never_split_into_a_rapid_into_stock_g_pecksplit`, `--test no_rapid_ends_below_the_stock_bottom_g_boardrapid` |
| 4 | The new sentry (section 4), then its injections | the sentry; each injection is red |
| 5 | The stats flag and the stale rule; extend `a_machine_edit_stales_the_link_readers_b7` | that test |
| 6 | Doc texts of the pass, `dressup/CLAUDE.md` (under 4,000 characters; it has 3,997 now), the planning note, the QUEUE row | `wc -c` |
| 7 | Core `--lib`, viz `--lib`, mcp, clippy; then the lead rebuilds the CLI and repeats table E1 | no job slower, no new `project.rapid_collision` line |

## 4. The sentry
`tests/a_rapid_goes_down_only_through_its_own_column_g_plungeair.rs`

Jobs (small, flat bit, entry none): Pocket contour with 3 levels, Pocket zigzag, Profile single loop, Profile with
tabs, Trace, Pocket with a boundary clip, a through cut below the stock bottom, and a 3D Rough peck ladder.

Asserts on the emitted moves:

- A1. An independent exact height-map replay (cell 0.1 mm, limit 0.02 mm, the method of `rep.py`) finds 0 rapids in wood.
  It must not call `SweptColumns`.
- A2. Each rapid that ends below the stock top ends at least `MACHINED_GROUND_CLEARANCE_MM` above the lowest Z that
  the program fed to at that XY before.
- A3. Each 2.5D job lowers at least one rapid. This stops an empty pass.
- A4. The first descent at each new XY is move for move the descent of today (stock top + `PLUNGE_CLEARANCE_MM`).
- A5. The cycle time of each job is not longer than its input to the pass, split as today. Put A5 in `--lib` (`dressup/tests.rs`).

Injections (each must go red):

| | Injection | Red |
|---|---|---|
| I1 | `own_z` from the next planned depth in place of the proved `lo` | A1, A2 |
| I2 | Clearance -0.3 (the replay finds 72 of 96 rapids in wood on the 3 mm pocket [M]) | A1, A2 |
| I3 | Clearance 0 (the replay finds 0 [M], so A2 must catch it) | A2 |
| I4 | XY match widened to the tool radius | A1 |
| I5 | `floor_below` ignores `hi` | A1 or the unit test |
| I6 | A full-circle arc counts as vertical | the unit test |
| I7 | `column_already_cut` rapids use the stock ceiling | G-PECKSPLIT test |
| I8 | The time rule always returns true | A5 on the 3D Rough job (choose a job where section E1 shows a refusal) |

## 5. Stop rules

- Stop if a stage after the pass removes, reorders or moves an XY move. The proof holds only for the final order.
  Today only the obstacle backstop and feed stages follow [C]. The backstop can drop a stretch: test that case.
- Stop if the replay finds one rapid in wood. Do not raise the clearance to hide it.
- Stop if a job of table E1 becomes slower, or if a job gets a new `project.rapid_collision` line.
- Stop if a golden moves for another reason than "a rapid is lower or new, the plunge after it is shorter".
- Do not extend the proof to a near XY, to a stock read, or to the first pass. Those are other rows.

## 6. Tests and goldens that can move

- Signature only: `an_entry_ramp_follows_the_arc_g_rampchord`, `descent_resolution_stability_am10`,
  `entry_descent_profile_b2`, `every_op_states_its_entry_contract_k4`, `a_rest_entry_over_cleared_stock_takes_no_ramp_r2`,
  `unified_finish_tapered_end_to_end_m21`, `a_lifted_link_lands_as_an_entry_b20`, `isoclip_entry_ramp_g_isoclipentry`,
  `adaptive3d_entry_stock_aware`, `frozen_snapshot_regeneration_s4`, `transform_provenance_fingerprints`, G-PECKSPLIT.
  These files name the pass [C]. I did not open each call.
- Value, expected [I]: move hashes and counts where an op has two or more levels at one XY: `param_sweep`,
  `every_op_conforms_w4`, `op_golden_g_opgolden.toml`, `perf_golden_depth_fingerprints.json`,
  `retime_respects_no_kinematics_n7`, `air_ladder_emitted_z_levels_g_airladder`. I did not run them.
- Rule: `a_machine_edit_stales_the_link_readers_b7` asserts that a kinematics edit keeps the Pocket [C].
  With two levels the Pocket now goes stale, and that is correct. Keep a one-level Pocket as the control.

## Evidence (for the lead)

### E1. Seconds, jobs of table 6.1 in `design_17_plunge_feeds.md` [M, `secs.py`, `run2.py`]

"Moved" is the count of lowered descents. "Refused" is the count that the time rule keeps as today.

| Job | Now, s | Lower plunge, s | 16k at the plunge now (moved, refused) | 16k at the lower plunge (moved, refused) | Both, s |
|---|---|---|---|---|---|
| pocket 3 straight | 417.3 | 428.3 | -2.86 (72, 0) | -10.22 (72, 0) | 418.1 |
| pocket 6 straight | 102.2 | 103.9 | -0.36 (12, 0) | -1.08 (12, 0) | 102.9 |
| profile 3 straight | 27.7 | 29.8 | -0.35 (3, 0) | -2.21 (3, 0) | 27.6 |
| profile 6 straight | 14.4 | 15.0 | -0.22 (1, 0) | -0.69 (1, 0) | 14.3 |
| 3D rough 3 straight | 561.5 | 563.0 | -0.05 (2, 0) | -0.10 (2, 0) | 562.9 |
| 3D rough 6 straight | 150.8 | 152.0 | -0.03 (1, 1) | -0.05 (1, 1) | 152.0 |
| 3D rough 18 straight | 158.3 | 158.3 (ruling 4) | -0.07 (2, 7) | not applicable | 158.3 |
| 3D rough 3 helix | 575.3 | 575.5 | -0.02 (1, 1) | -0.08 (1, 1) | 575.5 |
| drill 3, drill 6 | 21.9, 21.7 | 23.1, 22.1 | 0 | 0 | 23.1, 22.1 |

The two pocket ramp, two profile ramp, two 3D rough helix (6, 18), pocket 18 and profile 18 jobs do not change.
16k makes no job slower. With both rows, pocket 3 is 0.8 s, pocket 6 is 0.7 s and the 3D rough 3 and 6 straight jobs are
1.4 s and 1.2 s above "now". In the pockets design 17 gives 3.3 s and 1.0 s to wood, so the rest is wood. In 3D Rough a
part is air at XY points with no proof; this row does not win that back.
Accuracy: `secs.py` is a port of the repository time model. It gives the known total to 0.01 s for the 18 jobs that are
not drills. The two drill jobs read 1.44 s high; 16k changes nothing there.

### E2. Which operations are in the row (question 1)

The pass runs for each operation, so no door needs its own code [C]. The proof selects the descents, clip re-entries too.
Counts at a plunge of 1080 mm/min, 3 mm bit [M, `more.py`]; the pocket and rough rows are from `air.py`:

| Job | Descents | mm fed | Proved | Moved | mm to rapid | Not proved, mm | Seconds |
|---|---|---|---|---|---|---|---|
| pocket 3 contour | 96 | 552.0 | 72 | 72 | 324.0 | 84.0 | E1 |
| profile 3 | 4 | 105.5 | 3 | 3 | 96.0 | 3.5 | E1 |
| 3D rough 3, peck ladder | 160 | 196.1 | 66 | 2 | 3.3 | 122.4 | E1 |
| zigzag, or pocket pattern zigzag | 192 | 1104.0 | 144 | 144 | 648.0 | 168.0 | -20.45 |
| pocket with boundary clip | 16 | 92.0 | 12 | 12 | 54.0 | 14.0 | -1.70 |
| trace, 3 levels | 3 | 67.0 | 2 | 2 | 61.0 | 3.0 | -1.77 |
| profile with 4 tabs | 12 | 115.5 | 7 | 3 | 96.0 | 5.5 | -2.80 |
| face, one way | 134 | 469.0 | 67 | 67 | 167.5 | 201.0 | -5.29 |
| project curve on a wave | 24 | 390.7 | 18 | 18 | 351.0 | 12.8 | -10.39 |
| 2D Adaptive | 189 | 397.0 | 145 | 6 | 18.0 | 87.5 | -0.57 |
| 2D Adaptive, `slot_clearing` | 2112 | 3289.0 | 1792 | 99 | 297.0 | 438.6 | -9.37 |
| waterline | 34 | 287.0 | 6 | 6 | 65.2 | 214.2 | -2.06 |
| parallel finish | 1 | 9.0 | 0 | 0 | 0 | 9.0 | 0 |

- Out, by the proof: the first pass, a level that starts at a new XY, most 3D finish entries, most peck steps.
- Out, by type: drills (intent `Drilling`; they have `PECK_REENTRY_CLEARANCE_MM` already), a tab step-down (a feed
  with no rapid before it), ramps and helices of the entry pass.
- 2D Adaptive already has `stock_aware_plunge`, so little remains.
- The premise "about 2 mm over the stock" is not correct for a single loop. Passes 2 to 4 of `profile_3_plunge_now.nc`
  feed down from Z29.500, because `column_already_cut` refuses the split [M][C]. That air is worse, and this row removes it.

### E3. The hazards (question 2)

A feed through the air at the plunge rate is the safe form of today; it is the cost that this row removes.
No other named feed exists for this air, and a new one needs a derivation. A rapid is correct only with a full proof.

| Wood or body that a stock read can miss | Answer |
|---|---|
| Sliver at the rim, narrower than a cell | The rim of the same tool was at this Z and XY. No cell is read |
| Tab | A tab stands where the tool did not go. The column above a tab has a higher `lo` |
| Remaining stock, clamp, fixture | The tool went through the column in this operation. No proof from an earlier operation is used |
| Board below the stock (G-BOARDRAPID) | Only a depth that this operation fed to counts. The independent judge of that test uses the same rule [I] |
| Shank and holder | They were at the same Z at the same XY |
| Lost Z step | `MACHINED_GROUND_CLEARANCE_MM` = 0.5, operator ruling 2026-11-27, `src/toolpath.rs` [C] |
| Chips packed in the groove | Not proved by any read. The precedent is the peck drill: a rapid to 0.5 mm above the hole floor [C] |
| Tool deflection leaves the wall proud | The retract of the same pass already moves up the same wall as a rapid [C] |

Exact replay at the lower plunge [M, `rep.py`]: 0 rapids in wood, before and after, for pocket 3 (96 rapids, 72 now below
the top), pocket 6, profile 3, profile 6, zigzag (192, 144), pocket with boundary (183, 12), trace and profile with tabs.
Not replayed: 3D Rough, project curve, waterline, 2D Adaptive and face. The sentry must cover 3D Rough.
Cost of the safe move: 100 mm of air that stays at 1080 mm/min costs at most 3.2 s against the 2500 mm/min Z rapid.
So the not-proved 84 mm of pocket 3 cost at most 2.7 s, and part of that is wood.

### E4. Break-even of an inserted rapid [I, calculated with `air2.py`]

An inserted rapid pays when `m * (1/vf - 1/vr) > vr/a`, with vr = 2500 mm/min and a = 550 mm/s2.
That is about 2.4 mm at 1080, 8.6 mm at 1828 and 20 mm at 2162 mm/min. To lower an existing rapid always pays if vf < vr.

### E5. The first pass (question 3)

No column exists at the first pass, so its rapid stays at the stock top + `PLUNGE_CLEARANCE_MM` (2.0). A4 holds this.
Related weakness, **not in this row**: `OwnStockReplay::new` makes a prism at the NOMINAL top when there is no earlier
stock, and `rapid_to_entry_top` treats that read as measured. The default ramp and the 3D Rough peck thus start
0.5 mm over a nominal top (`Z0.500` in the programs) [C][M]. I recommend a separate row.

### E6. Readers of the moves (question 5)
- No intent changes. A reader sees one more or one lower `Linking` rapid, and a shorter `EntryPlunge` or `EntryApproach`.
- Arc fit and segment merge run before the pass [C]. Spans follow through `mapping`; an in-place change needs no mapping.
- `entry_records` (`compute/catalog/entry_contract.rs`) joins runs over a same-XY rapid as `PeckLadder` [C].
  A single loop with an inserted rapid can change its record. Check K4 first.
- Feed modulation and the axis-rate cap run later and change only feeds. The choice of the time rule can then be off by
  a fraction of a second, never unsafe [I].
- Entry load checks read the fed moves. The wood per move is the same; the air part is shorter [I].
- `finish/surface_link.rs` costs a retract with `entry_split_z`. It does not know `own_z`, so its cost stays high: safe [I].
- Simulation: the live check exempts a rapid straight up, not a rapid down [C]. In a groove deeper than about 2.2 cells
  the high channel can read the wall as a hit, the fault of row 5d [I]. I did not count these lines.
  This is the reason for "5d first". Do not add an exemption to the check here.

### E7. Alternatives that I refuse
- Extend `rapid_to_entry_top` or `core_contact_top`: a cell read in a groove of the tool width sees the wall or needs an
  inner disc, and the inner disc misses a sliver at the rim. It also runs before the clips, on moves that can change.
- Entry none becomes `EntryStyle::Plunge` for all operations: the same read, and a change of all entry contracts.
- A faster feed in place of a rapid: no source for the number, and it keeps part of the loss.
- Follow-up, not in this row: `PECK_REENTRY_CLEARANCE_MM` and the local `PECK_CLEARANCE_MM` (`adaptive3d/path.rs`) have the
  same value and meaning as `MACHINED_GROUND_CLEARANCE_MM`. One owner is better.

## Lead rulings, 2026-12-26

1. Accepted: the owner is the split pass, and the proof is the tool's own vertical path at the same XY. No stock read.
2. 0.5 mm over a floor that can hold chips: accepted. It is `MACHINED_GROUND_CLEARANCE_MM`, an operator ruling of
   2026-11-27, and the peck drill uses the same distance over the floor of its hole. No question to the operator.
3. The time rule and the stale flag of 2.4: accepted. The B7 test keeps a one-level Pocket as its control.
4. Order: rows 15c, 15e, 17; then row 5d; then this row; then the app build. If row 5d stops, the lead decides on the
   gate of step 7.
5. The sentry also replays 2D Adaptive, face, project curve and waterline. The designer did not replay these.
6. Section E5 (the ramp and the 3D Rough peck start 0.5 mm over a NOMINAL stock top) becomes row 22. The stock can be
   thicker than its nominal size, so it is a safety question. Not part of this stage.
7. **Correction, after `fix_16k_22_report.md`.** The row of E3 "Shank and holder" is wrong, and the lead accepted it. The
   proof covers the position. It does not cover the wood: a holder does not cut, so its wood still stands. The row is
   parked. It lands after row 23, and only with these conditions:
   - No stock read. The rapid also stays at or above `T - flute length + MACHINED_GROUND_CLEARANCE_MM`, where `T` is the
     highest wood that can stand (the higher of the fresh stock top and the top of the prior stock). The shank and the
     holder are then above all wood. Below that Z the descent stays a feed, as today.
   - Row 23 has removed causes A and B (false lines), with a sentry for each. No new `project.rapid_collision` line then.
   - The strategy advisor runs the same split on each candidate. The limit of its test does not change.
   - The sentry gets a job with the shank and the holder in wood. The 2 untraced lines of `m2b_ball6` get a cause.
