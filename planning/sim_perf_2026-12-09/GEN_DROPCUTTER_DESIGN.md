# GEN_DROPCUTTER_DESIGN — the tapered-ball drop cutter of the scallop steps

HEAD `c96a7013a` (code read 2026-12-11). Read-only design. Marks: [C] read in the code, [M] measured
(campaign file named), [I] inferred. Every saving in this file is **not measured**.

## 1. Recommendation (five lines)

1. Each tapered-ball drop query visits about 380 triangles that pass the existing early-out. On rivmap100, at most 48 (tier 1) or 145 (tier 0) of them can raise the tool [I, script on the fixture mesh, §E4].
2. Add an exact skip by a profile floor: a triangle at XY distance `δ` from the axis cannot raise `cl.z` when `bbox.max.z − L(δ) + slack <= cl.z`. `L` is the cone line of the tool, a lower bound of every contact height.
3. Visit the triangles of the axis cell first (the seed), so `cl.z` sits at the surface before the far triangles come. The result is a strict max over the same set, so the order changes no bit.
4. One loop owner in `surface/dropcutter.rs` serves `point_drop_cutter` and `tier_map::drop_against_candidates`. `MillingCutter::profile_floor` is a required method; only `TaperedBallEndmill` returns a floor.
5. Expected saving: 4.5 to 7 s of the 31.0 s `generate_s` (not measured). The change does not touch a contact formula, so the G-code stays byte-equal.

## 2. The decided design

### 2.1 Rules and owners

| Rule | One owner | File |
|---|---|---|
| Z and XY reach early-out (unchanged, G3) | `drop_cutter_can_contact` | `tool/mod.rs` (line 185) |
| The lower bound of every contact height of a tool | `ProfileFloor` (new) and `MillingCutter::profile_floor` (new, required) | `tool/mod.rs` |
| The tapered-ball cone line | `TaperedBallEndmill::profile_floor` (new) | `tool/tapered_ball.rs` |
| Can a triangle raise `cl`: G3 + floor | `DropEnvelope::can_raise` (new) | `tool/mod.rs` |
| The drop loop over candidates (seed first, then all) | `drop_over_candidates` (new) | `surface/dropcutter.rs` |
| The seed set of a point | `SpatialIndex::cell_triangles_at` (existing, `mesh.rs` line 843) | `mesh.rs` |

No contact formula changes: `facet_drop`, `vertex_drop`, `edge_drop`, `edge_drop_by_profile` and
`height_at_radius` keep every byte. `SpatialIndex` keeps its candidate order.

### 2.2 Types and functions

`tool/mod.rs`, next to `drop_cutter_can_contact`:

```rust
/// A lower bound `L(rho)` of the profile height of every contact that a
/// drop of this tool can find at radius `rho` or more (facet, vertex, edge).
/// `Off`: no bound; the drop loop uses the G3 early-out only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProfileFloor {
    Off,
    /// `L(rho) = rho / tan_alpha + offset`. Linear, increasing; it can be
    /// negative near the axis (then it is weaker than the Z early-out).
    Line { tan_alpha: f64, offset: f64 },
}

impl ProfileFloor {
    #[inline]
    pub fn at(self, rho: f64) -> Option<f64> {
        match self {
            Self::Off => None,
            Self::Line { tan_alpha, offset } => Some(rho / tan_alpha + offset),
        }
    }
}

/// The per-query constants of a drop: hoisted once per CL point, so the
/// loop makes no virtual call per triangle.
#[derive(Debug, Clone, Copy)]
pub struct DropEnvelope {
    radius: f64,
    floor: ProfileFloor,
}

impl DropEnvelope {
    pub fn of<C: MillingCutter + ?Sized>(cutter: &C) -> Self {
        Self { radius: cutter.radius(), floor: cutter.profile_floor() }
    }

    /// `false` proves that a full `drop_cutter` leaves `cl` bit-identical.
    #[inline]
    pub fn can_raise(&self, cl: &CLPoint, tri: &Triangle) -> bool {
        if !drop_cutter_can_contact(cl, tri, self.radius) {
            return false;
        }
        let ProfileFloor::Line { .. } = self.floor else { return true };
        let dx = (tri.bbox.min.x - cl.x).max(cl.x - tri.bbox.max.x).max(0.0);
        let dy = (tri.bbox.min.y - cl.y).max(cl.y - tri.bbox.max.y).max(0.0);
        let delta = ((dx * dx + dy * dy).sqrt() - DROP_CONTACT_SLACK_MM).max(0.0);
        let Some(floor) = self.floor.at(delta) else { return true };
        // NaN anywhere: the comparison is false, nothing is skipped.
        !(tri.bbox.max.z - floor + DROP_CONTACT_SLACK_MM <= cl.z)
    }
}
```

