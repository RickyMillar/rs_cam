//! G-MAXDEPTH (phase B1, 2026-12-08): a finish through thick stock takes
//! depth steps. The kernel is `finish::depth_steps`; the read-only layer
//! query is `TriDexelStock::standing_layer_mm`. The design is
//! `planning/multitool_2026-11-26/prep_design/index.html` sections 3 and 7.1.
//!
//! The claims:
//!
//! - S-QUERY ("one definition"): a pure vertical plunge of the simulation
//!   from clear above down to a point first removes material at the point Z
//!   plus the query reading, within one plunge sub-segment (0.02 mm). It
//!   holds for a flat end mill, a ball and the R1 tapered ball, on a flat
//!   stock, beside an untouched finished wall (both read 0, not the wall
//!   height) and into the wall.
//! - S-RULE ("the rule"): cut the extra cuts in plan order and then the
//!   finish, run by run, on a stock copy. Before each run and before the
//!   finish, the query at every point of what comes next (sampled at a
//!   quarter cell) is at most `d` plus the count tolerance
//!   (`level_epsilon_mm`). The finish alone, with no extra cuts, breaks
//!   this, so the test can fail.
//! - S-NEED ("only what is needed"): (a) a stock with `D <= d` everywhere
//!   gives an empty plan and a toolpath with no moves. (b) With one thick
//!   zone, every extra-cut point lies inside the zone grown by the cutter
//!   radius plus one sample spacing, and the fed length of the extra cuts is
//!   at most `2 x (zone width + 2 (r + spacing)) / line length` of the
//!   finish (two levels at most, each inside the grown zone on each line).
//! - S-AREA ("by area"): two thick zones far apart, each with two levels.
//!   The cut order is zone A level 2, A level 1, B level 2, B level 1.
//! - S-SAME ("the finish is not changed", kernel level): the kernel takes
//!   the finish by reference and leaves it unchanged; each lifted point has
//!   the XY of its finish point and `Z = finish Z + k x d`, exactly.
//!
//! The fixture: a block, top at Z 0, that a flat end mill of 4 mm clears to
//! Z -1.3 except in the thick zones (left at Z 0). The finish is a ball of
//! 3 mm on straight lines along X at Z -1.5. Outside a zone `D = 0.2 mm`;
//! inside a zone `D = 1.5 mm = 3 d` at `d = 0.5 mm`, which is two extra cuts
//! (the count tolerance keeps `3 d` from giving a third).
//!
//! `cargo test -p rs_cam_core -q --test a_finish_through_thick_stock_takes_depth_steps_g_maxdepth`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::finish::depth_steps::{
    DepthStepParams, DepthStepPlan, extra_cuts_toolpath, finish_point_at, level_epsilon_mm,
    plan_depth_steps, push_run,
};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::stock::simulation_cut::CutKinematics;
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill};
use rs_cam_core::toolpath::{MoveIntent, MoveType, Toolpath};

/// The max depth `d`, mm.
const D_MM: f64 = 0.5;
/// The stock cell of the rule fixtures, mm.
const CELL_MM: f64 = 0.1;
/// The safe plane, mm.
const SAFE_Z: f64 = 5.0;
/// The Z of the cleared stock outside the zones, mm.
const CLEARED_Z: f64 = -1.3;
/// The Z of the finish (the ball tip), mm.
const FINISH_Z: f64 = -1.5;
/// The finish ball diameter, mm.
const BALL_D: f64 = 3.0;
/// The finish stepover, mm.
const STEPOVER: f64 = 1.0;
/// The X of the finish line ends, mm (outside the 40 mm block).
const LINE_X: (f64, f64) = (-2.0, 42.0);

fn block(cell: f64) -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, -10.0),
        max: P3::new(40.0, 20.0, 0.0),
    };
    TriDexelStock::from_bounds(&bbox, cell)
}

fn lut(cutter: &dyn MillingCutter) -> RadialProfileLUT {
    rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES)
}

