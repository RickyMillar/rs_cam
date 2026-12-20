# Why the scallop ring cascade reaches its ring cap (2026-12-20)

Brief: find the stall that makes the scallop offset cascade reach
`max_rings` (`finish/scallop/research.rs:401`), write a red sentry, and
propose a fix. The cap stays. No production code changed. No commit.

## 1. Result in one paragraph

The stepover does not stall. An inward offset of a small CCW loop gives a
CW (inverted) loop. Each next inward offset GROWS a CW loop by about one
perimeter × step. The cascade never empties, so it runs to the cap. The
refusal then reports the area of the grown loop as "uncut interior". The
cause is in cavalier_contours 0.7.0, and `RingGroup::offset`
(`polygon.rs`) passes the inverted loop on because nothing checks the
orientation of an output ring. A probe arm that drops the inverted loop
collapses both failing regions in 12 and 9 rings, and changes no other
region of either op.

## 2. Reproduction at HEAD 6fa1df688

| Case | CLI at HEAD | Probe (same cascade, emulated) |
|---|---|---|
| `f_r2_r15_r1` op 50 | 352 rings, region 24 of 24, 85731 mm², 13.3 s, 0 panics, `min_stepover=0.624` | region index 23 (377.6 mm², 1 hole, 320 vertices) does not collapse; row 352 area 85731.36 mm² |
| `g_r15_r1_r05` op 50 | not re-run with the CLI | region index 19 (132.24 mm², no hole, 204 vertices) does not collapse; row 499 area 27788.31 mm² (the refusal says 27788) |
| territory `T_sea_R2__R1split_ovr` op 45 | 29497 caught panics, then no log line until the 300 s timeout (exit 124, RSS 0.8 GB) | not probed |

The f run needed a scratch copy of the project with op 50 on
`stock_source = "fresh"` and `max_depth_of_cut = "off"`: the CLI refused
op 50 on remaining stock. The territory run used a scratch copy of
`variants/t20b/T_sea_R2__R1split_ovr.toml` with the same two changes on
op 45 and `--skip 18,20,44,24`.

All other regions collapse: f regions 0-22 in 8-37 iterations, g regions
0-18 and 20-23 in at most 15 iterations.

## 3. The per-ring record

f region 23 (signed arc-domain areas; + is CCW):

| Ring | Area mm² | Step mm | Signed groups mm² |
|---|---|---|---|
| 0 | 377.60 | 0.469 | 383.28, hole −5.68 |
| 3 | 219.98 | 0.475 | 219.98 |
| 8 | 35.87 | 0.513 | 35.87 |
| 9 | 16.54 | 0.495 | 15.68, 0.17, 0.69 |
| 10 | 9.72 | 0.495 | 7.12, **−2.60** |
| 11 | 9.52 | 0.509 | 2.20, −7.33 |
| 12 | 13.79 | 0.478 | 0.06, −13.73 |
| 13 | 21.18 | 0.533 | −21.18 |
| 352 | 85731.36 | 0.531 | −85731.36 |

g region 19: rings 0-8 fall from 132.24 to 1.73 mm². Ring 9 is (0.315,
**−0.082**). From ring 10 on there is one CW loop: 0.33, 0.75, 1.33, ...
27788.31 at ring 499.

The stepover is not small. f region 23: min 0.267, median 0.495, max 0.624
mm. g region 19: min 0.281, median 0.379, max 0.432 mm. Late growth per
ring: 625.7 mm² (f), 115.6 mm² (g). This is the perimeter of the grown loop
times the step, which is the signature of an outward offset.

My first hypothesis (convex curvature drives the stepover to its floor) was
wrong for these cases. The curvature p99 over f region 23 is at most 0.76
/mm, under 1/R.

## 4. The cause

Ring 9 of f region 23 has a 0.687 mm² group. In the arc domain it is a
5-vertex loop: four concave arcs of r = 4.405 mm (centres (458.5, 259.7),
(458.5, 259.3), (461.9, 253.5), (467.3, 260.1)) and one line. Its offset by
0.495 mm gives 7 vertices, with two join arcs of r = 0.495 (bulge −0.77
and −0.99). The arc-domain area of the output is −2.62 mm².

cavalier_contours 0.7.0,
`src/polyline/internal/pline_offset.rs` lines 720-738
(`slices_from_raw_offset`): when the raw offset of a closed loop has no
self-intersection, cavalier tests only vertex 0 with
`point_valid_for_offset` and then keeps the WHOLE loop. Here vertex 0 sits
on a join arc at exactly distance d from the input, so it passes. The rest
of the loop is inverted. The loop comes back with the opposite
orientation.

