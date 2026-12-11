# G-DROPCUTTER3 report: the zero floor of the flat end mill, the level skip and the cell cut

Stage: the whole edit list of `GEN_DROPCUTTER3_DESIGN.md` (§3, steps 1-6).
Base: HEAD `441bf2ded`. Implementer agent; no commit.

## 1. Result

PASS (see §7 for the gate lines, §8 for wanaka).

- The benchmark is `IDENTICAL` and `job.nc` is byte-equal to
  `band/wlwin/job.nc` after each step that changes the loop or the index.
- All 8 injections go red on the case that the design names.
- The differential sentry compares every `CLPoint` field (`x`, `y`, `z`
  bits, `contacted`) with the HEAD loop.

## 2. Proof attack (before the edits)

No case breaks the proof. Findings:

1. **`is_level` by bbox is not exact.** A triangle with two equal finite z
   values and one NaN z has a bbox `min.z == max.z` (the NaN drops out of
   `min`/`max`), but a drop of the triangle can give other values. Fix:
   `is_level` tests the three vertex z values (`a.z == b.z && b.z == c.z &&
   a.z.is_finite()`) plus the normal `(0, 0, ±1)`. The design text "bbox
   min = max" is replaced.
2. **The `CellTop` NaN rule is almost empty.** `bbox.max.z` is NaN only when
   all three z values are NaN. The rule stays (it costs nothing and it
   makes a NaN top never skip).
