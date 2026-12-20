# G-MAXDEPTH extra cuts: the link policy (design, 2026-12-20)

Status: design. No code is changed. Owner of the decisions: the lead.
Marks: [C] read in the code, [M] measured (file named), [I] inferred.

## 1. Recommendation (five lines)

1. Premise check first: the links are NOT the main cost. On the R3 tier the retracts, rapids and fed vertical legs are at most about 45 min of the 244.4 min of extra cuts; the fed moves the simulation calls "air" add 128.2 min (Evidence E1, E2).
2. Do two link stages: (S1) a hop cap that the machine kinematics give (no dial), (S2) a landing leg that feeds through air and plunges only the stock.
3. Predicted gain [I]: R3 tier 365.6 → about 348 to 353 min; R1 one-tier op 202.4 → about 191 min; R3 retracts 1 372 → about 230 to 400.
4. Do not do the ramp entry, the stepover join or a new run order: each saves less than 3 min or nothing (E5).
5. The large lever is the kernel (`finish/depth_steps.rs`): thin "air" engagement of the extra cuts. It needs its own measurement and design (Stage 0K, out of this design).

## 2. The decided design

### Rule L-CAP: the hop cap of the extra cuts comes from the kinematics

- Owner: a new pure function in `crates/rs_cam_core/src/machine/kinematics.rs`, next to `retract_link_time` (line 903) and `surface_link_time` (line 1005):

```rust
/// The longest XY hop at which a fed link can still be faster than a
/// retract link, for every hop whose two ends are at or above `z_low`.
/// `f64::INFINITY` when the fed speed is not below the rapid speed.
pub fn link_hop_bound_mm(
    z_low: f64,
    safe_z: f64,
    feed_rate_mm_min: f64,
    plunge_rate_mm_min: f64,
    lk: &LinkKinematics,
) -> f64
```

- The formula [I, to be proved by the unit test of Stage 1]:
  - `t_v = retract_link_time(p, p, safe_z, None, plunge_rate, ..)` with `p = (0, 0, z_low)`: the vertical part of a retract, with the whole descent at the plunge feed. `None` gives the slowest descent, so `t_v` is an upper bound for every hop.
  - `v_f = min(feed_rate, lk.max_feed_mm_min) / 60`, `v_r = lk.rapid_feed_mm_min / 60`, `a_xy` = the smaller of the X and Y accelerations of `lk.kinematics` (`acceleration_xyz_mm_s2`, else `acceleration_mm_s2`).
  - A rest-to-rest rapid of length `L` takes at most `L / v_r + v_r / a_xy`. A fed link of XY length `L` takes at least `L / v_f`.
  - Bound: `L* = (t_v + v_r / a_xy) / (1 / v_f - 1 / v_r)`.
- The caller: `link_extra_cuts` in `crates/rs_cam_core/src/session/compute/max_depth.rs`, lines 205-212 [C]. The new rule:
  - With a link ceiling AND `self.context.link_kinematics` = `Some(lk)`: `hookup_mm = link_hop_bound_mm(z_low, heights.retract_z, context.feed_rate, context.plunge_rate, lk)`. `z_low` = the lowest Z of the fed moves of `extra.toolpath`.
  - Else: `hookup_mm = 0.0` (each run retracts, as the `NoLink` rows do now).
  - The op dial `link_hookup_mm()` and `area_join_mm` no longer set the extra-cut cap. `area_join_mm` stays for the area grouping only (`max_depth.rs` line 96, `depth_steps.rs` `group_runs` line 613).
- Why this is safe: the cap only admits a candidate. The existing ladder in `relink_fragments_reading` (`finish/surface_link.rs` line 1274) still decides: `build_surface_link`, the boundary veto, `shape_under_ceiling` (Flush / Lifted / AboveSafeZ), the live-chain read, then the time test at lines 1609-1657 [C]. No new link shape exists. No link goes through stock that the ceiling reads.
- Why it loses no link: every link that the time test accepts has `L / v_f <= surface_t <= retract_t <= t_v + L / v_r + v_r / a_xy` [I], so its gap is at most `L*`.
- The product always has `Some(lk)`: `session/compute.rs` line 2901 sets `Some(self.machine.link_kinematics())` [C].

### Rule L-LAND: a landing leg plunges only through the stock

