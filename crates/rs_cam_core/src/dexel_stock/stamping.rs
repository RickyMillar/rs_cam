//! Free-function stamping helpers used by `TriDexelStock::simulate_*` and
//! `TriDexelStock::stamp_*` methods.
//!
//! These functions operate directly on a `DexelGrid` and are axis-agnostic:
//! the caller decomposes world coordinates into `(grid_u, grid_v, ray_depth)`
//! via `StockCutDirection::decompose` and then calls into this module.
//!
//! All items are `pub(super)` so they are reachable from `mod.rs` and
//! `simulation.rs` within the `dexel_stock` module, but do not leak out of
//! the crate.

use super::band::GridBand;
use super::tile_mip::TileMaxTop;
use crate::geo::P3;
use crate::ids::ToolpathId;
use crate::stock::dexel::{
    DexelGrid, RayMut, ToolpathRecord, cover_fraction, ray_material_length,
    ray_material_length_above, union_cut_height_above, union_cut_height_below,
};
use crate::stock::material_slot::{MaterialCut, SlotTally, tally_blend_above, tally_blend_below};
use crate::stock::radial_profile::{DropModel, RadialProfileLUT};
use crate::stock::simulation_cut::{CutKinematics, SimulationCutSample};
use crate::tool::MillingCutter;
use crate::trace::semantic_trace::ToolpathSemanticTrace;
use crate::trace::toolpath_spans::SpanId;

// ── Sub-cell coverage helpers (F.a, see DEXEL_Z_ONLY_INVESTIGATION.md §6.F) ─

/// Sub-sampling fan-out per cell for fractional disk/segment coverage.
///
/// 4×4 = 16 sub-samples gives coverage in increments of 1/16 ≈ 6.25 % at
/// boundary cells. Engagement deltas across the WANAKA corpus shift by
/// ~1–3 percentage points per §8 Step 4, so 1/16 resolution is fine.
const COVERAGE_SUBSAMPLES_PER_AXIS: usize = 4;

/// The distance (mm) between the coverage sub-samples of a cell of
/// `cell_mm`. Wood narrower than it can stand between two samples.
pub(crate) fn sub_sample_pitch_mm(cell_mm: f64) -> f64 {
    cell_mm / COVERAGE_SUBSAMPLES_PER_AXIS as f64
}

/// Half-extent of the 4×4 sub-sample grid as a fraction of cell size.
/// Sub-samples at axis offsets `{−3, −1, +1, +3} · cs/8`; the outermost
/// sub-sample sits at `±3·cs/8` from the cell center.
pub(super) const SUBSAMPLE_HALF_EXTENT: f64 = 3.0 / 8.0;

/// Sub-sample axis offsets as fractions of `cs`. Hoisted out of the kernel
/// inner loops so the arithmetic `start + i·step` doesn't run per cell.
pub(super) const SUBSAMPLE_OFFSETS_FRAC: [f64; 4] = [-3.0 / 8.0, -1.0 / 8.0, 1.0 / 8.0, 3.0 / 8.0];

/// The axis offset of the four sub-samples nearest the cell centre, as a
/// fraction of `cs` (the two middle values of [`SUBSAMPLE_OFFSETS_FRAC`]).
const INNER_SUBSAMPLE_FRAC: f64 = 1.0 / 8.0;

/// Whether a disc holds the centre of a cell with room to spare: the four
/// sub-samples nearest the centre are all inside the disc. `(du, dv)` is
/// the cell centre less the disc centre.
///
/// A centre exactly on the disc edge is inside or outside by the last bit
/// of the arithmetic, and the G-code writer rounds each coordinate. A rule
/// that must say "the cut lowered the stock at this centre" reads this
/// test, so a centre at the edge is on neither side by chance: it is not
/// held.
#[inline]
pub(super) fn point_holds_cell_core(du: f64, dv: f64, r_sq: f64, cs: f64) -> bool {
    let inner = cs * INNER_SUBSAMPLE_FRAC;
    let (far_u, far_v) = (du.abs() + inner, dv.abs() + inner);
    far_u * far_u + far_v * far_v <= r_sq
}

/// Fractional coverage of a square cell by a disk centered at the origin
/// (offsets pre-shifted so disk center is implicit zero).
///
/// Returns the mask of the sub-samples inside the disk (bit `4 v + u`; its
/// share, [`cover_fraction`], is the area fraction of the cell inside the
/// disk). Fast-paths fully-inside (all 16 sub-samples inside) and fully-
/// outside (all 16 sub-samples outside) using the *sub-sample* extent
/// (not the cell corner) so the fast-path bounds match what the sub-
/// sampling kernel would compute. Falls back to 4×4 sub-sampling for the
/// boundary band.
#[inline]
pub(super) fn point_cell_coverage(du: f64, dv: f64, r_sq: f64, cs: f64) -> u16 {
    let extent = cs * SUBSAMPLE_HALF_EXTENT;
    let abs_du = du.abs();
    let abs_dv = dv.abs();

    // Farthest sub-sample position from disk center (in this cell's
    // worst-case quadrant). If this is inside the disk, all 16 are.
    let far_u = abs_du + extent;
    let far_v = abs_dv + extent;
    let far_sq = far_u * far_u + far_v * far_v;
    if far_sq <= r_sq {
        return u16::MAX;
    }

    // Nearest sub-sample position to disk center (clamped to 0 in any axis
    // where the cell straddles the center). If this is outside the disk,
    // all 16 are.
    let near_u = (abs_du - extent).max(0.0);
    let near_v = (abs_dv - extent).max(0.0);
    let near_sq = near_u * near_u + near_v * near_v;
    if near_sq >= r_sq {
        return 0;
    }

    // Boundary cell: sub-sample.
    let mut inside = 0u16;
    for (v_bit, &v_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
        let py = dv + v_off * cs;
        let py_sq = py * py;
        for (u_bit, &u_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
            let px = du + u_off * cs;
            if px * px + py_sq <= r_sq {
                inside |= 1 << (v_bit * COVERAGE_SUBSAMPLES_PER_AXIS + u_bit);
            }
        }
    }
    inside
}

/// Bound on the ULP walk in [`CoverageFastPath::new`]. The naive squared
/// bound is within ~2 ULP of the exact flip point; 64 is four orders of
/// slack, and the loops are bounded so a NaN or infinity cannot spin.
const FAST_PATH_ULP_SEARCH_LIMIT: usize = 64;

/// The two squared-space thresholds `segment_cell_coverage`'s fast paths test
/// against, solved once per stamp instead of per cell (PERF_REVIEW S7).
///
/// The fast paths ask whether the *worst-case* sub-sample of a cell is outside
/// the cutter (`center_d − ext_diag ≥ r`) or the *best*-case one is inside
/// (`center_d + ext_diag ≤ r`), where `ext_diag = cs·SUBSAMPLE_HALF_EXTENT·√2`
/// is the corner sub-sample's offset from the cell centre. The kernel already
/// holds `center_d_sq`, so answering these without a per-cell `sqrt` is worth
/// real time — the loop used to pay TWO, and one of them (`r_sq.sqrt()`) was a
/// loop invariant being recomputed for every cell in the swept bounding box.
///
/// # Why this is not just `(r ± ext_diag)²`
///
/// It is tempting — and `PERF_REVIEW.md` S7 says so — that the tests are
/// "exact in squared space against hoisted `(r ± ext_diag)²`". **They are
/// not.** In exact arithmetic they would be; in `f64` the two forms round
/// differently, and `squared_fast_paths_agree_with_the_sqrt_form` catches it
/// at the boundary. The clearest case: at `d = fl(r + ext_diag)` the squared
/// form sees `d² == outer_sq` and takes the fast path, while the sqrt form
/// evaluates `fl(fl(r + ext_diag) − ext_diag)`, which lands *below* `r`, and
/// falls through to sub-sampling. A denser sweep finds the disagreement going
/// the other way too, and no choice of strict-vs-non-strict comparison removes
/// it — the rounding paths simply differ by an ULP either side of both bounds.
///
/// # What is done instead
///
/// Both legacy predicates are **monotone in `d_sq`** (`sqrt` is monotone and
/// correctly rounded; adding a constant and comparing preserve that). A
/// monotone predicate over a totally ordered domain has an exact flip point,
/// so rather than approximating it, this *solves* for it: start from the naive
/// squared bound and walk ULPs until the legacy predicate's own answer flips.
/// The result is exact **by construction** — the threshold is defined as the
/// boundary of the old test, not derived from an algebraic identity that only
/// holds over the reals. The walk costs a handful of `sqrt`s once per stamp
/// and buys back one per cell.
#[derive(Clone, Copy)]
pub(super) struct CoverageFastPath {
    /// Smallest `d_sq` for which the legacy test `√d_sq − ext_diag ≥ r` holds.
    /// At or past it, every sub-sample is outside the cutter ⇒ coverage 0.
    outer_sq: f64,
    /// Largest `d_sq` for which the legacy test `√d_sq + ext_diag ≤ r` holds,
    /// or `-1.0` when `ext_diag > r`.
    ///
    /// The negative sentinel matters: when the sub-sample fan is wider than
    /// the cutter — a Ø0.5 tool on a 1 mm grid, which is a real fine-tool
    /// regime — no cell can satisfy the legacy test at all, because distances
    /// are non-negative. `-1.0` makes `center_d_sq <= inner_sq` false for
    /// every cell. Squaring the negative `r − ext_diag` instead would flip the
    /// test's sense and report FULL coverage for cells near the tool axis.
    inner_sq: f64,
}

impl CoverageFastPath {
    pub(super) fn new(r_sq: f64, cs: f64) -> Self {
        let ext_diag = cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
        let r = r_sq.sqrt();

        // `outer`: smallest t with `√t − ext_diag ≥ r`. Monotone increasing,
        // so walk up until it holds, then down to the first t that still does.
        let outside = |t: f64| t.sqrt() - ext_diag >= r;
        let mut outer = (r + ext_diag) * (r + ext_diag);
        for _ in 0..FAST_PATH_ULP_SEARCH_LIMIT {
            if outside(outer) {
                break;
            }
            outer = outer.next_up();
        }
        for _ in 0..FAST_PATH_ULP_SEARCH_LIMIT {
            let down = outer.next_down();
            if down < 0.0 || !outside(down) {
                break;
            }
            outer = down;
        }

        // `inner`: largest t with `√t + ext_diag ≤ r`. Monotone DEcreasing, so
        // walk down until it holds, then up to the last t that still does.
        let inside = |t: f64| t.sqrt() + ext_diag <= r;
        let inner = if ext_diag > r {
            // Unsatisfiable for every cell — see the field docs.
            -1.0
        } else {
            let mut inner = (r - ext_diag) * (r - ext_diag);
            for _ in 0..FAST_PATH_ULP_SEARCH_LIMIT {
                if inner <= 0.0 || inside(inner) {
                    break;
                }
                inner = inner.next_down();
            }
            for _ in 0..FAST_PATH_ULP_SEARCH_LIMIT {
                let up = inner.next_up();
                if !inside(up) {
                    break;
                }
                inner = up;
            }
            inner.max(0.0)
        };

        Self {
            outer_sq: outer,
            inner_sq: inner,
        }
    }
}

/// Fractional coverage of a square cell by a swept-segment stadium.
///
/// `(cu, cv)` is the cell center; the segment goes from `(su, sv)` through
/// direction `(seg_du, seg_dv)` with length² = `seg_len_sq`. `r_sq` is the
/// cutter radius squared and `fast` carries its
/// [`CoverageFastPath`] bounds.
///
/// Returns `(coverage, t_at_closest, near_dist_sq)`:
/// - `coverage` — the mask of the sub-samples inside the stadium (its
///   share, [`cover_fraction`], is the area fraction).
/// - `t_at_closest` — parameter t ∈ [0, 1] at the closest point on segment
///   to cell center (used for per-cell depth interpolation).
/// - `near_dist_sq` — squared distance from cell center's segment-projection
///   to the cell (the "closest in-stadium point" distance), useful as the
///   LUT query (§6.F gap 3).
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
#[inline]
pub(super) fn segment_cell_coverage(
    cu: f64,
    cv: f64,
    su: f64,
    sv: f64,
    seg_du: f64,
    seg_dv: f64,
    inv_seg_len_sq: f64,
    r_sq: f64,
    cs: f64,
    fast: CoverageFastPath,
) -> (u16, f64, f64) {
    // Project cell center onto segment.
    let pu = cu - su;
    let pv = cv - sv;
    let t_center = ((pu * seg_du + pv * seg_dv) * inv_seg_len_sq).clamp(0.0, 1.0);
    let closest_u = t_center * seg_du;
    let closest_v = t_center * seg_dv;
    let du = pu - closest_u;
    let dv = pv - closest_v;
    let center_d_sq = du * du + dv * dv;

    // Fast paths using the sub-sample extent (matching the kernel below).
    // The 16 sub-samples sit within `cs·SUBSAMPLE_HALF_EXTENT·√2` of the
    // cell center (worst-case corner sub-sample), so the swept-stadium
    // distance from any sub-sample lies within `[center_d − ext_diag,
    // center_d + ext_diag]` of the cell-center's distance to the segment.
    // Both tests are done in squared space — see [`CoverageFastPath`].
    if center_d_sq >= fast.outer_sq {
        return (0, t_center, center_d_sq);
    }
    if center_d_sq <= fast.inner_sq {
        return (u16::MAX, t_center, center_d_sq);
    }

    // Boundary cell: sub-sample. Each sub-sample re-projects onto segment.
    let mut inside = 0u16;
    for (v_bit, &v_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
        let py = cv + v_off * cs - sv;
        for (u_bit, &u_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
            let px = cu + u_off * cs - su;
            let t = ((px * seg_du + py * seg_dv) * inv_seg_len_sq).clamp(0.0, 1.0);
            let qu = px - t * seg_du;
            let qv = py - t * seg_dv;
            if qu * qu + qv * qv <= r_sq {
                inside |= 1 << (v_bit * COVERAGE_SUBSAMPLES_PER_AXIS + u_bit);
            }
        }
    }
    let cov = inside;
    (cov, t_center, center_d_sq)
}

// ── G-SIMCORE (P22-0a): the blade ring of a non-centre-cutting tool ─────

/// The centre core of a tool that does not cut at its centre: only the blade
/// ring `core_r <= r <= R` removes stock. Read off the table
/// ([`RadialProfileLUT::blade_ring_core_sq`]); `None` for every other tool,
/// and then every kernel takes its shipped coverage call unchanged.
#[derive(Clone, Copy, Debug)]
pub(super) struct BladeRing {
    core_sq: f64,
    core_r: f64,
}

impl BladeRing {
    /// The ring of `lut`, or `None` when the whole disc cuts.
    #[inline]
    pub(super) fn of(lut: &RadialProfileLUT) -> Option<Self> {
        lut.blade_ring_core_sq().map(|core_sq| Self {
            core_sq,
            core_r: core_sq.sqrt(),
        })
    }
}

/// `true` when the deeper end of a segment is its end (`t = 1`): the low
/// end for a high-side cut, the high end for a low-side cut.
#[inline]
pub(super) fn deeper_at_end(seg_dd: f64, from_high: bool) -> bool {
    if from_high {
        seg_dd < 0.0
    } else {
        seg_dd > 0.0
    }
}

/// The coverage of a point stamp and the squared distance its height is read
/// at. Without a ring this is `point_cell_coverage` and the centre distance,
/// the shipped pair. With a ring, a cell is cut where `core_r <= r <= R`.
#[inline]
pub(super) fn point_coverage(
    du: f64,
    dv: f64,
    r_sq: f64,
    cs: f64,
    ring: Option<BladeRing>,
) -> (u16, f64) {
    let d_sq = du * du + dv * dv;
    let outer = point_cell_coverage(du, dv, r_sq, cs);
    let Some(ring) = ring else {
        return (outer, d_sq);
    };
    if outer == 0 {
        return (outer, d_sq);
    }
    let ext_diag = cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
    let d = d_sq.sqrt();
    if d - ext_diag >= ring.core_r {
        return (outer, d_sq);
    }
    if d + ext_diag < ring.core_r {
        return (0, d_sq);
    }
    let mut inside = 0u16;
    for (v_bit, &v_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
        let y = dv + v_off * cs;
        for (u_bit, &u_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
            let x = du + u_off * cs;
            let q = x * x + y * y;
            if q >= ring.core_sq && q <= r_sq {
                inside |= 1 << (v_bit * COVERAGE_SUBSAMPLES_PER_AXIS + u_bit);
            }
        }
    }
    let cov = inside;
    (cov, d_sq.max(ring.core_sq).min(r_sq))
}

/// The squared distance from `(pu, pv)` (relative to the segment start) to
/// the farther end point of the segment `(0, 0) -> (seg_du, seg_dv)`.
#[inline]
fn far_end_sq(pu: f64, pv: f64, seg_du: f64, seg_dv: f64) -> f64 {
    let qu = pu - seg_du;
    let qv = pv - seg_dv;
    (pu * pu + pv * pv).max(qu * qu + qv * qv)
}

/// [`segment_cell_coverage`] for the sweep of a segment, with the blade ring
/// of a non-centre-cutting tool when `ring` is `Some`.
///
/// Without a ring this is the shipped call, bit for bit.
///
/// With a ring (G-SIMCORE): the distance from a point `q` to `p(t)` is convex
/// in `t`, so its maximum on the segment is at an end point. The ring cuts
/// `q` exactly when the closest distance is `<= R` and the farther end point
/// is at `>= core_r` (the distance is continuous, so it reaches `core_r` on
/// the way, and there it is inside the ring). Boundary cells take the 4 x 4
/// sub-sample fan, each sub-sample tested on both conditions.
///
/// The returned parameter: when the closest point is outside the core it is
/// `t_closest`, as without a ring. Else the ring crosses `q` at
/// `t0 ± sqrt(core_r² − d_perp²) / L`; the kernel takes the deeper one of
/// those in `[0, 1]` (`deeper_at_end`). The returned squared distance is the
/// distance at that parameter (`core_r²`).
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
#[inline]
pub(super) fn swept_coverage(
    cu: f64,
    cv: f64,
    su: f64,
    sv: f64,
    seg_du: f64,
    seg_dv: f64,
    inv_seg_len_sq: f64,
    r_sq: f64,
    cs: f64,
    fast: CoverageFastPath,
    ring: Option<BladeRing>,
    deeper_at_end: bool,
) -> (u16, f64, f64) {
    let shipped = segment_cell_coverage(
        cu,
        cv,
        su,
        sv,
        seg_du,
        seg_dv,
        inv_seg_len_sq,
        r_sq,
        cs,
        fast,
    );
    let Some(ring) = ring else {
        return shipped;
    };
    let (outer, t_center, center_d_sq) = shipped;
    if outer == 0 {
        return shipped;
    }
    let pu = cu - su;
    let pv = cv - sv;
    let ext_diag = cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
    let far = far_end_sq(pu, pv, seg_du, seg_dv).sqrt();
    let coverage = if far - ext_diag >= ring.core_r {
        outer
    } else if far + ext_diag < ring.core_r {
        0
    } else {
        let mut inside = 0u16;
        for (v_bit, &v_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
            let py = pv + v_off * cs;
            for (u_bit, &u_off) in SUBSAMPLE_OFFSETS_FRAC.iter().enumerate() {
                let px = pu + u_off * cs;
                let t = ((px * seg_du + py * seg_dv) * inv_seg_len_sq).clamp(0.0, 1.0);
                let qu = px - t * seg_du;
                let qv = py - t * seg_dv;
                if qu * qu + qv * qv <= r_sq && far_end_sq(px, py, seg_du, seg_dv) >= ring.core_sq {
                    inside |= 1 << (v_bit * COVERAGE_SUBSAMPLES_PER_AXIS + u_bit);
                }
            }
        }
        inside
    };
    if coverage == 0 {
        return (0, t_center, center_d_sq);
    }
    if center_d_sq >= ring.core_sq {
        return (coverage, t_center, center_d_sq);
    }
    // The closest approach is inside the core: the ring crosses the cell
    // where its distance to the axis is `core_r`.
    let seg_len_sq = seg_du * seg_du + seg_dv * seg_dv;
    let t0 = (pu * seg_du + pv * seg_dv) * inv_seg_len_sq;
    let perp_sq = (pu * pu + pv * pv - t0 * t0 * seg_len_sq).max(0.0);
    let delta = ((ring.core_sq - perp_sq).max(0.0) * inv_seg_len_sq).sqrt();
    let lo = t0 - delta;
    let hi = t0 + delta;
    let lo_in = (0.0..=1.0).contains(&lo);
    let hi_in = (0.0..=1.0).contains(&hi);
    let (t, d_sq) = match (lo_in, hi_in) {
        (true, true) => (if deeper_at_end { hi } else { lo }, ring.core_sq),
        (true, false) => (lo, ring.core_sq),
        (false, true) => (hi, ring.core_sq),
        (false, false) => {
            // The cell centre is inside the core for the whole segment and
            // only some sub-samples reach the ring: read it at the farther
            // end point.
            let start_sq = pu * pu + pv * pv;
            let qu = pu - seg_du;
            let qv = pv - seg_dv;
            let end_sq = qu * qu + qv * qv;
            if start_sq >= end_sq {
                (0.0, start_sq)
            } else {
                (1.0, end_sq)
            }
        }
    };
    (coverage, t, d_sq.min(r_sq))
}

