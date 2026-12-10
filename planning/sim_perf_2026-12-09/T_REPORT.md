# Item T report: `BAND_ROWS` 8 → 4 (STOP at the identity gate)

Date: 2026-12-10. HEAD: `350817502`. Agent: rs-cam-implementer. No commit.

**Result: STOP (2.8, "a key outside the removed volumes moves").** The
compare of `full8` with `full4` shows a moved order of
`trace/semantic_summaries`. The reader is found: the sort at
`stock/simulation_cut/analysis.rs:255-262` breaks a tie of
`wasted_runtime_s` with `average_mrr_mm3_s`, a value computed from a removed
volume. A last-bit change of that value swaps 56 entries. So I did NOT do
step 3 (the value change) and NOT injection (d). `BAND_ROWS` stays 8. The
tree holds the sentries, the step 2 remainder and the tolerance mode.

## 1. What I built

- Step 2 remainder (no bit change; commit `fee5b4006` had only the
  argument removal):
  - `stock/dexel.rs` `begin_toolpath`: the level pools come from
    `pool_count(self.rays.len(), self.cols)`, the function of the overflow
    pools. It was `self.rows.div_ceil(BAND_ROWS)`. The two are equal for
    `cols >= 1`.
  - `dexel_stock/band.rs` `band_records`: `debug_assert_eq!(pools.len(),
    cells.len().div_ceil(chunk), "one level pool per band")` in the branch
    with a record.
- Sentry 1 (2.9 row 1): `dexel_stock::band::tests::
  the_level_pools_the_overflow_pools_and_the_stamp_bands_are_one_partition`.
  Rows 1, 2, 3, `BAND_ROWS`, `BAND_ROWS + 1`, 19, 64; cols 1 and 7. After
  `begin_toolpath`: `toolpath_pools.len()`, the overflow band count
  (`parts_mut().rays.bands().count()`) and the `serial_bands(0, rows - 1)`
  count equal `rows.div_ceil(BAND_ROWS)`; each stamp band has
  `row_offset == i * BAND_ROWS`, the rows of its chunk, the ray cells and
  the record cells of its chunk, and a level pool.
- Sentry 2 (2.9 row 3): `dexel_stock::swept::tests::
  a_stamp_that_removes_nothing_gives_exactly_zero_on_many_bands`. A flat
  and a ball Ø6 at 0.1 mm on a 16 x 20 x 5 mm stock (201 rows, 26 bands).
  A level chunk along Y at the stock top (Z 5), 4 bins of 3 mm,
  `mip: None`, `SurfaceSkip::Off` (each cell takes the cut branch). Per
  bin: at least 8 band partials hold stock, `pre_volume.to_bits() ==
  post_volume.to_bits()`, and `finish(..).3` is `+0.0` by bits.
- Sentry for 2.9 row 2: no new test. Injection (b) goes red on the
  existing `swept_stamping_s1::swept_plunge_only_is_bit_identical_to_the_shipped_dispatch`
  (it runs `SweptDispatch::run_batch` against `WholeToolpath`; S3 ties
  `WholeToolpath` to per-stamp).
- `planning/sim_perf_2026-12-09/tools/compare_runs.py`: the tolerance mode
  (section 3).

## 2. Where the code differs from the design

- Sentry 1 is in the `band.rs` tests, not in the `stock/dexel.rs` tests.
  `serial_bands` is `pub(super)` in `dexel_stock`, and `overflow` is private
  to `stock::dexel`; only `band.rs` reaches both (`serial_bands` direct, the
  overflow count through `RayStoreMut::bands`).
- Sentry 2 does not use "a second pass of a cutting chunk". My first form
  did, and it was red at HEAD: bin 0 gave `pre 267.02499999999776 != post
  265.7859374999978`. Outside a replay (no `begin_toolpath`), a partly
  covered cell takes a new cut from each stamp, so a repeated stamp removes
  material. That is the known no-record behaviour (`dexel_stock/CLAUDE.md`:
  only the playback stock keeps a record), not a T finding. The test now
  runs the tip at the stock top: the cutter surface is at or above the stock
  in each cell. Per-bin footprints of 1 mm bins gave only 6 bands with stock
  for bin 0, so the bins are 3 mm.
- Injection (c) as worded cannot go red (section 4).

## 3. The tolerance mode of `compare_runs.py`

