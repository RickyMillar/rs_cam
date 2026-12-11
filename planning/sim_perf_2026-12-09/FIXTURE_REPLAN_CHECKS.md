# Fixture replan checks: `rivmap100_tiered_finish.toml` (2026-12-12)

Stage: measurement only. No file under `crates/` or `planning/fixtures/`
changed. The fixture is older than G-PLANDEFAULTS (f15c18842). Its tier 1
boundary has `treatment = "slope_compensated"` and no `fill_holes_below_mm2`.
This file checks the two conditions of the operator for the move to the
present defaults, and the fill question.

## Setup

- HEAD ae0ec815b (plus 2c476b0dc and 83329f578 of another session; no
  engine change). Profiling CLI built with the `gates.sh` lines 9-12 form.
- Three variants of the fixture:
  - `base`: the fixture as committed.
  - `formed`: the fixture with tier 1 `treatment = "formed"`.
  - `fill`: `formed` plus `fill_holes_below_mm2 = 6400.0`.
  - Variant files: `~/.cache/rs_cam_simperf/terr/variants/rivmap100_tiered_finish_v{formed,fill}.toml`.
- Project runs: `~/.cache/rs_cam_simperf/replan/run.sh` (the `bench.sh`
  form, `--resolution 0.1 --summary --sim-artifact --emit-gcode`).
  Base against `band/wlwin` with `compare_runs.py`: IDENTICAL.
  `job.nc` sha256 of `formed` and `fill` equals the earlier `terr/v*` runs.
- Wall and peak RSS: base 40.98 s / 950672 kB, formed 39.41 s / 912684 kB,
  fill 43.52 s / 902928 kB.
- Surface: `rs_cam_cli variants --deviations`, cell 0.1 mm, 1101 x 1101 grid.
- 0 collisions and 0 rapid collisions in all three runs.

| Run | Tier 1 time (s) | Tier 1 moves | Job time (s) |
|---|---|---|---|
| base | 2345.907 | 91313 | 5979.32 |
| formed | 1920.010 | 75122 | 5553.43 |
| fill | 1920.206 | 75431 | 5553.62 |

`formed` cuts tier 1 time by 425.9 s (18.2 %).

## Check 1: the new `project.sim_outside_envelope` warning on tier 1

Verdict: NO REAL RISK. Each new sample is a full-slot sample whose width
is above the linear interpolation of the engaged-diameter curve by
0.0006 to 0.0027 mm. The tool cuts exactly its own engaged diameter. The
warning is a measurement artifact.

### Method

`extract.py` writes the tp 1/8/9 samples of `simulation.json` to
`<run>/samples.npz`. `pop.py`, `full.py` and `margin.py` rebuild
`compute::simulate::envelope_placement` (`simulate.rs:1215-1394`,
`feeds/envelope.rs:2384-2485`):

- population: `judged_group == Body` (`tool_load/locality.rs:122`);
- width: `ae = r(1 - cos psi)`, psi clamped to [0, pi], `r = d_eng(ap)/2`
  (`feeds/engagement.rs:236-266`);
- limit: the Diameter ceiling. On a tapered ball at a free depth,
  `diameter_edge` (`feeds/envelope.rs:4724-4760`) gives an `AeCurve`,
  piecewise linear over the depth columns;
- outside: margin `(cap - ae)/cap < -1e-9`.

The rebuild gives the counts of the warning exactly: tier 0 has 11 in every
run; tier 1 has base 0, formed 3, fill 2. The curve nodes of
`rs_cam_cli suggest --json` match `d_eng = 2*sqrt(2*R*ap - ap^2)` to 8.9e-16.

### The tier 1 samples

Tool 6: R1.0, half-angle 5.7 deg, knee `ap = R(1 - sin a) = 0.9007`.
Every sample: arc = pi (full slot), `cut_kinematics = "helix"` (an
arc-fitted 3D arc), intent `finishing_cut`, removed volume 0.0021 to
0.07 mm3.

