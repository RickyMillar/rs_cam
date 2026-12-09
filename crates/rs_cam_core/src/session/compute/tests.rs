//! Unit tests for the compute side of `ProjectSession`. Moved out of
//! `session/compute.rs` by P4; the module body is unchanged.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use crate::compute::tool_config::ToolFact;
use crate::geo::P3;
use crate::session::{ProjectEvidence, VerdictKind, VerdictSeverity};

use super::diagnostics::{air_cut_offenders_for_toolpaths, plunge_stress_offenders_for_session};
use super::*;
use crate::compute::catalog::OperationConfig;
use crate::compute::config::{BoundaryConfig, DressupConfig, HeightsConfig};
use crate::compute::operation_configs::{DrillConfig, PencilConfig, PocketConfig};
use crate::compute::tool_config::{ToolConfig, ToolId, ToolType};
use crate::compute::toolpath_stats::ToolpathStats;
use crate::gcode::CoolantMode;
use crate::session::ToolpathConfig;
use crate::trace::debug_trace::ToolpathDebugOptions;
use serde_json::json;

fn make_session() -> ProjectSession {
    let mut s = ProjectSession::new_empty();
    // S11: the fixture states the stock thickness.
    let mut stock = s.stock_config().clone();
    crate::compute::fixture_values::fill_unset_stock(&mut stock);
    let _ = s.set_stock_config(stock).unwrap();
    let tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    let _ = s.add_tool(tool);
    s
}

fn make_tc(tool_id: usize) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "test".to_owned(),
        enabled: true,
        // S11: the fixture states the floor and the feeds.
        operation: crate::compute::fixture_values::fixture_op(
            crate::compute::catalog::OperationType::Pocket,
        ),
        dressups: {
            let mut dressups = DressupConfig::default();
            crate::compute::fixture_values::fill_unset_dressups(&mut dressups);
            dressups
        },
        heights: HeightsConfig::default(),
        tool_id: Some(crate::ids::ToolId::from_raw(tool_id)),
        model_id: crate::ids::ModelId::from_raw(0),
        pre_gcode: None,
        post_gcode: None,
        boundary: BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: crate::session::StockSource::Fresh,
        coolant: CoolantMode::Off,
        debug_options: ToolpathDebugOptions::default(),
        feeds_provenance: crate::feeds::FeedsProvenance::default(),
        rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
        planner_origin: None,
    }
}

// ── set_toolpath_param ───────────────────────────────────────

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_feed_rate() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let _ = s.set_toolpath_param(0, "feed_rate", json!(2000.0)).unwrap();
    // Verify via OperationParams trait
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pocket(cfg) => {
            assert_eq!(cfg.feed_rate, Some(2000.0));
        }
        _ => panic!("expected Pocket"),
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_plunge_rate() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let _ = s
        .set_toolpath_param(0, "plunge_rate", json!(500.0))
        .unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pocket(cfg) => {
            assert_eq!(cfg.plunge_rate, Some(500.0));
        }
        _ => panic!("expected Pocket"),
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_stepover() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let _ = s.set_toolpath_param(0, "stepover", json!(0.5)).unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pocket(cfg) => {
            assert!((cfg.stepover.unwrap_or(f64::NAN) - 0.5).abs() < 1e-9);
        }
        _ => panic!("expected Pocket"),
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_depth_per_pass() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let _ = s
        .set_toolpath_param(0, "depth_per_pass", json!(1.5))
        .unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pocket(cfg) => {
            assert!((cfg.depth_per_pass.unwrap_or(f64::NAN) - 1.5).abs() < 1e-9);
        }
        _ => panic!("expected Pocket"),
    }
}

/// C1: Waterline has no `depth_per_pass` alias. The name refuses and the
/// Z step stays; `z_step` is the one name. D2: RampFinish refuses the
/// same name the same way; `max_stepdown` is its one name.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn waterline_refuses_the_retired_depth_per_pass_alias_c1() {
    use crate::compute::catalog::OperationType;
    let mut s = make_session();
    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.operation = OperationConfig::new_default(OperationType::Waterline);
    // P10: the fixture states the Z step the registry held before P10.
    crate::compute::fixture_values::fill_unset_geometry(&mut tc.operation);
    let _ = s.add_toolpath(0, tc).unwrap();
    let z_step = |s: &ProjectSession| match &s.toolpath_configs()[0].operation {
        OperationConfig::Waterline(cfg) => cfg.z_step.unwrap_or(f64::NAN),
        _ => panic!("expected Waterline"),
    };
    let before = z_step(&s);
    let refusal = s.set_toolpath_param(0, "depth_per_pass", json!(before + 0.5));
    assert!(
        matches!(refusal, Err(SessionError::InvalidParam(_))),
        "{refusal:?}"
    );
    assert!(
        (z_step(&s) - before).abs() < 1e-12,
        "the refused value is not applied"
    );
    let _ = s
        .set_toolpath_param(0, "z_step", json!(before + 0.5))
        .unwrap();
    assert!((z_step(&s) - (before + 0.5)).abs() < 1e-12);

    let mut ramp = make_tc(s.tools()[0].id.raw());
    ramp.operation = OperationConfig::new_default(OperationType::RampFinish);
    // P10: the fixture states the step the registry held before P10.
    crate::compute::fixture_values::fill_unset_geometry(&mut ramp.operation);
    let _ = s.add_toolpath(0, ramp).unwrap();
    let stepdown = |s: &ProjectSession| match &s.toolpath_configs()[1].operation {
        OperationConfig::RampFinish(cfg) => cfg.max_stepdown.unwrap_or(f64::NAN),
        _ => panic!("expected RampFinish"),
    };
    let before = stepdown(&s);
    let refusal = s.set_toolpath_param(1, "depth_per_pass", json!(before + 0.25));
    assert!(
        matches!(refusal, Err(SessionError::InvalidParam(_))),
        "{refusal:?}"
    );
    assert!(
        (stepdown(&s) - before).abs() < 1e-12,
        "the refused value is not applied"
    );
    let _ = s
        .set_toolpath_param(1, "max_stepdown", json!(before + 0.25))
        .unwrap();
    assert!((stepdown(&s) - (before + 0.25)).abs() < 1e-12);
}

/// **DR-LIVE sentry.** `peck_depth`'s `ParamDef` now declares the
/// domain its emitter actually accepts, and `set_toolpath_param`
/// refuses outside it.
///
/// The pre-fix state (`TECH_DEBT_2_CLOSEOUT.md` §4.4, DR-LIVE):
/// `ParamDef::required("peck_depth", "f64")` carried **no range**, so
/// an agent could set `0` or `-3` through MCP and the setter said
/// `Ok`. `drill::fed_descents` then silently degraded the cycle to
/// one full-depth descent — a `Peck` cycle that does not peck, which
/// no surface reports. The GUI's `0.5..=50.0` widget clamp was the
/// only thing that had ever stopped it, and MCP does not go through
/// the widget.
///
/// Boundaries asserted, in the order that matters: `0.0` refused
/// (the emitter's exact `peck <= 0.0` guard), a negative refused, the
/// smallest sane positive accepted, and **the refused value not
/// applied** — a setter that rejects and mutates anyway is worse than
/// one that accepts.
///
/// The operator ruling of 2026-10-15 moves the GUI floor of 0.5 mm into the schema.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_refuses_a_peck_depth_the_emitter_would_refuse() {
    let mut s = make_session();
    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.operation = OperationConfig::Drill(DrillConfig {
        peck_depth: Some(3.0),
        ..DrillConfig::default()
    });
    let _ = s.add_toolpath(0, tc).unwrap();

    let peck = |s: &ProjectSession| -> f64 {
        match &s.toolpath_configs()[0].operation {
            OperationConfig::Drill(cfg) => cfg.peck_depth.unwrap_or(f64::NAN),
            other => panic!("expected Drill, got {other:?}"),
        }
    };

    for bad in [0.0_f64, -3.0, -0.000_001, 0.499] {
        let err = s
            .set_toolpath_param(0, "peck_depth", json!(bad))
            .expect_err(
                "a peck the emitter degrades to a single full-depth descent must be \
                 refused at the setter, not accepted and silently neutered",
            );
        let msg = format!("{err}");
        assert!(
            msg.contains("peck_depth") && msg.contains("outside the accepted range"),
            "the refusal must name the param and the domain; got: {msg}"
        );
        assert!(
            (peck(&s) - 3.0).abs() < 1e-9,
            "a refused set must leave the value untouched; it became {}",
            peck(&s)
        );
    }

    // The accepting side of the same boundary.
    let _ = s.set_toolpath_param(0, "peck_depth", json!(0.5)).unwrap();
    assert!((peck(&s) - 0.5).abs() < 1e-9);

    // And the domain is published, so an agent can read it before
    // guessing: `get_operation_schema` carries it.
    let schema = ProjectSession::operation_schema("drill").unwrap();
    let entry = schema
        .params
        .iter()
        .find(|p| p.name == "peck_depth")
        .expect("drill schema must list peck_depth");
    let range = entry
        .range
        .as_ref()
        .expect("peck_depth must publish its range");
    assert_eq!(range["min"], json!(0.5));
    assert_eq!(range["min_exclusive"], json!(false));
    assert_eq!(range["finite"], json!(true));
}

/// The **residual** the sentry above deliberately does not close, so
/// it is on the record rather than implied away.
///
/// The schema floor (0.5 mm since the operator ruling of 2026-10-15)
/// bounds the peck count of a value set through MCP. It does **not**
/// bound `fed_descents` itself: the emitter has no cap, so descents
/// scale as `depth / peck` without limit, and a project file or a
/// feeds write that bypasses the setter can still carry a tiny peck.
/// This is measured at safe magnitudes and asserted as a TREND, not
/// run at the magnitude that would take the machine down.
///
/// Not fixed here: capping the emitter is a behavioural change to
/// generation, and S-5's brief is to align the ParamDef. Reported as
/// TD3 intake in this wave's log entry.
#[test]
fn a_positive_peck_still_has_no_descent_cap() {
    use crate::ops::drill::{DrillCycle, fed_descents};

    let counts: Vec<usize> = [1.0_f64, 0.1, 0.01, 0.001]
        .iter()
        .map(|p| fed_descents(DrillCycle::Peck(*p), -10.0, 5.0).len())
        .collect();

    // Tolerant by one step at each magnitude: the loop accumulates
    // `current_z - peck` in f64 and the final step is clamped, so the
    // last descent can land on either side of the boundary. The
    // CLAIM is the 10× growth, not the exact integer.
    for (i, (&count, expected)) in counts.iter().zip([15, 150, 1500, 15_000]).enumerate() {
        assert!(
            count.abs_diff(expected) <= 1,
            "descents must scale as (retract - bottom) / peck with no cap — at \
             magnitude {i} expected ~{expected}, got {count}. If this list stops \
             growing linearly a cap has been added, and the DR-LIVE residual \
             recorded in this test's doc can be closed"
        );
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_coerces_integer_to_bool() {
    // MCP clients that can only produce JSON numbers should still be
    // able to set boolean params like `climb`, `detect_flat_areas`, etc.
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    // Pocket default has climb=true; flip it via integer 0.
    let _ = s.set_toolpath_param(0, "climb", json!(0)).unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pocket(cfg) => assert!(!cfg.climb),
        _ => panic!("expected Pocket"),
    }
    // Flip back with integer 1.
    let _ = s.set_toolpath_param(0, "climb", json!(1)).unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pocket(cfg) => assert!(cfg.climb),
        _ => panic!("expected Pocket"),
    }
    // Non-0/1 integers fall through to serde, which will reject them.
    let result = s.set_toolpath_param(0, "climb", json!(42));
    assert!(matches!(result, Err(SessionError::InvalidParam(_))));
    // Actual booleans still work.
    let _ = s.set_toolpath_param(0, "climb", json!(false)).unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pocket(cfg) => assert!(!cfg.climb),
        _ => panic!("expected Pocket"),
    }
}

fn make_pencil_tc(tool_id: usize) -> ToolpathConfig {
    let mut tc = make_tc(tool_id);
    tc.operation = OperationConfig::Pencil(PencilConfig::default());
    tc
}

fn make_drill_tc(tool_id: usize) -> ToolpathConfig {
    let mut tc = make_tc(tool_id);
    tc.operation = OperationConfig::Drill(DrillConfig::default());
    tc
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_drill_plunge_rate_updates_feed_rate() {
    let mut s = make_session();
    let _ = s
        .add_toolpath(0, make_drill_tc(s.tools()[0].id.raw()))
        .unwrap();
    let _ = s
        .set_toolpath_param(0, "plunge_rate", json!(250.0))
        .unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Drill(cfg) => assert_eq!(cfg.feed_rate, Some(250.0)),
        _ => panic!("expected Drill"),
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_reference_tool_id_accepts_int() {
    let mut s = make_session();
    let _ = s
        .add_toolpath(0, make_pencil_tc(s.tools()[0].id.raw()))
        .unwrap();
    let _ = s
        .set_toolpath_param(0, "reference_tool_id", json!(1))
        .unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pencil(cfg) => {
            assert_eq!(cfg.reference_tool_id, Some(ToolId::from_raw(1)));
        }
        _ => panic!("expected Pencil"),
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_reference_tool_id_accepts_string() {
    let mut s = make_session();
    let _ = s
        .add_toolpath(0, make_pencil_tc(s.tools()[0].id.raw()))
        .unwrap();
    let _ = s
        .set_toolpath_param(0, "reference_tool_id", json!("1"))
        .unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pencil(cfg) => {
            assert_eq!(cfg.reference_tool_id, Some(ToolId::from_raw(1)));
        }
        _ => panic!("expected Pencil"),
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_reference_tool_id_accepts_float_wire_number() {
    let mut s = make_session();
    let _ = s
        .add_toolpath(0, make_pencil_tc(s.tools()[0].id.raw()))
        .unwrap();
    let _ = s
        .set_toolpath_param(0, "reference_tool_id", json!(1.0))
        .unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pencil(cfg) => {
            assert_eq!(cfg.reference_tool_id, Some(ToolId::from_raw(1)));
        }
        _ => panic!("expected Pencil"),
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn set_toolpath_param_reference_tool_id_accepts_null_to_clear() {
    let mut s = make_session();
    let _ = s
        .add_toolpath(0, make_pencil_tc(s.tools()[0].id.raw()))
        .unwrap();
    let _ = s
        .set_toolpath_param(0, "reference_tool_id", json!(1))
        .unwrap();
    let _ = s
        .set_toolpath_param(0, "reference_tool_id", serde_json::Value::Null)
        .unwrap();
    match &s.toolpath_configs()[0].operation {
        OperationConfig::Pencil(cfg) => assert_eq!(cfg.reference_tool_id, None),
        _ => panic!("expected Pencil"),
    }
}

#[test]
fn get_operation_schema_pencil_lists_reference_tool_id() {
    let schema = ProjectSession::operation_schema("pencil").unwrap();
    let reference = schema
        .params
        .iter()
        .find(|param| param.name == "reference_tool_id")
        .unwrap();
    assert_eq!(reference.type_name, "option<usize>");
    assert!(reference.optional);
    assert_eq!(reference.default, serde_json::Value::Null);
}

#[test]
fn get_operation_schema_unknown_op_returns_error() {
    let err = ProjectSession::operation_schema("not_real")
        .unwrap_err()
        .to_string();
    assert!(err.contains("Valid operation_type values"));
    assert!(err.contains("pocket"));
    assert!(
        !err.contains("rest"),
        "the retired Rest op is not a valid value: {err}"
    );
}

#[test]
fn get_operation_schema_drill_has_drill_specific_fields() {
    let schema = ProjectSession::operation_schema("drill").unwrap();
    let names: std::collections::HashSet<_> = schema
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    assert!(names.contains("cycle"));
    assert!(names.contains("peck_depth"));
    assert!(names.contains("retract_z"));
}

/// The read (`params_value_including_nulls`) and the schema name the same
/// fields, except a driver-set field (D9): the read shows its value, the
/// schema does not offer it, and the setter refuses it.
#[test]
fn operation_schema_params_match_params_with_nulls_for_every_op() {
    let mut driver_set_read = 0;
    for &op_type in crate::compute::catalog::OperationType::ALL {
        let op = OperationConfig::new_default(op_type);
        let params = op.params_value_including_nulls();
        let param_obj = params.as_object().unwrap();
        let schema = OperationConfig::schema_for_type(op_type);
        let schema_names: std::collections::HashSet<_> = schema
            .params
            .iter()
            .map(|param| param.name.as_str())
            .collect();
        let mut param_names: std::collections::HashSet<_> =
            param_obj.keys().map(String::as_str).collect();
        param_names.retain(|name| {
            let driver_set = crate::compute::catalog::driver_set_field(op_type, name).is_some();
            driver_set_read += usize::from(driver_set);
            !driver_set
        });
        assert_eq!(schema_names, param_names, "schema mismatch for {op_type:?}");
    }
    // Non-vacuity: the pin-drill diameter is required, so the read always
    // holds it.
    assert!(driver_set_read >= 1, "no driver-set field was read");
}

/// D9: the setter refuses a driver-set field with its reason, and the
/// config keeps its value.
#[test]
fn set_toolpath_param_refuses_the_pin_drill_diameter_d9() {
    use crate::compute::catalog::OperationType;
    let mut s = make_session();
    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.operation = OperationConfig::new_default(OperationType::AlignmentPinDrill);
    let _ = s.add_toolpath(0, tc).unwrap();
    let before = s.toolpath_configs()[0]
        .operation
        .params_value_including_nulls()["diameter"]
        .clone();
    let err = s
        .set_toolpath_param(0, "diameter", json!(12.0))
        .unwrap_err()
        .to_string();
    assert!(err.contains("not settable"), "got: {err}");
    assert!(
        err.contains("pin door"),
        "the refusal states the reason: {err}"
    );
    assert_eq!(
        s.toolpath_configs()[0]
            .operation
            .params_value_including_nulls()["diameter"],
        before
    );
    let schema = OperationConfig::schema_for_type(OperationType::AlignmentPinDrill);
    assert!(!schema.params.iter().any(|p| p.name == "diameter"));
}

#[test]
fn set_toolpath_param_wrong_type_errors() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let result = s.set_toolpath_param(0, "feed_rate", json!("not a number"));
    assert!(matches!(result, Err(SessionError::InvalidParam(_))));
}

/// W5: before W5 only the GUI clamped Pocket `stepover` (0.05..=50) and
/// `angle` (0..=360); MCP took any finite value. The ranges now live in the
/// schema, so the setter refuses a value outside them on the named arm and
/// on the generic serde arm, names the range, and keeps the config.
#[test]
fn set_toolpath_param_refuses_a_value_outside_the_schema_range_w5() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let before = format!("{:?}", s.toolpath_configs()[0].operation);
    let err = s
        .set_toolpath_param(0, "stepover", json!(60.0))
        .unwrap_err()
        .to_string();
    assert!(err.contains("<= 50"), "the refusal names the range: {err}");
    let err = s
        .set_toolpath_param(0, "angle", json!(400.0))
        .unwrap_err()
        .to_string();
    assert!(err.contains("<= 360"), "the refusal names the range: {err}");
    assert_eq!(format!("{:?}", s.toolpath_configs()[0].operation), before);
    // The bound itself is inside the inclusive range.
    let _ = s.set_toolpath_param(0, "stepover", json!(50.0)).unwrap();
}

#[test]
fn set_toolpath_param_unknown_param() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let result = s.set_toolpath_param(0, "totally_fake_param", json!(42.0));
    let err = result.unwrap_err().to_string();
    assert!(err.contains("unknown parameter 'totally_fake_param'"));
    assert!(err.contains("Valid parameters"));
    assert!(err.contains("stepover"));
}

#[test]
fn set_toolpath_param_invalid_index() {
    let mut s = make_session();
    let result = s.set_toolpath_param(99, "feed_rate", json!(100.0));
    assert!(matches!(result, Err(SessionError::ToolpathNotFound(99))));
}

#[test]
fn set_toolpath_param_spindle_rpm() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    // S11: the fixture states its RPM; the setter replaces it.
    assert_eq!(
        s.toolpath_configs()[0].operation.spindle_rpm(),
        Some(crate::compute::fixture_values::FIXTURE_SPINDLE_RPM)
    );
    let _ = s
        .set_toolpath_param(0, "spindle_rpm", json!(15000))
        .unwrap();
    assert_eq!(s.toolpath_configs()[0].operation.spindle_rpm(), Some(15000));
}

#[test]
fn set_toolpath_param_spindle_rpm_null_clears() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let _ = s
        .set_toolpath_param(0, "spindle_rpm", json!(20_000))
        .unwrap();
    assert_eq!(
        s.toolpath_configs()[0].operation.spindle_rpm(),
        Some(20_000)
    );
    let _ = s
        .set_toolpath_param(0, "spindle_rpm", serde_json::Value::Null)
        .unwrap();
    assert_eq!(s.toolpath_configs()[0].operation.spindle_rpm(), None);
}

