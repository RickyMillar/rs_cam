# K2: one table read for each search step in `RadialProfileLUT::lowest_surface_dist_sq`

Status: implemented by the agent, not committed. The lead reviews by path.
Base: HEAD `4401ef085` (K0 committed).

## Paths changed

- `crates/rs_cam_core/src/stock/radial_profile.rs` (only this file under
  `crates/`; `git status --short -- crates/` shows only it).
- `planning/sim_perf_2026-12-09/K2_REPORT.md` (this file).

Copies under `~/.cache/rs_cam_simperf/k2/`:

- `radial_profile.rs.sentry`: the code of HEAD with the final (formatted)
  test module.
- `radial_profile.rs.good`: the final file (formatted).
- `suites.sh`, `suites.log`: the step 4 suites and their output.
- `final.sh`, `final.log`: the last pass after the final test edits
  (format, sentry on HEAD code, injections 2 and 1, GREEN, fmt, clippy).

## The change

- New private field `slope_terms: Vec<f64>` (line 46).
- `from_cutter` builds it at line 90, from `heights.windows(2)` before the
  sentinel push. At that point `heights` holds the samples `0..=num_samples`,
  so the table has `n = num_samples` entries, one for each bin `0..n`.
  Entry `i` is `let b = (h1 - h0) * inv_step; 4.0 * b * b`.
- `holds(i)` (line 267) reads `self.slope_terms.get(i).copied().unwrap_or(0.0)`
  and tests `c * (q1 - p_sq) >= k_sq`. `q1`, the probe order and the code
  after the search do not change. The code after the search keeps the
  closure `slope` and the test `b > 0.0` on `b` itself.
- The K0 flag and its early return do not change.
- The doc comment of `LUT_SAMPLES`: "about 64 KB per LUT (4098 heights and,
  K2, 4096 slope terms of 8 bytes: (4098 + 4096) * 8 = 65 552 bytes)". The
  old text "32 KB" was the heights alone (4096 * 8 = 32 768 bytes).
- `with_blade_ring` changes only `core_radius_sq`, so the table stays
  correct. `from_cutter` is the only struct literal (the fields are private).

## Proof: `c[i]` has the bits of `4.0 * b * b` of the old closure

1. `b`: the old closure `slope(i)` computes `(h1 - h0) * self.inv_step`
   with `h0 = heights[i]`, `h1 = heights[i + 1]`. The new table computes
   `(h1 - h0) * inv_step` on the same two samples. `self.inv_step` is the
   `inv_step` of `from_cutter`. The sentinel is not in a window, and the
   search reads only bins `0..n`, where both samples exist. So `b` has the
   same bits.
2. The term: Rust parses `4.0 * b * b * (q1 - p_sq)` as
   `((4.0 * b) * b) * (q1 - p_sq)` (left-associative `*`). The table stores
   `4.0 * b * b`, which parses as `(4.0 * b) * b`. The old condition is
   therefore `c_old * (q1 - p_sq)` with `c_old` the same operations as
   `c[i]`. IEEE 754 multiplication is deterministic, so the bits are equal.
3. A missing entry: the old `slope` gives `0.0` for a missing sample, and
   `4.0 * 0.0 * 0.0 = +0.0`. The new `unwrap_or(0.0)` gives `+0.0`. The
   search never reads a missing entry (`i < n`), so this is only a guard.

## Sentry

New test `the_slope_table_returns_the_bits_of_the_search_k2` (line 649),
with the helpers `reference_search_bin` (line 582, the guard and search of
the reference function, it returns the end bin) and `XorShift64` (line 622).
The K0 sentry stays as it is.

- Tables (11, all non-flat): ball 6, 4, 2, 1; bull nose 6 r1, 12 r3;
  V-bit 60 (12.7), V-bit 90 (25.4); tapered ball 1 mm tip 7 degrees and
  0.5 mm tip 3 degrees (6 mm shank); ball 6 with a blade ring of 1 mm.
- Random part: 200 000 triples for each table (2 200 000 in total).
  `p_sq` uniform in `[0, radius_sq]`. One `q_lo` in eight is `p_sq`, the
  others are uniform in `[p_sq, radius_sq]`. Half of `k_sq` is
  `tan(angle)^2` with the angle uniform in 0 to 89.9 degrees, half is
  log-uniform in `1e-12..1e6`.
- Boundary part: 50 000 sets for each table, 3 triples each (1 650 000 in
  total). The test picks a bin `i` in `first..n`, computes
  `edge = 4.0 * b * b * (q1 - p_sq)` with the reference expression, and
  tests `k_sq` = `edge`, `edge.next_up()` and `edge.next_down()`.
