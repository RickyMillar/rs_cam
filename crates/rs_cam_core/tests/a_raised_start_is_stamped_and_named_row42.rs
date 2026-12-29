//! Row 42 (2026-12-29): the planner of a 3D rough stamps the entry that
//! ships, and names the wedge of wood that stays under a raised start.
//!
//! The planner stamped each helix and each ramp as a vertical column of the
//! tool down to the level. The writer lifts an entry off the model
//! (`EntryFrame::chord_lift`), and the descent limit of a tool with a core
//! then holds the rest of the entry up. The first moves of the cut go down
//! from there, and a wedge of wood stays under them. The planner read that
//! wood as cut, and no finding named it.
//!
//! The fixture: a square pocket with a steep wall, two levels, and an 18 mm
//! tool with a core. A helix goes over the wall, so it ends near the rim, and
//! the second Contour Parallel ring of the upper level starts there. The lower
//! level cuts the part of the wedge that is not beside the wall.
//!
//! 1. Precondition: a cut goes down from above its level, and a replay of the
//!    path up to the end of that cut holds a wedge of wood.
//! 2. The planner stock is the replay of the whole path, cell for cell. Red
//!    with the vertical stamp of the entry (injection 7), and red when the
//!    stamp gives the planned start as the tool position (injection 8).
//! 3. The report names the wedge, with the volume that a replay on a finer
//!    grid holds. Red with no record of the raised starts (injection 9).
//! 4. The report counts only the wood that stays at the end of the plan. Red
//!    when the read comes before the end (injection 10).
//!
//! ```text
//! cargo test -p rs_cam_core -q --test a_raised_start_is_stamped_and_named_row42
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use rs_cam_core::adaptive3d::{
    Adaptive3dDepth, Adaptive3dGeometry, Adaptive3dLinking, Adaptive3dParams, ClearingStrategy3d,
    EntryStyle3d, LeftStock, RegionOrdering, adaptive_3d_toolpath_output_with_cancel,
    debug_adaptive_3d_segments_for_f029_probe,
};
use rs_cam_core::compute::cutter::build_cutter;
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::tool::{MillingCutter, ToolDefinition};
use rs_cam_core::toolpath::{MoveIntent, Toolpath};

/// Half the pocket, and the land around it (mm).
const POCKET_HALF: f64 = 14.0;
const LAND: f64 = 10.0;
const STOCK_TOP_Z: f64 = 6.0;
/// The upper of the two levels.
const DEPTH_PER_PASS: f64 = 3.0;
const R: f64 = 9.0;
const STEPOVER: f64 = 5.5;
const TOLERANCE: f64 = 0.05;
/// The rounding of the 16 levels of a cell in `f32`, in the two stocks (as
/// `the_planner_stock_is_the_replay_of_its_cuts`).
const SLACK_MM: f64 = 32.0 * f32::EPSILON as f64 * STOCK_TOP_Z;
/// The cell of the replay that measures the wedge: a sixth of the planner cell.
const FINE_CELL: f64 = 0.25;

/// A square pocket with its floor at Z 0; the wall is one mesh step wide.
fn pocket_mesh() -> TriangleMesh {
    common::meshes::height_field(POCKET_HALF + LAND, 0.5, |x, y| {
        if x.abs().max(y.abs()) <= POCKET_HALF {
            0.0
        } else {
            STOCK_TOP_Z
        }
    })
}

fn core_tool() -> ToolDefinition {
    build_cutter(&common::bulk_pocket::bulk_18(false)).expect("tool")
}

fn params() -> Adaptive3dParams {
    Adaptive3dParams {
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
            gouge_probe: Some(std::sync::Arc::new(core_tool())),
        },
        depth: Adaptive3dDepth {
            depth_per_pass: DEPTH_PER_PASS,
            stock_to_leave: 0.0,
            stock_top_z: STOCK_TOP_Z,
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
            one_pass_hold: rs_cam_core::adaptive3d::OnePassHold::Off,
        },
        trochoid_cap_mult: 1.6,
        engagement_measure: rs_cam_core::adaptive::EngagementMeasure::DiskArea,
        feed_rate: 1500.0,
        plunge_rate: 500.0,
        safe_z: 20.0,
        entry_style: EntryStyle3d::Helix {
            radius: 0.6 * R,
            pitch: 2.0,
            fallback_ramp_angle_deg: 3.0,
        },
        initial_stock: None,
        clearing_strategy: ClearingStrategy3d::ContourParallel,
    }
}

/// The stock of the planner probe grid after a replay of `path`, on cells of
/// `cell` mm.
fn replay(path: &Toolpath, mesh: &TriangleMesh, tool: &ToolDefinition, cell: f64) -> TriDexelStock {
    let (b, r) = (mesh.bbox, tool.radius());
    let mut stock = TriDexelStock::from_stock(
        b.min.x - r,
        b.min.y - r,
        b.max.x + r,
        b.max.y + r,
        0.0,
        STOCK_TOP_Z,
        cell,
    );
    stock.simulate_toolpath(path, tool, StockCutDirection::FromTop);
    stock
}

/// The cut that starts above its level: the index of its first move, the
/// index after its last one, its level, and its points from the entry end.
struct Raised {
    end: usize,
    level: f64,
    points: Vec<[f64; 3]>,
}