/// One straight pass at `z` from `a` to `b` (XY), with a rapid approach,
/// a plunge and a retract.
fn pass(tp: &mut Toolpath, a: (f64, f64), b: (f64, f64), z: f64, intent: MoveIntent) {
    tp.rapid_to_with_intent(P3::new(a.0, a.1, SAFE_Z), MoveIntent::Linking);
    tp.feed_to_with_intent(P3::new(a.0, a.1, z), 300.0, MoveIntent::EntryPlunge);
    tp.feed_to_with_intent(P3::new(b.0, b.1, z), 1000.0, intent);
    tp.rapid_to_with_intent(P3::new(b.0, b.1, SAFE_Z), MoveIntent::Retract);
}

/// The stock before the finish: the block cleared to `CLEARED_Z` by a flat
/// end mill of 4 mm, except in each zone `[x0, x1]` (all Y), which stays at
/// Z 0 behind a vertical wall.
fn prior_stock(zones: &[(f64, f64)]) -> TriDexelStock {
    let mut stock = block(CELL_MM);
    let flat = FlatEndmill::new(4.0, 20.0);
    let r = 2.0;
    let mut edges = vec![-3.0];
    for &(x0, x1) in zones {
        edges.push(x0);
        edges.push(x1);
    }
    edges.push(43.0);
    let mut tp = Toolpath::new();
    for gap in edges.chunks(2) {
        let (lo, hi) = (gap[0], gap[1]);
        // Tool centres from `lo + r` to `hi - r`: the walls stand at `lo`
        // and `hi`.
        let (c0, c1) = (lo + r, hi - r);
        if c1 < c0 {
            continue;
        }
        let mut y = -2.0;
        while y <= 22.0 {
            pass(
                &mut tp,
                (c0, y),
                (c1, y),
                CLEARED_Z,
                MoveIntent::ClearingCut,
            );
            y += 1.0;
        }
        // One pass along each wall makes the wall straight.
        pass(
            &mut tp,
            (c0, -3.0),
            (c0, 23.0),
            CLEARED_Z,
            MoveIntent::ClearingCut,
        );
        pass(
            &mut tp,
            (c1, -3.0),
            (c1, 23.0),
            CLEARED_Z,
            MoveIntent::ClearingCut,
        );
    }
    stock.simulate_toolpath(&tp, &flat, StockCutDirection::FromTop);
    stock
}

/// The finish: ball lines along X at `FINISH_Z`, Y from 2 to 18 at the
/// stepover. Each line is ONE `FinishingCut` move.
fn finish_path() -> Toolpath {
    let mut tp = Toolpath::new();
    let mut y = 2.0;
    while y <= 18.0 + 1e-9 {
        pass(
            &mut tp,
            (LINE_X.0, y),
            (LINE_X.1, y),
            FINISH_Z,
            MoveIntent::FinishingCut,
        );
        y += STEPOVER;
    }
    tp
}

fn params() -> DepthStepParams {
    DepthStepParams {
        max_depth_mm: D_MM,
        area_join_mm: BALL_D + STEPOVER,
        safe_z: SAFE_Z,
        feed_rate: 1000.0,
        plunge_rate: 300.0,
    }
}

fn plan_for(finish: &Toolpath, prior: &TriDexelStock) -> DepthStepPlan {
    let ball = BallEndmill::new(BALL_D, 20.0);
    plan_depth_steps(finish, prior, &ball, &params(), &|| false).expect("not cancelled")
}

/// Points along a fed move at a quarter cell or less, both ends included.
fn fine_points(a: P3, b: P3) -> Vec<P3> {
    let n = (((b - a).norm()) / (CELL_MM / 4.0)).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            P3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            )
        })
        .collect()
}

/// The fed cutting points of a toolpath (lines only in these fixtures).
fn fed_points(tp: &Toolpath) -> Vec<P3> {
    let mut out = Vec::new();
    let mut prev: Option<P3> = None;
    for mv in &tp.moves {
        if let (Some(a), MoveType::Linear { .. }) = (prev, mv.move_type)
            && matches!(
                mv.intent,
                MoveIntent::FinishingCut | MoveIntent::ClearingCut
            )
        {
            out.extend(fine_points(a, mv.target));
        }
        prev = Some(mv.target);
    }
    out
}

