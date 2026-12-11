//! V-bit / cone cutter implementation.
//!
//! The tool has a flat tip face of radius `r_tip` (0.0 for a sharp bit)
//! and a cone flank of half angle `alpha` up to the radius `R` =
//! diameter / 2. The programmed Z is the flat tip face (operator ruling
//! 2026-12-11).
//!
//! Profile: height(r) = max(r - r_tip, 0) / tan(alpha) for r <= R.
//!
//! The three functions `vbit_cone_radius_at_height`,
//! `vbit_height_at_cone_radius` and `vbit_flank_height` are the only
//! formulas of the V-bit shape. The cutter, the stock table, the feeds,
//! the generators and the GUI read them (scan sentry
//! `one_vbit_shape_owner_g_vflattip`).
//!
//! Edge contact uses the hyperbola intersection approach from OpenCAMLib,
//! with the contact clamped to the tip disc.

use super::{
    CLPoint, ChipGeometry, EngagementError, EngagementMode, MillingCutter, ToolDimension,
    ToolGeometryError, flat_chip_geometry_for_radius,
};
use crate::geo::P3;

/// The radius of a V-bit cone at height `h` above the tip face, before the
/// clamp at the cutter radius: `r_tip + h tan(a)`. `tan_half_angle` is the
/// tangent of the half-angle; `tip_radius` is the radius of the flat tip
/// face (0.0 for a sharp bit).
///
/// F075 and the operator ruling of 2026-12-11: this function, with
/// [`vbit_height_at_cone_radius`] and [`vbit_flank_height`], is the ONE
/// model of the V-bit shape. The cutter, the stock table, the feeds hint,
/// the generators and the GUI read the shape through these three doors
/// only (scan sentry `one_vbit_shape_owner_g_vflattip`).
#[must_use]
pub fn vbit_cone_radius_at_height(tan_half_angle: f64, tip_radius: f64, h: f64) -> f64 {
    h * tan_half_angle + tip_radius
}

/// The height above the tip face at which the V-bit cone has the radius
/// `r`: `max(r - r_tip, 0) / tan(a)`. The tip face (radius `r_tip` or
/// less) is at height 0.
///
/// The same function gives the depth of a V groove of half width `r` (the
/// flank meets the groove edge at that depth): V-carve, chamfer, inlay and
/// edge clear call it for that.
///
/// The clamp keeps a NaN (`f64::max` drops it). With `tip_radius = 0.0`
/// the result has the bits of the sharp `r / tan(a)` for every `r >= 0`.
#[must_use]
pub fn vbit_height_at_cone_radius(tan_half_angle: f64, tip_radius: f64, r: f64) -> f64 {
    let excess = r - tip_radius;
    let excess = if excess < 0.0 { 0.0 } else { excess };
    excess / tan_half_angle
}

/// The height of the cone flank from the tip face to the cutter radius
/// `big_r`: `(R - r_tip) / tan(a)`. Where the flank meets the shaft.
#[must_use]
pub fn vbit_flank_height(tan_half_angle: f64, tip_radius: f64, big_r: f64) -> f64 {
    vbit_height_at_cone_radius(tan_half_angle, tip_radius, big_r)
}

/// Lead ruling 3 (VBIT_FLAT_TIP): an outline narrower than the flat tip
/// face is a finding, never a refusal. The ops have no finding type for it
/// yet (open point in `VBIT_FLAT_TIP_REPORT.md`), so they warn here. `op`
/// names the operation (`"V-carve"`, `"Inlay pocket"`).
pub(crate) fn warn_outline_inside_the_tip(op: &'static str, tip_radius: f64) {
    tracing::warn!(
        tip_radius_mm = tip_radius,
        "{op}: the outline is narrower than the flat tip face of the V-bit \
         everywhere, so the V-bit cuts nothing in it"
    );
}

