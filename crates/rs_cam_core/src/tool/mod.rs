//! Milling cutter definitions.
//!
//! Every tool implements `MillingCutter`, providing:
//! - Profile functions: `height_at_radius(r)` and `width_at_height(h)`
//! - Drop-cutter contact: `vertex_drop`, `facet_drop`, `edge_drop`
//!
//! Reference: research/03_tool_geometry.md and research/raw_opencamlib_math.md

mod ball;
pub mod body;
mod bullnose;
pub mod domain;
mod flat;
pub mod size_units;
mod tapered_ball;
mod vbit;

pub use ball::{BallEndmill, ball_radius_at_height};
pub use body::{MountedBody, ToolBody};
pub use bullnose::{BullNoseEndmill, bull_nose_radius_at_height};
pub use domain::{ToolDimension, ToolGeometryError};
pub use flat::FlatEndmill;
pub use tapered_ball::{TaperedBallEndmill, ball_cone_radius_at_height};
pub use vbit::{
    VBitEndmill, vbit_cone_radius_at_height, vbit_flank_height, vbit_height_at_cone_radius,
};
pub(crate) use vbit::{warn_bevel_inside_the_tip, warn_outline_inside_the_tip};
// Re-export ToolDefinition (defined below the trait in this file)

use crate::compute::tool_config::{BitCutDirection, ToolMaterial};
use crate::geo::{P3, Triangle};
use crate::mesh::CellTop;

/// Contact point from a drop-cutter test.
#[derive(Debug, Clone, Copy)]
pub struct CLPoint {
    /// Cutter-location position (tool tip)
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// True if at least one triangle contributed to this CL point's Z value.
    /// When false, the point is outside the mesh footprint and Z is NEG_INFINITY
    /// (or clamped by the caller).
    pub contacted: bool,
}

impl CLPoint {
    pub fn new(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            z: f64::NEG_INFINITY,
            contacted: false,
        }
    }

    #[inline]
    pub fn update_z(&mut self, z: f64) {
        if z > self.z {
            self.z = z;
            self.contacted = true;
        }
    }

    pub fn position(&self) -> P3 {
        P3::new(self.x, self.y, self.z)
    }
}

/// Slack that [`drop_cutter_can_contact`] adds to **both** of its rejects, in
/// mm. Not cosmetic — without it the early-out is not exact.
///
/// Every `edge_drop` implementation accepts an edge parameter in
/// `-1e-8..=1.0 + 1e-8` and then evaluates the edge at it, so a contact can
/// land up to `1e-8 × edge_length` **outside** the triangle's own bounding
/// box — laterally *and in Z*.
///
/// The Z half is the one that bites, and it bites systematically rather than
/// rarely. On a shared-vertex mesh a flat-tipped cutter's `vertex_drop`
/// returns `vertex.z - 0.0`, i.e. `cl.z` becomes *exactly* a vertex height;
/// every triangle sharing that vertex then has `bbox.max.z == cl.z` and an
/// unpadded `bbox.max.z <= cl.z` would skip it — while the old code ran
/// `edge_drop` and let the `1 + 1e-8` overshoot nudge `cl.z` up by
/// `1e-8 × dz`. Caught by `finish_resolution_policy_pr3::steep_shallow_fingerprint`,
/// which moved with an identical move count (913) and a different hash: the
/// exact signature of a last-ULP divergence.
///
/// At 1e-4 mm the pad covers edges up to 10 km long — four orders of
/// magnitude past any mesh this code meets — while costing nothing
/// measurable against a mm-scale cutter radius or Z step.
const DROP_CONTACT_SLACK_MM: f64 = 1e-4;

/// The exact drop of a cutter of revolution onto the edge `p1 -> p2`:
/// the largest tip height at which the tool surface `height(rho)` touches a
/// point of the edge within `reach` of the tool axis.
///
/// Along the edge, with `w` the XY distance from the foot of the
/// perpendicular from the axis, `d` the perpendicular distance and `m` the
/// edge slope, a point touches the tool at tip height `z(w) - height(rho)`,
/// `rho = sqrt(d^2 + w^2)`. For a profile whose height is convex in `rho`
/// this is concave in `w`, so its maximum over an interval is at the
/// unconstrained maximum `argmax_w(d, m)` clamped into the interval (the
/// edge, and `|w| <= sqrt(reach^2 - d^2)`). The caller supplies both the
/// height and the argmax of its own profile.
///
/// G-TIERBURIAL (`planning/tiered_finish_2026-09-30/RESULTS.md`): the bull
/// nose and the tapered ball each solved this contact in their own closed
/// form, and both placed it at the mirrored, downhill point of a sloped
/// edge (`t_closest + s cos_a` where the tangent point is at `- s cos_a`).
/// The drop was low by up to 1.8 mm on a 49.6 degree edge.
pub(crate) fn edge_drop_by_profile(
    cl: &mut CLPoint,
    p1: &P3,
    p2: &P3,
    reach: f64,
    height: impl Fn(f64) -> f64,
    argmax_w: impl Fn(f64, f64) -> f64,
) {
    let dx = p2.x - p1.x;
    let dy = p2.y - p1.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-20 {
        return; // a vertical edge: the vertex tests hold it
    }
    let len = len_sq.sqrt();
    let t_closest = ((cl.x - p1.x) * dx + (cl.y - p1.y) * dy) / len_sq;
    let (px, py) = (p1.x + t_closest * dx, p1.y + t_closest * dy);
    let d_sq = (cl.x - px) * (cl.x - px) + (cl.y - py) * (cl.y - py);
    if d_sq > reach * reach {
        return;
    }
    let d = d_sq.sqrt();
    let m = (p2.z - p1.z) / len;
    let w_reach = (reach * reach - d_sq).max(0.0).sqrt();
    let u_c = t_closest * len;
    let lo = (-u_c).max(-w_reach);
    let hi = (len - u_c).min(w_reach);
    if lo > hi {
        return;
    }
    let w = argmax_w(d, m).clamp(lo, hi);
    let rho = (d_sq + w * w).sqrt().min(reach);
    let z = p1.z + m * (u_c + w);
    cl.update_z(z - height(rho));
}

/// Can `tri` possibly raise `cl`? Two exact rejections, no contact math.
///
/// This is the G3 early-out from `planning/perf_review_2026-08-19/PERF_REVIEW.md`.
/// `false` means the full drop (facet + 3 vertex + 3 edge tests, each with
/// divisions and square roots) is guaranteed to leave `cl` **bit-identical**,
/// so skipping it cannot change a toolpath. Both halves are proved, not
/// assumed:
///
/// 1. **Monotone Z.** Every drop path in this module reaches `cl` through
///    [`CLPoint::update_z`], which is a strict max — `update_z` writes only
///    when `z > self.z`, and `contacted` flips only on that same branch.
///    A resting cutter tip is never above the highest point of
///    the triangle it rests on: facet contact yields `cc_z + r₂·n_z −
///    center_height` with `r₂·n_z ≤ center_height` for every shipped shape,
///    vertex contact yields `v.z − height_at_radius(q)` with
///    `height_at_radius ≥ 0`, and edge contact yields a point on the edge
///    minus a non-negative profile height. So every candidate is
///    `≤ tri.bbox.max.z` **up to the edge-parameter overshoot**, which is why
///    the comparison is padded by [`DROP_CONTACT_SLACK_MM`] rather than
///    written as a bare `<=`. Read that constant's docs before tightening it.
/// 2. **XY reach.** Every contact this module can find lies within
///    `envelope_radius` of `cl` in XY: `height_at_radius` returns `None`
///    beyond `radius()` for all five cutter shapes, each `edge_drop` returns
///    early on `d² > radius²`, and each `facet_drop` displaces CC from CL by
///    at most `xy_normal_length + normal_length ≤ radius()`. If the
///    triangle's XY box is farther than that (plus
///    [`DROP_CONTACT_SLACK_MM`]) from `cl`, nothing on the triangle is
///    reachable.
///
/// `envelope_radius` must be [`MillingCutter::radius`] — the same value
/// [`MillingCutter::envelope_radius_mm`] documents. Callers dropping many
/// triangles against one cutter should hoist it out of the loop and call
/// this directly, which also skips the per-triangle virtual call into
/// `drop_cutter`.
///
/// NaN safety: every comparison here is `<` / `<=`, so a NaN in `cl` or in
/// the triangle box answers `false` on both sides and nothing is rejected —
/// degenerate input keeps reaching the contact math exactly as before.
#[inline]
pub fn drop_cutter_can_contact(cl: &CLPoint, tri: &Triangle, envelope_radius: f64) -> bool {
    // (1) Monotone-Z: the triangle tops out below the CL point already found,
    //     so no contact on it can raise the max. Padded — see
    //     `DROP_CONTACT_SLACK_MM`; an exact `<=` here is NOT sound.
    if tri.bbox.max.z + DROP_CONTACT_SLACK_MM <= cl.z {
        return false;
    }
    // (2) XY-AABB: the cutter cannot reach the triangle laterally.
    let reach = envelope_radius + DROP_CONTACT_SLACK_MM;
    !(cl.x < tri.bbox.min.x - reach
        || cl.x > tri.bbox.max.x + reach
        || cl.y < tri.bbox.min.y - reach
        || cl.y > tri.bbox.max.y + reach)
}

/// A lower bound `L(rho)` of the profile height that a drop of this tool
/// subtracts for a contact at XY radius `rho` or more (facet, vertex, edge,
/// axis point). [`MillingCutter::profile_floor`] states it per shape.
///
/// `Off`: no bound; [`DropEnvelope::can_raise`] uses the G3 early-out only.
/// Only a shape with a proof returns a floor (`TaperedBallEndmill` gives
/// `Line`, `FlatEndmill` gives `Zero`; the proof is on
/// [`DropEnvelope::can_raise`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProfileFloor {
    Off,
    /// `h(rho) = 0.0` on the whole disc, with `normal_length` 0 and
    /// `center_height` 0 (the flat end mill). The floor is 0, and a level
    /// triangle (`Triangle::is_level`) gives only values equal to its z.
    Zero,
    /// `L(rho) = rho / tan_alpha + offset`. Linear and increasing; negative
    /// near the axis (then the floor reads 0, the G3 bound).
    Line {
        tan_alpha: f64,
        offset: f64,
    },
}

impl ProfileFloor {
    /// `L(rho)`, or `None` for `Off`.
    #[inline]
    #[must_use]
    pub fn at(self, rho: f64) -> Option<f64> {
        match self {
            Self::Off => None,
            Self::Zero => Some(0.0),
            Self::Line { tan_alpha, offset } => Some(rho / tan_alpha + offset),
        }
    }
}

