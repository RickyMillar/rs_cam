//! Machining boundary and tool containment.
//!
//! Provides boundary offset for tool containment modes (center, inside, outside),
//! toolpath clipping to keep moves within a boundary polygon, and model
//! silhouette extraction for automatic machining boundaries.

use crate::feeds::entry_rule::EntryPlungeFeed;
use crate::geo::{P2, P3};
use crate::geometry::marching_squares::{cell_case, cell_segments};
use crate::mesh::TriangleMesh;
use crate::polygon::{Polygon2, detect_containment};
use crate::toolpath::{MoveIntent, MoveType, Toolpath};
use crate::trace::toolpath_spans::AnnotatedToolpath;
use crate::trace::transform_provenance::{ReconcileSet, Transformed};

// ── P29-8e: the clip re-entries ─────────────────────────────────────────

/// The re-entry descents of a clip (P29-8e): the index of each vertical
/// descent that a clip walk emitted where a cut comes back into the
/// allowed region, sorted, into the walk's output. A clip that runs after
/// another clip maps the list of the earlier clip through its own walk.
///
/// The entry step after the clips
/// (`compute::execute::enter_clip_reentries`) reads this list; it does not
/// test the move shape. The field is private: only [`clip_walk`] writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipReentries(Vec<usize>);

impl ClipReentries {
    /// The indices of the re-entry descents, sorted.
    #[must_use]
    pub fn indices(&self) -> &[usize] {
        &self.0
    }

    /// True when the clips emitted no re-entry descent.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The number of re-entry descents.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    fn contains(&self, index: usize) -> bool {
        self.0.binary_search(&index).is_ok()
    }

    /// Record the output index `index`. The walk emits in order, so the
    /// list stays sorted.
    fn record(&mut self, index: usize) {
        debug_assert!(self.0.last().is_none_or(|last| *last < index));
        self.0.push(index);
    }

    /// One move was put in front of the output at `at` (the K3 start
    /// rapid): every index at or after it moves up by `by`.
    pub(crate) fn shift_from(&mut self, at: usize, by: usize) {
        for index in &mut self.0 {
            if *index >= at {
                *index += by;
            }
        }
    }
}

/// The output of a clip door before the reconcile (P29-8e): the C1
/// transform and the re-entries of the walk. [`Self::reconcile`] gives the
/// one value that leaves a clip, [`Reentering`].
#[must_use = "reconcile the clip, then send its re-entries through the entry step"]
pub struct Clipped {
    transformed: Transformed,
    reentries: ClipReentries,
}

impl Clipped {
    /// The two clip doors (this file and `compute::obstacle`) build it.
    pub(crate) fn new(transformed: Transformed, reentries: ClipReentries) -> Self {
        Self {
            transformed,
            reentries,
        }
    }

    /// Hand the clip's index mapping to every channel (C1), and keep the
    /// re-entries.
    pub fn reconcile(self, channels: &mut ReconcileSet<'_>) -> Reentering {
        Reentering {
            annotated: self.transformed.reconcile(channels).into_inner(),
            reentries: self.reentries,
        }
    }
}

/// A clipped toolpath whose re-entry descents have not met the entry rule
/// yet (P29-8e, operator intent: a new clip cannot skip the entry rule).
///
/// The toolpath leaves this value only through the entry step
/// (`compute::execute::enter_clip_reentries`, which reads the op's resolved
/// entry) or through [`Self::stay_plunges`], which names why the descents
/// stay straight plunges. The next clip takes this value, so it maps the
/// re-entries of the clip before it.
#[must_use = "send the re-entries through the entry step, or name why they stay plunges"]
#[derive(Debug)]
pub struct Reentering {
    annotated: AnnotatedToolpath,
    reentries: ClipReentries,
}

/// Why the re-entry descents of a clip stay straight plunges with no entry
/// step (P29-8e). Review 2026-11-15 F9: crate-private, and the reason of
/// no operation exists only in a test build, so a new product door cannot
/// leave its re-entries as plunges by naming it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlungesStay {
    /// No operation and so no entry rule: a test or a probe of the clip
    /// alone.
    #[cfg(any(test, feature = "test-support"))]
    NoOperation,
    /// The K1 obstacle backstop after the entry-descent split. A vertical
    /// descent keeps the tool in a column that the obstacle check allowed;
    /// a ramp after the last obstacle clip would have no check.
    ObstacleBackstop,
    /// A rest-driven surface pass: the entry-descent split ramps these
    /// descents on the rest stock (`dressup::RestEntryRamp`, the rest arm of
    /// the entry step, G-ISOCLIPENTRY).
    RestEntryRamp,
    /// A surface-riding op on fresh stock (lead ruling Q10, P29-8e): its
    /// ramp is the zigzag along one direction that only a Z clip holds, and
    /// no clip runs after the entry step, so the re-entry stays the straight
    /// plunge of HEAD.
    SurfaceProbe,
}

impl Reentering {
    /// A toolpath before any clip, or one whose re-entries all met the
    /// entry rule: no open re-entry. Review 2026-11-15 F9: crate-private;
    /// a test outside the crate takes [`Self::none_for_tests`].
    pub(crate) fn none(annotated: AnnotatedToolpath) -> Self {
        Self {
            annotated,
            reentries: ClipReentries::default(),
        }
    }

    /// [`Self::none`] for a test or a probe of the clip alone (the
    /// `test-support` door).
    #[cfg(any(test, feature = "test-support"))]
    pub fn none_for_tests(annotated: AnnotatedToolpath) -> Self {
        Self::none(annotated)
    }

    /// The toolpath with each re-entry descent left a straight plunge, for a
    /// test or a probe of the clip alone, with no operation and so no entry
    /// rule (the `test-support` door; `PlungesStay::NoOperation`).
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn plunges_with_no_operation_for_tests(self) -> AnnotatedToolpath {
        self.stay_plunges(PlungesStay::NoOperation)
    }

    /// The toolpath.
    #[must_use]
    pub fn annotated(&self) -> &AnnotatedToolpath {
        &self.annotated
    }

    /// The re-entry descents of the clips.
    #[must_use]
    pub fn reentries(&self) -> &ClipReentries {
        &self.reentries
    }

    /// The toolpath with each re-entry descent left a straight plunge, for
    /// the reason `why` (review 2026-11-15 F9: crate-private).
    #[must_use]
    pub(crate) fn stay_plunges(self, why: PlungesStay) -> AnnotatedToolpath {
        match why {
            #[cfg(any(test, feature = "test-support"))]
            PlungesStay::NoOperation => self.annotated,
            PlungesStay::ObstacleBackstop
            | PlungesStay::RestEntryRamp
            | PlungesStay::SurfaceProbe => self.annotated,
        }
    }

    /// The toolpath and its re-entries, for the entry step and the next
    /// clip only.
    pub(crate) fn into_parts(self) -> (AnnotatedToolpath, ClipReentries) {
        (self.annotated, self.reentries)
    }
}

/// How the tool relates to the machining boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolContainment {
    /// Tool center stays inside boundary.
    Center,
    /// Entire tool stays inside boundary (inset by tool_radius).
    Inside,
    /// Tool edge can extend outside boundary (outset by tool_radius).
    Outside,
}

/// [`effective_boundary_reported`] without its failure channel. Test only:
/// a production caller takes the reported form (F138), because an empty
/// result has two causes that are not equally safe.
#[cfg(test)]
#[must_use]
fn effective_boundary(
    boundary: &Polygon2,
    containment: ToolContainment,
    tool_radius: f64,
) -> Vec<Polygon2> {
    effective_boundary_reported(boundary, containment, tool_radius).0
}

/// The effective boundary polygons after the containment offset, with the
/// offset failure channel attached (Checkpoint C, Q2 — the fix for F-1).
///
/// - `Center`: returns boundary unchanged
/// - `Inside`: shrinks boundary by `tool_radius` so the full cutter stays within
/// - `Outside`: expands boundary by `tool_radius` so the cutter center can reach the edge
///
/// May return multiple polygons if the offset splits the shape, or empty if it collapses.
/// Every production call site uses this form.
///
/// # Why this layer, specifically, cannot use the plain name
///
/// Everywhere else in the 2D stack an empty offset is an under-cut: a pocket
/// ring ends, a machinability probe says "not machinable", a trace emits
/// nothing. Here it is the opposite. An empty containment does not shrink the
/// boundary to nothing — [`clip_annotated_to_boundary_set`] reads an empty
/// slice as *do not clip*, so the toolpath is emitted with **no containment
/// at all**. An operator who asked for "keep the whole cutter inside this
/// boundary" gets a path that is not bounded by anything.
///
/// That pass-through is correct for the cause its contract names — the tool
/// is larger than the stock, nothing is machinable, and emitting the
/// unclipped path is at least not a silent deletion. It is an unbounded
/// over-cut for the other cause, a contained `cavalier_contours` panic. The
/// two were the same `Vec::new()` until Checkpoint C, so no caller could
/// choose between them; now they can, and the ruling is that they must:
/// pass through on a genuine collapse (with a finding naming the containment
/// that was dropped), refuse on a failure.
#[must_use]
pub fn effective_boundary_reported(
    boundary: &Polygon2,
    containment: ToolContainment,
    tool_radius: f64,
) -> (Vec<Polygon2>, Option<crate::polygon::OffsetFailure>) {
    match containment {
        // No offset is made, so there is nothing that could fail.
        ToolContainment::Center => (vec![boundary.clone()], None),
        // cavalier_contours: positive = inward for CCW exterior
        ToolContainment::Inside => crate::polygon::offset_polygon_reported(boundary, tool_radius),
        // negative = outward
        ToolContainment::Outside => crate::polygon::offset_polygon_reported(boundary, -tool_radius),
    }
}

/// What applying [`crate::compute::config::BoundaryConfig::offset`] to a
/// containment polygon produced (Checkpoint C, D-3b — the fix for F-8).
///
/// The three sites that applied the user offset all shared this shape:
///
/// ```ignore
/// let offset_polys = offset_polygon(p, -boundary_config.offset);
/// if let Some(largest) = offset_polys.into_iter().max_by(area) { *p = largest; }
/// ```
///
/// On an empty result `p` silently keeps its **un-offset** value: the offset
/// the operator dialled just does not happen. For a NEGATIVE offset — the
/// operator shrinking the machining boundary inwards, the protective
/// direction — that leaves the toolpath clipped to a LARGER region than
/// asked for. An over-cut, in the one direction `polygon.rs`'s own safety
/// argument says cannot happen, and with nothing anywhere saying so.
///
/// This enum is the "distinguish nothing-from-something" D-3b asked for.
#[derive(Debug, Clone)]
pub enum UserOffsetOutcome {
    /// The offset produced geometry. Largest-by-area, exactly as before.
    Resolved(Polygon2),
    /// The offset ate the polygon.
    ///
    /// **The region is dropped, never silently un-offset.** That choice is
    /// D-3c's, and it is not invented here: it is what the multi-region path
    /// has always done — `RegionSet::processed` drops a region that collapses
    /// under the offset — so the two paths now agree instead of answering the
    /// same question differently. A single containment that drops leaves no
    /// containment, which routes into the same collapsed-containment decision
    /// an empty `effective_boundary` does: pass through, with a finding.
    Collapsed,
    /// The offset FAILED (see [`crate::polygon::OffsetFailure`]). Not a
    /// collapse, and not something to proceed past.
    Failed(crate::polygon::OffsetFailure),
}

/// Apply `BoundaryConfig::offset` to a containment polygon, distinguishing
/// the three outcomes (Checkpoint C, D-3b).
///
/// Sign convention is the caller-facing one and it is flipped here, once,
/// where it can be read: cavalier's positive distance is an INWARD shrink,
/// while a positive `BoundaryConfig::offset` means "expand outward".
#[must_use]
pub fn apply_user_boundary_offset(polygon: &Polygon2, user_offset: f64) -> UserOffsetOutcome {
    let (offset_polys, failure) = crate::polygon::offset_polygon_reported(polygon, -user_offset);
    if let Some(failure) = failure {
        return UserOffsetOutcome::Failed(failure);
    }
    match crate::polygon::largest_by_area(&offset_polys) {
        Some(largest) => UserOffsetOutcome::Resolved(largest.clone()),
        None => UserOffsetOutcome::Collapsed,
    }
}

/// G-KEEPOUT: `areas` less every polygon in `keep_outs`, by a true polygon
/// difference. THE keep-out subtraction: every path that removes a
/// keep-out or an obstacle footprint from an area calls it.
///
/// A keep-out can cross the edge of an area, cover it, or split it. The
/// difference gives a valid polygon set in each case: a notch, nothing, or
/// every part. (The old form added each keep-out as a raw hole. A hole
/// across the edge gave an invalid polygon, and an offset made after it
/// changed the size of the keep-out.)
///
/// `None` when no keep-out box meets an area box: the areas stand
/// unchanged, point for point.
#[must_use]
pub fn subtract_keepouts(areas: &[Polygon2], keep_outs: &[Polygon2]) -> Option<Vec<Polygon2>> {
    let meets =
        |a: [f64; 4], b: [f64; 4]| a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3];
    let near: Vec<Polygon2> = keep_outs
        .iter()
        .filter(|k| areas.iter().any(|a| meets(a.bbox(), k.bbox())))
        .cloned()
        .collect();
    if near.is_empty() {
        return None;
    }
    let mut out = areas.to_vec();
    for keep_out in Polygon2::union_all(&near) {
        let keep_out_box = keep_out.bbox();
        out = out
            .into_iter()
            .flat_map(|area| {
                if meets(area.bbox(), keep_out_box) {
                    area.difference(&keep_out)
                } else {
                    vec![area]
                }
            })
            .collect();
    }
    Some(out)
}

/// G-KEEPOUT: how far the tool centre keeps out of a keep-out under
/// `containment`, past the keep-out itself (mm).
///
/// The term comes from the containment rule of the boundary
/// ([`effective_boundary_reported`]): `Inside` keeps the whole tool in the
/// area, so the centre keeps one `tool_radius` out of a keep-out. `Center`
/// keeps the centre in the area, so the term is zero. `Outside` lets the
/// tool edge pass the outer edge of the boundary; it never lets the tool
/// into a keep-out, so its term is zero too, not a negative radius.
#[must_use]
pub fn keep_out_tool_term(containment: ToolContainment, tool_radius: f64) -> f64 {
    match containment {
        ToolContainment::Inside => tool_radius.max(0.0),
        ToolContainment::Center | ToolContainment::Outside => 0.0,
    }
}

