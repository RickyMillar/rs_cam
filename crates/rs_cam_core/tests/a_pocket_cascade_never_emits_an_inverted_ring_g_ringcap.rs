//! G-RINGCAP, pocket side: the pocket ring cascade never emits an inverted,
//! open or orphan ring
//! (`planning/territory_finish_2026-12-20/ringcap_diagnosis_2026-12-20.md`).

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::geo::P2;
use rs_cam_core::interrupt::NeverCancel;
use rs_cam_core::ops::pocket::pocket_contours_reported_with_cancel;
use rs_cam_core::polygon::{FlattenPolicy, Polygon2};
use rs_cam_core::toolpath::MaterialRing;

#[path = "common/ringcap_region.rs"]
mod ringcap_region;
use ringcap_region::replay_region;

/// What one pocket cascade on the replayed region gives.
struct Witness {
    rings: usize,
    cw_rings: usize,
    offset_failures: usize,
    /// The largest depth (mm) by which a ring point puts the tool into a
    /// wall of the region: `tool_radius - clearance` for a point inside the
    /// region, `tool_radius + distance` for a point outside it.
    worst_intrusion_mm: f64,
}

fn segment_distance(p: &P2, a: &P2, b: &P2) -> f64 {
    let ab = b - a;
    let len2 = ab.norm_squared();
    let t = if len2 > 0.0 {
        ((p - a).dot(&ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).norm()
}

fn ring_distance(p: &P2, ring: &[P2]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| segment_distance(p, a, b))
        .fold(f64::INFINITY, f64::min)
}

fn intrusion(region: &Polygon2, tool_radius: f64, p: &P2) -> f64 {
    let edge = std::iter::once(&region.exterior)
        .chain(region.holes.iter())
        .map(|ring| ring_distance(p, ring))
        .fold(f64::INFINITY, f64::min);
    if region.contains_point(p) {
        tool_radius - edge
    } else {
        tool_radius + edge
    }
}

fn witness(region: &Polygon2, tool_radius: f64, stepover: f64) -> (Vec<MaterialRing>, Witness) {
    let (rings, report) =
        pocket_contours_reported_with_cancel(region, tool_radius, stepover, &NeverCancel)
            .expect("a never-cancel pocket cascade ends");
    let cw_rings = rings
        .iter()
        .filter(|m| Polygon2::new(m.points.clone()).signed_area() < 0.0)
        .count();
    let worst_intrusion_mm = rings
        .iter()
        .flat_map(|m| m.points.iter())
        .map(|p| intrusion(region, tool_radius, p))
        .fold(f64::NEG_INFINITY, f64::max);
    let w = Witness {
        rings: report.rings,
        cw_rings,
        offset_failures: report.offset_failures,
        worst_intrusion_mm,
    };
    (rings, w)
}

/// The witness pair, as the grid search (`search_pocket_witness`) computes
/// it: grid point 7 of the radius axis and grid point 7 of the stepover
/// axis. The same arithmetic gives the same bits. The stepover (0.207 mm)
/// is under the tool diameter (0.8 mm), so the rings overlap.
fn witness_pair() -> (f64, f64) {
    (0.05 + 7.0 * 0.05, 0.2 + 7.0 * 0.001)
}

/// The pocket cascade on the replayed region. Before the fix the ring
/// offset gave an inverted loop, each next ring grew it, and the cascade
/// emitted 196 CW rings in 107 steps, with a tool centre 18.36 mm outside the walls
/// (`ringfix_report_2026-12-20.md`).
#[test]
fn a_pocket_cascade_emits_no_inverted_ring_and_stays_inside_its_walls() {
    let region = replay_region();
    assert!(
        region.signed_area() > 0.0,
        "non-vacuity: the replayed region is CCW"
    );
    let (radius, stepover) = witness_pair();
    let (rings, w) = witness(&region, radius, stepover);
    assert!(!rings.is_empty(), "non-vacuity: the cascade emits rings");
    assert_eq!(
        w.cw_rings,
        0,
        "{} of {} emitted rings ({} cascade steps) are CW: the cascade emitted an \
         inverted ring",
        w.cw_rings,
        rings.len(),
        w.rings
    );
    // The arc chords sit on the wall side of the true offset by at most the
    // flatten tolerance of the offset door.
    assert!(
        w.worst_intrusion_mm <= FlattenPolicy::UNTOLERANCED_MM,
        "a ring puts the tool {:.6} mm into a wall",
        w.worst_intrusion_mm
    );
    assert!(
        w.offset_failures > 0,
        "the dropped loop reports as an offset failure, never silently"
    );
}

/// Evidence instrument: the metrics of each (radius, stepover) pair in the
/// hit file of the grid search. It reads `RINGCAP_POCKET_HITS` and writes
/// `RINGCAP_POCKET_OUT`.
#[test]
#[ignore = "instrument: the pocket witness metrics of each grid hit"]
fn pocket_witness_metrics() {
    let region = replay_region();
    let hits = std::env::var("RINGCAP_POCKET_HITS").expect("RINGCAP_POCKET_HITS");
    let out = std::env::var("RINGCAP_POCKET_OUT").expect("RINGCAP_POCKET_OUT");
    let text = std::fs::read_to_string(hits).expect("read the hits");
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let r: f64 = fields
            .next()
            .and_then(|f| f.strip_prefix("r="))
            .and_then(|f| f.parse().ok())
            .expect("r");
        let s: f64 = fields
            .next()
            .and_then(|f| f.strip_prefix("s="))
            .and_then(|f| f.parse().ok())
            .expect("s");
        let (rings, w) = witness(&region, r, s);
        let uncut = if std::env::var_os("RINGCAP_POCKET_UNCUT").is_some() {
            uncut_area_mm2(&region, r, &rings)
        } else {
            f64::NAN
        };
        lines.push(format!(
            "r={r:.17} s={s:.17} rings={} cw={} failures={} intrusion_mm={:.6} uncut_mm2={uncut:.3}",
            w.rings, w.cw_rings, w.offset_failures, w.worst_intrusion_mm
        ));
    }
    std::fs::write(out, lines.join("\n")).expect("write the metrics");
}

