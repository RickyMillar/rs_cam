//! Compute and mutation methods on [`ProjectSession`].

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use tracing::instrument;

use crate::compute::operation_configs::ClearingStrategy;
use crate::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, SimulationRequest, run_simulation,
};
use crate::compute::tool_config::ToolConfig;
use crate::geo::BoundingBox3;
use crate::ids::ToolpathId;
use crate::mesh::TriangleMesh;
use crate::tool::MillingCutter;
use crate::trace::debug_trace::{DebugSpanKind, ToolpathDebugRecorder};
use crate::trace::semantic_trace::{ToolpathSemanticKind, ToolpathSemanticRecorder, enrich_traces};

// `SetupEvalContext`, `SimulationResult`, `ToolpathConfig` and `multitool`
// are imported for the children: a moved body still writes
// `super::ToolpathConfig`, and from a child `super` is this module.
use super::{
    AdoptResultArgs, Command, GenerateToolpathArgs, Job, JobHandle, ProjectSession, SessionError,
    SetupEvalContext, SimulationOptions, SimulationResult, ToolpathComputeResult, ToolpathConfig,
    multitool,
};

mod clip_entry;
mod diagnostics;
mod export;
mod feed_opt;
mod generation;
mod max_depth;
mod measured;
mod params;
mod simulation;
mod simulation_preflight;
mod slot_rows;
mod toolpath_diagnostics;

pub use diagnostics::{HolderCollisionSweepRow, TriageSessionKey};
pub use export::ExportScope;
pub use generation::{BoundaryCollapse, LargerRestConsumer, RestBoundaryRefusal};
pub(crate) use params::strip_outer_quotes;
pub use simulation::PlanCarveReport;

/// Fully-owned, per-generation inputs resolved from session state by
/// [`ProjectSession::resolve_generation_inputs`]. Owning everything (mesh /
/// polygons via `Arc`, an owned [`SpatialIndex`](crate::mesh::SpatialIndex))
/// lets a caller generate one *or many* toolpaths off a single resolution
/// without re-deriving any frame-sensitive value: a
/// [`GenerateToolpathHandle`] owns one; the strategy advisor reuses it
/// across candidate strategies (only the `operation`'s clearing strategy
/// varies per candidate).
///
/// WP11a publishes the type so another crate names it. The fields stay
/// private and the type derives no `Default`, so a caller outside this module
/// builds no value of it. One public function produces it:
/// [`ProjectSession::resolve_generation_inputs`]. A second assembly of the
/// same inputs is therefore unnameable, which is the point of the publication
/// (`planning/arch_consolidation_2026-09-09/IMPLEMENTATION_PLAN.md` §1).
/// The sentry is `tests/resolved_gen_inputs_has_one_producer.rs`.
pub struct ResolvedGenInputs {
    tool: ToolConfig,
    mesh: Option<Arc<TriangleMesh>>,
    /// Geometry selection (P2.3b): the op's own selection
    /// (`OperationConfig::selection`) and its picked faces, resolved against
    /// the items of the models and moved into the emission frame. The
    /// prologue runs `selection::view` over it
    /// (`ExecutionContext::selection`).
    selection: crate::selection::ResolvedSelection<crate::selection::SetupFrame>,
    keep_out_footprints: Vec<crate::polygon::Polygon2>,
    /// K1: the setup's obstacles, in the emission frame. Every op reads
    /// them; the boundary does not gate them.
    obstacles: Arc<crate::compute::obstacle::ObstacleSet>,
    /// K1: [`Self::obstacles`] for this generation's tool.
    obstacle_view: Arc<crate::compute::obstacle::ObstacleToolView>,
    boundary_config: crate::compute::config::BoundaryConfig,
    emission_stock_bbox: BoundingBox3,
    heights: crate::compute::config::ResolvedHeights,
    tool_def: crate::tool::ToolDefinition,
    /// G8: shared with the per-mesh memo in [`crate::maps::geom_cache`] rather than
    /// owned, so repeated toolpath resolution over one model reuses one grid.
    ///
    /// WP11b: a [`LazyIndex`](crate::maps::geom_cache::LazyIndex), not a built
    /// index. [`ProjectSession::start`] runs on the GUI frame loop and the
    /// grid build over a 661 k-triangle terrain is the most expensive step
    /// generation makes, so the build waits for
    /// [`force`](crate::maps::geom_cache::LazyIndex::force) on the worker thread.
    /// Read it through [`Self::spatial_index`], never by hand.
    spatial_index: Option<Arc<crate::maps::geom_cache::LazyIndex>>,
    cutting_levels: Vec<f64>,
    /// R1 (pencil): the resolved real reference tool config when the Pencil op's
    /// `reference_tool_id` names a library tool. Resolved here (the context has
    /// no tool list).
    reference_tool_cfg: Option<ToolConfig>,
    operation: crate::compute::OperationConfig,
    /// W6.5 (C7): the stock alignment pins, stock-relative. The Alignment
    /// Pin Drill reads the pins of its diameter through
    /// `ExecutionContext::alignment_pins`; no config copy carries them.
    alignment_pins: Vec<crate::compute::alignment_pins::AlignmentPin>,
    pre_boundary: Option<crate::polygon::Polygon2>,
    /// P2.3: the per-region processed polygon set for a `DerivedRestRegions`
    /// boundary — the same set [`ProjectSession::apply_boundary_clip_multi`]
    /// re-derives for its post-generation clip (user offset applied, but
    /// NOT yet tool-radius inset, and G-KEEPOUT: no keep-out removed; the
    /// territory resolver and the clip remove them after the offsets).
    /// Resolved once here alongside `pre_boundary`'s union attempt and shared with the
    /// mesh-finish family's pre-clip via `TerritoryInputs::regions`
    /// — never re-derived just for this field. `PlannedTierRegions` and
    /// `Selection` fill it the same way. `None` for every other
    /// boundary source (or when the boundary is disabled).
    pre_boundary_regions: Option<Vec<crate::polygon::Polygon2>>,
    /// D50: with an enabled `DerivedRestRegions` boundary, the source op's
    /// `Produced::rest_regions_top_z`; it reaches the planner through
    /// `ExecutionContext::rest_top_z`. `None` for every other boundary.
    rest_top_z: Option<f64>,
    /// W2 (D69 §3): on an op that cuts the remaining stock, the smallest
    /// axial step of the earlier roughing ops of the setup; it reaches the
    /// helical Waterline through `ExecutionContext::rest_axial_step_mm`.
    rest_axial_step_mm: Option<f64>,
    /// W4 (D69 §4): for a Waterline, what the job holds the part with at the
    /// end of a through cut; it reaches the generator through
    /// `ExecutionContext::through_cut_hold`.
    through_cut_hold: Option<crate::compute::toolpath_stats::ThroughCutHold>,
    /// K6 (UX-1c, decision E1): the buried face of a one-depth op on fresh
    /// stock (`ToolpathHeights::buried_face_refusal`). The job records it
    /// (`GenerationFindings::buried_face`); generation goes ahead.
    buried_face: Option<crate::compute::execute::BuriedFaceRefusal>,
    /// The setup's local<->global transform, hoisted off the
    /// `SetupEvalContext` alongside `emission_stock_bbox` above because
    /// `generate_toolpath` needs it and the context is scoped to this
    /// resolver. `None` == identity setup == no-op. The generator reads it
    /// for the Z flip only (`ExecutionContext::z_flipped`, W6.5): the drill
    /// holes are selection items and take the frame door with the rest of
    /// the selection (geometry selection P2.3c).
    setup_transform: Option<crate::compute::transform::SetupTransformInfo>,
}

impl ResolvedGenInputs {
    /// The resolved selection that the prologue of this generation receives,
    /// in the emission frame (geometry selection P4.4). A sentry reads it to
    /// prove that the `selection_status` item states name the items that
    /// generation cuts.
    pub fn selection(&self) -> &crate::selection::ResolvedSelection<crate::selection::SetupFrame> {
        &self.selection
    }

    /// G-BOUNDARYPHANTOM: the containment polygons the post-generation
    /// boundary clip will clip to, from the same processed source the clip
    /// processes (`apply_boundary_clip_multi` for a region set,
    /// `apply_boundary_clip` for one polygon), the same tool radius and the
    /// same keep-outs, through the same rule
    /// ([`crate::geometry::boundary::machinable_area`], G-KEEPOUT).
    /// `None` with the boundary off, or when no source resolved here.
    ///
    /// An offset that fails yields no polygon for that region; the clip
    /// refuses the generation on the same failure.
    ///
    /// K3: the territory resolver (`compute::execute::territory`) also
    /// removes the cutter band footprints of the obstacles, for every op.
    fn boundary_centre(&self) -> Option<Vec<crate::polygon::Polygon2>> {
        if !self.boundary_config.enabled {
            return None;
        }
        let sources: Vec<crate::polygon::Polygon2> = match &self.pre_boundary_regions {
            Some(regions) => regions.clone(),
            None => self.pre_boundary.iter().cloned().collect(),
        };
        if sources.is_empty() {
            return None;
        }
        let (set, _) = crate::geometry::boundary::machinable_area(
            &sources,
            generation::tool_containment(self.boundary_config.containment),
            self.tool_def.diameter() / 2.0,
            &self.keep_out_footprints,
        );
        (!set.is_empty()).then_some(set)
    }

    /// The spatial index over this generation's mesh, built on first read.
    ///
    /// The bundle stores a [`LazyIndex`](crate::maps::geom_cache::LazyIndex), so
    /// this is where the grid build happens. Call it off the frame loop.
    /// `None` means the operation has no mesh.
    fn spatial_index(&self) -> Option<&crate::mesh::SpatialIndex> {
        self.spatial_index
            .as_ref()
            .map(|lazy| lazy.force().as_ref())
    }
}

/// The session reads the generation TAIL makes, captured at submit time.
///
/// Step (i) of a `Job` holds `&mut ProjectSession`. Step (ii) holds no
/// session at all. Every read the tail of a generation used to make off
/// `self` therefore moves here, and [`execute_job`] reads it from the
/// handle.
///
/// The fields stay private and the type derives no `Default`, so a
/// caller outside this module builds no value of it — the rule
/// [`ResolvedGenInputs`] carries, for the same reason.
///
/// **[`ResolvedGenInputs`] does not grow to hold these.** That bundle is
/// the executor's input set, and WP11b narrows the executor onto it. A
/// recorder label, a dressup configuration and a post-clip region set
/// are not executor inputs.
///
/// `op_label`, `entry_probe_leave`, `feed_rate`, `plunge_rate` and
/// `transform_capabilities` come from `ToolpathConfig::operation`. Since
/// W6.5 no session code patches the operation, so [`ResolvedGenInputs`]
/// holds the same value.
///
/// `Clone`: the fresh twin of a rest generation reads a copy with
/// `StockSource::Fresh` ([`fresh_twin_cycle_time`]).
#[derive(Clone)]
pub struct GenContext {
    /// `ToolpathConfig::name`. The recorder labels and the
    /// empty-generation refusal name the toolpath the operator sees.
    toolpath_name: String,
    /// The RAW operation's label.
    op_label: &'static str,
    /// `ToolpathConfig::stock_source`. It gates the machined-stock seed.
    stock_source: crate::session::StockSource,
    /// `ToolpathConfig::dressups`.
    dressups: crate::compute::config::DressupConfig,
    /// `ToolpathConfig::rest_analysis`.
    rest_analysis: crate::compute::config::RestAnalysisConfig,
    /// `ToolpathConfig::debug_options`.
    ///
    /// WP11b: the generation door used to reach past the command surface
    /// and write this flag through `toolpath_configs_mut()` (§16 ruling 7).
    /// It is a `Command` row now, `SetToolpathDebugOptions`, so the flag
    /// arrives here the way every other dial does — off the config the
    /// submit step reads.
    ///
    /// It gates the per-dressup ITEM contexts, which are what make a
    /// recorded trace expensive. The recorders themselves stay
    /// unconditional, because the CLI reads both traces off every result.
    debug_options: crate::trace::debug_trace::ToolpathDebugOptions,
    /// The RAW operation's entry-probe stock-to-leave. `None` names a
    /// prism operation, which gets no surface probe (G-RAMPTERRAIN).
    entry_probe_leave: Option<f64>,
    /// The RAW operation's cutting feed, in mm/min.
    feed_rate: f64,
    /// The RAW operation's plunge rate, in mm/min.
    plunge_rate: f64,
    /// The RAW operation's helix and ramp entry feed through material, in
    /// mm/min. `None` uses the plunge feed.
    ramp_feed_rate: Option<f64>,
    /// The RAW operation's transform capabilities.
    transform_capabilities: crate::compute::catalog::OperationTransformCapabilities,
    /// K4 (feeds contract P3): the entry contract of the operation's
    /// registry row. The dressup pipeline and the entry records read it.
    entry_contract: crate::compute::catalog::EntryContract,
    /// The RAW operation's XY territory rule. D2: the boundary clip of
    /// `clip_and_split_entries` reads `session_clip_applies`.
    territory_xy: crate::compute::catalog::TerritoryXy,
    /// The simulated machined-stock snapshot this toolpath's id names,
    /// read by `current_prior_snapshot` (the simulation's `prior_stocks`,
    /// else a plan stock, P2).
    ///
    /// B19: the capture reads `StockSource::reads_machined_stock`, so a
    /// `Fresh` operation always holds `None` here. Every stage that reads
    /// the machined stock reads this one field: the generator seed, the
    /// entry-descent split, the entry replay, the air-cut filter and the
    /// result stamp. `None` means no machined stock at all.
    prior_stock: Option<Arc<crate::dexel_stock::TriDexelStock>>,
    /// G-RESTRES: how `prior_stock` was made, for a `FromRemainingStock`
    /// operation. The result records it, and the session compares it with
    /// the project after every command. `None` for a `Fresh` operation.
    source_stock: Option<crate::compute::source_stock::SourceStock>,
    /// The machine envelope the pencil family's emit-time link decision
    /// costs candidates against, built from `self.machine`.
    link_kinematics: Option<crate::machine::kinematics::LinkKinematics>,
    /// P20e: THE cutting ceiling of this op
    /// (`MachineProfile::op_cutting_ceiling(dressups.feed_max_rate)`); the
    /// feed optimiser caps at it.
    op_cutting_ceiling: crate::machine::CuttingCeilingMmMin,
    /// `self.stock.material`. The drill gates read the workpiece's own
    /// hardness (F-016).
    material: crate::material::Material,
    /// The RAW region set the POST-generation boundary clip walks, for
    /// the three sources that resolve to a set of disjoint regions
    /// (`PlannedTierRegions`, `DerivedRestRegions`, `Selection`).
    ///
    /// `None` means the boundary is disabled or names another source,
    /// and the single-polygon clip answers instead. It never means "the
    /// set was empty": an empty resolution is `Some` of an empty list.
    ///
    /// This is NOT [`ResolvedGenInputs`]'s `pre_boundary_regions`, which
    /// is the PROCESSED set — the user offset applied (G-KEEPOUT: no
    /// keep-out in it). The clip processes the raw set itself.
    post_clip_regions: Option<Arc<Vec<crate::polygon::Polygon2>>>,
    /// K8: `ToolpathConfig::id`. The lineage names the generation
    /// findings of this toolpath.
    toolpath_id: crate::ids::ToolpathId,
    /// K8: `ToolpathConfig::feeds_provenance`, the persisted stamps that
    /// the lineage reads (no Suggest run, ruling Q5).
    feeds_provenance: crate::feeds::FeedsProvenance,
}

impl GenContext {
    /// The machined stock the GENERATOR is seeded with.
    ///
    /// B19: the same predicate as the capture of [`Self::prior_stock`]
    /// (`StockSource::reads_machined_stock`), so the generator and the
    /// dressups cannot read two different stocks. A `Fresh` operation
    /// starts from the board whatever snapshot the simulation left.
    fn generator_seed_stock(&self) -> Option<&crate::dexel_stock::TriDexelStock> {
        self.prior_stock
            .as_deref()
            .filter(|_| self.stock_source.reads_machined_stock())
    }
}

/// What [`ProjectSession::start`] captured for one `generate_toolpath`
/// job.
///
/// The handle is the whole input of step (ii). It owns its inputs, so
/// [`execute_job`] reads no session and runs off the frame loop.
///
/// `index` and `revision` are public because step (iii) needs both and
/// they carry no invariant. `inputs` and `context` stay private, so no
/// caller outside this module builds a handle: a handle is the evidence
/// of one submit.
pub struct GenerateToolpathHandle {
    /// The index of the toolpath this job generates.
    pub index: usize,
    /// The generation-input revision step (i) read, AFTER it dropped the
    /// cached result.
    ///
    /// Step (iii) hands it back through
    /// [`AdoptResultArgs`](super::AdoptResultArgs). An edit between the
    /// two steps moves the toolpath's revision, and the adopt then
    /// refuses with
    /// [`SessionError::StaleCompletion`](super::SessionError::StaleCompletion).
    pub revision: u64,
    /// Every per-generation input, resolved once by
    /// [`ProjectSession::resolve_generation_inputs`].
    inputs: ResolvedGenInputs,
    /// Every session read the generation tail makes.
    context: GenContext,
}

