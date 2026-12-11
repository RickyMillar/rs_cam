# DROP_CONTACT_SLACK_MM: the derivation, two counter cases and the fix

Date: 2026-12-12. Read-only design. Scripts and outputs:
`~/.cache/rs_cam_simperf/slack/` (named per claim). Marks: [C] read in code
(file:line), [M] measured (script output named), [P] proved here, [I] inferred.

## 1. Recommendation (five lines)

1. `DROP_CONTACT_SLACK_MM` (1e-4 mm, `tool/mod.rs:91`) is NOT sound for every `Within` triangle, and it is never sound for an `Ill` triangle.
2. Two counter cases change a drop bit at HEAD: an `Ill` sliver (gap 0.0346 mm [M]) and a `Within` steep triangle at 1e3 mm (gap 7.29e-4 mm [M]).
3. Keep the constant. Give each `Triangle` one cached flag `slack_holds`, computed in `Triangle::new` from a derived per-triangle pad. G3, `can_raise` and `CellCut` each read it.
4. On every test fixture and job mesh the flag is true for every triangle, so no output changes [M]. Only `oak_block_s1.stl` (in no job file) has 19 of 1402528 triangles that lose the skip [M].
5. Write the red sentry first (red at HEAD), then the fix. Cost: `Triangle` grows by 8 bytes [I].

## 2. Decided design

### 2.1 The rule (one owner)

A skip by G3, by `DropEnvelope::can_raise` or by `CellCut::skips` is exact only
if every value that the triangle can write is at most `bbox.max.z + SLACK/2`,
and every contact point is at most `SLACK/2` outside the XY box. The other
half of `SLACK` holds the rounding of the comparisons and of the `Line` floor
(`tool/mod.rs:347-351`, about 1e-13 mm [C]).

`slack_holds(tri)` is true if and only if:

- `point_acceptance(tri)` is `Never`, or it is `Within` with `|normal.z| < 1e-12`
  (no facet value: `tool/mod.rs:850`, `tapered_ball.rs:267`, `vbit.rs:277` [C]),
  and `pad_z_edge <= SLACK/2` and `pad_xy_edge <= SLACK/2`; or
- `point_acceptance(tri)` is `Within { margin }` with a finite margin and
  `|normal.z| >= 1e-12`, and `pad_z <= SLACK/2` and `pad_xy <= SLACK/2`.
- `Ill`, a NaN, or an infinite value gives false.

The pads (notation of `PointReach`: `D`, `W`, `u = 2^-53`, `k = W^2/|D|`,
`q = 2 u k`, `dz` = Z range, `e` = max(X range, Y range), `zabs` = max |z|,
`M` = max |x|, |y| of the vertices `+ 1e-5 W`):

```
L_tri      = 1e-8 + 4 q
pad_z      = (2 L_tri + 1e-8 + C1 u k) dz
             + C2 u (2 (|nx| + |ny|) M + |nz| |z0|) / |nz|
             + 8 u zabs
pad_xy     = (2 L_tri + 1e-8) e + 1.01 q W + 8 u M + 1e-10
pad_z_edge = 1e-8 dz + 8 u zabs
pad_xy_edge= 1e-8 e + 8 u M + 1e-10
C1 = C2 = 8
```

The `1e-10` is the radius tolerance of every `height_at_radius`
(`flat.rs:73`, `ball.rs:86`, `bullnose.rs:124`, `vbit.rs:208`,
`tapered_ball.rs:199` [C]). The derivation of each term is in the evidence
(E2). Script copy: `bound.py`, `fixed.py:pads`, `count_half.py`. The
scripts omit the `1e-10` term; at the 5e-5 threshold it changes no count
(max `pad_xy` is 1.33e-5, E5) [P arithmetic].

### 2.2 Types and functions

All in `crates/rs_cam_core/src/geo.rs` (the crate spine; `mesh.rs` and
`tool/` both read it):

- `pub(crate) const DROP_CONTACT_SLACK_MM: f64 = 1e-4;` moved from
  `tool/mod.rs:91`. Its doc comment carries the rule of 2.1 and a short form
  of E2. Delete the wrong sentence "covers edges up to 10 km"
  (`tool/mod.rs:88`): `1e-4 / 1e-8` mm is 10 m [P].
