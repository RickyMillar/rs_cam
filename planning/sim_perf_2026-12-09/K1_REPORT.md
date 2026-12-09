# K1 report: no surface search for a cell that the stamp cannot cut

Base: HEAD `324cd3aff`. Nothing is committed. The lead runs the benchmark and
applies the keep rule (under 3 % on `simulate_s`: do not commit).

## 1. Changed paths

- `crates/rs_cam_core/src/dexel_stock/stamping.rs`: `SurfaceSkip` (`On`,
  `Off`), `SURFACE_SKIP_SAFETY`, `SurfaceSkipFloor` (the per-segment floor
  and the margin derivation in its doc), the `#[cfg(test)]` probe
  `surface_skip_probe`, the short path in `stamp_segment_on_band`, and the
  extra argument `skip`. The existing test caller passes `On`.
- `crates/rs_cam_core/src/dexel_stock/swept.rs`: the extra argument of
  `stamp_chunk` and `stamp_swept_chunk`, the short path in
  `stamp_swept_chunk`, the batch driver passes `On`, the existing one-bin
  test passes `On`, and the declaration of the new test module.
- `crates/rs_cam_core/src/dexel_stock/swept_surface_skip_tests.rs` (new):
  the K1 sentry, a child module of `swept` (`#[path]`), so it reaches the
  private `SweptJob`, `ChunkKind`, `lerp3` and `stamp_chunk`.
- `crates/rs_cam_core/src/dexel_stock/band.rs`: `GridBand::has_level_slot`.
- `crates/rs_cam_core/src/dexel_stock/playback.rs`: the production caller
  passes `SurfaceSkip::On`.
- `crates/rs_cam_core/src/stock/radial_profile.rs`: the field and accessor
  `max_bin_slope` (computed when the table is made, from the same windows
  and the same slope expression as `slope_terms`).

## 2. The design as built

The five decided points of HANDOVER 7.3, with one narrowing (point 1):

1. Per segment (once per chunk or segment, outside the cell loop):
   `SurfaceSkipFloor::new` (`stamping.rs:825`) returns `None` unless
   `skip == On`, `rule.sloped`, `from_high`, `profile_is_nonneg_total()`,
   no blade ring (`blade_ring_core_sq()` is `None` and `core_sq == 0.0`) and
   `!band.has_added_material`. It stores `tip_lo - margin`.
   Per cell: `cannot_cut` (`stamping.rs:919`) is
   `f64::from(conservative_top.next_up()) <= (tip_lo - margin) + h_center`,
   and the caller checks `!band.has_level_slot(idx)`. Cost per cell: one
   addition, one `next_up` (integer operations), one compare, and one read of
   the record (`toolpath_cells.get(idx)`; an empty slice outside a replay).
   **Narrowing:** the test is strict by one `f32` step (`next_up`), not
   `conservative_top <= bound`. Reason: obligation 3 (a zero-length top
   segment). It loses only the cells at exact `f32` equality.
2. Playback kernel (`stamping.rs:1911`): the short path is `return` from the
   visit closure: no `rule.at`, no `cut_cell`. The driver still runs its
   `lower_top` after the closure, as before.
3. Swept kernel (`swept.rs:675` to `744`): on the short path there is no
   `rule.at`; the inert test is `conservative_top <= depth`
   (`reject = depth`); if inert, the inert branch of today runs unchanged;
   else the cell adds `pre_len * cell_area` to both `pre_volume` and
   `post_volume` (or `w * pre_len * cell_area` per bin), the expressions of
   the cut branch with `post_len = pre_len`, and nothing else.
4. `stamp_segment_on_grid` and `stamp_segment_with_metrics` do not change.
5. The margin: section 4.

## 3. Proof obligations

### O1. `h_center` is the height at the squared distance from the cell centre to the same segment as `rule`

