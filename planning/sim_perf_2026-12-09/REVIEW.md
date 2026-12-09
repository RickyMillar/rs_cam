# Simulation perf review (2026-12-09)

Status: review. `HANDOVER.md` is the plan of the work. No source file
changed. It replaces the order of
`BRIEF.md` section 5. [M] = measured in this review. [C] = read in the
code. [I] = inferred, not measured.

## 1. The measurement

Job: `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`,
`--resolution 0.1` (1.21 M cells), HEAD `e2089b491`. Four toolpaths: Face,
3D Rough (D6 flat end mill), Finish tier 0 (R2.0), Finish tier 1 (R1.0).
Machine: 12 cores, 24 threads.

- Release CLI: 2:05.5 wall, 914 s user, peak RSS 1.53 GB [M]. A cargo
  build at `-j 4` ran at the same time, so the wall time is an upper bound.
- A build with symbols (`--profile profiling`: release without LTO,
  `strip = "none"`, in `target/profiling/`), under `perf record -F 199`:
  generation 47.6 s, simulation 63.9 s [M].
- The evidence is in `~/.cache/rs_cam_simperf/` (`run_rel_01`,
  `run_prof_01/perf.data`). It is not in the repository.

| Simulation | Toolpaths | Time [M] |
|---|---|---|
| plan 1 | Face | 1.0 s |
| plan 2 | Face, Rough | 12.8 s |
| plan 3 | Face, Rough, tier 0 | 17.8 s |
| closing | all four | 32.2 s |

`S5 prefix memo: lookups=4 hits=0` [M]. On the wanaka "1 Back" setup the
same line reads 8 lookups, 0 hits (`memory_2026-11-23/REPORT.md`).

CPU share of the whole job, by symbol [M]:

| Share | Symbol | Note |
|---|---|---|
| 20.5 % | `RadialProfileLUT::lowest_surface_dist_sq` | new in `e038bb5d2` |
| 16.3 % | the swept metric kernel body | |
| 6.9 % | `SegmentSurface::at` | new in `e038bb5d2` |
| 6.5 % | `swept_coverage` | both routes |
| 5.1 % | the playback kernel body | the second replay |
| 2.5 % | `union_cut_height_above`, `ray_blend_above`, `sub_sample_levels` | the F4 cut |
| 0.3 % | mesh, deviations, clones | small at 1.2 M cells |
| 32 % | generation (push cutter, drop cutter, tool geometry) | not this area |

Active cores [M]: 6 to 7 in the metric walk of the rough, 11 to 13 in the
metric walk of the finish tiers, about 3.5 in a playback replay.

## 2. Findings

**F1. The slope fix costs about half of the stamp time.**
`lowest_surface_dist_sq` is a binary search of 12 steps over the 4096-bin
table. Both kernels call it for each covered cell of each sloped stamp.
With `SegmentSurface::at` it is 27 % of the job CPU and about 47 % of the
stamp CPU [M]. In the metric walk of the rough it is 3.7 of 6.2 active
cores [M]. The rough tool is a flat end mill: each bin slope is zero, so
each search runs all its steps and returns `radius_sq` [C].

**F2. The generation plan simulates in O(k^2).** Each rest operation gets
a Simulate step that replays the whole prefix with the full metric route,
the playback twin, the checkpoints, the mesh and the deviations. The
generator reads only its prior stock [C]. The memo that must prevent this
never hits [M]. The cause is not known: the memo also misses with
`--feed-modulation off` (4 lookups, 0 hits) and the log shows no size
refusal [M, added after the first issue of this review]. The feed
modulation pass (on by default) puts a new `Arc<AnnotatedToolpath>` in each
result after each simulation, and the memo key is the `Arc` identity [C];
that is at most a part of the cause. The memo sentry runs with
`adaptive_feed_modulation: false` [C]. The three plan simulations are
31.6 s of 63.9 s [M].

**F3. Each toolpath is stamped twice, and each toolpath keeps two grids.**
`stamp_playback_stock` replays each toolpath into `global_stock`. Only the
viewer scrub and one MCP image read `SimCheckpointMesh::stock` (two call
sites in `rs_cam_viz`) [C]. The CLI and the plan simulations never read it.
`stock_carry::map_stock_to_global` already maps a local stock to the global
frame for the scrub [C].

**F4. The live grid is a small part of the memory.** The estimate per cell
is `2 E dexel + G (dexel + mesh) + 2 mesh + dexel` with `dexel` = 29 B and
`mesh` = 98 B [C]. With E = 9 and G = 1 (the values that give the wanaka
refusal of 12.85 GiB [I]) that is 874 B per cell: 522 B of checkpoint and
prior grids, 294 B of display meshes, 58 B of the other two grids.

**F5. The display stride is ready and no caller uses it.** Each builder
sets `display_stride: 1`. `display_stride_for` has no production caller
[C].