impl GenerateToolpathHandle {
    /// The toolpath's debug options, as the submit step read them.
    ///
    /// A caller that writes a trace artifact of its own reads this to know
    /// whether the operator asked for one.
    #[must_use]
    pub fn debug_options(&self) -> crate::trace::debug_trace::ToolpathDebugOptions {
        self.context.debug_options
    }

    /// The operation's registry label.
    #[must_use]
    pub fn op_label(&self) -> &'static str {
        self.context.op_label
    }

    /// The toolpath's name, as the submit step read it.
    #[must_use]
    pub fn toolpath_name(&self) -> &str {
        &self.context.toolpath_name
    }

    /// A one-line summary of the cutter this job runs.
    #[must_use]
    pub fn tool_summary(&self) -> String {
        self.inputs.tool.summary()
    }

    /// The inputs of this job, as JSON, for a debug trace artifact.
    ///
    /// The bundle's fields are private, so a caller outside this module
    /// cannot assemble this itself — which is the point. It is a READ, not
    /// a producer: nothing here builds a [`ResolvedGenInputs`].
    ///
    /// The field set follows the GUI worker's own artifact snapshot, so an
    /// artifact written before WP11b and one written after name the same
    /// things.
    #[must_use]
    pub fn request_snapshot(&self) -> serde_json::Value {
        let bbox = &self.inputs.emission_stock_bbox;
        let heights = &self.inputs.heights;
        serde_json::json!({
            "toolpath_name": self.context.toolpath_name,
            "operation": &self.inputs.operation,
            "operation_label": self.context.op_label,
            "dressups": &self.context.dressups,
            "stock_source": &self.context.stock_source,
            "tool": &self.inputs.tool,
            "heights": {
                "clearance_z": heights.clearance_z,
                "retract_z": heights.retract_z,
                "feed_z": heights.feed_z,
                "top_z": heights.top_z,
                "bottom_z": heights.bottom_z,
                "depth_base_z": heights.depth_base_z,
            },
            "stock_bbox": {
                "min": { "x": bbox.min.x, "y": bbox.min.y, "z": bbox.min.z },
                "max": { "x": bbox.max.x, "y": bbox.max.y, "z": bbox.max.z },
            },
            "boundary_enabled": self.inputs.boundary_config.enabled,
            "boundary_containment": format!("{:?}", self.inputs.boundary_config.containment),
            "keep_out_count": self.inputs.keep_out_footprints.len(),
            "debug_options": &self.context.debug_options,
        })
    }
}

/// What one generation reports about itself while it runs.
///
/// [`execute_job`] holds no session, so every surface a generation used to
/// write to from inside the GUI worker arrives here instead. Each field is
/// optional and each default is "report nothing", so the CLI and the core
/// session pass [`GenObserver::none()`] and pay for nothing.
///
/// WP11b, `IMPLEMENTATION_PLAN.md` §22 ruling 1. Two deviations from that
/// ruling's list, both deliberate:
///
/// * the **debug-options gate** is read off the handle
///   ([`GenerateToolpathHandle::debug_options`]) rather than set here,
///   because the flag belongs to the toolpath's config and WP4 gave it a
///   `Command` row. A caller that wants the GUI's behaviour copies it in
///   with [`Self::with_debug_options`].
/// * the **artifact path** stays with the caller. Writing the file inside
///   core would need a slot on
///   [`ToolpathComputeResult`](super::ToolpathComputeResult) to hand the
///   path back, and that type is constructed in about twenty places.
///   [`GenerateToolpathHandle::request_snapshot`] gives the caller what it
///   needs to write the same artifact itself.
pub struct GenObserver<'a> {
    /// Whether the per-dressup ITEM contexts are recorded.
    debug_options: crate::trace::debug_trace::ToolpathDebugOptions,
    /// Where the generation publishes the stage it is in. The GUI lane's
    /// `generation_status` reads the string this writes.
    phase_sink: Option<Arc<dyn crate::trace::debug_trace::ToolpathPhaseSink>>,
    /// The debug span the generator records into. Filled by [`execute_job`]
    /// for the nested call; `None` on a bare observer.
    debug_ctx: Option<&'a crate::trace::debug_trace::ToolpathDebugContext>,
    /// The semantic item the generator records into. Filled by
    /// [`execute_job`] for the nested call; `None` on a bare observer.
    semantic_ctx: Option<&'a crate::trace::semantic_trace::ToolpathSemanticContext>,
}

impl GenObserver<'static> {
    /// Report nothing. The core session and the CLI pass this.
    #[must_use]
    pub fn none() -> Self {
        Self {
            debug_options: crate::trace::debug_trace::ToolpathDebugOptions::default(),
            phase_sink: None,
            debug_ctx: None,
            semantic_ctx: None,
        }
    }
}

impl<'a> GenObserver<'a> {
    /// Record the per-dressup items when `options.enabled`.
    #[must_use]
    pub fn with_debug_options(
        mut self,
        options: crate::trace::debug_trace::ToolpathDebugOptions,
    ) -> Self {
        self.debug_options = options;
        self
    }

    /// Publish the stage of the generation to `sink`.
    #[must_use]
    pub fn with_phase_sink(
        mut self,
        sink: Arc<dyn crate::trace::debug_trace::ToolpathPhaseSink>,
    ) -> Self {
        self.phase_sink = Some(sink);
        self
    }

    /// The same observer, bound to one generation's trace contexts.
    ///
    /// [`execute_job`] owns the recorders, so it is the only caller.
    fn bound<'b>(
        &self,
        debug: &'b crate::trace::debug_trace::ToolpathDebugContext,
        semantic: &'b crate::trace::semantic_trace::ToolpathSemanticContext,
    ) -> GenObserver<'b> {
        GenObserver {
            debug_options: self.debug_options,
            phase_sink: self.phase_sink.as_ref().map(Arc::clone),
            debug_ctx: Some(debug),
            semantic_ctx: Some(semantic),
        }
    }

    /// Name the stage the generation is in.
    fn set_phase(&self, phase: &str) {
        if let Some(sink) = self.phase_sink.as_ref() {
            sink.set_phase(Some(phase.to_owned()));
        }
    }

    /// Report that no stage is running.
    fn clear_phase(&self) {
        if let Some(sink) = self.phase_sink.as_ref() {
            sink.set_phase(None);
        }
    }

    /// Whether the dressup pipeline records one ITEM per dressup.
    ///
    /// This is the cost the operator opts into. The recorders run either
    /// way; what the flag buys is a per-dressup entry under them.
    fn records_dressup_items(&self) -> bool {
        self.debug_options.enabled
    }

    /// The debug span the generator records into.
    fn debug_ctx(&self) -> Option<&'a crate::trace::debug_trace::ToolpathDebugContext> {
        self.debug_ctx
    }

    /// The semantic item the generator records into.
    fn semantic_ctx(&self) -> Option<&'a crate::trace::semantic_trace::ToolpathSemanticContext> {
        self.semantic_ctx
    }
}

/// Generate one toolpath from a handle — step (ii) of the
/// `generate_toolpath` job.
///
/// **This function holds no session.** It is a free function over
/// `&`[`GenerateToolpathHandle`], so it coerces to a plain `fn` pointer
/// and cannot capture a `&mut ProjectSession`. That is what lets a
/// caller run it off the frame loop while the session stays usable. The
/// sentry `tests/job_three_steps_equal_generate_toolpath.rs` pins the
/// coercion.
///
/// The function runs the generator, the dressups, the boundary clip, the
/// entry-descent split, the feed stages and the empty-generation gate — the tail
/// [`ProjectSession::generate_toolpath`] used to run inline. It writes
/// nothing: the answer goes back to the session through step (iii),
/// `apply(Command::AdoptResult { .. })`.
///
/// SES-04: the body calls [`JobPhases::run_stages`] (the operation label,
/// `Apply dressups`, `Clip to boundary`, `Optimize feeds`) and then
/// `finish` (`Compute stats`), the phases the observer already names. Only the recorder lifecycle
/// and the refusal doors stay here, because each of them chooses what to
/// do with the two traces.
///
/// `cancel` reaches the generator, which polls it between levels.
///
/// `observer` names the surfaces this generation reports to — the phase
/// string the GUI lane shows, and whether the dressups record one item
/// each. A caller with no such surface passes [`GenObserver::none()`].
///
/// F054: a generator that stops on the flag reports
/// [`SessionError::Operation`] with
/// [`OperationError::Cancelled`](crate::compute::execute::OperationError::Cancelled).
/// A caller matches that variant, never the message. A stop that comes
/// after the last flag read can still return `Ok` or another error, so a
/// caller that owns the flag also reads the flag (G-REGEN-RACE).
pub fn execute_job(
    handle: &GenerateToolpathHandle,
    observer: &GenObserver<'_>,
    cancel: &AtomicBool,
) -> Result<ToolpathComputeResult, SessionError> {
    let context = &handle.context;

    // Create recorders. Unconditional, whatever `debug_options` says: the
    // CLI reads both traces off every result, and the cost the operator
    // opts into is the per-dressup ITEM set below, not the recorder.
    let debug_recorder =
        ToolpathDebugRecorder::new(context.toolpath_name.clone(), context.op_label);
    let semantic_recorder =
        ToolpathSemanticRecorder::new(context.toolpath_name.clone(), context.op_label);
    let debug_root = debug_recorder.root_context();
    let semantic_root = semantic_recorder.root_context();

    let phases = JobPhases {
        inputs: &handle.inputs,
        context,
        observer,
        // Rest machining: when this toolpath cuts the stock previous ops
        // left (`StockSource::FromRemainingStock`), seed generation with the
        // per-op simulated snapshot so adaptive3d clears only the leftover.
        // The same snapshot is reused for the entry-descent split and the
        // empty gate below. The "snapshot present" precondition was enforced
        // by the submit step (a FromRemainingStock op with no snapshot
        // already returned an error), so here it is guaranteed `Some` —
        // never a fresh-stock fallback.
        gen_initial_stock: context.generator_seed_stock(),
        debug_root: &debug_root,
        semantic_root: &semantic_root,
    };

    let (annotated, mut findings) = match phases.run_stages(cancel, &semantic_recorder) {
        Ok(staged) => staged,
        Err(e) => {
            let _ = debug_recorder.finish();
            let _ = semantic_recorder.finish();
            observer.clear_phase();
            return Err(e);
        }
    };
    // UX-7b (SAFETY): the model gouge guard reads the moves the machine
    // runs, so it runs after every stage. It is not in `run_stages`: the
    // fresh twin of a rest op needs only a cycle time.
    if let Err(e) = phases.guard_model_gouge(&annotated, &mut findings, cancel) {
        let _ = debug_recorder.finish();
        let _ = semantic_recorder.finish();
        observer.clear_phase();
        return Err(e);
    }
    // K5 (feeds contract P7): the physical rules read the moves the
    // machine runs, so the stage runs after every stage, beside the gouge
    // guard. It needs no mesh. Every outcome is a warning (ruling Q6).
    // Check 1 (2026-11-24): the drill-op view is built once, here, so the
    // reach rules measure each hole and the result stores the same holes.
    let (drill_op, drill_hole_depths) = phases.drill_op(&findings).unzip();
    phases.guard_feasibility(
        &annotated,
        drill_op.as_ref().map_or(&[], |op| op.holes.as_slice()),
        drill_hole_depths.as_deref().unwrap_or_default(),
        &mut findings,
    );

    // Operator ruling 2026-10-15: a rest operation keeps its planned cycle
    // time for the on-demand comparison with its fresh twin. One
    // integrator pass; the twin itself is generated only on request.
    let planned_cycle_time_s = (context.stock_source
        == crate::session::StockSource::FromRemainingStock)
        .then_some(context.link_kinematics.as_ref())
        .flatten()
        .map(|link| {
            crate::machine::kinematics::compute_cycle_time(
                &annotated.toolpath,
                &link.kinematics,
                link.max_feed_mm_min,
                link.rapid_feed_mm_min,
            )
        });

    // `run_stages` held the channels that borrow `semantic_recorder`;
    // that borrow ended when it returned, so `finish` may consume it.
    phases.finish(
        annotated,
        drill_op,
        findings,
        debug_recorder,
        semantic_recorder,
        planned_cycle_time_s,
    )
}

/// The fresh twin of a rest generation (operator ruling 2026-10-15): the
/// cycle time (s) the same operation takes with `StockSource::Fresh`.
///
/// It runs the same stages as [`execute_job`] (`JobPhases::run_stages`) on a
/// copy of the context with `StockSource::Fresh` and no machined-stock
/// snapshot: the generator, the dressups, the clips and the feed stages, as a
/// fresh op on the board generates them. The time is the integrator the
/// simulator uses
/// (`machine::kinematics::compute_cycle_time` over
/// `MachineProfile::link_kinematics`), on the commanded feeds.
///
/// **Cost.** One more generation of the operation, so it runs only on
/// request ([`ProjectSession::compare_rest_with_fresh`]): a rest generator
/// never plans the fresh motion it leaves out.
///
/// `None` for a `Fresh` operation, a context with no machine envelope, and
/// a twin that fails, is cancelled or comes out empty. The twin's traces
/// are dropped.
pub(crate) fn fresh_twin_cycle_time(
    handle: &GenerateToolpathHandle,
    observer: &GenObserver<'_>,
    cancel: &AtomicBool,
) -> Option<f64> {
    if handle.context.stock_source != crate::session::StockSource::FromRemainingStock {
        return None;
    }
    let link = handle.context.link_kinematics.as_ref()?;
    // Fresh stock is the board: no machined-stock snapshot at all (B19,
    // the capture rule of `GenContext::prior_stock`), so the air-cut filter
    // does not drop the motion over material an earlier op removed.
    let context = GenContext {
        stock_source: crate::session::StockSource::Fresh,
        prior_stock: None,
        source_stock: None,
        ..handle.context.clone()
    };
    let debug_recorder =
        ToolpathDebugRecorder::new(context.toolpath_name.clone(), context.op_label);
    let semantic_recorder =
        ToolpathSemanticRecorder::new(context.toolpath_name.clone(), context.op_label);
    let debug_root = debug_recorder.root_context();
    let semantic_root = semantic_recorder.root_context();
    let phases = JobPhases {
        inputs: &handle.inputs,
        context: &context,
        observer,
        gen_initial_stock: context.generator_seed_stock(),
        debug_root: &debug_root,
        semantic_root: &semantic_root,
    };
    let (annotated, _) = phases.run_stages(cancel, &semantic_recorder).ok()?;
    if annotated.toolpath.moves.is_empty() {
        return None;
    }
    Some(crate::machine::kinematics::compute_cycle_time(
        &annotated.toolpath,
        &link.kinematics,
        link.max_feed_mm_min,
        link.rapid_feed_mm_min,
    ))
}

/// The per-job state the four [`execute_job`] phases share (SES-04).
///
/// It carries no output. Each phase takes the running toolpath and hands
/// it back, so the phase order is the order of the calls in
/// [`JobPhases::run_stages`] and then `finish`, and nothing else.
struct JobPhases<'a, 'o> {
    inputs: &'a ResolvedGenInputs,
    context: &'a GenContext,
    observer: &'a GenObserver<'o>,
    /// The machined-stock snapshot the generator was seeded with, or
    /// `None` on a fresh-stock pass. Three phases read it, so it is
    /// resolved once.
    gen_initial_stock: Option<&'a crate::dexel_stock::TriDexelStock>,
    debug_root: &'a crate::trace::debug_trace::ToolpathDebugContext,
    semantic_root: &'a crate::trace::semantic_trace::ToolpathSemanticContext,
}

