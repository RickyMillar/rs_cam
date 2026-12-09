# W2.2: the ray storage. The report (2026-12-10)

Base: HEAD `052b8eb3c` (W2.1 is `bfb6cbba8`). The implementer did not commit.
No git write ran. `git status --short -- crates/` was empty before the
first edit.

## 1. Result

- A grid cell is now one `DexelSegment` (12 B) with a tag in the slot byte.
  A ray of two or more segments is a run in the overflow pool of its band.
- `DexelGrid::column_bytes()` = 12 + 4 + 1 = **17** (was 29).
- Every stock bit stays equal on every net that ran (section 6). The
  reference test compares the storage with the `SmallVec` model by bits
  after each of 204 000 steps.
- The 8 known reds of core `--lib` have the same messages and the same
  numbers as at W2.1. Only the timing number of
  `the_envelope_meets_its_time_budget` differs (557 ms -> 502 ms over the
  budget; a wall-clock test).

Files (`git diff --stat`: 13 files, 862 insertions, 312 deletions, plus the
new test file of 538 lines):

| File | Change |
|---|---|
| `src/stock/dexel.rs` | the storage, `RayMut`, `RayBandMut`, `RayStoreMut`, `parts_mut`, `BAND_ROWS`, `band_cells`, `band_of`; the generic ray helpers; the W2.1 tests rewritten on the interface; 3 new unit tests |
| `src/stock/dexel_storage_tests.rs` (new) | the reference test |
| `src/stock/material_slot.rs` | `MaterialSlot::is_valid`, `MaterialSlot::checked`; doc |
| `src/dexel_stock/band.rs` | `BAND_ROWS` is a re-export; `bands()` / `par_bands()` take no row count; the chunk is `band_cells(cols)` |
| `src/dexel_stock/stamping.rs` | `cut_parts` finds its record pool with `band_of`; one import less |
| `src/dexel_stock/sample_coalesce.rs` | **outside my list** (see 7.1): the staging budget stays 28 B per column |
| `src/budget/estimate.rs` | doc of `dexel_cell_bytes` (the code already read `column_bytes()`) |
| `src/compute/sim_prefix.rs` | the memo estimate adds `overflow_bytes()` |
| `tests/material_per_segment_s1.rs`, `tests/memory_budget_core_b1_b2_b3.rs`, `tests/sim_prefix_memo_s5.rs` | moved pins (section 5) |
| `src/stock/CLAUDE.md`, `src/dexel_stock/CLAUDE.md`, `src/budget/CLAUDE.md` | one line each; each file stays at 40 lines |

## 2. The storage as built (`stock/dexel.rs`, "Ray storage (W2.2)")

### 2.1 The encoding

- `struct RayCell(DexelSegment)`: private. No `&[RayCell]` type-checks as a
  ray. The one way from a cell to its segments is `view`.
- `EMPTY_TAG = u8::MAX`, `OVERFLOW_TAG = u8::MAX - 1`. A `const` assert
  holds both at or above `MATERIAL_SLOT_CAPACITY`.
- `RayCell::kind` is THE decode: slot byte `EMPTY_TAG` -> `Empty`,
  `OVERFLOW_TAG` -> `Overflow { offset, len }` (from `enter.to_bits()` and
  `exit.to_bits()`), any other value -> `Single`. No other code reads the two
  fields of a tag cell. A tag cell is built by a struct literal, never by
  `DexelSegment::new` (its `debug_assert!(enter <= exit)` would read the
  bits as numbers).
- `view(cell, pool)`: `Empty` -> `&[]`; `Single` ->
  `std::slice::from_ref(&cell.0)`; `Overflow` -> the pool run. The pool
  comes from a closure that only the `Overflow` arm calls, so a cell of one
  segment takes no pool access. No `unsafe`.
- `store(cells, idx, pool, segs)` is THE encode. Every write of a ray goes
  through it, except the shrink fast path of a single cell (2.4), which
  writes back the segment that it read or the empty tag.

### 2.2 The pool and the free rule

