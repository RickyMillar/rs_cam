# Row 16: a bit that does not cut at its centre goes straight down in a Trace

Design only, 2026-12-24. No code changed. The line numbers are of the tree on `4e8f90b8c`.
The programs come from `cli_3g`, on copies of the review job `p18_trace_none.toml`
(18 mm bit, core 8 mm, blade protrusion 1 mm, white oak). "Slope" is mm of descent per mm of XY.

## 1. Result

- The owner of the rule exists. Trace does not reach it, because the row of Trace forbids each ramp.
- The repair has two parts. Part A corrects the test that says "this cut has room for a ramp".
  Part B lets Trace use the shared ramp. Part A goes first.
- Cost: about 1.8 s for each entry 3 mm deep. No project file in `planning/fixtures` or
  `planning/rivmap_block_job` uses this bit in a Trace, so Part B adds 0 s to those jobs.
- The two vertical moves of 2D Adaptive are correct. But the FIRST entry of that same program is
  bad, and the review did not see it (section 5).
- Drill with this bit gives no warning at all (section 6).

## 2. The owner, and why Trace does not reach it

The owner is `PipelineRun::effective_entry_style`, `crates/rs_cam_core/src/compute/execute/dressup_apply.rs`,
about lines 774 to 822. Entry `none` becomes `Ramp` when three facts hold:

1. the tool is stated not to cut at its centre;
2. the contract of the operation is `EntryContract::Dressup`;
3. the entry style is `None`.

`dressup::apply_entry_at` (`dressup/mod.rs`) then replaces each vertical fed descent, and `emit_ramp`
(`dressup/entry_descent.rs:628`) folds the ramp along the cut that follows (`RampFold`).

The row of Trace (`compute/catalog/registry.rs:586`) is `EntryContract::StraightPlunge`, so fact 2 is false.
Its reason text says only "the op plunges straight onto the traced line". That is not a physical reason.
A fold stays on the traced line. Profile with side On cuts the same line, and it ramps:

| 60 mm square, 3 mm deep | Entry |
|---|---|
| Trace | `G1 X20 Y20 Z-3.000 F2162`, one vertical move, 3.00 mm of wood under the core |
| Profile, side On | two ramp legs on the line, slope 0.052, no core warning |

## 3. The repair

### Part A: the room test reads the extent, not the length

`emit_ramp` accepts a fold when the LENGTH of the following cut is at least
`max(tool radius, core diameter)`, 9 mm here. The rule behind it (`CoreZone::min_ramp_leg_mm`,
`tool/body.rs:607`) is about a straight leg: a blade must pass over each point under the core.
A curled cut can be 9 mm long and stay inside 5 mm. Then the ramp leaves a full-depth post.

| Case, 3 mm deep unless stated | Length | Extent | Result of the ramp |
|---|---:|---:|---|
| Profile On, circle 6 mm | 18.8 | 6.0 | 7 moves push the core into wood, to 3.00 mm |
| Profile On, small zigzag line | 16 | about 5 | moves push the core into wood, to 3.00 mm |
| 2D Adaptive, first entry, 10 mm deep | over 9 | 4.93 | 51 moves push the core into wood, to 10.00 mm |
| Profile On, circles 10, 12, 16 mm | 31 to 50 | 10 to 16 | no core contact |
| Profile On, line 12 mm | 12 | 12 | no core contact |

The change, for a core tool only:

- `fold_walk_length` and `collect_following_cut` walk on until the extent (the largest distance between two
  points of the run) is at least the core diameter, or the cut ends.
- The gate of `emit_ramp` asks for that extent. The length test stays for all tools.
- If the extent is too small, the existing plunge fallback runs, and `plunge_refusal` gives the warning.

An extent of one core diameter is necessary. I did not prove that it is sufficient on each curled path.
The core check of the simulation stays the judge.

Part A must come before Part B. Without it, Trace on a 6 mm letter changes from a plunge WITH a warning
at generation to a ramp WITHOUT one, and only the simulation shows the post.

