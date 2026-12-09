# `machine/` — the machine profile and its kinematics

## Files

- `mod.rs`: `MachineProfile` (spindle, power, axis rates, accel). `head.rs`: the head and the dust shoe; `HeadBand`, `HeadBandKind` (`machine/` imports no `stock/`). `domain.rs`: `MachineDimension`, `HeadDimension` (`domain` = math bounds, `ui_range` = drag).
- `kinematics.rs`: cycle time. `collet.rs`: `ColletSpec` (unset by default; door `SetMachineCollet`), `NUT_TORQUE_ROWS` (`data/collet/`; a row keeps its printed line).
- `kinematic_utilization.rs`: machine confidence. `strategy_advisor.rs`: the clearing strategy from the profile.

## Invariants

- The maximum rate is per axis. `cutting_ceiling()` (`CuttingCeilingMmMin`) caps a cut, `travel_rate()` (`TravelRateMmMin`) a rapid. No default cap: `max_cutting_feed_mm_min`, else the smaller X/Y rate, else the travel rate (`CuttingCeilingSource`; the last warns `CuttingCapUnstated`).
- Every machine limit on every move: `rate_bound_feed_mm_min` / `rate_bound_feed_of_move` read `effective_max_rate_mm_min`; `cap_feeds_at_axis_rates` runs once in generation (`JobPhases::run_stages`); the modulator caps last; a per-axis rate change drops every result. Gates grade the reached feed.
- `op_cutting_ceiling(feed_max_rate)` is THE cut ceiling of one op; `op_steady_feed` (`SteadyFeedLimit`) is the reference of the chip gate filter, the histogram and the Suggest power.
- The advisor reads the profile; no hard-coded strategy preference.
- The head is a machine part. `MachineHead::part_spans` is the one walk of the parts; `bands` keeps the hard parts. Hard parts block, soft never. Generation reads `HeadFit::fixed`; the shoe enters only the checks (`compute::shoe`).
- Cycle time and predicted feed come from ONE pass: `digest_moves` then `walk_junctions`, over `solve_move`. No second digest loop or junction walk. `plan_junction_speeds` is the one reachability pass; `walk_junctions` and `kinematic_utilization::analyse_toolpath` both call it.
- A junction reads `move_end_tangents`, never an arc's chord. An arc is timed at `move_length` (`hypot(r * sweep, dz)`); both integrators read `move_length` / `move_directions`.
- `MachineProfile::link_kinematics` is the one link-envelope builder; a machine edit compares it to stale results. `retract_saves_time` is the ONE feed-or-retract rule.
- `$341` is `ControllerToolChangeMode`, `$32` is `ControllerMode`; an unknown `$$` value goes to `GrblImport::unknown_values`, field `None`. Not `gcode::ToolChangeMode`.
- Every machine table states `class` (`MachineClass::{Hobby, Industrial}`); `MachineProfileWire` is the one class rule (industrial with no rigidity refuses `INDUSTRIAL_NEEDS_RIGIDITY`). `RigidityProfile::default()` is the ONE set; `rigidity_basis().text()` is the text beside a rigidity value. `force_budget_n` hobby default is derived (`feeds::force_budget::hobby_budget`); industrial with none refuses `INDUSTRIAL_NEEDS_FORCE_BUDGET`. Retired keys refuse: `woc_*`, `slot_doc_factor`, `adaptive_doc_factor`, `doc_roughing_factor`, `doc_finishing_factor`.
- `machine/` names no op family or pass role: the depth rule is `OperationType::body_depth_limit` (`compute/catalog/cuts.rs`); `force_budget_of(CutFacts)` is the door of every limit reader (`NoDepthLimit`).

## Sentries

`cargo test -p rs_cam_core -q --test <name>`: `kinematics_per_axis_rate_p1`, `kinematic_utilization_p2`, `kinematic_surfacing_p4`, `a_downward_traverse_rounds_down_g_rpmdown`, `power_ceiling_parity_f2`, `the_machine_head_guards_the_checks_h1`, `a_value_outside_its_domain_is_refused_at_every_door_w6b`, `every_machine_limit_runs_through_every_move_p20c`, `one_steady_feed_for_the_cap_the_gates_and_the_card_p20e`, `the_hobby_force_budget_recomputes_from_the_printed_rows_p13c`, `an_industrial_machine_states_its_rigidity_p11c`, `the_rigidity_default_is_hobby_grade_p11c`. Compare a wall clock across arms only on a fresh measurement of the same profile.

History and reasons: `planning/folder_notes/rs_cam_core__machine.md`.
