//! Geometry primitives and type aliases.

use nalgebra::{Const, DefaultAllocator, Point, allocator::Allocator};
pub use nalgebra::{Point2, Point3, Vector2, Vector3};

/// 2D point alias
pub type P2 = Point2<f64>;
/// 3D point alias
pub type P3 = Point3<f64>;
/// 2D vector alias
///
/// **Test door.** The harnesses under `crates/rs_cam_core/tests` are the
/// only callers. No production path reads it.
pub type V2 = Vector2<f64>;
/// 3D vector alias
pub type V3 = Vector3<f64>;

/// Axis-aligned bounding box in 3D.
#[derive(Debug, Clone, Copy)]
pub struct BoundingBox3 {
    pub min: P3,
    pub max: P3,
}

impl BoundingBox3 {
    pub fn empty() -> Self {
        Self {
            min: P3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            max: P3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }

    pub fn from_points(points: impl IntoIterator<Item = P3>) -> Self {
        let mut bb = Self::empty();
        for p in points {
            bb.expand_to(p);
        }
        bb
    }

    pub fn expand_to(&mut self, p: P3) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.min.z = self.min.z.min(p.z);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
        self.max.z = self.max.z.max(p.z);
    }

    pub fn expand_by(&self, margin: f64) -> Self {
        Self {
            min: P3::new(
                self.min.x - margin,
                self.min.y - margin,
                self.min.z - margin,
            ),
            max: P3::new(
                self.max.x + margin,
                self.max.y + margin,
                self.max.z + margin,
            ),
        }
    }

    pub fn center(&self) -> P3 {
        P3::new(
            (self.min.x + self.max.x) * 0.5,
            (self.min.y + self.max.y) * 0.5,
            (self.min.z + self.max.z) * 0.5,
        )
    }

    /// Test whether a point lies inside (or on the boundary of) this AABB.
    pub fn contains_point(&self, p: &P3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    /// Distance from an arbitrary XY point (typically this box's own center)
    /// to the farthest of the box's four XY corners. Shared by the radial and
    /// spiral finishing passes to size their outward sweep so it clears every
    /// corner of the stock footprint.
    pub fn max_corner_distance_xy(&self, cx: f64, cy: f64) -> f64 {
        let corners = [
            (self.min.x, self.min.y),
            (self.max.x, self.min.y),
            (self.max.x, self.max.y),
            (self.min.x, self.max.y),
        ];
        corners
            .iter()
            .map(|(x, y)| {
                let dx = x - cx;
                let dy = y - cy;
                (dx * dx + dy * dy).sqrt()
            })
            .fold(0.0_f64, f64::max)
    }

    /// Ray-AABB intersection using the slab method (Kay/Kajiya).
    /// Returns the parametric `t` of the nearest intersection (entry point),
    /// or `None` if the ray misses. A hit at `t >= 0` means the intersection
    /// is in front of the ray origin.
    pub fn ray_intersect(&self, origin: &P3, dir: &V3) -> Option<f64> {
        let mut t_min = f64::NEG_INFINITY;
        let mut t_max = f64::INFINITY;

        for axis in 0..3 {
            let o = origin[axis];
            let d = dir[axis];
            let lo = self.min[axis];
            let hi = self.max[axis];

            if d.abs() < 1e-12 {
                // Ray is parallel to this slab — miss if origin outside
                if o < lo || o > hi {
                    return None;
                }
            } else {
                let inv_d = 1.0 / d;
                let mut t0 = (lo - o) * inv_d;
                let mut t1 = (hi - o) * inv_d;
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                }
                t_min = t_min.max(t0);
                t_max = t_max.min(t1);
                if t_min > t_max {
                    return None;
                }
            }
        }

        // Return the entry t if it's in front, otherwise the exit t
        if t_min >= 0.0 {
            Some(t_min)
        } else if t_max >= 0.0 {
            Some(t_max) // origin inside box
        } else {
            None // box is behind the ray
        }
    }
}

/// The barycentric tolerance of `Triangle::ray_intersect`. The same value
/// is the floor of `|det|` below which the test calls the ray parallel.
/// The pick BVH (`mesh::bvh`) derives its box pad from it, so the two
/// cannot drift.
pub const RAY_BARY_EPS: f64 = 1e-10;

