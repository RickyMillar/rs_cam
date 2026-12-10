# V-bit table defect: design (2026-12-10, HEAD f95e69345)

## 1. Recommendation (five lines)

1. A V-bit table reads the exact cone `sqrt(dist_sq) / tan_half_angle`. It does not read the sampled table. The bin-0 chord error goes to zero. Today it is `c R / 256`: 61 µm on the V20 Ø5.5 and 43 µm on the V60 Ø12.7.
2. The cone gets the closed-form lowest point `q* = p_sq / (1 - k_sq t²)`. K1 reads a per-form drop bound (`c sqrt(dq)` for the cone). No other shape changes one bit.
3. The tapered ball gets NO change. Its concave error is 0.0015 µm. Its ball part is convex, so it errs on the safe side (0.15 to 0.67 µm, T_R3_DESIGN.md:614-633).
4. These items move: the 6 vbit60 hashes in `the_six_cell_loops`, the K1 margin cap, the V-bit tolerance row of the sweptslope sentry, and the V-bit cases of K0/K2. The wanaka and nz_south V-bit simulation output also moves. The rivmap100 benchmark, opgolden, perf goldens and FM1 do not move.
5. A new sentry, `g_vbitcone`, compares a plunge, a level groove and a sloped groove with the analytic cone at the f32 bound. The old table misses that bound by more than 10 000 times.

## 2. Decided design

### 2.1 The form of a shape: one owner, the shape

- File `crates/rs_cam_core/src/tool/mod.rs`. Add the public enum:
  ```rust
  /// The form of the radial profile that the stock table reads (VBIT_TABLE).
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub enum RadialForm {
      /// The table samples `height_at_radius` (every shape but the cone).
      Sampled,
      /// `h(r) = r / tan_half_angle` exactly, for `r <= radius()`.
      Cone { tan_half_angle: f64 },
  }
  ```
- Add the trait method `fn radial_form(&self) -> RadialForm;` to `MillingCutter`, with NO default. The compiler then makes each of the 7 impls answer [C: `rg "impl .*MillingCutter for"`]. They are `FlatEndmill`, `BallEndmill`, `BullNoseEndmill`, `TaperedBallEndmill` (each returns `Sampled`), `VBitEndmill` (returns `Cone { tan_half_angle: self.tan_half_angle }`), `ToolDefinition` (`self.cutter.radial_form()`, beside its `geometry_hint` delegation at tool/mod.rs:958), and the test `DirectlyOverridingCutter` (tests/tool_scale_semantics_pr2.rs:184, `self.inner.radial_form()`).
- Why a trait method and not a match on `geometry_hint()`:
  - `geometry_hint` has a default (`Flat`, tool/mod.rs:611). A new shape then gets no compiler question.
  - `VBit { included_angle, .. }` carries degrees. A table that computes `tan` again does not hold the bits of `self.tan_half_angle` (vbit.rs:56).
  - The method sits beside `height_at_radius`. The shape owns both, so one owner states "this profile is a cone".
  - The owner sentry (section 4) holds the link `Cone` <=> hint `VBit`.

### 2.2 The table: one form for each table

File `crates/rs_cam_core/src/stock/radial_profile.rs`.

- Keep the public fields `radius_sq`, `nonneg_total` and `core_radius_sq` (blade ring) on `RadialProfileLUT`. Move the sampled fields into a private enum:
  ```rust
  enum Form {
      Sampled(Sampled),            // heights, inv_step, all_bins_flat, slope_terms, max_bin_slope
      Cone { tan_half_angle: f64 },
  }
  ```
  A cone table has no bins, so the compiler refuses a bin read on it.
- `from_cutter(cutter, num_samples)` matches on `cutter.radial_form()`:
  - `Sampled`: the code of today (:55-126), unchanged and in the same order.
  - `Cone { t }`: `nonneg_total = t.is_finite() && t > 0.0 && radius_sq.is_finite()`. Build no heights.
