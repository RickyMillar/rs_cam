//! Core simulation orchestration -- runs tri-dexel stock simulation over
//! one or more setup groups without any GUI dependencies.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::budget::estimate::Admission;
use crate::compute::sim_prefix::{PrefixState, SimMemo};
use crate::compute::stock_carry::{
    CarrySource, SimGroupStart, StockCarry, carry_stock_into_group, group_is_lateral,
    map_stock_to_global,
};
pub use crate::compute::stock_retention::BatchReaders;
use crate::compute::stock_retention::{GridSlot, KeptGrids, RetentionGroup, RetentionRow};
use crate::compute::tool_config::ToolConfig;
use crate::compute::transform::{FaceUp, Pt, SetupTransformInfo};
use crate::dexel_stock::{StockCutDirection, TriDexelStock};
use crate::geo::{BoundingBox3, P3};
use crate::ids::ToolpathId;
use crate::interrupt::Cancelled;
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::stock::collision::{
    RapidCollision, UndecidedRapidMove, UndecidedWhy, check_rapid_collisions_against_stock,
};
use crate::stock::dexel_mesh::dexel_stock_to_mesh_strided;
use crate::stock::radial_profile::RadialProfileLUT;
use crate::stock::simulation_cut::{
    SIMULATION_CUT_TRACE_SCHEMA_VERSION, SimulationCutTrace, SimulationProvenance,
};
use crate::stock::stock_mesh::{DisplayMeshDegrade, StockMesh};
use crate::tool::{MillingCutter, ToolDefinition};
use crate::toolpath::Toolpath;
use crate::trace::semantic_trace::ToolpathSemanticTrace;
use crate::trace::toolpath_spans::AnnotatedToolpath;

/// A single toolpath prepared for simulation.
pub struct SimToolpathEntry {
    /// Opaque identifier echoed back in boundaries.
    pub id: ToolpathId,
    /// Human-readable name (for boundary labels).
    pub name: String,
    /// The toolpath moves to simulate, bundled with the structural spans
    /// produced by generation. Spans are stamped onto each
    /// `SimulationCutSample` so downstream MCP/UI tooling can filter by
    /// `SpanKind` / `pass_index` without re-parsing the move list.
    pub annotated: Arc<AnnotatedToolpath>,
    /// Pre-built tool definition (cutter + holder geometry).
    ///
    /// Shared, not cloned: `ToolDefinition` holds a `Box<dyn MillingCutter>`
    /// and is not `Clone`, and the GUI's viewport playback needs the same
    /// cutter this entry simulates with. An `Arc` hands it over for free.
    pub tool: Arc<ToolDefinition>,
    /// The tool's config id. The G-code builder fires a tool change when
    /// it differs from the previous entry's; the obstacle join check
    /// (K1, [`crate::compute::obstacle::JoinStart`]) reads it the same way.
    pub tool_id: crate::compute::tool_config::ToolId,
    /// Number of cutting flutes (for metric sampling).
    pub flute_count: u32,
    /// Short description of the tool for boundary labels.
    pub tool_summary: String,
    /// Optional semantic trace for metric enrichment.
    pub semantic_trace: Option<Arc<ToolpathSemanticTrace>>,
    /// Per-toolpath spindle RPM override. When `None`, falls back to
    /// `SimulationRequest.spindle_rpm`. Set this from
    /// `effective_spindle_rpm(&tc.operation, &post)` so that per-op
    /// overrides propagate into `SimulationCutSample.spindle_rpm`.
    pub spindle_rpm: Option<u32>,
    /// P4: true for drill / alignment-pin-drill kinds whose Z-only
    /// kinematics the dexel's XY-cylinder engagement model can't see.
    /// The trace builder uses this to suppress per-sample air-cut /
    /// low-engagement `SimulationCutIssue` emission for these toolpaths
    /// and to mark their per-TP summary as `metrics_not_applicable`.
    pub metrics_not_applicable: bool,
    /// First-class drill-op view (§6.E dual-representation invariant).
    /// When `Some`, the simulator bypasses per-segment stamping for this
    /// entry and applies [`crate::dexel_stock::TriDexelStock::apply_drill_op`]
    /// for analytical cone/cylinder removal. The `annotated` toolpath is
    /// still used for G-code export, rapid-collision checks, and move
    /// indexing.
    pub drill_op: Option<Arc<crate::ops::drill_op::DrillOp>>,
    /// Hash of the toolpath's `OperationConfig` at sim-build time.
    /// Carried so the provenance builder can stamp it without having
    /// access to the raw config. Used by [`crate::session::ProjectSession::sim_trace_is_fresh`] to
    /// detect config-only edits (e.g. `feed_rate` changes that don't
    /// alter move geometry) that should invalidate cached load
    /// verdicts.
    pub operation_config_hash: u64,
    /// H1: the machine head and the shoe position this entry runs with,
    /// from [`entry_head_fit`]. The obstacle check of the run reads it.
    pub head: crate::machine::head::HeadFit,
}

/// H1, the seventh shared decision of the request: the head fit of one
/// entry. The machine head with the shoe at the gap the toolpath's shoe
/// setting resolves to (`compute::shoe`). Both request builders call it.
#[must_use]
pub fn entry_head_fit(
    head: &crate::machine::head::MachineHead,
    shoe: crate::machine::head::ResolvedShoe,
) -> crate::machine::head::HeadFit {
    crate::machine::head::HeadFit {
        head: Arc::new(head.clone()),
        shoe: shoe.position(),
    }
}

/// A group of toolpaths from one setup, sharing a cut direction.
pub struct SimGroupEntry {
    pub toolpaths: Vec<SimToolpathEntry>,
    /// Cut direction of the setup, from [`group_stock_cut_direction`].
    ///
    /// The simulator does NOT stamp with this value: a per-setup stock is
    /// always carved `FromTop`, and the global stock takes the direction
    /// `local_to_global` reports. The one reader is the S5 prefix memo's
    /// group key (`sim_prefix`), which needs a setup whose face-up
    /// orientation changed to miss. Both request builders call
    /// [`group_stock_cut_direction`]; the GUI builder wrote the constant
    /// `FromTop` until 2026-09-18, which made this doc untrue on one of the
    /// two producers.
    pub direction: StockCutDirection,
    /// Per-setup local stock bounding box. When `Some`, the simulation uses
    /// per-group stocks (always stamped FromTop) and composites the results.
    pub local_stock_bbox: Option<BoundingBox3>,
    /// Transform from setup-local coordinates to global stock frame.
    /// Required when `local_stock_bbox` is `Some` and the setup is non-identity.
    pub local_to_global: Option<SetupTransformInfo>,
    /// F.4 — phantom `prior_stocks` snapshot for a not-yet-generated
    /// toolpath, breaking the `FromRemainingStock` regeneration catch-22.
    ///
    /// `(k, id)`: record a `prior_stocks` entry for the ungenerated
    /// toolpath `id`, taken immediately BEFORE simulating this group's
    /// `toolpaths[k]` (i.e. after `toolpaths[0..k]` have carved).
    /// `k == toolpaths.len()` means the snapshot is taken after the whole
    /// group has carved (the pending op is the group's last position).
    ///
    /// Validity rule — why only ONE pending op per group may get a
    /// snapshot: the stock "before op P" is only trustworthy when every
    /// enabled toolpath before P *in this group* has actually been
    /// generated (and is therefore present in `toolpaths`, contributing
    /// its cuts to this snapshot). The builder that populates this field
    /// walks the setup's toolpath configs in plan order and stops at the
    /// FIRST enabled config with no generated result — that's the only
    /// position where "everything before me is real" still holds. Every
    /// later pending op is left gated: seeding it here would silently
    /// omit the cuts of the op ahead of it, which for a rest-machining
    /// op means real overcut risk, not just a stale preview.
    ///
    /// Before this field existed, an ungenerated toolpath never appeared
    /// in a `SimGroupEntry` at all (groups are built only from generated
    /// results), so it could never receive a `prior_stocks` entry and
    /// `FromRemainingStock` ops were permanently stuck in `Error` after a
    /// fresh project load. This field turns that into a ladder: each
    /// simulation run unlocks exactly one more pending op.
    pub phantom_prior_stock: Option<(usize, ToolpathId)>,
    /// S2: the setup's ENABLED stock changes, in application order, with
    /// the model geometry each one reads. The simulation applies them to
    /// the group's start stock before `toolpaths[0]` (S3). Both request
    /// builders fill it through [`group_stock_changes`]. The S5 memo keys
    /// it per group (`sim_prefix`), and `snapshot_sources` lists it in every
    /// rest record of the group and of the groups that carry from it.
    pub stock_changes: Vec<crate::compute::stock_change::ResolvedStockChange>,
    /// K1: the setup's obstacles in the setup frame, from
    /// [`group_obstacles`], or the reason they could not be resolved. The
    /// run refuses an `Err` before it carves anything, and checks every
    /// move of every entry against an `Ok` set
    /// ([`SimulationResult::obstacle_collisions`]).
    pub obstacles: GroupObstacles,
}

/// The obstacles of one simulation group (K1). See
/// [`SimGroupEntry::obstacles`].
pub type GroupObstacles = Result<
    Arc<crate::compute::obstacle::ObstacleSet>,
    crate::compute::obstacle::ObstacleResolveError,
>;

/// The obstacles a setup's simulation group carries (K1): the sixth shared
/// decision of the request. The set is in the setup frame, the frame the
/// group's toolpaths emit in. An obstacle is fixed to the table, so no
/// setup transform applies (`compute::obstacle` module doc).
pub fn group_obstacles(
    setup: &crate::session::SetupData,
    models: &[crate::session::LoadedModel],
) -> GroupObstacles {
    crate::compute::obstacle::ObstacleSet::resolve(&setup.obstacles, models).map(Arc::new)
}

/// The stock changes a setup's simulation group carries: every ENABLED
/// change, in list order, with the model geometry it reads.
///
/// **One resolution, two builders** (the fifth shared decision of the
/// request, beside [`group_stock_cut_direction`]). The geometry is the
/// `Arc` the session holds, in the model's own frame; S3 maps it into the
/// setup frame. A model that is absent, or that holds no geometry of the
/// kind the change needs, resolves to
/// [`crate::compute::stock_change::StockChangeSource::Missing`]; the
/// command doors refuse that case, so only a later model removal or a
/// failed reload reaches it.
///
/// A builder emits a group for a setup whose list is not empty even when
/// the setup holds no generated toolpath, so the change reaches the carry.
pub fn group_stock_changes(
    setup: &crate::session::SetupData,
    models: &[crate::session::LoadedModel],
) -> Vec<crate::compute::stock_change::ResolvedStockChange> {
    use crate::compute::stock_change::{ResolvedStockChange, StockChangeSource, StockGeometry};
    setup
        .stock_changes
        .iter()
        .filter(|change| change.enabled)
        .map(|change| {
            let wants_mesh = matches!(change.geometry, StockGeometry::Model { .. });
            let sources = change
                .geometry
                .model_ids()
                .into_iter()
                .map(|model_id| {
                    let model = models.iter().find(|m| m.id == model_id);
                    let source = if wants_mesh {
                        model
                            .and_then(|m| m.mesh.clone())
                            .map(StockChangeSource::Mesh)
                    } else {
                        model
                            .filter(|m| m.items.has_drawing())
                            .map(|m| StockChangeSource::Outlines(m.items.closed_regions()))
                    };
                    source.unwrap_or(StockChangeSource::Missing(model_id))
                })
                .collect();
            ResolvedStockChange {
                setup_id: setup.id,
                change: change.clone(),
                sources,
            }
        })
        .collect()
}

/// The cut direction a per-setup simulation GROUP stock is stamped with.
///
/// Two faces, not six. A group stock is built in the SETUP-LOCAL frame,
/// where local −Z is always the tool axis, so the tool always arrives
/// from local `FromTop`. `FaceUp::Bottom` is the one face whose local Z
/// runs against the global Z the dexel columns are indexed on, so it is
/// the one face that stamps `FromBottom`.
///
/// # Do not replace this with `SetupTransformInfo::cut_direction()`
///
/// That accessor answers a DIFFERENT question — which side the tool
/// arrives from in the stock-relative GLOBAL frame — and returns
/// `FromFront` / `FromBack` / `FromLeft` / `FromRight` for the four
/// lateral faces. It feeds the global playback stock. This rule feeds the
/// per-setup group stock, which every metric, gate, collision check and
/// checkpoint mesh is computed on. The two agree on `Top` and `Bottom`
/// and diverge on the four laterals, and that divergence is the design,
/// not a defect. `compute/transform.rs:493` records two earlier defects
/// in exactly this table (G-LATERALSIGN, G-FRONTNAME), both of which came
/// from reading one question as the other.
///
/// STK-06 gave the rule this one home. It used to be an untitled `_` arm
/// written out in two files, which read as an oversight rather than as a
/// decision.
///
/// CMP-19 moved this rule here, beside [`SimGroupEntry::direction`], so the
/// GUI request builder can reach it too. That builder wrote the constant
/// `FromTop` until 2026-09-18, which keyed a flipped setup the same as an
/// upright one.
///
/// The S5 simulation prefix hash reads what this returns
/// (`compute/sim_prefix.rs`), so the answer must not move for a lateral
/// setup without a deliberate cache break.
pub fn group_stock_cut_direction(face_up: FaceUp) -> StockCutDirection {
    match face_up {
        FaceUp::Top => StockCutDirection::FromTop,
        FaceUp::Bottom => StockCutDirection::FromBottom,
        // The tool axis is setup-local Z on a lateral face too.
        FaceUp::Front | FaceUp::Back | FaceUp::Left | FaceUp::Right => StockCutDirection::FromTop,
    }
}

/// The three tool fields of a [`SimToolpathEntry`], all derived from one
/// [`ToolConfig`].
///
/// **One derivation, two builders.** `tool`, `flute_count` and
/// `tool_summary` are three views of the same `ToolConfig`; each request
/// builder used to write all three by hand.
///
/// F029: refuses a tool outside its domain; no cutter is built from it.
///
/// P29-11 11-1: the flute count of each sample is the flute count of the
/// built tool, so every load door of a sample reads one count
/// (`feeds::cut_load::OperatingPoint::of_sample`). A debug build asserts it.
pub fn entry_tool_fields(
    tool: &ToolConfig,
) -> Result<(Arc<ToolDefinition>, u32, String), crate::tool::ToolGeometryError> {
    let cutter = crate::compute::cutter::build_cutter(tool)?;
    let flute_count = tool.flute_count_planning();
    debug_assert_eq!(
        flute_count, cutter.flute_count,
        "a sample's flute count is the flute count of its built tool"
    );
    Ok((Arc::new(cutter), flute_count, tool.summary()))
}

/// Whether a toolpath's dexel engagement metrics mean nothing
/// ([`SimToolpathEntry::metrics_not_applicable`]).
///
/// **One predicate, two builders.** Three signals answer it, in falling
/// order of authority: the §6.E first-class drill op, a `MoveIntent::Drilling`
/// move, and the declared drill cycle of the op (P29-11 L-1, S7: the cut
/// list of `OperationConfig::cuts` declares `CutKind::Drill` exactly on the
/// two drilling op kinds). The GUI builder tested the operation kind alone
/// until 2026-09-18. The three agreed for every shipped generator — only
/// `ops/drill.rs` emits the intent, and it emits it on the two drilling op
/// kinds — so the divergence was structural, not live.
pub fn entry_metrics_not_applicable(
    has_drill_op: bool,
    toolpath: &Toolpath,
    operation: &crate::compute::catalog::OperationConfig,
) -> bool {
    has_drill_op
        || toolpath
            .moves
            .iter()
            .any(|m| matches!(m.intent, crate::toolpath::MoveIntent::Drilling))
        || operation
            .cuts(&crate::feeds::entry_rule::ConfiguredEntry::registry_default(operation))
            .declares(crate::limits::CutKind::Drill)
}

/// Fewest moves a toolpath needs before it can remove material.
///
/// One move defines a position but no swept segment, so there is nothing to
/// stamp.
pub const MIN_SIMULATED_MOVES: usize = 2;

/// Whether a toolpath of `move_count` moves can change the stock.
///
/// G-RESTLEVELS: no simulation builder filters on this any more. Both
/// builders carve every enabled result, an empty one included (with no
/// change), so an empty operation keeps its own `prior_stocks` snapshot
/// (G-STICKYEMPTY) and never takes the phantom slot that the rest op after
/// it needs. [`PhantomPriorStockScan::visit`] therefore takes "a result
/// exists" from both builders.
///
/// The one reader is the rest-snapshot rule
/// (`ProjectSession::source_is_current`): a result generated AFTER the
/// simulation that cannot change the stock does not make a snapshot out of
/// date.
pub fn contributes_simulated_motion(move_count: usize) -> bool {
    move_count >= MIN_SIMULATED_MOVES
}

/// Incremental scan for the single [`SimGroupEntry::phantom_prior_stock`]
/// candidate within one simulation group.
///
/// Both request builders (the core session's `run_simulation` and the GUI
/// controller's `build_simulation_groups`) walk a setup's toolpath configs
/// in plan order to assemble one group's `toolpaths` vec, resolving "has
/// this been generated yet" differently (core reads `self.results`, the
/// GUI reads `gui.toolpath_rt`). This scan factors out the shared decision
/// so the two walks can't drift: feed every toolpath config via
/// [`Self::visit`], in plan order, passing how many entries have already
/// been pushed into the group's `toolpaths` vec so far (`entries_so_far`).
/// The scan locks in its answer — a phantom slot, or none — at the FIRST
/// enabled config with no generated result, matching the validity rule
/// documented on `phantom_prior_stock`: every later pending op is left
/// alone, `resolved()` just keeps returning `true` for it.
#[derive(Default)]
pub struct PhantomPriorStockScan {
    resolved: bool,
    phantom: Option<(usize, ToolpathId)>,
}

impl PhantomPriorStockScan {
    /// Consider one toolpath config in plan order. A no-op once the scan
    /// has already resolved (found the first enabled-but-ungenerated
    /// config, whether or not it needed a phantom).
    ///
    /// `has_generated_result` means "this op holds a result, which the
    /// builder carves, an empty one included" — see
    /// [`contributes_simulated_motion`] (G-RESTLEVELS).
    pub fn visit(
        &mut self,
        entries_so_far: usize,
        enabled: bool,
        has_generated_result: bool,
        id: ToolpathId,
        stock_source: crate::compute::config::StockSource,
    ) {
        if self.resolved || !enabled || has_generated_result {
            return;
        }
        self.resolved = true;
        if stock_source == crate::compute::config::StockSource::FromRemainingStock {
            self.phantom = Some((entries_so_far, id));
        }
    }

    /// True once the scan has locked in its answer (found the first
    /// enabled-but-ungenerated config). Callers can use this to skip the
    /// bookkeeping cheaply once nothing more can change the outcome.
    pub fn resolved(&self) -> bool {
        self.resolved
    }

    /// Consume the scan, returning the phantom candidate (if any) to store
    /// on the group's [`SimGroupEntry::phantom_prior_stock`].
    pub fn finish(self) -> Option<(usize, ToolpathId)> {
        self.phantom
    }
}

/// What the surface that asks for the run reads (mesh on request, stage 1).
/// One owner for each statement: the GUI lane builder
/// (`core_simulation_request` in `rs_cam_viz`) writes `Viewer`, and the
/// session door (`build_sim_request`) writes `Batch`. The type has no
/// `Default`: each caller states its choice.
#[derive(Debug, Clone)]
pub enum SimReads {
    /// The GUI viewer. MCP screenshot, inspect and scrub read the GUI lane.
    /// The run builds the composite display mesh. It builds the per-vertex
    /// deviations when `deviation_models` is not empty.
    ///
    /// Row 48: the list holds each mesh model that an operation of the run
    /// cuts, one time (`ProjectSession::viewer_deviation_models`).
    ///
    /// FRAME CONTRACT (v3 fixture RCA, 2026-07-13): each of
    /// `deviation_models` is in the STOCK-RELATIVE global frame of the run:
    /// the world-space model moved by `-stock_bbox.min`
    /// ([`viewer_frame_moves_models`]). The composite mesh is in that frame
    /// (`transform_stock_mesh_to_global`). A world-frame model moves every
    /// comparison by the stock origin.
    Viewer {
        deviation_models: Vec<Arc<TriangleMesh>>,
    },
    /// A batch surface: the CLI, the session door, tests and instruments.
    /// The run builds no display mesh and no deviations. An image reads a
    /// kept checkpoint stock through `SimCheckpointMesh::build_mesh_at_stride`.
    ///
    /// Kept grids (stage 2): the run keeps only the grid slots that
    /// [`SimReadsKind::kept_grids`] names for `readers`. Every other
    /// checkpoint record stays with [`CheckpointStock::Dropped`].
    Batch { readers: BatchReaders },
}

/// The form of [`SimReads`] with no payload. The memo key and the memory
/// estimate read it. It has no `Default`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimReadsKind {
    Viewer,
    Batch,
}

impl SimReadsKind {
    /// THE rule: does a run of this kind build the display products (the
    /// composite mesh, the per-vertex deviations, the scrub stocks of the
    /// viewer)? The run (`finish_group` gate) and the estimate
    /// (`SimulationLoad::estimate_cells`, `display_stride_cap`,
    /// `index_stride_floor`) read this one function.
    #[must_use]
    pub const fn builds_display(self) -> bool {
        match self {
            Self::Viewer => true,
            Self::Batch => false,
        }
    }
}

impl SimReads {
    #[must_use]
    pub const fn kind(&self) -> SimReadsKind {
        match self {
            Self::Viewer { .. } => SimReadsKind::Viewer,
            Self::Batch { .. } => SimReadsKind::Batch,
        }
    }

    /// The retention rows of `groups`: the tool of each entry, and the
    /// readers of a batch surface. A viewer run states no reader: it keeps
    /// every slot ([`SimReadsKind::kept_grids`]).
    #[must_use]
    pub fn retention_groups(&self, groups: &[SimGroupEntry]) -> Vec<RetentionGroup> {
        let readers = match self {
            Self::Viewer { .. } => None,
            Self::Batch { readers } => Some(readers),
        };
        groups
            .iter()
            .map(|group| RetentionGroup {
                rows: group
                    .toolpaths
                    .iter()
                    .map(|entry| RetentionRow {
                        tool_id: Some(entry.tool_id),
                        reads_prior: readers.is_some_and(|r| r.prior.contains(&entry.id)),
                        reads_checkpoint: readers.is_some_and(|r| r.checkpoint.contains(&entry.id)),
                    })
                    .collect(),
                phantom_at: group.phantom_prior_stock.map(|(k, _)| k),
            })
            .collect()
    }

    /// The models of the per-vertex deviations: empty for a batch run and
    /// for a viewer run with no mesh model. The memo keys each model by
    /// content (P1).
    #[must_use]
    pub fn deviation_models(&self) -> &[Arc<TriangleMesh>] {
        match self {
            Self::Viewer { deviation_models } => deviation_models,
            Self::Batch { .. } => &[],
        }
    }
}

/// True when the frame of [`SimReads::Viewer`] is not the world frame, so
/// the request holds a moved copy of each model and not the model itself.
/// The builder of the list and the memory estimate read this one rule.
#[must_use]
pub fn viewer_frame_moves_models(stock_bbox: &BoundingBox3) -> bool {
    stock_bbox.min != P3::origin()
}