impl JobPhases<'_, '_> {
    /// Phase 1 — run the generator and bind the two trace roots to the
    /// motion it produced.
    ///
    /// The phase string is the operation label, which is the first of the
    /// seams `execute_job`'s doc names.
    /// The stages of one generation up to `finish`, in order: the
    /// dispatch (with the generic rest analysis, `generate`), the dressups,
    /// the boundary clip and the entry split, the depth steps, the slot rows
    /// of a raster (G-ZIGZAGSLOT), then the feed
    /// stages: the feed optimisation, the entry feed rule and the axis rate
    /// cap. A feed is written after the last stage that moves, adds or
    /// removes a move (G-FEEDCLIP). The ONE call site of
    /// each stage; [`execute_job`] and [`fresh_twin_cycle_time`] both call
    /// this.
    ///
    /// C1: the index-carrying channels are built here. The session
    /// produces a semantic trace, so its recorder is registered once and
    /// every transform reconciles against it. Checkpoint C (Q2): the
    /// boundary clip can add a finding of its own, so the findings stay
    /// mutable until the join in `finish`.
    fn run_stages(
        &self,
        cancel: &AtomicBool,
        semantic_recorder: &ToolpathSemanticRecorder,
    ) -> Result<
        (
            crate::compute::execute::GeneratedToolpath,
            crate::compute::execute::GenerationFindings,
        ),
        SessionError,
    > {
        let (annotated, mut findings) = self.generate(cancel)?;
        let mut channels =
            crate::trace::transform_provenance::ReconcileSet::new(Some(semantic_recorder), None);
        let (annotated, entry) = self.apply_dressups(annotated, &mut channels);
        let annotated =
            self.clip_and_split_entries(annotated, &entry, &mut findings, &mut channels)?;
        // G-MAXDEPTH (B2b): the extra cuts of a finishing op go before the
        // finish here, after the last stage that moves a finish move and
        // before the feed stages, which then hold them too.
        let annotated = self.max_depth_steps(
            annotated,
            entry.plunge_feed(),
            &mut findings,
            cancel,
            &mut channels,
        )?;
        // G-ZIGZAGSLOT: the order of the rows is final here. The stage splits
        // a row at its slot parts, so it adds moves.
        let annotated = self.cap_slot_rows(annotated, &mut channels);
        // G-FEEDCLIP: every stage above can move, add or remove a move, and
        // no stage below does. So a feed is written from here on, and the
        // feed optimisation reads the path that the machine runs.
        let mut annotated = self.optimize_feeds(annotated, &mut channels);
        // Entry feeds in the plan (operator ruling O1 and the ramp rule):
        // the ONE generation stage of `EntryFeedRule`, on every op. A
        // descent of the plunge class runs at or below the op plunge rate,
        // and a ramp or helix entry at or below the ramp feed, whatever
        // draft feed the emitter wrote (the lap ladders, a feedopt lift).
        // It only lowers feeds; no index moves, so no channel reconciles.
        // An op with no usable plunge rate has no rule and skips the stage;
        // the modulator reports S11.
        if let Ok(rule) = crate::feeds::entry_rule::EntryFeedRule::of_op(&self.inputs.operation) {
            let _ = rule.apply(&mut annotated.toolpath);
        }
        // P20c: every machine limit on every move. The entry feed rule
        // above is the last stage that writes a feed, so the per-axis rate
        // cap runs here, once, over every fed move (the generator's, the
        // dressups', the split's and the rule's). It only lowers feeds; no
        // index moves.
        if let Some(link) = self.context.link_kinematics.as_ref() {
            let _ = crate::machine::kinematics::cap_feeds_at_axis_rates(
                &mut annotated.toolpath,
                &link.kinematics,
            );
        }
        // K4 (feeds contract P3): one record per entry, built once, after
        // the entries are final. No later stage that writes moves reads it.
        annotated.produced.entries = crate::compute::catalog::entry_records(
            &annotated.toolpath,
            self.context.entry_contract,
        );
        // G-CENTRECUT (SAFETY): the ONE check of the shared entry builders.
        // An entry that had to plunge a non-centre-cutting tool straight
        // into stock deeper than its protrusion is recorded. K6 (ruling
        // Q6): a warning (`safety.non_centre_cutting_plunge`); the job goes
        // ahead.
        if let Some(plunge) = annotated.produced.non_centre_cutting_refusal {
            findings.record(&plunge);
        }
        // K6 (UX-1c): the fresh-stock buried face, from the heights rule.
        if let Some(buried) = self.inputs.buried_face {
            findings.record(&buried);
        }
        Ok((annotated, findings))
    }

    /// The model gouge guard (UX-7b, SAFETY): measure the emitted moves
    /// against the mesh of the toolpath model, by the rule of the row
    /// (`Capabilities::model_gouge`), and record the finding. Nothing is
    /// measured (no finding) when the row is exempt, when the model has
    /// no mesh (a drawing), or when a Profile compensates in the
    /// controller: its emitted path is the contour, not the tool centre.
    ///
    /// The probe is the tool with its diameter less twice the radial
    /// tolerance of the rule (`compute::model_gouge::probe_radial_tolerance_mm`:
    /// `MODEL_GOUGE_TOL_MM`; a 3D Rough, its chord tolerance), so a tool
    /// tangent to a model wall does not read a gouge. G-ROUGHGOUGE: under
    /// `ModelGougeRule::Allowance` the probe carries the leave and the chord
    /// tolerance of the config (`OperationConfig::model_gouge_allowance`,
    /// with the merge tolerance the planner gets), and the tool shrinks by
    /// that tolerance (`model_gouge::probe_radial_tolerance_mm`, B2).
    ///
    /// # Errors
    ///
    /// [`SessionError::Operation`] with `Cancelled` when `cancel` is set;
    /// the reduced tool refusal of `session_cutter`.
    fn guard_model_gouge(
        &self,
        annotated: &crate::compute::execute::GeneratedToolpath,
        findings: &mut crate::compute::execute::GenerationFindings,
        cancel: &AtomicBool,
    ) -> Result<(), SessionError> {
        use crate::compute::catalog::{ModelGougeRule, OperationConfig};
        use crate::compute::model_gouge::{
            GougeProbe, ModelGougeAllowance, measure, probe_radial_tolerance_mm,
        };
        use crate::compute::operation_configs::CompensationType;
        let rule = self.inputs.operation.capabilities().model_gouge;
        if matches!(rule, ModelGougeRule::Exempt) {
            return Ok(());
        }
        // The one op with controller compensation emits the contour, not
        // the tool centre (`gcode::controller_compensation_for`).
        if let OperationConfig::Profile(cfg) = &self.inputs.operation
            && cfg.compensation == CompensationType::InControl
        {
            return Ok(());
        }
        let (Some(mesh), Some(index)) = (self.inputs.mesh.as_deref(), self.inputs.spatial_index())
        else {
            return Ok(());
        };
        // G-ROUGHGOUGE: the leave and the chord tolerance of a 3D Rough.
        // The merge tolerance is the one `execute_generation` gives the
        // planner (`ExecutionContext::segment_merge_tolerance`). `None` only
        // for a row that is not `Allowance` (the G-ROUGHGOUGE sentry).
        let merge_tolerance = self.context.dressups.segment_merge.map(|m| m.tolerance);
        let allowance = self
            .inputs
            .operation
            .model_gouge_allowance(merge_tolerance)
            .unwrap_or(ModelGougeAllowance::NONE);
        // The reduced tool stays inside the real one: the corner radius of
        // a bull nose (or of a flat end mill) can be the full radius, so it
        // shrinks with it (the tool check holds a corner to half the
        // diameter). B2: a 3D Rough shrinks by its chord tolerance.
        let mut reduced = self.inputs.tool.clone();
        reduced.diameter -=
            2.0 * probe_radial_tolerance_mm(rule, allowance, self.inputs.tool_def.radius());
        reduced.corner_radius = reduced.corner_radius.min(reduced.diameter / 2.0);
        reduced.corner_radius_mm = reduced.corner_radius_mm.min(reduced.diameter / 2.0);
        let reduced_tool = crate::session::session_cutter(&reduced)?;
        self.observer.set_phase("Check against the model");
        let depth_bases = crate::compute::execute::drill_depth_bases(
            &self.inputs.operation,
            &self.inputs.selection,
            &self.inputs.tool_def,
            &self.inputs.tool,
            &self.inputs.emission_stock_bbox,
            &self.inputs.heights,
        );
        // R-C: a Chamfer may cut the bevel depth below the V-bit CL Z.
        let half_angle = (self.inputs.tool.included_angle / 2.0).to_radians();
        let probe = GougeProbe {
            mesh,
            index,
            reduced_tool: &reduced_tool,
            tool_radius: self.inputs.tool_def.radius(),
            bevel_depth_mm: self
                .inputs
                .operation
                .bevel_depth_mm(
                    half_angle,
                    crate::ops::chamfer::vbit_tip_radius(&self.inputs.tool),
                )
                .unwrap_or(0.0),
            allowance,
            // F30 (after F19): a Drill measures its depth from the rim of
            // each hole (`compute::floor::hole_floors`).
            depth_bases: &depth_bases,
        };
        // W2.2: a kernel's `Cancelled` is the operation's `Cancelled`.
        let finding = measure(&annotated.toolpath, rule, &probe, cancel)
            .map_err(crate::compute::execute::OperationError::from)?;
        findings.record(&finding);
        Ok(())
    }

    /// The drill-op view of the job (§6.E dual-rep invariant), or `None`
    /// for an op that is not a drill cycle. Material comes from the live
    /// stock config so the chip-welding, peck-adequacy and plunge-feed gates
    /// (F-016) see the workpiece's actual hardness. `execute_job` builds it
    /// once: the reach rules read the wood depth of each hole (check 1) and
    /// the result stores the view beside the annotated toolpath.
    ///
    /// G-HEADERWARN (C-6): the obstacle step keeps the tool above an
    /// obstacle, so the view does too. A hole whose top is under the
    /// obstacle ceiling is left out; a hole that the ceiling cuts short ends
    /// at the ceiling. The simulation and the gates then read no hole that
    /// the program does not drill.
    ///
    /// G-BOUNDARYHOLE: the boundary clip records each hole that it takes out
    /// ([`crate::compute::execute::HolesBeforeClip`]); the view leaves the
    /// same holes out, before the obstacle rule.
    fn drill_op(
        &self,
        findings: &crate::compute::execute::GenerationFindings,
    ) -> Option<(crate::ops::drill_op::DrillOp, Vec<f64>)> {
        let (mut drill, depths) = crate::compute::execute::build_drill_op_with_wood_depths(
            &self.inputs.operation,
            &self.inputs.selection,
            &self.inputs.alignment_pins,
            &self.inputs.tool_def,
            &self.inputs.tool,
            &self.inputs.emission_stock_bbox,
            &self.inputs.heights,
            self.gen_initial_stock,
            self.context.material.clone(),
        )?;
        let view = &self.inputs.obstacle_view;
        let selected = drill.holes.len();
        let outside: Vec<[f64; 2]> = findings
            .selection_note
            .iter()
            .flat_map(crate::compute::toolpath_stats::SelectionNoteFinding::outside_boundary)
            .collect();
        let (holes, depths): (Vec<_>, Vec<f64>) = std::mem::take(&mut drill.holes)
            .into_iter()
            .zip(depths)
            .filter_map(|(mut hole, depth)| {
                if outside
                    .iter()
                    .any(|at| crate::compute::execute::same_place(*at, hole.xy))
                {
                    return None;
                }
                let [x, y] = hole.xy;
                if view.point_allowed(crate::geo::P3::new(x, y, hole.bottom_z)) {
                    return Some((hole, depth));
                }
                let ceiling = view.required_tip_z_at(x, y);
                (ceiling < hole.top_z).then(|| {
                    let lost = ceiling - hole.bottom_z;
                    hole.bottom_z = ceiling;
                    (hole, depth - lost)
                })
            })
            .unzip();
        drill.holes_left_out += selected - holes.len();
        drill.holes = holes;
        Some((drill, depths))
    }

    /// CONTRACT K5 (feeds contract P7): the feasibility stage. It reads the
    /// emitted moves, the tool facts (K3), the stock box and the Drill
    /// depth bases, and records the
    /// [`crate::compute::feasibility::FeasibilityReport`] through the one
    /// door. It needs no mesh, so an op on a drawing is judged too. Nothing
    /// refuses: each row is a warning (ruling Q6). The lineage reads the
    /// rows (K8 `rules`).
    fn guard_feasibility(
        &self,
        annotated: &crate::compute::execute::GeneratedToolpath,
        drill_holes: &[crate::ops::drill_op::DrillHole],
        drill_hole_depths: &[f64],
        findings: &mut crate::compute::execute::GenerationFindings,
    ) {
        use crate::compute::feasibility::{FeasibilityInputs, assess};
        self.observer.set_phase("Check the physical rules");
        let depth_bases = crate::compute::execute::drill_depth_bases(
            &self.inputs.operation,
            &self.inputs.selection,
            &self.inputs.tool_def,
            &self.inputs.tool,
            &self.inputs.emission_stock_bbox,
            &self.inputs.heights,
        );
        // Row 16d: only the core rule reads the bored holes.
        let bored_holes = if self.inputs.tool_def.body().core().is_some() {
            crate::compute::execute::bored_holes(
                &self.inputs.operation,
                &self.inputs.selection,
                crate::selection::OpTool {
                    cutter: &self.inputs.tool_def,
                    config: &self.inputs.tool,
                },
                &annotated.toolpath,
            )
        } else {
            Vec::new()
        };
        let inputs = FeasibilityInputs {
            toolpath: &annotated.toolpath,
            tool: &self.inputs.tool,
            body: self.inputs.tool_def.body(),
            stock_bbox: &self.inputs.emission_stock_bbox,
            depth_bases: &depth_bases,
            drill_hole_depths,
            drill_holes,
            bored_holes: &bored_holes,
            standing_stock: self.gen_initial_stock,
            entry_contract: self.context.entry_contract,
            entry_plunge: annotated.produced.non_centre_cutting_refusal,
            helix_fallbacks: &annotated.produced.helix_core_fallbacks,
        };
        // K5 CentreCut (P7 C): a `StraightPlunge` descent deeper than the
        // protrusion is the G-CENTRECUT warning, recorded as the entry
        // plunge is (the first one stands). Row 16a: so are the holes of a
        // drill op. Row 16d: so are the holes of a Bore with a
        // post or a helix that is too steep.
        if let Some(first) = inputs.straight_plunge_refusals().first() {
            findings.record(first);
        }
        if let Some(holes) = inputs.drill_refusal() {
            findings.record(&holes);
        }
        if let Some(holes) = inputs.bore_refusal() {
            findings.record(&holes);
        }
        let report = assess(&inputs);
        findings.record(&report);
    }

    fn generate(
        &self,
        cancel: &AtomicBool,
    ) -> Result<
        (
            crate::compute::execute::GeneratedToolpath,
            crate::compute::execute::GenerationFindings,
        ),
        SessionError,
    > {
        self.observer.set_phase(self.context.op_label);
        let core_scope = self
            .debug_root
            .start_span(DebugSpanKind::CoreGenerate, self.context.op_label);
        let core_ctx = core_scope.context();

        let op_scope = self
            .semantic_root
            .start_item(ToolpathSemanticKind::Operation, self.context.op_label);
        let child_ctx = op_scope.context();
        // WP11b: the executor reads the two bundles, never 21 loose arguments.
        let tp_result = execute_generation(
            self.inputs,
            self.context,
            &self.observer.bound(&core_ctx, &child_ctx),
            cancel,
        );

        match tp_result {
            Ok((annotated, findings)) => {
                if !annotated.toolpath.moves.is_empty() {
                    core_scope.set_move_range(0, annotated.toolpath.moves.len().saturating_sub(1));
                    op_scope.bind_to_toolpath(
                        &annotated.toolpath,
                        0,
                        annotated.toolpath.moves.len(),
                    );
                }
                drop(core_scope);
                Ok((annotated, findings))
            }
            // P2.4: a selection refusal stays typed, so generation and the
            // `selection_status` query give the same value. F054: every
            // other error stays typed too (`From<OperationError>`).
            Err(e) => {
                drop(core_scope);
                Err(SessionError::from(e))
            }
        }
    }

    /// Phase 2 — the dressup pipeline.
    ///
    /// Reuses the `prior_stock` snapshot the submit step captured, which
    /// enables the air-cut filter and the rest-machining-aware dressups.
    fn apply_dressups(
        &self,
        annotated: crate::compute::execute::GeneratedToolpath,
        channels: &mut crate::trace::transform_provenance::ReconcileSet<'_>,
    ) -> (
        crate::compute::execute::GeneratedToolpath,
        crate::compute::execute::PipelineEntry,
    ) {
        let prior_stock_ref = self.context.prior_stock.as_deref();
        self.observer.set_phase("Apply dressups");
        // G-RAMPTERRAIN: entry moves of SURFACE-RIDING operations clip to
        // the drop-cutter surface (`clip_entry::entry_surface_probe`).
        let entry_surface = self.entry_surface_probe();
        let dressup_scope = self.observer.records_dressup_items().then(|| {
            self.debug_root
                .start_span(DebugSpanKind::Dressups, "Apply dressups")
        });
        let dressup_debug_ctx = dressup_scope.as_ref().map(|scope| scope.context());
        // G-ADAPTPASSLOAD round 3: 2D Adaptive's helix entries stay inside
        // the machinable region (`clip_entry::entry_containment_regions`).
        let entry_containment = self.entry_containment_regions();
        crate::compute::execute::apply_dressups_with_entry(
            annotated,
            crate::compute::execute::DressupContext {
                cfg: &self.context.dressups,
                material: &self.context.material,
                nominal_feed_rate: self.context.feed_rate,
                plunge_rate_mm_min: self.context.plunge_rate,
                ramp_feed_rate_mm_min: self.context.ramp_feed_rate,
                tool_diameter: self.inputs.tool_def.diameter(),
                safe_z: self.inputs.heights.retract_z,
                stock_top: self.inputs.emission_stock_bbox.max.z,
                prior_stock: prior_stock_ref,
                link_kinematics: self.context.link_kinematics.as_ref(),
                cutter: Some(&self.inputs.tool_def as &dyn crate::tool::MillingCutter),
                entry_surface,
                transform_capabilities: self.context.transform_capabilities,
                entry: self.context.entry_contract,
                debug_ctx: dressup_debug_ctx.as_ref(),
                semantic_ctx: self
                    .observer
                    .records_dressup_items()
                    .then_some(self.semantic_root),
                entry_containment: entry_containment.as_deref(),
            },
            channels,
        )
    }

