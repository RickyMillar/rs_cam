//! G-DROPSLACK (`planning/sim_perf_2026-12-09/DROP_SLACK_DERIVATION.md`):
//! a skip of the drop cutter (the G3 early-out `drop_cutter_can_contact`,
//! `DropEnvelope::can_raise` and the cell cut `CellCut::skips`) is exact
//! only for a triangle whose values stay inside `DROP_CONTACT_SLACK_MM` of
//! its own box. Two kinds of triangle break that bound:
//!
//! - an `Ill` sliver: its facet test accepts a contact point far outside
//!   the triangle, where the plane is millimetres above the top;
//! - a steep `Within` triangle at large coordinates: the plane value has a
//!   cancellation error that grows with the coordinate magnitude and with
//!   `1 / |n.z|`.
//!
//! Each case puts a level plateau first, between the top of the triangle
//! (plus the slack) and the value that the triangle writes. A skip of the
//! triangle then gives the plateau, which is too LOW: a gouge.
//!
//! The reference has NO early-out: each triangle in mesh order gets the
//! full body of `MillingCutter::drop_cutter` (the facet, then three vertex
//! and three edge drops; a facet contact skips the vertices and edges).
//! Three paths must give the same `z` bits and the same `contacted`:
//!
//! 1. `drop_cutter` on each face in mesh order (G3);
//! 2. a loop of `DropEnvelope::can_raise` (threshold `NEG_INFINITY`), then
//!    `drop_cutter`, in mesh order;
//! 3. `point_drop_cutter` with `SpatialIndex::build` (the seed pass, the
//!    floor of `can_raise` and the cell cut).
//!
//! The vertex values come from the Python copies of the derivation
//! (`~/.cache/rs_cam_simperf/slack/case_ill_g3.py`, `case_within_g3.py`),
//! and the reference values at the named points are those of the copies,
//! bit for bit.

#![expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::geo::P3;
use rs_cam_core::mesh::{QueryScratch, SpatialIndex, TriangleMesh};
use rs_cam_core::surface::dropcutter::point_drop_cutter;
use rs_cam_core::tool::{CLPoint, DropEnvelope, FlatEndmill, MillingCutter};

/// `DROP_CONTACT_SLACK_MM` (`crates/rs_cam_core/src/geo.rs`).
const SLACK: f64 = 1e-4;

/// A triangle soup in the given order: each triangle has its own vertices.
fn soup(tris: &[[P3; 3]]) -> TriangleMesh {
    let mut verts = Vec::new();
    let mut ids = Vec::new();
    for t in tris {
        let base = verts.len() as u32;
        verts.extend_from_slice(t);
        ids.push([base, base + 1, base + 2]);
    }
    TriangleMesh::from_raw(verts, ids)
}

