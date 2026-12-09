# K0: the flat-tool fast path in `RadialProfileLUT::lowest_surface_dist_sq`

Status: implemented by the agent, not committed. The lead reviews by path.
Base: HEAD `5fdc5b406`. The file `radial_profile.rs` last changed at
`e038bb5d2`, so its body is the same at `e2089b491`.

## Paths changed

- `crates/rs_cam_core/src/stock/radial_profile.rs` (only this file under
  `crates/`; `git status --short -- crates/` shows only it).
- `planning/sim_perf_2026-12-09/K0_REPORT.md` (this file).

Copies: `~/.cache/rs_cam_simperf/k0/radial_profile.rs.head` (before) and
`~/.cache/rs_cam_simperf/k0/radial_profile.rs.good` (after).

## The change

- New private field `all_bins_flat: bool` (line 39).
- `from_cutter` (line 44) sets it at lines 77-79:
  `heights.windows(2).all(|w| matches!(w, [h0, h1] if (h1 - h0) * inv_step == 0.0))`.
  The code runs before the sentinel push (line 81). At that point
  `heights` holds the samples `0..=num_samples`. The windows are therefore
  exactly the bins `0..n` with `n = num_samples`. The slope expression is
  the one of the closure `slope` (line 238).
- `lowest_surface_dist_sq` (line 215): after the `in_reach`/`nonneg_total`
  guard (lines 217-220) and the `n == 0` guard (lines 222-225), line 231
  returns `Some(self.radius_sq)` when `self.all_bins_flat && k_sq > 0.0`.

Other constructors and mutators:

- The fields are private. `from_cutter` is the only struct literal.
- `with_blade_ring` (line 107) changes only `core_radius_sq`. It keeps the
  heights, so the flag stays correct.
- `tool::body::envelope_table` (`tool/body.rs:473`) calls `from_cutter`.
  `tool::body::cut_table` (`tool/body.rs:460`) calls `envelope_table`, then
  `with_blade_ring`. No other code changes `heights`.

## Proof obligations

1. **All bins flat and `k_sq > 0.0` make `holds(i)` false for every bin.**
   `holds` is at line 245: `4.0 * b * b * (q1 - p_sq) >= k_sq`. With
   `b == 0.0` (or `-0.0`), `4.0 * b * b` is `+0.0`. The guard at line 217
   needs `p_sq <= q_lo <= radius_sq`, so `p_sq` is not NaN and not `+inf`.
   `q1 = (i + 1) * step` is finite.
   - When `p_sq` is finite, `q1 - p_sq` is finite or `+inf`. A finite
     result times `+0.0` is `+0.0` or `-0.0`, and `0.0 >= k_sq` is false
     for `k_sq > 0.0`.
   - When `p_sq = -inf`, or when `q1 - p_sq` overflows to `+inf` (for
     example `p_sq = f64::MIN`), `0.0 * inf` is NaN. `NaN >= k_sq` is false.
   So every probe takes `lo = mid + 1` (line 255). The loop ends at
   `lo == n`, and line 258 returns `Some(self.radius_sq)`. The fast path
   returns the same value, so the bits are equal. A NaN, zero or negative
   `k_sq` fails `k_sq > 0.0` and takes the search of today.
   The flag test uses `== 0.0`, so a `-0.0` slope also sets it. That is
   correct: `b * b` is `+0.0` for both signs.

2. **Sample `n` of a flat end mill table is finite.**
   `tool/flat.rs:67-73`: `height_at_radius(r)` returns `Some(0.0)` for
   `r <= radius + 1e-10`. `from_cutter` (lines 49-56) samples `i` in
   `0..=num_samples` at `dist = sqrt(i / inv_step)` with
   `inv_step = num_samples / r_sq`. At `i = num_samples` the distance is the
   radius within a few ulps, which is far below the `1e-10` tolerance. So
   every sample, sample `n` included, is `0.0`. Thus `nonneg_total` is true
   (line 66 test passes for every sample), and the slope of bin `n - 1` is
   `(0.0 - 0.0) * inv_step = 0.0`. The sentry confirms this: the flat tables
   assert `all_bins_flat == true`, and the fast path is taken
   (`fast_hits > 0`).

3. **Only the flat tool sets the flag.** The sentry asserts the flag for
   each table (line 525): `true` for `flat_6`, `flat_0p5`, `flat_3p175`,
   `flat_25` and `flat_6_ring1`; `false` for `ball_6`, `ball_1`,
   `bullnose_6r1`, `vbit_60`, `tapered_ball_1_7deg` and `ball_6_ring1`.
   The profiles of ball (`tool/ball.rs:81`), bull nose
   (`tool/bullnose.rs:119`), V-bit (`tool/vbit.rs:127`) and tapered ball
   (`tool/tapered_ball.rs:174`) rise from the centre, so at least one bin
   slope is not zero.

