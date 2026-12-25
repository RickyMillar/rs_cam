# Row 10a: a lead does not cut the rim (G-LEADRIM)

Base: the commit of row 16c (`37e7f057a`) in the CLI comparison. The tree is
not committed. The scratch files are in
`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/lead10a/` (named `lead10a/` here).

## Result

- No lead cuts the part by more than 0.05 mm in 28 scanned pockets, in 10
  random pockets, and in the gate program `steep_shallow`.
- A ramp entry had the same defect (0.23 mm). It is repaired too.
- Only `steep_shallow` changes in the 22 gate programs: 1246 s to 1230 s. No
  board program changes. No measured program is slower.
- **One decision for the lead:** a tool with a core gets new plunges into wood
  in my own test programs. See "A tool that does not cut at its centre".

## What I built

1. `crates/rs_cam_core/src/dressup/mod.rs`: the new function
   `lead_chord_to_cut`. It returns `None` when the chord hold raises the cut
   point by more than `ChordLift::SURFACE_OP.tolerance_mm` (0.02 mm).
   - Lead-in: `None` gives no lead. The plunge of the generator stays.
   - Lead-out: `None` gives no lead. The retract of the generator stays.
   - `cut` still ships at its own height (P48b).
2. `crates/rs_cam_core/src/dressup/entry_descent.rs`, `hold_chords_over_probe`:
   the function dropped the first point also when the lift had raised it. The
   first chord then left from the low tool position through the rim. A raised
   first point ships now.
3. `crates/rs_cam_core/tests/a_lead_does_not_cut_the_rim_g_leadrim.rs`: the
   sentry, three tests.

## Differences from the design

- The sentry does not judge `FinishingCut` moves. The raster chords of the
  generator also cut the rim (finding E-2). That is a different row.
- The sentry moves the pocket in 12 steps of 0.13 mm. At exactly 0.13 mm no
  lead cuts, because the last bit of a coordinate decides if the lead lifts.
- The change in `entry_descent.rs` is not in section 1 of `refute_E.md`. It is
  the "Do 2" repair, and injection (d) shows the cut.
- That change also alters injection (c). A lead-out with no test does not cut
  the rim now. It climbs in place at the cut feed, up to 9 mm. The sentry thus
  also refuses a lead-out that climbs in place.
- I did not call the advisor. My tool list does not hold it.

## Injections

All four ran on the final `src/`. I restored each file and checked it with
`cmp`. Runs (a) and (b) used the sentry before its last edit, which only
shortens the message of the climb check.

| Injection | Result | Worst |
|---|---|---|
| original `mod.rs`, new `entry_descent.rs` | 1 passed, 2 failed | lead-in 1.221 mm |
| (a) no test of the raised end | 1 passed, 2 failed | lead-in 1.221 mm |
| (b) compare with the lifted lead start | 1 passed, 2 failed | lead-in 1.221 mm |
| (c) test the lead-in only | 1 passed, 2 failed | the lead-out climbs in place |
| (d) original `entry_descent.rs` | 2 passed, 1 failed | ramp 0.234 mm |
| repaired | 3 passed | |

With both original files, the lead-out also cut: 0.306 mm at the shift 1.43.

## The other users of a lifted lead ("Do 2")

I ran Steep and Shallow, Waterline and Ramp Finish with 13 shifts each.

| Site | Cut | Action |
|---|---|---|
| ramp entry (`emit_ramp`, `hold_entry_chords`), also with the clip | 0.234 mm | repaired |
| rest ladder of the entry | same kernel | repaired with it; no own test |
| helix entry | 0.052 mm | none: 0.009 mm with arc fit off, so it is the arc tolerance (0.05 mm) |
| link moves, boundary clip, entry after the clip (`clip_entry.rs`) | none | none |
| `finish/surface_link.rs` | none, by reading only | a lifted link ends with a vertical leg |
| `dressup/link.rs` | no surface probe | none |
| `lead_link.rs` | no such file in `dressup/` | none |

## A tool that does not cut at its centre ("Do 3")

The tool has a core of 2.7 mm and a blade protrusion of 1.0 mm. The limit for a
plunge is 1.0 mm of wood over the tip. I ran two operations, two tool shapes
and 10 pockets. The entry styles none and ramp give the same program.

- **Flat tool:** pockets p0 to p7 get 4 to 7 new places with a straight plunge.
  Each has at most 1.0 mm of wood under the core, so each is in the limit.
- **Ball tool:** pockets p1 to p7 get new plunges with 1.26 to 1.27 mm of wood
  over the tip, which is over the limit. There are 13 in `steep_shallow` and
  the same 13 in `waterline`. Example: `steep_shallow_ball_p1`, X18.600 Y20.000
  Z-9.000. Before the repair, a lead came through the rim to these points.
- Each of these ball programs warns with `safety.non_centre_cutting_descent`
  before and after. The count of moves in the warning goes down in the two
  programs that I read: 294 to 277 (p1) and 286 to 274 (p4).
- No program gets a new kind of safety warning. In `steep_shallow_flat_p6` the
  warning goes away.

The brief has a stop rule for "a new core contact in any program". It also
asks for this case, and it accepts a plunge that warns. I read the stop rule
as a rule for the gate and board programs. None of them has a new contact. If
the lead reads it for all programs, the rule has fired. The remedy is then an
entry for these passes, not the lead through the rim.

## Program changes

**Speed gate, 22 programs:** 16035 s to 16019 s. Only `steep_shallow` changes.