/// The per-query constants of a drop (the envelope radius and the profile
/// floor), read once per CL point, so the drop loop makes no virtual call
/// per triangle.
#[derive(Debug, Clone, Copy)]
pub struct DropEnvelope {
    radius: f64,
    floor: ProfileFloor,
}

/// THE per-cell skip rule of the drop cut (G-DROPCUTTER3). Made by
/// [`DropEnvelope::cell_cut`]; `surface::dropcutter::point_drop_cutter`
/// gives [`Self::skips`] to `SpatialIndex::with_query_cut`, which never
/// skips the axis cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellCut {
    /// The skip threshold of the drop (at most its final `z`).
    bar: f64,
    /// The floor is `Zero`: a cell of level triangles can be skipped.
    level: bool,
}

impl CellCut {
    /// `true` proves that no triangle of `cell` can change a bit of the
    /// drop, read per triangle through [`DropEnvelope::can_raise`]:
    ///
    /// - `strict`: each item is `Within`, so each value is
    ///   `< bbox.max.z + DROP_CONTACT_SLACK_MM <= top + SLACK <= bar`
    ///   (items 1-4 of `can_raise`, with any floor `>= 0`).
    /// - `level` (`Zero` only): each item is `Within` and level, with a
    ///   level `<= top` (P1 of `can_raise`). `top < bar`: each value is
    ///   strictly below `bar`. `top == bar != 0.0`: a value can equal the
    ///   final `z`, but equal nonzero values have equal bits, and the
    ///   witness of `bar` is in the axis cell, which is never skipped. At
    ///   `bar == 0.0` the sign of a zero can differ: no skip.
    ///
    /// A NaN `top` (an empty cell, a NaN item) makes each comparison
    /// false: no skip.
    #[must_use]
    #[inline]
    pub fn skips(&self, cell: CellTop) -> bool {
        let strict = cell.all_within && cell.top + DROP_CONTACT_SLACK_MM <= self.bar;
        let level = self.level
            && cell.all_within
            && cell.all_level
            && (cell.top < self.bar || (cell.top <= self.bar && self.bar != 0.0));
        strict || level
    }
}

impl DropEnvelope {
    pub fn of<C: MillingCutter + ?Sized>(cutter: &C) -> Self {
        Self {
            radius: cutter.radius(),
            floor: cutter.profile_floor(),
        }
    }

    /// The envelope radius ([`MillingCutter::radius`]).
    #[must_use]
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// The profile floor ([`MillingCutter::profile_floor`]).
    #[must_use]
    pub fn floor(&self) -> ProfileFloor {
        self.floor
    }

    /// The cell cut of a drop with the skip threshold `threshold`
    /// (G-DROPCUTTER3, `planning/sim_perf_2026-12-09/GEN_DROPCUTTER3_DESIGN.md`
    /// §2.2). `None` for the floor `Off`, or for a threshold that is not
    /// finite (no seed value: nothing to compare with). `Line` cuts by the
    /// cell top only; `Zero` also cuts a cell of level triangles.
    #[must_use]
    pub fn cell_cut(&self, threshold: f64) -> Option<CellCut> {
        let level = match self.floor {
            ProfileFloor::Off => return None,
            ProfileFloor::Line { .. } => false,
            ProfileFloor::Zero => true,
        };
        threshold.is_finite().then_some(CellCut {
            bar: threshold,
            level,
        })
    }

    /// Can `tri` raise the drop at `cl`? `false` proves that every value
    /// that a full `drop_cutter` of `tri` can give is either below `cl.z`
    /// (the G3 early-out, [`drop_cutter_can_contact`], unchanged) or
    /// **strictly** below `threshold`. `threshold` must be at most the final
    /// `z` of the drop at this `(x, y)` (the drop of a subset of the
    /// candidates gives one: `surface::dropcutter::drop_over_candidates`).
    ///
    /// The floor test (G-DROPFLOOR,
    /// `planning/sim_perf_2026-12-09/GEN_DROPCUTTER_DESIGN.md` §E3, with the
    /// two corrections of `GEN_DROPCUTTER_REPORT.md`):
    ///
    /// 1. Every value that a drop writes is `z_c − h(rho_c)`: `z_c` a point
    ///    of `tri` (a facet point `cc_z`, a vertex, an edge point) and
    ///    `h(rho_c)` the profile height at the XY distance `rho_c` from the
    ///    axis to that point. For `Line`, `h(rho) >= max(L(rho), 0)` on
    ///    `[0, radius]` (see `TaperedBallEndmill::profile_floor`), and `L`
    ///    increases.
    /// 2. A vertex or an edge point is in the XY box of `tri`. A facet point
    ///    is a point that `Triangle::contains_point_xy` accepts: for a
    ///    triangle with a safe condition it is at most `margin` outside the
    ///    box on each axis (`mesh::point_acceptance`, the proof on
    ///    `mesh::PointReach`). So `rho_c >= delta`, the XY distance from the
    ///    axis to the box grown by `margin`.
    /// 3. `z_c <= bbox.max.z` up to the overshoot that
    ///    [`DROP_CONTACT_SLACK_MM`] covers for G3 (the same Z bound, the
    ///    same constant). The rounding of `rho_c`, `delta`, `h` and `L` is
    ///    about 1e-15 mm of radius, so about 1e-13 mm of Z after the factor
    ///    `1 / tan_alpha`, inside that slack.
    /// 4. So every value is `< bbox.max.z + SLACK − max(L(delta), 0)`. The
    ///    test skips only when that bound is `<= bar`, `bar = max(cl.z,
    ///    threshold)`. The slack is strictly positive, so every value of a
    ///    skipped triangle is strictly below `bar`. `cl.z <= final z` and
    ///    `threshold <= final z`, so the skipped values are strictly below
    ///    the final `z`: none of them is the first value that reaches the
    ///    final `z` in the HEAD order, and none decides `contacted`. The
    ///    result keeps every bit, the sign of a zero included (`-0.0` and
    ///    `+0.0` compare equal; a value strictly below `bar` is neither).
    ///
    /// No floor (the triangle is evaluated, never skipped by the floor):
    /// the floor `Off`; a `bar` that is not finite (the initial
    /// `NEG_INFINITY` of a drop with no contact yet, or a NaN); a triangle
    /// that `point_acceptance` calls `Never` (degenerate, `|D| < 1e-15`) or
    /// `Ill` (a sliver or a NaN); a margin that is not finite (a vertex
    /// with an infinite XY value). A vertical facet keeps the floor: its
    /// `facet_drop` writes nothing (`|n.z| < 1e-12`), and its vertex and
    /// edge values satisfy items 1-3. A NaN anywhere in the comparison
    /// makes it false: evaluate.
    ///
    /// `Zero` (the flat end mill, G-DROPCUTTER3,
    /// `planning/sim_perf_2026-12-09/GEN_DROPCUTTER3_DESIGN.md` §2.4) runs
    /// the same body with the floor 0 (items 1-4 hold with `max(L, 0) = 0`),
    /// after the same `point_acceptance` guard. A level triangle
    /// (`Triangle::is_level`, level `z0`) has two more exact skips:
    ///
    /// - P1. Every value of a flat drop of a level triangle compares equal
    ///   to `z0`, or it is NaN, or the drop writes nothing: a vertex gives
    ///   `v.z - 0.0`; an edge gives `p1.z + t * 0.0`; the facet point is
    ///   `cc = cl` (a zero XY normal), and `z_at_xy` with the normal
    ///   `(±0, ±0, ±1)` gives `z0` exactly. Only the sign of a zero can
    ///   differ.
    /// - P2. `z0 <= cl.z`: by P1 no value is `> cl.z`, so `update_z` writes
    ///   nothing now, and `cl.z` only rises. `z0 < threshold`: every value
    ///   is strictly below the final `z`. The test against `threshold`
    ///   stays strict: the triangle that gave `threshold` must be evaluated.
    #[inline]
    #[must_use]
    pub fn can_raise(&self, cl: &CLPoint, threshold: f64, tri: &Triangle) -> bool {
        if !drop_cutter_can_contact(cl, tri, self.radius) {
            return false;
        }
        let line = match self.floor {
            ProfileFloor::Off => return true,
            ProfileFloor::Zero => None,
            ProfileFloor::Line { tan_alpha, offset } => Some((tan_alpha, offset)),
        };
        let bar = if threshold > cl.z { threshold } else { cl.z };
        if !bar.is_finite() {
            return true;
        }
        let margin = match crate::mesh::point_acceptance(tri) {
            crate::mesh::PointAcceptance::Within { margin } if margin.is_finite() => margin,
            crate::mesh::PointAcceptance::Within { .. }
            | crate::mesh::PointAcceptance::Never
            | crate::mesh::PointAcceptance::Ill => return true,
        };
        let floor = match line {
            None => {
                if tri.is_level() {
                    let z0 = tri.bbox.max.z;
                    // P2. A NaN in `cl.z` or `threshold`: both tests are
                    // false, evaluate.
                    return !(z0 <= cl.z || z0 < threshold);
                }
                0.0
            }
            Some((tan_alpha, offset)) => {
                let dx = (tri.bbox.min.x - margin - cl.x)
                    .max(cl.x - (tri.bbox.max.x + margin))
                    .max(0.0);
                let dy = (tri.bbox.min.y - margin - cl.y)
                    .max(cl.y - (tri.bbox.max.y + margin))
                    .max(0.0);
                let delta = (dx * dx + dy * dy).sqrt();
                (delta / tan_alpha + offset).max(0.0)
            }
        };
        // A NaN anywhere: the comparison is false, nothing is skipped.
        let below_bar = tri.bbox.max.z + DROP_CONTACT_SLACK_MM - floor <= bar;
        !below_bar
    }
}

/// The core trait for all milling cutter types.
///
/// Follows OpenCAMLib's template-method pattern: the drop-cutter algorithm
/// calls vertex_drop/facet_drop/edge_drop, and each cutter type implements
/// them according to its geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngagementMode {
    Climb,
    Conventional,
    Slot,
}

#[derive(Debug, Clone, Copy)]
pub struct ChipGeometry {
    pub max_chip_thickness_mm: f64,
    pub mean_chip_thickness_mm: f64,
    pub edge_engagement_length_mm: f64,
    pub instantaneous_flutes_in_cut: f64,
}

/// The helix angle (degrees) of a cutter that states none. The five cutter
/// constructors and the tool-library default read it (feeds contract P13a,
/// review L3). No file in the repo prints it: the F201 row
/// `tool.DEFAULT_HELIX_DEG` marks it Unsourced (`feeds::formula_constants`).
pub const DEFAULT_HELIX_DEG: f64 = 30.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngagementError {
    Unsupported { reason: String },
    OutOfRange { reason: String },
}

