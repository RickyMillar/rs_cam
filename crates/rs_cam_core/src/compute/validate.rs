//! Load-time validator for stale defaults.
//!
//! Projects saved before a default-improvement landed carry the pre-change
//! values forever. This module flags known-stale patterns at project-load
//! time. Three rules carry an auto-fix; the Project Curve rule carries none
//! (P47). See
//! `planning/F5_FRESH_DEFAULTS_POLICY.md` (decision doc) and
//! `planning/P5_STALE_DEFAULTS_VALIDATOR_RCA.md`.
//!
//! The validator is **conservative**: each rule has a specific detection
//! pattern (e.g. `min_z <= -49.999` for B.1) and a targeted auto-fix that
//! sets one field to its post-improvement default. No full LUT re-derivation
//! — that would clobber user customisations.
//!
//! Initial rule library covers the three Wanaka findings:
//! - [`StaleDefaultRule::DropCutterMinZPreB1`] — B.1
//! - [`StaleDefaultRule::TaperedBallPlungePreFix2`] — Fix 2
//! - [`StaleDefaultRule::WoodAdaptiveStepoverPreFix1`] — Fix 1
//! - [`StaleDefaultRule::ProjectCurveTipAboveSurface`] — A1 (UX dial-in
//!   2026-05-20); P47 (2026-11-22): the condition is the sign rule of the
//!   op, the rule has no auto-fix
//!
//! # The library is CLOSED at four rules (CMP-25, 2026-09-18)
//!
//! "Adding a rule per future B-roadmap entry is the ongoing convention" was
//! the header's claim, and no rule has been added since 2026-05-20. A
//! convention nobody follows reads as a promise the module keeps, and the
//! consequence is live: an EMPTY result means "none of these four rules
//! fired", not "this project carries no stale defaults".
//!
//! A rule is not an engineer's to author. Three of the four name a dated
//! default change and the auto-fix that follows from it; the fourth states
//! where the Project Curve tip is and writes nothing. A fifth needs the
//! roadmap entry first. Read the four as a fixed list until one exists.
//!
//! Reach, 2026-09-18: `validate_stale_defaults` runs on the MCP project
//! summary (`rs_cam_viz/src/app/mcp/project.rs`) and on the CLI `project`
//! command, which carries the findings on `summary.json`.
//! `validate_one_toolpath` runs in the GUI properties panel, the core export
//! precondition and `diagnose_toolpath_with_trace`.

use crate::compute::catalog::OperationConfig;
use crate::compute::cutter::build_cutter;
use crate::compute::tool_config::ToolConfig;
use crate::feeds::ToolGeometryHint;
use crate::ids::ToolpathId;
use crate::material::Material;
use crate::ops::project_curve::{ProjectDirection, tip_depth_into_material_mm};
use crate::session::{ProjectSession, SetupEvalContext, ToolpathConfig};
use crate::tool::MillingCutter;
use crate::tool_load::plunge_stress::safe_plunge_cap_mm_min;
use serde::{Deserialize, Serialize};

/// Specific stale-default patterns the validator can detect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaleDefaultRule {
    /// `DropCutter::min_z <= -49.999` — Roadmap B.1 changed the default
    /// from `-50.0` to stock bottom. Pre-B.1 projects keep `-50.0`.
    DropCutterMinZPreB1,
    /// Ball or tapered-ball tool with plunge_rate above the
    /// `150 × tip_diameter_mm` cap. Fix 2 (commit c7d9dbc) added the
    /// cap to fresh LUT recommendations; pre-Fix-2 projects bypass it.
    TaperedBallPlungePreFix2,
    /// Wood-class material with flat tool on an Adaptive/Adaptive3d op,
    /// stepover below `0.15 × tool.diameter`. Fix 1 raised the wood
    /// adaptive `ae_factor` from 0.14 to 0.20 — pre-Fix-1 projects sit
    /// below.
    WoodAdaptiveStepoverPreFix1,
    /// P47: a Project Curve whose tip does not go into the material by
    /// the sign rule of the op
    /// (`ops::project_curve::tip_depth_into_material_mm`, the rule the
    /// kernel emits its Z by: it reads the direction and the Z flip of the
    /// setup). The tip is above the surface that it rides on. The finding
    /// states the tip position and the frame. It has no auto-fix: a sign
    /// flip of the depth can put the tip into the model.
    ProjectCurveTipAboveSurface,
}

