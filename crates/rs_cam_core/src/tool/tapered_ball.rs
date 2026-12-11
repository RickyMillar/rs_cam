//! Tapered ball end mill (BallConeCutter) implementation.
//!
//! A composite cutter: hemispherical tip transitioning tangentially to a
//! conical taper. Used for 3D finishing where undercut clearance is needed.
//!
//! Profile:
//!   Ball region (r <= r_contact): height(r) = R_ball - sqrt(R_ball² - r²)
//!   Cone region (r > r_contact):  height(r) = r / tan(alpha) + cone_offset
//!
//! Where:
//!   R_ball = ball radius (tip)
//!   alpha = taper half-angle
//!   r_contact = R_ball * cos(alpha)  (tangent junction radius)
//!   h_contact = R_ball * (1 - sin(alpha))  (junction height)
//!   cone_offset = h_contact - r_contact / tan(alpha)  (Z shift for cone continuity)

use super::{
    CLPoint, ChipGeometry, EngagementError, EngagementMode, MillingCutter, ToolDimension,
    ToolGeometryError, flat_chip_geometry_for_radius,
};
use crate::geo::P3;

/// The radius of a ball-cone profile at height `h` above the tip, before the
/// clamp at the shaft. `sin_alpha`, `cos_alpha` and `tan_alpha` are of the
/// taper half-angle; the ball meets the cone at the tangent height
/// `tip_radius · (1 − sin α)`.
///
/// F075: the ONE copy of the ball-cone width. [`TaperedBallEndmill`] (its
/// `width_at_height`) and `feeds::ToolGeometryHint::engaged_diameter_at_doc`
/// (which holds only a hint, no cutter) both call it.
pub fn ball_cone_radius_at_height(
    tip_radius: f64,
    sin_alpha: f64,
    cos_alpha: f64,
    tan_alpha: f64,
    h: f64,
) -> f64 {
    let h_contact = tip_radius * (1.0 - sin_alpha);
    if h <= h_contact {
        // Ball region
        if h <= 0.0 {
            0.0
        } else if h >= tip_radius {
            tip_radius
        } else {
            (2.0 * tip_radius * h - h * h).max(0.0).sqrt()
        }
    } else {
        // Cone region
        let r_contact = tip_radius * cos_alpha;
        let cone_offset = h_contact - r_contact / tan_alpha;
        (h - cone_offset) * tan_alpha
    }
}

#[derive(Debug, Clone)]
pub struct TaperedBallEndmill {
    /// Ball tip diameter
    pub ball_diameter: f64,
    /// Shaft diameter at top of taper
    pub shaft_diameter: f64,
    /// Taper half-angle in degrees (from the tool axis)
    pub taper_half_angle_deg: f64,
    pub cutting_length: f64,
    pub helix_deg: f64,
    // Precomputed trig values
    tan_alpha: f64,
    sin_alpha: f64,
    cos_alpha: f64,
}

impl TaperedBallEndmill {
    /// Build a tapered ball. Refuses a tip diameter, a half-angle or a
    /// shaft diameter outside its [`ToolDimension`] domain (F029: these
    /// used to be `assert!`s that panicked the GUI thread).
    pub fn new(
        ball_diameter: f64,
        taper_half_angle_deg: f64,
        shaft_diameter: f64,
        cutting_length: f64,
    ) -> Result<Self, ToolGeometryError> {
        ToolDimension::Diameter.check(ball_diameter, ball_diameter)?;
        ToolDimension::TaperHalfAngle.check(taper_half_angle_deg, ball_diameter)?;
        ToolDimension::ShaftDiameter.check(shaft_diameter, ball_diameter)?;
        let alpha_rad = taper_half_angle_deg.to_radians();
        let (sin_alpha, cos_alpha) = alpha_rad.sin_cos();
        let tan_alpha = alpha_rad.tan();
        Ok(Self {
            ball_diameter,
            shaft_diameter,
            taper_half_angle_deg,
            cutting_length,
            helix_deg: super::DEFAULT_HELIX_DEG,
            tan_alpha,
            sin_alpha,
            cos_alpha,
        })
    }

    fn ball_radius(&self) -> f64 {
        self.ball_diameter / 2.0
    }

    fn shaft_radius(&self) -> f64 {
        self.shaft_diameter / 2.0
    }

    #[cfg(test)]
    fn alpha(&self) -> f64 {
        self.taper_half_angle_deg.to_radians()
    }

