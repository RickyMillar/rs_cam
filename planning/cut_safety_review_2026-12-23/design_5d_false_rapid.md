# Design of row 5d: the false "Rapid move hits stock"

Marks: [C] read in the code, [M] measured, [I] inferred. `src/` = `crates/rs_cam_core/src/`. "Model" = a C replay of
the check in `~/.cache/rs_cam_lead_scratch_2026-12/design5d/` (`m.c`, `m2.c`, `sw.c`). It gives the CLI counts at the
cells of the jobs [M]. No Rust test ran for this design.

## 1. Recommendation
1. Keep the check of today as the CANDIDATE. For a candidate of the high channel, read the 16 sub-samples of each cell.
2. A sub-sample inside the exact tool disc that holds wood above the tool gives the Machine warning, as today.
3. No such sub-sample: the rapid is UNDECIDED. It gives one information line per toolpath, and no Machine warning.
4. The tool's own vertical cut at the same XY removes the information line. It never removes a warning.
5. The premise holds: false warnings go to 0 in each known case, and row 16k adds up to 387 without this row [M].

The change can only remove Machine warnings. It changes no motion, no planner read and no body zone (nut, holder, shank).

## 2. The decided design
### 2.1 The sub-sample read (one owner of "wood in the exact footprint")
- `src/stock/dexel.rs`: a read accessor on `DexelGrid`, for example `sub_sample_tops(row, col) -> SubSampleTops`.
  It gives for each of the 16 samples `Uncut` or `Cut(level)`. The private `LevelPool` stays private.
  No record, or a sample level equal to `base`: `Uncut`. A level below `base`: `Cut(level)`. `NO_SLOT` means that all
  16 samples stand at the ray top.
- `src/dexel_stock/mod.rs`, beside `clearance_scan`: `TriDexelStock::wood_in_footprint(px, py, pz, radius, cutter) -> bool`.
  1. Visit each cell that the disc can touch. Skip it when `conservative_top_at <= pz` or its ray is empty.
  2. Take the sample points from `SUBSAMPLE_OFFSETS_FRAC`. Use a sample only when its own distance `d` has
     `d*d <= radius*radius`: the same inclusive rule as `point_cell_coverage`. Add no cell margin.
  3. `Uncut`: wood when `conservative_top > pz + H(d)`. `H` is `cutter.height_at_radius`.
  4. `Cut(level)`: wood when `level > pz + max(H(d), H(min(d_centre, radius)))`. The stamp writes the level from the
     cell centre, so a tool that enters its own cut again reads at or below the cut.
  5. The only slack is the float slack `low_channel_epsilon_mm`. There is no tolerance to choose.

### 2.2 The verdict (`src/stock/collision.rs`)
- `pub enum RapidVerdict { Clear, Undecided, Strike }`. `RapidClearanceCheck::verdict(..)` replaces `strikes(..)`.
  Delete `strikes`; move its callers and its tests. Per sample of the segment:
  - LOW channel hit: `Strike`, exactly as today.
  - HIGH channel beyond `rapid_clearance_tolerance_mm`, and `wood_in_footprint`: `Strike`.
  - HIGH channel beyond the tolerance, and no wood in the footprint: `Undecided`. Go on: a later sample can strike.
- `rapid_is_straight_up` stays the one exemption of a strike. `RAPID_CLEARANCE_TOLERANCE_CELLS` keeps its value and its
  one reader. Its doc changes: it opens a candidate; it is not the verdict.
- `fn own_cut_proves_clear(moves, move_index, start, end) -> bool`, same file. True only when all of these hold:
  - start XY equals end XY, with float slack only;
  - an EARLIER FED move of the same toolpath starts or ends at that XY, at or below `end.z`;
  - the tool has no core (`tool::body::cut_table` gives no blade ring). The plunge of a core tool leaves the core.
  The walk calls it only for an `Undecided` result. The type of the call must make a `Strike` unable to reach it.

