# Row 29: report with step C, 2026-12-27

**State: steps A, B and C are in the tree. Row 29 is not ready to land. A safety stop is open (section 1).** No commit. No golden is blessed.
Base: HEAD `659e0e609`. `W/` is `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/29/`. Column B is steps A and B. Column 29c is the tree now.
Marks: [M] measured in emitted programs, [C] read in code, [I] inferred.

| Item | Value |
|---|---|
| Patches | `W/29a.patch` (A), `W/29.patch` (A and B), both unchanged; `W/29c.patch` (all) |
| Source state (`W/srchash.sh`: all files of `crates/`, `Cargo.toml`, `Cargo.lock`) | sha256 `41b5101a1bb793bf9ba48ccd6ebc4c68c975178eeb5ad260887e7a74f228fbc7`, equal before the build and at the end |
| `W/cli_29c` (release-fast) | sha256 `202247b8cc3630dd1fb4de1e415263a81a2f8021d28719fb25748ca4cd3167b7` |

## 1. Safety stop: a plunge one cell past the HIGH wall

The base has this fault. Row 29 does not repair it, and it moves the fault between places.

- Pocket 30 x 25 mm, 4 mm bit, cell 0.333 mm. The bit plunges to full depth 0.333 mm past the wall [M].
- Example: place 3.2, `W/scan4w2/p3.2_new.nc` lines 1021 to 1030, X 38.333, limit X 38.000. The base is clean at this place.
  `cli_a`, `cli_b`, `cli_c` and `cli_e` have the same fault there, so it comes with step A, not with step C.

| Places, 4 mm bit | Measured | Bad in both | Bad only in base | Bad only in 29c |
|---|---|---|---|---|
| All "outside" places (section 5) | 134 | 0 | 2.7 | 3.2 |
| Selected by the rounding condition (`W/hw.py`) | 30 | 40.9, 41.9, 55.9, 59.9, 60.9 | 51.9, 54.9 | 52.9 |

- The rounding condition is true at 65 of 2050 places for the 4 mm bit.
- 8 mm bit: it is true at 316 of 2050 places. 24 of them measured: 0 bad in both trees. The five jobs: 0.
- Cause: `MaterialGrid::is_machinable` truncates a coordinate to a cell. The lattice point of column 86 reads 85.99999, so it gets
  the mask bit of column 85, which is inside. The arithmetic is checked. The caller is `find_entry_point`, phase 2 (`search.rs:1784`, `1799`) [I]:
  I found it by exclusion and did not trace it.
- Repair, NOT built: under the 2D rule, `find_entry_point` accepts an entry only where `ToolCentreRegion::stands` is true.
- **G-code that the base made with a small bit can have this fault.** The 22 gate programs have no check of the wall.

## 2. The other stop rules

1. **More wood over the floor in some pockets and places**: sections 4, 5 and 6. The sum of each of the five jobs goes down.
2. **`g_coredescent` has 2 new reds**: `each_stated_style_leaves_no_arm_uncut` and `a_centre_cutting_tool_gets_no_later_plan`. Step C does not change
   them. The wall is at X 29 and the last lattice column is X 28 [C]. The base ran a wall loop that also cut that strip; the new tree runs none [M].
   Why the loop does not start is inferred: the mop clears the last lattice point of wood [I].
3. **Slower programs**: six places (section 5), islands with slot lines +4m19s, `k95` +51 s, `riv2_geo` +26 s, op 01 of `base` +53 s.
4. **`adaptive3d_emission_byte_parity`**: two Geodesic counts moved on B (1440 to 1461, 841 to 846). The Geodesic slices of 3D Rough use the 2D rule
   (`adaptive3d/clearing.rs:5069`) [C]. Not run again on 29c. Question: does ruling 3 cover these counts?

## 3. What I built

1. Step A: a link end is read with the exact region (`LinkLoad::legal`), not on the lattice. The start of a link is not read.
2. Step B: `LATTICE_EPS_MM` = 1e-9 mm in the reach of a fringe grid and in `ToolCentreRegion::stands`. `MaterialGrid::nearest_stand` is the one
   search for a stand. `helix_entry_near` and `nearest_machinable_within` are deleted (a break; both were private to the module).
3. Step C: `crossed_by` needs both ends more than `LATTICE_EPS_MM` from the line of the edge, on opposite sides. `o1 * o2 < 0.0` has no tolerance.
   `feed_link_checked` reads the midpoint of each link with `load.legal`, in both modes, under the 2D rule only.
   `contains` and the reads of `contains_segment` do not change.
