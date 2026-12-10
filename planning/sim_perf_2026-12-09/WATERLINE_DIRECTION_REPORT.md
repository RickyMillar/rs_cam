# Waterline ring direction: report of steps S1 and S2

Date: 2026-12-11. HEAD: 39ed90291. Design: `WATERLINE_DIRECTION_DESIGN.md`.
Status: **STOPPED. Proof item P6 failed.** The agent made no bless, no golden
edit and no commit. The tree stays with the S1 and S2 edits.

## 1. Verdict

- The proof before the dressups passes on the bench. All 89 levels have the
  same undirected segment multiset. Each regular boss ring is bit-identical.
  Each regular hole ring is reversed.
- The proof after the dressups fails on one toolpath. `Finish tier 1 [R1.0]`
  has a cutting length change of 4.808e-3 relative. The limit is 1e-3. The
  bbox and the G0 count are equal.
- The brief says: on a failed item, stop. The agent stopped. It did not run
  the opgolden after S2, the gate list, or the bless list work.

## 2. What the agent built (files and line ranges, `git diff -U0`)

- `crates/rs_cam_core/src/geometry/marching_squares.rs`
  - 124-185: `ORIENTED_CASES` (`pub(crate)`), built at compile time by
    `orient_all(&MS_CASES)`. `orient_pair` tests one corner per pair with an
    integer cross product. The pair keeps its order when the corner is
    blocked and on the right, or free and on the left. Otherwise it turns.
    Result: cases 1, 2, 3, 4, 6 keep; cases 5, 7-14 turn.
  - 350-429 (tests): `each_oriented_pair_has_the_material_on_its_right`,
    `the_oriented_table_has_the_pairs_of_ms_cases`.
  - `MS_CASES` and `chain_segments` do not change.
- `crates/rs_cam_core/src/geometry/contour_extract.rs`
  - 24, 34-38: imports; the debug door env var.
  - 64-69, 75-132: `weave_contours` calls `chain_oriented`. The debug door
    `dump_weave` writes one JSON line per level when `RS_CAM_WEAVE_DUMP` is
    set (a `OnceLock`, as `dexel_stock/playback.rs` 80-104).
  - 171-235: `fiber_marching_squares` gives `Vec<OrientedSegment>`, with the
    lattice edge of each end.
  - 236-359: `LatticeEdge`, `OrientedSegment`, `chain_oriented`, `bit_equal`.
    The chainer joins segment `i` to the one segment whose `from` edge is
    the `to` edge of `i`. It finds the ring head by a walk back, then walks
    forward. It removes bit-equal consecutive points and keeps a ring with
    three or more points.
  - 571-786 (tests): helpers `fibers_of`, `signed_area`, `ring_bits`,
    `cyclic_equal`;
    `a_boss_ring_and_a_hole_ring_run_with_the_material_on_the_right`;
    `the_oriented_weave_keeps_the_segments_of_the_unoriented_weave`.
- `crates/rs_cam_core/src/ops/waterline.rs`
  - 1366-1439 (tests): `pedestal_mesh`,
    `a_ring_on_lattice_nodes_keeps_its_direction`.

## 3. Differences between the design and the code

1. The design 6.1 parity test is an integration test. It needs a `[[test]]`
   entry in `Cargo.toml`, which the brief does not give. The code has the
   lib test `the_oriented_weave_keeps_the_segments_of_the_unoriented_weave`
   in its place: 200 random 8x8 node grids (fixed LCG seed). It checks that
   the undirected multiset is equal, the ring count is equal, and each old
   ring is equal or reversed (with a rotation).
2. The debug door `RS_CAM_WEAVE_DUMP` stays in `contour_extract.rs`. The
   lead decides to keep it or to remove it before the commit.
3. A degenerate ring (one on the bench) is not equal and not reversed. See
   section 5. The design does not name this case as a stop. The
   pre-registered proof keeps degenerate rings out of P2 and P3.

## 4. Today-count (before any edit, `wldir/before/today_count.txt`)

| Dump | Levels | Regular boss cw | Regular hole cw | Degenerate |
|---|---|---|---|---|
| bench (`rivmap100`) | 89 | 943 (climb) | 1345 (conventional) | 1 boss ccw, rule (a) |
| opgolden | 132 | 132 (climb) | 0 | 0 |

Regular boss rings that are not clockwise: 0. Design E1 holds; no stop.

## 5. Proof (script `~/.cache/rs_cam_simperf/wldir/proof.py`)

Before the dressups (`proof.py weave before/weave_bench.jsonl
after/weave_bench.jsonl`, exit 0):

| Item | Result |
|---|---|
| levels matched by (z, fibers, grid) | 89 of 89, 0 unmatched |
| segments | 277114 |
| P1 undirected multiset equal | 89 of 89 |
| rings | 2289 |
| P2 regular boss kept (bit-identical) | 943 of 943 |
| P3 regular hole reversed | 1345 of 1345 |
| degenerate boss ring | 1, "split_or_joined" (no equal, reversed or rotated match; 1 after ring unmatched) |