/// F.a coverage gate for perp-extent contribution (§6.F). Multiplicative
/// sub-cell blend leaves residual material at boundary cells (any cell with
/// coverage < 1) that subsequent passes "bite", which would otherwise inflate
/// radial engagement on repeated passes over already-cleared territory (e.g.
/// `radial_engagement_air_cut_reads_zero`).
///
/// Requiring `coverage ≥ 0.95` means only cells that this stamp covers
/// essentially-fully contribute to the width-of-cut measurement. With 4×4
/// sub-sampling (1/16 quantization), the gate is equivalent to "cov = 1.0" —
/// only fast-path fully-inside cells contribute. For a full slot this still
/// yields radial ≈ (2r − 2·cell_size_subsample) / (2r) ≈ 0.97 (above the
/// existing `> 0.85` slot assertion), and on air cuts over previously-cleared
/// paths it reads exactly zero (the cov=1.0 cells were cleared by the prior
/// pass, so pre_fresh = 0).
///
/// This is census §5.1's **Floor 2**, and unlike
/// [`FRESH_MATERIAL_THRESHOLD_MM`] it *is* a function of cell size: two
/// distinct qualifying cell centres at different perpendicular offsets are
/// needed for a width to exist at all, so a round-tip tool at cut depth `d`
/// needs `cell ≲ √(2·R_tip·d − d²)`. A Ø1 mm ball tip at `d = 0.05 mm`
/// has a contact radius of ≈ 0.218 mm, so a 0.25 mm grid yields at most one
/// qualifying cell and reads zero. That is the quantitative form of the
/// standing rule "sim cell must be well below the tool TIP radius".
pub(super) const PERP_COVERAGE_GATE: f32 = 0.95;

/// Threshold for "fresh material exists above the cutter at this cell",
/// millimetres. A cell contributes to the perpendicular-extent measurement —
/// and therefore to `radial_engagement`, to the engagement arc derived from
/// it, and to everything downstream (`average_engagement`, `air_cut_time_s`
/// and both its percentages, and chip thickness) — only if it held more than
/// this much material above the cutter surface *before* the stamp.
///
/// **The chipload gate is no longer on that downstream list** (2026-08-06):
/// it observes advance per tooth, which is kinematic and does not read this
/// floor. Chip thickness still does, and so does everything above.
///
/// **This is a documented measurement limit, not a tunable.** Ruled at
/// Checkpoint D (Q2/D-7, 2026-08-04) after
/// `SIMULATION_ISSUE_CHANNEL_CENSUS.md` §5.1 measured what it does: a pass
/// removing 0.02 mm per stamp removes real material (63.7 mm³ on the census
/// fixture), reports its removed *height* correctly, and reports radial
/// engagement of **exactly zero** and ~96% air cut. Lowering the number
/// re-admits the float-noise cells it exists to reject — near-flush dexel
/// artifacts where a previous stamp left material fractionally above the
/// cutter surface. Real bites are mm-scale.
///
/// The honest fix is therefore not a smaller constant but an **abstention**:
/// [`crate::stock::sim_measurability`] detects passes sitting under this floor and
/// marks the engagement-derived metrics `NotMeasurable`, so the gates that
/// consume them decline to produce a verdict instead of publishing a
/// precise-looking percentage that clears every bar. Collision detection and
/// gross material removal are unaffected and stay live.
///
/// Note this floor is **independent of cell size**. There is a second,
/// separate lateral-resolution condition (`cell ≲ √(2·R_tip·d − d²)`,
/// census §5.1 "Floor 2") governed by [`PERP_COVERAGE_GATE`]; the two fail
/// for different reasons and `sim_measurability` reports them apart.
pub const FRESH_MATERIAL_THRESHOLD_MM: f64 = 0.05;

/// Coverage at or above which a cell counts as **completely** swept, and the
/// sliver-safe bound (`DexelGrid::conservative_top`) may be lowered.
///
/// A/M10. Not `1.0` exactly: coverage is measured by a 4×4 sub-sample fan
/// (`SUBSAMPLE_N`), so a cell genuinely inside the cutter reports `1.0` only
/// up to that quantisation. `1.0 - 1/32` sits half a sub-sample below full
/// and cannot be reached by a cell that has any sub-sample outside the
/// cutter.
pub(super) const FULL_COVERAGE: f32 = 1.0 - 1.0 / 32.0;

/// Upper bound of the removal surface across a WHOLE cell, for the
/// sliver-safe channel.
///
/// The stamping kernels evaluate the cutter profile at the cell CENTRE,
/// which is the right answer for the cell's own sample and the wrong one for
/// a bound: every cutter profile in `crate::tool` rises monotonically with
/// radial distance, so the highest point of the cutter surface over a square
/// cell is at the sub-sample farthest from the tool axis. `near_dist` is the
/// centre's distance; the half-diagonal `cs·√2/2` reaches the corner.
///
/// `depth_max` is the highest tip position the stamp reaches over the cell —
/// for a swept segment that is the higher of its two endpoints, not the
/// interpolated value at the cell centre.
#[inline]
pub(super) fn cell_upper_bound_surface(
    lut: &RadialProfileLUT,
    near_dist_sq: f64,
    cs: f64,
    depth_max: f64,
) -> Option<f64> {
    cell_upper_bound_height(lut, near_dist_sq, cs).map(|h| depth_max + h)
}

/// The *depth-independent* half of [`cell_upper_bound_surface`]: `h` evaluated
/// at the cell's far corner.
///
/// Split out for S1's pure-vertical kernel, which visits one cell against many
/// tip depths. `near_dist_sq` and `cs` do not move across those depths, so the
/// `sqrt` and the LUT probe are loop invariants; only the `depth_max +` is not.
/// `cell_upper_bound_surface` is defined in terms of this, so the two cannot
/// drift — the composition is the same two floating-point operations in the
/// same order the single-shot form always performed.
#[inline]
pub(super) fn cell_upper_bound_height(
    lut: &RadialProfileLUT,
    near_dist_sq: f64,
    cs: f64,
) -> Option<f64> {
    let far = near_dist_sq.sqrt() + cs * std::f64::consts::SQRT_2 * 0.5;
    let far_sq = (far * far).min(lut.radius_sq());
    lut_h_with_edge_fallback(lut, far_sq)
}

/// LUT query for an annular cell at squared distance `dist_sq` from disk
/// center: clamp to the cutter edge if the cell center sits outside the
/// disk (§6.F gap 3). Returns `None` only if the LUT returns `None` at the
/// query point (e.g., cutter has a hollow center — not used in practice).
#[inline]
pub(super) fn lut_h_with_edge_fallback(lut: &RadialProfileLUT, dist_sq: f64) -> Option<f64> {
    if dist_sq <= lut.radius_sq() {
        lut.height_at_dist_sq(dist_sq)
    } else {
        // Annular cell: query at the cutter edge.
        lut.height_at_dist_sq(lut.radius_sq())
    }
}

/// The lowest tip position the segment kernel can evaluate, in the same
/// floating-point arithmetic the kernel itself uses (PERF_REVIEW S2).
///
/// The per-cell tip height is `sd + t_center * seg_dd` with
/// `t_center ∈ [0, 1]` — `clamp`ed, so both endpoints are attainable.
/// `min(sd, ed)` is the obvious answer and it is **wrong at the last bit**:
/// `seg_dd` is `fl(ed − sd)`, and `fl(sd + seg_dd)` need not equal `ed`. Both
/// `fl(t·seg_dd)` and `fl(sd + x)` are monotone in their arguments, so the
/// attainable minimum is the value at whichever endpoint minimises them —
/// which is what this returns, exactly.
///
/// Getting this wrong by one ULP is precisely the class of defect that made
/// the review's S7 "exact in squared space" claim false and G3's
/// `bbox.max.z <= cl.z` reject unsound. The skip is only exact if the bound
/// it compares against is the bound the kernel actually reaches.
#[inline]
pub(super) fn segment_tip_low(sd: f64, seg_dd: f64) -> f64 {
    if seg_dd < 0.0 { sd + seg_dd } else { sd }
}

/// G-SWEPTSLOPE (2026-12-08): THE per-cell surface rule of a straight stamp
/// segment. Every segment kernel (`stamp_segment_on_grid`,
/// `stamp_segment_on_band`, `stamp_segment_with_metrics`, the swept chunk)
/// writes the surface that [`SegmentSurface::at`] returns; no kernel
/// computes its own.
///
/// The surface over a cell is the LOWEST cutter surface over the cell
/// centre along the segment: `min over x of z(x) + h(d(x))` (from below:
/// the highest `z - h`). Before this rule each kernel took the tip depth at
/// the projection of the cell on the segment (`t_center`). On a descent the
/// lowest surface is ahead of that point, so the old rule left
/// `r (sec theta - 1)` for a ball and `slope r` for a flat end mill on one
/// long move (G-SWEPTSLOPE), the full depth of a near-vertical move whose
/// planar step is under one cell, and stock at the end of a path
/// (G-SIMSCAN F1, F2, F3, F7).
///
/// For a profile that is convex and non-decreasing in `d` (every shipped
/// shape) the surface is convex along the segment, so the minimum is one
/// stationary point, clamped to the segment
/// ([`RadialProfileLUT::lowest_surface_dist_sq`]). Every candidate is a
/// position the tool reaches, so the result is never under the true
/// envelope; [`SegmentSurface::at`] also takes the lower of it and the
/// projection value, so it is never above the old surface.
///
/// A level segment (`seg_dd == 0.0`) returns the projection value with the
/// same floating-point operations as before, so a level move writes the bits
/// it wrote before the G-SWEPTSLOPE fix (sentry `a_level_pass_keeps_its_pinned_bits_on_every_route`;
/// G-SIMSCAN F4 later re-pinned it for the rim cut).
/// The coverage, `t_center` (the metric bins) and the stadium do not change.
#[derive(Clone, Copy, Debug)]
pub(super) struct SegmentSurface {
    su: f64,
    sv: f64,
    sd: f64,
    seg_du: f64,
    seg_dv: f64,
    seg_dd: f64,
    len: f64,
    inv_len: f64,
    /// The squared tip slope along the ray axis per mm of planar travel.
    k_sq: f64,
    /// `+1.0` when the cutter surface goes deeper toward the segment end,
    /// else `-1.0`.
    ahead: f64,
    from_high: bool,
    /// The segment has a planar length and a depth change.
    sloped: bool,
    /// The squared core radius of a blade-ring tool; `0.0` when the whole
    /// disc cuts.
    core_sq: f64,
}

impl SegmentSurface {
    /// The rule of the segment from `start` by `(seg_du, seg_dv, seg_dd)`,
    /// in the grid's decomposed frame.
    #[inline]
    pub(super) fn new(
        lut: &RadialProfileLUT,
        start: (f64, f64, f64),
        delta: (f64, f64, f64),
        from_high: bool,
    ) -> Self {
        let (su, sv, sd) = start;
        let (seg_du, seg_dv, seg_dd) = delta;
        let len_sq = seg_du * seg_du + seg_dv * seg_dv;
        let len = len_sq.sqrt();
        let sloped = seg_dd != 0.0 && len_sq >= 1e-20 && len > 0.0;
        let inv_len = if sloped { 1.0 / len } else { 0.0 };
        let k = seg_dd * inv_len;
        Self {
            su,
            sv,
            sd,
            seg_du,
            seg_dv,
            seg_dd,
            len,
            inv_len,
            k_sq: k * k,
            ahead: if deeper_at_end(seg_dd, from_high) {
                1.0
            } else {
                -1.0
            },
            from_high,
            sloped,
            core_sq: lut.blade_ring_core_sq().unwrap_or(0.0),
        }
    }

    /// The surface this segment writes at the cell centre `(cell_u,
    /// cell_v)`. `t_center` and `h` are the driver's projection and the
    /// profile height at the projection distance.
    #[inline]
    pub(super) fn at(
        &self,
        lut: &RadialProfileLUT,
        cell_u: f64,
        cell_v: f64,
        t_center: f64,
        h: f64,
    ) -> f64 {
        let depth = self.sd + t_center * self.seg_dd;
        let old = if self.from_high { depth + h } else { depth - h };
        if !self.sloped {
            return old;
        }
        let pu = cell_u - self.su;
        let pv = cell_v - self.sv;
        // The planar coordinate of the cell along the segment (not clamped)
        // and its squared distance from the segment's line.
        let x_c = (pu * self.seg_du + pv * self.seg_dv) * self.inv_len;
        let p_sq = (pu * pu + pv * pv - x_c * x_c).max(0.0);
        if p_sq >= lut.radius_sq() {
            return old;
        }
        let Some(q) = lut.lowest_surface_dist_sq(p_sq, self.k_sq, p_sq.max(self.core_sq)) else {
            return old;
        };
        let u = (q - p_sq).max(0.0).sqrt();
        let x = (x_c + self.ahead * u).clamp(0.0, self.len);
        let dx = x - x_c;
        let d_sq = p_sq + dx * dx;
        if d_sq < self.core_sq {
            return old;
        }
        let Some(h_low) = lut_h_with_edge_fallback(lut, d_sq) else {
            return old;
        };
        let z = self.sd + (x * self.inv_len) * self.seg_dd;
        if self.from_high {
            let s = z + h_low;
            if s < old { s } else { old }
        } else {
            let s = z - h_low;
            if s > old { s } else { old }
        }
    }
}

/// K1: the switch of the surface skip of the two chunk kernels
/// (`stamp_segment_on_band`, `swept::stamp_swept_chunk`). The production
/// callers pass `On`; `Off` is the code before K1, for the K1 sentry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SurfaceSkip {
    On,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "only the K1 sentry passes `Off`")
    )]
    Off,
}

/// K1: the safety factor on the rounding bound of [`SurfaceSkipFloor`]. A
/// margin that is too large only skips fewer cells; a margin that is too
/// small breaks the bit identity. The bound is in the doc of
/// [`SurfaceSkipFloor::new`].
pub(super) const SURFACE_SKIP_SAFETY: f64 = 8.0;

/// K1: the rounding bound of [`SurfaceSkipFloor::new`] before the safety
/// factor: `16 u M + D(u (64 P² + 4 R²))`, with `D` the drop bound of the
/// table ([`RadialProfileLUT::drop_model`]). The `Linear` arm is the
/// expression before VBIT_TABLE, so a sampled table keeps its bits.
#[inline]
fn skip_total(lut: &RadialProfileLUT, u: f64, m: f64, p: f64, r_sq: f64) -> f64 {
    match lut.drop_model() {
        DropModel::Linear(b) => u * (16.0 * m + b * (64.0 * p * p + 4.0 * r_sq)),
        DropModel::Sqrt(c) => u * 16.0 * m + c * (u * (64.0 * p * p + 4.0 * r_sq)).sqrt(),
    }
}

/// K1: the per-segment part of the test "the stamp cannot cut this cell",
/// so that a kernel can skip the surface search ([`SegmentSurface::at`]).
///
/// The math. Each candidate position `x` of the search is on the segment,
/// so `z(x) >= tip_lo` (the lowest tip, [`segment_tip_low`]) and `d(x)` is
/// not under the distance from the cell centre to the segment. The table
/// `H` does not decrease ([`RadialProfileLUT::profile_is_nonneg_total`]).
/// So the surface is not under `tip_lo + h_center`, where `h_center` is the
/// height at the squared distance from the cell centre to the segment, apart
/// from rounding. The rounding is less than `margin` (see [`Self::new`]).
///
/// A cell with `next_up(conservative_top) <= tip_lo - margin + h_center` (as
/// `f64`) then has `surface >= next_up(conservative_top)` in `f64`, so the
/// `f32` surface is strictly above `conservative_top >= ray_top` (the `f32`
/// rounding is monotone). The cut then writes nothing when the cell has no
/// level slot in the replay record (`K1_REPORT.md`, obligation 3). The
/// strict step (`next_up`) also keeps a zero-length top segment at exactly
/// the surface out of the skip: a full mask removes such a segment.
#[derive(Clone, Copy, Debug)]
pub(super) struct SurfaceSkipFloor {
    /// `tip_lo - margin`.
    tip_lo_less_margin: f64,
}

impl SurfaceSkipFloor {
    /// The floor of the segment of `rule`, or `None` when the skip does not
    /// apply. It applies only for `SurfaceSkip::On`, a sloped segment (a
    /// level segment returns from [`SegmentSurface::at`] at once), a cut from
    /// the high side, a total non-decreasing table, no blade ring, and a band
    /// with no added material (`K1_REPORT.md`, obligation 5 is not proved).
    ///
    /// The margin. Let `u = 2^-53` (the unit rounding of `f64`), `L` the
    /// planar length of the segment, `s` the scan radius, `c` the cell size,
    /// `P = L + s + c`. A covered cell has a sub-sample within `R` of the
    /// segment, so its centre is within `s = R + ext_diag` of it; then
    /// `|p|`, `|x_c|` and `|x - x_c|` are at most `L + s`, and `c` is
    /// slack. `M = |sd| + |seg_dd| + H(R²)` (a bound on every
    /// height). `D(dq)` is the drop bound of the table over a change `dq`
    /// of `dist_sq` ([`RadialProfileLUT::drop_model`]): `b dq` for a
    /// sampled table (`b` the largest bin slope), `c sqrt(dq)` for a cone
    /// table (`c = 1 / tan_half_angle`, VBIT_TABLE). The two kernels and
    /// [`SegmentSurface::at`] use the same `pu = cell_u - su`, so the inputs
    /// agree. The error terms:
    ///
    /// 1. `center_d_sq` (`segment_cell_coverage`) is at most `12 u P²` over
    ///    the true least squared distance: the products and differences, and
    ///    the second-order error of `t_center`.
    /// 2. `d_sq` of [`SegmentSurface::at`] is at least the true squared
    ///    distance to a point of the segment minus `50 u P²`: `p_sq` cancels
    ///    (`pu² + pv² - x_c²`, about `12 u P²`), `x_c` has about `6 u P`,
    ///    so `dx²` has about `28 u P²`, the sum `5 u P²`, and `x` can pass the
    ///    end of the segment by the rounding of `len` (`4 u P²`).
    /// 3. So `d_sq >= center_d_sq - 62 u P²`, and the two table reads give
    ///    `h_low >= h_center - D(62 u P² + 4 u R²) - 6 u M`: the drop bound
    ///    over the distance error and the rounding of `dist_sq * inv_step`,
    ///    and three roundings of the interpolation in each read (also at a
    ///    bin edge). A cone read has three roundings (`sqrt`, `- r_tip`,
    ///    `/`), with `M` raised by `r_tip / t`
    ///    ([`RadialProfileLUT::cone_tip_lift`]: the rounding of
    ///    `sqrt(q) - r_tip` is relative to `sqrt(q) <= R`, and
    ///    `R / t = H(R²) + r_tip / t`), so the `6 u M`
    ///    term also holds for it. The lift is 0.0 for a sharp cone and for
    ///    a sampled table.
    /// 4. `z = sd + (x * inv_len) * seg_dd`: `x * inv_len` can be about
    ///    `2 u` over 1, so `z >= tip_lo - 5 u M` on a descent; on a climb
    ///    `z >= sd = tip_lo` exactly.
    /// 5. The sums `z + h_low`, `tip_lo - margin` and `+ h_center` round by
    ///    at most `5 u M` together.
    ///
    /// The total is `16 u M + D(u (64 P² + 4 R²))` (the terms rounded up,
    /// [`skip_total`]). The margin is that total times
    /// [`SURFACE_SKIP_SAFETY`].
    #[expect(
        clippy::too_many_arguments,
        reason = "each parameter is a separate input that the callers supply"
    )]
    #[inline]
    pub(super) fn new(
        mode: SurfaceSkip,
        lut: &RadialProfileLUT,
        rule: &SegmentSurface,
        from_high: bool,
        has_added_material: bool,
        scan_radius: f64,
        cell_size: f64,
        tip_lo: f64,
    ) -> Option<Self> {
        let applies = match mode {
            SurfaceSkip::On => true,
            SurfaceSkip::Off => false,
        };
        if !applies
            || !rule.sloped
            || !from_high
            || !rule.from_high
            || !lut.profile_is_nonneg_total()
            || lut.blade_ring_core_sq().is_some()
            || rule.core_sq != 0.0
            || has_added_material
        {
            return None;
        }
        let u = 0.5 * f64::EPSILON;
        let r_sq = lut.radius_sq();
        let h_max = lut_h_with_edge_fallback(lut, r_sq)?;
        let m = rule.sd.abs() + rule.seg_dd.abs() + h_max + lut.cone_tip_lift();
        let p = rule.len + scan_radius + cell_size;
        let total = skip_total(lut, u, m, p, r_sq);
        let margin = SURFACE_SKIP_SAFETY * total;
        let tip_lo_less_margin = tip_lo - margin;
        // A NaN or an infinity anywhere gives no skip.
        if !(margin >= 0.0 && tip_lo_less_margin.is_finite()) {
            return None;
        }
        Some(Self { tip_lo_less_margin })
    }

    /// `true` when the stamp cannot cut a cell whose sliver-safe bound is
    /// `conservative_top` and whose centre height is `h_center` (see the
    /// type docs). The caller also checks that the cell has no level slot.
    /// False for a NaN.
    #[inline]
    pub(super) fn cannot_cut(&self, conservative_top: f32, h_center: f64) -> bool {
        f64::from(conservative_top.next_up()) <= self.tip_lo_less_margin + h_center
    }

    /// The bound `tip_lo - margin + h_center` of [`Self::cannot_cut`], for
    /// the K1 sentry.
    #[cfg(test)]
    pub(super) fn bound(&self, h_center: f64) -> f64 {
        self.tip_lo_less_margin + h_center
    }

    /// The margin of this floor, for the K1 sentry.
    #[cfg(test)]
    pub(super) fn margin(&self, tip_lo: f64) -> f64 {
        tip_lo - self.tip_lo_less_margin
    }
}