`RingGroup::offset` (`polygon.rs` 1402-1499) takes the output as a
boundary. With no holes it calls `boundary.parallel_offset`. With holes it
takes `ccw_plines` as boundaries and `cw_plines` as holes from
`Shape::parallel_offset`. Each output then passes `tidy_offset_ring`
(784-801), which checks only `remove_redundant` and a vertex count of 3 or
more. No step checks the orientation or the area against the input. A
positive cavalier offset goes to the LEFT of the tangent, so it shrinks a
CCW loop and grows a CW loop. From that ring on, the loop grows.

Evidence that this is the cause, not the step sequence alone:

- A chord-only offset (the same ring-9 polygons, flattened) collapses
  correctly.
- A constant-step cascade at 0.40, 0.495, 0.50 and the flat stepover never
  inverts a ring. A constant-step sweep 0.25-0.65 mm on the real f and g
  regions gave 0 hits.
- Random search: a triangle in a hole (567 runs) and a star (4270 runs)
  gave 0 hits. The defect needs a specific arc pocket and a specific step.
- A replay of the recorded steps on the real g region fires at ring 8 with
  exact, 0.1 mm rounded and shifted coordinates, but only with the steps at
  full precision. The f replay fires at ring 9 also with 4-digit steps.

## 5. The panics (territory case)

All 29497 panics are `cavalier_contours-0.7.0/src/polyline/pline.rs:139`,
"index out of bounds: the len is 0 but the index is 1", inside
`remove_redundant` (`traits.rs` 549 on). The site that catches them is
`remove_redundant_contained` (`polygon.rs` 742-764), called from
`tidy_offset_ring`. Each warning has the text "panicked tidying a ring;
treating it as a ring that collapsed to a point". The input vertex counts
are 3 (10185), 4 (6030), 5 (3832), 6 (2484), and fall to one ring each at
152 and 169.

`remove_redundant` on a loop whose vertices all coincide skips every
repeated start vertex and then reads an empty result. The loop has
collapsed to a point. `tidy_offset_ring` counts it as collapsed and
reports `OffsetFailure::LibraryFailure`. That is the correct answer for a
point loop, so the panics are noise. They do not stall the cascade. The f
run had 0 panics and stalls all the same.

Open point (not measured): what the territory op 45 does after the
panics. The log is silent for the 265 s to the timeout. The first proof
run (STAGE1.md §4) logged "Generating scallop rings max_rings=352" and ran
29 min. The split run `T_sea_R2__R1split_ov1` reached the ring cap with
69276 mm² (STAGE1.md §4). That is the same signature as f and g, so the
inversion is the likely cause. A grown CW loop over the whole board makes
each ring slow. The probe was not run on op 45: op 45 is not a tier
region, and `planned_tier_boundary_polys` does not give its region.

## 6. The red sentry

`crates/rs_cam_core/tests/a_scallop_cascade_ends_within_its_ring_cap_g_ringcap.rs`

- `REGION_TENTHS`: g region 19, 204 vertices in 0.1 mm units, written by a
  script from the probe output `rows_region19.json` (not typed). Shifted
  by `SHIFT_MM = [232.0, 76.0]`. `SHIPPED_STEPS_MM`: the 9 steps that the
  shipped cascade gave, from the same output, at full precision.
- `an_inward_offset_cascade_never_inverts_a_ring_and_ends_within_its_cap`
  (runs, RED today): checks the region is CCW (non-vacuity), offsets by
  the 9 steps and then by the last step up to the cap of
  `ceil(extent / min_step × 0.5) + 10` (the production formula). Each
  ring: every polygon is CCW and the total area strictly falls. Red line:
  "ring 8 (step 0.31890354207887184 mm): group 1 of 2 is CW
  (-0.08196235605085889 mm²). An inward offset of a CCW loop gave an
  inverted loop, and the next offset grows it" (line 347).
- `the_same_region_at_a_constant_step_ends_within_its_cap` (control,
  green): the same region at `stepover_from_scallop_flat(0.5, 0.05)`.
  0.5 mm is the cusp radius and 0.05 mm the scallop height that the probe
  read from g op 50 (`scallop_height = 0.05` in the project).
- `probe_the_ring_cascade_of_a_planned_tier_region`
  (`#[ignore = "evidence: ..."]`): the probe of sections 2-4. Env:
  `RS_CAM_RINGCAP_PROJECT`, `RS_CAM_RINGCAP_TOOLPATH`,
  `RS_CAM_RINGCAP_OUT`, `RS_CAM_RINGCAP_REGION` (optional). It writes
  `summary.json` and `rows_region<r>.json`.

The sentry does not reproduce the bug through injection: it IS the
unfixed defect. The cascade in it calls `OffsetRingSet::offset`, the
production owner, not a copy.