    /// The obstacle step of the job (K1), and THE place that records the cut
    /// it takes out (G-HEADERWARN, finding C-6). The record reads the moves
    /// that go in; it changes no move.
    fn keep_out_of_obstacles(
        &self,
        input: crate::geometry::boundary::Reentering,
        plunge_feed: Option<crate::feeds::entry_rule::EntryPlungeFeed>,
        findings: &mut crate::compute::execute::GenerationFindings,
    ) -> crate::geometry::boundary::Clipped {
        findings.record(&self.inputs.obstacle_view.removed_cut(
            &input.annotated().toolpath,
            &self.inputs.emission_stock_bbox,
            self.inputs.tool_def.radius(),
        ));
        crate::compute::obstacle::clip_annotated_to_obstacles(
            input,
            &self.inputs.obstacle_view,
            self.inputs.heights.retract_z,
            plunge_feed,
        )
    }

    /// Phase 3 — clip the dressed motion to the machining boundary, then
    /// split its entry descents.
    ///
    /// The two run together because the split is the post-clip entry door:
    /// the clip rapids the dressup entry geometry away and invents a fresh
    /// vertical descent per region re-entry, so the descent the operator
    /// machines is the one this phase sees.
    ///
    /// # Errors
    ///
    /// [`SessionError::Operation`] when the clip refuses, or when the
    /// boundary resolves to a region set the submit step did not capture
    /// (`OperationError::Internal`).
    fn clip_and_split_entries(
        &self,
        annotated: crate::compute::execute::GeneratedToolpath,
        entry: &crate::compute::execute::PipelineEntry,
        findings: &mut crate::compute::execute::GenerationFindings,
        channels: &mut crate::trace::transform_provenance::ReconcileSet<'_>,
    ) -> Result<crate::compute::execute::GeneratedToolpath, SessionError> {
        // P29-8e: the clips carry their re-entry descents to ONE entry step
        // (`clip_entry`), and every descent takes the plunge feed of the
        // op's entry rule, the value the dressups used.
        let plunge_feed = entry.plunge_feed();
        let mut clipped = crate::geometry::boundary::Reentering::none(annotated);
        // ── Boundary clipping ─────────────────────────────────
        // After dressups, clip the toolpath to the machining boundary
        // (matching the GUI compute path). Spans are precisely
        // remapped through the clip via the input→output provenance
        // map (S83) so spans_valid stays true. D2: an op whose territory
        // rule is `SetupMap` (Pin Drill) is never clipped.
        if self.inputs.boundary_config.enabled && self.context.territory_xy.session_clip_applies() {
            self.observer.set_phase("Clip to boundary");
            let _boundary_scope = self.observer.records_dressup_items().then(|| {
                self.debug_root
                    .start_span(DebugSpanKind::BoundaryClip, "Clip to boundary")
            });
            let resolves_to_a_region_set = matches!(
                self.inputs.boundary_config.source,
                crate::compute::config::BoundarySource::PlannedTierRegions { .. }
                    | crate::compute::config::BoundarySource::DerivedRestRegions { .. }
                    | crate::compute::config::BoundarySource::Selection { .. }
            );
            // G-BOUNDARYHOLE: the clip can take a hole out of the program,
            // or a part of a bored hole (row 6f).
            let holes = crate::compute::execute::HolesBeforeClip::of(
                &self.inputs.operation,
                &self.inputs.selection,
                crate::selection::OpTool {
                    cutter: &self.inputs.tool_def,
                    config: &self.inputs.tool,
                },
                &clipped.annotated().toolpath,
            );
            clipped = if resolves_to_a_region_set {
                // The submit step resolved this set, for exactly
                // these three sources. It re-read the SAME memoised
                // tier map `pre_boundary` came off, so agreement
                // between the two clips stays structural — the P2.3
                // rule that made `DerivedRestRegions` safe.
                //
                // The `None` arm cannot be reached from
                // `ProjectSession::start`. It propagates rather than
                // clipping against an empty set, because an
                // un-confined fine tier runs over the whole board.
                let regions = self.context.post_clip_regions.as_ref().ok_or_else(|| {
                    SessionError::Operation(crate::compute::execute::OperationError::Internal(
                        "the boundary resolves to a region set and the submit step \
                         captured none"
                            .to_owned(),
                    ))
                })?;
                ProjectSession::apply_boundary_clip_multi(
                    clipped,
                    &self.inputs.boundary_config,
                    regions.as_slice(),
                    &self.inputs.keep_out_footprints,
                    self.inputs.tool_def.diameter(),
                    self.inputs.heights.retract_z,
                    plunge_feed,
                    self.semantic_root,
                    channels,
                )?
            } else {
                ProjectSession::apply_boundary_clip(
                    clipped,
                    &self.inputs.boundary_config,
                    &self.inputs.emission_stock_bbox,
                    self.inputs.mesh.as_ref(),
                    &self.inputs.keep_out_footprints,
                    self.inputs.tool_def.diameter(),
                    self.inputs.heights.retract_z,
                    plunge_feed,
                    self.semantic_root,
                    channels,
                )?
            };
            holes.record_lost(&clipped.annotated().toolpath, findings);
        }

        // ── K1: the obstacle step ─────────────────────────────
        // For EVERY op, with no opt-in and with the boundary on or off: a
        // move that would put the tool (cutter, shank or holder) inside an
        // obstacle is split; the tool goes up to the obstacle plane,
        // across, and back down. The shared clip walk does the split. It
        // runs after the boundary clip, so a boundary re-entry descent is
        // checked too, and before the entry-descent split, which reads the
        // final descents.
        if !self.inputs.obstacles.is_empty() {
            let _obstacle_scope = self.observer.records_dressup_items().then(|| {
                self.debug_root
                    .start_span(DebugSpanKind::ObstacleClip, "Keep out of obstacles")
            });
            clipped = self
                .keep_out_of_obstacles(clipped, plunge_feed, findings)
                .reconcile(channels);
        }

        // ── P29-8e: the entry step after the clips ────────────
        // Every re-entry descent of the two clips goes through the op's
        // entry rule (a ramp or a helix under that style; a plunge at the
        // plunge feed under the style None). The step runs before the
        // entry-descent split, which reads the final descents.
        let annotated = self.enter_clip_reentries(clipped, entry, channels);

        // ── Entry-descent optimization ────────────────────────
        // P1 W2 (reworked): split long safe_z-to-cut-depth plunges
        // by rapiding down to just above the INPUT STOCK's material
        // ceiling first — using the actual stock (the same snapshot
        // generation was seeded with for FromRemainingStock ops, or
        // the fresh-stock top otherwise), never a mesh height. This
        // runs on every generation (not just finish passes) since
        // the stock-derived ceiling is safe by construction — unlike
        // the mesh-derived height it replaces, which understates
        // remaining stock on rest-machining ops (the 151-collision
        // Rivers lesson — see `optimize_entry_descents`'s doc).
        //
        // Inserts moves after span construction, so the spans are
        // remapped through the same provenance-map contract the
        // boundary clip uses (`Span::remap`), rather than
        // invalidating them.
        //
        // G-ISOCLIPENTRY: on a REST-DRIVEN surface-riding pass the
        // same pass also ramps the descent instead of plunging it.
        // The dressup entry door ran before the boundary clip and
        // the clip rapids its geometry away, inventing a fresh
        // vertical descent per region re-entry that no door ever
        // sees; this is the post-clip door. `gen_initial_stock` is
        // `Some` exactly on `FromRemainingStock`, so a fresh-stock
        // pass is unchanged.
        let rest_entry_ramp =
            self.context
                .entry_probe_leave
                .map(|_| crate::dressup::RestEntryRamp {
                    contact_radius_mm: crate::finish::pencil::tip_contact_radius(
                        &self.inputs.tool_def,
                    ),
                    feed_rate: self.context.feed_rate,
                    plunge_rate: self.context.plunge_rate,
                });
        // G-PECKSPLIT: the fresh-stock ceiling is the STOCK top in the
        // emission frame — the top the adaptive3d rough anchors on
        // (`finish_3d.rs`, Heights audit 2026-06-12) — never a user-pinned
        // `heights.top_z`. Wanaka Back Rough pins `top_z` at the model top
        // (7.03) under a 25 mm stock top, and the split rapided to
        // 7.03 + 2 = 9.033, 1.47 mm into a column cut only to 10.5. A pinned
        // top ABOVE the stock top is kept (`max`): the fallback errs high.
        let fresh_stock_top_z = crate::dressup::fresh_stock_top_z(
            self.inputs.emission_stock_bbox.max.z,
            self.inputs.heights.top_z,
        );
        let (transformed, _split_count) = crate::dressup::optimize_entry_descents_annotated(
            annotated,
            self.gen_initial_stock,
            fresh_stock_top_z,
            self.inputs.tool_def.radius(),
            &self.inputs.tool_def,
            rest_entry_ramp.as_ref(),
        );
        let annotated = transformed.reconcile(channels).into_inner();
        // K1 backstop: the split above can turn a descent into a ramp
        // (G-ISOCLIPENTRY), which moves in XY. The obstacle step runs once
        // more; it changes nothing when every move already keeps out. A
        // re-entry it makes stays a vertical plunge (P29-8e): no obstacle
        // clip runs after it, so a ramp there would have no check.
        if self.inputs.obstacles.is_empty() {
            return Ok(annotated);
        }
        let clipped = self
            .keep_out_of_obstacles(
                crate::geometry::boundary::Reentering::none(annotated),
                plunge_feed,
                findings,
            )
            .reconcile(channels);
        channels.record_clip_reentries(clipped.reentries());
        Ok(clipped.stay_plunges(crate::geometry::boundary::PlungesStay::ObstacleBackstop))
    }

    /// Phase 4 — the empty gate, then the stats and the result.
    /// `planned_cycle_time_s` is a rest operation's planned cycle time; the
    /// stats carry it.
    ///
    /// It consumes both recorders, so it is the last phase by
    /// construction: nothing can record after the traces are read.
    ///
    /// # Errors
    ///
    /// [`SessionError::GeneratedEmpty`] when the empty gate refuses the
    /// generation.
    fn finish(
        &self,
        annotated: crate::compute::execute::GeneratedToolpath,
        drill_op: Option<crate::ops::drill_op::DrillOp>,
        findings: crate::compute::execute::GenerationFindings,
        debug_recorder: ToolpathDebugRecorder,
        semantic_recorder: ToolpathSemanticRecorder,
        planned_cycle_time_s: Option<f64>,
    ) -> Result<ToolpathComputeResult, SessionError> {
        // ── G-ENTRYEMPTY: the empty-generation gate ───────────
        // The pipeline is finished; `annotated` is exactly what
        // would be cached, simulated and posted. An operation that
        // reaches here with no cutting motion at all, from a region
        // that was NOT empty, is a generation failure that used to
        // be reported as `Done` — see `compute::generated_empty`'s
        // module doc for the ruling and for every case that is
        // legitimately empty (rest machining and the fixpoint
        // chains that depend on it are exempt, so this cannot wedge
        // `generate_all`).
        //
        // Placed HERE, before the result is built, so a refusal
        // returns no result at all and the submit step's removal
        // stands. That is load-bearing for G-STICKYEMPTY: a cached
        // empty result makes `PhantomPriorStockScan` treat the op as
        // "generated", which withholds its phantom prior-stock
        // snapshot on the next simulation and leaves a
        // `FromRemainingStock` op unable to regenerate even after
        // its parameters are put back — the empty generation
        // poisoning itself.
        let empty_verdict = crate::compute::generated_empty::classify(
            &annotated.toolpath,
            &crate::compute::generated_empty::EmptyGenerationInputs {
                toolpath_name: &self.context.toolpath_name,
                operation: &self.inputs.operation,
                stock_source: self.context.stock_source,
                seeded_machined_stock: self.gen_initial_stock.is_some(),
                has_mesh: self.inputs.mesh.is_some(),
                item_count: self.inputs.selection.items().len(),
                boundary_is_derived_rest_regions: matches!(
                    self.inputs.boundary_config.source,
                    crate::compute::config::BoundarySource::DerivedRestRegions { .. }
                ),
            },
        );
        match empty_verdict {
            crate::compute::generated_empty::EmptyGenerationVerdict::NotEmpty => {}
            crate::compute::generated_empty::EmptyGenerationVerdict::Legitimate(reason) => {
                tracing::info!(
                    toolpath = %self.context.toolpath_name,
                    operation = %self.context.op_label,
                    reason = reason.describe(),
                    "Generated an empty toolpath, and that is expected here"
                );
            }
            crate::compute::generated_empty::EmptyGenerationVerdict::Refuse(refusal) => {
                // No result is returned, and the entry the submit
                // step removed stays removed — so a refused
                // generation leaves the operation with NO cached
                // result at all, which is what stops it poisoning
                // the next one.
                let _ = debug_recorder.finish();
                let _ = semantic_recorder.finish();
                self.observer.clear_phase();
                return Err(SessionError::GeneratedEmpty(refusal.to_string()));
            }
        }

        self.observer.set_phase("Compute stats");
        let _stats_scope = self.observer.records_dressup_items().then(|| {
            self.debug_root
                .start_span(DebugSpanKind::FinalStats, "Compute stats")
        });

        // H2.1: ONE join, shared with the GUI compute worker. This
        // used to be a struct literal that read `findings.<field>`
        // eleven times — exhaustive on `ToolpathStats` but not on
        // `GenerationFindings`, so a new finding was dropped here in
        // silence. `stats_with_findings` destructures both sides, so
        // it cannot be.
        //
        // Byte-equivalent to the literal it replaces:
        // `Toolpath::total_cutting_distance` counts
        // `Linear | ArcCW | ArcCCW` and the helper counts everything
        // that is not `Rapid` — the same three variants, `MoveType`
        // having exactly four. The rapid distance and the
        // `compute_retract_trips` arguments were already identical.
        // S-4 (G-BYTE): stamp the machined-stock snapshot THIS
        // generation consumed: `context.prior_stock`, the one capture
        // every stage reads. B19: a `Fresh` operation captures none, so
        // its result records no snapshot dependency. `None` means no
        // machined stock was consumed at all, which is what the field
        // documents.
        let stats = crate::compute::stats::stats_with_findings(
            &annotated.toolpath,
            annotated.spans_valid.then_some(annotated.spans.as_slice()),
            findings,
            self.context
                .prior_stock
                .as_deref()
                .map(crate::compute::toolpath_stats::StockSnapshotStamp::of),
            self.context.source_stock.clone(),
            planned_cycle_time_s,
        );

        let mut debug_trace = debug_recorder.finish();
        let mut semantic_trace = semantic_recorder.finish();
        enrich_traces(&mut debug_trace, &mut semantic_trace);

        // K8 (ruling Q7): the lineage reads the stored stamps, the entry
        // records and the generation findings. It runs no calculator.
        let lineage = crate::trace::lineage::Lineage::of(crate::trace::lineage::LineageInputs {
            operation: &self.inputs.operation,
            tool: &self.inputs.tool,
            feeds_provenance: &self.context.feeds_provenance,
            entry_contract: self.context.entry_contract,
            entries: &annotated.produced.entries,
            rules: stats
                .feasibility
                .as_ref()
                .map(|report| report.rows().to_vec())
                .unwrap_or_default(),
            finding_ids:
                crate::diagnostics::adapters::from_generation::diagnostics_from_generation(
                    self.context.toolpath_id,
                    &stats,
                )
                .into_iter()
                .map(|d| d.id.0)
                .collect(),
        });
        let annotated_arc = Arc::new(annotated);
        let op_data = match drill_op {
            Some(d) => crate::ops::drill_op::OpData::DrillOp(Arc::new(d), annotated_arc),
            None => crate::ops::drill_op::OpData::Toolpath(annotated_arc),
        };
        self.observer.clear_phase();
        Ok(ToolpathComputeResult {
            op_data,
            stats,
            debug_trace: Some(debug_trace),
            semantic_trace: Some(Arc::new(semantic_trace)),
            provenance: super::ResultProvenance::Dressed,
            lineage: Arc::new(lineage),
        })
    }
}

/// G-LIVELINK: what the stages of [`execute_job`] after the generator do to
/// a fed move of this job. The link stage reads the op's live stock only
/// under [`LaterStages::KeepChains`](crate::compute::execute::LaterStages).
///
/// `KeepChains` needs every line below. Each names the stage it rules out:
///
/// - a remaining stock (`seed_stock`): the half-cell bound reads its cell;
/// - no boundary clip (`clip_and_split_entries`): the clip deletes the fed
///   moves outside the boundary;
/// - no obstacle: the obstacle step lifts the fed moves over an obstacle;
/// - arc fit and segment merge off, or their tolerance at most half a
///   stock cell: each moves a cut by its tolerance at most, and the stock
///   reads of a link reach half a cell past the tool.
///
/// The rapid-order dressup needs no line: it moves whole groups, and the
/// link stage reads only the cuts of the link's own chain.
fn later_stages_of(
    inputs: &ResolvedGenInputs,
    context: &GenContext,
    seed_stock: Option<&crate::dexel_stock::TriDexelStock>,
) -> crate::compute::execute::LaterStages {
    use crate::compute::execute::LaterStages;
    let Some(stock) = seed_stock else {
        return LaterStages::MayChangeCuts;
    };
    let clips = inputs.boundary_config.enabled && context.territory_xy.session_clip_applies();
    let obstacles = !inputs.obstacles.is_empty() || !inputs.obstacle_view.is_empty();
    let half_cell = stock.z_grid.cell_size / 2.0;
    let moved_mm = context
        .dressups
        .arc_fitting
        .map_or(0.0, |arc| arc.tolerance)
        .max(context.dressups.segment_merge.map_or(0.0, |m| m.tolerance));
    if clips || obstacles || moved_mm > half_cell {
        LaterStages::MayChangeCuts
    } else {
        LaterStages::KeepChains
    }
}

