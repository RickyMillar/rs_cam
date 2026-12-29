//! G-BOARDRAPID (C-8, cut safety review 2026-12-23): no rapid goes into the
//! unknown space below the stock bottom.
//!
//! The law: the space below the stock bottom is unknown until THIS op cuts
//! it. The spoilboard can stand there, and the grid of a simulated stock
//! holds the block only. So an empty column or a place off the grid is no
//! proof of air. No stage reads unknown space as air or puts a rapid in it.
//! A space that this op cut is known: a rapid may go down in it, with the
//! clearance of each other rapid.
//!
//! The owner of the law is `TriDexelStock::rapid_limit_z`: it takes the
//! place, the radius and the end of a descent. Five places read it: the air
//! filter, the start of a ramp or helix entry, the split of an entry
//! descent, the plunge of a rest ramp entry that has no ladder, and the
//! rapid floor of a 3D Rough entry. In the full chain another read hides a
//! fault of some parts, so three lib tests hold them alone
//! (`cargo test -p rs_cam_core --lib g_boardrapid`): the full disc of the
//! query, the rest ramp plunge and the 3D Rough entry.
//!
//! The judge of this file is an independent replay ([`below`]). It reads the
//! moves and the tool shape, and no stock: each part of the tool that a
//! rapid takes below the bottom must stand in the volume that an earlier FED
//! move of the same op swept with the full tool.
//!
//! Speed: a descent with no proof keeps its rapid down to one plunge
//! clearance above the bottom, and feeds only the rest. A descent into the
//! own cut keeps its rapid.
//!
//! ```text
//! cargo test -p rs_cam_core --test no_rapid_ends_below_the_stock_bottom_g_boardrapid
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::session::{
    generate_all_in_plan_order, mesh_model, polygon_model, polygon_model_with_points,
    toolpath_config,
};
use common::tools::{ball_tool_config, endmill_tool_config, tapered_ball_tool_config};
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{DressupEntryStyle, StockSource};
use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy, DrillConfig, DrillCycleType,
    PocketConfig, ProfileConfig, ScallopConfig,
};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::compute::transform::{FaceUp, ZRotation};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::dressup::{
    AirBridgeTiming, EntrySafety, EntryStockReplay, EntryStyle, apply_entry, filter_air_cuts,
    without_provenance,
};
use rs_cam_core::geo::{P2, P3};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::session::{
    Command, LoadedModel, ProjectSession, ProjectSessionBuilder, SetSetupRotationArgs,
    SetSimulationResolutionArgs, SimulationResolution,
};
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::tool::{FlatEndmill, MillingCutter};
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, PLUNGE_CLEARANCE_MM, Toolpath};
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

/// The block (mm). Its bottom is `z = 0` in the setup frame.
const W: f64 = 70.0;
const D: f64 = 50.0;
const H: f64 = 24.0;
/// Simulation cell (mm).
const CELL_MM: f64 = 0.5;
/// The level step (mm) of the passes.
const DPP: f64 = 3.0;
/// The depth (mm) of a floor below the stock bottom.
const BELOW: f64 = 8.0;
/// The Z tolerance (mm) of the compares of this file.
const EPS: f64 = 1e-6;

