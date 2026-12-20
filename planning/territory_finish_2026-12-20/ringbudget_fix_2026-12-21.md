# G-RINGBUDGET: the scallop ring limit is a bound (2026-12-21)

Status: implemented, not committed. The lead reviews the diff and runs the
gates again.

## 1. What I built

The offset cascade of the scallop op (`iso_field = false`) had a ring limit
of `ceil(max_extent / flat stepover × 0.5) + 10`. On relief the loop takes a
smaller step than the flat stepover, so a correct cascade reached the limit
and refused (Wanaka op 44: 154 rings, 4 914 mm² uncut). The limit is now a
BOUND, derived from the smallest step that the loop can take.

Case: **a guaranteed floor exists** (not the "no progress" case). Evidence
from the code:

1. `ring_generation.rs`, the offset loop: the stepover is
   `so.max(F).min(3 cusp_r)`, with `F = cusp_r × 0.05`. `PolygonReduce::
   PerPolygon` clamps each distance with the same floor.
2. The shipped cleanup is `RingCleanup::ArcCascade`: the next ring is the
   cavalier offset of the arc ring (`OffsetRingSet::offset_per_group`), with
   no decimation.
3. Cavalier keeps a slice of the raw offset when it is no nearer than
   `d - eps` to the source. `eps` is the default `offset_dist_eps` = 1e-4
   (`cavalier_contours-0.7.0`, `src/polyline/pline_types.rs` line 79 and
   `src/shape_algorithms/mod.rs` line 130). `RingGroup::offset` passes the
   default options. So each offset erodes the region by at least `F - eps`.
4. `RingGroup::offset` (`polygon.rs`) drops an inverted or grown loop
   (G-RINGCAP). No ring grows. A cavalier panic counts as a collapse (an
   empty set), not as a stall.
5. Iterated erosion by disks adds the radii. The inradius of a region is at
   most `E / 2`, with `E` the larger side of its bounding box.

The bound: `K = ceil(E / (2 (F - eps))) + 1`. The `+ 1` is the margin: at
depth exactly equal to the inradius, the erosion can leave a set of zero
area (a point or a medial segment), and the next offset of that set is
empty. No other margin is necessary, because steps 1 to 5 give a lower
limit for each step, not an estimate.

Code:

- `ring_generation.rs`: `RING_STEP_FLOOR_FRACTION` (0.05, the old literal
  of the clamp), `OFFSET_DIST_EPS_MM` (1e-4, cited above),
  `pub fn ring_step_floor_mm(cusp_r)`, `pub fn scallop_cascade_ring_bound(
  boundary, cusp_r)`. The clamp reads `ring_step_floor_mm`, so the clamp and
  the bound cannot disagree. The value of the clamp does not change.
- `research.rs`: the limit is computed PER REGION from the region's own
  exterior (`scallop_cascade_ring_bound(region_boundary, cusp_r)`), in the
  region loop. The old block (the extent of the mesh bbox plus 2 tool
  radii, and the three-arm `ScallopRingBudget` selector) is deleted. A
  history comment names this report.
- `scallop.rs`: the re-exports change (see section 5). The production
  wrapper and `scallop_toolpath_structured_annotated_with_resolution` call
  `scallop_toolpath_research` with no budget argument.
- G-RINGLIMIT stays: a cascade that reaches its limit with interior left
  refuses (`ScallopStop::RingLimit`, `OperationError::RingLimit`). Through
  the session, this now means a defect (an offset that made no progress),
  not relief.
- `session/multitool.rs` and the planner's iso switch: not touched.

## 2. Where the code differs from the design

- The bound uses the extent of each region, not the mesh bbox plus the
  tool radius. A machining region can be wider than the mesh, so only the
  region's own extent gives a true bound. Result: a correct cascade cannot
  reach the limit through the session door on ANY fixture. The old
  G-RINGLIMIT fixture (the ridged board, 200 mm, cusp 0.05) no longer
  truncates.