## The sentry

`the_fast_path_returns_the_bits_of_the_search_k0` (line 474) in the test
module. `reference_lowest_surface_dist_sq` (line 355) is the body of today
as a free function on `&RadialProfileLUT`.

- Tables: 11 (above), at `LUT_SAMPLES`. The two blade-ring tables come from
  `with_blade_ring(1.0)` on a flat and on a ball.
- Values for `p_sq` and `q_lo` (63 for each table): `0.0`, `-0.0`, NaN,
  `+inf`, `-inf`, `f64::MIN_POSITIVE` and its negative, `1e-300` and its
  negative, `f64::MAX`, `f64::MIN`, `-1.0`, `-1e9`, `radius_sq` and one ulp
  each side, `2 * radius_sq`, `1e9`, nine fractions of `radius_sq`, and the
  bin edges `i * step` for 12 values of `i` (0 to `n`) with one ulp each
  side. `q_lo` also takes `q_lo == p_sq`.
- Values for `k_sq` (22): `0.0`, `-0.0`, NaN, `+inf`, `-inf`,
  `f64::MIN_POSITIVE`, `1e-300`, `-1e-300`, `-1.0`, `f64::MAX`, and
  `tan(a)^2` for 12 angles from 0.01 to 89.9 degrees.
- Total: 63 x 22 x 64 x 11 = 975 744 input triples. The test asserts at
  least 100 000. Run time: 0.11 s.
- The comparison is `got.map(f64::to_bits) == want.map(f64::to_bits)`.

Note on the order of work: the agent wrote the implementation and the
sentry in one pass, then saved the copy. The sentry went GREEN on the
correct code and RED on the injected defect, as below.

## Test results

Sentry, correct code:

    test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2951 filtered out; finished in 0.11s

Injection: line 231 changed to `if self.all_bins_flat {` (no `k_sq > 0.0`):

    assertion `left == right` failed: flat_6: p_sq=0e0 k_sq=0e0 q_lo=0e0: got Some(9.0), want Some(0.0)
    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2951 filtered out; finished in 0.00s

Restored with `command cp -f` from the `.good` copy. Then:

- `--lib -- radial_profile` (after the final format edit):
  `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 2949 filtered out; finished in 0.10s`
- `--lib -- the_six_cell_loops`:
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2951 filtered out; finished in 0.39s`
- `--test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`:
  `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.62s`
- `--test a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan`:
  `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s`

Format: `rustfmt --edition 2024 --check` on the file returns 0.
`cargo fmt -p rs_cam_core -- --check` reports no diff. The agent made
one manual edit to fix a line that was too long.

Clippy (`-p rs_cam_core --all-targets --features heavy-tests,research,test-support -- -D warnings`):
`Finished` with no warning and no error.

## Open points

- The lead runs the full bit nets (6.1), the job identity check (6.2) and
  the paired timing (6.3). The agent did not run them.
- K2 is not done. The sentry of K0 also covers K2, because the reference
  function is the body of today.

## Lead review and gates (2026-12-09)

- The lead read the whole diff. Each proof obligation agrees with the code.
- Job identity (6.2): `IDENTICAL` against `base_e2089b491`, two runs.
- Timing, quiet machine, paired with `head_quiet/`:

| Reading | HEAD | K0 |
|---|---|---|
| Wall time (lower of two) | 1:45.9 | 1:38.2 |
| `simulate_s` | 55.7 | 49.1 |
| `generate_s` | 42.0 | 41.9 |
| Plan simulations | 0.85, 11.4, 16.1 s | 0.81, 8.6, 14.1 s |
| Peak RSS | 1.525 GB | 1.523 GB |

- The bit nets of 6.1: all green. `rs_cam_viz --lib`: 714 passed.
  `rs_cam_mcp`: 40 passed. Format and the full lint: clean.
- `rs_cam_core --lib`: 2929 passed, 8 failed. The same 8 tests fail with the
  HEAD version of `radial_profile.rs` (the lead ran them on that file). The
  list is in `~/.cache/rs_cam_simperf/base_nets/core_lib_red_at_head.txt`:
  four `planner_sim_dexel_parity_*`, `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`,
  `a_fresh_level_cuts_the_band_of_a_sweep_region_p43`,
  `column_deviations_pointwise_against_flat_model` and
  `the_envelope_meets_its_time_budget`. They are open points for the operator,
  not of this campaign.
