//! `POST /api/edit`: the project commands that no MCP tool reaches.
//!
//! Each row uses the door that the desktop uses for the same act: a
//! session command, or the application event of the button. So each keeps
//! its rules and its side effects, and one act is one undo step.

use rs_cam_core::ToolpathId;
use rs_cam_core::compute::tool_config::ToolType;
use rs_cam_core::gcode::PostFormat;
use rs_cam_core::ids::{ModelId, SetupId, ToolId};
use rs_cam_core::machine::MachineProfile;
use rs_cam_core::machine::collet::ColletSpec;
use rs_cam_core::machine::domain::MachineDimension;
use rs_cam_core::session::{
    Command, DatumConfig, ReplaceToolArgs, ReplaceToolpathConfigArgs, SetMachineArgs,
    SetMachineColletArgs, SetPostConfigArgs, SetSetupDatumArgs, SetSetupModelsArgs, XYDatum,
    ZDatum,
};
use serde::Deserialize;

use crate::app::RsCamApp;
use crate::controller::Severity;
use crate::mcp_bridge::RequestAuthor;
use crate::state::wizard::ControllerOption;
use crate::ui::AppEvent;
use crate::ui_command::{SaveToolToLibraryArgs, UiCommand};

/// One edit of the person at the browser.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Edit {
    RenameToolpath {
        id: usize,
        name: String,
    },
    DuplicateToolpath {
        id: usize,
    },
    RenameSetup {
        id: usize,
        name: String,
    },
    RemoveSetup {
        id: usize,
    },
    SetupTwoSided,
    SetupModels {
        id: usize,
        models: Vec<usize>,
    },
    SetupPauseMessage {
        id: usize,
        message: Option<String>,
    },
    /// `xy` and `z` are the keys that the project file holds
    /// (`corner_fl`, `stock_top`, `offset:3.5`).
    SetupDatum {
        id: usize,
        xy: String,
        z: String,
        notes: String,
    },
    DuplicateTool {
        id: usize,
    },
    RemoveModel {
        id: usize,
    },
    ReloadModel {
        id: usize,
    },
    /// Read a model from another file of the same kind.
    RelinkModel {
        id: usize,
        path: std::path::PathBuf,
    },
    /// The facts of a tool that `set_tool_param` does not write. An absent
    /// field keeps its value.
    Tool {
        id: usize,
        name: Option<String>,
        number: Option<u32>,
        tool_type: Option<ToolType>,
    },
    /// Limits of the machine. An absent field keeps its value.
    MachineLimits {
        max_feed_mm_min: Option<f64>,
        max_shank_mm: Option<f64>,
    },
    MachineCollet {
        collet: Option<ColletSpec>,
    },
    /// Copy a built-in machine into the project.
    MachinePreset {
        name: String,
    },
    /// Copy the machine of the project to the library of this PC. A machine
    /// with this name is replaced.
    SaveMachine {
        name: String,
    },
    /// Copy a tool of the project to a catalog of this PC.
    SaveTool {
        id: usize,
        catalog: String,
    },
    PinPartModels {
        models: Option<Vec<usize>>,
    },
    /// Fields of the controller block. An absent field keeps its value.
    Post {
        format: Option<PostFormat>,
        safe_z: Option<f64>,
        /// The spindle speed of an operation that states none.
        spindle_rpm: Option<u32>,
        /// The rapid moves run as `G1` at `high_feedrate`.
        high_feedrate_mode: Option<bool>,
        high_feedrate: Option<f64>,
    },
    /// `value: null` reads the machine profile.
    ControllerOption {
        option: OptionName,
        value: Option<bool>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OptionName {
    WaitsForSpindle,
    MistOutput,
    NativeDrillCycles,
}

impl Edit {
    fn label(&self) -> &'static str {
        match self {
            Self::RenameToolpath { .. } => "Rename a toolpath",
            Self::DuplicateToolpath { .. } => "Duplicate a toolpath",
            Self::RenameSetup { .. } => "Rename a setup",
            Self::RemoveSetup { .. } => "Remove a setup",
            Self::SetupTwoSided => "Make a two-sided job",
            Self::SetupModels { .. } => "Choose the models of a setup",
            Self::SetupPauseMessage { .. } => "Change the pause message",
            Self::SetupDatum { .. } => "Change the work datum",
            Self::DuplicateTool { .. } => "Duplicate a tool",
            Self::RemoveModel { .. } => "Remove a model",
            Self::ReloadModel { .. } => "Reload a model",
            Self::RelinkModel { .. } => "Give a model another file",
            Self::Tool { .. } => "Change a tool",
            Self::MachineLimits { .. } => "Change the machine limits",
            Self::MachineCollet { .. } => "Change the collet",
            Self::MachinePreset { .. } => "Change the machine",
            Self::SaveMachine { .. } => "Save the machine to the library",
            Self::SaveTool { .. } => "Save a tool to the library",
            Self::PinPartModels { .. } => "Choose the models of the pins",
            Self::Post { .. } => "Change the controller",
            Self::ControllerOption { .. } => "Change a controller option",
        }
    }
}