4. The sentry `..g_adaptwalldots` (6 tests), the lib tests in `path.rs` and `search.rs`, and the folder `CLAUDE.md` (3,574 characters).

**For your review: the wood that the mop left.** The design does not have this change.

- Fault: the mop stamps a patch on the grid while it walks. When the walk found no next step, the old code kept the patch only if its last
  segment was a `Link` or a `Rapid`. A patch that plunged and then cut out of its plunge hole ends with a `Cut`, so it was dropped. Its stamp stayed.
- Effect: the grid said "cut" where no move goes, so no later phase went there. It left more wood in pocket 5 of `six635`.
- Change: in that branch the mop keeps each patch that holds a segment after its marker, under `KeepDownLinks::WithinPassLoad` only
  (`segments.len() > marker_at + 1`). Test: `the_mop_emits_the_cut_that_ends_with_its_plunge_hole`.

**Programs that the midpoint read changes** (29c against `cli_e`, the same tree with no such read): the islands with helix, the islands with the core tool,
and the gate programs `adaptive_dense` and `base`. Byte-equal: the five jobs, their helix forms, the special jobs of section 4,
the islands with no helix and with slot lines, the 81 places, and the other 20 gate programs.

**A limit of the rule for `crossed_by`.** A wall pass one ulp OUTSIDE the wall that goes past an inner corner still reads as a crossing, because
`o1 * o2` has no tolerance. A comment in the test states it. I did not measure it in a program.

## 4. The jobs

Time is `nc-time`. Wood is the sum over the pockets, mm². Each: 0 rapids in wood, 0 below the floor.

| Job | Base | B | 29c | Cycles / dots, base to 29c | Wood base | B | 29c |
|---|---|---|---|---|---|---|---|
| `six5` | 34m41s | 8m34s | 8m07s | 406/314 to 52/2 | 61.48 | 52.98 | 52.38 |
| `six6` | 12m11s | 11m38s | 11m02s | 94/4 to 78/12 | 85.49 | 77.25 | 77.25 |
| `q50` | 7m01s | 1m54s | 1m54s | 79/62 to 8/1 | 22.75 | 20.91 | 20.91 |
| `six635` | 26m48s | 10m21s | 10m21s | 288/206 to 66/2 | 96.54 | 84.28 | 84.28 |
| `six4` | 24m51s | 10m03s | 9m10s | 260/162 to 50/6 | 40.22 | 37.28 | 37.02 |

- Cut past a wall: 0.61 um at most, the rounding of the printed digit, as the base.
- Peak width over 1 mm of path, mm: 5.014, 6.000, 4.982 (base 5.000), 6.385 (base 6.383), 4.012. The others are as the base.
- More wood than the base, circle pockets only: `six5` 3.00 to 3.55, `six6` 4.64 to 5.95, `six4` 2.37 to 2.75. Class of row 30.

| Job | Base | B | 29c | Wood base | B | 29c |
|---|---|---|---|---|---|---|
| `six5`, helix | 8m12s | 6m34s | 6m41s | 73.09 | 52.39 | 50.26 |
| `six6`, helix | 10m23s | 9m40s | 9m34s | 105.92 | 89.88 | 88.92 |
| `q50`, helix | 2m14s | 2m11s | 2m11s | 33.76 | 10.70 | 10.70 |
| `six635`, helix | 12m38s | 11m26s | 11m05s | 114.10 | 88.79 | 88.83 |
| `six4`, helix | 9m16s | 8m09s | 8m14s | 53.33 | 37.81 | 36.47 |
| `slot`, slot lines | 103m03s | 100m34s | 100m34s | 12.88 | 8.03 | 8.03 |
| `slot`, slot lines, helix | 106m32s | 105m58s | 105m58s | 11.80 | 7.81 | 7.81 |
| `slot5`, slot lines | 45m51s | 17m10s | 16m35s | 51.43 | 49.91 | 49.70 |
| `rest5`, rest job | 13m41s | 5m13s | 5m13s | 19.80 | 19.32 | 19.29 |
| `core5`, core tool | 15m48s | 6m59s | 7m10s | 67.20 | 49.67 | 46.87 |
| `k10`, core tool 18 mm | 2m59s | 2m55s | 2m55s | 120.56 | 143.21 | **143.21** |
| `k95`, core tool 18 mm | 2m35s | 3m26s | **3m26s** | 149.99 | 155.81 | **155.81** |
| `riv2_geo`, Geodesic | 46m19s | 46m34s | **46m45s** | | | |
| `riv8_geo`, Geodesic | 27m29s | 27m26s | 27m30s | | | |

