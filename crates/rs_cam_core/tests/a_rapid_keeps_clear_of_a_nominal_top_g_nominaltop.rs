//! G-NOMINALTOP (cut safety row 22, 2026-12-26): the rapid of an entry stops
//! [`ENTRY_CLEARANCE`] above a stock top that nobody measured.
//!
//! # The defect
//!
//! With no earlier stock, an op replays its own moves on a prism up to the
//! nominal stock top. The entry took each read of this prism as a measured
//! top, also where the op cut nothing. The first rapid then stopped 0.5 mm
//! above a top that is only a number in the job: `G0 Z0.500`. Real stock can
//! be thicker or cupped. The 3D Rough did the same with its planner stock.
//!
//! # The rule
//!
//! A read of the nominal prism is a measure only where this op cut the wood
//! lower before. At each other place the rapid stops 2 mm above the nominal
//! top, and a straight feed goes down to the start of the ramp, the helix or
//! the pecks. This start does not move. A stock of an earlier op or of a
//! simulation is a measure at each place.
//!
//! # The oracle
//!
//! [`audit`] replays the emitted moves on its own fresh prism. It does not
//! read the planner.
//!
//! Red: `dressup::top_is_measured` that returns `true` for each read. The
//! three tests of a nominal top go red. The two controls stay green.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::session::{generate, polygon_model, single_op_session_with, stock_under};
use rs_cam_core::adaptive3d::{
    Adaptive3dDepth, Adaptive3dGeometry, Adaptive3dLinking, Adaptive3dParams, ClearingStrategy3d,
    EntryStyle3d, OnePassHold, RegionOrdering,
};
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::DressupEntryStyle;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::{AdaptiveConfig, PocketConfig, ProfileConfig};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::dressup::{
    ENTRY_CONTACT_CLEARANCE, EntrySafety, EntryStockReplay, EntryStyle, apply_entry,
    without_provenance,
};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::mesh::{SpatialIndex, make_test_flat};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, PLUNGE_CLEARANCE_MM, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

/// The rapid clearance above a nominal top (mm): `dressup::ENTRY_CLEARANCE`
/// is private to the crate, and `toolpath::PLUNGE_CLEARANCE_MM` has its value.
const ENTRY_CLEARANCE: f64 = PLUNGE_CLEARANCE_MM;
/// The tool radius of each case (mm).
const RADIUS: f64 = 3.0;
/// The cell of the oracle grid (mm).
const CELL: f64 = 0.25;
const EPS: f64 = 1e-6;
/// An own cut is lower than the nominal top by more than this (mm).
const CUT_MM: f64 = 0.01;

/// The rapids of one program that go down, by the place where they stop.
#[derive(Debug, Default)]
struct Audit {
    /// Stops lower than the nominal top + [`ENTRY_CLEARANCE`], over a place
    /// that the op did not cut: `(move, Z)`. The defect.
    low_over_nominal: Vec<(usize, f64)>,
    /// Stops at the nominal top + [`ENTRY_CLEARANCE`]: `(move, next Z)`.
    at_clearance: Vec<(usize, f64)>,
    /// Stops lower, over the op's own cut.
    over_own_cut: usize,
}

/// Replay `moves` on a prism up to `top`, and sort each rapid that goes down.
fn audit(moves: &[Move], top: f64) -> Audit {
    let cutter = FlatEndmill::new(2.0 * RADIUS, 25.0);
    let lut = RadialProfileLUT::from_cutter(&cutter, LUT_SAMPLES);
    let margin = RADIUS + 5.0;
    let fold = |pick: &dyn Fn(P3) -> f64, max: bool| {
        moves.iter().map(|m| pick(m.target)).fold(
            if max {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            },
            |a, b| if max { a.max(b) } else { a.min(b) },
        )
    };
    let mut stock = TriDexelStock::from_bounds(
        &BoundingBox3 {
            min: P3::new(
                fold(&|p| p.x, false) - margin,
                fold(&|p| p.y, false) - margin,
                fold(&|p| p.z, false) - 1.0,
            ),
            max: P3::new(
                fold(&|p| p.x, true) + margin,
                fold(&|p| p.y, true) + margin,
                top,
            ),
        },
        CELL,
    );
    let mut found = Audit::default();
    for (i, pair) in moves.windows(2).enumerate() {
        let [from, m] = pair else { continue };
        let (a, b) = (from.target, m.target);
        match m.move_type {
            MoveType::Rapid => {
                if b.z > a.z - EPS {
                    continue;
                }
                // Two cells inside the tool disc: a cell on its edge can be
                // whole in this grid and cut in the grid of the op.
                let wood = stock
                    .max_conservative_top_z_in_disc(b.x, b.y, RADIUS - 2.0 * CELL)
                    .unwrap_or(top);
                if (b.z - top - ENTRY_CLEARANCE).abs() < EPS {
                    let next = moves.get(i + 2).map_or(f64::NAN, |n| n.target.z);
                    found.at_clearance.push((i + 1, next));
                } else if b.z < top + ENTRY_CLEARANCE {
                    if wood < top - CUT_MM {
                        found.over_own_cut += 1;
                    } else {
                        found.low_over_nominal.push((i + 1, b.z));
                    }
                }
            }
            MoveType::Linear { .. } => {
                stock.stamp_linear_segment(&lut, RADIUS, a, b, StockCutDirection::FromTop);
            }
            MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                assert!(a.z > top, "the cases turn the arcs off");
            }
        }
    }
    found
}

