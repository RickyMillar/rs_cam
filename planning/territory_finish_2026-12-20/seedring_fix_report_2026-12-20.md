# G-SEEDRING fix: report (2026-12-20)

Status: option A done (section 11). Not committed. The golden fails on
exactly the 43 known rows of section 11.10 (the new baseline). Sections 1-10 are the
earlier rounds; section 11 supersedes their status lines.

- A seed ring skips the half-open region test, so every edge of the region
  is cut. New sentry `a_seed_ring_cuts_every_edge_of_its_region_g_seededge`.
- All scallop sentries are green; the tierburial fixture gives connectors
  by construction; the perf3 and linktrace pins moved, their claims hold.
- Golden: `scallop/{regions,regions_rest}` blessed after the surface check.
  Option A also moves 16 `unified_finish` rows: NOT blessed (11.4).
- Real case: gouge 0.0 mm2; R1 job op 45: 46 retracts (unchanged).

## 1. What I built

- `src/polygon.rs`: new `pub(crate) fn FlattenPolicy::apply_sample_bound(self,
  ring: &[P2]) -> Vec<P2>`. It applies `subdivide_ring` with
  `max_segment_mm`. With no bound, the ring stays as it is. `flatten_ring`
  calls it, so the method is the one owner of the ring sample bound. No new
  constant.
- `src/finish/scallop/ring_generation.rs`:
  - The `flatten` block moves before the seed lift. The seed exterior and
    each seed hole go through `flatten.apply_sample_bound(..)` before
    `ring_to_3d`. The iso-field branch starts after the seed lift, so it
    gets the bound too.
  - `refine_ring_chords` counts capped chords with an `AtomicUsize`. The sum
    does not depend on the chord order, so the parallel build gives the same
    count. The rule: `refine_chord` returns `false` AND adds no excluded
    point. A `false` with an excluded point is a coverage gap (the
    run-splitter retracts around it), so the count leaves it out.
  - `ring_to_3d` returns `(Vec<(P3, bool)>, usize)`. `lift_rings` returns
    the new private alias `LiftedRings = (Vec<Vec<(P3, bool)>>, usize)`
    (clippy `type_complexity`). The cascade sums the count over the seed
    ring, the holes, the offset rings and the iso-field rings into
    `RingCascadeMetrics::capped_chords`, on the two early returns too.
- `src/finish/scallop.rs`: new fields `RingCascadeMetrics::capped_chords`
  and `ScallopReport::capped_chords: usize`. The doc says: a finding, never
  a refusal.
- `src/finish/scallop/research.rs`: sums the region counts into the report
  (both report literals). The rectangle at `research.rs:303-348` is NOT
  changed.
- `src/finish/scallop/tests.rs`: the two `ring_to_3d` calls destructure the
  tuple. The flat-chord test also asserts `capped == 0`.
- `src/compute/execute/finish_raster.rs` (ruling 3): `ScallopPass::plan`
  emits one `tracing::warn!` when `report.capped_chords > 0`. Fields:
  `op` (`OperationType::label`) and `capped_chords`. Text: "Scallop: N ring
  chords reached the refinement depth cap and may not follow the surface".
  The real case shows it on op 45 (the R1 board scallop): 2 capped chords.
  Op 44 shows 0.
- Sentry `tests/a_finish_ring_on_a_straight_edge_follows_the_surface_g_seedring.rs`:
  the two assertions are not changed. The two tests print the capped count.
  New third test `a_ring_chord_that_the_depth_cap_stops_shows_in_the_report`:
  a 20 x 10 mm region on a height field with a 3 mm step at x = 0. The ball
  drop surface has an infinite slope at the step corner, so no depth makes
  that piece track. The test asserts `report.capped_chords > 0`.
- `src/finish/CLAUDE.md`: the G-TIERBURIAL line names the seed ring and
  `FlattenPolicy::apply_sample_bound`; the sentry list names the G-SEEDRING
  sentry. Size: 3998 characters.
- `tests/every_op_keeps_its_toolpath_g_opgolden.rs`: one bless-log line
  (G-SEEDRING). `tests/fixtures/op_golden_g_opgolden.toml`: 45 field values
  (section 4).
- `planning/territory_finish_2026-12-20/seedring_fix/diff_golden.py`: the
  golden diff proof (section 4).
- `planning/territory_finish_2026-12-20/seedring_fix/surface_instrument.rs`:
  the temporary instrument that gives `diff_golden.py` the drop-cutter
  heights. It is NOT in `tests/`. To use it, copy it to
  `crates/rs_cam_core/tests/tmp_seedring_golden_surface_check.rs`, run it
  with `SEEDRING_SURFACE_DIR=<dir>`, then delete it.

## 2. Where the code differs from the design

- Design point 2 says the count "reaches the op's diagnostics". It reaches
  `ScallopReport` and the `tracing::warn!` (ruling 3). It does not reach
  `GenerationFindings` or `ToolpathStats` (follow-up F1).
- The count rule leaves out one case: a chord with a coverage gap in one
  piece and a cap in another piece. The doc of `refine_ring_chords` states
  this. An exact count needs a richer return from `refine_chord`.
- The warn names the op by its type label ("Scallop"). The span of
  `generate_toolpath` around it gives the index, and the CLI log shows the
  toolpath name in the next line. The plan step has no toolpath name.

## 3. Injections (each restored with `command cp -f`, `cmp` clean)

| Injection | Result |
|---|---|
| Seed exterior lifted with no flatten call | RED: 1 passed; 2 failed. Cascade and IsoField: 7 fed moves deeper than 0.05 mm, all on the edge y = -6 (the diagnosis defect). The count reads 2 capped chords on each, so the new count sees the old defect. |
| `capped.fetch_add` removed | RED: 2 passed; 1 failed (the cliff test: "0 capped ring chords"). |

