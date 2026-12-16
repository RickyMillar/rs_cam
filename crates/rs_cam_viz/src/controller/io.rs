use std::path::Path;
use std::time::Instant;

use rs_cam_core::geo::BoundingBox3;
use rs_cam_core::io::ImportOptions;
use rs_cam_core::session::{
    AddModelArgs, AdoptModelGeometryArgs, Command, ProjectLoadWarning, ProjectSession,
};

use crate::compute::ComputeBackend;
use crate::error::VizError;
use crate::io::import;
use crate::state::job::{ModelId, ModelKind, ModelUnits};
use crate::state::runtime::{GuiState, ToolpathRuntime};
use crate::state::selection::Selection;
use crate::state::simulation::SimulationState;

use super::AppController;

impl<B: ComputeBackend> AppController<B> {
    /// Replace one model's geometry, through the command door.
    ///
    /// The one door of the three refresh routes — rescale, reload and
    /// relink. The row adopts the geometry AND drops the results bound
    /// to the model in one mutation, so the two halves cannot drift
    /// apart the way they did in G-RELOADTARGETS and G-RESCALESTALE.
    ///
    /// `rt.result` is KEPT on every stamped row, as F2.4 keeps a late
    /// result: the geometry it holds is the previous generation's
    /// answer, which is what the STALE chip and the dimmed viewport path
    /// are for.
    ///
    /// The SIMULATION is not kept. A reload replaces the geometry every
    /// result was generated against, so WP19 mirrors
    /// `Effects::simulation_cleared` into the view here: the session and
    /// the viewport hold ONE simulation (WP11b, N12 item 10).
    fn adopt_model_geometry(
        &mut self,
        model_id: ModelId,
        geometry: rs_cam_core::session::LoadedModel,
        units: Option<ModelUnits>,
    ) -> Result<(), VizError> {
        let command = Command::AdoptModelGeometry(AdoptModelGeometryArgs {
            model_id,
            geometry: Box::new(geometry),
            units,
        });
        // `AppController::apply` mirrors the stale set and the
        // simulation drop (F096).
        let _mirrored = self.apply(command)?;
        Ok(())
    }

    pub fn import_stl_path(&mut self, path: &Path) -> Result<Option<BoundingBox3>, VizError> {
        // The id is reassigned by the session.
        let model = import::import_model(
            path,
            rs_cam_core::ids::ModelId::placeholder(),
            ModelKind::Stl,
            ModelUnits::Millimeters,
            ImportOptions::default(),
        )?;
        let bbox = model.bbox();
        // F31: `AddModel` fits an auto stock to every model and drops
        // the results when the stock changes; this door adds no fit.
        let command = Command::AddModel(AddModelArgs {
            model: Box::new(model),
        });
        let assigned_id = self.apply_created(command);
        // `Effects::created` holds the raw id of the new model; select
        // the model that has it.
        if let Some(model_id) = assigned_id.and_then(|raw| {
            self.state
                .session()
                .models()
                .iter()
                .find(|m| m.id.raw() == raw)
                .map(|m| m.id)
        }) {
            self.set_focus(Selection::Model(model_id));
        }
        self.state.gui.mark_edited();
        self.pending_upload = true;
        Ok(bbox)
    }

    /// Import a drawing (SVG or DXF) at the units and options of the import
    /// dialog (P4.8). The dialog has already read the file once for its
    /// preview; this door adds the model that preview showed.
    pub fn import_drawing(
        &mut self,
        model: rs_cam_core::session::LoadedModel,
    ) -> Result<Option<BoundingBox3>, VizError> {
        let bbox = model.bbox();
        let command = Command::AddModel(AddModelArgs {
            model: Box::new(model),
        });
        let assigned_id = self.apply_created(command);
        // `Effects::created` holds the raw id of the new model; select
        // the model that has it.
        if let Some(model_id) = assigned_id.and_then(|raw| {
            self.state
                .session()
                .models()
                .iter()
                .find(|m| m.id.raw() == raw)
                .map(|m| m.id)
        }) {
            self.set_focus(Selection::Model(model_id));
        }
        self.state.gui.mark_edited();
        self.pending_upload = true;
        Ok(bbox)
    }

