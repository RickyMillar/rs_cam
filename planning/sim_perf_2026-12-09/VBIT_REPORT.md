# VBIT_TABLE_DESIGN — implementer report (edit stage)

Date: 2026-12-11. HEAD at start: `c571df3fc`. Design: `VBIT_TABLE_DESIGN.md`.

**Status: EDITS COMPLETE. NO CARGO COMMAND RAN.** Another session held the
build lane. Each changed `.rs` file passes `rustfmt --edition 2024 --check`.
Nothing is compiled. Nothing is tested. No injection ran.

## 1. What I built

The simulation reads a V-bit cone exactly. The shape states its radial form;
the table does not guess it.

| File | Lines (new) | Change |
|---|---|---|
| `crates/rs_cam_core/src/tool/mod.rs` | 284-294, 491-497, 952-954 | `pub enum RadialForm { Sampled, Cone { tan_half_angle } }`; the trait method `fn radial_form(&self) -> RadialForm;` with NO default; the `ToolDefinition` delegation to `self.cutter`. |
| `tool/flat.rs`, `tool/ball.rs`, `tool/bullnose.rs` | 75, 91, 135 (+4 each) | `radial_form` returns `Sampled`. |
| `tool/tapered_ball.rs` | 206-212 | `Sampled`, with a doc: the ball part is convex; the cone-part chord error is under 2e-6 mm (design E4). |
| `tool/vbit.rs` | 136-144 | `Cone { tan_half_angle: self.tan_half_angle }`; the doc states that `tip_diameter` is not part of the form. |
| `crates/rs_cam_core/src/stock/radial_profile.rs` | whole file; new test 940-1155 | Private `enum Form { Sampled(Sampled), Cone { tan_half_angle } }`; `pub enum DropModel { Linear(f64), Sqrt(f64) }`; `drop_model()` replaces `max_bin_slope()`; cone arms in `height_at_dist_sq` and `lowest_surface_dist_sq`; test helper `bins()`; new test `the_cone_table_is_the_cone_vbitcone`. |
| `crates/rs_cam_core/src/dexel_stock/stamping.rs` | 21, 804-816, 855-885, 920 | Imports `DropModel`; `SURFACE_SKIP_SAFETY` is `pub(super)`; new `#[inline] fn skip_total`; `SurfaceSkipFloor::new` calls it; the doc gives `16 u M + D(u (64 P² + 4 R²))`. |
| `crates/rs_cam_core/src/dexel_stock/swept_surface_skip_tests.rs` | 13-18, 684-691, 721-737 | K1 prints `drop`, asserts `0 < margin <= 1e-3`, and for `Sqrt(c)` asserts `margin >= SURFACE_SKIP_SAFETY * c * sqrt(u (64 p² + 4 R²))`. `Linear(_) => {}` is a named arm. |
| `crates/rs_cam_core/tests/a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope.rs` | 400-402, 501-580 | The V-bit row gets its own tolerance (the kink alias, section 4). Cases are 5-tuples with `tol`. |
| `crates/rs_cam_core/tests/tool_scale_semantics_pr2.rs` | 219-221 | `DirectlyOverridingCutter::radial_form` delegates to `inner`. |
| NEW `crates/rs_cam_core/tests/a_vbit_cut_meets_the_exact_cone_g_vbitcone.rs` | 1-359 | Three tests: plunge, level groove, sloped groove; each cell must meet the exact cone within `32 * f32::EPSILON`. |
| `crates/rs_cam_core/src/dexel_stock/CLAUDE.md` | 28 | Sentry line for `g_vbitcone` (3931 chars). |
| `crates/rs_cam_core/src/stock/CLAUDE.md` | 3-29 | Invariant "A cone table reads `sqrt(q)/t` exactly; only the shape's `radial_form` decides it." Five lines are shorter to stay under the cap (3995 chars). |

The `Sampled` arm of `from_cutter` is the old code, unchanged, in the same
order. A diff against the original (`radial_profile.rs.orig` in the
scratchpad) confirms it. So no non-V-bit bit can move through the table.

### The cone arm of `lowest_surface_dist_sq`

With `a = k_sq * t²`, after the existing `in_reach` / `nonneg_total` guard:

- `a < 1` and `k_sq > 0`: `(p_sq / (1 - a)).clamp(q_lo, radius_sq)`.
- `a < 1` and `k_sq <= 0` (level, -0, negative, -inf): `q_lo`.
- else (`a >= 1`, NaN, +inf): `radius_sq`.