The prediction was 1345 hole rings plus 1 degenerate ring that turn. The 1345
hole rings turn as predicted. The degenerate ring has rule (a): two
consecutive bit-equal points. The new chainer removes such a point, so the
ring no longer matches point for point. The agent did not look further at it.

After the dressups (`proof.py gcode vbit/run_01/job.nc wldir/s2/job.nc`,
exit 1), one entry per toolpath section of `job.nc`, not one per level:

| Toolpath | bbox | G0 | Cutting length mm (G1+G2+G3) | rel |
|---|---|---|---|---|
| Face 5 | equal | 872 = 872 | 14046.435549 = | 0 |
| 3D Rough ladder 8 > 2 | equal | 138 = 138 | 42735.855384 = | 0 |
| Finish tier 0 [R2.0] | equal | 26 = 26 | 26421.357088 = | 0 |
| Finish tier 1 [R1.0] | equal | 52 = 52 | 37022.862418 -> 37200.865022 | **4.808e-3 FAIL** |

The split of the tier 1 G1 length (one probe, not part of the proof):

- G1 at constant Z: 756.308 mm (2292 moves) -> 752.271 mm (2288 moves).
- G1 with a Z change: 28512.872 mm (77320) -> 28690.677 mm (77533).
- Arcs: 7753.68 mm -> 7757.92 mm.

So the extra 178 mm is in G1 moves with a Z change (+213 moves). The
summary shows `link` moves 4593 -> 4810, `cutting` 85467 -> 85459, `plunge`
820 -> 818. The likely cause: a reversed hole ring starts and ends at a
different point, so the links and entries between rings take a different
path. The ring geometry is equal (P1). The agent did not prove this cause.

The opgolden part of the proof did not run (stop). The today-count predicts
0 turned rings there.

Stock volume: `summary.json` and the `tp_*.json` files hold no volume key,
so the bench gives no stock volume number. `simulation.json` (cut trace)
differs by SHA-256, as each changed move order does.

## 6. Bench (`BASE=band/full4b bench.sh wldir/s2`, run exit 0, 1:12.11, 1144656 kB)

`bench.sh` crashed in its own compare step (TypeError in `compare_runs.py`
line 90, a `None` key). The agent ran `compare_runs.py` by hand
(`wldir/cmp_all.sh`, output in `wldir/after/cmp_*.txt`):

- `band/full4b` -> `vbit/run_01`: IDENTICAL. HEAD has no difference before
  this work.
- `vbit/run_01` -> `wldir/before/bench_head` (the debug door on, before S1):
  IDENTICAL. The door changes nothing.
- `vbit/run_01` -> `wldir/s2`: NOT IDENTICAL. Only `tp_9` (Finish tier 1)
  and the totals move. Key groups:
  - Move counts and indices (`move_count` +207, `move_start`, `move_end`,
    `moves`, `move_index`, `sample_index`): the extra link moves shift each
    later index.
  - Lengths and times (`cutting_distance_mm` +177.924,
    `rapid_distance_mm` -0.571, `runtime_s` +4.046, `total_*`,
    `air_cut_pct_*`, `average_engagement`, `pct_of_total_runtime`): the
    link length change.
  - Limit rows (`offered`, `contributing`, `placed`, `samples`, `detail`,
    `face`, `margin`, `value`, `count`): the gate population counts the
    moves, so it follows the move change.
  - Semantic trace items (`label`, `band`, `strategy`, `area_mm2`, the
    `xy_bbox` and `z_min`/`z_max` of items): item 3 changes from
    "Shallow band (raster)" to "VerySteep band (waterline)", so the item
    order or count moves (lineage `count` +2). The agent did not explain
    this group fully. It is an open point.
  - `job.nc`: first difference at line 71998 (163114 -> 163321 lines).

## 7. Injections (each restored with `command cp -f` from `wldir/mine/`)

| Injection | Result | Log |
|---|---|---|
| Before S1 (HEAD tracer) | hole test and pedestal test red | `wldir/t_red_head.log` |
| (1) case 11 pair back to `(RIGHT, TOP)` | 4 red: table test (case 11 pair (2, 3) wrong side), hole test, parity test, pedestal test (debug_assert "two weave segments start on one lattice edge") | `wldir/inj1.log` |
| (2a) successor accepts a `to` match | green, as expected: one lattice edge holds one `to` only, so the injection cannot change the result | `wldir/inj2a.log` |
| (2b) HEAD point chainer (`chain_segments`) on the oriented pairs | pedestal test red: "segment 1 [-5.0, -8.0, 5.0] -> [-4.5, -8.000000000000002, 5.0] has the material on its left" | `wldir/inj2b.log` |
| (3)-(6), `g_wlclimb` | not run: they need S4, S5 or S6 | |

## 8. Gate lines that ran

- New tests and folder tests (`--lib -- marching_squares contour_extract
  a_ring_on_lattice_nodes_keeps_its_direction`, `wldir/t_s2.log`, 0
  warnings): `test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured;
  2965 filtered out; finished in 0.04s`
