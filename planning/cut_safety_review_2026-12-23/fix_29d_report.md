# Row 29, step D alone on HEAD: a 2D Adaptive entry past a high wall

Base for each measurement: `659e0e609`. HEAD is now `5b67c4da0`; the two differ only in `planning/`.
Patch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/29/29d_on_head.patch`. It holds the 4 source files and the new test.
[M] = measured on the emitted program. [R] = read from the code.

## 1. Result

- 0 stands past a wall in each measured program. HEAD: up to 0.333 mm (4 mm bit), 0.412 mm (6 mm), 1.400 mm (18 mm). [M]
- The 22 gate programs are byte-equal to HEAD. No 3D Rough program moves. [M]
- At a place without the fault, nearly all programs are equal and none is slower. At one such 4 mm place, 0.06 mm² more wood stays. [M]
- **Two stop rules are met, almost only at places where HEAD had the fault: more wood, and a little more time.** Section 5.
- **One strip of wood at a low wall has no name in the warnings.** Section 5.

## 2. The cause (step 2, traced)

The fault point comes from the **ring search of phase 2**, `search.rs:1699` on HEAD. The caller is the later-pass caller, `path.rs:1256`.

- Place 2.7, 4 mm bit: the points are (31.0333, 20.0333) and (31.0333, 14.0333). They are the emitted X38.333 Y27.333 and Y21.333, 0.3333 mm past the wall.
- Places 40.9 and 51.9: 3 points each.
- The ring search builds a point as `mx + ci * step`. This differs from the lattice point in the last f64 bit. `is_machinable` truncates, and it then reads the cell beside the point.
- So your condition is necessary and not sufficient: at 2.7 the exact lattice column does not misread, but the ring point does.
- The other read (`search.rs:1684`) gave no fault point in any traced program. Only the unit test proves its repair.

## 3. What I built

| File | Change |
|---|---|
| `material_grid.rs` | constant `LATTICE_EPS_MM` = 1e-9 (text of 29c); `cell_index` uses it |
| `search.rs` | `ToolCentreRegion::stands`; `find_entry_point` gets `region`; both reads of phase 2 use one closure, `may_enter` |
| `path.rs` | both callers pass `link_load.region.as_ref()` |
| `mod.rs` | two test callers pass `None`; new unit test `a_grid_scan_entry_stands_in_the_region_g_adaptentrywall` |
| `tests/adaptive_goes_down_inside_the_walls_g_adaptentrywall.rs` | new sentry, 3 tests |

`may_enter` reads the mask at the cell index of the point. If there is a region, the point must also stand in it.
The smaller area of `entry_mask` and `entry_poly` stays a limit, because the mask read stays.

I also measured a form that accepts "in the mask OR on the ring". It was 10 to 14 s slower at 4 places without the fault, so I rejected it.

**`KeepDownLinks::RetractedByCaller` is constructed nowhere in `src` or `tests`** [R]. Only match arms and comments name it.
Thus no production job reaches the arm with no region. 3D Rough calls this planner only for its cut-length forecast (`adaptive3d/clearing.rs:4152`), under the 2D rule.

## 4. The other readers of `is_machinable` (step 4; none repaired)

Line numbers are of HEAD. Your numbers are of the 29c tree. "Misread" = the mask says inside, and the point is more than 1e-6 mm outside the exact region.
I counted reads in the 2D programs of the trace: the 3 places and 10 of the other jobs. I did not keep the counts of the gate jobs, so I have none for 3D Rough.

| Line | Reader | Production, rule | Misreads | Can it put the tool past a wall? |
|---|---|---|---|---|
| `search.rs:1684`, `1699` | `find_entry_point` | yes, 2D | 100, max 0.471 mm | YES. Repaired here |
| `path.rs:2695` | `mop_patch_start` | yes, 2D | 0 of 2048+ | **By its form, yes.** It reads a lattice point with the truncated read. 29c repairs it |
| `path.rs:516` | `feed_link_checked`, link ends | yes, 2D | 1 (0.333 mm, at 2.7) | Not by itself. The 1 is a result of the bad entry; `crossed_by` also holds the link |
| `search.rs:1215` | `search_direction_gradient` | yes, 2D | 32, max 0.357 mm | No. The caller (`path.rs:1425-1470`) reads the step again with the exact `legal_step` |
| `search.rs:1619` | `find_entry_via_distance_transform` | yes, 2D | 0 of 512+ | No. It takes only cells at 1.1 R or more from the boundary |
| `path.rs:145` | `is_clear_path`, 4 callers | no, historical rule only | - | not reached |
| `path.rs:332`, `342` | `legal`, `legal_step`, arm with no region | no | - | not reached |
| `path.rs:2383`, `2543`, `2546` | historical mop | no | - | not reached |
| `search.rs:1260` | `eval_candidate`, arm with no region | no | - | not reached |

`mod.rs:2339` and your `3618` are test code.

## 5. Proof on emitted programs (step 6)

HEAD to D. In all rows: 0 past the wall after, 0 rapids in wood, 0 below the floor, no cut outside, no higher peak width.
"Fault places" come from a scan of random rectangles that have the rounding condition on both axes.

| Set | Places | Equal | Time, s | Wood, mm² | Slower | Most added wood |
|---|---|---|---|---|---|---|
| 4 mm: the 30 places, 2.7 and 3.2 | 32 | 24 | 3469 to 3366 | 138.36 to 140.51 | 0 | +0.43 |
| 4 mm, fault places | 9 | 0 | 1431 to 924 | 42.83 to 45.20 | 0 | +0.63 |
| 4 mm, random | 150 | 146 | 18428 to 18185 | 709.74 to 709.85 | 0 | +0.07 |
| 6 mm, fault places | 56 | 0 | 5115 to 4360 | 763.69 to 802.63 | **4** (+5 s at most) | +1.96 |
| 6 mm, random | 150 | 150 | equal | equal | 0 | 0 |
| 18 mm core, fault places | 2 | 0 | 371 to 348 | 263.30 to 277.68 | 0 | **+11.12** |
| 18 mm core, random | 60 | 60 | equal | equal | 0 | 0 |
| 18 mm centre-cutting, fault places | 17 | 0 | 2351 to 2136 | 2017.41 to 2108.92 | **3** (+2 s at most) | **+14.41** |
| 18 mm centre-cutting, random | 60 | 60 | equal | equal | 0 | 0 |

Of the 4 changed programs in the random 4 mm set, 1 had the fault (0.300 mm). It is the tenth 4 mm fault place in the next table.
The 3 others are 1 to 113 s faster; one of them leaves 0.06 mm² more.
The 17 fault places of the centre-cutting bit come from an earlier scan run; the last scan run found 18.

How often HEAD has the fault in that scan: 4 mm 9 of 604, 6 mm 56 of 3406, 18 mm core 2 of 2755, 18 mm centre-cutting 18 of 1231.
The condition is met at 0 of 2051 places for a 6 mm bit in the 30x25 pocket. So I used the 56 fault places in place of your 20.
20 places of the condition for 8 mm, 18 mm core and 18 mm centre-cutting: all programs equal, 0 past. I ran these on the selected form in the variant binary.

**Where the added wood is, mm², sum over the fault places, HEAD to D:**

| Bit | Corner that no stand in the region reaches | Within a cell of a high wall | Within a cell of a low wall | Inner |
|---|---|---|---|---|
| 4 mm (10) | 33.04 to 34.62 | 12.83 to 13.33 | 1.30 to 1.40 | 0.03 to 0.30 |
| 6 mm (56) | 402.45 to 436.18 | 239.50 to 243.37 | 113.44 to 112.92 | 8.36 to 10.21 |
| 18 mm core (2) | 139.45 to 139.86 | 64.50 to 73.89 | 54.29 to 57.40 | 5.07 to 6.54 |
| 18 mm centre-cutting (17) | 1102.44 to 1185.13 | 558.88 to 584.73 | 340.62 to 315.34 | 15.48 to 23.75 |

- 4 mm, 6 mm and 18 mm centre-cutting: most of the added wood is in the corner. HEAD cut it only because the tool stood past the wall.
- 18 mm core: most of it is skin at the walls, not the corner.
- Outside the corners, some places have over 0.5 mm² more: 0 of 10, 5 of 56, 2 of 2 and 13 of 17, in the order of the table.
- The new wood is of the size that HEAD leaves in the same pocket at places without a fault. I compared the 8 worst places with 30 other places each. 6 of 8 are in the range of HEAD.
  The 2 others are above it: 18 mm core 71.7x84.1, 155.7 against 147.5 at most; 6 mm 24.7x29.8, 17.01 against 15.31 at most.

**The worst place:** 18 mm centre-cutting bit, corner (106.2, 19.6), 85.4x67.8 mm, stepover 7.2 mm. 98 to 100 s, 141.18 to 155.59 mm².
About 13 mm² of it is a strip at the LOW Y wall, X 20 to 30. HEAD cut it with a pass from (19, 19) to (27.987, 19). D has no such pass.
**No warning names this strip.** The 29c tree leaves 107.97 mm² at this place in total, so row 29 decreases it.

## 6. Gate programs and other jobs (step 7)

- 22 gate programs: `22 jobs, 0 failed`, `22 compared`, 0 differ.
- Wall check of the 2D Adaptive ones, sampled each 0.05 mm: `adaptive_star` 0.44 um, `adaptive_wave` 5.35 um, `adaptive_dense` 0.55 um past a wall.
  HEAD has the same values. They are inside the 10 um arc flattening of the inset. 0 centres are outside the drawing.
- 21 other jobs: 19 equal, `riv2_geo` and `riv8_geo` included. 2 changed, and both are faster:

| Job | Time | Pecks (dots) | Wood |
|---|---|---|---|
| `slot5` | 45m51s to 45m49s | 358 to 356 | pocket 1: 1.73 to 1.79 mm²; the others equal |
| `rest5` | 13m41s to 13m32s | 97 to 95 | equal (1.22 / 0.11) |

  Cause: the cell read accepts a legal point on a low wall (`rest5`: X15 Y28.333). The truncated read refused it.

## 7. Tests (step 8)

| Gate | Result |
|---|---|
| core `--lib adaptive::` | `test result: ok. 86 passed; 0 failed; 1 ignored` |
| new sentry | `3 passed; 0 failed` |
| 33 integration tests (2D Adaptive, Geodesic Adaptive, entries) | 27 green, 6 red |
| `adaptive3d_emission_byte_parity` | `1 passed; 5 failed`, the same messages as the base |
| clippy, workspace, `--all-targets`, three features, `-D warnings` | rc 0 |
| `folder_maps_name_real_files_f140` | `test result: ok. 4 passed; 0 failed` |
| `rustfmt --edition 2024`, 5 files | no difference |

The 6 red tests are red on the base with the same messages. I changed no pin:
`a_clearing_cut_holds_the_pass_load_g_adaptpassload` (1 passed, 1 failed), `a_geodesic_arc_end_reads_the_stock_p22f2` (1, 1),
`adaptive_plans_every_inset_piece_g_adaptpieces` (4, 1), `every_op_keeps_its_toolpath_g_opgolden` (1, 1),
`geodesic_adaptive_keeps_the_research_geometry_s7_4` (0, 1), `the_geodesic_preset_keeps_its_plan_s7_3` (1, 1).

**Injections** (each restored, checked with `cmp`):

| Injection | Unit test | Sentry |
|---|---|---|
| none | `1 passed; 0 failed` | `3 passed; 0 failed` |
| old read of the point itself | `0 passed; 1 failed` | `3 passed` (this read has no fault in these pockets) |
| old read in the ring search | `0 passed; 1 failed` | `0 passed; 3 failed` |
| both (= HEAD) | `0 passed; 1 failed` | `0 passed; 3 failed` |

Past the wall under the injection: 4 mm at 2.7, 40.9 and 51.9, 0.333 mm each; 6 mm at 3 places, 0.412, 0.200 and 0.100 mm; 18 mm core at 2 places, 1.400 mm each. After the repair: 0.000000 at all 8.

## 8. Not run

- The full core `--lib`, the viz, cli and mcp tests, the core full gate, a benchmark, the GUI.
- An advisor call. This session has no advisor tool.

## 9. Open points for the lead

1. Accept or refuse the added wood at the fault places (section 5), and the strip that no warning names.
2. `path.rs:2695` keeps the truncated read until 29c lands. I saw no misread there, but the form is the same.
3. `RetractedByCaller` has no constructor. You can delete it with its arms as its own item.
4. I did not edit `adaptive/CLAUDE.md`; it is not in the brief. The sentry list needs `adaptive_goes_down_inside_the_walls_g_adaptentrywall`. The file has 3,063 characters.

Break: `find_entry_point` (`pub(crate)`) has one more parameter. No public interface changes.

## 10. Lead check, 2026-12-27

- Own replay (`~/.cache/rs_cam_lead_scratch_2026-12/chk29d/my.py`): 212 random pockets, rectangle, L and T shapes, 4, 6 and 8 mm bits. The checker
  reads only the distance from each move to the pocket line. Past a wall by more than 0.01 mm: HEAD 3 (0.333, 0.267, 0.244 mm), step D 0.
  One T-shaped 4 mm place reads 0.0051 mm in both, at an inner corner, inside the arc tolerance of the inset.
- Accepted: the added wood at the fault places, the strip with no name at (106.2, 19.6), and up to 5 s at 7 places. Rows 29 and 30 must
  remove the strip and win the time back (`brief_30.md`).
- The sentry name is in `adaptive/CLAUDE.md`.
- Full check on the tree of the commit: clippy 0, fmt 0, demo 0, 22 gate programs equal. Core `--lib` 3058 passed, 8 known reds (part 2 ran
  again, because the first run hit the 400 s limit of the script). 25 named test files: 5 red, with the same message lines as the base.
  `the_geodesic_preset_keeps_its_plan_s7_3` and `adaptive3d_emission_byte_parity` ran from the build of the agent: the known reds.
  viz 219 programs, 1787 passed, 3 known reds. cli 130 passed, mcp 43 passed. Not run: the core full gate.
