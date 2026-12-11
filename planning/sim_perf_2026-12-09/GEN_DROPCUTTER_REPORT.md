# GEN_DROPCUTTER_REPORT: stop before step 1 (two proof gaps)

HEAD `ed3071e47`, 2026-12-11. Implementer stage of `GEN_DROPCUTTER_DESIGN.md`.

**Result: STOP.** Step 0 passes. Step 1 and step 2 are blocked: the design proof does not cover two
cases, and the brief says to stop and report such a case. No file under `crates/` changed. No cargo
command ran. No benchmark ran.

## 1. Step 0: the target did not move (pass)

The tier 1 "Generating scallop rings" to "Scallop rings generated" time (tracing uptime in `stdout.log`):

| Run (`~/.cache/rs_cam_simperf/`) | Time of log | tier 0 rings (s) | tier 1 rings (s) | `generate_s` |
|---|---|---|---|---|
| `terr/vfill` (newest, 4 scallop rounds, not the lead fixture run) | 12-11 22:31 | 13.89 → 15.56 (1.67) | 20.16 → 25.69 (5.53) | 31.64 |
| `land/run_01` | 12-11 22:24 | 12.71 → 14.31 (1.60) | 20.57 → 26.54 (5.97) | 34.65 |
| `keep/lead_02` | 12-11 22:07 | 12.85 → 14.42 (1.57) | 20.67 → 26.58 (5.91) | 34.73 |
| `mesh/lead_01` (timing reference) | 12-11 20:21 | 12.20 → 13.61 (1.41) | 19.09 → 24.49 (5.40) | 30.99 |

Every tier 1 time is above the stop line of 4.5 s. No fresh profile was made (optional in the design).

## 2. Gap 1: the seed changes the sign of a zero `cl.z` (blocks step 1)

Design §2.3 item 1 says: the final `z` is the max of all candidate values, so the order changes no
bit. That is true for the value. It is not true for `to_bits` when the max is a zero.

- `CLPoint::update_z` (`tool/mod.rs` lines 57-61) writes only when `z > self.z`. `-0.0 > 0.0` and
  `0.0 > -0.0` are both false. So when `+0.0` and `-0.0` both reach the max, the first one visited
  stays.
- `Triangle::z_at_xy` (`geo.rs` lines 243-252) returns `-(num) / nz`. When the plane passes exactly
  through `z = 0` at `(x, y)`, `num` is `+0.0` and the result is `-0.0`. At the vertex `v[0]` of a
  sloped triangle with `v[0].z == 0` this is certain: `d = -(nx x + ny y + 0)`, `num = s + (-s) = +0.0`.
- The tapered-ball `facet_drop` axis point (`tapered_ball.rs` lines 310-314) writes this `-0.0`. On a
  peak or a rim vertex at `z = 0`, the ball and cone facet contacts fall outside the triangle (the
  contact moves against `n_xy`), so the axis point is the first value that the triangle writes. A
  `vertex_drop` of another triangle on the same vertex writes `0.0 - 0.0 = +0.0`.
- So a CL on a vertex at `z = 0`, which is the local high point (a model with its top at Z0, for
  example), gets `+0.0` or `-0.0` according to the visit order. The seed of step 1 changes the visit
  order.
- The sign reaches the G-code bytes: `gcode/emitter.rs` lines 263-275 format `Z{z:.xyz$}`, and
  `format!("{:.3}", -0.0_f64)` gives `-0.000`. An offset `+ 0.0` downstream would make it `+0.0`, but
  no rule guarantees that offset on every path.

rustc check (scratchpad `sz/sz.rs`, plain `rustc -O`, no cargo):

```
neg>pos false order1 -0.0 order2 0.0 bits_eq false fmt -0.000 plane_at_vertex -0.0
```

The fixture: `terrain.stl` has 902 vertices and 122 faces at exactly `z = 0` and `z min = 0.0`
(script `sz/fixture_q.py`). On this terrain a CL next to an upward slope gets a positive `z` from the
tangent ball contact, so a max of exactly zero needs a neighbourhood that is flat at zero, where every
flat face writes `+0.0` first (`cc_z + R − R`). I expect no byte difference on the benchmark [I]. A
`job.nc` match on the benchmark does not prove the general case.

The floor skip alone (no reorder) does not have this gap: a skipped triangle has all values strictly
below `cl.z` (by the slack), so it is never the first triangle that reaches the final max and it
never decides `contacted`. The gap is in the reorder only.