- `--volume-abs-tol <T|auto>` and `--keys <k1,k2,..>`. The G-code stays
  byte for byte. Each value compares exactly, except a float under a named
  key (the nearest object key; a list takes the key that holds it). A named
  float passes when `|a - b| <= s T`: `s` is the `sample_count` of the
  object that holds the key (a total over `s` samples), else 1. An integer
  never takes the tolerance.
- When the SHA-256 of `simulation.json` differs and both files exist, a
  streaming token compare (memory flat; 2 min 34 s for two 1.1 GB files)
  lists each differing key: count, number over the bound, largest
  `|a - b|`, first path. `summary.json` and each `tp_*.json` take the same
  rules in memory.
- `T = 4 n u V` (`job_tolerance`), from the head of the baseline
  `simulation.json`: cell = `max(resolution_mm, MIN_CELL_MM)` (`budget/grid.rs:32`,
  `floor_cell`); `cols = ceil(w / cell) + 1`, `rows = ceil(d / cell) + 1`
  (`DexelGrid::from_bounds`, `stock/dexel.rs:884-885`); `V = n x cell^2 x
  stock height`; `u = sys.float_info.epsilon / 2`.
- For rivmap100 tiered finish: `T = 4 n u V = 0.00016313964228420466 mm^3
  (n = 1101 x 1101 = 1212201 cells, cell 0.1 mm, V = 303050.25000000006
  mm^3, u = 1.1102230246251565e-16)`.
- Self-test (2.7 step 3 gate):
  - `full8` against itself, `--volume-abs-tol auto --keys
    removed_volume_est_mm3`: `IDENTICAL`, exit 0.
  - A copy with `trace/samples[2328]/removed_volume_est_mm3` (8.008856044433912)
    raised by `T / 2`: exit 0, `1 differences, 0 over the bound, largest
    |a - b| = 8.156982114293498e-05`.
  - The same raised by `2 T`: exit 1, `1 differences, 1 over the bound,
    largest |a - b| = 0.0003262792845681872`, `NOT IDENTICAL`.

## 4. Injections (each reverted with `command cp -f` from my copy)

