//! G-DROPFEED (cut safety review 2026-12-23, row 25, `design_23_25.md` 2.2 and
//! 4.2, `brief_25b.md`): in a 3D Rough, a cut that goes down into wood holds
//! the plunge rate. The planner stamp reads the wood under each move of the
//! polyline that ships (`adaptive3d::clearing::stamp_emitted_segment`); the
//! emitter writes the feed (`adaptive3d::path::emit_cut_moves`).
//!
//! The fixture is the shelf of `a_geodesic_arc_end_reads_the_stock_p22f2` with
//! an 18 mm tool: a 7.5 mm terrace over the level, one level of 18 mm. The
//! path goes over the terrace edge, so it goes down steep steps into standing
//! wood. The pass load there is lawful; the Z rate is not. Each claim holds for
//! Geodesic Adaptive and for Contour Parallel.
//!
//! The test replays the shipped moves on a column stock of its own, with a
//! cell of a fifth of the planner cell. It reads the wood of each fed move
//! from that stock, not from the planner stock.
//!
//! Claim 1: no cut move that meets wood over [`WOOD_MM`] has a Z rate over the
//! plunge rate. The cut moves are the slice, the perimeter sweep, the rings and
//! the waterline cleanup. An entry has its own resolved feed. A keep-down link
//! has no rule; the test prints the count.
//!
//! Claim 2: a `DescentRate3d` cap lies only on a cut that meets wood, or that
//! goes down beside wood. The planner reads the conservative column top, which
//! can be high for a cell that the tool only grazes. The limit of that error
//! comes from the planner cell ([`beside_mm`]).

#![expect(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "test code: an expect is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::session::{mesh_model, single_op_session_with, stock_over};
use common::tools::endmill_tool_config;
use common::wide_samples::planner_cell;

use rs_cam_core::adaptive3d::FeedCapSource;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy,
};
use rs_cam_core::geo::P3;
use rs_cam_core::limits::{CapTable, MoveCap};
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::ProjectSession;
use rs_cam_core::toolpath::{MoveIntent, MoveType};

/// The tool diameter (mm), and the scale of each length of the D65 fixture.
const D: f64 = 18.0;
const K: f64 = D / 6.0;

// The shelf of `a_geodesic_arc_end_reads_the_stock_p22f2`.
const STEPOVER: f64 = 2.0;
const TOLERANCE: f64 = 0.1;
const TOP_Z: f64 = 10.0;
const FLOOR_Z: f64 = 4.0;
const MESH_HALF: f64 = 40.0;
const MESH_STEP: f64 = 0.5;
const POCKET_HALF_X: f64 = 34.0;
const POCKET_HALF_Y: f64 = 24.0;
const ISLAND_RADIUS: f64 = 5.0;
const SHELF_Z: f64 = 6.5;
const SHELF_X: (f64, f64) = (12.0, 30.0);
const SHELF_HALF_Y: f64 = 12.0;

/// A column that stands this far (mm) over the tool tip is wood that the move
/// meets (`design_23_25.md` 4.2).
const WOOD_MM: f64 = 0.5;

/// The arithmetic noise of a rate that the planner computes from the same two
/// points.
const RATE_NOISE: f64 = 1.0 + 1e-6;

fn shelf() -> TriangleMesh {
    height_field(K * MESH_HALF, K * MESH_STEP, |x, y| {
        if x.hypot(y) <= K * ISLAND_RADIUS {
            K * TOP_Z
        } else if (K * SHELF_X.0..=K * SHELF_X.1).contains(&x) && y.abs() <= K * SHELF_HALF_Y {
            K * SHELF_Z
        } else if x.abs() <= K * POCKET_HALF_X && y.abs() <= K * POCKET_HALF_Y {
            K * FLOOR_Z
        } else {
            K * TOP_Z
        }
    })
}

/// The strategies that the rule serves.
const STRATEGIES: [ClearingStrategy; 2] = [
    ClearingStrategy::GeodesicAdaptive,
    ClearingStrategy::ContourParallel,
];

/// How far past the disc (mm) the planner can read wood that the disc does not
/// touch. `TriDexelStock::max_clearance_tip_z_for_profile` visits each cell
/// whose centre is within half a cell of the disc, and the top of a cell
/// stands for its whole square, half a diagonal to each side.
fn beside_mm(cell: f64) -> f64 {
    cell * (0.5 + std::f64::consts::FRAC_1_SQRT_2)
}