/// Keep the worse of two offset failures in `acc`: a library failure
/// outranks a rejected input, so one bad polygon is never hidden by a
/// clean one.
pub(crate) fn keep_worse_failure(
    acc: &mut Option<crate::polygon::OffsetFailure>,
    failure: Option<crate::polygon::OffsetFailure>,
) {
    if failure.is_some()
        && (acc.is_none()
            || failure
                .as_ref()
                .is_some_and(crate::polygon::OffsetFailure::is_library_failure))
    {
        *acc = failure;
    }
}

/// G-KEEPOUT: THE machinable area of a machining boundary with keep-outs.
///
/// `outlines` are the boundary polygons after the user offset
/// ([`apply_user_boundary_offset`]), with no keep-out in them. The rule:
///
/// 1. the containment offset of each outline
///    ([`effective_boundary_reported`]);
/// 2. less each keep-out grown by [`keep_out_tool_term`], by a true
///    difference ([`subtract_keepouts`]).
///
/// So no offset of the boundary changes the size of a keep-out: the tool
/// centre keeps out of each keep-out (the obstacle grown by its clearance)
/// plus the tool term, for every user offset and every containment.
///
/// With no keep-out (or none that meets an area) the result is the
/// containment offset of the outlines, point for point. A failed offset
/// of an outline is aggregated as [`keep_worse_failure`] does. A failed
/// grow of a keep-out gives an EMPTY set with the failure: the clip then
/// refuses, because the area without the keep-out would let the tool in.
#[must_use]
pub fn machinable_area(
    outlines: &[Polygon2],
    containment: ToolContainment,
    tool_radius: f64,
    keep_outs: &[Polygon2],
) -> (Vec<Polygon2>, Option<crate::polygon::OffsetFailure>) {
    let mut areas: Vec<Polygon2> = Vec::new();
    let mut failure: Option<crate::polygon::OffsetFailure> = None;
    for outline in outlines {
        let (out, f) = effective_boundary_reported(outline, containment, tool_radius);
        areas.extend(out);
        keep_worse_failure(&mut failure, f);
    }
    if keep_outs.is_empty() || areas.is_empty() {
        return (areas, failure);
    }
    let term = keep_out_tool_term(containment, tool_radius);
    let grown: Vec<Polygon2> = if term > 0.0 {
        let mut grown = Vec::with_capacity(keep_outs.len());
        for keep_out in keep_outs {
            // cavalier_contours: a negative distance grows the polygon.
            let (out, f) = crate::polygon::offset_polygon_reported(keep_out, -term);
            if f.is_some() {
                return (Vec::new(), f);
            }
            grown.extend(out);
        }
        grown
    } else {
        keep_outs.to_vec()
    };
    match subtract_keepouts(&areas, &grown) {
        Some(cut) => (cut, failure),
        None => (areas, failure),
    }
}

/// Clip a toolpath to stay within a boundary polygon.
///
/// Convenience wrapper around [`clip_toolpath_to_boundary_with_provenance`]
/// for callers that don't need the input→output move mapping.
///
/// Passes `None` for the re-entry plunge rate (G-BOUNDARYPLUNGE): a caller
/// that holds only a toolpath and a polygon has no operation, so the
/// re-entry descent keeps the crossing move's cut feed. No production path
/// calls this — it serves tests and probes that build a synthetic toolpath.
/// A production caller must use
/// [`clip_toolpath_to_boundary_set_with_provenance`] (or
/// [`clip_annotated_to_boundary_set`]) and pass the operation's own rate.
pub fn clip_toolpath_to_boundary(tp: &Toolpath, boundary: &Polygon2, safe_z: f64) -> Toolpath {
    clip_toolpath_to_boundary_with_provenance(tp, boundary, safe_z).0
}

/// Clip an [`AnnotatedToolpath`](crate::trace::toolpath_spans::AnnotatedToolpath) to the union of a boundary SET, under the
/// C1 provenance contract.
///
/// The single implementation of "clip, then bring the indices along": it
/// remaps the spans through the clip's mapping and hands that same mapping
/// to every registered channel via [`Transformed::reconcile`](crate::trace::transform_provenance::Transformed::reconcile). Three call
/// sites (`ProjectSession::apply_boundary_clip`, `..._multi`, and the viz
/// worker's inline single-polygon clip) each carried their own copy of the
/// remap-then-poke-the-trace sequence; a fourth would have forgotten it.
///
/// An EMPTY `boundaries` slice means the boundary collapsed (tool larger
/// than the stock, every rest region eaten by the inset). This function
/// does not clip then: the toolpath passes through with an identity
/// mapping, which still has to be reconciled — so the collapsed path and
/// the clipped path leave the channels in provably the same state. The
/// session never passes an empty set: it refuses a collapse
/// (G-BOUNDCOLLAPSE, `ProjectSession::boundary_collapse`).
///
/// `plunge_feed` is the plunge feed of the op's entry rule, handed straight
/// to the walk for the re-entry descent (G-BOUNDARYPLUNGE). See
/// [`clip_toolpath_to_boundary_set_with_provenance`] for what `None` means.
///
/// P29-8e: the input carries the re-entries of an earlier clip, and the
/// output carries every re-entry of both ([`Clipped`]); the entry step
/// after the clips reads them.
pub fn clip_annotated_to_boundary_set(
    input: Reentering,
    boundaries: &[Polygon2],
    safe_z: f64,
    plunge_feed: Option<EntryPlungeFeed>,
) -> Clipped {
    clip_annotated_to_boundary_set_keeping_links(input, boundaries, None, safe_z, plunge_feed)
}

/// [`clip_annotated_to_boundary_set`] that keeps the accepted lifted links
/// of the link kernel whole (G-LIVELINK).
///
/// A lifted link that the kernel let leave the territory
/// ([`crate::trace::produced::AirborneLinks`], read from the input's
/// `produced`) cuts nothing, so the clip does not cut it at the region
/// edge. The walk keeps such a move whole only when all of these are true:
///
/// - its exact start and end are on record;
/// - it is a straight fed move, and the walk stands at its start (the move
///   before it was kept to its end);
/// - its whole XY segment is inside the union of `link_room`.
///
/// `link_room` is where a link may travel: the caller builds it with the
/// same keep-out subtraction and the same offsets as `boundaries`, so a
/// link over a keep-out is clipped as before. `None` keeps no link: every
/// move is clipped as by [`clip_annotated_to_boundary_set`]. A cutting
/// move and a move off the record are clipped as before.
pub fn clip_annotated_to_boundary_set_keeping_links(
    input: Reentering,
    boundaries: &[Polygon2],
    link_room: Option<&[Polygon2]>,
    safe_z: f64,
    plunge_feed: Option<EntryPlungeFeed>,
) -> Clipped {
    let (annotated, carried) = input.into_parts();
    let AnnotatedToolpath {
        toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;

    let (clipped, mapping, reentries) = if boundaries.is_empty() {
        let n = toolpath.moves.len();
        (toolpath, (0..=n).collect::<Vec<usize>>(), carried)
    } else {
        let links = link_room
            .filter(|_| !produced.airborne_links.is_empty())
            .map(|room| AirborneLinkRoom {
                keys: produced.airborne_links.keys(),
                room: ClipEdges::new(room),
            });
        clip_walk(
            &toolpath,
            &BoundaryPermit {
                boundaries: ClipEdges::new(boundaries),
                links,
            },
            safe_z,
            plunge_feed,
            &carried,
        )
    };

    // The clipper never DROPS an input move — it clips fed moves into one or
    // more retained intervals and inserts safety moves around them — so a span
    // that covered "the moves cutting region X" still covers one contiguous
    // output range. `spans_valid` therefore survives the clip.
    let spans: Vec<crate::trace::toolpath_spans::Span> =
        spans.iter().map(|s| s.remap(&mapping)).collect();

    Clipped::new(
        Transformed::from_mapping(
            AnnotatedToolpath {
                toolpath: clipped,
                spans,
                spans_valid,
                produced,
            },
            mapping,
        ),
        reentries,
    )
}

/// Clip a toolpath to stay within a boundary polygon and return a per-input
/// move provenance map for span remapping.
///
/// Each linear fed segment is clipped to every maximal interval inside the
/// boundary. At each entry the tool links at `safe_z` and plunges vertically;
/// at each exit it retracts before linking across the excluded gap. This
/// retains linear cuts even when both segment endpoints are outside, and
/// splits them around holes. Arc moves are kept only when both endpoints are
/// inside; other arcs become safe retract/link/re-entry moves. The first move
/// has no segment to clip and is handled by target membership.
///
/// Every move this function emits is tagged with a [`MoveIntent`]: the
/// retract-up rapid is `Retract`, the over-to-target rapid (both on exit and
/// on re-entry) is `Linking`, and the re-entry descent is `EntryPlunge`.
/// Kept in-boundary moves clone the input's original intent unchanged.
///
/// Re-entry always feeds the *entire* height from `safe_z` down to the
/// segment's interpolated entry point at `plunge_feed`
/// (G-BOUNDARYPLUNGE — see
/// [`clip_toolpath_to_boundary_set_with_provenance`]). A
/// rapid-down-to-clearance split is NOT done here — the actual input stock
/// (not the boundary clip's view of the move) is the only safe source for a
/// descent ceiling, and that stock is only in scope after generation. See
/// [`crate::dressup::optimize_entry_descents`], a post-pass that runs after
/// this clip with the real stock in scope.
///
/// Returns `(clipped, mapping)` where `mapping` has length `tp.moves.len() + 1`:
/// `mapping[i]` is the index of the first output move produced from input move
/// `i`, and `mapping[tp.moves.len()]` is `clipped.moves.len()` (sentinel).
/// Every input move produces one contiguous range containing ≥1 output move
/// (no drops), so `mapping` is strictly increasing and a half-open input range
/// `[a, b)` remaps to `[mapping[a], mapping[b])`.
///
/// Thin wrapper over [`clip_toolpath_to_boundary_set_with_provenance`] with a
/// single-element boundary set — see that function for the shared walk.
///
/// Passes `None` for the re-entry plunge rate — see
/// [`clip_toolpath_to_boundary`] for why this wrapper has none to give.
pub fn clip_toolpath_to_boundary_with_provenance(
    tp: &Toolpath,
    boundary: &Polygon2,
    safe_z: f64,
) -> (Toolpath, Vec<usize>) {
    clip_toolpath_to_boundary_set_with_provenance(tp, std::slice::from_ref(boundary), safe_z, None)
}

/// Clip a toolpath to stay within the union of a *set* of boundary polygons,
/// returning the same `(clipped, mapping)` shape as
/// [`clip_toolpath_to_boundary_with_provenance`].
///
/// A point is considered inside the boundary if it is inside ANY polygon of
/// `boundaries` — this is the correct membership test for a set of disjoint
/// regions (e.g. the islands a marching-squares rest-region detector
/// produces): merging them into one polygon-with-holes first would be wrong
/// (there's no shared exterior), but "inside island A OR inside island B" is
/// exactly what "the tool may cut here" means for that source.
///
/// See [`clip_toolpath_to_boundary_with_provenance`] for the move-intent
/// tagging — it applies identically here.
///
/// [`clip_toolpath_to_boundary_with_provenance`] delegates here with a
/// one-element slice, so the two can never disagree on move-order or
/// retract/re-entry behaviour — this function is the sole implementation of
/// the walk.
///
/// # `plunge_feed` (G-BOUNDARYPLUNGE, 2026-09-07; P29-8e: `EntryPlungeFeed`)
///
/// The re-entry descent this walk emits is a NEW move the clipper invents,
/// not the operator's cutting move. It descends the whole height from
/// `safe_z`, so it is a plunge and it is tagged `EntryPlunge`. It therefore
/// runs at the OPERATION's plunge rate — the same dial the adaptive3d peck
/// ladder uses — and the rate is NOT capped to the crossing move's cut
/// feed: a generator-emitted plunge takes the plunge dial as commanded,
/// exactly like every other plunge in the operation.
///
/// Before this fix the walk preserved the crossing move's CUT feed
/// (`feed_rate_of(&m.move_type)`), so a boundary re-entry descended
/// vertically at the lateral cutting feed. The Phase 3 feed-modulation
/// guard cannot repair that: it skips a move already tagged `EntryPlunge`
/// by design, so these descents reached the post-processor at the cut feed.
/// Measured on the wanaka front rough: 7 such descents at 750 mm/min
/// against the op's 541 mm/min plunge rate
/// (`planning/machine_kinematics_confidence_2026-09-07.md`).
///
/// The descent this walk emits is pure-vertical BY CONSTRUCTION — the rapid
/// before it goes to the interpolated entry point's XY — so it is a plunge in
/// [`crate::machine::kinematic_utilization::classify_move`]'s terms too, not only by
/// its tag. The rate does not depend on that: a descent that also moved in
/// XY would still be tagged `EntryPlunge`, the modulator would still never
/// touch it, and the plunge dial would still be the only rate that bounds
/// it, so it would be plunge-rated as well.
///
/// `None` means the caller holds no operation and no rate (the two
/// convenience wrappers, and tests that build a synthetic toolpath): the
/// re-entry keeps the crossing move's cut feed, which is what this walk
/// always did. A non-finite or non-positive `Some` is read the same way —
/// the same disable condition the Phase 3 guard uses, because
/// `OperationConfig::plunge_rate` returns a bare `f64` and a zero rate
/// would stop the machine.
pub fn clip_toolpath_to_boundary_set_with_provenance(
    tp: &Toolpath,
    boundaries: &[Polygon2],
    safe_z: f64,
    plunge_feed: Option<EntryPlungeFeed>,
) -> (Toolpath, Vec<usize>) {
    let (clipped, mapping, _reentries) = clip_walk(
        tp,
        &BoundaryPermit {
            boundaries: ClipEdges::new(boundaries),
            links: None,
        },
        safe_z,
        plunge_feed,
        &ClipReentries::default(),
    );
    (clipped, mapping)
}

/// Where the clip walk may keep motion (K1).
///
/// The machining boundary and the obstacles of a setup share ONE walk
/// ([`clip_walk`]). Each states its rule through this trait: the boundary
/// keeps the motion inside a polygon set
/// ([`BoundaryPermit`]); the obstacle step keeps the tool out of each
/// obstacle (`compute::obstacle::ObstaclePermit`).
pub(crate) trait ClipPermit {
    /// May the tool tip stand at `p`?
    fn point_allowed(&self, p: P3) -> bool;
    /// The maximal parameter intervals of the linear `start`→`end` move
    /// on which the tool may travel, sorted and disjoint, in `[0, 1]`.
    fn allowed_intervals(&self, start: P3, end: P3) -> Vec<(f64, f64)>;
    /// May the arc move `m`, from `start`, be kept whole?
    fn arc_allowed(&self, start: P3, m: &crate::toolpath::Move) -> bool;
    /// G-LIVELINK: is the straight fed move `start`→`end` a lifted link
    /// that the walk keeps whole? The walk asks only when it stands at
    /// `start`. Default: no. Only the boundary says yes; the obstacle step
    /// clips every move.
    fn keeps_airborne_link(&self, _start: P3, _end: P3) -> bool {
        false
    }
}

/// The machining boundary as a [`ClipPermit`]: XY membership in the union
/// of `boundaries`. An arc is kept when both ends are inside.
struct BoundaryPermit<'b> {
    boundaries: ClipEdges<'b>,
    /// G-LIVELINK: the lifted links on record and the room they may cross.
    /// `None`: every move is clipped.
    links: Option<AirborneLinkRoom<'b>>,
}