    /// Open the import dialog for a drawing (P4.8). The dialog reads the
    /// file once at the default units and options; nothing is added yet.
    pub fn open_import_dialog(&mut self, path: &Path, kind: ModelKind) {
        let declared = (kind == ModelKind::Svg).then(|| {
            rs_cam_core::io::svg_input::svg_declared_size_of_file(path).map_err(|e| e.to_string())
        });
        let units = rs_cam_core::io::default_import_units(kind);
        let options = ImportOptions::default();
        let preview = import_preview(path, kind, units, options);
        self.state.panels.import_dialog = Some(crate::state::panels::ImportDialog {
            path: path.to_path_buf(),
            kind,
            units,
            options,
            declared,
            preview,
            asks_stock_z: self.state.session().stock_config().thickness().is_none(),
            stock_z: None,
        });
    }

    /// Read the file of the open import dialog again at new units and
    /// options. The dialog sends this on a committed change only.
    pub fn edit_import_dialog(&mut self, units: ModelUnits, options: ImportOptions) {
        let Some(dialog) = self.state.panels.import_dialog.as_mut() else {
            return;
        };
        dialog.units = units;
        dialog.options = options;
        dialog.preview = import_preview(&dialog.path, dialog.kind, units, options);
    }

    /// Close the import dialog and add nothing.
    pub fn cancel_import_dialog(&mut self) {
        self.state.panels.import_dialog = None;
    }

    /// Close the import dialog and add the model of its preview. A preview
    /// that the door refused adds nothing and returns the refusal.
    pub fn confirm_import_dialog(&mut self) -> Result<Option<BoundingBox3>, VizError> {
        let Some(dialog) = self.state.panels.import_dialog.take() else {
            return Ok(None);
        };
        let model = dialog.preview.map_err(VizError::Other)?;
        let bbox = self.import_drawing(model)?;
        // S11: the thickness the dialog asked for. The patch keeps the stock
        // top at the drawing and the auto fit (`StockConfigPatch::apply_to`).
        if let Some(z) = dialog.stock_z
            && self.state.session().stock_config().thickness().is_none()
        {
            let mut stock = self.state.session().stock_config().clone();
            let _ = rs_cam_core::compute::stock_config::StockConfigPatch {
                z: Some(z),
                ..Default::default()
            }
            .apply_to(&mut stock);
            // `AppController::apply` mirrors the stale set and the
            // simulation drop (F096).
            let _mirrored = self.apply(Command::SetStockConfig(
                rs_cam_core::session::SetStockConfigArgs {
                    stock: Box::new(stock),
                },
            ))?;
        }
        Ok(bbox)
    }

    pub fn import_step_path(&mut self, path: &Path) -> Result<Option<BoundingBox3>, VizError> {
        let model = import::import_model(
            path,
            rs_cam_core::ids::ModelId::placeholder(),
            ModelKind::Step,
            ModelUnits::Millimeters,
            ImportOptions::default(),
        )?;
        let bbox = model.bbox();
        // F31: `AddModel` fits an auto stock to every model and drops
        // the results when the stock changes; this door adds no fit.
        let command = Command::AddModel(AddModelArgs {
            model: Box::new(model),
        });
        let assigned_id = self.apply_created(command);
        // `Effects::created` holds the raw id of the new model; select
        // the model that has it.
        if let Some(model_id) = assigned_id.and_then(|raw| {
            self.state
                .session()
                .models()
                .iter()
                .find(|m| m.id.raw() == raw)
                .map(|m| m.id)
        }) {
            self.set_focus(Selection::Model(model_id));
        }
        self.state.gui.mark_edited();
        self.pending_upload = true;
        Ok(bbox)
    }

