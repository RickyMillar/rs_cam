# GEN_DROPCUTTER3: a zero floor for the flat end mill and a per-cell skip in the drop query

Status: design only. No code changed. Base: `fb1fd743b`. Date: 2026-12-12.

## 1. Recommendation (five lines)

1. Give `FlatEndmill` a new floor `ProfileFloor::Zero`. It turns on the seed threshold that the tapered ball already uses.
2. Add the rule `Triangle::is_level`. For a flat end mill, every value of a level triangle is exactly its z. Skip it when that z is at or below `cl.z`.
3. Add one `CellTop` record per index cell (the highest triangle top, an all-level flag, an all-well-conditioned flag). `point_drop_cutter` lists no triangle of a cell that cannot raise the drop.
4. All output stays bit-identical. The proof is in §2.4. The sentry compares `z` and `contacted` (the only fields of `CLPoint`) with the HEAD loop.
5. Derived saving on wanaka: about 50 to 55 s of 430 s (i2 heightmap about 38 s, i1 adaptive about 17 s). Benchmark: about 0.9 s. Stop line: §5.

## 2. The decided design

### 2.1 Types and functions

| Item | Where | Owner of |
|---|---|---|
| `ProfileFloor::Zero` (new variant) | `tool/mod.rs`, enum at line 208 | the fact "h(rho) = 0.0 on the whole disc, `normal_length` 0, `center_height` 0" |
| `FlatEndmill::profile_floor` returns `Zero` | `tool/flat.rs:34` | – |
| `Triangle::is_level(&self) -> bool` | `geo.rs`, `impl Triangle` (after `new`, line 164) | THE level rule (one owner) |
| `DropEnvelope::can_raise`, new `Zero` arm | `tool/mod.rs:308` | the per-triangle skip |
| `CellCut { bar: f64, level: bool }` and `CellCut::skips(top: CellTop) -> bool` | `tool/mod.rs`, beside `DropEnvelope` | THE per-cell skip rule |
| `DropEnvelope::cell_cut(threshold) -> Option<CellCut>` | `tool/mod.rs` | when a cut exists |
| `CellTop { top: f64, all_level: bool, all_within: bool }` | `mesh.rs`, beside `SpatialIndex` | per-cell data |
| `SpatialIndex.cell_tops: Vec<CellTop>` (new field) | `mesh.rs:415`, filled in `build` (line 465) | – |
| `SpatialIndex::with_query_cut(cx, cy, radius, skip: impl Fn(CellTop) -> bool, f)` | `mesh.rs`, beside `with_query` (line 600) | the cut cell walk |
| `seed_threshold(x, y, mesh, seed, cutter, envelope) -> f64` | `surface/dropcutter.rs`, private | THE seed pass (one owner for `Line` and `Zero`) |

No legacy path: `drop_over_candidates` loses its inline `match` (dropcutter.rs:76-83) and calls `seed_threshold`. `mesh.rs` does not import `tool`. The cell rule reaches the index only as the closure `skip`.

### 2.2 The rules, exactly

`Triangle::is_level` (geo.rs):

```rust
pub fn is_level(&self) -> bool {
    self.bbox.min.z == self.bbox.max.z
        && self.bbox.max.z.is_finite()
        && self.normal.x == 0.0
        && self.normal.y == 0.0
        && self.normal.z.abs() == 1.0
}
```

`can_raise` (tool/mod.rs:308). G3 (`drop_cutter_can_contact`) still runs first, unchanged. `Zero` and `Line` share ONE body. Only the floor value `lift` differs, and the `point_acceptance` guard stays for both:

```rust
let lift_of = match self.floor {
    ProfileFloor::Off => return true,
    ProfileFloor::Zero => {
        if tri.is_level() {
            let z0 = tri.bbox.max.z;
            // A NaN in cl.z or threshold: both tests are false, evaluate.
            return !(z0 <= cl.z || z0 < threshold);
        }
        None
    }
    ProfileFloor::Line { tan_alpha, offset } => Some((tan_alpha, offset)),
};
let bar = if threshold > cl.z { threshold } else { cl.z };
if !bar.is_finite() { return true; }
let margin = /* the HEAD point_acceptance match: Ill, Never, non-finite margin -> return true */;
let lift = match lift_of {
    None => 0.0,
    Some((tan_alpha, offset)) => { /* HEAD dx, dy, delta */ (delta / tan_alpha + offset).max(0.0) }
};
!(tri.bbox.max.z + DROP_CONTACT_SLACK_MM - lift <= bar)
```

The `Line` result keeps every bit of HEAD: the same operations run in the same order on the same values.

Caution: the level test against `threshold` MUST stay strict (`<`). A non-strict test skips the triangle that gave the threshold (§4, injection I1).

`CellCut::skips` (tool/mod.rs):

```rust
fn skips(&self, cell: CellTop) -> bool {
    let strict = cell.all_within && cell.top + DROP_CONTACT_SLACK_MM <= self.bar;
    let level = self.level
        && cell.all_level
        && (cell.top < self.bar || (cell.top <= self.bar && self.bar != 0.0));
    strict || level
}
```

`DropEnvelope::cell_cut(threshold)`:

- `Off`: `None`.
- `Line`: `Some(CellCut { bar: threshold, level: false })` when `threshold` is finite, else `None`.
- `Zero`: `Some(CellCut { bar: threshold, level: true })` when `threshold` is finite, else `None`.

`CellTop` per cell (built in `SpatialIndex::build` by one pass over `cell_starts` / `cell_items`):

- `top` = the maximum of `faces[i].bbox.max.z` over the items of the cell. Use `f64::NAN` if any item has a NaN top, or if the cell is empty.
- `all_level` = the cell is not empty and `faces[i].is_level()` for every item.
- `all_within` = the cell is not empty and `mesh::point_acceptance(&faces[i])` is `Within { margin }` with a finite `margin` for every item. Compute one flag per triangle first, then reduce per cell. Reason: `contains_point_xy` accepts a facet point on an ill-conditioned sliver millimetres outside the triangle (the `query_rect_into` doc, mesh.rs:740-780), and `z_at_xy` then extrapolates the plane above `bbox.max.z + SLACK`. G3 at HEAD tests that bound only against `cl.z`; a test against the higher `threshold` is safe only for `Within` triangles.
- A NaN `top` makes every comparison in `skips` false: the cell is never skipped.

`with_query_cut` (mesh.rs). It is `query_rect_into` with one change in the multi-cell loop:

- Compute the axis cell of `(cx, cy)` with the same expression as `cell_triangles_at` (mesh.rs:843).
- In the cell loop, if the cell is not the axis cell and `skip(cell_tops[cell_idx])` is true, `continue`. Do NOT set a bit in `seen` for its items.
- The single-cell fast path stays (that cell is the axis cell, so no skip).
- Share one body with `query_rect_into`: give the private body a `skip` parameter. `query_rect_into` passes `|_| false`. No second copy of the walk.

`point_drop_cutter` (dropcutter.rs:16):

```rust
let envelope = DropEnvelope::of(cutter);
let seed = index.cell_triangles_at(x, y);
let threshold = seed_threshold(x, y, mesh, seed, cutter, &envelope);
let run = |candidates: &[usize]| {
    let mut cl = CLPoint::new(x, y);
    drop_pass(&mut cl, threshold, mesh, candidates, cutter, &envelope);
    cl
};
match envelope.cell_cut(threshold) {
    Some(cut) => index.with_query_cut(x, y, cutter.radius(), |c| cut.skips(c), run),
    None => index.with_query(x, y, cutter.radius(), run),
}
```

`seed_threshold`: `NEG_INFINITY` for `Off`. For `Line` and `Zero`: a `drop_pass` over `seed` on a scratch `CLPoint`, with threshold `NEG_INFINITY`; return its `z`.