/// Lead ruling 3 for a bevel: the bevel width plus the tip offset is not
/// more than the tip radius, so the tip cuts at the top and makes no
/// bevel. `op` names the operation (`"Chamfer"`, `"Edge clear"`).
pub(crate) fn warn_bevel_inside_the_tip(
    op: &'static str,
    tip_radius: f64,
    chamfer_width: f64,
    tip_offset: f64,
) {
    tracing::warn!(
        tip_radius_mm = tip_radius,
        chamfer_width_mm = chamfer_width,
        tip_offset_mm = tip_offset,
        "{op}: the chamfer width plus the tip offset is not more than the radius \
         of the flat tip face of the V-bit, so the tip cuts at the top and makes no bevel"
    );
}

#[derive(Debug, Clone)]
pub struct VBitEndmill {
    pub diameter: f64,
    /// Full included angle in degrees (e.g., 90° V-bit has half_angle = 45°)
    pub included_angle_deg: f64,
    pub cutting_length: f64,
    pub helix_deg: f64,
    /// The radius of the flat tip face (mm): half the stated tip diameter.
    /// 0.0 is a sharp V-bit. The programmed Z is the tip face (operator
    /// ruling 2026-12-11). Only [`VBitEndmill::new`] writes it.
    tip_radius: f64,
    // Precomputed trig values
    half_angle_rad: f64,
    tan_half_angle: f64,
}

impl VBitEndmill {
    /// Build a V-bit. Refuses a diameter, an included angle or a tip
    /// diameter outside its [`ToolDimension`] domain (F029: the angle used
    /// to be an `assert!` that panicked the GUI thread). The tip has no
    /// default: a sharp bit states `0.0`.
    pub fn new(
        diameter: f64,
        included_angle_deg: f64,
        tip_diameter: f64,
        cutting_length: f64,
    ) -> Result<Self, ToolGeometryError> {
        ToolDimension::Diameter.check(diameter, diameter)?;
        ToolDimension::IncludedAngle.check(included_angle_deg, diameter)?;
        ToolDimension::VTipDiameter.check(tip_diameter, diameter)?;
        let half_angle_rad = (included_angle_deg / 2.0).to_radians();
        let tan_half_angle = half_angle_rad.tan();
        Ok(Self {
            diameter,
            included_angle_deg,
            cutting_length,
            helix_deg: super::DEFAULT_HELIX_DEG,
            tip_radius: tip_diameter / 2.0,
            half_angle_rad,
            tan_half_angle,
        })
    }

    /// The radius of the flat tip face (mm). 0.0 for a sharp bit.
    #[must_use]
    pub fn tip_radius(&self) -> f64 {
        self.tip_radius
    }

    /// Half-angle in radians.
    fn half_angle(&self) -> f64 {
        self.half_angle_rad
    }

    /// The height of the flank from the tip face to the full radius (where
    /// the cone meets the shaft): `(R - r_tip) / tan(a)`.
    fn cone_height(&self) -> f64 {
        vbit_flank_height(self.tan_half_angle, self.tip_radius, self.radius())
    }
}

impl MillingCutter for VBitEndmill {
    fn profile_floor(&self) -> super::ProfileFloor {
        super::ProfileFloor::Off
    }
    fn diameter(&self) -> f64 {
        self.diameter
    }
    fn length(&self) -> f64 {
        self.cutting_length
    }
    fn helix_deg(&self) -> f64 {
        self.helix_deg
    }
    fn chip_geometry(
        &self,
        axial_doc_mm: f64,
        arc_engagement_radians: f64,
        feed_per_tooth_mm: f64,
        flute_count: u32,
        _mode: EngagementMode,
    ) -> Result<ChipGeometry, EngagementError> {
        // Only a literal zero-depth contact (the tip face) has no chip.
        // Any positive depth engages a finite cone band of radius
        // `r_tip + axial_doc · tan(half_angle)`, so V-carve cusps near
        // boundaries produce a small-but-real chip metric, not an error.
        if axial_doc_mm <= 0.0 {
            return Err(EngagementError::Unsupported {
                reason: "tip-only engagement — chip area undefined at single-point contact"
                    .to_owned(),
            });
        }
        flat_chip_geometry_for_radius(
            vbit_cone_radius_at_height(self.tan_half_angle, self.tip_radius, axial_doc_mm),
            self.helix_deg,
            axial_doc_mm,
            arc_engagement_radians,
            feed_per_tooth_mm,
            flute_count,
        )
    }
    fn geometry_hint(&self) -> crate::feeds::ToolGeometryHint {
        crate::feeds::ToolGeometryHint::VBit {
            included_angle: self.included_angle_deg,
            tip_diameter: self.flat_tip_diameter(),
        }
    }

