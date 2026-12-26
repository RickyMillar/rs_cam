# Row 29: 2D Adaptive drills dots along a wall. Design, 2026-12-26

Base: HEAD `c82373a26` with the uncommitted A-3 repair. Marks: [C] read in the code, [M] measured, [I] inferred.
Paths are under `crates/rs_cam_core/src/adaptive/`. Line numbers are of this tree. Find a site by its name.

## 1. Recommendation

1. Repair the link rule. Do not add a wall pass. The planner already tries a keep-down feed link to each wall cell.
2. It refuses the link because it reads the end of the link on the grid, and f64 rounding puts a point on a wall outside.
3. Step A reads the end of the link in the exact region. Step B gives the reach of the cutter one rounding rule.
4. Estimate on emulated programs: six5 33m46s to 6m15s, six6 11m59s to 9m23s, q50 6m50s to 1m45s.
5. Row 29 and stage S5 of `design_7_8_clearing_2d.md` are two repairs. S5 is `ops/zigzag.rs`, and its text excludes Adaptive [C].

## 2. The decided design

### 2.1 The rules and their owners

| Rule | Owner | Readers after the repair |
|---|---|---|
| The cutter centre may stand at `p` | `ToolCentreRegion::stands(p)` (`search.rs`), new | `LinkLoad::legal`, and through it each link, stand and entry |
| The disc at `p` reaches a cell or a sub-point | `MaterialGrid::reach_sq(radius)` (`material_grid.rs`), new | both stamps, and the search for a stand |
| Where the cutter stands to touch a cell | `MaterialGrid::nearest_stand(x, y, radius, keep)`, replaces `nearest_machinable_within` | `mop_patch_start` (link and entry), `reachable_material` |

- `LATTICE_EPS_MM = 1e-9`: one constant in `material_grid.rs`. `cell_index` already types this value [C]; it then reads the constant.
  Derivation: at a coordinate of 10 000 mm, one f64 rounding is 1.8e-12 mm. The value is 500 times that. It is one
  millionth of the last digit of the G-code (0.001 mm). So it covers the rounding and moves no emitted point.
- `ToolCentreRegion::stands(p)`: `contains(p)`, or `p` is within `LATTICE_EPS_MM` of a ring (`geo::point_to_segment_distance`).
  Do the distance test only when `contains` is false. `contains` and `contains_segment` do not change.
- `MaterialGrid::reach_sq(radius)`: `(radius + LATTICE_EPS_MM)^2` when `self.sub` is `Some`, else `radius * radius`.
  Only the 2D rule keeps sub-points (`keep_fringe`), so the 3D agent slices keep their bytes [C].
- `nearest_stand`: the loop of `nearest_machinable_within`, with `reach_sq` and a `keep(index, point)` rule in place of the mask.

### 2.2 Step A: `feed_link_checked` (`path.rs`, about line 515)

Under the 2D rule (`load.region` is `Some`):

- Do not read the start (`i == 0`). The cutter stands there. `contains_segment` states the same rule in its doc [C].
- Read the end with `load.legal`, as each other sample. Do not call `grid.is_machinable`.
- Keep `crossed_by` and keep `step_within_pass_load` on each step. These two hold the wall and the load.

When `load.region` is `None`, keep the lattice read of both ends.

### 2.3 Step B: `mop_patch_start` and the reach

- The link stand is `grid.nearest_stand(mx, my, R, |_, p| load.legal(grid, mask, p))`.
- The entry is the same call with `load.legal(..) && load.entry_modelled(p)`. Delete `helix_entry_near`.
- Delete the first read `grid.is_machinable(mask, mx, my)`. `nearest_stand` returns the cell itself at distance 0.
- `reachable_material` takes the `keep` rule from `material_left`, which has the `link_load`. Delete `nearest_machinable_within`.
- `LinkLoad::legal` reads `region.stands`.

Do not change `world_to_cell` or `is_machinable`. The 3D agent slices read them, and their bytes are pinned.

## 3. The edit list

Run each cargo command through `scripts/cargo_lane.sh`, with a `timeout`. Record the known reds of section 6 before step 0.

