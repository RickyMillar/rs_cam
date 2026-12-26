//! 2D polygon types and offset operations.
//!
//! Internal representation uses nalgebra P2. Converts to geo-types and
//! cavalier_contours at operation boundaries per architecture rules.
//!
//! # Failure contract
//!
//! Ruled at Checkpoint C (2026-08-04), Q1 shape B. An offset that returns no
//! geometry has three possible causes and they are not interchangeable:
//!
//! | cause | reported as | what a consumer should do |
//! |---|---|---|
//! | genuine geometric collapse | `(empty, None)` | proceed — this is the expected outcome of offsetting a shape past its own width |
//! | this module's own guard refused the input | `(empty, Some(`[`OffsetFailure::RejectedInput`]`))` | do not treat as a collapse |
//! | `cavalier_contours` panicked, and was contained | `(_, Some(`[`OffsetFailure::LibraryFailure`]`))` | do not treat as a collapse |
//!
//! Before a loop is lost, the closed offset tries to get it back
//! (`offset_loops`, G-RINGDROP). It runs cavalier in small units, so short
//! segments do not count as parallel, and it repeats a failed attempt with a
//! wider join limit. A failure in the table is a loss after each attempt.
//!
//! [`offset_polygon`] and [`OffsetRingSet::offset`] keep the old
//! `Vec<Polygon2>` / `Self` shape and drop the channel;
//! [`offset_polygon_reported`] and [`OffsetRingSet::offset_reported`] keep
//! it. That split is deliberate: fifteen call sites use the result as pure
//! geometry (containment, masking, a largest-by-area pick) and pay no churn,
//! while the sites where the difference has a cost opt in.
//!
//! The cost is not hypothetical. At the boundary layer an empty offset does
//! not shrink a containment to nothing — it removes the containment
//! **entirely** (`crate::geometry::boundary`), which is a correct pass-through when the
//! tool is larger than the stock and an unbounded over-cut when a dependency
//! assertion fired. See `planning/review_2026-08-04/CAVALIER_SHAPE_FAILURE.md`
//! and `ADVERSARIAL_2D_FINDINGS.md` F-1/F-2/F-12.
//!
//! ## Debug versus release — the contract is not build-invariant
//!
//! **Accepted and documented at Checkpoint C, Q4 option (a). Not fixed, and
//! not measured.** Three of the panic classes the containment above catches
//! are `debug_assert!`s inside `cavalier_contours` and its transitive
//! dependency `static_aabb2d_index`. In a release build they do not fire,
//! nothing unwinds, there is nothing for `catch_unwind` to contain, and the
//! library proceeds on the input the assertion was there to reject:
//!
//! | class | site | release behaviour, as documented by the source — NOT verified by running |
//! |---|---|---|
//! | slice stitching (F-3) | `pline_view.rs:507` — *"start index should be less than or equal to end index"* | proceeds with `start_index > end_index`, stitching a malformed slice into a ring |
//! | spatial index (F-11) | `static_aabb2d_index.rs:266` — `min_x <= max_x` | builds a corrupt index and offsets on it. The library's own doc at `:255-258` says an invalid box "may lead to a panic **or unexpected behaviour**" |
//! | zero-length arc (F-12) | `pline_seg.rs:33` — *"v1 must not be on top of v2"* | divides by a zero chord length, returning a NaN radius and arc centre into the offset geometry. Needs no malformed input at all — a valid 24-lobe rosette reaches it |
//!
//! Four consequences a reader has to carry:
//!
//! 1. **`ToolpathStats::offset_library_failures` is not comparable across
//!    builds.** A release run legitimately reports fewer, and a lower number
//!    there is not an improvement — it is the same input going unchecked.
//! 2. The sites that *do* panic in release are different ones and the
//!    containment still earns its keep against them:
//!    `shape_algorithms/mod.rs:786` and `pline_offset.rs:1401`
//!    (`unreachable!("loop_count exceeded max_loop_count …")`), the hard
//!    `assert!`s at `pline_view.rs:316`/`:374`/`:438`, and the `unwrap` /
//!    `expect` / raw-indexing sites in `CAVALIER_SHAPE_FAILURE.md` §3.3.
//!    One of those raw-indexing sites is now named and contained here:
//!    `polyline/traits.rs:776`'s `pl.at(1)`, read out of a result the line
//!    above it may just have emptied — see [`remove_redundant_contained`]
//!    (G-UNIFIEDCRASH). Being a raw index rather than a `debug_assert!`, it
//!    is one of the classes that fires in BOTH builds.
//! 3. `Cargo.toml`'s `panic = "unwind"` in `[profile.release]` is what keeps
//!    every `catch_unwind` here from being dead code. Changing it to `abort`
//!    turns a contained offset failure into a killed process.
//! 4. **No release evidence exists either way.** Every measurement behind this
//!    contract is a debug measurement (programme rule 11 forbids release
//!    builds in an implementation wave), and the failure arms of
//!    `tests/boundary_clip_escape_f1.rs`,
//!    `tests/skipped_boundary_offset_f8.rs` and
//!    `tests/cavalier_shape_failure_r2.rs` are `cfg!(debug_assertions)`-gated
//!    so they say so rather than asserting something false in release. The
//!    probe that would settle it is item 8 of §4.4 in
//!    `planning/review_2026-08-04/TECH_DEBT_2_RESEARCH_AND_FIX_PLAN.md`, owned
//!    by the Checkpoint G live-validation wave.

use crate::geo::P2;
use cavalier_contours::polyline::{PlineCreation, PlineSource, PlineSourceMut, Polyline};

/// A closed 2D polygon with optional holes.
///
/// - `exterior`: outer boundary vertices in CCW order (positive area)
/// - `holes`: inner boundary vertices in CW order (negative area)
///
/// Vertices are not duplicated (last implicitly connects back to first for closed polygons).
///
/// # Cached exterior AABB — the mutation contract
///
/// [`Polygon2::bbox`] lazily computes and caches the exterior ring's
/// axis-aligned bounding box so [`Polygon2::contains_point`] can reject an
/// outside point in O(1) instead of ray-casting O(V) edges (PERF_REVIEW
/// 2026-08-19, finding G4 — the inner predicate of ~12 generators).
///
/// The cache is **lazy**, which is what makes it sound against the way this
/// type is actually used: every "build then adjust" site in the codebase
/// (`out.holes = …`, `poly.exterior = …` on a freshly constructed value)
/// mutates before anything queries it, so no cache exists yet to go stale.
/// Two rules keep it that way:
///
/// 1. Only the **exterior** feeds the box. Holes can never widen containment
///    (they only remove area), so the many `holes.push(…)` / `holes = …`
///    sites need no invalidation at all.
/// 2. Any code that mutates `exterior` **after** the polygon may already have
///    been queried must call [`Polygon2::invalidate_bbox`]. As of this change
///    the whole workspace has five such sites (`io::apply_uniform_scale_2d`,
///    `svg_input::load_svg`, `dxf_input::load_dxf`,
///    `toolpath_spans` display translation, `adaptive3d::clearing`'s
///    simplify pass), all of which do.
///
/// `ensure_winding`/`reverse` are bbox-preserving and need no invalidation,
/// but `ensure_winding` invalidates anyway so callers never have to reason
/// about it.
#[derive(Debug, Clone)]
pub struct Polygon2 {
    pub exterior: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
    /// If true (default), the last vertex connects back to the first.
    /// Open paths (e.g. rivers, contour lines) set this to false.
    pub closed: bool,
    /// Lazily-computed `[x_min, y_min, x_max, y_max]` of `exterior`.
    ///
    /// Private on purpose: it is the one field whose value is derived rather
    /// than given, so struct-literal construction of `Polygon2` outside this
    /// module is closed off and every construction goes through a
    /// constructor that starts the cache empty.
    bbox_cache: std::sync::OnceLock<[f64; 4]>,
}

impl Polygon2 {
    /// Create a closed polygon from exterior vertices (CCW winding assumed).
    pub fn new(exterior: Vec<P2>) -> Self {
        Self {
            exterior,
            holes: Vec::new(),
            closed: true,
            bbox_cache: std::sync::OnceLock::new(),
        }
    }

    /// Create an open path (not closed — no edge from last to first vertex).
    pub fn open_path(exterior: Vec<P2>) -> Self {
        Self {
            exterior,
            holes: Vec::new(),
            closed: false,
            bbox_cache: std::sync::OnceLock::new(),
        }
    }

    /// Create a polygon with holes.
    pub fn with_holes(exterior: Vec<P2>, holes: Vec<Vec<P2>>) -> Self {
        Self {
            exterior,
            holes,
            closed: true,
            bbox_cache: std::sync::OnceLock::new(),
        }
    }

    /// Create a polygon with holes and an explicit `closed` flag.
    ///
    /// The general-purpose constructor for the handful of call sites that
    /// used to build `Polygon2` by struct literal.
    ///
    /// **Test door.** The harnesses under `crates/rs_cam_core/tests` are the
    /// only callers. No production path reads it, so it sits
    /// behind `test-support` (F085).
    #[cfg(feature = "test-support")]
    pub fn with_holes_closed(exterior: Vec<P2>, holes: Vec<Vec<P2>>, closed: bool) -> Self {
        Self {
            exterior,
            holes,
            closed,
            bbox_cache: std::sync::OnceLock::new(),
        }
    }

    /// `[x_min, y_min, x_max, y_max]` of the **exterior** ring, cached.
    ///
    /// An empty ring yields `[+inf, +inf, -inf, -inf]`, which contains
    /// nothing — matching `point_in_polygon`'s `n < 3 => false`.
    ///
    /// If any exterior coordinate is NaN the box is all-NaN, which makes
    /// [`Polygon2::bbox_may_contain`] answer `true` for every point and so
    /// disables the reject entirely. That is deliberate: on a NaN-corrupted
    /// ring the ray cast's parity can disagree with any finite box, and this
    /// change is not allowed to alter a single containment answer.
    #[inline]
    pub fn bbox(&self) -> [f64; 4] {
        *self.bbox_cache.get_or_init(|| ring_aabb(&self.exterior))
    }

    /// O(1) conservative containment test against the cached exterior AABB.
    ///
    /// `false` means the point is **definitely** outside the polygon.
    /// `true` means "may be inside" — the caller must still ray-cast.
    /// Points exactly on the box edge answer `true` and fall through, so
    /// boundary semantics are untouched.
    #[inline]
    pub fn bbox_may_contain(&self, p: &P2) -> bool {
        let [x_min, y_min, x_max, y_max] = self.bbox();
        !(p.x < x_min || p.x > x_max || p.y < y_min || p.y > y_max)
    }

    /// Drop the cached exterior AABB. Call after mutating `exterior` in
    /// place on a polygon that may already have been queried — see the
    /// mutation contract on [`Polygon2`].
    pub fn invalidate_bbox(&mut self) {
        self.bbox_cache.take();
    }

    /// Create a rectangle from bounds.
    pub fn rectangle(x_min: f64, y_min: f64, x_max: f64, y_max: f64) -> Self {
        // CCW winding
        Self::new(vec![
            P2::new(x_min, y_min),
            P2::new(x_max, y_min),
            P2::new(x_max, y_max),
            P2::new(x_min, y_max),
        ])
    }

    /// Signed area via shoelace formula. Positive for CCW, negative for CW.
    pub fn signed_area(&self) -> f64 {
        shoelace_area(&self.exterior)
    }

    /// Absolute area (exterior minus holes).
    pub fn area(&self) -> f64 {
        let ext = self.signed_area().abs();
        let holes: f64 = self.holes.iter().map(|h| shoelace_area(h).abs()).sum();
        ext - holes
    }

    /// Ensure exterior is CCW and holes are CW.
    pub fn ensure_winding(&mut self) {
        if shoelace_area(&self.exterior) < 0.0 {
            self.exterior.reverse();
            // Reversal is bbox-preserving; invalidate anyway so no caller has
            // to know that.
            self.invalidate_bbox();
        }
        for hole in &mut self.holes {
            if shoelace_area(hole) > 0.0 {
                hole.reverse();
            }
        }
    }

    /// True if winding is correct (exterior CCW, holes CW).
    pub fn has_correct_winding(&self) -> bool {
        if shoelace_area(&self.exterior) < 0.0 {
            return false;
        }
        self.holes.iter().all(|h| shoelace_area(h) < 0.0)
    }

    /// Convert to a `geo::Polygon`. geo-types requires the closing vertex duplicated.
    pub fn to_geo_polygon(&self) -> geo::Polygon<f64> {
        let exterior = ring_to_geo(&self.exterior);
        let holes: Vec<geo::LineString<f64>> = self.holes.iter().map(|h| ring_to_geo(h)).collect();
        geo::Polygon::new(exterior, holes)
    }

    /// Create from a `geo::Polygon`. Strips the duplicated closing vertex.
    pub fn from_geo_polygon(poly: &geo::Polygon<f64>) -> Self {
        let exterior = ring_from_geo(poly.exterior());
        let holes: Vec<Vec<P2>> = poly.interiors().iter().map(ring_from_geo).collect();
        Self::with_holes(exterior, holes)
    }

    /// Convert exterior to a cavalier_contours closed Polyline (no arcs).
    pub fn exterior_to_pline(&self) -> Polyline<f64> {
        let mut pline = Polyline::with_capacity(self.exterior.len(), true);
        for p in &self.exterior {
            pline.add(p.x, p.y, 0.0);
        }
        pline
    }

    /// Convert the exterior to an OPEN cavalier_contours polyline (no arcs,
    /// no closing segment), in the drawn point order (P6.2).
    pub(crate) fn path_to_pline(&self) -> Polyline<f64> {
        let mut pline = Polyline::with_capacity(self.exterior.len(), false);
        for p in &self.exterior {
            pline.add(p.x, p.y, 0.0);
        }
        pline
    }

    /// Perimeter length of the exterior boundary.
    pub fn perimeter(&self) -> f64 {
        ring_perimeter(&self.exterior)
    }

    /// Test if a point is inside this polygon (inside exterior, not inside any hole).
    ///
    /// The cached exterior AABB rejects outside points in O(1) before the
    /// O(V) ray cast. The reject is exact: even-odd containment of the
    /// exterior is a subset of the exterior's own bounding box, and holes
    /// only ever remove area.
    pub fn contains_point(&self, p: &P2) -> bool {
        if !self.bbox_may_contain(p) {
            return false;
        }
        if !point_in_polygon(p, &self.exterior) {
            return false;
        }
        !self.holes.iter().any(|h| point_in_polygon(p, h))
    }

    /// Unsigned distance (mm) from `p` to the nearest ring edge — the
    /// exterior and every hole.
    ///
    /// It says how far the point is from the boundary, never which side it
    /// is on; pair it with [`Self::contains_point`] for that. Added for
    /// `entry_audit::fed_moves_outside_region` (G-RAMPCONTAIN), which needs
    /// "is the tool DISC clear of the wall", a question the containment
    /// tests cannot answer on their own.
    ///
    /// A polygon with no edge returns [`f64::INFINITY`].
    #[must_use]
    pub fn distance_to_boundary(&self, p: &P2) -> f64 {
        let mut best = f64::INFINITY;
        for ring in std::iter::once(&self.exterior).chain(self.holes.iter()) {
            let n = ring.len();
            if n < 2 {
                continue;
            }
            #[expect(
                clippy::indexing_slicing,
                reason = "i and its (+1)%n successor are bounded by 0..n."
            )]
            for i in 0..n {
                let a = &ring[i];
                let b = &ring[(i + 1) % n];
                let d = point_segment_distance_sq(p, a, b);
                if d < best {
                    best = d;
                }
            }
        }
        if best.is_finite() { best.sqrt() } else { best }
    }

    /// Like `contains_point`, but also treats points within `eps` of any
    /// exterior/hole edge as inside.
    ///
    /// Marching-squares output sits exactly on grid-aligned edges, where
    /// the strict ray-cast's inside/outside call is a coin flip. This
    /// widens the boundary by `eps` so those points read as inside
    /// consistently. Does not change `contains_point` itself — that stays
    /// the hot-path check used by adaptive/material_grid.
    pub fn contains_point_eps(&self, p: &P2, eps: f64) -> bool {
        if self.contains_point(p) {
            return true;
        }
        ring_near_point(&self.exterior, p, eps)
            || self.holes.iter().any(|h| ring_near_point(h, p, eps))
    }

    /// True if the exterior or any hole ring crosses itself.
    ///
    /// A shared endpoint between two *adjacent* segments (the normal ring
    /// connectivity) does not count. A repeated vertex or crossing between
    /// two *non-adjacent* segments (a bowtie pinch) does.
    pub fn has_self_intersection(&self) -> bool {
        ring_has_self_intersection(&self.exterior)
            || self.holes.iter().any(|h| ring_has_self_intersection(h))
    }

    /// Normalize a self-intersecting polygon into simple polygons.
    ///
    /// Uses geo's boolean-overlay engine to union the polygon with itself:
    /// `boolean_op` feeds the exterior/hole rings straight into the
    /// i_overlay engine regardless of self-intersections, and the
    /// even-odd fill rule resolves pinched/bowtied rings into distinct
    /// simple polygons the same way a `buffer(0)` trick does in
    /// JTS/shapely. Non-self-intersecting input returns unchanged.
    pub fn repaired(&self) -> Vec<Polygon2> {
        if !self.has_self_intersection() {
            return vec![self.clone()];
        }
        use geo::BooleanOps;
        let geo_poly = self.to_geo_polygon();
        multipolygon_to_polygons(&geo_poly.union(&geo_poly))
    }

    /// Boolean union with `other`. May return multiple polygons if the
    /// inputs are disjoint, or one polygon per merged region otherwise.
    pub fn union(&self, other: &Polygon2) -> Vec<Polygon2> {
        let self_valid = self.exterior.len() >= 3;
        let other_valid = other.exterior.len() >= 3;
        match (self_valid, other_valid) {
            (false, false) => Vec::new(),
            (true, false) => vec![normalized_clone(self)],
            (false, true) => vec![normalized_clone(other)],
            (true, true) => {
                use geo::BooleanOps;
                let a = self.to_geo_polygon();
                let b = other.to_geo_polygon();
                multipolygon_to_polygons(&a.union(&b))
            }
        }
    }

    /// Boolean intersection with `other`. Empty if the polygons don't overlap.
    pub fn intersection(&self, other: &Polygon2) -> Vec<Polygon2> {
        if self.exterior.len() < 3 || other.exterior.len() < 3 {
            return Vec::new();
        }
        use geo::BooleanOps;
        let a = self.to_geo_polygon();
        let b = other.to_geo_polygon();
        multipolygon_to_polygons(&a.intersection(&b))
    }

    /// Boolean difference: regions of `self` not covered by `other`.
    pub fn difference(&self, other: &Polygon2) -> Vec<Polygon2> {
        if self.exterior.len() < 3 {
            return Vec::new();
        }
        if other.exterior.len() < 3 {
            return vec![normalized_clone(self)];
        }
        use geo::BooleanOps;
        let a = self.to_geo_polygon();
        let b = other.to_geo_polygon();
        multipolygon_to_polygons(&a.difference(&b))
    }

    /// Merge a whole set of polygons via a single efficient union pass
    /// (`geo::unary_union`), rather than folding pairwise unions.
    pub fn union_all(polys: &[Polygon2]) -> Vec<Polygon2> {
        let geo_polys: Vec<geo::Polygon<f64>> = polys
            .iter()
            .filter(|p| p.exterior.len() >= 3)
            .map(Polygon2::to_geo_polygon)
            .collect();
        if geo_polys.is_empty() {
            return Vec::new();
        }
        multipolygon_to_polygons(&geo::unary_union(&geo_polys))
    }
}

/// Why an offset produced nothing, when the answer is **not** "the geometry
/// ran out" (Checkpoint C, Q1, shape B — `CAVALIER_SHAPE_FAILURE.md` §6 D-1).
///
/// **A genuine geometric collapse is deliberately not a variant of this
/// enum.** It is the expected, common, correct outcome of offsetting a shape
/// inward past its own width, and it is reported as `(empty, None)` — the
/// absence of a failure, not a failure with a benign name. Three structurally
/// different events used to share one observable value (`Vec::new()`) and
/// R2's `a_contained_panic_is_indistinguishable_from_a_collapse` pinned that
/// as the defect; this type is the channel the return value never had.
///
/// The distinction has a consumer with a real cost attached. At the boundary
/// layer an empty offset does not shrink the containment to nothing, it
/// **removes the containment entirely** (`boundary.rs`, F-1), and that is a
/// legitimate pass-through when the tool is simply larger than the stock and
/// an unbounded over-cut when a dependency assertion fired. Nothing
/// downstream could tell those apart, because nothing upstream carried the
/// difference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OffsetFailure {
    /// The input never reached `cavalier_contours` — one of this module's own
    /// preconditions rejected it.
    RejectedInput { reason: OffsetRejection },
    /// `cavalier_contours` (or a transitive dependency of it) panicked and
    /// the chokepoint's `catch_unwind` contained it. The arm also holds the
    /// one case where cavalier gives no result and does not panic: it cannot
    /// flatten an arc join of the offset (`ARC_FLATTEN_FAILURE`, P6.0).
    ///
    /// `assertion` is the panic payload's message, e.g. *"start index should
    /// be less than or equal to end index if polyline is open"*. There is no
    /// source location: see [`crate::util::panic_message`] for why a library
    /// primitive cannot recover one.
    ///
    /// **Debug/release divergence applies** (Checkpoint C, Q4 option a). Most
    /// of the assertions this arm catches are `debug_assert!`s, so in a
    /// release build they do not fire and this arm is never taken for those
    /// classes — the library proceeds on the unvalidated input instead. See
    /// this module's `## Failure contract` docs.
    LibraryFailure { assertion: String },
}

/// Which precondition of this module rejected an offset input.
///
/// These are the guards that already existed — this enum names them, it does
/// not add any. In particular **no non-finite-coordinate check is performed**:
/// `NaN` still reaches `cavalier_contours` (F-11/F-13 in
/// `ADVERSARIAL_2D_FINDINGS.md`), where in a debug build it trips
/// `static_aabb2d_index`'s `min_x <= max_x` assertion and surfaces as a
/// [`OffsetFailure::LibraryFailure`], and in a release build it does not.
/// Adding a validating constructor to [`Polygon2`] is a separate, unruled
/// item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffsetRejection {
    /// The exterior ring carried fewer than three vertices.
    ExteriorBelowTriangle,
    /// The exterior ring fell below three vertices once repeat positions
    /// within `PLINE_POS_EQUAL_EPS` were removed.
    ExteriorDegenerateAfterDedupe,
    /// P6.2: the open offset ([`offset_open_path_reported`]) got a closed
    /// polygon. A closed loop takes [`offset_polygon_reported`].
    ClosedInputToOpenOffset,
    /// P6.2: the open path has fewer than two points, so it has no
    /// direction and no side.
    PathBelowTwoPoints,
    /// P6.2: the open path fell below two points once repeat positions
    /// within `PLINE_POS_EQUAL_EPS` were removed.
    PathDegenerateAfterDedupe,
}

impl OffsetFailure {
    /// `true` for [`Self::LibraryFailure`] — the arm that means a dependency
    /// broke rather than that we refused the input.
    ///
    /// The two are treated the same way by every consumer ruled so far (both
    /// REFUSE at the boundary layer, both count at the report-only layer);
    /// this predicate exists so a consumer that ever needs to separate them
    /// does not re-derive the match.
    #[must_use]
    pub const fn is_library_failure(&self) -> bool {
        matches!(self, Self::LibraryFailure { .. })
    }

    /// One line naming what went wrong, for an operator-facing message.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::RejectedInput { reason } => match reason {
                OffsetRejection::ExteriorBelowTriangle => {
                    "the exterior ring has fewer than three vertices".to_owned()
                }
                OffsetRejection::ExteriorDegenerateAfterDedupe => {
                    "the exterior ring collapses below three vertices once repeat \
                     positions are removed"
                        .to_owned()
                }
                OffsetRejection::ClosedInputToOpenOffset => {
                    "the open-path offset got a closed loop".to_owned()
                }
                OffsetRejection::PathBelowTwoPoints => {
                    "the open path has fewer than two points".to_owned()
                }
                OffsetRejection::PathDegenerateAfterDedupe => {
                    "the open path collapses below two points once repeat positions \
                     are removed"
                        .to_owned()
                }
            },
            Self::LibraryFailure { assertion } => {
                format!("cavalier_contours failed: {assertion}")
            }
        }
    }

    /// Keep the more serious of two failures — a library failure outranks a
    /// rejected input — so one offset over several repaired pieces reports
    /// the worst thing that happened rather than the first.
    fn merge(a: Option<Self>, b: Option<Self>) -> Option<Self> {
        match (a, b) {
            (Some(a), Some(b)) => Some(if a.is_library_failure() { a } else { b }),
            (Some(a), None) => Some(a),
            (None, b) => b,
        }
    }
}