impl StaleDefaultRule {
    pub fn id(self) -> &'static str {
        match self {
            Self::DropCutterMinZPreB1 => "drop_cutter_min_z_pre_b1",
            Self::TaperedBallPlungePreFix2 => "tapered_ball_plunge_pre_fix2",
            Self::WoodAdaptiveStepoverPreFix1 => "wood_adaptive_stepover_pre_fix1",
            Self::ProjectCurveTipAboveSurface => "project_curve_tip_above_surface",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::DropCutterMinZPreB1 => "Min Z is at an old default value",
            Self::TaperedBallPlungePreFix2 => "Plunge rate is too fast for a small ball nose",
            Self::WoodAdaptiveStepoverPreFix1 => {
                "Adaptive stepover is narrower than the target for wood"
            }
            Self::ProjectCurveTipAboveSurface => "Project Curve tip is above the surface",
        }
    }
}

/// One detected finding of the rule library. A rule with an auto-fix
/// states the value that the fix writes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaleDefault {
    pub rule_id: StaleDefaultRule,
    pub toolpath_id: ToolpathId,
    pub toolpath_name: String,
    /// Operator-facing one-line title.
    pub title: String,
    /// Operator-facing detail with the current value and, when the rule
    /// has an auto-fix, the proposed new value.
    pub detail: String,
    /// The value that the auto-fix writes. `None`: the rule has no
    /// auto-fix (P47: `ProjectCurveTipAboveSurface`).
    pub new_value: Option<f64>,
    /// The stored value that the rule read.
    pub current_value: f64,
}

/// Validate the session's toolpaths against the rule library. Returns one
/// `StaleDefault` per (toolpath, rule) match. Order is toolpath-then-rule.
pub fn validate_stale_defaults(session: &ProjectSession) -> Vec<StaleDefault> {
    let mut out = Vec::new();
    let stock = session.stock_config();
    let stock_bottom_z = compute_stock_bottom_z(session);
    for tc in session.toolpath_configs() {
        let tool = session.toolpath_tool(tc);
        out.extend(validate_one_toolpath(
            tc,
            tool,
            &stock.material,
            session.machine(),
            stock_bottom_z,
            &session.setup_context_of_toolpath(tc.id),
        ));
    }
    out
}

/// Validate a single toolpath against the rule library. Same rules as
/// [`validate_stale_defaults`] but takes the toolpath, tool, material,
/// and stock-bottom Z directly so a caller (e.g. the GUI
/// toolpath-properties panel) can run the same checks against in-flight
/// edits.
///
/// P47: `setup` is the context of the setup that holds the toolpath
/// (`ProjectSession::setup_context_of_toolpath`, the context that
/// generation builds). The Project Curve rule reads the Z frame from it.
pub fn validate_one_toolpath(
    tc: &ToolpathConfig,
    tool: Option<&ToolConfig>,
    material: &Material,
    machine: &crate::machine::MachineProfile,
    stock_bottom_z: f64,
    setup: &SetupEvalContext,
) -> Vec<StaleDefault> {
    let mut out = Vec::new();
    if let Some(d) = check_drop_cutter_min_z(tc, stock_bottom_z) {
        out.push(d);
    }
    if let Some(tool) = tool {
        if let Some(d) = check_tapered_ball_plunge(tc, tool) {
            out.push(d);
        }
        if let Some(d) = check_wood_adaptive_stepover(tc, tool, material, machine) {
            out.push(d);
        }
    }
    if let Some(d) = check_project_curve_tip(tc, setup) {
        out.push(d);
    }
    out
}

/// Apply the auto-fix's field change directly to an [`OperationConfig`].
/// A finding with no auto-fix (`new_value` is `None`) writes nothing.
///
/// A caller that holds the operation as a draft uses this function. An
/// example is the GUI toolpath-properties panel: it builds a transient
/// `ToolpathEntry` and writes it back to the session through
/// `ProjectSession::apply`. F126: no function writes the fix into a
/// session outside that door.
pub fn apply_stale_default_to_op(
    op: &mut OperationConfig,
    provenance: &mut crate::feeds::FeedsProvenance,
    defect: &StaleDefault,
) {
    let Some(new_value) = defect.new_value else {
        return;
    };
    match defect.rule_id {
        StaleDefaultRule::DropCutterMinZPreB1 => {
            if let OperationConfig::DropCutter(cfg) = op {
                cfg.min_z = new_value;
            }
        }
        StaleDefaultRule::TaperedBallPlungePreFix2 => {
            op.as_params_mut().set_plunge_rate(new_value);
            provenance.set(
                crate::feeds::FeedsField::PlungeRate,
                crate::feeds::ValueProvenance::auto_correct(),
            );
        }
        StaleDefaultRule::WoodAdaptiveStepoverPreFix1 => {
            op.as_params_mut().set_stepover(new_value);
            provenance.set(
                crate::feeds::FeedsField::Stepover,
                crate::feeds::ValueProvenance::auto_correct(),
            );
        }
        // P47: no auto-fix. A sign flip of the depth can put the tip into
        // the model.
        StaleDefaultRule::ProjectCurveTipAboveSurface => {}
    }
}

