# Fix B-1: a Profile cuts every ring of its offset

State: the tree holds the change. No commit. No golden file changed.

## What the change does

- `ops/profile.rs`: `offset_rings` is the one owner of the Profile offset. It
  gives every ring of at least 3 points. The path with no leave, the path with
  a leave and `rings_moved_out` all use it.
- A split with no leave gives the note of P35 D (`geom.profile_loop_split`).
  The text names the cause: the tool radius, the radial stock to leave, or
  the two. `TabNote::SplitLoop` in `compute/toolpath_stats.rs` owns the text.
  Example: "The loop from X.. Y.. splits into 2 rings with a tool radius of
  3.000 mm: each ring is cut, and the narrow parts of the loop between the
  rings are not cut."
- An offset with no ring and no leave stays as it was: no refusal, no note.
- Tabs needed no code change: `plan_profile_tabs` already works ring by ring.

## Where the code differs from the brief

1. **Winding rule (added).** `offset_rings` offsets a copy with the right
   winding when the exterior is not CCW or a hole is not CW. Without this
   rule the first version of the change was wrong. The opgolden arm
   `profile/each_face` got a false ring (88 to 114 moves). Its fixture face
   has a CCW hole. The offset library reads a CCW hole as a boundary, so the
   moved hole came back as a second exterior, in the material of the face.
   The old code hid this ring. The path with a leave cut it already.
   `brep_face_items` (`io/mod.rs`) and `face_boundary_as_polygon` do not set
   the winding, so a STEP face can hold a CCW hole. This comes from the code.
   I did not measure a STEP file.
2. **Rename.** `RadialLeaveSplit` is now `LoopSplit`, because the old name is
   false with no leave.

## The sentry: `tests/a_profile_cuts_every_ring_b1.rs` (7 tests)

It reads the emitted moves of a generated session.

| Run | Result |
|---|---|
| Original code (first 6 tests) | RED, 4 failed, 2 passed |
| Injection: keep only the first ring (first 6 tests) | RED, 4 failed, 2 passed |
| Injection: drop the note (first 6 tests) | RED, 2 failed, 4 passed |
| Injection: no winding rule (all 7 tests) | RED, 1 failed, 6 passed ("Outside, leave 0: one ring, left: 2, right: 1") |
| Final code | `ok. 7 passed; 0 failed` |

First failure on the original code: "two lobes: 0 rings go round the lobe
[0.0, 0.0, 35.0, 20.0]; the motion cuts [[52.236067977499786, 3.0, 67.0,
17.0]]". So the old code cut the small lobe and lost the large one.

I added test 7 (the hole of a face) after the original-code run and after the
first two injections. Those three runs do not include it.

## Checks on the final code

| Check | Result |
|---|---|
| `every_op_keeps_its_toolpath_g_opgolden` | red before and after with the same 43 changes. The two logs differ only in the thread id and the time. No profile line. |
| `a_profile_leaves_radial_stock_p35`, `an_offset_never_cuts_inside_its_corner_p6_0`, `tabs_sit_on_straight_sides_p5`, `profile_side_survives_setup_flip_g_profile_flip` | all pass |
| Extra: `the_tab_layout_is_the_cut_layout_p4_6`, `profile_on_cuts_on_the_line_p6_3`, `folder_maps_name_real_files_f140`, `property_tests` | all pass |
| Extra: `project_curve_takes_a_lateral_offset_p35f` | 6 passed, 1 failed: the known red, with the text of `reds.json` |
| Extra: `perf_golden_depth_level_geometry` | 1 passed, 1 failed: the known red. The 4 hashes equal those of `reds.json`, `profile_L1` and `profile_L8` included. |
| Extra: `layered_framework_owns_the_ladder_w3` | 5 passed, 2 failed: known reds, the same `changed:` list |
| Core `--lib`, filters `ops::profile selection tabs toolpath_stats` | `ok. 83 passed; 0 failed` |
| viz `--lib` | `ok. 778 passed; 0 failed; 2 ignored` |
| mcp crate | `ok. 43 passed; 0 failed` |
| Clippy, the command of the brief | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |

`param_sweep` compiles, but its 52 tests are all `#[ignore]`: none ran. Its
Profile kernel in `tests/common/kernels.rs` changed. I did not run the core
full gate.

## Expected values

No expected number moved. Two tests read the one ring as `rings[0]` after an
assertion that the count is 1, because the return type changed.

## Breaks

- `profile_contour` returns `Vec<Vec<P2>>`. `profile_contour_reported`
  returns `(Vec<Vec<P2>>, usize)`.
- `RadialLeaveSplit` is `LoopSplit`, with the new field `tool_radius`.
- `TabNote::SplitLoop` has the new field `tool_radius`.
- A CW exterior now offsets to the stated side. Before, Inside and Outside
  changed places on it. The importers already give CCW.

## Open points for the lead

1. **Hand tabs.** On a loop that splits, all hand tabs go on the first ring.
   With `tab_count` 0 the other rings have no tab, so a piece can come
   loose. This is the P35 D rule. It now also applies with no leave.
2. **A loop that crosses itself (bowtie), side Outside.** It gives 2 rings
   that overlap. Each ring runs into the other lobe near the crossing. The
   old code cut one ring. The split note shows, but its text does not name
   this case.
3. **A C shape with a gap narrower than the tool, side Outside.** Only the
   outer ring is cut, with no note. `polygon.rs` (`keep_valid_loops`) drops
   the inner loop. This is not in my files.
4. **Holes near a wall.** An Inside loop also splits where a hole stands too
   near the wall for the tool. All its rings are now cut, with the note.
5. **Text outside my files** that names only the radial leave:
   `diagnostics/ids.rs:415`, `diagnostics/adapters/from_generation.rs:668`,
   `FEATURE_CATALOG.md:23`.
6. The advisor tool does not exist in this session, so I made no call.