`drop_over_candidates` (the tier map door, `maps/tier_map.rs:633`, `:657`) keeps its signature: `seed_threshold`, then `drop_pass`. It gets the `Zero` arm, but no cell cut.

### 2.3 What does not change

- `BallEndmill`, `BullNoseEndmill`, `VBitEndmill` keep `Off`. Their profile has a nonzero height off the axis. No proof exists that their edge formulas round to a value at or below the level z, so they get no tie rule.
- `drop_cutter_can_contact`, `DROP_CONTACT_SLACK_MM`, the flat drop formulas and the order of `cell_items` do not change.
- `ProfileFloor::at` has readers only in the tests of `tool/tapered_ball.rs` (lines 411, 420) [C, `rg "floor.at("`]. `Zero` returns `Some(0.0)`; no product path reads it.
- `budget/` has no estimate of the `SpatialIndex` size [C, `rg -i "spatial_?index|cell_items" src/budget` finds nothing], so the preflight numbers and `summary.json` do not see `cell_tops`.
- No code in `src/` builds a `Triangle` without `Triangle::new` [C, `rg "Triangle \{"`]. So for product meshes, the normal test of `is_level` follows from the bbox test (P5). It stays as the guard for a hand-built triangle (pub fields).
- The push cutter (`push_cutter_triangle_hull`) does not change.

### 2.4 Proof of bit identity

Facts read in the code [C]:

- `CLPoint` has four fields: `x`, `y`, `z`, `contacted` (tool/mod.rs:35-44). `update_z` writes only when `z > self.z` and sets `contacted` only then (mod.rs:57-60).
- The flat drop of one triangle (default `drop_cutter`, mod.rs:816) writes only these values:
  - vertex: `v.z - h`, where `h = Some(0.0)` or `None` (flat.rs:70-72, mod.rs:739);
  - edge: `p1.z + t * dz` (flat.rs:140), and no write if the XY length is below `1e-20` (flat.rs:107);
  - facet: `cc_z + r2 * n.z - center_height` (mod.rs:750-790). For the flat end mill, `r2` = 0 and `center_height` = 0. A zero XY normal takes the guard branch `(0.0, 0.0)` (mod.rs:759), so `cc = cl`.

P1. Every value of a level triangle compares equal to `z0` (or it is NaN, or no write occurs):

- The three vertex z values are equal (bbox min = max), so `dz = 0.0` exactly. Then `t * dz` is `±0.0` (or NaN for a non-finite `t`), and `p1.z + ±0.0` compares equal to `z0`.
- `v.z - 0.0` = `v.z`.
- Facet: `z_at_xy` (geo.rs:243-252) gives `d = -(±0 + ±0 + nz*z0)` with `nz = ±1`, so `d = -nz*z0` exactly. Then `-(±0 + ±0 + d)/nz = z0` exactly for a finite `cl`. A NaN `cl.x` gives NaN, and `update_z(NaN)` writes nothing.
- Only the sign of a zero can differ, and only when `z0` is zero.

P2. The per-triangle level skip is exact.

- Case `z0 <= cl.z`: by P1, no value is `> cl.z`, so HEAD writes nothing for this triangle now, and `cl.z` only rises. No bit changes.
- Case `z0 < threshold`: every value is strictly below `threshold <= final z` (proof on `drop_over_candidates`, dropcutter.rs:37-62). The triangle is never the first writer of the final `z`.

P3. The non-level `Zero` case is the `Line` body with `lift = 0`. It keeps the `point_acceptance` guard: an `Ill` or `Never` triangle, or a non-finite margin, is evaluated. For a `Within` triangle, items 1-4 of the `can_raise` proof (tool/mod.rs:256-296) hold with `max(L, 0) = 0` (the flat `h` is `0.0`, which is `>= 0`). So every value is `< bbox.max.z + SLACK <= bar`, strictly below the final `z`.

P4. The cell cut is exact.