/// K1 test probe: the count of cells that took the surface skip on this
/// thread. It does not exist in a build without `cfg(test)`.
#[cfg(test)]
pub(super) mod surface_skip_probe {
    use std::cell::Cell;

    thread_local! {
        static COUNT: Cell<u64> = const { Cell::new(0) };
    }

    /// Count one skipped cell.
    #[inline]
    pub(in crate::dexel_stock) fn bump() {
        COUNT.with(|c| c.set(c.get() + 1));
    }

    /// The count since the last call, and reset it to zero.
    pub(in crate::dexel_stock) fn take() -> u64 {
        COUNT.with(|c| c.replace(0))
    }
}

/// G-SIMSCAN F4 (2026-12-08): THE cut of one covered cell. Every stamp
/// kernel cuts a cell through this function, and nowhere else.
///
/// `mask` is the set of the 16 sub-samples that the stamp covers. With a
/// replay record each sub-sample keeps the lowest cut of the stamps of the
/// replay that covered it, and the cell is cut to the area mean
/// (`stock::dexel::union_cut_height_above`), so the count and the order of
/// those stamps do not change the result. Without one (a single stamp
/// outside a replay, or a ray that was empty when the replay started) it is
/// the single-stamp blend `ray_blend_above(ray, surface, coverage)`, as
/// before. `tally`: the per-slot share of the removal (S1), read before the
/// cut.
#[inline]
pub(super) fn cut_cell(
    ray: &mut RayMut<'_>,
    surface: f32,
    mask: u16,
    from_high: bool,
    record: Option<ToolpathRecord<'_>>,
    tally: Option<(&mut SlotTally, f64)>,
) {
    let (level, f) = match record {
        Some(record) if !record.cell.base.is_nan() => {
            let level = if from_high {
                union_cut_height_above(ray.segments(), surface, mask, record.cell, record.pool)
            } else {
                union_cut_height_below(ray.segments(), surface, mask, record.cell, record.pool)
            };
            (level, 1.0)
        }
        Some(_) | None => (Some(surface), cover_fraction(mask)),
    };
    let Some(level) = level else {
        return;
    };
    if let Some((out, cell_area)) = tally {
        if from_high {
            tally_blend_above(ray.segments(), level, f, cell_area, out);
        } else {
            tally_blend_below(ray.segments(), level, f, cell_area, out);
        }
    }
    if from_high {
        ray.blend_above(level, f);
    } else {
        ray.blend_below(level, f);
    }
}

/// Can a stamp whose lowest tip position is `tip_lo` remove anything at a cell
/// whose sliver-safe bound is `conservative_top`?
///
/// `false` ⇒ the cell is **inert** for this stamp: `ray_blend_above` is a
/// no-op, `ray_material_length_above` at the cutter surface is `0.0`, and
/// `lower_conservative_top` is a no-op. The argument, and every step of it is
/// load-bearing:
///
/// 1. `ray_top <= conservative_top` — maintained by design (see
///    [`DexelGrid::conservative_top`]); it is lowered only to an upper bound
///    of the cutter surface across the whole cell, and only when the cell is
///    covered end to end, in which case the blend is a plain
///    `ray_subtract_above` to a surface at or below that bound.
/// 2. `conservative_top <= tip_lo <= tip <= tip + h(d)` — the second step
///    needs `h >= 0`, which is why the caller gates on
///    [`RadialProfileLUT::profile_is_nonneg_total`] rather than assuming it.
/// 3. The surface the kernel actually writes is `(tip + h) as f32`. Rounding
///    to nearest is **monotone**, and `conservative_top` is already an `f32`,
///    so `f32(tip + h) >= f32(conservative_top as f64) = conservative_top >=
///    ray_top`. The `f32`/`f64` boundary does not open a gap.
///
/// Non-strict `<=` throughout is deliberate and checked: at exact equality
/// `ray_blend_above` skips the segment (`seg.exit <= above_lo`),
/// `ray_material_length_above` skips it (`seg.exit <= z`), and
/// `lower_conservative_top` skips it (`surface < self.conservative_top[idx]`
/// is false). Equality is the common case, not a corner one — a flat end mill
/// re-passing ground it already cut at the same Z hits it on every cell.
#[inline]
pub(super) fn cell_can_remove(conservative_top: f32, tip_lo: f64) -> bool {
    let top = conservative_top as f64;
    // Spelled out rather than `!(top <= tip_lo)` so the NaN arm is explicit:
    // an unorderable bound must never be read as "inert".
    top > tip_lo || top.is_nan() || tip_lo.is_nan()
}

/// Clamp a stamp's cell-space bounding box to the grid, or report that the
/// stamp misses the grid entirely.
///
/// **This exists because the open-coded version of it was wrong in two ways at
/// once**, and both only show up when a stamp's footprint leaves the grid —
/// which ordinary projects do all the time (profile lead-ins, edge drills, any
/// op whose boundary extends past the blank).
///
/// 1. `(col_max as usize)` on a **negative** `isize` wraps to a huge value that
///    the following `.min(cols - 1)` then clamps to `cols - 1`. A stamp
///    entirely to the *left* of the grid therefore iterated the whole column
///    range instead of none of it. The per-cell coverage test rejected every
///    one of those cells, so the results were right and the work was not.
/// 2. `row_hi + 1 - row_lo` underflows when the clamps leave `row_lo > row_hi`
///    — a stamp entirely *above* the grid. Debug builds panicked with "attempt
///    to subtract with overflow"; release wrapped. Reproduced by a raster pass
///    at `y ∈ [31, 35]` over a stock whose Y extent is `[0, 24]`
///    (`DELTA_sim_w3.md` §6).
///
/// Returning `None` — a clean skip — is the only correct answer for a stamp
/// with no cells: it is exactly what the cell loop would have computed, and it
/// is what every caller wants.
///
/// The returned bounds satisfy `col_lo <= col_hi < cols` and
/// `row_lo <= row_hi < rows`, given `col_min <= col_max` and
/// `row_min <= row_max` (which `floor`/`ceil` of an ordered pair guarantees).
#[inline]
pub(super) fn clamped_cell_bbox(
    col_min: isize,
    col_max: isize,
    row_min: isize,
    row_max: isize,
    cols: usize,
    rows: usize,
) -> Option<(usize, usize, usize, usize)> {
    if cols == 0 || rows == 0 {
        return None;
    }
    let last_col = (cols - 1) as isize;
    let last_row = (rows - 1) as isize;
    // Entirely off the grid on any of the four sides.
    if col_max < 0 || row_max < 0 || col_min > last_col || row_min > last_row {
        return None;
    }
    Some((
        col_min.max(0) as usize,
        col_max.min(last_col) as usize,
        row_min.max(0) as usize,
        row_max.min(last_row) as usize,
    ))
}

#[derive(Clone, Copy)]
pub(super) struct CuttingCaptureParams<'a> {
    pub(super) toolpath_id: ToolpathId,
    pub(super) move_index: usize,
    pub(super) feed_rate_mm_min: f64,
    pub(super) spindle_rpm: u32,
    pub(super) flute_count: u32,
    pub(super) semantic_item_id: Option<u64>,
    pub(super) span_path: &'a [SpanId],
    pub(super) sample_step_mm: f64,
    pub(super) cut_kinematics: CutKinematics,
    pub(super) capture_arc_engagement: bool,
    /// P3: move sits in a transit-style span (Entry/LinkBridge/LeadOut/
    /// WaterlineCleanup/DressupArtifact). Marks every sample emitted from
    /// this move as `in_transit_span = true`.
    pub(super) in_transit_span: bool,
    /// R-11: the generator's own `MoveIntent` for this move, carried onto
    /// every emitted sample. See `SimulationCutSample::source_intent`.
    pub(super) source_intent: Option<crate::toolpath::MoveIntent>,
}

// ── Grid-generic stamp helpers ───────────────────────────────────────────

// ── STK-01: one cell-scan driver ────────────────────────────────────────

/// What a cell-scan writes into. `DexelGrid` and `GridBand` implement it.
///
/// STK-01: the two differ only in `local(row, col)` against
/// `row * cols + col`, which is exactly what this trait names.
pub(super) trait StampTarget {
    fn origin_u(&self) -> f64;
    fn origin_v(&self) -> f64;
    /// Flat index for a GLOBAL `(row, col)`.
    fn cell_index(&self, row: usize, col: usize) -> usize;
    fn top_at_index(&self, idx: usize) -> f32;
    fn lower_top(&mut self, idx: usize, surface: f32);
    /// The write handle of the ray of the cell and, during a replay, its
    /// G-SIMSCAN F4 record.
    fn cut_parts(&mut self, idx: usize) -> (RayMut<'_>, Option<ToolpathRecord<'_>>);
}

impl StampTarget for DexelGrid {
    #[inline]
    fn origin_u(&self) -> f64 {
        self.origin_u
    }
    #[inline]
    fn origin_v(&self) -> f64 {
        self.origin_v
    }
    #[inline]
    fn cell_index(&self, row: usize, col: usize) -> usize {
        row * self.cols + col
    }
    #[inline]
    #[expect(
        clippy::indexing_slicing,
        reason = "caller derives idx from clamped bounds"
    )]
    fn top_at_index(&self, idx: usize) -> f32 {
        self.conservative_top[idx]
    }
    #[inline]
    fn lower_top(&mut self, idx: usize, surface: f32) {
        self.lower_conservative_top(idx, surface);
    }
    #[inline]
    fn cut_parts(&mut self, idx: usize) -> (RayMut<'_>, Option<ToolpathRecord<'_>>) {
        let band = crate::stock::dexel::band_of(idx, self.cols);
        let parts = self.parts_mut();
        let record = match (
            parts.toolpath_cells.get_mut(idx),
            parts.toolpath_pools.get_mut(band),
        ) {
            (Some(cell), Some(pool)) => Some(ToolpathRecord { cell, pool }),
            (Some(_) | None, _) => None,
        };
        (parts.rays.into_ray_mut(idx), record)
    }
}

impl StampTarget for GridBand<'_> {
    #[inline]
    fn origin_u(&self) -> f64 {
        self.origin_u
    }
    #[inline]
    fn origin_v(&self) -> f64 {
        self.origin_v
    }
    #[inline]
    fn cell_index(&self, row: usize, col: usize) -> usize {
        self.local(row, col)
    }
    #[inline]
    #[expect(
        clippy::indexing_slicing,
        reason = "caller derives idx from clamped bounds"
    )]
    fn top_at_index(&self, idx: usize) -> f32 {
        self.conservative_top[idx]
    }
    #[inline]
    fn lower_top(&mut self, idx: usize, surface: f32) {
        self.lower_conservative_top(idx, surface);
    }
    #[inline]
    fn cut_parts(&mut self, idx: usize) -> (RayMut<'_>, Option<ToolpathRecord<'_>>) {
        let record = match (
            self.toolpath_cells.get_mut(idx),
            self.toolpath_pool.as_deref_mut(),
        ) {
            (Some(cell), Some(pool)) => Some(ToolpathRecord { cell, pool }),
            (Some(_) | None, _) => None,
        };
        (self.rays.get_mut(idx), record)
    }
}

/// What the driver hands one cell to the kernel's closure.
pub(super) enum CellVisit {
    /// The per-cell air-skip rejected this cell. The kernel writes nothing
    /// here, but a metric kernel still has to account for the addend it did
    /// not take — see `stamp_segment_with_metrics`.
    Inert { idx: usize },
    /// The cell is covered and the cutter height above it is known.
    Covered {
        idx: usize,
        /// The cell centre, in the target's planar axes. The metric kernel
        /// measures its engagement against the midpoint disk from here.
        cell_u: f64,
        cell_v: f64,
        coverage: f32,
        /// The covered sub-samples (`coverage` is their share).
        mask: u16,
        /// Where along the segment the cell's closest approach sits. Zero for
        /// a point stamp.
        t_center: f64,
        /// Cutter height above the tip at `dist_sq`.
        h: f64,
    },
}

/// Everything the driver needs that is constant across the scan.
pub(super) struct CellScan<'a> {
    pub(super) lut: &'a RadialProfileLUT,
    pub(super) cell_size: f64,
    pub(super) from_high: bool,
    pub(super) air_skip: bool,
    /// Depth the per-cell air-skip compares `conservative_top` against.
    pub(super) reject_depth: f64,
    /// Depth `cell_upper_bound_surface` is evaluated at.
    pub(super) ub_depth: f64,
    pub(super) col_lo: usize,
    pub(super) col_hi: usize,
    pub(super) row_lo: usize,
    pub(super) row_hi: usize,
}

/// Walk the scan box and call `visit` once per cell the cutter reaches.
///
/// STK-01: the six cell-scan loops in this file repeated the same five steps
/// in the same order — the coverage reject, the flat index, the per-cell
/// air-skip reject, the LUT height with its edge fallback, and the
/// `coverage >= FULL_COVERAGE` conservative-top update. Six copies of a hot
/// loop is six places a fix has to land, and this file is where every stamping
/// defect has landed.
///
/// The driver owns those five steps. Each kernel supplies `coverage_of` —
/// point or swept — and one `visit` closure that mutates the ray and keeps its
/// own accumulators. `visit` is ONE closure rather than a covered/inert pair
/// because the metric kernel's two arms mutate the same locals.
///
/// **The conservative-top update runs after `visit` returns.** In the metric
/// swept kernel it used to run between the ray write and the engagement
/// accumulation; the engagement block reads only locals, so the two commute
/// and the grid is unchanged. `the_six_cell_loops_write_the_bits_they_wrote_before_the_driver`
/// is what proves that.
#[inline]
pub(super) fn for_each_covered_cell<T, C, F>(
    target: &mut T,
    scan: &CellScan<'_>,
    coverage_of: C,
    mut visit: F,
) where
    T: StampTarget + ?Sized,
    C: Fn(f64, f64) -> (u16, f64, f64),
    F: FnMut(&mut T, CellVisit),
{
    let cs = scan.cell_size;
    let (origin_u, origin_v) = (target.origin_u(), target.origin_v());
    let cells = CellBox {
        origin_u,
        origin_v,
        cell_size: cs,
        col_lo: scan.col_lo,
        col_hi: scan.col_hi,
        row_lo: scan.row_lo,
        row_hi: scan.row_hi,
    };
    walk_cell_box(&cells, |row, col, cell_u, cell_v| {
        let (mask, t_center, dist_sq) = coverage_of(cell_u, cell_v);
        if mask == 0 {
            return;
        }
        let coverage = cover_fraction(mask);
        let idx = target.cell_index(row, col);
        if scan.air_skip && !cell_can_remove(target.top_at_index(idx), scan.reject_depth) {
            visit(target, CellVisit::Inert { idx });
            return;
        }
        let Some(h) = lut_h_with_edge_fallback(scan.lut, dist_sq) else {
            return;
        };
        visit(
            target,
            CellVisit::Covered {
                idx,
                cell_u,
                cell_v,
                coverage,
                mask,
                t_center,
                h,
            },
        );
        if scan.from_high
            && coverage >= FULL_COVERAGE
            && let Some(ub) = cell_upper_bound_surface(scan.lut, dist_sq, cs, scan.ub_depth)
        {
            target.lower_top(idx, ub as f32);
        }
    });
}

/// A rectangle of cells on one grid: the nodes `row_lo..=row_hi` by
/// `col_lo..=col_hi`, already clamped to the grid ([`clamped_cell_bbox`]).
pub(super) struct CellBox {
    pub(super) origin_u: f64,
    pub(super) origin_v: f64,
    pub(super) cell_size: f64,
    pub(super) col_lo: usize,
    pub(super) col_hi: usize,
    pub(super) row_lo: usize,
    pub(super) row_hi: usize,
}

/// The one row-major walk over a cell rectangle. `visit` gets the row, the
/// column and the cell centre `(u, v)`.
///
/// [`for_each_covered_cell`] (the cutter scan, STK-01) and the stock-change
/// scans (`stock_edit.rs`, S3) both walk cells through this function, so
/// the cell-centre arithmetic exists once.
#[inline]
pub(super) fn walk_cell_box<F>(cells: &CellBox, mut visit: F)
where
    F: FnMut(usize, usize, f64, f64),
{
    let cs = cells.cell_size;
    for row in cells.row_lo..=cells.row_hi {
        let cell_v = cells.origin_v + row as f64 * cs;
        for col in cells.col_lo..=cells.col_hi {
            let cell_u = cells.origin_u + col as f64 * cs;
            visit(row, col, cell_u, cell_v);
        }
    }
}

