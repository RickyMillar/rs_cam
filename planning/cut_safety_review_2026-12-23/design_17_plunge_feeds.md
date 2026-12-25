# Design: rows 17, 15c and 15e (plunge feeds, spindle ceiling, size edge)

Status: design, 2026-12-26. No code changed. Marks: [C] read in the code, [M] measured in a
campaign file, [I] inferred. `feeds/` means `crates/rs_cam_core/src/feeds/`. `G10/` means
`planning/extrapolation_2026-09-24/fetch/G10/sources/`. Line numbers are from the tree of
2026-12-26. Find each site by its name.

## 1. Recommendation

1. **Row 15c first.** Under `SpindleStrategy::MatchChartUnder`, the spindle file holds the ceiling for every row, printed rpm or not. The chip per turn stays; the feed follows. No operator answer is necessary.
2. **Row 17 second, after the operator picks the chart.** A straight plunge and a drill feed get one more upper limit: the printed "Plunge Rate" advance per turn of a flat bit. The ramp does not change.
3. **Chart for row 17: Sienci LongMill, "Regular Speed".** At 6 mm and 18000 rpm the limit is 1594 mm/min (2286 now). IDC gives 962 mm/min. Its chip is 0.0267 mm per tooth, almost the 0.0278 mm of the oak pin drill that burned on 2026-11-23.
4. **Above 6.35 mm, no printed straight plunge exists for a flat end mill.** The value does not change there, and the card says so.
5. **Row 15e third.** When the size rule empties the band, the nearest printed size above the bit caps the chip. The scope is a flat end mill in wood.

## 2. Decided design

### 2.1 Row 15c: one owner of the ceiling, `feeds/calculator/spindle.rs`

Cause [C]: `step5c_constant_chip` sends `MatchChart` and `MatchChartUnder` to `raise_row_without_rpm`.
That function returns at once when the row prints an rpm, when the source is not `VendorLut`, and
when the query is not a flat end mill in wood. `step2_vendor_rpm` (`calculator/speed.rs`) reads only
the machine range. Thus the ceiling is lost in these three cases. The doc of `step5c_constant_chip`
says that the operator ceiling always binds.

Change:

- Add `fn hold_operator_ceiling(s: &mut CalcState, ceiling_rpm: u32)` in `spindle.rs`.
  `step5c_constant_chip` calls it in the `MatchChart | MatchChartUnder` arm, after
  `raise_row_without_rpm`, when `rpm_ceiling()` is `Some`.
- When the rpm is above the ceiling:
  - `target = machine.next_rpm_at_or_below(ceiling)`;
  - the raw feed becomes `raw_feed / before * target`, so the chip per turn holds;
  - `spindle_scale` is multiplied by `target / before`;
  - the feed basis is `feed_basis_now(s)`;
  - the speed basis is a derived basis on `Basis::stated()` and the old basis.
- Add the variant `SpindleScaleReason::OperatorCeiling` (`feeds/mod.rs`). Name it in each exhaustive
  match: `rs_cam_viz/src/ui/feeds/why.rs` and `tests/every_rpm_cap_is_a_named_limit_p21.rs`.
- Remove the lowering part of `raise_row_without_rpm`: the arm `None if ceiling_rpm < before` and the
  `.min(ceiling_rpm)` on the start value. The ceiling stays a limit of the rise there.
- When the machine minimum rpm is above the ceiling, the machine minimum ships and the existing
  floor warning names it. Do not refuse.

Doors [C]: the GUI, the CLI and the MCP server read `PostConfig::spindle_policy()`, so one repair
serves all of them. Three product sites use `SpindleStrategy::default()` and lose the policy before
the calculator. Pass the project policy at each one:

| Site | Use |
|---|---|
| `session/compute.rs:1936` | strategy advisor |
| `session/multitool.rs:1152` | planned tier speeds |
| `rs_cam_viz/src/controller/events/pins.rs:593` | alignment pin drill |

Export [C]: no check compares a stored op rpm with the ceiling. This design does not add one (question 4).

### 2.2 Row 17: the printed straight plunge

Cause [C]: `feeds/vertical.rs` `VerticalRateLimit` serves the plunge, the drill and the ramp. Its
axial arm is the G6 chip, side chip / Z, from the Amana column "Ramp Down". Amana does not say that
the column is a straight plunge. `step9c_drill` (`calculator/close.rs`) reads the same cell through
the drill claim.

