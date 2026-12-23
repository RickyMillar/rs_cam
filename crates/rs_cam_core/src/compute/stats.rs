use super::execute::GenerationFindings;
use super::toolpath_stats::{RetractTripCount, ToolpathStats};
use crate::machine::kinematics::move_length;
use crate::toolpath::{MoveType, Toolpath};
use crate::trace::toolpath_spans::Span;

/// Compute basic toolpath statistics (move count, cutting distance, rapid
/// distance, retract trip count). Convenience wrapper over
/// [`compute_stats_with_spans`] for callers with no
/// [`crate::trace::toolpath_spans::AnnotatedToolpath`] in scope — the retract-trip
/// in/out split will be `None` (spans-free callers cannot classify a trip
/// against a routing node).
pub fn compute_stats(tp: &Toolpath) -> ToolpathStats {
    compute_stats_with_spans(tp, None)
}

/// Same as [`compute_stats`], but when `spans` is `Some`, also classifies
/// every retract round trip as inside a planner routing node or between two
/// nodes (see [`compute_retract_trips`]).
///
/// Pass `None` — not an empty slice — when spans are absent or untrusted.
/// A caller holding an [`crate::trace::toolpath_spans::AnnotatedToolpath`] must
/// resolve `spans_valid == false` to `None` itself before calling this:
/// [`RetractTripCount`]'s X-19 contract is that an untrustworthy split
/// reports as unmeasured, never as a confident zero.
#[expect(
    clippy::indexing_slicing,
    reason = "loop from 1..len, indexing [i] and [i-1] always in bounds"
)]
pub fn compute_stats_with_spans(tp: &Toolpath, spans: Option<&[Span]>) -> ToolpathStats {
    let mut cutting = 0.0;
    let mut rapid = 0.0;
    for i in 1..tp.moves.len() {
        let from = tp.moves[i - 1].target;
        let to = tp.moves[i].target;
        // The path the tool travels: an arc at its arc length (G-ARCFEED).
        let distance = move_length(&from, &to, tp.moves[i].move_type);
        match tp.moves[i].move_type {
            MoveType::Rapid => rapid += distance,
            MoveType::Linear { .. } | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                cutting += distance;
            }
        }
    }
    ToolpathStats {
        move_count: tp.moves.len(),
        cutting_distance: cutting,
        rapid_distance: rapid,
        // NOT MEASURED, not zero: this helper only sees moves, and a
        // cascade residual is not derivable from them. The generation path
        // overwrites it from `GenerationFindings`; every other caller must
        // keep reading `None` so no ratio is built on a fabricated zero
        // (`MEASUREMENT_DOMAINS.md` X-19).
        truncated_core_mm2: None,
        // M4 §5b: same rule, same reason — the split rides on the same
        // generation-time `GenerationFindings`, not on the move list.
        untouched_material_mm2: None,
        reached_uncut_estimate_mm2: None,
        // Same rule (Wave D1): a band drop and a centreline float are
        // generation-time findings. This helper only sees moves, so it can
        // only honestly say "not measured".
        dropped_band: None,
        tip_float: None,
        derived_stepovers: Vec::new(),
        clipped_band: None,
        // PR-8b: same rule again — no ramp descent is visible from a move
        // list, so this helper can only honestly say "not measured".
        ramp_reach_clamp: None,
        // A/M6: same rule — no claims pipeline is visible from a move list.
        claims_reference: None,
        // A4: same rule — a move list carries no reference stock to be
        // measured against, so this helper cannot answer the question.
        zero_removal: None,
        // W6.5: same rule — the stock the curve was measured against is
        // not in the move list.
        buried_curve: None,
        // P1: same rule — which drawing items the op left out is a
        // prologue decision, not in the move list.
        selection_note: None,
        // P5: same rule — a tab placement note is a generation decision.
        tab_placement: None,
        // G-HEADERWARN: same rule — the cut that the obstacle step removed
        // is not in the moves it left.
        obstacle_removed_cut: None,
        // Checkpoint C: same rule again — whether an offset failed is a
        // generation-time event and leaves no trace on the moves. `None`
        // here means "this helper never watched an offset", never "no
        // offset failed".
        offset_library_failures: None,
        // Same rule: a dropped boundary containment is a decision taken
        // after generation, invisible in the move list it produced.
        boundary_clip_dropped: None,
        // R3 / R4: same rule — the ladder builder is a generation-time step
        // and the move list cannot say which levels it dropped.
        waterline_ladder: None,
        // F4: read off the operation's CONFIG at generation time. A move list
        // carries no dials, so this helper can only honestly say "not told" —
        // and the whole point of the finding is that the dial left no trace
        // in the moves.
        inert_claims_dial: None,
        // F3: same rule — a rest-region extraction is a generation-time
        // event and leaves no trace on the moves. `None` here means "this
        // helper watched no extraction", never "nothing was truncated".
        region_cap: None,
        // Phase O: same rule again. The relinker's DECLINE reasons are the
        // point of the channel, and a finished move list cannot say why a
        // junction it retracted was not linked.
        relink: None,
        // G-LINKVISIBLE: same rule, same reason, for the pencil's own
        // linker.
        pencil_link: None,
        // C2: same rule again. Whether a shallow region was decomposed into
        // monotone cells is a generation-time decision; a finished move list
        // cannot say whether the cells it came from ever existed.
        monotone_cells: None,
        // G-RESTLEVELS: same rule. A skipped level leaves no move, so a
        // finished move list cannot say that the level existed.
        rest_levels: None,
        // P37: same rule. A region the planner did not plan leaves no move.
        rough_left_stock: None,
        // G-MAXDEPTH: a session-stage decision, not in the move list.
        max_depth_steps: None,
        // UX-7b: same rule. The guard needs the model mesh, which a move
        // list does not carry.
        model_gouge: None,
        // K6: same rule. The entry plunge and the buried face are judged
        // at generation, against the stock.
        non_centre_cutting_plunge: None,
        buried_face: None,
        // K5: same rule. The feasibility stage reads the tool facts and the
        // stock box, which a move list does not carry.
        feasibility: None,
        // A/M7 gate 1: this helper DOES see the move list, so the trip
        // TOTAL is always measured; the in/out split additionally needs
        // `spans` (see `compute_retract_trips`).
        retract_trips: Some(compute_retract_trips(tp, spans)),
        // S-4: provenance, and this helper is not given the provenance —
        // it is handed a finished move list and never sees the stock that
        // produced it. `None` here means "this helper was not told", which
        // is the same statement `ToolpathStats::stock_snapshot` documents.
        stock_snapshot: None,
        // G-RESTRES: the same rule as `stock_snapshot`.
        source_stock: None,
        // The fresh twin: caller-owned, the same rule as `stock_snapshot`.
        planned_cycle_time_s: None,
    }
}