/// Slack that the drop cutter skips add to their rejects, in mm: the Z
/// reject and the XY reject of `tool::drop_cutter_can_contact` (G3), the
/// floor test of `tool::DropEnvelope::can_raise` and `tool::CellCut::skips`.
/// Not cosmetic: without it the early-out is not exact.
///
/// The skips are exact only for a triangle whose
/// [`Triangle::drop_slack_holds`] is true (G-DROPSLACK,
/// `planning/sim_perf_2026-12-09/DROP_SLACK_DERIVATION.md` §2.1): each
/// value that the triangle can write is at most `bbox.max.z + SLACK / 2`,
/// and each contact point is at most `SLACK / 2` outside its XY box. The
/// other half holds the rounding of the comparisons and of the `Line`
/// floor. For any other triangle the skips evaluate it.
///
/// Every `edge_drop` accepts an edge parameter in `-1e-8..=1.0 + 1e-8` and
/// evaluates the edge at it, so a contact can land up to `1e-8` of the edge
/// span outside the box, laterally and in Z. The Z part occurs often: a
/// flat cutter's `vertex_drop` sets `cl.z` to exactly a vertex height, and
/// each triangle that shares the vertex then has `bbox.max.z == cl.z`. An
/// unpadded `bbox.max.z <= cl.z` skips it, while the full drop lets the
/// `1 + 1e-8` overshoot raise `cl.z` by `1e-8 dz`
/// (`finish_resolution_policy_pr3::steep_shallow_fingerprint` caught it).
///
/// The edge part alone covers a Z or XY span up to
/// `(SLACK / 2) / 1e-8 = 5e3` mm, and `1e-4 / 1e-8 = 1e4` mm (10 m) for the
/// whole slack. An older text said 10 km; that was wrong by 1e3.
pub(crate) const DROP_CONTACT_SLACK_MM: f64 = 1e-4;

/// Where `Triangle::contains_point_xy` can accept a point for one triangle.
/// [`point_acceptance`] gives it; the proof is the one of `mesh::PointReach`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PointAcceptance {
    /// `|D| < 1e-15`: the predicate accepts no point.
    Never,
    /// The triangle fails the safe condition `1e-9 * W^2 <= |D|` (a sliver,
    /// or a NaN or very large value). No bound holds: it can accept a point
    /// millimetres outside its box.
    Ill,
    /// An accepted point is at most `margin` (mm) outside the triangle's XY
    /// box, on each axis: `margin = 1e-5 * W + 1e-12 * size`.
    Within { margin: f64 },
}

/// The determinant `D` of `Triangle::contains_point_xy` and the width sum
/// `W` of `mesh::PointReach`, for the vertices `v`. The same expression as
/// `contains_point_xy`, so the same value.
#[inline]
fn acceptance_terms(v: &[P3; 3]) -> (f64, f64) {
    let [p0, p1, p2] = v;
    let (x0, y0, x1, y1, x2, y2) = (p0.x, p0.y, p1.x, p1.y, p2.x, p2.y);
    let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
    let w = (y1 - y2).abs() + (x2 - x1).abs() + (y2 - y0).abs() + (x0 - x2).abs();
    (denom, w)
}

/// The acceptance class of the vertices `v`: the one body of
/// [`point_acceptance`] and of [`drop_slack_holds_of`].
#[inline]
fn acceptance_of(v: &[P3; 3]) -> PointAcceptance {
    let (denom, w) = acceptance_terms(v);
    if denom.abs() < 1e-15 {
        return PointAcceptance::Never;
    }
    // A NaN fails this test, so a NaN triangle is `Ill`.
    let safe = 1e-9 * w * w <= denom.abs();
    if !safe {
        return PointAcceptance::Ill;
    }
    let [p0, p1, p2] = v;
    let size = p0.x.abs() + p1.x.abs() + p2.x.abs() + p0.y.abs() + p1.y.abs() + p2.y.abs();
    PointAcceptance::Within {
        margin: 1e-5 * w + 1e-12 * size,
    }
}

/// THE owner of the acceptance margin of `Triangle::contains_point_xy`
/// (the proof is on `mesh::PointReach`). `PointReach::of` and the drop
/// floor (`tool::DropEnvelope::can_raise`) read it.
#[inline]
pub(crate) fn point_acceptance(face: &Triangle) -> PointAcceptance {
    acceptance_of(&face.v)
}

