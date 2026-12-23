//! G-MAXDEPTH (B2b): the max depth stage of a finishing op.
//!
//! A finishing op cuts to the final surface in one pass. Where the stock
//! before the op is thicker than the max depth of cut `d`
//! (`DressupConfig::max_depth_of_cut`), this stage puts extra cuts before
//! the finish (`finish::depth_steps`, the `before` form). The stage runs in
//! `JobPhases::run_stages` after the boundary clip and the entry split, and
//! before the per-axis feed cap. At this place the finish is final, so:
//!
//! - the toolpath of "option on" ends with the toolpath of "option off",
//!   move for move;
//! - no stage after it reorders, merges or drops a move.
//!
//! The stage does nothing (the toolpath stays as it is) when:
//!
//! - the option is `Off` (no finding);
//! - the row does not take the option (`load.max_depth.not_taken`);
//! - the op reads no stock before it, a `Fresh` op or the fresh twin
//!   (`load.max_depth.no_prior_stock`);
//! - `Auto` finds no vendor depth (`load.max_depth.no_vendor_depth`);
//! - the plan has no run (the stock is nowhere thicker than `d`).
//!
//! A finding warns; generation never refuses for it (ruling Q6).

use std::sync::atomic::AtomicBool;

use super::JobPhases;
use crate::compute::execute::{GeneratedToolpath, GenerationFindings, OperationError};
use crate::compute::toolpath_stats::MaxDepthStepsFinding;
use crate::finish::depth_steps::{DepthStepParams, extra_cuts_toolpath, plan_depth_steps};
use crate::session::SessionError;
use crate::tool::MillingCutter as _;
use crate::trace::semantic_trace::ToolpathSemanticKind;
use crate::trace::toolpath_spans::{AnnotatedToolpath, MoveRemap, SpanKind};
use crate::trace::transform_provenance::{ReconcileSet, Transformed};

impl JobPhases<'_, '_> {
    /// THE max depth stage (G-MAXDEPTH B2b). See the module doc.
    ///
    /// The extra cuts are the runs of `plan_depth_steps` in plan order
    /// (the nearest area, level, then place; see `link_extra_cuts`).
    /// The shared link code joins them (`finish::surface_link`), the entry
    /// split takes each descent (`dressup::optimize_entry_descents_annotated`),
    /// and the obstacle step runs on them when the setup has an obstacle.
    /// The last extra-cut move is a retract. Then the finish follows,
    /// unchanged. The moves go in through the C1 door (`Transformed`): the
    /// finish moves shift by the count of the extra-cut moves, and the
    /// channels follow.
    ///
    /// # Errors
    ///
    /// [`SessionError::Operation`] with `Cancelled` when `cancel` is set.
    pub(super) fn max_depth_steps(
        &self,
        annotated: GeneratedToolpath,
        plunge_feed: Option<crate::feeds::entry_rule::EntryPlungeFeed>,
        findings: &mut GenerationFindings,
        cancel: &AtomicBool,
        channels: &mut ReconcileSet<'_>,
    ) -> Result<GeneratedToolpath, SessionError> {
        let setting = self.context.dressups.max_depth_of_cut;
        if setting.is_off() {
            return Ok(annotated);
        }
        if !self.context.transform_capabilities.takes_max_depth_of_cut() {
            findings.record(&MaxDepthStepsFinding::NotTaken);
            return Ok(annotated);
        }
        let Some(prior) = self.context.prior_stock.as_deref() else {
            findings.record(&MaxDepthStepsFinding::NoPriorStock);
            return Ok(annotated);
        };
        // C1: THE resolution, shared with `ProjectSession::max_depth_of_cut_state`.
        let (depth_mm, source) = match crate::session::max_depth_state::resolve_max_depth(
            setting,
            &self.context.material,
            &self.inputs.tool,
            &self.inputs.operation,
            &self.inputs.tool_def,
        ) {
            Ok(depth) => depth,
            Err(warning) => {
                findings.record(&warning);
                return Ok(annotated);
            }
        };
        self.observer.set_phase("Max depth of cut");

        let tool = &self.inputs.tool_def;
        // Two cutter discs whose centres are nearer than one diameter cut
        // the same material, so runs nearer than that are one area. The
        // stepover of the op adds the gap between its passes, where the op
        // states one (`OperationConfig::stepover`: Drop Cutter, Steep and
        // Shallow, Spiral, Horizontal, and Pencil with offsets). The other
        // finishing ops state none, and they join at one diameter.
        let area_join_mm = tool.diameter() + self.inputs.operation.stepover().unwrap_or(0.0);
        let params = DepthStepParams {
            max_depth_mm: depth_mm,
            area_join_mm,
            safe_z: self.inputs.heights.retract_z,
            feed_rate: self.context.feed_rate,
            plunge_rate: self.context.plunge_rate,
        };
        let plan = plan_depth_steps(
            &annotated.toolpath,
            prior,
            tool,
            &params,
            &crate::interrupt::FlagCancel(cancel),
        )
        .map_err(OperationError::from)?;
        findings.record(&MaxDepthStepsFinding::Planned {
            depth_mm,
            source,
            areas: plan.report.areas,
            runs: plan.report.runs,
            highest_level: plan.report.highest_level,
            fed_length_mm: plan.report.fed_length_mm,
            thickest_mm: plan.report.thickest_mm,
        });
        if plan.runs.is_empty() {
            return Ok(annotated);
        }

        let extra = self.link_extra_cuts(
            AnnotatedToolpath::new(extra_cuts_toolpath(&plan, &params)),
            prior,
            area_join_mm,
            plunge_feed,
            findings,
        );
        Ok(self.put_before_the_finish(extra, annotated, channels))
    }

