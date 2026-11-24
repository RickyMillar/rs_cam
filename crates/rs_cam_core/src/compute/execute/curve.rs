//! W6.5: the runner of the Curve shape. A curve op projects 2D curves onto
//! a surface and cuts along them (Project Curve).
//!
//! The op writes:
//!
//! - [`CurveOp::plan`]: one curve, projected through the height query, in
//!   the frame of the setup;
//! - [`CurveOp::link`]: its own link body (the op chooses the relink
//!   policy). The default links nothing. The body returns the link
//!   totals when its stage ran.
//!
//! [`run_curve`] owns, for every curve op:
//!
//! - the Z frame ([`CurveFrame`], from `ExecutionContext::z_flipped`);
//! - the height query (W6.3 `HeightQuery::Mesh`: the mesh and the cutter
//!   of the context);
//! - the cancel, the per-curve loop and the concatenation; P35 F: the
//!   record of the notes and the offset failures of each curve
//!   ([`PlannedCurve`]);
//! - the link inputs, resolved once ([`CurveLink`]): the territory
//!   regions (W6.2), the ONE link ceiling of the op's row
//!   (`op_link_ceiling`, G-LINKCEIL) and the link kinematics;
//! - the engagement guard ([`BuriedCurveFinding`]), on the planned moves
//!   before the link;
//! - the record of the link totals, only when the link stage ran
//!   (G-LINKVISIBLE, D2);
//! - the cut-run spans and the depth-run annotation;
//! - P35 G: the flute-length lift of the full-depth path
//!   ([`keep_within_flute`]), for an op that states a [`FluteLimit`];
//! - P35: the top of the pass ladder ([`ladder_top`]): the op top Z, or
//!   the contact top of each sample on the remaining stock for an op whose
//!   rest rule is `RestUse::LadderTop`.

use crate::compute::catalog::OperationType;
use crate::compute::toolpath_stats::BuriedCurveFinding;
use crate::finish::surface_link::LinkCeiling;
use crate::finish::unified_finish::RelinkTotals;
use crate::geometry::region_set::RegionSet;
use crate::interrupt::CancelCheck;
use crate::machine::kinematics::LinkKinematics;
use crate::ops::project_curve::LadderTop;
use crate::polygon::Polygon2;
use crate::toolpath::Toolpath;

use super::height_field::HeightQuery;
use super::shared::{
    generated_with_cut_run_spans, generated_with_spans, op_link_ceiling, with_depth_run_annotation,
};
use super::{ExecutionContext, GeneratedToolpath, OperationError, Prepared};

/// The Z frame of a curve op.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CurveFrame {
    /// True when the setup transform already inverted Z (a Bottom setup).
    /// Then the op must not apply its own Z flip.
    pub z_flipped: bool,
}

/// The link inputs of a curve op. The runner resolves each one once.
pub(crate) struct CurveLink<'a> {
    /// The territory regions (W6.2). A link may not leave them.
    pub regions: Option<&'a RegionSet<'a>>,
    /// The ONE link ceiling of the op's row (G-LINKCEIL).
    pub ceiling: Option<LinkCeiling<'a>>,
    /// The machine envelope of the link cost.
    pub kinematics: Option<&'a LinkKinematics>,
}

/// What [`CurveOp::plan`] gives for one curve.
pub(crate) struct PlannedCurve {
    /// The curve at the full depth.
    pub toolpath: Toolpath,
    /// P35 F: the notes of the curve (`TabNote::OffsetSplit`).
    pub notes: Vec<crate::compute::toolpath_stats::TabNote>,
    /// P35 F: the offset failures of the curve; `None` when the op made
    /// no offset call through a `_reported` name.
    pub offset_failures: Option<usize>,
}

/// P35 G: what [`keep_within_flute`] reads from the op.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FluteLimit {
    /// The largest XY distance between two fed samples of the op (mm).
    pub sample_spacing_mm: f64,
}

/// One curve op. See the module doc for what the runner owns.
pub(crate) trait CurveOp {
    /// The label prefix of the cut-run spans.
    const SPAN_LABEL: &'static str;

    /// The commanded cut depth (mm) below the surface. The engagement
    /// guard compares the measured engagement with it.
    fn commanded_depth_mm(&self) -> f64;