#[test]
fn set_toolpath_param_spindle_rpm_invalid_type() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let result = s.set_toolpath_param(0, "spindle_rpm", json!("not a number"));
    assert!(matches!(result, Err(SessionError::InvalidParam(_))));
    // Negative numbers fail u64 conversion.
    let result = s.set_toolpath_param(0, "spindle_rpm", json!(-1));
    assert!(matches!(result, Err(SessionError::InvalidParam(_))));
}

/// F2 — MCP / JSON-RPC clients sometimes serialize integer literals as
/// f64 (so 13500 arrives as 13500.0). The router accepts integer-valued
/// floats and parseable numeric strings as well as plain integers.
#[test]
fn set_toolpath_param_spindle_rpm_accepts_f64_and_string() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    // Integer-valued f64.
    let _ = s
        .set_toolpath_param(0, "spindle_rpm", json!(13500.0))
        .unwrap();
    assert_eq!(s.toolpath_configs()[0].operation.spindle_rpm(), Some(13500));
    // Numeric string.
    let _ = s
        .set_toolpath_param(0, "spindle_rpm", json!("18000"))
        .unwrap();
    assert_eq!(s.toolpath_configs()[0].operation.spindle_rpm(), Some(18000));
    // Non-integer float is rejected (would lose precision).
    let result = s.set_toolpath_param(0, "spindle_rpm", json!(13500.5));
    assert!(matches!(result, Err(SessionError::InvalidParam(_))));
}

#[test]
fn set_toolpath_param_invalidates_result() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    s.results.insert(
        0,
        ToolpathComputeResult {
            op_data: crate::ops::drill_op::OpData::Toolpath(Arc::new(
                crate::trace::toolpath_spans::AnnotatedToolpath::new(
                    crate::toolpath::Toolpath::new(),
                ),
            )),
            stats: ToolpathStats::default(),
            debug_trace: None,
            semantic_trace: None,
            provenance: crate::session::ResultProvenance::Dressed,
            lineage: std::sync::Arc::new(crate::trace::lineage::Lineage::unrecorded()),
        },
    );
    let _ = s.set_toolpath_param(0, "feed_rate", json!(1000.0)).unwrap();
    assert!(!s.results.contains_key(&0));
}

// ── set_tool_param ───────────────────────────────────────────

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn feed_vs_lut_high_recommended_value(s: &ProjectSession) -> f64 {
    let diagnostics = s.diagnose_toolpath(0).unwrap();
    let diag = diagnostics
        .iter()
        .find(|d| d.id.0 == crate::diagnostics::ids::FEEDS_FEED_VS_LUT_HIGH)
        .expect("feeds.feed_vs_lut.high diagnostic");
    match diag.evidence.as_ref().expect("diagnostic evidence") {
        crate::diagnostics::DiagnosticEvidence::GeometryCompare {
            rhs_label,
            rhs_value,
            ..
        } => {
            assert_eq!(rhs_label, "recommended");
            *rhs_value
        }
        other => panic!("unexpected evidence: {other:?}"),
    }
}

#[test]
fn suggest_output_matches_feed_vs_lut_high_diagnostic_recommendation() {
    let mut s = make_session();
    let tool = s.tools()[0].clone();
    let mut tc = make_tc(tool.id.raw());
    let suggested = crate::feeds::suggest::suggest_for_operation(
        crate::feeds::suggest::SuggestForOperationInput {
            operation: &tc.operation,
            tool: &tool,
            machine: s.machine(),
            material: &s.stock_config().material,
            lut: crate::feeds::embedded_vendor_lut(),
            spindle_strategy: crate::feeds::SpindleStrategy::default(),
            context: crate::feeds::suggest::SuggestContext::no_project(
                crate::feeds::suggest::NoProject::NONE,
            ),
        },
    )
    .expect("test fixture pairs a flat endmill with a Pocket op — not a refused combination");
    tc.operation
        .set_feed_rate(suggested.feeds_result.feed_rate_mm_min * 3.0);
    let _ = s.add_toolpath(0, tc).unwrap();

    let diagnostic_rec = feed_vs_lut_high_recommended_value(&s);
    assert!((diagnostic_rec - suggested.feeds_result.feed_rate_mm_min).abs() < 1e-6);
}

// Ruling R4 Q8 (2026-09-24) deleted the workholding rigidity, and with it
// `workholding_changes_suggest_output_and_diagnostic_baseline_consistently`.
// The test above still pins Suggest against the diagnostic baseline.

// WP28 deleted `compute_stale_set` and `MutationKind`. Three unit
// tests stood here and pinned the tag-driven answer for a tool
// param, a setup change and a stock change. `Effects::stale` is the
// one answer now, and `tests/command_registry_completeness.rs`
// measures it against the set the setter dropped.

#[test]
fn set_tool_param_diameter() {
    let mut s = make_session();
    let _ = s
        .set_tool_param(
            0,
            crate::compute::tool_config::ToolParamKey::Diameter,
            &json!(6.0),
        )
        .unwrap();
    assert!((s.tools()[0].diameter - 6.0).abs() < 1e-9);
}

#[test]
fn set_tool_param_flute_count() {
    let mut s = make_session();
    let _ = s
        .set_tool_param(
            0,
            crate::compute::tool_config::ToolParamKey::FluteCount,
            &json!(4),
        )
        .unwrap();
    assert_eq!(s.tools()[0].flute_count_planning(), 4);
}

#[test]
fn set_tool_param_stickout() {
    let mut s = make_session();
    let _ = s
        .set_tool_param(
            0,
            crate::compute::tool_config::ToolParamKey::Stickout,
            &json!(25.0),
        )
        .unwrap();
    assert!((s.tools()[0].stickout_planning_mm() - 25.0).abs() < 1e-9);
}

#[test]
fn set_tool_param_corner_radius() {
    let mut s = make_session();
    let _ = s
        .set_tool_param(
            0,
            crate::compute::tool_config::ToolParamKey::CornerRadius,
            &json!(0.5),
        )
        .unwrap();
    assert!((s.tools()[0].corner_radius - 0.5).abs() < 1e-9);
}

#[test]
fn set_tool_param_cutting_length() {
    let mut s = make_session();
    let _ = s
        .set_tool_param(
            0,
            crate::compute::tool_config::ToolParamKey::CuttingLength,
            &json!(20.0),
        )
        .unwrap();
    assert!((s.tools()[0].cutting_length_planning_mm() - 20.0).abs() < 1e-9);
}

#[test]
fn set_tool_param_invalid_index() {
    let mut s = make_session();
    let result = s.set_tool_param(
        99,
        crate::compute::tool_config::ToolParamKey::Diameter,
        &json!(6.0),
    );
    assert!(matches!(result, Err(SessionError::InvalidParam(_))));
}

#[test]
fn set_tool_param_wrong_type() {
    let mut s = make_session();
    let result = s.set_tool_param(
        0,
        crate::compute::tool_config::ToolParamKey::Diameter,
        &json!("not a number"),
    );
    assert!(matches!(result, Err(SessionError::InvalidParam(_))));
}

#[test]
fn set_tool_param_invalidates_toolpath_results() {
    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    s.results.insert(
        0,
        ToolpathComputeResult {
            op_data: crate::ops::drill_op::OpData::Toolpath(Arc::new(
                crate::trace::toolpath_spans::AnnotatedToolpath::new(
                    crate::toolpath::Toolpath::new(),
                ),
            )),
            stats: ToolpathStats::default(),
            debug_trace: None,
            semantic_trace: None,
            provenance: crate::session::ResultProvenance::Dressed,
            lineage: std::sync::Arc::new(crate::trace::lineage::Lineage::unrecorded()),
        },
    );

    let _ = s
        .set_tool_param(
            0,
            crate::compute::tool_config::ToolParamKey::Diameter,
            &json!(8.0),
        )
        .unwrap();
    assert!(!s.results.contains_key(&0));
}

// ── generate_toolpath error paths ────────────────────────────

#[test]
fn generate_toolpath_not_found() {
    let mut s = make_session();
    let cancel = AtomicBool::new(false);
    let result = s.generate_toolpath(99, &cancel);
    assert!(matches!(result, Err(SessionError::ToolpathNotFound(99))));
}

/// Rest machining FAILS HARD instead of silently clearing fresh stock.
/// A `FromRemainingStock` op with no simulated remaining-stock snapshot must
/// error at generate time — regression net for the fresh-fallback runaway
/// where a fine rest tool, seeded with fresh stock, cleared the whole part
/// (unbounded compute). The precondition is checked at `generate_toolpath`
/// entry, before any geometry work.
#[test]
fn generate_from_remaining_stock_without_sim_errors_hard() {
    let mut s = make_session();
    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.stock_source = crate::session::StockSource::FromRemainingStock;
    let _ = s.add_toolpath(0, tc).unwrap();
    let cancel = AtomicBool::new(false);
    match s.generate_toolpath(0, &cancel) {
        Err(SessionError::OperationFailed(msg)) => assert!(
            msg.contains("remaining stock"),
            "error should name the missing rest-stock snapshot: {msg}"
        ),
        Err(other) => panic!("expected OperationFailed, got: {other}"),
        Ok(_) => panic!("rest op without a prior sim must error, not clear fresh stock"),
    }
}

/// Fixture for the F.4 phantom-prior-stock tests below: one tool plus a
/// small square-polygon model at `model_id == 0` (matching `make_tc`'s
/// default), so a `Pocket` op generates a real, multi-move toolpath.
/// `run_simulation`'s request builder skips any toolpath with fewer
/// than 2 moves, so an empty/geometry-less fixture would never
/// populate `prior_stocks` at all.
fn make_session_with_pocket_model() -> ProjectSession {
    let mut s = make_session();
    let polygon = crate::polygon::Polygon2::new(vec![
        crate::geo::P2::new(0.0, 0.0),
        crate::geo::P2::new(30.0, 0.0),
        crate::geo::P2::new(30.0, 30.0),
        crate::geo::P2::new(0.0, 30.0),
    ]);
    let model = crate::session::LoadedModel {
        id: crate::ids::ModelId::from_raw(0),
        name: "phantom_prior_stock_fixture".to_owned(),
        mesh: None,
        items: Arc::new(crate::selection::ItemSet::from_polygons(vec![polygon])),
        path: std::path::PathBuf::from("synthetic://phantom_prior_stock_fixture.svg"),
        kind: None,
        units: None,
        enriched_mesh: None,
        winding_report: None,
        load_error: None,
        import_options: Default::default(),
        import_report: None,
        drawing: Default::default(),
    };
    let _ = s.add_model(model);
    s
}

/// F.4 — the core half of the regression net for the
/// `FromRemainingStock` regeneration catch-22. TP1 is preceded by a
/// generated TP0 in the same setup: before any simulation, TP1 must
/// still fail hard (unchanged precondition); after `run_simulation`
/// populates the phantom `prior_stocks` snapshot for TP1 (the first
/// pending toolpath in its group), TP1 must regenerate successfully —
/// closing the catch-22 where an ungenerated toolpath, never present
/// in a `SimGroupEntry`, could never receive a snapshot at all.
#[test]
fn phantom_prior_stock_unlocks_regeneration_after_sim() {
    let mut s = make_session_with_pocket_model();
    let tool_id = s.tools()[0].id.raw();
    let _ = s.add_toolpath(0, make_tc(tool_id)).unwrap();
    let mut rest_tc = make_tc(tool_id);
    rest_tc.stock_source = crate::session::StockSource::FromRemainingStock;
    let _ = s.add_toolpath(0, rest_tc).unwrap();

    let cancel = AtomicBool::new(false);
    s.generate_toolpath(0, &cancel)
        .expect("TP0 (Fresh) should generate against real polygon geometry");

    // Before any simulation: TP1 still fails hard (unchanged
    // precondition — generating never falls back to fresh stock).
    match s.generate_toolpath(1, &cancel) {
        Err(SessionError::OperationFailed(_)) => {}
        Err(other) => panic!("expected OperationFailed before any sim, got error: {other:?}"),
        Ok(_) => panic!("expected OperationFailed before any sim, got a generated toolpath"),
    }

    s.run_simulation(
        &SimulationOptions::default(),
        &cancel,
        &crate::budget::MemoryRoom::UNLIMITED,
    )
    .expect("simulation over TP0 should succeed and populate prior_stocks");

    // F.4: TP1 is the first (and only) pending toolpath in its group,
    // so `run_simulation` recorded a phantom snapshot for it — it must
    // now regenerate.
    s.generate_toolpath(1, &cancel)
        .expect("TP1 should regenerate once the phantom prior-stock snapshot exists");
}

/// F.4 ladder rule: with TWO consecutive pending `FromRemainingStock`
/// toolpaths after a generated TP0, one simulation run unlocks only
/// the FIRST pending toolpath (TP1). TP2 stays gated — its snapshot
/// would be missing TP1's cuts (TP1 hasn't itself been generated and
/// re-simulated yet), which for a rest-machining op means real
/// overcut risk, not just a stale preview.
#[test]
fn phantom_prior_stock_ladder_unlocks_only_first_pending_op() {
    let mut s = make_session_with_pocket_model();
    let tool_id = s.tools()[0].id.raw();
    let _ = s.add_toolpath(0, make_tc(tool_id)).unwrap();
    let mut rest_tc_1 = make_tc(tool_id);
    rest_tc_1.stock_source = crate::session::StockSource::FromRemainingStock;
    let _ = s.add_toolpath(0, rest_tc_1).unwrap();
    let mut rest_tc_2 = make_tc(tool_id);
    rest_tc_2.stock_source = crate::session::StockSource::FromRemainingStock;
    let _ = s.add_toolpath(0, rest_tc_2).unwrap();

    let cancel = AtomicBool::new(false);
    s.generate_toolpath(0, &cancel)
        .expect("TP0 (Fresh) should generate against real polygon geometry");

    s.run_simulation(
        &SimulationOptions::default(),
        &cancel,
        &crate::budget::MemoryRoom::UNLIMITED,
    )
    .expect("simulation over TP0 should succeed");

    // TP1 is the first pending op in the group — unlocked.
    s.generate_toolpath(1, &cancel)
        .expect("TP1 should regenerate: first pending op in its group");

    // TP2 is still pending behind TP1, which hasn't itself been
    // generated + re-simulated — the ladder rule keeps it gated.
    match s.generate_toolpath(2, &cancel) {
        Err(SessionError::OperationFailed(_)) => {}
        Err(other) => panic!(
            "TP2 must stay gated until TP1 is regenerated and re-simulated, got error: \
             {other:?}"
        ),
        Ok(_) => panic!(
            "TP2 must stay gated until TP1 is regenerated and re-simulated, but it generated"
        ),
    }
}