`struct OverflowPool { segs: Vec<DexelSegment>, live: usize }`, private.
`live` is the sum of the counts of the overflow cells of the band.

- A ray that grows past its run gets a new run at the end of the pool. Its
  old run becomes dead slots.
- A ray that shrinks to two or more segments keeps the start of its run.
  The slots past the new count become dead.
- A ray that returns to one segment goes back into the cell; a ray that
  returns to zero becomes the empty tag. Its whole run becomes dead.
- When `live` is zero, the pool releases its memory (`segs = Vec::new()`).
- When the dead slots are more than `max(live, cells / BAND_ROWS)`, the pool
  compacts: it walks the cells of the band in order, copies each live run to
  a new `Vec` and writes the new offset into the cell (`compact_if_due`).

The bound: the pool holds at most `2 * live + cells / BAND_ROWS` segments
(`cells` = the cells of the band), and no memory when `live` is zero.
Between two compactions the pool only grows, so the `Vec` doubling keeps
its capacity at most `max(2 * len, 4)`. In bytes (`OverflowPool::bytes`,
by capacity): at most `12 * max(2 * (2 * live + cells / BAND_ROWS), 4)` for
each band with a live run. The
slack of one band row pays for the walk: a compaction needs more than
`cells / BAND_ROWS` dead slots since the last one, so it reads at most
`BAND_ROWS` cells for each slot that died. The reference test asserts the
bound and the `live` count for every band every 64 steps and at the end.

`RayMut` holds the cells of its band (not one cell), the band-local index
and the pool, so a compaction can run at any write, in a parallel band too.

### 2.3 The band partition

- `BAND_ROWS` moved to `stock/dexel.rs` (`pub(crate)`, the doc moved with
  it). `dexel_stock/band.rs` re-exports it (`pub(super) use`), so the other
  `dexel_stock` files compile unchanged.
- `band_cells(cols) = max(BAND_ROWS * cols, 1)` and
  `band_of(idx, cols) = idx / band_cells(cols)` are the ONE partition. The
  pool count is `cells.div_ceil(band_cells(cols))` (from the cell count, not
  from `rows`).
- Choice on the free row count of W2.1 (open point 1): **the parameter is
  gone.** `RayStoreMut::bands()` and `par_bands()` take no row count and
  chunk by `band_cells`. The two calls in `band.rs` and its two `chunk`
  values use the same function. No test needs another value; the W2.1 band
  test now uses a grid of 19 rows (two full bands and one short band).
- `bands()` / `par_bands()` zip each cell chunk with its pool. A band gets
  `&mut` to its own cells and its own pool only.
- `DexelGrid::cut_parts` (`stamping.rs`) finds its level pool with
  `band_of`; `into_ray_mut`, `ray_mut_at` and `ray_mut` find the cell band
  and the overflow pool with `band_of` in `ray_mut_in`.
- `begin_toolpath(from_high, band_rows)` keeps its parameter for the level
  pools; every caller passes `BAND_ROWS` (open point 2).

### 2.4 The edit paths of `RayMut`

- The free helpers of today are now thin `pub` wrappers on private generic
  functions over `SmallVec<A>` (`subtract_above_in` and the rest). The
  arithmetic did not change; the wrappers keep their signatures on
  `&mut DexelRay`.
- Shrink ops (`subtract_above`, `subtract_below`, `blend_above`,
  `blend_below`; macro `shrink_edit!`):
  - `Empty`: nothing (each helper leaves an empty ray empty).
  - `Single`: the helper runs on an inline `DexelRay` of one segment (the
    exact storage of today for such a cell); the result goes back as the
    segment or the empty tag. No pool access.
  - `Overflow`: the helper runs on a `Scratch` (`SmallVec<[_; 8]>`), then
    `store`. A `debug_assert` checks that the count did not rise (a stamp
    kernel never grows a ray, W2_INVENTORY 4.1).
- Grow ops (`subtract_interval`, `union_interval`): always `Scratch` +
  helper + `store`.