### 2.3 The walks (`src/dexel_stock/simulation.rs`, playback and metric)
Both walks keep the order of today: read the unflushed stock, flush for a result that is not `Clear`, read again.
After the second read, `Strike` goes to `record`; `Undecided` without the proof goes to `record_undecided`.
A zone hit of `check_rapid` still records a rapid hit. `WalkFindings` gets `undecided_rapids: Vec<RapidCollision>`.

### 2.4 The information line (one path to each surface)
- `simulate.rs` carries `undecided_rapids` beside `rapid_collisions`, with the toolpath id. `sim_prefix.rs` needs the
  same field in `PrefixState`, in `EntryMark` and in the truncate step, or a resumed run repeats or loses lines.
- New `VerdictKind::RapidRimUndecided` and `ids::PROJECT_RAPID_RIM_UNDECIDED = "project.rapid_rim_undecided" => INFO`.
  It never enters `rapid_collision_count`. It must not write a `WARNING` line in the G-code header.
- One line per toolpath. `limits::resolution::note_text` writes the text. Example at a 0.2 mm cell:
  `Rapid beside a wall: not decided on 3 rapids, first at X40.00 Y62.00 Z-1.17: wood at the tool edge (0.05 mm or
  less) is too narrow for the 0.20 mm cell; a smaller cell lowers this limit in proportion`.
  The 0.05 is `cell / COVERAGE_SUBSAMPLES_PER_AXIS`, computed and not typed.

## 3. Edit list
| Step | Edit | Gate |
|---|---|---|
| 1 | `sub_sample_tops`, `wood_in_footprint`, unit tests. No caller. | core `--lib` for `dexel` |
| 2 | `RapidVerdict`, `verdict`, own-cut proof, both walks, `WalkFindings`. Delete `strikes`. | the sentries of section 4.2 |
| 3 | New sentry; turn the G-STALETOP pin; injections. | each injection red, then green again |
| 4 | Carry the list; prefix cache; verdict kind, id, presentation, text. | viz `--lib`, mcp, cli; the prefix-cache sentries |
| 5 | `cli_s1` jobs of section 6 with the new binary; speed gate. | counts of section 6; motion byte-identical |
| 6 | Docs: `stock/CLAUDE.md`, `dexel_stock/CLAUDE.md` (each has 2 characters free of 4,000: replace text), the constant's doc. | clippy |

Commit steps 2 to 4 together: between them an undecided rapid is silent.

## 4. Proof
### 4.1 New sentry: `tests/a_rapid_beside_a_wall_reads_the_samples_g_rapidrim.rs`
A real toolpath replay cuts the shape, then a vertical rapid goes down. Use cells 0.5, 0.25, 0.2 and 0.1 mm, at least
4 x 4 grid phases, several wall angles, and flat, ball and tapered tools. Assert side by side:

| Case (wall 3 mm above the tip) | Expected |
|---|---|
| Wall outside the rim by 0.001, 0.01, 0.05, 0.1 mm | never `Strike` |
| Flat tool, wall inside the rim by cell/4, 0.3 mm, 1.0 mm | always `Strike` |
| Flat tool, wall inside the rim by less than cell/4 | `Strike` or `Undecided` wherever the high channel hits; never `Clear` |
| Rib inside the disc, width cell/4 | `Strike` |
| Wood that an earlier toolpath cut in part (a sliver, no record) | `Strike` |
| Curved tool, entry of the section 9 table plus cell/4 | `Strike` |
| Rapid 0.5 mm above the floor of its own groove, groove width = tool width | `Clear`, no line |
| The same groove: `end.z` below the floor / tool with a core | `Strike` (low channel) / no own-cut proof |
| Nut or holder in wood, envelope clear | still a rapid hit |

### 4.2 Existing sentries
- Must stay green with no edit of an expected result: `rapid_check_catches_real_side_strikes_g_rapid6497`,
  `rapid_check_catches_shallow_plunges_g_rapidplungetol`, `rapid_live_check_crest_s2`,
  `a_body_zone_meets_the_stock_p22_0c`, `a_split_descent_strikes_like_one_move_g_simcore`,
  `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift`, `entry_descent_profile_b2`, `air_filter_tool_aware_s3`,
  `a_non_centre_cutting_tool_never_plunges_into_stock_g_centrecut`, `profile_link_ceiling`.
