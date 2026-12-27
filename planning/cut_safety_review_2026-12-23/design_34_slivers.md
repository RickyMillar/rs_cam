# Design, row 34: thin wood that stays after the rest operations

Rows 34, 33 and 39 part 1 of `QUEUE.md`. Tree: `c50bb4432`. No code is changed.

Marks: [M] measured in this task (scripts and data in
`~/.cache/rs_cam_lead_scratch_2026-12/design34/`), [C] read in the code,
[I] inferred. Volumes are on a raster of 0.2 mm cells. X and Y are in the
stock frame of the data; the log and the findings show X - 63, Y - 21.

## 1. Recommendation

1. **Premise.** The 307 places are not mainly slivers. 52 % of their volume is
   a skin of about 0.3 mm that the planner keeps at each wall by design. 42 %
   is wood that the 6 mm tool cannot reach. 6 % is wood that the planner drops.
2. **The thin, tall wood is a different set.** 3D Rough leaves 5 thin places in
   this program. The river grooves (Project Curve) make about 180 more. That
   wood is at the target height, so it is not in the 307. No finding names it.
3. **Stage 1, repair:** the drop rule of 3D Rough judges the wood that a cut
   removes, not only the length of its line. It cuts three hollows that stay
   full today. Added time: 25 to 57 s of 1101 s [I], all of it useful cutting.
4. **Stage 2, finding:** a new finding names thin, tall wood at the end of each
   setup, for all operations. It warns only.
5. **Stage 3, a decision for the lead first:** the wall line can stand 0.1 mm
   from the wall limit and not 0.3 mm. This is the largest volume (about
   2200 mm3) with no longer path, but it has the largest risk of a mark.

### The classes, after the 2 mm operations [M]

Cells more than 1 mm over the target. Total 307 places, 2219 mm2, 8465 mm3.
Only 128 places hold 1 mm3 or more. A place has the class of its largest part.

| Class | Places | mm3 | Width p50 / p99 | Height p50 / p95 | Defect? | Repair |
|---|---|---|---|---|---|---|
| 1. No tool of the setup fits | 168 | 1877 | 0.4 / 1.6 | 1.6 / 6.1 | no | none with these tools |
| 2. Only the 2 mm tool fits | 71 | 1696 | 0.8 / 2.3 | 1.8 / 5.8 | no (no 2 mm region is there) | a 2 mm region in the job |
| 3. Wall margin of the plan | 66 | 4410 | 0.4 / 0.6 | 5.9 / 7.5 | by design | stage 3, or a wall finish pass |
| 4. Dropped by the plan | 2 | 482 | 0.6 / 4.8 | 4.4 / 7.5 | **yes** | stage 1, in part |

- Real planner defects: class 4, 2 places and 482 mm3. If the lead counts the
  wall margin as a defect, the number is 68 places and 4892 mm3.
- Class 4 is small here because the river operation and the 2 mm operations
  cut most of the dropped wood later. Directly after the 6 mm rest operation
  it is 1674 mm3.
- None of the 307 places is a tab, stock to leave, or a region that a later
  setup cuts. The next setup fills the cavity with epoxy.

### What is thin

| After | Thin places of 0.5 mm2 or more | At target height |
|---|---|---|
| Back bulk rough 18 mm | 0 | |
| Back rest 6 mm | 5 | |
| River channel 6 mm (Project Curve) | 185 | 84 % |
| 2 mm operations | 197 | 85 % |
| V rivers and lakes | 440 | 90 % |

- The measure is the G-SPUR definition of
  `planning/adaptive_research_2026-10-23/phase0/PHASE0_NOTES.md`: more than
  1.5 mm tall and less than 2 mm wide, by a grey opening with a 1 mm disc.
- A strength calculation agrees with it (section 8): in white oak a rib
  1.5 mm tall is at its limit at a width of 1.7 to 2.1 mm.
- Class 3 is not thin wood in this sense. It is fixed to the wall along its
  full face. It is a wall that stands too far in.
- Thin wood that is also over the target: 97 mm2, 604 mm3, 7 % of the 8465 mm3.

## 2. Decided design

### Stage 1: a cut is worth its line or its wood

**Rule.** The worth of a contour cut, in mm, is the larger of two values:

