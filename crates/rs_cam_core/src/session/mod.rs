//! Unified ProjectSession API — a single entry point for project state + compute
//! that GUI, CLI, and a future MCP server can all use.
//!
//! # Usage
//!
//! ```ignore
//! let mut session = ProjectSession::load(Path::new("my_project.toml"))?;
//! let cancel = AtomicBool::new(false);
//! for step in generation_plan::plan(&session, generation_plan::Scope::Project) {
//!     // Simulate or generate each step in plan order.
//! }
//! let room = MemoryRoom::measure_idle(budget, &ProcessRss);
//! session.run_simulation(&SimulationOptions::default(), &cancel, &room)?;
//! let _rows = session.run_holder_checks(&cancel)?;
//! let diag = session.diagnostics();
//! ```

mod auto_stock;
mod builder;
mod command;
mod compute;
mod cycle_time;
pub mod dependencies;
mod diagnostics_types;
mod emitted_feeds;
mod envelope_memo;
mod eval_context;
mod export_memo;
pub mod generation_plan;
mod heights;
mod holder_checks;
pub use holder_checks::{HolderCheckOutcome, HolderCheckStamp};
mod limit_rows;
mod load_report;
pub mod max_depth_state;
pub mod multitool;
mod mutation;
mod op_draft;
pub use op_draft::{
    CHOOSE_A_TOOL_FIX, DraftRefusal, DraftRequest, GEODESIC_BODY_NAME, GEODESIC_EDGES_NAME,
    GeodesicPairDraft, GeodesicPairRequest, ModelChoice, NO_TOOL_NAME, ToolChoice, ToolpathDraft,
};
mod pick_index;
mod pin_report;
pub use pick_index::{
    BuildModelPickIndexHandle, ModelPickIndexBuilt, execute_build_model_pick_index,
};
mod pins;
pub mod project_file;
mod reach;
mod rest_fresh;
mod run_book;
pub use run_book::{
    RunBookCheckpoints, RunBookWritten, WriteRunBookArgs, WriteRunBookHandle,
    execute_write_run_book,
};
mod rest_stock;
mod result_provenance;
mod rule_offers;
pub mod run_state;
mod save;
pub(crate) mod selection_status;
mod shoe;
pub use shoe::ShoePlanRow;
mod stock_change_report;
mod tab_layout;
mod triage_memo;
mod undo_snapshot;
pub use tab_layout::{TabEdit, TabLayoutAnswer, TabMark, apply_tab_edit};
pub use undo_snapshot::ProjectSnapshot;
mod verdict;
pub use verdict::{
    OpReport, OpVerdict, VerdictCounts, VerdictFinding, VerdictFindings, VerdictReport, VerdictTone,
};

pub use auto_stock::auto_stock_bbox;
pub(crate) use auto_stock::fit_auto_stock;
pub use builder::ProjectSessionBuilder;
pub use command::{
    AddAlignmentPinArgs, AddBoreFromDrillArgs, AddGeodesicBodyAndEdgesArgs, AddModelArgs,
    AddObstacleArgs, AddSetupArgs, AddStockChangeArgs, AddToolArgs, AddToolpathArgs,
    AdoptHolderCheckArgs, AdoptModelGeometryArgs, AdoptPlanStockArgs, AdoptRestFreshComparisonArgs,
    AdoptResultArgs, AdoptSimulationArgs, ApplyFeedsArgs, AutoEnableRestAnalysisArgs,
    BuildModelFacesArgs, BuildModelPickIndexArgs, Command, CommandId, CommandKind, DroppedPicks,
    EditModelDrawingArgs, EditSelectionArgs, Effects, FeedModulation, ForgetResultArgs,
    GenerateToolpathArgs, GetOperationSchemaAnswer, GetOperationSchemaArgs,
    ImportMachineSettingsArgs, InvalidateMachineArgs, InvalidateModelArgs, InvalidateStockArgs,
    InvalidateToolArgs, InvalidateToolpathInputsArgs, Job, JobAnswer, JobHandle, LedgerEdit,
    ListItemsAnswer, ListItemsArgs, MoveStockChangeArgs, MoveToolpathToSetupArgs,
    PlanMultitoolFinishingArgs, PreviewTierMapArgs, Query, QueryAnswer, Reach,
    RecommendClearingStrategyArgs, RemoveAlignmentPinArgs, RemoveModelArgs, RemoveObstacleArgs,
    RemoveSetupArgs, RemoveStockChangeArgs, RemoveToolArgs, RemoveToolpathArgs,
    ReorderToolpathArgs, ReplaceObstacleArgs, ReplaceStockChangeArgs, ReplaceToolArgs,
    ReplaceToolpathConfigArgs, ReplaceToolsArgs, RestoreToolpathSnapshotArgs, SaveProjectArgs,
    SelectionStatusArgs, SetAlignmentPinsArgs, SetBoundaryConfigArgs, SetDressupConfigArgs,
    SetDressupFieldArgs, SetFeedModulationArgs, SetFeedsProvenanceArgs, SetMachineArgs,
    SetMachineColletArgs, SetMachineHeadArgs, SetMachineKinematicsArgs, SetPinPartModelsArgs,
    SetPostConfigArgs, SetRestAnalysisConfigArgs, SetSetupDatumArgs, SetSetupFaceArgs,
    SetSetupModelsArgs, SetSetupNameArgs, SetSetupPauseMessageArgs, SetSetupRotationArgs,
    SetSimulationResolutionArgs, SetStockConfigArgs, SetStockSourceArgs, SetToolParamArgs,
    SetToolpathDebugOptionsArgs, SetToolpathEnabledArgs, SetToolpathFloorArgs,
    SetToolpathHeightsArgs, SetToolpathModelArgs, SetToolpathOperationArgs, SetToolpathParamArgs,
    SetToolpathShoeArgs, SetToolpathToolArgs, Surfaces, TabLayoutArgs, ToolpathCycleTimeAnswer,
    ToolpathCycleTimeArgs, UpdateStockFromBboxArgs,
};
pub use run_state::{
    NextAction, RunState, next_action, refuses_generation, skips_automatic_generate,
    toolpath_run_state,
};
// E5: one line of its own, so the re-export block above keeps its shape.
pub use command::RuleOffersArgs;
pub use compute::{
    BoundaryCollapse, ExportScope, GenContext, GenObserver, GenerateToolpathHandle,
    HolderCollisionSweepRow, LargerRestConsumer, PlanCarveReport, RecommendClearingStrategyHandle,
    ResolvedGenInputs, RestBoundaryRefusal, TriageSessionKey, execute_generation, execute_job,
    execute_recommend_clearing_strategy,
};
pub use cycle_time::{
    CycleTime, CycleTimeBasis, CycleTimeEvidence, MissingInput, MissingInputs,
    controller_spindle_wait_s, spindle_starts, toolpath_cycle_time,
};
// SES-03: the diagnostic result types live beside no logic of their own,
// so they sit in their own module and reach every caller through this
// one re-export. The path `crate::session::ProjectDiagnostics` does not
// move.
pub use dependencies::{Edge, EdgeKind, EdgeState};
pub use diagnostics_types::{
    CutMetricsNotMeasured, MeasuredAirCut, ProjectDiagnostics, ProjectEvidence, ToolpathDiagnostic,
    Verdict, VerdictEvidence, VerdictKind, VerdictSeverity,
};
pub use emitted_feeds::{
    CuttingFeeds, EmittedFeeds, EntryFeeds, FeedClass, NamedEmittedFeeds, StatedFeeds,
    emitted_feeds_report,
};
pub use eval_context::SetupEvalContext;
pub use heights::{HeightOrderRefusal, ToolpathHeights, TopSource};
pub use limit_rows::{LimitRows, SimulationCover, StatedCutOverLimit};
pub use load_report::LoadReportStamp;
pub use max_depth_state::{AutoDepth, MaxDepthOfCutState};
pub use multitool::{
    MultitoolPlanOutcome, MultitoolPlanSpec, MultitoolPreview, PreviewTierMapHandle,
    TIER_FEEDS_RULE, TierFeeds, TierStrategy, equal_cusp_stepover_mm, execute_preview_tier_map,
};
pub use pin_report::{PinPreset, PinSetReport, PinStatus};
pub use pins::{PinToolBinding, TWIST_DRILL_POINT_DEG};
pub use rest_stock::{RESOLUTION_FLOOR_MM, SimulationResolution, SnapshotMiss};
pub use result_provenance::{DressedPath, FeedModulationSwitch, FeedStage, ResultProvenance};
pub use rule_offers::RuleOffer;
pub use selection_status::{
    BOUNDARY_ITEM_USE, BOUNDARY_OUTLINE_USE, BuildModelFacesHandle, ClickEdit, HoleItem,
    HoleSelection, HoleSummary, ItemState, ModelFacesBuilt, ModelItem, Near, SelectedRow,
    SelectionReport, SelectionTarget, execute_build_model_faces, hole_label, short_number,
};
pub use stock_change_report::{StockChangeRow, StockChangeVolumeAbsence, StockMaterialSwatch};

// Re-export all public project_file types so external crates see no path change.
pub use project_file::{
    ProjectFile, ProjectJobSection, ProjectLoadWarning, ProjectModelSection, ProjectSetupSection,
    ProjectSimulationSection, ProjectStockConfig, ProjectToolSection, ProjectToolpathSection,
    SUPPORTED_FORMAT_VERSION,
};

use crate::ids::ToolpathId;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::compute::catalog::OperationConfig;
use crate::compute::config::{
    BoundaryConfig, BoundarySource, DressupConfig, HeightsConfig, StockSource,
};
use crate::compute::simulate::SimulationResult;
use crate::compute::stock_config::{ModelKind, ModelUnits, StockConfig};
use crate::compute::tool_config::{ToolConfig, ToolId, ToolType};
use crate::compute::toolpath_stats::ToolpathStats;
use crate::compute::transform::{FaceUp, ZRotation};
use crate::gcode::CoolantMode;
use crate::geo::{BoundingBox3, P3};
use crate::geometry::enriched_mesh::EnrichedMesh;
use crate::ids::{ModelId, SetupId};
use crate::mesh::TriangleMesh;
use crate::polygon::Polygon2;
use crate::selection::{ItemSet, SourceRef};
use crate::toolpath::Toolpath;
use crate::trace::debug_trace::{ToolpathDebugOptions, ToolpathDebugTrace};
use crate::trace::semantic_trace::ToolpathSemanticTrace;

use crate::compute::collision_check::CollisionCheckError;
use crate::compute::simulate::SimulationError;

/// The operation label for a known 1-based `number` (Stage 2 P5): `#{number}
/// {name}`, or `#{number}` when the name is empty. A caller that holds a
/// [`ToolpathId`] calls [`ProjectSession::op_label`]; it counts the number.
pub fn op_label_at(number: usize, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        format!("#{number}")
    } else {
        format!("#{number} {name}")
    }
}

// ── Error types ────────────────────────────────────────────────────────

/// One retired key in a project file (C1, C2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetiredKeyFound {
    /// The path of the key in the file, for example `setups[0].fixtures`.
    pub path: String,
    /// What replaced the key, or that it is removed.
    pub replacement: &'static str,
}

