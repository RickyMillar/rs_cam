# Row 43: the wedge of the first ring of a Contour Parallel rough

Marks: [C] read in the code at `c8935bac8`, [M] measured, [E] measured on an
emulated program (not a program of the planner), [I] inferred. Scripts and
programs: `~/.cache/rs_cam_lead_scratch_2026-12/design43/`.

## 1. Recommendation

1. The defect is real. The wood is 14.78 mm high in the 5l report and up to 15.50 mm in this replay [M].
2. The cause is the helix entry. It ends at the rim, up to 15.5 mm above the level. The ring then goes down along the wall.
3. Repair: Contour Parallel takes the bore rule of Geodesic Adaptive (P22b). A helix must fit inside the level region. If it does not fit, the entry is the ramp of the op.
4. The wood goes to 0 in the box, and the cut is 2.6 s shorter (197.4 s to 194.8 s of feed) [M, on the same job with a ramp entry].
5. A tool that cuts at its centre gets no rule, so its motion stays bit for bit.

## 2. Decided design

All sites are in `crates/rs_cam_core/src/adaptive3d/`. No new type is necessary.

**The rule: `path.rs`, `entry_bore_rule` (line 1974).** It is the one owner of
the question "does this op plan its helix as a bore". It gives `Some` in two cases:

- `(GeodesicAdaptive, Helix)`: as now, for each tool.
- `(ContourParallel, Helix)`: only when `crate::tool::body::core_of(cutter)` is `Some`.

Each other pair gives `None`. Name each variant (no wildcard arm).
Both `Some` cases build `EntryBoreRule` with the same code.

**The region: `clearing.rs`, `clear_z_level_contour_parallel` (line 2055).**

- The region is the set of outlines of `material_grid`, the grid that the function
  already builds at line 2085.
- That grid holds tool-centre positions: `SurfaceHeightmap` holds drop-cutter Z [C].
  Thus the region takes NO inset. Do not call `adaptive::bore_region`: it insets by the tool radius.
- That grid already obeys the area mask, the one-pass rule, the centre clip and the
  rest filter [C, `build_material_bool_grid`]. A bore inside it obeys them too.
- Build the region only when `ctx.entry_bore.is_some()`. Else use an empty `Vec`.

**The outlines helper.** `strip_pass` (`level_contour.rs:1711`) has a closure
`outlines`: `marching_squares_bool_grid`, then the filter `len() >= 3`, then
`Polygon2::new`, then `detect_containment`. Make it one function, and call it from both places:

```rust
/// The outlines, with their holes, of a padded cell grid.
pub(super) fn grid_outlines(
    padded: &[bool], rows: usize, cols: usize,
    origin_x: f64, origin_y: f64, cell: f64,
) -> Vec<crate::polygon::Polygon2>
```

Put it in `clearing.rs` beside `build_material_bool_grid`. The origin is the origin
of the PADDED grid. `build_material_bool_grid` returns that origin; `strip_pass` computes it.

**The pushes.** The function has five `push_segment_with_stamp` calls (lines 2229,
2241, 2382, 2395, 2410). Each one takes `&ctx.stamp_drape_with_bore(&region)`. With
no rule this drape is equal to `stamp_drape()` [C, line 751].

**What then works with no more code** [C]:

- `plan_entry` asks `BoreAt::entry_bore`: a helix where one fits, else `EntryBore::Fallback`.
- The planner stamps the legs that ship, not a vertical column.
- The emitter writes the ramp and one `HelixCoreFallback` record.
- `feasibility.rs`, `helix_core`, makes one warning for each toolpath
  (`safety.helix_inside_core`). It refuses nothing.

**When a helix fits.** The first ring is `min(R, stepover / 2)` inside the grid. In the
box this is 2.75 mm, and the core radius is 4 mm. So the entry is a ramp. A stepover of
about 8 mm or more gives room for a helix [I].

## 3. Edit list