/// The helix lag (rad) of the cutting edge at the height `axial_mm` above
/// the tip, on a cutter of radius `radius_mm` with the helix angle
/// `helix_deg`: `axial tan(helix) / r`. The edge at that height trails
/// the edge at the tip by this angle. At the full depth `ap` it is the
/// helix wrap of the engaged edge. [`ChipGeometry`] (the flutes in cut)
/// and the engaged-edge force (`feeds::engagement::Engagement::edge_force`)
/// read this one formula.
#[must_use]
pub(crate) fn helix_lag_rad(axial_mm: f64, radius_mm: f64, helix_deg: f64) -> f64 {
    axial_mm * helix_deg.to_radians().tan().abs() / radius_mm
}

pub(crate) fn flat_chip_geometry_for_radius(
    radius: f64,
    helix_deg: f64,
    axial_doc_mm: f64,
    arc_engagement_radians: f64,
    feed_per_tooth_mm: f64,
    flute_count: u32,
) -> Result<ChipGeometry, EngagementError> {
    if radius <= 0.0
        || axial_doc_mm <= 0.0
        || arc_engagement_radians <= 0.0
        || feed_per_tooth_mm < 0.0
        || flute_count == 0
    {
        return Err(EngagementError::OutOfRange {
            reason: "non-positive engagement inputs".to_owned(),
        });
    }
    let arc = arc_engagement_radians.clamp(0.0, std::f64::consts::PI);
    let h_max = if arc >= std::f64::consts::PI {
        feed_per_tooth_mm
    } else {
        feed_per_tooth_mm * arc.sin().abs()
    };
    let mean = if arc > 1e-9 {
        (2.0 * h_max / arc) * (1.0 - (arc * 0.5).cos())
    } else {
        0.0
    };
    let helix_rad = helix_deg.to_radians();
    let edge_engagement_length_mm = axial_doc_mm / helix_rad.cos().abs().max(1e-6);
    let flute_pitch = std::f64::consts::TAU / flute_count as f64;
    let helix_wrap = helix_lag_rad(axial_doc_mm, radius, helix_deg);
    let instantaneous_flutes_in_cut =
        ((arc_engagement_radians + helix_wrap) / flute_pitch).clamp(0.0, flute_count as f64);
    Ok(ChipGeometry {
        max_chip_thickness_mm: h_max,
        mean_chip_thickness_mm: mean,
        edge_engagement_length_mm,
        instantaneous_flutes_in_cut,
    })
}

/// One support circle of the facet contact (`surface::pushcutter`):
/// `radiusvector = xy * xyNormal + normal * surfaceNormal`, with its centre
/// `center_height` over the tip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiusVector {
    pub xy: f64,
    pub normal: f64,
    pub center_height: f64,
}

/// The form of the radial profile that the stock table reads (VBIT_TABLE,
/// `planning/sim_perf_2026-12-09/VBIT_TABLE_DESIGN.md`). Only the shape
/// states it ([`MillingCutter::radial_form`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadialForm {
    /// The table samples `height_at_radius` (every shape but the cone).
    Sampled,
    /// `h(r) = max(r - tip_radius, 0) / tan_half_angle` exactly
    /// (`tool::vbit_height_at_cone_radius`), for `r <= radius()`. The tip
    /// face (radius `tip_radius`, 0.0 for a sharp bit) is at height 0.
    Cone {
        tan_half_angle: f64,
        tip_radius: f64,
    },
}

/// Tool-scale accessors answer SIX different geometric questions, and a
/// bare `f64` cannot tell them apart. The taxonomy, the full production
/// census, and the per-site verdicts live in
/// `planning/review_2026-07-29/TOOL_SCALE_SEMANTICS.md`:
///
/// | code | question | accessor |
/// |---|---|---|
/// | ENV | maximum swept envelope | [`MillingCutter::envelope_radius_mm`] (= [`MillingCutter::radius`]) |
/// | CUSP | tip-sphere feature scale | [`MillingCutter::cusp_radius_mm`] (= [`MillingCutter::cusp_radius`]) |
/// | WIDTH(d) | cutter width at axial engagement `d` | [`MillingCutter::engagement_radius_mm`] (= [`MillingCutter::engagement_radius`]) |
/// | CLEAR(r) | vertical clearance available at lateral radius `r` | [`MillingCutter::height_at_radius`] |
/// | VALLEY | two-wall / profile fit in a valley | [`MillingCutter::valley_radius_mm`] (H2, landed 2026-09-10) |
/// | HEURISTIC | path scale only, no physical contract | `radius()` by convention — say so at the site |
///
/// The `_mm`-suffixed names are documented aliases of the historical ones,
/// added by PR-2 (H1) with **no behavior change**: they exist so a reader
/// can see the semantic class at the call site, which is the exact defect
/// the audit found. Both spellings must always return the same number —
/// `tests/tool_scale_semantics_pr2.rs` pins that for every shape and for
/// the `ToolDefinition` wrapper.
///
/// There is deliberately **no** `feature_radius` and **no** fourth name for
/// `height_at_radius` (ADR, `TOOL_SCALE_SEMANTICS.md` §9).
pub trait MillingCutter: Send + Sync {
    fn diameter(&self) -> f64;
    /// P22-0c-2: the body of a whole tool ([`ToolBody`]), or `None` for a
    /// bare cutter shape (a centre-cutting tool with no stated parts). Only
    /// [`ToolDefinition`] carries one. A reader that holds a cutter reads
    /// the parts through `tool::body` (`core_of`, `cut_table`,
    /// `envelope_table`), never through a copy.
    fn tool_body(&self) -> Option<&ToolBody> {
        None
    }
    fn radius(&self) -> f64 {
        self.diameter() / 2.0
    }
    /// G-DROPFLOOR: a proven lower bound of the profile height that a drop
    /// subtracts at a given XY radius ([`ProfileFloor`]). Required, no
    /// default: a shape states its floor or `ProfileFloor::Off`. A floor
    /// that is not a true lower bound changes the drop result; the
    /// differential sentry `the_drop_floor_changes_no_bit_g_dropfloor`
    /// holds each shape.
    fn profile_floor(&self) -> ProfileFloor;
    /// ENVELOPE radius (mm) — the maximum lateral extent any part of the
    /// cutter sweeps, at any height. Documented alias of
    /// [`Self::radius`]; identical value, no new math.
    ///
    /// This is the correct and conservative answer for collision, bounding
    /// box padding, grid extent, spatial-query radii, swept-volume
    /// stamping, and coverage margins — and **only** for those. For a
    /// tapered ball it is the SHAFT radius (`diameter()` deliberately
    /// reports the widest point), so it overstates the cutter's reach at
    /// finishing depth by up to 14× — see [`Self::engagement_radius_mm`].
    fn envelope_radius_mm(&self) -> f64 {
        self.radius()
    }
    /// The radius that sets the FEATURE SCALE this tool can resolve — the
    /// tip sphere, not the widest point.
    ///
    /// [`Self::radius`] is the swept/collision radius, and for a tapered
    /// ball `diameter()` deliberately reports the SHAFT ("effective
    /// cutting diameter at widest point"). That is right for clearance and
    /// wrong for the question "how fine a feature does the CUTTING TIP
    /// resolve" — cusp height, minimum region area, morphological close
    /// radius, pencil claim floor, classification cell size.
    ///
    /// **This is not the same as "can the tool reach into that feature."**
    /// A tapered cutter's usable width grows with depth, so reach, fit and
    /// routing questions ("does an offset pass fit down this valley", "is
    /// this crease clearable") belong to a THIRD class that is neither the
    /// tip sphere nor the shaft envelope — the cone can foul a wall long
    /// before the tip bottoms out. Use [`Self::engagement_radius`] with the
    /// depth in hand for those; reaching for `cusp_radius()` there reports
    /// a cutter far more capable than it is. `Adaptive3dParams` already
    /// carries engagement and envelope radii separately for this reason.
    /// The finishing path still uses `radius()` at several such sites; they
    /// are inventoried in `planning/unified_v3_design.md` §14u.
    ///
    /// Getting this wrong is not academic: a Ø1 tip on a 6 mm shank reports
    /// `radius() = 3.0`, so decomposition dials derived from it came out
    /// 6× (lengths) and 36× (areas) too large, closing and absorbing every
    /// steep ribbon on a terrain that is 25% steeper than 55°. See
    /// `planning/unified_v3_design.md` §14q.
    fn cusp_radius(&self) -> f64 {
        match self.geometry_hint() {
            crate::feeds::ToolGeometryHint::TaperedBall { tip_radius, .. } => tip_radius,
            // G-BULLCUSP (2026-09-10): a bull nose forms its finest feature
            // with the CORNER torus, not with the envelope. On a 10 mm bull
            // with a 2 mm corner this used to fall through and report 5.0,
            // so `scallop.rs` spaced its passes off a radius 2.5 times too
            // large and left scallops taller than the operator asked for,
            // silently, with the operation reporting success. The feeds side
            // already read the corner (`feeds::cutter_constraints::
            // max_doc_scallop`) and so did the pencil
            // (`pencil::tip_contact_radius`); this is the shared geometry
            // query catching up.
            //
            // A ZERO corner is a flat end mill wearing a bull's name. It
            // keeps `radius()`, because a cusp radius of zero divides by
            // zero in `equal_cusp_stepover_mm` and collapses every claim
            // floor and region area that scales from it.
            crate::feeds::ToolGeometryHint::Bull { corner_radius } if corner_radius > 0.0 => {
                corner_radius
            }
            // F161: each shape is named, so a new shape is a compile error
            // here until it states its cusp radius.
            crate::feeds::ToolGeometryHint::Bull { .. }
            | crate::feeds::ToolGeometryHint::Flat
            | crate::feeds::ToolGeometryHint::Ball
            | crate::feeds::ToolGeometryHint::VBit { .. } => self.radius(),
        }
    }
    /// CUSP radius (mm) — the tip-sphere radius that sets the finest
    /// feature this cutter can form. Documented alias of
    /// [`Self::cusp_radius`]; identical value, no new math.
    ///
    /// Use for cusp/scallop equations, minimum region area, morphological
    /// close radius, claim floors and classification cell size. **Not** an
    /// answer to "does the tool fit / reach in there" — see
    /// [`Self::cusp_radius`]'s doc for why, and
    /// [`Self::engagement_radius_mm`] / [`Self::height_at_radius`] for the
    /// queries that are.
    fn cusp_radius_mm(&self) -> f64 {
        self.cusp_radius()
    }
    /// VALLEY radius (mm) — the radius that decides whether this cutter can
    /// DESCEND INTO a narrow feature. H2 in the taxonomy above, landed
    /// 2026-09-10 by G-BULLCUSP.
    ///
    /// It answers "how small a valley does this tool fit in", which is a
    /// different question from [`Self::cusp_radius`]'s "what is the finest
    /// feature this tool can FORM". On a TAPERED BALL the two coincide — the
    /// tip sphere both forms the cusp and is what enters the valley — and
    /// that coincidence is why one accessor served both for a year.
    ///
    /// **On a BULL NOSE they differ, and in opposite directions.** The corner
    /// torus forms the cusp, so `cusp_radius` is the corner radius. But the
    /// full-diameter cylinder sits only `corner_radius` above the tip, so the
    /// cutter binds on its FULL radius as soon as it descends past the
    /// corner: it cannot enter a valley its corner radius would suggest. The
    /// valley radius is therefore the envelope radius.
    ///
    /// Use this for rest-region dilation, trust-region erosion, reference
    /// cutter resolution and any other "does it fit in there" question.
    /// Consumers that want the feature scale want [`Self::cusp_radius`]; ones
    /// that want a depth-resolved width want
    /// [`Self::engagement_radius_mm`].
    ///
    /// This is `radius()` for every shape except a tapered ball, so it is
    /// **byte-identical to what `cusp_radius` returned before the
    /// G-BULLCUSP arm** — the call sites moved onto it do not change
    /// behaviour for any tool, which is what
    /// `tests/rest_region_tip_radius_dilation_f1.rs` pins.
    fn valley_radius_mm(&self) -> f64 {
        match self.geometry_hint() {
            crate::feeds::ToolGeometryHint::TaperedBall { tip_radius, .. } => tip_radius,
            // F161: each shape is named (see `cusp_radius`).
            crate::feeds::ToolGeometryHint::Flat
            | crate::feeds::ToolGeometryHint::Ball
            | crate::feeds::ToolGeometryHint::Bull { .. }
            | crate::feeds::ToolGeometryHint::VBit { .. } => self.radius(),
        }
    }
    fn length(&self) -> f64;
    fn helix_deg(&self) -> f64 {
        30.0
    }
    fn corner_radius_mm(&self) -> f64 {
        0.0
    }