fn stock_at(origin: [f64; 3]) -> StockConfig {
    StockConfig {
        x: W,
        y: D,
        z: Some(H),
        origin_x: origin[0],
        origin_y: origin[1],
        origin_z: origin[2],
        auto_from_model: false,
        ..StockConfig::default()
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon2 {
    Polygon2::new(vec![
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ])
}

/// A part that leaves the block (at `origin`) through its +X side: a bar
/// inside, and a cross bar 8 mm outside. The path around the cross bar is
/// long, so the air filter bridges it at each feed of this file.
fn off_side(origin: [f64; 3]) -> LoadedModel {
    let ring = [
        (30.0, 10.0),
        (W + 8.0, 10.0),
        (W + 8.0, -30.0),
        (W + 30.0, -30.0),
        (W + 30.0, D + 30.0),
        (W + 8.0, D + 30.0),
        (W + 8.0, 40.0),
        (30.0, 40.0),
    ];
    let ring = ring.map(|(x, y)| P2::new(x + origin[0], y + origin[1]));
    polygon_model(vec![Polygon2::new(ring.to_vec())], "off")
}

fn profile(below: f64) -> OperationConfig {
    OperationConfig::Profile(ProfileConfig {
        floor: Floor::StockBottom { depth: below },
        depth_per_pass: Some(DPP),
        ..ProfileConfig::default()
    })
}

fn pocket(below: f64) -> OperationConfig {
    OperationConfig::Pocket(PocketConfig {
        stepover: Some(2.0),
        floor: Floor::StockBottom { depth: below },
        depth_per_pass: Some(DPP),
        ..PocketConfig::default()
    })
}

/// One op of a job.
struct Op {
    op: OperationConfig,
    tool: ToolConfig,
    model: LoadedModel,
    source: StockSource,
    entry: DressupEntryStyle,
}

fn build(ops: Vec<Op>, origin: [f64; 3], face_up: FaceUp, rotation: ZRotation) -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new().stock(stock_at(origin));
    let setup = builder.add_setup("Cut".to_owned(), face_up);
    for (i, o) in ops.into_iter().enumerate() {
        let tool = builder.add_tool(o.tool);
        let tool_id = builder.tools()[tool].id;
        let model_id = builder.add_model(o.model);
        let mut config = toolpath_config(&format!("op {i}"), o.op, tool_id, model_id);
        config.stock_source = o.source;
        config.dressups.entry_style = o.entry;
        let _ = builder.add_toolpath(setup, config).expect("add the op");
    }
    let mut session = builder.build();
    let _ = session
        .apply(Command::SetSetupRotation(SetSetupRotationArgs {
            setup_index: setup,
            z_rotation: rotation,
        }))
        .expect("the rotation");
    let _ = session
        .apply(Command::SetSimulationResolution(
            SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(CELL_MM),
            },
        ))
        .expect("a positive cell");
    let failures = generate_all_in_plan_order(&mut session, &AtomicBool::new(false));
    assert!(failures.is_empty(), "every op generates: {failures:?}");
    session
}

/// The moves of the last op of a job in the plain setup.
fn last_moves(ops: Vec<Op>) -> Vec<Move> {
    let last = ops.len() - 1;
    let session = build(ops, [0.0; 3], FaceUp::Top, ZRotation::Deg0);
    session
        .result_at(last)
        .expect("a result")
        .toolpath()
        .moves
        .clone()
}

/// A rapid that takes the tool below the stock bottom.
struct Below {
    /// Every part of the tool below the bottom stands in the own cut.
    proof: bool,
    /// The least height (mm) of the tool above the own cut. `-inf`: no
    /// earlier feed swept a part of the space.
    gap: f64,
    /// The end of the rapid.
    end: P3,
    text: String,
}

/// The rim (mm) that the replay leaves off the tool disc: a rapid at the XY
/// of an earlier feed stands in the kerf of that feed.
const RIM_MM: f64 = 0.01;
/// The rounding (mm) of the heights of the replay.
const REPLAY_EPS: f64 = 1e-3;