### Remedy 1 (for the lead): the seed sets a threshold, the walk keeps the HEAD order

1. Only when the floor is `Line`: drop the seed triangles onto a scratch `CLPoint` `probe` (full
   `drop_cutter`, generic code, no shape knowledge).
2. Walk `candidates` in the HEAD order on the real `cl`. Skip a triangle when
   `bbox.max.z − L(δ) + slack <= max(cl.z, probe.z)`.
3. Exactness: `probe.z` is a max over values that the full walk also produces (the seed is a subset
   of the candidates, §2.3 item 2), so `probe.z <= final cl.z`. A skipped triangle has every value
   strictly below `probe.z`, so strictly below the final max. The real walk visits every triangle
   that can reach the max in the HEAD order, so the first writer of the max, the sign of a zero and
   `contacted` stay the same. With the floor `Off`, nothing changes from HEAD.
4. Cost: the seed triangles are evaluated twice (about 8 to 20 per query, against 48 to 145 left
   after the floor, §E4). That removes part of the expected saving. Not measured.

## 3. Gap 2: the radial slack is not derived (blocks step 2)

Design §E3 margins say: the barycentric tolerance `-1e-8` (`geo.rs` line 199) moves a contact point
outside the bbox by at most `1e-8 ×` the edge length, below the radial slack of 1e-4 mm.
`mesh.rs` lines 765-768 and the `PointReach` proof (lines 857-891) disagree:

- `contains_point_xy` computes the barycentric values in floating point. For a triangle with a safe
  condition (`1e-9 W² <= |D|`, `W = |y1−y2|+|x2−x1|+|y2−y0|+|x0−x2|`), an accepted point can lie up to
  `3.4e-6 W` outside the triangle box (`mesh.rs` lines 870-877).
- An ill-conditioned sliver can accept a point millimetres outside its box. The W1 sentry holds one
  that accepts a point 3.39 mm left of its min X (`mesh.rs` lines 886-891).
- E3 step 2 (the ball facet contact radius `>= δ`), step 3 (the cone facet) and step 4 (the axis
  point, `δ = 0`) read the contact point as a point in the triangle box. With an accepted point
  outside the box, the contact radius can be `δ − e`, with `e` up to `3.4e-6 W` (safe triangle) or
  millimetres (sliver).
- The floor is linear, so an error `e` in the radius gives an error `e / tanα` in Z. The available
  margin is `1e-4` (Z slack) `+ 1e-4 / tanα` (radial slack). The slack covers only `e <= 1e-4 mm`,
  that is `W <= 1e-4 / 3.4e-6 = 29.4 mm` for a safe triangle, and no sliver.
- For a sliver that accepts the axis point while its box is 3 mm away, the floor is
  `L(3) = 3 / 0.099813 − 9.068491 = 21.0 mm` (tier 1, constants from §E4). The skip then drops an
  axis value that the proof does not bound.
- G3 has a part of this exposure (the Z overshoot of an extrapolated `z_at_xy`), but it has no radial
  term. The floor is new exposure.

Fixture numbers (`terrain.stl`, 131962 triangles, script `sz/fixture_q.py`):

| Quantity | Value |
|---|---|
| Triangles with `|D| < 1e-15` | 0 |
| Triangles that fail the safe condition (slivers) | 0 |
| Max `W` (mm) | 165.2 |
| 99th percentile `W` (mm) | 3.03 |
| Triangles with `W > 29.4 mm` | 33 (all sloped: `nz` min 0.602, `z` max 12.0) |
| `3.4e-6 × max W` (mm) | 5.6e-4, that is 5.6e-3 mm of Z at tier 1 against a margin of 1.1e-3 mm |
| Triangles with `1e-12 <= |nz| < 1e-6` | 0 |

So on the benchmark the gap touches only 33 large triangles, and only as a worst-case bound. A
`job.nc` match would not prove the skip exact on a general mesh (a CAD mesh has many large faces; an
STL export can hold slivers).

### Remedy 2 (for the lead): a derived per-triangle radial slack

1. Compute per triangle, with the same expressions as `PointReach::of` (`mesh.rs` lines 915-927):
   `D`, `W`, and the safe condition.
2. A triangle that fails the safe condition (or has `|D| < 1e-15`, or a NaN) gets no floor (G3 only).
3. A safe triangle uses the radial slack `max(DROP_CONTACT_SLACK_MM, 1e-5 W + 1e-12 size)`, the
   margin that `PointReach` already derives and proves (`mesh.rs` lines 879-880). Then `δ` is the box
   distance minus this slack.
