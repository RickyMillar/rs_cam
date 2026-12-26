# Design 7 and 8: the 2D clearing faults (A-1, A-2, A-3, A-4, A-5, A-8)

Date 2026-12-26. Base: HEAD `58907b322`. Marks: [C] read in the code, [M] measured, [I] inferred.
Data: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/design78/` (scripts, projects, programs).
CLI: `cli_f17`. Times: `rs_cam_cli nc-time`, default preset. Paths below start at `crates/rs_cam_core/src/`.

## 1. Recommendation

1. All six faults are still there [M]. Repair five of them in five stages. Park A-5.
2. Order by damage: S1 A-3, S2 A-1, S3 A-8, S4 the lost first row (A-2 and A-4), S5 the last strip (A-2 and A-4).
3. S1 is first: Adaptive 2D at default strategy leaves a whole pocket uncut and says "Done".
4. S2 and S3 stop cuts of 1.4 to 3.8 mm into the part. They need a Helix entry or dogbones, which are not defaults.
5. S4 and S5 cut wood that stays at a wall, up to 5.0 mm wide. S5 adds a cut only where that wood stays.

## 2. The decided design

### S1. A-3: the search for the nearest material sees the whole grid

Owner: `MaterialGrid::find_nearest_material_where` (`adaptive/material_grid.rs`).

- The last call, "Final full scan as fallback", uses `max_radius` (1.5 x the grid size). It is not a full scan [C].
  Change its radius to `f64::INFINITY`. `find_nearest_material_in_radius` clamps to the grid [C].
- Keep the growing-radius loop. A search that found a cell before finds the same cell, thus the program keeps its bytes.
- `adaptive/search.rs` holds a copy with the same limit: `find_nearest_material_spread` and `find_nearest_material_spread_in_radius`.
  Delete both. The caller gives the endpoint test (`EndpointGrid::any_within` at the cell centre) as the `keep` closure.
  Keep the fallback to plain nearest material at the call site.
- Do not change the start `P2::new(0.0, 0.0)` in `adaptive/path.rs`. That change moves the bytes of good jobs. Park it.

The finding (so that the next cause is not silent), in `generate_adaptive` (`compute/execute/clearing_2d.rs`):

- Condition for one piece and level: the seed is `LevelSeed::Fresh`, `level_tp.moves` is empty, and `tool_centre_pieces(piece, radius)` is not empty.
- Record the area of the piece once, not once per level, in `GenerationFindings::truncated_core_mm2`.
  Add one small `RecordFindings` type in `compute/execute/findings.rs` for it.
- The existing diagnostic `geom.standing_material` then shows it, with its WARNING in the G-code. Generation and export run.
- Its message says "the rings of the toolpath ended before they covered it". Change the text so that it is true for both causes.
- Do not record for `LevelSeed::Material`. A rest level can be empty for a good reason.

### S2. A-1: a helix entry stays in the area of the tool centre

Owner: a new capability in `OperationTransformCapabilities` (`compute/catalog.rs`):

```rust
/// Where the circle of a helix entry may lie.
pub enum HelixRoom {
    Unbounded,         // `new`: each op that this design does not name
    PlannedRegion,     // Adaptive 2D: the region also bounds the arc fit
    ToolCentreRegion,  // Pocket, Zigzag
    Nowhere,           // Profile: always the ramp
}
```

- `entry_containment_regions` (`session/compute/clip_entry.rs`) reads `helix_room`, not `helix_floor_lap`:
  `Unbounded` gives `None`. The two region variants give the pieces, as today. `Nowhere` gives `Some(vec![])`.
  A `view` that fails gives `Some(vec![])` for the region variants, thus a ramp and not a free helix.
- `helix_floor_lap` keeps its own meaning (the flat last lap). Do not set it for Pocket, Zigzag or Profile.
- `arc_fit` (`compute/execute/dressup_apply.rs`) reads the same field today.
  Give it the containment only for `PlannedRegion`. Else the arcs of each Pocket job can change.
- The entry arm in `dressup/mod.rs` needs no change [C]. Rows in `compute/catalog/capabilities.rs`: a new `TRANSFORM_POCKET` = `TRANSFORM_DEPTH_ORDER` + `ToolCentreRegion`.
  Pocket and Zigzag use it in `registry.rs`. Waterline keeps `TRANSFORM_DEPTH_ORDER`.
  `TRANSFORM_PROFILE` gets `Nowhere`. `TRANSFORM_ADAPTIVE_2D` gets `PlannedRegion`.
- Only the `EntryStyle::Helix` arm reads the containment [C]. A job with entry ramp or none keeps its bytes.

### S3. A-8: a dogbone only at an inside corner of a stated wall

Owner of "which side is the material": `dressup/lead_side.rs`. Move the first half of `pass_lead` into one function:

```rust
/// The side of the material of the closed pass that starts at `moves[at]`:
/// `Some(true)` = left of travel. `None`: no stated side, both sides, or no ring.
pub(super) fn material_left_of(moves: &[Move], at: usize, ring: Range<usize>,
    closed_passes: &[ClosedPassSide]) -> Option<bool>