Green with the fix (final tree):
```
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 23.79s
```
Earlier green print: Cascade 2499 moves, 0 buried, 0 capped; IsoField 2698
moves, 0 buried, 0 capped; Cliff 410 moves, 2 capped.

## 4. Golden: surface check and bless (rulings 1 and 2)

Method:
1. Move dumps (`RS_CAM_OPGOLDEN_DUMP_GCODE`): once with the seed flatten
   calls removed (before), once with the fix (after). Before: the known 36
   rows. After: the 36 rows (unchanged) + 45 rows in the 7 scallop arms.
2. `surface_instrument.rs` (temporary test, deleted after the run) builds
   the 7 arms the way `case_ready` does and writes for each move target the
   tool tip Z and `point_drop_cutter` on the cap mesh with the registry
   Scallop tool. It also runs `buried_fed_chords` on each whole arm.
3. `diff_golden.py BEFORE AFTER SURFACE ARM=rect ..`. Claims: more moves;
   each new FinishingCut target lies on the seed rectangle; each NEW fed
   target (no before target within 1e-3 mm in XY) is at most 1e-3 mm under
   the drop-cutter tip. "Never lower" is information only.

Result (all claims hold):

| Arm | Moves | New fed targets | Worst under drop tip | Never lower (info) |
|---|---|---|---|---|
| `scallop/regions` | 448 -> 471 | 67 | +0.0000 mm | 0.0163 mm |
| `scallop/regions_rest` | 279 -> 295 | 45 | +0.0000 mm | 0.0163 mm |
| `scallop/fresh` | 957 -> 989 | 32 | +0.0000 mm | 0.0000 mm |
| `scallop/rest` | 692 -> 724 | 32 | +0.0000 mm | 0.0000 mm |
| `scallop/continuous_flipped` | 538 -> 570 | 32 | +0.0000 mm | 0.0000 mm |
| `scallop/iso_field` | 929 -> 961 | 32 | +0.0000 mm | 0.0000 mm |
| `scallop/iso_field_rest` | 772 -> 804 | 32 | +0.0000 mm | 0.0000 mm |

So the 0.0163 mm "lower" on the region arms is a before chord that sat
above the surface. The new points sit on the surface.

Information, whole arms after the fix (`buried_fed_chords`, sample 0.05 mm):
over the op tolerance 0.05 mm: 0 chords in 5 arms, 6 chords in `iso_field`
and in `iso_field_rest` (worst 0.0661 mm). Over 0.001 mm: 175-273 chords
per arm, worst 0.0349-0.0661 mm (normal chord sag on the convex cap). I did
not run this check on the before tree, so I do not know if the 6 iso-field
chords are old (open point O3).

Bless (two scoped runs; no field of the 36 known rows):
- `RS_CAM_BLESS_OPGOLDEN_FIELDS=gcode_hash,linear_count,move_count,moves_hash,spans_hash`,
  `RS_CAM_BLESS_OPGOLDEN_ARMS=scallop/fresh,scallop/rest,scallop/continuous_flipped,scallop/iso_field,scallop/iso_field_rest`.
- `RS_CAM_BLESS_OPGOLDEN_FIELDS=bbox_max,bbox_min,cutting_length_mm,gcode_hash,linear_count,move_count,moves_hash,rapid_count,rapid_length_mm,spans_hash`,
  `RS_CAM_BLESS_OPGOLDEN_ARMS=scallop/regions,scallop/regions_rest`.
- The toml diff is 45 lines, the 45 moved rows. After the bless the golden
  shows exactly the 36 known rows, identical to the before run (`diff` of
  the sorted row lists: equal).

## 5. Real case: `T_sea_R3__R1all` (ruling 4)

- CLI: release build of this tree, copied to
  `/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_seedring`.
- `run.sh` with `base_territory.toml` REFUSES the variant: "models (length
  25 against 23) differs from the base". `mkt.py` rewrote the base after the
  t20 batch. So I ran a scratch copy of `run.sh` with the variant project
  itself as `--base` (same setup "3 Front", keep-through 20, same flags).
  Wall time 1:59.
- Measure: `extract.surface()` of the sweep `extract.py` (the "gouge mm2"
  column of STAGE1, `gouge_0.05_mm2`):

| | gouge 0.05 mm2 | min over model mm | over model 0.2 mm2 | over model 0.5 mm2 |
|---|---|---|---|---|
| before (t20 run) | 264.9 | -1.527 | 4197.6 | 490.3 |
| after (fix) | 0.0 | -0.066 | 4197.6 | 490.3 |

- The before value is 264.9 mm2 (STAGE1 row t20 `T_sea_R3__R1all`), not
  455.6 mm2 (that is `T_sea_R3__R1rest_ov1`).
- The gouge feed `G1 X370.268 Y50.432 Z12.847` (before line 30452) is not
  in the after program. The after program has 300 targets on Y50.432, the
  before program 19.
- I did not run `gouge_drop.py`: it measures that one fixed feed, which is
  gone, and it writes `metrics/gouge_drop.json` in the campaign folder.
- No gouge remains, so the DXF-densify note of STAGE1 does not point to a
  second cause.
- The CLI build includes the uncommitted work of other sessions
  (`adaptive3d/*` etc.). The over-model areas are identical, so the
  roughing coverage did not change.

## 6. Gates