    /// The links, the entry split and the obstacle step of the extra cuts.
    ///
    /// - Links: `relink_fragments_reading` with the finishing preset
    ///   (`FinishingLinkStage::params`) and `reorder: false`. The plan
    ///   order is the cut order (`depth_steps::cut_order`): area by area,
    ///   each next area the one whose highest level has a run end point
    ///   nearest to the end of the last run; in one area the highest level first; in one level of one
    ///   area the runs go by place (`depth_steps::order_by_place`: the next
    ///   run has an end point nearest to the end of the last run, and a run
    ///   whose end is that point goes reversed, a zigzag). So consecutive
    ///   runs are near, and the link step can join them. Each run comes in
    ///   as one fragment in its cut direction; the link step does not
    ///   reverse a fragment. The relink reorder must stay off:
    ///   its picker reads no area or level, so it can put a lower level
    ///   before a higher level of the same area.
    /// - The cap (task 4): the larger of the op's own link hookup dial
    ///   (`OperationConfig::link_hookup_mm`, the value its finish links
    ///   with) and the area join. A dial of 0 turns the op's own link stage
    ///   off, but it must not undo the area rule: runs nearer than the area
    ///   join are one area, and they link. The area join stays the AREA
    ///   rule of the plan; it is not the cap. In the cap, the ceiling and
    ///   the kinematics test (`slower_than_retract`) decide between a
    ///   lifted link and a retract, as in the finish of the op.
    /// - The stock read: [`extra_cut_link_read`]. With no obstacle a link
    ///   reads the live stock of its chain (`LinkStockRead::LiveChain`), so
    ///   a link over ground that an earlier extra cut cleared rides low and
    ///   lands without a plunge (`landing_at`). The read is the true stock
    ///   at the link, so a link does not cut stock.
    /// - The ceiling comes from THE builder (`link_ceiling_for`). A row
    ///   with `LinkCeilingNeed::NoLink` gets no ceiling, and a link with no
    ///   ceiling rides the mesh through the stock, so that row gets no
    ///   link: each run retracts.
    /// - The log line "max_depth: extra-cut stay-down linking" gives the
    ///   `RelinkReport` counts and the wall time of the link step.
    /// - The entry split reads the stock before the op, as the split of
    ///   the op does: the descent rapids to the clearance over it and
    ///   feeds the rest at the plunge feed.
    fn link_extra_cuts(
        &self,
        extra: AnnotatedToolpath,
        prior: &crate::dexel_stock::TriDexelStock,
        area_join_mm: f64,
        plunge_feed: Option<crate::feeds::entry_rule::EntryPlungeFeed>,
        findings: &mut crate::compute::execute::GenerationFindings,
    ) -> AnnotatedToolpath {
        use crate::finish::surface_link::{
            FinishingLinkStage, LinkGeometry, relink_fragments_reading,
        };
        let tool = &self.inputs.tool_def;
        let mut empty = ReconcileSet::empty();
        let linked = match (self.inputs.mesh.as_deref(), self.inputs.spatial_index()) {
            (Some(mesh), Some(index)) => {
                let obstacles = (!self.inputs.obstacle_view.is_empty())
                    .then_some(self.inputs.obstacle_view.as_ref());
                let link_ceiling = crate::compute::execute::link_ceiling_for(
                    self.inputs.operation.op_type(),
                    Some(prior),
                    tool,
                    self.inputs.emission_stock_bbox.max.z,
                    self.inputs.heights.top_z,
                    obstacles,
                );
                // The territory of the clip: the polygons the boundary clip
                // keeps the tool centre in. A surface-riding link stays in
                // it; a lifted link may leave it (the finishing preset).
                let boundary = (self.inputs.boundary_config.enabled
                    && self.context.territory_xy.session_clip_applies())
                .then(|| self.inputs.boundary_centre())
                .flatten()
                .map(crate::geometry::region_set::RegionSet::new);
                let read =
                    extra_cut_link_read(obstacles.is_some() || !self.inputs.obstacles.is_empty());
                let hookup_mm = if link_ceiling.is_some() {
                    self.inputs
                        .operation
                        .link_hookup_mm()
                        .map_or(area_join_mm, |own| own.max(area_join_mm))
                } else {
                    0.0
                };
                let stage = FinishingLinkStage {
                    hookup_distance: hookup_mm,
                    link_ceiling,
                    boundary: boundary.as_ref(),
                    link_kinematics: self.context.link_kinematics.as_ref(),
                };
                let geometry = LinkGeometry {
                    stock_to_leave: self.inputs.operation.stock_to_leave_dial().unwrap_or(0.0),
                    // The sample spacing of the plan: one stock cell.
                    sampling: prior.z_grid.cell_size,
                    feed_rate: self.context.feed_rate,
                    plunge_rate: self.context.plunge_rate,
                    safe_z: self.inputs.heights.retract_z,
                    link_tolerance: None,
                };
                let mut relink = stage.params(&geometry);
                relink.reorder = false;
                let started = std::time::Instant::now();
                let (transformed, report) =
                    relink_fragments_reading(extra, mesh, index, tool, &relink, None, read);
                tracing::info!(
                    read = ?read,
                    hookup_mm,
                    area_join_mm,
                    fragments = report.fragments,
                    surface_links = report.surface_links,
                    at_depth_links = report.at_depth_links,
                    clearance_hops = report.clearance_hops,
                    retract_links = report.retract_links,
                    too_far = report.too_far,
                    off_surface = report.off_surface,
                    outside_boundary = report.outside_boundary,
                    slower_than_retract = report.slower_than_retract,
                    ceiling_above_safe_z = report.ceiling_above_safe_z,
                    link_ms = started.elapsed().as_secs_f64() * 1000.0,
                    "max_depth: extra-cut stay-down linking"
                );
                transformed.reconcile(&mut empty).into_inner()
            }
            // No mesh: no surface to link over. Each run keeps its retract.
            (None, Some(_) | None) | (Some(_), None) => extra,
        };
        let fresh_stock_top_z = crate::dressup::fresh_stock_top_z(
            self.inputs.emission_stock_bbox.max.z,
            self.inputs.heights.top_z,
        );
        let (split, _count) = crate::dressup::optimize_entry_descents_annotated(
            linked,
            Some(prior),
            fresh_stock_top_z,
            tool.radius(),
            tool,
            None,
        );
        let split = split.reconcile(&mut empty).into_inner();
        if self.inputs.obstacles.is_empty() {
            return split;
        }
        self.keep_out_of_obstacles(
            crate::geometry::boundary::Reentering::none(split),
            plunge_feed,
            findings,
        )
        .reconcile(&mut empty)
        .stay_plunges(crate::geometry::boundary::PlungesStay::ObstacleBackstop)
    }