3. **The `point_acceptance` guard comes before the level test** (advisor
   ruling). A level triangle that is `Never` or `Ill`, or that has a
   non-finite margin, is evaluated. The design form (level test first) is
   exact by P1, because a level facet value is `z0` for any accepted
   point, but it is not adopted: the guard keeps one rule for every
   floor ("a sliver, a degenerate face and a non-finite value are always
   evaluated"). For the same reason `CellCut::skips` level branch also
   needs `cell.all_within`. Cost on the product meshes (the STL files read
   with the `build_auto` formula, scratch script): level and `Never` 0,
   level and `Ill` 0 on terrain.stl, back_target_s1.stl and
   relief_sheet_s1.stl. So the guard costs no skip there.
4. **The facet overshoot bound is not derived** (open point, shared with
   G3 at HEAD). `can_raise` item 4 says that a `Within` facet value is
   `< bbox.max.z + SLACK`. A scratch search found a largest overshoot of
   4.4e-6 mm, far below `DROP_CONTACT_SLACK_MM` (1e-4). The cell cut uses
   the same bound against `threshold`, as the `Line` floor does at HEAD.
5. The `DirectlyOverridingCutter` of `tool_scale_semantics_pr2` wraps a
   ball: no effect.

## 3. Files and lines

| File | What |
|---|---|
| `crates/rs_cam_core/src/geo.rs` | `Triangle::is_level` (line 196); unit test `is_level_follows_the_vertex_z_values_and_the_normal` (line 703) |
| `crates/rs_cam_core/src/tool/mod.rs` | `ProfileFloor::Zero` (215), `at` (231), `CellCut` + `skips` (251-286), `DropEnvelope::cell_cut` (312), one `can_raise` body with the `Zero` arm and the doc P1/P2; import `crate::mesh::CellTop` |
| `crates/rs_cam_core/src/tool/flat.rs` | `FlatEndmill::profile_floor` gives `Zero` |
| `crates/rs_cam_core/src/mesh.rs` | `CellTop` (404), field `cell_tops` (464), the per-face flags and pass 4 in `build` (538, 607), `with_query_cut` (697), `walk_rect` (914, THE walk; `query_rect_into` calls it with `|_| false`), `cell_top_at` (985), `axis_cell` (994; `cell_triangles_at` reads it) |
| `crates/rs_cam_core/src/surface/dropcutter.rs` | `point_drop_cutter` (16, the design form), `seed_threshold` (95, the one seed pass; `drop_over_candidates` calls it), lib test `the_door_keeps_every_bit_with_the_zero_floor` (759) |
| `crates/rs_cam_core/tests/the_drop_floor_changes_no_bit_g_dropfloor.rs` | the new cases (§5) |
| `crates/rs_cam_core/src/tool/CLAUDE.md` | the `profile_floor` invariant (3,996 characters) |
| `crates/rs_cam_core/src/surface/CLAUDE.md` | `seed_threshold` and the cell cut (2,726 characters) |

## 4. `CellTop` memory

`size_of::<CellTop>()` = 16 (measured in a temporary test; `f64` + two
`bool`, padded to 8). Cell counts from `build_auto` on the STL files:

| Mesh | Triangles | Cell (mm) | Cells | `cell_tops` bytes |
|---|---|---|---|---|
| terrain.stl (benchmark) | 131,962 | 0.7786 | 130 × 130 = 16,900 | 270,400 |
| back_target_s1.stl (wanaka) | 631,841 | 1.4170 | 254 × 314 = 79,756 | 1,276,096 |
| relief_sheet_s1.stl (wanaka) | 650,678 | 1.1045 | 287 × 287 = 82,369 | 1,317,904 |

The build also holds one `(bool, bool)` per face during `build` (2 bytes
per face, freed at the end). `budget/` has no estimate of the index size
(design §2.3), so no budget number moves.

## 5. Skip counts from the real code

A temporary test (removed; the sentry file is back to its kept copy,
checked with `cmp`) called the public API of the real code: the seed pass
by `can_raise`, `DropEnvelope::cell_cut`, `SpatialIndex::with_query_cut`
with `CellCut::skips`, then `can_raise` per G3-pass triangle. Lattice from
bbox min + 0.37 mm; step 0.5 mm (terrain) or 2.0 mm (wanaka meshes).

| Mesh | Flat D | Points | Candidates (HEAD) | After the cell cut | G3 pass | Evaluated | Skipped, level (P2) |
|---|---|---|---|---|---|---|---|
| terrain | 2 | 40,000 | 5,204,441 | 3,534,877 | 617,147 | 453,252 | 294 |
| terrain | 6 | 40,000 | 26,849,527 | 15,843,984 | 1,645,558 | 1,373,585 | 282 |
| terrain | 18 | 40,000 | 188,163,828 | 103,049,467 | 4,795,029 | 4,136,712 | 1,009 |
| back_target | 2 | 39,738 | 2,939,899 | 1,188,077 | 747,526 | 135,545 | 607,451 |
| back_target | 6 | 39,738 | 10,541,044 | 1,755,630 | 988,777 | 155,143 | 823,559 |
| back_target | 18 | 39,738 | 63,661,867 | 6,217,742 | 2,769,630 | 439,115 | 2,300,332 |
| relief_sheet | 2 | 24,964 | 2,149,937 | 1,591,803 | 301,293 | 211,283 | 19 |
| relief_sheet | 6 | 24,964 | 9,378,588 | 5,327,151 | 659,241 | 515,024 | 55 |
| relief_sheet | 18 | 24,964 | 60,657,867 | 29,973,183 | 1,785,463 | 1,489,609 | 224 |

On back_target, 2,263,318 of 2,540,709 cell samples (0.25 mm) fall in a
cell that is all level and all `Within`. 607,212 of 631,841 triangles are
level (STL scan).

## 6. Benchmark (rivmap100, `bench.sh`, `BASE=band/wlwin`)

| Run | Result | `job.nc` | `generate_s` | Wall | `uptime` load (1 min) before / after |
|---|---|---|---|---|---|
| reference `slab/lead_01` | | | 21.56 | | |
| `flatf/step3` (floor `Zero`, seed pass) | IDENTICAL | equal | 21.57 | 0:44.86 | 4.38 / 8.15 |
| `flatf/step4` (`CellTop`, shared walk) | IDENTICAL | equal | 21.81 | 0:45.10 | 3.45 / 5.78 |
| `flatf/step5` (cell cut) | IDENTICAL | equal | 20.93 | 0:44.39 | 3.73 / 7.72 |
| `flatf/step5b` (cell cut, second run) | IDENTICAL | equal | 20.78 | 0:44.16 | 7.72 / 8.80 |

The benchmark job has one flat end mill op (Face) and few level triangles
(135 of 131,962), so the gain is small (about 3 %). Step 4 alone adds no
measurable cost beyond noise.

## 7. Gates

All gates ran through `scripts/cargo_lane.sh` with `CARGO_LANE_SLOTS=1`.

- Surface set (11 binaries: the sentry, the tool sentries, drop_cutter_off_mesh,
  perf5, ramp_reach_clamp_pr8b, folder_maps_f140, geometry_cache_g8): all ok.
  The sentry:
  `test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 22.93s`
- `every_op_keeps_its_toolpath_g_opgolden`:
  `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 5.74s`.
  The normalized log is equal to the base log `wldir/gates/opgolden.log`
  (71 lines each). This red is in the base. No golden file changed.
- Core lib (`--lib`, features heavy-tests, research, test-support):
  `test result: FAILED. 2980 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 182.32s`.
  The 8 failed tests are equal to the base red set (6 adaptive3d tests: 4 parity
  tests, p43 and p44; `column_deviations_pointwise_against_flat_model`,
  `the_envelope_meets_its_time_budget`).
- `rs_cam_mcp`: `test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.38s`
- `rs_cam_cli`: `test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.40s`,
  plus 11 small binaries, all ok.
- `rs_cam_viz --lib`: the first run hit `timeout 600` (exit 124) at test
  696/737 with no failure. The test
  `with_no_settings_the_budget_is_half_of_the_system_memory` ran over 60 s
  then. The rerun with `timeout 2400`:
  `test result: ok. 735 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 63.32s`
- Clippy (workspace, all targets, the 3 core features, `-D warnings`): exit 0,
  no warning.
- `rustfmt --edition 2024 --check`: ok on the 6 changed `.rs` files.
- `tool/CLAUDE.md` has 3,999 characters; `surface/CLAUDE.md` has 2,752.

## 8. Wanaka

One run, alone, with `target/profiling/rs_cam_cli` (built 02:47:54, after
the last source edit at 02:43:37):
`wanaka_rss.sh /home/ricky/.cache/rs_cam_simperf/wanaka_j 24G 20GiB`.
Two GUI processes ran (1.7 GB and 0.9 GB RSS), with no job. `uptime`
before: load average 2.11, 2.83, 3.64. After: 10.33, 8.31, 5.81.

- `cmp wanaka_j/summary.json wanaka_i/summary.json`: equal.
- Wall: 6:18.69 (base `wanaka_i` 7:09.80, -51.1 s, -11.9 %).
- Max RSS: 9,844,252 kB (base 9,797,740 kB, +0.5 %).

| Stage (log line) | `wanaka_i` | `wanaka_j` | Change |
|---|---|---|---|
| i1 surface heightmap `elapsed_ms` | 824 | 182 | -77.9 % |
| i1 "3D adaptive toolpath complete" at | 34.46 s | 7.28 s | -27.2 s |
| i2 surface heightmap `elapsed_ms` | 52,223 | 36,125 | **-30.8 %** |
| i2 "3D adaptive toolpath complete" at | 207.30 s | 156.46 s | -50.8 s |
| i2 adaptive after the heightmap | 111.0 s | 107.4 s | -3.2 % |

**The i2 heightmap target is not met.** The brief asks for a fall of 50 %
or more; the run gives 30.8 %. Nothing is undone. A probable cause (not
measured): the i2 heightmap surface has many faces that are not level, so
the cell cut skips fewer cells than on the terraces. The lead decides the
next step. The i1 end time also includes earlier ops, so its change is
not a pure i1 stage time.

## 9. Injections

Each injection: copy of the file to the scratchpad, the edit by a script,
one run of the whole sentry, restore with `command cp -f`, check with
`cmp` (all 8 "restored"). Second round (after the oracle fix below):

| # | Injection | Result | Failing tests (the named case in bold) |
|---|---|---|---|
| I1 | `z0 < threshold` becomes `<=` | 6 passed; 7 failed | **a_level_tie_keeps_its_witness**, a_bad_level, an_ill_sliver, a_riser, a_zero_tie, the_cut_keeps_every_bit_on_terraces, steep_ramp |
| I2 | drop `&& self.bar != 0.0` | 11 passed; 2 failed | **a_zero_tie_keeps_the_sign_of_the_first_writer**, **the_cut_keeps_every_bit_on_terraces** |
| I3 | the axis cell can be skipped | 7 passed; 6 failed | **a_level_tie_keeps_its_witness** and 5 more |
| I4 | a skipped cell sets its bits in `seen` | 6 passed; 7 failed | **a_level_tie_keeps_its_witness** and 6 more |
| I5 | `is_level` without the normal test | 12 passed; 1 failed | **a_bad_level_triangle_is_evaluated** |
| I6 | `CellTop.top` from `bbox.min.z` | 8 passed; 5 failed | **a_riser_keeps_its_top**, **the_cut_keeps_every_bit_on_terraces** and 3 more |
| I7 | `strict` without `all_within` | 12 passed; 1 failed | **an_ill_sliver_is_evaluated_above_the_threshold** |
| I8 | the `Zero` arm passes `Ill`/`Never` | 12 passed; 1 failed | **an_ill_sliver_is_evaluated_above_the_threshold** |

**Sentry fix (I4).** In the first round, I4 made the sentry red, but not on
`a_level_tie_keeps_its_witness`. Cause: the oracle read `index.query`,
which shares the thread-local dedup scratch with `point_drop_cutter`. I4
leaves bits set in that scratch, so the oracle lost the same witness and
both sides agreed. A temporary probe showed `point_drop_cutter` gives
`-inf` at the tie point under I4. Fix: the oracle now calls
`index.query_into` with a fresh `QueryScratch`. After the fix, I4 fails the
level tie case. The whole sentry is green on the fixed oracle (13 passed).

## 10. Moved pins and texts

- `the_floor_fires_through_the_production_wrapper`. Old: the first 5 bare
  cutters give `ProfileFloor::Off`. New: the flat end mill (first) gives
  `ProfileFloor::Zero`; the ball, the bull nose and the two V-bits give
  `Off`. The test also asserts that `floor_skip_share` is above 0 on the
  terraces for `td:flat(0.8)` and `td:flat(3)`. Why: G-DROPCUTTER3 gives the
  flat end mill the floor `Zero`.
- `assert_same` also compares the `x` and `y` bits (all four `CLPoint`
  fields).
- The oracle reads `query_into` with a fresh `QueryScratch` (§9).
- `tool/CLAUDE.md`: "only on the tapered ball" becomes "`Line` (tapered
  ball), `Zero` (flat; plus `CellCut`); `Off` evaluates".

