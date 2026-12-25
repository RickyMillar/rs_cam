//! K5 CentreCut, the plan stage (feeds contract P7 commit C): a 3D Rough
//! with a tool that does not cut at its centre lays every cut and link
//! descent at the tool's limit slope.
//!
//! The case is op 1 of nz-wanaka-21 ("Back bulk rough 18 mm"): the 18 mm 2F
//! end mill with `centre_cutting = { stated = "no",
//! centre_core_diameter_mm = 8.0, blade_protrusion_mm = 1.0 }` (operator
//! file lines 237-258), Geodesic Adaptive, stepover 3.16, depth per pass 9,
//! ramp 3 deg, a stay-down link (operator file lines 604-640). Before
//! commit C only the entries read the limit (`effective_entry_style`,
//! `emit_ramp`); the cut path and the link path draped down a slope as
//! steep as the surface, so the simulation gate
//! (`SimulationResult::non_centre_cutting_descents`) caught them.
//!
//! The fixture is built the wanaka way: a surface at the stock top with a
//! pocket sunk below it. An entry in the pocket ramps out over the surface
//! at the stock top: the G-RAMPTERRAIN clip held each leg there and the leg
//! end dropped to the level, steeper than the limit; and an entry that the
//! drape lifted onto the surface left the drop to the first cut segment.
//! Measured on wanaka op 1 at deb03a1a9: 31 entry ramp strikes and 6 cut
//! strikes. The plate of the G-CENTRECUT sentry and a smooth bump are the
//! no-regression cases.
//!
//! A `StraightPlunge` op with the same tool and `CoreRamp::OnOwnCut` (Trace)
//! ramps along its line where the plunge goes deeper than the protrusion
//! (cut safety row 16c; before it, plan rule K4 kept the plunge). Where the
//! line is too short for the core, the plunge stays. It gives the
//! G-CENTRECUT warning at generation (`safety.non_centre_cutting_plunge`)
//! and a CentreCut row in the lineage.
//!
//! "The clamp changes nothing for a centre-cutting tool" is held by
//! `--lib the_descent_clamp_changes_only_a_tool_with_a_centre_core_k5`
//! (feeds contract P40 A4). The session test that compared the steepest fed
//! descent of two roughs read the falls of lifted ramp legs, and P39 took
//! those legs out of the pocket fixture.
//!
//! Red: remove the plan clamp (`dressup::entry_descent::replan_descent_at_limit`
//! not called, and `adaptive3d::path::clamp_descents_to_limit` returning its
//! input). The pocket case then has core strikes.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use rs_cam_core::adaptive3d::PlaceWhy;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy,
};
use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
};
use rs_cam_core::diagnostics::ids;
use rs_cam_core::mesh::{TriangleMesh, make_test_flat};
use rs_cam_core::session::{ProjectSession, SimulationOptions, SimulationResolution};

/// Half the stock width (mm), as the G-CENTRECUT sentry.
const HALF: f64 = 30.0;
/// The stock top (mm), as the G-CENTRECUT sentry.
const STOCK_TOP_Z: f64 = 12.0;

/// Tool 6 of nz-wanaka-21 (operator file lines 237-258): diameter 18.0,
/// flute 20 (estimated), shank 6 (estimated), stickout 25 (estimated),
/// 2 flutes (estimated), centre core 8, blade protrusion 1 (stated).
fn bulk_18(centre: bool) -> ToolConfig {
    let basis = "bare number before K3 (2026-11)";
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.name = "18 mm 2F".to_owned();
    tool.diameter = 18.0;
    tool.set_cutting_length(ToolFact::estimated(20.0, basis));
    tool.set_shank_diameter(ToolFact::estimated(6.0, basis));
    tool.set_stickout(ToolFact::estimated(25.0, basis));
    tool.set_flute_count(ToolFact::estimated(2, basis));
    tool.set_centre_cutting(ToolFact::Stated(if centre {
        CentreCutting::Yes
    } else {
        CentreCutting::No(NonCentreCuttingGeometry {
            centre_core_diameter_mm: 8.0,
            blade_protrusion_mm: 1.0,
        })
    }));
    tool
}