| Step | Edit | Gate |
|---|---|---|
| 0 | Write the sentry of section 4. Change no source. | It is red on the base. Record the counts of each place. |
| 1 | Step A, with its lib test (a link along a low wall at X 12, R 2.5). | `--lib adaptive`; `..g_adaptlinkload`; `..g_adaptpassload`; `adaptive3d_emission_byte_parity` with the same reds |
| 2 | Emit six5, six6, q50. Run `nc-time` and the exact replay (`chk.py`). | No program is slower. The wood over the floor does not grow. No rapid is in wood. |
| 3 | Step B: the constant, `stands`, `reach_sq`, `nearest_stand`, the two deletions. Lib test: X 0 with R 2.5, X 140 with R 3.175. | As steps 1 and 2, with `six635` and `six4` of section 7.4 |
| 4 | The other sentries of `adaptive/CLAUDE.md` and `geodesic/CLAUDE.md`, opgolden, the 22 gate programs. | Section 5 |
| 5 | Docs: `adaptive/CLAUDE.md` (add the rule and the sentry), the doc of `feed_link_to_legal`, the doc of `mop_patch_start`. | `folder_maps_name_real_files_f140`; clippy; `rustfmt --check` on each changed file |

Steps 1 and 3 can be two commits. Step 1 alone repairs six5. q50 needs both (section 7.4).

## 4. The sentry

New file `tests/a_2d_adaptive_feeds_along_a_wall_it_does_not_drill_it_g_adaptwalldots.rs`. It reads the EMITTED G-code.
Copy the job helper of `a_2d_adaptive_cuts_each_region_wherever_it_lies_g_adaptreach`.

A **dot** is a plunge to the floor and a retract with no XY feed between them.

1. **Place.** An 18 x 17 mm pocket, bit 5 mm, stepover 2.0, at (5,5), (12,12), (50,50) and (60,60). The grid starts at the corner of
   the region, so only rounding differs between these places. No place has more dots than (5,5). The test computes that count in the run.
2. **Low wall at zero.** The same at X 0 and at Y 0. This is the fault of step B.
3. **Wood.** Each program of claims 1 and 2, and the L pocket of six5 with a 6.35 mm bit: the area that the cutter can reach and that no
   cut sweeps is not more than at (5,5), or for the L pocket not more than on the base. Pin the base value from step 0.
4. **Load.** Each keep-down link of these plans holds `step_within_pass_load`. Use the reader of `..g_adaptlinkload`.

If claim 1 is not exact after step B (a tie in a search can turn a walk), stop and report the counts. Do not type a margin.

| Injection | Must go red |
|---|---|
| 1. Put `grid.is_machinable` back for the end of the link | claim 1 |
| 2. Read the start of the link with `contains` | the lib test of a link that starts on a HIGH wall |
| 3. `reach_sq` returns `radius * radius` | claim 2, and claim 3 for the 6.35 mm bit |
| 4. The mop skips a cell on the wall and does not cut it | claim 3 |
| 5. Admit the link with no `step_within_pass_load` | claim 4 |

## 5. Stop rules

Stop and report to the lead when one of these is true:

- `adaptive3d_emission_byte_parity` moves from its known state (1 passed, 5 failed, the same move counts).
- A program of section 7.4, or one of the 22 gate programs, is slower in `nc-time`, and the added time does not cut wood that stayed before.
- The wood over the floor grows in a pocket, a rapid is in wood, or a cut goes past a wall.
- A pass-load or link-load sentry has a new red.
- A core tool gets an entry that `a_core_tool_goes_down_only_beside_its_core_g_coredescent` refuses.
- The mop reaches its limit `MAX_PATCHES_WITHIN_PASS_LOAD`.

## 6. What can move

- **Programs:** each 2D Adaptive program with a wall on a "bad" coordinate, so opgolden and some of the 22 gate programs. The lead blesses them.
- **Geodesic:** `the_geodesic_preset_keeps_its_plan_s7_3`, `geodesic_adaptive_keeps_the_research_geometry_s7_4`. They use the same links and the same mop.
- **Known reds before this row** (`fix_7_a3_report.md`, section 5): `..g_adaptpieces` 4 passed, 1 failed; `..g_adaptpassload` 1 passed, 1 failed;
  `adaptive3d_emission_byte_parity` 1 passed, 5 failed; core `--lib` 8 failed; opgolden 173 lines.

