//! Stable diagnostic-rule IDs.
//!
//! Adapters use these constants when constructing
//! [`crate::diagnostics::Diagnostic`] values. Downstream code (the
//! [`crate::diagnostics::apply_supersession`] reducer, MCP consumers
//! that branch on rule kind, snapshot tests) reaches for the same
//! constants — no string literals scattered through the codebase.
//!
//! Naming: dotted lowercase with category-first prefixes. Don't
//! repurpose an existing ID for a different rule even if the message
//! is similar — IDs are wire-stable across MCP and snapshot tests.

use super::consequence::{Danger, INFO, NOT_READY, RowKind, warn};

/// Declares every diagnostic id once. Each row emits its `const` and an
/// entry in [`ALL`], so an id cannot exist outside `ALL` (F162). Write a new
/// id as a row inside the `diag_ids!` block below.
///
/// CONTRACT K6: each row ends with `=> <column>` ([`RowKind`]): a finding
/// with its [`super::Consequence`], or a missing input. The macro writes
/// [`CONSEQUENCES`] from the rows. A row with no column does not compile:
///
/// ```compile_fail
/// rs_cam_core::crate::diag_ids! {
///     pub const X: &str = "x.y";
/// }
/// ```
///
/// ```
/// use rs_cam_core::diagnostics::consequence::{Danger, warn};
/// rs_cam_core::diag_ids! {
///     pub const X: &str = "x.y" => warn(Danger::Tool);
/// }
/// assert_eq!(ALL, &["x.y"]);
/// assert_eq!(CONSEQUENCES.len(), 1);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! diag_ids {
    ($($(#[$meta:meta])* $vis:vis const $name:ident: &str = $value:literal => $column:expr;)*) => {
        $($(#[$meta])* $vis const $name: &str = $value;)*

        /// All canonical diagnostic IDs, in declaration order. The
        /// `diag_ids!` macro writes this list from its rows, so a new id is
        /// in it by construction. Tests use it to enforce uniqueness, and a
        /// downstream consumer can iterate the supported rule set.
        pub const ALL: &[&str] = &[$($name),*];

        /// CONTRACT K6: each id with its column, in declaration order. The
        /// macro writes it from the rows, so it has one entry per id of
        /// [`ALL`].
        pub const CONSEQUENCES: &[(&str, $crate::diagnostics::consequence::RowKind)] =
            &[$(($name, $column)),*];

        /// Each id with the name of its constant, for the source-scan test.
        #[cfg(test)]
        pub(crate) const NAMED: &[(&str, &str)] = &[$((stringify!($name), $name)),*];
    };
}

/// CONTRACT K6: the column of `id`, or `None` for an id that is not a row.
#[must_use]
pub fn row_kind(id: &str) -> Option<RowKind> {
    CONSEQUENCES
        .iter()
        .find(|(row, _)| *row == id)
        .map(|(_, kind)| *kind)
}

/// CONTRACT K6: the danger of `id` when its row warns; `None` for an
/// `Info` row, a missing input and an id that is not a row.
#[must_use]
pub fn warn_danger(id: &str) -> Option<Danger> {
    row_kind(id).and_then(RowKind::warns)
}

diag_ids! {
    // ── Load gates ───────────────────────────────────────────────────────
    pub const LOAD_CHIPLOAD_HIGH: &str = "load.chipload.high" => warn(Danger::Tool);
    pub const LOAD_CHIPLOAD_LOW: &str = "load.chipload.low" => warn(Danger::Tool);
    pub const LOAD_CHIPLOAD_WITHIN: &str = "load.chipload.within" => INFO;
    /// The chipload gate did not measure (`ChiploadVerdict::Unmodeled`: no
    /// simulation, stale simulation, no vendor band, or a row that the G1 size
    /// claim refused). Its own id, so a reader of ids alone never reads
    /// "within" for a gate that measured nothing (extrapolation P1 decision 6,
    /// as [`LOAD_DEPTH_UNMODELED`] for the depth gate).
    pub const LOAD_CHIPLOAD_UNMODELED: &str = "load.chipload.unmodeled" => warn(Danger::Tool);
    /// T1.5 (census P-10) — the commanded feed-per-tooth sits above the
    /// matched vendor row's published maximum. This is the ONLY same-unit,
    /// same-stage comparison the chipload pipeline can make (both sides are
    /// a linear advance per tooth); it was computed at `narrate.rs:426` and
    /// discarded. Info-tier per the standing B6 advisory ruling — it reports
    /// a commanded value against an authored band, and does not observe the
    /// cut.
    pub const LOAD_CHIPLOAD_COMMANDED_ABOVE_BAND: &str = "load.chipload.commanded_above_band" => INFO;
    pub const LOAD_POWER_EXCEEDS: &str = "load.power.exceeds" => warn(Danger::Machine);
    pub const LOAD_POWER_WITHIN: &str = "load.power.within" => INFO;
    /// The power gate did not measure (`PowerVerdict::Unmodeled`: no
    /// simulation, no machine power, or a material with no force line, ruling
    /// B6). Its own id, so a reader of ids alone never reads "within" for a
    /// gate that measured nothing (as [`LOAD_DEPTH_UNMODELED`]).
    pub const LOAD_POWER_UNMODELED: &str = "load.power.unmodeled" => warn(Danger::Tool);
    pub const LOAD_DEFLECTION_EXCEEDS: &str = "load.deflection.exceeds" => warn(Danger::Tool);
    pub const LOAD_DEFLECTION_WITHIN: &str = "load.deflection.within" => INFO;
    /// The deflection gate did not measure (`DeflectionVerdict::Unmodeled`:
    /// for example a material with no force line, ruling B6). Its own id, so a
    /// reader of ids alone never reads "within" for a gate that measured
    /// nothing (as [`LOAD_DEPTH_UNMODELED`]).
    pub const LOAD_DEFLECTION_UNMODELED: &str = "load.deflection.unmodeled" => warn(Danger::Tool);
    /// The measured depth of cut is inside the machine rigidity cap
    /// (`tool_load::depth`, a roughing pass). Feeds matrix R2 (2026-09-23).
    pub const LOAD_DEPTH_WITHIN: &str = "load.depth.within" => INFO;
    /// The measured depth of cut is past the machine rigidity cap. The cap
    /// is the machine force budget, which stands in for an unmeasured
    /// frame, so the export lists it as an advisory, not a warning
    /// (EVIDENCE 5.1-15: before R2 no depth finding reached this list).
    pub const LOAD_DEPTH_EXCEEDS: &str = "load.depth.exceeds" => warn(Danger::Tool);
    /// The measured depth of a finishing or semi-finishing pass that cuts
    /// on one side, reported with no bound. Feeds matrix R2: no axial cap
    /// applies to that pass. A slot or a groove reads the force budget
    /// (P29-5, ruling R3).
    pub const LOAD_DEPTH_REPORTED: &str = "load.depth.reported" => INFO;
    /// The depth gate did not measure (no simulation, stale simulation, no
    /// machine profile). Its own id, so a reader of ids alone never reads
    /// "within" for a gate that measured nothing (EVIDENCE 5.1-14).
    pub const LOAD_DEPTH_UNMODELED: &str = "load.depth.unmodeled" => warn(Danger::Tool);
    /// The finish depth gap (2026-12-07): the measured depth is past the
    /// depth that the vendor row prints for the tool
    /// (`tool_load::vendor_depth`). The bound is printed, so the export
    /// warns. On a finish pass it means the pass met stock an earlier pass
    /// left.
    pub const LOAD_VENDOR_DEPTH_EXCEEDS: &str = "load.vendor_depth.exceeds" => warn(Danger::Tool);
    /// The measured depth is inside the depth that the vendor row prints.
    pub const LOAD_VENDOR_DEPTH_WITHIN: &str = "load.vendor_depth.within" => INFO;
    /// G-MAXDEPTH (B2b): the max depth stage put extra cuts before the
    /// finish, or found no place thicker than the depth.
    pub const LOAD_MAX_DEPTH_STEPS: &str = "load.max_depth.steps" => INFO;
    /// G-MAXDEPTH (B2b): the max depth of cut is set, and the op reads no
    /// stock before it. The op cuts as with the option off.
    pub const LOAD_MAX_DEPTH_NO_PRIOR_STOCK: &str = "load.max_depth.no_prior_stock" => warn(Danger::Tool);
    /// G-MAXDEPTH (B2b): the max depth of cut is Auto, and no vendor row
    /// prints a depth for the tool and the material.
    pub const LOAD_MAX_DEPTH_NO_VENDOR_DEPTH: &str = "load.max_depth.no_vendor_depth" => warn(Danger::Tool);
    /// G-MAXDEPTH (B2b): the max depth of cut is set on an op whose row
    /// does not take it.
    pub const LOAD_MAX_DEPTH_NOT_TAKEN: &str = "load.max_depth.not_taken" => warn(Danger::Tool);
    /// S6 (stock changes, "cut as"): samples of an added material with
    /// `CutAs::OwnMaterial` and no force data. The gates do not judge them;
    /// the finding counts and names them per material.
    pub const LOAD_MATERIAL_NOT_JUDGED: &str = "load.material.not_judged" => INFO;

    // ── Drill gates ──────────────────────────────────────────────────────
    pub const DRILL_CHIP_WELDING: &str = "drill.chip_welding" => warn(Danger::Tool);
    pub const DRILL_PECK_ADEQUACY: &str = "drill.peck_adequacy" => warn(Danger::Tool);
    pub const DRILL_PLUNGE_FEED: &str = "drill.plunge_feed" => warn(Danger::Tool);
    /// The three drill gates inside their bounds. Each has its own id, as
    /// [`LOAD_DEPTH_WITHIN`] has: a gate that passes is not a warning.
    pub const DRILL_CHIP_WELDING_WITHIN: &str = "drill.chip_welding.within" => INFO;
    pub const DRILL_PECK_ADEQUACY_WITHIN: &str = "drill.peck_adequacy.within" => INFO;
    pub const DRILL_PLUNGE_FEED_WITHIN: &str = "drill.plunge_feed.within" => INFO;

    // ── Project verdicts ─────────────────────────────────────────────────
    pub const PROJECT_HOLDER_COLLISION: &str = "project.holder_collision" => warn(Danger::Machine);
    /// The holder/shank collision check could not answer for a toolpath.
    ///
    /// Deliberately NOT [`PROJECT_HOLDER_COLLISION`] (CMP-14): one rule says
    /// the toolpath collides, this one says nobody knows whether it does.
    /// Collapsing them into one id is the measured-zero-against-not-measured
    /// defect the `diagnostics/` contract names.
    pub const PROJECT_HOLDER_CHECK_FAILED: &str = "project.holder_check_failed" => warn(Danger::Machine);
    pub const PROJECT_RAPID_COLLISION: &str = "project.rapid_collision" => warn(Danger::Machine);
    /// K1: a move puts the tool (cutter, shank or holder) inside an obstacle
    /// of its setup: a fixture or a keep-out zone.
    pub const PROJECT_OBSTACLE_COLLISION: &str = "project.obstacle_collision" => warn(Danger::Machine);
    pub const PROJECT_PLUNGE_STRESS: &str = "project.plunge_stress" => warn(Danger::Tool);
    /// Much of the run time of an op cuts air. It costs time and damages
    /// nothing, so it informs only (contract K6, `project.air_cut`:
    /// `planning/feeds_contract_2026-11-03/PLAN.md`).
    pub const PROJECT_AIR_CUT_HIGH: &str = "project.air_cut_high" => INFO;
    pub const PROJECT_GENERATED_EMPTY: &str = "project.generated_empty" => warn(Danger::Part);
    /// The stock's alignment pins do not key the flip a setup is programmed
    /// for (CMP-27). The judgement lives in
    /// [`crate::compute::alignment_pins::validate_pins_for_flip`]; this is the
    /// id it reaches every surface under.
    pub const PROJECT_ALIGNMENT_PINS_UNKEYED: &str = "project.alignment_pins_unkeyed" => warn(Danger::Part);
    /// A pin-drill operation drills the dowel holes, and another operation
    /// drills a hole at a stock pin too (P8). The judgement lives in
    /// [`crate::compute::alignment_pins::hole_source_findings`].
    pub const PROJECT_PIN_HOLES_DRILLED_TWICE: &str = "project.pin_holes_drilled_twice" => warn(Danger::Part);
    /// A drill operation drills holes of a pin diameter that are not at a
    /// stock pin (P8). Same judgement as [`PROJECT_PIN_HOLES_DRILLED_TWICE`].
    pub const PROJECT_DOWEL_HOLES_DISAGREE: &str = "project.dowel_holes_disagree" => warn(Danger::Part);
    /// A stock pin leaves less than `PIN_WALL_MM` of material to the stock
    /// edge, the part, a keep-out zone or a fixture, or cuts into it (P6). The
    /// judgement lives in [`crate::compute::alignment_pins::pin_wall_findings`].
    pub const PROJECT_PIN_WALL_THIN: &str = "project.pin_wall_thin" => warn(Danger::Part);
    /// A stock pin differs in diameter from the tool that drills the pin holes
    /// (P6). The judgement lives in
    /// [`crate::compute::alignment_pins::pin_tool_findings`].
    pub const PROJECT_PIN_TOOL_MISMATCH: &str = "project.pin_tool_mismatch" => warn(Danger::Part);
    /// H1: a toolpath states a dust shoe gap below the gap the shoe solver
    /// needs (`compute::shoe`). Caution: the check reads the stated gap, so the
    /// simulation reports the strike.
    pub const PROJECT_SHOE_GAP_TOO_LOW: &str = "project.shoe_gap_too_low" => warn(Danger::Machine);
    /// A gate declined to produce a verdict because the metric it reads is not
    /// measurable on this trace (Checkpoint D Q2 — [`crate::stock::sim_measurability`]).
    /// Carries `DiagnosticState::NotApplicable`: it is not a warning about the
    /// toolpath, it is a statement about the simulation.
    pub const PROJECT_MEASURABILITY_ABSTAINED: &str = "project.measurability_abstained" => INFO;
    /// Feeds contract P18 item 4b (lead ruling 2026-11-07). The simulation
    /// cell is wider than half the stepover of a toolpath, so the gates
    /// cannot grade its width (a grid does not resolve a width below 2
    /// cells). An a-priori finding: it reads the cell and the stepover, not a
    /// trace, and it never refuses. The derivation and its two neighbours are
    /// in `session::compute::diagnostics::CellStepoverBound`.
    pub const PROJECT_SIM_CELL_ABOVE_HALF_STEPOVER: &str = "project.sim_cell_above_half_stepover" => INFO;
    /// Row 5d: rapids beside a wall that the simulation cell cannot decide.
    pub const PROJECT_RAPID_RIM_UNDECIDED: &str = "project.rapid_rim_undecided" => INFO;
    /// R-12 (census §6.4). A pass is cutting through material an upstream
    /// operation left standing. The actionable half of the "Rivers B4"
    /// investigation: the simulator's reading was correct all along, and what
    /// was missing was anyone saying what it meant. G-OVERCUTREF (2026-10-12): a
    /// stepped op is read against its commanded step plus one cell, and a
    /// surface-following op against its own median bite
    /// (`stock::sim_triage::standing_material_finding`).
    pub const PROJECT_CROSSES_STANDING_MATERIAL: &str = "project.crosses_standing_material" => warn(Danger::Part);
    /// G-ENTRYLOAD (2026-08-23). A pass's ENTRY motion removes multiples of what
    /// the pass itself takes in steady cutting. The three load gates
    /// (chipload/deflection/power) filter their populations to steady-state
    /// samples and drop entry spans wholesale — correctly, but that left entry
    /// motion with no grader at all, and a pure-vertical entry's removal lands on
    /// `plunge_descent_mm`, which the crosses-standing rule above does not read.
    /// See [`crate::stock::sim_triage::entry_load_observation`].
    pub const PROJECT_ENTRY_LOAD: &str = "project.entry_load" => warn(Danger::Tool);
    /// CONTRACT K2b (feeds contract P5, ruling Q6). The operator's point (a
    /// stated depth and width, or a pick) sits outside the safe envelope of
    /// the op: it crosses a limit (flute guard, deflection, power, slot,
    /// rigidity, ...). The text names the binding `LimitKind` and the
    /// margin. A warning: the program never refuses the job. `Danger::Tool`,
    /// because each limit of the envelope protects the tool (its flute
    /// length, its bend, its load); the spindle power limit protects the
    /// tool from a stall too, and the export names it either way.
    pub const PROJECT_OUTSIDE_ENVELOPE: &str = "project.outside_envelope" => warn(Danger::Tool);
    /// K7 (feeds contract P9): a fresh simulation measured a cutting
    /// sample outside a ceiling of the K2b envelope. The text names the
    /// binding limit. A warning (ruling Q6); Suggest never reads it (Q5).
    pub const PROJECT_SIM_OUTSIDE_ENVELOPE: &str = "project.sim_outside_envelope" => warn(Danger::Tool);
    /// G-LINKPLOUGH (W1.1b, 2026-10-14). A fed LINK (`MoveIntent::Linking`)
    /// removes stock the planner meant it to cross in air or on cut ground, more
    /// than the pass itself takes. Before this rule nothing read a fed link
    /// against the stock: the rapid check reads rapids only and the holder check
    /// reads the model only. See
    /// [`crate::stock::sim_triage::link_cut_observation`].
    pub const PROJECT_LINK_CUTS_STOCK: &str = "project.link_cuts_stock" => warn(Danger::Tool);
    /// G-ROUGHCOV / G-THINSTAND (2026-10-23). A 3D Rough leaves islands of
    /// material that stand more than its stock to leave plus one cell above
    /// its own target (the floor its plan can reach with its tool, stock to
    /// leave included), read on the op's checkpoint stock. Each island
    /// carries its area, height, width and whether it touches a wall. See
    /// [`crate::stock::standing_islands::measure_rough_coverage`].
    pub const PROJECT_ROUGH_LEAVES_ISLANDS: &str = "project.rough_leaves_islands" => warn(Danger::Part);
    /// Row 34, stage 2 (2026-12-28). Wood that is more than 1.5 mm tall and
    /// less than 2 mm wide stands on the last stock of a setup. It can break
    /// or vibrate. The finding has the scope of the setup and names no
    /// operation as the cause. A cell too wide to show such wood gives the
    /// same id with the state `NotApplicable`: a note, never a zero. See
    /// [`crate::stock::standing_islands::measure_thin_wood`].
    pub const PROJECT_THIN_WOOD_STAYS: &str = "project.thin_wood_stays" => warn(Danger::Part);
    /// Phase 4 (2026-09-07). The plunge-class BACKSTOP: a vertical-dominant fed
    /// descent in the EMITTED motion runs faster in Z than the operation's own
    /// `plunge_rate`. Measured by [`crate::machine::kinematic_utilization`] on the stored
    /// moves after the machine's rate clamp, for every tool and every operation
    /// family — not on the plan, and not on a configured number.
    ///
    /// Complementary to [`PROJECT_PLUNGE_STRESS`], which is a STATIC check: it
    /// compares the CONFIGURED `plunge_rate` against a ball-tip safety cap and
    /// excludes flat and V tools. The two never overlap. A flat endmill whose
    /// generator emits an untagged vertical descent at the lateral band feed is
    /// invisible to the static rule and visible to this one.
    ///
    /// NON-BLOCKING by design: `fix: None`, and no finding refuses an export.
    /// Only the simulation triage makes this finding. The export walk reads the
    /// diagnosis of each op and the project findings, not the triage, so the
    /// G-code header does not name it. It sits in the `actions` list beside [`PROJECT_ENTRY_LOAD`], and after the Phase 3
    /// generator fix it should be silent on the shipped fixtures — a monitor that
    /// speaks the day a generator regresses.
    pub const PROJECT_PLUNGE_CLASS_LOAD: &str = "project.plunge_class_load" => warn(Danger::Tool);
    /// Operator ruling 2026-10-15. After a simulation, a rest operation takes
    /// longer than the same operation on fresh stock (its fresh twin, generated
    /// on request by `ProjectSession::compare_rest_with_fresh`: one cycle-time
    /// model, commanded feeds). Only a comparison that is still current reports.
    /// Rest can take longer for a real reason (small islands need their own
    /// entries and rapids), so this is INFORMATIONAL: it names both times, and
    /// the operator decides.
    pub const PROJECT_REST_SLOWER_THAN_FRESH: &str = "project.rest_slower_than_fresh" => INFO;
    /// Phase 4 (2026-09-07). The two-sided kinematic reading for one toolpath:
    /// what fraction of the commanded feed the machine actually achieves, which
    /// constraint binds each move (feed / accel / per-axis rate / junction), and
    /// the headroom a constant-chipload feed rise would release.
    ///
    /// INFORMATIONAL. It carries no threshold and no verdict — it answers "how
    /// hard is the machine working, and where is the headroom" for an operator
    /// who otherwise has to hand-analyse an exported `.nc`.
    pub(crate) const PROJECT_KINEMATIC_UTILIZATION: &str = "project.kinematic_utilization" => INFO;

    // ── Feeds calculator warnings ───────────────────────────────────────
    pub const FEEDS_FEED_CLAMPED: &str = "feeds.feed_clamped" => INFO;
    pub const FEEDS_POWER_LIMITED: &str = "feeds.power_limited" => warn(Danger::Part);
    /// The power ladder made the cut smaller so it would fit the spindle.
    /// Distinct from [`FEEDS_POWER_LIMITED`]: this one says the engine CHANGED
    /// the cut, and both fire together when the change was not enough.
    pub const FEEDS_POWER_LADDER_REDUCED_CUT: &str = "feeds.power_ladder_reduced_cut" => warn(Danger::Part);
    pub const FEEDS_SHANK_TOO_LARGE: &str = "feeds.shank_too_large" => warn(Danger::Tool);
    pub const FEEDS_DOC_EXCEEDS_FLUTE: &str = "feeds.doc_exceeds_flute" => warn(Danger::Tool);
    pub const FEEDS_SCALLOP_INVALID: &str = "feeds.scallop_invalid" => warn(Danger::Part);
    /// The commanded advance per tooth is below the rubbing floor. The engine
    /// does not raise the feed (ruling R4 WP2a, 2026-09-23). Until then the id
    /// was `feeds.chipload_clamped_to_floor`.
    pub const FEEDS_CHIPLOAD_BELOW_FLOOR: &str = "feeds.chipload_below_floor" => warn(Danger::Part);
    /// The long-tool (L/D) share lowered the load target, a repo rule with no
    /// source (ruling R4 WP1, 2026-09-23; a load share since Q7, 2026-09-24).
    /// Info: the record of the share; the feed does not take it.
    pub const FEEDS_LONG_TOOL_DERATE: &str = "feeds.long_tool_derate" => INFO;
    /// The machine cutting-feed ceiling bound, and the RPM came down to hold
    /// the chipload (ruling R4 Q10, 2026-09-24). Info.
    pub const FEEDS_RPM_LOWERED_FOR_CEILING: &str = "feeds.rpm_lowered_for_ceiling" => INFO;
    /// Row 15c (operator decision 2026-12-26): the op runs at an RPM above the
    /// ceiling that the project states (`[job.post] spindle_rpm_ceiling`). The
    /// op keeps its RPM, and the program is written with this warning.
    pub const FEEDS_RPM_ABOVE_STATED_CEILING: &str = "feeds.rpm_above_stated_ceiling" => warn(Danger::Tool);
    pub const FEEDS_DRILL_FEED_CLAMPED_TO_ENVELOPE: &str = "feeds.drill_feed_clamped_to_envelope" => warn(Danger::Part);
    /// P20b: the machine Z axis rate capped the drill feed, and the RPM
    /// followed down to hold the chip. Info.
    pub const FEEDS_DRILL_FEED_AT_Z_AXIS_RATE: &str = "feeds.drill_feed_at_z_axis_rate" => INFO;
    pub const FEEDS_VENDOR_ROW_PUBLISHES_NO_CHIPLOAD: &str =
        "feeds.vendor_row_publishes_no_chipload" => INFO;
    pub const FEEDS_NO_VENDOR_ROWS_FOR_ROUTED_OPERATION: &str =
        "feeds.no_vendor_rows_for_routed_operation" => warn(Danger::Part);
    /// Feeds contract P13 item 4 (law B): a flat end mill on a finish or
    /// trace op found no (Pocket, Roughing) row of its own tool and
    /// material; the chip is the machine formula (D7: warn, never refuse).
    pub const FEEDS_FORMULA_CHIP_NO_PRINTED_ROW: &str =
        "feeds.formula_chip_no_printed_row" => warn(Danger::Part);
    /// The depth per pass is above 3 x D, past the published de-rate table.
    /// The de-rate holds the last printed point, 0.50 (feeds matrix R3).
    pub const FEEDS_DEPTH_BEYOND_PUBLISHED_TABLE: &str = "feeds.depth_beyond_published_table" => warn(Danger::Part);
    /// Feeds contract P16 (review D7): the op follows a surface at an offset
    /// (Project Curve), so the depth into the stock is known after the
    /// simulation. Suggest gives no power and no deflection figure; the
    /// post-sim gates judge the depth, the power and the deflection. Info:
    /// the gates give the verdict.
    pub const FEEDS_DEPTH_AFTER_SIMULATION: &str = "feeds.depth_after_simulation" => INFO;
    /// Feeds contract P16 (operator ruling D9): the machine states no
    /// cutting-feed cap, so the travel rate bounds the cut, and it bound
    /// this cut. Info: the cut ships (Q6); the operator states the cap.
    pub const FEEDS_CUTTING_CAP_UNSTATED: &str = "feeds.cutting_cap_unstated" => INFO;

    // ── Pre-sim heuristic hints (superseded by load gates) ───────────────
    pub const FEEDS_FEED_VS_LUT_HIGH: &str = "feeds.feed_vs_lut.high" => INFO;
    pub const FEEDS_FEED_VS_LUT_LOW: &str = "feeds.feed_vs_lut.low" => INFO;
    pub const FEEDS_STEPOVER_VS_LUT: &str = "feeds.stepover_vs_lut" => INFO;
    pub const FEEDS_DPP_VS_LUT: &str = "feeds.dpp_vs_lut" => INFO;

    // ── Static geometric / tool-op checks ────────────────────────────────
    pub const GEOM_STEPOVER_EXCEEDS_DIAMETER: &str = "geom.stepover_exceeds_diameter" => warn(Danger::Tool);
    pub const GEOM_DPP_EXCEEDS_CUTTING_LENGTH: &str = "geom.dpp_exceeds_cutting_length" => warn(Danger::Tool);
    pub const GEOM_BOTTOM_ABOVE_TOP_Z: &str = "geom.bottom_above_top_z" => warn(Danger::Machine);
    pub const GEOM_FEED_Z_BELOW_TOP_Z: &str = "geom.feed_z_below_top_z" => warn(Danger::Machine);
    pub const GEOM_RETRACT_Z_BELOW_FEED_Z: &str = "geom.retract_z_below_feed_z" => warn(Danger::Machine);
    pub const GEOM_CLEARANCE_Z_BELOW_RETRACT_Z: &str = "geom.clearance_z_below_retract_z" => warn(Danger::Machine);
    /// F033: the retract plane is below the anchored Top Z, so the rapids
    /// within the operation go through the material. K6: a Machine warning
    /// on the edit, generation and export (it refused before P2).
    pub const GEOM_RETRACT_Z_BELOW_TOP_Z: &str = "geom.retract_z_below_top_z" => warn(Danger::Machine);
    pub const GEOM_PLUNGE_EXCEEDS_FEED: &str = "geom.plunge_exceeds_feed" => warn(Danger::Part);

    /// A 2.5D operation's own depth dial puts its cut floor below the bottom of
    /// the stock: the tool goes through the board and into whatever holds it.
    ///
    /// Read from EMITTED motion only — the operation's depth from the resolved
    /// Top Z, or the resolved floor of an `OpFloor` op (P3.2). A pinned Bottom Z
    /// is deliberately not part of this rule; for every operation the rule
    /// applies to, the pin reaches no motion or refuses
    /// (`Capabilities::floor_owner`, F1.19).
    ///
    /// The string matches the GUI-side rule F1.6 shipped
    /// (`ui/properties/operations/mod.rs`), so the switchover is a deletion there
    /// rather than a rename for the operator.
    pub const GEOM_DEPTH_BEYOND_STOCK: &str = "geom.depth_beyond_stock" => warn(Danger::Part);
    /// A ring cascade hit its cap and left the middle of a region uncut.
    /// Sim-independent: measured during generation, not from a dexel run.
    pub const GEOM_STANDING_MATERIAL: &str = "geom.standing_material" => warn(Danger::Part);
    /// A planned finish band emitted no cutting because height resolution
    /// clipped its Z range away — an unmachined feature. Sim-independent:
    /// measured at generation, and invisible to a dexel run because the
    /// toolpath never attempted the cut.
    pub const GEOM_UNMACHINED_BAND: &str = "geom.unmachined_band" => warn(Danger::Part);
    /// A planned finish band's Z ladder was SHORTENED by height resolution but
    /// it still cut — the feature is PARTLY machined (C8). The quiet sibling of
    /// [`GEOM_UNMACHINED_BAND`]; the two are disjoint by construction, so a
    /// region reports as at most one of them. Sim-independent for the same
    /// reason: the levels that were never laddered leave no trace in a cut
    /// record.
    pub const GEOM_CLIPPED_BAND: &str = "geom.clipped_band" => INFO;
    /// A valley centreline runs over material the cutter cannot physically
    /// reach: it wedges on the walls and floats above the floor. Also
    /// sim-independent — the emitted path is exactly what a simulation would
    /// execute; the residual is what nothing ever asked for.
    pub const GEOM_TIP_FLOAT: &str = "geom.tip_float" => warn(Danger::Part);
    /// A loaded project still sets a RETIRED dial at a non-default value: the
    /// field is deserialized so the project loads unchanged, but nothing reads
    /// it any more, so the number the operator tuned is not steering anything.
    /// A ramp-finish descent was RAISED because the cutter could not hold the
    /// commanded depth there — material the pass intended to remove and did not.
    /// Sim-independent: the emitted path is exactly what a simulation would
    /// execute, so a dexel run sees a clean pass and nothing else records that
    /// the descent was truncated.
    pub const GEOM_RAMP_REACH_CLAMP: &str = "geom.ramp_reach_clamp" => warn(Danger::Part);
    /// A4 (Checkpoint E): a rest pass whose emitted cutting geometry never gets
    /// under the reference stock it was planned against — it will remove nothing,
    /// at full price in motion. Sim-independent: measured at generation against
    /// the prior stock snapshot, which is the only place both halves (the
    /// reference and the territory) are in scope at once.
    ///
    /// A REPORT, not a refusal. An operator may legitimately want a pass that
    /// finds nothing; what is not acceptable is nothing saying so.
    pub const GEOM_ZERO_REMOVAL: &str = "geom.zero_removal" => warn(Danger::Part);
    /// W6.5: a projected curve cuts deeper than its commanded depth.
    pub const GEOM_BURIED_CURVE: &str = "geom.buried_curve" => INFO;
    /// P1 (geometry selection): a closed-region op left open paths of the
    /// drawing out. It cut the closed loops; the open paths are not cut.
    /// P3.7: also a face at the top under "each picked face" (no material
    /// to cut); the op cut the other faces. G-HEADERWARN: also a hole of a
    /// Drill with no stock over it. G-BOUNDARYHOLE: also a hole outside the
    /// machining boundary. G-BOREPART: also a hole of a Bore that the
    /// boundary cuts in part.
    pub const GEOM_SELECTION_NOTE: &str = "geom.selection_note" => warn(Danger::Part);
    /// G-HEADERWARN (C-6): the obstacle step lifted the tool over an obstacle
    /// where the op cuts. The program leaves that wood, or does not drill
    /// that hole.
    pub const GEOM_OBSTACLE_REMOVED_CUT: &str = "geom.obstacle_removed_cut" => warn(Danger::Part);
    /// P5 (S12): the sides of a Profile loop hold fewer tabs than asked, or an
    /// open path takes none (P6.3). The part can come loose.
    pub const GEOM_TAB_PLACEMENT: &str = "geom.tab_placement" => warn(Danger::Part);
    /// P5 (S12): a Profile loop with no straight side for a tab (a circle)
    /// took all its tabs, spaced evenly by length.
    pub const GEOM_TAB_EVEN_SPACING: &str = "geom.tab_even_spacing" => INFO;
    /// P35 D (lead ruling 2026-11-16), B-1: the offset of a Profile loop (the
    /// tool radius, the radial stock to leave or the two together) gives more
    /// than one ring. The op cuts each ring; the narrow parts of the loop
    /// between the rings are not cut.
    pub const GEOM_PROFILE_LOOP_SPLIT: &str = "geom.profile_loop_split" => warn(Danger::Part);
    /// P35 G (operator ruling 2026-11-16): a Project Curve with
    /// `keep_within_flute_length` lifted samples, so the cut is shallower
    /// than asked there.
    pub const GEOM_LIFTED_WITHIN_FLUTE: &str = "geom.lifted_within_flute" => warn(Danger::Part);
    /// Checkpoint C (Q1 / D-2): a 2D offset call inside this generation FAILED —
    /// `cavalier_contours` panicked and was contained, or one of the offset
    /// module's own input guards refused the ring — rather than collapsing.
    /// Sim-independent: the emitted path is exactly what a simulation would
    /// execute, and the geometry the failed offset would have produced simply
    /// is not in it, so a dexel run sees a clean, shorter pass and nothing else
    /// records that a bound went missing.
    ///
    /// A REPORT, not a refusal, everywhere except the boundary-containment layer
    /// (`GEOM_BOUNDARY_CLIP_DROPPED`'s neighbour case), where the same failure
    /// stops the generate instead.
    pub const GEOM_OFFSET_LIBRARY_FAILURE: &str = "geom.offset_library_failure" => warn(Danger::Part);
    /// Checkpoint C (Q2 / D-3a option b): a machining-boundary containment was
    /// requested, its offset collapsed to nothing, and the toolpath was therefore
    /// emitted with NO boundary clip at all — not with a smaller one. Usually
    /// benign (the tool is wider than the region it was told to stay inside), and
    /// deliberately still a pass-through rather than a refusal, because deleting
    /// the path instead would break the case the contract was written for. What
    /// it is not is silent any more.
    pub const GEOM_BOUNDARY_CLIP_DROPPED: &str = "geom.boundary_clip_dropped" => warn(Danger::Part);
    /// R4 (Corne case, 2026-09-18): the waterline's Z ladder asked for at least
    /// one level at or below the stock bottom, and the ladder builder DROPPED
    /// it. A level at the stock bottom cuts the bed by definition; the as-found
    /// Corne waterline had one level at `-1.37`, below the whole part, and the
    /// simulation read an 18.5 mm bite through Z 0. The dropped levels are not
    /// cut; the finding says so, and names the stock bottom the ladder floored at.
    pub const GEOM_WATERLINE_LEVELS_BELOW_STOCK: &str = "geom.waterline_levels_below_stock" => warn(Danger::Part);
    /// R3 (Corne case, 2026-09-18): fewer than two waterline levels reached the
    /// cutter, so the operation cut nothing between its top and bottom. The
    /// empty gate cannot raise this: `Waterline` is a feature-selective
    /// exemption there ("a model with no steep walls legitimately yields
    /// nothing"), so a one-level or empty ladder passed as a legitimate empty.
    pub const GEOM_WATERLINE_LADDER_EMPTY: &str = "geom.waterline_ladder_empty" => warn(Danger::Part);
    /// W4 (D69 §4, operator ruling 2026-10-28): the Waterline cuts a through
    /// part (its model bottom is at the stock bottom), and no tabbed Profile
    /// follows it in the setup, so the job does not hold the part at the
    /// end. The fix is a tabbed Profile on the outline after the Waterline.
    pub const GEOM_WATERLINE_PART_UNHELD: &str = "geom.waterline_part_unheld" => warn(Danger::Part);
    /// F3 (2026-08-23): a rest-region extraction produced more islands than
    /// `region_mask::MAX_REST_REGIONS` and the list was TRUNCATED to the largest
    /// 64 by area. Every dropped island is territory a `DerivedRestRegions`
    /// consumer will never be allowed to cut, and until this existed the only
    /// trace was a `tracing::warn!` in a process that usually installs no
    /// subscriber.
    ///
    /// A REPORT, not a refusal: the cap is a deliberate anti-sliver-storm guard
    /// and the kept regions are real. What it is not, any more, is silent.
    pub const GEOM_REGION_CAP_TRUNCATED: &str = "geom.region_cap_truncated" => warn(Danger::Part);
    /// G-RESTLEVELS: a 2.5D rest operation could not clip its levels to the
    /// machined stock, so it cut the whole outline at every level. A REPORT:
    /// the fallback cuts more, never less.
    pub const GEOM_REST_LEVELS_FALLBACK: &str = "geom.rest_levels_fallback" => warn(Danger::Part);
    /// P37, P44: at the end of its plan the tool of a 3D Rough fits and
    /// stock still stands at one place or more that has a drop record (a
    /// cut shorter than the cut-length dial, a piece with no geodesic
    /// field, the one-pass hold); the text names each such place and sums
    /// the places with no record, which do not raise it alone. A REPORT:
    /// the op does not know what a later toolpath cuts.
    pub const GEOM_ROUGH_LEFT_STOCK: &str = "geom.rough_left_stock" => warn(Danger::Part);
    /// An operation sized an offset stepover from the canonical reach policy
    /// rather than from any dial, and the value differs from the envelope-scaled
    /// number that used to be used there. Report-only: it says which number is
    /// steering a fan the operator cannot otherwise see.
    pub const CONFIG_DERIVED_STEPOVER: &str = "config.derived_stepover" => INFO;
    /// A/M6: which rest reference a claims/rest pipeline resolved to, and
    /// whether that was pinned or derived from what was in scope. The dial is
    /// three-valued (`auto` derives), so the resolved answer appears in no
    /// config field; and picking the analytic reference over a real machined
    /// prior makes a rest pass re-cut the whole part while looking plausible.
    pub const CONFIG_CLAIMS_REFERENCE: &str = "config.claims_reference" => warn(Danger::Part);
    /// F4 (2026-08-23): a rest-CLAIMS dial (`min_rest_depth_mm`,
    /// `claims_reference`) is set away from its default on a `UnifiedFinish`
    /// whose own configuration never applies it — `territory_clip` is off, so the
    /// S4 mask-AND that is those numbers' only consumer never runs. Measured on
    /// the T4 two-tier arm: moving `min_rest_depth_mm` 0.03 → 0.05 produced a
    /// BYTE-IDENTICAL toolpath, so the "rest tier" was a full-board finish
    /// wearing a rest pass's parameters.
    ///
    /// A REPORT, not a fix and not a refusal: applying the dial would silently
    /// re-cut every shipped project that carries one, and refusing would black
    /// them out. The geometry is untouched; what changes is that somebody says so.
    pub const CONFIG_INERT_CLAIMS_DIAL: &str = "config.inert_claims_dial" => warn(Danger::Part);

    // ── Tool / operation compatibility ───────────────────────────────────
    /// W2.2: the operation's registry row refuses the tool kind
    /// (`tool_constraints`) and the generator can still compute with the
    /// tool. The message is the registry's refusal text. K6 (decision E1):
    /// a Part warning (`Critical`); the op generates.
    pub const COMPAT_TOOL_KIND_REFUSED: &str = "compat.tool_kind_refused" => warn(Danger::Part);
    /// Feeds contract P14 (review M7): the generator cannot compute with
    /// the tool kind (the V-bit ops read the V angle;
    /// `OperationType::tool_cannot_compute`). A missing input, so the row
    /// kind alone stops generation, as the prologue does. The message is the
    /// registry's refusal text.
    pub const COMPAT_TOOL_KIND_CANNOT_COMPUTE: &str =
        "compat.tool_kind_cannot_compute" => NOT_READY;
    pub const COMPAT_BALL_NOSE_FLAT_CLEARING: &str = "compat.ball_nose_on_flat_clearing" => INFO;
    /// A Project Curve set to Point projection. The tool tip follows the
    /// surface Z under the curve and the tool body is not tested against the
    /// surface. A deliberate operator choice, so the finding is a caution.
    pub const COMPAT_PROJECT_CURVE_POINT_PROJECTION: &str = "compat.project_curve_point_projection" => warn(Danger::Part);

    // ── Tool definition ──────────────────────────────────────────────────
    /// A size token in the tool NAME that clearly names the tip ("R1.0mm",
    /// "2mm tip", a first "Ø6") disagrees with the tool's `diameter`. The
    /// motivating case: "Tapered Ball 2mm tip / 7° / 6mm shank" with
    /// `diameter = 1.0`. Info tier and advisory: names are free text, so no
    /// surface refuses on it. One finding per tool, `Scope::Tool`.
    pub const TOOL_NAME_SIZE_MISMATCH: &str = "tool.name_size_mismatch" => INFO;
    /// FC0 item 7 (decision D4 = warn, ruling Q6): the stick-out is shorter
    /// than the flute (`ToolConfig::stickout_shorter_than_flute`). A real
    /// set-up, so no door refuses it. Caution tier, one finding per tool,
    /// `Scope::Tool`.
    pub const TOOL_STICKOUT_SHORTER_THAN_FLUTE: &str = "tool.stickout_shorter_than_flute" => warn(Danger::Tool);
    /// K3 + K6 (feeds contract P6, decision E5): a tool fact that the
    /// toolpath used is `Unknown`, so planning used the legacy loader
    /// default (`LEGACY_DEFAULT_*`). One finding per Unknown fact per
    /// toolpath, recorded in the lineage (`Lineage::of`): the flute length,
    /// the flute count, the stick-out, the shank diameter, and the taper
    /// half-angle of a tapered tool. A warning, not a refusal (ruling Q6).
    pub const TOOL_FACT_UNKNOWN: &str = "tool.fact_unknown" => warn(Danger::Tool);
    /// K5 ReachFlute (feeds contract P7): the cut goes deeper below the top
    /// than the flute length. The text names the flute, how it is known and
    /// the depth. A warning (ruling Q6).
    pub const TOOL_REACH_PAST_FLUTE: &str = "tool.reach_past_flute" => warn(Danger::Tool);
    /// K5 ReachHolder (feeds contract P7): the cut goes as deep below the
    /// top as the stickout, so the holder face may reach the stock. Equality
    /// warns. Measured by the stock box, so it can over-read where an
    /// earlier op removed the material: a Tool warning, no confirm click
    /// (lead decision). The simulation holder walk measures what touched.
    pub const TOOL_REACH_TO_HOLDER: &str = "tool.reach_to_holder" => warn(Danger::Tool);
    /// K5 ReachFlute, the simulation stage (feeds contract P7 commit B):
    /// the simulation measured wood over the tool tip above the flute
    /// length (`SimulationResult::flute_overreach`). It supersedes the
    /// pre-simulation `tool.reach_past_flute`. A warning (ruling Q6).
    pub const TOOL_FLUTE_OVERREACH: &str = "tool.flute_overreach" => warn(Danger::Tool);
    /// K5 ReachFlute, the simulation stage: a fresh simulation measured no
    /// wood over the tip above the flute (measured clean). It supersedes
    /// the pre-simulation `tool.reach_past_flute`, which reads the stock
    /// box and can over-read where an earlier op removed the material.
    pub const TOOL_FLUTE_REACH_WITHIN: &str = "tool.flute_reach_within" => INFO;
    /// K5 VTipFlat (feeds contract P7): the cone height of the stated flat
    /// tip of a V-bit disagrees with the flute length. A V-bit only. A
    /// warning (ruling Q6).
    pub const TOOL_V_TIP_UNMODELLED: &str = "tool.v_tip_unmodelled" => warn(Danger::Part);

    // ── Surface quality / cycle-time hints ───────────────────────────────
    /// P13c (lead fix B): a stepover past the corner-coverage bound
    /// `(1 + 1/sqrt 2) r` (`feeds::force_budget::corner_coverage_width_factor`)
    /// leaves uncut material in a sharp offset corner. Was
    /// `quality.stepover_over_80_pct_diameter` at a typed 0.8 D (break).
    pub const QUALITY_STEPOVER_OVER_CORNER_COVERAGE: &str = "quality.stepover_over_corner_coverage" => INFO;
    pub const QUALITY_FINISH_STEPOVER_OVER_50_PCT: &str = "quality.finish_stepover_over_50_pct" => INFO;
    pub const QUALITY_BALL_SCALLOP_HEIGHT: &str = "quality.ball_scallop_height" => INFO;
    pub const EFFICIENCY_VERY_FINE_STEPOVER: &str = "efficiency.very_fine_stepover" => INFO;

    // ── Workflow / state ─────────────────────────────────────────────────
    // (Workflow-only diagnostic — emitted by the GUI consumer for the
    // auto-regen notice and other workflow notices. Other "state"
    // adapter outputs piggy-back on the existing load-gate ids with
    // `state: NeedsSimulation`.)
    //
    // NB: the load adapter today wraps gate-specific ids with
    // `DiagnosticState::NeedsSimulation` / `StaleEvidence`, so there's
    // no separate `state.needs_simulation` rule. If we add one later,
    // declare it here.

    // ── Stale-default validator rules (one ID per rule_id) ──────────────
    pub const STALE_DROP_CUTTER_MIN_Z: &str = "stale.drop_cutter_min_z" => warn(Danger::Part);
    pub const STALE_TAPERED_BALL_PLUNGE: &str = "stale.tapered_ball_plunge" => warn(Danger::Tool);
    pub const STALE_WOOD_ADAPTIVE_STEPOVER: &str = "stale.wood_adaptive_stepover" => warn(Danger::Part);
    pub const STALE_PROJECT_CURVE_TIP_ABOVE_SURFACE: &str = "stale.project_curve_tip_above_surface" => warn(Danger::Part);

    // ── Op-precondition rules (F-015) ────────────────────────────────────
    //
    // Generate-time errors lifted into static validation so the user sees
    // the problem on the Params tab before clicking Generate. Each rule
    // mirrors a runtime check that previously bubbled up as a generation
    // error.
    pub const PRECOND_DRILL_NO_HOLES: &str = "precondition.drill_no_holes" => NOT_READY;
    pub const PRECOND_ALIGNMENT_PIN_DRILL_NO_HOLES: &str =
        "precondition.alignment_pin_drill_no_holes" => NOT_READY;
    /// Geometry selection P2.4: the selection of an op that is not a drill
    /// refuses (`SelectionRefusal`: the item, the cause and the fix), so
    /// generation will refuse. A drill op states the same refusal under its
    /// own no-holes id.
    pub const PRECOND_SELECTION_REFUSED: &str = "precondition.selection_refused" => NOT_READY;
    /// W3h (operator ruling 2026-10-30): a new op starts with nothing
    /// selected. The selection of an op that is not a Pin Drill holds no
    /// rule and no pick, so generation will refuse until the operator
    /// picks. The face asks for the pick; it anchors to `selection`.
    pub const PRECOND_SELECTION_EMPTY: &str = "precondition.selection_empty" => NOT_READY;
    /// UX-1c (operator ruling 2026-10-22, SAFETY): a Chamfer, V-Carve,
    /// Inlay or Inlay Plug on fresh stock takes a face pick below the stock
    /// top. K6 (decision E1): a Part warning; the op generates and records
    /// the finding (`ToolpathStats::buried_face`).
    pub const PRECOND_BURIED_FACE: &str = "precondition.buried_face" => warn(Danger::Part);
    /// S11 (operator ruling 2026-10-23): a value with no derivation is not
    /// set (the floor, a depth of a drawing op, or the feeds of a tool with
    /// no feeds data), so generation will refuse. The message names each
    /// field and the fix.
    pub const PRECOND_NOT_SET: &str = "precondition.not_set" => NOT_READY;
    /// R2 (Fusion): the op has no tool (`ToolpathConfig::tool_id` is
    /// `None`), so generation will refuse (`SessionError::NoTool`). The
    /// message is the no-tool state ("No tool fits: needs a flat end mill")
    /// and the fix.
    pub const PRECOND_NO_TOOL: &str = "precondition.no_tool" => NOT_READY;
    /// UX-7b (operator rulings 2026-10-22, SAFETY): the emitted moves of a
    /// 2.5D op cut into the mesh of its own model
    /// (`compute::model_gouge`). Severe in severity; K6: the export warns
    /// on it while it stands (`Danger::Part`). B2: Caution when a 3D Rough cuts
    /// into its stock to leave only (`ModelGougeFinding::severity`).
    pub const SAFETY_CUTS_INTO_MODEL: &str = "safety.cuts_into_model" => warn(Danger::Part);
    /// G-CENTRECUT (SAFETY): an entry had to plunge a tool that does not
    /// cut at its centre straight into stock deeper than its blade
    /// protrusion (`Produced::non_centre_cutting_refusal`). Rows 16a and
    /// 16d: also the holes of a drill op, and the bored holes with a post
    /// under the core or with a helix that is too steep (`CoreDescent`).
    pub const SAFETY_NON_CENTRE_CUTTING_PLUNGE: &str = "safety.non_centre_cutting_plunge" => warn(Danger::Tool);
    /// G-CENTRECUT (SAFETY): the simulation shows wood under the centre core
    /// of a tool that does not cut at its centre, higher over the tip than
    /// the blade protrusion, on a fed move of any op (G-SIMCORE, P22-0b;
    /// `compute::simulate::non_centre_cutting_row`).
    pub const SAFETY_NON_CENTRE_CUTTING_DESCENT: &str = "safety.non_centre_cutting_descent" => warn(Danger::Tool);
    /// G-CENTRECUT (P22-0c-3): a fresh simulation measured no wood under the
    /// centre core higher than the blade protrusion (measured clean). With
    /// `safety.non_centre_cutting_descent` it is the one answer per move:
    /// both supersede the static `safety.non_centre_cutting_plunge`, which
    /// reads the planner stock over the whole entry disc.
    pub const SAFETY_NON_CENTRE_CUTTING_CLEAR: &str = "safety.non_centre_cutting_clear" => INFO;
    /// G-SIMCORE (P22-0b, SAFETY): a helix entry of a tool that does not cut
    /// at its centre had no room for the core floor (`r >= d_core / 2`), so
    /// the entry fell back to the ramp or the plunge (K5 rule `HelixCore`).
    pub const SAFETY_HELIX_INSIDE_CORE: &str = "safety.helix_inside_core" => warn(Danger::Tool);
    pub const PRECOND_PROJECT_CURVE_NO_CURVE: &str = "precondition.project_curve_no_curve" => NOT_READY;
    pub const PRECOND_PROJECT_CURVE_NO_SURFACE: &str = "precondition.project_curve_no_surface" => NOT_READY;

    // ── Cross-reference rules (F-023) ────────────────────────────────────
    //
    // Static checks that a toolpath's references (model, eventually
    // tool / setup) resolve against the current project. Fires before
    // generation time so the GUI banner *and* the MCP `diagnostic_delta`
    // envelope carry the same signal.
    pub const REF_MODEL_MISSING: &str = "ref.model_missing" => NOT_READY;

    // ── Export ───────────────────────────────────────────────────────────
    /// An enabled op has no current result, so the export leaves it out
    /// (G-EXPORTSKIP, G-STALEXPORT).
    pub const EXPORT_OP_LEFT_OUT: &str = "export.op_left_out" => warn(Danger::Part);
    /// G-NOTSIM (queue row 21): one or more emitted ops have no current
    /// simulation, so nothing checked their rapid moves, the holder and the
    /// cutting loads (`gcode::ExportWarning::not_simulated`, the one writer
    /// of the row). One warning per program. A warning, never a refusal.
    pub const EXPORT_NOT_SIMULATED: &str = "export.not_simulated" => warn(Danger::Machine);
    /// Review 2026-11-15 F4 (was P30-2 `export.stated_feed_over_limit`): an
    /// emitted op with no current measured verdict (no simulation that is
    /// fresh for it) has a stated row that exceeds with a gating tone,
    /// whatever the limit. One warning per op names the worst row and the
    /// count of the others. A warning, never a refusal.
    pub const EXPORT_STATED_CUT_OVER_LIMIT: &str = "export.stated_cut_over_limit" => warn(Danger::Tool);
    /// Operator ruling 2026-11-15 (feed modulation "on by default. but
    /// shown as a warn"): an emitted op holds a fed cutting move above the
    /// stated feed, or an entry above its stated plunge or ramp feed
    /// (`session::EmittedFeeds::above_stated_warning`, the one writer of
    /// the text). One warning per op. A warning, never a refusal.
    pub const EXPORT_FEED_ABOVE_STATED: &str = "export.feed_above_stated" => warn(Danger::Tool);
    /// P32 (lead rule 2026-11-15): the feed modulation held moves of an
    /// emitted op at the rubbing floor, above a load cap (spindle power,
    /// tool deflection): those moves did not meet their cap
    /// (`dressup::feed_modulation::HeldMoves::warning`, the one writer of
    /// the text). One warning per op. A warning, never a refusal.
    pub const EXPORT_FEED_HELD_AT_FLOOR: &str = "export.feed_held_at_floor" => warn(Danger::Tool);
}
