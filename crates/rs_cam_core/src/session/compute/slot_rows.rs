//! G-ZIGZAGSLOT: the slot row stage of a raster op.
//!
//! The stage runs after the last stage that orders, clips or adds a move,
//! because a reorder can put another row first. It splits a row, so it runs
//! before the feed stages (`JobPhases::run_stages`). The rule is in
//! `dressup::slot_rows`; the feed is [`FeedByWidth`], the one owner of the
//! lift.
//!
//! The op declares its rows (`OperationConfig::raster_rows`). The stage does
//! nothing for an op with no rows, and for an op on a remaining stock: there
//! an earlier op can have cut the wood beside the first row.

use super::JobPhases;
use crate::compute::execute::GeneratedToolpath;
use crate::dressup::slot_rows::{SlotRowParams, cap_slot_rows};
use crate::feeds::geometry::FeedByWidth;
use crate::gcode::PostFormat;
use crate::trace::transform_provenance::ReconcileSet;

/// The shortest part of a split row, in print steps of the G-code. The
/// writer rounds each coordinate by at most half a step, so two points
/// `sqrt(2)` steps apart on any line can print as one point. Two steps is
/// the next whole number.
const SHORTEST_PART_PRINT_STEPS: f64 = 2.0;

impl JobPhases<'_, '_> {
    /// THE slot row stage. See the module doc.
    pub(super) fn cap_slot_rows(
        &self,
        annotated: GeneratedToolpath,
        channels: &mut ReconcileSet<'_>,
    ) -> GeneratedToolpath {
        let operation = &self.inputs.operation;
        if self.context.stock_source.reads_machined_stock() {
            return annotated;
        }
        let tool = &self.inputs.tool_def;
        let (Some(rows), Some(feed)) = (
            operation.raster_rows(),
            FeedByWidth::of_op(
                operation,
                tool.to_geometry_hint(),
                self.inputs.tool.diameter,
                tool.body().max_cut_diameter_mm(),
            ),
        ) else {
            return annotated;
        };
        let engaged_diameter_mm = feed.engaged_diameter_mm();
        // The length in which the machine changes between the op feed and
        // the feed of a slot: a shorter part never reaches its feed.
        let print_step_mm = PostFormat::coarsest_xyz_step_mm();
        let change_mm = self.context.link_kinematics.as_ref().map_or(0.0, |link| {
            let (sin, cos) = rows.angle_deg.to_radians().sin_cos();
            let [fast, slow] = [self.context.feed_rate, feed.at_width(engaged_diameter_mm)]
                .map(|mm_min| mm_min / 60.0);
            let accel = link.kinematics.effective_accel(&[cos, sin, 0.0]);
            (fast * fast - slow * slow) / (2.0 * accel)
        });
        let params = SlotRowParams {
            rows,
            engaged_diameter_mm,
            feed_at_width: &|width| feed.at_width(width),
            block: self.inputs.emission_stock_bbox,
            print_step_mm,
            shortest_part_mm: change_mm.max(SHORTEST_PART_PRINT_STEPS * print_step_mm),
        };
        match cap_slot_rows(&annotated, &params) {
            Some(split) => split.reconcile(channels).into_inner(),
            None => annotated,
        }
    }
}