fn max_layer(stock: &TriDexelStock, lut: &RadialProfileLUT, points: &[P3]) -> f64 {
    points
        .iter()
        .map(|&p| stock.standing_layer_mm(p, lut))
        .fold(0.0, f64::max)
}

// ── S-QUERY ─────────────────────────────────────────────────────────────

/// The plunge sub-segment of the simulation, mm
/// (`sample_coalesce::MAX_SUBSEGMENT_Z_DROP_MM`, and the sample step here).
const PLUNGE_STEP_MM: f64 = 0.02;

/// The descent into material of a pure vertical plunge from `SAFE_Z` down
/// to `p`, on a copy: the top of the first plunge sub-segment that removes
/// material, less `p.z`; 0 when no sub-segment removes material.
fn plunge_descent(stock: &TriDexelStock, cutter: &dyn MillingCutter, p: P3) -> f64 {
    let mut copy = stock.clone();
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(p.x, p.y, SAFE_Z));
    tp.feed_to(p, 300.0);
    let never = || false;
    let samples = copy
        .simulate_toolpath_with_metrics_with_cancel(
            &tp,
            cutter,
            StockCutDirection::FromTop,
            ToolpathId::from_raw(0),
            18_000,
            2,
            5000.0,
            PLUNGE_STEP_MM,
            None,
            &[],
            &[],
            false,
            &never,
        )
        .expect("simulation completes");
    samples
        .iter()
        .filter(|s| s.cut_kinematics == CutKinematics::Plunge && s.removes_material())
        .map(|s| s.position[2] + 0.5 * s.plunge_descent_mm - p.z)
        .fold(0.0, f64::max)
}

/// The R1 tapered ball of the wanaka job (`wanaka_tapered_ball` in
/// `a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer.rs`).
fn tapered_ball() -> TaperedBallEndmill {
    TaperedBallEndmill::new(2.0, 5.7106, 6.0, 20.0).expect("a valid tapered ball")
}

/// A block of 0.05 mm cells with a pocket cut to Z -3 by a flat end mill
/// of 6 mm for X < 20: the wall stands at X 20, from Z -3 to Z 0.
fn pocket_stock() -> TriDexelStock {
    let mut stock = block(0.05);
    let flat = FlatEndmill::new(6.0, 20.0);
    let mut tp = Toolpath::new();
    let mut y = -5.0;
    while y <= 25.0 {
        pass(&mut tp, (-5.0, y), (17.0, y), -3.0, MoveIntent::ClearingCut);
        y += 2.0;
    }
    pass(
        &mut tp,
        (17.0, -5.0),
        (17.0, 25.0),
        -3.0,
        MoveIntent::ClearingCut,
    );
    stock.simulate_toolpath(&tp, &flat, StockCutDirection::FromTop);
    stock
}