/// THE rule of G-DROPSLACK (`DROP_SLACK_DERIVATION.md` §2.1): true if each
/// value that the drop cutter can write for the triangle is at most
/// `bbox.max.z + SLACK / 2`, and each contact point is at most `SLACK / 2`
/// outside its XY box (`SLACK` = [`DROP_CONTACT_SLACK_MM`]). False means
/// "always evaluate"; a false `false` only costs speed.
///
/// `normal` must be the normal that [`Triangle::new`] computes from `v`:
/// the operation count below assumes it.
///
/// Notation: `u = f64::EPSILON / 2` (unit roundoff), `D` and `W` of
/// [`acceptance_terms`], `k = W^2 / |D|`, `q = 2 u k`, `dz` = Z range,
/// `e` = max(X range, Y range), `zabs` = max |z|, `M` = max |x|, |y| of the
/// vertices `+ 1e-5 W` (the acceptance margin; its `1e-12 size` part is
/// at most `6e-12 M` and the reserve of `C2` holds it).
///
/// ```text
/// L_tri       = 1e-8 + 4 q
/// pad_z       = (2 L_tri + 1e-8 + C1 u k) dz
///               + C2 u (2 (|nx| + |ny|) M + |nz| |z0|) / |nz| + 8 u zabs
/// pad_xy      = (2 L_tri + 1e-8) e + 1.01 q W + 8 u M + 1e-10
/// pad_z_edge  = 1e-8 dz + 8 u zabs
/// pad_xy_edge = 1e-8 e + 8 u M + 1e-10
/// ```
///
/// - `Never`, or `Within` with `|nz| < 1e-12` (each `facet_drop` returns at
///   `|nz| < 1e-12`, so no facet value): the edge pads.
/// - `Within` with a finite margin and `|nz| >= 1e-12`: the facet pads.
/// - `Ill`, a NaN or an infinite value: false.
///
/// The operation count (first order in `u`; `gamma_n = n u / (1 - n u)`):
///
/// - `C2` (the cancellation of `Triangle::z_at_xy`). `d = -(nx x0 + ny y0 +
///   nz z0)` takes 3 products and 2 additions; the value `-(nx x + ny y +
///   d) / nz` takes 2 products, 2 additions and 1 division. `nx x0` and
///   `ny y0` pass through 4 roundings (product, 2 additions in `d`, the
///   last addition); `nz z0`, `nx x` and `ny y` pass through 3. So the sum
///   has an error of at most
///   `u (4 |nx x0| + 4 |ny y0| + 3 |nz z0| + 3 |nx x| + 3 |ny y|) / |nz|`.
///   The division adds `u |value|`, which `8 u zabs`
///   holds. The normal components each carry a relative error `u` from the
///   last division by the norm; against the exact normal this moves the
///   value by
///   `u (|nx| |x - x0| + |ny| |y - y0|) / |nz| <= 2 u (|nx| + |ny|) M / |nz|`.
///   The total coefficient of `(|nx| + |ny|) M / |nz|` is
///   `4 + 3 + 4 = 11 <= 2 C2 = 16`, and that of `|z0|` is `3 <= C2 = 8`.
/// - `C1` (the tilt of the computed normal). Each edge component `v_i - v_0`
///   has a relative error `u`. A cross term `a b - c d` takes 2 products and
///   1 subtraction: with the edge errors, each part sees 4 roundings. With
///   `W_x = |x2 - x1| + |x0 - x2|`, `W_y = |y1 - y2| + |y2 - y0|`: the error
///   of `nx` and `ny` is at most `8 u W_y dz` and `8 u W_x dz`, and that of
///   `nz` is at most `4 u * 2 W_x W_y <= 2 u W^2`, a relative error
///   `<= 2 u k`. The `nx`, `ny` errors times a distance `<= W_x` or `W_y`
///   in the box, over `|nz| = |D|`, give `<= 16 u W_x W_y dz / |D| <= 4 u k
///   dz`; the `nz` error gives `2 u k dz`. The total is `6 u k dz <= C1 u k
///   dz` with `C1 = 8`. The norm and the division scale all three
///   components by one factor and do not tilt the plane.
///
/// Both counts are below 8, so `C1 = C2 = 8` of the design holds, with a
/// reserve for the second-order terms.
fn drop_slack_holds_of(v: &[P3; 3], normal: &V3) -> bool {
    const C1: f64 = 8.0;
    const C2: f64 = 8.0;
    let limit = DROP_CONTACT_SLACK_MM / 2.0;
    let u = f64::EPSILON / 2.0;
    let finite = v
        .iter()
        .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
        && normal.iter().all(|c| c.is_finite());
    if !finite {
        return false;
    }
    let (denom, w) = acceptance_terms(v);
    let lo = |f: fn(&P3) -> f64| v.iter().map(f).fold(f64::INFINITY, f64::min);
    let hi = |f: fn(&P3) -> f64| v.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let dz = hi(|p| p.z) - lo(|p| p.z);
    let e = (hi(|p| p.x) - lo(|p| p.x)).max(hi(|p| p.y) - lo(|p| p.y));
    let zabs = hi(|p| p.z.abs());
    let m = hi(|p| p.x.abs().max(p.y.abs())) + 1e-5 * w;
    let pad_z_edge = 1e-8 * dz + 8.0 * u * zabs;
    let pad_xy_edge = 1e-8 * e + 8.0 * u * m + 1e-10;
    let edge_holds = pad_z_edge <= limit && pad_xy_edge <= limit;
    let nz = normal.z.abs();
    match acceptance_of(v) {
        PointAcceptance::Ill => false,
        PointAcceptance::Never => edge_holds,
        PointAcceptance::Within { .. } if nz < 1e-12 => edge_holds,
        PointAcceptance::Within { margin } => {
            if !margin.is_finite() {
                return false;
            }
            let k = w * w / denom.abs();
            let q = 2.0 * u * k;
            let l_tri = 1e-8 + 4.0 * q;
            let cancel =
                C2 * u * (2.0 * (normal.x.abs() + normal.y.abs()) * m + nz * v[0].z.abs()) / nz;
            let pad_z = (2.0 * l_tri + 1e-8 + C1 * u * k) * dz + cancel + 8.0 * u * zabs;
            let pad_xy = (2.0 * l_tri + 1e-8) * e + 1.01 * q * w + 8.0 * u * m + 1e-10;
            edge_holds && pad_z <= limit && pad_xy <= limit
        }
    }
}