- So the G-RINGLIMIT sentry truncates by construction at KERNEL level, not
  through the session (the brief's hint was "a region wider than
  max_rings × floor"). It calls the public `generate_scallop_rings` with an
  explicit `max_rings = 3` on a 50 mm flat square. Vacuity guards:
  `(3 + 1) × 3 cusp_r < 25 mm` (4 offsets at the LARGEST step, the clamp
  ceiling, leave interior), and `3 < scallop_cascade_ring_bound(square)`.
  It maps the refusal through `OperationError::from(ScallopStop::RingLimit)`,
  matches `OperationError::RingLimit`, and checks the text ("ring limit",
  the area, "iso_field"). Claim 3 (the iso field generates on the ridged
  board through the session) stays.
- The research arms that decimate a flattened ring (`RingCleanup` other
  than `ArcCascade`) can move a ring edge outward by a chord sagitta. The
  bound does not cover them. They have no production caller. A research
  run on them can refuse at the bound; that is a correct refusal of a
  defect of that arm.

## 3. Injection results

Sentry `a_relief_scallop_cascade_ends_inside_its_ring_bound_g_ringbudget`
(new): the A/M9 corrugation (`sawtooth_plate(25, 2, 1)`, ball D 3, cusp
0.005, tolerance 0.1, `iso_field = false`). Two tests: the kernel call ends
with `untouched_mm2 == 0` (vacuity guard: its offsets are more than the old
flat budget), and the session door generates with
`truncated_core_mm2 == Some(0.0)`.

| Tree | Result |
|---|---|
| HEAD (before the fix) | `test result: FAILED. 0 passed; 2 failed`. Both: "reached its ring limit (119 rings) before it covered region 1 of 1; 14 mm² of the interior would stay uncut." |
| Fix + injection (flat budget put back in `research.rs`) | `test result: FAILED. 0 passed; 2 failed`. "reached its ring limit (116 rings) ... 24 mm² ... would stay uncut." |
| Fix (file restored with `command cp -f`, `cmp` clean) | `test result: ok. 2 passed; 0 failed` |

The injection used the extent of the mesh bbox plus ONE tool radius; HEAD
used plus two radii (`extent_x - origin_x`, each widened by the radius).
So the injection gives 116 rings, not 119. Both are red.

## 4. Moved pins and text

- Op golden `every_op_keeps_its_toolpath_g_opgolden`:
  `test result: FAILED. 1 passed; 1 failed; 1 ignored`, 43 changes. The
  sorted (arm, field) list equals the 43 rows of
  `seedring_fix_report_2026-12-20.md` §11.10 exactly (a set `diff`: no
  difference). No scallop arm moves. I blessed nothing.
- No other pin moved. No golden file and no stamp kernel changed.

## 5. Breaks

- `ScallopRingBudget` (enum, three arms) is deleted.
- `scallop_toolpath_structured_annotated_with_resolution_and_ring_budget`
  is deleted.
- `scallop_toolpath_research` and `scallop_toolpath_research_with_link` lose
  the `ring_budget` argument.
- New public items: `scallop::ring_step_floor_mm`,
  `scallop::scallop_cascade_ring_bound` (re-exported from
  `ring_generation`).
- Tests:
  - `checkpoint_b_resolution_ab.rs`: `max_rings_budget_experiment`
    (`#[ignore]`, PR-8c evidence) and
    `the_three_ring_budgets_are_three_different_numbers` are deleted. They
    measured the three budgets; the selector is gone, and the claim is
    retired.
  - `scallop_solo_vs_unified_s1.rs`: the budget arms C2 (reach policy) and
    C3 (clamp floor) are deleted. Arm C (shipped) now completes; the gouge
    oracle and the svg dump use C. The arms table has 6 rows, not 8.
  - `standing_material_channel_am9.rs`: `a_truncated_cascade_refuses_with_its_area`
    and its fixture `truncated_cascade_session` are deleted. That
    corrugation no longer truncates: its relief case is the new
    G-RINGBUDGET sentry, and the refusal text check is in the G-RINGLIMIT
    sentry. The unused `clippy::panic` and `clippy::print_stdout`
    expectations are removed.
  - `scallop_candidates_m4.rs`, `ring_sample_bound_w14.rs`,
    `scallop_isofield_gouge_m4.rs`, `offset_candidates_m5.rs`: the
    `ScallopRingBudget::FlatGroundStepover` argument is removed.
  - `a_truncated_scallop_cascade_refuses_g_ringlimit.rs`: reworked (section
    2).

## 6. Proof 1: Wanaka "3 Front", op 44, `iso_field = false`

Job `planning/rivmap_block_job/nz_wanaka_21_front_planner_review.toml`, the
variant files of `iso_switch_retire_2026-12-21.md` (`c050_off`,
`c075_off`), keep-through 19, cell 0.2 mm. Binary: release `rs_cam_cli`
of this tree, copy `/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_ringbudget`.
Numbers from the `extract.py` of that report (uncut = material over the
model, in the relief less 3 mm of rim).

| cusp | strategy | result | rings (bound) | uncut | op 44 time | over 0.2 / 0.5 / 1.0 mm (mm²) | worst gouge | gouge > 0.05 mm |
|---|---|---|---|---|---|---|---|---|
| 0.05 | iso (2026-12-21 report) | generates | n/a | 0 | 51.2 min | 30 320 / 11 378 / 2 094 | -0.048 | |
| 0.05 | offset, old limit | refuses | 154 (cap) | 4 914 | none | none | none | |
| 0.05 | **offset, bound** | **generates** | **201 (994)** | **0** | **41.6 min** | **28 719 / 10 973 / 2 085** | **-0.035** | **0 mm²** |
| 0.075 | iso (2026-12-21 report) | generates | n/a | 0 | 42.6 min | 32 295 / 12 254 / 2 353 | -0.050 | |
| 0.075 | offset, old limit | refuses | 128 (cap) | 4 640 | none | none | none | |
| 0.075 | **offset, bound** | **generates** | **165 (994)** | **0** | **34.2 min** | **29 956 / 11 493 / 2 371** | **-0.035** | **0 mm²** |

- "rings" is `ring_total` of the op's semantic trace; "bound" is the
  `max_rings` of the log line "Generating scallop rings". The bound does
  not depend on the cusp height: `F` depends on the cusp radius only.
- "uncut" is `truncated_core_mm2` (`untouched_material_mm2` is also 0).
- The offset cascade is faster than iso at both cusps (-9.6 and -8.4 min)
  and leaves less material over 0.5 mm (-405 and -761 mm²). Wall time of
  each variant run: about 25 s.

Metrics: `ringbudget/metrics/wanaka_op44_off.json`.

## 7. Proof 5: wide block, batch i_rb

`variants/i_rb/` is a copy of `variants/i/` (the six `.toml` files are
byte-identical, `cmp`); only the project paths in `variants.json` change.
Run: `CLI=<the binary above> run_batch.sh i_rb 20
planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml` (exit 0),
then `extract.py i_rb`. The metrics moved to
`ringbudget/metrics/i_rb.json`. `ringbudget/compare_rb.py` compares every
leaf of every row with `metrics/i.json`, less the clock `wall_s`, and
asserts no difference.

| variant | status | front min (old -> new) | over 0.5 mm2 | gouge 0.05 mm2 | differing result keys |
|---|---|---|---|---|---|
| i_r15_r1 | ok -> ok | 282.8 -> 282.8 | 500.8 -> 500.8 | 0.0 -> 0.0 | 0 |
| i_r1only | ok -> ok | 244.2 -> 244.2 | 490.3 -> 490.3 | 0.0 -> 0.0 | 0 |
| i_r2_r1 | ok -> ok | 268.9 -> 268.9 | 392.7 -> 392.7 | 0.2 -> 0.2 | 0 |
| i_r2_r15_r1 | ok -> ok | 235.3 -> 235.3 | 1016.9 -> 1016.9 | 0.2 -> 0.2 | 0 |
| i_r3c_r15_r1 | ok -> ok | 308.9 -> 308.9 | 507.8 -> 507.8 | 0.2 -> 0.2 | 0 |
| i_r3c_r2_r1 | ok -> ok | 295.6 -> 295.6 | 444.4 -> 444.4 | 0.2 -> 0.2 | 0 |

Every row is unchanged in all its numbers (move counts, distances, machine
times, findings, the surface areas). The planner gives the whole-board
tier `iso_field = true`, and each per-island cascade ended inside the old
limit, so the bound does not change it.

Limit: I did not compare the G-code byte for byte. I deleted
`~/.cache/rs_cam_wide/sweep/i_rb` (per the brief) before I saw that
`sweep/i` still holds the old G-code. The equal move counts and distances
on every op are the evidence.

The heavy output (`~/.cache/rs_cam_wide/ringbudget/`, `sweep/i_rb`) is
deleted. Disk at the end: 36 GB free.

## 8. Gate results (`test result:` lines)

All through `scripts/cargo_lane.sh`, in `timeout`.

| Gate | Result |
|---|---|
| `a_relief_scallop_cascade_ends_inside_its_ring_bound_g_ringbudget` | ok. 2 passed; 0 failed |
| `a_truncated_scallop_cascade_refuses_g_ringlimit` | ok. 2 passed; 0 failed |
| `a_scallop_cascade_ends_within_its_ring_cap_g_ringcap` | ok. 2 passed; 0 failed; 2 ignored |
| `a_pocket_cascade_never_emits_an_inverted_ring_g_ringcap` | ok. 1 passed; 0 failed; 2 ignored |
| `standing_material_channel_am9` | ok. 4 passed; 0 failed |
| `scallop_is_the_same_in_parallel_perf3` | ok. 2 passed; 0 failed |
| `finish_resolution_policy_pr3` | ok. 10 passed; 0 failed |
| `a_finish_ring_on_a_straight_edge_follows_the_surface_g_seedring` | ok. 3 passed; 0 failed |
| `a_seed_ring_cuts_every_edge_of_its_region_g_seededge` | ok. 2 passed; 0 failed |
| `island_stay_down_links_o3` | ok. 2 passed; 0 failed |
| `a_scallop_ring_connector_rides_the_surface_g_tierburial` | ok. 1 passed; 0 failed |
| `fed_chords_ride_the_surface_g_tierburial` | ok. 4 passed; 0 failed |
| `an_arc_fit_holds_its_source_in_3d_g_tierburial` | ok. 2 passed; 0 failed |
| `edge_drop_matches_the_sampled_profile_g_tierburial` | ok. 4 passed; 0 failed |
| `tier_fine_burial_sources_g_tierburial` | ok. 0 passed; 0 failed; 1 ignored |
| `scallop_iso_field_config` | ok. 2 passed; 0 failed |
| `the_research_arms_are_feature_gated_fin01` | ok. 2 passed; 0 failed |
| core `--lib finish::scallop` | ok. 34 passed; 0 failed; 3015 filtered out |
| op golden | FAILED. 1 passed; 1 failed; 1 ignored (the 43 known rows, section 4) |
| viz `--lib` (`-j 2`, `--test-threads 2`) | ok. 774 passed; 0 failed; 2 ignored |
| mcp | ok. 43 passed; ok. 0 passed |
| cli | 22 binaries, all ok (largest: 88 passed; 0 failed) |
| workspace clippy (root "Full lint") | clean (rc 0); only the future-incompat note of `nom` and `quick-xml` |
| rustfmt | each changed file is clean (`rustfmt --edition 2024 --emit stdout < file`, compared with the file) |

The g_ringlimit and am9 files were run again after the clippy fixes:
ok. 2 passed and ok. 4 passed.

Format note: `rustfmt <file>` on a test file or on `scallop.rs` also
formats the child modules (`common/`, `scallop/`). I formatted each file
through stdin, so no other file changed.

## 9. Open points

1. A cascade that makes no progress (a defect) now runs up to `K` offsets
   before it refuses: 994 on the Wanaka board, more on a larger board.
   Each offset is cheap when the region does not shrink, but a check for
   "no area change in one offset" would refuse at once. I did not add it:
   the brief asks for one of the two cases, and the bound case applies.
2. Stale prose that I do not own (not edited): `finish/scallop_math.rs`
   ~130 and ~154, `finish/unified_finish/band_kernels.rs` ~160 and
   `finish/scallop_isofield.rs` lines 15 and 43 still describe the
   flat-ground budget or the truncation on relief. `research.rs` ~49 (the
   iso-field doc) names "the `max_rings` budget" as history.
3. The planner's whole-board iso switch (`session/multitool.rs`
   ~1271-1283) now guards nothing against the ring limit. Section 6 shows
   the offset cascade generates on the 2026-12-07 case, faster and with
   less material over 0.5 mm than iso. Retiring the switch is the lead's
   decision; it moves the wide-block rows.
4. The decimating research arms are outside the bound (section 2).