/// The lowest height at which a fed move `from -> to` of the tool swept the
/// XY point `p`. `None`: the tool never stood over it. Each candidate is a
/// real tool position, so the height is never below the true one.
fn swept_height(from: P3, to: P3, p: P2, cutter: &dyn MillingCutter) -> Option<f64> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len_sq = dx * dx + dy * dy;
    let nearest = if len_sq > 1e-12 {
        (((p.x - from.x) * dx + (p.y - from.y) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        1.0
    };
    (0..=32)
        .map(|i| f64::from(i) / 32.0)
        .chain([nearest])
        .filter_map(|t| {
            let c = from + (to - from) * t;
            let r = (p.x - c.x).hypot(p.y - c.y);
            (r <= cutter.radius())
                .then(|| cutter.height_at_radius(r))
                .flatten()
                .map(|h| c.z + h)
        })
        .min_by(f64::total_cmp)
}

/// The independent replay: every rapid of one op that takes the tool below
/// `bottom` (a lift straight up goes through the kerf the tool stands in, and
/// is left out), with its proof.
fn below(moves: &[Move], bottom: f64, cutter: &dyn MillingCutter) -> Vec<Below> {
    let rim = cutter.radius() - RIM_MM;
    let mut disc = vec![(0.0, 0.0, 0.0)];
    for ring in 1..=8 {
        let r = rim * f64::from(ring) / 8.0;
        let n = 8 * ring;
        for k in 0..n {
            let a = std::f64::consts::TAU * f64::from(k) / f64::from(n);
            let h = cutter.height_at_radius(r).expect("inside the tool");
            disc.push((r * a.cos(), r * a.sin(), h));
        }
    }
    let mut out = Vec::new();
    for (i, w) in moves.windows(2).enumerate() {
        let (a, b) = (w[0].target, w[1].target);
        let lateral = (a.x - b.x).hypot(a.y - b.y);
        let lift = lateral <= EPS && b.z >= a.z;
        if w[1].move_type != MoveType::Rapid || lift || a.z.min(b.z) >= bottom - EPS {
            continue;
        }
        let steps = (lateral / CELL_MM).ceil().max(1.0);
        let mut gap = f64::INFINITY;
        let mut t = if lateral <= EPS { 1.0 } else { 0.0 };
        while t <= 1.0 + EPS {
            let tip = a + (b - a) * t;
            // Only a feed that goes below the bottom near the tool is a proof.
            let near: Vec<(P3, P3)> = moves[..=i]
                .windows(2)
                .filter(|f| matches!(f[1].move_type, MoveType::Linear { .. }))
                .map(|f| (f[0].target, f[1].target))
                .filter(|(f, g)| {
                    let reach = 2.0 * cutter.radius();
                    f.z.min(g.z) < bottom
                        && f.x.min(g.x) <= tip.x + reach
                        && f.x.max(g.x) >= tip.x - reach
                        && f.y.min(g.y) <= tip.y + reach
                        && f.y.max(g.y) >= tip.y - reach
                })
                .collect();
            for &(x, y, h) in &disc {
                let z = tip.z + h;
                if z >= bottom {
                    continue;
                }
                let p = P2::new(tip.x + x, tip.y + y);
                let own = near
                    .iter()
                    .filter_map(|&(f, g)| swept_height(f, g, p, cutter))
                    .fold(f64::INFINITY, f64::min);
                gap = gap.min(z - own);
            }
            t += 1.0 / steps;
        }
        out.push(Below {
            proof: gap >= -REPLAY_EPS,
            gap,
            end: b,
            text: format!(
                "({:.3} {:.3} {:.3}) -> G0 ({:.3} {:.3} {:.3}), {gap:.3} mm above the own cut",
                a.x, a.y, a.z, b.x, b.y, b.z
            ),
        });
    }
    out
}

/// The rapids that break the law: below the bottom, with no proof.
fn broken(moves: &[Move], bottom: f64, tool: &ToolConfig) -> Vec<String> {
    let cutter = build_cutter(tool).expect("a tool");
    below(moves, bottom, &cutter)
        .into_iter()
        .filter(|b| !b.proof)
        .map(|b| b.text)
        .collect()
}

fn min_z(moves: &[Move]) -> f64 {
    moves
        .iter()
        .map(|m| m.target.z)
        .fold(f64::INFINITY, f64::min)
}

/// The feed moves that end below `bottom`.
fn fed_below(moves: &[Move], bottom: f64) -> usize {
    moves
        .iter()
        .filter(|m| m.move_type != MoveType::Rapid && m.target.z < bottom - EPS)
        .count()
}

/// The longest vertical feed (mm) that ends below `bottom`.
fn longest_fed_descent(moves: &[Move], bottom: f64) -> f64 {
    moves
        .windows(2)
        .filter(|w| w[1].move_type != MoveType::Rapid && w[1].target.z < bottom - EPS)
        .filter(|w| (w[0].target.x - w[1].target.x).hypot(w[0].target.y - w[1].target.y) <= EPS)
        .map(|w| w[0].target.z - w[1].target.z)
        .fold(0.0, f64::max)
}

fn v_tool() -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::VBit);
    tool.included_angle = 60.0;
    tool
}

const ENTRIES: [DressupEntryStyle; 3] = [
    DressupEntryStyle::None,
    DressupEntryStyle::Ramp,
    DressupEntryStyle::Helix,
];