/// Offset a polygon by `distance`.
///
/// Uses cavalier_contours for arc-preserving parallel offset.
///
/// Sign convention (for CCW exterior, matching cavalier_contours):
/// - `distance > 0` = **inward** (shrink) — used for pocket clearing
/// - `distance < 0` = **outward** (grow) — used for profile offset
///
/// Returns empty Vec if the polygon collapses entirely.
/// May return multiple polygons if the offset splits the shape.
///
/// R1.5 (2026-07-06): self-intersecting input (bowtie/pinched rings —
/// the shape marching-squares output can produce at saddle points) is
/// repaired via `Polygon2::repaired` *before* it ever reaches
/// cavalier_contours, since that's the actual class of degenerate input
/// most likely to hit the panic path below.
///
/// **This name says nothing about WHY the result is empty.** Callers that
/// need to tell a collapse from a failure call
/// [`offset_polygon_reported`]; this one delegates to it and drops the
/// channel, which is what keeps the fifteen geometry-only call sites at zero
/// churn (Checkpoint C, Q1, shape B).
#[must_use]
pub fn offset_polygon(polygon: &Polygon2, distance: f64) -> Vec<Polygon2> {
    offset_polygon_reported(polygon, distance).0
}

/// [`offset_polygon`] with the failure channel attached.
///
/// `None` means **no failure**: either the offset produced geometry, or it
/// collapsed the way an inward offset of a thin shape is supposed to. `Some`
/// means the emptiness (or the partial result) has a cause that is not
/// geometry — see [`OffsetFailure`].
///
/// A `Some` failure does **not** imply an empty result. A self-intersecting
/// input is repaired into several pieces before cavalier is called (R1.5),
/// and one piece can fail while its siblings succeed. That case is real, it
/// is what F-12 costs an operator (an inlay pocket that ends early and
/// reports success), and it is why the failure is reported whenever it
/// happens rather than only when nothing came back.
#[must_use]
pub fn offset_polygon_reported(
    polygon: &Polygon2,
    distance: f64,
) -> (Vec<Polygon2>, Option<OffsetFailure>) {
    let pieces: Vec<Polygon2> = if polygon.has_self_intersection() {
        polygon.repaired()
    } else {
        vec![polygon.clone()]
    };

    let mut out: Vec<Polygon2> = Vec::new();
    let mut failure: Option<OffsetFailure> = None;
    for piece in &pieces {
        let (polys, f) = offset_one(piece, distance);
        out.extend(polys);
        failure = OffsetFailure::merge(failure, f);
    }
    (out, failure)
}

/// One closed single-shot offset with its panic containment. Each attempt of
/// [`offset_loops`] contains a panic of the offset itself, so a retry can
/// follow. The containment here is for the steps around it: the repeat
/// removal, the flatten and the pairing. The open offset
/// ([`offset_open_path_reported`], P6.2) holds its own.
fn offset_one(polygon: &Polygon2, distance: f64) -> (Vec<Polygon2>, Option<OffsetFailure>) {
    // R1 (tech-debt review 2026-06-10): cavalier_contours 0.7.0 asserts
    // on some degenerate offset inputs ("start index should be less
    // than or equal to end index if polyline is open" in
    // `Shape::parallel_offset`'s slice stitching — reproduced live by
    // WANAKA Back Rough's terrain slices: 86-vertex exterior, 13 holes,
    // inward 5.53 mm; asset at test_data/cavalier_panic_polygon_r1.json).
    // Treat an offset that panics as a collapsed
    // offset (empty result). Every caller already handles empty as
    // "polygon collapsed" — pocket rings end, the adaptive machinability
    // probe reports not-machinable — all under-cut directions, never a
    // gouge.
    //
    // Checkpoint C (Q1): the emptiness is still the return value, but the
    // CAUSE now leaves with it. The `warn!` also names the assertion
    // (D-4) instead of discarding the payload, so "cavalier panicked"
    // becomes "cavalier tripped THIS invariant" in a log an operator or an
    // agent can actually act on.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        offset_polygon_inner(polygon, distance)
    })) {
        Ok(Ok(v)) => v,
        Ok(Err(failure)) => (Vec::new(), Some(failure)),
        Err(payload) => {
            let assertion = crate::util::panic_message::panic_payload_message(payload.as_ref());
            tracing::warn!(
                distance,
                exterior_verts = polygon.exterior.len(),
                holes = polygon.holes.len(),
                assertion = %assertion,
                "offset_polygon: cavalier_contours panicked on degenerate input \
                 despite self-intersection repair already having run; \
                 treating as collapsed offset (empty result)"
            );
            (
                Vec::new(),
                Some(OffsetFailure::LibraryFailure { assertion }),
            )
        }
    }
}

/// cavalier_contours' offset contract requires inputs with no
/// repeat-position vertexes (`debug_assert!` in `pline_offset`; in
/// release the invariant is silently assumed). Repeats appear when
/// chained offsets feed cavalier output back in — `pocket_offsets` at
/// small stepovers (found by the R1 generator-extremes fuzz,
/// pocket@0.05 mm floors). Epsilon matches cavalier's
/// `OffsetOptions::default().pos_equal_eps`.
const PLINE_POS_EQUAL_EPS: f64 = 1e-5;

fn dedupe_pline(pline: Polyline<f64>) -> Polyline<f64> {
    pline
        .remove_repeat_pos(PLINE_POS_EQUAL_EPS)
        .unwrap_or(pline)
}

/// What [`remove_redundant_contained`] found. Three answers, because the
/// library's own two cannot express the third.
enum RedundantOutcome {
    /// Nothing was redundant — the library's `None`. Keep the input.
    Unchanged,
    /// The tidied ring.
    Reduced(Polyline<f64>),
    /// The ring reduces to a POINT, and saying so cost a contained panic.
    /// Carries the assertion text for the failure channel.
    Collapsed { assertion: String },
}

/// `remove_redundant`, contained — the third chokepoint in this module, and
/// the only one that is not an offset.
///
/// # The defect being contained (G-UNIFIEDCRASH, 2026-08-23)
///
/// `cavalier_contours` 0.7.0's closed-polyline tail
/// (`polyline/traits.rs:772-778`) reads vertex **1** of its own result:
///
/// ```text
/// let v3 = match result.as_ref() {
///     Some(pl) => pl.at(1),
///     None => self.at(1),
/// };
/// ```
///
/// and the block immediately above it can leave that result holding **zero**
/// vertices. A result of one vertex trivially satisfies the wrap-around test
/// `last().pos() ≈ at(0).pos()` — with one vertex those ARE the same vertex —
/// so `pl.remove_last()` empties it. `PlineSource::at` is `self[index]`, a
/// raw slice index, so the next line panics with *"index out of bounds: the
/// len is 0 but the index is 1"*. Being a raw index and not a
/// `debug_assert!`, it fires in release as well as in debug, unlike three of
/// the four classes in this module's header.
///
/// A one-vertex result is exactly what a ring that has degenerated to a
/// POINT reduces to, which is why an offset CASCADE finds it and the
/// single-shot consumers never did: a cascade's terminal rings approach a
/// point by construction, and the finer the stepover the more of them there
/// are. G-UNIFIEDCRASH was a `unified_finish` at `scallop_height` 0.03 on a
/// project that generates cleanly at 0.1 — same mesh, same boundary, same
/// bands, roughly twice the ring count at half the ring spacing.
///
/// [`RedundantOutcome::Collapsed`] is a typed answer rather than a fold back
/// into "nothing was removed", because those are not the same thing to a
/// caller: a ring that reduces to a point is a COLLAPSED ring and belongs in
/// the same bin as one that cannot keep three vertices, not in the bin of
/// rings the cleanup left alone. Every caller here already had that bin.
fn remove_redundant_contained(pline: &Polyline<f64>, pos_equal_eps: f64) -> RedundantOutcome {
    // The closure borrows `pline` immutably and owns nothing observable, so
    // there is no torn state a caught unwind could expose. `AssertUnwindSafe`
    // matches the two offset chokepoints rather than leaning on the
    // auto-trait derivation.
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pline.remove_redundant(pos_equal_eps)
    }));
    match caught {
        Ok(Some(reduced)) => RedundantOutcome::Reduced(reduced),
        Ok(None) => RedundantOutcome::Unchanged,
        Err(payload) => {
            let assertion = crate::util::panic_message::panic_payload_message(payload.as_ref());
            tracing::warn!(
                vertex_count = pline.vertex_count(),
                assertion = %assertion,
                "offset cascade: cavalier_contours panicked tidying a ring; \
                 treating it as a ring that collapsed to a point"
            );
            RedundantOutcome::Collapsed { assertion }
        }
    }
}

/// Tidy one polyline the offset produced, or drop it.
///
/// The lossless companion in the ARC domain: `remove_redundant` merges two
/// co-radial, co-centred arcs into one and drops collinear line vertices. It
/// is what turns the cascade's vertex curve from flat into shrinking
/// (−1.4%/ring, §6) and it costs nothing.
///
/// `None` means the ring did not survive, for either of the two reasons a
/// ring does not survive a tidy: it cannot keep three vertices, or it reduces
/// to a point (which is [`remove_redundant_contained`]'s
/// [`RedundantOutcome::Collapsed`] — the same verdict, reached through a
/// contained dependency panic instead of through a vertex count). The
/// collapse is reported on `failure` so it reaches
/// `ToolpathStats::offset_library_failures` rather than vanishing; the
/// caller merges it with whatever the offset itself reported.
///
/// [`offset_attempt`] calls it on the boundaries and on the holes of a cascade
/// offset, so the two paths cannot drift.
fn tidy_offset_ring(
    pl: Polyline<f64>,
    failure: &mut Option<OffsetFailure>,
) -> Option<Polyline<f64>> {
    let pl = match remove_redundant_contained(&pl, PLINE_POS_EQUAL_EPS) {
        RedundantOutcome::Unchanged => pl,
        RedundantOutcome::Reduced(reduced) => reduced,
        RedundantOutcome::Collapsed { assertion } => {
            let merged = OffsetFailure::merge(
                failure.take(),
                Some(OffsetFailure::LibraryFailure { assertion }),
            );
            *failure = merged;
            return None;
        }
    };
    (pl.vertex_count() >= 3).then_some(pl)
}

/// The assertion text of [`OffsetFailure::LibraryFailure`] when
/// [`OffsetInput::keep_valid_loops`] drops an offset loop (G-RINGCAP). The
/// drop is a collapse of that loop, and the failure channel carries it so it
/// reaches `ToolpathStats::offset_library_failures`.
const INVERTED_OFFSET_LOOP: &str = "parallel_offset gave an open loop, a loop with the wrong \
     orientation, or a loop larger than its input (cavalier slices_from_raw_offset tests only \
     vertex 0 of a loop with no self-intersection); the loop is dropped as a collapse";

/// The assertion text of [`OffsetFailure::LibraryFailure`] when
/// [`pair_offset_holes`] finds a hole that no output boundary contains.
const ORPHAN_OFFSET_HOLE: &str = "parallel_offset gave a hole loop that no boundary loop of the \
     offset contains (an inverted exterior or a sliver); the loop is dropped as a collapse";

/// THE hole pairing of a closed offset with holes: each output hole goes to
/// the first output boundary that contains the first vertex of the hole.
/// Both closed offset doors (`offset_polygon_inner` and
/// [`RingGroup::offset`]) call it.
///
/// Cavalier sorts its output by orientation alone. So a hole that no
/// boundary contains is not a hole of the offset: it is an inverted
/// exterior or a sliver. It is dropped as a collapse and goes on `failure`
/// as [`OffsetFailure::LibraryFailure`] with [`ORPHAN_OFFSET_HOLE`]. It is
/// never attached to another boundary: a pocket cuts each hole as an
/// island ring, and an orphan hole would be a phantom island in an
/// unrelated region.
///
/// `containment` is the flatten for the containment test only; the test
/// never emits geometry.
fn pair_offset_holes(
    boundaries: Vec<Polyline<f64>>,
    holes: Vec<Polyline<f64>>,
    containment: FlattenPolicy,
    failure: &mut Option<OffsetFailure>,
) -> Vec<RingGroup> {
    let tests: Vec<Polygon2> = boundaries
        .iter()
        .map(|b| Polygon2::new(flatten_ring(b, containment)))
        .collect();
    let mut groups: Vec<RingGroup> = boundaries
        .into_iter()
        .map(|boundary| RingGroup {
            boundary,
            holes: Vec::new(),
        })
        .collect();
    let mut orphans = 0_usize;
    for hole in holes {
        let Some(test) = hole.iter_vertexes().next().map(|v| P2::new(v.x, v.y)) else {
            continue;
        };
        let owner = tests
            .iter()
            .zip(groups.iter_mut())
            .find(|(t, _)| t.contains_point(&test))
            .map(|(_, g)| g);
        if let Some(owner) = owner {
            owner.holes.push(hole);
        } else {
            orphans += 1;
            tracing::debug!(
                hole_mm2 = hole.area(),
                hole_verts = hole.vertex_count(),
                boundaries = tests.len(),
                "offset: cavalier_contours gave a hole that no boundary contains \
                 (G-RINGCAP)"
            );
        }
    }
    if orphans > 0 {
        let merged = OffsetFailure::merge(
            failure.take(),
            Some(OffsetFailure::LibraryFailure {
                assertion: ORPHAN_OFFSET_HOLE.to_owned(),
            }),
        );
        *failure = merged;
    }
    groups
}

/// An offset loop that cavalier left open, closed when its gap allows.
///
/// A closed loop comes back as it is. An open loop whose end lies within
/// [`FlattenPolicy::UNTOLERANCED_MM`] of its start comes back closed by one
/// straight chord: the chord moves the ring by at most the gap, and the
/// door already accepts a chord deviation of that size on every arc join.
/// An end within `PLINE_POS_EQUAL_EPS` of the start is the same position,
/// so the last vertex goes. `None` is a larger gap: a broken loop.
fn close_small_gap(mut pl: Polyline<f64>) -> Option<Polyline<f64>> {
    if pl.is_closed() {
        return Some(pl);
    }
    let last = pl.last()?;
    let first = pl.at(0);
    let gap = (last.x - first.x).hypot(last.y - first.y);
    if gap > FlattenPolicy::UNTOLERANCED_MM {
        return None;
    }
    if gap <= PLINE_POS_EQUAL_EPS && pl.vertex_count() > 1 {
        pl.remove_last();
    }
    let n = pl.vertex_count();
    let tail = pl.at(n - 1);
    pl.set(n - 1, tail.x, tail.y, 0.0);
    pl.set_is_closed(true);
    Some(pl)
}

/// The input loops of one closed offset, as the orientation rule
/// ([`Self::keep_valid_loops`]) needs them (G-RINGCAP,
/// `planning/territory_finish_2026-12-20/ringcap_diagnosis_2026-12-20.md`).
struct OffsetInput {
    /// The signed arc-domain area of the exterior loop (+ is CCW).
    exterior_area: f64,
    /// The path length of the exterior loop.
    exterior_len: f64,
    /// `(|area|, path length)` of the hole with the largest area; `None`
    /// when the input has no hole.
    largest_hole: Option<(f64, f64)>,
    /// The sum of the hole areas (absolute).
    holes_area: f64,
    /// The sum of the hole path lengths.
    holes_len: f64,
    /// The number of holes.
    hole_count: usize,
    /// The number of vertices of all input loops.
    vertices: usize,
}

impl OffsetInput {
    fn of(exterior: &Polyline<f64>, holes: &[Polyline<f64>]) -> Self {
        let largest_hole = holes
            .iter()
            .map(|h| (h.area().abs(), h.path_length()))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            exterior_area: exterior.area(),
            exterior_len: exterior.path_length(),
            largest_hole,
            holes_area: holes.iter().map(|h| h.area().abs()).sum(),
            holes_len: holes.iter().map(PlineSource::path_length).sum(),
            hole_count: holes.len(),
            vertices: exterior.vertex_count()
                + holes.iter().map(PlineSource::vertex_count).sum::<usize>(),
        }
    }

    /// `true` when `distance` moves the exterior loop to its own inside.
    /// [`Self::keep_valid_loops`] gives the reason.
    fn shrinks(&self, distance: f64) -> bool {
        (distance > 0.0) == (self.exterior_area > 0.0)
    }

    /// `true` when `groups` hold less area than the offset of the input can
    /// have: a loop is missing, and cavalier gave no open loop to show it.
    ///
    /// An inward offset by `d` takes at most `d L - pi d²` from inside a
    /// simple loop of length `L` (the bound of Sz.-Nagy on inner parallel
    /// curves). For `d` over `L / (2 pi)` the offset is empty: no circle of
    /// that radius fits in the loop (the isoperimetric inequality). A hole
    /// grows by at most `d L + pi d²` (Steiner). An outward offset takes no
    /// area. The tolerance is the area that [`OFFSET_DIST_EPS_MM`] moves
    /// along the longest possible output, plus the area that the tidy takes
    /// with each vertex.
    ///
    /// The bound finds a loss, but it does not find each loss: for a loop
    /// with `d L` over its area it gives nothing.
    fn misses_area(&self, distance: f64, groups: &[RingGroup]) -> bool {
        let d = distance.abs();
        let circle = std::f64::consts::PI * d * d;
        let holes = self.hole_count as f64;
        let exterior = self.exterior_area.abs();
        let least = if !self.shrinks(distance) {
            exterior - self.holes_area
        } else if std::f64::consts::TAU * d < self.exterior_len {
            let kept = exterior - d * self.exterior_len + circle;
            let grown = self.holes_area + d * self.holes_len + holes * circle;
            kept - grown
        } else {
            0.0
        };
        let len = self.exterior_len + self.holes_len;
        let longest = (std::f64::consts::TAU * d).mul_add(holes + 1.0, len);
        let tolerance =
            OFFSET_DIST_EPS_MM.mul_add(longest, PLINE_POS_EQUAL_EPS * self.vertices as f64);
        let have: f64 = groups
            .iter()
            .map(|g| g.boundary.area().abs() - g.holes.iter().map(|h| h.area().abs()).sum::<f64>())
            .sum();
        have + tolerance < least
    }

    /// THE orientation rule of a closed offset. Every door that calls
    /// cavalier's closed `parallel_offset` (`offset_polygon_inner` and
    /// [`RingGroup::offset`], so also the pocket, scallop and adaptive
    /// cascades of [`OffsetRingSet`]) passes its output loops through here.
    ///
    /// The rule comes from the input orientation, not from an assumed CCW.
    /// A positive distance offsets to the LEFT of the direction of travel.
    /// The left of a loop with a positive signed area is its inside. So a
    /// loop shrinks when the distance and its signed area have the same
    /// sign, and grows when they have opposite signs. A hole has the
    /// opposite sign to its exterior, so the offset that shrinks the
    /// exterior grows each hole, and the other way round.
    ///
    /// - The exterior shrinks. Every output loop lies inside the input
    ///   exterior, so no output is larger than it. An output with the sign
    ///   of the exterior is a boundary. An output with the opposite sign is
    ///   a grown hole, and it is valid only when the input has a hole: with
    ///   no hole it is an inverted exterior (G-RINGCAP).
    /// - The exterior grows. An output with the sign of the exterior is a
    ///   grown boundary and has no bound. An output with the opposite sign
    ///   is a shrunk hole: the input must have a hole, and the output is no
    ///   larger than the largest input hole.
    ///
    /// The area tolerance is `PLINE_POS_EQUAL_EPS` × the path length of the
    /// compared input loop. Cavalier takes two positions within
    /// `PLINE_POS_EQUAL_EPS` as one position, and a move of each vertex by
    /// that distance changes the area by at most that product.
    ///
    /// An open output loop is a stitch that did not close. It goes through
    /// [`close_small_gap`]: a gap within the flatten tolerance closes with
    /// one chord, and a larger gap is a broken loop that is dropped. With a
    /// zero or non-finite input area or distance, only that check runs.
    ///
    /// [`offset_loops`] tries to get a dropped loop back. A loop that stays
    /// lost is a collapse of that loop. The drop goes on `failure` as [`OffsetFailure::LibraryFailure`] with
    /// [`INVERTED_OFFSET_LOOP`], the same channel as the tidy collapse.
    /// A closed loop with a zero or non-finite area stays: the tidy and the
    /// vertex count judge it.
    fn keep_valid_loops(
        &self,
        distance: f64,
        loops: Vec<Polyline<f64>>,
        failure: &mut Option<OffsetFailure>,
    ) -> Vec<Polyline<f64>> {
        let exterior_abs = self.exterior_area.abs();
        let oriented = exterior_abs > 0.0 && exterior_abs.is_finite();
        let moves = distance.abs() > 0.0 && distance.is_finite();
        let exterior_ccw = self.exterior_area > 0.0;
        let exterior_shrinks = self.shrinks(distance);
        let exterior_bound = PLINE_POS_EQUAL_EPS.mul_add(self.exterior_len, exterior_abs);
        let hole_bound = self
            .largest_hole
            .map(|(area, len)| PLINE_POS_EQUAL_EPS.mul_add(len, area));
        let mut kept = Vec::with_capacity(loops.len());
        let mut dropped = 0_usize;
        for pl in loops {
            // Cavalier gives an open polyline for a closed input when the
            // stitch of its slices does not come back to its start (the
            // end-to-start gap is over its `slice_join_eps`). A gap within
            // the flatten tolerance of this door closes with one straight
            // chord. A larger gap is a broken loop, and it is dropped
            // (G-RINGCAP: ring 7 of the replayed region).
            let Some(pl) = close_small_gap(pl) else {
                dropped += 1;
                tracing::debug!(
                    distance,
                    input_exterior_mm2 = self.exterior_area,
                    "offset: cavalier_contours gave an open loop with a gap over the flatten \
                     tolerance (G-RINGCAP)"
                );
                continue;
            };
            let area = pl.area();
            if !(oriented && moves && area.abs() > 0.0 && area.is_finite()) {
                kept.push(pl);
                continue;
            }
            let like_exterior = (area > 0.0) == exterior_ccw;
            let valid = match (exterior_shrinks, like_exterior) {
                (true, true) => area.abs() <= exterior_bound,
                (true, false) => hole_bound.is_some() && area.abs() <= exterior_bound,
                (false, true) => true,
                (false, false) => hole_bound.is_some_and(|bound| area.abs() <= bound),
            };
            if valid {
                kept.push(pl);
            } else {
                dropped += 1;
                tracing::debug!(
                    distance,
                    input_exterior_mm2 = self.exterior_area,
                    output_mm2 = area,
                    output_verts = pl.vertex_count(),
                    "offset: cavalier_contours gave an inverted or grown loop \
                     (G-RINGCAP)"
                );
            }
        }
        if dropped > 0 {
            let merged = OffsetFailure::merge(
                failure.take(),
                Some(OffsetFailure::LibraryFailure {
                    assertion: INVERTED_OFFSET_LOOP.to_owned(),
                }),
            );
            *failure = merged;
        }
        kept
    }
}

/// Test door: force the loss of an offset loop (G-RINGDROP). No known input
/// loses a loop on each attempt, so a test cannot get one from geometry.
///
/// The state is per thread, and it exists only under `cfg(test)` or
/// `test-support`.
#[cfg(any(test, feature = "test-support"))]
pub mod offset_fault {
    use std::cell::Cell;

    /// What a faulted closed offset does.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Fault {
        /// Each attempt loses its loops.
        LoseEachAttempt,
        /// The first attempt loses its loops. A retry gives loops at half
        /// the offset distance: a correct orientation and a larger area.
        RetryTooNear,
    }

    /// The assertion text of a forced loss.
    pub const FORCED: &str = "a test forced the loss of this loop";

    thread_local! {
        /// The fault, and the closed offsets that still run before it.
        static ARMED: Cell<Option<(Fault, usize)>> = const { Cell::new(None) };
        /// The fault of the closed offset that runs now.
        static NOW: Cell<Option<Fault>> = const { Cell::new(None) };
    }

    /// Run `body` with `fault` on closed offset number `after` (from 0) and on
    /// each later one of this thread.
    pub fn with<T>(fault: Fault, after: usize, body: impl FnOnce() -> T) -> T {
        ARMED.set(Some((fault, after)));
        let out = body();
        ARMED.set(None);
        NOW.set(None);
        out
    }

    pub(super) fn count_offset() {
        match ARMED.get() {
            Some((fault, 0)) => NOW.set(Some(fault)),
            Some((fault, left)) => ARMED.set(Some((fault, left - 1))),
            None => {}
        }
    }

    /// The distance that the attempt uses, or `None` when it loses its loops.
    pub(super) fn attempt_distance(distance: f64, slice_join_eps_mm: f64) -> Option<f64> {
        let first = slice_join_eps_mm <= super::SLICE_JOIN_EPS_MM;
        match NOW.get() {
            None => Some(distance),
            Some(Fault::LoseEachAttempt) => None,
            Some(Fault::RetryTooNear) => (!first).then_some(distance / 2.0),
        }
    }
}