- `height_at_dist_sq(dist_sq)`:
  - Keep the first test, `if dist_sq > self.radius_sq { return None; }` (:205). Do NOT use the `R + 1e-10` test of vbit.rs:127. `lut_h_with_edge_fallback` (stamping.rs:618) reads the same comparison.
  - `Sampled`: the code of today (:208-230).
  - `Cone { t }`: `Some(dist_sq.sqrt() / t)`. For `dist_sq <= R²`, `sqrt` is at most `R`, so the `r.min(R)` of vbit.rs:131 does nothing. The value has the bits of `height_at_radius(dist_sq.sqrt())`. `sqrt` and division by `t > 0` are monotone in f64, so `nonneg_total` holds at every query.
- `lowest_surface_dist_sq(p_sq, k_sq, q_lo)`:
  - Keep the `in_reach` and `nonneg_total` test (:264-267).
  - `Sampled`: the code of today (:268-322).
  - `Cone { t }`: the exact cone surface `F(u) = -|k| u + c sqrt(p_sq + u²)` with `c = 1/t`. It is convex in `u`. Its stationary point is `q* = p_sq / (1 - k_sq t²)` when `k_sq t² < 1`. The code:
    ```rust
    let a = k_sq * (t * t);                 // NaN k_sq -> NaN a
    if !(a < 1.0) { return Some(self.radius_sq); } // steeper than the flank, NaN, +inf
    if !(k_sq > 0.0) { return Some(q_lo); }        // level or negative: no lead
    Some((p_sq / (1.0 - a)).clamp(q_lo, self.radius_sq))
    ```
    The order gives the special values of T_R3_DESIGN.md:572-582: NaN `k_sq` gives `radius_sq`, `k_sq <= 0` gives `q_lo`, and `+inf` gives `radius_sq`. A NaN `p_sq` or `q_lo` stops at `in_reach` (`None`).
  - Fix the doc at :257-259. A chord table of a concave `h(q)` reads UNDER the true surface. The cone form ends that error, and the sampled shapes are convex in `q` except for the tapered-ball cone part, which errs by less than 2e-6 mm.
- K1. Delete `pub fn max_bin_slope(&self) -> f64`. Add the public enum and method:
  ```rust
  /// K1: how `height_at_dist_sq` can drop over a change `dq >= 0` of `dist_sq`.
  pub enum DropModel {
      /// Drop <= slope * dq (mm per mm² of `dist_sq`): the largest bin slope.
      Linear(f64),
      /// Drop <= c * sqrt(dq), with c = 1 / tan_half_angle.
      Sqrt(f64),
  }
  pub fn drop_model(&self) -> DropModel
  ```
  - `Sampled`: `DropModel::Linear(self.max_bin_slope)` (the value of today).
  - `Cone { t }`: `DropModel::Sqrt(1.0 / t)`. Proof: `c sqrt(q) - c sqrt(q - d) <= c sqrt(d)` for `0 <= d <= q`.
  - A NaN slope still gives NaN, so the skip never fires.
- `with_blade_ring` (:154) stays outside the form. The core is the body's (tool/body.rs:463, `core_of` at :499), and a `ToolDefinition` V-bit can carry a core. `blade_ring_core_sq` reads the same field for each form. `SegmentSurface::new` (stamping.rs:733) and the `q_lo = p_sq.max(core_sq)` argument (:763) are unchanged.

### 2.3 K1 margin (stamping.rs `SurfaceSkipFloor::new`, :903-905)

Add a private helper in `stamping.rs` and call it in place of the two lines at :903-904:
```rust
fn skip_total(lut: &RadialProfileLUT, u: f64, m: f64, p: f64, r_sq: f64) -> f64 {
    match lut.drop_model() {
        DropModel::Linear(b) => u * (16.0 * m + b * (64.0 * p * p + 4.0 * r_sq)),
        DropModel::Sqrt(c) => u * 16.0 * m + c * (u * (64.0 * p * p + 4.0 * r_sq)).sqrt(),
    }
}
```
The `Linear` arm is the expression of today, so the flat, ball, bull and tapered margins keep their bits. The `Sqrt` arm keeps `16 u M` for the roundings: a cone read has 2 roundings (`sqrt`, `/`) in place of the 3 of an interpolation. Update the doc at stamping.rs:840-866: the term `b (62 u P² + 4 u R²)` becomes "the drop bound of the form over that change of `dist_sq`".

### 2.4 The sim-prefix hash: no change