    fn chip_geometry(
        &self,
        axial_doc_mm: f64,
        arc_engagement_radians: f64,
        feed_per_tooth_mm: f64,
        flute_count: u32,
        mode: EngagementMode,
    ) -> Result<ChipGeometry, EngagementError>;

    /// Profile height at radial distance r from tool axis.
    /// Returns the Z offset from the tool tip to the cutter surface at radius r.
    ///
    /// **This IS the profile-clearance query (CLEAR(r)).** It is the
    /// one-sided inverse of [`Self::width_at_height`]: for a
    /// vertical-walled slot of half-width `r`, the returned value is
    /// exactly how far the tip can descend below the rim before the
    /// profile touches a wall. `None` means `r` exceeds the whole
    /// envelope — the feature is wider than the cutter, which is a
    /// clearing job, not a fit question.
    ///
    /// Do **not** add a fourth accessor (`profile_height_mm`, …) as a
    /// synonym: this method already answers that question and is
    /// implemented by every shape (ADR, `TOOL_SCALE_SEMANTICS.md` §3.1/§9).
    ///
    /// The inverse is exact only where the profile is strictly widening.
    /// Where it is flat (a flat endmill's whole bottom, a bullnose inside
    /// its corner radius) many radii share height 0, so the round trip
    /// `width_at_height(height_at_radius(r))` returns the widest radius at
    /// that height and the guaranteed relation is `>= r`, not `== r`.
    /// `tests/tool_scale_semantics_pr2.rs` pins both forms.
    fn height_at_radius(&self, r: f64) -> Option<f64>;

    /// The form of [`Self::height_at_radius`] that the stock table
    /// (`stock::radial_profile::RadialProfileLUT`) reads. `Cone` makes the
    /// table read the exact cone; `Sampled` makes it sample the profile.
    /// The method has no default, so each new shape must state its form.
    /// The answer is `Cone` exactly when [`Self::geometry_hint`] is `VBit`.
    fn radial_form(&self) -> RadialForm;

    /// Profile radius at height h above tool tip.
    fn width_at_height(&self, h: f64) -> f64;

    /// Effective cutting radius at a given depth of cut below the tool tip.
    ///
    /// This is the cutter's actual contact width when engaging material to
    /// depth `depth_of_cut`. For flat endmills it equals `radius()` for any
    /// non-trivial depth; for ball/tapered/v-bit it varies with depth as the
    /// profile widens.
    ///
    /// Use this for stepover sizing, region detection, or any computation
    /// that asks "how wide is the cut at this engagement depth". Use
    /// `radius()` for the full envelope (keep-out, bbox margins, collision).
    ///
    /// The default implementation calls `width_at_height(depth_of_cut)`,
    /// which is the right behavior for all current cutter shapes. Returns 0
    /// when `depth_of_cut <= 0` for ball-tipped tools (only the tip touches);
    /// callers that need a non-zero floor should clamp.
    fn engagement_radius(&self, depth_of_cut: f64) -> f64 {
        self.width_at_height(depth_of_cut)
    }

    /// ENGAGED radius (mm) at axial engagement `depth_mm` — how wide the
    /// cutter actually is where it is cutting. Documented alias of
    /// [`Self::engagement_radius`]; identical value, no new math.
    ///
    /// This is the answer for stepover sizing and any "how much of the cut
    /// does the body occupy" question. Returns 0 at `depth_mm == 0` for
    /// every ball-tipped shape (only the tip touches), so callers that
    /// divide by it must floor — the established floors are
    /// `.max(0.01)` (`compute/execute.rs`), `.max(1.0e-6)`
    /// (`feeds/cutter_constraints.rs`) and `.max(cusp_radius_mm())`.
    fn engagement_radius_mm(&self, depth_mm: f64) -> f64 {
        self.engagement_radius(depth_mm)
    }

    fn lookup_diameter_at(&self, axial_doc_mm: f64) -> f64 {
        let _ = axial_doc_mm;
        self.diameter()
    }

    // ── diagnostics geometry ──────────────────────────────────────────
    // Shape-dependent quantities the tool-load gates ask the cutter for.
    // Defaults reproduce the cylinder (flat-endmill) behaviour so existing
    // shapes are unchanged; cone/ball cutters override where the geometry
    // genuinely differs. See planning/tool_diagnostics_generic_plan.md.

    /// Flat-tip diameter (mm). 0.0 for a fully pointed cutter (the default
    /// for every shape); flat-tip / truncated V-bits override to report
    /// the diameter of the flat at the tip, which feeds the V-carve
    /// line-width and engagement models.
    fn flat_tip_diameter(&self) -> f64 {
        0.0
    }

    /// Key parameters for the generalized facet contact formula:
    /// radiusvector = xy_normal_length * xyNormal + normal_length * surfaceNormal
    fn center_height(&self) -> f64;
    fn normal_length(&self) -> f64;
    fn xy_normal_length(&self) -> f64;

    /// The support circles of the facet contact. Default: one, from
    /// [`Self::xy_normal_length`], [`Self::normal_length`] and
    /// [`Self::center_height`]. A truncated V-bit has two: the rim at `R`
    /// and the rim of its flat tip face.
    fn facet_radius_vectors(&self) -> (RadiusVector, Option<RadiusVector>) {
        (
            RadiusVector {
                xy: self.xy_normal_length(),
                normal: self.normal_length(),
                center_height: self.center_height(),
            },
            None,
        )
    }

    /// Test contact with a triangle vertex. Updates cl.z if this gives a higher position.
    fn vertex_drop(&self, cl: &mut CLPoint, vertex: &P3) {
        let dx = vertex.x - cl.x;
        let dy = vertex.y - cl.y;
        let q = (dx * dx + dy * dy).sqrt();
        if let Some(h) = self.height_at_radius(q) {
            cl.update_z(vertex.z - h);
        }
    }

    /// Test contact with a triangle facet. Updates cl.z if contact found.
    /// Returns true if contact was on the facet (inside the triangle).
    fn facet_drop(&self, cl: &mut CLPoint, tri: &Triangle) -> bool {
        let n = &tri.normal;
        // Skip nearly-vertical triangles
        if n.z.abs() < 1e-12 {
            return false;
        }

        // Compute the XY-normalized normal for the radius vector
        let nxy_len = (n.x * n.x + n.y * n.y).sqrt();
        let (xy_nx, xy_ny) = if nxy_len > 1e-15 {
            (n.x / nxy_len, n.y / nxy_len)
        } else {
            (0.0, 0.0)
        };

        // CC = CL - radiusvector (XY only)
        let r1 = self.xy_normal_length();
        let r2 = self.normal_length();
        let cc_x = cl.x - r1 * xy_nx - r2 * n.x;
        let cc_y = cl.y - r1 * xy_ny - r2 * n.y;

        // Check if CC is inside the triangle
        if !tri.contains_point_xy(cc_x, cc_y) {
            return false;
        }

        // Compute CC.z on the triangle plane
        let Some(cc_z) = tri.z_at_xy(cc_x, cc_y) else {
            return false;
        };

        // Compute the radiusvector Z component
        let rv_z = r2 * n.z;

        // CL.z = CC.z + rv_z - center_height
        let tip_z = cc_z + rv_z - self.center_height();

        cl.update_z(tip_z);
        true
    }

    /// Sample the cutter profile as (radius, height) pairs from center to edge.
    ///
    /// Returns `n + 1` points at evenly-spaced radii from 0 to `self.radius()`.
    /// Useful for rendering and visualization without hand-rolling per-shape geometry.
    fn profile_points(&self, n: usize) -> Vec<(f64, f64)> {
        let r = self.radius();
        (0..=n)
            .map(|i| {
                let dist = (i as f64 / n.max(1) as f64) * r;
                (dist, self.height_at_radius(dist).unwrap_or(0.0))
            })
            .collect()
    }

    /// Geometry classification for feeds/speeds effective-diameter calculation.
    ///
    /// Each tool type should override to return its specific hint variant.
    fn geometry_hint(&self) -> crate::feeds::ToolGeometryHint {
        crate::feeds::ToolGeometryHint::Flat
    }

    /// Test contact with a triangle edge. Updates cl.z if contact found.
    fn edge_drop(&self, cl: &mut CLPoint, p1: &P3, p2: &P3);

    /// Run the full drop-cutter test against a single triangle.
    fn drop_cutter(&self, cl: &mut CLPoint, tri: &Triangle) {
        // Cheap exact reject before the facet + 3 vertex + 3 edge drops
        // (PERF_REVIEW 2026-08-19, G3). See `drop_cutter_can_contact` for
        // why both halves are exact.
        if !drop_cutter_can_contact(cl, tri, self.radius()) {
            return;
        }

        // Facet test first (if hit, edge/vertex are redundant per OpenCAMLib)
        if self.facet_drop(cl, tri) {
            return;
        }

        // Vertex tests
        for v in &tri.v {
            self.vertex_drop(cl, v);
        }

        // Edge tests
        self.edge_drop(cl, &tri.v[0], &tri.v[1]);
        self.edge_drop(cl, &tri.v[1], &tri.v[2]);
        self.edge_drop(cl, &tri.v[2], &tri.v[0]);
    }
}