- `pub(crate) enum PointAcceptance` and `pub(crate) fn point_acceptance`,
  moved from `mesh.rs:1053-1090` without a change of body. `mesh.rs` and
  `tool/mod.rs` import them from `crate::geo`. No re-export from `mesh`.
- A private field `slack_holds: bool` in `struct Triangle` (`geo.rs:155-160`).
  The fields `v`, `normal`, `bbox` stay `pub`. The private field forces
  every construction through `Triangle::new` (compiler rule).
- A private `fn drop_slack_holds_of(v: &[P3; 3], normal: &V3) -> bool`: THE
  owner of 2.1. `Triangle::new` calls it once, after the normal and before
  `Self { .. }`. It calls `point_acceptance` through a small private helper
  that takes the vertices, or `Triangle::new` builds the struct with
  `slack_holds: false` and then sets it; the implementer chooses, one owner
  only.
- `pub fn drop_slack_holds(&self) -> bool`: the accessor. Doc: "Do not write
  a `pub` field of a `Triangle` in place; build a new one."

Readers (each one reads the accessor; none copies the rule):

| Reader | File | Change |
|---|---|---|
| G3 `drop_cutter_can_contact` | `tool/mod.rs:186-199` | First line: `if !tri.drop_slack_holds() { return true; }` |
| `DropEnvelope::can_raise` | `tool/mod.rs:390-433` | Its own check, directly after the G3 call at 391-393 and before the floor `match`: `if !tri.drop_slack_holds() { return true; }`. A G3 `true` only means "no reject": without this check the floor test at 431 still skips (`100 + 1e-4 - 0 <= 100.00083` in the 1e3 case). The check is before the `is_level` P2 branch, so P2 also needs the flag. The `point_acceptance` match at 403-408 stays for `margin`. |
| `face_flags` | `mesh.rs:538-547` | The second flag is `face.drop_slack_holds()` and `Within` with a finite margin. |
| `CellTop` | `mesh.rs:404-426, 607-634` | Rename `all_within` to `all_slack_holds`; rewrite the doc at 411-416. |
| `CellCut::skips` | `tool/mod.rs:276-283` | Reads `cell.all_slack_holds`; doc 259-270 names the new flag. |

No legacy path: the field name `all_within` disappears. No option, no
feature flag.

## 3. Edit list (order, gate after each step)

Run every cargo command through `scripts/cargo_lane.sh`, with `timeout`.

1. Add the sentry of section 4 with the HEAD names. Gate: it compiles and it
   is RED at HEAD on the three cases (G3 and floor differ from the
   reference). If one case is green at HEAD, stop (S1).
2. Move `DROP_CONTACT_SLACK_MM`, `PointAcceptance` and `point_acceptance` to
   `geo.rs`. Update the doc links at `tool/mod.rs:165,173,189,263,348,1402`,
   `mesh.rs:881`, `tapered_ball.rs:397` and the test text at
   `the_drop_floor_changes_no_bit_g_dropfloor.rs:803,863`. Gate:
   `cargo test -p rs_cam_core -q --lib`.
3. Add the field, `drop_slack_holds_of` and the accessor. Write the operation
   count of `z_at_xy` and `Triangle::new` in the doc (E2.4). Gate: core
   `--lib`; add unit tests in `geo.rs`: the three sentry triangles give
   false, a unit right triangle gives true, a NaN vertex gives false.
4. Add the G3 guard and the `can_raise` check. Rewrite the docs of G3 (`tool/mod.rs:147-185`) and
   `can_raise` items 2, 3 and "No floor" (`tool/mod.rs:341-370`) to cite the
   rule. Gate: the new sentry is green on G3 and on the floor path.
5. Change `face_flags`, rename `all_within` to `all_slack_holds`, update
   `CellCut`. Gate: `rg -n all_within crates/` finds no match in
   `mesh.rs` and `tool/`; the new sentry is green.
6. Run the injections of section 4. Each must go red; restore each one.
7. Gates: the sentries `the_drop_floor_changes_no_bit_g_dropfloor`,
   `a_spatial_query_reuses_its_scratch_perf1`,
   `an_off_grid_query_reads_no_band_perf5`,
   `edge_drop_matches_the_sampled_profile_g_tierburial`,
   `geometry_cache_g8`, the `tool/` folder sentries; then core `--lib`,
   `cargo test -p rs_cam_viz -q --lib`, `cargo test -p rs_cam_mcp -q`; then
   the full clippy line of the root `CLAUDE.md`.