    /// Radius where ball meets cone tangentially.
    fn r_contact(&self) -> f64 {
        self.ball_radius() * self.cos_alpha
    }

    /// Height where ball meets cone tangentially.
    fn h_contact(&self) -> f64 {
        self.ball_radius() * (1.0 - self.sin_alpha)
    }

    /// Z offset applied to the cone region to ensure continuity.
    fn cone_offset(&self) -> f64 {
        self.h_contact() - self.r_contact() / self.tan_alpha
    }
}

impl MillingCutter for TaperedBallEndmill {
    /// G-DROPFLOOR: the tangent line of the ball at the junction,
    /// `L(rho) = rho / tan(alpha) + cone_offset`. Proof that
    /// `L(rho) <= height_at_radius(rho)` on `[0, shaft_radius]`:
    ///
    /// - Cone part (`rho >= r_contact`): `height_at_radius` is
    ///   `min(rho, r_max) / tan(alpha) + cone_offset`; it equals `L` up to
    ///   `r_max` (the drop reach is `shaft_radius() = r_max`).
    /// - Ball part (`rho <= r_contact`): the ball profile
    ///   `R - sqrt(R^2 - rho^2)` is convex, and `L` is its tangent at
    ///   `r_contact` (the slope there is `r_contact / sqrt(R^2 -
    ///   r_contact^2) = cos / sin = 1 / tan(alpha)`, the value
    ///   `h_contact = R (1 - sin)` is matched by `cone_offset`). A convex
    ///   function lies on or above each tangent line.
    ///
    /// `cone_offset = R (sin - 1) / sin < 0`, so `L(0) < 0`; the reader
    /// clamps the floor at 0 (`h >= 0`). The unit test
    /// `profile_floor_is_below_the_profile` samples this.
    fn profile_floor(&self) -> super::ProfileFloor {
        super::ProfileFloor::Line {
            tan_alpha: self.tan_alpha,
            offset: self.cone_offset(),
        }
    }
    fn diameter(&self) -> f64 {
        self.shaft_diameter // effective cutting diameter at widest point
    }
    fn geometry_hint(&self) -> crate::feeds::ToolGeometryHint {
        crate::feeds::ToolGeometryHint::TaperedBall {
            tip_radius: self.ball_radius(),
            taper_angle_deg: self.taper_half_angle_deg,
        }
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
        let transition = self.h_contact();
        if (axial_doc_mm - transition).abs() <= 0.05 {
            return Err(EngagementError::Unsupported {
                reason: "ball/cone transition zone".to_owned(),
            });
        }
        let effective_radius = if axial_doc_mm < transition {
            self.engagement_radius(axial_doc_mm)
        } else {
            (axial_doc_mm - self.cone_offset()) * self.tan_alpha
        };
        flat_chip_geometry_for_radius(
            effective_radius.min(self.shaft_radius()),
            self.helix_deg,
            axial_doc_mm,
            arc_engagement_radians,
            feed_per_tooth_mm,
            flute_count,
        )
    }

    fn height_at_radius(&self, r: f64) -> Option<f64> {
        let r_max = self.shaft_radius();
        if r > r_max + 1e-10 {
            return None;
        }

        let r_ball = self.ball_radius();
        let rc = self.r_contact();

        if r <= rc {
            // Ball region
            let r_clamped = r.min(r_ball);
            Some(r_ball - (r_ball * r_ball - r_clamped * r_clamped).max(0.0).sqrt())
        } else {
            // Cone region
            Some(r.min(r_max) / self.tan_alpha + self.cone_offset())
        }
    }

    /// Engaged diameter at `axial_doc_mm`, used by the vendor-LUT
    /// chipload gate/lookup path.
    ///
    /// The trait-level twin of
    /// [`crate::feeds::ToolGeometryHint::engaged_diameter_at_doc`]'s
    /// `TaperedBall` branch. Both read the ball-cone width from
    /// [`ball_cone_radius_at_height`] (F075); the parity sentry
    /// `feeds::tests::engaged_diameter_at_doc_matches_lookup_diameter_at_across_shapes`
    /// still holds the two clamps equal.
    fn lookup_diameter_at(&self, axial_doc_mm: f64) -> f64 {
        (2.0 * self.engagement_radius(axial_doc_mm)).clamp(0.0, self.diameter())
    }

    /// VBIT_TABLE: the tapered ball keeps the sampled table. Its ball part
    /// is convex in `dist_sq` (the chord reads on the safe side), and the
    /// chord error of its cone part is under 2e-6 mm (E4 of the design).
    fn radial_form(&self) -> super::RadialForm {
        super::RadialForm::Sampled
    }