/// Errors that can occur during session operations.
///
/// F054: a typed error from a lower layer stays typed here. A caller
/// matches the variant, not the message text. `thiserror` derives
/// `std::error::Error` (with `source()`) and the `#[from]` conversions;
/// the `Display` text is the hand-written impl below, because no variant
/// carries an `#[error]` attribute.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// I/O error (file not found, permission denied, etc.).
    Io(#[from] std::io::Error),
    /// TOML parsing error.
    TomlParse(String),
    /// TOML serialization error.
    TomlSerialize(String),
    /// Model loading failure.
    ModelLoad { name: String, detail: String },
    /// Toolpath not found by index.
    ToolpathNotFound(usize),
    /// Toolpath not found by stable id (R3 — distinct from the
    /// index-carrying `ToolpathNotFound` so id/index can't conflate).
    ToolpathIdNotFound(ToolpathId),
    /// The toolpath at `index` does not carry the id the caller named: the
    /// index is stale (geometry selection P6.7, the W13b index and id
    /// pair).
    ToolpathIdMismatch {
        /// The index the caller named.
        index: usize,
        /// The id the caller named.
        id: ToolpathId,
    },
    /// `add_bore_from_drill` names a toolpath that is not a Drill
    /// (geometry selection P6.7). The command writes nothing.
    NotADrill {
        /// The index of the toolpath.
        index: usize,
        /// The operation label of the toolpath.
        operation: &'static str,
    },
    /// Tool not found by id.
    ToolNotFound(ToolId),
    /// R2: the toolpath has no tool (`ToolpathConfig::tool_id` is `None`).
    /// Generation, export and every query that needs the cutter refuse
    /// with this. `state` is [`ProjectSession::no_tool_state`].
    NoTool {
        /// The id of the toolpath.
        toolpath: ToolpathId,
        /// The state text: "No tool fits: needs ..." or "No tool set".
        state: String,
    },
    /// Setup not found by index.
    SetupNotFound(usize),
    /// Tool still referenced by toolpaths — cannot remove.
    ToolInUse(ToolId),
    /// Geometry missing for the requested operation: a model that holds
    /// no mesh, or no geometry of the kind the request reads. F055: a model
    /// id that names no model is [`Self::ModelNotFound`], and a collision
    /// check with nothing to check is `Ok(None)`, not this variant.
    MissingGeometry(String),
    /// F055: a model id names no model in the project. `known` holds the
    /// ids that the project holds, in project order, for the refusal text.
    ModelNotFound {
        /// The id that names no model.
        id: crate::ids::ModelId,
        /// The model ids of the project.
        known: Vec<crate::ids::ModelId>,
    },
    /// F055: a model index is past the end of the model list (the index
    /// twin of [`Self::ModelNotFound`], as [`Self::ToolpathNotFound`] is of
    /// [`Self::ToolpathIdNotFound`]).
    ModelIndexNotFound(usize),
    /// F054: the operation refused or failed with a typed
    /// [`OperationError`](crate::compute::execute::OperationError). The
    /// cancel flag is [`OperationError::Cancelled`](crate::compute::execute::OperationError::Cancelled)
    /// inside this variant. `From<OperationError>` gives
    /// [`Self::Selection`] for a selection refusal, so the selection stays
    /// one variant on every path.
    Operation(#[source] crate::compute::execute::OperationError),
    /// A session-level refusal of a generation or a query that has no
    /// typed error below it (a rest precondition, a boundary source, a
    /// tier map). The text is the full sentence.
    OperationFailed(String),
    /// F054: an obstacle edit breaks a rule of the obstacle
    /// ([`ObstacleRefusal`](crate::compute::obstacle::ObstacleRefusal)).
    /// The door writes nothing.
    ObstacleRefused(#[source] crate::compute::obstacle::ObstacleRefusal),
    /// F054: an enabled obstacle of the setup does not resolve
    /// ([`ObstacleResolveError`](crate::compute::obstacle::ObstacleResolveError)).
    Obstacle(#[from] crate::compute::obstacle::ObstacleResolveError),
    /// Simulation error.
    Simulation(#[from] SimulationError),
    /// Collision check error.
    CollisionCheck(#[from] CollisionCheckError),
    /// F054: the emitter could not write a valid program
    /// ([`EmitError`](crate::gcode::EmitError)). K6: no finding refuses.
    Export(#[from] crate::gcode::EmitError),
    /// Invalid parameter name or value.
    InvalidParam(String),
    /// Parsed TOML doesn't look like an rs_cam project.
    NotACamProject(String),
    /// The project file declares a format this build does not read.
    ///
    /// rs_cam writes `format_version = 3`. It reads that one shape. No
    /// converter exists for an older shape, and none is planned. A second
    /// reader is how the two loaders in I01 drifted apart. An older file
    /// therefore fails to open, and the message names its version.
    ///
    /// A file with no `format_version` key reads as version 1. The loader
    /// refuses that file too.
    UnsupportedFormatVersion { found: u32 },
    /// The setup asks for something this build does not support, and the
    /// honest answer is a refusal rather than a plausible-looking result.
    ///
    /// Introduced 2026-08-22 for the two lateral-setup preconditions (see
    /// [`ProjectSession::check_lateral_setup_support`]). Distinct from
    /// [`Self::MissingGeometry`] on purpose: "you did not import a mesh" is
    /// a thing the operator can fix by importing one, whereas these say the
    /// combination itself has no defined meaning.
    UnsupportedSetup(String),
    /// G-ENTRYEMPTY — the generator emitted no cutting motion at all from a
    /// non-empty input region.
    ///
    /// A **genuine** failure, deliberately distinct from every other variant
    /// here so no consumer has to string-match for it:
    ///
    /// * not [`Self::MissingGeometry`] — the geometry was present and was
    ///   handed to the generator; what came back was nothing.
    /// * not [`Self::OperationFailed`] — the generator itself returned `Ok`.
    ///   The failure is that its output cannot be machined, and it was
    ///   invisible until this variant existed.
    /// * not [`crate::compute::config::AwaitingPriorStock`], which is a
    ///   *sequencing* state `generate_all`'s fixpoint loop retries. This one
    ///   is terminal: re-running the same configuration produces the same
    ///   nothing.
    ///
    /// Built by [`crate::compute::generated_empty::classify`], which also
    /// owns every "an empty result is legitimate here" exemption — see that
    /// module's doc.
    GeneratedEmpty(String),
    /// WP3 — a completion answers a superseded parameter set.
    ///
    /// A generation runs off the frame loop. The lane stamps the
    /// generation-input revision it starts from, and
    /// [`Command::AdoptResult`] carries that stamp back. When the
    /// toolpath's revision has moved since, the computed geometry
    /// answers inputs the project no longer holds, so the door refuses
    /// it and inserts nothing.
    ///
    /// `submitted` is the revision the lane started from. `current` is
    /// the revision the toolpath carries now.
    StaleCompletion {
        index: usize,
        submitted: u64,
        current: u64,
    },
    /// D7 (W0c): a simulation answers a project state the session has
    /// left.
    ///
    /// A simulation runs off the frame loop. The submit door stamps the
    /// [`ProjectSession::simulation_epoch`] it reads, and
    /// [`Command::AdoptSimulation`] carries that stamp back. Every edit
    /// that clears the simulation bumps the epoch, so an unequal epoch
    /// means the run describes material the project no longer cuts. The
    /// door refuses it and stores nothing.
    ///
    /// This is a safety matter, not only a display one:
    /// `StockSource::FromRemainingStock` reads its prior stock from that
    /// field, so a stored late run hands a rest operation a superseded
    /// snapshot.
    ///
    /// `submitted` is the epoch the lane started from. `current` is the
    /// epoch the session carries now.
    StaleSimulation { submitted: u64, current: u64 },
    /// P2: a plan stock whose record is not current
    /// ([`Command::AdoptPlanStock`]): the project moved while the carve
    /// ran. The door stores nothing.
    StalePlanStock {
        upto: ToolpathId,
        miss: SnapshotMiss,
    },
    /// Row 6c, S2: a holder check whose inputs are not the inputs of the
    /// session now ([`Command::AdoptHolderCheck`]): the project moved while
    /// the check ran. The door stores nothing.
    StaleHolderCheck { toolpath: ToolpathId },
    /// Sim perf item C: the memory preflight refused a simulation, a plan
    /// start or a plan carve before it allocated
    /// ([`crate::budget::estimate::admit`]). The session changed nothing:
    /// the old simulation stays. The text is
    /// [`crate::budget::estimate::PreflightRefusal::describe`], the sentence
    /// of every surface. A caller matches the variant, never the text.
    OverMemoryBudget {
        job: crate::budget::estimate::PreflightJob,
        refusal: crate::budget::estimate::PreflightRefusal,
    },
    /// S2: a stock change breaks a named rule
    /// ([`crate::compute::stock_change::StockChangeRefusal`]). The session
    /// writes nothing.
    StockChangeRefused(#[source] crate::compute::stock_change::StockChangeRefusal),
    /// The project file holds retired keys. Each entry names one key in
    /// the file and what replaced it, or that it is removed. C2: the list
    /// holds EVERY retired key in the file, not only the first. The table
    /// of retired keys is `project_file::RETIRED_KEYS`.
    RetiredKeys(Vec<RetiredKeyFound>),
    /// K3 (ruling Q9): the project file holds a tool fact as a bare value.
    /// The list names EVERY bare key in the file (the F034 style), by path.
    BareToolFacts(Vec<String>),
    /// A toolpath in the project file has no `[setups.toolpaths.operation]`
    /// table, so it has no parameters. The loader refuses it.
    MissingOperation { setup: String, toolpath: String },
    /// The selection of the op refuses (geometry selection P2.4): the
    /// item, the cause and the fix, with the op label. Generation and the
    /// `selection_status` query give the same value. Boxed: the refusal
    /// is 120 bytes, and an unboxed one makes `SessionError` the size of
    /// the refusal, at the `clippy::result_large_err` limit.
    Selection(#[source] Box<crate::selection::SelectionRefusal>),
    /// F029: a tool dimension is outside its domain
    /// ([`ToolConfig::validate`]). Every tool door refuses with it and writes
    /// nothing; a reader that builds a cutter from a stored tool refuses with
    /// it too.
    ToolOutOfDomain {
        /// The tool's name.
        tool: String,
        #[source]
        error: crate::tool::ToolGeometryError,
    },
    /// F015 (operator ruling 1): a setup's `xy_datum` or `z_datum` token
    /// is not one the vocabulary holds. The loader refuses: an unknown Z
    /// datum never falls back to the stock top, because the datum sets
    /// the program Z0.
    UnknownSetupDatum {
        /// The setup's name.
        setup: String,
        /// The key: `xy_datum` or `z_datum`.
        key: &'static str,
        /// The token the file holds.
        token: String,
    },
    /// F053: two sections of one kind carry the same id. An id is EXACT
    /// (P2.4/P2.5), so the loader cannot guess which one a reference means.
    DuplicateId {
        /// The section kind: `tools`, `models`, `setups` or `toolpaths`.
        section: &'static str,
        /// The id that occurs twice.
        id: usize,
    },
    /// W6b (F030, F036, F210): a value is outside the domain of its
    /// entity: an operation config (`compute::domain::validate_operation`),
    /// the stock, the machine, the head or a toolpath shoe. Every door of
    /// that entity and the project loader refuse with it and write nothing.
    OutOfDomain(#[source] crate::compute::domain::DomainRefusal),
    /// F114: Suggest refuses the tool × operation pairing of the toolpath
    /// that `Command::ApplyFeeds` names. The row writes nothing.
    FeedsRefused(#[source] crate::feeds::FeedsError),
}

impl SessionError {
    /// The request field that this refusal names, or `None` when the
    /// refusal names no one field.
    ///
    /// F215: a surface that reports a refused field reads this method.
    /// The match is exhaustive and has no `_` arm, so a new variant
    /// must state its field here before the crate compiles. A refusal
    /// that is not about an index never names `"index"`.
    pub fn field(&self) -> Option<&'static str> {
        match self {
            Self::ToolpathNotFound(_) | Self::StaleCompletion { .. } | Self::NotADrill { .. } => {
                Some("index")
            }
            Self::ToolpathIdNotFound(_) | Self::ToolpathIdMismatch { .. } => Some("toolpath_id"),
            Self::ToolNotFound(_) | Self::ToolInUse(_) | Self::NoTool { .. } => Some("tool_id"),
            Self::SetupNotFound(_) => Some("setup_index"),
            Self::ModelNotFound { .. } => Some("model_id"),
            Self::ModelIndexNotFound(_) => Some("model_index"),
            Self::Io(_)
            | Self::TomlParse(_)
            | Self::TomlSerialize(_)
            | Self::ModelLoad { .. }
            | Self::MissingGeometry(_)
            | Self::Operation(_)
            | Self::OperationFailed(_)
            | Self::ObstacleRefused(_)
            | Self::Obstacle(_)
            | Self::Simulation(_)
            | Self::CollisionCheck(_)
            | Self::Export(_)
            | Self::InvalidParam(_)
            | Self::NotACamProject(_)
            | Self::UnsupportedFormatVersion { .. }
            | Self::UnsupportedSetup(_)
            | Self::GeneratedEmpty(_)
            | Self::StaleSimulation { .. }
            | Self::StalePlanStock { .. }
            | Self::StaleHolderCheck { .. }
            | Self::OverMemoryBudget { .. }
            | Self::StockChangeRefused(_)
            | Self::RetiredKeys(_)
            | Self::BareToolFacts(_)
            | Self::MissingOperation { .. }
            | Self::Selection(_)
            | Self::ToolOutOfDomain { .. }
            | Self::UnknownSetupDatum { .. }
            | Self::DuplicateId { .. }
            | Self::OutOfDomain(_)
            | Self::FeedsRefused(_) => None,
        }
    }

    /// F055: the [`Self::ModelNotFound`] refusal for `id`, with the model
    /// ids of `session` in project order.
    pub(crate) fn model_not_found(id: ModelId, session: &ProjectSession) -> Self {
        Self::ModelNotFound {
            id,
            known: session.models.iter().map(|m| m.id).collect(),
        }
    }

    /// The [`Self::ToolOutOfDomain`] refusal for `tool`, as a `map_err`
    /// argument.
    pub(crate) fn out_of_domain(
        tool: &ToolConfig,
    ) -> impl FnOnce(crate::tool::ToolGeometryError) -> Self + '_ {
        move |error| Self::ToolOutOfDomain {
            tool: tool.name.clone(),
            error,
        }
    }
}

/// F029: check a tool at a session door. Refuses with
/// [`SessionError::ToolOutOfDomain`].
pub(crate) fn validate_tool(tool: &ToolConfig) -> Result<(), SessionError> {
    tool.validate().map_err(SessionError::out_of_domain(tool))
}

/// F029: build the cutter of a stored tool, or refuse with
/// [`SessionError::ToolOutOfDomain`].
pub(crate) fn session_cutter(
    tool: &ToolConfig,
) -> Result<crate::tool::ToolDefinition, SessionError> {
    crate::compute::cutter::build_cutter(tool).map_err(SessionError::out_of_domain(tool))
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::TomlParse(e) => write!(f, "TOML parse error: {e}"),
            Self::TomlSerialize(e) => write!(f, "TOML serialize error: {e}"),
            Self::ModelLoad { name, detail } => {
                write!(f, "Failed to load model '{name}': {detail}")
            }
            Self::ToolpathNotFound(index) => write!(f, "Toolpath {index} not found"),
            Self::ToolpathIdNotFound(id) => write!(f, "Toolpath id {id} not found"),
            Self::ToolpathIdMismatch { index, id } => write!(
                f,
                "Toolpath {index} does not carry id {id}: the index is stale. Read the \
                 toolpath list again."
            ),
            Self::NotADrill { index, operation } => write!(
                f,
                "Toolpath {index} is a {operation}, not a Drill. A Bore copies the \
                 selection of a Drill only."
            ),
            Self::ToolNotFound(id) => write!(f, "Tool {} not found", id.raw()),
            Self::NoTool { toolpath, state } => {
                write!(f, "Toolpath {toolpath}: {state}. {CHOOSE_A_TOOL_FIX}")
            }
            Self::SetupNotFound(id) => write!(f, "Setup {id} not found"),
            Self::ToolInUse(id) => write!(f, "Tool {} is still referenced by toolpaths", id.raw()),
            Self::MissingGeometry(msg) => write!(f, "Missing geometry: {msg}"),
            Self::ModelNotFound { id, known } => {
                let known: Vec<String> = known.iter().map(|m| m.raw().to_string()).collect();
                write!(
                    f,
                    "Model id {} not found; project model ids: [{}]",
                    id.raw(),
                    known.join(", ")
                )
            }
            Self::ModelIndexNotFound(index) => write!(f, "Model index {index} not found"),
            // The prefix is the text that `OperationFailed(e.to_string())`
            // gave before F054, so no surface text changes.
            Self::Operation(e) => write!(f, "Operation failed: {e}"),
            Self::OperationFailed(msg) => write!(f, "Operation failed: {msg}"),
            Self::Obstacle(e) => write!(f, "Operation failed: {e}"),
            // The prefix is the text of `InvalidParam`, which the obstacle
            // doors gave before F054.
            Self::ObstacleRefused(refusal) => write!(f, "Invalid parameter: {refusal}"),
            Self::Simulation(e) => write!(f, "Simulation error: {e}"),
            Self::CollisionCheck(e) => write!(f, "Collision check error: {e}"),
            // No prefix: the refusal text starts "G-code export refused".
            Self::Export(refusal) => write!(f, "{refusal}"),
            Self::InvalidParam(msg) => write!(f, "Invalid parameter: {msg}"),
            Self::NotACamProject(detail) => write!(f, "Not an rs_cam project: {detail}"),
            Self::UnsupportedFormatVersion { found } => write!(
                f,
                "Project format version {found} is not supported. rs_cam reads format_version 3."
            ),
            Self::UnsupportedSetup(msg) => write!(f, "Unsupported setup: {msg}"),
            // No prefix: the message is already a full operator-facing
            // sentence naming the toolpath and the operation, and a
            // "Generated empty: " prefix would only push the toolpath name
            // further from the start of a truncated GUI badge.
            Self::GeneratedEmpty(msg) => write!(f, "{msg}"),
            Self::StaleCompletion {
                index,
                submitted,
                current,
            } => write!(
                f,
                "Toolpath {index} changed while it was generating: the \
                 result answers revision {submitted} and the toolpath is \
                 at revision {current}. Generate it again."
            ),
            Self::StaleSimulation { submitted, current } => write!(
                f,
                "The project changed while it was simulating: the run \
                 answers simulation epoch {submitted} and the project is \
                 at epoch {current}. Simulate it again."
            ),
            Self::StalePlanStock { upto, miss } => write!(
                f,
                "The project changed while the plan carved the stock before \
                 toolpath {}: {miss:?}. Run the plan again.",
                upto.raw()
            ),
            Self::StaleHolderCheck { toolpath } => write!(
                f,
                "The project changed while the holder check of toolpath {} ran. \
                 Check it again.",
                toolpath.raw()
            ),
            Self::OverMemoryBudget { job, refusal } => f.write_str(&refusal.describe(*job)),
            Self::StockChangeRefused(refusal) => write!(f, "Stock change refused: {refusal}"),
            Self::RetiredKeys(found) => {
                write!(f, "The project file uses {} retired key(s).", found.len())?;
                for key in found {
                    write!(f, " '{}': {}.", key.path, key.replacement)?;
                }
                Ok(())
            }
            Self::BareToolFacts(paths) => write!(
                f,
                "The project file: {}",
                crate::compute::tool_config::bare_facts_text(paths)
            ),
            Self::MissingOperation { setup, toolpath } => write!(
                f,
                "Toolpath '{toolpath}' in setup '{setup}' has no [setups.toolpaths.operation] \
                 table. rs_cam does not invent the parameters of a toolpath."
            ),
            // No prefix: the refusal is one sentence that starts with the
            // op label and ends with the fix.
            Self::Selection(refusal) => write!(f, "{refusal}"),
            Self::ToolOutOfDomain { tool, error } => {
                write!(f, "Tool '{tool}' refused: {error}")
            }
            Self::UnknownSetupDatum { setup, key, token } => write!(
                f,
                "Setup '{setup}' has unknown {key} '{token}'. The datum sets the program \
                 zero, so rs_cam does not guess it. Valid {key} values: {}.",
                if *key == "z_datum" {
                    "stock_top, table, manual, offset:<mm>"
                } else {
                    "corner_fl, corner_fr, corner_bl, corner_br, center, pins, manual"
                }
            ),
            Self::DuplicateId { section, id } => write!(
                f,
                "Two [[{section}]] entries carry id {id}. An id names exactly one entry; \
                 give each entry its own id."
            ),
            Self::OutOfDomain(refusal) => write!(f, "{refusal}"),
            Self::FeedsRefused(refusal) => write!(f, "{refusal}"),
        }
    }
}

/// F054: an operation error keeps its type. A selection refusal is
/// [`SessionError::Selection`] on every path (P2.4: generation and the
/// `selection_status` query give the same value); every other error is
/// [`SessionError::Operation`].
impl From<crate::compute::execute::OperationError> for SessionError {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "pass-through: every other variant keeps its own value (named: OperationError::Selection)"
    )]
    fn from(e: crate::compute::execute::OperationError) -> Self {
        match e {
            crate::compute::execute::OperationError::Selection(refusal) => Self::Selection(refusal),
            other => Self::Operation(other),
        }
    }
}

// ── Loaded state types ─────────────────────────────────────────────────

/// Geometry loaded from a model file.
pub(crate) enum LoadedGeometry {
    Mesh(TriangleMesh),
    /// The items of a drawing (DXF, SVG), each with its layer (P2.1), and
    /// the join report of the import (P4.8).
    Drawing(ItemSet, crate::io::ImportReport),
    /// Mesh + BREP face groups (STEP / CAD models). The enriched form
    /// is required for face-selective operations; downgrading to a
    /// flat `Mesh` silently strips topology and breaks face pickers.
    /// Only constructed when the `step` cargo feature is on; the
    /// match arm consuming it is also gated, but the variant lives
    /// outside the cfg so callers needn't sprinkle cfg-pattern matches.
    #[cfg_attr(
        not(feature = "step"),
        expect(
            dead_code,
            reason = "only the `step` feature constructs this variant; without it the variant is dead by design, as the doc above says"
        )
    )]
    Enriched(EnrichedMesh),
}

/// A loaded model with its geometry.
///
/// The record derives `Debug` and `Clone` because
/// [`Command::AddModel`] carries one and the generated `Command` enum
/// derives both. A clone copies the `Arc` on each geometry field, not
/// the geometry behind it.
#[derive(Debug, Clone)]
pub struct LoadedModel {
    pub id: ModelId,
    pub name: String,
    pub mesh: Option<Arc<TriangleMesh>>,
    /// The pickable 2D items of the source (P2.1): DXF and SVG drawing
    /// items, STEP faces and edges. R-A: a mesh model (STEP or STL) also
    /// holds its part outline, last. The session binds them to
    /// `SourceRef::Model(id)` (`bind_items`).
    pub items: Arc<ItemSet>,
    /// Original file path (for save round-trip).
    pub path: std::path::PathBuf,
    /// File kind (stl, svg, dxf, step).
    pub kind: Option<ModelKind>,
    /// Assumed units of the source file (determines scale factor to mm).
    pub units: Option<ModelUnits>,
    /// Enriched mesh with BREP face groups (for STEP/CAD models).
    pub enriched_mesh: Option<Arc<EnrichedMesh>>,
    /// Percentage of inconsistent winding edges. `None` if not STL.
    pub winding_report: Option<f64>,
    /// Load/import failure preserved so broken references can round-trip.
    pub load_error: Option<String>,
    /// The import options of the model (P4.8): the join tolerance. The
    /// project file stores them, and every re-import (reload, rescale,
    /// relink) reads the file with them. KEPT on a refresh, like `units`.
    pub import_options: crate::io::ImportOptions,
    /// What the join of open pieces did at the last import (P4.8), per
    /// layer. `None` for a mesh, a STEP model or a failed load. Not saved:
    /// each load computes it.
    pub import_report: Option<crate::io::ImportReport>,
    /// The edit ledger of a drawing (P4.9): the join and close acts of the
    /// user, the items of the import door they replay on, and the outcome
    /// of each edit. The project file stores the edits. KEPT on a refresh
    /// (like `units`): `adopt_geometry` replays them on the fresh items.
    /// `Default` is the empty ledger, which changes nothing.
    pub drawing: crate::selection::DrawingLedger,
}

impl LoadedModel {
    /// Load a model directly from a file path, using the SAME geometry
    /// pipeline as the project loader (STL/SVG/DXF/STEP dispatch, unit
    /// scaling, BREP enrichment) — added for the registry-driven CLI
    /// `run` subcommand (T9). One-off model loads should come through
    /// here rather than re-rolling the format dispatch.
    ///
    /// `kind`/`units` of `None` infer from the file extension / assume
    /// millimeters, matching the project loader's defaults. The import
    /// options are the defaults (P4.8): the batch CLI sets none. Relative
    /// paths resolve against `base_dir`.
    pub fn from_file(
        id: ModelId,
        name: &str,
        path: &std::path::Path,
        kind: Option<ModelKind>,
        units: Option<ModelUnits>,
        base_dir: &std::path::Path,
    ) -> Result<Self, SessionError> {
        let section = project_file::ProjectModelSection {
            id: Some(id),
            path: path.to_string_lossy().into_owned(),
            name: name.to_owned(),
            kind,
            units,
            import: crate::io::ImportOptions::default(),
            drawing_edits: Vec::new(),
        };
        let resolved_kind = kind.or_else(|| crate::io::infer_kind_from_path(path));
        let geometry = project_file::load_model_geometry(&section, base_dir)?;
        // C13: one builder. This arm used to spell the three geometry
        // cases out again, and it wrote `winding_report: None` for a mesh.
        Ok(crate::io::model_from_geometry(
            geometry,
            id,
            name.to_owned(),
            path,
            resolved_kind,
            units,
            section.import,
        ))
    }

    /// Construct a placeholder model for a file that failed to load.
    ///
    /// The path, name, kind, units and import options are preserved so the
    /// broken reference can round-trip through save/load.
    pub fn placeholder(
        id: ModelId,
        path: std::path::PathBuf,
        name: String,
        kind: ModelKind,
        units: ModelUnits,
        import_options: crate::io::ImportOptions,
        load_error: String,
    ) -> Self {
        Self {
            id,
            name,
            mesh: None,
            items: Arc::new(ItemSet::default()),
            path,
            kind: Some(kind),
            units: Some(units),
            enriched_mesh: None,
            winding_report: None,
            load_error: Some(load_error),
            import_options,
            import_report: None,
            drawing: crate::selection::DrawingLedger::default(),
        }
    }

    /// Adopt the geometry a fresh import produced, keeping this record's
    /// identity.
    ///
    /// **KEPT**: `id`, `name`, `units`. Every `ToolpathConfig::model_id`
    /// names the id, so the operations built on this model survive the
    /// refresh. The name is the operator's label, not the file's. The
    /// declared units describe the operator's source rather than the bytes
    /// on disk — and `io::load_model_file` reports `Millimeters` for a STEP
    /// file whatever the record declares, so a door that CHANGES the units
    /// sets them itself, after this call.
    ///
    /// **KEPT** too (P4.9): the edits of `drawing`. The record replays
    /// them on the fresh door items at the record's `units`, and the door
    /// items and the outcomes are REPLACED. A door that changes the units
    /// sets them BEFORE this call, so the replay reads the new scale.
    ///
    /// **REPLACED**: every field the file content determines — `mesh`,
    /// `items`, `enriched_mesh`, `winding_report`, `load_error`,
    /// `import_report` — plus `import_options` (P4.8), so the record always
    /// states the options that made its geometry: a refresh door imports
    /// with the record's options, and a change of options is a re-import
    /// with the new ones. Also `path` and `kind`, which name
    /// the file the geometry came from. A reload and a rescale re-import the
    /// path and kind they were given, so those two do not move there; a
    /// relink points the record at a different file, and they do.
    ///
    /// G-RELOADTARGETS (F4.4). Three GUI doors refresh a model record in
    /// place — rescale, reload and relink — and each hand-copied its own
    /// subset of these fields. Two of the three left `drill_targets` and
    /// `layers` behind, so the previous import's targets survived beside the
    /// new polygons. A drill operation reads the record at generation time,
    /// so a reloaded drawing drilled the previous version's holes.
    ///
    /// The destructuring is the guard. Add a field to `LoadedModel` and this
    /// function stops compiling until someone decides which side of the
    /// split it belongs on. Three hand-written copies could not offer that.
    pub fn adopt_geometry(&mut self, fresh: Self) {
        let Self {
            mesh,
            items,
            path,
            kind,
            enriched_mesh,
            winding_report,
            load_error,
            import_report,
            import_options,
            drawing: fresh_drawing,
            id: _,
            name: _,
            units: _,
        } = fresh;
        self.mesh = mesh;
        // P4.9: the door items of the fresh import. The record KEEPS its
        // ledger and replays it on them, so a re-import keeps the edits.
        self.items = fresh_drawing.door_items(&items);
        self.bind_items();
        let edits = self.drawing.edits().to_vec();
        self.replay_drawing_edits(Arc::clone(&self.items), edits);
        self.path = path;
        self.kind = kind;
        self.enriched_mesh = enriched_mesh;
        self.winding_report = winding_report;
        self.load_error = load_error;
        self.import_report = import_report;
        self.import_options = import_options;
    }

    /// Compute the bounding box of the model's geometry.
    ///
    /// For mesh models, returns the stored mesh bbox. For a drawing,
    /// computes the bbox of the drawn rings at Z=0 (`ItemSet::bbox`).
    /// Returns `None` if no geometry is loaded.
    pub fn bbox(&self) -> Option<BoundingBox3> {
        if let Some(mesh) = &self.mesh {
            return Some(mesh.bbox);
        }
        let [min_x, min_y, max_x, max_y] = self.items.bbox()?;
        Some(BoundingBox3 {
            min: crate::geo::P3::new(min_x, min_y, 0.0),
            max: crate::geo::P3::new(max_x, max_y, 0.0),
        })
    }

    /// Bind the items to this model: `SourceRef::Model(self.id)`. Each door
    /// that sets a model id calls this (`io::model_from_geometry`,
    /// `add_model_impl`, the session builder, `adopt_geometry`).
    /// True when the faces of this model are the flat regions of its mesh
    /// (geometry selection P4.7): a mesh with no BREP faces, an STL. A STEP
    /// model gives its faces in `items`; a drawing has no face.
    pub fn faces_are_flat_regions(&self) -> bool {
        self.mesh.is_some() && self.enriched_mesh.is_none()
    }

    /// The items that hold the faces of this model, with no build
    /// (geometry selection P4.7). A model whose faces are in `items` (STEP,
    /// a drawing) gives `items`. A mesh with no BREP faces gives its flat
    /// regions from `maps::geom_cache`, bound to this model, or `None`
    /// when no build has run yet ("computing faces").
    ///
    /// The frame loop reads this. [`Self::face_items_built`] builds.
    pub fn face_items(&self) -> Option<Arc<ItemSet>> {
        match (&self.mesh, self.faces_are_flat_regions()) {
            (Some(mesh), true) => {
                crate::maps::geom_cache::peek_flat_regions(mesh).map(|set| self.bind_faces(&set))
            }
            _ => Some(Arc::clone(&self.items)),
        }
    }

    /// True when the faces of this model can be read now with no build:
    /// always for a model whose faces are in `items`, and for a mesh with
    /// no BREP faces once the flat-region cache holds them (geometry
    /// selection P4.7). It binds nothing, so the frame loop may ask it on
    /// every frame.
    pub fn faces_ready(&self) -> bool {
        match (&self.mesh, self.faces_are_flat_regions()) {
            (Some(mesh), true) => crate::maps::geom_cache::peek_flat_regions(mesh).is_some(),
            _ => true,
        }
    }

    /// The mesh a ray pick tests (SEL-2): the enriched mesh, else the
    /// plain mesh. The two are one `Arc` today; this form does not rely on
    /// it.
    pub fn pick_mesh(&self) -> Option<&Arc<TriangleMesh>> {
        self.enriched_mesh
            .as_ref()
            .map(|enriched| &enriched.mesh)
            .or(self.mesh.as_ref())
    }

    /// True when a ray pick on this model runs on the BVH (SEL-2). It never
    /// builds, so the frame loop may ask it on every frame.
    pub fn pick_index_ready(&self) -> bool {
        self.pick_mesh()
            .is_some_and(|mesh| crate::maps::geom_cache::peek_bvh(mesh).is_some())
    }

    /// The nearest triangle under the ray, in the model frame, with the
    /// contract of [`crate::mesh::ray_pick_triangle`]: `(index, t)`, the
    /// lowest index on a bit-equal `t`, `None` on a miss or with no mesh.
    /// The BVH when cached, else brute force: one answer, two speeds. It
    /// never builds (SEL-2).
    pub fn ray_pick(&self, origin: &P3, dir: &crate::geo::V3) -> Option<(usize, f64)> {
        let mesh = self.pick_mesh()?;
        match crate::maps::geom_cache::peek_bvh(mesh) {
            Some(bvh) => bvh.cast_ray(mesh, origin, dir),
            None => crate::mesh::ray_pick_triangle(mesh, origin, dir),
        }
    }

    /// Every triangle under the ray, sorted by `(t, index)`, in the model
    /// frame: the candidate list of "select other" (E-Q6). The BVH when
    /// cached (`MeshBvh::cast_ray_all`), else brute force with the same
    /// box gate and the same order: one answer, two speeds. It never builds
    /// (SEL-2). The first entry is [`Self::ray_pick`].
    pub fn ray_pick_all(&self, origin: &P3, dir: &crate::geo::V3) -> Vec<(usize, f64)> {
        let Some(mesh) = self.pick_mesh() else {
            return Vec::new();
        };
        if let Some(bvh) = crate::maps::geom_cache::peek_bvh(mesh) {
            return bvh.cast_ray_all(mesh, origin, dir);
        }
        if mesh.bbox.ray_intersect(origin, dir).is_none() {
            return Vec::new();
        }
        let mut hits: Vec<(usize, f64)> = mesh
            .faces
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.ray_intersect(origin, dir).map(|t| (i, t)))
            .collect();
        hits.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        hits
    }

    /// [`Self::face_items`], with a build on a cold cache. Call it where a
    /// build is allowed: generation, an explicit face listing, the GUI job
    /// that fills the cache.
    pub fn face_items_built(&self) -> Arc<ItemSet> {
        match (&self.mesh, self.faces_are_flat_regions()) {
            (Some(mesh), true) => {
                self.bind_faces(&crate::maps::geom_cache::cached_flat_regions(mesh))
            }
            _ => Arc::clone(&self.items),
        }
    }

    /// The items of this model, then the cached flat-region faces bound to
    /// `SourceRef::Model(self.id)`. R-A: the items of a mesh with no BREP
    /// faces hold its part outline, so a selection that names a face keeps
    /// the outline, and the outline keeps its index (0) in `items`.
    fn bind_faces(&self, set: &ItemSet) -> Arc<ItemSet> {
        let source = SourceRef::Model(self.id);
        let faces = set.bound_to(source).unwrap_or_else(|error| {
            // A rebuild of a valid item set with a new source cannot break
            // a shape invariant.
            tracing::error!(model = %self.name, %error, "face bind failed");
            ItemSet::default()
        });
        Arc::new(ItemSet::new(
            self.items.iter().chain(faces.iter()).cloned().collect(),
        ))
    }

    /// Replay `edits` on `door`, the bound items of the import door
    /// (P4.9), and store them as the ledger. The model's items become the
    /// edited items; an empty list gives `door` back, the same `Arc`. A new
    /// item takes the source of its first piece, so the edited set stays
    /// bound. The door is [`Self::door_items`] for a ledger edit, and the
    /// fresh items for a re-import.
    pub(crate) fn replay_drawing_edits(
        &mut self,
        door: Arc<ItemSet>,
        edits: Vec<crate::selection::DrawingEdit>,
    ) {
        let scale = self.drawing_scale();
        self.items = self.drawing.replay(door, edits, scale);
    }

    /// The factor from the file units of the edit ledger to model mm
    /// (P4.9): the declared scale. The ledger stores file units, the frame
    /// of the P4.8 join tolerance, so a rescale changes no stored edit.
    pub fn drawing_scale(&self) -> f64 {
        self.units.map_or(1.0, |units| units.scale_factor())
    }

    /// The model with `edits` as its edit ledger, replayed on its items
    /// (P4.9). The project door calls it right after
    /// `io::model_from_geometry`, so every reader (op, boundary, status,
    /// viewport) sees one item set. An empty list changes nothing.
    #[must_use]
    pub(crate) fn with_drawing_edits(mut self, edits: Vec<crate::selection::DrawingEdit>) -> Self {
        let door = Arc::clone(&self.items);
        self.replay_drawing_edits(door, edits);
        self
    }

    /// The items of the import door, before the ledger edits (P4.9). With
    /// an empty ledger these are `items`.
    pub fn door_items(&self) -> Arc<ItemSet> {
        self.drawing.door_items(&self.items)
    }

    pub(crate) fn bind_items(&mut self) {
        let source = SourceRef::Model(self.id);
        match self.items.bound_to(source) {
            Ok(bound) => self.items = Arc::new(bound),
            // A rebuild of a valid item set with a new source cannot break
            // a shape invariant; the items stay as they are.
            Err(error) => tracing::error!(model = %self.name, %error, "item bind failed"),
        }
    }

    /// The polygon list that the import gave before P2.1: every drawn ring
    /// (loop, path, circle ring) in import order, nested by
    /// `detect_containment` as the import did. `None` when the model holds
    /// no drawing item (a mesh, a STEP model, a model that did not load).
    ///
    /// REFERENCE ONLY (P2.5): no production code reads it. The boundary
    /// reads its selection, the stock changes and obstacles read
    /// `ItemSet::closed_regions`, the pin walls and the model summaries
    /// read `ItemSet::drawing_curves`. The sentries keep it as the frozen
    /// list of the import before P2.1 (a hand-built list stays as given,
    /// and a scaled set nests before the scale).
    pub fn outlines_pre_selection(&self) -> Option<Arc<Vec<Polygon2>>> {
        self.items
            .has_drawing()
            .then(|| self.items.outlines_pre_selection())
    }
}

pub use crate::compute::obstacle::{Obstacle, ObstacleGeometry};

// ── Setup datum (W9 / P-2) ─────────────────────────────────────────────
//
// The datum is how the operator ties the model's origin to the physical
// machine before pressing start. It lived only in the GUI overlay
// (`rs_cam_viz`'s `SetupRuntime`) and had no home on the wire, so every
// save dropped it: set "Z Datum = Machine Table", reload, and the panel
// read "Stock Top" again with nothing in the file to say otherwise. It
// is operator-set and safety-relevant, so it belongs to the project, not
// to a window. `to_key`/`from_key` use the same spellings the viz
// fallback schema already wrote.

/// Which corner of the stock the operator probes for the XY datum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Corner {
    #[default]
    FrontLeft,
    FrontRight,
    BackLeft,
    BackRight,
}