Do not hash the form in `compute/sim_prefix.rs`. The hint already separates a V-bit from the other shapes, and sentry b holds `Cone` exactly when the hint is `VBit`. A hash of the discriminant for each shape moves every pinned cutter digest, flat and ball included, against stop rule 1.

### 2.5 What does not change

- The tapered ball: `Sampled`. No bit moves (decision, Evidence E4).
- Ball, bull nose, flat: `Sampled`. Their bits stay. Section 5 makes this a stop rule.
- Every reader of the table uses only the public lookups `height_at_dist_sq`, `radius_sq`, `profile_is_nonneg_total`, `blade_ring_core_sq` and `lowest_surface_dist_sq`. The two exceptions read `max_bin_slope` (stamping.rs:903 and swept_surface_skip_tests.rs:719) [C: `rg "max_bin_slope|slope_terms|all_bins_flat|inv_step"` over the crate]. `compute/simulate.rs` names none of the internals.
- `tip_diameter` stays unmodelled (vbit.rs:127 ignores it). See section 7.

## 3. Edit list (in order; gate after each step)

Run every gate as `scripts/cargo_lane.sh test -p rs_cam_core -q <args>`, wrapped in `timeout`.

1. **tool/mod.rs, each shape file, tests/tool_scale_semantics_pr2.rs**: add `RadialForm` and `radial_form()` with no default, and the 7 answers (2.1).
   Gate: `--lib -- tool::` and `--test tool_scale_semantics_pr2`.
2. **stock/radial_profile.rs**: add the `Form` enum, the cone arms of `from_cutter`, `height_at_dist_sq` and `lowest_surface_dist_sq`, and `drop_model()`. Delete `max_bin_slope()` (no legacy path). Fix the doc :257-259. In the tests module:
   - K0 (:524) and K2 (:675): delete the `vbit_60` / `vbit_90` rows. Their reference reads bins that a cone table does not have. Update the comment at :777, which names `vbit_90` as the lowest share, to the new lowest share that the test prints.
   - Keep `vbit_60` and `vbit_90` in the nonneg test (:349). Add one assert for every shape: `height_at_dist_sq(radius_sq * (1.0 + 1e-12))` is `None`.
   - Add `the_cone_table_is_the_cone_vbitcone` (4.1 a, b).
   Gate: `--lib -- radial_profile`.
3. **dexel_stock/stamping.rs**: add the `skip_total` helper with the `DropModel` match (2.3), and update the doc :840-866.
   **dexel_stock/swept_surface_skip_tests.rs**, `the_margin_of_each_shipped_shape_k1` (:690-730):
   - print `drop_model()` in place of `max_bin_slope()`;
   - replace the cap `margin < 1e-5` with `margin <= 1e-3`;
   - add `margin >= 8 * c * sqrt(u * (64 P² + 4 R²))` for the cone row.
   The new derived values for `vbit_60` are 1.96e-5 mm at len 10 and 3.58e-4 mm at len 300 (E5). The cap 1e-3 mm is about 3 times the largest derived value and 1/250 of the 0.25 mm cell of the test.
   Gate: `--lib -- surface_skip`. Every skip-on/off bit comparison must stay green.
4. **stamping.rs `the_six_cell_loops_write_the_bits_they_wrote_before_the_driver` (:3217)**: run it. Only the 6 vbit60 hashes may differ (on_grid, on_band, with_metrics; values at :3231-3236). Re-pin them only after you check all three conditions:
   - step 6 is green;
   - the on_grid and on_band hashes are equal to each other, as today;
   - no flat6 or ball6 hash moved.
   Gate: `--lib -- the_six_cell_loops` and `--lib -- the_air_skip_is_bit_exact_and_not_vacuous`.
5. **tests/a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope.rs**: give each case of `every_route_meets_fine_point_stamps_at_the_interior_cells` its own reference tolerance. The round-tip cases keep `REF_TOL` (0.003). The V-bit row gets `REF_STEP * (c * c - k * k) / (2.0 * c) + TOL`, computed in the test from `c = 1 / tan(45°)` and `k = 1 / sqrt(3)`, with `TOL` = 0.001, the route tolerance of the same file: 3.33e-3 + 1e-3 = 4.33e-3 mm. The first term is the kink alias of the point reference (E6). `TOL` covers the f32 ray and the route. Delete the "LUT error near a cone tip (F12)" clause of the comment at :400-402. The point reference samples the kink of the exact cone at `p = 0`. The old bin-0 parabola rounded that kink off, so the old tolerance passed. (E6)
   Gate: `--test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`.
