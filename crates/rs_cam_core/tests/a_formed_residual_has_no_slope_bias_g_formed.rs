//! G-FORMED — the formed-surface residual treatment.
//!
//! [`ResidualTreatment::Formed`] compares the two FORMED surfaces, not the
//! two tip planes. The formed surface is the surface a tool leaves when it
//! visits every grid cell (the grey closing that
//! `planning/multitool_2026-11-26/census.py` uses). This file pins three
//! facts:
//!
//! 1. On a 15° plane both balls form the plane. `Raw` reads the tip bias
//!    `(R_coarse − R_fine)·(sec θ − 1)` = 0.094 mm and gives the plane to
//!    the fine tool. `Formed` reads about 0 and gives it to the coarse tool.
//! 2. In a V groove narrower than the coarse ball, `Formed` gives the
//!    groove to the fine tool and the flat ground to the coarse tool.
//! 3. The labels agree with a brute-force formed surface that this file
//!    computes with its own ball formula and a full-grid search.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::tools::ball_cutter;
use rs_cam_core::maps::tier_map::{
    NO_TIER, ResidualTreatment, TierLadder, TierMap, TierMapParams, compute_tier_map,
    ladder_drops_at,
};
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
use rs_cam_core::tool::MillingCutter;

/// Coarse ball diameter (mm): the wanaka 1/4" ball.
const COARSE_DIA_MM: f64 = 6.35;
/// Fine ball diameter (mm).
const FINE_DIA_MM: f64 = 1.0;
/// Residual tolerance (mm).
const TOLERANCE_MM: f64 = 0.05;
/// Grid cell (mm).
const CELL_MM: f64 = 0.2;

fn never_cancel() -> impl Fn() -> bool + Send + Sync {
    || false
}

fn params(treatment: ResidualTreatment, cell_mm: f64) -> TierMapParams {
    TierMapParams {
        cell_mm,
        tolerance_mm: TOLERANCE_MM,
        margin_mm: 0.5,
        treatment,
    }
}

fn map_of(mesh: &TriangleMesh, tools: &[&dyn MillingCutter], params: &TierMapParams) -> TierMap {
    let index = SpatialIndex::build_auto(mesh);
    let ladder = TierLadder::new(tools).unwrap();
    compute_tier_map(mesh, &index, &ladder, params, &never_cancel()).unwrap()
}

/// The labels of the cells whose centre satisfies `keep`.
fn labels_where(map: &TierMap, keep: impl Fn(f64, f64) -> bool) -> Vec<u8> {
    let mut out = Vec::new();
    for row in 0..map.grid.ny {
        for col in 0..map.grid.nx {
            let (x, y) = (map.grid.x_of(col), map.grid.y_of(row));
            if keep(x, y) {
                out.push(map.labels[map.grid.index_of(row, col)]);
            }
        }
    }
    out
}

#[test]
fn a_tilted_plane_is_coarse_tier_with_formed_and_fine_tier_with_raw() {
    let half_mm = 10.0;
    let gradient = 15.0f64.to_radians().tan();
    let mesh = common::meshes::height_field(half_mm, 0.5, move |x, _y| x * gradient);
    let coarse = ball_cutter(COARSE_DIA_MM);
    let fine = ball_cutter(FINE_DIA_MM);
    let tools: [&dyn MillingCutter; 2] = [&coarse, &fine];

    // Stay one coarse radius plus its contact offset inside the rim.
    let interior = |x: f64, y: f64| x.abs() < 5.5 && y.abs() < 5.5;
    let raw = map_of(&mesh, &tools, &params(ResidualTreatment::Raw, CELL_MM));
    let formed = map_of(&mesh, &tools, &params(ResidualTreatment::Formed, CELL_MM));
    assert_eq!(formed.treatment, ResidualTreatment::Formed);

    let raw_cells = labels_where(&raw, interior);
    let formed_cells = labels_where(&formed, interior);
    assert!(!raw_cells.is_empty());
    assert!(
        raw_cells.iter().all(|&l| l == 1),
        "Raw reads the 0.094 mm tip bias and gives the plane to the fine tool"
    );
    assert!(
        formed_cells.iter().all(|&l| l == 0),
        "Formed reads no bias, so the coarse tool claims the plane: {:?}",
        formed_cells.iter().filter(|&&l| l != 0).count()
    );
}