`MillingCutter` gets `fn profile_floor(&self) -> ProfileFloor;` with **no default**. The compiler then
makes every impl state its floor:

- `FlatEndmill`, `BallEndmill`, `BullNoseEndmill`, `VBitEndmill`: `ProfileFloor::Off` (not proved in
  this design; §E3).
- `ToolDefinition` (`tool/mod.rs` line 924): `self.cutter.profile_floor()`.
- `SampledVBit` (test impl, `dexel_stock/stamping.rs` line 3291): `ProfileFloor::Off`.
- `DirectlyOverridingCutter` (`tests/tool_scale_semantics_pr2.rs` line 184): `self.inner.profile_floor()`.
- `ToolDefinition` forwards `facet_drop`, `vertex_drop`, `edge_drop` and `drop_cutter` to the shape
  (`tool/mod.rs` lines 1018-1029) [C], so a wrapped tapered ball runs the contact code that §E3 proves.
- `TaperedBallEndmill`:
  `ProfileFloor::Line { tan_alpha: self.tan_alpha, offset: self.cone_offset() }`.

`surface/dropcutter.rs`:

```rust
/// THE drop loop. `seed` must be a subset of `candidates` (the axis cell).
/// The result is the max over `candidates`; the seed only makes `cl.z`
/// high early, so `can_raise` skips more of the far triangles.
pub(crate) fn drop_over_candidates<C: MillingCutter + ?Sized>(
    cl: &mut CLPoint,
    mesh: &TriangleMesh,
    seed: &[usize],
    candidates: &[usize],
    env: &DropEnvelope,
    cutter: &C,
) {
    for &idx in seed.iter().chain(candidates) {
        let Some(tri) = mesh.faces.get(idx) else { continue };
        if env.can_raise(cl, tri) {
            cutter.drop_cutter(cl, tri);
        }
    }
}
```

- `point_drop_cutter` (line 16): `env = DropEnvelope::of(cutter)`; `seed = index.cell_triangles_at(x, y)`;
  then `index.with_query(x, y, env.radius, |c| drop_over_candidates(&mut cl, mesh, seed, c, &env, cutter))`.
  The query radius stays `cutter.radius()`.
- `maps/tier_map.rs` `drop_against_candidates` (line 638): delete the body. Each caller
  (`reference_drop` line 670, `tier_for` line 710) calls `drop_over_candidates` with
  `seed = index.cell_triangles_at(x, y)`. `tier_for` gets the seed slice as a new argument.
- The default `MillingCutter::drop_cutter` (line 670) keeps its `drop_cutter_can_contact` call. It is the
  door for direct callers (`classify_probe.rs` line 348, tests).

### 2.3 Why the seed is exact (the implementer keeps this as the doc comment)

1. `CLPoint::update_z` writes only when `z > self.z` (`tool/mod.rs` line 57). The final `z` is the max
   of all candidate values; a second visit of a triangle writes nothing.
2. `cell_triangles_at(x, y)` returns the triangles of the cell that holds `(x, y)`, or `&[]` off the grid.
   That cell overlaps the query square at any radius ≥ 0, and a triangle is registered in every cell
   that its bbox overlaps. So the seed is a subset of the query list. The set is the same, so the max is
   the same.
3. `drop_cutter` with `found` skips the edges of that triangle only; that is per triangle, not per order.

## 3. Edit list (in order, a gate after each step)

The lead builds and runs. Every cargo command goes through `scripts/cargo_lane.sh`, with `timeout`.

**Step 0 (lead, no code).** Confirm that the target did not move. Read the tier 1 and tier 0 scallop
step times in the newest benchmark `stdout.log` (method: §E1). Stop if tier 1 "Generating scallop rings"
to "Scallop rings generated" is below 4.5 s. A fresh profile is optional; the command is in §E1.