## 4. Sentry and injections

File: `crates/rs_cam_core/tests/the_drop_slack_covers_each_skipped_triangle_g_dropslack.rs`.

Reference: a local `fn reference(cutter, tris, x, y) -> CLPoint` that runs
`facet_drop`, then `vertex_drop` for 3 vertices, then `edge_drop` for 3
edges, for each triangle in mesh order, with no reject (the trait methods are
`pub`, `tool/mod.rs:572,836,847,910` [C]; `drop_cutter_reference` is
`#[cfg(test)]` at `tool/mod.rs:1296` and is not reachable). It must match the
body of `drop_cutter` (`tool/mod.rs:913-934`) after G3, including the rule
that a found facet skips the edges.

Each case compares `z.to_bits()` of three paths with the reference:
`cutter.drop_cutter` over all faces in order (G3), `point_drop_cutter` with
`SpatialIndex::build(&mesh, cell)` (floor and `CellCut`), and a per-face
`DropEnvelope::can_raise` loop. Meshes come from `TriangleMesh::from_raw`
(`mesh.rs:352`), so the f64 vertex bits are exact.

| Case | Triangles (plateau first) | Cutter | Point | Expected HEAD gap |
|---|---|---|---|---|
| Ill | plateau `level_pair(191.6, 26.26, 192.2, 26.37, 1.22)`; sliver = `SLIVER_XY` of `the_drop_floor_changes_no_bit_g_dropfloor.rs:867-895`, `z = 1 + 0.001 (x - x0)` | flat, diameter 8 | (192.14858246977616, 26.337883372280245) | 0.034632710972891 [M] `case_ill_g3.txt` |
| Within 1e3 | plateau at z 100.00082933124216, half-size 0.2 mm around the point; tri (999.2798093709118, 1000.5842903469687, 0), (1000, 1000, 100), (999.2229505505514, 1000.6304198973226, 100) | flat, diameter 6 | (997.5799011176549, 998.1002836033426) | 7.293e-4 [M] `case_within_g3_H100.txt` |
| Within 1e5 | plateau at z 100.00028197430738, half-size 0.2 mm; tri (99999.79672225902, 100000.18257056418, 0), (100000, 100000, 100), (99999.2231302007, 100000.69778112792, 100) | flat, diameter 6 | (99997.9726990858, 99997.78844478208) | 1.820e-4 [M] `case_within_g3_far.txt` |

The plateau of the two `Within` cases is small, and the index cell is 0.5 mm.
The steep triangle is about 2 mm from the point [M, the vertex and point
values above], so it sits only in cells that are not the axis cell. This
lets `CellCut` see it. The script used a 20 mm plateau
(`case_within_g3.py:73`); the small plateau gives the same values at the
point [I]. Step 1 confirms it.

Injections (each must go red; restore after each):

- a. `drop_slack_holds_of` returns true for `Ill`: the Ill case goes red
  [M `fixed.txt`, injection a].
- b. `drop_slack_holds_of` ignores the pads (true for each `Within`): both
  `Within` cases go red [M `fixed.txt`, injection b].
- c. `pad_z` without the `C2` cancellation term: the 1e5 case goes red
  [M `fixed.txt`, injection c].
- e. Keep the G3 guard and delete the `can_raise` check: the `Within`
  cases go red on the per-face `can_raise` path and on `point_drop_cutter`
  [M: the first version of `fixed.py` guarded only `can_contact`, and its
  floor path stayed red; that output was overwritten, so the record is the
  session log, not a file].
- d. `face_flags` reads only `Within` (the HEAD flag), with the G3 guard in
  place: the `point_drop_cutter` path of a `Within` case goes red through
  `CellCut::skips` [I, not run; the script has no spatial index]. If it
  stays green, stop (S2).

## 5. Stop rules

- S1. A sentry case is green at HEAD at step 1: the geometry did not port.
  Report the values; do not tune the case.
- S2. Injection d stays green: `CellCut` is not covered. Report it.
- S3. A triangle of a test fixture or a job mesh other than oak flips to
  false (the expected count is 0, E5): report the triangle and its pads.