| Run | Move | X | Y | Z | ap | d_eng(ap) | curve | margin | over by (mm) |
|---|---|---|---|---|---|---|---|---|---|
| formed | 33019 | 90.666 | 89.527 | 3.650 | 0.5894 | 1.82368 | 1.82304 | -0.0349 % | 0.00064 |
| formed | 34932 | 90.302 | 90.187 | 3.514 | 0.9231 | 1.99458 | 1.99226 | -0.1167 % | 0.00232 |
| formed | 61637 | 60.025 | 85.838 | 5.148 | 0.4648 | 1.68951 | 1.68686 | -0.1573 % | 0.00265 |
| fill | 26356 | 91.905 | 88.446 | 3.426 | 0.6357 | 1.86254 | 1.86075 | -0.0960 % | 0.00179 |
| fill | 35969 | 60.025 | 85.838 | 5.148 | 0.4648 | 1.68951 | 1.68686 | -0.1573 % | 0.00265 |

- Direction: the width (ae) is above the limit. No depth limit and no
  feed limit binds.
- What is there: the top-right corner near X90 Y90 and a point at X60 Y86.
  All points are inside the tier 1 footprint of base and of the variant.
- Move 34932 has ap just past the knee. It sits in the curve segment
  0.8224 to 0.9822, across the knee.
- Why it crosses: on the concave ball part the true `d_eng(ap)` is above
  the linear chord between two curve nodes. A full slot has
  `ae = d_eng(ap)` exactly, so it lands above the chord.
  `measured_edge` replaces an `AeCeiling` with `d_eng`, but not an
  `AeCurve`.
- Base at the same places: base tier 1 has no full-slot sample. The base
  samples within 0.5 mm of the five points have a max arc of 2.270,
  1.771, 2.634 and 2.635 rad. With `ae/d_eng = (1 - cos psi)/2` they are
  inside by 6 % or more. So base has the same places below the threshold
  and does not cut a full slot there.

### Tier 0 (11) and the rough (9411)

- Tier 0 (tool 12: R2.0, 2.9 deg, knee 1.8988): 15 full-slot samples.
  11 are on the ball part or across the knee and cross by 0.0072 to
  0.1141 %. The 4 samples on the linear taper (ap 2.03 to 2.29) sit on
  the curve and are inside. The count is 11 in all three runs, so it is
  not new.
- Rough: 9411 samples, the same in all runs. The binding limit is machine
  rigidity: depth 8.00 mm against 2.59 mm (209 %). This is a different
  limit and a real cut depth. Do not add it to the finish counts.

## Check 2: the finished surface

Verdict: WORSE, OUTSIDE THE PLAN TOLERANCE IN THE DROPPED AREA. Net area
above 0.15 mm grows by 144 mm2 (+9.3 %) and above 0.03 mm by 225 mm2.
The mean deviation grows by 0.003 mm. p99 improves (0.661 to 0.617 mm).
The loss is in the 1320 mm2 that `formed` takes out of tier 1.

Scripts: `surface.py`, `territory.py`, `fig2.py`. dev = column top z minus
model z. Yardsticks: scallop 0.03 mm, tier tolerance 0.15 mm.

### Deviation above the model (all cells)

| Run | max | p99 | p50 | mean | min |
|---|---|---|---|---|---|
| base | 5.987 | 0.661 | 0.0285 | 0.0802 | -0.4538 |
| formed | 5.996 | 0.617 | 0.0314 | 0.0832 | -0.4538 |
| fill | - | 0.617 | - | 0.0832 | - |

dev > 0 only: base p99 0.679, mean 0.0878; formed p99 0.632, mean 0.0905.
The min -0.4538 is the same cell in base and variant (see open points).

### Formed against base, top z per cell

- More material in formed: 389461 cells (3894.6 mm2). Excess max 0.893,
  p99 0.356, p50 0.0199, mean 0.0446 mm.
- Less material in formed: 321789 cells (3217.9 mm2). Deficit max 0.919,
  p99 0.447 mm.
- Over 0.03 mm: more on 1484 mm2, less on 1117 mm2.
- Over 0.15 mm: more on 247 mm2, less on 193 mm2.

Cells above a yardstick (dev):

| Threshold | base | formed | change |
|---|---|---|---|
| > 0.03 mm | 488973 cells | 511426 cells | +225 mm2 |
| > 0.15 mm | 154852 cells | 169276 cells | +144 mm2 (+9.3 %) |

Above 0.15 mm: 428 mm2 is new in formed, 284 mm2 is gone.
Base itself has 1549 mm2 (15 %) above 0.15 mm.

### By tier 1 footprint

Footprint: the tier 1 cut samples, dilated 1 mm. Base 7930 mm2, formed
7298 mm2.