fn session(clearing_strategy: ClearingStrategy) -> ProjectSession {
    let op = OperationConfig::Adaptive3d(Adaptive3dConfig {
        stepover: Some(K * STEPOVER),
        depth_per_pass: Some(K * (TOP_Z - FLOOR_Z)),
        tolerance: K * TOLERANCE,
        clearing_strategy,
        entry_style: Adaptive3dEntryStyle::Ramp,
        ..Adaptive3dConfig::default()
    });
    single_op_session_with(
        stock_over(K * MESH_HALF, K * TOP_Z),
        endmill_tool_config(D),
        mesh_model(shelf(), "scaled shelf"),
        "scaled shelf rough",
        op,
        |_| {},
    )
}

/// What one move removed.
#[derive(Debug, Clone, Copy, Default)]
struct Removed {
    /// The highest column over the tip (mm).
    deepest: f64,
    volume: f64,
}

/// A column stock that a flat tool cuts, one height for each cell.
struct Columns {
    half: f64,
    cell: f64,
    n: usize,
    top: Vec<f64>,
}

impl Columns {
    fn new(half: f64, cell: f64, top: f64) -> Self {
        let n = (2.0 * half / cell).ceil() as usize;
        Self {
            half,
            cell,
            n,
            top: vec![top; n * n],
        }
    }

    /// The cells whose centre lies in the span `[c - r, c + r]` of one axis.
    fn span(&self, c: f64, r: f64) -> std::ops::Range<usize> {
        let at = |v: f64| ((v + self.half) / self.cell - 0.5).ceil().max(0.0) as usize;
        at(c - r).min(self.n)..at(c + r).min(self.n)
    }

    /// Does a column within `r` of the line `from`..`to` stand over the tool tip
    /// there by more than [`WOOD_MM`]?
    fn stands(&self, from: P3, to: P3, r: f64) -> bool {
        let steps = ((to - from).norm() / (0.5 * self.cell)).ceil().max(1.0) as usize;
        (0..=steps).any(|k| {
            let p = from + (to - from) * (k as f64 / steps as f64);
            self.span(p.y, r).any(|j| {
                let dy = (j as f64 + 0.5) * self.cell - self.half - p.y;
                let row = self.span(p.x, (r * r - dy * dy).max(0.0).sqrt());
                self.top
                    .get(j * self.n + row.start..j * self.n + row.end)
                    .is_some_and(|columns| columns.iter().any(|top| *top > p.z + WOOD_MM))
            })
        })
    }

    /// Cut the flat disc of radius `r` along `from`..`to`, one stamp for each
    /// half cell of travel.
    fn cut(&mut self, from: P3, to: P3, r: f64) -> Removed {
        let mut out = Removed::default();
        let len = (to - from).norm();
        let steps = (len / (0.5 * self.cell)).ceil().max(1.0) as usize;
        for k in 1..=steps {
            let p = from + (to - from) * (k as f64 / steps as f64);
            for j in self.span(p.y, r) {
                let dy = (j as f64 + 0.5) * self.cell - self.half - p.y;
                let reach = (r * r - dy * dy).max(0.0).sqrt();
                let row = self.span(p.x, reach);
                let columns = self
                    .top
                    .get_mut(j * self.n + row.start..j * self.n + row.end)
                    .expect("the row lies on the grid");
                for top in columns {
                    let over = *top - p.z;
                    if over > 0.0 {
                        out.deepest = out.deepest.max(over);
                        out.volume += over * self.cell * self.cell;
                        *top = p.z;
                    }
                }
            }
        }
        out
    }
}

/// One fed move of the program with the wood it met.
#[derive(Debug, Clone, Copy)]
struct Fed {
    index: usize,
    z_rate: f64,
    removed: Removed,
    cap: MoveCap,
    /// `ClearingCut`: each cut of the rough, and no entry and no link.
    is_cut: bool,
    is_link: bool,
    /// Wood stood at most [`beside_mm`] past the disc.
    beside_wood: bool,
    from: P3,
    to: P3,
}