- S4. Code writes a `pub` field of a `Triangle` in place outside
  `geo.rs:757` (a unit test). The flag goes stale. Report it.
- S5. The operation count of E2.4 gives a factor above 8 for `C1` or `C2`.
  Do not raise the constant; report the count.
- S6. The rivmap100 benchmark of this campaign (`STATUS.md` measure) shows
  a slowdown above its run-to-run noise. The G3 change adds a load and a
  branch in the hottest loop, and `Triangle` grows by 8 bytes. Report it;
  do not ship.
- S7. Any existing drop sentry changes a bit, or `geometry_cache_g8`
  asserts on the size of `Triangle`.

## Evidence (for the lead)

### E1. The claim that each reader needs

Every drop value goes through `CLPoint::update_z` (strict `>`,
`tool/mod.rs:58-63` [C]).

| Reader | Code | Claim needed |
|---|---|---|
| G3 Z reject | `tool/mod.rs:190`: `bbox.max.z + SLACK <= cl.z` gives false | every value `v` of `tri` satisfies `v <= cl.z`, so `v < bbox.max.z + SLACK` suffices |
| G3 XY reject | `tool/mod.rs:194-198`: `reach = R + SLACK` | every contact point is within `SLACK` of the XY box, given a contact radius `<= R + 1e-10` |
| `can_raise` | `tool/mod.rs:431`: `bbox.max.z + SLACK - floor <= bar` gives false | every value `v < bar`: `v <= bbox.max.z + SLACK/2 - floor` (items 2-4, `tool/mod.rs:341-360`) |
| `CellCut::skips` strict | `tool/mod.rs:277`: `all_within && top + SLACK <= bar` | every item value `< top + SLACK <= bar`, the same claim per item |
| `CellCut::skips` level | `tool/mod.rs:278-281` | P1 (exact `z0`), with the flag as the item guard |

At HEAD, G3 has no class guard [C `tool/mod.rs:186-199`]. `can_raise` calls
G3 at 391 before its `point_acceptance` guard at 403-408 [C]. So the guard
never protects the G3 skip, on the floor path or on the default
`drop_cutter` (`tool/mod.rs:917` [C]).

### E2. The derivation per contact kind

E2.1 Vertex (each cutter). The value is `v.z - h(rho)` with `h >= 0`, and
the point is the vertex, inside the box. Overshoot 0 in Z and in XY [P].

E2.2 Edge. Each `edge_drop` accepts the parameter in `-1e-8..=1 + 1e-8`
(`tool/mod.rs:73-76` [C]), so the point is up to `1e-8` of the edge
projection outside the box, and the Z overshoot is up to `1e-8 |dz|` plus a
few `u |z|` [P]. `edge_drop_by_profile` (`tool/mod.rs:111-145` [C]) clamps,
so it gives only the rounding. Bound: `pad_z_edge`, `pad_xy_edge`. Max edge
`|dz|` on all meshes is 25 mm [M `fixture_counts.txt`], so `1e-8 |dz|` is at
most 2.5e-7.

E2.3 Facet, real numbers. `contains_point_xy` (`geo.rs:209-225` [C])
accepts computed weights `>= -1e-8`. For a `Within` triangle, `PointReach`
(doc at `mesh.rs` above `struct PointReach`, 1044 [C]) proves exact weights
`>= -L`, `L = 1e-6`, at `q <= 2.3e-7`. Per triangle, `L_tri = 1e-8 + 4 q`
[I]; at `q = 2.3e-7` it gives 9.3e-7, inside `L` [P arithmetic]. A plane
value at exact weights `w_i` is `sum w_i z_i <= z_max + (sum of the negative
weights) dz <= z_max + 2 L_tri dz` [P]. In XY the point is within
`2 L_tri e` of the box, plus the error of the computed weights
`1.01 q W` [I]. The cutter offset adds `R + 1e-10` at most [C, the
`height_at_radius` lines in 2.1].

E2.4 Facet, floating point.

- `z_at_xy` (`geo.rs:267-276` [C]) is a sum of five products and one
  division. The dot-product error bound (Higham, gamma_n with n = 5, plus 1
  for the division) gives at most `6 u (|nx||x0| + |ny||y0| + |nz||z0| +
  |nx||x| + |ny||y|) / |nz|` [P to first order]. With `|x|, |x0| <= M` this
  is inside the `C2 = 8` term. This term is the cancellation. It grows with
  the coordinate magnitude `M` and with `1/|nz|`.