- Owner: `landing_at` (`finish/surface_link.rs` line 536) and `push_link_landing` (line 375) [C].
- Now [C]: a `LinkLanding::Plunge` leg goes from the clearance height (`MACHINED_GROUND_CLEARANCE_MM` = 0.5, `toolpath.rs` line 35, or `PLUNGE_CLEARANCE_MM` = 2.0, line 26) down to the entry, all at the plunge feed as one `EntryPlunge`.
- New: `landing_at` also returns the stock top at the entry, `z_stock = ceiling.required_tip_z(cutter, entry.x, entry.y)` (it reads it already). The leg splits at `z_split = clamp(z_stock + FLUSH_EPS_MM, entry.z, leg_start.z)` (`FLUSH_EPS_MM` = 0.15, line 524):
  - leg start → the point of the leg at `z_split`: `MoveIntent::Linking` at `feed_rate` (the same move a `Ride` landing makes, line 384);
  - that point → entry: `MoveIntent::EntryPlunge` at `plunge_rate`.
  - When `z_split >= leg_start.z - 1e-6` the leg stays one plunge.
- A sloped last edge (`shape_sloped_lift`) splits at the point of the edge where Z = `z_split`.
- Scope switch (the brief: option off = no change): a new field `RelinkParams::plunge_from: PlungeFrom` (`surface_link.rs` line 1014), `enum PlungeFrom { LegTop, StockTop }`. `FinishingLinkStage::params` (line 862) and every other literal set `LegTop`. Only `link_extra_cuts` sets `StockTop`, next to `relink.reorder = false` (`max_depth.rs` line 229). Open question O1 asks the operator to make `StockTop` the one rule for every op and delete the field.
- Why this is safe: above `required_tip_z` the profile-aware read finds no stock under the cutter; a `Ride` landing already feeds there at the cut feed (`landing_at` doc, lines 526-535) [C]. The live-chain read gives the stock after the earlier runs of the chain [C, `LiveChain` lines 299-331].

### What does not change

- `finish/depth_steps.rs` (the kernel, the levels, the order, the zigzag): no edit.
- The C1 door `put_before_the_finish` (`max_depth.rs` lines 291-339) and `optimize_entry_descents_annotated` (lines 259-266): no edit.
- Option Off: the stage does not run, so the toolpath is the same bit for bit. Every relink caller except `link_extra_cuts` keeps its cap and `PlungeFrom::LegTop`.

## 3. Edit list, in order

Each stage is one implementer. Wrap every cargo test in `timeout` and run it through `scripts/cargo_lane.sh`.

### Stage 1: L-CAP

Owned files: `crates/rs_cam_core/src/machine/kinematics.rs`, `crates/rs_cam_core/src/session/compute/max_depth.rs`, `crates/rs_cam_core/tests/a_finish_takes_depth_steps_through_the_session_g_maxdepth.rs`.

1. Add `link_hop_bound_mm` and its unit test `the_hop_bound_is_never_under_the_break_even`. The test finds the true break-even hop `L_true` by bisection on the integrator (`surface_link_time` of a straight fed line at `z_low` against `retract_link_time` with `None`) over a grid of `z_low`, feeds and both machine presets, and asserts `L_true <= L*`. It prints `L* / L_true`. Gate: `cargo test -p rs_cam_core -q --lib machine::kinematics`.
2. Change `hookup_mm` in `link_extra_cuts` (lines 205-212) as section 2 states. Update the doc of `link_extra_cuts` (lines 150-170). Gate: `--lib session::compute::max_depth`.
3. Replace S-HOP (`s_hop_two_areas_under_the_op_hookup_link_and_no_link_cuts_stock`, line 884) with S-KIN: two areas whose gap is over the op dial and under `L*`, at a depth where the retract is slower: the hop is a link, no link move cuts stock. Add a second case: a gap over `L*` retracts. Gate: `--test a_finish_takes_depth_steps_through_the_session_g_maxdepth`.
4. Gate the stage: `--test every_op_keeps_its_toolpath_g_opgolden`, `--test transform_provenance_fingerprints`, `--test a_link_reads_the_live_stock_g_livelink`, `--test a_finish_through_thick_stock_takes_depth_steps_g_maxdepth`, `--test a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth`, then `cargo test -p rs_cam_viz -q --lib` and `-p rs_cam_mcp -q`, then the full clippy line of the root `CLAUDE.md`.

### Stage 2: L-LAND

Owned files: `crates/rs_cam_core/src/finish/surface_link.rs`, `crates/rs_cam_core/src/session/compute/max_depth.rs`, every file with a `RelinkParams {` literal (37 sites in 16 files: `rg -l "RelinkParams \{" crates`), the session sentry above.

