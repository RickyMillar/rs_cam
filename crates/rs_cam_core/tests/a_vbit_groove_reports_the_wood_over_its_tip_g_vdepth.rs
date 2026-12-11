//! G-VDEPTH (2026-11-25): a V-bit groove in a pre-cut slot reports the wood
//! over its tip as its engaged depth.
//!
//! The defect: the simulation set `axial_engagement_mm` to the largest
//! height that one cell lost in ONE stamp. On a flat end mill that height
//! is the depth of cut, because the cell at the edge of the footprint
//! loses its full column at once. On a cone the previous stamp already cut
//! most of each column, so one stamp removes only about
//! `stamp length / tan(half angle)`. On the wanaka "V rivers and lakes" op
//! (20 degree V-bit, 0.2 mm cell) the row read 2.236 mm where the wood over
//! the tip was 6.4 mm.
//!
//! The claim: a 20 degree V-bit with a 0.3 mm flat tip cuts along the
//! centre of a slot that a 6 mm end mill cut first. The wood over the tip
//! is the slot floor minus the tip Z. The median engaged depth of the
//! steady part of the groove equals that wood within one cell. The test
//! runs two depths and three move lengths, so a reading that follows the
//! move length and not the wood fails.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::stock::simulation_cut::{CutKinematics, SimulationCutSample};
use rs_cam_core::tool::{FlatEndmill, MillingCutter, VBitEndmill};
use rs_cam_core::toolpath::Toolpath;

/// The simulation cell, mm. The tolerance of the claim is one cell.
const CELL_MM: f64 = 0.2;
/// The stock top, mm.
const STOCK_TOP_MM: f64 = 10.0;
/// The slot floor, mm: the 6 mm end mill cuts 2 mm into the stock.
const SLOT_FLOOR_MM: f64 = 8.0;
/// The groove line (Y, mm), the centre of the slot. The cell centres sit
/// at `origin + i cell`, so this line lies on a row of cell centres.
const LINE_Y_MM: f64 = 10.0;

fn stock() -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(20.0, 20.0, STOCK_TOP_MM),
    };
    TriDexelStock::from_bounds(&bbox, CELL_MM)
}

/// The X of the first and the last point of the cutting pass, mm (outside
/// the stock on both sides).
const PASS_X_MM: (f64, f64) = (-3.0, 23.0);

/// One straight pass along the groove line at `z`, from outside the stock
/// to outside the stock, as moves of `move_mm` each. A Project Curve pass
/// is a polyline of short moves; the old reading followed the move length.
fn pass_at(z: f64, move_mm: f64) -> Toolpath {
    pass_at_y(z, move_mm, LINE_Y_MM)
}

/// [`pass_at`] on the line `y`.
fn pass_at_y(z: f64, move_mm: f64, y: f64) -> Toolpath {
    let (x0, x1) = PASS_X_MM;
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x0, y, STOCK_TOP_MM + 5.0));
    tp.feed_to(P3::new(x0, y, z), 400.0);
    let moves = ((x1 - x0) / move_mm).ceil() as usize;
    for k in 1..=moves {
        let x = (x0 + k as f64 * move_mm).min(x1);
        tp.feed_to(P3::new(x, y, z), 1500.0);
    }
    tp.feed_to(P3::new(x1, y, STOCK_TOP_MM + 5.0), 400.0);
    tp
}

fn simulate(
    stock: &mut TriDexelStock,
    tp: &Toolpath,
    cutter: &dyn MillingCutter,
    sample_step_mm: f64,
) -> Vec<SimulationCutSample> {
    let never_cancel = || false;
    stock
        .simulate_toolpath_with_metrics_with_cancel(
            tp,
            cutter,
            StockCutDirection::FromTop,
            ToolpathId::from_raw(0),
            24_000,
            1,
            5000.0,
            sample_step_mm,
            None,
            &[],
            &[],
            true,
            &never_cancel,
        )
        .expect("simulation completes")
}

/// The wanaka V-bit: Ø3.175, 20 degrees included, a 0.3 mm flat tip.
fn wanaka_vbit() -> VBitEndmill {
    VBitEndmill::new(3.175, 20.0, 0.3, 12.0).expect("a valid V-bit")
}

/// The median, over the moves of the pass in the steady part of the stock
/// (X from 4 to 16 mm, away from both ends), of the deepest lateral sample
/// of each move.
///
/// Why the deepest sample of a move: the swept kernel credits a cell to the
/// sample nearest to it (`dexel_stock/swept.rs`, item 2), so the untouched
/// wood ahead of a short move goes to the move's last sample, and the other
/// samples of the move see only wood that earlier moves cut in part.
fn steady_median_depth(samples: &[SimulationCutSample]) -> f64 {
    let mut per_move: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
    for s in samples.iter().filter(|s| {
        s.cut_kinematics == CutKinematics::Linear && (4.0..=16.0).contains(&s.position[0])
    }) {
        let deepest = per_move.entry(s.move_index).or_insert(0.0);
        *deepest = deepest.max(s.axial_engagement_mm);
    }
    let mut depths: Vec<f64> = per_move.into_values().collect();
    assert!(!depths.is_empty(), "the pass must give steady samples");
    depths.sort_by(f64::total_cmp);
    depths[depths.len() / 2]
}