/// 1. The case of the finding: a profile that leaves the block on one side,
///    with remaining stock and with fresh stock, for each entry and for each
///    class of tool shape.
#[test]
fn a_profile_that_leaves_the_stock_feeds_below_the_bottom() {
    let mut red = Vec::new();
    for source in [StockSource::FromRemainingStock, StockSource::Fresh] {
        for entry in ENTRIES {
            for (name, tool) in [
                ("flat", endmill_tool_config(6.0)),
                ("v", v_tool()),
                ("ball", ball_tool_config(6.0)),
                ("taper", tapered_ball_tool_config(3.0, 7.0, 6.0)),
            ] {
                let moves = last_moves(vec![Op {
                    op: profile(BELOW),
                    tool: tool.clone(),
                    model: off_side([0.0; 3]),
                    source,
                    entry,
                }]);
                assert!(
                    fed_below(&moves, 0.0) > 0 && (min_z(&moves) + BELOW).abs() < EPS,
                    "the pass must go {BELOW} mm below the bottom"
                );
                for b in broken(&moves, 0.0, &tool) {
                    red.push(format!("{source:?} {entry:?} {name}: {b}"));
                }
            }
        }
    }
    assert!(
        red.is_empty(),
        "rapids below the bottom:\n{}",
        red.join("\n")
    );
}

/// 2. A through opening on the grid: a pocket cuts through the block, then a
///    profile starts in the opening and goes deeper. The split of the entry
///    descent reads the depth of the pocket there, below the bottom.
#[test]
fn a_descent_in_a_through_opening_feeds_below_the_bottom() {
    let mut red = Vec::new();
    for entry in ENTRIES {
        let moves = last_moves(vec![
            Op {
                op: pocket(5.0),
                tool: endmill_tool_config(6.0),
                model: polygon_model(vec![rect(18.0, 1.0, 42.0, 49.0)], "open"),
                source: StockSource::Fresh,
                entry: DressupEntryStyle::Ramp,
            },
            Op {
                op: profile(BELOW),
                tool: endmill_tool_config(6.0),
                model: polygon_model(vec![rect(30.0, 10.0, 60.0, 40.0)], "part"),
                source: StockSource::FromRemainingStock,
                entry,
            },
        ]);
        assert!(fed_below(&moves, 0.0) > 0);
        red.extend(
            broken(&moves, 0.0, &endmill_tool_config(6.0))
                .into_iter()
                .map(|b| format!("{entry:?}: {b}")),
        );
    }
    assert!(
        red.is_empty(),
        "rapids below the bottom:\n{}",
        red.join("\n")
    );
}

/// 3. A drill beside the block with remaining stock drills the board: each
///    peck stays a feed. The re-entry of a peck cycle is a rapid in the hole
///    that this op drilled, so it can end below the bottom, but never below
///    the depth that the op already fed there.
#[test]
fn a_drill_beside_the_stock_feeds_each_peck() {
    for cycle in [DrillCycleType::Simple, DrillCycleType::Peck] {
        let xy = [-10.0, 20.0];
        let moves = last_moves(vec![Op {
            op: OperationConfig::Drill(DrillConfig {
                floor: Floor::StockBottom { depth: 12.0 },
                cycle,
                peck_depth: Some(6.0),
                ..DrillConfig::default()
            }),
            tool: endmill_tool_config(6.0),
            model: polygon_model_with_points(Vec::new(), &[xy, [20.0, 20.0]], "holes"),
            source: StockSource::FromRemainingStock,
            entry: DressupEntryStyle::None,
        }]);
        let mut deepest_fed = f64::INFINITY;
        for m in moves
            .iter()
            .filter(|m| (m.target.x - xy[0]).hypot(m.target.y - xy[1]) < EPS)
        {
            if m.move_type == MoveType::Rapid {
                assert!(
                    m.target.z >= 0.0 - EPS || m.target.z >= deepest_fed - EPS,
                    "{cycle:?}: a rapid to {} before a feed to that depth",
                    m.target.z
                );
            } else {
                deepest_fed = deepest_fed.min(m.target.z);
            }
        }
        assert!(
            (deepest_fed + 12.0).abs() < EPS,
            "{cycle:?}: the hole beside the block is fed to its floor, got {deepest_fed}"
        );
    }
}