/// **The** join from a generation's [`GenerationFindings`] onto the
/// move-derived statistics of the toolpath it produced (H2.1 / R7).
///
/// Every production caller that has both halves in hand goes through here.
/// Today that is one — `ProjectSession::generate_toolpath`. Before this
/// existed there were TWO, the session and the GUI compute worker, each
/// carrying its own field-by-field copy of the same mapping, and the GUI one
/// was patched **five separate times** for
/// a channel that reached the session path and not the operator's screen —
/// the worst instance dropping every annotated side-channel at once. A
/// finding that lands on one path and not the other is invisible in exactly
/// the product the operator uses, which is the whole reason
/// [`GenerationFindings`] exists.
///
/// ## Why this is a destructure and not a series of assignments
///
/// Three compile-time guards, all of them hard errors rather than lints:
///
/// 1. The [`GenerationFindings`] pattern has no `..`, so a new finding is
///    `E0027: pattern does not mention field` here until someone decides
///    where it goes. That is the acceptance gate of H2.1, and it is the
///    same mechanism the CLI's `ToolpathDiagnostic::from_core` has used to
///    hold its wire honest.
/// 2. The [`ToolpathStats`] pattern over the move-derived half likewise has
///    no `..`, and names each field as move-derived (bound) or
///    generation-owned (`_`, because the findings replace it). A new stats
///    field must be classified as one or the other.
/// 3. The returned literal has no `..Default::default()`, so a new stats
///    field is `E0063: missing field` as well.
///
/// A `stats.field = findings.field;` sequence — what both call sites used
/// to do — has none of these properties: forgetting one line compiles
/// silently and ships a `None` that reads as "not measured".
///
/// `spans` follows [`compute_stats_with_spans`]' contract: pass `None`, not
/// an empty slice, when spans are absent or `spans_valid == false`.
///
/// ## Why `stock_snapshot` is a PARAMETER and not a finding
///
/// S-4 (G-BYTE). The snapshot's identity is known only to the *caller* — the
/// session looks it up in `prior_stocks` before handing it to the generator
/// — so it cannot arrive through [`GenerationFindings`], which is written
/// from inside `execute`. Threading it as a parameter keeps the property
/// this function exists for: **adding it broke every production call site at
/// compile time**, exactly as guards 1–3 would have. The
/// alternative — a `stats.stock_snapshot = …;` line after the join — is
/// precisely the pattern documented above as unsafe, and one forgotten line
/// would ship a `None` that reads as "no snapshot was consumed" on a path
/// that consumed one.
///
/// Pass `Some(StockSnapshotStamp::of(stock))` when this generation was
/// handed a machined-stock snapshot, `None` when it was not.
/// `source_stock` follows the same rule, for the same reason: it is the
/// record of how that snapshot was made (G-RESTRES). `planned_cycle_time_s`
/// too: only the caller holds the machine envelope.
#[must_use]
pub fn stats_with_findings(
    tp: &Toolpath,
    spans: Option<&[Span]>,
    findings: GenerationFindings,
    stock_snapshot: Option<crate::compute::toolpath_stats::StockSnapshotStamp>,
    source_stock: Option<crate::compute::source_stock::SourceStock>,
    planned_cycle_time_s: Option<f64>,
) -> ToolpathStats {
    // Guard 2: the move-derived half. Bound fields are measured from the
    // move list; `_` fields are generation-owned, and the helper's honest
    // "not measured" for them is about to be replaced by the findings.
    let ToolpathStats {
        move_count,
        cutting_distance,
        rapid_distance,
        retract_trips,
        truncated_core_mm2: _,
        untouched_material_mm2: _,
        reached_uncut_estimate_mm2: _,
        dropped_band: _,
        tip_float: _,
        derived_stepovers: _,
        clipped_band: _,
        ramp_reach_clamp: _,
        claims_reference: _,
        zero_removal: _,
        buried_curve: _,
        selection_note: _,
        tab_placement: _,
        obstacle_removed_cut: _,
        offset_library_failures: _,
        boundary_clip_dropped: _,
        waterline_ladder: _,
        inert_claims_dial: _,
        region_cap: _,
        relink: _,
        pencil_link: _,
        monotone_cells: _,
        rest_levels: _,
        rough_left_stock: _,
        max_depth_steps: _,
        model_gouge: _,
        non_centre_cutting_plunge: _,
        buried_face: _,
        feasibility: _,
        // S-4: caller-owned, like the findings — the helper's honest `None`
        // is about to be replaced by the parameter.
        stock_snapshot: _,
        source_stock: _,
        planned_cycle_time_s: _,
    } = compute_stats_with_spans(tp, spans);

    // Guard 1: the generation-owned half. No `..` — a new finding stops
    // this build.
    let GenerationFindings {
        truncated_core_mm2,
        untouched_material_mm2,
        reached_uncut_estimate_mm2,
        dropped_band,
        clipped_band,
        tip_float,
        derived_stepovers,
        ramp_reach_clamp,
        claims_reference,
        zero_removal,
        buried_curve,
        selection_note,
        tab_placement,
        obstacle_removed_cut,
        offset_library_failures,
        boundary_clip_dropped,
        waterline_ladder,
        inert_claims_dial,
        region_cap,
        relink,
        pencil_link,
        monotone_cells,
        rest_levels,
        rough_left_stock,
        max_depth_steps,
        model_gouge,
        non_centre_cutting_plunge,
        buried_face,
        feasibility,
    } = findings;

    // Guard 3: no `..Default::default()`.
    ToolpathStats {
        move_count,
        cutting_distance,
        rapid_distance,
        retract_trips,
        truncated_core_mm2,
        untouched_material_mm2,
        reached_uncut_estimate_mm2,
        // Boxed on the stats side only — see the field docs on
        // `ToolpathStats` for why the carrier that is cloned per toolpath
        // pays a pointer and the short-lived findings do not.
        dropped_band: dropped_band.map(Box::new),
        tip_float,
        derived_stepovers,
        clipped_band: clipped_band.map(Box::new),
        ramp_reach_clamp: ramp_reach_clamp.map(Box::new),
        claims_reference,
        zero_removal,
        buried_curve,
        selection_note,
        tab_placement,
        obstacle_removed_cut,
        offset_library_failures,
        boundary_clip_dropped,
        waterline_ladder,
        inert_claims_dial,
        region_cap,
        relink,
        pencil_link,
        monotone_cells,
        rest_levels,
        rough_left_stock,
        max_depth_steps,
        model_gouge,
        non_centre_cutting_plunge,
        buried_face,
        feasibility,
        stock_snapshot,
        source_stock,
        planned_cycle_time_s,
    }
}