/// A triangle in 3D space with precomputed normal.
///
/// The fields `v`, `normal` and `bbox` are `pub` for the readers. Do not
/// write one in place; build a new triangle with [`Self::new`]. The private
/// flag of [`Self::drop_slack_holds`] forces every construction through
/// `new`, but it cannot see a later write.
#[derive(Debug, Clone)]
pub struct Triangle {
    pub v: [P3; 3],
    pub normal: V3,
    pub bbox: BoundingBox3,
    /// [`drop_slack_holds_of`] of `v` and `normal`, set by [`Self::new`].
    slack_holds: bool,
}

impl Triangle {
    pub fn new(v0: P3, v1: P3, v2: P3) -> Self {
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let normal = e1.cross(&e2);
        let len = normal.norm();
        let normal = if len > 1e-15 {
            normal / len
        } else {
            V3::new(0.0, 0.0, 1.0)
        };
        let bbox = BoundingBox3::from_points([v0, v1, v2]);
        let v = [v0, v1, v2];
        let slack_holds = drop_slack_holds_of(&v, &normal);
        Self {
            v,
            normal,
            bbox,
            slack_holds,
        }
    }

    /// True if the drop cutter skips may skip this triangle: each value
    /// that it can write is at most `bbox.max.z + SLACK / 2` and each
    /// contact point is at most `SLACK / 2` outside its XY box
    /// (`DROP_CONTACT_SLACK_MM`, the rule on `drop_slack_holds_of`).
    /// False for an `Ill` sliver, for a steep triangle at large
    /// coordinates, and for a NaN or an infinite value. G3, `can_raise` and
    /// `CellCut` read it. Do not write a `pub` field of a `Triangle` in
    /// place; build a new one.
    #[inline]
    #[must_use]
    pub fn drop_slack_holds(&self) -> bool {
        self.slack_holds
    }

    /// THE level rule (G-DROPCUTTER3,
    /// `planning/sim_perf_2026-12-09/GEN_DROPCUTTER3_DESIGN.md` §2.2): the
    /// three vertex z values are equal and finite, and the normal is
    /// `(±0, ±0, ±1)`.
    ///
    /// The test reads the vertex z values, not the box: `BoundingBox3`
    /// ignores a NaN, so a NaN z and two equal z values give a level box.
    /// The normal test guards a triangle built without [`Self::new`] (the
    /// fields are public). For a triangle from `new` with equal finite z
    /// values the normal is exactly `(±0, ±0, ±1)`: the cross product has
    /// exact zero x and y, and `sqrt(c * c) = |c|`. A false `false` only
    /// costs speed: the drop cutter evaluates the triangle.
    #[inline]
    #[must_use]
    pub fn is_level(&self) -> bool {
        let [a, b, c] = &self.v;
        a.z == b.z
            && b.z == c.z
            && a.z.is_finite()
            && self.normal.x == 0.0
            && self.normal.y == 0.0
            && self.normal.z.abs() == 1.0
    }

    /// Check if point (x,y) projected onto the triangle plane lands inside the triangle.
    /// Uses barycentric coordinates.
    #[inline]
    pub fn contains_point_xy(&self, px: f64, py: f64) -> bool {
        let (x0, y0) = (self.v[0].x, self.v[0].y);
        let (x1, y1) = (self.v[1].x, self.v[1].y);
        let (x2, y2) = (self.v[2].x, self.v[2].y);

        let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
        if denom.abs() < 1e-15 {
            return false;
        }

        let a = ((y1 - y2) * (px - x2) + (x2 - x1) * (py - y2)) / denom;
        let b = ((y2 - y0) * (px - x2) + (x0 - x2) * (py - y2)) / denom;
        let c = 1.0 - a - b;

        const EPS: f64 = -1e-8;
        a >= EPS && b >= EPS && c >= EPS
    }

    /// Moller-Trumbore ray-triangle intersection.
    ///
    /// Returns the parametric `t` of the intersection point along the ray
    /// (hit point = origin + t * dir), or `None` if the ray misses.
    /// Only returns hits with `t >= 0` (in front of the ray origin).
    pub fn ray_intersect(&self, origin: &P3, dir: &V3) -> Option<f64> {
        let eps = RAY_BARY_EPS;
        let e1 = self.v[1] - self.v[0];
        let e2 = self.v[2] - self.v[0];
        let h = dir.cross(&e2);
        let det = e1.dot(&h);

        // Ray parallel to triangle
        if det.abs() < eps {
            return None;
        }

        let inv_det = 1.0 / det;
        let s = origin - self.v[0];
        let u = inv_det * s.dot(&h);
        if u < -eps || u > 1.0 + eps {
            return None;
        }

        let q = s.cross(&e1);
        let v = inv_det * dir.dot(&q);
        if v < -eps || u + v > 1.0 + eps {
            return None;
        }

        let t = inv_det * e2.dot(&q);
        if t >= 0.0 {
            Some(t)
        } else {
            None // intersection behind the ray
        }
    }