- Swept: `rule = SegmentSurface::new(lut, (su, sv, sd), (seg_du, seg_dv,
  seg_dd), from_high)` (`swept.rs:502`) and `swept_coverage(cell_u, cell_v,
  su, sv, seg_du, seg_dv, inv_seg_len_sq, ..)` (`swept.rs:582`) read the
  same `f64` values (the chunk endpoints from `chunk_segment`).
  `h_center = lut_h_with_edge_fallback(lut, center_d_sq)` (`swept.rs:669`).
  With no ring, `swept_coverage` returns the triple of
  `segment_cell_coverage` (`stamping.rs:432`), whose `center_d_sq`
  (`stamping.rs:266`) is the squared distance from the cell centre to the
  point `t_center` of the segment, `t_center` clamped to `[0, 1]`: the
  closest point of the segment, to rounding (the margin, term 1).
- Playback: the same `rule` construction (`stamping.rs:1861`) and the same
  `swept_coverage` call in `coverage_of`. The driver computes
  `h = lut_h_with_edge_fallback(scan.lut, dist_sq)` (`stamping.rs:1329`)
  from the `dist_sq` that `coverage_of` returns, and passes it as
  `CellVisit::Covered { h, .. }`. So the `h` of the closure is the same
  `f64` as the swept kernel's `h_center` for the same cell and segment.
- A ring is excluded, so the ring branch of `swept_coverage` (which
  returns `core_r²`) never feeds the floor.
- `SegmentSurface::at` computes `pu = cell_u - self.su` (`stamping.rs:754`)
  with the same `su` as `segment_cell_coverage` (`stamping.rs:259`), so the
  two read the same `pu`, `pv`.

### O2. `tip_lo` is the attainable minimum in the kernel's own arithmetic

- `segment_tip_low` (`stamping.rs:643`) returns `sd + seg_dd` on a descent
  and `sd` on a climb; its lib test
  `segment_tip_low_is_the_true_floor_of_the_kernels_own_expression`
  (`stamping.rs:3700`) checks that `sd + t * seg_dd >= tip_lo` for every `t`.
  The kernels call it with their own `sd`, `seg_dd`: `swept.rs:472`,
  `stamping.rs:1826` (playback). The floor receives that `tip_lo`.
- The floor is used for two bounds:
  - against the search value `z(x) + h_low` of `at`: `z = sd + (x *
    inv_len) * seg_dd` (`stamping.rs:776`) can go under `tip_lo` by
    rounding, because `x * inv_len` can be about `2u` over 1. The margin
    covers it (term 4).
  - against the projection value `old = depth + h` (`stamping.rs:750`):
    `depth = sd + t_center * seg_dd >= tip_lo` exactly (the lib test),
    so `fl(depth + h_center) >= fl(tip_lo + h_center) >=
    fl(fl(tip_lo - margin) + h_center) = bound` by the monotone rounding.
    `at` returns `old` on every early exit, and `min(s, old)` else.
- The swept kernel's skipped `lower_conservative_top` uses
  `dmax = d_at(bin / bins).max(d_at((bin + 1) / bins))` (`swept.rs:805`).
  `d_at(t)` is `sd`, the literal `ed`, or `sd + t * seg_dd`. On a descent
  the max is the lower `t` of the bin, which is `< 1`, so it is `sd` or
  `sd + t * seg_dd >= tip_lo`; it is never `ed` alone. On a climb the max
  is at least `d_at(lower) >= sd = tip_lo`. So `dmax >= tip_lo`.

### O3. With `surface_f32 > conservative_top` and no level slot, `cut_cell` writes nothing