- More wood in one pocket while the sum goes down: `slot5` pocket 0 (7.00 to 8.57) and circle (1.73 to 2.46), `rest5` pocket 0 (13.53 to 13.91).
- `riv2_geo`: height field with the 3 mm radius: 171 mm³ cut only by 29c, 111 mm³ cut only by the base.
- **22 gate programs: 22 jobs, 0 failed, 16083 s to 15475 s.** `adaptive_dense` 934 to 672 s, `adaptive_star` 735 to 520 s, `adaptive_wave` 763 to
  579 s (B: 554 s). Slower: only op 01 of `base` (Geodesic), 1812 to 1865 s. It cuts 1019 mm³ that stayed before and leaves 120 mm³
  elsewhere, so the exception for wood applies. All others: +0 s.

**Islands** (R 3; about 1203 mm² of the wood are the islands):

| Job | Base | B | 29c | Wood base | 29c | Cut past an island ring, um: base / B / 29c |
|---|---|---|---|---|---|---|
| no helix | 41m50s | 31m30s | 31m13s | 1252.99 | 1253.95 | 6.63 / 6.63 / 6.63 |
| helix | 35m28s | 26m03s | 26m19s | 1272.24 | 1261.29 | 6.37 / 6.07 / 6.07 |
| core tool | 39m13s | 28m03s | 27m42s | 1272.96 | 1259.22 | 6.84 / **53.91** / 6.84 |
| slot lines | 78m36s | 82m55s | **82m55s** | 1261.99 | 1247.41 | 6.34 / 6.04 / 6.04 |

- **Correction: my report on B said "no cut past a wall". That was wrong.** B cut an island by 54 um in the core tool job.
  Without the midpoint read, step C also cuts 54 um in two jobs. 29c is not over the base in any job.
- Slot lines: 500 to 598 cycles for 14.58 mm² less wood. I did not find the cause.

## 5. The 30 x 25 mm pocket at many places

"Outside": the wall column is 1 ulp outside the wall (the third case). "Exact": it is on the wall. Each cell is mean / max.

| Set | Time, s, base | 29c | Wood, mm², base | 29c | Dots, base | 29c |
|---|---|---|---|---|---|---|
| 8 mm, 27 outside | 203 / 285 | 35 / 43 | 20.77 / 34.16 | 18.57 / 22.98 | 35 / 56 | 0 / 0 |
| 8 mm, 54 exact | 188 / 281 | 32 / 43 | 19.46 / 24.71 | 18.94 / 21.69 | 33 / - | 0 / 0 |
| 4 mm, all 134 outside | 117 / 388 | 74 / 96 | 7.34 / 18.71 | 5.69 / 12.51 | 7.6 / 71 | 1.3 / 4 |
| 4 mm, 12 exact | 72 / - | 62 / - | 8.80 / 14.18 | 6.16 / 12.84 | | |

All: 0 rapids in wood, 0 below the floor. Cuts past the wall: section 1. Peak width: 8.014 mm both (8 mm bit), 4.026 to 3.057 mm (4 mm bit, outside).
At five 8 mm places the peak goes from 3.9 to 7.5 mm up to 7.995 mm. It is the first cut out of the straight plunge, which all other places have too.

**Slower than the base:**

| Place, bit | Time, s | Wood, mm² | Cause |
|---|---|---|---|
| 13.1, 8 mm | 20 to 30 | 23.05 to 16.70 | cuts the strip on the low walls that the base leaves |
| 2.9, 3.4, 9.9, 4 mm | 81 to 86, 71 to 81, 62 to 72 | 10.94 to 9.30, 10.77 to 9.74, 8.28 to 8.01 | less wood stays |
| **10.9**, 4 mm | 71 to 72 | 7.47 to 8.20 | slower AND more wood; not found |
| **52.9**, 4 mm | 80 to 103 | 3.44 to 3.44 | 6 to 11 cycles; two of them are the plunges of section 1 |

**A normal bit has the same loss as the core tool, but it is smaller** [M]:

- 8 mm: more wood at 17 of 81 places, +1.33 mm² at most (1.9: 18.17 to 19.50). All at the high walls.
- 4 mm: more wood at 19 of 134 outside places. Worst: -8.0 (8.17 to 12.51, **+4.34**), -12.1 (+3.80), -9.6 (+3.36), 2.8 (+2.02), -0.9 (+1.82).
  In the 30 places of section 1: 3 places, +0.64 at most.
