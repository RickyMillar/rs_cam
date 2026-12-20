# Op 44 gouge on a straight sea edge: diagnosis (2026-12-20)

Status: diagnosed; red sentry written; production code not changed.
Subject: `STAGE1.md` section 5 (op 44 of `T_sea_R3__R1all`, 6 mm ball R3, `iso_field = true`,
boundary = a selection of the sea outline DXF, offset 0).

## 1. Answer: where the intermediate points go

They never exist. Cause (a) is correct, with one detail: the region ring that has no sample bound
is the SEED ring (the boundary itself), not the offset rings.

1. `crates/rs_cam_core/src/finish/scallop/research.rs:415-418`: with machining-boundary regions,
   each region polygon is the ring boundary as it is. Without regions, the hand-built mesh-bbox
   rectangle (`research.rs:303-348`) is sampled every flat-ground stepover.
2. `crates/rs_cam_core/src/finish/scallop/ring_generation.rs:399` (exterior) and `:422` (holes):
   the seed ring is `ring_to_3d(&boundary.exterior, ..)`. It does NOT go through the ring
   `FlattenPolicy` with `max_segment_mm` (`ring_generation.rs:573-582`,
   `RingSampleBound::FlatGroundStepover`, `scallop.rs:597-615`). Only the offset rings get that
   bound (`polygon.rs:1526-1533` `flatten_ring` -> `subdivide_ring`). The bound exists because a
   straight run "gets none" of the deviation-budget points (comment `ring_generation.rs:525-531`);
   the seed ring is the one ring that it does not reach. Both ring sources pass this line: the
   iso-field branch (`ring_generation.rs:432`) starts after the seed lift.
3. So a straight region edge is one chord between two corner points. Only `refine_chord`
   (`surface/chord_refine.rs:282-439`, called at `ring_generation.rs:228`) adds points. It splits
   at the worst probe and recurses with `CHORD_REFINE_MAX_DEPTH = 5` (`chord_refine.rs:269`): at most
   2^5 - 1 = 31 interior points per chord, and a piece at depth 0 returns `false` with no probe
   (`chord_refine.rs:289-291`). `refine_ring_chords` ignores that `false`
   (`ring_generation.rs:208`, "this function ignores its return value"). A long edge over relief
   with more features than the cap can split ships its depth-capped pieces as straight feeds under
   the surface.
4. Evidence on the real edge (G-code lines 30437-30453): the edge runs X212.098 -> X400.627 at
   Y50.432, 16 interior points (<= 31). The two ends sit on the drop surface (13.012 / 13.012,
   14.902 / 14.900 in the re-run below). A Python re-run of `refine_chord` (appendix; the tip drop
   is a 0.1 mm ray-cast grid, not the exact drop-cutter) returns `tracks: False` (the depth cap
   binds) with 18 interior points; 3 of the 16 G-code X values match within 0.01 mm (215.097,
   231.963, 370.268) and 8 within 0.4 mm (one probe step is 0.375 mm). The grid drop moves the
   argmax of some probes, so the two lists do not match point for point.
5. Cause (b) is not the mechanism. The sentry (section 3) reproduces the gouge on the GENERATOR
   output, before any dressup, arc fit, clip or emitter. A region whose straight edge already has
   a vertex every 1 mm (the sample bound is 1.091 mm) makes both entry points green with no other
   change (experiment below). `merge_linear_runs` (`dressup/condition.rs:54`) uses
   `simplify_path_3d` (`toolpath.rs:675`), a 3D Douglas-Peucker: a point that leaves the 3D line by
   more than the tolerance stays. It cannot remove a 1.5 mm Z feature; op 44 has
   `segment_merge = false` in any case.

## 2. Blast radius

A scallop op hits the path when `boundary_regions` is `Some` (`finish_raster.rs:115-150`, from
`Territory::regions`, `compute/execute/territory.rs:326-333`) and a region edge (exterior or hole)
is longer than the sample bound over relief:

