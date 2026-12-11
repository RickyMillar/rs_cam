# V-bit flat tip: one truncated cone for every reader (design)

Date: 2026-12-11. HEAD: 4c9c8413d. Author: designer agent (read-only).
Operator ruling (2026-12-11): "many v tips are flat tip. we should fix this".

Marks: [C] read in the code (file:line, function), [M] measured in a campaign
file or computed from repo data by a named script, [I] inferred.

## 1. Recommendation (five lines)

1. Model a V-bit as a truncated cone. The programmed Z (CL Z) is the flat tip face. `h(r) = max(r - r_tip, 0) / t`.
2. `VBitEndmill` owns `tip_radius` (constructor argument, private field). Three free functions in `tool/vbit.rs` own the width, the height and the flank height. Every reader calls them.
3. The stock table gets `RadialForm::Cone { tan_half_angle, tip_radius }`. The read, the lowest point and the K1 margin change. A tip of 0 stays bit-identical by structure, with no branch.
4. The drop cutter gets a disc candidate in `facet_drop` and a disc clamp in `edge_drop`. The push cutter gets a second facet radius vector. The generators (V-carve, chamfer, inlay, edge clear) read the tip through one door.
5. Only two planning fixtures have a non-zero tip (0.3 mm, 20 deg). There the sharp model reads each groove flank `r_tip/t` = 0.8507 mm too high (computed, Evidence E2). So the simulated groove is too narrow. Tip-0 output does not move. Each moved non-zero-tip pin has a proof.

## 2. The decided design

### 2.1 Z reference (D0)

- The CL Z is the lowest face of the tool, the flat tip. A tool-length probe touches the plate with that face [I].
- `feasibility::v_tip_flat` already uses this reference: `cone = (D/2 - tip/2) / tan(half)` (`compute/feasibility.rs:716-745`) [C]. `feeds::geometry::vbit_width_at_depth` uses it too: `tip_d + 2 ap tan` (`feeds/geometry.rs:520-527`) [C].
- No G-code change is necessary. The emitter writes the CL Z, and the CL Z is the flat face [I].

### 2.2 The one owner: `tool/vbit.rs`

```rust
pub struct VBitEndmill {
    pub diameter: f64,
    pub included_angle_deg: f64,
    pub cutting_length: f64,
    pub helix_deg: f64,
    tip_radius: f64,          // private; was `pub tip_diameter`
    half_angle_rad: f64,
    tan_half_angle: f64,
}

impl VBitEndmill {
    /// Refuses `tip_diameter` outside `ToolDimension::VTipDiameter` (`[0, D)`).
    pub fn new(diameter: f64, included_angle_deg: f64, tip_diameter: f64,
               cutting_length: f64) -> Result<Self, ToolGeometryError>;
    pub fn tip_radius(&self) -> f64;
}

/// F075 width owner: the cone radius at height `h` above the flat face.
pub fn vbit_cone_radius_at_height(tan_half_angle: f64, tip_radius: f64, h: f64) -> f64 {
    h * tan_half_angle + tip_radius
}
/// Height owner: the face height at radius `r` (no cap at R; caller caps).
/// The clamp keeps NaN: `if e < 0.0 { 0.0 } else { e }`.
pub fn vbit_height_at_cone_radius(tan_half_angle: f64, tip_radius: f64, r: f64) -> f64 {
    let e = r - tip_radius;
    (if e < 0.0 { 0.0 } else { e }) / tan_half_angle
}
/// Depth owner (generators): the depth at which the cone is `half_width` wide.
/// The same function as above, read as depth. Generators call this name.
pub fn vbit_depth_at_half_width(tan_half_angle: f64, tip_radius: f64, half_width: f64) -> f64 {
    vbit_height_at_cone_radius(tan_half_angle, tip_radius, half_width)
}
```

- `ToolDimension::VTipDiameter` already has the domain `[0, D)` (`tool/domain.rs:208`, `ToolDomain::new(Closed(0.0), Open(diameter_mm))`) [C]. The constructor calls `ToolDimension::VTipDiameter.check(tip_diameter, diameter)`.
- Delete the public field `tip_diameter`. Delete the `0.0` default in `new` (`tool/vbit.rs:62`) [C]. Nobody can change the tip after the constructor.
- `cone_height()` becomes `(R - r_tip) / t` (the flank height). Write it as `(self.radius() - self.tip_radius) / self.tan_half_angle`.
- `height_at_radius(r)`: `None` past `R + 1e-10`, else `vbit_height_at_cone_radius(t, r_tip, r.min(R))`.
- `width_at_height(h)`: `vbit_cone_radius_at_height(t, r_tip, h).min(R)`.
- `chip_geometry`: the radius `axial_doc * t` (`tool/vbit.rs:108`) becomes `vbit_cone_radius_at_height(t, r_tip, axial_doc)`.
- `lookup_diameter_at` and `engagement_radius` follow `width_at_height` [C, `tool/mod.rs:516`].
- `geometry_hint` gives `tip_diameter: 2.0 * self.tip_radius`. `flat_tip_diameter()` gives the same value.
- `radial_form()` gives `RadialForm::Cone { tan_half_angle, tip_radius }`.