| `steep_shallow` | Before | After |
|---|---|---|
| Time | 1246 s | 1230 s |
| Worst depth in the part | 0.741 mm | 0.288 mm |
| Moves over 0.05 mm | 162 | 146, all raster chords (E-2) |
| Rapid contact | 0 | 0 |

16 places lost a lead. The moves at all 16 cut the part. rivmap100 and the
wanaka job are byte-equal, so the first stop rule did not fire.

**Board:** 163 programs are equal in moves and warnings. The other 13 projects
of the set (`m4_*`, `testpiece_mini`) make no program in either version.

**Own replay, 10 random pockets, default values, flat and ball.** Only
`steep_shallow` changes. `ramp_finish`, `waterline`, `pencil`, `scallop`,
`unified_finish`, `spiral`, `radial` and `horizontal` are byte-equal.

| Flat, pocket | Worst before | Worst after | Seconds | Places with no lead now (that cut) |
|---|---|---|---|---|
| p0 | 1.484 | 0.291 | 844 to 831 | 14 (14) |
| p1 | 1.302 | 0.280 | 854 to 841 | 14 (14) |
| p2 | 1.088 | 0.294 | 796 to 790 | 8 (4) |
| p3 | 1.232 | 0.294 | 1258 to 1252 | 8 (8) |
| p4 | 1.229 | 0.294 | 819 to 809 | 12 (11) |
| p5 | 0.401 | 0.287 | 1212 to 1205 | 8 (4) |
| p6 | 0.289 | 0.289 | 869 to 862 | 8 (8) |
| p7 | 0.291 | 0.291 | 894 to 886 | 10 (10) |
| p8, p9 | same program | | | 0 |

- "That cut" means more than 0.05 mm. The depth that stays is from the raster
  chords (E-2).
- Ball: the worst depth stays (0.16 to 0.25 mm). The programs are 1 to 8 s
  faster. 34 places lost a lead and 3 of them cut over 0.05 mm. The others cut
  0.027 to 0.046 mm.
- Rapid contact does not grow. No rapid goes into the part.

**Waterline with leads on, flat tool:** the worst depth goes from 0.13 to
1.48 mm down to 0.05 mm or less. The programs are 5 to 12 s faster.

## Tests

No pin, golden file or test text moved. The three tests that section 1 of
`refute_E.md` names stay green.

- Sentry: `test result: ok. 3 passed; 0 failed`
- core `--lib`: `test result: FAILED. 3051 passed; 8 failed; 15 ignored`. The 8
  are in `triage.md`.
- Core integration, 85 files by name: 79 files green, 6 files red. The same
  tests in these 6 files are red with the original sources. The list of golden
  differences is equal too (173 of 173 lines).
  - `a_rest_entry_does_not_peck_through_cleared_air` (known)
  - `depth_stepped_fingerprints_match_golden` (known)
  - `sim_metrics_match_golden`, `sim_metrics_3d_match_golden` (known)
  - `every_op_keeps_its_toolpath` (known)
  - `transform_provenance_fingerprints`, 2 tests (known)
  - `no_rapid_ends_below_the_stock_bottom_g_boardrapid`, test
    `a_3d_rough_entry_goes_down_in_its_own_cut_only`: **not in `triage.md`**
- viz `--lib`: `test result: ok. 778 passed; 0 failed; 3 ignored`
- viz, 5 integration files: 1, 3, 6, 2 and 12 passed, 0 failed. They are
  `dressup_field_names_are_published`,
  `one_apply_feeds_funnel_for_every_surface_f114`,
  `a_legend_chip_is_its_switch_and_shows_its_scale_e6`,
  `mcp_wire_surface_pin` and
  `the_viewport_dock_reaches_every_option_g_vpdock`.
- mcp: `test result: ok. 43 passed; 0 failed`
- cli: 23 result lines, all `ok`, 0 failed
- clippy, workspace, all targets, three features, `-D warnings`: exit 0
- `rustfmt --edition 2024 --check` on the three files: no output

The core `--lib` and integration runs came before the last edit of the sentry.
That edit changed no file under `src/`. I did not run the core full gate or
the other viz integration tests.

## Breaks

No interface changes. Some passes of Steep and Shallow and of Waterline now
start with a plunge and end with a retract in place of a lead.

## Open points

1. The new ball plunges of a tool with a core (see above).
2. The red `a_3d_rough_entry_goes_down_in_its_own_cut_only` is not in
   `triage.md`. It is red without my change.
3. E-2: the chords of the generator cut the rim. Steep and Shallow: 0.29 mm in
   the replay, 0.72 mm in the survey. Ramp Finish: 0.235 mm in the survey.
4. Some leads that cut less than 0.05 mm are gone too. The bar of the code is
   0.02 mm.
5. A little stock stays in the corners where a lead cut before: at most
   1.22 mm2 (flat) and 4.78 mm2 (ball) for each pocket in the replay. In the
   gate program it is 0.36 mm2, up to 3.06 mm high. Most of it is the fillet
   that a 6 mm tool cannot reach.
6. The lead-in arc does not start at its own first point and does not end at
   the cut start. Two chords of about one radius join them. I did not change
   this.
7. Other operations go into the part in the replay, equal before and after:
   radial 0.45 mm, pencil 0.34 mm, horizontal 0.17 mm. I did not look for the
   cause.
8. `crates/rs_cam_core/src/dressup/CLAUDE.md` does not name the sentry. The
   file has 3997 of 4000 characters, and the brief does not give it to me.