```

- `pass_lead` calls it. It keeps its `probed` case and its `BothSides` case. The lead output keeps its bytes.
- `apply_dogbones` (`dressup/mod.rs`) walks the passes, not the triples of moves. It uses `produced.closed_passes`, which it already holds.
  The ring range is the one that the lead stage uses: from the plunge to the next rapid.
- In a pass with a stated side, a corner gets a notch when all three are true:
  1. the three moves are linear and at one Z (as today);
  2. the path turns to the side opposite the material;
  3. the turn is at least `PI - max_angle` (as today) and it is not a reversal.
- The ring is closed. When the last ring move ends at the start, test that corner also, with the first ring move as the next move.
  Put its notch after the last ring move.
- Each other pass gets no notch: an open pass, a pass on the line, Adaptive 2D, Zigzag, and each 3D op with no stated side.
- Delete the loop `1..moves.len() - 1` over all moves.
- The notch length stays `tool_radius`. A-9 decides that number. See section 6.
- Do not hide the lost effect. When `dogbone` is on and the program has no stated closed pass, add one note to the toolpath diagnostics:
  "Dogbones are on, but this operation has no wall pass. No dogbone was cut." It is a note, not a gate.

### S4. A-2 and A-4, first fault: a row on the edge of the area is kept

Owner: `ops/zigzag.rs`. One tolerance: `LATTICE_EPS * stepover`. It is there already and has that purpose [C].

- `scan_line_intersections` compares `da` and `db` with an exact zero. The offset gives the two ends of the lowest edge with a
  difference of 3.55e-15 mm (180 degrees) or 4.9e-15 mm (270 degrees) [M]. The row then has length zero, and it is lost.
  Set `da` or `db` to 0.0 when its size is at most the tolerance. Do it before the `above` test, for both ends.
- `scan_line_intervals` and `scan_line_intersections` get the parameter `on_line_tol: f64`.
- The row loop uses `perp_pos > perp_max + tol`.
- All callers get the repair: Zigzag, Pocket (zigzag pattern), Face, VCarve, Inlay, the slot clearing of Adaptive.

### S5. A-2 and A-4, second fault: wood stays at a wall that no row reaches

**Zigzag and Pocket with the zigzag pattern.** New function in `ops/zigzag.rs`:

```rust
/// The runs of the inset walls where the rows leave more wood than the
/// cusp that they leave at a wall square to them.
pub(crate) fn wall_runs(inset: &[Polygon2], rows: &[[P2; 2]],
    tool_radius: f64, stepover: f64) -> Vec<Vec<P2>>