| Zone | Area (mm2) | mean dev base -> formed | p99 base -> formed | > 0.15 base -> formed (mm2) |
|---|---|---|---|---|
| both | 6598 | about equal | about equal | about equal |
| base only (formed drops it) | 1320 | 0.050 -> 0.114 | 0.421 -> 0.786 | 105 -> 324 |
| formed only (formed adds it) | 681 | 0.150 -> 0.075 | - | 192 -> 106 |
| neither | 1420 | equal | equal | equal |

- Base only: large patches in the centre and the lower part (X20-60,
  Y10-80). Tier 0 leaves these cells, and the ball R2.0 does not reach the
  surface to the tolerance there.
- Formed only: the left edge, the top-left, the right side and the top-right
  corner. Formed improves these.

### Images (read)

- `~/.cache/rs_cam_simperf/replan/excess_formed.png`: red = formed leaves
  more, blue = formed leaves less. Red patches in the centre (X20-60,
  Y10-80). Blue patches at the left edge and the corners. Fine
  scallop-phase noise everywhere.
- `~/.cache/rs_cam_simperf/replan/territory_formed.png`: the base and
  formed tier 1 footprints.
- `~/.cache/rs_cam_simperf/replan/excess_fill.png`: written, not read.
  Fill and formed differ on 14160 cells only (see check 3).

## Check 3: the fill

Verdict: NO DIFFERENCE THAT MATTERS. `fill` against `formed`: tier 1
+0.2 s, +309 moves, surface counts within 0.03 %, 2 envelope samples
against 3. The fill holds the plan default; it does not change the
outcome here.

| Item | formed | fill |
|---|---|---|
| Tier 1 time (s) | 1920.010 | 1920.206 |
| Tier 1 moves | 75122 | 75431 |
| Envelope samples, tier 1 | 3 | 2 |
| dev > 0.15 mm (cells) | 169276 | 169325 |
| dev > 0.03 mm (cells) | 511426 | 511050 |
| top z differs | - | 14160 cells, max 0.25 mm |
| `region_count` (boundary clip) | 24 | 24 |
| Unified regions | 10 | 10 |
| Rings (`ring_total`) | 528 | 518 |
| Monotone regions | 1 | 1 |
| Footprint holes (proxy) | 43 | 42 |

Base for reference: `region_count` 11, 14 unified regions, 771 rings,
8 monotone regions, 57 footprint holes. Footprint holes are a proxy:
enclosed background components of the 1 mm dilated sample footprint,
not the boundary polygons.

Region cap: `formed` and `fill` both log `tier_islands: island count still
over the cap ... tier=1 total_islands=25 cap=24 close_raises=0`. So the cap
binds and one island drops in each. Base has 11 islands, below the cap.

### Field list: the fixture against `plan_multitool_finishing` today

A sound field list needs a planner run. The ignored test
`write_rivmap100_tiered_finish_fixture`
(`crates/rs_cam_core/tests/tier_band_overlap_g_overlapfill.rs:502`)
runs the planner with `RIVMAP_LADDER = [12, 6]`, tolerance 0.15,
`TierFeeds::Suggest` for both tiers, `..MultitoolPlanSpec::default()`, and
saves OVER the fixture. This stage must not run it. The lead runs it; then
`git diff` of the fixture is the exact list. The list below comes from
the code (`session/multitool.rs`, `compute/config.rs`,
`maps/tier_islands.rs`).

Fields that differ (both tiers unless stated):

1. Tier 1 `boundary.source.planned_tier_regions.treatment`:
   `slope_compensated` -> `formed` (`MultitoolPlanSpec::default`,
   `multitool.rs:288`).
2. Tier 1 `...islands.fill_holes_below_mm2`: absent (0) -> `6400.0`
   (`DEFAULT_PLAN_FILL_HOLES_MM2`, `multitool.rs:121, 290`).
3. `dressups.feed_max_rate`: `3000.0` -> absent (None, the machine maximum,
   `max_feed_mm_min = 10000.0` in the fixture). `plan_tier_dressups` starts
   from `DressupConfig::for_op`, whose base has `feed_max_rate: None`
   (`config.rs:1670`). The fixture runs both tiers capped at 3000 mm/min
   (stderr: "runs 449 to 3000", "runs 240 to 3000").
4. `dressups.ramp_angle`: `3.0` -> absent (`EntryAngle::Rule`; the writer
   omits `Rule`, `feeds/entry_rule.rs:187-199`).