- BEFORE opgolden (HEAD with the door, `wldir/before/opgolden_before.log`):
  `test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0
  filtered out; finished in 8.26s`. The 36 change lines are the same as the
  base_nets log.
- `rustfmt --edition 2024 --check`: clean on the three edited files.
- Profiling CLI build at S2: exit 0, 1m 41s.
- Not run (stop): opgolden after S2, `--lib -- waterline / unified_finish /
  steep_shallow / ramp`, core `--lib` whole, viz `--lib`, mcp, cli, clippy,
  `folder_maps_name_real_files_f140`. No folder `CLAUDE.md` changed.

## 9. Bless list

Not made: the proof failed. Known moves on the bench only: the
`vbit/run_01` reference (`summary.json`, `tp_9_Finish_tier_1__R1_0_.json`,
`job.nc`, the `simulation.json` SHA-256). The values are in section 6.

## 10. Breaks

- `fiber_marching_squares` gives `Vec<OrientedSegment>`, not point pairs
  (private function). `weave_contours` gives each ring with the material on
  the right. Its signature does not change.

## 11. Open points for the lead

1. Decide on P6. The ring geometry is equal; the link length changes by
   0.48 % on one toolpath. The tolerance of 1e-3 does not hold for a
   change of ring start and end. The agent changed no tolerance.
2. The one degenerate ring (rule (a)) that is not equal and not reversed.
3. The semantic trace item order change in `tp_9` (section 6).
4. The debug door: keep or remove.

---

# Part 2 (2026-12-11): the lead's P6a, P6b, P6c

Status: **P6a, P6b and P6c hold. STOPPED again on the first-brief rule "a
stock volume difference is a stop"** (section 2.5). The agent ran none of the
remaining gates and made no bless list. The debug door is out of production
code (section 2.7).

## 2.1 Data and method

- The move intents come from the simulation samples (`move_index`,
  `source_intent`), not from a Z rule. The sample intent is the
  `MoveIntent` that the generator and the dressups write on each `Move`
  (`toolpath.rs` 61-104).
- HEAD: `band/full4b/simulation.json`. `full4b` is IDENTICAL to
  `vbit/run_01` (compare_runs).
- S2: a second bench run through the unchanged `bench.sh`, with a hard link
  to `simulation.json` before `bench.sh` deletes it
  (`wldir/bench_keep_sim.sh`, folder `wldir/s2b`, link
  `wldir/s2b.simulation.json`). `s2b/job.nc` is cmp-equal to `s2/job.nc`.
  The simulation SHA-256 of both S2 runs is
  `29c36a8cd6c850514a67464fdb2f16779073a68fe1f53be5f8a953692e88b380`. So S2
  is deterministic.
- Move `i` of tp_9 is motion line `i` of the `Finish tier 1 [R1.0]` section
  of `job.nc`, after the `G0 Z5.000` that follows `M3`, up to the last move
  with an X word. The script asserts the count against `move_count` (91106
  before, 91313 after). 3 moves have no sample in each run; they are the
  same 3 and have length 0.
- Scripts: `wldir/sim_intents.py`, `wldir/p6a.py`, `wldir/p6a_dev.py`,
  `wldir/p6b.py`, `wldir/sim_vol_by_intent.py`. Output:
  `wldir/after/p6a.txt`, `p6a_regions.txt`, `p6a_dev.txt`, `p6b.txt`,
  `p6ab_regions.txt`, `p6c.txt`, `degenerate.txt`.

## 2.2 P6a: the ring part after the dressups (PASS, resample form)

Split of tp_9 by intent (`p6a.txt`):

| Intent | Moves before -> after | Length mm before -> after |
|---|---|---|
| finishing_cut (ring and row cuts) | 85467 -> 85459 | 31675.479343 -> 31675.469669 (-0.009674) |
| linking | 4593 -> 4810 | 4620.399257 -> 4800.491535 (+180.092278) |
| entry_plunge | 820 -> 818 | 644.681 -> 642.601 (-2.080) |
| entry_ramp | 167 -> 167 | 73.426818 = |
| entry_approach | 7 -> 7 | 8.876 = |
| rapid (G0) | 49 -> 49 | |

Per region (`p6a_regions.txt`), finishing_cut only:

- The 8 Shallow (raster) regions and the MidSteep (scallop) region: the
  undirected segment multiset is EQUAL. The length is bit-equal.
- The 5 VerySteep (waterline) regions: the multiset is NOT equal. The
  length difference per region is +0.004570, -0.006956, -0.005958,
  -0.004683 and +0.003354 mm (at most 3.0e-5 relative).

Which form, and why. The ring part is equal "in length to the noise of the
resample", not as an exact multiset. Two dressups rebuild the moves of a
ring along its travel direction:

- the segment merge (`segment_merge_tolerance = 0.3`, fixture line 675);
- the arc fit (`arc_tolerance = 0.015`, fixture line 673).
  `dressup/arcfit.rs` states: "a fitted arc bulges up to `tolerance` off the
  points it replaces".