/// Units of cavalier per mm in a closed offset (G-RINGDROP).
///
/// The cause is in `cavalier_contours` 0.7.0, `core::math::line_line_intr`:
/// `if !v_pdot_u.fuzzy_eq_zero_eps(eps)`. It compares the CROSS PRODUCT of
/// two segment vectors (an area) with `pos_equal_eps` (a length, here
/// [`PLINE_POS_EQUAL_EPS`]). Below that limit, `e`, two segments are
/// "parallel". This has two effects:
///
/// - A crossing of two short segments comes back as an overlap, or as an end
///   of a segment, and not as the crossing point. The slices are then cut
///   away from the crossing, and the loop can stay open.
/// - `line_line_join` takes an almost straight joint as a turn of 180
///   degrees, and puts a half circle there. For two segments of length `s`
///   that turn by `t`, at the offset distance `d`, that needs `s² t < e` and
///   `s d t² / 2 >= e`. Both hold for some `t` only when `2 s³ < e d`.
///
/// The offset runs in units of `1 / K` mm, `K = OFFSET_UNITS_PER_MM`, so the
/// limit is `e = 1e-5 / K²` mm². The door must handle a segment as short as
/// the smallest sample deviation of this module, `s` =
/// [`FlattenPolicy::MIN_DEVIATION_MM`] = 0.001 mm. The largest offset step is
/// one tool diameter, and the tool editor stops at 100 mm
/// (`ToolDimension::Diameter`, `ui_range`). `2 s³ >= e d` then gives
/// `K >= 707`, and `e` = 9.5e-12 mm². `K` is the next power of two, because a
/// multiply by a power of two is exact in `f64`: a decision of cavalier that
/// reads no epsilon keeps its result.
///
/// The tests `offset_units_follow_from_the_shortest_segment` and
/// `cavalier_compares_a_cross_product_with_a_length` hold this. A library
/// upgrade that changes the condition makes the second one fail.
const OFFSET_UNITS_PER_MM: f64 = 1024.0;

/// How much nearer than the offset distance cavalier accepts a loop (mm):
/// its own `PlineOffsetOptions::default().offset_dist_eps`.
const OFFSET_DIST_EPS_MM: f64 = 1e-4;

/// The end-to-start gap (mm) over which cavalier does not join two slices:
/// its own `PlineOffsetOptions::default().slice_join_eps`.
const SLICE_JOIN_EPS_MM: f64 = 1e-4;

/// The slice join limits (mm) of the retries of [`offset_loops`], in order.
/// A slice can fold back by up to [`OFFSET_DIST_EPS_MM`] at an end, and the
/// gap to the next slice is then over [`SLICE_JOIN_EPS_MM`]. Both limits are
/// deviations that this module accepts on a ring already.
const RETRY_JOIN_EPS_MM: [f64; 2] = [
    FlattenPolicy::MIN_DEVIATION_MM,
    FlattenPolicy::UNTOLERANCED_MM,
];

/// The assertion text of [`OffsetFailure::LibraryFailure`] when the loops of
/// an offset hold less area than the offset of the input can have.
const MISSING_OFFSET_LOOP: &str = "parallel_offset gave less area than the offset of its input \
     has (a loop is missing from the output); the missing loop is a collapse";

/// Which closed offset door calls [`offset_loops`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum OffsetDoor {
    /// [`offset_polygon`]: the vertices of the input are sample points for
    /// some consumers (see [`cleaned_flat_ring`]), so the output keeps the
    /// redundant ones.
    SingleShot,
    /// [`RingGroup::offset`]: [`FlattenPolicy`] sets the samples again, so
    /// the redundant vertices leave the output.
    Cascade,
}

/// The largest move (mm) of an outline when `remove_redundant` takes out one
/// vertex. It takes a vertex out when the triangle with its two neighbours
/// has a cross product under `PLINE_POS_EQUAL_EPS`, and the travel does not
/// reverse. The height is the cross product over the base. The base of a
/// turn of 90 degrees or less is at least `sqrt(2 · cross product)`, for two
/// equal sides. So the height is at most `sqrt(PLINE_POS_EQUAL_EPS / 2)`.
fn redundant_vertex_move_mm() -> f64 {
    (PLINE_POS_EQUAL_EPS / 2.0).sqrt()
}

/// Take the redundant vertices out of an input ring. A ring that would
/// reduce to less than a triangle stays as it is.
fn cleaned_input_ring(pl: &Polyline<f64>) -> Polyline<f64> {
    match remove_redundant_contained(pl, PLINE_POS_EQUAL_EPS) {
        RedundantOutcome::Reduced(reduced) if reduced.vertex_count() >= 3 => reduced,
        RedundantOutcome::Reduced(_)
        | RedundantOutcome::Unchanged
        | RedundantOutcome::Collapsed { .. } => pl.clone(),
    }
}

/// The one call of cavalier's closed `parallel_offset`: the output loops as
/// `(boundaries, holes)` by orientation. It runs in units of
/// `1 / OFFSET_UNITS_PER_MM` mm. The two length limits scale with the units.
/// `pos_equal_eps` does not: cavalier checks its slices against fixed limits
/// (`PlineViewData::VALIDATION_EPS`) that a larger value breaks, and the
/// smaller limit is the correction.
fn cavalier_offset(
    exterior: &Polyline<f64>,
    holes: &[Polyline<f64>],
    distance: f64,
    slice_join_eps_mm: f64,
) -> (Vec<Polyline<f64>>, Vec<Polyline<f64>>) {
    use cavalier_contours::polyline::PlineOffsetOptions;
    use cavalier_contours::shape_algorithms::{Shape, ShapeOffsetOptions};

    let scaled = |pl: &Polyline<f64>| {
        let mut pl = pl.clone();
        pl.scale_mut(OFFSET_UNITS_PER_MM);
        pl
    };
    let in_mm = |mut pl: Polyline<f64>| {
        pl.scale_mut(1.0 / OFFSET_UNITS_PER_MM);
        pl
    };
    let distance = distance * OFFSET_UNITS_PER_MM;
    let slice_join_eps = slice_join_eps_mm * OFFSET_UNITS_PER_MM;
    let offset_dist_eps = OFFSET_DIST_EPS_MM * OFFSET_UNITS_PER_MM;
    if holes.is_empty() {
        let options = PlineOffsetOptions {
            aabb_index: None,
            handle_self_intersects: false,
            pos_equal_eps: PLINE_POS_EQUAL_EPS,
            slice_join_eps,
            offset_dist_eps,
        };
        let loops = scaled(exterior).parallel_offset_opt(distance, &options);
        (loops.into_iter().map(in_mm).collect(), Vec::new())
    } else {
        let shape = Shape::from_plines(std::iter::once(exterior).chain(holes).map(scaled));
        let result = shape.parallel_offset(
            distance,
            ShapeOffsetOptions {
                pos_equal_eps: PLINE_POS_EQUAL_EPS,
                offset_dist_eps,
                slice_join_eps,
            },
        );
        (
            result
                .ccw_plines
                .into_iter()
                .map(|ip| in_mm(ip.polyline))
                .collect(),
            result
                .cw_plines
                .into_iter()
                .map(|ip| in_mm(ip.polyline))
                .collect(),
        )
    }
}

/// THE closed offset (G-RINGDROP). Both closed offset doors
/// (`offset_polygon_inner` and [`RingGroup::offset`]) call it, so each
/// consumer gets the same loops and the same recovery.
///
/// 1. One attempt, checked by [`offset_attempt`]. A clean attempt returns.
/// 2. An attempt that loses a loop gets a retry on the cleaned input for
///    each limit of [`RETRY_JOIN_EPS_MM`]. A retry returns only when it
///    loses no loop AND each of its loops passes [`loops_lie_at_distance`].
/// 3. With no good retry the valid loops of the first attempt return, with
///    the failure. The lost loop is a collapse, and it is reported.
///
/// A cascade reads "no loop" as its end, so one lost ring left the middle
/// of a pocket uncut (`tests/a_pocket_clears_its_core_on_a_dense_outline.rs`).
fn offset_loops(
    exterior: &Polyline<f64>,
    holes: &[Polyline<f64>],
    distance: f64,
    door: OffsetDoor,
) -> (Vec<RingGroup>, Option<OffsetFailure>) {
    #[cfg(any(test, feature = "test-support"))]
    offset_fault::count_offset();
    let input = OffsetInput::of(exterior, holes);
    let first = offset_attempt(&input, exterior, holes, distance, SLICE_JOIN_EPS_MM, door);
    let (groups, Some(failure)) = first else {
        return first;
    };
    if input.exterior_area.is_finite() && distance.is_finite() {
        let clean_exterior = cleaned_input_ring(exterior);
        let clean_holes: Vec<_> = holes.iter().map(cleaned_input_ring).collect();
        for join_eps_mm in RETRY_JOIN_EPS_MM {
            let (retried, lost) = offset_attempt(
                &input,
                &clean_exterior,
                &clean_holes,
                distance,
                join_eps_mm,
                door,
            );
            if lost.is_none() && loops_lie_at_distance(&input, exterior, holes, distance, &retried)
            {
                tracing::debug!(
                    distance,
                    join_eps_mm,
                    input_exterior_mm2 = input.exterior_area,
                    first_failure = %failure.describe(),
                    "offset: a retry recovered the lost loop (G-RINGDROP)"
                );
                return (retried, None);
            }
        }
    }
    tracing::warn!(
        distance,
        input_exterior_mm2 = input.exterior_area,
        exterior_verts = exterior.vertex_count(),
        holes = holes.len(),
        kept = groups.len(),
        failure = %failure.describe(),
        "offset: cavalier_contours lost a loop and no retry recovered it; dropping it as a \
         collapsed loop (G-RINGCAP)"
    );
    (groups, Some(failure))
}

/// One attempt of [`offset_loops`]: the offset, the orientation rule, the
/// tidy of the cascade door, the hole pairing and the area bound. The
/// failure is `Some` when the attempt lost a loop.
///
/// A panic of cavalier is contained here (R1), so a retry can follow it.
fn offset_attempt(
    input: &OffsetInput,
    exterior: &Polyline<f64>,
    holes: &[Polyline<f64>],
    distance: f64,
    slice_join_eps_mm: f64,
    door: OffsetDoor,
) -> (Vec<RingGroup>, Option<OffsetFailure>) {
    #[cfg(any(test, feature = "test-support"))]
    let Some(distance) = offset_fault::attempt_distance(distance, slice_join_eps_mm) else {
        return (
            Vec::new(),
            Some(OffsetFailure::LibraryFailure {
                assertion: offset_fault::FORCED.to_owned(),
            }),
        );
    };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cavalier_offset(exterior, holes, distance, slice_join_eps_mm)
    }));
    let (boundaries, hole_loops) = match caught {
        Ok(loops) => loops,
        Err(payload) => {
            let assertion = crate::util::panic_message::panic_payload_message(payload.as_ref());
            return (
                Vec::new(),
                Some(OffsetFailure::LibraryFailure { assertion }),
            );
        }
    };
    let mut failure: Option<OffsetFailure> = None;
    let mut boundaries = input.keep_valid_loops(distance, boundaries, &mut failure);
    let mut hole_loops = input.keep_valid_loops(distance, hole_loops, &mut failure);
    // The containment flatten of the hole pairing answers only "is this hole
    // inside that boundary"; it is never emitted. The cascade takes the
    // coarse one for speed.
    let containment = match door {
        OffsetDoor::SingleShot => FlattenPolicy::untoleranced(),
        OffsetDoor::Cascade => {
            // The lossless companion, in the ARC domain (`tidy_offset_ring`),
            // which is also where a ring that COLLAPSES gets its answer
            // (G-UNIFIEDCRASH).
            boundaries = boundaries
                .into_iter()
                .filter_map(|pl| tidy_offset_ring(pl, &mut failure))
                .collect();
            hole_loops = hole_loops
                .into_iter()
                .filter_map(|pl| tidy_offset_ring(pl, &mut failure))
                .collect();
            FlattenPolicy {
                max_deviation_mm: FlattenPolicy::MAX_DEVIATION_MM,
                max_segment_mm: None,
            }
        }
    };
    let groups = pair_offset_holes(boundaries, hole_loops, containment, &mut failure);
    if failure.is_none() && input.misses_area(distance, &groups) {
        failure = Some(OffsetFailure::LibraryFailure {
            assertion: MISSING_OFFSET_LOOP.to_owned(),
        });
    }
    (groups, failure)
}

/// The geometry check of a retry: each loop lies at the offset distance from
/// the ORIGINAL input, on the correct side.
///
/// The check reads each vertex, and the middle of each segment longer than
/// the longest gap that a join closes. The offset of a region is the set of
/// points at `|distance|` from its boundary, so the check is two-sided. The
/// tolerance is the sum of the three moves between the input and the loop:
///
/// - [`OFFSET_DIST_EPS_MM`]: cavalier accepts a loop that much nearer;
/// - [`redundant_vertex_move_mm`]: the retry offsets the cleaned input;
/// - [`FlattenPolicy::MIN_DEVIATION_MM`]: the distance field reads chords in
///   place of the arcs of the input.
fn loops_lie_at_distance(
    input: &OffsetInput,
    exterior: &Polyline<f64>,
    holes: &[Polyline<f64>],
    distance: f64,
    groups: &[RingGroup],
) -> bool {
    let fine = FlattenPolicy {
        max_deviation_mm: FlattenPolicy::MIN_DEVIATION_MM,
        max_segment_mm: None,
    };
    let ring = |pl: &Polyline<f64>| -> Vec<P2> {
        flatten_arcs(pl, fine)
            .unwrap_or_else(|| pl.clone())
            .iter_vertexes()
            .map(|v| P2::new(v.x, v.y))
            .collect()
    };
    let region = Polygon2::with_holes(ring(exterior), holes.iter().map(ring).collect());
    let field = crate::geometry::edge_distance::EdgeDistanceField::from_polygon(&region);
    let tolerance =
        OFFSET_DIST_EPS_MM + redundant_vertex_move_mm() + FlattenPolicy::MIN_DEVIATION_MM;
    let inward = input.shrinks(distance);
    let holds = |p: P2| {
        (field.distance(&p) - distance.abs()).abs() <= tolerance
            && region.contains_point(&p) == inward
    };
    groups
        .iter()
        .flat_map(|g| std::iter::once(&g.boundary).chain(&g.holes))
        .all(|pl| {
            pl.iter_segments().all(|(a, b)| {
                let long = (b.x - a.x).hypot(b.y - a.y) > FlattenPolicy::UNTOLERANCED_MM;
                let middle = cavalier_contours::polyline::seg_midpoint(a, b);
                holds(P2::new(a.x, a.y)) && (!long || holds(P2::new(middle.x, middle.y)))
            })
        })
}

/// cavalier's own lossless cleanup, applied to a CHORD-FLATTENED ring.
///
/// **Reachable only from the offset CASCADE ([`OffsetRingSet`]), never from
/// the single-shot [`offset_polygon`] — wave 14, and the reason is a
/// measurement.** Checkpoint D's ruling was for this cleanup to land
/// "everywhere as the lossless companion". It cannot: `remove_redundant` is
/// lossless with respect to the SHAPE, and several consumers are not using
/// the polygon as a shape. `scallop` seeds its cascade with a rectangle
/// sampled at the flat-ground stepover and lifts every vertex with a
/// drop-cutter query; `project_curve` and `trace` project vertices onto a
/// mesh the same way. Every intermediate point on those straight runs is
/// correctly identified as carrying no geometry — and it carries all of the
/// sampling. Dropped into the shared wrapper, this turned a four-island
/// scallop pass into an EMPTY toolpath, because the four surviving corners
/// all sat off the part (`capability_link_moves_safety`).
///
/// Inside the cascade it is safe, because [`FlattenPolicy`] re-establishes
/// the sampling density explicitly on the way out — a stated contract instead
/// of an inherited accident. That pairing is the whole point.
///
/// `remove_redundant`
/// drops a vertex only when it is a repeat position within `pos_equal_eps` or
/// when the triangle it forms with its neighbours has area under
/// `pos_equal_eps` *and* the direction of travel does not reverse — so the
/// worst deviation it can introduce is `2 · eps / base`, i.e. sub-micron on
/// any segment longer than 20 µm and sub-nanometre on a 50 mm one. Nothing
/// moves; debris leaves.
///
/// It is applied here on a **bulge-free** copy on purpose. Run on a polyline
/// that still carries arcs, `remove_redundant` also merges two co-radial,
/// co-centred arc segments into one — lossless in the ARC domain (that is the
/// shrink [`OffsetRingSet`] is built on) but *not* in the flattened one,
/// because the merged arc is then replaced by one long chord instead of two
/// short ones. The domain the cleanup runs in has to match the domain the
/// result is consumed in, and `offset_polygon`'s consumers get flat rings.
fn cleaned_flat_ring(pline: &Polyline<f64>) -> Vec<P2> {
    let raw: Vec<P2> = pline.iter_vertexes().map(|v| P2::new(v.x, v.y)).collect();
    let mut flat = Polyline::with_capacity(pline.vertex_count(), true);
    for p in &raw {
        flat.add(p.x, p.y, 0.0);
    }
    let cleaned = match remove_redundant_contained(&flat, PLINE_POS_EQUAL_EPS) {
        // `Unchanged` means nothing was redundant — the common case, and the
        // reason single-shot consumers see byte-identical output.
        RedundantOutcome::Unchanged => return raw,
        // A ring that reduces to a point is the `vertex_count() < 3` arm
        // below reached by a different road; it gets the same answer.
        RedundantOutcome::Collapsed { .. } => return raw,
        RedundantOutcome::Reduced(cleaned) => cleaned,
    };
    if cleaned.vertex_count() < 3 {
        // A ring that only survives as a sliver keeps its raw form; the
        // callers' own `len() < 3` guards decide what to do with it.
        return raw;
    }
    cleaned.iter_vertexes().map(|v| P2::new(v.x, v.y)).collect()
}

/// The offset itself, minus the panic containment.
///
/// `Err` is this module's own refusal — the guards that were previously
/// bare `return Vec::new()`s indistinguishable from a collapse — or an arc
/// join that cavalier cannot flatten. `Ok((vec![], None))` is a genuine
/// collapse and stays that way. The `Some` of an `Ok` is a loop that
/// [`OffsetInput::keep_valid_loops`] dropped (G-RINGCAP); the other loops
/// stay.
///
/// # The arc joins (P6.0, design D-C)
///
/// Cavalier joins two offset edges with an arc. Every ring of the result,
/// boundary and hole, goes through [`flatten_arcs`] with
/// [`FlattenPolicy::untoleranced`]: the points sit ON each arc, so a chord
/// lies inside its arc by at most `FlattenPolicy::UNTOLERANCED_MM`
/// (0.010 mm). The chord always falls on the input side of the true offset.
/// Before P6.0 the offset kept only the two end points of each arc, and the
/// tool centre cut `r (1 - cos(theta / 2))` into the corner: 0.879 mm for
/// r = 3 at 90 degrees (`an_offset_never_cuts_inside_its_corner_p6_0`). A
/// ring with no arc keeps its vertices bit for bit.
fn offset_polygon_inner(
    polygon: &Polygon2,
    distance: f64,
) -> Result<(Vec<Polygon2>, Option<OffsetFailure>), OffsetFailure> {
    let rejected = |reason| OffsetFailure::RejectedInput { reason };
    let policy = FlattenPolicy::untoleranced();
    let flat = |pline: &Polyline<f64>| {
        flatten_arcs(pline, policy)
            .map(|flat| {
                flat.iter_vertexes()
                    .map(|v| P2::new(v.x, v.y))
                    .collect::<Vec<P2>>()
            })
            .ok_or_else(|| OffsetFailure::LibraryFailure {
                assertion: ARC_FLATTEN_FAILURE.to_owned(),
            })
    };
    if polygon.exterior.len() < 3 {
        return Err(rejected(OffsetRejection::ExteriorBelowTriangle));
    }

    let exterior = dedupe_pline(polygon.exterior_to_pline());
    if exterior.vertex_count() < 3 {
        return Err(rejected(OffsetRejection::ExteriorDegenerateAfterDedupe));
    }
    let holes: Vec<Polyline<f64>> = polygon
        .holes
        .iter()
        .map(|hole| {
            let mut hole_pline = Polyline::with_capacity(hole.len(), true);
            for p in hole {
                hole_pline.add(p.x, p.y, 0.0);
            }
            dedupe_pline(hole_pline)
        })
        // A hole that dedupes below a triangle is pure noise.
        .filter(|hole| hole.vertex_count() >= 3)
        .collect();
    let (groups, dropped) = offset_loops(&exterior, &holes, distance, OffsetDoor::SingleShot);
    let polygons = groups
        .iter()
        .map(|g| {
            let mut polygon = Polygon2::new(flat(&g.boundary)?);
            polygon.holes = g.holes.iter().map(&flat).collect::<Result<_, _>>()?;
            Ok(polygon)
        })
        .collect::<Result<Vec<Polygon2>, OffsetFailure>>()?;
    Ok((polygons, dropped))
}

/// The offset of an OPEN path by `distance` to one side (P6.2).
///
/// Sign: `distance > 0` is to the LEFT of the drawn direction (the first
/// point to the last), `distance < 0` to the right. This is the sign of
/// cavalier's `parallel_offset` (positive = left of the segment tangent),
/// and of [`offset_polygon`] on a CCW ring, where left is inward.
///
/// The result is the open pieces of the offset, each a
/// [`Polygon2::open_path`] in the drawn direction, in the order cavalier
/// stitches them. Cavalier removes every raw offset segment that comes
/// nearer than `|distance|` to the input, and the circles at the two input
/// ends trim the raw offset. So no piece comes nearer than `|distance|`
/// to the path (less the flatten budget, below), and no piece goes past
/// the normal at either end. A bend tighter than `|distance|` on the
/// offset side removes the offset there, and the offset splits into
/// several pieces. The material in the bend stays.
///
/// The arc joins go through [`flatten_arcs`] with
/// [`FlattenPolicy::untoleranced`], as in [`offset_polygon`] (P6.0): each
/// point sits ON its arc, and a chord lies at most
/// `FlattenPolicy::UNTOLERANCED_MM` inside it.
///
/// The failure channel is that of [`offset_polygon_reported`]. A closed
/// polygon, a path below two points and a path that dedupes below two
/// points are a [`OffsetFailure::RejectedInput`]. A contained cavalier
/// panic (the R1 assertion text names the open-polyline branch) and an arc
/// that cannot flatten are a [`OffsetFailure::LibraryFailure`]. An empty
/// result with no failure is a collapse: every raw offset segment came
/// nearer than `|distance|` to the path.
#[must_use]
pub fn offset_open_path_reported(
    path: &Polygon2,
    distance: f64,
) -> (Vec<Polygon2>, Option<OffsetFailure>) {
    let rejected = |reason| (Vec::new(), Some(OffsetFailure::RejectedInput { reason }));
    if path.closed {
        return rejected(OffsetRejection::ClosedInputToOpenOffset);
    }
    if path.exterior.len() < 2 {
        return rejected(OffsetRejection::PathBelowTwoPoints);
    }
    let pline = dedupe_pline(path.path_to_pline());
    if pline.vertex_count() < 2 {
        return rejected(OffsetRejection::PathDegenerateAfterDedupe);
    }
    // The same containment as `offset_one`: a cavalier panic is a reported
    // failure, never a silent empty pass.
    let raw = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pline.parallel_offset(distance)
    })) {
        Ok(raw) => raw,
        Err(payload) => {
            let assertion = crate::util::panic_message::panic_payload_message(payload.as_ref());
            tracing::warn!(
                distance,
                path_verts = path.exterior.len(),
                assertion = %assertion,
                "offset_open_path: cavalier_contours panicked; the path gives no offset"
            );
            return (
                Vec::new(),
                Some(OffsetFailure::LibraryFailure { assertion }),
            );
        }
    };
    let policy = FlattenPolicy::untoleranced();
    let mut pieces = Vec::with_capacity(raw.len());
    for pl in &raw {
        let Some(flat) = flatten_arcs(pl, policy) else {
            return (
                Vec::new(),
                Some(OffsetFailure::LibraryFailure {
                    assertion: ARC_FLATTEN_FAILURE.to_owned(),
                }),
            );
        };
        let points: Vec<P2> = flat.iter_vertexes().map(|v| P2::new(v.x, v.y)).collect();
        if points.len() >= 2 {
            pieces.push(Polygon2::open_path(points));
        }
    }
    (pieces, None)
}