/// B19: the generation context of a `Fresh` op holds no prior stock, also
/// when the session holds a current snapshot under its id. A
/// `FromRemainingStock` op in the same position holds the snapshot, so the
/// test reads the predicate from both sides.
#[test]
fn a_fresh_op_captures_no_prior_stock_b19() {
    let mut s = make_session_with_pocket_model();
    let tool_id = s.tools()[0].id.raw();
    let _ = s.add_toolpath(0, make_tc(tool_id)).unwrap();
    let _ = s.add_toolpath(0, make_tc(tool_id)).unwrap();
    let cancel = AtomicBool::new(false);
    for index in [0, 1] {
        s.generate_toolpath(index, &cancel)
            .expect("a Fresh pocket generates");
    }
    s.run_simulation(
        &SimulationOptions::default(),
        &cancel,
        &crate::budget::MemoryRoom::UNLIMITED,
    )
    .expect("the simulation runs");
    let id = s.toolpath_configs()[1].id;
    assert!(
        s.snapshot_is_current(id).is_ok(),
        "fixture: TP1 must hold a current snapshot"
    );

    let fresh = s.capture_generate_handle(1, &cancel).unwrap();
    assert!(
        fresh.context.prior_stock.is_none(),
        "B19: a Fresh op captured the simulated prior stock"
    );
    assert!(fresh.context.generator_seed_stock().is_none());
    assert!(fresh.context.source_stock.is_none());

    // The other side: the same position as a rest op reads the snapshot.
    let mut rest = s.toolpath_configs()[1].clone();
    rest.stock_source = crate::session::StockSource::FromRemainingStock;
    s.toolpath_configs[1] = rest;
    assert!(
        s.snapshot_is_current(id).is_ok(),
        "fixture: the stock-source edit leaves the snapshot current"
    );
    let rest = s.capture_generate_handle(1, &cancel).unwrap();
    assert!(
        rest.context.prior_stock.is_some(),
        "a FromRemainingStock op must capture the current snapshot"
    );
    assert!(rest.context.generator_seed_stock().is_some());
}

// ── diagnostics ──────────────────────────────────────────────

#[test]
fn diagnostics_empty() {
    let s = ProjectSession::new_empty();
    let diag = s.diagnostics();
    assert!(diag.per_toolpath.is_empty());
    assert!(diag.verdicts.is_empty());
}

// ── Verdict layer (PR-1: A4 + B8 + B1-verdict + A12 + C7) ──────

fn make_session_with_two_tps() -> ProjectSession {
    let mut s = make_session();
    // TP0: Pocket — exercising A4 (TP-named verdict) and C7 (empty cut).
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    // TP1: Drill — exercises A12 (op_kind tag).
    let mut drill_tc = make_tc(s.tools()[0].id.raw());
    drill_tc.operation =
        OperationConfig::Drill(crate::compute::operation_configs::DrillConfig::default());
    drill_tc.name = "Pin holes".to_owned();
    let _ = s.add_toolpath(0, drill_tc).unwrap();
    s
}

fn empty_result() -> ToolpathComputeResult {
    ToolpathComputeResult {
        op_data: crate::ops::drill_op::OpData::Toolpath(Arc::new(
            crate::trace::toolpath_spans::AnnotatedToolpath::new(crate::toolpath::Toolpath::new()),
        )),
        stats: ToolpathStats::default(),
        debug_trace: None,
        semantic_trace: None,
        provenance: crate::session::ResultProvenance::Dressed,
        lineage: std::sync::Arc::new(crate::trace::lineage::Lineage::unrecorded()),
    }
}

/// Setup-tab lag fix (2026-06-11): holder/shank collisions are
/// EVIDENCE consumed by `diagnostics_with_evidence`, not something
/// it computes. Empty evidence → no holder verdict even though
/// results exist; supplied counts → verdict with exactly those
/// counts. (The old behavior ran a full `collision_check` sweep per
/// toolpath inside diagnostics, which the GUI setup panel then
/// executed every frame.)
#[test]
fn diagnostics_with_evidence_consumes_holder_counts_instead_of_computing() {
    let mut s = make_session_with_two_tps();
    let mut r = empty_result();
    r.stats.cutting_distance = 100.0;
    s.results.insert(0, r);

    // No holder evidence → no holder verdict, zero count.
    let diag = s.diagnostics_with_evidence(&ProjectEvidence::default());
    assert_eq!(diag.collision_count, 0);
    assert_eq!(diag.collision_checks_failed, 0);
    assert!(
        !diag
            .verdicts
            .iter()
            .any(|v| matches!(v.kind, crate::session::VerdictKind::HolderCollision)),
        "no holder verdict without holder evidence"
    );
    // CMP-14: a toolpath with NO evidence is not measured, so it carries
    // no count at all. It used to carry a zero.
    assert_eq!(diag.per_toolpath[0].collision_count, None);

    // Supplied counts surface verbatim.
    let tp0_id = s.toolpath_configs()[0].id;
    let evidence = ProjectEvidence {
        holder_collisions: vec![(
            tp0_id,
            crate::stock::collision::HolderCollisionCheck::Measured(3),
        )],
        ..ProjectEvidence::default()
    };
    let diag = s.diagnostics_with_evidence(&evidence);
    assert_eq!(diag.collision_count, 3);
    let verdict = diag
        .verdicts
        .iter()
        .find(|v| matches!(v.kind, crate::session::VerdictKind::HolderCollision))
        .expect("holder verdict from supplied evidence");
    assert_eq!(verdict.evidence.count, Some(3));
    assert_eq!(verdict.offender_toolpath_ids, vec![tp0_id]);
}

/// G-RAPIDFRAME: the rapid-collision verdict of a toolpath that does not
/// start at move 0 appears, cites the toolpath's own move index, and does
/// not depend on the worst-hit detail.
#[test]
fn rapid_collision_verdict_attributes_by_the_global_index_g_rapidframe() {
    use crate::geo::P3;
    use crate::stock::collision::RapidCollision;
    let mut s = make_session_with_two_tps();
    for index in 0..2 {
        let mut r = empty_result();
        r.stats.cutting_distance = 100.0;
        s.results.insert(index, r);
    }
    let tp0 = s.toolpath_configs()[0].id;
    let tp1 = s.toolpath_configs()[1].id;
    let boundaries = vec![(tp0, 0, 50), (tp1, 50, 120)];
    // The simulator's shape: a LOCAL index on each collision, the GLOBAL
    // index (50 + local) at the same position of the parallel list.
    let collisions = vec![
        RapidCollision {
            move_index: 5,
            start: P3::new(0.0, 0.0, 5.0),
            end: P3::new(0.0, 0.0, -1.0),
        },
        RapidCollision {
            move_index: 30,
            start: P3::new(0.0, 0.0, 5.0),
            end: P3::new(0.0, 0.0, -4.0),
        },
    ];
    let globals = vec![55, 80];
    let evidence = ProjectEvidence {
        boundaries: boundaries.clone(),
        rapid_collisions: &collisions,
        rapid_collision_move_indices: &globals,
        ..ProjectEvidence::default()
    };
    let diag = s.diagnostics_with_evidence(&evidence);
    let rapid: Vec<_> = diag
        .verdicts
        .iter()
        .filter(|v| matches!(v.kind, crate::session::VerdictKind::RapidCollision))
        .collect();
    assert_eq!(rapid.len(), 1, "{rapid:?}");
    assert_eq!(rapid[0].offender_toolpath_ids, vec![tp1]);
    assert_eq!(rapid[0].evidence.count, Some(2));
    assert_eq!(rapid[0].evidence.move_index, Some(30), "the local move");
    assert!(
        rapid[0].headline.contains("local move 30"),
        "{}",
        rapid[0].headline
    );

    // A count without the collision records still gives the verdict.
    let evidence = ProjectEvidence {
        boundaries,
        rapid_collision_move_indices: &globals,
        ..ProjectEvidence::default()
    };
    let diag = s.diagnostics_with_evidence(&evidence);
    let verdict = diag
        .verdicts
        .iter()
        .find(|v| matches!(v.kind, crate::session::VerdictKind::RapidCollision))
        .expect("the count alone raises the safety verdict");
    assert_eq!(verdict.evidence.count, Some(2));
    assert_eq!(verdict.evidence.move_index, None);
}

/// G-RAPIDFRAME sentry: on a toolpath that starts after move 0, the triage
/// line names the toolpath and its LOCAL move, and a collision at the
/// boundary edge (global move == `end_move` of the previous toolpath) has ONE
/// owner in the helper, the verdict and the triage.
///
/// A boundary is the half-open range `[start_move, end_move)`, so the edge
/// move is the first move of the LATER toolpath.
#[test]
fn rapid_collision_frames_agree_at_the_boundary_edge_g_rapidframe() {
    use crate::compute::simulate::MoveLocation;
    use crate::diagnostics::{DiagnosticEvidence, Scope, ids};
    use crate::stock::collision::RapidCollision;
    use crate::stock::simulation_cut::SimulationCutTrace;
    let mut s = make_session_with_two_tps();
    for index in 0..2 {
        let mut r = empty_result();
        r.stats.cutting_distance = 100.0;
        s.results.insert(index, r);
    }
    let tp0 = s.toolpath_configs()[0].id;
    let tp1 = s.toolpath_configs()[1].id;
    let tp1_name = s.toolpath_configs()[1].name.clone();
    let boundaries = vec![(tp0, 0, 50), (tp1, 50, 120)];
    // Local 0 on tp1 is global 50: the edge move. Local 30 is global 80.
    let collisions = vec![
        RapidCollision {
            move_index: 0,
            start: P3::new(1.0, 2.0, 5.0),
            end: P3::new(1.0, 2.0, -1.0),
        },
        RapidCollision {
            move_index: 30,
            start: P3::new(3.0, 4.0, 5.0),
            end: P3::new(3.0, 4.0, -4.0),
        },
    ];
    let globals = vec![50, 80];
    let trace = SimulationCutTrace::from_samples(0.5, Vec::new());
    let evidence = ProjectEvidence {
        boundaries,
        rapid_collisions: &collisions,
        rapid_collision_move_indices: &globals,
        cut_trace: Some(&trace),
        ..ProjectEvidence::default()
    };

    // The one helper: half-open ranges, the edge move is the later toolpath's.
    assert_eq!(
        evidence.locate_move(50),
        Some(MoveLocation {
            boundary_index: 1,
            toolpath_id: tp1,
            local_move: 0,
        })
    );
    assert_eq!(evidence.locate_move(49).map(|l| l.toolpath_id), Some(tp0));
    assert_eq!(evidence.locate_move(120), None, "end_move is not a move");

    // The verdict: both collisions on tp1, none on tp0.
    let diag = s.diagnostics_with_evidence(&evidence);
    let rapid: Vec<_> = diag
        .verdicts
        .iter()
        .filter(|v| matches!(v.kind, VerdictKind::RapidCollision))
        .collect();
    assert_eq!(rapid.len(), 1, "{rapid:?}");
    assert_eq!(rapid[0].offender_toolpath_ids, vec![tp1]);
    assert_eq!(rapid[0].evidence.count, Some(2));
    assert_eq!(rapid[0].evidence.move_index, Some(30), "the deepest hit");
    assert!(
        rapid[0].headline.contains("local move 30 (run move 80)"),
        "{}",
        rapid[0].headline
    );
    assert!(
        !rapid[0].fix_hint.contains("retract_z"),
        "the hint gives no invented fix: {}",
        rapid[0].fix_hint
    );

    // The triage: each line names the toolpath and the local move.
    let triage = s.simulation_triage(&evidence);
    let lines: Vec<_> = triage
        .safety
        .iter()
        .filter(|f| f.diagnostic.id.as_str() == ids::PROJECT_RAPID_COLLISION)
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    for f in &lines {
        assert_eq!(f.diagnostic.scope, Scope::Toolpath { id: tp1 });
        assert_eq!(f.dedup_key.toolpath_id, Some(tp1));
    }
    let messages: Vec<&str> = lines
        .iter()
        .map(|f| f.diagnostic.message.as_str())
        .collect();
    let edge = format!("on TP{tp1} '{tp1_name}' at local move 0 (run move 50)");
    let deep = format!("on TP{tp1} '{tp1_name}' at local move 30 (run move 80)");
    assert!(messages.iter().any(|m| m.contains(&edge)), "{messages:?}");
    assert!(messages.iter().any(|m| m.contains(&deep)), "{messages:?}");
    assert!(
        lines.iter().any(|f| matches!(
            f.diagnostic.evidence,
            Some(DiagnosticEvidence::Move {
                toolpath_id,
                move_index: 0,
                ..
            }) if toolpath_id == tp1
        )),
        "the evidence names the toolpath and the local move"
    );
}

/// CMP-24: the holder-collision sweep builds ONE spatial index per
/// DISTINCT model, not one per toolpath.
///
/// The build is the expensive half of a collision check. Before this row
/// the only entry point built its own index on every call, so a project
/// whose N toolpaths bind one model paid for the same index N times — and
/// the session's answer to that cost was a doc line telling callers not to
/// call it.
#[test]
fn the_collision_sweep_builds_one_index_per_model() {
    fn mesh_model(id: usize, name: &str) -> crate::session::LoadedModel {
        crate::session::LoadedModel {
            id: crate::ids::ModelId::from_raw(id),
            name: name.to_owned(),
            mesh: Some(Arc::new(crate::mesh::make_test_hemisphere(10.0, 8))),
            items: Default::default(),
            path: std::path::PathBuf::from(format!("synthetic://{name}.stl")),
            kind: None,
            units: None,
            enriched_mesh: None,
            winding_report: None,
            load_error: None,
            import_options: Default::default(),
            import_report: None,
            drawing: Default::default(),
        }
    }

    let mut s = make_session();
    s.models.push(mesh_model(0, "one"));
    for _ in 0..3 {
        let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    }
    for index in 0..3 {
        s.results.insert(index, empty_result());
    }

    assert_eq!(
        s.holder_collision_indices().len(),
        1,
        "three toolpaths on one model must share one spatial index"
    );

    // And the hoist is per MODEL, not a blanket "build one": a second model
    // earns a second index.
    s.models.push(mesh_model(1, "two"));
    let mut second = make_tc(s.tools()[0].id.raw());
    second.model_id = crate::ids::ModelId::from_raw(1);
    let _ = s.add_toolpath(0, second).unwrap();
    s.results.insert(3, empty_result());

    assert_eq!(
        s.holder_collision_indices().len(),
        2,
        "a toolpath on a second model needs that model's own index"
    );
}

/// A12: per-toolpath diagnostics carry an `op_kind` snake_case tag so
/// downstream consumers can suppress rapid:cut-ratio signals on
/// drill / pin-drill ops.
#[test]
fn diagnostics_tags_per_tp_with_op_kind() {
    let mut s = make_session_with_two_tps();
    // Both TPs need a result to appear in per_toolpath; cutting_distance
    // is non-zero so the C7 GeneratedEmpty verdict doesn't fire for TP0.
    let mut r = empty_result();
    r.stats.cutting_distance = 100.0;
    s.results.insert(0, r);
    let mut r1 = empty_result();
    r1.stats.cutting_distance = 50.0;
    s.results.insert(1, r1);

    let diag = s.diagnostics();
    assert_eq!(diag.per_toolpath.len(), 2);
    let pocket = diag
        .per_toolpath
        .iter()
        .find(|d| d.name == "test")
        .expect("pocket TP present");
    assert_eq!(pocket.op_kind, "pocket");
    let drill = diag
        .per_toolpath
        .iter()
        .find(|d| d.name == "Pin holes")
        .expect("drill TP present");
    assert_eq!(drill.op_kind, "drill");
}

/// C7: a non-drill toolpath that generated successfully but laid down
/// zero in-material cut emits a GeneratedEmpty verdict naming the TP.
/// Drill toolpaths with zero cutting distance are intentionally
/// exempt — the dexel cutting metric doesn't apply to Z-only ops.
#[test]
fn diagnostics_emits_generated_empty_for_zero_cut_non_drill() {
    let mut s = make_session_with_two_tps();
    s.results.insert(0, empty_result()); // pocket, cutting_distance == 0
    // Drill also has zero cutting_distance but should NOT trigger C7.
    s.results.insert(1, empty_result());

    let diag = s.diagnostics();
    let empty_verdicts: Vec<_> = diag
        .verdicts
        .iter()
        .filter(|v| v.kind == VerdictKind::GeneratedEmpty)
        .collect();
    assert_eq!(
        empty_verdicts.len(),
        1,
        "expected one GeneratedEmpty verdict (pocket); drill must be exempt: {:?}",
        diag.verdicts
    );
    let v = empty_verdicts[0];
    assert_eq!(v.severity, VerdictSeverity::Important);
    assert!(
        v.headline.contains("'test'"),
        "headline should name the offending TP: {}",
        v.headline
    );
    assert_eq!(v.offender_toolpath_ids, vec![s.toolpath_configs[0].id]);
    assert!(!v.fix_hint.is_empty(), "fix_hint must be populated");
}

/// B8: verdicts are severity-ranked (Critical → Important → Polish).
/// When several conditions are present the list returns all of them
/// in priority order instead of picking only one (the old early-exit).
#[test]
fn diagnostics_ranks_verdicts_by_severity() {
    use crate::compute::simulate::{SimBoundary, SimulationResult};
    use crate::dexel_stock::StockCutDirection;
    use crate::stock::stock_mesh::StockMesh;

    let mut s = make_session_with_two_tps();
    // TP0 (pocket): zero cut → C7 GeneratedEmpty (Important).
    s.results.insert(0, empty_result());
    // TP1 (drill): nonzero cut so it stays out of GeneratedEmpty.
    let mut r1 = empty_result();
    r1.stats.cutting_distance = 50.0;
    s.results.insert(1, r1);

    // Inject a simulation result that carries a rapid-through-stock
    // collision on TP0 → triggers a Critical RapidCollision verdict.
    let pocket_tp_id = s.toolpath_configs[0].id;
    s.simulation = Some(SimulationResult {
        mesh: std::sync::Arc::new(StockMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            colors: Vec::new(),
            material_slots: Vec::new(),
        }),
        total_moves: 5,
        deviations: None,
        column_deviations: None,
        boundaries: vec![SimBoundary {
            id: pocket_tp_id,
            name: "test".to_owned(),
            tool_name: "EM".to_owned(),
            start_move: 0,
            end_move: 5,
            direction: StockCutDirection::FromTop,
        }],
        checkpoints: Vec::new(),
        rapid_collisions: vec![crate::stock::collision::RapidCollision {
            move_index: 2,
            start: P3::new(0.0, 0.0, 5.0),
            end: P3::new(0.0, 0.0, -2.5),
        }],
        rapid_collision_move_indices: vec![2],
        cut_trace: None,
        column_grid_cell_mm: 0.5,
        prior_stocks: std::collections::HashMap::new(),
        prior_stock_sources: std::collections::HashMap::new(),
        display_degrade: None,
        group_starts: Vec::new(),
        stock_change_volumes: Vec::new(),
        obstacle_collisions: Vec::new(),
        non_centre_cutting_descents: Vec::new(),
        flute_overreach: Vec::new(),
        body_contacts: Vec::new(),
    });

    let diag = s.diagnostics();
    assert!(
        diag.verdicts.len() >= 2,
        "expected both Critical + Important verdicts; got {:?}",
        diag.verdicts
    );
    // Critical comes before Important.
    assert_eq!(diag.verdicts[0].severity, VerdictSeverity::Critical);
    assert_eq!(diag.verdicts[0].kind, VerdictKind::RapidCollision);
    let importants: Vec<_> = diag
        .verdicts
        .iter()
        .filter(|v| v.severity == VerdictSeverity::Important)
        .collect();
    assert!(
        importants
            .iter()
            .any(|v| v.kind == VerdictKind::GeneratedEmpty),
        "GeneratedEmpty must still surface alongside RapidCollision"
    );
}

