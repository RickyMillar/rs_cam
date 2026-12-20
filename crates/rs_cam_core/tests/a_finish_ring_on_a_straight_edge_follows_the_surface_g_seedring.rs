//! G-SEEDRING (`planning/territory_finish_2026-12-20/gouge_diagnosis_2026-12-20.md`):
//! a scallop finish with a machining-boundary region lifts the region's own
//! exterior as its first ring (`finish/scallop/ring_generation.rs`,
//! `generate_scallop_rings_with_cancel`, "First ring: the boundary itself").
//! That seed ring does not go through the ring `FlattenPolicy`, so its
//! straight edges get no sample bound (`RingSampleBound::FlatGroundStepover`).
//! A straight edge keeps only its two corner points. Only the chord
//! refinement (`surface/chord_refine.rs`, `refine_chord`) then adds points,
//! and its depth cap (`CHORD_REFINE_MAX_DEPTH`) allows at most
//! `2^depth - 1` interior points per chord. The lift ignores the `false`
//! that a capped chord returns. On relief that needs more points than the
//! cap gives, the edge feeds straight under the surface: op 44 of the
//! territory variant `T_sea_R3__R1all` fed 70.1 mm along the sea edge at
//! 1.525 mm under the ball-drop surface.
//!
//! The fixture: a Y-invariant sine relief (crest every `WAVE_MM`) under a
//! long, straight region edge. The edge crosses `EDGE_MM / WAVE_MM` crests,
//! more than the cap can split. The op is each shipped scallop entry point
//! (the offset cascade and the iso field; op 44 runs the iso field) with
//! that region. The sentry asserts that no fed move of the emitted path
//! passes under the drop-cutter surface by more than the op tolerance.
//!
//! A third test holds the second half of the fix: a chord that the depth
//! cap stops is never silent. A ring edge that crosses a vertical step
//! (`CLIFF_H`) meets the ball's drop-cutter surface where its slope goes to
//! infinity (the ball rolls over the step corner), so no depth of the chord
//! refinement makes that piece track the surface. The op report counts the
//! piece (`ScallopReport::capped_chords`).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use common::meshes::height_field_grid;
use rs_cam_core::dressup::entry_audit::buried_fed_chords;
use rs_cam_core::dressup::{EntrySurfaceProbe, OffMeshEntry};
use rs_cam_core::finish::scallop::ScallopParams;
use rs_cam_core::finish::scallop_math::stepover_from_scallop_flat;
use rs_cam_core::geo::P2;
use rs_cam_core::geometry::region_set::RegionSet;
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::{BallEndmill, MillingCutter};

/// The region: `[-EDGE_MM / 2, EDGE_MM / 2] x [-HALF_W, HALF_W]` (mm).
const EDGE_MM: f64 = 160.0;
const HALF_W: f64 = 6.0;
/// The mesh is wider than the region by `MARGIN` on each side, so every
/// boundary point sits over the mesh with the whole ball (R 3) inside it.
const MARGIN: f64 = 5.0;
const STEP: f64 = 0.25;
/// The sine relief along X: amplitude and wavelength (mm).
const AMP: f64 = 1.0;
const WAVE_MM: f64 = 8.0;
/// The op 44 tool: a 6 mm ball (R 3).
const BALL_D: f64 = 6.0;
const SCALLOP_H: f64 = 0.05;
const TOL: f64 = 0.05;
const SAMPLE_MM: f64 = 0.05;
/// The edge at `y = -HALF_W`: a move counts as an edge move when both of
/// its ends sit this close to it (mm).
const ON_EDGE_MM: f64 = 1e-6;

fn sine_relief() -> TriangleMesh {
    let (x0, y0) = (-EDGE_MM / 2.0 - MARGIN, -HALF_W - MARGIN);
    let nx = ((EDGE_MM + 2.0 * MARGIN) / STEP).round() as usize + 1;
    let ny = ((2.0 * HALF_W + 2.0 * MARGIN) / STEP).round() as usize + 1;
    height_field_grid(x0, STEP, nx, y0, STEP, ny, |x, _y| {
        AMP * (std::f64::consts::TAU * x / WAVE_MM).sin()
    })
}

fn strip() -> Polygon2 {
    let h = EDGE_MM / 2.0;
    Polygon2::new(vec![
        P2::new(-h, -HALF_W),
        P2::new(h, -HALF_W),
        P2::new(h, HALF_W),
        P2::new(-h, HALF_W),
    ])
}

/// Which shipped scallop entry generates the op.
#[derive(Clone, Copy, Debug)]
enum Rings {
    /// The offset cascade (`iso_field = false`).
    Cascade,
    /// The iso field (`iso_field = true`, op 44 of `T_sea_R3__R1all`).
    IsoField,
}