### 2.3 Feeds: one width, no second copy

- `ToolGeometryHint::engaged_diameter_at_doc`, the `VBit` arm (`feeds/mod.rs:176-180`), ignores the tip today [C]. Read it from the hint: `2 * vbit_cone_radius_at_height(tan, tip/2, ap)`, clamped as today.
- `feeds::geometry::vbit_width_at_depth` (`feeds/geometry.rs:520-527`) adds `tip_d` by itself [C]. Make it `2 * vbit_cone_radius_at_height(tan, tip_d/2, ap)`. Delete the separate `tip_d +`. Otherwise the code counts the tip two times.
- `feeds/section.rs:258` and `:364` hold a third copy, `tip/2 + depth tan` [C]. Replace both with the owner.
- `compute/feasibility.rs:724`: `cone` reads `(R - tip/2) / tan` by itself [C]. Replace it with the owner (`vbit_height_at_cone_radius(t, tip/2, D/2)`). The text and the threshold do not change.

### 2.4 The stock table: `stock/radial_profile.rs`

```rust
// tool/mod.rs:292
Cone { tan_half_angle: f64, tip_radius: f64 },
// stock/radial_profile.rs:52
Cone { tan_half_angle: f64, tip_radius: f64 },
```

- `from_cutter` (`radial_profile.rs:88-106`) [C]: `nonneg_total` adds `tip_radius >= 0.0 && tip_radius * tip_radius < r_sq`. Both comparisons are false for NaN.
- `height_at_dist_sq`, cone arm (`radial_profile.rs:276`) [C]: `Some(vbit_height_at_cone_radius(t, r_tip, dist_sq.sqrt()))`. The radius test stays before it.
- `lowest_surface_dist_sq`, cone arm (`radial_profile.rs:347-364`) [C]: only the `a < 1.0 && k_sq > 0.0` branch changes.

```rust
let q_star = p_sq / (1.0 - a);
let r_tip_sq = r_tip * r_tip;
let q_star = if q_star < r_tip_sq { r_tip_sq } else { q_star }; // NaN stays NaN
q_star.clamp(q_lo, self.radius_sq)
```

- `drop_model` stays `DropModel::Sqrt(1.0 / t)`. Proof in Evidence E3.
- K1 margin (`dexel_stock/stamping.rs`, `SurfaceSkipFloor::new`, the line `let m = rule.sd.abs() + rule.seg_dd.abs() + h_max;`) [C]: add `+ lut.cone_tip_lift()`. The new method `RadialProfileLUT::cone_tip_lift()` gives `tip_radius / tan_half_angle` for `Form::Cone` and `0.0` for `Form::Sampled`. Proof in Evidence E4. Update the doc term "A cone read has two roundings" to "three roundings, with `M` raised by `r_tip / t`".
- K2 `slope_terms` reads only `Form::Sampled`. No change.
- The two test destructures (`radial_profile.rs:1056`, `stamping.rs:3350`) [C] add `..` or `tip_radius: _`.

### 2.5 The drop cutter: `tool/vbit.rs`

`vertex_drop` is the trait default. It reads `height_at_radius` (`tool/mod.rs:560-568`) [C], so it follows 2.2.

`facet_drop` (`tool/vbit.rs:174-231`) [C]. It keeps two candidates and takes the higher:

- Candidate A, the disc rim (was the apex). `ch = 0`, `r1 = r_tip`, `r2 = 0`.
  - Write `(cc_x, cc_y) = if r_tip > 0.0 && nxy_len > 1e-15 { (cl.x - r_tip*xy_nx, cl.y - r_tip*xy_ny) } else { (cl.x, cl.y) }`.
  - Then `tip_z = cc_z`.
- Candidate B, the rim at R. `cc = cl - R n̂xy`, `tip_z = cc_z - (R - r_tip)/t`.
- The `found` rule does not change in step V4 (Evidence E6): each candidate that lies in the triangle sets `found`. Step V7 takes the `found` rule as a separate step.