- `set`, `clear`: `store`.

## 3. The spill moments and where the code handles them

| Moment (W2_INVENTORY 4.2, 4.3) | Code |
|---|---|
| `ray_subtract_interval` split | `RayMut::subtract_interval` -> `edit(false, ..)` -> `store`, new-run branch |
| `ray_union_interval` | `RayMut::union_interval`; `DexelGrid::union_interval_at` now calls it |
| the carry (`stock_carry.rs`, `set_ray`) | `RayMut::set` -> `store` |
| `restore_z_window_from` | `copy_rays_from`: a cell pair of `Empty`/`Single` copies the cell; any overflow cell on either side goes through `view` of the source and `store` of the destination, so no pool offset of the source enters the destination |
| `Clone for DexelGrid` | clones the cells and the pools (dead slots included, so the offsets stay valid) |
| construction | `from_bounds`: single cells, one empty pool per band; `from_rays`: empty cells, then `set_ray` for each ray |
| return to one / to zero in a stamp kernel | `shrink_edit!` `Overflow` arm -> `store` (`[one]` / `[]` arms) -> `compact_if_due` |
| return in `subtract_interval`, `union` merge | `store` |

## 4. The reference test (`stock/dexel_storage_tests.rs`)

- Model: `Vec<DexelRay>` written by the free helpers. Real: a
  `TriDexelStock` (`z_grid`) driven through the interface.
- Two pairs (main and side). From time to time the main grid is cloned into
  the side (`checkpoint()`), or the side into the main (`clone()`); both go
  on.
- Operation mix of `step` (20 kinds; `step_on_one_ray` has kinds 0 to 12,
  `step_on_the_grid` kinds 13 to 19): `ray_mut().subtract_above`,
  `ray_mut_at().subtract_below`, `blend_above`, `blend_below` (with NaN, 0,
  1, 1.5, -0.25 and values between), `subtract_interval` (2 arms),
  `subtract_interval_at`, `union_interval` (3 arms, slots 0 to 3),
  `union_interval_at`, `clear`, `set` / `set_ray` (0 to 5 sorted segments,
  touching neighbours, equal slots), `copy_rays_from` (a span of up to
  three rows, often across a band edge; one case of eight off the grid),
  `restore_z_window_from` (a window of up to `BAND_ROWS + 1` rows),
  `clear_above_at` / `clear_below_at`, serial bands of `parts_mut` (a cut on
  4 band-local cells of each band), parallel bands (a cut on every cell, a
  pure function of the index and a seed), `into_ray_mut`, and a
  union-cut-union that brings a drained ray back to several segments.
- Values: a 0.5 mm lattice from -1 to 12 mm, one case of eight moved one
  `f32` step up or down; one pair of eight has zero length.
- Shapes (rows x cols): 1x1, 5x3, 9x7, 17x5, 24x4, 13x11. Rows 9, 17 and 13
  are not a multiple of `BAND_ROWS`; 24 is. Two seeds each, 17 000 steps
  each: **204 000 steps**.
- After each step: every cell of both grids against its model (count, then
  `enter.to_bits()`, `exit.to_bits()` and the slot of each segment, in
  order).
- Counts of the run (the same on both storages; same generator):
  `steps 204000, steps_with_overflow 179847 (88.2 %), spills 17242,
  respills 16436, to_one 7940, to_zero 9244, max_len 15`. The test asserts
  floors: spills >= 10 000, respills >= 2 000, to_one >= 2 000,
  to_zero >= 1 000, max_len >= 4, steps with an overflow ray >= half.
- Pool rule (`pool_rule_holds`): one pool per band; `live` equals the sum of
  the overflow counts; runs lie in the pool and do not overlap; each run has
  at least 2 segments; `segs.len() <= 2 * live + cells / BAND_ROWS`;
  capacity at most `max(2 * len, 4)`; capacity 0 when `live` is 0. Every
  64 steps and at the end.
- Time: about 3.3 s in the test profile (`finished in 3.35s` for 98 tests,
  this test included).