/// Generate one operation's motion from the resolved bundle — the narrowed
/// executor.
///
/// WP11b, `IMPLEMENTATION_PLAN.md` §22 ruling 4. The loose entry
/// `compute::execute::execute_operation_annotated` used to take 20 positional
/// arguments and build nothing, so every caller of it assembled the inputs
/// itself. CMP-02 made `ExecutionContext` the argument; this function takes
/// the two bundles the submit step produced, and a caller outside this module
/// can construct neither, so it cannot assemble a second answer.
///
/// `inputs` carries every per-generation input.
/// [`ResolvedGenInputs::spatial_index`] is FORCED here, so this function
/// runs off the frame loop. `context` carries the session reads: the
/// machined-stock seed, the rest-analysis dials and the machine envelope.
/// `observer` carries the trace contexts the generator records into.
///
/// The entry stays, and WP12 made it `pub(crate)` (§23 ruling 1), so this
/// function is the only door to it that a caller outside the crate can
/// reach. One in-crate caller remains beside this one: the strategy
/// advisor below. The four integration tests that called it moved in-crate.
/// The sentry is `tests/loose_executor_is_crate_private_wp12.rs`.
pub fn execute_generation(
    inputs: &ResolvedGenInputs,
    context: &GenContext,
    observer: &GenObserver<'_>,
    cancel: &AtomicBool,
) -> Result<
    (
        crate::compute::execute::GeneratedToolpath,
        crate::compute::execute::GenerationFindings,
    ),
    crate::compute::execute::OperationError,
> {
    // P2.3: `pre_boundary_regions` (resolved once, by the submit step,
    // alongside `pre_boundary`) reaches the mesh-finish family's pre-clip
    // through `ExecutionContext::territory_inputs`. The advisor's probe
    // below sets only the boundary outline there.
    let seed_stock = context.generator_seed_stock();
    let regions = inputs
        .pre_boundary_regions
        .as_deref()
        .map(crate::geometry::region_set::RegionSet::from_slice);
    let boundary_centre = inputs.boundary_centre();
    let findings = std::cell::RefCell::new(crate::compute::execute::GenerationFindings::default());
    let ctx = crate::compute::execute::ExecutionContext {
        mesh: inputs.mesh.as_deref(),
        index: inputs.spatial_index(),
        selection: crate::compute::execute::SelectionInputs::resolved(&inputs.selection),
        alignment_pins: &inputs.alignment_pins,
        setup_transform: inputs.setup_transform.as_ref(),
        reference_tool_cfg: inputs.reference_tool_cfg.clone(),
        debug_ctx: observer.debug_ctx(),
        semantic_ctx: observer.semantic_ctx(),
        territory_inputs: crate::compute::execute::TerritoryInputs::default()
            .stock(seed_stock)
            .boundary(inputs.pre_boundary.as_ref())
            .regions(regions.as_ref())
            .centre(boundary_centre.as_deref())
            .later_stages(later_stages_of(inputs, context, seed_stock)),
        rest_top_z: inputs.rest_top_z,
        // W2 (D69 §3): the wall step of the helical Waterline.
        rest_axial_step_mm: inputs.rest_axial_step_mm,
        // W4 (D69 §4): the through-cut web of a Waterline.
        through_cut_hold: inputs.through_cut_hold,
        material: Some(&context.material),
        obstacles: (!inputs.obstacle_view.is_empty()).then_some(inputs.obstacle_view.as_ref()),
        link_kinematics: context.link_kinematics.clone(),
        rest_analysis: Some(&context.rest_analysis),
        segment_merge_tolerance: context.dressups.segment_merge.map(|m| m.tolerance),
        // P29-8: the helix the entry dressup cuts, from THE entry rule.
        entry_helix: planner_helix(inputs, context),
        entry_ramp_feed: context.ramp_feed_rate.map(|mm_min| {
            crate::feeds::EntryRampFeed::of_entry(mm_min, &dressup_entry(inputs, context))
        }),
        ..crate::compute::execute::ExecutionContext::new(
            &findings,
            &inputs.tool_def,
            &inputs.tool,
            &inputs.heights,
            &inputs.cutting_levels,
            &inputs.emission_stock_bbox,
            cancel,
        )
    };
    let generated = crate::compute::execute::execute_operation_annotated(&ctx, &inputs.operation)?;
    Ok((generated, findings.into_inner()))
}

/// THE entry rule on the dressups of the toolpath.
fn dressup_entry(
    inputs: &ResolvedGenInputs,
    context: &GenContext,
) -> crate::feeds::entry_rule::ResolvedEntry {
    use crate::tool::MillingCutter;
    crate::feeds::entry_rule::ResolvedEntry::of_dressup(
        &context.dressups,
        Some(&inputs.tool_def),
        inputs.tool_def.diameter(),
        &context.material,
        Some(context.plunge_rate),
    )
}

/// The helix that the entry dressup cuts, for the planner that models its
/// entries (`ExecutionContext::entry_helix`), or `None` when the dressup
/// cuts no helix.
///
/// Row 16b: the style is the one the dressup pipeline reads
/// ([`EntryContract::dressup_style`]). Row 16f: `plans_the_rest` reads the
/// tool only, so a stated helix leaves no narrow part uncut.
///
/// [`EntryContract::dressup_style`]: crate::compute::catalog::EntryContract::dressup_style
fn planner_helix(
    inputs: &ResolvedGenInputs,
    context: &GenContext,
) -> Option<crate::compute::execute::PlannerHelix> {
    use crate::compute::config::DressupEntryStyle;
    let centre_core = inputs.tool_def.body().core().is_some();
    let style = context
        .entry_contract
        .dressup_style(context.dressups.entry_style, centre_core);
    (style == DressupEntryStyle::Helix).then(|| crate::compute::execute::PlannerHelix {
        radius_mm: dressup_entry(inputs, context).helix_radius().emitted_mm,
        plans_the_rest: centre_core,
    })
}

/// Clearing strategies the advisor compares for a 3D roughing op — the two
/// endpoints of the speed/load trade-off: conventional offset clearing
/// ([`ContourParallel`](ClearingStrategy::ContourParallel)) vs
/// constant-engagement ([`GeodesicAdaptive`](ClearingStrategy::GeodesicAdaptive);
/// ContourSpiral until the removal step R2, operator ruling 2026-10-28).
/// `recommend_clearing_strategy` times both at their load-limited params and
/// lets machine acceleration decide. Extend by adding variants here.
const ADVISOR_CANDIDATE_STRATEGIES: [ClearingStrategy; 2] = [
    ClearingStrategy::ContourParallel,
    ClearingStrategy::GeodesicAdaptive,
];

/// Map a modulated path's per-move binding-constraint distribution to the
/// advisor's [`LoadRegime`]. The dominant (most-frequent) binding constraint
/// decides: deflection → tool-limited; power / machine-max-feed /
/// kinematic-reach → machine-limited; the chipload band (max or min) →
/// unconstrained (the comfortable regime, neither the tool nor the machine
/// stressed). This is the unified-load-model upgrade over the old
/// Suggest-warning heuristic: the label comes from the actual per-move
/// binding signal of the *optimized* path (`planning/UNIFIED_LOAD_MODEL_2026-06-18.md` §5.4).
fn regime_from_binding(
    summary: &crate::tool_load::ModulationSummary,
) -> crate::machine::strategy_advisor::LoadRegime {
    use crate::machine::strategy_advisor::LoadRegime;
    use crate::tool_load::BindingConstraint;
    let dominant = summary
        .binding_constraint_distribution
        .iter()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(binding, _)| *binding);
    match dominant {
        // Phase 3: a dominant `PlungeRate` binding means the CUTTER's
        // centre-cutting capability held the feed down — the operation's
        // plunge rate is set for what the tool can plunge, not for what the
        // machine can drive. It joins deflection as a tool limit, not the
        // comfortable regime: `Unconstrained` would report a path that is
        // mostly capped descents as a light cut. On a real path this
        // binding is never dominant (plunges are a small minority of moves),
        // so the arm is close to unreachable.
        // C38 §15: a dominant `FeedCap` is a load rule on the tool.
        // `RampFeed` (entry feeds Stage 3): the ramp feed of the op, a tool
        // limit as the plunge rate is.
        Some(
            BindingConstraint::DeflectionMax
            | BindingConstraint::PlungeRate
            | BindingConstraint::RampFeed
            | BindingConstraint::FeedCap,
        ) => LoadRegime::ToolLimited,
        // P16 item 7: the force budget is a property of the machine's
        // rigidity (`RigidityProfile::force_budget_n`), so it is a machine
        // limit, as power is.
        Some(
            BindingConstraint::PowerMax
            | BindingConstraint::ForceBudget
            | BindingConstraint::MachineMaxFeed
            | BindingConstraint::KinematicReach,
        ) => LoadRegime::MachineLimited,
        Some(BindingConstraint::ChiploadMax | BindingConstraint::ChiploadMin) | None => {
            LoadRegime::Unconstrained
        }
    }
}

/// Every session read the strategy advisor makes, captured once.
///
/// The advisor reaches the session in four places beyond the resolved
/// generation inputs: the ranking's machine and material, the candidate
/// simulation's stock frame and post dials, the chipload envelope's
/// material and stored toolpath, and the modulator's machine and default
/// spindle speed. This struct is all four, so step (ii) holds none of them
/// by reference.
struct AdvisorContext {
    /// The machine the candidates are timed and modulated against.
    machine: crate::machine::MachineProfile,
    /// The post dials the candidate simulation reads: the default spindle
    /// speed and the rapid-feed pair.
    post: crate::gcode::PostConfig,
    /// The stock. The ranking reads its material; the chipload envelope
    /// reads the material again.
    stock: crate::compute::StockConfig,
    /// The simulator-side id of the toolpath the advisor advises on.
    toolpath_id: ToolpathId,
    /// The toolpath's name, for the candidate simulation entry.
    toolpath_name: String,
    /// Whether the toolpath is enabled. The chipload envelope resolver
    /// skips a disabled toolpath, so the advisor then times the RAW path.
    toolpath_enabled: bool,
    /// The toolpath's STORED operation — what the chipload envelope
    /// resolver reads.
    stored_operation: crate::compute::OperationConfig,
    /// The cutter the toolpath is bound to. `None` when the toolpath names
    /// no tool in the project; the advisor then times the raw path.
    stored_tool: Option<ToolConfig>,
    /// G-FEEDMAX: the toolpath's `DressupConfig::feed_max_rate`, which caps
    /// the modulated candidate as it caps the post-sim pass.
    feed_max_rate: Option<f64>,
    /// The world-frame stock bounding box.
    stock_bbox: BoundingBox3,
    /// P29-9: the session door's slots of the toolpath
    /// (`ProjectSession::suggest_slots`), captured on the main thread.
    /// Every candidate re-runs Suggest; the slots carry the model box
    /// (Q1) that gates the runtime-sanity stepover back-off.
    suggest_slots: crate::feeds::suggest::SuggestSlots,
    /// The toolpath's dressups, for the Suggest context.
    dressups: crate::compute::config::DressupConfig,
    /// The setup frame the candidate simulation runs in.
    setup_ctx: super::SetupEvalContext,
    /// P35 (operator ruling 2026-11-16, "Read the switch"): the project
    /// feed modulation switch. The advisor times each candidate in the
    /// mode of the switch, the mode an export of the project runs.
    feed_modulation: super::FeedModulationSwitch,
}

/// What [`ProjectSession::start`] captured for one
/// `recommend_clearing_strategy` job.
///
/// The handle is the whole input of step (ii), so
/// [`execute_recommend_clearing_strategy`] reads no session and runs off
/// the frame loop.
///
/// `index` is public because a caller labels the job with it. `inputs` and
/// `context` stay private, so no caller outside this module builds a
/// handle: a handle is the evidence of one submit.
pub struct RecommendClearingStrategyHandle {
    /// The index of the toolpath this job advises on.
    pub index: usize,
    /// Every per-generation input, resolved once by
    /// [`ProjectSession::resolve_generation_inputs`]. Every candidate
    /// plans off this ONE resolution, so only the strategy varies.
    inputs: ResolvedGenInputs,
    /// Every other session read the ranking makes.
    context: AdvisorContext,
}

impl RecommendClearingStrategyHandle {
    /// The toolpath's name, as the submit step read it.
    #[must_use]
    pub fn toolpath_name(&self) -> &str {
        &self.context.toolpath_name
    }

    /// Whether the operation carries a clearing strategy at all.
    ///
    /// The op's `clearing_strategy_dial` capability answers (C2). A caller
    /// that wants to know before it pays for the ranking reads this;
    /// [`execute_recommend_clearing_strategy`] answers `Ok(None)` for every
    /// other operation.
    #[must_use]
    pub(crate) fn has_clearing_strategy(&self) -> bool {
        self.inputs
            .operation
            .capabilities()
            .clearing_strategy_dial
            .is_some()
    }
}

/// A copy of `op` with `strategy` written to its clearing-strategy dial
/// (C2). The dial is the config field that the op's
/// `clearing_strategy_dial` capability names. The write is a serde round
/// trip, the same one `set_toolpath_param` uses. `None` when the op has no
/// dial or the round trip fails.
fn with_clearing_strategy(
    op: &crate::compute::OperationConfig,
    strategy: ClearingStrategy,
) -> Option<crate::compute::OperationConfig> {
    let dial = op.capabilities().clearing_strategy_dial?;
    let mut json = serde_json::to_value(op).ok()?;
    let params = json.get_mut("params")?.as_object_mut()?;
    let _ = params.insert(dial.to_owned(), serde_json::to_value(strategy).ok()?);
    serde_json::from_value(json).ok()
}

