//! G-LAYER (2026-12-08): each simulation sample carries a second depth
//! reading, `axial_layer_mm`, the thickest layer of material under the
//! cutter at the time of the cut.
//!
//! The engaged depth `axial_engagement_mm` (G-VDEPTH) is the height of the
//! CONTACT: the highest material top over a cut cell minus the lowest
//! cutter surface over a cut cell. The two can be different cells. On a real
//! job an R1 ball in a narrow valley touches both finished walls; the
//! contact reads 2.92 mm, with or without a preparation that leaves a 0.5 mm
//! skin. The layer reads the material of ONE cell (`EngagedSpan::material_of`)
//! and takes the largest over the cut cells, so it reads the skin.
//!
//! The claims:
//!
//! - S1, a slot: a flat end mill cuts a full-width slot of depth `h` in
//!   fresh stock. The layer equals the engaged depth and equals `h`.
//! - S2, a skin on finished walls: a ball follows the floor of its own U
//!   groove, which a first pass cut `s` higher. The contact height is far
//!   above `s`; the layer of every body sample is at most `s` plus one cell.
//! - S3, the V-bit groove of G-VDEPTH: the engaged depth is the same as the
//!   G-VDEPTH sentry asserts, and the layer is at most the engaged depth.
//! - S4, a 3D finish through the session: `axial_layer_mm <=
//!   axial_engagement_mm` on every sample, and one sample at least is
//!   strictly smaller.
//!
//! The tolerance is one cell. `limits::resolution::depth_max_cell_mm` gives
//! the largest cell at which the depth of a tool is exact to one cell; each
//! test asserts that its cell is inside that bound, so the allowance holds.
//!
//! `cargo test -p rs_cam_core -q --test a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::session::{mesh_model, single_op_session, stock_over};
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::operation_configs::DropCutterConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::limits::resolution::depth_max_cell_mm;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::session::{SimulationOptions, SimulationResolution};
use rs_cam_core::stock::simulation_cut::{CutKinematics, SimulationCutSample};
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter, VBitEndmill};
use rs_cam_core::toolpath::Toolpath;

/// The stock top, mm.
const STOCK_TOP_MM: f64 = 10.0;
/// The pass line (Y, mm). The cell centres sit at `origin + i cell`, so for
/// the cells of these tests (0.1 and 0.2 mm) the line lies on a row of
/// cell centres.
const LINE_Y_MM: f64 = 10.0;
/// The X of the first and the last point of a pass, mm (outside the 20 mm
/// stock on both sides).
const PASS_X_MM: (f64, f64) = (-4.0, 24.0);
/// The steady part of a pass, X in mm, away from both ends of the stock.
const STEADY_X_MM: (f64, f64) = (4.0, 16.0);

fn stock(cell_mm: f64) -> TriDexelStock {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(20.0, 20.0, STOCK_TOP_MM),
    };
    TriDexelStock::from_bounds(&bbox, cell_mm)
}

/// One straight pass along the pass line at `z`, from outside the stock to
/// outside the stock, as moves of `move_mm` each.
fn pass_at(z: f64, move_mm: f64) -> Toolpath {
    let (x0, x1) = PASS_X_MM;
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x0, LINE_Y_MM, STOCK_TOP_MM + 5.0));
    tp.feed_to(P3::new(x0, LINE_Y_MM, z), 400.0);
    let moves = ((x1 - x0) / move_mm).ceil() as usize;
    for k in 1..=moves {
        let x = (x0 + k as f64 * move_mm).min(x1);
        tp.feed_to(P3::new(x, LINE_Y_MM, z), 1500.0);
    }
    tp.feed_to(P3::new(x1, LINE_Y_MM, STOCK_TOP_MM + 5.0), 400.0);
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

/// The lateral samples of the steady part of the pass.
fn body(samples: &[SimulationCutSample]) -> Vec<&SimulationCutSample> {
    let body: Vec<&SimulationCutSample> = samples
        .iter()
        .filter(|s| {
            s.cut_kinematics == CutKinematics::Linear
                && (STEADY_X_MM.0..=STEADY_X_MM.1).contains(&s.position[0])
        })
        .collect();
    assert!(!body.is_empty(), "the pass must give steady samples");
    body
}