#[test]
fn a_vbit_groove_in_a_slot_reports_the_wood_over_its_tip() {
    for wood_mm in [3.0, 6.0] {
        for (move_mm, sample_step_mm) in [(0.4, CELL_MM), (0.25, 0.5), (30.0, CELL_MM)] {
            let mut stock = stock();
            let slot_cutter = FlatEndmill::new(6.0, 25.0);
            simulate(
                &mut stock,
                &pass_at(SLOT_FLOOR_MM, 30.0),
                &slot_cutter,
                sample_step_mm,
            );
            let tip_z = SLOT_FLOOR_MM - wood_mm;
            let samples = simulate(
                &mut stock,
                &pass_at(tip_z, move_mm),
                &wanaka_vbit(),
                sample_step_mm,
            );
            let median = steady_median_depth(&samples);
            assert!(
                (median - wood_mm).abs() <= CELL_MM,
                "wood over the tip {wood_mm} mm, moves of {move_mm} mm, sample step \
                 {sample_step_mm} mm: \
                 the median engaged depth is {median:.3} mm, not within one cell \
                 ({CELL_MM} mm) of the wood"
            );
        }
    }
}

#[test]
fn a_flat_end_mill_slot_still_reports_its_depth() {
    // The control: the end mill that cuts the slot reads the slot depth,
    // before and after the fix.
    let mut stock = stock();
    let samples = simulate(
        &mut stock,
        &pass_at(SLOT_FLOOR_MM, 0.4),
        &FlatEndmill::new(6.0, 25.0),
        CELL_MM,
    );
    let median = steady_median_depth(&samples);
    let depth_mm = STOCK_TOP_MM - SLOT_FLOOR_MM;
    assert!(
        (median - depth_mm).abs() <= CELL_MM,
        "the flat slot reads {median:.3} mm, not {depth_mm} mm"
    );
}

#[test]
fn off_a_row_of_cells_the_depth_reads_low_by_at_most_the_resolution_bound() {
    // The groove line half a cell off a row of cell centres. The cut cell
    // nearest to the axis is then off the axis, and the depth reads low by
    // the profile height there. The simulation stamps the profile of
    // `height_at_radius`; the bound of `limits::resolution::depth_max_cell_mm`
    // is that height at half a cell diagonal, `h(cell / sqrt 2)`.
    let vbit = wanaka_vbit();
    let bound_mm = vbit
        .height_at_radius(CELL_MM * std::f64::consts::FRAC_1_SQRT_2)
        .expect("inside the radius");
    let wood_mm = 6.0;
    let y = LINE_Y_MM + 0.5 * CELL_MM;
    let mut stock = stock();
    simulate(
        &mut stock,
        &pass_at_y(SLOT_FLOOR_MM, 30.0, y),
        &FlatEndmill::new(6.0, 25.0),
        CELL_MM,
    );
    let samples = simulate(
        &mut stock,
        &pass_at_y(SLOT_FLOOR_MM - wood_mm, 0.4, y),
        &vbit,
        CELL_MM,
    );
    let median = steady_median_depth(&samples);
    assert!(
        median >= wood_mm - bound_mm - CELL_MM && median <= wood_mm + CELL_MM,
        "off a row the median engaged depth is {median:.3} mm; the wood is {wood_mm} mm \
         and the resolution bound is {bound_mm:.3} mm"
    );
    // The rule says so. The 0.3 mm flat tip (VBIT_FLAT_TIP, 2026-12-11)
    // resolves the depth up to the cell `c` where `h(c / sqrt 2) = c`:
    // `c = r_tip / (1 / sqrt 2 - t)` = 0.2826 mm, above this cell.
    let t = (10.0_f64).to_radians().tan();
    let needs = rs_cam_core::limits::resolution::depth_max_cell_mm(&vbit)
        .expect("a flat tip resolves a small cell");
    let want = 0.15 / (std::f64::consts::FRAC_1_SQRT_2 - t);
    assert!(
        (needs - want).abs() < 1e-9,
        "the largest resolved cell is {needs:.9} mm, not {want:.9} mm"
    );
    assert!(rs_cam_core::limits::resolution::depth_note(&vbit, Some(CELL_MM)).is_none());
    // A 20 degree V with a pointed profile has no cell that resolves its
    // depth to one cell.
    let pointed = VBitEndmill::new(3.175, 20.0, 0.0, 12.0).expect("a valid V-bit");
    let note = rs_cam_core::limits::resolution::depth_note(&pointed, Some(CELL_MM))
        .expect("the depth of a pointed 20 degree V is not resolved");
    assert!(note.text().starts_with("Engaged depth: not resolved"));
}

#[test]
fn a_second_level_along_the_same_wall_reads_its_own_step() {
    // The control of the wall: two levels of the 6 mm end mill on one line,
    // 2 mm each. The partly covered cells at the wall keep a blend residue
    // from the first level; the second level must read its own 2 mm step,
    // not the residue up to the stock top (4 mm).
    let cutter = FlatEndmill::new(6.0, 25.0);
    let mut stock = stock();
    simulate(&mut stock, &pass_at(SLOT_FLOOR_MM, 0.4), &cutter, CELL_MM);
    let step_mm = 2.0;
    let samples = simulate(
        &mut stock,
        &pass_at(SLOT_FLOOR_MM - step_mm, 0.4),
        &cutter,
        CELL_MM,
    );
    let median = steady_median_depth(&samples);
    assert!(
        (median - step_mm).abs() <= CELL_MM,
        "the second level reads {median:.3} mm, not its {step_mm} mm step"
    );
}
