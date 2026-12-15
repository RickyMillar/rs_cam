//! G-KEEPOUT: the machining boundary loses each obstacle keep-out AFTER its
//! offsets, by a true polygon difference.
//!
//! The defect (`planning/ui_flow_review_2026-12-11/stage1ab_report.md`,
//! item 1b): `subtract_keepouts` added each keep-out to the boundary as a
//! raw hole, and the user offset and the containment offset ran after it.
//!
//! - Case 1: a keep-out that crosses the outline gave an invalid polygon.
//!   An offset of it collapsed, and the op refused with "no area of the
//!   boundary is left". With no offset, the ray cast read the part of the
//!   keep-out outside the outline as inside.
//! - Case 2: a keep-out inside the outline. An outward user offset (the 3D
//!   default is one tool diameter) shrank the hole, and `Outside`
//!   containment shrank it by the tool radius. The tool cut into the
//!   keep-out, and nothing told the operator.
//!
//! The rule now (`geometry::boundary::machinable_area`): the boundary with
//! its user offset and its containment offset, less each keep-out grown by
//! the tool term of the containment (`Inside`: the tool radius; `Center`
//! and `Outside`: zero).
//!
//! The tests:
//!
//! - (a) case 2 at the clip, for an inward, a zero and an outward user
//!   offset and each containment: no cut point is inside the keep-out
//!   grown by the tool term.
//! - (b) case 2 end to end on the emitted motion of a generated op.
//! - (c) case 1: a crossing keep-out cuts a notch, and a keep-out across
//!   the whole boundary keeps both parts.
//! - (d) a keep-out over the whole boundary refuses, and the text names
//!   the obstacle.
//!
//! (e), a job with no obstacle keeps its boundary point for point, is the
//! lib test `machinable_area_with_no_keep_out_is_the_containment_offset_g_keepout`
//! (`geometry::boundary`).
//!
//! The tolerance is `FlattenPolicy::UNTOLERANCED_MM`: no point of an offset
//! result lies more than this inside an arc join (`polygon.rs`).

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::session::{mesh_model, single_op_session_with, stock_under};
use common::tools::ball_tool_config;

use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::config::{BoundaryConfig, BoundaryContainment, BoundarySource};
use rs_cam_core::compute::operation_configs::DropCutterConfig;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::geometry::boundary::Reentering;
use rs_cam_core::ids::ObstacleId;
use rs_cam_core::polygon::{FlattenPolicy, Polygon2};
use rs_cam_core::session::{AddObstacleArgs, Command, Obstacle, ObstacleGeometry, ProjectSession};
use rs_cam_core::toolpath::{MoveType, Toolpath};
use rs_cam_core::trace::semantic_trace::ToolpathSemanticRecorder;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;
use rs_cam_core::trace::transform_provenance::ReconcileSet;

/// The tolerance of an offset result (`polygon.rs`).
const TOL: f64 = FlattenPolicy::UNTOLERANCED_MM;

/// The tool diameter of every test (mm).
const TOOL_D: f64 = 6.0;
const TOOL_R: f64 = TOOL_D / 2.0;

/// The half width of the stock square of the clip tests (mm).
const STOCK_HALF: f64 = 32.0;
/// The cut Z of the synthetic raster and the safe Z of the clip.
const CUT_Z: f64 = -1.0;
const SAFE_Z: f64 = 20.0;

/// The model and stock of the end-to-end tests: a flat surface at Z -1 over
/// `[-HALF, HALF]²`, in stock `DEPTH` deep under Z 0.
const HALF: f64 = 30.0;
const DEPTH: f64 = 6.0;
const CLEARANCE: f64 = 1.0;

