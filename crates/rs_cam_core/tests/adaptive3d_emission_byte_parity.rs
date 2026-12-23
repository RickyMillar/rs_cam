//! Byte-parity rig for the adaptive3d emission — the guard the design-debt
//! rows CUT-04 and CUT-09 are proven by.
//!
//! ## Why this file exists
//!
//! CUT-04 regroups `Adaptive3dParams`'s thirty flat fields into three named
//! groups, and CUT-09 cuts `clear_z_level_slice` into its three
//! named stages. Both are mechanical re-shapes with the same failure mode: a
//! field threaded into the wrong slot, or a stage that reads an accumulator
//! one statement too early, changes the emitted motion in silence. The
//! existing adaptive3d sentries measure aggregates — a coverage fraction, a
//! plunge count, a parity percentage — so a small coordinate shift passes
//! them.
//!
//! This rig measures the emission itself. It serialises every move of a
//! generated toolpath as the raw `f64` bit pattern of its coordinates, its
//! move type and its intent tag, then holds the whole dump against a
//! committed fixture. Nothing about the toolpath can move without a line of
//! the dump moving with it.
//!
//! ## The five cases
//!
//! Contour Parallel three times (plain, with the flat-area dial, and By
//! Area) and Geodesic Adaptive twice (plain, and with a
//! boundary and the F-038 filter). Geodesic Adaptive runs the slice
//! pipeline that CUT-09 cut (the AgentSearch arm until removal step R4).
//! The cases deliberately turn the optional dials ON, because a rig that
//! runs only the all-`None` parameter set cannot see a mis-threaded dial:
//!
//! | case | strategy | dials exercised |
//! |---|---|---|
//! | `contour_parallel` | `ContourParallel` | the plain baseline |
//! | `contour_parallel_flat` | `ContourParallel` | `detect_flat_areas` |
//! | `contour_parallel_by_area` | `ContourParallel` | `RegionOrdering::ByArea` |
//! | `geodesic_adaptive` | `GeodesicAdaptive` | its own step split and route (`None` = `StockDepth`, `CutFeed`), stay-down, the feed caps |
//! | `geodesic_adaptive_boundary` | `GeodesicAdaptive` | `boundary`, stay-down, `min_region_cut_length_mm` |
//!
//! A move with a feed cap (`Move::feed_cap`) adds ` cap=<bits>` to its
//! line; a move with none adds nothing, so the four older dumps do not move.
//!
//! ## Determinism
//!
//! `emission_is_deterministic_within_one_process` generates every case
//! twice and compares the two dumps. A generator that iterated a
//! `HashMap` into emission order would fail there, and the fixture would be
//! worthless. Run the file twice to cover the cross-process case: the
//! fixture comparison is itself that check.
//!
//! ## Re-blessing
//!
//! Set `ADAPTIVE3D_BYTE_PARITY_BLESS=1` to rewrite the fixture. Do that only
//! when a change is MEANT to move the motion, and say so in the commit body.
//! A refactor row re-blesses nothing.
//!
//! Bless log:
//! - P6.0 (e1dfa30e): `offset_polygon` flattens each arc join of an offset
//!   on the arc, not as its chord. The `agent_search` (boundary inset) and
//!   `contour_spiral` rings gain points on their arc joins: moves 370 to
//!   378 and 944 to 995. `contour_parallel` and `adaptive` do not move.
//!   A toggle proof (the chord flatten restored) gives the old dumps.
//! - Integration step 7.4b: the new case `geodesic_adaptive` only. The four
//!   older fixtures are unchanged.
//! - Removal step R3 (2026-10-28): the case `adaptive` left with the 3D
//!   Adaptive planner. Its dials (`detect_flat_areas`, `z_blend`) moved to
//!   the new case `contour_parallel_flat_blend`, blessed alone; every other
//!   fixture is unchanged.
//! - Removal step R4 (2026-10-28): the cases `agent_search` and
//!   `contour_spiral` left with their strategies. Their dials moved to two
//!   new cases, blessed alone: `boundary`, stay-down and
//!   `min_region_cut_length_mm` to `geodesic_adaptive_boundary`, By Area to
//!   `contour_parallel_by_area` (`trochoid_cap_mult` is read by no strategy
//!   left). Every other fixture is unchanged.
//! - GUI fix G-A (operator ruling D-3, 2026-10-28): Z Blend left the
//!   format, because it cut inner rings deeper than one Depth/Pass. The case
//!   `contour_parallel_flat_blend` becomes `contour_parallel_flat`
//!   (`detect_flat_areas` only), blessed alone. Its dump is the Z Blend off
//!   output: 1197 moves before, 1124 moves after. Every other
//!   fixture is unchanged.
//! - P22f-2a (2026-11-10, lead ruling): `geodesic_adaptive` 1432 -> 1455
//!   moves and `geodesic_adaptive_boundary` 839 -> 864. Every fed step the
//!   shape rule does not flag is read on the 3D planner stock; a step over
//!   the ceiling carries a `StockRead3d` cap and goes out as a cut of its
//!   own (the per-cut RDP moves its points inside the chord tolerance). The
//!   three Contour Parallel fixtures are unchanged.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