/// The display products of a [`SimReads::Viewer`] run.
#[derive(Clone)]
pub struct SimDisplay {
    /// The display mesh of the final stock, in the zero-rooted
    /// stock-relative global frame.
    ///
    /// S0: the stock carries across Z-axis groups, so the mesh of the LAST
    /// Z-axis group holds every Z-axis cut, and it is the only Z-axis mesh
    /// here. A lateral group's mesh is appended only when the run has no
    /// Z-axis group (G-LATERALSCRUB: its fresh block would cover the carried
    /// cuts).
    ///
    /// **`Arc`-shared** (M4, memory programme 2026-10-01). The GUI keeps the
    /// same mesh in its view state and in the session it adopts the run
    /// into. A plain `StockMesh` made that adopt a deep copy of about
    /// 96 B per grid cell per group.
    pub mesh: Arc<StockMesh>,
    /// The per-vertex deviations of `mesh` against
    /// `SimReads::Viewer::deviation_models`; `None` with no model.
    pub deviations: Option<Vec<f32>>,
}

/// Request for a full stock simulation.
pub struct SimulationRequest {
    /// Per-setup groups, processed sequentially on one stock.
    pub groups: Vec<SimGroupEntry>,
    pub stock_bbox: BoundingBox3,
    pub stock_top_z: f64,
    pub resolution: f64,
    pub spindle_rpm: u32,
    pub rapid_feed_mm_min: f64,
    /// What the surface reads: the display products or not. Required.
    pub reads: SimReads,
    /// F-034: when `Some`, the simulator post-processes the cut trace
    /// and replaces each toolpath's naive `distance / feed`
    /// `total_runtime_s` with a kinematics-aware integrator estimate
    /// (`compute_cycle_time`). When `None`, runtime accounting stays
    /// byte-identical to pre-F-034. Carries the machine's
    /// `max_feed_mm_min` cap so the integrator can clamp commanded
    /// feeds inside the same envelope the controller would.
    pub kinematics: Option<KinematicsContext>,
}

impl SimulationRequest {
    /// The kept grid slots of this request ([`SimReadsKind::kept_grids`]
    /// on [`SimReads::retention_groups`]). `snapshot_group`: the group of
    /// the R1 snapshot that the run stores, or `None`.
    #[must_use]
    pub fn kept_grids(&self, snapshot_group: Option<usize>) -> KeptGrids {
        self.reads
            .kind()
            .kept_grids(&self.reads.retention_groups(&self.groups), snapshot_group)
    }

    /// The group of the R1 snapshot point (`snapshot_point`): the last
    /// group with an entry. `None` when the request carves nothing.
    #[must_use]
    pub fn snapshot_group(&self) -> Option<usize> {
        snapshot_point(self).map(|(group, _)| group)
    }
}

/// F-034 cycle-time integrator inputs. Bundles the kinematics limits
/// with the machine-wide max-feed cap so the integrator has the same
/// envelope information the controller would.
///
/// F-035 extends this with `use_predicted_feed_in_gates`: when set,
/// the simulator also builds a per-move `PredictedFeedMap` and the
/// chipload + power gates read predicted feed for each sample instead
/// of the commanded value. P20c: `SimulationOptions::default()` and the
/// GUI and CLI builders set it `true`; the strategy advisor's candidate
/// simulation keeps it `false`.
#[derive(Debug, Clone, Copy)]
pub struct KinematicsContext {
    pub kinematics: crate::machine::kinematics::MachineKinematics,
    pub max_feed_mm_min: f64,
    /// F-035 — when `true`, additionally stamp predicted achieved
    /// feeds on the resulting `SimulationCutTrace::predicted_feeds`
    /// for the chipload/power gates to consume.
    pub use_predicted_feed_in_gates: bool,
}

/// Metadata for one toolpath boundary in the simulation timeline.
///
/// **This is the one boundary type.** The viz worker and the viz
/// simulation state each carried a field-identical copy until
/// 2026-09-16, and three map sites copied one into the other. A new
/// field on one copy dropped out at every hop.
#[derive(Clone, Debug)]
pub struct SimBoundary {
    pub id: ToolpathId,
    pub name: String,
    pub tool_name: String,
    pub start_move: usize,
    pub end_move: usize,
    /// Cut direction for this toolpath's setup.
    pub direction: StockCutDirection,
}

/// Where one run-global move sits: its boundary, its toolpath and the
/// toolpath's own (local) move index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveLocation {
    /// The position of the boundary in the run's boundary list.
    pub boundary_index: usize,
    pub toolpath_id: ToolpathId,
    /// The toolpath's own move index: `global - start_move`.
    pub local_move: usize,
}

/// G-RAPIDFRAME: the ONE map from a run-global move index to the boundary
/// that holds it.
///
/// The simulator sets `start_move` to the run's move count before a
/// toolpath and `end_move` to the count after it (`run_simulation_memoized`),
/// so a boundary is the half-open range `[start_move, end_move)`. Its last
/// move is `end_move - 1`, and `end_move` is the next toolpath's first move.
/// An empty toolpath holds no move.
///
/// Every consumer that attributes a move number to a toolpath (diagnostics,
/// the triage, MCP `inspect_collisions`, the GUI issue list and timeline)
/// calls this function. Do not compare a move with a boundary anywhere else.
///
/// `boundaries` gives `(toolpath_id, start_move, end_move)` per boundary,
/// in run order.
pub fn locate_global_move<I>(boundaries: I, global_move: usize) -> Option<MoveLocation>
where
    I: IntoIterator<Item = (ToolpathId, usize, usize)>,
{
    boundaries
        .into_iter()
        .enumerate()
        .find_map(|(boundary_index, (toolpath_id, start, end))| {
            if start <= global_move && global_move < end {
                Some(MoveLocation {
                    boundary_index,
                    toolpath_id,
                    local_move: global_move - start,
                })
            } else {
                None
            }
        })
}

/// The inverse of [`locate_global_move`]: the run-global index of the
/// toolpath's own move `local_move`.
///
/// A toolpath can own more than one boundary. This function uses the first
/// boundary of the toolpath that holds `local_move`. It gives `None` when no
/// boundary of the toolpath is that long.
pub fn global_move_of_local<I>(
    boundaries: I,
    toolpath_id: ToolpathId,
    local_move: usize,
) -> Option<usize>
where
    I: IntoIterator<Item = (ToolpathId, usize, usize)>,
{
    boundaries.into_iter().find_map(|(id, start, end)| {
        (id == toolpath_id && local_move < end.saturating_sub(start)).then(|| start + local_move)
    })
}

impl SimBoundary {
    /// The `(toolpath_id, start_move, end_move)` view that
    /// [`locate_global_move`] reads.
    pub fn range(&self) -> (ToolpathId, usize, usize) {
        (self.id, self.start_move, self.end_move)
    }
}

/// A per-toolpath checkpoint capturing the stock state after simulation.
///
/// # The display mesh is built on demand (M2, memory programme 2026-10-01)
///
/// The checkpoint keeps the INPUTS of its display mesh, not the mesh. A
/// marching-cubes mesh costs about 96 B per grid cell, and the simulator made
/// one for every toolpath. [`Self::build_mesh`] runs the same three calls on
/// the same inputs as the eager build did, so its mesh is bit-identical to the
/// mesh this type used to store.
///
/// [`Self::stock`] is the per-setup LOCAL stock after this toolpath. It is
/// the same `Arc` as the `prior_stocks` entry of the next toolpath in the same
/// group (M3), because nothing changes the group stock between the two. The
/// last toolpath of a group has no next toolpath: its snapshot is shared only
/// with the group's tail phantom, if there is one, and is otherwise the one
/// unshared clone per group.
///
/// Kept grids (stage 2): every checkpoint record stays, so the indices,
/// `checkpoints.first()` and the S5 marks stay valid. A batch run drops the
/// stock of a slot that no reader reads ([`CheckpointStock::Dropped`]).
#[derive(Clone)]
pub struct SimCheckpointMesh {
    pub boundary_index: usize,
    /// Ordinal of the simulation group that produced this checkpoint.
    pub group_ordinal: usize,
    /// The per-setup **local** stock after this toolpath carved: the source
    /// of the display mesh and of the scrub stock ([`Self::scrub_stock`]).
    /// Frame: setup-local (world for an identity group, F-024).
    pub stock: CheckpointStock,
    /// The group's analytic drill operations up to and including this
    /// toolpath, in the frame of [`Self::stock`]. The mesh build appends
    /// them as cylinders.
    pub mesh_drill_ops: Vec<Arc<crate::ops::drill_op::DrillOp>>,
    /// The group's `local_to_global`, which [`transform_stock_mesh_to_global`]
    /// reads to put the mesh in the zero-rooted global frame.
    pub mesh_frame: Option<SetupTransformInfo>,
    /// The request's `stock_bbox.min`, which the identity arm of
    /// [`transform_stock_mesh_to_global`] subtracts.
    pub mesh_stock_min: P3,
    /// Frame of the scrub stock ([`Self::scrub_stock`]).
    ///
    /// * `None` — the zero-rooted stock-relative **global** playback frame.
    ///   Every setup whose tool axis is global Z (`FaceUp::Top`/`Bottom`)
    ///   lands here, which is every project that has ever shipped.
    /// * `Some(info)` — the **setup-local** frame; map it with
    ///   `info.local_to_global`. Lateral setups (`FaceUp::{Front,Back,Left,
    ///   Right}`) only.
    ///
    /// **G-LATERALSCRUB.** A lateral cut has no place in the global playback
    /// frame: its tool axis is a global X/Y dexel axis, and
    /// `dexel_stock_to_mesh` turns only the **Z** grid into a closed solid.
    /// The X/Y grids are open per-segment surfaces with no boolean, so an
    /// intact block hides them. So the scrub stock of a lateral checkpoint
    /// is its **local** stock, and playback replays that group's setup-local
    /// toolpaths into it with `StockCutDirection::FromTop`.
    pub stock_local_to_global: Option<SetupTransformInfo>,
    /// The display stride of the run: the stride [`Self::build_mesh`]
    /// samples the Z-grid on (memory programme 2026-10-01, degrade 4b). `1`
    /// is the full resolution. The memory preflight chose it
    /// (`budget::estimate::admit`, sim perf item C); the run reads it from
    /// its [`Admission`].
    ///
    /// The checkpoint carries it because a reader can outlive the session's
    /// result: an edit drops `ProjectSession`'s simulation, and the view
    /// keeps its checkpoints for scrub. Read the stride of a shown run here.
    pub display_stride: u32,
}

/// The stock of one checkpoint (kept grids, stage 2).
#[derive(Clone)]
pub enum CheckpointStock {
    /// The run kept the grid slot. The `Arc` is shared with the prior stock
    /// of the next entry (M3).
    Held(Arc<TriDexelStock>),
    /// A batch run kept no reader of this slot
    /// ([`SimReadsKind::kept_grids`]), so it holds no stock here.
    Dropped,
}

impl CheckpointStock {
    /// The stock, when the run kept it.
    #[must_use]
    pub const fn held(&self) -> Option<&Arc<TriDexelStock>> {
        match self {
            Self::Held(stock) => Some(stock),
            Self::Dropped => None,
        }
    }
}

/// The refusal of a read of a [`CheckpointStock::Dropped`] stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckpointStockDropped {
    /// The boundary index of the checkpoint.
    pub boundary_index: usize,
}

impl std::fmt::Display for CheckpointStockDropped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "The run did not keep the stock after toolpath {}: a batch run keeps only \
             the stocks that its readers read. Simulate in the viewer to see this stock.",
            self.boundary_index + 1
        )
    }
}

impl std::error::Error for CheckpointStockDropped {}

impl SimCheckpointMesh {
    /// The kept stock of this checkpoint.
    ///
    /// # Errors
    /// [`CheckpointStockDropped`] when a batch run dropped the stock.
    pub fn held_stock(&self) -> Result<&Arc<TriDexelStock>, CheckpointStockDropped> {
        self.stock.held().ok_or(CheckpointStockDropped {
            boundary_index: self.boundary_index,
        })
    }

    /// The stock the live-scrub viewport resets to and replays forward from,
    /// in the frame that [`Self::stock_local_to_global`] names.
    ///
    /// Item A (`planning/sim_perf_2026-12-09/HANDOVER.md` 7.4): the
    /// checkpoint holds no playback twin. The scrub stock comes from
    /// [`Self::stock`]:
    ///
    /// * a lateral checkpoint gives a clone of the stock (its own frame);
    /// * a Z-axis checkpoint gives the stock mapped to the zero-rooted
    ///   global frame by [`map_stock_to_global`]. `stock_bbox` is
    ///   `SimulationRequest::stock_bbox` (world).
    ///
    /// The map is exact when the stock extent is a whole number of cells on
    /// each mirrored axis. Else it takes the nearest node
    /// (`CarryMap::max_node_offset_mm`). The cost is one new grid and one
    /// pass over its cells; a caller keeps the result.
    ///
    /// # Errors
    /// [`CheckpointStockDropped`] when a batch run dropped the stock. A
    /// viewer run keeps every stock.
    pub fn scrub_stock(
        &self,
        stock_bbox: &BoundingBox3,
    ) -> Result<TriDexelStock, CheckpointStockDropped> {
        let stock = self.held_stock()?;
        Ok(if self.stock_local_to_global.is_some() {
            (**stock).clone()
        } else {
            map_stock_to_global(stock, &self.mesh_frame, stock_bbox)
        })
    }

    /// Build the display mesh of this checkpoint, in the ZERO-ROOTED
    /// stock-relative global frame.
    ///
    /// The mesh is extracted from the per-setup **local** stock, the analytic
    /// drill cylinders are appended, and [`transform_stock_mesh_to_global`]
    /// maps the result. This is the call sequence the simulator ran eagerly
    /// for every checkpoint before M2, on the same inputs, so the result is
    /// the same mesh bit for bit.
    ///
    /// The cost is one marching-cubes pass over the grid. A caller that
    /// shows the mesh keeps it; do not call this once per frame.
    ///
    /// Degrade 4b (memory programme 2026-10-01): the build samples the Z-grid
    /// on every [`Self::display_stride`]-th row and column. At stride 1 the
    /// mesh is the full-resolution mesh, bit for bit.
    ///
    /// # Errors
    /// [`CheckpointStockDropped`] when a batch run dropped the stock.
    pub fn build_mesh(&self) -> Result<StockMesh, CheckpointStockDropped> {
        self.build_mesh_at_stride(self.display_stride)
    }

    /// [`Self::build_mesh`] on every `stride`-th row and column of the
    /// Z-grid. The run book (`export::runbook`) picks the stride that fits
    /// its image width, so a mesh for a small image costs a small part of
    /// the full mesh. A stride of 0 reads as 1.
    ///
    /// # Errors
    /// [`CheckpointStockDropped`] when a batch run dropped the stock. The
    /// run keeps the stock of each run-book segment end and of each group
    /// tail ([`SimReadsKind::kept_grids`]).
    pub fn build_mesh_at_stride(&self, stride: u32) -> Result<StockMesh, CheckpointStockDropped> {
        let stride = stride.max(1);
        let stock = self.held_stock()?;
        let mut local_mesh = dexel_stock_to_mesh_strided(stock, stride);
        // §6.E append analytic walls for the holes the display grid cannot
        // resolve, clipped to this stock. The walls are in local-frame
        // coordinates; the transform below re-frames them with the stock.
        if !self.mesh_drill_ops.is_empty() {
            let refs: Vec<&crate::ops::drill_op::DrillOp> =
                self.mesh_drill_ops.iter().map(|d| d.as_ref()).collect();
            crate::stock::dexel_mesh::append_drill_cylinders(&mut local_mesh, stock, stride, &refs);
        }
        Ok(transform_stock_mesh_to_global(
            &local_mesh,
            &self.mesh_frame,
            self.mesh_stock_min,
        ))
    }
}

/// Per-dexel-column deviation: a column's material top vs the model
/// surface at the column's world XY. Positive = leftover material,
/// negative = overcut.
///
/// This is the POINTWISE counterpart to [`SimulationResult::deviations`].
/// The vertex path measures on the extracted mesh, whose vertex heights
/// are corner-bilinear averages of 2×2 dexel columns
/// (`dexel_mesh_mc::z_grid_marching_cubes`). That average is fine for
/// display, but it filters machined micro-texture by how spatially
/// coherent the texture is relative to the dexel grid: grid-locked ridge
/// patterns survive the average while phase-diverse ones cancel, so two
/// surfaces with identical real texture can histogram very differently
/// (P2.g Task 1, 2026-07-09 — the B75-vs-D fine-tier "gap" was exactly
/// this). Quality metrics and fidelity histograms should use these
/// unaveraged column samples instead.
#[derive(Debug, Clone, Copy)]
pub struct ColumnDeviation {
    /// World-frame x of the dexel column center.
    pub x: f64,
    /// World-frame y of the dexel column center.
    pub y: f64,
    /// `column_top_z − model_z` at (x, y) in world frame (mm).
    pub dev: f32,
    /// Ordinal of the setup group whose stock this column samples.
    /// Multi-setup projects sample the same world XY once per group —
    /// consumers comparing branches or binning quality must either
    /// filter to the relevant group or accept per-group duplicates.
    pub group: usize,
    /// Column material top in the setup group's LOCAL stock frame (mm) —
    /// the raw dexel top before `local_to_global`. This is the sim's own
    /// final surface sample; probes compare it directly against re-stamps
    /// or envelopes evaluated on the same (local-frame) grid without a
    /// model query or frame round-trip (P2.g three-way probe).
    pub top_z: f32,
    /// Row of this column in the setup group's dexel z-grid. Together
    /// with [`Self::col`] this identifies the exact grid cell with no
    /// frame round-trip — `prior_stocks` snapshots share the same grid
    /// geometry, so probes can index them directly.
    pub row: usize,
    /// Column (grid u-axis index) of this column in the setup group's
    /// dexel z-grid. See [`Self::row`].
    pub col: usize,
}

/// Full result from a stock simulation run.
///
/// The `Clone` exists for two reasons. [`Command`](crate::session::Command)
/// derives it, and `AdoptSimulation` carries this type. Since WP14b
/// [`ProjectSession`](crate::session::ProjectSession) derives `Clone` too.
/// A clone copies the per-vertex deviations and shares the display mesh,
/// the checkpoints, the cut trace and the prior stocks, which are each
/// behind an `Arc`. That copied weight IS the session clone's cost.
///
/// The type publishes no `Debug`: three of its field types are display
/// meshes that carry none.
#[derive(Clone)]
pub struct SimulationResult {
    /// The display products: `Some` for a [`SimReads::Viewer`] run. `None`
    /// for a [`SimReads::Batch`] run and for a session copy of a GUI run.
    pub display: Option<SimDisplay>,
    pub total_moves: usize,
    pub boundaries: Vec<SimBoundary>,
    /// Per-toolpath checkpoints, in boundary order.
    ///
    /// **`Arc`-shared, not owned** (S5, `sim_prefix.rs`): a checkpoint is a
    /// full dexel-grid clone plus a share of the local stock its mesh is
    /// built from (M2), so it is the heaviest per-toolpath artifact the
    /// simulation produces. The prefix memo holds the
    /// prefix's checkpoints across fixpoint rounds, and sharing them with the
    /// result they came from is what keeps that memo from doubling the
    /// simulator's peak footprint. Consumers read through the `Arc`; nothing in
    /// the tree mutates a checkpoint after it is produced.
    pub checkpoints: Vec<Arc<SimCheckpointMesh>>,
    /// Rapid-through-stock collisions detected during simulation.
    pub rapid_collisions: Vec<RapidCollision>,
    /// Move indices with rapid collisions (for timeline markers).
    pub rapid_collision_move_indices: Vec<usize>,
    pub cut_trace: Option<Arc<SimulationCutTrace>>,
    /// The cell size (mm) of every dexel grid of the run: the request after
    /// the minimum floor (`budget::grid::floor_cell`). No grid is coarsened
    /// (sim perf item A), so each group grid, lateral groups included, has
    /// these bits (W3; `group_start_stock` asserts it in a debug build).
    ///
    /// M1 provenance for the column deviations of a checkpoint
    /// ([`collect_checkpoint_column_deviations`]) and every count derived
    /// from them. A column population scales with cell⁻², so a consumer
    /// compares on-size percentages or collision counts only at one cell
    /// (`MEASUREMENT_DOMAINS.md` X-9).
    pub column_grid_cell_mm: f64,
    /// Per-toolpath snapshots of the material stock *before* that toolpath
    /// carves. Keyed by toolpath id. Used by the dressup air-cut filter and
    /// rest-machining-aware generators.
    ///
    /// The entry of toolpath k+1 is the SAME `Arc` as
    /// `SimCheckpointMesh::stock` of toolpath k in the same group (M3).
    ///
    /// Kept grids (stage 2): a batch run holds an entry only for a kept slot
    /// ([`SimReadsKind::kept_grids`]); every rest reader's slot is kept.
    ///
    /// Every generated toolpath keeps an entry, not only a rest consumer.
    /// B19: `ProjectSession`'s generation reads `prior_stocks[id]` only for
    /// an operation whose `StockSource::reads_machined_stock` is true. A
    /// `Fresh` operation reads only the board, so its entry here does not
    /// change the moves it emits. The entry of toolpath k+1 shares its
    /// `Arc` with checkpoint k (M3), so the entry costs no extra stock.
    pub prior_stocks: std::collections::HashMap<ToolpathId, Arc<TriDexelStock>>,
    /// How each `prior_stocks` snapshot was made: the cell the request
    /// asked for and the toolpaths carved before the consumer. Same keys
    /// as `prior_stocks`. See [`crate::compute::source_stock`].
    pub prior_stock_sources:
        std::collections::HashMap<ToolpathId, crate::compute::source_stock::SourceStock>,
    /// `Some` when [`Self::mesh`] (and every checkpoint mesh) is coarser than
    /// the simulation grid (memory programme 2026-10-01, degrade 4b). `None`
    /// means the full resolution. [`DisplayMeshDegrade::describe`] gives the sentence for
    /// the banner, the MCP reply and the diagnostics.
    ///
    /// [`Self::deviations`] are per vertex of [`Self::mesh`], so they follow
    /// the stride. The column deviations of a checkpoint read the grid and
    /// do not.
    pub display_degrade: Option<DisplayMeshDegrade>,
    /// S0: one record per group this run simulated, in group order: the
    /// stock the group started from (carried, or fresh and why). See
    /// [`crate::compute::stock_carry`].
    pub group_starts: Vec<SimGroupStart>,
    /// S3: the volume each applied stock change added and removed, in
    /// group order and, within a group, in list order. Empty for a run with
    /// no stock change. See [`crate::compute::stock_change_apply`].
    pub stock_change_volumes: Vec<crate::compute::stock_change_apply::StockChangeVolume>,
    /// K1: every move that puts the tool inside an obstacle of its setup,
    /// at most one per move, in run order. Every move class is checked,
    /// the rapids included, with the cutter, the shank and the holder, in
    /// the setup frame. Each is a collision: the diagnostics add them to
    /// `collision_count`.
    pub obstacle_collisions: Vec<crate::compute::obstacle::ObstacleCollision>,
    /// G-CENTRECUT (SAFETY): every fed move where a tool that does not cut
    /// at its centre goes down into stock steeper than its limit angle or
    /// plunges deeper than its blade protrusion, at most one per move, in
    /// run order. Absolute limits from the tool; a descent in air is not a
    /// finding. Export warns on any of them
    /// ([`non_centre_cutting_warning_rows`]).
    pub non_centre_cutting_descents: Vec<ToolpathCoreDescent>,
    /// K5 ReachFlute (feeds contract P7): every fed move where wood stands
    /// over the tool tip higher than its flute length, inside the cutter
    /// radius, at most one per move, in run order; a drill entry gives one
    /// per hole. Empty for a toolpath = measured clean. The diagnostics and
    /// the export read [`flute_overreach_row`] (the ninth shared decision).
    pub flute_overreach: Vec<ToolpathFluteOverreach>,
    /// P22-0c-4 (design section 5.2): every move where the shank, a holder
    /// band or a hard shoe part meets the live stock, at most one per move
    /// per zone, in run order: fed moves and rapids. Empty for a toolpath
    /// = measured clean. A fed contact is `project.holder_collision`
    /// ([`body_contact_row`]); with a fresh trace it supersedes the mesh
    /// holder check (ruling Q1). A rapid contact is also in
    /// [`Self::rapid_collisions`].
    pub body_contacts: Vec<ToolpathBodyContact>,
    /// Row 5d: each rapid beside a wall that the simulation cell cannot
    /// decide. It is no collision: it is not in [`Self::rapid_collisions`],
    /// and one information line per toolpath names it
    /// ([`undecided_rapid_row`]).
    pub undecided_rapids: Vec<ToolpathUndecidedRapid>,
    /// Row 34, stage 2: the thin, tall wood on the last stock of each group
    /// that carved a toolpath, in run order. It is a part of the run record
    /// because a GUI session keeps no checkpoint. One caution per setup
    /// names it (`stock::sim_triage::thin_wood_diagnostic`).
    pub thin_wood: Vec<crate::stock::standing_islands::ThinWoodReading>,
}