6. **New sentry** `tests/a_vbit_cut_meets_the_exact_cone_g_vbitcone.rs` (4.1 c, d, e).
   Gate: `--test a_vbit_cut_meets_the_exact_cone_g_vbitcone`. Then do injections I1 to I6 one at a time, with a red result for each, and revert each.
7. (No step. Section 2.4: `compute/sim_prefix.rs` does not change.)
8. **Folder files**: `dexel_stock/CLAUDE.md` gets one line under Sentries (`g_vbitcone`). `stock/CLAUDE.md` gets one invariant line: "A cone table reads `sqrt(q)/t` exactly; only the shape's `radial_form` decides the form."
9. **Final local loop** (each with a reason for green in E7):
   - `--test a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth`
   - `--test the_simulation_meets_the_swept_volume_g_simscan`
   - `--test a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer`
   - `--test a_v_pass_ladder_starts_at_the_wood_under_the_v_p35h`
   - `--test vcarve_cuts_nothing_outside_the_outline_g_vcarvelead`
   - `--test inlay_pocket_and_plug_fit_g_inlaysplit`
   - `--test chamfer_bevel_sits_on_the_edge_g_chamferside`
   - `--test a_step_chamfer_stops_short_of_a_wall_chamferclear`
   - `--test one_body_for_every_reader_p22_0c`
   - `--test rapid_replay_shipped_gcode_s1`
   - `--test every_op_keeps_its_toolpath_g_opgolden`
   - `--test perf_golden_sim_metrics`
   - `--lib` (core)
   - `cargo test -p rs_cam_viz -q --lib`, `cargo test -p rs_cam_mcp -q`
   - the full clippy line of the root `CLAUDE.md`.

## 4. Sentries and injections

### 4.1 What the sentries assert

All values below come from code reads or from a formula. Type no other constant.

a. **Closed form** (lib, radial_profile.rs): for the V20 Ø5.5, V60 Ø12.7 and V90 Ø25.4, and for each of 20 000 seeded triples `(p_sq, k_sq, q_lo)`, `F(u)` at `q = lowest_surface_dist_sq(..)` is at most the minimum of `F` over 10⁵ evenly spaced `u` in the reach, plus `1e-9`. The special values of 2.2 hold exactly. This is the cone version of the K0/K2 rows that step 2 deletes.

b. **The owner** (lib): for every shape in the nonneg list (:349), and for the shipped wrapper `compute::cutter::build_cutter(&cfg)` of a `ToolConfig` with `tool_type: ToolType::VBit`, `diameter: 5.5`, `included_angle: 20.0` (compute/cutter.rs:35-39), `radial_form()` is `Cone` exactly when `geometry_hint()` is `VBit`. `ToolDefinition::radius` delegates to the shape (tool/mod.rs:888-890) [C], so the `None` edge of the wrapper is the edge of the shape. For `Cone`, `height_at_dist_sq(q).to_bits() == height_at_radius(q.sqrt()).to_bits()` for the 4097 values `q = R² i / 4096`.

c. **Plunge** (integration): a V20 Ø5.5, the rivmap100 tool (tools id 11), built TWICE: `VBitEndmill::new(5.5, 20.0, ..)` and `build_cutter(&cfg)` with the `cfg` of b. Each runs the asserts below; this is the shipped path. The Z grid has cell `CS = 0.1` mm, stock top at Z 0, stock bottom at Z -32.
   - The tip is at `Z_TIP = -16.0`. The cone reaches `Z_TIP + R/t = -16 + 15.60 = -0.40` mm at the rim [I: `R/t = 2.75 / tan(10°)`]. That is below the stock top, so every cell of the disc is cut and none keeps the stock top.
   - Stamp one point (`stamp_tool_at`, the `cut_table` table) at tip `(xc + R/128, yc, Z_TIP)`, where `(xc, yc)` is a cell centre.
   - For each cell with `d + CS * 3/8 * sqrt(2) <= R` (all 16 sub-samples inside the disc), the top equals `Z_TIP + d / tan(10°)` within `TOL`. Assert also that the count of such cells is at least `floor(π (R - CS)² / CS²)` [I], so a vacuous set goes red.
   - The cell at `d = R/128` sits at the peak of the bin-0 error.

