//! The undo snapshot of a project: the project data and the results that
//! answer it, with no simulation.
//!
//! A host that gives undo for every command keeps one [`ProjectSnapshot`]
//! before each step and builds a session from it on undo. The snapshot
//! shares the meshes and the toolpaths by `Arc`, so it copies settings and
//! no geometry.
//!
//! It opens no mutation door. [`ProjectSnapshot::restore`] returns a NEW
//! session, and the caller installs it as a project open does. So the rule
//! "every mutation goes through `ProjectSession::apply`" holds.

use std::collections::HashMap;

use super::{
    FeedModulationSwitch, LoadedModel, ProjectSession, SetupData, SimulationDropCause,
    SimulationResolution, ToolpathComputeResult, ToolpathConfig,
};
use crate::compute::{StockConfig, ToolConfig};

/// The project data of one moment. See the module text.
#[derive(Clone)]
pub struct ProjectSnapshot {
    name: String,
    stock: StockConfig,
    post: crate::gcode::PostConfig,
    machine: crate::machine::MachineProfile,
    models: Vec<LoadedModel>,
    tools: Vec<ToolConfig>,
    setups: Vec<SetupData>,
    toolpath_configs: Vec<ToolpathConfig>,
    results: HashMap<usize, ToolpathComputeResult>,
    /// Which toolpaths had a result: the run state reads "out of date" from
    /// it. A refusal in it names an old revision, so no reader sees it after
    /// [`Self::restore`].
    run_record: super::run_state::RunRecord,
    simulation_resolution: SimulationResolution,
    feed_modulation: FeedModulationSwitch,
}

impl ProjectSnapshot {
    /// Copy the project data of `session` and the results it holds now.
    #[must_use]
    pub fn of(session: &ProjectSession) -> Self {
        // Every field has a name here, so a new field of the session does
        // not compile until someone decides whether an undo restores it.
        let ProjectSession {
            name,
            stock,
            post,
            machine,
            models,
            tools,
            setups,
            toolpath_configs,
            results,
            run_record,
            simulation_resolution,
            feed_modulation,
            // The simulation and what reads it: `restore` drops them.
            simulation: _,
            plan_stocks: _,
            rest_fresh_comparisons: _,
            // The holder checks: `restore` keeps the ones of the live session.
            // Each names its inputs, so one that does not fit reads as "not
            // checked", and one that fits again is current again.
            holder_checks: _,
            holder_check_stores: _,
            // Memos: a restored session builds its own.
            load_report_memo: _,
            placement_memo: _,
            selection_status_memo: _,
            emitted_feeds_memo: _,
            envelope_memo: _,
            export_warnings_memo: _,
            triage_memo: _,
            // Counters: `restore` keeps the ones of the live session.
            toolpath_revision: _,
            next_revision: _,
            simulation_epoch: _,
            simulation_runs: _,
            simulation_drop_epochs: _,
            next_toolpath_id: _,
            next_tool_id: _,
            next_setup_id: _,
            next_model_id: _,
        } = session;
        Self {
            name: name.clone(),
            stock: stock.clone(),
            post: post.clone(),
            machine: machine.clone(),
            models: models.clone(),
            tools: tools.clone(),
            setups: setups.clone(),
            toolpath_configs: toolpath_configs.clone(),
            results: results.clone(),
            run_record: run_record.clone(),
            simulation_resolution: *simulation_resolution,
            feed_modulation: *feed_modulation,
        }
    }

    /// The toolpaths of this snapshot whose settings differ in `now`. A
    /// toolpath that `now` does not hold is in the list too.
    #[must_use]
    pub fn changed_toolpaths(&self, now: &ProjectSession) -> Vec<crate::ids::ToolpathId> {
        self.toolpath_configs
            .iter()
            .filter(|tc| {
                now.find_toolpath_config_by_id(tc.id)
                    .is_none_or(|(_, live)| format!("{live:?}") != format!("{tc:?}"))
            })
            .map(|tc| tc.id)
            .collect()
    }