| User of the shared code | Effect |
|---|---|
| 2D Adaptive, all bits | Fewer retracts at low walls [M, emulated]. |
| Rest levels (`standing_material`) | The same planner, so the same gain [I]. |
| Tools with a core | The entry rule stays (`entry_modelled`, `plunge_only`). Fewer entries [C/I]. `reachable_material` also names wall cells that rounding hid, so a fallback plan can cut more [I]. |
| `slot_clearing` | The slot lines do not change. The mop after them gets the repair [I]. |
| Geodesic Adaptive, 2D and 3D slices | The same repair, through `apply_*_cleanup_turns` (`geodesic/plan.rs:340`) [C]. Not measured. |
| 3D Rough, agent slices | No change: `RetractedByCaller`, no region, no sub-points [C]. Byte parity is the proof. |

## Evidence (for the lead)

### 7.1 The premise holds [M]

`chk_a3/six5.a3.nc` has 406 plunge cycles, and 298 of the 366 in pockets 3 to 5 remove less than 0.5 mm3. `six6.a3.nc` has 94 cycles.
In six5, on both levels, the cycles with less than 1 mm of path stand on LOW walls: 114 of 120 on X-low of pocket 3, 106 (X-low) and
12 (Y-low) of 122 in pocket 4, 74 of 78 on Y-low of pocket 5.

### 7.2 The cause

**Fault 1, the end of the link.** The grid starts one cell before the low corner of the region. The cell is R/6. So the line where the
cutter touches a low wall is always grid column 7. `world_to_cell` computes `(x - origin) / cell` and cuts off the fraction [C].
In f64 the result can be 6.999..., so the read gives column 6, outside the region. The link is refused, and the mop makes a `Rapid`.

- **One traced dot** [M, Python replay of the emitted program of pocket 4, level 1]. Program `six5.a3.nc`, line 5055: a plunge at
  (212.5, 35.417) after a retract at (212.5, 35.833). It removes one cell, on the wall. The link between the two points is in the exact
  region, and its load reading is about 0. Only the grid read of the end is false. In that level 64 of 68 mop entries remove one cell, and 67 of 68 have this false read.
- **The place** [M, f64 test]. With R 2.5 the read is false for low walls at -15, -12, 12, 50, 60, 140, 180. It is true at 5, 20, 30, 70, 100, 110, 120.
  This agrees with the walls that have dots. With R 3.0 the cell is 0.5, which is exact in binary, and six6 has no row of dots.
- **Why the walk does not continue from a dot** [C/I]. The mop tries headings each 5 degrees from the direction of the next cell. No heading is exactly along the wall.
- **Why the wall pass leaves these cells** [M, replay]. In pocket 4, 18 of 80 wall steps are over the load, so the pass skips them. 25 wall cells stay.
  The mop then removes them one by one, so the next wall round finds nothing.

**Fault 2, the reach.** For some coordinates column 7 is 4e-16 mm too far. Then `d <= R` is false for the wall cell.

- With R 2.5 this occurs at 0 and -10 [M, f64 test]. `nearest_machinable_within` gives no stand, so the mop tries no link. `helix_entry_near` counts from the cell and gives a `Rapid`. This agrees with the 64 dots at X0 in the A-3 report.
- With R 3.175 (a 6.35 mm bit) this occurs at -15, -12, 8, 20, 140, 180. There `helix_entry_near` often finds nothing also, and the mop gives the cells up.
  **Then wood stays at the wall and nothing names it.** Replay of `six635.nc`, level 1 [M]: 55 cells stay on the Y-low row of pocket 0, 52 on X-low of pocket 3,
  50 on X-low of pocket 4. A corner radius alone gives about 12.
- For 0.1 mm places from -200 to 200, one low wall, R 3.175: 2277 of 4001 places have fault 1, and 1889 have no stand [M, f64 test].