/// Op 1 (operator file lines 625-640): stepover 3.16, depth per pass 9,
/// leave 0, feed 4200, ramp 3 deg, Geodesic Adaptive; the stay-down link
/// at its default reach.
fn op1() -> OperationConfig {
    op1_at(9.0)
}

/// Op 1 with another depth per pass.
fn op1_at(depth_per_pass: f64) -> OperationConfig {
    OperationConfig::Adaptive3d(Adaptive3dConfig {
        stepover: Some(3.16),
        depth_per_pass: Some(depth_per_pass),
        stock_to_leave_axial: 0.0,
        feed_rate: Some(4200.0),
        entry_style: Adaptive3dEntryStyle::Ramp,
        ramp_angle_deg: rs_cam_core::feeds::entry_rule::EntryAngle::Stated(3.0),
        clearing_strategy: ClearingStrategy::GeodesicAdaptive,
        max_stay_down_distance_mm: None,
        ..Adaptive3dConfig::default()
    })
}

/// The rough of `mesh` with `tool`, generated and simulated.
fn rough(mesh: TriangleMesh, tool: ToolConfig) -> ProjectSession {
    rough_over(mesh, tool, HALF, op1())
}

/// The rough of `mesh` with `tool` and `op` over a stock of half width
/// `half`, generated and simulated.
fn rough_over(
    mesh: TriangleMesh,
    tool: ToolConfig,
    half: f64,
    op: OperationConfig,
) -> ProjectSession {
    let mut session = common::session::single_op_session_with(
        common::session::stock_over(half, STOCK_TOP_Z),
        tool,
        common::session::mesh_model(mesh, "k5_centrecut"),
        "Back bulk rough 18 mm",
        op,
        |tc| tc.dressups.arc_fitting = None,
    );
    common::session::generate(&mut session, 0);
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation runs");
    session
}

/// The dome: a smooth bump in the middle of the plate, 8 mm high under the
/// 12 mm stock top, `8 exp(-(r / 10)^2)`. Its flanks are steeper than the
/// limit of the 18 mm bit (`atan(1 / 8)`).
fn dome() -> TriangleMesh {
    common::meshes::height_field(HALF, 1.0, |x, y| 8.0 * (-(x * x + y * y) / 100.0).exp())
}

/// The wanaka shape: a surface at the stock top (Z 12) with a 40 mm square
/// pocket sunk to Z 2, the walls one grid cell wide.
fn pocket_block() -> TriangleMesh {
    common::meshes::height_field(HALF, 1.0, |x, y| {
        if x.abs() < 20.0 && y.abs() < 20.0 {
            2.0
        } else {
            STOCK_TOP_Z
        }
    })
}

/// The keep-down plunge case (nz-wanaka-wide front, TP20, 2026-12-19): a
/// cone pit with its bottom at Z 2 and walls at a slope of 0.4 (22 deg),
/// in a plate at the stock top. A flat 18 mm tool that stands in the pit
/// has a drop-cutter floor that rises on each side faster than the ramp
/// slope of the core (3 deg). So no zigzag leg in any direction lowers the
/// start column to an entry at the bottom of the region
/// (`dressup::entry_descent::replan_descent_at_limit` gives `None`), and
/// before the fix the ramp emitter fed a straight plunge into the wood
/// over the core.
fn cone_pit() -> TriangleMesh {
    common::meshes::height_field(HALF, 1.0, |x, y| (2.0 + 0.4 * x.hypot(y)).min(STOCK_TOP_Z))
}