/// B1 (verdict half) + A4: rapid-collision verdict names the offending
/// TP, quotes the collision count, cites the worst move's z, and offers
/// a fix hint pointing at retract_z / safe-Z / boundary config.
#[test]
fn diagnostics_rapid_collision_verdict_carries_evidence() {
    use crate::compute::simulate::{SimBoundary, SimulationResult};
    use crate::dexel_stock::StockCutDirection;
    use crate::stock::stock_mesh::StockMesh;

    let mut s = make_session();
    let _ = s.add_toolpath(0, make_tc(s.tools()[0].id.raw())).unwrap();
    let mut r = empty_result();
    r.stats.cutting_distance = 100.0;
    s.results.insert(0, r);

    let tp_id = s.toolpath_configs[0].id;
    s.simulation = Some(SimulationResult {
        mesh: std::sync::Arc::new(StockMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            colors: Vec::new(),
            material_slots: Vec::new(),
        }),
        total_moves: 10,
        deviations: None,
        column_deviations: None,
        boundaries: vec![SimBoundary {
            id: tp_id,
            name: "test".to_owned(),
            tool_name: "EM".to_owned(),
            start_move: 0,
            end_move: 10,
            direction: StockCutDirection::FromTop,
        }],
        checkpoints: Vec::new(),
        rapid_collisions: vec![
            crate::stock::collision::RapidCollision {
                move_index: 1,
                start: P3::new(0.0, 0.0, 5.0),
                end: P3::new(0.0, 0.0, 1.0),
            },
            // Deepest rapid — this should be cited as the worst move.
            crate::stock::collision::RapidCollision {
                move_index: 7,
                start: P3::new(1.0, 1.0, 5.0),
                end: P3::new(1.0, 1.0, -3.25),
            },
        ],
        rapid_collision_move_indices: vec![1, 7],
        cut_trace: None,
        column_grid_cell_mm: 0.5,
        prior_stocks: std::collections::HashMap::new(),
        prior_stock_sources: std::collections::HashMap::new(),
        display_degrade: None,
        group_starts: Vec::new(),
        stock_change_volumes: Vec::new(),
        obstacle_collisions: Vec::new(),
        non_centre_cutting_descents: Vec::new(),
        flute_overreach: Vec::new(),
        body_contacts: Vec::new(),
    });

    let diag = s.diagnostics();
    let v = diag
        .verdicts
        .iter()
        .find(|v| v.kind == VerdictKind::RapidCollision)
        .expect("rapid collision verdict must fire");
    assert_eq!(v.severity, VerdictSeverity::Critical);
    // A4: names the TP.
    assert!(
        v.headline.contains("'test'"),
        "headline names offending TP: {}",
        v.headline
    );
    // Count is quoted.
    assert!(
        v.headline.contains("2 collisions"),
        "headline: {}",
        v.headline
    );
    // Worst-move evidence cites move_index=7 and z=-3.250.
    assert_eq!(v.evidence.move_index, Some(7));
    assert_eq!(v.evidence.count, Some(2));
    assert!(
        v.evidence.z_value.is_some() && (v.evidence.z_value.unwrap_or(0.0) - (-3.25)).abs() < 1e-6,
        "evidence.z_value: {:?}",
        v.evidence.z_value
    );
    // G-RAPIDFRAME: the hint states what was measured and gives no
    // invented fix. A live case lifted to safe Z and then made a G0
    // descent into uncut stock, so "raise retract_z" was wrong advice.
    assert!(
        v.fix_hint
            .contains("Measured: a rapid (G0) move passes through stock"),
        "fix_hint states the measurement: {}",
        v.fix_hint
    );
    assert!(
        !v.fix_hint.contains("retract_z") && !v.fix_hint.contains("Likely cause"),
        "fix_hint gives no speculative cause or fix: {}",
        v.fix_hint
    );
    assert_eq!(v.offender_toolpath_ids, vec![tp_id]);
}

// ── P1: op-kind-aware air-cut thresholds ──────────────────────

use crate::compute::operation_configs::{
    Adaptive3dConfig, AlignmentPinDrillConfig, DropCutterConfig, ProjectCurveConfig,
};
use crate::stock::simulation_cut::SimulationToolpathCutSummary;

fn make_tp(id: usize, name: &str, op: OperationConfig) -> ToolpathConfig {
    ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(id),
        name: name.to_owned(),
        enabled: true,
        operation: op,
        dressups: DressupConfig::default(),
        heights: HeightsConfig::default(),
        tool_id: Some(crate::ids::ToolId::from_raw(0)),
        model_id: crate::ids::ModelId::from_raw(0),
        pre_gcode: None,
        post_gcode: None,
        boundary: BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: crate::session::StockSource::Fresh,
        coolant: CoolantMode::Off,
        debug_options: ToolpathDebugOptions::default(),
        feeds_provenance: crate::feeds::FeedsProvenance::default(),
        rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
        planner_origin: None,
    }
}

fn summary(id: usize, air_pct: f64) -> SimulationToolpathCutSummary {
    let total = 100.0;
    SimulationToolpathCutSummary {
        toolpath_id: ToolpathId::from_raw(id),
        sample_count: 0,
        total_runtime_s: total,
        cutting_runtime_s: total * (1.0 - air_pct / 100.0),
        rapid_runtime_s: 0.0,
        air_cut_time_s: total * air_pct / 100.0,
        low_engagement_time_s: 0.0,
        average_engagement: 0.0,
        peak_chipload_mm_per_tooth: 0.0,
        peak_axial_doc_mm: 0.0,
        peak_plunge_descent_mm: 0.0,
        total_removed_volume_est_mm3: 0.0,
        average_mrr_mm3_s: 0.0,
        metrics_not_applicable: false,
        per_kinematics: std::collections::BTreeMap::new(),
        runtime_by_intent: None,
    }
}

#[test]
fn air_cut_offenders_silent_on_sparse_project_curve() {
    // Wanaka TP3 rivers: sparse-by-construction air-cut is intrinsic, not
    // a defect. W5B-F4: the fixture used to be 92.1, the pre-swept-kernel
    // reading the old 97 band was fitted to. Under the shipped swept
    // kernel the SAME project's rivers read 15.97 (lakes 10.90), so the
    // fixture now carries the measured post-flip number and the band is 60
    // (`DELTA_w5b_f4_aircut_DECISION.md` §3.d / §5.2). 92.1 is no longer a
    // ProjectCurve baseline anywhere in the repo — it was the artifact.
    let tps = vec![make_tp(
        0,
        "Rivers (back)",
        OperationConfig::ProjectCurve(ProjectCurveConfig::default()),
    )];
    let sums = vec![summary(0, 15.97)];
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert!(
        offenders.is_empty(),
        "ProjectCurve at baseline air-cut should not warn; got {offenders:?}"
    );
}

#[test]
fn air_cut_offenders_silent_on_adaptive3d_below_threshold() {
    // Wanaka TP1: 28.5% air-cut on Adaptive3d should be silent.
    let tps = vec![make_tp(
        0,
        "Back Rough",
        OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
    )];
    let sums = vec![summary(0, 28.5)];
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert!(
        offenders.is_empty(),
        "Adaptive3d below 40% threshold should be silent; got {offenders:?}"
    );
}

#[test]
fn air_cut_offenders_silent_on_drop_cutter_finish() {
    // Wanaka TP7: 11.5% air-cut on DropCutter is healthy.
    let tps = vec![make_tp(
        0,
        "3D Finish 6",
        OperationConfig::DropCutter(DropCutterConfig::default()),
    )];
    let sums = vec![summary(0, 11.5)];
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert!(offenders.is_empty(), "DropCutter at 11.5% should be silent");
}

#[test]
fn air_cut_gate_ignores_disabled_toolpaths() {
    // Census D5. A disabled toolpath is not part of the job, but its
    // summary survives the toggle, so the verdict used to keep warning
    // about an op that will never run — with no way to silence it. The
    // sibling plunge-stress scan has always checked `enabled`.
    let mut tps = vec![make_tp(
        0,
        "Switched Off",
        OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
    )];
    let sums = vec![summary(0, 60.0)];
    assert_eq!(
        air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default())
            .offenders
            .len(),
        1,
        "enabled toolpath over the band must warn"
    );

    tps[0].enabled = false;
    assert!(
        air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default())
            .offenders
            .is_empty(),
        "a disabled toolpath must not raise a verdict"
    );
}

#[test]
fn air_cut_offenders_carry_their_own_id_not_a_name_lookup() {
    // Census D6 / R-7. Two toolpaths, same name, only the SECOND over
    // the band. Resolving the offender by name found the first match and
    // pointed the operator at the innocent toolpath.
    let tps = vec![
        make_tp(
            0,
            "Rough",
            OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
        ),
        make_tp(
            1,
            "Rough",
            OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
        ),
    ];
    let sums = vec![summary(0, 5.0), summary(1, 60.0)];
    let scan = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default());
    assert_eq!(scan.offenders.len(), 1);
    assert_eq!(
        scan.offenders[0].id,
        ToolpathId::from_raw(1),
        "the offender must be the toolpath that actually breached, not the \
         first one sharing its name"
    );
}

#[test]
fn air_cut_gate_abstains_instead_of_warning_when_engagement_is_unmeasurable() {
    // Checkpoint D Q2. The census's shallow arm: a pass under the 0.05 mm
    // fresh-material floor reads ~96% air cut while removing material
    // perfectly well. RED-FIRST: with an empty (all-measurable) report
    // the gate fires, which is the shipped behaviour and the defect.
    use crate::stock::sim_measurability::{
        Measurability, MeasurabilityReason, MeasurabilityReport, MetricMeasurability, SimMetric,
    };

    let tps = vec![make_tp(
        0,
        "Spring Pass",
        OperationConfig::Pocket(PocketConfig::default()),
    )];
    let sums = vec![summary(0, 95.9)];

    let fired = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default());
    assert_eq!(
        fired.offenders.len(),
        1,
        "without a measurability report the gate compares the unmeasurable \
         number against the band and warns — this is the behaviour being fixed"
    );
    assert!(fired.abstentions.is_empty());

    // GREEN: told the metric is not a measurement, the gate declines.
    let reason = MeasurabilityReason::BelowFreshMaterialFloor {
        peak_removed_mm: 0.02,
        floor_mm: 0.05,
        blind_fraction: 0.98,
    };
    let report = MeasurabilityReport {
        entries: vec![MetricMeasurability {
            toolpath_id: ToolpathId::from_raw(0),
            metric: SimMetric::AirCut,
            measurability: Measurability::NotMeasurable(reason),
        }],
        cell_mm: Some(0.25),
    };
    let scan = air_cut_offenders_for_toolpaths(&sums, &tps, &report);
    assert!(
        scan.offenders.is_empty(),
        "a NotMeasurable metric must stop feeding its gate; got {:?}",
        scan.offenders
    );
    assert_eq!(
        scan.abstentions.len(),
        1,
        "the abstention must be RECORDED, not swallowed — a silent decline \
         is indistinguishable from a pass"
    );
    assert_eq!(scan.abstentions[0].name, "Spring Pass");
}

#[test]
fn air_cut_gate_still_warns_when_the_metric_is_only_degraded() {
    // `Degraded` is not an abstention: the reading still describes the
    // measurable majority of the pass, and declining there would hide
    // more than it protects.
    use crate::stock::sim_measurability::{
        Measurability, MeasurabilityReason, MeasurabilityReport, MetricMeasurability, SimMetric,
    };

    let tps = vec![make_tp(
        0,
        "Mostly Measured",
        OperationConfig::Pocket(PocketConfig::default()),
    )];
    let sums = vec![summary(0, 95.9)];
    let report = MeasurabilityReport {
        entries: vec![MetricMeasurability {
            toolpath_id: ToolpathId::from_raw(0),
            metric: SimMetric::AirCut,
            measurability: Measurability::Degraded(MeasurabilityReason::BelowFreshMaterialFloor {
                peak_removed_mm: 0.02,
                floor_mm: 0.05,
                blind_fraction: 0.2,
            }),
        }],
        cell_mm: Some(0.25),
    };
    let scan = air_cut_offenders_for_toolpaths(&sums, &tps, &report);
    assert_eq!(scan.offenders.len(), 1, "Degraded must NOT abstain");
    assert!(scan.abstentions.is_empty());
}

#[test]
fn air_cut_offenders_warns_on_adaptive3d_above_threshold() {
    // 60% air-cut on Adaptive3d is well above the 40% high-water mark.
    let tps = vec![make_tp(
        0,
        "Bad Rough",
        OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
    )];
    let sums = vec![summary(0, 60.0)];
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert_eq!(offenders.len(), 1, "Adaptive3d at 60% should warn");
    assert_eq!(offenders[0].name, "Bad Rough");
    assert!((offenders[0].air_cut_pct - 60.0).abs() < 1e-6);
}

#[test]
fn air_cut_offenders_warns_on_drop_cutter_above_threshold() {
    // 55% air-cut on DropCutter exceeds the 45% finish threshold.
    // W5B-F4: the fixture used to be 40.0 against a 30 band. 40 is now
    // INSIDE the measured defect-free finish cluster (34.3–42.5 on clean
    // geometry with the correct tool), so a test that called 40 "sloppy"
    // was pinning a false alarm. 55 is above the cluster and matches the
    // real offenders the band is for — the 3D golden's stacked waterline
    // (54.26) and wanaka tp9 pencil (55.83).
    let tps = vec![make_tp(
        0,
        "Sloppy Finish",
        OperationConfig::DropCutter(DropCutterConfig::default()),
    )];
    let sums = vec![summary(0, 55.0)];
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert_eq!(offenders.len(), 1, "DropCutter at 55% should warn");
}

#[test]
fn air_cut_offenders_warns_on_project_curve_near_total_air() {
    // 99% air-cut on ProjectCurve indicates a misconfigured TP — flag it.
    let tps = vec![make_tp(
        0,
        "Empty Rivers",
        OperationConfig::ProjectCurve(ProjectCurveConfig::default()),
    )];
    let sums = vec![summary(0, 99.0)];
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert_eq!(offenders.len(), 1, "ProjectCurve at 99% should warn");
}

#[test]
fn air_cut_offenders_suppresses_drill_ops_entirely() {
    // Drill kinematics: air-cut metric is unusable. Never warn.
    let tps = vec![make_tp(
        0,
        "Pin Drill",
        OperationConfig::AlignmentPinDrill(AlignmentPinDrillConfig::default()),
    )];
    let sums = vec![summary(0, 100.0)]; // dexel reports 100% always
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert!(
        offenders.is_empty(),
        "AlignmentPinDrill must never trigger air-cut warning (P4 suppression)"
    );
}

// ── P2: plunge-stress gate at session level ──────────────────

fn make_tapered_ball_tool(diameter: f64) -> ToolConfig {
    let mut t = ToolConfig::test_default(ToolId::from_raw(0), ToolType::TaperedBallNose);
    t.diameter = diameter; // tip diameter
    t.shaft_diameter = (diameter + 2.0).max(3.0);
    t.set_taper_half_angle(ToolFact::Stated(7.0));
    t
}

fn make_tp_with_plunge(
    id: usize,
    name: &str,
    op: OperationConfig,
    plunge_rate: f64,
) -> ToolpathConfig {
    let mut tc = make_tp(id, name, op);
    tc.operation.as_params_mut().set_plunge_rate(plunge_rate);
    tc
}

#[test]
fn plunge_stress_warns_on_wanaka_tp7_pattern() {
    // 1 mm tapered ball at 750 mm/min plunge — the TP7 finding.
    let mut s = ProjectSession::new_empty();
    let _ = s.add_tool(make_tapered_ball_tool(1.0));
    let tp = make_tp_with_plunge(
        0,
        "3D Finish 6",
        OperationConfig::DropCutter(DropCutterConfig::default()),
        750.0,
    );
    let _ = s.add_toolpath(0, tp).unwrap();
    let offenders = plunge_stress_offenders_for_session(&s);
    assert_eq!(offenders.len(), 1);
    assert_eq!(offenders[0].0, "3D Finish 6");
    assert!((offenders[0].1 - 750.0).abs() < 1e-6);
    assert!((offenders[0].2 - 150.0).abs() < 1e-6);
}

#[test]
fn plunge_stress_silent_for_flat_em_at_750() {
    // 6 mm flat end-mill at 750 mm/min — no cap applies.
    let mut s = ProjectSession::new_empty();
    let tp = make_tp_with_plunge(
        0,
        "Back Rough",
        OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
        750.0,
    );
    let _ = s.add_toolpath(0, tp).unwrap();
    let offenders = plunge_stress_offenders_for_session(&s);
    assert!(
        offenders.is_empty(),
        "flat EM should be silent on plunge stress; got {offenders:?}"
    );
}

