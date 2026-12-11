//! Precomputed radial profile lookup table for milling cutters.

use crate::tool::{MillingCutter, RadialForm};

/// Standard sample count for [`RadialProfileLUT::from_cutter`].
///
/// The LUT samples uniformly in dist² over the FULL cutter radius, so a
/// small-tip tool on a wide shank concentrates almost no samples on the
/// tip: a Ø1 tip on a Ø6 shank puts ~7 of 256 bins on the tip sphere, and
/// linear interpolation of the convex ball cap then OVERSHOOTS by up to
/// ~18 µm at the ball-side contact distance for 70–75° slopes (P2.g
/// probe, 2026-07-09) — the dexel sim under-cuts terrain-parallel finish
/// passes by that amount. 4096 samples bound the same error at < 0.1 µm
/// through 80° for that geometry (error scales with the SQUARE of bin
/// width). Cost: about 64 KB per LUT (4098 heights and, K2, 4096 slope
/// terms of 8 bytes: (4098 + 4096) * 8 = 65 552 bytes), built once per
/// simulated toolpath. A cone table (VBIT_TABLE) holds no samples.
pub const LUT_SAMPLES: usize = 4096;

/// Precomputed radial profile lookup table for a cutter.
///
/// Indexes by dist_sq to avoid per-cell sqrt() calls. Bilinear interpolation
/// between samples gives sub-micron accuracy with 256+ samples for uniform
/// tools; use [`LUT_SAMPLES`] so small-tip tapered tools stay accurate too.
///
/// VBIT_TABLE: a cone (`MillingCutter::radial_form` is
/// [`RadialForm::Cone`]) gets no samples. The table reads
/// `sqrt(dist_sq) / tan_half_angle` exactly. A sampled table of the cone
/// `h(q) = c sqrt(q)` is concave in `q`, so each chord reads UNDER the cone
/// (up to `c R / 256` in bin 0).
pub struct RadialProfileLUT {
    radius_sq: f64,
    /// Every height inside the cutter radius is finite, `>= 0`, and
    /// non-decreasing. See [`RadialProfileLUT::profile_is_nonneg_total`].
    nonneg_total: bool,
    /// G-SIMCORE (P22-0a): the squared radius of the centre core that removes
    /// no stock, for a table built by `tool::body::cut_table` from a tool
    /// that does not cut at its centre. `None`: the whole disc
    /// cuts. See [`RadialProfileLUT::blade_ring_core_sq`].
    core_radius_sq: Option<f64>,
    /// The form of the profile. Only the shape decides it
    /// (`MillingCutter::radial_form`).
    form: Form,
}

/// The form of a table (VBIT_TABLE). A cone table has no bins, so the
/// compiler refuses a bin read on it.
enum Form {
    /// The sampled table of `height_at_radius`.
    Sampled(Sampled),
    /// `h(q) = max(sqrt(q) - tip_radius, 0) / tan_half_angle` exactly
    /// (`tool::vbit_height_at_cone_radius`).
    Cone {
        tan_half_angle: f64,
        tip_radius: f64,
    },
}

/// The bins of a sampled table.
struct Sampled {
    /// Height values indexed by dist_sq. Entry N corresponds to dist_sq = N / inv_step.
    heights: Vec<f64>,
    inv_step: f64, // num_samples / radius_sq
    /// K0: every bin slope `(h[i + 1] - h[i]) * inv_step` is exactly zero
    /// for `i` in `0..num_samples` (a flat end mill). The sentinel is not
    /// part of it. See [`RadialProfileLUT::lowest_surface_dist_sq`].
    all_bins_flat: bool,
    /// K2: the term `4.0 * b * b` of the search condition for each bin `i`
    /// in `0..num_samples`, with `b = (h[i + 1] - h[i]) * inv_step`. The
    /// search reads one value for each probe. See
    /// [`RadialProfileLUT::lowest_surface_dist_sq`].
    slope_terms: Vec<f64>,
    /// K1: the largest bin slope `(h[i + 1] - h[i]) * inv_step` for `i` in
    /// `0..num_samples`, in mm of height per mm² of `dist_sq`. See
    /// [`RadialProfileLUT::drop_model`].
    max_bin_slope: f64,
}

/// K1: how [`RadialProfileLUT::height_at_dist_sq`] can drop over a change
/// `dq >= 0` of `dist_sq` (apart from rounding).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DropModel {
    /// Drop <= slope * dq (mm per mm² of `dist_sq`): the largest bin slope
    /// of a sampled table. NaN when a sample is not finite.
    Linear(f64),
    /// Drop <= c * sqrt(dq), with c = 1 / tan_half_angle (a cone table).
    Sqrt(f64),
}

impl RadialProfileLUT {
    /// Build a LUT from any MillingCutter.
    pub fn from_cutter(cutter: &dyn MillingCutter, num_samples: usize) -> Self {
        let r = cutter.radius();
        let r_sq = r * r;
        let (tan_half_angle, tip_radius) = match cutter.radial_form() {
            RadialForm::Sampled => return Self::sampled(cutter, num_samples, r_sq),
            RadialForm::Cone {
                tan_half_angle,
                tip_radius,
            } => (tan_half_angle, tip_radius),
        };
        // VBIT_TABLE: `sqrt`, the subtraction of `r_tip`, the clamp at 0
        // and division by `t > 0` are monotone in f64 and give a value
        // `>= 0`, so a finite positive `t`, a tip inside the reach and a
        // finite reach make the cone total, non-negative and
        // non-decreasing at every query.
        let nonneg_total = tan_half_angle.is_finite()
            && tan_half_angle > 0.0
            && r_sq.is_finite()
            && tip_radius >= 0.0
            && tip_radius * tip_radius < r_sq;
        Self {
            radius_sq: r_sq,
            nonneg_total,
            core_radius_sq: None,
            form: Form::Cone {
                tan_half_angle,
                tip_radius,
            },
        }
    }