| Step | Edit | Gate |
|---|---|---|
| 0 | Write the sentry (section 4). Change no source | The core cases are red with the numbers of table E1. The control case is green |
| 1 | Add `grid_outlines`; `strip_pass` calls it | `--lib adaptive3d`: the same 6 known reds and no other. No motion change |
| 2 | Region and five drapes in `clear_z_level_contour_parallel` | As step 1. No motion change, because the rule is still `None` |
| 3 | `entry_bore_rule` gives the Contour Parallel rule | The sentry is green. Then the list below |
| 4 | Texts: the docs of `entry_bore_rule`, `EntryBoreRule`, `StampDrape::bore`, `BoreAt::region` ("Geodesic Adaptive" is no longer the only style); the header of `g_ringwedge` (its paragraph on contour-parallel); `adaptive3d/CLAUDE.md` | `CLAUDE.md` has 3993 of 4000 characters: replace text, do not add |

Steps 1 and 2 can land alone. Step 3 needs step 2. Land step 0 with step 3.

After step 3 run, through the lane, one at a time and with `timeout`:

- `g_ringwedge`, `k5_centrecut`, `p22b`, `p39`, `g_centrecut`, `d48`, `d55`, `a_rough_takes_one_pass_per_layer`;
- `adaptive3d_emission_byte_parity`, `g_plansimgap`, `by_area_walls_cut_each_region_level_c4b`;
- `--lib adaptive3d`, viz `--lib`, then clippy.

**Known reds before this work** (`fix_5l_report.md`): 6 in `--lib adaptive3d`, 1 in
`g_adaptpassload`, 5 in `adaptive3d_emission_byte_parity`, `g_boardrapid`,
`k5_centrecut::a_refused_later_entry_moves_along_its_cut`, and
`a_rough_takes_one_pass_per_layer`. Record them on the base tree first. Compare names AND messages.

**Two program checks for the lead**, with a CLI built after step 3:

- `v/yes.toml` (centre-cutting tool): the G-code is byte-identical to `v/yes.nc`.
- `v/cp.toml` (core tool, helix): the moves are equal to `v/ramp.nc`. Only header lines differ [I].

## 4. Sentry

File: `crates/rs_cam_core/tests/a_contour_parallel_rough_of_a_core_tool_leaves_no_wedge_g_cpwedge.rs`.
Take `bulk_18`, `pocket_block`, `op01`, `kinematics` and `replay` from the row 5l
sentry. Move them to `tests/common/` so that they have one owner. Set
`clearing_strategy: ContourParallel`.

**The measure.** Do not search for closed lines: a ring stops one planner cell (1.5 mm)
before its start, so that search finds nothing. Instead:

1. Replay the emitted program in a fresh stock.
2. Make the reference: each feed move with both centres inside the pocket, flat at the floor.
3. The wedge is the wood above floor + 0.3 mm where the reference is at the floor.

| Case | Claim | Today [M] |
|---|---|---|
| Box, helix | wedge area at most 2 mm² | 801 mm² |
| 40 mm pocket, helix | the same | 993 mm², the whole floor |
| Two pockets, By Area, helix | the same | 918 mm² |
| Box, helix, stepover 12 mm | the same, and at least one entry is a helix (no fallback record for it) | not measured |
| Box, helix, centre-cutting tool | no `HelixCoreFallback` record; each entry is a helix of the full radius of the op (5.4 mm) | holds [I] |

Each core case also claims: cut moves at each of the four levels; no entry in
`non_centre_cutting_descents`. The first three also claim one or more
`HelixCoreFallback` records with `fallback: Ramp` and `fit_mm > 0`.

The limit of 2 mm² comes from the ramp programs: 0 in five cases, and one cell of
0.25 mm² in the sixth [M]. The sentry has a smaller cell, so confirm it at step 3.

**Injections that must go red**

1. `entry_bore_rule` gives `None` for Contour Parallel: the first three cases are red on area.
2. The ring entry (line 2229) takes `ctx.stamp_drape()`: the same cases are red.
3. The region is empty: `fit_mm > 0` is red, and the 12 mm stepover case is red (no helix).
4. The rule drops the `core_of` condition: the centre-cutting case is red on the helix radius (2.75 mm, not 5.4 mm). It makes no fallback record, because its core floor is 0. So the claim on the radius is necessary.

## 5. Stop rules

