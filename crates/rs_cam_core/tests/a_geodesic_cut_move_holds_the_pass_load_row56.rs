//! Row 56 (cut safety review 2026-12-23, `brief_56.md`): a cut move of a
//! Geodesic Adaptive rough holds the pass load. The planner reads the load of
//! each step on its stock (`adaptive3d::clearing::step_load`) and lowers the
//! feed of a step over the pass ceiling `c`. Each capped step stamps the wood
//! that it cuts, so the next step starts with cut wood behind it. The old read
//! took one sample of half a cell there, and some strips held no cell centre:
//! the step read under the ceiling and kept the full feed.
//!
//! The fixture is the shelf pocket of
//! `a_geodesic_slice_cuts_no_full_slot_sweep_p22f`, with an 18 mm tool.
//!
//! The test replays the program on a column stock of its own, with a cell of a
//! fifth of the planner cell. The load of a move is its volume over
//! `length x Depth/Pass x D`.
//!
//! Claim: no cut move of one planner cell or longer has a `load x feed` over
//! that of the ceiling plus one planner strip. The strip is the part that the
//! trapezoid of `chip_load_fraction` leaves out (half a strip at each edge).
//! The read itself has its own claim, for each heading:
//! `a_step_load_reads_a_full_slot_at_each_heading_row56`, in its module.
//!
//! Red proof (2026-12-29, run, red, restored): the read of one sample (3
//! moves over the limit), and the read that ends with the move (1 move).

#![expect(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "test code: an expect is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use common::meshes::height_field;
use common::wide_samples::{ceiling_fraction, planner_cell};

use rs_cam_core::adaptive3d::{
    Adaptive3dDepth, Adaptive3dGeometry, Adaptive3dLinking, Adaptive3dOutput, Adaptive3dParams,
    ClearingStrategy3d, EntryStyle3d, KeepDownRoute, OnePassHold, RegionOrdering, StepSplit,
    adaptive_3d_toolpath_output_with_cancel,
};
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::SpatialIndex;
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{MoveIntent, MoveType};

const D: f64 = 18.0;
const R: f64 = D / 2.0;
/// The scale of every length of the shelf fixture, which is for a 6 mm tool.
const K: f64 = D / 6.0;
const STEPOVER: f64 = K * 2.0;
const TOLERANCE: f64 = K * 0.1;
const TOP_Z: f64 = K * 10.0;
const DEPTH_PER_PASS: f64 = K * 6.0;
const MESH_HALF: f64 = K * 40.0;
const FEED: f64 = 1000.0;

fn plan() -> Adaptive3dOutput {
    // A pocket 68 x 48 with a round island of radius 5 and a shelf.
    let mesh = height_field(MESH_HALF, K * 0.5, |x, y| {
        let (x, y) = (x / K, y / K);
        let z = if x.hypot(y) <= 5.0 {
            10.0
        } else if (12.0..=30.0).contains(&x) && y.abs() <= 12.0 {
            6.5
        } else if x.abs() <= 34.0 && y.abs() <= 24.0 {
            4.0
        } else {
            10.0
        };
        K * z
    });
    let index = SpatialIndex::build(&mesh, K * 10.0);
    let cutter = FlatEndmill::new(D, K * 25.0);
    let params = Adaptive3dParams {
        entry_clearance_mm: K * 0.5,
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
            stock_to_leave: K * 0.5,
            stock_top_z: TOP_Z,
            stock_bottom_z: None,
            z_floor: None,
            detect_flat_areas: false,
            rest_top_z: None,
        },
        linking: Adaptive3dLinking {
            region_ordering: RegionOrdering::Global,
            min_region_cut_length_mm: 0.0,
            max_stay_down_distance_mm: None,
            stay_down_clearance_mm: K * 0.5,
            step_split: Some(StepSplit::StockDepth),
            keep_down_route: Some(KeepDownRoute::CutFeed),
            level_contour: None,
            rest_region_filter: None,
            one_pass_hold: OnePassHold::Off,
        },
        feed_rate: FEED,
        plunge_rate: 500.0,
        safe_z: K * 15.0,
        entry_style: EntryStyle3d::Plunge,
        initial_stock: None,
        clearing_strategy: ClearingStrategy3d::GeodesicAdaptive,
        trochoid_cap_mult: 1.6,
        engagement_measure: rs_cam_core::adaptive::EngagementMeasure::DiskArea,
    };
    adaptive_3d_toolpath_output_with_cancel(&mesh, &index, &cutter, &params, &|| false, None)
        .expect("the plan is not cancelled")
}