/// A flat plate whose top stands `below` mm under the stock bottom.
fn plate(below: f64) -> LoadedModel {
    mesh_model(
        common::meshes::height_field_grid(20.0, 5.0, 7, 10.0, 5.0, 7, |_, _| -below),
        "plate",
    )
}

/// 4. A surface op with remaining stock: the rest ramp entry with no ladder
///    plunges, and its rapid stops above the bottom.
#[test]
fn a_rest_ramp_entry_of_a_surface_op_feeds_below_the_bottom() {
    let moves = last_moves(vec![
        Op {
            op: pocket(5.0),
            tool: endmill_tool_config(6.0),
            model: polygon_model(vec![rect(12.0, 2.0, 58.0, 48.0)], "open"),
            source: StockSource::Fresh,
            entry: DressupEntryStyle::Ramp,
        },
        Op {
            op: OperationConfig::Scallop(ScallopConfig {
                scallop_height: 0.1,
                ..ScallopConfig::default()
            }),
            tool: endmill_tool_config(6.0),
            model: plate(BELOW),
            source: StockSource::FromRemainingStock,
            entry: DressupEntryStyle::Ramp,
        },
    ]);
    assert!(fed_below(&moves, 0.0) > 0);
    let red = broken(&moves, 0.0, &endmill_tool_config(6.0));
    assert!(
        red.is_empty(),
        "rapids below the bottom:\n{}",
        red.join("\n")
    );
}

/// The greatest height (mm) above the own cut at which a proven rapid may
/// stop: the plunge clearance. A rapid that stops higher feeds air.
fn assert_goes_down_to_the_own_cut(moves: &[Move], what: &str) {
    let cutter = build_cutter(&endmill_tool_config(6.0)).expect("a tool");
    let all = below(moves, 0.0, &cutter);
    assert!(
        all.iter().any(|b| b.proof && b.end.z < -EPS),
        "{what}: no rapid goes down into the own cut below the bottom"
    );
    for b in all.iter().filter(|b| b.proof) {
        assert!(b.gap >= 0.0, "{what}: {}", b.text);
    }
    assert!(
        all.iter()
            .any(|b| b.proof && b.gap <= PLUNGE_CLEARANCE_MM + EPS),
        "{what}: each rapid stops above the clearance"
    );
}

/// 5. The 3D Rough plans the rapid floor of each entry itself. It reads the
///    cut that its own upper levels left below the bottom, and the rapid
///    goes down to the clearance above that cut.
#[test]
fn a_3d_rough_entry_goes_down_in_its_own_cut_only() {
    let mut red = Vec::new();
    // Each row has an entry that goes down by rapid below the bottom. The
    // helix op at Depth/Pass 4 has one entry only, above the bottom (row 44).
    for (entry_style, depth_per_pass) in [
        (Adaptive3dEntryStyle::Helix, 3.0),
        (Adaptive3dEntryStyle::Ramp, 4.0),
    ] {
        let moves = last_moves(vec![Op {
            op: OperationConfig::Adaptive3d(Adaptive3dConfig {
                stepover: Some(2.0),
                depth_per_pass: Some(depth_per_pass),
                entry_style,
                clearing_strategy: ClearingStrategy::GeodesicAdaptive,
                ..Adaptive3dConfig::default()
            }),
            tool: endmill_tool_config(6.0),
            model: plate(BELOW),
            source: StockSource::Fresh,
            entry: DressupEntryStyle::None,
        }]);
        assert!(fed_below(&moves, 0.0) > 0);
        assert_goes_down_to_the_own_cut(&moves, &format!("{entry_style:?}"));
        red.extend(
            broken(&moves, 0.0, &endmill_tool_config(6.0))
                .into_iter()
                .map(|b| format!("{entry_style:?}: {b}")),
        );
    }
    assert!(
        red.is_empty(),
        "rapids below the bottom:\n{}",
        red.join("\n")
    );
}

