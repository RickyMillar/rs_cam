# G-RINGCAP: the inverted-offset-ring fix (2026-12-20)

Brief: fix the defect of `ringcap_diagnosis_2026-12-20.md`. One owner in
`polygon.rs` checks every closed offset. No commit. No advisor tool was
available in this session, so the advisor call did not occur.

## 1. What I built

- `OffsetInput::keep_valid_loops` (`crates/rs_cam_core/src/polygon.rs`) is
  THE check. It reads the signed area of the input exterior and its largest
  hole, and the sign of the distance:
  - A positive distance offsets to the left of travel. The left of a loop
    with a positive signed area is its inside. So a loop shrinks when
    sign(distance) = sign(signed area). A hole has the opposite sign, so the
    inward sense of a hole is reversed (doc lines on the function).
  - Exterior shrinks: an output with the exterior sign must be no larger
    than the input exterior; an output with the opposite sign is valid only
    when the input has a hole (else it is an inverted exterior).
  - Exterior grows: an output with the opposite sign must be no larger than
    the largest input hole, and the input must have a hole.
  - Area tolerance: `PLINE_POS_EQUAL_EPS` (1e-5 mm, `polygon.rs`) x the path
    length of the compared input loop. Cavalier takes two positions within
    that distance as one; a move of each vertex by that distance changes
    the area by at most that product.
- `close_small_gap` (new). Cavalier gives an OPEN polyline for a closed
  input when its stitch does not come back to the start (gap over its
  `slice_join_eps`, 1e-4). A gap <= `FlattenPolicy::UNTOLERANCED_MM`
  (0.010 mm) closes with one chord: the door already accepts a chord
  deviation of that size on each arc join. A larger gap is a broken loop and
  is dropped.
- `pair_offset_holes` (new) is THE hole pairing of both closed doors. A hole
  that no boundary contains is dropped and reported
  (`ORPHAN_OFFSET_HOLE`). The cavalier output-sort fallback "attach to the
  first polygon" is removed from both copies, with no shim.
- Each dropped loop reports as a collapse: `OffsetFailure::LibraryFailure`
  with `INVERTED_OFFSET_LOOP` or `ORPHAN_OFFSET_HOLE`, plus a
  `tracing::warn!`. That is the channel of the tidy collapse; it reaches
  `ToolpathStats::offset_library_failures`, pocket `report.offset_failures`
  and the `geom.offset_library_failure` finding.
- `flatten_for_containment` is deleted (the pairing takes a
  `FlattenPolicy`).

### The doors (`rg parallel_offset` in `crates/`)

Cavalier closed `parallel_offset` is called only in `polygon.rs`:

| Door | Call sites | Check |
|---|---|---|
| `offset_polygon_inner` (behind `offset_polygon`, `offset_one`, `offset_polygon_reported`) | no-hole branch, `Shape` branch | `keep_valid_loops` on boundaries and holes, then `pair_offset_holes` |
| `RingGroup::offset` (behind `OffsetRingSet::offset`, `offset_per_group`: pocket, scallop, adaptive cascades) | no-hole branch, `Shape` branch | the same |
| `offset_open_path_reported` | open path | not a closed loop: out of scope |

Callers of the two closed doors (`rg -c "offset_polygon|OffsetRingSet|RingGroup"`
by file): adaptive3d (centre_clip 1, clearing 8, level_contour 4,
outer_band 2, path 1, rest_regions 1); adaptive (geodesic/plan 1, mod 17,
path 9, search 2); compute (execute/standing_material 2, obstacle 1,
open_sides 2); finish/scallop/ring_generation 3; geometry (boundary 4,
region_set 1); ops (chamfer 1, inlay 2, pocket 2, profile 3,
project_curve 1, trace_path 1, zigzag 2). Unified finish reaches the door
through scallop `ring_generation` (`RingLimitSource::UnifiedMidSteep`).
Pencil and V-carve reach it only through `geometry/boundary.rs`.

## 2. Where the code differs from the design