// ── Rule implementations ──────────────────────────────────────────────

fn check_drop_cutter_min_z(tc: &ToolpathConfig, stock_bottom_z: f64) -> Option<StaleDefault> {
    let OperationConfig::DropCutter(cfg) = &tc.operation else {
        return None;
    };
    // The pre-B.1 default was exactly -50.0; allow a tiny epsilon to
    // tolerate float round-trip through TOML/JSON.
    if cfg.min_z > -49.999 {
        return None;
    }
    Some(StaleDefault {
        rule_id: StaleDefaultRule::DropCutterMinZPreB1,
        toolpath_id: tc.id,
        toolpath_name: tc.name.clone(),
        title: StaleDefaultRule::DropCutterMinZPreB1.title().to_owned(),
        detail: format!(
            "Min Z is {:.3} mm, an old default value. Set it to the stock bottom \
             ({:.3} mm) so that a deeper model shows up in the cut.",
            cfg.min_z, stock_bottom_z
        ),
        new_value: Some(stock_bottom_z),
        current_value: cfg.min_z,
    })
}

fn check_tapered_ball_plunge(tc: &ToolpathConfig, tool: &ToolConfig) -> Option<StaleDefault> {
    // F029: a tool outside its domain builds no cutter, so no stale-default
    // rule reads it. The tool doors refuse such a tool before it gets here.
    let tool_def = build_cutter(tool).ok()?;
    let hint = tool_def.to_geometry_hint();
    if !matches!(
        hint,
        ToolGeometryHint::Ball | ToolGeometryHint::TaperedBall { .. }
    ) {
        return None;
    }
    let cap = safe_plunge_cap_mm_min(hint, tool_def.diameter())?;
    // S11: an unset plunge has no value to correct.
    let plunge = tc.operation.plunge_rate()?;
    if plunge <= cap {
        return None;
    }
    Some(StaleDefault {
        rule_id: StaleDefaultRule::TaperedBallPlungePreFix2,
        toolpath_id: tc.id,
        toolpath_name: tc.name.clone(),
        title: StaleDefaultRule::TaperedBallPlungePreFix2
            .title()
            .to_owned(),
        detail: format!(
            "The tool is a small ball nose or tapered ball nose. The plunge rate \
             {plunge:.0} mm/min is more than the {cap:.0} mm/min safe limit for its tip. \
             Older projects do not apply this limit."
        ),
        new_value: Some(cap),
        current_value: plunge,
    })
}

/// The stale-default detection threshold of the wood adaptive stepover
/// rule: a stored stepover below this share of D is a pre-Fix-1 value. A
/// test of an old project file, not a cut rule; no source states it. P11c
/// (review item M4): it is not a copy of a width or a rigidity value, so it
/// stays a named threshold; the target the fix writes reads
/// `feeds::default_radial_width`.
const STALE_WOOD_ADAPTIVE_FLOOR_D: f64 = 0.15;

fn check_wood_adaptive_stepover(
    tc: &ToolpathConfig,
    tool: &ToolConfig,
    material: &Material,
    machine: &crate::machine::MachineProfile,
) -> Option<StaleDefault> {
    if !is_wood_class(material) {
        return None;
    }
    // F029: see `check_tapered_ball_plunge`.
    let tool_def = build_cutter(tool).ok()?;
    if !matches!(tool_def.to_geometry_hint(), ToolGeometryHint::Flat) {
        return None;
    }
    // EXEMPT(P28-08)
    if !tc.operation.capabilities().adaptive_woc {
        return None;
    }
    let stepover = tc.operation.as_params().stepover()?;
    let d = tool_def.diameter();
    let floor = STALE_WOOD_ADAPTIVE_FLOOR_D * d;
    if stepover >= floor {
        return None;
    }
    // P11c (D13 item 6, review item M4): the target is the width the
    // calculator reads on an unstated axis for this op on this machine
    // (`feeds::default_radial_width`; on a wood flat adaptive it is the
    // machine's `adaptive_woc_factor` x D), not a typed copy (it was 0.20 x D).
    let input = crate::feeds::FeedsInput::of_operation(
        &tc.operation,
        tool,
        material,
        machine,
        crate::feeds::embedded_vendor_lut(),
        crate::feeds::SpindleStrategy::default(),
    );
    let new_value = crate::feeds::default_radial_width(&input, machine).0;
    let target_pct = new_value / d * 100.0;
    let floor_pct = STALE_WOOD_ADAPTIVE_FLOOR_D * 100.0;
    Some(StaleDefault {
        rule_id: StaleDefaultRule::WoodAdaptiveStepoverPreFix1,
        toolpath_id: tc.id,
        toolpath_name: tc.name.clone(),
        title: StaleDefaultRule::WoodAdaptiveStepoverPreFix1
            .title()
            .to_owned(),
        detail: format!(
            "The adaptive stepover {stepover:.3} mm is below {floor_pct:.0} % of the tool diameter \
             ({floor:.3} mm), the lower limit for wood. The current target for wood is \
             {target_pct:.0} % of the diameter, {new_value:.3} mm (the machine rigidity: {}).",
            machine.rigidity_basis().text()
        ),
        new_value: Some(new_value),
        current_value: stepover,
    })
}