impl Corner {
    pub const ALL: &[Corner] = &crate::all_variants!(Corner:
        FrontLeft, FrontRight, BackLeft, BackRight,
    );

    pub fn label(&self) -> &'static str {
        match self {
            Corner::FrontLeft => "Front-Left",
            Corner::FrontRight => "Front-Right",
            Corner::BackLeft => "Back-Left",
            Corner::BackRight => "Back-Right",
        }
    }

    pub fn to_key(&self) -> &'static str {
        match self {
            Corner::FrontLeft => "fl",
            Corner::FrontRight => "fr",
            Corner::BackLeft => "bl",
            Corner::BackRight => "br",
        }
    }

    /// The corner a `to_key` token names. F015: `None` for any other
    /// token (it used to read as front-left).
    pub fn from_key(s: &str) -> Option<Self> {
        match s {
            "fl" => Some(Corner::FrontLeft),
            "fr" => Some(Corner::FrontRight),
            "bl" => Some(Corner::BackLeft),
            "br" => Some(Corner::BackRight),
            _ => None,
        }
    }
}

/// How the operator establishes XY zero for this setup.
#[derive(Debug, Clone, PartialEq)]
pub enum XYDatum {
    CornerProbe(Corner),
    CenterOfStock,
    AlignmentPins,
    Manual,
}

impl Default for XYDatum {
    fn default() -> Self {
        XYDatum::CornerProbe(Corner::FrontLeft)
    }
}

impl XYDatum {
    pub fn label(&self) -> &str {
        match self {
            XYDatum::CornerProbe(c) => match c {
                Corner::FrontLeft => "Corner Probe (Front-Left)",
                Corner::FrontRight => "Corner Probe (Front-Right)",
                Corner::BackLeft => "Corner Probe (Back-Left)",
                Corner::BackRight => "Corner Probe (Back-Right)",
            },
            XYDatum::CenterOfStock => "Center of Stock",
            XYDatum::AlignmentPins => "Alignment Pins",
            XYDatum::Manual => "Manual",
        }
    }

    pub fn to_key(&self) -> String {
        match self {
            XYDatum::CornerProbe(c) => format!("corner_{}", c.to_key()),
            XYDatum::CenterOfStock => "center".into(),
            XYDatum::AlignmentPins => "pins".into(),
            XYDatum::Manual => "manual".into(),
        }
    }

    /// The XY datum a `to_key` token names. F015: `None` for any other
    /// token (it used to read as the front-left corner probe).
    pub fn from_key(s: &str) -> Option<Self> {
        if let Some(corner) = s.strip_prefix("corner_") {
            Corner::from_key(corner).map(XYDatum::CornerProbe)
        } else {
            match s {
                "center" => Some(XYDatum::CenterOfStock),
                "pins" => Some(XYDatum::AlignmentPins),
                "manual" => Some(XYDatum::Manual),
                _ => None,
            }
        }
    }
}

/// How the operator establishes Z zero for this setup.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ZDatum {
    #[default]
    StockTop,
    MachineTable,
    FixedOffset(f64),
    Manual,
}

impl ZDatum {
    pub fn label(&self) -> String {
        match self {
            ZDatum::StockTop => "Stock Top".into(),
            ZDatum::MachineTable => "Machine Table".into(),
            ZDatum::FixedOffset(z) => format!("Fixed Offset ({z:.1} mm)"),
            ZDatum::Manual => "Manual".into(),
        }
    }

    pub fn to_key(&self) -> String {
        match self {
            ZDatum::StockTop => "stock_top".into(),
            ZDatum::MachineTable => "table".into(),
            ZDatum::FixedOffset(z) => format!("offset:{z}"),
            ZDatum::Manual => "manual".into(),
        }
    }

    /// The Z datum a `to_key` token names. F015 (operator ruling 1):
    /// `None` for any other token, and for an `offset:` whose value is not
    /// a finite number. An unknown token used to read as the stock top and
    /// `offset:<garbage>` as `FixedOffset(0.0)`; both moved the program Z0.
    pub fn from_key(s: &str) -> Option<Self> {
        if let Some(val) = s.strip_prefix("offset:") {
            val.parse::<f64>()
                .ok()
                .filter(|z| z.is_finite())
                .map(ZDatum::FixedOffset)
        } else {
            match s {
                "stock_top" => Some(ZDatum::StockTop),
                "table" => Some(ZDatum::MachineTable),
                "manual" => Some(ZDatum::Manual),
                _ => None,
            }
        }
    }
}

/// How to establish the work coordinate system for a setup.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DatumConfig {
    pub xy_method: XYDatum,
    pub z_method: ZDatum,
    pub notes: String,
}

impl DatumConfig {
    /// True when this is the untouched default — the writer skips the
    /// keys entirely in that case, so old files stay byte-identical.
    pub fn is_default(&self) -> bool {
        *self == DatumConfig::default()
    }
}

/// A setup's orientation and toolpath indices.
///
/// The record derives `Debug` and `Clone` because the GUI setup panel
/// edits a CLONE of it and applies the fields that moved through the
/// `SetSetupFace`, `SetSetupRotation`, `SetSetupDatum` and
/// `SetSetupModels` command rows (WP6).
#[derive(Debug, Clone)]
pub struct SetupData {
    pub id: SetupId,
    pub name: String,
    pub face_up: FaceUp,
    /// Rotation of the stock about the vertical (Z) axis.
    pub z_rotation: ZRotation,
    /// How the operator zeroes the machine for this setup. Persisted
    /// since W9 / P-2; before that it was GUI-only overlay state and
    /// was lost on every save.
    pub datum: DatumConfig,
    /// Models in scope for this setup. **Empty means "all models"** —
    /// it is not the same as an explicit list naming every model, and
    /// it is not derivable from the setup's toolpaths (a toolpath names
    /// exactly one model; the scope is what the operator allowed, not
    /// what got used). Persisted for that reason.
    pub model_ids: Vec<ModelId>,
    /// K1: the obstacles of this setup (fixtures and keep-out zones are
    /// one concept). Values are in this setup's frame. Write the list
    /// through the `AddObstacle`, `ReplaceObstacle` and `RemoveObstacle`
    /// command rows.
    pub obstacles: Vec<Obstacle>,
    /// S2: the stock changes of this setup, applied in order before the
    /// setup's first toolpath. Values are in this setup's frame. Write the
    /// list through the `AddStockChange`, `ReplaceStockChange`,
    /// `MoveStockChange` and `RemoveStockChange` command rows.
    pub stock_changes: Vec<crate::compute::stock_change::StockChange>,
    /// Indices into the session's `toolpath_configs` vec.
    ///
    /// F038: the field is private to `session`. Every index of the
    /// toolpath list is in exactly one setup's list; read it with
    /// [`Self::toolpath_indices`]. The structural doors keep the rule, and
    /// [`ProjectSession::toolpath_partition_holds`] checks it in a debug
    /// build after each command, each load and each builder build.
    toolpath_indices: Vec<usize>,
    /// Optional override for the M0 pause message emitted before this setup.
    /// `None` falls back to the default `Setup change: <name>` text. Used to
    /// instruct the operator (e.g. "Run Z Probe macro then Resume") between
    /// setups; the actual probe / home gcode lives in the sender's macro.
    pub pause_message: Option<String>,
}

