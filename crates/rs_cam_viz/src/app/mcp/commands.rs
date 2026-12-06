//! The MCP command route (WP4): wire request in, `Command` out, one
//! reply.
//!
//! `app/mcp.rs` holds ONE dispatch arm for every registry `Command` row
//! the wire reaches. That arm calls the three steps in this module:
//!
//! 1. [`RsCamApp::mcp_before_core`] puts the operator's screen on the
//!    object the command is about. It runs BEFORE the mutation, as the
//!    per-row arms did, so a refused request leaves the same view a
//!    refused request left before.
//! 2. [`RsCamApp::core_command_for`] turns the `rs_cam_mcp` parameter
//!    struct into the row's core `*Args` payload and reads the evidence
//!    the reply needs from before the mutation. A conversion that cannot
//!    build a command answers with the refusal itself.
//! 3. [`RsCamApp::describe_core`] builds the reply and the view writes
//!    that belong after the mutation.
//!
//! The toast is the fourth step and it stands apart:
//! [`RsCamApp::core_toast_for`] reads it off the REQUEST, before the
//! conversion, so a request the conversion refuses still toasts. The
//! per-row arms worked that way too, and a toast built in the describe
//! step would be silent on every conversion refusal — the Suggest door's
//! refusal of a Scallop on a flat end mill among them (UX-R03-003).
//!
//! Both matches are exhaustive and name no wildcard, so a new registry
//! row does not compile until it has an arm here.
//!
//! **The conversion runs on the GUI thread, not on the wire.** Twenty of
//! these rows read the session to build their payload — the heights patch
//! reads the current heights, the spindle policy reads the current post
//! block, the two library rows read a catalog, the import reads a file —
//! and the MCP server thread holds no session. Moving the parse to that
//! thread would also reorder every refusal, because a handler validates
//! the index before it parses the value.

use std::path::{Path, PathBuf};

use rs_cam_core::compute::config::{
    BoundaryConfig, BoundaryContainment, BoundarySource, DressupConfig, HeightMode,
};
use rs_cam_core::compute::tool_config::ToolId;
use rs_cam_core::compute::transform::{FaceUp, ZRotation};
use rs_cam_core::session::{
    AddAlignmentPinArgs, AddBoreFromDrillArgs, AddModelArgs, AddSetupArgs, AddToolArgs,
    AddToolpathArgs, Command, CommandId, Effects, MoveToolpathToSetupArgs, RemoveAlignmentPinArgs,
    RemoveToolArgs, RemoveToolpathArgs, ReorderToolpathArgs, SaveProjectArgs, SessionError,
    SetBoundaryConfigArgs, SetDressupConfigArgs, SetDressupFieldArgs, SetMachineArgs,
    SetMachineKinematicsArgs, SetPostConfigArgs, SetRestAnalysisConfigArgs, SetSetupFaceArgs,
    SetSetupRotationArgs, SetSimulationResolutionArgs, SetStockConfigArgs, SetStockSourceArgs,
    SetToolParamArgs, SetToolpathEnabledArgs, SetToolpathHeightsArgs, SetToolpathModelArgs,
    SetToolpathParamArgs, SetToolpathToolArgs,
};

use rs_cam_mcp::server::{
    BuiltTool, build_tool_config, coerce_json_container_string, json_str, text,
};

use crate::app::RsCamApp;
use crate::mcp_bridge::{CoreRequest, McpOutcome};
use crate::state::selection::Selection;
use crate::ui::AppEvent;
use crate::ui_command::UiCommand;

use super::RestAnalysisDials;

mod drawing;
pub(super) mod floor;
mod import;
mod obstacles;
mod selection;
mod stock_changes;
pub(crate) use drawing::drawing_ledger_json;
pub(crate) use import::model_import_json;
pub(crate) use obstacles::obstacle_json;
pub(crate) use selection::item_counts_json;
// R-E: the GUI/MCP hole row parity test (`ui::properties::tests`) reads the
// two reply builders.
#[cfg(test)]
pub(crate) use selection::{list_model_items_reply, selection_status_reply};
pub(crate) use stock_changes::stock_change_json;

/// What one command carries from before the mutation into its reply.
///
/// Every field is read BEFORE the mutation runs, because the mutation
/// moves what the reply describes: a removal re-keys every index above
/// it, a rename replaces the name a toast quotes, and a stock write
/// replaces the flag the reply reports as `auto_from_model_was`.
#[derive(Default)]
pub(crate) struct CoreBefore {
    /// The project diagnostics before the mutation. `mcp_mutation_result`
    /// subtracts these from the diagnostics after it.
    diagnostics: Vec<serde_json::Value>,
    /// The parameter name a refusal names, or `None` when the row's
    /// refusal names no field.
    field: Option<String>,
    /// The index the request named. A row whose request carries no index
    /// leaves this `None` and never reads it.
    index: Option<usize>,
    /// The id of the toolpath at [`Self::index`], read before the
    /// mutation. A removal re-keys the index, so it cannot be read after.
    toolpath_id: Option<crate::state::toolpath::ToolpathId>,
    /// A name a toast or a summary quotes.
    display_name: Option<String>,
    /// A count read before the mutation.
    count: Option<usize>,
    /// A number the reply reports as a "from" value.
    number: Option<f64>,
    /// The row-specific evidence the reply reports: the request's own
    /// echoed fields, and anything the mutation overwrites.
    extra: serde_json::Value,
}

impl CoreBefore {
    fn new(diagnostics: Vec<serde_json::Value>) -> Self {
        Self {
            diagnostics,
            ..Self::default()
        }
    }

    /// The index the request named.
    ///
    /// Only an arm whose own row carries an index calls this; a row that
    /// names none never reads the value.
    fn index(&self) -> usize {
        self.index.unwrap_or_default()
    }

    /// The name a toast or a summary quotes, or the empty string when
    /// the row quotes none.
    fn display_name(&self) -> String {
        self.display_name.clone().unwrap_or_default()
    }

    /// One field of [`Self::extra`], or `Null` when the row wrote none.
    fn extra(&self, key: &str) -> serde_json::Value {
        self.extra
            .get(key)
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    }

    /// One field of [`Self::extra`] as a number, or `0.0` when the row
    /// wrote none. Only an arm whose own row wrote the field reads it.
    fn extra_f64(&self, key: &str) -> f64 {
        self.extra
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or_default()
    }

    /// One field of [`Self::extra`] as text, or the empty string.
    fn extra_str(&self, key: &str) -> String {
        self.extra
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }
}

/// What the conversion produced.
pub(crate) enum CorePlan {
    /// Apply this command, then describe it with this evidence.
    Apply(Command, Box<CoreBefore>),
    /// The surface answered without a mutation: a refusal, or a value the
    /// session already carries. The reply states its own outcome.
    Answered(CoreReply),
}

/// The describe step's answer, and the answer of a plan that applies
/// nothing: a reply that states its outcome (F207).
pub(crate) type CoreReply = crate::mcp_bridge::McpReply;

impl RsCamApp {
    /// Put the operator's screen on the object the command is about.
    ///
    /// Runs before the mutation, as every per-row arm did. A refused
    /// request therefore leaves the same view it left before WP4.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "dispatch: the rest go to one handler or message (named: CoreRequest::SetStockConfig, CoreRequest::AddStockChange, CoreRequest::EditStockChange, CoreRequest::MoveStockChange and 10 more)"
    )]
    pub(crate) fn mcp_before_core(&mut self, request: &CoreRequest) {
        // SHL-02: the workspace an MCP mutation moves the view to is a
        // column of the `declare_core_requests!` table, not an arm here.
        // The enum is generated from that table, so a new command cannot
        // reach this function without answering the question.
        if let Some(workspace) = request.workspace_after() {
            self.controller
                .events_mut()
                .push(AppEvent::Ui(UiCommand::SwitchWorkspace(workspace)));
        }

        // What is left is the five rows that ALSO highlight a field or
        // select a row. Each reads the session, so each is a body.
        match request {
            CoreRequest::SetStockConfig(_) => {
                self.mcp_highlight("stock_dimensions".to_owned());
            }
            CoreRequest::AddStockChange(rs_cam_mcp::server::AddStockChangeParam {
                setup_index,
                ..
            })
            | CoreRequest::EditStockChange(rs_cam_mcp::server::EditStockChangeParam {
                setup_index,
                ..
            })
            | CoreRequest::MoveStockChange(rs_cam_mcp::server::MoveStockChangeParam {
                setup_index,
                ..
            })
            | CoreRequest::RemoveStockChange(rs_cam_mcp::server::RemoveStockChangeParam {
                setup_index,
                ..
            })
            | CoreRequest::AddObstacle(rs_cam_mcp::server::AddObstacleParam {
                setup_index, ..
            })
            | CoreRequest::EditObstacle(rs_cam_mcp::server::EditObstacleParam {
                setup_index,
                ..
            })
            | CoreRequest::RemoveObstacle(rs_cam_mcp::server::RemoveObstacleParam {
                setup_index,
                ..
            }) => {
                // The setup panel shows the stock-change list, so the
                // operator sees the edit land.
                let setup_id = self
                    .controller
                    .state()
                    .session()
                    .list_setups()
                    .get(*setup_index)
                    .map(|s| s.id);
                if let Some(setup_id) = setup_id {
                    self.controller.set_focus(Selection::Setup(setup_id));
                }
            }
            CoreRequest::SetToolpathParam(p) => {
                let tp_id = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(p.index)
                    .map(|tc| tc.id);
                if let Some(tp_id) = tp_id {
                    self.mcp_highlight(format!("toolpath_{tp_id}_{}", p.param));
                    self.controller.set_focus(Selection::Toolpath(tp_id));
                }
            }
            CoreRequest::SetToolParam(p) => {
                // The tool panel is not a workspace of its own, so this
                // row's table column is `None` and only the selection
                // moves.
                let tools = self.controller.state().session().list_tools();
                let tool_id = tools.get(p.index).map(|t| t.id);
                if let Some(tool_id) = tool_id {
                    self.mcp_highlight(format!("tool_{tool_id}_{}", p.param.token()));
                    self.controller.set_focus(Selection::Tool(tool_id));
                }
            }
            CoreRequest::SetToolpathTool(p) => self.select_toolpath_for_mcp(p.index),
            CoreRequest::SetToolpathModel(p) => self.select_toolpath_for_mcp(p.index),
            CoreRequest::EditToolpathSelection(p) => self.select_toolpath_for_mcp(p.index),
            CoreRequest::AddBoreFromDrill(p) => self.select_toolpath_for_mcp(p.index),
            // P4.9: the model panel shows the ledger the edit writes.
            CoreRequest::EditModelDrawing(p)
                if self
                    .controller
                    .state()
                    .session()
                    .models()
                    .iter()
                    .any(|m| m.id.raw() == p.model_id) =>
            {
                self.controller
                    .set_focus(Selection::Model(rs_cam_core::ids::ModelId::from_wire(
                        p.model_id,
                    )));
            }
            _ => {}
        }
    }

    /// Mark one GUI field as just-changed by MCP, so the panel can flash it.
    fn mcp_highlight(&mut self, key: String) {
        self.controller
            .state_mut()
            .gui
            .mcp_highlights
            .insert(key, std::time::Instant::now());
    }
}

