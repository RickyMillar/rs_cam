# Design, row 30: 2D Adaptive leaves a skin at a high wall

Marks: [M] measured, [C] read in the code, [I] inferred. "Emulated" means: a
script adds the repaired wall pass to a real program. No build has the repair.

Code reference: the row 29 step C copy, `lead/cut/29/tree_29c/crates/rs_cam_core/src/adaptive/`.
Line numbers are from that copy. The live tree differs from it. Find each site by its name.

Scratch root: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/`. The measurements
of this design are in `design30/` below that root.

## 1. Recommendation

1. The grid keeps the wood of a cell whose centre is outside the part. A new cell state, `CELL_WALL`, holds it.
2. The last wall loop starts on each step that removes standing wood, also when the plain width reading is zero.
3. The air limit of that loop becomes a length (6 cells). Today it is a count of 4 steps, and the count makes one program 10 minutes longer.
4. Four test jobs become 61 to 134 s longer than row 29 alone, and the three gate programs 60 to 90 s [M, emulated]. Each of the seven is still faster than HEAD.
5. Land it after row 29d, and together with row 29. The repair adds no parameter and no refusal.

## 2. The decided design

### 2.1 The cause, in short

Two rules hide the wood. The repair must change both.

- `keep_fringe` skips each `CELL_AIR` cell [C]. The wood of a cell whose centre is outside has no record.
- `emit_capped_walk_with` starts a `cut_only` span only when the plain width reading is at least `presence` [C]. That
  reading sees cell centres only. Standing sub-points alone read as 0, so the wall loop does not start on them.

The lead's candidate repairs the first rule only. It is necessary, but it is not sufficient.

A LOW wall can have the same skin. The first lattice column is on that wall by construction. At some places f64 rounds it
1 ulp outside (section 7.1), and then its cell has no record. The repair is thus for "the centre is outside", on each side.
Do not write a rule for the high side only.

### 2.2 `material_grid.rs`

**New state.** `pub(super) const CELL_WALL: u8 = 4;` Its meaning: the centre is outside the part, and one or more
sub-points inside the part hold stock. Only a grid with a fringe has this state.

| Function | Change |
|---|---|
| `has_material_neighbour(&self, idx) -> bool` (new, private) | True when one of the 8 neighbours is `CELL_MATERIAL`. One owner for the next two rows. |
| `keep_fringe` | An AIR cell with a material neighbour gets its sub-points too. Bits that are not 0 make the cell `CELL_WALL`. The function does not change `material_count` or `total_solid`. |
| `seed_from_material_mask` | After the seed, a `CELL_WALL` cell with no material neighbour becomes `CELL_AIR` with 0 bits. |
| `stamped_state(was, centre_cut, bits) -> u8` (new, private) | The one owner of the state after a stamp. Today two copies hold it. Rules: WALL gives AIR at 0 bits, else WALL. FRINGE, or MATERIAL with a cut centre, gives CLEARED at 0 bits, else FRINGE. MATERIAL with a standing centre stays MATERIAL. |
| `clear_capsule_inner`, `clear_circle_inner` | They accept `CELL_WALL` and call `stamped_state`. |
| `compute_boundary_distances` | Air is `CELL_AIR` or `CELL_WALL`. The result is equal to the result of today, byte for byte. |
| `segment_cuts(&self, a, b, radius) -> bool` (new, `pub(super)`) | True when the capsule holds a standing sub-point of a MATERIAL, FRINGE or WALL cell. It uses `reach_sq`, as the stamp does. It changes nothing. |

`restore_cleared` needs no change: it puts back each state and its bits, and it counts MATERIAL only [C].

Why `keep_fringe` can skip an AIR cell with no material neighbour: the cell is `max(R/6, tolerance)` [C]. A strip with no
cell centre in it is then much narrower than the tool, and the tool cannot enter it [I]. The skip also keeps the cost
of `contains_point` near the wall.

Why the seed drops some WALL cells: a rest level reads a stock mask by the nearest mask cell [C, `MaterialMask::stands_at`].
Beside a wall that cell can be the wood outside the part. Each rest level would then run a loop through air.

### 2.3 `search.rs`

- `swept_width_on`: the sliver arm reads `CELL_FRINGE | CELL_WALL`.
- `compute_area_per_mm`: the same change.

Both matches end with `_ => {}`. The compiler does not show a missed arm, so read each match by hand.

### 2.4 `path.rs`

- `emit_capped_walk_with`, only with `cut_only`: `cuts = reading >= presence || grid.segment_cuts(a, b, r)`. Read it
  before the stamp. The `holds` check does not change, so a step over the pass load is still refused.
- The air limit. Delete `CUT_ONLY_MAX_AIR_STEPS`. Add `WALL_AIR_CELLS: f64 = 6.0`, a length in cells. The walk adds up
  the length of its air steps and ends the span when the sum is more than `WALL_AIR_CELLS * cell_size`.
- Derivation of 6: `contour_walk_points` splits a straight wall into steps of at most 1.5 cells [C]. Four such steps are
  6 cells. On a straight wall the rule keeps the value of today. Write it as `4.0 * RING_STEP_CELLS`, and let
  `contour_walk_points` read `RING_STEP_CELLS` (1.5) too.

### 2.5 What does not change

- `material_count`, the end condition of the mop, `find_nearest_material*`, `reachable_material`, `material_left`.
- The rounds of `finish_walls_within_pass_load`. The first round always runs [C], and it takes the skin.
- `UncutPiece`. The program cuts the skin, so nothing must name it.
- A `CELL_WALL` cell is never a stand, an entry or a mop target. Section 2.6 gives the reason.
- The historical grid (`sub` is `None`): it has no WALL cell and no `cut_only` walk [C].

### 2.6 The entry search of row 29d and the new cells

`find_entry_point` needs no change for `CELL_WALL`. Do not add the state to one of its readers [C, live tree with step D].

- **The target.** `find_nearest_material` and `nearest_material_off_endpoints` read `CELL_MATERIAL` only. A WALL cell is
  never the target. When only WALL cells stay, phase 2 finds no target and returns `None`.
- **The engagement.** `compute_engagement` counts `CELL_MATERIAL` only. Phase 1 (`walk_boundary_for_entry`) and the nearby
  search of phase 2 thus do not see the skin, and the skin alone causes no entry.
- **The stand.** `may_enter` reads the mask at `cell_index` and then `region.stands`. The centre of a WALL cell is outside
  the part, so it is also outside the tool-centre region. The two tests refuse it.
- **A column outside the tool-centre region but inside the part** is `CELL_MATERIAL` today, and that does not change. It can
  be a target. `may_enter` refuses it as the entry, and the nearby search takes the nearest legal lattice point with engagement.
- **Who cuts the skin.** Only the wall loop of `finish_walls_within_pass_load`. It starts at a point of the region boundary, by
  a feed link or by its own entry. It does not call `find_entry_point`. With a helix entry, `entry_ok` must also accept the
  point. If no link holds and the helix has no room, the loop goes to its next point, and that part of the skin stays.

## 3. Edit list

Do row 29d and row 29 (steps A, B, C) first. Then:

1. **Grid state.** `CELL_WALL`, `has_material_neighbour`, `keep_fringe`, `seed_from_material_mask`, `stamped_state`, the
   two stamps, `compute_boundary_distances`. Gate: `--lib adaptive`, with the unit tests U1 to U4 of section 4.
2. **Readers.** The two matches in `search.rs`. Gate: `--lib adaptive` and `g_adaptpassload`. Compare with the red list from before row 29.
3. **Wall loop.** `segment_cuts`, `cuts`, the air length. Gate: U5, U6, the new sentry, and `g_coredescent` (its two red tests must be green).
4. **Rules file.** `adaptive/CLAUDE.md`: one line for `CELL_WALL`, one line for the sentry. The limit is 4,000 characters, and the 29c copy has 3,574.
5. **Measure.** Build one release CLI. Emit the 22 gate programs and the four jobs of `design30/`. Compare with section 7.
6. **Long lists.** Core `--lib` in full, the core test binaries, viz, mcp, cli. One time, on the joined tree.

**Commits.** Row 29 alone has two red tests, and rows 29 and 30 change the same functions. I recommend one commit for the
two rows. Row 29d is its own commit before it.

## 4. Proof obligations

### 4.1 The sentry (new file, red on HEAD and on row 29)

`crates/rs_cam_core/tests/a_2d_adaptive_leaves_no_skin_at_a_high_wall_g_adaptwallskin.rs`

Pieces, with a 6 mm bit and with the 18 mm core tool: last column on both high walls, high X wall off the lattice, high Y
wall off the lattice, a turned square, a circle, an island. Copy the shapes from `design30/gen.py`.
Add one piece for the low walls: a 30 x 25 mm pocket with its low corner at (-0.9, -0.9), a 4 mm bit, tolerance 0.1, stepover 1.6
(`lead/cut/29/scan4w0/p-0.9.toml`). Let the test assert that the first lattice column reads outside there, so that the piece cannot
lose its purpose.

1. **No skin.** Take points along each wall, one quarter of a cell inside it. Skip the points that no legal tool centre can
   reach. The emitted cutting moves at the floor must pass within R of each point. One quarter of a cell is the pitch of the
   sub-points, so the grid cannot promise less. Today the widest skin of the six pieces is 0.34 to 1.13 cell for these two tools [M].
2. **No cut outside.** No move below the stock top has its centre outside the exact inset region by more than the emission tolerance.
3. **No loop through air.** On the piece with its last column on the high walls, the final wall loop emits nothing along the two low walls.

### 4.2 Unit tests

- U1: a cell with its centre 0.1 cell outside a high wall is `CELL_WALL`, and `material_count` is the count of today. The same for a centre 1 ulp outside a low wall.
- U2: a stamp to the wall makes it `CELL_AIR`. `restore_cleared` puts back the state and the bits.
- U3: `compute_boundary_distances` is equal with and without a fringe.
- U4: a seed that clears the cells beside a wall leaves no `CELL_WALL` there. A seed that keeps them keeps it.
- U5: `segment_cuts` is true for one standing sub-point at R, and false after the stamp of the same segment.
- U6: the wall loop on an angled wall emits the same number of spans when the ring has extra vertices each 0.1 mm.

### 4.3 Injections that must go red

| # | Injection | Must turn red |
|---|---|---|
| 1 | `keep_fringe` skips each AIR cell again | sentry 1, U1 |
| 2 | `cuts` reads `presence` only | sentry 1, the two `g_coredescent` tests |
| 3 | the air limit counts steps again | U6 |
| 4 | `compute_boundary_distances` reads WALL as inside | U3 |
| 5 | the seed keeps each WALL cell | U4 |
| 6 | the wall loop always cuts the whole ring | sentry 3 |

If an injection stays green, repair the test. Do not remove the injection.

## 5. Stop rules

Stop and report to the lead when one of these is true:

- A gate program becomes longer than on HEAD, or `adaptive_dense` adds more than 2 minutes to its row 29 time (the emulation adds 60 s).
- The widest step in the simulation of a gate program is over the pass load, or over its row 29 value where that is already over.
- More than 1 mm2 of reachable wood stays on a 6 mm piece, or a move cuts outside the part.
- The passes before the wall loop change so much that the retract count of a gate program grows by more than 10 %.
- One of the two red `g_coredescent` tests stays red. Do not change its limits.
- `a_centre_cutting_tool_gets_no_later_plan` cuts at X 0 or more with the centre-cutting tool.
- A Geodesic pin or a byte parity count moves. Report the old and the new value. Bless nothing.

The numbers 2 minutes, 1 mm2 and 10 % are limits for the report. They are my choice, and they are not product constants.
Some small pockets of `fix_29_report.md` are already slower than HEAD in the emulation. Decision 5 of section 12 is open for them.

## Evidence (for the lead)

### 6. The cause, traced

**Example 1, 6 mm bit, last column on the wall [C, M].** The cell is 0.5 mm. The high wall is exactly on a lattice column.
`point_in_polygon` is half-open: a point on a low wall reads inside, and a point on a high wall reads outside. That column is
`CELL_AIR`. Its sub-points at 0.0625 and 0.1875 mm inside the wall have no record. The last column with wood is 0.5 mm from
the wall. The measured skin is 0.375 mm (0.75 cell).

**This refutes one premise of the brief.** A last column on the wall does not mean "no skin". A loop there cuts real wood on
the high walls. In this example the low walls have no skin and get no loop. Section 7.1 shows where a low wall has one.

**Example 2, the 20 mm arm, 18 mm core tool [C, M].** R is 9, the cell is 1.5 mm, the arm wall is at X 29.

- The region of the tool centre ends at X 20. The last stand column is X 19.
- The last column with its centre in wood is X 28. A tool at X 19 reaches X 28, so the mop cuts each centre.
- The next column is X 29.5, outside. Its sub-point at X 28.94 is wood with no record.
- The cell of X 28 keeps sub-points at X 28.19 and X 28.56.
- On HEAD one centre stayed by chance. The loop at X 20 read it and ran. With row 29 no centre stays, the reading is 0, and the loop does not run.

The programs `lead/cut/29/core/k10_{base,29c}.nc` show it. The largest X at depth is 60 on HEAD and 59 with row 29. The stock
origin is -40, so the values in the part frame are X 20 and X 19 [M]. The test needs more than X 19.

### 7. Measurements

**Method.** `design30/skin2.c` reads the emitted G-code. It marks the floor that the tool sweeps at the final depth, and it
reports the reachable wood that stays. `design30/emu3.c` adds the repaired wall pass after the last cut of each level. It
links at depth where the chord stays in the region, else it lifts. `nc-time` of `cli_r22` gives each time, with the preset
`shapeoko_xxl_ricky_tuned` (500/500/270 mm/s2). Row 29 is `cli_29c`. HEAD is 659e0e609.

**Skin, area in mm2 / widest in mm [M].** "On" has its last column on both high walls.

| Piece | 3 mm HEAD | 3 mm row 29 | 6 mm HEAD | 6 mm row 29 | 8 mm HEAD | 8 mm row 29 | 18 mm HEAD | 18 mm row 29 |
|---|---|---|---|---|---|---|---|---|
| on | 2.00 / 0.188 | 1.80 / 0.188 | 8.01 / 0.375 | 7.19 / 0.375 | 13.86 / 0.667 | 20.65 / 0.667 | 122.71 / 1.219 | 96.72 / 1.172 |
| high X | 1.52 / 0.176 | 1.32 / 0.176 | 6.09 / 0.352 | 5.27 / 0.352 | 19.36 / 0.625 | 21.43 / 0.667 | 78.64 / 1.312 | 53.79 / 1.312 |
| high Y | 2.39 / 0.266 | 2.55 / 0.250 | 9.61 / 0.531 | 10.23 / 0.500 | 16.82 / 0.677 | 18.49 / 0.458 | 115.66 / 1.500 | 44.75 / 1.031 |
| angled | 1.04 / 0.090 | 0.60 / 0.086 | 4.18 / 0.180 | 2.47 / 0.172 | 5.62 / 0.198 | 5.34 / 0.250 | 50.60 / 0.797 | 51.93 / 0.656 |
| circle | 1.60 / 0.152 | 1.86 / 0.141 | 6.44 / 0.305 | 7.49 / 0.281 | 10.82 / 0.490 | 13.72 / 0.490 | 83.42 / 1.148 | 78.01 / 1.148 |
| island, on | 3.45 / 0.281 | 3.26 / 0.281 | 11.46 / 0.469 | 11.76 / 0.469 | 23.15 / 0.667 | 23.06 / 0.667 | 91.53 / 1.102 | 73.18 / 1.102 |
| island, off | 5.73 / 0.270 | 6.09 / 0.270 | 22.67 / 0.539 | 24.13 / 0.539 | 44.91 / 0.687 | 28.50 / 0.667 | 215.89 / 1.688 | 125.09 / 1.383 |

The queue says "up to 0.375 mm" for a 6 mm bit. The measured maximum is 0.539 mm, a little more than one cell.

**After the repair [M, emulated].** The largest value of the seven pieces, for each tool:

| Tool | Wood that stays, mm2 | Widest, mm | Cut outside, mm2 | Wall pass | Time HEAD | Row 29 | Row 29 + 30 | Added |
|---|---|---|---|---|---|---|---|---|
| 3 mm | 0.08 | 0.000 | 0.00 | 474 mm, 32 spans | 25m24s | 17m29s | 18m30s | 61 s |
| 6 mm | 0.32 | 0.000 | 0.00 | 968 mm, 32 spans | 30m34s | 22m26s | 24m07s | 101 s |
| 8 mm | 0.20 | 0.073 | 0.00 | 1209 mm, 36 spans | 49m44s | 25m29s | 27m43s | 134 s |
| 18 mm core | 3.21 | 0.188 | 0.00 | 1265 mm, 19 spans | 56m08s | 51m11s | 53m10s | 119 s |

Each time is for a program with all seven pieces.

**Gate programs.** Three of the 22 use the 2D wall pass with this rule: `adaptive_dense`, `adaptive_star`, `adaptive_wave`.
Each has a 6 mm bit and three levels. The skin is at the final floor [M].

| Program | Skin HEAD | Skin row 29 | Skin after | HEAD | Row 29 | Row 29 + 30 | Added |
|---|---|---|---|---|---|---|---|
| dense | 26.42 mm2 | 22.46 | 0.07 | 15m34s | 11m12s | 12m12s | 60 s |
| star | 26.87 mm2 | 17.57 | 0.34 | 12m15s | 8m40s | 9m45s | 65 s |
| wave | 27.31 mm2 | 23.11 | 0.08 | 12m43s | 9m39s | 11m09s | 90 s |

The 22 programs take 16083 s on HEAD and 15475 s with row 29 (`fix_29_report.md`). With the emulated repair they take about
15690 s. This total assumes that the Geodesic programs do not change, and I did not check that.

**The air limit decides the cost [M, emulated].** With the count of four steps, `dense` goes from 11m12s to 21m28s, in 339
spans. That is longer than HEAD. Its ring has 2450 vertices with a median distance of 0.13 mm, so four steps are only about
0.5 mm. A length repairs it:

| Air limit | dense | star | wave |
|---|---|---|---|
| 4 steps (today) | 21m28s | 9m59s | 13m14s |
| **6 cells (3 mm)** | **12m12s** | **9m45s** | **11m09s** |
| 12 cells | 11m58s | 9m45s | 10m41s |
| 18 cells | 11m58s | 9m45s | 10m27s |
| 72 cells | 11m58s | 9m21s | 10m27s |

A longer limit saves up to 42 s more, because a short path through air costs less than a lift. I do not recommend it now: the
planner has no feed and no lift time to derive the value from.

**A minimum skin width does not pay [M, emulated, on an earlier row 29 build and with the step count].** With a limit of a
quarter cell the program saves almost no time, and 4 to 117 mm2 of skin stay (sum of the seven pieces). The repair has no such limit.

### 7.1 The places of `fix_29_report.md`

**Answer: the repair takes away the extra wood at each place, -8.0 and -0.9 included [M, emulated].** I ran the emulation on all
134 "outside" places with the 4 mm bit and all 81 places with the 8 mm bit (`design30/pl/`, `places.sh`, `agg.py`). I emitted -8.0 and
-0.9 again with `cli_29c`, and the bytes are equal to the scan. The wood is from `lead/cut/29/meas`, the same measure as the report. A
round bit always leaves 3.43 mm2 (4 mm) or 13.73 mm2 (8 mm) in the four corners.

| Place, or job | Wood HEAD, mm2 | Row 29 | Row 29 + 30 | Time HEAD | Row 29 | Row 29 + 30 |
|---|---|---|---|---|---|---|
| 4 mm, -8.0 | 8.17 | 12.51 | 3.44 | 1m34s | 1m09s | 1m12s |
| 4 mm, -0.9 | 6.09 | 7.91 | 3.44 | 2m22s | 1m05s | 1m10s |
| 4 mm, 10.9 | 7.47 | 8.20 | 3.44 | 71 s | 72 s | 75 s |
| 8 mm, 1.9 | 18.17 | 19.50 | 13.83 | 4m32s | 29 s | 32 s |
| 4 mm, 134 places, mean / max | 7.34 / 18.71 | 5.69 / 12.51 | 3.45 / 4.11 | 117 s | 74 s | 76 s |
| 8 mm, 81 places, mean / max | 19.89 / 34.16 | 18.82 / 22.98 | 13.81 / 14.05 | 193 s | 33 s | 35 s |
| circle of `six4` | 2.37 | 2.75 | 0.00 | 24m51s | 9m10s | 9m36s |
| circle of `six5` | 3.00 | 3.55 | 0.07 | 34m41s | 8m07s | 8m42s |
| circle of `six6` | 4.64 | 5.95 | 0.07 | 12m11s | 11m02s | 11m50s |

The times of the circles are for the full job of six pockets.

- Row 29 keeps more wood than HEAD at 19 places (4 mm) and 17 places (8 mm). With the repair no place does.
- The repair adds 2 s for each place in the mean, and 5 s at most. The cut width peak does not grow. No rapid is in wood, and no cut is below the floor.
- In the 215 pocket programs each of the 274 spans starts by a link at depth. In the three circle jobs 6 of 66 spans need a new entry.
- The largest reach past a wall in the circle jobs is 0.0005 mm in all nine programs. That is the rounding of the G-code to 0.001 mm.

**The cause at -0.9 [M].** The lattice starts one cell below the low corner, so column 1 is on the low wall. At -0.9 with a cell of
1/3 mm, f64 gives a column 1.1e-16 mm outside. It is `CELL_AIR`, and the half cell inside the wall has no record. This is the
class of row 30, at a low wall. `design30/walls.py` sorts the row 29 programs by the side of that column:

| Wall, bit | Nearest column | Walls | Walls with wood | Most wood, mm2 | Widest, mm |
|---|---|---|---|---|---|
| low, 4 mm | inside | 254 | 47 | 0.09 | 0.10 |
| low, 4 mm | 1 ulp outside | 14 | 7 | 2.53 | 0.35 |
| low, 8 mm | inside | 158 | 0 | 0.00 | 0.00 |
| low, 8 mm | 1 ulp outside | 4 | 4 | 3.15 | 0.75 |
| high, 4 mm | inside | 146 | 31 | 0.02 | 0.05 |
| high, 4 mm | outside | 122 | 107 | 7.54 | 0.35 |

At -0.9 the strips are 2.27 mm2 (low X) and 2.17 mm2 (low Y). At -8.0 they are 1.52 mm2 (high X) and 7.54 mm2 (high Y).

**Some small pockets become slower than HEAD [M, emulated].** Row 29 has no time gain at these places, and the repair adds its cut.
Each second cuts real wood.

| Bit, places | HEAD | Row 29 | Row 29 + 30 | Wood HEAD to row 29 + 30, mm2 |
|---|---|---|---|---|
| 4 mm: 2.4 | 90 s | 90 s | 94 s | 10.45 to 3.44 |
| 4 mm: 2.9 | 81 s | 86 s | 89 s | 10.94 to 3.44 |
| 4 mm: 3.4 | 71 s | 81 s | 84 s | 10.77 to 3.44 |
| 4 mm: 9.9 | 62 s | 72 s | 76 s | 8.28 to 3.44 |
| 4 mm: 10.9 | 71 s | 72 s | 75 s | 7.47 to 3.44 |
| 8 mm: 13.1 | 20 s | 30 s | 32 s | 23.05 to 13.73 |
| 8 mm: 5.0, 19.4, 20.1, 22.9, 23.6, 26.4, 27.1, 29.9, 30.6 | 32 to 43 s | the same as HEAD | 1 to 3 s more | 17.09 to 19.59, to 13.73 to 13.83 |

### 8. The load on the tool

- The wood at the wall loads the tool today, and the planner does not read it. After the repair the sliver reading holds it. The reading is more correct [C].
- At one wall on the lattice axes the new sub-points add at most 0.875 cell to the width past the last centre. The sliver
  ceiling is one cell above the pass ceiling [C]. One such wall alone refuses no new step [I].
- A step with slivers on its two sides can now be over the sliver ceiling, and the planner refuses it. The wood is real, so
  the refusal is correct. The mop or the wall loop then takes that wood in more than one pass. This can add lifts, and the
  emulation does not contain it [I]. The stop rules cover it.
- The skin loop cuts a strip of about one cell, and it stays under the `holds` check.

### 9. What moves

- **The two red `g_coredescent` tests.** The loop at X 20 runs again in the 20 mm arm, so the cut passes X 19 [I]. The
  centre-cutting tool in the 19 mm arm meets a full slot, `holds` refuses it, and its cut stays below X 0 [I].
- **2D Adaptive goldens.** Each job with a high wall gets new cutting moves. Candidates: `every_op_keeps_its_toolpath_g_opgolden`, `a_rough_takes_one_pass_per_layer`, `g_adaptpieces`.
- **Geodesic Adaptive, 2D and as slices of 3D Rough.** Both use `keep_fringe` with the 2D rule [C]. Candidates:
  `the_geodesic_preset_keeps_its_plan_s7_3`, `geodesic_adaptive_keeps_the_research_geometry_s7_4` and the two Geodesic counts of
  `adaptive3d_emission_byte_parity`. The first two are red on the base already.
- **3D Rough with the historical rule.** No change: `sub` is `None` [C].

### 10. Alternatives

| Alternative | Reason against it |
|---|---|
| 1. Reuse `CELL_FRINGE` for these cells (the lead's candidate) | The loop still does not start, because of `presence`. The grid also loses the fact "centre outside", which the distances and the seed need. |
| 2. A lattice column on both walls | The skin is there too, because of the half-open test (example 1). It also needs two pitches or a new cell size, and it does nothing for an angled wall, a circle or an island. |
| 3. A loop where the exact region shows wood, no grid change | It makes a second owner of "what wood stands". The load reading stays blind to the skin. |
| 4. Only the start condition of the loop, no WALL cells | It misses the wood past the half cell of the last column. In example 2 it still runs the loop, but only by the leftover of the cell at X 28. In example 1 the last inside cell ends 0.25 mm from the wall, and a mop that clears that cell leaves the strip unseen. |
| 5. Always run the whole ring | It cuts air along each low wall. |

### 11. Limits, and what I did not check

- No build has the repair. Each "after" number is from the emulation. The emulation does not show changed passes, changed links or refused steps.
- The emulation accepts each link whose chord stays in the region, and it always lets the loop enter. The real loop also refuses a link over the pass load,
  and a helix with no room at the wall (section 2.6). More lifts, or some skin that stays, are possible [I].
- I did not emulate the Geodesic programs (`base` operation 01, `riv*_geo`).
- I ran no simulation of the load. Section 8 is a reading of the code.
- A rest operation does not take a skin that an earlier operation left. The stock mask is too coarse beside a wall to show it.
- A strip narrower than the first sub-point (one eighth of a cell on a lattice wall) has no record. The measured rest is at most 0.188 mm, with the 18 mm tool.
- `fix_29_report.md` also names place 52.9 (4 mm, 80 to 103 s) and the slot lines with islands. I did not examine them. The repair adds no lift there by design, but it does not remove the extra cycles [I].
- I did not compare the ring vertices of the real region with the rings of `design30/rings.py`. The vertex count of `dense` can differ.

### 12. Decisions for the lead

1. One commit for rows 29 and 30, or two commits where the first one has two red tests. I recommend one.
2. The air limit: 6 cells (the value of today on a straight wall), or a longer one that saves up to 42 s for one program. I recommend 6 cells.
3. Accept that a rest operation does not take the skin of an earlier operation.
4. A ruling on each Geodesic pin and byte parity count that moves.
5. New, after the rulings of section 13: ruling 5 makes "slower than HEAD" a stop. At 15 of the 215 small pockets the emulation is slower than HEAD, by
   1 to 14 s. In the largest values (12 to 14 s) row 29 alone is 10 s (section 7.1). Each one cuts real wood.
   I recommend that the lead accepts them now, so that the implementer does not stop on them.

## 13. Lead rulings, 2026-12-27

1. Accepted: `CELL_WALL`, `stamped_state` as the one owner, `segment_cuts` as the start of the wall loop. I searched each reader of
   the cell states in `adaptive/`, `adaptive/geodesic/` and `adaptive3d/`. The list of section 2 is complete [C].
2. One commit for rows 29 and 30, after 29d.
3. The air limit is a length of `4.0 * RING_STEP_CELLS` = 6 cells. It keeps the value of today on a straight wall. A longer limit needs a derivation.
4. Accepted: a rest operation does not take the skin of an earlier operation. With this repair the earlier operation leaves no such skin.
5. The added time (+60 to +134 s against row 29 alone) removes real wood, and each measured program stays faster than HEAD. This is in the
   limit of the user ("only if it is useful cutting"). A program slower than HEAD is a stop, also when it cuts more wood: the lead then decides.
6. Geodesic: bless nothing. For each count or pin that moves, give the wood that stays, the cut past a wall and the time, HEAD against new.
7. The emulation shows no refused step and no added lift. Thus the first measurement of the implementer is the count of retracts and the
   time of `adaptive_dense`, `_star`, `_wave` and the five jobs, before any long gate.
8. Decision 5 (15 of 215 small pockets are 1 to 14 s slower than HEAD): accepted for a pocket only when both are true: it keeps less wood
   than HEAD, and a trace shows that the added time cuts that wood. The user permits added time for useful cutting only. A pocket whose
   added time is lifts or air, for example place 52.9 of row 29 (equal wood, 23 s more), is not accepted: name the cause and report it.
   This ruling is for the small pockets. For a gate program or one of the five jobs, "slower than HEAD" stays a stop.
9. A skin that stays because a helix has no room and no link holds must be measured. The finding for uncut wood names it when it is a piece
   that the finding covers today; do not add a new finding in this stage.
10. Operator, 2026-12-27: "yes" to the added time of rows 29 and 30 in these jobs: `slot` +2m29s, `i_slot` +5m29s, `riv2_geo` +1m28s,
    `k10` +57 s, `k95` +102 s (`fix_30_report.md` 10.3). The approval is for these jobs and these causes. If a later repair makes one of
    them clearly slower than this, the lead tells the operator. It does not cover the skin in the finished part of `base` or the core
    finding of `k95`: these two still stop the commit.
11. Operator, 2026-12-27: "1 second is fine", for repair C (row 16h part 1): a ramp of the 18 mm bit can take up to 1 s more
    in small shapes. The approval is for this repair.
12. **Operator, 2026-12-27 ("yes to boath"):** the pit program of `k5_centrecut` may take 28 s more (6m01s to 6m29s) and leave
    11.2 mm2 in its corner (before: 2.2 mm2). `a_refused_later_entry_moves_along_its_cut` stays red with its limit of
    9.99 mm2 until row 41. This holds for this case only.