/// The [`SimulationResult::thin_wood`] of a run. The retention rule keeps
/// the last stock of each group (`SimReadsKind::kept_grids`).
fn thin_wood_readings(
    boundaries: &[SimBoundary],
    checkpoints: &[Arc<SimCheckpointMesh>],
) -> Vec<crate::stock::standing_islands::ThinWoodReading> {
    use crate::stock::standing_islands::{ThinWoodOutcome, ThinWoodReading, measure_thin_wood};
    checkpoints
        .chunk_by(|a, b| a.group_ordinal == b.group_ordinal)
        .filter_map(<[_]>::last)
        .filter_map(|last| {
            Some(ThinWoodReading {
                after: boundaries.get(last.boundary_index)?.id,
                outcome: last
                    .stock
                    .held()
                    .map_or(ThinWoodOutcome::NoStock, |stock| measure_thin_wood(stock)),
            })
        })
        .collect()
}

/// Row 5d: one undecided rapid
/// ([`crate::stock::collision::RapidVerdict::Undecided`]) and the toolpath
/// it belongs to. `rapid.move_index` is the toolpath's own move index.
#[derive(Debug, Clone)]
pub struct ToolpathUndecidedRapid {
    pub toolpath_id: ToolpathId,
    pub rapid: UndecidedRapidMove,
}

/// Row 5d: the information line of the undecided rapids of toolpath `id` in
/// `all`, or `None` when the run recorded none. It gives the count and the
/// end of the first one in the G-code frame.
///
/// The stated width is the sub-sample pitch of the stamps: the footprint
/// read (`TriDexelStock::wood_in_footprint`) sees no wood narrower than it.
/// Row 23: a rapid at wood of an unknown height
/// ([`UndecidedWhy::UnknownHeight`]) has another cause, so the line names it
/// and gives the count of each cause.
#[must_use]
pub fn undecided_rapid_row(
    all: &[ToolpathUndecidedRapid],
    id: ToolpathId,
    frame: ContactFrame,
    cell_mm: Option<f64>,
) -> Option<UndecidedRapidRow> {
    let hits = || all.iter().filter(|hit| hit.toolpath_id == id);
    let first = hits().next()?.rapid.clone();
    let count = hits().count();
    let unknown = hits()
        .filter(|hit| match hit.rapid.why {
            UndecidedWhy::UnknownHeight => true,
            UndecidedWhy::NarrowWood => false,
        })
        .count();
    let feature = match cell_mm {
        // Rounded up to 0.01 mm: the text never states less than the pitch.
        Some(cell) => format!(
            "wood at the tool edge ({:.2} mm or less)",
            (crate::dexel_stock::sub_sample_pitch_mm(cell) * 100.0 - 1e-9).ceil() / 100.0
        ),
        None => "wood at the tool edge".to_owned(),
    };
    let effect = format!(
        "not decided on {count} rapid{}, first at {}",
        if count == 1 { "" } else { "s" },
        frame.text(first.end)
    );
    let unknown_text = "a cell at the tool edge holds wood, but the height of the wood at the \
                        tool is not known";
    let needs = "a smaller cell lowers this limit in proportion";
    let note = |effect: &str| {
        crate::limits::resolution::note_text(
            "Rapid beside a wall",
            effect,
            &feature,
            cell_mm,
            None,
            needs,
        )
    };
    let text = if unknown == 0 {
        note(&effect)
    } else if unknown == count {
        format!("Rapid beside a wall: {effect}: {unknown_text}; {needs}")
    } else {
        note(&format!(
            "{effect}: on {unknown} of them {unknown_text}; on the others"
        ))
    };
    let hint = if unknown == 0 {
        "Not a collision: no wood was found inside the tool. Simulate with a smaller cell, or \
         look at the rapid beside the wall."
    } else {
        "The simulation cannot show that this rapid is clear. Simulate with a smaller cell, or \
         look at the rapid beside the wall."
    };
    Some(UndecidedRapidRow {
        count,
        first,
        text,
        hint,
    })
}

/// The answer of [`undecided_rapid_row`].
#[derive(Debug, Clone)]
pub struct UndecidedRapidRow {
    /// The number of undecided rapids of the toolpath.
    pub count: usize,
    /// The first one.
    pub first: UndecidedRapidMove,
    /// The information line.
    pub text: String,
    /// What to do about it.
    pub hint: &'static str,
}

/// P22-0c-4: one shank, holder or shoe contact
/// ([`crate::stock::collision::BodyContact`]) and the toolpath it belongs
/// to. `contact.move_index` is the toolpath's own move index.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolpathBodyContact {
    pub toolpath_id: ToolpathId,
    pub contact: crate::stock::collision::BodyContact,
}

/// P22-0c-4: the row of the fed shank, holder and shoe contacts of
/// toolpath `id` in `all`, or `None` when the run recorded none. The text
/// gives the count, the zone kinds, and the worst contact with its zone
/// and its position in the G-code frame. The project diagnostics, the
/// triage and the export read it (`project.holder_collision`).
#[must_use]
pub fn body_contact_row(
    all: &[ToolpathBodyContact],
    id: ToolpathId,
    frame: ContactFrame,
) -> Option<String> {
    let hits: Vec<_> = all
        .iter()
        .filter(|hit| hit.toolpath_id == id)
        .map(|hit| &hit.contact)
        .filter(|c| c.motion == crate::stock::collision::ContactMotion::Fed)
        .collect();
    let worst = hits.iter().max_by(|a, b| {
        (a.material_over_tip_mm - a.zone_bottom_mm)
            .total_cmp(&(b.material_over_tip_mm - b.zone_bottom_mm))
    })?;
    let zones: std::collections::BTreeSet<String> = hits.iter().map(|c| c.zone_text()).collect();
    Some(format!(
        "{} fed move(s) put the {} into the stock, measured by the simulation (worst: the {} \
         at move {} at {}, {:.2} mm of wood over its bottom {:.2} mm above the tip)",
        hits.len(),
        zones.into_iter().collect::<Vec<_>>().join(", "),
        worst.zone_text(),
        worst.move_index,
        frame.text(worst.position),
        worst.material_over_tip_mm - worst.zone_bottom_mm,
        worst.zone_bottom_mm,
    ))
}

/// Lead ruling 3 of 2026-12-26: the number of rapid moves of toolpath `id`
/// in `all` that put a holder band into the stock. A move that two holder
/// bands strike counts one time, so the number is at most the number of
/// struck rapids. A contact of the shank or of a shoe part does not count.
#[must_use]
pub fn rapid_holder_contacts(all: &[ToolpathBodyContact], id: ToolpathId) -> usize {
    all.iter()
        .filter(|hit| {
            hit.toolpath_id == id
                && hit.contact.motion == crate::stock::collision::ContactMotion::Rapid
                && hit.contact.zone == crate::tool::body::ContactKind::Holder
        })
        .map(|hit| hit.contact.move_index)
        .collect::<std::collections::BTreeSet<usize>>()
        .len()
}

/// P22-0c-4: the number of fed shank, holder and shoe contacts of
/// toolpath `id` in `all` (the measured holder count, ruling Q1).
#[must_use]
pub fn fed_body_contact_count(all: &[ToolpathBodyContact], id: ToolpathId) -> usize {
    all.iter()
        .filter(|hit| {
            hit.toolpath_id == id
                && hit.contact.motion == crate::stock::collision::ContactMotion::Fed
        })
        .count()
}

/// K5 ReachFlute: one flute overreach
/// ([`crate::stock::collision::FluteOverreach`]) and the toolpath it
/// belongs to. `overreach.move_index` is the toolpath's own move index.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolpathFluteOverreach {
    pub toolpath_id: ToolpathId,
    pub overreach: crate::stock::collision::FluteOverreach,
}

/// K5 ReachFlute: what a simulation measured for one toolpath it carved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FluteReach {
    /// No wood stood over the tip above the flute: measured clean.
    Within,
    /// The row of [`flute_overreach_row`].
    Over(String),
}

/// K5 ReachFlute, the ninth shared decision: what `result` measured for
/// toolpath `id`. The caller states that the run carved the toolpath and
/// is fresh for it (`ProjectSession::flute_reach_measured`). `program_shift`
/// moves a simulation position into the G-code frame
/// ([`ContactFrame`], P22-0c-3).
#[must_use]
pub fn flute_reach(result: &SimulationResult, id: ToolpathId, frame: ContactFrame) -> FluteReach {
    flute_overreach_row(result, id, frame).map_or(FluteReach::Within, FluteReach::Over)
}

/// K5 ReachFlute: the row of the simulation for toolpath `id`, or `None`
/// when the run recorded no flute overreach for it. The text gives the count and the worst overreach,
/// its position in the G-code frame (P22-0c-3). The diagnostics
/// (`tool.flute_overreach`) and the export door read it on every surface.
pub fn flute_overreach_row(
    result: &SimulationResult,
    id: ToolpathId,
    frame: ContactFrame,
) -> Option<String> {
    flute_contact_row(&result.flute_overreach, id, frame)
}

/// The row of [`flute_overreach_row`] over the flute-top contacts `all` of
/// a run (the session result, or the GUI copy of the evidence).
#[must_use]
pub fn flute_contact_row(
    all: &[ToolpathFluteOverreach],
    id: ToolpathId,
    frame: ContactFrame,
) -> Option<String> {
    let hits: Vec<_> = all
        .iter()
        .filter(|hit| hit.toolpath_id == id)
        .map(|hit| &hit.overreach)
        .collect();
    let worst = hits
        .iter()
        .max_by(|a, b| a.material_over_tip_mm.total_cmp(&b.material_over_tip_mm))?;
    // Check 1 (2026-11-24): the row states the depth past the flute, the
    // wood over the tip minus the flute length, and the fix. A drill hole
    // gives one record per hole, so its worst record is the deepest hole.
    Some(format!(
        "flute {:.2} mm: {} move(s) have wood over the tip above the flute, measured by the \
         simulation (worst: move {} at {}, {:.2} mm of wood over the tip, {:.2} mm past the \
         flute); below the flute top the chips have no path out and the shank rubs. Fix: use \
         a tool with a longer flute, or cut in shallower steps",
        worst.flute_length_mm,
        hits.len(),
        worst.move_index,
        frame.text(worst.position),
        worst.material_over_tip_mm,
        worst.material_over_tip_mm - worst.flute_length_mm,
    ))
}

/// P22-0c-3 (one frame): the frame every contact finding states its
/// position in, the G-code frame of the toolpath's setup. A simulation
/// position is in the emission frame (the world frame on an identity
/// setup, the zero-rooted setup frame on a flipped or rotated one); the
/// export adds the setup's datum shift
/// (`gcode::export_datum_shift_for_toolpath`), so the shift moves a
/// position onto the G-code line the operator reads. The session builds
/// it per toolpath; a caller with no session (a test) states
/// [`Self::EMISSION`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactFrame {
    /// The shift from the emission frame to the G-code frame (mm).
    pub program_shift: P3,
}

impl ContactFrame {
    /// No shift: the caller states that the emission frame is the G-code
    /// frame.
    pub const EMISSION: Self = Self {
        program_shift: P3::new(0.0, 0.0, 0.0),
    };

    /// `p` (emission frame) in the G-code frame.
    #[must_use]
    pub fn to_program(self, p: P3) -> P3 {
        P3::new(
            p.x + self.program_shift.x,
            p.y + self.program_shift.y,
            p.z + self.program_shift.z,
        )
    }

    /// The position text of a contact finding: `X.. Y.. Z.. (G-code frame)`.
    #[must_use]
    pub fn text(self, p: P3) -> String {
        let q = self.to_program(p);
        format!("X{:.3} Y{:.3} Z{:.3} (G-code frame)", q.x, q.y, q.z)
    }
}

/// K7 (feeds contract P9): one measured point of a toolpath on its K2b
/// envelope. The case is "measured": the engagement of a simulation sample
/// ([`crate::feeds::engagement::Engagement::from_sample`]).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct MeasuredPoint {
    /// The index of the sample in the cut trace.
    pub sample_index: usize,
    /// The toolpath's own move index.
    pub move_index: usize,
    /// The measured depth and width.
    pub point: crate::feeds::envelope::CutPoint,
    /// The power of the sample (kW) at its effective feed, the number the
    /// power gate reads. `None` for a material with no force line.
    pub power_kw: Option<f64>,
    /// P20i: the feed of `power_kw` (mm/min), the feed the gates read
    /// (`tool_load::effective_feed_for_sample`).
    pub feed_mm_min: f64,
    /// Where the point sits against the ceilings of the envelope.
    pub placement: crate::feeds::envelope::Placement,
    /// For a point outside: the value the binding limit judges and the
    /// limit there.
    pub judged: Option<crate::feeds::envelope::JudgedValue>,
}

/// K7 (feeds contract P9): the measured engagement of one toolpath placed
/// against its K2b envelope. Ruling Q5: nothing here feeds Suggest; the
/// diagnostics, the export and the lineage read it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct EnvelopePlacement {
    /// The steady-state cutting samples placed (the gate's population).
    pub placed: usize,
    /// The samples outside a ceiling of the envelope.
    pub outside: usize,
    /// The point that crosses a ceiling by the largest share.
    pub worst: Option<MeasuredPoint>,
    /// The point of the largest power.
    pub peak: Option<MeasuredPoint>,
}

impl EnvelopePlacement {
    /// The warning text when a point sits outside, else `None`. It names
    /// the binding limit, the count and the worst point.
    #[must_use]
    pub fn outside_row(&self) -> Option<String> {
        let worst = self.worst.filter(|_| self.outside > 0)?;
        let crate::feeds::envelope::Placement::Outside { binding, margin } = worst.placement else {
            return None;
        };
        let judged = worst.judged.map_or_else(String::new, |j| {
            let at_feed = j.feed_mm_min.map_or_else(String::new, |f| {
                format!(" at the feed the power gate reads, F {f:.0} mm/min")
            });
            format!(
                "; {} {:.2} {} against the limit {:.2} {}{at_feed}",
                j.axis, j.measured, j.unit, j.limit, j.unit
            )
        });
        Some(format!(
            "the simulation measured {} of {} cutting samples outside the safe envelope; \
             the worst crosses the {} by {:.0} % (move {}: depth {:.2} mm, width {:.2} mm{judged})",
            self.outside,
            self.placed,
            binding.label(),
            -margin * 100.0,
            worst.move_index,
            worst.point.ap_mm,
            worst.point.ae_mm,
        ))
    }
}

/// K7 (feeds contract P9), the tenth shared decision: place the measured
/// engagement of toolpath `ctx.toolpath_id()` against `envelope`.
///
/// The population is the body group of the power gate
/// ([`crate::tool_load::locality::judged_group`], P29-6 ruling Q4: an
/// entry is a different cut and gets its own envelope in P29-8, row
/// `P28-21`). Each sample is one
/// [`crate::feeds::engagement::Engagement::from_sample`]; its power is
/// [`crate::tool_load::power::sample_power_kw`] at the effective feed. The
/// point is placed against the ceilings
/// ([`crate::feeds::envelope::SafeEnvelope::placement_of_measured`]).
///
/// P20i: the power of a point is judged by the gate's figure
/// ([`crate::tool_load::power::gate_sample_power`]: the emitted or reached
/// feed, the measured width, the rated power at the sample RPM of the
/// envelope's machine), not by the drawn Power edge. The finding and the
/// power gate therefore agree on every sample the gate grades.
/// The caller states that `trace` is fresh for the toolpath
/// (`ProjectSession::envelope_placement_measured`).
#[must_use]
pub fn envelope_placement(
    trace: &crate::stock::simulation_cut::SimulationCutTrace,
    ctx: &crate::tool_load::ToolpathLoadContext<'_>,
    envelope: &crate::feeds::envelope::SafeEnvelope,
) -> EnvelopePlacement {
    use crate::feeds::envelope::Placement;
    let line = ctx.material().force_line().ok();
    let sample_ctx = ctx.sample_context();
    let mut out = EnvelopePlacement {
        placed: 0,
        outside: 0,
        worst: None,
        peak: None,
    };
    // Lead decision (2026-11-05): a cone tool is judged at its engaged
    // diameter (`placement_of_measured`).
    let machine = envelope.machine();
    for (i, s) in trace.samples.iter().enumerate() {
        if s.toolpath_id != ctx.toolpath_id()
            // EXEMPT(P28-21)
            || crate::tool_load::locality::judged_group(s, &sample_ctx)
                != Some(crate::limits::CutGroup::Body)
        {
            continue;
        }
        let Some(engagement) = crate::feeds::engagement::Engagement::from_sample(s, ctx.tool())
        else {
            continue;
        };
        let feed = crate::tool_load::effective_feed_for_sample(s, &trace.predicted_feeds);
        let power_kw = line
            .and_then(|line| crate::tool_load::power::sample_power_kw(ctx.tool(), &line, s, feed));
        // P20i: the power figure the gate grades, when it grades the sample.
        let graded = line.and_then(|line| {
            crate::tool_load::power::gate_sample_power(
                ctx,
                machine,
                &line,
                s,
                &trace.predicted_feeds,
                &sample_ctx,
            )
        });
        let measured_tool = crate::feeds::envelope::MeasuredTool {
            d_eng_mm: engagement.d_eng_mm(),
            power: graded.map(|g| crate::feeds::envelope::MeasuredPower {
                required_kw: g.required_kw,
                available_kw: g.available_kw,
                feed_mm_min: g.feed_mm_min,
            }),
        };
        let point = MeasuredPoint {
            sample_index: i,
            move_index: s.move_index,
            point: engagement.cut_point(),
            power_kw,
            feed_mm_min: feed,
            placement: envelope.placement_of_measured(engagement.cut_point(), measured_tool),
            judged: None,
        };
        let point = match point.placement {
            Placement::Outside { binding, .. } => MeasuredPoint {
                judged: envelope.judged_value(binding, point.point, measured_tool),
                ..point
            },
            Placement::Inside { .. } => point,
        };
        out.placed += 1;
        if let Placement::Outside { margin, .. } = point.placement {
            out.outside += 1;
            let worse = match out.worst.map(|w| w.placement) {
                Some(Placement::Outside { margin: m, .. }) => margin < m,
                Some(Placement::Inside { .. }) | None => true,
            };
            if worse {
                out.worst = Some(point);
            }
        }
        let higher = match (power_kw, out.peak.and_then(|p| p.power_kw)) {
            (Some(p), Some(q)) => p > q,
            (Some(_), None) => true,
            (None, Some(_) | None) => out.peak.is_none(),
        };
        if higher {
            out.peak = Some(point);
        }
    }
    out
}

/// G-CENTRECUT: one core strike ([`crate::stock::collision::NonCentreCuttingDescent`])
/// and the toolpath it belongs to. `descent.move_index` is the toolpath's
/// own move index.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolpathCoreDescent {
    pub toolpath_id: ToolpathId,
    pub descent: crate::stock::collision::NonCentreCuttingDescent,
}

/// G-CENTRECUT, the eighth shared decision: the core row of toolpath `id`
/// in `result`, or `None` when the run recorded no core contact for it.
/// The text gives the count, the worst contact (its position in the G-code
/// frame, [`ContactFrame`]) and the limits of the core zone: the plunge
/// (the blade protrusion) and the dwell rule (`tool::body::CoreZone`: at
/// most the protrusion of descent along any piece of path with an XY
/// diameter of at most the core diameter). Every surface reads this one
/// text: the export, the toolpath diagnostics, the project diagnostics and
/// the triage.
#[must_use]
pub fn non_centre_cutting_row(
    result: &SimulationResult,
    id: ToolpathId,
    frame: ContactFrame,
) -> Option<String> {
    core_contact_row(&result.non_centre_cutting_descents, id, frame)
}

/// The row of [`non_centre_cutting_row`] over the core contacts `all` of a
/// run (the session result, or the GUI copy of the evidence).
#[must_use]
pub fn core_contact_row(
    all: &[ToolpathCoreDescent],
    id: ToolpathId,
    frame: ContactFrame,
) -> Option<String> {
    let hits: Vec<_> = all
        .iter()
        .filter(|hit| hit.toolpath_id == id)
        .map(|hit| &hit.descent)
        .collect();
    let worst = hits
        .iter()
        .max_by(|a, b| a.material_over_tip_mm.total_cmp(&b.material_over_tip_mm))?;
    Some(format!(
        "the tool does not cut at its centre, and {} move(s) push the centre into wood, \
         measured by the simulation (worst: move {} at {}, {:.2} mm of wood over the tip, \
         descent {:.1} deg; the limits are a {:.2} mm plunge, and at most {:.2} mm of \
         descent along any {:.2} mm of path)",
        hits.len(),
        worst.move_index,
        frame.text(worst.position),
        worst.material_over_tip_mm,
        worst.descent_angle_deg,
        worst.max_plunge_depth_mm,
        worst.max_plunge_depth_mm,
        worst.dwell_window_mm,
    ))
}

/// G-CENTRECUT (P22-0c-3, one answer per move): what a simulation measured
/// on the core of one toolpath whose tool has a core zone. It supersedes
/// the static `safety.non_centre_cutting_plunge` (as
/// `tool.flute_reach_within` supersedes `tool.reach_past_flute`, operator
/// ruling Q1): the static check reads the planner stock over the whole
/// entry disc from the entry start height; the kernel reads the live stock
/// under the core alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreContact {
    /// No wood stood under the core higher than the protrusion: measured
    /// clean.
    Clear,
    /// The row of [`non_centre_cutting_row`].
    Struck(String),
}

/// G-CENTRECUT: what `result` measured on the core for toolpath `id`. The
/// caller states that the run carved the toolpath, is fresh for it and
/// that its tool has a core (`ProjectSession::core_contact_measured`).
#[must_use]
pub fn core_contact(result: &SimulationResult, id: ToolpathId, frame: ContactFrame) -> CoreContact {
    non_centre_cutting_row(result, id, frame).map_or(CoreContact::Clear, CoreContact::Struck)
}

/// G-CENTRECUT: the export warning rows of a simulation for the toolpaths
/// `emitted` (P22-0b ruling 1: it warns, it never refuses). One row per
/// toolpath that holds a core contact: its name (from `name_of`) and
/// [`non_centre_cutting_row`] in the frame `frame_of` gives. The checked
/// export door reads it on every surface.
pub fn non_centre_cutting_warning_rows<'n>(
    result: &SimulationResult,
    emitted: &[ToolpathId],
    name_of: impl Fn(ToolpathId) -> Option<&'n str>,
    frame_of: impl Fn(ToolpathId) -> ContactFrame,
) -> Vec<String> {
    emitted
        .iter()
        .filter_map(|id| {
            let row = non_centre_cutting_row(result, *id, frame_of(*id))?;
            Some(format!("Toolpath '{}': {row}", name_of(*id).unwrap_or("?")))
        })
        .collect()
}

impl SimulationResult {
    /// The display stride this run built its meshes with: `1` for the full
    /// resolution. Every checkpoint carries the same value in
    /// [`SimCheckpointMesh::display_stride`].
    #[must_use]
    pub fn display_stride(&self) -> u32 {
        self.display_degrade.map_or(1, |d| d.stride)
    }
}