A reversed ring with a new start gives other merge runs and other arcs
(arc count per waterline region 381->384, 183->183, 132->130, 281->278,
163->163). The emitted G-code then rounds to 0.001 mm.

The deviation check (`p6a_dev.py`): each finishing_cut move of a waterline
region becomes points 0.01 mm apart. The largest distance from a point on
one side to the nearest point on the other side, in both directions:

| Waterline region (area mm2) | max after->before mm | max before->after mm |
|---|---|---|
| 185.594 | 0.0259 | 0.0259 |
| 101.969 | 0.0244 | 0.0244 |
| 80.156 | 0.0196 | 0.0196 |
| 159.188 | 0.0259 | 0.0259 |
| 91.906 | 0.0260 | 0.0260 |

The bound is two arc fits of 0.015 mm, one on each side: 0.030 mm. Each
point is 0.01 mm or less from the next point, so the densify error is 0.005 mm
or less. Each value is below 0.030 mm. Before the dressups, the multiset is
bit-exact (part 1, section 5).

## 2.3 P6b: the links (PASS: the same links, longer)

The log line of tp_9 (`stdout.log`, `generate_toolpath{index=5}`) is
identical before and after:

`unified_finish: intra-region stay-down linking fragments=1348 surface_links=1331 retract_links=3 too_far=3 off_surface=0 outside_boundary=0 slower_than_retract=0 ceiling_above_safe_z=0 link_rate=0.9977511244377811`

(tp_8 is also identical: `fragments=117 surface_links=107 retract_links=7 too_far=7`.)

Link runs (maximal runs of consecutive `linking` moves, `p6b.txt`):

| Band | Link runs | Run ends unchanged (unordered pair) | Link moves | Link length mm |
|---|---|---|---|---|
| VerySteep (5 waterline regions) | 200 -> 200 | 30 of 200 | 880 -> 1124 | 906.307 -> 1078.887 |
| Shallow (8 raster regions) | 102 -> 102 | 99 of 102 | 369 -> 342 | 382.751 -> 390.263 |
| MidSteep (scallop) | 1002 -> 1002 | 1002 of 1002 | 3344 -> 3344 | 3331.341 = |
| All | 1304 -> 1304 | | 4593 -> 4810 | 4620.399 -> 4800.492 |

The cause of the +217 link moves:

- The count of links is the same (1304 runs; 1348 fragments, 1331 surface
  links and 3 retract links in the log line). No fragment and no link is
  added.
- In the waterline regions, 170 of 200 link runs now join other ends. A
  reversed ring or fragment ends where it started before, so the stay-down
  link from its end to the next start covers another distance. 116 runs
  are longer, 73 shorter, 11 equal.
- A surface link is chord-refined against the drop-cutter surface
  (G-TIERBURIAL, `finish/CLAUDE.md`), so a longer link has more moves. This
  gives +244 moves in the waterline regions.
- In the raster regions, 3 runs change: the first run of the three raster
  regions that follow a waterline region whose end point moved (-27 moves
  in sum, +7.512 mm).
- The G0 count is 49 = 49 moves of tp_9 (52 = 52 G0 lines in the section,
  with the tool change), so no link becomes a retract.

Verdict on the new linking: **worse by total link length** (+180.092 mm,
+3.9 %; in the waterline bands +172.580 mm, +19.0 %). **Equal by retract
count** (3 = 3 retract links, 49 = 49 G0 moves). The link rule does not
look at the ring direction; S2 does not change the link rule.

## 2.4 P6c: the semantic item (PASS: the order only)

Both runs have 787 items: 1 operation, 14 regions, 1 boundary clip, 771
rings. The (kind, label) multiset of the non-region items is equal.

| Pos. | Before: label, area mm2, moves | After: label, area mm2, moves |
|---|---|---|
| 0 | VerySteep (waterline) 185.594, 0..1042 | VerySteep (waterline) 185.594, 0..1139 |
| 1 | Shallow (raster) 168.563, 1043..2562 | VerySteep (waterline) 101.969, 1140..1770 |
| 2 | VerySteep (waterline) 101.969, 2563..3168 | Shallow (raster) 168.563, 1771..3283 |
| 3 | Shallow (raster) 115.344, 3169..4262 | Shallow (raster) 115.344, 3284..4363 |
| 4 | VerySteep (waterline) 80.156, 4263..4684 | VerySteep (waterline) 80.156, 4364..4831 |
| 5 | MidSteep (scallop) 6745.406, 4685..82583 | MidSteep (scallop) 6745.406, 4832..82730 |
| 6 | Shallow (raster) 139.250, 82584..83794 | Shallow (raster) 139.250, 82731..83941 |
| 7 | VerySteep (waterline) 159.188, 83795..84689 | VerySteep (waterline) 159.188, 83942..84824 |
| 8 | VerySteep (waterline) 91.906, 84690..85134 | VerySteep (waterline) 91.906, 84825..85347 |
| 9-13 | Shallow (raster) 124.094, 372.969, 55.656, 0.844, 100.656 | the same, moves +207 |

