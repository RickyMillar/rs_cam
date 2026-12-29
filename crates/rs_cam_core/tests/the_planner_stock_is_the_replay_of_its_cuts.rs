//! Row 44 (2026-12-29): the planner stock of a 3D rough is the simulation
//! replay of the path that ships.
//!
//! The planner stamped each move alone. A cell that the tool cuts only in
//! part then lost its fraction `f` again at each move, so `n` short moves of
//! one curved cut left `(1 - f)^n` of the wood. The simulation keeps one
//! sub-sample record for the toolpath, so it leaves `1 - f`. The planner read
//! up to 2.5 mm less wood than the simulation at the rim of a curved cut.
//! The planner now keeps one record for the op
//! (`TriDexelStock::begin_planned_cut`).
//!
//! The fixture: a plate at Z 0 with a round boss of radius 11.3 mm and a
//! steep wall; a flat D6 tool, two levels that cut wood. Each lap round the boss is an arc
//! of many short moves, and the two levels cut the same rim cells in part.
//!
//! - Precondition: the replay holds many partly cut cells, and many of them
//!   lie on the rim of the boss.
//! - The claim: each cell inside the mesh footprint of the planner stock is
//!   equal to the cell of the replay on the same grid, within the `f32` slack.
//!
//! Red with the public stamp (it ends the record) in `stamp_along_path`, and
//! red with a new record at each level (the second level then blends over the
//! mean of the first).
//!
//! ```text
//! cargo test -p rs_cam_core -q --test the_planner_stock_is_the_replay_of_its_cuts
//! ```

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use rs_cam_core::adaptive3d::{
    Adaptive3dDepth, Adaptive3dGeometry, Adaptive3dLinking, Adaptive3dParams, ClearingStrategy3d,
    EntryStyle3d, RegionOrdering, adaptive_3d_toolpath_output_with_cancel,
    debug_adaptive_3d_segments_for_f029_probe,
};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::tool::{FlatEndmill, MillingCutter};

const HALF: f64 = 24.0;
const BOSS_RADIUS: f64 = 11.3;
const STOCK_TOP_Z: f64 = 6.0;
/// Levels at Z 4, 2 and 0. The block ends at Z 0, so the first two cut wood.
const DPP: f64 = 2.0;
/// The mean of 16 levels in `f32`: 16 roundings of values up to the stock
/// top, and the same count again for the levels of the second stock.
const SLACK_MM: f64 = 32.0 * f32::EPSILON as f64 * STOCK_TOP_Z;

/// A round boss, its top at the stock top; the wall falls to Z 0 over 1 mm.
fn boss_mesh() -> TriangleMesh {
    common::meshes::height_field(HALF, 0.5, |x, y| {
        (STOCK_TOP_Z * (1.0 - (x.hypot(y) - BOSS_RADIUS))).clamp(0.0, STOCK_TOP_Z)
    })
}