/// Error type for simulation failures.
#[derive(Debug, Clone)]
pub enum SimulationError {
    /// The simulation was cancelled via the cancel flag.
    Cancelled,
    /// The memory budget stopped the simulation (plan B3,
    /// `planning/memory_budget_2026-10-01/PLAN.md`).
    ///
    /// The simulation loop itself reads only the cancel flag, so it returns
    /// [`Self::Cancelled`] when a `crate::budget::BudgetGuard` stops it. The
    /// caller that holds the guard reads `stop_reason()` and gives this
    /// variant. A `try_reserve` site (plan item 8) can give it directly.
    OverBudget {
        /// The bytes the job needs: an estimate, or the resident size that
        /// the probe read.
        need_bytes: u64,
        /// The limit, in bytes.
        limit_bytes: u64,
    },
    /// K1: an obstacle of a setup cannot be resolved (a missing model).
    /// The simulation does not run: it would not check that obstacle.
    ObstacleRefused(String),
    /// S3: a stock change of the request cannot apply (a missing model, a
    /// mesh that is not closed, a full material slot table, ...). The
    /// simulation applies no partial result.
    StockChangeRefused {
        /// The `SetupData::id` of the setup that owns the change.
        setup_id: crate::ids::SetupId,
        /// The change id.
        change_id: crate::ids::StockChangeId,
        /// The change name.
        change_name: String,
        /// The rule the change breaks, as a sentence.
        reason: String,
    },
}

impl std::fmt::Display for SimulationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Simulation cancelled"),
            Self::ObstacleRefused(text) => f.write_str(text),
            Self::OverBudget {
                need_bytes,
                limit_bytes,
            } => write!(
                f,
                "Simulation stopped by the memory budget: needs about {}, the limit is {}",
                crate::budget::format_bytes(*need_bytes),
                crate::budget::format_bytes(*limit_bytes)
            ),
            Self::StockChangeRefused {
                setup_id,
                change_id,
                change_name,
                reason,
            } => write!(
                f,
                "Stock change '{change_name}' (id {}) of setup id {setup_id} refused: {reason}",
                change_id.raw()
            ),
        }
    }
}

impl std::error::Error for SimulationError {}

impl From<crate::budget::StopReason> for SimulationError {
    fn from(reason: crate::budget::StopReason) -> Self {
        match reason {
            crate::budget::StopReason::User => Self::Cancelled,
            crate::budget::StopReason::OverBudget {
                need_bytes,
                limit_bytes,
            } => Self::OverBudget {
                need_bytes,
                limit_bytes,
            },
        }
    }
}

fn hash_with<F>(write: F) -> u64
where
    F: FnOnce(&mut std::collections::hash_map::DefaultHasher),
{
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    write(&mut hasher);
    hasher.finish()
}

/// Hash of an [`OperationConfig`](crate::compute::catalog::OperationConfig). Captures *every* parameter that
/// can influence cutting load — including ones whose edits don't
/// change move geometry (e.g. `feed_rate`, `plunge_rate`, depth
/// staging on drill ops). Used at sim-time to stamp
/// [`SimulationProvenance::operation_config_hashes`] and at
/// load-report time to detect config-only edits that should
/// invalidate cached verdicts.
///
/// Implementation note: serialises via serde-json (already a workspace
/// dep) and hashes the bytes. The op config enum derives
/// `Serialize`/`Deserialize` so this is reliable; it's also
/// future-proof against new fields on op-specific configs.
///
/// F065: a serialise failure is a defect, not an empty config. It used to
/// fold to an empty byte string, so two different configs could hash
/// equal and a config-only edit could keep a stale verdict.
pub fn hash_operation_config(op: &crate::compute::catalog::OperationConfig) -> u64 {
    // serde-json output is stable for typed structs — field order is
    // determined by the struct definition, not by hash iteration.
    #[expect(
        clippy::expect_used,
        reason = "`OperationConfig` derives `Serialize` and holds no map, so serde-json cannot refuse it (it refuses only a non-string map key or a custom impl's error). `tests/a_signature_serialises_every_op_f065.rs` serialises the default of every operation type."
    )]
    let bytes = serde_json::to_vec(op).expect("an OperationConfig always serialises (F065)");
    hash_with(|hasher| {
        bytes.hash(hasher);
    })
}

/// Hash of a linearized toolpath. Used both at sim-time (to populate
/// [`SimulationProvenance::toolpath_hashes`]) and at load-report time
/// (to detect a stale cached trace by comparing the current toolpath
/// hash against the value stored on the trace).
pub(crate) fn hash_toolpath(toolpath: &Toolpath) -> u64 {
    use crate::compute::sim_prefix::digest::hash_f64_bits;
    hash_with(|hasher| {
        toolpath.moves.len().hash(hasher);
        for motion in &toolpath.moves {
            // F101: destructured, `..`-free, so a new `Move` field is a
            // compile error here until someone decides. The intent is not
            // hashed: it moves no material, and a saved trace whose hash
            // took it would read as stale. The feed cap is not hashed for
            // the same reason: the feed the move carries is hashed.
            let crate::toolpath::Move {
                target,
                move_type,
                intent: _,
                feed_cap: _,
            } = motion;
            hash_f64_bits(hasher, target.x);
            hash_f64_bits(hasher, target.y);
            hash_f64_bits(hasher, target.z);
            match *move_type {
                crate::toolpath::MoveType::Rapid => {
                    0_u8.hash(hasher);
                }
                crate::toolpath::MoveType::Linear { feed_rate } => {
                    1_u8.hash(hasher);
                    hash_f64_bits(hasher, feed_rate);
                }
                crate::toolpath::MoveType::ArcCW { i, j, feed_rate } => {
                    2_u8.hash(hasher);
                    hash_f64_bits(hasher, i);
                    hash_f64_bits(hasher, j);
                    hash_f64_bits(hasher, feed_rate);
                }
                crate::toolpath::MoveType::ArcCCW { i, j, feed_rate } => {
                    3_u8.hash(hasher);
                    hash_f64_bits(hasher, i);
                    hash_f64_bits(hasher, j);
                    hash_f64_bits(hasher, feed_rate);
                }
            }
        }
    })
}

/// The provenance stamp of a run. F101: the per-toolpath tool hash and the
/// stock hash had no reader, and the tool hash held no cutter shape (a Ø6
/// flat and a Ø6 ball of one length hashed equal), so both are gone.
fn build_simulation_provenance(
    request: &SimulationRequest,
    column_grid_cell_mm: f64,
) -> SimulationProvenance {
    use crate::compute::sim_prefix::digest::hash_f64_bits;
    let mut toolpath_hashes = BTreeMap::new();
    let mut operation_config_hashes = BTreeMap::new();
    for group in &request.groups {
        for entry in &group.toolpaths {
            toolpath_hashes.insert(entry.id, hash_toolpath(&entry.annotated.toolpath));
            operation_config_hashes.insert(entry.id, entry.operation_config_hash);
        }
    }
    let machine_hash = hash_with(|hasher| {
        request.spindle_rpm.hash(hasher);
        hash_f64_bits(hasher, request.rapid_feed_mm_min);
    });
    SimulationProvenance {
        trace_schema_version: SIMULATION_CUT_TRACE_SCHEMA_VERSION,
        // Every simulation captures the arc engagement (operator ruling
        // 2026-10-02, "always capture").
        captured_arc_engagement: true,
        toolpath_hashes,
        operation_config_hashes,
        machine_hash,
        // The groove reading (`tool_load::rubbing`) reads the cell.
        column_grid_cell_mm: Some(column_grid_cell_mm),
    }
}

impl From<Cancelled> for SimulationError {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

// ── S5 prefix-memo helpers (see `compute/sim_prefix.rs`) ────────────────

/// The `(group, entry)` position a snapshot is taken at: the last toolpath
/// entry of the last non-empty group. `None` when the request simulates
/// nothing, in which case there is no prefix worth keeping.
fn snapshot_point(request: &SimulationRequest) -> Option<(usize, usize)> {
    request
        .groups
        .iter()
        .enumerate()
        .rev()
        .find(|(_, group)| !group.toolpaths.is_empty())
        .map(|(ordinal, group)| (ordinal, group.toolpaths.len() - 1))
}

/// The subset of `prior_stocks` that belongs in a snapshot: exactly the
/// entries whose toolpaths were replayed, keyed by their own ids.
///
/// Phantom entries are deliberately excluded. Their key is the id of an op
/// that had **not been generated** when the snapshot was taken, and by the
/// next round that op typically *is* generated and gets a real entry at its
/// own position — so carrying the old phantom forward would either be
/// harmlessly overwritten or, if the op stayed ungenerated and the request's
/// phantom moved elsewhere, leave a `prior_stocks` key a full replay would
/// never have produced. Re-derivation from the live request
/// ([`rederive_phantom_prior_stocks`]) is what makes the two agree.
pub(crate) fn replayed_prior_stocks(
    prior_stocks: &std::collections::HashMap<ToolpathId, Arc<TriDexelStock>>,
    request: &SimulationRequest,
    resume_group: usize,
    resume_entry: usize,
) -> std::collections::HashMap<ToolpathId, Arc<TriDexelStock>> {
    let mut out = std::collections::HashMap::new();
    for (ordinal, group) in request.groups.iter().enumerate().take(resume_group + 1) {
        let replayed = if ordinal < resume_group {
            group.toolpaths.len()
        } else {
            resume_entry
        };
        for entry in group.toolpaths.iter().take(replayed) {
            if let Some(stock) = prior_stocks.get(&entry.id) {
                out.insert(entry.id, Arc::clone(stock));
            }
        }
    }
    out
}

/// Re-apply the LIVE request's phantom-prior-stock snapshots that fall inside
/// the replayed region.
///
/// Inside the region the phantom shares its `Arc` with the entry at that
/// position (the live path's `Arc::clone(&pre_carve_stock)`), so it is
/// recovered from the restored map. Positions at or beyond the resume point
/// are inserted by the normal loop and are not touched here.
///
/// The un-recoverable case — `phantom_k == toolpaths.len()` on a group
/// strictly before the resume group, where the snapshot is that group's fully
/// carved stock — is refused at lookup time by `SimPrefixCache::take_match`,
/// so it cannot reach here.
fn rederive_phantom_prior_stocks(
    request: &SimulationRequest,
    resume_group: usize,
    resume_entry: usize,
    prior_stocks: &mut std::collections::HashMap<ToolpathId, Arc<TriDexelStock>>,
) {
    for (ordinal, group) in request.groups.iter().enumerate().take(resume_group + 1) {
        let replayed = if ordinal < resume_group {
            group.toolpaths.len()
        } else {
            resume_entry
        };
        let Some((phantom_k, phantom_id)) = group.phantom_prior_stock else {
            continue;
        };
        if phantom_k >= replayed {
            continue;
        }
        if let Some(stock) = group
            .toolpaths
            .get(phantom_k)
            .and_then(|entry| prior_stocks.get(&entry.id))
            .map(Arc::clone)
        {
            prior_stocks.insert(phantom_id, stock);
        }
    }
}

/// Map a point from one setup group's own emission frame into the sim's
/// ZERO-ROOTED stock-relative global frame.
///
/// FRAME CONTRACT (G-SIM-IDENTITY-FRAME, 2026-08-19). The global /
/// playback stock is built from `(0,0,0)..(stock_dx, stock_dy, stock_dz)`,
/// so everything stamped into it must be stock-relative:
///
/// - Non-identity groups already are — `SetupTransformInfo::local_to_stock_rel`
///   deliberately does not re-add the stock origin (see its
///   `stock_origin_x` doc).
/// - Identity groups have no transform at all and emit in WORLD
///   coordinates (F-024: their per-setup dexel grid is the world
///   `stock_bbox`), so they must be translated by `-stock_min`.
///
/// Before this existed, identity groups were stamped in verbatim and every
/// cut from them landed in the playback stock displaced by exactly
/// `StockConfig::origin` — silently, because per-toolpath metrics, gates
/// and collision checks all read the correctly-framed per-group stock.
/// This is the same frame-map the deviation pass applies to its query
/// points; see [`collect_column_deviations`].
#[inline]
pub(crate) fn group_point_to_global(
    p: P3,
    transform: &Option<SetupTransformInfo>,
    stock_min: P3,
) -> P3 {
    match transform {
        Some(info) => info.local_to_stock_rel(Pt::new(p)).into_inner(),
        None => P3::new(p.x - stock_min.x, p.y - stock_min.y, p.z - stock_min.z),
    }
}

/// The inverse of [`group_point_to_global`]: map a point from the
/// ZERO-ROOTED stock-relative global frame into one setup group's frame.
///
/// The non-identity arm is [`SetupTransformInfo::stock_rel_to_local`]: the
/// face-up map and then the Z rotation of the zero-rooted point. It does not
/// read `SetupTransformInfo::stock_origin_*`, because
/// [`SetupTransformInfo::local_to_stock_rel`] does not add the origin
/// again either. The S0 stock carry reads it (`compute/stock_carry.rs`).
#[inline]
pub(crate) fn global_point_to_group(
    g: P3,
    transform: &Option<SetupTransformInfo>,
    stock_min: P3,
) -> P3 {
    match transform {
        Some(info) => info.stock_rel_to_local(Pt::new(g)).into_inner(),
        None => P3::new(g.x + stock_min.x, g.y + stock_min.y, g.z + stock_min.z),
    }
}

/// Frame-map a whole toolpath into the sim's stock-relative global frame.
/// See [`group_point_to_global`] for the contract.
///
/// Arc `i`/`j` offsets are relative to the arc's start point, so they are
/// invariant under the pure translation the identity arm applies and are
/// carried through unchanged; the non-identity arm delegates to
/// [`SetupTransformInfo::transform_toolpath`], which rotates them (and
/// flips arc direction on a reflecting transform).
pub fn group_toolpath_to_global(
    toolpath: &Toolpath,
    transform: &Option<SetupTransformInfo>,
    stock_min: P3,
) -> Toolpath {
    match transform {
        Some(info) => info.transform_toolpath(toolpath),
        None => Toolpath {
            moves: toolpath
                .moves
                .iter()
                .map(|m| crate::toolpath::Move {
                    target: P3::new(
                        m.target.x - stock_min.x,
                        m.target.y - stock_min.y,
                        m.target.z - stock_min.z,
                    ),
                    move_type: m.move_type,
                    intent: m.intent,
                    feed_cap: m.feed_cap,
                })
                .collect(),
        },
    }
}

/// Frame-map an analytic drill op into the sim's stock-relative global
/// frame. See [`group_point_to_global`] for the contract.
pub fn group_drill_op_to_global(
    drill_op: &crate::ops::drill_op::DrillOp,
    transform: &Option<SetupTransformInfo>,
    stock_min: P3,
) -> crate::ops::drill_op::DrillOp {
    let mut out = drill_op.clone();
    for hole in &mut out.holes {
        let g_top = group_point_to_global(
            P3::new(hole.xy[0], hole.xy[1], hole.top_z),
            transform,
            stock_min,
        );
        let g_bot = group_point_to_global(
            P3::new(hole.xy[0], hole.xy[1], hole.bottom_z),
            transform,
            stock_min,
        );
        let g_r = group_point_to_global(
            P3::new(hole.xy[0], hole.xy[1], hole.retract_z),
            transform,
            stock_min,
        );
        hole.xy = [g_top.x, g_top.y];
        hole.top_z = g_top.z;
        hole.bottom_z = g_bot.z;
        hole.retract_z = g_r.z;
    }
    out
}

/// Transform a stock mesh from setup-local into the ZERO-ROOTED
/// stock-relative global frame every display surface shares. See
/// [`group_point_to_global`] for the contract.
///
/// `transform` is the group's `local_to_global`: `Some(info)` for a
/// non-identity setup, `None` for an identity one — whose toolpaths are
/// emitted in world coordinates and so need only the `-stock_min` shift.
///
/// Public because the live-scrub playback path (viz) must reach the same
/// frame by the same route as the checkpoint meshes. Carrying a private copy
/// of this mapping is how G-SIM-IDENTITY-FRAME got a second home.
pub fn transform_stock_mesh_to_global(
    mesh: &StockMesh,
    transform: &Option<SetupTransformInfo>,
    stock_min: P3,
) -> StockMesh {
    let mut out = StockMesh::empty();
    let joined = match transform {
        Some(info) => out.append_transformed(mesh, |x, y, z| {
            let p = info
                .local_to_stock_rel(Pt::new(P3::new(f64::from(x), f64::from(y), f64::from(z))))
                .into_inner();
            (p.x as f32, p.y as f32, p.z as f32)
        }),
        None => {
            let (sx, sy, sz) = (stock_min.x as f32, stock_min.y as f32, stock_min.z as f32);
            out.append_transformed(mesh, |x, y, z| (x - sx, y - sy, z - sz))
        }
    };
    match joined {
        Ok(()) => out,
        Err(crate::stock::stock_mesh::VertexIdOverflow) => {
            crate::stock::stock_mesh::overflow_mesh("group_global")
        }
    }
}

/// Move one entry's live-walk rapid findings onto the project-wide vectors.
///
/// `total_moves` is the entry's base in the project-wide move numbering, so the
/// published index stays global — the same arithmetic the drill pre-pass above
/// uses, kept in one place because two call sites now need it.
fn collect_rapid_hits(
    hits: Vec<RapidCollision>,
    total_moves: usize,
    collisions: &mut Vec<RapidCollision>,
    move_indices: &mut Vec<usize>,
) {
    for rc in &hits {
        move_indices.push(total_moves + rc.move_index);
    }
    collisions.extend(hits);
}

/// Run a full stock simulation over one or more setup groups.
///
/// This is the headless (no GUI) version of the simulation pipeline:
///
/// 1. Creates per-setup local stocks (always simulated FromTop)
/// 2. Simulates each toolpath and collects its cut metrics
/// 3. Transforms local meshes to global frame and composites them
/// 4. Keeps one checkpoint per toolpath (the local stock; the scrub stock
///    comes from it, `SimCheckpointMesh::scrub_stock`)
/// 5. Checks for rapid-through-stock collisions
/// 6. Assembles the cut trace from the samples
/// 7. Computes per-vertex deviation against a reference model (if provided)
///
/// When `local_stock_bbox` is `None` for a group (old callers that
/// don't set per-setup fields), falls back to `request.stock_bbox`.
///
/// The `cancel` flag is polled during simulation; if set, returns
/// `SimulationError::Cancelled`.
pub fn run_simulation(
    request: &SimulationRequest,
    admission: Admission,
    cancel: &AtomicBool,
) -> Result<SimulationResult, SimulationError> {
    run_simulation_with_phase(request, admission, cancel, |_| {})
}

/// Run a full stock simulation with a phase callback for progress reporting.
///
/// Identical to [`run_simulation`] but calls `set_phase` with a human-readable
/// label at each major step (e.g. "Initialize stock", "Simulate Pocket1",
/// "Scan rapid collisions", "Build simulation mesh", "Compute deviations").
pub fn run_simulation_with_phase<F>(
    request: &SimulationRequest,
    admission: Admission,
    cancel: &AtomicBool,
    set_phase: F,
) -> Result<SimulationResult, SimulationError>
where
    F: FnMut(&str),
{
    run_simulation_memoized(request, admission, cancel, set_phase, None)
}

/// Run a full stock simulation, optionally resuming from — and refreshing — a
/// cached prefix (`PERF_REVIEW.md` S5).
///
/// With `memo` as `None` this is exactly [`run_simulation_with_phase`].
///
/// With a [`SimMemo`], the run first asks the cache whether it holds a state
/// snapshot whose group/entry sequence is a prefix of this request's. On a hit
/// the leading toolpaths are **not** re-simulated: their accumulated state is
/// restored verbatim and the run continues from the first new entry. On
/// `memo.store`, a fresh snapshot is captured after this request's last entry
/// so the next round can resume from it.
///
/// A resumed run is bit-identical to a full replay by construction — the
/// restored values *are* the previous run's values and the code that runs
/// afterwards is unchanged. See `sim_prefix.rs` for the key closure, the
/// phantom-prior-stock rule and the memory bound.
/// The cold-start accumulator set: what a run with no memo hit begins from.
///
/// CMP-18 seam 1. This was a `PrefixState` literal inside the 609-line
/// `run_simulation_memoized`, on the `None` arm of the resume match.
fn cold_prefix_state() -> PrefixState {
    PrefixState {
        total_moves: 0,
        boundary_index: 0,
        boundaries: Vec::new(),
        checkpoints: Vec::new(),
        cut_samples: Vec::new(),
        drill_samples_all: Vec::new(),
        drill_summaries_all: Vec::new(),
        composite_mesh: StockMesh::empty(),
        rapid_collisions: Vec::new(),
        rapid_collision_move_indices: Vec::new(),
        non_centre_cutting_descents: Vec::new(),
        flute_overreach: Vec::new(),
        body_contacts: Vec::new(),
        undecided_rapids: Vec::new(),
        prior_stocks: std::collections::HashMap::new(),
        group_stock: None,
        group_drill_ops: Vec::new(),
        carry: None,
        group_starts: Vec::new(),
        composite_from_z: false,
        stock_change_volumes: Vec::new(),
        marks: Vec::new(),
    }
}

/// CMP-18 seam: build the `SimulationCutTrace` from the run's sample
/// streams, stamp its provenance and apply the F-034 kinematics override.
///
/// Pure in the loop's terms: it reads the request and the three streams the
/// loop accumulated, and touches no accumulator.
fn assemble_cut_trace(
    request: &SimulationRequest,
    sample_step_mm: f64,
    column_grid_cell_mm: f64,
    cut_samples: Vec<crate::stock::simulation_cut::SimulationCutSample>,
    drill_samples: Vec<crate::ops::drill_metrics::DrillSample>,
    drill_summaries: Vec<crate::ops::drill_metrics::DrillToolpathSummary>,
    stock_change_volumes: &[crate::compute::stock_change_apply::StockChangeVolume],
) -> SimulationCutTrace {
    let semantic_traces: Vec<_> = request
        .groups
        .iter()
        .flat_map(|group| {
            group.toolpaths.iter().filter_map(|entry| {
                entry
                    .semantic_trace
                    .as_deref()
                    .map(|trace| (entry.id, trace))
            })
        })
        .collect();
    // P4: collect drill-kind toolpath ids so the trace builder
    // suppresses air-cut / low-engagement issue spam for them.
    let metrics_not_applicable_ids: std::collections::BTreeSet<ToolpathId> = request
        .groups
        .iter()
        .flat_map(|g| g.toolpaths.iter())
        .filter(|e| e.metrics_not_applicable)
        .map(|e| e.id)
        .collect();
    let mut trace = SimulationCutTrace::from_samples_with_context(
        sample_step_mm,
        cut_samples,
        semantic_traces,
        &metrics_not_applicable_ids,
    );
    trace.provenance = Some(build_simulation_provenance(request, column_grid_cell_mm));
    trace.drill_samples = drill_samples;
    trace.drill_summaries = drill_summaries;
    trace.added_material_slots = added_material_slots(request, stock_change_volumes);
    // 7.4c: the feed cap of every capped move, once per move.
    trace.capped_moves = request
        .groups
        .iter()
        .flat_map(|g| g.toolpaths.iter())
        .flat_map(|entry| {
            crate::stock::simulation_cut::CappedMove::of_toolpath(
                entry.id,
                &entry.annotated.toolpath,
            )
        })
        .collect();
    // F-034: kinematics-aware cycle time override. When the
    // caller supplied a `KinematicsContext`, recompute each
    // toolpath's `total_runtime_s` from its IR using the
    // trapezoidal integrator and resum the project-wide total.
    // Other fields on the summary (cutting_runtime_s, air_cut_s,
    // engagement averages …) are left untouched — they're
    // measured from dexel samples and aren't directly affected
    // by accel modelling. F-035 will revisit them once predicted
    // effective feed enters the gates.
    if let Some(ctx) = request.kinematics {
        apply_kinematics_cycle_time(&mut trace, request, ctx);
    }
    trace
}

/// S6: the material and the `cut_as` of each slot that an applied `Add`
/// change wrote, from the volume records (each `Add` record names its slot)
/// and the request's change records.
///
/// The S1 slot table gives one slot per material, so two `Add` changes with
/// one material share a slot. When their `cut_as` differ, `OwnMaterial`
/// decides: it is the answer that judges the material by its own data, so a
/// shared slot never hides a "not judged" count.
fn added_material_slots(
    request: &SimulationRequest,
    volumes: &[crate::compute::stock_change_apply::StockChangeVolume],
) -> Vec<crate::stock::cut_as::AddedMaterialSlot> {
    use crate::stock::cut_as::{AddedMaterialSlot, CutAs};
    let mut out: Vec<AddedMaterialSlot> = Vec::new();
    for volume in volumes {
        let Some(slot) = volume.material_slot else {
            continue;
        };
        let Some(change) = request
            .groups
            .iter()
            .flat_map(|g| g.stock_changes.iter())
            .find(|c| c.setup_id == volume.setup_id && c.change.id == volume.change_id)
            .map(|c| &c.change)
        else {
            continue;
        };
        match out.iter_mut().find(|s| s.slot == slot) {
            Some(existing) => {
                if change.cut_as == CutAs::OwnMaterial {
                    existing.cut_as = CutAs::OwnMaterial;
                }
            }
            None => out.push(AddedMaterialSlot {
                slot,
                material: change.material.clone(),
                cut_as: change.cut_as,
            }),
        }
    }
    out
}

/// CMP-18 seam: the end-of-group work.
///
/// The group's mesh extracted, drill cylinders appended, framed to the
/// zero-rooted stock-relative frame and composited. Runs once per group,
/// after its last entry has carved. The run stores no column deviations:
/// a reader collects them from the tail checkpoint of the group
/// ([`collect_checkpoint_column_deviations`]).
///
/// S0: the stock carries across Z-axis groups, so a Z-axis group's final
/// mesh holds the cuts of every Z-axis group before it. A Z-axis group
/// therefore REPLACES the composite; appending it would stack one closed
/// solid per setup, and the uncut face of a later setup would hide the cuts
/// of an earlier one (`sim_render_review_2026-10-09` F2). A lateral group
/// starts fresh, so its block would cover the carried cuts: it is appended
/// only while no Z-axis group has written the composite. The replace keeps
/// an S5 resume correct, because the restored composite never survives a
/// later Z-axis group.
fn finish_group(
    run: &mut PrefixState,
    group_stock: &TriDexelStock,
    group_drill_ops: &[Arc<crate::ops::drill_op::DrillOp>],
    request: &SimulationRequest,
    group: &SimGroupEntry,
    lateral: bool,
    display_stride: u32,
) {
    if lateral && run.composite_from_z {
        return;
    }

    // After all toolpaths in this group, extract mesh and composite.
    // Degrade 4b: a display stride above 1 samples the Z-grid coarser; the
    // stock itself is untouched.
    let mut group_mesh = dexel_stock_to_mesh_strided(group_stock, display_stride);
    if !group_drill_ops.is_empty() {
        let refs: Vec<&crate::ops::drill_op::DrillOp> =
            group_drill_ops.iter().map(|d| d.as_ref()).collect();
        crate::stock::dexel_mesh::append_drill_cylinders(
            &mut group_mesh,
            group_stock,
            display_stride,
            &refs,
        );
    }
    // Same frame contract as the checkpoint meshes: every group lands
    // in the zero-rooted stock-relative frame, identity groups via the
    // `-stock_bbox.min` shift. Before this, a MIXED project composited
    // its identity groups (world) and non-identity groups
    // (stock-relative) into one mesh, displacing the two setups'
    // surfaces from each other by the stock origin.
    let group_global =
        transform_stock_mesh_to_global(&group_mesh, &group.local_to_global, request.stock_bbox.min);
    if lateral {
        // Sim perf item A: the composite holds every group in one index
        // space; a join past `u32` empties it with one warning.
        if run.composite_mesh.append(&group_global).is_err() {
            run.composite_mesh = crate::stock::stock_mesh::overflow_mesh("composite");
        }
    } else {
        run.composite_mesh = group_global;
        run.composite_from_z = true;
    }
}

/// RETENTION edit 0: the bytes that one simulation run holds at one point.
///
/// Each size is the `capacity` of a `Vec` times `size_of` of its element
/// type, or the existing byte owner of a grid
/// ([`crate::budget::estimate::held_stock_bytes`],
/// [`crate::stock::dexel::DexelGrid::overflow_bytes`]). The census is only
/// for the debug line of [`log_sim_memory`]; no output reads it.
#[derive(Default)]
struct SimMemoryCensus {
    /// Distinct held grids (`Arc::as_ptr`), each counted once.
    held_grids: usize,
    /// `held_stock_bytes` summed over the distinct held grids.
    held_grid_bytes: u64,
    /// The overflow pools of the distinct held grids. `held_grid_bytes`
    /// holds them too.
    held_overflow_bytes: usize,
    /// `held_stock_bytes` of the live group stock (or the stock that a
    /// snapshot keeps for its group).
    group_stock_bytes: u64,
    /// The display mesh: vertex, index, colour and slot buffers.
    mesh_bytes: usize,
    deviations_len: usize,
    deviations_bytes: usize,
    cut_samples_len: usize,
    cut_samples_capacity: usize,
    cut_samples_bytes: usize,
    /// The `span_path` heap of every cut sample.
    span_path_bytes: usize,
    drill_samples_len: usize,
    drill_samples_bytes: usize,
    drill_summaries_len: usize,
    drill_summaries_bytes: usize,
    marks_len: usize,
}

/// The bytes of the buffer of `v`: the capacity times the element size.
fn vec_bytes<T>(v: &Vec<T>) -> usize {
    v.capacity().saturating_mul(size_of::<T>())
}

impl SimMemoryCensus {
    /// Add the distinct grids of `stocks` to the census. `seen` holds the
    /// pointers already counted, so a grid that two owners share counts once.
    fn add_held<'a>(
        &mut self,
        seen: &mut std::collections::HashSet<*const TriDexelStock>,
        stocks: impl Iterator<Item = &'a Arc<TriDexelStock>>,
    ) {
        for stock in stocks {
            if !seen.insert(Arc::as_ptr(stock)) {
                continue;
            }
            self.held_grids += 1;
            self.held_grid_bytes = self
                .held_grid_bytes
                .saturating_add(crate::budget::estimate::held_stock_bytes(stock));
            self.held_overflow_bytes = [
                Some(&stock.z_grid),
                stock.x_grid.as_ref(),
                stock.y_grid.as_ref(),
            ]
            .into_iter()
            .flatten()
            .map(crate::stock::dexel::DexelGrid::overflow_bytes)
            .fold(self.held_overflow_bytes, usize::saturating_add);
        }
    }