/// Count retract round trips and, when `spans` is `Some`, classify each one
/// as inside a planner territory
/// [`crate::trace::toolpath_spans::RegionSpanRole::Node`] or between two nodes
/// (A/M7 gate 1).
///
/// A "trip" is one maximal contiguous run of [`MoveType::Rapid`] moves —
/// reproduced bit-for-bit from `tests/v3_cascade_ab.rs`'s
/// `rapid_round_trips` helper (the harness this channel exists to agree
/// with) so the production channel and that harness can never disagree
/// about what counts as one trip. Classification looks only at the move
/// index each run STARTS at, exactly as the harness does.
///
/// `spans == None` means "the split cannot be trusted" — no spans were
/// supplied, or the caller already resolved
/// `AnnotatedToolpath::spans_valid == false` to `None`. `total` is still
/// returned; `in_node` / `between_nodes` and their mm siblings are `None`.
#[must_use]
pub fn compute_retract_trips(tp: &Toolpath, spans: Option<&[Span]>) -> RetractTripCount {
    let moves = &tp.moves;
    let node_ranges: Option<Vec<(usize, usize)>> = spans.map(|spans| {
        spans
            .iter()
            .filter(|s| s.is_region_node())
            .map(|s| (s.start_move, s.end_move))
            .collect()
    });
    let split_available = node_ranges.is_some();
    let inside = |move_idx: usize| -> bool {
        node_ranges
            .as_ref()
            .is_some_and(|nodes| nodes.iter().any(|&(a, b)| move_idx >= a && move_idx < b))
    };

    let mut total = 0usize;
    let (mut in_n, mut in_mm, mut out_n, mut out_mm) = (0usize, 0.0f64, 0usize, 0.0f64);
    let mut run_start: Option<usize> = None;
    for i in 0..moves.len() {
        let Some(mv) = moves.get(i) else {
            continue;
        };
        let is_rapid = matches!(mv.move_type, MoveType::Rapid);
        if is_rapid && run_start.is_none() {
            run_start = Some(i);
        }
        let ends = is_rapid
            && moves
                .get(i + 1)
                .is_none_or(|next| !matches!(next.move_type, MoveType::Rapid));
        if !ends {
            continue;
        }
        let Some(start) = run_start.take() else {
            continue;
        };
        total += 1;

        if split_available {
            let mut mm = 0.0;
            for j in start.max(1)..=i {
                let (Some(a), Some(b)) = (moves.get(j - 1), moves.get(j)) else {
                    continue;
                };
                let (a, b) = (a.target, b.target);
                mm += ((b.x - a.x).powi(2) + (b.y - a.y).powi(2) + (b.z - a.z).powi(2)).sqrt();
            }
            if inside(start) {
                in_n += 1;
                in_mm += mm;
            } else {
                out_n += 1;
                out_mm += mm;
            }
        }
    }

    RetractTripCount {
        total,
        in_node: split_available.then_some(in_n),
        between_nodes: split_available.then_some(out_n),
        in_node_rapid_mm: split_available.then_some(in_mm),
        between_nodes_rapid_mm: split_available.then_some(out_mm),
    }
}