/// G-LIVELINK: the lifted links that the boundary clip keeps whole
/// ([`clip_annotated_to_boundary_set_keeping_links`]).
struct AirborneLinkRoom<'b> {
    /// The exact keys of the recorded moves (`AirborneLinks::keys`).
    keys: std::collections::HashSet<[u64; 6]>,
    /// Where a link may travel: the keep-outs are out of it.
    room: ClipEdges<'b>,
}

impl ClipPermit for BoundaryPermit<'_> {
    fn point_allowed(&self, p: P3) -> bool {
        let xy = P2::new(p.x, p.y);
        self.boundaries
            .polygons()
            .iter()
            .any(|b| b.contains_point(&xy))
    }

    fn allowed_intervals(&self, start: P3, end: P3) -> Vec<(f64, f64)> {
        maximal_inside_intervals(start, end, &self.boundaries)
    }

    fn arc_allowed(&self, start: P3, m: &crate::toolpath::Move) -> bool {
        self.point_allowed(m.target) && self.point_allowed(start)
    }

    fn keeps_airborne_link(&self, start: P3, end: P3) -> bool {
        let Some(links) = &self.links else {
            return false;
        };
        if !links
            .keys
            .contains(&crate::trace::produced::AirborneLinks::key(start, end))
        {
            return false;
        }
        // The whole segment inside the room: one interval from 0 to 1.
        matches!(maximal_inside_intervals(start, end, &links.room).as_slice(), [(a, b)]
            if *a <= CLIP_PARAMETER_EPSILON && *b >= 1.0 - CLIP_PARAMETER_EPSILON)
    }
}

/// THE clip walk. [`clip_toolpath_to_boundary_set_with_provenance`] and
/// the K1 obstacle step call it; the doc of the first states the move
/// rules, the provenance map and the re-entry feed.
///
/// P29-8e: it returns the re-entry descents it emitted ([`ClipReentries`])
/// beside the mapping, and it carries the re-entries of an earlier clip
/// (`carried`, input indices): a carried descent that the walk keeps from
/// its start is a re-entry of the output too; a carried descent that the
/// walk cuts short gets the walk's own descent, which is recorded instead.
/// A vertical descent into stock takes the plunge rule
/// ([`EntryPlungeFeed`]).
pub(crate) fn clip_walk(
    tp: &Toolpath,
    permit: &dyn ClipPermit,
    safe_z: f64,
    plunge_feed: Option<EntryPlungeFeed>,
    carried: &ClipReentries,
) -> (Toolpath, Vec<usize>, ClipReentries) {
    let mut result = Toolpath::new();
    let mut mapping: Vec<usize> = Vec::with_capacity(tp.moves.len() + 1);
    let mut reentries = ClipReentries::default();

    if tp.moves.is_empty() {
        mapping.push(0);
        return (result, mapping, reentries);
    }

    let mut prev_pos: Option<P3> = None;
    // Whether the prior input target was emitted at its original Z. A point
    // can lie numerically on a ring, so membership alone is not sufficient to
    // decide whether a t=0 interval needs a re-entry plunge.
    let mut at_source_target = false;

    // G-BOUNDARYPLUNGE: `EntryPlungeFeed` is a usable feed by construction
    // (finite, above zero). With no operation (`None`) the re-entry keeps
    // the crossing move's own feed, which is what this walk always did.
    let usable_plunge_rate = plunge_feed.map(EntryPlungeFeed::mm_min);

    for (input_index, m) in tp.moves.iter().enumerate() {
        mapping.push(result.moves.len());
        let carried_here = carried.contains(input_index);

        let target_inside = permit.point_allowed(m.target);
        let Some(start) = prev_pos else {
            // The first move has no input segment. Preserve an in-boundary
            // target; otherwise establish the same safe outside position as
            // the existing endpoint-only walk.
            if target_inside {
                if carried_here {
                    reentries.record(result.moves.len());
                }
                result.moves.push(m.clone());
                at_source_target = true;
            } else {
                result.rapid_to_with_intent(
                    P3::new(m.target.x, m.target.y, safe_z),
                    MoveIntent::Linking,
                );
                at_source_target = false;
            }
            prev_pos = Some(m.target);
            continue;
        };

        let Some(source_feed) = feed_rate_of(&m.move_type) else {
            // A rapid is not a cutting segment. Preserve it only when the
            // entire chord stays in the union; otherwise retract and link at
            // safe Z across holes, concavities, and gaps between regions.
            let intervals = permit.allowed_intervals(start, m.target);
            let entirely_inside = matches!(intervals.as_slice(), [(a, b)]
                if *a <= CLIP_PARAMETER_EPSILON
                    && *b >= 1.0 - CLIP_PARAMETER_EPSILON);
            if entirely_inside {
                result.moves.push(m.clone());
            } else {
                if at_source_target {
                    result.rapid_to_with_intent(
                        P3::new(start.x, start.y, safe_z),
                        MoveIntent::Retract,
                    );
                }
                result.rapid_to_with_intent(
                    P3::new(m.target.x, m.target.y, safe_z),
                    MoveIntent::Linking,
                );
                if target_inside {
                    result.rapid_to_with_intent(m.target, MoveIntent::Linking);
                }
            }
            at_source_target = target_inside;
            prev_pos = Some(m.target);
            continue;
        };

        if matches!(
            m.move_type,
            MoveType::ArcCW { .. } | MoveType::ArcCCW { .. }
        ) {
            // A chord does not describe where an arc travels. Do not derive
            // cutting intervals from it: retain an arc only when both of its
            // endpoints are contained, otherwise replace it with the same
            // safe retract/link/re-entry sequence as the former endpoint walk.
            if target_inside && permit.arc_allowed(start, m) {
                if carried_here && at_source_target {
                    reentries.record(result.moves.len());
                }
                result.moves.push(m.clone());
                at_source_target = true;
            } else {
                if at_source_target {
                    result.rapid_to_with_intent(
                        P3::new(start.x, start.y, safe_z),
                        MoveIntent::Retract,
                    );
                }
                result.rapid_to_with_intent(
                    P3::new(m.target.x, m.target.y, safe_z),
                    MoveIntent::Linking,
                );
                if target_inside {
                    reentries.record(result.moves.len());
                    result.feed_to_with_intent(
                        m.target,
                        usable_plunge_rate.unwrap_or(source_feed),
                        MoveIntent::EntryPlunge,
                    );
                }
                at_source_target = target_inside;
            }
            prev_pos = Some(m.target);
            continue;
        }

        // G-LIVELINK: an accepted lifted link cuts nothing; keep it whole
        // when the walk stands at its start (`ClipPermit::keeps_airborne_link`).
        if at_source_target && permit.keeps_airborne_link(start, m.target) {
            if carried_here {
                reentries.record(result.moves.len());
            }
            result.moves.push(m.clone());
            prev_pos = Some(m.target);
            continue;
        }

        let intervals = permit.allowed_intervals(start, m.target);
        if intervals.is_empty() {
            // Preserve one contiguous, non-empty provenance range even when
            // no part of the source segment may cut.
            if at_source_target {
                result.rapid_to_with_intent(P3::new(start.x, start.y, safe_z), MoveIntent::Retract);
            }
            result
                .rapid_to_with_intent(P3::new(m.target.x, m.target.y, safe_z), MoveIntent::Linking);
            at_source_target = false;
            prev_pos = Some(m.target);
            continue;
        }

        let descent_feed = usable_plunge_rate.unwrap_or(source_feed);
        // P31 A (operator, 2026-11-13: "go for the fixes"): a kept piece of
        // a lift in place (the same XY, the target higher). A re-entry into
        // it goes down only to the top of the kept piece: a descent to its
        // low end and the lift back up cut a column that the source path
        // cut on its way to the lift, and the clip removed that way.
        let lifts_in_place = start.x.total_cmp(&m.target.x).is_eq()
            && start.y.total_cmp(&m.target.y).is_eq()
            && m.target.z > start.z;
        let mut ends_at_target = false;
        for &(interval_start, interval_end) in &intervals {
            let entry = interpolate_segment(start, m.target, interval_start);
            let exit = interpolate_segment(start, m.target, interval_end);

            if lifts_in_place && (interval_start > CLIP_PARAMETER_EPSILON || !at_source_target) {
                if at_source_target {
                    result.rapid_to_with_intent(
                        P3::new(start.x, start.y, safe_z),
                        MoveIntent::Retract,
                    );
                    at_source_target = false;
                }
                reentries.record(result.moves.len());
                result.feed_to_with_intent(exit, descent_feed, MoveIntent::EntryPlunge);
                ends_at_target = interval_end >= 1.0 - CLIP_PARAMETER_EPSILON;
                if !ends_at_target {
                    result
                        .rapid_to_with_intent(P3::new(exit.x, exit.y, safe_z), MoveIntent::Retract);
                }
                continue;
            }

            if interval_start > CLIP_PARAMETER_EPSILON {
                if at_source_target {
                    result.rapid_to_with_intent(
                        P3::new(start.x, start.y, safe_z),
                        MoveIntent::Retract,
                    );
                    at_source_target = false;
                }
                result.rapid_to_with_intent(P3::new(entry.x, entry.y, safe_z), MoveIntent::Linking);
                reentries.record(result.moves.len());
                result.feed_to_with_intent(entry, descent_feed, MoveIntent::EntryPlunge);
            } else if !at_source_target {
                // The prior clipped input already left us above this same XY.
                // Only the vertical descent is needed for a t=0 re-entry.
                reentries.record(result.moves.len());
                result.feed_to_with_intent(entry, descent_feed, MoveIntent::EntryPlunge);
            } else if carried_here {
                // P29-8e: a descent of an earlier clip, kept from its start.
                reentries.record(result.moves.len());
            }

            result.moves.push(clipped_linear_move(m, exit));

            ends_at_target = interval_end >= 1.0 - CLIP_PARAMETER_EPSILON;
            if !ends_at_target {
                result.rapid_to_with_intent(P3::new(exit.x, exit.y, safe_z), MoveIntent::Retract);
                at_source_target = false;
            }
        }

        if !ends_at_target {
            result
                .rapid_to_with_intent(P3::new(m.target.x, m.target.y, safe_z), MoveIntent::Linking);
        }
        at_source_target = ends_at_target;
        prev_pos = Some(m.target);
    }

    mapping.push(result.moves.len());
    (result, mapping, reentries)
}

const CLIP_PARAMETER_EPSILON: f64 = 1e-9;

/// A clip sub-interval whose midpoint lies within this distance (mm) of a
/// boundary edge counts as inside (G-CLIPEDGE). Under Center containment the
/// tool centre may stand on the boundary, and a scallop tier's seed ring IS
/// the boundary (`ring_generation.rs`: the first ring is the region's
/// exterior). The strict ray cast called a point on an edge inside or
/// outside by rounding, so the clip deleted most diagonal steps of the
/// marching-squares outline and emitted a retract for each: 371 lifts on
/// the wanaka planner R1 tier at cell 0.4, where the kernel refused 14.
/// 1 µm is far below any machining scale and far above the rounding.
const CLIP_ON_EDGE_MM: f64 = 1e-6;

/// The clip polygons and their edge grid (GEN_ROUTE_STAGE_DESIGN step 2).
///
/// Build it one time per polygon set, not per move. The grid holds every
/// edge of every exterior and hole ring with the ring order and the closing
/// edge of the old scan (`edge_grid::push_ring`), and its extent is the box
/// of ALL edges, so a hole that pokes outside its exterior is in the grid.
/// A borrowed set ([`Self::new`]) serves the boundary clip; an owner of its
/// polygons (the obstacle bands, the adaptive3d centre clip) keeps an owned
/// set ([`Self::owned`]).
#[derive(Debug, Clone)]
pub(crate) struct ClipEdges<'b> {
    polygons: std::borrow::Cow<'b, [Polygon2]>,
    grid: super::edge_grid::EdgeGrid,
}

impl<'b> ClipEdges<'b> {
    /// The clip edges of a borrowed polygon set.
    pub(crate) fn new(polygons: &'b [Polygon2]) -> Self {
        Self::build(std::borrow::Cow::Borrowed(polygons))
    }

    /// The clip edges of an owned polygon set.
    pub(crate) fn owned(polygons: Vec<Polygon2>) -> ClipEdges<'static> {
        ClipEdges::build(std::borrow::Cow::Owned(polygons))
    }

    fn build(polygons: std::borrow::Cow<'b, [Polygon2]>) -> Self {
        let mut edges = Vec::new();
        for polygon in polygons.iter() {
            super::edge_grid::push_ring(&mut edges, &polygon.exterior);
            for hole in &polygon.holes {
                super::edge_grid::push_ring(&mut edges, hole);
            }
        }
        Self {
            grid: super::edge_grid::EdgeGrid::from_edges(edges),
            polygons,
        }
    }

    /// The polygons of the set.
    pub(crate) fn polygons(&self) -> &[Polygon2] {
        &self.polygons
    }
}