    fn add_mesh(&mut self, mesh: &StockMesh) {
        self.mesh_bytes = self
            .mesh_bytes
            .saturating_add(vec_bytes(&mesh.vertices))
            .saturating_add(vec_bytes(&mesh.indices))
            .saturating_add(vec_bytes(&mesh.colors))
            .saturating_add(vec_bytes(&mesh.material_slots));
    }

    fn add_samples(&mut self, samples: &Vec<crate::stock::simulation_cut::SimulationCutSample>) {
        self.cut_samples_len += samples.len();
        self.cut_samples_capacity += samples.capacity();
        self.cut_samples_bytes = self.cut_samples_bytes.saturating_add(vec_bytes(samples));
        self.span_path_bytes = samples
            .iter()
            .map(|s| vec_bytes(&s.span_path))
            .fold(self.span_path_bytes, usize::saturating_add);
    }

    fn add_drill(
        &mut self,
        samples: &Vec<crate::ops::drill_metrics::DrillSample>,
        summaries: &Vec<crate::ops::drill_metrics::DrillToolpathSummary>,
    ) {
        self.drill_samples_len += samples.len();
        self.drill_samples_bytes = self.drill_samples_bytes.saturating_add(vec_bytes(samples));
        self.drill_summaries_len += summaries.len();
        self.drill_summaries_bytes = self
            .drill_summaries_bytes
            .saturating_add(vec_bytes(summaries));
    }

    /// The census of one loop state. `seen` is shared between the run and
    /// its pending snapshot, so a grid that both hold counts once.
    fn of_state(
        run: &PrefixState,
        group_stock: Option<&TriDexelStock>,
        carried_stock: Option<&Arc<TriDexelStock>>,
        seen: &mut std::collections::HashSet<*const TriDexelStock>,
    ) -> Self {
        let mut census = Self::default();
        census.add_held(
            seen,
            run.checkpoints
                .iter()
                .filter_map(|checkpoint| checkpoint.stock.held())
                .chain(run.prior_stocks.values())
                .chain(run.carry.as_ref().map(|carry| &carry.stock))
                .chain(carried_stock),
        );
        census.group_stock_bytes = run
            .group_stock
            .as_ref()
            .or(group_stock)
            .map_or(0, crate::budget::estimate::held_stock_bytes);
        census.add_mesh(&run.composite_mesh);
        census.add_samples(&run.cut_samples);
        census.add_drill(&run.drill_samples_all, &run.drill_summaries_all);
        census.marks_len = run.marks.len();
        census
    }

    /// The census of a finished result.
    fn of_result(result: &SimulationResult) -> Self {
        let mut census = Self::default();
        let mut seen = std::collections::HashSet::new();
        census.add_held(
            &mut seen,
            result
                .checkpoints
                .iter()
                .filter_map(|checkpoint| checkpoint.stock.held())
                .chain(result.prior_stocks.values()),
        );
        if let Some(display) = &result.display {
            census.add_mesh(&display.mesh);
            if let Some(d) = &display.deviations {
                census.deviations_len = d.len();
                census.deviations_bytes = vec_bytes(d);
            }
        }
        if let Some(trace) = &result.cut_trace {
            census.add_samples(&trace.samples);
            census.add_drill(&trace.drill_samples, &trace.drill_summaries);
        }
        census
    }
}

/// RETENTION edit 0: one debug line of the memory that the run holds.
///
/// `stage` is `"before first group"`, `"after group"` or `"after run"`.
/// The `snapshot_*` fields are the pending S5 snapshot (a deep copy of the
/// trace and of the group stock), zero when the run holds none. The caller
/// guards the call with `tracing::enabled!`, so a run with debug logging
/// off does no census work.
fn log_sim_memory(
    stage: &str,
    group: Option<usize>,
    entries_done: usize,
    census: &SimMemoryCensus,
    snapshot: &SimMemoryCensus,
) {
    use crate::budget::UsageProbe;
    let rss_bytes = crate::budget::ProcessRss.used_bytes();
    tracing::debug!(
        stage,
        group,
        entries_done,
        held_grids = census.held_grids + snapshot.held_grids,
        held_grid_bytes = census.held_grid_bytes + snapshot.held_grid_bytes,
        held_overflow_bytes = census.held_overflow_bytes + snapshot.held_overflow_bytes,
        group_stock_bytes = census.group_stock_bytes,
        mesh_bytes = census.mesh_bytes,
        deviations_len = census.deviations_len,
        deviations_bytes = census.deviations_bytes,
        cut_samples_len = census.cut_samples_len,
        cut_samples_capacity = census.cut_samples_capacity,
        cut_samples_bytes = census.cut_samples_bytes,
        span_path_bytes = census.span_path_bytes,
        drill_samples_len = census.drill_samples_len,
        drill_samples_bytes = census.drill_samples_bytes,
        drill_summaries_len = census.drill_summaries_len,
        drill_summaries_bytes = census.drill_summaries_bytes,
        marks_len = census.marks_len,
        snapshot_group_stock_bytes = snapshot.group_stock_bytes,
        snapshot_mesh_bytes = snapshot.mesh_bytes,
        snapshot_cut_samples_bytes = snapshot.cut_samples_bytes,
        snapshot_span_path_bytes = snapshot.span_path_bytes,
        snapshot_drill_samples_bytes = snapshot.drill_samples_bytes,
        rss_bytes,
        "sim memory"
    );
}

/// RETENTION edit 0: the census of the loop state (and of the pending S5
/// snapshot), then the debug line. Only call it under
/// `tracing::enabled!(tracing::Level::DEBUG)`.
fn log_loop_memory(
    stage: &str,
    group: Option<usize>,
    run: &PrefixState,
    group_stock: Option<&TriDexelStock>,
    carried_stock: Option<&Arc<TriDexelStock>>,
    pending_snapshot: Option<&PrefixState>,
) {
    let mut seen = std::collections::HashSet::new();
    let census = SimMemoryCensus::of_state(run, group_stock, carried_stock, &mut seen);
    let snapshot = pending_snapshot.map_or_else(SimMemoryCensus::default, |snap| {
        SimMemoryCensus::of_state(snap, None, None, &mut seen)
    });
    log_sim_memory(stage, group, run.boundaries.len(), &census, &snapshot);
}

/// CMP-18 seam: publish one playback checkpoint.
///
/// The inputs of the display mesh, which are also the inputs of the scrub
/// stock (`SimCheckpointMesh::scrub_stock`). A lateral group publishes the
/// transform that frames its local stock; every other group publishes
/// `None`, the global frame (`SimCheckpointMesh::stock_local_to_global`).
///
/// M2: the checkpoint no longer holds a marching-cubes mesh.
/// `SimCheckpointMesh::build_mesh` builds it from the inputs stored here.
///
/// Returns the `Arc` of the local stock snapshot. The caller gives it to the
/// next toolpath of the same group as that toolpath's prior stock (M3), so
/// the one state is held once.
///
/// Kept grids (stage 2): `kept` is the slot of this checkpoint in
/// [`SimulationRequest::kept_grids`]. When the slot is not kept, the record
/// gets [`CheckpointStock::Dropped`], the run makes no clone, and the
/// return is `None`.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn push_checkpoint(
    run: &mut PrefixState,
    group_stock: &TriDexelStock,
    group_drill_ops: &[Arc<crate::ops::drill_op::DrillOp>],
    group: &SimGroupEntry,
    request: &SimulationRequest,
    checkpoint_frame: Option<SetupTransformInfo>,
    group_ordinal: usize,
    display_stride: u32,
    kept: bool,
) -> Option<Arc<TriDexelStock>> {
    let held = kept.then(|| Arc::new(group_stock.clone()));
    run.checkpoints.push(Arc::new(SimCheckpointMesh {
        boundary_index: run.boundary_index,
        group_ordinal,
        stock: held.as_ref().map_or(CheckpointStock::Dropped, |stock| {
            CheckpointStock::Held(Arc::clone(stock))
        }),
        mesh_drill_ops: group_drill_ops.to_vec(),
        mesh_frame: group.local_to_global.clone(),
        mesh_stock_min: request.stock_bbox.min,
        stock_local_to_global: checkpoint_frame,
        display_stride,
    }));
    run.boundary_index += 1;
    held
}

/// The per-generation constants one entry's carve needs, so
/// [`carve_entry`] takes six arguments rather than eleven.
struct CarveEnv<'a> {
    request: &'a SimulationRequest,
    /// The cutter's radial profile. ONE table per entry (S4a).
    lut: &'a RadialProfileLUT,
    radius: f64,
    /// Per-setup stocks are always simulated from the top: setup-local Z
    /// always points at the spindle. The viewer's global playback takes the
    /// group's real direction instead (G-DRILLFLIP).
    direction: StockCutDirection,
    sample_step_mm: f64,
    cancel: &'a AtomicBool,
}

/// CMP-18 seam: remove one entry's material from the group stock.
///
/// Two kernels, chosen by the entry:
///
/// - a drill entry removes its cone/cylinder envelope analytically and
///   emits the drill-native per-peck samples and per-toolpath summary;
/// - a milling entry takes the ONE milling carve, the metric route, and
///   records its cut samples. Metrics OBSERVE the carve and never choose it.
///
/// G-RESTRES (operator ruling 2026-09-24, "mcp and gui should cut the
/// same"). A metric-disabled entry used to take the playback replay
/// (`simulate_toolpath_with_lut_cancel_rapid_checked`), a different
/// stamping route that also stamps `Retract` feeds. The two left different
/// stock: 15 Z rays by up to 2.2 mm on a plunge ring. Since the operator
/// ruling of 2026-10-02 ("always capture") every surface records the
/// samples, so no switch is left that can choose a carve.
///
/// Every kernel appends its rapid hits to the run. The caller advances
/// `total_moves` afterwards, so `run.total_moves` still reads as this
/// entry's start move throughout.
fn carve_entry(
    run: &mut PrefixState,
    group_stock: &mut TriDexelStock,
    group_drill_ops: &mut Vec<Arc<crate::ops::drill_op::DrillOp>>,
    entry: &SimToolpathEntry,
    entry_toolpath: &Toolpath,
    env: &CarveEnv<'_>,
) -> Result<(), SimulationError> {
    if let Some(drill_op_arc) = entry.drill_op.as_ref() {
        // §6.E analytical drill removal: bypass per-segment
        // stamping. Cone/cylinder envelope is applied directly
        // to the dexel grid; the linearized toolpath remains
        // available for rapid-collision checks, G-code, and
        // wire-render.
        // `env.direction` is FromTop for every per-setup stock (G-DRILLFLIP).
        // See `CarveEnv::direction`.
        // K5 ReachFlute: the analytic removal never enters the walk, so the
        // holes are read here, against the stock before the drill carves.
        run.flute_overreach.extend(
            crate::stock::contact::drill_flute_overreach(
                group_stock,
                drill_op_arc,
                entry.tool.as_ref(),
                entry_toolpath,
            )
            .into_iter()
            .map(|overreach| ToolpathFluteOverreach {
                toolpath_id: entry.id,
                overreach,
            }),
        );
        carve_drill_entry(group_stock, drill_op_arc, env.direction);
        group_drill_ops.push(Arc::clone(drill_op_arc));
        // PR2: emit per-peck drill samples + per-toolpath summary
        // (the analytical kernel doesn't produce
        // `SimulationCutSample`s, so the drill-native stream lands
        // here instead).
        let pecks = crate::ops::drill_metrics::emit_drill_samples(entry.id, drill_op_arc);
        let summary =
            crate::ops::drill_metrics::build_drill_toolpath_summary(entry.id, drill_op_arc, &pecks);
        run.drill_samples_all.extend(pecks);
        run.drill_summaries_all.push(summary);
    } else {
        let entry_rpm = entry.spindle_rpm.unwrap_or(env.request.spindle_rpm);
        // F2.2 (defect class C3): honor `spans_valid`. When a
        // transform invalidated the spans (legacy invalidators;
        // TSP now drops exactly the spans it split instead),
        // stamping per-sample ancestry from the fragmented
        // vector gives samples WRONG ancestry — a tagged
        // Entry/LinkBridge sample can become effectively
        // untagged and drive a gate trip with phantom dexel
        // engagement (the WANAKA 622 µm DeflectionSetupLocked
        // mechanism). Degrade honestly: no span_path, transit
        // classification from per-move intents only.
        //
        // In the valid case the intent bitmap is UNIONED in:
        // a transit span dropped by TSP (split LinkBridge)
        // leaves its moves without ancestry, but their intents
        // still classify them as transit.
        let intent_transits = entry.annotated.transit_moves_bitmap_from_intents();
        let (span_paths_by_move, transit_moves) = if entry.annotated.spans_valid {
            let mut transit = entry.annotated.transit_moves_bitmap();
            for (slot, from_intent) in transit.iter_mut().zip(intent_transits) {
                *slot = *slot || from_intent;
            }
            (entry.annotated.span_paths_by_move(), transit)
        } else {
            (
                vec![Vec::new(); entry_toolpath.moves.len()],
                intent_transits,
            )
        };
        // P22-0c-4: the body plus the head bands of this entry.
        let mounted = entry.tool.mounted(&entry.head);
        let mut walk_checks =
            crate::stock::contact::WalkChecks::mounted(entry.tool.as_ref(), &mounted);
        // Every simulation records the cut samples and the arc engagement
        // (operator ruling 2026-10-02, "always capture").
        let samples = group_stock
            .simulate_toolpath_with_lut_metrics_rapid_checked(
                entry_toolpath,
                env.lut,
                entry.tool.as_ref(),
                env.radius,
                env.direction,
                entry.id,
                entry_rpm,
                entry.flute_count,
                env.request.rapid_feed_mm_min,
                env.sample_step_mm,
                entry.semantic_trace.as_deref(),
                &span_paths_by_move,
                &transit_moves,
                true,
                &|| env.cancel.load(Ordering::SeqCst),
                Some(&mut walk_checks),
            )
            .map_err(|_cancelled| SimulationError::Cancelled)?;
        append_samples(&mut run.cut_samples, samples);
        let found = walk_checks.into_findings();
        run.flute_overreach
            .extend(
                found
                    .flute
                    .into_iter()
                    .map(|overreach| ToolpathFluteOverreach {
                        toolpath_id: entry.id,
                        overreach,
                    }),
            );
        collect_rapid_hits(
            found.rapids,
            run.total_moves,
            &mut run.rapid_collisions,
            &mut run.rapid_collision_move_indices,
        );
        run.non_centre_cutting_descents
            .extend(found.core.into_iter().map(|descent| ToolpathCoreDescent {
                toolpath_id: entry.id,
                descent,
            }));
        run.body_contacts
            .extend(found.body.into_iter().map(|contact| ToolpathBodyContact {
                toolpath_id: entry.id,
                contact,
            }));
        run.undecided_rapids
            .extend(
                found
                    .undecided_rapids
                    .into_iter()
                    .map(|rapid| ToolpathUndecidedRapid {
                        toolpath_id: entry.id,
                        rapid,
                    }),
            );
    }
    Ok(())
}

/// The analytic removal of a drill entry (§6.E): the one stock change of
/// the drill arm of [`carve_entry`]. The P2 plan carve (`plan_carve.rs`)
/// calls it too, so the two cannot differ.
pub(crate) fn carve_drill_entry(
    group_stock: &mut TriDexelStock,
    drill: &crate::ops::drill_op::DrillOp,
    direction: StockCutDirection,
) {
    group_stock.apply_drill_op(drill, direction);
}

/// Append one entry's samples to the run's, copying the SMALLER of the two.
///
/// G-SIMMEM: `Vec::append` copies `src` into `dst` even when `dst` is empty,
/// so the entry that carries most of a project's samples (the long finish)
/// briefly existed twice. Moving the larger buffer and copying the smaller
/// one keeps the same order and caps that transient at the smaller side.
fn append_samples(
    dst: &mut Vec<crate::stock::simulation_cut::SimulationCutSample>,
    mut src: Vec<crate::stock::simulation_cut::SimulationCutSample>,
) {
    if dst.len() >= src.len() {
        dst.append(&mut src);
    } else {
        src.splice(0..0, dst.drain(..));
        *dst = src;
    }
}