    /// Project and cut one curve. P35 F: the op also gives the notes of
    /// the curve (a lateral offset that is not one piece) and its offset
    /// failure count; the runner records them.
    fn plan(
        &self,
        curve: &Polygon2,
        query: HeightQuery<'_>,
        frame: CurveFrame,
        cancel: &dyn CancelCheck,
    ) -> Result<PlannedCurve, OperationError>;

    /// Join the planned curves. The totals are `Some` only when the link
    /// stage ran; the runner records them (G-LINKVISIBLE). The default
    /// links nothing.
    fn link(
        &self,
        planned: Toolpath,
        _query: HeightQuery<'_>,
        _frame: CurveFrame,
        _link: &CurveLink<'_>,
    ) -> (Toolpath, Option<RelinkTotals>) {
        (planned, None)
    }

    /// P35 G: `Some` when the op keeps each sample within the flute
    /// length of its tool ([`keep_within_flute`]). The default is `None`.
    fn flute_limit(&self) -> Option<FluteLimit> {
        None
    }

    /// P33: the passes of the op over the planned curves, the first pass
    /// first. `planned` is every curve at the full depth, and `top` is the
    /// top of the pass ladder: the op top Z, or (P35) the contact top of
    /// each sample on the remaining stock ([`ladder_top`]). The last pass
    /// is the full depth. The default is one pass, `planned` itself.
    fn passes(&self, planned: Toolpath, _top: LadderTop, _frame: CurveFrame) -> Vec<Toolpath> {
        vec![planned]
    }
}

/// THE runner of a curve op. See the module doc for what it owns.
pub(crate) fn run_curve<O: CurveOp>(
    op: &O,
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
) -> Result<GeneratedToolpath, OperationError> {
    let op_type: OperationType = prepared.op_type();
    let curves = prepared.curves()?.as_slice();
    let query = HeightQuery::Mesh {
        surface: prepared.mesh()?,
        cutter: ctx.tool_def,
    };
    let frame = CurveFrame {
        z_flipped: ctx.z_flipped(),
    };
    let cancel = ctx.cancel_fn();
    let mut planned = Toolpath::new();
    let mut notes = Vec::new();
    for curve in curves {
        let one = op.plan(curve, query, frame, &cancel)?;
        planned.moves.extend(one.toolpath.moves);
        notes.extend(one.notes);
        if let Some(failures) = one.offset_failures {
            ctx.record(&super::findings::OffsetFailures(failures));
        }
    }
    // P35 G: the lift is on the full-depth path, before the guard and the
    // pass ladder, so each pass of the ladder is above the lifted path.
    if let Some(limit) = op.flute_limit() {
        let stock = prepared.territory().unguarded_stock().ok_or_else(|| {
            OperationError::InvalidParam(format!(
                "{}: keep_within_flute_length reads the wood over the tool, so it needs the \
                 remaining stock. Set the stock source of the toolpath to remaining stock, or \
                 turn the switch off.",
                op_type.label()
            ))
        })?;
        notes.extend(keep_within_flute(&mut planned, stock, ctx.tool_def, limit));
    }
    // P35 F: a curve that the lateral offset does not give back as one
    // piece. The per-loop note list is the channel of P35 D.
    if !notes.is_empty() {
        ctx.record(&crate::compute::toolpath_stats::TabPlacementFinding {
            op: op_type.label(),
            notes,
        });
    }
    if let Some(finding) = BuriedCurveFinding::measure(
        &planned,
        op.commanded_depth_mm(),
        prepared.territory().unguarded_stock(),
        ctx.tool_def,
    ) {
        ctx.record(&finding);
    }
    let link = CurveLink {
        regions: prepared.territory().regions(),
        ceiling: op_link_ceiling(op_type, ctx, prepared.territory()),
        kinematics: ctx.link_kinematics.as_ref(),
    };
    // P33: the op's passes, each linked alone, so no link joins two passes
    // and no link stage puts a deep pass before a shallow pass. An op with
    // one pass makes the one `link` call of before.
    let mut linked = Toolpath::new();
    let mut totals: Option<RelinkTotals> = None;
    let mut later_pass_starts: Vec<usize> = Vec::new();
    let top = ladder_top(op_type, ctx, prepared, &planned);
    for (pass_index, pass) in op.passes(planned, top, frame).into_iter().enumerate() {
        if pass_index > 0 {
            later_pass_starts.push(linked.moves.len());
        }
        let (pass_linked, pass_totals) = op.link(pass, query, frame, &link);
        linked.moves.extend(pass_linked.moves);
        totals = match (totals, pass_totals) {
            (Some(mut sum), Some(more)) => {
                sum.absorb(&more);
                Some(sum)
            }
            (sum, more) => sum.or(more),
        };
    }
    ctx.record(&totals);
    let generated = if later_pass_starts.is_empty() {
        generated_with_cut_run_spans(linked, O::SPAN_LABEL)
    } else {
        // The rapid-order dressup may not move a chain to another pass: a
        // barrier before each later pass (`SpanKind::RapidOrderBarrier`).
        let mut spans = crate::compute::spans::spans_from_cutting_runs(&linked, O::SPAN_LABEL);
        spans.extend(later_pass_starts.into_iter().map(|start| {
            crate::trace::toolpath_spans::Span::boundary(
                start,
                crate::trace::toolpath_spans::SpanKind::RapidOrderBarrier,
            )
        }));
        generated_with_spans(linked, spans)
    };
    Ok(with_depth_run_annotation(generated, ctx.semantic_ctx))
}