    fn width_at_height(&self, h: f64) -> f64 {
        // The ball region never passes the tip radius, and the constructor
        // holds the shaft at least the tip, so the clamp acts on the cone
        // region only.
        ball_cone_radius_at_height(
            self.ball_radius(),
            self.sin_alpha,
            self.cos_alpha,
            self.tan_alpha,
            h,
        )
        .min(self.shaft_radius())
    }

    // For the composite cutter, the facet_drop uses different parameters
    // depending on which region the CC falls in. We override facet_drop
    // to handle both regions.

    fn center_height(&self) -> f64 {
        // Ball region center height (used by default facet_drop)
        self.ball_radius()
    }
    fn normal_length(&self) -> f64 {
        self.ball_radius()
    }
    fn xy_normal_length(&self) -> f64 {
        0.0
    }

    fn facet_drop(&self, cl: &mut CLPoint, tri: &crate::geo::Triangle) -> bool {
        let n = &tri.normal;
        if n.z.abs() < 1e-12 {
            return false;
        }

        let nxy_len = (n.x * n.x + n.y * n.y).sqrt();
        let r_ball = self.ball_radius();
        let r_shaft = self.shaft_radius();
        let rc = self.r_contact();

        let mut found = false;

        // Region 1: Ball contact (center_height=R_ball, normal_length=R_ball, xy_normal_length=0)
        {
            let cc_x = cl.x - r_ball * n.x;
            let cc_y = cl.y - r_ball * n.y;

            if tri.contains_point_xy(cc_x, cc_y)
                && let Some(cc_z) = tri.z_at_xy(cc_x, cc_y)
            {
                let rv_z = r_ball * n.z;
                let tip_z = cc_z + rv_z - r_ball;

                // Validate: CC must be in ball region (r <= r_contact from CL axis)
                let cc_dx = cc_x - cl.x;
                let cc_dy = cc_y - cl.y;
                let cc_r = (cc_dx * cc_dx + cc_dy * cc_dy).sqrt();
                if cc_r <= rc + 1e-8 {
                    cl.update_z(tip_z);
                    found = true;
                }
            }
        }

        // Region 2: Cone contact (center_height=cone_ch, normal_length=0, xy_normal_length=R_shaft)
        if nxy_len > 1e-15 {
            let xy_nx = n.x / nxy_len;
            let xy_ny = n.y / nxy_len;
            let cc_x = cl.x - r_shaft * xy_nx;
            let cc_y = cl.y - r_shaft * xy_ny;

            if tri.contains_point_xy(cc_x, cc_y)
                && let Some(cc_z) = tri.z_at_xy(cc_x, cc_y)
            {
                let cone_ch = r_shaft / self.tan_alpha + self.cone_offset();
                let tip_z = cc_z - cone_ch;

                // Validate: CC must be in cone region (r > r_contact from CL axis)
                let cc_dx = cc_x - cl.x;
                let cc_dy = cc_y - cl.y;
                let cc_r = (cc_dx * cc_dx + cc_dy * cc_dy).sqrt();
                if cc_r > rc - 1e-8 {
                    cl.update_z(tip_z);
                    found = true;
                }
            }
        }

        // The facet point under the axis: the tip can never sit lower than
        // it, so it is a valid lower bound. It is NOT a tangency on a sloped
        // facet, so it does not set `found`: `drop_cutter` skips a
        // triangle's edges and vertices when `found` is set, and at a mesh
        // boundary nothing else tests that edge. G-TIERBURIAL
        // (`planning/tiered_finish_2026-09-30/RESULTS.md`): on the rivmap100
        // board edge the tool sat 0.61 mm under the true floor. A level
        // facet is found by the ball-region test above (its contact is on
        // the axis).
        if tri.contains_point_xy(cl.x, cl.y)
            && let Some(cc_z) = tri.z_at_xy(cl.x, cl.y)
        {
            cl.update_z(cc_z);
        }

        found
    }