impl SetupData {
    /// A setup with no toolpath, no model scope, no obstacle and no stock
    /// change. The other fields take their defaults.
    #[must_use]
    pub fn new(id: SetupId, name: impl Into<String>, face_up: FaceUp) -> Self {
        Self {
            id,
            name: name.into(),
            face_up,
            z_rotation: ZRotation::default(),
            datum: DatumConfig::default(),
            model_ids: Vec::new(),
            obstacles: Vec::new(),
            stock_changes: Vec::new(),
            toolpath_indices: Vec::new(),
            pause_message: None,
        }
    }

    /// The indices into the session's toolpath list that this setup owns,
    /// in run order.
    #[must_use]
    pub fn toolpath_indices(&self) -> &[usize] {
        &self.toolpath_indices
    }
}

/// Provenance stamp for a toolpath the multi-tool finishing planner emitted
/// (`planning/multitool_2026-08-23/ORCHESTRATION_PLAN.md` Phase O item 1).
///
/// Without it a planner-emitted tier is **indistinguishable from a hand-built
/// op** (T3 finding C1), which makes re-planning either impossible or
/// destructive: the reconciler cannot tell which ops it owns and may delete
/// the operator's own work, or leave a stale ladder accumulating beside a new
/// one. `None` — the default, and what every project written before this
/// existed deserializes to — means "the operator built this".
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlannerOrigin {
    /// Which plan run emitted this op. Monotonic within a session; a
    /// re-plan allocates a fresh id so two ladders can never be conflated
    /// even if one survived a removal.
    pub plan_id: u64,
    /// Ladder index, coarse → fine. `0` is the coarsest tool.
    pub tier: u8,
    /// Ladder length the plan was built with, carried so a reader can say
    /// "tier 1 of 2" without holding the rest of the chain.
    pub tier_count: u8,
}

/// Configuration for a single toolpath within the session.
///
/// The record derives `Debug` and `Clone` because
/// [`Command::ReplaceToolpathConfig`] and [`Command::AddToolpath`] each
/// carry one and the generated `Command` enum derives both. The GUI
/// inspector's projection also clones the stored configuration before it
/// applies the entry's sixteen fields, which is what keeps `id`,
/// `boundary_inherit` and `planner_origin` alive across a panel frame.
#[derive(Debug, Clone)]
pub struct ToolpathConfig {
    pub id: ToolpathId,
    pub name: String,
    pub enabled: bool,
    pub operation: OperationConfig,
    pub dressups: DressupConfig,
    pub heights: HeightsConfig,
    /// R2: the tool of the op, or `None` when the op has no tool. An add
    /// with no project tool that the op accepts makes the op with no tool;
    /// generation and export refuse it (`SessionError::NoTool`) until the
    /// operator sets one. The file writes no `tool_id` key for `None`.
    pub tool_id: Option<ToolId>,
    pub model_id: ModelId,
    /// Raw G-code to emit before this toolpath's moves.
    pub pre_gcode: Option<String>,
    /// Raw G-code to emit after this toolpath's moves.
    pub post_gcode: Option<String>,
    /// Machining boundary configuration.
    pub boundary: BoundaryConfig,
    /// When true, inherit boundary from stock default.
    pub boundary_inherit: bool,
    /// Op-agnostic rest analysis (P2.5): when enabled, runs the rest-depth
    /// detector against this toolpath's own tool as the fine cutter after
    /// generation, attaching `rest_grid` / `rest_regions` to the result —
    /// available to every operation family, not just pencil's `RestDepth`
    /// detector arm. See `compute::config::RestAnalysisConfig`.
    pub rest_analysis: crate::compute::config::RestAnalysisConfig,
    /// Where this toolpath's stock material comes from.
    pub stock_source: StockSource,
    /// Coolant mode for G-code output.
    pub coolant: CoolantMode,
    /// Debug trace options for this toolpath.
    pub debug_options: ToolpathDebugOptions,
    /// Per-dimension provenance of the feeds stored on `operation` — how each
    /// applied value was produced (vendor LUT / formula / manual /
    /// auto-correct). Stamped at write time and read back by the UI instead of
    /// recomputing a fresh lookup. Defaults to all-`None` ("config default").
    pub feeds_provenance: crate::feeds::FeedsProvenance,
    /// `Some` when the multi-tool finishing planner emitted this op. See
    /// [`PlannerOrigin`]; `None` means the operator built it, and is what
    /// every pre-Phase-O project file loads as.
    pub planner_origin: Option<PlannerOrigin>,
    /// H1: the dust shoe setting (Auto, a stated gap, raised, off). It
    /// moves no toolpath: the check and the export read it through the
    /// shoe plan (`ProjectSession::shoe_plan`).
    pub shoe: crate::machine::head::ShoeSetting,
    /// W3k: which of the feed, the spindle speed and the chipload holds
    /// when the operator edits one of the other two (the Feeds tab locks).
    /// It moves no motion; a raw parameter write ignores it.
    pub feeds_lock: crate::feeds::FeedsLock,
}

impl ToolpathConfig {
    /// Every model id this toolpath reads (geometry selection P2.5, DESIGN
    /// 9.2): its own model, every `SourceRef::Model` of its op selection
    /// (rules, picks and excludes: an exclude that stops matching changes
    /// the cut), the Project Curve surface model, and every
    /// `SourceRef::Model` of an ENABLED `BoundarySource::Selection`
    /// boundary. A disabled boundary reads nothing, as before.
    ///
    /// `SourceRef::ToolpathModel` is the own model, which is always in the
    /// set. `SourceRef::Stock` reads no model. A re-import of any model in
    /// the set stales the toolpath (`drop_results_for_model`).
    pub fn models_read(&self) -> std::collections::BTreeSet<ModelId> {
        use crate::selection::SourceRef;
        let mut out = std::collections::BTreeSet::new();
        out.insert(self.model_id);
        let named = |source: SourceRef| match source {
            SourceRef::Model(id) => Some(id),
            SourceRef::ToolpathModel | SourceRef::Stock => None,
        };
        if let Some(selection) = self.operation.selection() {
            out.extend(selection.sources().filter_map(named));
        }
        if let crate::compute::OperationConfig::ProjectCurve(cfg) = &self.operation
            && let Some(surface) = cfg.surface_model_id
        {
            out.insert(surface);
        }
        if self.boundary.enabled
            && let crate::compute::config::BoundarySource::Selection { selection, .. } =
                &self.boundary.source
        {
            out.extend(selection.sources().filter_map(named));
        }
        out
    }

    /// A signature of the fields that decide this toolpath's generated
    /// geometry.
    ///
    /// Two configurations with the same signature generate the same path,
    /// so a difference across a write is exactly the condition that must
    /// drop the cached result. Name, coolant, pre and post G-code and the
    /// debug options are deliberately absent — editing them dirties the
    /// project but changes no motion (R0.1 §4.3). `enabled` is absent
    /// too: its own transition keeps the toggled operation's result for a
    /// re-enable.
    ///
    /// Serialized rather than compared field by field because
    /// [`OperationConfig`], [`HeightsConfig`] and [`DressupConfig`] are
    /// not `PartialEq`.
    ///
    /// **This is the one definition.** WP5 moved it out of the GUI
    /// inspector (`rs_cam_viz/src/ui/properties/mod.rs`), where it was a
    /// free function with two callers. Both callers ask the question here
    /// now: [`Command::ReplaceToolpathConfig`] gates its invalidation on
    /// it, and the feeds Apply funnel
    /// (`controller/events/mod.rs::apply_feeds_through_funnel`) compares
    /// it either side of its own write before it calls
    /// [`ProjectSession::invalidate_toolpath_inputs`]. The two routes
    /// agree because they share this method.
    ///
    /// F065: destructured with no `..`, so a new field is a compile error
    /// here until someone decides whether it moves motion. A serialise
    /// failure is a defect: it used to fold to an empty string, so two
    /// different configs could read as equal and keep a stale result.
    pub fn generation_inputs_signature(&self) -> String {
        let Self {
            operation,
            dressups,
            heights,
            boundary,
            rest_analysis,
            tool_id,
            model_id,
            stock_source,
            // The id names the row; it moves no motion.
            id: _,
            // R0.1 §4.3: these dirty the project but move no motion.
            name: _,
            coolant: _,
            pre_gcode: _,
            post_gcode: _,
            debug_options: _,
            // Its own transition keeps the toggled result for a re-enable.
            enabled: _,
            // Only the project file reads it; generation reads `boundary`.
            boundary_inherit: _,
            // Records how the feeds on `operation` were made; the feeds
            // themselves are in `operation`.
            feeds_provenance: _,
            // Names the planner that emitted the op; it moves no motion.
            planner_origin: _,
            // H1: the shoe moves no toolpath (the field doc above).
            shoe: _,
            // W3k: the lock decides what the next GUI edit writes; the
            // feeds themselves are in `operation`.
            feeds_lock: _,
        } = self;
        format!(
            "{}|{}|{}|{:?}|{:?}|{}|{}|{:?}",
            signature_json(operation),
            signature_json(dressups),
            signature_json(heights),
            boundary,
            rest_analysis,
            // R2: an op with no tool signs as "none".
            tool_id.map_or_else(|| "none".to_owned(), |id| id.to_string()),
            model_id,
            stock_source,
        )
    }
}

/// The serde-json text of one part of
/// [`ToolpathConfig::generation_inputs_signature`].
fn signature_json<T: serde::Serialize>(value: &T) -> String {
    #[expect(
        clippy::expect_used,
        reason = "the three parts (`OperationConfig`, `DressupConfig`, `HeightsConfig`) derive `Serialize` and hold no map, so serde-json cannot refuse them (it refuses only a non-string map key or a custom impl's error). `tests/a_signature_serialises_every_op_f065.rs` signs the default of every operation type."
    )]
    serde_json::to_string(value).expect("a generation input always serialises (F065)")
}

/// Result of generating a single toolpath.
///
/// `op_data` carries either a plain [`crate::trace::toolpath_spans::AnnotatedToolpath`]
/// or a [`crate::ops::drill_op::DrillOp`] + `AnnotatedToolpath` pair (the
/// dual-representation invariant from §6.E of the dexel-fidelity roadmap).
/// Spans on the annotated toolpath are emitted by operation generators;
/// transforms (dressups, boundary clip, TSP, arc-fit, feed optimisation)
/// either remap them or set
/// [`AnnotatedToolpath::spans_valid`](crate::trace::toolpath_spans::AnnotatedToolpath::spans_valid)
/// to `false` when they can't.
///
/// The record derives `Debug` and `Clone` because
/// [`Command::AdoptResult`] carries one and the generated `Command` enum
/// derives both. A clone copies the `Arc` on the annotated toolpath, not
/// the geometry behind it.
#[derive(Debug, Clone)]
pub struct ToolpathComputeResult {
    pub op_data: crate::ops::drill_op::OpData,
    pub stats: ToolpathStats,
    pub debug_trace: Option<ToolpathDebugTrace>,
    /// CMP-23: an `Arc`, not an owned value, so a `SimulationRequest` built
    /// twice from the same result hands the S5 prefix memo the SAME pointer.
    /// `EntryKey` keys this by `Weak` identity; a fresh `Arc::new(t.clone())`
    /// per request build made the memo miss on every session ladder round.
    pub semantic_trace: Option<Arc<ToolpathSemanticTrace>>,
    /// W2.5 (D10): the feed stage the slot holds. Generation stores
    /// `Dressed`; the modulation pass sets `Modulated` when it rewrites the
    /// feeds. A pass that changes no feed keeps the tag the slot had.
    pub provenance: ResultProvenance,
    /// CONTRACT K8 (feeds contract P5b, ruling Q7): the facts this
    /// toolpath used and how each is known. A required field with no
    /// `Default` (lead decision D3: not on `Produced`, the kernel side
    /// channel). Generation builds it in `JobPhases::finish`.
    pub lineage: Arc<crate::trace::lineage::Lineage>,
}

impl ToolpathComputeResult {
    /// Convenience accessor for the linearized annotated toolpath.
    /// Returns a reference regardless of whether `op_data` is the plain
    /// `Toolpath` or the `DrillOp` variant.
    pub fn annotated(&self) -> &Arc<crate::trace::toolpath_spans::AnnotatedToolpath> {
        self.op_data.annotated()
    }

    /// Convenience accessor for the underlying [`Toolpath`].
    pub fn toolpath(&self) -> &Toolpath {
        &self.op_data.annotated().toolpath
    }

    /// First-class drill-op view, if this is a drilling operation.
    pub fn drill_op(&self) -> Option<&Arc<crate::ops::drill_op::DrillOp>> {
        self.op_data.drill_op()
    }

    /// True if this result represents a drilling operation
    /// (`OperationConfig::Drill` or `AlignmentPinDrill`).
    pub fn is_drill_op(&self) -> bool {
        self.op_data.is_drill_op()
    }
}

/// Summary of a toolpath for listing.
///
/// Stays `pub`: `ProjectSession::list_toolpaths` returns it, so a
/// crate-private form raises `private_interfaces` (S29, 2026-09-16).
#[derive(serde::Serialize)]
pub struct ToolpathSummary {
    pub index: usize,
    pub id: ToolpathId,
    pub name: String,
    pub operation_label: String,
    pub enabled: bool,
    pub tool_name: String,
}