| Injection | Result | Assert |
|---|---|---|
| (a) `begin_toolpath`: `rows.div_ceil(BAND_ROWS * 2)` (on HEAD code) | red | `assertion left == right failed: level pools of a 9 x 1 grid` |
| (b) `SweptDispatch::run_batch` phase 3a: even jobs merge in ascending band order, odd jobs in descending order | red (`swept_stamping_s1`: `8 passed; 1 failed`) | `flat6/cs0.2: samples: sample 16 removed_volume_est_mm3 (6 vs 5.999999999999943)` |
| (c) as worded: `+ 1e-300` on `post_volume` per cell in the cut branch (both bin arms) | GREEN | `x + 1e-300 == x` for each `x` over about 1e-284; each cell with stock absorbs it, and `.max(0.0)` hides it from the removed value |
| (c') one ulp per cell: `post = f64::from_bits((post + addend).to_bits() + 1)` | red | `bin 0: pre 164.82500000000087 != post 164.82500000000707` |
| (d) | not run (STOP before step 3) | |

After the reverts, each owned file equals my sentry copy (`cmp`); the step 2
remainder came after.

## 5. The compare `full8` against `full4`

G-code: identical. `summary.json` and each `tp_*.json`: identical.
`simulation.json`: SHA-256 differs; 438390 differences.

Keys that differ, no key named (`cmp_nokey`):

| Key | Count | Largest `|a - b|` (positional) | Writer | Class |
|---|---:|---|---|---|
| `removed_volume_est_mm3` | 216052 | 1.2505552149377763e-11 | per sample, `StampPartial::finish().3` | removed volume |
| `total_removed_volume_est_mm3` | 2462 | 1.4551915228366852e-10 | sums of the sample values (`simulation_cut/analysis.rs`) | removed volume |
| `mrr_mm3_s` | 216025 | 8.31457214189868e-09 (mm^3/s) | removed / segment time | computed from a volume |
| `average_mrr_mm3_s` | 2462 | 3.858247055177344e-12 (mm^3/s) | total removed / cutting time | computed from a volume |
| `peak_mrr_mm3_s` | 995 | 3.9390576357844793 (mm^3/s; a reorder) | max of `mrr_mm3_s` | computed from a volume |
| `label`, `move_start`, `move_end`, `semantic_item_id`, `representative_sample_index` | 56 each | – | `semantic_summaries` order | **NOT a volume: a reorder** |
| `average_engagement` (56), `peak_engagement` (50), `air_cut_time_s` (2), `low_engagement_time_s` (2), `air_cut_issue_count` (2), `low_engagement_issue_count` (2) | | | `semantic_summaries` order | **NOT a volume: a reorder** |

Trace of the reorder:

- Matched by `(toolpath_id, semantic_item_id, move_start)`, both runs hold
  the same 1292 `semantic_summaries` and the same 1292 `hotspots`. The only
  values that differ are `total_removed_volume_est_mm3`,
  `average_mrr_mm3_s` and `peak_mrr_mm3_s`. No integer, string or other
  float differs. The hotspots keep their order (their sort has no MRR key).
- The first swapped pair, position 352: `full8` holds `(7, 63, 1056)` with
  `wasted_runtime_s` 2.172726101052844, `average_mrr_mm3_s`
  40.480488356619496; `full4` holds `(7, 54, 894)` with the same
  `wasted_runtime_s` and `average_mrr_mm3_s` 40.48048835661955. The tie
  break `left.average_mrr_mm3_s.total_cmp(&right.average_mrr_mm3_s)`
  (`analysis.rs:259`) flips on the last bits.
- Reader of the order: the MCP `get_cut_trace` caps `semantic_summaries` at
  200 by default (`rs_cam_mcp/src/response.rs:60`, `:130-135`:
  "wasted_runtime_s descending"; `rs_cam_viz/src/app/mcp/simulation.rs:635`,
  `:806-809`). Under a cap, a swap at the cap edge changes which entries a
  client sees. In this run, the first swap is at position 352 (beyond the
  default cap of 200); that is a property of this job, not a bound.

Largest `|a - b|` per key, matched per item (not positional):
`total_removed_volume_est_mm3` 4.3655745685100555e-11 (relative 9.3e-16);
`average_mrr_mm3_s` 3.858247055177344e-12; `peak_mrr_mm3_s`
1.2096847967768554e-09 mm^3/s (relative 3.5e-12). Each volume value is far
under `T` and under 1e-9 mm^3. The per-sample value 1.25e-11 mm^3 is over
the 2.5 estimate (about 1e-12), but the estimate scales with `pre_volume`,
which is larger on this stock (25 mm columns); it is not a finding over the
1e-9 line.

Compare with the keys (`removed_volume_est_mm3,total_removed_volume_est_mm3,
mrr_mm3_s,average_mrr_mm3_s,peak_mrr_mm3_s`, `--volume-abs-tol auto`):
exit 1, `NOT IDENTICAL`, `446 differences over the bound or under a key that
is not named`. Each named volume key has `0 over the bound`
(`removed_volume_est_mm3` 216052, `total_removed_volume_est_mm3` 2462,
`mrr_mm3_s` 216025, `average_mrr_mm3_s` 2462). `peak_mrr_mm3_s` has `52 over
the bound`; each of the 52 is at a swapped position (matched per item, its
largest difference is 1.2e-9, far under `T`). The other 394 are the
not-named keys of the 56 swapped `semantic_summaries` entries. The first
DIFF line: `/trace/semantic_summaries[352]/semantic_item_id: 63 != 54`.

## 6. Options for the lead (no patch made)

1. Make the sort order-total and free of float noise: replace the tie break
   on `average_mrr_mm3_s` with a key that a reassociation cannot move (for
   example `(toolpath_id, semantic_item_id)` or `move_start` before MRR).
   That changes the order of a shipped list and needs its own pin.
2. Accept the order as "a value computed from a volume", and give
   `compare_runs.py` a keyed compare for `semantic_summaries` (match by
   `(toolpath_id, semantic_item_id, move_start)`). The capped MCP response
   can then still differ between 8 and 4 rows.

## 7. Gates (at `BAND_ROWS` = 8, with the step 2 remainder and the sentries)

- `--lib -- surface_skip_tests storage_tests dexel_stock:: stock::dexel`:
  `test result: ok. 169 passed; 0 failed; 0 ignored; 0 measured; 2809 filtered out`.
- `--features test-support --no-fail-fast --test playback_band_dispatch_s6
  --test swept_stamping_s1 --test a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan
  --test band_stamping_determinism_s3 --test folder_maps_name_real_files_f140`:
  `ok. 5 passed`, `ok. 5 passed`, `ok. 4 passed`, `ok. 7 passed`,
  `ok. 9 passed; 0 failed; 1 ignored`.
- `--features test-support --test perf_golden_sim_metrics`: `test result:
  FAILED. 3 passed; 2 failed`: `sim_metrics_match_golden` (38 fields) and
  `sim_metrics_3d_match_golden` (35 fields). This is the known red of HEAD
  (`CEILING_REPORT.md:262`, `PROGRESS.md:987`, G-PERFGOLDEN2D). The step 2
  remainder cannot move a metric (equal pool count). I did not compare the
  values with a HEAD log; the lead holds the baseline logs.
- Full clippy (`--workspace --all-targets`, heavy-tests, research,
  test-support, `-D warnings`): exit 0; the only output is the
  future-incompatibility note for `nom v3.2.1` and `quick-xml v0.22.0`.
- `cargo fmt --all -- --check`: exit 0. `rustfmt --edition 2024 --check`
  of the three changed `.rs` files: no diff.

## 8. The measured table (by the lead; source `~/.cache/rs_cam_simperf/band_test.txt`)

Three rounds in turn, `rivmap100_tiered_finish` at 0.1 mm:

| `BAND_ROWS` | mean `simulate_s` | mean `carve_s` | peak RSS |
|---:|---:|---:|---:|
| 8 | 11.34 | 6.16 | 1.21 GB |
| 4 | 10.39 (-8.4 %) | 5.47 (-11 %) | 1.25 GB (+2.6 %) |
| 2 | 10.49 | 5.50 | 1.32 GB |

The keep rule chooses 4. I took no timing.

## 9. Breaks

None. No public signature changes in this stage.

## 10. Open points

- The STOP of section 5: the lead chooses option 1 or 2 (section 6), then
  step 3 (`BAND_ROWS` = 4, the docs of 2.3 step 5, the slack line of 2.10)
  and injection (d) can run.
- `stock/dexel_storage_tests.rs:534-536` (not mine): the shapes
  `(5, 3), (9, 7), (17, 5), (13, 11)` are not multiples of 4 either, and 24
  is a multiple of 4. The comment "a band edge after row 8" stays true at 4
  rows (an edge after row 8 exists), but it names the old value. Change it
  with step 3.
- Injection (c) of 2.9 as worded is vacuous; the design should name the
  one-ulp form.

---------------------------------------------------------------------------

## 11. Second pass (lead decision: option 1), 2026-12-10

**Result: STOP on `a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`
at 4 rows (section 11.6).** All other parts of the second pass are done.
`BAND_ROWS` is 4 in the tree. No injection is open.

### 11.1 The MRR tie-break (`stock/simulation_cut/analysis.rs`)

- The sort of `semantic_summaries` now calls `semantic_summary_order`. The
  MRR tie-break compares `mrr_order_key(average_mrr_mm3_s)`: the MRR
  rounded to `MRR_ORDER_SIGNIFICANT_DIGITS` = 6 significant decimal digits
  (`format!("{v:.5e}")` and parse: correct decimal rounding, a pure function,
  monotone). The order of the keys is unchanged: waste desc, MRR key asc,
  `total_runtime_s` desc, `move_start` asc. The hotspot sort has no MRR key;
  no change.
- Pin: `stock::simulation_cut::analysis::tests::the_mrr_tie_break_reads_no_last_bit_noise`.
  Equal waste, MRR 40.480488356619496 against the same value times
  `1 + 1e-13`: the order is by `move_start`, in each input order. MRR apart
  by 1 %: the lower MRR first.
- Injection: the raw `left.average_mrr_mm3_s.total_cmp(&right.average_mrr_mm3_s)`:
  red, `left: Greater, right: Less` (analysis.rs:534). Restored (`cmp`).
- Residual: two values that sit on the two sides of a 6-digit rounding
  edge can still swap. The chance per tie is about the noise over the
  rounding step (1e-13 relative against 1e-6), so about 1e-7.

### 11.2 Writers of `wasted_runtime_s` and `total_runtime_s`

Neither is computed from a volume sum.

- `total_runtime_s`: `SummaryAccumulator::observe` adds
  `sample.segment_time_s` (`simulation_cut/accumulate.rs:106`).
  `segment_time_s` is `segment_len / feed * 60` (`dexel_stock/simulation.rs:1182`,
  `:1644`): motion only.
- `wasted_runtime_s` = `air_cut_time_s + low_engagement_time_s`
  (`analysis.rs`, both `finish` functions). Each adds `segment_time_s`
  by `radial_engagement_class()` (`accumulate.rs:135-145`), which reads
  `radial_woc_fraction` only (`simulation_cut.rs:322`).
  `radial_woc_fraction` comes from `StampPartial::finish`
  (`dexel_stock/stamping.rs:2227-2236`): `perp_max - perp_min` (a min and a
  max, free of the summation order) over the engaged radius at the engaged
  depth (a min and a max too). Exception to note: a degenerate stamp
  (`stamping.rs:2195`) reads `radial = 1.0` when `removed_volume > 1e-9`, a
  threshold on a volume sum. It flips only when the volume is within the
  noise of 1e-9 mm^3. In the 8/4 compare no engagement and no time value
  moved.

### 11.3 The new 8-row run (`band/full8b`, after the fix) against `band/full8`

- `job.nc` and `summary.json`: byte for byte equal. The four `tp_*.json`:
  equal except the timing keys (`debug_trace/.../elapsed_us`, `start_us`),
  which `compare_runs.py` skips; it lists no difference for them.
- `simulation.json`: each difference is under `/trace/semantic_summaries`
  (`compare_runs.py`: 562 differences, all at `semantic_summaries[..]`).
  As a set, matched by `(toolpath_id, semantic_item_id, move_start)`: the
  same 1292 items, no field differs. **57 positions moved; the first moved
  position is 352** (beyond the MCP default cap of 200). Example: positions
  352 to 354 now hold `(7, 9, 84)`, `(7, 54, 894)`, `(7, 63, 1056)` (equal
  waste 2.172726101052844, MRR equal to 6 digits), in `move_start` order.

### 11.4 Step 3: `BAND_ROWS` = 4

- `stock/dexel.rs`: `pub(crate) const BAND_ROWS: usize = 4;`. The doc now
  states the footprint (a ~63-row Ø6 footprint touches up to
  `ceil(62 / 4) + 1` = 17 bands; 9 at 8 rows), the measured table with a
  citation of this report, and the pool slack (2.10): one 12-byte segment per
  `BAND_ROWS` cells, 3 B per cell at 4 rows (1.5 B at 8), not in the budget
  estimate.
- `stock/dexel.rs` test comment: "19 rows: four full bands of BAND_ROWS rows
  and one short band".
- `dexel_stock/band.rs:135`: "125 bands versus 17" (500 rows / 4; the
  footprint as above).
- `dexel_stock/swept.rs:895`: "`2 · BAND_ROWS = 8` rows".
- `stock/dexel_storage_tests.rs:534-536` (comment only): (1, 1) is the one
  band; 5, 9, 17 and 13 rows have band edges after rows 4 and 8 and a short
  last band; 24 is the exact multiple. The shapes stay; (5, 3) is no longer
  a one-band grid at 4 rows.
- Injection (d): `BAND_ROWS` = 3 and `band_of` divides by `8 * cols`
  (written `if cols == 0 { 1 } else { 8 * cols }`; `.max(1)` is not
  `const`). `--lib -- storage_tests`: red, `cell 13 is off its band`
  (`stock/dexel.rs:1672`). Restored (`cmp` against my copy).

### 11.5 The 4-row run (`band/full4b`) against `band/full8b`

`compare_runs.py --volume-abs-tol auto --keys removed_volume_est_mm3,total_removed_volume_est_mm3,mrr_mm3_s,average_mrr_mm3_s,peak_mrr_mm3_s`:
exit 0, **`IDENTICAL`**. The G-code, `summary.json` and the `tp_*.json`
show no difference. In `simulation.json` each difference is a named float
within the bound (T = 0.00016313964228420466 mm^3):

| Key | Count | Largest `|a - b|` |
|---|---:|---|
| `removed_volume_est_mm3` | 216052 | 1.2505552149377763e-11 |
| `total_removed_volume_est_mm3` | 2463 | 1.4551915228366852e-10 |
| `mrr_mm3_s` | 216025 | 8.31457214189868e-09 |
| `average_mrr_mm3_s` | 2463 | 3.858247055177344e-12 |
| `peak_mrr_mm3_s` | 971 | 1.2096847967768554e-09 |

The order of `semantic_summaries` is equal (set compare: 0 positions
moved). No other key differs.

### 11.6 Gates at 4 rows

- `--lib -- surface_skip_tests storage_tests dexel_stock:: stock::dexel simulation_cut`:
  `test result: ok. 197 passed; 0 failed; 0 ignored; 0 measured; 2782 filtered out`.
- `--features test-support --no-fail-fast` (2.6 list):
  - `a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`:
    `test result: FAILED. 4 passed; 1 failed`.
    `the_replay_record_holds_only_the_edge_of_the_cut` (line 356):
    `435 slots at the peak (98 at the end) for 2926 cut cells`. The bound
    `high_water * 7 <= cut_cells` needs 435 * 7 = 3045 <= 2926: false. At 8
    rows the test comment gives 319 at the peak, 98 at the end; without the
    release 669 and 669. The end count (98) does not change; the peak is a
    sum of per-pool peaks, and more pools give a larger sum (2.6 "can
    move"). **STOP**: 2.6 lets the bound change only with a derivation in
    the test. I found no derivation that also keeps the test able to catch a
    missing release: the per-band bound "partly cut cells of the band" sums
    to the cells ever partly cut (669 at no release), and a per-band bound
    of one edge row per band (crossed bands x cols + end count = 8 x 65 +
    98 = 618) is an estimate, not a proof (two edge rows can be live in one
    band while a pass overtakes the last one). I did not change the test.
  - The other four binaries (`-q` prints no binary name; the lines in the
    order of the log): `ok. 5 passed` (7.10 s), `ok. 4 passed`, `ok. 7
    passed`, `ok. 9 passed; 0 failed; 1 ignored`. Section 7 maps the 8-row
    lines to names in the same way; read the mapping there as unverified.
- `perf_golden_sim_metrics`: `test result: FAILED. 3 passed; 2 failed` at 8
  rows and at 4 rows. `sim_metrics_match_golden` (38 fields) and
  `sim_metrics_3d_match_golden` (35 fields). The 73 field lines (values and
  goldens, for example `project_total_removed_volume_est_mm3: got
  29926.1718750000, golden 30324.4696086496` and
  `project_total_removed_volume_est_mm3: got 3368.4920142889, golden
  3378.3581867255`) are equal as a set at 8 and 4 rows (`diff` of the sorted
  lines: no output). Equal reds; no new red.
- Full clippy (`--workspace --all-targets`, heavy-tests, research,
  test-support, `-D warnings`): exit 0 after one fix in my pin (a `vec!`
  of clones became an array). `--lib -- simulation_cut` after it:
  `test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 2951 filtered out`.
- `cargo fmt --all -- --check`: exit 0.

### 11.7 Breaks

- The order of `semantic_summaries` changes once (57 positions in the
  benchmark job, first at 352): items of equal waste whose MRR agree to 6
  digits now order by `total_runtime_s`, then `move_start`. The fields of
  each item do not change.

### 11.8 Open points

- The STOP of 11.6: the lead chooses a bound for
  `the_replay_record_holds_only_the_edge_of_the_cut` (a derivation, or a
  partition-free measure such as the peak of the summed `live()` over time,
  which needs a new probe), or keeps 8 rows.
- The degenerate-stamp threshold on `removed_volume > 1e-9` (11.2).
- The 6-digit rounding edge (11.1).

## 12. Third pass (2026-12-10): the partition-free replay-record measure

Lead decision 2: the sum of per-pool `high_water()` peaks is not a property
of the cut, so the measure changes, not the bound.

### 12.1 What changed

`tests/a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan.rs`,
`the_replay_record_holds_only_the_edge_of_the_cut`:

- A new helper `raster(passes)` builds the first `passes` passes of the
  raster (the same moves as before). A new helper `live_slots` sums
  `live()` over the level pools.
- The test runs each prefix of 1 to 13 passes on a fresh `block(0.4)` with
  `Route::Playback` and reads `live_slots` at the end of each. The peak is
  the largest of the 13 values.
- The assert is now `cut_cells > 2000 && peak_live * 7 <= cut_cells &&
  live * 20 <= cut_cells`. The end term is as before.
- The sum of per-pool peaks stays in the `eprintln!` line and in the
  failure message only, marked "depends on BAND_ROWS". The test has a
  `#[expect(clippy::print_stderr, ..)]`, as the agreement test has.

### 12.2 Proof that the measure is free of the partition

The same test at `BAND_ROWS` 4 and at 8 (a temporary edit of
`stock/dexel.rs`, restored by copy, `cmp` equal):

| | live per prefix (1..13 passes) | end | sum of per-pool peaks |
|---|---|---|---|
| 4 rows | 38, 100, 48, 110, 58, 120, 68, 130, 78, 140, 88, 150, 98 | 98 | 435 |
| 8 rows | 38, 100, 48, 110, 58, 120, 68, 130, 78, 140, 88, 150, 98 | 98 | 319 |

The 13 values are equal. Cut cells: 2926 in both runs. Peak 150:
`150 * 7 = 1050 <= 2926`, a margin of 2.8x.

### 12.3 Injection: no slot release

`release_if_level` in `stock/dexel.rs` with the two lines
`pool.free.push(cell.slot); cell.slot = NO_SLOT;` removed. Red on both terms:

```
peak live 669 (per prefix [57, 137, 159, 239, 261, 341, 363, 443, 465, 545, 567, 647, 669]), 669 live at the end, for 2926 cut cells (sum of per-pool peaks 669: depends on BAND_ROWS)
```

`669 * 7 = 4683 > 2926` and `669 * 20 = 13380 > 2926`. Restored by copy
(`cmp` equal to the final 4-row `dexel.rs`).

### 12.4 Moved pin

- Old: `high_water * 7 <= cut_cells`, measured 319 at 8 rows (2026-12-09).
- New: `peak_live * 7 <= cut_cells`, measured 150 at 4 and at 8 rows
  (2026-12-10). Why: the old term depends on the partition (435 at 4 rows).
- The comment in the test holds the measured values and the no-release
  values (peak 669, end 669).

### 12.5 Gates on the final tree (BAND_ROWS = 4, no open injection)

- `--lib -- surface_skip_tests storage_tests dexel_stock:: stock::dexel simulation_cut`:
  `test result: ok. 197 passed; 0 failed; 0 ignored; 0 measured; 2782 filtered out`.
- The five binaries (`--features test-support --no-fail-fast`): ok 5, ok 5,
  ok 4, ok 7, ok 9 (1 ignored). g_simscan is now green.
- `perf_golden_sim_metrics`: `FAILED. 3 passed; 2 failed`, as before. The 73
  field lines (38 + 35) are equal as a sorted set to the 8-row log: the reds
  are equal (the lead accepted this in decision 1).
- Full clippy (heavy-tests, research, test-support, `-D warnings`): exit 0.
- `cargo fmt --all -- --check`: exit 0. `rustfmt --edition 2024 --check` of
  the six changed `.rs` files: clean.

### 12.6 Open points

- The degenerate-stamp threshold on `removed_volume > 1e-9` (11.2).
- The 6-digit rounding edge (11.1).
- The perf_golden reds are present at 8 and at 4 rows. They come from
  before item T.

## Lead gates (2026-12-10, quiet machine)

- Benchmark job at 4 rows, two runs, against the 4-row baseline
  `band/full4b`: `IDENTICAL`. The G-code is byte for byte the G-code of the
  8-row run `band/full8`.
- Timing (CPU share 760 %): wall 1:07.6 and 1:07.7; `simulate_s` 10.00 and
  10.05; `carve_s` 5.20 and 5.19; peak RSS 1.26 and 1.27 GB. The 8-row
  pair of the same day on a quiet machine (`r1lite2`): wall 1:08.9,
  `simulate_s` 10.73 and 10.80, `carve_s` 5.80 and 5.84, 1.18 to 1.21 GB.
  So: `simulate_s` -6.8 %, `carve_s` -10.5 %, peak RSS about +4 %.
- The 6.1 nets and FM1: green. G-OPGOLDEN: equal to the log of HEAD. Core
  `--lib`: 2956 passed, the same 8 red. Viz `--lib`: 726. mcp, format, the
  full lint: green.
- The new identity baseline is `~/.cache/rs_cam_simperf/band/full4b`.
