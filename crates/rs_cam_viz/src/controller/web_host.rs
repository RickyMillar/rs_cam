//! What the web host (`crate::web`) asks of the controller and no desktop
//! surface does.

use super::{AppController, Severity};
use crate::compute::{ComputeBackend, ComputeLane};
use crate::state::toolpath::ToolpathId;

impl<B: ComputeBackend> AppController<B> {
    /// Stop every run before another project state takes the place of the
    /// open one. The cancelled toolpath run is a superseded run: its
    /// `Cancelled` answer must not clear the restored result.
    pub(crate) fn stop_work_for_a_restored_project(&mut self) {
        self.cancel_plan_resolution();
        self.cancel_generation_plan();
        let running: Vec<ToolpathId> = self
            .state
            .gui
            .toolpath_rt
            .iter()
            .filter(|(_, rt)| matches!(rt.run, crate::state::runtime::ToolpathRun::Computing))
            .map(|(id, _)| *id)
            .collect();
        self.superseded_toolpaths.extend(running);
        self.compute.cancel_lane(ComputeLane::Toolpath);
        self.mark_simulation_out_of_date();
    }

    /// Drop the Info notices that were pushed after the first `count`.
    pub(crate) fn drop_info_notices_after(&mut self, count: usize) {
        let mut seen = 0_usize;
        self.notifications.retain(|notice| {
            seen += 1;
            seen <= count || notice.severity != Severity::Info
        });
    }

    /// Dismiss one notice by its place in the stack.
    pub(crate) fn dismiss_notice(&mut self, created_at: std::time::Instant) {
        self.notifications
            .retain(|notice| notice.created_at != created_at);
    }
}