#[test]
fn a_narrow_v_groove_is_fine_tier_with_formed() {
    // A 90° V groove along Y, 1.5 mm deep and 3 mm wide at the top. The
    // coarse ball (R 3.175) rests on both walls 1.31 mm above the floor; the
    // fine ball (R 0.5) rests 0.21 mm above it.
    let depth_mm = 1.5;
    let mesh = common::meshes::height_field(10.0, 0.1, move |x, _y| (x.abs() - depth_mm).min(0.0));
    let coarse = ball_cutter(COARSE_DIA_MM);
    let fine = ball_cutter(FINE_DIA_MM);
    let tools: [&dyn MillingCutter; 2] = [&coarse, &fine];
    let map = map_of(&mesh, &tools, &params(ResidualTreatment::Formed, CELL_MM));

    let groove = labels_where(&map, |x, y| x.abs() < 0.5 && y.abs() < 5.0);
    assert!(!groove.is_empty());
    assert!(
        groove.iter().all(|&l| l == 1),
        "the groove floor is fine-tier territory: {groove:?}"
    );
    let flat = labels_where(&map, |x, y| (4.0..5.5).contains(&x.abs()) && y.abs() < 5.0);
    assert!(!flat.is_empty());
    assert!(
        flat.iter().all(|&l| l == 0),
        "flat ground away from the groove is coarse-tier territory"
    );
}

/// The ball profile, written here so the check does not share the tool's
/// own `height_at_radius`.
fn ball_height(radius_mm: f64, d_mm: f64) -> f64 {
    radius_mm - (radius_mm * radius_mm - d_mm * d_mm).sqrt()
}

/// The formed surface at every grid cell by a full search over the grid.
fn brute_formed(map: &TierMap, tips: &[f64], radius_mm: f64) -> Vec<f64> {
    let g = &map.grid;
    let mut formed = vec![f64::INFINITY; g.cell_count()];
    for row in 0..g.ny {
        for col in 0..g.nx {
            let (px, py) = (g.x_of(col), g.y_of(row));
            let mut best = f64::INFINITY;
            for r in 0..g.ny {
                for c in 0..g.nx {
                    let tip = tips[g.index_of(r, c)];
                    if !tip.is_finite() {
                        continue;
                    }
                    let d = (g.x_of(c) - px).hypot(g.y_of(r) - py);
                    if d > radius_mm {
                        continue;
                    }
                    best = best.min(tip + ball_height(radius_mm, d));
                }
            }
            formed[g.index_of(row, col)] = best;
        }
    }
    formed
}

#[test]
fn the_labels_agree_with_a_brute_force_formed_surface() {
    // Bumps and one round-bottomed channel, on a small plate.
    let mesh = common::meshes::height_field(4.0, 0.2, |x, y| {
        let bumps = 0.4 * (1.3 * x).sin() * (0.9 * y).cos();
        let channel = -0.8 * (-(x - 1.0) * (x - 1.0) / 0.3).exp();
        bumps + channel
    });
    let coarse_r = 1.5;
    let fine_r = 0.4;
    let coarse = ball_cutter(2.0 * coarse_r);
    let fine = ball_cutter(2.0 * fine_r);
    let tools: [&dyn MillingCutter; 2] = [&coarse, &fine];
    let cell_mm = 0.25;
    let map = map_of(&mesh, &tools, &params(ResidualTreatment::Formed, cell_mm));

    let index = SpatialIndex::build_auto(&mesh);
    let ladder = TierLadder::new(&tools).unwrap();
    let g = map.grid;
    let mut coarse_tips = vec![f64::NAN; g.cell_count()];
    let mut fine_tips = vec![f64::NAN; g.cell_count()];
    for row in 0..g.ny {
        for col in 0..g.nx {
            let drops = ladder_drops_at(g.x_of(col), g.y_of(row), &mesh, &index, &ladder);
            let cell = g.index_of(row, col);
            if drops[0].contacted {
                coarse_tips[cell] = drops[0].z;
            }
            if drops[1].contacted {
                fine_tips[cell] = drops[1].z;
            }
        }
    }
    let coarse_formed = brute_formed(&map, &coarse_tips, coarse_r);
    let fine_formed = brute_formed(&map, &fine_tips, fine_r);

    let mut owned = 0usize;
    let mut per_tier = [0usize; 2];
    let mut max_fine_cut_mm = 0.0f64;
    for cell in 0..g.cell_count() {
        let label = map.labels[cell];
        if label == NO_TIER {
            continue;
        }
        owned += 1;
        // The formed surface never stands above the tool's own tip there.
        assert!(fine_formed[cell] <= fine_tips[cell] + 1e-12);
        max_fine_cut_mm = max_fine_cut_mm.max(fine_tips[cell] - fine_formed[cell]);
        let residual = coarse_formed[cell] - fine_formed[cell];
        if (residual - TOLERANCE_MM).abs() < 1e-9 {
            continue;
        }
        let expected = u8::from(residual > TOLERANCE_MM);
        assert_eq!(
            label, expected,
            "cell {cell}: brute residual {residual:.6} mm, label {label}"
        );
        per_tier[usize::from(label)] += 1;
    }
    assert!(owned > 100, "the fixture owns {owned} cells");
    assert!(
        per_tier[0] > 0 && per_tier[1] > 0,
        "both tiers must own cells for the check to mean anything: {per_tier:?}"
    );
    assert!(
        max_fine_cut_mm > 0.0,
        "the min-filter must lower the fine surface somewhere on the bumps"
    );
}