### Part B: Trace takes the shared ramp

- Add a required field to `EntryContract::StraightPlunge` (`compute/catalog/entry_contract.rs:59`):
  the core ramp is `OnOwnCut` or `No`. Trace states `OnOwnCut`. V-carve, Inlay, Inlay plug, Parallel finish
  and Project Curve state `No`. The compiler asks each new row for it.
- `effective_entry_style` reads the field: core tool and `OnOwnCut` gives `Ramp`.
- On such a row, `apply_entry_at` ramps only an entry whose `plunge_refusal` is `Some`. An entry of 1 mm or
  less into wood keeps its move byte for byte.
- `record_kinds()` (`entry_contract.rs:98`) adds `Ramp` for that row.
- `feasibility.rs:444` and `:481`: after the change, a fallback plunge is in both lists. `centre_cut` must
  count one descent once.

I do not propose to change Trace to `Dressup`. That opens the entry style in the interface, and it changes
Trace for bits that cut at the centre.

## 4. When the path is too short

The straight descent stays, and the job generates and exports. Generation records
`safety.non_centre_cutting_plunge` with the depth. After a simulation, `safety.non_centre_cutting_descent`
replaces it in the header, with the place and the depth. No other move helps:

- a ramp off the line cuts outside the drawing;
- a lower feed does not help, because the core has no blade;
- under one core diameter of extent, each path leaves a post.

Profile On on a line of 5 mm and of 8.5 mm already behaves so: one vertical move, one warning.

## 5. 2D Adaptive

**The two vertical moves** (`p18_adap_none.nc` lines 578 and 584, Z0.5 to Z-10). The cut that follows is
4.42 and 2.21 mm long, so the ramp falls back to a plunge. The wood under the core is already gone. The
review measured 0.3 to 1.4 mm2 at the rim, and the blades cut that. No change, 0 s.

**The first entry** is the real fault, and it is the row of 4.93 mm in the table of Part A. The ramp folds on
the first curl of the spiral, so a post of 10 mm stands under the core, and the next moves push the core into
it at F3000. The header has the simulation warning. The entry style `ramp` gives the same 51 moves.

| Entry style, same job | Moves with the core in wood | Time |
|---|---:|---:|
| `none` or `ramp` | 51 | 66 s |
| `helix` (the default of 2D Adaptive) | 0 | 30 s |

Part A changes this entry: the walk goes on along the spiral until it has 8 mm of extent. I have not measured
the result. If the core contact stays, the second choice is the helix as the fallback of 2D Adaptive for a core
tool. It is also the faster entry. That choice is for the lead.

## 6. The other operations

"Run" means that I generated a program with the 18 mm bit and entry `none`. "Code" means that I read it only.

| Operation | What it does | Proof |
|---|---|---|
| Face, Zigzag, Profile | ramp | run, no core contact |
| Pocket | ramp | run; one move reads 1.02 mm against the 1.00 mm limit, on a fold round a corner |
| 2D Adaptive | ramp, post at the first entry | run, section 5 |
| Trace | straight descent and warning | run |
| Project Curve | straight descent (Z-3.5) and warning | run |
| Parallel finish | straight descent and warning | run |
| Horizontal, Radial, Steep/Shallow finish | ramp where it fits; 3, 3 and 6 vertical moves over 1 mm stay, and warning | run |
| Ramp finish | ramp | run, no core contact |
| Waterline | ramp; one vertical move Z0.5 to Z-2, no core contact in the simulation | run |
| Bore | helix; the pitch is not limited by the core. 26 mm hole: no contact. 20 mm hole: 119 moves (pitch 1) and 78 moves (pitch 3) in wood, and warning from the simulation only | run |
| Drill | straight descent, **no warning** | run |
| Pin drill | same path as Drill | code; the run failed, no pin positions |
| 3D Rough | own entries with the core limits | code |
| V-carve, Inlay, Inlay plug, Chamfer | V-bit only, so this bit cannot reach them | code |
| Pencil, Scallop, Spiral, Unified finish | ball or tapered ball only | code |