#[test]
fn s_query_the_layer_is_the_descent_of_a_plunge() {
    let flat = FlatEndmill::new(6.0, 20.0);
    let ball = BallEndmill::new(BALL_D, 20.0);
    let taper = tapered_ball();
    let tools: [(&str, &dyn MillingCutter); 3] =
        [("flat 6", &flat), ("ball 3", &ball), ("tapered R1", &taper)];
    let fresh = block(0.05);
    let pocket = pocket_stock();
    let wall_x = 20.0;
    let wall_h = 3.0;
    let floor_z = -3.0;
    let cell = 0.05;
    let eps = level_epsilon_mm(&fresh);
    for (name, tool) in tools {
        let table = lut(tool);
        // 1. A flat stock: the layer is the depth under the top, 1.2 mm.
        let p = P3::new(20.0, 10.0, -1.2);
        let q = fresh.standing_layer_mm(p, &table);
        let s = plunge_descent(&fresh, tool, p);
        assert!(
            (q - 1.2).abs() <= eps,
            "{name}: flat stock reads {q} mm, not 1.2"
        );
        assert!(
            (-eps..=PLUNGE_STEP_MM + eps).contains(&(s - q)),
            "{name}: flat stock: plunge {s} mm against query {q} mm"
        );

        // 2. Beside the wall, on the finished floor, the cutter clear of the
        // wall. Flat and ball: the rim one cell from the wall face. The
        // tapered ball: its flank is at the wall height two cells inside
        // the wall face.
        let gap = if name == "tapered R1" {
            tool.width_at_height(wall_h) + 2.0 * cell
        } else {
            tool.radius() + cell
        };
        let p = P3::new(wall_x - gap, 10.0, floor_z);
        let q = pocket.standing_layer_mm(p, &table);
        let s = plunge_descent(&pocket, tool, p);
        assert!(
            q <= eps,
            "{name}: beside the wall the query reads {q} mm, not 0"
        );
        assert!(
            s <= eps,
            "{name}: beside the wall the plunge reads {s} mm, not 0"
        );

        // 3. Into the wall: the tip axis 0.5 mm from the wall face, so the
        // cutter stands in the wall. The two readings agree and are not 0.
        let p = P3::new(wall_x - 0.5, 10.0, floor_z);
        let q = pocket.standing_layer_mm(p, &table);
        let s = plunge_descent(&pocket, tool, p);
        assert!(q > 1.0, "{name}: into the wall the query reads only {q} mm");
        assert!(
            (-eps..=PLUNGE_STEP_MM + eps).contains(&(s - q)),
            "{name}: into the wall: plunge {s} mm against query {q} mm"
        );
    }
}

// ── S-RULE ──────────────────────────────────────────────────────────────

#[test]
fn s_rule_no_cut_meets_more_than_d_and_the_finish_alone_does() {
    let prior = prior_stock(&[(15.0, 25.0)]);
    let finish = finish_path();
    let plan = plan_for(&finish, &prior);
    let eps = level_epsilon_mm(&prior);
    let ball = BallEndmill::new(BALL_D, 20.0);
    let table = lut(&ball);
    assert!(plan.runs.len() >= 2, "the plan must have runs");

    // The control: the finish alone meets more than d.
    let finish_points = fed_points(&finish);
    let control = max_layer(&prior, &table, &finish_points);
    assert!(
        control > D_MM + 0.5,
        "the finish alone must meet more than d: it meets {control} mm"
    );

    // The rule: before each run and before the finish, at most d + eps.
    let mut stock = prior;
    let mut worst = 0.0_f64;
    for (i, run) in plan.runs.iter().enumerate() {
        let points: Vec<P3> = run
            .moves
            .iter()
            .flat_map(|m| fine_points(m.start, m.end))
            .collect();
        let layer = max_layer(&stock, &table, &points);
        worst = worst.max(layer);
        assert!(
            layer <= D_MM + eps,
            "run {i} (area {}, level {}) meets {layer} mm > d = {D_MM} mm",
            run.area,
            run.level
        );
        let mut tp = Toolpath::new();
        push_run(&mut tp, run, &params());
        stock.simulate_toolpath(&tp, &ball, StockCutDirection::FromTop);
    }
    let layer = max_layer(&stock, &table, &finish_points);
    worst = worst.max(layer);
    assert!(
        layer <= D_MM + eps,
        "the finish after the extra cuts meets {layer} mm > d = {D_MM} mm"
    );
    assert!(
        worst > D_MM - 0.05,
        "the rule must be tight somewhere: {worst} mm"
    );
    assert_eq!(plan.report.highest_level, 2, "D = 3 d gives two extra cuts");
}

// ── S-NEED ──────────────────────────────────────────────────────────────