- A `strict` skip needs `all_within`: every item is `Within`, so by P3 (and, for `Line`, by item 4 with any floor `>= 0`) every value is `< top + SLACK <= threshold`.
- A `level` skip: every item is level with `z0 <= top`. If `top < threshold`, all values are strictly below. If `top == threshold != 0.0`, a value can equal the final `z`, but it is nonzero, and equal nonzero doubles have the same bits. The witness (next bullet) survives, so the main pass writes a value `>= threshold` and `contacted` ends true, as at HEAD. The case `threshold == 0.0` is excluded: the sign can differ.
- The witness survives: the triangle that gave `threshold` is in the axis cell, which is never skipped. A skipped cell sets no bit, so the witness keeps a position in the list.
- The order holds: a triangle that is in no skipped cell keeps its first-occurrence cell, so the survivors keep their HEAD relative order. A triangle that moves later (its first cell was skipped) is in a skipped cell, so its values are covered by the two bullets above.

P5. `is_level` is true for a level triangle from `Triangle::new` [I]: with `e1.z = e2.z = 0`, the cross product gives exact `±0.0` in x and y, and `sqrt(c*c) = |c|` in IEEE arithmetic, so `normal.z = ±1.0`. A triangle that fails this test is only evaluated (no skip), so a false `false` costs speed, not bits.

## 3. Edit list (in order, with a gate after each step)

Run each cargo command through `scripts/cargo_lane.sh` with `timeout`. Base nets: `GEN_DROPCUTTER_REPORT.md` (core `--lib` 8 red at HEAD, `base_nets/core_lib_red_at_head.txt`; opgolden 36 change lines at base; viz `--lib` 735 ok; mcp 41 ok; cli 129 ok).

1. **Sentry first** (§4). Add the new cases to `crates/rs_cam_core/tests/the_drop_floor_changes_no_bit_g_dropfloor.rs`. Gate: the file compiles and is green at HEAD (the oracle equals HEAD by construction).
2. **`Triangle::is_level`** in `geo.rs`, with a unit test: random level triangles from `Triangle::new` give `true`; a triangle with one vertex 1e-12 higher gives `false`; NaN and `inf` z give `false`. Gate: `cargo test -p rs_cam_core -q --lib is_level`.
3. **`ProfileFloor::Zero`**, the `can_raise` arm, `ProfileFloor::at` (`Zero` gives `Some(0.0)`), `seed_threshold` in dropcutter.rs, and `FlatEndmill::profile_floor` returns `Zero`. Update the doc on `ProfileFloor` and on `can_raise` (add P1 and P2). Gate: the sentry; `--test geometry_cache_g8`; `tool/` folder sentries (tool/CLAUDE.md); `--lib` drop tests (`--lib dropcutter`, `--lib tool::`).
4. **`CellTop`, `cell_tops`, the shared walk body, `with_query_cut`** in mesh.rs. Gate: `--test geometry_cache_g8` (the CSR stays element-equal), `--test an_off_grid_query_reads_no_band_perf5`, `--test drop_cutter_off_mesh`.
5. **`CellCut`, `cell_cut`, and the new `point_drop_cutter`**. Gate: the sentry, all its injections red (§4), then the surface folder sentries (surface/CLAUDE.md line 40).
6. **Docs.** `tool/CLAUDE.md` invariant "`profile_floor`: only on the tapered ball" becomes "tapered ball (`Line`) and flat (`Zero`)". `surface/CLAUDE.md`: name `seed_threshold` and the cell cut. Keep each file under 4,000 characters.
7. **Wide gates.** core `--lib` against the 8-red base; opgolden against base (36 lines); viz `--lib`; mcp; cli; full clippy (root CLAUDE.md).
8. **Lead runs.** Benchmark two runs: `IDENTICAL`, `job.nc` byte-equal (GEN_SLAB_REPORT §5 method). Wanaka 0.1 mm job: `job.nc` byte-equal and `summary.json` equal to the `fb1fd743b` run; note the stage times of i1 and i2.

## 4. Sentry and injections