/// The name of a library entry is a file name.
fn library_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give it a name".to_owned());
    }
    if name.starts_with('.') || name.contains(['/', '\\']) {
        return Err("The name cannot start with a dot or hold a slash".to_owned());
    }
    Ok(name.to_owned())
}

impl RsCamApp {
    /// Run one edit as one undo step. The error is the text of the refusal.
    pub(super) fn run_edit(&mut self, ctx: &egui::Context, edit: Edit) -> Result<(), String> {
        let step = self.open_step(edit.label().to_owned(), RequestAuthor::User);
        let notices = self.controller.notifications().len();
        let outcome = self.dispatch_edit(edit);
        self.handle_events(ctx);
        self.controller.discharge_panel_side_effects();
        self.end_host_step(Some(step));
        outcome?;
        self.controller
            .notifications()
            .iter()
            .skip(notices)
            .find(|notice| notice.severity == Severity::Error)
            .map_or(Ok(()), |notice| Err(notice.message.clone()))
    }

    fn dispatch_edit(&mut self, edit: Edit) -> Result<(), String> {
        match edit {
            Edit::RenameToolpath { id, name } => {
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return Err("A toolpath needs a name".to_owned());
                }
                let (index, mut config) = self
                    .controller
                    .state()
                    .session()
                    .find_toolpath_config_by_id(ToolpathId::from_wire(id))
                    .map(|(index, config)| (index, config.clone()))
                    .ok_or_else(|| format!("No toolpath has the id {id}"))?;
                config.name = name;
                self.apply_edit(Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
                    index,
                    config: Box::new(config),
                }))
            }
            Edit::SetupModels { id, models } => {
                let setup_index = self.setup_index(id)?;
                self.apply_edit(Command::SetSetupModels(SetSetupModelsArgs {
                    setup_index,
                    model_ids: models.into_iter().map(ModelId::from_wire).collect(),
                }))
            }
            Edit::RelinkModel { id, path } => {
                let id = ModelId::from_wire(id);
                self.controller
                    .relink_model(id, &path)
                    .map_err(|error| error.to_string())?;
                // The desktop door refuses a wrong file with a notice only.
                let models = self.controller.state().session().models();
                if models
                    .iter()
                    .any(|model| model.id == id && model.path == path)
                {
                    return Ok(());
                }
                Err(self.controller.notifications().last().map_or_else(
                    || "The model keeps its file".to_owned(),
                    |n| n.message.clone(),
                ))
            }
            Edit::Tool {
                id,
                name,
                number,
                tool_type,
            } => {
                let tool_id = ToolId::from_wire(id);
                let tools = self.controller.state().session().tools();
                let mut tool = tools
                    .iter()
                    .find(|tool| tool.id == tool_id)
                    .cloned()
                    .ok_or_else(|| format!("No tool has the id {id}"))?;
                if let Some(name) = name {
                    let name = name.trim();
                    if name.is_empty() {
                        return Err("A tool needs a name".to_owned());
                    }
                    tool.name = name.to_owned();
                }
                tool.tool_number = number.unwrap_or(tool.tool_number);
                if let Some(tool_type) = tool_type {
                    tool.change_type(tool_type);
                }
                self.apply_edit(Command::ReplaceTool(ReplaceToolArgs {
                    tool_id,
                    config: Box::new(tool),
                }))
            }
            Edit::MachineLimits {
                max_feed_mm_min,
                max_shank_mm,
            } => {
                let mut machine = self.controller.state().session().machine().clone();
                machine.max_feed_mm_min = max_feed_mm_min.unwrap_or(machine.max_feed_mm_min);
                machine.max_shank_mm = max_shank_mm.unwrap_or(machine.max_shank_mm);
                for (field, value) in [
                    (MachineDimension::MaxFeed, machine.max_feed_mm_min),
                    (MachineDimension::MaxShank, machine.max_shank_mm),
                ] {
                    field
                        .check(value, None)
                        .map_err(|error| error.to_string())?;
                }
                self.apply_edit(Command::SetMachine(SetMachineArgs {
                    machine: Box::new(machine),
                }))
            }
            Edit::MachineCollet { collet } => {
                self.apply_edit(Command::SetMachineCollet(SetMachineColletArgs { collet }))
            }
            Edit::MachinePreset { name } => {
                let (_, machine) = MachineProfile::presets()
                    .into_iter()
                    .find(|(label, _)| *label == name)
                    .ok_or_else(|| format!("No built-in machine has the name {name}"))?;
                self.apply_edit(Command::SetMachine(SetMachineArgs {
                    machine: Box::new(machine),
                }))
            }
            Edit::SaveMachine { name } => {
                let name = library_name(&name)?;
                self.post(AppEvent::Ui(UiCommand::SaveMachineToLibrary(name)));
                Ok(())
            }
            Edit::SaveTool { id, catalog } => {
                let catalog = library_name(&catalog)?;
                let tool = ToolId::from_wire(id);
                self.post(AppEvent::Ui(UiCommand::SaveToolToLibrary(
                    SaveToolToLibraryArgs { catalog, tool },
                )));
                Ok(())
            }
            Edit::Post {
                format,
                safe_z,
                spindle_rpm,
                high_feedrate_mode,
                high_feedrate,
            } => {
                let good = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
                if !good(safe_z) || !good(high_feedrate) {
                    return Err("The value must be above zero".to_owned());
                }
                let mut post = self.controller.state().session().post_config().clone();
                post.format = format.unwrap_or(post.format);
                post.safe_z = safe_z.unwrap_or(post.safe_z);
                post.spindle_speed = spindle_rpm.unwrap_or(post.spindle_speed);
                post.high_feedrate_mode = high_feedrate_mode.unwrap_or(post.high_feedrate_mode);
                post.high_feedrate = high_feedrate.unwrap_or(post.high_feedrate);
                self.apply_edit(Command::SetPostConfig(SetPostConfigArgs {
                    post: Box::new(post),
                }))
            }
            Edit::ControllerOption { option, value } => {
                let option = match option {
                    OptionName::WaitsForSpindle => ControllerOption::WaitsForSpindle,
                    OptionName::MistOutput => ControllerOption::MistOutput,
                    OptionName::NativeDrillCycles => ControllerOption::NativeDrillCycles,
                };
                self.post(AppEvent::WizardSetControllerOption(option, value));
                Ok(())
            }
            Edit::DuplicateToolpath { id } => {
                self.post(AppEvent::DuplicateToolpath(ToolpathId::from_wire(id)));
                Ok(())
            }
            Edit::RenameSetup { id, name } => {
                self.setup_index(id)?;
                self.post(AppEvent::RenameSetup(SetupId::from_wire(id), name));
                Ok(())
            }
            Edit::RemoveSetup { id } => {
                self.setup_index(id)?;
                self.post(AppEvent::RemoveSetup(SetupId::from_wire(id)));
                Ok(())
            }
            Edit::SetupTwoSided => {
                self.post(AppEvent::SetupTwoSided);
                Ok(())
            }
            Edit::SetupPauseMessage { id, message } => {
                self.setup_index(id)?;
                self.post(AppEvent::WizardSetSetupPauseMessage {
                    setup_id: SetupId::from_wire(id),
                    message: message.filter(|text| !text.trim().is_empty()),
                });
                Ok(())
            }
            Edit::SetupDatum { id, xy, z, notes } => {
                let datum = DatumConfig {
                    xy_method: XYDatum::from_key(&xy)
                        .ok_or_else(|| format!("No XY datum has the key {xy}"))?,
                    z_method: ZDatum::from_key(&z)
                        .ok_or_else(|| format!("No Z datum has the key {z}"))?,
                    notes,
                };
                let setup_index = self.setup_index(id)?;
                self.apply_edit(Command::SetSetupDatum(SetSetupDatumArgs {
                    setup_index,
                    datum,
                }))
            }
            Edit::DuplicateTool { id } => {
                self.post(AppEvent::DuplicateTool(ToolId::from_wire(id)));
                Ok(())
            }
            Edit::RemoveModel { id } => {
                self.post(AppEvent::RemoveModel(ModelId::from_wire(id)));
                Ok(())
            }
            Edit::ReloadModel { id } => {
                self.post(AppEvent::ReloadModel(ModelId::from_wire(id)));
                Ok(())
            }
            Edit::PinPartModels { models } => {
                self.post(AppEvent::PinPartModels(
                    models.map(|ids| ids.into_iter().map(ModelId::from_wire).collect()),
                ));
                Ok(())
            }
        }
    }

    fn setup_index(&self, id: usize) -> Result<usize, String> {
        self.controller
            .state()
            .session()
            .find_setup_by_id(SetupId::from_wire(id))
            .map(|(index, _)| index)
            .ok_or_else(|| format!("No setup has the id {id}"))
    }

    fn post(&mut self, event: AppEvent) {
        self.controller.events_mut().push(event);
    }

    fn apply_edit(&mut self, command: Command) -> Result<(), String> {
        let _effects = self
            .controller
            .apply(command)
            .map_err(|error| error.to_string())?;
        self.controller.state_mut().gui.mark_edited();
        Ok(())
    }
}
