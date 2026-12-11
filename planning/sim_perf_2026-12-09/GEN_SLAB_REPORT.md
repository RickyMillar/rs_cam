# GEN_SLAB_REPORT: the exact y-slab edge index (GEN-DROPCUTTER-2, Stage 1)

HEAD `07ef4ba37`, 2026-12-12. Implementer stage of `GEN_DROPCUTTER2_DESIGN.md`, Stage 1 only.

**Result: PASS.** The bench is IDENTICAL on two runs, and `job.nc` is byte-equal to `band/wlwin`
and `mesh/lead_01`. `generate_s` falls from 25.26 / 24.80 s to 21.70 / 21.58 s (3.2 to 3.6 s).
Both window limits are met. No gate is red beyond the known HEAD red sets. No proof gap stops the
work. One design proof step gives a wrong reason with a correct result (§3, item 1). One design
injection cannot go red by construction (§6, injection 2).

## 1. Files and lines (end of stage)

`crates/rs_cam_core/src/polygon.rs`:

- `point_in_polygon` (line 1888): it calls `crosses`. The loop and the guard `n < 3` stay as at HEAD.
- `fn crosses` (line 1920): THE crossing predicate. The expression, the operand order and the
  argument order (`pi` = vertex `i`, `pj` = vertex `(i + n - 1) % n`) are those of HEAD. No `mul_add`.
- `RingSlabs` (type doc with the proof: lines 1925-1950; struct: line 1952). `new` at line 1973,
  `slab_of` at line 2069, `contains` at line 2084, `entry_total` (test build only).
- `PolygonSlabs` (line 2113): `new`, `contains` (box reject, exterior parity, no hole parity).
- `IndexedPolygon<'p>` (line 2148): `new`, `contains`.
- Sentry `mod g_raycastslab` (line 3668): the frozen oracle (line 3673), 3 tests (lines 4082, 4101, 4155).

`crates/rs_cam_core/src/geometry/region_set.rs`:

- `slabs: OnceLock<Box<[PolygonSlabs]>>` (line 42). `new` and `from_slice` set `OnceLock::new()`.
- The `Debug` is written by hand (line 45). It prints the text of the old derive.
- `contains` (line 94): `get_or_init`, then `regions.iter().zip(slabs).any(..)`.

`crates/rs_cam_core/src/adaptive3d/path.rs`:

- `rest_ceiling_keeps_doc` (line 573): `Vec<IndexedPolygon>` of `centre_boundary`.
- `tool_reach_cells` (line 624): `Vec<IndexedPolygon>` of the grown reach.
- The boundary clip (lines 1299-1302): `boundary_index` and `reach_index`, built before the row loop.

## 2. Callers and the index

| Caller | Uses the index |
|---|---|
| `RegionSet::contains` (all its callers: scallop `keep_point` / `region_ok`, raster, waterline, the finish ops, `band_kernels.rs:433` per cell) | yes, lazy, one build per set |
| `adaptive3d/path.rs` boundary clip, `boundary.contains_point` | yes (`IndexedPolygon`) |
| `adaptive3d/path.rs` boundary clip, `reach.iter().any(..)` | yes |
| `rest_ceiling_keeps_doc` | yes |
| `tool_reach_cells` | yes |
| `Polygon2::contains_point` and every other direct caller | no (HEAD path) |
| `Polygon2::contains_point_eps` and its callers | no (HEAD path; it calls `contains_point`) |
| `polygon_contains_polygon` (`point_in_polygon`) | no (it calls the shared `crosses`) |

The scallop `RegionSet` is built upstream and passed as `Option<&RegionSet>` (`finish/scallop.rs:1175`,
`research.rs:104`). It is not built per point. `band_kernels.rs:433` builds one set per cell and
then rasters the whole cell against it, so a build serves many queries.

## 3. The proof, checked against the code

Location: the type doc of `RingSlabs` (polygon.rs:1925-1950) and the doc of `crosses`.