/// No rapid stops low over a nominal top, one stops at the clearance, and the
/// feed after such a stop ends at the entry start of before.
fn holds(name: &str, moves: &[Move], top: f64) -> Audit {
    let found = audit(moves, top);
    assert!(
        found.low_over_nominal.is_empty(),
        "{name}: a rapid stops less than {ENTRY_CLEARANCE} mm above a top that nobody measured: {:?}",
        found.low_over_nominal
    );
    assert!(
        !found.at_clearance.is_empty(),
        "{name}: no rapid stops {ENTRY_CLEARANCE} mm above the nominal top"
    );
    // The first entry goes into whole wood: its start is known. A later one
    // can start lower, beside an own cut (the contact read).
    let start = top + ENTRY_CONTACT_CLEARANCE;
    for (k, (i, next)) in found.at_clearance.iter().enumerate() {
        assert!(
            *next < start + EPS && (k > 0 || *next > start - EPS),
            "{name}: the feed after move {i} ends at Z {next}, not at the entry start {start}"
        );
    }
    found
}

fn flat_6() -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = 2.0 * RADIUS;
    tool
}

/// The moves of one 2.5D op on two squares, on fresh stock with its top at Z 0.
fn two_squares(op: OperationConfig, style: DressupEntryStyle) -> Vec<Move> {
    let squares = vec![
        Polygon2::rectangle(-28.0, -12.0, -4.0, 12.0),
        Polygon2::rectangle(4.0, -12.0, 28.0, 12.0),
    ];
    let mut session = single_op_session_with(
        stock_under(40.0, 12.0),
        flat_6(),
        polygon_model(squares, "two squares"),
        "op",
        op,
        |tc| {
            tc.dressups.entry_style = style;
            tc.dressups.arc_fitting = None;
            tc.dressups.lead_in_out = None;
        },
    );
    generate(&mut session, 0);
    let result = session.result_at(0).expect("a result");
    result.toolpath().moves.clone()
}

fn pocket() -> OperationConfig {
    OperationConfig::Pocket(PocketConfig {
        floor: Floor::top(4.0),
        depth_per_pass: Some(2.0),
        ..PocketConfig::default()
    })
}

#[test]
fn a_2d_entry_rapids_to_the_clearance_above_a_nominal_top_g_nominaltop() {
    let profile = OperationConfig::Profile(ProfileConfig {
        floor: Floor::top(4.0),
        depth_per_pass: Some(2.0),
        ..ProfileConfig::default()
    });
    let adaptive = OperationConfig::Adaptive(AdaptiveConfig {
        floor: Floor::top(4.0),
        depth_per_pass: Some(2.0),
        ..AdaptiveConfig::default()
    });
    let mut own = 0;
    for (name, op, style) in [
        ("pocket, ramp", pocket(), DressupEntryStyle::Ramp),
        ("pocket, helix", pocket(), DressupEntryStyle::Helix),
        ("profile, ramp", profile, DressupEntryStyle::Ramp),
        ("adaptive, helix", adaptive, DressupEntryStyle::Helix),
    ] {
        own += holds(name, &two_squares(op, style), 0.0).over_own_cut;
    }
    assert!(own > 0, "control: no rapid goes down in the op's own cut");
}

/// The nominal stock top of the 3D cases. The plate is at Z 0.
const TOP_3D: f64 = 16.0;