    /// Compute Z on the triangle plane at (x, y). Returns None if nz ~ 0 (vertical triangle).
    #[inline]
    pub fn z_at_xy(&self, x: f64, y: f64) -> Option<f64> {
        let nz = self.normal.z;
        if nz.abs() < 1e-15 {
            return None;
        }
        let d = -(self.normal.x * self.v[0].x
            + self.normal.y * self.v[0].y
            + self.normal.z * self.v[0].z);
        Some(-(self.normal.x * x + self.normal.y * y + d) / nz)
    }
}

/// Total Euclidean (XY/Z) length of a polyline (mm): sum of consecutive
/// vertex-to-vertex segment lengths. Shared by the finishing-stack modules
/// that walk mesh-derived polylines (pencil, rest-depth field, crest lines).
pub fn polyline_length(points: &[P3]) -> f64 {
    points
        .windows(2)
        .map(|w| {
            #[expect(clippy::indexing_slicing, reason = "windows(2) yields len-2 slices")]
            let (a, b) = (w[0], w[1]);
            ((b.x - a.x).powi(2) + (b.y - a.y).powi(2) + (b.z - a.z).powi(2)).sqrt()
        })
        .sum()
}

/// Total XY length of a polyline of 3D points (mm): the same walk as
/// [`polyline_length`] with the Z term dropped.
///
/// Z is dropped on purpose, not by omission. The callers ask "how far does
/// the cutter travel across the work" — a ramp fold's run length, an entry
/// forecast's footprint — and the answer must not grow because the terrain
/// under the move rises. `dressup` carried its own copy of this until
/// 2026-09-17.
pub fn polyline_xy_length(points: &[P3]) -> f64 {
    points
        .windows(2)
        .map(|w| {
            #[expect(clippy::indexing_slicing, reason = "windows(2) yields len-2 slices")]
            let (a, b) = (w[0], w[1]);
            ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
        })
        .sum()
}

/// Total length of a polyline of 2D points (mm).
///
/// The 2D sibling of [`polyline_xy_length`]. The two cannot be one
/// function: `P2` and `P3` are distinct types and the callers hold one or
/// the other, so the split is in the point type, not in the measure.
/// `adaptive3d::clearing` carried its own copy of this until 2026-09-17.
pub fn polyline_length_2d(points: &[P2]) -> f64 {
    points
        .windows(2)
        .map(|w| {
            #[expect(clippy::indexing_slicing, reason = "windows(2) yields len-2 slices")]
            let (a, b) = (w[0], w[1]);
            ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
        })
        .sum()
}

/// Resample a polyline to ~`spacing` mm between points (linear
/// interpolation), preserving the first and last vertices. Curvature crest
/// lines arrive at mesh-edge resolution; this decouples cut-point spacing
/// from mesh density.
///
/// The walk is continuous across segment boundaries: the distance already
/// travelled past the last emitted point carries into the next segment, so
/// the spacing does not restart at every vertex. A segment shorter than
/// 1e-9 mm is skipped. The last vertex is appended unless the last emitted
/// point already shares its XY within 1e-6 mm.
///
/// A `spacing` at or below 1e-6 returns the input unchanged: the caller
/// means "do not resample", and a length divided by a spacing near zero
/// asks for an unbounded number of points.
///
/// Generic over the point dimension, so the 2D ring walk in
/// [`crate::ops::project_curve`] and the 3D valley walk in [`crate::finish::pencil`] and
/// [`crate::finish::crease_paths`] share one function.
pub fn resample_polyline<const D: usize>(
    points: &[Point<f64, D>],
    spacing: f64,
) -> Vec<Point<f64, D>>
where
    DefaultAllocator: Allocator<Const<D>>,
{
    let Some(first) = points.first() else {
        return Vec::new();
    };
    if points.len() < 2 || spacing <= 1e-6 {
        return points.to_vec();
    }
    let mut out = vec![first.clone()];
    // Distance already travelled past the last emitted point along the
    // current walk, so spacing is continuous across segment boundaries.
    let mut carry = 0.0;
    for w in points.windows(2) {
        let (Some(a), Some(b)) = (w.first(), w.get(1)) else {
            continue;
        };
        let delta = b - a;
        let seg = delta.norm();
        if seg < 1e-9 {
            continue;
        }
        let mut d = spacing - carry;
        while d < seg {
            out.push(a + &delta * (d / seg));
            d += spacing;
        }
        carry = seg - (d - spacing);
    }
    if let Some(last) = points.last() {
        let need_last = out.last().is_none_or(|p| xy_apart(p, last, 1e-6));
        if need_last {
            out.push(last.clone());
        }
    }
    out
}