    fn edge_drop(&self, cl: &mut CLPoint, p1: &P3, p2: &P3) {
        // G-TIERBURIAL: the exact contact of the ball-and-cone profile
        // (`super::edge_drop_by_profile`). The ball part's argmax is the
        // tangent point of the sphere section, `w = m s / sqrt(1 + m^2)`,
        // valid while its radius is inside the ball region (`r_contact`).
        // Past it the cone's height rises `1 / tan(alpha)` per mm of radius,
        // and `d/dw [m w - rho / tan(alpha)] = 0` gives `w / rho = m tan(alpha)`,
        // `w = q d / sqrt(1 - q^2)` with `q = m tan(alpha)`; for `|q| >= 1`
        // the edge climbs faster than the cone and the contact is at the
        // shank rim (the clamp to `reach`).
        let r_ball = self.ball_radius();
        let rc = self.r_contact();
        let tan_a = self.tan_alpha;
        super::edge_drop_by_profile(
            cl,
            p1,
            p2,
            self.shaft_radius(),
            |rho| self.height_at_radius(rho).unwrap_or(f64::INFINITY),
            |d, m| {
                if d <= r_ball {
                    let s = (r_ball * r_ball - d * d).sqrt();
                    let w = m * s / (1.0 + m * m).sqrt();
                    if (d * d + w * w).sqrt() <= rc {
                        return w;
                    }
                }
                let q = m * tan_a;
                if q.abs() >= 1.0 {
                    return q.signum() * f64::INFINITY;
                }
                q * d / (1.0 - q * q).sqrt()
            },
        );
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::geo::{P3, Triangle};

    fn make_tool() -> TaperedBallEndmill {
        // 6mm ball tip, 10° taper, 12mm shaft
        TaperedBallEndmill::new(6.0, 10.0, 12.0, 30.0).unwrap()
    }

    /// G-DROPFLOOR: `profile_floor` is below `height_at_radius` on the whole
    /// drop reach, for the two fixture tools and the bit-identity tool of
    /// `tool::tests`. `h` increases, so `L(r) <= h(r) <= h(r2)` for each
    /// `r <= r2`. The allowance 1e-12 mm is the float rounding of the two
    /// formulas; it is 1e-8 of `DROP_CONTACT_SLACK_MM`, which the skip
    /// keeps as its headroom.
    #[test]
    fn profile_floor_is_below_the_profile() {
        for (ball, half_angle, shaft) in [(2.0, 5.7, 6.0), (4.0, 2.9, 6.0), (2.0, 5.0, 6.0)] {
            let tool = TaperedBallEndmill::new(ball, half_angle, shaft, 25.0).unwrap();
            let floor = tool.profile_floor();
            let r_max = tool.shaft_radius();
            let steps = (r_max / 1e-3).round() as usize;
            let mut worst = f64::NEG_INFINITY;
            let mut last_h = f64::NEG_INFINITY;
            for i in 0..=steps {
                let r = (i as f64 * 1e-3).min(r_max);
                let h = tool.height_at_radius(r).unwrap();
                let l = floor.at(r).unwrap();
                worst = worst.max(l - h);
                assert!(h >= last_h, "h decreases at r = {r}");
                last_h = h;
            }
            assert!(
                worst <= 1e-12,
                "floor above the profile by {worst} mm for ({ball}, {half_angle}, {shaft})"
            );
            assert!(floor.at(0.0).unwrap() < 0.0);
        }
    }

    #[test]
    fn test_tapered_ball_construction() {
        let tool = make_tool();
        assert_eq!(tool.ball_diameter, 6.0);
        assert_eq!(tool.ball_radius(), 3.0);
        assert_eq!(tool.shaft_radius(), 6.0);
        assert!((tool.alpha() - 10.0_f64.to_radians()).abs() < 1e-10);
    }

    /// F029: the constructor refuses; it does not assert.
    #[test]
    fn test_tapered_ball_invalid_angle() {
        let err = TaperedBallEndmill::new(6.0, 0.0, 12.0, 30.0).unwrap_err();
        assert_eq!(err.dimension, crate::tool::ToolDimension::TaperHalfAngle);
    }

    #[test]
    fn test_tapered_ball_shaft_too_small() {
        let err = TaperedBallEndmill::new(6.0, 10.0, 4.0, 30.0).unwrap_err();
        assert_eq!(err.dimension, crate::tool::ToolDimension::ShaftDiameter);
    }

    #[test]
    fn test_tapered_ball_junction() {
        let tool = make_tool();
        let rc = tool.r_contact();
        let hc = tool.h_contact();

        // Junction should be where ball and cone meet tangentially
        assert!(rc > 0.0 && rc < tool.ball_radius());
        assert!(hc > 0.0 && hc < tool.ball_radius());

        // Both formulas should give the same height at r_contact
        let h_ball =
            tool.ball_radius() - (tool.ball_radius() * tool.ball_radius() - rc * rc).sqrt();
        let h_cone = rc / tool.alpha().tan() + tool.cone_offset();
        assert!(
            (h_ball - h_cone).abs() < 1e-10,
            "Ball height {} != cone height {} at r_contact",
            h_ball,
            h_cone
        );
        assert!(
            (hc - h_ball).abs() < 1e-10,
            "h_contact {} != h_ball {} at junction",
            hc,
            h_ball
        );
    }

    #[test]
    fn test_tapered_ball_profile_continuous() {
        let tool = make_tool();
        let rc = tool.r_contact();

        // Profile should be continuous across the junction
        // At exactly r_contact, both formulas give the same value.
        // With a small step, the difference should be small (proportional to curvature mismatch).
        let h_at = tool.height_at_radius(rc).unwrap();
        let h_below = tool.height_at_radius(rc - 0.0001).unwrap();
        let h_above = tool.height_at_radius(rc + 0.0001).unwrap();
        assert!(
            (h_at - h_below).abs() < 0.01,
            "Below junction: h_at={}, h_below={}",
            h_at,
            h_below
        );
        assert!(
            (h_at - h_above).abs() < 0.01,
            "Above junction: h_at={}, h_above={}",
            h_at,
            h_above
        );
    }

    #[test]
    fn test_tapered_ball_profile_at_center() {
        let tool = make_tool();
        assert!((tool.height_at_radius(0.0).unwrap()).abs() < 1e-10);
    }

    #[test]
    fn test_tapered_ball_profile_at_shaft() {
        let tool = make_tool();
        let h = tool.height_at_radius(tool.shaft_radius()).unwrap();
        assert!(h > 0.0, "Height at shaft should be positive: {}", h);
        assert!(tool.height_at_radius(tool.shaft_radius() + 1.0).is_none());
    }

    #[test]
    fn test_tapered_ball_profile_monotonic() {
        let tool = make_tool();
        let r_max = tool.shaft_radius();
        let mut prev_h = 0.0;
        for i in 0..100 {
            let r = r_max * i as f64 / 99.0;
            let h = tool.height_at_radius(r).unwrap();
            assert!(
                h >= prev_h - 1e-10,
                "Profile not monotonic at r={}: h={} < prev_h={}",
                r,
                h,
                prev_h
            );
            prev_h = h;
        }
    }

    #[test]
    fn test_tapered_ball_width_at_height() {
        let tool = make_tool();
        // At h=0: width = 0 (ball tip)
        assert!(tool.width_at_height(0.0).abs() < 1e-10);
        // Width should increase with height
        let w1 = tool.width_at_height(1.0);
        let w2 = tool.width_at_height(2.0);
        assert!(w2 > w1, "Width should increase: w1={}, w2={}", w1, w2);
    }

    #[test]
    fn test_tapered_ball_vertex_drop_center() {
        let tool = make_tool();
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.vertex_drop(&mut cl, &P3::new(0.0, 0.0, 10.0));
        assert!((cl.z - 10.0).abs() < 1e-10);
    }

    #[test]
    fn test_tapered_ball_vertex_drop_ball_region() {
        let tool = make_tool();
        let mut cl = CLPoint::new(0.0, 0.0);
        // Small radius (in ball region)
        tool.vertex_drop(&mut cl, &P3::new(1.0, 0.0, 5.0));
        let expected_h = tool.height_at_radius(1.0).unwrap();
        assert!(
            (cl.z - (5.0 - expected_h)).abs() < 1e-10,
            "cl.z={}, expected={}",
            cl.z,
            5.0 - expected_h
        );
    }

    #[test]
    fn test_tapered_ball_vertex_drop_cone_region() {
        let tool = make_tool();
        let mut cl = CLPoint::new(0.0, 0.0);
        // At shaft edge
        tool.vertex_drop(&mut cl, &P3::new(tool.shaft_radius(), 0.0, 0.0));
        let expected_h = tool.height_at_radius(tool.shaft_radius()).unwrap();
        assert!(
            (cl.z - (0.0 - expected_h)).abs() < 1e-10,
            "cl.z={}, expected={}",
            cl.z,
            0.0 - expected_h
        );
    }

    #[test]
    fn test_tapered_ball_facet_drop_horizontal() {
        let tool = make_tool();
        let tri = Triangle::new(
            P3::new(-50.0, -50.0, 5.0),
            P3::new(50.0, -50.0, 5.0),
            P3::new(0.0, 50.0, 5.0),
        );
        let mut cl = CLPoint::new(0.0, 0.0);
        let hit = tool.facet_drop(&mut cl, &tri);
        assert!(hit);
        // Tip contact on horizontal: CL.z = surface_z = 5
        assert!((cl.z - 5.0).abs() < 1e-10, "cl.z = {}", cl.z);
    }

    #[test]
    fn test_tapered_ball_edge_drop_horizontal() {
        let tool = make_tool();
        // Edge within ball region
        let p1 = P3::new(1.0, -10.0, 0.0);
        let p2 = P3::new(1.0, 10.0, 0.0);
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl, &p1, &p2);
        assert!(
            cl.z > f64::NEG_INFINITY,
            "Should find ball-region edge contact"
        );
    }