**Step 1. The loop owner and the seed (no new type, no floor).** Add `drop_over_candidates` in
`surface/dropcutter.rs` with an `envelope_radius: f64` argument in place of `env` and
`drop_cutter_can_contact` in place of `can_raise`. Route `point_drop_cutter` and both tier-map callers
(`reference_drop`, `tier_for`) through it, each with `seed = index.cell_triangles_at(x, y)`. Delete the
body of `tier_map::drop_against_candidates`.
Gate: `--lib surface::dropcutter`; `--lib maps::tier_map`; `--test drop_cutter_off_mesh`;
`--test an_off_grid_query_reads_no_band_perf5`; `--test a_spatial_query_reuses_its_scratch_perf1`;
`--test tier_map_walk_t1`; `--test tier_map_cache_t3`; `--test finish_resolution_policy_pr3`; the profiling
build; `bench.sh` once with `BASE=~/.cache/rs_cam_simperf/band/wlwin`: `IDENTICAL`; `cmp` of `job.nc` with
`~/.cache/rs_cam_simperf/mesh/lead_01/job.nc`: equal. This step proves the order change alone.

**Step 2. The floor.** Add `ProfileFloor`, `DropEnvelope`, the required `MillingCutter::profile_floor`
and every impl (the list in §2.2; `rg -n "impl.*MillingCutter for" crates/` gives 7 impls, all in
`rs_cam_core`; its 8th hit is a doc comment). `TaperedBallEndmill` returns the `Line` at once. `drop_over_candidates` takes
`&DropEnvelope` and calls `can_raise`. Add the unit test in `tool/mod.rs`:
`ProfileFloor::at(r) <= height_at_radius(r2)` for the tapered ball at all `r <= r2 <= shaft_radius()` on
a 1e-3 mm grid, for (2.0, 5.7, 6.0), (4.0, 2.9, 6.0) and (2.0, 5.0, 6.0). Add the sentry and run the
injections (§4).
Gate: the sentry and the unit test; the step 1 tests; `--test tapered_cusp_radius_sentry`;
`--test edge_drop_matches_the_sampled_profile_g_tierburial`; `--test tool_geometry_hygiene`;
`--test tool_scale_semantics_pr2`; `--test one_body_for_every_reader_p22_0c`;
`--test a_scallop_ring_connector_rides_the_surface_g_tierburial`; `--test fed_chords_ride_the_surface_g_tierburial`;
`--test scallop_iso_field_config`; then the full `~/.cache/rs_cam_simperf/gates.sh` with `GOLDEN=golden`
(two bench runs `IDENTICAL` to `band/wlwin`, `job.nc` byte-equal to `mesh/lead_01/job.nc`, the nets with
G-OPGOLDEN and FM1, fmt, core `--lib` (the same 8 red as STATUS), viz `--lib`, mcp, clippy). All core test
targets must compile (the new required method).

