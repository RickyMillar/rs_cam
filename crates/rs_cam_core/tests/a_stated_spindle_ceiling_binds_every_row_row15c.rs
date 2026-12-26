//! Row 15c (2026-12-26) — the RPM ceiling of the project binds every row.
//!
//! Before row 15c, `[job.post] spindle_rpm_ceiling` under `match_chart` held
//! only the RPM of a vendor row that prints none, for a flat end mill in wood.
//! A 6 mm pocket in white oak ran at 15429 rpm under a ceiling of 8000.
//!
//! The arms:
//!
//! - an RPM above the ceiling comes down to it, the advance per turn holds and
//!   the reason is `OperatorCeiling`: a row that prints an RPM, a row that
//!   prints none, a V-bit row, a formula cut and a drill;
//! - a ceiling above the chart RPM moves no field;
//! - when the lowest RPM of the machine is above the ceiling, the machine RPM
//!   ships and nothing refuses;
//! - the multi-tool planner obeys the ceiling, and the planner, the strategy
//!   advisor and the pin drill read the policy of the project;
//! - an op that stores an RPM above the ceiling exports with one warning in
//!   the rows and one line in the header. At the ceiling, and with no
//!   ceiling, no warning.

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure; the shared source scan indexes its own char buffer"
)]

mod common;
#[path = "common/source_scan.rs"]
mod source_scan;

use common::feeds_cells::{add_time_op, stock_ctx, tool_of};
use common::session::{
    generate, polygon_model, single_op_session, square_polygon, stock_over, stock_under,
};
use common::tools::{ball_tool_config, endmill_tool_config};
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::PocketConfig;
use rs_cam_core::compute::tool_config::ToolType;
use rs_cam_core::diagnostics::ids;
use rs_cam_core::feeds::{
    ChiploadSource, EMBEDDED_LUT, FeedsInput, FeedsResult, SpindleScaleReason, SpindleStrategy,
    calculate,
};
use rs_cam_core::gcode::PostConfig;
use rs_cam_core::machine::{MachineProfile, SpindleConfig};
use rs_cam_core::material::{Material, PlasticFamily, WoodSpecies};
use rs_cam_core::session::multitool::{MultitoolPlanSpec, TierFeeds};
use rs_cam_core::session::{Command, ProjectSession, ProjectSessionBuilder, SetPostConfigArgs};

/// The ceiling of the design example (rpm).
const CEILING: u32 = 8000;
const FLUTES: u32 = 2;

const OAK: Material = Material::SolidWood {
    species: WoodSpecies::WhiteOak,
};

fn run_on(
    kind: ToolType,
    diameter: f64,
    op: OperationType,
    material: &Material,
    machine: &MachineProfile,
    strategy: SpindleStrategy,
) -> FeedsResult {
    let tool = tool_of(kind, diameter, FLUTES);
    let operation = add_time_op(op, &stock_ctx());
    calculate(&FeedsInput::of_operation(
        &operation,
        &tool,
        material,
        machine,
        &EMBEDDED_LUT,
        strategy,
    ))
}

fn run(
    kind: ToolType,
    diameter: f64,
    op: OperationType,
    material: &Material,
    strategy: SpindleStrategy,
) -> FeedsResult {
    let machine = MachineProfile::default();
    run_on(kind, diameter, op, material, &machine, strategy)
}

const fn under(rpm_ceiling: u32) -> SpindleStrategy {
    SpindleStrategy::MatchChartUnder { rpm_ceiling }
}

fn advance_per_turn(r: &FeedsResult) -> f64 {
    r.feed_rate_mm_min / r.rpm
}

/// What gives the RPM of a cell before the ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    RowPrintsAnRpm,
    RowPrintsNone,
    Formula,
}

fn start_of(r: &FeedsResult) -> Start {
    match (&r.chipload_source, &r.matched_lut_row) {
        (ChiploadSource::VendorLut { .. }, Some(row))
            if row.rpm_nominal.is_some() || row.rpm_min.is_some() || row.rpm_max.is_some() =>
        {
            Start::RowPrintsAnRpm
        }
        (ChiploadSource::VendorLut { .. }, Some(_)) => Start::RowPrintsNone,
        _ => Start::Formula,
    }
}