/// CMP-18 seam: the bookkeeping one entry needs BEFORE it carves.
///
/// The prior-stock snapshot every rest-machining generator and the dressup
/// air-cut filter read, and the analytic-removal rapid pre-pass. Both must
/// see the stock as it stands after every previous toolpath and before this
/// one.
///
/// Kept grids (stage 2): `kept` is the slot before this entry in
/// [`SimulationRequest::kept_grids`]. When the slot is not kept, no reader
/// reads the prior stock of this entry or a phantom at this position, so
/// the run inserts no `prior_stocks` entry and makes no clone.
fn record_pre_carve(
    run: &mut PrefixState,
    group_stock: &TriDexelStock,
    carried: Option<Arc<TriDexelStock>>,
    entry: &SimToolpathEntry,
    group: &SimGroupEntry,
    k: usize,
    kept: bool,
) {
    // Snapshot the stock *before* this toolpath carves so the dressup
    // air-cut filter and rest-machining-aware generators can use it.
    //
    // M3: `carried` is the previous checkpoint's local stock snapshot of the
    // same group (`push_checkpoint`). Nothing changes `group_stock` between
    // that checkpoint and this pre-carve point, so it IS this snapshot, and
    // the two share one `Arc` instead of two clones of one grid. `None` (the
    // first entry of a group, or the first entry after an S5 resume) takes a
    // fresh clone, as before.
    //
    // F.4: when this position is also this group's phantom-prior-
    // stock slot (the first pending FromRemainingStock op, recorded
    // by the request builder), the pending op's snapshot is taken at
    // this exact same sequence point — share the one stock clone via
    // `Arc::clone` rather than cloning the (potentially large) dexel
    // stock twice.
    if kept {
        let pre_carve_stock = carried.unwrap_or_else(|| Arc::new(group_stock.clone()));
        if let Some((phantom_k, phantom_id)) = group.phantom_prior_stock
            && phantom_k == k
        {
            run.prior_stocks
                .insert(phantom_id, Arc::clone(&pre_carve_stock));
        }
        run.prior_stocks.insert(entry.id, pre_carve_stock);
    }

    // Rapid collisions, split by removal kernel (S2). An entry whose
    // material is removed ANALYTICALLY never enters a replay walk, so
    // it keeps the pre-pass against the *current* stock state (after
    // all previous toolpaths, before this one carves). Stamped entries
    // are checked inside their own walk below, against live stock and
    // with the cutter's profile — the frozen snapshot cannot carry a
    // disc query without over-flagging the op's own already-cut rows.
    if entry.drill_op.is_some() {
        let rapids =
            check_rapid_collisions_against_stock(&entry.annotated.toolpath, &group_stock.z_grid);
        for rc in &rapids {
            run.rapid_collision_move_indices
                .push(run.total_moves + rc.move_index);
        }
        run.rapid_collisions.extend(rapids);
    }
}

/// S0: the stock a group starts from, and the record of where it came from.
///
/// - A lateral group starts from a full block (G-LATERALSCRUB).
/// - A Z-axis group starts from the final stock of the last Z-axis group
///   before it, mapped into its own frame ([`carry_stock_into_group`]).
/// - The first Z-axis group starts from a full block.
pub(crate) fn group_start_stock<F>(
    carry: Option<&CarrySource>,
    request: &SimulationRequest,
    group: &SimGroupEntry,
    local_bbox: &BoundingBox3,
    lateral: bool,
    set_phase: &mut F,
) -> (TriDexelStock, StockCarry)
where
    F: FnMut(&str),
{
    let start = group_start_stock_unchecked(carry, request, group, local_bbox, lateral, set_phase);
    // W3: every grid of a run has the cell of `column_grid_cell_mm`.
    debug_assert_eq!(
        start.0.z_grid.cell_size.to_bits(),
        crate::budget::grid::floor_cell(request.resolution).to_bits(),
        "a group grid has a cell other than the cell of the run"
    );
    start
}

/// [`group_start_stock`] with no check of the cell.
fn group_start_stock_unchecked<F>(
    carry: Option<&CarrySource>,
    request: &SimulationRequest,
    group: &SimGroupEntry,
    local_bbox: &BoundingBox3,
    lateral: bool,
    set_phase: &mut F,
) -> (TriDexelStock, StockCarry)
where
    F: FnMut(&str),
{
    if lateral {
        return (
            TriDexelStock::from_bounds(local_bbox, request.resolution),
            StockCarry::FreshLateral,
        );
    }
    let Some(source) = carry else {
        return (
            TriDexelStock::from_bounds(local_bbox, request.resolution),
            StockCarry::FreshFirst,
        );
    };
    set_phase("Carry stock");
    let (stock, map) = carry_stock_into_group(
        &source.stock,
        &source.frame,
        local_bbox,
        &group.local_to_global,
        request.stock_bbox.min,
        request.resolution,
    );
    (
        stock,
        StockCarry::Carried {
            from_group: source.group_ordinal,
            z_flipped: map.z_flipped,
            max_node_offset_mm: map.max_node_offset_mm,
        },
    )
}

pub fn run_simulation_memoized<F>(
    request: &SimulationRequest,
    admission: Admission,
    cancel: &AtomicBool,
    mut set_phase: F,
    memo: Option<SimMemo<'_>>,
) -> Result<SimulationResult, SimulationError>
where
    F: FnMut(&str),
{
    set_phase("Initialize stock");
    // Sim perf item C: the display stride is the admitted one. The memory
    // preflight (`budget::estimate::admit`) chose it; the grid, the stock and
    // the cut trace do not read it.
    let display_stride = admission.display_stride();

    // K1: an obstacle that cannot be resolved stops the run before it
    // carves: a simulation that skipped it would report a clean run.
    let obstacle_views = group_obstacle_views(request)?;

    // The cell every grid of the run uses, so deviation populations carry
    // their own resolution (M1 / X-9: column counts scale with cell⁻²).
    // Sim perf item A: no grid is coarsened, so the cell is the request
    // after the floor of `DexelGrid::from_bounds` (W3).
    let column_grid_cell_mm = crate::budget::grid::floor_cell(request.resolution);
    // The budget estimator reads the same function, so the two cannot drift.
    let sample_step_mm = crate::budget::estimate::trace_sample_step_mm(request.resolution);

    // ── S5 prefix memo ─────────────────────────────────────────────────
    // Two independent decisions, resolved up front so the borrow of the
    // cache ends here: what to resume from, and where a fresh snapshot goes.
    // `take_match` removes the held snapshot either way — a miss means it is
    // stale, and a stale snapshot is pure memory.
    let (resumed, mut store_into) = match memo {
        Some(SimMemo { cache, store }) => {
            let resumed = cache.take_match(request, display_stride);
            (resumed, if store { Some(cache) } else { None })
        }
        None => (None, None),
    };
    // The deepest point a snapshot can be taken at: immediately after this
    // request's LAST toolpath entry, before that group's end-of-group work.
    let snapshot_at = store_into.as_ref().and_then(|_| snapshot_point(request));
    // Kept grids (stage 2): the slots this run keeps. A run that stores a
    // snapshot keeps every slot of the snapshot group, so a resume at any
    // entry of it finds its prior stock. The group loop takes that back when
    // the snapshot is sure to be refused (see the start of the group).
    let mut kept = request.kept_grids(snapshot_at.map(|(group, _)| group));
    let (resume_group, resume_entry) = resumed
        .as_ref()
        .map_or((0, 0), |r| (r.resume_group, r.resume_entry));

    // CMP-18 seam 1. `PrefixState` IS the loop's accumulator set — its own
    // doc says so — so the loop carries one `run` value instead of sixteen
    // `mut` locals, and the snapshot below is `..run.clone()` instead of a
    // second hand-written copy of the same field list. The two places the
    // accumulator list used to be written down are now one place, the
    // struct declaration.
    let mut run = match resumed {
        Some(r) => r.state,
        None => cold_prefix_state(),
    };
    // The group the resume point sits inside carries its own stock and its
    // own drill ops. The group loop owns those, so take them out of `run`.
    let mut resumed_group_stock = run.group_stock.take();
    let mut resumed_group_drill_ops = std::mem::take(&mut run.group_drill_ops);

    // `phantom_prior_stock` is the ONE per-group input deliberately left out
    // of the cache key, because it moves down the group on every fixpoint
    // round — keying on it would make the memo never hit. Its effect inside
    // the replayed region is re-derived from the LIVE request instead, so a
    // resumed `prior_stocks` matches a full replay's exactly.
    rederive_phantom_prior_stocks(request, resume_group, resume_entry, &mut run.prior_stocks);

    let mut pending_snapshot: Option<PrefixState> = None;

    // RETENTION edit 0: the memory census lines. One check here, so a run
    // with debug logging off does no census work.
    let census_on = tracing::enabled!(tracing::Level::DEBUG);
    if census_on {
        log_loop_memory(
            "before first group",
            None,
            &run,
            resumed_group_stock.as_ref(),
            None,
            None,
        );
    }

    for (group_ordinal, group) in request.groups.iter().enumerate() {
        // Groups before the resume point are entirely inside the restored
        // state — including their end-of-group column deviations and
        // composite-mesh append.
        if group_ordinal < resume_group {
            continue;
        }
        // Per-setup stock: use local bbox if available, else fall back to global.
        let local_bbox = group
            .local_stock_bbox
            .as_ref()
            .unwrap_or(&request.stock_bbox);
        let restored_here = if group_ordinal == resume_group {
            resumed_group_stock.take()
        } else {
            None
        };
        // Entries are skipped ONLY when their carved state was actually
        // restored. Deriving the skip from the restored stock rather than from
        // `resume_group` alone means a snapshot that somehow carried no group
        // stock degrades into a full replay instead of silently dropping the
        // prefix's cuts. (`SimPrefixCache::store` always records one, so this
        // is a guard on an invariant, not a live path.)
        let skip_entries = if restored_here.is_some() {
            resume_entry
        } else {
            0
        };
        // §6.E per-group accumulator: holes drilled into `group_stock`
        // get appended as analytic cylinders when this group's mesh
        // is extracted.
        let lateral = group_is_lateral(group);
        let (mut group_stock, mut group_drill_ops) = match restored_here {
            // The S5 snapshot holds this group's start record too.
            Some(stock) => (stock, std::mem::take(&mut resumed_group_drill_ops)),
            None => {
                let (mut stock, carry) = group_start_stock(
                    run.carry.as_ref(),
                    request,
                    group,
                    local_bbox,
                    lateral,
                    &mut set_phase,
                );
                // S3: the group's stock changes, in order, before its first
                // entry, on the group stock. A resumed group (the arm above)
                // restores a stock that already holds them.
                if !group.stock_changes.is_empty() {
                    set_phase("Apply stock changes");
                    let volumes = crate::compute::stock_change_apply::apply_group_stock_changes(
                        &mut stock, group,
                    )?;
                    run.stock_change_volumes.extend(volumes);
                }
                run.group_starts.push(SimGroupStart {
                    group_ordinal,
                    carry,
                });
                // R1: the marks belong to the group that carves now.
                run.marks.clear();
                (stock, Vec::new())
            }
        };
        // Kept grids: at the start of the snapshot group the held bytes are a
        // lower bound of the snapshot estimate at its point. The shared set
        // and the cut samples only grow in the group, and the carry changes
        // only at the group end. Over the ceiling here, `admits` refuses
        // there, so the group keeps only the slots of its readers. This check
        // does not count a refusal: `admits` stays the one counter.
        if snapshot_at.is_some_and(|(group, _)| group == group_ordinal)
            && store_into
                .as_deref()
                .is_some_and(|cache| cache.refuses(run.estimated_held_bytes()))
        {
            kept = request.kept_grids(None);
        }
        // Per-setup stocks are always simulated from the top (Z-axis).
        let direction = StockCutDirection::FromTop;

        // Direction for global-frame playback (the viewer reads it from the
        // boundary).
        let playback_direction = group
            .local_to_global
            .as_ref()
            .map_or(StockCutDirection::FromTop, |info| info.cut_direction());

        // G-LATERALSCRUB. A group whose tool axis is a global X or Y dexel
        // axis has no place in the global playback frame: only the Z grid
        // becomes a closed solid. Its checkpoint names its own frame, and its
        // scrub stock is its local stock (`SimCheckpointMesh::scrub_stock`).
        let checkpoint_frame = if lateral {
            group.local_to_global.clone()
        } else {
            None
        };

        // M3: the local stock snapshot the last checkpoint of THIS group took.
        // It is the pre-carve stock of the next entry, and the tail phantom's
        // stock after the last entry. A loop local, reset per group, never a
        // `PrefixState` field: an S5 snapshot must not carry it.
        let mut carried_stock: Option<Arc<TriDexelStock>> = None;

        for (k, entry) in group.toolpaths.iter().enumerate() {
            // Already carved, and its whole contribution is in the restored
            // state (S5).
            if k < skip_entries {
                continue;
            }
            let entry_toolpath = &entry.annotated.toolpath;
            // R1: the state before this entry, for a later resume at `k`.
            run.marks.push(crate::compute::sim_prefix::EntryMark::of(
                &run,
                entry.id,
                group_drill_ops.len(),
            ));
            record_pre_carve(
                &mut run,
                &group_stock,
                carried_stock.take(),
                entry,
                group,
                k,
                kept.holds(group_ordinal, GridSlot::after_entries(k)),
            );

            set_phase(&format!("Simulate {}", entry.name));
            // G-SIMCORE (P22-0a): the stamp cuts with the blade ring only.
            let lut = crate::tool::body::cut_table(
                entry.tool.as_ref(),
                crate::stock::radial_profile::LUT_SAMPLES,
            );
            let radius = entry.tool.radius();
            let start_move = run.total_moves;

            carve_entry(
                &mut run,
                &mut group_stock,
                &mut group_drill_ops,
                entry,
                entry_toolpath,
                &CarveEnv {
                    request,
                    lut: &lut,
                    radius,
                    direction,
                    sample_step_mm,
                    cancel,
                },
            )?;
            run.total_moves += entry_toolpath.moves.len();

            run.boundaries.push(SimBoundary {
                id: entry.id,
                name: entry.name.clone(),
                tool_name: entry.tool_summary.clone(),
                start_move,
                end_move: run.total_moves,
                direction: playback_direction,
            });

            carried_stock = push_checkpoint(
                &mut run,
                &group_stock,
                &group_drill_ops,
                group,
                request,
                checkpoint_frame.clone(),
                group_ordinal,
                display_stride,
                kept.holds(group_ordinal, GridSlot::After(k)),
            );

            // S5: the snapshot point is this request's last entry, taken here
            // — after the entry has fully carved and BEFORE the group's
            // end-of-group work, so a resume redoes that work against the
            // restored `group_stock` exactly as a full replay would.
            //
            // G-SIMMEM: the size ceiling is checked BEFORE the clone. A
            // snapshot the memo would refuse is never built — building it
            // copied every cut sample so far at the run's peak.
            let snapshot_admitted = snapshot_at == Some((group_ordinal, k))
                && store_into
                    .as_deref_mut()
                    .is_some_and(|cache| cache.admits(run.estimated_snapshot_bytes(&group_stock)));
            if snapshot_admitted {
                // CMP-18: the snapshot used to restate all sixteen
                // accumulators by hand. Only the three the group loop owns
                // differ from `run`; the rest come from one `clone`.
                pending_snapshot = Some(PrefixState {
                    prior_stocks: replayed_prior_stocks(
                        &run.prior_stocks,
                        request,
                        group_ordinal,
                        k + 1,
                    ),
                    group_stock: Some(group_stock.clone()),
                    group_drill_ops: group_drill_ops.clone(),
                    ..run.clone()
                });
            }
        }

        // F.4: phantom slot at the tail of the group — the first pending
        // FromRemainingStock op sits after every already-generated toolpath
        // in this group, so its snapshot is the fully-carved group stock.
        //
        // M3: after the last entry, `carried_stock` is that entry's checkpoint
        // snapshot, taken from this same fully carved stock. Share it. It is
        // `None` only when this run carved no entry of the group (an empty
        // group, or an S5 resume at the group's end), and then the tail takes
        // a fresh clone, as before.
        if let Some((phantom_k, phantom_id)) = group.phantom_prior_stock
            && phantom_k == group.toolpaths.len()
        {
            let tail = carried_stock.get_or_insert_with(|| Arc::new(group_stock.clone()));
            run.prior_stocks.insert(phantom_id, Arc::clone(tail));
        }

        // Mesh on request: only a viewer run builds the composite. A batch
        // run keeps `composite_mesh` empty and `composite_from_z` false.
        if request.reads.kind().builds_display() {
            finish_group(
                &mut run,
                &group_stock,
                &group_drill_ops,
                request,
                group,
                lateral,
                display_stride,
            );
        }

        // RETENTION edit 0: the census after the end-of-group work and
        // before the carry takes the group stock.
        if census_on {
            log_loop_memory(
                "after group",
                Some(group_ordinal),
                &run,
                Some(&group_stock),
                carried_stock.as_ref(),
                pending_snapshot.as_ref(),
            );
        }

        // S0: this group's final stock is the start of the next Z-axis
        // group. The `Arc` is the last checkpoint's stock when this
        // run carved an entry of the group, so the carry holds no grid of
        // its own. A lateral group is not a source (`group_is_lateral`).
        if !lateral {
            run.carry = Some(CarrySource {
                group_ordinal,
                stock: carried_stock.unwrap_or_else(|| Arc::new(group_stock)),
                frame: group.local_to_global.clone(),
            });
        }
    }

    // S5: hand the captured prefix to the memo. `store` enforces the size
    // ceiling; over it the snapshot is simply dropped.
    if let (Some(state), Some(cache), Some((snap_group, snap_entry))) =
        (pending_snapshot, store_into, snapshot_at)
    {
        cache.store(request, display_stride, snap_group, snap_entry + 1, state);
    }

    // CMP-18: the tail keeps its own names. One destructure here, and the
    // compiler holds it to the struct — an accumulator added to
    // `PrefixState` and forgotten here does not compile.
    let PrefixState {
        total_moves,
        boundary_index: _,
        boundaries,
        checkpoints,
        cut_samples,
        drill_samples_all,
        drill_summaries_all,
        composite_mesh,
        rapid_collisions,
        rapid_collision_move_indices,
        non_centre_cutting_descents,
        flute_overreach,
        body_contacts,
        undecided_rapids,
        prior_stocks,
        group_stock: _,
        group_drill_ops: _,
        carry: _,
        group_starts,
        composite_from_z: _,
        stock_change_volumes,
        marks: _,
    } = run;

    // Every simulation keeps its cut trace (operator ruling 2026-10-02,
    // "always capture"). The memory budget governs the trace size, through
    // the trace sample step.
    let cut_trace = Some(Arc::new(assemble_cut_trace(
        request,
        sample_step_mm,
        column_grid_cell_mm,
        cut_samples,
        drill_samples_all,
        drill_summaries_all,
        &stock_change_volumes,
    )));

    // Mesh on request: a `Batch` run built no composite (`finish_group` did
    // not run), so it builds no display products.
    let display = request.reads.kind().builds_display().then(|| {
        set_phase("Build simulation mesh");
        let mesh = Arc::new(composite_mesh);
        // The per-vertex deviation (sim_z - model_z) against the viewer
        // models. No frame map: `transform_stock_mesh_to_global` puts EVERY
        // group, identity included, in the stock-relative frame of the
        // models (`SimReads::Viewer` frame contract).
        let models = request.reads.deviation_models();
        let deviations = (!models.is_empty()).then(|| {
            set_phase("Compute deviations");
            compute_deviations(&mesh.vertices, models)
        });
        SimDisplay { mesh, deviations }
    });

    // G-RESTRES: record how each snapshot was made, from the request that
    // made it. A memo resume restores `prior_stocks` verbatim, and the
    // request order is the carve order either way, so one derivation
    // covers both paths.
    let prior_stock_sources = crate::compute::source_stock::snapshot_sources(request);

    // K1: the obstacle check. It reads only the request and the
    // boundaries, so a memo resume gives the same list as a full replay.
    let obstacle_collisions = obstacle_collisions(request, &obstacle_views, &boundaries);

    set_phase("Find thin wood");
    let thin_wood = thin_wood_readings(&boundaries, &checkpoints);

    let result = SimulationResult {
        display,
        total_moves,
        boundaries,
        checkpoints,
        rapid_collisions,
        rapid_collision_move_indices,
        cut_trace,
        column_grid_cell_mm,
        prior_stocks,
        prior_stock_sources,
        display_degrade: DisplayMeshDegrade::for_stride(display_stride),
        group_starts,
        stock_change_volumes,
        obstacle_collisions,
        non_centre_cutting_descents,
        flute_overreach,
        body_contacts,
        undecided_rapids,
        thin_wood,
    };
    // RETENTION edit 0: the end state. The S5 store above took the pending
    // snapshot, so the line does not see it.
    if census_on {
        log_sim_memory(
            "after run",
            None,
            result.boundaries.len(),
            &SimMemoryCensus::of_result(&result),
            &SimMemoryCensus::default(),
        );
    }
    Ok(result)
}

/// K1: per group, per entry, the obstacle view for the entry's tool. An
/// empty group set gives an empty inner list.
pub(crate) fn group_obstacle_views(
    request: &SimulationRequest,
) -> Result<Vec<Vec<crate::compute::obstacle::ObstacleToolView>>, SimulationError> {
    request
        .groups
        .iter()
        .map(|group| {
            let set = group
                .obstacles
                .as_ref()
                .map_err(|e| SimulationError::ObstacleRefused(e.to_string()))?;
            // H1: the fresh stock box of the setup, in the setup frame,
            // for the shoe parts and the shelf floor.
            let stock = group.local_stock_bbox.unwrap_or(request.stock_bbox);
            group
                .toolpaths
                .iter()
                .map(|entry| {
                    set.for_tool(&entry.tool.mounted(&entry.head), Some(&stock))
                        .map_err(|e| SimulationError::ObstacleRefused(e.to_string()))
                })
                .collect()
        })
        .collect()
}

/// K1: check every entry's moves against its group's obstacles. The
/// global move index reads the entry's boundary (by toolpath id, in run
/// order). The join into an entry's first move starts from the previous
/// entry of the group ([`crate::compute::obstacle::JoinStart`]); a hit on
/// the join is reported at the entry's move 0.
fn obstacle_collisions(
    request: &SimulationRequest,
    views: &[Vec<crate::compute::obstacle::ObstacleToolView>],
    boundaries: &[SimBoundary],
) -> Vec<crate::compute::obstacle::ObstacleCollision> {
    let mut out = Vec::new();
    let mut next_boundary = 0usize;
    for (group, group_views) in request.groups.iter().zip(views) {
        for (k, entry) in group.toolpaths.iter().enumerate() {
            // The boundaries are pushed one per entry, in this order.
            let position = boundaries
                .iter()
                .skip(next_boundary)
                .position(|b| b.id == entry.id)
                .map(|p| p + next_boundary);
            if let Some(p) = position {
                next_boundary = p + 1;
            }
            let Some(view) = group_views.get(k) else {
                continue;
            };
            let start_move = position
                .and_then(|p| boundaries.get(p))
                .map_or(0, |b| b.start_move);
            // The join from the previous entry of this group (this setup)
            // into this one, as the G-code builder emits it.
            let join = crate::compute::obstacle::JoinStart::after_previous(
                group
                    .toolpaths
                    .iter()
                    .take(k)
                    .map(|e| (e.tool_id, &e.annotated.toolpath)),
                &entry.tool_id,
            );
            for event in view.check_toolpath(&entry.annotated.toolpath, join) {
                out.push(crate::compute::obstacle::ObstacleCollision {
                    toolpath_id: entry.id,
                    global_move: start_move + event.move_index,
                    event,
                });
            }
        }
    }
    out
}

