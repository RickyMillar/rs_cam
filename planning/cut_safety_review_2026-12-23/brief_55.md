# Brief 55: an entry move that drops steeper than its plan holds the vertical rate (rows 55 and 57)

Base: the commit of rows 27 and 53. Read first: `crates/rs_cam_core/src/dressup/CLAUDE.md`, `adaptive3d/CLAUDE.md`, `feeds/ramp.rs` (module text),
`fix_25_report.md` (the measure tools), `QUEUE.md` rows 55 and 57.

## The fault (lead read of the code)

The ramp feed is made for one slope: `feeds/ramp.rs` divides the permitted vertical rate by tan θ of the stated entry. `emit_ramp` and `emit_helix`
(`dressup/entry_descent.rs`) write this feed on each entry move. But some moves are steeper than θ:

- `clip_polyline_to_floor` lifts samples over higher terrain. The next sample stands on the planned line again, so the path drops steeply.
- `hold_entry_chords` lifts chords and inserts points. The piece after a lift is steeper than the plan.
- The rest ladder of `emit_ramp` (`plan_entry_ramp`) has a slope of its own.

Measured on `riv8_geo` (stated 10 degrees, ramp feed 2400, plunge 500): 29 moves at 30 to 60 degrees, Z rate up to 1944 mm/min.

## Decision

- One function in `dressup/entry_descent.rs` feeds a run of shaped entry moves. Both emitters use it at each place that writes `ramp_feed` on a
  move that can go down. The path does not change; only feeds go lower.
- The law: a move goes at `ramp_feed` while its Z rate is at most `limit = max(plunge rate, ramp_feed x sin θ)`. θ is the planned slope of this
  entry after the clamps of the tool (`max_angle_deg` after `clamp_ramp_angle_deg`; for the helix `pitch / (2 pi radius)` after the pitch clamp).
  A steeper move gets `limit x length / drop`. Use the arithmetic of `adaptive3d::path::descent_feed` from ONE place: move it to a shared home that
  both modules can use, do not copy it.
- A move at the planned slope keeps its bytes. Use a tolerance only for the rounding of floats, and derive it.
- No wood read: an entry is in wood by its purpose, and the added time is small. If the measure shows more than 10 s of added time on moves with
  no wood on one job, stop and report.
- Find out if a later stage can raise the feed of an entry move (`feedopt`, `feed_modulation` in `full`, `feed_clip`, `slot_rows`, arc fit,
  segment merge). If one can, the move needs `Move::feed_cap`. Then check each reader of `feed_cap` that assumes a cut.
- Check that `feed_rate` at each door of the two emitters is the plunge rate. State each door in the report.
- Do not change the leads. Read `hold_lead_chords` and report if a lead can go down steeply at the cut feed.

**Row 57 (a second, small change).** `no_entry_plunges_more_than_a_pass_into_stock` in `geodesic_adaptive_holds_the_pass_load_c12.rs` counts the
air above the wood. Measure the stroke from `min(from.z, TOP_Z)`. Prove with `ab_test.sh` or by a build of the parent that commit `659e0e609`
moved the value. Prove with an injection (a Depth/Pass ladder that skips one step) that the test still finds a real fault. The test stays ignored if
it needs more than 20 s; else remove `#[ignore]`.

## Stop rules

1. A position changes, a rapid changes, or a move gets faster.
2. The added fed time is over 20 s on one of the six jobs, or over 2 % of a gate program.
3. A golden moves that has no ramp and no helix entry.
4. Planning time rises by more than 1 % on `riv2_cp`.

## Proof

- Unit tests in `dressup/tests.rs`: a ramp and a helix over a step of the model with a ramp feed over the plunge rate. Claim 1: no entry move has
  a Z rate over `limit`. Claim 2: a move at or under the planned slope keeps `ramp_feed`. Claim 3: with no stated ramp feed the bytes are the same.
- One end-to-end test through the 3D Rough on a mesh where an entry leaves the surface (the shape of the `riv8_geo` case), new file
  `crates/rs_cam_core/tests/an_entry_holds_its_vertical_rate_row55.rs`, with a non-vacuity claim.
- Injections, each restored: the helper is not called at the helix; not called at the ramp; the limit reads the plunge rate only; the limit reads
  the drop with no length.
- All tests that use an entry or a 3D Rough (the list `lead/cut/27/tests.txt` plus `rg -l "EntryRamp|EntryHelix|ramp_feed"` in
  `crates/rs_cam_core/tests`), and core `--lib`. Compare failed names and texts with `lead/cut/27/t_F` and `t_B`.

## Measure

The six jobs and the tools of `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/27/` (`jobs/`, `run.sh`, `lead.py`, `pos.py`, `gate.sh`); the "before" is
`F/`. Prove first that a build of the base gives the same bytes. Give for each job: added time, the count and the highest Z rate of steep entry
moves before and after, and the split wood / no wood. Run the 22 gate programs. Scratch folder: `lead/cut/55/`.

## Machine rules

- Cargo only through `scripts/cargo_lane.sh` with `timeout`, one job at a time, in the foreground. `cargo test -p rs_cam_core` needs `--lib` or
  `--test <name>`. No second target directory, no `cargo clean`, no `cargo fmt --all` write, no `sed -i` on shared scripts. A memory scope for each CLI
  run (`run.sh` has it).
- No commit, no bless, no write to `~/.config/rs_cam` or to a project of the user. Known reds: `fix_27_report.md` section 6.
- Leave viz, cli, mcp and the workspace clippy to the lead gate. Run clippy on core.
- One message at the end, or at a stop rule. Report: `fix_55_report.md` in this folder.
