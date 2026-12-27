# Stage S4 of the missing warnings: rows 16d and 6f

Base: `0d8708c94` plus the uncommitted repair of row 43. Nothing is committed. Findings only: no move, feed, rpm or
pitch changes, and no door refuses more than before.

## What the operator sees

**16d, no simulation** (`safety.non_centre_cutting_plunge`, Danger Tool). A 20 mm hole, 3 mm deep, the 18 mm tool with a
core of 8 mm and a protrusion of 1 mm:

> Bored hole: the tool does not cut at its centre, and it leaves a post under its centre in 1 bored hole(s), so it goes
> down onto wood. The deepest is 3.00 mm deep at X5.000 Y-4.000 Z-3.000 (the blades stand 1.00 mm below the centre). Use
> a centre-cutting tool or a smaller tool.

The export gives the same text after `Toolpath '<name>':`. With a fresh simulation only the measured row stands
(`safety.non_centre_cutting_descent`), as before.

**6f** (`geom.selection_note`, Danger Part), `edge2.toml`:

> Bore: 1 hole is cut in part: a part of it is outside the machining boundary. In the setup frame: X30.000 Y30.000. The
> boundary has its offset and its containment, and it leaves out each obstacle. To cut all of it, change the boundary or
> move the obstacle. The other items are cut. [Counted at generation over the drawing this operation reads.]

The G-code header line holds only the face of the id: `Selected items not cut, or cut in part` (addition 2).

**Addition 1, a steep pitch, no simulation** (the same id). A 26 mm hole, 8.5 mm deep, pitch 3:

> Bored hole: the tool does not cut at its centre, and the helix is too steep in 1 bored hole(s): it goes down 3.00 mm per
> turn where this tool permits 2.00 mm, so its centre goes onto wood. The deepest is 8.50 mm deep at X0.000 Y0.000
> Z-8.500 (the blades stand 1.00 mm below the centre). Use a pitch of 2.00 mm or less, or a centre-cutting tool

With a post also: "... it leaves a post under its centre in 1 bored hole(s), so it goes down onto wood. The helix is also too
steep in 2 bored hole(s): it goes down 3.00 mm per turn where this tool permits 0.78 mm. The deepest is ... Use a
centre-cutting tool, or a smaller tool with a lower pitch". A lower pitch does not remove a post, so this text gives no
pitch to use.

## What I built

- `CoreDescent::BoreHoles { count }` and its text (`compute/tool_config.rs`).
- `bored_holes` (`compute/execute/bore.rs`): each hole that the emitted moves cut, with the radius of the descent circle
  and the lowest Z. `bore_refusal` (`compute/feasibility.rs`) compares `r` with the core radius `c`. The post is the disc
  of radius `c - r`. It stands from the wood on that disc down to the floor of the hole (or the stock bottom).
  `guard_feasibility` (`session/compute.rs`) records it. The `CentreCut` row of the lineage counts it.
- `NoteCause::CutInPart { at }` (`selection/refusal.rs`). `boundary_loss.rs` compares the XY length of the cuts of each
  hole before and after the clip. One line for each op, with the count and the first five places.
- The arms in the matchers, the id docs, and the Bore row of `FEATURE_CATALOG.md`.

## The two additions after the review

1. **Steep pitch.** `BoredHole::pitch_mm` is the drop over the turn of the emitted cuts that go down, after each clip. It
   reads chords and arcs. The dial is only an upper limit: 9.5 mm deep at a dial of 3 gives 2.50 mm per turn. `bore_refusal`
   compares it with `CoreZone::max_helix_pitch_mm` at the radius of the descent circle, plus the tolerance
   `NON_CENTRE_CUTTING_TOL_MM` (0.02 mm). The hole also needs wood deeper than the protrusion on the path of the core.
   `CoreDescent::BoreHoles` holds `count`, `posts` and `steep` (`SteepHelix`). With more than one steep hole, the text gives
   the pitch and the limit of the hole with the lowest limit.