```

- The limit has a derivation, no new constant. At a wall square to the rows, the row ends are one stepover apart.
  They leave a cusp of `R - h`, with `h = sqrt(R^2 - (stepover/2)^2)`. The operator accepts this cusp when they set the stepover.
- Test, exact, with no samples: shift each inset edge by `h` toward its wall. Subtract the interval that each row covers
  (the row as a capsule of radius `R + LATTICE_EPS * stepover`; capsule and line give one interval). What remains is a run.
- When `stepover / 2 >= R`, use `h = 0`.
- Join runs that touch at a vertex. Also join two runs of one ring when the covered gap between them holds at most one row end.
  Without this rule a slanted wall gives 49 short runs and 6m00s; with it, 1 run and 2m31s (before: 2m19s) [M].
- Do this test on the inset of the whole outline and the rows of the whole outline, once in `prepare`. For a rest piece, keep only
  the parts of the runs that lie on the inset boundary of that piece. An edge of a rest clip is not a wall (B8, B9).
- An inset piece that no lattice row crosses first gets one row at its own lowest edge. Else its run is a full slot at the op feed.
  `dressup/slot_rows.rs` caps that row. Do not do this for a rest piece.
- `ZigzagRaster::Geometry` becomes a struct `{ rows: Vec<[P2; 2]>, wall_runs: Vec<Vec<P2>> }`. `emit_level` cuts the rows, then the runs,
  with the same envelope as a row (`emit_path_segment_with_intent`, intent `ClearingCut`). The entry dressup then gives each run its ramp.
- The direction is that of a Pocket wall ring: `climb` of the config for Pocket, `climb = true` for Zigzag.
- A run is an open pass. It states no side. It gets no dogbone and no closed-pass lead.

**Face.** The area is a rectangle, thus one row is enough. Owner: `FaceLattice` (`ops/face.rs`).

- Add `last_row: Option<f64>`, the perpendicular position of the extra row. It is `Some(perp_max)` only when
  `last lattice row + R < far edge of the STOCK - tol`. Compare with the stock, not with the rectangle that `stock_offset` grows.
  With stepover 4 and 5 the last row already passes the stock edge, and an extra row cuts only air [M].
- `of_rect` gets the stock edge from `FacePass` in `clearing_2d.rs`.
- A rest piece cuts the extra row only when its own range reaches that position. The fresh row owns the direction (B8).

VCarve, Inlay and the slot clearing of Adaptive do not get S5. They have their own wall passes or their own mop.

**Shared owners.** A-2 and A-4 share the row kernel. A-3 and A-5 share `truncated_core_mm2`. A-8 shares `lead_side.rs` with the leads. A-1 stands alone. S5 comes after S4, because S5 reads the rows that S4 restores.
The other stages do not depend on each other.

## 3. Edit list, with a gate after each step

Run each cargo command through `scripts/cargo_lane.sh`, inside `timeout`. One stage is one agent and one commit.

| Step | Edit | Gate |
|---|---|---|
| S1.1 | Infinite last radius; delete the copy in `search.rs` | core `--lib` tests of `adaptive`, `adaptive3d`, `material_grid`; `adaptive_property_harness`; `adaptive_plans_every_inset_piece_g_adaptpieces`; `a_clearing_cut_holds_the_pass_load_g_adaptpassload` |
| S1.2 | The finding, its message | sentry S1; `a_pocket_reports_an_uncut_core_g_ringdrop` |
| S2.1 | `HelixRoom`, rows, `clip_entry`, `arc_fit` | sentry S2; `every_op_states_its_capabilities_w2_4`; `every_op_states_its_entry_contract_k4`; `one_entry_rule_two_emitters_p29_8`; `a_helix_leaves_no_core_and_a_ramp_never_outruns_the_feed_g10` |
| S3.1 | `material_left_of`, `pass_lead` calls it | the lead tests in `dressup/tests.rs`: no byte moves |
| S3.2 | `apply_dogbones` by pass, the note | sentry S3; `dressup/tests.rs`; `arcfit_gate_population_d4`; `dressup_span_invariants`; `transform_provenance_fingerprints` |
| S4.1 | The tolerance in the row kernel | sentry S4; lib tests of `ops::zigzag`, `ops::face`, `ops::vcarve`, `ops::inlay`; `face_stock_top_frame_f028` |
| S5.1 | `wall_runs`, `ZigzagRaster` | sentry S5; `layered_framework_owns_the_ladder_w3`; `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`; `a_raster_feeds_its_slot_line_unlifted_g_zigzagslot` |
| S5.2 | `FaceLattice::last_row` | sentry S5; lib tests of `ops::face`; `param_sweep` |

After each stage also run `every_op_keeps_its_toolpath_g_opgolden`, viz `--lib`, mcp, clippy, and the lead's `nc-time` comparison.

## 4. Sentries and injections

Measure the emitted program and the swept area, not the plan. Each injection must turn the sentry of its stage red.

**S1.** 18 x 17 mm pocket, D5, at X 0, 30, 100, -80, and the same in Y: each cuts.
A 40 x 40 and an 18 x 17 region in one op: both cut. Injections:
1. Put back `max_radius`: the small pocket is lost. The sentry then also reads `geom.standing_material`.
2. Put back the limit and remove the finding: the finding assert goes red. 3. Ignore `keep`: the lib test of the endpoint search goes red.

**S2.** L pocket 55 x 48 mm, D5 and D8, Helix, for Pocket, Zigzag, Profile Outside and Inside: the swept area leaves the allowed side by
no more than the path tolerance. Pocket, D8: at least one inner ring keeps a helix. Entry ramp: the bytes are the same as before. Injections:
1. `Unbounded` for Zigzag. 2. The drawn outline without the inset. 3. `Unbounded` for Profile. 4. Give `arc_fit` the region for Pocket: the ramp-byte assert goes red.

**S3.** Trapezoid, Adaptive, dogbones on: nothing past the wall, bytes the same as with dogbones off, and the note is there.
L profile Inside: five notches, one at the start corner. L profile Outside: one notch, at (24, 24). Injections:
1. Accept a pass with no stated side. 2. Skip the start corner. 3. Reverse the side test. 4. Remove the note.

**S4.** Rectangles of `a2c.py` at 0, 90, 180 and 270 degrees: the first row lies on the near inset edge, and no plunge has no row after it.
Face 97 x 71 mm at XY zero: the first row is at Y0. Injections: 1. Tolerance 0. 2. Snap only `da`. 3. Keep the strict `perp_max` test.

**S5.** Rectangle 44 x 31, L, 30 degrees, island, circle, trapezoid, D6: no wood wider than the limit stays at a wall, nothing is cut past a wall.
A rectangle whose last row lies on the far wall: no run, and the same bytes. Face stepover 6, 7, 8, 9.5: no strip; stepover 4 and 5: no extra row. Injections:
1. Drop the runs. 2. Read only the exterior ring: the island goes red. 3. Compare the Face row with the grown rectangle: stepover 4 gets a row, red.
4. Remove the join rule: the 30-degree job has more than one run, red.

## 5. Stop rules

Stop and report to the lead when one of these occurs. Do not repair the test.

1. A golden moves for an op that the stage does not name in section 8.
2. S1: a job that cut all its material before changes one byte.
3. S2: a ramp leaves the area, or an entry disappears.
4. S3: a true notch of a Profile or Pocket corner disappears, or a lead changes.
5. S4: more than the lost row, and the row directions after it, changes. The parity of a row index must not change.
6. S5: a cut goes past a wall by more than the path tolerance; or a run is shorter than the row tolerance (float noise);
   or the simulated radial load of a run is more than that of a row.
7. A stage adds seconds to a job of section 7 that has no fault.

## 6. What this design needs from the operator decisions

- A-9 (notch length): nothing. S3 keeps `tool_radius`. When the ruling comes, one line in `apply_dogbones` changes.
- A-7 (boundary as clip or as area): nothing. The helix room and the wall runs read the drawn area, not the boundary.
  If A-7 makes the boundary an area, both follow it through the same regions [I].

## Evidence (for the lead)

### 7. Each finding: damage and seconds

**A-3** [M] `a3_1.py`, `a3_3.py`, `a3_6.py`. Default strategy `ContourParallelHybrid`; `ContourParallelNarrow` also fails.
The 18 x 17 mm pocket (D5) cuts at X offset 29.3 and gives 0 moves at 29.9 and more. Limits: 29.375 mm for that pocket;
32.25 for 20 x 20 D6; 23.25 for 14 x 14 D6; 64.5 for 40 x 40 D12.
An op with only that pocket is loud ("generated ZERO cutting moves", Blocked).
An op with two regions is silent: "Done", "0 to act on", and 306 mm² of the drawing stays uncut.

| Job | Before | After | Note |
|---|---|---|---|
| 40 x 40 + 18 x 17 | 2m05s (0 feed moves in the small pocket) | 4m20s (221) | after = the same part moved by -45 mm, where the base CLI finds both |
| 18 x 17 at X30 | 0 s (0 moves) | 4m41s | after = the same pocket at X0 |

The added time cuts wood that must go.

**A-1** [M] `a1.py`, `a1p.py`. L 55 x 48 mm, depth 3, stepover 0.4 D. With entry ramp or none: 0 to 0.009 mm past the wall.

| Op, tool | Past the wall with Helix | Area | none / helix (before) / ramp |
|---|---|---|---|
| Pocket D5 | 1.5 mm | 12.79 mm² | 60 / 78 / 97 s |
| Pocket D8 | 2.4 mm | 32.76 mm² | 33 / 48 / 51 s |
| Zigzag D5 | 1.5 mm | 122.61 mm² | 131 / 235 / 338 s |
| Zigzag D8 | 2.4 mm | 192.69 mm² | 76 / 179 / 198 s |
| Profile Outside D6 | 1.407 mm into the part | 3.96 mm² | 14 / 20 / 23 s |
| Profile Inside D6 | 1.8 mm | 18.43 mm² | 13 / 18 / 22 s |

After = the ramp column for Zigzag and Profile, because their entries start on the edge of the area and no circle fits [C].
For Pocket the ramp column is the upper limit: inner rings keep a helix that fits. The safe path needs this time.
The default entry of these ops is Ramp [C], thus a default job keeps its time. Trace with Helix on the same L: no cut past the groove [M] `a1t.py`.

**A-8** [M] `a8.py`, `a8b.py`. Dogbones on.

| Op | Fault | Without / with dogbones (before) | After |
|---|---|---|---|
| Adaptive D5, trapezoid | 19 spots past the wall, worst 2.412 mm; 15 not at a corner | 685 / 743 s | 685 s |
| Adaptive D8 | 12 spots, worst 3.838 mm; 5 not at a corner | 366 / 375 s | 366 s |
| Pocket | the start corner has no notch | 88 / 92 s | one more notch, 2R of feed [I] |
| Profile | the same: 4 notches of 5 on an L | 12 / 12 s | the same [I] |
| Zigzag | none | 135 / 135 s | 135 s |

The inner rings of a Pocket also state a side [C], thus they keep their notches. These notches stay inside the pocket. This is not a fault, and S3 does not change it.

**A-2 and A-4, the lost first row** [M] `a2c.py`, `a2d.py`, `a4b.py`. Zigzag D6: lost in 8 of 8 rectangles at 180 degrees, 1 of 8 at 0 degrees, 0 of 8 at 90 degrees.
It leaves a strip of 2.4 mm, and a plunge with no row. Face at the default offset loses it in each 97 x 71 job at XY zero.
The row returns 1 to 2 s on the Zigzag jobs (0 against 180 degrees: 227/225, 66/65, 100/98, 76/74, 109/108 s).
For Face at stepover 4 and 5 the lost row leaves no strip, but the next row then cuts more than its stepover. The restored row costs one row time.

**A-2 and A-4, the last strip.** After = the base program plus the runs, with a straight plunge [M] `emu2.py`, `emu4.py` (`emu.py` for 3.0 mm).

| Zigzag D6, depth 2 | Strip before | After (limit) | Seconds |
|---|---|---|---|
| Rectangle 44 x 31, stepover 2.4 | 1.0 mm, 47.0 mm² | 0.24 (0.25) | 66 to 72 |
| Rectangle, stepover 3.6 | 3.4 mm, 157.3 mm² | 0.54 (0.60) | 42 to 49 |
| L, stepover 2.4 | 1.2 mm, 70.5 mm² | 0.24 (0.25) | 103 to 114 |
| L, stepover 3.0 (no strip over the limit) | 0.375 | 0.375 (0.402) | 87 to 87, no run |
| L, stepover 5.4 | 4.2 mm, 190.5 mm² | 1.216 (1.692) | 47 to 58 |
| L, 30 degrees, 2.4 | 1.5 mm, 52.4 mm² | 0 | 139 to 151 |
| Island 11 x 9 in 60 x 45, 2.4 | 1.5 mm, 60.2 mm² | 0.24 | 136 to 153 |
| Circle 50 mm, 2.4 | 2.1 mm, 53.3 mm² | 0 | 111 to 121 |
| Trapezoid, 2.4 | 2.5 mm, 177.1 mm² | 0.259, 0.5 mm² | 85 to 104 |

| Face D10 on 97 x 71 | Strip before | Rows added (S4 / S5) | Seconds |
|---|---|---|---|
| Stepover 4; 5 | 0 | 1 / 0 | 143 to 152; 118 to 128 |
| Stepover 6 | 1.0 mm, 91 mm² | 1 / 0 | 93 to 102 |
| Stepover 7 | 2.0 mm, 185 mm² | 1 / 0 | 85 to 94 |
| Stepover 8 | 3.0 mm, 466 mm² | 1 / 1 | 68 to 87 |
| Stepover 9.5 | 4.5 mm, 426 mm² | 1 / 0 | 60 to 69 |
| Stepover 8, `stock_offset` 0 | 5.0 mm, 552 mm² | 0 / 1 | 64 to 72 |

The last job keeps 1.6 mm cusps at the row ends. They come from the chosen stepover, not from this fault.
With the default Ramp entry each run also costs one ramp. A ramp job of the first rectangle takes 139 s against 66 s for all its rows [M].

**A-5: park** [M] `a245.py 5`. Pocket contour D8. Nothing stays at a stepover of 0.6 D or less. At 0.7 D: L 1.3 mm², hexagon 10.8 mm².
At 0.8 D: rectangle 33.4 mm² (2.2 mm wide). At 0.95 D: corner posts of 5.3 to 6.6 mm².
Each case prints `WARNING Part geom.standing_material` in the program, except one of 0.4 mm², which is under the 1 mm² floor.
The wood stays, the part and the tool take no damage, and the warning is there. The repair in `refute_A.md` 6 stays valid.

### 8. Tests and goldens that can move

- S1: only a job that lost material before. Else the search gives the same cell.
- S2: the capability table test (a new column), and each golden of Pocket, Zigzag or Profile with Helix. No golden with Ramp or None.
- S3: tests in `dressup/tests.rs` that build an open path with no `closed_passes`
  (`test_dogbone_overcut_distance`, the three `apply_dogbones_*` tests). Give them a stated closed pass. The pinned length R stays.
  Also `arcfit_gate_population_d4`, `a_sample_states_its_cut_kind_p29_3`, `no_removing_sample_is_outside_the_gates_p29_6`, `one_record_on_every_surface_p29_10` if their fixture is an open path.
- S4: Zigzag, Face, VCarve, Inlay and Adaptive slot-clearing goldens that lost a row. `perf_golden_depth_level_geometry`. The lib tests that call `scan_line_intervals` get the new argument.
- S5: Zigzag and Pocket-zigzag goldens with wood at a wall; Face goldens with a strip at the far edge.

### 9. Refused alternatives

One wall contour on each level (`refute_A.md` 5) adds time to a job with no strip.
One extra Zigzag row at `perp_max` does not reach an inner wall, an island or a slanted wall.

### 10. Limits of this evidence

- The "after" of S5 is an emulation in Python on base programs, with sampled walls. The exact interval test is not built.
- The "after" of S1 and S2 is a base program of an equal job, not a repaired build.
- No test or build ran. The radial load of a wall run is not measured; stop rule 6 covers it.

## Lead rulings, 2026-12-26

1. Accepted: S1 to S5 in this order. A-5 is parked; its warning is in the program.
2. S1 lands BEFORE the app build, after rows 16k and 22: it is a wrong part at default settings with the word "Done".
   S2 to S5 come after the warnings stage S1 and before row 10.
3. S2: the added seconds are accepted. The helix cuts into the part, and only a job with the stated Helix entry pays.
4. S4: the row that comes back in a Face at stepover 4 and 5 is accepted. Without it the next row cuts 9 mm wide and not
   4 or 5 mm.
5. S5: accepted for wood that stays at a wall. The implementer measures the radial load of a run first (stop rule 6).
6. The seven files in `cut/A/` that the designer wrote are not evidence.