/// **M5 research candidate (c): lossless cleanup.** Drop vertices that carry
/// no geometry — a position within `pos_eps` of the previous kept vertex, or
/// a perpendicular deviation under `deviation_tol` from the chord through its
/// neighbours.
///
/// The deviation rule is LOCAL (measured against the last kept vertex), so
/// error can in principle accumulate along a chain of removals; it is meant
/// to be called with `deviation_tol` at or near zero, where "no geometry"
/// is literal. For a bounded-error reduction use [`simplify_bounded`], whose
/// error is bounded against the whole input chain by construction.
///
/// Returns `None` when the exterior cannot keep three vertices. Holes that
/// collapse are dropped individually. **No production path calls this**; it
/// exists so M5's candidate comparison and the scallop research seam measure
/// one implementation rather than two.
#[must_use]
pub fn cleanup_collinear(polygon: &Polygon2, pos_eps: f64, deviation_tol: f64) -> Option<Polygon2> {
    let exterior = cleanup_ring(&polygon.exterior, pos_eps, deviation_tol)?;
    let holes: Vec<Vec<P2>> = polygon
        .holes
        .iter()
        .filter_map(|h| cleanup_ring(h, pos_eps, deviation_tol))
        .collect();
    let mut out = Polygon2::new(exterior);
    out.holes = holes;
    out.closed = polygon.closed;
    Some(out)
}

fn cleanup_ring(ring: &[P2], pos_eps: f64, deviation_tol: f64) -> Option<Vec<P2>> {
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let mut out: Vec<P2> = Vec::with_capacity(n);
    for i in 0..n {
        #[expect(
            clippy::indexing_slicing,
            reason = "`i < n` and the modulo keeps `next` in range."
        )]
        let (cur, next) = (ring[i], ring[(i + 1) % n]);
        let prev = *out.last().unwrap_or_else(|| {
            #[expect(clippy::indexing_slicing, reason = "`n >= 3` checked above.")]
            &ring[n - 1]
        });
        if (cur.x - prev.x).hypot(cur.y - prev.y) <= pos_eps {
            continue;
        }
        if point_segment_distance_sq(&cur, &prev, &next) <= deviation_tol * deviation_tol {
            continue;
        }
        out.push(cur);
    }
    (out.len() >= 3).then_some(out)
}

/// **M5 research candidate (b): tolerance-bounded, topology-preserving
/// simplification.** Ramer–Douglas–Peucker on each closed ring, with the
/// deviation of every dropped vertex bounded by `tol` against the retained
/// chain — not against its immediate neighbours.
///
/// Topology guards, in order: a ring that cannot keep three vertices is kept
/// UNSIMPLIFIED rather than dropped; a result that self-intersects is
/// discarded and the input returned. Winding is preserved because RDP only
/// removes vertices and never reorders them.
///
/// **No production path calls this** — see [`cleanup_collinear`].
#[must_use]
pub fn simplify_bounded(polygon: &Polygon2, tol: f64) -> Option<Polygon2> {
    if tol <= 0.0 {
        return Some(polygon.clone());
    }
    let exterior = simplify_closed_ring(&polygon.exterior, tol);
    let holes: Vec<Vec<P2>> = polygon
        .holes
        .iter()
        .map(|h| simplify_closed_ring(h, tol))
        .collect();
    let mut out = Polygon2::new(exterior);
    out.holes = holes;
    out.closed = polygon.closed;
    if out.exterior.len() < 3 {
        return Some(polygon.clone());
    }
    if out.has_self_intersection() && !polygon.has_self_intersection() {
        // Simplification invented a crossing the input did not have. Bail
        // out rather than hand a broken ring to the next offset.
        return Some(polygon.clone());
    }
    Some(out)
}

/// RDP over a closed ring: split at vertex 0 and the vertex farthest from it
/// (two anchors that are always on the simplified hull), simplify the two
/// open chains, and stitch.
fn simplify_closed_ring(ring: &[P2], tol: f64) -> Vec<P2> {
    let n = ring.len();
    if n < 5 {
        return ring.to_vec();
    }
    #[expect(clippy::indexing_slicing, reason = "`n >= 5`.")]
    let head = ring[0];
    let far = (1..n)
        .max_by(|a, b| {
            #[expect(clippy::indexing_slicing, reason = "indices come from `1..n`.")]
            let (pa, pb) = (ring[*a], ring[*b]);
            (pa.x - head.x)
                .hypot(pa.y - head.y)
                .total_cmp(&(pb.x - head.x).hypot(pb.y - head.y))
        })
        .unwrap_or(n / 2);

    #[expect(clippy::indexing_slicing, reason = "`far` is in `1..n`.")]
    let first: Vec<P2> = ring[0..=far].to_vec();
    #[expect(clippy::indexing_slicing, reason = "`far` is in `1..n`.")]
    let mut second: Vec<P2> = ring[far..n].to_vec();
    second.push(head);

    let mut out = rdp(&first, tol);
    let mut tail = rdp(&second, tol);
    // Both chains share their endpoints; drop the duplicates.
    out.pop();
    tail.pop();
    out.extend(tail);
    if out.len() < 3 { ring.to_vec() } else { out }
}

fn rdp(chain: &[P2], tol: f64) -> Vec<P2> {
    let n = chain.len();
    if n < 3 {
        return chain.to_vec();
    }
    #[expect(clippy::indexing_slicing, reason = "`n >= 3`.")]
    let (a, b) = (chain[0], chain[n - 1]);
    let mut worst = 0.0_f64;
    let mut worst_i = 0usize;
    for (i, p) in chain.iter().enumerate().take(n - 1).skip(1) {
        let d = point_segment_distance_sq(p, &a, &b);
        if d > worst {
            worst = d;
            worst_i = i;
        }
    }
    if worst_i == 0 || worst <= tol * tol {
        return vec![a, b];
    }
    #[expect(clippy::indexing_slicing, reason = "`0 < worst_i < n - 1`.")]
    let left = rdp(&chain[0..=worst_i], tol);
    #[expect(clippy::indexing_slicing, reason = "`0 < worst_i < n - 1`.")]
    let right = rdp(&chain[worst_i..n], tol);
    let mut out = left;
    out.pop();
    out.extend(right);
    out
}

// ===========================================================================
// The arc-carrying offset cascade — M5 / Checkpoint D, 2026-08-03
// ===========================================================================

/// How an offset ring stops being arcs and starts being straight feed moves.
///
/// **There is exactly one of these in the workspace, and this is it.** The
/// defect Checkpoint D closed was not that flattening happens — a toolpath is
/// polylines in the end — but that it happened *between* every pair of
/// offsets, unbounded and un-named. The old `Polygon2::from_pline` (deleted
/// in P6.0) discarded each
/// arc join's bulge and kept its two endpoints, so a join of turn angle `θ`
/// at offset radius `r` cuts the corner by its sagitta `r·(1 − cos(θ/2))`:
/// **29% of the offset distance at a 90° join**, and then the two shallower
/// corners it leaves behind each arc-join on the next pass. Measured 1:1
/// (added vertices == arc-join segments) and exactly doubling, on every
/// concave fixture (`CHECKPOINT_D_EVIDENCE.md` §3–§5).
///
/// A cascade that carries arcs and flattens ONCE, here, reads **0.0 µm** off
/// the tolerance-free erosion oracle and *shrinks* 1.4%/ring instead of
/// growing 35%/ring (§6, §7).
///
/// P6.0 (design D-C): the single-shot [`offset_polygon`] flattens its arc
/// joins with this policy too ([`FlattenPolicy::untoleranced`]). Before it,
/// a Profile Outside cut 0.29 r into each 90° corner of the part.
///
/// # Where the number comes from
///
/// The tolerance is a share of the calling operation's own chord tolerance —
/// the one the operator set — and never a second, competing dial. On a 3D
/// finishing op the emitted ring is then chord-refined against the surface
/// (`scallop::refine_chord`), which accepts at
/// `CHORD_REFINE_ACCEPT_FRACTION = 0.70` of that same tolerance and leaves
/// the remaining 30% as headroom for the probe-vs-true-worst gap M4 measured
/// at ~35% of the tolerance. Arc flattening is an error in XY, independent of
/// that Z error, so it is budgeted at `Self::CHORD_TOLERANCE_SHARE` = 10%:
/// small enough that the composed worst case stays inside the operator's
/// number, large enough that the emitted chords stay longer than
/// `scallop::CHORD_REFINE_MIN_SPLIT_MM` on any arc a stepover-sized offset
/// can produce (chord ≈ `2·√(2·r·tol)`, i.e. 0.13 mm at r = 0.2 mm and a
/// 10 µm budget).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlattenPolicy {
    max_deviation_mm: f64,
    /// See [`FlattenPolicy::with_max_segment`]. `None` = no sampling bound,
    /// which is right for a consumer that treats the ring purely as a shape.
    max_segment_mm: Option<f64>,
}

impl FlattenPolicy {
    /// Share of the calling operation's chord tolerance the XY flattening is
    /// allowed to consume. See the type doc for the derivation.
    pub(crate) const CHORD_TOLERANCE_SHARE: f64 = 0.10;

    /// Floor (mm). Ten times `toolpath::MIN_EMITTED_SEGMENT_MM`, the coarsest
    /// shipped post's coordinate quantum — below this the flattening is
    /// asking for precision the G-code cannot carry, and pays for it in
    /// vertices.
    pub(crate) const MIN_DEVIATION_MM: f64 = 0.001;

    /// Ceiling (mm). A very loose operation tolerance must not buy a visibly
    /// faceted wall; 50 µm is half the finest finishing tolerance in this
    /// workspace and a third of `CHORD_REFINE_MIN_SEG_MM`'s reference pitch.
    pub const MAX_DEVIATION_MM: f64 = 0.050;

    /// What a consumer with no stated chord tolerance gets — 2.5D clearing
    /// (pocket) has a stepover and a tool radius but no tolerance dial.
    ///
    /// 10 µm is 14× tighter than the corner cut that same path shipped
    /// before Checkpoint D (§8: 141 µm max, −60 µm systematic over-cut on a
    /// 12-vertex cross at a 0.5 mm stepover), and it is bounded, which the
    /// corner cut never was. The single-shot [`offset_polygon`] uses it too
    /// (P6.0): no point of its result lies more than this inside an arc join.
    pub const UNTOLERANCED_MM: f64 = 0.010;

    /// Derive the flatten budget from the operation's chord tolerance.
    #[must_use]
    pub fn from_chord_tolerance(chord_tolerance_mm: f64) -> Self {
        let raw = chord_tolerance_mm * Self::CHORD_TOLERANCE_SHARE;
        let clamped = if raw.is_finite() {
            raw.clamp(Self::MIN_DEVIATION_MM, Self::MAX_DEVIATION_MM)
        } else {
            Self::UNTOLERANCED_MM
        };
        Self {
            max_deviation_mm: clamped,
            max_segment_mm: None,
        }
    }

    /// The budget for a consumer that has no tolerance dial to derive from.
    #[must_use]
    pub const fn untoleranced() -> Self {
        Self {
            max_deviation_mm: Self::UNTOLERANCED_MM,
            max_segment_mm: None,
        }
    }

    /// Cap the length of any emitted segment, subdividing straight runs to
    /// suit — the SAMPLING half of the policy.
    ///
    /// **This exists because "flatten to a deviation tolerance" is only half
    /// of what a ring flattening decides, and wave 14 learned the other half
    /// the hard way.** A deviation budget puts points where the boundary
    /// CURVES and nowhere else, which is correct if the ring is only ever
    /// going to be a shape. It is wrong the moment a consumer treats the ring
    /// vertices as SAMPLE POSITIONS: `scallop` lifts every ring vertex with a
    /// drop-cutter query and asks a coverage mask whether that XY sits over
    /// real mesh, so a 50 mm straight run with two endpoints is two samples of
    /// a surface, not a straight cut. On a mesh of four disjoint islands both
    /// endpoints land off the part, the run-splitter discards the whole run,
    /// and the operation emits **nothing at all** — which is exactly what
    /// happened, and what `capability_link_moves_safety` caught.
    ///
    /// The same trap sits under the "lossless" cleanup: scallop seeds its
    /// cascade with a rectangle sampled at the flat-ground stepover, and
    /// `remove_redundant` correctly identifies every one of those intermediate
    /// points as carrying no geometry. It carries no geometry and all of the
    /// sampling. **Losslessness is a property of a MEASURE, and "the shape" is
    /// not the only measure a polygon is carrying.**
    ///
    /// So a consumer that samples through the ring states the density it needs
    /// here, in world units, and gets it — instead of inheriting it from
    /// whatever debris the offset primitive happened to leave behind.
    #[must_use]
    pub fn with_max_segment(self, max_segment_mm: f64) -> Self {
        Self {
            max_segment_mm: (max_segment_mm.is_finite() && max_segment_mm > 0.0)
                .then_some(max_segment_mm),
            ..self
        }
    }

    #[must_use]
    pub const fn max_deviation_mm(self) -> f64 {
        self.max_deviation_mm
    }

    #[must_use]
    pub const fn max_segment_mm(self) -> Option<f64> {
        self.max_segment_mm
    }

    /// Apply the SAMPLING half of this policy to a plain ring: split each
    /// edge longer than [`Self::max_segment_mm`] into equal pieces
    /// ([`subdivide_ring`]). With no sampling bound the ring stays as it is.
    ///
    /// This is the one owner of the ring sample bound. [`flatten_ring`]
    /// applies it to each offset ring, and the scallop cascade applies it
    /// to its seed ring (the region exterior and holes), which never goes
    /// through an offset (G-SEEDRING,
    /// `planning/territory_finish_2026-12-20/gouge_diagnosis_2026-12-20.md`).
    #[must_use]
    pub(crate) fn apply_sample_bound(self, ring: &[P2]) -> Vec<P2> {
        match self.max_segment_mm {
            Some(max) => subdivide_ring(ring, max),
            None => ring.to_vec(),
        }
    }
}

impl Default for FlattenPolicy {
    fn default() -> Self {
        Self::untoleranced()
    }
}

/// One offset boundary and the holes inside it, in cavalier's own
/// arc-carrying representation.
#[derive(Clone, Debug)]
struct RingGroup {
    boundary: Polyline<f64>,
    holes: Vec<Polyline<f64>>,
}

impl RingGroup {
    fn vertex_count(&self) -> usize {
        self.boundary.vertex_count()
            + self
                .holes
                .iter()
                .map(PlineSource::vertex_count)
                .sum::<usize>()
    }

    /// Offset this group once, through [`offset_loops`], the same function
    /// that `offset_polygon_inner` calls. The bulges survive, and the
    /// redundant vertices leave the output ([`OffsetDoor::Cascade`]).
    ///
    /// It carries the same failure channel as the single-shot door
    /// (Checkpoint C, Q1). `None` is a collapse; `Some` is a cause.
    fn offset(&self, distance: f64) -> (Vec<RingGroup>, Option<OffsetFailure>) {
        let boundary = dedupe_pline(self.boundary.clone());
        if boundary.vertex_count() < 3 {
            return (
                Vec::new(),
                Some(OffsetFailure::RejectedInput {
                    reason: OffsetRejection::ExteriorDegenerateAfterDedupe,
                }),
            );
        }
        let holes: Vec<Polyline<f64>> = self
            .holes
            .iter()
            .cloned()
            .map(dedupe_pline)
            .filter(|h| h.vertex_count() >= 3)
            .collect();

        offset_loops(&boundary, &holes, distance, OffsetDoor::Cascade)
    }

    /// Flatten to a `Polygon2` — the ONE place the arcs leave the cascade.
    fn to_polygon(&self, policy: FlattenPolicy) -> Polygon2 {
        let mut out = Polygon2::new(flatten_ring(&self.boundary, policy));
        out.holes = self
            .holes
            .iter()
            .map(|h| flatten_ring(h, policy))
            .filter(|h| h.len() >= 3)
            .collect();
        out
    }
}

/// The one flatten rule: replace each arc of `pline` with chords whose end
/// points sit ON the arc, at `policy`'s deviation budget.
///
/// Cavalier's `arcs_to_approx_lines` sets the sub-angle of each chord to
/// `2 acos(1 - e / r)`, so the sagitta of each chord is at most
/// `e = policy.max_deviation_mm()`: no point of a chord lies more than `e`
/// inside its arc. A vertex with no bulge stays bit for bit, and the ring
/// keeps its start vertex. An arc of radius below `e` becomes its chord,
/// which also lies within `e` of the arc.
///
/// `None` is cavalier's answer when it cannot count the chords of an arc
/// (a non-finite arc).
fn flatten_arcs(pline: &Polyline<f64>, policy: FlattenPolicy) -> Option<Polyline<f64>> {
    pline.arcs_to_approx_lines(policy.max_deviation_mm())
}

/// The assertion text of [`OffsetFailure::LibraryFailure`] when
/// [`flatten_arcs`] gives no polyline for a single-shot offset. The offset
/// then gives nothing: it never falls back to the chord (P6.0).
const ARC_FLATTEN_FAILURE: &str =
    "arcs_to_approx_lines could not flatten an arc join of the offset (a non-finite arc)";

/// Tessellate one polyline's arcs at `policy`'s deviation budget, clean the
/// result losslessly, and then subdivide any run longer than the policy's
/// sampling bound.
///
/// Order matters: the lossless cleanup runs BEFORE the subdivision, so it
/// removes cavalier's debris rather than the points the sampling bound just
/// asked for.
fn flatten_ring(pline: &Polyline<f64>, policy: FlattenPolicy) -> Vec<P2> {
    let flat = flatten_arcs(pline, policy).unwrap_or_else(|| pline.clone());
    let ring = cleaned_flat_ring(&flat);
    policy.apply_sample_bound(&ring)
}

/// Split every closed-ring edge longer than `max_segment_mm` into equal
/// pieces. Adds points ON the existing edges only — the ring's shape is
/// bit-for-bit the same polygon, which is what makes this safe to apply after
/// the geometry has been decided.
fn subdivide_ring(ring: &[P2], max_segment_mm: f64) -> Vec<P2> {
    let n = ring.len();
    // NaN must fall through to "no subdivision", so the finite check is
    // explicit rather than a negated comparison.
    if n < 2 || !max_segment_mm.is_finite() || max_segment_mm <= 0.0 {
        return ring.to_vec();
    }
    let mut out: Vec<P2> = Vec::with_capacity(n);
    for i in 0..n {
        #[expect(
            clippy::indexing_slicing,
            reason = "`i < n` and the modulo keeps the successor in range."
        )]
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        out.push(a);
        let len = (b.x - a.x).hypot(b.y - a.y);
        if !len.is_finite() || len <= max_segment_mm {
            continue;
        }
        let pieces = (len / max_segment_mm).ceil();
        if !pieces.is_finite() || pieces > 100_000.0 {
            continue;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "pieces is finite, at least 1 and at most 100000 (checked above), so it fits a usize"
        )]
        let pieces = pieces as usize;
        for k in 1..pieces {
            let t = k as f64 / pieces as f64;
            out.push(P2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        }
    }
    out
}

/// A set of offset rings that keeps cavalier's arcs between offsets.
///
/// This is the cascade type Checkpoint D adopted. Use it wherever an
/// operation feeds `offset_polygon`'s own output back into it — today
/// [`crate::finish::scallop`] and [`crate::ops::pocket`]. A consumer that offsets **once**
/// should keep calling [`offset_polygon`]: it flattens each arc join once,
/// with [`FlattenPolicy::untoleranced`] (P6.0), and its topology stays
/// exactly where it is.
///
/// Groups are stable in order and one-to-one with the polygons
/// [`Self::to_polygons`] returns, so a caller can carry a per-group decision
/// (scallop's per-polygon stepover) across an offset.
#[derive(Clone, Debug, Default)]
pub struct OffsetRingSet {
    groups: Vec<RingGroup>,
}

impl OffsetRingSet {
    /// Seed a cascade from one polygon, repairing self-intersection first —
    /// exactly what [`offset_polygon`] does before it calls cavalier (R1.5).
    #[must_use]
    pub fn from_polygon(polygon: &Polygon2) -> Self {
        let pieces: Vec<Polygon2> = if polygon.has_self_intersection() {
            polygon.repaired()
        } else {
            vec![polygon.clone()]
        };
        Self::from_polygons(&pieces)
    }

    /// Seed a cascade from several polygons. Each becomes its own group, so
    /// a panic or a collapse in one cannot take the others with it.
    #[must_use]
    pub(crate) fn from_polygons(polygons: &[Polygon2]) -> Self {
        let groups = polygons
            .iter()
            .filter(|p| p.exterior.len() >= 3)
            .filter_map(|p| {
                let boundary = dedupe_pline(p.exterior_to_pline());
                if boundary.vertex_count() < 3 {
                    return None;
                }
                let holes = p
                    .holes
                    .iter()
                    .filter_map(|hole| {
                        let mut pl = Polyline::with_capacity(hole.len(), true);
                        for pt in hole {
                            pl.add(pt.x, pt.y, 0.0);
                        }
                        let pl = dedupe_pline(pl);
                        (pl.vertex_count() >= 3).then_some(pl)
                    })
                    .collect();
                Some(RingGroup { boundary, holes })
            })
            .collect();
        Self { groups }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Number of independent boundaries. One-to-one with
    /// [`Self::to_polygons`]' output, in the same order.
    #[must_use]
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// POLYLINE vertices — an arc is one vertex plus a bulge, so this is not
    /// the count a toolpath would carry. For that, flatten first.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.groups.iter().map(RingGroup::vertex_count).sum()
    }

    /// Offset every group by the same distance.
    ///
    /// Drops the failure channel; call [`Self::offset_reported`] to keep it.
    #[must_use]
    pub fn offset(&self, distance: f64) -> Self {
        self.offset_reported(distance).0
    }

    /// [`Self::offset`] with the failure channel attached — same contract as
    /// [`offset_polygon_reported`]: `None` is a collapse, `Some` is a cause,
    /// and a `Some` does not imply an empty set (one group can fail while its
    /// siblings survive).
    #[must_use]
    pub fn offset_reported(&self, distance: f64) -> (Self, Option<OffsetFailure>) {
        let mut groups = Vec::new();
        let mut failure = None;
        for g in &self.groups {
            let (out, f) = g.offset(distance);
            groups.extend(out);
            failure = OffsetFailure::merge(failure, f);
        }
        (Self { groups }, failure)
    }

    /// Offset group `i` by `distances[i]`. Groups past the end of the slice
    /// take the last distance given; an empty slice offsets nothing.
    #[must_use]
    pub fn offset_per_group(&self, distances: &[f64]) -> Self {
        self.offset_per_group_reported(distances).0
    }

    /// [`Self::offset_per_group`] with the failure channel attached.
    #[must_use]
    pub(crate) fn offset_per_group_reported(
        &self,
        distances: &[f64],
    ) -> (Self, Option<OffsetFailure>) {
        let Some(&fallback) = distances.last() else {
            return (Self::default(), None);
        };
        let mut groups = Vec::new();
        let mut failure = None;
        for (i, g) in self.groups.iter().enumerate() {
            let (out, f) = g.offset(distances.get(i).copied().unwrap_or(fallback));
            groups.extend(out);
            failure = OffsetFailure::merge(failure, f);
        }
        (Self { groups }, failure)
    }

    /// Flatten the whole set — the boundary where the cascade's geometry
    /// becomes toolpath geometry. One polygon per group, in group order.
    #[must_use]
    pub fn to_polygons(&self, policy: FlattenPolicy) -> Vec<Polygon2> {
        self.groups.iter().map(|g| g.to_polygon(policy)).collect()
    }
}

/// Detect containment among a flat list of polygons and nest inner polygons
/// as holes of their containing polygon.
///
/// Given polygons from an SVG or DXF where separate shapes may represent
/// an outer boundary with interior islands, this function:
/// 1. Sorts polygons by area (largest first)
/// 2. For each smaller polygon, checks if it's fully inside a larger one
/// 3. If so, converts it to a hole of that polygon
///
/// An open path stays top level and keeps its drawn direction.
///
/// Returns the nested polygons (outer boundaries with holes attached).
pub fn detect_containment(polygons: Vec<Polygon2>) -> Vec<Polygon2> {
    detect_containment_tagged(polygons)
        .into_iter()
        .map(|(polygon, _)| polygon)
        .collect()
}