- The design named inverted rings only. The g case (sentry region, ring 8)
  is an OPEN loop (gap 0.496 mm), and `area()` of an open polyline is 0, so
  an orientation check alone did not catch it. Dropping every open loop lost
  coverage: pocket r = 0.65, s = 0.30 went from 8 rings to 3, because a
  195-vertex piece with a gap of 0.0002 mm was dropped. Hence the
  `close_small_gap` rule (section 1).
- `offset_polygon_inner` now returns `(Vec<Polygon2>, Option<OffsetFailure>)`
  inside its `Result` (break, crate-internal).
- Scallop `ring_generation.rs:751` (`offset_per_group`) does not forward the
  failure channel. The drop warns, but the scallop op gets no finding.
  Not changed (not in the brief); open point.

## 3. The pocket safety finding (HEAD)

Witness search: pocket cascade over the replayed region, tool radius r
0.05..1.5 step 0.05, stepover s 0.2..0.7 step 0.001: 61 hit pairs. HEAD was
emulated by a temporary switch in the owner (keep invalid loops, keep open
loops, attach orphans); it is removed. Intrusion = the largest distance of
the tool edge outside the region wall.

| r mm | s mm | HEAD rings | HEAD CW rings | HEAD intrusion mm | after: CW, intrusion |
|---|---|---|---|---|---|
| 0.05 | 0.237 | 94 | 84 | 17.29 | 0, 0.000 |
| 0.10 | 0.213 | 104 | 93 | 17.28 | 0, 0.000 |
| 0.10 | 0.309 | 72 | 65 | 17.55 | 0, 0.000 |
| 0.15 | 0.323 | 69 | 62 | 17.57 | 0, 0.000 |
| 0.40 | 0.207 | 107 | 196 | 18.36 | 0, 0.000 |
| 0.40 | 0.510 | 45 | 40 | 15.68 | 0, 0.000 |
| 0.70 | 0.235 | 94 | 87 | 18.61 | 0, 0.000 |
| 0.80 | 0.209 | 106 | 99 | 18.78 | 0, 0.000 |
| 1.05 | 0.259 | 86 | 81 | 19.46 | 0, 0.000 |
| 1.15 | 0.216 | 102 | 96 | 19.24 | 0, 0.000 |
| 1.45 | 0.240 | 92 | 171 | 18.57 | 0, 0.000 |
| 1.45 | 0.320 | 70 | 131 | 18.89 | 0, 0.000 |
| 1.45 | 0.480 | 8 | 0 | 1.77 (open loop, gap 0.5 mm) | 0, 0.000 (2 rings) |

At HEAD a pocket on this region shape cuts up to 19.5 mm OUTSIDE its
walls. No golden arm and no op of the wide job met it (section 6). Uncut
area (cell 0.05 mm) of r 0.40 s 0.207, r 0.65 s 0.30, r 1.45 s 0.24 / 0.32 /
0.48: 0 at HEAD and after. r 0.05 s 0.237 gives 44.2 -> 75.5 mm², but there
s > 2r, so that pass leaves stock by its own stepover; the number has no
meaning.

## 4. Sentries and injections