    /// The extra cuts, then the finish unchanged, through the C1 door.
    ///
    /// Each finish move `i` becomes move `i + k`, where `k` is the count of
    /// the extra-cut moves. The spans of the finish shift by `k`; an
    /// `Operation` span that started at the first finish move starts at
    /// move 0, so it holds the extra cuts too. No other span holds them:
    /// they are in the `Body` cut group under every limit (a
    /// `DressupArtifact` span would make them a relief). The semantic items
    /// shift through the channels. With the dressup items on, one
    /// `Dressup` item names the extra cuts.
    fn put_before_the_finish(
        &self,
        extra: AnnotatedToolpath,
        finish: GeneratedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> GeneratedToolpath {
        let k = extra.toolpath.moves.len();
        let n = finish.toolpath.moves.len();
        let AnnotatedToolpath {
            toolpath,
            spans,
            spans_valid,
            produced,
        } = finish;
        let spans = spans
            .into_iter()
            .map(|mut span| {
                let starts_the_op = span.kind == SpanKind::Operation && span.start_move == 0;
                span.start_move = if starts_the_op {
                    0
                } else {
                    span.start_move + k
                };
                span.end_move += k;
                span
            })
            .collect();
        let mut moves = extra.toolpath.moves;
        moves.extend(toolpath.moves);
        let joined = AnnotatedToolpath {
            toolpath: crate::toolpath::Toolpath { moves },
            spans,
            spans_valid,
            produced,
        };
        let remap = MoveRemap {
            old_to_new: (0..n).map(|i| Some(i + k..i + k + 1)).collect(),
        };
        let joined = Transformed::from_remap(joined, remap)
            .reconcile(channels)
            .into_inner();
        if self.observer.records_dressup_items() {
            let item = self
                .semantic_root
                .start_item(ToolpathSemanticKind::Dressup, "Max depth steps");
            item.bind_to_toolpath(&joined.toolpath, 0, k);
        }
        joined
    }
}

/// The stock that the links of the extra cuts read (G-LIVELINK).
///
/// `LinkStockRead::LiveChain` is valid only when every stage after the link
/// ships each fed move of a chain, in order, and moves no cut by more than
/// half a stock cell (`LaterStages::KeepChains`,
/// `session::compute::later_stages_of`). The extra cuts meet each
/// condition of `KeepChains`, except an obstacle:
///
/// - a remaining stock: the stage runs only with the stock before the op;
/// - no boundary clip: the clip, the arc fit, the segment merge and the
///   rapid order run before this stage (`apply_dressups`,
///   `clip_and_split_entries`), and the link runs on the extra cuts alone;
/// - after the link only the entry split, the obstacle step and the axis
///   feed cap run. The entry split changes only a rapid and the plunge
///   under it at one XY; the feed cap changes only feeds;
/// - the obstacle step lifts the fed moves over an obstacle, so with an
///   obstacle (`has_obstacle`) the links read the snapshot.
///
/// The kernel also reads the snapshot when the ceiling holds obstacles.
pub(super) const fn extra_cut_link_read(
    has_obstacle: bool,
) -> crate::finish::surface_link::LinkStockRead {
    use crate::finish::surface_link::LinkStockRead;
    if has_obstacle {
        LinkStockRead::Snapshot
    } else {
        LinkStockRead::LiveChain
    }
}

#[cfg(test)]
mod tests {
    use super::extra_cut_link_read;
    use crate::finish::surface_link::LinkStockRead;

    /// G-MAXDEPTH task 4: with no obstacle the extra-cut links read the
    /// live stock of their chain.
    #[test]
    fn the_extra_cut_links_read_the_live_chain_with_no_obstacle() {
        assert_eq!(extra_cut_link_read(false), LinkStockRead::LiveChain);
    }

    /// G-MAXDEPTH task 4: the obstacle step can lift a fed move after the
    /// link, so with an obstacle the links read the snapshot.
    #[test]
    fn the_extra_cut_links_read_the_snapshot_with_an_obstacle() {
        assert_eq!(extra_cut_link_read(true), LinkStockRead::Snapshot);
    }
}