/// [`detect_containment`], with the input index of the ring that is the
/// exterior of each result polygon. The selection view reads the index to
/// know which region has the stock ring as its exterior (geometry
/// selection P4.2), with no compare of coordinates.
pub(crate) fn detect_containment_tagged(polygons: Vec<Polygon2>) -> Vec<(Polygon2, usize)> {
    let mut polygons: Vec<(Polygon2, usize)> = polygons
        .into_iter()
        .enumerate()
        .map(|(index, polygon)| (polygon, index))
        .collect();

    // Ensure all closed rings have correct winding before containment test.
    // An open path keeps its drawn direction: its signed area is the area
    // of its chord-closed ring, which has no meaning, and the drawn
    // direction sets its start point and its side (lead ruling "fix b",
    // geometry selection P2.2).
    //
    // UX-7b (SAFETY): this runs for ONE ring too. The early return below
    // used to come first, so a lone clockwise ring (a STEP face ring, a
    // clockwise drawing loop) reached the ops unwound: a Pocket of it
    // offset outward and cleared the stock round it.
    for (poly, _) in polygons.iter_mut().filter(|(p, _)| p.closed) {
        poly.ensure_winding();
    }
    if polygons.len() <= 1 {
        return polygons;
    }

    // Sort by area descending (largest = outer boundaries)
    polygons.sort_by(|(a, _), (b, _)| {
        b.area()
            .partial_cmp(&a.area())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Even-odd nesting: for each closed polygon, count the closed polygons
    // that strictly contain it. Even depth → a top-level region (an island
    // inside a hole is solid material again); odd depth → a hole of its
    // innermost even-depth container. The previous implementation attached
    // every contained polygon as a hole of the FIRST (largest) container it
    // found, which silently deleted island-in-hole territory — surfaced by
    // the finish planner's annular slope bands (a dome cap inside a
    // mid-steep annulus vanished from the shallow band).
    // Only closed polygons participate — open paths (rivers, traces, engrave
    // curves) must stay top-level or project_curve will close their "hole"
    // rings and carve phantom lines between fragments.
    let n = polygons.len();
    let mut consumed = vec![false; n];
    // Track holes to add to each polygon
    let mut holes_for: Vec<Vec<usize>> = vec![Vec::new(); n];

    #[expect(
        clippy::indexing_slicing,
        reason = "Safety: i and j are bounded by n (polygon count); depths, consumed and holes_for are sized to n. All indices are valid by loop construction."
    )]
    {
        // Pass 1: containment depth of every closed polygon. A container is
        // strictly larger, so with the area-descending sort above it always
        // has a smaller index — scanning j in 0..i suffices.
        let mut depths = vec![0usize; n];
        for i in 0..n {
            if !polygons[i].0.closed {
                continue;
            }
            for j in 0..i {
                if polygons[j].0.closed && polygon_contains_polygon(&polygons[j].0, &polygons[i].0)
                {
                    depths[i] += 1;
                }
            }
        }

        // Pass 2: odd-depth polygons become holes of their innermost
        // even-depth container — the largest index (smallest area) among
        // containers that are themselves top-level.
        for i in 0..n {
            if !polygons[i].0.closed || depths[i].is_multiple_of(2) {
                continue;
            }
            let innermost = (0..i).rfind(|&j| {
                polygons[j].0.closed
                    && depths[j].is_multiple_of(2)
                    && polygon_contains_polygon(&polygons[j].0, &polygons[i].0)
            });
            if let Some(j) = innermost {
                holes_for[j].push(i);
                consumed[i] = true;
            }
        }
    }

    // Build result: outer polygons with their holes attached
    #[expect(
        clippy::indexing_slicing,
        reason = "i iterates over 0..n, hole_idx values stored in holes_for[i] are valid polygon indices by construction above."
    )]
    let result = {
        let mut result = Vec::new();
        for (i, (poly, tag)) in polygons.iter().enumerate() {
            if consumed[i] {
                continue;
            }
            let mut outer = poly.clone();
            for &hole_idx in &holes_for[i] {
                let mut hole_pts = polygons[hole_idx].0.exterior.clone();
                // Holes must be CW (reverse if CCW)
                if shoelace_area(&hole_pts) > 0.0 {
                    hole_pts.reverse();
                }
                outer.holes.push(hole_pts);
            }
            result.push((outer, *tag));
        }
        result
    };

    result
}

/// Test if all vertices of `inner` are inside `outer`'s exterior boundary.
fn polygon_contains_polygon(outer: &Polygon2, inner: &Polygon2) -> bool {
    // Quick bbox check
    let outer_bb = polygon_bbox(&outer.exterior);
    let inner_bb = polygon_bbox(&inner.exterior);
    if inner_bb.0 < outer_bb.0
        || inner_bb.1 < outer_bb.1
        || inner_bb.2 > outer_bb.2
        || inner_bb.3 > outer_bb.3
    {
        return false;
    }

    // Check that all inner vertices are inside the outer polygon (ray casting)
    inner
        .exterior
        .iter()
        .all(|p| point_in_polygon(p, &outer.exterior))
}

/// Ray-casting point-in-polygon test. THE canonical ray cast for this
/// crate — `pub(crate)` so other modules reuse it instead of keeping their
/// own copy (R1.7, 2026-07-06: `boundary.rs`'s test-only duplicate was
/// deleted in favor of `Polygon2::contains_point`, which wraps this).
pub(crate) fn point_in_polygon(point: &P2, polygon: &[P2]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    #[expect(
        clippy::indexing_slicing,
        reason = "Safety: i is bounded by 0..n, j tracks previous index (also < n)."
    )]
    for i in 0..n {
        if crosses(point, &polygon[i], &polygon[(i + n - 1) % n]) {
            inside = !inside;
        }
    }
    inside
}

/// THE crossing test of the even-odd ray cast: true when the edge from
/// `pi` (vertex `i`) to `pj` (vertex `i - 1`) crosses the ray that goes
/// from `point` in the +X direction.
///
/// [`point_in_polygon`] and [`RingSlabs::contains`] both call it, so the
/// indexed test and the full test evaluate one predicate. Do not change an
/// operator or the operand order, and do not use `mul_add`: the bit
/// identity of the two tests needs this exact expression.
///
/// The y clause is true only when `min(pi.y, pj.y) <= point.y <
/// max(pi.y, pj.y)`. An edge with a NaN y never toggles: when the y clause
/// is true, the x term holds the NaN (in `point.y - pi.y` or in the
/// divisor), and `point.x < NaN` is false.
#[inline]
fn crosses(point: &P2, pi: &P2, pj: &P2) -> bool {
    ((pi.y > point.y) != (pj.y > point.y))
        && (point.x < (pj.x - pi.x) * (point.y - pi.y) / (pj.y - pi.y) + pi.x)
}

/// An exact y-slab edge index of one ring for the even-odd ray cast.
///
/// It holds indices only and borrows no ring: the caller gives the same
/// ring to [`RingSlabs::contains`] that it gave to [`RingSlabs::new`].
///
/// Exactness (the query gives the same bit as [`point_in_polygon`]):
///
/// 1. [`crosses`] is true only if `min(pi.y, pj.y) <= point.y <=
///    max(pi.y, pj.y)`, and never for an edge with a NaN y. The build
///    skips a NaN-y edge.
/// 2. [`RingSlabs::slab_of`] is THE one slab rule; the build and the
///    query both call it. For a finite `y` it is non-decreasing: the
///    IEEE subtraction of the finite `y0`, the product with the finite
///    `inv_h > 0`, `floor` and the clamp are each monotone, and an
///    overflow gives an infinity, never a NaN.
/// 3. So for a finite `point.y`, every finite edge that can toggle is in
///    the slab `slab_of(point.y)`. An edge with an infinite y sits in the
///    `wide` list, which every query visits.
/// 4. Each edge is in a slab at most one time and never in both lists.
///    So each edge that can toggle is visited exactly once, with the
///    same [`crosses`] arguments. The parity is a XOR: the visit order
///    changes no bit. An edge that is not visited returns false.
/// 5. A point with a non-finite y, a ring of fewer than 3 points and a
///    ring longer than `u32::MAX` take the full [`point_in_polygon`].
///
/// The slab count is a speed choice only: no step of the proof reads it.
#[derive(Debug, Clone)]
pub(crate) struct RingSlabs {
    y0: f64,
    inv_h: f64,
    slab_count: usize,
    /// CSR offsets into `edges`, length `slab_count + 1`. Empty: no index;
    /// the query is the full ray cast.
    starts: Box<[usize]>,
    /// Edge index `i` (vertex `i` to vertex `i - 1`), ascending in a slab.
    edges: Box<[u32]>,
    /// The edges with an infinite y (and no NaN y). Every query visits them.
    wide: Box<[u32]>,
    ring_len: usize,
}

impl RingSlabs {
    /// Build the index of `ring` (see the type doc for the rules).
    #[expect(
        clippy::indexing_slicing,
        reason = "edge indices are in 0..n; slab_of is below slab_count and counts, starts and \
                  fill hold slab_count + 1 entries; the fill pass sees the spans of the count pass"
    )]
    pub(crate) fn new(ring: &[P2]) -> RingSlabs {
        let n = ring.len();
        let mut slabs = RingSlabs {
            y0: 0.0,
            inv_h: 0.0,
            slab_count: 1,
            starts: Box::new([]),
            edges: Box::new([]),
            wide: Box::new([]),
            ring_len: n,
        };
        if n < 3 || u32::try_from(n).is_err() {
            return slabs;
        }
        let edge = |i: usize| -> (&P2, &P2) { (&ring[i], &ring[(i + n - 1) % n]) };
        // The finite edges set the slab grid; the grid is a speed choice only.
        let mut y_min = f64::INFINITY;
        let mut y_max = f64::NEG_INFINITY;
        let mut sum_dy = 0.0;
        let mut wide = Vec::new();
        for i in 0..n {
            let (pi, pj) = edge(i);
            if pi.y.is_nan() || pj.y.is_nan() {
                continue;
            }
            if !pi.y.is_finite() || !pj.y.is_finite() {
                wide.push(i);
                continue;
            }
            let (lo, hi) = if pi.y < pj.y {
                (pi.y, pj.y)
            } else {
                (pj.y, pi.y)
            };
            y_min = y_min.min(lo);
            y_max = y_max.max(hi);
            sum_dy += hi - lo;
        }
        let range = y_max - y_min;
        if range.is_finite() && range > 0.0 && sum_dy.is_finite() {
            let m = (n as f64 * range / (range + sum_dy)).floor();
            if m >= 2.0 {
                let inv_h = m / range;
                if inv_h.is_finite() && inv_h > 0.0 {
                    slabs.y0 = y_min;
                    slabs.inv_h = inv_h;
                    slabs.slab_count = m as usize;
                }
            }
        }
        // Two passes over the finite edges: the slab counts, then the fill.
        let mut counts = vec![0usize; slabs.slab_count + 1];
        let finite_span = |i: usize| -> Option<(usize, usize)> {
            let (pi, pj) = edge(i);
            if !pi.y.is_finite() || !pj.y.is_finite() {
                return None;
            }
            let (lo, hi) = if pi.y < pj.y {
                (pi.y, pj.y)
            } else {
                (pj.y, pi.y)
            };
            Some((slabs.slab_of(lo), slabs.slab_of(hi)))
        };
        for i in 0..n {
            if let Some((a, b)) = finite_span(i) {
                for s in a..=b {
                    counts[s + 1] += 1;
                }
            }
        }
        for s in 0..slabs.slab_count {
            counts[s + 1] += counts[s];
        }
        let starts = counts;
        let mut fill: Vec<usize> = starts.clone();
        let mut edges = vec![0u32; starts.last().copied().unwrap_or(0)];
        for i in 0..n {
            if let Some((a, b)) = finite_span(i) {
                for s in a..=b {
                    // n <= u32::MAX (checked above), so i fits.
                    edges[fill[s]] = i as u32;
                    fill[s] += 1;
                }
            }
        }
        slabs.starts = starts.into_boxed_slice();
        slabs.edges = edges.into_boxed_slice();
        slabs.wide = wide.into_iter().map(|i| i as u32).collect();
        slabs
    }

    /// THE slab rule of a finite `y`: `floor((y - y0) * inv_h)`, clamped
    /// in f64 to `[0, slab_count - 1]`. The build and the query both call
    /// it; keep no second copy.
    #[inline]
    fn slab_of(&self, y: f64) -> usize {
        if self.slab_count <= 1 {
            return 0;
        }
        let top = (self.slab_count - 1) as f64;
        ((y - self.y0) * self.inv_h).floor().clamp(0.0, top) as usize
    }

    /// The even-odd containment of `point` in `ring`. It returns the same
    /// bit as `point_in_polygon(point, ring)` for every point.
    #[expect(
        clippy::indexing_slicing,
        reason = "s < slab_count and starts holds slab_count + 1 entries; an edge index is below \
                  ring_len, and the caller gives the ring of the build (debug_assert)"
    )]
    pub(crate) fn contains(&self, ring: &[P2], point: &P2) -> bool {
        debug_assert_eq!(ring.len(), self.ring_len);
        if self.starts.is_empty() || !point.y.is_finite() {
            return point_in_polygon(point, ring);
        }
        let n = ring.len();
        let s = self.slab_of(point.y);
        let slab = &self.edges[self.starts[s]..self.starts[s + 1]];
        let mut inside = false;
        for &i in slab.iter().chain(self.wide.iter()) {
            let i = i as usize;
            if crosses(point, &ring[i], &ring[(i + n - 1) % n]) {
                inside = !inside;
            }
        }
        inside
    }

    /// The number of slab entries plus the number of wide edges.
    #[cfg(test)]
    fn entry_total(&self) -> usize {
        self.edges.len() + self.wide.len()
    }
}

/// The slab indices of a polygon: one [`RingSlabs`] for the exterior and
/// one for each hole. It borrows no polygon; [`IndexedPolygon`] ties one
/// to its polygon.
#[derive(Debug, Clone)]
pub(crate) struct PolygonSlabs {
    exterior: RingSlabs,
    holes: Box<[RingSlabs]>,
}

impl PolygonSlabs {
    pub(crate) fn new(poly: &Polygon2) -> PolygonSlabs {
        PolygonSlabs {
            exterior: RingSlabs::new(&poly.exterior),
            holes: poly.holes.iter().map(|h| RingSlabs::new(h)).collect(),
        }
    }

    /// The same sequence as [`Polygon2::contains_point`]: the box reject,
    /// the exterior parity, then no hole parity. It returns the same bit.
    pub(crate) fn contains(&self, poly: &Polygon2, p: &P2) -> bool {
        debug_assert_eq!(poly.holes.len(), self.holes.len());
        if !poly.bbox_may_contain(p) {
            return false;
        }
        if !self.exterior.contains(&poly.exterior, p) {
            return false;
        }
        !self
            .holes
            .iter()
            .zip(poly.holes.iter())
            .any(|(s, h)| s.contains(h, p))
    }
}

/// A polygon with its slab index. The borrow ties the index to its
/// polygon. A grid loop that tests many points against one polygon uses
/// it in place of [`Polygon2::contains_point`]; the answer is the same bit.
#[derive(Debug, Clone)]
pub(crate) struct IndexedPolygon<'p> {
    poly: &'p Polygon2,
    slabs: PolygonSlabs,
}

impl<'p> IndexedPolygon<'p> {
    pub(crate) fn new(poly: &'p Polygon2) -> IndexedPolygon<'p> {
        IndexedPolygon {
            poly,
            slabs: PolygonSlabs::new(poly),
        }
    }

    /// The same bit as `poly.contains_point(p)`.
    pub(crate) fn contains(&self, p: &P2) -> bool {
        self.slabs.contains(self.poly, p)
    }
}

/// `[x_min, y_min, x_max, y_max]` of a ring, **NaN-poisoning**.
///
/// Unlike [`polygon_bbox`] (which uses `f64::min`/`max` and therefore ignores
/// NaN), a single NaN coordinate here makes the whole box NaN. That is what
/// keeps [`Polygon2::contains_point`]'s reject exactly equivalent to the bare
/// ray cast: a NaN box compares `false` against every point on both sides, so
/// nothing is rejected and the ray cast decides, exactly as before.
fn ring_aabb(pts: &[P2]) -> [f64; 4] {
    let mut x_min = f64::INFINITY;
    let mut y_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    let mut poisoned = false;
    for p in pts {
        poisoned |= p.x.is_nan() || p.y.is_nan();
        x_min = x_min.min(p.x);
        y_min = y_min.min(p.y);
        x_max = x_max.max(p.x);
        y_max = y_max.max(p.y);
    }
    if poisoned {
        return [f64::NAN; 4];
    }
    [x_min, y_min, x_max, y_max]
}

fn polygon_bbox(pts: &[P2]) -> (f64, f64, f64, f64) {
    let mut x_min = f64::INFINITY;
    let mut y_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for p in pts {
        x_min = x_min.min(p.x);
        y_min = y_min.min(p.y);
        x_max = x_max.max(p.x);
        y_max = y_max.max(p.y);
    }
    (x_min, y_min, x_max, y_max)
}

// --- helpers ---

/// Pick the polygon with the largest `area()` out of a slice, NaN-safe.
///
/// Ties (equal area) resolve to the *last* maximal element — the same
/// behavior `Iterator::max_by` gives for equal keys. Returns `None` for
/// an empty slice.
pub fn largest_by_area(polys: &[Polygon2]) -> Option<&Polygon2> {
    polys.iter().max_by(|a, b| {
        a.area()
            .partial_cmp(&b.area())
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

pub fn shoelace_area(pts: &[P2]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    #[expect(
        clippy::indexing_slicing,
        reason = "Safety: i is bounded by 0..n, j = (i+1)%n is also < n."
    )]
    for i in 0..n {
        let j = (i + 1) % n;
        area += pts[i].x * pts[j].y;
        area -= pts[j].x * pts[i].y;
    }
    area / 2.0
}

fn ring_to_geo(pts: &[P2]) -> geo::LineString<f64> {
    let mut coords: Vec<geo::Coord<f64>> =
        pts.iter().map(|p| geo::Coord { x: p.x, y: p.y }).collect();
    // geo requires closing vertex
    if let Some(&first) = pts.first() {
        coords.push(geo::Coord {
            x: first.x,
            y: first.y,
        });
    }
    geo::LineString::new(coords)
}

fn ring_from_geo(ring: &geo::LineString<f64>) -> Vec<P2> {
    let mut pts: Vec<P2> = ring.coords().map(|c| P2::new(c.x, c.y)).collect();
    // Strip duplicated closing vertex
    if let (Some(&first), Some(&last)) = (pts.first(), pts.last())
        && pts.len() >= 2
        && (first.x - last.x).abs() < 1e-10
        && (first.y - last.y).abs() < 1e-10
    {
        pts.pop();
    }
    pts
}

fn ring_perimeter(pts: &[P2]) -> f64 {
    let n = pts.len();
    if n < 2 {
        return 0.0;
    }
    let mut perim = 0.0;
    #[expect(
        clippy::indexing_slicing,
        reason = "Safety: i is bounded by 0..n, j = (i+1)%n is also < n."
    )]
    for i in 0..n {
        let j = (i + 1) % n;
        perim += (pts[j] - pts[i]).norm();
    }
    perim
}

/// Boolean difference of two sets: the regions of the union of `a` that
/// the union of `b` does not cover. One overlay pass, so a hole of the
/// result can come from many polygons of `b` together.
#[must_use]
pub fn difference_all(a: &[Polygon2], b: &[Polygon2]) -> Vec<Polygon2> {
    use geo::BooleanOps;
    let set = |polys: &[Polygon2]| {
        geo::MultiPolygon(
            polys
                .iter()
                .filter(|p| p.exterior.len() >= 3)
                .map(Polygon2::to_geo_polygon)
                .collect(),
        )
    };
    let a = set(a);
    if a.0.is_empty() {
        return Vec::new();
    }
    let b = set(b);
    if b.0.is_empty() {
        return multipolygon_to_polygons(&a);
    }
    multipolygon_to_polygons(&a.difference(&b))
}

// --- boolean-op helpers ---

/// Convert a `geo::MultiPolygon` (boolean-op output) back to `Polygon2`s,
/// with holes populated and winding normalized to this crate's convention.
fn multipolygon_to_polygons(mp: &geo::MultiPolygon<f64>) -> Vec<Polygon2> {
    mp.iter()
        .map(|p| {
            let mut poly = Polygon2::from_geo_polygon(p);
            poly.ensure_winding();
            poly
        })
        .collect()
}

/// Owned, winding-normalized copy — used when a boolean op degenerates to
/// "return one of the operands unchanged" (e.g. union/difference against
/// an empty/degenerate polygon).
fn normalized_clone(p: &Polygon2) -> Polygon2 {
    let mut c = p.clone();
    c.ensure_winding();
    c.closed = true;
    c
}

// --- self-intersection detection & repair helpers ---

/// Epsilon for the orientation-sign / collinearity tests in
/// `segments_intersect`. Loose relative to `PLINE_POS_EQUAL_EPS` since
/// this operates on raw doubles (areas of triangles), not offset positions.
const ORIENT_EPS: f64 = 1e-9;

/// Signed area of the triangle (a, b, c); sign gives orientation.
fn orient(a: &P2, b: &P2, c: &P2) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// True if `p` (already known collinear with segment `a`-`b`) lies within
/// the segment's bounding box.
fn on_segment(a: &P2, b: &P2, p: &P2) -> bool {
    p.x <= a.x.max(b.x) + ORIENT_EPS
        && p.x >= a.x.min(b.x) - ORIENT_EPS
        && p.y <= a.y.max(b.y) + ORIENT_EPS
        && p.y >= a.y.min(b.y) - ORIENT_EPS
}

/// True if segment bounding boxes overlap — cheap prefilter before the
/// full intersection test.
fn segment_bboxes_overlap(a1: &P2, a2: &P2, b1: &P2, b2: &P2) -> bool {
    let (a_min_x, a_max_x) = (a1.x.min(a2.x), a1.x.max(a2.x));
    let (a_min_y, a_max_y) = (a1.y.min(a2.y), a1.y.max(a2.y));
    let (b_min_x, b_max_x) = (b1.x.min(b2.x), b1.x.max(b2.x));
    let (b_min_y, b_max_y) = (b1.y.min(b2.y), b1.y.max(b2.y));
    a_min_x <= b_max_x && a_max_x >= b_min_x && a_min_y <= b_max_y && a_max_y >= b_min_y
}

/// General segment-segment intersection test — proper crossing or mere
/// touching (shared point, collinear overlap). Adjacency filtering (two
/// segments sharing a ring vertex) is the caller's job; this only answers
/// "do these two segments meet anywhere".
fn segments_intersect(p1: &P2, p2: &P2, p3: &P2, p4: &P2) -> bool {
    let d1 = orient(p3, p4, p1);
    let d2 = orient(p3, p4, p2);
    let d3 = orient(p1, p2, p3);
    let d4 = orient(p1, p2, p4);

    if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) {
        return true;
    }
    // Collinear/touching cases (covers a repeated non-adjacent vertex,
    // i.e. a bowtie pinch, and partial collinear overlap).
    (d1.abs() < ORIENT_EPS && on_segment(p3, p4, p1))
        || (d2.abs() < ORIENT_EPS && on_segment(p3, p4, p2))
        || (d3.abs() < ORIENT_EPS && on_segment(p1, p2, p3))
        || (d4.abs() < ORIENT_EPS && on_segment(p1, p2, p4))
}

/// True if the ring (implicitly closed) crosses itself. Rings here are
/// marching-squares/import output, typically well under 500 vertices, so
/// the O(n^2) segment-pair scan (with a bbox prefilter) is cheap enough.
fn ring_has_self_intersection(ring: &[P2]) -> bool {
    let n = ring.len();
    if n < 4 {
        // A triangle (or fewer vertices) cannot self-intersect: every
        // segment pair is adjacent.
        return false;
    }
    #[expect(
        clippy::indexing_slicing,
        reason = "Safety: i, j, and their (+1)%n successors are all bounded by 0..n."
    )]
    for i in 0..n {
        let a1 = &ring[i];
        let a2 = &ring[(i + 1) % n];
        for j in (i + 1)..n {
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            if adjacent {
                continue;
            }
            let b1 = &ring[j];
            let b2 = &ring[(j + 1) % n];
            if segment_bboxes_overlap(a1, a2, b1, b2) && segments_intersect(a1, a2, b1, b2) {
                return true;
            }
        }
    }
    false
}

/// Squared point-to-segment distance.
fn point_segment_distance_sq(p: &P2, a: &P2, b: &P2) -> f64 {
    let ab = *b - *a;
    let len_sq = ab.norm_squared();
    if len_sq < f64::EPSILON {
        return (*p - *a).norm_squared();
    }
    let t = ((*p - *a).dot(&ab) / len_sq).clamp(0.0, 1.0);
    let closest = *a + ab * t;
    (*p - closest).norm_squared()
}