- The boundary part has its own generator (`edge_rng`), so the random part
  sees the same stream with or without it.
- Every triple asserts `to_bits` equality with the reference function.
- For every bin of every table, the test also asserts
  `(4.0 * b * b).to_bits() == (4.0 * (b * b)).to_bits()` (see injection 1).
- The whole `radial_profile` test module runs in 1.74 s.

Why the boundary part is necessary: the output reads the table only
through the bin that the search finds. A slope term that is one ulp wrong
moves that bin only when `k_sq` is within about one ulp of the condition of
a probed bin. Random `k_sq` almost never is. The first version of the test
had only the random part, and injection 2 below stayed GREEN on it.

### Share of inner-bin triples (random part, counted through the reference)

The search ends in an inner bin (`lo < n`) for 1 854 249 of 2 200 000
triples, 84.3 %. The lowest share is vbit_90 with 100 775 of 200 000
(50.4 %). For each table:

| table | inner bins of 200 000 |
|---|---|
| ball_6 | 186 784 |
| ball_4 | 186 934 |
| ball_2 | 186 965 |
| ball_1 | 186 856 |
| bullnose_6r1 | 183 400 |
| bullnose_12r3 | 184 655 |
| vbit_60 | 119 080 |
| vbit_90 | 100 775 |
| tapered_ball_1_7deg | 159 717 |
| tapered_ball_0p5_3deg | 172 246 |
| ball_6_ring1 | 186 837 |

The test asserts at least 40 % for each table and at least 75 % in total.
The counts come from a temporary assertion that printed them. The first
count ran before the boundary part existed. A second count ran on the final
test (with `edge_rng`) and gave the same numbers, and 1 650 000 boundary
triples. After each count, `command cp -f` restored the file from a copy
and `diff -q` showed no difference.

## Test results

Sentry on the code of today (the `.sentry` copy: HEAD code, final tests;
`final.log`):

    test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2949 filtered out; finished in 1.83s

Sentry on K2 (final file, after the restore; `final.log`):

    test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2949 filtered out; finished in 1.70s

Step 4 suites (`~/.cache/rs_cam_simperf/k2/suites.log`). They ran as one
background job (not in the foreground as the brief says), one cargo job at
a time through the lane; I read the full output. They ran before the last
test edits (the separate generator and the order check). Those edits touch
only the test module; the `radial_profile` filter ran again after them.

    --lib -- radial_profile
    test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2949 filtered out; finished in 1.74s
    --lib -- the_six_cell_loops
    test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2952 filtered out; finished in 0.41s
    --test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope
    test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.42s
    --test a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan
    test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s
    --test swept_stamping_s1
    test result: ok. 9 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 2.97s

Format: `rustfmt --edition 2024` wrote the file (layout of the test code
only), then `rustfmt --edition 2024 --check` gave no diff. `git status
--short -- crates/` after it showed only this file.
`cargo_lane.sh fmt -p rs_cam_core -- --check`: no output, `fmt exit=0`
(`final.log`).

Clippy (`-p rs_cam_core --all-targets --features heavy-tests,research,test-support -- -D warnings`,
on the final file): `Finished dev profile ... in 1m 35s`, no warning.

## Injections

1. `c[i] = 4.0 * (b * b)`: GREEN, as the proof below predicts (final
   test, `final.log`):

       test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2949 filtered out; finished in 1.74s

   Proof that the two orders give equal bits for the tables of real tools.
   Multiplication by 4.0 adds 2 to the exponent. It is exact when the
   result is finite, also for a subnormal operand (the significand does not
   lose a bit when it moves up). So:
   - `(4.0 * b) * b = round(4 b^2)`, because `4.0 * b` is exact.
   - `4.0 * (b * b) = 4 * round(b^2)`, because the second multiplication
     is exact.
   - Rounding to nearest in the normal range is the same in each binade, so
     `round(4 x) = 4 * round(x)` when `x` and `4 x` are both normal and
     finite.

   The two orders can differ only in these cases:
   - `b^2` is below `2^-1022` (subnormal or zero after rounding), that is
     `0 < |b| < 2^-511`. Then `round(b^2)` has fewer significant bits than
     `round(4 b^2)`.
   - `|b|` is in about `[2^511, 2^512)`: `4 b^2` can overflow while `b^2`
     does not, and one order can give `+inf` and the other a finite value
     near `f64::MAX`. Above that range both orders give `+inf`.
   - `b` is NaN: the payload can depend on the order. Such a table has a
     non-finite height, so `nonneg_total` is false and the function returns
     `None` before the search.

   A real table does not reach these cases. `b` is a height step times
   `inv_step = num_samples / radius_sq`, and the heights are finite
   millimetre values. The sentry checks this claim: for every bin of the 11
   tables it asserts that the two orders give the same bits, and it is
   GREEN. So no input to the search can see injection 1. The decided form
   and the injected form are the same on these tables. The code keeps the
   decided form `4.0 * b * b`. A future tool with a slope in the two ranges
   above makes the order check fail, which is the correct alarm.