Drill has no warning for two reasons. `straight_plunge_refusals` returns early for each contract that is not
`StraightPlunge`. The drill arm of the simulation (`carve_drill_entry`, `compute/simulate.rs`) removes the hole
by formula and does not walk the body of the tool. I propose a row of its own: a generation warning for Drill and
Pin drill with a core tool. It changes no move and costs 0 s.

Project Curve needs a ramp that follows the projected curve (ruling Q8). It keeps the warning.

## 7. Seconds

Trace now, against Profile On on the same line. The difference is the price of the ramp.

| Case | Trace | Ramp | Difference | Entries |
|---|---:|---:|---:|---:|
| Square, 1 mm | 6.56 | 7.32 | 0 after the repair: 1 mm is permitted, the plunge stays | 1 |
| Square, 3 mm | 6.67 | 8.43 | +1.8 s | 1 |
| Line 12 mm, 3 mm | 2.05 | 3.92 | +1.9 s | 1 |
| Line 40 mm, 3 mm | 2.61 | 4.38 | +1.8 s | 1 |
| Square, 3 mm in 1.5 mm passes | 13.28 | 16.03 | +2.8 s | 2 |
| Square, 6 mm in 3 mm passes | 13.51 | 18.58 | +5.1 s | 2 |

The second pass of the last row costs about 3.3 s. Its ramp starts at Z0.5 again and goes through 3 mm of air in
its own groove, because a core tool reads only the conservative stock top (`rapid_to_entry_top`). That air is not
useful cutting. Pocket and Profile have the same loss today. A straight feed to the top of the wood under the core
(`core_top`) removes it. That is a change of moves in Pocket and Profile, so I propose it as a later row.

In the project files, the bits stated not to cut at the centre run only 3D Rough, Face and Pocket. Part B does not
touch those. Part A can touch Face and Pocket only where a fold has an extent under 8 mm; the gate must show it.

## 8. Tests

Red test for Part B, in `tests/a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut.rs`, which
has the Trace case already (`a_straight_plunge_op_with_a_no_tool_warns_on_each_deep_plunge`, line 263):

1. Trace, core tool, 3 mm, 60 mm square: `EntryRamp` moves exist, no fed descent is steeper than the core limit
   and deeper than the protrusion, each ramp point is on the drawn line, no core warning. Red today.
2. Trace, 5 mm line: one straight descent, one warning, counted once, and the export writes the program.
3. Trace, core tool, 1 mm: the same moves as today. Trace, bit that cuts at the centre: the same moves as today.

Red test for Part A: Profile On, 6 mm circle, 3 mm: the entry is a plunge with the generation warning. Today it
ramps and gives no generation warning. Second case: the 2D Adaptive job, no core contact at the first entry.

Injections: (1) drop the new field from the condition: case 1 is red. (2) use the length again in the gate: the
circle is red. (3) ramp each entry: the 1 mm case is red. (4) count both lists: case 2 is red.

**Proposal to the lead:** the existing test at line 263 asserts that Trace takes no ramp and gives one warning.
Case 1 replaces that expectation. The K4 contract tests also need the new field
(`compute/config.rs:2249`, `every_op_states_its_entry_contract_k4.rs`, `every_op_declares_its_cuts_p29_3.rs:471`).
`project_curve_plunges_at_the_axial_chip_q8.rs` stays green with no edit.

## 9. Stop rules

- A program of the operator jobs or of rivmap100 moves: stop and report the seconds and the reason.
- A new core, shank or nut contact in any program: stop.
- After Part A the first entry of the 2D Adaptive job still has the core in wood: stop. The lead chooses the helix.
- An old test other than those of section 8 is red: stop.

## 10. Open points

1. Is the 1.02 mm of Pocket a real excess of 0.02 mm or the cell size of the simulation? Not measured.
2. Lead: Part A and Part B in one stage, or two?
3. Lead: rows for the Drill warning, the Bore pitch limit, and the air ramp in an own groove.