#[track_caller]
fn assert_inside_the_limit(session: &ProjectSession, case: &str) {
    let result = session.result_at(0).expect("a result");
    assert!(
        result.toolpath().moves.len() > 20,
        "{case}: the rough cuts ({} moves)",
        result.toolpath().moves.len()
    );
    let sim = session.simulation_result().expect("a simulation");
    assert!(
        sim.non_centre_cutting_descents.is_empty(),
        "{case}: {} core strikes, first {:?}",
        sim.non_centre_cutting_descents.len(),
        sim.non_centre_cutting_descents.first()
    );
    let trace = sim.cut_trace.clone();
    let exported = session
        .export_gcode_checked(trace.as_deref())
        .expect("the export writes the program (Q6)");
    assert!(
        !exported.warnings.iter().any(|w| {
            w.id == ids::SAFETY_NON_CENTRE_CUTTING_DESCENT
                || w.id == ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE
        }),
        "{case}: no CentreCut warning: {:?}",
        exported.warnings
    );
}

#[test]
fn the_plate_rough_keeps_its_limit() {
    let session = rough(make_test_flat(2.0 * HALF), bulk_18(false));
    assert_inside_the_limit(&session, "plate");
}

#[test]
fn the_pocket_rough_lays_its_entries_and_cuts_at_the_limit() {
    let session = rough(pocket_block(), bulk_18(false));
    assert_inside_the_limit(&session, "pocket");
}

/// The operator rule of 2026-12-19: "the r18 should always ramp or helix a
/// big enough area to cut that center core". Where no ramp or helix at the
/// core limit takes the core to the level floor (the cone pit), the rough
/// leaves the bowl round that entry and plans the rest from another entry
/// (lead ruling 2026-12-19, option 2 then option 1). The core strikes no
/// wood, and the finding names the pit as stock left because no entry
/// reaches it. Before the fix the ramp emitter
/// fed a 6.016 mm plunge over the core.
#[test]
fn the_pit_rough_never_plunges_its_core_into_wood() {
    let session = rough(cone_pit(), bulk_18(false));
    let result = session.result_at(0).expect("a result");
    assert!(
        result.stats.non_centre_cutting_plunge.is_none(),
        "pit: the generation names a plunge: {:?}",
        result.stats.non_centre_cutting_plunge
    );
    assert_inside_the_limit(&session, "pit");
    let left = result
        .stats
        .rough_left_stock
        .as_ref()
        .expect("pit: the rough reports the stock it leaves");
    assert!(
        left.left
            .places
            .iter()
            .any(|p| p.why == PlaceWhy::NoCoreEntry && p.lo[0] < 0.0 && p.hi[0] > 0.0),
        "pit: no left place over the pit names the core entry: {:?}",
        left.left.places
    );
}

#[test]
fn the_bump_rough_keeps_its_limit() {
    let session = rough(dome(), bulk_18(false));
    assert_inside_the_limit(&session, "bump");
}

/// K5 CentreCut on a `StraightPlunge` op: a Trace with the 18 mm `No` tool,
/// 3 mm deep, ramps along its line. No plunge goes deeper than the protrusion,
/// so no record, no lineage row and no warning is left. (Before row 16c the
/// plunge stayed: one record, one row, one warning. The sentry
/// `a_core_tool_goes_down_only_beside_its_core_g_coredescent` holds the short
/// line, which keeps the plunge.)
#[test]
fn a_trace_with_a_no_tool_ramps_each_deep_plunge() {
    use rs_cam_core::compute::catalog::OperationType;
    use rs_cam_core::compute::config::StockSource;
    use rs_cam_core::compute::feasibility::PhysicalRule;
    use rs_cam_core::toolpath::MoveIntent;
    let (mut session, index) = common::op_fixtures::case_session(common::op_fixtures::CaseSpec {
        name: "trace",
        // A trace 3 mm deep in one pass: deeper than the 1 mm protrusion (the
        // fixture depth, 1 mm, and the default pass, 0.5 mm, are not).
        op: {
            let mut op = OperationConfig::new_default(OperationType::Trace);
            if let OperationConfig::Trace(cfg) = &mut op {
                cfg.depth = Some(3.0);
                cfg.depth_per_pass = Some(3.0);
            }
            op
        },
        prior: common::op_fixtures::Prior::None,
        stock_source: StockSource::Fresh,
        frame: common::op_fixtures::Frame::TopUp,
        fixture: common::op_fixtures::Fixture::Standard,
        tool: Some(bulk_18(false)),
    });
    common::session::generate(&mut session, index);
    let result = session.result_at(index).expect("a result");
    let moves = &result.toolpath().moves;
    assert!(!moves.is_empty(), "the trace generates (Q6)");
    assert!(
        moves.iter().any(|m| m.intent == MoveIntent::EntryRamp),
        "the entry ramps along the line"
    );
    let plunge = result.stats.non_centre_cutting_plunge;
    assert!(plunge.is_none(), "no plunge is left: {plunge:?}");
    assert!(
        !result
            .lineage
            .rules
            .iter()
            .any(|r| r.rule() == PhysicalRule::CentreCut),
        "no CentreCut row in the lineage"
    );
    let exported = session
        .export_gcode_checked(None)
        .expect("the export writes the program (Q6)");
    assert!(
        !exported
            .warnings
            .iter()
            .any(|w| w.id == ids::SAFETY_NON_CENTRE_CUTTING_PLUNGE),
        "no warning: {:?}",
        exported.warnings
    );
}