/// Generate the op with `rings` and assert that no fed move passes more
/// than the op tolerance under the drop-cutter surface.
fn assert_no_fed_move_is_buried(rings: Rings) {
    let mesh = sine_relief();
    let region = RegionSet::new(vec![strip()]);
    let index = SpatialIndex::build_auto(&mesh);
    let cutter = BallEndmill::new(BALL_D, 25.0);
    let params = ScallopParams {
        scallop_height: SCALLOP_H,
        tolerance: TOL,
        ..ScallopParams::default()
    };

    // Non-vacuity: the straight edge is longer than the sample bound that
    // every offset ring gets, so a sampled seed ring carries interior
    // points; and the edge crosses more crests than the depth cap
    // (`CHORD_REFINE_MAX_DEPTH` = 5: at most 2^5 - 1 = 31 interior points,
    // two for each crest) can split.
    let bound = stepover_from_scallop_flat(cutter.cusp_radius_mm(), SCALLOP_H);
    let crests = EDGE_MM / WAVE_MM;
    eprintln!(
        "{rings:?}: edge {EDGE_MM} mm, ring sample bound {bound:.3} mm, {crests} crests on the edge"
    );
    assert!(bound > 0.0 && EDGE_MM > 4.0 * bound);
    assert!(2.0 * crests > 2.0f64.powi(5) - 1.0);

    let cancel = rs_cam_core::interrupt::NeverCancel;
    let (tp, _anns, report) = match rings {
        Rings::Cascade => {
            rs_cam_core::finish::scallop::scallop_toolpath_structured_annotated_with_cancel(
                &mesh,
                &index,
                &cutter,
                &params,
                None,
                Some(&region),
                &cancel,
            )
        }
        Rings::IsoField => rs_cam_core::finish::scallop::scallop_toolpath_iso_field_with_cancel(
            &mesh,
            &index,
            &cutter,
            &params,
            None,
            Some(&region),
            None,
            &cancel,
        ),
    }
    .unwrap();
    let probe = EntrySurfaceProbe {
        mesh: &mesh,
        index: &index,
        cutter: &cutter,
        stock_to_leave: 0.0,
        off_mesh: OffMeshEntry::PlungeFallback,
        rest_stock: None,
    };

    eprintln!("{rings:?}: {} capped ring chords", report.capped_chords);

    let reports = buried_fed_chords(&tp, &probe, SAMPLE_MM, TOL, |_| true);
    let on_edge = |k: usize| {
        let a = tp.moves[k - 1].target;
        let b = tp.moves[k].target;
        (a.y + HALF_W).abs() < ON_EDGE_MM && (b.y + HALF_W).abs() < ON_EDGE_MM
    };
    let edge_count = reports.iter().filter(|r| on_edge(r.move_index)).count();
    eprintln!(
        "{rings:?}: {} moves; {} fed moves deeper than {TOL} mm under the surface, {edge_count} on the edge y = {}",
        tp.moves.len(),
        reports.len(),
        -HALF_W
    );
    let worst = reports
        .iter()
        .max_by(|a, b| a.max_burial_mm.total_cmp(&b.max_burial_mm));
    if let Some(w) = worst {
        eprintln!(
            "{rings:?}: worst move {} ({:?}), chord {:.3} mm, {:.4} mm under the surface at ({:.3}, {:.3}, {:.3})",
            w.move_index,
            w.intent,
            w.chord_len_mm,
            w.max_burial_mm,
            w.worst.x,
            w.worst.y,
            w.worst.z
        );
    }
    assert!(
        reports.is_empty(),
        "{rings:?}: {} fed moves pass more than the op tolerance {TOL} mm under the drop-cutter \
         surface ({edge_count} on the straight edge); the worst is {:.4} mm",
        reports.len(),
        worst.map_or(0.0, |w| w.max_burial_mm)
    );
}

#[test]
fn a_cascade_seed_ring_on_a_straight_edge_does_not_pass_under_the_surface() {
    assert_no_fed_move_is_buried(Rings::Cascade);
}

#[test]
fn an_iso_field_seed_ring_on_a_straight_edge_does_not_pass_under_the_surface() {
    assert_no_fed_move_is_buried(Rings::IsoField);
}

/// The step fixture: a region `[-CLIFF_HALF_L, CLIFF_HALF_L] x
/// [-CLIFF_HALF_W, CLIFF_HALF_W]` (mm) on a height field that rises by
/// `CLIFF_H` at `x = 0` over one grid cell (`STEP`).
const CLIFF_HALF_L: f64 = 10.0;
const CLIFF_HALF_W: f64 = 5.0;
const CLIFF_H: f64 = 3.0;

#[test]
fn a_ring_chord_that_the_depth_cap_stops_shows_in_the_report() {
    let (x0, y0) = (-CLIFF_HALF_L - MARGIN, -CLIFF_HALF_W - MARGIN);
    let nx = ((2.0 * (CLIFF_HALF_L + MARGIN)) / STEP).round() as usize + 1;
    let ny = ((2.0 * (CLIFF_HALF_W + MARGIN)) / STEP).round() as usize + 1;
    let mesh = height_field_grid(x0, STEP, nx, y0, STEP, ny, |x, _y| {
        if x >= 0.0 { CLIFF_H } else { 0.0 }
    });
    let region = RegionSet::new(vec![Polygon2::new(vec![
        P2::new(-CLIFF_HALF_L, -CLIFF_HALF_W),
        P2::new(CLIFF_HALF_L, -CLIFF_HALF_W),
        P2::new(CLIFF_HALF_L, CLIFF_HALF_W),
        P2::new(-CLIFF_HALF_L, CLIFF_HALF_W),
    ])]);
    let index = SpatialIndex::build_auto(&mesh);
    let cutter = BallEndmill::new(BALL_D, 25.0);
    let params = ScallopParams {
        scallop_height: SCALLOP_H,
        tolerance: TOL,
        ..ScallopParams::default()
    };
    let cancel = rs_cam_core::interrupt::NeverCancel;
    let (tp, _anns, report) =
        rs_cam_core::finish::scallop::scallop_toolpath_structured_annotated_with_cancel(
            &mesh,
            &index,
            &cutter,
            &params,
            None,
            Some(&region),
            &cancel,
        )
        .unwrap();
    eprintln!(
        "Cliff: {} moves; {} capped ring chords",
        tp.moves.len(),
        report.capped_chords
    );
    // Non-vacuity: the op cut the region.
    assert!(
        !tp.moves.is_empty(),
        "the op emits no move on the step fixture"
    );
    assert!(
        report.capped_chords > 0,
        "every ring crosses the step, and no depth of the chord refinement tracks the ball \
         over the step corner; the report must count the capped chords"
    );
}