/// Rank the clearing strategies from a handle — step (ii) of the
/// `recommend_clearing_strategy` job.
///
/// **This function holds no session.** It is a free function over
/// `&`[`RecommendClearingStrategyHandle`], so it coerces to a plain `fn`
/// pointer and cannot capture a `&ProjectSession`. That is what lets a
/// caller run it off the frame loop while the session stays usable.
///
/// For each candidate [`ClearingStrategy`] it (1) runs Suggest to back the
/// params off to the deflection / power limits, (2) plans the clearing
/// toolpath off the handle's single shared resolution, (3) simulates and
/// modulates that candidate in the mode of the project feed modulation
/// switch (P35; with the switch off it keeps the planned feeds), and (4)
/// ranks them through
/// [`crate::machine::strategy_advisor::recommend_strategy`], which times each path
/// through the accel-aware integrator.
///
/// Returns `Ok(None)` when the operation is not an `Adaptive3d` op or no
/// candidate plans a usable path. The job writes nothing; there is no step
/// (iii).
///
/// `cancel` stops the loop between candidates and reaches the generator
/// and the candidate simulation.
///
/// # Errors
///
/// None today. The result type is a `Result` because the row's answer
/// column names it and the ranking may grow a refusal.
pub fn execute_recommend_clearing_strategy(
    handle: &RecommendClearingStrategyHandle,
    cancel: &AtomicBool,
) -> Result<Option<crate::machine::strategy_advisor::StrategyRecommendation>, SessionError> {
    use crate::machine::strategy_advisor::{StrategyCandidate, recommend_strategy};

    let resolved = &handle.inputs;
    let context = &handle.context;
    // Only Adaptive3d carries a clearing strategy.
    if !handle.has_clearing_strategy() {
        return Ok(None);
    }

    let machine = &context.machine;
    let material = &context.stock.material;

    // Plan each candidate at its load-limited params. Collect OWNED
    // toolpaths so the `StrategyCandidate` borrows outlive the ranking.
    let mut planned: Vec<(
        ClearingStrategy,
        crate::toolpath::Toolpath,
        crate::machine::strategy_advisor::LoadRegime,
    )> = Vec::new();
    for &strategy in ADVISOR_CANDIDATE_STRATEGIES.iter() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        // Override the clearing strategy on a clone of the resolved op.
        let Some(op) = with_clearing_strategy(&resolved.operation, strategy) else {
            continue;
        };
        // Back the params off to the load limit via Suggest.
        let suggested = crate::feeds::suggest::suggest_for_operation(
            crate::feeds::suggest::SuggestForOperationInput {
                operation: &op,
                tool: &resolved.tool,
                machine,
                material,
                lut: crate::feeds::embedded_vendor_lut(),
                spindle_strategy: context.post.spindle_policy(),
                // P29-9: the session door of the toolpath (the model box
                // of Q1, the stock, the dressups and the plan facts).
                context: context.suggest_slots.context(&context.dressups),
            },
        );
        // The regime before modulation reads `Unconstrained`: no Suggest
        // warning names a binding limit since the feeds contract P5 deleted
        // the deflection and envelope clamps (P14 deleted their warnings).
        // Suggest can refuse (e.g. a material without primary-source Kc);
        // the raw params are still worth timing.
        let op_loadlimited = match suggested {
            Ok(s) => s.operation,
            Err(_) => op,
        };
        let regime = crate::machine::strategy_advisor::LoadRegime::Unconstrained;
        // Plan the clearing toolpath — no recorders / dressups / persist;
        // the raw path is what we time.
        //
        // WP12 / §23 ruling 3: this is the named §5 residual. It plans a
        // DIFFERENT operation (`op_loadlimited`) than the bundle carries,
        // so `execute_generation` cannot serve it, and the loose entry
        // stays `pub(crate)` for it. WP14a made the advisor a `Job` row and
        // the residual MOVED here, into a free function; it did not close.
        let findings =
            std::cell::RefCell::new(crate::compute::execute::GenerationFindings::default());
        let ctx = crate::compute::execute::ExecutionContext {
            mesh: resolved.mesh.as_deref(),
            index: resolved.spatial_index(),
            selection: crate::compute::execute::SelectionInputs::resolved(&resolved.selection),
            territory_inputs: crate::compute::execute::TerritoryInputs::default()
                .boundary(resolved.pre_boundary.as_ref()),
            // P29-8 8b: the 3D Rough entry rule reads the stock material.
            material: Some(material),
            // Everything else stays at the constructor default. The probe
            // records no trace, seeds no stock, resolves no reference tool
            // (it plans clearing ops only, never pencil) and discards its
            // findings — `findings` is the sink it throws away.
            ..crate::compute::execute::ExecutionContext::new(
                &findings,
                &resolved.tool_def,
                &resolved.tool,
                &resolved.heights,
                &resolved.cutting_levels,
                &resolved.emission_stock_bbox,
                cancel,
            )
        };
        let result = crate::compute::execute::execute_operation_annotated(&ctx, &op_loadlimited);
        if let Ok(annotated) = result {
            let annotated_arc = Arc::new(annotated);
            // Compare OPTIMIZED candidates: simulate the path, run F-039
            // modulation, and time the MODULATED toolpath so the spiral's
            // flatter, lighter engagement (which modulation can exploit
            // harder than the parallel path's corner spikes) shows up in
            // wall-clock. The regime label falls out of the per-move
            // binding constraint of the optimized path. Falls back to the
            // raw path + Suggest-warning regime when the machine carries
            // no kinematics or the candidate can't be simulated/modulated.
            let (toolpath, regime) = match optimized_candidate(
                context,
                &annotated_arc,
                &resolved.tool,
                &op_loadlimited,
                cancel,
            ) {
                Some(opt) => opt,
                None => (annotated_arc.toolpath.clone(), regime),
            };
            planned.push((strategy, toolpath, regime));
        }
    }

    let candidates: Vec<StrategyCandidate<'_>> = planned
        .iter()
        .map(|(strategy, toolpath, regime)| StrategyCandidate {
            strategy: *strategy,
            toolpath,
            regime: *regime,
            geometry_forced: false,
        })
        .collect();

    Ok(recommend_strategy(&candidates, machine))
}

/// Strategy-advisor companion to
/// [`execute_recommend_clearing_strategy`]: turn a raw candidate path into
/// the *optimized* path the user would actually run, plus its binding
/// [`LoadRegime`](crate::machine::strategy_advisor::LoadRegime). It simulates the
/// candidate in isolation to capture per-move engagement, then routes it
/// through the shared F-039 core
/// (`modulate_annotated_against_trace`) so the timed path carries
/// modulated feeds. Returns `None` (the caller times the raw path with the
/// Suggest-warning regime) when the project feed modulation switch is off
/// (P35), the candidate can't be simulated, no chipload row is available,
/// or modulation refuses.
///
/// P35: the modulation runs in the mode of the project switch (cap only
/// or full), so the time of a candidate is the time of the feeds that an
/// export of the project runs, not of the full mode whatever the switch.
///
/// A free function over the captured [`AdvisorContext`]. It holds no
/// session, and it reaches the chipload target through
/// [`crate::tool_load::chip_target_for_toolpath`] — the per-toolpath half
/// of the session-wide resolver, which the gate, the viewport and the sim
/// pass read through the same function.
///
/// A2 (point mode): a row that prints two limits gives a band. A row that
/// prints one value gives a point ([`ChiploadBand::point`]), and the
/// advisor optimises the candidate capped at the point with no floor. A
/// cell with no chipload row still returns `None` (decision Q6).
///
/// [`ChiploadBand::point`]: crate::dressup::feed_modulation::ChiploadBand::point
fn optimized_candidate(
    context: &AdvisorContext,
    annotated: &Arc<crate::trace::toolpath_spans::AnnotatedToolpath>,
    tool_cfg: &ToolConfig,
    operation: &crate::compute::OperationConfig,
    cancel: &AtomicBool,
) -> Option<(
    crate::toolpath::Toolpath,
    crate::machine::strategy_advisor::LoadRegime,
)> {
    // P35 (operator ruling 2026-11-16): the mode of the project switch,
    // through the one switch-to-mode rule (`FeedModulationSwitch::mode`,
    // the rule `modulate_simulation_trace` reads). With the switch off no
    // simulation changes a feed, so the advisor simulates nothing and the
    // caller times the planned path with its own feeds.
    let mode = context.feed_modulation.mode()?;
    // Modulate against the SAME kinematics + feed envelope
    // [`recommend_strategy`](crate::machine::strategy_advisor::recommend_strategy)
    // times the candidate with, so the optimized feeds are clamped to the
    // exact ceilings they're then timed against. `effective_kinematics`
    // (never `None` — falls back to the generic-wood-router profile) is
    // also why the advisor can optimize machines that carry no explicit
    // kinematics block, unlike the production post-sim pass.
    let kinematics = context.machine.effective_kinematics();
    // F002: the modulator caps a CUT, so it reads the cutting ceiling, as
    // the post-sim pass does. It read the travel rate here, so a candidate
    // could be modulated to cut at the rapid rate. Rapids keep the travel
    // rate, which `recommend_strategy` also times them at.
    // G-FEEDMAX: the op's `feed_max_rate` caps the candidate too, so the
    // advisor times the feeds the post-sim pass would give.
    // P20e: THE op ceiling (`MachineProfile::op_cutting_ceiling`).
    let max_feed = context.machine.op_cutting_ceiling(context.feed_max_rate);
    let rapid_feed = context.machine.travel_rate().mm_min().max(1.0);

    let cut_trace =
        simulate_candidate_isolated(context, Arc::clone(annotated), tool_cfg, operation, cancel)?;
    let toolpath_id = context.toolpath_id;
    // The envelope resolver skips a disabled toolpath, and it reads the
    // STORED operation and the STORED cutter — never the load-limited clone
    // this candidate plans. Both facts ride on the handle, so the band the
    // advisor modulates against is the band the post-sim gate reads.
    if !context.toolpath_enabled {
        return None;
    }
    // A2: a band row gives `ChiploadBand::new`, a point row gives
    // `ChiploadBand::point`. The sim pass reads the same target through
    // `tool_load::modulation_bands_for_session`.
    let band = crate::tool_load::chip_target_for_toolpath(
        &context.stock.material,
        context.stored_tool.as_ref()?,
        &context.stored_operation,
        toolpath_id,
        Some(&cut_trace),
    )?
    .modulation_band()?;
    // The advisor keeps its chipload-row gate (documented above, Q6): a
    // candidate with no band and no point is not load-optimizable, so it
    // times the raw path with the Suggest-warning regime. The SIM pass
    // goes bandless for the same toolpaths; see
    // `session/compute/simulation.rs::apply_adaptive_feed_modulation`.
    // ConstrainedMax @ feed scale 1.0 — the "bomber feeds" operating
    // point and the `SimulationOptions` default, so the advisor times the
    // same path the user gets after a default sim.
    let strategy = crate::dressup::feed_modulation::ModulationStrategy::ConstrainedMax;
    let feed_scale = 1.0;
    let (modulated, outcome) = modulate_annotated_against_trace(
        &FeedContext {
            material: &context.stock.material,
            machine: &context.machine,
            default_spindle_rpm: context.post.spindle_speed,
        },
        annotated.as_ref(),
        operation,
        tool_cfg,
        toolpath_id,
        &cut_trace,
        Some(band),
        kinematics,
        max_feed,
        rapid_feed,
        strategy,
        mode,
        feed_scale,
    )?;
    let regime = outcome
        // S11: an op with no feed has no regime to report.
        .build_summary(operation.feed_rate()?, feed_scale, strategy)
        .map(|s| regime_from_binding(&s))
        .unwrap_or(crate::machine::strategy_advisor::LoadRegime::Unconstrained);
    Some((modulated, regime))
}

/// The three session records the F-039 modulation core reads.
///
/// A struct rather than three positional arguments: the caller list is
/// already at the `too_many_arguments` ceiling, and two of the three are
/// borrowed records a positional signature lets a caller swap.
struct FeedContext<'a> {
    /// The stock material. It supplies Kc and the affine force
    /// coefficients.
    material: &'a crate::material::Material,
    /// The machine. It supplies the available power at the spindle speed.
    machine: &'a crate::machine::MachineProfile,
    /// The post's spindle speed, used when the operation carries none.
    default_spindle_rpm: u32,
}