impl RsCamApp {
    /// Turn one wire request into the command it runs.
    ///
    /// The conversion parses the wire's own vocabulary, validates what
    /// the wire alone can validate, and reads the evidence the reply
    /// needs from before the mutation. A request it cannot turn into a
    /// command answers with its own refusal, in the words the operator
    /// reads today.
    pub(crate) fn core_command_for(&mut self, request: CoreRequest) -> CorePlan {
        let mut before = CoreBefore::new(self.mcp_diagnostic_snapshot());
        match request {
            CoreRequest::AddAlignmentPin(p) => {
                before.count = Some(
                    self.controller
                        .state()
                        .session()
                        .stock_config()
                        .alignment_pins
                        .len(),
                );
                before.extra = serde_json::json!({
                    "x": p.x,
                    "y": p.y,
                    "diameter": p.diameter,
                });
                CorePlan::Apply(
                    Command::AddAlignmentPin(AddAlignmentPinArgs {
                        x: p.x,
                        y: p.y,
                        diameter: p.diameter,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::AddStockChange(p) => self.plan_add_stock_change(&p, before),
            CoreRequest::EditStockChange(p) => self.plan_edit_stock_change(&p, before),
            CoreRequest::MoveStockChange(p) => self.plan_move_stock_change(&p, before),
            CoreRequest::RemoveStockChange(p) => self.plan_remove_stock_change(&p, before),
            CoreRequest::AddObstacle(p) => self.plan_add_obstacle(&p, before),
            CoreRequest::EditObstacle(p) => self.plan_edit_obstacle(&p, before),
            CoreRequest::RemoveObstacle(p) => self.plan_remove_obstacle(&p, before),
            CoreRequest::EditToolpathSelection(p) => self.plan_edit_selection(p, before),
            CoreRequest::EditModelDrawing(p) => drawing::plan_edit_model_drawing(p, before),
            CoreRequest::RemoveAlignmentPin(p) => {
                before.index = Some(p.index);
                CorePlan::Apply(
                    Command::RemoveAlignmentPin(RemoveAlignmentPinArgs { index: p.index }),
                    Box::new(before),
                )
            }
            CoreRequest::SetAlignmentPins(request) => {
                self.plan_set_alignment_pins(&request, before)
            }
            CoreRequest::ImportModel(p) => {
                let (model, ext) = match import::import_request_model(&p) {
                    Ok(imported) => imported,
                    Err(reply) => return CorePlan::Answered(reply),
                };
                // The extension is the reply's `kind` when the import
                // reports none, as it always was.
                before.extra = serde_json::json!({ "ext": ext });
                CorePlan::Apply(
                    Command::AddModel(AddModelArgs {
                        model: Box::new(model),
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetModelImportOptions(p) => {
                match import::model_import_options_args(self.controller.state().session(), &p) {
                    Ok(args) => {
                        before.index = Some(args.model_id.raw());
                        CorePlan::Apply(Command::AdoptModelGeometry(args), Box::new(before))
                    }
                    Err(reply) => CorePlan::Answered(reply),
                }
            }
            CoreRequest::AddSetup(p) => CorePlan::Apply(
                Command::AddSetup(AddSetupArgs {
                    name: p.name,
                    face_up: FaceUp::default(),
                }),
                Box::new(before),
            ),
            CoreRequest::SetSetupFace(p) => {
                let setups = self.controller.state().session().list_setups();
                if setups.get(p.setup_index).is_none() {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Setup index {} not found", p.setup_index),
                        None,
                    ));
                }
                let face = FaceUp::from(p.face_up);
                before.index = Some(p.setup_index);
                before.extra = serde_json::json!({ "face_up": p.face_up.token() });
                CorePlan::Apply(
                    Command::SetSetupFace(SetSetupFaceArgs {
                        setup_index: p.setup_index,
                        face_up: face,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetSetupRotation(p) => {
                let setups = self.controller.state().session().list_setups();
                if setups.get(p.setup_index).is_none() {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Setup index {} not found", p.setup_index),
                        None,
                    ));
                }
                // CLI-09: the wire type is the four-variant enum, so the
                // token is already legal by the time it arrives. The hand
                // parse that used to live here is gone.
                let rotation = ZRotation::from(p.z_rotation);
                before.index = Some(p.setup_index);
                before.extra = serde_json::json!({ "z_rotation": rotation.label() });
                CorePlan::Apply(
                    Command::SetSetupRotation(SetSetupRotationArgs {
                        setup_index: p.setup_index,
                        z_rotation: rotation,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::MoveToolpathToSetup(p) => {
                let session = self.controller.state().session();
                if session.toolpath_configs().get(p.toolpath_index).is_none() {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Toolpath index {} not found", p.toolpath_index),
                        None,
                    ));
                }
                if session.list_setups().get(p.target_setup_index).is_none() {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Setup index {} not found", p.target_setup_index),
                        None,
                    ));
                }
                before.index = Some(p.toolpath_index);
                before.extra = serde_json::json!({
                    "toolpath_index": p.toolpath_index,
                    "target_setup_index": p.target_setup_index,
                });
                CorePlan::Apply(
                    // No position argument on this tool, so it appends —
                    // the behaviour it has always had.
                    Command::MoveToolpathToSetup(MoveToolpathToSetupArgs {
                        toolpath_index: p.toolpath_index,
                        target_setup_index: p.target_setup_index,
                        target_position: None,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SaveProject(p) => {
                // F072: the session holds the only post config, so the
                // save writes the session as it is. WP17: the conversion
                // reads; it does not write.
                before.display_name = Some(p.path.clone());
                CorePlan::Apply(
                    Command::SaveProject(SaveProjectArgs {
                        path: PathBuf::from(p.path),
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetToolpathParam(p) => {
                // A client that stringifies an array argument would
                // otherwise be met with `invalid type: string
                // "[[2.5,2.5],...]", expected a sequence` (measured
                // 2026-08-19 on a drill `holes` list). The declared schema
                // is the primary fix; this is the fallback.
                let value = coerce_json_container_string(p.value);
                before.index = Some(p.index);
                before.field = Some(p.param.clone());
                before.display_name = Some(p.param.clone());
                CorePlan::Apply(
                    Command::SetToolpathParam(SetToolpathParamArgs {
                        index: p.index,
                        param: p.param,
                        value,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetToolParam(p) => {
                let value = coerce_json_container_string(p.value);
                // F118: the wire key is a `ToolParamKeyParam`; the row
                // carries its core token.
                let param = p.param.token();
                before.index = Some(p.index);
                before.field = Some(param.to_owned());
                before.display_name = Some(param.to_owned());
                CorePlan::Apply(
                    Command::SetToolParam(SetToolParamArgs {
                        index: p.index,
                        param: param.to_owned(),
                        value,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetToolpathTool(p) => {
                before.index = Some(p.index);
                before.count = Some(p.tool_id);
                CorePlan::Apply(
                    Command::SetToolpathTool(SetToolpathToolArgs {
                        index: p.index,
                        tool_id: ToolId::from_wire(p.tool_id),
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetToolpathModel(p) => {
                before.index = Some(p.index);
                before.count = Some(p.model_id);
                CorePlan::Apply(
                    Command::SetToolpathModel(SetToolpathModelArgs {
                        index: p.index,
                        model_id: rs_cam_core::ids::ModelId::from_wire(p.model_id),
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetToolpathHeights(p) => {
                let Some(mut heights) = self
                    .controller
                    .state()
                    .session()
                    .toolpath_config_at(p.index)
                    .map(|tc| tc.heights.clone())
                else {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: toolpath index {} not found", p.index),
                        None,
                    ));
                };
                if let Some(v) = p.clearance_z {
                    heights.clearance_z = HeightMode::Manual(v);
                }
                if let Some(v) = p.retract_z {
                    heights.retract_z = HeightMode::Manual(v);
                }
                if let Some(v) = p.feed_z {
                    heights.feed_z = HeightMode::Manual(v);
                }
                if let Some(v) = p.top_z {
                    heights.top_z = HeightMode::Manual(v);
                }
                if let Some(v) = p.bottom_z {
                    heights.bottom_z = HeightMode::Manual(v);
                }
                before.index = Some(p.index);
                before.extra = serde_json::json!({
                    "index": p.index,
                    "clearance_z": p.clearance_z,
                    "retract_z": p.retract_z,
                    "feed_z": p.feed_z,
                    "top_z": p.top_z,
                    "bottom_z": p.bottom_z,
                });
                CorePlan::Apply(
                    Command::SetToolpathHeights(SetToolpathHeightsArgs {
                        index: p.index,
                        heights,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetToolpathFloor(p) => {
                before.index = Some(p.index);
                before.extra = serde_json::json!({
                    "index": p.index,
                    "floor": rs_cam_core::compute::floor::Floor::from(p.floor.clone()),
                });
                CorePlan::Apply(
                    Command::SetToolpathFloor(floor::floor_args(&p)),
                    Box::new(before),
                )
            }
            CoreRequest::AddToolpath(p) => self.core_add_toolpath(p, before),
            CoreRequest::AddGeodesicBodyAndEdges(p) => self.core_add_geodesic_pair(&p, before),
            CoreRequest::AddBoreFromDrill(p) => {
                // The id pairs with the index (W13b): the core row refuses
                // an index that names another toolpath.
                let Some(drill_id) = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(p.index)
                    .map(|tc| tc.id)
                else {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Toolpath index {} not found", p.index),
                        Some("index"),
                    ));
                };
                before.index = Some(p.index);
                before.toolpath_id = Some(drill_id);
                CorePlan::Apply(
                    Command::AddBoreFromDrill(AddBoreFromDrillArgs {
                        index: p.index,
                        drill_id,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::RemoveToolpath(p) => {
                // The id must be read before the removal: it re-keys every
                // index above the removed one.
                before.toolpath_id = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(p.index)
                    .map(|tc| tc.id);
                before.index = Some(p.index);
                CorePlan::Apply(
                    Command::RemoveToolpath(RemoveToolpathArgs { index: p.index }),
                    Box::new(before),
                )
            }
            CoreRequest::AddTool(p) => self.core_add_tool(&p, before),
            CoreRequest::AddToolFromLibrary(p) => self.core_add_tool_from_library(&p, before),
            CoreRequest::RemoveTool(p) => {
                before.index = Some(p.index);
                CorePlan::Apply(
                    Command::RemoveTool(RemoveToolArgs { index: p.index }),
                    Box::new(before),
                )
            }
            CoreRequest::SetStockConfig(p) => self.core_set_stock_config(&p, before),
            CoreRequest::SetStockSource(p) => {
                // W5 item (b): the schema owns the token list, so an unknown
                // token never reaches this arm. The hand parser and its
                // runtime refusal are gone.
                let parsed = rs_cam_core::compute::config::StockSource::from(p.source);
                before.index = Some(p.index);
                // The CORE enum serialises here, so one owner writes the
                // token the wire echoes.
                before.extra = serde_json::json!({ "stock_source": parsed });
                CorePlan::Apply(
                    Command::SetStockSource(SetStockSourceArgs {
                        index: p.index,
                        source: parsed,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetMachineKinematics(p) => self.core_set_machine_kinematics(&p, before),
            CoreRequest::SetMachineHead(p) => self.core_set_machine_head(&p, before),
            CoreRequest::SetToolpathShoe(p) => {
                use rs_cam_core::machine::head::ShoeSetting;
                use rs_cam_mcp::server::ShoeModeParam;
                let shoe = match (p.mode, p.gap_mm) {
                    (ShoeModeParam::Gap, Some(gap_mm)) => ShoeSetting::Gap { gap_mm },
                    (ShoeModeParam::Gap, None) => {
                        return CorePlan::Answered(CoreReply::error_document(
                            "mode `gap` needs `gap_mm`",
                        ));
                    }
                    (_, Some(_)) => {
                        return CorePlan::Answered(CoreReply::error_document(
                            "`gap_mm` is only for mode `gap`",
                        ));
                    }
                    (ShoeModeParam::Auto, None) => ShoeSetting::Auto,
                    (ShoeModeParam::Raised, None) => ShoeSetting::Raised,
                    (ShoeModeParam::Off, None) => ShoeSetting::Off,
                };
                before.index = Some(p.index);
                before.extra = serde_json::to_value(shoe).unwrap_or_default();
                CorePlan::Apply(
                    Command::SetToolpathShoe(rs_cam_core::session::SetToolpathShoeArgs {
                        index: p.index,
                        shoe,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::ImportMachineSettings(p) => self.core_import_machine_settings(&p, before),
            CoreRequest::LoadMachineFromLibrary(p) => {
                let profile = match rs_cam_core::io::machine_library::load(&p.name) {
                    Ok(profile) => profile,
                    Err(e) => {
                        return CorePlan::Answered(CoreReply::error_document(format!(
                            "could not load machine '{}' from the library: {e}",
                            p.name
                        )));
                    }
                };
                before.display_name = Some(profile.name.clone());
                before.extra = serde_json::json!({ "imported": p.name });
                CorePlan::Apply(
                    Command::SetMachine(SetMachineArgs {
                        machine: Box::new(profile),
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetSpindleStrategy(p) => {
                // Feeds contract P21b: the strategy token and the RPM
                // ceiling are two flat keys of the post block.
                let kind = rs_cam_core::feeds::SpindleStrategyKind::from(p.strategy);
                let session = self.controller.state().session();
                let current = session.post_config();
                if current.spindle_strategy == kind && current.spindle_rpm_ceiling == p.rpm_ceiling
                {
                    let strategy = p.strategy.token();
                    return CorePlan::Answered(CoreReply::succeeded(self.mcp_mutation_result(
                        format!("Spindle policy already set to '{strategy}'; no change."),
                        serde_json::json!({
                            "spindle_strategy": strategy,
                            "rpm_ceiling": p.rpm_ceiling,
                            "changed": false,
                        }),
                        Vec::new(),
                        &before.diagnostics,
                    )));
                }
                let mut post = current.clone();
                post.spindle_strategy = kind;
                post.spindle_rpm_ceiling = p.rpm_ceiling;
                let warning = post.rpm_ceiling_above_spindle(session.machine());
                before.display_name = Some(p.strategy.token().to_owned());
                before.extra = serde_json::json!({
                    "spindle_strategy": p.strategy.token(),
                    "rpm_ceiling": p.rpm_ceiling,
                    "warning": warning,
                });
                CorePlan::Apply(
                    Command::SetPostConfig(SetPostConfigArgs {
                        post: Box::new(post),
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetBoundaryConfig(p) => self.core_set_boundary_config(&p, before),
            CoreRequest::SetRestAnalysisConfig(p) => self.core_set_rest_analysis_config(&p, before),
            CoreRequest::SetDressupConfig(p) => {
                let dressups: DressupConfig = match serde_json::from_value(p.dressup) {
                    Ok(dc) => dc,
                    Err(e) => {
                        return CorePlan::Answered(CoreReply::refused(
                            &format!("Error: Invalid dressup config: {e}"),
                            None,
                        ));
                    }
                };
                before.index = Some(p.index);
                CorePlan::Apply(
                    Command::SetDressupConfig(SetDressupConfigArgs {
                        index: p.index,
                        dressups: Box::new(dressups),
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetDressupField(p) => {
                before.index = Some(p.index);
                before.field = Some(p.key.clone());
                before.display_name = Some(p.key.clone());
                CorePlan::Apply(
                    Command::SetDressupField(SetDressupFieldArgs {
                        index: p.index,
                        key: p.key,
                        value: p.value,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::ReorderToolpath(p) => {
                before.index = Some(p.from_index);
                before.extra = serde_json::json!({ "to_index": p.to_index });
                CorePlan::Apply(
                    Command::ReorderToolpath(ReorderToolpathArgs {
                        from_index: p.from_index,
                        to_index: p.to_index,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetToolpathEnabled(p) => {
                before.index = Some(p.index);
                before.extra = serde_json::json!({ "enabled": p.enabled });
                CorePlan::Apply(
                    Command::SetToolpathEnabled(SetToolpathEnabledArgs {
                        index: p.index,
                        enabled: p.enabled,
                    }),
                    Box::new(before),
                )
            }
            CoreRequest::SetSimulationResolution(p) => CorePlan::Apply(
                Command::SetSimulationResolution(SetSimulationResolutionArgs {
                    resolution: p.resolution_mm.map_or(
                        rs_cam_core::session::SimulationResolution::Auto,
                        rs_cam_core::session::SimulationResolution::Fixed,
                    ),
                }),
                Box::new(before),
            ),
            CoreRequest::SetFeedModulation(p) => CorePlan::Apply(
                Command::SetFeedModulation(rs_cam_core::session::SetFeedModulationArgs {
                    switch: p.mode.into(),
                }),
                Box::new(before),
            ),
        }
    }
}

impl RsCamApp {
    /// Build the `add_toolpath` command.
    ///
    /// The operation's defaults come from the one canonical Suggest call
    /// (Roadmap F.5), the depths from the stock (Roadmap B.1-B.3) and the
    /// boundary from the model (Roadmap B.7), exactly as before WP4.
    fn core_add_toolpath(
        &mut self,
        p: rs_cam_mcp::server::AddToolpathParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        let op_type = rs_cam_core::compute::catalog::OperationType::from(p.operation_type);

        let session = self.controller.state().session();
        let tools = session.list_tools();
        // R2: no `tool_index` takes the first tool that the op accepts; with
        // none, the op has no tool.
        let tool = match p.tool_index {
            None => rs_cam_core::session::ToolChoice::FirstFitting,
            Some(tool_index) => match tools.get(tool_index) {
                Some(info) => rs_cam_core::session::ToolChoice::Exact(info.id),
                None => {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Tool index {tool_index} not found"),
                        None,
                    ));
                }
            },
        };
        // Q7: a stated model is exact (P2.4); no model takes the core rule.
        let model = match p.model_id {
            Some(id) => {
                rs_cam_core::session::ModelChoice::Exact(rs_cam_core::ids::ModelId::from_wire(id))
            }
            None => rs_cam_core::session::ModelChoice::Rule { selected: None },
        };

        let label = op_type.label();
        let tp_name = p.name.unwrap_or_else(|| label.to_owned());
        // S11 parity: THE draft door of core (`ProjectSession::draft_toolpath`),
        // which the GUI and the CLI job share: the registry op, the stock
        // defaults, Suggest, `DressupConfig::for_op` and the 3D boundary.
        // With no feeds data (ruling R1) the op has no feeds; it refuses to
        // generate until they are set, and the reply names that.
        let mut request = rs_cam_core::session::DraftRequest::new(op_type, p.setup_index, tp_name);
        request.tool = tool;
        request.model = model;
        let draft = match session.draft_toolpath(request) {
            Ok(draft) => draft,
            Err(e) => {
                return CorePlan::Answered(CoreReply::refused(
                    &format!("Cannot add toolpath: {e}"),
                    None,
                ));
            }
        };
        let no_tool = draft.no_tool;
        let feeds_refusal = draft.feeds_refusal;
        let unset = draft.config.operation.unset_fields();
        let config = draft.config;

        before.extra = serde_json::json!({
            "operation": label,
            "feeds_refusal": feeds_refusal,
            // R2: the no-tool state, or null when the op has a tool.
            "no_tool": no_tool,
            // S11: the fields that are not set (the floor, a depth, the
            // feeds); generation refuses until they are set.
            "unset": unset,
        });
        CorePlan::Apply(
            Command::AddToolpath(AddToolpathArgs {
                setup_index: p.setup_index,
                config: Box::new(config),
            }),
            Box::new(before),
        )
    }

    /// Step 7.8: build the `add_geodesic_body_and_edges` command from THE
    /// core draft of the pair (`draft_geodesic_pair`), as the GUI action
    /// does. The tool and model arguments mean what they mean on
    /// `add_toolpath`.
    fn core_add_geodesic_pair(
        &mut self,
        p: &rs_cam_mcp::server::AddGeodesicBodyAndEdgesParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        let session = self.controller.state().session();
        let tools = session.list_tools();
        let tool_at = |index: usize| tools.get(index).map(|info| info.id);
        let tool = match p.tool_index {
            None => rs_cam_core::session::ToolChoice::FirstFitting,
            Some(i) => match tool_at(i) {
                Some(id) => rs_cam_core::session::ToolChoice::Exact(id),
                None => {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Tool index {i} not found"),
                        Some("tool_index"),
                    ));
                }
            },
        };
        let edge_tool = match p.edge_tool_index {
            None => None,
            Some(i) => match tool_at(i) {
                Some(id) => Some(id),
                None => {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: Tool index {i} not found"),
                        Some("edge_tool_index"),
                    ));
                }
            },
        };
        let model = match p.model_id {
            Some(id) => {
                rs_cam_core::session::ModelChoice::Exact(rs_cam_core::ids::ModelId::from_wire(id))
            }
            None => rs_cam_core::session::ModelChoice::Rule { selected: None },
        };
        let request = rs_cam_core::session::GeodesicPairRequest {
            setup_index: p.setup_index,
            tool,
            model,
            edges: p.edges.unwrap_or(true),
            edge_tool,
        };
        let draft = match session.draft_geodesic_pair(request) {
            Ok(draft) => draft,
            Err(e) => {
                return CorePlan::Answered(CoreReply::refused(
                    &format!("Cannot add toolpath: {e}"),
                    None,
                ));
            }
        };
        let drafts: Vec<&rs_cam_core::session::ToolpathDraft> = std::iter::once(&draft.body)
            .chain(draft.edges.as_ref())
            .collect();
        before.extra = serde_json::json!({
            "edges": draft.edges.is_some(),
            "no_tool": drafts.iter().find_map(|d| d.no_tool.clone()),
            "feeds_refusal": drafts.iter().find_map(|d| d.feeds_refusal.clone()),
        });
        CorePlan::Apply(
            Command::AddGeodesicBodyAndEdges(rs_cam_core::session::AddGeodesicBodyAndEdgesArgs {
                setup_index: p.setup_index,
                body: Box::new(draft.body.config),
                edges: draft.edges.map(|edge| Box::new(edge.config)),
            }),
            Box::new(before),
        )
    }

    /// Build the `add_tool` command.
    ///
    /// [`build_tool_config`] refuses when the geometry that defines the
    /// tool type is missing, and names every field it defaulted. The tool
    /// NUMBER is allocated against the numbers the project already holds:
    /// an M6 tool change only re-triggers on a CHANGE of number, so two
    /// tools sharing one collapse into a single change on export.
    fn core_add_tool(
        &mut self,
        spec: &rs_cam_mcp::server::AddToolParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        let BuiltTool {
            mut config,
            defaulted,
        } = match build_tool_config(spec) {
            Ok(built) => built,
            Err(e) => return CorePlan::Answered(CoreReply::refused(&format!("Error: {e}"), None)),
        };

        let taken: Vec<u32> = self
            .controller
            .state()
            .session()
            .tools()
            .iter()
            .map(|t| t.tool_number)
            .collect();
        let (tool_number, conflict) = match spec.tool_number {
            Some(n) => (n, taken.contains(&n)),
            None => (
                taken.iter().copied().max().unwrap_or(0).saturating_add(1),
                false,
            ),
        };
        config.tool_number = tool_number;

        before.display_name = Some(spec.name.clone());
        before.extra = serde_json::json!({
            "tool_type": rs_cam_core::compute::tool_config::ToolType::from(spec.tool_type)
                .serde_token(),
            "diameter": spec.diameter,
            "tool_number": tool_number,
            "tool_number_conflict": conflict,
            "defaulted": defaulted,
        });
        CorePlan::Apply(
            Command::AddTool(AddToolArgs {
                tool: Box::new(config),
            }),
            Box::new(before),
        )
    }

    /// Build the `add_tool_from_library` command.
    ///
    /// The catalog READ belongs to this surface; by the time the command
    /// reaches core it carries a finished tool, like `add_tool`.
    fn core_add_tool_from_library(
        &mut self,
        p: &rs_cam_mcp::server::AddToolFromLibraryParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        use rs_cam_core::io::tool_library;
        let cat = match tool_library::load_library(&p.catalog) {
            Ok(c) => c,
            Err(e) => return CorePlan::Answered(CoreReply::refused(&format!("Error: {e}"), None)),
        };
        let Some(mut tool) = cat.tools.get(p.index).cloned() else {
            return CorePlan::Answered(CoreReply::refused(
                &format!(
                    "Error: catalog '{}' has no tool at index {} (has {} tools)",
                    p.catalog,
                    p.index,
                    cat.tools.len()
                ),
                None,
            ));
        };
        let name = tool.name.clone();
        tool.id = ToolId::placeholder(); // session reassigns on insert

        // Catalogs number their tools independently, so importing from
        // two of them (or twice from one) lands duplicate `tool_number`s
        // in the project — and an M6 tool change only re-triggers on a
        // CHANGE of number, so duplicates silently collapse the changes
        // on export. Reallocate on collision and say so.
        let taken: Vec<u32> = self
            .controller
            .state()
            .session()
            .tools()
            .iter()
            .map(|t| t.tool_number)
            .collect();
        let catalog_tool_number = tool.tool_number;
        let renumbered = catalog_tool_number == 0 || taken.contains(&catalog_tool_number);
        if renumbered {
            tool.tool_number = taken.iter().copied().max().unwrap_or(0).saturating_add(1);
        }
        let tool_number = tool.tool_number;
        let renumbered_from = if renumbered {
            serde_json::json!(catalog_tool_number)
        } else {
            serde_json::Value::Null
        };

        before.display_name = Some(name.clone());
        before.index = Some(p.index);
        before.extra = serde_json::json!({
            "name": name,
            "source_catalog": p.catalog.clone(),
            "source_index": p.index,
            "tool_number": tool_number,
            "tool_number_renumbered_from": renumbered_from,
            "renumbered": renumbered,
            "catalog_tool_number": catalog_tool_number,
        });
        CorePlan::Apply(
            Command::AddToolFromLibrary(AddToolArgs {
                tool: Box::new(tool),
            }),
            Box::new(before),
        )
    }
}

impl RsCamApp {
    /// Build the `set_stock_config` command from an all-optional patch.
    ///
    /// F118: the wire struct converts to the core
    /// [`rs_cam_core::compute::stock_config::StockConfigPatch`], and the
    /// patch merges onto the current stock. The patch owns the auto-fit
    /// rule (gap 2, 2026-08-19 run log: an explicit dimension clears
    /// `auto_from_model`), so the CLI job and this tool give the same
    /// stock. The core door checks the domain of the result
    /// (`StockConfig::validate`); this surface adds no second check.
    ///
    /// The material resolves BEFORE anything is written: a half-applied
    /// stock config is worse than a refusal.
    fn core_set_stock_config(
        &mut self,
        spec: &rs_cam_mcp::server::SetStockConfigParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        let patch =
            match rs_cam_core::compute::stock_config::StockConfigPatch::try_from(spec.clone()) {
                Ok(patch) => patch,
                Err(e) => {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!("Error: {e}"),
                        Some("material"),
                    ));
                }
            };
        let mut stock = self.controller.state().session().stock_config().clone();
        let report = patch.apply_to(&mut stock);

        before.extra = serde_json::json!({
            "auto_from_model": report.auto_from_model,
            "auto_from_model_was": report.auto_from_model_was,
            "fields_set": report.geometry_set,
        });
        CorePlan::Apply(
            Command::SetStockConfig(SetStockConfigArgs {
                stock: Box::new(stock),
            }),
            Box::new(before),
        )
    }

    /// Build the `set_machine_kinematics` command.
    ///
    /// Sibling of [`Self::core_import_machine_settings`]: same target,
    /// same library-link break, typed arguments instead of a `$$` paste.
    /// The merge of a partial per-axis triple onto the machine's current
    /// limits belongs here, on the surface that reports the refusal.
    fn core_set_machine_kinematics(
        &mut self,
        spec: &rs_cam_mcp::server::SetMachineKinematicsParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        let mut kin = self
            .controller
            .state()
            .session()
            .machine()
            .effective_kinematics();
        let had_per_axis = kin.acceleration_xyz_mm_s2.is_some();
        let had_per_axis_rate = kin.max_rate_xyz_mm_min.is_some();

        for (label, value) in [
            ("acceleration_x_mm_s2", spec.acceleration_x_mm_s2),
            ("acceleration_y_mm_s2", spec.acceleration_y_mm_s2),
            ("acceleration_z_mm_s2", spec.acceleration_z_mm_s2),
            ("acceleration_mm_s2", spec.acceleration_mm_s2),
            ("max_rate_x_mm_min", spec.max_rate_x_mm_min),
            ("max_rate_y_mm_min", spec.max_rate_y_mm_min),
            ("max_rate_z_mm_min", spec.max_rate_z_mm_min),
            ("junction_deviation_mm", spec.junction_deviation_mm),
            (
                "max_junction_velocity_mm_min",
                spec.max_junction_velocity_mm_min,
            ),
            ("jerk_mm_s3", spec.jerk_mm_s3),
        ] {
            if let Some(v) = value
                && (!v.is_finite() || v <= 0.0)
            {
                return CorePlan::Answered(CoreReply::error_document(format!(
                    "{label} must be a positive, finite number (got {v})."
                )));
            }
        }

        let axes = (
            spec.acceleration_x_mm_s2,
            spec.acceleration_y_mm_s2,
            spec.acceleration_z_mm_s2,
        );
        match axes {
            (Some(ax), Some(ay), Some(az)) => {
                kin.acceleration_xyz_mm_s2 = Some([ax, ay, az]);
                if spec.acceleration_mm_s2.is_none() {
                    kin.acceleration_mm_s2 = (ax + ay + az) / 3.0;
                }
            }
            (None, None, None) => {}
            (ax, ay, az) => {
                let Some(existing) = kin.acceleration_xyz_mm_s2 else {
                    return CorePlan::Answered(CoreReply::error_document(
                        "A partial per-axis acceleration set was given, but this machine \
                                  has no per-axis limits yet to patch. Pass all three of \
                                  acceleration_x_mm_s2 / _y_ / _z_, or set the isotropic \
                                  acceleration_mm_s2 instead. Nothing was written.",
                    ));
                };
                let [mut ex, mut ey, mut ez] = existing;
                if let Some(v) = ax {
                    ex = v;
                }
                if let Some(v) = ay {
                    ey = v;
                }
                if let Some(v) = az {
                    ez = v;
                }
                kin.acceleration_xyz_mm_s2 = Some([ex, ey, ez]);
            }
        }

        // Per-axis max rates ($110/$111/$112), same triple / none /
        // partial-patch-or-refuse contract as the accelerations above.
        let rates = (
            spec.max_rate_x_mm_min,
            spec.max_rate_y_mm_min,
            spec.max_rate_z_mm_min,
        );
        match rates {
            (Some(rx), Some(ry), Some(rz)) => {
                kin.max_rate_xyz_mm_min = Some([rx, ry, rz]);
            }
            (None, None, None) => {}
            (rx, ry, rz) => {
                let Some(existing) = kin.max_rate_xyz_mm_min else {
                    return CorePlan::Answered(CoreReply::error_document(
                        "A partial per-axis max-rate set was given, but this machine has \
                                  no per-axis rates yet to patch. Pass all three of \
                                  max_rate_x_mm_min / _y_ / _z_. Nothing was written.",
                    ));
                };
                let [mut ex, mut ey, mut ez] = existing;
                if let Some(v) = rx {
                    ex = v;
                }
                if let Some(v) = ry {
                    ey = v;
                }
                if let Some(v) = rz {
                    ez = v;
                }
                kin.max_rate_xyz_mm_min = Some([ex, ey, ez]);
            }
        }

        if let Some(v) = spec.acceleration_mm_s2 {
            kin.acceleration_mm_s2 = v;
        }
        if let Some(v) = spec.junction_deviation_mm {
            kin.junction_deviation_mm = v;
        }
        if let Some(v) = spec.max_junction_velocity_mm_min {
            kin.max_junction_velocity_mm_min = Some(v);
        }
        if let Some(v) = spec.jerk_mm_s3 {
            kin.jerk_mm_s3 = Some(v);
        }

        let per_axis = match kin.acceleration_xyz_mm_s2 {
            Some([ax, ay, az]) => serde_json::json!([ax, ay, az]),
            None => serde_json::Value::Null,
        };
        let per_axis_rate = match kin.max_rate_xyz_mm_min {
            Some([rx, ry, rz]) => serde_json::json!([rx, ry, rz]),
            None => serde_json::Value::Null,
        };
        before.extra = serde_json::json!({
            "acceleration_xyz_mm_s2": per_axis,
            "acceleration_mm_s2": kin.acceleration_mm_s2,
            "max_rate_xyz_mm_min": per_axis_rate,
            "junction_deviation_mm": kin.junction_deviation_mm,
            "max_junction_velocity_mm_min": kin.max_junction_velocity_mm_min,
            "jerk_mm_s3": kin.jerk_mm_s3,
            "per_axis_was_set_before": had_per_axis,
            "per_axis_rate_was_set_before": had_per_axis_rate,
        });
        CorePlan::Apply(
            Command::SetMachineKinematics(SetMachineKinematicsArgs {
                kinematics: Box::new(kin),
            }),
            Box::new(before),
        )
    }

    /// Build the `set_machine_head` command (H1): the preset (or the
    /// current head), then the patch. Core validates the result.
    fn core_set_machine_head(
        &mut self,
        spec: &rs_cam_mcp::server::SetMachineHeadParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        use rs_cam_core::machine::head::{HeadPart, MachineHead, PartKind, ShoeTravel};
        use rs_cam_mcp::server::{HeadPartKindParam, HeadPresetParam};
        let refuse = |error: String| CorePlan::Answered(CoreReply::error_document(error));
        let parts = |wire: &[rs_cam_mcp::server::HeadPartParam]| -> Vec<HeadPart> {
            wire.iter()
                .map(|p| HeadPart {
                    name: p.name.clone(),
                    diameter_mm: p.diameter_mm,
                    height_mm: p.height_mm,
                    kind: match p.kind {
                        HeadPartKindParam::Hard => PartKind::Hard,
                        HeadPartKindParam::Soft => PartKind::Soft,
                    },
                })
                .collect()
        };
        let mut head = match spec.preset {
            Some(HeadPresetParam::BareCollet) => MachineHead::bare_collet(),
            Some(HeadPresetParam::DustShoe) => MachineHead::dust_shoe(),
            Some(HeadPresetParam::Unmodelled) => MachineHead::unmodelled(),
            None => self.controller.state().session().machine().head.clone(),
        };
        if let Some(wire) = &spec.parts {
            head.parts = parts(wire);
        }
        if let Some(mount) = spec.mount_mm {
            head.mount_mm = mount;
        }
        if spec.remove_shoe {
            head.shoe = None;
        }
        let touches_shoe = spec.shoe_parts.is_some()
            || spec.normal_gap_mm.is_some()
            || spec.travel_min_mm.is_some()
            || spec.travel_max_mm.is_some();
        if touches_shoe {
            if spec.remove_shoe {
                return refuse("`remove_shoe` cannot be given with a shoe field".to_owned());
            }
            let Some(shoe) = head.shoe.as_mut() else {
                return refuse(
                    "the head has no dust shoe: start from the `dust_shoe` preset".to_owned(),
                );
            };
            if let Some(wire) = &spec.shoe_parts {
                shoe.parts = parts(wire);
            }
            if let Some(gap) = spec.normal_gap_mm {
                shoe.normal_gap_mm = gap;
            }
            match (spec.travel_min_mm, spec.travel_max_mm) {
                (Some(min_mm), Some(max_mm)) => {
                    shoe.travel_mm = Some(ShoeTravel { min_mm, max_mm });
                }
                (None, None) => {}
                _ => {
                    return refuse("give `travel_min_mm` and `travel_max_mm` together".to_owned());
                }
            }
        }
        before.extra = serde_json::to_value(&head).unwrap_or_default();
        CorePlan::Apply(
            Command::SetMachineHead(rs_cam_core::session::SetMachineHeadArgs {
                head: Box::new(head),
            }),
            Box::new(before),
        )
    }

    /// Build the `import_machine_settings` command from a GRBL `$$` dump.
    ///
    /// The parse belongs to this surface, which also decides whether the
    /// dump was recognised at all.
    fn core_import_machine_settings(
        &mut self,
        p: &rs_cam_mcp::server::ImportMachineSettingsParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        use rs_cam_core::machine::kinematics::MachineKinematics;
        let imp = MachineKinematics::from_grbl_settings(&p.dump);
        if !imp.is_recognized() {
            return CorePlan::Answered(CoreReply::error_document(
                "No GRBL settings recognised in the dump (expected $N=value lines, \
                 e.g. $11=…, $120=…).",
            ));
        }

        let prev_max_feed = self.controller.state().session().machine().max_feed_mm_min;

        // B6: the reply lists what the dump STATED; `null` is a field the
        // dump did not carry, and the machine keeps its own value there.
        let per_axis = match imp.acceleration_xyz_mm_s2 {
            Some([ax, ay, az]) => serde_json::json!([ax, ay, az]),
            None => serde_json::Value::Null,
        };
        let per_axis_rate = match imp.max_rate_xyz_mm_min {
            Some([rx, ry, rz]) => serde_json::json!([rx, ry, rz]),
            None => serde_json::Value::Null,
        };
        before.number = Some(prev_max_feed);
        before.extra = serde_json::json!({
            "acceleration_xyz_mm_s2": per_axis,
            "acceleration_mm_s2": imp.acceleration_mm_s2,
            "max_rate_xyz_mm_min": per_axis_rate,
            "junction_deviation_mm": imp.junction_deviation_mm,
            "arc_tolerance_mm": imp.arc_tolerance_mm,
            "max_spindle_rpm": imp.max_spindle_rpm,
            "ignored_settings": imp.ignored_count,
            // G10: the controller facts and the dialect they select.
            "controller": imp.has_controller_facts().then(|| serde_json::json!({
                "firmware": imp.controller.firmware,
                "rpm_min": imp.controller.rpm_min,
                "rpm_max": imp.controller.rpm_max,
                "mode": imp.controller.mode,
                "spindle_at_speed_tolerance_pct": imp.controller.spindle_at_speed_tolerance_pct,
                "tool_change_mode": imp.controller.tool_change_mode,
                "tool_change_probing_distance_mm": imp.controller.tool_change_probing_distance_mm,
                "spindle_on_delay_s": imp.controller.spindle_on_delay_s,
                "mist_output": imp.controller.mist_output,
                "ignores_m6": imp.controller.ignores_m6(),
            })),
        });
        CorePlan::Apply(
            Command::ImportMachineSettings(rs_cam_core::session::ImportMachineSettingsArgs {
                import: Box::new(imp),
            }),
            Box::new(before),
        )
    }

    /// Build the `set_boundary_config` command.
    fn core_set_boundary_config(
        &mut self,
        p: &rs_cam_mcp::server::SetBoundaryConfigParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        use rs_cam_mcp::server::BoundarySourceParam;
        let boundary_source = match p.source {
            Some(BoundarySourceParam::Stock) | None => BoundarySource::Stock,
            Some(BoundarySourceParam::ModelSilhouette) => BoundarySource::ModelSilhouette,
            Some(BoundarySourceParam::Selection) => {
                let session = self.controller.state().session();
                let known: Vec<String> = session
                    .models()
                    .iter()
                    .map(|m| format!("{} ('{}')", m.id, m.name))
                    .collect();
                let Some(raw) = p.selection.clone() else {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!(
                            "Error: 'selection' requires selection — the rules and picks \
                             whose closed regions bound the toolpath, for example \
                             {{\"rules\": [{{\"source\": {{\"model\": 3}}, \"filter\": \
                             {{\"kinds\": {{\"only\": [\"loop\", \"circle\"]}}}}}}]}}. \
                             Project models: [{}].",
                            known.join(", ")
                        ),
                        Some("selection"),
                    ));
                };
                let selection = rs_cam_core::selection::Selection::from(raw);
                // A rule or a pick that names a missing model refuses here,
                // as generation would.
                let missing = selection.sources().find_map(|source| match source {
                    rs_cam_core::selection::SourceRef::Model(id)
                        if !session.models().iter().any(|m| m.id == id) =>
                    {
                        Some(id.raw())
                    }
                    rs_cam_core::selection::SourceRef::Model(_)
                    | rs_cam_core::selection::SourceRef::ToolpathModel
                    | rs_cam_core::selection::SourceRef::Stock => None,
                });
                if let Some(model_id) = missing {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!(
                            "Error: the selection reads model id {model_id}, which does not \
                             match any model in this project. Project models: [{}].",
                            known.join(", ")
                        ),
                        Some("selection"),
                    ));
                }
                BoundarySource::Selection {
                    selection,
                    holes: p.holes.unwrap_or(false),
                }
            }
            Some(BoundarySourceParam::DerivedRestRegions) => {
                let Some(raw_id) = p.source_toolpath_id else {
                    return CorePlan::Answered(CoreReply::refused(
                        "Error: 'derived_rest_regions' requires source_toolpath_id — the id \
                         of the toolpath whose REST ANALYSIS supplies the boundary \
                         regions (see get_toolpath_params's 'id' field). Any \
                         operation produces them when its rest analysis is enabled \
                         and the project carries a mesh.",
                        Some("source_toolpath_id"),
                    ));
                };
                let source_id = rs_cam_core::ToolpathId::from_wire(raw_id);
                if self
                    .controller
                    .state()
                    .session()
                    .find_toolpath_config_by_id(source_id)
                    .is_none()
                {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!(
                            "Error: source_toolpath_id {raw_id} does not match any \
                             toolpath in this project."
                        ),
                        Some("source_toolpath_id"),
                    ));
                }
                BoundarySource::DerivedRestRegions {
                    source_toolpath_id: source_id,
                }
            }
        };

        let boundary_containment = p
            .containment
            .map_or(BoundaryContainment::Center, BoundaryContainment::from);

        let boundary = BoundaryConfig {
            enabled: p.enabled,
            source: boundary_source,
            containment: boundary_containment,
            offset: p.offset.unwrap_or(0.0),
        };

        before.index = Some(p.index);
        before.extra = serde_json::to_value(&boundary).unwrap_or(serde_json::Value::Null);
        CorePlan::Apply(
            Command::SetBoundaryConfig(SetBoundaryConfigArgs {
                index: p.index,
                boundary,
            }),
            Box::new(before),
        )
    }

    /// Build the `set_rest_analysis_config` command.
    fn core_set_rest_analysis_config(
        &mut self,
        p: &rs_cam_mcp::server::SetRestAnalysisConfigParam,
        mut before: CoreBefore,
    ) -> CorePlan {
        let resolved_reference_tool_id = match p.reference_tool_id {
            Some(raw_id) => {
                let tool_id = ToolId::from_wire(raw_id);
                if !self
                    .controller
                    .state()
                    .session()
                    .tools()
                    .iter()
                    .any(|t| t.id == tool_id)
                {
                    return CorePlan::Answered(CoreReply::refused(
                        &format!(
                            "Error: reference_tool_id {raw_id} does not match any tool in \
                             this project."
                        ),
                        Some("reference_tool_id"),
                    ));
                }
                Some(tool_id)
            }
            None => None,
        };

        let dials = RestAnalysisDials {
            cell_mm: p.cell_mm,
            min_valley_depth: p.min_valley_depth,
            region_margin_mm: p.region_margin_mm,
            offset_stepover_mm: p.offset_stepover_mm,
            num_offset_passes: p.num_offset_passes,
        };
        let defaults = crate::state::toolpath::RestAnalysisConfig::default();
        let rest_analysis = rs_cam_core::compute::config::RestAnalysisConfig {
            enabled: p.enabled,
            reference_tool_id: resolved_reference_tool_id,
            cell_mm: dials.cell_mm.unwrap_or(defaults.cell_mm),
            min_valley_depth: dials.min_valley_depth.unwrap_or(defaults.min_valley_depth),
            region_margin_mm: dials.region_margin_mm.unwrap_or(defaults.region_margin_mm),
            // PR-7 (H2.5): pass the `Option`s STRAIGHT through. Unset is not
            // a missing value to be filled in with a default here — it is
            // the instruction "size this from the reach policy", and only
            // the generation path knows the cutter to size it against.
            offset_stepover_mm: dials.offset_stepover_mm,
            num_offset_passes: dials.num_offset_passes,
        };

        before.index = Some(p.index);
        before.extra = serde_json::to_value(&rest_analysis).unwrap_or(serde_json::Value::Null);
        CorePlan::Apply(
            Command::SetRestAnalysisConfig(SetRestAnalysisConfigArgs {
                index: p.index,
                rest_analysis,
            }),
            Box::new(before),
        )
    }
}

/// A JSON value as a toast quotes it: a string bare, anything else as
/// JSON.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "foreign enum: the reader takes only the named shapes (named: Value::String)"
)]
fn display_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

impl RsCamApp {
    /// The toast one request pushes, or `None` for a row that pushes
    /// none.
    ///
    /// **Read off the REQUEST, before the conversion.** Fourteen of the
    /// twenty-nine rows toast, and their text quotes what the operator
    /// asked for: the parameter and the value, the setup index and the
    /// spelling of the face, the file name, the name of the toolpath or
    /// the tool the request named. All of it is readable before the
    /// mutation, and it must be: a request the CONVERSION refuses —
    /// an unknown face, an unsupported file extension, a tool geometry
    /// `build_tool_config` declines, the Suggest door declining a
    /// Scallop on a flat end mill — never reaches the describe step, and
    /// a toast built there would leave that refusal silent on screen.
    /// That is the defect UX-R03-003 recorded, in the other direction.
    ///
    /// The dispatcher pushes this text once, through `push_mcp_outcome`,
    /// classified against the reply — so the operator reads the refusal
    /// at Warning, and reads the success text only once it is true.
    pub(crate) fn core_toast_for(&self, request: &CoreRequest) -> Option<String> {
        match request {
            CoreRequest::AddSetup(_) => Some("MCP: Adding setup".to_owned()),
            CoreRequest::AddStockChange(p) => Some(format!(
                "MCP: Add a stock change to setup {}",
                p.setup_index
            )),
            CoreRequest::EditStockChange(p) => Some(format!(
                "MCP: Edit stock change {} of setup {}",
                p.change_id, p.setup_index
            )),
            CoreRequest::MoveStockChange(p) => Some(format!(
                "MCP: Move stock change {} of setup {} to position {}",
                p.change_id, p.setup_index, p.to_position
            )),
            CoreRequest::RemoveStockChange(p) => Some(format!(
                "MCP: Remove stock change {} of setup {}",
                p.change_id, p.setup_index
            )),
            CoreRequest::AddObstacle(p) => {
                Some(format!("MCP: Add an obstacle to setup {}", p.setup_index))
            }
            CoreRequest::EditObstacle(p) => Some(format!(
                "MCP: Edit obstacle {} of setup {}",
                p.obstacle_id, p.setup_index
            )),
            CoreRequest::RemoveObstacle(p) => Some(format!(
                "MCP: Remove obstacle {} of setup {}",
                p.obstacle_id, p.setup_index
            )),
            CoreRequest::SetSetupFace(p) => {
                let setup_index = p.setup_index;
                let face_up = p.face_up.token();
                Some(format!("MCP: Set setup {setup_index} face to '{face_up}'"))
            }
            CoreRequest::SetSetupRotation(p) => {
                let setup_index = p.setup_index;
                let z_rotation = &p.z_rotation;
                Some(format!(
                    "MCP: Set setup {setup_index} Z rotation to '{z_rotation}'"
                ))
            }
            CoreRequest::MoveToolpathToSetup(p) => {
                let toolpath_index = p.toolpath_index;
                let target_setup_index = p.target_setup_index;
                Some(format!(
                    "MCP: Moving toolpath {toolpath_index} to setup {target_setup_index}"
                ))
            }
            CoreRequest::ImportModel(p) => {
                let name = Path::new(&p.path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&p.path);
                Some(format!("MCP: Importing '{name}'"))
            }
            CoreRequest::SetModelImportOptions(p) => {
                let model_id = p.model_id;
                Some(format!(
                    "MCP: Read model {model_id} again with new import options"
                ))
            }
            CoreRequest::EditModelDrawing(p) => {
                let model_id = p.model_id;
                Some(format!("MCP: Edited the open paths of model {model_id}"))
            }
            CoreRequest::SaveProject(_) => Some("MCP: Saved project".to_owned()),
            CoreRequest::SetToolpathParam(p) => {
                let param = &p.param;
                let value_str = display_value(&p.value);
                let tp_name = self.mcp_toolpath_name(p.index);
                Some(format!("MCP: Set {param} = {value_str} on '{tp_name}'"))
            }
            CoreRequest::SetToolParam(p) => {
                let param = p.param.token();
                let value_str = display_value(&p.value);
                let tools = self.controller.state().session().list_tools();
                let tool_name = tools
                    .get(p.index)
                    .map_or_else(|| format!("#{}", p.index), |t| t.name.clone());
                Some(format!("MCP: Set {param} = {value_str} on '{tool_name}'"))
            }
            CoreRequest::SetToolpathTool(p) => {
                let tool_id = p.tool_id;
                let tp_name = self.mcp_toolpath_name(p.index);
                Some(format!("MCP: Bound tool {tool_id} to '{tp_name}'"))
            }
            CoreRequest::SetToolpathModel(p) => {
                let model_id = p.model_id;
                let tp_name = self.mcp_toolpath_name(p.index);
                Some(format!("MCP: Bound model {model_id} to '{tp_name}'"))
            }
            CoreRequest::AddToolpath(p) => {
                // The request's own words: its `name` when it gave one,
                // and its `operation_type` token when it did not.
                let display_name = p.name.as_deref().unwrap_or(
                    rs_cam_core::compute::catalog::OperationType::from(p.operation_type).kind_str(),
                );
                Some(format!("MCP: Added toolpath '{display_name}'"))
            }
            CoreRequest::AddBoreFromDrill(p) => {
                let tp_name = self.mcp_toolpath_name(p.index);
                Some(format!("MCP: Added a Bore for '{tp_name}'"))
            }
            CoreRequest::AddGeodesicBodyAndEdges(_) => {
                Some("MCP: Added 'Geodesic body + edges'".to_owned())
            }
            CoreRequest::RemoveToolpath(p) => {
                let index = p.index;
                Some(format!("MCP: Removed toolpath {index}"))
            }
            CoreRequest::AddTool(p) => {
                let name = &p.name;
                Some(format!("MCP: Added tool '{name}'"))
            }
            CoreRequest::AddToolFromLibrary(p) => {
                let catalog = &p.catalog;
                let index = p.index;
                Some(format!(
                    "MCP: Imported tool from library '{catalog}' #{index}"
                ))
            }
            // These rows pushed no toast before WP4 and push none now.
            // Folding them into a toasting arm would put a message on
            // screen the operator never had.
            CoreRequest::AddAlignmentPin(_)
            | CoreRequest::RemoveAlignmentPin(_)
            | CoreRequest::SetAlignmentPins(_)
            | CoreRequest::SetToolpathHeights(_)
            | CoreRequest::SetToolpathFloor(_)
            | CoreRequest::RemoveTool(_)
            | CoreRequest::SetStockConfig(_)
            | CoreRequest::SetStockSource(_)
            | CoreRequest::SetMachineKinematics(_)
            | CoreRequest::SetMachineHead(_)
            | CoreRequest::SetToolpathShoe(_)
            | CoreRequest::ImportMachineSettings(_)
            | CoreRequest::LoadMachineFromLibrary(_)
            | CoreRequest::SetSpindleStrategy(_)
            | CoreRequest::SetBoundaryConfig(_)
            | CoreRequest::SetRestAnalysisConfig(_)
            | CoreRequest::SetDressupConfig(_)
            | CoreRequest::SetDressupField(_)
            | CoreRequest::SetToolpathEnabled(_)
            | CoreRequest::ReorderToolpath(_)
            | CoreRequest::EditToolpathSelection(_)
            | CoreRequest::SetSimulationResolution(_)
            | CoreRequest::SetFeedModulation(_) => None,
        }
    }

    /// The name of the toolpath at `index`, or `#index` when the index
    /// names none.
    fn mcp_toolpath_name(&self, index: usize) -> String {
        self.controller
            .state()
            .session()
            .toolpath_configs()
            .get(index)
            .map_or_else(|| format!("#{index}"), |tc| tc.name.clone())
    }

    /// The toolpaths the command dropped, for the reply's
    /// `stale_toolpaths`.
    ///
    /// F096: `AppController::apply` stamped them already, and it cleared
    /// the viewport simulation on every row whose `Effects` say so. The
    /// reply is unchanged — the same indices, in the same order.
    fn core_stale(&mut self, effects: &Effects) -> Vec<usize> {
        effects.stale.iter().copied().collect()
    }

    /// The refusal reply for one row.
    ///
    /// Every row answers with `mutation_error_json` and its own field
    /// name; three rows say more. The match is exhaustive so a new row
    /// states its refusal shape rather than inheriting one.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "dispatch: the rest go to one handler or message (named: SessionError::ToolNotFound)"
    )]
    fn core_error_reply(
        &self,
        id: CommandId,
        error: &SessionError,
        before: &CoreBefore,
    ) -> CoreReply {
        let field = before.field.as_deref();
        match id {
            // Name what WAS valid — an agent that passed a positional
            // index where an id was wanted needs the list, not just the
            // refusal. Only for the tool arm: a bad toolpath index is a
            // different mistake and the tool list would be noise.
            CommandId::SetToolpathTool => match error {
                SessionError::ToolNotFound(_) => {
                    let ids: Vec<usize> = self
                        .controller
                        .state()
                        .session()
                        .tools()
                        .iter()
                        .map(|t| t.id.raw())
                        .collect();
                    CoreReply::refused(
                        &format!("Error: {error}. Tool ids in this project: {ids:?}"),
                        Some("tool_id"),
                    )
                }
                // F215: the field comes from the error, which names it
                // through an exhaustive match in core.
                _ => CoreReply::refused(&format!("Error: {error}"), error.field()),
            },
            // The core setter's own refusal already lists the model ids
            // that exist, so nothing is appended here.
            CommandId::SetToolpathModel => {
                CoreReply::refused(&format!("Error: {error}"), error.field())
            }
            // A save answers in plain text, so its refusal does too. The
            // sentence carried "Save failed" twice until WP20, because
            // this surface printed the GUI door's wrapper text under a
            // prefix of its own. The MCP route does not take that door:
            // it applies `Command::SaveProject` and reports the session
            // error, which carries no such prefix. One prefix is
            // correct, and the reply now reads the same bytes as the
            // outcome.
            CommandId::SaveProject => CoreReply {
                reply: text(format!("Save failed: {error}")),
                outcome: McpOutcome::Refused(format!("Save failed: {error}")),
            },
            CommandId::AddModel
            | CommandId::AdoptModelGeometry
            | CommandId::EditModelDrawing
            | CommandId::AddSetup
            | CommandId::RemoveSetup
            | CommandId::SetAlignmentPins
            | CommandId::SetPinPartModels
            | CommandId::AddAlignmentPin
            | CommandId::RemoveAlignmentPin
            | CommandId::SetSetupFace
            | CommandId::SetSetupRotation
            | CommandId::SetSetupName
            | CommandId::SetSetupDatum
            | CommandId::SetSetupModels
            | CommandId::SetSetupPauseMessage
            | CommandId::SetMachineCollet
            | CommandId::MoveToolpathToSetup
            | CommandId::SetToolpathParam
            | CommandId::EditSelection
            | CommandId::AdoptResult
            | CommandId::AdoptRestFreshComparison
            | CommandId::SetToolParam
            | CommandId::SetToolpathHeights
            | CommandId::SetToolpathFloor
            | CommandId::SetToolpathDebugOptions
            | CommandId::AddToolpath
            | CommandId::AddBoreFromDrill
            | CommandId::AddGeodesicBodyAndEdges
            | CommandId::RemoveToolpath
            | CommandId::AddTool
            | CommandId::AddToolFromLibrary
            | CommandId::RemoveTool
            | CommandId::SetStockConfig
            | CommandId::SetStockSource
            | CommandId::SetMachine
            | CommandId::SetMachineKinematics
            | CommandId::SetMachineHead
            | CommandId::SetToolpathShoe
            | CommandId::ImportMachineSettings
            | CommandId::SetPostConfig
            | CommandId::SetBoundaryConfig
            | CommandId::SetRestAnalysisConfig
            | CommandId::SetDressupConfig
            | CommandId::SetDressupField
            | CommandId::SetToolpathEnabled
            | CommandId::ReorderToolpath
            | CommandId::SetSimulationResolution
            | CommandId::SetFeedModulation
            | CommandId::ReplaceTool
            | CommandId::ReplaceObstacle
            | CommandId::ToolpathCycleTime
            | CommandId::GetOperationSchema
            | CommandId::SelectionStatus
            | CommandId::ListItems
            | CommandId::TabLayout
            | CommandId::RuleOffers
            | CommandId::RestoreToolpathSnapshot
            | CommandId::ReplaceToolpathConfig
            // F114: the apply_feeds tool reaches this row through the
            // controller funnel, so no CoreRequest builds it.
            | CommandId::ApplyFeeds
            // F040: the plan_multitool_finishing tool reaches this row
            // through the controller reconciler, so no CoreRequest
            // builds it.
            | CommandId::PlanMultitoolFinishing
            | CommandId::GenerateToolpath
            | CommandId::RecommendClearingStrategy
            | CommandId::PreviewTierMap
            | CommandId::BuildModelFaces
            | CommandId::BuildModelPickIndex
            | CommandId::WriteRunBook
            | CommandId::AdoptSimulation
            // WP15a rows. Every one declares `mcp: Reach::Skip`, so no
            // wire tool builds one. The GUI dispatches twelve of them;
            // eleven carry no caller at all.
            | CommandId::RemoveModel
            | CommandId::AddObstacle
            | CommandId::RemoveObstacle
            | CommandId::AddStockChange
            | CommandId::ReplaceStockChange
            | CommandId::MoveStockChange
            | CommandId::RemoveStockChange
            | CommandId::AutoEnableRestAnalysis
            | CommandId::ForgetResult
            | CommandId::SetToolpathOperation
            | CommandId::InvalidateStock
            | CommandId::InvalidateMachine
            | CommandId::InvalidateTool
            | CommandId::InvalidateModel
            | CommandId::InvalidateToolpathInputs
            | CommandId::UpdateStockFromBbox
            | CommandId::ReplaceTools
            | CommandId::SetFeedsProvenance => {
                CoreReply::refused(&format!("Error: {error}"), field)
            }
        }
    }
}

impl RsCamApp {
    /// Build the reply for one applied command, and the view writes that
    /// belong after the mutation.
    ///
    /// The match is exhaustive over every registry row. A row the wire
    /// cannot reach answers that it is not a wire mutation, so a new row
    /// still has to state what it does here before it compiles.
    pub(crate) fn describe_core(
        &mut self,
        id: CommandId,
        outcome: Result<Effects, SessionError>,
        before: &CoreBefore,
    ) -> CoreReply {
        let effects = match outcome {
            Ok(effects) => effects,
            Err(error) => return self.core_error_reply(id, &error, before),
        };
        match id {
            CommandId::AddStockChange => self.describe_stock_change("Added", &effects, before),
            CommandId::ReplaceStockChange => {
                self.describe_stock_change("Edited", &effects, before)
            }
            CommandId::MoveStockChange => self.describe_stock_change("Moved", &effects, before),
            CommandId::RemoveStockChange => {
                self.describe_stock_change("Removed", &effects, before)
            }
            CommandId::AddObstacle => self.describe_obstacle("Added", &effects, before),
            CommandId::ReplaceObstacle => self.describe_obstacle("Edited", &effects, before),
            CommandId::RemoveObstacle => self.describe_obstacle("Removed", &effects, before),
            CommandId::EditSelection => self.describe_edit_selection(&effects, before),
            CommandId::AddAlignmentPin => {
                let pin_count = self
                    .controller
                    .state()
                    .session()
                    .stock_config()
                    .alignment_pins
                    .len();
                // The setter dedupes, so a duplicate leaves the count
                // where it was. That is the old `false`.
                let added = before.count.is_some_and(|was| pin_count > was);
                let x = before.extra_f64("x");
                let y = before.extra_f64("y");
                let diameter = before.extra_f64("diameter");
                let message = if added {
                    format!("Added alignment pin at ({x:.1}, {y:.1}) dia {diameter:.1}mm")
                } else {
                    format!("Pin already present at ({x:.1}, {y:.1}); skipped duplicate")
                };
                self.describe_pin_edit(
                    message,
                    serde_json::json!({
                        "added": added,
                        "pin_count": pin_count,
                    }),
                    &effects,
                    before,
                )
            }
            CommandId::RemoveAlignmentPin => {
                // A thin form of `set_alignment_pins`: the same stale set
                // and the same door (P5).
                let pin_count = self
                    .controller
                    .state()
                    .session()
                    .stock_config()
                    .alignment_pins
                    .len();
                let index = before.index();
                self.describe_pin_edit(
                    format!("Removed alignment pin {index}"),
                    serde_json::json!({ "pin_count": pin_count }),
                    &effects,
                    before,
                )
            }
            CommandId::SetAlignmentPins => {
                let pin_count = self
                    .controller
                    .state()
                    .session()
                    .stock_config()
                    .alignment_pins
                    .len();
                let tool = before.display_name();
                let was = before.count.unwrap_or_default();
                let summary =
                    format!("{tool}: the stock now has {pin_count} alignment pins (was {was})");
                self.describe_pin_edit(
                    summary,
                    serde_json::json!({
                        "tool": tool,
                        "pin_count": pin_count,
                        "pin_count_was": was,
                    }),
                    &effects,
                    before,
                )
            }
            CommandId::AddModel => {
                let (id, name, kind, bbox) = {
                    let models = self.controller.state().session().models();
                    let model = models.last();
                    (
                        model.map_or(rs_cam_core::ids::ModelId::placeholder(), |m| m.id),
                        model.map(|m| m.name.clone()).unwrap_or_default(),
                        model
                            .and_then(|m| m.kind)
                            .map(|k| format!("{k:?}"))
                            .unwrap_or_else(|| before.extra_str("ext")),
                        model.and_then(|m| m.bbox()),
                    )
                };
                // The controller's own import door writes these three
                // after every import; the MCP route takes the same step.
                self.controller.set_focus(Selection::Model(id));
                self.controller.state_mut().gui.mark_edited();
                self.controller.set_pending_upload();

                // S11: a drawing has no thickness. The reply says when the
                // stock has none; every op refuses until `set_stock_config`
                // sets `z`.
                let stock_thickness_refusal =
                    self.controller.state().session().stock_thickness_refusal();
                let mut resp = serde_json::json!({
                    "id": id,
                    "name": name,
                    "kind": kind.to_lowercase(),
                    "stock_thickness_set": stock_thickness_refusal.is_none(),
                    "stock_thickness_note": stock_thickness_refusal,
                });
                // P4.8: the units, the import options and the join report.
                let import = self
                    .controller
                    .state()
                    .session()
                    .models()
                    .last()
                    .map(model_import_json)
                    .unwrap_or_default();
                if let (Some(map), Some(import)) = (resp.as_object_mut(), import.as_object()) {
                    for key in ["units", "import_options", "import_report"] {
                        if let Some(value) = import.get(key) {
                            map.insert(key.into(), value.clone());
                        }
                    }
                }
                if let Some(bbox) = bbox {
                    #[expect(
                        clippy::indexing_slicing,
                        reason = "resp is a known JSON object just built here"
                    )]
                    {
                        resp["bbox"] = serde_json::json!({
                            "min": [bbox.min.x, bbox.min.y, bbox.min.z],
                            "max": [bbox.max.x, bbox.max.y, bbox.max.z],
                        });
                        resp["dimensions"] = serde_json::json!({
                            "x": bbox.max.x - bbox.min.x,
                            "y": bbox.max.y - bbox.min.y,
                            "z": bbox.max.z - bbox.min.z,
                        });
                    }
                }
                CoreReply::succeeded(json_str(resp))
            }
            CommandId::AddSetup => {
                let index = effects.created.unwrap_or_default();
                let setup = self
                    .controller
                    .state()
                    .session()
                    .list_setups()
                    .get(index)
                    .map(|s| (s.id, s.name.clone()));
                let Some((setup_id, name)) = setup else {
                    return CoreReply::refused(
                        "Error: Failed to add setup",
                        None,
                    );
                };
                // The GUI's own add door selects the new setup; the MCP
                // route takes the same step.
                self.controller.set_focus(Selection::Setup(setup_id));
                self.controller.state_mut().gui.mark_edited();
                let reply = self.mcp_mutation_result(
                    format!("Added setup {index}"),
                    serde_json::json!({
                        "index": index,
                        "id": setup_id,
                        "name": name,
                    }),
                    Vec::new(),
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            // GUI-only row: no MCP tool constructs it. Keep the exhaustive
            // command-reply match honest if that surface changes later.
            CommandId::RemoveSetup => CoreReply::refused(
                "Error: remove_setup is available from the GUI only",
                None,
            ),
            CommandId::SetSetupFace => {
                self.controller.state_mut().gui.mark_edited();
                self.controller.set_pending_upload();
                let stale = self.core_stale(&effects);
                let setup_index = before.index();
                let face_up = before.extra_str("face_up");
                let reply = self.mcp_mutation_result(
                    format!("Set setup {setup_index} face to {face_up}"),
                    serde_json::json!({
                        "setup_index": setup_index,
                        "face_up": face_up,
                    }),
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::SetSetupRotation => {
                self.controller.state_mut().gui.mark_edited();
                self.controller.set_pending_upload();
                let stale = self.core_stale(&effects);
                let setup_index = before.index();
                let label = before.extra_str("z_rotation");
                let reply = self.mcp_mutation_result(
                    format!(
                        "Set setup {setup_index} Z rotation to {label}. Regenerate the setup's \
                         toolpaths to apply."
                    ),
                    serde_json::json!({
                        "setup_index": setup_index,
                        "z_rotation": label,
                    }),
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::MoveToolpathToSetup => {
                // §15 ruling 5: the move runs BEFORE the reply now, so
                // `stale_toolpaths` reports the set the move really
                // dropped. The event route replied first and named the
                // moved index alone.
                self.controller.set_pending_upload();
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let toolpath_index = before.index();
                let target_setup_index = before
                    .extra
                    .get("target_setup_index")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or_default();
                let reply = self.mcp_mutation_result(
                    format!("Moved toolpath {toolpath_index} to setup {target_setup_index}"),
                    serde_json::json!({
                        "toolpath_index": toolpath_index,
                        "target_setup_index": target_setup_index,
                    }),
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::SaveProject => {
                let path = before.display_name();
                self.controller.state_mut().gui.file_path = Some(PathBuf::from(&path));
                self.controller.state_mut().gui.dirty = false;
                CoreReply {
                    reply: text(format!("Project saved to {path}")),
                    outcome: McpOutcome::Succeeded,
                }
            }
            CommandId::SetToolpathParam => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let param = before.display_name();
                let applied = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(index)
                    .map(|tc| {
                        tc.operation
                            .params_value_including_nulls()
                            .get(&param)
                            .cloned()
                            .unwrap_or(serde_json::Value::Null)
                    })
                    .unwrap_or(serde_json::Value::Null);
                let reply = self.mcp_mutation_result(
                    format!("Set toolpath {index} param '{param}'. Regenerate to apply."),
                    applied,
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::SetToolParam => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let param = before.display_name();
                let applied = self
                    .controller
                    .state()
                    .session()
                    .tools()
                    .get(index)
                    .and_then(|tool| serde_json::to_value(tool).ok())
                    .and_then(|tool| tool.get(&param).cloned())
                    .unwrap_or(serde_json::Value::Null);
                let reply = self.mcp_mutation_result(
                    format!(
                        "Set tool {index} param '{param}'. Regenerate affected toolpaths to apply."
                    ),
                    applied,
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::SetToolpathTool => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let tool_id = before.count.unwrap_or_default();
                let tool = {
                    let session = self.controller.state().session();
                    session
                        .tools()
                        .iter()
                        .find(|t| t.id.raw() == tool_id)
                        .map(|t| {
                            serde_json::json!({
                                "id": t.id.raw(),
                                "name": t.name,
                                "tool_type": t.tool_type,
                                "diameter": t.diameter,
                                "size_label": t.size_label(),
                            })
                        })
                        .unwrap_or(serde_json::Value::Null)
                };
                let reply = self.mcp_mutation_result(
                    format!("Bound toolpath {index} to tool id {tool_id}. Regenerate to apply."),
                    serde_json::json!({ "index": index, "tool": tool }),
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::SetToolpathModel => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let model_id = before.count.unwrap_or_default();
                let model = {
                    let session = self.controller.state().session();
                    session
                        .models()
                        .iter()
                        .find(|m| m.id.raw() == model_id)
                        .map(|m| {
                            serde_json::json!({
                                "id": m.id,
                                "name": m.name,
                                "kind": m.kind,
                                "has_mesh": m.mesh.is_some(),
                                "has_polygons": m.items.has_drawing(),
                            })
                        })
                        .unwrap_or(serde_json::Value::Null)
                };
                // R7b: the model change dropped the picks that name no
                // item on the new model; core gives the one note.
                let dropped_note = effects
                    .picks_dropped_note()
                    .map_or_else(String::new, |note| format!(" {note}"));
                let reply = self.mcp_mutation_result(
                    format!(
                        "Bound toolpath {index} to model id {model_id}.{dropped_note} Regenerate to apply."
                    ),
                    serde_json::json!({ "index": index, "model": model }),
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::SetToolpathHeights => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Set toolpath {index} heights. Regenerate to apply."),
                    before.extra.clone(),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetToolpathFloor => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let mut applied = before.extra.clone();
                let session = self.controller.state().session();
                if let (Some(map), Some(tc)) =
                    (applied.as_object_mut(), session.toolpath_config_at(index))
                {
                    let _ = map.insert(
                        "heights".to_owned(),
                        floor::toolpath_heights_json(session, tc),
                    );
                }
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Set toolpath {index} floor. Regenerate to apply."),
                    applied,
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::AddToolpath => {
                let index = effects.created.unwrap_or_default();
                // Create the GUI runtime entry for the new toolpath.
                // Read the id and the auto-regen flag before mutating gui.
                let tp_info = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(index)
                    .map(|tc| (tc.id, tc.operation.default_auto_regen()));
                if let Some((id, auto_regen)) = tp_info {
                    self.controller
                        .state_mut()
                        .gui
                        .toolpath_rt
                        .insert(id, crate::state::runtime::ToolpathRuntime::new(auto_regen));
                    // Select the newly added toolpath so its properties
                    // are visible.
                    self.controller.set_focus(Selection::Toolpath(id));
                }
                self.controller.state_mut().gui.mark_edited();
                let label = before.extra_str("operation");
                let feeds_refusal = before.extra_str("feeds_refusal");
                let mut message = if feeds_refusal.is_empty() {
                    format!("Added toolpath {index} ({label}).")
                } else {
                    format!(
                        "Added toolpath {index} ({label}) without a feeds recipe: {feeds_refusal}"
                    )
                };
                // UX-7b: the add set the floor "Each picked face".
                if let Some(note) = effects.floor_set_note() {
                    message.push(' ');
                    message.push_str(note);
                }
                let reply = self.mcp_mutation_result(
                    message,
                    serde_json::json!({
                        "index": index,
                        "operation": label,
                        "feeds_refusal": before.extra("feeds_refusal"),
                    }),
                    vec![index],
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::AddGeodesicBodyAndEdges => {
                let body_index = effects.created.unwrap_or_default();
                let edges = before.extra.get("edges").and_then(serde_json::Value::as_bool)
                    == Some(true);
                let edges_index = edges.then_some(body_index + 1);
                // The GUI runtime entries, as `AddToolpath` makes them.
                let infos: Vec<(rs_cam_core::ToolpathId, bool)> =
                    std::iter::once(body_index)
                        .chain(edges_index)
                        .filter_map(|i| {
                            self.controller
                                .state()
                                .session()
                                .toolpath_configs()
                                .get(i)
                                .map(|tc| (tc.id, tc.operation.default_auto_regen()))
                        })
                        .collect();
                for &(id, auto_regen) in &infos {
                    self.controller
                        .state_mut()
                        .gui
                        .toolpath_rt
                        .insert(id, crate::state::runtime::ToolpathRuntime::new(auto_regen));
                }
                if let Some(&(id, _)) = infos.first() {
                    self.controller.set_focus(Selection::Toolpath(id));
                }
                self.controller.state_mut().gui.mark_edited();
                let message = match edges_index {
                    Some(e) => format!(
                        "Added toolpath {body_index} (Geodesic body) and toolpath {e} \
                         (Geodesic edges)."
                    ),
                    None => format!("Added toolpath {body_index} (Geodesic body)."),
                };
                let reply = self.mcp_mutation_result(
                    message,
                    serde_json::json!({
                        "body_index": body_index,
                        "edges_index": edges_index,
                        "no_tool": before.extra.get("no_tool"),
                        "feeds_refusal": before.extra.get("feeds_refusal"),
                    }),
                    std::iter::once(body_index).chain(edges_index).collect(),
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::AddBoreFromDrill => {
                let index = effects.created.unwrap_or_default();
                // The GUI runtime entry of the new toolpath, as
                // `AddToolpath` makes it.
                let tp_info = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(index)
                    .map(|tc| (tc.id, tc.operation.default_auto_regen()));
                if let Some((id, auto_regen)) = tp_info {
                    self.controller
                        .state_mut()
                        .gui
                        .toolpath_rt
                        .insert(id, crate::state::runtime::ToolpathRuntime::new(auto_regen));
                    self.controller.set_focus(Selection::Toolpath(id));
                }
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let drill_index = before.index();
                let reply = self.mcp_mutation_result(
                    format!("Added Bore toolpath {index} after Drill toolpath {drill_index}."),
                    serde_json::json!({
                        "index": index,
                        "id": tp_info.map(|(id, _)| id.raw()),
                        "drill_index": drill_index,
                        "drill_id": before.toolpath_id.map(|id| id.raw()),
                    }),
                    stale,
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::RemoveToolpath => {
                // The reply keeps its empty stale list. A removal shifts
                // every index above the removed one, so `remove_toolpath`
                // bumps EVERY revision and `Effects::stale` holds every
                // remaining toolpath. That is an index-bookkeeping fact,
                // not a claim that those results need regeneration — the
                // removal re-keys them and keeps them. Stamping them
                // would put STALE on every card in the project.
                if let Some(id) = before.toolpath_id {
                    self.controller.state_mut().gui.toolpath_rt.remove(&id);
                }
                self.controller.state_mut().gui.mark_edited();
                self.controller.set_pending_upload();
                let index = before.index();
                let reply = self.mcp_mutation_result(
                    format!("Removed toolpath {index}"),
                    serde_json::json!({ "index": index }),
                    Vec::new(),
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::AddTool => {
                let index = effects.created.unwrap_or_default();
                self.controller.state_mut().gui.mark_edited();
                let geometry = self
                    .controller
                    .state()
                    .session()
                    .tools()
                    .get(index)
                    .and_then(|tool| serde_json::to_value(tool).ok())
                    .unwrap_or(serde_json::Value::Null);
                let name = before.display_name();
                let tool_number = before
                    .extra
                    .get("tool_number")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or_default();
                let conflict = before
                    .extra
                    .get("tool_number_conflict")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or_default();
                let defaulted = before.extra("defaulted");
                let defaulted_count = defaulted.as_array().map_or(0, Vec::len);
                let summary = if conflict {
                    format!(
                        "Added tool '{name}' at index {index}, but tool_number {tool_number} is \
                         ALREADY USED by another tool in this project. An M6 tool change only \
                         re-triggers on a change of number, so two tools sharing one collapse \
                         into a single change on export. Pass a distinct tool_number, or omit it \
                         to auto-allocate."
                    )
                } else if defaulted_count == 0 {
                    format!("Added tool '{name}' at index {index} (tool_number {tool_number}).")
                } else {
                    format!(
                        "Added tool '{name}' at index {index} (tool_number {tool_number}). \
                         {defaulted_count} field(s) came from generic defaults, not from your \
                         tool — see `defaulted`."
                    )
                };
                let reply = self.mcp_mutation_result(
                    summary,
                    serde_json::json!({
                        "index": index,
                        "tool_type": before.extra("tool_type"),
                        "diameter": before.extra("diameter"),
                        "tool_number": tool_number,
                        "tool_number_conflict": conflict,
                        "defaulted": defaulted,
                        "geometry": geometry,
                    }),
                    Vec::new(),
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::AddToolFromLibrary => {
                let index = effects.created.unwrap_or_default();
                self.controller.state_mut().gui.mark_edited();
                let name = before.display_name();
                let catalog = before.extra_str("source_catalog");
                let source_index = before.index();
                let tool_number = before
                    .extra
                    .get("tool_number")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or_default();
                let catalog_tool_number = before
                    .extra
                    .get("catalog_tool_number")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or_default();
                let renumbered = before
                    .extra
                    .get("renumbered")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or_default();
                let summary = if renumbered {
                    format!(
                        "Imported '{name}' from {catalog} as tool {index}, renumbered from \
                         tool_number {catalog_tool_number} to {tool_number} (the catalog's \
                         number was already in use — duplicate numbers collapse M6 tool changes \
                         on export)."
                    )
                } else {
                    format!(
                        "Imported '{name}' from {catalog} as tool {index} (tool_number \
                         {tool_number})."
                    )
                };
                let reply = self.mcp_mutation_result(
                    summary,
                    serde_json::json!({
                        "index": index,
                        "name": name,
                        "source_catalog": catalog,
                        "source_index": source_index,
                        "tool_number": tool_number,
                        "tool_number_renumbered_from": before
                            .extra("tool_number_renumbered_from"),
                    }),
                    Vec::new(),
                    &before.diagnostics,
                );
                CoreReply::succeeded(reply)
            }
            CommandId::RemoveTool => {
                self.controller.state_mut().gui.mark_edited();
                let index = before.index();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Removed tool {index}"),
                    serde_json::json!({ "index": index }),
                    Vec::new(),
                    &before.diagnostics,
                ))
            }
            CommandId::SetStockConfig => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let (x, y, z, origin_x, origin_y, origin_z, padding, material_label) = {
                    let stock = self.controller.state().session().stock_config();
                    (
                        stock.x,
                        stock.y,
                        stock.z,
                        stock.origin_x,
                        stock.origin_y,
                        stock.origin_z,
                        stock.padding,
                        stock.material.label(),
                    )
                };
                let auto_before = before
                    .extra
                    .get("auto_from_model_was")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or_default();
                let auto_after = before
                    .extra
                    .get("auto_from_model")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or_default();
                let geometry_set = before.extra("fields_set");
                // S11: a thickness alone on an auto drawing stock completes it;
                // the refit keeps it, so it needs no overwrite note.
                let geometry_was_set = geometry_set
                    .as_array()
                    .is_some_and(|v| !v.is_empty() && v.iter().any(|f| f != "z"));
                let auto_note = if auto_before && !auto_after {
                    Some(
                        "auto_from_model was true and has been CLEARED: it would have re-derived \
                         the stock size and origin from the next imported model's bounding box, \
                         silently overwriting what you just set."
                            .to_owned(),
                    )
                } else if auto_after && geometry_was_set {
                    Some(
                        "auto_from_model is TRUE and you set stock geometry explicitly: the next \
                         import_model or model change will re-derive size and origin from the \
                         union of every model's bounding box and overwrite the values just written."
                            .to_owned(),
                    )
                } else {
                    None
                };
                // S11: a stock with no thickness reports it unset.
                let z_text = z.map_or_else(|| "(thickness not set)".to_owned(), |z| format!("{z:.1}"));
                let summary = format!(
                    "Stock: {x:.1} x {y:.1} x {z_text} mm at origin ({origin_x:.2}, {origin_y:.2}, \
                     {origin_z:.2}), material {material_label}, \
                     auto_from_model {auto_after}. Regenerate toolpaths and simulation to apply."
                );
                CoreReply::succeeded(self.mcp_mutation_result(
                    summary,
                    serde_json::json!({
                        "x": x,
                        "y": y,
                        "z": z,
                        "origin": { "x": origin_x, "y": origin_y, "z": origin_z },
                        "stock_top_z": origin_z + z.unwrap_or(0.0),
                        "thickness_set": z.is_some(),
                        "padding": padding,
                        "material": material_label,
                        "auto_from_model": auto_after,
                        "auto_from_model_was": auto_before,
                        "fields_set": geometry_set,
                        "note": auto_note,
                    }),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetStockSource => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let source = before.extra_str("stock_source");
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!(
                        "Stock source set to '{source}' on toolpath {index}. Regenerate to apply."
                    ),
                    serde_json::json!({ "index": index, "stock_source": source }),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetMachine => {
                // `set_machine` clears the simulation itself since WP4,
                // so the `MachineChanged` event this route used to push
                // would only repeat the invalidation. Its other half,
                // `mark_edited`, is kept here.
                self.controller.state_mut().gui.mark_edited();
                let profile_name = before.display_name();
                CoreReply::succeeded(json_str(serde_json::json!({
                    "ok": true,
                    "imported": before.extra("imported"),
                    "profile_name": profile_name,
                    "note": "snapshot copy applied to the project's inline machine; verify with inspect_machine",
                })))
            }
            CommandId::SetMachineHead => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                CoreReply::succeeded(json_str(serde_json::json!({
                    "ok": true,
                    "head": before.extra.clone(),
                    "stale_toolpaths": stale,
                    "note": "Head applied. Hard parts and shelves join every safety check; \
                             a change of the fixed parts drops every result. Verify with \
                             inspect_machine (`head`, `shoe_plan`).",
                })))
            }
            CommandId::SetToolpathShoe => {
                self.controller.state_mut().gui.mark_edited();
                CoreReply::succeeded(json_str(serde_json::json!({
                    "ok": true,
                    "index": before.index(),
                    "shoe": before.extra.clone(),
                    "note": "The shoe setting moves no toolpath; the simulation dropped. \
                             Read the solved setting with inspect_machine (`shoe_plan`).",
                })))
            }
            CommandId::SetMachineKinematics => {
                self.controller.state_mut().gui.mark_edited();
                CoreReply::succeeded(json_str(serde_json::json!({
                    "ok": true,
                    "applied": before.extra.clone(),
                    "note": "Kinematics applied inline; any machine-library link is cleared. \
                             Acceleration feeds the cycle-time integrator and the \
                             recommend_clearing_strategy verdict; the per-axis max rates cap \
                             every move's cruise velocity, so a Z-dominant move is throttled by \
                             $112 — re-run both if you relied on them. Verify with \
                             inspect_machine.",
                })))
            }
            CommandId::ImportMachineSettings => {
                // G10: a dump that names grblHAL moves the post dialect.
                self.controller.state_mut().gui.mark_edited();
                let new_max_feed = self.controller.state().session().machine().max_feed_mm_min;
                let post_format = self.controller.state().session().post_config().format;
                // Built field by field, in the order the reply always
                // carried them: `serde_json` runs with `preserve_order`
                // here, so an object built by patching would move
                // `max_feed_mm_min` to the end.
                let applied = serde_json::json!({
                    "acceleration_xyz_mm_s2": before.extra("acceleration_xyz_mm_s2"),
                    "acceleration_mm_s2": before.extra("acceleration_mm_s2"),
                    "max_rate_xyz_mm_min": before.extra("max_rate_xyz_mm_min"),
                    "junction_deviation_mm": before.extra("junction_deviation_mm"),
                    "max_feed_mm_min": { "from": before.number, "to": new_max_feed },
                    "arc_tolerance_mm": before.extra("arc_tolerance_mm"),
                    "max_spindle_rpm": before.extra("max_spindle_rpm"),
                    "ignored_settings": before.extra("ignored_settings"),
                    "controller": before.extra("controller"),
                    "post_format": post_format.to_token(),
                });
                CoreReply::succeeded(json_str(serde_json::json!({
                    "ok": true,
                    "applied": applied,
                    "note": "kinematics applied; machine-library link cleared. Verify with inspect_machine.",
                })))
            }
            CommandId::SetPostConfig => {
                self.controller.state_mut().gui.mark_edited();
                let strategy = before.display_name();
                // Suggest is the read-side consumer — no toolpaths go
                // stale from this change. An operator or an agent runs
                // get_toolpath_params or re-suggests to see the new
                // recommendations.
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!(
                        "Spindle policy set to '{strategy}'. Run Suggest (per toolpath or \
                         project-wide) to see new recommended feeds/RPMs."
                    ),
                    serde_json::json!({ "spindle_strategy": strategy, "changed": true }),
                    Vec::new(),
                    &before.diagnostics,
                ))
            }
            CommandId::SetBoundaryConfig => {
                self.controller.state_mut().gui.mark_edited();
                // F120: the stale set is the core answer alone. Core's
                // `set_boundary_config` runs the rest-analysis producer
                // hook on the source inside the same `Effects` window,
                // so `effects.stale` names the source when the hook
                // changed it. The GUI boundary picker reads the same set.
                let stale = self.core_stale(&effects);
                let index = before.index();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Boundary set on toolpath {index}. Regenerate to apply."),
                    before.extra.clone(),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetRestAnalysisConfig => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Rest analysis set on toolpath {index}. Regenerate to apply."),
                    before.extra.clone(),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetDressupConfig => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let applied = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(index)
                    .and_then(|tc| serde_json::to_value(&tc.dressups).ok())
                    .unwrap_or(serde_json::Value::Null);
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Dressup config set on toolpath {index}. Regenerate to apply."),
                    applied,
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetDressupField => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let index = before.index();
                let key = before.display_name();
                let applied = self
                    .controller
                    .state()
                    .session()
                    .toolpath_configs()
                    .get(index)
                    .and_then(|tc| serde_json::to_value(&tc.dressups).ok())
                    .and_then(|dressups| dressups.get(&key).cloned())
                    .unwrap_or(serde_json::Value::Null);
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Dressup field '{key}' set on toolpath {index}. Regenerate to apply."),
                    applied,
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetSimulationResolution => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let report = crate::controller::generate_all::ResolutionReport::of(
                    self.controller.state().session(),
                    true,
                );
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!(
                        "Simulation resolution set to {:.3} mm ({})",
                        report.mm, report.mode
                    ),
                    serde_json::json!({ "simulation_resolution": report }),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetFeedModulation => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let switch = self.controller.state().session().feed_modulation();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Feed modulation set to {}", switch.word()),
                    serde_json::json!({
                        "feed_modulation": switch,
                        // The results that took their planned feeds back.
                        "restored_toolpaths": effects.modulated,
                    }),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::ReorderToolpath => {
                self.controller.state_mut().gui.mark_edited();
                let stale = self.core_stale(&effects);
                let from = before.index();
                let to = before
                    .extra
                    .get("to_index")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or_default();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Toolpath {from} moved to the place of toolpath {to}"),
                    serde_json::json!({ "from_index": from, "to_index": to }),
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::SetToolpathEnabled => {
                self.controller.state_mut().gui.mark_edited();
                // The toggle keeps its OWN result: a re-enable must not
                // cost a regeneration. Only the results built on the
                // stock it leaves are dropped, so `Effects::stale` is the
                // downstream set and `index` is not in it.
                let stale = self.core_stale(&effects);
                let index = before.index();
                let enabled = before
                    .extra
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or_default();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!(
                        "Toolpath {index} {}",
                        if enabled { "enabled" } else { "disabled" }
                    ),
                    serde_json::json!({ "index": index, "enabled": enabled }),
                    stale,
                    &before.diagnostics,
                ))
            }
            // Rows the wire cannot reach. `CoreRequest` names no variant
            // for any of them, so this arm answers a request that cannot
            // be built rather than a request that can.
            //
            // One of them IS dispatched, just not from the wire.
            // `GenerateToolpath` is a `Job` the `generate_toolpath` MCP arm
            // runs through the controller. It is not a wire MUTATION, which
            // is what this arm answers about. No MCP arm applies
            // `SetToolpathDebugOptions` (U4, 2026-10-01).
            CommandId::EditModelDrawing => {
                let stale = self.core_stale(&effects);
                self.controller.state_mut().gui.mark_edited();
                self.controller.set_pending_upload();
                let model_id = before.index();
                let summary = self
                    .controller
                    .state()
                    .session()
                    .models()
                    .iter()
                    .find(|m| m.id.raw() == model_id)
                    .map(drawing_ledger_json)
                    .unwrap_or_default();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Model {model_id} replayed its drawing edits"),
                    summary,
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::AdoptModelGeometry => {
                let stale = self.core_stale(&effects);
                self.controller.state_mut().gui.mark_edited();
                self.controller.set_pending_upload();
                let model_id = before.index();
                let summary = self
                    .controller
                    .state()
                    .session()
                    .models()
                    .iter()
                    .find(|m| m.id.raw() == model_id)
                    .map(model_import_json)
                    .unwrap_or_default();
                CoreReply::succeeded(self.mcp_mutation_result(
                    format!("Model {model_id} read again with its import options"),
                    summary,
                    stale,
                    &before.diagnostics,
                ))
            }
            CommandId::AdoptResult
            | CommandId::AdoptRestFreshComparison
            | CommandId::SetSetupName
            | CommandId::SetSetupDatum
            | CommandId::SetSetupModels
            | CommandId::SetSetupPauseMessage
            | CommandId::SetMachineCollet
            | CommandId::SetToolpathDebugOptions
            | CommandId::ReplaceTool
            | CommandId::ToolpathCycleTime
            | CommandId::GetOperationSchema
            | CommandId::SelectionStatus
            | CommandId::ListItems
            | CommandId::TabLayout
            | CommandId::RuleOffers
            | CommandId::RestoreToolpathSnapshot
            | CommandId::ReplaceToolpathConfig
            // F114: the apply_feeds tool reaches this row through the
            // controller funnel, so no CoreRequest builds it.
            | CommandId::ApplyFeeds
            // F040: the plan_multitool_finishing tool reaches this row
            // through the controller reconciler, so no CoreRequest
            // builds it.
            | CommandId::PlanMultitoolFinishing
            | CommandId::GenerateToolpath
            | CommandId::RecommendClearingStrategy
            | CommandId::PreviewTierMap
            | CommandId::BuildModelFaces
            | CommandId::BuildModelPickIndex
            | CommandId::WriteRunBook
            | CommandId::AdoptSimulation
            // WP15a rows. Every one declares `mcp: Reach::Skip`, so
            // `CoreRequest` names no variant for any of them either. The
            // GUI dispatches twelve of them; eleven carry no caller.
            | CommandId::RemoveModel
            | CommandId::SetPinPartModels
            | CommandId::AutoEnableRestAnalysis
            | CommandId::ForgetResult
            | CommandId::SetToolpathOperation
            | CommandId::InvalidateStock
            | CommandId::InvalidateMachine
            | CommandId::InvalidateTool
            | CommandId::InvalidateModel
            | CommandId::InvalidateToolpathInputs
            | CommandId::UpdateStockFromBbox
            | CommandId::ReplaceTools
            | CommandId::SetFeedsProvenance => CoreReply::refused(
                &format!(
                    "Error: '{}' is not a wire mutation; no MCP tool dispatches it.",
                    id.wire_name()
                ),
                None,
            ),
        }
    }
}

impl RsCamApp {
    /// Turn one of the three pin-set tools into the new pin set (P5).
    ///
    /// The conversion reads the stored pins and the setups, and refuses
    /// what it cannot build. Every form ends in `SetAlignmentPins`.
    fn plan_set_alignment_pins(
        &self,
        request: &crate::mcp_bridge::PinSetRequest,
        mut before: CoreBefore,
    ) -> CorePlan {
        use crate::mcp_bridge::PinSetRequest;
        use rs_cam_core::compute::alignment_pins::{
            AlignmentPin, AxisPairPattern, MixedPairPattern, axis_plus_mirror_pair, translate,
            two_mixed_diameters,
        };
        use rs_cam_mcp::server::AlignmentPatternPreset;

        let refuse = |message: String, field: &str| {
            CorePlan::Answered(CoreReply::refused(
                &format!("Error: {message}"),
                Some(field),
            ))
        };
        let state = self.controller.state();
        let stock = state.session().stock_config();
        before.count = Some(stock.alignment_pins.len());
        before.display_name = Some(request.tool_name().to_owned());

        let pins: Vec<AlignmentPin> = match request {
            PinSetRequest::Replace(p) => p
                .pins
                .iter()
                .map(|q| AlignmentPin::new(q.x, q.y, q.diameter))
                .collect(),
            PinSetRequest::Move(p) => {
                if stock.alignment_pins.is_empty() {
                    return refuse("the stock has no alignment pins to move.".to_owned(), "dx");
                }
                if !(p.dx.is_finite() && p.dy.is_finite()) {
                    return refuse("dx and dy must be finite numbers.".to_owned(), "dx");
                }
                translate(&stock.alignment_pins, p.dx, p.dy)
            }
            PinSetRequest::Pattern(p) => {
                let setups = state
                    .session()
                    .list_setups()
                    .iter()
                    .map(|s| (s.face_up, s.z_rotation));
                let Some(map) = stock.pin_flip_map(setups) else {
                    return refuse(
                        "no setup turns the part over in plane, so no flip axis exists to \
                         dimension the preset against. Add a Bottom setup (0 or 180 deg), \
                         then place the pattern."
                            .to_owned(),
                        "preset",
                    );
                };
                let need = |value: Option<f64>, name: &str| {
                    value
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("preset needs a finite '{name}' (mm)."))
                };
                let built: Result<Vec<AlignmentPin>, (String, &str)> = match p.preset {
                    AlignmentPatternPreset::AxisPlusMirrorPair => (|| {
                        let axis_along =
                            need(p.axis_along, "axis_along").map_err(|e| (e, "axis_along"))?;
                        let pair_along =
                            need(p.pair_along, "pair_along").map_err(|e| (e, "pair_along"))?;
                        let pair_across =
                            need(p.pair_across, "pair_across").map_err(|e| (e, "pair_across"))?;
                        let diameter = need(p.diameter, "diameter").map_err(|e| (e, "diameter"))?;
                        if pair_across <= 0.0 {
                            return Err((
                                "pair_across must be greater than zero: a pair pin on the \
                                 axis is not a mirror pair."
                                    .to_owned(),
                                "pair_across",
                            ));
                        }
                        if diameter <= 0.0 {
                            return Err((
                                "diameter must be greater than zero.".to_owned(),
                                "diameter",
                            ));
                        }
                        Ok(axis_plus_mirror_pair(
                            &map,
                            AxisPairPattern {
                                axis_along,
                                pair_along,
                                pair_across,
                                diameter,
                            },
                        )
                        .map(|set| set.to_vec())
                        .unwrap_or_default())
                    })(),
                    AlignmentPatternPreset::TwoMixedDiameters => (|| {
                        let small_along =
                            need(p.small_along, "small_along").map_err(|e| (e, "small_along"))?;
                        let large_along =
                            need(p.large_along, "large_along").map_err(|e| (e, "large_along"))?;
                        let small_diameter = need(p.small_diameter, "small_diameter")
                            .map_err(|e| (e, "small_diameter"))?;
                        let large_diameter = need(p.large_diameter, "large_diameter")
                            .map_err(|e| (e, "large_diameter"))?;
                        if small_diameter <= 0.0 || large_diameter <= small_diameter {
                            return Err((
                                "the diameters must be 0 < small_diameter < large_diameter: \
                                 two pins of one diameter do not key."
                                    .to_owned(),
                                "large_diameter",
                            ));
                        }
                        Ok(two_mixed_diameters(
                            &map,
                            MixedPairPattern {
                                small_along,
                                large_along,
                                small_diameter,
                                large_diameter,
                            },
                        )
                        .map(|set| set.to_vec())
                        .unwrap_or_default())
                    })(),
                };
                match built {
                    Ok(pins) => pins,
                    Err((message, field)) => return refuse(message, field),
                }
            }
        };
        if let Some(bad) = pins
            .iter()
            .position(|p| !(p.at.x().is_finite() && p.at.y().is_finite() && p.diameter > 0.0))
        {
            return refuse(
                format!("pin {bad} needs a finite x and y and a diameter greater than zero."),
                "pins",
            );
        }
        CorePlan::Apply(
            Command::SetAlignmentPins(rs_cam_core::session::SetAlignmentPinsArgs { pins }),
            Box::new(before),
        )
    }

    /// The reply of a pin edit (P5): the one pin-edit door, then the
    /// stale set, the pin-drill outcome and the pin report.
    ///
    /// The door is `AppController::finish_pin_edit`, the door the GUI pin
    /// edits take. Thus an MCP pin edit leaves the same toolpath list as a
    /// GUI pin edit.
    fn describe_pin_edit(
        &mut self,
        summary: String,
        mut applied: serde_json::Value,
        effects: &Effects,
        before: &CoreBefore,
    ) -> CoreReply {
        use crate::controller::PinDrillSync;

        let edit = self.controller.finish_pin_edit(effects);
        // R1: one row for each pin size (and each removed operation).
        let pin_drill: Vec<serde_json::Value> = {
            let session = self.controller.state().session();
            let locate = |id: crate::state::toolpath::ToolpathId| {
                session.toolpath_configs().iter().position(|tc| tc.id == id)
            };
            edit.pin_drill
                .iter()
                .map(|size| {
                    let mut json = serde_json::json!({
                        "diameter_mm": size.diameter,
                        "action": size.outcome.action(),
                    });
                    let (toolpath_id, setup_index, reason) = match &size.outcome {
                        PinDrillSync::Unchanged => (None, None, None),
                        PinDrillSync::Created {
                            toolpath_id,
                            setup_index,
                        } => (Some(*toolpath_id), Some(*setup_index), None),
                        PinDrillSync::Updated { toolpath_id }
                        | PinDrillSync::Removed { toolpath_id } => (Some(*toolpath_id), None, None),
                        PinDrillSync::Refused(reason) => (None, None, Some(reason.clone())),
                    };
                    if let Some(object) = json.as_object_mut() {
                        if let Some(id) = toolpath_id {
                            object.insert("toolpath_id".to_owned(), id.raw().into());
                            // `null` for a removed toolpath: it has no index now.
                            object.insert("toolpath_index".to_owned(), locate(id).into());
                        }
                        if let Some(index) = setup_index {
                            object.insert("setup_index".to_owned(), index.into());
                        }
                        if let Some(reason) = reason {
                            object.insert("reason".to_owned(), reason.into());
                        }
                    }
                    json
                })
                .collect()
        };
        if let Some(object) = applied.as_object_mut() {
            object.insert("pin_drill".to_owned(), pin_drill.into());
            object.insert(
                "pin_report".to_owned(),
                super::project::pin_report_json(self.controller.state().session()),
            );
        }
        CoreReply::succeeded(self.mcp_mutation_result(
            summary,
            applied,
            edit.stale,
            &before.diagnostics,
        ))
    }
}