2. `b = (h1 - h0) / (1.0 / inv_step)` (the `/ step` form): RED (final
   test, `final.log`):

       assertion `left == right` failed: vbit_60 (boundary, bin 4041): p_sq=2.4416299761431453e1 k_sq=1.1592981190451745e0 q_lo=3.960833168953506e1: got Some(39.79090454101562), want Some(39.79470872387307)
       test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 2949 filtered out; finished in 1.07s

   With only the random part this injection was GREEN. The boundary part
   catches it.

3. Off-by-one bin `self.slope_terms.get(i + 1)`: RED in both sentries
   (run on the earlier test version, before the separate generator; the
   `test result:` line was cut off by a `head -4` in the command; two
   `panicked` lines show the two failures):

       the_slope_table_returns_the_bits_of_the_search_k2 ... ball_6: p_sq=8.855684790470681e0 k_sq=1.298882080509379e2 q_lo=8.878870781882057e0: got Some(9.0), want Some(8.997802734375)
       the_fast_path_returns_the_bits_of_the_search_k0 ... ball_6: p_sq=0e0 k_sq=2.2250738585072014e-308 q_lo=8.999999999999998e0: got Some(9.0), want Some(8.999999999999998)

After the injections, `command cp -f` from `radial_profile.rs.good`
restored the file; `diff -q` showed no difference, and the sentry ran GREEN.

## Open points

- The lead runs the bit nets (6.1), the job identity check (6.2), G-OPGOLDEN
  and FM1, and the paired timing (6.3). The expected gain (about 1.5 times
  on the search for non-flat tools) is not measured here.
- The memory of each LUT goes from about 32 KB to about 64 KB. A LUT is
  built once for each simulated toolpath, so the total stays small; the
  lead can confirm the peak RSS in the paired run.
- Injection 1 cannot be detected by any input of a real tool (proof above);
  the sentry checks the two orders bin by bin instead.
- No budget estimator counts the LUT size (`rg` over `crates/` finds no
  "32 KB" or LUT entry outside `radial_profile.rs`; `budget/` has none).

## Lead review and gates (2026-12-09)

- The lead read the production diff. The table has one entry for each bin
  `0..n`, made before the sentinel, with the slope expression of the search.
- Job identity (6.2): `IDENTICAL` against `base_e2089b491`, two runs.
- Timing, quiet machine:

| Reading | HEAD | K0 | K0 + K2 |
|---|---|---|---|
| Wall time (lower of two) | 1:45.9 | 1:38.2 | 1:36.8 |
| `simulate_s` | 55.7 | 49.1 | 47.7 |
| `generate_s` | 42.0 | 41.9 | 41.9 |
| Plan simulations | 0.85, 11.4, 16.1 s | 0.81, 8.6, 14.1 s | 0.84, 8.6, 13.6 s |
| Peak RSS | 1.525 GB | 1.523 GB | 1.523 GB |

  The gain of K2 alone is 1.4 s of `simulate_s` (3 %). It is on the two
  finish tiers; the rough has a flat tool and K0 serves it.
- The bit nets of 6.1: all green. FM1: green, as at HEAD. G-OPGOLDEN: red,
  and its log equals the log of HEAD line for line (the thread id and the
  run time removed). `rs_cam_mcp`: green. Format and the full lint: clean.
- `rs_cam_core --lib`: 2930 passed, 8 failed: the same 8 as at HEAD.
- `rs_cam_viz --lib` is not stable on this machine, with no relation to K2:
  the first run stopped at the 50 minute timeout near test 715 of 716
  (`set_memory_budget_changes_the_next_job_and_not_a_running_guard` ran over
  60 s); the second run gave 713 passed and 1 failed
  (`import_model_with_options_matches_the_dialog_p4_8`: "gap.svg ... does
  not have a root node"). That test passes alone, three times of three. It
  reads a file that a parallel test writes. Open point for the operator.