4. The per-triangle values cost a `W` and a `D` per candidate (no sqrt), or a stored per-face value.
   A stored value changes `TriangleMesh` or `SpatialIndex` (forbidden by the design's stop rules), so
   the lead must decide where it lives. A cheaper bound: one mesh-wide `max W` over the safe
   triangles, plus the `ill` list (no floor for those).

Neither remedy changes a contact formula or the candidate order of `SpatialIndex`.

## 4. Other cases checked (covered by the proof)

- A degenerate triangle (`len <= 1e-15` in `Triangle::new`, `geo.rs` lines 168-173): the normal is
  `(0, 0, 1)`. The contact code still writes only values that the proof bounds; `contains_point_xy`
  refuses when `|D| < 1e-15`. A NaN value is never written (`NaN > z` is false).
- A vertical facet (`|n.z| < 1e-12`): `facet_drop` returns at once; vertex and edge values are bounded
  by E3 step 5.
- `height_at_radius` in `(r_shaft, r_shaft + 1e-10]` clamps to `r_shaft`; `δ <= q − 1e-4 < r_shaft`
  there, so `L(δ) <= L(r_shaft)` still holds.
- The shank and the holder above the cone: the drop cutter never models them (`height_at_radius`
  stops at the shaft), so they give no contact value.
- The seed subset (§2.3 item 2): true for finite `(x, y)` (floor is monotone); a NaN coordinate maps
  to cell 0 in both `cell_triangles_at` and `query_rect_into`, so it also holds.

## 5. What did not happen

- No skip counts in the real code (no code).
- No injections, no sentry, no gates, no benchmark, no timings.
- Changed files under `crates/`: none.

## 6. Open points for the lead

1. Choose Remedy 1 (or another order-preserving seed) for gap 1, or accept a sign change of a zero
   `cl.z` (not bit-exact; it can print `Z-0.000`).
2. Choose Remedy 2 (per-triangle or mesh-wide slack) for gap 2.
3. The design's stated saving assumed the reorder; Remedy 1 evaluates the seed twice. Revisit the
   2.0 s stop line after the remedies.

---

# Part 2 (2026-12-11): the stage under the lead rulings

The lead ruled on the two gaps: the seed gives only a threshold, and the
radial slack is the margin of `PointReach`, read through its owner, per
triangle. This part records the work under those rulings.

## 7. What I built (files and lines at the end of the stage)

- `crates/rs_cam_core/src/mesh.rs:901-939`: `PointAcceptance` (`Never`,
  `Ill`, `Within { margin }`) and `pub(crate) fn point_acceptance`. It is
  the per-face body of `PointReach::of`, moved out with the same
  expressions. `PointReach::of` (line 941) now calls it. **Owner widened in
  its own module**: the function was a private loop body; it is now
  `pub(crate)`. The sliver rule is the existing one (`|D| < 1e-15` is
  `Never`, `1e-9 * W^2 > |D|` or a NaN is `Ill`); no new threshold.
- `crates/rs_cam_core/src/tool/mod.rs`:
  - `ProfileFloor` (line 208) with `at(rho)`; `DropEnvelope` (line 234)
    with `of`, `radius`, `floor`, `can_raise` (line 308).
  - **Proof at the floor**: the doc of `can_raise`, lines 258-306 (items
    1-4, and the "No floor" paragraph at line 297).
  - `MillingCutter::profile_floor` (line 493): required, no default.
  - `ToolDefinition::profile_floor` (line 1087) forwards.
- `crates/rs_cam_core/src/tool/tapered_ball.rs:129-153`: the only `Line`
  floor (`tan_alpha`, `cone_offset()`), with the tangent-line proof in its
  doc. Unit test `profile_floor_is_below_the_profile` (line 400).
- `flat.rs`, `ball.rs`, `bullnose.rs`, `vbit.rs`, `dexel_stock/stamping.rs`
  (test `SampledVBit`), `tests/tool_scale_semantics_pr2.rs`
  (`DirectlyOverridingCutter` forwards): `Off`.
- `crates/rs_cam_core/src/surface/dropcutter.rs`:
  - `point_drop_cutter` (line 16) calls `drop_over_candidates` inside
    `with_query`, with `seed = index.cell_triangles_at(x, y)`.
  - `drop_over_candidates` (line 63): THE drop loop. **Proof at the loop**:
    its doc, lines 39-62 (seed is a subset of the query; the maximum over a
    subset; the HEAD order and the first writer of a tie).
  - `drop_pass` (line 91): one pass, `can_raise` then `drop_cutter`.
- `crates/rs_cam_core/src/maps/tier_map.rs`: `drop_against_candidates` is
  deleted. The four sites (`ladder_drops_at`, `reference_drop`, `tier_for`
  at its two callers, the formed `tip_row`) call `drop_over_candidates`.
  `tier_for` gains a `seed: &[usize]` argument.
- New sentry `crates/rs_cam_core/tests/the_drop_floor_changes_no_bit_g_dropfloor.rs`
  (6 tests).
- Docs: `tool/CLAUDE.md` (invariant line, sentry name), `surface/CLAUDE.md`
  (THE drop loop, sentry name).

### The skip rule, in short

`can_raise(cl, threshold, tri)`:

1. G3 (`drop_cutter_can_contact`, unchanged) first.
2. Floor `Off`: evaluate.
3. `bar = max(cl.z, threshold)`; `bar` not finite: evaluate.
4. `point_acceptance(tri)` not `Within`, or a margin that is not finite:
   evaluate.
5. `delta` = XY distance from the axis to the box grown by `margin`;
   `floor = max(delta / tan_alpha + offset, 0)`.
6. Skip only if `bbox.max.z + DROP_CONTACT_SLACK_MM - floor <= bar`.

The Z slack is the G3 constant (`DROP_CONTACT_SLACK_MM`, `tool/mod.rs`): the
same Z bound with the same overshoot. The slack is strictly positive, so
every value of a skipped triangle is strictly below `bar <= final z`: a
skipped triangle is never the first writer of the final value, and the
sign of a zero is kept. A threshold of `-0.0` or `+0.0` compares as zero;
the initial `NEG_INFINITY` and a NaN skip nothing beyond G3.

**No floor (evaluate, never skip)**: the floor `Off` (every shape but the
tapered ball); a degenerate face (`Never`); a sliver or a NaN face (`Ill`);
a non-finite margin; a non-finite `bar`. A vertical facet keeps the floor:
its `facet_drop` writes nothing (`|n.z| < 1e-12`), and its vertex and edge
values are inside its box.

## 8. Differences from the design

1. Staging: step 1 is the loop owner only (HEAD loop, G3, no seed, no
   floor). Step 2 adds the floor and the seed threshold in one step.
2. The seed does not go first (lead ruling, gap 1). A first pass drops a
   scratch `CLPoint` over the seed; only its `z` is used. The real pass
   walks every candidate in the HEAD order. So each seed triangle that
   passes the test can be evaluated two times.
3. The radial slack is the per-triangle `PointReach` margin (lead ruling,
   gap 2), not a typed 1e-4. Slivers get no floor.
4. `DropEnvelope` holds the floor; the floor uses `max(L, 0)` so it holds
   the G3 Z test as well.
5. `tool/CLAUDE.md` was over 4,000 characters after the new lines. I
   shortened three old phrases to fit (3,976 characters): the intro
   sentence; "Pick the one the caller's question asks for." (deleted); the
   two helix parentheses. The lead can choose other cuts.
6. No STATUS section written; the lead owns it.

## 9. The sentry and the injections

`the_drop_floor_changes_no_bit_g_dropfloor` (6 tests, about 21 s in the
test profile):

- bit identity (`z.to_bits()`, `contacted`) of `point_drop_cutter` against
  the oracle loop (`query` order, G3, `drop_cutter`), on a bumpy surface
  (two cell sizes), a 70-degree ramp, a 0.39 mm wavy patch; 5 bare shapes
  plus 3 tapered geometries ((2.0, 5.7, 6.0), (4.0, 2.9, 6.0),
  (2.0, 5.0, 6.0)), each also in a `ToolDefinition`; a lattice plus
  adversarial points.
- zero cases: a peak (oracle `+0.0`) and a rim (oracle `-0.0`). The test
  first shows that a seed-first order gives the other sign, then that
  `point_drop_cutter` gives the oracle bits.
- the floor fires: more than half of the G3-pass triangles are skipped on
  the patch for the two fixture tools, read through a `ToolDefinition`;
  the 5 other shapes give `Off`.
- the seed is a subset of the query on every mesh and point.

Injections (each run, each red, each restored with `command cp -f` and
checked with `cmp`, output "restored n"):

| # | Injection | Result |
|---|---|---|
| 1 | `bbox.min.z` in place of `bbox.max.z` in the floor test | red: 4 tests (bumpy, ramp, patch, zero cases) |
| 2 | `delta + 0.5` | red: 3 tests (bumpy, ramp, patch); first: `bumpy/auto/tapered(2,5.7,6)` z 4.4183 vs 4.6348 |
| 3 | tapered `offset: 0.0` | red: 3 tests; first is a 1-ulp change (5.317894078373061 vs ...062) |
| 4 | `ToolDefinition::profile_floor` returns `Off` | red: `the_floor_fires_through_the_production_wrapper` |
| 5 | the seed pass first in the real loop | red: `a_tie_at_zero_keeps_the_sign_of_the_first_writer` (peak: got -0, want 0) |

One correction during the sentry work: the first rim case had a chamfer
with `n.z < 0`; its axis point then gives `+0.0`, and the oracle sign was
wrong. The winding now gives an upward normal. No test was weakened.

## 10. Benchmarks

All runs: `bench.sh`, `BASE=band/wlwin`, the profiling build of
`gates.sh` lines 9-12.

| Run | Load before (1 min) | Compare | `job.nc` cmp | `generate_s` |
|---|---|---|---|---|
| `dropc/step1` (loop owner only) | 3.73 | IDENTICAL | equal (wlwin and lead_01) | 31.79 |
| `dropc/step2a` (floor + seed threshold) | 3.43 | IDENTICAL | equal | 24.42 |
| `dropc/step2b` | 8.81 | IDENTICAL | equal | 24.70 |
| `dropc/final` (final tree, after the clippy rewrite) | 4.56 | IDENTICAL | equal | 25.24 |
| `dropc/instr`, `dropc/instr2` (counters, see §11; timing not valid) | n/a | IDENTICAL | equal | 25.56 |

Against `mesh/lead_01` (30.99 s): step 2 saves 6.57 s (run a) and 6.29 s
(run b). Against step 1 (31.79 s) it saves 7.37 s and 7.09 s. The design
stop rule (under 2.0 s) and the lead line (under 1.5 s) do not apply.
Caution on load: run a started at load 3.43 (below 4), so it is a valid
timing. Run b started at 8.81; most of that load is run a itself (the
1-minute average holds the previous run). `lane status` showed `free`
with no notices before the runs. Run b agrees with run a within 0.3 s. The `dropc/final` run (load 4.56, so not a valid timing) confirms IDENTICAL and the `job.nc` cmp on the final tree.

The `target/profiling/rs_cam_cli` binary at the end of the stage is a clean
build of the final tree (the counter build was replaced).

## 11. Skip counts in the real code

A temporary counter build (`drop_pass` with counts, removed after the
runs; the file was restored from my copy and checked with `cmp`). Counts
per query, cumulative at the last print (slot 1: 1,000,000 queries;
slot 0: 500,000 queries). G3-pass is counted in the real pass with its
evolving `cl`, so it is close to (not exactly) the HEAD G3 count.

| Tool | candidates | G3-pass | evaluated (real pass) | seed length | seed evaluated (probe) | total evaluated |
|---|---|---|---|---|---|---|
| (2.0, 5.7, 6.0) | 784.0 | 405.8 | 24.8 | 20.3 | 8.0 | 32.8 |
| (4.0, 2.9, 6.0) | 690.0 | 301.9 | 63.1 | 18.0 | 5.7 | 68.8 |
| other shapes (floor `Off`) | 842.4 | 47.2 | 47.2 | 0 | 0 | 47.2 |

The design script estimated 379.7 G3-pass against 48.2 (tier 1) and 145.4
(tier 0) floor-pass. The real code evaluates fewer: the threshold also
rises as the real pass walks (`bar = max(cl.z, threshold)`).

Gap 1 (c), the cost of the seed: the probe evaluates 8.0 and 5.7 triangles
per query, against 381.0 and 238.8 triangles that the real pass skips per query. The double
evaluation costs less than it saves on each tier. No cache was added.

Per-triangle margin cost (ruling gap 2): `point_acceptance` runs once per
G3-pass triangle when the floor is on. I did not profile it separately;
the total saving above holds it.

## 12. Gates (verbatim result lines)

- New sentry: `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 22.66s`
- Core `--lib -- tool:: dropcutter tapered tier_map unified_finish scallop`:
  `test result: ok. 259 passed; 0 failed; 0 ignored; 0 measured; 2739 filtered out; finished in 25.50s`
- Step 1 `--lib -- surface::dropcutter maps::tier_map`:
  `test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 2965 filtered out; finished in 0.01s`
- `--test every_op_keeps_its_toolpath_g_opgolden`:
  `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 7.01s`.
  The log is equal to the HEAD base log `wldir/gates/opgolden.log` except
  the thread id: the same 36 change lines, no new one.
- 28 integration binaries in one run, all `ok` (`--features test-support`):
  the new sentry, `ramp_reach_clamp_pr8b`, `drop_cutter_off_mesh`,
  `an_off_grid_query_reads_no_band_perf5`,
  `a_spatial_query_reuses_its_scratch_perf1`, `tier_map_walk_t1`,
  `tier_map_cache_t3`, `tier_map_slope_t2`, `finish_resolution_policy_pr3`,
  `tapered_cusp_radius_sentry`,
  `edge_drop_matches_the_sampled_profile_g_tierburial`,
  `tool_geometry_hygiene`, `tool_scale_semantics_pr2`,
  `one_body_for_every_reader_p22_0c`,
  `a_scallop_ring_connector_rides_the_surface_g_tierburial`,
  `fed_chords_ride_the_surface_g_tierburial`, `scallop_iso_field_config`,
  `waterline_sees_material_above_the_flute_top_g_flutetop`, `reach_map_p5`,
  `reach_map_residual_p5_1`, `tier_islands_i1`, `tier_map_flute_reach`,
  `a_formed_residual_has_no_slope_bias_g_formed`,
  `a_small_hole_in_a_fine_island_is_filled_g_holefill`,
  `folder_maps_name_real_files_f140`, `bull_nose_cusp_radius_g_bullcusp`,
  `a_tool_outside_its_domain_is_refused_at_every_door_f029`,
  `a_turning_descent_holds_the_core_dwell_rule_p22_0c`. Log:
  28 `test result: ok.` lines, 0 failed (before the clippy rewrite; the new
  sentry and the focused lib were run again after it).
- Core `--lib` whole:
  `test result: FAILED. 2975 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 179.09s`.
  The red set is exactly `base_nets/core_lib_red_at_head.txt` (`diff` empty).
- `rs_cam_viz --lib -j 2 -- --test-threads 2`:
  `test result: ok. 735 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 61.60s`
  (the base log has 726; the other session adds viz tests).
- `rs_cam_mcp`: `test result: ok. 41 passed; 0 failed; ...` and
  `test result: ok. 0 passed; ...`.
- `rs_cam_cli`: 22 `test result: ok.` lines, 129 passed, 0 failed.
- Full clippy (heavy-tests, research, test-support, `-D warnings`): exit 0
  on the third run. Runs 1 and 2 found `neg_cmp_op_on_partial_ord` in
  `can_raise` (now `let below_bar = ..; !below_bar`, the same NaN rule) and
  two lints in the sentry (`FRAC_1_SQRT_2`, `needless_range_loop`). After
  the fix: the sentry, the focused lib, injection 1 (red, 4 tests,
  restored) and the benchmark were run again.
- `rustfmt --edition 2024 --check`: all 12 edited Rust files pass.
- Folder files: `tool/CLAUDE.md` 3,976, `surface/CLAUDE.md` 2,583,
  `maps/CLAUDE.md` 2,698 characters.

## 13. Breaks

- `MillingCutter::profile_floor` is a required method. Every implementor
  outside the crate must add it (`ProfileFloor::Off` is always safe).
- `maps::tier_map::drop_against_candidates` (private) is deleted.
- `PointReach` per-face logic moved to `mesh::point_acceptance`
  (`pub(crate)`).

## 14. Open points

1. Only the tapered ball has a floor. A ball or a bull nose could get one
   (the same tangent-line rule); the lead decides.
2. The per-triangle margin (`point_acceptance`) is computed in the loop.
   I did not profile it apart from the total. A value stored in the index
   is a later step for the lead.
3. The seed costs 8.0 and 5.7 extra drop evaluations per query (§11); a
   cache is not added.
4. The `tool/CLAUDE.md` cuts of old text (§8 item 5) need the lead's check.
5. The `job.nc` and the simulation stay IDENTICAL; the saving is
   6.3-6.6 s of `generate_s` against `mesh/lead_01`.