fn params(clearing_strategy: ClearingStrategy3d) -> Adaptive3dParams {
    Adaptive3dParams {
        entry_clearance_mm: 0.5,
        ramp_feed_rate: None,
        geometry: Adaptive3dGeometry {
            tool_radius: 3.0,
            envelope_radius: 3.0,
            stepover: 2.0,
            tolerance: 0.05,
            segment_merge_tolerance: None,
            min_cutting_radius: 0.0,
            boundary: None,
            world_stock_xy_bbox: None,
            centre_boundary: Vec::new(),
            gouge_probe: None,
        },
        depth: Adaptive3dDepth {
            depth_per_pass: DPP,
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
        safe_z: 10.0,
        entry_style: EntryStyle3d::Plunge,
        initial_stock: None,
        clearing_strategy,
    }
}

fn check(strategy: ClearingStrategy3d) {
    let mesh = boss_mesh();
    let index = SpatialIndex::build(&mesh, 8.0);
    let tool = FlatEndmill::new(6.0, 25.0);
    let params = params(strategy);
    let path =
        adaptive_3d_toolpath_output_with_cancel(&mesh, &index, &tool, &params, &|| false, None)
            .expect("planner")
            .toolpath;
    let (tops, rows, cols, cell, ou, ov, z_min, z_max) =
        debug_adaptive_3d_segments_for_f029_probe(&mesh, &index, &tool, &params, &|| false)
            .expect("planner probe");

    // The planner grid: the mesh box grown by the tool radius.
    let (b, r) = (mesh.bbox, tool.radius());
    let mut replay = TriDexelStock::from_stock(
        b.min.x - r,
        b.min.y - r,
        b.max.x + r,
        b.max.y + r,
        z_min,
        z_max,
        cell,
    );
    assert_eq!(
        (replay.z_grid.rows, replay.z_grid.cols),
        (rows, cols),
        "the replay grid must be the planner grid"
    );
    assert_eq!((replay.z_grid.origin_u, replay.z_grid.origin_v), (ou, ov));
    replay.simulate_toolpath(&path, &tool, StockCutDirection::FromTop);

    let levels = [
        STOCK_TOP_Z,
        STOCK_TOP_Z - DPP,
        STOCK_TOP_Z - 2.0 * DPP,
        z_min,
    ];
    let (mut partly_cut, mut on_rim, mut both_levels) = (0usize, 0usize, 0usize);
    let (mut unequal, mut low, mut high) = (0usize, (0.0_f64, 0.0, 0.0), (0.0_f64, 0.0, 0.0));
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = (ou + col as f64 * cell, ov + row as f64 * cell);
            // The planner clears the cells outside the mesh box before the
            // plan; the replay does not.
            if x.abs() > HALF || y.abs() > HALF {
                continue;
            }
            let plan = f64::from(tops[row * cols + col]).max(z_min);
            let shipped = replay.z_grid.top_z_at(row, col).map_or(z_min, f64::from);
            if levels.iter().all(|z| (shipped - z).abs() > 0.05) {
                partly_cut += 1;
                on_rim += usize::from((x.hypot(y) - BOSS_RADIUS).abs() < 2.0);
                // Three heights in one cell: the mean is no mix of the top and
                // one level at a whole count of sixteenths.
                both_levels += usize::from(levels[1..3].iter().all(|z| {
                    let n = 16.0 * (STOCK_TOP_Z - shipped) / (STOCK_TOP_Z - z);
                    n > 16.0 || (n - n.round()).abs() > 0.01
                }));
            }
            let d = plan - shipped;
            unequal += usize::from(d.abs() > SLACK_MM);
            if d < low.0 {
                low = (d, x, y);
            }
            if d > high.0 {
                high = (d, x, y);
            }
        }
    }
    eprintln!(
        "{strategy:?}: {} moves, cell {cell:.3} mm, {partly_cut} partly cut cells ({on_rim} on \
         the rim, {both_levels} cut by both levels), {unequal} unequal cells; planner below the replay by {:.6} mm at ({:.2}, \
         {:.2}), above by {:.6} mm at ({:.2}, {:.2}); slack {SLACK_MM:.6} mm",
        path.moves.len(),
        low.0.abs(),
        low.1,
        low.2,
        high.0,
        high.1,
        high.2,
    );
    assert!(
        on_rim > 50 && both_levels > 20,
        "non-vacuity: {on_rim} partly cut rim cells, {both_levels} cut in part by both levels"
    );
    assert_eq!(
        unequal, 0,
        "{strategy:?}: the planner stock is not the replay of the path that ships (row 44)"
    );
}

#[test]
fn contour_parallel_plans_on_the_stock_that_its_path_leaves() {
    check(ClearingStrategy3d::ContourParallel);
}

#[test]
fn geodesic_adaptive_plans_on_the_stock_that_its_path_leaves() {
    check(ClearingStrategy3d::GeodesicAdaptive);
}