    /// Release the results. The project data stays. An old undo step then
    /// holds no toolpath alive, and its undo asks for a new generation.
    pub fn release_results(&mut self) {
        self.results.clear();
    }

    /// The session of this snapshot, ready to replace `current`.
    ///
    /// - No id returns: the id counters keep the values of `current`, so an
    ///   item added after the undo takes no id of an item that the undo
    ///   removed.
    /// - Every toolpath revision moves, so a job that is in flight for
    ///   `current` cannot land in the restored project.
    /// - The simulation is dropped with one cause, as for any other edit of
    ///   the operations.
    #[must_use]
    pub fn restore(self, current: &ProjectSession) -> ProjectSession {
        let mut session = ProjectSession::new_empty();
        session.name = self.name;
        session.stock = self.stock;
        session.post = self.post;
        session.machine = self.machine;
        session.models = self.models;
        session.tools = self.tools;
        session.setups = self.setups;
        session.toolpath_configs = self.toolpath_configs;
        session.results = self.results;
        session.run_record = self.run_record;
        session.simulation_resolution = self.simulation_resolution;
        session.feed_modulation = self.feed_modulation;
        session.holder_checks = current.holder_checks.clone();
        session.holder_check_stores = current.holder_check_stores;
        session.next_toolpath_id = current.next_toolpath_id;
        session.next_tool_id = current.next_tool_id;
        session.next_setup_id = current.next_setup_id;
        session.next_model_id = current.next_model_id;
        session.next_revision = current.next_revision;
        session.simulation_epoch = current.simulation_epoch;
        session.simulation_runs = current.simulation_runs;
        session.simulation_drop_epochs = current.simulation_drop_epochs;
        session.bump_all_revisions();
        session.drop_simulation(SimulationDropCause::Operations);
        session
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::session::{AddSetupArgs, Command};

    fn project() -> ProjectSession {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../planning/fixtures/rivmap100/rivmap100.toml");
        ProjectSession::load(&path).unwrap()
    }

    fn add_setup(session: &mut ProjectSession) -> crate::ids::SetupId {
        let _ = session
            .apply(Command::AddSetup(AddSetupArgs {
                name: None,
                face_up: crate::compute::transform::FaceUp::Bottom,
            }))
            .unwrap();
        session.list_setups().last().unwrap().id
    }

    #[test]
    fn a_restore_gives_the_data_back_and_no_id_again() {
        let mut session = project();
        let saved = |session: &ProjectSession, name: &str| {
            let file = std::env::temp_dir().join(format!("{name}_{}.toml", std::process::id()));
            session.save(&file).unwrap();
            let text = std::fs::read_to_string(&file).unwrap();
            std::fs::remove_file(&file).unwrap();
            text
        };
        let before = saved(&session, "undo_before");
        let snapshot = ProjectSnapshot::of(&session);
        let first = add_setup(&mut session);
        assert_ne!(saved(&session, "undo_edited"), before);

        let revision = session.toolpath_revision_at(0);
        let mut restored = snapshot.restore(&session);
        assert_eq!(saved(&restored, "undo_after"), before);
        assert!(
            restored.toolpath_revision_at(0) > revision,
            "a run that is in flight for the old project does not land"
        );
        assert_ne!(add_setup(&mut restored), first, "an id is used once");
    }

    #[test]
    fn a_restore_keeps_the_results_that_the_snapshot_holds() {
        let mut session = project();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        session.generate_toolpath(0, &cancel).unwrap();
        let path = |session: &ProjectSession| {
            std::sync::Arc::as_ptr(session.result_at(0).unwrap().annotated())
        };
        let kept = path(&session);
        let mut snapshot = ProjectSnapshot::of(&session);
        assert_eq!(path(&snapshot.clone().restore(&session)), kept);
        assert!(snapshot.changed_toolpaths(&session).is_empty());
        snapshot.release_results();
        assert!(snapshot.restore(&session).result_at(0).is_none());
    }
}