- A centre-cutting program changes by one byte: stop.
- A core case still has a wedge after step 3: stop and send the replay numbers. Do not raise the limit.
- A case loses all cut moves at a level: stop. A refused ramp sets `cursor.core_blocked`, and Contour Parallel does not enter again. A ramp op does this today, but a helix op must not start to do it without a report.
- A test outside the known reds goes red and is not in section 6: stop.
- Do not add an overlap, a new ring order or a new finding. Those are not in this row.

## 6. Pinned values that can move

Only a test with Contour Parallel AND a core tool AND a helix entry can move [C].

- `g_centrecut` (`a_rough_with_a_non_centre_cutting_bit_keeps_its_limits`): its Helix row has a
  stepover of 6 mm, so the fit is 3 mm and the entry becomes a ramp [I]. The claims stay true.
  But the row then no longer tests the pitch clamp of `emit_helix`. Set the stepover of that row to 12 mm.
- `a_rough_takes_one_pass_per_layer`: each case enters with a plunge or a ramp, so no case moves [C, lines 249, 285, 321].
- Saved user jobs with this style, a core tool and a helix: the G-code changes. State it in the commit.

## Evidence (for the lead)

### E1. Is the replay correct? (question 1)

Yes. Two independent programs, my `replay.py` and `lead/cut/30/pit/hf2.c`, agree on
`b_cp.nc` [M]. At Y 33.8 the wood over the floor is 14.72 mm at X 42 and 1.06 mm at X 152:
a slope of 1/8, the descent limit of the core. The 5l design found 0 because its
script read only lines that close on their start.

### E2. The cause (question 2) [C]

1. `clear_z_level_contour_parallel` cuts the outer ring first, `min(R, stepover/2)` = 2.75 mm inside the tool-centre region.
2. The helix has a radius of 5.4 mm. With R 9 it sweeps 14.4 mm, and the wall is 11.25 mm away. So it sweeps over the rim.
3. `emit_helix` (`dressup/entry_descent.rs`) holds the helix above the model. It ends at Z 23.6 to 23.75 at each level [M].
4. `CoreZone::clamp_descents` (`tool/body.rs`) then lets the ring go down at 1 in 8. The levels need about 24, 57, 90 and 123 mm of path.
5. The ring stops before its start, and the later rings are farther from the wall.
6. The cleanup reads the planner stock. The planner stamped the entry as a vertical column and thus reads that the line is cut.

### E3. Which cases have it (question 3) [M]

`meas.py`; feed seconds + rapid seconds. The ramp column is the proxy of the repair.

| Case | Helix: max, area, volume | Time | Ramp: volume | Time |
|---|---|---|---|---|
| Box, Global | 15.50 mm, 801 mm², 5434 mm³ | 197.4+5.6 | 0 | 194.8+5.6 |
| Box, By Area | same wedge | 147.7+1.7 | not run | |
| Two pockets, Global | 15.50, 920, 8542 | 369.1+10.0 | 1 mm³ (one cell) | 368.7+10.0 |
| Two pockets, By Area | 15.50, 918, 9535 | 147.7+2.2 | 0 | 142.5+2.2 |
| Slot 140 x 26 mm | 15.50, 1282 of 2498, 4532 | 94.7+4.3 | 0 | 90.6+4.3 |
| 40 mm pocket | 15.50, 993 of 993, 8030 | 55.9+4.5 | 0 | 52.6+4.5 |
| 28 mm pocket | 15.67, 464 of 464, 6755 | 21.5+1.1 | 0 | 19.1+1.3 |

- **Ramp and plunge entry: no wedge.** Box with plunge: 0, 192.7+5.6 s.
- **Rest rough: yes.** A 10 mm core tool after the helix rough leaves 2097 mm³, up to 16.39 mm. With a ramp it leaves 133 mm³; its feed time is 70.6 s in both.
- **Rest rough in a 14 mm channel:** helix 610 mm³ in 32.7 s; ramp 3.1 mm³ in 37.7 s. The repair ADDS 5.0 s here. A part of it cuts the wood that stays today; the rest is the longer ramp. I did not separate the two parts.
- **Centre-cutting tool, box:** 90 mm³ on 9 mm² at one corner, up to 13.53 mm. It is small, but it is real. This design does not change it (section E6).