d. **Level groove** (integration, every route of the sweptslope `ROUTES`): one feed move along +Y at `x = xc + R/128` and `z = Z_TIP`, 10 mm long. For each fully covered cell more than `R` from both ends, the top equals `Z_TIP + p / t` within `TOL`, where `p` is the X distance to the line.

e. **Sloped groove** (integration, every route, both builds of c): the same line at slope `k = 1.0` (descending from `Z_TIP` to `Z_TIP - 10` = -26 mm; the stock bottom -32 lies below it). `k = 1` keeps `c > k` (`c = 1/tan(10°) = 5.67`) and makes the I3 miss large. For each fully covered cell whose lowest point `x_c + k p / sqrt(c² - k²)` lies inside the move, at least `R` from each end, the top equals `z(x_c) + p sqrt(c² - k²)` within `TOL`.

`TOL = Z_MAX * f32::EPSILON as f64`, with `Z_MAX = 32.0`, the power of two above the largest `|z|` of the test (the stock bottom and the end of the sloped groove, at most 32 mm). That gives 3.8e-6 mm. Why the cell centre is the reference:
- One stamp writes one surface for each cell, from the cell centre (`SegmentSurface::at`, stamping.rs:741-784).
- `cut_cell` (stamping.rs:972) writes it to each covered sub-sample.
- A fully covered cell is the mean of 16 equal values, or of the per-sub-sample minimum over stamps on the same line. The stamp whose segment holds the lowest point gives that minimum.
- So the top is the centre value in f32.

### 4.2 Injections (each must go red; revert each)

| # | Injection | Sentry that goes red | Size of the miss |
|---|---|---|---|
| I1 | `VBitEndmill::radial_form` returns `Sampled` (the old table) | c, d, e (at `p = R/128`); b | `c R / 256` = 60.9 µm against `TOL` 3.8e-6 mm, a ratio of 16 000 |
| I2 | the cone arm uses `k_sq * t` in place of `k_sq * (t * t)` | a; e | `q*` is wrong for each `t != 1`; at `t = tan(10°)`, `k = 1` the factor `1 - k² t` replaces `1 - k² t²` |
| I3 | the cone arm of `lowest_surface_dist_sq` returns `q_lo` (it drops the stationary point) | a; e | `p (c - sqrt(c² - k²))` = 0.02148 × (5.6713 - 5.5822) = 1.9e-3 mm at `p = R/128`, `k = 1` [I], about 500 × `TOL` |
| I4 | `DropModel::Sqrt` arm of `skip_total` returns `0.0` | `the_margin_of_each_shipped_shape_k1` (the new lower bound) | margin under the derived value |
| I5 | the cone arm of `height_at_dist_sq` skips the `dist_sq > radius_sq` test | the new `None` assert in the nonneg test (step 2) | `Some` past the edge |
| I6 | `ToolDefinition::radial_form` returns `RadialForm::Sampled` (the wrapper does not delegate) | b; c and e (the `build_cutter` runs) | as I1, 60.9 µm |

## 5. Stop rules

Stop and report to the lead, with no further edit, if one of these occurs:

1. A flat6 or ball6 hash in `the_six_cell_loops` moves. A ball, bull nose, flat or tapered value in any test or golden moves (`LEVEL_PINS` of the sweptslope sentry, opgolden, `perf_golden_*`, FM1). The sampled path must keep its bits.
2. A skip-on/off bit comparison goes red (`--lib -- surface_skip`, `the_air_skip_is_bit_exact_and_not_vacuous`).
3. The new sentry stays green under I1, I2, I3 or I6, or the miss of one of them is under `10 * TOL`. The sentry is then empty.
4. The V-bit row of the sweptslope sentry fails its derived tolerance (step 5). Do not raise the tolerance a second time.
5. The derived K1 cone margin exceeds 1e-3 mm, or the V-bit skip count of `--lib -- surface_skip` falls to zero.
6. An edit reaches `crates/rs_cam_core/src/compute/simulate.rs` or `crates/rs_cam_cli/src/project.rs`. Another agent owns them.
7. A test outside the list in section 3 and E7 goes red on a V-bit value. Report its name and the old and new value. Do not re-pin it without a derivation.