    /// The sampled table of `cutter` (every shape but the cone). The code
    /// and its order are those of the table before VBIT_TABLE.
    fn sampled(cutter: &dyn MillingCutter, num_samples: usize, r_sq: f64) -> Self {
        let inv_step = num_samples as f64 / r_sq;
        // num_samples + 2 to have room for interpolation at the boundary
        let mut heights = Vec::with_capacity(num_samples + 2);
        for i in 0..=num_samples {
            let dist_sq = i as f64 / inv_step;
            let dist = dist_sq.sqrt();
            match cutter.height_at_radius(dist) {
                Some(h) => heights.push(h),
                None => heights.push(f64::INFINITY),
            }
        }
        // Whether this profile satisfies the two properties the dexel
        // air-skip (PERF_REVIEW S2) needs — measured on the table that will
        // actually be queried, rather than assumed from the cutter shape.
        // Sampled over `0..=num_samples`, which is every index
        // `height_at_dist_sq` can read `h0` from for `dist_sq <= radius_sq`.
        let mut nonneg_total = true;
        let mut prev = f64::NEG_INFINITY;
        for &h in heights.iter() {
            if !(h.is_finite() && h >= 0.0 && h >= prev) {
                nonneg_total = false;
                break;
            }
            prev = h;
        }
        // K0: the bins that `lowest_surface_dist_sq` reads are `0..n` with
        // `n = num_samples`; bin `i` reads the samples `i` and `i + 1`. The
        // windows of the samples `0..=num_samples` are exactly these bins,
        // before the sentinel goes in. The slope expression is the one of
        // the search.
        let all_bins_flat = heights
            .windows(2)
            .all(|w| matches!(w, [h0, h1] if (h1 - h0) * inv_step == 0.0));
        // K2: the same windows give the slope term of each bin. `b` is the
        // slope expression of the search, and `4.0 * b * b` parses as
        // `(4.0 * b) * b`, the order of the condition of the search.
        let slope_terms = heights
            .windows(2)
            .map(|w| match w {
                [h0, h1] => {
                    let b = (h1 - h0) * inv_step;
                    4.0 * b * b
                }
                _ => 0.0,
            })
            .collect();
        // K1: the same windows and the same slope expression. A NaN slope
        // (a table that is not total) gives NaN, and the K1 skip then never
        // fires; it also needs `nonneg_total`.
        let max_bin_slope = heights
            .windows(2)
            .map(|w| match w {
                [h0, h1] => (h1 - h0) * inv_step,
                _ => 0.0,
            })
            .fold(0.0_f64, |m, b| if b > m || b.is_nan() { b } else { m });
        // Extra sentinel for interpolation past the last sample
        heights.push(f64::INFINITY);
        Self {
            radius_sq: r_sq,
            nonneg_total,
            core_radius_sq: None,
            form: Form::Sampled(Sampled {
                heights,
                inv_step,
                all_bins_flat,
                slope_terms,
                max_bin_slope,
            }),
        }
    }

    /// K1: how the table can drop over a change of `dist_sq`.
    ///
    /// - A sampled table interpolates linearly in `dist_sq`, so it changes
    ///   by at most its largest bin slope times the change
    ///   ([`DropModel::Linear`]). A ball of radius `R` gives about
    ///   `sqrt(num_samples) / R` in its last bin. NaN when a sample is not
    ///   finite; the K1 skip then never fires.
    /// - A cone table reads `c sqrt(q)` with `c = 1 / tan_half_angle`, and
    ///   `c sqrt(q) - c sqrt(q - d) <= c sqrt(d)` for `0 <= d <= q`
    ///   ([`DropModel::Sqrt`]).
    #[inline]
    pub fn drop_model(&self) -> DropModel {
        match &self.form {
            Form::Sampled(s) => DropModel::Linear(s.max_bin_slope),
            Form::Cone { tan_half_angle, .. } => DropModel::Sqrt(1.0 / tan_half_angle),
        }
    }

    /// K1: the height `r_tip / t` that the flat tip of a cone table lifts
    /// the flank (`h(q) = sqrt(q)/t - r_tip/t` above the tip face). The
    /// skip floor adds it to its margin (`SurfaceSkipFloor::new`). 0.0 for
    /// a sampled table and for a sharp cone. The lift is the height of the
    /// sharp cone at `r_tip`: the owner with the tip 0.
    #[inline]
    pub fn cone_tip_lift(&self) -> f64 {
        match &self.form {
            Form::Sampled(_) => 0.0,
            Form::Cone {
                tan_half_angle,
                tip_radius,
            } => crate::tool::vbit_height_at_cone_radius(*tan_half_angle, 0.0, *tip_radius),
        }
    }

    /// This table with the blade ring of a tool that does not cut at its
    /// centre (G-SIMCORE, P22-0a): only the ring `core_r <= r <= R` cuts,
    /// to the blade bottom (the tip); the core removes no stock.
    ///
    /// The ring does not change the height of the removal surface where it
    /// cuts (that stays `tip + h(r)` of the envelope). It changes which
    /// cells a stamp cuts, so the stamp kernels read it through their
    /// coverage functions (`dexel_stock::stamping::ring_segment_cell_coverage`).
    /// The ring cuts a subset of what the envelope cuts, at the same
    /// surface, so [`Self::profile_is_nonneg_total`] and the air-skip it
    /// guards stay exact.
    ///
    /// P22-0c-2: only the body builds it (`tool::body::cut_table`); the
    /// core radius is the body's. The ring is the same for each form.
    #[must_use]
    pub(crate) fn with_blade_ring(mut self, core_r: f64) -> Self {
        if core_r.is_finite() && core_r > 0.0 {
            self.core_radius_sq = Some((core_r * core_r).min(self.radius_sq));
        }
        self
    }

    /// The squared radius of the centre core that removes no stock, or
    /// `None` when the whole disc cuts (G-SIMCORE). Only
    /// `tool::body::cut_table` sets it.
    #[inline]
    pub fn blade_ring_core_sq(&self) -> Option<f64> {
        self.core_radius_sq
    }

    /// `true` when the profile is **total** (defined everywhere inside the
    /// cutter radius) and **non-negative and non-decreasing** in radius.
    ///
    /// This is the precondition the dexel simulator's air-skip rests on
    /// (`PERF_REVIEW.md` S2). The skip's argument is that a stamp whose
    /// *lowest* tip position already sits at or above the material top cannot
    /// remove anything, because the removal surface is `tip + h(d)` and
    /// `h(d) >= 0`. Three things have to hold for that to be an *exact*
    /// statement about this code rather than about the geometry:
    ///
    /// * **`h >= 0`** — otherwise the cutter surface can dip BELOW the tip and
    ///   a stamp the skip declared inert would have cut.
    /// * **non-decreasing** — the interpolation `h0 + frac·(h1 − h0)` is then
    ///   `>= h0 >= 0` in `f64` as well as over the reals. Without it, a
    ///   descending pair can round the interpolated value a few ULP below
    ///   `h1`, and "`h >= 0` at the samples" would not give "`h >= 0` at the
    ///   query".
    /// * **total** — [`Self::height_at_dist_sq`] returns `None` where the
    ///   table holds `INFINITY`, and the stamp kernels treat `None` as "this
    ///   cell contributes nothing at all", which is NOT the same as "this cell
    ///   is inert" once the skip has to reproduce the kernel's accumulator
    ///   arithmetic.
    ///
    /// Every cutter shape in [`crate::tool`] satisfies all three
    /// (`radial_profile_nonneg_total_holds_for_every_shipped_shape`); the flag
    /// exists so that one which does not simply turns the optimisation off
    /// instead of turning it wrong. A cone table holds the three for a
    /// finite `tan_half_angle > 0` (see [`Self::from_cutter`]).
    #[inline]
    pub fn profile_is_nonneg_total(&self) -> bool {
        self.nonneg_total
    }

