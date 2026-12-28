# Brief 27: the wall sweep holds the pass load, and a link goes down at the plunge rate (rows 27 and 53)

Base: `1fc45cfb6`. Read first: `adaptive3d/CLAUDE.md`, `fix_25_report.md` (sections 2, 4, 8), `design_23_25.md` section E7.
This brief replaces step 25-C of the design. The design sends the sweep through the step loop of `plan_and_emit_region`. Row 25 showed the
fault of that way: a cap on a planner step closes the open cut, moves the path, and does not fit the move that ships. So the sweep uses the
same door as row 25.

## The two faults

1. **Row 27.** When `grown_outlines` refuses, `clear_one_region` sends each lifted ring of the perimeter sweep (exterior and holes) as one
   `Cut` at the full feed. On `riv2_geo` 392 mm of it cuts a full slot (6.0 mm wide, 2.0 mm deep, 4.6 times the ceiling area) at F 2400.
2. **Row 53.** A keep-down `Link` goes down into wood faster than the plunge rate: 9 of 11 such links on `riv2_cp`, wood 0.73 to 1.52 mm.

## Decision

- **Step A (row 53).** `stamp_emitted_segment` marks a `Link` as it marks a `Cut`, with the same read and the same `descent_feed`. The emitter
  writes the feed with the same function as for a cut. The intent of the move (`Linking`) does not change. One function, not a copy.
- **Step B (row 27).** A cut of the sweep asks the stamp for a load read too. The stamp reads `step_load` for each shipped move, before its own
  stamp and after the stamps of the moves before it. A move over the pass ceiling `c` gets the factor of `capped_step_factor` (`c / load`, the
  law of today) as its feed and its `feed_cap`, with the source `StockRead3d`. The lower of the load feed and the descent feed holds.
  A move over a full slot is capped, not split: no entry is added and no point moves.
- Only the sweep asks for the load read in this stage. The slice has `step_verdict`, and Contour Parallel has `run_feed_cap`.
- The ceiling has one owner: use the expression of `plan_and_emit_region` from one function for both.
- `U-PerimeterSweep` (`limits/exemptions.rs`, `cuts.rs`, `catalog.rs`): remove the row only if the sentry proves the cap for each sweep, and
  the kind of the cut then has a stated limit. If this needs more than the removal of the row, leave the row and report.

A and B are two commits of the lead. Finish A, save its patch in the scratch folder, then do B.

## Stop rules

1. A position changes (F words removed) by more than the cut tolerance, or the planner move count changes.
2. The added fed time of B is over 35 s on `riv2_geo`, or of A over 5 s on `riv2_cp`.
3. A cap lies on a move that meets no wood, more often than the cell error of the claim 2 of `g_dropfeed` permits.
4. Planning time rises by more than 2 % on `riv2_cp` or the Wanaka back.
5. A golden moves that is not a 3D Rough.

## Proof

- Step A: a claim for links in `a_descent_into_wood_holds_the_plunge_rate_g_dropfeed.rs`, on a fixture where a link does go down into wood fast.
  Prove with an injection that it is red without the mark.
- Step B: a new sentry on a fixture whose log says `shipped sweep`: no sweep move has a load over the ceiling and a feed over `c / load` of the op
  feed (with the slack that the cell gives; derive it, do not fit it). Injections: the sweep does not ask; the read comes after the stamp; the
  factor is ignored by the emitter; the read uses the planner path.
- `a_geodesic_slice_cuts_no_full_slot_sweep_p22f`, `the_exemption_list_only_shrinks_p29_3`, `geodesic_adaptive_holds_the_pass_load_c12`,
  `every_wide_step_has_a_named_source_p22a`, `p22f2`.
- **All tests that use 3D Rough**, not only a list of names: `rg -l "Adaptive3d|ClearingStrategy|adaptive_3d"` on `crates/rs_cam_core/tests`.
  Row 25 missed one test in this way. Build them with one cargo command, then run the binaries four at a time
  (`lead/cut/25/more/one.sh` is an example).

## Measure

The jobs and tools of row 25 in `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/25/` (`jobs/`, `run.sh`, `pos.py`, `lead.py`, the replay):
shelf, `riv2_geo`, `riv8_geo`, `riv2_cp`, the Wanaka back and front (a copy; never write to the user's files). The "before" programs of this base are
in `c3/`: prove first that a build of the base gives the same bytes. For A and for B apart: fed time, `nc-time`, the split wood over 0.5 mm / to
0.5 mm / no wood, the length over 1.5 times the ceiling area before and after, and the links that go down fast before and after.

## Known reds and machine rules

- Known reds: `fix_25_report.md` section 7, `planning/green_gate_2026-12-23/triage.md` and `plan_2026-12-26.md` (last entries).
- Cargo only through `scripts/cargo_lane.sh` with `timeout`, one job at a time, in the foreground. `cargo test -p rs_cam_core` needs `--lib` or
  `--test <name>`. No second target directory, no `cargo clean`, no `cargo fmt --all` write. A memory scope for each CLI run (`run.sh` has it).
- No commit, no bless, no write to `~/.config/rs_cam` or to a project of the user. Large files go to `lead/cut/27/`.
- One message at the end, or at a stop rule. Report: `fix_27_report.md` in this folder.

## Lead decision after the first report (2026-12-28)

- `shipped_loads` replaces `step_load` as the read of step B. The lead read both: `step_load` samples half a cell apart and
  `chip_load_fraction` adds nothing across an empty strip, so a step on stamped stock reads low. New row 56 for the planner reads.
- The time limit of step B is now 50 s on `riv2_geo` and 60 s on the front, if each added second is in wood. The operator accepts time that
  cuts (2026-12-28).
- One more change is permitted: a window counts for the move that holds the largest part of its travel. A move that no window counts for takes
  the highest load of the windows that it lies in, so no move goes without a read. Keep the change only if `riv2_geo` stays at 160 mm or less of
  length with area x feed over 1.5 times the ceiling. If not, keep the read of now. No other tuning.
- A and B get one full gate and one commit.
