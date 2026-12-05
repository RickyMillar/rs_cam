//! G-HOLEFILL: `TierIslandParams::fill_holes_below_mm2` fills each hole of a
//! fine tier's island that is smaller than the limit and closed on every
//! side by the island. A larger hole, and a gap that touches uncovered
//! ground, stay open. `0.0` (the default) fills nothing.
//!
//! Why: on the wanaka front relief (2026-12-05) the R1 tier was one island
//! of 40 900 mm² with 2 263 holes, and its rings broke into thousands of
//! short runs.
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::maps::grid::GridSpec;
use rs_cam_core::maps::tier_islands::{TierIslandParams, extract_tier_islands};
use rs_cam_core::maps::tier_map::{NO_TIER, ResidualTreatment, TierMap};

const CELL_MM: f64 = 0.5;

/// A 60 x 60 grid of coarse ground (tier 0) with a 40 x 40 fine island
/// (tier 1). Inside the island: a small hole (2 x 2 cells, 1 mm²), a large
/// hole (8 x 8 cells, 16 mm²), and a small gap of 2 x 2 cells that holds
/// one uncovered cell (not a hole: it touches ground no tier covers).
fn map() -> TierMap {
    let (nx, ny) = (60, 60);
    let mut labels = vec![0u8; nx * ny];
    let mut paint = |r0: usize, c0: usize, w: usize, h: usize, v: u8| {
        for r in r0..r0 + h {
            for c in c0..c0 + w {
                labels[r * nx + c] = v;
            }
        }
    };
    paint(10, 10, 40, 40, 1);
    paint(15, 15, 2, 2, 0); // small hole
    paint(30, 30, 8, 8, 0); // large hole
    paint(20, 40, 2, 2, 0); // small gap ...
    paint(20, 40, 1, 1, NO_TIER); // ... with one uncovered cell
    TierMap {
        grid: GridSpec {
            nx,
            ny,
            origin_x: 0.0,
            origin_y: 0.0,
            cell_mm: CELL_MM,
        },
        labels,
        finest_z: vec![0.0f32; nx * ny],
        tier_count: 2,
        tolerance_mm: 0.05,
        treatment: ResidualTreatment::Raw,
    }
}

fn params(fill_holes_below_mm2: f64) -> TierIslandParams {
    TierIslandParams {
        close_radius_mm: Some(0.0),
        min_region_area_mm2: Some(0.0),
        overlap_mm: 0.0,
        fill_holes_below_mm2,
        ..TierIslandParams::default()
    }
}

fn owned(fill: f64) -> (usize, usize) {
    let islands = extract_tier_islands(&map(), &params(fill), &[3.0, 1.0]).unwrap();
    let set = islands.set_for_tier(1).expect("tier 1 is present");
    (set.owned_cells, set.owned_hole_count)
}

#[test]
fn a_small_enclosed_hole_is_filled_and_nothing_else_g_holefill() {
    let (cells_off, holes_off) = owned(0.0);
    let (cells_on, holes_on) = owned(4.0);
    assert_eq!(
        cells_on,
        cells_off + 4,
        "only the 2 x 2 enclosed hole fills (4 cells); the 16 mm² hole and \
         the gap that touches uncovered ground stay open"
    );
    assert_eq!(
        holes_on,
        holes_off - 1,
        "one hole fewer: {holes_off} -> {holes_on}"
    );
}

#[test]
fn a_limit_above_the_large_hole_fills_it_too_g_holefill() {
    let (cells_off, _) = owned(0.0);
    let (cells_on, _) = owned(20.0);
    assert_eq!(
        cells_on,
        cells_off + 4 + 64,
        "both enclosed holes fill; the gap with an uncovered cell does not"
    );
}