/// The two level triangles of the rectangle `[x0, x1] x [y0, y1]` at `z`
/// (`level_pair` of the Python model).
fn level_pair(x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> [[P3; 3]; 2] {
    [
        [P3::new(x0, y0, z), P3::new(x1, y0, z), P3::new(x1, y1, z)],
        [P3::new(x0, y0, z), P3::new(x1, y1, z), P3::new(x0, y1, z)],
    ]
}

/// The body of `MillingCutter::drop_cutter` with no reject in front.
fn body(cutter: &dyn MillingCutter, cl: &mut CLPoint, tri: &rs_cam_core::geo::Triangle) {
    if cutter.facet_drop(cl, tri) {
        return;
    }
    for v in &tri.v {
        cutter.vertex_drop(cl, v);
    }
    cutter.edge_drop(cl, &tri.v[0], &tri.v[1]);
    cutter.edge_drop(cl, &tri.v[1], &tri.v[2]);
    cutter.edge_drop(cl, &tri.v[2], &tri.v[0]);
}

/// The reference: every face in mesh order, no early-out.
fn reference(cutter: &dyn MillingCutter, mesh: &TriangleMesh, x: f64, y: f64) -> CLPoint {
    let mut cl = CLPoint::new(x, y);
    for tri in &mesh.faces {
        body(cutter, &mut cl, tri);
    }
    cl
}

/// Path 1: `drop_cutter` (with G3) on every face in mesh order.
fn g3_path(cutter: &dyn MillingCutter, mesh: &TriangleMesh, x: f64, y: f64) -> CLPoint {
    let mut cl = CLPoint::new(x, y);
    for tri in &mesh.faces {
        cutter.drop_cutter(&mut cl, tri);
    }
    cl
}

/// Path 2: `can_raise` per face, then `drop_cutter`, in mesh order.
fn can_raise_path(cutter: &dyn MillingCutter, mesh: &TriangleMesh, x: f64, y: f64) -> CLPoint {
    let env = DropEnvelope::of(cutter);
    let mut cl = CLPoint::new(x, y);
    for tri in &mesh.faces {
        if env.can_raise(&cl, f64::NEG_INFINITY, tri) {
            cutter.drop_cutter(&mut cl, tri);
        }
    }
    cl
}

/// Compares the three paths with the reference at each point. Returns one
/// line per difference.
fn differences(
    cutter: &dyn MillingCutter,
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    pts: &[(f64, f64)],
) -> Vec<String> {
    let mut out = Vec::new();
    for &(x, y) in pts {
        let want = reference(cutter, mesh, x, y);
        let paths = [
            ("g3", g3_path(cutter, mesh, x, y)),
            ("can_raise", can_raise_path(cutter, mesh, x, y)),
            (
                "point_drop_cutter",
                point_drop_cutter(x, y, mesh, index, cutter),
            ),
        ];
        for (name, got) in paths {
            if got.z.to_bits() != want.z.to_bits() || got.contacted != want.contacted {
                out.push(format!(
                    "{name} at ({x}, {y}): got {} want {} (gap {:e} mm)",
                    got.z,
                    want.z,
                    want.z - got.z
                ));
            }
        }
    }
    out
}

fn assert_no_difference(case: &str, diffs: &[String]) {
    assert!(
        diffs.is_empty(),
        "{case}: {} differences; the first ones:\n{}",
        diffs.len(),
        diffs.iter().take(6).cloned().collect::<Vec<_>>().join("\n")
    );
}

// ── The Ill sliver ──────────────────────────────────────────────────────

/// `SLIVER_XY` of `the_drop_floor_changes_no_bit_g_dropfloor.rs` (the W1
/// sliver of `an_off_grid_query_reads_no_band_perf5.rs`).
const SLIVER_XY: [(f64, f64); 3] = [
    (0.590_660_442_595_780_2, 0.378_407_641_407_748_3),
    (192.838_743_350_394_05, 25.898_516_419_502_183),
    (61.407_613_879_456_15, 8.451_597_468_769_219),
];
const SLIVER_PLATEAU: f64 = 1.22;

/// The plateau first, then the sliver `z = 1 + 0.001 (x - x0)`.
fn sliver_mesh() -> TriangleMesh {
    let x0 = SLIVER_XY[0].0;
    let sliver = SLIVER_XY.map(|(x, y)| P3::new(x, y, 1.0 + 0.001 * (x - x0)));
    let [a, b] = level_pair(191.6, 26.26, 192.2, 26.37, SLIVER_PLATEAU);
    soup(&[a, b, sliver])
}

/// The CL points of a flat end mill of radius `r` whose facet point lies
/// on the line of the sliver past its high end, over the plateau
/// (`case_ill_g3.py`).
fn sliver_points(mesh: &TriangleMesh, r: f64) -> Vec<(f64, f64)> {
    let n = mesh.faces[2].normal;
    let nxy = (n.x * n.x + n.y * n.y).sqrt();
    let (ux, uy) = (n.x / nxy, n.y / nxy);
    let [a, b, _] = SLIVER_XY;
    let mut pts = Vec::new();
    for i in 0..40_000 {
        let tt = 1.0 + 0.04 * (f64::from(i) + 0.5) / 40_000.0;
        let (ccx, ccy) = (a.0 + tt * (b.0 - a.0), a.1 + tt * (b.1 - a.1));
        let (x, y) = (ccx + r * ux, ccy + r * uy);
        if (191.65..192.15).contains(&x) && (26.28..26.35).contains(&y) {
            pts.push((x, y));
        }
    }
    pts
}

#[test]
fn an_ill_sliver_is_never_skipped() {
    let mesh = sliver_mesh();
    let s = &mesh.faces[2];
    let [p0, p1, p2] = s.v;
    let d = (p1.y - p2.y) * (p0.x - p2.x) + (p2.x - p1.x) * (p0.y - p2.y);
    let w = (p1.y - p2.y).abs() + (p2.x - p1.x).abs() + (p2.y - p0.y).abs() + (p0.x - p2.x).abs();
    assert!(
        d.abs() >= 1e-15 && 1e-9 * w * w > d.abs(),
        "the sliver is Ill"
    );
    assert!(
        s.bbox.max.z + SLACK < SLIVER_PLATEAU,
        "the sliver top plus the slack is below the plateau"
    );
    let cutter = FlatEndmill::new(8.0, 25.0);
    // The worst point of `case_ill_g3.txt`: the copy gives these bits.
    let (wx, wy) = (192.148_582_469_776_16, 26.337_883_372_280_245);
    let want = reference(&cutter, &mesh, wx, wy);
    assert_eq!(want.z, 1.254_632_710_972_891, "the Rust port of the case");
    let mut pts = sliver_points(&mesh, 4.0);
    assert_eq!(pts.len(), 2276, "the point set of case_ill_g3.txt");
    pts.push((wx, wy));
    let above = pts
        .iter()
        .filter(|&&(x, y)| reference(&cutter, &mesh, x, y).z > SLIVER_PLATEAU)
        .count();
    assert!(above > 0, "the sliver raises the tool above the plateau");
    let index = SpatialIndex::build(&mesh, 0.25);
    assert_no_difference("ill", &differences(&cutter, &mesh, &index, &pts));
}

// ── The steep Within triangles at large coordinates ─────────────────────

/// One `Within` case of `case_within_g3.py`: the steep triangle, the CL
/// point, the plateau height and the reference value at the point.
struct SteepCase {
    name: &'static str,
    tri: [P3; 3],
    point: (f64, f64),
    plateau: f64,
    want: f64,
}

/// The index cell of the cases (mm).
const CELL: f64 = 0.5;
/// The half side of the plateau around the point (mm).
const PLATEAU_HALF: f64 = 0.2;

/// The plateau first (two level triangles around the point), then the
/// steep triangle.
fn steep_mesh(c: &SteepCase) -> TriangleMesh {
    let (x, y) = c.point;
    let h = PLATEAU_HALF;
    let [a, b] = level_pair(x - h, y - h, x + h, y + h, c.plateau);
    soup(&[a, b, c.tri])
}

fn steep_cases() -> [SteepCase; 3] {
    [
        // `case_within_g3_H100.txt`: seed 7, offset 1e3, H 100, k 9e8.
        SteepCase {
            name: "within_1e3",
            tri: [
                P3::new(999.279_809_370_911_8, 1_000.584_290_346_968_7, 0.0),
                P3::new(1000.0, 1000.0, 100.0),
                P3::new(999.222_950_550_551_4, 1_000.630_419_897_322_6, 100.0),
            ],
            point: (997.579_901_117_654_9, 998.100_283_603_342_6),
            plateau: 100.000_829_331_242_16,
            want: 100.001_558_662_484_33,
        },
        // `case_within_g3_far.txt`: seed 7, offset 1e5, H 100, k 1e6.
        SteepCase {
            name: "within_1e5",
            tri: [
                P3::new(99_999.796_722_259_02, 100_000.182_570_564_18, 0.0),
                P3::new(100_000.0, 100_000.0, 100.0),
                P3::new(99_999.223_130_200_7, 100_000.697_781_127_92, 100.0),
            ],
            point: (99_997.972_699_085_8, 99_997.788_444_782_08),
            plateau: 100.000_281_974_307_38,
            want: 100.000_463_948_614_78,
        },
        // `case_within_g3.py 7 1e6 100 9e8` (run for this sentry).
        SteepCase {
            name: "within_1e6",
            tri: [
                P3::new(999_999.279_809_371, 1_000_000.584_290_347, 0.0),
                P3::new(1_000_000.0, 1_000_000.0, 100.0),
                P3::new(999_999.222_950_550_5, 1_000_000.630_419_897_3, 100.0),
            ],
            point: (999_997.354_427_740_4, 999_998.283_210_061),
            plateau: 101.727_185_033_254_54,
            want: 103.454_270_066_509_1,
        },
    ]
}

/// The preconditions that make the case reach each skip: the facet value
/// is more than the slack above the top and above the plateau; the steep
/// triangle is not in the axis cell; each cell that holds it holds only
/// it; the plateau comes first in the query order.
fn check_steep_case(c: &SteepCase) {
    let mesh = steep_mesh(c);
    let cutter = FlatEndmill::new(6.0, 25.0);
    let (x, y) = c.point;
    let steep = &mesh.faces[2];
    let top = steep.bbox.max.z;
    assert!(
        top + SLACK < c.plateau,
        "{}: the plateau is above top + slack",
        c.name
    );
    let want = reference(&cutter, &mesh, x, y);
    assert_eq!(want.z, c.want, "{}: the Rust port of the case", c.name);
    assert!(
        want.z > c.plateau,
        "{}: the steep triangle gives the final z",
        c.name
    );
    let index = SpatialIndex::build(&mesh, CELL);
    assert!(
        !index.cell_triangles_at(x, y).contains(&2),
        "{}: the steep triangle is off the axis cell",
        c.name
    );
    let b = steep.bbox;
    let mut sy = b.min.y;
    while sy <= b.max.y {
        let mut sx = b.min.x;
        while sx <= b.max.x {
            let items = index.cell_triangles_at(sx, sy);
            if items.contains(&2) {
                assert_eq!(items, &[2], "{}: a steep cell at ({sx}, {sy})", c.name);
            }
            sx += CELL / 4.0;
        }
        sy += CELL / 4.0;
    }
    let mut order = Vec::new();
    index.query_into(x, y, cutter.radius(), &mut QueryScratch::new(), &mut order);
    let first = |i: usize| order.iter().position(|&k| k == i);
    assert!(
        first(0).is_some() && first(2).is_some() && first(0) < first(2),
        "{}: the plateau comes first in the query order: {order:?}",
        c.name
    );
    // The point, and a small lattice around it.
    let mut pts = vec![(x, y)];
    for j in -4..=4 {
        for i in -4..=4 {
            pts.push((x + 0.01 * f64::from(i), y + 0.01 * f64::from(j)));
        }
    }
    assert_no_difference(c.name, &differences(&cutter, &mesh, &index, &pts));
}

#[test]
fn a_steep_triangle_at_1e3_mm_is_never_skipped() {
    check_steep_case(&steep_cases()[0]);
}

#[test]
fn a_steep_triangle_at_1e5_mm_is_never_skipped() {
    check_steep_case(&steep_cases()[1]);
}

#[test]
fn a_steep_triangle_at_1e6_mm_is_never_skipped() {
    check_steep_case(&steep_cases()[2]);
}
