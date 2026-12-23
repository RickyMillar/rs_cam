//! G-RINGDROP: a contour Pocket clears its middle on a dense outline
//! (`planning/cut_safety_review_2026-12-23/fix_ringdrop_report.md`).
//!
//! The ring cascade of a Pocket ends when an offset gives no ring. On a dense
//! outline cavalier_contours left one ring open, the offset door dropped it,
//! and the cascade ended there: up to 60 % of the pocket stayed uncut.
//!
//! The checks read the EMITTED cutting motion against the outline, not the
//! rings that the planner meant to cut.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::geo::P2;
use rs_cam_core::geometry::edge_distance::EdgeDistanceField;
use rs_cam_core::interrupt::NeverCancel;
use rs_cam_core::ops::pocket::{
    PocketParams, pocket_contours_reported_with_cancel, pocket_contours_to_sided_toolpath,
};
use rs_cam_core::polygon::{FlattenPolicy, Polygon2};
use rs_cam_core::toolpath::{MoveType, Toolpath};

const TOOL_RADIUS: f64 = 3.0;
const CUT_DEPTH: f64 = -2.0;
/// The sample pitch (mm) of the area checks: an instrument resolution.
const PITCH: f64 = 0.5;
/// The area floor of the standing-material diagnostic
/// (`diagnostics/adapters/from_generation.rs`): the two measures of one core
/// must agree to it.
const AREA_TOLERANCE_MM2: f64 = 1.0;
/// The largest core of a round cascade at a 4 mm stepover: the last ring is
/// at most 4 mm from the centre, and it clears 3 mm of that. The outlines
/// have lobes, so the core is not a disc; the factor 2 is for its shape.
const LARGEST_CORE_MM2: f64 = 2.0 * std::f64::consts::PI;

/// The outline `r(t) = r + a sin(ka t) + b cos(kb t)` with `n` points.
#[derive(Debug, Clone, Copy)]
struct Outline {
    r: f64,
    a: f64,
    ka: f64,
    b: f64,
    kb: f64,
    n: u32,
}

const fn outline(r: f64, a: f64, ka: f64, b: f64, kb: f64, n: u32) -> Outline {
    Outline { r, a, ka, b, kb, n }
}

impl Outline {
    fn polygon(&self) -> Polygon2 {
        Polygon2::new(
            (0..self.n)
                .map(|i| {
                    let t = std::f64::consts::TAU * f64::from(i) / f64::from(self.n);
                    let q = self.r + self.a * (self.ka * t).sin() + self.b * (self.kb * t).cos();
                    P2::new(q * t.cos(), q * t.sin())
                })
                .collect(),
        )
    }
}

/// The four outlines of the report of the defect.
const REPORTED: [Outline; 4] = [
    outline(40.0, 0.6, 7.0, 0.25, 23.0, 1400),
    outline(35.0, 1.2, 5.0, 0.3, 31.0, 1500),
    outline(28.0, 0.8, 9.0, 0.2, 17.0, 1200),
    outline(45.0, 2.0, 3.0, 0.4, 40.0, 2000),
];

/// Two of the generated outlines, at full precision. Each loses a ring on the
/// first attempt of the offset door and leaves over 1000 mm2 uncut with no
/// retry (at the 2.7 mm and the 2.0 mm stepover).
const NEEDS_A_RETRY: [Outline; 2] = [
    outline(
        28.929819464683533,
        2.1737161138094963,
        6.0,
        0.10250549705233425,
        30.0,
        2111,
    ),
    outline(
        49.672840111888945,
        1.9357972266152503,
        4.0,
        0.12885448813904077,
        27.0,
        1607,
    ),
];

/// `count` more outlines from a fixed linear congruential sum.
fn generated(count: usize) -> Vec<Outline> {
    let mut x: u64 = 12345;
    let mut next = |lo: f64, hi: f64| {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        lo + (hi - lo) * ((x >> 33) as f64 / (1_u64 << 31) as f64)
    };
    (0..count)
        .map(|_| Outline {
            r: next(20.0, 50.0),
            a: next(0.3, 2.5),
            ka: next(2.0, 10.0).floor(),
            b: next(0.1, 0.45),
            kb: next(11.0, 41.0).floor(),
            n: next(300.0, 3000.0) as u32,
        })
        .collect()
}