The short path gives `surface (f64) >= bound >= f64(next_up(conservative_top))`
(section 4), so `f32(surface) >= next_up(conservative_top) >
conservative_top >= ray_top` (monotone rounding; the invariant
`ray_top <= conservative_top` of `cell_can_remove`, `stamping.rs:1036`,
held by every writer of `conservative_top` that I found with `rg`:
`lower_conservative_top` (`stock/dexel.rs:1111`, `band.rs:95`) lowers it
only to an upper bound of a cut that removed everything above it;
`union_interval_at` (`stock/dexel.rs:1064`) raises it to the new ray top;
`lower_conservative_top_no_cut` (`stock/dexel.rs:1126`), called by
`clear_above_at` (`dexel_stock/mod.rs:769`), lowers it to `z` after
`ray_subtract_above(ray, z)`; the span copy (`dexel_stock/mod.rs:557`)
copies rays and bounds together from a grid that holds the invariant;
`compute/stock_carry.rs:205` maps the rays and the bound with the same
`map_z` (`z_offset + z_sign * z`, monotone for `z_sign = +1`), and after a
flip `recompute_conservative_top` (`stock_carry.rs:280`) sets the bound to
the largest ray top of the 3 x 3 neighbourhood, own cell included. The
test-only writers (`band.rs:425`, `tile_mip.rs:285`) are not production.
Read: `cut_cell` (`stamping.rs:972`), `union_cut_height_above`
(`stock/dexel.rs:265`), `sub_sample_levels` (`stock/dexel.rs:340`),
`release_if_level` (`stock/dexel.rs:319`), `ray_blend_above`
(`stock/dexel.rs:118`), `ray_subtract_above` (`stock/dexel.rs:60`),
`ToolpathCell::start` (`stock/dexel.rs:174`), `LevelPool::take`
(`stock/dexel.rs:219`).

- No record, or a record with `base` NaN (an empty ray at the replay
  start): `level = surface`, `f = cover_fraction(mask)`.
  - `f < 1` (partial mask): for each segment `above_lo = max(enter,
    surface) >= surface > exit`, so `seg.exit <= above_lo` and the loop
    `continue`s. No write.
  - `f >= 1` (full mask): `ray_subtract_above(ray, surface)`. A segment is
    removed if `enter >= surface`, truncated if `exit > surface`. Every
    `enter <= exit <= ray_top < surface`. No write. **This is the reason
    for the `next_up` narrowing:** with `<=`, a zero-length top segment
    with `enter == exit == conservative_top == f32(surface)` is removed.
    `DexelGrid::from_bounds` (`stock/dexel.rs:824`) makes one when the
    stock has zero height, and `compute/stock_carry.rs:163/205` can map two
    distinct `f32` ends to one value (`(z_offset + z) as f32` rounds; read,
    not run). The air skip of today
    (`cell_can_remove`) has the same edge, because it tests `<=`.
  - Empty ray: both loops do nothing.
- A record with `base` finite and `slot == NO_SLOT`:
  `union_cut_height_above`: `top = ray.last()?.exit` (empty ray: return
  `None`, no write); `floor = max(first.enter, surface) >= surface > top`;
  `sub_sample_levels(.., cuts = floor < top = false)` with `NO_SLOT`
  returns `None` before `pool.take` (no slot taken, `cell.slot` not
  written). The function returns `(mask == u16::MAX).then_some(surface)`
  without `release_if_level`.
  - partial mask: `None`, `cut_cell` returns. No write.
  - full mask: `Some(surface)`, `f = 1.0`: `ray_subtract_above` as above,
    no write.
  - `cut_cell` writes no first-touch field: `ToolpathCell::start` runs only
    in `begin_toolpath` (`stock/dexel.rs:846`), never in a stamp.
- A record with a level slot: excluded (`has_level_slot`). The levels can
  be above `surface`, so the area mean can change.
- Tally: the playback kernel passes `None`; the swept kernel passes `None`
  because added material is excluded (`tally = band.has_added_material`).
- NaN: `cannot_cut` is false when `conservative_top` or the bound is NaN.
  A NaN inside a ray breaks the invariant `ray_top <= conservative_top`
  itself; the air skip of today rests on the same invariant.

### O4. The swept kernel after the cut

Fields of `StampPartial` that the cut branch touches (`swept.rs:745` to
`862`), on the short path and not inert (also when `conservative_top >
depth`):

- `pre_len` and `post_len`: the cut writes nothing (O3), so
  `ray_material_length` reads the same ray twice: `post_len == pre_len`
  bit for bit. The short path reads `pre_len` from `band.rays[idx]`, the
  same ray that `band.cut_parts(idx)` gives.
- `pre_volume`, `post_volume`: the short path adds `pre_len * cell_area`
  (one bin) or `w * pre_len * cell_area` (each bin with `w > 0`), the
  expressions of the cut branch with `post_len` replaced by the equal
  `pre_len` (`swept.rs:722` to `742` against `swept.rs:780` to `797`).
- `removed_by_slot`: merged only when `tally`; added material is excluded,
  so it is never touched on either path.
- `lower_conservative_top` (so `conservative_top` and `machined`): the cut
  branch lowers to `ub = dmax + h_far` (`swept.rs:800` to `808`) only at
  full coverage. `dmax >= tip_lo` (O2). `h_far = H(min(far², R²))` with
  `far = sqrt(center_d_sq) + cs sqrt(2) / 2`, so `far_sq >= center_d_sq`
  (or both reads are at `R²` for an annular cell), and `h_far >=
  h_center` up to the bin-edge rounding of the table. So `ub >=
  fl(tip_lo + h_center) - (a few ulp) >= bound >= next_up(conservative_top)`
  (the margin covers the ulps), `f32(ub) > conservative_top`, and
  `surface < conservative_top` in `lower_conservative_top` is false. No
  write.
- The engagement block (`swept.rs:825` to `862`): `pre_fresh = above =
  ray_material_length_above(ray, surface)` is `0.0` because every
  `seg.exit <= ray_top < surface` (`stock/dexel.rs:557`), so
  `fresh_enough` is false and `perp_min`, `perp_max` do not change.
  `removed_here = max(pre_len - post_len, 0) = 0.0`, so
  `removed_here > 1e-6` is false and `record_engaged_cell` does not run:
  `engaged_top`, `engaged_low` and `layer` (`layer_mm`) do not change.
- `cells_skipped`: incremented only in the inert branch, which the short
  path runs unchanged when inert. When not inert it is not incremented on
  either path.
- `bbox_cells`, `stamp_skipped`, `degenerate`, `descent`,
  `removed_volume`: set before the cell loop or not by this kernel.
- The inert test: today `reject = min(depth, surface)`. On the short path
  `surface >= bound > conservative_top` in `f64`, so
  `!(top > min(depth, surface)) == (top <= depth)`. `depth` is finite on
  the short path (a finite bound needs finite `sd`, `seg_dd`, and
  `t_center` is a clamp of finite values), so Rust's `f64::min` NaN rule
  does not apply.

### O5. A band with added material

Not proved. Such a band stays on the path of today: `SurfaceSkipFloor::new`
returns `None` when `band.has_added_material`. The sentry
`a_band_with_added_material_takes_no_skip_k1` asserts a count of 0 and
equal bits.

## 4. The margin

Derivation (in the doc of `SurfaceSkipFloor::new`, `stamping.rs:873`).
Inputs: `u = 2^-53`; `L` the planar length of the segment (the chunk in the
swept kernel); `s` the scan radius `R + cs (3/8) sqrt(2)`; `c` the cell
size; `P = L + s + c`; `M = |sd| + |seg_dd| + H(R²)`; `b` the largest bin
slope of the table (`max_bin_slope`, mm per mm² of `dist_sq`).

1. `center_d_sq` is at most `12 u P²` over the true least squared distance.
2. `d_sq` in `at` is at least the true squared distance to its point minus
   `50 u P²` (`p_sq` cancellation `12 u P²`, `dx²` `28 u P²`, sum `5 u P²`,
   the end of the segment through the rounding of `len` `4 u P²`).
3. So `h_low >= h_center - b (62 u P² + 4 u R²) - 6 u M` (the slope over the
   distance error, the rounding of `dist_sq * inv_step`, three roundings of
   each interpolation, also at a bin edge).
4. `z >= tip_lo - 5 u M` on a descent (`x * inv_len` up to `2u` over 1);
   `z >= tip_lo` exactly on a climb.
5. The three sums round by at most `5 u M` together.

Total `u (16 M + b (64 P² + 4 R²))`, times `SURFACE_SKIP_SAFETY = 8.0`.
Why `P` and not a table constant: the cancellation in `p_sq` scales with
`|p|²`, the distance from the segment start, so the margin depends on the
segment length. The floor computes it once per segment from the stored
table slope.

Worst case per shipped shape (test `the_margin_of_each_shipped_shape_k1`,
`sd = 10`, `seg_dd = -2`, `cs = 0.25`):

| Shape | `max_bin_slope` (mm/mm²) | margin, 10 mm | margin, 300 mm |
|---|---|---|---|
| ball D6 | 21.33 (64 / R) | 2.18e-10 mm | 1.12e-7 mm |
| tapered ball D1 7 deg, shank 6 | 8.18 | 8.40e-11 mm | 4.28e-8 mm |
| bull nose D6 r1 | 12.32 | 1.26e-10 mm | 6.44e-8 mm |
| V-bit 12.7 mm 60 deg | 17.46 | 2.81e-10 mm | 9.34e-8 mm |
| flat D6 | 0 | 1.71e-13 mm | 1.71e-13 mm |
| ball D1 | 128 (64 / R) | 8.62e-10 mm | 6.59e-7 mm |

One `f32` step at 10 mm is about 9.5e-7 mm, so even the worst case (a D1
ball on a 300 mm chunk) loses less than one `f32` step of cells. The
hand-over estimate (about 1e-11 mm) was low by one to four orders for long
chunks, because it did not count the `|p|²` growth.

## 5. Test results (quoted)

Sentry, staged run with the short path off (`SurfaceSkip::On => false`):
the identity assertions all held; only the "fired" assertions and the two
tests that need a floor failed:
`test result: FAILED. 1 passed; 4 failed; ...` (the first version, before
the per-tool split). Then with the short path on:

```
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 2953 filtered out; finished in 33.60s
```

Short-path counts (sum over `dz` in {-0.4, -2, -5, +1.5}, `air_skip` on/off,
record on/off; 4 passes of 64 subsegments each):

| Tool | Swept bins=1 | Swept bins=16 | Playback (64 subsegments) |
|---|---|---|---|
| ball_6 | 1 468 662 | 111 018 | 1 101 994 |
| tapered_ball_1_7deg | 1 997 480 | 197 696 | 1 879 646 |
| bullnose_6r1 | 1 458 356 | 97 428 | 807 348 |
| vbit_60 | 8 384 584 | 662 956 | 8 254 430 |
| flat_6 | 905 586 | 89 832 | 452 793 |

Every (tool, dz, kernel, bins, air_skip, record) row fired, except flat +
playback + `air_skip`, which reads 0 by construction (`h_center == 0`, so
the floor is under `tip_lo` and the driver's own air skip takes those cells
first); the sentry asserts that 0. Added material: 0 (asserted). The long
chunk: fired in each kernel and `air_skip` mode (asserted `> 0`).

Finding while writing the sentry: one long single-bin move does not leave a
tight `conservative_top` (it is lowered to the high end of the bin), so the
skip fires only after passes made of short subsegments, as in production.

Injections (run before the `rustfmt` pass and the two lint attributes,
which change no logic; copies under `~/.cache/rs_cam_simperf/k1/`, script `inject.sh`,
logs `inject_*.log`; restored with `command cp -f`, `cmp` printed
`RESTORED`):

- (a) `tip_lo_less_margin = tip_lo + 1e-4`: RED.
  `test result: FAILED. 5 passed; 4 failed; ...`. First failure:
  `ball_6 (6.0, 10.0, 9.3)->(20.0, 13.0, 6.0) past_end below stamp 0 Swept
  air_skip=false record=false: partial 5` (plus the bull nose and flat
  identity nets, and the margin test).
- (a0) margin exactly 0: identity GREEN. `test result: FAILED. 8 passed; 1
  failed; ...`; the one failure is the margin test (`ball_6: margin 0`),
  which asserts `margin > 0`. The margin guards rounding only; the cases do
  not reach a rounding tie.
- (b) `depth` in place of `tip_lo` (the bound plus `depth - tip_lo` per
  cell in both kernels): RED. `test result: FAILED. 4 passed; 5 failed;
  ...`. First failure: `ball_6 (8.0, 12.0, 10.0)->(14.0, 13.1, 3.0)
  past_end below stamp 0 Swept air_skip=false record=false: partial 7`.
- (c) no "no level slot" condition: GREEN. `test result: ok. 9 passed; 0
  failed; ...`. The rerun with `--nocapture` (log `inject_c2.log`) shows
  that the sentry does reach such cells: the counts go up where cells with
  a slot now take the skip (ball_6 Swept bins=1 1 468 662 -> 1 469 012,
  Playback 1 101 994 -> 1 102 344; bullnose_6r1 Swept bins=1
  1 458 356 -> 1 458 428; flat_6 Swept bins=1 905 586 -> 1 465 816,
  Playback 452 793 -> 732 908), and every bit stays equal. A probable
  reason: every level is at or under `conservative_top` (a level starts at
  the ray end, and a full stamp that lowers the bound first sets all 16
  levels to at most its surface), so a floor over `conservative_top`
  changes no level. I did not prove this; the condition stays (open
  point 2).

Bit nets after the change (script `~/.cache/rs_cam_simperf/k1/nets.sh`,
logs `net_*.log`):

```
== lib dexel_stock
test result: ok. 73 passed; 0 failed; 0 ignored; 0 measured; 2889 filtered out; finished in 35.66s
== lib the_six_cell_loops
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2961 filtered out; finished in 0.40s
== a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.57s
== a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.34s
== swept_stamping_s1
test result: ok. 9 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.03s
== band_stamping_determinism_s3
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.60s
== sub_cell_stamping_fa
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
== dexel_stock_z_frame_f024
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.86s
== playback_band_dispatch_s6
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.14s
== sim_trace_sample_rate_g_simmem
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.92s
== stock_changes_apply_to_the_stock_s3
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
== a_helix_inside_the_core_leaves_a_post_g_simcore
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s
== a_split_descent_strikes_like_one_move_g_simcore
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.64s
== rest_stock_identity_g_restres
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
== sim_prefix_memo_s5
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.95s
== a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
== a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
== material_per_segment_s1
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
== added_material_cuts_as_stock_s6
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.71s
```

After the last lint edits (attributes only), the `--lib -- dexel_stock` run
again: `test result: ok. 73 passed; 0 failed; ...; finished in 36.83s`.
After the count check was added to the at-bound test:
`test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 2953 filtered out; finished in 32.97s`
(`-- surface_skip_tests`), and for the edited table file
`--lib -- radial_profile` (K0, K2 and the shape sentries):
`test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2958 filtered out; finished in 1.72s`.
Clippy and the crate format check ran again after that edit: clean.

Format: `rustfmt --edition 2024 --check` clean on every changed file, and
`cargo_lane.sh fmt -p rs_cam_core -- --check` printed no diff. Only my
files changed (`git status --short -- crates/`).

Clippy (`clippy -p rs_cam_core --all-targets --features
heavy-tests,research,test-support -j 4 -- -D warnings`):
`Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 1m 35s`.

Not run: the full `--lib` suite, G-OPGOLDEN, FM1, the job identity check
(6.2) and the benchmark (the lead's).

## 6. The sentry

`dexel_stock/swept_surface_skip_tests.rs`, run with
`cargo test -p rs_cam_core -q --lib -- surface_skip_tests` (about 35 s in a
debug build). Tests:

- `the_surface_skip_changes_no_bit_{ball,tapered_ball,bull_nose,vbit,flat}_k1`:
  per tool, both kernels, `dz` in {-0.4, -2, -5, +1.5} over 16 mm, a pass,
  a pass 1.5 mm beside it, a pass back over the first 0.3 mm higher in the
  other direction, and a diagonal pass; swept at 64 x 1 bin and 4 x 16
  bins, playback at 64 x 1 and 8 x 8 subsegments; `air_skip` on and off; a
  replay record on and off (the record holds level slots from the partly
  cut cells of the earlier passes). Partly covered rims occur on every pass.
- `a_long_chunk_with_a_small_ball_changes_no_bit_k1`: D1 ball, 300 mm
  chunks of 1200 bins.
- `a_band_with_added_material_takes_no_skip_k1`: count 0, equal bits.
- `the_cells_at_the_bound_change_no_bit_k1`: for each tool, a descent, a
  climb and a steep descent; cells past the low end (tight bound), at the
  middle, and on the rim (partial mask); `conservative_top` = ray top = the
  largest `f32` that takes the skip, one `f32` step each side, and the
  middle between the bound and `depth + h_center`. The floor is built from
  the kernels' own move end `lerp3(s, e, 1.0)`. It asserts the floor's
  verdict (below and at: skip; above and the window: no skip), and that
  the kernel's probe count for each value differs from the count for
  "below" by exactly that cell's verdict (the grids differ only in that
  cell), so the kernels take the same decision at the bound, on the rim
  too. A playback cell that the driver's own air skip takes first counts
  as no skip.
- `the_margin_of_each_shipped_shape_k1`: prints the margins of section 4.

Each compare is by bits: every segment (`enter`, `exit`, material) of
every ray, `conservative_top`, `machined`, `has_added_material`, the
record (`base.to_bits()`, `slot`), the pools (`high_water`, `live`,
`bytes`, and the `Debug` text, because `LevelPool` has private fields and
no `PartialEq`; `stock/dexel.rs` is read-only for me), and every field of
every partial of every band (`StampPartial` as 13 `u64` words plus the
`SlotTally` bytes; `PlaybackPartial` as both fields). The probe is a
`#[cfg(test)]` thread-local counter; the tests drive the kernels through
`serial_bands` on the test thread.

## 7. Open points

1. The margin is per segment (it scales with the segment length squared),
   not a table constant; the table stores only `max_bin_slope`. The lead
   decides if that fits the decided design.
2. Injection (c) is green: the "no level slot" condition may be
   unnecessary. A proof would remove one record read per cell. I kept it.
3. O5 (added material) is not proved; such bands take the path of today.
   In the playback kernel the tally is always `None`, so a proof there
   needs only the invariant `ray_top <= conservative_top` after a union
   (`union_interval_at` raises the bound): likely short.
4. The strict `next_up` narrowing also protects against the zero-length
   top segment that the shipped air skip (`cell_can_remove`, `<=`) does not
   guard. That edge in the shipped air skip is outside K1.
5. `dexel_stock/CLAUDE.md` is at its 40-line limit, so I did not add the
   new test file or the sentry name to it. The lead decides where it goes.
6. The sentry takes about 35 s in a debug build (five parallel tool tests
   of about 30 s each).

## 8. Lead review and gates (2026-12-10)

- The lead read the production diff and checked the proof obligations
  against the two kernels. The per-segment margin is accepted: it is a
  derived value, and a larger margin only loses speed. The strict `f32`
  step of the cell test is accepted for the same reason.
- Job identity (6.2): `IDENTICAL` against `base_e2089b491`, two runs
  (G-code, 825 809 cut samples, reports).
- Timing, quiet machine:

| Reading | HEAD | K0 + K2 | K0 + K2 + K1 |
|---|---|---|---|
| Wall time (lower of two) | 1:45.9 | 1:36.8 | 1:20.5 |
| `simulate_s` | 55.7 | 47.7 | 32.3 |
| `generate_s` | 42.0 | 41.9 | 41.0 |
| Plan simulations | 0.85, 11.4, 16.1 s | 0.84, 8.6, 13.6 s | 0.81, 7.1, 9.7 s |
| Peak RSS | 1.525 GB | 1.523 GB | 1.523 GB |

  Keep rule: K1 gives 32 % on `simulate_s` (the bar is 3 %). K1 stays.
- The bit nets of 6.1: all green. `rs_cam_core --lib`: 2939 passed, 8
  failed, the same 8 as at HEAD. `rs_cam_viz --lib`: 714 passed.
  `rs_cam_mcp`: green. Format and the full lint: clean.
- Open, not in K1: injection (c) shows that the "no level slot" condition
  can be more than is necessary; obligation 5 (added material) is not
  proved, so such a band takes the path of e2089b491; the shipped air skip
  has the zero-length-segment edge that section 2 names.