- the length of its line;
- the plan area of the wood that its disc removes, divided by the stepover.

The second value is the length of a normal pass that removes the same area.
Both compare with the present dial `min_region_cut_length_mm`. There is no new
dial and no new constant.

**Owner.** `adaptive3d/level_contour.rs`, one new function:

```rust
/// The worth (mm) of a cut along `points`, for `min_region_cut_length_mm`.
pub(super) fn contour_cut_worth_mm(
    ctx: &ClearZLevelContext<'_>,
    stock: &TriDexelStock,
    points: &[P3],
    closed: bool,
) -> f64
```

- It returns the line length when the length is at the dial or over it. It reads
  the stock only for a shorter line.
- A cell counts once when its centre is in the disc of a point and its stock top
  is more than one cell above the cutter surface at that point. This is the
  progress rule that `contour_rounds` uses for `ContourRule::Region`.
- It returns 0 for no points. A region with no room for a line stays dropped.
- When `ctx.one_pass.on` is false it returns the line length. The region contour
  does not run on a fresh block, so a pass there would only move the reason from
  `ShortForecast` to `NoField`.

**Two readers, both on the same function:**

1. The F-038 forecast in `adaptive3d/clearing.rs` (the block that starts with
   the comment "F-038: forecast the region's total cutting length").