- One test MOVES: `a_descent_beside_two_overlapping_swaths_still_strikes_g_staletop`, gap 2.9 mm. It pins the known false
  hit, and its own text orders the turn. Rename it `.._is_not_a_strike`. Gap 3.1 mm (a real strip) must still strike.

### 4.3 Injections (each must go red)
1. `wood_in_footprint` returns `false`: the wall, rib and sliver cases go red.
2. An `Uncut` sample reads the ray mean and not `conservative_top`: the sliver case goes red.
3. The disc is half a cell smaller: the cell/4 entry goes red. Half a cell larger: the gap cases go red.
4. `verdict` returns `Strike` on the high channel alone: the gap cases go red.
5. `record_undecided` does nothing: the entry below cell/4 goes red.
6. The own-cut proof also accepts a floor above `end.z`, or a core tool: its two cases go red.

## 5. Stop rules
Stop and report when one of these occurs:
- a sentry of section 4.2 goes red, other than the one that moves;
- a program gains a Machine warning, or the nut counts change (clip `-9.3_center` 11, `-9.3_inside` 2);
- a G-code motion line or a planner ceiling changes;
- `simulate_s` of rivmap100 rises more than the run-to-run spread of the same binary;
- the repair seems to need a larger tolerance or a new exemption of a strike.

## 6. Expected counts
| Job | Machine warnings now | After |
|---|---|---|
| a2500 at 0.2 mm | 3 [M] | 0, and one line for 3 undecided rapids [M, model] |
| 2D Adaptive `slot_clearing` at 0.4 mm | 1 [M] | 0 [M, model] |
| clip `-17.0_inside`, helix and ramp, at 0.2 mm | 1 each [M] | 0 [M, model] |
| clip `-9.3_center` / `-9.3_inside` | 11 / 2 [M] | 11 / 2: the nut, another check [I] |
| speed gate `adaptive_wave` | 2 [M] | 0, no line [M, model] |

In the speed gate folder `g_s1`, only `adaptive_wave` has a rapid warning now, so only its count and header change [M].

## Evidence (for the lead)
### 7. Question 1: the check now, and why it fails
- `RapidClearanceCheck::strikes` (`src/stock/collision.rs:804`) samples each rapid at steps of 1 mm or less [C].
- LOW channel: cells wholly inside the disc, `ray_top`, float slack only. HIGH channel: every cell with its centre
  within `radius + cell/2`, `conservative_top`, less a tolerance of 2.207 cells (`RAPID_CLEARANCE_TOLERANCE_CELLS`) [C].
- Exemption: only a rapid that goes straight up [C]. The zones above the flutes use `stock/contact.rs` [C].
- `conservative_top` goes down only when ONE stamp covers all 16 samples of a cell [C]. A groove wall leaves rim cells
  that are covered in part. Such a cell keeps the full wood height, so the high channel charges a full wall to the tool.
  A Z tolerance cannot repair this: the error is the wall height, not a part of a cell.
- The model reproduces the known cases of section 6, and the exact footprint clears them. The exact replay `chkrap/r.c`
  finds 0 rapids in wood for a2500, 2D Adaptive, clip `-17.0_inside` and `adaptive_wave` [M].
- `cli_s1` at 0.1 / 0.2 / 0.4 mm: a2500 0 / 3 / 0, 2D Adaptive 0 / 0 / 1. The 4 false hits of clip `-17.0_center` do not
  repeat: 0 at 0.1, 0.2 and 0.5 mm [M].

### 8. Question 2: what the grid knows
- During a replay the record keeps 16 levels per edge cell: the cut of THIS toolpath at a pitch of cell/4 [C].
- `end_toolpath` drops the levels. For a cell that an EARLIER toolpath cut in part, only a mean and `conservative_top`
  stay [C]. The design charges `conservative_top` there: a false warning can stay; a true one is not lost. To keep the
  levels costs 8 bytes per cell plus 64 bytes per edge cell [C]. I do not recommend it now.