    /// Look up the cutter height at a given dist_sq (no sqrt needed for a
    /// sampled table). Returns None if outside the cutter radius.
    #[inline]
    pub fn height_at_dist_sq(&self, dist_sq: f64) -> Option<f64> {
        if dist_sq > self.radius_sq {
            return None;
        }
        let s = match &self.form {
            Form::Sampled(s) => s,
            // VBIT_TABLE: for `dist_sq <= radius_sq` the root is at most
            // `R`, so this value has the bits of the shape's
            // `height_at_radius(dist_sq.sqrt())`: both call the owner.
            Form::Cone {
                tan_half_angle,
                tip_radius,
            } => {
                return Some(crate::tool::vbit_height_at_cone_radius(
                    *tan_half_angle,
                    *tip_radius,
                    dist_sq.sqrt(),
                ));
            }
        };
        let idx_f = dist_sq * s.inv_step;
        let idx = idx_f as usize;
        let frac = idx_f - idx as f64;
        #[expect(
            clippy::indexing_slicing,
            reason = "dist_sq <= radius_sq guarantees idx+1 is within heights.len()"
        )]
        let h0 = s.heights[idx];
        #[expect(
            clippy::indexing_slicing,
            reason = "dist_sq <= radius_sq guarantees idx+1 is within heights.len()"
        )]
        let h1 = s.heights[idx + 1];
        if h0 == f64::INFINITY {
            return None;
        }
        // Linearly interpolate; if h1 is INFINITY, just use h0 (at boundary)
        let h = if h1 == f64::INFINITY {
            h0
        } else {
            h0 + frac * (h1 - h0)
        };
        Some(h)
    }

    /// The squared radius of the cutter.
    #[inline]
    pub fn radius_sq(&self) -> f64 {
        self.radius_sq
    }

    /// G-SWEPTSLOPE: the squared distance `q` from the tool axis at which
    /// the cutter surface over a cell is lowest while the tool moves along a
    /// straight sloped line.
    ///
    /// The cell lies at the perpendicular distance `sqrt(p_sq)` from the
    /// line in the plane, and the tip moves `k` along the ray axis per mm of
    /// planar travel (`k_sq = k^2`). With `u` the planar distance from the
    /// foot of the perpendicular, the surface over the cell is
    /// `k u + H(p_sq + u^2)` (`H` is this table).
    ///
    /// A sampled table is linear in `q` between two samples. For a profile
    /// `h(d)` that is convex and non-decreasing the surface is convex in
    /// `u`, so its lowest point is the first `q` where
    /// `4 H'(q)^2 (q - p_sq) >= k_sq` (the slope of `H(p_sq + u^2)` meets
    /// `|k|`). Inside one bin `H'` is constant, so the stationary point
    /// there is exact for the table: `u^2 = k_sq / (4 H'^2)`.
    ///
    /// A cone table (VBIT_TABLE) reads `F(u) = -|k| u + c sqrt(p_sq + u^2)`
    /// with `c = 1 / t`, which is convex in `u`. Its stationary point is
    /// `q* = p_sq / (1 - k_sq t^2)` when `k_sq t^2 < 1`.
    ///
    /// The search covers `q` in `[q_lo, radius_sq]` (`q_lo >= p_sq`; a
    /// blade ring starts at its core). No bin meets the condition (a flat
    /// end mill; a cone steeper than its flank): the lowest point is at the
    /// edge of reach, `radius_sq`. The result is always a point the cutter
    /// reaches. A chord table of a concave `h(q)` reads UNDER the true
    /// surface; the cone form ends that error, and the sampled shapes are
    /// convex in `q` except the cone part of a tapered ball, which errs by
    /// less than 2e-6 mm. `None`: the table is not total (the stamp kernels
    /// then keep the projection rule) or `q_lo` is out of reach.
    pub fn lowest_surface_dist_sq(&self, p_sq: f64, k_sq: f64, q_lo: f64) -> Option<f64> {
        // Written so that a NaN argument also returns `None`.
        let in_reach = q_lo <= self.radius_sq && q_lo >= p_sq;
        if !self.nonneg_total || !in_reach {
            return None;
        }
        let s = match &self.form {
            Form::Sampled(s) => s,
            Form::Cone {
                tan_half_angle,
                tip_radius,
            } => {
                let t = *tan_half_angle;
                let r_tip_sq = tip_radius * tip_radius;
                // The order gives the special values: a NaN `k_sq` gives NaN
                // `a` and `radius_sq`; `+inf` gives `radius_sq`; a level or
                // negative `k_sq` gives `q_lo` (no lead). A move steeper
                // than the flank (`a >= 1`) is lowest at the edge of reach.
                // Over the tip face (`q < r_tip_sq`) the surface is level,
                // so `F` falls with `u` there and the lowest point is at
                // `r_tip_sq` or past it. A sharp cone (`r_tip_sq = 0`) keeps
                // the bits of `q*` (a NaN `q*` also stays).
                let a = k_sq * (t * t);
                let q = if a < 1.0 {
                    if k_sq > 0.0 {
                        let q_star = p_sq / (1.0 - a);
                        let q_star = if q_star < r_tip_sq { r_tip_sq } else { q_star };
                        q_star.clamp(q_lo, self.radius_sq)
                    } else {
                        q_lo
                    }
                } else {
                    self.radius_sq
                };
                return Some(q);
            }
        };
        // `heights` holds the samples 0..=n and one sentinel.
        let n = s.heights.len().checked_sub(2)?;
        if n == 0 {
            return None;
        }
        // K0: with every bin slope `b == 0.0`, the left side of the condition
        // is `0.0` (or NaN when `q1 - p_sq` is infinite). For `k_sq > 0.0`
        // the condition is then false in every bin, so the search ends at
        // `lo == n` and returns `radius_sq`. A NaN, zero or negative `k_sq`
        // takes the search.
        if s.all_bins_flat && k_sq > 0.0 {
            return Some(self.radius_sq);
        }
        let step = 1.0 / s.inv_step;
        // The slope of `H` in bin `i` (between samples `i` and `i + 1`).
        let slope = |i: usize| -> f64 {
            match (s.heights.get(i), s.heights.get(i + 1)) {
                (Some(h0), Some(h1)) => (h1 - h0) * s.inv_step,
                _ => 0.0,
            }
        };
        // K2: `slope_terms[i]` holds the bits of `4.0 * b * b` with
        // `b = slope(i)`. A missing entry reads `0.0`, the term of the
        // slope `0.0` that `slope` gives for a missing sample.
        let holds = |i: usize| -> bool {
            let c = s.slope_terms.get(i).copied().unwrap_or(0.0);
            let q1 = (i + 1) as f64 * step;
            c * (q1 - p_sq) >= k_sq
        };
        // The first bin in `first..n` where the condition holds.
        let first = ((q_lo * s.inv_step) as usize).min(n - 1);
        let (mut lo, mut hi) = (first, n);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if holds(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        if lo >= n {
            return Some(self.radius_sq);
        }
        let b = slope(lo);
        let bin_lo = (lo as f64 * step).max(q_lo);
        let bin_hi = ((lo + 1) as f64 * step).min(self.radius_sq);
        if bin_lo > bin_hi {
            return Some(bin_hi.max(q_lo).min(self.radius_sq));
        }
        let q = if b > 0.0 {
            p_sq + k_sq / (4.0 * b * b)
        } else {
            bin_lo
        };
        Some(q.clamp(bin_lo, bin_hi))
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::tool::TaperedBallEndmill;
    use crate::tool::{BallEndmill, BullNoseEndmill, FlatEndmill, MillingCutter, VBitEndmill};

    /// The bins of a sampled table. The K0 and K2 sentries read only
    /// sampled tables; a cone table here is a defect of the test.
    fn bins(lut: &RadialProfileLUT) -> &Sampled {
        let Form::Sampled(s) = &lut.form else {
            unreachable!("a K0 or K2 table must be a sampled table")
        };
        s
    }

    /// The S2 air-skip is gated on [`RadialProfileLUT::profile_is_nonneg_total`],
    /// and a gate that silently reads `false` everywhere would disable the
    /// optimisation without failing anything. This asserts the flag is
    /// actually TRUE for every cutter shape the crate ships, across a spread
    /// of sizes — including the small-tip tapered ball, whose profile is
    /// piecewise (ball then cone) and is the one plausible candidate for a
    /// float-noise dip at the junction.
    ///
    /// If a future shape legitimately fails this, the correct response is to
    /// exclude that shape here with a reason — **not** to weaken the flag,
    /// which is what makes the skip exact.
    #[test]
    fn radial_profile_nonneg_total_holds_for_every_shipped_shape() {
        let shapes: Vec<(&str, Box<dyn MillingCutter>)> = vec![
            ("flat_6", Box::new(FlatEndmill::new(6.0, 25.0))),
            ("flat_0p5", Box::new(FlatEndmill::new(0.5, 6.0))),
            ("ball_6", Box::new(BallEndmill::new(6.0, 25.0))),
            ("ball_1", Box::new(BallEndmill::new(1.0, 8.0))),
            (
                "bullnose_6r1",
                Box::new(BullNoseEndmill::new(6.0, 1.0, 25.0).unwrap()),
            ),
            (
                "bullnose_12r3",
                Box::new(BullNoseEndmill::new(12.0, 3.0, 40.0).unwrap()),
            ),
            (
                "vbit_60",
                Box::new(VBitEndmill::new(12.7, 60.0, 0.0, 20.0).unwrap()),
            ),
            (
                "vbit_90",
                Box::new(VBitEndmill::new(25.4, 90.0, 0.0, 20.0).unwrap()),
            ),
            (
                "tapered_ball_1_7deg",
                Box::new(TaperedBallEndmill::new(1.0, 7.0, 6.0, 25.0).unwrap()),
            ),
            (
                "tapered_ball_0p5_3deg",
                Box::new(TaperedBallEndmill::new(0.5, 3.0, 6.0, 30.0).unwrap()),
            ),
        ];
        for (name, cutter) in shapes {
            let lut = RadialProfileLUT::from_cutter(cutter.as_ref(), LUT_SAMPLES);
            assert!(
                lut.profile_is_nonneg_total(),
                "{name}: profile_is_nonneg_total() is false — the S2 dexel \
                 air-skip silently disables itself for this shape"
            );
            // And the property the flag stands for, checked at the query
            // surface rather than at the samples.
            let mut prev = f64::NEG_INFINITY;
            for i in 0..=4096 {
                let d_sq = lut.radius_sq() * i as f64 / 4096.0;
                let h = lut
                    .height_at_dist_sq(d_sq)
                    .expect("total profile answers everywhere inside the radius");
                assert!(h >= 0.0, "{name}: h({d_sq}) = {h} < 0");
                assert!(h >= prev, "{name}: h decreased at d_sq={d_sq}");
                prev = h;
            }
            // VBIT_TABLE (I5): past the edge the table answers `None` for
            // each form.
            let past = lut.radius_sq() * (1.0 + 1e-12);
            assert!(
                lut.height_at_dist_sq(past).is_none(),
                "{name}: the table answers past the cutter radius"
            );
        }
    }

    /// K0 reference: the body of `lowest_surface_dist_sq` before the flat
    /// fast path (HEAD `e2089b491`). Do not change it; the sentry compares
    /// the live function with it bit for bit.
    fn reference_lowest_surface_dist_sq(
        lut: &RadialProfileLUT,
        p_sq: f64,
        k_sq: f64,
        q_lo: f64,
    ) -> Option<f64> {
        let in_reach = q_lo <= lut.radius_sq && q_lo >= p_sq;
        if !lut.nonneg_total || !in_reach {
            return None;
        }
        let s = bins(lut);
        let n = s.heights.len().checked_sub(2)?;
        if n == 0 {
            return None;
        }
        let step = 1.0 / s.inv_step;
        let slope = |i: usize| -> f64 {
            match (s.heights.get(i), s.heights.get(i + 1)) {
                (Some(h0), Some(h1)) => (h1 - h0) * s.inv_step,
                _ => 0.0,
            }
        };
        let holds = |i: usize| -> bool {
            let b = slope(i);
            let q1 = (i + 1) as f64 * step;
            4.0 * b * b * (q1 - p_sq) >= k_sq
        };
        let first = ((q_lo * s.inv_step) as usize).min(n - 1);
        let (mut lo, mut hi) = (first, n);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if holds(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        if lo >= n {
            return Some(lut.radius_sq);
        }
        let b = slope(lo);
        let bin_lo = (lo as f64 * step).max(q_lo);
        let bin_hi = ((lo + 1) as f64 * step).min(lut.radius_sq);
        if bin_lo > bin_hi {
            return Some(bin_hi.max(q_lo).min(lut.radius_sq));
        }
        let q = if b > 0.0 {
            p_sq + k_sq / (4.0 * b * b)
        } else {
            bin_lo
        };
        Some(q.clamp(bin_lo, bin_hi))
    }

    /// The input values of the K0 sentry for one table: the special values,
    /// fractions of the reach, and bin edges with one ulp each side.
    fn k0_values(lut: &RadialProfileLUT) -> Vec<f64> {
        let r_sq = lut.radius_sq;
        let step = 1.0 / bins(lut).inv_step;
        let mut v = vec![
            0.0,
            -0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            -f64::MIN_POSITIVE,
            1e-300,
            -1e-300,
            f64::MAX,
            f64::MIN,
            -1.0,
            -1e9,
            r_sq,
            r_sq.next_up(),
            r_sq.next_down(),
            2.0 * r_sq,
            1e9,
        ];
        for frac in [1e-6, 0.01, 0.1, 0.25, 0.333, 0.5, 0.75, 0.9, 0.999] {
            v.push(frac * r_sq);
        }
        let n = LUT_SAMPLES;
        for i in [0, 1, 2, 3, 17, 255, 1000, 2048, 3333, n - 2, n - 1, n] {
            let e = i as f64 * step;
            v.push(e);
            v.push(e.next_up());
            v.push(e.next_down());
        }
        v
    }

    /// The `k_sq` values of the K0 sentry: the special values and slopes
    /// `k = tan(angle)` over the range of a sloped move, squared.
    fn k0_k_values() -> Vec<f64> {
        let mut k = vec![
            0.0,
            -0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            1e-300,
            -1e-300,
            -1.0,
            f64::MAX,
        ];
        for deg in [
            0.01_f64, 0.5, 1.0, 3.0, 10.0, 20.0, 30.0, 45.0, 60.0, 75.0, 85.0, 89.9,
        ] {
            let t = deg.to_radians().tan();
            k.push(t * t);
        }
        k
    }

    /// K0 sentry: the flat fast path of `lowest_surface_dist_sq` returns
    /// the bits of the binary search of today for every shipped tool shape
    /// and for a grid of edge inputs. Only the flat tables set the flag.
    /// VBIT_TABLE: a V-bit table has no bins; the cone rows are in
    /// `the_cone_table_is_the_cone_vbitcone`.
    #[test]
    fn the_fast_path_returns_the_bits_of_the_search_k0() {
        let shapes: Vec<(&str, Box<dyn MillingCutter>, bool)> = vec![
            ("flat_6", Box::new(FlatEndmill::new(6.0, 25.0)), true),
            ("flat_0p5", Box::new(FlatEndmill::new(0.5, 6.0)), true),
            ("flat_3p175", Box::new(FlatEndmill::new(3.175, 12.0)), true),
            ("flat_25", Box::new(FlatEndmill::new(25.0, 40.0)), true),
            ("ball_6", Box::new(BallEndmill::new(6.0, 25.0)), false),
            ("ball_1", Box::new(BallEndmill::new(1.0, 8.0)), false),
            (
                "bullnose_6r1",
                Box::new(BullNoseEndmill::new(6.0, 1.0, 25.0).unwrap()),
                false,
            ),
            (
                "tapered_ball_1_7deg",
                Box::new(TaperedBallEndmill::new(1.0, 7.0, 6.0, 25.0).unwrap()),
                false,
            ),
        ];
        let mut tables: Vec<(String, RadialProfileLUT, bool)> = Vec::new();
        for (name, cutter, flat) in &shapes {
            tables.push((
                (*name).to_owned(),
                RadialProfileLUT::from_cutter(cutter.as_ref(), LUT_SAMPLES),
                *flat,
            ));
        }
        // A blade ring does not change the heights, so it keeps the flag.
        let flat = FlatEndmill::new(6.0, 25.0);
        tables.push((
            "flat_6_ring1".to_owned(),
            RadialProfileLUT::from_cutter(&flat, LUT_SAMPLES).with_blade_ring(1.0),
            true,
        ));
        let ball = BallEndmill::new(6.0, 25.0);
        tables.push((
            "ball_6_ring1".to_owned(),
            RadialProfileLUT::from_cutter(&ball, LUT_SAMPLES).with_blade_ring(1.0),
            false,
        ));

        let k_values = k0_k_values();
        let mut triples = 0_usize;
        let mut fast_hits = 0_usize;
        for (name, lut, flat) in &tables {
            assert_eq!(
                bins(lut).all_bins_flat,
                *flat,
                "{name}: the K0 flag is {} but must be {flat}",
                bins(lut).all_bins_flat
            );
            let values = k0_values(lut);
            for &p_sq in &values {
                for &k_sq in &k_values {
                    let q_list = values.iter().copied().chain(std::iter::once(p_sq));
                    for q_lo in q_list {
                        triples += 1;
                        let got = lut.lowest_surface_dist_sq(p_sq, k_sq, q_lo);
                        let want = reference_lowest_surface_dist_sq(lut, p_sq, k_sq, q_lo);
                        if *flat && got.is_some() && k_sq > 0.0 {
                            fast_hits += 1;
                        }
                        assert_eq!(
                            got.map(f64::to_bits),
                            want.map(f64::to_bits),
                            "{name}: p_sq={p_sq:e} k_sq={k_sq:e} q_lo={q_lo:e}: \
                             got {got:?}, want {want:?}"
                        );
                    }
                }
            }
        }
        assert!(triples >= 100_000, "only {triples} input triples");
        assert!(fast_hits > 0, "the fast path was never taken");
    }

    /// K2 count helper: the bin where the search of the reference function
    /// ends, or `None` when the reference returns before the search. The
    /// body is the guard and the search of
    /// [`reference_lowest_surface_dist_sq`], with no change.
    fn reference_search_bin(
        lut: &RadialProfileLUT,
        p_sq: f64,
        k_sq: f64,
        q_lo: f64,
    ) -> Option<usize> {
        let in_reach = q_lo <= lut.radius_sq && q_lo >= p_sq;
        if !lut.nonneg_total || !in_reach {
            return None;
        }
        let s = bins(lut);
        let n = s.heights.len().checked_sub(2)?;
        if n == 0 {
            return None;
        }
        let step = 1.0 / s.inv_step;
        let slope = |i: usize| -> f64 {
            match (s.heights.get(i), s.heights.get(i + 1)) {
                (Some(h0), Some(h1)) => (h1 - h0) * s.inv_step,
                _ => 0.0,
            }
        };
        let holds = |i: usize| -> bool {
            let b = slope(i);
            let q1 = (i + 1) as f64 * step;
            4.0 * b * b * (q1 - p_sq) >= k_sq
        };
        let first = ((q_lo * s.inv_step) as usize).min(n - 1);
        let (mut lo, mut hi) = (first, n);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if holds(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        Some(lo)
    }

    /// A small deterministic generator for the K2 sentry (xorshift64).
    struct XorShift64(u64);

    impl XorShift64 {
        fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        /// A uniform value in `[0, 1)` from the top 53 bits.
        fn unit(&mut self) -> f64 {
            (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    /// K2 sentry: the slope table of `lowest_surface_dist_sq` returns the
    /// bits of the reference search for pseudo-random inputs on every
    /// non-flat shape. Each table gets `TRIPLES` triples: half with
    /// `k_sq = tan(angle)^2` (angle uniform in 0 to 89.9 degrees) and half
    /// with `k_sq` log-uniform in `1e-12..1e6`. One `q_lo` in eight is
    /// `p_sq`; the others are uniform in `[p_sq, radius_sq]`. Each table
    /// also gets `3 * BOUNDARY` triples on the edge of the condition of one
    /// bin. VBIT_TABLE: a V-bit table has no bins; the cone rows are in
    /// `the_cone_table_is_the_cone_vbitcone`.
    #[test]
    fn the_slope_table_returns_the_bits_of_the_search_k2() {
        const TRIPLES: usize = 200_000;
        const BOUNDARY: usize = 50_000;
        let shapes: Vec<(&str, Box<dyn MillingCutter>)> = vec![
            ("ball_6", Box::new(BallEndmill::new(6.0, 25.0))),
            ("ball_4", Box::new(BallEndmill::new(4.0, 12.0))),
            ("ball_2", Box::new(BallEndmill::new(2.0, 10.0))),
            ("ball_1", Box::new(BallEndmill::new(1.0, 8.0))),
            (
                "bullnose_6r1",
                Box::new(BullNoseEndmill::new(6.0, 1.0, 25.0).unwrap()),
            ),
            (
                "bullnose_12r3",
                Box::new(BullNoseEndmill::new(12.0, 3.0, 40.0).unwrap()),
            ),
            (
                "tapered_ball_1_7deg",
                Box::new(TaperedBallEndmill::new(1.0, 7.0, 6.0, 25.0).unwrap()),
            ),
            (
                "tapered_ball_0p5_3deg",
                Box::new(TaperedBallEndmill::new(0.5, 3.0, 6.0, 30.0).unwrap()),
            ),
        ];
        let mut tables: Vec<(String, RadialProfileLUT)> = shapes
            .iter()
            .map(|(name, cutter)| {
                (
                    (*name).to_owned(),
                    RadialProfileLUT::from_cutter(cutter.as_ref(), LUT_SAMPLES),
                )
            })
            .collect();
        let ball = BallEndmill::new(6.0, 25.0);
        tables.push((
            "ball_6_ring1".to_owned(),
            RadialProfileLUT::from_cutter(&ball, LUT_SAMPLES).with_blade_ring(1.0),
        ));

        let max_angle = 89.9_f64.to_radians();
        let (log_lo, log_hi) = (-12.0_f64, 6.0_f64);
        let mut rng = XorShift64(0x9E37_79B9_7F4A_7C15);
        // The boundary part has its own generator, so the random part sees
        // the same stream with or without it.
        let mut edge_rng = XorShift64(0xD1B5_4A32_D192_ED03);
        let mut total = 0_usize;
        let mut inner = 0_usize;
        let mut boundary = 0_usize;
        for (name, lut) in &tables {
            let s = bins(lut);
            assert!(
                !s.all_bins_flat,
                "{name}: a non-flat table sets the K0 flag"
            );
            let r_sq = lut.radius_sq;
            let n = s.heights.len() - 2;
            // The two orders `(4.0 * b) * b` and `4.0 * (b * b)` give the
            // same bits for every bin of this table (see `K2_REPORT.md`).
            for w in s.heights.get(..=n).unwrap().windows(2) {
                let [h0, h1] = w else { unreachable!() };
                let b = (h1 - h0) * s.inv_step;
                assert_eq!(
                    (4.0 * b * b).to_bits(),
                    (4.0 * (b * b)).to_bits(),
                    "{name}: the two orders differ for the slope {b:e}"
                );
            }
            let mut table_inner = 0_usize;
            for t in 0..TRIPLES {
                let p_sq = rng.unit() * r_sq;
                let q_lo = if t % 8 == 0 {
                    p_sq
                } else {
                    (p_sq + rng.unit() * (r_sq - p_sq)).min(r_sq)
                };
                let k_sq = if t % 2 == 0 {
                    let k = (rng.unit() * max_angle).tan();
                    k * k
                } else {
                    10.0_f64.powf(log_lo + rng.unit() * (log_hi - log_lo))
                };
                let got = lut.lowest_surface_dist_sq(p_sq, k_sq, q_lo);
                let want = reference_lowest_surface_dist_sq(lut, p_sq, k_sq, q_lo);
                assert_eq!(
                    got.map(f64::to_bits),
                    want.map(f64::to_bits),
                    "{name}: p_sq={p_sq:e} k_sq={k_sq:e} q_lo={q_lo:e}: \
                     got {got:?}, want {want:?}"
                );
                if reference_search_bin(lut, p_sq, k_sq, q_lo).is_some_and(|lo| lo < n) {
                    table_inner += 1;
                }
            }
            // Each table must exercise the search, not only the exit at
            // `radius_sq`. VBIT_TABLE: without the V-bit rows the lowest
            // share is 80.2 % (tapered_ball_1_7deg, read 2026-12-11; it was
            // 50.4 %, vbit_90, with the V-bit rows).
            assert!(
                table_inner * 5 >= TRIPLES * 2,
                "{name}: only {table_inner} of {TRIPLES} searches end in an inner bin"
            );
            total += TRIPLES;
            inner += table_inner;

            // Boundary triples: `k_sq` is the left side of the reference
            // condition at a bin `i` (`4.0 * b * b * (q1 - p_sq)`), and one
            // ulp each side. A slope term one ulp away from the reference
            // moves the bin that the search finds, so these triples see the
            // bits of each term. Random `k_sq` almost never does.
            let step = 1.0 / s.inv_step;
            for t in 0..BOUNDARY {
                let p_sq = edge_rng.unit() * r_sq;
                let q_lo = if t % 2 == 0 {
                    p_sq
                } else {
                    (p_sq + edge_rng.unit() * (r_sq - p_sq)).min(r_sq)
                };
                let first = ((q_lo * s.inv_step) as usize).min(n - 1);
                let i =
                    first + ((edge_rng.unit() * (n - first) as f64) as usize).min(n - 1 - first);
                let b = (s.heights.get(i + 1).unwrap() - s.heights.get(i).unwrap()) * s.inv_step;
                let q1 = (i + 1) as f64 * step;
                let edge = 4.0 * b * b * (q1 - p_sq);
                for k_sq in [edge, edge.next_up(), edge.next_down()] {
                    let got = lut.lowest_surface_dist_sq(p_sq, k_sq, q_lo);
                    let want = reference_lowest_surface_dist_sq(lut, p_sq, k_sq, q_lo);
                    assert_eq!(
                        got.map(f64::to_bits),
                        want.map(f64::to_bits),
                        "{name} (boundary, bin {i}): p_sq={p_sq:e} k_sq={k_sq:e} \
                         q_lo={q_lo:e}: got {got:?}, want {want:?}"
                    );
                    boundary += 1;
                }
            }
        }
        // VBIT_TABLE: 9 tables (8 shapes and `ball_6_ring1`) give
        // 9 * TRIPLES = 1 800 000 triples and 9 * 3 * BOUNDARY = 1 350 000
        // boundary triples.
        assert!(total >= 1_800_000, "only {total} input triples");
        assert!(boundary >= 1_350_000, "only {boundary} boundary triples");
        // 90.8 % without the V-bit rows (read 2026-12-11); 84.3 % with them.
        assert!(
            inner * 4 >= total * 3,
            "only {inner} of {total} searches end in an inner bin"
        );
    }

    /// VBIT_TABLE sentry `g_vbitcone`, parts a and b
    /// (`planning/sim_perf_2026-12-09/VBIT_TABLE_DESIGN.md` 4.1).
    ///
    /// a. For each V-bit, the point that `lowest_surface_dist_sq` returns
    ///    is the lowest point of the swept surface
    ///    `F(u) = -|k| u + H(p_sq + u^2)` over the reach: it is not above
    ///    the lowest of `GRID` evenly spaced points, and not above its two
    ///    near points (`F` is convex). The special values of the cone arm
    ///    hold exactly.
    /// b. Only the shape states the form: `radial_form()` is `Cone`
    ///    exactly when `geometry_hint()` is `VBit`, for each shape of the
    ///    nonneg list and for the shipped wrapper `build_cutter`. A cone
    ///    table has the bits of `height_at_radius(q.sqrt())`.
    ///
    /// Injections (VBIT_REPORT.md): I1 (`VBitEndmill::radial_form` returns
    /// `Sampled`) and I6 (`ToolDefinition::radial_form` returns `Sampled`)
    /// make b red. I2 (`k_sq * t`) and I3 (the cone arm returns `q_lo`)
    /// make a red.
    #[test]
    fn the_cone_table_is_the_cone_vbitcone() {
        use crate::compute::cutter::build_cutter;
        use crate::compute::tool_config::{ToolConfig, ToolId, ToolType};
        use crate::feeds::ToolGeometryHint;
        use crate::tool::RadialForm;

        const TRIPLES: usize = 20_000;
        const GRID: usize = 512;
        // The V20 Ø5.5 is the rivmap100 tool (tools id 11).
        let mut cfg = ToolConfig::test_default(ToolId::from_raw(0), ToolType::VBit);
        cfg.diameter = 5.5;
        cfg.included_angle = 20.0;
        let wrapper = build_cutter(&cfg).unwrap();

        // b. The owner.
        let shapes: Vec<(&str, Box<dyn MillingCutter>)> = vec![
            ("flat_6", Box::new(FlatEndmill::new(6.0, 25.0))),
            ("flat_0p5", Box::new(FlatEndmill::new(0.5, 6.0))),
            ("ball_6", Box::new(BallEndmill::new(6.0, 25.0))),
            ("ball_1", Box::new(BallEndmill::new(1.0, 8.0))),
            (
                "bullnose_6r1",
                Box::new(BullNoseEndmill::new(6.0, 1.0, 25.0).unwrap()),
            ),
            (
                "bullnose_12r3",
                Box::new(BullNoseEndmill::new(12.0, 3.0, 40.0).unwrap()),
            ),
            (
                "vbit_20",
                Box::new(VBitEndmill::new(5.5, 20.0, 0.0, 20.0).unwrap()),
            ),
            (
                "vbit_60",
                Box::new(VBitEndmill::new(12.7, 60.0, 0.0, 20.0).unwrap()),
            ),
            (
                "vbit_90",
                Box::new(VBitEndmill::new(25.4, 90.0, 0.0, 20.0).unwrap()),
            ),
            (
                "tapered_ball_1_7deg",
                Box::new(TaperedBallEndmill::new(1.0, 7.0, 6.0, 25.0).unwrap()),
            ),
            (
                "tapered_ball_0p5_3deg",
                Box::new(TaperedBallEndmill::new(0.5, 3.0, 6.0, 30.0).unwrap()),
            ),
        ];
        let mut owners: Vec<(&str, &dyn MillingCutter)> = shapes
            .iter()
            .map(|(name, cutter)| (*name, cutter.as_ref()))
            .collect();
        let wrapper_dyn: &dyn MillingCutter = &wrapper;
        owners.push(("build_cutter_vbit_20", wrapper_dyn));
        let mut cone_rows = 0_usize;
        for (name, cutter) in &owners {
            let is_cone = match cutter.radial_form() {
                RadialForm::Sampled => false,
                RadialForm::Cone { .. } => true,
            };
            let is_vbit = match cutter.geometry_hint() {
                ToolGeometryHint::VBit { .. } => true,
                ToolGeometryHint::Flat
                | ToolGeometryHint::Ball
                | ToolGeometryHint::Bull { .. }
                | ToolGeometryHint::TaperedBall { .. } => false,
            };
            assert_eq!(
                is_cone, is_vbit,
                "{name}: the form is Cone {is_cone} but the hint is VBit {is_vbit}"
            );
            if !is_cone {
                continue;
            }
            cone_rows += 1;
            let lut = RadialProfileLUT::from_cutter(*cutter, LUT_SAMPLES);
            for i in 0..=4096 {
                let q = lut.radius_sq() * i as f64 / 4096.0;
                let got = lut.height_at_dist_sq(q).map(f64::to_bits);
                let want = cutter.height_at_radius(q.sqrt()).map(f64::to_bits);
                assert_eq!(got, want, "{name}: the cone table differs at q={q:e}");
            }
        }
        assert_eq!(cone_rows, 4, "the owner rows hold 4 V-bits");

        // a. The closed form.
        let cones: Vec<(&str, &dyn MillingCutter)> = owners
            .iter()
            .copied()
            .filter(|(name, _)| name.contains("vbit"))
            .collect();
        let max_angle = 89.9_f64.to_radians();
        let (log_lo, log_hi) = (-12.0_f64, 6.0_f64);
        let mut rng = XorShift64(0x9E37_79B9_7F4A_7C15);
        let mut inner = 0_usize;
        for (name, cutter) in &cones {
            let lut = RadialProfileLUT::from_cutter(*cutter, LUT_SAMPLES);
            let RadialForm::Cone {
                tan_half_angle: t, ..
            } = cutter.radial_form()
            else {
                unreachable!("{name}: a V-bit row must be a cone")
            };
            let r_sq = lut.radius_sq();
            // The special values of the cone arm.
            let half = 0.5 * r_sq;
            let steep = 2.0 / (t * t);
            for (k_sq, want) in [
                (f64::NAN, r_sq),
                (f64::INFINITY, r_sq),
                (steep, r_sq),
                (0.0, half),
                (-0.0, half),
                (-1.0, half),
                (f64::NEG_INFINITY, half),
            ] {
                let got = lut.lowest_surface_dist_sq(0.25 * r_sq, k_sq, half);
                assert_eq!(
                    got.map(f64::to_bits),
                    Some(want.to_bits()),
                    "{name}: k_sq={k_sq:e}: got {got:?}, want {want:e}"
                );
            }
            for (p_sq, q_lo) in [
                (f64::NAN, half),
                (0.25 * r_sq, f64::NAN),
                (half, 0.25 * r_sq),
                (0.25 * r_sq, r_sq.next_up()),
            ] {
                let got = lut.lowest_surface_dist_sq(p_sq, 1.0, q_lo);
                assert!(
                    got.is_none(),
                    "{name}: p_sq={p_sq:e} q_lo={q_lo:e} is out of reach, got {got:?}"
                );
            }
            // The surface over the cell at the distance `u` along the move.
            let surface = |p_sq: f64, k: f64, u: f64| -> f64 {
                let h = lut.height_at_dist_sq((p_sq + u * u).min(r_sq)).unwrap();
                -k * u + h
            };
            for t_i in 0..TRIPLES {
                let p_sq = rng.unit() * r_sq;
                let q_lo = if t_i % 8 == 0 {
                    p_sq
                } else {
                    (p_sq + rng.unit() * (r_sq - p_sq)).min(r_sq)
                };
                let k_sq = if t_i % 2 == 0 {
                    let k = (rng.unit() * max_angle).tan();
                    k * k
                } else {
                    10.0_f64.powf(log_lo + rng.unit() * (log_hi - log_lo))
                };
                let k = k_sq.sqrt();
                let q = lut.lowest_surface_dist_sq(p_sq, k_sq, q_lo).unwrap();
                assert!(
                    (q_lo..=r_sq).contains(&q),
                    "{name}: q={q:e} is out of [{q_lo:e}, {r_sq:e}]"
                );
                if q > q_lo && q < r_sq {
                    inner += 1;
                }
                let u_lo = (q_lo - p_sq).max(0.0).sqrt();
                let u_hi = (r_sq - p_sq).max(0.0).sqrt();
                let u_q = (q - p_sq).max(0.0).sqrt();
                let f_q = surface(p_sq, k, u_q);
                let mut grid_min = f64::INFINITY;
                for j in 0..=GRID {
                    let u = u_lo + (u_hi - u_lo) * j as f64 / GRID as f64;
                    grid_min = grid_min.min(surface(p_sq, k, u));
                }
                assert!(
                    f_q <= grid_min + 1e-9,
                    "{name}: p_sq={p_sq:e} k_sq={k_sq:e} q_lo={q_lo:e}: \
                     F(q)={f_q} is above the grid minimum {grid_min}"
                );
                let h = (u_hi - u_lo) * 1e-6;
                for u in [u_q - h, u_q + h] {
                    if (u_lo..=u_hi).contains(&u) {
                        let f_u = surface(p_sq, k, u);
                        assert!(
                            f_q <= f_u + 1e-12,
                            "{name}: p_sq={p_sq:e} k_sq={k_sq:e} q_lo={q_lo:e}: \
                             F(q)={f_q} is above F({u})={f_u}"
                        );
                    }
                }
            }
        }
        // The stationary point must be inside the reach for a share of the
        // triples, else part a reads only the edges. A python model of this
        // stream gives 9 011 of 80 000 (11.3 %); the floor is 5 %.
        assert!(
            inner * 20 >= cones.len() * TRIPLES,
            "only {inner} triples end inside the reach"
        );
    }

    /// P2.g sentry (2026-07-09): the dist²-uniform LUT must stay accurate
    /// on small-tip tapered tools. At 256 samples the Ø1-tip/Ø6-shank
    /// profile read up to ~18 µm HIGH at the ball-side contact distance
    /// for 70–75° slopes, which made the dexel sim under-cut terrain-
    /// parallel finish passes by the same amount (the false "unified loses
    /// the fine tier" matrix verdict). [`LUT_SAMPLES`] must hold the
    /// overshoot below 1 µm through 80° contact.
    #[test]
    fn tapered_tip_lut_error_bounded() {
        let cutter = TaperedBallEndmill::new(1.0, 7.0, 6.0, 25.0).unwrap();
        let lut = RadialProfileLUT::from_cutter(&cutter, LUT_SAMPLES);
        let tip_r: f64 = 0.5;
        let mut max_err_um = 0.0f64;
        // scan the whole tip sphere up to the 80°-slope contact distance
        let d_max = tip_r * 80.0f64.to_radians().sin();
        let mut d = 0.0;
        while d <= d_max {
            let exact =
                crate::tool::MillingCutter::height_at_radius(&cutter, d).expect("inside profile");
            let interp = lut.height_at_dist_sq(d * d).expect("inside profile");
            max_err_um = max_err_um.max((interp - exact).abs() * 1000.0);
            d += 0.0005;
        }
        assert!(
            max_err_um < 1.0,
            "tapered-tip LUT error {max_err_um:.2}um >= 1um — LUT_SAMPLES too coarse \
             for small-tip tools (dexel sim will under-cut steep finish passes)"
        );
    }
}