/// True when two points differ by more than `eps` in their first two
/// coordinates. Two points that share XY are a zero-length move to a
/// machine, whatever their Z.
fn xy_apart<const D: usize>(a: &Point<f64, D>, b: &Point<f64, D>, eps: f64) -> bool
where
    DefaultAllocator: Allocator<Const<D>>,
{
    a.coords
        .iter()
        .zip(b.coords.iter())
        .take(2)
        .any(|(p, q)| (p - q).abs() > eps)
}

/// Compute the minimum Euclidean distance from a point to a line segment in
/// 3D.
///
/// The 3D form of [`point_to_segment_distance`]: the same clamped projection
/// `t = dot(ap, ab) / dot(ab, ab)`, held to `[0, 1]`. `metrology/spacing.rs`
/// kept a private copy of this until EDG-04; `geo` is the crate's spine for
/// a geometric primitive, so the copy is gone and the caller reads this one.
#[must_use]
pub fn point_to_segment_distance_3d(p: P3, a: P3, b: P3) -> f64 {
    let ab = b - a;
    let len2 = ab.dot(&ab);
    if len2 <= 1e-18 {
        return (p - a).norm();
    }
    let t = ((p - a).dot(&ab) / len2).clamp(0.0, 1.0);
    let q = P3::new(a.x + ab.x * t, a.y + ab.y * t, a.z + ab.z * t);
    (p - q).norm()
}

/// Compute the minimum Euclidean distance from a point to a line segment.
pub fn point_to_segment_distance(p: &P2, a: &P2, b: &P2) -> f64 {
    let ab_x = b.x - a.x;
    let ab_y = b.y - a.y;
    let ab_len_sq = ab_x * ab_x + ab_y * ab_y;

    if ab_len_sq < 1e-20 {
        // Degenerate segment (point)
        let dx = p.x - a.x;
        let dy = p.y - a.y;
        return (dx * dx + dy * dy).sqrt();
    }

    let ap_x = p.x - a.x;
    let ap_y = p.y - a.y;
    let t = ((ap_x * ab_x + ap_y * ab_y) / ab_len_sq).clamp(0.0, 1.0);
    let closest_x = a.x + t * ab_x;
    let closest_y = a.y + t * ab_y;
    let dx = p.x - closest_x;
    let dy = p.y - closest_y;
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "Tests: unwrap is idiomatic for asserting success"
)]
mod tests {
    use super::*;

    #[test]
    fn test_bbox_from_points() {
        let bb = BoundingBox3::from_points([
            P3::new(1.0, 2.0, 3.0),
            P3::new(-1.0, -2.0, -3.0),
            P3::new(0.0, 0.0, 0.0),
        ]);
        assert_eq!(bb.min, P3::new(-1.0, -2.0, -3.0));
        assert_eq!(bb.max, P3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn test_triangle_normal() {
        // XY plane triangle at z=0
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(1.0, 0.0, 0.0),
            P3::new(0.0, 1.0, 0.0),
        );
        assert!((t.normal.z - 1.0).abs() < 1e-10);
    }

    #[test]
    fn test_triangle_contains_point() {
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        );
        assert!(t.contains_point_xy(1.0, 1.0));
        assert!(t.contains_point_xy(0.0, 0.0));
        assert!(!t.contains_point_xy(6.0, 6.0)); // outside
        assert!(!t.contains_point_xy(-1.0, 0.0));
    }