#[test]
fn plunge_stress_silent_when_at_or_below_cap() {
    // 1 mm tapered ball at 150 mm/min — exactly at cap.
    let mut s = ProjectSession::new_empty();
    let _ = s.add_tool(make_tapered_ball_tool(1.0));
    let tp = make_tp_with_plunge(
        0,
        "Engrave",
        OperationConfig::ProjectCurve(ProjectCurveConfig::default()),
        150.0,
    );
    let _ = s.add_toolpath(0, tp).unwrap();
    let offenders = plunge_stress_offenders_for_session(&s);
    assert!(offenders.is_empty(), "150 mm/min on 1 mm TB is at cap");
}

#[test]
fn plunge_stress_ignores_disabled_toolpaths() {
    let mut s = ProjectSession::new_empty();
    let _ = s.add_tool(make_tapered_ball_tool(1.0));
    let mut tp = make_tp_with_plunge(
        0,
        "Disabled",
        OperationConfig::DropCutter(DropCutterConfig::default()),
        750.0,
    );
    tp.enabled = false;
    let _ = s.add_toolpath(0, tp).unwrap();
    let offenders = plunge_stress_offenders_for_session(&s);
    assert!(offenders.is_empty(), "disabled TPs should be ignored");
}

#[test]
fn air_cut_offenders_isolates_bad_tp_in_mixed_project() {
    // Wanaka-like mix: ProjectCurve at its measured post-flip baseline
    // (noise) + Adaptive3d at 60% (signal). Only the Adaptive3d should be
    // flagged. W5B-F4: the ProjectCurve arm was 92.0 — the pre-swept
    // artifact reading; the same project's rivers now read 15.97.
    let tps = vec![
        make_tp(
            0,
            "Rivers",
            OperationConfig::ProjectCurve(ProjectCurveConfig::default()),
        ),
        make_tp(
            1,
            "Bad Rough",
            OperationConfig::Adaptive3d(Adaptive3dConfig::default()),
        ),
    ];
    let sums = vec![summary(0, 15.97), summary(1, 60.0)];
    let offenders = air_cut_offenders_for_toolpaths(&sums, &tps, &Default::default()).offenders;
    assert_eq!(offenders.len(), 1);
    assert_eq!(offenders[0].name, "Bad Rough");
}

// ── strategy advisor: optimized-candidate modulation (step 5) ────

/// Load `ux_3d_terrain.toml` and add an AS013-shape adaptive3d op with the
/// given clearing strategy — mirrors the `strategy_advisor_smoke` fixture
/// so the advisor's per-candidate optimization can be exercised in-crate
/// (the private `optimized_candidate` is not reachable from the integration
/// test).
fn terrain_adaptive3d_session(strategy: ClearingStrategy) -> ProjectSession {
    use crate::compute::operation_configs::{
        Adaptive3dConfig, Adaptive3dEntryStyle, RegionOrdering,
    };
    let toml_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test_data/ux_3d_terrain.toml");
    let mut session = ProjectSession::load(&toml_path).expect("load ux_3d_terrain");
    let tool_id = session
        .tools()
        .iter()
        .find(|t| (t.diameter - 6.0).abs() < 1e-6)
        .map(|t| t.id.raw())
        .expect("ux_3d_terrain.toml defines a 6 mm end mill");
    let model_id = session
        .models()
        .iter()
        .find(|m| m.mesh.is_some())
        .map(|m| m.id)
        .expect("ux_3d_terrain.toml loads terrain_small.stl");
    let adaptive3d = Adaptive3dConfig {
        entry_clearance_mm: 0.5,
        ramp_feed_rate: None,
        trochoid_cap_mult: 1.6,
        engagement_measure: crate::adaptive::EngagementMeasure::DiskArea,
        stepover: Some(1.2),
        depth_per_pass: Some(3.0),
        stock_to_leave_axial: 0.5,
        feed_rate: Some(2500.0),
        plunge_rate: Some(500.0),
        tolerance: 0.25,
        min_cutting_radius: 0.0,
        entry_style: Adaptive3dEntryStyle::Plunge,
        ramp_angle_deg: crate::feeds::entry_rule::EntryAngle::Stated(3.0),
        helix_radius_factor: 0.4,
        helix_pitch: 1.0,
        detect_flat_areas: false,
        region_ordering: RegionOrdering::Global,
        clearing_strategy: strategy,
        spindle_rpm: Some(18_000),
        min_region_cut_length_mm: 0.0,
        max_stay_down_distance_mm: Some(0.0),
        stay_down_clearance_mm: 0.5,
        contour_each_level: false,
        rest_max_region_area_mm2: None,
        rest_max_region_width_mm: None,
    };
    let tc = ToolpathConfig {
        shoe: Default::default(),
        feeds_lock: Default::default(),
        id: ToolpathId::from_raw(0),
        name: "AS013 adaptive3d".to_owned(),
        enabled: true,
        operation: OperationConfig::Adaptive3d(adaptive3d),
        dressups: DressupConfig::for_op(crate::compute::catalog::OperationType::Adaptive3d),
        heights: HeightsConfig::default(),
        tool_id: Some(crate::ids::ToolId::from_raw(tool_id)),
        model_id,
        pre_gcode: None,
        post_gcode: None,
        boundary: BoundaryConfig::default(),
        boundary_inherit: true,
        stock_source: crate::compute::config::StockSource::default(),
        coolant: CoolantMode::Off,
        debug_options: ToolpathDebugOptions::default(),
        feeds_provenance: crate::feeds::FeedsProvenance::default(),
        rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
        planner_origin: None,
    };
    let _ = session
        .add_toolpath(0, tc)
        .expect("add adaptive3d toolpath");
    session
}

/// Integration step 7.4b: the project value `geodesic_adaptive` reaches
/// the arm through the session door (config → `ClearingStrategy3d` →
/// dispatch → dressups). The arm writes feed caps, and no cut leaves the
/// session over its cap.
#[test]
fn geodesic_adaptive_generates_through_the_session() {
    let mut session = terrain_adaptive3d_session(ClearingStrategy::GeodesicAdaptive);
    // A wide stepover and one deep level keep the debug build short; the
    // test proves the wiring, not the plan.
    let _ = session
        .set_toolpath_param(0, "stepover", serde_json::json!(3.0))
        .expect("set the stepover");
    let _ = session
        .set_toolpath_param(0, "depth_per_pass", serde_json::json!(30.0))
        .expect("set Depth/Pass");
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .expect("generate the Geodesic Adaptive op");
    let tp = session
        .result_at(0)
        .expect("the op has a result")
        .toolpath();
    let capped: Vec<_> = tp.moves.iter().filter(|m| m.feed_cap.is_some()).collect();
    assert!(
        !capped.is_empty(),
        "the arm wrote no feed cap ({} moves); the value did not reach the arm",
        tp.moves.len()
    );
    for m in capped {
        let (Some(feed), Some(cap)) = (cut_move_feed(m), m.feed_cap) else {
            continue;
        };
        assert!(feed <= cap, "a cut leaves at {feed}, over its cap {cap}");
    }
}

fn cut_move_feed(m: &crate::toolpath::Move) -> Option<f64> {
    match m.move_type {
        crate::toolpath::MoveType::Linear { feed_rate }
        | crate::toolpath::MoveType::ArcCW { feed_rate, .. }
        | crate::toolpath::MoveType::ArcCCW { feed_rate, .. } => Some(feed_rate),
        crate::toolpath::MoveType::Rapid => None,
    }
}

/// Step-5 sentry: the advisor times the *modulated* path, not the raw
/// Suggest-feed path. Proves `optimized_candidate` rewrites at least one
/// cut-move feed (so the wall-clock the advisor compares reflects F-039
/// optimization) and returns a modelled binding regime. If step 5 were
/// reverted to timing raw paths this test fails: feeds would be untouched.
///
/// The subject is the modulation step, not the strategy: since removal
/// step R2 the candidate is Contour Parallel (was ContourSpiral).
#[test]
fn advisor_modulates_candidate_feeds_before_timing() {
    // Removal step R2: ContourSpiral left the config. The subject of this
    // test is the modulation step the advisor runs on a candidate, not the
    // strategy, so the candidate is Contour Parallel, the other advisor
    // candidate, which plans this terrain in seconds (Geodesic Adaptive
    // takes minutes here in a debug build).
    let mut session = terrain_adaptive3d_session(ClearingStrategy::ContourParallel);
    let cancel = AtomicBool::new(false);
    let resolved = session
        .resolve_generation_inputs(0, &cancel)
        .expect("resolve generation inputs for the adaptive3d op");

    // Build the raw candidate path exactly as `recommend_clearing_strategy`
    // does (minus the Suggest load-limit — modulation rewrites whatever
    // feeds the planned path carries, so the commanded 2500 mm/min is a
    // fair starting point for the "did feeds change?" check).
    let findings = std::cell::RefCell::new(crate::compute::execute::GenerationFindings::default());
    let stock_material = session.stock_config().material.clone();
    let ctx = crate::compute::execute::ExecutionContext {
        mesh: resolved.mesh.as_deref(),
        index: resolved.spatial_index(),
        selection: crate::compute::execute::SelectionInputs::resolved(&resolved.selection),
        material: Some(&stock_material),
        territory_inputs: crate::compute::execute::TerritoryInputs::default()
            .boundary(resolved.pre_boundary.as_ref()),
        ..crate::compute::execute::ExecutionContext::new(
            &findings,
            &resolved.tool_def,
            &resolved.tool,
            &resolved.heights,
            &resolved.cutting_levels,
            &resolved.emission_stock_bbox,
            &cancel,
        )
    };
    let annotated = crate::compute::execute::execute_operation_annotated(&ctx, &resolved.operation)
        .expect("plan the spiral candidate");
    let annotated_arc = Arc::new(annotated);
    let raw_feeds: Vec<Option<f64>> = annotated_arc
        .toolpath
        .moves
        .iter()
        .map(cut_move_feed)
        .collect();

    // WP14a moved the optimizer behind the captured `AdvisorContext`, so
    // the test reads the same context the job's step (ii) reads.
    // A2 (point mode): since R5 (2026-09-23) the 6 mm flat-end adaptive
    // cells in the four woods resolve the printed Amana Spektra rows,
    // which print one value (a maximum, no minimum). The fixture's
    // softwood stock gives a point, and the advisor optimises the
    // candidate capped at the point with no floor. Before A2 this arm
    // returned `None` (the advisor had no band there).
    let changed_cut_feeds = |modulated: &crate::toolpath::Toolpath| {
        modulated
            .moves
            .iter()
            .zip(&raw_feeds)
            .filter(|(m, raw)| match (cut_move_feed(m), raw) {
                (Some(a), Some(b)) => (a - b).abs() > 0.5,
                _ => false,
            })
            .count()
    };
    let handle = session
        .capture_recommend_clearing_strategy(0, &cancel)
        .expect("capture the advisor job for the adaptive3d op");
    let softwood_target = crate::tool_load::chip_target_for_toolpath(
        &handle.context.stock.material,
        handle
            .context
            .stored_tool
            .as_ref()
            .expect("the stored toolpath has a bound cutter"),
        &handle.context.stored_operation,
        handle.context.toolpath_id,
        None,
    );
    assert!(
        matches!(
            softwood_target,
            Some(crate::tool_load::ChipTarget::Point(_))
        ),
        "the softwood 6 mm adaptive cell resolves a one-value Spektra row, so its \
         target is a point; got {softwood_target:?}"
    );
    let (point_modulated, _point_regime) = optimized_candidate(
        &handle.context,
        &annotated_arc,
        &resolved.tool,
        &resolved.operation,
        &cancel,
    )
    .expect("A2: the advisor optimizes the candidate capped at the printed point");
    assert_eq!(
        point_modulated.moves.len(),
        annotated_arc.toolpath.moves.len(),
        "modulation rewrites feeds, not geometry"
    );
    let point_changed = changed_cut_feeds(&point_modulated);
    assert!(
        point_changed > 0,
        "A2: on a point cell ConstrainedMax modulation must rewrite at least one \
         cut-move feed before the advisor times the path"
    );

    // Aluminium 6061 resolves `amana-flat-aluminum-adaptive-6000-3f`
    // (0.018–0.035 mm/tooth, both limits printed), so the advisor has a
    // band and modulates. The material is not one the R1 judgement covers,
    // so nothing refuses the cell. This arm is the two-limit band witness.
    {
        let mut stock = session.stock_config().clone();
        stock.material = crate::material::Material::Aluminum {
            alloy: crate::material::AluminumAlloy::Alloy6061T6,
        };
        let _effects = session
            .apply(crate::session::Command::SetStockConfig(
                crate::session::SetStockConfigArgs {
                    stock: Box::new(stock),
                },
            ))
            .expect("set the aluminium stock");
    }
    let handle = session
        .capture_recommend_clearing_strategy(0, &cancel)
        .expect("capture the advisor job for the adaptive3d op");
    let aluminium_target = crate::tool_load::chip_target_for_toolpath(
        &handle.context.stock.material,
        handle
            .context
            .stored_tool
            .as_ref()
            .expect("the stored toolpath has a bound cutter"),
        &handle.context.stored_operation,
        handle.context.toolpath_id,
        None,
    );
    assert!(
        matches!(
            aluminium_target,
            Some(crate::tool_load::ChipTarget::Band(_))
        ),
        "the aluminium adaptive cell resolves a two-limit row; got {aluminium_target:?}"
    );
    let (modulated, regime) = optimized_candidate(
        &handle.context,
        &annotated_arc,
        &resolved.tool,
        &resolved.operation,
        &cancel,
    )
    .expect("advisor optimizes the candidate on a two-limit band");

    // Geometry is untouched; only feeds change.
    assert_eq!(
        modulated.moves.len(),
        annotated_arc.toolpath.moves.len(),
        "modulation rewrites feeds, not geometry"
    );
    let changed = changed_cut_feeds(&modulated);
    assert!(
        changed > 0,
        "ConstrainedMax modulation must rewrite at least one cut-move feed \
         before the advisor times the path (else it's timing the raw path)"
    );
    assert!(
        matches!(
            regime,
            crate::machine::strategy_advisor::LoadRegime::ToolLimited
                | crate::machine::strategy_advisor::LoadRegime::MachineLimited
                | crate::machine::strategy_advisor::LoadRegime::Unconstrained
        ),
        "regime must be a modelled binding value derived from the optimized path"
    );
}

// ── strategy advisor: the mode of the project switch (P35 part C) ────

/// The planned path of the stored adaptive3d op of `session`, as the
/// advisor plans a candidate: no dressup, no recorder.
fn planned_candidate(
    session: &ProjectSession,
) -> (
    ResolvedGenInputs,
    Arc<crate::trace::toolpath_spans::AnnotatedToolpath>,
) {
    let cancel = AtomicBool::new(false);
    let resolved = session
        .resolve_generation_inputs(0, &cancel)
        .expect("resolve generation inputs for the adaptive3d op");
    let findings = std::cell::RefCell::new(crate::compute::execute::GenerationFindings::default());
    let stock_material = session.stock_config().material.clone();
    let annotated = {
        let ctx = crate::compute::execute::ExecutionContext {
            mesh: resolved.mesh.as_deref(),
            index: resolved.spatial_index(),
            selection: crate::compute::execute::SelectionInputs::resolved(&resolved.selection),
            material: Some(&stock_material),
            territory_inputs: crate::compute::execute::TerritoryInputs::default()
                .boundary(resolved.pre_boundary.as_ref()),
            ..crate::compute::execute::ExecutionContext::new(
                &findings,
                &resolved.tool_def,
                &resolved.tool,
                &resolved.heights,
                &resolved.cutting_levels,
                &resolved.emission_stock_bbox,
                &cancel,
            )
        };
        crate::compute::execute::execute_operation_annotated(&ctx, &resolved.operation)
            .expect("plan the candidate")
    };
    (resolved, Arc::new(annotated))
}

/// The terrain session of the P35 advisor tests: Contour Parallel with a
/// wide stepover and deep levels, so a debug build plans and simulates
/// the candidate in seconds. The tests prove the mode, not the plan.
fn light_terrain_session() -> ProjectSession {
    let mut session = terrain_adaptive3d_session(ClearingStrategy::ContourParallel);
    for (param, value) in [("stepover", 3.0), ("depth_per_pass", 6.0)] {
        let _ = session
            .set_toolpath_param(0, param, serde_json::json!(value))
            .expect("set the dial");
    }
    session
}

/// The time (s) the advisor gives a path: the integrator call of
/// `machine::strategy_advisor::recommend_strategy`.
fn advisor_time_s(session: &ProjectSession, toolpath: &crate::toolpath::Toolpath) -> f64 {
    let machine = session.machine();
    crate::machine::kinematics::compute_cycle_time(
        toolpath,
        &machine.effective_kinematics(),
        machine.max_feed_mm_min,
        machine.max_feed_mm_min,
    )
}

/// Write the project switch and give the advisor's path of the candidate
/// under it: `None` when the advisor times the planned path.
fn advisor_path_under(
    session: &mut ProjectSession,
    switch: crate::session::FeedModulationSwitch,
    resolved: &ResolvedGenInputs,
    candidate: &Arc<crate::trace::toolpath_spans::AnnotatedToolpath>,
) -> Option<crate::toolpath::Toolpath> {
    let cancel = AtomicBool::new(false);
    let _ = session
        .apply(crate::session::Command::SetFeedModulation(
            crate::session::SetFeedModulationArgs { switch },
        ))
        .expect("write the switch");
    let handle = session
        .capture_recommend_clearing_strategy(0, &cancel)
        .expect("capture the advisor job");
    optimized_candidate(
        &handle.context,
        candidate,
        &resolved.tool,
        &resolved.operation,
        &cancel,
    )
    .map(|(path, _regime)| path)
}