/// 6. A turned setup and a block off the origin: the bottom and the moves
///    are in one frame. The bottom comes from the moves here (the deepest
///    pass less the depth of the floor), so the test does not read the box
///    that the repair reads.
#[test]
fn a_turned_setup_reads_the_bottom_in_its_own_frame() {
    let origin = [5.0, -3.0, -11.0];
    let mut red = Vec::new();
    for face_up in [FaceUp::Top, FaceUp::Bottom] {
        for &rotation in ZRotation::ALL {
            let session = build(
                vec![Op {
                    op: profile(DPP),
                    tool: endmill_tool_config(6.0),
                    model: off_side(origin),
                    source: StockSource::FromRemainingStock,
                    entry: DressupEntryStyle::None,
                }],
                origin,
                face_up,
                rotation,
            );
            let moves = &session.result_at(0).expect("a result").toolpath().moves;
            let bottom = min_z(moves) + DPP;
            assert!(fed_below(moves, bottom) > 0);
            red.extend(
                broken(moves, bottom, &endmill_tool_config(6.0))
                    .into_iter()
                    .map(|b| format!("{face_up:?} {rotation:?}: {b}")),
            );
        }
    }
    assert!(
        red.is_empty(),
        "rapids below the bottom:\n{}",
        red.join("\n")
    );
}

/// 7. The control: a pass at the exact stock bottom is a normal through cut.
///    The air filter still bridges its part outside the block, and the
///    bridge still goes down to the bottom by rapid.
#[test]
fn a_pass_at_the_exact_bottom_keeps_its_rapid() {
    let moves = last_moves(vec![Op {
        op: profile(0.0),
        tool: endmill_tool_config(6.0),
        model: off_side([0.0; 3]),
        source: StockSource::FromRemainingStock,
        entry: DressupEntryStyle::None,
    }]);
    assert!(min_z(&moves).abs() < EPS);
    assert!(
        moves
            .iter()
            .any(|m| m.move_type == MoveType::Rapid && m.target.z.abs() < EPS),
        "the bridge down to the exact bottom stays a rapid"
    );
}

/// The safe plane of the direct filter tests.
const SAFE_Z: f64 = 30.0;

/// `filter_air_cuts` on a block that is 20 x 20, from 0 to [`H`].
fn filtered(tp: &Toolpath) -> Toolpath {
    let stock = TriDexelStock::from_stock(0.0, 0.0, 20.0, 20.0, 0.0, H, CELL_MM);
    let link = rs_cam_core::machine::MachineProfile::default().link_kinematics();
    without_provenance(filter_air_cuts(
        AnnotatedToolpath::new(tp.clone()),
        &stock,
        &FlatEndmill::new(6.0, 25.0),
        SAFE_Z,
        0.1,
        AirBridgeTiming {
            feed_rate_mm_min: 100.0,
            link: &link,
        },
    ))
    .toolpath
}

/// 8. The filter judges the full path: a feed that starts below the bottom
///    and ends above it beside the block stays a feed.
#[test]
fn a_feed_that_rises_from_below_the_bottom_stays_fed() {
    let mut tp = Toolpath::new();
    tp.rapid_to_with_intent(P3::new(40.0, 10.0, SAFE_Z), MoveIntent::Linking);
    tp.feed_to_with_intent(P3::new(40.0, 10.0, -2.0), 300.0, MoveIntent::EntryPlunge);
    tp.feed_to_with_intent(P3::new(90.0, 10.0, 3.0), 100.0, MoveIntent::ClearingCut);
    tp.feed_to_with_intent(P3::new(140.0, 10.0, 3.0), 100.0, MoveIntent::ClearingCut);
    tp.rapid_to_with_intent(P3::new(140.0, 10.0, SAFE_Z), MoveIntent::Retract);
    let out = filtered(&tp);
    assert!(
        out.moves.iter().any(|m| m.move_type != MoveType::Rapid
            && (m.target - P3::new(90.0, 10.0, 3.0)).norm() < EPS),
        "the rise out of the board stays fed: {:?}",
        out.moves
    );
    assert!(
        !out.moves
            .iter()
            .any(|m| m.move_type != MoveType::Rapid && m.target.x > 100.0),
        "the control: the air pass above the bottom is still bridged"
    );
    assert!(
        broken(&out.moves, 0.0, &endmill_tool_config(6.0)).is_empty(),
        "{:?}",
        out.moves
    );
}