/// F-034: walk every toolpath in the request, recompute its runtime
/// using [`crate::machine::kinematics::compute_cycle_time_breakdown`],
/// and rewrite the per-toolpath + project-wide `total_runtime_s` slots
/// on `trace`. Also attaches the `MoveIntent`-bucketed
/// `runtime_by_intent` breakdown (P0 unified-finishing probe) at both
/// levels.
///
/// All other summary fields stay untouched — they're derived from the
/// dexel-sample stream and aren't sensitive to accel modelling. The
/// resulting trace therefore mixes a kinematics-aware runtime with
/// engagement / chipload / DOC metrics that still reflect the naive
/// segment timing. That's intentional: F-034 is purely additive on
/// the runtime axis. F-035 (predicted feed in gates) is the
/// finding that will reconcile the engagement-side metrics with the
/// kinematics model.
fn apply_kinematics_cycle_time(
    trace: &mut SimulationCutTrace,
    request: &SimulationRequest,
    ctx: KinematicsContext,
) {
    use crate::machine::kinematics::{
        CycleTimeBreakdown, compute_cycle_time_breakdown, predicted_feeds_for_toolpath,
    };

    let mut per_toolpath_runtime: BTreeMap<ToolpathId, CycleTimeBreakdown> = BTreeMap::new();
    // F-035 — when the flag is on, also build a per-(toolpath, move)
    // predicted-feed map so the gates can read achieved feed rather
    // than commanded. The same walk that produces cycle time
    // (`compute_cycle_time_breakdown`) drives the predicted-feed
    // integrator (`predicted_feeds_for_toolpath`) — they share
    // `MoveDigest` construction logic but are intentionally separate
    // functions to keep the runtime-only override (F-034) and the
    // gate plumbing (F-035) independently flag-gated.
    let mut predicted_feeds: crate::machine::kinematics::PredictedFeedMap = BTreeMap::new();
    for group in &request.groups {
        for entry in &group.toolpaths {
            let b = compute_cycle_time_breakdown(
                &entry.annotated.toolpath,
                &ctx.kinematics,
                ctx.max_feed_mm_min,
                request.rapid_feed_mm_min,
            );
            per_toolpath_runtime.insert(entry.id, b);

            if ctx.use_predicted_feed_in_gates {
                let per_move = predicted_feeds_for_toolpath(
                    &entry.annotated.toolpath,
                    &ctx.kinematics,
                    ctx.max_feed_mm_min,
                    request.rapid_feed_mm_min,
                );
                for (move_idx, feed) in per_move {
                    predicted_feeds.insert((entry.id, move_idx), feed);
                }
            }
        }
    }

    // G-DRILLTIME (2026-08-22): publish the integrator's answer for EVERY
    // toolpath it walked, not only those with an engagement summary. Drill
    // toolpaths set `metrics_not_applicable` and produce `drill_summaries`
    // instead of a `toolpath_summaries` row, so folding the project total over
    // that list computed a drill's runtime above and then discarded it —
    // 61.66 s of real motion on the live project, 0.8 % of runtime, which was
    // enough to drag a 99.2 %-modelled estimate down to the `CuttingOnly`
    // basis on every operator-facing surface.
    //
    // N2 (2026-09-10): the publish tail lives in
    // `simulation_cut::publish_cycle_times`, because the modulation re-time
    // publishes the same three slots and its own copy of the tail had the
    // defect above. Read that function for the two-arm project total.
    crate::stock::simulation_cut::publish_cycle_times(trace, &per_toolpath_runtime);

    if ctx.use_predicted_feed_in_gates && !predicted_feeds.is_empty() {
        trace.predicted_feeds = predicted_feeds;
    }
}

/// Collect the column deviations of the stock of one checkpoint against
/// `world_model`, a mesh in the world frame.
///
/// The simulation compares with a stock-relative model
/// (`SimReads::Viewer::deviation_models`). This function moves `world_model` by
/// `-mesh_stock_min` (the request's `stock_bbox.min`) into that frame. Then
/// it runs `collect_column_deviations` on the checkpoint stock.
///
/// This is the one door to the column deviations: the run stores none.
/// For the tail checkpoint of a group (the last checkpoint with that
/// `group_ordinal`), the result is the column deviation set of the group
/// tail. A group with no entries has no checkpoint, so its columns are not
/// available.
///
/// # Errors
/// [`CheckpointStockDropped`] when a batch run dropped the stock. The run
/// keeps each group tail ([`SimReadsKind::kept_grids`]).
pub fn collect_checkpoint_column_deviations(
    checkpoint: &SimCheckpointMesh,
    world_model: &TriangleMesh,
) -> Result<Vec<ColumnDeviation>, CheckpointStockDropped> {
    let stock = checkpoint.held_stock()?;
    let model = translate_mesh(
        world_model,
        -checkpoint.mesh_stock_min.x,
        -checkpoint.mesh_stock_min.y,
        -checkpoint.mesh_stock_min.z,
    );
    let index = SpatialIndex::build_auto(&model);
    let mut out = Vec::new();
    collect_column_deviations(
        stock,
        &checkpoint.mesh_frame,
        &index,
        &model,
        checkpoint.group_ordinal,
        checkpoint.mesh_stock_min,
        &mut out,
    );
    Ok(out)
}

/// Translate a triangle mesh by (dx, dy, dz) and rebuild its derived bounds.
pub(crate) fn translate_mesh(mesh: &TriangleMesh, dx: f64, dy: f64, dz: f64) -> TriangleMesh {
    TriangleMesh::from_raw(
        mesh.vertices
            .iter()
            .map(|v| P3::new(v.x + dx, v.y + dy, v.z + dz))
            .collect(),
        mesh.triangles.clone(),
    )
}

/// Collect pointwise per-column deviations for one setup group's final
/// stock. Mirrors `compute_deviations`' semantics (relevance threshold,
/// nearest of model top/bottom surface) but samples each dexel column's
/// material top directly instead of the corner-averaged mesh vertices —
/// see [`ColumnDeviation`] for why the distinction matters.
///
/// Frames (v3 fixture RCA, 2026-07-13): `model` arrives in the sim's
/// stock-relative global frame (`SimReads::Viewer` doc).
/// Non-identity groups' `local_to_global` outputs already live there, so
/// their query point IS the reported point, exactly as before. Identity
/// groups (F-024: world-framed grid, no transform) must frame-map the
/// query by `-stock_min` or every deviation mis-registers by the stock
/// origin — the first scaled-wanaka cascade A/B read a uniform ~−4 mm
/// "overcut" through precisely this hole (its fixture was the first
/// identity setup with a non-zero origin to reach the instrument). The
/// REPORTED x/y stay in the group's own reporting frame (world for
/// identity groups, stock-relative global for non-identity — origin
/// never re-added, see `SetupTransformInfo::stock_origin_x`).
fn collect_column_deviations(
    stock: &TriDexelStock,
    local_to_global: &Option<SetupTransformInfo>,
    index: &SpatialIndex,
    model: &TriangleMesh,
    group: usize,
    stock_min: P3,
    out: &mut Vec<ColumnDeviation>,
) {
    let grid = &stock.z_grid;
    let model_thickness = model.bbox.max.z - model.bbox.min.z;
    let relevance_threshold = (model_thickness * 0.5).max(2.0); // mm
    let model_z = ModelZQuery::new(index, model);

    let column_deviation = |row: usize, col: usize| -> Option<ColumnDeviation> {
        let top = grid.top_z_at(row, col)?;
        let (u, v) = grid.cell_to_world(row, col);
        let p = P3::new(u, v, f64::from(top));
        // Reported point `g` and model-query point `q` — same for
        // non-identity groups, frame-shifted apart for identity groups
        // (doc above).
        let (g, q) = match local_to_global {
            Some(info) => {
                let g = info.local_to_stock_rel(Pt::new(p)).into_inner();
                (g, g)
            }
            None => (
                p,
                P3::new(p.x - stock_min.x, p.y - stock_min.y, p.z - stock_min.z),
            ),
        };
        let (model_min_z, model_max_z) = model_z.z_range(q.x, q.y)?;
        let dist_to_top = (q.z - model_max_z).abs();
        let dist_to_bottom = (q.z - model_min_z).abs();
        if dist_to_top.min(dist_to_bottom) > relevance_threshold {
            return None;
        }
        let dev = if dist_to_top <= dist_to_bottom {
            q.z - model_max_z
        } else {
            q.z - model_min_z
        };
        Some(ColumnDeviation {
            x: g.x,
            y: g.y,
            dev: dev as f32,
            group,
            top_z: top,
            row,
            col,
        })
    };

    #[cfg(feature = "parallel")]
    if grid.rows * grid.cols > 20_000 {
        use rayon::prelude::*;
        let rows: Vec<Vec<ColumnDeviation>> = (0..grid.rows)
            .into_par_iter()
            .map(|row| {
                (0..grid.cols)
                    .filter_map(|col| column_deviation(row, col))
                    .collect()
            })
            .collect();
        for mut r in rows {
            out.append(&mut r);
        }
        return;
    }

    for row in 0..grid.rows {
        for col in 0..grid.cols {
            if let Some(cd) = column_deviation(row, col) {
                out.push(cd);
            }
        }
    }
}

/// Compute per-vertex deviation between simulated stock and the reference models.
///
/// Returns one `f32` per vertex. Positive = material remaining, negative = overcut.
/// Vertices far from any model surface or outside the footprint of each model
/// get 0.0.
///
/// Row 48: more than one model reads as one part, the union of the models.
/// Where two models lie over each other, the highest top and the lowest
/// bottom count. So a cut below the top of one of them is an overcut, also
/// when it follows the lower one. This is the result that one merged mesh
/// gives, without the copy: each model has its own index.
///
/// FRAME: `stock_vertices` and `models` must all be in the sim's
/// stock-relative global frame, so the query needs no frame-map. Every
/// setup group's mesh is put there by `transform_stock_mesh_to_global`
/// (identity groups by the `-stock_bbox.min` shift), and each model
/// arrives there by the `SimReads::Viewer` frame contract. The
/// per-column path still frame-maps because it reads the group's own
/// (world-framed, for identity setups) dexel grid — see
/// `collect_column_deviations`' frame doc.
#[expect(
    clippy::indexing_slicing,
    reason = "indexing with `i * 3 + {0,1,2}` where `i < num_verts` and `num_verts = stock_vertices.len() / 3`, so all accesses are in bounds."
)]
fn compute_deviations(stock_vertices: &[f32], models: &[Arc<TriangleMesh>]) -> Vec<f32> {
    let num_verts = stock_vertices.len() / 3;
    let indexes: Vec<SpatialIndex> = models.iter().map(|m| SpatialIndex::build_auto(m)).collect();
    let queries: Vec<ModelZQuery<'_>> = indexes
        .iter()
        .zip(models)
        .map(|(index, model)| ModelZQuery::new(index, model))
        .collect();
    let z_range = |x: f64, y: f64| -> Option<(f64, f64)> {
        queries
            .iter()
            .filter_map(|query| query.z_range(x, y))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    };

    // Model thickness sets a relevance threshold. Vertices further than this
    // from any model surface have no meaningful deviation (e.g. the flat
    // bottom of a stock beneath a single-surface terrain model).
    let low = models.iter().map(|m| m.bbox.min.z).reduce(f64::min);
    let high = models.iter().map(|m| m.bbox.max.z).reduce(f64::max);
    let model_thickness = high.zip(low).map_or(0.0, |(high, low)| high - low);
    let relevance_threshold = (model_thickness * 0.5).max(2.0); // mm

    let compute_vertex_deviation = |i: usize| -> f32 {
        let x = stock_vertices[i * 3] as f64;
        let y = stock_vertices[i * 3 + 1] as f64;
        let sim_z = stock_vertices[i * 3 + 2] as f64;
        let Some((model_min_z, model_max_z)) = z_range(x, y) else {
            return 0.0; // outside the footprint of each model
        };

        let dist_to_top = (sim_z - model_max_z).abs();
        let dist_to_bottom = (sim_z - model_min_z).abs();
        let nearest_dist = dist_to_top.min(dist_to_bottom);

        // If the vertex is far from any model surface, it's not a surface
        // the model defines. Return 0 to show neutral color instead of false overcut.
        if nearest_dist > relevance_threshold {
            return 0.0;
        }

        if dist_to_top <= dist_to_bottom {
            (sim_z - model_max_z) as f32
        } else {
            (sim_z - model_min_z) as f32
        }
    };

    // Process vertices in parallel for large meshes
    #[cfg(feature = "parallel")]
    if num_verts > 5000 {
        use rayon::prelude::*;
        return (0..num_verts)
            .into_par_iter()
            .map(compute_vertex_deviation)
            .collect();
    }

    (0..num_verts).map(compute_vertex_deviation).collect()
}

/// The model Z range `(bottom_z, top_z)` under one XY point, for the two
/// deviation passes.
///
/// The result is the min and max of `Triangle::z_at_xy` over the triangles
/// whose `Triangle::contains_point_xy` accepts the point. Before P4 the pass
/// read the candidates from `SpatialIndex::query(x, y, 0.0)`. That query
/// returns a whole row or column band of the index grid for a point left of
/// or below the grid, and the whole mesh for a point off both low sides
/// (the `x1 as usize` wrap in `mesh.rs`). A stock that is larger than the
/// model puts many columns there: on nz-wanaka-21 6.5 % of the queries read
/// 97 % of the candidates (`planning/perf_sweep_2026-11-03/D_REPORT.md`).
///
/// The result is the same as that query gives, bit for bit, for every
/// point. Three paths give it:
///
/// 1. The point is in an index cell that holds triangles. The candidates
///    are `SpatialIndex::cell_triangles_at`, the same list in the same
///    order as the radius-0 query gives for that cell.
/// 2. The point is outside the reach box of the safe triangles (no
///    triangle with a safe condition can accept it) and no ill-conditioned
///    triangle accepts it. Then no candidate of the query can accept it,
///    and the result is `None`.
/// 3. Any other point reads the radius-0 query, as before P4.
///
/// W1 (perf sweep round 2) moved the three paths into
/// `SpatialIndex::with_point_candidates`, which holds the proof, so the
/// other radius-0 callers share them.
struct ModelZQuery<'a> {
    index: &'a SpatialIndex,
    mesh: &'a TriangleMesh,
}

impl<'a> ModelZQuery<'a> {
    const fn new(index: &'a SpatialIndex, mesh: &'a TriangleMesh) -> Self {
        Self { index, mesh }
    }

    fn z_range(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        self.index.with_point_candidates(self.mesh, x, y, |tris| {
            fold_model_z_range(self.mesh, tris, x, y)
        })
    }
}