/// P35 G (operator ruling 2026-11-16, "Shallower V there"): lift each fed
/// sample of `planned` so that the wood over the tip is never more than
/// the flute length less the margin. The note states what was lifted;
/// `None` when no sample moved.
///
/// - The footprint is the flute-top zone of the tool as the simulation
///   probes it (`stock::contact::flute_top_zone`: the envelope radius at
///   the height of the flute length), the reference of
///   `tool.flute_overreach`. The radius takes the sample spacing of the op
///   on top, so the bound of a sample holds for each point of the two fed
///   segments at that sample.
/// - `stock` is the stock BEFORE the op. It is at or above the stock at
///   each move, so the lift is at least what the reference needs.
/// - The margin is the clearance of the air-cut filter
///   (`dressup::AIR_CUT_CLEARANCE_MM`).
/// - No sample goes down, and no XY moves. A rapid is not read.
fn keep_within_flute(
    planned: &mut Toolpath,
    stock: &crate::dexel_stock::TriDexelStock,
    cutter: &dyn crate::tool::MillingCutter,
    limit: FluteLimit,
) -> Option<crate::compute::toolpath_stats::TabNote> {
    let (zone_radius, flute_length_mm) = crate::stock::contact::flute_top_zone(cutter)?;
    let reach = zone_radius + limit.sample_spacing_mm;
    let margin = crate::dressup::AIR_CUT_CLEARANCE_MM;
    let mut lifts: Vec<f64> = Vec::new();
    let mut largest: Option<(f64, [f64; 3])> = None;
    for m in &mut planned.moves {
        if m.move_type == crate::toolpath::MoveType::Rapid {
            continue;
        }
        let Some(top) = stock.max_top_z_in_disc(m.target.x, m.target.y, reach) else {
            continue;
        };
        let bound = top - flute_length_mm + margin;
        let lift = bound - m.target.z;
        if lift <= 0.0 {
            continue;
        }
        m.target.z = bound;
        lifts.push(lift);
        if largest.is_none_or(|(most, _)| lift > most) {
            largest = Some((lift, [m.target.x, m.target.y, bound]));
        }
    }
    let (largest_mm, at) = largest?;
    lifts.sort_by(f64::total_cmp);
    let median_mm = lifts.get(lifts.len() / 2).copied().unwrap_or(largest_mm);
    Some(crate::compute::toolpath_stats::TabNote::LiftedWithinFlute {
        lifted: lifts.len(),
        largest_mm,
        median_mm,
        at,
        flute_length_mm,
    })
}

/// P35: the top of the pass ladder of a curve op.
///
/// A Fresh op, and an op whose rest rule is not `RestUse::LadderTop`: the
/// op top Z (`heights.top_z`), as before. A `LadderTop` op from remaining
/// stock: the contact top of each fed sample ([`contact_tops`]), whatever
/// the heights state, so the first pass is one step below the material
/// that the tool touches and the operator states no top. Where no fed
/// sample is on the stock grid (a frame that does not match), the op top
/// Z.
fn ladder_top(
    op_type: OperationType,
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
    planned: &Toolpath,
) -> LadderTop {
    use crate::compute::catalog::RestUse;
    if op_type.capabilities().rest_use != RestUse::LadderTop {
        return LadderTop::Flat(ctx.heights.top_z);
    }
    prepared
        .territory()
        .unguarded_stock()
        .and_then(|stock| contact_tops(planned, stock, ctx.tool_def))
        .map_or(LadderTop::Flat(ctx.heights.top_z), LadderTop::Contact)
}