**The table.** Owner: `feeds/extrapolation/plunge.rs`, beside `PLUNGE_RULES`.

- `pub struct StraightPlungeCell { diameter_in, plunge_mm_min, rpm, statement_id }`
- `pub const STRAIGHT_PLUNGE_FLAT: &[StraightPlungeCell]`:

| Bit | Plunge mm/min | rpm | Advance per turn | Source |
|---|---|---|---|---|
| 1/16 in | 540 | 17000 | 0.03176 mm | `G10/sienci_feeds_speeds_metric.txt:65` |
| 1/8 in | 1080 | 17000 | 0.06353 mm | same file, line 62 (softwood) and 145 (hardwood) |
| 1/4 in | 1100 | 12000 | 0.09167 mm | same file, line 54 (softwood) and 141 (hardwood) |

- The code states the feed, the rpm and the size in inches. It computes the advance per turn.
- Between two sizes, interpolate the advance linearly over the diameter. Result: 0.0600 mm at 3 mm
  and 0.0886 mm at 6 mm.
- Outside 1/16 to 1/4 in there is no claim.
- Scope: `ToolFamily::FlatEnd`, 1 to 3 flutes, `WOOD_PLYWOOD_MDF`. The softwood and the hardwood tables
  print the same cells. Ball, bull nose, tapered ball and V bits do not change.

**The limit.** A new type in `feeds/plunge.rs`, not a third arm of `VerticalRateLimit`:

```rust
pub enum StraightPlungeLimit {
    Printed(StraightPlungeClaim),     // advance_mm_per_rev, source cells
    NoCell(StraightPlungeRefusal),    // family, size, flutes or material, with text()
}
impl StraightPlungeLimit { pub fn mm_min_at(&self, rpm: f64) -> Option<f64> }
```

- Each of the three `PlungeBasis` variants gets a field `straight: StraightPlungeLimit` beside
  `vertical`. `plunge_basis` builds it once.
- `resolve_plunge` applies it after `vertical.bound` and before the feed cap, with the new
  `PlungeBinding::PrintedStraight`. Name the variant in `label` and in each other match.
- `step9c_drill` applies it **after** the rpm follow-down. It must not lower the rpm again: a lower
  rpm lowers the limit again.
- `VerticalRateLimit`, `RampBasis` and the envelope ceilings in `material/mod.rs` do not change.

**The ramp guard.** `resolve_ramp_feed` (`feeds/ramp.rs`), arm `NoChip`, holds the vertical rate of a
ramp at the plunge that ships. A lower plunge would slow these ramps, and a ramp may use "Ramp Down".
In `suggest/apply.rs`, when the binding is `PrintedStraight`, pass the plunge value from before that
arm. In each other case pass `scratch_plunge(operation)` as today, so a locked plunge stays in force.
`resolve_plunge` returns the value before the arm, so no caller computes it a second time.

**The chip advisory (CHK2).** `PlungeChipPlanned::judge` (`feeds/planned.rs`) compares the axial chip
with the "Ramp Down" chip, 0.0635 mm. Without a change, each new drill recipe shows an advisory
(0.0443 mm, 0.70 x). Read the reference by `cut.kind`:

- `CutKind::Drill` and `EntryKind::Plunge`: the printed straight advance / Z when a claim exists, else the G6 chip;
- `EntryKind::Ramp`, `Helix` and `PeckLadder`: the G6 chip, as today.

The burned recipe (F1000 at 18000 rpm, 6 mm, 2 flutes) then reads 0.0278 against 0.0443 mm, 0.63 x.
The advisory stays on. With IDC as the reference it would go silent.

### 2.3 Row 15e: the band that is empty for size, `feeds/vendor_lookup.rs`

Cause [C]: at 3.175 mm two plain rows are exact members and the lower one ships. At 3.0 mm
`size_admits` refuses both, `built` is empty, and the arm
`(None, _, _) if built.is_empty() => (BandRule::NoMember, winner)` ships the score winner alone.

Change in `with_band`, only when `is_flat_end_in_wood(query)` is true and `built` is empty because of `size_admits`:

- Keep the candidates that pass the series rank, `cheap_exclusion`, the family rule and the grade rule.
- From these, take the rows of the **nearest printed size above the query**. No other size takes part.
- Ship the row with the lowest scaled chip when it is strictly below the winner,
  `chip * (1.0 - CHIP_EQUAL_REL)`. Else the winner ships as today.
- Add `BandRule::NearSizeAbove`, with its `name()`, its text and the two doc blocks.