    fn flat_tip_diameter(&self) -> f64 {
        2.0 * self.tip_radius
    }

    fn height_at_radius(&self, r: f64) -> Option<f64> {
        let big_r = self.radius();
        if r > big_r + 1e-10 {
            None
        } else {
            Some(vbit_height_at_cone_radius(
                self.tan_half_angle,
                self.tip_radius,
                r.min(big_r),
            ))
        }
    }

    /// VBIT_TABLE: the stock table reads this truncated cone exactly, with
    /// the bits of `self.tan_half_angle` and `self.tip_radius`, through
    /// the owner [`vbit_height_at_cone_radius`], as `height_at_radius` does.
    fn radial_form(&self) -> super::RadialForm {
        super::RadialForm::Cone {
            tan_half_angle: self.tan_half_angle,
            tip_radius: self.tip_radius,
        }
    }

    /// Engaged diameter at `axial_doc_mm`, used by the vendor-LUT
    /// chipload gate/lookup path.
    ///
    /// The trait-level twin of
    /// [`crate::feeds::ToolGeometryHint::engaged_diameter_at_doc`]'s `VBit`
    /// branch. Both read the cone width from [`vbit_cone_radius_at_height`]
    /// (F075); the parity sentry
    /// `feeds::tests::engaged_diameter_at_doc_matches_lookup_diameter_at_across_shapes`
    /// still holds the two clamps equal.
    fn lookup_diameter_at(&self, axial_doc_mm: f64) -> f64 {
        (2.0 * self.engagement_radius(axial_doc_mm)).clamp(0.0, self.diameter())
    }

    fn width_at_height(&self, h: f64) -> f64 {
        let big_r = self.radius();
        let w = vbit_cone_radius_at_height(self.tan_half_angle, self.tip_radius, h);
        w.min(big_r)
    }

    fn center_height(&self) -> f64 {
        self.cone_height()
    }
    fn normal_length(&self) -> f64 {
        0.0
    }
    fn xy_normal_length(&self) -> f64 {
        self.radius()
    }

    /// The rim at `R`, `(R - r_tip) / t` over the tip face, and the rim of
    /// the flat tip face at height 0 (design 2.6). A sharp bit has the rim
    /// only.
    fn facet_radius_vectors(&self) -> (super::RadiusVector, Option<super::RadiusVector>) {
        let rim = super::RadiusVector {
            xy: self.xy_normal_length(),
            normal: self.normal_length(),
            center_height: self.center_height(),
        };
        let tip = (self.tip_radius > 0.0).then_some(super::RadiusVector {
            xy: self.tip_radius,
            normal: 0.0,
            center_height: 0.0,
        });
        (rim, tip)
    }