- The computed normal (`geo.rs:164-180` [C]) tilts by about `u k` relative
  per rounding. The plane value moves by that tilt times the distance in the
  box, inside `C1 u k dz`. `C1 = 8` is an operation count rounded up [I].
  `bound_check.py` gives a worst measured/bound ratio of 0.333 over the
  families at k 9e8, offsets 1e3 and 1e5, H 1 and 100 [M `bound_check.txt`].
  This is a sample, not a proof. Step 3 of the edit list writes the count.
- The assumed coordinate magnitude: `M` is the triangle's own max |x|, |y|
  (+ the PointReach margin). The loader does not recentre
  (`mesh.rs:54-140`, f32 to f64 times scale [C]). A UTM STL near 5e9 mm gives
  a cancellation term near `16 u 5e9 / |nz|`, which is above 5e-5 for most
  slopes [I]. The rule then turns off the skip for those triangles; it does
  not give a wrong bit.

E2.5 Per cutter. The vertex and edge bounds do not depend on the cutter. The
facet value is `cc_z + r2 n.z - center_height` (`tool/mod.rs:874-884` [C]),
so the plane error enters once; `r2 n.z` and `center_height` are the same
for each point of the triangle. `vbit.rs:275` and `tapered_ball.rs:265` have
their own `facet_drop` with the same `|n.z| < 1e-12` skip [C]; their facet
point also comes from `contains_point_xy` and `z_at_xy` [I, not each line
read]. The `Line` floor adds about 1e-13 mm (`tool/mod.rs:349-351` [C]),
inside the reserved half.

### E3. Verdict

(a) Bound: `max value <= bbox.max.z + pad_z`, contact within `pad_xy` of
the box, with the formulas of 2.1. (b) 1e-4 does not cover each `Within`
triangle. It covers a `Within` triangle with `pad_z, pad_xy <= 1e-4`; the
design asks for `<= 5e-5` to keep the reserve. It never covers `Ill`.
(c) Counter cases:

- Ill [M `case_ill_g3.txt`]: sliver class `ill`, top 1.1922480829077982,
  plateau 1.22 first. 716 of 2276 points differ. Largest gap 0.034632710972891
  mm at (192.14858246977616, 26.337883372280245): G3 gives 1.22, the
  reference gives 1.254632710972891. That value is 0.0623 mm above top +
  slack.
- Within at 1e3 [M `case_within_g3_H100.txt`, seed 7, H 100, k 9e8]: margin
  1.51e-5, nz 1.0006e-10, facet value 100.00155866248433 (1.5587e-3 over
  top, 15.6 slack). G3 and floor give 100.00082933124216; gap 7.293e-4 mm.
  Pads: pad_z 0.0251, pad_xy 4.15e-7 [M `fixed.txt`].
- Within at 1e5 [M `case_within_g3_far.txt`, seed 7, H 100, k 1e6]: nz
  9.40e-8, 4.64e-4 over top, gap 1.820e-4 mm. pad_z 2.67e-3; without the
  cancellation term 3.18e-6 [M `fixed.txt`]. So the cancellation term is
  necessary.
- H 20 at 1e3: over 4.40e-4, gap 1.698e-4 [M `case_within_g3_H20.txt`]. At
  offset 0 no case: over 6.1e-7 [M]. Search: exact weight stays `<= 2.33e-8`;
  over/H reaches 1.07e-4 at k 9e8 and offset 1e3, and stays `<= 2.3e-8` at
  offset 0 [M `search_within.py`]. So the coordinate magnitude, not the
  weight, drives the `Within` cases.

`fixed.txt` [M]: HEAD G3 is RED on the three cases. The designed guard (on
G3 and, as its own check, on `can_raise`) is green. Injections a, b and c are RED as listed in
section 4.

### E4. The pub-field trap

`Triangle` fields are `pub` (`geo.rs:155-160` [C]). The only in-place write
is `tilted.normal = ...` in a unit test (`geo.rs:757` [C]). Other mesh
transforms rebuild: `TriangleMesh::from_raw` (`mesh.rs:352-370` [C]),
`translate_mesh` in `compute/simulate.rs:3501` [C], `fix_winding` through
`Triangle::new` (`mesh.rs:295` [C]). `io/step_input.rs:250` swaps index
triangles only [C]. The rg for `.normal =`, `.v[i] =`, `.bbox =` on faces
found no other write [C]. Private fields with accessors are an alternative;
the blast radius is every `.v`, `.normal`, `.bbox` reader, so this design
does not take it.