`edge_drop` (`tool/vbit.rs:233-363`) [C]. Keep the hyperbola. Do not put a new `L` into it. The slope `dh/dρ = 1/t` does not depend on `r_tip`. So the stationary point is the sharp one, `ccu² = R² m² d² / (L² - R² m²)` with `L = R/t` as today. Three changes:

1. `ch` (the sharp `L`) stays `R/t` for `mu`, `l_sq` and `ccu`. Use a separate local `flank = (R - r_tip)/t` only for the rim contact (`tip_z = cc_z - flank`, `tool/vbit.rs:359`).
2. The disc clamp: after `let ccu = ccu_sq.max(0.0).sqrt();` add
   `let ccu = if d_sq < r_tip_sq { ccu.max((r_tip_sq - d_sq).sqrt()) } else { ccu };`
   With `d < r_tip` the objective is `m u` across the disc. The concave objective therefore has its maximum at the disc boundary or past it.
3. `h_contact = vbit_height_at_cone_radius(tan_a, r_tip, r_contact)` at both sites (`tool/vbit.rs:330`, `:343`).

Do not reroute to `edge_drop_by_profile`. That reroute changes the rounding of every sharp V-bit. The hyperbola with the three edits is one function with one rule.

### 2.6 The push cutter: `surface/pushcutter.rs`