Sentry: `the_drop_floor_changes_no_bit_g_dropfloor` (extend; do not add a new file). Its `oracle` (line 139) is the HEAD loop. `assert_same` (line 185) already compares `z.to_bits()` and `contacted`, which are all the output fields of `CLPoint`.

New meshes and cases:

- `terraces()`: level plateaus at several heights (one at `z = 0.0`, one at `-0.0`, others nonzero) with steep risers between them. Build a plateau triangle that spans more than one index cell.
- `level_tie()`: a level triangle that gives the threshold, also present in a cell before the axis cell in cell-major order, and the only triangle at that height.
- `near_level()`: a triangle with one vertex `1e-12` mm higher (fails `is_level`) next to level ones.
- `bad_level()`: level triangles with a NaN or `inf` z, and one hand-built level triangle (struct literal, pub fields) with a tilted normal.
- `sliver()`: a steep non-level sliver (an ill-conditioned triangle that `point_acceptance` calls `Ill`) whose plane extrapolates above its `bbox.max.z + SLACK` near the CL point, inside a cell whose top is below the threshold.
- Cutters: `FlatEndmill` bare and wrapped in `ToolDefinition` (the `wrapped` helper, line 51), two radii, one bigger than the index cell.
- Call `point_drop_cutter` and the tier-map door (`drop_over_candidates`) on the lattice of `points()`.
- A non-vacuity check: the share of cells skipped by the cut and the share of level triangles skipped by `can_raise` are both above zero on `terraces()` (the pattern of `floor_skip_share`, line 353).

Injections that must go red (run each once, then revert):

| # | Injection | Red case |
|---|---|---|
| I1 | `z0 < threshold` becomes `z0 <= threshold` in the `Zero` arm | `level_tie` (the witness is skipped, the final `z` falls) |
| I2 | drop `&& self.bar != 0.0` in `CellCut::skips` | `terraces` at `±0.0` (sign of zero) |
| I3 | allow the skip of the axis cell in `with_query_cut` | `level_tie` |
| I4 | a skipped cell sets its bits in `seen` | `level_tie` (the witness is lost from the axis cell) |
| I5 | `is_level` without the normal test (bbox only) | `bad_level`: the hand-built level triangle with a tilted normal (its facet value is not `z0`) |
| I7 | `strict` in `CellCut::skips` without `cell.all_within` | `sliver` |
| I8 | the `Zero` non-level case skips the `point_acceptance` match | `sliver` |
| I6 | `CellTop.top` takes `bbox.min.z` instead of `bbox.max.z` | `terraces`: a riser cell is skipped by the strict rule, and a riser value is lost |

## 5. Stop rules

- Any bit difference in the sentry, the benchmark (`IDENTICAL`), `job.nc` or `summary.json`: stop and report. Do not loosen the rule to "close".
- An injection that stays green: stop. Fix the sentry first.
- The `sliver` mesh cannot be built so that I7 and I8 go red: stop and report. Do not ship the strict cell skip without a red I7.
- The wanaka i2 heightmap stage time falls by less than 50 % (derived: 76 % of its drop time): stop and report the count of `is_level` triangles on `back_target_s1.stl`. The model expects 96.1 %.
- The benchmark `generate_s` rises by more than its noise (0.3 to 0.8 s, GEN_SLAB_REPORT §5): stop and report.
- Do not add a floor or a tie rule for the ball or the bull nose in this stage.
- Do not change the heightmap cell size (see E8, question 1).

## Evidence (for the lead)

### E1. Attribution on wanaka [M `~/.cache/rs_cam_simperf/wanaka_prof/`]

Method: 350404 samples at 99 Hz on 24 CPUs, no call chains. The windows come from the stage times in the job log. Log time = perf time − 228595.578930. For each window: wall-equivalent drop seconds = window wall × (drop samples / all samples in the window). "Drop" = `can_raise`, `query_rect_into`, `drop_over_candidates`, `drop_cutter_can_contact` and the cutter drop symbols. Busy threads = samples / (99 × wall). The `rs_cam-budget-w` thread (13832 samples, all kernel) is left out.