fn rough_3d(
    style: EntryStyle3d,
    strategy: ClearingStrategy3d,
    stay_down: Option<f64>,
    prior: Option<TriDexelStock>,
) -> Vec<Move> {
    let mesh = make_test_flat(40.0);
    let index = SpatialIndex::build(&mesh, 8.0);
    let params = Adaptive3dParams {
        entry_clearance_mm: ENTRY_CONTACT_CLEARANCE,
        ramp_feed_rate: None,
        geometry: Adaptive3dGeometry {
            tool_radius: RADIUS,
            envelope_radius: RADIUS,
            stepover: 1.8,
            tolerance: 0.1,
            segment_merge_tolerance: None,
            min_cutting_radius: 0.0,
            boundary: None,
            world_stock_xy_bbox: None,
            centre_boundary: Vec::new(),
            gouge_probe: None,
        },
        depth: Adaptive3dDepth {
            depth_per_pass: 4.0,
            stock_to_leave: 0.0,
            stock_top_z: TOP_3D,
            stock_bottom_z: None,
            z_floor: None,
            detect_flat_areas: false,
            rest_top_z: None,
        },
        linking: Adaptive3dLinking {
            region_ordering: RegionOrdering::Global,
            min_region_cut_length_mm: 0.0,
            max_stay_down_distance_mm: stay_down,
            stay_down_clearance_mm: 0.5,
            step_split: None,
            keep_down_route: None,
            level_contour: None,
            rest_region_filter: None,
            one_pass_hold: OnePassHold::Off,
        },
        trochoid_cap_mult: 1.6,
        engagement_measure: rs_cam_core::adaptive::EngagementMeasure::DiskArea,
        feed_rate: 2400.0,
        plunge_rate: 500.0,
        safe_z: TOP_3D + 5.0,
        entry_style: style,
        initial_stock: prior,
        clearing_strategy: strategy,
    };
    rs_cam_core::adaptive3d::adaptive_3d_toolpath_output_with_cancel(
        &mesh,
        &index,
        &FlatEndmill::new(2.0 * RADIUS, 25.0),
        &params,
        &rs_cam_core::interrupt::NeverCancel,
        None,
    )
    .expect("NeverCancel never cancels")
    .toolpath
    .moves
}

const HELIX_3D: EntryStyle3d = EntryStyle3d::Helix {
    radius: 1.8,
    pitch: 1.0,
    fallback_ramp_angle_deg: 3.0,
};

#[test]
fn a_3d_rough_entry_rapids_to_the_clearance_above_a_nominal_top_g_nominaltop() {
    let mut own = 0;
    let ramp = EntryStyle3d::Ramp { max_angle_deg: 3.0 };
    let contour = ClearingStrategy3d::ContourParallel;
    let geodesic = ClearingStrategy3d::GeodesicAdaptive;
    for (strategy, style, stay_down) in [
        (contour, EntryStyle3d::Plunge, Some(0.0)),
        (contour, EntryStyle3d::Plunge, None),
        (contour, HELIX_3D, Some(0.0)),
        (contour, ramp, Some(0.0)),
        // The bore of a Geodesic Adaptive helix is a branch of its own.
        (geodesic, HELIX_3D, None),
    ] {
        let moves = rough_3d(style, strategy, stay_down, None);
        let name = format!("{strategy:?}, {style:?}, keep-down {stay_down:?}");
        own += holds(&name, &moves, TOP_3D).over_own_cut;
    }
    assert!(own > 0, "control: no rapid goes down in the op's own cut");
}

/// Control: the planner stock is a stock of before the op. Its top is a
/// measure, and the rapid goes down to the contact clearance.
#[test]
fn a_3d_rough_on_an_earlier_stock_keeps_its_rapid_g_nominaltop() {
    let block = TriDexelStock::from_stock(-23.0, -23.0, 23.0, 23.0, 0.0, TOP_3D, 0.5);
    for style in [EntryStyle3d::Plunge, HELIX_3D] {
        let moves = rough_3d(
            style,
            ClearingStrategy3d::ContourParallel,
            Some(0.0),
            Some(block.clone()),
        );
        let lowest_first = moves
            .iter()
            .take_while(|m| m.move_type == MoveType::Rapid)
            .map(|m| m.target.z)
            .fold(f64::INFINITY, f64::min);
        assert!(
            (lowest_first - TOP_3D - ENTRY_CONTACT_CLEARANCE).abs() < EPS,
            "{style:?}: the first rapid stops at Z {lowest_first}"
        );
    }
}