/// True if `p` lies within `eps` of any edge of the ring (implicitly closed).
fn ring_near_point(ring: &[P2], p: &P2, eps: f64) -> bool {
    let n = ring.len();
    if n < 2 {
        return false;
    }
    let eps_sq = eps * eps;
    #[expect(
        clippy::indexing_slicing,
        reason = "Safety: i and its (+1)%n successor are bounded by 0..n."
    )]
    for i in 0..n {
        let a = &ring[i];
        let b = &ring[(i + 1) % n];
        if point_segment_distance_sq(p, a, b) <= eps_sq {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    fn square(size: f64) -> Polygon2 {
        let h = size / 2.0;
        Polygon2::rectangle(-h, -h, h, h)
    }

    // ── G4: cached exterior AABB (PERF_REVIEW 2026-08-19) ────────────────
    //
    // The bbox reject in `contains_point` is only allowed to be faster, never
    // different. These three tests pin exactness, the mutation contract, and
    // the NaN carve-out respectively.

    /// The pre-G4 body of `contains_point`, verbatim: no bbox, straight to
    /// the ray cast. The oracle every reject must agree with.
    fn contains_point_reference(poly: &Polygon2, p: &P2) -> bool {
        if !point_in_polygon(p, &poly.exterior) {
            return false;
        }
        !poly.holes.iter().any(|h| point_in_polygon(p, h))
    }

    fn ring(cx: f64, cy: f64, r: f64, n: usize) -> Vec<P2> {
        (0..n)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                // Deterministic non-convex jitter, so the reject is exercised
                // against a shape whose hull is not its boundary.
                let rr = r * (1.0 + 0.25 * (5.0 * t).sin());
                P2::new(cx + rr * t.cos(), cy + rr * t.sin())
            })
            .collect()
    }

    #[test]
    fn bbox_reject_agrees_with_the_ray_cast_everywhere() {
        let poly = Polygon2::with_holes(
            ring(0.0, 0.0, 20.0, 257),
            vec![
                ring(6.0, 4.0, 4.0, 61),
                ring(-7.0, -5.0, 3.0, 43),
                // A hole poking outside the exterior — the case that would
                // break a reject built from the hole bboxes too.
                ring(19.0, 19.0, 5.0, 37),
            ],
        );
        // A lattice that straddles the box on all four sides, plus points
        // landing exactly ON each bbox edge (those must fall through to the
        // ray cast, not be rejected).
        let [x_min, y_min, x_max, y_max] = poly.bbox();
        let mut checked_on_edge = 0usize;
        for i in 0..=120 {
            for j in 0..=120 {
                let x = -35.0 + 70.0 * i as f64 / 120.0;
                let y = -35.0 + 70.0 * j as f64 / 120.0;
                let p = P2::new(x, y);
                assert_eq!(
                    poly.contains_point(&p),
                    contains_point_reference(&poly, &p),
                    "bbox reject disagreed with the ray cast at ({x}, {y})"
                );
            }
        }
        for k in 0..=40 {
            let t = k as f64 / 40.0;
            for p in [
                P2::new(x_min, y_min + t * (y_max - y_min)),
                P2::new(x_max, y_min + t * (y_max - y_min)),
                P2::new(x_min + t * (x_max - x_min), y_min),
                P2::new(x_min + t * (x_max - x_min), y_max),
            ] {
                checked_on_edge += 1;
                assert_eq!(
                    poly.contains_point(&p),
                    contains_point_reference(&poly, &p),
                    "on-edge point {p:?} answered differently"
                );
            }
        }
        assert!(checked_on_edge > 0);
    }

    #[test]
    fn invalidate_bbox_clears_a_populated_cache() {
        let mut poly = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        // Populate the cache first — a stale cache can only bite AFTER a
        // query, which is exactly what makes the lazy design sound.
        assert!(poly.contains_point(&P2::new(5.0, 5.0)));
        assert_eq!(poly.bbox(), [0.0, 0.0, 10.0, 10.0]);

        for p in &mut poly.exterior {
            p.x += 100.0;
        }
        poly.invalidate_bbox();

        assert_eq!(poly.bbox(), [100.0, 0.0, 110.0, 10.0]);
        assert!(!poly.contains_point(&P2::new(5.0, 5.0)));
        assert!(poly.contains_point(&P2::new(105.0, 5.0)));
    }

    #[test]
    fn nan_vertex_disables_the_reject_rather_than_changing_an_answer() {
        // `tests/common/adversarial2d.rs::non_finite` — a square with one NaN
        // vertex. `f64::min`/`max` would silently drop the NaN and produce a
        // finite box; the ray cast's parity does not respect that box, so the
        // reject has to switch itself off instead.
        let poly = Polygon2::new(vec![
            P2::new(0.0, 0.0),
            P2::new(10.0, 0.0),
            P2::new(f64::NAN, 10.0),
            P2::new(0.0, 10.0),
        ]);
        assert!(poly.bbox().iter().all(|v| v.is_nan()));
        for i in -3..14 {
            for j in -3..14 {
                let p = P2::new(i as f64, j as f64);
                assert!(poly.bbox_may_contain(&p), "reject must be inert");
                assert_eq!(
                    poly.contains_point(&p),
                    contains_point_reference(&poly, &p),
                    "NaN-ring answer changed at {p:?}"
                );
            }
        }
    }

    #[test]
    fn degenerate_rings_reject_without_changing_the_answer() {
        for exterior in [
            Vec::new(),
            vec![P2::new(1.0, 1.0)],
            vec![P2::new(0.0, 0.0), P2::new(1.0, 0.0)],
        ] {
            let poly = Polygon2::new(exterior);
            for p in [P2::new(0.0, 0.0), P2::new(1.0, 1.0), P2::new(50.0, 50.0)] {
                assert!(!poly.contains_point(&p));
                assert_eq!(poly.contains_point(&p), contains_point_reference(&poly, &p));
            }
        }
    }

    #[test]
    fn test_rectangle_area() {
        let rect = Polygon2::rectangle(0.0, 0.0, 10.0, 5.0);
        assert_relative_eq!(rect.area(), 50.0, epsilon = 1e-10);
    }

    #[test]
    fn test_signed_area_ccw() {
        let sq = square(10.0);
        assert!(
            sq.signed_area() > 0.0,
            "CCW square should have positive area"
        );
        assert_relative_eq!(sq.area(), 100.0, epsilon = 1e-10);
    }

    #[test]
    fn test_signed_area_cw() {
        let pts = vec![
            P2::new(-5.0, -5.0),
            P2::new(-5.0, 5.0),
            P2::new(5.0, 5.0),
            P2::new(5.0, -5.0),
        ];
        // CW winding
        let area = shoelace_area(&pts);
        assert!(area < 0.0, "CW should have negative area");

        let mut poly = Polygon2::new(pts);
        poly.ensure_winding();
        assert!(
            poly.signed_area() > 0.0,
            "After ensure_winding, should be CCW"
        );
    }

    #[test]
    fn test_polygon_with_hole() {
        let outer = Polygon2::rectangle(0.0, 0.0, 20.0, 20.0);
        // CW hole (5x5 centered at 10,10)
        let hole = vec![
            P2::new(7.5, 7.5),
            P2::new(7.5, 12.5),
            P2::new(12.5, 12.5),
            P2::new(12.5, 7.5),
        ];
        let poly = Polygon2::with_holes(outer.exterior, vec![hole]);
        assert_relative_eq!(poly.area(), 400.0 - 25.0, epsilon = 1e-10);
    }

    #[test]
    fn test_perimeter() {
        let sq = square(10.0);
        assert_relative_eq!(sq.perimeter(), 40.0, epsilon = 1e-10);
    }

    #[test]
    fn test_ensure_winding() {
        // Create CW polygon
        let mut poly = Polygon2::new(vec![
            P2::new(0.0, 0.0),
            P2::new(0.0, 10.0),
            P2::new(10.0, 10.0),
            P2::new(10.0, 0.0),
        ]);
        assert!(poly.signed_area() < 0.0);
        assert!(!poly.has_correct_winding());

        poly.ensure_winding();
        assert!(poly.signed_area() > 0.0);
        assert!(poly.has_correct_winding());
    }

    // --- geo conversion tests ---

    #[test]
    fn test_geo_roundtrip() {
        let original = Polygon2::rectangle(1.0, 2.0, 11.0, 7.0);
        let geo_poly = original.to_geo_polygon();
        let recovered = Polygon2::from_geo_polygon(&geo_poly);

        assert_eq!(recovered.exterior.len(), original.exterior.len());
        assert_relative_eq!(recovered.area(), original.area(), epsilon = 1e-10);
    }

    #[test]
    fn test_geo_roundtrip_with_holes() {
        let hole = vec![
            P2::new(3.0, 3.0),
            P2::new(3.0, 5.0),
            P2::new(5.0, 5.0),
            P2::new(5.0, 3.0),
        ];
        let original = Polygon2::with_holes(
            Polygon2::rectangle(0.0, 0.0, 10.0, 10.0).exterior,
            vec![hole],
        );
        let geo_poly = original.to_geo_polygon();
        let recovered = Polygon2::from_geo_polygon(&geo_poly);

        assert_eq!(recovered.holes.len(), 1);
        assert_relative_eq!(recovered.area(), original.area(), epsilon = 1e-10);
    }

    // --- pline conversion tests ---

    #[test]
    fn test_pline_roundtrip() {
        let original = square(20.0);
        let pline = original.exterior_to_pline();
        assert_eq!(pline.vertex_count(), 4);
        assert!(pline.is_closed());

        let flat = flatten_arcs(&pline, FlattenPolicy::untoleranced()).expect("no arc to count");
        let recovered = Polygon2::new(flat.iter_vertexes().map(|v| P2::new(v.x, v.y)).collect());
        assert_eq!(recovered.exterior, original.exterior);
        assert_relative_eq!(recovered.area(), original.area(), epsilon = 1e-10);
    }

    // --- P6.2: the open offset ---

    fn open(points: &[[f64; 2]]) -> Polygon2 {
        Polygon2::open_path(points.iter().map(|&[x, y]| P2::new(x, y)).collect())
    }

    /// The distance from `p` to the nearest segment of the open `path`.
    fn distance_to_open(path: &Polygon2, p: P2) -> f64 {
        path.exterior
            .windows(2)
            .map(|w| point_segment_distance_sq(&p, &w[0], &w[1]).sqrt())
            .fold(f64::INFINITY, f64::min)
    }

    /// Offset `path` by `distance`: no failure, every piece open, and every
    /// piece point at least `|distance| - UNTOLERANCED_MM` from the path.
    fn open_offset_checked(path: &Polygon2, distance: f64) -> Vec<Polygon2> {
        let (pieces, failure) = offset_open_path_reported(path, distance);
        assert_eq!(failure, None, "no failure");
        for piece in &pieces {
            assert!(!piece.closed, "a piece is an open path");
            for p in &piece.exterior {
                let d = distance_to_open(path, *p);
                assert!(
                    d >= distance.abs() - FlattenPolicy::UNTOLERANCED_MM,
                    "piece point {p:?} is {d} from the path, below {} - {}",
                    distance.abs(),
                    FlattenPolicy::UNTOLERANCED_MM
                );
            }
        }
        pieces
    }

    /// A line east: `+R` is the left (+Y), `-R` the right (-Y). The piece
    /// runs in the drawn direction and ends on the end normals.
    #[test]
    fn open_offset_of_a_line_is_beside_it_on_the_stated_side() {
        let line = open(&[[0.0, 0.0], [10.0, 0.0]]);
        for (distance, y) in [(2.0, 2.0), (-2.0, -2.0)] {
            let pieces = open_offset_checked(&line, distance);
            assert_eq!(pieces.len(), 1, "{distance}: one piece");
            let piece = &pieces[0].exterior;
            for p in piece {
                assert!((p.y - y).abs() < 1e-9, "{distance}: {p:?} on Y {y}");
                assert!(
                    (-1e-9..=10.0 + 1e-9).contains(&p.x),
                    "{distance}: {p:?} inside the end normals"
                );
            }
            let (first, last) = (piece[0], piece[piece.len() - 1]);
            assert!((first.x - 0.0).abs() < 1e-9, "{distance}: starts at X 0");
            assert!((last.x - 10.0).abs() < 1e-9, "{distance}: ends at X 10");
        }
    }

    /// An L (east, then north): the left offset is inside the bend and
    /// meets at a sharp corner; the right offset goes round it on an arc,
    /// with each point on the arc.
    #[test]
    fn open_offset_of_an_l_follows_both_legs() {
        let l = open(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]);
        let left = open_offset_checked(&l, 1.0);
        assert_eq!(left.len(), 1);
        let left = &left[0].exterior;
        assert!((left[0] - P2::new(0.0, 1.0)).norm() < 1e-9, "{left:?}");
        assert!(
            (left[left.len() - 1] - P2::new(9.0, 10.0)).norm() < 1e-9,
            "{left:?}"
        );
        assert!(
            left.iter().any(|p| (p - P2::new(9.0, 1.0)).norm() < 1e-9),
            "the inside corner: {left:?}"
        );

        let right = open_offset_checked(&l, -1.0);
        assert_eq!(right.len(), 1);
        let right = &right[0].exterior;
        assert!((right[0] - P2::new(0.0, -1.0)).norm() < 1e-9, "{right:?}");
        assert!(
            (right[right.len() - 1] - P2::new(11.0, 10.0)).norm() < 1e-9,
            "{right:?}"
        );
        // The arc round the corner: more than the two leg ends, each point
        // one radius from the corner (on the arc, not on a chord).
        let on_arc: Vec<&P2> = right
            .iter()
            .filter(|p| p.x > 10.0 + 1e-9 && p.y < -1e-9)
            .collect();
        assert!(!on_arc.is_empty(), "the corner is an arc: {right:?}");
        for p in on_arc {
            assert!(
                ((p - P2::new(10.0, 0.0)).norm() - 1.0).abs() < 1e-9,
                "{p:?} is on the arc"
            );
        }
    }

    /// A hook: east 30, north 10, west 15, south 7, so the end (15, 3)
    /// comes back within R 2 of the offset of the first leg. The end circle
    /// cuts the offset there, and it splits into two pieces, in the drawn
    /// order. (A bend that only narrows the offset, as a 1 mm bump at the
    /// path, keeps one piece: the arcs round its two corners meet.)
    #[test]
    fn open_offset_of_a_bend_tighter_than_r_gives_two_pieces() {
        let hook = open(&[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 10.0],
            [15.0, 10.0],
            [15.0, 3.0],
        ]);
        let pieces = open_offset_checked(&hook, 2.0);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        let (a, b) = (&pieces[0].exterior, &pieces[1].exterior);
        // The cut gap: the points of Y 2 at R from the end (15, 3).
        let half_gap = (2.0_f64 * 2.0 - 1.0).sqrt();
        assert!((a[0] - P2::new(0.0, 2.0)).norm() < 1e-9, "{a:?}");
        assert!(
            (a[a.len() - 1] - P2::new(15.0 - half_gap, 2.0)).norm() < 1e-6,
            "{a:?}"
        );
        assert!(
            (b[0] - P2::new(15.0 + half_gap, 2.0)).norm() < 1e-6,
            "{b:?}"
        );
        assert!((b[b.len() - 1] - P2::new(17.0, 3.0)).norm() < 1e-9, "{b:?}");
        // A 1 mm bump keeps one piece on its inside.
        let bump = open(&[
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 3.0],
            [11.0, 3.0],
            [11.0, 0.0],
            [21.0, 0.0],
        ]);
        assert_eq!(open_offset_checked(&bump, -2.0).len(), 1);
    }

    /// A closed loop and a path below two points refuse; they never give a
    /// silent empty result.
    #[test]
    fn open_offset_refuses_a_closed_input() {
        let (pieces, failure) = offset_open_path_reported(&square(10.0), 1.0);
        assert!(pieces.is_empty());
        assert_eq!(
            failure,
            Some(OffsetFailure::RejectedInput {
                reason: OffsetRejection::ClosedInputToOpenOffset
            })
        );
        let (pieces, failure) = offset_open_path_reported(&open(&[[1.0, 1.0]]), 1.0);
        assert!(pieces.is_empty());
        assert_eq!(
            failure,
            Some(OffsetFailure::RejectedInput {
                reason: OffsetRejection::PathBelowTwoPoints
            })
        );
        let (pieces, failure) =
            offset_open_path_reported(&open(&[[1.0, 1.0], [1.0, 1.0 + 1e-7]]), 1.0);
        assert!(pieces.is_empty());
        assert_eq!(
            failure,
            Some(OffsetFailure::RejectedInput {
                reason: OffsetRejection::PathDegenerateAfterDedupe
            })
        );
    }

    // --- offset tests ---

    #[test]
    fn test_offset_inward_square() {
        let sq = square(20.0); // 20x20 centered at origin
        let results = offset_polygon(&sq, 2.0); // inward by 2

        assert_eq!(
            results.len(),
            1,
            "Single inward offset should produce one polygon"
        );
        let inner = &results[0];

        // Area should be approximately (20 - 2*2)^2 = 256
        // cavalier_contours uses round joins, so corners are rounded.
        // Area will be slightly larger than a pure rectangle but close.
        let expected_rect_area = 16.0 * 16.0; // 256
        assert!(
            inner.area() > expected_rect_area * 0.95,
            "Inner area {} should be close to {} (rounded corners make it slightly larger)",
            inner.area(),
            expected_rect_area
        );
        assert!(inner.area() < sq.area());
    }

    #[test]
    fn test_offset_collapse() {
        let sq = square(10.0); // 10x10
        let results = offset_polygon(&sq, 6.0); // inward by 6, exceeds half-width

        assert!(
            results.is_empty(),
            "Offset exceeding half-width should collapse: got {} polygons",
            results.len()
        );
    }

    #[test]
    fn test_offset_outward_square() {
        let sq = square(10.0);
        let results = offset_polygon(&sq, -2.0); // outward by 2

        assert_eq!(results.len(), 1);
        assert!(
            results[0].area() > sq.area(),
            "Outward offset should increase area"
        );
    }

    #[test]
    fn test_offset_non_convex_l_shape() {
        // L-shaped polygon (concave)
        let l_shape = Polygon2::new(vec![
            P2::new(0.0, 0.0),
            P2::new(20.0, 0.0),
            P2::new(20.0, 10.0),
            P2::new(10.0, 10.0),
            P2::new(10.0, 20.0),
            P2::new(0.0, 20.0),
        ]);
        assert_relative_eq!(l_shape.area(), 300.0, epsilon = 1e-10);

        // Small inward offset should produce one polygon
        let results = offset_polygon(&l_shape, 1.0);
        assert!(
            !results.is_empty(),
            "Small offset of L-shape should not collapse"
        );
        let total_area: f64 = results.iter().map(|p| p.area()).sum();
        assert!(total_area < l_shape.area());
        assert!(
            total_area > 200.0,
            "Area {} too small for 1mm inward offset",
            total_area
        );
    }

    #[test]
    fn test_offset_polygon_with_hole() {
        // 30x30 square with 10x10 hole in center
        let hole = vec![
            P2::new(10.0, 10.0),
            P2::new(10.0, 20.0),
            P2::new(20.0, 20.0),
            P2::new(20.0, 10.0),
        ]; // CW
        let poly = Polygon2::with_holes(
            Polygon2::rectangle(0.0, 0.0, 30.0, 30.0).exterior,
            vec![hole],
        );
        assert_relative_eq!(poly.area(), 900.0 - 100.0, epsilon = 1e-10);

        // Inward offset by 2mm should shrink exterior and grow hole
        let results = offset_polygon(&poly, 2.0);
        assert!(
            !results.is_empty(),
            "Offset of polygon-with-hole should not collapse"
        );
        let total_area: f64 = results.iter().map(|p| p.area()).sum();
        assert!(
            total_area < poly.area(),
            "Offset area {} should be less than original {}",
            total_area,
            poly.area()
        );
    }

    #[test]
    fn test_offset_preserves_center() {
        // Symmetric square centered at origin - offset should stay centered
        let sq = square(20.0);
        let results = offset_polygon(&sq, 3.0);
        assert_eq!(results.len(), 1);

        let inner = &results[0];
        // Centroid of offset result should be near origin
        let cx: f64 = inner.exterior.iter().map(|p| p.x).sum::<f64>() / inner.exterior.len() as f64;
        let cy: f64 = inner.exterior.iter().map(|p| p.y).sum::<f64>() / inner.exterior.len() as f64;
        assert!(cx.abs() < 0.5, "Centroid x={} should be near 0", cx);
        assert!(cy.abs() < 0.5, "Centroid y={} should be near 0", cy);
    }

    #[test]
    fn test_offset_zero_distance() {
        let sq = square(10.0);
        let results = offset_polygon(&sq, 0.0);
        assert_eq!(results.len(), 1);
        assert_relative_eq!(results[0].area(), sq.area(), epsilon = 0.1);
    }

    /// The cascade that replaced `pocket_offsets` (retired at Checkpoint D:
    /// no production caller, and it duplicated
    /// `pocket_contours_with_cancel`'s loop *without* its cancel hook — it is
    /// the function that ran 13 minutes and 386 MB in the M5 study).
    #[test]
    fn ring_set_cascade_shrinks_layer_by_layer() {
        let sq = square(20.0); // 20x20
        let mut rings = OffsetRingSet::from_polygon(&sq);
        let mut layers: Vec<Vec<Polygon2>> = Vec::new();
        for _ in 0..10 {
            rings = rings.offset(3.0);
            if rings.is_empty() {
                break;
            }
            layers.push(rings.to_polygons(FlattenPolicy::untoleranced()));
        }

        // Half-width 10, stepover 3 → 3 rings before collapse.
        assert!(
            (2..=4).contains(&layers.len()),
            "Expected 2-4 layers for 20x20 square with 3mm stepover, got {}",
            layers.len()
        );

        let mut prev_area: f64 = sq.area();
        for (i, layer) in layers.iter().enumerate() {
            let layer_area: f64 = layer.iter().map(|p| p.area()).sum();
            assert!(
                layer_area < prev_area,
                "Layer {i} area ({layer_area}) should be less than previous ({prev_area})"
            );
            prev_area = layer_area;
        }
    }

    /// The cascade must not inflate on the shape class that made it inflate:
    /// a boundary with reflex corners, offset inward over and over.
    #[test]
    fn ring_set_cascade_does_not_inflate_on_a_reflex_boundary() {
        // A plus/cross — four reflex corners, the §8 pocket fixture.
        let (a, b) = (20.0, 60.0);
        let cross = Polygon2::new(vec![
            P2::new(a, 0.0),
            P2::new(b, 0.0),
            P2::new(b, a),
            P2::new(b + a, a),
            P2::new(b + a, b),
            P2::new(b, b),
            P2::new(b, b + a),
            P2::new(a, b + a),
            P2::new(a, b),
            P2::new(0.0, b),
            P2::new(0.0, a),
            P2::new(a, a),
        ]);
        let mut rings = OffsetRingSet::from_polygon(&cross);
        let mut worst = 0usize;
        let mut count = 0usize;
        for _ in 0..40 {
            rings = rings.offset(0.5);
            if rings.is_empty() {
                break;
            }
            count += 1;
            worst = worst.max(rings.vertex_count());
        }
        assert!(count >= 30, "cross should survive ~40 rings, got {count}");
        // Production's chord-per-ring cascade reaches 42 148 vertices here
        // and does not finish in 20 seconds. Two hundred is generous.
        assert!(
            worst < 200,
            "arc cascade must stay bounded on a reflex boundary; peak {worst} vertices"
        );
    }

    /// The flatten policy is the only thing that decides ring density, and it
    /// answers to the operation's tolerance.
    #[test]
    fn flatten_policy_is_derived_from_the_op_tolerance_and_clamped() {
        let p = FlattenPolicy::from_chord_tolerance(0.100);
        assert_relative_eq!(p.max_deviation_mm(), 0.010, epsilon = 1e-12);
        // Absurdly tight and absurdly loose tolerances both clamp.
        assert_relative_eq!(
            FlattenPolicy::from_chord_tolerance(1e-9).max_deviation_mm(),
            FlattenPolicy::MIN_DEVIATION_MM,
            epsilon = 1e-12
        );
        assert_relative_eq!(
            FlattenPolicy::from_chord_tolerance(10.0).max_deviation_mm(),
            FlattenPolicy::MAX_DEVIATION_MM,
            epsilon = 1e-12
        );
        assert_relative_eq!(
            FlattenPolicy::from_chord_tolerance(f64::NAN).max_deviation_mm(),
            FlattenPolicy::UNTOLERANCED_MM,
            epsilon = 1e-12
        );
        // A tighter budget can only add points, never move the ring off the
        // arc it is approximating.
        let sq = square(40.0);
        let ring = OffsetRingSet::from_polygon(&sq).offset(-3.0);
        let coarse = ring.to_polygons(FlattenPolicy::from_chord_tolerance(0.5));
        let fine = ring.to_polygons(FlattenPolicy::from_chord_tolerance(0.01));
        let coarse_n: usize = coarse.iter().map(|p| p.exterior.len()).sum();
        let fine_n: usize = fine.iter().map(|p| p.exterior.len()).sum();
        assert!(
            fine_n > coarse_n,
            "a tighter flatten budget must produce more points: {coarse_n} -> {fine_n}"
        );
    }

    /// Holes have to survive the cascade, and stay attached to the boundary
    /// that contains them.
    #[test]
    fn ring_set_cascade_keeps_holes_with_their_container() {
        let mut sq = square(60.0);
        // A CW hole, per `Polygon2`'s contract.
        sq.holes.push(vec![
            P2::new(-10.0, -10.0),
            P2::new(-10.0, 10.0),
            P2::new(10.0, 10.0),
            P2::new(10.0, -10.0),
        ]);
        let rings = OffsetRingSet::from_polygon(&sq).offset(2.0);
        let polys = rings.to_polygons(FlattenPolicy::untoleranced());
        assert_eq!(polys.len(), 1, "one boundary in, one boundary out");
        assert_eq!(
            polys.first().map(|p| p.holes.len()),
            Some(1),
            "the hole must still be a hole of its container"
        );
    }

    // --- containment detection tests ---

    #[test]
    fn test_containment_rect_with_hole() {
        let outer = Polygon2::rectangle(0.0, 0.0, 50.0, 50.0);
        let inner = Polygon2::rectangle(15.0, 15.0, 35.0, 35.0);

        let result = detect_containment(vec![outer, inner]);
        assert_eq!(
            result.len(),
            1,
            "Inner should become a hole, not a separate polygon"
        );
        assert_eq!(result[0].holes.len(), 1, "Outer should have 1 hole");
        assert_relative_eq!(result[0].area(), 50.0 * 50.0 - 20.0 * 20.0, epsilon = 1.0);
    }

    #[test]
    fn test_containment_no_nesting() {
        let a = Polygon2::rectangle(0.0, 0.0, 20.0, 20.0);
        let b = Polygon2::rectangle(30.0, 0.0, 50.0, 20.0);

        let result = detect_containment(vec![a, b]);
        assert_eq!(result.len(), 2, "Separate polygons should stay separate");
        assert!(result[0].holes.is_empty());
        assert!(result[1].holes.is_empty());
    }

    #[test]
    fn test_containment_multiple_holes() {
        let outer = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let hole1 = Polygon2::rectangle(10.0, 10.0, 30.0, 30.0);
        let hole2 = Polygon2::rectangle(50.0, 50.0, 70.0, 70.0);

        let result = detect_containment(vec![hole1, outer, hole2]);
        assert_eq!(result.len(), 1, "Both inner rects should become holes");
        assert_eq!(result[0].holes.len(), 2);
    }

    #[test]
    fn test_containment_preserves_winding() {
        let outer = Polygon2::rectangle(0.0, 0.0, 50.0, 50.0);
        let inner = Polygon2::rectangle(10.0, 10.0, 40.0, 40.0);

        let result = detect_containment(vec![outer, inner]);
        assert!(result[0].signed_area() > 0.0, "Outer should be CCW");
        // Holes should be CW (negative area)
        let hole_area = shoelace_area(&result[0].holes[0]);
        assert!(hole_area < 0.0, "Hole should be CW, got area {}", hole_area);
    }

    #[test]
    fn test_containment_island_in_hole_stays_top_level() {
        // Even-odd depth 2: an island inside a hole is solid material again
        // and must stay a top-level polygon, not vanish as a second hole.
        let outer = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let ring_hole = Polygon2::rectangle(20.0, 20.0, 80.0, 80.0);
        let island = Polygon2::rectangle(40.0, 40.0, 60.0, 60.0);

        let result = detect_containment(vec![island, outer, ring_hole]);
        assert_eq!(result.len(), 2, "depth-2 island must stay top-level");
        assert_eq!(result[0].holes.len(), 1, "outer keeps the ring hole");
        assert!(result[1].holes.is_empty());
        assert_relative_eq!(result[1].area(), 20.0 * 20.0, epsilon = 1.0);
    }

    #[test]
    fn test_containment_depth_three_nests_hole_in_island() {
        // Even-odd depth 3: a ring inside the island is the ISLAND's hole,
        // not the outermost polygon's.
        let outer = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let ring_hole = Polygon2::rectangle(20.0, 20.0, 80.0, 80.0);
        let island = Polygon2::rectangle(40.0, 40.0, 60.0, 60.0);
        let inner_hole = Polygon2::rectangle(45.0, 45.0, 55.0, 55.0);

        let result = detect_containment(vec![inner_hole, island, outer, ring_hole]);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].holes.len(), 1, "outer keeps the ring hole");
        assert_eq!(
            result[1].holes.len(),
            1,
            "depth-3 ring must become the island's hole"
        );
    }

    #[test]
    fn test_containment_single_polygon() {
        let poly = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let result = detect_containment(vec![poly]);
        assert_eq!(result.len(), 1);
        assert!(result[0].holes.is_empty());
    }

    #[test]
    fn test_offset_two_separate_regions() {
        // Two separate rectangles, each with a hole. Offset inward.
        // Verify each polygon keeps its own hole after re-pairing.
        let rect1 = Polygon2::rectangle(0.0, 0.0, 30.0, 30.0);
        let hole1 = vec![
            P2::new(10.0, 10.0),
            P2::new(10.0, 20.0),
            P2::new(20.0, 20.0),
            P2::new(20.0, 10.0),
        ]; // CW
        let rect2 = Polygon2::rectangle(50.0, 0.0, 80.0, 30.0);
        let hole2 = vec![
            P2::new(60.0, 10.0),
            P2::new(60.0, 20.0),
            P2::new(70.0, 20.0),
            P2::new(70.0, 10.0),
        ]; // CW

        let poly1 = Polygon2::with_holes(rect1.exterior, vec![hole1]);
        let poly2 = Polygon2::with_holes(rect2.exterior, vec![hole2]);

        // Offset each separately — both should retain their holes
        let r1 = offset_polygon(&poly1, 1.0);
        let r2 = offset_polygon(&poly2, 1.0);
        assert!(!r1.is_empty(), "First offset should succeed");
        assert!(!r2.is_empty(), "Second offset should succeed");

        // Each result should have holes
        let r1_holes: usize = r1.iter().map(|p| p.holes.len()).sum();
        let r2_holes: usize = r2.iter().map(|p| p.holes.len()).sum();
        assert!(
            r1_holes >= 1,
            "First polygon should keep its hole, got {} holes",
            r1_holes
        );
        assert!(
            r2_holes >= 1,
            "Second polygon should keep its hole, got {} holes",
            r2_holes
        );
    }

    #[test]
    fn test_offset_single_region_two_holes() {
        // One rect with two holes — both should stay attached after offset.
        let hole1 = vec![
            P2::new(5.0, 5.0),
            P2::new(5.0, 10.0),
            P2::new(10.0, 10.0),
            P2::new(10.0, 5.0),
        ]; // CW
        let hole2 = vec![
            P2::new(20.0, 5.0),
            P2::new(20.0, 10.0),
            P2::new(25.0, 10.0),
            P2::new(25.0, 5.0),
        ]; // CW
        let poly = Polygon2::with_holes(
            Polygon2::rectangle(0.0, 0.0, 30.0, 15.0).exterior,
            vec![hole1, hole2],
        );

        let results = offset_polygon(&poly, 1.0);
        assert!(!results.is_empty(), "Offset should succeed");

        let total_holes: usize = results.iter().map(|p| p.holes.len()).sum();
        assert!(
            total_holes >= 2,
            "Both holes should survive offset, got {} holes",
            total_holes
        );
    }

    #[test]
    fn test_point_in_polygon_basic() {
        let square = vec![
            P2::new(0.0, 0.0),
            P2::new(10.0, 0.0),
            P2::new(10.0, 10.0),
            P2::new(0.0, 10.0),
        ];
        assert!(point_in_polygon(&P2::new(5.0, 5.0), &square));
        assert!(!point_in_polygon(&P2::new(15.0, 5.0), &square));
        assert!(!point_in_polygon(&P2::new(-1.0, 5.0), &square));
    }

    #[test]
    fn test_largest_by_area_empty() {
        let polys: Vec<Polygon2> = Vec::new();
        assert!(largest_by_area(&polys).is_none());
    }

    #[test]
    fn test_largest_by_area_single() {
        let polys = vec![Polygon2::rectangle(0.0, 0.0, 10.0, 10.0)];
        let picked = largest_by_area(&polys).expect("single element is Some");
        assert_relative_eq!(picked.area(), 100.0);
    }

    #[test]
    fn test_largest_by_area_picks_largest() {
        let small = Polygon2::rectangle(0.0, 0.0, 5.0, 5.0);
        let large = Polygon2::rectangle(0.0, 0.0, 20.0, 20.0);
        let mid = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let polys = vec![small, large, mid];
        let picked = largest_by_area(&polys).expect("non-empty slice is Some");
        assert_relative_eq!(picked.area(), 400.0);
    }

    #[test]
    fn test_largest_by_area_tie_picks_last() {
        // Documents tie behavior: equal-area candidates resolve to the
        // *last* one in the slice (matches `Iterator::max_by` semantics).
        let a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let b = Polygon2::rectangle(100.0, 100.0, 110.0, 110.0); // same area, different position
        let polys = vec![a, b];
        let picked = largest_by_area(&polys).expect("non-empty slice is Some");
        assert_relative_eq!(picked.exterior[0].x, 100.0);
    }

    // --- self-intersection detection & repair (R1.5) ---

    #[test]
    fn test_bowtie_self_intersection() {
        // Figure-eight / bowtie: edges (0,0)-(10,10) and (10,0)-(0,10) cross
        // at the center; the other two edges don't.
        let bowtie = Polygon2::new(vec![
            P2::new(0.0, 0.0),
            P2::new(10.0, 10.0),
            P2::new(10.0, 0.0),
            P2::new(0.0, 10.0),
        ]);
        assert!(bowtie.has_self_intersection());

        let repaired = bowtie.repaired();
        assert!(
            !repaired.is_empty(),
            "repair should produce at least one simple polygon"
        );
        for piece in &repaired {
            assert!(
                !piece.has_self_intersection(),
                "repaired piece should be simple"
            );
        }
    }

    #[test]
    fn test_simple_square_no_self_intersection() {
        let sq = square(10.0);
        assert!(!sq.has_self_intersection());

        let repaired = sq.repaired();
        assert_eq!(
            repaired.len(),
            1,
            "non-intersecting input passes through unchanged"
        );
        assert_relative_eq!(repaired[0].area(), sq.area(), epsilon = 1e-9);
    }

    #[test]
    fn test_offset_polygon_r1_panic_repro_does_not_panic() {
        // The captured WANAKA terrain-slice input that used to panic
        // cavalier_contours (see offset_polygon's R1 doc comment) is
        // already exercised end-to-end by the integration test
        // `tests/offset_polygon_degenerate_inputs_r1.rs` (loads the same
        // asset via `common::repo_root`). This unit-level copy just
        // confirms the asset still parses from inside the crate's own
        // test harness and the offset call — now routed through the
        // R1.5 self-intersection repair first — still returns without
        // panicking.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../test_data/cavalier_panic_polygon_r1.json");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            // Asset not present in this checkout — nothing to assert.
            return;
        };
        let v: serde_json::Value = serde_json::from_str(&raw).expect("parse capture");
        let distance = v["distance"].as_f64().expect("distance");
        let ring = |val: &serde_json::Value| -> Vec<P2> {
            val.as_array()
                .expect("ring array")
                .iter()
                .map(|p| P2::new(p[0].as_f64().expect("x"), p[1].as_f64().expect("y")))
                .collect()
        };
        let mut poly = Polygon2::new(ring(&v["exterior"]));
        poly.closed = v["closed"].as_bool().unwrap_or(true);
        poly.holes = v["holes"]
            .as_array()
            .expect("holes array")
            .iter()
            .map(ring)
            .collect();

        let result = offset_polygon(&poly, distance);
        // The bar is "no panic" — result may legitimately be empty.
        tracing::info!(count = result.len(), "R1 panic-repro offset result");
    }

    // --- boolean ops (R1.6) ---

    #[test]
    fn test_union_overlapping_squares() {
        let a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let b = Polygon2::rectangle(5.0, 5.0, 15.0, 15.0);
        let result = a.union(&b);
        assert_eq!(
            result.len(),
            1,
            "overlapping squares should merge into one polygon"
        );
        assert_relative_eq!(result[0].area(), 175.0, epsilon = 1e-9);
        assert!(result[0].has_correct_winding());
    }

    #[test]
    fn test_intersection_overlapping_squares() {
        let a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let b = Polygon2::rectangle(5.0, 5.0, 15.0, 15.0);
        let result = a.intersection(&b);
        assert_eq!(result.len(), 1);
        assert_relative_eq!(result[0].area(), 25.0, epsilon = 1e-9);
        assert!(result[0].has_correct_winding());
    }

    #[test]
    fn test_difference_overlapping_squares_l_shape() {
        let a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let b = Polygon2::rectangle(5.0, 5.0, 15.0, 15.0);
        let result = a.difference(&b);
        assert_eq!(result.len(), 1);
        assert_relative_eq!(result[0].area(), 75.0, epsilon = 1e-9);
        assert!(result[0].has_correct_winding());
    }

    #[test]
    fn test_union_disjoint_squares() {
        let a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let b = Polygon2::rectangle(20.0, 20.0, 30.0, 30.0);
        let result = a.union(&b);
        assert_eq!(result.len(), 2, "disjoint squares stay separate polygons");
        for poly in &result {
            assert!(poly.has_correct_winding());
        }
    }

    #[test]
    fn test_difference_produces_hole() {
        let outer = Polygon2::rectangle(0.0, 0.0, 20.0, 20.0);
        let inner = Polygon2::rectangle(5.0, 5.0, 15.0, 15.0);
        let result = outer.difference(&inner);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].holes.len(), 1);
        assert_relative_eq!(result[0].area(), 400.0 - 100.0, epsilon = 1e-9);
        assert!(result[0].has_correct_winding());
    }

    #[test]
    fn test_union_all_merges_set() {
        let a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let b = Polygon2::rectangle(5.0, 5.0, 15.0, 15.0); // overlaps a
        let c = Polygon2::rectangle(30.0, 30.0, 40.0, 40.0); // disjoint
        let result = Polygon2::union_all(&[a, b, c]);
        assert_eq!(result.len(), 2, "a+b merge, c stays separate");
        let total_area: f64 = result.iter().map(Polygon2::area).sum();
        assert_relative_eq!(total_area, 175.0 + 100.0, epsilon = 1e-9);
        for poly in &result {
            assert!(poly.has_correct_winding());
        }
    }

    #[test]
    fn test_union_all_empty() {
        assert!(Polygon2::union_all(&[]).is_empty());
    }

    // --- contains_point_eps (R1.7) ---

    #[test]
    fn test_contains_point_eps_on_edge() {
        let sq = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let eps = 1e-6;
        assert!(sq.contains_point_eps(&P2::new(10.0, 5.0), eps));
    }

    #[test]
    fn test_contains_point_eps_just_outside() {
        let sq = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let eps = 1e-6;
        assert!(sq.contains_point_eps(&P2::new(10.0 + eps / 2.0, 5.0), eps));
    }

    #[test]
    fn test_contains_point_eps_far_outside() {
        let sq = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let eps = 1e-6;
        assert!(!sq.contains_point_eps(&P2::new(10.0 + eps * 10.0, 5.0), eps));
    }

    #[test]
    fn test_contains_point_eps_inside_hole_near_edge() {
        let hole = vec![
            P2::new(-3.0, -3.0),
            P2::new(-3.0, 3.0),
            P2::new(3.0, 3.0),
            P2::new(3.0, -3.0),
        ]; // CW
        let poly = Polygon2::with_holes(
            Polygon2::rectangle(-10.0, -10.0, 10.0, 10.0).exterior,
            vec![hole],
        );
        let eps = 1e-6;
        // Strictly inside the hole (excluded by strict containment) but
        // within eps of the hole's edge.
        let p = P2::new(3.0 - eps / 2.0, 0.0);
        assert!(
            !poly.contains_point(&p),
            "point should be excluded by strict containment"
        );
        assert!(poly.contains_point_eps(&p, eps));
    }

    // ── G-UNIFIEDCRASH: a ring that reduces to a point ───────────────────

    /// The minimal witness for the panic [`remove_redundant_contained`]
    /// contains, built so it cannot rot into a tautology.
    ///
    /// Three vertices on the X axis, all bulge-free, on a CLOSED polyline:
    ///
    /// * `p0`→`p1` are `1.5·eps` apart, so the library's leading
    ///   repeat-strip does NOT fire and `result` enters the main loop as
    ///   `None`;
    /// * `p1`→`p2` are `0.9·eps` apart and `p2`→`p0` are `0.6·eps` apart, so
    ///   BOTH main-loop iterations take the repeat-position `DiscardVertex`
    ///   arm and `result` is left holding exactly the one vertex
    ///   `copy_self()` seeded it with.
    ///
    /// The closed-polyline tail then finds `last() == at(0)` (they are the
    /// same vertex), calls `remove_last()`, and reads `pl.at(1)` out of the
    /// now-empty polyline. Pre-fix this test panicked with the live message
    /// *"index out of bounds: the len is 0 but the index is 1"*.
    #[test]
    fn a_ring_that_reduces_to_a_point_does_not_panic_g_unifiedcrash() {
        let eps = PLINE_POS_EQUAL_EPS;
        let mut ring: Polyline<f64> = Polyline::with_capacity(3, true);
        ring.add(0.0, 0.0, 0.0);
        ring.add(1.5 * eps, 0.0, 0.0);
        ring.add(0.6 * eps, 0.0, 0.0);

        // The property under test is that this RETURNS at all.
        let survivors = match remove_redundant_contained(&ring, eps) {
            RedundantOutcome::Unchanged => ring.vertex_count(),
            RedundantOutcome::Reduced(reduced) => reduced.vertex_count(),
            RedundantOutcome::Collapsed { .. } => 0,
        };
        assert!(
            survivors < 3,
            "a ring whose three vertices all sit inside one epsilon is a \
             POINT; the tidy must not hand it back as a usable ring \
             (survivors = {survivors})"
        );
    }

    /// The same witness through the production door: `tidy_offset_ring` is
    /// what [`RingGroup::offset`] runs on every polyline cavalier hands back,
    /// and a collapsed ring has to leave a trace rather than a hole in the
    /// cascade.
    #[test]
    fn a_collapsed_ring_is_dropped_and_reported_g_unifiedcrash() {
        let eps = PLINE_POS_EQUAL_EPS;
        let mut ring: Polyline<f64> = Polyline::with_capacity(3, true);
        ring.add(0.0, 0.0, 0.0);
        ring.add(1.5 * eps, 0.0, 0.0);
        ring.add(0.6 * eps, 0.0, 0.0);

        let mut failure: Option<OffsetFailure> = None;
        assert!(
            tidy_offset_ring(ring, &mut failure).is_none(),
            "a ring that reduces to a point must not survive the tidy"
        );
        assert!(
            matches!(failure, Some(OffsetFailure::LibraryFailure { .. })),
            "a contained dependency panic must reach the failure channel, \
             got {failure:?}"
        );
    }

    /// The containment is only allowed to trigger on the degenerate case: an
    /// ordinary ring still goes through `remove_redundant` and still comes
    /// back with its geometry, so nothing about the working parameter sets
    /// moves.
    #[test]
    fn an_ordinary_ring_is_untouched_by_the_containment() {
        let mut ring: Polyline<f64> = Polyline::with_capacity(4, true);
        ring.add(0.0, 0.0, 0.0);
        ring.add(10.0, 0.0, 0.0);
        ring.add(10.0, 10.0, 0.0);
        ring.add(0.0, 10.0, 0.0);

        let mut failure: Option<OffsetFailure> = None;
        let tidied = tidy_offset_ring(ring, &mut failure);
        let tidied = tidied.expect("a square is not a collapsed ring");
        assert_eq!(tidied.vertex_count(), 4);
        assert!(failure.is_none(), "no panic, no failure: {failure:?}");
    }
}

