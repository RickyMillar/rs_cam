//! Row 27 (cut safety review 2026-12-23, `brief_27.md` step B): the perimeter
//! sweep of a Geodesic Adaptive rough holds the pass load. The sweep opens the
//! boundary band of a region at the full tool width, so its load is over the
//! pass ceiling `c`. The planner stamp reads the load of each move of the
//! polyline that ships (`adaptive3d::clearing::shipped_loads`), and the emitter
//! writes the feed `c / load` of the op feed (`adaptive3d::path::emit_fed_moves`).
//!
//! The fixture is that of `a_fresh_level_cuts_the_band_of_a_sweep_region_p43`:
//! two rooms and a throat 19.5 mm wide for an 18 mm tool. The shortfall inset
//! splits the outline, so the region keeps the sweep at each level: one ring in
//! each room.
//!
//! The rings are the first runs of cut moves of the level. The test proves this:
//! their length is the length that the planner records
//! (`ZLevelPlanMetrics::perimeter_sweep_length_mm`).
//!
//! The test replays the program on a column stock of its own, with a cell of a
//! fifth of the planner cell. The load of a window of travel is its volume over
//! `travel x Depth/Pass x D`. The window is that of the planner, two planner
//! cells, and it counts for the move that holds the largest part of it.
//!
//! Claim 1: no window has a load over `c` and a feed over `c / load` of the op
//! feed. Claim 2: a move whose windows all read under `c` has no cap. Each claim
//! has the slack of [`slack`], which comes from the cells.

#![expect(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "test code: an expect is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use std::collections::{BTreeMap, VecDeque};
use std::sync::LazyLock;

use common::wide_samples::planner_cell;

use rs_cam_core::adaptive3d::{
    Adaptive3dDepth, Adaptive3dGeometry, Adaptive3dLinking, Adaptive3dOutput, Adaptive3dParams,
    Adaptive3dRuntimeEvent, ClearingStrategy3d, EntryStyle3d, OnePassHold, RegionOrdering,
    adaptive_3d_toolpath_output_with_cancel,
};
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::ops::adaptive_shared::radial_woc_fraction_from_leading_arc;
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{MoveIntent, MoveType};

const D: f64 = 18.0;
const R: f64 = D / 2.0;
const STEPOVER: f64 = 5.5;
const DEPTH_PER_PASS: f64 = 3.0;
const TOLERANCE: f64 = 0.1;
const TOP_Z: f64 = 12.0;
const FEED: f64 = 1000.0;
/// The floor: X -60 to 90, Y -60 to 60.
const FLOOR: [f64; 4] = [-60.0, -60.0, 90.0, 60.0];
/// The wall blocks stand from X 10 to 40, with the throat between them.
const WALL_X: (f64, f64) = (10.0, 40.0);
const THROAT: f64 = 19.5;

fn rooms_and_throat() -> TriangleMesh {
    let mut vertices: Vec<P3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut quad = |[x0, y0, x1, y1]: [f64; 4], z: f64| {
        let i = vertices.len() as u32;
        vertices.extend([
            P3::new(x0, y0, z),
            P3::new(x1, y0, z),
            P3::new(x1, y1, z),
            P3::new(x0, y1, z),
        ]);
        triangles.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
    };
    let (x0, x1) = WALL_X;
    quad(FLOOR, 0.0);
    quad([x0, THROAT / 2.0, x1, FLOOR[3]], TOP_Z);
    quad([x0, FLOOR[1], x1, -THROAT / 2.0], TOP_Z);
    TriangleMesh::from_raw(vertices, triangles)
}