Lead decisions:

- `tests/CLAUDE.md` says "A known red is an inverted assertion that runs
  and fails when the fix lands". This sentry is a plain red test. Either
  land it with the fix, or invert the assertion (assert the inversion
  happens) if it must land first.
- The sentry sits at the `OffsetRingSet` owner, not at the session door.
  A session-door test needs a mesh that gives this region; that is much
  larger than a 204-vertex fixture.
- The fixture depends on the exact cavalier arithmetic. A cavalier version
  change can make it pass without a fix. The orientation check in it is
  the durable part.

Test results:

- `test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- `rustfmt --edition 2024 --check`: clean.
  `clippy -p rs_cam_core --test a_scallop_cascade_ends_within_its_ring_cap_g_ringcap -- -D warnings`:
  clean.

## 7. Policy arms measured by the probe

| Arm | f region 23 | g region 19 |
|---|---|---|
| shipped | no collapse (7040 iterations to the probe limit) | no collapse (9980) |
| shipped, drop an inverted ring | collapses in 12 | collapses in 9 |
| curvature \|k\| ≤ 1/R | no collapse | collapses in 9 |
| per polygon | no collapse | no collapse |
| P10 | collapses in 11 | collapses in 8 |
| cos law + \|k\| ≤ 1/R | collapses in 14 | collapses in 16 |

P10 and the cos law only change the step sequence, so the trigger does
not occur. They are not a fix. Only the drop arm removes the cause.

Whole op, drop arm: f all 24 regions collapse (max 37 iterations, as
shipped); g all 24 collapse (max 15, as shipped). The only region whose
iteration count changes is the failing one in each op (f: 353 → 12;
g: 500 → 9).

## 8. Proposed fix (at the owner)

Owner: `polygon.rs`, `RingGroup::offset` (1402-1499) and its tidy step.

1. For an inward offset (distance > 0 on a CCW boundary), compute the
   arc-domain signed area of each output boundary (cavalier `area()`,
   bulges included). Drop an output boundary whose sign is opposite to the
   input boundary's, or whose absolute area is larger than the input's.
   For the hole arm, use the same test on `ccw_plines`. Report the drop as
   a collapse through `OffsetFailure` so it reaches
   `ToolpathStats::offset_library_failures`, as the tidy collapse does.
2. The same check in single-shot `offset_polygon_inner` and in the pocket
   cascade (`ops/pocket.rs` 272 on), which calls `OffsetRingSet::offset`.
   The pocket warning text at `ops/pocket.rs` 297-308 already names "a
   CW-wound exterior ... a positive distance GROWS a CW ring" as the usual
   cause of a pocket cascade that hits its bound. The fix at the owner
   covers both.
3. Optional: a cascade guard in `finish/scallop/ring_generation.rs`. A
   ring set whose total area grows on an inward step is a defect. Stop it
   and report it as an offset failure instead of running to the cap.

How it removes the stall: the inverted loop is the only thing that keeps
the cascade from emptying. With it dropped, the cascade ends in 12 (f) and
9 (g) rings, as measured.

Area cost: the dropped loop is the inverted offset of a loop under 1 mm²
(0.687 mm² in f, about 0.4 mm² in g). Its true inward offset is empty or a
sliver, so the loss is at most that sub-mm² cusp, the same loss as every
collapse at the end of a cascade.

What it moves (reasoning, not measured with the gates):

- Only cascades that hit the inversion change. Today each of those ends at
  the cap with `OperationError::RingLimit`. So no completed toolpath and no
  golden built from one moves.
- `a_truncated_scallop_cascade_refuses_g_ringlimit` uses a ridged
  rectangle with no holes. A rectangle has no concave-arc pocket, so its
  truncation is a real stepover narrowing. It should stay red-to-refusal
  as it is.
- Pocket and adaptive callers of `OffsetRingSet` change only when cavalier
  returns an inverted loop. The pocket sentries should be run after the
  fix.

iso_field: not needed for this class. The territory run measured iso_field
at +93 min. The cascade fix costs one signed-area per output ring. iso_field
stays the answer only for a region where the cascade truly cannot cover
(G-RINGLIMIT).

## 9. Open points

1. Territory op 45 after the panics (section 5): run it again after the
   fix. If it still does not end, probe it with a region loader for a
   boundary-selected (not tier) op.
2. The g case was not re-run with the CLI at HEAD; the probe row 499 area
   matches the reported 27788 mm².
3. An upstream report to cavalier_contours: `slices_from_raw_offset` keeps
   a loop with no self-intersection after it tests only vertex 0.
4. Heavy output (`~/.cache/rs_cam_wide/ringcap/`) is deleted. The probe can
   regenerate it.