| Gate | Result |
|---|---|
| sentry `a_finish_ring_on_a_straight_edge_follows_the_surface_g_seedring` | `test result: ok. 3 passed; 0 failed` |
| `--lib scallop` | `test result: ok. 49 passed; 0 failed` |
| `--lib chord_refine` | `test result: ok. 2 passed; 0 failed` |
| `--test every_op_keeps_its_toolpath_g_opgolden` | `test result: FAILED. 1 passed; 1 failed; 1 ignored` (only the 36 known rows; `every_arm_obeys_the_entry_feed_rule` passes) |
| viz `--lib` (`-j 2`, `--test-threads 2`) | `test result: ok. 774 passed; 0 failed; 2 ignored` |
| `-p rs_cam_mcp` | `ok. 43 passed`; `ok. 0 passed` |
| `-p rs_cam_cli` | 23 binaries, all ok (largest: `ok. 88 passed`) |
| workspace clippy (root "Full lint") | clean (first run: one `type_complexity` on `lift_rings`; fixed with the alias) |
| `rustfmt --edition 2024 --check` | clean on every changed `.rs` file |

Scallop `--test`s (`rg -i scallop` under `tests/`, names with scallop,
tierburial, ring_sample, isoclip, livelink, ringlimit): 19 ok, 3 RED, 3 not
run (`scallop_candidates_m4`, `scallop_isofield_gouge_m4`,
`scallop_oracle_validation_m4` need `heavy-tests`; operator go-ahead).

The 3 reds (I changed none of them; the lead decides):

| Test | Red | Moved pin (old -> new) |
|---|---|---|
| `scallop_is_the_same_in_parallel_perf3` (both tests) | the toolpath moves off its pin at 1 thread | `PIN_CASCADE` (5703, 0x8977_a998_c5af_5090) -> (5783, 0xbb0c_39e9_4f36_224b); `PIN_ISO_FIELD` (6124, 0xf2ec_aec5_50b9_bf91) -> (6204, 0x9814_d976_74c1_8212) |
| `scallop_trace_survives_relink_g_linktrace` (1 of 2) | "emitted motion CHANGED" | `STAGE_ON_MOVE_DIGEST` 0xb590_6eb1_87c2_07c6 -> 0x4dc9_bcb0_eb80_a528 |
| `a_scallop_ring_connector_rides_the_surface_g_tierburial` | non-vacuity "the spiral joins rings": 0 connectors | none |

- Section 10 gives the proved cause of all 3 reds and the numbers.

## 7. Moved pins or text

- Golden: 45 field values of the 7 scallop arms (section 4), with one
  bless-log line. Reason: seed ring through the one sample bound, gouge fix
  2026-12-20.
- No stamp kernel and no assertion of the sentry changed. The 3 red pins of
  section 6 are NOT moved.

## 8. Breaks

- `ring_to_3d` (`pub(super)`) returns a tuple; `lift_rings` (private)
  returns `LiftedRings`. `ScallopReport` and `RingCascadeMetrics` (public)
  get a field: an outside struct literal breaks (`rg` finds none).

## 9. Follow-ups and open points (lead decides)

- F1: `ToolpathStats` plumbing of `capped_chords`: a `GenerationFindings`
  field, `RecordFindings for ScallopReport` (`compute/execute/findings.rs`),
  a `ToolpathStats` field (`compute/toolpath_stats.rs`, another session's
  file), the `stats.rs` guard, an id in `diagnostics/ids.rs`, an adapter in
  `diagnostics/adapters/from_generation.rs`. The unified mid-steep band
  (`band_kernels.rs:225`) should sum it into `UnifiedFinishReport`.
- F2: `refine_best_effort` (`surface/chord_refine.rs:222`, `let _tracks`;
  unified raster and waterline bands) ignores `false`. A count needs a new
  return shape. `refine_track` (`chord_refine.rs:210`) uses the `false`
  (it refuses).
- F3: design point 3, the `research.rs:303-348` rectangle: a `Polygon2`
  with 4 corners, so the bound samples it once.
- O1: the 3 red sentries of section 6.
- O2: the 3 `heavy-tests` scallop binaries did not run.
- O3: the 6 iso-field chords over 0.05 mm in the golden fixture: run the
  instrument on the before tree to see if they are old.


## 10. The 3 red sentries: investigation (lead rulings of 2026-12-20)

All probes were temporary `eprintln!` edits in `research.rs`, run on the
sentry fixtures, and restored with `command cp -f` (`cmp` clean). "Before"
is the fixed tree with the two seed `apply_sample_bound` calls removed
(`ring_generation.rs:505`, `:535`), restored the same way.

### 10.1 Cause (file:line)

1. `research.rs:507-518`: `keep_point` requires `region_ok(p)`, and
   `region_ok` is `RegionSet::contains` (`geometry/region_set.rs:93`).
2. The seed ring is `boundary.exterior` (`ring_generation.rs:504-505`), so
   every seed point lies exactly ON a region edge. `contains` then gives a
   half-open answer. Probe on the dumbbell (`tierburial`), each seed point
   with its `covered` flag and `region_ok`:
   - in: bottom edges (y = -4, y = -0.3) and left edges (x = -8.5, x = 0.5);
   - out: top edges (y = 4, y = 0.3) and right edges (x = 8.5, x = -0.5).
   The rule is the same before and after the fix. Before: 34 seed points,
   16 kept. After: 152 seed points, 75 kept.
3. `research.rs:575`: the spiral anchor starts at `rings[0].last()`;
   `research.rs:595` rotates each ring to its kept point closest to the
   anchor; `research.rs:668-671` moves the anchor to the last emitted point.
4. Before, the left edges had only their two corners: `(-8.5, 4)` is out
   (top), so the seed emission ended on the single kept point `(0.5, 0.3)`,
   the neck corner. Ring 2 then started at `(0.757, 0.0)` (hop 0.395 mm),
   and the chain stayed at y = 0, in the neck. Rings 2-5 got connectors
   (hops 0.395, 1.592, 2.073, 2.526 mm; threshold 3.000 mm).