### 4.1 Green on the storage of W2.1, then on the new storage

- On the `SmallVec` storage, with `BAND_ROWS` already moved and `bands()`
  without a parameter (an interface move, no storage change):
  `test result: ok. 92 passed; 0 failed; 0 ignored; 0 measured; 2880 filtered out; finished in 3.46s`
  (`--lib -- stock::dexel`). Copies: `~/.cache/rs_cam_simperf/w2_2/dexel.rs.w21`,
  `dexel_storage_tests.rs.w21`.
- The only diff of the test file between the two green runs is the adapter
  `pool_rule_holds` (a no-op on the old storage) and `rustfmt` line breaks.
- On the new storage:
  `test result: ok. 94 passed; 0 failed; 0 ignored; 0 measured; 2880 filtered out; finished in 3.18s`
  (the two new unit tests included).

### 4.2 Injections (each restored with `command cp -f` from `dexel.rs.good`; `cmp` clean after the loop)

Log: `~/.cache/rs_cam_simperf/w2_2/injections.log`.

| | Defect | Result |
|---|---|---|
| a | return from 2 to 1 keeps the other segment | `test result: FAILED. 0 passed; 1 failed; ...`; `side step 65 cell 0: got [.. enter: 1.0, exit: 5.5, slot 0], want [.. enter: 6.0, exit: 8.5, slot 1]` |
| b | a spill from a single cell writes the two segments in reverse | `test result: FAILED. 0 passed; 1 failed; ...`; `main step 2 cell 0: got [3.0..7.5000005 slot 1, 0.0..3.0 slot 0], want [0.0..3.0 slot 0, 3.0..7.5000005 slot 1]` |
| c | a spill from a single cell writes slot 0 on the moved segment | `test result: FAILED. 0 passed; 1 failed; ...`; `side step 31 cell 0: got [.., 5.5..9.0 slot 0], want [.., 5.5..9.0 slot 1]` |
| d | `Clone` drops the pools | `test result: FAILED. 0 passed; 1 failed; ...`; panic in `OverflowPool::run` (a run of the clone lies off its empty pool) |
| e | `ray_mut_in` takes the pool of band `(band + 1) % n` | `test result: FAILED. 0 passed; 1 failed; ...`; panic in `OverflowPool::run` (a reader finds the run off the right pool) |
| f (extra) | `compact_if_due` never compacts | `test result: FAILED. 0 passed; 1 failed; ...`; `band 0: the pool holds 9 segments for 3 live` |

## 5. Moved pins

| Pin | Old | New | Kind |
|---|---|---|---|
| `material_per_segment_s1`: `DexelGrid::column_bytes()` | 29 | 17 | byte size |
| `material_per_segment_s1`: `dexel_cell_bytes()` | 29 | 17 | byte size |
| `memory_budget_core_b1_b2_b3`: `column_bytes()` = sum of `size_of` | `DexelRay + f32 + bool` | `DexelSegment + f32 + bool` | byte size (formula) |
| `stock/dexel.rs` unit test `column_bytes_is_the_size_of_the_cell_arrays` | `DexelRay + f32 + bool` | `DexelSegment + f32 + bool`, and `size_of::<RayCell>() == size_of::<DexelSegment>()` | byte size |
| `sim_prefix_memo_s5` mirror (`checkpoint_bytes`) | `cell_count * column_bytes` per grid | `cell_count * column_bytes + overflow_bytes()` per grid | byte estimate (an inequality) |
| `sample_coalesce` unit test | `column_bytes() - size_of::<bool>()` | `size_of::<DexelRay>() + size_of::<f32>()`, and `== 28` | the policy value does NOT move: 28 before and after |

No pin of a stock value moved. `material_per_segment_s1` keeps
`size_of::<DexelRay>() == 24` and its standalone spill asserts. The D
sentry (`a_display_stride_degrades_before_a_refusal_d`) reads
`dexel_cell_bytes()` symbolically and types no value: no edit.

## 6. Test results (each `test result:` line)