| Source of the regions | Where | Exposed |
|---|---|---|
| Boundary `Selection` (op 44) | `session/compute/generation.rs:373-385` | yes |
| Boundary `PlannedTierRegions`, `DerivedRestRegions` | `generation.rs:324-372`, `386-402` | yes where an edge is long and straight (a tier-map region on the map border) |
| No boundary, but obstacles in the setup | `territory.rs:390-405` (`open_rectangle`, `:488-503`: 4 corners, keep-out holes) | yes: the open rectangle has 4 vertices |
| Boundary off, no obstacles (`nz_wanaka_wide_r1.toml` op 45: `boundary.enabled = false`, no setup obstacles) | `research.rs:303-348` | no: the rectangle is sampled every flat-ground stepover |
| Boundary `Stock` / model containment | `generation.rs:425-437`: `pre_boundary_regions` stays `None` | no (same rectangle; the post-clip runs later) |
| Unified finish mid-steep band (iso-field scallop on band regions) | `finish/unified_finish/band_kernels.rs:210` | yes where a band edge is long and straight; not measured |

So op 45 of the real job does not take this path; the whole-board sweep result (at most 0.2 mm2)
agrees. Not measured here: a real job with obstacles and no boundary.

Other users of the depth cap: `refine_track` (surface link) refuses on `false`
(`chord_refine.rs:208-212`); `refine_best_effort` (unified raster and waterline bands,
`chord_refine.rs:220-226`, `unified_finish.rs:251`) keeps capped pieces, but its chords are lattice
steps, not region edges.

Sentries and claims:
- `finish/CLAUDE.md` states "Every straight feed tracks the drop-cutter surface (G-TIERBURIAL ...):
  ring chords, ...". The seed ring breaks that claim on a long edge.
- `ring_sample_bound_w14.rs` scores the bound on offset rings with no region (the rectangle seed
  is already sampled), so it cannot see the seed ring.
- No sentry claims that a simplification keeps Z. `dressup/condition.rs:236`
  (`merges_collinear_dense_run`) is a unit test of the merge; it makes no Z claim.

## 3. The red sentry

`crates/rs_cam_core/tests/a_finish_ring_on_a_straight_edge_follows_the_surface_g_seedring.rs`.
Fixture: a Y-invariant sine relief (amplitude 1.0 mm, wavelength 8 mm) on a 170 x 22 mm height
field; region: a 160 x 12 mm rectangle (4 vertices); the op 44 tool and dials (6 mm ball,
scallop height 0.05, tolerance 0.05). Two tests, one per shipped entry point (offset cascade,
iso field). Each asserts non-vacuity (the edge is longer than the sample bound; 2 x 20 crests >
31) and then that `buried_fed_chords` (0.05 mm samples) finds no fed move deeper than the op
tolerance under the drop-cutter surface.

```
CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh test -p rs_cam_core \
  --test a_finish_ring_on_a_straight_edge_follows_the_surface_g_seedring -j 4 -- --nocapture --test-threads 1
```

Today (RED):
```
Cascade: 2317 moves; 7 fed moves deeper than 0.05 mm under the surface, 7 on the edge y = -6
Cascade: worst move 21 (FinishingCut), chord 19.859 mm, 1.3932 mm under the surface at (-29.477, -6.000, -0.425)
IsoField: 2516 moves; 7 fed moves deeper than 0.05 mm under the surface, 7 on the edge y = -6
IsoField: worst move 21 (FinishingCut), chord 19.859 mm, 1.3932 mm under the surface at (-29.477, -6.000, -0.425)
test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 35.08s
```
Every buried move lies on the straight edge. The depth (1.39 mm) is the same order as the real
gouge (1.525 mm).

Fix check (the test's `strip()` only, temporarily: a vertex every 1 mm on each edge; restored
after, `cmp` clean):
```
Cascade: 2457 moves; 0 fed moves deeper than 0.05 mm under the surface, 0 on the edge y = -6
IsoField: 2666 moves; 0 fed moves deeper than 0.05 mm under the surface, 0 on the edge y = -6
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 37.03s
```
`rustfmt --edition 2024 --check` clean. `clippy -p rs_cam_core --test <it> -- -D warnings` was clean on the first (one-test) version; the lead runs it on the final two-test version.