/// A complete tool definition: cutting geometry + the tool body.
///
/// Wraps a `Box<dyn MillingCutter>` (the cutting edge) and the
/// [`ToolBody`] (P22-0c: the axial zones the tool owns: flutes, core,
/// flute top, shank), so that collision detection, feeds calculation, and
/// rendering can all derive their inputs from a single source of truth.
///
/// Implements `MillingCutter` by delegating to the inner cutter.
pub struct ToolDefinition {
    cutter: Box<dyn MillingCutter>,
    /// P22-0c: the axial zones. [`ToolBody::new`] builds it from the
    /// cutter and the shank, stickout and core facts.
    body: ToolBody,
    /// Number of cutting flutes.
    pub flute_count: u32,
    /// Cutter substrate material.
    pub tool_material: ToolMaterial,
    /// The flute direction (`ToolConfig::cut_direction`). It declares the
    /// tool's cutter series for the vendor lookup
    /// (`feeds::series::ToolSeries::for_cut_direction`, ruling 2026-10-31).
    /// [`Self::new`] sets `UpCut`, a generic tool.
    pub cut_direction: BitCutDirection,
}

impl ToolDefinition {
    /// A centre-cutting tool: `shank_diameter` (mm) above the flutes, the
    /// holder face at `stickout` (mm) above the tip.
    pub fn new(
        cutter: Box<dyn MillingCutter>,
        shank_diameter: f64,
        stickout: f64,
        flute_count: u32,
        tool_material: ToolMaterial,
    ) -> Self {
        let body = ToolBody::new(cutter.as_ref(), shank_diameter, stickout, None);
        Self {
            cutter,
            body,
            flute_count,
            tool_material,
            cut_direction: BitCutDirection::UpCut,
        }
    }

    /// The same tool with the centre core `core` (G-CENTRECUT): the
    /// stated facts, the core diameter and the blade protrusion. The body
    /// keeps them; `NonCentreCuttingGeometry::limits` derives the descent
    /// angle in one place, so no caller can pass an angle that disagrees
    /// with the facts. `None`: a centre-cutting tool.
    #[must_use]
    pub fn with_non_centre_cutting(
        mut self,
        core: Option<crate::compute::tool_config::NonCentreCuttingGeometry>,
    ) -> Self {
        self.body = ToolBody::new(
            self.cutter.as_ref(),
            self.body.shank_diameter_mm(),
            self.body.holder_face_mm(),
            core,
        );
        self
    }

    /// The same tool with the flute direction `cut_direction`.
    #[must_use]
    pub fn with_cut_direction(mut self, cut_direction: BitCutDirection) -> Self {
        self.cut_direction = cut_direction;
        self
    }

    /// The tool body (P22-0c): the axial zones.
    pub fn body(&self) -> &ToolBody {
        &self.body
    }

    /// Shank diameter above the cutting flutes (mm).
    pub fn shank_diameter(&self) -> f64 {
        self.body.shank_diameter_mm()
    }

    /// Total stickout from holder face to cutter tip (mm).
    pub fn stickout(&self) -> f64 {
        self.body.holder_face_mm()
    }

    /// The shank length between the flutes and the holder face (mm):
    /// `max(stickout - cutting length, 0)`. The holder face is at
    /// `stickout` above the tip, always (K1b, B18).
    pub fn exposed_shank_length(&self) -> f64 {
        self.body.exposed_shank_length_mm()
    }

    /// The body mounted in the machine head, with the head and the shoe
    /// position of `fit` (H1). THE constructor every reader of the mounted
    /// zones calls (P22-0c-5): the collision checks, the obstacle footprints,
    /// the flute-reach map and the GUI drawings.
    ///
    /// The cutter envelope is `envelope_radius_mm()`, which for
    /// `TaperedBallEndmill` correctly returns `shaft_diameter / 2` (the
    /// maximum cutting radius), not the ball tip radius.
    pub fn mounted(&self, fit: &crate::machine::head::HeadFit) -> MountedBody {
        self.body
            .mounted(fit.head.bands(self.body.holder_face_mm(), fit.shoe))
    }

    /// Derive the feeds geometry hint from the inner cutter.
    pub fn to_geometry_hint(&self) -> crate::feeds::ToolGeometryHint {
        self.cutter.geometry_hint()
    }

    /// Predicted tip deflection (mm) under a transverse point load
    /// `force_n` (N) applied at the midpoint of axial engagement
    /// (`axial_doc_mm / 2` above the tip).
    ///
    /// Models the tool as a stepped cantilever clamped at `x = 0` (the
    /// collet face) and free at `x = stickout` (the tip). The cutting
    /// region uses the per-cutter `lookup_diameter_at(axial_from_tip)`
    /// profile, scaled to an EQUIVALENT BENDING diameter — a straight-walled
    /// end mill bends on its flute-relieved section, not on the width it
    /// cuts, so the flute-count fraction applies there and nowhere else.
    /// Above the flutes the cross-section is the uniform
    /// `shank_diameter`. Numerical integration via 64 mid-point segments
    /// along the bending region `[0, load_position]`; the section above
    /// the load (including the rigid cantilever extension to the tip)
    /// translates via the slope at the load point.
    ///
    /// Bending only — torsion is ignored because for a coaxial cutter
    /// twist rotates the tip around the axis without translating it.
    pub fn tip_deflection_mm(
        &self,
        force_n: f64,
        axial_doc_mm: f64,
        youngs_modulus_n_per_mm2: f64,
    ) -> f64 {
        let l = self.stickout();
        let e = youngs_modulus_n_per_mm2;
        if l <= 0.0 || e <= 0.0 || force_n == 0.0 {
            return 0.0;
        }
        let a_doc = axial_doc_mm.max(0.0);
        let load_pos = (l - a_doc * 0.5).max(0.0);
        if load_pos <= 0.0 {
            return 0.0;
        }
        // Floor on local diameter to keep 1/d⁴ finite at degenerate
        // near-tip evaluations. 0.05 mm is well below any realistic
        // engaged cross-section.
        const D_FLOOR_MM: f64 = 0.05;
        // Split integration at the shank/cutter step so the discontinuity
        // never falls mid-segment (mid-point rule is O(1/N) at jumps,
        // O(1/N²) on smooth pieces). P22-0c-6 D4: the shank span is the
        // body's (`ToolBody::exposed_shank_length_mm`).
        let shank_top = self.body.exposed_shank_length_mm().min(load_pos);
        let mut delta_at_load = 0.0_f64;
        let mut slope_at_load = 0.0_f64;
        // Region 1: shank, x ∈ [0, shank_top].
        if shank_top > 0.0 {
            // P22-0c-6 (ruling 5): the section above the flutes is the
            // body's upper diameter, the shank, else the envelope.
            let d = self.body.upper_diameter_mm().max(D_FLOOR_MM);
            let i_mm4 = std::f64::consts::PI * d.powi(4) / 64.0;
            const N_SHANK: usize = 32;
            let dx = shank_top / N_SHANK as f64;
            for i in 0..N_SHANK {
                let x = (i as f64 + 0.5) * dx;
                let arm = load_pos - x;
                let inv_ei = force_n / (e * i_mm4);
                delta_at_load += inv_ei * arm * arm * dx;
                slope_at_load += inv_ei * arm * dx;
            }
        }
        // Region 2: cutter, x ∈ [shank_top, load_pos].
        if load_pos > shank_top {
            const N_CUTTER: usize = 64;
            // `lookup_diameter_at` returns the ENGAGEMENT diameter — how wide
            // the cutter cuts. A bending model needs the EQUIVALENT diameter:
            // the solid shaft of the same compliance. The flutes remove
            // material from the section, so for a straight-walled end mill
            // the two differ by the flute-count fraction (Kivanc and Budak,
            // Sabanci MSc thesis 2004, Tables 3.1 and 3.2). `I` goes with the
            // 4th power, so omitting it over-stated stiffness by 1.60x at two
            // flutes, 2.00x at three and 3.19x at four — and it under-stated
            // deflection, which is the unsafe direction. See T-17.
            //
            // Every fluted shape takes it. The relief is a property of the
            // CROSS-SECTION, so it does not care what the end of the tool
            // looks like: a bull nose has the identical section above its
            // corner radius, a ball nose's ball region carries under 1 % of
            // the compliance at L/D >= 3, and the fraction is dimensionless
            // so it applies at a tapered ball's local diameter. All three are
            // derived in FLUTE_SECTION_MATH.md section 5.
            //
            // A V-bit is the exception, and it is NOT a safe one. Its flute
            // is not an end-mill flute and no source gives a figure, so it
            // stays at 1.0 — a solid cone. That UNDER-states its deflection
            // by (1/f_V)^4 for an unknown f_V. The constant is left absent
            // rather than invented; T-4 carries the work to make the absence
            // visible instead of silent.
            //
            // The match is exhaustive, so a 6th shape fails to compile here
            // instead of inheriting a wrong section in silence.
            let bending_fraction = match self.cutter.geometry_hint().cutter_kind() {
                crate::feeds::CutterKind::Flat
                | crate::feeds::CutterKind::Ball
                | crate::feeds::CutterKind::Bull
                | crate::feeds::CutterKind::TaperedBall => {
                    crate::feeds::predict::ENDMILL_EQUIVALENT_DIAMETER_FRACTION
                }
                crate::feeds::CutterKind::VBit => 1.0,
            };
            let span = load_pos - shank_top;
            let dx = span / N_CUTTER as f64;
            for i in 0..N_CUTTER {
                let x = shank_top + (i as f64 + 0.5) * dx;
                let axial_from_tip = l - x;
                let d = (bending_fraction * self.cutter.lookup_diameter_at(axial_from_tip))
                    .max(D_FLOOR_MM);
                let i_mm4 = std::f64::consts::PI * d.powi(4) / 64.0;
                let arm = load_pos - x;
                let inv_ei = force_n / (e * i_mm4);
                delta_at_load += inv_ei * arm * arm * dx;
                slope_at_load += inv_ei * arm * dx;
            }
        }
        let cantilever_extension = (l - load_pos).max(0.0);
        delta_at_load + slope_at_load * cantilever_extension
    }
}