### E5. Fixture counts

Load as `from_stl_scaled` (f32 to f64, file vertex order) [C]. The class
depends on vertex order: oak face 1139368 is `Ill` in stored order [M
`oak_worst.txt`].

| Mesh | tris | Never | Ill | max pad_z | max pad_xy | flag false (count_half.txt) |
|---|---|---|---|---|---|---|
| `crates/rs_cam_core/tests/fixtures/terrain.stl` | 214997 | 762 | 0 | 8.3e-8 | 3.0e-6 | 0 |
| `planning/fixtures/rivmap100/rivmap_export/terrain.stl` | 131962 | 0 | 0 | 1.77e-7 | 3.0e-6 | 0 |
| wanaka `back_target_s1.stl` | 631841 | 3565 | 0 | 6.46e-7 | 1.33e-5 | 0 |
| wanaka `hollow_s1.stl` | 623501 | 0 | 0 | 8.5e-8 | 4.8e-7 | 0 |
| wanaka `lakes_s1.stl` | 622 | 0 | 0 | 1.5e-8 | 4.0e-7 | 0 |
| wanaka `relief_sheet_s1.stl` | 650678 | 0 | 0 | 1.40e-7 | 9.5e-6 | 0 |
| wanaka `block_back_s1.stl` | 8352 | 3565 | 0 | 6.46e-7 | 1.33e-5 | 0 |
| wanaka `oak_block_s1.stl` | 1402528 | 218907 | 1 | 2.97e-4 | 1.33e-5 | 19 (1 Ill, 18 facet) |

Sources: `fixture_counts.txt`, `count_half.txt` [M]; the wanaka meshes are
in `/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_21/`.
`planning/rivmap_block_job/nz_wanaka_21.toml:356-397` uses back_target,
hollow, lakes and relief_sheet [C]. No `.toml`, `.json` or `.rs` in
`planning/`, `crates/` or `/home/ricky/cnc_jobs` names `block_back_s1` or
`oak_block_s1` [C, rg].

Other facts from the same runs [M `fixture_counts.txt`]:

- No mesh has a `Within` triangle with `|nz| < 1e-12` (`count_half.txt`).
- No edge has `1e-8 |dz| > 1e-4`.
- The HEAD margin `1e-5 W + 1e-12 size` is above 1e-4 for 116, 136, 2655,
  727, 188, 1034, 1938 and 52017 triangles (table order). So the
  `PointReach` margin alone does not prove the G3 XY pad. The per-triangle
  `pad_xy` (max 1.33e-5) does prove it on each mesh.
- Oak, five `Within` facets with pad_z > 1e-4, sampled in stored order (a
  sample, not a bound) [M `oak_worst.txt`]: max (z - top) is -1.41e-3,
  -1.96e-3, -1.22e-1, -1.40e-2 and +1.467e-6. No oak triangle gave a value
  above top + slack in the sample.

### E6. Alternatives

- Raise the constant. Rejected: no finite constant covers `Ill`, and the
  `Within` bound grows with `M / |nz|` without limit.
- A per-triangle float pad in place of the flag (`bbox.max.z + pad`).
  Rejected: it changes the `CellCut` arithmetic (a per-cell max pad) and the
  `can_raise` comparison for no gain on any fixture (E5: no flips).
- A class guard in G3 only (no pads). Rejected: injection b shows that the
  `Within` cases stay red [M `fixed.txt`].
- Keep the level skip for an `Ill` level triangle (P1 is exact). Not taken:
  one flag for every reader; no fixture has such a triangle.

### E7. Scripts

`model.py` (bit-exact copies with file:line), `case_ill_g3.py`,
`case_within_g3.py`, `search_within.py`, `bound.py`, `bound_check.py`,
`fixture_counts.py`, `count_half.py`, `probe_edge.py`, `oak_worst.py`,
`fixed.py`. Python floats are IEEE binary64 with no FMA, so the copies match
the Rust results bit for bit [I].