## 4. Proposed fix

Rule: every ring that scallop lifts carries the ring sample bound. One owner: the `flatten` policy
of `generate_scallop_rings_with_cancel`.

1. `src/polygon.rs`: give `FlattenPolicy` one `pub(crate)` method that applies its sampling bound
   to a plain ring (`subdivide_ring`, `polygon.rs:1539`, with `max_segment_mm()`). No second
   subdivision rule.
2. `src/finish/scallop/ring_generation.rs`: build `flatten` (now `:573-582`) before the seed
   lift, and lift `flatten.<method>(&boundary.exterior)` (`:399`) and each hole (`:422`). The
   iso-field branch gets it for free (it starts after the seed).
3. Consolidate (second step; the lead decides): `research.rs:303-348` hand-samples the
   no-region rectangle at the same spacing (`flat_so` = `stepover_from_scallop_flat(..).max(cusp_r
   * 0.1)`, the same floor as `scallop.rs:603`). With step 2 it is a second copy of the rule:
   replace it with `Polygon2::rectangle`. This step moves the no-region goldens (the vertex
   positions change from "step from the corner" to "equal pieces"), so it can go alone.
4. Doc: `finish/CLAUDE.md` sentry list gets the new sentry; the G-TIERBURIAL invariant line names
   the seed ring.

Owned files: `src/polygon.rs`, `src/finish/scallop/ring_generation.rs` (step 3 adds
`src/finish/scallop/research.rs`), `src/finish/CLAUDE.md`, the sentry,
`tests/fixtures/op_golden_g_opgolden.toml`.

Goldens and pins it moves (expected; run each):
- `every_op_keeps_its_toolpath_g_opgolden`: `scallop/regions`, `scallop/regions_rest` (selection
  rectangle `REGION_RECT`, 4 vertices). Step 3 adds `scallop/fresh`, `scallop/rest`,
  `scallop/continuous_flipped`, `scallop/iso_field`, `scallop/iso_field_rest`. The golden file is
  dirty from another session today: bless only after that session commits, and diff against
  `planning/feeds_contract_2026-11-03/opgolden_known_46_rows.txt`.
- Run: `a_scallop_ring_connector_rides_the_surface_g_tierburial` (dumbbell region, edges 8 mm >
  bound 0.49 mm: more moves, no pinned count), `planned_tier_regions_boundary_o2`,
  `scallop_solo_vs_unified_s1`, `scallop_is_the_same_in_parallel_perf3`,
  `skipped_boundary_offset_f8`, `a_truncated_scallop_cascade_refuses_g_ringlimit`,
  `scallop_iso_field_config`, `--lib finish::unified_finish`, `--lib finish::scallop`.
- Cost: points on the seed ring only (one ring per region and hole): about edge length / bound
  more drop-cutter queries. Op 44: 188.5 mm / 1.091 mm = about 173 points on this edge.

## 5. Open points

- Defence in depth (lead or operator): the ring lift ignores a depth-capped `false` from
  `refine_chord` (`ring_generation.rs:228`), so any chord that the cap stops ships with no record.
  After the fix a seed chord is at most 1.091 mm (ball R3, h 0.05), so the cap binds only on a
  cliff. A count of capped chords in `ScallopReport` (a finding, never a refusal) would make the
  next case visible.
- `STAGE1.md` says a denser DXF (t20c, a vertex every 0.5 mm) did not change the gouge. With
  offset 0, `RegionSet::processed` (`geometry/region_set.rs:124-138`) does not offset, so the dense
  vertices should reach the seed ring. Not traced: a step on the selection or keep-out path may
  remove collinear vertices (for example `polygon.rs:838-852` `cleaned_flat_ring`, which drops
  redundant vertices after a cavalier operation, or `territory.rs:402` `subtract_keepouts` when
  setup 3 has obstacles). Check it before the fix is called complete on the real job: re-run
  `T_sea_R3__R1all` with the fixed CLI and `gouge_look.py`.