The limit to one size is deliberate. A compare over all sizes can lower the chip of a large bit from
a far row and make a job slower for no reason.

## 3. Edit list

Run each cargo command through `scripts/cargo_lane.sh`, with `timeout`.

| Step | Edit | Gate |
|---|---|---|
| 1 | 15c: `hold_operator_ceiling`, the new reason, the matches, the removal in `raise_row_without_rpm` | the new sentry 4.1; `every_rpm_cap_is_a_named_limit_p21`; `a_row_without_an_rpm_rises_at_constant_chip_row15b`; `rpm_follows_the_feed_ceiling_fm8` |
| 2 | 15c: the three `SpindleStrategy::default()` sites; the docs of `MatchChartUnder` and `PostConfig::spindle_rpm_ceiling`, the CLI help, the two MCP texts, `web/src/toolpaths/Feeds.tsx` | core `--lib`, viz `--lib`, mcp; the snapshot `mcp_wire_surface.json` moves in its text only |
| 3 | 15c: `feeds_matrix_instrument_fm1` | expected: no cell moves [I], because the matrix states no ceiling |
| 4 | **Stop. The lead has the answers to questions 1 and 2.** | |
| 5 | 17: the table, `StraightPlungeLimit`, the field in `PlungeBasis`, `resolve_plunge` | the new sentry 4.2; `a_plunge_is_a_named_fraction_of_the_side_feed_g10`; `every_feeds_formula_constant_states_its_source_f201` |
| 6 | 17: `step9c_drill`, the ramp guard, CHK2 | `one_vertical_rate_limit_for_plunge_drill_and_ramp_p20b`; `a_ramp_off_the_g6_claim_holds_its_vertical_rate_at_the_plunge_g10`; `a_plunge_chip_below_the_vendor_chip_is_advisory_chk2` (new reference; the state stays "exceeds, advisory") |
| 7 | 17: bless FM1 with `RS_CAM_UPDATE_FEEDS_MATRIX=1` | section 6.4: 136 plunge cells move, 0 ramp cells, 0 rpm cells |
| 8 | 15e: `with_band`, `BandRule::NearSizeAbove` | the new sentry 4.3; `a_vendor_band_ships_the_lowest_and_names_every_vendor_p16`; `a_plain_bit_reads_a_plain_row_row15`; FM1 with no moved cell |
| 9 | All: viz `--lib`, viz `the_card_names_every_entry_rule_g10`, mcp, clippy, format | zero warnings |

Make one commit for each row. The lead commits.

## 4. Sentries and injections

### 4.1 `tests/a_stated_spindle_ceiling_binds_every_row_row15c.rs`

- 6 mm flat, 2 flutes, white oak pocket, ceiling 8000: rpm at or below 8000, chip per turn equal to
  the run with no ceiling, reason `OperatorCeiling`.
- The same for a V bit row, for a formula cut and for a row with no rpm.
- A ceiling above the chart rpm moves no field.
- The tier planner, the strategy advisor and the pin drill read the project ceiling.

### 4.2 `tests/a_straight_plunge_stays_at_the_printed_advance_row17.rs`

- For 3.0, 3.175, 6.0 and 6.35 mm in softwood, hardwood, plywood and MDF: plunge and drill feed at or
  below advance x rpm. The test computes the advance from the three printed cells.
- The ramp feed is equal with and without the straight claim (compare 3.175 mm hardwood Pocket, a
  `PlungeSlope` cell).
- An 8 mm bit, a ball bit and a bull nose keep their value, and the card text names the reason.
- A drill recipe from Suggest shows no `PlungeChip` advisory. F1000 at 18000 rpm still shows it.

### 4.3 `tests/an_empty_size_band_never_raises_the_chip_row15e.rs`

- Pine, 2 flutes, 2D Adaptive: the chip at 3.0 mm is at or below the chip at 3.175 mm.
- Sweep 3.0 to 18 mm in 0.1 mm steps. Print each size where the shipped row changed against HEAD.

### 4.4 Injections that must go red

