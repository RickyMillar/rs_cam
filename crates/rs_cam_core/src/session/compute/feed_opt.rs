//! G-FEEDCLIP: the feed optimisation, a feed stage of the generation.
//!
//! A feed is written after the last stage that moves, adds or removes a move.
//! The optimisation reads the wood that each move meets, so it must read the
//! path that the machine runs. Before this stage it was the last dressup, and
//! the clips ran after it: a cut beside a clipped cut kept a lift from wood
//! that the clipped cut never removed.
//!
//! The entry feed rule and the axis rate cap run after this stage and only
//! lower a feed (`JobPhases::run_stages`).

use super::JobPhases;
use crate::compute::execute::{DressupStage, GeneratedToolpath, apply_dressup_traced};
use crate::dressup::feedopt::{FeedOptParams, optimize_feed_rates};
use crate::feeds::geometry::UnliftedFeed;
use crate::trace::semantic_trace::SemanticKey;
use crate::trace::transform_provenance::{ReconcileSet, Transformed};

impl JobPhases<'_, '_> {
    /// THE feed optimisation of an op (`dressup::feedopt`). It rewrites feed
    /// rates only: the moves, their order and the spans pass through.
    ///
    /// `feed_optimization_unavailable_reason` refuses remaining-stock, Rest
    /// and 3D operations. A refusal is a report, not an error: the stage is
    /// skipped and the generation continues. The stock is the block of the
    /// emission frame (N12 item 3).
    pub(super) fn optimize_feeds(
        &self,
        annotated: GeneratedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> GeneratedToolpath {
        let cfg = &self.context.dressups;
        let operation = &self.inputs.operation;
        if !cfg.feed_optimization {
            return annotated;
        }
        if let Some(reason) = crate::compute::catalog::feed_optimization_unavailable_reason(
            operation,
            self.context.stock_source,
        ) {
            tracing::warn!(
                toolpath = %self.context.toolpath_name,
                "Skipping feed optimization: {reason}"
            );
            return annotated;
        }
        // G-FEEDLIFT: the feed of a full cut, from its one owner. `None` is
        // an op with no feed, which the submit step refuses (S11).
        let tool = &self.inputs.tool_def;
        let Some(unlifted_feed) = UnliftedFeed::of_op(
            operation,
            tool.to_geometry_hint(),
            self.inputs.tool.diameter,
            tool.body().max_cut_diameter_mm(),
        ) else {
            return annotated;
        };
        let params = FeedOptParams {
            nominal_feed_rate: self.context.feed_rate,
            unlifted_feed,
            // P20e: THE op ceiling, `min(machine cutting ceiling,
            // feed_max_rate)`, the cap that the post-sim modulator reads.
            max_feed_rate: self.context.op_cutting_ceiling.mm_min(),
            ramp_rate: cfg.feed_ramp_rate,
            entry_feed: crate::feeds::entry_rule::EntryFeedRule::of_op(operation).ok(),
        };
        // The moves below keep their indices, so the ranges stay true.
        let clip_reentries = channels.clip_reentry_moves().to_vec();
        self.observer.set_phase("Optimize feeds");
        let records = self.observer.records_dressup_items();
        apply_dressup_traced(
            annotated,
            records.then_some(self.debug_root),
            records.then_some(self.semantic_root),
            channels,
            DressupStage::FEED_OPTIMIZATION,
            |scope| {
                scope.set_param(SemanticKey::NominalFeedRate, params.nominal_feed_rate);
                scope.set_param(SemanticKey::MaxFeedRate, params.max_feed_rate);
                scope.set_param(SemanticKey::RampRate, params.ramp_rate);
            },
            |at| {
                Transformed::index_preserving(optimize_feed_rates(
                    at,
                    tool,
                    &self.inputs.emission_stock_bbox,
                    &params,
                    &clip_reentries,
                ))
            },
        )
    }
}