fn plan() -> Adaptive3dOutput {
    let mesh = rooms_and_throat();
    let index = SpatialIndex::build(&mesh, 10.0);
    let cutter = FlatEndmill::new(D, 25.0);
    let params = Adaptive3dParams {
        entry_clearance_mm: 0.5,
        ramp_feed_rate: None,
        geometry: Adaptive3dGeometry {
            tool_radius: R,
            envelope_radius: R,
            stepover: STEPOVER,
            tolerance: TOLERANCE,
            segment_merge_tolerance: None,
            min_cutting_radius: 0.0,
            boundary: None,
            world_stock_xy_bbox: None,
            centre_boundary: Vec::new(),
            gouge_probe: None,
        },
        depth: Adaptive3dDepth {
            depth_per_pass: DEPTH_PER_PASS,
            stock_to_leave: 0.0,
            stock_top_z: TOP_Z,
            stock_bottom_z: None,
            z_floor: None,
            detect_flat_areas: false,
            rest_top_z: None,
        },
        linking: Adaptive3dLinking {
            region_ordering: RegionOrdering::Global,
            min_region_cut_length_mm: 0.0,
            max_stay_down_distance_mm: Some(0.0),
            stay_down_clearance_mm: 0.5,
            step_split: None,
            keep_down_route: None,
            level_contour: None,
            rest_region_filter: None,
            one_pass_hold: OnePassHold::Off,
        },
        feed_rate: FEED,
        plunge_rate: 500.0,
        safe_z: 30.0,
        entry_style: EntryStyle3d::Plunge,
        initial_stock: None,
        clearing_strategy: ClearingStrategy3d::GeodesicAdaptive,
        trochoid_cap_mult: 1.6,
        engagement_measure: rs_cam_core::adaptive::EngagementMeasure::DiskArea,
    };
    adaptive_3d_toolpath_output_with_cancel(&mesh, &index, &cutter, &params, &|| false, None)
        .expect("the plan is not cancelled")
}

/// The pass ceiling (`ClearZLevelContext::pass_ceiling`).
fn ceiling() -> f64 {
    radial_woc_fraction_from_leading_arc(rs_cam_core::adaptive::pass_engagement_limit(STEPOVER, R))
}

/// The error (a fraction of a full slot) of a load that a count of cells gives.
/// The wood is `width` mm wide, the window is `window` mm long, and the cell is
/// `cell` mm. Each strip holds a whole number of cells of the window. The
/// variance of a length that is rounded to whole cells is at most 1/4 cell. The
/// `width / cell` strips have independent phases. The answer is three standard
/// deviations of their sum.
fn count_error(cell: f64, window: f64, width: f64) -> f64 {
    3.0 * 0.5 * (width / cell).sqrt() * cell * cell / (window * D)
}

/// The slack of a claim at `load`: the count error of the planner stock and of
/// the replay, and one planner strip that the trapezoid of
/// `chip_load_fraction` leaves out (half a strip at each edge).
fn slack(load: f64) -> f64 {
    let cell = planner_cell(R, TOLERANCE);
    let (window, width) = (2.0 * cell, load * D);
    count_error(cell, window, width) + count_error(cell / 5.0, window, width) + cell / D
}

/// A column stock that a flat tool cuts, one height for each cell.
struct Columns {
    cell: f64,
    nx: usize,
    ny: usize,
    top: Vec<f64>,
}

impl Columns {
    fn new(cell: f64) -> Self {
        let n = |lo: f64, hi: f64| ((hi - lo + 2.0 * R) / cell).ceil() as usize;
        let (nx, ny) = (n(FLOOR[0], FLOOR[2]), n(FLOOR[1], FLOOR[3]));
        Self {
            cell,
            nx,
            ny,
            top: vec![TOP_Z; nx * ny],
        }
    }

    /// Put the flat disc at `p`. The answer is the volume it takes (mm3).
    fn stamp(&mut self, p: P3) -> f64 {
        let (x, y) = (p.x - FLOOR[0] + R, p.y - FLOOR[1] + R);
        let at = |v: f64| (v / self.cell - 0.5).ceil().max(0.0) as usize;
        let mut volume = 0.0;
        for j in at(y - R)..at(y + R).min(self.ny) {
            let dy = (j as f64 + 0.5) * self.cell - y;
            let reach = (R * R - dy * dy).max(0.0).sqrt();
            let row = j * self.nx;
            let (a, b) = (at(x - reach).min(self.nx), at(x + reach).min(self.nx));
            for top in self
                .top
                .get_mut(row + a..row + b)
                .expect("the row lies on the grid")
            {
                if *top > p.z {
                    volume += (*top - p.z) * self.cell * self.cell;
                    *top = p.z;
                }
            }
        }
        volume
    }