| Test | Before (HEAD or HEAD emulation) | After |
|---|---|---|
| `a_scallop_cascade_ends_within_its_ring_cap_g_ringcap` (claim unchanged) | FAILED at ring 8 (CW, -0.08196 mm²) | `test result: ok. 2 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.01s` |
| `a_pocket_cascade_never_emits_an_inverted_ring_g_ringcap` (new) | `test result: FAILED. 0 passed; 1 failed; 2 ignored` (196 CW rings of 107 steps) | `test result: ok. 1 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.62s` |
| `--lib g_ringcap` (8 unit tests, new, `polygon.rs`) | - | `test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 3041 filtered out; finished in 0.00s` |
| `the_real_tier_region_generates_through_the_session_door` (new, `#[ignore = "evidence: .."]`, release) | HEAD emulation: `test result: FAILED. 0 passed; 1 failed` "The scallop ring cascade reached its ring limit (352 rings) before it covered region 24 of 24; 85731 mm² ..." | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 35.18s` |

The session-door test loads the real f project (a copy with op 50 on fresh
stock and max depth off, as the diagnosis did: the door runs no simulation)
and calls `ProjectSession::generate_toolpath`. A fixture replay of f region
23 was not added: the region needs the surface of the operator mesh, and a
test that runs reads no `planning/` or `/home/` path (F155).

Injections on the clean `polygon.rs` (each restored with `command cp -f`
and checked with `cmp`):

| Injection | Result |
|---|---|
| a. `keep_valid_loops` returns its input | scallop sentry `FAILED. 1 passed; 1 failed` (ring CW, line 122); pocket sentry `FAILED. 0 passed; 1 failed` (line 105) |
| b. the fallback attach is back in `pair_offset_holes` | `--lib g_ringcap` `FAILED. 7 passed; 1 failed`: `an_orphan_hole_is_dropped_and_reported_never_attached` |
| c. `close_small_gap` drops every open loop | `--lib g_ringcap` `FAILED. 7 passed; 1 failed`: `an_open_loop_closes_on_a_small_gap_and_goes_on_a_large_one` |

`clippy::type_complexity` in the scallop sentry: clippy (`-p rs_cam_core
--lib --test` both sentries, `-D warnings`) gives no error on the file as it
stands. The alias `PolyPoints` (line 171) holds the one complex type; the
region constant moved to `tests/common/ringcap_region.rs`. No new alias was
necessary.

## 5. Real cases

Binary: `rs_cam_cli_ringfix_instr` (the fix plus a temporary event log that
an env variable turns on; with the env unset, the logic is the final logic)
for the runs; `rs_cam_cli_ringfix` (the final source) is built and copied.
Before: `rs_cam_cli_stage5` (HEAD 4847c8511).

| Case | stage5 | fix |
|---|---|---|
| `f_r2_r15_r1` (keep-through 20) | incomplete: op 50 ring limit (352 rings, 85731 mm²) | ok, variant wall 91.8 s; op 50 174972 moves, 54.8 min |
| `g_r15_r1_r05` (keep-through 20, base = the variant, 0.1 mm cell) | incomplete: op 50 ring limit (499 rings, 27788 mm²) | ok, variant wall 213.5 s; op 50 96035 moves, 42.9 min |
| territory `T_sea_R2__R1split_ovr` op 45 (copy: fresh, max depth off, `--skip 18,20,44,24`) | diagnosis: 29497 caught panics, timeout at 300 s | ends in 37 s wall, 0 panics; 452508 moves, 96.9 min |

In f and g the per-op G-code of ops 18, 20, 24, 44, 45 is byte-identical to
stage5 (the warning comment lines of the preamble excluded). Only op 50 is
new. Events of the fix (event log): f: 1 inverted loop dropped (scallop,
d = 0.495, area -2.62 mm²); g: ring 7 closed (gap 0.00054 mm), 2 broken pieces of ring 8
dropped (gap 0.496 mm), the sentry case; territory: 1 inverted dropped,
4 loops closed.

Ladder comparison (`extract.py`; the RESULTS.md rows were run with the older
binary `rs_cam_cli_head`, so a difference is not only this fix):

| variant (cell) | front min | over 0.2 mm² | over 0.5 mm² | R1-reachable over 0.2 mm² |
|---|---|---|---|---|
| f_r2_r1 (0.2), RESULTS | 263.1 | 4668 | 394 | 1021 |
| f_r15_r1 (0.2), RESULTS | 274.5 | 7054 | 508 | 1769 |
| **f_r2_r15_r1 (0.2), fix** | **235.3** | **10004.0** | **1016.9** | **4529.1** |
| g_r2_r1_r05 (0.1), RESULTS | 258.4 | 8757 | 842 | 4287 |
| **g_r15_r1_r05 (0.1), fix** | **281.4** | **8623.9** | **624.0** | **3180.6** |

Fix rows only: max over model f 2.932 mm, g 2.880 mm; gouge over 0.05 mm
0.2 mm² in both; 0 collisions, 0 rapid collisions, no generation error.

f per op (min): 18 7.6, 20 24.6, 44 120.4, 45 18.4, 50 54.8, 24 9.5.
g per op (min): 18 7.6, 20 24.6, 44 184.2, 45 12.6, 50 42.9, 24 9.5.
f_r2_r15_r1 is the fastest f row and the least clean one. The fix drops one
loop there; the uncut stock is mostly a tier-plan question (tier 1 R1.5 runs
18.4 min). Not examined (open point 2).

## 6. Impact by path

Data: the op golden (89 arms, 178 dump files) in HEAD emulation and after;
the whole wide-block job (`nz_wanaka_wide.toml`, all setups, 17 ops) with
stage5, with the fix, and in HEAD emulation; f, g and the territory case.
Fallback count = "orphan" events (a hole that no boundary contains; HEAD
attached it to the first polygon). It was 0 in every run: golden (HEAD
emulation), wide job (HEAD emulation and fix), f, g, territory, and the
pocket witness grid (its region has no hole, so it uses the no-hole branch).

| Op kind / pattern | Door | Golden arms moved; events before | Can the defect cut outside / leave stock (evidence) | Real-job effect (wide job, f, g, territory) |
|---|---|---|---|---|
| Pocket (2D ring cascade) | `RingGroup::offset` via `OffsetRingSet` | 0 moved; 0 events | YES, cuts outside: up to 19.46 mm outside the wall on the replayed shape (section 3) | wide ops 40, 46, 47, 48: G-code byte-identical, 0 events |
| Pocket-style rest / sea bay (op 49) | `RingGroup::offset` | - | the same door | G-code byte-identical. 14 broken open loops (d = 0.8, gap 0.057 to 0.059 mm, about 12 to 13 mm²) were dropped; HEAD dropped them later too (same G-code). NEW: one `geom.offset_library_failure` finding (warn_part) on op 49: to-act-on 38 -> 39 |
| Scallop / tier finish (offset branch) | `RingGroup::offset` via `offset_per_group` | 0 moved; 0 events | YES, leaves stock: the cascade grows a CW loop to the ring limit and refuses (f 85731 mm², g 27788 mm²), or stalls (territory) | f op 50 and g op 50 now generate; territory op 45 ends (37 s); wide op 45 byte-identical |
| Unified finish (claims, fresh, rest) | scallop `ring_generation` | 0 moved beyond the 43 known reds; 0 events | the same as scallop | not in the wide job |
| Adaptive 2D / 3D, face, rough (18 mm tool) | `offset_polygon_inner`, `OffsetRingSet` | 0 moved; 0 events | not measured | 55 broken open loops (d = 9, gap 5.35 mm) dropped in each run of setup 3 (and the wide job); ops 0, 1, 17, 18, 20 byte-identical |
| Profile, chamfer, inlay, zigzag, trace, project curve, drill | `offset_polygon_inner` | 0 moved; 0 events | not measured | ops 3, 11, 24, 28 byte-identical; 3 loops closed (d = -0.9) in the wide job, no path change |
| Boundary (pencil, V-carve, every op boundary) | `offset_polygon_inner` via `geometry/boundary.rs` | 0 moved; 0 events | a library failure refuses the boundary | op 15 byte-identical |

Wide job per op (stage5 = fix, every field): minutes / moves:
0 7.34/230, 1 29.92/36023, 2 18.06/14858, 40 2.30/375, 3 1.11/100,
11 28.81/57746, 28 4.38/4688, 46 1.49/547, 47 61.24/29535, 48 1.16/71,
49 12.47/4211, 15 18.46/29112, 17 1.10/84, 18 7.59/276, 20 24.59/28164,
45 202.51/785401, 24 9.54/1099. The whole `program.nc` is byte-identical
(stage5 vs fix, and stage5 vs HEAD emulation: the emulation is faithful).
The only summary difference is the op 49 finding above.

Golden: `ringfix/diff_golden.py` ->
`ALL HOLD: 43 red rows = baseline (both runs); 178 dump files over 89 arms byte-equal; 0 HEAD events`.
No arm moved, so there is nothing to bless and the dense drop check has no
moved move to examine. No golden file is changed.

## 7. Guards that exist because cascades diverged (not removed)

| Guard | Before (same runs) | After |
|---|---|---|
| scallop `max_rings` / `RingLimitReached` | fires on f op 50 and g op 50 (stage5) | does not fire on f, g, territory, wide job |
| `remove_redundant_contained` panic catch (`polygon.rs` `catch_unwind`) | territory op 45: 29497 caught panics (diagnosis) | territory: 0 panic lines in the log |
| pocket `CASCADE_WALL_CLOCK` (120 s, `ops/pocket.rs:114`) | no log line in any run | no log line in any run |
| pocket `geometric_ring_cap` (Checkpoint C / F-10) | no log line in any run | no log line in any run |

The pocket guards log through `tracing::warn!`. The CLI runs did not set
`RUST_LOG`, so "no log line" does not prove that they did not fire. Not
measured directly (open point 5).

## 8. Gates

All runs are on the final source (no instrument).

| Gate | Result |
|---|---|
| core `--lib -- polygon` | `test result: ok. 93 passed; 0 failed; 0 ignored; 0 measured; 2956 filtered out; finished in 29.42s` |
| core `--lib -- scallop` | `test result: ok. 49 passed; 0 failed; 0 ignored; 0 measured; 3000 filtered out; finished in 6.68s` |
| core `--lib -- pocket` | `test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 3021 filtered out; finished in 0.83s` |
| every `--test` from `rg -l "offset_polygon\|RingGroup\|pocket" crates/rs_cam_core/tests` (316 files; 302 are test targets, the other 14 are modules), features `heavy-tests,research,test-support` (+ `step` for the batch with the two `step` targets) | 302 binaries: 1324 passed, 37 failed, 127 ignored. Each of the 37 failed tests is in `planning/gate_baseline_2026-12-20/HEAD_096785660_core_full_gate_reds.md` under the same binary. No new red. No batch timed out. |
| op golden `every_op_keeps_its_toolpath_g_opgolden` | red as at HEAD (the 43 baseline rows; `diff_golden.py` ALL HOLD, section 6) |
| seed-ring (`g_seedring`, `g_seededge`), `island_stay_down_links_o3`, the five `g_tierburial` | 8 binaries `ok` (18 passed, 1 ignored) |
| `rs_cam_viz --lib` (alone, `-j 2`, `--test-threads 2`) | `test result: ok. 774 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 62.12s` |
| `rs_cam_mcp` | `test result: ok. 43 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.27s` |
| `rs_cam_cli` | 23 binaries `test result: ok.`, 0 failed |
| workspace clippy (root "Full lint", `-D warnings`) | exit 0, no warning (only the future-incompat note for nom / quick-xml) |
| `rustfmt --edition 2024 --check` on the 4 Rust files | ok |
| `git status --short -- crates/` | only the 4 files of this item |

Release CLI of the final source:
`/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_ringfix`.

## 9. Breaks

- `offset_polygon_inner` returns `(Vec<Polygon2>, Option<OffsetFailure>)`
  in its `Ok` (crate-internal).
- The output-sort fallback (attach an uncontained hole to the first
  polygon) is gone from both doors with no shim. An uncontained CW output is
  dropped and reported.
- `flatten_for_containment` is deleted.
- Op 49 of the wide job now carries a `geom.offset_library_failure`
  finding (to-act-on 38 -> 39). Its G-code does not change.

## 10. Open points

1. Scallop `offset_per_group` (`ring_generation.rs:751`) drops the failure
   channel: a dropped scallop ring warns but gives no finding.
2. f_r2_r15_r1 now generates but leaves more stock than the f ladders
   (R1-reachable over 0.2 mm: 4529 mm² vs 1021). Not examined.
3. The 55 broken open loops at d = 9 (18 mm tool, setup 3) and the 14 at
   d = 0.8 (op 49): cavalier breaks these offsets; HEAD discarded them
   downstream as well. Which loop they belong to is not examined.
5. The pocket guards `CASCADE_WALL_CLOCK` and `geometric_ring_cap` were
   not measured with `RUST_LOG=warn`.
4. The session-door test needs an operator project copy (op 50 fresh, max
   depth off) and the release profile; it is an evidence test, not a gate.