2. **The face of `geom.selection_note`** (`diagnostics/presentation.rs`): old "Some selected items are not cut", new
   "Selected items not cut, or cut in part". No test text and no golden text moved: no test, fixture or web source
   holds the old text. The header line of `edge2` changed. Four `gcode_hash` rows of
   `every_op_keeps_its_toolpath_g_opgolden` get a new value. Nothing is blessed.

   | Arm | Golden file | With the old face | With the new face |
   |---|---|---|---|
   | `bore/finish_pass` | `83fb69e8070ebe92` | `e445a2daa0288ea3` | `8d2ba3d917dbabda` |
   | `bore/fresh` | `5ecbe66dbaa2b2d6` | `5ba0789afef6a7a0` | `11ae3bc2fad8383b` |
   | `bore/rest` | `0dbb1610b637cf30` | `bff5ea6f1cbf7e5c` | `33917a3a81ed030f` |
   | `drill/fit_mixed` | `7267f3eb06307adf` | `bdfeddc441af27ca` | `5972a666071ddbe1` |

   The four rows were red before the new face. This test fails with 295 changes with the old face and with the new face. The
   dumps of all programs with the two faces differ in one header line of each of these four programs, and in no other line.

- **A small circle has a low limit.** For the 20 mm hole (`r` = 1 mm) the limit is 0.78 mm, from the chord bound of
  `max_helix_pitch_mm`. So this hole gets the two facts also at the default pitch of 1 mm.
- **An open pilot does not remove the steep fact.** The core path is wider than the post. The pilot test of this stage used
  a dial of 1 mm (0.88 mm per turn). It now uses 0.5 mm, because the new rule names the old value.

## Where the code differs from the design

- The design records 16d in the Bore path. That path runs before the boundary clip. The code measures in the feasibility
  stage, after each clip, so a hole that the boundary takes out does not warn.
- The code reads the standing stock on the post disc. An open pilot hole gives no warning.
- `CAD_ROUNDING_MM` (0.01 mm) is the tolerance for the post radius and for the lost length.
- The advisor call of my agent rules did not run: I have no such tool.

## Injections, on the final code

Each file is restored from a copy, and `cmp` finds no difference.

| # | Injection | Red |
|---|---|---|
| 1 | The core against the radius of the hole | `g_borepost`: 8 of 8 |
| 2 | The protrusion as 0 | `g_borepost`: 2 of 8, the shallow hole is one |
| 3 | The export gate does not read the simulation | `g_borepost`: 1 of 8, two rows for one fact |
| 4 | The re-entry descents count in the length | `g_borepart`: 3 of 4 |
| 5 | Only a hole with no cut left | `g_borepart`: 3 of 4 |
| 6 | Addition 1: the pitch against the protrusion | `g_borepost`: 3 of 14, pitch 1.8 is one |
| 7 | Addition 1: no read of the depth | `g_borepost`: 1 of 14, the shallow steep hole |

Rows 1 to 5 give the counts of the accepted code. I ran all seven again on the final code: 1 to 4 are red in `g_borepost`
(6, 3, 2 and 4 of 14), and 4 and 5 are red in `g_borepart` (3 and 3 of 4). Before the engine code of addition 1, 5 of 14
failed.

- My first form of injection 4 only put the Z length into the measure. It stayed green. The re-entries have an entry
  intent, and the measure reads cutting intents only, so two guards hold this rule. The red form removes both.
- After the injections I changed two lines of the `g_borepost` test for clippy (`to_string`, `as_ref`). The engine code
  did not change. The sentries are green after it.
- Before the engine code: `g_borepost` 0 of 8 passed, `g_borepart` 1 of 4 passed. Two expectations of my new tests were
  wrong at first, and I corrected them: a hole that I placed on the edge in place of outside, and a job with no hole left,
  which refuses with `GeneratedEmpty` as before.

## Independent replay of the post

A script outside the repository reads the emitted G-code and cuts with an annulus from 4 to 9 mm (cell 0.05 mm).