fn raised_cuts(path: &Toolpath) -> Vec<Raised> {
    let mut out = Vec::new();
    let mut first = 1;
    while first < path.moves.len() {
        if path.moves[first].intent != MoveIntent::ClearingCut {
            first += 1;
            continue;
        }
        let end = path.moves[first..]
            .iter()
            .position(|m| m.intent != MoveIntent::ClearingCut)
            .map_or(path.moves.len(), |n| first + n);
        let points: Vec<[f64; 3]> = path.moves[first - 1..end]
            .iter()
            .map(|m| [m.target.x, m.target.y, m.target.z])
            .collect();
        let level = points.iter().fold(f64::INFINITY, |z, p| z.min(p[2]));
        if points[0][2] > level + TOLERANCE {
            out.push(Raised { end, level, points });
        }
        first = end;
    }
    out
}

/// The wood of `stock` above the level of `cut`, under the disc of the tool
/// along each chord that ships above that level (mm3).
fn wedge_mm3(stock: &TriDexelStock, cut: &Raised) -> f64 {
    let grid = &stock.z_grid;
    let cell = grid.cell_size;
    let raised: Vec<_> = cut
        .points
        .windows(2)
        .filter(|c| c[0][2].max(c[1][2]) > cut.level + TOLERANCE)
        .collect();
    let mut volume = 0.0;
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            let (x, y) = grid.cell_to_world(row, col);
            let under = raised.iter().any(|c| {
                let (dx, dy) = (c[1][0] - c[0][0], c[1][1] - c[0][1]);
                let t = (((x - c[0][0]) * dx + (y - c[0][1]) * dy)
                    / (dx * dx + dy * dy).max(1e-12))
                .clamp(0.0, 1.0);
                (x - c[0][0] - t * dx).hypot(y - c[0][1] - t * dy) <= R
            });
            let height = grid.top_z_at(row, col).map_or(0.0, f64::from) - cut.level;
            if under && height > TOLERANCE {
                volume += height * cell * cell;
            }
        }
    }
    volume
}

#[expect(
    clippy::print_stderr,
    reason = "the test prints its measurements for the reader"
)]
#[test]
fn a_raised_start_is_in_the_planner_stock_and_in_the_report() {
    let mesh = pocket_mesh();
    let index = SpatialIndex::build(&mesh, 8.0);
    let tool = core_tool();
    let params = params();
    let out =
        adaptive_3d_toolpath_output_with_cancel(&mesh, &index, &tool, &params, &|| false, None)
            .expect("planner");

    // Claim 1.
    let raised = raised_cuts(&out.toolpath);
    let [cut] = raised.as_slice() else {
        panic!("{} cuts start above their level, not 1", raised.len());
    };
    assert_eq!(
        cut.level, DEPTH_PER_PASS,
        "the raised cut is in the upper level"
    );
    let mut prefix = out.toolpath.clone();
    prefix.moves.truncate(cut.end);
    let after_cut = wedge_mm3(&replay(&prefix, &mesh, &tool, FINE_CELL), cut);
    let at_end = wedge_mm3(&replay(&out.toolpath, &mesh, &tool, FINE_CELL), cut);
    let left: Option<&LeftStock> = out.left_stock.as_ref();
    let wedges = left.map_or(&[][..], |l| l.start_wedges.as_slice());
    eprintln!(
        "raised start at {:.3?}; wedge {after_cut:.2} mm3 after its cut, {at_end:.2} mm3 at the \
         end; report {wedges:?}",
        cut.points[0]
    );
    assert!(
        at_end > 0.0 && after_cut > at_end,
        "wood must stay under the raised start, and the lower level must cut a part of it: \
         {after_cut:.2} then {at_end:.2} mm3"
    );

    // Claim 2.
    let (tops, rows, cols, cell, ou, ov, z_min, _) =
        debug_adaptive_3d_segments_for_f029_probe(&mesh, &index, &tool, &params, &|| false)
            .expect("planner probe");
    let coarse = replay(&out.toolpath, &mesh, &tool, cell);
    assert_eq!(
        (coarse.z_grid.rows, coarse.z_grid.cols),
        (rows, cols),
        "the replay grid must be the planner grid"
    );
    let (mut unequal, mut worst_mm) = (0, 0.0_f64);
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = (ou + col as f64 * cell, ov + row as f64 * cell);
            // The planner clears the cells outside the mesh box before the
            // plan; the replay does not.
            if x.abs().max(y.abs()) > POCKET_HALF + LAND {
                continue;
            }
            let plan = f64::from(tops[row * cols + col]).max(z_min);
            let shipped = coarse.z_grid.top_z_at(row, col).map_or(z_min, f64::from);
            let d = (plan - shipped).abs();
            unequal += usize::from(d > SLACK_MM);
            worst_mm = worst_mm.max(d);
        }
    }
    assert_eq!(
        unequal, 0,
        "the planner stock differs from the replay in {unequal} cells, worst {worst_mm:.4} mm"
    );

    // Claims 3 and 4.
    let named: f64 = wedges.iter().map(|w| w.volume_mm3).sum();
    assert_eq!(
        wedges.len(),
        1,
        "one raised start leaves one wedge: {wedges:?}"
    );
    assert!(
        left.is_some_and(LeftStock::stands),
        "a wedge is standing stock"
    );
    // The planner reads sub-samples of 0.375 mm and the fine replay cells of
    // 0.25 mm, so the two volumes are not equal. The report must be nearer to
    // the wood at the end than to the wood after the cut.
    assert!(
        (named - at_end).abs() < 0.5 * (after_cut - at_end),
        "the report names {named:.2} mm3; the replay holds {after_cut:.2} mm3 after the cut and \
         {at_end:.2} mm3 at the end"
    );
}