/// G-RAYCASTSLAB: the slab index gives the same bit as the HEAD ray cast.
///
/// The oracle is a frozen copy of `point_in_polygon` and
/// `Polygon2::contains_point` at commit 07ef4ba37 (polygon.rs:1888-1908 and
/// :301-309). The copy inlines the crossing expression and does not call
/// [`crosses`], so a change of the shared predicate goes red here.
/// Design: `planning/sim_perf_2026-12-09/GEN_DROPCUTTER2_DESIGN.md` §4.
#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod g_raycastslab {
    use super::*;
    use crate::geometry::region_set::RegionSet;

    /// Frozen copy of `point_in_polygon` at 07ef4ba37. Do not edit.
    fn oracle_point_in_polygon(point: &P2, polygon: &[P2]) -> bool {
        let n = polygon.len();
        if n < 3 {
            return false;
        }
        let mut inside = false;
        for i in 0..n {
            let pi = &polygon[i];
            let pj = &polygon[(i + n - 1) % n];
            if ((pi.y > point.y) != (pj.y > point.y))
                && (point.x < (pj.x - pi.x) * (point.y - pi.y) / (pj.y - pi.y) + pi.x)
            {
                inside = !inside;
            }
        }
        inside
    }

    /// Frozen copy of `Polygon2::contains_point` at 07ef4ba37. Do not edit.
    fn oracle_contains_point(poly: &Polygon2, p: &P2) -> bool {
        if !poly.bbox_may_contain(p) {
            return false;
        }
        if !oracle_point_in_polygon(p, &poly.exterior) {
            return false;
        }
        !poly.holes.iter().any(|h| oracle_point_in_polygon(p, h))
    }

    /// SplitMix64: a small seeded generator (the crate has no `rand`).
    struct Rng(u64);

    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        /// Uniform in [0, 1).
        fn unit(&mut self) -> f64 {
            (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
        }

        fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.unit()
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next_u64() % n as u64) as usize
        }
    }

    /// A star-shaped ring of `k` vertices around `(cx, cy)`.
    fn star(rng: &mut Rng, k: usize, cx: f64, cy: f64, r: f64) -> Vec<P2> {
        let mut angles: Vec<f64> = (0..k)
            .map(|_| rng.range(0.0, std::f64::consts::TAU))
            .collect();
        angles.sort_by(f64::total_cmp);
        angles
            .into_iter()
            .map(|a| {
                let rr = r * rng.range(0.2, 1.0);
                P2::new(cx + rr * a.cos(), cy + rr * a.sin())
            })
            .collect()
    }

    /// A ring of `k` random points on a small integer grid: many
    /// horizontal, vertical and collinear edges, repeated vertices and
    /// points exactly on edges.
    fn grid_ring(rng: &mut Rng, k: usize, size: usize, scale: f64) -> Vec<P2> {
        (0..k)
            .map(|_| {
                P2::new(
                    rng.below(size) as f64 * scale,
                    rng.below(size) as f64 * scale,
                )
            })
            .collect()
    }

    /// A rectangle with `per_side` collinear points on each side, and
    /// every third vertex repeated.
    fn collinear_rect(per_side: usize, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        let mut out = Vec::new();
        let t = |i: usize| i as f64 / per_side as f64;
        for i in 0..per_side {
            out.push(P2::new(x0 + (x1 - x0) * t(i), y0));
        }
        for i in 0..per_side {
            out.push(P2::new(x1, y0 + (y1 - y0) * t(i)));
        }
        for i in 0..per_side {
            out.push(P2::new(x1 - (x1 - x0) * t(i), y1));
        }
        for i in 0..per_side {
            out.push(P2::new(x0, y1 - (y1 - y0) * t(i)));
        }
        let mut dup = Vec::new();
        for (i, p) in out.into_iter().enumerate() {
            dup.push(p);
            if i % 3 == 0 {
                dup.push(p);
            }
        }
        dup
    }

    /// The named polygon cases of one seed.
    fn cases(seed: u64) -> Vec<(String, Polygon2)> {
        let mut rng = Rng(seed);
        let mut out: Vec<(String, Polygon2)> = Vec::new();
        // Rings of 0, 1, 2 and 3 points.
        for k in 0..=3 {
            out.push((
                format!("tiny{k}"),
                Polygon2::new(star(&mut rng, k, 0.0, 0.0, 5.0)),
            ));
        }
        // Stars at three scales, with and without holes.
        for (tag, scale, k) in [
            ("unit", 1.0, 40),
            ("tiny", 1e-9, 60),
            ("huge", 1e12, 60),
            ("big_n", 10.0, 3000),
        ] {
            let ext = star(&mut rng, k, scale * 0.3, -scale * 0.7, scale * 10.0);
            out.push((format!("star_{tag}"), Polygon2::new(ext.clone())));
            let holes = vec![
                star(&mut rng, 12, scale * 0.3, -scale * 0.7, scale * 1.5),
                collinear_rect(5, scale * 2.5, -scale * 0.2, scale * 3.5, scale * 0.6),
            ];
            out.push((
                format!("star_{tag}_holes"),
                Polygon2::with_holes(ext, holes),
            ));
        }
        // Grid rings: self-crossing, collinear, horizontal, vertical, repeated.
        for k in [4, 9, 30, 200] {
            let ext = grid_ring(&mut rng, k, 8, 1.0);
            let hole = grid_ring(&mut rng, 6, 8, 1.0);
            out.push((format!("grid{k}"), Polygon2::with_holes(ext, vec![hole])));
        }
        out.push((
            "grid_fine".to_owned(),
            Polygon2::new(grid_ring(&mut rng, 120, 40, 0.1)),
        ));
        out.push((
            "collinear".to_owned(),
            Polygon2::new(collinear_rect(50, -3.0, -2.0, 7.0, 4.0)),
        ));
        // Zero height: every y equal.
        out.push((
            "zero_height".to_owned(),
            Polygon2::new(vec![
                P2::new(0.0, 1.0),
                P2::new(3.0, 1.0),
                P2::new(5.0, 1.0),
                P2::new(2.0, 1.0),
            ]),
        ));
        // A thin spike: one tall edge beside many short ones.
        let mut spike = star(&mut rng, 80, 0.0, 0.0, 1.0);
        spike.insert(10, P2::new(0.01, 500.0));
        out.push(("spike".to_owned(), Polygon2::new(spike)));
        // Signed zeros and edges with one end at y = 0.
        out.push((
            "signed_zero".to_owned(),
            Polygon2::new(vec![
                P2::new(-1.0, -0.0),
                P2::new(1.0, 0.0),
                P2::new(1.0, 2.0),
                P2::new(0.0, -0.0),
                P2::new(-1.0, 2.0),
            ]),
        ));
        // `y - y0` overflows to infinity.
        out.push((
            "overflow".to_owned(),
            Polygon2::new(vec![
                P2::new(0.0, -1e308),
                P2::new(1.0, -1e308),
                P2::new(1.0, 1e308),
                P2::new(0.5, 0.0),
                P2::new(0.0, 1e308),
            ]),
        ));
        // A subnormal height: `m / range` is not finite.
        out.push((
            "subnormal".to_owned(),
            Polygon2::new(vec![
                P2::new(0.0, 0.0),
                P2::new(1.0, 0.0),
                P2::new(1.0, 5e-324),
                P2::new(0.5, 0.0),
                P2::new(0.0, 5e-324),
            ]),
        ));
        // Non-finite vertices. The NaN-y case has one end above the
        // other: the y clause is true and only the x term stops the toggle.
        let base = star(&mut rng, 24, 0.0, 0.0, 4.0);
        let poison = |i: usize, p: P2| {
            let mut r = base.clone();
            r[i] = p;
            r
        };
        out.push((
            "nan_x".to_owned(),
            Polygon2::new(poison(3, P2::new(f64::NAN, 1.0))),
        ));
        out.push((
            "nan_y".to_owned(),
            Polygon2::new(poison(5, P2::new(0.5, f64::NAN))),
        ));
        out.push((
            "nan_y_hole".to_owned(),
            Polygon2::with_holes(
                collinear_rect(4, -6.0, -6.0, 6.0, 6.0),
                vec![poison(7, P2::new(0.0, f64::NAN))],
            ),
        ));
        out.push((
            "inf_y".to_owned(),
            Polygon2::new(poison(2, P2::new(1.0, f64::INFINITY))),
        ));
        out.push((
            "neg_inf_y".to_owned(),
            Polygon2::new(poison(9, P2::new(-2.0, f64::NEG_INFINITY))),
        ));
        out.push((
            "inf_x".to_owned(),
            Polygon2::new(poison(4, P2::new(f64::INFINITY, 0.3))),
        ));
        let mut two_inf = base.clone();
        two_inf[1] = P2::new(0.0, f64::INFINITY);
        two_inf[2] = P2::new(1.0, f64::NEG_INFINITY);
        two_inf[6] = P2::new(f64::NAN, f64::INFINITY);
        out.push(("mixed_non_finite".to_owned(), Polygon2::new(two_inf)));
        out.push((
            "all_nan_y".to_owned(),
            Polygon2::new(vec![
                P2::new(0.0, f64::NAN),
                P2::new(1.0, f64::NAN),
                P2::new(1.0, f64::NAN),
            ]),
        ));
        out
    }

    fn mid(a: &P2, b: &P2) -> P2 {
        P2::new(0.5 * (a.x + b.x), 0.5 * (a.y + b.y))
    }

    /// The query points of one polygon.
    fn points(rng: &mut Rng, poly: &Polygon2) -> Vec<P2> {
        let mut out = Vec::new();
        let rings: Vec<&Vec<P2>> = std::iter::once(&poly.exterior)
            .chain(poly.holes.iter())
            .collect();
        let finite: Vec<&P2> = rings
            .iter()
            .flat_map(|r| r.iter())
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .collect();
        let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, 1.0f64, 1.0f64);
        if let Some(first) = finite.first() {
            (x0, y0, x1, y1) = (first.x, first.y, first.x, first.y);
            for p in &finite {
                x0 = x0.min(p.x);
                y0 = y0.min(p.y);
                x1 = x1.max(p.x);
                y1 = y1.max(p.y);
            }
        }
        let w = (x1 - x0).max(y1 - y0).max(1e-300);
        let dense = finite.len() <= 120;
        for ring in &rings {
            let n = ring.len();
            for (i, v) in ring.iter().enumerate() {
                out.push(*v);
                if !dense && i % 7 != 0 {
                    continue;
                }
                // The y of a vertex: left of, on and right of every vertex.
                let ys = v.y;
                let others: Vec<f64> = if dense {
                    finite.iter().map(|p| p.x).collect()
                } else {
                    vec![v.x]
                };
                for ox in others {
                    out.push(P2::new(ox, ys));
                    out.push(P2::new(ox - w * 1e-3, ys));
                    out.push(P2::new(ox + w * 1e-3, ys));
                }
                out.push(P2::new(v.x.next_down(), v.y));
                out.push(P2::new(v.x.next_up(), v.y));
                out.push(P2::new(v.x, v.y.next_down()));
                out.push(P2::new(v.x, v.y.next_up()));
                out.push(P2::new(x0 - w, ys));
                if n > 0 {
                    out.push(mid(v, &ring[(i + n - 1) % n]));
                }
            }
            // Slab limits and one ulp on each side of them.
            let slabs = RingSlabs::new(ring);
            if slabs.slab_count > 1 {
                for k in 0..=slabs.slab_count {
                    let y = slabs.y0 + k as f64 / slabs.inv_h;
                    for yy in [y.next_down(), y, y.next_up()] {
                        out.push(P2::new(rng.range(x0, x1), yy));
                        out.push(P2::new(x0 - w, yy));
                    }
                }
            }
        }
        for _ in 0..400 {
            out.push(P2::new(
                rng.range(x0 - w, x1 + w),
                rng.range(y0 - w, y1 + w),
            ));
        }
        let mid_x = 0.5 * (x0 + x1);
        let mid_y = 0.5 * (y0 + y1);
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            out.push(P2::new(v, mid_y));
            out.push(P2::new(mid_x, v));
            out.push(P2::new(v, v));
        }
        out.push(P2::new(mid_x, -0.0));
        out.push(P2::new(mid_x, 0.0));
        out.push(P2::new(-0.0, -0.0));
        out
    }

    fn describe(p: &P2) -> String {
        format!(
            "({:?}, {:?}) bits ({:#x}, {:#x})",
            p.x,
            p.y,
            p.x.to_bits(),
            p.y.to_bits()
        )
    }

    /// The points checked, and the rings with more than one slab.
    fn check_seed(seed: u64) -> (usize, usize) {
        let mut rng = Rng(seed ^ 0xA5A5_5A5A_DEAD_BEEF);
        let polys = cases(seed);
        let mut checked = 0;
        let mut multi_slab = 0;
        for (name, poly) in &polys {
            let slabs = PolygonSlabs::new(poly);
            let indexed = IndexedPolygon::new(poly);
            let rings: Vec<(&Vec<P2>, &RingSlabs)> =
                std::iter::once((&poly.exterior, &slabs.exterior))
                    .chain(poly.holes.iter().zip(slabs.holes.iter()))
                    .collect();
            for (ring, rs) in &rings {
                let n = ring.len();
                multi_slab += usize::from(rs.slab_count > 1);
                assert!(
                    rs.edges.len() <= 3 * n + 3,
                    "seed {seed} case {name}: {} slab entries for n = {n}",
                    rs.edges.len()
                );
                assert!(rs.entry_total() <= 4 * n + 3, "seed {seed} case {name}");
            }
            for p in points(&mut rng, poly) {
                for (k, (ring, rs)) in rings.iter().enumerate() {
                    let want = oracle_point_in_polygon(&p, ring);
                    let got = rs.contains(ring, &p);
                    assert_eq!(
                        got,
                        want,
                        "seed {seed} case {name} ring {k}: RingSlabs {got} vs oracle {want} at {}",
                        describe(&p)
                    );
                }
                let want = oracle_contains_point(poly, &p);
                let got = slabs.contains(poly, &p);
                assert_eq!(
                    got,
                    want,
                    "seed {seed} case {name}: PolygonSlabs {got} vs oracle {want} at {}",
                    describe(&p)
                );
                assert_eq!(
                    indexed.contains(&p),
                    want,
                    "seed {seed} case {name}: IndexedPolygon at {}",
                    describe(&p)
                );
                assert_eq!(
                    poly.contains_point(&p),
                    want,
                    "seed {seed} case {name}: contains_point at {}",
                    describe(&p)
                );
                checked += 1;
            }
        }
        (checked, multi_slab)
    }

    #[test]
    fn the_slab_index_gives_the_bit_of_the_full_ray_cast() {
        let mut total = 0;
        let mut multi_slab = 0;
        for seed in 0..6u64 {
            let (checked, multi) = check_seed(seed);
            total += checked;
            multi_slab += multi;
        }
        assert!(total > 50_000, "too few points checked: {total}");
        // Most rings must take the indexed path, not the one-slab path.
        assert!(
            multi_slab >= 6 * 20,
            "too few rings with slabs: {multi_slab}"
        );
    }

    /// A region set of disjoint polygons, one of them with a hole: the
    /// set gives the bit of the oracle `any`, and a clone gives the same.
    #[test]
    fn a_region_set_gives_the_bit_of_the_oracle_any() {
        for seed in 0..4u64 {
            let mut rng = Rng(seed.wrapping_mul(0x1234_5678_9ABC_DEF1));
            let regions = vec![
                Polygon2::new(star(&mut rng, 30, 0.0, 0.0, 3.0)),
                Polygon2::with_holes(
                    collinear_rect(6, 10.0, -2.0, 16.0, 4.0),
                    vec![collinear_rect(3, 12.0, 0.0, 14.0, 2.0)],
                ),
                Polygon2::new(grid_ring(&mut rng, 40, 8, 1.0)),
                Polygon2::new(Vec::new()),
            ];
            let set = RegionSet::from_slice(&regions);
            let mut queries = Vec::new();
            for r in &regions {
                queries.extend(points(&mut rng, r));
            }
            for _ in 0..2000 {
                queries.push(P2::new(rng.range(-5.0, 20.0), rng.range(-5.0, 10.0)));
            }
            // The hole of region 1, and points of region 1 outside region 0's box.
            queries.push(P2::new(13.0, 1.0));
            queries.push(P2::new(11.0, 3.5));
            let clone_before = set.clone();
            for p in &queries {
                let want = regions.iter().any(|r| oracle_contains_point(r, p));
                assert_eq!(
                    set.contains(p),
                    want,
                    "seed {seed}: RegionSet at {}",
                    describe(p)
                );
            }
            let clone_after = set.clone();
            for p in &queries {
                let want = regions.iter().any(|r| oracle_contains_point(r, p));
                assert_eq!(
                    clone_before.contains(p),
                    want,
                    "seed {seed}: clone before build"
                );
                assert_eq!(
                    clone_after.contains(p),
                    want,
                    "seed {seed}: clone after build"
                );
            }
        }
    }

    /// The `Debug` text of a region set is the text of the old derive (the
    /// regions only), before and after the first query. The `bbox_cache`
    /// of each `Polygon2` shows in that text, as it did at HEAD.
    #[test]
    fn the_region_set_debug_text_has_no_index() {
        let regions = vec![Polygon2::rectangle(0.0, 0.0, 1.0, 1.0)];
        let set = RegionSet::from_slice(&regions);
        assert_eq!(
            format!("{set:?}"),
            format!("RegionSet {{ regions: {regions:?} }}")
        );
        assert!(set.contains(&P2::new(0.5, 0.5)));
        let after = format!("{set:?}");
        assert_eq!(after, format!("RegionSet {{ regions: {regions:?} }}"));
        assert!(!after.contains("slabs"), "{after}");
    }
}