fn median(mut values: Vec<f64>) -> f64 {
    assert!(!values.is_empty(), "a median of no values");
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// The invariant on every sample: the layer of one cell is never above the
/// contact height, which spans the cells.
fn assert_layer_within_contact(samples: &[SimulationCutSample], case: &str) {
    for s in samples {
        assert!(
            s.axial_layer_mm <= s.axial_engagement_mm + 1e-6,
            "{case}: sample {} (move {}) has the layer {:.4} mm above the engaged depth \
             {:.4} mm",
            s.sample_index,
            s.move_index,
            s.axial_layer_mm,
            s.axial_engagement_mm
        );
    }
}

#[test]
fn s1_a_flat_slot_in_fresh_stock_reads_its_depth_as_the_layer() {
    // A 6 mm end mill cuts a slot 2 mm deep in moves of 30 mm (much longer
    // than a cell). Every cell at the leading edge of the cutter loses its
    // full 2 mm column at once, so the layer, the engaged depth and the slot
    // depth agree to the one-cell allowance.
    let cell_mm = 0.2;
    let cutter = FlatEndmill::new(6.0, 25.0);
    // A flat end mill has `h = 0`: every cell resolves its depth.
    assert!(depth_max_cell_mm(&cutter).is_some_and(|c| cell_mm <= c));
    let depth_mm = 2.0;
    let mut stock = stock(cell_mm);
    let samples = simulate(
        &mut stock,
        &pass_at(STOCK_TOP_MM - depth_mm, 30.0),
        &cutter,
        cell_mm,
    );
    assert_layer_within_contact(&samples, "S1");
    let body = body(&samples);
    let engaged = median(body.iter().map(|s| s.axial_engagement_mm).collect());
    let layer = median(body.iter().map(|s| s.axial_layer_mm).collect());
    assert!(
        (engaged - depth_mm).abs() <= cell_mm && (layer - depth_mm).abs() <= cell_mm,
        "S1: the slot is {depth_mm} mm deep; the median engaged depth is {engaged:.3} mm and \
         the median layer is {layer:.3} mm (allowance one cell, {cell_mm} mm)"
    );
}

#[test]
fn s2_a_ball_through_a_skin_on_finished_walls_reads_the_skin() {
    // A 6 mm ball (R = 3 mm). A first pass cuts a U groove with its tip at
    // `z + s`; the groove is 5 - s mm deep, more than R, so its walls are
    // the ball profile up to R over the tip and vertical above. The second
    // pass follows the same line with its tip at `z`. Over every cell of the
    // footprint the old surface is the new surface lifted by `s`, so each
    // cell holds a skin `s` thick. The ball touches both walls.
    //
    // The contact height: the low point is the tip, the top is the old
    // surface at the edge of the footprint. A cell centre lies within two
    // cells of the edge (radius R - 2 c or more), where the profile height
    // is `h(r) = R - sqrt(R^2 - r^2)`. So the contact is at least
    // `s + h(R - 2 c) - c` = 0.5 + (3 - sqrt(9 - 2.8^2)) - 0.1
    // = 0.5 + 1.923 - 0.1 = 2.32 mm, and at most `s + R` = 3.5 mm.
    let cell_mm = 0.1;
    let r_mm = 3.0;
    let cutter = BallEndmill::new(2.0 * r_mm, 25.0);
    // A ball resolves its depth up to a cell of about 4 R.
    assert!(depth_max_cell_mm(&cutter).is_some_and(|c| cell_mm <= c));
    let skin_mm = 0.5;
    let tip_z = STOCK_TOP_MM - 5.0;
    let mut stock = stock(cell_mm);
    simulate(
        &mut stock,
        &pass_at(tip_z + skin_mm, 30.0),
        &cutter,
        cell_mm,
    );
    let samples = simulate(&mut stock, &pass_at(tip_z, 30.0), &cutter, cell_mm);
    assert_layer_within_contact(&samples, "S2");
    let body = body(&samples);

    let r_edge = r_mm - 2.0 * cell_mm;
    let contact_floor = skin_mm + (r_mm - (r_mm * r_mm - r_edge * r_edge).sqrt()) - cell_mm;
    let engaged = median(body.iter().map(|s| s.axial_engagement_mm).collect());
    assert!(
        engaged >= contact_floor && engaged <= skin_mm + r_mm + cell_mm,
        "S2: the median contact height is {engaged:.3} mm; the geometry gives \
         {contact_floor:.3} mm to {:.3} mm",
        skin_mm + r_mm
    );
    let thickest = body
        .iter()
        .map(|s| s.axial_layer_mm)
        .fold(f64::NEG_INFINITY, f64::max);
    let layer = median(body.iter().map(|s| s.axial_layer_mm).collect());
    assert!(
        thickest <= skin_mm + cell_mm,
        "S2: the skin is {skin_mm} mm; the thickest body layer is {thickest:.3} mm (median \
         {layer:.3} mm, contact {engaged:.3} mm), above the skin plus one cell ({cell_mm} mm)"
    );
    assert!(
        layer >= skin_mm - cell_mm,
        "S2: the skin is {skin_mm} mm; the median body layer is {layer:.3} mm, below the \
         skin by more than one cell"
    );
}

/// The wanaka V-bit of G-VDEPTH: Ø3.175, 20 degrees included, a 0.3 mm
/// flat tip.
fn wanaka_vbit() -> VBitEndmill {
    let mut vbit = VBitEndmill::new(3.175, 20.0, 12.0).expect("a valid V-bit");
    vbit.tip_diameter = 0.3;
    vbit
}

#[test]
fn s3_the_vbit_groove_keeps_its_engaged_depth_and_its_layer_is_not_above_it() {
    // The G-VDEPTH fixture: a 6 mm end mill cuts a slot 2 mm deep, then the
    // V-bit cuts along its centre with 6 mm of wood over its tip, in moves
    // of 0.4 mm. The engaged depth is the deepest lateral sample of each
    // move, as that sentry reads it (the swept kernel credits the fresh wood
    // ahead of a short move to its last sample).
    let cell_mm = 0.2;
    let slot_floor = 8.0;
    let wood_mm = 6.0;
    let mut stock = stock(cell_mm);
    simulate(
        &mut stock,
        &pass_at(slot_floor, 30.0),
        &FlatEndmill::new(6.0, 25.0),
        cell_mm,
    );
    let samples = simulate(
        &mut stock,
        &pass_at(slot_floor - wood_mm, 0.4),
        &wanaka_vbit(),
        cell_mm,
    );
    assert_layer_within_contact(&samples, "S3");
    let mut per_move: std::collections::BTreeMap<usize, (f64, f64)> =
        std::collections::BTreeMap::new();
    for s in body(&samples) {
        let deepest = per_move.entry(s.move_index).or_insert((0.0, 0.0));
        deepest.0 = deepest.0.max(s.axial_engagement_mm);
        deepest.1 = deepest.1.max(s.axial_layer_mm);
    }
    let engaged = median(per_move.values().map(|v| v.0).collect());
    let layer = median(per_move.values().map(|v| v.1).collect());
    assert!(
        (engaged - wood_mm).abs() <= cell_mm,
        "S3: the median engaged depth is {engaged:.3} mm, not within one cell of the \
         {wood_mm} mm of wood (G-VDEPTH moved); the median layer is {layer:.3} mm"
    );
    assert!(
        layer <= engaged + 1e-6,
        "S3: the median layer {layer:.3} mm is above the median engaged depth {engaged:.3} mm"
    );
    // The value for the lead to read: the assertion text carries it.
    assert!(
        layer.is_finite() && layer > 0.0,
        "S3: the V-bit groove reads no layer ({layer:.3} mm; engaged {engaged:.3} mm)"
    );
}

/// The Wanaka R1 x 6 x 20 mm 2F tapered ball (the G-FINISHDEPTH tool).
fn wanaka_tapered_ball() -> ToolConfig {
    let mut t = ToolConfig::test_default(ToolId::from_raw(1), ToolType::TaperedBallNose);
    t.diameter = 2.0;
    t.set_flute_count(ToolFact::Stated(2));
    t.set_cutting_length(ToolFact::Stated(20.0));
    t.set_taper_half_angle(ToolFact::Stated(5.7106));
    t.set_shank_diameter(ToolFact::Stated(6.0));
    t.shaft_diameter = 6.0;
    t.set_stickout(ToolFact::Stated(28.0));
    t
}

#[test]
fn s4_a_drop_cutter_finish_has_no_layer_above_its_contact_and_a_thinner_one_somewhere() {
    // The G-FINISHDEPTH finished case: a Drop Cutter finish with the R1
    // tapered ball over a flat plate at Z 10 with 0.2 mm of stock left,
    // stepover 0.5 mm, simulated through the session at a 0.25 mm cell.
    //
    // Why a layer is strictly thinner: the R1 ball is 2 sqrt(2 x 1 x 0.2 -
    // 0.2^2) = 1.2 mm wide at 0.2 mm, more than the 0.5 mm stepover. So
    // the previous pass already cut the stock over the new axis down to
    // h(0.5) = 1 - sqrt(1 - 0.25) = 0.134 mm, while the fresh side still
    // stands 0.2 mm high. The contact reads up to 0.2 mm; one cell holds at
    // most about 0.134 mm.
    let half_mm = 6.0;
    let plate_z = 10.0;
    let stock = StockConfig {
        material: Material::SolidWood {
            species: WoodSpecies::WhiteOak,
        },
        ..stock_over(half_mm, plate_z + 0.2)
    };
    let op = OperationConfig::DropCutter(DropCutterConfig {
        stepover: Some(0.5),
        feed_rate: Some(3657.0),
        plunge_rate: Some(240.0),
        spindle_rpm: Some(24_000),
        ..DropCutterConfig::default()
    });
    let mut session = single_op_session(
        stock,
        wanaka_tapered_ball(),
        mesh_model(height_field(half_mm, 1.0, |_, _| plate_z), "plate"),
        "Finish",
        op,
    );
    session
        .generate_toolpath(0, &AtomicBool::new(false))
        .expect("the finish generates");
    session
        .run_simulation(
            &SimulationOptions {
                resolution: SimulationResolution::Fixed(0.25),
                ..SimulationOptions::default()
            },
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the session simulates");
    let trace = session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone())
        .expect("the simulation records a cut trace");
    let samples = &trace.samples;
    let removing = samples.iter().filter(|s| s.removes_material()).count();
    assert!(removing > 0, "S4: the finish removes no material");
    assert_layer_within_contact(samples, "S4");
    let thinner = samples
        .iter()
        .filter(|s| s.axial_layer_mm < s.axial_engagement_mm - 1e-6)
        .count();
    assert!(
        thinner > 0,
        "S4: no sample of {} ({removing} removing) has a layer below its contact height",
        samples.len()
    );
}