Contour Parallel is the default style (`default_clearing_strategy`, `compute/operation_configs.rs:2048`) [C].
No program had a finding that names the wedge. The two small pockets had
`safety.non_centre_cutting_descent`, for a different reason: wood under the core.

### E4. The repairs (question 4)

Box, four levels. Today: 197.4 s of feed.

| Repair | Wedge | Feed | Against today |
|---|---|---|---|
| **D. Bore rule, else ramp** (chosen) | 0 | 194.8 s | -2.6 s [M] |
| A. Inner ring first, helix at the inner ring | 0 | about 188.6 s | about -8.8 s [E] |
| B. The ring goes on past its start | 132 mm³ stay at the start corner | 206.6 s | +9.2 s [E] |
| C. Helix 6 mm inward, then a link at the level | 0 | about 188 s | about -9.4 s [E] |

How I got A, B and C: `emu43.py` takes the rings of the real programs. The helix feed is
3378 mm/min, the mean of the first bore chords of `design5l/box/b.nc`. A and C hold no rim
laps, so I added the 64.0 s that `ramp.nc` uses there. The links run at the ring feed. The planner
did not make these programs, so load limits on the new links are not in the numbers.

Why D, although A and C are about 6 s faster in the box:

- D uses a rule that ships in Geodesic. It adds no second entry rule, and it also corrects the planner stamp.
- A does not help a region with one ring, and small pockets lose their full floor today. It also reverses the order of each cut, and the outer ring then has wood on a different side [I].
- C has no room in the slot and in the small pockets, so it needs D as its fallback. It is an addition to D, not a replacement.
- B costs time and leaves wood.

### E5. A region that I rejected

"All free cells of the level" gives a helix more room in a rest rough. But it needs a
new rule, and a bore could then go into a different area or into wood that the
one-pass rule holds off. The material grid cannot do this.

### E6. One general check (question 5)

Yes, one check can find a wedge of each style, and it belongs to row 42:

1. The planner stamps the moves that the emitter ships for each `EntryBore::OpStyle` helix, and `emitted_entry_end` returns the real end.
2. At the end of each level, the planner compares its stock with `level_floor_z` at the centres of the cuts that it shipped.
3. Wood that stays is a new `LeftWhy` variant in `left_stock.rs`, in the finding `geom.rough_left_stock`.

Without step 1 the check sees nothing, because the planner stock is wrong. Row 43
corrects the stamp only for a core tool in this style. Row 42 must still correct:

- a centre-cutting tool in Contour Parallel (the 9 mm² corner);
- the entries of `level_contour::emit_run`, which take `ctx.stamp_drape()` in each style [C, line 741].

### E7. Not verified

- No test and no build ran. The equality of `cp` and `ramp` after the repair is inferred from the code.
- The 12 mm stepover case is not measured.
- A refused ramp in Contour Parallel leaves wood and makes no record [C]. No case here showed it.

### E8. Open decisions for the lead

1. Does repair C get its own row, after D? It can save about 6 s in the box, and nothing in a narrow pocket.
2. Is +5.0 s in the channel rest rough acceptable? I recommend yes: the wood up to 16.39 mm goes away.
3. Until step 3 lands: a ramp entry prevents this defect in Contour Parallel. Row 43 now names only the Geodesic style as the alternative.

## Lead rulings, 2026-12-27

1. **Repair D is accepted**: Contour Parallel with a core tool takes the bore rule, else the ramp. A centre-cutting tool keeps
   its motion bit for bit.
2. Repair C (helix inward, then a link) gets no row now. It only saves seconds, and the operator parks such rows.
3. The channel rest rough (+5.0 s): not decided. The implementer splits the time into the part that cuts wood that stays today
   and the rest. If the rest is over 1 s, the lead asks the operator before the commit.
4. Row 43 now also names the ramp entry as a way round. The default entry of a new 3D Rough is Plunge, which a core tool turns
   into a ramp, so a new op does not have the defect. A saved op with a helix can have it.
5. The implementer starts when stage S1 of the warnings is committed. The base is then that commit.

6. **Operator, 2026-12-28: "yes on wedge".** The added time of the two special cases (+8.6 s and +5.0 s) is accepted. The general
   rule from the same message: a repair may add time that cuts wood; the lead checks that no job gets much longer ("I just dont
   want to add hours to my jobs").