/// The runs of cutting motion at the cut depth, as XY point lists.
fn cutting_runs(tp: &Toolpath) -> Vec<Vec<P2>> {
    let mut runs: Vec<Vec<P2>> = Vec::new();
    let mut run: Vec<P2> = Vec::new();
    for m in &tp.moves {
        let at_depth = (m.target.z - CUT_DEPTH).abs() < 1e-9;
        match m.move_type {
            MoveType::Linear { .. } if at_depth => run.push(P2::new(m.target.x, m.target.y)),
            MoveType::Linear { .. } | MoveType::Rapid => {
                if !run.is_empty() {
                    runs.push(std::mem::take(&mut run));
                }
            }
            MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                panic!("test: the pocket emitter gives no arc")
            }
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

struct Measured {
    /// Reachable area (mm²) that no cutting move comes near.
    uncut_mm2: f64,
    /// The largest depth (mm) by which a cutter position cuts into the wall.
    intrusion_mm: f64,
    offset_failures: usize,
    truncated_core_mm2: Option<f64>,
}

fn measure(shape: &Outline, stepover: f64) -> Measured {
    let region = shape.polygon();
    let (rings, report) =
        pocket_contours_reported_with_cancel(&region, TOOL_RADIUS, stepover, &NeverCancel)
            .expect("a never-cancel pocket cascade ends");
    let tp = pocket_contours_to_sided_toolpath(
        &rings,
        &PocketParams {
            tool_radius: TOOL_RADIUS,
            stepover,
            cut_depth: CUT_DEPTH,
            feed_rate: 1500.0,
            plunge_rate: 400.0,
            safe_z: 5.0,
            climb: true,
        },
    )
    .toolpath;
    let runs = cutting_runs(&tp);
    let wall = EdgeDistanceField::from_polygon(&region);

    let mut intrusion_mm = f64::NEG_INFINITY;
    for run in &runs {
        // The distance to the wall changes by at most the travel. So after a
        // sample inside with room `d - TOOL_RADIUS`, the next samples are
        // inside and clear of the wall until the travel uses that room.
        let mut last: Option<(P2, f64)> = None;
        for pair in run.windows(2) {
            let [a, b] = pair else { continue };
            for p in [*a, a + (b - a) * 0.5, *b] {
                if last.is_some_and(|(q, room)| (p - q).norm() <= room) {
                    continue;
                }
                let d = wall.distance(&p);
                let inside = region.contains_point(&p);
                let deep = if inside {
                    TOOL_RADIUS - d
                } else {
                    TOOL_RADIUS + d
                };
                intrusion_mm = intrusion_mm.max(deep);
                last = inside.then_some((p, d - TOOL_RADIUS));
            }
        }
    }

    let half = shape.r + shape.a + shape.b + PITCH;
    let side = (2.0 * half / PITCH).ceil() as i32;
    let at =
        |ix: i32, iy: i32| P2::new(-half + f64::from(ix) * PITCH, -half + f64::from(iy) * PITCH);
    let swept = runs
        .split_first()
        .map(|(first, rest)| EdgeDistanceField::from_rings(first, rest));
    // The rings lie within the flatten tolerance of the true offset, and
    // the arc chords of the outer ring cut less, never more.
    let reach = TOOL_RADIUS + FlattenPolicy::UNTOLERANCED_MM;
    let span = (TOOL_RADIUS / PITCH).ceil() as i32;
    // The tool can cut a sample when its centre can stand at a grid point
    // within the tool radius of it.
    let reachable = |ix: i32, iy: i32| {
        let p = at(ix, iy);
        (iy - span..=iy + span).any(|jy| {
            (ix - span..=ix + span).any(|jx| {
                let c = at(jx, jy);
                (c - p).norm() <= TOOL_RADIUS
                    && wall.distance(&c) >= TOOL_RADIUS
                    && region.contains_point(&c)
            })
        })
    };
    let mut cells = 0_u32;
    let mut cleared = 0_u32;
    for iy in 0..side {
        // The same rule along a row: `room` samples after a cleared one are
        // cleared too.
        let mut room = 0_u32;
        for ix in 0..side {
            if room > 0 {
                room -= 1;
                cleared += 1;
                continue;
            }
            let p = at(ix, iy);
            let to_ring = swept.as_ref().map_or(f64::INFINITY, |s| s.distance(&p));
            if to_ring <= reach {
                cleared += 1;
                room = ((reach - to_ring) / PITCH) as u32;
            } else if region.contains_point(&p) && reachable(ix, iy) {
                cells += 1;
            }
        }
    }
    assert!(
        cleared + cells > 1000,
        "non-vacuity: {shape:?} has a reachable area"
    );
    Measured {
        uncut_mm2: f64::from(cells) * PITCH * PITCH,
        intrusion_mm,
        offset_failures: report.offset_failures,
        truncated_core_mm2: report.truncated_core_mm2,
    }
}

/// One line for each run that breaks a claim.
fn faults(shapes: &[Outline]) -> Vec<String> {
    let workers = 4;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                scope.spawn(move || {
                    let mut out = Vec::new();
                    for shape in shapes.iter().skip(w).step_by(workers) {
                        for stepover in [2.0, 2.7, 4.0] {
                            let m = measure(shape, stepover);
                            // Up to the tool radius the rings leave
                            // nothing. A larger stepover leaves a core by
                            // geometry, and the report must state it.
                            let stated = m.truncated_core_mm2.unwrap_or(0.0);
                            let wrong = if stepover <= TOOL_RADIUS {
                                m.uncut_mm2 > 0.0 || m.truncated_core_mm2.is_some()
                            } else {
                                (m.uncut_mm2 - stated).abs() > AREA_TOLERANCE_MM2
                                    || stated > LARGEST_CORE_MM2
                            };
                            if wrong
                                || m.intrusion_mm > FlattenPolicy::UNTOLERANCED_MM
                                || m.offset_failures > 0
                            {
                                out.push(format!(
                                    "{shape:?} stepover {stepover}: uncut {:.2} mm2, \
                                     into the wall {:.4} mm, failures {}, reported {:?}",
                                    m.uncut_mm2,
                                    m.intrusion_mm,
                                    m.offset_failures,
                                    m.truncated_core_mm2
                                ));
                            }
                        }
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a worker ends"))
            .collect()
    })
}

#[test]
fn a_pocket_clears_the_reported_dense_outlines() {
    let faults = faults(&REPORTED);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_pocket_clears_the_outlines_that_need_a_retry() {
    let faults = faults(&NEEDS_A_RETRY);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
#[cfg_attr(
    not(feature = "heavy-tests"),
    ignore = "132 dense cascades take about 3 minutes in a debug build"
)]
fn a_pocket_clears_forty_generated_dense_outlines() {
    let shapes = generated(40);
    assert!(
        shapes.iter().any(|s| s.n < 600) && shapes.iter().any(|s| s.n > 2500),
        "non-vacuity: the point counts span the range"
    );
    let faults = faults(&shapes);
    assert!(
        faults.is_empty(),
        "{} runs:\n{}",
        faults.len(),
        faults.join("\n")
    );
}