/// G-RINGCAP: the one checked owner of a closed offset output. It drops an
/// inverted, grown or broken loop and an orphan hole as a reported
/// collapse, and keeps every valid loop.
/// Report: `planning/territory_finish_2026-12-20/ringfix_report_2026-12-20.md`.
#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod g_ringcap {
    use super::*;

    /// A closed square loop with the centre `(cx, cy)` and the half side
    /// `h`, CCW when `ccw`.
    fn square_loop(cx: f64, cy: f64, h: f64, ccw: bool) -> Polyline<f64> {
        let mut corners = vec![
            (cx - h, cy - h),
            (cx + h, cy - h),
            (cx + h, cy + h),
            (cx - h, cy + h),
        ];
        if !ccw {
            corners.reverse();
        }
        let mut pl = Polyline::with_capacity(4, true);
        for (x, y) in corners {
            pl.add(x, y, 0.0);
        }
        pl
    }

    /// The same square as an open polyline whose end stops `gap` short of
    /// its start.
    fn open_square(h: f64, gap: f64) -> Polyline<f64> {
        let mut pl = Polyline::with_capacity(5, false);
        for (x, y) in [(-h, -h), (h, -h), (h, h), (-h, h), (-h, -h + gap)] {
            pl.add(x, y, 0.0);
        }
        pl
    }

    fn is_collapse(failure: Option<&OffsetFailure>, text: &str) -> bool {
        matches!(failure, Some(OffsetFailure::LibraryFailure { assertion }) if assertion == text)
    }

    #[test]
    fn an_inward_offset_keeps_a_smaller_loop_of_the_same_sense() {
        let input = OffsetInput::of(&square_loop(0.0, 0.0, 5.0, true), &[]);
        let mut failure = None;
        let kept =
            input.keep_valid_loops(1.0, vec![square_loop(0.0, 0.0, 4.0, true)], &mut failure);
        assert_eq!(kept.len(), 1);
        assert!(failure.is_none());
    }

    #[test]
    fn an_inward_offset_drops_an_inverted_loop() {
        let input = OffsetInput::of(&square_loop(0.0, 0.0, 5.0, true), &[]);
        let mut failure = None;
        let kept = input.keep_valid_loops(
            1.0,
            vec![
                square_loop(0.0, 0.0, 4.0, true),
                square_loop(3.0, 3.0, 0.5, false),
            ],
            &mut failure,
        );
        assert_eq!(
            kept.len(),
            1,
            "the CW loop of a CCW input with no hole goes"
        );
        assert!(kept[0].area() > 0.0);
        assert!(is_collapse(failure.as_ref(), INVERTED_OFFSET_LOOP));
    }

    #[test]
    fn an_inward_offset_drops_a_loop_larger_than_its_input() {
        let input = OffsetInput::of(&square_loop(0.0, 0.0, 5.0, true), &[]);
        let mut failure = None;
        let kept =
            input.keep_valid_loops(1.0, vec![square_loop(0.0, 0.0, 6.0, true)], &mut failure);
        assert!(kept.is_empty());
        assert!(is_collapse(failure.as_ref(), INVERTED_OFFSET_LOOP));
    }

    /// The rule reads the input orientation: on a CW input a negative
    /// distance shrinks, so a CW output is valid and a CCW output is not.
    #[test]
    fn the_inward_sense_comes_from_the_input_orientation() {
        let input = OffsetInput::of(&square_loop(0.0, 0.0, 5.0, false), &[]);
        let mut failure = None;
        let kept = input.keep_valid_loops(
            -1.0,
            vec![
                square_loop(0.0, 0.0, 4.0, false),
                square_loop(3.0, 3.0, 0.5, true),
            ],
            &mut failure,
        );
        assert_eq!(kept.len(), 1);
        assert!(kept[0].area() < 0.0);
        assert!(is_collapse(failure.as_ref(), INVERTED_OFFSET_LOOP));
    }

    /// With a hole, the offset that shrinks the exterior grows the hole: an
    /// output of the hole sense is valid. On the outward offset the hole
    /// shrinks and must not grow past the largest input hole.
    #[test]
    fn a_hole_reverses_the_inward_sense() {
        let exterior = square_loop(0.0, 0.0, 5.0, true);
        let hole = square_loop(0.0, 0.0, 1.0, false);
        let input = OffsetInput::of(&exterior, std::slice::from_ref(&hole));
        let mut failure = None;
        let kept =
            input.keep_valid_loops(0.5, vec![square_loop(0.0, 0.0, 1.5, false)], &mut failure);
        assert_eq!(kept.len(), 1, "a grown hole stays");
        assert!(failure.is_none());
        let kept = input.keep_valid_loops(
            -0.5,
            vec![
                square_loop(0.0, 0.0, 0.5, false),
                square_loop(0.0, 0.0, 1.5, false),
            ],
            &mut failure,
        );
        assert_eq!(
            kept.len(),
            1,
            "a shrunk hole stays; a hole larger than its input goes"
        );
        assert!(is_collapse(failure.as_ref(), INVERTED_OFFSET_LOOP));
    }

    #[test]
    fn an_open_loop_closes_on_a_small_gap_and_goes_on_a_large_one() {
        let input = OffsetInput::of(&square_loop(0.0, 0.0, 5.0, true), &[]);
        let mut failure = None;
        let small = FlattenPolicy::UNTOLERANCED_MM / 2.0;
        let kept = input.keep_valid_loops(1.0, vec![open_square(4.0, small)], &mut failure);
        assert_eq!(kept.len(), 1);
        assert!(kept[0].is_closed());
        assert!(failure.is_none());
        let large = FlattenPolicy::UNTOLERANCED_MM * 2.0;
        let kept = input.keep_valid_loops(1.0, vec![open_square(4.0, large)], &mut failure);
        assert!(kept.is_empty());
        assert!(is_collapse(failure.as_ref(), INVERTED_OFFSET_LOOP));
    }

    /// The compensation ruling: a hole that no boundary contains is never
    /// attached to a boundary (HEAD attached it to the first one, and a
    /// pocket cut it as a phantom island).
    #[test]
    fn an_orphan_hole_is_dropped_and_reported_never_attached() {
        let boundaries = vec![square_loop(0.0, 0.0, 5.0, true)];
        let holes = vec![
            square_loop(0.0, 0.0, 1.0, false),
            square_loop(20.0, 0.0, 1.0, false),
        ];
        let mut failure = None;
        let groups = pair_offset_holes(
            boundaries,
            holes,
            FlattenPolicy::untoleranced(),
            &mut failure,
        );
        assert_eq!(groups.len(), 1);
        let holes: Vec<f64> = groups
            .iter()
            .flat_map(|g| g.holes.iter().map(PlineSource::area))
            .collect();
        assert_eq!(holes.len(), 1, "only the contained hole is attached");
        assert!(is_collapse(failure.as_ref(), ORPHAN_OFFSET_HOLE));
    }

    #[test]
    fn a_hole_with_no_boundary_is_reported() {
        let mut failure = None;
        let groups = pair_offset_holes(
            Vec::new(),
            vec![square_loop(0.0, 0.0, 1.0, false)],
            FlattenPolicy::untoleranced(),
            &mut failure,
        );
        assert!(groups.is_empty());
        assert!(is_collapse(failure.as_ref(), ORPHAN_OFFSET_HOLE));
    }
}

/// G-RINGDROP: the unit scale of the closed offset.
#[cfg(test)]
mod g_ringdrop {
    use super::*;
    use cavalier_contours::core::math::{LineLineIntr, Vector2, line_line_intr};

    /// `line_line_intr` of the segments `a` and `b` (mm) in units of
    /// `1 / units` mm, with the epsilon of this module.
    fn intersect(a: [(f64, f64); 2], b: [(f64, f64); 2], units: f64) -> LineLineIntr<f64> {
        let [v1, v2] = a.map(|(x, y)| Vector2::new(x * units, y * units));
        let [u1, u2] = b.map(|(x, y)| Vector2::new(x * units, y * units));
        line_line_intr(v1, v2, u1, u2, PLINE_POS_EQUAL_EPS)
    }

    /// The behaviour of the library that the unit scale corrects.
    #[test]
    fn cavalier_compares_a_cross_product_with_a_length() {
        // Two segments of 0.003 mm that cross at 90 degrees in their middle.
        // The cross product is 9e-6, under 1e-5.
        let h = 0.0015;
        let (a, b) = ([(-h, 0.0), (h, 0.0)], [(0.0, -h), (0.0, h)]);
        // In mm the library gives an end of the first segment.
        let in_the_middle = |r: LineLineIntr<f64>| {
            matches!(r, LineLineIntr::TrueIntersect { seg1_t, seg2_t }
                if (seg1_t - 0.5).abs() < 1e-9 && (seg2_t - 0.5).abs() < 1e-9)
        };
        assert!(!in_the_middle(intersect(a, b, 1.0)));
        assert!(in_the_middle(intersect(a, b, OFFSET_UNITS_PER_MM)));

        // Two offset segments of 0.02 mm at a joint that turns by 0.022 rad,
        // at the distance 3 mm. The joint is almost straight, and "no
        // intersect" is the answer that gives a half circle there.
        let (s, turn, d) = (0.02_f64, 0.022_f64, 3.0_f64);
        assert!(
            s * s * turn < PLINE_POS_EQUAL_EPS && s * d * turn * turn / 2.0 > PLINE_POS_EQUAL_EPS
        );
        let start = (s - d * turn.sin(), d * turn.cos());
        let end = (start.0 + s * turn.cos(), start.1 + s * turn.sin());
        let (a, b) = ([(0.0, d), (s, d)], [start, end]);
        assert!(matches!(intersect(a, b, 1.0), LineLineIntr::NoIntersect));
        assert!(!matches!(
            intersect(a, b, OFFSET_UNITS_PER_MM),
            LineLineIntr::NoIntersect
        ));
    }

    /// The derivation in the doc of [`OFFSET_UNITS_PER_MM`].
    #[test]
    fn offset_units_follow_from_the_shortest_segment() {
        let step = *crate::tool::ToolDimension::Diameter.ui_range(1.0).end();
        let holds = |units: f64| {
            let limit = PLINE_POS_EQUAL_EPS / units.powi(2);
            2.0 * FlattenPolicy::MIN_DEVIATION_MM.powi(3) >= limit * step
        };
        assert!(holds(OFFSET_UNITS_PER_MM));
        assert!(!holds(OFFSET_UNITS_PER_MM / 2.0));
        assert_eq!(OFFSET_UNITS_PER_MM.log2().fract(), 0.0);
    }

    /// The normal path: each ring of a dense cascade comes from the FIRST
    /// attempt, and it passes the distance check that a retry must pass.
    #[test]
    fn each_ring_of_the_normal_path_lies_at_its_distance() {
        for (r, a, ka, b, kb, n) in [
            (40.0, 0.6, 7.0, 0.25, 23.0, 1400_u32),
            (40.0, 6.0, 7.0, 0.0, 1.0, 1400),
            (25.0, 1.5, 5.0, 0.4, 31.0, 700),
        ] {
            let mut ring = Polyline::with_capacity(n as usize, true);
            for i in 0..n {
                let t = std::f64::consts::TAU * f64::from(i) / f64::from(n);
                let q: f64 = r + a * f64::sin(ka * t) + b * f64::cos(kb * t);
                ring.add(q * t.cos(), q * t.sin(), 0.0);
            }
            let mut groups = vec![RingGroup {
                boundary: ring,
                holes: Vec::new(),
            }];
            let mut steps = 0;
            while !groups.is_empty() && steps < 100 {
                let distance = if steps == 0 { 3.0 } else { 2.0 };
                let mut next = Vec::new();
                for g in &groups {
                    let input = OffsetInput::of(&g.boundary, &g.holes);
                    let (out, lost) = offset_attempt(
                        &input,
                        &g.boundary,
                        &g.holes,
                        distance,
                        SLICE_JOIN_EPS_MM,
                        OffsetDoor::Cascade,
                    );
                    assert!(lost.is_none(), "step {steps} of n = {n}: {lost:?}");
                    assert!(
                        loops_lie_at_distance(&input, &g.boundary, &g.holes, distance, &out),
                        "step {steps} of n = {n}"
                    );
                    next.extend(out);
                }
                groups = next;
                steps += 1;
            }
            assert!(steps > 5 && groups.is_empty(), "{steps} steps");
        }
    }
}