impl MillingCutter for ToolDefinition {
    fn diameter(&self) -> f64 {
        self.cutter.diameter()
    }
    fn tool_body(&self) -> Option<&ToolBody> {
        Some(&self.body)
    }
    // EXPLICIT delegation for every tool-scale accessor, including the ones
    // that used to work only by inherited default over delegated primitives
    // (`radius` via `diameter()`, `cusp_radius` via `geometry_hint()`).
    // That was a latent trap: the first shape to override `cusp_radius()`
    // directly rather than through `geometry_hint()` would have seen
    // `ToolDefinition` — the only wrapper the production path actually
    // holds — silently revert to the trait default. `TOOL_SCALE_SEMANTICS.md`
    // §2.1/§7.4; pinned by `tests/tool_scale_semantics_pr2.rs`.
    fn radius(&self) -> f64 {
        self.cutter.radius()
    }
    fn profile_floor(&self) -> ProfileFloor {
        self.cutter.profile_floor()
    }
    fn envelope_radius_mm(&self) -> f64 {
        self.cutter.envelope_radius_mm()
    }
    fn cusp_radius(&self) -> f64 {
        self.cutter.cusp_radius()
    }
    fn cusp_radius_mm(&self) -> f64 {
        self.cutter.cusp_radius_mm()
    }
    fn valley_radius_mm(&self) -> f64 {
        self.cutter.valley_radius_mm()
    }
    fn engagement_radius_mm(&self, depth_mm: f64) -> f64 {
        self.cutter.engagement_radius_mm(depth_mm)
    }
    fn length(&self) -> f64 {
        self.cutter.length()
    }
    fn helix_deg(&self) -> f64 {
        self.cutter.helix_deg()
    }
    fn corner_radius_mm(&self) -> f64 {
        self.cutter.corner_radius_mm()
    }
    fn chip_geometry(
        &self,
        axial_doc_mm: f64,
        arc_engagement_radians: f64,
        feed_per_tooth_mm: f64,
        flute_count: u32,
        mode: EngagementMode,
    ) -> Result<ChipGeometry, EngagementError> {
        self.cutter.chip_geometry(
            axial_doc_mm,
            arc_engagement_radians,
            feed_per_tooth_mm,
            flute_count,
            mode,
        )
    }
    fn height_at_radius(&self, r: f64) -> Option<f64> {
        self.cutter.height_at_radius(r)
    }
    fn radial_form(&self) -> RadialForm {
        self.cutter.radial_form()
    }
    fn width_at_height(&self, h: f64) -> f64 {
        self.cutter.width_at_height(h)
    }
    fn engagement_radius(&self, depth_of_cut: f64) -> f64 {
        self.cutter.engagement_radius(depth_of_cut)
    }
    fn lookup_diameter_at(&self, axial_doc_mm: f64) -> f64 {
        self.cutter.lookup_diameter_at(axial_doc_mm)
    }
    fn flat_tip_diameter(&self) -> f64 {
        self.cutter.flat_tip_diameter()
    }
    fn center_height(&self) -> f64 {
        self.cutter.center_height()
    }
    fn normal_length(&self) -> f64 {
        self.cutter.normal_length()
    }
    fn xy_normal_length(&self) -> f64 {
        self.cutter.xy_normal_length()
    }
    fn facet_radius_vectors(&self) -> (RadiusVector, Option<RadiusVector>) {
        self.cutter.facet_radius_vectors()
    }
    fn profile_points(&self, n: usize) -> Vec<(f64, f64)> {
        self.cutter.profile_points(n)
    }
    fn geometry_hint(&self) -> crate::feeds::ToolGeometryHint {
        self.cutter.geometry_hint()
    }
    fn edge_drop(&self, cl: &mut CLPoint, p1: &P3, p2: &P3) {
        self.cutter.edge_drop(cl, p1, p2);
    }
    fn facet_drop(&self, cl: &mut CLPoint, tri: &Triangle) -> bool {
        self.cutter.facet_drop(cl, tri)
    }
    fn vertex_drop(&self, cl: &mut CLPoint, vertex: &P3) {
        self.cutter.vertex_drop(cl, vertex);
    }
    fn drop_cutter(&self, cl: &mut CLPoint, tri: &Triangle) {
        self.cutter.drop_cutter(cl, tri);
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    // ── G3: drop_cutter early-outs (PERF_REVIEW 2026-08-19) ─────────────
    //
    // The claim is EXACT rejection, so the bar is bit-identity, not
    // tolerance: any numeric difference at all is a bug in the early-out.

    /// The pre-G3 body of `MillingCutter::drop_cutter`, verbatim — facet
    /// first, then 3 vertex and 3 edge drops, with no reject in front.
    fn drop_cutter_reference<C: MillingCutter + ?Sized>(
        cutter: &C,
        cl: &mut CLPoint,
        tri: &Triangle,
    ) {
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

    /// A deterministic bumpy triangulated surface spanning 0..40 mm in XY
    /// with ±6 mm of relief — steep walls, flats, and overhanging normals,
    /// so all three contact modes fire.
    fn bumpy_surface() -> Vec<Triangle> {
        let n = 14usize;
        let h = |i: usize, j: usize| -> P3 {
            let x = 40.0 * i as f64 / n as f64;
            let y = 40.0 * j as f64 / n as f64;
            let z = 3.0 * (x * 0.31).sin() + 3.0 * (y * 0.47).cos() + 0.5 * ((x + y) * 0.9).sin();
            P3::new(x, y, z)
        };
        let mut tris = Vec::new();
        for i in 0..n {
            for j in 0..n {
                tris.push(Triangle::new(h(i, j), h(i + 1, j), h(i + 1, j + 1)));
                tris.push(Triangle::new(h(i, j), h(i + 1, j + 1), h(i, j + 1)));
            }
        }
        tris
    }

    #[test]
    fn drop_cutter_early_outs_are_bit_identical() {
        let cutters: Vec<Box<dyn MillingCutter>> = vec![
            Box::new(FlatEndmill::new(6.0, 25.0)),
            Box::new(BallEndmill::new(6.0, 25.0)),
            Box::new(BullNoseEndmill::new(6.0, 1.5, 25.0).unwrap()),
            Box::new(VBitEndmill::new(12.0, 90.0, 0.0, 25.0).unwrap()),
            Box::new(TaperedBallEndmill::new(2.0, 5.0, 6.0, 25.0).unwrap()),
        ];
        let tris = bumpy_surface();
        assert!(tris.len() > 300);

        let mut contacted_any = 0usize;
        for cutter in &cutters {
            // Sample well outside the surface as well as over it, so the
            // XY-AABB arm of the reject is genuinely exercised.
            for gi in 0..29 {
                for gj in 0..29 {
                    let x = -6.0 + 52.0 * gi as f64 / 28.0;
                    let y = -6.0 + 52.0 * gj as f64 / 28.0;

                    let mut fast = CLPoint::new(x, y);
                    let mut reference = CLPoint::new(x, y);
                    for tri in &tris {
                        cutter.drop_cutter(&mut fast, tri);
                        drop_cutter_reference(cutter.as_ref(), &mut reference, tri);
                    }

                    assert_eq!(
                        fast.z.to_bits(),
                        reference.z.to_bits(),
                        "z diverged at ({x}, {y}): {} vs {}",
                        fast.z,
                        reference.z
                    );
                    assert_eq!(fast.contacted, reference.contacted, "contacted diverged");
                    if fast.contacted {
                        contacted_any += 1;
                    }
                }
            }
        }
        // A vacuous pass — every CL point missing every triangle — would
        // prove nothing. (CLAUDE.md: check the population before believing
        // a verdict.)
        assert!(
            contacted_any > 1000,
            "fixture did not actually contact: {contacted_any}"
        );
    }

    #[test]
    fn drop_cutter_can_contact_rejects_only_unreachable_triangles() {
        let tri = Triangle::new(
            P3::new(10.0, 10.0, 5.0),
            P3::new(20.0, 10.0, 5.0),
            P3::new(15.0, 20.0, 7.0),
        );
        let r = 3.0;

        // Monotone-Z: clearly above the triangle's top -> rejected.
        let mut high = CLPoint::new(15.0, 15.0);
        high.update_z(7.5);
        assert!(!drop_cutter_can_contact(&high, &tri, r));

        // Exactly ON the triangle's top -> must NOT be rejected. This is the
        // shared-vertex case a bare `bbox.max.z <= cl.z` gets wrong: a
        // flat-tip `vertex_drop` sets `cl.z` to a vertex height exactly, and
        // `edge_drop`'s `1 + 1e-8` overshoot can still raise it from there.
        // See `DROP_CONTACT_SLACK_MM`.
        let mut on_top = CLPoint::new(15.0, 15.0);
        on_top.update_z(7.0);
        assert!(
            drop_cutter_can_contact(&on_top, &tri, r),
            "a triangle whose top equals cl.z must still be tested"
        );

        // Below the top: reachable.
        let mut low = CLPoint::new(15.0, 15.0);
        low.update_z(6.9);
        assert!(drop_cutter_can_contact(&low, &tri, r));

        // XY: just inside and just outside the radius-expanded box.
        let near = CLPoint::new(10.0 - r + 0.5, 15.0);
        let far = CLPoint::new(10.0 - r - 0.5, 15.0);
        assert!(drop_cutter_can_contact(&near, &tri, r));
        assert!(!drop_cutter_can_contact(&far, &tri, r));

        // A fresh CL point (z = -inf) over the triangle is always reachable.
        assert!(drop_cutter_can_contact(&CLPoint::new(15.0, 15.0), &tri, r));

        // NaN never rejects — degenerate input keeps reaching the old math.
        let mut nan_cl = CLPoint::new(f64::NAN, 15.0);
        assert!(drop_cutter_can_contact(&nan_cl, &tri, r));
        nan_cl.z = f64::NAN;
        assert!(drop_cutter_can_contact(&nan_cl, &tri, r));
    }

    #[test]
    fn engagement_radius_matches_shape() {
        // Flat: full radius at any depth >= 0.
        let flat = FlatEndmill::new(6.0, 25.0);
        assert!((flat.engagement_radius(0.0) - 3.0).abs() < 1e-10);
        assert!((flat.engagement_radius(1.5) - 3.0).abs() < 1e-10);

        // Ball: 0 at the tip, full radius once depth >= ball_radius.
        let ball = crate::tool::BallEndmill::new(6.0, 25.0);
        assert!(ball.engagement_radius(0.0).abs() < 1e-10);
        assert!((ball.engagement_radius(3.0) - 3.0).abs() < 1e-10);
        // Mid-depth: chord through the sphere.
        let mid = ball.engagement_radius(1.0); // sqrt(2*3*1 - 1) = sqrt(5)
        assert!((mid - 5.0_f64.sqrt()).abs() < 1e-10);

        // Tapered ball: cone-widened above the ball region.
        let tapered = crate::tool::TaperedBallEndmill::new(2.0, 7.0, 6.0, 25.0).unwrap();
        // At ball tip — zero engagement.
        assert!(tapered.engagement_radius(0.0).abs() < 1e-10);
        // At depth_per_pass=1.5, well into the cone.
        // Tip ball radius = 1.0, so at 1.5 above tip we're past the ball
        // and into the cone. Cone radius < shank/2 = 3.0.
        let r_at_dpp = tapered.engagement_radius(1.5);
        assert!(
            r_at_dpp > 1.0 && r_at_dpp < 3.0,
            "tapered ball engagement at 1.5mm should be tip<r<shank, got {}",
            r_at_dpp
        );
    }

    #[test]
    fn lookup_diameter_uses_shape_specific_engagement() {
        let flat = FlatEndmill::new(6.0, 25.0);
        assert!((flat.lookup_diameter_at(0.2) - 6.0).abs() < 1e-10);

        let ball = crate::tool::BallEndmill::new(6.0, 25.0);
        assert!((ball.lookup_diameter_at(0.2) - 6.0).abs() < 1e-10);

        let tapered = crate::tool::TaperedBallEndmill::new(2.0, 7.0, 6.0, 25.0).unwrap();
        let tapered_lookup = tapered.lookup_diameter_at(1.5);
        assert!((tapered_lookup - 2.0 * tapered.engagement_radius(1.5)).abs() < 1e-10);

        let vbit = crate::tool::VBitEndmill::new(6.0, 90.0, 0.0, 10.0).unwrap();
        assert!((vbit.lookup_diameter_at(1.0) - 2.0).abs() < 1e-10);
    }

    #[test]
    fn test_cl_point() {
        let mut cl = CLPoint::new(5.0, 3.0);
        assert_eq!(cl.z, f64::NEG_INFINITY);
        cl.update_z(10.0);
        assert_eq!(cl.z, 10.0);
        cl.update_z(5.0); // lower, should not update
        assert_eq!(cl.z, 10.0);
        cl.update_z(15.0);
        assert_eq!(cl.z, 15.0);
    }

    #[test]
    fn test_profile_points_flat() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let pts = tool.profile_points(10);
        assert_eq!(pts.len(), 11);
        // First point is center
        assert!((pts[0].0).abs() < 1e-10);
        assert!((pts[0].1).abs() < 1e-10);
        // Last point is at tool radius
        assert!((pts[10].0 - 5.0).abs() < 1e-10);
        // All heights should be 0 for flat endmill
        for &(_r, h) in &pts {
            assert!((h).abs() < 1e-10, "flat endmill profile should be 0");
        }
    }

    #[test]
    fn test_profile_points_ball() {
        let tool = BallEndmill::new(10.0, 25.0);
        let pts = tool.profile_points(10);
        assert_eq!(pts.len(), 11);
        // Center height = 0
        assert!((pts[0].1).abs() < 1e-10);
        // Heights should increase monotonically
        for i in 1..pts.len() {
            assert!(pts[i].1 >= pts[i - 1].1 - 1e-10);
        }
        // At full radius, height = R (top of hemisphere)
        let last = pts[10];
        assert!((last.0 - 5.0).abs() < 1e-10);
        assert!((last.1 - 5.0).abs() < 1e-8);
    }

    #[test]
    fn test_profile_points_tapered_ball() {
        let tool = TaperedBallEndmill::new(3.175, 15.0, 6.35, 25.0).unwrap();
        let pts = tool.profile_points(50);
        assert_eq!(pts.len(), 51);
        // Center height = 0
        assert!((pts[0].1).abs() < 1e-10);
        // Heights should increase monotonically (no dips at junction)
        for i in 1..pts.len() {
            assert!(
                pts[i].1 >= pts[i - 1].1 - 1e-10,
                "profile not monotonic at i={}: h[{}]={} > h[{}]={}",
                i,
                i - 1,
                pts[i - 1].1,
                i,
                pts[i].1
            );
        }
    }

    #[test]
    fn test_geometry_hint_flat() {
        let tool = FlatEndmill::new(10.0, 25.0);
        assert_eq!(tool.geometry_hint(), crate::feeds::ToolGeometryHint::Flat);
    }

    #[test]
    fn test_geometry_hint_ball() {
        let tool = BallEndmill::new(10.0, 25.0);
        assert_eq!(tool.geometry_hint(), crate::feeds::ToolGeometryHint::Ball);
    }

    #[test]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: an unexpected variant panics"
    )]
    fn test_geometry_hint_bullnose() {
        let tool = BullNoseEndmill::new(10.0, 2.0, 25.0).unwrap();
        let hint = tool.geometry_hint();
        match hint {
            crate::feeds::ToolGeometryHint::Bull { corner_radius } => {
                assert!((corner_radius - 2.0).abs() < 1e-10);
            }
            _ => panic!("expected Bull hint, got {:?}", hint),
        }
    }

    #[test]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: an unexpected variant panics"
    )]
    fn test_geometry_hint_vbit() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        let hint = tool.geometry_hint();
        match hint {
            crate::feeds::ToolGeometryHint::VBit {
                included_angle,
                tip_diameter,
            } => {
                assert!((included_angle - 90.0).abs() < 1e-10);
                assert!((tip_diameter).abs() < 1e-10); // pointed
            }
            _ => panic!("expected VBit hint, got {:?}", hint),
        }
    }

    #[test]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: an unexpected variant panics"
    )]
    fn test_geometry_hint_tapered_ball() {
        let tool = TaperedBallEndmill::new(3.175, 15.0, 6.35, 25.0).unwrap();
        let hint = tool.geometry_hint();
        match hint {
            crate::feeds::ToolGeometryHint::TaperedBall {
                tip_radius,
                taper_angle_deg,
            } => {
                assert!((tip_radius - 3.175 / 2.0).abs() < 1e-10);
                assert!((taper_angle_deg - 15.0).abs() < 1e-10);
            }
            _ => panic!("expected TaperedBall hint, got {:?}", hint),
        }
    }

    #[test]
    fn test_tool_definition_delegates() {
        let cutter = Box::new(BallEndmill::new(10.0, 25.0));
        let td = ToolDefinition::new(cutter, 6.35, 45.0, 2, ToolMaterial::Carbide);
        // Trait methods delegate correctly
        assert!((td.diameter() - 10.0).abs() < 1e-10);
        assert!((td.radius() - 5.0).abs() < 1e-10);
        assert!((td.length() - 25.0).abs() < 1e-10);
        assert!((td.center_height() - 5.0).abs() < 1e-10);
        // Profile sampling delegates
        let pts = td.profile_points(4);
        assert_eq!(pts.len(), 5);
    }

    #[test]
    fn test_tool_definition_assembly_flat() {
        let cutter = Box::new(FlatEndmill::new(10.0, 25.0));
        let td = ToolDefinition::new(cutter, 6.35, 50.0, 2, ToolMaterial::Carbide);
        let asm = td.mounted(&crate::machine::head::HeadFit::default());
        assert!((asm.body().envelope_radius_mm() - 5.0).abs() < 1e-10);
        assert!((asm.body().flute_length_mm() - 25.0).abs() < 1e-10);
        assert!((asm.body().shank_diameter_mm() - 6.35).abs() < 1e-10);
        assert_eq!(asm.head()[0].radius_mm, Some(12.5), "the unmodelled head");
        // The holder face is at the stickout; the exposed shank fills the
        // rest above the flutes: 50 - 25.
        assert!((asm.body().holder_face_mm() - 50.0).abs() < 1e-10);
        assert!((asm.body().exposed_shank_length_mm() - 25.0).abs() < 1e-10);
    }

    #[test]
    fn test_tool_definition_assembly_tapered_ball_uses_shaft_radius() {
        // This is the bug regression: collision must use shaft_radius, not ball_radius
        let cutter = Box::new(TaperedBallEndmill::new(3.175, 15.0, 6.35, 25.0).unwrap());
        let td = ToolDefinition::new(cutter, 6.35, 50.0, 2, ToolMaterial::Carbide);
        let asm = td.mounted(&crate::machine::head::HeadFit::default());
        let radius = asm.body().envelope_radius_mm();
        // the cutter radius must be shaft_diameter/2 = 3.175, NOT ball_diameter/2 = 1.5875
        assert!(
            (radius - 6.35 / 2.0).abs() < 1e-10,
            "expected shaft_radius {}, got {}",
            6.35 / 2.0,
            radius
        );
    }

    #[test]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: an unexpected variant panics"
    )]
    fn test_tool_definition_geometry_hint() {
        let cutter = Box::new(BullNoseEndmill::new(10.0, 2.0, 25.0).unwrap());
        let td = ToolDefinition::new(cutter, 6.35, 50.0, 2, ToolMaterial::Carbide);
        match td.to_geometry_hint() {
            crate::feeds::ToolGeometryHint::Bull { corner_radius } => {
                assert!((corner_radius - 2.0).abs() < 1e-10);
            }
            other => panic!("expected Bull, got {:?}", other),
        }
    }

    #[test]
    fn tip_deflection_uniform_cylinder_matches_closed_form() {
        // Uniform 6 mm flat cantilever (shank diameter = cutter diameter,
        // cutting_length covers stickout). Closed-form for a cantilever
        // with point load at distance `a` from clamp, deflection at tip
        // x = L:  δ = F·a²·(3L − a) / (6·E·I)
        //
        // This test owns the NUMERICS — it proves the 64-segment mid-point
        // integration reproduces the analytic cantilever. It does not own the
        // section. The integrator bends an end mill on its EQUIVALENT
        // diameter (T-17), so the hand calculation must use the same section,
        // or the two sides describe different beams and the test stops
        // measuring the integrator. The VALUE of the fraction belongs to
        // `tests/the_bending_section_is_one_sourced_fraction_g_bendeq.rs`; this
        // test reads it from the same function so the two cannot drift.
        let cutter = Box::new(FlatEndmill::new(6.0, 60.0));
        let td = ToolDefinition::new(cutter, 6.0, 45.0, 2, ToolMaterial::Carbide);
        let force = 270.0;
        let axial_doc = 6.0;
        let l = 45.0;
        let a = l - axial_doc * 0.5;
        let d_bend = crate::feeds::predict::ENDMILL_EQUIVALENT_DIAMETER_FRACTION * 6.0;
        let i = std::f64::consts::PI * d_bend.powi(4) / 64.0;
        let e = 600_000.0;
        let expected = force * a * a * (3.0 * l - a) / (6.0 * e * i);
        let got = td.tip_deflection_mm(force, axial_doc, e);
        let rel_err = (got - expected).abs() / expected;
        assert!(
            rel_err < 0.01,
            "uniform cantilever integrator within 1%: got {got}, expected {expected}, rel_err={rel_err}"
        );
    }

    #[test]
    fn deflection_chain_matches_hand_calc_from_published_formulas() {
        // End-to-end external cross-check: the production deflection a user
        // sees (`feeds::predict::tip_deflection_from_engagement`) must equal
        // an independent hand calculation built from two published formulas
        // and nothing from the model internals:
        //   1. Wood force (Curti 2021 Table 5, helix 0, ruling B6):
        //      F = ap·(Ks_n·ρ·h + Int_n·ρ), h = fz·sin(θ_peak). At full
        //      immersion θ_peak = π/2 ⇒ h = fz. With a straight flute this
        //      is the peak of the engaged-edge sum (P11a). Ks_n and Int_n are the
        //      down-milling vertices of the printed quadratics, the upper
        //      envelope: c + b²/(4|a|).
        //   2. Textbook cantilever, point load at distance a from the clamp,
        //      tip deflection: δ = F·a²·(3L − a)/(6·E·I), a = L − ap/2.
        // Material/E are shared inputs (documented properties, not the thing
        // under test); the FORMULAS are what this pins. GenericHardwood reads
        // ρ = mean FPL SG (0.64, 0.54, 0.63) × 1000 × 1.12 at 12 % MC.
        use crate::material::{Material, WoodSpecies};
        let d = 6.0_f64;
        let l = 45.0_f64;
        // Uniform cylinder (cutting_length covers stickout) ⇒ the two-section
        // integrator reduces to the single-section textbook beam. A
        // straight flute (helix 0) puts the whole depth at one angle, so the
        // engaged-edge peak force (P11a) is one tooth at `phi = pi/2`, the
        // hand form below.
        let mut cutter = FlatEndmill::new(d, l);
        cutter.helix_deg = 0.0;
        let tool = ToolDefinition::new(Box::new(cutter), d, l, 2, ToolMaterial::Carbide);
        let mat = Material::SolidWood {
            species: WoodSpecies::GenericHardwood,
        };
        let e = tool.tool_material.youngs_modulus_n_per_mm2();
        let ap = 3.0_f64;
        let fz = 0.05_f64;
        let immersion = std::f64::consts::PI; // full slot

        // (1) hand force from the published wood equation.
        let h = fz; // sin(π/2) = 1
        let ks_n = 56e-3 + 5e-4_f64.powi(2) / (4.0 * 3e-6);
        let int_n = 47e-4 + 4e-5_f64.powi(2) / (4.0 * 3e-7);
        let rho = (0.64 + 0.54 + 0.63) / 3.0 * 1000.0 * 1.12;
        let force_hand = ap * (ks_n * rho * h + int_n * rho);
        // (2) hand beam from the textbook cantilever formula. The section is
        // the EQUIVALENT bending diameter, not the cutting diameter: an end
        // mill bends on its flute-relieved section (T-17). The published
        // FORMULA is what this test pins; the section fraction is a separate
        // published input, read from one place so the two cannot drift.
        let a = l - ap / 2.0;
        let d_bend = crate::feeds::predict::ENDMILL_EQUIVALENT_DIAMETER_FRACTION * d;
        let i = std::f64::consts::PI * d_bend.powi(4) / 64.0;
        let delta_hand_mm = force_hand * a * a * (3.0 * l - a) / (6.0 * e * i);

        // Production path (force model + integrated beam, the real code).
        let engagement = crate::feeds::engagement::Engagement::from_tool_cut(
            crate::feeds::envelope::CutPoint {
                ap_mm: ap,
                ae_mm: d,
            },
            &tool,
        );
        assert!(
            (engagement.psi_rad() - immersion).abs() < 1e-12,
            "a full slot"
        );
        let delta_model_mm =
            crate::feeds::predict::tip_deflection_from_engagement(&tool, &mat, &engagement, fz)
                .expect("modeled deflection");

        let rel_err = (delta_model_mm - delta_hand_mm).abs() / delta_hand_mm;
        assert!(
            rel_err < 0.01,
            "production deflection chain must match hand calc from published formulas within 1%: \
             model {delta_model_mm:.6} mm, hand {delta_hand_mm:.6} mm (force {force_hand:.2} N), \
             rel_err {rel_err:.4}"
        );
    }

    #[test]
    fn tip_deflection_two_segment_stepped_matches_hand_calc() {
        // Cutter diameter 6 mm, cutting_length 20 mm; shank 12 mm;
        // stickout 40 mm; load at axial_doc/2 = 5 from tip → a = 35.
        // Hand-derivation in the G13 plan: δ_tip = (F/E) × 41.917 mm³.
        //
        // T-17 re-derived that constant. The shank half of the integral does
        // not change; only the cutter region takes the equivalent bending
        // section (0.80 × 6 = 4.8 mm), so the constant rises by 1.9121 rather
        // than by the 2.4414 a uniform tool would take. The re-derivation
        // reproduces the ORIGINAL 41.917 to 0.003 % when it is run with the
        // solid 6 mm section, which is what makes it a check on the change
        // and not a fit to the new output.
        //   δ_tip = (F/E) × 80.149 mm³
        let cutter = Box::new(FlatEndmill::new(6.0, 20.0));
        let td = ToolDefinition::new(cutter, 12.0, 40.0, 2, ToolMaterial::Carbide);
        let force = 270.0;
        let axial_doc = 10.0;
        let e = 600_000.0;
        let expected = force * 80.149 / e;
        let got = td.tip_deflection_mm(force, axial_doc, e);
        let rel_err = (got - expected).abs() / expected;
        assert!(
            rel_err < 0.01,
            "stepped integrator within 1% of hand calc: got {got}, expected {expected}, rel_err={rel_err}"
        );
    }

    #[test]
    fn tip_deflection_tapered_ball_lies_between_shank_and_tip_limits() {
        // For a tapered ball with 2 mm tip / 6 mm shank, taper 7°,
        // cutting_length 35 mm, stickout 45 mm, the integrated tip
        // deflection should sit BETWEEN:
        //  - all-shank (uniform 6 mm cantilever) — stiffest bound
        //  - all-tip   (uniform 2 mm cantilever) — most-flexible bound
        // because the real profile transitions from 2 mm at the tip to
        // 6 mm at the top of the cutting region.
        //
        // The two bounds MUST carry the same cutting length (35 mm) as the
        // subject. They used to be built with 100 mm, which is longer than
        // the 45 mm stickout, so the whole beam counted as cutter region
        // while the real tool kept 10 mm of unrelieved shank. That was
        // invisible while the bending fraction was 1.0 and became wrong the
        // moment it was not: the bounds scaled by 2.441 and the subject by
        // 1.731, and the "stiffest" bound stopped being stiffest. Keep the
        // three geometries identical apart from the cutter profile, which is
        // the only thing this test is about.
        let tapered = Box::new(TaperedBallEndmill::new(2.0, 7.0, 6.0, 35.0).unwrap());
        let td_real = ToolDefinition::new(tapered, 6.0, 45.0, 2, ToolMaterial::Carbide);
        let td_shank = ToolDefinition::new(
            Box::new(FlatEndmill::new(6.0, 35.0)),
            6.0,
            45.0,
            2,
            ToolMaterial::Carbide,
        );
        let td_tip = ToolDefinition::new(
            Box::new(FlatEndmill::new(2.0, 35.0)),
            2.0,
            45.0,
            2,
            ToolMaterial::Carbide,
        );
        let force = 5.0;
        let axial_doc = 4.0;
        let e = 600_000.0;
        let real = td_real.tip_deflection_mm(force, axial_doc, e);
        let shank = td_shank.tip_deflection_mm(force, axial_doc, e);
        let tip = td_tip.tip_deflection_mm(force, axial_doc, e);
        assert!(
            shank < real && real < tip,
            "expected shank-limit {shank} < real {real} < tip-limit {tip}"
        );
    }

    #[test]
    fn tip_deflection_zero_force_is_zero() {
        let cutter = Box::new(FlatEndmill::new(6.0, 60.0));
        let td = ToolDefinition::new(cutter, 6.0, 45.0, 2, ToolMaterial::Carbide);
        assert_eq!(td.tip_deflection_mm(0.0, 6.0, 600_000.0), 0.0);
    }

    #[test]
    fn tip_deflection_carbide_stiffer_than_hss_by_3x() {
        // Same tool, same load, swap E. δ ∝ 1/E so the HSS deflection is 3×
        // the carbide deflection (200 vs 600 GPa).
        let cutter = Box::new(FlatEndmill::new(6.0, 60.0));
        let td = ToolDefinition::new(cutter, 6.0, 45.0, 2, ToolMaterial::Carbide);
        let carbide = td.tip_deflection_mm(100.0, 5.0, 600_000.0);
        let hss = td.tip_deflection_mm(100.0, 5.0, 200_000.0);
        let ratio = hss / carbide;
        assert!(
            (ratio - 3.0).abs() < 0.01,
            "HSS/Carbide deflection ratio should be 3.0, got {ratio}"
        );
    }

    /// The holder face is at `stickout` above the tip whatever the shank
    /// blank length is. Before the fix, a tool with cutting length plus
    /// shank length at or above the stickout had NO holder in the check.
    #[test]
    fn the_holder_face_is_at_the_stickout() {
        // The contact zones above the flutes with a width, as
        // `(bottom, radius)`, from the tip up (P22-0c-5: from the zones).
        fn bands_above_flutes(td: &ToolDefinition) -> Vec<(f64, f64)> {
            td.mounted(&crate::machine::head::HeadFit::default())
                .zones()
                .into_iter()
                .filter_map(|zone| match zone {
                    body::Zone::Contact(c) => match (c.kind, c.outer) {
                        (
                            body::ContactKind::Shank
                            | body::ContactKind::Holder
                            | body::ContactKind::Shoe,
                            body::ContactRadius::Mm(r),
                        ) => Some((c.span.bottom_mm, r)),
                        (body::ContactKind::Core | body::ContactKind::FluteTop, _)
                        | (_, body::ContactRadius::Shelf) => None,
                    },
                    body::Zone::Cutting(_) => None,
                })
                .collect()
        }
        // 25 + 20 = 45 >= stickout 30: the old model gave no holder.
        let td = ToolDefinition::new(
            Box::new(FlatEndmill::new(10.0, 25.0)),
            6.35,
            30.0,
            2,
            ToolMaterial::Carbide,
        );
        assert!((td.exposed_shank_length() - 5.0).abs() < 1e-10);
        let segs = bands_above_flutes(&td);
        assert_eq!(segs.len(), 2, "{segs:?}");
        assert!((segs[0].0 - 25.0).abs() < 1e-10, "shank above the flutes");
        assert!((segs[1].0 - 30.0).abs() < 1e-10, "holder face at stickout");
        assert!((segs[1].1 - 12.5).abs() < 1e-10);
        // Stickout shorter than the flutes: no exposed shank, the holder
        // face is still at the stickout.
        let short = ToolDefinition::new(
            Box::new(FlatEndmill::new(10.0, 25.0)),
            6.35,
            20.0,
            2,
            ToolMaterial::Carbide,
        );
        let segs = bands_above_flutes(&short);
        assert_eq!(segs.len(), 1, "{segs:?}");
        assert!((segs[0].0 - 20.0).abs() < 1e-10);
    }
}