| Window | Wall | Busy threads | Drop samples | Drop wall-eq | Note |
|---|---|---|---|---|---|
| i1 heightmap (18 mm flat) | 0.91 s | 19.0 | – | 0.68 s | parallel |
| i1 adaptive (18 mm flat) | 29.77 s | 1.2 | 2631 | 21.66 s | 99 % on the main thread; flat 2013, `push_cutter_triangle_hull` 291 |
| i2 heightmap (6 mm flat, rest) | 52.63 s | 20.0 | 98473 of 103991 | 49.84 s | 994.7 CPU-s; `can_raise` 36417, `query_rect_into` 26552, `drop_over_candidates` 11876, flat 23505 (edge 11399, drop 7839, facet 4263); even over 24 threads |
| i2 adaptive | 109.27 s | 1.3 | – | 1.64 s | not drop-bound: `step_load_on` 4176, `wall_read` 2472 |
| i17 heightmap + adaptive (relief) | – | – | – | 1.49 s + 4.47 s | |
| i21 scallop (tapered ball) | – | – | – | 3.63 s | |
| carve window | – | – | – | 2.71 s | tapered-ball drops |
| i22 scallop (tapered ball) | – | – | – | 7.14 s | |
| closing simulation | – | – | – | about 0 | |

- The i2 heightmap holds 78 % of all drop samples (98473 of 125395). It is parallel: about 1 wall second per 20 CPU seconds.
- i1 adaptive is serial: one CPU second is one wall second.
- What the data cannot attribute: without call chains, the drop samples in i1 adaptive cannot be split between its callers. The callers are `max_mesh_z_along_line` (adaptive3d/path.rs:1854), `try_emit_stay_down_link` (path.rs:2082), `entry_ramp.rs:132` and `chord_lift.rs:52`. All of them call `point_drop_cutter` [C], so the cut reaches all of them.
- The i2 heightmap has 25 times more cells than the tool rule asks for [I]: it reads the stock grid (log `cell_mm=0.1`, path.rs:1153), while `cell_size = (tool_radius / 6.0).max(tolerance)` (path.rs:1103) gives 0.5 mm for R = 3.

### E2. Why `can_raise` shows 12.5 %, and why `Off` cannot leave early

- With `Off`, `can_raise` is G3 only, once per listed candidate [C mod.rs:308-314].
- Model, back_target, R = 3 [M model, `probe3.py` in the scratchpad, from the wanaka STL]: 256.5 candidates per heightmap cell, 160.6 pass G3, 1.22 writes. 153.7 of the 160.6 are level triangles whose top equals the current `cl.z`: the slack lets the tie through G3 (mod.rs:68-90).
- 96.1 % of the back_target triangles are level. 88.3 % of its index cells hold only level triangles.
- An `Off` drop cannot skip a cell or a tie without a threshold and per-cell data. HEAD has neither. The loop walks every candidate.

### E3. The model of the cut [M model]

Index rule of `build_auto` reproduced (mesh.rs:437). Flat drop evaluated per triangle in numpy.

| Mesh, R | Cells (cell mm) | Level tris | Candidates | G3 pass | Plain cell skip | Level cell skip | Listed after |
|---|---|---|---|---|---|---|---|
| back_target (631841 tris), R = 3 | 79756 (1.417) | 96.1 % | 256.5 | 160.6 | 0.98 of 27.3 cells | 23.8 of 27.3 cells | 42.0 |
| back_target, R = 9 | same | same | 1657.8 | 1314.2 | – | 165.5 of 184.9 cells | 143.1 |
| relief_sheet (650678 tris), R = 9 | – | 0.006 % | 2442.5 | 97.7 | 146.1 of 294.1 cells | 0 | 1169.0 |
| rivmap100 terrain (131962 tris), R = 3 | 16900 (0.779) | 0.10 % | 695.9 | 49.6 | 33.1 of 74.2 cells | 0 | 397.4 |