- `vertex_push` and `edge_push_single` read `width_at_height` [C]. They follow 2.2.
- `facet_push` (`pushcutter.rs:428`) reads one radius vector, `(xy_normal_length, normal_length, center_height)` [C]. A truncated cone has two support circles. Add one trait method in `tool/mod.rs`:

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiusVector { pub xy: f64, pub normal: f64, pub center_height: f64 }
/// The support circles of the facet contact. Default: one, from the three methods.
fn facet_radius_vectors(&self) -> (RadiusVector, Option<RadiusVector>);
```

- `VBitEndmill` gives the rim `(R, 0, (R - r_tip)/t)` and `Some((r_tip, 0, 0))` when `r_tip > 0.0`, else `None`.
- `facet_push` runs its body one time for each vector. Move the body into a helper `facet_push_with(fiber, tri, rv)`. Each candidate marks a CL where a point of the tool touches the facet plane. So an extra candidate can only add a correct block [I].
- The query envelope (`pushcutter.rs:80-103`) stays: `r_tip < R` [C].

### 2.7 The generators: one door for the tip

- Add `pub fn vbit_tip_radius(tool_cfg: &ToolConfig) -> f64 { tool_cfg.v_tip_planning_mm() / 2.0 }` in `ops/chamfer.rs`, beside `vbit_half_angle` (`ops/chamfer.rs:140`) [C].
- V-carve (`ops/vcarve.rs`): add `tip_radius: f64` to `VCarveParams`. Replace the two copies of the depth (`vcarve.rs:84-88` in `sample_scan_line`, `:231-235`) [C] with one private `fn depth_at(dist, tan_half, params)` that calls `vbit_depth_at_half_width`, then the `max_depth` clamp. The adapter (`compute/execute/curve_engrave.rs:163`) passes `vbit_tip_radius(ctx.tool_cfg)`.
- Chamfer: `chamfer_depth_mm(w, offset, half, tip_radius) = vbit_depth_at_half_width(tan, tip_radius, w + offset)` (`ops/chamfer.rs:131`) [C]. `ToolDepth::Chamfer` (`compute/catalog/cuts.rs:204`) passes `tip_diameter / 2` from its hint.
- Inlay: the adapter (`curve_engrave.rs:68`) passes `tip_flat: 2.0 * vbit_tip_radius(..)`. Delete the stale comment "`ToolConfig` holds no tip flat" [C]. The wall depth `d / tan_half` (`ops/inlay.rs:331`) becomes `vbit_depth_at_half_width(tan_half, tip_flat/2, d)`. `floor_inset` (`inlay.rs:129`) and the plug (`inlay.rs:399-443`) follow the same owner.
- Edge clear (`compute/edge_clear.rs:90`, `clear_cl_z`) [C]: `z - vbit_depth_at_half_width(tan, r_tip, tip_offset)`. Add `tip_radius` to `EdgeClearProbe`.
- Project Curve: no edit. Its tip Z comes from the cutter drop (`ops/project_curve.rs:653`, `surface_tip_z`) [C], so it follows 2.5.

### 2.8 A tip that is not stated (D12)

- `compute::not_set::tool_facts_not_set` stops every op of a V-bit whose `v_tip_diameter_fact().known()` is `None` (`compute/not_set.rs:98-118`) [C]. So no generated toolpath, and no simulation of a session toolpath, sees an Unknown tip [I].
- `v_tip_planning_mm()` keeps `value_or(0.0)` (`compute/tool_config.rs:879`) [C]. Only readers that run with no toolpath reach the `0.0`: the tool preview and the feeds hint of a tool with no stated tip [I].
- A direct `VBitEndmill::new` must state the tip. The constructor has no default.

## 3. The edit list (steps V1-V8, in order, a gate after each step)

The Evidence sections use the names E1-E9. The steps use V1-V8.

Gate commands use `scripts/cargo_lane.sh` and `timeout`. "Core sentries" means the tool and stock folder sentries in `tool/CLAUDE.md` and `stock/CLAUDE.md`.

| Step | Edit | Files | Gate |
|---|---|---|---|
| V1 | The owner. `new(d, angle, tip_diameter, len)`, private `tip_radius`, `tip_radius()`, delete `pub tip_diameter`. `build_cutter` passes `tool.v_tip_planning_mm()`. Mechanical: every one of the 35 files that call `VBitEndmill::new` passes `0.0`. The 3 test writers pass their tip in the constructor: g_vdepth 0.3, g_layer 0.3, b3 1.0. No formula change in V1. | `tool/vbit.rs:20-77,116-125,433-446`, `compute/cutter.rs:35-45`, 35 call files (`rg -l "VBitEndmill::new"`) | Build. `--lib -- tool::`, the tool sentries. All outputs bit-identical: the sim profile still reads the sharp cone. |
| V2 | The width, height and flank owners (2.2). The feeds (2.3). Feasibility (2.3). | `tool/vbit.rs`, `tool/mod.rs:24`, `feeds/mod.rs:176-180`, `feeds/geometry.rs:520-527`, `feeds/section.rs:250-262,360-370`, `compute/feasibility.rs:716-745` | Add a tip > 0 case to `engaged_diameter_at_doc_matches_lookup_diameter_at_across_shapes` (`feeds/tests.rs`). Run it, `--lib -- feeds`, `--test a_v_tip_flat_is_modelled_or_named_k5_vtipflat`. List every moved pin; each must have a non-zero tip (table T3). |
| V3 | The stock table (2.4). | `tool/mod.rs:288-293`, `stock/radial_profile.rs:48-106,180-198,270-280,339-364,1017-1060`, `dexel_stock/stamping.rs` (`SurfaceSkipFloor::new`, the doc at 840-866, the test at 3350) | `--lib -- radial_profile`, `--lib -- the_six_cell_loops` (the vbit60 hashes do not move), `--test a_vbit_cut_meets_the_exact_cone_g_vbitcone`, `--test a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`, `--test the_simulation_meets_the_swept_volume_g_simscan`, `--lib -- surface_skip`. |
| V4 | The drop cutter (2.5). | `tool/vbit.rs:174-363` | `--lib -- tool::vbit`, `--test edge_drop_matches_the_sampled_profile_g_tierburial`, `--test tool_geometry_hygiene`. |
| V5 | The push cutter (2.6). | `tool/mod.rs` (trait), `tool/vbit.rs`, `surface/pushcutter.rs:428-520` | `--test pushcutter_band_query_g1`, `--lib -- pushcutter`. |
| V6 | The generators (2.7). | `ops/chamfer.rs:115-145`, `ops/vcarve.rs:20-240`, `ops/inlay.rs:125-145,315-335,395-445`, `compute/edge_clear.rs:70-95`, `compute/execute/curve_engrave.rs:50-170,260-270`, `compute/catalog/cuts.rs:195-210` | `--lib -- ops::vcarve ops::chamfer ops::inlay edge_clear catalog`. Tip-0 outputs do not move. |
| V7 | Separate step: the `found` rule of `facet_drop` (Evidence E6). Only the support candidate sets `found`. The support test is `nxy_len * t <= n.z * (1.0 + 1e-12)`. The other candidate only calls `update_z`. | `tool/vbit.rs:174-231` | The V4 gate. This step moves sharp-bit drops where a steep facet had the axis point inside and the rim outside. Report the moves to the lead before V8. |
| V8 | The new sentry (section 4). Update the docs: `tool/CLAUDE.md` (the V-tip line), `stock/CLAUDE.md` ("A cone table reads `sqrt(q)/t` exactly"), the vbit.rs module doc (lines 3-8). | new `tests/a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip.rs` | The sentry is green. Each injection J1-J5 is red. Then the local loop: the folder sentries, `cargo test -p rs_cam_viz -q --lib`, `cargo test -p rs_cam_mcp -q`, clippy. |

## 4. The sentry and the injections

The file is `crates/rs_cam_core/tests/a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip.rs`. Do not use the name `k5_vtipflat`: that file exists.

The tool: D = 6.35, 60 deg, tip 1.0 mm (the order of the Amana 1.0668 row, Evidence T2). The cell is 0.05 mm, smaller than `tip / 4`. Cells sit on a row through the line, as in g_vdepth.

- S1, the level groove. One level pass at the depth 1.5 mm across the stock. For each cell centre at the perpendicular distance `p < R`: the top must equal `tip_z + max(p - r_tip, 0) / t` within the g_vbitcone `TOL` [M, VBIT_REPORT.md section 4: `32 * f32::EPSILON`]. The cells with `p < r_tip` read a flat floor at `tip_z`.
- S2, the ramp. One sloped pass with `k t < 1` (the descent `k = 0.5 / t`). For the cells with `p < r_tip`: the top must equal the minimum over the pass of `z(u) + max(sqrt(p² + u²) - r_tip, 0) / t`. The test finds that minimum by a ternary search to `1e-12`. It does not copy the closed form.
- S3, the drop cutter. (a) A level plane gives `tip_z = plane_z`. (b) A plane of slope `s < 1/t` gives `tip_z = plane_z(CL) + s r_tip`. (c) A plane of slope `s > 1/t` gives `tip_z = plane_z(CL) + s R - (R - r_tip)/t`. (d) A sloped edge inside the disc. Use r_tip 0.5 (tip 1.0), 60 deg, edge slope `m = 0.2`, distance `d = 0.3`, the edge long past `u = ±1`. The expected value is `tip_z = z0 + |m| sqrt(r_tip² - d²)` = `z0 + 0.08`, with `z0` the edge Z at the foot of the perpendicular. Without the disc clamp the code returns the sharp point `u = q d / sqrt(1 - q²)` = 0.0349 and `z0 + 0.00697` [M, `python3` brute force on 2e6 points gives 0.0799998]. A level edge (`m = 0`) cannot show the clamp.
- S4, the V-carve. A strip of half width `w > r_tip` gives the depth `(w - r_tip)/t`. A strip with `w < r_tip` gives no cut below the top.
- S5, tip 0. The vbit60 hashes of `the_six_cell_loops` and g_vbitcone do not move (V3 gate).
- S6, the absolute width. `width_at_height(h) == r_tip + h t` (min R) for 5 heights. One pinned `ToolGeometryHint::engaged_diameter_at_doc` value at tip 1.0, depth 1.0: `2 (0.5 + 1.0 t)`. The parity sentry cannot see an owner fault: both of its sides read the owner.

Injections. Each one must make the named check red:

| Id | Injection | Red |
|---|---|---|
| J1 | `height_at_dist_sq` cone arm reads `dist_sq.sqrt() / t` (the tip ignored) | S1 (the floor has a V) |
| J2 | `lowest_surface_dist_sq` loses the `r_tip_sq` clamp | S2. `SegmentSurface::at` (`dexel_stock/stamping.rs:763-779`) writes `z + h_low` at the returned `q`, so a `q` short of `r_tip²` writes a top above the true floor [C]. |
| J3 | `vbit_cone_radius_at_height` drops `+ tip_radius` | S6 (both values) |
| J4 | `facet_drop` candidate A uses `(cl.x, cl.y)` for `r_tip > 0` | S3 (b) |
| J5 | `edge_drop` loses the disc clamp | S3 (d): `z0 + 0.00697` against `z0 + 0.08` |

## 5. Stop rules

- Stop when a tip-0 hash, golden or pin moves in V1 through V6. Report the test and the value. Do not re-pin it.
- Stop when a pin with a non-zero tip moves and the new value does not match the formula in table T3. Re-pin a moved pin only with its derivation in the commit text.
- Stop when V3 changes `DropModel` or `skip_total` beyond the `cone_tip_lift` term.
- Do not reroute `VBitEndmill::edge_drop` to `edge_drop_by_profile`.
- Do not give `VBitEndmill::new` a default tip, and do not add a setter.
- Do not edit the planning fixtures (`nz_south.toml`, `nz_wanaka_21.toml`). The lead decides the tool name text.
- The tapered ball has the same one-vector `facet_push` gap (its cone region). It is out of scope. Report it; do not fix it here.
- V7 moves sharp-bit output. Do not merge V7 into V4.

## Evidence (for the lead)

### E1. Inventory of the V-bit shape models

| Reader | File:line, function | Today | After |
|---|---|---|---|
| Width | `tool/vbit.rs:24` `vbit_cone_radius_at_height`; `:158` `width_at_height` | sharp [C] | truncated |
| Height | `tool/vbit.rs:127` `height_at_radius` | sharp [C] | truncated |
| Flank height | `tool/vbit.rs:74` `cone_height` | sharp `R/t` [C] | `(R - r_tip)/t` |
| Chip radius | `tool/vbit.rs:108` `chip_geometry` | sharp [C] | truncated |
| LUT diameter | `tool/vbit.rs:154` `lookup_diameter_at` | sharp [C] | truncated |
| Stock table | `stock/radial_profile.rs:276,347` | sharp [C] | truncated |
| Facet drop | `tool/vbit.rs:174` | sharp (apex + rim) [C] | disc + rim |
| Edge drop | `tool/vbit.rs:233` | sharp [C] | disc clamp + shifted height |
| Vertex drop | `tool/mod.rs:560` default | follows `height_at_radius` [C] | follows |
| Push (vertex, edge) | `surface/pushcutter.rs:380,738` | follows `width_at_height` [C] | follows |
| Push (facet) | `surface/pushcutter.rs:428` | one vector (rim) [C] | rim + disc |
| Contact kernel | `stock/contact.rs:155,160,258` | follows `height_at_radius` [C] | follows |
| Body zones | `tool/body.rs:191` | follows `width_at_height` [C] | follows |
| GUI ghost | `rs_cam_viz/src/render/toolpath_render.rs:912` | follows `width_at_height` [C] | follows |
| GUI preview | `rs_cam_viz/src/ui/properties/tool.rs:621` `profile_points` | follows `height_at_radius` [C] | follows |
| Hint RPM diameter | `feeds/mod.rs:176-180` `engaged_diameter_at_doc` | sharp [C] | truncated |
| Hint chip diameter | `feeds/mod.rs:2951-2956` `effective_diameter` via `geometry.rs:520` | flat-aware [C] | owner |
| Section width | `feeds/section.rs:258,364` | flat-aware copy [C] | owner |
| Axial envelope | `feeds/suggest/axial_envelope.rs:90` | flat-aware via `vbit_width_at_depth` [C] | owner |
| Feasibility | `compute/feasibility.rs:724` `v_tip_flat` | flat-aware copy [C] | owner |
| Plunge stress | `tool_load/plunge_stress.rs:30` | None for VBit [C] | no change |
| Map key | `maps/tool_shape_key.rs:62,90` | hashes the tip [C] | no change |
| Sim prefix key | `compute/sim_prefix.rs:676-700` | hint (with tip) + 64 probes [C] | no change |
| V-carve | `ops/vcarve.rs:84-88,231-235` | sharp, two copies [C] | owner |
| Chamfer | `ops/chamfer.rs:131` `chamfer_depth_mm` | sharp [C] | owner |
| Inlay | `ops/inlay.rs:129,142,331,399-443` | mixed: the pitch is flat-aware, the walls are sharp; the adapter passes 0 [C] | owner |
| Edge clear | `compute/edge_clear.rs:90` | sharp [C] | owner |
| Project Curve | `ops/project_curve.rs:653` | follows the drop (sharp) [C] | follows |

So the whole model is MIXED today: the feeds chip path and feasibility read the flat tip; the RPM path, the cutter, the simulation and the generators read a sharp cone [C].

### E2. Tip sizes and the depth error `r_tip / tan(half)`

Script: `python3 -c` with `tip/2/tan(radians(angle/2))`. The tip values come from the TOMLs (scratchpad script `/tmp/claude-1001/s/707812270604/scratchpad/vbits.py`) and from the catalogue JSON [M].

| Source | Tool | Tip mm | Angle | Error mm |
|---|---|---|---|---|
| `planning/rivmap_block_job/nz_south.toml` id 2 (ops 12-15, `project_curve`) | 3.175 mm | 0.3 | 20 | 0.8506922729 |
| `planning/rivmap_block_job/nz_wanaka_21.toml` id 1 (op 9, `project_curve`) | 3.175 mm | 0.3 | 20 | 0.8506922729 |
| all other repo fixtures (rivmap100, wanaka, ux_2d_star, t3b_r10, testpiece_mini) | various | 0 | various | 0 |
| `data/vendor_lut/observations/amana_vgroove_engraving.json` | row | 0.127 | 15 | 0.4823303862 |
| same | row | 0.381 | 120 | 0.1099852263 |
| same | row | 1.0668 | 45 | 1.2877415142 |
| `tests/literature_matrix/cells.toml:339,3647,5009` | cell | 0.1 / 0.1 / 0.2 | 60 | 0.0866025404 / 0.0866025404 / 0.1732050808 |
| `tests/literature_matrix/cells.toml:2503` | cell | 0.2 | 90 | 0.1000000000 |
| `tests/literature_matrix/cells.toml:2962` | cell | 0.1 | 20 | 0.2835640910 |

- VBIT_TABLE_DESIGN.md section 7 states 0.85 for the 0.3 mm tip [M]. That agrees.
- The operator tool library is outside the repo. None of its V-bits states a tip, so D12 stops generation for them [M, read on this machine; no detail copied].
- On the two fixtures the axis depth of a groove on level stock does not change: the flat face cuts to CL Z, as the sharp apex did. On the flanks (`p >= r_tip`) the sharp model reads the wall `r_tip/t` = 0.8507 mm too high (computed from the fixture tip, not a flank measurement). So the simulated groove is too narrow by `tip_d` = 0.3 mm at each depth [I].
- On terrain of slope `s < 1/t`, the drop puts the flat face `s * r_tip` above the sharp apex [I, from 2.5 candidate A].

### E3. Proofs for the stock table

Notation: `t = tan_half_angle`, `c = 1/t`, `g(x) = max(x - r_tip, 0)`, `H(q) = c g(sqrt(q))`.

1. **Read, bit identity at `r_tip = 0`.** `e = s - 0.0` is exactly `s` for every `s`, NaN included. `sqrt` never gives `-0.0` for `q >= +0`. For `s >= 0`, `s < 0.0` is false, so the clamp gives `s`. For NaN, the comparison is false, so it gives NaN. Then `s / t` is the old expression. So the read is bit-identical, and NaN still returns NaN [I, IEEE 754]. Do not use `f64::max`: `NaN.max(0.0)` gives `0.0`.
2. **K1 drop model.** `g` is monotone and 1-Lipschitz. For `0 <= d <= q`: `H(q) - H(q - d) <= c (sqrt(q) - sqrt(q - d)) <= c sqrt(d)`. So `DropModel::Sqrt(c)` is still a valid bound [I].
3. **Lowest point on a sloped move.** `F(u) = -|k| u + c g(sqrt(p² + u²))`. `g` is convex and non-decreasing and `sqrt(p² + u²)` is convex, so `F` is convex in `u`.
   - In the region `q >= r_tip²`, `F` is the sharp-cone function minus `c r_tip`. Its stationary point is the sharp `q* = p² / (1 - a)`, `a = k² t²`.
   - In the region `q < r_tip²`, `F = -|k| u`, strictly decreasing for `k ≠ 0`.
   - If `q* >= r_tip²`, `q*` is the minimum. If `q* < r_tip²`, `F' > 0` at `q = r_tip²` (because `F'` increases and is 0 at `q*`), and `F` decreases before it. So the minimum is at `r_tip²`.
   - So `q_min = max(q*, r_tip²)`, then clamped to `[q_lo, R²]`. The clamp is correct because `F` is convex.
   - `k = 0`: `F` is 0 across the disc. `q_lo` is a minimum, as today. `a >= 1`: `F' < 0` everywhere, so `R²`, as today.
   - Bit identity: `r_tip_sq = 0.0`. `q*` is `>= +0` or NaN. `q* < 0.0` is false, so the result is `q*` [I].