/// Stamp a tool at a single position on a grid (axis-agnostic).
///
/// `(cu, cv)` is the tool center in the grid's planar axes.
/// `tip_depth` is the tool tip coordinate along the grid's ray axis.
/// `from_high` selects `subtract_above` (true) or `subtract_below` (false).
///
/// Uses sub-cell area-weighted coverage (F.a, see
/// `DEXEL_Z_ONLY_INVESTIGATION.md` §6.F): boundary cells are blended toward
/// the cutter surface by their fractional coverage `f` instead of flipping
/// binary on/off at the cell-center crossing.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn stamp_point_on_grid(
    grid: &mut DexelGrid,
    lut: &RadialProfileLUT,
    radius: f64,
    cu: f64,
    cv: f64,
    tip_depth: f64,
    from_high: bool,
    mip: Option<&mut TileMaxTop>,
) {
    // S2. This kernel has no metric accumulators at all, so an inert cell can
    // simply be dropped — no `pre_volume`/`post_volume` bookkeeping to
    // reproduce, unlike `stamp_segment_with_metrics`.
    let air_skip = mip.is_some() && from_high && lut.profile_is_nonneg_total();
    let mut mip = if air_skip { mip } else { None };
    let cs = grid.cell_size;
    // §6.F gap 3: extend bounding box past `r` so annular cells (centers
    // outside disk but sub-samples reaching into it) are visited. The
    // sub-sample half-extent diagonal is `cs·SUBSAMPLE_HALF_EXTENT·√2 ≈
    // 0.53 cs`; floor/ceil rounding adds a further ~cs margin. The kernel
    // returns coverage=0 for genuinely-outside cells via its fast-outside
    // check, so a tight scan_radius is fine.
    let scan_radius = radius + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;

    let col_min = ((cu - scan_radius - grid.origin_u) / cs).floor() as isize;
    let col_max = ((cu + scan_radius - grid.origin_u) / cs).ceil() as isize;
    let row_min = ((cv - scan_radius - grid.origin_v) / cs).floor() as isize;
    let row_max = ((cv + scan_radius - grid.origin_v) / cs).ceil() as isize;

    // A stamp whose footprint misses the grid has no cells to visit — see
    // `clamped_cell_bbox` for the two defects the open-coded clamp carried.
    let Some((col_lo, col_hi, row_lo, row_hi)) =
        clamped_cell_bbox(col_min, col_max, row_min, row_max, grid.cols, grid.rows)
    else {
        return;
    };

    if let Some(m) = mip.as_mut() {
        let bbox_cells = (row_hi + 1 - row_lo).saturating_mul(col_hi + 1 - col_lo);
        m.refresh_if_due(grid);
        m.charge(bbox_cells as u64);
        if !cell_can_remove(m.max_over(row_lo, row_hi, col_lo, col_hi), tip_depth) {
            m.note_stamp_skipped();
            return;
        }
        m.note_stamp_run(bbox_cells as u64, 0);
    }

    let r_sq = lut.radius_sq();

    // The driver owns the coverage reject, the air-skip reject, the LUT
    // lookup and the A/M10 conservative-top update. §6.F gap 3: interior cells
    // query h at the cell centre; annular cells (centre outside the disk) fall
    // back to h at the cutter edge — `lut_h_with_edge_fallback`, in the driver.
    let scan = CellScan {
        lut,
        cell_size: cs,
        from_high,
        air_skip,
        reject_depth: tip_depth,
        ub_depth: tip_depth,
        col_lo,
        col_hi,
        row_lo,
        row_hi,
    };
    let ring = BladeRing::of(lut);
    for_each_covered_cell(
        grid,
        &scan,
        |cell_u, cell_v| {
            let du = cell_u - cu;
            let dv = cell_v - cv;
            let (mask, dist_sq) = point_coverage(du, dv, r_sq, cs, ring);
            (mask, 0.0, dist_sq)
        },
        |grid, visit| {
            let CellVisit::Covered { idx, mask, h, .. } = visit else {
                return;
            };
            let surface = if from_high {
                tip_depth + h
            } else {
                tip_depth - h
            } as f32;
            let (mut ray, cell) = grid.cut_parts(idx);
            cut_cell(&mut ray, surface, mask, from_high, cell, None);
        },
    );
}

/// Stamp a tool along a linear segment on a grid (axis-agnostic).
///
/// `start` and `end` are `(u, v, depth)` — the segment endpoints decomposed
/// into the grid's planar axes (u, v) and ray-depth axis (depth).
///
/// Uses sub-cell coverage (F.a — see [`stamp_point_on_grid`]) to area-weight
/// per-cell ray updates against the swept-stadium footprint.
pub(super) fn stamp_segment_on_grid(
    grid: &mut DexelGrid,
    lut: &RadialProfileLUT,
    radius: f64,
    start: (f64, f64, f64),
    end: (f64, f64, f64),
    from_high: bool,
    mip: Option<&mut TileMaxTop>,
) {
    let (su, sv, sd) = start;
    let (eu, ev, ed) = end;
    let seg_du = eu - su;
    let seg_dv = ev - sv;
    let seg_dd = ed - sd;
    let seg_len_sq = seg_du * seg_du + seg_dv * seg_dv;

    // S2 — see `stamp_point_on_grid`. No accumulators here either.
    let air_skip = mip.is_some() && from_high && lut.profile_is_nonneg_total();
    let mut mip = if air_skip { mip } else { None };

    // Degenerate segment (zero planar length) — stamp at the min depth.
    if seg_len_sq < 1e-20 {
        let d = sd.min(ed);
        stamp_point_on_grid(grid, lut, radius, su, sv, d, from_high, mip);
        return;
    }

    let inv_seg_len_sq = 1.0 / seg_len_sq;
    let cs = grid.cell_size;
    let r_sq = lut.radius_sq();
    // S7: the coverage fast-path radii are constant across the whole stamp.
    let fast = CoverageFastPath::new(r_sq, cs);
    // §6.F gap 3: extend scan by cs·√2 to capture annular cells.
    let scan_radius = radius + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;

    let u_min = su.min(eu) - scan_radius;
    let u_max = su.max(eu) + scan_radius;
    let v_min = sv.min(ev) - scan_radius;
    let v_max = sv.max(ev) + scan_radius;

    // Same clamp defect as `stamp_point_on_grid`: with the footprint above or
    // right of the grid the clamps left `row_lo > row_hi`, and the
    // `bbox_cells` line below underflowed in debug. See `clamped_cell_bbox`.
    let col_min = ((u_min - grid.origin_u) / cs).floor() as isize;
    let col_max = ((u_max - grid.origin_u) / cs).ceil() as isize;
    let row_min = ((v_min - grid.origin_v) / cs).floor() as isize;
    let row_max = ((v_max - grid.origin_v) / cs).ceil() as isize;
    let Some((col_lo, col_hi, row_lo, row_hi)) =
        clamped_cell_bbox(col_min, col_max, row_min, row_max, grid.cols, grid.rows)
    else {
        return;
    };

    let tip_lo = segment_tip_low(sd, seg_dd);
    if let Some(m) = mip.as_mut() {
        let bbox_cells = (row_hi + 1 - row_lo).saturating_mul(col_hi + 1 - col_lo);
        m.refresh_if_due(grid);
        m.charge(bbox_cells as u64);
        if !cell_can_remove(m.max_over(row_lo, row_hi, col_lo, col_hi), tip_lo) {
            m.note_stamp_skipped();
            return;
        }
        m.note_stamp_run(bbox_cells as u64, 0);
    }

    // A/M10 — see `stamp_point_on_grid`. The tip height is interpolated at the
    // cell centre, so `ub_depth` takes the higher endpoint: a ramping segment
    // must not be credited with the deeper end of its own travel.
    let scan = CellScan {
        lut,
        cell_size: cs,
        from_high,
        air_skip,
        reject_depth: tip_lo,
        ub_depth: sd.max(ed),
        col_lo,
        col_hi,
        row_lo,
        row_hi,
    };
    let ring = BladeRing::of(lut);
    let deep_end = deeper_at_end(seg_dd, from_high);
    let rule = SegmentSurface::new(lut, (su, sv, sd), (seg_du, seg_dv, seg_dd), from_high);
    for_each_covered_cell(
        grid,
        &scan,
        |cell_u, cell_v| {
            swept_coverage(
                cell_u,
                cell_v,
                su,
                sv,
                seg_du,
                seg_dv,
                inv_seg_len_sq,
                r_sq,
                cs,
                fast,
                ring,
                deep_end,
            )
        },
        |grid, visit| {
            let CellVisit::Covered {
                idx,
                cell_u,
                cell_v,
                mask,
                t_center,
                h,
                ..
            } = visit
            else {
                return;
            };
            let surface = rule.at(lut, cell_u, cell_v, t_center, h) as f32;
            let (mut ray, cell) = grid.cut_parts(idx);
            cut_cell(&mut ray, surface, mask, from_high, cell, None);
        },
    );
}

/// One row band's share of a single **playback** stamp.
///
/// The playback kernel collects no metrics, so this carries only what the S2
/// mip's own bookkeeping needs — which is the whole point of the SIM w6 wave:
/// [`StampPartial`] is 80 B of accumulators that reduce into four published
/// numbers, and the playback replay publishes none of them.
///
/// **`stamp_skipped` starts `true` and is `&`-reduced**, exactly as
/// [`StampPartial`] does it: a band the stamp never reaches contributes
/// "skipped", so the reduced value means *every* band skipped. That is the
/// only reading under which the mip's `stamps_skipped` counter keeps meaning
/// what its name says.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlaybackPartial {
    /// Cells inside this band's clipped bounding box. Feeds the mip's refresh
    /// budget and its diagnostics; no other reader.
    pub(super) bbox_cells: u64,
    pub(super) stamp_skipped: bool,
}

impl PlaybackPartial {
    pub(super) fn empty() -> Self {
        Self {
            bbox_cells: 0,
            stamp_skipped: true,
        }
    }