fn fed_moves(strategy: ClearingStrategy) -> (f64, Vec<Fed>) {
    let mut s = session(strategy);
    s.generate_toolpath(0, &AtomicBool::new(false))
        .expect("the rough generates");
    let tc = s.toolpath_config_at(0).expect("the op");
    let plunge = tc.operation.plunge_rate().expect("a plunge rate");
    let result = s.result_at(0).expect("a result");
    let annotated = result.annotated();
    let caps = CapTable::of_toolpath(&annotated.toolpath, result.semantic_trace.as_deref());
    let r = D / 2.0;
    let cell = planner_cell(r, K * TOLERANCE);
    let mut stock = Columns::new(K * MESH_HALF, cell / 5.0, K * TOP_Z);
    let mut fed = Vec::new();
    let mut at: Option<P3> = None;
    for (index, m) in result.toolpath().moves.iter().enumerate() {
        let from = at.replace(m.target);
        let feed = match m.move_type {
            MoveType::Rapid => continue,
            MoveType::Linear { feed_rate } => feed_rate,
            MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                unreachable!("the fixture sets no arc fit")
            }
        };
        let from = from.expect("a rapid comes first");
        let len = (m.target - from).norm();
        if len < 1e-9 {
            continue;
        }
        let beside_wood = stock.stands(from, m.target, r + beside_mm(cell));
        fed.push(Fed {
            index,
            z_rate: feed * (from.z - m.target.z) / len,
            removed: stock.cut(from, m.target, r),
            cap: caps.cap_of(index),
            is_cut: m.intent == MoveIntent::ClearingCut,
            is_link: m.intent == MoveIntent::Linking,
            beside_wood,
            from,
            to: m.target,
        });
    }
    (plunge, fed)
}

#[test]
fn a_descent_into_wood_holds_the_plunge_rate() {
    let mut reds = Vec::new();
    for strategy in STRATEGIES {
        let (plunge, fed) = fed_moves(strategy);
        let into_wood = |m: &&Fed| m.removed.deepest > WOOD_MM && m.z_rate > 1.0;
        let is_fast = |m: &&Fed| m.z_rate > plunge * RATE_NOISE;
        let down = fed.iter().filter(|m| m.is_cut).filter(into_wood).count();
        let fast: Vec<&Fed> = fed
            .iter()
            .filter(|m| m.is_cut)
            .filter(into_wood)
            .filter(is_fast)
            .collect();
        let links = fed
            .iter()
            .filter(|m| m.is_link)
            .filter(into_wood)
            .filter(is_fast)
            .count();
        let peak = fast.iter().map(|m| m.z_rate).fold(0.0, f64::max);
        eprintln!(
            "claim 1, {strategy:?}: {} fed moves, {down} cut descents into wood, {} over the \
             plunge rate {plunge}; highest Z rate {peak:.0}; {links} fast links into wood",
            fed.len(),
            fast.len()
        );
        for m in &fast {
            eprintln!(
                "  move {}: Z rate {:.0}, wood {:.2} mm, {:.1} mm3, {:?}, ({:.2}, {:.2}, {:.2}) to \
                 ({:.2}, {:.2}, {:.2})",
                m.index,
                m.z_rate,
                m.removed.deepest,
                m.removed.volume,
                m.cap,
                m.from.x,
                m.from.y,
                m.from.z,
                m.to.x,
                m.to.y,
                m.to.z
            );
        }
        assert!(
            down > 0,
            "non-vacuity: {strategy:?} has no descent into wood"
        );
        if !fast.is_empty() {
            reds.push(format!(
                "{strategy:?}: {} moves go down into wood over the plunge rate {plunge}; the \
                 highest Z rate is {peak:.0}",
                fast.len()
            ));
        }
    }
    assert!(reds.is_empty(), "{reds:?}");
}

#[test]
fn a_descent_cap_lies_only_on_a_cut_that_meets_wood() {
    let mut reds = Vec::new();
    for strategy in STRATEGIES {
        let (_, fed) = fed_moves(strategy);
        let capped: Vec<&Fed> = fed
            .iter()
            .filter(|m| m.cap == MoveCap::Source(FeedCapSource::DescentRate3d))
            .collect();
        let idle: Vec<&&Fed> = capped.iter().filter(|m| m.removed.volume <= 0.0).collect();
        let in_air = idle.iter().filter(|m| !m.beside_wood).count();
        eprintln!(
            "claim 2, {strategy:?}: {} moves with a DescentRate3d cap, {} remove nothing, {in_air} \
             of them with no wood beside the disc",
            capped.len(),
            idle.len()
        );
        assert!(!capped.is_empty(), "non-vacuity: {strategy:?} has no cap");
        if in_air > 0 {
            reds.push(format!("{strategy:?}: {in_air} caps in air: {idle:?}"));
        }
    }
    assert!(reds.is_empty(), "{reds:?}");
}
