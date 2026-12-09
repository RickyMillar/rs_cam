# T and R3: design (2026-12-10)

Status: design only. No source file changed. No cargo command ran. Base:
HEAD `4e6704f52` (A is `d4ded85ef`). The working tree holds an uncommitted
P2 (`compute/plan_carve.rs` is untracked; `compute/simulate.rs`,
`compute/sim_prefix.rs` and other files are modified). This design does
not depend on P2. Section 1.4 states where P2 changes the gain of T.

Marks: [C] read in the code (paths relative to `crates/rs_cam_core/src/`
unless a crate is named), [M] measured in a file of this campaign or under
`~/.cache/rs_cam_simperf/`, [I] inferred. A number from the check script
of appendix A is [I]: it is arithmetic on a copy of the table rule, not a
run of the product. The script output in appendix A is the real output of
the script as printed there (run single-threaded, `nice -n 19`).

Operator approval (2026-12-10, `STATUS.md`): T and R3 are approved "as
long as it is architected well". The approval names the known effects:
for T, metric volume sums change in the last bits; for R3, the stock
changes below a micron. Section 3.4 shows that the R3 claim holds for the
tapered ball only. The ball (at the rim of its footprint), the bull nose
and the V-bit fail it.

Agents implement and never commit. "The lead commits by path" below means
the lead session reviews the paths and commits them.

---------------------------------------------------------------------------

## 0. Summary of the decisions

| Item | Decision | Reason in numbers |
|---|---|---|
| T | Smaller variant: one constant, `BAND_ROWS` 8 to 4 (try 2), and the free `band_rows` argument of `begin_toolpath` goes. No 2D tiles. Change the constant only after a step-0 profile, and keep it only by the 3 % keep rule. | Best case about 3.7 s of `simulate_s` 21.46 s [I]; realistic 0.5 to 1.5 s [I]. The review's 1.7x was measured before K0, K1 and A, and no profile after K1 exists. 2D tiles need `unsafe` or a second storage partition. |
| R3 | Do not do it on this evidence. If the step-0 profile gives the search 4 % or more of the simulation CPU: do the smaller variant (tapered ball only), and expect a patch file plus an operator ruling. | Gain 0.7 to 2.6 s [I], near the 3 % bar. The stock change is at most 0.15 um on the two benchmark tapered balls [I, bound 3.4]. But the axial depth moves with the stock, feed modulation reads it, and the F words are integers: the benchmark G-code very probably moves (3.7). The ball reaches 6.4 um at the rim; the V-bit reaches 39 um. |

Step 2 of the T edit list (one partition, bit-equal) is worth doing in any
case.

---------------------------------------------------------------------------

## 1. The measured state after K0, K2, K1 and A

### 1.1 What was measured

- No CPU profile exists after K1. The only `perf.data` of the campaign is
  `~/.cache/rs_cam_simperf/run_prof_01/perf.data`, taken at `e2089b491`
  before K0 [M: `find ~/.cache/rs_cam_simperf -name 'perf*'`].
  `K1_REPORT.md` gives timings, not a symbol profile [M: its section 8].
- Timings after A (`~/.cache/rs_cam_simperf/a2/run_01/`) [M]:
  - `simulate_s` 21.46, `generate_s` 41.97.
  - Plan simulations: 0.72 s (up to Face), 4.49 s (up to Rough), 6.58 s (up
    to tier 0); closing simulation 9.66 s.
  - Wall 1:10.37, user 447.75 s, 650 % CPU.
  - S5 memo: 4 lookups, 1 hit, 1 entry reused.
- The review profile (before K0) [M, `REVIEW.md` section 1]: the search was
  20.5 % and `SegmentSurface::at` 6.9 % of the job CPU; 6 to 7 cores worked
  in the metric walk of the rough, 11 to 13 in the metric walk of the
  finish tiers.
- K2 alone gave 1.4 s of `simulate_s` (49.1 to 47.7), on the two finish
  tiers [M, `K2_REPORT.md`].
- K1 gave 15.4 s of `simulate_s` (47.7 to 32.3) [M, `K1_REPORT.md` 8].

### 1.2 What the timings let me infer

- The rough is the only toolpath with a narrow parallel width (F7). Its
  whole simulation (walk, checkpoint, mesh, deviations) costs at most 4.49 s
  (plan 2, if the one memo hit is plan 2 reusing Face) or 3.77 s (4.49 -
  0.72, if plan 2 replays Face) [I]. This design uses 4.49 s as the upper
  bound.
- The search now runs only for non-flat tools (K0), only for cells that the
  stamp can cut (K1), and in one replay only (A). The finish tiers of the
  benchmark use tapered balls: D4 2.9 deg and D2 5.7 deg, shaft 6 mm
  (`planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`) [C].
- The search time that is left, from the K2 point: if K2 made the search
  `f` times faster, the finish search before K2 was `1.4 / (1 - 1/f)` s
  over two replays. `f` = 1.5 gives 4.2 s before K2 and 2.8 s after; `f` =
  1.2 gives 8.4 s and 7.0 s. A halves it (one replay). K1 removes a further
  unknown part. So the search after A is at most 1.4 to 3.5 s [I].

### 1.3 The shares that the two items attack

| Item | Share | Upper bound now [I] |
|---|---|---|
| T | the metric walk of the rough, where fewer than 12 cores work | 4.49 s per simulation of the rough; 2 or 3 such simulations |
| R3 | `lowest_surface_dist_sq` on the tapered-ball tables | 1.4 to 3.5 s |

### 1.4 The effect of P2 on T

The P2 carve (`compute/plan_carve.rs`, untracked) calls
`simulate_toolpath_with_lut_metrics_rapid_checked`, the metric route, for
the new toolpaths only [C: `plan_carve.rs:589`]. With P2 committed, the
rough walk runs once in a carve and once in the closing simulation.
Without P2 it runs in plan 2, in plan 3 when the memo misses, and in the
closing simulation.

### 1.5 Step 0 for both items: one profile at HEAD

Run once, on a quiet machine, with no other job, before any edit. Use the
6.2 build and the 6.2 run command of `HANDOVER.md`, with `perf record -F
199 -g -o "$O/perf.data" --` in front of the binary.

1. The symbol table: `perf report -i "$O/perf.data" --no-children --sort
   symbol | head -40`.
2. The active cores of each simulation step: `perf script -F tid,time`
   binned per 100 ms, cut by the times of the `plan simulation finished`
   and `closing simulation finished` log lines. Write the mean active cores
   and the duration of the metric walk of each toolpath.
3. Write the numbers of 1.3 as [M] in `T_REPORT.md` and `R3_REPORT.md`.

Stop values, derived from the keep bar (3 % of 21.46 s = 0.64 s; the
design asks for twice the bar, 1.3 s, because the ideal gain is an upper
bound):

- T: with `t` the walk time of the rough per simulation, `c` its mean
  active cores, and 2 simulations of the rough, the ideal gain is
  `2 t (1 - c/12)`. Do T only if `2 t (1 - c/12) >= 1.3 s`. Examples:
  `t` = 4.49 s needs `c <= 10.2`; `t` = 2.0 s needs `c <= 8.1`; `t` under
  0.65 s never passes.
- R3: R3 removes about 70 to 85 % of the search time [I: 12 dependent
  table probes against one division and some multiplications]. Do R3 only
  if `lowest_surface_dist_sq` (with its inlined share of
  `SegmentSurface::at`) is 4 % or more of the simulation CPU.

---------------------------------------------------------------------------

## 2. Item T: more bands per tool footprint

### 2.1 Facts

- [C] `stock/dexel.rs:672` `BAND_ROWS: usize = 8`. Its doc: a constant, not
  a function of the thread count, because the band boundaries fix the
  reassociation of the volume sums. W2.2 made it the ONE row partition:
  stamp bands, level pools, overflow pools.
- [C] `stock/dexel.rs:677` `band_cells(cols) = max(BAND_ROWS * cols, 1)`;
  `stock/dexel.rs:686` `band_of(idx, cols) = idx / band_cells(cols)`;
  `stock/dexel.rs:1464` `pool_count(cells, cols) =
  cells.div_ceil(band_cells(cols))`. The two constructors of the overflow
  pools (`stock/dexel.rs:926`, `:1519`) use `pool_count`.
- [C] `stock/dexel.rs:948` `begin_toolpath(from_high, band_rows)` makes
  `rows.div_ceil(band_rows)` level pools (`:956`). Each caller passes
  `BAND_ROWS` (`dexel_stock/simulation.rs:167`, `:550`;
  `dexel_stock/swept_surface_skip_tests.rs:272`, `:273`). This is a free
  second copy of the partition (W2.2 open point 2).