### 9. The smallest contact that still gives the Machine warning
Largest contact MISSED over 8 x 8 phases and 10 angles, wall 3 mm above the tip (`sw.out`) [M]:

| Case | cell 0.5 | 0.25 | 0.2 | 0.1 |
|---|---|---|---|---|
| Flat 6 mm, wall entry, today / new | 0.035 / 0.100 | 0.0175 / 0.050 | 0.014 / 0.040 | 0.007 / 0.020 |
| Flat 6 mm, rib width, today = new | 0.085 | 0.0425 | 0.034 | 0.017 |
| Ball 6 mm, wall entry, today / new | 0.160 / 0.160 | 0.0175 / 0.050 | 0.014 / 0.040 | 0.007 / 0.020 |
| Taper (tip R 0.5, 7 deg, R 3), entry, today / new | 0.100 / 0.100 | 0.0475 / 0.0475 | 0.026 / 0.032 | 0.018 / 0.018 |
| Taper, rib width, today = new | 0.115 | 0.0425 | 0.028 | 0.024 |
| Flat, wall 0.3 cell inside: HEIGHT missed, today = new | 1.094 | 0.547 | 0.4375 | 0.219 |

- For the flat tool, an entry of cell/4 always warns: 0.125 / 0.0625 / 0.05 / 0.025 mm. A smaller entry that warns today
  can become the information line. It does not become silent, because the own-cut proof needs an exact cut there.
- The gain: for a wall 0.001 to 0.05 mm OUTSIDE the rim of the flat tool, today reports 93 to 99 % of the cases. The new
  read reports 0 % for all three tools [M].
- A tilted wall and a sliver keep the full `conservative_top` in each uncut sample, so they read high, not low [C, I].
- The last row is a limit of today. The sample read alone misses 0 there [M], but it can add warnings: a separate row.

### 10. Question 4: row 16k
Rapids 0.5 mm above the own floor, programs `*_16k.nc`, cells 0.1 / 0.2 / 0.4 / 0.5 mm [M, model]. The check of today
gives: `m_adaptive_slot` 51 / 84 / 121 / 387; `m_zigzag` and `m_pocket_zz` 144 / 144 / 144 / 96; `m_adaptive`
6 / 9 / 6 / 6; each of the other seven programs 0 to 3. The new check gives 0 for each program at each cell.
The own-cut proof removes all the information lines at 0.2 mm. At 0.5 mm, `m_adaptive_slot` keeps one line (33 rapids).

### 11. Question 5: simulation time on rivmap100
The new read runs only for a candidate. `rivmap100_live_0925` has 988 `G0` lines and 0 rapid hits at 0.5 mm [M], so the
added time is near zero [I]. Upper bound, both reads with no early exit: 0.9 ms per check for a2500 at 0.2 mm, 4 ms for
the 18 mm tool [M, model]. `simulate_s` of the tiered finish at 0.1 mm is about 10 s [M, `sim_perf_2026-12*/STATUS.md`].

### 12. What stays undecidable, and the alternatives I reject
- Wall entry below cell/4: the information line, or silence below about 0.07 cell, as today. A rib narrower than about
  cell/4 can stay unseen, as today. A cell that an earlier toolpath cut in part keeps today's warning, true or false.
- Rejected: a larger Z tolerance (it hides full walls); a smaller disc (it hides true rim contact); an exemption for each
  rapid over an own cut (it hides a strike); a removal of the high channel (it hides each side strike).

## Lead rulings, 2026-12-26

1. Accepted. The check of today opens a candidate, and the 16 sub-samples decide it.
2. Accepted price: a wall entry between about 0.07 cell and cell/4 (0.035 to 0.125 mm at a 0.5 mm cell) can change from
   the Machine warning to the information line. The line must be visible in the app, in MCP and in the CLI.
3. A cell that an earlier toolpath cut in part keeps the warning of today, also when it is false.
4. The hidden rim contact (lower than 2.207 cells in Z: to 1.09 mm at a 0.5 mm cell) becomes row 23. It is a true
   weakness of today, not of this repair.
5. The implementer also replays the 16k programs of section 10 through the new check, before row 16k starts.