/// The half width of the bowl-and-flat plate and its stock (mm).
const WIDE_HALF: f64 = 60.0;
/// The bowl of the bowl-and-flat plate: centre `(PIT_X, 0)`, bottom Z 2,
/// slope 0.2 (11 deg, steeper than the 3 deg ramp of op 1). The floor is
/// flat at Z 2 for `x > FLAT_X`.
const PIT_X: f64 = -30.0;
const PIT_SLOPE: f64 = 0.2;
const FLAT_X: f64 = 10.0;

/// The height of the bowl-and-flat plate at `(x, y)`.
fn bowl_and_flat_z(x: f64, y: f64) -> f64 {
    if x > FLAT_X {
        2.0
    } else {
        (2.0 + PIT_SLOPE * (x - PIT_X).hypot(y)).min(STOCK_TOP_Z)
    }
}

/// The lead ruling of 2026-12-19 (option 2, then option 1): ONE region
/// that holds a bowl and a wide area. The bowl is the widest part, so the
/// planner seeds its first entry there, and that entry refuses: no 3 deg
/// ramp or helix takes the core to the level floor in the bowl.
fn bowl_and_flat() -> TriangleMesh {
    common::meshes::height_field(WIDE_HALF, 1.0, bowl_and_flat_z)
}

/// A refused first entry leaves the bowl round it, and the planner cuts
/// the rest of the region from another entry. Before the ruling (option 3)
/// the whole region stayed uncut: about 11,000 mm2 of `NoCoreEntry`.
///
/// The bound: the uncut `NoCoreEntry` area is no larger than the bowl. The
/// bowl is the stock where the model stands under the stock top and
/// `x <= FLAT_X`; the test counts it on a 1 mm grid of the stock. Each
/// place box lies in the box of the bowl disc (radius
/// `(STOCK_TOP_Z - 2) / PIT_SLOPE = 50` mm) grown by the tool radius
/// (9 mm). The flat is cut to its floor across its width.
#[test]
fn a_refusing_bowl_leaves_only_the_bowl_and_the_flat_is_cut() {
    use rs_cam_core::toolpath::MoveType;
    let session = rough_over(bowl_and_flat(), bulk_18(false), WIDE_HALF, op1());
    assert_inside_the_limit(&session, "bowl and flat");
    let result = session.result_at(0).expect("a result");
    let places = &result
        .stats
        .rough_left_stock
        .as_ref()
        .expect("the left-stock record")
        .left
        .places;
    let bowl: Vec<_> = places
        .iter()
        .filter(|p| p.why == PlaceWhy::NoCoreEntry)
        .collect();
    assert!(!bowl.is_empty(), "the bowl refuses an entry: {places:?}");
    let cells = (2.0 * WIDE_HALF) as i32;
    let bowl_area = (0..cells)
        .flat_map(|i| (0..cells).map(move |j| (i, j)))
        .map(|(i, j)| {
            (
                -WIDE_HALF + 0.5 + f64::from(i),
                -WIDE_HALF + 0.5 + f64::from(j),
            )
        })
        .filter(|&(x, y)| x <= FLAT_X && bowl_and_flat_z(x, y) < STOCK_TOP_Z)
        .count() as f64;
    let area: f64 = bowl.iter().map(|p| p.area_mm2).sum();
    assert!(
        area <= bowl_area,
        "the uncut area {area:.0} mm2 is larger than the bowl ({bowl_area:.0} mm2): {places:?}"
    );
    let reach = (STOCK_TOP_Z - 2.0) / PIT_SLOPE + 9.0;
    for p in &bowl {
        assert!(
            p.lo[0] >= PIT_X - reach
                && p.hi[0] <= FLAT_X + 9.0
                && p.lo[1] >= -reach
                && p.hi[1] <= reach,
            "a NoCoreEntry place lies outside the bowl: {p:?}"
        );
    }
    let floor: Vec<_> = result
        .toolpath()
        .moves
        .iter()
        .filter(|m| !matches!(m.move_type, MoveType::Rapid) && m.target.z <= 2.0 + 1e-6)
        .map(|m| m.target)
        .collect();
    let span = |f: fn(&rs_cam_core::geo::P3) -> f64| {
        floor
            .iter()
            .map(f)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    let (x_lo, x_hi) = span(|p| p.x);
    let (y_lo, y_hi) = span(|p| p.y);
    // The tool centre stands on the floor at `x >= FLAT_X + 9` (the tool
    // radius from the bowl edge) and the plan keeps it inside the stock
    // edge. Two stepovers of op 1 (3.16 mm) are the slack for the last pass
    // at each side.
    let slack = 2.0 * 3.16;
    assert!(
        x_lo <= FLAT_X + 9.0 + slack
            && x_hi >= WIDE_HALF - slack
            && y_lo <= -WIDE_HALF + slack
            && y_hi >= WIDE_HALF - slack,
        "the flat is cut to its floor across its width: x {x_lo:.1}..{x_hi:.1} y {y_lo:.1}..{y_hi:.1}"
    );
}

/// A cone pit (bottom Z 2, slope 0.4) round `(-25, -25)`, near the corner
/// of the plate, and a flat floor at Z 2 for `x > 0`. A later entry of the
/// plan (not the first) stands in the pit and refuses.
fn corner_pit() -> TriangleMesh {
    common::meshes::height_field(HALF, 1.0, |x, y| {
        let cone = (2.0 + 0.4 * (x + 25.0).hypot(y + 25.0)).min(STOCK_TOP_Z);
        if x > 0.0 { cone.min(2.0) } else { cone }
    })
}

/// A later entry that refuses moves along its cut to the first point with
/// a core-legal descent (`LevelSink::reenter_cut`), and the cut goes out
/// from there. The bound: the uncut `NoCoreEntry` area is at most one
/// stepover square of op 1 (3.16 x 3.16 mm2). The cut skips only the
/// points before the new entry, and the next pass, one stepover away,
/// cuts the stock beside them. With no move along the cut (the whole cut
/// stays uncut) the area is 90 mm2.
#[test]
fn a_refused_later_entry_moves_along_its_cut() {
    let session = rough(corner_pit(), bulk_18(false));
    assert_inside_the_limit(&session, "corner pit");
    let result = session.result_at(0).expect("a result");
    let places = &result
        .stats
        .rough_left_stock
        .as_ref()
        .expect("the left-stock record")
        .left
        .places;
    let area: f64 = places
        .iter()
        .filter(|p| p.why == PlaceWhy::NoCoreEntry)
        .map(|p| p.area_mm2)
        .sum();
    assert!(area > 0.0, "a later entry in the pit refuses: {places:?}");
    assert!(
        area <= 3.16 * 3.16,
        "the uncut area {area:.0} mm2 is larger than one stepover square: {places:?}"
    );
}

/// The pits of the many-pits plate: the first ten entry seeds of the 2D
/// planner on the 120 mm square region, in the order it takes them, when
/// each seed before refuses (planner log, 2026-12-20). The planner seeds at
/// the distance-transform maximum of the outline less the bowls before, and
/// the outline is the same square whatever the floor, so the order holds
/// while every seed refuses. Seed 8 splits the outline; seeds 9 and 10 are
/// first entries of its pieces.
const PITS: [(f64, f64); 10] = [
    (-1.5, -1.5),
    (31.5, 31.5),
    (31.5, -33.0),
    (-33.0, 31.5),
    (-33.0, -33.0),
    (-1.5, -45.0),
    (-45.0, -1.5),
    (-52.5, -52.5),
    (43.5, -1.5),
    (-1.5, 43.95),
];
/// The pit cones of the many-pits plate: bottom Z 2, slope 0.2 (as the
/// bowl-and-flat plate), flat at Z 7 between the pits. The plate stays
/// under the stock top, so the whole stock is one region at the Z 3 level.
const PITS_SLOPE: f64 = 0.2;
const PITS_PLATEAU_Z: f64 = 7.0;

/// The height of the many-pits plate at `(x, y)`.
fn many_pits_z(x: f64, y: f64) -> f64 {
    let d = PITS
        .iter()
        .map(|&(px, py)| (x - px).hypot(y - py))
        .fold(f64::INFINITY, f64::min);
    (2.0 + PITS_SLOPE * d).min(PITS_PLATEAU_Z)
}

/// Lead ruling 2026-12-20: a refused first entry tries the next seed until
/// the seeds of the outline run out; no cap of new plans exists. Here ten
/// first entries refuse, one in each pit, before the eleventh takes the
/// plate. With a cap of 8 new plans the ninth refusal left the rest of the
/// outline (about 14,400 mm2) uncut.
///
/// The bound: each refused seed lies within the tool radius (9 mm) of its
/// pit, and its bowl is the disc of the tool radius round the seed, so the
/// stock that each pit leaves lies in the disc of the tool diameter round
/// the pit. The lower level leaves only the part under it. So each
/// `NoCoreEntry` place holds a pit, and the uncut `NoCoreEntry` area is at
/// most ten such discs. More than 8 pits hold a `NoCoreEntry` place. With
/// the cap, the left outline gives places that hold no pit (measured
/// 2026-12-20: 12 places, 8 of them with no pit).
#[test]
fn more_than_eight_refused_first_entries_leave_only_their_bowls() {
    let tool = bulk_18(false);
    let tool_diameter = tool.diameter;
    let session = rough_over(
        common::meshes::height_field(WIDE_HALF, 1.0, many_pits_z),
        tool,
        WIDE_HALF,
        op1(),
    );
    let result = session.result_at(0).expect("a result");
    let places = &result
        .stats
        .rough_left_stock
        .as_ref()
        .expect("the left-stock record")
        .left
        .places;
    let left: Vec<_> = places
        .iter()
        .filter(|p| p.why == PlaceWhy::NoCoreEntry)
        .collect();
    let holds = |p: &&rs_cam_core::adaptive3d::LeftPlace, (px, py): (f64, f64)| {
        p.lo[0] <= px && px <= p.hi[0] && p.lo[1] <= py && py <= p.hi[1]
    };
    let refused = PITS
        .iter()
        .filter(|&&pit| left.iter().any(|p| holds(p, pit)))
        .count();
    assert!(
        refused > 8,
        "more than 8 first entries refuse, one in each pit: {refused} pits hold a place: {places:?}"
    );
    let bound = PITS.len() as f64 * std::f64::consts::PI * tool_diameter * tool_diameter;
    let area: f64 = left.iter().map(|p| p.area_mm2).sum();
    assert!(
        area <= bound,
        "the uncut area {area:.0} mm2 is larger than the pit discs ({bound:.0} mm2): {places:?}"
    );
    for p in &left {
        assert!(
            PITS.iter().any(|&pit| holds(p, pit)),
            "a NoCoreEntry place holds no pit: {p:?}"
        );
    }
    assert_inside_the_limit(&session, "many pits");
}
