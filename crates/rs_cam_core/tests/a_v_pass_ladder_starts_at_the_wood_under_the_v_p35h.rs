//! P35 H: the pass ladder of a V-bit Project Curve in a slot cut before
//! it, from remaining stock, starts at the wood that the V touches, sample
//! by sample.
//!
//! Found 2026-11-24 on the wanaka job ("V rivers and lakes", 20 deg V-bit,
//! `depth_per_pass = 0.75`, in a 6 mm channel cut before it): the ladder
//! took ONE top for the whole op (the highest stock top under any sample,
//! about Z 16) and the lowest tip of the whole op (Z 2.34). The path
//! follows a relief, so that span (13.9 mm) is the relief plus the depth,
//! not the depth: 19 passes. The air-cut filter then dropped the moves in
//! air, sample by sample, and left the rapid hops of each dropped chain
//! (7471 `G0` lines at the retract plane, about 7.5 min of the 86.5 min).
//!
//! The fixture: a board with its top at Z 20. A sloped surface
//! `z = 6 + 0.05 x` (Z 4 to 8 over X -40 to 40). A 6 mm Project Curve
//! cuts a channel along Y 0 with its floor 4 mm over the surface (Z 8 to
//! 12). Then a 20 deg V-bit (3.175 mm) Project Curve along the same line,
//! its tip 2.2 mm over the surface, from remaining stock, with
//! `depth_per_pass = 0.75`. The V engages 1.8 mm of wood (plus the slope
//! over the reach of its envelope, under 0.15 mm), so 3 passes.
//!
//! # The claims
//!
//! - (a) The op has `ceil(1.8 / 0.75) = 3` passes (the rapid-order
//!   barriers plus one).
//! - (b) Each fed cut of the first pass is within one pass depth (plus one
//!   simulation cell) under the channel floor.
//! - (c) No fed cut is in air for the tool (the test of the air-cut
//!   filter on the stock before the op).
//! - (d) No rapid hop is left with no fed move: between two fed moves at
//!   most two rapids reach the retract plane (the retract and the travel
//!   to the next start).
//!
//! Red proof (measured 2026-11-24 with the three files of before): the
//! ladder top is one Z (the channel floor at X 40) and the bottom is the
//! lowest tip, so (a) has 8 passes (barriers at moves 2, 4, 6, 8, 10, 174,
//! 338): five passes are only the two rapids of a chain that the filter
//! dropped, the hops that (d) names. (b) and (c) are green before P35 H:
//! the filter keeps only the moves that touch wood.
//!
//! ```text
//! cargo test -p rs_cam_core -q --test a_v_pass_ladder_starts_at_the_wood_under_the_v_p35h
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the measured figures are the record of the step"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::op_fixtures::{SIM_CELL_MM, run_prior};
use common::session::{mesh_model, pinned_heights, polygon_model, toolpath_config};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::StockSource;
use rs_cam_core::compute::operation_configs::{ProjectCurveConfig, ProjectCurveProjection};
use rs_cam_core::compute::tool_config::{CentreCutting, ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::geo::P2;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{ProjectSession, ProjectSessionBuilder};
use rs_cam_core::tool::MillingCutter as _;
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath};
use rs_cam_core::trace::toolpath_spans::SpanKind;

const STOCK_TOP: f64 = 20.0;
/// The surface `z = SURFACE_Z0 + SLOPE x`.
const SURFACE_Z0: f64 = 6.0;
const SLOPE: f64 = 0.05;
/// The channel floor over the surface, and the V tip over the surface
/// (mm): the depths of the two ops are their negatives.
const CHANNEL_OVER: f64 = 4.0;
const V_OVER: f64 = 2.2;
const STEP: f64 = 0.75;
const CURVE_X0: f64 = -40.0;
const CURVE_X1: f64 = 40.0;

fn channel_floor(x: f64) -> f64 {
    SURFACE_Z0 + SLOPE * x + CHANNEL_OVER
}

fn board() -> StockConfig {
    StockConfig {
        x: 100.0,
        y: 40.0,
        z: Some(STOCK_TOP),
        origin_x: -50.0,
        origin_y: -20.0,
        origin_z: 0.0,
        auto_from_model: false,
        ..StockConfig::default()
    }
}

/// The V-bit of the wanaka job: 3.175 mm, 20 deg included, a flute long
/// enough for the cut (the flute-length lift is not under test here).
fn vbit() -> ToolConfig {
    let mut t = ToolConfig::test_default(ToolId::from_raw(0), ToolType::VBit);
    t.name = "V-bit 20 deg".to_owned();
    t.diameter = 3.175;
    t.shaft_diameter = 3.175;
    t.included_angle = 20.0;
    t.set_cutting_length(ToolFact::Stated(9.0));
    t.set_shank_diameter(ToolFact::Stated(3.175));
    t.set_stickout(ToolFact::Stated(25.0));
    t.set_flute_count(ToolFact::Stated(1));
    t.set_centre_cutting(ToolFact::Stated(CentreCutting::Yes));
    t.set_v_tip_diameter(ToolFact::Stated(0.0));
    t
}