The lines in 6.1 to 6.3 are from the runs before the last two code edits.
Section 6.4 gives the runs after them.

### 6.1 The bit nets (HANDOVER 6.1)

```
a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope: test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.00s
a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope:        test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s
a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan:     test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.34s
the_simulation_meets_the_swept_volume_g_simscan:              test result: ok. 0 passed; 0 failed; 9 ignored; 0 measured; 0 filtered out; finished in 0.00s
swept_stamping_s1:                                            test result: ok. 9 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 2.88s
band_stamping_determinism_s3:                                 test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.25s
sub_cell_stamping_fa:                                         test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
dexel_stock_z_frame_f024:                                     test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.06s
playback_band_dispatch_s6:                                    test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.99s
sim_trace_sample_rate_g_simmem:                               test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.84s
stock_changes_apply_to_the_stock_s3:                          test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
a_helix_inside_the_core_leaves_a_post_g_simcore:              test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s
a_split_descent_strikes_like_one_move_g_simcore:              test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.51s
rest_stock_identity_g_restres:                                test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
sim_prefix_memo_s5:                                           test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.85s
--lib the_six_cell_loops:                                     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2973 filtered out; finished in 0.44s
```

### 6.2 The named sentries

```
material_per_segment_s1:                                  test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
added_material_cuts_as_stock_s6:                          test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.61s
stock_carries_across_setups_s0:                           test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
checkpoint_mesh_ab_m2:                                    test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
checkpoint_mesh_on_demand_m2:                             test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
memory_budget_core_b1_b2_b3:                              test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
the_scrub_stock_is_the_mapped_local_stock_a:              test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s
a_display_stride_degrades_before_a_refusal_d:             test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
lateral_scrub_playback_stock_g_lateralscrub:              test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
sim_identity_setup_playback_frame:                        test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
sim_peak_memory_g_simmem:                                 test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.28s
a_rerun_releases_the_old_simulation_g_simmem:             test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth:     test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer:   test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
stock_changes_stale_from_their_setup_on_s2:               test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

### 6.3 Core `--lib`, check, clippy, viz, format

Core `--lib` ran in three filtered parts, because one tool call ends at
180 s (logs `~/.cache/rs_cam_simperf/w2_2/core_lib_{1,2,3}.log`):

```
-- compute::                                           test result: FAILED. 358 passed; 1 failed; 2 ignored; 0 measured; 2613 filtered out; finished in 123.71s
-- stock:: adaptive3d::                                test result: FAILED. 360 passed; 6 failed; 7 ignored; 0 measured; 2601 filtered out; finished in 45.27s
-- --skip compute:: --skip stock:: --skip adaptive3d:: test result: FAILED. 2234 passed; 1 failed; 6 ignored; 0 measured; 733 filtered out; finished in 19.55s
```

- The three parts cover all 2974 tests (one test matches two filters).
  2951 passed, 15 ignored, 8 failed. W2.1 had 2970 tests; the 4 new tests
  are the reference test, `band_of_follows_the_chunks_of_the_bands`,
  `a_tag_never_reads_as_a_slot_and_a_bad_slot_is_refused` and
  `a_bad_slot_panics_in_a_debug_build`. (`a_bad_slot_leaves_the_ray_in_a_release_build`
  runs only without debug asserts.)
- The 8 reds are the known 8. Their messages, sorted, equal those of
  `~/.cache/rs_cam_simperf/w2_1/core_lib.log` line for line (`PARITY:`
  717/128/1361/225 cells, `worst 0.18873018`, `cuts 3.52 mm`,
  `cuts 8.98 mm`, the same panic lines), except the wall-clock number of
  `the_envelope_meets_its_time_budget` (557 ms -> 502 ms over the budget).
- `check --workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support`:
  `Finished`, no warning of ours.
- `check -p rs_cam_core --benches`: `Finished`, no warning.
- `clippy --workspace --all-targets --features .. -- -D warnings`: exit 0
  (after two fixes: `from_rays` consumes its `Vec`; one redundant `clone`
  in a test). After the last edit: `clippy -p rs_cam_core --lib --tests --
  -D warnings`: `Finished`, no warning.
- viz `--lib` (`-j 2 -- --test-threads 2`):
  `test result: ok. 716 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 61.50s`
- Format: `rustfmt --edition 2024 --check` on each changed `.rs` file: clean.
  One write-mode `rustfmt` on `stock/dexel.rs` and
  `stock/dexel_storage_tests.rs` (twice); after each, `git status --short --
  crates/` showed only my 14 files.

### 6.4 The final runs (after the last code edit)

Two later code edits: `begin_toolpath` fills the replay record without a
temporary list, and `compact_if_due` takes the count from `kind()` (not
from the bits of the cell). The test step is split in two functions with
the same generator sequence (the moment counts of section 4 stay). Logs:
`~/.cache/rs_cam_simperf/w2_2/final_run.log` (before the compaction edit)
and `final2.log` (after it, the last).

`final2.log`:

- `nets.sh` (`~/.cache/rs_cam_simperf/w2_2/nets2/`): the 15 bit nets and
  `the_six_cell_loops`, every line `ok`, the same counts as in 6.1 (for
  example `swept_stamping_s1: test result: ok. 9 passed; 0 failed; 1
  ignored; 0 measured; 0 filtered out; finished in 2.71s`, `--lib
  the_six_cell_loops: test result: ok. 1 passed; 0 failed; 0 ignored; 0
  measured; 2973 filtered out; finished in 0.46s`).
- Core `--lib`, three parts:

```
-- compute::                                           test result: FAILED. 358 passed; 1 failed; 2 ignored; 0 measured; 2613 filtered out; finished in 120.38s
-- stock:: adaptive3d::                                test result: FAILED. 360 passed; 6 failed; 7 ignored; 0 measured; 2601 filtered out; finished in 45.77s
-- --skip compute:: --skip stock:: --skip adaptive3d:: test result: FAILED. 2234 passed; 1 failed; 6 ignored; 0 measured; 733 filtered out; finished in 19.37s
```

  The same 8 known reds; the sorted messages equal the W2.1 log except the
  wall-clock number of `the_envelope_meets_its_time_budget` (734 ms over
  the budget in this run).
- `clippy --workspace --all-targets --features .. -- -D warnings`: exit 0.
- `rustfmt --edition 2024 --check` on each changed `.rs` file: clean.
- `--lib -- stock::dexel` after the last edit:
  `test result: ok. 94 passed; 0 failed; 0 ignored; 0 measured; 2880 filtered out; finished in 3.25s`.

`final_run.log` (before the compaction edit, after `begin_toolpath`):

- The 15 named sentries: the same counts as in 6.2, each `ok`.
- `--lib -- stock::dexel dexel_stock:: budget::`:
  `test result: ok. 190 passed; 0 failed; 0 ignored; 0 measured; 2784 filtered out; finished in 31.82s`.
- cli: 21 `test result:` lines, all `ok`, 0 failed (the first:
  `test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.84s`).

`folder_maps_name_real_files_f140` (after `stock/CLAUDE.md` names
`dexel_storage_tests.rs`): `test result: FAILED. 3 passed; 1 failed; ...`.
The one red is `every_rs_file_is_on_a_map_f140` for
`dexel_stock/swept_surface_skip_tests.rs` (item K1). It is not mine:
`git show HEAD:crates/rs_cam_core/src/dexel_stock/CLAUDE.md` does not name
that file either. Before my map edit the same test also listed
`stock/dexel_storage_tests.rs`; that entry is gone.

The viz run (6.3) is from before the last two core edits.

## 7. Findings and open points

1. **`sample_coalesce.rs` is outside my file list.** Ruling 8 forces the
   edit: at W2.1 the budget was `column_bytes() - size_of::<bool>()`, which
   falls to 16 under W2.2 with no compile error, and its unit test mirrored
   the same expression. It is now `size_of::<DexelRay>() + size_of::<f32>()`
   (28) with the policy comment, and the unit test pins 28.
2. `begin_toolpath(from_high, band_rows)` keeps a free row count for the
   level pools. Every caller passes `BAND_ROWS`. A later change can drop the
   parameter so that the level pools use `band_cells` too.
3. The hot path of a single cell now does: one bounds check of the band
   slice, one byte compare (the tag), a copy into an inline `DexelRay`, the
   helper of today, and a copy back. The lead's benchmark decides whether it
   costs time. `RayMut::new` adds one `assert!` of the band-local index for
   each handle.
4. A slot at or above `MATERIAL_SLOT_CAPACITY` (the field stays `pub`; 58
   construction sites and `serde(transparent)`) is refused at the doors:
   `RayMut::union_interval`, `DexelGrid::union_interval_at` (refused before
   any side effect), and inside `store` for `set`, `set_ray`, `from_rays`
   and the carry. A debug build panics (test
   `a_bad_slot_panics_in_a_debug_build`). In a release build the ray keeps
   its old segments, and `from_rays` leaves the cell empty: this is by
   inspection of the code only. The test
   `a_bad_slot_leaves_the_ray_in_a_release_build` holds the claim, but it
   compiles only without debug asserts, and no release test build ran. No existing code
   or test writes such a slot (`rg 'MaterialSlot\((8|9|..|255)'`: no hit).
5. The memo estimate now counts `overflow_bytes()` (pool capacity plus the
   pool list). Per grid cell it falls from 29 B to 17 B. As at W2.1, a
   fall can only turn a refused snapshot into a stored one, never the
   reverse. No test pins a value.
6. `budget::estimate::dexel_cell_bytes()` (17) does not count the overflow
   pools: a plan cannot know them. A stock with much added material can
   hold more than the estimate; the pool of a cell of n segments costs 12 n
   B plus at most the dead slots of the free rule.
7. `Clone` copies the dead slots of a pool. They are bounded by the rule
   (2.2). A compact clone is possible if the benchmark shows a cost.
8. `folder_maps_name_real_files_f140` is red at HEAD for
   `dexel_stock/swept_surface_skip_tests.rs` (K1). One token in
   `dexel_stock/CLAUDE.md` fixes it; I did not add it (not my file).
9. One tool call ends at 180 s. The injection loop and the viz run went to
   the background on their own (the injection loop) or by request (viz, the
   final run). Each ran alone; no two cargo jobs overlapped.

## 8. Bytes per cell

| | W2.1 | W2.2 |
|---|---|---|
| ray storage per cell | 24 (`DexelRay`) | 12 (`RayCell`) |
| `conservative_top` | 4 | 4 |
| `machined` | 1 | 1 |
| `column_bytes()` / `dexel_cell_bytes()` | 29 | **17** |
| a ray of n >= 2 segments, extra | 12 n heap (`SmallVec` spill, kept after a return to 1) | 12 n in the pool, freed on a return to 1 or 0 (dead slots bounded by 2.2) |
| `sample_coalesce` staging column | 28 | 28 (pinned) |

## Lead review and gates (2026-12-10)

- The lead read the encode, the decode, the pool and the write handle.
  The lead added one debug check: the single-segment path of a cut holds at
  most one segment after the cut.
- Job identity (6.2): `IDENTICAL` against `base_e2089b491`, two runs.
- Peak RSS of the benchmark job: 1.519 GB to 1.342 GB and 1.336 GB.
- Timing: wall 1:23.0 and 1:23.6; `simulate_s` 31.8 and 32.1 (W2.1: 31.4
  and 32.7). The copy of a cell into an inline ray shows no cost.
- Nets of 6.1: green. FM1: green. G-OPGOLDEN: red, and its log equals the
  log of HEAD line for line. `rs_cam_core --lib`: 2951 passed, the same 8
  red as at HEAD. `rs_cam_viz --lib` (716 passed), `rs_cam_mcp`, format and
  the full lint: green.
- Bytes for each cell of a dexel grid: 29 to 17.