/// A column stock that a flat tool cuts, one height for each cell.
struct Columns {
    cell: f64,
    n: usize,
    top: Vec<f64>,
}

impl Columns {
    /// The columns reach one tool radius past the mesh.
    const HALF: f64 = MESH_HALF + R;

    fn new(cell: f64) -> Self {
        let n = (2.0 * Self::HALF / cell).ceil() as usize;
        Self {
            cell,
            n,
            top: vec![TOP_Z; n * n],
        }
    }

    /// Put the flat disc at `p`. The answer is the volume it takes (mm3).
    fn stamp(&mut self, p: P3) -> f64 {
        let (x, y) = (p.x + Self::HALF, p.y + Self::HALF);
        let (cell, n) = (self.cell, self.n);
        let at = |v: f64| ((v / cell - 0.5).ceil().max(0.0) as usize).min(n);
        let mut volume = 0.0;
        for j in at(y - R)..at(y + R) {
            let dy = (j as f64 + 0.5) * cell - y;
            let reach = (R * R - dy * dy).max(0.0).sqrt();
            for top in self
                .top
                .get_mut(j * n + at(x - reach)..j * n + at(x + reach))
                .expect("the row lies on the grid")
            {
                if *top > p.z {
                    volume += (*top - p.z) * cell * cell;
                    *top = p.z;
                }
            }
        }
        volume
    }

    /// Cut along `from`..`to` in steps of half a cell. The answer is the volume.
    fn cut(&mut self, from: P3, to: P3) -> f64 {
        let n = ((to - from).norm() / (0.5 * self.cell)).ceil().max(1.0) as usize;
        (1..=n)
            .map(|k| self.stamp(from + (to - from) * (k as f64 / n as f64)))
            .sum()
    }
}

#[test]
fn a_geodesic_cut_move_holds_the_pass_load() {
    let out = plan();
    let cell = planner_cell(R, TOLERANCE);
    let ceiling = ceiling_fraction(STEPOVER, R);
    let limit = ceiling + cell / D;
    let mut stock = Columns::new(cell / 5.0);
    let mut at: Option<P3> = None;
    let (mut judged, mut capped, mut highest) = (0_usize, 0_usize, 0.0_f64);
    let mut fast = Vec::new();
    for (index, m) in out.toolpath.moves.iter().enumerate() {
        let from = at.replace(m.target);
        let feed = match m.move_type {
            MoveType::Rapid => continue,
            MoveType::Linear { feed_rate } => feed_rate,
            MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                unreachable!("the planner writes no arc")
            }
        };
        let from = from.expect("a rapid comes first");
        let volume = stock.cut(from, m.target);
        let length = (m.target - from).norm();
        if m.intent != MoveIntent::ClearingCut || length < cell {
            continue;
        }
        judged += 1;
        capped += usize::from(m.feed_cap.is_some());
        let load = volume / (length * DEPTH_PER_PASS * D);
        let held = load * feed / FEED;
        highest = highest.max(held);
        if held > limit {
            fast.push((index, load, feed));
        }
    }
    eprintln!(
        "ceiling {ceiling:.4}, limit {limit:.4}; {judged} cut moves, {capped} with a cap; the \
         highest load x feed is {highest:.4}; over the limit (move, load, feed): {fast:.3?}"
    );
    assert!(
        capped > 0 && highest > ceiling / 2.0,
        "non-vacuity: the plan has moves with a cap, and the moves cut"
    );
    assert!(
        fast.is_empty(),
        "{} moves go faster than their load permits: {fast:.3?}",
        fast.len()
    );
}
