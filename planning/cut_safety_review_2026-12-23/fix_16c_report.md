# Report: row 16c, Trace takes the shared ramp

Base: `305a9c1ee`. Nothing is committed. The advisor tool was not in the tool list, so there was no advisor call.

## 1. Result

A Trace with a bit that does not cut at its centre ramps along the drawn line, where the plunge goes more than
1 mm into wood and the line has 8 mm of extent. A shorter line keeps the plunge, with one warning and one count.
The 22 speed gate programs and the 163 board programs are byte-equal.

**One addition to the design needs your decision** (section 3): a check of the core on the ramp, in Trace only.
It adds 0.02 to 0.44 s to 11 of the 30 cases that ramp.

## 2. What I built

- `EntryContract::StraightPlunge` has the required field `core_ramp: CoreRamp` (`OnOwnCut` or `No`). Trace states
  `OnOwnCut`. The other five rows state `No`. `dressup_style` stays the only owner of the style.
- `apply_entry_at` has the new argument `EntryScope`. With `CoreRefusals` it changes only a plunge that the core
  refuses. Each other move stays, bit for bit. When no ramp has room, the plunge of the generator stays.
- `feasibility.rs`: the scan does not count the air lead of a ramp, and a kept plunge counts once.
- A ramp of a Trace has no lap cap, as a rough has none. The other choice is a plunge into fresh wood.
- The sentry for row 16f: `a_centre_cutting_tool_gets_no_later_plan`.

## 3. Difference from the design: the core check of the ramp

The shared fold turns round where the angle tells it. If that place is near a line end or a corner, the last leg
is shorter than the core. The core then goes 1.05 to 1.42 mm over standing wood (limit 1.00 mm). The design case
"line 12 mm" was red for this reason in the sentry (ramp slope 1/16).

In Trace, the walk out now goes on in steps of 0.5 mm, for at most one core diameter (8 mm), until
`CoreZone::clamp_descents` asks for no change. If no length holds the rule, the fold with the least excess stays.
The switch is `RampFold::holds_core_dwell`. Profile, Pocket and the others do not use it, because no other program
may change.

## 4. Core depth and seconds

18 mm bit, core 8 mm, protrusion 1 mm, white oak, 3 mm deep in one pass unless stated. "Core" is moves over the
limit / largest wood height over the core (mm). It comes from my own swept replay, which solves each move exactly
on a 0.1 mm grid. The replay of the lead (`chk16/core`) gives the same picture; where it differs, section 5 tells it.