    /// Fold another band's share of the SAME stamp in.
    ///
    /// Both channels are order-independent — a sum of disjoint counts and a
    /// boolean `and` — so unlike [`StampPartial::merge`] there is nothing here
    /// that reassociates. That is the structural reason the playback banding
    /// can promise bit-identity outright instead of "deterministically
    /// reassociated": the kernel writes only to cells, and cells are
    /// partitioned by the bands.
    pub(super) fn merge(&mut self, other: &Self) {
        self.bbox_cells += other.bbox_cells;
        self.stamp_skipped &= other.stamp_skipped;
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
/// [`stamp_segment_on_grid`], restricted to one row band (SIM w6).
///
/// The band-clipped twin of the non-metric playback kernel. Every per-cell
/// expression below is **verbatim** from `stamp_segment_on_grid` (and, in the
/// degenerate branch, from [`stamp_point_on_grid`]) — what changes is only
/// which rows are walked and which slice they are indexed through.
///
/// # Why this is bit-identical and not merely deterministic
///
/// A cell belongs to exactly one band, and a band replays its share of a batch
/// in the original stamp order, so every cell still sees its stamps in the
/// original sequence — which is what `ray_blend_above`'s non-commutativity at
/// `f < 1` requires. There are no cross-cell accumulators at all in this
/// kernel (that is the entire difference from `stamp_segment_with_metrics`), so
/// there is no sum to reassociate and no reduce to order.
///
/// # The mip is asked about the GLOBAL bounding box
///
/// Deliberately, and for a different reason than in the metric kernel. There
/// the band-local whole-stamp skip was *unsound* because it dropped an addend
/// from two separately-summed volume channels. Here a band-local skip would be
/// sound — but it would make `PlaybackPartial::stamp_skipped` mean "this band
/// skipped", which is not what the mip's counter is documented to count, and it
/// would let the two dispatch shapes disagree about the refresh cadence for a
/// reason that is harder to state than "they don't". Asking about the global
/// box makes every band reach one verdict, as in the metric kernel.
///
/// # `fast` is passed in, and that is the fix for a measured loss
///
/// [`CoverageFastPath::new`] is a handful of `sqrt`s plus up to four bounded ULP
/// walks, each with its own `sqrt`. In `stamp_segment_on_grid` it runs once per
/// **stamp**; the naive banding ran it once per **(band, stamp)**, so a stamp
/// spread over `k` bands paid it `k` times. On a cheap kernel that is not a
/// rounding error: the first SIM w6 A/B had banded dispatch at **0.42×** — a
/// 2.4× LOSS — at one thread on a coarse-cell fixture, which is the regime where
/// a stamp is few cells and the per-band fixed cost dominates.
///
/// Its two arguments are `lut.radius_sq()` and `band.cell_size`, neither of
/// which moves inside a replay, so the driver computes it **once per batch** and
/// hands the same value to every band. Bit-identical by construction — it is the
/// same pure function of the same two inputs.
pub(super) fn stamp_segment_on_band(
    band: &mut GridBand<'_>,
    lut: &RadialProfileLUT,
    radius: f64,
    start: (f64, f64, f64),
    end: (f64, f64, f64),
    from_high: bool,
    mip: Option<&TileMaxTop>,
    fast: CoverageFastPath,
    skip: SurfaceSkip,
) -> PlaybackPartial {
    let (su, sv, sd) = start;
    let (eu, ev, ed) = end;
    let seg_du = eu - su;
    let seg_dv = ev - sv;
    let seg_dd = ed - sd;
    let seg_len_sq = seg_du * seg_du + seg_dv * seg_dv;

    // S2 — same three preconditions as every other kernel, read off the table
    // that will actually be queried.
    let air_skip = mip.is_some() && from_high && lut.profile_is_nonneg_total();

    let mut out = PlaybackPartial::empty();
    if band.rows == 0 || band.cols == 0 {
        return out;
    }

    let cs = band.cell_size;
    // §6.F gap 3: extend scan by cs·√2 to capture annular cells.
    let scan_radius = radius + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;

    // ── Degenerate segment (zero planar length) — the `stamp_point_on_grid`
    // delegation `stamp_segment_on_grid` performs, inlined so the band clip
    // can apply to it. `d` is `sd.min(ed)`, verbatim from that call site.
    if seg_len_sq < 1e-20 {
        let d = sd.min(ed);
        let r_sq = lut.radius_sq();

        let col_min = ((su - scan_radius - band.origin_u) / cs).floor() as isize;
        let col_max = ((su + scan_radius - band.origin_u) / cs).ceil() as isize;
        let row_min = ((sv - scan_radius - band.origin_v) / cs).floor() as isize;
        let row_max = ((sv + scan_radius - band.origin_v) / cs).ceil() as isize;
        let Some((col_lo_g, col_hi_g, row_lo_g, row_hi_g)) = clamped_cell_bbox(
            col_min,
            col_max,
            row_min,
            row_max,
            band.cols,
            band.grid_rows,
        ) else {
            return out;
        };
        if let Some(m) = mip
            && air_skip
            && !cell_can_remove(m.max_over(row_lo_g, row_hi_g, col_lo_g, col_hi_g), d)
        {
            return out;
        }

        let col_lo = col_lo_g;
        let col_hi = col_hi_g.min(band.cols - 1);
        let row_lo = row_lo_g.max(band.row_offset);
        let row_hi = row_hi_g.min(band.last_row());
        if row_lo > row_hi || col_lo > col_hi {
            return out;
        }
        out.bbox_cells = ((row_hi + 1 - row_lo) * (col_hi + 1 - col_lo)) as u64;
        out.stamp_skipped = false;

        let scan = CellScan {
            lut,
            cell_size: cs,
            from_high,
            air_skip,
            reject_depth: d,
            ub_depth: d,
            col_lo,
            col_hi,
            row_lo,
            row_hi,
        };
        let ring = BladeRing::of(lut);
        for_each_covered_cell(
            band,
            &scan,
            |cell_u, cell_v| {
                let du = cell_u - su;
                let dv = cell_v - sv;
                let (mask, dist_sq) = point_coverage(du, dv, r_sq, cs, ring);
                (mask, 0.0, dist_sq)
            },
            |band, visit| {
                let CellVisit::Covered { idx, mask, h, .. } = visit else {
                    return;
                };
                let surface = if from_high { d + h } else { d - h } as f32;
                let (mut ray, cell) = band.cut_parts(idx);
                cut_cell(&mut ray, surface, mask, from_high, cell, None);
            },
        );
        return out;
    }

    let u_min = su.min(eu) - scan_radius;
    let u_max = su.max(eu) + scan_radius;
    let v_min = sv.min(ev) - scan_radius;
    let v_max = sv.max(ev) + scan_radius;

    let Some((col_lo_g, col_hi_g, row_lo_g, row_hi_g)) = clamped_cell_bbox(
        ((u_min - band.origin_u) / cs).floor() as isize,
        ((u_max - band.origin_u) / cs).ceil() as isize,
        ((v_min - band.origin_v) / cs).floor() as isize,
        ((v_max - band.origin_v) / cs).ceil() as isize,
        band.cols,
        band.grid_rows,
    ) else {
        return out;
    };

    let tip_lo = segment_tip_low(sd, seg_dd);
    if let Some(m) = mip
        && air_skip
        && !cell_can_remove(m.max_over(row_lo_g, row_hi_g, col_lo_g, col_hi_g), tip_lo)
    {
        return out;
    }

    let col_lo = col_lo_g;
    let col_hi = col_hi_g.min(band.cols - 1);
    let row_lo = row_lo_g.max(band.row_offset);
    let row_hi = row_hi_g.min(band.last_row());
    if row_lo > row_hi || col_lo > col_hi {
        return out;
    }
    out.bbox_cells = ((row_hi + 1 - row_lo) * (col_hi + 1 - col_lo)) as u64;
    out.stamp_skipped = false;

    let inv_seg_len_sq = 1.0 / seg_len_sq;
    let r_sq = lut.radius_sq();

    let scan = CellScan {
        lut,
        cell_size: cs,
        from_high,
        air_skip,
        reject_depth: tip_lo,
        ub_depth: sd.max(ed),
        col_lo,
        col_hi,
        row_lo,
        row_hi,
    };
    let ring = BladeRing::of(lut);
    let deep_end = deeper_at_end(seg_dd, from_high);
    let rule = SegmentSurface::new(lut, (su, sv, sd), (seg_du, seg_dv, seg_dd), from_high);
    // K1: the per-segment part of the surface skip, once per segment.
    let skip_floor = SurfaceSkipFloor::new(
        skip,
        lut,
        &rule,
        from_high,
        band.has_added_material,
        scan_radius,
        cs,
        tip_lo,
    );
    for_each_covered_cell(
        band,
        &scan,
        |cell_u, cell_v| {
            swept_coverage(
                cell_u,
                cell_v,
                su,
                sv,
                seg_du,
                seg_dv,
                inv_seg_len_sq,
                r_sq,
                cs,
                fast,
                ring,
                deep_end,
            )
        },
        |band, visit| {
            let CellVisit::Covered {
                idx,
                cell_u,
                cell_v,
                mask,
                t_center,
                h,
                ..
            } = visit
            else {
                return;
            };
            // K1: `h` is the height at `dist_sq`, the squared distance from
            // the cell centre to this segment (`swept_coverage` without a
            // ring), so it is the `h_center` of the floor. A cell that the
            // stamp cannot cut takes no search and no cut; the driver still
            // runs its `lower_top` after this closure, as before.
            if let Some(floor) = skip_floor
                && floor.cannot_cut(band.top_at_index(idx), h)
                && !band.has_level_slot(idx)
            {
                #[cfg(test)]
                surface_skip_probe::bump();
                return;
            }
            let surface = rule.at(lut, cell_u, cell_v, t_center, h) as f32;
            let (mut ray, cell) = band.cut_parts(idx);
            cut_cell(&mut ray, surface, mask, from_high, cell, None);
        },
    );

    out
}

/// G-VDEPTH (2026-11-25): one cut cell's share of the engaged depth.
///
/// The engaged depth of a stamp is the height of the material that the
/// cutter touches: from the lowest cutter surface over a cell that the stamp
/// cuts up to the highest material top over a cell that the stamp cuts. The
/// two can be different cells. On a V-bit in a groove the low point is the
/// tip, at the axis, and the top is the wood beside the flank.
///
/// Before G-VDEPTH the depth was the largest height that ONE cell lost in
/// ONE stamp. That height equals the depth only where a cell loses its full
/// column at once: a flat end mill whose stamp is longer than a cell. On a
/// cone the previous stamp already cut most of each column, so one stamp
/// removes about `stamp length / tan(half angle)`. The wanaka V op read
/// 2.236 mm over 6.4 mm of wood.
///
/// Both values sit on the cut side: `s = surface` when the cutter comes from
/// the high side, `s = -surface` otherwise. Then `low = s` and
/// `top = s + material`.
///
/// The material of a cell ([`Self::material_of`]):
///
/// - a cell that the stamp covers to [`PERP_COVERAGE_GATE`] gives
///   `pre_fresh`, the material on the cut side of the surface before the
///   stamp: its full column is under the cutter;
/// - a cell that the stamp covers in part gives only what it removed. A
///   partly covered cell at the edge of an earlier pass keeps a blend
///   residue (the coverage blend), and a later level along the same wall
///   would otherwise read that residue as wood up to the stock top.
///
/// So `top - low >= removed` for every cut cell: the depth is never below
/// the old reading. A flat end mill whose moves are shorter than a cell
/// meets every new cell in part first, so its depth can still read low.
#[derive(Clone, Copy, Debug)]
pub(super) struct EngagedSpan {
    pub(super) top: f32,
    pub(super) low: f32,
}

impl EngagedSpan {
    /// The material of one cut cell: `pre_fresh` at full coverage, else
    /// the removed height (see the type docs).
    #[inline]
    pub(super) fn material_of(coverage: f32, pre_fresh: f64, removed: f64) -> f64 {
        if coverage >= PERP_COVERAGE_GATE {
            pre_fresh
        } else {
            removed
        }
    }

    /// The span of one cell: the cutter surface over the cell (the tip
    /// depth plus the profile height) and its material
    /// ([`Self::material_of`]).
    #[inline]
    pub(super) fn of_cell(cell_tool_surface: f64, material: f64, from_high: bool) -> Self {
        let s = if from_high {
            cell_tool_surface
        } else {
            -cell_tool_surface
        };
        Self {
            top: (s + material.max(0.0)) as f32,
            low: s as f32,
        }
    }
}

/// One row band's share of a single stamp's metrics (PERF_REVIEW S3).
///
/// The metric kernel used to return the four published numbers directly. It
/// now returns the *accumulators* instead, so a stamp split across row bands
/// can be reduced before those numbers are formed. With one band covering
/// every row — the serial path — [`Self::finish`] reproduces the pre-S3
/// expressions verbatim.
///
/// # Which of these reduce exactly and which do not
///
/// `engaged_top` and `perp_max` are maxima, `engaged_low` and `perp_min`
/// are minima:
/// order-independent, so banding cannot move them. `pre_volume` and
/// `post_volume` are **sums**, and `(a₁+a₂)+(a₃+a₄)` is not
/// `((a₁+a₂)+a₃)+a₄` in `f64` — so banding reassociates the removed-volume
/// sum. That is a real, if tiny, departure from the serial value, and it is
/// why the review's "bit-identical" claim for S3 does not survive contact
/// with the volume channel; see `band.rs`.
#[derive(Clone, Copy, Debug)]
pub(super) struct StampPartial {
    pub(super) pre_volume: f64,
    pub(super) post_volume: f64,
    /// G-VDEPTH: the highest material top over a cell that this stamp cuts,
    /// on the cut side ([`EngagedSpan`]). `f32`, as the dexel lengths are,
    /// so the partial stays at 80 B.
    pub(super) engaged_top: f32,
    /// G-VDEPTH: the lowest cutter surface over a cell that this stamp cuts,
    /// on the cut side ([`EngagedSpan`]).
    pub(super) engaged_low: f32,
    /// G-LAYER: the largest material of ONE cut cell, on the cut side
    /// ([`EngagedSpan::material_of`], stored as `top - low` of that cell's
    /// [`EngagedSpan`]). It never combines two cells, so it is at most
    /// `engaged_top - engaged_low`. See [`Self::layer_mm`].
    pub(super) layer: f32,
    pub(super) perp_min: f64,
    pub(super) perp_max: f64,
    /// The pure-vertical branch, which has one running sum instead of a
    /// pre/post pair. Every band agrees on this — it is a property of the
    /// segment, not of the cells.
    pub(super) degenerate: bool,
    pub(super) descent: f64,
    pub(super) removed_volume: f64,
    /// Cells inside this band's clipped bounding box. Diagnostics for the S2
    /// sentries and the delta doc; no production reader. G-LAYER: `u32`
    /// (saturating), so that [`Self::layer`] fits and the partial stays at
    /// 80 B; one stamp band holds far fewer than `u32::MAX` cells.
    pub(super) bbox_cells: u32,
    pub(super) cells_skipped: u32,
    pub(super) stamp_skipped: bool,
    /// S1: what material this stamp removed. Filled only on a grid with
    /// [`crate::stock::dexel::DexelGrid::has_added_material`]; empty on a
    /// one-material stock. It sits BESIDE the volume sums above and never
    /// feeds them, so the published numbers do not move. Six bytes in the
    /// tail padding: the partial stays at 80 B.
    pub(super) removed_by_slot: SlotTally,
}

impl StampPartial {
    pub(super) fn empty() -> Self {
        Self {
            pre_volume: 0.0,
            post_volume: 0.0,
            engaged_top: f32::NEG_INFINITY,
            engaged_low: f32::INFINITY,
            layer: 0.0,
            perp_min: f64::INFINITY,
            perp_max: f64::NEG_INFINITY,
            degenerate: false,
            descent: 0.0,
            removed_volume: 0.0,
            bbox_cells: 0,
            cells_skipped: 0,
            stamp_skipped: true,
            removed_by_slot: SlotTally::default(),
        }
    }

    /// The material this stamp removed (S1). A one-material stock gives the
    /// stock slot and no flag.
    pub(super) fn material_cut(&self) -> MaterialCut {
        self.removed_by_slot.material_cut(self.removed_volume_mm3())
    }

    /// The removed volume `finish` publishes, without its other metrics.
    fn removed_volume_mm3(&self) -> f64 {
        if self.degenerate {
            self.removed_volume
        } else {
            (self.pre_volume - self.post_volume).max(0.0)
        }
    }

    /// Fold another band's share of the SAME stamp into this one.
    ///
    /// Bands are merged in row order, so the reassociation is fixed by the
    /// grid geometry and not by which thread finished first.
    pub(super) fn merge(&mut self, other: &Self) {
        self.pre_volume += other.pre_volume;
        self.post_volume += other.post_volume;
        self.removed_volume += other.removed_volume;
        self.removed_by_slot.merge(&other.removed_by_slot);
        if other.engaged_top > self.engaged_top {
            self.engaged_top = other.engaged_top;
        }
        if other.engaged_low < self.engaged_low {
            self.engaged_low = other.engaged_low;
        }
        if other.layer > self.layer {
            self.layer = other.layer;
        }
        if other.perp_min < self.perp_min {
            self.perp_min = other.perp_min;
        }
        if other.perp_max > self.perp_max {
            self.perp_max = other.perp_max;
        }
        self.degenerate |= other.degenerate;
        if other.descent > self.descent {
            self.descent = other.descent;
        }
        self.bbox_cells = self.bbox_cells.saturating_add(other.bbox_cells);
        self.cells_skipped = self.cells_skipped.saturating_add(other.cells_skipped);
        self.stamp_skipped &= other.stamp_skipped;
    }

    /// Add one cut cell to the engaged span ([`EngagedSpan`]) and to the
    /// layer (G-LAYER: the material of this one cell, `top - low`).
    #[inline]
    pub(super) fn record_engaged_cell(&mut self, cell: EngagedSpan) {
        if cell.top > self.engaged_top {
            self.engaged_top = cell.top;
        }
        if cell.low < self.engaged_low {
            self.engaged_low = cell.low;
        }
        let layer = cell.top - cell.low;
        if layer > self.layer {
            self.layer = layer;
        }
    }

    /// G-LAYER: the layer of the stamp, mm: the largest material over ONE
    /// cell that the stamp cuts ([`EngagedSpan::material_of`]). It is what
    /// is under the cutter at the time of the cut. The engaged depth
    /// ([`Self::engaged_depth_mm`]) is the height of the contact: its top
    /// and its low point can be two different cells. A ball between two
    /// finished walls with a 0.5 mm skin has a tall contact and a 0.5 mm
    /// layer. `0.0` when the stamp cuts no cell. A pure-vertical stamp
    /// gives its descent, as [`Self::finish`] does for the depth.
    ///
    /// Always `<= engaged_depth_mm()`: every cell's top is at most the
    /// highest top and its low point at least the lowest low point. The
    /// only difference is the `f32` rounding of `top - low`, which the
    /// final `min` removes.
    pub(super) fn layer_mm(&self) -> f64 {
        if self.degenerate {
            return self.descent;
        }
        let engaged = self.engaged_depth_mm();
        let layer = f64::from(self.layer);
        debug_assert!(
            layer <= engaged + 1e-6 * engaged.max(1.0),
            "G-LAYER: layer {layer} mm above the engaged depth {engaged} mm"
        );
        layer.min(engaged)
    }

    /// G-VDEPTH: the engaged depth of the stamp, mm: the highest material
    /// top over a cut cell minus the lowest cutter surface over a cut cell
    /// ([`EngagedSpan`]). `0.0` when the stamp cuts no cell.
    pub(super) fn engaged_depth_mm(&self) -> f64 {
        if self.engaged_top >= self.engaged_low {
            f64::from(self.engaged_top) - f64::from(self.engaged_low)
        } else {
            0.0
        }
    }

    /// Form the four published numbers.
    ///
    /// # The engagement denominator is WIDTH(d), not ENV (U3 / Phase M3)
    ///
    /// This used to divide by `2.0 * radius`, where `radius` was the caller's
    /// `envelope_radius_mm()` — the same scalar that sizes the stamp's
    /// bounding box. One scalar answered two different questions: the bbox
    /// wants the envelope (still does, and that argument is unchanged), while
    /// the engagement fraction wants the diameter that is actually **cutting**
    /// at this stamp's own axial DOC. On the shipped R1.0 tapered ball at
    /// 0.5 mm DOC the shank is `3.0 / 0.8660 = 3.464×` too wide, so every
    /// engagement reading on a tapered tool was normalised by a part of the
    /// cutter that was nowhere near the material. Measured exposure:
    /// `planning/rapid_safety_2026-08-28/M1_RESULTS.md` (time-weighted mean
    /// engagement 3.69× and 5.74× low on the two wanaka taper finish ops).
    ///
    /// The correction is deliberately **local**: the cutter is evaluated at a
    /// depth this partial already carries, with no stock query. It is *not*
    /// routed through `max_clearance_tip_z_for_profile`, which answers a
    /// different question (`PLAN.md` M3).
    ///
    /// **The correction is monotone.** `width_at_height` is capped at
    /// `radius()` for every shipped shape, so `engagement_radius_mm(d) <=
    /// envelope_radius_mm()` always and no reading can come out LOWER than it
    /// did before. Engagement, the derived arc and everything downstream of
    /// them rise or stay put; air-cut time can only fall. A fixture that moves
    /// the other way is a finding about the patch, not about the tool — which
    /// includes the transit spans whose dexel axial DOC reads high (P3): there
    /// the engaged radius saturates at the envelope and the fraction is simply
    /// unchanged.
    ///
    /// The depth is [`Self::engaged_depth_mm`], which is the same `f64` this function
    /// publishes as element 0 of the tuple and hence as
    /// `SimulationCutSample::axial_doc_mm`. That identity is what makes
    /// `tool_load::power`'s `engagement_radius(depth) × (arc / π)` (M4-A: the
    /// depth of the power door is `axial_engagement_mm`, the same value on a
    /// sample that is not folded)
    /// self-consistent: after this fix the arc it multiplies is derived from a
    /// fraction taken over the same engaged width, so `power.rs` needs no
    /// change of its own.
    pub(super) fn finish(
        &self,
        cutter: &dyn MillingCutter,
        capture_arc_engagement: bool,
    ) -> (f64, f64, Option<f64>, f64) {
        if self.degenerate {
            let radial = if self.removed_volume > 1e-9 { 1.0 } else { 0.0 };
            return (self.descent, radial, None, self.removed_volume);
        }
        // Width of cut perpendicular to motion / ENGAGED tool diameter.
        //
        // Identity on a flat endmill by construction, not by branching on tool
        // type: `FlatEndmill::width_at_height` returns `self.radius()` at every
        // height — the same `diameter() / 2.0` the old `radius` argument came
        // from — so both operands of the division are bit-identical to the
        // pre-fix ones. `flat_endmill_denominator_is_the_envelope_radius`
        // pins that.
        //
        // The `> 0.0` guard is defensive, not reachable on any shipped shape:
        // `perp_min`/`perp_max` are only recorded for a cell carrying
        // `pre_fresh > FRESH_MATERIAL_THRESHOLD_MM` at coverage >= 0.95
        // (see `stamp_segment_with_metrics`), which forces a removal well
        // above the `1e-6` bar that sets the engaged span, and every cutter
        // shape has a strictly positive `width_at_height` for a positive
        // height. Reading full immersion is nevertheless the right answer if
        // it ever fired: a measured perpendicular extent against a vanishing
        // engaged width IS a full slot.
        //
        // The clamp to 1.0 is pre-existing and deliberately kept: the metric
        // is CENSORED at full immersion, not extrapolated past it. M1 §8 L1
        // measured 203,360 samples project-wide that saturate under the
        // corrected denominator, and L2 records that the raw metric was
        // already censored for 80,656 of them.
        //
        // Evaluated INSIDE the guard: M1 measured ~48 % of cutting samples
        // (2,391,921 of 4,987,734) reading a hard zero here, and none of them
        // need a profile lookup.
        let engaged_depth_mm = self.engaged_depth_mm();
        let radial_engagement = if self.perp_max > self.perp_min {
            let engaged_radius = cutter.engagement_radius_mm(engaged_depth_mm);
            if engaged_radius > 0.0 {
                ((self.perp_max - self.perp_min) / (2.0 * engaged_radius)).clamp(0.0, 1.0)
            } else {
                1.0
            }
        } else {
            0.0
        };
        // Engagement arc derived geometrically from radial engagement. The
        // conventional CAM relationship (one-sided side bite of width W = D ·
        // radial_engagement on a cutter of diameter D): arc = arccos(1 − 2 ·
        // radial). Reads π/2 at half-immersion (RWoC=0.5) and π at full slot
        // (RWoC=1.0) — matching the tooth-load arc convention the chipload
        // formula expects. Since M3 the `D` in that relationship is the
        // ENGAGED diameter, which is what makes the arc a real immersion angle
        // on a tapered tool rather than an immersion angle of the shank.
        //
        // Computing this from radial rather than per-cell bearing binning
        // avoids the dense-sample lune artifact: a per-cell scan over engaged
        // cells in the midpoint disk only sees the thin sliver of fresh
        // material between consecutive overlapping samples, and its bearing
        // extent is much smaller than the steady-state engagement arc the
        // chipload formula expects. The radial measurement (perp extent of
        // fresh cells) is more robust because the bite zone has nontrivial
        // perp extent even when the sliver is thin.
        let arc_engagement_radians = if capture_arc_engagement {
            let arc = if radial_engagement > 0.0 {
                let one_minus_two_w_over_d = 1.0 - 2.0 * radial_engagement;
                one_minus_two_w_over_d.clamp(-1.0, 1.0).acos()
            } else {
                0.0
            };
            Some(arc.clamp(0.0, std::f64::consts::TAU))
        } else {
            None
        };
        (
            engaged_depth_mm,
            radial_engagement,
            arc_engagement_radians,
            (self.pre_volume - self.post_volume).max(0.0),
        )
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
/// Stamp a tool along a linear segment AND compute metrics in a single pass.
///
/// Fuses the work of `stamp_segment_on_grid`, `estimate_disk_cut_metrics`, and
/// two calls to `window_material_volume_for_segment` into one row/col loop.
///
/// `radial_engagement` is the conventional CAM "radial width of cut over tool
/// diameter" — measured as the perpendicular extent of cells that contained
/// fresh material above the cutter surface BEFORE the stamp. This is
/// independent of sample density: dense overlapping samples in already-cleared
/// territory don't double-count, but a leading-edge bite of stepover σ
/// reads σ/(2R) regardless of how finely we sample the toolpath.
///
/// `arc_engagement_radians` uses the same pre-stamp-fresh-material gate
/// (binned by bearing relative to motion, restricted to the leading half).
/// The chipload formula consumes this value, so the same density-independence
/// matters: dense samples on adaptive cuts must not collapse arc engagement
/// to a thin sliver.
///
/// Returns `(axial_doc_mm, radial_engagement, arc_engagement_radians, volume_removed_mm3)`,
/// where `axial_doc_mm` is the engaged span of this stamp ([`EngagedSpan`],
/// G-VDEPTH).
///
/// # The S2 air-skip
///
/// `mip`, when supplied, enables the tile early-out of `PERF_REVIEW.md` S2 at
/// two granularities. Both are **exact** — they produce bit-identical grids,
/// bit-identical `conservative_top`, and a bit-identical return tuple — and
/// the exactness argument is written out at [`cell_can_remove`].
///
/// * **Whole stamp.** If the mip's bound over the swept bounding box is at or
///   below the lowest tip position, every cell is inert and the function
///   returns without touching the grid. `pre_volume` and `post_volume` would
///   have accumulated *identical addend sequences in identical order*, so
///   their difference is exactly `0.0`; `perp_max > perp_min` is false so
///   radial is `0.0`; the engaged span stays empty, so the depth is `0.0`.
/// * **Per cell.** A cell whose own `conservative_top` is at or below the tip
///   floor still has to contribute `pre_len·cell_area` to **both** volume
///   accumulators, because `post_len == pre_len` bit-for-bit on an inert cell
///   and the two sums are taken *separately* and differenced at the end.
///   Dropping the pair — the literal "skip the tile" of the review's text —
///   would reassociate the volume sum and move `removed_volume_est_mm3` in its
///   last bits. Keeping the pair costs one ray walk and buys the LUT probe,
///   `ray_material_length_above`, the blend, the second ray walk, the
///   `cell_upper_bound_surface` sqrt, the `conservative_top` read-modify-write
///   and the whole engagement block.
pub(super) fn stamp_segment_with_metrics(
    band: &mut GridBand<'_>,
    lut: &RadialProfileLUT,
    radius: f64,
    start: (f64, f64, f64),
    end: (f64, f64, f64),
    mid_u: f64,
    mid_v: f64,
    from_high: bool,
    mip: Option<&TileMaxTop>,
) -> StampPartial {
    let (su, sv, sd) = start;
    let (eu, ev, ed) = end;
    let seg_du = eu - su;
    let seg_dv = ev - sv;
    let seg_dd = ed - sd;
    let seg_len_sq = seg_du * seg_du + seg_dv * seg_dv;
    let degenerate = seg_len_sq < 1e-20;

    // S2: the skip reasons about `tip + h(d)` from below, so it needs
    // `h >= 0`, and it reproduces the kernel's own `None`-means-no-
    // contribution branch, so it needs the profile to be total. Both are read
    // off the table that will actually be queried. `from_high` because
    // `conservative_top` is a high-side channel only.
    let air_skip = mip.is_some() && from_high && lut.profile_is_nonneg_total();

    let mut out = StampPartial::empty();
    out.degenerate = degenerate;
    if degenerate {
        out.descent = (sd - ed).abs();
    }
    if band.rows == 0 || band.cols == 0 {
        return out;
    }

    let cs = band.cell_size;
    let cell_area = cs * cs;
    // §6.F gap 3: extend scan by cs·√2 to capture annular cells.
    let scan_radius = radius + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;

    // Degenerate segment (pure-vertical, e.g. drill plunge): planar offset is
    // zero, so the metric formulas below would divide by zero. Stamp at the
    // segment's bottom and compute volume by measuring the ray-by-ray drop
    // in material height. axial_doc is the Z descent; radial_engagement is
    // 1.0 when material is actually being removed (drill bites full-flute).
    if degenerate {
        let d = sd.min(ed);
        let r_sq = lut.radius_sq();

        let col_min = ((su - scan_radius - band.origin_u) / cs).floor() as isize;
        let col_max = ((su + scan_radius - band.origin_u) / cs).ceil() as isize;
        let row_min = ((sv - scan_radius - band.origin_v) / cs).floor() as isize;
        let row_max = ((sv + scan_radius - band.origin_v) / cs).ceil() as isize;
        // GLOBAL bounding box first — the mip is asked about the whole stamp,
        // not about this band's share of it. See the note at the swept
        // branch's own query: a band-local whole-stamp skip is not exact.
        //
        // Clamped through `clamped_cell_bbox` rather than `.max(0)`: the latter
        // folds a stamp entirely LEFT of (or BELOW) the grid onto row/column 0
        // and then walks it, rejecting every cell on coverage. The mip sees the
        // same tiles either way — `max_over` clamps its own arguments — so this
        // is a work change, not a result change.
        let Some((col_lo_g, col_hi_g, row_lo_g, row_hi_g)) = clamped_cell_bbox(
            col_min,
            col_max,
            row_min,
            row_max,
            band.cols,
            band.grid_rows,
        ) else {
            return out;
        };
        if let Some(m) = mip
            && air_skip
            && !cell_can_remove(m.max_over(row_lo_g, row_hi_g, col_lo_g, col_hi_g), d)
        {
            out.stamp_skipped = true;
            return out;
        }

        let col_lo = col_lo_g;
        let col_hi = col_hi_g.min(band.cols - 1);
        let row_lo = row_lo_g.max(band.row_offset);
        let row_hi = row_hi_g.min(band.last_row());
        if row_lo > row_hi || col_lo > col_hi {
            return out;
        }
        out.bbox_cells =
            u32::try_from((row_hi + 1 - row_lo) * (col_hi + 1 - col_lo)).unwrap_or(u32::MAX);
        out.stamp_skipped = false;

        let scan = CellScan {
            lut,
            cell_size: cs,
            from_high,
            air_skip,
            reject_depth: d,
            ub_depth: d,
            col_lo,
            col_hi,
            row_lo,
            row_hi,
        };
        let ring = BladeRing::of(lut);
        for_each_covered_cell(
            band,
            &scan,
            |cell_u, cell_v| {
                let du = cell_u - su;
                let dv = cell_v - sv;
                let (mask, dist_sq) = point_coverage(du, dv, r_sq, cs, ring);
                (mask, 0.0, dist_sq)
            },
            |band, visit| {
                let (idx, mask, h) = match visit {
                    CellVisit::Inert { .. } => {
                        out.cells_skipped += 1;
                        return;
                    }
                    CellVisit::Covered { idx, mask, h, .. } => (idx, mask, h),
                };
                let tally = band.has_added_material;
                let surface = if from_high { d + h } else { d - h } as f32;
                let (mut ray, cell) = band.cut_parts(idx);
                // The removed volume is the cell's own length difference
                // (G-SIMSCAN F4: a partial cut from the replay base is not
                // `coverage * above`).
                let total_before = ray_material_length(ray.segments()) as f64;
                cut_cell(
                    &mut ray,
                    surface,
                    mask,
                    from_high,
                    cell,
                    tally.then_some((&mut out.removed_by_slot, cell_area)),
                );
                let total_after = ray_material_length(ray.segments()) as f64;
                out.removed_volume += (total_before - total_after) * cell_area;
            },
        );

        return out;
    }

    // Bounding box of segment sweep + tool radius (superset of all footprints).
    let u_min = su.min(eu) - scan_radius;
    let u_max = su.max(eu) + scan_radius;
    let v_min = sv.min(ev) - scan_radius;
    let v_max = sv.max(ev) + scan_radius;

    // S2 — see the function docs. `tip_lo` is the lowest tip position any cell
    // in this loop can see, computed in the kernel's own arithmetic.
    let tip_lo = segment_tip_low(sd, seg_dd);

    // The mip is queried over the stamp's GLOBAL bounding box, deliberately,
    // even though this band will only walk its own slice of it.
    //
    // A band-local whole-stamp skip is **not exact**, and the exactness sentry
    // caught it the first time this kernel was banded. `pre_volume` and
    // `post_volume` are separate running sums differenced at the end; a band
    // that skips its share drops the same addend from both, and
    // `(a + X) − (b + X) != a − b`. The whole-stamp skip is only exact when
    // EVERY band takes it, because then both sums stay at `0.0` and their
    // difference is exactly zero. Asking about the global box makes every band
    // reach the same verdict, so it is all of them or none.
    //
    // Clamped through `clamped_cell_bbox` — see the degenerate branch's own
    // note. `max_over` clamps its arguments to the grid anyway, so the tile set
    // it reads is unchanged; what changes is that a stamp entirely off the grid
    // now returns instead of folding onto row/column 0 and walking it.
    let Some((col_lo_g, col_hi_g, row_lo_g, row_hi_g)) = clamped_cell_bbox(
        ((u_min - band.origin_u) / cs).floor() as isize,
        ((u_max - band.origin_u) / cs).ceil() as isize,
        ((v_min - band.origin_v) / cs).floor() as isize,
        ((v_max - band.origin_v) / cs).ceil() as isize,
        band.cols,
        band.grid_rows,
    ) else {
        return out;
    };
    if let Some(m) = mip
        && air_skip
        && !cell_can_remove(m.max_over(row_lo_g, row_hi_g, col_lo_g, col_hi_g), tip_lo)
    {
        out.stamp_skipped = true;
        return out;
    }

    let col_lo = col_lo_g;
    let col_hi = col_hi_g.min(band.cols - 1);
    let row_lo = row_lo_g.max(band.row_offset);
    let row_hi = row_hi_g.min(band.last_row());
    if row_lo > row_hi || col_lo > col_hi {
        return out;
    }
    out.bbox_cells =
        u32::try_from((row_hi + 1 - row_lo) * (col_hi + 1 - col_lo)).unwrap_or(u32::MAX);
    out.stamp_skipped = false;

    // Per-stamp setup, deliberately placed AFTER every early return.
    // `CoverageFastPath::new` costs a handful of `sqrt`s and up to four bounded
    // ULP walks; under S3 this function runs once per BAND rather than once per
    // stamp, and hoisting it above the band-range test cost ~20 % on the
    // fine-cell lateral arm and ~40 % end-to-end before it was moved.
    let inv_seg_len_sq = 1.0 / seg_len_sq;
    let radius_sq = lut.radius_sq();
    // S7: the coverage fast-path radii are constant across the whole stamp.
    let fast = CoverageFastPath::new(radius_sq, cs);

    // Metrics accumulators.
    let mut pre_volume = 0.0f64;
    let mut post_volume = 0.0f64;
    // Perpendicular-to-bearing extent of cells that contained fresh material
    // above the cutter surface before the stamp. Used to derive the
    // conventional "radial width of cut / diameter" engagement metric in a
    // way that is independent of sample density.
    let mut perp_min = f64::INFINITY;
    let mut perp_max = f64::NEG_INFINITY;
    let seg_len = seg_len_sq.sqrt();
    let inv_seg_len = if seg_len > 1e-9 { 1.0 / seg_len } else { 0.0 };
    // Both measurement floors this loop applies — the fixed material floor
    // `FRESH_MATERIAL_THRESHOLD_MM` and the lateral-resolution gate
    // `PERP_COVERAGE_GATE` — are module-level constants; see their docs.

    // A/M10 — see `stamp_segment_on_grid`. This is the kernel the simulator
    // actually runs, so it is the one that decides whether `prior_stocks`
    // carries a sliver-safe bound at all. The driver applies it after the
    // closure returns; the engagement block below reads only locals, so the
    // two commute and the grid is unchanged (STK-01, and
    // `the_six_cell_loops_write_the_bits_they_wrote_before_the_driver` is what
    // proves it).
    let scan = CellScan {
        lut,
        cell_size: cs,
        from_high,
        air_skip,
        reject_depth: tip_lo,
        ub_depth: sd.max(ed),
        col_lo,
        col_hi,
        row_lo,
        row_hi,
    };
    let ring = BladeRing::of(lut);
    let deep_end = deeper_at_end(seg_dd, from_high);
    let rule = SegmentSurface::new(lut, (su, sv, sd), (seg_du, seg_dv, seg_dd), from_high);
    for_each_covered_cell(
        band,
        &scan,
        |cell_u, cell_v| {
            swept_coverage(
                cell_u,
                cell_v,
                su,
                sv,
                seg_du,
                seg_dv,
                inv_seg_len_sq,
                radius_sq,
                cs,
                fast,
                ring,
                deep_end,
            )
        },
        |band, visit| {
            let (idx, cell_u, cell_v, coverage, mask, t_center, h) = match visit {
                // S2 per-cell early-out. The two volume accumulators still
                // take their (identical) addends — see the function docs for
                // why dropping them would move `removed_volume_est_mm3`.
                CellVisit::Inert { idx } => {
                    let inert = ray_material_length(band.rays.get(idx)) as f64 * cell_area;
                    pre_volume += inert;
                    post_volume += inert;
                    out.cells_skipped += 1;
                    return;
                }
                CellVisit::Covered {
                    idx,
                    cell_u,
                    cell_v,
                    coverage,
                    mask,
                    t_center,
                    h,
                } => (idx, cell_u, cell_v, coverage, mask, t_center, h),
            };

            let ray = band.rays.get(idx);

            // 1. Pre-stamp material totals (read before mutation). pre_len
            //    is total material height; pre_fresh is material above the
            //    cutter surface at this cell — i.e. material this stamp
            //    will (or already would have) removed. pre_fresh drives
            //    the radial engagement metric: independent of sample density
            //    because dense overlapping samples in already-cleared
            //    territory see pre_fresh ≈ 0.
            let pre_len = ray_material_length(ray) as f64;
            pre_volume += pre_len * cell_area;
            let cell_tool_surface = rule.at(lut, cell_u, cell_v, t_center, h);
            let above = ray_material_length_above(ray, cell_tool_surface as f32) as f64;
            let pre_fresh = if from_high { above } else { pre_len - above };

            // 2. Apply the stamp under coverage-weighted blend. f=1 (fully
            //    covered) is identical to the prior subtract-above call;
            //    f<1 leaves (1-f) of the above-surface slice intact. S1: on a
            //    stock with added material, sum the removal per slot first.
            let tally = band.has_added_material;
            let (mut ray, cell) = band.cut_parts(idx);
            cut_cell(
                &mut ray,
                cell_tool_surface as f32,
                mask,
                from_high,
                cell,
                tally.then_some((&mut out.removed_by_slot, cell_area)),
            );
            let ray = band.rays.get(idx);
            // 3. Post-stamp material height. The pre/post diff naturally
            //    scales with coverage — no separate volume correction needed
            //    (unlike the degenerate branch, §6.F gap 1).
            let post_len = ray_material_length(ray) as f64;
            post_volume += post_len * cell_area;

            // 4. Engagement metrics. The midpoint disk defines the
            //    reference footprint for both arc binning and the
            //    width-of-cut measurement. radial_engagement and
            //    arc_engagement_radians both gate on pre-stamp fresh
            //    material above the cutter surface (independent of
            //    sample density). The engaged span (axial DOC, G-VDEPTH)
            //    gates on actual removal: a cell counts when this stamp
            //    cuts it, and it gives its cutter surface and its material
            //    top before the stamp (`EngagedSpan`).
            let dm_u = cell_u - mid_u;
            let dm_v = cell_v - mid_v;
            let mid_dist_sq = dm_u * dm_u + dm_v * dm_v;
            if mid_dist_sq <= radius_sq && lut.height_at_dist_sq(mid_dist_sq).is_some() {
                if pre_fresh > FRESH_MATERIAL_THRESHOLD_MM && coverage >= PERP_COVERAGE_GATE {
                    let perp = (-seg_dv * dm_u + seg_du * dm_v) * inv_seg_len;
                    if perp < perp_min {
                        perp_min = perp;
                    }
                    if perp > perp_max {
                        perp_max = perp;
                    }
                }
                let removed_here = (pre_len - post_len).max(0.0);
                if removed_here > 1e-6 {
                    out.record_engaged_cell(EngagedSpan::of_cell(
                        cell_tool_surface,
                        EngagedSpan::material_of(coverage, pre_fresh, removed_here),
                        from_high,
                    ));
                }
            }
        },
    );

    out.pre_volume = pre_volume;
    out.post_volume = post_volume;
    out.perp_min = perp_min;
    out.perp_max = perp_max;
    out
}
/// Bundled parameters for `sample_segment_runtime`.
pub(super) struct SegmentSampleParams<'a> {
    pub(super) move_index: usize,
    pub(super) toolpath_id: ToolpathId,
    pub(super) sample_step_mm: f64,
    pub(super) feed_rate_mm_min: f64,
    pub(super) is_cutting: bool,
    pub(super) cut_kinematics: CutKinematics,
    pub(super) spindle_rpm: u32,
    pub(super) flute_count: u32,
    pub(super) semantic_item_id: Option<u64>,
    pub(super) span_path: &'a [SpanId],
    /// P3: move sits in a transit-style span. See `CuttingCaptureParams`.
    pub(super) in_transit_span: bool,
    /// R-11: the generator's own `MoveIntent` for this move, carried onto
    /// every emitted sample. See `SimulationCutSample::source_intent`.
    pub(super) source_intent: Option<crate::toolpath::MoveIntent>,
}

pub(super) fn sample_segment_runtime(
    start: P3,
    end: P3,
    params: &SegmentSampleParams<'_>,
    cumulative_time_s: &mut f64,
    next_sample_index: &mut usize,
    samples: &mut Vec<SimulationCutSample>,
) {
    let segment_length = (end - start).norm();
    if segment_length <= 1e-9 {
        return;
    }

    let subsegments = ((segment_length / params.sample_step_mm.max(1e-3)).ceil() as usize).max(1);
    for subsegment in 0..subsegments {
        let t0 = subsegment as f64 / subsegments as f64;
        let t1 = (subsegment + 1) as f64 / subsegments as f64;
        let seg_start = lerp_point(start, end, t0);
        let seg_end = lerp_point(start, end, t1);
        let midpoint = lerp_point(seg_start, seg_end, 0.5);
        let segment_len = (seg_end - seg_start).norm();
        if segment_len <= 1e-9 {
            continue;
        }
        let segment_time_s = (segment_len / params.feed_rate_mm_min.max(1.0)) * 60.0;
        *cumulative_time_s += segment_time_s;
        samples.push(SimulationCutSample {
            toolpath_id: params.toolpath_id,
            move_index: params.move_index,
            sample_index: *next_sample_index,
            position: [midpoint.x, midpoint.y, midpoint.z],
            cumulative_time_s: *cumulative_time_s,
            segment_time_s,
            is_cutting: params.is_cutting,
            cut_kinematics: params.cut_kinematics,
            feed_rate_mm_min: params.feed_rate_mm_min,
            spindle_rpm: params.spindle_rpm,
            flute_count: params.flute_count,
            axial_doc_mm: 0.0,
            axial_engagement_mm: 0.0,
            axial_layer_mm: 0.0,
            plunge_descent_mm: 0.0,
            arc_engagement_radians: None,
            chipload_mm_per_tooth: 0.0,
            effective_chip_thickness_mm: None,
            engagement: crate::stock::simulation_cut::Engagement::with_radial_woc(0.0),
            removed_volume_est_mm3: 0.0,
            mrr_mm3_s: 0.0,
            semantic_item_id: params.semantic_item_id,
            span_path: params.span_path.to_vec(),
            in_transit_span: params.in_transit_span,
            source_intent: params.source_intent,
            material_slot: crate::stock::material_slot::MaterialSlot::STOCK,
            cuts_several_materials: false,
        });
        *next_sample_index += 1;
    }
}

pub(super) fn chipload_mm_per_tooth(
    feed_rate_mm_min: f64,
    spindle_rpm: u32,
    flute_count: u32,
) -> f64 {
    if spindle_rpm == 0 || flute_count == 0 {
        0.0
    } else {
        feed_rate_mm_min / spindle_rpm as f64 / flute_count as f64
    }
}

pub(super) fn lerp_point(start: P3, end: P3, t: f64) -> P3 {
    start + (end - start) * t
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub(super) fn build_move_semantic_lookup(
    move_count: usize,
    trace: Option<&ToolpathSemanticTrace>,
) -> Vec<Option<u64>> {
    let Some(trace) = trace else {
        return vec![None; move_count];
    };

    let mut item_index_by_id = std::collections::HashMap::with_capacity(trace.items.len());
    for (item_index, item) in trace.items.iter().enumerate() {
        item_index_by_id.insert(item.id, item_index);
    }

    let mut depths = vec![0usize; trace.items.len()];
    for (item_index, item) in trace.items.iter().enumerate() {
        let mut depth = 0usize;
        let mut parent = item.parent_id;
        while let Some(parent_id) = parent {
            depth += 1;
            parent = item_index_by_id
                .get(&parent_id)
                .and_then(|parent_index| trace.items.get(*parent_index))
                .and_then(|parent_item| parent_item.parent_id);
        }
        depths[item_index] = depth;
    }

    let mut lookup = vec![None; move_count];
    let mut best_depth = vec![0usize; move_count];
    let mut best_span = vec![usize::MAX; move_count];

    for (item_index, item) in trace.items.iter().enumerate() {
        let (Some(move_start), Some(move_end)) = (item.move_start, item.move_end) else {
            continue;
        };
        if move_count == 0 || move_start >= move_count {
            continue;
        }
        let last = move_end.min(move_count.saturating_sub(1));
        let span = last.saturating_sub(move_start);
        for move_index in move_start..=last {
            let replace = lookup[move_index].is_none()
                || depths[item_index] > best_depth[move_index]
                || (depths[item_index] == best_depth[move_index] && span < best_span[move_index]);
            if replace {
                lookup[move_index] = Some(item.id);
                best_depth[move_index] = depths[item_index];
                best_span[move_index] = span;
            }
        }
    }

    lookup
}

// ── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::super::tile_mip::SkipStats;
    use super::*;
    use crate::geo::BoundingBox3;
    use crate::tool::{BallEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill, VBitEndmill};

    // ── S2: the air-skip must change nothing at all ─────────────────────

    type StampOut = (f64, f64, Option<f64>, f64);

    /// Replay a scripted stamp sequence, with the S2 mip either supplied or
    /// withheld, and hand back everything the kernel could possibly have
    /// touched: the rays, the sliver-safe channel, and every returned tuple.
    fn replay(
        cutter: &dyn MillingCutter,
        cell_size: f64,
        from_high: bool,
        air_skip: bool,
    ) -> (DexelGrid, Vec<StampOut>, Option<SkipStats>) {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(30.0, 20.0, 8.0),
        };
        let mut grid = DexelGrid::z_grid_from_bounds(&bbox, cell_size);
        let lut = RadialProfileLUT::from_cutter(cutter, crate::stock::radial_profile::LUT_SAMPLES);
        let radius = cutter.radius();
        let mut mip = if air_skip {
            Some(TileMaxTop::build(&grid))
        } else {
            None
        };
        let mut out = Vec::new();
        let stamp = |grid: &mut DexelGrid,
                     out: &mut Vec<StampOut>,
                     mip: &mut Option<TileMaxTop>,
                     s: (f64, f64, f64),
                     e: (f64, f64, f64)| {
            if let Some(m) = mip.as_mut() {
                m.refresh_if_due(grid);
            }
            let mut reduced = StampPartial::empty();
            let view = mip.as_ref();
            let Some((row_lo, row_hi)) =
                crate::dexel_stock::band::stamp_row_span(grid, radius, s, e)
            else {
                out.push(reduced.finish(cutter, true));
                return;
            };
            for mut band in grid.serial_bands(row_lo, row_hi) {
                reduced.merge(&stamp_segment_with_metrics(
                    &mut band,
                    &lut,
                    radius,
                    s,
                    e,
                    (s.0 + e.0) * 0.5,
                    (s.1 + e.1) * 0.5,
                    from_high,
                    view,
                ));
            }
            if let Some(m) = mip.as_mut() {
                m.absorb(&reduced);
            }
            out.push(reduced.finish(cutter, true));
        };

        // Three depth ladders. The third REPEATS the second, which is the
        // case the non-strict comparisons in `cell_can_remove` exist for:
        // re-passing ground already cut to exactly this tip height, where
        // `conservative_top == tip` holds bit-for-bit on a flat end mill.
        for depth in [6.0_f64, 4.0, 4.0] {
            for line in 0..7 {
                let y = 3.0 + 2.0 * line as f64;
                // Overlapping sub-steps along the line: consecutive stamps
                // share most of their footprint, which is where the per-cell
                // early-out lives.
                for step in 0..12 {
                    let x0 = 3.0 + 2.0 * step as f64;
                    stamp(
                        &mut grid,
                        &mut out,
                        &mut mip,
                        (x0, y, depth),
                        (x0 + 2.0, y, depth),
                    );
                }
            }
            // A ramp — the tip varies along the segment, so `segment_tip_low`
            // rather than the endpoint decides.
            stamp(
                &mut grid,
                &mut out,
                &mut mip,
                (5.0, 15.0, depth + 1.5),
                (20.0, 15.0, depth),
            );
            // A pure plunge — the degenerate branch, whose accumulator is a
            // single running sum rather than a pre/post pair.
            stamp(
                &mut grid,
                &mut out,
                &mut mip,
                (25.0, 10.0, depth + 1.5),
                (25.0, 10.0, depth),
            );
            // GENUINE AIR: a pass at and above the untouched stock top, over
            // ground the ladders have already cut well below it. This is the
            // regime the whole-stamp early-out exists for, and without it the
            // sweep only exercises the per-cell one.
            for line in 0..4 {
                let y = 4.0 + 4.0 * line as f64;
                stamp(&mut grid, &mut out, &mut mip, (4.0, y, 8.5), (26.0, y, 8.5));
            }
            // …and a plunge through air, for the degenerate branch's own
            // whole-stamp return.
            stamp(
                &mut grid,
                &mut out,
                &mut mip,
                (15.0, 9.0, 9.5),
                (15.0, 9.0, 8.5),
            );
        }
        let stats = mip.map(|m| m.stats());
        (grid, out, stats)
    }

    // ── STK-01: the cell-driver extraction net ──────────────────────────

    /// One number that changes if any bit of the grid changes.
    ///
    /// Hashes the ray count, every segment's `enter`/`exit` bit pattern and
    /// every `conservative_top` bit. Nothing is rounded and nothing is
    /// tolerated.
    fn grid_bit_hash(grid: &DexelGrid) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        grid.cell_count().hash(&mut h);
        for ray in grid.rays() {
            ray.len().hash(&mut h);
            for seg in ray.iter() {
                seg.enter.to_bits().hash(&mut h);
                seg.exit.to_bits().hash(&mut h);
            }
        }
        for top in &grid.conservative_top {
            top.to_bits().hash(&mut h);
        }
        h.finish()
    }

    /// The stamp script every route replays, as `(start, end)` pairs in the
    /// grid's own `(u, v, depth)` axes.
    ///
    /// It covers both halves of every kernel: swept segments (non-zero planar
    /// length), pure plunges (the degenerate branch), a ramp whose tip varies
    /// along the segment, overlapping passes over ground already cut, and a
    /// pass through genuine air above the stock top.
    type ScriptStep = ((f64, f64, f64), (f64, f64, f64));

    fn cell_driver_script() -> Vec<ScriptStep> {
        let mut script = Vec::new();
        // A plunge into VIRGIN stock, before any ladder. On a flat end mill
        // every later plunge lands on ground the ladder already cut to the
        // same depth, so without this the point kernel removes nothing on
        // that shape and its arithmetic is unpinned.
        script.push(((27.0, 17.0, 8.0), (27.0, 17.0, 5.0)));
        for depth in [6.0_f64, 4.0, 4.0] {
            for line in 0..5 {
                let y = 3.0 + 3.0 * line as f64;
                for step in 0..8 {
                    let x0 = 3.0 + 3.0 * step as f64;
                    script.push(((x0, y, depth), (x0 + 3.0, y, depth)));
                }
            }
            // A ramp: `segment_tip_low` rather than an endpoint decides.
            script.push(((5.0, 15.0, depth + 1.5), (20.0, 15.0, depth)));
            // A pure plunge: the degenerate branch.
            script.push(((25.0, 10.0, depth + 1.5), (25.0, 10.0, depth)));
            // Genuine air above the stock top: the whole-stamp early-out.
            script.push(((4.0, 8.0, 8.5), (26.0, 8.0, 8.5)));
            // A plunge through air: the degenerate branch's own early-out.
            script.push(((15.0, 9.0, 9.5), (15.0, 9.0, 8.5)));
        }
        script
    }

    fn cell_driver_grid() -> DexelGrid {
        DexelGrid::z_grid_from_bounds(
            &BoundingBox3 {
                min: P3::new(0.0, 0.0, 0.0),
                max: P3::new(30.0, 20.0, 8.0),
            },
            0.25,
        )
    }

    /// Replay the script through `stamp_segment_on_grid` — the whole-grid
    /// kernel, and through its delegation the point kernel too.
    fn replay_on_grid(cutter: &dyn MillingCutter, air_skip: bool) -> u64 {
        grid_bit_hash(&replay_grid(cutter, air_skip))
    }

    /// The grid that `replay_on_grid` hashes.
    fn replay_grid(cutter: &dyn MillingCutter, air_skip: bool) -> DexelGrid {
        let mut grid = cell_driver_grid();
        let lut = RadialProfileLUT::from_cutter(cutter, crate::stock::radial_profile::LUT_SAMPLES);
        let radius = cutter.radius();
        let mut mip = if air_skip {
            Some(TileMaxTop::build(&grid))
        } else {
            None
        };
        for (s, e) in cell_driver_script() {
            stamp_segment_on_grid(&mut grid, &lut, radius, s, e, true, mip.as_mut());
        }
        grid
    }

    /// Replay the script through `stamp_segment_on_band` — the playback
    /// kernel, both its degenerate and its swept loop.
    fn replay_on_band(cutter: &dyn MillingCutter, air_skip: bool) -> u64 {
        let mut grid = cell_driver_grid();
        let lut = RadialProfileLUT::from_cutter(cutter, crate::stock::radial_profile::LUT_SAMPLES);
        let radius = cutter.radius();
        let mut mip = if air_skip {
            Some(TileMaxTop::build(&grid))
        } else {
            None
        };
        let fast = CoverageFastPath::new(lut.radius_sq(), grid.cell_size);
        for (s, e) in cell_driver_script() {
            if let Some(m) = mip.as_mut() {
                m.refresh_if_due(&grid);
            }
            let Some((row_lo, row_hi)) =
                crate::dexel_stock::band::stamp_row_span(&grid, radius, s, e)
            else {
                continue;
            };
            let mut reduced = PlaybackPartial::empty();
            let view = mip.as_ref();
            for mut band in grid.serial_bands(row_lo, row_hi) {
                reduced.merge(&stamp_segment_on_band(
                    &mut band,
                    &lut,
                    radius,
                    s,
                    e,
                    true,
                    view,
                    fast,
                    SurfaceSkip::On,
                ));
            }
            if let Some(m) = mip.as_mut() {
                m.absorb_playback(&reduced);
            }
        }
        grid_bit_hash(&grid)
    }

    /// Replay the script through `stamp_segment_with_metrics` — the metric
    /// kernel, both its degenerate and its swept loop. The four published
    /// numbers are folded into the hash beside the grid.
    fn replay_with_metrics(cutter: &dyn MillingCutter, air_skip: bool) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut grid = cell_driver_grid();
        let lut = RadialProfileLUT::from_cutter(cutter, crate::stock::radial_profile::LUT_SAMPLES);
        let radius = cutter.radius();
        let mut mip = if air_skip {
            Some(TileMaxTop::build(&grid))
        } else {
            None
        };
        let mut metrics = std::collections::hash_map::DefaultHasher::new();
        for (s, e) in cell_driver_script() {
            if let Some(m) = mip.as_mut() {
                m.refresh_if_due(&grid);
            }
            let mut reduced = StampPartial::empty();
            let view = mip.as_ref();
            if let Some((row_lo, row_hi)) =
                crate::dexel_stock::band::stamp_row_span(&grid, radius, s, e)
            {
                for mut band in grid.serial_bands(row_lo, row_hi) {
                    reduced.merge(&stamp_segment_with_metrics(
                        &mut band,
                        &lut,
                        radius,
                        s,
                        e,
                        (s.0 + e.0) * 0.5,
                        (s.1 + e.1) * 0.5,
                        true,
                        view,
                    ));
                }
            }
            if let Some(m) = mip.as_mut() {
                m.absorb(&reduced);
            }
            let out = reduced.finish(cutter, true);
            out.0.to_bits().hash(&mut metrics);
            out.1.to_bits().hash(&mut metrics);
            out.2.map(f64::to_bits).hash(&mut metrics);
            out.3.to_bits().hash(&mut metrics);
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        grid_bit_hash(&grid).hash(&mut h);
        metrics.finish().hash(&mut h);
        h.finish()
    }

    /// Every `(label, hash)` the pin below compares against.
    fn cell_driver_readings() -> Vec<(String, u64)> {
        let cutters: [(&str, Box<dyn MillingCutter>); 3] = [
            ("flat6", Box::new(FlatEndmill::new(6.0, 25.0))),
            ("ball6", Box::new(BallEndmill::new(6.0, 25.0))),
            (
                "vbit60",
                Box::new(VBitEndmill::new(6.0, 60.0, 0.0, 20.0).unwrap()),
            ),
        ];
        let mut out = Vec::new();
        for (name, cutter) in &cutters {
            for air_skip in [false, true] {
                let mip = if air_skip { "mip" } else { "nomip" };
                out.push((
                    format!("{name}/{mip}/on_grid"),
                    replay_on_grid(cutter.as_ref(), air_skip),
                ));
                out.push((
                    format!("{name}/{mip}/on_band"),
                    replay_on_band(cutter.as_ref(), air_skip),
                ));
                out.push((
                    format!("{name}/{mip}/with_metrics"),
                    replay_with_metrics(cutter.as_ref(), air_skip),
                ));
            }
        }
        out
    }

    /// **The STK-01 extraction net.** Every bit the six cell-scan loops write,
    /// on three cutter shapes, with the S2 mip off and on, pinned to the
    /// numbers the kernels produced BEFORE the driver was extracted.
    ///
    /// Read at commit `44646e6a`, the last commit before the extraction. The
    /// four kernels are `pub(super)`, so the reading has to live here rather
    /// than under `tests/`.
    ///
    /// This is not a tolerance check. The stamping kernel decides what
    /// `StockSource::FromRemainingStock` generation reads, so a last-bit
    /// difference in this grid changes emitted G-code downstream. If this test
    /// goes red after a refactor that claims to change nothing, the refactor
    /// changed something.
    ///
    /// Teeth: perturb any arithmetic inside any of the six loops and the row
    /// for that kernel goes red with both numbers printed.
    ///
    /// G-VDEPTH (2026-11-25) changed the `ball6` and `vbit60` `with_metrics`
    /// rows on purpose: the axial depth is now the engaged span
    /// (`EngagedSpan`), not the largest per-cell removal. The `flat6` rows
    /// and every grid row (`on_grid`, `on_band`) did not move: the change
    /// writes no grid bit, and a flat end mill gives the old depth here.
    ///
    /// G-SIMSCAN F4 (2026-12-08) changed the two `ball6` `with_metrics` rows:
    /// the removed volume of a vertical stamp is now the length difference of
    /// the ray (`cut_cell` cuts to a level), not `coverage * above`. Every
    /// grid row kept its bits.
    ///
    /// G-VBITCONE (2026-12-11) changed the six `vbit60` rows on purpose: the
    /// table reads the cone exactly. The four grid rows stay equal, the two
    /// `with_metrics` rows stay equal, and no `flat6` or `ball6` row moved.
    /// `the_exact_cone_cuts_no_deeper_than_the_old_table_vbitcone` holds the
    /// direction and the size of the move.
    #[test]
    fn the_six_cell_loops_write_the_bits_they_wrote_before_the_driver() {
        const PINNED: [(&str, u64); 18] = [
            ("flat6/nomip/on_grid", 192301201141602701),
            ("flat6/nomip/on_band", 192301201141602701),
            ("flat6/nomip/with_metrics", 13765166122266273719),
            ("flat6/mip/on_grid", 192301201141602701),
            ("flat6/mip/on_band", 192301201141602701),
            ("flat6/mip/with_metrics", 13765166122266273719),
            ("ball6/nomip/on_grid", 2877188092313091237),
            ("ball6/nomip/on_band", 2877188092313091237),
            ("ball6/nomip/with_metrics", 18022645682894865257),
            ("ball6/mip/on_grid", 2877188092313091237),
            ("ball6/mip/on_band", 2877188092313091237),
            ("ball6/mip/with_metrics", 18022645682894865257),
            ("vbit60/nomip/on_grid", 11577088503861643689),
            ("vbit60/nomip/on_band", 11577088503861643689),
            ("vbit60/nomip/with_metrics", 4711893419058981478),
            ("vbit60/mip/on_grid", 11577088503861643689),
            ("vbit60/mip/on_band", 11577088503861643689),
            ("vbit60/mip/with_metrics", 4711893419058981478),
        ];
        let readings = cell_driver_readings();
        assert_eq!(readings.len(), PINNED.len(), "reading count");
        let mut wrong = Vec::new();
        for (reading, pinned) in readings.iter().zip(PINNED.iter()) {
            assert_eq!(reading.0, pinned.0, "reading order");
            if reading.1 != pinned.1 {
                wrong.push(format!("(\"{}\", {}),", reading.0, reading.1));
            }
        }
        assert!(
            wrong.is_empty(),
            "the stamping kernels write different bits than the pin. \
             If the change was meant to be bit-neutral, it was not. \
             Current readings:\n{}",
            wrong.join("\n")
        );
    }

    /// A V-bit that hides its cone: the table samples it, as before G-VBITCONE.
    struct SampledVBit(VBitEndmill);

    impl MillingCutter for SampledVBit {
        fn profile_floor(&self) -> crate::tool::ProfileFloor {
            crate::tool::ProfileFloor::Off
        }
        fn diameter(&self) -> f64 {
            self.0.diameter()
        }
        fn length(&self) -> f64 {
            self.0.length()
        }
        fn chip_geometry(
            &self,
            axial_doc_mm: f64,
            arc_engagement_radians: f64,
            feed_per_tooth_mm: f64,
            flute_count: u32,
            mode: crate::tool::EngagementMode,
        ) -> Result<crate::tool::ChipGeometry, crate::tool::EngagementError> {
            self.0.chip_geometry(
                axial_doc_mm,
                arc_engagement_radians,
                feed_per_tooth_mm,
                flute_count,
                mode,
            )
        }
        fn height_at_radius(&self, r: f64) -> Option<f64> {
            self.0.height_at_radius(r)
        }
        fn radial_form(&self) -> crate::tool::RadialForm {
            crate::tool::RadialForm::Sampled
        }
        fn width_at_height(&self, h: f64) -> f64 {
            self.0.width_at_height(h)
        }
        fn geometry_hint(&self) -> crate::feeds::ToolGeometryHint {
            self.0.geometry_hint()
        }
        fn center_height(&self) -> f64 {
            self.0.center_height()
        }
        fn normal_length(&self) -> f64 {
            self.0.normal_length()
        }
        fn xy_normal_length(&self) -> f64 {
            self.0.xy_normal_length()
        }
        fn edge_drop(&self, cl: &mut crate::tool::CLPoint, p1: &P3, p2: &P3) {
            self.0.edge_drop(cl, p1, p2);
        }
    }

    /// **G-VBITCONE, the direction of the move.** The old table sampled the
    /// cone `c sqrt(q)` at uniform `q`. The cone is concave in `q`, so each
    /// chord reads under the cone, by at most `c R / (4 sqrt(LUT_SAMPLES))`
    /// (bin 0, at `q = q1 / 4`). So the exact cone leaves each segment end
    /// at or above the old value, and at most that bound above it.
    ///
    /// The script is the one of `the_six_cell_loops`, on `vbit60`.
    #[test]
    #[expect(
        clippy::print_stderr,
        reason = "test: prints the measured shift for the report"
    )]
    fn the_exact_cone_cuts_no_deeper_than_the_old_table_vbitcone() {
        let exact = VBitEndmill::new(6.0, 60.0, 0.0, 20.0).unwrap();
        let sampled = SampledVBit(VBitEndmill::new(6.0, 60.0, 0.0, 20.0).unwrap());
        let crate::tool::RadialForm::Cone { tan_half_angle, .. } = exact.radial_form() else {
            unreachable!("a V-bit is a cone")
        };
        let bound = exact.radius()
            / tan_half_angle
            / (4.0 * (crate::stock::radial_profile::LUT_SAMPLES as f64).sqrt());
        // f32 storage: a few ULP at the stock top (8 mm).
        let noise = 8.0 * f64::from(f32::EPSILON) * 8.0;
        for air_skip in [false, true] {
            let new = replay_grid(&exact, air_skip);
            let old = replay_grid(&sampled, air_skip);
            assert_eq!(new.cell_count(), old.cell_count(), "ray count");
            let (mut lo, mut hi, mut moved) = (f64::INFINITY, f64::NEG_INFINITY, 0_usize);
            for (i, (rn, ro)) in new.rays().zip(old.rays()).enumerate() {
                assert_eq!(rn.len(), ro.len(), "cell {i}: segment count");
                for (sn, so) in rn.iter().zip(ro.iter()) {
                    for d in [
                        f64::from(sn.enter) - f64::from(so.enter),
                        f64::from(sn.exit) - f64::from(so.exit),
                    ] {
                        lo = lo.min(d);
                        hi = hi.max(d);
                        if d > noise {
                            moved += 1;
                        }
                    }
                }
            }
            eprintln!(
                "vbitcone direction air_skip={air_skip}: shift in [{lo:e}, {hi:e}], \
                 {moved} ends moved, bound {bound:e}, noise {noise:e}"
            );
            assert!(lo >= -noise, "the exact cone cuts deeper by {lo:e}");
            assert!(hi <= bound + noise, "the shift {hi:e} is over {bound:e}");
            assert!(moved > 0, "no segment end moved: the check is empty");
        }
    }

    fn assert_grids_bit_identical(a: &DexelGrid, b: &DexelGrid, what: &str) {
        assert_eq!(a.cell_count(), b.cell_count(), "{what}: ray count");
        for (i, (ra, rb)) in a.rays().zip(b.rays()).enumerate() {
            assert_eq!(ra.len(), rb.len(), "{what}: cell {i} segment count");
            for (sa, sb) in ra.iter().zip(rb.iter()) {
                assert_eq!(
                    (sa.enter.to_bits(), sa.exit.to_bits()),
                    (sb.enter.to_bits(), sb.exit.to_bits()),
                    "{what}: cell {i} segment bits"
                );
            }
        }
        for (i, (ca, cb)) in a
            .conservative_top
            .iter()
            .zip(b.conservative_top.iter())
            .enumerate()
        {
            assert_eq!(
                ca.to_bits(),
                cb.to_bits(),
                "{what}: conservative_top bits at cell {i}"
            );
        }
    }

    /// **The S2 net.** The tile early-out claims to be an *exact* skip, not a
    /// tolerated approximation, so this compares the two runs at bit level on
    /// every channel the kernel writes — the rays, `conservative_top`, and all
    /// four returned metrics — with no tolerance anywhere.
    ///
    /// Two things this is deliberately built to catch, both of which the
    /// review's one-line prescription ("`tile_max_top <= depth_min` ⇒ skip the
    /// tile, exactly") would have got wrong:
    ///
    /// 1. **The volume accumulators.** `pre_volume` and `post_volume` are
    ///    summed *separately* over covered cells and differenced at the end.
    ///    An inert cell contributes the same addend to both, so dropping it
    ///    outright reassociates the sum and moves `removed_volume_est_mm3` in
    ///    its last bits. The per-cell early-out therefore keeps the pair.
    /// 2. **The tip floor.** `min(sd, ed)` is NOT the lowest tip the kernel
    ///    evaluates, because `fl(sd + fl(ed − sd))` need not be `ed`. See
    ///    [`segment_tip_low`].
    ///
    /// The `stats` assertions are the anti-vacuity half: a skip that never
    /// fires is exactly identical and worth nothing.
    #[test]
    fn the_air_skip_is_bit_exact_and_not_vacuous() {
        let cutters: Vec<(&str, Box<dyn MillingCutter>)> = vec![
            ("flat6", Box::new(FlatEndmill::new(6.0, 25.0))),
            ("ball6", Box::new(BallEndmill::new(6.0, 25.0))),
            (
                "vbit60",
                Box::new(VBitEndmill::new(6.0, 60.0, 0.0, 20.0).unwrap()),
            ),
            (
                "tapered_ball1",
                Box::new(TaperedBallEndmill::new(1.0, 7.0, 6.0, 25.0).unwrap()),
            ),
        ];
        let mut total_skipped_stamps = 0u64;
        let mut flat_skipped_cells = 0u64;
        let mut flat_bbox_cells = 0u64;

        for (name, cutter) in &cutters {
            for &cell_size in &[0.2_f64, 0.5] {
                for &from_high in &[true, false] {
                    let (g_off, out_off, _) = replay(cutter.as_ref(), cell_size, from_high, false);
                    let (g_on, out_on, stats) = replay(cutter.as_ref(), cell_size, from_high, true);
                    let what = format!("{name} cs={cell_size} from_high={from_high}");
                    assert_grids_bit_identical(&g_off, &g_on, &what);
                    assert_eq!(out_off.len(), out_on.len(), "{what}: stamp count");
                    for (i, (a, b)) in out_off.iter().zip(out_on.iter()).enumerate() {
                        assert_eq!(a.0.to_bits(), b.0.to_bits(), "{what}: stamp {i} axial");
                        assert_eq!(a.1.to_bits(), b.1.to_bits(), "{what}: stamp {i} radial");
                        assert_eq!(
                            a.2.map(f64::to_bits),
                            b.2.map(f64::to_bits),
                            "{what}: stamp {i} arc"
                        );
                        assert_eq!(a.3.to_bits(), b.3.to_bits(), "{what}: stamp {i} volume");
                    }
                    if let Some(stats) = stats
                        && from_high
                    {
                        total_skipped_stamps += stats.stamps_skipped;
                        if *name == "flat6" {
                            flat_skipped_cells += stats.cells_skipped;
                            flat_bbox_cells += stats.cells_in_bbox;
                        }
                    }
                }
            }
        }

        assert!(
            total_skipped_stamps > 0,
            "no whole-stamp early-out fired anywhere in the sweep — the test \
             proves nothing"
        );
        // The per-cell rate is asserted on the FLAT tool only, and that
        // restriction is a finding, not a convenience. `conservative_top` is
        // lowered to `tip + h(near_dist + cs·√2/2)`, so on a round-profile
        // cutter a re-pass over its own ground still reads a bound strictly
        // ABOVE the tip — correctly, because the rim cells of the old stamp
        // really do still hold material the new stamp will take. Overlap
        // therefore only becomes skippable when `h ≡ 0` across the cell; for
        // ball, v-bit and tapered tools the early-out fires on genuine air
        // and not on overlap. Measured across this sweep: ~15 % of in-bbox
        // cells overall, ~40 % on the flat arm alone.
        assert!(
            flat_skipped_cells * 4 > flat_bbox_cells,
            "the per-cell early-out took only {flat_skipped_cells} of \
             {flat_bbox_cells} in-bbox cells on the flat arm; the fixture has \
             stopped exercising the overlap regime S2 exists for"
        );
    }

    // ── Out-of-grid stamps (DELTA_sim_w3.md §6) ─────────────────────────

    /// Eight ways to miss a grid: four sides and four corners, as
    /// `(name, du, dv)` offsets in multiples of the stock extent.
    const OUT_OF_GRID_OFFSETS: [(&str, f64, f64); 8] = [
        ("left", -1.0, 0.0),
        ("right", 1.0, 0.0),
        ("below", 0.0, -1.0),
        ("above", 0.0, 1.0),
        ("left_below", -1.0, -1.0),
        ("left_above", -1.0, 1.0),
        ("right_below", 1.0, -1.0),
        ("right_above", 1.0, 1.0),
    ];

    /// A stamp whose footprint misses the grid entirely must be a clean skip:
    /// no panic in a **debug** build, no cell touched, and metrics identical to
    /// not having emitted the stamp at all.
    ///
    /// This is `DELTA_sim_w3.md` §6. The `bbox_cells` expression underflowed —
    /// "attempt to subtract with overflow" in debug, a wrap in release, so the
    /// two builds disagreed — whenever the clamps left `row_lo > row_hi`, and
    /// separately a negative `col_max` cast through `usize` clamped back to
    /// `cols - 1`, making a stamp to the LEFT of the grid walk every column.
    /// It is reachable from an ordinary project: profile lead-ins, edge drills
    /// and any op whose boundary extends past the blank all leave the stock.
    ///
    /// Both non-metric kernels are exercised, with the S2 mip on and off, and
    /// the four-corner cases are covered as well as the four sides — the
    /// underflow needs one axis outside and the wrapping cast needs the other,
    /// so a sides-only fixture proves less than it looks.
    #[test]
    fn stamps_entirely_outside_the_grid_are_a_clean_skip() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(24.0, 16.0, 8.0),
        };
        let cutter = FlatEndmill::new(6.0, 25.0);
        let lut = RadialProfileLUT::from_cutter(&cutter, crate::stock::radial_profile::LUT_SAMPLES);
        let radius = cutter.radius();
        let pristine = DexelGrid::z_grid_from_bounds(&bbox, 0.25);

        for &(name, du, dv) in &OUT_OF_GRID_OFFSETS {
            // Far enough out that even the scan-radius inflation cannot reach
            // back into the grid.
            let cu = 12.0 + du * 64.0;
            let cv = 8.0 + dv * 64.0;
            for &with_mip in &[false, true] {
                let mut grid = DexelGrid::z_grid_from_bounds(&bbox, 0.25);
                let mut mip = with_mip.then(|| TileMaxTop::build(&grid));
                stamp_point_on_grid(&mut grid, &lut, radius, cu, cv, 2.0, true, mip.as_mut());
                stamp_segment_on_grid(
                    &mut grid,
                    &lut,
                    radius,
                    (cu, cv, 2.0),
                    (cu + 9.0, cv + 3.0, 1.0),
                    true,
                    mip.as_mut(),
                );
                // …and from the low side, which takes the `ray_blend_below`
                // arm and has no `conservative_top` channel at all.
                stamp_segment_on_grid(
                    &mut grid,
                    &lut,
                    radius,
                    (cu, cv, 2.0),
                    (cu - 9.0, cv - 3.0, 1.0),
                    false,
                    None,
                );
                assert_grids_bit_identical(
                    &pristine,
                    &grid,
                    &format!("out-of-grid {name} mip={with_mip}"),
                );
            }
        }
    }

    /// The metric kernel's answer for an out-of-grid stamp must be the answer
    /// for "no stamp at all" — bit for bit, on all four published numbers.
    ///
    /// The band driver reduces `StampPartial::empty()` when no band is reached,
    /// so this is really a check that the empty partial *is* the identity the
    /// merge chain assumes. Compared against a run that simply does not call
    /// the kernel.
    #[test]
    fn out_of_grid_metrics_equal_not_stamping_at_all() {
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(24.0, 16.0, 8.0),
        };
        let cutter = FlatEndmill::new(6.0, 25.0);
        let lut = RadialProfileLUT::from_cutter(&cutter, crate::stock::radial_profile::LUT_SAMPLES);
        let radius = cutter.radius();

        for &(name, du, dv) in &OUT_OF_GRID_OFFSETS {
            let cu = 12.0 + du * 64.0;
            let cv = 8.0 + dv * 64.0;
            let mut grid = DexelGrid::z_grid_from_bounds(&bbox, 0.25);
            let pristine = grid.clone();
            let mip = TileMaxTop::build(&grid);
            let s = (cu, cv, 2.0);
            let e = (cu + 9.0, cv + 3.0, 1.0);
            // `stamp_row_span` only knows about rows, so it can reject the
            // four cases that leave the grid in V and must NOT reject the two
            // that only leave it in U — those are the kernel's own job.
            let span = crate::dexel_stock::band::stamp_row_span(&grid, radius, s, e);
            assert_eq!(
                span.is_none(),
                dv != 0.0,
                "{name}: row-span reject disagrees with the V offset"
            );
            let mut reduced = StampPartial::empty();
            // Drive every band anyway, so the kernel's own off-grid reject is
            // what is under test rather than the row-span helper's.
            let last_row = grid.rows - 1;
            for mut band in grid.serial_bands(0, last_row) {
                reduced.merge(&stamp_segment_with_metrics(
                    &mut band,
                    &lut,
                    radius,
                    s,
                    e,
                    (s.0 + e.0) * 0.5,
                    (s.1 + e.1) * 0.5,
                    true,
                    Some(&mip),
                ));
            }
            let got = reduced.finish(&cutter, true);
            let never = StampPartial::empty().finish(&cutter, true);
            assert_eq!(got.0.to_bits(), never.0.to_bits(), "{name}: axial");
            assert_eq!(got.1.to_bits(), never.1.to_bits(), "{name}: radial");
            assert_eq!(
                got.2.map(f64::to_bits),
                never.2.map(f64::to_bits),
                "{name}: arc"
            );
            assert_eq!(got.3.to_bits(), never.3.to_bits(), "{name}: volume");
            assert_eq!(reduced.bbox_cells, 0, "{name}: cells were visited");
            assert_grids_bit_identical(&pristine, &grid, &format!("metric out-of-grid {name}"));
        }
    }

    /// The §6 reproduction, end to end through the public simulator: a raster
    /// pass at `y ∈ [31, 35]` over a stock whose Y extent is `[0, 24]`. This is
    /// the shape that was found while building the S5 wave's fixture, and it is
    /// here so the regression is pinned at the level a project reaches, not
    /// only at the kernel.
    #[test]
    fn a_toolpath_that_leaves_the_stock_does_not_panic() {
        use crate::dexel_stock::{StockCutDirection, TriDexelStock};
        use crate::toolpath::Toolpath;

        let mut stock = TriDexelStock::from_stock(0.0, 0.0, 44.0, 24.0, 0.0, 10.0, 0.25);
        let cutter = FlatEndmill::new(6.0, 25.0);
        let lut = RadialProfileLUT::from_cutter(&cutter, crate::stock::radial_profile::LUT_SAMPLES);
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(4.0, 31.0, 10.0));
        for i in 0..3 {
            let y = 31.0 + 2.0 * i as f64;
            tp.feed_to(P3::new(4.0, y, -2.0), 500.0);
            tp.feed_to(P3::new(40.0, y, -2.0), 1200.0);
        }
        // …and one line that is genuinely inside, so the fixture is not just
        // "nothing happened".
        tp.feed_to(P3::new(4.0, 12.0, -2.0), 500.0);
        tp.feed_to(P3::new(40.0, 12.0, -2.0), 1200.0);
        tp.final_retract(10.0);

        let never_cancel = || false;
        let samples = stock
            .simulate_toolpath_with_lut_metrics_cancel(
                &tp,
                &lut,
                &cutter,
                cutter.radius(),
                StockCutDirection::FromTop,
                ToolpathId::from_raw(0),
                18_000,
                2,
                5000.0,
                0.25,
                None,
                &[],
                &[],
                true,
                &never_cancel,
            )
            .expect("never cancelled");
        assert!(
            samples.iter().any(|s| s.removed_volume_est_mm3 > 0.0),
            "the in-stock line removed nothing — the fixture proves nothing"
        );
        // The non-metric replay path (`stamp_segment_on_grid`) is where the
        // underflow actually lived; run it over the same toolpath.
        let mut playback = TriDexelStock::from_stock(0.0, 0.0, 44.0, 24.0, 0.0, 10.0, 0.25);
        playback
            .simulate_toolpath_with_lut_cancel(
                &tp,
                &lut,
                cutter.radius(),
                StockCutDirection::FromTop,
                &never_cancel,
            )
            .expect("never cancelled");
    }

    /// **The anti-vacuity half.** The three tests above are worth exactly as
    /// much as the proof that the code they pin was actually broken, and a
    /// fixture that never reaches the defect passes for free.
    ///
    /// So the pre-fix expressions are reproduced verbatim here as an oracle —
    /// the same technique `legacy_fast_path` uses for S7 — and this asserts
    /// that on the very offsets the fixtures use, the old form **both**
    ///
    /// * underflows `row_hi + 1 - row_lo` (checked, so this test does not
    ///   itself panic in debug), and
    /// * clamps a negative `col_max` back to `cols - 1`, producing a walk over
    ///   the grid's **entire** column range for a stamp that is nowhere near
    ///   it.
    ///
    /// Both classes have to be observed, because they need opposite sides:
    /// the underflow needs the footprint past the far edge and the wrapping
    /// cast needs it past the near one.
    #[test]
    fn the_pre_fix_clamp_really_did_underflow_and_over_walk() {
        let (cols, rows) = (96usize, 64usize);
        let mut underflows = 0usize;
        let mut full_width_walks = 0usize;
        for &(_, du, dv) in &OUT_OF_GRID_OFFSETS {
            // Cell-space bbox of a footprint pushed well outside the grid, in
            // the same `isize` the kernels compute.
            let col_min = (du * 400.0) as isize - 24;
            let col_max = (du * 400.0) as isize + 24;
            let row_min = (dv * 400.0) as isize - 24;
            let row_max = (dv * 400.0) as isize + 24;

            // ── the pre-fix expressions, verbatim ──
            let old_col_lo = col_min.max(0) as usize;
            let old_col_hi = (col_max as usize).min(cols.saturating_sub(1));
            let old_row_lo = row_min.max(0) as usize;
            let old_row_hi = (row_max as usize).min(rows.saturating_sub(1));

            if (old_row_hi + 1).checked_sub(old_row_lo).is_none() {
                underflows += 1;
            }
            if let Some(width) = (old_col_hi + 1).checked_sub(old_col_lo)
                && width == cols
            {
                full_width_walks += 1;
            }

            // ── and the replacement, on the same input ──
            assert!(
                clamped_cell_bbox(col_min, col_max, row_min, row_max, cols, rows).is_none(),
                "clamped_cell_bbox accepted a footprint that is entirely \
                 outside the grid ({col_min}..{col_max}, {row_min}..{row_max})"
            );
        }
        assert!(
            underflows > 0,
            "no offset reproduced the `row_hi + 1 - row_lo` underflow — the \
             sweep no longer covers the defect it exists for"
        );
        assert!(
            full_width_walks > 0,
            "no offset reproduced the negative-`col_max` wrap that clamps back \
             to `cols - 1` and walks the whole column range"
        );
    }

    /// Discs entirely off the grid must read as "no information", not as a
    /// full-grid walk. Same wrapping clamp, different callers.
    #[test]
    fn off_grid_disc_queries_are_empty_not_full_grid() {
        use crate::dexel_stock::TriDexelStock;
        let stock = TriDexelStock::from_stock(0.0, 0.0, 24.0, 16.0, 0.0, 8.0, 0.25);
        for &(name, du, dv) in &OUT_OF_GRID_OFFSETS {
            let cx = 12.0 + du * 64.0;
            let cy = 8.0 + dv * 64.0;
            assert_eq!(
                stock.local_material_sum(cx, cy, 3.0),
                0.0,
                "{name}: off-grid disc summed material"
            );
            assert!(
                stock.max_top_z_in_disc(cx, cy, 3.0).is_none(),
                "{name}: off-grid disc found a top"
            );
            assert!(
                stock.max_conservative_top_z_in_disc(cx, cy, 3.0).is_none(),
                "{name}: off-grid disc found a conservative top"
            );
        }
    }

    /// `segment_tip_low` must return the exact minimum of the tip expression
    /// the kernel evaluates, not the algebraically-equal `min(sd, ed)`.
    /// Swept over pairs whose `fl(sd + fl(ed − sd))` differs from `ed`.
    #[test]
    fn segment_tip_low_is_the_true_floor_of_the_kernels_own_expression() {
        let mut disagreements = 0usize;
        let mut probes = 0usize;
        // The pairs that matter are the ones where `fl(sd + fl(ed − sd))`
        // is not `ed`. `(1.0, 1e-20)` is the clean one: `1e-20 − 1.0` rounds
        // to exactly `-1.0`, so the kernel evaluates a tip of `0.0` at
        // `t = 1` — BELOW `min(sd, ed)`. The naive floor is unsound there.
        for &sd in &[0.0_f64, 1.0, -3.25, 1e6, -1e-7, 12.700000000000001] {
            for &ed in &[
                0.0_f64,
                1.0,
                -3.25,
                1e6,
                -1e-7,
                12.700000000000001,
                1e-16,
                1e-20,
                1e-25,
            ] {
                for k in -3i32..=3 {
                    let mut ed = ed;
                    for _ in 0..k.abs() {
                        ed = if k > 0 { ed.next_up() } else { ed.next_down() };
                    }
                    let seg_dd = ed - sd;
                    let floor = segment_tip_low(sd, seg_dd);
                    // The kernel's own expression, at both attainable ends and
                    // a spread of interior parameters.
                    for i in 0..=64 {
                        let t = i as f64 / 64.0;
                        let depth = sd + t * seg_dd;
                        probes += 1;
                        assert!(
                            depth >= floor,
                            "sd={sd} ed={ed} t={t}: depth {depth} < floor {floor}"
                        );
                    }
                    if floor != sd.min(ed) {
                        disagreements += 1;
                    }
                }
            }
        }
        assert!(probes > 10_000, "sweep thinned to {probes} probes");
        assert!(
            disagreements > 0,
            "no (sd, ed) pair made `segment_tip_low` differ from `min(sd, ed)` \
             — the sweep is not reaching the rounding case the function exists \
             for, so it would pass with the naive form"
        );
    }

    /// The pre-S7 fast-path test, copied verbatim from the sqrt form it
    /// replaced. Kept as an oracle rather than a pinned constant so it cannot
    /// rot: if someone changes `CoverageFastPath`, this still says what the
    /// old code said.
    fn legacy_fast_path(center_d_sq: f64, r_sq: f64, cs: f64) -> Option<f32> {
        let ext_diag = cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
        let r = r_sq.sqrt();
        let center_d = center_d_sq.sqrt();
        if center_d - ext_diag >= r {
            return Some(0.0);
        }
        if center_d + ext_diag <= r {
            return Some(1.0);
        }
        None
    }

    fn s7_fast_path(center_d_sq: f64, r_sq: f64, cs: f64) -> Option<f32> {
        let fast = CoverageFastPath::new(r_sq, cs);
        if center_d_sq >= fast.outer_sq {
            return Some(0.0);
        }
        if center_d_sq <= fast.inner_sq {
            return Some(1.0);
        }
        None
    }

    /// S7 claims the de-sqrt is exact. This is where that claim is checked, at
    /// **exact equality of `Option<f32>`** — there is deliberately no tolerance
    /// here to widen, because the whole point of the change is that it moves
    /// nothing.
    ///
    /// Two things this covers that the review's text does not mention:
    ///
    /// 1. The regime where the sub-sample fan is WIDER than the cutter
    ///    (`ext_diag > r`) and the "fully inside" bound goes negative. Naively
    ///    squaring `r − ext_diag` there flips the test's sense and reports full
    ///    coverage for cells near the tool axis. `sentinel_rows` asserts that
    ///    regime is actually exercised rather than silently absent.
    /// 2. The **boundary ties**, which is where the review's "exact in squared
    ///    space" claim actually fails. `(r ± ext_diag)²` is NOT the flip point
    ///    of the sqrt form in `f64`; this sweep lands on both boundaries and
    ///    walks four ULPs either side of each, and it found real disagreements
    ///    against the naive squared bound. That is why `CoverageFastPath`
    ///    solves for the threshold instead of computing it algebraically.
    #[test]
    fn squared_fast_paths_agree_with_the_sqrt_form() {
        // Radii from a Ø0.2 engraver to a Ø25.4 shell mill; cells from a fine
        // 0.02 mm sim grid up to 5 mm. Several pairs put `ext_diag` above `r`,
        // which is the sentinel case.
        let radii = [
            0.1_f64, 0.25, 0.4, 0.5, 0.75, 1.0, 1.5, 3.0, 6.0, 10.0, 12.7,
        ];
        let cells = [0.02_f64, 0.05, 0.1, 0.2, 0.25, 0.4, 0.5, 1.0, 2.0, 3.0, 5.0];
        const SWEEP_STEPS: usize = 600;
        const ULP_NEIGHBOURHOOD: i32 = 4;

        let mut disagreements = Vec::new();
        let mut sentinel_rows = 0usize;
        let mut probes_checked = 0usize;

        for &r in &radii {
            let r_sq = r * r;
            for &cs in &cells {
                let ext_diag = cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
                if ext_diag > r {
                    sentinel_rows += 1;
                }
                // Sweep the whole decision band …
                let mut probes: Vec<f64> = (0..=SWEEP_STEPS)
                    .map(|i| (r + 2.0 * ext_diag) * i as f64 / SWEEP_STEPS as f64)
                    .collect();
                // … then land ON each interesting value and walk ULPs either
                // side of it. The disagreements this test exists to catch live
                // within one ULP of a boundary, so sweeping alone misses them.
                for base in [r + ext_diag, (r - ext_diag).max(0.0), r, ext_diag, 0.0] {
                    for k in -ULP_NEIGHBOURHOOD..=ULP_NEIGHBOURHOOD {
                        let mut p = base;
                        for _ in 0..k.abs() {
                            p = if k > 0 { p.next_up() } else { p.next_down() };
                        }
                        probes.push(p.max(0.0));
                    }
                }
                for d in probes {
                    let d_sq = d * d;
                    probes_checked += 1;
                    let legacy = legacy_fast_path(d_sq, r_sq, cs);
                    let s7 = s7_fast_path(d_sq, r_sq, cs);
                    if legacy != s7 {
                        disagreements.push(format!(
                            "r={r} cs={cs} d={d:.17e}: legacy {legacy:?}, S7 {s7:?}"
                        ));
                    }
                }
            }
        }

        assert!(
            sentinel_rows > 0,
            "no (radius, cell) pair exercised the ext_diag > r sentinel — the \
             test is not covering the case it exists for"
        );
        assert!(
            probes_checked > 70_000,
            "only {probes_checked} probes ran — the sweep has been thinned, and \
             a thinned sweep is how this test goes green without being true"
        );
        assert!(
            disagreements.is_empty(),
            "the squared-space fast paths disagree with the sqrt form in {} \
             place(s) out of {probes_checked}:\n{}",
            disagreements.len(),
            disagreements
                .iter()
                .take(20)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}