use rs_cam_core::adaptive3d::{
    Adaptive3dDepth, Adaptive3dGeometry, Adaptive3dLinking, Adaptive3dParams, ClearingStrategy3d,
    EntryStyle3d, RegionOrdering,
};
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh, make_test_hemisphere};
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::tool::FlatEndmill;
use rs_cam_core::toolpath::{MoveType, Toolpath};

const TOOL_RADIUS: f64 = 2.0;
const STOCK_TOP_Z: f64 = 12.0;
const SAFE_Z: f64 = 16.0;
const MESH_RADIUS: f64 = 10.0;
const MESH_DIVISIONS: usize = 10;

fn hemisphere() -> (TriangleMesh, SpatialIndex) {
    let mesh = make_test_hemisphere(MESH_RADIUS, MESH_DIVISIONS);
    let index = SpatialIndex::build(&mesh, 5.0);
    (mesh, index)
}

/// The plain parameter set. Every optional dial is off; the four cases below
/// switch the ones they measure back on.
fn base_params(strategy: ClearingStrategy3d) -> Adaptive3dParams {
    Adaptive3dParams {
        entry_clearance_mm: 0.5,
        ramp_feed_rate: None,
        geometry: Adaptive3dGeometry {
            tool_radius: TOOL_RADIUS,
            envelope_radius: TOOL_RADIUS,
            stepover: 1.5,
            tolerance: 0.5,
            segment_merge_tolerance: None,
            min_cutting_radius: 0.0,
            boundary: None,
            world_stock_xy_bbox: Some((-13.0, -13.0, 13.0, 13.0)),
            centre_boundary: Vec::new(),
            gouge_probe: None,
        },
        depth: Adaptive3dDepth {
            depth_per_pass: 3.0,
            stock_to_leave: 0.5,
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
        feed_rate: 1000.0,
        plunge_rate: 500.0,
        safe_z: SAFE_Z,
        entry_style: EntryStyle3d::Plunge,
        initial_stock: None,
        clearing_strategy: strategy,
        trochoid_cap_mult: 1.6,
        engagement_measure: rs_cam_core::adaptive::EngagementMeasure::DiskArea,
    }
}

fn case_params(case: &str) -> Adaptive3dParams {
    match case {
        "contour_parallel" => base_params(ClearingStrategy3d::ContourParallel),
        "contour_parallel_flat" => {
            let mut p = base_params(ClearingStrategy3d::ContourParallel);
            p.depth.detect_flat_areas = true;
            p
        }
        "geodesic_adaptive_boundary" => {
            let mut p = base_params(ClearingStrategy3d::GeodesicAdaptive);
            p.geometry.boundary = Some(Polygon2::rectangle(-12.0, -12.0, 6.0, 12.0));
            p.linking.max_stay_down_distance_mm = Some(8.0);
            p.linking.min_region_cut_length_mm = 3.0;
            p
        }
        "contour_parallel_by_area" => {
            let mut p = base_params(ClearingStrategy3d::ContourParallel);
            p.linking.region_ordering = RegionOrdering::ByArea;
            p
        }
        "geodesic_adaptive" => {
            let mut p = base_params(ClearingStrategy3d::GeodesicAdaptive);
            p.linking.max_stay_down_distance_mm = Some(8.0);
            p
        }
        other => panic!("unknown case {other}"),
    }
}

const CASES: [&str; 5] = [
    "contour_parallel",
    "contour_parallel_flat",
    "contour_parallel_by_area",
    "geodesic_adaptive",
    "geodesic_adaptive_boundary",
];

fn generate(case: &str) -> Toolpath {
    let (mesh, index) = hemisphere();
    let cutter = FlatEndmill::new(TOOL_RADIUS * 2.0, 30.0);
    let params = case_params(case);
    rs_cam_core::adaptive3d::adaptive_3d_toolpath_output_with_cancel(
        &mesh,
        &index,
        &cutter,
        &params,
        &(|| false),
        None,
    )
    .map(|out| out.toolpath)
    .expect("generation must not be cancelled")
}

/// One move, one line, every number as its raw bit pattern. A hash would be
/// shorter; a hash cannot say WHICH move moved.
fn dump(case: &str, tp: &Toolpath) -> String {
    let mut out = format!("# case {case}\n# moves {}\n", tp.moves.len());
    for (i, m) in tp.moves.iter().enumerate() {
        let kind = match m.move_type {
            MoveType::Rapid => "rapid".to_owned(),
            MoveType::Linear { feed_rate } => format!("linear f={:016x}", feed_rate.to_bits()),
            MoveType::ArcCW { i, j, feed_rate } => format!(
                "arccw i={:016x} j={:016x} f={:016x}",
                i.to_bits(),
                j.to_bits(),
                feed_rate.to_bits()
            ),
            MoveType::ArcCCW { i, j, feed_rate } => format!(
                "arcccw i={:016x} j={:016x} f={:016x}",
                i.to_bits(),
                j.to_bits(),
                feed_rate.to_bits()
            ),
        };
        let cap = m
            .feed_cap
            .map_or(String::new(), |c| format!(" cap={:016x}", c.to_bits()));
        out.push_str(&format!(
            "{i} {:016x} {:016x} {:016x} {kind} {:?}{cap}\n",
            m.target.x.to_bits(),
            m.target.y.to_bits(),
            m.target.z.to_bits(),
            m.intent
        ));
    }
    out
}

fn fixture_path(case: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/adaptive3d_emission")
        .join(format!("{case}.txt"))
}

fn first_difference(expected: &str, actual: &str) -> String {
    for (n, (e, a)) in expected.lines().zip(actual.lines()).enumerate() {
        if e != a {
            return format!("line {}:\n  expected: {e}\n  actual:   {a}", n + 1);
        }
    }
    format!(
        "line counts differ: expected {} lines, actual {} lines",
        expected.lines().count(),
        actual.lines().count()
    )
}

fn check(case: &str) {
    let tp = generate(case);
    assert!(
        !tp.moves.is_empty(),
        "case {case} emitted nothing; the fixture would guard an empty toolpath"
    );
    let actual = dump(case, &tp);
    let path = fixture_path(case);
    if std::env::var("ADAPTIVE3D_BYTE_PARITY_BLESS").is_ok() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &actual).unwrap();
        eprintln!("blessed {}", path.display());
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "missing fixture {} ({e}); re-bless with ADAPTIVE3D_BYTE_PARITY_BLESS=1",
            path.display()
        )
    });
    assert!(
        expected == actual,
        "case {case}: the emitted motion moved.\n{}",
        first_difference(&expected, &actual)
    );
}

#[test]
fn contour_parallel_emission_is_byte_identical() {
    check("contour_parallel");
}

#[test]
fn contour_parallel_flat_emission_is_byte_identical() {
    check("contour_parallel_flat");
}

#[test]
fn contour_parallel_by_area_emission_is_byte_identical() {
    check("contour_parallel_by_area");
}

#[test]
fn geodesic_adaptive_boundary_emission_is_byte_identical() {
    check("geodesic_adaptive_boundary");
}

#[test]
fn geodesic_adaptive_emission_is_byte_identical() {
    check("geodesic_adaptive");
}

/// The fixture is only worth something if the generator is deterministic.
#[test]
fn emission_is_deterministic_within_one_process() {
    for case in CASES {
        let first = dump(case, &generate(case));
        let second = dump(case, &generate(case));
        assert!(
            first == second,
            "case {case} is not deterministic in one process; the fixture cannot pin it.\n{}",
            first_difference(&first, &second)
        );
    }
}