/// P35 part C (operator ruling 2026-11-16, "Read the switch"): the advisor
/// times each candidate in the mode of the project switch. Before P35 it
/// stated the full mode whatever the switch said, so the three settings
/// gave one time.
///
/// - `full`: some cut feed is above the planned feed (non-vacuity: full
///   lifts feeds on this fixture).
/// - `cap_only`: no cut feed is above the planned feed, and the time is
///   longer than the `full` time.
/// - `off`: the advisor times the planned path (no modulation).
#[test]
#[expect(
    clippy::print_stderr,
    reason = "the three times are the record of the step"
)]
fn the_advisor_times_a_candidate_in_the_mode_of_the_switch_p35() {
    use crate::session::FeedModulationSwitch;
    let mut session = light_terrain_session();
    let (resolved, candidate) = planned_candidate(&session);
    let planned: Vec<Option<f64>> = candidate.toolpath.moves.iter().map(cut_move_feed).collect();
    let above_planned = |path: &crate::toolpath::Toolpath| {
        path.moves
            .iter()
            .zip(&planned)
            .filter(|(m, before)| match (cut_move_feed(m), before) {
                (Some(after), Some(before)) => after > before + 0.5,
                _ => false,
            })
            .count()
    };

    let full = advisor_path_under(
        &mut session,
        FeedModulationSwitch::Full,
        &resolved,
        &candidate,
    )
    .expect("full: the advisor modulates the candidate");
    let cap = advisor_path_under(
        &mut session,
        FeedModulationSwitch::CapOnly,
        &resolved,
        &candidate,
    )
    .expect("cap only: the advisor modulates the candidate");
    let off = advisor_path_under(
        &mut session,
        FeedModulationSwitch::Off,
        &resolved,
        &candidate,
    );

    let (t_full, t_cap, t_planned) = (
        advisor_time_s(&session, &full),
        advisor_time_s(&session, &cap),
        advisor_time_s(&session, &candidate.toolpath),
    );
    eprintln!(
        "advisor candidate time: full {t_full:.2} s, cap only {t_cap:.2} s, planned {t_planned:.2} s; \
         feeds above the planned feed: full {}, cap only {}",
        above_planned(&full),
        above_planned(&cap)
    );
    assert!(
        above_planned(&full) > 0,
        "non-vacuity: the full mode lifts a feed above the planned feed on this fixture"
    );
    assert_eq!(
        above_planned(&cap),
        0,
        "cap only: no feed of the candidate is above its planned feed"
    );
    assert!(
        t_cap > t_full,
        "the cap-only time ({t_cap:.2} s) is longer than the full time ({t_full:.2} s)"
    );
    assert!(
        off.is_none(),
        "off: the advisor modulates nothing, and the caller times the planned path"
    );
}

/// P35 part C: the advisor's time of a candidate against a
/// `run_simulation` of that candidate in the same mode. The stored op is
/// the candidate op, with every dressup off.
///
/// The two are NOT one computation. The advisor simulates the planned
/// path alone on fresh stock at the automatic resolution. `run_simulation`
/// reads the stored result, after the session stages (the boundary clip,
/// the entry step), at the stored resolution. The test holds the gap that
/// was measured on this fixture (see the assertion).
#[test]
#[expect(
    clippy::print_stderr,
    reason = "the measured gap is the record of the step"
)]
fn the_advisor_time_is_the_time_of_a_simulation_in_the_same_mode_p35() {
    use crate::session::FeedModulationSwitch;
    for switch in [FeedModulationSwitch::CapOnly, FeedModulationSwitch::Full] {
        let mut session = light_terrain_session();
        let dressups = crate::compute::config::DressupConfig {
            entry_style: crate::compute::config::DressupEntryStyle::None,
            link_moves: None,
            lead_in_out: None,
            arc_fitting: None,
            segment_merge: None,
            dogbone: None,
            feed_optimization: false,
            optimize_rapid_order: false,
            ..crate::compute::config::DressupConfig::default()
        };
        let _ = session
            .apply(crate::session::Command::SetDressupConfig(
                crate::session::SetDressupConfigArgs {
                    index: 0,
                    dressups: Box::new(dressups),
                },
            ))
            .expect("every dressup off");
        let (resolved, candidate) = planned_candidate(&session);
        let advisor = advisor_path_under(&mut session, switch, &resolved, &candidate)
            .expect("the advisor modulates the candidate");
        let t_advisor = advisor_time_s(&session, &advisor);

        let cancel = AtomicBool::new(false);
        session
            .generate_toolpath(0, &cancel)
            .expect("generate the stored op");
        let _ = session
            .run_simulation(
                &SimulationOptions::default(),
                &cancel,
                &crate::budget::MemoryRoom::UNLIMITED,
            )
            .expect("the simulation runs");
        let stored = session.result_at(0).expect("a result").toolpath().clone();
        let t_sim = advisor_time_s(&session, &stored);
        let gap = (t_advisor - t_sim).abs() / t_sim;
        eprintln!(
            "{}: advisor {t_advisor:.2} s ({} moves), run_simulation {t_sim:.2} s ({} moves), \
             gap {:.2} %",
            switch.word(),
            advisor.moves.len(),
            stored.moves.len(),
            100.0 * gap
        );
        assert!(
            gap < ADVISOR_SIMULATION_GAP,
            "{}: the advisor time {t_advisor:.2} s is {:.2} % from the simulation time \
             {t_sim:.2} s",
            switch.word(),
            100.0 * gap
        );
    }
}

/// The relative gap that the test takes as "equal": a float slack. The
/// two times come from the same path with the same feeds, through the
/// same integrator (measured 2026-11-16: 0.00 % in each mode).
const ADVISOR_SIMULATION_GAP: f64 = 1e-6;

// ── DerivedRestRegions boundary (P2.2) ───────────────────────

fn derived_boundary(source_id: usize) -> BoundaryConfig {
    BoundaryConfig {
        enabled: true,
        source: crate::compute::config::BoundarySource::DerivedRestRegions {
            source_toolpath_id: ToolpathId::from_raw(source_id),
        },
        ..BoundaryConfig::default()
    }
}

/// A minimal cached generation result whose annotated toolpath carries
/// (or lacks) `rest_regions`, for staleness-precondition tests.
fn fake_result_with_regions(
    regions: Option<Vec<crate::polygon::Polygon2>>,
) -> ToolpathComputeResult {
    let mut at =
        crate::trace::toolpath_spans::AnnotatedToolpath::new(crate::toolpath::Toolpath::new());
    at.produced.rest_regions = regions.map(Arc::new);
    ToolpathComputeResult {
        op_data: crate::ops::drill_op::OpData::Toolpath(Arc::new(at)),
        stats: ToolpathStats {
            move_count: 0,
            cutting_distance: 0.0,
            rapid_distance: 0.0,
            // Not measured: this fake never ran a cascade, planned no
            // bands and emitted no centrelines.
            truncated_core_mm2: None,
            untouched_material_mm2: None,
            reached_uncut_estimate_mm2: None,
            dropped_band: None,
            tip_float: None,
            derived_stepovers: Vec::new(),
            clipped_band: None,
            ramp_reach_clamp: None,
            claims_reference: None,
            zero_removal: None,
            buried_curve: None,
            selection_note: None,
            tab_placement: None,
            offset_library_failures: None,
            boundary_clip_dropped: None,
            // Nor a waterline ladder (R3 / R4).
            waterline_ladder: None,
            inert_claims_dial: None,
            // Nor did it run a rest-region extraction (F3).
            region_cap: None,
            // Nor an intra-region relink (Phase O).
            relink: None,
            // Nor a pencil link stage (G-LINKVISIBLE).
            pencil_link: None,
            retract_trips: None,
            // Nor a monotone-cell decomposition (C2).
            monotone_cells: None,
            // Nor a rest-stock level clip (G-RESTLEVELS).
            rest_levels: None,
            // Nor a 3D Rough plan (P37).
            rough_left_stock: None,
            max_depth_steps: None,
            // Nor a model gouge guard (UX-7b).
            model_gouge: None,
            // Nor an entry plunge or a buried face (K6).
            non_centre_cutting_plunge: None,
            buried_face: None,
            // Nor a feasibility stage (K5).
            feasibility: None,
            // Nor did it consume any machined stock.
            stock_snapshot: None,
            source_stock: None,
            planned_cycle_time_s: None,
        },
        debug_trace: None,
        semantic_trace: None,
        provenance: crate::session::ResultProvenance::Dressed,
        lineage: std::sync::Arc::new(crate::trace::lineage::Lineage::unrecorded()),
    }
}

fn expect_operation_failed(result: Result<&ToolpathComputeResult, SessionError>) -> String {
    match result {
        Err(SessionError::OperationFailed(msg)) => msg,
        Err(other) => panic!("expected OperationFailed, got {other:?}"),
        Ok(_) => panic!("expected OperationFailed, got Ok"),
    }
}

#[test]
fn derived_rest_regions_boundary_missing_source_errors() {
    let mut s = make_session();
    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.boundary = derived_boundary(999);
    let _ = s.add_toolpath(0, tc).unwrap();

    let cancel = AtomicBool::new(false);
    let msg = expect_operation_failed(s.generate_toolpath(0, &cancel));
    assert!(
        msg.contains("999"),
        "error should name the missing source id: {msg}"
    );
    assert!(
        msg.contains("no longer") || msg.contains("no toolpath with that id"),
        "error should say the referenced toolpath doesn't exist: {msg}"
    );
}

#[test]
fn derived_rest_regions_boundary_self_reference_errors() {
    let mut s = make_session();
    let mut tc = make_tc(s.tools()[0].id.raw());
    // First add_toolpath assigns id 0, so referencing id 0 is a
    // self-reference.
    tc.boundary = derived_boundary(0);
    let _ = s.add_toolpath(0, tc).unwrap();

    let cancel = AtomicBool::new(false);
    let msg = expect_operation_failed(s.generate_toolpath(0, &cancel));
    assert!(
        msg.contains("itself") || msg.contains("own rest regions"),
        "error should reject the self-reference: {msg}"
    );
}

#[test]
fn derived_rest_regions_boundary_ungenerated_source_errors() {
    let mut s = make_session();
    let mut source_tc = make_tc(s.tools()[0].id.raw());
    source_tc.name = "Pencil Rest".to_owned();
    let _ = s.add_toolpath(0, source_tc).unwrap(); // gets id 0

    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.boundary = derived_boundary(0);
    let _ = s.add_toolpath(0, tc).unwrap(); // gets id 1, index 1

    let cancel = AtomicBool::new(false);
    let msg = expect_operation_failed(s.generate_toolpath(1, &cancel));
    assert!(
        msg.contains("Pencil Rest"),
        "error should name the source toolpath: {msg}"
    );
    assert!(
        msg.contains("generate"),
        "error should tell the user to generate the source first: {msg}"
    );
}

#[test]
fn derived_rest_regions_boundary_source_without_regions_errors() {
    let mut s = make_session();
    let mut source_tc = make_tc(s.tools()[0].id.raw());
    source_tc.name = "Pencil Rest".to_owned();
    let _ = s.add_toolpath(0, source_tc).unwrap(); // id 0, index 0

    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.boundary = derived_boundary(0);
    let _ = s.add_toolpath(0, tc).unwrap(); // id 1, index 1

    // Source has a cached result, but its rest_regions is None (e.g. a
    // pencil op without the rest-depth detector, or any other op kind).
    s.results.insert(0, fake_result_with_regions(None));

    let cancel = AtomicBool::new(false);
    let msg = expect_operation_failed(s.generate_toolpath(1, &cancel));
    assert!(
        msg.contains("Pencil Rest"),
        "error should name the source toolpath: {msg}"
    );
    assert!(
        msg.contains("no rest regions"),
        "error should explain the source produced no regions: {msg}"
    );

    // Empty (rather than absent) regions fail the same way.
    s.results
        .insert(0, fake_result_with_regions(Some(Vec::new())));
    let msg = expect_operation_failed(s.generate_toolpath(1, &cancel));
    assert!(msg.contains("no rest regions"), "empty regions: {msg}");
}

#[test]
fn derived_rest_regions_resolve_happy_path_returns_regions() {
    let mut s = make_session();
    let mut source_tc = make_tc(s.tools()[0].id.raw());
    source_tc.name = "Pencil Rest".to_owned();
    let _ = s.add_toolpath(0, source_tc).unwrap(); // id 0, index 0

    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.boundary = derived_boundary(0);
    let _ = s.add_toolpath(0, tc).unwrap(); // id 1, index 1

    let regions = vec![
        crate::polygon::Polygon2::rectangle(0.0, 0.0, 10.0, 10.0),
        crate::polygon::Polygon2::rectangle(30.0, 30.0, 40.0, 40.0),
    ];
    s.results.insert(0, fake_result_with_regions(Some(regions)));

    let resolved = s
        .resolve_derived_rest_region_polys(1, ToolpathId::from_raw(0))
        .expect("regions present on the source result");
    assert_eq!(resolved.len(), 2, "both disjoint regions come through");
}

/// G-E (3): the read door gives the typed refusal that generation refuses
/// with, and its text is the refusal text. Not generated, no regions,
/// regions: `NotGenerated`, `NoRegions`, `None`.
#[test]
fn the_rest_boundary_refusal_is_the_generation_refusal_g_e() {
    use crate::session::RestBoundaryRefusal;
    let mut s = make_session();
    let mut source_tc = make_tc(s.tools()[0].id.raw());
    source_tc.name = "Pencil Rest".to_owned();
    let _ = s.add_toolpath(0, source_tc).unwrap(); // id 0, index 0
    let mut tc = make_tc(s.tools()[0].id.raw());
    tc.boundary = derived_boundary(0);
    let _ = s.add_toolpath(0, tc).unwrap(); // id 1, index 1
    let cancel = AtomicBool::new(false);
    let source = ToolpathId::from_raw(0);

    let refusal = s
        .rest_boundary_refusal(1)
        .expect("the source has no result");
    assert_eq!(
        refusal,
        RestBoundaryRefusal::NotGenerated {
            source_toolpath_id: source,
            source_name: "Pencil Rest".to_owned(),
        }
    );
    assert_eq!(
        expect_operation_failed(s.generate_toolpath(1, &cancel)),
        refusal.to_string()
    );

    s.results.insert(0, fake_result_with_regions(None));
    let refusal = s.rest_boundary_refusal(1).expect("no regions");
    assert!(matches!(refusal, RestBoundaryRefusal::NoRegions { .. }));
    assert_eq!(
        expect_operation_failed(s.generate_toolpath(1, &cancel)),
        refusal.to_string()
    );

    s.results.insert(
        0,
        fake_result_with_regions(Some(vec![crate::polygon::Polygon2::rectangle(
            0.0, 0.0, 10.0, 10.0,
        )])),
    );
    assert_eq!(s.rest_boundary_refusal(1), None, "the regions resolve");
    assert_eq!(s.rest_boundary_refusal(0), None, "no derived boundary");
}

#[test]
fn apply_boundary_clip_multi_clips_to_disjoint_regions() {
    use crate::trace::toolpath_spans::{AnnotatedToolpath, Span, SpanKind};

    // Two disjoint regions; a 3-move path visiting region A, the gap,
    // then region B. The gap move must become a rapid at safe_z, the two
    // region moves must survive, and spans must stay valid.
    let regions = vec![
        crate::polygon::Polygon2::rectangle(0.0, 0.0, 10.0, 10.0),
        crate::polygon::Polygon2::rectangle(30.0, 30.0, 40.0, 40.0),
    ];

    let mut tp = crate::toolpath::Toolpath::new();
    tp.feed_to(P3::new(5.0, 5.0, -1.0), 1000.0); // region A
    tp.feed_to(P3::new(20.0, 20.0, -1.0), 1000.0); // gap
    tp.feed_to(P3::new(35.0, 35.0, -1.0), 1000.0); // region B
    let n_moves = tp.moves.len();
    let annotated =
        AnnotatedToolpath::with_spans(tp, vec![Span::new(0, n_moves, SpanKind::Operation)]);

    let boundary = derived_boundary(0);
    let safe_z = 20.0;
    let recorder = ToolpathSemanticRecorder::new("test-tp", "Pocket");
    let semantic_ctx = recorder.root_context();

    let clipped = ProjectSession::apply_boundary_clip_multi(
        crate::geometry::boundary::Reentering::none(annotated),
        &boundary,
        &regions,
        &[],
        2.0,
        safe_z,
        // No operation here — the re-entry keeps the crossing move's
        // cut feed, which is what this test has always pinned.
        None,
        &semantic_ctx,
        &mut crate::trace::transform_provenance::ReconcileSet::new(Some(&recorder), None),
    )
    .expect("a boundary that resolves cannot refuse")
    .stay_plunges(crate::geometry::boundary::PlungesStay::NoOperation);

    assert!(clipped.spans_valid, "spans stay valid through the set clip");
    assert_eq!(clipped.spans.len(), 1);
    assert_eq!(
        clipped.spans[0].end_move,
        clipped.toolpath.moves.len(),
        "operation span covers the whole clipped path"
    );

    // Gap move became a rapid at safe_z.
    let gap = clipped
        .toolpath
        .moves
        .iter()
        .find(|m| (m.target.x - 20.0).abs() < 1e-10)
        .expect("gap move present");
    assert_eq!(gap.move_type, crate::toolpath::MoveType::Rapid);
    assert!((gap.target.z - safe_z).abs() < 1e-10);

    // Both region moves survive as cuts.
    for (x, y) in [(5.0, 5.0), (35.0, 35.0)] {
        assert!(
            clipped.toolpath.moves.iter().any(|m| {
                m.move_type != crate::toolpath::MoveType::Rapid
                    && (m.target.x - x).abs() < 1e-10
                    && (m.target.y - y).abs() < 1e-10
            }),
            "cut at ({x}, {y}) should survive the set clip"
        );
    }
}