- Each region keeps its band, strategy and area. No band class changes.
- Regions 1 and 2 swap places in the route. Region 0 now ends at
  (48.365, 75.500) and before ended at (47.046, 69.500). The route picks the
  next region from that end point, so the order of the next two regions
  changes. The `region_id` follows the route position.
- One `z_max` changes: the waterline region 91.906 has `z_max` 10.2192 ->
  10.4902. This is the Z of its first move: the link landing from the
  region before, whose end moved. It is not a band change.
- The full lists are in `wldir/after/p6c.txt`.

## 2.5 The stock volume (STOP)

`simulation.json` holds `total_removed_volume_est_mm3`, the sum of the
per-sample removed volume estimate:

| | HEAD | S2 | Difference |
|---|---|---|---|
| total (all toolpaths) | 88323.07319489593 | 88323.04777655701 | -0.025418 mm3 (-2.9e-7) |
| tp 7, 1, 8 | 24244.020000, 50896.930974, 12112.055606 | equal | 0 |
| tp 9 | 1070.0666140079 | 1070.0411956692 | -0.025418 mm3 (-2.4e-5) |

Split of tp 9 by intent (`wldir/after/vol_head.json`, `vol_s2.json`):

| Intent | HEAD mm3 | S2 mm3 | Difference |
|---|---|---|---|
| finishing_cut | 1040.822170 | 1039.991442 | -0.830727 |
| entry_plunge | 28.975925 | 29.774682 | +0.798757 |
| linking | 0.252427 | 0.258980 | +0.006552 |
| entry_ramp | 0.016092 | 0.016092 | 0 |

Most of the volume moves between the plunges and the ring cuts. A plunge
at a new ring start takes material that the ring took before. The net
change is -0.025 mm3. The ring path moves by up to 0.026 mm (2.2), so a
small change in the swept volume is to be expected. The tp_9 json keys
`untouched_material_mm2`, `truncated_core_mm2`, `reached_uncut_estimate_mm2`
and `unmachined_band_area_mm2` are not in the compare_runs difference list,
so they are equal.

The first brief says "a stock volume difference is a stop". The agent
stopped. The lead decides if a removed-volume estimate of -2.4e-5 on tp 9
counts as a stock volume difference.

## 2.6 The degenerate ring (same polyline, now climb)

`wldir/after/degenerate.txt`: bench level 0 (z = 0.5), the outer ring
around the stock (rule (a)).

- HEAD: 144 raw points, signed area +11222.944 (counter-clockwise, the
  material on the left: conventional). The points (0, -3) and (-3, 0) each
  repeat once.
- S2: 142 points, signed area -11222.944 (clockwise, the material on the
  right: climb).
- The S2 ring is equal to the reversed HEAD ring with the 2 repeats removed,
  with a rotation (check: True). So the cut path is the same polyline. The
  ring changes from conventional to climb, as the design asks. Part 1 called
  it "split_or_joined" because `proof.py` compared the raw ring, with the
  repeats.

## 2.7 The debug door

The door is out of production code. `contour_extract.rs` has no
`RS_CAM_WEAVE_DUMP`, no `OnceLock` and no file write. The door is kept
outside the repository as a patch against the S2 file:
`~/.cache/rs_cam_simperf/wldir/weave_dump_door.patch`. The file with the
door is also kept: `wldir/mine/contour_extract.rs.with_door`.

To run the proof again:

1. Apply the patch (`patch -p0` from the repository root).
2. Build the profiling CLI (`gates.sh` lines 9-12).
3. Run `RS_CAM_WEAVE_DUMP=<file> BASE=.. bench.sh <dir>`.
4. Run `proof.py weave` and `today_count.py` on the dump.
5. Remove the patch.

A test door cannot give this data: the bench runs the release CLI, not a
test build. After the removal, the S1/S2 tests run green with 0 warnings:
`test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 2965 filtered
out; finished in 0.03s` (`wldir/t_s2_nodoor.log`).

## 2.8 The bench.sh compare crash

Error text: `TypeError: '<' not supported between instances of 'NoneType'
and 'str'`, at `compare_runs.py` line 90 (`for key in sorted(self.per_key)`),
called from line 329.

Cause: the two `simulation.json` files have different shapes, because tp 9
has more samples. At the first token where the shapes differ,
`stream_compare` (lines 177-185) calls `stats.other(None, ..)`, so `per_key`
gets the key `None` next to the string keys. `sorted` cannot order `None`
against `str`. The crash happens only when both runs keep `simulation.json`
and the shapes differ. A later hand run sees no `simulation.json` in the
candidate (bench.sh deletes it), so it uses the SHA-256 file and does not
crash. The agent did not edit `bench.sh` or `compare_runs.py`.

## 2.9 Not run (stop)

The opgolden run after S2, `--lib -- waterline / unified_finish /
steep_shallow / ramp`, core `--lib` whole, viz `--lib`, mcp, cli, clippy,
`folder_maps_name_real_files_f140`, and the bless list.