**F6. The ray storage has a small blast radius.** 69 lines in `src/` read
`.rays`, 17 of them in `stock/dexel.rs`; 14 files name `DexelRay` or
`DexelSegment` [M].

**F7. The parallel width is the tool footprint.** A batch holds
consecutive stamps, so its active bands are the rows under the tool:
`2 R / cell / 8`. For a D6 tool at 0.1 mm that is 8 bands, and 6 to 7 cores
work [M].

**F8. Two brief items lose their reason.** W4 (the sort of 16 levels): the
F4 cut is 2.5 % of the CPU [M]. W1 (sparse record): after item A no stock
of a run keeps a record.

## 3. Options, best value first

Size: S = less than a day, M = some days, L = a week or more.

| Id | Change | Gain | Identity | Size | Area |
|---|---|---|---|---|---|
| K0 | Flat-tool fast path: when each bin slope of the table is zero and `k_sq > 0`, return `radius_sq` | about 45 % of the stamp CPU of a flat-tool toolpath [M: F1] | bits equal | S | mine |
| K1 | Skip `SegmentSurface::at` for a cell that the stamp cannot cut (section 4) | not known; up to half of the surface calls of a finish pass [I] | bits equal, stock and metrics | S | mine |
| K2 | Cheaper search: store `4 b^2` per bin; the probe order stays | about 1.5x on what is left of the search [I] | bits equal | S | mine |
| P | Plan simulations carve the stock only, and only the new toolpaths, from the stock that the last step left | this job: 31.6 s to about 6 s [I]; k simulations in place of k^2 / 2 | the stock is equal by the F5 sentry | M | `session/`, `compute/` |
| A | Delete the playback twin from the run; a checkpoint shares its local stock; the scrub maps it with `map_stock_to_global` | about 30 % of the closing simulation [I]; minus E grids (874 to 613 B per cell) | local stock bits equal; the scrub stock moves by one `f32` rounding | M | `compute/`, 2 viz sites |
| D | Set the display stride from a cell limit (4 M cells for example); share the scrub mesh by `Arc` | 294 to about 50 B per cell at stride 2 | no stock bit; the display mesh is coarser | S | `budget/`, viz |
| W2 | Heightfield storage: `top`, `bottom`, `conservative_top` arrays, a sparse table for a ray with more segments or added material | 29 to 9..13 B on each grid; a plain `f32` row for the kernel | bits equal | M | mine |
| T | More bands per footprint (2D tiles, or 2 to 4 rows per band) | up to about 1.7x on the metric walk [I: F7] | stock bits equal; the metric volume sums change in the last bit | M | mine, needs a ruling |
| R1 | Split a cut sample into its geometry part and its feed part, so the memo key does not hold the feeds | a re-simulation after an edit replays only from the edit | bits equal | L | `compute/`, `stock/` |
| R2 | Thin the checkpoints when memory is short (keep each n-th; replay with the stock-only route) | a degrade in place of a refusal | no stock bit | M | `compute/`, viz |
| R3 | A closed-form surface rule per tool shape in place of the table search | removes the search | the stock changes below a micron: a ruling | M | mine |

Memory, from the estimate formula (E = 9, G = 1) [I]:

| State | B per cell | At 16 M cells | Cells in 12 GiB |
|---|---|---|---|
| now | 874 | 13.0 GiB | 14.7 M |
| A | 613 | 9.1 GiB | 21.0 M |
| A + W2 (9 B) | 393 | 5.9 GiB | 32.8 M |
| A + W2 + D (stride 2) | 173 | 2.6 GiB | 74.7 M |

The wanaka 0.1 mm job (18.2 M cells) fits after A alone (10.4 GiB). After
A, W2 and D a 0.05 mm cell fits the same budget.

Time on this job [I]: K0 to K2, P and A together bring the simulation from
64 s to about 20 s. The gain grows with the number of rest operations.

## 4. K1 in detail

`HANDOVER.md` section 7.3 holds the rule, the proof obligations and the
sentry. In short: the surface that a stamp writes over a cell is never
under `tip_lo + h(center_d_sq)`, and the kernels hold both values before
they call `SegmentSurface::at`. A cell whose `conservative_top` is at or
under that bound, less a derived margin, cannot change. Under the bound the
inert verdict of the metric kernel is `conservative_top <= depth`, so no
cell under the bound needs the search.

## 5. Decisions for the operator

1. The order. My recommendation: K0, K1, K2 now (mine, bits equal), then
   P and A with the `compute/` owner, then D, then W2.
2. D: the cell limit of the display mesh.
3. T: can the metric volume sums move in the last bit? If yes, do it
   before the next bless of the G-OPGOLDEN and FM1 rest rows.
4. R3: the same question for the stock.
5. The 16 M cell ceiling: raise it after A and W2?
6. `BRIEF.md` W3 (the cap and the cell check) stays open. It is a
   correctness item.