    fn facet_drop(&self, cl: &mut CLPoint, tri: &crate::geo::Triangle) -> bool {
        let n = &tri.normal;
        if n.z.abs() < 1e-12 {
            return false;
        }

        let _alpha = self.half_angle();
        let big_r = self.radius();
        let nxy_len = (n.x * n.x + n.y * n.y).sqrt();

        // Two contact modes for a truncated cone:
        // Mode 1: Tip contact (the rim of the flat tip face, or the point of
        //         a sharp bit, touches the facet)
        // Mode 2: Conical surface contact (the rim at R touches the facet)

        let mut best_z = f64::NEG_INFINITY;
        let mut found = false;

        // Mode 1: Tip contact. The lowest point of the tip disc over a
        // sloped facet is on its rim, at `r_tip` down the slope (design
        // 2.5). A sharp bit or a level facet keeps CC = (cl.x, cl.y).
        let r_tip = self.tip_radius;
        let (tip_cc_x, tip_cc_y) = if r_tip > 0.0 && nxy_len > 1e-15 {
            (
                cl.x - r_tip * (n.x / nxy_len),
                cl.y - r_tip * (n.y / nxy_len),
            )
        } else {
            (cl.x, cl.y)
        };
        if tri.contains_point_xy(tip_cc_x, tip_cc_y)
            && let Some(cc_z) = tri.z_at_xy(tip_cc_x, tip_cc_y)
            && cc_z > best_z
        {
            best_z = cc_z;
            found = true;
        }

        // Mode 2: Conical surface contact
        // The cone contacts when the surface normal angle matches the cone angle.
        // Surface slope angle from horizontal = atan(nxy_len / n.z)
        // Cone half-angle from axis = alpha
        // Contact occurs when the slope angle complement matches alpha.
        //
        // Using the standard radiusvector formula with normal_length=0, xy_normal_length=R:
        // CC = CL - R * xyNormal, tip_z = cc_z - (R - r_tip) / tan(alpha)
        if nxy_len > 1e-15 {
            let xy_nx = n.x / nxy_len;
            let xy_ny = n.y / nxy_len;
            let cc_x = cl.x - big_r * xy_nx;
            let cc_y = cl.y - big_r * xy_ny;

            if tri.contains_point_xy(cc_x, cc_y)
                && let Some(cc_z) = tri.z_at_xy(cc_x, cc_y)
            {
                // tip_z = cc_z + rv_z - center_height
                // rv_z = normal_length * n.z = 0
                let tip_z = cc_z - self.center_height();
                if tip_z > best_z {
                    best_z = tip_z;
                    found = true;
                }
            }
        }

        if found {
            cl.update_z(best_z);
        }
        found
    }