/// Maximal parameter intervals on the linear `start`→`end` segment whose
/// midpoint is inside the union of the polygons of `edges`. Every exterior
/// and hole ring contributes crossings. Arc moves do not use these
/// chord-derived intervals.
///
/// G-BOUNDARYPHANTOM: the adaptive3d planner reads the same intervals
/// (`adaptive3d/centre_clip.rs`), so it stamps only the cut that this clip
/// keeps.
///
/// The edge grid gives only the edges near the move. The result is the
/// result of a scan of all edges, bit for bit:
/// - The result depends only on the SET of accepted `t`: the sort is a
///   total order and `dedup_by` keeps the first of each run.
/// - An accepted hit lies within `1e-9 * len` of each segment
///   (`segment_intersection_parameter` accepts `t` and `u` in
///   `[-1e-9, 1 + 1e-9]`). The query box is the move box grown by
///   `1e-6 + 1e-8 * len`, and the one-cell halo of the grid stamp covers
///   the edge side. An edge that the grid skips thus has no accepted `t`.
///
/// `clip_edges_match_linear_scan_bitwise` is the sentry.
pub(crate) fn maximal_inside_intervals(
    start: P3,
    end: P3,
    edges: &ClipEdges<'_>,
) -> Vec<(f64, f64)> {
    let a = P2::new(start.x, start.y);
    let b = P2::new(end.x, end.y);
    let mut parameters = vec![0.0, 1.0];

    let pad = 1e-6 + 1e-8 * (b - a).norm();
    let mut ids: Vec<u32> = Vec::new();
    edges.grid.edges_in_rect(
        P2::new(a.x.min(b.x) - pad, a.y.min(b.y) - pad),
        P2::new(a.x.max(b.x) + pad, a.y.max(b.y) + pad),
        &mut ids,
    );
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        let Some((edge_start, edge_end)) = edges.grid.edge(id) else {
            continue;
        };
        let Some(t) = segment_intersection_parameter(&a, &b, edge_start, edge_end) else {
            continue;
        };
        if t.is_finite() {
            parameters.push(t.clamp(0.0, 1.0));
        }
    }

    parameters.sort_by(f64::total_cmp);
    parameters.dedup_by(|a, b| (*a - *b).abs() <= CLIP_PARAMETER_EPSILON);
    // Keep the exact sentinels even when an intersection deduplicates with
    // one of them, so t=0/t=1 continuity matches the emitted endpoint.
    if let Some(first) = parameters.first_mut() {
        *first = 0.0;
    }
    if let Some(last) = parameters.last_mut() {
        *last = 1.0;
    }

    let mut intervals: Vec<(f64, f64)> = Vec::new();
    for window in parameters.windows(2) {
        let [interval_start, interval_end] = window else {
            continue;
        };
        if interval_end - interval_start <= CLIP_PARAMETER_EPSILON {
            continue;
        }
        let midpoint = (interval_start + interval_end) * 0.5;
        let midpoint_xy = P2::new(a.x + midpoint * (b.x - a.x), a.y + midpoint * (b.y - a.y));
        if !edges
            .polygons()
            .iter()
            .any(|boundary| boundary.contains_point_eps(&midpoint_xy, CLIP_ON_EDGE_MM))
        {
            continue;
        }

        if let Some((_, previous_end)) = intervals.last_mut()
            && *interval_start <= *previous_end + CLIP_PARAMETER_EPSILON
        {
            *previous_end = *interval_end;
        } else {
            intervals.push((*interval_start, *interval_end));
        }
    }
    intervals
}

fn interpolate_segment(start: P3, end: P3, t: f64) -> P3 {
    P3::new(
        start.x + t * (end.x - start.x),
        start.y + t * (end.y - start.y),
        start.z + t * (end.z - start.z),
    )
}

/// Parameter on `a`→`b` at a proper intersection with `c`→`d`.
fn segment_intersection_parameter(a: &P2, b: &P2, c: &P2, d: &P2) -> Option<f64> {
    let ab_x = b.x - a.x;
    let ab_y = b.y - a.y;
    let cd_x = d.x - c.x;
    let cd_y = d.y - c.y;
    let denom = ab_x * cd_y - ab_y * cd_x;
    if denom.abs() <= 1e-12 {
        return None;
    }
    let ac_x = c.x - a.x;
    let ac_y = c.y - a.y;
    let t = (ac_x * cd_y - ac_y * cd_x) / denom;
    let u = (ac_x * ab_y - ac_y * ab_x) / denom;
    let near_segment = -CLIP_PARAMETER_EPSILON..=1.0 + CLIP_PARAMETER_EPSILON;
    (t.is_finite() && u.is_finite() && near_segment.contains(&t) && near_segment.contains(&u))
        .then_some(t)
}

/// Preserve a linear fed move's feed and intent while ending it at a boundary.
fn clipped_linear_move(m: &crate::toolpath::Move, target: P3) -> crate::toolpath::Move {
    let mut clipped = m.clone();
    clipped.target = target;
    clipped
}

/// Extract the feed rate from a move type, if it has one.
fn feed_rate_of(mt: &MoveType) -> Option<f64> {
    match mt {
        MoveType::Rapid => None,
        MoveType::Linear { feed_rate } => Some(*feed_rate),
        MoveType::ArcCW { feed_rate, .. } => Some(*feed_rate),
        MoveType::ArcCCW { feed_rate, .. } => Some(*feed_rate),
    }
}

/// Default silhouette grid resolution in mm.
pub(crate) const SILHOUETTE_CELL_SIZE: f64 = 0.5;

/// Compute the 2D silhouette (XY projection) of a 3D mesh.
///
/// Projects all mesh triangles onto the XY plane, rasterizes them onto a
/// boolean grid, then extracts the outline via marching squares.  Returns
/// one or more `Polygon2` with correct winding (outer boundaries CCW,
/// holes CW via `detect_containment`).
///
/// `cell_size` controls grid resolution in mm (smaller = more detail, slower).
/// Pass `None` for the default (0.5 mm).
///
/// This is the RAW silhouette: a through-hole stays a hole. A machining
/// boundary does not read it directly. The session resolves the
/// `ModelSilhouette` source through [`silhouette_machining_outline`], which
/// keeps the outer loop only (R1).
///
/// Saddle cells (diagonal touch-points in the rasterized grid) resolve via
/// the shared `marching_squares` convention — see that module's doc for the
/// tie-break. This changed at the 2026-07 P1.7/R1.2 merge: silhouettes now
/// pinch the same way `contour_extract`'s marching squares already did,
/// rather than the opposite way this function used before. No test pinned
/// the old behavior; see `planning/finishing_stack_review_2026-07.md` §R1.2.
pub fn model_silhouette(mesh: &TriangleMesh, cell_size: Option<f64>) -> Vec<Polygon2> {
    let cell = cell_size.unwrap_or(SILHOUETTE_CELL_SIZE);
    let bbox = &mesh.bbox;

    // Grid dimensions — add 1-cell margin so contours don't touch edges.
    let x_min = bbox.min.x - cell;
    let y_min = bbox.min.y - cell;
    let x_max = bbox.max.x + cell;
    let y_max = bbox.max.y + cell;

    let nx = ((x_max - x_min) / cell).ceil() as usize + 1;
    let ny = ((y_max - y_min) / cell).ceil() as usize + 1;

    // Flat boolean grid (row-major: grid[row * nx + col]).
    let mut grid = vec![false; ny * nx];

    // Rasterize each triangle's XY projection via scanline fill.
    for face in &mesh.faces {
        rasterize_triangle_xy(&face.v, &mut grid, nx, ny, x_min, y_min, cell);
    }

    // Extract contour loops via marching squares.
    let loops = marching_squares_grid(&grid, nx, ny, x_min, y_min, cell);

    // Convert to Polygon2, fix winding, and nest inner contours as holes.
    let polygons: Vec<Polygon2> = loops
        .into_iter()
        .map(|pts| {
            let mut p = Polygon2::new(pts);
            p.ensure_winding();
            p
        })
        .collect();
    detect_containment(polygons)
}

/// The machining outline of a model silhouette: the outer loop of the
/// polygon with the largest exterior, with every hole removed.
///
/// R1 (`planning/corne_case_analysis_2026-09-18/ANALYSIS.md` §3, §5, R1):
/// for a machining boundary a through-hole is material. [`model_silhouette`]
/// keeps each inner loop as a hole. adaptive3d's pre-clip then clears every
/// hole cell to the stock bottom, so a through-hole becomes an island of
/// "no material" at every Z level. The post-generation clip turns every
/// move inside the hole into a rapid. A keep-out is the mechanism for "do
/// not cut here". The silhouette boundary states where the part is.
///
/// The rank is the EXTERIOR area, not the net area of
/// [`crate::polygon::largest_by_area`]. Net area subtracts the holes, and
/// under R1 the holes count as material, so a plate with a large hole must
/// outrank a small solid piece. On a one-polygon silhouette the two ranks
/// agree.
///
/// Returns `None` for an empty silhouette. The caller decides the fallback.
///
/// Sentry: `tests/silhouette_boundary_has_no_holes_r1.rs`.
#[must_use]
pub fn silhouette_machining_outline(silhouettes: &[Polygon2]) -> Option<Polygon2> {
    silhouettes
        .iter()
        .max_by(|a, b| {
            a.signed_area()
                .abs()
                .partial_cmp(&b.signed_area().abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|p| Polygon2::new(p.exterior.clone()))
}

/// Rasterize one triangle's XY projection onto the boolean grid (scanline).
#[expect(
    clippy::indexing_slicing,
    reason = "`v`, `gx` and `gy` are fixed 3-element arrays, `xs` holds two entries where it is read, and rows and columns are clamped to the nx x ny grid"
)]
fn rasterize_triangle_xy(
    v: &[P3; 3],
    grid: &mut [bool],
    nx: usize,
    ny: usize,
    x_min: f64,
    y_min: f64,
    cell: f64,
) {
    // Project to 2D grid coordinates (floating point).
    let gx = [
        (v[0].x - x_min) / cell,
        (v[1].x - x_min) / cell,
        (v[2].x - x_min) / cell,
    ];
    let gy = [
        (v[0].y - y_min) / cell,
        (v[1].y - y_min) / cell,
        (v[2].y - y_min) / cell,
    ];

    // Bounding rows for the triangle.
    let row_lo = (gy[0].min(gy[1]).min(gy[2]).floor() as usize).min(ny.saturating_sub(1));
    let row_hi = (gy[0].max(gy[1]).max(gy[2]).ceil() as usize).min(ny.saturating_sub(1));

    for row in row_lo..=row_hi {
        let y = row as f64 + 0.5; // cell centre

        // Find X-intersections of the scanline with each triangle edge.
        let mut xs = Vec::with_capacity(2);
        for edge in &[[0, 1], [1, 2], [2, 0]] {
            let y0 = gy[edge[0]];
            let y1 = gy[edge[1]];
            if (y0 <= y && y1 > y) || (y1 <= y && y0 > y) {
                let t = (y - y0) / (y1 - y0);
                xs.push(gx[edge[0]] + t * (gx[edge[1]] - gx[edge[0]]));
            }
        }

        if xs.len() < 2 {
            // Degenerate (scanline touches vertex) — fill the vertex cell.
            if let Some(&x_val) = xs.first() {
                let col = (x_val as usize).min(nx.saturating_sub(1));
                grid[row * nx + col] = true;
            }
            continue;
        }

        // Sort and fill between the two X intersections.
        let (xl, xr) = if xs[0] < xs[1] {
            (xs[0], xs[1])
        } else {
            (xs[1], xs[0])
        };
        let col_lo = (xl.floor() as usize).min(nx.saturating_sub(1));
        let col_hi = (xr.ceil() as usize).min(nx.saturating_sub(1));
        for col in col_lo..=col_hi {
            grid[row * nx + col] = true;
        }
    }
}