## 6. Bits and goldens that move

- MOVE: the 6 vbit60 hashes in stamping.rs:3231-3236 (re-pin, step 4).
- MOVE: the K1 margin cap (swept_surface_skip_tests.rs:729, step 3).
- MOVE: the V-bit row tolerance of the sweptslope sentry (step 5).
- MOVE: the K0/K2 V-bit rows go to the closed-form sentry (step 2).
- MOVE: the simulation and metric output of every V-bit op in `planning/rivmap_block_job/nz_wanaka_21.toml` (tools 1 and 2), `nz_south.toml` (tools 2 and 3) and `test_data/ux_2d_star.toml`. No test pins these values [C: the crates load `nz_wanaka_21` / `nz_south` only in feeds and finish tests, none of which uses a V-bit stock bit; I].
- MAY MOVE (G-code): a V-bit op whose generation reads the table: the live-link replay (dressup/mod.rs:422, :435), feed optimisation (dressup/feedopt.rs:169), and the project-curve ladder that reads the prior stock. No test pins V-bit G-code text (E7).
- DO NOT MOVE: `rivmap100_tiered_finish` (its V-bit op "Project Curve" is `enabled = false`; the tapered tiers keep their bits), opgolden, `perf_golden_sim_metrics`, `perf_golden_depth_level_geometry`, FM1.

## 7. Open questions

1. `tip_diameter` (vbit.rs:127 ignores it). The wanaka V20 Ø3.175 has a 0.3 mm flat tip. With the tip Z at the flat, the sharp model reads `h = r c` where the real bit reads `max(r - 0.15, 0) c`. So the sharp model leaves up to `0.15 × 5.67 = 0.85` mm too much wood near the axis, and its groove is 0.3 mm too narrow. That error is larger than the defect this design fixes, and it is on the other side. It is a separate item, because it changes the tool model, not the table. The lead decides. `Cone` can take a `flat_r` field later (`h = max(r - flat_r, 0) / t`, with the matching closed form).
2. The cost per lookup (E3) is inferred, not measured. The lead can measure rivmap100 (no V-bit) before and after. The added branch must stay within the noise there.

## Evidence (for the lead)

### E1. The cause [C]

- Table build: `RadialProfileLUT::from_cutter`, radial_profile.rs:55-126. It samples `h(sqrt(i / inv_step))` at uniform `q = r²`, with `LUT_SAMPLES = 4096` (:18), so `Δq = R² / 4096`.
- Lookup: `height_at_dist_sq`, :204-231, linear in `q` (`h0 + frac * (h1 - h0)`, :228).
- V-bit profile: `height_at_radius` = `r.min(R) / tan_half_angle` (vbit.rs:127-133). So `h(q) = c sqrt(q)`, which is concave in `q`. Each chord lies under the curve, so `H <= h`. The simulated surface `tip + H` lies under the true cone. The simulation removes too much (the groove is too deep) and then reports less wood than the real stock has.
- The search `lowest_surface_dist_sq` (:262-323) works on the same chords. Its doc (:257-259) claims "never reads a surface under the true one". That claim is false for a concave `h(q)`.
- Readers (all through `tool::body::cut_table` / `envelope_table`, body.rs:460-475):
  - dexel_stock: stamping.rs:618 (via `lut_h_with_edge_fallback`), :773, :1306, :2659; swept.rs:358, :669, :830; layer_query.rs:88, :226; mod.rs:729; simulation.rs:62, :361, :1069.
  - adaptive3d: level_contour.rs:978, :1020, :1101, :1516; standing.rs:174; clearing.rs:1397; one_pass.rs:366, :448; path.rs:1895.
  - finish/depth_steps.rs:706, :1179, :1227; compute/plan_carve.rs:590; dressup/feedopt.rs:169; dressup/mod.rs:422, :435; stock/collision.rs:790 (envelope); stock/dexel_mesh.rs:855, :917; compute/execute/project_curve_chaining.rs:515 (a flat clearer, test helper); compute/simulate.rs:2641 (not edited).