1. Add `PlungeFrom` and the field; set `LegTop` at the 37 literals. Gate: `cargo check` through the lane, then `--test every_op_keeps_its_toolpath_g_opgolden` (must not move).
2. Make `landing_at` return `(LinkLanding, z_stock)`; split the leg in `push_link_landing` and in the sloped arm when `plunge_from == StockTop`. Gate: `--test a_lifted_link_lands_as_an_entry_b20`, `--test a_lifted_link_slopes_from_its_ends_g_livelink`, `--lib finish::surface_link`.
3. Set `relink.plunge_from = PlungeFrom::StockTop` in `link_extra_cuts`. Add S-LAND to the session sentry (section 4). Gate: the session sentry, then the stage gate of Stage 1 item 4.

### Stage 3: the benchmark (the lead, or one implementer with no code edit)

1. Rebuild the release CLI from HEAD. Run the command of `planning/fixtures/nz_wanaka_wide/README.md` with `RUST_LOG=rs_cam_core::session::compute::max_depth=info` so `stderr` holds the line "max_depth: extra-cut stay-down linking" (`max_depth.rs` line 248).
2. Run the split script of Evidence E7 on the op 44 and op 45 G-code. Record the table of E2 again, the retract count, the rapid distance and `runtime_s` per op.
3. Compare with the predictions of section 4.

## 4. Sentries and injections

Sentry file: `crates/rs_cam_core/tests/a_finish_takes_depth_steps_through_the_session_g_maxdepth.rs`.

- S-KIN (Stage 1): see Stage 1 item 3.
- S-LAND (Stage 2): over the S-LIVE trench, each `EntryPlunge` of the extra cuts that follows a fed link is at most `FLUSH_EPS_MM` + one stock cell longer than the stock layer that the live chain shows at its entry; each move before it in the same leg is `Linking`; no `Linking` move removes stock in the simulation.
- S-RULE (`s_rule_no_chain_meets_more_than_d_and_the_finish_alone_does`, line 568) stays green: no layer over `d`.
- Unit: `the_hop_bound_is_never_under_the_break_even` in `machine/kinematics.rs`.
- Goldens with the option off: `every_op_keeps_its_toolpath_g_opgolden`, `transform_provenance_fingerprints`: no change.

Injections that must go red (the implementer runs each, records the red test, then reverts):

| # | Injection | Red test |
|---|---|---|
| I1 | `max_depth.rs`: put back `own.max(area_join_mm)` for `hookup_mm` | S-KIN |
| I2 | `link_hop_bound_mm`: pass `Some(z_low + 0.5 * (safe_z - z_low))` in place of `None` (a faster descent, a smaller bound) | `the_hop_bound_is_never_under_the_break_even` |
| I3 | `push_link_landing`: split at `entry.z` (the whole leg at the cut feed) | S-LAND, `a_lifted_link_lands_as_an_entry_b20` |
| I4 | `push_link_landing`: ignore `StockTop` (the whole leg plunges) | S-LAND |
| I5 | `FinishingLinkStage::params`: set `StockTop` | `every_op_keeps_its_toolpath_g_opgolden` |
| I6 | `link_hop_bound_mm`: return `f64::INFINITY` and delete the time test arm at `surface_link.rs` lines 1609-1657 for the extra cuts | S-KIN second case (a gap over `L*` retracts) |

Predictions for Stage 3 [I, from E3 and E4]:

| Quantity | Now [M] | After S1 | After S1 + S2 |
|---|---|---|---|
| op 44 (R3 tier) `runtime_s` / 60 | 365.6 | 351 to 355 | 348 to 353 |
| op 44 rapid mm (E7 script) | 58 280 | 25 000 to 35 000 | same as S1 |
| op 44 retracts in the extra cuts | 1 372 | 230 to 400 | same as S1 |
| `c_r1only` op 45 / 60 | 202.4 | 202 | 191 to 193 |

## 5. Stop rules

- Stop and report when a golden moves with the option off, when S-RULE goes red, or when the simulation gives a collision or a rapid collision.
- Stop and report when the R3 time or the retract count does not fall in Stage 3. Do not tune a number to make it fall.
- Stop when `link_ms` in the log line grows so much that the generation of op 44 takes longer than before by more than the time it saves. Report the two numbers.
- Do not edit `finish/depth_steps.rs`. The air lever needs its own design (Stage 0K).
- Do not add a dial. Do not add a constant that no source gives.
- Do not commit.

