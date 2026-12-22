//! The cycle time of each toolpath, read once for each change.
//!
//! The one rule is core's (`ui::readiness::toolpath_cycle_time`). With a
//! simulation it scans the whole cut trace, and the host makes a state ten
//! times in a second, so the host keeps the answer while its inputs stay.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Weak};

use rs_cam_core::ToolpathId;
use rs_cam_core::session::CycleTime;
use rs_cam_core::stock::simulation_cut::SimulationCutTrace;
use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

use crate::app::RsCamApp;

/// What an answer depends on. The `Weak`s hold the addresses: a new trace
/// cannot take the address of the old one while the key lives.
struct Key {
    edit: u64,
    path: Weak<AnnotatedToolpath>,
    trace: Option<Weak<SimulationCutTrace>>,
}

/// The kept answers.
#[derive(Default)]
pub(crate) struct CycleTimes(RefCell<HashMap<ToolpathId, (Key, CycleTime)>>);

impl RsCamApp {
    /// The cycle time of a toolpath, as every other surface shows it.
    /// `None` with no path.
    pub(super) fn cycle_time(&self, id: ToolpathId) -> Option<CycleTime> {
        let state = self.controller.state();
        let session = state.session();
        let (_, config) = session.find_toolpath_config_by_id(id)?;
        let result = state.gui.toolpath_rt.get(&id)?.run.result()?;
        let trace = state
            .simulation
            .results
            .as_ref()
            .and_then(|results| results.cut_trace.as_ref());
        let mut kept = self.host_times.0.borrow_mut();
        if let Some((key, time)) = kept.get(&id)
            && key.edit == state.gui.edit_counter
            && std::ptr::eq(key.path.as_ptr(), Arc::as_ptr(&result.annotated))
            && key.trace.as_ref().map(Weak::as_ptr) == trace.map(Arc::as_ptr)
        {
            return Some(*time);
        }
        let time = crate::ui::readiness::toolpath_cycle_time(
            session,
            trace,
            id,
            result.stats.cutting_distance,
            config.operation.feed_rate(),
        );
        let key = Key {
            edit: state.gui.edit_counter,
            path: Arc::downgrade(&result.annotated),
            trace: trace.map(Arc::downgrade),
        };
        kept.insert(id, (key, time));
        Some(time)
    }
}