/// Isolate the production stages that can multiply a generator's lifted links.
/// Run explicitly with `--ignored`: every stage has a pinned retract census,
/// and the disabled-filter arm proves which stage introduces the bridge.
#[test]
#[ignore = "diagnostic: pins per-stage lifted-link retract deltas"]
fn lifted_link_dressup_clip_retract_diagnostic() {
    use crate::compute::config::{ArcFitParams, SegmentMergeParams};
    use crate::compute::execute::{DressupContext, apply_dressups_with_entry};
    use crate::dexel_stock::{StockCutDirection, TriDexelStock};
    use crate::gcode::ir::Statement;
    use crate::gcode::program_builder::build_single;
    use crate::geometry::boundary::PlungesStay;
    use crate::machine::MachineProfile;
    use crate::tool::{FlatEndmill, MillingCutter as _};
    use crate::toolpath::{MoveIntent, MoveType, Toolpath};
    use crate::trace::toolpath_spans::AnnotatedToolpath;
    use crate::trace::transform_provenance::ReconcileSet;

    const SAFE_Z: f64 = 20.0;
    const CUT_Z: f64 = 0.0;
    const Z_EPSILON: f64 = 1.0e-9;

    struct Outcome {
        /// Generator, arc fit, merge, rapid order, air filter, boundary,
        /// entry descent, then the Program IR.
        retracts: [usize; 8],
        /// The exact recorded fed move at each toolpath stage above.
        exact_link: [bool; 7],
        /// The coordinate record itself at each toolpath stage above.
        link_record: [bool; 7],
        entry_splits: usize,
        final_path: AnnotatedToolpath,
    }

    fn toolpath_safe_retracts(toolpath: &Toolpath, safe_z: f64) -> usize {
        // `windows(2)` deliberately excludes the first positioning rapid.
        toolpath
            .moves
            .windows(2)
            .filter(|moves| {
                moves[1].move_type == MoveType::Rapid
                    && (moves[1].target.z - safe_z).abs() <= Z_EPSILON
                    && moves[1].target.z > moves[0].target.z + Z_EPSILON
            })
            .count()
    }

    fn program_safe_retracts(toolpath: &Toolpath, safe_z: f64) -> usize {
        let program = build_single(toolpath, 18_000);
        let mut positioned = false;
        let mut previous_z = None;
        let mut retracts = 0usize;
        for statement in &program.statements {
            let (z, retract_candidate) = match statement {
                Statement::SafeZRetract { z } => (Some(z.get()), true),
                Statement::Rapid { z, .. } => (Some(*z), true),
                Statement::Linear { z, .. }
                | Statement::LinearModal { z, .. }
                | Statement::ArcCw { z, .. }
                | Statement::ArcCcw { z, .. } => (Some(*z), false),
                Statement::Preamble { .. }
                | Statement::SpindleSet { .. }
                | Statement::Postamble
                | Statement::ProgramPause { .. }
                | Statement::Comment(_)
                | Statement::ToolChange { .. }
                | Statement::Raw(_)
                | Statement::Dwell { .. }
                | Statement::CannedDrill { .. }
                | Statement::CannedCancel => (None, false),
            };
            let Some(z) = z else {
                continue;
            };
            // `build_single` emits a Z-first SafeZRetract before its first
            // positioning rapid. Exclude it explicitly rather than relying
            // on an absent previous Z to happen to suppress it.
            if !positioned {
                positioned = true;
                previous_z = Some(z);
                continue;
            }
            if retract_candidate
                && previous_z.is_some_and(|before| z > before + Z_EPSILON)
                && (z - safe_z).abs() <= Z_EPSILON
            {
                retracts += 1;
            }
            previous_z = Some(z);
        }
        retracts
    }

    fn stage_deltas(counts: &[usize; 8]) -> [usize; 7] {
        std::array::from_fn(|index| {
            counts[index + 1]
                .checked_sub(counts[index])
                .expect("this fixture has no stage that removes an established retract")
        })
    }

    let regions = vec![
        crate::polygon::Polygon2::rectangle(0.0, 0.0, 20.0, 20.0),
        crate::polygon::Polygon2::rectangle(100.0, 0.0, 120.0, 20.0),
    ];
    let lifted = [P3::new(18.0, 10.0, 2.0), P3::new(102.0, 10.0, 2.0)];
    let genuine_cut = P3::new(118.0, 2.0, CUT_Z);
    let source = || {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(2.0, 2.0, SAFE_Z));
        tp.feed_to_with_intent(P3::new(2.0, 2.0, CUT_Z), 300.0, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(P3::new(6.0, 2.0, CUT_Z), 1_000.0, MoveIntent::FinishingCut);
        tp.feed_to_with_intent(P3::new(10.0, 2.5, CUT_Z), 1_000.0, MoveIntent::FinishingCut);
        tp.feed_to_with_intent(P3::new(14.0, 2.0, CUT_Z), 1_000.0, MoveIntent::FinishingCut);
        // This chord reaches the separately machined trench but crosses
        // standing stock first, so the fixture contains genuine cuts.
        tp.feed_to_with_intent(
            P3::new(18.0, 10.0, CUT_Z),
            1_000.0,
            MoveIntent::FinishingCut,
        );
        tp.feed_to_with_intent(lifted[0], 1_000.0, MoveIntent::Linking);
        tp.feed_to_with_intent(lifted[1], 1_000.0, MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(102.0, 10.0, CUT_Z), 1_000.0, MoveIntent::Linking);
        tp.feed_to_with_intent(
            P3::new(106.0, 2.0, CUT_Z),
            1_000.0,
            MoveIntent::FinishingCut,
        );
        tp.feed_to_with_intent(
            P3::new(112.0, 2.5, CUT_Z),
            1_000.0,
            MoveIntent::FinishingCut,
        );
        tp.feed_to_with_intent(genuine_cut, 1_000.0, MoveIntent::FinishingCut);
        let mut annotated = AnnotatedToolpath::new(tp);
        annotated
            .produced
            .airborne_links
            .record(lifted[0], lifted[1]);
        annotated
    };

    let recorded_key = crate::trace::produced::AirborneLinks::key(lifted[0], lifted[1]);
    let has_record = |at: &AnnotatedToolpath| {
        at.produced.airborne_links.len() == 1
            && at.produced.airborne_links.keys().contains(&recorded_key)
    };
    let exact_link_survives = |at: &AnnotatedToolpath| {
        has_record(at)
            && at
                .toolpath
                .moves
                .windows(2)
                .filter(|moves| {
                    moves[0].target == lifted[0]
                        && moves[1].target == lifted[1]
                        && moves[1].intent == MoveIntent::Linking
                        && moves[1].move_type != MoveType::Rapid
                })
                .count()
                == 1
    };
    let genuine_cut_survives = |at: &AnnotatedToolpath| {
        at.toolpath.moves.iter().any(|move_| {
            move_.target == genuine_cut
                && move_.intent == MoveIntent::FinishingCut
                && move_.move_type != MoveType::Rapid
        })
    };

    let cfg = DressupConfig {
        arc_fitting: Some(ArcFitParams::default()),
        segment_merge: Some(SegmentMergeParams::default()),
        optimize_rapid_order: true,
        link_moves: None,
        feed_optimization: false,
        ..DressupConfig::default()
    };
    let operation = OperationConfig::Scallop(crate::compute::operation_configs::ScallopConfig {
        continuous: false,
        ..Default::default()
    });
    let capabilities = operation.capabilities().transform;
    assert!(
        capabilities.allows_unbarriered_rapid_reorder(),
        "the synthetic discrete-ring Scallop must exercise the unbarriered rapid-order slot"
    );

    // A one-stage production pipeline makes the filter/no-filter control
    // use the real `link_kinematics` gate without rerunning the three
    // individually observed stages above it.
    let filter_cfg = DressupConfig {
        link_moves: None,
        arc_fitting: None,
        segment_merge: None,
        feed_optimization: false,
        optimize_rapid_order: false,
        ..DressupConfig::default()
    };
    let material = crate::material::Material::default();
    let cutter = FlatEndmill::new(2.0, 25.0);
    let link = MachineProfile::default().link_kinematics();
    let mut prior_stock = TriDexelStock::from_stock(0.0, 0.0, 120.0, 20.0, -10.0, 5.0, 0.25);
    let mut prior_cut = Toolpath::new();
    prior_cut.rapid_to(P3::new(18.0, 10.0, SAFE_Z));
    prior_cut.feed_to(P3::new(18.0, 10.0, CUT_Z), 500.0);
    prior_cut.feed_to(P3::new(102.0, 10.0, CUT_Z), 500.0);
    prior_stock.simulate_toolpath(
        &prior_cut,
        &FlatEndmill::new(8.0, 25.0),
        StockCutDirection::FromTop,
    );
    assert!(
        prior_stock
            .max_conservative_top_z_in_disc(60.0, 10.0, cutter.radius())
            .is_some_and(|top| top <= CUT_Z + Z_EPSILON),
        "the lifted link runs over a trench cut by the production stock simulator"
    );
    assert!(
        prior_stock
            .max_conservative_top_z_in_disc(genuine_cut.x, genuine_cut.y, cutter.radius())
            .is_some_and(|top| top >= 5.0 - Z_EPSILON),
        "standing stock remains under the fixture's finishing cuts"
    );

    let run = |air_filter_enabled: bool| {
        let mut retracts = [0usize; 8];
        let mut exact_link = [false; 7];
        let mut link_record = [false; 7];
        let mut channels = ReconcileSet::empty();

        let mut current = source();
        retracts[0] = toolpath_safe_retracts(&current.toolpath, SAFE_Z);
        exact_link[0] = exact_link_survives(&current);
        link_record[0] = has_record(&current);

        current = crate::dressup::arcfit::fit_arcs(
            current,
            cfg.arc_fitting.expect("arc fit is enabled").tolerance,
            cutter.radius(),
        )
        .reconcile(&mut channels)
        .into_inner();
        retracts[1] = toolpath_safe_retracts(&current.toolpath, SAFE_Z);
        exact_link[1] = exact_link_survives(&current);
        link_record[1] = has_record(&current);

        let merge_tolerance = capabilities.segment_merge_tolerance(
            cfg.segment_merge
                .expect("segment merge is enabled")
                .tolerance,
        );
        current = crate::dressup::condition::merge_linear_runs(current, merge_tolerance)
            .reconcile(&mut channels)
            .into_inner();
        retracts[2] = toolpath_safe_retracts(&current.toolpath, SAFE_Z);
        exact_link[2] = exact_link_survives(&current);
        link_record[2] = has_record(&current);

        current = crate::dressup::tsp::optimize_rapid_order(current, SAFE_Z, None)
            .reconcile(&mut channels)
            .into_inner();
        retracts[3] = toolpath_safe_retracts(&current.toolpath, SAFE_Z);
        exact_link[3] = exact_link_survives(&current);
        link_record[3] = has_record(&current);

        // All other `DRESSUP_PIPELINE` gates are off in `filter_cfg`, so
        // this call observes AirCutFilter alone. `None` is the production
        // disabled control; `Some` times and emits the bridge.
        (current, _) = apply_dressups_with_entry(
            current,
            DressupContext {
                cfg: &filter_cfg,
                material: &material,
                nominal_feed_rate: 1_000.0,
                plunge_rate_mm_min: 300.0,
                ramp_feed_rate_mm_min: None,
                tool_diameter: cutter.diameter(),
                safe_z: SAFE_Z,
                stock_top: 5.0,
                prior_stock: Some(&prior_stock),
                link_kinematics: air_filter_enabled.then_some(&link),
                op_cutting_ceiling: None,
                feed_opt_stock: None,
                cutter: Some(&cutter),
                entry_surface: None,
                transform_capabilities: capabilities,
                entry: crate::compute::catalog::OperationType::Scallop
                    .registry_entry()
                    .entry,
                debug_ctx: None,
                semantic_ctx: None,
                entry_containment: None,
            },
            &mut channels,
        );
        retracts[4] = toolpath_safe_retracts(&current.toolpath, SAFE_Z);
        exact_link[4] = exact_link_survives(&current);
        link_record[4] = has_record(&current);

        let recorder = ToolpathSemanticRecorder::new("lifted-link diagnostic", "Scallop");
        let semantic_ctx = recorder.root_context();
        let clipped = ProjectSession::apply_boundary_clip_multi(
            crate::geometry::boundary::Reentering::none(current),
            &derived_boundary(0),
            &regions,
            &[],
            cutter.diameter(),
            SAFE_Z,
            None,
            &semantic_ctx,
            &mut channels,
        )
        .expect("diagnostic containment resolves");
        assert!(
            clipped.reentries().is_empty(),
            "the recorded airborne link crosses the region gap without a boundary re-entry"
        );
        let boundary = clipped.stay_plunges(PlungesStay::NoOperation);
        retracts[5] = toolpath_safe_retracts(&boundary.toolpath, SAFE_Z);
        exact_link[5] = exact_link_survives(&boundary);
        link_record[5] = has_record(&boundary);

        let (entry, entry_splits) = crate::dressup::optimize_entry_descents_annotated(
            boundary,
            Some(&prior_stock),
            5.0,
            cutter.radius(),
            &cutter,
            None,
        );
        let final_path = entry.reconcile(&mut channels).into_inner();
        retracts[6] = toolpath_safe_retracts(&final_path.toolpath, SAFE_Z);
        exact_link[6] = exact_link_survives(&final_path);
        link_record[6] = has_record(&final_path);
        retracts[7] = program_safe_retracts(&final_path.toolpath, SAFE_Z);

        Outcome {
            retracts,
            exact_link,
            link_record,
            entry_splits,
            final_path,
        }
    };

    let enabled = run(true);
    let disabled = run(false);

    assert_eq!(
        enabled.retracts,
        [0, 0, 0, 0, 1, 1, 1, 2],
        "enabled counts are generator, arc fit, merge, rapid order, air filter, boundary, entry descent, G-code"
    );
    assert_eq!(
        stage_deltas(&enabled.retracts),
        [0, 0, 0, 1, 0, 0, 1],
        "only the air filter and G-code's final safety retract add rising safe-plane moves"
    );
    assert_eq!(
        disabled.retracts,
        [0, 0, 0, 0, 0, 0, 0, 1],
        "the disabled-filter control reaches G-code with no toolpath safe-plane retract"
    );
    assert_eq!(
        stage_deltas(&disabled.retracts),
        [0, 0, 0, 0, 0, 0, 1],
        "the control adds only G-code's final safety retract"
    );

    assert_eq!(
        enabled.exact_link,
        [true, true, true, true, false, false, false],
        "arc fit, merge, and rapid order preserve the exact recorded link; the enabled air filter replaces it"
    );
    assert_eq!(
        disabled.exact_link, [true; 7],
        "without the air filter the boundary-protected recorded link stays exact through entry descent"
    );
    assert_eq!(enabled.link_record, [true; 7]);
    assert_eq!(disabled.link_record, [true; 7]);
    assert_eq!(enabled.entry_splits, 1);
    assert_eq!(disabled.entry_splits, 1);
    assert!(enabled.final_path.spans_valid);
    assert!(disabled.final_path.spans_valid);
    assert!(genuine_cut_survives(&enabled.final_path));
    assert!(genuine_cut_survives(&disabled.final_path));
}

#[test]
fn apply_boundary_clip_multi_all_regions_collapsed_refuses() {
    use crate::trace::toolpath_spans::AnnotatedToolpath;

    // A tiny region with a large negative user offset collapses. With
    // every region gone the clip refuses (G-BOUNDCOLLAPSE, operator ruling
    // 2026-10-28). Before, the toolpath passed through UNCLIPPED.
    let regions = vec![crate::polygon::Polygon2::rectangle(0.0, 0.0, 2.0, 2.0)];

    let mut tp = crate::toolpath::Toolpath::new();
    tp.feed_to(P3::new(50.0, 50.0, -1.0), 1000.0);
    tp.feed_to(P3::new(60.0, 50.0, -1.0), 1000.0);
    let annotated = AnnotatedToolpath::new(tp);

    let mut boundary = derived_boundary(0);
    boundary.offset = -10.0; // shrink by 10mm — eats the 2mm square

    let recorder = ToolpathSemanticRecorder::new("test-tp", "Pocket");
    let semantic_ctx = recorder.root_context();

    let err = ProjectSession::apply_boundary_clip_multi(
        crate::geometry::boundary::Reentering::none(annotated),
        &boundary,
        &regions,
        &[],
        2.0,
        20.0,
        None,
        &semantic_ctx,
        &mut crate::trace::transform_provenance::ReconcileSet::new(Some(&recorder), None),
    )
    .expect_err("a collapsed boundary set must refuse, not pass through");
    let msg = err.to_string();
    assert!(
        msg.contains("collapsed") && msg.contains("1 region"),
        "the refusal names the collapse and the region count: {msg}"
    );
}

// ── STK-06: the group-stock cut-direction rule ───────────────────

/// CONTRACT — STK-06. The rule answers for all six faces, from one home.
///
/// A group stock lives in the setup-local frame, where local −Z is the
/// tool axis on every face. Only `FaceUp::Bottom` runs its local Z against
/// the global Z the dexel columns index on.
#[test]
fn the_group_stock_rule_answers_for_every_face() {
    use crate::compute::simulate::group_stock_cut_direction;
    use crate::compute::transform::FaceUp;
    use crate::dexel_stock::StockCutDirection;

    let table = [
        (FaceUp::Top, StockCutDirection::FromTop),
        (FaceUp::Bottom, StockCutDirection::FromBottom),
        (FaceUp::Front, StockCutDirection::FromTop),
        (FaceUp::Back, StockCutDirection::FromTop),
        (FaceUp::Left, StockCutDirection::FromTop),
        (FaceUp::Right, StockCutDirection::FromTop),
    ];
    let mut checked = 0;
    for (face_up, expected) in table {
        assert_eq!(
            group_stock_cut_direction(face_up),
            expected,
            "{face_up:?}: the group stock is stamped in the setup-local \
             frame. The S5 prefix hash reads this value, so a change here \
             is a cache break, not a rename."
        );
        checked += 1;
    }
    assert_eq!(
        checked,
        FaceUp::ALL.len(),
        "every FaceUp variant is checked"
    );
}