/// 9. Speed: a descent beside the block keeps its rapid down to one plunge
///    clearance above the bottom, and feeds only the rest.
#[test]
fn a_descent_below_the_bottom_keeps_its_rapid_down_to_the_clearance() {
    let mut tp = Toolpath::new();
    tp.rapid_to_with_intent(P3::new(40.0, 10.0, SAFE_Z), MoveIntent::Linking);
    tp.feed_to_with_intent(P3::new(40.0, 10.0, -2.0), 300.0, MoveIntent::EntryPlunge);
    tp.feed_to_with_intent(P3::new(40.0, 15.0, -2.0), 900.0, MoveIntent::ClearingCut);
    tp.rapid_to_with_intent(P3::new(40.0, 15.0, SAFE_Z), MoveIntent::Retract);
    let out = filtered(&tp);
    let z: Vec<(bool, f64)> = out
        .moves
        .iter()
        .map(|m| (m.move_type == MoveType::Rapid, m.target.z))
        .collect();
    assert_eq!(
        z,
        [
            (true, SAFE_Z),
            (true, PLUNGE_CLEARANCE_MM),
            (false, -2.0),
            (false, -2.0),
            (true, SAFE_Z)
        ]
    );

    // The same on the product path, for a profile that starts outside the
    // block, below its bottom.
    let moves = last_moves(vec![Op {
        op: profile(BELOW),
        tool: endmill_tool_config(6.0),
        model: polygon_model(vec![rect(W + 10.0, 10.0, W + 30.0, 40.0)], "beside"),
        source: StockSource::FromRemainingStock,
        entry: DressupEntryStyle::None,
    }]);
    assert!(fed_below(&moves, 0.0) > 0);
    let longest = longest_fed_descent(&moves, 0.0);
    assert!(
        longest <= BELOW + PLUNGE_CLEARANCE_MM + EPS,
        "a descent feeds {longest} mm"
    );
}

/// 10. Case (a) on the product path: a fresh profile with helix entries.
///     Each level below the bottom starts in the cut of the level above it,
///     so the rapid goes down to the clearance above that cut.
#[test]
fn a_fresh_op_goes_down_by_rapid_in_its_own_cut() {
    let moves = last_moves(vec![Op {
        op: profile(BELOW),
        tool: endmill_tool_config(6.0),
        model: polygon_model(vec![rect(20.0, 15.0, 50.0, 35.0)], "part"),
        source: StockSource::Fresh,
        entry: DressupEntryStyle::Helix,
    }]);
    assert_goes_down_to_the_own_cut(&moves, "fresh helix");
    let red = broken(&moves, 0.0, &endmill_tool_config(6.0));
    assert!(red.is_empty(), "no proof:\n{}", red.join("\n"));
}

/// The bottom of the block of the direct entry tests; the block top is 10.
const ENTRY_TOP: f64 = 10.0;