### E4. The K1 rounding term

- The old read `s / t` has two roundings: `u s / t + u r = 2 u r` with `r <= M` (`stamping.rs`, the doc of `SurfaceSkipFloor::new`, item 3) [C].
- The new read has three: `sqrt`, `-`, `/`. Its error is at most `u s / t + u (s - r_tip) / t + u r = 3 u r + u r_tip / t`.
- With `M' = M + r_tip / t` the doc term `6 u M` (three roundings in each of two reads) still covers it.
- `cone_tip_lift()` adds `r_tip / t` to `m`. For `r_tip = 0`: `0.0 / t = +0.0` and `m + 0.0 = m` (`m >= 0`). So the margin is bit-identical [I].
- VBIT_REPORT.md section 4 measured the vbit_60 K1 margins at 1.9632e-5 (len 10) and 3.5827e-4 (len 300) under the cap 1e-3 [M]. The added term is `u * 16 * r_tip / t`. For a 1 mm tip at 60 deg that term is about `1.9e-15` mm [I]. The cap holds.

### E5. Bit identity of the cutter at `r_tip = 0`

- `height_at_radius`: the same argument as E3.1 [I].
- `width_at_height`: `h * t + 0.0`. This equals `h * t` bitwise except for `-0.0`, which becomes `+0.0`. The two compare equal under `==` and under `<` [I].
- `cone_height`: `(R - 0.0) / t` is `R / t` bitwise [I]. `tan_a` in `edge_drop` is `alpha.tan()` with `alpha = half_angle_rad`, the same computation as `tan_half_angle` (`tool/vbit.rs:56,235`) [C].
- `facet_drop` candidate A: the branch `r_tip > 0.0` keeps `(cl.x, cl.y)` [I].
- `edge_drop`: `d_sq < 0.0` is false, so the clamp does not run. `vbit_height_at_cone_radius(t, 0, ρ)` is `ρ / t` (E3.1) [I].
- `facet_radius_vectors`: `None` at `r_tip = 0`, so `facet_push` runs one time, as today [I].
- Generators: `vbit_depth_at_half_width(t, 0, w)` is `w / t` for `w >= 0` (E3.1). V-carve distances are `>= 0` [I]. Chamfer: `w + offset` can be negative only for an invalid input; today the depth is negative there. With the clamp it is 0. State this in the V6 report if a test pins it [I].