/// P47: the Project Curve rule. The condition is the sign rule of the op,
/// `tip_depth_into_material_mm`, with the direction of the op and the Z
/// flip of its setup: the same function that the kernel emits its Z by. A
/// value under 0 says that the tip does not go into the material: the tip
/// is above the surface that it rides on. A value of 0 or more gives no
/// finding. The finding has no auto-fix.
fn check_project_curve_tip(tc: &ToolpathConfig, setup: &SetupEvalContext) -> Option<StaleDefault> {
    let OperationConfig::ProjectCurve(cfg) = &tc.operation else {
        return None;
    };
    // S11: an unset depth has no tip position.
    let depth = cfg.depth?;
    let direction: ProjectDirection = cfg.direction.into();
    let flipped = setup.z_flipped();
    let into = tip_depth_into_material_mm(depth, direction, flipped);
    if into >= 0.0 {
        return None;
    }
    let above = -into;
    let direction_label = cfg.direction.label();
    let frame = if flipped {
        "the setup is flipped"
    } else {
        "the setup is not flipped"
    };
    let detail = match (direction, flipped) {
        // The tip rides on the surface that faces the tool.
        (ProjectDirection::FromAbove, _) | (ProjectDirection::FromBelow, true) => format!(
            "The tip is {above:.3} mm above the surface model. The depth into the material \
             is {into:.3} mm (stored depth {depth:.3} mm, direction {direction_label}, \
             {frame}). The tip does not go into the surface. The tool cuts only the material \
             that stands higher than the tip."
        ),
        // The tip rides on the bottom surface; the rule gives a lower
        // bound only (exact on a sheet).
        (ProjectDirection::FromBelow, false) => format!(
            "The tip is {above:.3} mm above the bottom surface of the surface model. The \
             depth into the material is {into:.3} mm or more (stored depth {depth:.3} mm, \
             direction {direction_label}, {frame}). In a setup that is not flipped the tool \
             comes from the top. Where the model is thinner than {above:.3} mm, the tip is in \
             the air above the model. Where the model is thicker, the tip is in the model."
        ),
    };
    Some(StaleDefault {
        rule_id: StaleDefaultRule::ProjectCurveTipAboveSurface,
        toolpath_id: tc.id,
        toolpath_name: tc.name.clone(),
        title: StaleDefaultRule::ProjectCurveTipAboveSurface
            .title()
            .to_owned(),
        detail,
        new_value: None,
        current_value: depth,
    })
}

// ── Helpers ───────────────────────────────────────────────────────────

fn is_wood_class(m: &Material) -> bool {
    matches!(
        m,
        Material::SolidWood { .. } | Material::Plywood { .. } | Material::SheetGood { .. }
    )
}