| # | Injection | Red |
|---|---|---|
| 1 | Remove the call of `hold_operator_ceiling` | 4.1 |
| 2 | Lower the rpm but keep the feed | 4.1, chip per turn |
| 3 | Put `SpindleStrategy::default()` back in `pins.rs` | 4.1 |
| 4 | Do not apply `straight` in `step9c_drill` | 4.2, drill |
| 5 | Pass the lowered plunge to `resolve_ramp_feed` | 4.2, ramp; FM1 ramp column |
| 6 | Apply the straight limit before the rpm follow-down | 4.2: the drill rpm moves |
| 7 | Put the "Ramp Down" chip back as the drill reference | 4.2, advisory; CHK2 |
| 8 | Restore the `NoMember` arm for an empty size band | 4.3 |

## 5. Stop rules

Stop and report to the lead when:

1. the operator has not picked the chart (question 1) or has not replaced the rulings (question 2);
2. a ramp feed, an rpm or a chip moves in FM1 in step 7;
3. a plunge rises in any cell, in any step;
4. FM1 moves in step 3 or step 8;
5. the sweep of 4.3 moves a size above 3.175 mm. Give the list of sizes first;
6. the 3.0 mm result of 15e is not the Spektra row. Print its size form first: I did not resolve it;
7. a constant is necessary that the table in 2.2 does not hold.

## Evidence (for the lead)

### 6.1 Seconds of the whole program, now and after

[M] `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/design17/rows.json`, made by `gen.py` with
`cli_16c`. White oak; 60 mm pocket and profile, 6 mm deep; 4 holes, 12 mm deep, 3 mm pecks; a
60 x 60 mm relief. Machine: Z 2500 mm/min, acceleration 1200/1200/550. The time is `total_runtime_s` and
does not include tool changes. "Count" is the number of straight fed descents. The default entry of
the first six 3 and 6 mm pocket, profile and rough rows is a ramp or a helix.

| Job | rpm | Plunge now | After (Sienci) | IDC | Count | s now | s after | s IDC |
|---|---|---|---|---|---|---|---|---|
| drill 3 mm | 18000 | 1828 | 1080 | 480 | 24 | 21.9 | 23.1 | 28.1 |
| drill 6 mm | 18000 | 2286 | 1594 | 962 | 24 | 21.7 | 22.1 | 23.6 |
| pocket 3, ramp | 18000 | 1828 | 1080 | 480 | 3 | 489.0 | 489.2 | 489.7 |
| pocket 6, ramp | 15429 | 1959 | 1366 | 825 | 3 | 132.0 | 132.0 | 132.3 |
| profile 3, ramp | 20255 | 1999 | 1215 | 541 | 3 | 30.4 | 30.6 | 31.4 |
| profile 6, ramp | 14179 | 1800 | 1255 | 758 | 1 | 16.7 | 16.8 | 17.0 |
| 3D rough 3, helix | 18000 | 1828 | 1080 | 480 | 35 | 575.3 | 575.5 | 577.2 |
| 3D rough 6, helix | 15429 | 1959 | 1366 | 825 | 54 | 177.7 | 178.2 | 179.7 |
| pocket 3, straight | 18000 | 1828 | 1080 | 480 | 96 | 417.3 | 428.3 | 466.9 |
| pocket 6, straight | 15429 | 1959 | 1366 | 825 | 24 | 102.2 | 103.9 | 108.3 |
| profile 3, straight | 20255 | 1999 | 1215 | 541 | 4 | 27.7 | 29.8 | 36.5 |
| profile 6, straight | 14179 | 1800 | 1255 | 758 | 2 | 14.4 | 15.0 | 16.4 |
| 3D rough 3, straight | 18000 | 1828 | 1080 | 480 | 160 | 561.5 | 563.0 | 574.8 |
| 3D rough 6, straight | 15429 | 1959 | 1366 | 825 | 66 | 150.8 | 152.0 | 155.7 |
| pocket 18, ramp | 10526 | 2162 | 2162 | no cell | 0 | 61.4 | 61.4 | 61.4 |
| profile 18, ramp | 6000 | 2162 | 2162 | no cell | 0 | 28.6 | 28.6 | 28.6 |
| 3D rough 18, helix | 10526 | 2162 | 2162 | no cell | 48 | 234.6 | 234.6 | 234.6 |

18 mm option, not recommended now: hold the 6.35 mm advance above the printed range (question 3).

| Job, 18 mm | s now | s Sienci (964, profile 550 mm/min) | s IDC (562, profile 320 mm/min) |
|---|---|---|---|
| pocket, entry none | 66.2 | 89.4 | 120.0 |
| profile, entry none | 30.5 | 52.0 | 72.5 |
| 3D rough, helix | 234.6 | 235.8 | 238.4 |
| 3D rough, straight | 158.3 | 195.3 | 245.5 |