### E6. The `found` trap in `facet_drop` (pre-existing)

- Today candidate A (the apex) sets `found` whenever the axis point is in the triangle (`tool/vbit.rs:192-198`) [C]. On a facet steeper than the flank, the true contact is the rim. When the rim point is outside the triangle, `drop_cutter` skips the edges and the vertices (`tool/mod.rs:637-655`) [C]. `tool/CLAUDE.md` names this rule: "a `facet_drop` reports `found` only for a tangency" [C].
- The support test: the plane slope `nxy/nz` against the flank slope `1/t`. When `slope <= 1/t`, the disc rim (or the apex) is the tangency; else the rim at R is.
- This is a sharp-bit defect too. So step V7 is a separate step, with its own report.

### E7. Pins and tests with a non-zero tip (T3)

| Test | Tip | Path | After |
|---|---|---|---|
| `tests/a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth.rs:106` | 0.3 | simulation | The claim is "wood over the tip within one cell (0.2 mm)". The flat face cuts at the tip Z, so the claim holds [I]. Run it. |
| `tests/a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer.rs:247` | 0.3 | simulation | The groove widens by 0.3 mm. A layer number can move. Re-derive from the truncated profile [I]. |
| `feed_explanation_snapshot_b3.rs:1417,1424` | 1.0 | hint + cutter (RPM door) | The RPM diameter grows by `tip` at a given depth. The snapshot text can move [I]. |
| `lut_resolver_census_a6.rs`, `lut_resolver_purposes_a7.rs`, `rubbing_floor_envelope_band_p1.rs` | 0.2 | hint | They move only where they read `engaged_diameter_at_doc` [I]. |
| `_litmatrix_scallop_refuses_flat.rs`, `feeds/tests.rs:1425` | 0.1 | hint | Same rule [I]. |
| `tests/common/k5_cases.rs:83`, `a_v_tip_flat_is_modelled_or_named_k5_vtipflat.rs` | 0.3 | feasibility | The cone formula stays the same through the owner. No move [I]. |
| `a_vbit_row_is_read_at_its_printed_key_b4.rs`, `tests/common/feeds_input.rs:155`, `rs_cam_mcp/src/server.rs:5232` | stated | hint | Run them [I]. |