/// P35: for each fed move of `planned`, in move order, the highest tip Z
/// at which `cutter` touches `stock` at the target XY: the tool profile
/// over the whole envelope (`TriDexelStock::max_clearance_tip_z_for_profile`,
/// the test of the air-cut filter, which errs high). A `None` element:
/// no material is under the tool there.
///
/// P35 H: one top per sample, not one top for the op. A curve that
/// follows a relief has its tip low in one place and the wood high in
/// another, so one top and the lowest tip give a ladder that spans the
/// relief, not the depth the tool engages (2026-11-24, wanaka "V rivers
/// and lakes": one top at about Z 16 and the lowest tip at Z 2.34 gave 19
/// passes for a 6.4 mm engagement; the air-cut filter then dropped the
/// moves in air and left the rapid hops of each dropped chain). The test
/// is the one of the air-cut filter, so a sample that the ladder keeps is
/// a sample that the filter keeps.
///
/// `None`: no fed sample is on the stock grid.
fn contact_tops(
    planned: &Toolpath,
    stock: &crate::dexel_stock::TriDexelStock,
    cutter: &dyn crate::tool::MillingCutter,
) -> Option<Vec<Option<f64>>> {
    let radius = cutter.envelope_radius_mm();
    let mut on_grid = false;
    let tops: Vec<Option<f64>> = planned
        .moves
        .iter()
        .filter(|m| m.move_type != crate::toolpath::MoveType::Rapid)
        .map(|m| {
            on_grid |= stock.z_grid.world_to_cell(m.target.x, m.target.y).is_some();
            stock.max_clearance_tip_z_for_profile(m.target.x, m.target.y, radius, cutter)
        })
        .collect();
    on_grid.then_some(tops)
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "test code: a panic is how a test reports a failure"
    )]

    use super::*;
    use crate::compute::cutter::build_cutter;
    use crate::compute::tool_config::{ToolConfig, ToolId, ToolType};
    use crate::dexel_stock::TriDexelStock;
    use crate::geo::{BoundingBox3, P3};

    /// A flat block, top at Z 10, cell 0.25 mm.
    fn block() -> TriDexelStock {
        TriDexelStock::from_bounds(
            &BoundingBox3 {
                min: P3::new(0.0, 0.0, 0.0),
                max: P3::new(20.0, 20.0, 10.0),
            },
            0.25,
        )
    }

    /// One straight cut across the block with the tip at `z`.
    fn cut_at(z: f64) -> Toolpath {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 5.0, 15.0));
        tp.feed_to(P3::new(10.0, 5.0, z), 300.0);
        tp.feed_to(P3::new(10.0, 15.0, z), 800.0);
        tp
    }

    /// The threshold of the engagement guard: a cut at the commanded depth
    /// below the stock is silent; a deeper cut is named; no stock, no claim.
    #[test]
    fn the_buried_curve_threshold_is_the_commanded_depth_plus_the_floor() {
        let stock = block();
        let cutter = build_cutter(&ToolConfig::test_default(
            ToolId::from_raw(0),
            ToolType::EndMill,
        ))
        .unwrap();
        let depth = 1.0;
        assert_eq!(
            BuriedCurveFinding::measure(&cut_at(10.0 - depth), depth, Some(&stock), &cutter),
            None,
            "the stock is the surface: the tool cuts the commanded depth"
        );
        let f =
            BuriedCurveFinding::measure(&cut_at(10.0 - depth - 0.5), depth, Some(&stock), &cutter)
                .expect("0.5 mm deeper than commanded is named");
        assert!((f.deepest_engagement_mm - 1.5).abs() < 1e-6, "{f:?}");
        assert!(f.sampled_positions > 0);
        assert_eq!(
            BuriedCurveFinding::measure(&cut_at(8.5), depth, None, &cutter),
            None,
            "no stock: nothing measured, nothing claimed (X-19)"
        );
    }
}