With entry "none" the 18 mm bit has an 8 mm core, so the program ramps, and Suggest writes no ramp
feed. `EntryFeedRule` (`feeds/entry_rule.rs`) then feeds these ramps at the plunge. A limit above
6.35 mm needs a ramp feed for the core first. That is a separate finding.

### 6.2 Most of the added time of a straight entry is air

[M] The same programs. A straight 2D descent starts at Z2.0 on each pass, in its own groove. The added
seconds are distance / rate, without acceleration.

| Job, straight entry | mm fed down | mm in wood | Sienci added s, wood only | IDC added s, all | IDC added s, wood only |
|---|---|---|---|---|---|
| pocket 3 | 552 | 144 | 3.3 | 50.9 | 13.3 |
| pocket 6 | 156 | 72 | 1.0 | 6.6 | 3.0 |
| profile 3 | 105.5 | 6 | 0.1 | 8.5 | 0.5 |
| profile 6 | 40.5 | 6 | 0.1 | 1.9 | 0.3 |

Proposal: row 16e also covers the straight plunge (`rapid_to_entry_top` serves only the helix and the
ramp). Row 17 does not depend on it.

### 6.3 The printed cells

The two cells that the lead did not verify are correct:

- IDC, up-cut 1/4 in, 2 flutes: feed 80, plunge 40 in/min = 1016 mm/min at 19000 rpm
  (`G10/wood_idc_feeds_speeds.txt:245`).
- Cadence, Jenny 1/4 in, plywood: ramp 90 in/min = 2286, plunge 33 in/min = 838 mm/min. **The chart is not in
  the repo.** It is an image at `/home/ricky/rs_cam_reviews/feeds_2026-12-24/work/pdf/cadence/jenny.jpg`.
  It prints both words for one bit, straight / ramp 0.33 to 0.50. No rule here uses it.

| Source | Bit | Printed plunge mm/min | rpm | mm per turn | Line |
|---|---|---|---|---|---|
| IDC up-cut | 1/8 in | 635 | 22000 | 0.0289 | 239 |
| IDC up-cut | 1/4 in | 1016 | 19000 | 0.0535 | 245 |
| IDC down-cut | 1/8, 1/4 in | 381, 762 | 22000, 19000 | 0.0173, 0.0401 | 213, 219 |
| IDC drilling end mill, "Drilling" | 1/8 in | 1524 | 22000 | 0.0693 | 175, note 178 |
| Sienci Reduced | 1/8, 1/4 in | 810, 830 | 17000, 12000 | 0.0476, 0.0692 | 35, 117 |
| Sienci Regular | 1/8, 1/4 in | 1080, 1100 | 17000, 12000 | 0.0635, 0.0917 | 62, 54 |
| Sienci Aggressive | 1/8, 1/4 in | 1350, 1370 | 17000, 12000 | 0.0794, 0.1142 | 83, 79 |
| Carbide 3D S3 | 1/4 in | 762 to 1270 | 17000 to 21000 | 0.040 to 0.067 | `G10/carbide3d_s3_feeds_250.txt:62-66` |
| Amana Spektra, "Ramp Down" | 6 mm | 2286 | 18000 | 0.127 | `amana_spektra_spiral_plunge_v24.txt:26-31` |

**No printed straight plunge in the repo:**

- a flat end mill above 6.35 mm. The nearest are surfacing bits: IDC 178 to 203 mm/min (lines 304-306),
  Sienci 22 mm 1040 (line 65);
- a 4-flute flat bit at or below 6.35 mm;
- a bull nose.

IDC and Sienci also print ball, tapered and V cells. Those families have their own rule in
`PLUNGE_RULES`, and this design does not touch it.

### 6.4 Why Sienci Regular, and what speaks against it

For:

- It has a softwood and a hardwood table with these cells. IDC names "soft, medium and moderately hard wood".
- `planning/research_2026-11-24/DRILL_BURN.md` [M]: 6 mm, 2 flutes, white oak, F1000 at 18000 rpm, 30 mm deep. The
  hole burned and Z lost steps. The chip was 0.0278 mm per tooth. IDC gives 0.0267; Sienci gives 0.0443.
- IDC itself prints a faster rate for a drill cycle: 0.0693 mm per turn at 1/8 in. Sienci has 0.0635 there.

Against:

- It prints no flute count for these rows. IDC prints 2.
- The rule holds the advance per turn at another rpm [I]. At 18000 rpm it gives 1594 mm/min at 6 mm.
  That is above each 1/4 in "Plunge" cell of the table, at most 1370. IDC prints at 19000 rpm, so its
  value needs almost no rpm step.
- The burn does not prove that the chip is the cause. The report also names a hole 5 mm deeper than the
  flute, no collet clearance and a down-cut bit in a blind hole.

The table is data. The IDC choice changes three rows of cells and no code. For IDC, do not use its chip as
the CHK2 reference: the burned recipe would lose its advisory.

Third choice, for the drill only: about F1000 with the rpm lowered to about 7900, the fix of
`DRILL_BURN.md`. It keeps the Amana chip, so by chip reasoning the thrust does not fall [I]; only the Z speed falls.

FM1 forecast [M, script over `matrix_2026-09-23.csv`]: 136 end mill cells are ok (3.175 and 6.0 mm, 2 flutes).
All 136 plunges fall, to 0.50 to 0.71 of today. 16 of them are drill cycles (`Drill`, `AlignmentPinDrill`).

A drill op has no twist drill type (`ToolType`, `compute/tool_config.rs`) [C]. A real wood drill that the
operator enters as an end mill also gets this limit.

### 6.5 Rows 15c and 15e: values that move

- 15c, 6 mm oak pocket, ceiling 8000 [I, from 3999 mm/min at 15429 rpm]: 8000 rpm and about 2073 mm/min. The
  cut takes about 1.9 times as long. The operator asks for this when a ceiling is stated. With no
  ceiling nothing moves.
- 15e, pine, 3.0 mm, 2 flutes, 2D Adaptive [M now, `fix_15_series_report.md`; I after]: chip 0.1801 at
  11100 rpm, 3999 mm/min, returns to about 0.1028 at 18000 rpm, 3702 mm/min. Row 15 changed the time by
  -1.2 %, so expect about +1.2 %. 3.175 mm does not move.
- 15e: these three pine 3 mm cases are in the 51 cases that the lead accepted on 2026-12-25. The repair
  takes them back.
- 15e, FM1 [M]: 161 cells are `no_member` and none is an end mill cell.
- Not covered: the 1-flute 3.175 mm pine bit (0.0524 to 0.0917). Its band is probably empty for the flute
  count, not for the size. Not tested.

### 6.6 Alternatives not taken

| Alternative | Reason |
|---|---|
| A third arm in `VerticalRateLimit` | the ramp, the envelope and `planned.rs` read it, so ramps would slow |
| A fixed factor on the "Ramp Down" cell | no source in the repo prints the factor |
| Lower the envelope ceilings in `material/mod.rs` | the step then lowers the rpm too, and the plunge has no envelope |
| 15c in `step2_vendor_rpm` | a second owner of the ceiling |
| 15e: admit form C rows to the band | it changes the band of every tool |

## Questions for the operator

1. **Which chart for a straight plunge and a drill: Sienci Regular (6 mm: 1594 mm/min) or IDC (962)?** For
   the drill there is a third choice: about F1000 at about 7900 rpm. Did the 11 mm light holes of 2026-11-23
   burn? They had the same bit, feed and rpm.
2. **Do you replace rulings Q3, Q4 and B5 (`planning/extrapolation_2026-09-24/RULINGS.md`) for a straight
   plunge?** "Ramp Down" then serves only as the vertical rate of a ramp and as an upper limit.
3. **Bits above 6.35 mm:** keep today's value (no source), or hold the 6.35 mm advance per turn? See the 18 mm table.
4. **Do you want an export warning** when a stored rpm is above the stated ceiling?
5. **Do you accept the seconds in 6.1?** Default entries: at most +0.5 s. Drill: at most +1.2 s. Straight
   entries: at most +11 s (3 mm pocket).

## Lead rulings, 2026-12-26

The lead read the Sienci cells (1/8 and 1/4 in, softwood and hardwood) and the IDC cells in the source files. They
are as stated.

1. Row 15c: accepted, steps 1 to 3, with no operator answer. Also an export warning when a stored rpm is above the stated
   ceiling (question 4: yes; a finding warns and never refuses).
2. Row 15e: accepted.
3. Row 17: waits for the operator (questions 1 and 2; Q3 and Q4 are operator rulings).
4. Bits above 6.35 mm: the value stays, and the card says that no source prints one.
5. The air part of section 6.2 becomes row 16k. It lands before row 17 or with it, so the lower feed acts in wood only.