/// Summary of a tool for listing.
///
/// UX dial-in A8 — `diameter` is the cutter's named (tip) diameter. The
/// LUT chipload lookup uses an *effective* diameter that depends on
/// engagement depth ([`crate::feeds::ToolGeometryHint::engaged_diameter_at_doc`]
/// for the LUT row, `feeds::effective_diameter` (P15: the cutter's width)
/// for the contact circle chip thinning uses), which can differ
/// substantially for tapered / ball / bullnose tools. Geometry context is
/// included so
/// consumers can correlate the named diameter with the effective
/// LUT-lookup diameter rather than reading a single number that doesn't
/// tell the whole story.
///
/// Stays `pub`: `ProjectSession::list_tools` returns it, and
/// `rs_cam_cli::project` reads that return (S29, 2026-09-16).
#[derive(serde::Serialize)]
pub struct ToolSummary {
    pub id: ToolId,
    pub name: String,
    pub tool_type: ToolType,
    /// Named cutter diameter (mm). For tapered / ball tools this is the
    /// tip diameter; the LUT-effective diameter scales up with axial
    /// depth.
    pub diameter: f64,
    /// Cutting flute length (mm) — sets the upper bound on engagement
    /// depth and on how much a tapered tool's effective diameter can
    /// grow.
    pub cutting_length: f64,
    /// Taper half-angle in degrees (TaperedBallNose only — 0 for other
    /// tools).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub taper_half_angle_deg: f64,
    /// Corner radius (mm) for BullNose tools — 0 for endmills / vbits.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub corner_radius_mm: f64,
    /// Included angle (degrees) for V-bits — 0 for non-V tools.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub included_angle_deg: f64,
    /// Flute count — used by both feeds/speeds and chipload-per-tooth.
    pub flute_count: u32,
    /// The flute direction. It declares the tool's cutter series for the
    /// vendor lookup (`feeds::series`, ruling 2026-10-31): `up_cut` is a
    /// generic tool that reads the standard rows first.
    pub cut_direction: crate::compute::tool_config::BitCutDirection,
    /// The size as a person reads it, from [`ToolConfig::size_label`]:
    /// `Ø` prefixes a diameter and `R` a radius, for example
    /// "tip Ø2.00 mm (R1.00), shank Ø6.00". The numeric fields above stay
    /// the wire; this string is for display only.
    pub size_label: String,
    /// The unit `size_label` is written in: the tool's stored unit, else
    /// the one its name implies (`ToolConfig::effective_size_units`).
    /// Display only; every numeric field stays in mm.
    pub size_units: crate::compute::tool_config::SizeUnits,
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

/// Options for running simulation.
pub struct SimulationOptions {
    /// The cell size of the tri-dexel stock. `ProjectSession::resolution_mm`
    /// resolves it with the rule the stored project value uses (F020).
    /// Pass `session.simulation_resolution()` to simulate at the project cell.
    pub resolution: SimulationResolution,
    /// Toolpath IDs to skip.
    pub skip_ids: Vec<ToolpathId>,
    /// F-035: when `true` **and** the active `MachineProfile` carries
    /// `kinematics`, the simulator builds a per-move `PredictedFeedMap`
    /// (peak achievable feed under accel/jerk limits) and the
    /// chipload + power gates consume that predicted feed instead of
    /// the commanded `feed_rate_mm_min` on each sample.
    ///
    /// Default `true` since P20c (2026-11-08, operator goal "all limits
    /// should run through all moves": the checks grade the feed the
    /// machine reaches). With kinematics absent, gate evaluation reads the
    /// commanded feed. The smoke instrument sets it `false` to keep its
    /// baseline.
    ///
    /// The bug this catches: hobby-class controllers decelerate
    /// through corners. Commanded 4000 mm/min, achieved 2000 mm/min,
    /// chipload gate at 2000 fires `Exceeds_LOW` (rubbing / burning)
    /// while the gate at 4000 reads `Within`. See
    /// `planning/acceptance_loop/findings/F-035-predicted-feed-in-gates.md`.
    pub use_predicted_feed_in_gates: bool,
    /// F-036b: when `true`, the simulator runs a post-sim modulation pass
    /// that rewrites per-move `feed_rate` on every cutting move so the
    /// commanded chipload-per-tooth lands inside the LUT band's
    /// geometric midpoint (corrected for chip thinning) — Fusion HSM's
    /// "adaptive feed control" equivalent.
    ///
    /// **Default `true` since 2026-08-13 — Checkpoint J-3 (operator,
    /// BINDING).** It was `false`. The flip is the second half of the
    /// Checkpoint J ruling: J-1 retired Suggest's blind pre-simulation
    /// feed lift (see the retirement note in [`crate::feeds::predict`]),
    /// and this is where the lift now lives — a correction made from a
    /// **measured** gate observation instead of an operation-family
    /// constant. Measured on A-5's four fixtures: Suggest's shipped feed
    /// is `Within` 2/4 unmodulated and **4/4 modulated**.
    ///
    /// **Correction, same commit (rule 5 — a changed instrument makes its
    /// own docstring a lie you then cite).** This doc used to say
    /// modulation fires only "when the active `MachineProfile` carries
    /// `kinematics`". That is **false**.
    /// `ProjectSession::apply_adaptive_feed_modulation` calls
    /// `self.machine.effective_kinematics()` — the generic-wood-router
    /// fallback — explicitly "so it applies on every machine, matching
    /// the strategy advisor". Every built-in `MachineProfile` preset has
    /// `kinematics: None`, so under the old claim A-5's modulated arms
    /// could not have fired; they did, on a default profile.
    ///
    /// What DOES gate it: chipload TARGETING requires a vendor
    /// `ChiploadBand` (LUT `chip_load_min_mm` + `chip_load_max_mm`) for the
    /// active `(tool family, material, op family, pass role, diameter)`
    /// tuple. Since 2026-09-19 (wanaka200 IMPLEMENTATION_PLAN work item
    /// A), a toolpath with no band modulates BANDLESS — machine
    /// cutting ceiling + geometric plunge guard — instead of skipping.
    /// A simulation with no cut trace still falls through as a no-op.
    ///
    /// **Consumer census taken at the flip** — no shipped surface changed
    /// behaviour, because not one of them inherits this default:
    /// * GUI **and** MCP pin `true` already, at
    ///   `rs_cam_viz/src/controller/events/compute.rs`. Note they never
    ///   call `ProjectSession::run_simulation` at all — the dexel sim
    ///   runs through `compute::simulate::run_simulation_with_phase`,
    ///   whose request type carries no modulation fields, and modulation
    ///   arrives as a main-thread post-pass (`modulate_simulation_trace`).
    /// * CLI `project.rs` builds a full struct literal whose field comes
    ///   from `--adaptive-feed-modulation`. **That flag defaulted `false`
    ///   at the census and defaults `true` since (g1)**
    ///   (`crates/rs_cam_cli/src/project.rs`), so the GUI/CLI divergence
    ///   this bullet recorded is gone; J-3 ruled the library default only,
    ///   and (g1) closed the CLI side separately. Corrected 2026-09-08
    ///   (found alongside G-AIRDENOM).
    /// * CLI `smoke.rs` pins `false` in a full struct literal, to protect
    ///   the smoke baseline.
    ///
    /// The algorithm itself lives in
    /// `crate::dressup::feed_modulation::adaptive_feed_modulate`; see
    /// `planning/acceptance_loop/findings/F-036b-feed-modulation-flag-plumbing.md`.
    pub adaptive_feed_modulation: bool,
    /// F-039 — which modulation algorithm runs when
    /// `adaptive_feed_modulation == true`.
    ///
    /// `ConstrainedMax` (the new default) solves the per-move
    /// constrained optimisation problem (chipload-max / deflection-
    /// max / power-max / machine-max / kinematic-reach / chipload-min)
    /// and emits at the binding constraint. `BandMid` is the F-036
    /// "target band-mid" heuristic, kept as a fallback for one
    /// release cycle. Either way, the modulator only fires when the
    /// active `MachineProfile` carries `kinematics` and the LUT has
    /// a chipload band for the toolpath; otherwise both strategies
    /// short-circuit to a no-op.
    pub modulation_strategy: crate::dressup::feed_modulation::ModulationStrategy,
    /// F-039 — the modulator's feed scale. The constrained-max solver
    /// multiplies the smallest candidate feed limit by this value, then
    /// applies the chipload-min floor.
    ///
    /// `1.0` = emit at the binding constraint (production CAM
    /// default — Fusion HSM 100 %). `0.7` = back off 30 % for
    /// safety margin. `1.1` = push 10 % past the limit (NOT
    /// recommended; chipload-min still applies). Ignored when
    /// `modulation_strategy == BandMid` (ruling R4 Q6, 2026-09-24).
    pub modulation_feed_scale: f64,
}

impl Default for SimulationOptions {
    fn default() -> Self {
        Self {
            // F020: not `SimulationResolution::default()` (`Auto`). `Fixed(0.5)`
            // keeps the cell of every `default()` caller.
            resolution: SimulationResolution::Fixed(0.5),
            skip_ids: Vec::new(),
            // P20c: the gates grade the reached feed.
            use_predicted_feed_in_gates: true,
            // Checkpoint J-3, 2026-08-13 (operator, BINDING): was `false`.
            adaptive_feed_modulation: true,
            modulation_strategy:
                crate::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
            modulation_feed_scale: 1.0,
        }
    }
}

// ── Why the simulation went ────────────────────────────────────────────

/// The class of edit that dropped the simulation.
///
/// [`ProjectSession::drop_simulation`] takes one, so a surface can name the
/// real cause of a stale run. Before this type every stale run read
/// "parameters changed", also when a machine import had dropped it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SimulationDropCause {
    /// A toolpath, tool, stock, model or setup edit: the operations that
    /// the simulation carves changed.
    Operations,
    /// The machine profile or its kinematics changed. The run used the old
    /// rates and accelerations.
    Machine,
    /// The post settings that reach the motion changed: the spindle speed,
    /// the rapid rate or the safe Z.
    PostSettings,
    /// The stored simulation resolution changed.
    Resolution,
    /// K1: an obstacle of a setup changed.
    Obstacles,
    /// S2: a stock change of a setup changed. The run carved a stock that
    /// the project no longer starts that setup, or a later one, from.
    StockChanges,
    /// The feed modulation switch of the project changed
    /// (`Command::SetFeedModulation`, operator ruling 2026-11-15). The run
    /// modulated the feeds, or did not, under the other value.
    FeedModulation,
}

impl SimulationDropCause {
    /// The number of variants.
    pub const COUNT: usize = 7;

    /// Every variant, in display order.
    pub const ALL: [Self; Self::COUNT] = crate::all_variants!(SimulationDropCause:
        Operations, Machine, PostSettings, Resolution, Obstacles, StockChanges, FeedModulation,
    );

    /// A short phrase for a stale label, in ASD-STE100.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Operations => "parameters changed",
            Self::Machine => "machine settings changed",
            Self::PostSettings => "post settings changed",
            Self::Resolution => "simulation resolution changed",
            Self::Obstacles => "obstacles changed",
            Self::StockChanges => "stock changes edited",
            Self::FeedModulation => "feed modulation changed",
        }
    }

    const fn slot(self) -> usize {
        match self {
            Self::Operations => 0,
            Self::Machine => 1,
            Self::PostSettings => 2,
            Self::Resolution => 3,
            Self::Obstacles => 4,
            Self::StockChanges => 5,
            Self::FeedModulation => 6,
        }
    }
}

/// A set of [`SimulationDropCause`] values.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SimulationDropCauses {
    bits: u8,
}

impl SimulationDropCauses {
    /// No cause.
    pub const EMPTY: Self = Self { bits: 0 };

    /// Add one cause.
    pub fn insert(&mut self, cause: SimulationDropCause) {
        self.bits |= 1 << cause.slot();
    }

    /// True when the set holds `cause`.
    pub fn contains(self, cause: SimulationDropCause) -> bool {
        self.bits & (1 << cause.slot()) != 0
    }

    /// True when the set holds no cause.
    pub fn is_empty(self) -> bool {
        self.bits == 0
    }

    /// The causes in the set, in display order.
    pub fn iter(self) -> impl Iterator<Item = SimulationDropCause> {
        SimulationDropCause::ALL
            .into_iter()
            .filter(move |cause| self.contains(*cause))
    }

    /// The short labels joined with ", ", or `None` for an empty set.
    pub fn short_label(self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let labels: Vec<&str> = self.iter().map(SimulationDropCause::short_label).collect();
        Some(labels.join(", "))
    }
}

// ── ProjectSession ─────────────────────────────────────────────────────

/// Unified project session that owns state and provides compute methods.
///
/// Use [`ProjectSession::load`] to load from a TOML project file, or
/// [`ProjectSession::from_project_file`] to construct from a parsed file.
///
/// # The clone
///
/// The session derives `Clone`. A caller that needs a private copy of the
/// project clones it.
///
/// **A clone is cheaper than the field list suggests.** Every geometry
/// field is behind an `Arc` and costs a refcount: the model meshes and
/// polygons ([`LoadedModel`]), the annotated toolpath of each cached
/// result ([`ToolpathComputeResult`]), and the simulation's display mesh,
/// checkpoints, cut trace and prior stocks
/// ([`crate::compute::simulate::SimulationResult`]).
/// The copied weight is the simulation's two deviation vectors, which
/// scale with the dexel column population.
///
/// P2: the prior stock of one rest operation that a plan step carved, and
/// the record of how it was made (the record a full simulation of the same
/// request writes). The stock is shared: a clone of the session copies the
/// `Arc`.
#[derive(Clone)]
pub struct PlanSnapshot {
    /// The stock before the consumer carves.
    pub stock: Arc<crate::dexel_stock::TriDexelStock>,
    /// How the stock was made.
    pub source: crate::compute::source_stock::SourceStock,
}

/// The type derives no `Debug`: `SimulationResult` publishes none, by
/// design.
#[derive(Clone)]
pub struct ProjectSession {
    // Project metadata
    pub(crate) name: String,
    pub(crate) stock: StockConfig,
    pub(crate) post: crate::gcode::PostConfig,
    pub(crate) machine: crate::machine::MachineProfile,

    // Loaded state
    pub(crate) models: Vec<LoadedModel>,
    pub(crate) tools: Vec<ToolConfig>,
    pub(crate) setups: Vec<SetupData>,
    pub(crate) toolpath_configs: Vec<ToolpathConfig>,

    // Computed results (keyed by toolpath index)
    pub(crate) results: HashMap<usize, ToolpathComputeResult>,
    /// Operator ruling 2026-10-15: the rest-against-fresh comparisons a
    /// surface asked for, by toolpath id. Only a current one is read
    /// ([`ProjectSession::current_rest_fresh_comparisons`]).
    pub(crate) rest_fresh_comparisons: HashMap<ToolpathId, rest_fresh::RestFreshRecord>,
    /// Row 6c, S2: the last holder check of each toolpath. Only a current
    /// one is read ([`ProjectSession::current_holder_check`]).
    pub(crate) holder_checks: HashMap<ToolpathId, holder_checks::HolderCheckRecord>,
    /// How many holder checks the session has stored. It only grows.
    pub(crate) holder_check_stores: u64,
    /// Per-toolpath generation-input revision, keyed by toolpath index.
    ///
    /// Bumped by [`ProjectSession::drop_result`] — the single site that
    /// removes a cached result because an input changed — and never by
    /// [`ProjectSession::insert_result`], which records an answer rather
    /// than a change. A reader that recorded the revision when it asked
    /// for a generation can therefore tell "this answer is for the config
    /// I asked about" from "the config moved while I waited"; an absent
    /// `results` entry alone cannot say that, because the submit does not
    /// drop it and the drain inserts it. See
    /// `planning/ui_fix_2026-09-09/research/R0.1.md` §4.2.
    ///
    /// Values come from [`Self::next_revision`] and are unique across the
    /// whole session, so an index shift (a removal, a bulk replace) can
    /// invalidate every in-flight comparison by bumping each index.
    pub(crate) toolpath_revision: HashMap<usize, u64>,
    /// Monotonic source of [`Self::toolpath_revision_at`] values. Never reset.
    pub(crate) next_revision: u64,
    /// W1: the last refusal of each toolpath (with its revision) and the
    /// toolpaths that had a result, for [`run_state::toolpath_run_state`].
    /// NOT persisted.
    pub(crate) run_record: run_state::RunRecord,
    /// The stored run and its coverage readings, as one value.
    pub(crate) simulation: Option<result_provenance::StoredSimulation>,
    /// P2: the prior stocks that plan steps carved
    /// ([`Self::carve_plan_stock`], [`Command::AdoptPlanStock`]). It is not a
    /// simulation: no reader of [`Self::simulation_result`] sees it. The
    /// one reader is the read rule `current_prior_snapshot`
    /// (`rest_stock.rs`). `release_simulation` and `drop_simulation` clear
    /// it. NOT persisted.
    pub(crate) plan_stocks: HashMap<ToolpathId, PlanSnapshot>,
    /// How many times an edit has dropped the simulation.
    ///
    /// The generation half of the same rule `toolpath_revision` states:
    /// a run that answers a superseded project state must be refusable.
    /// `next_revision` cannot serve, because `invalidate_machine`,
    /// `set_machine`, `set_machine_kinematics`, `import_machine_settings`,
    /// `set_post_config`, `replace_tools` and `set_toolpath_enabled` all
    /// clear the simulation and move no toolpath revision.
    ///
    /// Bumped by [`Self::drop_simulation`] and by nothing else, so two
    /// edits move it twice. NOT persisted: a load builds a session with no
    /// simulation, and no in-flight run can outlive the process.
    pub(crate) simulation_epoch: u64,
    /// How many simulations the session has stored (W2.5). Bumped by
    /// `store_simulation` and by nothing else. A modulated result names
    /// the run it read; see [`Self::simulation_run`]. NOT persisted.
    pub(crate) simulation_runs: u64,
    /// For each [`SimulationDropCause`] (by slot), the value of
    /// [`Self::simulation_epoch`] just after the last drop with that cause;
    /// 0 when no drop had that cause. A run submitted at epoch `e` was
    /// dropped by every cause with a value above `e`
    /// ([`Self::simulation_drop_causes_since`]). NOT persisted, for the
    /// reason the epoch is not.
    pub(crate) simulation_drop_epochs: [u64; SimulationDropCause::COUNT],
    /// The one stored simulation resolution (G-RESTRES). Every simulation
    /// of the project runs at [`Self::simulation_resolution_mm`]. Saved as
    /// `[job.simulation] resolution_mm`; see [`SimulationResolution`].
    pub(crate) simulation_resolution: SimulationResolution,
    /// The one stored feed modulation switch (operator rulings 2026-11-15:
    /// off, cap only, full; cap only by default). A simulation modulates
    /// the feeds in the mode it states, and not at all while it is off.
    /// Saved as `[job.simulation] feed_modulation`; see
    /// [`FeedModulationSwitch`].
    pub(crate) feed_modulation: FeedModulationSwitch,
    /// The memo behind [`Self::tool_load_report_for`]. Derived data: a clone
    /// starts empty, and the key reads the inputs, not a counter.
    pub(crate) load_report_memo: load_report::LoadReportMemo,
    /// The placements of the stored run against the envelopes, memoised.
    pub(crate) placement_memo: load_report::PlacementMemo,
    /// The memo behind [`Self::selection_status`] (geometry selection
    /// P2.4). Derived data: a clone starts empty, and the key reads the
    /// inputs, not a counter.
    pub(crate) selection_status_memo: selection_status::SelectionStatusMemo,
    /// The memo behind [`Self::emitted_feeds`] (P30-1). Derived data: a
    /// clone starts empty, and the key reads the moves and the post.
    pub(crate) emitted_feeds_memo: emitted_feeds::EmittedFeedsMemo,
    /// The safe envelope of each toolpath (G-ENVMEMO). Derived data: a
    /// clone starts empty, and the key is the text of the envelope input.
    pub(crate) envelope_memo: envelope_memo::EnvelopeMemo,
    /// The memo behind [`Self::export_warnings`] (G-FRAMETIME). Derived
    /// data: a clone starts empty, and the key reads the inputs.
    pub(crate) export_warnings_memo: export_memo::ExportWarningsMemo,
    /// The memo behind [`Self::triage_held`]: the last simulation triage
    /// and the inputs it read. Derived data: NOT persisted, and a clone
    /// starts empty.
    pub(crate) triage_memo: triage_memo::TriageMemo,

    // ID generators (max existing ID + 1)
    pub(crate) next_toolpath_id: usize,
    pub(crate) next_tool_id: usize,
    pub(crate) next_setup_id: usize,
    pub(crate) next_model_id: usize,
}

impl ProjectSession {
    // ── Lifecycle ───────────────────────────────────────────────────

    /// Create an empty session (for untitled / new projects).
    pub fn new_empty() -> Self {
        Self {
            name: String::new(),
            stock: StockConfig::default(),
            post: crate::gcode::PostConfig::default(),
            machine: crate::machine::MachineProfile::default(),
            models: Vec::new(),
            tools: Vec::new(),
            setups: vec![SetupData {
                // The allocator's first setup id; `next_setup_id` starts at 1.
                id: SetupId::mint(0),
                name: "Setup 1".to_owned(),
                face_up: FaceUp::default(),
                z_rotation: ZRotation::default(),
                datum: DatumConfig::default(),
                model_ids: Vec::new(),
                obstacles: Vec::new(),
                stock_changes: Vec::new(),
                toolpath_indices: Vec::new(),
                pause_message: None,
            }],
            toolpath_configs: Vec::new(),
            results: HashMap::new(),
            rest_fresh_comparisons: HashMap::new(),
            holder_checks: HashMap::new(),
            holder_check_stores: 0,
            toolpath_revision: HashMap::new(),
            next_revision: 0,
            run_record: run_state::RunRecord::default(),
            simulation_epoch: 0,
            simulation_runs: 0,
            plan_stocks: HashMap::new(),
            simulation_drop_epochs: [0; SimulationDropCause::COUNT],
            simulation: None,
            simulation_resolution: SimulationResolution::Auto,
            feed_modulation: FeedModulationSwitch::default(),
            load_report_memo: load_report::LoadReportMemo::default(),
            placement_memo: load_report::PlacementMemo::default(),
            selection_status_memo: selection_status::SelectionStatusMemo::default(),
            emitted_feeds_memo: emitted_feeds::EmittedFeedsMemo::default(),
            envelope_memo: envelope_memo::EnvelopeMemo::default(),
            export_warnings_memo: export_memo::ExportWarningsMemo::default(),
            triage_memo: triage_memo::TriageMemo::default(),
            next_toolpath_id: 0,
            next_tool_id: 0,
            next_setup_id: 1,
            next_model_id: 0,
        }
    }

    /// Load a project from a TOML file path.
    ///
    /// The load warnings are discarded. A surface that shows them calls
    /// [`Self::load_with_warnings`].
    pub fn load(path: &Path) -> Result<Self, SessionError> {
        Self::load_with_warnings(path).map(|(session, _)| session)
    }