    pub fn rescale_model(
        &mut self,
        model_id: ModelId,
        new_units: ModelUnits,
    ) -> Result<Option<BoundingBox3>, VizError> {
        let Some(model) = self
            .state
            .session()
            .models()
            .iter()
            .find(|m| m.id == model_id)
        else {
            return Ok(None);
        };
        if model.kind == Some(ModelKind::Step) {
            return Ok(None);
        }
        let path = model.path.clone();
        let kind = model.kind.unwrap_or(ModelKind::Stl);
        // P4.8: a rescale keeps the record's import options.
        let options = model.import_options;
        let new_model = import::import_model(&path, model_id, kind, new_units, options)?;
        let bbox = new_model.bbox();

        // G-RELOADTARGETS (F4.4): one shared field split, so this door
        // cannot skip `drill_targets` and `layers` again. Pre-fix a
        // rescale moved the polygons by the unit scale and left the
        // targets where they were, so the drawn circle and the hole the
        // machine cut sat in different places.
        //
        // G-RESCALESTALE (F4.7): the row drops the results of every
        // toolpath bound to this model. A rescale moves every polygon by
        // the unit scale — 25.4x from millimetres to inches — so every
        // cached result answers the PREVIOUS size. This door ran no sweep
        // at all, so the cards stayed green and export emitted those
        // paths. The `ModelKind::Step` arm returns above, before the
        // import, so a door that moves nothing still invalidates nothing.
        //
        // A rescale IS the declared-units change, so this door supplies
        // the new units; `adopt_geometry` keeps the ones on the record.
        //
        // F31: the row also fits an auto stock to every model.
        self.adopt_model_geometry(model_id, new_model, Some(new_units))?;

        self.pending_upload = true;
        self.state.gui.mark_edited();
        Ok(bbox)
    }

    /// Set the import options of a drawing model (P4.8): read its file
    /// again at its units with the new options, through the refresh row.
    ///
    /// The join can change the items, so picks of the old pieces flag as
    /// lost (S18); the row drops the results that read the model. A mesh
    /// or a STEP model has no join: the door does nothing for it.
    pub fn set_model_import_options(
        &mut self,
        model_id: ModelId,
        options: ImportOptions,
    ) -> Result<(), VizError> {
        let Some(model) = self
            .state
            .session()
            .models()
            .iter()
            .find(|m| m.id == model_id)
        else {
            return Err(VizError::Other(format!("Model {model_id:?} not found")));
        };
        let kind = model.kind.unwrap_or(ModelKind::Stl);
        if !matches!(kind, ModelKind::Svg | ModelKind::Dxf) || model.import_options == options {
            return Ok(());
        }
        let path = model.path.clone();
        let units = model.units.unwrap_or(ModelUnits::Millimeters);
        let fresh = import::import_model(&path, model_id, kind, units, options)?;
        self.adopt_model_geometry(model_id, fresh, None)?;
        self.pending_upload = true;
        self.state.gui.mark_edited();
        Ok(())
    }

    /// One change of the edit ledger of a drawing (geometry selection
    /// P4.9): the model panel, the viewport popover and the undo arms call
    /// it. One `EditModelDrawing` command; the GUI stamps `Effects.stale`
    /// and clears the simulation as the refresh doors do.
    ///
    /// `record_undo` pushes one `ModelDrawingEdits` step with the ledger
    /// before and after (an undo and a redo pass `false`). A refusal (a
    /// cross-layer join, a lost key) changes nothing and pushes nothing.
    pub fn edit_drawing_ledger(
        &mut self,
        model_id: ModelId,
        edit: rs_cam_core::session::LedgerEdit,
    ) -> Result<(), VizError> {
        self.apply_model_drawing_edit(model_id, edit, true)
    }

    pub(crate) fn apply_model_drawing_edit(
        &mut self,
        model_id: ModelId,
        edit: rs_cam_core::session::LedgerEdit,
        record_undo: bool,
    ) -> Result<(), VizError> {
        let ledger = |state: &crate::state::AppState| {
            state
                .session()
                .models()
                .iter()
                .find(|m| m.id == model_id)
                .map(|m| m.drawing.edits().to_vec())
        };
        let before = ledger(&self.state).unwrap_or_default();
        let _mirrored = self.apply(Command::EditModelDrawing(
            rs_cam_core::session::EditModelDrawingArgs { model_id, edit },
        ))?;
        let after = ledger(&self.state).unwrap_or_default();
        if record_undo && before != after {
            self.state
                .history
                .push(crate::state::history::UndoAction::ModelDrawingEdits {
                    model_id,
                    before,
                    after,
                });
        }
        self.state.panels.drawing_popover = None;
        self.pending_upload = true;
        self.state.gui.mark_edited();
        Ok(())
    }

