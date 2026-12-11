//! G-DROPFLOOR (`planning/sim_perf_2026-12-09/GEN_DROPCUTTER_DESIGN.md`):
//! the profile floor of the drop cutter skips a triangle only when it cannot
//! raise the tool. The skip is exact, so the bar is bit identity.
//!
//! 1. `point_drop_cutter` gives the same `z` bits and the same `contacted`
//!    as the oracle loop: every candidate of `SpatialIndex::query` in its
//!    order, each with the full body of `drop_cutter` and NO early-out
//!    (G-DROPSLACK, `planning/sim_perf_2026-12-09/DROP_SLACK_DERIVATION.md`:
//!    the oracle before 2026-12-12 kept G3, so it shared the fault of G3 on
//!    an `Ill` sliver and on a steep triangle at large coordinates). The
//!    cutters are every
//!    shape, the tapered ball at the two fixture geometries and the
//!    bit-identity geometry of `tool::tests`, and each wrapped in a
//!    `ToolDefinition`. The meshes are a bumpy surface, a 70-degree ramp
//!    and a fine wavy patch. The points are a lattice and adversarial
//!    points (a shared vertex, `r_contact` from a vertex and an edge, off
//!    the mesh, the grid corners).
//! 2. The zero cases: a peak vertex and a rim vertex at `z = 0`. On a tie
//!    at `-0.0` / `+0.0` the first writer decides the sign. The test shows
//!    that a seed-first order gives the other sign, then that
//!    `point_drop_cutter` keeps the oracle sign.
//! 3. The floor fires: on the fine patch it skips more than half of the
//!    triangles that pass G3 for the two fixture tools, read through a
//!    `ToolDefinition` (the production wrapper).

#![expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::f64::consts::FRAC_1_SQRT_2;

use rs_cam_core::compute::tool_config::ToolMaterial;
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::{QueryScratch, SpatialIndex, TriangleMesh};
use rs_cam_core::surface::dropcutter::point_drop_cutter;
use rs_cam_core::tool::{
    BallEndmill, BullNoseEndmill, CLPoint, DropEnvelope, FlatEndmill, MillingCutter, ProfileFloor,
    TaperedBallEndmill, ToolDefinition, VBitEndmill, drop_cutter_can_contact,
};

/// The tapered-ball geometries: (ball diameter, half angle deg, shaft
/// diameter). The first two are the fixture tools of
/// `planning/fixtures/rivmap100/rivmap100_tiered_finish.toml`
/// (GEN_DROPCUTTER_DESIGN §4); the third is the tool of
/// `tool::tests::drop_cutter_early_outs_are_bit_identical`.
const TAPERED: [(f64, f64, f64); 3] = [(2.0, 5.7, 6.0), (4.0, 2.9, 6.0), (2.0, 5.0, 6.0)];

fn tapered(i: usize) -> TaperedBallEndmill {
    let (b, a, s) = TAPERED[i];
    TaperedBallEndmill::new(b, a, s, 25.0).unwrap()
}

fn wrapped(cutter: Box<dyn MillingCutter>) -> ToolDefinition {
    let shank = cutter.diameter();
    ToolDefinition::new(cutter, shank, 40.0, 2, ToolMaterial::Carbide)
}

fn bare_cutters() -> Vec<(String, Box<dyn MillingCutter>)> {
    let mut v: Vec<(String, Box<dyn MillingCutter>)> = vec![
        ("flat".into(), Box::new(FlatEndmill::new(6.0, 25.0))),
        ("ball".into(), Box::new(BallEndmill::new(6.0, 25.0))),
        (
            "bullnose".into(),
            Box::new(BullNoseEndmill::new(6.0, 1.5, 25.0).unwrap()),
        ),
        (
            "vbit".into(),
            Box::new(VBitEndmill::new(12.0, 90.0, 0.0, 25.0).unwrap()),
        ),
        (
            "vbit_tip".into(),
            Box::new(VBitEndmill::new(6.0, 60.0, 0.5, 25.0).unwrap()),
        ),
    ];
    for (i, (b, a, s)) in TAPERED.iter().enumerate() {
        v.push((format!("tapered({b},{a},{s})"), Box::new(tapered(i))));
    }
    v
}

fn all_cutters() -> Vec<(String, Box<dyn MillingCutter>)> {
    let mut v = bare_cutters();
    for (name, c) in bare_cutters() {
        v.push((format!("td:{name}"), Box::new(wrapped(c))));
    }
    v
}

/// A grid mesh of `(nx + 1) x (ny + 1)` vertices over `[x0, x0 + w] x
/// [y0, y0 + h]`, two triangles per square.
fn grid_mesh(
    nx: usize,
    ny: usize,
    (x0, y0, w, h): (f64, f64, f64, f64),
    z: impl Fn(f64, f64) -> f64,
) -> TriangleMesh {
    let mut verts = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let x = x0 + w * i as f64 / nx as f64;
            let y = y0 + h * j as f64 / ny as f64;
            verts.push(P3::new(x, y, z(x, y)));
        }
    }
    let id = |i: usize, j: usize| (j * (nx + 1) + i) as u32;
    let mut tris = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            tris.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
            tris.push([id(i, j), id(i + 1, j + 1), id(i, j + 1)]);
        }
    }
    TriangleMesh::from_raw(verts, tris)
}