/// The channel (toolpath 0) and the V (toolpath 1).
fn session() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new().stock(board());
    let mill = builder.add_tool(endmill_tool_config(6.0));
    let mill_id = rs_cam_core::ids::ToolId::from_raw(builder.tools()[mill].id.raw());
    let v = builder.add_tool(vbit());
    let v_id = rs_cam_core::ids::ToolId::from_raw(builder.tools()[v].id.raw());
    let surface = builder.add_model(mesh_model(
        height_field(60.0, 5.0, |x, _| SURFACE_Z0 + SLOPE * x),
        "p35h_slope",
    ));
    let curve = builder.add_model(polygon_model(
        vec![Polygon2::open_path(vec![
            P2::new(CURVE_X0, 0.0),
            P2::new(CURVE_X1, 0.0),
        ])],
        "p35h_curve",
    ));
    let mut channel = toolpath_config(
        "channel",
        OperationConfig::ProjectCurve(ProjectCurveConfig {
            depth: Some(-CHANNEL_OVER),
            depth_per_pass: Some(3.0),
            surface_model_id: Some(surface),
            projection: ProjectCurveProjection::Point,
            ..ProjectCurveConfig::default()
        }),
        mill_id,
        curve,
    );
    channel.heights = pinned_heights(STOCK_TOP, 0.0);
    let _ = builder.add_toolpath(0, channel).expect("add the channel");
    let mut groove = toolpath_config(
        "v groove",
        OperationConfig::ProjectCurve(ProjectCurveConfig {
            depth: Some(-V_OVER),
            depth_per_pass: Some(STEP),
            surface_model_id: Some(surface),
            projection: ProjectCurveProjection::Point,
            ..ProjectCurveConfig::default()
        }),
        v_id,
        curve,
    );
    groove.heights = pinned_heights(STOCK_TOP, 0.0);
    groove.stock_source = StockSource::FromRemainingStock;
    let _ = builder.add_toolpath(0, groove).expect("add the V");
    builder.build()
}

fn is_cut(intent: MoveIntent) -> bool {
    !matches!(
        intent,
        MoveIntent::EntryPlunge | MoveIntent::EntryApproach | MoveIntent::Linking
    )
}

#[test]
fn a_v_pass_ladder_starts_at_the_wood_under_the_v_p35h() {
    let mut session = session();
    run_prior(&mut session);
    let cancel = AtomicBool::new(false);
    let _ = session
        .generate_toolpath(1, &cancel)
        .expect("the V generates");
    let id = session.toolpath_configs()[1].id;
    let prior = std::sync::Arc::clone(
        session
            .simulation_result()
            .expect("the channel simulation")
            .prior_stocks
            .get(&id)
            .expect("the V has a prior stock"),
    );
    let result = session.result_at(1).expect("a result");
    let annotated = result.annotated();
    let tp: &Toolpath = &annotated.toolpath;
    let barriers: Vec<usize> = annotated
        .spans
        .iter()
        .filter(|s| s.kind == SpanKind::RapidOrderBarrier)
        .map(|s| s.start_move)
        .collect();
    let passes = barriers.len() + 1;
    let fed: Vec<usize> = (0..tp.moves.len())
        .filter(|&i| tp.moves[i].move_type != MoveType::Rapid)
        .collect();
    eprintln!(
        "{passes} passes, {} moves, {} fed",
        tp.moves.len(),
        fed.len()
    );
    assert!(fed.len() > 100, "non-vacuity: {} fed moves", fed.len());

    // (a)
    assert_eq!(
        passes, 3,
        "ceil(1.8 / 0.75) = 3 passes; barriers at {barriers:?}"
    );

    // (b) The first pass: the moves before the first barrier.
    let first_end = barriers.first().copied().unwrap_or(tp.moves.len());
    let mut first_cuts = 0;
    for m in &tp.moves[..first_end] {
        if m.move_type == MoveType::Rapid || !is_cut(m.intent) {
            continue;
        }
        first_cuts += 1;
        let floor = channel_floor(m.target.x);
        assert!(
            m.target.z >= floor - STEP - SIM_CELL_MM,
            "a cut of the first pass at ({:.2}, {:.2}, {:.2}) is {:.2} mm under the channel floor \
             {floor:.2}; one pass is {STEP} mm",
            m.target.x,
            m.target.y,
            m.target.z,
            floor - m.target.z
        );
    }
    assert!(
        first_cuts > 10,
        "non-vacuity: {first_cuts} cuts in the first pass"
    );

    // (c) The test of the air-cut filter: the tool touches the stock before
    // the op (its clearance tip Z is above the tip, less the clearance).
    let cutter = rs_cam_core::compute::cutter::build_cutter(&vbit()).expect("the V-bit builds");
    let radius = cutter.envelope_radius_mm();
    for &i in &fed {
        let m = &tp.moves[i];
        if !is_cut(m.intent) {
            continue;
        }
        let contact =
            prior.max_clearance_tip_z_for_profile(m.target.x, m.target.y, radius, &cutter);
        assert!(
            contact.is_some_and(|c| c > m.target.z - rs_cam_core::dressup::AIR_CUT_CLEARANCE_MM),
            "a fed cut at ({:.2}, {:.2}, {:.2}) is in air (the tool touches the stock at {contact:?})",
            m.target.x,
            m.target.y,
            m.target.z
        );
    }

    // (d) The retract plane is the highest rapid.
    let plane = tp
        .moves
        .iter()
        .filter(|m| m.move_type == MoveType::Rapid)
        .map(|m| m.target.z)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut at_plane = 0usize;
    let mut worst = 0usize;
    for m in &tp.moves {
        if m.move_type == MoveType::Rapid {
            if (m.target.z - plane).abs() < 1e-6 {
                at_plane += 1;
                worst = worst.max(at_plane);
            }
        } else {
            at_plane = 0;
        }
    }
    assert!(
        worst <= 2,
        "a run of {worst} rapids at the retract plane Z {plane:.2} with no fed move: a hop of a \
         chain with no cut"
    );
}