The code uses a nested `if a < 1.0 { if k_sq > 0.0 .. }`, not `!(a < 1.0)`.
Reason: `clippy::neg_cmp_op_on_partial_ord` is in the default `complexity`
group and the clippy gate runs with `-D warnings`. The NaN path is the same.

## 2. Differences from the design

1. Part a of the table test checks the minimum with a grid of 512 points
   plus a local check (`F(q) <= F(u ± h) + 1e-12`, `h = (u_hi - u_lo) * 1e-6`),
   not 10⁵ points. Reason: 80 000 triples × 10⁵ points is too slow for a
   `--lib` test. The local check catches a wrong stationary point; the grid
   catches a wrong branch.
2. The sloped groove test filters a cell on `sqrt(q*) + ext <= R` (the
   point that sets the cell), not on the cell distance. Reason: the lowest
   point lies ahead of the cell; the cell distance does not tell if the
   sampled table or the rim sets it.
3. The level groove test runs BOTH builds (bare `VBitEndmill` and the
   `build_cutter` wrapper) over all routes. The design named one build.
4. `SURFACE_SKIP_SAFETY` goes from private to `pub(super)`, so that K1 reads
   the same constant (no copy).
5. The tests module of `radial_profile.rs` reads bins only through the
   helper `bins(lut) -> &Sampled` (let-else with `unreachable!`). An `rg`
   check finds no direct `lut.heights` / `lut.inv_step` / `lut.all_bins_flat`.
6. The inner-share floor of part a is 5 % (`inner * 20 >= 4 * 20 000`). A
   python model of the same XorShift64 stream and branch gives
   9 011 of 80 000 = 11.3 %.
7. The nonneg test also asserts `height_at_dist_sq(radius_sq * (1 + 1e-12))`
   is `None` (so the radius test runs before the cone arm; injection I5).

## 3. tip_diameter (operator ruling 2026-12-10)

The simulation reads every V-bit, a flat-tip V-bit included, as the sharp
cone `h = r / t` with the apex at the commanded tip Z. This is the profile
that the old table sampled. Only the sampling error goes away. The doc of
`VBitEndmill::radial_form` states it.

## 4. Derived numbers

All by `python3` (`scratchpad/derive.py`); inputs from the test constants.

| Quantity | Derivation | Value |
|---|---|---|
| Old bin-0 under-read, V20 Ø5.5 | `c R / 256`, `c = 1/tan(10°) = 5.671282`, `R = 2.75` | 0.060922 mm |
| `TOL` of `g_vbitcone` | `32 * f32::EPSILON` | 3.8147e-6 mm |
| V20 rim Z | `Z_TIP + R/t = -16 + 15.596025` | -0.403975 (inside the 32 mm block) |
| Plunge count floor | `floor(π (R - CS)² / CS²)` | 2206 |
| Sweptslope V-bit alias | `REF_STEP (c² - k²) / (2c)`, `REF_STEP = 0.01`, `c = 1/tan 45° = 1`, `k² = 1/3` (`slope.dz` of the case) | 3.3333e-3, plus `TOL` 1e-3 = 4.3333e-3 |
| K1 vbit_60 Ø12.7, len 10 | `P = 16.7326`, `M = 32.9985`, `c = 1.7320508` | new margin 1.9632e-5 (old 2.8080e-10) |
| K1 vbit_60 Ø12.7, len 300 | `P = 306.7326` | new margin 3.5827e-4 (old 9.3364e-8) |
| K1 cap | largest margin × about 2.8 | 1e-3 (stop rule 5) |
| K2 floors | `9 × 200 000`, `9 × 3 × 50 000` | 1 800 000, 1 350 000 |

The `16 u M` slack (about 4.7e-13) is far above the rounding of `margin()`
(about 2e-15), so the K1 `Sqrt` lower bound holds with equal terms.

## 5. Injections (NOT RUN; for the gate stage)

The block is in the module doc of the new test file. Expected results:

| Id | Defect | Red sentry | Expected miss |
|---|---|---|---|
| I1 | `VBitEndmill::radial_form` returns `Sampled` | `g_vbitcone` plunge and grooves; `--lib -- vbitcone` (b) | 0.060922 mm = 15 970 × TOL |
| I2 | cone arm uses `a = k_sq * t` (not `k_sq * t²`) | sloped groove; `vbitcone` (a) | 4.3785e-3 mm = 1148 × TOL |
| I3 | cone arm returns `q_lo` | sloped groove; `vbitcone` (a) | 1.9091e-3 mm = 500 × TOL |
| I4 | `skip_total` uses `Linear(1/t)` for a cone | `--lib -- surface_skip` (K1 bound) | margin under the `Sqrt` floor |
| I5 | cone arm of `height_at_dist_sq` before the radius test | `--lib -- radial_profile` nonneg test | `Some` past the rim |
| I6 | `ToolDefinition::radial_form` returns `Sampled` | `g_vbitcone` wrapper rows; `vbitcone` (b) | 0.060922 mm |

## 6. Tests expected to move

- `--lib -- the_six_cell_loops` (stamping.rs, about :3231-3236): the six
  vbit60 hashes stay at their OLD values by the operator ruling. **This test
  is red until the gate stage.** Open point 1.
- K2 (`radial_profile` tests): the share comments (50.4 %, 84.3 %) have the
  note "re-read at the gate stage". The asserts keep `*5 >= *2` and `*4 >= *3`.
- K1 (`surface_skip`): the vbit_60 margin grows (section 4).
- Sweptslope: the V-bit row tolerance is 4.3333e-3; the other rows keep 1e-3.
- Wanaka / nz_south output with V-bit ops: the stock under a V-bit moves up
  to `cR/256` per cell (now exact). Only V-bit cells may move.
- Files that build a V-bit (the "may move" list): `rg -l "VBitEndmill::new|ToolType::VBit"`
  finds 28 files under `src/` and 71 under `tests/`. Only those that
  simulate stock can move. A move in any file without a V-bit is stop rule 5
  of the design.

## 7. Gate list (in order)

1. Compile: `--lib` and `--test a_vbit_cut_meets_the_exact_cone_g_vbitcone`.
2. `--lib -- radial_profile`.
3. `--lib -- surface_skip`.
4. `--test a_vbit_cut_meets_the_exact_cone_g_vbitcone`.
5. Injections I1 to I6 (each red, then restore).
6. `--test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`.
7. `--test tool_scale_semantics_pr2`.
8. `--lib -- the_six_cell_loops`: expect the vbit60 rows red; re-pin by the
   lead's method (open point 1).
9. `--test a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth` and the other
   E7 tests of the design.
10. viz `--lib` and mcp.
11. clippy (full lint command).

## 8. Compile risks

- `radial_profile.rs` tests: the glob `use super::*` must reach the private
  `Form` / `Sampled`; explicit imports in the new test fn
  (`crate::compute::cutter::build_cutter`, `crate::compute::tool_config::{ToolConfig, ToolId, ToolType}`,
  `crate::feeds::ToolGeometryHint`, `crate::tool::RadialForm`) can overlap
  the glob; the closure `surface` borrows `lut` across the loop; the
  `.unwrap()` in the closure needs the module's `unwrap_used` expect.
- `stamping.rs`: the `DropModel` import; `pub(super)` on the const.
- `swept_surface_skip_tests.rs`: the path
  `crate::dexel_stock::stamping::SURFACE_SKIP_SAFETY` (it is a descendant of
  `dexel_stock`, so `pub(super)` reaches it).
- Shape files: the `super::RadialForm` path.
- `tool_scale_semantics_pr2.rs`: `rs_cam_core::tool::RadialForm` must be
  public from `tool`.
- New test: the `rs_cam_core::tool::ToolDefinition` export; the argument
  type of `cut_table`; arrays of `(&str, &dyn MillingCutter)`; `as usize`
  casts; `format!` of `&f64`.
- Sweptslope: the 5-tuple destructure `tol: &f64` and `*tol`.
- Clippy: `float_cmp` on `assert_eq!` of bits (bits are `u64`, so none
  expected); `manual_range_contains` (avoided with `contains`).

## 9. Breaks

- `RadialProfileLUT::max_bin_slope()` is deleted. `drop_model()` replaces it.
  `rg` found no caller outside `stamping.rs`.
- `MillingCutter` gains a required method `radial_form`. Each implementor
  outside the crate must add it (in the repo: only
  `tool_scale_semantics_pr2.rs`).

## 10. Open points

1. The method to prove the six new vbit60 hashes of `the_six_cell_loops`
   (the lead decides).
2. The K2 share comments: re-read the printed shares at the gate stage.
3. If clippy fires on an item in section 8, the fix is local; no design
   change is expected.

---

# Compile-and-gate stage (2026-12-11)

