//! G-DROPFLOOR (`planning/sim_perf_2026-12-09/GEN_DROPCUTTER_DESIGN.md`):
//! the profile floor of the drop cutter skips a triangle only when it cannot
//! raise the tool. The skip is exact, so the bar is bit identity.
//!
//! 1. `point_drop_cutter` gives the same `z` bits and the same `contacted`
//!    as the oracle loop: every candidate of `SpatialIndex::query` in its
//!    order, the G3 early-out, then `drop_cutter`. The cutters are every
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
use rs_cam_core::mesh::{SpatialIndex, TriangleMesh};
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

/// The oracle: the drop loop before G-DROPFLOOR.
fn oracle(
    x: f64,
    y: f64,
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
) -> CLPoint {
    let radius = cutter.radius();
    let mut cl = CLPoint::new(x, y);
    for idx in index.query(x, y, radius) {
        let tri = &mesh.faces[idx];
        if drop_cutter_can_contact(&cl, tri, radius) {
            cutter.drop_cutter(&mut cl, tri);
        }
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
        let tri = &mesh.faces[idx];
        if drop_cutter_can_contact(&cl, tri, radius) {
            cutter.drop_cutter(&mut cl, tri);
        }
    }
    cl
}

fn assert_same(name: &str, x: f64, y: f64, got: &CLPoint, want: &CLPoint) {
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
    for (name, c) in bare_cutters().into_iter().take(5) {
        assert_eq!(c.profile_floor(), ProfileFloor::Off, "{name}: no floor");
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