## 11. Differences from the design

1. `is_level` tests the vertex z values, not the bbox (§2 item 1).
2. The `point_acceptance` guard runs before the level test, and the level
   branch of `CellCut::skips` needs `all_within` (§2 item 3).
3. `can_raise` keeps the HEAD names: the floor value of `Line` stays
   `floor`; `Zero` gives `0.0` for a non-level triangle. The `Line`
   arithmetic is the HEAD expression in the same order.
4. `cell_top_at` is a new public reader (the non-vacuity test needs it).
5. The tier-map door gets a lib unit test in `dropcutter.rs`
   (`drop_over_candidates` is `pub(crate)`), not a call from the sentry.
6. The `near_level` case of the design is inside `terraces()`: the vertex
   (7, 7) is 1e-12 mm higher, so its six triangles fail `is_level` beside
   level ones.
7. `CellCut` fields are private; only `cell_cut` makes one.

## 12. Breaks

- `MillingCutter::profile_floor` of `FlatEndmill` gives `Zero`. A `match`
  on `ProfileFloor` outside the crate must name `Zero`.
- `SpatialIndex` has one more field (private) and three more functions
  (`with_query_cut`, `cell_top_at`, private `axis_cell` / `walk_rect`).

## 13. Open points

1. The facet overshoot bound (`Within` value `< bbox.max.z + SLACK`) has
   scratch evidence (4.4e-6 mm largest) but no derivation. G3 at HEAD
   relies on the same bound.
2. The sliver case shows that an `Ill` triangle can write a value above
   its own top. `all_within` holds it off the cut; a mesh with many `Ill`
   triangles gets less cut.
3. The temporary count test built the sentry once with `--release` in the
   shared target directory (no second target directory).
4. The wanaka i2 heightmap falls by 30.8 %, not by the 50 % target (§8).
   No skip count exists for the i2 surface yet. A count of the level-face
   share and the skipped-cell share on that mesh tells the lead if a
   further cut can give more.
5. The first `rs_cam_viz --lib` run hit its 600 s timeout with no failure
   (§7). The rerun passed in 63 s. The slow test reads the system memory;
   the machine load at that time is the probable cause.