### E2. The error bound [I, derived]

- Chord error of `c sqrt(q)` on `[a, b]`, with `α = sqrt a` and `β = sqrt b`: the maximum is `c (β - α)² / (4 (α + β))`.
- Bin 0 (`a = 0`, `b = Δq`, `s = sqrt Δq = R/64`): the maximum is `c s / 4 = c R / 256`, at `r = R/128`.
- Bin `j`: the maximum falls as `j^-1.5`. For bin 1 it is `0.01777 c s` = `c R / 3602`.

| Tool (where used) | `c = 1/tan(half)` | bin 0, µm | bin 1, µm | peak `r`, mm |
|---|---|---|---|---|
| V20 Ø5.5 (rivmap100 id 11, disabled; rapid_replay_s1) | 5.6713 | 60.92 | 4.33 | 0.02148 |
| V20 Ø3.175 (wanaka tool 1, nz_south tool 2) | 5.6713 | 35.17 | 2.50 | 0.0124 |
| V60 Ø6.35 (wanaka tool 2, nz_south tool 3) | 1.7321 | 21.48 | 1.53 | 0.0248 |
| V60 Ø12.7 (tests, ux_2d_star) | 1.7321 | 42.96 | 3.05 | 0.04961 |
| V90 Ø6 (ux_2d_star) | 1.0 | 11.72 | 0.83 | 0.02344 |
| V90 Ø25.4 (tests) | 1.0 | 49.61 | 3.53 | 0.09922 |

These values agree with T_R3_DESIGN.md:640-645 (43 µm and 61 µm).

- Real jobs [C]: wanaka (`nz_wanaka_21.toml`) runs "V rivers and lakes" (tool 1) and "Day strip slit V60" / "Engrave day labels V60" (tool 2), all enabled. nz_south uses tools 2 and 3 in enabled toolpaths. rivmap100_tiered_finish has the V-bit op disabled.
- Where the error reaches a cell: only cells with a centre in `r < R/64` of the tip line (0.043 mm for Ø5.5), and a little in bins 1 to 3. On a 0.2 mm grid with the line on a row of centres (`p = 0`, exact), the error does not show. This is why `g_vdepth` (cell 0.2, groove on a row) did not see it.

### E3. The options

| Option | Residual bound | Cost per lookup [I] | Bits that move | K1 | K2 |
|---|---|---|---|---|---|
| (a) exact cone form (chosen) | f64 rounding of `sqrt` and `/` (2 u H) | `sqrt` + `div`, about 20 to 40 cycles, in place of 2 loads and 1 FMA; one predictable branch for every shape | V-bit only | holds with `c sqrt(dq)` (E5) | no bins: the closed form replaces the search; no slope table |
| (b) a table binned in `r`, or a refined first bin | refined bin 0 alone leaves bin 1 at `c R / 3602` (4.3 µm for Ø5.5). Raising `N` cuts the error only as `1/sqrt(N)`: about `N × 3700` for 1 µm | the same as today | V-bit, and every shape if the binning is global | needs a new slope bound for an `r` bin | the slope table must be rebuilt for the new bins |
| (c) a separate exact read only in `SegmentSurface::at` | exact where read | none elsewhere | V-bit | **fails**: `h_center` (table) and `h_low` (exact) would come from two models. T_R3_DESIGN.md:507-511 rejects this mix | n/a |

(b) is rejected for its `j^-1.5` decay and its `1/sqrt(N)` cost. (c) is rejected because two reads of one surface come from two models. (a) has one form for each table, so `h_center` and `h_low` read the same model and the T_R3 objection does not apply.

### E4. The tapered ball: no change [M: T_R3_DESIGN.md]

- The cone part is concave in `q`. Its chord error is `c Δq² / (32 r_c³)`, which is 1.5e-6 mm for D2 5.7° (T_R3:631-633).
- The ball part is convex (`H >= h`, the safe side). Its error is 0.15 µm for D2 and D4, and 0.67 µm for D1 7° (T_R3:614-623).
- So the tapered table errs on the safe side at sub-micron size. A change would move the rivmap100 tier bits (tools 6 and 12, enabled) for no gain. `tapered_tip_lut_error_bounded` (radial_profile.rs:835) already holds it under 1 µm.