/// Modulate ONE toolpath's per-move feeds against a simulation cut
/// trace, returning the modulated [`Toolpath`] and the raw
/// [`ModulationOutcome`] (per-move binding map + summary inputs).
///
/// This is the shared F-039 core consumed by two callers:
/// [`ProjectSession::apply_adaptive_feed_modulation`] (the production
/// post-sim pass, which stamps the result back onto the session's results)
/// and [`optimized_candidate`] (the strategy advisor, which times the
/// *modulated* path so it compares optimized candidates rather than raw
/// Suggest-feed ones). The session-side caller takes the method of the
/// same name, which reads the three records off `self` and delegates
/// here; the advisor reads them off its handle. One body, two doors.
/// Keeping the engagement aggregation + `ModulationContext` build in
/// one place is the anti-drift discipline of the unified load model
/// (`planning/UNIFIED_LOAD_MODEL_2026-06-18.md` §5) — the deflection
/// cap, power cap, and chipload band are derived here once.
///
/// Returns `None` when the op carries no usable RPM, has no moves, or
/// the modulator refuses (e.g. an empty engagement vector).
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn modulate_annotated_against_trace(
    context: &FeedContext<'_>,
    annotated: &crate::trace::toolpath_spans::AnnotatedToolpath,
    operation: &crate::compute::OperationConfig,
    tool_cfg: &ToolConfig,
    toolpath_id: ToolpathId,
    cut_trace: &crate::stock::simulation_cut::SimulationCutTrace,
    // `None` = bandless: the shared path modulates without a vendor
    // chipload band (machine ceiling + geometric plunge guard only),
    // per `planning/wanaka200_feeds_check_2026-09-19/IMPLEMENTATION_PLAN.md`
    // work item A.
    band: Option<crate::dressup::feed_modulation::ChiploadBand>,
    kinematics: crate::machine::kinematics::MachineKinematics,
    max_feed: crate::machine::CuttingCeilingMmMin,
    rapid_feed: f64,
    strategy: crate::dressup::feed_modulation::ModulationStrategy,
    // P32: cap only or full. The feeds of `annotated` are the dressed feeds.
    mode: crate::dressup::feed_modulation::ModulationMode,
    feed_scale: f64,
) -> Option<(
    crate::toolpath::Toolpath,
    crate::dressup::feed_modulation::ModulationOutcome,
)> {
    use crate::dressup::feed_modulation::{
        DeflectionLimitInputs, ModulationContext, PerMoveEngagement, PowerLimitInputs,
        adaptive_feed_modulate_with_materials,
    };

    let flute_count = tool_cfg.flute_count_planning().max(1);
    let spindle_rpm = operation
        .spindle_rpm()
        .unwrap_or(context.default_spindle_rpm);
    if spindle_rpm == 0 {
        return None;
    }
    let move_count = annotated.toolpath.moves.len();
    if move_count == 0 {
        return None;
    }

    // Stage 4 — planner-predicted engagement for the constructive
    // contour-spiral, in two layers:
    //
    //  (a) Per-move: the spiral's own leading-arc engagement (α/2π)
    //      computed on its clean 2D material grid, carried
    //      positionally on the AnnotatedToolpath and looked up by
    //      cut-move target. RDP simplification keeps a subset of the
    //      emitted points verbatim, so kept cut moves hit exactly.
    //  (b) Uniform fallback: the op's target engagement
    //      (stepover/diameter via the F1 leading-arc → radial-WOC
    //      bridge), used for cut moves whose position isn't in the
    //      sampler (arc-fit / lead-in points) and for the 2D
    //      Adaptive spiral op, which carries no 3D sampler.
    //
    // The dexel simulator's cylinder-side `radial_woc_fraction`
    // reads ~10× low for adaptive ops (CLAUDE.md), so modulation on
    // the sim scalar alone never lets the flat-load spiral run
    // faster. Per move we take `max(sim, planner)` so any genuine
    // spike the simulator *does* resolve still wins — never feeding
    // above the higher of the two estimates. Gated strictly to the
    // ContourSpiral strategy (`planner_uniform_engagement`): the
    // Agent / AgentSearch path has real
    // ~2.5× target engagement spikes that a planner floor would
    // dangerously over-feed. See
    // planning/ADAPTIVE_CLEARING_ALGO_REVIEW_2026-06-12.md §"Stage 4".
    // C2: the `planner_uniform_engagement` capability states the gate.
    // EXEMPT(M10)
    let is_contour_spiral = operation.capabilities().planner_uniform_engagement;
    let planner_uniform_woc: Option<f64> = if is_contour_spiral {
        operation.as_params().stepover().and_then(|s| {
            let r = tool_cfg.diameter * 0.5;
            (r > 0.0 && s > 0.0).then(|| {
                let f = crate::ops::adaptive_shared::target_engagement_fraction(s, r);
                crate::ops::adaptive_shared::radial_woc_fraction_from_leading_arc(f)
            })
        })
    } else {
        None
    };
    // Position key for the per-move planner-engagement lookup
    // (0.001 mm grid — far finer than the cut-point spacing).
    let pos_key = |p: &crate::geo::P3| -> (i64, i64, i64) {
        (
            (p.x * 1000.0).round() as i64,
            (p.y * 1000.0).round() as i64,
            (p.z * 1000.0).round() as i64,
        )
    };
    let planner_map: std::collections::HashMap<(i64, i64, i64), f64> =
        if is_contour_spiral && !annotated.produced.planner_engagement.is_empty() {
            annotated
                .produced
                .planner_engagement
                .iter()
                .map(|(p, f)| (pos_key(p), *f))
                .collect()
        } else {
            std::collections::HashMap::new()
        };

    // Aggregate per-move engagement (time-weighted mean over the
    // move's samples). Samples filter on `is_cutting` so air-cut
    // and rapid moves stay at default `(0.0, 0.0)` engagement —
    // the modulator skips them via its own `should_skip` /
    // zero-engagement short-circuits.
    let mut radial_num = vec![0.0_f64; move_count];
    let mut axial_num = vec![0.0_f64; move_count];
    // T-11: the absolute axial engagement in mm, carried alongside the
    // fraction. `axial_num` holds a fraction of the tool's FLUTE LENGTH, so
    // it cannot be turned back into a depth without the flute length. The
    // dexel already measures the millimetres; carry them rather than
    // re-derive them.
    let mut axial_mm_num = vec![0.0_f64; move_count];
    let mut weight_sum = vec![0.0_f64; move_count];
    for sample in &cut_trace.samples {
        if sample.toolpath_id != toolpath_id {
            continue;
        }
        if !sample.is_cutting {
            continue;
        }
        if sample.move_index >= move_count {
            continue;
        }
        let w = sample.segment_time_s.max(0.0);
        if w <= 0.0 {
            continue;
        }
        #[expect(
            clippy::indexing_slicing,
            reason = "move_index < move_count checked above."
        )]
        {
            radial_num[sample.move_index] += sample.engagement.radial_woc_fraction.max(0.0) * w;
            // C2: an unmeasured axial fraction contributes nothing but
            // still carries its time weight — byte-identical to the
            // pre-C2 `0.0` sentinel, and now visibly a choice. The
            // modulator's own `PerMoveEngagement` keeps a plain f64:
            // there, `0.0` legitimately means "air" (see its doc).
            axial_num[sample.move_index] +=
                sample.engagement.axial_doc_fraction.unwrap_or(0.0).max(0.0) * w;
            // T-11: the absolute reading, same time weighting. M4-A: this
            // is the ONE reader of the mean depth of a sample
            // (`axial_doc_mm`); every gate and every load cap reads
            // `axial_engagement_mm`.
            axial_mm_num[sample.move_index] += sample.axial_doc_mm.max(0.0) * w;
            weight_sum[sample.move_index] += w;
        }
    }
    let mut planner_lifted = vec![false; move_count];
    let mut engagements: Vec<PerMoveEngagement> = (0..move_count)
        .map(|i| {
            #[expect(clippy::indexing_slicing, reason = "i < move_count by construction.")]
            let w = weight_sum[i];
            if w <= 0.0 {
                return PerMoveEngagement::default();
            }
            #[expect(clippy::indexing_slicing, reason = "i < move_count by construction.")]
            let sim_radial = radial_num[i] / w;
            #[expect(clippy::indexing_slicing, reason = "i < move_count by construction.")]
            let axial = axial_num[i] / w;
            #[expect(clippy::indexing_slicing, reason = "i < move_count by construction.")]
            let axial_mm = axial_mm_num[i] / w;
            // Apply the planner engagement on lateral clearing /
            // finishing cuts only — entry helix, ramp, and linking
            // moves are not the spiral's flat-load wraps, so they
            // keep the sim-measured reading. Per-move sampler first,
            // uniform target floor as fallback; `max` with sim keeps
            // any genuine spike the simulator resolves.
            let m = annotated.toolpath.moves.get(i);
            let radial = if matches!(
                m.map(|m| m.intent),
                Some(crate::toolpath::MoveIntent::ClearingCut)
                    | Some(crate::toolpath::MoveIntent::FinishingCut)
            ) {
                let planner_woc = m
                    .and_then(|m| planner_map.get(&pos_key(&m.target)).copied())
                    .map(crate::ops::adaptive_shared::radial_woc_fraction_from_leading_arc)
                    .or(planner_uniform_woc);
                match planner_woc {
                    Some(pw) => sim_radial.max(pw),
                    None => sim_radial,
                }
            } else {
                sim_radial
            };
            // P20g: the planner floor lifted the width; the mean binds too.
            #[expect(clippy::indexing_slicing, reason = "i < move_count by construction.")]
            {
                planner_lifted[i] = radial > sim_radial;
            }
            PerMoveEngagement {
                radial_woc_fraction: radial,
                axial_doc_fraction: axial,
                mean_axial_mm: axial_mm,
                thinning_lift: None,
            }
        })
        .collect();

    // F-039 — wire optional deflection + power constraint
    // inputs. Material + tool data is enough to recover Kc,
    // stickout, engagement diameter, and Young's modulus; the
    // machine's rated `power_at_rpm` gives the available power
    // (ruling R4 Q2, 2026-09-24: no fraction).
    let material = context.material;
    // F029: no modulation for a tool outside its domain (`None` = the
    // toolpath keeps its feeds). The tool doors refuse such a tool first.
    let tool_def = crate::compute::cutter::build_cutter(tool_cfg).ok()?;
    // P11b2: the radial chip-thinning lift of each move, the MINIMUM over
    // its cutting samples of the gate's own per-sample lift
    // (`tool_load::display::sample_thinning_lift` at the measured arc). With
    // the minimum, a move the modulator holds at `band.max x lift` gives a
    // peak chip at or below the band max at every sample the gate reads.
    //
    // Feeds contract P20g (lead rulings 1-3, 2026-11-09): the side table of
    // the sample engagements, one entry per move, built by the gates' own
    // builders: `Engagement::from_sample` (the power gate) and
    // `tool_load::deflection::sample_engagement` (the deflection gate and the
    // force card). The modulator's power, deflection and force-budget caps of
    // a move are the minimum over these samples. One population for the lift
    // and the table: the move's samples that remove material, the samples
    // the gates judge (P29-6 6d: every group; cleanup, link and entry
    // samples bind). A move with no such sample keeps its
    // pre-P20g reading: the lift over all its cutting samples, and the mean
    // engagement.
    // P29-3: the thinning rule of the op's body cut.
    let radial_thinning = operation
        .cuts(&crate::feeds::entry_rule::ConfiguredEntry::registry_default(operation))
        .body_facts()
        .thins_chip();
    let mut sample_engagements: Vec<crate::dressup::feed_modulation::MoveSampleEngagements> =
        planner_lifted
            .iter()
            .map(
                |&mean_binds| crate::dressup::feed_modulation::MoveSampleEngagements {
                    samples: Vec::new(),
                    mean_binds,
                },
            )
            .collect();
    let mut steady_lift: Vec<Option<f64>> = vec![None; move_count];
    let mut any_lift: Vec<Option<f64>> = vec![None; move_count];
    let min_into = |slot: Option<&mut Option<f64>>, lift: f64| {
        if let Some(v) = slot {
            *v = Some(v.map_or(lift, |prev| prev.min(lift)));
        }
    };
    for sample in &cut_trace.samples {
        if sample.toolpath_id != toolpath_id || !sample.is_cutting {
            continue;
        }
        let lift =
            crate::tool_load::display::sample_thinning_lift(sample, &tool_def, radial_thinning);
        if let Some(lift) = lift {
            min_into(any_lift.get_mut(sample.move_index), lift);
        }
        if !sample.removes_material() {
            continue;
        }
        if let Some(lift) = lift {
            min_into(steady_lift.get_mut(sample.move_index), lift);
        }
        let entry = crate::dressup::feed_modulation::SampleEngagement::of_sample(sample, &tool_def);
        if (entry.power.is_some() || entry.force.is_some())
            && let Some(m) = sample_engagements.get_mut(sample.move_index)
        {
            m.samples.push(entry);
        }
    }
    for ((e, steady), any) in engagements.iter_mut().zip(&steady_lift).zip(&any_lift) {
        e.thinning_lift = steady.or(*any);
    }
    // Use the per-toolpath max axial DOC from the cut trace
    // as the deflection / power reference; falls back to
    // diameter when unavailable (no cutting samples → no
    // constraint active).
    let max_axial = cut_trace
        .samples
        .iter()
        .filter(|s| s.toolpath_id == toolpath_id && s.is_cutting)
        .map(|s| s.axial_engagement_mm.max(0.0))
        .fold(0.0_f64, f64::max);
    let nominal_axial = if max_axial > 0.0 { max_axial } else { 0.0 };
    // P11a (the open P9 diameters): each cap builds the engagement of a
    // move at the engaged diameter of THAT move's depth
    // (`feeds::effective_diameter`), not at the toolpath's peak depth.
    let cutter = crate::dressup::feed_modulation::ModulationCutter {
        geometry: tool_cfg.geometry_hint(),
        diameter_mm: tool_cfg.diameter,
        // P22-0c-6b: the body's cutting cap (ruling 1).
        max_cut_diameter_mm: tool_def.body().max_cut_diameter_mm(),
        helix_deg: tool_cfg.helix_deg,
    };
    let machine_profile = context.machine;
    let available_kw = machine_profile.power_at_rpm(spindle_rpm as f64);
    // P32 (operator ruling 2026-11-15, "Warn only"): the scope is
    // `Advisory` while the basis of the budget does not gate an export, so
    // the modulator then has no force-budget arm.
    // Feeds contract P16 item 7 (D6): the force-budget limit applies only
    // where the depth gate applies the force budget. Both read the one rule:
    // P29-3, the depth limit of the op's body cut (`OperationConfig::cuts`),
    // with the machine's numbers (`RigidityProfile::force_budget_of`, the one
    // door from the facts of a cut to its force budget, P29-11 L-5).
    let depth_cap_rule = machine_profile
        .rigidity
        .force_budget_of(
            operation
                .cuts(&crate::feeds::entry_rule::ConfiguredEntry::registry_default(operation))
                .body_facts(),
        )
        .ok();
    // P16 item 7: set when a material in scope has no force line; the move
    // summary then states `FORCE_BUDGET_NO_FORCE_LINE_NOTE`.
    let force_budget_note: std::cell::Cell<Option<&'static str>> = std::cell::Cell::new(None);
    // The deflection and power caps of one material. Materials without a
    // force line disable both constraints in the constrained-max solver;
    // the solver falls through to chipload + machine + kinematics caps.
    // See `Material::force_line`. S6: the toolpath's material and each own
    // material read this one builder.
    let force_inputs = |material: &crate::material::Material| {
        let line_opt = material.force_line().ok();
        // Feed-aware deflection cap: the optimizer solves its feed cap
        // from the SAME engaged-edge force (P11a) and integrated beam
        // compliance the post-sim deflection gate uses, so the two
        // agree on a cut. Compliance is δ-per-newton at the toolpath's
        // peak axial DOC; deflection is linear in force so one scalar
        // suffices.
        // F082: the one compliance assembly the inspector also reads.
        let deflection_inputs = line_opt.and_then(|line| {
            let compliance = crate::tool_load::deflection::tip_compliance_mm_per_n(
                &tool_def,
                max_axial.max(0.0),
            )?;
            Some(DeflectionLimitInputs {
                line,
                cutter,
                compliance_mm_per_n: compliance,
                // EXEMPT(P28-16)
                max_tip_deflection_mm: crate::tool_load::deflection::EXCEEDS_BOUND_MM,
            })
        });
        let power_inputs = match line_opt {
            Some(line) if available_kw > 0.0 => Some(PowerLimitInputs {
                // S2-9 (2026-05-31): pass the force line; the solver applies
                // its grain factor internally so this site doesn't
                // re-encode the multiplier.
                line,
                // K7: the cutter's own section in the power cap; P11a: the
                // engaged diameter at the move depth.
                cutter,
                available_kw,
            }),
            _ => None,
        };
        let force_budget =
            crate::dressup::feed_modulation::ForceBudgetScope::of(depth_cap_rule, line_opt, cutter);
        if let Some(note) = force_budget.note() {
            force_budget_note.set(Some(note));
        }
        (deflection_inputs, power_inputs, force_budget.inputs())
    };
    let (deflection_inputs, power_inputs, force_budget_inputs) = force_inputs(material);

    // S6: the material of each move, through the one helper
    // (`SimulationCutTrace::effective_material_for_slot`) on the move's
    // main slot by time weight. Empty when no stock change asks for its
    // own material: every move then reads the context, as before S6.
    let move_materials = if cut_trace.has_own_material_slots() {
        move_materials_for(
            cut_trace,
            toolpath_id,
            move_count,
            material,
            |own: &crate::material::Material| {
                let (deflection_inputs, power_inputs, force_budget_inputs) = force_inputs(own);
                crate::dressup::feed_modulation::OwnMaterialInputs {
                    chipload_band: crate::tool_load::chip_target_for_toolpath(
                        own,
                        tool_cfg,
                        operation,
                        toolpath_id,
                        Some(cut_trace),
                    )
                    .and_then(|t| t.modulation_band()),
                    deflection_inputs,
                    power_inputs,
                    force_budget_inputs,
                }
            },
        )
    } else {
        Vec::new()
    };

    let ctx = ModulationContext {
        spindle_rpm: spindle_rpm as f64,
        flute_count,
        cutting_ceiling: max_feed,
        rapid_feed_mm_min: rapid_feed,
        chipload_band: band,
        // P11b2: the op's own thinning rule, the one Suggest reads.
        radial_thinning,
        kinematics: &kinematics,
        strategy,
        mode,
        feed_scale,
        deflection_inputs,
        power_inputs,
        force_budget_inputs,
        // P20g: the per-move sample engagements (the side table).
        sample_engagements: &sample_engagements,
        nominal_axial_doc_mm: nominal_axial,
        // The entry feed rule of the operation (O1 and the ramp rule), the
        // rule the generation stage applies too. S11: an op with no usable
        // plunge rate has no rule and nothing to modulate.
        entry_feed: Some(crate::feeds::entry_rule::EntryFeedRule::of_op(operation).ok()?),
    };

    let mut modulated_toolpath = annotated.toolpath.clone();
    let mut outcome = adaptive_feed_modulate_with_materials(
        &mut modulated_toolpath,
        &engagements,
        &move_materials,
        &ctx,
    )
    .ok()?;
    if let Some(note) = force_budget_note.get() {
        outcome.notes.push(note);
    }
    Some((modulated_toolpath, outcome))
}

/// S6: the modulator material of each move of `toolpath_id`. The main slot
/// of a move is the slot with the most cutting time over its samples; the
/// one helper (`SimulationCutTrace::effective_material_for_slot`) turns it
/// into the stock material, an own material (`own_inputs` builds its band
/// and caps) or "not judged".
fn move_materials_for(
    cut_trace: &crate::stock::simulation_cut::SimulationCutTrace,
    toolpath_id: ToolpathId,
    move_count: usize,
    stock: &crate::material::Material,
    own_inputs: impl Fn(
        &crate::material::Material,
    ) -> crate::dressup::feed_modulation::OwnMaterialInputs,
) -> Vec<crate::dressup::feed_modulation::MoveMaterial> {
    use crate::dressup::feed_modulation::MoveMaterial;
    use crate::stock::cut_as::EffectiveMaterial;
    use crate::stock::material_slot::{MATERIAL_SLOT_CAPACITY, MaterialSlot};

    let mut weights = vec![[0.0_f64; MATERIAL_SLOT_CAPACITY]; move_count];
    for sample in &cut_trace.samples {
        if sample.toolpath_id != toolpath_id || !sample.is_cutting {
            continue;
        }
        let w = sample.segment_time_s.max(0.0);
        let slot = sample.material_slot.index().min(MATERIAL_SLOT_CAPACITY - 1);
        if let Some(per_slot) = weights.get_mut(sample.move_index)
            && let Some(v) = per_slot.get_mut(slot)
        {
            *v += w;
        }
    }
    weights
        .iter()
        .map(|per_slot| {
            let mut main = 0_usize;
            for (i, &w) in per_slot.iter().enumerate() {
                if per_slot.get(main).is_some_and(|&m| w > m) {
                    main = i;
                }
            }
            let slot = MaterialSlot(u8::try_from(main).unwrap_or(0));
            match cut_trace.effective_material_for_slot(slot, stock) {
                EffectiveMaterial::Judged(m) if m == stock => MoveMaterial::Toolpath,
                EffectiveMaterial::Judged(own) => MoveMaterial::Own(Box::new(own_inputs(own))),
                EffectiveMaterial::NotJudged(_) => MoveMaterial::NotJudged,
            }
        })
        .collect()
}

/// The two session records a [`SimulationRequest`] assembly reads.
///
/// A struct rather than two positional arguments: both are borrowed
/// records and a positional signature is how two adjacent references get
/// swapped.
struct SimRequestContext<'a> {
    machine: &'a crate::machine::MachineProfile,
    post: &'a crate::gcode::PostConfig,
}

/// Build one [`SimulationRequest`] from an already-assembled `groups` +
/// `resolution` pair.
///
/// Both callers — [`ProjectSession::run_simulation`] and
/// `simulate_candidate_isolated` — go through the identical stock-frame /
/// rapid-feed-ternary / kinematics-map shape (S.12 dedup); only these knobs
/// differ. Neither one has a metric knob: every simulation captures the
/// cut trace and the arc engagement (operator ruling 2026-10-02, "always
/// capture").
///
/// Mesh on request: THE batch statement. Every session request is
/// [`SimReads::Batch`](crate::compute::simulate::SimReads::Batch): no
/// display mesh and no per-vertex deviations. Only the GUI lane builder
/// (`core_simulation_request` in `rs_cam_viz`) writes `Viewer`.
///
/// - `readers`: the stocks a reader reads after the run (kept grids,
///   stage 2). The session passes `ProjectSession::batch_readers`; the
///   isolated path reads only the trace and passes `BatchReaders::none`.
///
/// - `use_predicted_feed_in_gates`: `run_simulation` mirrors
///   `SimulationOptions::use_predicted_feed_in_gates`; the isolated path
///   force-disables it, since it evaluates candidates *before* any
///   feed-modulation pass exists to populate a predicted-feed map.
fn build_sim_request(
    context: &SimRequestContext<'_>,
    groups: Vec<SimGroupEntry>,
    stock_bbox: BoundingBox3,
    resolution: f64,
    use_predicted_feed_in_gates: bool,
    readers: crate::compute::simulate::BatchReaders,
) -> SimulationRequest {
    let machine = context.machine;
    let post = context.post;
    SimulationRequest {
        groups,
        stock_bbox,
        stock_top_z: stock_bbox.max.z,
        resolution,
        spindle_rpm: post.spindle_speed,
        rapid_feed_mm_min: post.rapid_feed_mm_min(machine),
        reads: crate::compute::simulate::SimReads::Batch { readers },
        kinematics: machine
            .kinematics
            .map(|kin| crate::compute::simulate::KinematicsContext {
                kinematics: kin,
                max_feed_mm_min: machine.max_feed_mm_min.max(1.0),
                use_predicted_feed_in_gates,
            }),
    }
}