## 6. Open questions for the operator

- O1. Make L-LAND the one landing rule of every finishing link (delete `PlungeFrom`)? The finish paths of other ops then move (shorter plunges, faster). Memory note "finish paths may move" allows it without a ruling if no flag is added and it is faster; the brief asks for option-off bit for bit, so this design scopes it.
- O2. L-LAND feeds at the cut feed down to 0.15 mm over the stock that the model shows. The 0.5 mm clearance exists "in case we lose a step" (ruling 2026-11-27, `toolpath.rs` line 31). Is a feed (not a plunge) through that 0.5 mm acceptable?
- O3. The time test costs the landing of a lifted link at the cut feed, not at the plunge feed (`costed.push(entry)` at `surface_link.rs` line 1612, priced by `surface_link_time` at `feed_rate`). After L-LAND the error is small. Fix it for every op (paths of other ops can move)?
- O4. Climb against conventional on reversed runs: the 2026-12-09 ruling stands. No new question.
- O5. The lever with the most time is the "air" of the extra cuts (E1). Commission the kernel measurement Stage 0K and its design?

## Evidence (for the lead)

### E1. The premise: where the 244.4 min of the R3 extra cuts go

From `planning/rivmap_block_job/wide_finish_sweep_2026-12-19/RESULTS.md` and the sweep output `~/.cache/rs_cam_wide/sweep/a/<variant>/summary.json` (min and moves: `per_toolpath[].runtime_s`, `move_count`; air: setup totals) [M]. The fed mm and rapid mm columns come from the E7 script on the op G-code [M]:

| Variant | op 44 min | op 44 moves | op 44 fed mm | op 44 rapid mm | setup air min |
|---|---|---|---|---|---|
| `a_base` (auto, d = 0.8) | 365.6 | 526 192 | 415 889 | 58 280 | 262.1 |
| `a_t0off` | 121.2 | 185 572 | 155 369 | 3 898 | 133.9 |
| `a_t0md2` | 178.4 | 263 149 | not measured | not measured | 163.7 |
| `a_t0md3` | 143.2 | 212 435 | not measured | not measured | 145.1 |

- `a_base` and `a_t0off` differ only in op 44 (RESULTS.md lines 101-102). So the air time of the extra cuts is 262.1 - 133.9 = 128.2 min, 52 % of 244.4 min [M]. "Setup air min" = `total_runtime_s x air_cut_pct_of_total_runtime / 100 / 60`. The air class is a cutting sample with `radial_woc_fraction < AIR_CUT_RADIAL_WOC_FRACTION` = 0.02 (`stock/simulation_cut.rs` lines 291, 322-331; summed in `stock/simulation_cut/accumulate.rs` line 137) [C]. It counts fed moves only.
- R1 (`c_r1only` against `d_r1only_off`, `~/.cache/rs_cam_wide/sweep/{c,d}/`): +88.8 min, of which air +55.2 min (97.0 - 41.8), 62 % [M].
- The dial `d` is the first lever: 3 mm instead of auto 0.8 mm saves 222.4 min (RESULTS.md Findings 1, runner-up `d_t0md3_f1680`) [M]. That is the operator's ruling, not this design.
- RESULTS.md Finding 1 says "most of the extra time is air and links". The split below shows that the links are the smaller part.

### E2. The split of the extra-cut moves (G-code)

Script: E7. Input: `a_base_b_T43.nc` lines 5-526 200 (op 44); the first 340 620 moves are the extra cuts, because the semantic item `Scallop` of `tp_44_*.json` starts at move 340 620 [M]. Time model: each move rest to rest; a feed at its G-code `F`; a rapid at the axis limits of `nz_wanaka_wide_r3_r1_auto.toml` lines 65-75 (max rate 10 000 / 10 000 / 1 500 mm/min, accel 700 / 700 / 320 mm/s²). The model gives 228.0 min against the measured 244.4 min.

| op 44 extra cuts (R3) | moves | mm | model min |
|---|---|---|---|
| fed, surface (abs dz <= dxy) | 313 537 | 242 986 | 178.84 |
| fed, steep down / up | 4 356 / 4 404 | 3 001 / 3 121 | 2.34 / 2.41 |
| fed, vertical down (plunges) | 8 378 | 7 768 | 11.39 |
| fed, vertical up (link rises) | 5 830 | 3 906 | 4.06 |
| rapid Z up (retracts) | 1 371 | 15 421 | 12.07 |
| rapid Z down | 1 372 | 12 576 | 10.17 |
| rapid XY at safe Z | 1 372 | 26 503 | 6.68 |