    #[test]
    fn test_tapered_ball_edge_out_of_range() {
        let tool = make_tool();
        let p1 = P3::new(20.0, -5.0, 0.0);
        let p2 = P3::new(20.0, 5.0, 0.0);
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl, &p1, &p2);
        assert_eq!(cl.z, f64::NEG_INFINITY);
    }

    #[test]
    fn test_tapered_ball_full_drop_cutter() {
        let tool = make_tool();
        let tri = Triangle::new(
            P3::new(-50.0, -50.0, 3.0),
            P3::new(50.0, -50.0, 3.0),
            P3::new(0.0, 50.0, 3.0),
        );
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.drop_cutter(&mut cl, &tri);
        assert!((cl.z - 3.0).abs() < 1e-10);
    }

    #[test]
    fn test_tapered_ball_drop_on_hemisphere() {
        use crate::mesh::make_test_hemisphere;
        let hemisphere_r = 20.0;
        let mesh = make_test_hemisphere(hemisphere_r, 32);
        let tool = make_tool();

        let mut cl = CLPoint::new(0.0, 0.0);
        for face in &mesh.faces {
            tool.drop_cutter(&mut cl, face);
        }

        assert!(
            (cl.z - hemisphere_r).abs() < 1.0,
            "cl.z = {}, expected ~{}",
            cl.z,
            hemisphere_r
        );
    }

    #[test]
    fn test_tapered_ball_edge_drop_near_zero_discriminant_no_nan() {
        // When ccu_sq is near zero due to floating-point rounding,
        // the .max(0.0) guard should prevent NaN from sqrt.
        let tool = make_tool();
        let rc = tool.r_contact();

        // Edge in the cone region with near-zero slope — ccu_sq will be near zero
        let d = (rc + tool.shaft_radius()) / 2.0; // midway in cone region
        let p1 = P3::new(d, -5.0, 0.0);
        let p2 = P3::new(d, 5.0, 1e-15); // nearly zero slope
        let mut cl = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl, &p1, &p2);
        assert!(
            !cl.z.is_nan(),
            "edge_drop with near-zero slope should not produce NaN, got {}",
            cl.z
        );

        // Edge at exactly zero slope
        let p1 = P3::new(d, -5.0, 0.0);
        let p2 = P3::new(d, 5.0, 0.0);
        let mut cl2 = CLPoint::new(0.0, 0.0);
        tool.edge_drop(&mut cl2, &p1, &p2);
        assert!(
            !cl2.z.is_nan(),
            "edge_drop with zero slope should not produce NaN, got {}",
            cl2.z
        );
    }

    #[test]
    fn test_tapered_ball_lower_than_ball_at_edge() {
        // A tapered ball should reach lower than a plain ball at the same XY offset
        // because its cone region extends further from the axis.
        use crate::tool::BallEndmill;

        let ball = BallEndmill::new(6.0, 30.0);
        let tapered = make_tool(); // 6mm ball, 10° taper, 12mm shaft

        // Vertex at shaft radius (6mm from axis) at z=0
        let v = P3::new(6.0, 0.0, 0.0);

        let mut cl_ball = CLPoint::new(0.0, 0.0);
        let mut cl_tapered = CLPoint::new(0.0, 0.0);

        ball.vertex_drop(&mut cl_ball, &v);
        tapered.vertex_drop(&mut cl_tapered, &v);

        // Ball can't reach (6 > ball_radius=3), so no contact
        assert_eq!(cl_ball.z, f64::NEG_INFINITY);
        // Tapered can reach (6 = shaft_radius)
        assert!(
            cl_tapered.z > f64::NEG_INFINITY,
            "Tapered ball should reach vertices at shaft radius"
        );
    }
}