| Line | Core, before | Core, design only | Core, now | Before s | Design only s | Now s | Now - before |
|---|---|---|---|---:|---:|---:|---:|
| square60 | 1 / 3.00 | 0 / 0.83 | 0 / 0.83 | 6.67 | 8.43 | 8.43 | +1.77 |
| line5 | 1 / 3.00 | 1 / 3.00 | 1 / 3.00 | 1.91 | 1.91 | 1.91 | +0.00 |
| line7 | 1 / 3.00 | 1 / 3.00 | 1 / 3.00 | 1.95 | 1.95 | 1.95 | +0.00 |
| line9_5 | 1 / 3.00 | 1 / 1.35 | 0 / 0.76 | 2.00 | 3.92 | 4.12 | +2.12 |
| line12 | 1 / 3.00 | 0 / 0.83 | 0 / 0.83 | 2.05 | 3.92 | 3.92 | +1.87 |
| line16 | 1 / 3.00 | 0 / 0.98 | 0 / 0.98 | 2.13 | 4.00 | 4.00 | +1.87 |
| line20 | 1 / 3.00 | 0 / 0.83 | 0 / 0.83 | 2.21 | 4.03 | 4.03 | +1.82 |
| line30 | 1 / 3.00 | 1 / 1.19 | 0 / 0.73 | 2.41 | 4.23 | 4.51 | +2.10 |
| line40 | 1 / 3.00 | 0 / 0.83 | 0 / 0.83 | 2.61 | 4.38 | 4.38 | +1.77 |
| corner | 1 / 3.00 | 2 / 1.42 | 0 / 0.79 | 2.37 | 4.20 | 4.32 | +1.95 |
| corner_short | 1 / 3.00 | 6 / 1.31 | 4 / 1.10 | 2.07 | 3.99 | 4.13 | +2.06 |
| zigzag | 1 / 3.00 | 6 / 1.35 | 6 / 1.29 | 2.41 | 4.30 | 4.74 | +2.33 |
| vee | 1 / 3.00 | 1 / 1.24 | 0 / 0.74 | 2.23 | 4.09 | 4.35 | +2.12 |
| rect9x4 | 1 / 3.00 | 1 / 1.05 | 1 / 1.05 | 2.39 | 4.25 | 4.25 | +1.87 |
| tri12 | 1 / 3.00 | 0 / 0.84 | 0 / 0.84 | 2.56 | 4.40 | 4.40 | +1.84 |
| circle6 | 1 / 3.00 | 1 / 3.00 | 1 / 3.00 | 2.20 | 2.20 | 2.20 | +0.00 |
| circle8_2 | 1 / 3.00 | 50 / 1.01 | 0 / 1.00 | 2.34 | 4.15 | 4.45 | +2.11 |
| circle8_5 | 1 / 3.00 | 26 / 1.01 | 2 / 1.01 | 2.35 | 4.17 | 4.31 | +1.95 |
| circle9 | 1 / 3.00 | 8 / 1.01 | 3 / 1.01 | 2.39 | 4.20 | 4.22 | +1.84 |
| circle10 | 1 / 3.00 | 0 / 0.97 | 0 / 0.97 | 2.45 | 4.25 | 4.25 | +1.80 |
| circle12 | 1 / 3.00 | 0 / 0.92 | 0 / 0.92 | 2.57 | 4.39 | 4.39 | +1.81 |
| circle16 | 1 / 3.00 | 0 / 0.88 | 0 / 0.88 | 2.83 | 4.62 | 4.62 | +1.80 |
| circle20 | 1 / 3.00 | 0 / 0.86 | 0 / 0.86 | 3.08 | 4.89 | 4.89 | +1.81 |
| square60-depth6.0-dpp3.0 | 2 / 3.00 | 0 / 0.83 | 0 / 0.83 | 13.51 | 18.58 | 18.58 | +5.07 |
| line12-depth6.0-dpp3.0 | 2 / 3.00 | 0 / 0.83 | 0 / 0.83 | 4.46 | 9.86 | 9.86 | +5.40 |
| circle20-depth6.0-dpp3.0 | 2 / 3.00 | 0 / 0.86 | 0 / 0.86 | 6.34 | 11.54 | 11.54 | +5.20 |
| square60-depth3.0-dpp1.5 | 2 / 1.50 | 0 / 0.83 | 0 / 0.83 | 13.28 | 16.03 | 16.03 | +2.75 |
| square60-depth6.0-dpp6.0 | 1 / 6.00 | 1 / 1.05 | 0 / 0.76 | 6.82 | 10.15 | 10.48 | +3.66 |
| line12-depth5.0-dpp5.0 | 1 / 5.00 | 1 / 1.30 | 0 / 0.78 | 2.15 | 5.13 | 5.36 | +3.20 |
| line12-depth2.0-dpp2.0 | 1 / 2.00 | 0 / 0.84 | 0 / 0.84 | 2.00 | 3.32 | 3.32 | +1.32 |
| circle20-arcsTrue | 1 / 3.00 | 0 / 0.86 | 0 / 0.86 | 3.07 | 4.87 | 4.87 | +1.81 |
| circle12-arcsTrue | 1 / 3.00 | 0 / 0.92 | 0 / 0.92 | 2.57 | 4.38 | 4.38 | +1.81 |
| square60-arcsTrue | 1 / 3.00 | 0 / 0.83 | 0 / 0.83 | 6.67 | 8.43 | 8.43 | +1.77 |

- The wood volume is the same before and after in each row.
- Each point of each program lies on the drawn line: worst distance 0.0016 mm (46 programs, sampled at 0.1 mm;
  open, closed, corner, arcs). The G-code has three decimals.
- The simulation warning goes away in each ramped case, except the zigzag.
- The cost for one entry is 1.8 to 2.3 s at 3 mm (the design estimate is 1.8 s). The second pass costs 3.3 to 3.6 s, because its ramp starts at Z0.5
  again and goes through its own groove (section 7 of the design). Profile and Pocket do the same today.

Byte-equal to the base: lines of 5 and 7 mm, the 6 mm circle, four lines at 1 mm deep, and six lines with a bit
that cuts at its centre.

## 5. What stays

- `corner_short` (6 + 6 mm): 1.10 mm. `rect9x4`: 1.05 mm. `zigzag` (legs of 6.7 mm): 1.29 mm, and 1.43 mm in the
  replay of the lead. No length in the 8 mm range holds the rule. Before, each of them had 3.00 mm. Only the zigzag
  has a simulation warning. No generation warning tells it.
- The values of 1.01 mm on circles are inside the tolerance of the core rule. The replay of the lead gives 0 there.

## 6. Injections

| Injection | Red tests |
|---|---|
| 1: the new field out of the condition | `a_trace_ramps_along_its_line`, `each_deep_pass_of_a_trace_ramps_and_gives_no_warning` |
| 3: ramp each entry | the 1 mm case, the short line, `a_trace_ramps_along_its_line` |
| 4: count both lists | the short line |
| the core check of section 3 off | `a_trace_ramps_along_its_line` (line 12 mm) |
| 16f: the later plans for each tool | `a_centre_cutting_tool_gets_no_later_plan` |
| the style without the core test | none: the scope also reads the core, so a centre-cutting bit keeps its plunge |