    /// Cut along `from`..`to`. Each half cell of travel gives one step: its
    /// length and its volume.
    fn cut(&mut self, from: P3, to: P3) -> Vec<(f64, f64)> {
        let len = (to - from).norm();
        let n = (len / (0.5 * self.cell)).ceil().max(1.0) as usize;
        (1..=n)
            .map(|k| {
                let p = from + (to - from) * (k as f64 / n as f64);
                (len / n as f64, self.stamp(p))
            })
            .collect()
    }
}

/// The index range of the moves of each ring of the sweep of each level.
fn sweeps(out: &Adaptive3dOutput) -> Vec<std::ops::Range<usize>> {
    let moves = &out.toolpath.moves;
    let is_cut = |i: usize| {
        moves
            .get(i)
            .is_some_and(|m| m.intent == MoveIntent::ClearingCut)
    };
    let mut found = Vec::new();
    for a in &out.annotations {
        let Adaptive3dRuntimeEvent::GlobalZLevel {
            z_level, metrics, ..
        } = &a.event
        else {
            continue;
        };
        let planned = metrics.perimeter_sweep_length_mm;
        let swept = out
            .produced
            .region_openings
            .iter()
            .filter(|o| (o.z_level - z_level).abs() < 1e-9 && o.cuts_sweep())
            .count();
        assert_eq!(swept, 1, "level {z_level}: one region keeps the sweep");
        // The run of cut moves from `at` on, and its length with the step from
        // the entry.
        let run = |at: usize| {
            let first = (at..moves.len())
                .find(|i| is_cut(*i))
                .expect("a cut follows");
            let end = (first..).find(|i| !is_cut(*i)).expect("the run ends");
            let points = moves
                .get(first - 1..end)
                .expect("an entry comes before the cut");
            let length: f64 = points
                .iter()
                .zip(points.iter().skip(1))
                .map(|(a, b)| (b.target - a.target).norm())
                .sum();
            (first..end, length)
        };
        // The path that ships is the planned path simplified to the tolerance,
        // so each corner can lose at most two tolerances of its two sides.
        let (mut at, mut length, mut lost) = (a.move_index, 0.0, 0.0);
        while length + lost < planned {
            let (ring, ring_mm) = run(at);
            at = ring.end;
            length += ring_mm;
            lost += 2.0 * TOLERANCE * (ring.len() + 1) as f64;
            eprintln!("level {z_level}: sweep moves {ring:?}, {ring_mm:.2} mm of {planned:.2}");
            found.push(ring);
        }
        assert!(
            (length - planned).abs() <= lost,
            "level {z_level}: the first cut runs are not the sweep: {length} against {planned} mm"
        );
    }
    found
}

/// The replay of the plan, one time for both claims.
static REPLAY: LazyLock<(Vec<Window>, Vec<usize>)> = LazyLock::new(|| windows(&plan()));

/// One window of travel of a sweep, with the move it counts for.
#[derive(Debug, Clone, Copy)]
struct Window {
    index: usize,
    feed: f64,
    load: f64,
}