Each cargo command ran as `CARGO_LANE_SLOTS=1 timeout >=2400 scripts/cargo_lane.sh .. -j 4`
(viz: `-j 2 -- --test-threads 2`). Logs: `/tmp/claude-1001/s/707812270604/scratchpad/v_*.log`.

## G1. Changes in this stage

- `stamping.rs`, one compile fix: the test cutter `SampledVBit` needs
  `chip_geometry` (a required trait method). No other compile or lint error.
- `stamping.rs`, new test `the_exact_cone_cuts_no_deeper_than_the_old_table_vbitcone`
  (tie d) with the test cutter `SampledVBit` (a `VBitEndmill` that returns
  `RadialForm::Sampled`, so the table is the old sampled table). It replays
  the six-cell script on `vbit60` with the exact and the old table and
  compares each segment end. `replay_on_grid` now hashes the new helper
  `replay_grid` (same bits; the pins of the other rows prove it).
- `stamping.rs`: the six `vbit60` pins re-pinned (G3), with a doc paragraph.
- `radial_profile.rs`: the K2 share comments now hold the read values
  (80.2 % lowest table, `tapered_ball_1_7deg`, 160 458 / 200 000; 90.8 %
  total, 1 634 802 / 1 800 000). I read them with a temporary `eprintln!`
  and removed it (the file is equal to the copy before the print, apart
  from the two comments).
- The cone arm of `lowest_surface_dist_sq` uses nested `if` (edit stage), so
  `neg_cmp_op_on_partial_ord` does not fire.

## G2. Gate results (verbatim `test result:` lines)

| # | Gate | Result |
|---|---|---|
| 1-2 | `--lib -- radial_profile` (compile + K0/K2/nonneg/vbitcone a,b) | `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 2976 filtered out; finished in 1.55s` |
| 3 | `--lib -- surface_skip` (K1) | `test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 2972 filtered out; finished in 29.12s` |
| 3b | `--lib -- vbitcone` (table test + direction test) | `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 2979 filtered out; finished in 0.69s` |
| 4 | `--test a_vbit_cut_meets_the_exact_cone_g_vbitcone` | `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.86s` |
| 5 | Injections I1-I6 | each red (G4) |
| 6 | `--test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| 6b | `--test a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope` | `test result: ok. 0 passed; 0 failed; 2 ignored` (instruments; same as the base log) |
| 7 | `--test tool_scale_semantics_pr2` | `test result: ok. 8 passed; 0 failed; 0 ignored` |
| 8 | `--lib -- the_six_cell_loops` before the re-pin | `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2980 filtered out; finished in 0.45s` (only the six `vbit60` rows) |
| 8b | the same test after the re-pin | green inside the whole `--lib` run (row 10) |
| 9 | `--test swept_stamping_s1` | `test result: ok. 9 passed; 0 failed; 1 ignored` |
| 9 | `--test band_stamping_determinism_s3` | `test result: ok. 5 passed; 0 failed; 0 ignored` |
| 9 | `--test sim_prefix_memo_s5` (cutter digests) | `test result: ok. 21 passed; 0 failed; 0 ignored` |
| 9 | `--test rest_stock_identity_g_restres` | `test result: ok. 7 passed; 0 failed; 0 ignored` |
| 9 | `--test the_simulation_meets_the_swept_volume_g_simscan` | `test result: ok. 0 passed; 0 failed; 9 ignored` (instruments; same as the base log) |
| 9 | `--test a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan` | `test result: ok. 5 passed; 0 failed; 0 ignored` |
| 9 | `--test a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth` | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| 9 | `--test a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer` | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| 9 | `--test a_v_pass_ladder_starts_at_the_wood_under_the_v_p35h` | `test result: ok. 1 passed; 0 failed; 0 ignored` |
| 9 | `--test vcarve_cuts_nothing_outside_the_outline_g_vcarvelead` | `test result: ok. 2 passed; 0 failed; 0 ignored` |
| 9 | `--test inlay_pocket_and_plug_fit_g_inlaysplit` | `test result: ok. 5 passed; 0 failed; 0 ignored` |
| 9 | `--test chamfer_bevel_sits_on_the_edge_g_chamferside` | `test result: ok. 2 passed; 0 failed; 0 ignored` |
| 9 | `--test a_step_chamfer_stops_short_of_a_wall_chamferclear` | `test result: ok. 0 passed; 0 failed; 0 ignored` (the file is `#![cfg(feature = "step")]`; not on in this run) |
| 9 | `--test one_body_for_every_reader_p22_0c` | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| 9 | `--test rapid_replay_shipped_gcode_s1` | `test result: ok. 7 passed; 0 failed; 1 ignored` |
| 9 | `--test every_op_keeps_its_toolpath_g_opgolden` | `test result: FAILED. 0 passed; 1 failed; 1 ignored` — known red: the 36 change lines are IDENTICAL (sorted `diff`) to `~/.cache/rs_cam_simperf/base_nets/every_op_keeps_its_toolpath_g_opgolden.log` |
| 9 | `--test perf_golden_sim_metrics` | `test result: FAILED. 3 passed; 2 failed; 0 ignored` — known red (FULL_GATE_TRIAGE rows 311-312, KNOWN_REDS row 24): 35 + 38 = 73 field lines, the counts of CEILING_REPORT.md:262. The file builds no V-bit (`rg -i vbit` finds nothing). The lead holds the base values; the 73 lines are in `scratchpad/pg_new.txt`. |
| 9 | `--test folder_maps_name_real_files_f140` | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| 10 | core `--lib` whole | `test result: FAILED. 2958 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 162.43s` — the 8 names are exactly `core_lib_red_at_head.txt` (sorted `diff`: equal) |
| 11 | `rs_cam_viz --lib` | `test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 58.56s` |
| 11 | `rs_cam_mcp` | `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.24s` (and the doc-test binary: 0 tests) |
| 11 | `rs_cam_cli` | all binaries ok; the main: `test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.05s` |
| 12 | full clippy (`--workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -- -D warnings`) | rc=0, no warning (only the dependency future-incompat note for `nom`, `quick-xml`) |
| 13 | `rustfmt --edition 2024 --check` | each of the 12 changed or new `.rs` files: ok |
| 14 | folder `CLAUDE.md` | `stock/CLAUDE.md` 3995 chars; `dexel_stock/CLAUDE.md` 3931 chars |