/// Two entries at `(20, 10)` with the entry style `style`: the first into
/// whole wood to Z -3, the second over that cut to Z -6. Gives the lowest
/// rapid before each entry, and the Z where the first ramp, helix or plunge
/// starts.
fn two_levels(style: EntryStyle, prior: Option<&TriDexelStock>, clearance: f64) -> ([f64; 2], f64) {
    let cutter = FlatEndmill::new(2.0 * RADIUS, 25.0);
    let mut tp = Toolpath::new();
    for z in [-3.0, -6.0] {
        tp.rapid_to_with_intent(P3::new(20.0, 10.0, 10.0), MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(20.0, 10.0, z), 300.0, MoveIntent::EntryPlunge);
        // Wider than the tool: no wood at the nominal top touches its disc.
        for (x, y) in [
            (60.0, 8.0),
            (0.0, 8.0),
            (0.0, 12.0),
            (60.0, 12.0),
            (20.0, 10.0),
        ] {
            tp.feed_to_with_intent(P3::new(x, y, z), 900.0, MoveIntent::ClearingCut);
        }
        tp.rapid_to_with_intent(P3::new(20.0, 10.0, 10.0), MoveIntent::Retract);
    }
    let out = without_provenance(apply_entry(
        AnnotatedToolpath::new(tp),
        style,
        300.0,
        EntrySafety {
            stock_top: 0.0,
            surface: None,
            fold_lap_cap: None,
            own_stock: Some(EntryStockReplay {
                cutter: &cutter,
                prior,
            }),
            ramp_feed: None,
            stock_top_measured: false,
            rapid_limit_z: f64::NEG_INFINITY,
            contact_clearance: clearance,
            contact_top: None,
            core_contact_top: None,
            core_top: None,
            helix_floor_lap: false,
            helix_containment: None,
            core: None,
            chord_lift: None,
        },
        RADIUS,
    ));
    let moves = out.toolpath.moves;
    let second = moves
        .iter()
        .position(|m| m.intent == MoveIntent::Retract)
        .expect("a retract between the levels");
    let lowest = |part: &[Move]| {
        part.iter()
            .filter(|m| m.move_type == MoveType::Rapid)
            .map(|m| m.target.z)
            .fold(f64::INFINITY, f64::min)
    };
    let (first_level, second_level) = moves.split_at(second);
    let entry = moves
        .iter()
        .position(|m| {
            matches!(
                m.intent,
                MoveIntent::EntryRamp | MoveIntent::EntryHelix | MoveIntent::EntryPlunge
            )
        })
        .expect("an entry move");
    let start = moves
        .get(entry - 1)
        .map_or(f64::NAN, |before| before.target.z);
    ([lowest(first_level), lowest(second_level)], start)
}

#[test]
fn only_an_own_cut_makes_a_nominal_top_a_measure_g_nominaltop() {
    let block = TriDexelStock::from_stock(-10.0, -10.0, 70.0, 30.0, -20.0, 0.0, 0.25);
    let [ramp, helix, plunge] = [
        EntryStyle::Ramp { max_angle_deg: 3.0 },
        EntryStyle::Helix {
            radius: 1.0,
            pitch: 1.0,
            fallback_ramp_angle_deg: 3.0,
        },
        EntryStyle::Plunge,
    ];
    let near = |a: f64, b: f64| (a - b).abs() < EPS;
    for style in [ramp, helix, plunge] {
        // A clearance above the contact clearance does not lift the start.
        for clearance in [ENTRY_CONTACT_CLEARANCE, 1.5] {
            let name = format!("{style:?}, entry clearance {clearance}");
            let (rapids, start) = two_levels(style, None, clearance);
            assert!(near(rapids[0], ENTRY_CLEARANCE), "{name}: {rapids:?}");
            assert!(
                near(rapids[1], -3.0 + ENTRY_CONTACT_CLEARANCE),
                "over the own cut, {name}: {rapids:?}"
            );
            assert!(near(start, ENTRY_CONTACT_CLEARANCE), "{name}: {start}");
            let (rapids, start_measured) = two_levels(style, Some(&block), clearance);
            assert!(
                near(rapids[0], ENTRY_CONTACT_CLEARANCE),
                "on an earlier stock, {name}: {rapids:?}"
            );
            assert!(near(start, start_measured), "{name}: the start moved");
        }
    }
}