/// The sample step (mm) of [`uncut_area_mm2`]: an instrument resolution,
/// not a claim.
const UNCUT_STEP_MM: f64 = 0.05;

/// The area (mm²) of the sample cells whose centre the tool centre can reach
/// (inside the region, at least `tool_radius` from each wall) but that no
/// ring passes within `tool_radius` of.
fn uncut_area_mm2(region: &Polygon2, tool_radius: f64, rings: &[MaterialRing]) -> f64 {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &region.exterior {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let mut cells = 0_u32;
    let mut y = y0;
    while y <= y1 {
        let mut x = x0;
        while x <= x1 {
            let p = P2::new(x, y);
            if intrusion(region, tool_radius, &p) <= 0.0
                && rings
                    .iter()
                    .all(|m| ring_distance(&p, &m.points) > tool_radius)
            {
                cells += 1;
            }
            x += UNCUT_STEP_MM;
        }
        y += UNCUT_STEP_MM;
    }
    f64::from(cells) * UNCUT_STEP_MM * UNCUT_STEP_MM
}

/// Search instrument: walk a grid of tool radius and stepover on the
/// replayed region and write each pair whose cascade reports an offset
/// failure or emits a CW ring, to `ringcap_pocket_hits.txt` under
/// `CARGO_TARGET_TMPDIR`.
#[test]
#[ignore = "instrument: grid search for a pocket witness of G-RINGCAP"]
fn search_pocket_witness() {
    let region = replay_region();
    let mut hits = Vec::new();
    for ri in 0..30_u32 {
        let r = 0.05 + f64::from(ri) * 0.05;
        for si in 0..500_u32 {
            let s = 0.2 + f64::from(si) * 0.001;
            let (_, w) = witness(&region, r, s);
            if w.offset_failures > 0 || w.cw_rings > 0 {
                hits.push(format!(
                    "r={r:.17} s={s:.17} failures={} cw={} rings={}",
                    w.offset_failures, w.cw_rings, w.rings
                ));
            }
        }
    }
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("ringcap_pocket_hits.txt");
    std::fs::write(&out, hits.join("\n")).expect("write the hits");
}