1. **NaN y (design 2.3 step 3: wrong reason, correct result).** The design says "both comparisons
   are false for NaN". That is false for an edge with one NaN end: the finite end can compare true,
   so the `!=` clause can be true. The edge still never toggles, because the x term holds the NaN.
   If `pi.y` is NaN, `point.y - pi.y` is NaN. If `pj.y` is NaN, the divisor is NaN. `point.x < NaN`
   is false. The doc of `crosses` states this reason. The sentry case `nan_y` has the NaN at one end
   and a finite end above and below the query y. Injection 6 (the control) puts the NaN-y edges into
   slab 0 and stays green.
2. **The crossing rule.** The y clause is true only if exactly one end is `> point.y`, that is
   `min <= point.y < max` (half-open: the lower end counts). A horizontal edge never toggles.
3. **A point on an edge or a vertex.** The indexed path evaluates the same `crosses` with the same
   arguments on every edge that can toggle, so the boundary answer is the HEAD answer bit for bit.
   The sentry checks every vertex, one ulp on each side of it, edge midpoints, and grid rings with
   integer points on edges.
4. **`slab_of` at slab limits.** For a finite `y`, `slab_of` is non-decreasing: the subtraction of
   the finite `y0`, the product with the finite `inv_h > 0`, `floor`, and the f64 clamp are each
   monotone under IEEE rounding. An overflow of `y - y0` gives an infinity (never a NaN, because
   `y0` and `inv_h` are finite and `inv_h > 0`), and the clamp maps it to an end slab. A point y on a
   slab limit and an edge end on a limit go through the same function, so the result is the same
   integer. With `slab_count = 1`, `slab_of` returns 0 at once. The proof does not read `y0`,
   `inv_h` or the slab count; they change only the speed.
5. **y outside the ring range.** The clamp maps it to slab 0 or the top slab. A finite edge cannot
   toggle there. An edge with an infinite y is in the `wide` list, which every query visits.
6. **Zero height, a subnormal height, no finite y.** `range = 0`, a non-finite `range` or `sum_dy`,
   a non-finite `inv_h`, or `m < 2`: one slab that holds every finite edge (the full ray cast).
   The sentry has `zero_height`, `subnormal` (`m / range` overflows) and `all_nan_y`.
7. **Each edge once.** An edge goes into slabs `slab_of(lo) ..= slab_of(hi)`, with `lo <= hi`, so
   each slab holds it at most one time. The `wide` list and the slabs are disjoint. The parity is a
   XOR, so the visit order changes no bit.
8. **Non-finite point.** A point with a non-finite y takes the full `point_in_polygon`. A NaN or
   infinite x goes through `bbox_may_contain` and `crosses` as at HEAD.
9. **Empty, one-point and two-point rings.** No index (`starts` empty); the query calls
   `point_in_polygon`, which returns false. A ring longer than `u32::MAX` also takes this path.
10. **Holes.** `PolygonSlabs::contains` is the sequence of `contains_point`: the box reject, the
    exterior parity, then `!holes.any(..)`.
11. **The eps variant.** No caller in scope uses `contains_point_eps`. It is unchanged.

## 4. The cache in `RegionSet`

- Built one time, at the first `contains`, with `OnceLock::get_or_init`. The build is serial (no
  rayon) and deterministic (one pass over the regions in order). `OnceLock<Box<[PolygonSlabs]>>`
  is `Send` and `Sync`.
- `RegionSet` has no `&mut self` method, so the regions cannot change after the build.
- `Clone` (derived) copies the `OnceLock` with its content. This is correct, because the clone has
  the same regions. The sentry checks a clone made before and after the build.
- `Debug` is written by hand and prints the text of the old derive (`RegionSet { regions: [..] }`).
  The test `the_region_set_debug_text_has_no_index` pins it. Note: the `bbox_cache` of each
  `Polygon2` shows in that text and changes after the first query, as it did at HEAD.
- `RegionSet` has no `PartialEq`, `Eq`, `Hash` or serde (`rg "impl.*for RegionSet"` finds nothing).
  No fingerprint or memo key can see the cache.

## 5. Benchmark

Build: the profiling build of `gates.sh` lines 9-12. Runs: `BASE=band/wlwin bench.sh
~/.cache/rs_cam_simperf/slab/run_0N`.

| Run | Load (1 min) before | Compare | `job.nc` vs `band/wlwin` | vs `mesh/lead_01` | `generate_s` |
|---|---|---|---|---|---|
| `slab/run_01` | 4.16 | IDENTICAL | equal | equal | 21.70 |
| `slab/run_02` | 7.72 | IDENTICAL | equal | equal | 21.58 |