/// The min and max model Z over the candidates `tris` that contain
/// `(x, y)`, in the order of `tris`.
#[expect(clippy::indexing_slicing, reason = "triangle indices bounded by mesh")]
fn fold_model_z_range(mesh: &TriangleMesh, tris: &[usize], x: f64, y: f64) -> Option<(f64, f64)> {
    let mut min_z: Option<f64> = None;
    let mut max_z: Option<f64> = None;
    for &tri_idx in tris {
        let face = &mesh.faces[tri_idx];
        if face.contains_point_xy(x, y)
            && let Some(z) = face.z_at_xy(x, y)
        {
            min_z = Some(min_z.map_or(z, |mz: f64| mz.min(z)));
            max_z = Some(max_z.map_or(z, |mz: f64| mz.max(z)));
        }
    }
    min_z.zip(max_z)
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::geo::P3;

    /// PR-4 polish: feed-rate-only edits (which don't change move
    /// geometry) must produce a different `hash_operation_config`
    /// value. Without this, `sim_trace_is_fresh` reports a stale
    /// trace as fresh and the load verdicts evaluate against
    /// outdated samples.
    #[test]
    fn hash_operation_config_differs_on_feed_rate_only_edit() {
        use crate::compute::catalog::OperationConfig;
        use crate::compute::operation_configs::PocketConfig;
        let mut cfg = PocketConfig {
            feed_rate: Some(1000.0),
            ..PocketConfig::default()
        };
        let a = OperationConfig::Pocket(cfg.clone());
        cfg.feed_rate = Some(1500.0);
        let b = OperationConfig::Pocket(cfg);
        assert_ne!(
            hash_operation_config(&a),
            hash_operation_config(&b),
            "feed_rate change must invalidate config hash"
        );
    }

    #[test]
    fn hash_operation_config_stable_for_identical_configs() {
        use crate::compute::catalog::OperationConfig;
        use crate::compute::operation_configs::PocketConfig;
        let cfg = PocketConfig::default();
        let a = OperationConfig::Pocket(cfg.clone());
        let b = OperationConfig::Pocket(cfg);
        assert_eq!(hash_operation_config(&a), hash_operation_config(&b));
    }

    fn simple_request() -> SimulationRequest {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        tp.feed_to(P3::new(10.0, 0.0, -1.0), 1000.0);

        let tool = ToolDefinition::new(
            Box::new(crate::tool::FlatEndmill::new(6.0, 25.0)),
            6.0,
            45.0,
            2,
            crate::compute::tool_config::ToolMaterial::Carbide,
        );

        let entry = SimToolpathEntry {
            head: Default::default(),
            id: ToolpathId::from_raw(1),
            name: "Test".to_owned(),
            annotated: Arc::new(AnnotatedToolpath::new(tp)),
            tool: Arc::new(tool),
            tool_id: crate::compute::tool_config::ToolId::from_raw(0),
            flute_count: 2,
            tool_summary: "6mm Flat".to_owned(),
            semantic_trace: None,
            spindle_rpm: None,
            metrics_not_applicable: false,
            drill_op: None,
            operation_config_hash: 0,
        };

        let group = SimGroupEntry {
            toolpaths: vec![entry],
            direction: StockCutDirection::FromTop,
            local_stock_bbox: None,
            local_to_global: None,
            phantom_prior_stock: None,
            stock_changes: Vec::new(),
            obstacles: Ok(Default::default()),
        };

        SimulationRequest {
            groups: vec![group],
            stock_bbox: BoundingBox3 {
                min: P3::new(-5.0, -5.0, -5.0),
                max: P3::new(15.0, 5.0, 5.0),
            },
            stock_top_z: 5.0,
            resolution: 1.0,
            spindle_rpm: 18000,
            rapid_feed_mm_min: 5000.0,
            reads: SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        }
    }

    /// The composite display mesh of a viewer run.
    fn display_mesh(result: &SimulationResult) -> &StockMesh {
        &result.display.as_ref().expect("a viewer run").mesh
    }

    #[test]
    fn simulation_produces_mesh() {
        let req = simple_request();
        let cancel = AtomicBool::new(false);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .unwrap();
        assert!(!display_mesh(&result).vertices.is_empty());
        assert_eq!(result.boundaries.len(), 1);
        assert_eq!(result.checkpoints.len(), 1);
    }

    /// Degrade 4b (memory programme 2026-10-01): a display stride changes
    /// the display meshes only. The stock every checkpoint and prior stock
    /// holds, the move count and the collisions stay the same; the
    /// composite mesh gets smaller and the result names the degrade.
    #[test]
    fn a_display_stride_changes_the_display_mesh_only() {
        let full_req = simple_request();
        let strided_req = simple_request();
        // Sim perf item C: the stride comes from the admission. A limit of
        // the bytes at stride 2 beside a zero baseline admits stride 2.
        let need = crate::budget::estimate::SimulationNeed::of_request(&strided_req);
        let room = crate::budget::MemoryRoom {
            budget: crate::budget::MemoryBudget::with_limit(need.bytes_at_stride(2)),
            idle_baseline_bytes: Some(0),
            system_bytes: None,
        };
        let admission = crate::budget::estimate::admit(&room, &need).unwrap();
        assert_eq!(admission.display_stride(), 2);
        let cancel = AtomicBool::new(false);
        let full = run_simulation(
            &full_req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .unwrap();
        let strided = run_simulation(&strided_req, admission, &cancel).unwrap();

        assert_eq!(full.display_degrade, None);
        assert_eq!(full.display_stride(), 1);
        assert_eq!(strided.display_stride(), 2);
        assert_eq!(
            strided.display_degrade.map(|d| d.reason),
            Some(crate::stock::stock_mesh::DisplayDegradeReason::MemoryBudget)
        );

        // The display mesh: smaller, and the checkpoint build follows the
        // stride the result names.
        assert!(
            display_mesh(&strided).vertex_count() < display_mesh(&full).vertex_count(),
            "strided composite {} vs full {}",
            display_mesh(&strided).vertex_count(),
            display_mesh(&full).vertex_count()
        );
        assert_eq!(strided.checkpoints[0].display_stride, 2);
        assert_eq!(full.checkpoints[0].display_stride, 1);
        let strided_cp = strided.checkpoints[0].build_mesh().unwrap();
        assert_eq!(strided_cp.vertices, display_mesh(&strided).vertices);
        assert_eq!(strided_cp.indices, display_mesh(&strided).indices);

        // The simulation: unchanged.
        assert_eq!(full.total_moves, strided.total_moves);
        assert_eq!(
            full.rapid_collision_move_indices,
            strided.rapid_collision_move_indices
        );
        assert_eq!(
            full.column_grid_cell_mm.to_bits(),
            strided.column_grid_cell_mm.to_bits()
        );
        assert_eq!(full.checkpoints.len(), strided.checkpoints.len());
        for (a, b) in full.checkpoints.iter().zip(&strided.checkpoints) {
            // A viewer run keeps every checkpoint stock.
            let a_stock = a.stock.held().unwrap();
            let b_stock = b.stock.held().unwrap();
            assert!(a_stock.z_grid.rays_eq(&b_stock.z_grid), "mesh stock rays");
            assert!(
                a.scrub_stock(&full_req.stock_bbox)
                    .unwrap()
                    .z_grid
                    .rays_eq(&b.scrub_stock(&strided_req.stock_bbox).unwrap().z_grid),
                "scrub stock rays"
            );
        }
        let mut keys: Vec<_> = full.prior_stocks.keys().copied().collect();
        keys.sort_unstable_by_key(|id| id.raw());
        let mut strided_keys: Vec<_> = strided.prior_stocks.keys().copied().collect();
        strided_keys.sort_unstable_by_key(|id| id.raw());
        assert_eq!(keys, strided_keys);
        for id in keys {
            assert!(
                full.prior_stocks[&id]
                    .z_grid
                    .rays_eq(&strided.prior_stocks[&id].z_grid),
                "prior stock rays"
            );
        }
    }

    /// P2.g sentry: the column deviation door samples each dexel column's top
    /// POINTWISE against the model — no mesh-vertex corner averaging.
    /// A flat model plane at the trench floor must read dev ≈ 0 on the
    /// machined columns, and columns far from the model surface (uncut
    /// stock top, beyond the relevance threshold) must be absent.
    ///
    /// The model is supplied in the STOCK-RELATIVE frame per
    /// `SimReads::Viewer` frame contract — `simple_request`'s
    /// stock origin is (−5,−5,−5), so the world-frame trench floor at
    /// z = −1 sits at z = 4 here and the plane spans 0..20 × 0..10.
    /// This doubles as the identity-frame regression sentry for the
    /// scaled-wanaka RCA (2026-07-13): before the frame-map fix, an
    /// identity group with a non-zero stock origin compared world column
    /// tops against this shifted mesh and every deviation mis-registered
    /// by the origin (here −5 mm — beyond relevance, so `cols` would
    /// come back EMPTY and the non-empty assert below fails).
    #[test]
    fn column_deviations_pointwise_against_flat_model() {
        let mut req = simple_request();
        // Flat plane at world z = -1.0 (exactly the trench floor cut by
        // `simple_request`'s toolpath) spanning the stock XY, translated
        // by -stock_origin = (+5,+5,+5) into the request frame.
        let verts = vec![
            P3::new(0.0, 0.0, 4.0),
            P3::new(20.0, 0.0, 4.0),
            P3::new(20.0, 10.0, 4.0),
            P3::new(0.0, 10.0, 4.0),
        ];
        let tris = vec![[0u32, 1, 2], [0, 2, 3]];
        let relative_model = TriangleMesh::from_raw(verts, tris);
        // The door takes the world model: the request model moved by
        // `+stock_bbox.min`. Every value is a small integer, so the move
        // and the door's move back are exact.
        let min = req.stock_bbox.min;
        let world_model = translate_mesh(&relative_model, min.x, min.y, min.z);
        req.reads = SimReads::Viewer {
            deviation_models: vec![Arc::new(relative_model)],
        };

        let cancel = AtomicBool::new(false);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .unwrap();
        // One group: its tail checkpoint is the last checkpoint.
        let tail = result
            .checkpoints
            .last()
            .expect("the group has a checkpoint");
        let cols = collect_checkpoint_column_deviations(tail, &world_model).unwrap();
        assert!(!cols.is_empty(), "trench floor columns must be sampled");
        for cd in &cols {
            // Relevance threshold is max(thickness/2, 2.0) = 2.0 mm for a
            // flat plane; the uncut stock top at z=5 is 6 mm away and must
            // not appear. Machined floor columns read the dexel top at
            // -1.0 against the plane at -1.0.
            assert!(
                cd.dev.abs() <= 2.0 + 1e-3,
                "column ({}, {}) dev {} beyond relevance",
                cd.x,
                cd.y,
                cd.dev
            );
        }
        let floor_devs: Vec<f32> = cols
            .iter()
            .map(|c| c.dev)
            .filter(|d| d.abs() < 0.5)
            .collect();
        assert!(
            !floor_devs.is_empty(),
            "some columns must read the machined floor"
        );
        let worst = floor_devs.iter().fold(0.0f32, |a, &d| a.max(d.abs()));
        assert!(
            worst < 0.05,
            "flat-endmill floor vs flat model must be pointwise-exact within 50um, worst {worst}"
        );
    }

    /// Row 48: more than one deviation model reads as one part, the union
    /// of the models. Model A is a slab with its top at Z 10 over X 0 to 20,
    /// model B a slab with its top at Z 8 over X 10 to 30.
    #[test]
    fn two_deviation_models_read_as_their_union_row48() {
        let slab = |x: [f64; 2], top: f64| {
            let mut vertices = Vec::new();
            for z in [0.0, top] {
                vertices.extend([
                    P3::new(x[0], 0.0, z),
                    P3::new(x[1], 0.0, z),
                    P3::new(x[1], 10.0, z),
                    P3::new(x[0], 10.0, z),
                ]);
            }
            let triangles = vec![[0u32, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
            Arc::new(TriangleMesh::from_raw(vertices, triangles))
        };
        let (a, b) = (slab([0.0, 20.0], 10.0), slab([10.0, 30.0], 8.0));
        // A alone, A over B, B alone, no model; then 1 mm too deep in each.
        let points: [f32; 21] = [
            5.0, 5.2, 10.0, 15.0, 5.2, 10.0, 25.0, 5.2, 8.0, 35.0, 5.2, 8.0, //
            5.0, 5.2, 9.0, 15.0, 5.2, 8.0, 25.0, 5.2, 7.0,
        ];
        let expected = [0.0, 0.0, 0.0, 0.0, -1.0, -2.0, -1.0];
        for models in [[Arc::clone(&a), Arc::clone(&b)], [b, a]] {
            assert_eq!(compute_deviations(&points, &models), expected);
        }
    }

    #[test]
    fn per_entry_spindle_rpm_overrides_request_default() {
        // When `SimToolpathEntry.spindle_rpm` is `Some(X)`, every cut sample
        // for that entry should report `X` for `spindle_rpm`, regardless of
        // the request-level default. When `None`, the request-level default
        // is used.
        let mut req = simple_request();
        // Request default is 18_000 (set in `simple_request`); override the
        // single entry to 12_000.
        req.groups[0].toolpaths[0].spindle_rpm = Some(12_000);

        let cancel = AtomicBool::new(false);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .unwrap();
        let trace = result
            .cut_trace
            .as_ref()
            .expect("metric trace should be present");
        assert!(
            !trace.samples.is_empty(),
            "trace should contain at least one sample"
        );
        for sample in &trace.samples {
            assert_eq!(
                sample.spindle_rpm, 12_000,
                "per-entry override should drive the sample's spindle_rpm"
            );
        }

        // And the inverse: with `None`, samples report the request default.
        let mut req = simple_request();
        req.groups[0].toolpaths[0].spindle_rpm = None;
        let cancel = AtomicBool::new(false);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .unwrap();
        let trace = result
            .cut_trace
            .as_ref()
            .expect("metric trace should be present");
        for sample in &trace.samples {
            assert_eq!(
                sample.spindle_rpm, 18_000,
                "no per-entry override should fall back to request default"
            );
        }
    }

    #[test]
    fn simulation_cancel_returns_error() {
        let req = simple_request();
        let cancel = AtomicBool::new(true);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        );
        assert!(result.is_err());
    }

    /// End-to-end validation for F-2 (April 2026 adaptive review):
    /// a 2D polygon pocket operation must produce non-zero average
    /// engagement and non-zero removed volume. Before Package N
    /// (commit 68b7d2b), `StockConfig::update_from_bbox` placed the
    /// stock above the 2D cut plane — the stock spanned [0, stock_z]
    /// while the pocket cut at negative Z, so every cutting sample
    /// fell below the stock floor and the simulator reported 0
    /// engagement despite the stock being visibly cut.
    ///
    /// This test exercises the full chain:
    ///   2D polygon bbox → update_from_bbox → stock at [−z, 0]
    ///   → the pocket kernels at cut_depth=−3 → run_simulation with
    ///     the cut trace → average_engagement > 0
    ///
    /// See planning/adaptive_review_2026-04.md F-2.
    #[test]
    fn two_d_pocket_simulation_reports_engagement() {
        use crate::compute::stock_config::StockConfig;
        use crate::ops::pocket::{
            PocketParams, pocket_contours_reported_with_cancel, pocket_contours_to_sided_toolpath,
        };
        use crate::polygon::Polygon2;

        // 30×30 mm square polygon at z=0 — the 2D pocket geometry.
        let polygon = Polygon2::new(vec![
            crate::geo::P2::new(0.0, 0.0),
            crate::geo::P2::new(30.0, 0.0),
            crate::geo::P2::new(30.0, 30.0),
            crate::geo::P2::new(0.0, 30.0),
        ]);

        // Auto-size stock from the polygon bbox via the same code path
        // that the GUI and MCP use. This is what Package N fixed.
        let mut stock = StockConfig {
            x: 100.0, // pre-attach default
            y: 100.0,
            z: Some(10.0), // user's 10mm thick stock
            origin_x: 0.0,
            origin_y: 0.0,
            origin_z: 0.0,
            padding: 2.0,
            ..StockConfig::default()
        };
        let poly_bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(30.0, 30.0, 0.0),
        };
        stock.update_from_bbox(&poly_bbox);

        // After the fix: stock spans [−10, 0] in Z so a pocket cutting
        // at negative Z engages material at the top.
        let stock_bbox = stock.bbox();
        assert!(
            (stock_bbox.max.z - 0.0).abs() < 1e-9,
            "expected stock top at z=0, got {}",
            stock_bbox.max.z
        );
        assert!(
            (stock_bbox.min.z - (-10.0)).abs() < 1e-9,
            "expected stock bottom at z=-10, got {}",
            stock_bbox.min.z
        );

        // Generate a pocket toolpath. cut_depth is negative: the pocket
        // cuts from z=0 down to z=-3, staying inside the stock.
        // The two kernels the Layered Pocket adapter calls (D3 deleted the
        // public wrapper).
        let (rings, _report) = pocket_contours_reported_with_cancel(
            &polygon,
            3.175,
            2.0,
            &crate::interrupt::NeverCancel,
        )
        .expect("never cancelled");
        let tp = pocket_contours_to_sided_toolpath(
            &rings,
            &PocketParams {
                tool_radius: 3.175,
                stepover: 2.0,
                cut_depth: -3.0,
                feed_rate: 1500.0,
                plunge_rate: 500.0,
                safe_z: 10.0,
                climb: true,
            },
        )
        .toolpath;
        assert!(!tp.moves.is_empty(), "pocket toolpath should be non-empty");

        let tool_def = ToolDefinition::new(
            Box::new(crate::tool::FlatEndmill::new(6.35, 25.0)),
            6.35,
            45.0,
            2,
            crate::compute::tool_config::ToolMaterial::Carbide,
        );

        let entry = SimToolpathEntry {
            head: Default::default(),
            id: ToolpathId::from_raw(1),
            name: "Pocket F-2 validation".to_owned(),
            annotated: Arc::new(AnnotatedToolpath::new(tp)),
            tool: Arc::new(tool_def),
            tool_id: crate::compute::tool_config::ToolId::from_raw(0),
            flute_count: 2,
            tool_summary: "6.35mm Flat".to_owned(),
            semantic_trace: None,
            spindle_rpm: None,
            metrics_not_applicable: false,
            drill_op: None,
            operation_config_hash: 0,
        };

        let group = SimGroupEntry {
            toolpaths: vec![entry],
            direction: StockCutDirection::FromTop,
            local_stock_bbox: None,
            local_to_global: None,
            phantom_prior_stock: None,
            stock_changes: Vec::new(),
            obstacles: Ok(Default::default()),
        };

        let req = SimulationRequest {
            groups: vec![group],
            stock_bbox,
            stock_top_z: stock_bbox.max.z,
            resolution: 0.5,
            spindle_rpm: 18000,
            rapid_feed_mm_min: 5000.0,
            reads: SimReads::Batch {
                readers: BatchReaders::none(),
            },
            kinematics: None,
        };

        let cancel = AtomicBool::new(false);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .expect("simulation should succeed");

        let trace = result
            .cut_trace
            .as_ref()
            .expect("every simulation produces a cut_trace");

        // Core F-2 assertion: the simulator SEES the tool engaging material.
        // Before Package N these were all exactly 0.
        assert!(
            trace.summary.average_engagement > 0.0,
            "expected non-zero average_engagement (F-2 closure), got {}",
            trace.summary.average_engagement
        );
        assert!(
            trace.summary.total_removed_volume_est_mm3 > 0.0,
            "expected non-zero removed volume (F-2 closure), got {}",
            trace.summary.total_removed_volume_est_mm3
        );
        // Sanity: peak chipload should be non-zero (the tool is cutting).
        assert!(
            trace.summary.peak_chipload_mm_per_tooth > 0.0,
            "expected non-zero peak chipload, got {}",
            trace.summary.peak_chipload_mm_per_tooth
        );
    }

    #[test]
    fn per_setup_multi_stock_simulation() {
        use crate::compute::transform::SetupTransformInfo;

        let make_tool = || {
            ToolDefinition::new(
                Box::new(crate::tool::FlatEndmill::new(6.0, 25.0)),
                6.0,
                45.0,
                2,
                crate::compute::tool_config::ToolMaterial::Carbide,
            )
        };

        // Stock: 50x50x20 at origin
        let stock_bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(50.0, 50.0, 20.0),
        };

        // Setup 1: Top (identity) — cut a groove at Z=15 (5mm depth from top)
        let mut top_tp = Toolpath::new();
        top_tp.rapid_to(P3::new(25.0, 25.0, 25.0));
        for i in 0..20 {
            let x = 20.0 + (i as f64) * 0.5;
            top_tp.feed_to(P3::new(x, 25.0, 15.0), 600.0);
        }

        // Setup 2: Bottom (flipped) — cut at local Z=15 (= 5mm from bottom)
        // In local frame the stock is still 50x50x20.
        let mut bottom_tp = Toolpath::new();
        bottom_tp.rapid_to(P3::new(25.0, 25.0, 25.0));
        for i in 0..20 {
            let x = 20.0 + (i as f64) * 0.5;
            bottom_tp.feed_to(P3::new(x, 25.0, 15.0), 600.0);
        }

        let top_group = SimGroupEntry {
            toolpaths: vec![SimToolpathEntry {
                head: Default::default(),
                id: ToolpathId::from_raw(1),
                name: "Top Cut".into(),
                annotated: Arc::new(AnnotatedToolpath::new(top_tp)),
                tool: Arc::new(make_tool()),
                tool_id: crate::compute::tool_config::ToolId::from_raw(0),
                flute_count: 2,
                tool_summary: "6mm Flat".into(),
                semantic_trace: None,
                spindle_rpm: None,
                metrics_not_applicable: false,
                drill_op: None,
                operation_config_hash: 0,
            }],
            direction: StockCutDirection::FromTop,
            local_stock_bbox: Some(stock_bbox),
            local_to_global: None, // identity setup
            phantom_prior_stock: None,
            stock_changes: Vec::new(),
            obstacles: Ok(Default::default()),
        };

        let bottom_group = SimGroupEntry {
            toolpaths: vec![SimToolpathEntry {
                head: Default::default(),
                id: ToolpathId::from_raw(2),
                name: "Bottom Cut".into(),
                annotated: Arc::new(AnnotatedToolpath::new(bottom_tp)),
                tool: Arc::new(make_tool()),
                tool_id: crate::compute::tool_config::ToolId::from_raw(0),
                flute_count: 2,
                tool_summary: "6mm Flat".into(),
                semantic_trace: None,
                spindle_rpm: None,
                metrics_not_applicable: false,
                drill_op: None,
                operation_config_hash: 0,
            }],
            direction: StockCutDirection::FromBottom,
            local_stock_bbox: Some(BoundingBox3 {
                min: P3::new(0.0, 0.0, 0.0),
                max: P3::new(50.0, 50.0, 20.0), // effective_stock for Bottom
            }),
            local_to_global: Some(SetupTransformInfo {
                face_up: crate::compute::transform::FaceUp::Bottom,
                z_rotation: crate::compute::transform::ZRotation::Deg0,
                stock_x: 50.0,
                stock_y: 50.0,
                stock_z: 20.0,
                ..Default::default()
            }),
            phantom_prior_stock: None,
            stock_changes: Vec::new(),
            obstacles: Ok(Default::default()),
        };

        let req = SimulationRequest {
            groups: vec![top_group, bottom_group],
            stock_bbox,
            stock_top_z: 20.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        };

        let cancel = AtomicBool::new(false);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .unwrap();

        // Should have 2 boundaries (one per toolpath)
        assert_eq!(result.boundaries.len(), 2);

        // Should have 2 checkpoints
        assert_eq!(result.checkpoints.len(), 2);

        // The composite mesh should be non-empty
        assert!(
            !display_mesh(&result).vertices.is_empty(),
            "composited mesh should not be empty"
        );

        // After both cuts: material should remain in the middle
        // Top cut removes above Z≈15, bottom cut (in global frame) removes below Z≈5
        // Expected remaining: Z=5 to Z=15
        let cp1 = &result.checkpoints[1].scrub_stock(&req.stock_bbox).unwrap();
        let cell = cp1.z_grid.world_to_cell(25.0, 25.0);
        assert!(cell.is_some(), "center cell should exist in global stock");
        let (r, c) = cell.unwrap();
        let ray = cp1.z_grid.ray(r, c);
        assert_eq!(
            ray.len(),
            1,
            "after top+bottom cuts: one segment remaining, got {}",
            ray.len()
        );
        assert!(
            (ray[0].enter - 5.0).abs() < 2.0,
            "bottom of remaining material near Z=5, got {}",
            ray[0].enter
        );
        assert!(
            (ray[0].exit - 15.0).abs() < 2.0,
            "top of remaining material near Z=15, got {}",
            ray[0].exit
        );

        // Render composite PNG for visual verification
        let pixels = crate::export::fingerprint::render_stock_composite(cp1, 600, 400);
        assert!(
            pixels.len() == 600 * 400 * 4,
            "composite PNG has expected pixel count"
        );
    }

    /// F.4 — the `FromRemainingStock` regeneration catch-22: a group with
    /// one generated entry (A) and a phantom slot for a not-yet-generated
    /// toolpath (B) at the tail position (`k == toolpaths.len()`) must
    /// populate `prior_stocks` for BOTH ids — A's own pre-carve snapshot
    /// (existing behavior, unaffected) and B's phantom snapshot taken
    /// after A has carved. Before this feature, B — never present in a
    /// `SimGroupEntry` because it was never generated — could never
    /// receive a `prior_stocks` entry at all, so a `FromRemainingStock`
    /// op could never regenerate after a fresh project load.
    #[test]
    fn phantom_prior_stock_populates_pending_op_snapshot() {
        let mut req = simple_request();
        let generated_id = req.groups[0].toolpaths[0].id;
        let phantom_id = ToolpathId::from_raw(2);
        req.groups[0].phantom_prior_stock = Some((1, phantom_id));

        let cancel = AtomicBool::new(false);
        let result = run_simulation(
            &req,
            crate::budget::estimate::Admission::unbudgeted(),
            &cancel,
        )
        .unwrap();

        let a_stock = result
            .prior_stocks
            .get(&generated_id)
            .expect("A's own pre-carve snapshot must still be present");
        let b_stock = result
            .prior_stocks
            .get(&phantom_id)
            .expect("B's phantom post-A snapshot must be present");

        // A's move (rapid to (0,0,10), feed to (10,0,-1)) carves under its
        // path; sample a cell on that path and confirm the phantom (taken
        // after A carved) differs from A's own pre-carve snapshot.
        let (r, c) = a_stock
            .z_grid
            .world_to_cell(5.0, 0.0)
            .expect("sample cell should exist in the stock grid");
        let pre_a_ray = a_stock.z_grid.ray(r, c);
        let post_a_ray = b_stock.z_grid.ray(r, c);
        assert_ne!(
            pre_a_ray, post_a_ray,
            "phantom snapshot should reflect A's carve; A's own snapshot must not"
        );
    }
}

/// P4: `ModelZQuery::z_range` gives the result of the radius-0
/// `SpatialIndex::query` path, bit for bit, for every class of point.
#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod model_z_query_tests {
    use super::*;

    /// The pre-P4 `query_model_z_range`, verbatim in effect.
    fn reference(index: &SpatialIndex, mesh: &TriangleMesh, x: f64, y: f64) -> Option<(f64, f64)> {
        fold_model_z_range(mesh, &index.query(x, y, 0.0), x, y)
    }

    fn bits(r: Option<(f64, f64)>) -> Option<(u64, u64)> {
        r.map(|(a, b)| (a.to_bits(), b.to_bits()))
    }

    /// A height field over `[x0, x1] x [y0, y1]`.
    fn field(x0: f64, x1: f64, y0: f64, y1: f64, nx: usize, ny: usize) -> TriangleMesh {
        let mut v = Vec::new();
        for j in 0..=ny {
            for i in 0..=nx {
                let x = x0 + (x1 - x0) * i as f64 / nx as f64;
                let y = y0 + (y1 - y0) * j as f64 / ny as f64;
                v.push(P3::new(x, y, 3.0 + (x * 0.7).sin() * (y * 0.3).cos()));
            }
        }
        let at = |i: usize, j: usize| u32::try_from(j * (nx + 1) + i).unwrap();
        let mut t = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                t.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                t.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        TriangleMesh::from_raw(v, t)
    }

    /// The points of every class: a lattice past each side of the grid,
    /// the exact cell edges, the exact max edge of the grid, the mesh box
    /// edges and their float neighbours, points in the tolerance band
    /// just outside the low edges, and the non-finite values.
    fn probe_points(index: &SpatialIndex, mesh: &TriangleMesh) -> Vec<(f64, f64)> {
        let (ox, oy) = (mesh.bbox.min.x, mesh.bbox.min.y);
        let cs = index.cell_size();
        let max_x = ox + cs * index.cell_count_x() as f64;
        let max_y = oy + cs * index.cell_count_y() as f64;
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let n = 60;
        for k in 0..=n {
            let f = -0.3 + 1.6 * k as f64 / n as f64;
            xs.push(ox - 3.0 * cs + f * (max_x - ox + 6.0 * cs));
            ys.push(oy - 3.0 * cs + f * (max_y - oy + 6.0 * cs));
        }
        for k in 0..=index.cell_count_x() {
            xs.push(ox + cs * k as f64);
        }
        for k in 0..=index.cell_count_y() {
            ys.push(oy + cs * k as f64);
        }
        for v in [mesh.bbox.min.x, mesh.bbox.max.x, max_x] {
            xs.extend([v, v.next_down(), v.next_up(), v - 1e-12, v - 1e-9, v - 1e-6]);
        }
        for v in [mesh.bbox.min.y, mesh.bbox.max.y, max_y] {
            ys.extend([v, v.next_down(), v.next_up(), v - 1e-12, v - 1e-9, v - 1e-6]);
        }
        for v in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -0.0,
            -1e300,
            1e300,
        ] {
            xs.push(v);
            ys.push(v);
        }
        let mut pts = Vec::new();
        for &x in &xs {
            for &y in &ys {
                pts.push((x, y));
            }
        }
        pts
    }

    fn assert_identical(mesh: &TriangleMesh) -> (usize, usize) {
        let index = SpatialIndex::build_auto(mesh);
        let query = ModelZQuery::new(&index, mesh);
        let mut hits = 0;
        let pts = probe_points(&index, mesh);
        for &(x, y) in &pts {
            let want = reference(&index, mesh, x, y);
            let got = query.z_range(x, y);
            assert_eq!(bits(got), bits(want), "differs at ({x:e}, {y:e})");
            hits += usize::from(want.is_some());
        }
        (pts.len(), hits)
    }

    #[test]
    fn an_offset_height_field_reads_the_same_everywhere_p4() {
        let mesh = field(6.0, 32.0, 5.0, 22.0, 27, 18);
        let (n, hits) = assert_identical(&mesh);
        assert!(hits > n / 10, "too few hits: {hits} of {n}");
    }

    #[test]
    fn a_mesh_at_negative_coordinates_reads_the_same_everywhere_p4() {
        let mesh = field(-40.0, -3.0, -17.5, 9.25, 13, 31);
        let (n, hits) = assert_identical(&mesh);
        assert!(hits > n / 10, "too few hits: {hits} of {n}");
    }

    /// A point left of the grid inside the tolerance band is accepted by
    /// the predicate. The reference reads it through the row band, and the
    /// new path must read it too: this is the class that the reach box
    /// must not exclude.
    #[test]
    fn a_point_in_the_tolerance_band_left_of_the_grid_still_hits_p4() {
        let mesh = field(0.0, 10.0, 0.0, 10.0, 10, 10);
        let index = SpatialIndex::build_auto(&mesh);
        let query = ModelZQuery::new(&index, &mesh);
        let (x, y) = (-1e-12, 4.3);
        assert!(
            index.cell_triangles_at(x, y).is_empty(),
            "the point is on the grid"
        );
        let want = reference(&index, &mesh, x, y);
        assert!(
            want.is_some(),
            "the tolerance band does not accept the point"
        );
        assert_eq!(bits(query.z_range(x, y)), bits(want));
        // Below the grid and in the corner, too.
        for (x, y) in [(4.3, -1e-12), (-1e-12, -1e-12)] {
            let want = reference(&index, &mesh, x, y);
            assert!(
                want.is_some(),
                "the tolerance band does not accept ({x}, {y})"
            );
            assert_eq!(bits(query.z_range(x, y)), bits(want));
        }
    }

    /// Slivers, a degenerate triangle and a NaN triangle at the low edges.
    /// They go to `ill` or are left out, and the result stays the same.
    #[test]
    fn slivers_and_bad_triangles_read_the_same_everywhere_p4() {
        let mut mesh = field(2.0, 12.0, 1.0, 9.0, 5, 4);
        let mut v = mesh.vertices.clone();
        let mut t = mesh.triangles.clone();
        let base = u32::try_from(v.len()).unwrap();
        // A needle along the left edge, a near-collinear sliver along the
        // bottom edge, an exactly collinear triangle, and a NaN vertex.
        v.extend([
            P3::new(2.0, 1.0, 4.0),
            P3::new(2.0 + 1e-9, 9.0, 4.0),
            P3::new(2.0, 9.0, 4.5),
            P3::new(2.0, 1.0, 1.0),
            P3::new(12.0, 1.0 + 1e-13, 1.0),
            P3::new(7.0, 1.0, 1.5),
            P3::new(3.0, 3.0, 2.0),
            P3::new(4.0, 4.0, 2.0),
            P3::new(5.0, 5.0, 2.0),
            P3::new(f64::NAN, 2.0, 2.0),
        ]);
        t.extend([
            [base, base + 1, base + 2],
            [base + 3, base + 4, base + 5],
            [base + 6, base + 7, base + 8],
            [base, base + 9, base + 2],
        ]);
        mesh = TriangleMesh::from_raw(v, t);
        // `mesh::tests` checks that these triangles go to `ill`.
        assert_identical(&mesh);
    }
}