fn compute_stock_bottom_z(session: &ProjectSession) -> f64 {
    // StockConfig::origin_z is the bottom in world frame (see project memory:
    // 2D ops cut at negative Z; StockConfig origin_z is negative so stock top
    // is at Z=0). For our defaulting purpose we want the world-frame stock
    // bottom = origin_z (which is min Z of the stock).
    session.stock_config().origin_z
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::field_reassign_with_default,
    reason = "test code: a panic is how a test reports a failure; test code accepts the style lint field_reassign_with_default"
)]
mod tests {
    use super::*;
    use crate::compute::catalog::OperationConfig;
    use crate::compute::config::StockSource;
    use crate::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig};
    use crate::compute::operation_configs::{
        Adaptive3dConfig, DropCutterConfig, PocketConfig, ProjectCurveConfig, ProjectCurveDirection,
    };
    use crate::compute::tool_config::ToolFact;
    use crate::compute::tool_config::{ToolConfig, ToolId, ToolType};
    use crate::gcode::CoolantMode;
    use crate::material::{Material, WoodSpecies};
    use crate::session::{ProjectSession, ToolpathConfig};
    use crate::trace::debug_trace::ToolpathDebugOptions;

    fn make_tp(id: usize, name: &str, op: OperationConfig, tool_id: usize) -> ToolpathConfig {
        ToolpathConfig {
            shoe: Default::default(),
            feeds_lock: Default::default(),
            id: crate::ids::ToolpathId::from_raw(id),
            name: name.to_owned(),
            enabled: true,
            operation: op,
            dressups: DressupConfig::default(),
            heights: HeightsConfig::default(),
            tool_id: Some(crate::ids::ToolId::from_raw(tool_id)),
            model_id: crate::ids::ModelId::from_raw(0),
            pre_gcode: None,
            post_gcode: None,
            boundary: BoundaryConfig::default(),
            boundary_inherit: true,
            stock_source: StockSource::Fresh,
            coolant: CoolantMode::Off,
            debug_options: ToolpathDebugOptions::default(),
            feeds_provenance: crate::feeds::FeedsProvenance::default(),
            rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
            planner_origin: None,
        }
    }

    fn flat_em(diameter: f64) -> ToolConfig {
        let mut t = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
        t.diameter = diameter;
        t
    }

    fn tapered_ball(tip_d: f64) -> ToolConfig {
        let mut t = ToolConfig::test_default(ToolId::from_raw(0), ToolType::TaperedBallNose);
        t.diameter = tip_d;
        t.shaft_diameter = (tip_d + 2.0).max(3.0);
        t.set_taper_half_angle(ToolFact::Stated(7.0));
        t
    }

    /// Write one fix into the session's own config, the way a GUI draft
    /// writes it. The test reaches the config through the `#[cfg(test)]`
    /// accessor, because no production door writes a fix outside
    /// `ProjectSession::apply` (F126).
    fn apply_fix(s: &mut ProjectSession, defect: &StaleDefault) {
        let tc = s
            .toolpath_configs_mut()
            .iter_mut()
            .find(|tc| tc.id == defect.toolpath_id)
            .expect("the defect names a toolpath of the session");
        apply_stale_default_to_op(&mut tc.operation, &mut tc.feeds_provenance, defect);
    }

    fn wood_session() -> ProjectSession {
        let mut s = ProjectSession::new_empty();
        let mut stock = s.stock_config().clone();
        stock.material = Material::SolidWood {
            species: WoodSpecies::GenericHardwood,
        };
        let _ = s.set_stock_config(stock);
        s
    }

    // ── DropCutter min_z rule ────────────────────────────────────────

    #[test]
    fn rule_fires_on_pre_b1_min_z_minus_50() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = DropCutterConfig::default();
        cfg.min_z = -50.0;
        let _ = s
            .add_toolpath(
                0,
                make_tp(0, "Old Finish", OperationConfig::DropCutter(cfg), 0),
            )
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert_eq!(defects.len(), 1);
        assert_eq!(defects[0].rule_id, StaleDefaultRule::DropCutterMinZPreB1);
        assert_eq!(defects[0].toolpath_name, "Old Finish");
    }

    #[test]
    fn rule_silent_on_post_b1_min_z() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = DropCutterConfig::default();
        cfg.min_z = -20.0;
        let _ = s
            .add_toolpath(
                0,
                make_tp(0, "New Finish", OperationConfig::DropCutter(cfg), 0),
            )
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert!(defects.is_empty(), "min_z = -20 must not fire B.1 rule");
    }

    // ── Tapered ball plunge rule ─────────────────────────────────────

    #[test]
    fn rule_fires_on_wanaka_tp7_pattern_750_on_1mm_tb() {
        let mut s = wood_session();
        let _ = s.add_tool(tapered_ball(1.0));
        let mut cfg = DropCutterConfig::default();
        cfg.plunge_rate = Some(750.0);
        cfg.min_z = -20.0; // disable B.1 rule
        let _ = s
            .add_toolpath(
                0,
                make_tp(0, "3D Finish 6", OperationConfig::DropCutter(cfg), 0),
            )
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert_eq!(defects.len(), 1);
        assert_eq!(
            defects[0].rule_id,
            StaleDefaultRule::TaperedBallPlungePreFix2
        );
        // 1 mm TB cap = 150 mm/min
        assert!((defects[0].new_value.unwrap() - 150.0).abs() < 1e-6);
    }

    #[test]
    fn rule_silent_on_flat_em_at_750() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = DropCutterConfig::default();
        cfg.plunge_rate = Some(750.0);
        cfg.min_z = -20.0;
        let _ = s
            .add_toolpath(0, make_tp(0, "Flat", OperationConfig::DropCutter(cfg), 0))
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert!(defects.is_empty(), "flat EM should not fire plunge rule");
    }

    #[test]
    fn rule_silent_on_tapered_ball_at_cap() {
        let mut s = wood_session();
        let _ = s.add_tool(tapered_ball(1.0));
        let mut cfg = DropCutterConfig::default();
        cfg.plunge_rate = Some(150.0); // at cap
        cfg.min_z = -20.0;
        let _ = s
            .add_toolpath(0, make_tp(0, "TB", OperationConfig::DropCutter(cfg), 0))
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert!(defects.is_empty(), "150 mm/min on 1 mm TB is at cap");
    }

    // ── Wood adaptive stepover rule ──────────────────────────────────

    #[test]
    fn rule_fires_on_wanaka_tp1_pattern_narrow_stepover() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = Adaptive3dConfig::default();
        cfg.stepover = Some(0.7); // 0.117 D, well below 0.15 D floor (0.9)
        let _ = s
            .add_toolpath(
                0,
                make_tp(0, "Back Rough", OperationConfig::Adaptive3d(cfg), 0),
            )
            .unwrap();
        let defects = validate_stale_defaults(&s);
        let stepover_defects: Vec<_> = defects
            .iter()
            .filter(|d| d.rule_id == StaleDefaultRule::WoodAdaptiveStepoverPreFix1)
            .collect();
        assert_eq!(stepover_defects.len(), 1, "got {:?}", defects);
        // P11c (D13 item 6): the target is the hobby grade default
        // `adaptive_woc_factor` x D (it was the typed 0.20 x D).
        let target = crate::machine::RigidityProfile::default().adaptive_woc_factor * 6.0;
        assert!((stepover_defects[0].new_value.unwrap() - target).abs() < 1e-6);
    }

    #[test]
    fn rule_silent_on_wide_stepover() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = Adaptive3dConfig::default();
        cfg.stepover = Some(1.2); // 0.20 D, at target
        let _ = s
            .add_toolpath(
                0,
                make_tp(0, "Back Rough", OperationConfig::Adaptive3d(cfg), 0),
            )
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert!(
            !defects
                .iter()
                .any(|d| d.rule_id == StaleDefaultRule::WoodAdaptiveStepoverPreFix1)
        );
    }

    #[test]
    fn rule_silent_on_metal_with_narrow_stepover() {
        let mut s = ProjectSession::new_empty();
        let mut stock = s.stock_config().clone();
        // The rule's wood-class gate (`is_wood_class`) tests the
        // variant tag only, so any Custom material exercises the
        // "metal / non-wood" branch identically — the helper's
        // (feed scale 1.0) default works just as well as the
        // aluminum-flavoured (3.0, 2500.0) the pre-S3-13 fixture used.
        stock.material = Material::test_fixture_custom("Aluminium 6061");
        let _ = s.set_stock_config(stock);
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = Adaptive3dConfig::default();
        cfg.stepover = Some(0.7);
        let _ = s
            .add_toolpath(0, make_tp(0, "Rough", OperationConfig::Adaptive3d(cfg), 0))
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert!(
            !defects
                .iter()
                .any(|d| d.rule_id == StaleDefaultRule::WoodAdaptiveStepoverPreFix1),
            "wood-adaptive rule must not fire on metal"
        );
    }

    #[test]
    fn rule_silent_on_pocket_op() {
        // Wood + flat tool + narrow stepover, but Pocket op (not Adaptive).
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = PocketConfig::default();
        cfg.stepover = Some(0.5);
        let _ = s
            .add_toolpath(0, make_tp(0, "Pocket", OperationConfig::Pocket(cfg), 0))
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert!(
            !defects
                .iter()
                .any(|d| d.rule_id == StaleDefaultRule::WoodAdaptiveStepoverPreFix1),
            "wood-adaptive rule must only fire on Adaptive/Adaptive3d"
        );
    }

    // ── Auto-fix application ─────────────────────────────────────────

    #[test]
    fn apply_fix_clears_drop_cutter_defect() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = DropCutterConfig::default();
        cfg.min_z = -50.0;
        let mut stock = s.stock_config().clone();
        stock.origin_z = -25.0;
        let _ = s.set_stock_config(stock);
        let _ = s
            .add_toolpath(
                0,
                make_tp(0, "Old Finish", OperationConfig::DropCutter(cfg), 0),
            )
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert_eq!(defects.len(), 1);
        apply_fix(&mut s, &defects[0]);
        let after = validate_stale_defaults(&s);
        assert!(after.is_empty(), "auto-fix should clear the defect");
    }

    // ── Mixed-defect session ─────────────────────────────────────────

    #[test]
    fn mixed_wanaka_session_detects_all_three_rules() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0)); // tool 0: 6 mm EM
        let _ = s.add_tool(tapered_ball(1.0)); // tool 1: 1 mm TB

        // TP0: DropCutter with stale min_z + tapered-ball plunge defect.
        let mut tp0 = DropCutterConfig::default();
        tp0.min_z = -50.0;
        tp0.plunge_rate = Some(750.0);
        let _ = s
            .add_toolpath(
                0,
                make_tp(0, "3D Finish 6", OperationConfig::DropCutter(tp0), 1),
            )
            .unwrap();

        // TP1: Adaptive3d with narrow stepover (wood).
        let mut tp1 = Adaptive3dConfig::default();
        tp1.stepover = Some(0.7);
        let _ = s
            .add_toolpath(
                0,
                make_tp(1, "Back Rough", OperationConfig::Adaptive3d(tp1), 0),
            )
            .unwrap();

        let defects = validate_stale_defaults(&s);
        // Expect 3 defects: B.1 + Fix 2 on TP0, Fix 1 on TP1.
        assert_eq!(defects.len(), 3, "got {:?}", defects);
        let rule_ids: Vec<_> = defects.iter().map(|d| d.rule_id).collect();
        assert!(rule_ids.contains(&StaleDefaultRule::DropCutterMinZPreB1));
        assert!(rule_ids.contains(&StaleDefaultRule::TaperedBallPlungePreFix2));
        assert!(rule_ids.contains(&StaleDefaultRule::WoodAdaptiveStepoverPreFix1));
    }

    // ── Project Curve tip rule (P47) ─────────────────────────────────

    use crate::compute::transform::FaceUp;
    use crate::ops::project_curve::{ProjectDirection, tip_depth_into_material_mm};

    /// A session with one Project Curve (toolpath index 0) of `depth` and
    /// `direction` in a real setup: the first setup (not flipped) or a
    /// `FaceUp::Bottom` setup (flipped).
    fn tip_session(depth: f64, direction: ProjectCurveDirection, flipped: bool) -> ProjectSession {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let setup = if flipped {
            let _ = s.add_setup("Flipped".to_owned(), FaceUp::Bottom);
            s.list_setups().len() - 1
        } else {
            0
        };
        let mut cfg = ProjectCurveConfig::default();
        cfg.depth = Some(depth);
        cfg.direction = direction;
        let _ = s
            .add_toolpath(
                setup,
                make_tp(0, "PC", OperationConfig::ProjectCurve(cfg), 0),
            )
            .unwrap();
        s
    }

    /// One row per frame of the sign rule: the direction, the setup flip,
    /// and the stored depth that puts the tip 2 mm above the surface.
    const TIP_IN_AIR_ROWS: [(ProjectCurveDirection, bool, f64); 4] = [
        (ProjectCurveDirection::FromAbove, false, -2.0),
        (ProjectCurveDirection::FromAbove, true, -2.0),
        (ProjectCurveDirection::FromBelow, true, -2.0),
        (ProjectCurveDirection::FromBelow, false, 2.0),
    ];

    fn tip_diagnostic_id() -> &'static str {
        crate::diagnostics::ids::STALE_PROJECT_CURVE_TIP_ABOVE_SURFACE
    }

    #[test]
    fn the_tip_finding_fires_in_each_frame_where_the_rule_puts_the_tip_in_air_p47() {
        for (direction, flipped, depth) in TIP_IN_AIR_ROWS {
            let row = format!("{direction:?}, flipped {flipped}, depth {depth}");
            // The premise: the sign rule of the op puts the tip 2 mm out.
            let rule: ProjectDirection = direction.into();
            assert_eq!(
                tip_depth_into_material_mm(depth, rule, flipped),
                -2.0,
                "{row}"
            );
            let s = tip_session(depth, direction, flipped);
            let defects = validate_stale_defaults(&s);
            assert_eq!(defects.len(), 1, "{row}: {defects:?}");
            let d = &defects[0];
            assert_eq!(d.rule_id, StaleDefaultRule::ProjectCurveTipAboveSurface);
            assert_eq!(d.current_value, depth, "{row}");
            // The text states the tip position, the signed depth into the
            // material, the direction and the frame.
            let frame = if flipped {
                "the setup is flipped"
            } else {
                "the setup is not flipped"
            };
            for part in [
                "The tip is 2.000 mm above",
                "is -2.000 mm",
                direction.label(),
                frame,
            ] {
                assert!(
                    d.detail.contains(part),
                    "{row}: no {part:?} in {}",
                    d.detail
                );
            }
            // The session door for one toolpath reads the same frame.
            let diagnostics = s.diagnose_toolpath(0).unwrap();
            assert!(
                diagnostics
                    .iter()
                    .any(|x| x.id.as_str() == tip_diagnostic_id()),
                "{row}: diagnose_toolpath does not carry the finding"
            );
        }
    }

    #[test]
    fn the_tip_finding_is_silent_in_each_frame_where_the_rule_says_the_tip_cuts_p47() {
        // The same rows with the depth of the other sign: 2 mm into the
        // material. The last row is a NEGATIVE stored depth that cuts.
        for (direction, flipped, air_depth) in TIP_IN_AIR_ROWS {
            let depth = -air_depth;
            let row = format!("{direction:?}, flipped {flipped}, depth {depth}");
            let rule: ProjectDirection = direction.into();
            assert_eq!(
                tip_depth_into_material_mm(depth, rule, flipped),
                2.0,
                "{row}"
            );
            let s = tip_session(depth, direction, flipped);
            let defects = validate_stale_defaults(&s);
            assert!(defects.is_empty(), "{row}: {defects:?}");
            let diagnostics = s.diagnose_toolpath(0).unwrap();
            assert!(
                diagnostics
                    .iter()
                    .all(|x| x.id.as_str() != tip_diagnostic_id()),
                "{row}: diagnose_toolpath carries the finding"
            );
        }
    }

    #[test]
    fn a_negative_stored_depth_that_cuts_has_no_finding_p47() {
        // The Wanaka proposal, id 15 "V rivers and lakes": from below on a
        // setup that is not flipped, stored depth -2.417820455 mm. The
        // sign rule gives +2.417820455 mm into the material
        // (`ops::project_curve` test `the_tip_depth_rule_has_one_row_per_frame`).
        let depth = -2.417_820_455;
        assert_eq!(
            tip_depth_into_material_mm(depth, ProjectDirection::FromBelow, false),
            2.417_820_455
        );
        let s = tip_session(depth, ProjectCurveDirection::FromBelow, false);
        let defects = validate_stale_defaults(&s);
        assert!(defects.is_empty(), "{defects:?}");
    }

    #[test]
    fn the_tip_finding_is_silent_on_zero_depth_in_each_frame_p47() {
        // Depth 0 puts the tip on the surface: a trace of the surface.
        for (direction, flipped, _) in TIP_IN_AIR_ROWS {
            let s = tip_session(0.0, direction, flipped);
            let defects = validate_stale_defaults(&s);
            assert!(defects.is_empty(), "{direction:?}, flipped {flipped}");
        }
    }

    #[test]
    fn the_tip_finding_carries_no_auto_fix_p47() {
        for (direction, flipped, depth) in TIP_IN_AIR_ROWS {
            let row = format!("{direction:?}, flipped {flipped}, depth {depth}");
            let mut s = tip_session(depth, direction, flipped);
            let defects = validate_stale_defaults(&s);
            assert_eq!(defects.len(), 1, "{row}");
            // The finding states no new value.
            assert_eq!(defects[0].new_value, None, "{row}");
            // The diagnostic carries no fix, from the adapter and from the
            // session door.
            let adapted =
                crate::diagnostics::adapters::from_stale_default::diagnostics_from_stale_defaults(
                    &defects,
                );
            assert_eq!(adapted.len(), 1);
            assert_eq!(adapted[0].fix, None, "{row}");
            let diagnostics = s.diagnose_toolpath(0).unwrap();
            let found = diagnostics
                .iter()
                .find(|x| x.id.as_str() == tip_diagnostic_id())
                .expect("the session door carries the finding");
            assert_eq!(found.fix, None, "{row}");
            // The fix door writes nothing for it.
            apply_fix(&mut s, &defects[0]);
            let OperationConfig::ProjectCurve(after) = &s.toolpath_configs()[0].operation else {
                panic!("the operation type changed");
            };
            assert_eq!(after.depth, Some(depth), "{row}");
        }
    }

    #[test]
    fn clean_session_produces_no_defects() {
        let mut s = wood_session();
        let _ = s.add_tool(flat_em(6.0));
        let mut cfg = Adaptive3dConfig::default();
        cfg.stepover = Some(1.2);
        cfg.plunge_rate = Some(500.0);
        let _ = s
            .add_toolpath(0, make_tp(0, "Clean", OperationConfig::Adaptive3d(cfg), 0))
            .unwrap();
        let defects = validate_stale_defaults(&s);
        assert!(defects.is_empty(), "clean session should be silent");
    }
}