    pub fn reload_model(&mut self, model_id: ModelId) -> Result<(), VizError> {
        let Some(model) = self
            .state
            .session()
            .models()
            .iter()
            .find(|m| m.id == model_id)
        else {
            return Err(VizError::Other(format!("Model {model_id:?} not found")));
        };

        let path = model.path.clone();
        let kind = model.kind.unwrap_or(ModelKind::Stl);
        let units = model.units.unwrap_or(ModelUnits::Millimeters);
        // P4.8: a reload reads the file with the record's import options.
        let options = model.import_options;

        let reloaded = import::import_model(&path, model_id, kind, units, options)?;

        // G-RELOADTARGETS (F4.4). This door used to assign five fields
        // by hand and never `drill_targets` or `layers`, so the previous
        // import's targets survived beside the new polygons. A drill
        // operation reads the record at generation time, so a reloaded
        // drawing drilled the previous version's holes. `path` and `kind`
        // are the ones this call was given, so they do not move.
        //
        // G-FRESHSTATE: the geometry every dependent result was generated
        // against has just been replaced. The row drops those results and
        // reports them, so the sweep requests their regeneration; before
        // this the cards stayed green and export emitted paths for the
        // previous file contents.
        self.adopt_model_geometry(model_id, reloaded, None)?;

        self.pending_upload = true;
        self.state.gui.mark_edited();
        Ok(())
    }

    /// Point an existing model at a different file, keeping its identity.
    ///
    /// G-MODELRELINK (F4.3). Before this there was no browse-for-a-new-path
    /// route in the GUI at all: a project whose model had moved offered
    /// "Reload from disk" (the same path that just failed) or "Delete"
    /// (refused while any toolpath references it), so a project moved between
    /// machines had no repair route.
    ///
    /// **The id, name and declared units are kept and the geometry is
    /// replaced.** Keeping the id is the point — every
    /// `ToolpathConfig::model_id` goes on naming this model, so the operations
    /// survive the repair. Keeping the units is R0.7's ruling: the declared
    /// units describe the operator's source, not the bytes on disk, and
    /// `reload_model` already keeps them.
    ///
    /// **The kind must match.** A relink is "this file moved", not "use a
    /// different model" — the Input combo is the tool for the second. A mesh
    /// operation cannot run on polygons, so a kind change is refused with a
    /// notification rather than silently producing a project whose every
    /// toolpath is unrunnable.
    pub fn relink_model(&mut self, model_id: ModelId, new_path: &Path) -> Result<(), VizError> {
        let Some(model) = self
            .state
            .session()
            .models()
            .iter()
            .find(|m| m.id == model_id)
        else {
            return Err(VizError::Other(format!("Model {model_id:?} not found")));
        };

        let units = model.units.unwrap_or(ModelUnits::Millimeters);
        // P4.8: a relink keeps the record's import options.
        let options = model.import_options;
        let previous_kind = model.kind;
        let name = model.name.clone();

        let Some(kind) = rs_cam_core::io::infer_kind_from_path(new_path) else {
            self.push_notification(
                format!(
                    "Cannot relink '{name}': '{}' is not a model file rs_cam reads",
                    new_path.display()
                ),
                crate::controller::Severity::Warning,
            );
            return Ok(());
        };
        if let Some(previous_kind) = previous_kind
            && previous_kind != kind
        {
            self.push_notification(
                format!(
                    "Cannot relink '{name}' to a {kind:?} file: it is a {previous_kind:?} model, and the operations built on it expect that geometry. Use the operation's Input control to point it at a different model."
                ),
                crate::controller::Severity::Warning,
            );
            return Ok(());
        }

        // The interactive door, as Import and Reload use — the door the
        // `model_units_survive_reload_g_unitsreload` sentry pins against the
        // project door.
        let relinked = import::import_model(new_path, model_id, kind, units, options)?;

        // Moved, not cloned: `relinked` is this function's own import and
        // is dropped here. The field split this door wrote by hand is now
        // `LoadedModel::adopt_geometry`, shared with reload and rescale
        // (G-RELOADTARGETS, F4.4) — `path` and `kind` come from the import
        // of `new_path`, which is what a relink wants.
        //
        // The id did NOT change, and that is exactly why the row's drop is
        // required. `generation_inputs_signature` includes `model_id`, so
        // the signature comparison that catches an operator re-pointing the
        // Input combo sees NOTHING here — same id, same everything,
        // different geometry. The row keys on the id rather than on a
        // signature, which is what makes it the right instrument.
        self.adopt_model_geometry(model_id, relinked, None)?;

        // The repair is done, so the complaint goes with it. Pruned by the
        // model name because `load_warnings` is a `Vec<String>`; typing it is
        // R0.7 §7 Q4 and reaches `app.rs`, `app/mcp.rs` and the harness.
        let prefix = format!("Model '{name}' could not be loaded");
        self.load_warnings.retain(|w| !w.starts_with(&prefix));
        self.show_load_warnings = !self.load_warnings.is_empty();

        self.pending_upload = true;
        self.state.gui.mark_edited();
        Ok(())
    }