/// Replay the program. The answer is the windows of the sweeps, and the sweep
/// moves with a cap.
fn windows(out: &Adaptive3dOutput) -> (Vec<Window>, Vec<usize>) {
    let sweeps = sweeps(out);
    assert!(!sweeps.is_empty(), "non-vacuity: a level keeps the sweep");
    let cell = planner_cell(R, TOLERANCE);
    let length = 2.0 * cell;
    let mut stock = Columns::new(cell / 5.0);
    let mut found = Vec::new();
    let mut capped = Vec::new();
    let mut open: VecDeque<(usize, f64, f64, f64)> = VecDeque::new();
    let mut at: Option<P3> = None;
    for (index, m) in out.toolpath.moves.iter().enumerate() {
        let from = at.replace(m.target);
        let feed = match m.move_type {
            MoveType::Rapid => continue,
            MoveType::Linear { feed_rate } => feed_rate,
            MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                unreachable!("the planner writes no arc")
            }
        };
        let steps = stock.cut(from.expect("a rapid comes first"), m.target);
        if sweeps.iter().any(|s| s.start == index) {
            open.clear();
        }
        if !sweeps.iter().any(|s| s.contains(&index)) {
            continue;
        }
        if m.feed_cap.is_some() {
            capped.push(index);
        }
        for (step, volume) in steps {
            open.push_back((index, feed, step, volume));
            let mut travel: f64 = open.iter().map(|s| s.2).sum();
            while let Some(first) = open.front()
                && travel - first.2 >= length - 1e-9
            {
                travel -= first.2;
                open.pop_front();
            }
            if travel < length - 1e-9 {
                continue;
            }
            let mut parts: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
            for (k, feed, step, _) in &open {
                parts.entry(*k).or_insert((0.0, *feed)).0 += step;
            }
            let (index, (_, feed)) = parts
                .into_iter()
                .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .expect("the window has a step");
            let volume: f64 = open.iter().map(|s| s.3).sum();
            found.push(Window {
                index,
                feed,
                load: volume / (travel * DEPTH_PER_PASS * D),
            });
        }
    }
    (found, capped)
}

#[test]
fn a_sweep_move_over_the_ceiling_goes_at_the_load_feed() {
    let (windows, _) = &*REPLAY;
    let c = ceiling();
    // The feed that the load of a window permits, with the slack.
    let limit = |w: &Window| FEED * (c / (w.load - slack(w.load))).min(1.0);
    let over: Vec<&Window> = windows
        .iter()
        .filter(|w| w.load - slack(w.load) > c)
        .collect();
    let fast: Vec<&&Window> = over
        .iter()
        .filter(|w| w.feed > limit(w) * (1.0 + 1e-9))
        .collect();
    let peak = windows.iter().map(|w| w.load).fold(0.0, f64::max);
    eprintln!(
        "claim 1: ceiling {c:.4}, {} windows, highest load {peak:.3}, {} over the ceiling and \
         the slack, {} of them too fast; first {:?}",
        windows.len(),
        over.len(),
        fast.len(),
        fast.first()
    );
    assert!(
        peak > 1.0 - slack(1.0),
        "non-vacuity: the sweep cuts a full slot, highest load {peak}"
    );
    assert!(
        fast.is_empty(),
        "{} of {} windows over the ceiling go faster than the load permits",
        fast.len(),
        over.len()
    );
}

#[test]
fn a_sweep_move_under_the_ceiling_keeps_the_op_feed() {
    let (windows, capped) = &*REPLAY;
    let c = ceiling();
    let mut highest: BTreeMap<usize, f64> = BTreeMap::new();
    for w in windows {
        let held = highest.entry(w.index).or_insert(0.0);
        *held = held.max(w.load + slack(w.load));
    }
    let light: Vec<usize> = highest
        .iter()
        .filter(|(_, load)| **load <= c)
        .map(|(index, _)| *index)
        .collect();
    let slowed: Vec<&usize> = light.iter().filter(|i| capped.contains(i)).collect();
    eprintln!(
        "claim 2: {} sweep moves with a window, {} capped, {} under the ceiling with the slack, \
         capped of these: {slowed:?}",
        highest.len(),
        capped.len(),
        light.len()
    );
    assert!(
        !light.is_empty() && !capped.is_empty(),
        "non-vacuity: the sweep has moves of each kind"
    );
    assert!(
        slowed.is_empty(),
        "moves under the ceiling with a cap: {slowed:?}"
    );
}