Saving against `dropc/lead_01` (25.26 s): 3.57 s. Against `dropc/lead_02` (24.80 s): 3.21 s.
The design stop line (under 1.0 s) does not apply. Caution on load: run 1 started at 4.16, a little
above the level of the earlier valid runs (below 4). Run 2 started at 7.72; most of that is run 1
itself (the 1-minute average). The two runs agree within 0.12 s. The saving is 10 times the bench
noise (0.3 to 0.8 s). I count both timings as valid but not idle.

The saving is larger than the design estimate (2.7 s). The design left out the `contains_point`
samples of the tier 1 rings window (0.48 s, parallel) and the after-tier-1 window (0.20 s). Part of
them is probably `RegionSet::contains` too [I, not profiled].

Window walls (from the stage lines of `stdout.log`, script
`/tmp/claude-1001/s/707812270604/scratchpad/slab/win.py`):

| Window | prof2 (design) | `dropc/lead_01` | `dropc/lead_02` | `slab/run_01` | `slab/run_02` | Limit (design) |
|---|---|---|---|---|---|---|
| Z levels (heightmap complete to Z levels computed) | 1.20 | 1.302 | 1.240 | 0.077 | 0.052 | 0.34 |
| tier 0 toolpath (index 4) | 0.14 | 0.139 | 0.143 | 0.019 | 0.020 | - |
| tier 1 toolpath (index 5) | 1.86 | 1.979 | 1.945 | 0.273 | 0.279 | 0.46 |

If the limits are set from the `dropc` runs (1.302 - 0.8 x 1.08 = 0.44 s; 1.979 - 0.8 x 1.75 =
0.58 s), the runs also pass.

## 6. Injections

Each was applied by a script, run with `--lib g_raycastslab`, then restored with `command cp -f`
from my copy and checked with `cmp` (output "restored N" for each).

| # | Injection | Result |
|---|---|---|
| 1 | build: `a..b` in place of `a..=b` (both passes) | red, 3 tests. First: `seed 0 case tiny3 ring 0: RingSlabs false vs oracle true` |
| 2 | `slab_of`: clamp to `slab_count - 2` (design) | **green**, see below |
| 2b | query only: `slab_of(point.y).min(slab_count - 2)` (added) | red, 2 tests. First: `seed 0 case star_unit ring 0: RingSlabs false vs oracle true` |
| 3 | `PolygonSlabs::contains`: no hole test | red, 2 tests. First: `case star_unit_holes: PolygonSlabs true vs oracle false`; RegionSet red at (12.0, 0.0), in the hole of region 1 |
| 4 | `crosses`: `>=` in place of the first `>` | red, 2 tests. First: `case tiny3 ring 0: RingSlabs true vs oracle false` |
| 5 | `RegionSet::contains`: the slabs of region 0 for every region | red: `a_region_set_gives_the_bit_of_the_oracle_any`, by the `debug_assert_eq!` of the hole count in `PolygonSlabs::contains` (polygon.rs:2129) |
| 6 | control: NaN-y edges into slab 0 | green, as required |

Injection 2 cannot go red. `slab_of` is THE one rule, and the build and the query both call it. A
clamp to `slab_count - 2` moves the build and the query together, so the top two slabs merge into
one and the index stays exact. That is the property that the single rule exists to give. Injection
2b breaks the rule in the query only (a second copy of the rule), and it goes red.

## 7. Gates (verbatim result lines)

- New sentry `--lib g_raycastslab` (final tree):
  `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 2998 filtered out; finished in 31.31s`
- `--lib -- polygon`: `test result: ok. 85 passed; 0 failed; 0 ignored; 0 measured; 2916 filtered out; finished in 31.25s`
- `--lib -- region`: `test result: FAILED. 116 passed; 1 failed; 0 ignored; 0 measured; 2884 filtered out; finished in 21.66s`.
  The red test is `adaptive3d::tests::a_fresh_level_cuts_the_band_of_a_sweep_region_p43` (HEAD red set).
- `--lib -- adaptive3d`: `test result: FAILED. 113 passed; 6 failed; 7 ignored; 0 measured; 2875 filtered out; finished in 23.16s`.
  The 6 red tests are the 6 `adaptive3d::` names of the HEAD red set.