    /// Load a project, and report what the loader noticed on the way.
    ///
    /// Each warning names something the loader could not do:
    ///
    /// - It could not read a model file.
    /// - It did not know a tool type, so it used an end mill.
    /// - A toolpath names a tool or a model the file does not define.
    ///
    /// None of these fails the load. The GUI shows them in its load
    /// warnings window.
    pub fn load_with_warnings(
        path: &Path,
    ) -> Result<(Self, Vec<ProjectLoadWarning>), SessionError> {
        let content = std::fs::read_to_string(path)?;
        let project = ProjectFile::from_toml_str(&content)?;
        project_file::validate_looks_like_cam_project(&project, Some(path))?;
        let base_dir = path.parent().unwrap_or(Path::new("."));
        let (mut session, warnings) = Self::from_project_file_with_warnings(project, base_dir)?;
        if (session.name == "Untitled" || session.name.trim().is_empty())
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            session.name = stem.to_owned();
        }
        Ok((session, warnings))
    }

    /// Construct a session from a parsed project file.
    pub fn from_project_file(project: ProjectFile, base_dir: &Path) -> Result<Self, SessionError> {
        Self::from_project_file_with_warnings(project, base_dir).map(|(session, _)| session)
    }

    /// Construct a session from a parsed project file, with the warnings
    /// [`Self::load_with_warnings`] describes.
    pub(crate) fn from_project_file_with_warnings(
        project: ProjectFile,
        base_dir: &Path,
    ) -> Result<(Self, Vec<ProjectLoadWarning>), SessionError> {
        let mut warnings = Vec::new();
        let session = project_file::build_session_from_project(project, base_dir, &mut warnings)?;
        session.debug_check_toolpath_partition();
        Ok((session, warnings))
    }

    // ── Queries ────────────────────────────────────────────────────

    /// Project name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Stock configuration.
    pub fn stock_config(&self) -> &StockConfig {
        &self.stock
    }

    /// Bounding box of the stock.
    pub fn stock_bbox(&self) -> BoundingBox3 {
        self.stock.bbox()
    }

    /// S11 (operator ruling 2026-10-23): the refusal of every op while the
    /// stock thickness is not set (a drawing stock), or `None`. Generation
    /// refuses with it, and the diagnostics show it before generation.
    #[must_use]
    pub fn stock_thickness_refusal(&self) -> Option<String> {
        self.stock
            .thickness()
            .is_none()
            .then(|| crate::compute::stock_config::STOCK_THICKNESS_NOT_SET_TEXT.to_owned())
    }

    /// List all toolpaths with summary info.
    pub fn list_toolpaths(&self) -> Vec<ToolpathSummary> {
        self.toolpath_configs
            .iter()
            .enumerate()
            .map(|(idx, tc)| {
                let tool_name = self.tool_name_of(tc);
                ToolpathSummary {
                    index: idx,
                    id: tc.id,
                    name: tc.name.clone(),
                    operation_label: tc.operation.label().to_owned(),
                    enabled: tc.enabled,
                    tool_name,
                }
            })
            .collect()
    }

    /// List all tools with summary info.
    pub fn list_tools(&self) -> Vec<ToolSummary> {
        self.tools
            .iter()
            .map(|t| ToolSummary {
                id: t.id,
                name: t.name.clone(),
                tool_type: t.tool_type,
                diameter: t.diameter,
                cutting_length: t.cutting_length_planning_mm(),
                taper_half_angle_deg: t.taper_half_angle_planning_deg(),
                corner_radius_mm: t.corner_radius_mm.max(t.corner_radius),
                included_angle_deg: t.included_angle,
                flute_count: t.flute_count_planning(),
                cut_direction: t.cut_direction,
                size_label: t.size_label(),
                size_units: t.effective_size_units(),
            })
            .collect()
    }

    /// Get the operation config for a toolpath by index.
    pub fn toolpath_params_at(&self, index: usize) -> Option<&OperationConfig> {
        self.toolpath_configs.get(index).map(|tc| &tc.operation)
    }

    /// The tool with the EXACT id `id`. There is no fallback to
    /// another tool (geometry selection P2.5): a wrong tool is a wrong cut,
    /// so a toolpath that names a missing tool refuses by its id.
    pub fn tool_by_id(&self, id: ToolId) -> Option<&ToolConfig> {
        self.tools.iter().find(|t| t.id == id)
    }

    /// R2: the tool name of `tc` for a list row: the name, "No tool" for
    /// an op with no tool, or the `ToolNotFound` text for an id that names
    /// no tool.
    pub fn tool_name_of(&self, tc: &ToolpathConfig) -> String {
        match tc.tool_id {
            None => NO_TOOL_NAME.to_owned(),
            Some(id) => self
                .tool_by_id(id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| SessionError::ToolNotFound(id).to_string()),
        }
    }

    /// R2: the tool of `tc`, or `None` when it has no tool or its id names
    /// no tool. A reader that must refuse uses `tool_of` (the `NoTool`
    /// refusal with the state text).
    pub fn toolpath_tool(&self, tc: &ToolpathConfig) -> Option<&ToolConfig> {
        tc.tool_id.and_then(|id| self.tool_by_id(id))
    }

    /// The model with the EXACT id `id`. There is no fallback to
    /// another model (geometry selection P2.4): a toolpath that names a
    /// removed model refuses by its id, and never reads the wrong
    /// geometry.
    pub fn model_by_id(&self, id: ModelId) -> Option<&LoadedModel> {
        self.models.iter().find(|m| m.id == id)
    }

    /// Get a computed toolpath result by index.
    pub fn result_at(&self, index: usize) -> Option<&ToolpathComputeResult> {
        self.results.get(&index)
    }

    /// The toolpath's generation-input revision. Changes whenever an edit
    /// dropped its cached result; `0` for a toolpath no edit has touched.
    ///
    /// Read it beside a generation request and compare it when the answer
    /// arrives: an unequal revision means the config moved while the
    /// worker ran, so the answer describes inputs the project no longer
    /// has. See [`Self::toolpath_revision_at`] for why an absent result
    /// cannot answer that question.
    pub fn toolpath_revision_at(&self, index: usize) -> u64 {
        self.toolpath_revision.get(&index).copied().unwrap_or(0)
    }

    /// Get the simulation result, if one has been run.
    pub fn simulation_result(&self) -> Option<&SimulationResult> {
        self.simulation.as_deref()
    }

    /// How many times an edit has dropped the simulation.
    ///
    /// Read it beside a simulation request and hand it back on
    /// [`Command::AdoptSimulation`]. An unequal epoch when the answer
    /// arrives means the project moved while the worker ran, so the run
    /// describes material the project no longer cuts.
    pub fn simulation_epoch(&self) -> u64 {
        self.simulation_epoch
    }

    /// The causes of every simulation drop after a run submitted at
    /// `epoch` (a value of [`Self::simulation_epoch`]).
    ///
    /// Empty when no edit dropped the simulation after that epoch. A
    /// surface reads it to name why a run is stale: "machine settings
    /// changed" and not "parameters changed" after a machine import.
    pub fn simulation_drop_causes_since(&self, epoch: u64) -> SimulationDropCauses {
        let mut causes = SimulationDropCauses::EMPTY;
        for cause in SimulationDropCause::ALL {
            if self
                .simulation_drop_epochs
                .get(cause.slot())
                .is_some_and(|&dropped_at| dropped_at > epoch)
            {
                causes.insert(cause);
            }
        }
        causes
    }

    /// Number of toolpath configs in the session.
    pub fn toolpath_count(&self) -> usize {
        self.toolpath_configs.len()
    }

    /// Number of setups.
    pub fn setup_count(&self) -> usize {
        self.setups.len()
    }

    /// Access all setups (for setup filtering, etc.).
    pub fn list_setups(&self) -> &[SetupData] {
        &self.setups
    }

    /// Get a toolpath config by index.
    pub fn toolpath_config_at(&self, index: usize) -> Option<&ToolpathConfig> {
        self.toolpath_configs.get(index)
    }

    /// Post-processor configuration.
    pub fn post_config(&self) -> &crate::gcode::PostConfig {
        &self.post
    }

    /// Machine profile.
    pub fn machine(&self) -> &crate::machine::MachineProfile {
        &self.machine
    }

    /// All loaded tools.
    pub fn tools(&self) -> &[ToolConfig] {
        &self.tools
    }

    /// All loaded models.
    pub fn models(&self) -> &[LoadedModel] {
        &self.models
    }

    /// Per-model `(model_id, bbox)` lookup table for callers that need
    /// to build a `SuggestContext::model_bbox` per toolpath without
    /// re-walking the model list each iteration. Skips models with no
    /// finite bbox (placeholder rows).
    pub fn collect_model_bboxes(&self) -> Vec<(ModelId, BoundingBox3)> {
        self.models
            .iter()
            .filter_map(|m| m.bbox().map(|b| (m.id, b)))
            .collect()
    }

    /// The bbox of one model, by id — the singular of
    /// [`Self::collect_model_bboxes`].
    ///
    /// Q1: a Suggest call site holds one `model_id` and needs the one
    /// bbox. `None` means the id names no model, or the model carries
    /// no finite geometry (a placeholder row).
    #[must_use]
    pub fn model_bbox_by_id(&self, model_id: ModelId) -> Option<BoundingBox3> {
        self.models.iter().find(|m| m.id == model_id)?.bbox()
    }

    /// All toolpath configurations.
    pub fn toolpath_configs(&self) -> &[ToolpathConfig] {
        &self.toolpath_configs
    }

    /// The project slots of a Suggest call for `tc` (F114): the stock from
    /// the stock bbox and padding, and the bbox of the model `tc` machines.
    /// Lend the context with [`crate::feeds::suggest::SuggestSlots::context`].
    /// The Apply funnel (`Command::ApplyFeeds`) and [`Self::cutter_op_profile`]
    /// both read it, so no door leaves the stock slot empty.
    #[must_use]
    pub fn suggest_slots(&self, tc: &ToolpathConfig) -> crate::feeds::suggest::SuggestSlots {
        crate::feeds::suggest::SuggestSlots::of_toolpath(
            crate::feeds::suggest::StockContext::from_stock_bbox(
                self.stock_bbox(),
                self.stock_config().padding,
            ),
            self.model_bbox_by_id(tc.model_id),
            // P29-9 9b: the Z frame of the toolpath's setup, by the one
            // rule `SetupTransformInfo::is_z_flipped`.
            self.setup_of_toolpath_id(tc.id)
                .and_then(|i| self.setup_z_flipped(i)),
            self.earlier_leave_mm(tc),
        )
    }

    /// P29-9: the project slots of a Suggest call for a NEW op of `op_type`
    /// on `model_id`, added into the setup at `setup_index` (the add door:
    /// `draft_toolpath`, `tool_fit`, the pin drill, the multi-tool tiers).
    /// The setup fact is read from that setup; `None` when the caller adds
    /// into no known setup. The dressups are the registry defaults; the
    /// earlier leave is not known (`NoEarlierOp`). See
    /// [`crate::feeds::suggest::NewOpSlots`].
    #[must_use]
    pub fn new_op_suggest_slots(
        &self,
        op_type: crate::compute::catalog::OperationType,
        model_id: ModelId,
        setup_index: Option<usize>,
    ) -> crate::feeds::suggest::NewOpSlots {
        crate::feeds::suggest::NewOpSlots::of_new_op(
            op_type,
            self.model_bbox_by_id(model_id),
            setup_index.and_then(|i| self.setup_z_flipped(i)),
        )
    }

    /// P29-9 9b: whether the setup at `setup_index` inverts Z (the one rule
    /// `SetupTransformInfo::is_z_flipped`); `None` for an unknown index.
    fn setup_z_flipped(&self, setup_index: usize) -> Option<bool> {
        self.list_setups().get(setup_index).map(|setup| {
            self.setup_transform_info(setup.face_up, setup.z_rotation)
                .is_z_flipped()
        })
    }

    /// P29-9 9c (ruling Q1 (a)): the axial stock (mm) that the nearest
    /// earlier enabled op of `tc`'s setup that cuts the same model states
    /// (`OperationConfig::axial_stock_to_leave_mm`, above 0), or `None`.
    /// The order is the setup's toolpath order, the order of the
    /// simulation (S0).
    #[must_use]
    pub fn earlier_leave_mm(&self, tc: &ToolpathConfig) -> Option<f64> {
        let index = self.toolpath_configs.iter().position(|t| t.id == tc.id)?;
        let setup = self
            .setups
            .iter()
            .find(|s| s.toolpath_indices.contains(&index))?;
        let at = setup.toolpath_indices.iter().position(|&i| i == index)?;
        setup
            .toolpath_indices
            .get(..at)?
            .iter()
            .rev()
            .filter_map(|&i| self.toolpath_configs.get(i))
            .filter(|earlier| earlier.enabled && earlier.model_id == tc.model_id)
            .find_map(|earlier| {
                earlier
                    .operation
                    .axial_stock_to_leave_mm()
                    .filter(|mm| mm.is_finite() && *mm > 0.0)
            })
    }

    /// Build the pre-sim [`CutterOpProfile`] for one toolpath config —
    /// the canonical Suggest-rationale invocation shared by the GUI
    /// feeds modal and the MCP `get_suggest_rationale` surface (Phase 4
    /// dedup; both previously assembled this context by hand).
    ///
    /// Assembles the exact project-level [`SuggestContext`] those
    /// callers built: per-toolpath model bbox (matched on
    /// `tc.model_id`), stock context from the stock bbox + padding,
    /// and default policy/scope — then runs
    /// [`CutterOpProfile::for_combo`] against the session's machine,
    /// stock material, post-config spindle strategy, and
    /// the embedded vendor LUT.
    ///
    /// Returns `None` when the toolpath's tool id doesn't resolve —
    /// callers keep their own error surface for that case.
    ///
    /// [`CutterOpProfile`]: crate::feeds::profile::CutterOpProfile
    /// [`CutterOpProfile::for_combo`]: crate::feeds::profile::CutterOpProfile::for_combo
    /// [`SuggestContext`]: crate::feeds::suggest::SuggestContext
    ///
    /// P30-2: the envelope rows read the feed modulation of the toolpath's
    /// stored result ([`Self::run_modulation_for`]); no caller states it.
    pub fn cutter_op_profile<'a>(
        &'a self,
        tc: &'a ToolpathConfig,
    ) -> Option<crate::feeds::profile::CutterOpProfile<'a>> {
        use crate::feeds::profile::{CutterOpProfile, CutterOpProfileInput};

        let tool = self.toolpath_tool(tc)?;
        let stock = self.stock_config();
        // F114: the one context assembly. The dressups carry the G6 entry
        // θ, so MCP and the CLI report the ramp feed the card shows.
        let slots = self.suggest_slots(tc);
        let context = slots.context(&tc.dressups);
        // F029: a tool outside its domain has no profile, as a missing tool
        // has none. The tool doors refuse such a tool, so this is a backstop.
        CutterOpProfile::for_combo(CutterOpProfileInput {
            operation: &tc.operation,
            tool,
            machine: self.machine(),
            material: &stock.material,
            lut: crate::feeds::embedded_vendor_lut(),
            spindle_strategy: self.post_config().spindle_policy(),
            context,
            modulation: self.run_modulation_for(tc),
        })
        .ok()
    }

    /// CONTRACT K2b (feeds contract P5): the safe envelope of one toolpath,
    /// with the same inputs as [`Self::cutter_op_profile`] (the one Suggest
    /// context assembly, F114). MCP `get_safe_envelope`, the CLI `suggest`
    /// command and the `project.outside_envelope` diagnostic read it.
    ///
    /// `None` when the toolpath has no tool; `Some(Err)` for a refused
    /// pairing.
    ///
    /// P30-2: the rows read the feed modulation of the toolpath's stored
    /// result ([`Self::run_modulation_for`]); no caller states it.
    #[must_use]
    pub fn safe_envelope(
        &self,
        tc: &ToolpathConfig,
    ) -> Option<Result<crate::feeds::envelope::SafeEnvelope, crate::feeds::FeedsError>> {
        self.safe_envelope_held(tc, self.run_modulation_for(tc))
            .map(|held| Result::clone(&held))
    }

    /// [`Self::safe_envelope`] with no modulation caveat
    /// (`RunModulation::Off`): the core readers that read the placement of
    /// the stated point, never a row tone (the measured lineage, the
    /// `project.outside_envelope` diagnostic).
    pub(crate) fn safe_envelope_unmodulated(
        &self,
        tc: &ToolpathConfig,
    ) -> Option<envelope_memo::HeldEnvelope> {
        self.safe_envelope_held(tc, crate::dressup::feed_modulation::RunModulation::Off)
    }

    // ── Mutable accessors ─────────────────────────────────────────
    //
    // These provide raw mutable access for core-internal bulk operations.
    // WP7 closed all nine: a surface outside this crate mutates a session
    // through `ProjectSession::apply` with the matching `Command` row, or
    // builds one with `ProjectSessionBuilder`. Three hatches keep an
    // in-crate caller and are `pub(crate)`; the other six had no caller
    // at all and WP7 deleted them. Prefer a named mutation method in
    // `mutation.rs` in-crate too — a raw write runs no cache
    // invalidation, which is the defect G-FRESHSTATE and N13 each closed
    // one caller at a time. The sentry
    // `crates/rs_cam_core/tests/hatches_are_crate_private_wp7.rs` holds
    // the boundary: each of the nine names is `pub(crate)` or absent.
    //
    // WP7 deleted `stock_mut`, `machine_mut`, `tools_mut`, `models_mut`,
    // `post_mut` and `find_setup_by_id_mut`. A core-internal caller that
    // needs one writes the field directly, or adds a named mutation
    // method that invalidates.

    // ── ID lookup helpers ─────────────────────────────────────────

    /// Find a toolpath config by its semantic ID (not vec index).
    pub fn find_toolpath_config_by_id(&self, id: ToolpathId) -> Option<(usize, &ToolpathConfig)> {
        self.toolpath_configs
            .iter()
            .enumerate()
            .find(|(_, tc)| tc.id == id)
    }

    /// Find a mutable toolpath config by its semantic ID.
    ///
    /// Crate-private since WP7; every surface mutates through
    /// `ProjectSession::apply`.
    pub(crate) fn find_toolpath_config_by_id_mut(
        &mut self,
        id: ToolpathId,
    ) -> Option<(usize, &mut ToolpathConfig)> {
        self.toolpath_configs
            .iter_mut()
            .enumerate()
            .find(|(_, tc)| tc.id == id)
    }

    /// Toolpaths that currently consume `source_id`'s rest-depth analysis as
    /// their machining boundary — every toolpath with an *enabled*
    /// `BoundarySource::DerivedRestRegions { source_toolpath_id }` pointing at
    /// `source_id`. Used both to label the producer's UI ("Producing rest
    /// regions for: ...") and to decide whether the producer must run its
    /// rest-depth pass at all (demand-driven rest analysis — see
    /// `mutation::auto_enable_rest_analysis_for_source`).
    pub fn rest_region_consumers(&self, source_id: ToolpathId) -> Vec<ToolpathId> {
        self.toolpath_configs
            .iter()
            .filter(|tc| {
                tc.boundary.enabled
                    && matches!(
                        tc.boundary.source,
                        BoundarySource::DerivedRestRegions { source_toolpath_id }
                            if source_toolpath_id == source_id
                    )
            })
            .map(|tc| tc.id)
            .collect()
    }

    /// Find which setup (by index) owns a toolpath with the given semantic ID.
    pub fn setup_of_toolpath_id(&self, tp_id: ToolpathId) -> Option<usize> {
        let tp_index = self.toolpath_configs.iter().position(|tc| tc.id == tp_id)?;
        self.setups
            .iter()
            .position(|s| s.toolpath_indices.contains(&tp_index))
    }

    /// Find a setup by its semantic ID (not vec index).
    pub fn find_setup_by_id(&self, id: SetupId) -> Option<(usize, &SetupData)> {
        self.setups.iter().enumerate().find(|(_, s)| s.id == id)
    }

    /// THE label of a setup on every surface (Stage 2 P5): the setup name,
    /// or `Setup {position + 1}` when the name is empty. An id that no
    /// setup holds gives `Setup ?`: a raw id is not a position, and
    /// `Setup 0` would name a setup that does not exist.
    pub fn setup_label(&self, id: SetupId) -> String {
        self.find_setup_by_id(id).map_or_else(
            || "Setup ?".to_owned(),
            |(position, data)| {
                if data.name.is_empty() {
                    format!("Setup {}", position + 1)
                } else {
                    data.name.clone()
                }
            },
        )
    }

    /// THE label of an operation on every surface (Stage 2 P5): `#{n}
    /// {name}`, with `n` the 1-based position in [`Self::toolpath_configs`].
    /// An id that no toolpath holds gives `#?`.
    pub fn op_label(&self, id: ToolpathId) -> String {
        self.toolpath_configs
            .iter()
            .enumerate()
            .find(|(_, tc)| tc.id == id)
            .map_or_else(
                || "#?".to_owned(),
                |(index, tc)| op_label_at(index + 1, &tc.name),
            )
    }

    /// Mutable access to all toolpath configs, for unit tests only.
    ///
    /// Crate-private since WP7; every surface mutates through
    /// `ProjectSession::apply`. F126 deleted the last production caller
    /// (`compute::validate::apply_stale_default_fix`), so the accessor
    /// is `#[cfg(test)]`, as `setups_mut` is.
    #[cfg(test)]
    pub(crate) fn toolpath_configs_mut(&mut self) -> &mut Vec<ToolpathConfig> {
        &mut self.toolpath_configs
    }

    /// Mutable access to all setups.
    ///
    /// Prefer named mutation methods: [`rename_setup()`](Self::rename_setup),
    /// [`add_obstacle()`](Self::add_obstacle), [`remove_obstacle()`](Self::remove_obstacle),
    /// [`move_toolpath_to_setup()`](Self::move_toolpath_to_setup).
    ///
    /// Crate-private since WP7; every surface mutates through
    /// `ProjectSession::apply`.
    ///
    /// **Test door.** The only caller is the `#[cfg(test)]` module of
    /// `session/save.rs`, so the door compiles under `cfg(test)` only.
    /// S30 (tech debt 2026-09-16) replaced the `allow(dead_code)` with
    /// this gate: a production build no longer carries the door at all.
    #[cfg(test)]
    pub(crate) fn setups_mut(&mut self) -> &mut Vec<SetupData> {
        &mut self.setups
    }

    // ── Internal helpers ───────────────────────────────────────────

    /// F038: true when every index of the toolpath list is in exactly one
    /// setup's `toolpath_indices`, and no list names an index outside the
    /// toolpath list.
    #[must_use]
    pub fn toolpath_partition_holds(&self) -> bool {
        let mut seen = vec![false; self.toolpath_configs.len()];
        for &index in self.setups.iter().flat_map(|s| s.toolpath_indices.iter()) {
            match seen.get_mut(index) {
                Some(slot) if !*slot => *slot = true,
                _ => return false,
            }
        }
        seen.iter().all(|&slot| slot)
    }

    /// F038: the partition check that a debug build runs after each
    /// structural write. A release build runs nothing.
    pub(crate) fn debug_check_toolpath_partition(&self) {
        debug_assert!(
            self.toolpath_partition_holds(),
            "F038: the setup toolpath lists are not a partition of the toolpath list"
        );
    }

    pub(crate) fn find_setup_for_toolpath_index(&self, tp_index: usize) -> Option<&SetupData> {
        self.setups
            .iter()
            .find(|s| s.toolpath_indices.contains(&tp_index))
    }

    /// P47: the setup context of the toolpath `tp_id`, by the setup lookup
    /// and the builder that generation uses
    /// (`SetupEvalContext::build_for_setup`). A toolpath that no setup
    /// holds reads the identity setup, as it does in generation.
    /// `compute::validate::validate_one_toolpath` takes it.
    #[must_use]
    pub fn setup_context_of_toolpath(&self, tp_id: ToolpathId) -> SetupEvalContext {
        SetupEvalContext::build_for_setup(self, self.find_setup_for_toolpath_id(tp_id))
    }

    /// Find the setup that owns a toolpath with the given semantic ID.
    /// Companion to [`Self::find_setup_for_toolpath_index`] for call sites
    /// that only have the [`ToolpathId`], not its vec index.
    pub(crate) fn find_setup_for_toolpath_id(&self, tp_id: ToolpathId) -> Option<&SetupData> {
        let tp_index = self.toolpath_configs.iter().position(|tc| tc.id == tp_id)?;
        self.find_setup_for_toolpath_index(tp_index)
    }

    // ── Geometry transforms for setup-local frame ────────────────

    /// Build a [`SetupTransformInfo`](crate::compute::transform::SetupTransformInfo) for this session's stock and the given
    /// orientation. Callers that want to apply the transform themselves should
    /// use the methods on `SetupTransformInfo`.
    pub fn setup_transform_info(
        &self,
        face_up: FaceUp,
        z_rotation: ZRotation,
    ) -> crate::compute::transform::SetupTransformInfo {
        crate::compute::transform::SetupTransformInfo {
            face_up,
            z_rotation,
            stock_x: self.stock.x,
            stock_y: self.stock.y,
            stock_z: self.stock.box_height(),
            stock_origin_x: self.stock.origin_x,
            stock_origin_y: self.stock.origin_y,
            stock_origin_z: self.stock.origin_z,
        }
    }

    /// Inverse transform: from setup-local frame back to global/world coordinates.
    ///
    /// Undoes ZRotation, then FaceUp, then translates back to world coords.
    pub fn inverse_transform_point_from_setup(
        &self,
        p: P3,
        face_up: FaceUp,
        z_rotation: ZRotation,
    ) -> P3 {
        // 1. Undo ZRotation
        let (eff_w, eff_d, _) =
            face_up.effective_stock(self.stock.x, self.stock.y, self.stock.box_height());
        let unrotated = z_rotation.inverse_transform_point(p, eff_w, eff_d);
        // 2. Undo FaceUp flip -> stock-relative
        let rel = face_up.inverse_transform_point(
            unrotated,
            self.stock.x,
            self.stock.y,
            self.stock.box_height(),
        );
        // 3. Translate stock-relative -> world
        P3::new(
            rel.x + self.stock.origin_x,
            rel.y + self.stock.origin_y,
            rel.z + self.stock.origin_z,
        )
    }

    // G8 removed `transform_mesh_to_setup`. Its one caller
    // (`resolve_generation_inputs`) now goes through
    // `geom_cache::cached_transform`, which needs the `SetupTransformInfo`
    // itself as part of the memo key, so the wrapper that hid it had no
    // remaining use. `setup_transform_info(..).apply_to_mesh(..)` is the
    // uncached spelling if one is ever needed again.

    /// The lateral-setup precondition, in ONE place — the single
    /// source of both refusal messages, called by every generation door
    /// (core `resolve_generation_inputs` for the session / CLI / headless
    /// MCP path, and the GUI controller before it submits to the worker).
    ///
    /// # Why this is not in `compute::execute`
    ///
    /// `execute_operation_annotated` is the narrower choke
    /// point and would have covered both doors on its own — but it can only
    /// see the mesh of the model *this toolpath references*. The case the
    /// rule exists to serve is a mortise bounded by a DXF cut into an
    /// STL-modelled part, where those are two different models, and a
    /// per-op check would refuse exactly that. "Does the project have a
    /// part?" is session-level knowledge, so the check is too.
    ///
    /// # The refusal
    ///
    /// **No mesh.** `face_up` only means something when there is a 3D model
    /// to register against. On a 2D-only project the drawing *is* the
    /// design — there is no second face to turn to, because the part is
    /// whatever the drawing cuts from a block — so a side face there is a
    /// category error rather than an unimplemented feature. The operator
    /// ruling (2026-08-22) confirmed edge-authored artwork on a mesh-less
    /// project is not a real workflow: it is done as a Top setup with the
    /// edge as the stock face, which is what the message says.
    ///
    /// K1 closed the keep-out arm (G-LATERALKEEPOUT): an obstacle is a
    /// solid in the setup frame, so a lateral setup reads it as it reads
    /// a Top setup. Only the no-mesh refusal is left.
    pub fn check_lateral_setup_support(
        &self,
        setup: Option<&SetupData>,
        operation: &crate::compute::OperationConfig,
    ) -> Result<(), SessionError> {
        let Some(setup) = setup else {
            return Ok(());
        };
        if !setup.face_up.is_lateral() {
            return Ok(());
        }
        let face = setup.face_up.label();

        // Only ops that actually consume a 2D drawing are affected; a 3D op
        // already requires the mesh, and a stock-based op reads no drawing.
        if operation.geometry_requirement() == crate::compute::catalog::GeometryRequirement::Items
            && !operation.is_stock_based()
            && self.models.iter().all(|m| m.mesh.is_none())
        {
            return Err(SessionError::UnsupportedSetup(format!(
                "setup '{}' is on the {face} face, but this project has no 3D model. \
                 A 2D drawing is consumed in the work plane of the setup that uses it, \
                 and 'which face is up' only means something when there is a part to \
                 register against — on a drawing-only project the drawing IS the design. \
                 Author this as a Top setup with the edge as the stock face, which is \
                 what you would physically do at the machine.",
                setup.name
            )));
        }

        Ok(())
    }
}

// ── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::project_file::parse_tool_type;
    use super::*;
    use crate::compute::tool_config::ToolFact;

    fn named_empty_job() -> ProjectJobSection {
        ProjectJobSection {
            name: "Test Job".to_owned(),
            ..ProjectJobSection::default()
        }
    }

    #[test]
    fn empty_project_loads() {
        let project = ProjectFile {
            format_version: 3,
            job: named_empty_job(),
            tools: Vec::new(),
            models: Vec::new(),
            setups: Vec::new(),
        };
        let session = ProjectSession::from_project_file(project, Path::new(".")).unwrap();
        assert_eq!(session.name(), "Test Job");
        assert_eq!(session.toolpath_count(), 0);
        assert_eq!(session.setup_count(), 0);
        assert!(session.list_toolpaths().is_empty());
        assert!(session.list_tools().is_empty());
    }

    #[test]
    fn stock_bbox_from_defaults() {
        let project = ProjectFile {
            format_version: 3,
            job: named_empty_job(),
            tools: Vec::new(),
            models: Vec::new(),
            setups: Vec::new(),
        };
        let session = ProjectSession::from_project_file(project, Path::new(".")).unwrap();
        let bbox = session.stock_bbox();
        assert!((bbox.max.x - bbox.min.x - 100.0).abs() < 1e-6);
        assert!((bbox.max.y - bbox.min.y - 100.0).abs() < 1e-6);
        // S11: no rule gives a thickness with no model, so the stock is
        // flat until the operator sets it.
        assert!((bbox.max.z - bbox.min.z).abs() < 1e-6);
        assert!(session.stock_thickness_refusal().is_some());
    }

    #[test]
    fn diagnostics_empty_session() {
        let project = ProjectFile {
            format_version: 3,
            job: named_empty_job(),
            tools: Vec::new(),
            models: Vec::new(),
            setups: Vec::new(),
        };
        let session = ProjectSession::from_project_file(project, Path::new(".")).unwrap();
        let diag = session.diagnostics();
        assert!(diag.verdicts.is_empty());
        assert!(diag.per_toolpath.is_empty());
    }

    /// C1: a toolpath with no `[setups.toolpaths.operation]` table refuses
    /// to load. Before C1 it loaded as a default of its `type`.
    #[test]
    fn toolpath_missing_operation_refuses() {
        let project = ProjectFile {
            format_version: 3,
            job: ProjectJobSection::default(),
            tools: Vec::new(),
            models: Vec::new(),
            setups: vec![ProjectSetupSection {
                id: Some(crate::ids::SetupId::from_raw(0)),
                name: "Setup 1".to_owned(),
                face_up: "top".to_owned(),
                z_rotation: String::new(),
                pause_message: None,
                xy_datum: String::new(),
                z_datum: String::new(),
                datum_notes: String::new(),
                model_ids: Vec::new(),
                obstacles: Vec::new(),
                stock_changes: Vec::new(),
                toolpaths: vec![ProjectToolpathSection {
                    shoe: Default::default(),
                    feeds_lock: Default::default(),
                    id: Some(ToolpathId::from_raw(0)),
                    name: "Bare".to_owned(),
                    operation: None,
                    enabled: true,
                    tool_id: Some(crate::ids::ToolId::from_raw(0)),
                    model_id: crate::ids::ModelId::from_raw(0),
                    dressups: crate::compute::config::DressupConfig::default(),
                    heights: crate::compute::config::HeightsConfig::default(),
                    pre_gcode: None,
                    post_gcode: None,
                    boundary: crate::compute::config::BoundaryConfig::default(),
                    boundary_inherit: true,
                    stock_source: crate::compute::config::StockSource::default(),
                    coolant: crate::gcode::CoolantMode::default(),
                    debug_options: crate::trace::debug_trace::ToolpathDebugOptions::default(),
                    feeds_provenance: crate::feeds::FeedsProvenance::default(),
                    rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
                    planner_origin: None,
                }],
            }],
        };

        match ProjectSession::from_project_file(project, Path::new(".")) {
            Err(SessionError::MissingOperation { toolpath, .. }) => {
                assert_eq!(toolpath, "Bare");
            }
            Err(other) => panic!("expected MissingOperation, got {other:?}"),
            Ok(_) => panic!("a toolpath with no operation must refuse"),
        }
    }

    #[test]
    fn rejects_toml_without_cam_content() {
        let toml_str = "format_version = 3\n";
        let project: ProjectFile = toml::from_str(toml_str).unwrap();
        let result = ProjectSession::from_project_file(project, Path::new("."));
        match result {
            Err(SessionError::NotACamProject(detail)) => {
                assert!(
                    detail.contains("does not look like an rs_cam project"),
                    "unexpected detail: {detail}"
                );
            }
            Err(other) => panic!("expected NotACamProject, got {other:?}"),
            Ok(_) => panic!("loader should reject empty TOML"),
        }
    }

    /// The loader reads one project format (C03).
    ///
    /// rs_cam writes `format_version = 3`. An older file is refused
    /// rather than read through a second, drifting reader — the ruling
    /// the I01 sweep produced. A file with no `format_version` key reads
    /// as version 1 and is refused the same way.
    #[test]
    fn rejects_a_project_whose_format_version_is_not_three() {
        // Format 2 kept the alignment pins on the setup. Core stores them
        // on the stock, ignores the setup key, and used to load such a
        // file with the pins silently dropped.
        let toml_str = concat!(
            "format_version = 2\n",
            "[job]\n",
            "name = \"A Format 2 Project\"\n",
            "[[setups]]\n",
            "id = 0\n",
            "name = \"Setup 1\"\n",
            "[[setups.alignment_pins]]\n",
            "x = 10.0\n",
            "y = 10.0\n",
            "diameter = 6.0\n",
        );
        // F034: the text door checks the version before the closed typed
        // parse, so the refusal names the version, not the setup key.
        match ProjectFile::from_toml_str(toml_str) {
            Err(SessionError::UnsupportedFormatVersion { found }) => assert_eq!(found, 2),
            Err(other) => panic!("expected UnsupportedFormatVersion, got {other:?}"),
            Ok(_) => panic!("the loader must refuse a format 2 project"),
        }
    }

    /// A missing key is a pre-key file, so it is refused as version 1.
    #[test]
    fn rejects_a_project_with_no_format_version_key() {
        let toml_str = concat!("[job]\n", "name = \"No Version Key\"\n");
        let project: ProjectFile = toml::from_str(toml_str).unwrap();
        match ProjectSession::from_project_file(project, Path::new(".")) {
            Err(SessionError::UnsupportedFormatVersion { found }) => assert_eq!(found, 1),
            Err(other) => panic!("expected UnsupportedFormatVersion, got {other:?}"),
            Ok(_) => panic!("the loader must refuse a project with no format_version"),
        }
    }

    /// L1. The load-time dressup migration rewrites a value the
    /// operator stored, so it reports through the warning channel and
    /// not only through `tracing::info!`. ProjectCurve is a strip-all
    /// operation: entry, lead-in/out and link moves all go.
    #[test]
    fn normalised_dressups_are_reported_to_the_operator() {
        let toml_str = concat!(
            "format_version = 3\n",
            "[job]\n",
            "name = \"Dressup Migration\"\n",
            "[[setups]]\n",
            "id = 0\n",
            "name = \"Setup 1\"\n",
            "[[setups.toolpaths]]\n",
            "id = 0\n",
            "name = \"River\"\n",
            "enabled = true\n",
            "type = \"project_curve\"\n",
            "tool_id = 0\n",
            "model_id = 0\n",
            "[setups.toolpaths.dressups]\n",
            "entry_style = \"ramp\"\n",
            "ramp_angle = 3.0\n",
            "helix_radius = 2.0\n",
            "helix_pitch = 1.0\n",
            "dogbone = false\n",
            "dogbone_angle = 90.0\n",
            "lead_in_out = true\n",
            "lead_radius = 2.0\n",
            "link_moves = true\n",
            "link_max_distance = 10.0\n",
            "link_feed_rate = 500.0\n",
            "arc_fitting = true\n",
            "arc_tolerance = 0.05\n",
            "feed_optimization = false\n",
            "feed_max_rate = 3000.0\n",
            "feed_ramp_rate = 200.0\n",
            "optimize_rapid_order = true\n",
        );
        let mut project: ProjectFile = toml::from_str(toml_str).unwrap();
        // C1: a toolpath needs its operation table to load.
        project.setups[0].toolpaths[0].operation =
            Some(crate::compute::catalog::OperationConfig::new_default(
                crate::compute::catalog::OperationType::ProjectCurve,
            ));
        let (session, warnings) =
            ProjectSession::from_project_file_with_warnings(project, Path::new(".")).unwrap();

        // The migration still writes what it always wrote.
        let dressups = &session.toolpath_configs[0].dressups;
        assert_eq!(
            dressups.entry_style,
            crate::compute::config::DressupEntryStyle::None
        );
        assert!(dressups.lead_in_out.is_none());
        assert!(dressups.link_moves.is_none());

        let reported = warnings
            .iter()
            .find(|w| matches!(w, ProjectLoadWarning::DressupsNormalized { .. }))
            .expect("the loader must report the dressups it rewrote");
        let ProjectLoadWarning::DressupsNormalized {
            toolpath,
            op,
            changes,
        } = reported
        else {
            panic!("matched variant, then read another: {reported:?}");
        };
        assert_eq!(toolpath, "River");
        assert_eq!(op, "ProjectCurve");
        assert_eq!(
            changes,
            &vec![
                "entry_style Ramp to None".to_owned(),
                "lead_in_out true to false".to_owned(),
                "link_moves true to false".to_owned(),
            ],
            "the warning must name every value the loader rewrote"
        );
        let message = reported.message();
        assert!(
            message.contains("River") && message.contains("entry_style Ramp to None"),
            "the operator sentence must name the toolpath and the change: {message}"
        );
    }

    /// Q1: `model_bbox` answers for one id, and says `None` rather
    /// than guessing.
    ///
    /// The Suggest call sites read it to fill
    /// `SuggestContext::model_bbox`, which gates the runtime-sanity
    /// stepover back-off. A wrong-but-present bbox would be worse than
    /// none, so an id the session does not hold, and a model that
    /// carries no geometry, both read `None`.
    #[test]
    fn the_session_answers_for_one_model_bbox() {
        let session = ProjectSessionBuilder::new()
            .model(LoadedModel {
                id: crate::ids::ModelId::from_raw(7),
                name: "Placeholder".to_owned(),
                mesh: None,
                items: Default::default(),
                path: std::path::PathBuf::from("missing.stl"),
                kind: None,
                units: None,
                enriched_mesh: None,
                winding_report: None,
                load_error: None,
                import_options: Default::default(),
                import_report: None,
                drawing: Default::default(),
            })
            .build();

        assert!(
            session
                .model_bbox_by_id(crate::ids::ModelId::from_raw(7))
                .is_none(),
            "a model with no geometry has no bbox to report"
        );
        assert!(
            session
                .model_bbox_by_id(crate::ids::ModelId::from_raw(99))
                .is_none(),
            "an id the session does not hold reads None"
        );
    }

    /// Q4 tripwire, re-baselined by T8 and again by L9: the loader
    /// defaults an unknown token to EndMill and reports the
    /// substitution. L9 deleted the loader aliases, so `"ball"` and
    /// `"tapered_ball"` are unknown tokens now and each raises its own
    /// warning.
    #[test]
    fn tool_type_parsing() {
        let mut warnings = Vec::new();
        let mut parse = |token: &str| parse_tool_type(token, "Tool", &mut warnings);
        assert!(matches!(parse("end_mill"), ToolType::EndMill));
        assert!(matches!(parse("ball_nose"), ToolType::BallNose));
        assert!(matches!(parse("bull_nose"), ToolType::BullNose));
        assert!(matches!(parse("v_bit"), ToolType::VBit));
        assert!(matches!(
            parse("tapered_ball_nose"),
            ToolType::TaperedBallNose
        ));
        assert!(matches!(parse("unknown"), ToolType::EndMill));
        // L9: the deleted aliases take the unknown arm.
        assert!(matches!(parse("ball"), ToolType::EndMill));
        assert!(matches!(parse("tapered_ball"), ToolType::EndMill));

        // C10: the substitution is reported, not only traced. Three
        // tokens were unknown, so the channel carries three warnings.
        assert_eq!(
            warnings,
            vec![
                ProjectLoadWarning::UnknownToolType {
                    tool: "Tool".to_owned(),
                    token: "unknown".to_owned(),
                },
                ProjectLoadWarning::UnknownToolType {
                    tool: "Tool".to_owned(),
                    token: "ball".to_owned(),
                },
                ProjectLoadWarning::UnknownToolType {
                    tool: "Tool".to_owned(),
                    token: "tapered_ball".to_owned(),
                },
            ],
            "the loader must report every end-mill substitution"
        );
    }

    /// Feeds contract P24a: `cut_direction = "straight"` loads as the
    /// straight flute form with helix 0. A file that states another helix
    /// gets one warning and no refusal; a file with no helix key gets none.
    #[test]
    fn a_straight_tool_loads_with_helix_zero_p24a() {
        use crate::compute::tool_config::BitCutDirection;
        let load = |helix: &str| {
            let text = format!(
                "name = \"T\"\ndiameter = 18.0\ncutting_length = {{ stated = 20.0 }}\n\
                 cut_direction = \"straight\"\n{helix}"
            );
            let section: ProjectToolSection = toml::from_str(&text).expect("parse tool section");
            let mut warnings = Vec::new();
            let tool = super::project_file::tool_from_project_section(&section, 0, &mut warnings);
            (tool, warnings)
        };
        for helix in ["", "helix_deg = 0.0\n"] {
            let (tool, warnings) = load(helix);
            assert_eq!(tool.cut_direction, BitCutDirection::Straight);
            assert_eq!(tool.helix_deg, 0.0, "{helix:?}");
            assert!(warnings.is_empty(), "{helix:?}: {warnings:?}");
            assert!(tool.validate().is_ok());
        }
        let (tool, warnings) = load("helix_deg = 15.0\n");
        assert_eq!(tool.helix_deg, 0.0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let text = warnings[0].message();
        assert!(text.contains("'T'") && text.contains("15"), "{text}");
        assert!(tool.validate().is_ok(), "the loaded tool is in its domain");
    }

    /// FC0 item 6: an unknown tool material or cut direction warns, as an
    /// unknown tool type does. The known tokens are the `save.rs`
    /// spellings and the alias `downcut`; they give no warning.
    #[test]
    fn unknown_tool_material_and_cut_direction_warn_fc0() {
        let load = |key: &str, token: &str| {
            let text = format!(
                "name = \"T\"\ndiameter = 6.0\ncutting_length = {{ stated = 20.0 }}\n{key} = \"{token}\"\n"
            );
            let section: ProjectToolSection = toml::from_str(&text).expect("parse tool section");
            let mut warnings = Vec::new();
            let _ = super::project_file::tool_from_project_section(&section, 0, &mut warnings);
            warnings
        };
        for token in ["carbide", "hss"] {
            assert!(load("tool_material", token).is_empty(), "{token} warned");
        }
        for token in ["up_cut", "down_cut", "downcut", "compression"] {
            assert!(load("cut_direction", token).is_empty(), "{token} warned");
        }
        let material = load("tool_material", "titanium");
        assert_eq!(material.len(), 1, "one warning for an unknown material");
        let text = material[0].message();
        assert!(
            text.contains("'T'") && text.contains("'titanium'"),
            "{text}"
        );
        let direction = load("cut_direction", "sideways");
        assert_eq!(
            direction.len(),
            1,
            "one warning for an unknown cut direction"
        );
        let text = direction[0].message();
        assert!(
            text.contains("'T'") && text.contains("'sideways'") && text.contains("vendor series"),
            "{text}"
        );
    }

    /// Create a session with one tool and one Pocket toolpath for mutation tests.
    fn session_with_toolpath() -> ProjectSession {
        let project = ProjectFile {
            format_version: 3,
            job: ProjectJobSection::default(),
            tools: vec![ProjectToolSection {
                id: Some(crate::ids::ToolId::from_raw(0)),
                name: "Test EndMill".to_owned(),
                tool_type: "end_mill".to_owned(),
                diameter: 6.35,
                cutting_length: ToolFact::Stated(25.0),
                helix_deg: 30.0,
                corner_radius_mm: 0.0,
                corner_radius: 2.0,
                included_angle: 90.0,
                v_tip_diameter: ToolFact::Unknown,
                taper_half_angle: ToolFact::Stated(15.0),
                shaft_diameter: 6.35,
                shank_diameter: ToolFact::Stated(6.35),
                stickout: ToolFact::Stated(45.0),
                flute_count: ToolFact::Stated(2),
                tool_number: None,
                tool_material: "carbide".to_owned(),
                cut_direction: "up_cut".to_owned(),
                vendor: String::new(),
                product_id: String::new(),
                size_units: None,
                centre_cutting: ToolFact::Unknown,
            }],
            models: Vec::new(),
            setups: vec![ProjectSetupSection {
                id: Some(crate::ids::SetupId::from_raw(0)),
                name: "Setup 1".to_owned(),
                face_up: "top".to_owned(),
                z_rotation: String::new(),
                pause_message: None,
                xy_datum: String::new(),
                z_datum: String::new(),
                datum_notes: String::new(),
                model_ids: Vec::new(),
                obstacles: Vec::new(),
                stock_changes: Vec::new(),
                toolpaths: vec![ProjectToolpathSection {
                    shoe: Default::default(),
                    feeds_lock: Default::default(),
                    id: Some(ToolpathId::from_raw(0)),
                    name: "Test Pocket".to_owned(),
                    // S11: the fixture states the floor and the feeds.
                    operation: Some(crate::compute::fixture_values::fixture_op(
                        crate::compute::catalog::OperationType::Pocket,
                    )),
                    enabled: true,
                    tool_id: Some(crate::ids::ToolId::from_raw(0)),
                    model_id: crate::ids::ModelId::from_raw(0),
                    dressups: crate::compute::config::DressupConfig::default(),
                    heights: crate::compute::config::HeightsConfig::default(),
                    pre_gcode: None,
                    post_gcode: None,
                    boundary: crate::compute::config::BoundaryConfig::default(),
                    boundary_inherit: true,
                    stock_source: crate::compute::config::StockSource::default(),
                    coolant: crate::gcode::CoolantMode::default(),
                    debug_options: crate::trace::debug_trace::ToolpathDebugOptions::default(),
                    feeds_provenance: crate::feeds::FeedsProvenance::default(),
                    rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
                    planner_origin: None,
                }],
            }],
        };
        ProjectSession::from_project_file(project, Path::new(".")).unwrap()
    }

    #[test]
    fn set_common_param_feed_rate() {
        let mut session = session_with_toolpath();
        let original = session.toolpath_configs[0]
            .operation
            .feed_rate()
            .expect("S11: the fixture sets it");

        let _ = session
            .set_toolpath_param(0, "feed_rate", serde_json::json!(1500.0))
            .unwrap();

        let updated = session.toolpath_configs[0]
            .operation
            .feed_rate()
            .expect("S11: the fixture sets it");
        assert!(
            (updated - 1500.0).abs() < 1e-6,
            "feed_rate should be 1500.0, got {updated} (was {original})"
        );
    }

    #[test]
    fn set_config_specific_param() {
        let mut session = session_with_toolpath();

        // Pocket has a config-specific "angle" parameter
        let _ = session
            .set_toolpath_param(0, "angle", serde_json::json!(45.0))
            .unwrap();

        // Verify it changed via serde round-trip
        let json = serde_json::to_value(&session.toolpath_configs[0].operation).unwrap();
        let angle = json["params"]["angle"].as_f64().unwrap();
        assert!(
            (angle - 45.0).abs() < 1e-6,
            "angle should be 45.0, got {angle}"
        );
    }

    #[test]
    fn invalid_param_name_returns_error() {
        let mut session = session_with_toolpath();

        let result =
            session.set_toolpath_param(0, "nonexistent_param_xyz", serde_json::json!(42.0));

        assert!(result.is_err(), "Should fail for unknown param name");
        assert!(
            matches!(result.unwrap_err(), SessionError::InvalidParam(_)),
            "Should be InvalidParam error"
        );
    }

    #[test]
    fn set_tool_param_diameter() {
        let mut session = session_with_toolpath();

        let _ = session
            .set_tool_param(
                0,
                crate::compute::tool_config::ToolParamKey::Diameter,
                &serde_json::json!(10.0),
            )
            .unwrap();

        let updated = session.tools[0].diameter;
        assert!(
            (updated - 10.0).abs() < 1e-6,
            "diameter should be 10.0, got {updated}"
        );
    }

    #[test]
    fn set_toolpath_param_invalidates_cached_result() {
        let mut session = session_with_toolpath();

        // Manually insert a fake cached result
        session.results.insert(
            0,
            ToolpathComputeResult {
                op_data: crate::ops::drill_op::OpData::Toolpath(std::sync::Arc::new(
                    crate::trace::toolpath_spans::AnnotatedToolpath::new(
                        crate::toolpath::Toolpath::new(),
                    ),
                )),
                stats: crate::compute::toolpath_stats::ToolpathStats::default(),
                debug_trace: None,
                semantic_trace: None,
                provenance: crate::session::ResultProvenance::Dressed,
                lineage: std::sync::Arc::new(crate::trace::lineage::Lineage::unrecorded()),
            },
        );
        assert!(
            session.results.contains_key(&0),
            "Precondition: result cached"
        );

        let _ = session
            .set_toolpath_param(0, "feed_rate", serde_json::json!(2000.0))
            .unwrap();

        assert!(
            !session.results.contains_key(&0),
            "Cached result should be invalidated after set_toolpath_param"
        );
    }

    // ── CRUD mutation tests ───────────────────────────────────────

    #[test]
    fn add_toolpath_then_list() {
        use crate::compute::catalog::{OperationConfig, OperationType};

        let mut session = session_with_toolpath();
        assert_eq!(session.toolpath_count(), 1);

        let new_tp = ToolpathConfig {
            shoe: Default::default(),
            feeds_lock: Default::default(),
            id: ToolpathId::from_raw(0), // will be overwritten by add_toolpath
            name: "New Profile".to_owned(),
            enabled: true,
            operation: OperationConfig::new_default(OperationType::Profile),
            dressups: crate::compute::config::DressupConfig::default(),
            heights: crate::compute::config::HeightsConfig::default(),
            tool_id: Some(crate::ids::ToolId::from_raw(0)),
            model_id: crate::ids::ModelId::from_raw(0),
            pre_gcode: None,
            post_gcode: None,
            boundary: crate::compute::config::BoundaryConfig::default(),
            boundary_inherit: true,
            stock_source: crate::compute::config::StockSource::default(),
            coolant: crate::gcode::CoolantMode::default(),
            debug_options: crate::trace::debug_trace::ToolpathDebugOptions::default(),
            feeds_provenance: crate::feeds::FeedsProvenance::default(),
            rest_analysis: crate::compute::config::RestAnalysisConfig::default(),
            planner_origin: None,
        };

        let idx = session
            .add_toolpath(0, new_tp)
            .unwrap()
            .created
            .expect("add_toolpath reports the new toolpath index");
        assert_eq!(idx, 1);
        assert_eq!(session.toolpath_count(), 2);

        let summaries = session.list_toolpaths();
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[1].name, "New Profile");
    }

    #[test]
    fn remove_toolpath_then_list() {
        let mut session = session_with_toolpath();
        assert_eq!(session.toolpath_count(), 1);

        let _ = session.remove_toolpath(0).unwrap();
        assert_eq!(session.toolpath_count(), 0);
        assert!(session.list_toolpaths().is_empty());

        // Setup should have no more toolpath indices
        assert!(session.setups[0].toolpath_indices.is_empty());
    }

    // ── Labels (Stage 2 P5) ───────────────────────────────────────

    /// `op_label` counts from 1 in `toolpath_configs()` order.
    #[test]
    fn op_label_counts_from_one() {
        let mut session = session_with_toolpath();
        let mut second = session.toolpath_configs()[0].clone();
        second.name = "Second pass".to_owned();
        let _ = session.add_toolpath(0, second).unwrap();

        let first = &session.toolpath_configs()[0];
        assert_eq!(
            session.op_label(first.id),
            format!("#1 {}", first.name.trim())
        );
        let second_id = session.toolpath_configs()[1].id;
        assert_eq!(session.op_label(second_id), "#2 Second pass");
        assert_eq!(session.op_label(ToolpathId::from_raw(999)), "#?");

        assert_eq!(op_label_at(3, "Pocket"), "#3 Pocket");
        assert_eq!(op_label_at(3, " "), "#3");
    }

    /// `setup_label` gives the name, else the 1-based position.
    #[test]
    fn setup_label_is_the_name_or_the_position() {
        let mut session = session_with_toolpath();
        let id = session.setups[0].id;
        session.setups[0].name = "Top face".to_owned();
        assert_eq!(session.setup_label(id), "Top face");
        session.setups[0].name.clear();
        assert_eq!(session.setup_label(id), "Setup 1");
        // An id that no setup holds names no position.
        let unknown = SetupId::from_raw(id.raw() + 1000);
        assert!(session.find_setup_by_id(unknown).is_none());
        assert_eq!(session.setup_label(unknown), "Setup ?");
    }

    #[test]
    fn save_reload_roundtrip() {
        let session = session_with_toolpath();
        let dir = std::env::temp_dir().join("rs_cam_test_roundtrip");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("roundtrip_test.toml");

        // Save
        session.save(&path).unwrap();

        // Reload
        let content = std::fs::read_to_string(&path).unwrap();
        let reloaded_project: ProjectFile = toml::from_str(&content).unwrap();
        let reloaded = ProjectSession::from_project_file(reloaded_project, Path::new(".")).unwrap();

        // Verify key state matches
        assert_eq!(reloaded.name(), session.name());
        assert_eq!(reloaded.toolpath_count(), session.toolpath_count());
        assert_eq!(reloaded.setup_count(), session.setup_count());
        assert_eq!(reloaded.list_tools().len(), session.list_tools().len());

        // Stock dimensions
        let orig_bbox = session.stock_bbox();
        let reload_bbox = reloaded.stock_bbox();
        assert!((orig_bbox.max.x - reload_bbox.max.x).abs() < 1e-6);
        assert!((orig_bbox.max.y - reload_bbox.max.y).abs() < 1e-6);
        assert!((orig_bbox.max.z - reload_bbox.max.z).abs() < 1e-6);

        // Toolpath name preserved
        let orig_tps = session.list_toolpaths();
        let reload_tps = reloaded.list_toolpaths();
        assert_eq!(orig_tps[0].name, reload_tps[0].name);
        assert_eq!(orig_tps[0].enabled, reload_tps[0].enabled);

        // Cleanup
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn set_stock_invalidates_simulation() {
        use crate::compute::simulate::SimulationResult;

        let mut session = session_with_toolpath();

        // Manually set a fake simulation result
        session.simulation = Some(result_provenance::StoredSimulation::new(SimulationResult {
            display: None,
            total_moves: 0,
            boundaries: Vec::new(),
            checkpoints: Vec::new(),
            rapid_collisions: Vec::new(),
            rapid_collision_move_indices: Vec::new(),
            cut_trace: None,
            column_grid_cell_mm: 0.5,
            prior_stocks: std::collections::HashMap::new(),
            prior_stock_sources: std::collections::HashMap::new(),
            display_degrade: None,
            group_starts: Vec::new(),
            stock_change_volumes: Vec::new(),
            obstacle_collisions: Vec::new(),
            non_centre_cutting_descents: Vec::new(),
            flute_overreach: Vec::new(),
            body_contacts: Vec::new(),
            undecided_rapids: Vec::new(),
            thin_wood: Vec::new(),
        }));
        assert!(
            session.simulation_result().is_some(),
            "Precondition: simulation present"
        );

        let new_stock = StockConfig {
            x: 200.0,
            y: 200.0,
            z: Some(50.0),
            ..StockConfig::default()
        };
        let _ = session.set_stock_config(new_stock);

        assert!(
            session.simulation_result().is_none(),
            "Simulation should be invalidated after set_stock_config"
        );
        assert!((session.stock_config().x - 200.0).abs() < 1e-6);
    }
}