I restored and compared each file. The 16f injection touched `src/session/compute.rs`; it is back at its content.

## 7. Expected values that changed

| Test | Old | New | Cause |
|---|---|---|---|
| K5 file, `a_straight_plunge_op_with_a_no_tool_warns_on_each_deep_plunge`, now `a_trace_with_a_no_tool_ramps_each_deep_plunge` | no ramp and no helix; a plunge record deeper than the limit; a `CentreCut` row; exactly 1 export warning | `EntryRamp` moves; no record; no row; 0 warnings | row 16c replaces plan rule K4 of `b9bf55844` for Trace |
| the same test, fixture | 3 mm deep in passes of 0.5 mm | 3 mm deep in one pass | in passes of 0.5 mm no plunge goes 1 mm into wood, so no ramp is necessary |
| `compute/config.rs`, `entry_contract_table_is_pinned` | no field | Trace `OnOwnCut`, others `No` | the new field |
| text `TRACE_NO_ENTRY` | "... straight onto the traced line." | adds "A bit that does not cut at its centre ramps along the line." | the text was not true for a core bit |

I changed no golden row.

## 8. Tests

- Sentry `a_core_tool_goes_down_only_beside_its_core_g_coredescent`: 17 passed. K5 file: 8 passed.
- `every_op_states_its_entry_contract_k4`: 1 passed. `every_op_declares_its_cuts_p29_3`: 6 passed.
- Core `--lib`: 3051 passed, 8 failed (the 8 known reds). After the last edit (a lint repair, no change of
  behaviour) I ran only `dressup::` and `compute::` again: 540 passed, 1 failed (known).
- 95 integration files (names with entry, ramp, plunge, contract, core, descent, clip and similar): 6 red files, all in
  `green_gate_2026-12-23`: `a_job_with_each_finding_exports_and_names_it_k6`,
  `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift`, `a_rest_entry_does_not_peck_through_cleared_air_d55`,
  `adaptive3d_emission_byte_parity` (5 tests), `every_op_conforms_w4` (check 6), `every_op_keeps_its_toolpath_g_opgolden`.
  The 173 opgolden changes are line for line those of the run of row 5.
  These files ran before the lint repair. After it, the 46 Trace programs, the 22 and the 163 were made again:
  byte-equal.
- viz `--lib`: 778 passed, 3 ignored. mcp: 43 passed. cli: all passed.
- clippy with the three features: 0 warnings. `rustfmt --check` of each changed file: clean.
- Not run: the doctests of `entry_contract.rs` (one new `compile_fail`). The machine rules permit no command for them.

## 9. Breaks

- `EntryContract::StraightPlunge` needs the field `core_ramp`.
- `dressup::apply_entry_at` needs the argument `scope`.

## 10. Open points

1. **For your decision: the 0.02 to 0.44 s of section 3.** Without the check, six more lines keep the simulation
   warning, with the core 1.19 to 1.42 mm over wood. I kept it. To remove it, set `holds_core_dwell: false` in `dressup/mod.rs`.
2. The same fold defect is in Profile, Pocket and the other ramp ops (design section 6: Pocket, 1.02 mm at a corner).
   The same switch repairs them, but it changes their programs.
3. The generation warning measures from the top of the stock box, not from the wood. A Trace in passes of 1 mm or
   less, or on a pocket floor, still gets a false warning. It was so before.
4. A Trace that starts outside the board can ramp in air. Profile does the same.
5. A bit that cuts at its centre, with a stated helix in 2D Adaptive, still leaves a narrow arm uncut or gives no
   program. The new sentry holds the present behaviour.
6. `src/dressup/CLAUDE.md` does not name `EntryScope` yet. It is not in my file list.

## 11. Files

Under `crates/rs_cam_core/`: `src/compute/catalog.rs`, `src/compute/catalog/entry_contract.rs`,
`src/compute/catalog/registry.rs`, `src/compute/config.rs`, `src/compute/execute/dressup_apply.rs`,
`src/compute/feasibility.rs`, `src/dressup/entry_descent.rs`, `src/dressup/mod.rs`,
`tests/a_core_tool_goes_down_only_beside_its_core_g_coredescent.rs`,
`tests/a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut.rs`,
`tests/every_op_states_its_entry_contract_k4.rs`. New: this report.

`target/release/rs_cam_cli` is now a build of this tree, not the build of the lead of 04:57.

The scripts (`jobs.py`, `replay.py`, `table.py`, `online.py`, `inj.sh`) are in
`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/trace16c/`.