- [C] `stock/dexel.rs:1831` `RayStoreMut::bands` and `par_bands`: the cells
  `chunks_mut(band_cells(cols))` zipped with `pools.iter_mut()`, with
  `debug_assert_eq!(cells.len().div_ceil(chunk), pools.len())`.
- [C] `dexel_stock/band.rs:207` `DexelGrid::par_bands`: rays,
  `conservative_top` and `machined` are chunked with the same `chunk`.
  `band_records` (`band.rs:261`) chunks `toolpath_cells` with `chunk` and
  zips the level pools (a missing pool becomes `None`).
- [C] `dexel_stock/stamping.rs:1163` `cut_parts` (the whole-grid target)
  finds the level pool with `band_of(idx, cols)`.
- [C] `dexel_stock/band_batch.rs:335` and `dexel_stock/swept.rs` `run_batch`
  (`swept.rs:1066`) dispatch `par_bands(row_lo, row_hi)` over the union row
  span of the batch; each band runs its jobs in job order. The reduce merges
  the band partials of each job in ascending band order
  (`band_batch.rs:357`; the swept reduce after `swept.rs:1160`).
- [C] A swept chunk is formed before it reaches the batch and does not
  depend on the band size or on the batch:
  - the extend rule (`dexel_stock/simulation.rs:1656` to `1663`) reads the
    chunk kind, the contiguity of the bins and the samples, and
    `SweptDispatch::chunk_may_grow` (`swept.rs`), which reads `job.bins`,
    `SWEPT_MAX_BINS_PER_JOB`, the kind, `lateral_chunking` and
    `chunk_fits(job, radius, cs)` (`swept.rs:179`): geometry only;
  - `flush_swept_job` (`simulation.rs:1722` to `1739`) pushes the WHOLE
    chunk, then asks `batch_is_due`. A batch close never cuts an open
    chunk.
  So a batch that closes sooner changes only the batch boundaries. The
  batch boundaries decide the refresh of the S2 mip, which is a speed dial
  and never a result (`band_batch.rs:37` to `45`: "A staler mip fires the
  whole-stamp early-out LESS often, never wrongly"; the S2 nets hold it).
- [C] `dexel_stock/stamping.rs:2067` `StampPartial::merge`: the
  order-sensitive fields are `pre_volume`, `post_volume`,
  `removed_volume` (`f64`) and `removed_by_slot` (`SlotTally`, an `f32`
  added volume per slot, `stock/material_slot.rs:221`). The others are max,
  min, `|`, `&` or saturating integer sums: order-free.
- [C] `dexel_stock/stamping.rs:1610` `PlaybackPartial`: `bbox_cells: u64`
  and `stamp_skipped`: order-free.
- [C] `StampPartial::removed_volume_mm3` is `(pre_volume -
  post_volume).max(0.0)`. Readers with a threshold on a removed volume
  (`rg 'removed[a-z_]*(_mm3)?\s*(>|<|>=|<=)'` over `src/`, tests
  excluded): `stamping.rs:2195` (`removed_volume > 1e-9`, degenerate
  branch), `stock/simulation_cut.rs:341` and
  `dexel_stock/sample_coalesce.rs:244` (`removed_volume_est_mm3 > 0.0`),
  `compute/simulate.rs:3712` (`total_removed_volume_est_mm3 > 0.0`).
  `removed_here > 1e-6` (`swept.rs:858`, `stamping.rs:2670`) is per cell,
  not a sum. A reader that compares a removed volume through another
  name is possible; the identity gate (2.6) catches it.
- [C] `swept.rs:879` `MAX_PARTIALS_PER_BATCH = 262_144`; a chunk costs
  `bands touched x bins` partials (`SweptDispatch::push`).
  `whole_path.rs:225` and `playback.rs:195` have the same cap.
- [C] `band.rs:118`: coarser rayon tasks (`with_min_len`, 4 bands per task)
  were slower at every thread count. No file measures a finer band.
- [C] `tests/perf_golden_sim_metrics.rs:159`: a float accumulated over
  many samples compares with `LOOSE_REL` (1e-3), a single expression with
  `TIGHT_REL` (1e-9); counts compare exactly.
- [C] `planning/sim_perf_2026-12-09/tools/compare_runs.py` compares the
  cut trace by SHA-256 only.
- [M] Before K0, 6 to 7 cores worked in the metric walk of the rough and
  11 to 13 in the finish tiers.
- [I] A D6 footprint at 0.1 mm spans `2 (R + 2 cs) / cs` = 64 rows
  (`stamp_row_span`, `band.rs:301`): 8 or 9 bands at 8 rows, 16 or 17 at 4,
  32 or 33 at 2. The machine has 12 cores and 24 threads.

### 2.2 Options, and the decision

1. **2D tiles (a column split inside a band).** Rejected. The rays are
   row-major, so a column tile is not a contiguous slice. Safe Rust cannot
   give two workers disjoint `&mut` views of one band without a per-row
   split (`unsafe_code` is denied), and each tile then needs its own
   overflow pool and level pool: a second storage partition beside the row
   partition. That breaks "one partition" (W2.2).
2. **Sub-bands inside a band (a second level).** Rejected. Two workers in
   one band share one overflow pool and one level pool, and a cut of either
   can grow, shrink or compact the pool. The borrow checker refuses it.
3. **A different parallel schedule (stamp two batches with disjoint row
   spans at one time).** Not now. It keeps the partition but needs a check
   of row spans across batches. Consider it only if the step-0 profile
   shows the serial phases of a batch, not the band width, as the limit.
4. **A smaller `BAND_ROWS` (chosen).** The partition stays one partition.
   The change is one constant, the removal of one free argument, and the
   docs that cite the value.

### 2.3 The design

Owner of the partition: `stock/dexel.rs` (`BAND_ROWS`, `band_cells`,
`band_of`, `pool_count`). Nothing else computes a band from a row count.

1. `stock/dexel.rs`: `BAND_ROWS` takes the value that step 4 of 2.7
   selects (4 or 2). Rewrite its doc paragraph "8 rows keeps ...": the
   footprint arithmetic for the new value, the worst-case pool slack (2.10),
   and a citation of `T_REPORT.md`.
2. `stock/dexel.rs` `begin_toolpath(&mut self, from_high: bool)`: remove
   `band_rows`. Make the level pools with `pool_count(self.rays.len(),
   self.cols)`, the function of the overflow pools. Update the four
   callers. Then the overflow pools, the level pools and the stamp bands
   have one source.
3. `dexel_stock/band.rs` `band_records`: add `debug_assert_eq!(pools.len(),
   cells.len().div_ceil(chunk))` when `cells` is not empty. With step 2 it
   holds by construction; the assertion turns a future second partition
   into a test failure.
4. Do not change `MAX_PARTIALS_PER_BATCH` or the other caps. They are
   memory bounds (doc at `whole_path.rs:200`;
   `partial_memory_bound_holds_at_the_documented_size`,
   `playback_batch_memory_bound_holds_at_the_documented_size`). A batch can
   close sooner, because a chunk touches more bands; 2.1 shows that this
   changes no result. Record `StampDispatchStats::batches` before and after
   (2.7 step 4); stop rule in 2.8.
5. Docs that cite the value (no logic):
   - `stock/dexel.rs`, the `BAND_ROWS` doc;
   - `dexel_stock/band.rs:133` ("63 bands versus 9");
   - `dexel_stock/swept.rs:895` ("`2 · BAND_ROWS = 16` rows");
   - the comment of the test at `stock/dexel.rs:2824` ("two full bands of
     BAND_ROWS rows and one short band"; with 4 rows, 19 rows are four full
     bands and one short band);
   - `stock/dexel_storage_tests.rs:535`: check that each row count named
     "not a multiple of BAND_ROWS" is still not a multiple of the new value
     (24 is a multiple of 8, 4 and 2);
   - `dexel_stock/CLAUDE.md` and `stock/CLAUDE.md` name the partition, not
     the value: no change.

No new type and no new function. The kernels do not change.

### 2.4 Proof: two workers never write one cell, one overflow pool or one level pool

1. The memory side: the compiler proves it. `par_bands` builds each
   `GridBand` from disjoint `&mut` chunks: `par_chunks_mut(chunk)` of the
   ray cells, `conservative_top` and `machined`; `chunks_mut(chunk)` of
   `toolpath_cells`; `iter_mut()` of the overflow pools and the level
   pools. The crate has no `unsafe`. So no two bands hold a mutable path to
   one cell or one pool, for any value of `BAND_ROWS`.
2. The index side (a band writes only its own rows):
   - `GridBand::local(row, col) = (row - row_offset) * cols + col`
     (`band.rs:76`), `row_offset = i * BAND_ROWS` (`band.rs:242`); the
     kernels clamp their rows to `[row_offset, last_row()]`. An index past
     the slice of the band panics (`indexing_slicing` expectations); it
     cannot write a neighbour.
   - The ray writer of a band (`RayBandMut::get_mut`, `stock/dexel.rs`)
     takes the pool of that band, so a ray never reaches a pool of another
     band.
3. The pairing side (pool `i` belongs to chunk `i`): the overflow pools
   come from `pool_count`, the level pools also after step 2, and
   `RayStoreMut::bands` asserts the overflow count; step 3 adds the level
   count. Before step 2, a caller could pass another `band_rows` and pair
   pool `i` with the wrong chunk: no race, but a wrong slot table. Step 2
   removes that path.
4. The order of the stamps on one cell does not change: a cell is in one
   band, and the band runs its bucket in job order. The chunks do not
   change (2.1). So the stock is the same for any `BAND_ROWS` [I from the
   code; the bit nets check it, 2.6].

### 2.5 Which sums change order; independence of the schedule

- Change of order: for each stamp (each bin of a swept chunk),
  `pre_volume`, `post_volume`, `removed_volume` and the `SlotTally` added
  volume are sums of band partials. More bands give more partial sums, so
  the association changes. Inside a band the row-major cell order does not
  change.
- Independence of the thread count: the band boundaries are a function of
  `grid.rows` and `BAND_ROWS` only, and the merge runs serially in
  ascending band order after the parallel phase. That is a deterministic
  reduction now; T keeps it. Sentries:
  `band_granularity_is_a_constant_not_a_thread_count`
  (`dexel_stock/band.rs:457`),
  `band_stamping_is_bit_identical_across_thread_counts` and
  `whole_path_dispatch_is_bit_identical_across_thread_counts`
  (`tests/band_stamping_determinism_s3.rs:212`, `:336`).
- Independence of the schedule (serial or parallel bands, per-stamp or
  batch path): all use `band_span` and merge in ascending band order
  (`band.rs:146`, the doc of `serial_bands`; `band_batch.rs:19`). T does not
  touch that.
- A stamp that removes nothing stays exactly `0.0` for any band count. In
  each band, a cut that writes nothing gives `post_len == pre_len` bit for
  bit, and the cut branch adds the same expressions to `pre` and `post`
  (K1 O4). So each band gives `pre_b == post_b` bit for bit, and two sums of
  equal addends in equal order are equal: `pre - post = +0.0`. So the
  readers with `> 0.0` (2.1) and the degenerate `> 1e-9` do not flip for a
  stamp that removes nothing.
- Size of the change, estimate [I]: a reassociated sum of `m` band partials
  moves by about `m u S` (`u = 2^-53`, `S` the sum of the absolute
  addends). The published value is `pre - post`, so its change is about
  `m u pre_volume`, independent of the removal (not one ulp of the
  removal). Example: 4 000 cells, 20 mm columns, 0.01 mm^2 cells:
  `pre_volume` = 800 mm^3, so `16 x 1.1e-16 x 800 = 1.4e-12 mm^3` per
  stamp.
- Worst-case bound, for the gate [I, standard first-order bound of a sum in
  any order]: a volume value of one stamp is a sum of at most `n` cell
  addends (`n` = cells of the grid), each at most its column volume, so the
  sum of the absolute addends is at most `V` (the stock volume of the grid).
  Any two orders differ by at most `2 (n - 1) u V`, and `pre - post`
  doubles it: `T_abs = 4 n u V` per stamp value.
- Feed modulation reads the axial depth (`engaged_top`, `engaged_low`: max
  and min) and the engagement (`perp_min`, `perp_max`)
  [C: `dressup/feed_modulation.rs:528` to `564`; `StampPartial::finish`].
  Both are order-free, so the feeds and the G-code do not change [I; the
  gate checks it].

### 2.6 Pins, goldens and the identity gate

Must not move (run each; a move is a stop):

- The 6.1 bit nets (stock bits).
- `--lib -- surface_skip_tests` (K1 sentry): it compares on and off runs
  with the same partition.
- `band_stamping_determinism_s3`, `playback_band_dispatch_s6`,
  `swept_stamping_s1`. Their band-count checks are lower bounds
  (`stats.bands > 1`, `>= 4`) [C: `rg` over `tests/`]; a smaller band
  raises the count.
- `a_grid_with_too_few_bands_declines_banded_playback` (`playback.rs:358`)
  and its twin (`whole_path.rs:429`): the tiny grid has 2 rows, so 1 band
  at 4 rows and 1 band at 2 rows; both stay under 4.
- G-OPGOLDEN and FM1: the same red set as at HEAD (6.1).
- `perf_golden_sim_metrics`: green with no bless (`LOOSE_REL` on sums;
  counts exact and unchanged).
- The benchmark G-code: byte for byte.

Can move:

- `a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`
  (`tests/..._g_simscan.rs:351`) sums `high_water()` over the level pools.
  More pools give a sum of more peaks. If `high_water * 7 <= cut_cells`
  fails: record the numbers; change the bound only with a derivation in the
  test (the peak of a pool is at most the partly cut cells of its band), not
  by trial.
- The `slot` field of a `ToolpathCell` (an index into the pool of its
  band): other numbers, the same levels. No test compares slots across two
  partitions.
- The removed volumes of the cut trace, in the last bits. So the 6.2 check
  cannot print `IDENTICAL`.

The identity gate for T (it replaces 6.2):

1. Make a new baseline at the commit before the value change, and keep its
   full `simulation.json` (not only the hash).
2. Extend `planning/sim_perf_2026-12-09/tools/compare_runs.py` with
   `--volume-abs-tol <T> --keys <k1,k2,..>`. The G-code stays byte for
   byte. In `simulation.json`, `summary.json` and each `tp_*.json`, each
   value compares exactly, except a float under a named key: per sample
   `|a - b| <= T`; for a total over `s` samples `|a - b| <= s T`. Counts
   never take the tolerance.
3. `T = 4 n u V` (2.5). The script computes it from the job: `n` the cells
   of the simulated grid, `V` the stock volume (`n` x cell area x stock
   height, from the stock box). Example only: `n` = 1.21e6 and a stock
   height of 25 mm give `V` = 3.0e5 mm^3 and `T` = 1.6e-4 mm^3 [I].
4. The keys: run the compare once with no key. List each key that
   differs. Each must be a removed volume or a value computed from one
   (trace each key to its writer with `rg`). A differing key that is not
   such a value: stop (2.8).
5. Pass: G-code identical, the other values identical, the named keys
   within the bound. Also write the observed largest `|a - b|` per key in
   `T_REPORT.md`. The estimate of 2.5 is about 1e-12 mm^3; an observed value
   over 1e-9 mm^3 is a finding to explain before the lead commits.

### 2.7 Edit list for T (in order, a gate after each step)

| Step | Edit | Gate |
|---|---|---|
| 0 | Step-0 profile (1.5). | The T stop value of 1.5. If it fails, do step 1 and 2 only. |
| 1 | Sentry first (2.9): the new tests, on the code of HEAD. | Green on HEAD; each injection of 2.9 red. |
| 2 | `begin_toolpath` loses `band_rows`; level pools from `pool_count`; the `band_records` assertion. `BAND_ROWS` stays 8. | 6.1 nets, K1 sentry, core `--lib` (the same 8 red), clippy, fmt. The 6.2 check prints `IDENTICAL` (no sum moves yet). The lead commits by path. |
| 3 | The tolerance mode of `compare_runs.py`; a new baseline with the full trace. | The script compares the baseline with itself: exit 0. A copy with one volume changed by `T / 2`: exit 0; by `2 T`: exit 1. |
| 4 | Two builds, one at a time: `BAND_ROWS` = 4, then 2. For each: the paired timing (6.3) and `StampDispatchStats` (`batches`, `max_partials_in_a_batch`) of the rough. | Keep rule: 3 % or more on `simulate_s`. Choose the value with the lower `simulate_s`; at a tie under the noise of the two runs, choose the larger value. |
| 5 | The chosen value; the docs of 2.3 step 5. | All of 2.6 and the identity gate. Write `T_REPORT.md`. The lead commits by path. |

### 2.8 Stop rules for T

- The step-0 profile fails the stop value of 1.5: do steps 1 and 2 only.
  Record the numbers.
- A bit net is red at step 2 or 5: the partition is not one partition.
  Stop, and find the second copy (`rg 'BAND_ROWS|band_cells|band_of'`, and
  each `div_ceil` on a row count).
- The G-code moves, or a key outside the removed volumes moves (2.6 step
  4): a reader of a reassociated sum is not known. Stop, find it, report.
  The lead does not commit.
- `batches` of the rough grows more than 2 times and `simulate_s` does not
  fall by 3 %: keep 8. Report.
- Neither 4 nor 2 gives 3 %: revert steps 4 and 5, keep step 2 (it is
  bit-equal and removes a second copy of the partition), report.

### 2.9 Proof obligations and sentries for T

| Obligation | Sentry | Injection that must go red |
|---|---|---|
| One partition: the level pools, the overflow pools and the stamp bands have the same count and boundaries. | New lib test in the `stock/dexel.rs` tests: row counts 1, 2, 3, `BAND_ROWS`, `BAND_ROWS + 1`, 19, 64, and `cols` 1 and 7; after `begin_toolpath`, `toolpath_pools.len() == overflow.len() == rows.div_ceil(BAND_ROWS)`, and the rows of each `serial_bands(0, rows - 1)` band equal its chunk rows. | (a) In `begin_toolpath` use `rows.div_ceil(BAND_ROWS * 2)`: red. |
| The result does not depend on the thread count or on the schedule. | Existing: the two thread-count tests of `band_stamping_determinism_s3` (volumes by bits). | (b) In `SweptDispatch::run_batch` merge the bands of each odd job in descending order: red only if a test compares batch and per-stamp volumes by bits. If it stays green, add a test that compares the batch path and the per-stamp path (`StampDispatch` variants) by bits on a fixture of 8 or more bands, and run (b) again. |
| A stamp that removes nothing gives exactly `0.0`, on a grid of many bands. | New lib test in the `dexel_stock/swept.rs` tests: a chunk over ground that is already at or under the surface, on a grid of 8 or more bands; assert `removed_volume_mm3().to_bits() == 0.0f64.to_bits()` and `pre_volume.to_bits() == post_volume.to_bits()`. | (c) In the cut branch add `1e-300` to `post_volume` for each cell: red. |
| The stock bits do not depend on the band size. | The 6.1 nets at steps 2 and 5, and the G-code part of the gate. No in-binary test: the value is a constant. | (d) In a step-4 build, set `BAND_ROWS` = 3 and let `band_of` divide by `8 * cols`: `--lib -- storage_tests` and the nets go red (a pool pairs with the wrong chunk). |

### 2.10 The pool slack

`compact_if_due` (`stock/dexel.rs:1442`) allows a slack of one band row of
segments per band, so the worst-case slack per cell is `12 / BAND_ROWS`
bytes: 1.5 B now, 3 B at 4 rows, 6 B at 2 rows. The budget estimate (17 B
per dexel cell after W2.2: `RayCell` 12, `conservative_top` 4, `machined`
1) does not count the pools. Write the worst case in the `BAND_ROWS` doc.

---------------------------------------------------------------------------

## 3. Item R3: a closed-form surface rule per tool shape

### 3.1 Facts

- [C] `stock/radial_profile.rs:262` `lowest_surface_dist_sq(p_sq, k_sq,
  q_lo)`: guards (`nonneg_total`, `q_lo` in `[p_sq, radius_sq]`, `n > 0`);
  K0 (`all_bins_flat && k_sq > 0.0` returns `radius_sq`); a binary search
  over the 4096 bins for the first bin with `4 b^2 (q1 - p_sq) >= k_sq` (K2:
  `slope_terms`); the stationary point `p_sq + k_sq / (4 b^2)` clamped to
  that bin, or `radius_sq` when no bin holds.
- [C] Its only production caller is `SegmentSurface::at`
  (`dexel_stock/stamping.rs:763`), with `q_lo = p_sq.max(core_sq)`. After
  the search, `at` evaluates the TABLE at `d_sq`
  (`lut_h_with_edge_fallback`, `stamping.rs:773`), computes `z = sd + (x *
  inv_len) * seg_dd` and returns `min(z + h_low, old)` (from high). A level
  segment returns `old` before the search (`stamping.rs:751`).
- [C] Each simulation table comes from `RadialProfileLUT::from_cutter`
  (`radial_profile.rs:55`), through `tool::body::cut_table` or
  `envelope_table` (`tool/body.rs:460`, `:473`), from a `&dyn
  MillingCutter`. The table does not know its shape. The planner stamps and
  the P2 carve reach the same kernels.
- [C] `MillingCutter` (`tool/mod.rs`) has no shape accessor except
  `geometry_hint()`, a feeds type. The V-bit hint carries `tip_diameter`,
  which `VBitEndmill::height_at_radius` (`tool/vbit.rs:127`) ignores. The
  hint does not describe the table.
- [C] `impl MillingCutter for ToolDefinition` (`tool/mod.rs:873`)
  delegates each method explicitly; a trait default would give production
  the default. `tests/tool_scale_semantics_pr2.rs:184`
  (`DirectlyOverridingCutter`) also implements the trait: it reports
  `radius()` 7.0 over a 6 mm ball profile, on purpose.
- [C] The profiles (`height_at_radius`; `r` the distance from the axis):
  - flat (`tool/flat.rs:67`): `0` for `r <= R`;
  - ball (`tool/ball.rs:81`): `R - sqrt(R^2 - r^2)`;
  - bull nose (`tool/bullnose.rs:119`): `0` for `r <= r1`, else
    `r2 - sqrt(r2^2 - (r - r1)^2)` (`r2` the corner radius, `r1 = R - r2`);
  - V-bit (`tool/vbit.rs:127`): `r / tan_half_angle`;
  - tapered ball (`tool/tapered_ball.rs:174`): `rb - sqrt(rb^2 - r^2)` for
    `r <= rc = rb cos(alpha)`, else `r / tan(alpha) + cone_offset`, with
    `cone_offset = rb (1 - sin alpha) - rc / tan alpha`
    (`tapered_ball.rs` `r_contact`, `h_contact`, `cone_offset`); the table
    radius is the shaft radius (`diameter()` = `shaft_diameter`).
- [C] The K1 floor (`SurfaceSkipFloor`, `stamping.rs:806`) rests on two
  facts of `at`: each candidate `x` is on the segment (clamp to `[0,
  len]`), and `at` evaluates the table `H` there. Its margin uses
  `max_bin_slope` and the rounding of `d_sq` from `x`.
- [C] The K0 sentry (`radial_profile.rs:524`) and the K2 sentry
  (`radial_profile.rs:675`) compare production with
  `reference_lowest_surface_dist_sq` (`radial_profile.rs:405`, test-only)
  by bits, on ball, bull nose, V-bit and tapered-ball tables.
- [C] G-code feeds are written as integers on the benchmark (`F2200`,
  `F2540`; 2 591 distinct F values in `a2/run_01/job.nc`) [M]. Feed
  modulation reads `mean_axial_mm`, the mean of `axial_doc_mm` of the
  cutting samples of a move (`dressup/feed_modulation.rs:552` to `564`).
  `axial_doc_mm` is `engaged_top - engaged_low`, and `engaged_low` is the
  lowest cutter surface over a cut cell (`StampPartial`,
  `stamping.rs:1990`).

### 3.2 The scope: R3 replaces the minimiser `q` only

`at` keeps everything after the search: `u`, `x`, the clamp, `d_sq`, the
TABLE height `h_low`, `z`, and `min(s, old)`. R3 changes only the value of
`q`, for the shapes that have a closed form.

Reasons:

1. The K1 proof and margin stand: the candidate is still on the segment,
   and the surface is still `z(x) + H(d(x))` of the same table.
2. A level segment keeps its bits (it returns before the search).
3. For a convex-in-`q` table the direction of the change is known (3.4).
4. The full analytic variant (closed-form `q` AND analytic height) is
   rejected. For a convex profile the analytic `h` is under the table `H`
   by the chord error, so the surface could go under `tip_lo + h_center`
   and break the K1 floor. It is also a second height rule beside the
   table, which `old`, `h_center` and the air skip still read.

### 3.3 The closed form per shape

Notation: the cell is at perpendicular distance `p` from the segment line
(`p_sq = p^2`); the tip goes deeper by `k` per mm of planar travel (`k_sq =
k^2`); `u` is the planar distance ahead of the foot of the perpendicular;
the axis is then at `d = sqrt(p^2 + u^2)` from the cell, and `q = d^2`. The
surface over the cell, relative to the tip at the foot, is `F(u) = -k u +
h(d)`. The stationary point solves `F'(u) = -k + h'(d) u / d = 0`. With
`H(q) = h(sqrt q)`, `h'(d) u / d = 2 u H'(q)`, so the condition is `4 H'(q)^2
(q - p^2) = k^2`: the condition of the search (doc of
`lowest_surface_dist_sq`).

For `h` convex and non-decreasing in `d`, `h(sqrt(p^2 + u^2))` is convex in
`u` (a convex non-decreasing function of the convex `sqrt(p^2 + u^2)`), so
`F` is convex, and the minimum on `q` in `[q_lo, R^2]` is the stationary
point clamped to that interval. All five shapes are convex and
non-decreasing in `d`.

1. **Flat** (`h = 0`): `F'(u) = -k < 0` for `k > 0`: no stationary point;
   `q = R^2`. That is the K0 rule. K0 derives it from the table, so it also
   covers a flat table of any cutter. R3 adds no flat variant: K0 stays the
   one owner.

2. **Ball** (`h'(d) = d / sqrt(R^2 - d^2)`): `u / sqrt(R^2 - d^2) = k`, so
   `u^2 = k^2 (R^2 - p^2 - u^2)`, so `u^2 = k^2 (R^2 - p^2) / (1 + k^2)` and

   `q* = R^2 - (R^2 - p^2) / (1 + k^2)`

   (this form gives `R^2` for `k_sq = +inf` with no NaN). Check: `p = 0`
   gives `d = R sin(theta)` with `tan(theta) = k`, the contact point of a
   sphere on a line of slope `theta`. Decision: the ball keeps the table
   search, because of the rim bins (3.4 item 1).

3. **Bull nose** (`d > r1`, `s = d - r1`, `h'(d) = s / sqrt(r2^2 - s^2)`):
   `s^2 (d^2 - p^2) = k^2 d^2 (r2^2 - s^2)` with `d = r1 + s`: a polynomial
   of degree 4 in `s`, with no factor for general `p`, `r1`, `r2`, `k`. No
   elementary closed form; a root needs the quartic formula or an iteration
   (about 3 to 4 Newton steps, each with a square root and a division:
   near the cost of the 12 probes). Decision: the bull nose keeps the table
   search.

4. **V-bit** (`h = c d`, `c = 1 / tan_half_angle`): `c u / d = k`, so
   `c^2 u^2 = k^2 (p^2 + u^2)`. For `k^2 < c^2`: `q* = c^2 p^2 / (c^2 -
   k^2)`; for `k^2 >= c^2` (a move steeper than the flank): `q = R^2`.
   Decision: the V-bit keeps the table search (3.4 item 3).

5. **Tapered ball** (`rb`, `rc = rb cos(alpha)`, `c = 1 / tan(alpha)`,
   table radius `Rs`). The ball (`d <= rc`) and the cone (slope `c`) meet
   with equal slope: the ball slope at `rc` is `cos(alpha) / sin(alpha) =
   c`. So `G(q) = 4 H'(q)^2 (q - p^2)` is continuous and non-decreasing
   across `rc^2`, and exactly one branch holds:
   - `q_b = rb^2 - (rb^2 - p^2) / (1 + k^2)` (the ball form with `rb`). If
     `q_b <= rc^2`: `q* = q_b`.
   - Else, if `k^2 >= c^2`: `q* = Rs^2`.
   - Else `q* = max(c^2 p^2 / (c^2 - k^2), rc^2)`. The cone root is at or
     above `rc^2` by the monotone `G`; the `max` only guards the rounding.

   Then clamp `q*` to `[q_lo, Rs^2]`. Decision: R3 ships this shape.

Special values. The search reads `holds(i)` false for NaN and for `+inf`,
and true for `k_sq <= 0`, so the closed form must return:

| `k_sq` | Search today | Closed form |
|---|---|---|
| NaN | `radius_sq` | `radius_sq` (explicit `k_sq.is_nan()` test) |
| `+0.0`, `-0.0`, negative | `q_lo` (the first bin holds; the clamp gives `bin_lo = q_lo`) | `q_lo` |
| `+inf` | `radius_sq` | `radius_sq` (the forms above give it) |

The guards before the dispatch (`nonneg_total`, `in_reach`, `n > 0`) stay,
so a NaN `p_sq` or `q_lo` still returns `None`.

The blade ring: `q_lo = max(p_sq, core_sq)`. `F` is convex on `[q_lo,
R^2]`, so the clamp to `q_lo` is the constrained minimum.

### 3.4 The size of the stock change against the table (4096 bins)

`Delta q = R_t^2 / 4096` is the bin width in `q` (`R_t` the table radius).
`F_T(u) = -k u + H(p^2 + u^2)` is the table surface, `u_T` the search
point, `u_A` the closed-form point.

1. **Convex-in-`q` table (ball; the ball part of a tapered ball).** The
   chord of a convex function lies over it, so `H >= h`. In one bin `H` is
   linear in `q`, so `F_T` is a convex quadratic in `u`; at a bin edge the
   slope of `H` rises, so `F_T` stays convex. The search finds the first bin
   where the condition holds and the stationary point there, which is the
   minimum of `F_T`. With `F(u_A) = min F <= F(u_T) <= F_T(u_T)`:

   `0 <= F_T(u_A) - F_T(u_T) <= F_T(u_A) - F(u_A) = H(q_A) - h(q_A) <= eps(q_A)`

   where `eps(q)` is the chord error of the bin of `q`, at most
   `Delta q^2 h_qq / 8` inside a bin. So on a table that is convex over its
   whole radius (the ball) R3 never cuts deeper than today.
   - Ball: `h(q) = R - sqrt(R^2 - q)`, `h_qq = (R^2 - q)^(-3/2) / 4`. In the
     bin `j` bins from the rim (`j >= 1`): `eps <= sqrt(Delta q) / (32
     j^(3/2))`, with `sqrt(Delta q) = R / 64`. In the LAST bin (`w = R^2 -
     q` in `[0, Delta q]`) the chord error is `sqrt(w) - w / sqrt(Delta q)`,
     largest at `w = Delta q / 4`: `R / 256` (11.7 um for D6). `q_A` is in
     the last bin when `R^2 - p^2 < (1 + k^2) Delta q`: a cell within about
     `(1 + k^2)` bins of the rim reaches it at ANY slope. Check A, cells in
     the last 4 bins: 6.4 um (D6), 1.06 um (D1). That fails "below a
     micron". So the ball keeps the search.
   - Tapered ball, ball part: `h_qq` is largest at `q = rc^2`, where
     `rb^2 - rc^2 = rb^2 sin^2(alpha)`: `h_qq = 1 / (4 rb^3 sin^3 alpha)`, so
     `eps <= Delta q^2 / (32 rb^3 sin^3 alpha)`. Benchmark tools (`Rs = 3`,
     `Delta q = 9 / 4096 = 2.197e-3`, `Delta q^2 = 4.83e-6`):
     - D2, 5.7 deg: `rb^3 sin^3 alpha = 0.09932^3 = 9.80e-4`; `eps <=
       1.54e-4 mm` = 0.15 um.
     - D4, 2.9 deg: `rb^3 sin^3 alpha = 8 x 0.05059^3 = 1.036e-3`; `eps <=
       1.46e-4 mm` = 0.15 um.
     - D1, 7 deg (a K1 sentry tool): `0.125 x 0.1219^3 = 2.26e-4`; `eps <=
       6.7e-4 mm` = 0.67 um.
     The rim of a tapered ball is the cone (item 2), so it has no rim
     problem.
2. **Concave-in-`q` table (the V-bit; the cone of a tapered ball).** The
   chord lies under the curve, so `H <= h`, and `F_T` is NOT convex (the
   slope of `H` falls at each bin edge). The search can stop at a point that
   is not the minimum of `F_T`, and R3 can give a lower surface as well as
   a higher one. The bound is two-sided: `|F_T(u_A) - F_T(u_T)| <= max eps`
   over the bins that `u_A` and `u_T` reach. Cone of a tapered ball:
   `|h_qq| = c / (4 q^(3/2))`, largest at `q = rc^2`, so `eps <= c Delta
   q^2 / (32 rc^3)`; D2 5.7 deg (`c = 10.02`, `rc = 0.995`): 1.5e-6 mm.
   A tapered-ball table is convex up to `rc^2` and concave after it, so
   `F_T` is not convex as a whole, and the search can stop away from the
   minimum of `F_T` near the joint. So the tapered-ball bound is two-sided,
   and it is the largest `eps` of the bins reached: the ball-part bound of
   item 1. Check A agrees: R3 is lower than today by at most 0.0079 um (D2),
   0.0003 um (D4) and 0.128 um (D1), each under its ball-part bound.
3. **V-bit.** In bin 0 the table is linear from `0` to `c sqrt(Delta q)`,
   so the chord error is `c (sqrt(q) - q / sqrt(Delta q))`, largest at `q =
   Delta q / 4`: `c sqrt(Delta q) / 4 = c R / 256`. 60 deg, 12.7 mm: 43 um.
   The benchmark V-bit (20 deg included, 5.5 mm; `c = 1 / tan(10 deg) =
   5.67`, `R = 2.75`): 61 um. The closed form puts `q_A` in the first bins
   for cells near the line. Check A: 13.5 um (60 deg) and 38.6 um (20 deg).

Check A results (appendix A; 20 000 random cells and slopes of 0.5 to
85 deg per row; "rim" = cells in the last 4 bins) [I]:

| Table | max `|s_R3 - s_T|`, full | rim | R3 lower than today (full) |
|---|---|---|---|
| ball D6 | 0.187 um | 6.37 um | 0 |
| ball D1 | 0.031 um | 1.06 um | 0 |
| tapered ball D2 5.7 deg, shaft 6 | 0.076 um | 5e-8 um | 479 |
| tapered ball D4 2.9 deg, shaft 6 | 0.067 um | 9e-8 um | 28 |
| tapered ball D1 7 deg, shaft 6 | 0.219 um | 6e-8 um | 680 |
| bull nose D6 r1 (bisection, not shipped) | 0.920 um | 3.68 um | 0 |
| V-bit 60 deg 12.7 (not shipped) | 13.5 um | 2e-8 um | 1 820 |
| V-bit 20 deg 5.5 (not shipped) | 38.6 um | 2e-8 um | 1 019 |

Each tapered-ball value is under its bound of item 1 (0.15, 0.15, 0.67 um).

A finding outside R3: for a concave-in-`q` table the sentence of the doc of
`lowest_surface_dist_sq` "a caller that evaluates the surface there never
reads a surface under the true one" is false. `H <= h`, so the simulated
V-bit (and the cone of a tapered ball, far less) cuts under the true cone
by up to `c R / 256` near the tip axis (43 to 61 um for the V-bits above),
on every route, level moves included. A table uniform in `d` near the tip,
or an analytic cone height, removes it. That is a separate item with its
own ruling.

### 3.5 The design (types, owners, calls)

One owner for each rule:

- The profile `h(d)` of a shape: its `height_at_radius` (unchanged).
- The stationary point of a shape: a method on a new enum in `tool/`,
  derived in its doc from the `height_at_radius` of that shape.
- The choice "closed form or table search", and the special values: the
  table, in `RadialProfileLUT::lowest_surface_dist_sq` (the one entry
  point; its caller `SegmentSurface::at` does not change).

Edits:

1. **New file `tool/swept_min.rs`** (a child of `tool/mod.rs`, `pub use`):

   ```rust
   /// R3: the lowest swept surface of a profile in closed form ...
   #[derive(Clone, Copy, Debug, PartialEq)]
   pub enum SweptSurfaceMin {
       /// `tool/tapered_ball.rs`: the ball of `ball_radius_sq` to
       /// `contact_sq`, then a cone of squared slope `cot_sq`.
       TaperedBall { ball_radius_sq: f64, contact_sq: f64, cot_sq: f64 },
   }

   impl SweptSurfaceMin {
       /// The squared distance of the lowest surface, clamped to
       /// `[q_lo, radius_sq]`. The caller has checked `q_lo` in
       /// `[p_sq, radius_sq]`.
       #[must_use]
       pub fn lowest_dist_sq(self, p_sq: f64, k_sq: f64, q_lo: f64, radius_sq: f64) -> f64;
   }
   ```

   An enum with one variant, so that a later shape (the ball interior, if a
   rim rule is ruled) is one more variant and one more match arm, not a new
   type. The doc of `lowest_dist_sq` holds the derivation of 3.3 item 5, the
   special values and the bound of 3.4. The table radius comes from the
   caller (one source: the table, from `cutter.radius()`).
2. **`tool/mod.rs`**: a REQUIRED trait method (no default):

   ```rust
   /// R3: the closed form of the lowest swept surface of this profile,
   /// or `None` when the table search finds it.
   fn swept_surface_min(&self) -> Option<SweptSurfaceMin>;
   ```

   Required, so that the compiler makes each implementation answer:
   - `tool/tapered_ball.rs`: `Some(TaperedBall { ball_radius_sq: rb * rb,
     contact_sq: rc * rc, cot_sq: 1.0 / (tan_alpha * tan_alpha) })` from
     `ball_radius()`, `r_contact()` and `tan_alpha`, the values that its
     `height_at_radius` reads.
   - `tool/flat.rs`, `tool/ball.rs`, `tool/bullnose.rs`, `tool/vbit.rs`:
     `None`, each with one line of reason (K0; the rim bins; the quartic;
     the table error near the tip).
   - `impl MillingCutter for ToolDefinition`:
     `self.cutter.swept_surface_min()`.
   - `tests/tool_scale_semantics_pr2.rs:184` `DirectlyOverridingCutter`:
     `None`. It must not forward `self.inner.swept_surface_min()` (the inner
     ball gives `None` now, but its `radius()` 7.0 does not match its
     profile). The delegation test of that file needs no new assertion: the
     `ToolDefinition` delegation of the new method is covered by sentry 4 of
     3.10.
3. **`stock/radial_profile.rs`**:
   - New private field `closed_form: Option<SweptSurfaceMin>`, set in
     `from_cutter` from `cutter.swept_surface_min()`. `with_blade_ring`
     keeps it (the ring is handled by `q_lo`).
   - `lowest_surface_dist_sq`: after the guards and after K0, `if let
     Some(cf) = self.closed_form { return Some(cf.lowest_dist_sq(p_sq,
     k_sq, q_lo, self.radius_sq)); }`, then the search as today.
   - `#[cfg(test)] pub(crate) fn without_closed_form(mut self) -> Self`:
     the test-only reference of the kernel sentry (the search of today on
     the same table). No production path keeps the old rule for the
     tapered ball.
   - `pub fn has_closed_form(&self) -> bool`, for the sentries.
   - The doc of `lowest_surface_dist_sq`: name the shape that takes the
     closed form, and correct the "never under the true one" sentence (the
     finding of 3.4).
4. **`tool/CLAUDE.md`** (file map: `swept_min.rs`, the owner of the rule)
   and **`stock/CLAUDE.md`** (one clause on the table: "the search, or the
   closed form of the shape"). `dexel_stock/CLAUDE.md` is full and R3 does
   not touch that folder.

Calls: `SegmentSurface::at` -> `RadialProfileLUT::lowest_surface_dist_sq`
-> (guards, K0) -> `SweptSurfaceMin::lowest_dist_sq` or the search. The
planners and the P2 carve reach it through `cut_table` and the simulation
kernels; nothing else calls it [C: `rg lowest_surface_dist_sq`].

### 3.6 Dead code after R3

- K0 (`all_bins_flat`): live; it is the flat rule.
- K2 (`slope_terms`): live; the ball, the bull nose, the V-bit and every
  `None` shape keep the search.
- K1 (`max_bin_slope`, the floor): live and unchanged.
- The K0 and K2 sentries compare production with the reference by bits; on
  a tapered-ball table the bits now differ by design. Build the two
  tapered-ball tables of those sentries with `without_closed_form()` (the
  search stays production for every other shape), and keep the other
  tables as they are.

### 3.7 Pins, goldens and the identity gate

The stock moves by up to 0.15 um (benchmark tools; 0.67 um for a D1 7 deg
tapered ball), on sloped segments of a tapered ball only.

- The 6.1 bit nets: run all. A test that compares two routes of one rule
  stays green. A test that compares a sloped tapered-ball stamp with a
  stored value can move. Candidates in `tests/` (`rg -l
  'to_bits|PINNED|pinned' tests/*.rs | xargs rg -l
  'simulate_toolpath|TriDexelStock|stamp'` gives 30 files at HEAD; for
  example `a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope.rs`,
  `the_simulation_meets_the_swept_volume_g_simscan.rs`,
  `a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth.rs`,
  `swept_wanaka_ab_s1.rs`, `tier_trial_350.rs`). Run each. For each red,
  record the old value, the new value and the difference in um; re-pin
  only inside the bound of 3.4.
- `perf_golden_sim_metrics`: sums use `LOOSE_REL` (1e-3). Bless only with
  the table of moved fields in the commit message.
- The axial depth moves with the stock: `engaged_low` reads the surface,
  so `axial_doc_mm` moves by up to the stock change. Feed modulation reads
  the mean axial depth of each move, and the F words are integers. A
  relative depth change of 0.15 um / 0.5 mm = 3e-4 at F2000 moves a feed by
  up to about 0.6 mm/min where the depth binds; the integer rounding of
  such a move then flips with a probability of the same order [I]. Over
  2 591 distinct F values in the benchmark G-code, a move of some F words is
  probable. The rest toolpaths read the stock too. So the benchmark G-code,
  G-OPGOLDEN and FM1 probably move.
- The 6.2 check cannot print `IDENTICAL`. Use the compare of 2.6 in a wider
  form: list every differing key and value with the size of the change, and
  the G-code diff (`diff` of the two `.nc` files, count of changed lines,
  largest F change).
- The K1 sentry (`surface_skip_tests`): green; K1's argument does not read
  the value of `q`.

### 3.8 Edit list for R3 (in order, a gate after each step)

| Step | Edit | Gate |
|---|---|---|
| 0 | Step-0 profile (1.5). | The R3 stop value of 1.5. If it fails, stop. |
| 1 | `tool/swept_min.rs` with its unit tests (3.10 rows 1 and 2); the trait method and each implementation; `from_cutter` stores the variant; NO dispatch yet. | No reader yet, so bits equal everywhere. Clippy, fmt, `--lib -- radial_profile`, `--lib -- swept_min`, `--test tool_scale_semantics_pr2`, the `tool/` sentries. Not committed alone (a field with no reader). |
| 2 | The kernel sentry (3.10 row 3) with `without_closed_form()`. With no dispatch, both tables give the same bits: the test asserts `max_diff == 0` at this step. | Green. |
| 3 | The dispatch in `lowest_surface_dist_sq`; the K0 and K2 sentries re-scoped (3.6); the kernel sentry asserts the bound of 3.4 in place of 0; row 4 of 3.10. | `--lib -- radial_profile`, `--lib -- swept_min`, the kernel sentry, the K1 sentry, the 6.1 nets (each red with its difference), core `--lib` (the same 8 red), clippy, fmt. The injections of 3.10. |
| 4 | Benchmark: the paired timing (6.3), the compare of 3.7, G-OPGOLDEN, FM1, `perf_golden_sim_metrics`. | Keep rule: 3 % or more on `simulate_s`. Then 3.9. Write `R3_REPORT.md`. |

### 3.9 Stop rules for R3

- The step-0 profile gives the search under 4 % of the simulation CPU: do
  not do R3.
- A stock difference above the bound of 3.4 in any test: stop; the
  derivation or the code is wrong.
- The kernel sentry finds a cell where R3 differs from today, in either
  direction, by more than the `eps` of the tool (3.4: 0.15 um for the two
  benchmark tools, 0.67 um for D1 7 deg): stop.
- Under 3 % on `simulate_s`: stop. No commit (steps 1 to 3 have no value
  without the gain). Report the numbers.
- The benchmark G-code, a G-OPGOLDEN row or an FM1 row moves (probable,
  3.7): the work becomes `R3.patch` with `R3_REPORT.md` (the moved F words,
  the moved rows, the stock difference). The lead does not commit; the
  operator rules. The approval named a sub-micron stock change, not a
  G-code change.

### 3.10 Proof obligations and sentries for R3

| # | Obligation | Sentry | Injection that must go red |
|---|---|---|---|
| 1 | The closed form is the minimum of the TRUE profile. | New test in `tool/swept_min.rs`: tapered balls D1 7 deg, D2 5.7 deg, D4 2.9 deg (shaft 6) and one with shaft = ball diameter (no cone in reach); `p` on a grid from 0 to `Rs` with the bin edges and `rc`; slopes 0.5 to 89 deg. A test-only golden-section search of `-k u + cutter.height_at_radius(sqrt(p^2 + u^2))` on `u` in `[0, sqrt(Rs^2 - p^2)]` (it reads the shape's own `height_at_radius`). Assert `|F(u_A) - min F| <= 1e-9` mm. | (i) The ball branch with `(1 + k)` in place of `(1 + k_sq)`: red. (ii) Test `q_b <= ball_radius_sq` in place of `contact_sq`: red. |
| 2 | The special values equal the search. | New test: `k_sq` in {NaN, +0.0, -0.0, -1.0, +inf, `f64::MIN_POSITIVE`}, with and without a ring (`with_blade_ring(0.3)`, `q_lo > p_sq`); compare with `reference_lowest_surface_dist_sq` by bits for NaN, zero, negative and inf. | (iii) Remove the `is_nan` branch: red. (iv) Remove the clamp to `q_lo`: red on the ring case. |
| 3 | On the kernels, the stock change against today is inside the bound of 3.4, and the closed form fired. | New lib test in `dexel_stock/` (a sibling of `swept_surface_skip_tests.rs`): the swept chunk kernel and the playback kernel with `lut` and `lut.without_closed_form()` on the passes of the K1 sentry (descents, climbs, a pass beside an earlier pass, rims), for the three tapered balls. Per cell, compare `rays` and `conservative_top`: `max |diff|` at most `eps` of 3.4 for the tool plus one `f32` step of the column top. Assert `has_closed_form()` and a count of changed cells over 0. | (v) Return `q_lo` always: red on the bound. |
| 4 | Production gets the closed form through `ToolDefinition`. | New test: `tool::body::cut_table(&def, LUT_SAMPLES).has_closed_form()` for a tapered-ball `ToolDefinition`, and `false` for flat, ball, bull nose and V-bit `ToolDefinition`s. | (vi) `ToolDefinition::swept_surface_min` returns `None`: red. |
| 5 | The other shapes keep the search bit for bit. | The re-scoped K0 and K2 sentries (ball, bull nose, V-bit, flat, ring tables). | (vii) Give `BallEndmill` a variant that returns the ball form: the K2 sentry goes red on `ball_6`. |

---------------------------------------------------------------------------

## 4. Risks

T:

- Smaller tasks can lose to the rayon dispatch. `band.rs:118` measured
  that coarser tasks lose, and `PARALLEL_MIN_BBOX_CELLS` (`band.rs:348`)
  measured a 28 % loss for small per-stamp dispatch. A finer band repeats
  the per-(band, chunk) setup of `stamp_chunk` (the rule, the K1 floor, the
  box clip, the mip query) once more for each extra band, and more partials
  per chunk close a batch sooner. The gain can be zero or negative; only
  the measurement decides.
- The 6-to-7-core figure is from before K0. K0 cut the per-cell cost of the
  flat rough, so the fixed parts of a batch weigh more now. The band width
  may no longer be the limit.
- The level-pool peak sum of the F5 test can move (2.6).

R3:

- The G-code very probably moves (3.7). That makes R3 a patch file and an
  operator ruling, by the stop rule.
- A required trait method touches each cutter implementation (6 in `src/`,
  1 in `tests/`): a crate-wide signature, small.
- The gain is small and partly unknown: the search after A is at most 1.4
  to 3.5 s [I], and R3 removes it for the tapered ball only. The call of
  `SegmentSurface::at`, its `sqrt` and its second table read stay.

## 5. Recommendation

- **T: do the smaller variant, gated.** Do steps 1 and 2 of 2.7 in any case
  (one partition; bit-equal). Run step 0. Change `BAND_ROWS` only when
  `2 t (1 - c/12) >= 1.3 s` (1.5), and keep it only at 3 % or more on
  `simulate_s`. Plainly: the review's "up to about 1.7x on the metric walk"
  is a pre-K0 figure, and no profile after K1 exists. After K0, K1 and A
  the rough costs at most 4.49 s per simulation; at 6.5 of 12 cores the
  ideal gain is 2.1 s per simulation, about 4 s in two simulations (19 % of
  21.46 s), and at the review's 1.7x about 3.7 s. A realistic gain is 0.5 to
  1.5 s, because the per-cell work fell with K0 and the fixed parts of a
  batch did not. Do not build 2D tiles.
- **R3: do not do it on this evidence.** The expected gain is 0.7 to 2.6 s
  of 21.46 s [I], near the keep bar. Only the tapered ball meets "below a
  micron" (0.15 um bound on the benchmark tools); the ball fails at its rim
  (6.4 um), the bull nose has no closed form, and the V-bit fails by 40 to
  60 times (39 um). And even the tapered-ball variant very probably moves the
  benchmark G-code through the axial depth and the integer F words. If the
  step-0 profile gives the search 4 % or more of the simulation CPU, do the
  tapered-ball variant after T, as two commits with two benchmark pairs,
  and expect `R3.patch` and an operator ruling.
- Larger levers, outside this design: generation is 41.97 s of the 63.6 s
  plan wall [M], and P2 (simulate 30.5 s to 14.9 s plus 5.7 s of carves,
  before A) [M, `STATUS.md`] is larger than T and R3 together.

---------------------------------------------------------------------------

## Appendix A. The check script of section 3.4

Single-threaded, about one minute. It copies the table rule of
`from_cutter`, the K2 search of `lowest_surface_dist_sq` and the surface of
`at` (without the clamp of `x` to the segment), and compares the table
surface at the search point and at the closed-form point. The bull nose
uses a bisection on the true condition (it has no closed form). Run with
`nice -n 19 python3 -I r3_appendix.py`.

```python
import math, random
N = 4096
def table(h, R):
    r2 = R*R; inv = N/r2
    hs = [h(math.sqrt(i/inv)) for i in range(N+1)]
    c = [4.0*((hs[i+1]-hs[i])*inv)*((hs[i+1]-hs[i])*inv) for i in range(N)]
    return hs, c, inv, r2
def H(t, q):
    hs, c, inv, r2 = t
    q = min(q, r2); f = q*inv; i = int(f); fr = f-i
    return hs[N] if i >= N else hs[i] + fr*(hs[i+1]-hs[i])
def search(t, p2, k2):
    hs, c, inv, r2 = t; step = 1.0/inv
    first = min(int(p2*inv), N-1); lo, hi = first, N
    while lo < hi:
        m = (lo+hi)//2
        if c[m]*((m+1)*step - p2) >= k2: hi = m
        else: lo = m+1
    if lo >= N: return r2
    b = (hs[lo+1]-hs[lo])*inv
    blo = max(lo*step, p2); bhi = min((lo+1)*step, r2)
    q = p2 + k2/(4*b*b) if b > 0 else blo
    return min(max(q, blo), bhi)
def F(t, p2, k, q):
    return -k*math.sqrt(max(q-p2, 0.0)) + H(t, q)
def ball(R):
    return (lambda d: R-math.sqrt(max(R*R-d*d,0.0)), R,
            lambda p2, k2: R*R - (R*R-p2)/(1+k2))
def tapered(D, deg, shaft):
    rb = D/2; al = math.radians(deg); ta = math.tan(al)
    rc = rb*math.cos(al); off = rb*(1-math.sin(al)) - rc/ta; Rs = shaft/2; ct = 1/ta
    h = lambda d: rb-math.sqrt(max(rb*rb-min(d,rb)**2,0.0)) if d <= rc else d/ta+off
    def qa(p2, k2):
        qb = rb*rb - (rb*rb-p2)/(1+k2)
        if qb <= rc*rc: return qb
        if k2 >= ct*ct: return Rs*Rs
        return min(max(ct*ct*p2/(ct*ct-k2), rc*rc), Rs*Rs)
    return h, Rs, qa
def vbit(included_deg, D):
    th = math.tan(math.radians(included_deg/2)); c = 1/th; R = D/2
    return (lambda d: d/th, R,
            lambda p2, k2: min(c*c*p2/(c*c-k2), R*R) if k2 < c*c else R*R)
def bullnose(D, rcorner):
    R = D/2; r = rcorner; a = R-r
    def h(d):
        if d <= a: return 0.0
        s = min(d, R)-a; return r-math.sqrt(max(r*r-s*s, 0.0))
    def dh(d):
        if d <= a: return 0.0
        s = min(d, R)-a; return s/math.sqrt(max(r*r-s*s, 1e-300))
    def qa(p2, k2):  # bisection on the true condition (no closed form)
        k = math.sqrt(k2); umax = math.sqrt(max(R*R-p2, 0.0))
        g = lambda u: -k + (dh(math.sqrt(p2+u*u))*u/math.sqrt(p2+u*u) if p2+u*u > 0 else 0.0)
        if g(umax*(1-1e-15)) < 0: return R*R
        lo, hi = 0.0, umax
        for _ in range(80):
            m = (lo+hi)/2
            if g(m) >= 0: hi = m
            else: lo = m
        return p2+hi*hi
    return h, R, qa
def run(name, shape, p2_of, n=20000):
    h, R, qa = shape; t = table(h, R); random.seed(7); worst = 0.0; lower = 0
    for _ in range(n):
        p2 = p2_of(R)
        k = math.tan(math.radians(random.uniform(0.5, 85.0)))
        qT = search(t, p2, k*k); qA = max(qa(p2, k*k), p2)
        d = F(t, p2, k, qA) - F(t, p2, k, qT)
        worst = max(worst, abs(d)); lower += d < -1e-12
    print(f"{name}: max |s_R3 - s_T| = {worst*1e3:.3e} um, R3 lower in {lower} of {n}")
full = lambda R: random.uniform(0, R*R)*random.random()
rim = lambda R: R*R*(1 - 4*random.random()/N)       # the last 4 bins
for name, shape in [("ball_D6", ball(3.0)), ("ball_D1", ball(0.5)),
                    ("tb_D2_5.7_shaft6", tapered(2.0, 5.7, 6.0)),
                    ("tb_D4_2.9_shaft6", tapered(4.0, 2.9, 6.0)),
                    ("tb_D1_7_shaft6", tapered(1.0, 7.0, 6.0)),
                    ("bullnose_D6_r1", bullnose(6.0, 1.0)),
                    ("vbit_60_D12.7", vbit(60.0, 12.7)),
                    ("vbit_20_D5.5", vbit(20.0, 5.5))]:
    run(name + " full", shape, full)
    run(name + " rim", shape, rim)
```

Output (2026-12-10, Python 3, one run):

```
ball_D6 full: max |s_R3 - s_T| = 1.871e-01 um, R3 lower in 0 of 20000
ball_D6 rim: max |s_R3 - s_T| = 6.374e+00 um, R3 lower in 0 of 20000
ball_D1 full: max |s_R3 - s_T| = 3.118e-02 um, R3 lower in 0 of 20000
ball_D1 rim: max |s_R3 - s_T| = 1.062e+00 um, R3 lower in 0 of 20000
tb_D2_5.7_shaft6 full: max |s_R3 - s_T| = 7.567e-02 um, R3 lower in 479 of 20000
tb_D2_5.7_shaft6 rim: max |s_R3 - s_T| = 4.745e-08 um, R3 lower in 0 of 20000
tb_D4_2.9_shaft6 full: max |s_R3 - s_T| = 6.740e-02 um, R3 lower in 28 of 20000
tb_D4_2.9_shaft6 rim: max |s_R3 - s_T| = 9.065e-08 um, R3 lower in 0 of 20000
tb_D1_7_shaft6 full: max |s_R3 - s_T| = 2.192e-01 um, R3 lower in 680 of 20000
tb_D1_7_shaft6 rim: max |s_R3 - s_T| = 6.297e-08 um, R3 lower in 4 of 20000
bullnose_D6_r1 full: max |s_R3 - s_T| = 9.204e-01 um, R3 lower in 0 of 20000
bullnose_D6_r1 rim: max |s_R3 - s_T| = 3.680e+00 um, R3 lower in 0 of 20000
vbit_60_D12.7 full: max |s_R3 - s_T| = 1.352e+01 um, R3 lower in 1820 of 20000
vbit_60_D12.7 rim: max |s_R3 - s_T| = 1.593e-08 um, R3 lower in 0 of 20000
vbit_20_D5.5 full: max |s_R3 - s_T| = 3.862e+01 um, R3 lower in 1019 of 20000
vbit_20_D5.5 rim: max |s_R3 - s_T| = 2.459e-08 um, R3 lower in 0 of 20000
```

"R3 lower" counts cells where the closed form gives a lower table surface
than the search. A variant of the script that also prints the most
negative difference gave, for the tapered balls: -7.884e-03 um (D2),
-3.130e-04 um (D4), -1.282e-01 um (D1). Each is inside the two-sided
ball-part bound of 3.4 (0.15, 0.15, 0.67 um).