    #[test]
    fn test_triangle_z_at_xy() {
        // Sloped triangle: z = x + y
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 10.0),
            P3::new(0.0, 10.0, 10.0),
        );
        let z = t.z_at_xy(5.0, 3.0).unwrap();
        assert!((z - 8.0).abs() < 1e-10);
    }

    #[test]
    fn test_point_to_segment_distance() {
        let a = P2::new(0.0, 0.0);
        let b = P2::new(10.0, 0.0);

        // Point directly above the midpoint
        let p = P2::new(5.0, 3.0);
        let d = point_to_segment_distance(&p, &a, &b);
        assert!((d - 3.0).abs() < 1e-10, "Should be 3.0, got {}", d);

        // Point beyond the end
        let p2 = P2::new(12.0, 0.0);
        let d2 = point_to_segment_distance(&p2, &a, &b);
        assert!((d2 - 2.0).abs() < 1e-10, "Should be 2.0, got {}", d2);

        // Point at vertex
        let p3 = P2::new(0.0, 4.0);
        let d3 = point_to_segment_distance(&p3, &a, &b);
        assert!((d3 - 4.0).abs() < 1e-10, "Should be 4.0, got {}", d3);
    }

    #[test]
    fn test_point_to_segment_degenerate() {
        // Degenerate segment (single point)
        let a = P2::new(5.0, 5.0);
        let p = P2::new(8.0, 9.0);
        let d = point_to_segment_distance(&p, &a, &a);
        assert!((d - 5.0).abs() < 1e-10, "Should be 5.0, got {}", d);
    }

    #[test]
    fn test_tri_ray_intersect_hit_center() {
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        );
        // Ray from above, pointing down at triangle center
        let origin = P3::new(2.0, 2.0, 5.0);
        let dir = V3::new(0.0, 0.0, -1.0);
        let hit = t.ray_intersect(&origin, &dir);
        assert!(hit.is_some());
        assert!((hit.unwrap() - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_tri_ray_intersect_miss() {
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        );
        // Ray from above but outside the triangle
        let origin = P3::new(20.0, 20.0, 5.0);
        let dir = V3::new(0.0, 0.0, -1.0);
        assert!(t.ray_intersect(&origin, &dir).is_none());
    }

    #[test]
    fn test_tri_ray_intersect_parallel() {
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        );
        // Ray parallel to triangle plane
        let origin = P3::new(2.0, 2.0, 5.0);
        let dir = V3::new(1.0, 0.0, 0.0);
        assert!(t.ray_intersect(&origin, &dir).is_none());
    }

    #[test]
    fn test_tri_ray_intersect_behind() {
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        );
        // Ray pointing away from triangle
        let origin = P3::new(2.0, 2.0, 5.0);
        let dir = V3::new(0.0, 0.0, 1.0);
        assert!(t.ray_intersect(&origin, &dir).is_none());
    }

    #[test]
    fn test_tri_ray_intersect_at_edge() {
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        );
        // Ray hitting the hypotenuse edge (u+v ≈ 1)
        let origin = P3::new(5.0, 5.0, 3.0);
        let dir = V3::new(0.0, 0.0, -1.0);
        // Point (5,5) is on the hypotenuse line x+y=10, so it should hit
        let hit = t.ray_intersect(&origin, &dir);
        assert!(hit.is_some());
    }

    #[test]
    fn test_tri_ray_intersect_backface() {
        let t = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
        );
        // Ray from below hitting triangle from the back
        let origin = P3::new(2.0, 2.0, -5.0);
        let dir = V3::new(0.0, 0.0, 1.0);
        let hit = t.ray_intersect(&origin, &dir);
        assert!(hit.is_some(), "Backface hits should be detected");
        assert!((hit.unwrap() - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_bbox_contains_point() {
        let bb = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 10.0),
        };
        assert!(bb.contains_point(&P3::new(5.0, 5.0, 5.0)));
        assert!(bb.contains_point(&P3::new(0.0, 0.0, 0.0))); // on boundary
        assert!(!bb.contains_point(&P3::new(-1.0, 5.0, 5.0)));
        assert!(!bb.contains_point(&P3::new(5.0, 11.0, 5.0)));
    }

    #[test]
    fn test_ray_intersect_hit() {
        let bb = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 10.0),
        };
        // Ray from outside, hitting the -X face
        let origin = P3::new(-5.0, 5.0, 5.0);
        let dir = V3::new(1.0, 0.0, 0.0);
        let t = bb.ray_intersect(&origin, &dir);
        assert!(t.is_some());
        assert!((t.unwrap() - 5.0).abs() < 1e-10, "t = {}", t.unwrap());
    }

    #[test]
    fn test_ray_intersect_miss() {
        let bb = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 10.0),
        };
        // Ray parallel to X axis but above the box
        let origin = P3::new(-5.0, 15.0, 5.0);
        let dir = V3::new(1.0, 0.0, 0.0);
        assert!(bb.ray_intersect(&origin, &dir).is_none());
    }

    #[test]
    fn test_ray_intersect_origin_inside() {
        let bb = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 10.0),
        };
        // Origin inside the box
        let origin = P3::new(5.0, 5.0, 5.0);
        let dir = V3::new(1.0, 0.0, 0.0);
        let t = bb.ray_intersect(&origin, &dir);
        assert!(t.is_some());
        // Should hit the +X face at t=5
        assert!((t.unwrap() - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_ray_intersect_behind() {
        let bb = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 10.0),
        };
        // Ray pointing away from box
        let origin = P3::new(-5.0, 5.0, 5.0);
        let dir = V3::new(-1.0, 0.0, 0.0);
        assert!(bb.ray_intersect(&origin, &dir).is_none());
    }

    #[test]
    fn test_ray_intersect_diagonal() {
        let bb = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 10.0, 10.0),
        };
        let origin = P3::new(-1.0, -1.0, -1.0);
        let dir = V3::new(1.0, 1.0, 1.0).normalize();
        let t = bb.ray_intersect(&origin, &dir);
        assert!(t.is_some());
        // Ray enters at (0,0,0), distance from origin = sqrt(3)
        let expected = (3.0_f64).sqrt();
        assert!(
            (t.unwrap() - expected).abs() < 1e-10,
            "t = {}, expected {}",
            t.unwrap(),
            expected
        );
    }

    /// G-DROPCUTTER3: `Triangle::is_level` is true for every level triangle
    /// from `Triangle::new`, and false for a raised vertex, a NaN or an
    /// infinite z, and a tilted normal.
    #[test]
    fn is_level_follows_the_vertex_z_values_and_the_normal() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut level = 0;
        for _ in 0..20_000 {
            let s = 10f64.powf(-3.0 + 6.0 * next());
            let z = (next() - 0.5) * s;
            let p = |u: f64, v: f64| P3::new((u - 0.5) * s * 4.0, (v - 0.5) * s * 4.0, z);
            let t = Triangle::new(p(next(), next()), p(next(), next()), p(next(), next()));
            let cross = (t.v[1] - t.v[0]).cross(&(t.v[2] - t.v[0])).norm();
            if cross > 1e-15 {
                assert!(t.is_level(), "a level triangle: {t:?}");
                level += 1;
            }
        }
        assert!(level > 19_000, "level cases: {level}");
        for z in [0.0, -0.0] {
            let t = Triangle::new(
                P3::new(0.0, 0.0, z),
                P3::new(1.0, 0.0, z),
                P3::new(0.0, 1.0, z),
            );
            assert!(t.is_level(), "z = {z}");
        }
        let raised = Triangle::new(
            P3::new(0.0, 0.0, 2.0),
            P3::new(1.0, 0.0, 2.0),
            P3::new(0.0, 1.0, 2.0 + 1e-12),
        );
        assert!(!raised.is_level());
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let all = Triangle::new(
                P3::new(0.0, 0.0, bad),
                P3::new(1.0, 0.0, bad),
                P3::new(0.0, 1.0, bad),
            );
            assert!(!all.is_level(), "all z = {bad}");
            let one = Triangle::new(
                P3::new(0.0, 0.0, bad),
                P3::new(1.0, 0.0, 2.0),
                P3::new(0.0, 1.0, 2.0),
            );
            assert!(!one.is_level(), "one z = {bad}");
        }
        let mut tilted = Triangle::new(
            P3::new(0.0, 0.0, 1.5),
            P3::new(1.0, 0.0, 1.5),
            P3::new(0.0, 1.0, 1.5),
        );
        tilted.normal = V3::new(5e-5, 0.0, (1.0 - 25e-10_f64).sqrt());
        assert!(!tilted.is_level());
    }

    /// G-DROPSLACK: the triangles of the sentry
    /// `the_drop_slack_covers_each_skipped_triangle_g_dropslack` give false;
    /// a plain triangle, a level one and a vertical one give true; a NaN
    /// or an infinite vertex gives false.
    #[test]
    fn drop_slack_holds_follows_the_rule() {
        let plain = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 2.0),
            P3::new(0.0, 10.0, 5.0),
        );
        assert!(plain.drop_slack_holds());
        let level = Triangle::new(
            P3::new(100.0, 100.0, 7.0),
            P3::new(110.0, 100.0, 7.0),
            P3::new(100.0, 110.0, 7.0),
        );
        assert!(level.drop_slack_holds());
        let vertical = Triangle::new(
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(0.0, 0.0, 10.0),
        );
        assert_eq!(point_acceptance(&vertical), PointAcceptance::Never);
        assert!(vertical.drop_slack_holds());
        let x0 = 0.590_660_442_595_780_2;
        let sliver_xy = [
            (x0, 0.378_407_641_407_748_3),
            (192.838_743_350_394_05, 25.898_516_419_502_183),
            (61.407_613_879_456_15, 8.451_597_468_769_219),
        ];
        let [a, b, c] = sliver_xy.map(|(x, y)| P3::new(x, y, 1.0 + 0.001 * (x - x0)));
        let sliver = Triangle::new(a, b, c);
        assert_eq!(point_acceptance(&sliver), PointAcceptance::Ill);
        assert!(!sliver.drop_slack_holds());
        let steep = [
            [
                P3::new(999.279_809_370_911_8, 1_000.584_290_346_968_7, 0.0),
                P3::new(1000.0, 1000.0, 100.0),
                P3::new(999.222_950_550_551_4, 1_000.630_419_897_322_6, 100.0),
            ],
            [
                P3::new(99_999.796_722_259_02, 100_000.182_570_564_18, 0.0),
                P3::new(100_000.0, 100_000.0, 100.0),
                P3::new(99_999.223_130_200_7, 100_000.697_781_127_92, 100.0),
            ],
            [
                P3::new(999_999.279_809_371, 1_000_000.584_290_347, 0.0),
                P3::new(1_000_000.0, 1_000_000.0, 100.0),
                P3::new(999_999.222_950_550_5, 1_000_000.630_419_897_3, 100.0),
            ],
        ];
        for [a, b, c] in steep {
            let t = Triangle::new(a, b, c);
            assert!(
                matches!(point_acceptance(&t), PointAcceptance::Within { .. }),
                "{a}"
            );
            assert!(!t.drop_slack_holds(), "{a}");
        }
        for bad in [f64::NAN, f64::INFINITY] {
            let t = Triangle::new(
                P3::new(0.0, 0.0, bad),
                P3::new(10.0, 0.0, 0.0),
                P3::new(0.0, 10.0, 0.0),
            );
            assert!(!t.drop_slack_holds(), "z = {bad}");
        }
    }
}