5. After, the left edges have kept interior samples. The seed emission ends
   at `(-8.5, -3.059)`. Ring 2 starts at `(0.895, -3.133)`: hop 9.396 mm,
   over the threshold, so it retracts. Ring 3 starts at `(-0.895, -2.660)`:
   hop 1.791 mm and `refine_connector` succeeds (3 points), but the
   `keep_point` filter at `research.rs:637` refuses it: at y = -2.66 the
   connector leaves the region (the neck is only |y| < 0.3). Same for the
   rings after it. So 0 connectors.

The start-point picker and the connector test are correct for the anchor
that they get. Each retract is correct: the refused connectors would cut
outside the region, not bury. The density dependence comes from step 2:
more samples on an "in" edge change where the seed emission ends.

### 10.2 A density-independent fix does not bring the connectors back

Probe: closed containment in `region_ok` (`contains` at the point or at a
1e-6 mm nudge in X or Y). The seed then keeps 150 of 152 points, the seed
emission still ends at `(-8.5, -3.059)`, and the run gives 0 connectors.
The test stays red at line 191. The connectors of the old run came from
the half-open rule by chance (the seed ended at the neck corner). So no
small fix in the scallop files meets both conditions of the ruling
("connector does not depend on seed density" and "tierburial passes
unchanged with its connectors back").

### 10.3 perf3 and linktrace: the claims hold; the pins are NOT moved

| Test | Before (injection) | After |
|---|---|---|
| perf3 cascade, pools 1/2/5 | 36 rings, 72 rapids, 0 fed off-mesh, (5703, 0x8977a998c5af5090) each | 37 rings, 74 rapids, 0 fed off-mesh, (5783, 0xbb0c39e94f36224b) each |
| perf3 iso field, pools 1/2/5 | 37 rings, 74 rapids, (6124, 0xf2ecaec550b9bf91) each | 38 rings, 76 rapids, (6204, 0x9814d97674c18212) each |
| linktrace stage ON | items 25, linked 25, regions 1, rings 23, fragments 23, at_depth 22, digest b5906eb187c207c6 | the same counts, digest 4dc9bcb0eb80a528 |

- The before injection gives the old pins exactly, so only the seed bound
  moves them. `test result: ok. 2 passed` on both before runs.
- perf3: every pool gives the same fingerprint, so "parallel equals serial"
  holds. The extra run (probe) is the seed bottom edge y = -10 from
  `(-11.767, -10.000)` to `(9.721, -10.000)`, 78 points. Before, that edge
  had too few kept points for a run (`split_runs` minimum 3). The top and
  right edges stay out by the half-open rule. So this is the same defect:
  the seed now cuts the bottom edge of the region but not the top edge.
- linktrace: all trace assertions pass (`1 passed; 1 failed`, the failure
  is only the digest at line 186). The trace survives the relink.
- Proposed new pins, if the lead accepts the current behaviour:
  `PIN_CASCADE = (5783, 0xbb0c_39e9_4f36_224b)`,
  `PIN_ISO_FIELD = (6204, 0x9814_d976_74c1_8212)`,
  `STAGE_ON_MOVE_DIGEST = 0x4dc9_bcb0_eb80_a528`. Any fix of 10.5 moves
  them again.

### 10.4 Retract counts of the real jobs (`--setup "3 Front"`)

A retract is a `G0` that raises Z, counted in the op section of the
program (`scratchpad/seedring/retracts.py`).

| Job, op | Before | After |
|---|---|---|
| `T_sea_R3__R1all`, op 45 board scallop | 38 retracts, 115 G0 | 37 retracts, 112 G0 |
| `T_sea_R3__R1all`, op 44 sea scallop | 117 retracts, 584 G0 | 116 retracts, 589 G0 |
| `nz_wanaka_wide_r1.toml`, op 45 | 46 retracts, 139 G0 | 46 retracts, 139 G0 |

- Before: the t20 run, and `rs_cam_cli_fix` for the R1 job. After:
  `rs_cam_cli_seedring`. One CLI at a time, `free -g` 45 GiB available.
- Op 44 and op 45 have `continuous = false` in both projects, so the
  continuous connector does not run in these jobs. No time loss there.
- The heavy output under `~/.cache/rs_cam_wide/seedring/` is deleted.

### 10.5 Proposed fix (lead decides; not implemented)

The seed ring is the region boundary, so `region_ok` must not decide it by
a half-open on-edge rule. Two options:

- A: the seed rings (exterior and holes) skip `region_ok`; only `covered`
  and the slope filter apply. The full boundary is cut where the mesh is.
  The anchor then ends next to the ring start for any sample density.
  Moves every scallop golden arm with a region, and the 3 pins.
- B: the seed rings are never emitted; they only start the cascade. The
  first cut ring is the first offset. This removes the boundary cut (and
  the old gouge with it), but it leaves the strip between the boundary and
  the first offset uncut. It is a coverage change.

Neither option alone gives the tierburial connectors back (10.2). That
sentry needs a lead ruling: a start-point policy for the spiral (for
example, the seed emission ends at the point closest to ring 2), or a new
fixture whose rings join without the old chance.

## 11. Option A (lead ruling of 2026-12-20)

### 11.1 What I built

- `src/finish/scallop.rs`: new field `RingCascadeMetrics::seed_rings`
  (count of the seed rings at the front of a region's ring list). It is
  not summed into `ScallopReport`: it is an index into one ring list.
- `src/finish/scallop/ring_generation.rs`: `seed_rings = rings_3d.len()`
  after the hole loop; set in the iso-field return and the final return
  (the degenerate early return keeps 0).
- `src/finish/scallop/research.rs`:
  - `ring_is_seed: Vec<bool>`, built per region next to `ring_region`,
    and reversed with it for InsideOut.
  - `keep_point(pt, seed)`: `&& (seed || region_ok(p))`. The doc line at
    the call site gives the reason: a seed ring IS the region boundary,
    and the half-open `RegionSet::contains` dropped the top and right
    edges, which stayed uncut. Coverage and the slope band still apply.
  - Continuous: `closest_kept_point_idx` and `split_run_ranges` get the
    seed flag of the ring. Discrete: the same flag per ring.
  - The connector filter passes `seed = false`: a connector must stay
    inside the region.
- NEW `tests/a_seed_ring_cuts_every_edge_of_its_region_g_seededge.rs`:
  a flat plane (z = 2), the region rectangle (-6, -4, 6, 4), ball D2,
  h 0.03, tol 0.05. Two tests (discrete, continuous). For each of the 4
  edges it takes the fed targets on the edge (perpendicular distance
  < 1e-6 mm) and asserts that the largest uncut gap (end gaps included)
  is at most the ring sample bound
  `RingSampleBound::FlatGroundStepover.max_segment_mm` (0.4862 mm).
- `tests/a_scallop_ring_connector_rides_the_surface_g_tierburial.rs`:
  FIXTURE change only. The dumbbell vertex list starts at (n, -h) and ends
  at (-n, -h), so the closing edge is the neck bottom and the seed
  emission ends in the neck. New `MIN_CONNECTORS = 2` with its reason: the
  first ring pair after the seed hops at most
  `NECK_L + 2 * (NECK_H / 2 + stepover_from_scallop_flat(cusp_r, h))`,
  which the test asserts is under the link threshold `3 * cusp_r`. The
  burial assertions are unchanged.
- `tests/scallop_is_the_same_in_parallel_perf3.rs`,
  `tests/scallop_trace_survives_relink_g_linktrace.rs`: re-pinned (11.3).

### 11.2 Injections (each restored with `command cp -f`, `cmp` clean)

| Sentry | Injection | Result |
|---|---|---|
| seededge (both tests) | `(seed && false \|\| region_ok(p))` (the half-open rule back) | RED, 0 passed, 2 failed: right edge 8.0 mm uncut (0 fed points), top edge 12.0 mm uncut |
| seededge | none | `ok. 2 passed`; all 4 edges cut, largest gap 0.48 / 0.4706 mm against 0.4862 mm |
| tierburial (new fixture) | `Some(Vec::<P3>::new())` for `refine_connector(..)` (a straight connector) | RED: burial 0.8210 mm at move 351 |
| tierburial (new fixture) | none | `ok. 1 passed`: 824 moves, 4 connectors, worst straight connector 0.8210 mm (2.526 mm long), worst emitted fed burial 0.0320 mm |
| tierburial (OLD fixture) with option A | none | RED at line 191: 0 connectors (why the fixture moves) |

### 11.3 Moved pins (old -> new, why)

- perf3 `PIN_CASCADE`: (5703, 0x8977_a998_c5af_5090) ->
  (5933, 0xcddc_e179_b80f_53a4). `PIN_ISO_FIELD`: (6124,
  0xf2ec_aec5_50b9_bf91) -> (6354, 0xe9b8_77c0_5443_4f05). Why: seed
  sample bound plus the seed edges that option A cuts. The claim holds:
  pools 1, 2 and 5 give the same pin (cascade 37 rings, 74 rapids, 0 fed
  off-mesh; iso field 38 rings, 76 rapids).
- linktrace `STAGE_ON_MOVE_DIGEST`: 0xb590_6eb1_87c2_07c6 ->
  0x4dc9_bcb0_eb80_a528 (the same digest as the seed bound alone; the
  fixture has no edge that option A changes). Trace counts unchanged:
  items 25, linked 25, regions 1, rings 23, fragments 23, at_depth 22.
- Golden (11.4), the bless-log line "G-SEEDEDGE".
- `finish/CLAUDE.md`: the seededge sentry is named; the tierburial
  invariant says that a seed ring takes no region test. Four short
  rewordings keep the file at 3999 characters.

### 11.4 Golden

- Before: the tree before option A (seed bound only). After: option A.
  The after run moves 72 rows; the before run has the 36 known rows.
- `diff_golden.py` (claims 1-3) on `scallop/{regions,regions_rest}`
  with the region rectangle (-12, -10, 5, 9):
  - regions: moves 471 -> 512; 42 new FinishingCut targets, all on the
    rectangle; 271 new fed targets, worst +0.0000 mm under the drop-cutter
    tip (limit 0.001); never lower than before (5459 samples, 0.0000 mm).
  - regions_rest: moves 295 -> 329; 42 new targets on the rectangle; 58
    new fed targets, worst +0.0000 mm.
- Blessed: `scallop/{regions,regions_rest}`, fields `arc_count`,
  `bbox_max`, `cutting_length_mm`, `gcode_hash`, `linear_count`,
  `move_count`, `moves_hash`, `rapid_count`, `rapid_length_mm`,
  `span_count`, `spans_hash` (20 values). The 5 scallop arms with no
  region do not move.
- NOT blessed (lead decides): option A also moves 5 `unified_finish`
  arms, because their bands are scallop regions (with holes). 16 new rows:
  - `claims`, `fresh`, `no_c2_no_hookup`: `rapid_count`;
  - `rest`: `cutting_length_mm`, `gcode_hash`, `moves_hash`,
    `rapid_count`;
  - `claims_rest_clip` (NOT one of the 36 known rows before): 9 fields
    (`cutting_length_mm`, `gcode_hash`, `linear_count`, `move_count`,
    `moves_hash`, `rapid_count`, `rapid_length_mm`, `span_count`,
    `spans_hash`).
- Surface check of those 5 arms (`diff_golden.py ARM=surface`, claim 3
  only; the instrument now has a second test that reads the after move
  dumps): every new fed target is at most +0.0000 mm under the drop-cutter
  tip (claims 60, claims_rest_clip 50, fresh 60, no_c2_no_hookup 59,
  rest 59 new fed targets). Moves: claims 2610 -> 2656,
  claims_rest_clip 7990 -> 7953, fresh 1597 -> 1643, no_c2_no_hookup
  1648 -> 1695, rest 1736 -> 1723. The "never lower" column is info
  only and is not 0 for these arms (worst 0.41, 1.01, 0.20, 0.20, 0.20 mm):
  the unified bands cross the before paths of other bands at the same XY,
  so a before segment at a higher Z can lie over an after sample. I did
  not prove more than claim 3 for them.
- After the bless the golden fails on 52 rows: the 36 known rows plus
  the 16 `unified_finish` rows above.

### 11.5 Real case and real jobs (CLI rebuilt from this tree)

| Job | gouge 0.05 mm2 | op 44 retracts | op 45 retracts |
|---|---|---|---|
| `T_sea_R3__R1all`, seed bound only | 0.0 | 116 | 37 |
| `T_sea_R3__R1all`, option A | 0.0 (min over model -0.066 mm; over model 0.2 / 0.5 mm2: 4197.6 / 490.3, unchanged) | 98 | 39 |
| R1 job (`nz_wanaka_wide_r1.toml`), before the fix | - | - | 46 |
| R1 job, option A | - | - | 46 |

- Retracts: a G0 that raises Z inside the op section of the program
  (`retracts.py`). Op 44 and op 45 are discrete (`continuous = false`).
- Op 44 has 18 fewer retracts with option A; op 45 has 2 more in the sea
  job and the same 46 in the R1 job.

### 11.6 Gates (option A tree)

| Gate | Result |
|---|---|
| seedring sentry | `ok. 3 passed; 0 failed` |
| seededge sentry (new) | `ok. 2 passed; 0 failed` |
| tierburial (new fixture) | `ok. 1 passed; 0 failed` |
| perf3 | `ok. 2 passed; 0 failed` |
| linktrace | `ok. 2 passed; 0 failed` |
| other scallop `--test`s (18) | all ok; 3 not run: `scallop_candidates_m4`, `scallop_isofield_gouge_m4`, `scallop_oracle_validation_m4` need `heavy-tests` |
| `--lib scallop` | `ok. 49 passed; 0 failed` |
| golden | `FAILED. 1 passed; 1 failed; 1 ignored`: the 36 known rows plus the 16 `unified_finish` rows of 11.4 |
| `folder_maps_name_real_files_f140` | `FAILED. 3 passed; 1 failed`: `session/verdict.rs` is on no map. Not my file (another session); the finish map passes |
| viz `--lib` (`-j 2`, `--test-threads 2`) | `ok. 774 passed; 0 failed; 2 ignored` |
| `-p rs_cam_mcp` | `ok. 43 passed`; `ok. 0 passed` |
| `-p rs_cam_cli` | 23 binaries, all ok |
| workspace clippy (root "Full lint") | clean |
| `rustfmt --edition 2024 --check` | clean on every changed `.rs` file |

### 11.7 Breaks

- `RingCascadeMetrics` (public) gets the field `seed_rings`: an outside
  struct literal breaks (`rg` finds none).
- `keep_point` (a local closure) takes a second argument.

### 11.8 Open points (lead decides)

- O4: bless or not the 16 `unified_finish` rows that option A moves,
  `claims_rest_clip` included (it was not a known row before). Claim 3
  (no new fed target under the drop-cutter tip) holds for all 5 arms.
- O5: `folder_maps_name_real_files_f140` is red on `session/verdict.rs`
  (another session).
- O2 stays: the 3 `heavy-tests` scallop binaries did not run.
- The instrument `seedring_fix/surface_instrument.rs` has a second test
  for the unified arms, and `diff_golden.py` takes `ARM=surface`.

### 11.9 The "lower than before" points of the 5 `unified_finish` arms

Lead ruling: classify every point that is lower than before by more than
0.01 mm: at a formerly-skipped seed edge (within one stepover) or
elsewhere. Bless `claims_rest_clip` only if all are at such an edge.

Method (`seedring_fix/classify_lower.py`, docstring):
- Before: the half-open rule put back (`seed && false || region_ok(p)`).
  After: option A. Both are golden move dumps of the same build.
- Formerly-skipped seed points: a temporary probe in `keep_point` wrote
  each seed point that option A keeps and `RegionSet::contains` refuses
  (50 to 59 points per arm). The probe runs built the same 5 arms; their
  move counts equal the golden dumps. Probe and temporary test removed;
  `research.rs` restored with `command cp -f`, `cmp` clean.
- Stepover: `stepover_from_scallop_flat(tool radius, scallop_height)` of
  the default Unified Finish config and registry tool: 1.5811 mm.

| Arm | lower targets (edge / elsewhere) | lower samples (edge / elsewhere) | changed segments only: samples (edge / elsewhere) |
|---|---|---|---|
| claims | 0 / 0 | 6 / 22 | 1 / 0 (63 changed of 2200) |
| claims_rest_clip | 0 / 0 | 1 / 9 | 0 / 0 (56 of 1792) |
| fresh | 0 / 0 | 0 / 9 | 0 / 0 (63 of 1578) |
| no_c2_no_hookup | 0 / 0 | 0 / 9 | 0 / 0 (63 of 1562) |
| rest | 0 / 0 | 0 / 9 | 0 / 0 (63 of 1578) |

- No move TARGET is lower than before in any arm.
- 58 SAMPLES (0.05 mm along the FinishingCut segments) lie elsewhere. So
  rule 4 applies: I stop and bless nothing.
- What these samples are (my reading, for the lead): each one is on a
  segment that is in BOTH programs, under another segment that is also
  in both programs. Example `claims_rest_clip`, worst 1.0070 mm at
  (7.847, 8.634): after move 2894 (7.948, 8.532, 0) -> (7.678, 8.803, 0)
  is before move 2931, the same segment; after move 2932
  (6.988, 6.723, 1.713) -> (9.073, 11.358, 0) is before move 2969, the
  same segment. Example `fresh`, 0.1953 mm at (5.574, 7.282): an
  `ArcCCW` (after move 197 = before move 151) that the chord test reads
  as a straight line, over a line (after 1268 = before 1222). So two
  passes cross at one XY in both programs.
- On the changed segments only, 1 sample is lower (in `claims`), and it
  is at a skipped seed edge. 0 are elsewhere.
- The surface check (11.4) stays: no new fed target under the drop tip.

Rule 3 and the golden: I blessed no `unified_finish` row. The bless-log
line says that the rows of `claims`, `fresh`, `no_c2_no_hookup` and
`rest` now also hold the option A change. Those 4 arms also get 7 rows
that are NOT among the 36 known rows (`rapid_count` of each, plus
`cutting_length_mm`, `gcode_hash`, `moves_hash` of `rest`). Without a
bless the golden cannot fail on exactly the 36 known rows: it now fails
on 52 rows = 36 + 7 + 9 (`claims_rest_clip`). The lead decides.

`folder_maps_name_real_files_f140` stays red on `session/verdict.rs`: not
my file; left as it is.

### 11.10 Lead ruling on 11.9: bless and the new baseline

- Blessed: `unified_finish/claims_rest_clip`, 9 fields
  (`cutting_length_mm`, `gcode_hash`, `linear_count`, `move_count`,
  `moves_hash`, `rapid_count`, `rapid_length_mm`, `span_count`,
  `spans_hash`), with a bless-log line that cites `classify_lower.py`
  and the surface check. Bless run: `test result: ok. 2 passed; 0
  failed; 1 ignored`.
- NOT blessed: `claims`, `fresh`, `no_c2_no_hookup`, `rest`.
- Golden rerun: `test result: FAILED. 1 passed; 1 failed; 1 ignored`, on
  exactly 43 rows. A set diff against the 36 earlier known rows gives
  exactly the 7 option A rows, and no other row.
- `folder_maps_name_real_files_f140` stays red on `session/verdict.rs`
  (another session's file).
- `~/.cache/rs_cam_wide/seedring/` and `~/.cache/rs_cam_wide/seededge/`
  are deleted.

New known-red baseline for later stages (43 rows, (arm, field)):

- `pencil/rest` `cutting_length_mm`
- `pencil/rest` `moves_hash`
- `pencil/rest` `rapid_length_mm`
- `unified_finish/claims` `arc_count`
- `unified_finish/claims` `cutting_length_mm`
- `unified_finish/claims` `gcode_hash`
- `unified_finish/claims` `linear_count`
- `unified_finish/claims` `move_count`
- `unified_finish/claims` `moves_hash`
- `unified_finish/claims` `rapid_count`
- `unified_finish/claims` `rapid_length_mm`
- `unified_finish/claims` `span_count`
- `unified_finish/claims` `spans_hash`
- `unified_finish/fresh` `arc_count`
- `unified_finish/fresh` `cutting_length_mm`
- `unified_finish/fresh` `gcode_hash`
- `unified_finish/fresh` `linear_count`
- `unified_finish/fresh` `move_count`
- `unified_finish/fresh` `moves_hash`
- `unified_finish/fresh` `rapid_count`
- `unified_finish/fresh` `rapid_length_mm`
- `unified_finish/fresh` `span_count`
- `unified_finish/fresh` `spans_hash`
- `unified_finish/no_c2_no_hookup` `arc_count`
- `unified_finish/no_c2_no_hookup` `cutting_length_mm`
- `unified_finish/no_c2_no_hookup` `gcode_hash`
- `unified_finish/no_c2_no_hookup` `linear_count`
- `unified_finish/no_c2_no_hookup` `move_count`
- `unified_finish/no_c2_no_hookup` `moves_hash`
- `unified_finish/no_c2_no_hookup` `rapid_count`
- `unified_finish/no_c2_no_hookup` `rapid_length_mm`
- `unified_finish/no_c2_no_hookup` `span_count`
- `unified_finish/no_c2_no_hookup` `spans_hash`
- `unified_finish/rest` `arc_count`
- `unified_finish/rest` `cutting_length_mm`
- `unified_finish/rest` `gcode_hash`
- `unified_finish/rest` `linear_count`
- `unified_finish/rest` `move_count`
- `unified_finish/rest` `moves_hash`
- `unified_finish/rest` `rapid_count`
- `unified_finish/rest` `rapid_length_mm`
- `unified_finish/rest` `span_count`
- `unified_finish/rest` `spans_hash`


## 12. The 2 red tests after option A (lead brief of 2026-12-20)

Method: a temporary probe test (`tests/tmp_seedring_red_probe.rs`, deleted)
ran each fixture and wrote every move with its drop-cutter tip height and
the worst burial of each fed move at 0.05 mm samples (`point_drop_cutter`,
the fixture's own mesh and tool). Three arms of one build, with temporary
injections in `research.rs` and `ring_generation.rs`, each restored with
`command cp -f` (`cmp` clean):

- `head`: the half-open rule back (`seed && false || region_ok(p)`) and
  the two seed `apply_sample_bound` calls removed;
- `boundonly`: the half-open rule back only;
- `after`: the current tree.

### 12.1 `finish_resolution_policy_pr3`, `scallop_fingerprint`

| Arm | Fingerprint | Worst dense burial |
|---|---|---|
| `head` | (2583, 7115819038317497865), the old pin exactly | 0.006933 mm |
| `boundonly` | (2693, 2116207718171006879) | 0.004652 mm |
| `after` | (2693, 2116207718171006879) | 0.004652 mm |

- The fixture has no machining region, so `region_ok` is always true
  (`is_none_or`) and option A does not move it (`boundonly` = `after`). The
  whole move is the seed sample bound.
- The seed ring is the mesh-bbox rectangle (0..20 in X and Y). `head` ->
  `after`: 114 new targets and 4 removed targets, all `FinishingCut`, all
  on the rectangle. The 4 removed targets are chord-refinement points near
  the crest (x = 9.86 / 10.13 on y = 0 and y = 20); bound samples replace
  them. Fed targets per edge (y0, y20, x0, x20): 50/49/48/47 -> 78/76/75/75.
- The 2392 moves off the rectangle are the same, in the same order. The
  2579 common targets are in the same order.
- No new fed target is under the drop-cutter tip (worst 0.0 mm). Worst
  dense burial of all fed moves: 0.0069 -> 0.0047 mm (op tolerance 0.01).
- "Top and right edges now cut" does not apply here: with no region, all
  4 edges were cut before too; they now have more samples.
- Re-pinned (old -> new): (2583, 7115819038317497865) ->
  (2693, 2116207718171006879). The assert message names G-SEEDRING. A
  history row (2026-12-20, "seed ring through the one sample bound + full
  boundary") and a short "The G-SEEDRING move" paragraph hold the evidence
  above. The test's claim (per-consumer pins) is unchanged.

### 12.2 `island_stay_down_links_o3`, `intra_region_links_clear_standing_stock_g_linkload`

| Arm | Moves | Fragments | Surface links | Linking moves |
|---|---|---|---|---|
| `head` | 3650 | 2 | 1 (clearance hop) | lift at (8.5, -8.875), traverse at z 5, plunge at (-8.875, 8.75) |
| `boundonly` | 3650 | 2 | 1 (clearance hop) | the same |
| `after` | 3791 | 1 | 0 | none |

- Cause: option A. The region is one square (|x|, |y| <= 8.875). Under the
  half-open rule the seed ring lost its right edge and its top edge, so the
  seed emission broke into two runs and the relink lifted one link over
  that gap. With option A the 143 new targets are the right and top seed
  edges (all `FinishingCut`, all on the square, max(|x|,|y|) = 8.875; no
  target removed). The edges are cut, the ring is whole, and no junction
  is left. This is an improvement, not a lost link: the old link jumped
  over uncut edge.
- No new fed target is under the drop-cutter tip (worst 0.0 mm; worst dense
  burial of the new moves 0.0027 mm). The whole-path dense burial is the
  same, 0.0302 mm, in all 3 arms. Region count 1 in `after`.
- FIXTURE change (the test file only): the cone is kept on a DUMBBELL of
  the plate. A triangle stays when its centroid has `|x| >= NECK_LEN_MM / 2`
  (a lobe) or `|y| <= NECK_W_MM / 2` (the neck); `NECK_LEN_MM = 4`,
  `NECK_W_MM = 3`. An offset deeper than 1.5 mm cannot pass the neck, so
  each lobe gets its own rings; a hop between lobes is at least 4 mm, over
  the scallop link threshold `cusp_r * 3.0` (`research.rs:569`) = 3 mm for
  the D2 ball. A `const _: () = assert!(..)` holds
  `NECK_LEN_MM > 3 * TOOL_RADIUS_MM && NECK_W_MM < NECK_LEN_MM`. The doc
  header states the construction and the history. The vacuity guard, the
  "no fed Linking leg" guard and the ceiling assertion are unchanged. The
  hookup (30 mm) is still over the plate diagonal.
- New fixture, current tree: 1 region, 12 fragments, 11 surface links (all
  clearance hops), 11 horizontal fed link legs, 0 under the stock top.
- Injection: the intra-region relink loses its ceiling
  (`link_ceiling: None` in the `RelinkParams` of `unified_finish.rs`, the
  G-LINKLOAD defect). RED at line 247: "64 of 64 legs, first
  [-7.139, -6.750, -13.289] -> [-6.749, -6.458, -12.599]". Restored with
  `command cp -f`, `cmp` clean.
- The second test of the file (`a_ceiling_below_the_surface_reproduces_the_fresh_arm_exactly`)
  uses the same `cone()`; it passes, now with junctions in the fixture.

### 12.3 Gates

| Gate | Result |
|---|---|
| `finish_resolution_policy_pr3` | `ok. 10 passed; 0 failed` |
| `island_stay_down_links_o3` | `ok. 2 passed; 0 failed` |
| seedring sentry | `ok. 3 passed; 0 failed` |
| seededge sentry | `ok. 2 passed; 0 failed` |
| tierburial sentry | `ok. 1 passed; 0 failed` |
| golden | `FAILED. 1 passed; 1 failed; 1 ignored`: 43 changes; the sorted (arm, field) list equals the 43 rows of 11.10 exactly |
| clippy `-p rs_cam_core --all-targets --features heavy-tests,research,test-support -- -D warnings` | NOT RUN TO THE END: the lib fails on 2 `eprintln!` in `src/adaptive3d/clearing.rs:4344` and `:4372` (`RETRYDBG`, marked `TEMPDBG`). Another session's file; not touched |
| `rustfmt --edition 2024 --check` | clean on both changed test files |

### 12.4 Changed files, breaks, open points

- Changed: `tests/finish_resolution_policy_pr3.rs` (pin, message, history
  row, paragraph), `tests/island_stay_down_links_o3.rs` (fixture, consts,
  doc header). No `src/` file changed; no golden file changed.
- Breaks: none.
- Open: clippy must run again when the `TEMPDBG` lines leave
  `adaptive3d/clearing.rs`.