## G3. The six vbit60 pins (lead ties a-d)

Old -> new (from the run of row 8):

- `vbit60/{nomip,mip}/{on_grid,on_band}`: 2591068941031782879 -> 11577088503861643689
- `vbit60/{nomip,mip}/with_metrics`: 3269415557503514673 -> 4711893419058981478

**(a) The cross-check of the test.** The test asserts each of 18 rows against
its pin; the pins encode two equalities for each shape: the four grid rows
(`on_grid`, `on_band`, mip off and on) have one hash, and the two
`with_metrics` rows have one hash. The new vbit60 readings keep both: the
four grid rows read 11577088503861643689, the two metric rows read
4711893419058981478. HOLDS.

**(b) Non-V-bit rows.** The failure lists only the rows that differ; it
listed the six `vbit60` rows and no `flat6` or `ball6` row. After the
re-pin the test is green in the whole `--lib` run, with the 12 `flat6` /
`ball6` pins unchanged. HOLDS.

**(c) The analytic cone.** Row 4 green; I1-I6 each red (G4). HOLDS.

**(d) Direction and size.** Bound for vbit60 (Ø6, 60°): `c R / (4 sqrt(LUT_SAMPLES))`
= `(1/tan 30°) × 3 / 256` = 2.0297e-2 mm (`LUT_SAMPLES = 4096`,
radial_profile.rs:18). Noise: `8 × f32::EPSILON × 8` = 7.629e-6 mm (f32
storage at the 8 mm stock top). Measured (test output, both mip modes):

    vbitcone direction air_skip=false: shift in [0e0, 1.621246337890625e-5], 988 ends moved, bound 2.029747040119778e-2, noise 7.62939453125e-6
    vbitcone direction air_skip=true: shift in [0e0, 1.621246337890625e-5], 988 ends moved, bound 2.029747040119778e-2, noise 7.62939453125e-6

No segment end is deeper (the lowest shift is 0). The largest rise is
1.62e-5 mm, under the bound. The rise is much smaller than the bound
because a cell centre of the 0.25 mm grid seldom lies in bin 0
(`r < R/64 = 0.047 mm`). HOLDS. The test stays in the tree as a sentry.

## G4. Injections (each restored with `command cp -f`; `cmp` equal after)