/// The bumpy surface of `tool::tests` (0..40 mm, +-6 mm of relief).
fn bumpy() -> TriangleMesh {
    grid_mesh(14, 14, (0.0, 0.0, 40.0, 40.0), |x, y| {
        3.0 * (x * 0.31).sin() + 3.0 * (y * 0.47).cos() + 0.5 * ((x + y) * 0.9).sin()
    })
}

/// A 70-degree ramp with a flat foot and a flat top.
fn ramp() -> TriangleMesh {
    let t = 70.0_f64.to_radians().tan();
    grid_mesh(16, 6, (0.0, 0.0, 16.0, 6.0), move |x, _| {
        ((x - 6.0).clamp(0.0, 4.0)) * t
    })
}

/// A 12 x 12 mm wavy patch at a 0.39 mm pitch (about 13 triangles per
/// mm^2), with the auto cell size.
fn patch() -> TriangleMesh {
    let n = (12.0_f64 / 0.39).round() as usize;
    grid_mesh(n, n, (0.0, 0.0, 12.0, 12.0), |x, y| {
        1.5 * (0.9 * x).sin() * (0.7 * y).cos() + 0.1 * x
    })
}

/// The body of `MillingCutter::drop_cutter` with no reject in front: the
/// facet, then three vertex and three edge drops (a facet contact skips the
/// vertices and the edges).
fn full_drop(cutter: &dyn MillingCutter, cl: &mut CLPoint, tri: &rs_cam_core::geo::Triangle) {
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

/// The oracle: every query candidate in the query order, each with
/// [`full_drop`]. No G3, no floor, no cell cut.
fn oracle(
    x: f64,
    y: f64,
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
) -> CLPoint {
    let radius = cutter.radius();
    let mut cl = CLPoint::new(x, y);
    // A fresh dedup scratch: the oracle shares no thread-local state with
    // `point_drop_cutter`, so a defect that leaves bits set in the shared
    // scratch (injection I4) cannot hide in both sides.
    let mut candidates = Vec::new();
    index.query_into(x, y, radius, &mut QueryScratch::new(), &mut candidates);
    for idx in candidates {
        full_drop(cutter, &mut cl, &mesh.faces[idx]);
    }
    cl
}

/// The wrong order: the seed (the axis cell) first, then the rest of the
/// query. It has the same maximum, but not always the same sign of a zero.
fn seed_first(
    x: f64,
    y: f64,
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
) -> CLPoint {
    let radius = cutter.radius();
    let seed = index.cell_triangles_at(x, y).to_vec();
    let mut order = seed.clone();
    order.extend(
        index
            .query(x, y, radius)
            .into_iter()
            .filter(|i| !seed.contains(i)),
    );
    let mut cl = CLPoint::new(x, y);
    for idx in order {
        full_drop(cutter, &mut cl, &mesh.faces[idx]);
    }
    cl
}

fn assert_same(name: &str, x: f64, y: f64, got: &CLPoint, want: &CLPoint) {
    assert_eq!(
        (got.x.to_bits(), got.y.to_bits()),
        (want.x.to_bits(), want.y.to_bits()),
        "{name}: x, y at ({x}, {y})"
    );
    assert_eq!(
        got.z.to_bits(),
        want.z.to_bits(),
        "{name}: z at ({x}, {y}): got {} want {}",
        got.z,
        want.z
    );
    assert_eq!(
        got.contacted, want.contacted,
        "{name}: contacted at ({x}, {y})"
    );
}

/// The lattice at `step` over the mesh box grown by 1 mm, and the
/// adversarial points.
fn points(mesh: &TriangleMesh, step: f64, r_contacts: &[f64]) -> Vec<(f64, f64)> {
    let b = mesh.bbox;
    let mut pts = Vec::new();
    let mut y = b.min.y - 1.0;
    while y <= b.max.y + 1.0 {
        let mut x = b.min.x - 1.0;
        while x <= b.max.x + 1.0 {
            pts.push((x, y));
            x += step;
        }
        y += step;
    }
    // The grid corners, the exact max edge, far off the mesh.
    pts.extend([
        (b.min.x, b.min.y),
        (b.max.x, b.max.y),
        (b.min.x - 1e-9, b.min.y - 1e-9),
        (b.max.x + 50.0, b.max.y),
        (b.min.x - 50.0, b.min.y - 50.0),
    ]);
    // Shared vertices, and points `r_contact` from a vertex (on and across
    // the edge directions) and from an edge midpoint.
    for (k, v) in mesh.vertices.iter().enumerate().step_by(7) {
        pts.push((v.x, v.y));
        for &rc in r_contacts {
            for (dx, dy) in [
                (1.0, 0.0),
                (0.0, 1.0),
                (-0.6, 0.8),
                (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
            ] {
                pts.push((v.x + rc * dx, v.y + rc * dy));
            }
            if let Some(w) = mesh.vertices.get(k + 1) {
                let (mx, my) = ((v.x + w.x) / 2.0, (v.y + w.y) / 2.0);
                pts.push((mx, my + rc));
                pts.push((mx - rc, my));
            }
        }
    }
    pts
}

/// `R cos(alpha)` of each tapered geometry (the junction radius).
fn r_contacts() -> Vec<f64> {
    TAPERED
        .iter()
        .map(|&(b, a, _)| b / 2.0 * a.to_radians().cos())
        .collect()
}

fn run_mesh(name: &str, mesh: &TriangleMesh, index: &SpatialIndex, step: f64) {
    let cutters = all_cutters();
    let pts = points(mesh, step, &r_contacts());
    for (x, y) in pts {
        for (cname, cutter) in &cutters {
            let got = point_drop_cutter(x, y, mesh, index, cutter.as_ref());
            let want = oracle(x, y, mesh, index, cutter.as_ref());
            assert_same(&format!("{name}/{cname}"), x, y, &got, &want);
        }
    }
}

#[test]
fn the_floor_keeps_every_bit_on_a_bumpy_surface() {
    let mesh = bumpy();
    run_mesh("bumpy/auto", &mesh, &SpatialIndex::build_auto(&mesh), 0.37);
    run_mesh("bumpy/1.0", &mesh, &SpatialIndex::build(&mesh, 1.0), 0.53);
}

#[test]
fn the_floor_keeps_every_bit_on_a_steep_ramp() {
    let mesh = ramp();
    run_mesh("ramp/auto", &mesh, &SpatialIndex::build_auto(&mesh), 0.23);
}

#[test]
fn the_floor_keeps_every_bit_on_a_fine_patch() {
    let mesh = patch();
    run_mesh("patch/auto", &mesh, &SpatialIndex::build_auto(&mesh), 0.41);
}

/// A peak: the apex `A = (5.25, 5.25, 0)` with four steep faces (apex as
/// `v0`, so each axis point gives `-0.0`), and last in the face list a
/// vertical fin from `A` down to lower rows (its vertex drop at `A` gives
/// `+0.0`). The oracle order visits the fin first (a lower index row).
fn peak() -> TriangleMesh {
    let verts = vec![
        P3::new(5.25, 5.25, 0.0),
        P3::new(5.5, 5.25, -0.5),
        P3::new(5.25, 5.5, -0.5),
        P3::new(5.0, 5.25, -0.5),
        P3::new(5.25, 5.0, -0.5),
        P3::new(5.25, 4.25, -0.5),
        P3::new(5.25, 3.25, -2.0),
    ];
    let tris = vec![[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1], [0, 5, 6]];
    TriangleMesh::from_raw(verts, tris)
}

/// A rim: a flat top at `z = 0` first in the face list (its ball contact
/// at the corner gives `+0.0`), then a 45-degree chamfer below the rim
/// with the rim vertex as `v0` and an upward normal (its axis point gives
/// `-0.0`; with `n.z < 0` it gives `+0.0`). The oracle
/// order visits the chamfer first (a lower index row).
fn rim() -> TriangleMesh {
    let verts = vec![
        P3::new(5.25, 5.25, 0.0),
        P3::new(6.25, 5.25, 0.0),
        P3::new(6.25, 6.25, 0.0),
        P3::new(5.25, 6.25, 0.0),
        P3::new(6.25, 4.25, -1.0),
        P3::new(5.25, 4.25, -1.0),
    ];
    let tris = vec![[0, 1, 2], [0, 2, 3], [0, 4, 1], [0, 5, 4]];
    TriangleMesh::from_raw(verts, tris)
}

#[test]
fn a_tie_at_zero_keeps_the_sign_of_the_first_writer() {
    let cases = [
        ("peak", peak(), (5.25, 5.25), 0.0_f64.to_bits()),
        ("rim", rim(), (5.25, 5.25), (-0.0_f64).to_bits()),
    ];
    for (name, mesh, (x, y), want_bits) in cases {
        let index = SpatialIndex::build(&mesh, 0.5);
        for (i, geom) in TAPERED.iter().enumerate() {
            let bare = tapered(i);
            let td = wrapped(Box::new(tapered(i)));
            let pair: [(&str, &dyn MillingCutter); 2] = [("bare", &bare), ("td", &td)];
            for (kind, cutter) in pair {
                let label = format!("{name}/{kind}/{geom:?}");
                let want = oracle(x, y, &mesh, &index, cutter);
                assert_eq!(want.z.to_bits(), want_bits, "{label}: the oracle sign");
                assert!(want.contacted, "{label}: the oracle contact");
                let wrong = seed_first(x, y, &mesh, &index, cutter);
                assert_eq!(wrong.z, want.z, "{label}: the same value");
                assert_ne!(
                    wrong.z.to_bits(),
                    want.z.to_bits(),
                    "{label}: the case must tell the orders apart"
                );
                let got = point_drop_cutter(x, y, &mesh, &index, cutter);
                assert_same(&label, x, y, &got, &want);
            }
        }
    }
}

/// The share of the G3-pass triangles that the floor skips, over a lattice
/// of the fine patch. The threshold is the drop over the seed, as in
/// `drop_over_candidates`.
fn floor_skip_share(cutter: &dyn MillingCutter, mesh: &TriangleMesh, index: &SpatialIndex) -> f64 {
    let env = DropEnvelope::of(cutter);
    let (mut pass, mut skip) = (0u64, 0u64);
    let mut y = 2.0;
    while y <= 10.0 {
        let mut x = 2.0;
        while x <= 10.0 {
            let mut probe = CLPoint::new(x, y);
            for &idx in index.cell_triangles_at(x, y) {
                let tri = &mesh.faces[idx];
                if env.can_raise(&probe, f64::NEG_INFINITY, tri) {
                    cutter.drop_cutter(&mut probe, tri);
                }
            }
            let mut cl = CLPoint::new(x, y);
            for idx in index.query(x, y, cutter.radius()) {
                let tri = &mesh.faces[idx];
                if !drop_cutter_can_contact(&cl, tri, cutter.radius()) {
                    continue;
                }
                pass += 1;
                if env.can_raise(&cl, probe.z, tri) {
                    cutter.drop_cutter(&mut cl, tri);
                } else {
                    skip += 1;
                }
            }
            x += 0.29;
        }
        y += 0.29;
    }
    skip as f64 / pass as f64
}

#[test]
fn the_floor_fires_through_the_production_wrapper() {
    let mesh = patch();
    let index = SpatialIndex::build_auto(&mesh);
    for (i, geom) in TAPERED.iter().enumerate().take(2) {
        let td = wrapped(Box::new(tapered(i)));
        assert!(
            matches!(DropEnvelope::of(&td).floor(), ProfileFloor::Line { .. }),
            "{geom:?}: a ToolDefinition forwards the floor"
        );
        let share = floor_skip_share(&td, &mesh, &index);
        assert!(
            share > 0.5,
            "{geom:?}: the floor skips {share} of the G3-pass triangles"
        );
    }
    // G-DROPCUTTER3: the flat end mill (first in the list) has the floor
    // `Zero`; the ball, the bull nose and the two V-bits have no floor.
    for (k, (name, c)) in bare_cutters().into_iter().take(5).enumerate() {
        let want = if k == 0 {
            ProfileFloor::Zero
        } else {
            ProfileFloor::Off
        };
        assert_eq!(c.profile_floor(), want, "{name}: the floor");
    }
    // The zero floor fires on the terraces, read through a `ToolDefinition`.
    let mesh = terraces();
    let index = SpatialIndex::build(&mesh, CELL);
    for d in [0.8, 3.0] {
        let td = wrapped(Box::new(FlatEndmill::new(d, 25.0)));
        assert_eq!(DropEnvelope::of(&td).floor(), ProfileFloor::Zero);
        let share = floor_skip_share(&td, &mesh, &index);
        assert!(
            share > 0.0,
            "flat({d}): the floor skips {share} of the G3-pass triangles"
        );
    }
}

#[test]
fn the_seed_is_a_subset_of_the_query() {
    for mesh in [bumpy(), ramp(), patch(), peak(), rim()] {
        for index in [
            SpatialIndex::build_auto(&mesh),
            SpatialIndex::build(&mesh, 0.5),
        ] {
            for (x, y) in points(&mesh, 0.77, &[]) {
                let q = index.query(x, y, 3.0);
                for i in index.cell_triangles_at(x, y) {
                    assert!(q.contains(i), "seed {i} not in the query at ({x}, {y})");
                }
            }
        }
    }
}

// ── G-DROPCUTTER3: the zero floor of the flat end mill and the cell cut ──
//
// `planning/sim_perf_2026-12-09/GEN_DROPCUTTER3_DESIGN.md` §4. Each case
// below compares `point_drop_cutter` with the oracle bit for bit. The
// targeted cases put an anchor triangle at the origin, so the index cells
// of `CELL` mm start at `(0, 0)`, and they assert the geometry that makes
// one injection of the design go red.

/// The cell size of the targeted cases.
const CELL: f64 = 0.5;

/// The flat end mills: three diameters (one radius below the cell, two
/// above it), bare and in a `ToolDefinition`.
fn flat_cutters() -> Vec<(String, Box<dyn MillingCutter>)> {
    let mut v: Vec<(String, Box<dyn MillingCutter>)> = Vec::new();
    for d in [0.8, 3.0, 8.0] {
        v.push((format!("flat({d})"), Box::new(FlatEndmill::new(d, 25.0))));
        v.push((
            format!("td:flat({d})"),
            Box::new(wrapped(Box::new(FlatEndmill::new(d, 25.0)))),
        ));
    }
    v
}

/// A triangle soup: each triangle has its own three vertices.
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

/// The anchor: a small triangle at the origin, low and away from the cases.
fn anchor() -> [P3; 3] {
    [
        P3::new(0.0, 0.0, -5.0),
        P3::new(0.3, 0.0, -5.0),
        P3::new(0.0, 0.3, -5.0),
    ]
}

/// A level triangle at `z`, counter-clockwise (`ccw`) or clockwise.
fn level(a: (f64, f64), b: (f64, f64), c: (f64, f64), z: f64, ccw: bool) -> [P3; 3] {
    let (pa, pb, pc) = (
        P3::new(a.0, a.1, z),
        P3::new(b.0, b.1, z),
        P3::new(c.0, c.1, z),
    );
    if ccw { [pa, pb, pc] } else { [pa, pc, pb] }
}

/// A lattice of `step` over the square of half side `half` around `(x, y)`,
/// and the centre.
fn local(x: f64, y: f64, half: f64, step: f64) -> Vec<(f64, f64)> {
    let mut pts = vec![(x, y)];
    let n = (2.0 * half / step).round() as i32;
    for j in 0..=n {
        for i in 0..=n {
            pts.push((
                x - half + f64::from(i) * step,
                y - half + f64::from(j) * step,
            ));
        }
    }
    pts
}

fn check_points(
    name: &str,
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutters: &[(String, Box<dyn MillingCutter>)],
    pts: &[(f64, f64)],
) {
    for &(x, y) in pts {
        for (cname, cutter) in cutters {
            let got = point_drop_cutter(x, y, mesh, index, cutter.as_ref());
            let want = oracle(x, y, mesh, index, cutter.as_ref());
            assert_same(&format!("{name}/{cname}"), x, y, &got, &want);
        }
    }
}

/// The drop over the triangles of one list only, in order (the HEAD loop).
fn drop_over(
    x: f64,
    y: f64,
    mesh: &TriangleMesh,
    tris: &[usize],
    cutter: &dyn MillingCutter,
) -> CLPoint {
    let mut cl = CLPoint::new(x, y);
    for &idx in tris {
        let tri = &mesh.faces[idx];
        if drop_cutter_can_contact(&cl, tri, cutter.radius()) {
            cutter.drop_cutter(&mut cl, tri);
        }
    }
    cl
}

/// Terraces: a 24 x 24 mm grid at a 1 mm pitch. Each 3 x 3 block of
/// vertices has one level (`+0.0`, `-0.0` and nonzero heights), so the
/// plateau triangles span index cells and the risers between blocks are
/// steep. One vertex is `1e-12` mm higher than its block (not level).
fn terraces() -> TriangleMesh {
    const LEVELS: [f64; 8] = [0.0, -0.0, 1.0, 2.5, -1.25, 2.5, 0.0, 1.0];
    let mut mesh = grid_mesh(24, 24, (0.0, 0.0, 24.0, 24.0), |x, y| {
        let (bi, bj) = ((x / 3.0).floor() as usize, (y / 3.0).floor() as usize);
        LEVELS[(bi * 7 + bj * 3) % 8]
    });
    let near = mesh
        .vertices
        .iter()
        .position(|v| v.x == 7.0 && v.y == 7.0)
        .unwrap();
    mesh.vertices[near].z += 1e-12;
    let (verts, tris) = (mesh.vertices.clone(), mesh.triangles.clone());
    TriangleMesh::from_raw(verts, tris)
}

#[test]
fn the_cut_keeps_every_bit_on_terraces() {
    let mesh = terraces();
    let near = mesh
        .faces
        .iter()
        .filter(|t| t.bbox.min.z != t.bbox.max.z)
        .count();
    assert!(near > 0, "terraces: risers exist");
    let mut cutters = all_cutters();
    cutters.extend(flat_cutters());
    for (label, index) in [
        ("terraces/0.5", SpatialIndex::build(&mesh, CELL)),
        ("terraces/auto", SpatialIndex::build_auto(&mesh)),
    ] {
        check_points(
            label,
            &mesh,
            &index,
            &cutters,
            &points(&mesh, 0.37, &[0.4, 1.5]),
        );
    }
}

/// G-DROPCUTTER3 fires on the terraces, for the flat cutters: the cell cut
/// skips cells (and level cells among them), and `can_raise` skips level
/// triangles that the bbox test alone keeps (`top + SLACK > threshold`).
#[test]
fn the_cut_fires_on_terraces() {
    let mesh = terraces();
    let index = SpatialIndex::build(&mesh, CELL);
    let (ox, oy) = (mesh.bbox.min.x, mesh.bbox.min.y);
    for (name, c) in flat_cutters() {
        let env = DropEnvelope::of(&*c);
        let r = c.radius();
        let (mut cells, mut cut, mut level_cut, mut level_skip) = (0u64, 0u64, 0u64, 0u64);
        for (x, y) in points(&mesh, 0.37, &[]) {
            let mut probe = CLPoint::new(x, y);
            for &idx in index.cell_triangles_at(x, y) {
                if env.can_raise(&probe, f64::NEG_INFINITY, &mesh.faces[idx]) {
                    c.drop_cutter(&mut probe, &mesh.faces[idx]);
                }
            }
            let Some(rule) = env.cell_cut(probe.z) else {
                continue;
            };
            // The cell centres of the query rectangle (the grid origin is
            // the mesh bbox minimum).
            let (i0, i1) = (((x - r - ox) / CELL).floor(), ((x + r - ox) / CELL).floor());
            let (j0, j1) = (((y - r - oy) / CELL).floor(), ((y + r - oy) / CELL).floor());
            let axis = (((x - ox) / CELL).floor(), ((y - oy) / CELL).floor());
            let mut j = j0;
            while j <= j1 {
                let mut i = i0;
                while i <= i1 {
                    let centre = (ox + (i + 0.5) * CELL, oy + (j + 0.5) * CELL);
                    if let Some(top) = index.cell_top_at(centre.0, centre.1)
                        && (i, j) != axis
                    {
                        cells += 1;
                        if rule.skips(top) {
                            cut += 1;
                            if top.all_level && top.top + 1e-4 > probe.z {
                                level_cut += 1;
                            }
                        }
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
            let cl = CLPoint::new(x, y);
            for idx in index.query(x, y, r) {
                let tri = &mesh.faces[idx];
                if tri.is_level()
                    && drop_cutter_can_contact(&cl, tri, r)
                    && tri.bbox.max.z + 1e-4 > probe.z
                    && !env.can_raise(&cl, probe.z, tri)
                {
                    level_skip += 1;
                }
            }
        }
        assert!(
            cut > 0 && cut < cells,
            "{name}: the cut skips {cut} of {cells} cells"
        );
        assert!(
            level_cut > 0,
            "{name}: {level_cut} cells skipped by the level rule only"
        );
        assert!(
            level_skip > 0,
            "{name}: {level_skip} level triangles skipped by P2 only"
        );
    }
}

/// The level tie (I1, I3, I4). The witness `W` is level at `z = 2`, it is
/// the only triangle at that height, it covers `P` and it lies in the axis
/// cell of `P` and in the cell below it (earlier in the cell-major order).
/// Level triangles at `z = 1` fill the cells around.
fn level_tie() -> (TriangleMesh, (f64, f64)) {
    let p = (40.25, 40.25);
    let mesh = soup(&[
        anchor(),
        level((38.6, 38.6), (39.9, 38.6), (38.6, 39.9), 1.0, true),
        level((40.05, 39.8), (40.45, 39.8), (40.25, 40.45), 2.0, true),
        level((40.6, 40.6), (41.9, 40.6), (41.9, 41.9), 1.0, true),
        level((40.6, 39.1), (41.9, 39.1), (41.9, 39.9), 1.0, false),
    ]);
    (mesh, p)
}

#[test]
fn a_level_tie_keeps_its_witness() {
    let (mesh, (px, py)) = level_tie();
    let index = SpatialIndex::build(&mesh, CELL);
    assert!(
        index.cell_triangles_at(px, py).contains(&2),
        "W in the axis cell"
    );
    assert!(
        index.cell_triangles_at(px, py - CELL).contains(&2),
        "W in the cell below the axis cell"
    );
    for (cname, cutter) in flat_cutters().iter().take(4) {
        let want = oracle(px, py, &mesh, &index, cutter.as_ref());
        assert_eq!(want.z, 2.0, "{cname}: W gives the final z");
    }
    check_points(
        "level_tie",
        &mesh,
        &index,
        &flat_cutters(),
        &local(px, py, 1.0, 0.1),
    );
}

/// The zero tie (I2). The axis cell of `P` holds a level triangle `A` at
/// `+0.0` that covers `P`; the cell below holds a level triangle `B` at
/// `-0.0` within the reach of the tool. `B` writes first in the oracle.
/// The case runs for both orientations of `A`; at least one of them gives
/// a zero of the other sign over the axis cell alone.
fn zero_tie(ccw: bool) -> (TriangleMesh, (f64, f64)) {
    let p = (20.25, 20.25);
    let mesh = soup(&[
        anchor(),
        level((19.9, 19.6), (20.6, 19.6), (20.25, 19.9), -0.0, true),
        level((20.05, 20.05), (20.45, 20.05), (20.25, 20.45), 0.0, ccw),
    ]);
    (mesh, p)
}

#[test]
fn a_zero_tie_keeps_the_sign_of_the_first_writer() {
    let mut told_apart = 0;
    for ccw in [true, false] {
        let (mesh, (px, py)) = zero_tie(ccw);
        let index = SpatialIndex::build(&mesh, CELL);
        for (cname, cutter) in flat_cutters().iter().take(4) {
            let want = oracle(px, py, &mesh, &index, cutter.as_ref());
            assert_eq!(want.z, 0.0, "{cname}: the oracle value");
            let axis = drop_over(
                px,
                py,
                &mesh,
                index.cell_triangles_at(px, py),
                cutter.as_ref(),
            );
            assert_eq!(axis.z, 0.0, "{cname}: the axis cell value");
            if axis.z.to_bits() != want.z.to_bits() {
                told_apart += 1;
            }
        }
        check_points(
            &format!("zero_tie/{ccw}"),
            &mesh,
            &index,
            &flat_cutters(),
            &local(px, py, 1.0, 0.1),
        );
    }
    assert!(told_apart > 0, "the case must tell the signs apart");
}

/// A riser (I6). The axis cell of `P` holds a level plateau at `z = 1`; a
/// steep triangle from `z = 0` to `z = 3` lies alone in other cells, and
/// its top vertex is within the reach of the tool.
fn riser() -> (TriangleMesh, (f64, f64)) {
    let p = (30.25, 30.25);
    let mesh = soup(&[
        anchor(),
        level((30.05, 30.05), (30.45, 30.05), (30.25, 30.45), 1.0, true),
        [
            P3::new(31.2, 30.0, 0.0),
            P3::new(31.2, 30.45, 0.0),
            P3::new(31.45, 30.25, 3.0),
        ],
    ]);
    (mesh, p)
}

#[test]
fn a_riser_keeps_its_top() {
    let (mesh, (px, py)) = riser();
    let index = SpatialIndex::build(&mesh, CELL);
    for (cname, cutter) in flat_cutters().iter().skip(2).take(2) {
        let want = oracle(px, py, &mesh, &index, cutter.as_ref());
        assert_eq!(want.z, 3.0, "{cname}: the riser top gives the final z");
    }
    check_points(
        "riser",
        &mesh,
        &index,
        &flat_cutters(),
        &local(px, py, 1.0, 0.1),
    );
}

/// Bad level triangles (I5): a hand-built triangle with level vertices at
/// `z = 1.5` and a normal tilted by `5e-5` (its facet value is above 1.5,
/// by less than `DROP_CONTACT_SLACK_MM`), alone in cells left of `P`; a
/// level plateau at `z = 1.5` in the axis cell of `P`; and away from them,
/// level triangles with a NaN, an `inf` and a `-inf` z.
fn bad_level() -> (TriangleMesh, (f64, f64)) {
    let p = (10.1, 10.1);
    let nan = f64::NAN;
    let mut mesh = soup(&[
        anchor(),
        level((9.8, 9.8), (10.4, 9.8), (10.1, 10.45), 1.5, true),
        level((9.4, 10.1), (8.0, 9.6), (8.0, 10.6), 1.5, true),
        [
            P3::new(15.0, 15.0, nan),
            P3::new(15.4, 15.0, 2.0),
            P3::new(15.0, 15.4, 2.0),
        ],
        level(
            (25.0, 25.0),
            (25.4, 25.0),
            (25.0, 25.4),
            f64::INFINITY,
            true,
        ),
        level(
            (20.0, 25.0),
            (20.4, 25.0),
            (20.0, 25.4),
            f64::NEG_INFINITY,
            true,
        ),
    ]);
    // An in-place write of a `pub` field, on purpose: it builds the defect
    // that `Triangle::is_level` guards (I5). The private flag of
    // `Triangle::drop_slack_holds` keeps the value of `Triangle::new` (true
    // for the level normal), so this triangle still reaches the `is_level`
    // test. The derivation of the flag does not cover a hand normal.
    let s = 5e-5_f64;
    mesh.faces[2].normal = rs_cam_core::geo::V3::new(s, 0.0, (1.0 - s * s).sqrt());
    (mesh, p)
}

#[test]
fn a_bad_level_triangle_is_evaluated() {
    let (mesh, (px, py)) = bad_level();
    let index = SpatialIndex::build(&mesh, CELL);
    assert!(
        !index.cell_triangles_at(px, py).contains(&2),
        "the tilted triangle is off the axis"
    );
    for (cname, cutter) in flat_cutters().iter().skip(2).take(2) {
        let want = oracle(px, py, &mesh, &index, cutter.as_ref());
        assert!(
            want.z > 1.5 && want.z < 1.5 + 1e-4,
            "{cname}: the tilted facet gives the final z, got {}",
            want.z
        );
    }
    let mut pts = local(px, py, 1.0, 0.1);
    pts.extend(local(15.1, 15.1, 1.0, 0.1));
    pts.extend(local(22.6, 25.2, 3.0, 0.3));
    check_points("bad_level", &mesh, &index, &flat_cutters(), &pts);
}

/// The ill-conditioned sliver of the W1 sentry
/// (`an_off_grid_query_reads_no_band_perf5.rs`), sloped:
/// `z = 1 + 0.001 (x - x0)`. Its computed plane extrapolates above its own
/// `bbox.max.z + DROP_CONTACT_SLACK_MM` past its high end, where
/// `contains_point_xy` still accepts a point. A level plateau at
/// `z = 1.22` (above the sliver top, below the extrapolated value) covers
/// the CL points, in index rows above the sliver (I7, I8).
const SLIVER_XY: [(f64, f64); 3] = [
    (0.590_660_442_595_780_2, 0.378_407_641_407_748_3),
    (192.838_743_350_394_05, 25.898_516_419_502_183),
    (61.407_613_879_456_15, 8.451_597_468_769_219),
];
const SLIVER_PLATEAU: f64 = 1.22;
const SLIVER_CELL: f64 = 0.25;

fn sliver() -> TriangleMesh {
    let x0 = SLIVER_XY[0].0;
    let v = SLIVER_XY.map(|(x, y)| P3::new(x, y, 1.0 + 0.001 * (x - x0)));
    soup(&[
        v,
        level(
            (191.6, 26.26),
            (192.2, 26.26),
            (192.2, 26.37),
            SLIVER_PLATEAU,
            true,
        ),
        level(
            (191.6, 26.26),
            (192.2, 26.37),
            (191.6, 26.37),
            SLIVER_PLATEAU,
            true,
        ),
    ])
}

/// The CL points of a flat end mill of radius `r` whose facet contact point
/// lies on the line of the sliver past its high end, over the plateau.
fn sliver_points(mesh: &TriangleMesh, r: f64) -> Vec<(f64, f64)> {
    let t = &mesh.faces[0];
    let nxy = (t.normal.x * t.normal.x + t.normal.y * t.normal.y).sqrt();
    let (ux, uy) = (t.normal.x / nxy, t.normal.y / nxy);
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
fn an_ill_sliver_is_evaluated_above_the_threshold() {
    let mesh = sliver();
    let t = &mesh.faces[0];
    let [p0, p1, p2] = t.v;
    let d = (p1.y - p2.y) * (p0.x - p2.x) + (p2.x - p1.x) * (p0.y - p2.y);
    let w = (p1.y - p2.y).abs() + (p2.x - p1.x).abs() + (p2.y - p0.y).abs() + (p0.x - p2.x).abs();
    assert!(
        d.abs() >= 1e-15 && 1e-9 * w * w > d.abs(),
        "the sliver is Ill"
    );
    assert!(
        t.bbox.max.z + 1e-4 < SLIVER_PLATEAU,
        "the sliver top is below the plateau"
    );
    let index = SpatialIndex::build(&mesh, SLIVER_CELL);
    let cutters: Vec<(String, Box<dyn MillingCutter>)> = flat_cutters()
        .into_iter()
        .filter(|(n, _)| n.ends_with("(8)"))
        .collect();
    assert_eq!(cutters.len(), 2);
    let pts = sliver_points(&mesh, 4.0);
    let mut above = 0;
    for &(x, y) in &pts {
        assert!(
            !index.cell_triangles_at(x, y).contains(&0),
            "the sliver is off the axis"
        );
        let want = oracle(x, y, &mesh, &index, cutters[0].1.as_ref());
        if want.z > SLIVER_PLATEAU {
            above += 1;
        }
    }
    assert!(
        above > 0,
        "the sliver must raise the tool above the plateau ({} points)",
        pts.len()
    );
    check_points("sliver", &mesh, &index, &cutters, &pts);
}

// ── G-DROPSLACK: large coordinates, steep triangles, slivers ────────────
//
// `planning/sim_perf_2026-12-09/DROP_SLACK_DERIVATION.md` §4. At 1e3, 1e5
// and 1e6 mm: a wavy grid, a level plateau over the point `P`, the steep
// `Within` triangle of the counter case (its plane value is above its top
// by more than the slack, and above the plateau), and the W1 sliver moved
// to the offset. Every cutter, against the no-early-out oracle.

/// One far case: the steep triangle, the point and the plateau height of
/// `the_drop_slack_covers_each_skipped_triangle_g_dropslack.rs`.
struct FarCase {
    name: &'static str,
    steep: [P3; 3],
    point: (f64, f64),
    plateau: f64,
}

fn far_cases() -> [FarCase; 3] {
    [
        FarCase {
            name: "far_1e3",
            steep: [
                P3::new(999.279_809_370_911_8, 1_000.584_290_346_968_7, 0.0),
                P3::new(1000.0, 1000.0, 100.0),
                P3::new(999.222_950_550_551_4, 1_000.630_419_897_322_6, 100.0),
            ],
            point: (997.579_901_117_654_9, 998.100_283_603_342_6),
            plateau: 100.000_829_331_242_16,
        },
        FarCase {
            name: "far_1e5",
            steep: [
                P3::new(99_999.796_722_259_02, 100_000.182_570_564_18, 0.0),
                P3::new(100_000.0, 100_000.0, 100.0),
                P3::new(99_999.223_130_200_7, 100_000.697_781_127_92, 100.0),
            ],
            point: (99_997.972_699_085_8, 99_997.788_444_782_08),
            plateau: 100.000_281_974_307_38,
        },
        FarCase {
            name: "far_1e6",
            steep: [
                P3::new(999_999.279_809_371, 1_000_000.584_290_347, 0.0),
                P3::new(1_000_000.0, 1_000_000.0, 100.0),
                P3::new(999_999.222_950_550_5, 1_000_000.630_419_897_3, 100.0),
            ],
            point: (999_997.354_427_740_4, 999_998.283_210_061),
            plateau: 101.727_185_033_254_54,
        },
    ]
}

/// The mesh of a far case and the index of its steep triangle and of its
/// sliver: the grid first, then the plateau, the steep triangle and the
/// sliver.
fn far_mesh(c: &FarCase) -> (TriangleMesh, usize, usize) {
    let (px, py) = c.point;
    let grid = grid_mesh(8, 8, (px - 6.0, py - 2.0, 4.0, 4.0), |x, y| {
        99.0 + 0.5 * ((x - px) * 1.3).sin() * ((y - py) * 0.9).cos()
    });
    let mut tris: Vec<[P3; 3]> = grid.faces.iter().map(|t| t.v).collect();
    let h = 0.2;
    tris.push(level(
        (px - h, py - h),
        (px + h, py - h),
        (px + h, py + h),
        c.plateau,
        true,
    ));
    tris.push(level(
        (px - h, py - h),
        (px + h, py + h),
        (px - h, py + h),
        c.plateau,
        true,
    ));
    let steep = tris.len();
    tris.push(c.steep);
    let sliver = tris.len();
    let [a, ..] = SLIVER_XY;
    tris.push(
        SLIVER_XY.map(|(x, y)| P3::new(px - 190.0 + x, py - 30.0 + y, 99.0 + 0.001 * (x - a.0))),
    );
    (soup(&tris), steep, sliver)
}

#[test]
fn the_skips_keep_every_bit_at_large_coordinates() {
    let mut cutters = all_cutters();
    cutters.extend(flat_cutters());
    for c in far_cases() {
        let (mesh, steep, sliver) = far_mesh(&c);
        let (px, py) = c.point;
        let index = SpatialIndex::build(&mesh, CELL);
        let want = oracle(px, py, &mesh, &index, cutters[0].1.as_ref());
        assert!(
            want.z > c.plateau,
            "{}: the steep triangle raises the flat(6) above the plateau, got {}",
            c.name,
            want.z
        );
        let s = &mesh.faces[sliver].v;
        let mut pts = local(px, py, 0.5, 0.05);
        pts.extend(local(px - 4.0, py, 2.5, 0.37));
        pts.extend(local(s[1].x + 2.0, s[1].y, 1.5, 0.25));
        check_points(c.name, &mesh, &index, &cutters, &pts);
        // After the bit check, so that an injection shows its bit
        // difference first.
        assert!(
            !mesh.faces[steep].drop_slack_holds(),
            "{}: the steep triangle is not covered by the slack",
            c.name
        );
        assert!(
            !mesh.faces[sliver].drop_slack_holds(),
            "{}: the sliver is not covered by the slack",
            c.name
        );
    }
}