### E5. K1 margin values [I, computed from stamping.rs:897-905 and swept_surface_skip_tests.rs:690-730]

Inputs of the test: `sd = 10`, `seg_dd = -12`, `cs = 0.25`, `scan_radius = R + cs * 3/8 * sqrt 2`, `P = len + scan_radius + cs`, `u = 2^-53`, safety 8 (stamping.rs:804). The `vbit_60` Ø12.7 has `c = 1.7321` and `H(R²) = 11.0`, so `M = 33.0`.

| len | P, mm | old margin (`b = c 64/R`), mm | new cone margin, mm |
|---|---|---|---|
| 10 | 16.73 | 2.81e-10 | 1.96e-5 |
| 300 | 306.73 | 9.34e-8 | 3.58e-4 |

- The old cap `< 1e-5` fails at both lengths, so step 3 replaces it.
- Skip loss [I]: a cell keeps its skip unless its stock top lies within the margin (at most 0.36 µm) above the lowest surface. On a 0.25 mm cell that band is 1/700 of a cell. The loss is small and applies only to V-bit moves. The bound `c sqrt(δ)` is sharp near `q = 0`: the error of `center_d_sq` is absolute (`62 u P²`, from cancellation), so a cell near the line can see all of it.

### E6. The sweptslope reference with the exact cone [I]

- The reference stamps points every `REF_STEP = 0.01` mm (a_sloped_move_...:399). Near `p = 0` the exact surface along the move is `-k u + c |u|`, which has a kink with slopes `c - k` and `-(c + k)`.
- A point grid that misses the kink by `δ` reads `min((c - k) δ, (c + k)(s - δ))`. The worst case is `s (c² - k²) / (2 c)`. For V90 and `k = 1/sqrt 3` that is 3.33e-3 mm, which exceeds `REF_TOL = 0.003` (:403).
- The route (exact) then lies under the reference by up to that amount. This is an error of the reference, not of the route.
- The old bin-0 parabola (`H = (c/s) q` for `r < R/64`) rounded the kink off. The comment cited "LUT error near a cone tip (F12: 0.0021 mm)".

### E7. Blast radius: tests that stay green, and why

| Test | Why it stays green |
|---|---|
| `a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth` | tolerance one cell (0.2 mm); the groove sits on a row of centres (`p = 0`, exact in both forms); the off-row case is at half a cell (bin about 16, error under 1 µm) |
| `the_simulation_meets_the_swept_volume_g_simscan` | its `to_bits` compare (:1162) compares routes with each other; both read the same form |
| `sim_prefix_memo_s5` | memo against fresh run; both read the same form |
| `the_air_skip_is_bit_exact_and_not_vacuous`, K1 on/off compares | skip on against skip off, the same form on both sides |
| `a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer` | relative assert `layer <= engaged` with 1e-6; both sides read the table |
| `a_v_pass_ladder_starts_at_the_wood_under_the_v_p35h` | pass count `ceil(1.8 / 0.75) = 3` (:213); a change of up to 61 µm in 1.8 mm keeps 3; floor test has `STEP + SIM_CELL_MM` slack (:228) |
| `engagement_denominator_m3`, `every_op_declares_its_cuts_p29_3`, `every_limit_judges_every_declared_cut_p29_7`, `a_slot_reads_the_force_budget_under_every_op_p29_5` | their `to_bits` pins compare engagement radius and feed values, which come from `width_at_height` and the feeds model, not from the table |
| `ops/project_curve.rs` tests (:919, :1026) | they pin tip Z from the surface and the depth (drop-cutter), not from the table |
| `air_cut_family_calibration_w5bf4` | an instrument; its assertions are weak (:901) and read no V-bit pin |
| `every_op_keeps_its_toolpath_g_opgolden`, `perf_golden_sim_metrics`, `perf_golden_depth_level_geometry`, FM1 sim subset | no V-bit tool (FM1 V-bit sizes 6.35 and 12.7 are in the pre-sim matrix only) |
| vcarve, inlay, chamfer, `rapid_replay_shipped_gcode_s1`, `one_body_for_every_reader_p22_0c` | tolerances of a cell or of 1°; they read the table on both sides or not at all. Run them (step 9); stop rule 7 covers a surprise |