5. `dressups.link_max_distance`: `10.0` -> absent (`LinkDressupParams`
   default `max_distance: None`, `config.rs:1108-1116`).
6. `operation.params.feed_rate` and `spindle_rpm`: Suggest today gives
   tier 0 4572 mm/min at 18000 RPM (fixture 3539 at 15130) and tier 1
   2743 mm/min at 18000 RPM (fixture 3678 at 24000). Source:
   `~/.cache/rs_cam_simperf/replan/suggest.json` (Suggest on the present
   fixture ops). The plan Suggest reads the add door
   (`new_op_suggest_slots`), so its numbers can differ again.
7. `operation.params.plunge_rate`, `ramp_feed_rate` and the four
   `feeds_provenance` blocks: Suggest rewrites them. Exact values only from
   a planner run.
8. `planner_origin.plan_id`: `0` -> `1` (`next_plan_id` = one past the
   largest stored id, `multitool.rs:1024-1030`).
9. `id` of both toolpaths: the plan removes ids 8 and 9 and adds two new
   ops, so the ids and the position in `toolpath_indices` can change.

Fields that the code writes with the value the fixture already has: `name`
("Finish tier 0 (R2.0)", "Finish tier 1 (R1.0)"), `enabled`, `tool_id`,
`model_id`, `boundary_inherit = false`, `stock_source =
from_remaining_stock`, `coolant = off`, heights (auto, `bottom_z` manual
-0.2 = mesh min z - 0.2), tier 0 boundary disabled (source stock), tier 1
boundary enabled, center, offset 0, `tool_ids [12, 6]`, `tier`, `cell_mm
0.4`, `tolerance_mm 0.15`, `margin_mm 0.5`, islands `coarseness 1.0`,
`overlap_mm 2.0`, `max_regions_per_tier 24`, `rim_erosion_mm 0.0`,
`max_close_raises 0`; `scallop_height 0.03`, `raster_stepover`
0.6902173570694959 / 0.4862098312457287 (`equal_cusp_stepover_mm`),
`stock_to_leave 0`, `intra_region_hookup_mm 25`,
`monotone_cell_decomposition true`, `entry_style none`, `lead_in_out
false`, `link_moves false`, `arc_fitting true`, `arc_tolerance 0.015`
(0.03 x `TIER_ARC_TOLERANCE_PER_CUSP_HEIGHT` 0.5), `feed_optimization
true`, `feed_ramp_rate 200`, `optimize_rapid_order true`,
`planner_origin.tier`, `tier_count 2`.

Not sure from the code: `z_step`. `restore_planned_geometry`
(`multitool.rs:1336-1346`) restores `scallop_height`, `raster_stepover`,
`stock_to_leave` and `monotone_cell_decomposition`, but not `z_step`. If
Suggest rebuilds the operation from the type defaults, `z_step` changes.
The fixture, which this planner wrote before, has `z_step` equal to the
stepover. A planner run settles it.

Nearest variant: `fill` has fields 1 and 2. Neither variant has fields 3
to 9. Field 3 (the 3000 mm/min cap goes away) and field 6 (the feeds)
change the machine time of both tiers. The times in this file hold only
at the present fixture feeds.

## Open points

1. `rs_cam_cli variants --resolution 0.1` refuses every variant: "after the
   tail commands the session is not the variant file: it differs at
   'job.simulation'". The override goes into the base session and the
   variant check then fails. Workaround here: temporary copies with
   `[job.simulation] resolution_mm = 0.1` (removed). This is a defect of
   the `variants` tool.
2. The check 1 artifact: `measured_edge` could replace a Diameter
   `AeCurve` with `d_eng` too, as it does for an `AeCeiling`. Then a full
   slot sits on the limit and the 11 + 2/3 finish samples go away. Not done
   (measurement stage).
3. `max_regions_per_tier = 24` binds on `formed` and `fill` (25 islands).
4. The gouge min -0.4538 mm is in base too. It is not a result of this
   change. It needs its own look.
5. The planner feeds differ from the fixture feeds (field list 3 and 6).
   The lead decides whether the fixture keeps `TierFeeds::Suggest`, or
   `TierFeeds::Set` with the present values, before the regeneration.
6. The surface loss of check 2 is in the area that `formed` gives back to
   tier 0. A move to `formed` trades 425.9 s of tier 1 time for +144 mm2
   above the 0.15 mm tolerance.