For each moved feeds pin, the new engaged diameter is `min(D, 2 (r_tip + ap t))`. The old one was `min(D, 2 ap t)` on the RPM path. The proof is that formula at the pinned depth.

### E8. Alternatives that this design rejects

- **Apex Z reference** (the programmed Z is the virtual sharp apex, `r_tip / t` under the flat). It keeps every generator formula. But the tool-length probe touches the flat, and the feasibility rule and the feeds width already use the flat reference [C]. Rejected.
- **`edge_drop_by_profile` for the V-bit.** It is the cleaner owner, but it changes the rounding of every sharp V-bit drop. Rejected under the tip-0 bit-identity requirement. It stays possible as a later step with its own gate.
- **A sampled table for a truncated cone.** The cone is concave in `q`, and a chord table reads under it (VBIT_TABLE, G-VBITCONE) [C, `stamping.rs:3335-3345` doc]. Rejected.
- **A branch `if r_tip == 0.0 { old } else { new }`.** The NaN-preserving clamp gives the old bits by structure, so no branch is necessary.

### E9. Operator questions

1. The design puts the programmed Z at the flat tip face. Do you confirm? The other choice is the virtual sharp apex.
2. Where a V-carve outline or a chamfer is narrower than the tip, the depth is 0 and the tool cuts nothing there. Do you want a finding for that case, or silence?
3. Step V7 (the `found` rule) also moves sharp-bit drops on steep facets near mesh borders. Do you want V7 in this campaign, or as a separate item?