| Program | Post height | Post diameter | `2(c - r)` |
|---|---|---|---|
| 20 mm hole, pitch 1 | 3.00 mm | 5.99 mm | 6.00 mm |
| 20 mm hole, pitch 3 | 3.00 mm | 5.99 mm | 6.00 mm |
| 26 mm hole (`r = c`), pitch 1 | 0.00 mm | 0.00 mm | 0.00 mm |

The replay lets the core pass through wood, so the height is that of wood that no blade cuts.

## Programs

- Gate programs against `g_ws2`: 21 of 21 are equal byte for byte, `rivmap100_live_0925` included.
- **The 22nd program, `base.nc`, did not run.** Its project loads Wanaka models, and the brief says not to open those.
- `b20` jobs, `cli_ws2` against the new CLI: the moves of `bore20_1`, `bore20_3`, `bore26_1`, `edge` and `edge2` are equal.
  One new comment line: `edge2` gets `geom.selection_note`.
- After the additions (`cli_s4b`, programs in `g_s4b`): 21 of 21 equal to `g_ws2` again. The five `b20` jobs are equal to
  those of `cli_s4`, but the header line of `edge2`. The 26 mm hole at pitch 1.8, 2.2, 3 and 5 is equal to that of `cli_s4`.
- The CLI `project` command always simulates. So the row 16d text with no simulation is proved by the sentry, not by a
  CLI program.

## Tests

| Run | Result |
|---|---|
| `a_bore_names_its_post_g_borepost` | 14 passed |
| `a_bore_cut_in_part_is_named_g_borepart` | 4 passed |
| 12 more named core files | all passed, but 1 test of `a_job_with_each_finding_exports_and_names_it_k6` |
| `every_op_keeps_its_toolpath_g_opgolden` | 1 passed, 1 failed (295 changes): red before too, see addition 2 |
| core `--lib` | 3090 passed, 8 failed: the 8 names of `triage.md` |
| viz `--lib` | 784 passed, 0 failed |
| mcp, cli | 43 and 130 passed, 0 failed |
| clippy, core lib and the 3 hole sentries | 0 |
| rustfmt check, each changed file | 0 |
| `tree.sha` of row 43 | 10 of 10 OK |

The k6 red is `a_ramp_that_rubs_is_red_in_the_drawer_and_writes_no_export_warning_k6`. It is known, with the same values
(`plan_2026-12-26.md`: 1342 to 2100 mm/min, and the row `export.not_simulated`).

Changed expectations of old tests: none, but the four golden hashes of addition 2 (not blessed). Two old tests got a match arm for the new variant, and `g_boundaryhole` got a
new comment.

Not run: the viz integration tests, the workspace clippy, the core full gate, the web type check, the GUI.

## Breaks

`CoreDescent` and `NoteCause` each have one more variant. A `match` with no wildcard needs the new arm. `CoreDescent` is no
longer `Eq`: it holds the pitch.

## Open points

1. The line ends with "The other items are cut." also when the op has one hole. The finding does not know the count.
2. The record holds one refusal, and the first one stands. If a re-entry of the clip records an entry plunge first, the
   text names that plunge and not the post. The lineage row counts both.
3. In the test with arc fitting, a hole on the edge can read as cut in part or as outside. The test accepts each one, but
   not both and not neither.

## Lead check, 2026-12-28

- Own runs on `cli_s4`, 26 mm hole, 10 mm deep: the simulation finds the core on wood at pitch 3 and 5, and not at 1, 1.8 and
  2.2. The shared rule gives 2.00 mm.
- Full check: fmt 0, demo job 0, 22 gate programs byte-identical, 175 named core tests, core `--lib`, viz 1793, cli 130, mcp 43. No
  new red against `dc0fd6640`.
- clippy found one error: the larger record made the enum `Outcome` of `every_op_conforms_w4` too unequal. The lead boxed its
  `Done` value. clippy is 0 then, and that file has only its known red (check 6).