/// CONTRACT — STK-06. The group rule and `cut_direction()` answer two
/// DIFFERENT questions, and their divergence is the design.
///
/// `SetupTransformInfo::cut_direction()` names the side the tool arrives
/// from in the stock-relative GLOBAL frame; it feeds the global playback
/// stock. The group rule names the side it arrives from in the
/// SETUP-LOCAL frame; it feeds the per-setup stock every metric, gate and
/// collision check reads.
///
/// This test goes red the day someone "repairs" the rule into a call to
/// the accessor. `compute/transform.rs:493` records two defects that came
/// from reading one of these questions as the other.
#[test]
fn the_group_rule_and_the_global_accessor_diverge_on_the_laterals() {
    use crate::compute::simulate::group_stock_cut_direction;
    use crate::compute::transform::{FaceUp, SetupTransformInfo, ZRotation};

    let info = |face_up| SetupTransformInfo {
        face_up,
        z_rotation: ZRotation::Deg0,
        stock_x: 40.0,
        stock_y: 30.0,
        stock_z: 25.0,
        ..Default::default()
    };

    for face_up in [FaceUp::Top, FaceUp::Bottom] {
        assert_eq!(
            group_stock_cut_direction(face_up),
            info(face_up).cut_direction(),
            "{face_up:?}: local Z IS global Z on the two Z faces, so the \
             two frames must agree"
        );
    }
    for face_up in [FaceUp::Front, FaceUp::Back, FaceUp::Left, FaceUp::Right] {
        assert_ne!(
            group_stock_cut_direction(face_up),
            info(face_up).cut_direction(),
            "{face_up:?}: the accessor answers in the global frame and \
             names a lateral variant. The group stock is local, so it \
             stays FromTop. Do not collapse the two."
        );
    }
}

/// S2: one stock change for the request tests, on model 0 (the square).
fn s2_fill(id: usize, enabled: bool, level_z: f64) -> crate::compute::stock_change::StockChange {
    crate::compute::stock_change::StockChange {
        id: crate::ids::StockChangeId::from_raw(id),
        name: format!("Fill {id}"),
        enabled,
        op: crate::compute::stock_change::StockChangeOp::Add,
        geometry: crate::compute::stock_change::StockGeometry::OutlineFill {
            model_ids: vec![crate::ids::ModelId::from_raw(0)],
            level_z,
        },
        material: crate::material::Material::Custom {
            name: "Filler".to_owned(),
            feed_scale_factor: 1.0,
        },
        display_colour: None,
        cut_as: Default::default(),
    }
}

/// S2: the core request builder carries every ENABLED stock change of a
/// setup, in order, with the model geometry it reads. A setup that holds
/// stock changes and no generated toolpath still emits a group, and the
/// simulation receives it. The rest record of a later consumer lists the
/// changes, and an edit to one of them makes that record out of date.
#[test]
fn the_simulation_request_carries_the_stock_changes_s2() {
    let mut s = make_session_with_pocket_model();
    let tool_id = s.tools()[0].id.raw();
    let _ = s.add_toolpath(0, make_tc(tool_id)).unwrap();
    let cancel = AtomicBool::new(false);
    s.generate_toolpath(0, &cancel)
        .expect("TP0 (Fresh) generates against the square");

    let _ = s.add_setup("Setup 2".to_owned(), crate::compute::transform::FaceUp::Top);
    for change in [
        s2_fill(1, true, 5.0),
        s2_fill(2, false, 6.0),
        s2_fill(3, true, 7.0),
    ] {
        let _ = s.add_stock_change(1, change).unwrap();
    }

    let groups = s.simulation_groups(&SimulationOptions::default()).unwrap();
    assert_eq!(
        groups.len(),
        2,
        "setup 2 has no toolpath and still emits a group"
    );
    assert!(groups[0].stock_changes.is_empty());
    let carried: Vec<usize> = groups[1]
        .stock_changes
        .iter()
        .map(|c| c.change.id.raw())
        .collect();
    assert_eq!(carried, vec![1, 3], "the enabled changes, in list order");
    let model_polys = s.models()[0].items.closed_regions();
    for resolved in &groups[1].stock_changes {
        assert_eq!(resolved.setup_id, s.list_setups()[1].id);
        match resolved.sources.as_slice() {
            [crate::compute::stock_change::StockChangeSource::Outlines(polys)] => {
                assert!(Arc::ptr_eq(polys, &model_polys), "the session's own Arc");
            }
            other => panic!("expected one outline source, got {other:?}"),
        }
    }

    // A pending rest operation in setup 2 takes the phantom snapshot.
    let mut rest_tc = make_tc(tool_id);
    rest_tc.name = "rest".to_owned();
    rest_tc.stock_source = crate::session::StockSource::FromRemainingStock;
    let _ = s.add_toolpath(1, rest_tc).unwrap();
    let rest_id = s.toolpath_configs()[1].id;

    let result = s
        .run_simulation(
            &SimulationOptions::default(),
            &cancel,
            &crate::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation runs with a stock-change group");
    assert_eq!(
        result.group_starts.len(),
        2,
        "the simulation received both groups"
    );
    let recorded = result.prior_stock_sources[&rest_id].clone();
    let kinds: Vec<Option<usize>> = recorded
        .after
        .iter()
        .map(|e| match e {
            crate::compute::source_stock::SourceEntry::Carved(_) => None,
            crate::compute::source_stock::SourceEntry::StockChange(c) => Some(c.id.raw()),
        })
        .collect();
    assert_eq!(
        kinds,
        vec![None, Some(1), Some(3)],
        "TP0, then the two enabled changes of setup 2"
    );
    assert_eq!(s.expected_source(rest_id), Some(recorded.clone()));
    assert_eq!(s.source_is_current(rest_id, &recorded), Ok(()));

    // An edit to change 3 makes the record out of date by name.
    let _ = s
        .replace_stock_change(
            1,
            crate::ids::StockChangeId::from_raw(3),
            s2_fill(3, true, 8.0),
        )
        .unwrap();
    assert!(matches!(
        s.source_is_current(rest_id, &recorded),
        Err(crate::session::SnapshotMiss::StockChangeMoved { .. })
    ));
    // Enabling change 2 adds a change the record did not apply.
    let _ = s
        .replace_stock_change(
            1,
            crate::ids::StockChangeId::from_raw(3),
            s2_fill(3, true, 7.0),
        )
        .unwrap();
    assert_eq!(s.source_is_current(rest_id, &recorded), Ok(()));
    let _ = s
        .replace_stock_change(
            1,
            crate::ids::StockChangeId::from_raw(2),
            s2_fill(2, true, 6.0),
        )
        .unwrap();
    assert!(matches!(
        s.source_is_current(rest_id, &recorded),
        Err(crate::session::SnapshotMiss::StockChangeMoved { .. })
    ));
}

/// Perf sweep round 2, W3a: the holder-collision sweep runs once and every
/// reader takes its result.
///
/// The fixture holds five toolpaths: three on one meshed model whose
/// moves strike (`Measured(n > 0)`), one with no tool (`Failed`) and one
/// on a model with no mesh (`NotApplicable`). The test compares
/// `holder_collision_counts`, `diagnostics()` and `triage()` with the
/// readers of the one sweep, and each sweep row with the per-toolpath
/// `collision_check` the CLI loop called before W3a. The default tool has
/// a 45 mm stickout, so the tips run at Z -30 for the holder to strike the
/// 20 mm hemisphere.
#[test]
fn the_collision_sweep_runs_once_perf6() {
    fn model(id: usize, name: &str, meshed: bool) -> crate::session::LoadedModel {
        crate::session::LoadedModel {
            id: crate::ids::ModelId::from_raw(id),
            name: name.to_owned(),
            mesh: meshed.then(|| Arc::new(crate::mesh::make_test_hemisphere(20.0, 32))),
            items: Default::default(),
            path: std::path::PathBuf::from(format!("synthetic://{name}.stl")),
            kind: None,
            units: None,
            enriched_mesh: None,
            winding_report: None,
            load_error: None,
            import_options: Default::default(),
            import_report: None,
            drawing: Default::default(),
        }
    }
    fn result_with(y: f64) -> ToolpathComputeResult {
        let mut tp = crate::toolpath::Toolpath::new();
        tp.rapid_to(P3::new(-30.0, y, 30.0));
        tp.feed_to(P3::new(-30.0, y, -30.0), 500.0);
        tp.feed_to(P3::new(30.0, y, -30.0), 1000.0);
        tp.feed_to(P3::new(30.0, y + 3.0, -30.0), 1000.0);
        tp.feed_to(P3::new(-30.0, y + 3.0, -30.0), 1000.0);
        tp.rapid_to(P3::new(-30.0, y + 3.0, 30.0));
        let mut r = empty_result();
        r.op_data = crate::ops::drill_op::OpData::Toolpath(Arc::new(
            crate::trace::toolpath_spans::AnnotatedToolpath::new(tp),
        ));
        r.stats.cutting_distance = 100.0;
        r
    }

    let mut s = make_session();
    s.models.push(model(0, "meshed", true));
    s.models.push(model(1, "bare", false));
    let tool = s.tools()[0].id.raw();
    for _ in 0..3 {
        let _ = s.add_toolpath(0, make_tc(tool)).unwrap();
    }
    let mut no_tool = make_tc(tool);
    no_tool.tool_id = None;
    let _ = s.add_toolpath(0, no_tool).unwrap();
    let mut bare = make_tc(tool);
    bare.model_id = crate::ids::ModelId::from_raw(1);
    let _ = s.add_toolpath(0, bare).unwrap();
    for (index, y) in [(0, -6.0), (1, 0.0), (2, 4.0), (3, 0.0), (4, 0.0)] {
        s.results.insert(index, result_with(y));
    }

    let no_cancel = AtomicBool::new(false);
    let counts = s.holder_collision_counts(&no_cancel);
    assert_eq!(counts.len(), 5);
    assert!(
        counts
            .iter()
            .any(|(_, c)| matches!(c, crate::stock::collision::HolderCollisionCheck::Measured(n) if *n > 0)),
        "the fixture must strike: {counts:?}"
    );
    assert!(counts.iter().any(|(_, c)| c.failed()), "{counts:?}");
    assert!(
        counts
            .iter()
            .any(|(_, c)| *c == crate::stock::collision::HolderCollisionCheck::NotApplicable),
        "{counts:?}"
    );

    // The per-toolpath door the CLI loop called before W3a.
    let per_toolpath: Vec<String> = (0..s.toolpath_count())
        .filter(|idx| s.result_at(*idx).is_some())
        .map(|idx| match s.collision_check(idx, &no_cancel) {
            Ok(Some(check)) => format!("{idx} some {:?}", check.collision_report),
            Ok(None) => format!("{idx} none"),
            Err(e) => format!("{idx} err {e}"),
        })
        .collect();
    assert_eq!(per_toolpath.len(), 5);

    let diag = format!("{:?}", s.diagnostics());
    let triage = format!("{:?}", s.triage());
    assert!(!diag.is_empty() && !triage.is_empty());

    // W3a: the one sweep. Each row equals the per-toolpath check.
    let sweep = s.holder_collision_sweep(&no_cancel);
    let from_sweep: Vec<String> = sweep
        .iter()
        .map(|(idx, id, outcome)| {
            assert_eq!(Some(*id), s.toolpath_config_at(*idx).map(|tc| tc.id));
            match outcome {
                Ok(Some(check)) => format!("{idx} some {:?}", check.collision_report),
                Ok(None) => format!("{idx} none"),
                Err(e) => format!("{idx} err {e}"),
            }
        })
        .collect();
    assert_eq!(from_sweep, per_toolpath);

    // The counts, the diagnostics and the triage read the one sweep.
    let counts_of = ProjectSession::holder_collision_counts_of(&sweep);
    assert_eq!(counts_of, counts);
    assert_eq!(
        format!(
            "{:?}",
            s.diagnostics_with_holder_collisions(counts_of.clone())
        ),
        diag
    );
    assert_eq!(
        format!("{:?}", s.triage_with_holder_collisions(counts_of)),
        triage
    );
}

/// Feeds contract P18 item 4b (d), lead ruling option (a): with toolpath A
/// blind (its air cut withheld) and toolpath B measured and high, the
/// project air-cut warning stays, reads the share over B only, and the
/// per-toolpath verdict names A as withheld. With A alone the warning gives
/// no share at all (the `P_thin_005` case of
/// `tests/the_simulation_names_the_widths_its_cell_cannot_grade_p18.rs`).
#[test]
fn the_air_cut_warning_reads_the_measurable_toolpaths_and_names_the_withheld_p18() {
    use super::diagnostics::{AirCutAbstention, air_cut_headline, air_cut_over_measured};
    use crate::session::{PROJECT_AIR_CUT_BAR_PCT, ProjectDiagnostics, ProjectVerdict};
    // A: 90 % air (blind); B: 60 % air (measured). The project sum reads
    // 150 s of 200 s = 75 %; B alone reads 60 s of 100 s = 60 %.
    let a = summary(1, 90.0);
    let b = summary(2, 60.0);
    let project_air = a.air_cut_time_s + b.air_cut_time_s;
    let project_runtime = a.total_runtime_s + b.total_runtime_s;
    let blind = AirCutAbstention {
        id: ToolpathId::from_raw(1),
        name: "A".to_owned(),
        reason: crate::stock::sim_measurability::MeasurabilityReason::KinematicsNotModelled,
    };
    let measured = air_cut_over_measured(
        project_air,
        project_runtime,
        &[a.clone(), b.clone()],
        std::slice::from_ref(&blind),
    )
    .expect("an abstention gives a measured share");
    let b_share = b.air_cut_time_s / b.total_runtime_s * 100.0;
    assert_eq!(measured.pct_of_total_runtime, Some(b_share));
    assert_eq!(measured.withheld, vec!["A".to_owned()]);
    // Non-vacuity: B alone is above the project bar.
    assert!(b_share > PROJECT_AIR_CUT_BAR_PCT, "{b_share}");

    let diag = |air_cut_measured| ProjectDiagnostics {
        total_runtime_s: Some(project_runtime),
        air_cut_pct_of_total_runtime: Some(project_air / project_runtime * 100.0),
        air_cut_pct_of_cutting_time: None,
        average_engagement: None,
        cut_metrics_not_measured: None,
        collision_count: 0,
        collision_checks_failed: 0,
        rapid_collision_count: 0,
        per_toolpath: Vec::new(),
        verdicts: Vec::new(),
        air_cut_measured,
    };
    assert_eq!(
        diag(Some(measured.clone())).verdict(),
        ProjectVerdict::HighAirCut {
            pct_of_total_runtime: b_share
        },
        "the warning stays, over B only"
    );
    let text = air_cut_headline(&["'B' is 60% air-cut".to_owned()], Some(&measured));
    assert!(text.contains("withheld") && text.contains("'A'"), "{text}");

    // A alone: no measurable runtime, so no share and no warning.
    let alone = air_cut_over_measured(
        a.air_cut_time_s,
        a.total_runtime_s,
        std::slice::from_ref(&a),
        std::slice::from_ref(&blind),
    )
    .expect("an abstention gives a measured share");
    assert_eq!(alone.pct_of_total_runtime, None);
    assert!(!matches!(
        diag(Some(alone)).verdict(),
        ProjectVerdict::HighAirCut { .. }
    ));
}

// ── G-MAXDEPTH C1: one resolution of Auto ─────────────────────

/// C1: the session read `max_depth_of_cut_state` and the stage door
/// `resolve_max_depth` give one depth and one row for `Auto`. The stage
/// calls `resolve_max_depth` with the stock material, the bound tool, the
/// op and the built cutter (`JobPhases::max_depth_steps`); the test calls it
/// with the same four values. A custom material gives one reason on both.
#[test]
fn the_stage_and_the_read_resolve_auto_alike_c1() {
    use crate::compute::config::MaxDepthOfCut;
    use crate::compute::toolpath_stats::{MaxDepthSource, MaxDepthStepsFinding};
    use crate::material::{Material, WoodSpecies};
    use crate::session::max_depth_state::resolve_max_depth;

    let mut s = make_session();
    // A 2 mm tapered ball, the tool of the G-FINISHDEPTH fixture.
    let mut tool = ToolConfig::test_default(s.tools[0].id, ToolType::TaperedBallNose);
    tool.diameter = 2.0;
    tool.set_flute_count(ToolFact::Stated(2));
    tool.set_cutting_length(ToolFact::Stated(20.0));
    tool.set_taper_half_angle(ToolFact::Stated(5.7106));
    tool.set_shank_diameter(ToolFact::Stated(6.0));
    tool.shaft_diameter = 6.0;
    tool.set_stickout(ToolFact::Stated(28.0));
    s.tools[0] = tool.clone();
    s.stock.material = Material::SolidWood {
        species: WoodSpecies::WhiteOak,
    };
    let mut tc = make_tc(s.tools[0].id.raw());
    tc.operation = crate::compute::fixture_values::fixture_op(
        crate::compute::catalog::OperationType::DropCutter,
    );
    tc.dressups.max_depth_of_cut = MaxDepthOfCut::Auto;
    tc.stock_source = crate::session::StockSource::FromRemainingStock;
    s.toolpath_configs.push(tc.clone());

    let cutter = crate::compute::cutter::build_cutter(&tool).unwrap();
    let stage = resolve_max_depth(
        MaxDepthOfCut::Auto,
        &s.stock.material,
        &tool,
        &tc.operation,
        &cutter,
    );
    let state = s.max_depth_of_cut_state(0).unwrap();
    let read = state.resolved().unwrap();
    let (Ok((stage_mm, stage_source)), Ok((read_mm, read_source))) = (stage, read) else {
        panic!("white oak and the tapered ball have a vendor depth: {state:?}");
    };
    assert_eq!(stage_mm.to_bits(), read_mm.to_bits());
    assert_eq!(stage_source, read_source);
    assert!(matches!(read_source, MaxDepthSource::Auto { .. }));
    assert!(state.takes_option && state.reads_remaining_stock);
    assert_eq!(state.warning(), None);

    // No vendor row: one reason on both doors.
    s.stock.material = Material::Custom {
        name: "no row".to_owned(),
        feed_scale_factor: 1.0,
    };
    let stage = resolve_max_depth(
        MaxDepthOfCut::Auto,
        &s.stock.material,
        &tool,
        &tc.operation,
        &cutter,
    );
    let state = s.max_depth_of_cut_state(0).unwrap();
    let Err(MaxDepthStepsFinding::NoVendorDepth { reason }) = stage else {
        panic!("a custom material has no row: {stage:?}");
    };
    assert_eq!(state.resolved(), Some(Err(reason.clone())));
    assert_eq!(
        state.warning(),
        Some(MaxDepthStepsFinding::NoVendorDepth { reason })
    );
}