/// The helix entry on a plunge to Z-6 at `(20, 10 + offset)`, after the op
/// cut a slot to Z-3 (3 mm into the board) with the same 6 mm tool. The slot
/// goes from `y = 6` to `y = 14`.
fn second_level(offset: f64, prior: Option<&TriDexelStock>) -> Vec<Move> {
    let cutter = FlatEndmill::new(6.0, 25.0);
    let mut tp = Toolpath::new();
    for y in [9.0, 10.0, 11.0] {
        tp.rapid_to_with_intent(P3::new(0.0, y, SAFE_Z), MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(0.0, y, -3.0), 300.0, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(P3::new(60.0, y, -3.0), 900.0, MoveIntent::ClearingCut);
        tp.rapid_to_with_intent(P3::new(60.0, y, SAFE_Z), MoveIntent::Retract);
    }
    let y = 10.0 + offset;
    tp.rapid_to_with_intent(P3::new(20.0, y, SAFE_Z), MoveIntent::Linking);
    tp.feed_to_with_intent(P3::new(20.0, y, -6.0), 300.0, MoveIntent::EntryPlunge);
    tp.feed_to_with_intent(P3::new(60.0, y, -6.0), 900.0, MoveIntent::ClearingCut);
    tp.rapid_to_with_intent(P3::new(60.0, y, SAFE_Z), MoveIntent::Retract);
    let out = without_provenance(apply_entry(
        AnnotatedToolpath::new(tp),
        EntryStyle::Helix {
            radius: 1.0,
            pitch: 1.0,
            fallback_ramp_angle_deg: 3.0,
        },
        300.0,
        EntrySafety {
            stock_top: ENTRY_TOP,
            surface: None,
            fold_lap_cap: None,
            own_stock: Some(EntryStockReplay {
                cutter: &cutter,
                prior,
            }),
            ramp_feed: None,
            stock_top_measured: false,
            rapid_limit_z: f64::NEG_INFINITY,
            contact_clearance: 0.5,
            contact_top: None,
            core_contact_top: None,
            core_top: None,
            helix_floor_lap: false,
            helix_containment: None,
            core: None,
            chord_lift: None,
        },
        3.0,
    ));
    out.toolpath.moves
}

/// The lowest rapid of the second entry of [`second_level`] at XY `(20, y)`.
fn lowest_rapid_at(moves: &[Move], y: f64) -> f64 {
    moves
        .iter()
        .filter(|m| m.move_type == MoveType::Rapid)
        .filter(|m| (m.target.y - y).abs() < EPS && (m.target.x - 20.0).abs() < 5.0)
        .map(|m| m.target.z)
        .fold(f64::INFINITY, f64::min)
}

/// 11. Case (b): the whole disc of the tool must stand over the own cut. At
///     the centre of the own slot the rapid goes down to the clearance; with
///     the centre in the slot and a part of the disc over wood or board that
///     the op did not cut, the rapid stays above the bottom.
#[test]
fn a_disc_partly_off_the_own_cut_keeps_the_limit() {
    let tool = endmill_tool_config(6.0);
    let control = second_level(0.0, None);
    let z = lowest_rapid_at(&control, 10.0);
    assert!(
        (-3.0..=-3.0 + PLUNGE_CLEARANCE_MM).contains(&z),
        "in the own cut the rapid stops the clearance above Z-3, not at Z{z}"
    );
    assert!(broken(&control, 0.0, &tool).is_empty());

    for offset in [1.5, 2.0, 3.0, 3.9] {
        let moves = second_level(offset, None);
        let z = lowest_rapid_at(&moves, 10.0 + offset);
        assert!(z >= 0.0, "offset {offset}: a rapid to Z{z}");
        let red = broken(&moves, 0.0, &tool);
        assert!(red.is_empty(), "offset {offset}:\n{}", red.join("\n"));
    }
}

/// 12. Cases (c) and (d) of an entry: a prior stock ends at the block, so a
///     place beside it and an opening of an earlier op hold no wood below
///     the bottom, and no proof. The limit stays, also over the own slot.
#[test]
fn a_prior_stock_gives_no_proof_below_the_block() {
    let beside = TriDexelStock::from_stock(100.0, 0.0, 120.0, 20.0, 0.0, ENTRY_TOP, CELL_MM);
    let mut open = TriDexelStock::from_stock(-10.0, 0.0, 70.0, 20.0, 0.0, ENTRY_TOP, CELL_MM);
    // An earlier op cut the opening y 2..18 through the block, 4 mm into the
    // board.
    let cutter = FlatEndmill::new(6.0, 25.0);
    let lut = RadialProfileLUT::from_cutter(&cutter, LUT_SAMPLES);
    for y in 5..=15 {
        let y = f64::from(y);
        open.stamp_linear_segment(
            &lut,
            3.0,
            P3::new(-5.0, y, -4.0),
            P3::new(65.0, y, -4.0),
            StockCutDirection::FromTop,
        );
    }
    assert!(
        open.machined_under_disc(20.0, 10.0, 3.0)
            && open
                .max_conservative_top_z_in_disc(20.0, 10.0, 3.0)
                .is_some_and(|top| top <= 0.0),
        "control: the opening is a cut of a tool"
    );
    let block = TriDexelStock::from_stock(-10.0, 0.0, 70.0, 20.0, 0.0, ENTRY_TOP, CELL_MM);
    for (name, prior) in [("beside", &beside), ("opening", &open), ("block", &block)] {
        for offset in [0.0, 2.0] {
            let z = lowest_rapid_at(&second_level(offset, Some(prior)), 10.0 + offset);
            assert!(z >= 0.0, "{name}, offset {offset}: a rapid to Z{z}");
        }
    }
}