    /// Write the project to `path`.
    ///
    /// F072: the session holds the only post config, so the save writes
    /// the session as it is. The Post panel writes each edit through
    /// `Command::SetPostConfig` in the frame of the edit.
    pub fn save_job_to_path(&mut self, path: &Path) -> Result<(), VizError> {
        self.state
            .session()
            .save(path)
            .map_err(|e| VizError::Other(format!("Save failed: {e}")))?;
        self.state.gui.file_path = Some(path.to_path_buf());
        self.state.gui.dirty = false;
        Ok(())
    }

    /// Open a project file through the one core loader.
    ///
    /// There is no second loader behind this one (I01 drift 3). This arm
    /// used to catch every `SessionError` and re-read the file with the
    /// viz parser, whose sections all carried serde defaults. A file core
    /// refused therefore re-opened as an empty project and reported
    /// success, and a project file that core parses but the viz parser
    /// shapes differently loaded through the wrong schema. Core writes
    /// `format_version = 3` and core reads it; a file core refuses now
    /// fails to open, and the operator reads the reason.
    pub fn open_job_from_path(&mut self, path: &Path) -> Result<(), VizError> {
        let (session, load_warnings) =
            ProjectSession::load_with_warnings(path).map_err(VizError::project_load)?;
        // Populate GUI state from session.
        let mut gui = GuiState::new();
        gui.file_path = Some(path.to_path_buf());
        gui.dirty = false;

        let loaded_at = Instant::now();
        // C10: the loader reports what it could not do. This function used
        // to re-derive the same sentences from the loaded session, which
        // is how the GUI and the loader came to word one fact two ways.
        let warning_messages: Vec<String> = load_warnings
            .iter()
            .map(ProjectLoadWarning::message)
            .collect();

        // Populate toolpath runtime entries.
        for tc in session.toolpath_configs() {
            // G-LOADREGEN (F2.6, operator ruling on R0.1 §7 Q2):
            // a load requests regeneration for 2.5D operations
            // only, respecting each operation's own dial. Opening
            // a 3D job should not silently start minutes of
            // compute the operator did not ask for.
            //
            // This used to force `auto_regen = true` on EVERY
            // operation regardless of `default_auto_regen()`, so
            // `process_auto_regen` submitted all of them 500 ms
            // after load — including the 3D families the card
            // labels MAN. That load-time sweep is the precondition
            // the G-REGEN-RACE reproduction is built on (see
            // `controller/tests.rs`, the G-REGEN-RACE section): an
            // agent's `generate_all` arriving while one of those
            // submits is still the lane's ACTIVE job resubmits it.
            // The race itself stays fixed by
            // `ToolpathSubmitOutcome` and is still needed, because
            // 2.5D operations still auto-regenerate on load.
            //
            // A manual-regen operation therefore loads with no
            // result and no request: its freshness reads
            // `NoResult`, which every surface renders as pending
            // work, never as a failure.
            let auto_regen = tc.operation.default_auto_regen();
            let mut rt = ToolpathRuntime::new(auto_regen);
            if auto_regen {
                rt.stale_since = Some(loaded_at);
            }
            gui.toolpath_rt.insert(tc.id, rt);
        }

        // The pin-keying lines come from the core loader above
        // (`project_file.rs`, CMP-27), once each. P9 deleted the second
        // run of the same check here, and the dedupe that hid its copies.

        for message in &warning_messages {
            tracing::warn!("{message}");
        }

        // R5a: the pin door drops a pin warning when a pin edit fixes it.
        let pin_warnings = load_warnings
            .iter()
            .filter(|w| matches!(w, ProjectLoadWarning::AlignmentPinsUnkeyed { .. }))
            .map(ProjectLoadWarning::message)
            .collect();
        self.install_project(session, gui, pin_warnings, warning_messages);
        tracing::info!("Loaded project via unified session path");
        Ok(())
    }