#[test]
fn s_need_a_thin_stock_gives_no_extra_cut() {
    let prior = prior_stock(&[]);
    let finish = finish_path();
    let plan = plan_for(&finish, &prior);
    assert!(
        plan.runs.is_empty(),
        "thin stock gave {} runs",
        plan.runs.len()
    );
    assert_eq!(plan.report.flagged_points, 0);
    assert!(
        plan.report.sampled_points > 0,
        "the kernel must read the finish"
    );
    assert!(
        (plan.report.thickest_mm - (CLEARED_Z - FINISH_Z)).abs() < 1e-4,
        "the thickest layer reads {} mm, not 0.2",
        plan.report.thickest_mm
    );
    assert!(extra_cuts_toolpath(&plan, &params()).moves.is_empty());
}

#[test]
fn s_need_one_zone_gives_extra_cuts_only_near_the_zone() {
    let zone = (15.0, 25.0);
    let prior = prior_stock(&[zone]);
    let finish = finish_path();
    let plan = plan_for(&finish, &prior);
    let grow = BALL_D / 2.0 + plan.report.sample_spacing_mm;
    for run in &plan.runs {
        for m in &run.moves {
            for p in [m.start, m.end] {
                assert!(
                    (zone.0 - grow - 1e-9..=zone.1 + grow + 1e-9).contains(&p.x),
                    "an extra-cut point at X {} lies outside the grown zone",
                    p.x
                );
            }
        }
    }
    let lines = 17.0;
    let line_len = LINE_X.1 - LINE_X.0;
    let finish_len = lines * line_len;
    let fraction = plan.report.fed_length_mm / finish_len;
    let upper = 2.0 * ((zone.1 - zone.0) + 2.0 * grow) / line_len;
    // Level 2 covers at least the zone itself on every line.
    let lower = 2.0 * (zone.1 - zone.0) / line_len;
    assert!(
        (lower..=upper).contains(&fraction),
        "the extra cuts are {fraction:.3} of the finish, not in [{lower:.3}, {upper:.3}]"
    );
    assert_eq!(plan.report.areas, 1);
}

// ── S-AREA ──────────────────────────────────────────────────────────────

#[test]
fn s_area_cuts_area_by_area_top_level_first() {
    let prior = prior_stock(&[(8.0, 14.0), (26.0, 32.0)]);
    let finish = finish_path();
    let plan = plan_for(&finish, &prior);
    assert_eq!(plan.report.areas, 2, "two zones far apart are two areas");
    let mut order: Vec<(char, u32)> = Vec::new();
    for run in &plan.runs {
        let x = run.moves[0].start.x;
        let zone = if x < 20.0 { 'A' } else { 'B' };
        let expected_area = if zone == 'A' { 0 } else { 1 };
        assert_eq!(
            run.area, expected_area,
            "a run at X {x} is in area {}",
            run.area
        );
        if order.last() != Some(&(zone, run.level)) {
            order.push((zone, run.level));
        }
    }
    assert_eq!(order, vec![('A', 2), ('A', 1), ('B', 2), ('B', 1)]);
}

// ── S-SAME ──────────────────────────────────────────────────────────────

#[test]
fn s_same_the_lifted_points_are_the_finish_points_lifted() {
    let prior = prior_stock(&[(15.0, 25.0)]);
    let finish = finish_path();
    let before = format!("{:?}", finish.moves);
    let plan = plan_for(&finish, &prior);
    assert_eq!(format!("{:?}", finish.moves), before, "the finish changed");
    assert!(!plan.runs.is_empty());
    for run in &plan.runs {
        assert_eq!(run.lift_mm, f64::from(run.level) * D_MM);
        for m in &run.moves {
            let source = &finish.moves[m.finish_move];
            assert_eq!(m.intent, source.intent);
            assert!(matches!(source.intent, MoveIntent::FinishingCut));
            assert!(0.0 <= m.t_start && m.t_start < m.t_end && m.t_end <= 1.0);
            for (t, lifted) in [(m.t_at_start(), m.start), (m.t_at_end(), m.end)] {
                let p = finish_point_at(&finish, m.finish_move, t).expect("on the finish");
                assert_eq!(lifted.x, p.x);
                assert_eq!(lifted.y, p.y);
                assert_eq!(lifted.z, p.z + f64::from(run.level) * D_MM);
            }
        }
        // The moves of a run are continuous.
        for pair in run.moves.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
    }
}