/// An axis-aligned rectangle.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Rect {
    const fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self { x0, y0, x1, y1 }
    }

    fn polygon(self) -> Polygon2 {
        Polygon2::rectangle(self.x0, self.y0, self.x1, self.y1)
    }

    /// The signed distance from `p` to the rectangle: negative inside.
    fn signed_distance(self, p: (f64, f64)) -> f64 {
        let dx = (self.x0 - p.0).max(p.0 - self.x1);
        let dy = (self.y0 - p.1).max(p.1 - self.y1);
        if dx <= 0.0 && dy <= 0.0 {
            dx.max(dy)
        } else {
            dx.max(0.0).hypot(dy.max(0.0))
        }
    }

    /// The smallest signed distance over the segment `a`-`b`. The signed
    /// distance to a convex set is convex, so a ternary search finds it.
    fn min_signed_distance(self, a: (f64, f64), b: (f64, f64)) -> f64 {
        let at = |t: f64| self.signed_distance((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)));
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for _ in 0..200 {
            let m1 = lo + (hi - lo) / 3.0;
            let m2 = hi - (hi - lo) / 3.0;
            if at(m1) <= at(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        at(0.0).min(at(1.0)).min(at(0.5 * (lo + hi)))
    }

    /// The largest signed distance over the segment: at an end (convex).
    fn max_signed_distance(self, a: (f64, f64), b: (f64, f64)) -> f64 {
        self.signed_distance(a).max(self.signed_distance(b))
    }
}