- The seed threshold alone does not pay on back_target: 184.6 evaluations including a seed of 25.7, against 160.6 G3 passes.
- On rivmap100, seed plus main pass give 50.8 evaluations against 49.6 at HEAD (+2 %). The strict cell skip pays for that.
- The model does not apply the `all_within` flag. A cell with one `Ill` or `Never` triangle loses the strict skip, so the "Plain cell skip" column is an upper bound [I].

### E4. Memory cost [I from E3]

- `CellTop` is 16 bytes (one `f64`, two `bool`, padding). back_target: 79756 × 16 B = 1.28 MB per index. relief_sheet: similar. rivmap100: 16900 × 16 B = 0.27 MB.
- The build adds one pass over `cell_items` (2059077 items on back_target).

### E5. Derived saving [I]

i2 heightmap (49.84 s wall-eq of drop):

- Walk cost (`can_raise` + `drop_over_candidates`, 48293 samples) scales with listed plus seed: (42.0 + 25.7) / 256.5 = 0.26.
- `query_rect_into` (26552) scales with listed items: 42.0 / 256.5 = 0.16. Use 0.2 for the per-cell overhead (27 cells are still visited).
- Flat evaluations (23505) fall from 160.6 to about 34 (seed plus non-level plus writes): 0.21.
- New drop share ≈ (48293 × 0.26 + 26552 × 0.2 + 23505 × 0.21) / 98350 ≈ 0.24. Saving ≈ 0.76 × 49.84 ≈ 38 s.

i1 adaptive (serial): 2631 − 291 (push cutter) = 2340 samples on the `point_drop_cutter` path ≈ 19.3 s. Listed 1657.8 → 143.1 plus seed (×0.10); evaluations 1314 → about 30. Saving ≈ 0.9 × 19.3 ≈ 17 s. This is the less certain number: the callers in this window are not split (E1).

Relief ops (17, 21, 22): no level triangles. The strict cell skip applies to op 17 (flat, listed 2442 → 1169) and to the tapered-ball ops (cell counts not modelled). Their drop wall-eq is 5.96 s (op 17) and 13.5 s (ops 21, 22, carve). Gain there: positive, not derived.

Wanaka total: about 55 s of 430 s (7:10) [I].

Benchmark: the flat drop windows hold `can_raise` + `query_rect_into` = 0.60 s (heightmap) + 1.49 s (adaptive walk) [M GEN_DROPCUTTER2_DESIGN.md E2, prof2]. Listed candidates fall to 0.57. Saving ≈ 0.43 × 2.1 ≈ 0.9 s, less the +2 % evaluations [I].

### E6. Alternatives

| Alternative | Exact? | Pays on wanaka? | Verdict |
|---|---|---|---|
| a. Seed threshold only (`Line { 0, 0 }` for flat, the Stage 2 of GEN_DROPCUTTER2) | yes | no: 184.6 evaluations against 160.6 (E3) | rejected |
| b. Plain per-cell max z only (strict skip) | yes | no on back_target (0.98 of 27.3 cells); yes on relief and rivmap100 | kept as half of `CellCut` |
| c. Level tie rule per triangle only (no cell data) | yes | evaluations yes, walk no (256.5 still listed) | kept as half of the design |
| d. A per-triangle record array for `can_raise` | yes | a cache gain only, not derivable | deferred |
| e. Floor for ball and bull nose | not proven | no such tool in the wanaka job | not in scope |

### E7. `lowest_surface_dist_sq` (8.0 % on wanaka, 1.2 % on the benchmark)

- It lies in the closing simulation (stock/radial_profile.rs:379; 31045 samples; the simulation window is 107.7 s at about 12.9 busy threads) [M, C].
- Its share probably scales with the tapered-ball tools and the dense relief mesh, which the benchmark does not have [I].
- The simulation is out of scope for this stage.

### E8. Operator questions

1. The i2 rest heightmap uses the 0.1 mm stock cell, not the tool rule of 0.5 mm (25 times more cells, E1). A change moves the output, so it is not exact. Do you want a separate, non-exact study of it?