## 2.10 Files

- Changed in the repository: `crates/rs_cam_core/src/geometry/contour_extract.rs`
  (the door removed; S2 stays), `marching_squares.rs`, `ops/waterline.rs`
  (no change in part 2), this report.
- New outside the repository: `wldir/bench_keep_sim.sh`, `sim_intents.py`,
  `sim_vol_by_intent.py`, `p6a.py`, `p6a_dev.py`, `p6b.py`,
  `weave_dump_door.patch`, `s2b/`, `s2b.simulation.json` (1.1 GB; delete
  it when it is no longer needed), `after/*`.

# Part 3 (2026-12-11): the stage finish

## 3.1 Lead ruling on the stock volume (accepted, not a stop)

The lead accepts the stock volume difference of section 2.5. The stop rule
is for a stock change with no toolpath cause. Here the toolpath itself moves
by operator ruling: the ring direction changes, the dressups rebuild the
ring along the travel direction within the 0.030 mm bound, and the plunges
sit at the new ring starts. The simulation of a different toolpath gives a
different stock. The evidence:

- tp 9 removed volume: -0.025418 mm3 of 1070.07 mm3 (2.4e-5 relative);
- the shift by intent: entry_plunge +0.799 mm3, finishing_cut -0.831 mm3;
- the untouched and the unmachined areas are equal;
- the other three toolpaths are equal.

## 3.2 The linking: why the new links are 180.09 mm longer [C]

The tp_9 waterline is the VerySteep band of `unified_finish`, not the
`waterline` op. Its relink is the intra-region stay-down link:

- `finish/unified_finish.rs:2183` calls `relink_fragments` (no kinds), with
  `reorder: true` (`unified_finish.rs:2156`). `relink_fragments` passes
  `None` as `fragment_kinds` (`finish/surface_link.rs:1208-1217`).
- `kind_of` gives `FragmentKind::OpenRun` when the kinds are `None`
  (`surface_link.rs:1396-1398`, default at 783-789).
- The picker seeds each fragment by `entry_of`, its first point
  (`surface_link.rs:1372`, 1428-1441). It adds the seed points of
  `loop_seed_points` only for a `ClosedLoop` (1436-1440).
- The walk takes the fragment whose entry is nearest to the previous exit.
  The linker never reverses a fragment: "It is forward-only: a fragment is
  never reversed, so cut direction, and with it climb/conventional, is
  preserved" (`surface_link.rs:850-853`). So the entry of an open run is its
  first point and nothing else (`surface_link.rs:766-769`).
- The rotation of a closed ring to the point nearest the previous exit
  occurs only for `FragmentKind::ClosedLoop`
  (`surface_link.rs:1473-1476`, `rotate_closed_loop` 940-1000, nearest
  point by XY distance at 972-978). With `OpenRun` a closed ring starts at
  its emitted start (the row-major start rule) and also closes there.