/// Marching squares on a boolean grid, producing closed contour loops
/// in world XY coordinates.
///
/// Edge keys are canonicalized so adjacent cells sharing an edge use the
/// same key, enabling correct segment chaining.
///
/// Canonical edge keys `(row, col, orientation)`:
/// - Horizontal edge (0): midpoint of the edge between nodes (row,col) and (row,col+1)
/// - Vertical edge (1): midpoint of the edge between nodes (row,col) and (row+1,col)
#[expect(
    clippy::indexing_slicing,
    reason = "rows and cols run to ny - 1 and nx - 1, so row + 1 and col + 1 stay inside the nx x ny grid"
)]
fn marching_squares_grid(
    grid: &[bool],
    nx: usize,
    ny: usize,
    x_min: f64,
    y_min: f64,
    cell: f64,
) -> Vec<Vec<P2>> {
    if nx < 2 || ny < 2 {
        return Vec::new();
    }

    // Canonical edge key: (row, col, orientation).
    //   orientation 0 = horizontal (between (row,col) and (row,col+1))
    //   orientation 1 = vertical   (between (row,col) and (row+1,col))
    type EdgeKey = (usize, usize, u8);
    use std::collections::HashMap;

    let val = |row: usize, col: usize| -> bool { grid[row * nx + col] };

    let mut segments: Vec<(EdgeKey, EdgeKey)> = Vec::new();

    let rows = ny - 1;
    let cols = nx - 1;

    for row in 0..rows {
        for col in 0..cols {
            // Corners: bottom-left, bottom-right, top-right, top-left. This
            // is the same bl/br/tr/tl local frame `marching_squares::cell_case`
            // expects (increasing row = up), so no adapter is needed — see
            // that module's doc for the saddle (case 5/10) tie-break.
            let bl = val(row, col);
            let br = val(row, col + 1);
            let tr = val(row + 1, col + 1);
            let tl = val(row + 1, col);
            let case = cell_case(bl, br, tr, tl);

            // Canonical edge keys for this cell (row, col), ordered to match
            // `marching_squares`'s edge ids: 0=Left, 1=Bottom, 2=Right, 3=Top.
            let left: EdgeKey = (row, col, 1); // v-edge at col, between row and row+1
            let bottom: EdgeKey = (row, col, 0); // h-edge at row, between col and col+1
            let right: EdgeKey = (row, col + 1, 1); // v-edge at col+1, between row and row+1
            let top: EdgeKey = (row + 1, col, 0); // h-edge at row+1, between col and col+1
            let edge_keys = [left, bottom, right, top];

            for &(a, b) in cell_segments(case) {
                segments.push((edge_keys[a as usize], edge_keys[b as usize]));
            }
        }
    }

    // Build adjacency map.
    let mut adj: HashMap<EdgeKey, Vec<EdgeKey>> = HashMap::new();
    for (a, b) in &segments {
        adj.entry(*a).or_default().push(*b);
        adj.entry(*b).or_default().push(*a);
    }

    let mut used_edges: HashMap<EdgeKey, Vec<bool>> = HashMap::new();
    for (k, v) in &adj {
        used_edges.insert(*k, vec![false; v.len()]);
    }

    // Convert canonical edge key to world coordinate (midpoint of edge).
    let edge_pos = |key: &EdgeKey| -> P2 {
        let (row, col, orient) = *key;
        match orient {
            0 => {
                // Horizontal edge at row, between col and col+1
                P2::new(x_min + (col as f64 + 0.5) * cell, y_min + row as f64 * cell)
            }
            _ => {
                // Vertical edge at col, between row and row+1
                P2::new(x_min + col as f64 * cell, y_min + (row as f64 + 0.5) * cell)
            }
        }
    };

    let mut loops: Vec<Vec<P2>> = Vec::new();

    // The walk starts at the lowest edge key (row, then column, then
    // orientation), not in the map order. So each loop starts at its
    // lowest-Y, then lowest-X edge, the loops come in one order, and a
    // rebuild gives the same rings as the `geom_cache` silhouette memo.
    let mut start_keys: Vec<EdgeKey> = adj.keys().copied().collect();
    start_keys.sort_unstable();
    for start_key in start_keys {
        let Some(flags) = used_edges.get(&start_key) else {
            continue;
        };
        let Some(start_idx) = flags.iter().position(|&u| !u) else {
            continue;
        };

        let mut contour = vec![edge_pos(&start_key)];
        let mut cur = start_key;
        let mut cur_idx = start_idx;

        loop {
            if let Some(flags) = used_edges.get_mut(&cur)
                && let Some(f) = flags.get_mut(cur_idx)
            {
                *f = true;
            }

            let Some(neighbors) = adj.get(&cur) else {
                break;
            };
            let Some(&next) = neighbors.get(cur_idx) else {
                break;
            };

            // Mark reverse direction used.
            if let Some(neighbors) = adj.get(&next)
                && let Some(idx) = neighbors.iter().position(|k| *k == cur)
                && let Some(flags) = used_edges.get_mut(&next)
                && let Some(f) = flags.get_mut(idx)
            {
                *f = true;
            }

            if next == start_key {
                break; // closed loop
            }

            contour.push(edge_pos(&next));

            let Some(flags) = used_edges.get(&next) else {
                break;
            };
            let Some(next_idx) = flags.iter().position(|&u| !u) else {
                break;
            };
            cur = next;
            cur_idx = next_idx;
        }

        if contour.len() >= 3 {
            loops.push(contour);
        }
    }

    loops
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::toolpath::Move;

    /// Helper: build a CCW square boundary centered at origin.
    fn square_boundary(size: f64) -> Polygon2 {
        let h = size / 2.0;
        Polygon2::rectangle(-h, -h, h, h)
    }

    /// G-CLIPEDGE: a move that lies ON a diagonal boundary edge is inside
    /// under Center containment. The strict ray cast called its midpoint
    /// outside by rounding, so the clip deleted the move and the walk
    /// emitted a retract (marching-squares outlines are full of such steps).
    #[test]
    fn a_move_along_a_diagonal_edge_is_kept_g_clipedge() {
        // A notch with one diagonal step of a half cell (0.2 mm), as
        // marching squares makes at cell 0.4, placed at many X so the
        // rounding of the ray cast varies.
        let mut kept = 0;
        let n = 60;
        for k in 0..n {
            let x0 = 1.0 + 0.4 * f64::from(k) + 0.013 * f64::from(k % 7);
            let poly = Polygon2::new(vec![
                P2::new(0.0, 0.0),
                P2::new(40.0, 0.0),
                P2::new(40.0, 10.0),
                P2::new(x0 + 0.2, 10.0),
                P2::new(x0, 9.8),
                P2::new(0.0, 9.8),
            ]);
            let boundaries = [poly];
            let a = P3::new(x0, 9.8, 13.0);
            let b = P3::new(x0 + 0.2, 10.0, 13.0);
            let iv = maximal_inside_intervals(a, b, &ClipEdges::new(&boundaries));
            if matches!(iv.as_slice(), [(s, e)] if *s <= 1e-9 && *e >= 1.0 - 1e-9) {
                kept += 1;
            }
        }
        assert_eq!(kept, n, "a move on the edge must be one whole interval");
        // A move 10 µm outside the edge is still clipped.
        let poly = Polygon2::new(vec![
            P2::new(0.0, 0.0),
            P2::new(40.0, 0.0),
            P2::new(40.0, 10.0),
            P2::new(5.2, 10.0),
            P2::new(5.0, 9.8),
            P2::new(0.0, 9.8),
        ]);
        let a = P3::new(4.99, 9.81, 13.0);
        let b = P3::new(5.19, 10.01, 13.0);
        assert!(maximal_inside_intervals(a, b, &ClipEdges::owned(vec![poly])).is_empty());
    }

    // --- effective_boundary tests ---

    #[test]
    fn test_effective_boundary_center_unchanged() {
        let boundary = square_boundary(20.0);
        let result = effective_boundary(&boundary, ToolContainment::Center, 3.0);
        assert_eq!(result.len(), 1);
        assert!(
            (result[0].area() - boundary.area()).abs() < 1e-10,
            "Center containment should not change the boundary"
        );
    }

    #[test]
    fn test_effective_boundary_inside_shrinks() {
        let boundary = square_boundary(20.0);
        let result = effective_boundary(&boundary, ToolContainment::Inside, 2.0);
        assert!(!result.is_empty(), "Inside offset should produce a polygon");

        let total_area: f64 = result.iter().map(|p| p.area()).sum();
        // Original is 400, inset by 2 should be roughly (20-4)^2 = 256 (with rounded corners slightly more)
        assert!(
            total_area < boundary.area(),
            "Inside containment should shrink: got {} vs original {}",
            total_area,
            boundary.area()
        );
        assert!(
            total_area > 200.0,
            "Shrunk area {} is unexpectedly small",
            total_area
        );
    }

    #[test]
    fn test_effective_boundary_outside_expands() {
        let boundary = square_boundary(20.0);
        let result = effective_boundary(&boundary, ToolContainment::Outside, 2.0);
        assert!(
            !result.is_empty(),
            "Outside offset should produce a polygon"
        );

        let total_area: f64 = result.iter().map(|p| p.area()).sum();
        assert!(
            total_area > boundary.area(),
            "Outside containment should expand: got {} vs original {}",
            total_area,
            boundary.area()
        );
    }

    #[test]
    fn test_effective_boundary_inside_collapse() {
        // A 4x4 square with tool_radius=3 should collapse (inset by 3 exceeds half-width of 2)
        let boundary = square_boundary(4.0);
        let result = effective_boundary(&boundary, ToolContainment::Inside, 3.0);
        assert!(
            result.is_empty(),
            "Inside containment that exceeds half-width should collapse"
        );
    }

    // --- clip_toolpath_to_boundary tests ---

    #[test]
    fn test_clip_keeps_moves_inside() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 10.0, 20.0));
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0);
        tp.feed_to(P3::new(90.0, 50.0, -5.0), 1000.0);

        let clipped = clip_toolpath_to_boundary(&tp, &boundary, 20.0);

        // All targets are inside the boundary, so all moves should be preserved
        assert_eq!(clipped.moves.len(), tp.moves.len());
        for (orig, clip) in tp.moves.iter().zip(clipped.moves.iter()) {
            assert!(
                (orig.target.x - clip.target.x).abs() < 1e-10
                    && (orig.target.y - clip.target.y).abs() < 1e-10
                    && (orig.target.z - clip.target.z).abs() < 1e-10,
                "Inside moves should be preserved exactly"
            );
        }
    }

    #[test]
    fn test_clip_converts_outside_to_rapids() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 50.0, 50.0);
        let safe_z = 20.0;

        let mut tp = Toolpath::new();
        // Start inside
        tp.rapid_to(P3::new(25.0, 25.0, safe_z));
        tp.feed_to(P3::new(25.0, 25.0, -5.0), 1000.0);
        // Move outside
        tp.feed_to(P3::new(75.0, 25.0, -5.0), 1000.0);
        // Move back inside
        tp.feed_to(P3::new(25.0, 25.0, -5.0), 1000.0);

        let clipped = clip_toolpath_to_boundary(&tp, &boundary, safe_z);

        // Check that the outside move (target 75,25) became a rapid at safe_z
        let outside_moves: Vec<&Move> = clipped
            .moves
            .iter()
            .filter(|m| (m.target.x - 75.0).abs() < 1e-10)
            .collect();
        assert!(
            !outside_moves.is_empty(),
            "Should have a move targeting the outside position"
        );
        for m in &outside_moves {
            assert_eq!(
                m.move_type,
                MoveType::Rapid,
                "Outside move should be converted to rapid"
            );
            assert!(
                (m.target.z - safe_z).abs() < 1e-10,
                "Outside move should be at safe_z, got z={}",
                m.target.z
            );
        }
    }

    #[test]
    fn test_clip_empty_toolpath() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let tp = Toolpath::new();
        let clipped = clip_toolpath_to_boundary(&tp, &boundary, 20.0);
        assert!(clipped.moves.is_empty());
    }

    #[test]
    fn test_clip_all_outside() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let safe_z = 20.0;

        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0);
        tp.feed_to(P3::new(60.0, 50.0, -5.0), 1000.0);

        let clipped = clip_toolpath_to_boundary(&tp, &boundary, safe_z);

        // All moves should be rapids at safe_z
        for m in &clipped.moves {
            assert_eq!(m.move_type, MoveType::Rapid);
            assert!(
                (m.target.z - safe_z).abs() < 1e-10,
                "All-outside moves should be at safe_z"
            );
        }
    }

    #[test]
    fn test_clip_reentry_plunges() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 50.0, 50.0);
        let safe_z = 20.0;
        let feed = 1000.0;

        let mut tp = Toolpath::new();
        // Approach from outside
        tp.rapid_to(P3::new(-10.0, 25.0, safe_z));
        // Enter the boundary
        tp.feed_to(P3::new(25.0, 25.0, -5.0), feed);

        let clipped = clip_toolpath_to_boundary(&tp, &boundary, safe_z);

        // Re-entry occurs at the segment's interpolated boundary point, not
        // at the row's target. This segment reaches x=0 at t=2/7.
        let entry_z = safe_z + (2.0 / 7.0) * (-5.0 - safe_z);
        let has_rapid_above_target = clipped.moves.iter().any(|m| {
            m.move_type == MoveType::Rapid
                && m.target.x.abs() < 1e-10
                && (m.target.y - 25.0).abs() < 1e-10
                && (m.target.z - safe_z).abs() < 1e-10
        });
        assert!(
            has_rapid_above_target,
            "Re-entry should produce a rapid to safe_z above the target"
        );

        let has_plunge = clipped.moves.iter().any(|m| {
            matches!(m.move_type, MoveType::Linear { feed_rate } if (feed_rate - feed).abs() < 1e-10)
                && m.intent == MoveIntent::EntryPlunge
                && m.target.x.abs() < 1e-10
                && (m.target.z - entry_z).abs() < 1e-10
        });
        assert!(
            has_plunge,
            "Re-entry should plunge to the interpolated segment entry"
        );
    }

    #[test]
    fn clip_face_like_crossings_retain_only_in_boundary_clearing_cuts() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let safe_z = 20.0;
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(-5.0, 5.0, safe_z));
        tp.feed_to_with_intent(P3::new(5.0, 5.0, -2.0), 1_000.0, MoveIntent::ClearingCut);
        tp.feed_to_with_intent(P3::new(15.0, 5.0, -2.0), 1_000.0, MoveIntent::ClearingCut);

        let clipped = clip_toolpath_to_boundary(&tp, &boundary, safe_z);
        let cuts: Vec<_> = clipped
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::ClearingCut)
            .collect();

        assert_eq!(cuts.len(), 2, "both halves of the Face-like row survive");
        assert!((cuts[0].target.x - 5.0).abs() < 1e-10);
        assert!((cuts[1].target.x - 10.0).abs() < 1e-10);
        assert!(clipped.moves.iter().all(|m| {
            m.intent != MoveIntent::ClearingCut || (0.0..=10.0).contains(&m.target.x)
        }));
        assert!(
            clipped
                .moves
                .iter()
                .any(|m| { m.intent == MoveIntent::Retract && (m.target.x - 10.0).abs() < 1e-10 })
        );
    }

    #[test]
    fn clip_outside_to_outside_face_row_retains_full_inside_cut() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let safe_z = 20.0;
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(-2.0, 5.0, safe_z));
        tp.feed_to_with_intent(P3::new(-2.0, 5.0, -2.0), 300.0, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(P3::new(12.0, 5.0, -2.0), 1_000.0, MoveIntent::ClearingCut);

        let (clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, safe_z);
        let retained = clipped.moves.windows(2).find(|moves| {
            moves[0].intent == MoveIntent::EntryPlunge && moves[1].intent == MoveIntent::ClearingCut
        });
        let Some([entry, cut]) = retained else {
            panic!("retained cut should immediately follow its generated entry plunge");
        };

        // Move has no explicit start: the preceding plunge establishes x=0,
        // and the retained source move's target establishes the x=10 exit.
        assert!(entry.target.x.abs() < 1e-10);
        assert!((entry.target.y - 5.0).abs() < 1e-10);
        assert!((entry.target.z - (-2.0)).abs() < 1e-10);
        assert!(
            matches!(cut.move_type, MoveType::Linear { feed_rate } if (feed_rate - 1_000.0).abs() < 1e-10)
        );
        assert!((cut.target.x - 10.0).abs() < 1e-10);
        assert!((cut.target.y - entry.target.y).abs() < 1e-10);
        assert!((cut.target.z - entry.target.z).abs() < 1e-10);
        assert_eq!(mapping, vec![0, 1, 2, 7]);
    }

    #[test]
    fn outside_to_inside_arc_links_then_entry_plunges_without_arc_cut() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let safe_z = 20.0;
        let plunge_rate = 300.0;
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(-2.0, 5.0, safe_z));
        tp.arc_cw_to_with_intent(
            P3::new(5.0, 5.0, -2.0),
            7.0,
            0.0,
            1_000.0,
            MoveIntent::ClearingCut,
        );

        let clipped = clip_toolpath_to_boundary_set_with_provenance(
            &tp,
            std::slice::from_ref(&boundary),
            safe_z,
            crate::feeds::entry_rule::EntryPlungeFeed::of_op_plunge_rate(Some(plunge_rate)).ok(),
        )
        .0;

        assert!(clipped.moves.iter().all(|m| {
            !matches!(
                m.move_type,
                MoveType::ArcCW { .. } | MoveType::ArcCCW { .. }
            )
        }));
        let arc_output = &clipped.moves[1..];
        assert_eq!(arc_output.len(), 2);
        assert!(matches!(arc_output[0].move_type, MoveType::Rapid));
        assert_eq!(arc_output[0].intent, MoveIntent::Linking);
        assert_eq!(arc_output[0].target, P3::new(5.0, 5.0, safe_z));
        assert!(
            matches!(arc_output[1].move_type, MoveType::Linear { feed_rate } if (feed_rate - plunge_rate).abs() < 1e-10)
        );
        assert_eq!(arc_output[1].intent, MoveIntent::EntryPlunge);
        assert_eq!(arc_output[1].target, P3::new(5.0, 5.0, -2.0));
    }

    #[test]
    fn clip_tags_exit_retract_and_linking() {
        // Crossing from inside to outside retains the cut to the boundary,
        // then retracts there before linking to the outside target.
        let boundary = Polygon2::rectangle(0.0, 0.0, 50.0, 50.0);
        let safe_z = 20.0;

        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(25.0, 25.0, -5.0), 1000.0); // inside (first move)
        tp.feed_to(P3::new(75.0, 25.0, -5.0), 1000.0); // outside (crossing out)

        let clipped = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, safe_z).0;

        let retract = clipped.moves.iter().any(|m| {
            m.move_type == MoveType::Rapid
                && m.intent == MoveIntent::Retract
                && (m.target.x - 50.0).abs() < 1e-10
                && (m.target.y - 25.0).abs() < 1e-10
                && (m.target.z - safe_z).abs() < 1e-10
        });
        assert!(
            retract,
            "exit should retract at the boundary, tagged Retract"
        );

        let linking = clipped.moves.iter().any(|m| {
            m.move_type == MoveType::Rapid
                && m.intent == MoveIntent::Linking
                && (m.target.x - 75.0).abs() < 1e-10
                && (m.target.y - 25.0).abs() < 1e-10
                && (m.target.z - safe_z).abs() < 1e-10
        });
        assert!(
            linking,
            "exit should rapid over to the new target at safe_z, tagged Linking"
        );
    }

    // --- point_in_polygon helper tests ---

    #[test]
    fn test_point_in_polygon_inside() {
        let sq = square_boundary(10.0);
        assert!(sq.contains_point(&P2::new(0.0, 0.0)));
        assert!(sq.contains_point(&P2::new(4.0, 4.0)));
    }

    #[test]
    fn test_point_in_polygon_outside() {
        let sq = square_boundary(10.0);
        assert!(!sq.contains_point(&P2::new(10.0, 10.0)));
        assert!(!sq.contains_point(&P2::new(-6.0, 0.0)));
    }

    #[test]
    fn test_point_in_polygon_with_hole() {
        // 20x20 square with 6x6 hole in center
        let hole = vec![
            P2::new(-3.0, -3.0),
            P2::new(-3.0, 3.0),
            P2::new(3.0, 3.0),
            P2::new(3.0, -3.0),
        ]; // CW
        let poly = Polygon2::with_holes(square_boundary(20.0).exterior, vec![hole]);
        // Inside exterior but outside hole
        assert!(poly.contains_point(&P2::new(8.0, 0.0)));
        // Inside the hole
        assert!(!poly.contains_point(&P2::new(0.0, 0.0)));
    }

    #[test]
    fn subtract_keepouts_cuts_holes() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let ko1 = Polygon2::rectangle(10.0, 10.0, 20.0, 20.0);
        let ko2 = Polygon2::rectangle(70.0, 70.0, 90.0, 90.0);

        let result = subtract_keepouts(std::slice::from_ref(&boundary), &[ko1, ko2])
            .expect("the keep-outs meet the boundary");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].holes.len(), 2);
        assert!(result[0].contains_point(&P2::new(50.0, 50.0)));
        assert!(!result[0].contains_point(&P2::new(15.0, 15.0)));
        assert!(!result[0].contains_point(&P2::new(80.0, 80.0)));
    }

    #[test]
    fn subtract_keepouts_with_none_that_meets_is_none() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        assert!(subtract_keepouts(std::slice::from_ref(&boundary), &[]).is_none());
        let far = Polygon2::rectangle(200.0, 200.0, 210.0, 210.0);
        assert!(subtract_keepouts(std::slice::from_ref(&boundary), &[far]).is_none());
    }

    /// G-KEEPOUT: a keep-out across the edge cuts a notch; one across the
    /// whole area keeps both parts; one over the whole area leaves none.
    #[test]
    fn subtract_keepouts_notches_splits_and_covers_g_keepout() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let area = |ko: Polygon2| {
            subtract_keepouts(std::slice::from_ref(&boundary), &[ko])
                .expect("the keep-out meets the boundary")
        };
        let notch = area(Polygon2::rectangle(90.0, 40.0, 120.0, 60.0));
        assert_eq!(notch.len(), 1);
        assert!(notch[0].holes.is_empty());
        assert!((notch[0].area().abs() - (10_000.0 - 200.0)).abs() < 1e-6);
        assert!(!notch[0].contains_point(&P2::new(95.0, 50.0)));
        let split = area(Polygon2::rectangle(40.0, -10.0, 60.0, 110.0));
        assert_eq!(split.len(), 2);
        assert!(area(Polygon2::rectangle(-10.0, -10.0, 110.0, 110.0)).is_empty());
    }

    /// G-KEEPOUT (e): with no keep-out the machinable area is the
    /// containment offset of the outlines, point for point, for every
    /// containment. A job with no obstacle keeps its boundary.
    #[test]
    fn machinable_area_with_no_keep_out_is_the_containment_offset_g_keepout() {
        let outline = Polygon2::new(vec![
            P2::new(0.0, 0.0),
            P2::new(40.0, 0.0),
            P2::new(40.0, 25.0),
            P2::new(20.0, 35.0),
            P2::new(0.0, 25.0),
        ]);
        for containment in [
            ToolContainment::Center,
            ToolContainment::Inside,
            ToolContainment::Outside,
        ] {
            let (want, want_failure) = effective_boundary_reported(&outline, containment, 3.0);
            let (got, got_failure) =
                machinable_area(std::slice::from_ref(&outline), containment, 3.0, &[]);
            assert_eq!(got.len(), want.len(), "{containment:?}");
            for (g, w) in got.iter().zip(&want) {
                assert_eq!(g.exterior, w.exterior, "{containment:?}");
                assert_eq!(g.holes, w.holes, "{containment:?}");
            }
            assert_eq!(got_failure.is_some(), want_failure.is_some());
        }
    }

    /// G-KEEPOUT: the keep-out keeps its size and gains the tool term, for
    /// each containment; no offset of the outline changes it.
    #[test]
    fn machinable_area_keeps_the_keep_out_and_its_tool_term_g_keepout() {
        let outline = Polygon2::rectangle(-40.0, -40.0, 40.0, 40.0);
        let keep_out = Polygon2::rectangle(-5.0, -5.0, 5.0, 5.0);
        for (containment, term) in [
            (ToolContainment::Center, 0.0),
            (ToolContainment::Inside, 3.0),
            (ToolContainment::Outside, 0.0),
        ] {
            let (area, failure) = machinable_area(
                std::slice::from_ref(&outline),
                containment,
                3.0,
                std::slice::from_ref(&keep_out),
            );
            assert!(failure.is_none());
            let set = crate::geometry::region_set::RegionSet::new(area);
            // Just inside the grown keep-out: out of the area.
            let inside = 5.0 + term - 0.05;
            assert!(!set.contains(&P2::new(inside, 0.0)), "{containment:?}");
            // Just outside it: in the area.
            let outside = 5.0 + term + 0.05;
            assert!(set.contains(&P2::new(outside, 0.0)), "{containment:?}");
        }
    }

    // --- model_silhouette tests ---

    /// Each build of one mesh gives the same rings in the same order, each
    /// ring from the same start point. A build reads a fresh `HashMap`
    /// order, so eight builds catch a ring start that follows the map.
    #[test]
    fn silhouette_rings_start_at_the_same_point_each_build() {
        let mesh = crate::mesh::make_test_hemisphere(8.0, 12);
        let rings = |polys: &[Polygon2]| -> Vec<Vec<P2>> {
            polys.iter().map(|p| p.exterior.clone()).collect()
        };
        let first = rings(&model_silhouette(&mesh, None));
        assert!(!first.is_empty(), "the hemisphere has a silhouette");
        for _ in 0..8 {
            assert_eq!(rings(&model_silhouette(&mesh, None)), first);
        }
    }

    #[test]
    fn silhouette_flat_square() {
        // A 40×40 flat quad at Z=0 centred at origin should produce a
        // silhouette polygon covering roughly that area.
        let mesh = crate::mesh::make_test_flat(40.0);
        let polys = model_silhouette(&mesh, Some(1.0));

        assert!(!polys.is_empty(), "Silhouette should produce polygons");
        let total_area: f64 = polys.iter().map(|p| p.area()).sum();
        // Expect roughly 40×40 = 1600, with some rasterization error.
        assert!(
            total_area > 1200.0 && total_area < 2000.0,
            "Silhouette area {} should be near 1600",
            total_area
        );

        // Centre of mesh should be inside the silhouette.
        assert!(
            polys.iter().any(|p| p.contains_point(&P2::new(0.0, 0.0))),
            "Centre should be inside silhouette"
        );
        // Well outside the mesh should not be inside.
        assert!(
            !polys.iter().any(|p| p.contains_point(&P2::new(50.0, 50.0))),
            "Point outside mesh should be outside silhouette"
        );
    }

    #[test]
    fn silhouette_hemisphere() {
        // A hemisphere of radius 10 should have silhouette area ≈ π·10² ≈ 314.
        let mesh = crate::mesh::make_test_hemisphere(10.0, 8);
        let polys = model_silhouette(&mesh, Some(0.5));

        assert!(!polys.is_empty(), "Hemisphere should produce silhouette");
        let total_area: f64 = polys.iter().map(|p| p.area()).sum();
        assert!(
            total_area > 200.0 && total_area < 450.0,
            "Hemisphere silhouette area {} should be near π·100 ≈ 314",
            total_area
        );

        // Centre should be inside.
        assert!(polys.iter().any(|p| p.contains_point(&P2::new(0.0, 0.0))));
    }

    // --- clip_toolpath_to_boundary_with_provenance tests ---

    #[test]
    fn provenance_pure_inside_is_one_to_one() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 10.0, 20.0));
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0);
        tp.feed_to(P3::new(90.0, 50.0, -5.0), 1000.0);

        let (clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, 20.0);
        assert_eq!(mapping, vec![0, 1, 2, 3]);
        assert_eq!(clipped.moves.len(), 3);
    }

    #[test]
    fn provenance_pure_outside_is_one_to_one() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0);
        tp.feed_to(P3::new(60.0, 50.0, -5.0), 1000.0);

        let (clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, 20.0);
        assert_eq!(mapping, vec![0, 1, 2]);
        assert_eq!(clipped.moves.len(), 2);
    }

    #[test]
    fn provenance_crossing_in_doubles_one_input() {
        // First move starts outside, then crosses to inside on move 2 → that
        // move emits 2 outputs (rapid up + plunge). Boundary at x=50.
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(-10.0, 50.0, -5.0), 1000.0); // outside
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0); // inside (crossing in)
        tp.feed_to(P3::new(60.0, 50.0, -5.0), 1000.0); // inside

        let (clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, 20.0);
        // input 0 → 1 output (rapid at safe_z)
        // input 1 → 3 outputs (rapid, plunge, retained cut)
        // input 2 → 1 output (kept)
        // sentinel = 5
        assert_eq!(mapping, vec![0, 1, 4, 5]);
        assert_eq!(clipped.moves.len(), 5);
    }

    #[test]
    fn provenance_crossing_out_doubles_one_input() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0); // inside (first)
        tp.feed_to(P3::new(60.0, 50.0, -5.0), 1000.0); // inside
        tp.feed_to(P3::new(150.0, 50.0, -5.0), 1000.0); // outside (crossing out)

        let (clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, 20.0);
        // input 0 → 1 output (kept)
        // input 1 → 1 output (kept)
        // input 2 → 3 outputs (retained cut to boundary + retract + rapid)
        // sentinel = 5
        assert_eq!(mapping, vec![0, 1, 2, 5]);
        assert_eq!(clipped.moves.len(), 5);
    }

    #[test]
    fn provenance_empty_returns_zero_sentinel() {
        let boundary = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let tp = Toolpath::new();
        let (clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, 20.0);
        assert!(clipped.moves.is_empty());
        assert_eq!(mapping, vec![0]);
    }

    #[test]
    fn provenance_remap_preserves_span_through_crossing() {
        // Build a 3-move toolpath: outside → inside → inside, with a Region
        // span covering moves 1..3. After remap the Region should include the
        // inserted plunge between input moves 0 and 1.
        use crate::trace::toolpath_spans::{Span, SpanKind};
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);
        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(-10.0, 50.0, -5.0), 1000.0);
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0);
        tp.feed_to(P3::new(60.0, 50.0, -5.0), 1000.0);

        let region = Span::new(1, 3, SpanKind::Region);
        let (_clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, 20.0);
        let remapped = region.remap(&mapping);
        // input 1..3 → output 1..5 per the prior crossing-in test.
        assert_eq!(remapped.start_move, 1);
        assert_eq!(remapped.end_move, 5);
    }

    #[test]
    fn silhouette_winding_correct() {
        // Verify that silhouette output has correct winding
        // (exteriors CCW = positive signed area after detect_containment).
        let mesh = crate::mesh::make_test_flat(40.0);
        let polys = model_silhouette(&mesh, Some(1.0));
        assert!(!polys.is_empty());

        for p in &polys {
            assert!(
                p.has_correct_winding(),
                "Polygon should have correct winding"
            );
        }
    }

    // --- clip_toolpath_to_boundary_set_with_provenance tests ---

    #[test]
    fn set_clip_single_element_matches_single_polygon_clip() {
        // Property test: a 1-element boundary set must produce byte-identical
        // results to the single-polygon clip on a path that crosses in and
        // out — the single-polygon function is now a thin wrapper over the
        // set version with `std::slice::from_ref`, so this pins that the
        // delegation didn't change behaviour.
        let boundary = Polygon2::rectangle(0.0, 0.0, 100.0, 100.0);

        // A simple "L" path: outside -> inside -> inside (corner) -> outside.
        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(-10.0, 50.0, -5.0), 1000.0); // outside
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0); // inside (crossing in)
        tp.feed_to(P3::new(50.0, 90.0, -5.0), 1000.0); // inside (corner)
        tp.feed_to(P3::new(150.0, 90.0, -5.0), 1000.0); // outside (crossing out)

        let (single_clipped, single_mapping) =
            clip_toolpath_to_boundary_with_provenance(&tp, &boundary, 20.0);
        let (set_clipped, set_mapping) =
            clip_toolpath_to_boundary_set_with_provenance(&tp, &[boundary], 20.0, None);

        assert_eq!(single_mapping, set_mapping);
        assert_eq!(single_clipped.moves.len(), set_clipped.moves.len());
        for (a, b) in single_clipped.moves.iter().zip(set_clipped.moves.iter()) {
            assert_eq!(a.move_type, b.move_type);
            assert!((a.target.x - b.target.x).abs() < 1e-10);
            assert!((a.target.y - b.target.y).abs() < 1e-10);
            assert!((a.target.z - b.target.z).abs() < 1e-10);
        }
    }

    #[test]
    fn set_clip_two_disjoint_regions_keeps_moves_inside_either() {
        // Two disjoint 10x10 squares, far apart. A path visiting a point in
        // each region should keep both moves; the "island A" test alone
        // (single-polygon clip against just square A) would reject the
        // square-B move, which is exactly the gap the set version closes.
        let region_a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let region_b = Polygon2::rectangle(100.0, 100.0, 110.0, 110.0);
        let regions = [region_a, region_b];

        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(5.0, 5.0, -5.0), 1000.0); // inside region A
        tp.feed_to(P3::new(105.0, 105.0, -5.0), 1000.0); // inside region B

        let (clipped, _mapping) =
            clip_toolpath_to_boundary_set_with_provenance(&tp, &regions, 20.0, None);

        // Both targets should survive as cutting moves (not converted to
        // rapids), since each is inside at least one region of the set.
        for target in [(5.0, 5.0), (105.0, 105.0)] {
            let kept = clipped.moves.iter().any(|m| {
                m.move_type != MoveType::Rapid
                    && (m.target.x - target.0).abs() < 1e-10
                    && (m.target.y - target.1).abs() < 1e-10
            });
            assert!(kept, "move to {target:?} should be preserved as a cut");
        }
    }

    #[test]
    fn clip_segment_splits_around_hole_with_safe_gap() {
        let mut hole = Polygon2::rectangle(4.0, 4.0, 6.0, 6.0).exterior;
        hole.reverse();
        let boundary = Polygon2::with_holes(
            Polygon2::rectangle(0.0, 0.0, 10.0, 10.0).exterior,
            vec![hole],
        );
        let safe_z = 20.0;
        let mut tp = Toolpath::new();
        tp.feed_to_with_intent(P3::new(2.0, 5.0, -2.0), 1_000.0, MoveIntent::ClearingCut);
        tp.feed_to_with_intent(P3::new(8.0, 5.0, -2.0), 1_000.0, MoveIntent::ClearingCut);

        let (clipped, mapping) = clip_toolpath_to_boundary_with_provenance(&tp, &boundary, safe_z);
        let cuts: Vec<_> = clipped
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::ClearingCut)
            .collect();

        assert_eq!(cuts.len(), 3, "first move plus both sides of the hole");
        assert!((cuts[1].target.x - 4.0).abs() < 1e-10);
        assert!((cuts[2].target.x - 8.0).abs() < 1e-10);
        assert!(clipped.moves.iter().any(|m| {
            m.intent == MoveIntent::Retract
                && (m.target.x - 4.0).abs() < 1e-10
                && (m.target.z - safe_z).abs() < 1e-10
        }));
        assert!(clipped.moves.iter().any(|m| {
            m.intent == MoveIntent::EntryPlunge
                && (m.target.x - 6.0).abs() < 1e-10
                && (m.target.z - (-2.0)).abs() < 1e-10
        }));
        assert_eq!(mapping, vec![0, 1, 6]);
    }

    #[test]
    fn set_clip_one_segment_retains_each_disjoint_region() {
        let regions = [
            Polygon2::rectangle(0.0, 0.0, 2.0, 2.0),
            Polygon2::rectangle(4.0, 0.0, 6.0, 2.0),
        ];
        let safe_z = 20.0;
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(-1.0, 1.0, safe_z));
        tp.feed_to_with_intent(P3::new(7.0, 1.0, -2.0), 1_000.0, MoveIntent::ClearingCut);

        let (clipped, mapping) = clip_toolpath_to_boundary_set_with_provenance(
            &tp,
            &regions,
            safe_z,
            crate::feeds::entry_rule::EntryPlungeFeed::of_op_plunge_rate(Some(250.0)).ok(),
        );
        let cuts: Vec<_> = clipped
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::ClearingCut)
            .collect();
        let entries: Vec<_> = clipped
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::EntryPlunge)
            .collect();

        assert_eq!(cuts.len(), 2);
        assert!((cuts[0].target.x - 2.0).abs() < 1e-10);
        assert!((cuts[1].target.x - 6.0).abs() < 1e-10);
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|m| {
            matches!(m.move_type, MoveType::Linear { feed_rate } if (feed_rate - 250.0).abs() < 1e-10)
        }));
        assert_eq!(mapping, vec![0, 1, 10]);
    }

    #[test]
    fn set_clip_gap_between_regions_becomes_retract() {
        // A move that lands strictly between two disjoint regions (inside
        // neither) must be converted to a rapid at safe_z, same as the
        // single-polygon "outside" case.
        let region_a = Polygon2::rectangle(0.0, 0.0, 10.0, 10.0);
        let region_b = Polygon2::rectangle(100.0, 100.0, 110.0, 110.0);
        let regions = [region_a, region_b];
        let safe_z = 20.0;

        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(5.0, 5.0, -5.0), 1000.0); // inside region A
        tp.feed_to(P3::new(50.0, 50.0, -5.0), 1000.0); // in the gap (inside neither)
        tp.feed_to(P3::new(105.0, 105.0, -5.0), 1000.0); // inside region B

        let (clipped, _mapping) =
            clip_toolpath_to_boundary_set_with_provenance(&tp, &regions, safe_z, None);

        let gap_moves: Vec<&Move> = clipped
            .moves
            .iter()
            .filter(|m| (m.target.x - 50.0).abs() < 1e-10 && (m.target.y - 50.0).abs() < 1e-10)
            .collect();
        assert!(
            !gap_moves.is_empty(),
            "should have a move targeting the gap position"
        );
        for m in &gap_moves {
            assert_eq!(
                m.move_type,
                MoveType::Rapid,
                "gap-between-regions move should be converted to rapid"
            );
            assert!(
                (m.target.z - safe_z).abs() < 1e-10,
                "gap move should be at safe_z, got z={}",
                m.target.z
            );
        }
    }

    #[test]
    fn set_clip_empty_set_treats_everything_as_outside() {
        // An empty boundary set has no "inside" anywhere — every move should
        // become a rapid, matching `test_clip_all_outside`'s single-polygon
        // behaviour with a boundary that excludes the whole path.
        let regions: [Polygon2; 0] = [];
        let safe_z = 20.0;

        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(5.0, 5.0, -5.0), 1000.0);
        tp.feed_to(P3::new(6.0, 5.0, -5.0), 1000.0);

        let (clipped, _mapping) =
            clip_toolpath_to_boundary_set_with_provenance(&tp, &regions, safe_z, None);

        for m in &clipped.moves {
            assert_eq!(m.move_type, MoveType::Rapid);
            assert!((m.target.z - safe_z).abs() < 1e-10);
        }
    }

    /// A permit that allows the tool only at or above `floor_z` inside the
    /// X band `x0..x1`, and everywhere outside the band: the head zone of
    /// an obstacle at one level.
    struct BandFloor {
        x0: f64,
        x1: f64,
        floor_z: f64,
    }

    impl ClipPermit for BandFloor {
        fn point_allowed(&self, p: P3) -> bool {
            p.x < self.x0 || p.x > self.x1 || p.z >= self.floor_z
        }

        fn allowed_intervals(&self, start: P3, end: P3) -> Vec<(f64, f64)> {
            // The tests below use only moves along one axis.
            let (a, b) = (self.point_allowed(start), self.point_allowed(end));
            if a && b {
                return vec![(0.0, 1.0)];
            }
            if !a && !b {
                return Vec::new();
            }
            let t = if (end.z - start.z).abs() > 0.0 {
                (self.floor_z - start.z) / (end.z - start.z)
            } else {
                let edge = if start.x < self.x0 || end.x < self.x0 {
                    self.x0
                } else {
                    self.x1
                };
                (edge - start.x) / (end.x - start.x)
            };
            if a { vec![(0.0, t)] } else { vec![(t, 1.0)] }
        }

        fn arc_allowed(&self, start: P3, m: &Move) -> bool {
            self.point_allowed(start) && self.point_allowed(m.target)
        }
    }

    /// P31 A: the clip keeps the upper part of a lift in place (a tab
    /// lift). The re-entry goes down to the top of the kept piece, not to
    /// its low end and back up. Before the fix the walk gave a plunge to
    /// Z 0.5 and a lift to Z 2 (operator file idx 17, two sites).
    #[test]
    fn a_reentry_into_a_lift_in_place_stops_at_its_top_p31() {
        let permit = BandFloor {
            x0: 10.0,
            x1: 30.0,
            floor_z: 0.5,
        };
        let safe_z = 20.0;
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, safe_z));
        tp.feed_to(P3::new(0.0, 0.0, 0.0), 300.0);
        // The floor pass enters the band, where the level Z 0 is not allowed.
        tp.feed_to(P3::new(20.0, 0.0, 0.0), 1000.0);
        // The tab lift, in place and inside the band: Z 0 to Z 2.
        tp.feed_to(P3::new(20.0, 0.0, 2.0), 1000.0);
        // The tab top, out of the band.
        tp.feed_to(P3::new(40.0, 0.0, 2.0), 1000.0);

        let (clipped, _mapping, reentries) =
            clip_walk(&tp, &permit, safe_z, None, &ClipReentries::default());

        let lowest_in_band = clipped
            .moves
            .iter()
            .filter(|m| m.target.x > 10.0 && m.target.x < 30.0)
            .map(|m| m.target.z)
            .fold(f64::INFINITY, f64::min);
        assert!(
            (lowest_in_band - 2.0).abs() < 1e-12,
            "the tool goes no lower than the top of the lift inside the band: {lowest_in_band}"
        );
        let plunges: Vec<&Move> = clipped
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::EntryPlunge)
            .collect();
        assert_eq!(plunges.len(), 1, "one re-entry descent");
        let plunge = plunges[0];
        assert!((plunge.target.x - 20.0).abs() < 1e-12 && (plunge.target.z - 2.0).abs() < 1e-12);
        assert_eq!(reentries.len(), 1, "the descent is a recorded re-entry");
        assert_eq!(
            clipped.moves[reentries.indices()[0]].target,
            plunge.target,
            "the record names the descent"
        );
        assert!(
            clipped.moves.last().is_some_and(|last| {
                (last.target.x - 40.0).abs() < 1e-12 && (last.target.z - 2.0).abs() < 1e-12
            }),
            "the tab top is kept to its end"
        );
    }

    // --- G-LIVELINK: the clip keeps an accepted lifted link whole ---

    /// Two islands on the X axis, a gap from x = 2 to x = 8.
    fn two_islands() -> [Polygon2; 2] {
        [
            Polygon2::rectangle(-1.0, -1.0, 2.0, 1.0),
            Polygon2::rectangle(8.0, -1.0, 11.0, 1.0),
        ]
    }

    /// A cut in island A, a lifted link over the gap (exit leg, traverse,
    /// landing), a cut in island B. `cut_end_x` is where the first cut ends:
    /// past x = 2 it leaves island A.
    fn cut_link_cut(cut_end_x: f64) -> Toolpath {
        let mut tp = Toolpath::new();
        tp.rapid_to_with_intent(P3::new(0.0, 0.0, 5.0), MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(0.0, 0.0, 0.0), 300.0, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(
            P3::new(cut_end_x, 0.0, 0.0),
            1_000.0,
            MoveIntent::FinishingCut,
        );
        tp.feed_to_with_intent(P3::new(cut_end_x, 0.0, 2.0), 1_000.0, MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(9.0, 0.0, 2.0), 1_000.0, MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(9.0, 0.0, 0.0), 1_000.0, MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(10.0, 0.0, 0.0), 1_000.0, MoveIntent::FinishingCut);
        tp
    }

    /// Clip `tp` with `record` on the record and `room` as the link room.
    fn clip_with_links(tp: Toolpath, record: &[[P3; 2]], room: Option<&[Polygon2]>) -> Toolpath {
        let mut annotated = AnnotatedToolpath::new(tp);
        for [a, b] in record {
            annotated.produced.airborne_links.record(*a, *b);
        }
        let clipped = clip_annotated_to_boundary_set_keeping_links(
            Reentering::none(annotated),
            &two_islands(),
            room,
            20.0,
            None,
        );
        clipped
            .reconcile(&mut ReconcileSet::empty())
            .annotated()
            .toolpath
            .clone()
    }

    fn the_traverse() -> [P3; 2] {
        [P3::new(1.0, 0.0, 2.0), P3::new(9.0, 0.0, 2.0)]
    }

    fn open_room() -> Vec<Polygon2> {
        vec![Polygon2::rectangle(-50.0, -50.0, 50.0, 50.0)]
    }

    fn has_retract(tp: &Toolpath) -> bool {
        tp.moves.iter().any(|m| m.intent == MoveIntent::Retract)
    }

    #[test]
    fn a_recorded_lifted_link_crosses_the_gap_whole_g_livelink() {
        let room = open_room();
        let out = clip_with_links(cut_link_cut(1.0), &[the_traverse()], Some(&room));
        assert!(
            !has_retract(&out),
            "the lifted link stays down: {:?}",
            out.moves
        );
        let traverse = out.moves.windows(2).any(|w| {
            w[1].move_type != MoveType::Rapid
                && w[0].target == the_traverse()[0]
                && w[1].target == the_traverse()[1]
        });
        assert!(traverse, "the traverse is kept whole: {:?}", out.moves);
    }

    #[test]
    fn a_link_off_the_record_is_clipped_g_livelink() {
        let room = open_room();
        // The same lifted link with an empty record, and with no room.
        let off_record = clip_with_links(cut_link_cut(1.0), &[], Some(&room));
        assert!(has_retract(&off_record), "{:?}", off_record.moves);
        let no_room = clip_with_links(cut_link_cut(1.0), &[the_traverse()], None);
        assert!(has_retract(&no_room), "{:?}", no_room.moves);
    }

    #[test]
    fn a_cutting_move_that_leaves_the_territory_is_still_clipped_g_livelink() {
        let room = open_room();
        // A cut across the gap, with the record of another (lifted) move.
        let mut tp = Toolpath::new();
        tp.rapid_to_with_intent(P3::new(0.0, 0.0, 5.0), MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(0.0, 0.0, 0.0), 300.0, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(P3::new(10.0, 0.0, 0.0), 1_000.0, MoveIntent::FinishingCut);
        let out = clip_with_links(tp, &[the_traverse()], Some(&room));
        assert!(has_retract(&out), "{:?}", out.moves);
        for m in &out.moves {
            if m.intent == MoveIntent::FinishingCut {
                assert!(
                    m.target.x <= 2.0 + 1e-9 || m.target.x >= 8.0 - 1e-9,
                    "a cut ends in the gap: {:?}",
                    m.target
                );
            }
        }
    }

    #[test]
    fn a_recorded_link_over_a_keep_out_is_clipped_g_livelink() {
        // The room with a keep-out hole across the gap.
        let mut hole = Polygon2::rectangle(4.0, -5.0, 6.0, 5.0).exterior;
        hole.reverse();
        let room = vec![Polygon2::with_holes(
            Polygon2::rectangle(-50.0, -50.0, 50.0, 50.0).exterior,
            vec![hole],
        )];
        let out = clip_with_links(cut_link_cut(1.0), &[the_traverse()], Some(&room));
        assert!(has_retract(&out), "{:?}", out.moves);
    }

    #[test]
    fn a_recorded_link_from_a_clipped_cut_is_clipped_g_livelink() {
        let room = open_room();
        // The first cut ends at x = 3, outside island A, so the walk does
        // not stand at the start of the link.
        let record = [P3::new(3.0, 0.0, 2.0), P3::new(9.0, 0.0, 2.0)];
        let out = clip_with_links(cut_link_cut(3.0), &[record], Some(&room));
        assert!(
            out.moves
                .iter()
                .any(|m| m.intent == MoveIntent::EntryPlunge && (m.target.x - 8.0).abs() < 1e-9),
            "the link re-enters at the island edge: {:?}",
            out.moves
        );
    }

    // --- GEN_ROUTE_STAGE_DESIGN step 2: the clip edge grid ---

    /// **Verbatim copy of `maximal_inside_intervals` at HEAD 91524aac9**
    /// (the scan over every edge). Do not tidy it: it is the reference of
    /// `clip_edges_match_linear_scan_bitwise`.
    fn scan_intervals(start: P3, end: P3, boundaries: &[Polygon2]) -> Vec<(f64, f64)> {
        let a = P2::new(start.x, start.y);
        let b = P2::new(end.x, end.y);
        let mut parameters = vec![0.0, 1.0];

        for boundary in boundaries {
            for ring in std::iter::once(&boundary.exterior).chain(boundary.holes.iter()) {
                for (edge_start, edge_end) in ring
                    .iter()
                    .zip(ring.iter().cycle().skip(1))
                    .take(ring.len())
                {
                    let Some(t) = segment_intersection_parameter(&a, &b, edge_start, edge_end)
                    else {
                        continue;
                    };
                    if t.is_finite() {
                        parameters.push(t.clamp(0.0, 1.0));
                    }
                }
            }
        }

        parameters.sort_by(f64::total_cmp);
        parameters.dedup_by(|a, b| (*a - *b).abs() <= CLIP_PARAMETER_EPSILON);
        // Keep the exact sentinels even when an intersection deduplicates with
        // one of them, so t=0/t=1 continuity matches the emitted endpoint.
        if let Some(first) = parameters.first_mut() {
            *first = 0.0;
        }
        if let Some(last) = parameters.last_mut() {
            *last = 1.0;
        }

        let mut intervals: Vec<(f64, f64)> = Vec::new();
        for window in parameters.windows(2) {
            let [interval_start, interval_end] = window else {
                continue;
            };
            if interval_end - interval_start <= CLIP_PARAMETER_EPSILON {
                continue;
            }
            let midpoint = (interval_start + interval_end) * 0.5;
            let midpoint_xy = P2::new(a.x + midpoint * (b.x - a.x), a.y + midpoint * (b.y - a.y));
            if !boundaries
                .iter()
                .any(|boundary| boundary.contains_point_eps(&midpoint_xy, CLIP_ON_EDGE_MM))
            {
                continue;
            }

            if let Some((_, previous_end)) = intervals.last_mut()
                && *interval_start <= *previous_end + CLIP_PARAMETER_EPSILON
            {
                *previous_end = *interval_end;
            } else {
                intervals.push((*interval_start, *interval_end));
            }
        }
        intervals
    }

    /// Tiny deterministic PRNG: no dev-dependency, reproducible failures.
    struct Lcg(u64);
    impl Lcg {
        fn next_u64(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let x = self.0;
            (x >> 33) ^ x
        }
        fn unit(&mut self) -> f64 {
            (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
        }
        fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + self.unit() * (hi - lo)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next_u64() % n as u64) as usize
        }
    }

    /// A star-shaped ring of `n` vertices around `(cx, cy)`. With
    /// `collinear`, each edge gets its midpoint as an extra vertex.
    fn star(rng: &mut Lcg, cx: f64, cy: f64, r: f64, n: usize, collinear: bool) -> Vec<P2> {
        let mut ring = Vec::new();
        for i in 0..n {
            let ang = std::f64::consts::TAU * i as f64 / n as f64;
            let rr = r * rng.range(0.5, 1.0);
            ring.push(P2::new(cx + rr * ang.cos(), cy + rr * ang.sin()));
        }
        if collinear && n >= 2 {
            let mut out = Vec::new();
            for i in 0..n {
                let a = ring[i];
                let b = ring[(i + 1) % n];
                out.push(a);
                out.push(P2::new(0.5 * (a.x + b.x), 0.5 * (a.y + b.y)));
            }
            ring = out;
        }
        ring
    }

    /// The edges of every ring of `set`, with the closing edge.
    fn ring_edges(set: &[Polygon2]) -> Vec<(P2, P2)> {
        let mut out = Vec::new();
        for p in set {
            for ring in std::iter::once(&p.exterior).chain(p.holes.iter()) {
                for i in 0..ring.len() {
                    out.push((ring[i], ring[(i + 1) % ring.len()]));
                }
            }
        }
        out
    }

    /// GEN_ROUTE_STAGE_DESIGN step 2, sentry S2. The grid query of
    /// `maximal_inside_intervals` gives the intervals of the full edge scan,
    /// bit for bit, on random polygon sets with holes, a hole that pokes
    /// outside its exterior, collinear and degenerate rings, moves on an
    /// edge and on a vertex, moves `1e-10` mm off an edge and parallel to
    /// it, and zero-length moves.
    #[test]
    fn clip_edges_match_linear_scan_bitwise() {
        let mut rng = Lcg(0xC11E_D9E5);
        let mut sets: Vec<Vec<Polygon2>> = Vec::new();
        for _ in 0..60 {
            let mut set = Vec::new();
            for _ in 0..1 + rng.below(3) {
                let cx = rng.range(-40.0, 40.0);
                let cy = rng.range(-40.0, 40.0);
                let r = rng.range(2.0, 30.0);
                let n = 3 + rng.below(60);
                let collinear = rng.below(3) == 0;
                let ext = star(&mut rng, cx, cy, r, n, collinear);
                let mut holes = Vec::new();
                if rng.below(2) == 0 {
                    let hn = 3 + rng.below(12);
                    holes.push(star(&mut rng, cx, cy, 0.3 * r, hn, collinear));
                }
                match rng.below(6) {
                    0 => holes.push(vec![P2::new(cx, cy)]),
                    1 => holes.push(vec![P2::new(cx, cy), P2::new(cx + 0.1 * r, cy)]),
                    2 => holes.push(Vec::new()),
                    _ => {}
                }
                set.push(Polygon2::with_holes(ext, holes));
            }
            sets.push(set);
        }
        // A tall hole that pokes far out of the right side of its exterior
        // (see `bbox_reject_agrees_with_the_ray_cast_everywhere`, polygon.rs).
        sets.push(vec![Polygon2::with_holes(
            vec![
                P2::new(0.0, 0.0),
                P2::new(10.0, 0.0),
                P2::new(10.0, 10.0),
                P2::new(0.0, 10.0),
            ],
            vec![vec![
                P2::new(6.0, -30.0),
                P2::new(6.0, 40.0),
                P2::new(60.0, 40.0),
                P2::new(60.0, -30.0),
            ]],
        )]);
        // Collinear: all vertices on one line (a zero-height grid).
        sets.push(vec![Polygon2::new(vec![
            P2::new(0.0, 5.0),
            P2::new(4.0, 5.0),
            P2::new(9.0, 5.0),
        ])]);

        let mut moves_checked = 0usize;
        let mut nonempty = 0usize;
        for (k, set) in sets.iter().enumerate() {
            let edges = ClipEdges::new(set);
            let mut moves: Vec<(P2, P2)> = Vec::new();
            for _ in 0..200 {
                let a = P2::new(rng.range(-80.0, 80.0), rng.range(-80.0, 80.0));
                let len = [0.5, 5.0, 60.0][rng.below(3)];
                let ang = rng.range(0.0, std::f64::consts::TAU);
                moves.push((a, P2::new(a.x + len * ang.cos(), a.y + len * ang.sin())));
            }
            for (ea, eb) in ring_edges(set) {
                let d = eb - ea;
                let n = d.norm();
                let (nx, ny) = if n > 0.0 {
                    (-d.y / n, d.x / n)
                } else {
                    (0.0, 1.0)
                };
                let mid = P2::new(0.5 * (ea.x + eb.x), 0.5 * (ea.y + eb.y));
                // On the edge, from vertex to vertex and along it.
                moves.push((ea, eb));
                moves.push((ea, mid));
                moves.push((mid, P2::new(mid.x + 3.0 * nx, mid.y + 3.0 * ny)));
                // Parallel to the edge, 1e-10 mm off it, on both sides.
                for s in [1e-10, -1e-10] {
                    moves.push((
                        P2::new(ea.x + s * nx, ea.y + s * ny),
                        P2::new(eb.x + s * nx, eb.y + s * ny),
                    ));
                }
                // Through a vertex, across the edge, and zero-length moves.
                moves.push((
                    P2::new(ea.x - 2.0 * nx, ea.y - 2.0 * ny),
                    P2::new(ea.x + 2.0 * nx, ea.y + 2.0 * ny),
                ));
                moves.push((ea, ea));
                moves.push((mid, mid));
            }
            for (a2, b2) in moves {
                let a = P3::new(a2.x, a2.y, 1.0);
                let b = P3::new(b2.x, b2.y, -1.0);
                let want = scan_intervals(a, b, set);
                let got = maximal_inside_intervals(a, b, &edges);
                assert_eq!(
                    got.len(),
                    want.len(),
                    "set {k}, move {a2:?} -> {b2:?}: {got:?} vs {want:?}"
                );
                for (g, w) in got.iter().zip(&want) {
                    assert_eq!(
                        (g.0.to_bits(), g.1.to_bits()),
                        (w.0.to_bits(), w.1.to_bits()),
                        "set {k}, move {a2:?} -> {b2:?}: {got:?} vs {want:?}"
                    );
                }
                moves_checked += 1;
                nonempty += usize::from(!want.is_empty());
            }
        }
        assert!(moves_checked > 20_000, "{moves_checked} moves");
        assert!(nonempty > 1_000, "{nonempty} moves with an inside interval");

        // A hit that the parameter tolerance accepts outside the edge bbox.
        // A horizontal move passes 2e-9 mm under the end of a vertical hole
        // edge, and a grid line lies between the two. Only the query pad
        // and the stamp halo find that edge. Its parameter (0.5) dedups the
        // real crossing 5e-10 later, so a miss moves the interval end.
        let near_touch = |line_y: f64| {
            let bottom = line_y + 1e-9;
            let x1 = 5.0 + 5e-9;
            vec![Polygon2::with_holes(
                vec![
                    P2::new(-10.0, -10.0),
                    P2::new(20.0, -10.0),
                    P2::new(20.0, 10.0),
                    P2::new(-10.0, 10.0),
                ],
                vec![
                    vec![
                        P2::new(5.0, bottom),
                        P2::new(5.0, bottom + 3.0),
                        P2::new(4.0, bottom + 3.0),
                    ],
                    vec![
                        P2::new(x1, line_y - 1.0),
                        P2::new(6.0, line_y - 1.0),
                        P2::new(6.0, line_y + 1.0),
                        P2::new(x1, line_y + 1.0),
                    ],
                ],
            )]
        };
        let probe = ClipEdges::owned(near_touch(0.0));
        let (min_y, cell_y, ny) = (probe.grid.min_y, probe.grid.cell_y, probe.grid.ny);
        let line_y = min_y + ((0.0 - min_y) / cell_y).round() * cell_y;
        let set = near_touch(line_y);
        let edges = ClipEdges::new(&set);
        assert_eq!(
            (
                edges.grid.min_y.to_bits(),
                edges.grid.cell_y.to_bits(),
                edges.grid.ny
            ),
            (min_y.to_bits(), cell_y.to_bits(), ny),
            "the holes move no grid line"
        );
        let ix = |y: f64| super::super::edge_grid::EdgeGrid::ix_of(min_y, cell_y, ny, y);
        assert_eq!(
            ix(line_y - 1e-9) + 1,
            ix(line_y + 1e-9),
            "a grid line lies between the move and the edge end"
        );
        let a = P3::new(0.0, line_y - 1e-9, 1.0);
        let b = P3::new(10.0, line_y - 1e-9, -1.0);
        let want = scan_intervals(a, b, &set);
        let got = maximal_inside_intervals(a, b, &edges);
        assert_eq!(
            want.first().map(|w| w.1.to_bits()),
            Some(0.5_f64.to_bits()),
            "the near-touch sets the end of the first interval: {want:?}"
        );
        let bits = |v: &[(f64, f64)]| -> Vec<(u64, u64)> {
            v.iter().map(|w| (w.0.to_bits(), w.1.to_bits())).collect()
        };
        assert_eq!(bits(&got), bits(&want), "near-touch: {got:?} vs {want:?}");
    }
}