| op 45 extra cuts (R1, `c_r1only`, first 249 151 moves) | moves | mm | model min |
|---|---|---|---|
| fed, surface | 223 352 | 114 019 | 49.12 |
| fed, steep down / up | 7 652 / 7 996 | 3 360 / 3 629 | 3.28 / 2.56 |
| fed, vertical down | 5 363 | 3 435 | 14.31 |
| fed, vertical up | 4 651 | 2 786 | 2.98 |
| rapid Z up / Z down / XY | 45 / 46 / 46 | 526 / 431 / 5 790 | 0.41 / 0.35 / 0.72 |

The finish tails match the off runs within 0.2 % (op 44 tail fed 152 712 mm against 152 972 mm in `a_t0off`), so the cut point is right [M].

The vertical-down feeds by the move before them [M, E7 `plunge.py`]:

| Kind | R3 count / mm / min | R1 count / mm / min |
|---|---|---|
| after a rapid down (retract entry) | 1 372 / 2 827 / 4.14 | 46 / 102 / 0.43 |
| after a fed link (landing of a lifted link) | about 7 006 / 4 941 / 7.25 | about 5 317 / 3 333 / 13.89 |

- A retract entry plunges 2.06 mm on average (R3): the `PLUNGE_CLEARANCE_MM` = 2.0 over the snapshot top (`dressup/mod.rs` `entry_split_z`, lines 1066-1140) [C, M].
- A landing plunges 0.70 mm (R3) and 0.63 mm (R1) on average. The clearance over machined ground is 0.5 mm [C]. So about 70 to 80 % of each landing plunge is in air [I].

### E3. Retract hops (R3) and the L-CAP prediction

XY length of the 1 372 retract hops of op 44 [M, E7]: 6-12 mm: 771; 12-24: 374; 24-48: 153; 48-96: 45; over 96: 29. None is at or below 6 mm: the cap now is `max(intra_pass_hookup_mm 3.0, 6 mm diameter + 0 stepover)` = 6 mm (`max_depth.rs` lines 96, 205-212; TOML op 44) [C, I].

- One retract costs 1.45 s in the model ((12.07 + 10.17 + 6.68 + 4.14) min / 1 372) [M].
- A lifted link of hop `L` costs about `L / 22.75 mm/s` plus about 0.15 s of rise and landing [I]. Break-even near `L` = 29 mm [I].
- Gain if the ceiling admits each hop under 24 mm: 771 x (1.45 - 0.55) s + 374 x (1.45 - 0.94) s = 11.6 + 3.2 = about 14.7 min [I]. A hop that `AboveSafeZ` or the boundary refuses stays a retract, so 10 to 15 min is the range.
- `L*` for op 44 [I]: `z_low` 12.55 (semantic `z_min` of op 44), safe Z 31.0, feed 1 365, plunge 682. `t_v` = 0.82 s up + 1.66 s plunge = 2.48 s; `v_r / a_xy` = 166.7 / 700 = 0.24 s; `L*` = 2.72 / (1 / 22.75 - 1 / 166.7) = about 72 mm. About 1 300 hops become candidates. The drop-cutter work grows; the log line gives `link_ms`.
- R1: 46 retracts, all over 24 mm; its dial is 40 mm already. L-CAP gives under 1 min [I].

### E4. The L-LAND prediction

- R3: 7.25 min x (0.5 / 0.70) x (1 - 682 / 1 365) = about 2.6 min [I].
- R1: 13.89 min x (0.5 / 0.63) x (1 - 240 / 3 657) = about 10.3 min [I]. The R1 plunge feed 240 against the feed 3 657 makes this the largest link lever of the R1.

### E5. The rejected candidates

| Candidate | Bound on the gain | Why rejected |
|---|---|---|
| Ramp entry in place of the plunge | 0 or negative | The stated ramp feed equals the plunge feed: op 44 682 mm/min (`a/a_base/summary.json` `emitted_feeds_warning`), op 45 240 mm/min (`a_base_b_T43.nc` header line 526 204) [M]. A ramp of the same drop is longer, so it is slower. A tool-load reason can still exist (O5 territory, not time). |
| Join at the op stepover | 0 for links | Scallop states no stepover (`stepover().unwrap_or(0.0)`, `max_depth.rs` line 96) [C]. With L-CAP the join no longer sets the link cap; it sets only the area grouping. |
| New run order | under 3 min (R3) | All rapid XY at safe Z is 6.68 min [M]; L-CAP removes most of those hops. |
| Live read for the retract-entry split | about 3 min before L-CAP, under 1 min after | 1 372 x 1.5 mm at 682 mm/min [I]; L-CAP leaves about 230 to 400 retracts. |
| Lifted links for every hop length (no cap) | same as L-CAP | L-CAP is that rule with a proved bound, so the drop-cutter work stays bounded. |

