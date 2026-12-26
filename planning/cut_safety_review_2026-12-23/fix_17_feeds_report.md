# Rows 15c, 15e and 17: the RPM ceiling, the empty size band, the straight plunge

Base: HEAD `affd71440` (stage S1), CLI `speed/cli_s1`. The tree is not
committed. Scratch folder: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/f17/`
(named `f17/` here).

## Stop on row 15e: accepted by the lead, 2026-12-26

The lead accepts the two plunge rises and the 8 cells below. No code changes.
Rule 3 of design section 5 fired:

"A plunge rises in any cell, in any step." Two cells of my own sweep rise. The
cells are not in FM1.

| flat, 2 flutes, radiata pine, 2D Adaptive | rpm | feed | plunge | plunge per turn |
|---|---|---|---|---|
| 3.0 mm | 10302 -> 18000 | 3999 -> 3989 | 962 -> 1080 mm/min | 0.0934 -> 0.0600 mm |
| 3.1 mm | 10195 -> 17849 | 3999 -> 3999 | 952 -> 1107 mm/min | 0.0934 -> 0.0620 mm |

- Cause: row 15e selects the Spektra row, and that row prints a higher RPM. The
  plunge follows the RPM. The advance per turn goes down by 34 to 36 %.
- Row 17 holds the rise. Without it the plunge is about 1680 mm/min at 3.0 mm
  (0.0467 x 18000 x 2). This is a calculation, not a run.
- The brief also says "stop when a cutting feed, an rpm with no stated ceiling,
  or a ramp feed changes". Row 15e does that in 8 cells (list below). The
  design forecasts it for the 3.0 mm pine cell only.
- The sweep has 816 cells: 4 operations, 17 sizes from 1.0 to 12.7 mm, 1 to 3
  flutes, 4 woods. 652 cells give an answer in both programs. The plunge goes
  down in 255 cells and up in 2.

### The 8 cells where row 15e moves the RPM, the side feed or the ramp

All are 2D Adaptive with 2 flutes. Each other cell keeps the three values.

| size, wood | rpm | feed | ramp |
|---|---|---|---|
| 2.0 generic hardwood | 18000 -> 21579 | 3790 -> 3999 | 3134 -> 3307 |
| 2.5 generic hardwood | 17630 -> 18833 | 3999 | 3307 |
| 2.9 generic hardwood | 16778 -> 17038 | 3999 | 3307 |
| 3.0 generic hardwood | 16589 -> 16750 | 3999 | 3307 |
| 3.1 generic hardwood | 16408 -> 16475 | 3999 | 3307 |
| 2.9 radiata pine | 10413 -> 18000 | 3999 -> 3944 | 3307 -> 3262 |
| 3.0 radiata pine | 10302 -> 18000 | 3999 -> 3989 | 3307 -> 3299 |
| 3.1 radiata pine | 10195 -> 17849 | 3999 | 3307 |

The hardwood cells change from the Spektra row to the Onsrud 1/8 in row, which
has the lower chip. The side feed of the 2.0 mm cell rises by 5.5 %, but its
chip per tooth goes down (0.1053 -> 0.0927 mm).

## Result for each row

| row | state | patch (apply in this order) |
|---|---|---|
| 15c | done | `f17/row15c.patch` |
| 15e | done; the stop is accepted | `f17/row15e.patch` |
| 17 | done, with the two edits of the lead | `f17/row17.patch` |

The three patches apply in order on HEAD. The result equals the tree in all 54
files.

### Row 15c: the RPM ceiling of the operator

- `calculator/spindle.rs` `hold_operator_ceiling` holds each recommended RPM at
  or below `spindle_rpm_ceiling`, for each strategy. The feed follows at the
  held chip.
- The strategy advisor, the multi-tool planner and the pin drill read the same
  policy.
- A stored RPM above the ceiling gives one finding,
  `feeds.rpm_above_stated_ceiling`. The program gets one comment line. The
  export does not refuse.
- Proof: pocket, 6 mm, white oak, ceiling 8000: 15429 -> 8000 rpm, 3999 -> 2073
  mm/min. 3999 x 8000 / 15429 = 2073.

### Row 15e: an empty size band

- `vendor_lookup.rs`: when no row covers the size, the lowest row of the nearest
  printed size above it ships, if its chip is below the score winner
  (`BandRule::NearSizeAbove`).
- 3.0 mm pine: `onsrud-softwood-52-200-1_8-roughing` ->
  `amana-flat-softwood-adaptive-3175-2f-spektra` (size form B, series slope,
  scale 0.98125). The chip at 3.0 mm (0.1108) is now below the chip at 3.175 mm
  (0.1153). Before it was 0.1941. These are the written feeds; they include the
  lift for the width.
- No size above 3.175 mm moves in the test sweep or in the sweep above.

### Row 17: the straight plunge

- `extrapolation/plunge.rs` `STRAIGHT_PLUNGE_FLAT` holds three cells of Sienci
  "Regular Speed": 540 and 1080 mm/min at 17000 rpm, 1100 mm/min at 12000 rpm.
- `plunge.rs` `StraightPlungeLimit` is a new term of the entry plunge and of
  the drill feed. The RPM does not follow it down.
- Edit 1 of the lead: Step 9c (`calculator/close.rs` `step9c_drill`) applies the
  limit first, at the RPM that enters the step. The envelope and the Z axis rate
  act on that lower feed, and the RPM holds its chip. A last hold acts at the
  whole RPM that the apply writes. This differs from the sequence of the design.
- Edit 2 of the lead: the size tolerance of `straight_plunge_rule` is relative
  (0.1 %). The range is 1.58591 to 6.35635 mm. It was 1.5865 to 6.351 mm.
- A ramp reads the plunge without this limit
  (`ResolvedPlunge::before_straight_mm_min`).
- Above 6.35 mm there is no limit, and the card says so.

## Suggest values and seconds, white oak

A = base, B = now. The ramp column does not move in any row. RPM and side feed
do not move.

| job | rpm | plunge or drill feed, A -> B | seconds, A -> B |
|---|---|---|---|
| drill 3 mm | 18000 | 1828 -> 1080 | 21.9 -> 23.1 |
| drill 6 mm | 18000 | 2286 -> 1594 | 21.7 -> 22.1 |
| pocket 3, ramp | 18000 | 1828 -> 1080 | 489.0 -> 489.2 |
| pocket 3, straight | 18000 | 1828 -> 1080 | 417.3 -> 428.3 |
| pocket 6, ramp | 15429 | 1959 -> 1366 | 132.0 -> 132.0 |
| pocket 6, straight | 15429 | 1959 -> 1366 | 102.2 -> 103.9 |
| profile 3, ramp | 20255 | 1999 -> 1215 | 30.4 -> 30.6 |
| profile 3, straight | 20255 | 1999 -> 1215 | 27.7 -> 29.8 |
| profile 6, ramp | 14179 | 1800 -> 1255 | 16.7 -> 16.8 |
| profile 6, straight | 14179 | 1800 -> 1255 | 14.4 -> 15.0 |
| 3D rough 3, helix | 18000 | 1828 -> 1080 | 575.3 -> 575.5 |
| 3D rough 3, straight | 18000 | 1828 -> 1080 | 561.5 -> 563.0 |
| 3D rough 6, helix | 15429 | 1959 -> 1366 | 177.7 -> 178.2 |
| 3D rough 6, straight | 15429 | 1959 -> 1366 | 150.8 -> 152.0 |
| 18 mm, six jobs | - | no move | no move |

A 6 mm drill with 2 flutes in MDF, on a machine with a Z axis rate (edit 1; the
sentry holds these values):

| Z axis rate | before edit 1 | now |
|---|---|---|
| 2500 | 16404 rpm, 1452 mm/min | 18000 rpm, 1594 mm/min |
| 1000 | 8000 rpm, 708 mm/min | 11292 rpm, 1000 mm/min |
| none | 18000 rpm, 1594 mm/min | 18000 rpm, 1594 mm/min |

- 18000 x 1000 / 1594 = 11292.3. 0.0885652 x 11292 = 1000.08.
- The "before" values of 1000 are from a run in softwood. The minimum of the
  machine (8000 rpm) gives the same values in MDF.
- `DrillFeedAtZAxisRate` now reports 1594 -> 1000 and 18000 -> 11292 rpm. It
  does not fire at 2500. Its feed is always the feed that ships.
- `DrillFeedClampedToEnvelope`: the envelope floor does not raise the feed over
  the straight limit, so `actual` is a feed that can ship.
- The factors of the derates multiply to the feed in the three cases and with a
  fixed-speed spindle (10000 rpm, 885 mm/min). The sentry checks this.

The white oak values agree with design section 6.1. 2D Adaptive in pine: 3.0 mm 2092.2 ->
2077.0 s, 3.175 mm 2140.8 -> 2171.9 s (+1.5 %, more straight plunges).

A stored project does not change by itself. `testpiece_mini` (74537 lines), a
stored 6 mm pocket and a stored 6 mm drill (2286 mm/min) give the same G-code
from the two programs. With a stored 15429 rpm and a ceiling of 8000, the only
difference is the new warning line.

## FM1

- 136 plunge cells move (68 at 3.175 mm, 68 at 6.0 mm). All go down, to 0.500 to
  0.714 of the old value. A script checks all 136 against
  floor(advance x rpm).
- No `rpm` cell and no `ramp_feed_mm_min` cell moves. `feed_mm_min` moves in 16
  cells: all are drill cycles, where the feed is the plunge.
- Other columns: `plunge_binding` 120, `suggest_warnings` 14, `force_n` 12,
  `power_kw` 12, `chip_regime` 6. The 14 warnings lose `UnsourcedRowsAccepted`,
  because a printed value now sets the plunge.
- Rows 15c and 15e move no FM1 cell.
- The two edits of the lead move no FM1 cell. The two CSV files of the new walk
  equal the files of the walk before the edits, byte for byte.
- Hand calculation:
  - 3.175 mm, hardwood, Adaptive: 17539 x 1080/17000 = 1114.2 -> 1114 (was 1781).
  - 3.175 mm, MDF, Adaptive: 14031 x 1080/17000 = 891.4 -> 891 (was 1781).
  - 6 mm, hardwood, Pocket: advance 0.063529 + (2.825/3.175) x 0.028137 =
    0.088565; x 15748 = 1394.7 -> 1394.
- I blessed only `matrix_2026-09-23.csv`. I put `MATRIX_SUMMARY.md` and the
  `_sim.csv` back to their old text after the bless run. The summary is stale
  from older commits (vendor row counts, bull nose classes), and the `_sim.csv`
  is a known red. Rows 15e and 17 write the same `_sim.csv` walk.

## Changed expected values in old tests

| test | old | new | calculation |
|---|---|---|---|
| `a_row_without_an_rpm_rises_at_constant_chip_row15b` | the start RPM | min(start RPM, highest machine RPM at or below the ceiling) | operator decision 15c |
| `mcp_wire_surface.json` | - | one description text | text only |
| CHK2, reference chip | 0.0635 | 0.04428 mm | floor(0.0885652 x 18000) / (18000 x 2) |
| CHK2, ratio | 0.4374 | 0.6274 | (1000 / 36000) / 0.04428 |
| CHK2, RPM of the repair | 7874 | 11292 | 1000 / 0.0885652 = 11291.1, rounded up |
| P20b arm (a) | 6 mm drill | 8 mm drill | at 6 mm the straight limit (1594) is below the Z rate of 2500, so the Z rate does not bind. Arm (a) cannot go back to 6 mm at 2500. New arm (a2) holds the 6 mm drill: 2500 moves nothing, 1000 binds |
| P20b arm (b), Q8 | `AxialChip` | `PrintedStraight`, floor(0.0885652 x rpm) | row 17 |
| G10, two plunges | feed / 2, feed / 3 | floor(0.0885652 x rpm); the old value is checked in `before_straight_mm_min` | row 17 |
| G10 rule id; card headlines | `g10_plunge_flat`; two terms | `g10_straight_plunge_flat`; a third term `0.0886 x rpm` | row 17 |
| P18 | 6 mm tool | 8 mm tool, same ratios | at 6 mm the new limit hides the lift rule |
| FM1 main matrix | - | 136 cells | above |
| `ramp.rs` `the_worked_example_ships_the_cut_feed` | the G6 rate sets the plunge | "the G6 vertical rate is 2286 mm/min and the plunge that ships is 1000 mm/min" | the straight limit is below the G6 rate |
| lib `test_drill_family_rpm_is_the_surface_speed_rpm` | 6 mm drill | 8 mm drill | at 6 mm the straight limit is below the formula chip |
| lib, the two envelope tests of a drill | 2 mm, 3 flutes | 1.5 mm, 3 flutes | at 2 mm the straight limit (0.0400 x 24000 = 960) is below the envelope (1227.7); at 1.5 mm no straight limit applies |
| `wanaka_suggest_integration`, 2 drills | 2286 | 1594 mm/min | 0.0885652 x 18000 = 1594.17 |
| `constant_chip_rises_to_the_first_named_limit_p21` arm (b) | 6 mm, Z 2500, 19685 rpm | 8 mm, Z 3070, 21000 rpm | Z = mean of the chart feed (2632) and the feed at 24000 rpm; the RPM is Z over the chip per turn |

Three energy and force tests have a new field in a literal. No value moves.

## Injections

All eight of design section 4 go red in the wanted test. I restored each file.
After edit 1, I ran the injections of `step9c_drill` again on the new code:

| injection | red test | value |
|---|---|---|
| the old order, MDF | the three cases, at 2500 | 16404 rpm, 1452 mm/min |
| the old order, softwood | the three cases, at 1000 | 8000 rpm, 708 mm/min |
| no last hold | the fixed-speed spindle | 1000 mm/min at 10000 rpm; the limit is 885 |
| the RPM follows the straight limit | the RPM test and the three cases | 12551 and 10459 rpm |
| the old size tolerance | the size tolerance test | 6.355 mm has no limit |

The case with no Z rate stays green in the old order. Its value does not change.

## Test results

- 15c: its seven gates green. `rs_cam_core --lib` 3051 passed, 8 failed (the 8
  known reds). `rs_cam_viz --lib` 778 passed, 0 failed. `rs_cam_mcp` 43 passed.
  `rs_cam_cli` 0 failed. Wire pin 2 passed.
- 15e: sentry 3 passed. Its gates 0 failed.
- 17, after the two edits: the 17 gate files 0 failed. FM1 main matrix green. The
  FM1 simulation subset is the known red; its walk did not move.
- `rs_cam_core --lib`: 3051 passed, 8 failed. The 8 are the known reds: the two
  `_p43` and `_p44` sweep tests, four `planner_sim_dexel_parity` tests,
  `column_deviations_pointwise_against_flat_model` and
  `the_envelope_meets_its_time_budget`. A first run had 4 more reds from row 17.
  I corrected their expected values (table above).
- 31 more core test files that read a drill or a plunge: 29 green. The 2 reds came
  from row 17. I corrected them: 7 and 3 passed. The changed arm of `_p21` goes
  red when I remove the Z limit from `named_limits`.
- Wire pin 2 passed. `rs_cam_mcp` 43 passed. `rs_cam_cli` 0 failed.
  `rs_cam_viz --lib` 778 passed, 0 failed. Viz
  `the_card_names_every_entry_rule_g10` 4 passed. After these runs I changed only
  test code of `rs_cam_core`.
- `rustfmt --check` is clean, except `rs_cam_mcp/src/server.rs`: its 2
  differences are in HEAD.

## Not checked

- Clippy and the whole viz crate. The lead runs them.
- The seconds of a drill with a Z axis rate.
- The other test files of `rs_cam_core`. A source search selected the 31 files, so
  a red from row 17 in another file is possible.
- The pin drill policy has only a source scan, no behaviour test.
- The 1-flute 3.175 mm pine bit (0.0524 -> 0.0917 in row 15) is not in 15e.

## Open points

1. Solved by edit 1 of the lead: a drill on a machine with a Z axis rate loses no
   speed to the sequence. A smaller point stays, and it is in HEAD also: when the
   machine minimum RPM or a fixed speed stops the RPM, the Z axis rate has no
   factor in the derates. The factors then do not multiply to the feed. The
   warning text gives the correct feed, and says that the chip is thinner.
2. The Sienci rows for 1 flute print other advances (1/8 in: 700 at 22000 rpm,
   1/4 in: 1080 at 17000 rpm). The design uses the "Flat End Mill UC" cells for
   1 to 3 flutes.
3. **`ConstantChip` keeps the old sequence.** `calculator/spindle.rs`
   `named_limits` divides the Z axis rate by the claimed chip, not by the chip of
   the straight limit. A 6 mm drill in white oak with Z 2500 and a ceiling of
   24000 gives 19685 rpm and 1743 mm/min (a run), and names `ZAxisRate` as the
   limit. At 24000 rpm the straight limit is 2125 mm/min (a calculation), which
   is below 2500, so the Z axis rate does not bind there. The result is slow, not
   unsafe. The default strategy, `MatchChart`, does not have this effect. No
   ruling covers it, so I did not change it.
4. When the lowest machine RPM is above the ceiling, the machine RPM ships.
5. These places still build a default strategy and I did not change them:
   `compute/validate.rs:320`, `compute/geometry_default.rs:291`,
   `rs_cam_cli` `smoke.rs:513`, `examples/apply_suggest_save.rs:89`.