- The `waterline` op itself also declares no kind
  (`compute/execute/finish_raster.rs:712-718`: "No fragment kind is
  declared yet. ... a mis-declared kind rotates the wrong fragment").

The cause of the longer links: most VerySteep fragments are not closed
rings. `cut_very_steep` passes the region polygon to the waterline
(`finish/unified_finish/band_kernels.rs:133-143`, `Some(region_set)`), so
the region boundary cuts most rings into open arcs. In the bench job the
five waterline regions hold 202 fragments: 26 closed rings and 176 open
arcs (XY gap first to last point: 26 at <= 0.002 mm, 2 at <= 0.1, 6 at
<= 0.5, 19 at <= 1, 23 at <= 2, 62 at <= 5, 64 above 5 mm; the same in HEAD
and S2; `wldir/after/link_estimate.txt`). S2 reverses the hole arcs. A
reversed open arc swaps its entry and its exit. The forward-only linker
cannot enter it at the other end, and the greedy nearest-entry walk then
picks another order (P6b: the same run ends in only 30 of 200 runs). The
link count stays at 200 and the retract count stays equal; the link length
goes from 906.307 to 1078.887 mm. The rotation of the 26 closed rings does
not change this: an open arc cannot rotate.

WATERLINE_DIRECTION_DESIGN.md, section E8 (lines 474-488), decided:

> - The waterline declares no fragment kind
>   (`compute/execute/finish_raster.rs:708-718`) and ships `hookup_mm = 0.0`
>   (OFF). Declaring `ClosedLoop` is not part of this design: it does not set
>   a direction, and an arc-fitted ring does not rotate.

Note for the lead: the reason "an arc-fitted ring does not rotate" does not
apply to the shipped call. The relink runs before the dressups
(`surface_link.rs:925-927`: "The stage runs BEFORE the dressups, so no
shipped caller can reach this"), so the ring holds only linear moves at
link time. The design also names the `waterline` op path; the bench
toolpath uses the `unified_finish` path at `unified_finish.rs:2183`.

## 3.3 Estimate: each closed ring entered at its nearest point [I]

Script `~/.cache/rs_cam_simperf/wldir/link_estimate.py`, output
`wldir/after/link_estimate.txt`. Method:

- the input is job.nc and the intents of each run (no simulation file);
- a fragment is a maximal run of `finishing_cut` moves inside one
  waterline region; it is closed when its first and last points agree to
  0.002 mm in X, Y and Z;
- the walk keeps the emitted order and the link count; a closed fragment
  after the first of its region starts at its vertex nearest (XY) to the
  counterfactual exit before it, and exits there (the rule of
  `rotate_closed_loop`);
- the link length is the straight 3D distance between the counterfactual
  ends, times the ratio actual/straight of the emitted links of the same
  run (1.256 HEAD, 1.225 S2).

| run | links | link length emitted | straight, emitted | straight, counterfactual | estimate |
|---|---|---|---|---|---|
| HEAD | 200 | 906.307 | 721.820 | 711.889 | 893.8 |
| S2 | 200 | 1078.887 | 880.385 | 870.162 | 1066.4 |

All 26 closed rings receive a link. The rotation saves about 12.5 mm in each
run [I]. It does not recover the +180 mm of S2, because 176 of the 202
fragments are open arcs. Limits of the estimate: the G-code vertices are
after the arc fit and the merge (fewer points than at link time, so the
estimate is high); the real walk reorders after a rotation; the link plan
is not run. No code change.

The file `wldir/s2b.simulation.json` is deleted (sha256
`29c36a8cd6c850514a67464fdb2f16779073a68fe1f53be5f8a953692e88b380`, also in
`wldir/s2b/simulation.json.sha256`; checked before the delete).

## 3.4 Gates (logs in `~/.cache/rs_cam_simperf/wldir/gates/`)

All cargo jobs ran through `CARGO_LANE_SLOTS=1 timeout 2400
scripts/cargo_lane.sh ... -j 4` (viz: `timeout 600`, `-j 2 -- --test-threads 2`),
one at a time. Disk: 180 GB free before, 178 GB after.

| Gate | `test result:` line | Verdict |
|---|---|---|
| opgolden | `FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 5.75s` | the same 36 change lines as HEAD; `diff` against `wldir/before/opgolden_before.log` gives only the thread id and the time: no change line beyond the 36 |
| `--lib -- marching_squares` | `ok. 13 passed; 0 failed; 0 ignored; 0 measured; 2973 filtered out` | green |
| `--lib -- waterline` | `ok. 14 passed; 0 failed; 0 ignored; 0 measured; 2972 filtered out` | green |
| `--lib -- unified_finish` | `ok. 32 passed; 0 failed; 0 ignored; 0 measured; 2954 filtered out` | green |
| `--lib -- steep_shallow` | `ok. 14 passed; 0 failed; 0 ignored; 0 measured; 2972 filtered out` | green |
| `--lib -- ramp` | `ok. 53 passed; 0 failed; 0 ignored; 0 measured; 2933 filtered out` | green |
| core `--lib` | `FAILED. 2963 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 154.89s` | the red set is equal to the 8 of `base_nets/core_lib_red_at_head.txt`: no extra red |
| 7 waterline `--test` (r3, r9, d69, w1b, w2 x2, w4) | all `ok`, 0 failed (12, 3, 3, 4, 4, 1, 4 passed) | green |
| `feeds_matrix_instrument_fm1` | `ok. 1 passed; 0 failed; 1 ignored` | green |
| `folder_maps_name_real_files_f140` | `ok. 4 passed; 0 failed; 0 ignored` | green |
| viz `--lib` | `ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 60.31s` | green |
| mcp | `ok. 40 passed; 0 failed` and `ok. 0 passed` | green |
| cli | `ok. 88 passed`, `ok. 4 passed`, `ok. 2 passed`, `ok. 2 passed`, `ok. 1 passed` | green |
| full clippy, first run | `error: manual implementation of .is_multiple_of()` at `contour_extract.rs:605` (my test LCG) | red; one fix |
| full clippy, after the fix | `Finished dev profile ... in 2m 17s`, exit 0 | green |
| S1/S2 unit tests after the fix | `ok. 21 passed; 0 failed; 0 ignored; 0 measured; 2965 filtered out` | green |
| rustfmt `--edition 2024 --check` | the 3 edited files | clean |
| folder CLAUDE.md size | `geometry/` 2937, `ops/` 3996 characters (no edit) | <= 4000 |

The clippy fix: `(state >> 33) % 2 == 0` becomes
`(state >> 33).is_multiple_of(2)` in the test
`the_oriented_weave_keeps_the_segments_of_the_unoriented_weave`. The random
grids do not change.

The waterline-family integration pins (`run_gates2.sh`):

| Test | Result | Cause |
|---|---|---|
| steep_shallow w6_4_6, pr8d; unified c8, f2; flutetop; c3 | `ok` (4, 5, 4, 5, 3, 5 passed) | green |
| unified_tier_coverage_probe, unified_topo_dump_e3, scallop_solo_vs_unified_s1 | `ok. 0 passed; ... 1 ignored` | ignored by design |
| `perf_golden_depth_level_geometry` | `FAILED. 1 passed; 1 failed` | older than this stage: the `got` lines (profile_L1 `2244082c8f811d8c`, profile_L8 `828f38c8073fa3c4`) are equal to `recovery8/01_core_full.log`; a 2D profile op, not a waterline |
| `perf_golden_sim_metrics` | `FAILED. 3 passed; 2 failed` | older than this stage: every `got` line is equal to `base23/perf_golden_sim_metrics.log` (today's HEAD baseline); its waterline fixture is a dome (a boss), and a boss ring keeps its direction |
| `unified_finish_dropped_band_finding_d1` | `FAILED. 0 passed; 3 failed` | older: `NotSet` feeds / `z_step` before any toolpath; the same panic is in `full_gate/gate.log` |
| `unified_finish_tapered_end_to_end_m21` | 5 failed | older: `NotSet` feeds before any toolpath; 7 hits of `m21.rs:291` in `full_gate/gate.log` |

No red test pins a moved waterline toolpath.

## 3.5 The bless list

**Repository files: 0 items.** The opgolden test shows no change line beyond
the 36 known lines. `perf_golden_sim_metrics` and
`perf_golden_depth_level_geometry` give the same `got` values as before
this stage. The opgolden fixtures hold only boss rings (today-count: 132
boss rings, CW), and S1 keeps the direction and the start of a boss ring.
So no golden file and no pin in the repository moves.

**Bench reference files (held by the lead, `vbit/run_01` vs `wldir/s2`):**
only `tp_9` (Finish tier 1) and the totals move. Faces 5, Rough and Tier 0
are identical.

| File | Item | Before | After | Class |
|---|---|---|---|---|
| job.nc | Finish tier 1 section, first difference at line 71998 | 163114 lines | 163321 lines | direction plus link ends (P6a, P6b) |
| simulation.json | sha256 | `37a077db...` | `29c36a8c...b380` | direction plus link ends (section 3.1) |
| tp_9 json | `move_count` | 91106 | 91313 | direction plus link ends (link moves +217, plunge -2, cut -8) |
| tp_9 json | `cutting_distance_mm` | 36987.969 | 37165.893 | direction plus link ends (rings -0.010 mm, links +180.09 mm) |
| tp_9 json | `rapid_distance_mm` | 693.900 | 693.329 | direction plus link ends (G0 count 52 = 52) |
| tp_9 json | `semantic_trace` items 3 and 4 (label, band, strategy, area, bbox) | Shallow 168.563 / VerySteep 101.969 | swapped | direction plus link ends: order only (P6c, no band class change) |
| tp_9 json | `semantic_trace` `z_max`/`z_min`/bbox of 3 items | e.g. 10.2192 | 10.4902 | direction plus link ends: the landing Z of the first move (P6c) |
| tp_9 json | `move_start`/`move_end` (784 + 788 rows), `debug_trace` spans | | shifted by up to 792 | direction plus link ends: index shift by the extra link moves |
| summary.json | `emitted_feeds` cutting/link/plunge moves (x2) | 85467 / 4593 / 820 | 85459 / 4810 / 818 | direction plus link ends |
| summary.json | `total_cutting_distance_mm`, `total_rapid_distance_mm` | | +177.924, -0.571 | direction plus link ends |
| summary.json | `runtime_s`, `total_runtime_s`, air-cut %, `average_engagement` | | +4.046 s, +0.02 %, -5.8e-5 | direction plus link ends (longer links) |
| summary.json | tp_9 `limit_rows` populations (`offered`, `contributing`, `samples`, `sample_index`) of 16 rows | e.g. offered 239268 | 240007 | direction plus link ends: more samples on longer links |
| summary.json | `tool_deflection` body value | 0.009066 mm (4.5 %) | 0.009178 mm (4.6 %) | direction plus link ends: a derived value of the moved cut; verdict `within` unchanged |
| summary.json | `rubbing_floor` body value | 0.025368 (101 %) | 0.025396 (102 %) | direction plus link ends: a derived value; verdict `within` unchanged |
| summary.json | tp_9 `lineage` entry count, placed, peak index | 820 / 30418 / 14372 | 818 / 30474 / 14519 | direction plus link ends |

By class: direction only 0; direction plus link ends 15 rows (all bench
reference items); anything else 0. So there is no stop. Note for the lead:
two derived limit values (deflection, rubbing) move with no verdict change.
I put them in the class "direction plus link ends" because the tool, the
feeds and the stock are equal and only the toolpath moves. The lead decides
if a derived limit value needs its own class.

## 3.6 Files at the end of the stage

Changed (code): `crates/rs_cam_core/src/geometry/marching_squares.rs`,
`crates/rs_cam_core/src/geometry/contour_extract.rs` (also the clippy fix
in its test), `crates/rs_cam_core/src/ops/waterline.rs` (tests only).
Changed (report): this file. No bless. No S4 to S6. No commit.