- At the high walls it is the class of row 30. **Place -0.9 is different**: a strip of about 0.1 mm stays along both LOW walls (2.63 to 4.46 mm²).
  I did not find why; the wood is less than a cell wide.
- The sum over the 134 places goes from 984 to 762 mm².

## 6. Tests and injections on the step C tree

| Gate | Result |
|---|---|
| lib `adaptive::` and `region_crossing_tests` | `ok. 101 passed; 0 failed; 1 ignored`, 57.30 s |
| sentry `..g_adaptwalldots` | `ok. 6 passed; 0 failed`, 25.97 s |
| `..g_coredescent` | `FAILED. 21 passed; 2 failed`, 32.49 s: the 2 known new reds |
| Geodesic binaries, 9 | 6 `ok` (2, 1, 2, 1, 1, 2 passed), `adaptive_geodesic_2d_renders_g1` 0 run (1 ignored), 2 `FAILED` |
| `geodesic_adaptive_keeps_the_research_geometry_s7_4` | `FAILED. 0 passed; 1 failed; 1 ignored`. Red on the base with the same assertion |
| `the_geodesic_preset_keeps_its_plan_s7_3` | `FAILED. 1 passed; 1 failed`. Red on the base with the same assertion |
| clippy, core, `--all-targets`, three features, `-D warnings` | rc 0 |
| `rustfmt --check`, 4 files | ok |

Moved values in the two red Geodesic pins (pin / base / B / 29c moves): island pocket 958 / 958 / 964 / 966, two levels 1970 / 1969 / 1980 / 1987,
shelf 1028 / 1026 / 1032 / 1032, star 2282 / 2266 / 2267 / 2287. I changed no pin.

| Injection | Lib filter | Sentry | Red |
|---|---|---|---|
| 1, link end on the lattice | 24 / 1 | 4 / 2 | dots at the bad places |
| 2, start of the link is read | 24 / 1 | 5 / 1 | `a_link_may_start_on_a_high_wall` |
| 3, no tolerance in the reach | 23 / 2 | 4 / 2 | `an_l_pocket..`, `no_place..` |
| 4, mop | 25 / 0 | 4 / 2 | `an_l_pocket..`, `a_wall_line_one_ulp_outside_is_not_drilled` |
| 5, load of a link | 24 / 1 | 5 / 1 | `each_keep_down_link..` |
| 6, no midpoint read | 24 / 1 | 6 / 0 | `a_short_chord_over_an_island_to_a_legal_end_is_refused` |
| 7, no tolerance in `crossed_by` | 24 / 1 | 5 / 1 | `an_end_one_ulp_past_a_wall_is_no_crossing`, `a_wall_line_one_ulp_outside_is_not_drilled` |

Each file is restored, and `cmp` is clean. The sentry does not see the fault of section 1.

## 7. Not run on step C

- **The long lists**, by your instruction: core `--lib` in full, the 218 core binaries, mcp, cli, viz. They run one time on the tree joined with row 30.
  On B: core `--lib` 3095 passed, 8 failed (the 8 known reds); mcp 43 passed; cli 0 failed; viz `--lib` 778 passed.
- Reds on B that the joined run must look at: `a_rough_takes_one_pass_per_layer` (new: standing wood 5937.4 to 5942.70 mm³), `g_adaptpassload` (red on the
  base too), `every_op_keeps_its_toolpath_g_opgolden` (red on the base, 256 to 272 lines), the byte parity of section 2.
- `strategy_advisor_smoke` does not end in 800 s, on the base or on B.
- Planning time: 0.81 to 1.12 of the base for the five jobs, but another project loaded the machine, so do not use it.
  On B, quiet machine: 0.74 to 1.01 for the five jobs, 1.13 for the islands with slot lines, 1.36 for the islands with the core tool.
- A check of the walls in the 22 gate programs, the GUI, a benchmark. No advisor tool exists in this session.

## 8. Open points for the lead

1. The safety stop of section 1: a step D here, or a part of row 30? I recommend that row 29 does not land without it.
2. The byte parity counts (section 2, item 4).
3. The causes that I did not find: islands with slot lines, places 10.9 and -0.9, the core tool loop (inferred only).
4. `slot`: 96 dots for each level, 0.25 mm inside the wall line. The base has them too.