**Step 3. Docs.** `tool/CLAUDE.md`: one invariant line ("A drop skip by profile floor reads only
`MillingCutter::profile_floor`; only a proved shape returns a floor") and the sentry name.
`surface/CLAUDE.md`: `drop_over_candidates` is THE drop loop. STATUS: one section with the lead numbers.

Expected saving per step (not measured, from the profile, §E5): step 1 about 0 to 0.3 s (the seed alone
removes some work under the G3 Z early-out); step 2 a further 4.5 to 7 s.

## 4. Sentry and injections

Sentry: `crates/rs_cam_core/tests/the_drop_floor_changes_no_bit_g_dropfloor.rs`.

- A reference loop in the test: `index.with_query` at `cutter.radius()`, `drop_cutter_can_contact`, then
  `drop_cutter`. No seed, no floor (the loop of `point_drop_cutter` at HEAD).
- Meshes: the bumpy surface of `tool/mod.rs` `bumpy_surface` (copied into the test); a steep wall
  (a 70 degree ramp, so the floor test meets `bbox.max.z` well above `cl.z`); and a 12 × 12 mm wavy patch
  at the fixture density (about 13 triangles per mm², a 0.39 mm grid of two triangles per square, about
  1900 triangles), built with `SpatialIndex::build_auto`.
- Cutters: the five of `drop_cutter_early_outs_are_bit_identical`, plus `TaperedBallEndmill` (2.0, 5.7, 6.0)
  and (4.0, 2.9, 6.0), each also wrapped in a `ToolDefinition`.
- Points: a 0.37 mm lattice over each mesh and its rim (at most 2500 points per mesh), plus adversarial points: a CL on a shared vertex
  (`bbox.max.z == cl.z` after the seed), points at XY distance `r_contact` from a vertex and from an edge,
  a point off the mesh, a point off the index grid at the low corner.
- Assert per point: `z.to_bits()` and `contacted` of `point_drop_cutter` equal the reference.
- Assert that the floor fires: for the two fixture tools, count the (point, triangle) pairs where
  `drop_cutter_can_contact` is `true` and `DropEnvelope::can_raise` is `false` at the final `cl`, on the
  fixture-density patch only. The count is above half of the pairs that pass `drop_cutter_can_contact`
  (the fixture terrain gives 0.87 and 0.62, §E4). The bumpy surface (0.25 triangles per mm²) is too coarse
  for this count; on it, assert only that the count is above 0.
- Size: 3 meshes × 14 cutter variants × at most 2500 points × 2 loops. Target below 60 s in a debug build;
  if a first run takes longer, coarsen the lattice and state the change.
- Assert that `DropEnvelope::of(&tool_definition)` has a `Line` floor for a tapered-ball definition.

Injections. Each must go red. The implementer runs each, records the red line, and reverts.

1. `tri.bbox.min.z` in place of `tri.bbox.max.z` in the floor comparison of `can_raise`. Red: bits.
2. `self.floor.at(delta + 0.5)` in place of `at(delta)`. Red: bits.
3. `TaperedBallEndmill::profile_floor` without the offset (`offset: 0.0`). The floor is then 9.07 mm too
   high for (2.0, 5.7, 6.0). Red: bits.
4. `ToolDefinition::profile_floor` returns `ProfileFloor::Off`. Red: the `Line` assertion.

Not counted as an injection: an order change (exact by design); the removal of the Z slack (the red case
is a last-ULP edge overshoot, not certain on the test meshes).

## 5. Stop rules

- Stop and report if step 1 or step 2 gives any benchmark difference or a `job.nc` byte difference. Do not
  re-bless.
- Stop if an injection stays green. Fix the sentry first.
- Stop and report if step 2 saves less than 2.0 s of `generate_s` over two runs at a load below 4. Do not
  add more work (the per-cell bound) in that case.
- Do not change `facet_drop`, `vertex_drop`, `edge_drop`, `edge_drop_by_profile`, `height_at_radius`,
  `SpatialIndex` or its candidate order.
- Do not give a floor to a second shape. The ball, the bull nose and the V-bit need their own proof (§E3).
- Do not add a parallel path, a cache or a table of `h`.
- Stop if `cell_triangles_at` is not a subset of the query list in any test (it must be; §2.3).

## Evidence (for the lead)

### E1. The premise (the profile of 2026-12-10 against HEAD)

Profile: `~/.cache/rs_cam_simperf/gen_prof/perf.data`, `perf record -F 199` at `05d391263`, `generate_s`
44.6 (STATUS, "Generation profile"). The perf header holds no recorded flags (`cmdline : /usr/bin/perf`)
and no call chains (a `-g caller` report prints no tree). Symbols come from `perf report` itself; perf
reads them from the build-id cache. I did not use the saved text files.

Time map: log uptime = perf time − 123379.447 [M, first sample]. Windows from `perf report --no-children
--stdio -n --sort sym --time a,b`, step times from the tracing uptime in `stdout.log` [M].

| Step (log line) | gen_prof (s) | mesh/lead_01 (s) | Change |
|---|---|---|---|
| tier 0 "Generating scallop" → "rings generated" | 11.83 → 13.28 (1.45) | 12.20 → 13.61 (1.41) | none |
| tier 1 decompose complete → "Generating scallop" | 16.73 → 19.64 (2.91) | 16.91 → 19.09 (2.18) | −0.7 |
| tier 1 "Generating scallop" → "rings generated" | 19.64 → 25.21 (5.57) | 19.09 → 24.49 (5.40) | none |
| tier 1 rings → toolpath complete | 25.21 → 27.06 (1.85) | 24.49 → 26.37 (1.89) | none |
| tier 1 toolpath → stay-down done | 27.06 → 46.72 | 26.37 → 34.11 | −11.9 (push cutter, route: done) |

The scallop and drop steps did not move between the profile and HEAD; only the push cutter and the route
phase moved [M]. `route/lead_01`, `route/lead_02` and `mesh/lead_01` agree within 0.5 s [M].

Window profiles [M, perf]:

| Window | Samples | `edge_drop_by_profile` (TB) | TB `drop_cutter` | TB `facet_drop` | `with_query` (point_drop_cutter) | `query_rect_into` |
|---|---|---|---|---|---|---|
| t0 rings [11.83, 13.28] | 5973 | 48.1 % | 18.2 % | 16.1 % | 9.2 % | 5.7 % |
| t1 pre [16.73, 19.64] | 3599 | 47.4 % | 17.4 % | 16.5 % | 8.1 % | 5.5 % |
| t1 rings [19.64, 25.21] | 11454 | 44.8 % | 16.0 % | 15.2 % | 7.6 % | 3.9 % |
| t1 decompose [14.11, 16.73] | 6161 | 14 % (959) | 353 | 315 | — | — |

- t1 rings: 11454 / 199 = 57.6 CPU-s over 5.57 s wall, about 10.3 busy threads of 24 [I].
- The `with_query` symbol is `with_query::<(), point_drop_cutter<dyn MillingCutter>::{closure#0}>`, so the
  per-triangle call into `drop_cutter` is virtual [M, perf symbol]. The t1 pre window runs through the same
  symbol. Its callers in the code: `sample_grid_cell` (`surface/dropcutter.rs` line 570) under
  `batch_sample_grid`, which `batch_drop_cutter_windowed_with_cancel` (line 296) calls; the region lattice of
  `finish/unified_finish/region_routing.rs` line 107 uses it [C]. The perf data cannot name the
  caller without call chains [I].
- t1 decompose: the drop share sits in the tier map (`tier_map reference_drop` 2 %, `tier_for` 1.5 % self) [M].

Fresh profile (optional, step 0). The build is the first command of `~/.cache/rs_cam_simperf/gates.sh`.
The run is the command of `~/.cache/rs_cam_simperf/bench.sh`, with `perf record -F 199` in front as STATUS
gives it; the output path is a new choice:

```
cd /home/ricky/personal_repos/rs_cam; O=~/.cache/rs_cam_simperf/gen_prof2; mkdir -p "$O"
RUST_LOG=info,rs_cam_cli::project=debug perf record -F 199 -o "$O/perf.data" -- \
  target/profiling/rs_cam_cli project planning/fixtures/rivmap100/rivmap100_tiered_finish.toml \
  --output-dir "$O" --resolution 0.1 --summary --sim-artifact --emit-gcode "$O/job.nc" \
  > "$O/stdout.log" 2> "$O/stderr.log"
perf report -i "$O/perf.data" --no-children --stdio -n --sort sym --time <a>,<b>
```

Confirm: in the tier 1 rings window, `edge_drop_by_profile` + TB `drop_cutter` + TB `facet_drop` hold
65 % or more of the samples. `-g` is not needed.

### E2. The drop path [C]

- `ring_to_3d` (`finish/scallop/ring_generation.rs` line 135) calls `point_drop_cutter` per ring point in
  `par_iter`; `lift_rings` (line 167) runs chunks of `RINGS_PER_THREAD_PER_CHUNK = 4` × threads;
  `refine_ring_chords` (line 211) calls `refine_chord` (`surface/chord_refine.rs` line 282), which drops more
  points through `point_drop_cutter` (line 190).
- `point_drop_cutter` (`surface/dropcutter.rs` line 16): `with_query(x, y, cutter.radius())`, then per
  triangle `drop_cutter_can_contact`, then the virtual `drop_cutter`, which calls
  `drop_cutter_can_contact` again (`tool/mod.rs` line 674).
- The query: a square of half side `radius` over the CSR cells, bitset dedup, cell-major order
  (`mesh.rs` `query_rect_into` line 783). The cell is `min(sqrt(8·area/tris), max(extent/50, 1))`,
  floored by `sqrt(area/1e6)` and 0.1 (`build_auto` line 437). For rivmap100 (131962 triangles over
  100 × 100 mm, extent from the STL [M, script]) that gives 0.779 mm [I].
- The query radius is `radius()` = shaft / 2 = 3.0 mm for both finish tools (`tapered_ball.rs` line 130:
  `diameter()` returns the shaft; fixture `rivmap100_tiered_finish.toml` lines 81-93 and 126-138: tip
  2.0 / 4.0 mm, taper 5.7 / 2.9 degrees, shaft 6.0 mm) [C].
- Per triangle that passes G3: `facet_drop` (TB override, `tapered_ball.rs` line 242) runs up to three
  `contains_point_xy` + `z_at_xy` tests (ball facet, cone facet, axis point). If no tangency: 3
  `vertex_drop` (`tool/mod.rs` line 593, a sqrt and `height_at_radius`) and 3 `edge_drop` →
  `edge_drop_by_profile` (`tool/mod.rs` line 110, closed form, two to four sqrt). `r_contact()` and
  `cone_offset()` are recomputed per call (`tapered_ball.rs` lines 114-126), a multiply and a divide.
- Neighbour queries of one ring overlap: two ring points 0.05 to 0.5 mm apart read the same 3 mm disc
  [I]. Nothing is shared between them today.

### E3. The exactness proof of the floor

Claim: for `TaperedBallEndmill`, every value that a drop writes through `update_z` for a triangle `T`
is at most `T.bbox.max.z − L(δ)` up to float error, where `δ` is the XY distance from the axis to the
bbox of `T` and `L(ρ) = ρ / tanα + cone_offset` [I, from the code below].

1. `L` is the tangent line of the profile at `r_contact`: the cone part is `r / tanα + cone_offset`
   (`height_at_radius`, `tapered_ball.rs` line 174) and `cone_offset` makes it meet the ball at
   `r_contact` (line 124). The lower ball arc `R − sqrt(R² − r²)` is convex, so it lies on or above its
   tangent. So `height_at_radius(r) >= L(r)` on `[0, shaft]`. `cone_offset = R (sinα − 1) / sinα < 0`
   [I, algebra of lines 114-126], so `L(0) < 0 = h(0)`.
2. Ball facet (line 264): value `cc_z + R n_z − R` with the contact point at XY distance `R |n_xy|` from
   the axis (unit normal: `Triangle::new`, `geo.rs` line 164). That is `cc_z − h_ball(R |n_xy|)` for
   `n_z > 0`, and lower for `n_z < 0`. The contact point is in `T` (`contains_point_xy`), so its radius is
   at least `δ`.
3. Cone facet (line 288): value `cc_z − (r_shaft / tanα + cone_offset) = cc_z − L(r_shaft)`, contact at
   radius `r_shaft >= δ`.
4. Axis point (line 310): value `cc_z` with `(x, y)` in `T`, so `δ = 0` and `L(0) < 0`.
5. Vertex: `v.z − height_at_radius(q)`, `q >= δ`. Edge: `z − height_at_radius(ρ)` at a point of the edge
   (`w` clamped into the segment, `tool/mod.rs` lines 133-141), so `ρ >= δ`.
6. `L` increases, so `L(radius) >= L(δ)`, and every `cc_z`, `v.z` and edge `z` is at most `bbox.max.z`
   up to the edge-parameter overshoot that `DROP_CONTACT_SLACK_MM` already covers (`tool/mod.rs` line 90).

Margins: `L` is linear, so the radial slack 1e-4 mm adds 1e-4 / tanα of Z margin: 1.0e-3 mm (tier 1),
2.0e-3 mm (tier 0) [I, `tan` from §E4]. The Z slack adds 1e-4 mm. Float error of the candidate values
is about 1e-14 mm on values below 25 mm [I]. The barycentric tolerance `-1e-8` (`geo.rs` line 199) moves
a contact point outside the bbox by at most 1e-8 × the edge length, below the radial slack [I].
`update_z` writes only on a strict increase, so a skipped triangle with all values `<= cl.z` changes
nothing, `contacted` included. A NaN or `-inf` `cl.z` makes the comparison false: no skip.

Other shapes: not proved here. The ball has the same lemma with `L = h_ball`; the bull nose, the V-bit
with its flat tip, and the flat endmill need their own reading of `ball.rs`, `bullnose.rs`, `vbit.rs` and
`flat.rs`. The benchmark uses the flat tool only in the rough (heightmap and adaptive), where the floor
of a flat tool is 0 and gives nothing over G3 [I].

### E4. How much the floor can skip (script on the fixture mesh)

Script `/tmp/claude-1001/s/707812270604/scratchpad/bound_est.py` (read-only, numpy). It reads
`terrain.stl` (131962 triangles, bbox 0..100 × 0..100 × 0..12 mm [M]), takes 300 random points inside the
board, sets `cl.z` to the surface Z under the point (the axis-point value, which the seed reaches), and
counts the triangles that pass the square XY test, the G3 Z test and the floor test.

| Tool | tanα | r_contact | cone_offset | L(1.2) | L(1.5) | L(2.0) | pass XY | pass G3 | pass floor | ratio |
|---|---|---|---|---|---|---|---|---|---|---|
| tier 1 (2.0, 5.7, 6.0) | 0.099813 | 0.995056 | −9.068491 | 2.954 | 5.960 | 10.969 | 636.6 | 379.7 | 48.2 | 0.127 |
| tier 0 (4.0, 2.9, 6.0) | 0.050658 | 1.997439 | −37.531207 | <0 | <0 | 1.949 | 636.6 | 379.7 | 145.4 | 0.383 |

The real `cl.z` after the seed is at least this surface Z, so the floor counts are ceilings and the ratio
is a ceiling of the work left. They are not measured on the real code. The seed adds the axis cell:
about 0.779² × 13.2 ≈ 8 triangles plus the ones that overlap the cell [I].

### E5. The expected saving (not measured)

Model: wall saving ≈ window wall × share of the full contact tests × fraction removed. It assumes the
same thread use as today.

| Window | Wall (s) | Contact share | Fraction removed | Saving (s) |
|---|---|---|---|---|
| t1 rings | 5.40 | 0.76 | 0.70 to 0.85 | 2.9 to 3.5 |
| t1 pre | 2.18 | 0.81 (profile share; the window moved −0.7 s since, so the share can be lower) | 0.70 to 0.85 (if tier 1 tool) | 1.2 to 1.5 |
| t0 rings | 1.41 | 0.82 | 0.45 to 0.60 | 0.5 to 0.7 |
| t1 decompose (tier map) | 2.6 | 0.26 | 0.3 to 0.6 | 0.2 to 0.4 |
| Total | | | | 4.8 to 6.1 |

Range stated as 4.5 to 7 s to cover the seed cost, the new sqrt per triangle and the lift chunk balance.
The query itself (`with_query` + `query_rect_into`, 11 to 15 %) stays.

### E6. The candidates

| Candidate | Exact? | Verdict |
|---|---|---|
| Profile floor + seed (this design) | yes (§E3, §2.3) | **chosen** |
| Tighter candidate set: a disc in place of the square | yes | covered: the floor at `δ` rejects the corners already; the query cost stays |
| Per-cell max Z (and XY box) in `SpatialIndex`, skip whole cells | yes, if each cell keeps the XY box of its triangles | deferred: only if `with_query` + `query_rect_into` dominate after step 2; it changes a shared type |
| Per-tool precomputed profile (a table of `h`) | a table used only as a skip floor changes no Z value | rejected: a second copy of the profile (one owner), and the line `L` costs one divide |
| Hoist `r_contact()` / `cone_offset()` per call | yes | small; free in step 2 for the floor; do not change the contact code |
| Per-triangle cache (normal XY length, edge lengths) | yes if the same float ops | rejected: memory per triangle for a few multiplies; after the floor few triangles reach the math |
| Early exit by an upper bound of the final Z | no exact upper bound is known before the visit | rejected |
| Batching by row (share the candidate list of neighbour points) | yes | rejected for now: the ring points are not on rows; the floor removes the work that sharing would save |
| More parallelism with a deterministic order | yes | rejected: already `par_iter` per point and per chord; 10.3 of 24 threads busy is chunk balance, not the drop |
| Change the edge or facet formula | no (moves floats) | rejected |

### E7. Separate findings (not in this design)

- Tier 1 rings → toolpath complete (1.85 s wall) is serial: 95 % of 385 samples in `Polygon2::contains_point`
  on four threads [M, perf window 25.21-27.06].
- `lift_rings` runs about 10 of 24 threads in the tier 1 rings window [I, §E1].
- The air-cut filter (1.25 s, STATUS): this change serves it only if the filter drops through
  `point_drop_cutter` with a tapered ball. Not read.

### E8. Operator questions

None that block. The design changes no output and adds no setting. One choice for the lead: the floor
for the ball, bull nose and V-bit (a second design with its own proof) only if a later profile shows
those tools in the drop path.