/// The XY segment of each fed move that ends below `ceiling`. A plunge is a
/// segment of zero length at its target.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn cut_segments(tp: &Toolpath, ceiling: f64) -> Vec<((f64, f64), (f64, f64))> {
    tp.moves
        .windows(2)
        .filter_map(|w| match w[1].move_type {
            MoveType::Rapid => None,
            MoveType::Linear { .. } => (w[1].target.z < ceiling).then_some((
                (w[0].target.x, w[0].target.y),
                (w[1].target.x, w[1].target.y),
            )),
            other => panic!("the fixture emits only straight moves: {other:?}"),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The clip, with a synthetic raster
// ---------------------------------------------------------------------------

/// A raster of rows along X over `[-40, 40]²` at `CUT_Z`, 0.25 mm apart.
fn raster() -> AnnotatedToolpath {
    let mut tp = Toolpath::new();
    let mut y = -40.0;
    while y <= 40.0 + 1e-9 {
        tp.rapid_to(P3::new(-40.0, y, SAFE_Z));
        tp.feed_to(P3::new(-40.0, y, CUT_Z), 300.0);
        tp.feed_to(P3::new(40.0, y, CUT_Z), 1000.0);
        tp.rapid_to(P3::new(40.0, y, SAFE_Z));
        y += 0.25;
    }
    AnnotatedToolpath::new(tp)
}

/// The raster clipped by the session's boundary clip to the stock square
/// with `keep_outs` (the grown footprints).
fn clip(
    containment: BoundaryContainment,
    offset: f64,
    keep_outs: &[Polygon2],
) -> Result<Toolpath, String> {
    let boundary = BoundaryConfig {
        enabled: true,
        source: BoundarySource::Stock,
        containment,
        offset,
    };
    let stock_bbox = BoundingBox3::from_points([
        P3::new(-STOCK_HALF, -STOCK_HALF, -5.0),
        P3::new(STOCK_HALF, STOCK_HALF, 0.0),
    ]);
    let recorder = ToolpathSemanticRecorder::new("g-keepout", "Pocket");
    let semantic_ctx = recorder.root_context();
    ProjectSession::apply_boundary_clip(
        Reentering::none_for_tests(raster()),
        &boundary,
        &stock_bbox,
        None,
        keep_outs,
        TOOL_D,
        SAFE_Z,
        None,
        &semantic_ctx,
        &mut ReconcileSet::new(Some(&recorder), None),
    )
    .map(|r| r.plunges_with_no_operation_for_tests().toolpath)
    .map_err(|e| e.to_string())
}

/// The tool term of each containment: how far the tool centre keeps out of
/// a keep-out (the containment rule of the boundary: `Inside` keeps the
/// whole tool in, so the centre keeps one radius out).
fn tool_term(containment: BoundaryContainment) -> f64 {
    match containment {
        BoundaryContainment::Inside => TOOL_R,
        BoundaryContainment::Center | BoundaryContainment::Outside => 0.0,
    }
}

const CONTAINMENTS: [BoundaryContainment; 3] = [
    BoundaryContainment::Center,
    BoundaryContainment::Inside,
    BoundaryContainment::Outside,
];

/// (a) case 2 at the clip: a keep-out inside the boundary, for an inward,
/// a zero and an outward user offset and each containment. No cut point is
/// inside the keep-out grown by the tool term. Before the fix the outward
/// offset shrank the hole by 4 mm, and `Outside` shrank it by the radius.
#[test]
fn a_keep_out_inside_the_boundary_keeps_its_size_for_every_offset_g_keepout() {
    let keep_out = Rect::new(-5.0, -5.0, 5.0, 5.0);
    let mut failures = Vec::new();
    for containment in CONTAINMENTS {
        for offset in [-4.0, 0.0, 4.0] {
            let tp = match clip(containment, offset, &[keep_out.polygon()]) {
                Ok(tp) => tp,
                Err(e) => {
                    failures.push(format!("{containment:?} {offset:+}: refused: {e}"));
                    continue;
                }
            };
            let term = tool_term(containment);
            let segments = cut_segments(&tp, CUT_Z + 1e-6);
            assert!(!segments.is_empty(), "{containment:?} {offset:+}: no cut");
            let worst = segments
                .iter()
                .map(|&(a, b)| keep_out.min_signed_distance(a, b))
                .fold(f64::INFINITY, f64::min);
            if worst < term - TOL {
                failures.push(format!(
                    "{containment:?} {offset:+}: a cut point is {:.3} mm inside the keep-out \
                     grown by {term:.3} mm",
                    term - worst
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "G-KEEPOUT case 2:\n{}",
        failures.join("\n")
    );
}

/// (c) case 1 at the clip: a keep-out that crosses the boundary edge cuts
/// a notch. The op does not refuse, it cuts on both sides of the notch, no
/// cut point is in the keep-out, and no cut point is outside the boundary.
#[test]
fn a_keep_out_across_the_boundary_edge_cuts_a_notch_g_keepout() {
    let keep_out = Rect::new(25.0, -5.0, 45.0, 5.0);
    let outline = Rect::new(-STOCK_HALF, -STOCK_HALF, STOCK_HALF, STOCK_HALF);
    let mut failures = Vec::new();
    for offset in [0.0, 4.0] {
        let tp = match clip(BoundaryContainment::Center, offset, &[keep_out.polygon()]) {
            Ok(tp) => tp,
            Err(e) => {
                failures.push(format!("Center {offset:+}: refused: {e}"));
                continue;
            }
        };
        let segments = cut_segments(&tp, CUT_Z + 1e-6);
        let worst_in = segments
            .iter()
            .map(|&(a, b)| keep_out.min_signed_distance(a, b))
            .fold(f64::INFINITY, f64::min);
        if worst_in < -TOL {
            failures.push(format!(
                "Center {offset:+}: a cut point is {:.3} mm inside the keep-out",
                -worst_in
            ));
        }
        let worst_out = segments
            .iter()
            .map(|&(a, b)| outline.max_signed_distance(a, b))
            .fold(f64::NEG_INFINITY, f64::max);
        if worst_out > offset + TOL {
            failures.push(format!(
                "Center {offset:+}: a cut point is {worst_out:.3} mm outside the stock"
            ));
        }
        let beside = |sign: f64| {
            segments
                .iter()
                .any(|&(a, b)| a.0.max(b.0) > 26.0 && sign * a.1 > 6.0 && sign * b.1 > 6.0)
        };
        if !beside(1.0) || !beside(-1.0) {
            failures.push(format!(
                "Center {offset:+}: no cut on one side of the notch (above: {}, below: {})",
                beside(1.0),
                beside(-1.0)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "G-KEEPOUT case 1:\n{}",
        failures.join("\n")
    );
}

/// (c) a keep-out across the whole boundary splits it in two. Each part
/// keeps its cut; no cut point is in the keep-out or outside the boundary.
#[test]
fn a_keep_out_that_splits_the_boundary_keeps_every_part_g_keepout() {
    let keep_out = Rect::new(-5.0, -45.0, 5.0, 45.0);
    let outline = Rect::new(-STOCK_HALF, -STOCK_HALF, STOCK_HALF, STOCK_HALF);
    let mut failures = Vec::new();
    for offset in [0.0, 4.0] {
        let tp = match clip(BoundaryContainment::Center, offset, &[keep_out.polygon()]) {
            Ok(tp) => tp,
            Err(e) => {
                failures.push(format!("Center {offset:+}: refused: {e}"));
                continue;
            }
        };
        let segments = cut_segments(&tp, CUT_Z + 1e-6);
        let worst_in = segments
            .iter()
            .map(|&(a, b)| keep_out.min_signed_distance(a, b))
            .fold(f64::INFINITY, f64::min);
        if worst_in < -TOL {
            failures.push(format!(
                "Center {offset:+}: a cut point is {:.3} mm inside the keep-out",
                -worst_in
            ));
        }
        let worst_out = segments
            .iter()
            .map(|&(a, b)| outline.max_signed_distance(a, b))
            .fold(f64::NEG_INFINITY, f64::max);
        if worst_out > offset + TOL {
            failures.push(format!(
                "Center {offset:+}: a cut point is {worst_out:.3} mm outside the stock"
            ));
        }
        // A cut that reaches past the keep-out on a side. The keep-out
        // check above keeps each cut out of [-5, 5].
        let left = segments.iter().any(|&(a, b)| a.0.min(b.0) < -6.0);
        let right = segments.iter().any(|&(a, b)| a.0.max(b.0) > 6.0);
        if !left || !right {
            failures.push(format!(
                "Center {offset:+}: a part lost its cut (left: {left}, right: {right})"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "G-KEEPOUT split:\n{}",
        failures.join("\n")
    );
}

// ---------------------------------------------------------------------------
// End to end: a generated 3D Finish on a flat surface
// ---------------------------------------------------------------------------

fn finish_session(boundary: BoundaryConfig) -> ProjectSession {
    single_op_session_with(
        stock_under(HALF, DEPTH),
        ball_tool_config(TOOL_D),
        mesh_model(height_field(HALF, 1.0, |_, _| -1.0), "Flat"),
        "3D Finish",
        OperationConfig::DropCutter(DropCutterConfig {
            stepover: Some(1.0),
            ..DropCutterConfig::default()
        }),
        |cfg| cfg.boundary = boundary,
    )
}

fn add_obstacle(session: &mut ProjectSession, name: &str, min: [f64; 3], max: [f64; 3]) {
    let _ = session
        .apply(Command::AddObstacle(AddObstacleArgs {
            setup_index: 0,
            obstacle: Box::new(Obstacle {
                id: ObstacleId::from_raw(0),
                name: name.to_owned(),
                enabled: true,
                clearance: CLEARANCE,
                geometry: ObstacleGeometry::Box { min, max },
            }),
        }))
        .expect("a valid obstacle");
}

fn generate(session: &mut ProjectSession) -> Result<Toolpath, String> {
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .map(|r| r.toolpath().clone())
        .map_err(|e| e.to_string())
}

/// The smallest signed distance from a cut point of `tp` (below the stock
/// top, Z 0) to `raw`, the obstacle box before its clearance.
fn closest_cut(tp: &Toolpath, raw: Rect) -> f64 {
    let segments = cut_segments(tp, -1e-6);
    assert!(!segments.is_empty(), "the op cuts");
    segments
        .iter()
        .map(|&(a, b)| raw.min_signed_distance(a, b))
        .fold(f64::INFINITY, f64::min)
}

/// (b) case 2 on emitted motion, with the 3D default boundary (the model
/// silhouette, `Center`, one tool diameter outward). The obstacle lies
/// under the stock, so its grown top is below every cut: the obstacle step
/// (K1) and the territory pre-clip do not act, and only the boundary
/// keep-out keeps the tool centre out. Before the fix the 6 mm outward
/// offset shrank the 12 mm keep-out to nothing.
#[test]
fn the_default_3d_boundary_keeps_the_tool_centre_out_of_a_keep_out_g_keepout() {
    let raw = Rect::new(-5.0, -5.0, 5.0, 5.0);
    let mut session = finish_session(BoundaryConfig::for_3d_op(TOOL_D));
    add_obstacle(
        &mut session,
        "Screw",
        [-5.0, -5.0, -20.0],
        [5.0, 5.0, -10.0],
    );
    let tp = generate(&mut session).expect("the op generates");
    let closest = closest_cut(&tp, raw);
    assert!(
        closest >= CLEARANCE - TOL,
        "G-KEEPOUT: a tool centre is {:.3} mm inside the keep-out (the obstacle grown by \
         its {CLEARANCE} mm clearance)",
        CLEARANCE - closest
    );
}

/// (b) case 2 on emitted motion with `Inside` containment and a 4 mm
/// outward user offset: the whole tool keeps out of the keep-out. Before
/// the fix the hole shrank by 4 mm and grew by the 3 mm radius.
#[test]
fn inside_containment_keeps_the_whole_tool_out_of_a_keep_out_g_keepout() {
    let raw = Rect::new(-5.0, -5.0, 5.0, 5.0);
    let mut session = finish_session(BoundaryConfig {
        enabled: true,
        source: BoundarySource::Stock,
        containment: BoundaryContainment::Inside,
        offset: 4.0,
    });
    add_obstacle(
        &mut session,
        "Screw",
        [-5.0, -5.0, -20.0],
        [5.0, 5.0, -10.0],
    );
    let tp = generate(&mut session).expect("the op generates");
    let closest = closest_cut(&tp, raw);
    assert!(
        closest >= CLEARANCE + TOOL_R - TOL,
        "G-KEEPOUT: the tool is {:.3} mm inside the keep-out (the obstacle grown by its \
         {CLEARANCE} mm clearance)",
        CLEARANCE + TOOL_R - closest
    );
}

/// (b) a tall clamp inside the 3D default boundary. The obstacle step (K1)
/// keeps the whole cutter out of it on its own, so this case does not
/// depend on the boundary keep-out. It pins that the fix keeps it so.
#[test]
fn a_tall_clamp_inside_the_default_3d_boundary_keeps_the_tool_out_g_keepout() {
    let raw = Rect::new(-5.0, -5.0, 5.0, 5.0);
    let mut session = finish_session(BoundaryConfig::for_3d_op(TOOL_D));
    add_obstacle(
        &mut session,
        "Clamp",
        [-5.0, -5.0, -DEPTH],
        [5.0, 5.0, 20.0],
    );
    let tp = generate(&mut session).expect("the op generates");
    let closest = closest_cut(&tp, raw);
    assert!(
        closest >= CLEARANCE + TOOL_R - TOL,
        "the tool is {:.3} mm inside the clamp grown by its clearance",
        CLEARANCE + TOOL_R - closest
    );
}

/// (c) case 1 on emitted motion: a clamp across the edge of the 3D default
/// boundary. The op generates (it refused before the fix), it cuts on both
/// sides of the notch, and no tool centre is in the keep-out.
#[test]
fn a_clamp_across_the_boundary_edge_cuts_a_notch_and_does_not_refuse_g_keepout() {
    let raw = Rect::new(25.0, -5.0, 45.0, 5.0);
    let mut session = finish_session(BoundaryConfig::for_3d_op(TOOL_D));
    add_obstacle(
        &mut session,
        "Clamp",
        [25.0, -5.0, -DEPTH],
        [45.0, 5.0, 20.0],
    );
    let tp = generate(&mut session).expect("G-KEEPOUT case 1: the op generates");
    let closest = closest_cut(&tp, raw);
    assert!(
        closest >= CLEARANCE - TOL,
        "a tool centre is {:.3} mm inside the keep-out",
        CLEARANCE - closest
    );
    let segments = cut_segments(&tp, -1e-6);
    let beside = |sign: f64| {
        segments
            .iter()
            .any(|&(a, b)| a.0.max(b.0) > 26.0 && sign * a.1 > 10.0 && sign * b.1 > 10.0)
    };
    assert!(
        beside(1.0) && beside(-1.0),
        "the op cuts on both sides of the notch (above: {}, below: {})",
        beside(1.0),
        beside(-1.0)
    );
}

/// (d) a keep-out over the whole boundary leaves no area. The op refuses,
/// and the text names the obstacle.
#[test]
fn a_keep_out_over_the_whole_boundary_refuses_and_names_the_obstacle_g_keepout() {
    let mut session = finish_session(BoundaryConfig::for_3d_op(TOOL_D));
    add_obstacle(
        &mut session,
        "Fixture plate",
        [-60.0, -60.0, -DEPTH],
        [60.0, 60.0, 5.0],
    );
    let err = generate(&mut session).expect_err("no area is left: the op refuses");
    assert!(
        err.contains("'Fixture plate'"),
        "G-KEEPOUT: the refusal names the obstacle: {err}"
    );
}

// ---------------------------------------------------------------------------
// Evidence: the stage1ab fixture
// ---------------------------------------------------------------------------

/// The XY points of each fed move of `tp`, arcs sampled at 64 points.
fn fed_points(tp: &Toolpath) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for w in tp.moves.windows(2) {
        let (a, b) = (w[0].target, w[1].target);
        let arc = match w[1].move_type {
            MoveType::Rapid => continue,
            MoveType::Linear { .. } => None,
            MoveType::ArcCW { i, j, .. } => Some((i, j, -1.0)),
            MoveType::ArcCCW { i, j, .. } => Some((i, j, 1.0)),
        };
        match arc {
            None => {
                for k in 0..=64 {
                    let t = f64::from(k) / 64.0;
                    out.push((a.x + t * (b.x - a.x), a.y + t * (b.y - a.y)));
                }
            }
            Some((i, j, dir)) => {
                let (cx, cy) = (a.x + i, a.y + j);
                let r = i.hypot(j);
                let a0 = (a.y - cy).atan2(a.x - cx);
                let a1 = (b.y - cy).atan2(b.x - cx);
                let mut sweep = a1 - a0;
                if dir > 0.0 && sweep <= 0.0 {
                    sweep += std::f64::consts::TAU;
                }
                if dir < 0.0 && sweep >= 0.0 {
                    sweep -= std::f64::consts::TAU;
                }
                for k in 0..=64 {
                    let t = a0 + sweep * f64::from(k) / 64.0;
                    out.push((cx + r * t.cos(), cy + r * t.sin()));
                }
            }
        }
    }
    out
}

/// The area of `set` by a grid count of 0.05 mm cells over `[lo, hi]²`, the
/// count of `stage1ab_report.md`.
fn grid_area(set: &[Polygon2], lo: f64, hi: f64) -> f64 {
    const CELL: f64 = 0.05;
    let set = rs_cam_core::geometry::region_set::RegionSet::from_slice(set);
    let n = ((hi - lo) / CELL).round() as i64;
    let mut count = 0_u64;
    for iy in 0..n {
        for ix in 0..n {
            let p = rs_cam_core::geo::P2::new(
                lo + (ix as f64 + 0.5) * CELL,
                lo + (iy as f64 + 0.5) * CELL,
            );
            if set.contains(&p) {
                count += 1;
            }
        }
    }
    count as f64 * CELL * CELL
}

/// Evidence for `stage1ab_report.md` item 1b on its own fixture: toolpath 0
/// of `dome_job_obstacle.toml` (3D Adaptive, Model Silhouette, `Center`,
/// +6 mm, a 6 mm tool, "Obstacle 1" across the outline edge). It
/// generates, no fed move enters the keep-out, and it prints the areas.
#[test]
#[ignore = "evidence: reads the stage1ab fixture under ~/.cache/rs_cam_simperf/obst"]
#[expect(clippy::print_stderr, reason = "evidence: the areas go to stderr")]
fn the_stage1ab_fixture_generates_and_keeps_out_of_the_keep_out_g_keepout() {
    use rs_cam_core::geometry::boundary::{
        ToolContainment, UserOffsetOutcome, apply_user_boundary_offset, machinable_area,
        silhouette_machining_outline,
    };
    let home = std::env::var("HOME").expect("HOME");
    let path =
        std::path::Path::new(&home).join(".cache/rs_cam_simperf/obst/dome_job_obstacle.toml");
    let mut session = ProjectSession::load(&path).expect("the fixture loads");

    let mesh = session.models()[0].mesh.clone().expect("a mesh model");
    let outline =
        silhouette_machining_outline(&rs_cam_core::maps::geom_cache::cached_silhouette(&mesh))
            .expect("a silhouette");
    let obstacles = rs_cam_core::compute::obstacle::ObstacleSet::resolve(
        &session.list_setups()[0].obstacles,
        session.models(),
    )
    .expect("the obstacles resolve");
    let footprints = obstacles.footprints();
    let grown = match apply_user_boundary_offset(&outline, 6.0) {
        UserOffsetOutcome::Resolved(p) => p,
        failed @ (UserOffsetOutcome::Collapsed | UserOffsetOutcome::Failed(_)) => {
            panic!("the user offset: {failed:?}")
        }
    };
    let (area, failure) = machinable_area(
        std::slice::from_ref(&grown),
        ToolContainment::Center,
        TOOL_R,
        &footprints,
    );
    assert!(failure.is_none());
    let (lo, hi) = (-15.0, 55.0);
    eprintln!(
        "G-KEEPOUT fixture: outline {:.2} (grid {:.1}); footprint {:.2}; grown outline grid {:.1}; \
         machinable area: {} piece(s), {} hole(s), polygon area {:.2}, grid {:.1}",
        outline.area().abs(),
        grid_area(std::slice::from_ref(&outline), lo, hi),
        footprints.iter().map(|f| f.area().abs()).sum::<f64>(),
        grid_area(std::slice::from_ref(&grown), lo, hi),
        area.len(),
        area.iter().map(|p| p.holes.len()).sum::<usize>(),
        area.iter().map(|p| p.area().abs()).sum::<f64>(),
        grid_area(&area, lo, hi),
    );

    let tp = generate(&mut session).expect("G-KEEPOUT: toolpath 0 generates");
    let raw = Rect::new(0.0, 0.0, 30.0, 15.0);
    let points = fed_points(&tp);
    assert!(!points.is_empty(), "the op cuts");
    let closest = points
        .iter()
        .map(|&p| raw.signed_distance(p))
        .fold(f64::INFINITY, f64::min);
    eprintln!(
        "G-KEEPOUT fixture: {} moves, {} fed sample points; closest fed point to the raw \
         box {closest:.3} mm (keep-out: clearance 3.000 mm)",
        tp.moves.len(),
        points.len()
    );
    assert!(
        closest >= 3.0 - TOL,
        "a fed move is {:.3} mm inside the keep-out",
        3.0 - closest
    );
}