- `--lib -- boundary`: `test result: ok. 106 passed; 0 failed; 0 ignored; 0 measured; 2895 filtered out; finished in 7.21s`
- `--test every_op_keeps_its_toolpath_g_opgolden`:
  `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 7.02s`.
  The log is equal to `wldir/gates/opgolden.log` after the thread lines and the time are removed
  (the same 36 change lines, no new one).
- The adaptive3d sentries of `adaptive3d/CLAUDE.md` plus `folder_maps_name_real_files_f140`, one
  run with `--features test-support --no-fail-fast`: 7 binaries `ok` (4, 1, 4, 1, 2, 2, 4 passed),
  and `adaptive3d_emission_byte_parity`:
  `test result: FAILED. 1 passed; 5 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.50s`.
  Its failure text (5 cases, `# moves` lines) is equal to the base logs `full_gate/gate.log`,
  `base23/adaptive3d_emission_byte_parity.log` and `ceiling/gateW3/..` (`diff` empty).
- `folder_maps_name_real_files_f140`: `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- Core `--lib` whole: `test result: FAILED. 2978 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 180.96s`.
  The red set equals `base_nets/core_lib_red_at_head.txt` (`diff` empty).
- `rs_cam_viz --lib -j 2 -- --test-threads 2`: `test result: ok. 735 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 62.11s`
- `rs_cam_mcp`: `test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.35s`
  and `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `rs_cam_cli`: 22 `test result: ok.` lines, no failure.
- Full clippy (`heavy-tests,research,test-support`, `-D warnings`): exit 0 on the second run. Run 1
  found one unfulfilled `clippy::panic` expectation on the sentry module; I removed it. After the
  fix, the sentry and the benchmark ran again on the final tree.
- `rustfmt --edition 2024 --check`: `polygon.rs`, `region_set.rs`, `path.rs` pass. `git status`
  shows no other file changed by rustfmt.
- Folder `CLAUDE.md` files: none edited.

## 8. Differences from the design

1. **The `wide` list.** An edge with an infinite y (and no NaN y) goes into one `wide` list that
   every query visits, not into every slab. The parity is the same (each edge visited once). The
   memory is `<= 3n` slab entries plus `<= n` wide entries, in place of `3n + k x m`. The sentry
   asserts `edges.len() <= 3n + 3` and `edges + wide <= 4n + 3`.
2. **`starts` is `Box<[usize]>`**, not `u32`: with the `wide` list the entry total stays linear,
   but `usize` removes the need for an overflow proof. `edges` stays `u32`; a ring longer than
   `u32::MAX` gets no index (HEAD path).
3. **Slab count.** `m < 2` gives one slab (the design says `max(1, ..)`). A triangle gets
   `floor(3 r / 3 r) = 1` slab.
4. **NaN proof reason** corrected (§3, item 1).
5. **Injection 2** stays green by construction; I added injection 2b (§6).
6. **The `Debug` test** first asserted that the text does not change after a query. The `bbox_cache`
   of `Polygon2` changes it, at HEAD as well. The test now pins the text of the old derive before
   and after the query. This is a fix of my own wrong assertion, not a weaker check of the index.
7. The sentry also asserts that at least 120 rings (over 6 seeds) take more than one slab, so that
   the indexed path, not the one-slab path, carries the result.

## 9. Breaks

- None in a public API. `RegionSet` gains a private field; its two constructors are the only struct
  literals. `RingSlabs`, `PolygonSlabs`, `IndexedPolygon` and `crosses` are new and crate-private.

## 10. Open points

1. Docs: no folder file names the new sentry. A line in `geometry/CLAUDE.md` (Sentries:
   `--lib g_raycastslab`) is for the lead; the file was not in my brief.
2. The sentry takes about 31 s in the test profile (it adds that to core `--lib`). Fewer seeds would
   cut it; I kept 6.
3. The bench timings were not taken on an idle machine (load 4.16 and 7.72 before the runs).
4. Other `contains_point` callers in a grid loop (for example the after-tier-1 window beside
   `clearance_scan`, 0.20 s in prof2) stay on the HEAD path. A later stage can move them to
   `IndexedPolygon`.