    /// File ▸ New project: an empty project with no path, as the app
    /// starts with no file (`AppState::new`: `ProjectSession::new_empty`
    /// and `GuiState::new`). The unsaved guard is the caller's job.
    pub fn new_project(&mut self) {
        self.install_project(
            ProjectSession::new_empty(),
            GuiState::new(),
            Vec::new(),
            Vec::new(),
        );
        tracing::info!("Started a new project");
    }

    /// Put `session` and `gui` in place of the open project, and reset the
    /// state that the old project owned. The one reset of the open and the
    /// new-project doors.
    fn install_project(
        &mut self,
        session: ProjectSession,
        gui: GuiState,
        pin_warnings: Vec<String>,
        warning_messages: Vec<String>,
    ) {
        self.state.replace_session(session);
        // The undo steps belong to the old project: an undo after Open or
        // New project must not write the old project's values into this one.
        self.state.history = crate::state::history::UndoHistory::new();
        // R1: the S5 prefix snapshot belongs to the old project.
        self.compute.drop_prefix_snapshot();
        self.state.gui = gui;
        self.set_focus(Selection::None);
        self.state.panels.pending_setup_removal = None;
        self.state.panels.import_dialog = None;
        self.state.simulation = SimulationState::new();
        // `[simulation]` of the settings file: the playback speed and the
        // stock view a new project starts with.
        crate::state::app_settings::apply_simulation_defaults(
            &mut self.state.simulation,
            &self.state.app_settings.simulation,
        );
        self.clear_collision_markers();
        self.load_pin_warnings = pin_warnings;
        self.load_warnings = warning_messages;
        self.show_load_warnings = !self.load_warnings.is_empty();
        // O4, L24: the workspace follows the project (no model: Setup;
        // a model: Toolpaths).
        let workspace = crate::ui::overlays::registry::workspace_at_open(self.state.session());
        crate::ui::overlays::registry::switch_workspace(&mut self.state, workspace);
    }
    /// The single-file export with every check it ran (F067/F051) and the
    /// finding warnings (K6). The File menu export takes it.
    pub fn export_gcode_reporting(&self) -> Result<crate::io::export::ExportedGcode, VizError> {
        crate::io::export::export_gcode_from_session_reporting(
            self.state.session(),
            &self.state.gui,
            &self.state.simulation,
        )
    }

    pub fn export_svg_preview(&self) -> Result<String, VizError> {
        use rs_cam_core::export::viz::toolpath_to_svg;

        let toolpaths: Vec<_> = self
            .state
            .session()
            .toolpath_configs()
            .iter()
            .filter(|tc| tc.enabled)
            .filter_map(|tc| {
                let rt = self.state.gui.toolpath_rt.get(&tc.id)?;
                rt.run.result().map(|result| result.toolpath())
            })
            .collect();

        if toolpaths.is_empty() {
            return Err(VizError::Export(
                "No computed toolpaths for SVG export".to_owned(),
            ));
        }

        #[expect(
            clippy::indexing_slicing,
            reason = "toolpaths is not empty (checked above), so index 0 exists"
        )]
        Ok(toolpath_to_svg(toolpaths[0], 800.0, 600.0))
    }

    pub fn export_setup_sheet_html(&self) -> String {
        // G-TIMEEST — the sheet prints a cycle time and is carried to the
        // machine, so it must be told what the on-screen surfaces are told:
        // the trace decides whether that number is a machine-model wall clock
        // or a cutting-only figure, and the sheet says which.
        crate::io::setup_sheet::generate_setup_sheet_from_session(
            self.state.session(),
            &self.state.gui,
            self.state
                .simulation
                .results
                .as_ref()
                .and_then(|r| r.cut_trace.as_ref()),
        )
    }
}

/// The import dialog's read of the file: the model, or the door's refusal
/// as a sentence.
fn import_preview(
    path: &Path,
    kind: ModelKind,
    units: ModelUnits,
    options: ImportOptions,
) -> Result<rs_cam_core::session::LoadedModel, String> {
    import::import_model(
        path,
        rs_cam_core::ids::ModelId::placeholder(),
        kind,
        units,
        options,
    )
    .map_err(|e| e.to_string())
}