#[test]
fn an_rpm_above_the_ceiling_comes_down_at_the_held_chip_row15c() {
    let acrylic = Material::Plastic {
        family: PlasticFamily::Acrylic,
    };
    let mut starts = Vec::new();
    let mut v_bit_rows = 0_usize;
    let mut failures = Vec::new();
    for (kind, diameter) in [
        (ToolType::EndMill, 3.175),
        (ToolType::EndMill, 6.0),
        (ToolType::EndMill, 12.7),
        (ToolType::BallNose, 6.0),
        (ToolType::BullNose, 6.0),
        (ToolType::TaperedBallNose, 3.175),
        (ToolType::VBit, 6.35),
        (ToolType::VBit, 12.7),
    ] {
        for op in [
            OperationType::Pocket,
            OperationType::Profile,
            OperationType::Trace,
            OperationType::VCarve,
            OperationType::Scallop,
            OperationType::Drill,
        ] {
            for material in [&OAK, &acrylic] {
                let free = run(kind, diameter, op, material, SpindleStrategy::MatchChart);
                if free.rpm <= f64::from(CEILING) || free.feed_rate_mm_min <= 0.0 {
                    continue;
                }
                let held = run(kind, diameter, op, material, under(CEILING));
                let name = format!("{kind:?} {diameter} mm {op:?} {material:?}");
                if held.rpm > f64::from(CEILING) {
                    failures.push(format!("{name}: {} rpm above the ceiling", held.rpm));
                    continue;
                }
                let start = start_of(&free);
                // A row that prints no RPM can start at or below the ceiling:
                // then the ceiling stops its rise and lowers nothing.
                let named = match held.derates.spindle_scale_reason {
                    SpindleScaleReason::OperatorCeiling => true,
                    SpindleScaleReason::RowPrintsNoRpm | SpindleScaleReason::Unchanged => {
                        start == Start::RowPrintsNone
                    }
                    SpindleScaleReason::ConstantChip
                    | SpindleScaleReason::PowerLimit
                    | SpindleScaleReason::FeedCeiling => false,
                };
                if !named {
                    failures.push(format!(
                        "{name}: the reason is {:?}, {} -> {} rpm, {}",
                        held.derates.spindle_scale_reason,
                        free.rpm,
                        held.rpm,
                        held.bases.rpm.text_with_inputs()
                    ));
                }
                // A feed that a machine limit cut has a thinner chip at the
                // higher RPM, so the arm does not compare those cells.
                let ratio = advance_per_turn(&held) / advance_per_turn(&free);
                if (ratio - 1.0).abs() > 1e-6 && free.warnings.is_empty() {
                    failures.push(format!(
                        "{name}: the advance per turn moves {:.5} -> {:.5}",
                        advance_per_turn(&free),
                        advance_per_turn(&held)
                    ));
                }
                v_bit_rows += usize::from(kind == ToolType::VBit && start != Start::Formula);
                if !starts.contains(&start) {
                    starts.push(start);
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    for want in [Start::RowPrintsAnRpm, Start::RowPrintsNone, Start::Formula] {
        assert!(starts.contains(&want), "no cell starts from {want:?}");
    }
    assert!(v_bit_rows > 0, "no V-bit row is held");
}

/// The example of the design: 6 mm, 2 flutes, white oak pocket.
#[test]
fn the_oak_pocket_holds_its_chip_at_8000_rpm_row15c() {
    let cell = |strategy| {
        run(
            ToolType::EndMill,
            6.0,
            OperationType::Pocket,
            &OAK,
            strategy,
        )
    };
    let free = cell(SpindleStrategy::MatchChart);
    let held = cell(under(CEILING));
    assert!(free.rpm > f64::from(CEILING), "non-vacuity: {}", free.rpm);
    assert_eq!(held.rpm, f64::from(CEILING));
    let want = free.feed_rate_mm_min / free.rpm * f64::from(CEILING);
    assert!(
        (held.feed_rate_mm_min - want).abs() < 1e-6 * want,
        "{} mm/min, not {want}",
        held.feed_rate_mm_min
    );
    assert_eq!(
        held.derates.spindle_scale_reason,
        SpindleScaleReason::OperatorCeiling
    );
    let text = held.bases.rpm.text_with_inputs();
    assert!(text.contains("the operator's rpm ceiling"), "{text}");
}

#[test]
fn a_ceiling_above_the_rpm_moves_no_field_row15c() {
    let (_, spindle_max) = MachineProfile::default().rpm_range();
    for (kind, diameter, op) in [
        (ToolType::EndMill, 6.0, OperationType::Pocket),
        (ToolType::EndMill, 12.7, OperationType::Profile),
        (ToolType::VBit, 6.35, OperationType::VCarve),
        (ToolType::EndMill, 6.0, OperationType::Drill),
    ] {
        let free = run(kind, diameter, op, &OAK, SpindleStrategy::MatchChart);
        let held = run(kind, diameter, op, &OAK, under(spindle_max as u32));
        assert_eq!(
            format!("{free:?}"),
            format!("{held:?}"),
            "{kind:?} {diameter} mm {op:?}"
        );
    }
}

#[test]
fn a_machine_that_cannot_turn_so_slowly_ships_its_lowest_rpm_row15c() {
    const LOWEST: f64 = 10_000.0;
    let machine = MachineProfile {
        spindle: SpindleConfig::Variable {
            min_rpm: LOWEST,
            max_rpm: 24_000.0,
        },
        ..MachineProfile::default()
    };
    let r = run_on(
        ToolType::EndMill,
        6.0,
        OperationType::Pocket,
        &OAK,
        &machine,
        under(CEILING),
    );
    assert_eq!(r.rpm, LOWEST);
    assert!(r.feed_rate_mm_min > 0.0);
}

/// The post config of the session with the ceiling `ceiling`.
fn state_ceiling(session: &mut ProjectSession, ceiling: Option<u32>) {
    let post = PostConfig {
        spindle_rpm_ceiling: ceiling,
        ..session.post_config().clone()
    };
    let _ = session
        .apply(Command::SetPostConfig(SetPostConfigArgs {
            post: Box::new(post),
        }))
        .expect("the post config is valid");
}

/// The feed and the RPM of each tier of a two-ball plan.
fn planned_tiers(ceiling: Option<u32>) -> Vec<(f64, u32)> {
    let dome = common::meshes::height_field(8.0, 0.5, |x, y| {
        (25.0 - x * x - y * y).max(0.0).sqrt() - 5.0
    });
    let mut builder = ProjectSessionBuilder::new().stock(stock_over(9.0, 12.0));
    let coarse = builder.add_tool(ball_tool_config(4.0));
    let fine = builder.add_tool(ball_tool_config(3.0));
    let tool_ids = [coarse, fine]
        .iter()
        .map(|&i| builder.tools().get(i).expect("the tool").id)
        .collect();
    let model_id = builder.add_model(common::session::mesh_model(dome, "dome"));
    let mut session = builder.build();
    state_ceiling(&mut session, ceiling);
    common::session::plan_multitool(
        &mut session,
        &MultitoolPlanSpec {
            setup_index: 0,
            model_id,
            tool_ids,
            tier_feeds: vec![TierFeeds::Suggest; 2],
            ..MultitoolPlanSpec::default()
        },
    )
    .expect("the plan emits");
    session
        .toolpath_configs()
        .iter()
        .map(|tc| {
            (
                tc.operation.feed_rate().expect("Suggest writes the feed"),
                tc.operation.spindle_rpm().expect("Suggest writes the RPM"),
            )
        })
        .collect()
}

#[test]
fn the_multitool_planner_obeys_the_ceiling_row15c() {
    let free = planned_tiers(None);
    let held = planned_tiers(Some(CEILING));
    assert!(!free.is_empty());
    assert_eq!(free.len(), held.len());
    for ((free_feed, free_rpm), (feed, rpm)) in free.iter().zip(&held) {
        assert!(*free_rpm > CEILING, "non-vacuity: {free_rpm} rpm");
        assert!(*rpm <= CEILING, "{rpm} rpm above the ceiling");
        assert!(feed < free_feed, "the feed follows: {free_feed} -> {feed}");
    }
}

/// The three doors that dropped the policy before row 15c. The advisor
/// publishes no RPM and the pin drill door is in the GUI crate, so this arm
/// reads the source of each Suggest call.
#[test]
fn every_door_reads_the_policy_of_the_project_row15c() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (file, count) in [
        ("src/session/compute.rs", 1),
        ("src/session/multitool.rs", 1),
        ("../rs_cam_viz/src/controller/events/pins.rs", 1),
    ] {
        let text =
            std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let text = source_scan::strip_comments(&text);
        assert!(
            !text.contains("SpindleStrategy::default()"),
            "{file} drops the spindle policy of the project"
        );
        assert_eq!(
            text.matches(".spindle_policy()").count(),
            count,
            "{file}: the count of the Suggest calls that read the policy"
        );
    }
}

/// A generated pocket whose op stores 15000 rpm.
const STORED_RPM: u32 = 15_000;

fn pocket_job() -> ProjectSession {
    let mut op = OperationConfig::Pocket(PocketConfig {
        stepover: Some(2.0),
        floor: Floor::top(2.0),
        depth_per_pass: Some(2.0),
        ..PocketConfig::default()
    });
    op.set_spindle_rpm(Some(STORED_RPM));
    let mut session = single_op_session(
        stock_under(20.0, 10.0),
        endmill_tool_config(6.0),
        polygon_model(vec![square_polygon(10.0)], "square"),
        "Fast pocket",
        op,
    );
    generate(&mut session, 0);
    session
}

#[test]
fn a_stored_rpm_above_the_ceiling_exports_with_one_warning_row15c() {
    let id = ids::FEEDS_RPM_ABOVE_STATED_CEILING;
    for (ceiling, want) in [(None, 0), (Some(STORED_RPM), 0), (Some(CEILING), 1)] {
        let mut session = pocket_job();
        state_ceiling(&mut session, ceiling);
        let program = session
            .export_gcode_checked(None)
            .expect("the ceiling never refuses an export");
        let rows: Vec<_> = program.warnings.iter().filter(|w| w.id == id).collect();
        let lines = program
            .gcode
            .lines()
            .filter(|l| l.contains("WARNING") && l.contains(id))
            .count();
        assert_eq!(rows.len(), want, "{ceiling:?}: {:?}", program.warnings);
        assert_eq!(lines, want, "{ceiling:?}: the header lines");
        assert!(
            program.gcode.contains(&format!("S{STORED_RPM}")),
            "the stored RPM ships"
        );
        for row in rows {
            assert!(
                row.detail.contains("15000 rpm") && row.detail.contains("8000"),
                "{}",
                row.detail
            );
        }
    }
}