/// Simulate a single throwaway toolpath in isolation (one setup group, one
/// entry) and return its cut trace, with arc-engagement capture on so the
/// per-move engagement the modulator needs is present.
///
/// The strategy advisor evaluates candidate strategies that are not (yet)
/// persisted in `ProjectSession::results`. It holds no session, so every
/// read rides on the captured [`AdvisorContext`]: the toolpath's own id and
/// name, the stock frame, the setup frame and the post dials.
fn simulate_candidate_isolated(
    context: &AdvisorContext,
    annotated: Arc<crate::trace::toolpath_spans::AnnotatedToolpath>,
    tool_cfg: &ToolConfig,
    operation: &crate::compute::OperationConfig,
    cancel: &AtomicBool,
) -> Option<Arc<crate::stock::simulation_cut::SimulationCutTrace>> {
    if annotated.toolpath.moves.len() < 2 {
        return None;
    }
    let stock_bbox = context.stock_bbox;
    let setup_ctx = &context.setup_ctx;
    let direction = crate::compute::simulate::group_stock_cut_direction(setup_ctx.face_up);

    // F029: no candidate trace for a tool outside its domain.
    let (tool_def, flute_count, tool_summary) =
        crate::compute::simulate::entry_tool_fields(tool_cfg).ok()?;
    let entry = SimToolpathEntry {
        // H1: a candidate reads no shoe plan; the advisor reads no
        // collision either. The fixed head keeps the entry honest.
        head: crate::machine::head::HeadFit::fixed(&context.machine.head),
        id: context.toolpath_id,
        name: context.toolpath_name.clone(),
        annotated,
        tool: tool_def,
        tool_id: tool_cfg.id,
        flute_count,
        tool_summary,
        semantic_trace: None,
        spindle_rpm: operation.spindle_rpm(),
        metrics_not_applicable: false,
        drill_op: None,
        operation_config_hash: crate::compute::simulate::hash_operation_config(operation),
    };
    let local_stock_bbox = setup_ctx.sim_local_stock_bbox();
    let groups = vec![SimGroupEntry {
        toolpaths: vec![entry],
        direction,
        local_stock_bbox,
        // The handle OWNS its setup context and the job reads it by
        // reference, so the transform is cloned rather than moved.
        // `SetupTransformInfo` is `Clone` and not `Copy`.
        local_to_global: setup_ctx.local_to_global.clone(),
        phantom_prior_stock: None,
        stock_changes: Vec::new(),
        // K1: this run captures the engagement for the feed modulation
        // only. The project simulation checks the obstacles.
        obstacles: Ok(Arc::default()),
    }];
    let resolution = auto_resolution_for_groups(&groups, &stock_bbox);
    // The request is `Batch` (`build_sim_request`): engagement capture
    // needs no display mesh. Predicted-feed gates force-off (no modulation pass has run yet to
    // populate a predicted-feed map). See `build_sim_request`'s doc comment
    // for the full rationale.
    let request = build_sim_request(
        &SimRequestContext {
            machine: &context.machine,
            post: &context.post,
        },
        groups,
        stock_bbox,
        resolution,
        false,
        crate::compute::simulate::BatchReaders::none(),
    );
    // Sim perf item C: this run is not a session command and reads no
    // memory room. Its cell comes from the `Auto` rule, so a policy cap
    // bounds its grid; over that cap it gives no trace, as on any failure.
    let need = crate::budget::estimate::SimulationNeed::of_request(&request);
    let admission = crate::budget::estimate::Admission::under_policy_cap(&need)?;
    run_simulation(&request, admission, cancel).ok()?.cut_trace
}

impl ProjectSession {
    /// Start a generation of toolpath `index` — step (i) of the
    /// `generate_toolpath` job.
    ///
    /// [`ProjectSession::start`] is the public door; this is the arm
    /// behind it. The method holds `&mut self` and is meant to run on the
    /// frame loop. It does, in order:
    ///
    /// 1. drops the cached result (G-STICKYEMPTY), then reads the cancel
    ///    flag: a pre-set flag reports `Cancelled` before any refusal;
    /// 2. runs the rest-machining and boundary preconditions, so a
    ///    refusal appears at SUBMIT time and not on the worker thread;
    /// 3. resolves every generation input through
    ///    [`Self::resolve_generation_inputs`], the one producer;
    /// 4. captures into a [`GenContext`] every session read the tail of
    ///    the generation makes;
    /// 5. stamps the toolpath's revision, read AFTER the drop.
    ///
    /// The handle it answers is the whole input of step (ii), so
    /// [`execute_job`] reads no session.
    ///
    /// **The drop moves no revision.** `self.results.remove` is what this
    /// method calls, the same call the monolith made; `drop_result` is
    /// the door that bumps, and a generation is not an edit of the
    /// inputs. So `revision` here is the revision the toolpath already
    /// carried, and a generation that nothing interrupts adopts cleanly.
    pub(crate) fn start_generate_toolpath(
        &mut self,
        index: usize,
        cancel: &AtomicBool,
    ) -> Result<GenerateToolpathHandle, SessionError> {
        // G-STICKYEMPTY: drop the cached result FIRST, on every path.
        //
        // [`Self::insert_result`] already states the invariant this restores
        // — `results[idx]` is either absent (stale / never generated) or a
        // result produced from the CURRENT config — but nothing enforced it
        // for a generation that did not finish. Every failure exit below
        // (the two preconditions, `resolve_generation_inputs`'s `?`, the
        // generator's own `Err`, and the empty-generation refusal) used to
        // leave the PREVIOUS parameter set's toolpath cached and readable
        // as if it were this configuration's answer.
        //
        // That is not merely untidy: `PhantomPriorStockScan` asks only "has
        // this been generated?", so a stale result makes a pending
        // `FromRemainingStock` op look generated, which withholds the
        // phantom prior-stock snapshot that is the only thing able to
        // unblock it — the op then cannot regenerate until the project is
        // reloaded, no matter what its parameters are put back to.
        //
        // The GUI worker path already did exactly this at submit time
        // (`rt.result = None` in `submit_toolpath_compute`); this makes the
        // core path agree rather than being the odd one out.
        let _ = self.results.remove(&index);

        // Cancel first (the dispatch prologue's rule,
        // `compute/execute/prologue.rs`): a pre-set flag reports the
        // dispatch's cancel text before any precondition below refuses.
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(SessionError::Operation(
                crate::compute::execute::OperationError::Cancelled,
            ));
        }

        // Rest-machining precondition, checked BEFORE any geometry work so we fail
        // fast and NEVER fall back to fresh stock: a `FromRemainingStock` op must
        // have a simulated remaining-stock snapshot. Absent it (no prior simulation,
        // or the predecessor changed since the last sim), error out — a fine rest
        // tool seeded with fresh stock clears the whole part instead of the leftover
        // (unbounded compute + wrong result; the 6mm→1mm runaway that motivated this).
        {
            let tc = self
                .toolpath_configs
                .get(index)
                .ok_or(SessionError::ToolpathNotFound(index))?;
            // G-RESTRES / G-RESTSTALE: the snapshot must be CURRENT, not
            // merely present — at the project's cell, over the results the
            // project holds now. A present-but-stale snapshot is refused
            // exactly as a missing one is.
            if tc.stock_source == crate::session::StockSource::FromRemainingStock
                && let Err(miss) = self.snapshot_is_current(tc.id)
            {
                return Err(SessionError::OperationFailed(format!(
                    "'{}' is set to use remaining stock (rest machining) but no current \
                     simulated remaining-stock snapshot is available: {}. Run a simulation of \
                     the preceding operations first, then regenerate — or set the stock source \
                     to Fresh if this is the first operation. (Refusing to fall back to fresh \
                     stock: a fine tool would clear the whole part instead of the leftover.)",
                    tc.name,
                    miss.describe()
                )));
            }
        }

        // DerivedRestRegions boundary precondition (P2.2), same shape and
        // same reasoning as the FromRemainingStock check above: checked
        // BEFORE any geometry work so we fail fast with a message naming
        // exactly what's missing, rather than silently clipping against
        // stale/absent regions (or against nothing at all).
        {
            let tc = self
                .toolpath_configs
                .get(index)
                .ok_or(SessionError::ToolpathNotFound(index))?;
            if tc.boundary.enabled
                && let crate::compute::config::BoundarySource::DerivedRestRegions {
                    source_toolpath_id,
                } = &tc.boundary.source
            {
                self.resolve_derived_rest_region_polys(index, *source_toolpath_id)?;
                // D53: the regions are tool-centre positions of the source's
                // tool (D48); a larger tool on them must not cross the
                // source's boundary.
                self.refuse_larger_rest_consumer(index, *source_toolpath_id)?;
            }
            // Selection: the same fail-fast rule. A selection that names
            // a missing model or resolves to no closed region refuses
            // before geometry work, and the message names the models.
            if tc.boundary.enabled
                && let crate::compute::config::BoundarySource::Selection { selection, holes } =
                    &tc.boundary.source
            {
                self.resolve_boundary_selection_polys(index, selection, *holes)?;
            }
        }

        self.capture_generate_handle(index, cancel)
    }

    /// Steps 3 to 5 of [`Self::start_generate_toolpath`]: resolve the
    /// inputs, capture the context, stamp the revision. It reads the
    /// session only, so the on-demand fresh twin
    /// ([`Self::compare_rest_with_fresh`]) builds its handle here too and
    /// keeps the stored result.
    pub(crate) fn capture_generate_handle(
        &self,
        index: usize,
        cancel: &AtomicBool,
    ) -> Result<GenerateToolpathHandle, SessionError> {
        // S11: no op cuts a stock whose thickness is not set, and an op
        // with a value that is not set (a depth, then the feeds) refuses
        // before any work, with the generator's own sentence (the prologue
        // gives the same one). The floor refuses in the heights door, which
        // `resolve_generation_inputs` runs.
        if let Some(text) = self.stock_thickness_refusal() {
            return Err(SessionError::InvalidParam(text));
        }
        if let Some(not_set) = self
            .toolpath_configs
            .get(index)
            .ok_or(SessionError::ToolpathNotFound(index))?
            .operation
            .not_set()
            .filter(|not_set| not_set.kind == crate::compute::not_set::NotSetKind::Depth)
        {
            return Err(crate::compute::OperationError::NotSet(not_set).into());
        }
        let inputs = self.resolve_generation_inputs(index, cancel)?;

        // Re-borrow the config for the recorder labels and for every dial
        // the generation tail reads. The resolved bundle owns everything
        // else; this borrow touches only `self.toolpath_configs`.
        //
        // The five operation dials below come from `tc.operation`. The
        // resolver patches no config copy since W6.5, so it equals
        // `inputs.operation`.
        let tc = self
            .toolpath_configs
            .get(index)
            .ok_or(SessionError::ToolpathNotFound(index))?;

        // B19: only an op that reads the machined stock captures a snapshot.
        // A `Fresh` op reads only the board, so no stage of its generation
        // sees the session history. G-RESTSTALE: a snapshot that is not
        // current is not read at all.
        // P2: the snapshot is the simulation's or the plan's, by THE read
        // rule (`current_prior_snapshot`).
        let snapshot = if tc.stock_source.reads_machined_stock() {
            self.current_prior_snapshot(tc.id).ok()
        } else {
            None
        };
        let prior_stock = snapshot.map(|(stock, _)| Arc::clone(stock));
        let source_stock = snapshot.map(|(_, source)| source.clone());

        // P1 W4a: the link stage's surface-link-vs-retract decision costs
        // candidates against the real machine envelope. The one builder;
        // a machine edit compares it to find the results it stales (B7).
        let link_kinematics = Some(self.machine.link_kinematics());

        // The POST-generation clip's own region set. The monolith resolved
        // it after the generator ran; the handle carries it instead, so the
        // executor holds no session.
        let post_clip_regions = self.post_clip_regions(&tc.name, index, &inputs, cancel)?;

        // G-BOUNDCOLLAPSE (operator ruling 2026-10-28): a boundary that
        // collapses refuses here, with the op named. Before, the clip got an
        // empty set and passed the toolpath through UNCLIPPED. The read door
        // `boundary_collapse` gives the same answer. D2: an op that the
        // session never clips (Pin Drill) does not refuse.
        if tc
            .operation
            .capabilities()
            .territory_xy
            .session_clip_applies()
            && let Some(collapse) = Self::boundary_collapse_of(
                &tc.name,
                &inputs,
                post_clip_regions.as_deref().map(Vec::as_slice),
            )?
        {
            return Err(SessionError::OperationFailed(collapse.message()));
        }

        // S11: an op with a value that is not set (a depth, then a
        // required tool fact (D12), then the feeds) refuses here, before
        // any work, with the generator's own sentence (the prologue gives
        // the same one).
        if let Some(not_set) = tc.operation.not_set_for_tool(&inputs.tool) {
            return Err(crate::compute::OperationError::NotSet(not_set).into());
        }
        let feeds = tc
            .operation
            .cut_feeds()
            .map_err(crate::compute::OperationError::from)?;
        let context = GenContext {
            toolpath_name: tc.name.clone(),
            op_label: tc.operation.label(),
            stock_source: tc.stock_source,
            dressups: tc.dressups.clone(),
            rest_analysis: tc.rest_analysis.clone(),
            debug_options: tc.debug_options,
            entry_probe_leave: tc.operation.capabilities().entry_probe.leave_mm(),
            feed_rate: feeds.feed_rate,
            plunge_rate: feeds.plunge_rate,
            // G-RAMPCLAMP: the entry never runs faster than the cut feed.
            ramp_feed_rate: tc.operation.entry_feed_rate(),
            transform_capabilities: tc.operation.capabilities().transform,
            entry_contract: tc.operation.op_type().registry_entry().entry,
            territory_xy: tc.operation.capabilities().territory_xy,
            prior_stock,
            source_stock,
            link_kinematics,
            op_cutting_ceiling: self.machine.op_cutting_ceiling(tc.dressups.feed_max_rate),
            material: self.stock.material.clone(),
            post_clip_regions,
            toolpath_id: tc.id,
            feeds_provenance: tc.feeds_provenance.clone(),
        };

        Ok(GenerateToolpathHandle {
            index,
            revision: self.toolpath_revision_at(index),
            inputs,
            context,
        })
    }

    /// Generate a single toolpath by index.
    ///
    /// The method runs the three steps of the `generate_toolpath` job
    /// INLINE: [`Self::start`], then [`execute_job`], then
    /// `apply(Command::AdoptResult { .. })`. The monolith this replaces
    /// is split, not wrapped — the same three functions the GUI worker
    /// lane runs, in the same order.
    ///
    /// It holds `&mut self` across all three, so nothing can move the
    /// revision between the capture and the adopt: the adopt on this
    /// door cannot report a stale completion.
    ///
    /// The CLI takes this door for every generation
    /// (`crates/rs_cam_cli/src/{run,job,project,smoke}.rs`), so the CLI
    /// runs the three steps too.
    #[instrument(skip(self, cancel))]
    pub fn generate_toolpath(
        &mut self,
        index: usize,
        cancel: &AtomicBool,
    ) -> Result<&ToolpathComputeResult, SessionError> {
        // W1: a refusal of this door is recorded at the current revision,
        // as the GUI drain records it through `ForgetResult`, so the run
        // state reads `Failed` on every surface.
        if let Err(error) = self.generate_toolpath_steps(index, cancel) {
            // A cancel is no refusal; an unknown index has no record.
            let cancelled = cancel.load(std::sync::atomic::Ordering::Relaxed);
            if !cancelled && !matches!(error, SessionError::ToolpathNotFound(_)) {
                self.record_run_refusal(index, Some(error.to_string()));
            }
            return Err(error);
        }
        #[expect(
            clippy::indexing_slicing,
            reason = "the steps inserted at this key: their adopt refuses and returns an error when the index names no toolpath or the revision moved, and neither can happen under one `&mut self`."
        )]
        Ok(&self.results[&index])
    }

    /// The three steps of [`Self::generate_toolpath`].
    fn generate_toolpath_steps(
        &mut self,
        index: usize,
        cancel: &AtomicBool,
    ) -> Result<(), SessionError> {
        // `start` answers the handle of the row it was handed, so the
        // other arm cannot happen. It is spelled out rather than wildcarded
        // because that is what makes a new `Job` row stop this door from
        // compiling until someone reads it.
        let JobHandle::GenerateToolpath(handle) = self.start(
            Job::GenerateToolpath(GenerateToolpathArgs { index }),
            cancel,
        )?
        else {
            return Err(SessionError::Operation(
                crate::compute::execute::OperationError::Internal(
                    "the generate_toolpath job answered another row's handle".to_owned(),
                ),
            ));
        };
        // The core door reports to nothing and records no per-dressup
        // item, which is what it did before the observer existed.
        let result = execute_job(&handle, &GenObserver::none(), cancel)?;
        let _ = self.apply(Command::AdoptResult(AdoptResultArgs {
            index: handle.index,
            revision: handle.revision,
            result: Box::new(result),
        }))?;
        Ok(())
    }

    // ── Analysis ───────────────────────────────────────────────────
}

/// Compute auto-resolution from simulation groups and stock bbox.
///
/// The smallest tool radius over the simulated groups goes into the ONE
/// `Auto` tool rule, `rest_stock::auto_tool_rule_for_radius` (B2). This
/// function only chooses the radius set: the tools of the groups, not of
/// every enabled operation.
fn auto_resolution_for_groups(groups: &[SimGroupEntry], stock_bbox: &BoundingBox3) -> f64 {
    use crate::tool::MillingCutter as _;

    let min_radius = groups
        .iter()
        .flat_map(|g| g.toolpaths.iter())
        .map(|entry| entry.tool.radius())
        .fold(f64::INFINITY, f64::min);

    super::rest_stock::auto_tool_rule_for_radius(min_radius, stock_bbox)
}

#[cfg(test)]
mod tests;