| Id | Defect | Sentry | Result |
|---|---|---|---|
| I1 | `VBitEndmill::radial_form` -> `Sampled` | `--test g_vbitcone` | `test result: FAILED. 0 passed; 3 failed`; e.g. plunge: "130 cells leave the exact cone by more than 3.814697265625e-6 mm", first cell -4.512e-6 mm; level groove 2520 cells |
| I6 | `ToolDefinition::radial_form` -> `Sampled` | `--test g_vbitcone` | `test result: FAILED. 0 passed; 3 failed`; only the `build_cutter` rows (65 plunge cells, 1260 groove cells) |
| I2 | cone arm `a = k_sq * t` | `--test g_vbitcone` | `test result: FAILED. 2 passed; 1 failed`; sloped: 17708 cells, first +1.309e-1 mm |
| I3 | cone arm returns `q_lo` | `--test g_vbitcone` | `test result: FAILED. 2 passed; 1 failed`; sloped: 17708 cells, first +2.329e-1 mm |
| I4 | `skip_total` Sqrt arm -> linear form | `--lib -- surface_skip` | `test result: FAILED. 8 passed; 1 failed`; "vbit_60: the cone margin 2.8140156871359068e-11 is under its drop term 1.9631547631423684e-5" |
| I5 | cone arm before the radius test | `--lib -- radial_profile` | `test result: FAILED. 4 passed; 1 failed`; "vbit_60: the table answers past the cutter radius" |

The misses printed for I1 are the first listed cells, not the largest. The
section 5 table of the edit stage predicted larger misses near the axis;
the sentry prints only the first cells, so the report does not confirm
those numbers.

## G5. K1 margins (row 3, `--nocapture`)

    K1 margin: ball_6 drop=Linear(21.333333333333332) len=10 mm margin=2.181e-10 mm
    K1 margin: ball_6 drop=Linear(21.333333333333332) len=300 mm margin=1.116e-7 mm
    K1 margin: tapered_ball_1_7deg drop=Linear(8.181196063154351) len=10 mm margin=8.402e-11 mm
    K1 margin: tapered_ball_1_7deg drop=Linear(8.181196063154351) len=300 mm margin=4.280e-8 mm
    K1 margin: bullnose_6r1 drop=Linear(12.316053869818814) len=10 mm margin=1.260e-10 mm
    K1 margin: bullnose_6r1 drop=Linear(12.316053869818814) len=300 mm margin=6.444e-8 mm
    K1 margin: vbit_60 drop=Sqrt(1.7320508075688774) len=10 mm margin=1.963e-5 mm
    K1 margin: vbit_60 drop=Sqrt(1.7320508075688774) len=300 mm margin=3.583e-4 mm
    K1 margin: flat_6 drop=Linear(0.0) len=10 mm margin=1.705e-13 mm
    K1 margin: flat_6 drop=Linear(0.0) len=300 mm margin=1.705e-13 mm
    K1 margin: ball_1 drop=Linear(127.9999999999709) len=10 mm margin=8.620e-10 mm
    K1 margin: ball_1 drop=Linear(127.9999999999709) len=300 mm margin=6.587e-7 mm

The vbit_60 values meet the derivation of section 4 (1.9632e-5, 3.5827e-4).
The `Linear` arm is the old expression; the non-V-bit bits are held by the
six-cell pins (b), band determinism, swept stamping and the sim-prefix
digests above.

## G6. Stop rule 5 (no non-V-bit bit moved)

Green: the 12 `flat6`/`ball6` six-cell pins; K0/K2/nonneg for ball, bull
nose, tapered ball and flat (`radial_profile`); K1 for the same shapes
(`surface_skip`); `swept_stamping_s1`; `band_stamping_determinism_s3`;
`sim_prefix_memo_s5`; `rest_stock_identity_g_restres`; both g_sweptslope
binaries; both g_simscan binaries. The two known reds (opgolden,
perf_golden_sim_metrics) hold no V-bit and are unchanged against the base
evidence (G2 row 9). No non-V-bit bit moved.

## G7. Benchmark note for the lead

`planning/fixtures/rivmap100/rivmap100_tiered_finish.toml` has 6 toolpaths.
Only "Project Curve" uses the 20° V-bit (tool id 11, line 451), and it is
`enabled = false` (line 450). The enabled toolpaths use tools 3, 12 and 6
(end mill, tapered balls). Expect IDENTICAL output on the benchmark.

## G8. Open points

1. `a_step_chamfer_stops_short_of_a_wall_chamferclear` needs the `step`
   feature; it did not run (0 tests).
2. The perf_golden values: the lead compares the 73 lines with the base.
3. Wanaka and nz_south V-bit output: the lead runs them.