### E6. The air lever (Stage 0K, for a separate design)

- 128.2 min (R3) and 55.2 min (R1) of the extra-cut fed time is in the air class [M, E1].
- Why [I, not verified]: `standing_layer_mm` (`dexel_stock/layer_query.rs` line 165) reads the stock over the whole cutter footprint. A point gets level `k` when the stock anywhere under the footprint is over `k x d`. At level `k` the cutter can touch only a rim of cells, so the radial engagement is under 0.02. Also each run follows every finish ring at the finish stepover (scallop 0.05 on an R3 ball gives about 1.09 mm [I]), so a lifted ring can cut only a thin crescent.
- The run Stage 0K needs: the cut-trace samples of op 44 per move (MCP `get_cut_trace`, or a test-support probe; a CLI flag for it was not found, unverified), grouped by extra-cut level and by `radial_woc_fraction`. Then a design for the kernel: a coarser ring spacing at the upper levels, or a level test on the tip column in place of the footprint maximum, each with S-RULE kept.

### E7. The instrument (scratch scripts, to copy into the repo before Stage 3)

`/tmp/claude-1001/s/949112028092/scratchpad/split.py` and `plunge.py` (temporary). What they do:

- Parse each `G0/G1/G2/G3` line (modal `G`, `F`, `X Y Z`); skip comments and zero-length moves; count moves from the first move of the op.
- Class: rapid Z up / Z down / XY; feed vertical down / up, steep (abs dz > dxy) down / up, surface.
- Time: a feed move `length / (F / 60)`; a rapid move rest to rest at the direction-limited speed and acceleration (the axis values of the TOML).
- `plunge.py`: for each vertical-down feed, the class of the move before it.
- Op line ranges: op 44 in `a/a_base/a_base_by_tool/a_base_b_T43.nc` lines 5-526 200 (the op 45 comment is line 526 201); op 45 in `c/c_r1only/c_r1only_by_tool/c_r1only_b_T5.nc` lines 5-785 037 (the next op comment is line 785 038). Run: `python3 plunge.py <nc> <first line> <last line> <extra-cut move count>`.

### E8. Code sites read

- `session/compute/max_depth.rs`: `max_depth_steps` lines 53-132 (`area_join_mm` line 96); `link_extra_cuts` lines 171-279 (cap 205-212, `reorder = false` 229, log line 233-249, entry split 259-266, obstacle clip 271-278); `put_before_the_finish` 291-339; `extra_cut_link_read` 361-370.
- `finish/surface_link.rs`: `CeilingShape` 337; `LinkLanding` 362; `push_link_landing` 375; `shape_under_ceiling` 439-517; `FLUSH_EPS_MM` 524; `landing_at` 536; `shape_sloped_lift` 576-703; `FinishingLinkStage::params` 862; `RelinkParams` 1014; `relink_fragments_reading` 1274 (too-far gate 1501, AboveSafeZ 1600, time test 1609-1657, landing emission 1667-1683, retract emission 1703-1717).
- `finish/depth_steps.rs`: `pieces_of_move` (one spacing past the last thick sample), `runs_of_chain` 490, `group_runs` 613, `plan_depth_steps` 690, `push_run` 1041-1065.
- `machine/kinematics.rs`: `MachineKinematics` 102, `retract_link_time` 903, `surface_link_time` 1005. `machine/mod.rs` `link_kinematics` 1169.
- `dressup/mod.rs`: `optimize_entry_descents_annotated` 1012, `MIN_SPLIT_MM` 1058, `entry_split_z` 1066.
- `toolpath.rs`: `PLUNGE_CLEARANCE_MM` 26, `MACHINED_GROUND_CLEARANCE_MM` 35.

### E9. Side note (not verified)

In `tp_44_*.json` of `a_base`, the debug annotation "Ring 1" is at move 0 and the debug span ends at move 214 435, while the finish starts at move 340 620. The debug trace may not shift through the C1 door. The lead can check this with `transform_provenance_fingerprints`.