A rare third case stays partly open: column 7 can lie 4e-16 mm OUTSIDE the wall line (35 of 4001 places for R 2.5, 299 for R 4.0). `stands` repairs it for the mop.

### 7.3 The alternatives

| Option | Wood that stays | Time | Load | Verdict |
|---|---|---|---|---|
| **Repair the link rule** (this design) | Same or less: each link sweeps at least what the dot removed | Table 7.4 | Each step is read. A dot is a plunge that the load rule exempts. | Recommended |
| (a) One more wall pass where wood stays | Same | Near the same [I] | Same rule | A wall pass exists and runs up to 3 rounds. Steps over the load still go to the mop, so the dots come back. The link fault stays for all other users. |
| (b) Join neighbour cells into one cut | Same | Near the same [I] | Needs its own load check | A second owner of the link rule. The repaired links do this: they lie on one straight line, and emission drops the points between. |
| (c) Do not chase these cells | More, and no name for it | Smallest | None | Rejected. The dots remove real wood: about 0.1 mm3 each, between two wall steps. |

### 7.4 The seconds

Method [M on emulated programs]: `design29/emu.py` reads the emitted program and replays it on a copy of the planner grid. Where the straight link is in the
exact region and holds the pass load, it replaces the retract with a feed link at F1500. `cli_a3 nc-time` times both files.

| Program | Bit, stepover | Cycles | `nc-time` now | Emulated | Saved |
|---|---|---|---|---|---|
| `six5` | 5 mm, 2.0 | 406 to 28 | 33m46s | 6m15s | 1651 s |
| `six6` | 6 mm, 1.2 | 94 to 58 | 11m59s | 9m23s | 156 s |
| `q50` | 5 mm, 2.0 | 79 to 5 | 6m50s | 1m45s | 305 s |
| `six635`, new | 6.35 mm, 1.2 | 288 to 60 | 26m11s | 9m31s | 1000 s |
| `six4`, new | 4 mm, 1.6 | 260 to 48 | 24m17s | 8m55s | 922 s |

- q50, small pocket only: 2m23s. Its X-low wall (planner X 50, fault 1) alone: 4m49s. Its Y-low wall (Y 0, fault 2) alone: 4m32s. So q50 needs both steps.
- six6 has no row of dots. Its gain is from single links that end or start on a wall. Trust it less than the others.
- The emulation does not plan again. After the repair the walks change, so the real seconds differ. It also does not add the short time to cut
  the wood of fault 2 (six635: about 25 to 30 mm of wall per level in pocket 0, about 1 s).

### 7.5 Not in this row

- **The skin of up to 0.375 mm** (open point 2 of the A-3 report). At a HIGH wall the last grid column can lie up to one cell from the wall. The planner does not
  see the wood between them [C/I]. One full wall loop would cut it: pocket 0 of six5 has a 90 mm loop, 3.6 s per level at F1500. I propose a new row.
- The cycles that stay after the repair (28 in six5, 58 in six6) are first entries and links over the load.

### 7.6 Not checked

- I ran no build and no test. No real plan has the repair.
- Geodesic, rest levels, core tools and `slot_clearing` are read in the code only.
- The extra time of `stands` in the planner is not measured.
- Scripts and programs: `~/.cache/rs_cam_lead_scratch_2026-12/design29/` (`emu.py`, `replay.py`, `p4.py`, `frame.py`, `dots.py`, `six635.*`, `six4.*`).

## Lead rulings, 2026-12-26

1. Accepted: repair the link rule, no wall pass. The lead repeated the rounding claim with an own f64 test: the same walls are bad
   for R 2.5 (-15, -12, 0, 12, 50, 60, 140, 180), and none for R 3.0.
2. Two commits: step A, then step B. One implementer does both, with a patch saved between them.
3. Geodesic goldens and opgolden can move. Bless nothing. List each change with its cause.
4. The skin at a high wall is row 30, not this row.
5. Time is a proof: `six5`, `six6`, `q50`, `six635` and `six4` are each faster than with A-3, and each has the same or less wood
   over the floor. The real plan can differ from the emulated one, so the seconds of 7.4 are not a gate.