- The unified-finish mid-steep band and the obstacle-only rectangle are exposed by reading; no
  measured case.

## Appendix: the `refine_chord` re-run on the real edge

Run: `uv run --no-project --with trimesh --with numpy --with rtree --with embreex python refine_repro.py`
(the script was in the session scratchpad; the text is below). Output:
```
ends drop vs gcode: 13.012 13.012 14.9 14.902
tracks: False interior points: 18
```

```python
"""Re-run refine_chord (surface/chord_refine.rs:282-439) in Python on the real STL along the op 44
north sea edge, from X212.098 to X400.627 at Y50.432 (setup 3 frame). Transforms from gouge_drop.py."""
import numpy as np, trimesh, math, json
CNC = "/home/ricky/cnc_jobs/rivmap_block/nz_wanaka_wide/relief_sheet_s1.stl"
R = 3.0; GY = 50.432; SX0, SY0, ZTOP, SY = 63.0, 21.0, 24.75, 400.0
A = (212.098, 13.012); B = (400.627, 14.902)
TOL = 0.05; ACCEPT = 0.70; MIN_SPLIT = 0.050; PROBE = max(0.75 * 0.5, 0.15); DEPTH = 5
m = trimesh.load(CNC)
cell = 0.1
yl = SY - GY
xs = np.arange(A[0] - R - 0.5, B[0] + R + 0.5, cell)
ys = np.arange(yl - R - 0.2, yl + R + 0.2, cell)
gx, gy = np.meshgrid(xs, ys)
mx, my = gx.ravel() - SX0, gy.ravel() - SY0
orig_b = np.column_stack([mx, my, np.full(mx.shape, m.bounds[0][2] - 5)])
loc, idx, _ = m.ray.intersects_location(orig_b, np.tile([0, 0, 1.0], (len(mx), 1)), multiple_hits=False)
z1b = np.full(len(mx), np.nan); z1b[idx] = loc[:, 2]
z3 = (ZTOP - z1b).reshape(gy.shape)
def drop(x):
    i0 = int((x - R - xs[0]) / cell); i1 = int((x + R - xs[0]) / cell) + 2
    sx, sz = gx[:, i0:i1], z3[:, i0:i1]
    d2 = (sx - x) ** 2 + (gy[:, i0:i1] - yl) ** 2
    k = d2 <= R * R
    return float(np.nanmax(sz[k] - (R - np.sqrt(R * R - d2[k]))))
out = []
def refine(a, b, depth):
    if depth == 0: return False
    L = abs(b[0] - a[0])
    if L <= 2 * MIN_SPLIT: return True
    step = max(min(PROBE, L * 0.125), MIN_SPLIT)
    n = max(math.ceil(L / step), 2)
    worst = None
    for i in range(1, n):
        t = i / n; x = a[0] + (b[0] - a[0]) * t
        sz = drop(x); cz = a[1] + (b[1] - a[1]) * t
        e = abs(sz - cz)
        if worst is None or e > worst[2]: worst = (t, sz, e)
    if worst is None or worst[2] <= TOL * ACCEPT: return True
    t, sz, _ = worst
    tf = MIN_SPLIT / L; ts = min(max(t, tf), 1 - tf)
    x = a[0] + (b[0] - a[0]) * ts
    w = (x, sz if abs(ts - t) < 1e-15 else drop(x))
    h = refine(a, w, depth - 1); out.append(w); tl = refine(w, b, depth - 1)
    return h and tl
print("ends drop vs gcode:", round(drop(A[0]), 3), A[1], round(drop(B[0]), 3), B[1])
ok = refine(A, B, DEPTH)
print("tracks:", ok, "interior points:", len(out))
print(json.dumps([[round(x, 3), round(z, 3)] for x, z in out]))
```