2. The run filter in `contour_rounds` (the block "P44: the operator dial of
   F-038 on a region contour").

Both are necessary. Hollow A passes the forecast today and the run filter drops
it. Hollows B and C stop at the forecast.

**No legacy path.** The forecast measures its rings with an inline copy of
`contour_line_length`. Delete the copy. Build the rings one time in a helper
that `contour_line_length` also uses.

**Not changed:** `strip_pass` and `filter_short_groups` read the dial too. They
judge strips and emitted groups. No measured place needs the new rule there.

### Stage 2: the finding for thin wood

**Owner of the measure:** `stock/standing_islands.rs`, which is the one walk of
material above a reference.

```rust
pub struct ThinWood { pub height_mm: f64, pub width_mm: f64, pub area_mm2: f64, pub peak: [f64; 3] }
pub enum ThinWoodOutcome { Measured(Vec<ThinWood>), NotMeasurable { cell_mm: f64 } }
pub fn measure_thin_wood(stock: &TriDexelStock) -> ThinWoodOutcome
```

- Read the stock tops. Do a grey opening with a disc of radius 1 mm. Group the
  cells where the stock is more than 1.5 mm over the opening.
- The two numbers are named constants. Their doc comment names the G-SPUR
  definition and the calculation of section 8.
- Drop a group with an area under `(1 - PI/4) * r * r` = 0.215 mm2. That is what
  the opening removes from a square corner of wide wood, so it is not a rib.
- `NotMeasurable` when the radius is less than two cells (cell over 0.5 mm).
- No mesh is necessary. The measure works in a setup that is not an identity.

**Reader:** `session/compute/simulation.rs`. It measures the last stock of each
setup, which a batch run always keeps (doc comment of `retention_reads`: "the
rule keeps each segment end and each tail by the request alone"). The GUI drops
its stocks at adopt, so it computes the reading there and hands it back through
`ProjectEvidence`, as `rough_coverage` does.

**Finding:** `stock/sim_triage.rs`, new id `project.thin_wood_stays`, one for
each setup, `TriageClass::Action`, `Severity::Caution`. It never stops an
export. Text: the count, then the tallest places up to
`ADVISORY_CAP_PER_TOOLPATH` with height, width, area and position, then
"N more". It states that the wood can break or vibrate. It does not say which
operation made the wood: a batch run does not keep each stock.

### Stage 3: the wall line at the true limit (only after decision D1)

`contour_line_inset` is one cell plus the cut tolerance: 0.2 + 0.1 = 0.3 mm. The
cell is there because the raw outline and the lift both read the nearest
heightmap cell. Nearer to the wall, the lift can read the rim (D19).

The change: before `simplified_ring`, move each wall point along its normal to
the true limit with exact `point_drop_cutter` reads, then step back by the cut
tolerance. The lift of these points uses the same exact read. Only
`WallRule::RemainingStock` and `ContourRule::Region` take it. The fresh-stock
line keeps ruling D-1.

Write a separate design for this stage. It must answer these questions:

- the chord of the simplified line at an outside corner;
- the load of a pass that is 0.2 mm wider;
- the readers of `contour_line_inset` that name a margin
  (`left_stock.rs` through `line_inset_mm`, and the strip pass).

## 3. Edit list

Each stage lands alone. Run cargo through `scripts/cargo_lane.sh`.

**Stage 1**

1. `level_contour.rs`: extract the ring helper from `contour_line_length`. Make
   the forecast in `clearing.rs` use it. Gate: `--lib _p44`, `_p46`, `_5l`,
   `row35`, and the test `adaptive3d_emission_byte_parity`. No result changes.
2. Add `contour_cut_worth_mm`. Use it at both sites. In the forecast, call it
   before the 2D dry run, because it costs less. Gate: the sentry of section 4.
3. Update the texts: the doc of `min_region_cut_length_mm`
   (`operation_configs.rs`), the `ShortForecast` text (`toolpath_stats.rs`),
   `LeftWhy::ShortForecast`, and the drop rule in `adaptive3d/CLAUDE.md`. Gate:
   the folder sentries of `adaptive3d/CLAUDE.md`, then viz `--lib`, then clippy.
4. The lead runs the full program again and compares it with section 6.

**Stage 2**

1. `measure_thin_wood` with its unit tests. Gate: core `--lib standing_islands`.
2. The reader, the evidence field, the id in `diagnostics/ids.rs`, its face and
   anchor in `diagnostics/presentation.rs`, and the finding. Gate: the new
   sentry, `a_rough_island_above_the_stock_to_leave_is_flagged_g_roughcov`, the
   diagnostics tests.
3. The GUI adopt path beside `RoughCoverageMemo`. Gate: viz `--lib`, mcp.
4. `FEATURE_CATALOG.md` and `stock/CLAUDE.md`.

## 4. Sentries and injections

**Stage 1.** Use the present fixture `slot_fixture_p44(15.0)` in
`adaptive3d/tests.rs`. Its square pocket is 8 x 8 mm, the tool is 6.35 mm and
the stepover is 2.0 mm. The contour line is about 4.2 mm, but the disc removes
about 46 mm2, which is 23 mm of normal pass [I, calculated]. The test
`the_forecast_reads_a_slot_region_in_its_own_frame_p44` asserts today that this
pocket **stays, more than 9 mm tall**. So the new claim is red on the present
tree with no new fixture.

- New test `a_pocket_with_a_short_line_and_much_wood_is_cut_row34`: the stock in
  the pocket stands at the floor of the plan plus 0.3 mm at most, and no sample
  is deeper than one Depth/Pass plus 0.5 mm.
- Control `a_thin_crescent_stays_dropped_row34`: the same pocket, but the stock
  holds only a crescent 0.5 mm wide at one side. The crescent stays and the
  record says `ShortForecast`. Move the text assertion of the P44 test here.
- `a_region_under_the_cut_length_dial_is_stated_p37` stays green: its rule is
  off (`OnePassHold::Off`).

**Stage 2.** A block with two grooves and a rib 0.7 mm wide and 4 mm tall
between them. The finding must name one place, with the height and the width to
one cell. Controls: a rib 3 mm wide gives none; a square block corner gives none.

| Injection | Must go red |
|---|---|
| 1. `contour_cut_worth_mm` returns only the line length | the new pocket test |
| 2. Only the forecast uses it; the run filter keeps `polyline_length` | the new pocket test |
| 3. Count each cell in the disc, with no stock test | the crescent control |
| 4. Opening radius 0 | the rib test |
| 5. Remove the corner area limit | the square corner control |

## 5. Stop rules

- Stop if the 6 mm rest operation becomes more than 60 s longer. The estimate is
  8 entries, and the mean time for each entry of the operation is 7.1 s.
- Stop if a sample in a new hollow is deeper than one Depth/Pass, or if the
  program cuts below the target anywhere that it does not today.
- Stop if a fresh-stock operation changes by one byte.
- Stop if the new pocket test needs a new dial or a new constant.
- Stage 2: stop if the reading takes more than 2 s for one setup at a cell of
  0.2 mm. The script needs 0.5 to 0.7 s [M].

## Evidence (for the lead)

### 6. What stage 1 changes in the full program [M on a stock model]

Script `admit2.py` applies the rule to the 72 dropped regions in the log of
"Back rest 6 mm", from the top level down. It is a model, not a run of the code.

| Place (stock frame) | Level | Line mm | Swept mm2 | Worth mm | Wood mm3 |
|---|---|---|---|---|---|
| Hollow A (164, 168) | 12.75 / 8.21 | 15.3 | 78 | 52 | 235 / 101 |
| Hollow B (430, 65) | 12.75 / 8.21 | 15.1 | 86 | 57 | 257 / 87 |
| Hollow C (456, 144) | 12.75 / 8.21 | 14.7 | 84 | 56 | 251 / 26 |
| Neck side (484, 133) | 12.75 | 93.5 | 61 | 41 | 109 |
| Pit (319, 87) | 6.75 | 3.8 | 38 | 25 | 36 |

- 8 cuts pass, with 188 mm of line and 1102 mm3 of wood. The other 64 stay
  dropped: 31 have no room for a line, and 33 have a worth of 8 mm or less. No
  region is near the dial, so the result does not depend on its exact value.
- The neck side region is over the dial by its line already. Its reason is "no
  field", so stage 1 possibly does not change it. Without it: 7 cuts, 993 mm3.
- The final wood falls by 270 mm3 after the 2 mm operations (3 %), and by
  176 mm3 after the V operation. The three hollows give 167 mm3 of it.
- The second gain: the river operation meets 3.3 to 4.3 mm of wood that no plan
  holds in these hollows today. After stage 1 that wood is gone.
- Time: 1101.2 s / 155 entries = 7.1 s for each entry, all motion included. So
  8 cuts are at most 57 s. The low value of 25 s is about 3 s for each cut [I].

Limit of the rule: a full disc of a 6 mm tool is 28.3 mm2, which is 18.8 mm at a
stepover of 1.5 mm. So each full hollow that has a line passes the dial of 15.

### 7. Traced examples

- **Class 3, sea wall** (`sea.py`) [M]: after the rest operation 100 % of the
  cells stand at 0 to 0.2 mm from the wall limit of the tool, 90 % at 0.2 to
  0.4, 6 % at 0.4 to 0.6. The skin is 7.5 mm tall over about 1 m of wall.
  `contour_line_inset` decides it [C]. The sea holds 2449 of the 4410 mm3.
- **Class 4, hollows A, B, C**: section 6. The F-038 forecast in `clearing.rs`
  and the run filter in `contour_rounds` decide them [C].
- **Class 4, neck** (X 484..492, Y 145..158), 165 mm3: its floor of 12.87 is
  between the levels 12.75 and 15.706, so the wood is a terrace [I]. Stage 1
  does not remove it.
- **Class 4, corner** (X 514..520, Y 346..352), 89 mm3: the cause is open. The
  log holds no drop record at the lower levels.
- **Class 1 and 2**: the drawing makes narrow bays and a jagged edge at the
  hollows (whole triangles, `derive_wanaka_wide.py`).
- **Is the target correct?** Yes, for this question. It does not hold the river
  grooves, so a rib between two grooves reads as "at the target".

Stage 3 estimate (`near.py`): wood over the reach of the 6 mm tool is 4426 mm3
with the present result. A reach with a margin of one raster cell leaves
2231 mm3. The difference, about 2200 mm3, is 26 % of the total. The raster is
0.2 mm and the change is 0.2 mm, so this is an estimate only.

### 8. The thin limit

A rib of height h and width w is a beam that is fixed at its base. The base is
in tension across the grain. The tool pushes with q for each mm of depth.

- White oak, 12 % moisture: tension across the grain 5.5 MPa
  (`planning/data_ingest_2026-05-30/fpl_ch5_extract.md`, row "White").
- q from `material/force_line.rs`, `curti_helix0_envelope`: Ks_n 0.0768333 and
  Int_n 0.0060333. Density 0.68 x 1000 x 1.12 = 762 kg/m3. At a chip of 0.04 to
  0.10 mm, q is 6.9 to 10.5 N/mm.
- Assumption [I]: the load spreads at 45 degrees, so a length 2h carries it.
  Then the stress is 1.5 q h / w2, and the limit is w = sqrt(1.5 q h / 5.5).

| Height mm | 1.5 | 3 | 5 | 7.5 |
|---|---|---|---|---|
| Limit width mm | 1.7 to 2.1 | 2.4 to 2.9 | 3.1 to 3.8 | 3.8 to 4.6 |

The G-SPUR bar (2 mm wide, 1.5 mm tall) is the low corner of this curve. The
finding uses the bar because it is in the repository and has no assumption. A
taller rib between 2 mm and the curve is not named. The repository has no limit
for height against width.

With the smaller area limit of stage 2 the counts are 12 after the rest
operation, 307 after the river (this equals the 307 places by chance), 324 after
the 2 mm operations and 674 after the V operation. So the text must be one
finding with a count, not one for each place.

The largest ribs after the 2 mm operations: 15.0 mm2, 7.4 mm tall at
X 337..354, Y 243..255 (between a river groove and the sea), and 20.2 mm2,
4.6 mm tall at X 298..315, Y 180..186. `ribs.png` shows that they start with
"River channel 6 mm". The drawing makes them. No rule in 3D Rough removes them.

### 9. Which finding names each class today [C, and M in the log]

| Class | Finding today |
|---|---|
| 1 and 2 | none: the tool of the operation cannot reach the wood |
| 3 | `geom.rough_left_stock`, "nearer to a wall than a contour line of the planner can run" |
| 4 | `geom.rough_left_stock` names hollows A, B and C with their positions |
| Thin wood at the target | none. Stage 2 adds it |

`project.rough_leaves_islands` never measures in this job. The guard
`cell <= stl` in `measure_rough_coverage` stops it when the stock to leave is 0.
It would repeat classes 3 and 4 from the simulation, so it is not in a stage.
It is a separate row: the text of the abstention gives a wrong reason.

### 10. Rows 33 and 39 part 1

- **Row 33** (2D Adaptive, no room for a helix): no repair now. The known repair
  feeds straight down at the wall, and `i_slot` takes 12 minutes more
  (`fix_30_report.md`, sections 4 and 5). This program has no 2D Adaptive
  operation with such a strip, so it gives no count of how often it occurs. The
  finding of stage 2 names the strip when it is thin.
- **Row 39 part 1**: at the 8 listed positions the wood is already at the floor
  after the rest operation. The positions are those of the profile runs. The
  wood is the wall margin of the hollow, about 3 mm away (`r39.png`) [I]. It is
  class 3. Close part 1 with stage 3 or with decision D1. Part 2 (the high read
  in `compute/execute/curve.rs`) stays.

### 11. Open decisions

- **D1.** Class 3: keep 0.3 mm, start the design of stage 3, or add a wall
  finish pass to the job. Recommendation: land stages 1 and 2, then design
  stage 3. The skin moves the edge between wood and epoxy, which the front shows.
- **D2.** The river ribs: the operator accepts them (epoxy goes round them), or
  changes the drawing. The code only names them.
- **D3.** Classes 1 and 2 have no finding. Recommendation: none now. A finding
  "wood over the model after the last operation" needs a rule for wood that is
  meant to stay.

### 12. Limits of this evidence

One program and one setup are measured. The front setup is not classified. The
stock comes from a replay of the G-code on 0.2 mm cells, so a width under
0.4 mm is one or two cells. No new program was generated for stage 1.

## Lead rulings, 2026-12-27

1. The premise is confirmed. The lead counted the thin places (over 1.5 mm tall, under 2 mm wide) with a separate method
   (`scipy` grey opening): 5 after "Back rest 6 mm", 185 after "River channel 6 mm", 198 after the 2 mm operations.
2. **Stage 1 is accepted.** The real run must show the added time, the wood that it removes and the depth in each hollow. The
   limit of 60 s stays. The lead tells the operator the number before the commit.
3. **Stage 2 is accepted**, as a caution that never stops an export. It lands with the warning stages, after S1 and S2.
4. Stage 3 (D1): no design now. It comes back after stages 1 and 2, with a picture of the wall.
5. D2, the river ribs: the operator decides. The code only names them.
6. D3: no finding now.
7. Order of code work: warnings S1, row 43, stage 1 of this row. Row 43 and stage 1 both change `adaptive3d/`, so they do not
   run at the same time.