    fn edge_drop(&self, cl: &mut CLPoint, p1: &P3, p2: &P3) {
        let alpha = self.half_angle();
        let tan_a = alpha.tan();
        let big_r = self.radius();
        // The sharp `L = R / tan(alpha)` of the hyperbola (design 2.5): the
        // slope of the flank does not depend on the tip.
        let ch = big_r / self.tan_half_angle;
        // The rim at R sits `(R - r_tip) / tan(alpha)` over the tip face.
        let flank = self.cone_height();
        let r_tip = self.tip_radius;
        let r_tip_sq = r_tip * r_tip;

        // Edge vector
        let dx = p2.x - p1.x;
        let dy = p2.y - p1.y;
        let dz = p2.z - p1.z;
        let edge_len_xy_sq = dx * dx + dy * dy;

        if edge_len_xy_sq < 1e-20 {
            return; // vertical edge
        }

        let edge_len_xy = edge_len_xy_sq.sqrt();

        // Parameter t for closest XY approach
        let t_closest = ((cl.x - p1.x) * dx + (cl.y - p1.y) * dy) / edge_len_xy_sq;

        // Perpendicular XY distance
        let px = p1.x + t_closest * dx;
        let py = p1.y + t_closest * dy;
        let d_sq = (cl.x - px) * (cl.x - px) + (cl.y - py) * (cl.y - py);

        if d_sq > big_r * big_r {
            return;
        }

        let _d = d_sq.sqrt();

        // Edge slope
        let slope = dz / edge_len_xy; // dz per unit XY distance along edge

        // Outermost cutter point at distance d from axis
        let xu = (big_r * big_r - d_sq).max(0.0).sqrt();

        // The cone profile at distance d from axis:
        // At XY distance d, the cone surface ranges from the tip (at height 0)
        // up along the slope. The cutter width at distance d from axis at
        // offset u along the edge is: sqrt(u^2 + d^2) from axis.
        // The cone height at that radius = sqrt(u^2 + d^2) / tan(alpha)
        //
        // The edge at offset u: z_edge = z_closest + (u/edge_len_xy) * dz
        //   where u is measured along the edge from the closest point.
        //
        // Contact where: cone_height(sqrt(u^2 + d^2)) = z_edge - tip_z
        // => sqrt(u^2 + d^2) / tan(alpha) = z_closest + u*slope - tip_z
        //
        // This is a hyperbola intersection problem.

        // Maximum slope of the cone cross-section at distance d:
        // mu = (ch/R) * xu / sqrt(xu^2 + d^2)  (simplified)
        // Actually: d(cone_height)/du = u / (tan(alpha) * sqrt(u^2 + d^2))
        // At u = xu: mu = xu / (tan(alpha) * sqrt(xu^2 + d^2)) = xu / (tan(alpha) * R)
        let mu = if big_r > 1e-10 {
            xu / (tan_a * big_r)
        } else {
            return;
        };

        // Case 1: |slope| <= mu — contact on the conical surface
        // Case 2: |slope| > mu — contact at the cone rim (circular edge at R)

        if slope.abs() <= mu + 1e-10 {
            // Contact on conical surface
            // Solve: sqrt(u^2 + d^2) / tan(alpha) + tip_z = z_closest + u * slope
            // Let L = 1/tan(alpha), rearrange:
            // L * sqrt(u^2 + d^2) = z_closest + u * slope - tip_z
            // Square both sides:
            // L^2 * (u^2 + d^2) = (z_closest + u*slope - tip_z)^2
            //
            // This is quadratic in u if we substitute tip_z.
            // Instead, use the parameterization from OpenCAMLib:
            // ccu = sign(slope) * sqrt(R^2 * slope^2 * d^2 / (L^2 - R^2 * slope^2))
            // where L = ch = R/tan(alpha), so L^2 = R^2/tan^2(alpha)

            let l_sq = ch * ch; // (R/tan(alpha))^2
            let denom = l_sq - big_r * big_r * slope * slope;
            if denom.abs() < 1e-15 {
                // Degenerate: slope matches cone angle exactly
                // Fall through to rim contact
            } else if denom > 0.0 {
                let ccu_sq = big_r * big_r * slope * slope * d_sq / denom;
                let ccu = ccu_sq.max(0.0).sqrt();
                // The disc clamp (design 2.5): with `d < r_tip` the edge
                // crosses the tip face, where the objective is `m u`, so its
                // maximum is at the disc boundary or past it.
                let ccu = if d_sq < r_tip_sq {
                    ccu.max((r_tip_sq - d_sq).sqrt())
                } else {
                    ccu
                };
                let ccu_signed = if slope >= 0.0 { ccu } else { -ccu };

                // Parameter along edge
                let dt = ccu_signed / edge_len_xy;
                let t = t_closest + dt;

                if (-1e-8..=1.0 + 1e-8).contains(&t) {
                    let cc_z = p1.z + t * dz;
                    // Distance from axis at contact
                    let r_contact = (ccu_signed * ccu_signed + d_sq).sqrt();
                    // Cone height at contact
                    let h_contact = vbit_height_at_cone_radius(tan_a, r_tip, r_contact);
                    let tip_z = cc_z - h_contact;
                    cl.update_z(tip_z);
                }

                // Also try the negative solution (opposite direction)
                if slope.abs() > 1e-10 {
                    let ccu_neg = -ccu_signed;
                    let dt = ccu_neg / edge_len_xy;
                    let t = t_closest + dt;
                    if (-1e-8..=1.0 + 1e-8).contains(&t) {
                        let cc_z = p1.z + t * dz;
                        let r_contact = (ccu_neg * ccu_neg + d_sq).sqrt();
                        let h_contact = vbit_height_at_cone_radius(tan_a, r_tip, r_contact);
                        let tip_z = cc_z - h_contact;
                        cl.update_z(tip_z);
                    }
                }
            }
        }

        // Case 2: Rim contact (at the circular edge where cone meets shaft)
        // Contact at u = ±xu (outermost point of cutter at distance d)
        for &sign in &[1.0, -1.0] {
            let u = sign * xu;
            let dt = u / edge_len_xy;
            let t = t_closest + dt;
            if (-1e-8..=1.0 + 1e-8).contains(&t) {
                let cc_z = p1.z + t * dz;
                let tip_z = cc_z - flank;
                cl.update_z(tip_z);
            }
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::geo::{P3, Triangle};

    #[test]
    fn test_vbit_construction() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        assert_eq!(tool.diameter, 10.0);
        assert_eq!(tool.included_angle_deg, 90.0);
        assert!((tool.half_angle() - std::f64::consts::FRAC_PI_4).abs() < 1e-10);
        assert_eq!(tool.radius(), 5.0);
    }

    /// F029: the constructor refuses; it does not assert.
    #[test]
    fn test_vbit_invalid_angle() {
        let err = VBitEndmill::new(10.0, 0.0, 0.0, 25.0).unwrap_err();
        assert_eq!(err.dimension, crate::tool::ToolDimension::IncludedAngle);
    }

    #[test]
    fn chip_geometry_returns_small_chip_near_tip() {
        // A shallow V-carve cusp (0.01 mm depth) engages a finite cone band
        // and must produce a real, positive chip metric rather than an
        // error — otherwise the cusp samples are silently dropped from the
        // chipload gate.
        let tool = VBitEndmill::new(12.0, 90.0, 0.0, 25.0).unwrap();
        let geom = tool
            .chip_geometry(
                0.01,
                std::f64::consts::FRAC_PI_2,
                0.03,
                2,
                EngagementMode::Climb,
            )
            .expect("shallow V-carve cusp produces a small chip");
        assert!(geom.max_chip_thickness_mm > 0.0);
    }

    #[test]
    fn chip_geometry_rejects_zero_depth_tip_point() {
        // Only the geometric tip point (zero depth) has no chip area.
        let tool = VBitEndmill::new(12.0, 90.0, 0.0, 25.0).unwrap();
        assert!(matches!(
            tool.chip_geometry(
                0.0,
                std::f64::consts::FRAC_PI_2,
                0.03,
                2,
                EngagementMode::Climb
            ),
            Err(EngagementError::Unsupported { .. })
        ));
    }

    #[test]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "test: an unexpected variant panics"
    )]
    fn flat_tip_diameter_comes_from_the_constructor() {
        use crate::tool::MillingCutter;
        let sharp = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        assert_eq!(sharp.flat_tip_diameter(), 0.0);
        assert_eq!(sharp.tip_radius(), 0.0);
        let tool = VBitEndmill::new(10.0, 90.0, 1.5, 25.0).unwrap();
        assert_eq!(tool.flat_tip_diameter(), 1.5);
        assert_eq!(tool.tip_radius(), 0.75);
        let err = VBitEndmill::new(10.0, 90.0, 10.0, 25.0).unwrap_err();
        assert_eq!(err.dimension, crate::tool::ToolDimension::VTipDiameter);
        match tool.geometry_hint() {
            crate::feeds::ToolGeometryHint::VBit { tip_diameter, .. } => {
                assert!((tip_diameter - 1.5).abs() < 1e-12);
            }
            other => panic!("expected VBit hint, got {other:?}"),
        }
    }

    #[test]
    fn chip_geometry_accepts_conical_surface() {
        let tool = VBitEndmill::new(12.0, 90.0, 0.0, 25.0).unwrap();
        let geom = tool
            .chip_geometry(
                2.0,
                std::f64::consts::FRAC_PI_2,
                0.03,
                2,
                EngagementMode::Climb,
            )
            .expect("v-bit cone geometry supported");
        assert!(geom.max_chip_thickness_mm > 0.0);
        assert!((2.0 * tool.half_angle().tan() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn test_vbit_profile_90deg() {
        // 90° V-bit: half_angle = 45°, tan(45°) = 1
        // height(r) = r / tan(45°) = r
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        assert!((tool.height_at_radius(0.0).unwrap()).abs() < 1e-10);
        assert!((tool.height_at_radius(1.0).unwrap() - 1.0).abs() < 1e-10);
        assert!((tool.height_at_radius(5.0).unwrap() - 5.0).abs() < 1e-10);
        assert!(tool.height_at_radius(5.5).is_none());
    }

    #[test]
    fn test_vbit_profile_60deg() {
        // 60° V-bit: half_angle = 30°, tan(30°) = 1/sqrt(3)
        // height(r) = r * sqrt(3)
        let tool = VBitEndmill::new(10.0, 60.0, 0.0, 25.0).unwrap();
        let expected = 3.0 * 3.0_f64.sqrt(); // r=3, h = 3*sqrt(3) ≈ 5.196
        let h = tool.height_at_radius(3.0).unwrap();
        assert!(
            (h - expected).abs() < 1e-10,
            "h={}, expected={}",
            h,
            expected
        );
    }

    #[test]
    fn test_vbit_width_at_height() {
        // 90° V-bit: width(h) = h * tan(45°) = h
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        assert!((tool.width_at_height(0.0)).abs() < 1e-10);
        assert!((tool.width_at_height(3.0) - 3.0).abs() < 1e-10);
        // Above cone height: clamped to R
        assert!((tool.width_at_height(10.0) - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_vbit_parameters_90deg() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        // center_height = R / tan(45°) = 5
        assert!((tool.center_height() - 5.0).abs() < 1e-10);
        assert_eq!(tool.normal_length(), 0.0);
        assert!((tool.xy_normal_length() - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_vbit_vertex_drop_center() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.vertex_drop(&mut cl, &P3::new(0.0, 0.0, 10.0));
        // height(0) = 0, CL.z = 10
        assert!((cl.z - 10.0).abs() < 1e-10);
    }

    #[test]
    fn test_vbit_vertex_drop_edge() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        let mut cl = CLPoint::new(0.0, 0.0);
        // Vertex at r=5 (edge), z=0
        tool.vertex_drop(&mut cl, &P3::new(5.0, 0.0, 0.0));
        // height(5) = 5 (for 90° V-bit), CL.z = 0 - 5 = -5
        assert!((cl.z - (-5.0)).abs() < 1e-10);
    }

    #[test]
    fn test_vbit_facet_drop_horizontal() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        let tri = Triangle::new(
            P3::new(-50.0, -50.0, 5.0),
            P3::new(50.0, -50.0, 5.0),
            P3::new(0.0, 50.0, 5.0),
        );
        let mut cl = CLPoint::new(0.0, 0.0);
        let hit = tool.facet_drop(&mut cl, &tri);
        assert!(hit);
        // Tip contact on horizontal surface: CL.z = surface_z = 5
        assert!((cl.z - 5.0).abs() < 1e-10, "cl.z = {}", cl.z);
    }

    #[test]
    fn test_vbit_facet_drop_sloped() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        // 45-degree slope
        let tri = Triangle::new(
            P3::new(-20.0, -50.0, -20.0),
            P3::new(50.0, -50.0, 50.0),
            P3::new(-20.0, 50.0, -20.0),
        );
        let mut cl = CLPoint::new(10.0, 0.0);
        let hit = tool.facet_drop(&mut cl, &tri);
        if hit {
            assert!(cl.z > f64::NEG_INFINITY);
        }
    }

    #[test]
    fn test_vbit_edge_drop_horizontal() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        // Horizontal edge along Y at x=3, z=0
        let p1 = P3::new(3.0, -10.0, 0.0);
        let p2 = P3::new(3.0, 10.0, 0.0);
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl, &p1, &p2);
        // Rim contact: u = xu = sqrt(25-9) = 4, tip_z = 0 - 5 = -5
        // Cone contact at d=3: ccu_sq = R^2*slope^2*d^2/(L^2-R^2*slope^2) with slope=0
        //   ccu_sq = 0 → contact at t_closest, r=d=3, h=3, tip_z = 0-3 = -3
        // Best is -3 (higher)
        assert!(
            (cl.z - (-3.0)).abs() < 1e-10,
            "cl.z = {}, expected -3.0",
            cl.z
        );
    }

    #[test]
    fn test_vbit_edge_out_of_range() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        let p1 = P3::new(10.0, -5.0, 0.0);
        let p2 = P3::new(10.0, 5.0, 0.0);
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl, &p1, &p2);
        assert_eq!(cl.z, f64::NEG_INFINITY);
    }

    #[test]
    fn test_vbit_edge_drop_sloped() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        // Sloped edge from (0,-5,0) to (0,5,10)
        let p1 = P3::new(0.0, -5.0, 0.0);
        let p2 = P3::new(0.0, 5.0, 10.0);
        let mut cl = CLPoint::new(3.0, 0.0);
        tool.edge_drop(&mut cl, &p1, &p2);
        assert!(
            cl.z > f64::NEG_INFINITY,
            "Should find contact on sloped edge"
        );
    }

    #[test]
    fn test_vbit_full_drop_cutter() {
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        let tri = Triangle::new(
            P3::new(-50.0, -50.0, 3.0),
            P3::new(50.0, -50.0, 3.0),
            P3::new(0.0, 50.0, 3.0),
        );
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.drop_cutter(&mut cl, &tri);
        // Tip touches horizontal surface at z=3
        assert!((cl.z - 3.0).abs() < 1e-10);
    }

    #[test]
    fn test_vbit_drop_on_hemisphere() {
        use crate::mesh::make_test_hemisphere;
        let hemisphere_r = 20.0;
        let mesh = make_test_hemisphere(hemisphere_r, 32);
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();

        let mut cl = CLPoint::new(0.0, 0.0);
        for face in &mesh.faces {
            tool.drop_cutter(&mut cl, face);
        }

        // V-bit tip at apex: vertex_drop gives z = hemisphere_r
        assert!(
            (cl.z - hemisphere_r).abs() < 1.0,
            "cl.z = {}, expected ~{}",
            cl.z,
            hemisphere_r
        );
    }

    #[test]
    fn test_vbit_edge_drop_near_zero_ccu_sq_no_nan() {
        // When the edge is nearly parallel to the cone slope, ccu_sq can be
        // very small or slightly negative due to floating-point rounding.
        // The .max(0.0) guard should prevent NaN from sqrt.
        let tool = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();

        // Horizontal edge at exactly d=0 (on the tool axis) — slope=0 produces ccu_sq=0
        let p1 = P3::new(0.0, -5.0, 0.0);
        let p2 = P3::new(0.0, 5.0, 0.0);
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl, &p1, &p2);
        assert!(
            !cl.z.is_nan(),
            "edge_drop should not produce NaN, got {}",
            cl.z
        );

        // Edge very close to the tool axis with a tiny slope
        let p1 = P3::new(0.001, -5.0, 0.0);
        let p2 = P3::new(0.001, 5.0, 1e-15);
        let mut cl2 = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl2, &p1, &p2);
        assert!(
            !cl2.z.is_nan(),
            "edge_drop with near-zero slope should not produce NaN, got {}",
            cl2.z
        );
    }

    #[test]
    fn test_vbit_steeper_profile() {
        // 60° V-bit has steeper sides than 90°
        let tool_90 = VBitEndmill::new(10.0, 90.0, 0.0, 25.0).unwrap();
        let tool_60 = VBitEndmill::new(10.0, 60.0, 0.0, 25.0).unwrap();

        // At same radius, 60° V-bit is taller
        let h_90 = tool_90.height_at_radius(3.0).unwrap();
        let h_60 = tool_60.height_at_radius(3.0).unwrap();
        assert!(
            h_60 > h_90,
            "60° V-bit should be taller: h_60={}, h_90={}",
            h_60,
            h_90
        );
    }
}
