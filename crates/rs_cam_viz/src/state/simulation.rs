// The P4 split moved three method groups of `impl SimulationState` into
// children. An inherent impl in a child still produces
// `SimulationState::method(..)`, so no name needs a re-export.
pub mod force_field;
mod issue_triage;
mod playback_state;
pub use playback_state::LocatedHolderCollision;
mod semantic_trace;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use super::job::SetupId;
use super::runtime::GuiState;
use super::toolpath::ToolpathId;
use rs_cam_core::dexel_stock::TriDexelStock;
use rs_cam_core::feeds::envelope::SafeEnvelope;
use rs_cam_core::session::{LoadReportStamp, TriageSessionKey};
use rs_cam_core::stock::collision::{CollisionReport, RapidCollision};
use rs_cam_core::stock::simulation_cut::{SimulationCutSample, SimulationCutTrace};
use rs_cam_core::stock::stock_mesh::StockMesh;
use rs_cam_core::tool_load::cut_force::CutPoint3;
use rs_cam_core::tool_load::verdict::CriterionKind;
use rs_cam_core::tool_load::{
    DistributionMetric, DistributionOutcome, GateEnv, ToleranceBands, ToolpathLoadVerdict,
};
use rs_cam_core::trace::semantic_trace::{ToolpathSemanticItem, ToolpathSemanticTrace};
use rs_cam_core::trace::toolpath_spans::SpanId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolpathTraceAvailability {
    None,
    Semantic,
    Performance,
    PerformanceAndSemantic,
    Partial,
}

/// **P29-10z (lead ruling Q2): THE feed modulation of the GUI and MCP
/// simulation run.** The adopt step modulates with it
/// (`controller/events/compute.rs`) while the feed modulation switch of the
/// project is cap only or full (`ProjectSession::feed_modulation`, operator
/// rulings 2026-11-15; the switch states the mode, core reads it); MCP runs its simulation through the GUI. P30-2: the limit rows no longer read this constant: each toolpath
/// reads the modulation that its stored result records
/// (`ProjectSession::run_modulation_of`).
pub const FEED_MODULATION: rs_cam_core::session::FeedModulation =
    rs_cam_core::session::FeedModulation {
        strategy: rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        feed_scale: 1.0,
    };

#[derive(Debug, Clone)]
pub struct ActiveSemanticItem {
    pub toolpath_id: ToolpathId,
    pub boundary_index: usize,
    pub local_move: usize,
    pub item: ToolpathSemanticItem,
    pub ancestry: Vec<ToolpathSemanticItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationTraceTarget {
    pub toolpath_id: ToolpathId,
    pub move_index: usize,
    pub semantic_item_id: Option<u64>,
    pub debug_span_id: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationIssueKind {
    Hotspot,
    Annotation,
    AirCut,
    LowEngagement,
    RapidCollision,
    HolderCollision,
}

/// Where the Warnings tab lists an issue kind (F189).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueCluster {
    /// A "Must address" row, in `rank` order (0 first).
    MustAddress { rank: u8 },
    /// An "Informational" row: a share of runtime, not a defect count.
    Informational,
}

impl SimulationIssueKind {
    /// The cluster of this kind. The match is exhaustive: a new kind does
    /// not compile until it names its cluster. R-4 (census §3.5 D3) found
    /// `Annotation` in neither of the two hand lists this replaces, so the
    /// panel dropped it in silence.
    #[must_use]
    pub const fn cluster(self) -> IssueCluster {
        match self {
            Self::RapidCollision => IssueCluster::MustAddress { rank: 0 },
            Self::HolderCollision => IssueCluster::MustAddress { rank: 1 },
            Self::Hotspot => IssueCluster::MustAddress { rank: 2 },
            // A curated, generator-authored note: beside the must-address
            // rows, last, so it cannot outrank a collision.
            Self::Annotation => IssueCluster::MustAddress { rank: 3 },
            Self::LowEngagement | Self::AirCut => IssueCluster::Informational,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationIssue {
    pub kind: SimulationIssueKind,
    pub toolpath_id: Option<ToolpathId>,
    pub move_index: usize,
    pub label: String,
    pub semantic_item_id: Option<u64>,
    pub debug_span_id: Option<u64>,
    pub hotspot_index: Option<usize>,
    pub annotation_index: Option<usize>,
}

#[derive(Clone, Default)]
pub(crate) struct SimulationSemanticIndex {
    trace_item_count: usize,
    pub(crate) move_item_indices: Vec<usize>,
    pub(crate) item_index_by_id: HashMap<u64, usize>,
    pub(crate) child_indices_by_parent: HashMap<Option<u64>, Vec<usize>>,
    pub(crate) depths: Vec<usize>,
}

#[derive(Default)]
pub struct SimulationDebugState {
    pub enabled: bool,
    pub expanded_toolpaths: HashSet<ToolpathId>,
    pub focused_hotspot: Option<(ToolpathId, usize)>,
    pub pinned_semantic_item: Option<(ToolpathId, u64)>,
    pub focused_issue_index: Option<usize>,
    pub highlight_active_item: bool,
    pub pending_inspect_toolpath: Option<ToolpathId>,
    /// Span-scope filter for the inspector pane. When set, scopes the
    /// project-overview metrics, breakdown tree, and findings list to a
    /// single span (and its descendants) on a single toolpath. Mirrors the
    /// `inspect_spans` MCP filter semantics so agent and human read the
    /// same numbers.
    pub span_scope: SpanScope,
    /// Per-(toolpath, span) sample aggregates, computed once per
    /// `Arc<SimulationCutTrace>` and reused on every subsequent inspector
    /// frame. Without this cache the Selected section rescans the full
    /// sample list every frame — see `SpanAggregateCache::ensure_built`.
    pub(crate) span_aggregates: SpanAggregateCache,
    /// Cached simulation triage, keyed on the inputs it reads (see
    /// [`SimulationTriageCache`]). Building it walks the full cut trace per
    /// toolpath twice (diagnostics then triage) with a per-toolpath height
    /// sort, so the inspector's measurability strip must not rebuild it
    /// every frame.
    pub(crate) triage_cache: SimulationTriageCache,
    /// The cut-metric distributions of the focused toolpath, keyed by the
    /// load report it read and the toolpath. The Inspector's "Cut metrics"
    /// section reads them on every frame; the build walks the trace once
    /// per metric.
    pub(crate) cut_metric_cache: CutMetricCache,
    /// P29-10 10e: the limit rows of every toolpath of the load report,
    /// keyed by the report they read ([`LoadReportStamp`]). The inspector,
    /// the op list and Readiness read them on every frame; the build runs
    /// once per report.
    pub(crate) limit_row_cache: LimitRowCache,
    /// Cached sorted issue list keyed by sim/debug trace fingerprints.
    /// Avoids rebuilding + sorting the same air-cut/hotspot/collision list
    /// in multiple panels during smooth playback.
    issue_cache: IssueListCache,
    pub(crate) semantic_indexes: HashMap<ToolpathId, SimulationSemanticIndex>,
}

/// Liveness-checked pointer identity for a cache key.
///
/// **Pointer keys are `Weak`, never bare pointers.** A bare `Arc::as_ptr`
/// key is ABA-unsound: the `Arc` can be dropped and a fresh allocation can
/// land at the same address, so a later lookup is answered with the previous
/// object's derived data. A live `Weak` keeps the *allocation* reserved even
/// after the last strong reference drops (only the `T` inside it is dropped),
/// so while a cache entry exists no other `Arc` can be handed that address —
/// the collision is impossible, not merely unlikely. Lookup upgrades and
/// compares with [`Arc::ptr_eq`], which additionally proves the cached entry's
/// subject is still alive.
///
/// The doctrine and its full argument live in `rs_cam_core::maps::geom_cache` (module
/// doc) and `rs_cam_core::compute::sim_prefix` (`weak_matches`, copied here
/// because the viz caches key on viz-side state). Pairing a bare pointer with
/// an element count or an edit counter — what these caches used to do —
/// narrows the collision window rather than closing it; for the cut trace it
/// narrows it barely at all, because every `ArcInner<SimulationCutTrace>` is
/// the same fixed size (the sample `Vec`s hang off it), so every trace in the
/// process shares one malloc size class.
///
/// The `(None, None) => true` arm is required: "no trace" is a legitimate
/// cached state, and dropping the arm would rebuild every frame a project has
/// no simulation.
fn weak_matches<T>(stored: Option<&Weak<T>>, live: Option<&Arc<T>>) -> bool {
    match (stored, live) {
        (None, None) => true,
        (Some(w), Some(a)) => w.upgrade().is_some_and(|up| Arc::ptr_eq(&up, a)),
        _ => false,
    }
}

/// The metrics the Inspector's "Cut metrics" section shows, in the order it
/// shows them: the criteria in `ToolpathLoadVerdict::criteria()` order, so
/// the cards, the CLI and the MCP list one order, then the cut force
/// (P17: report-only, one law with the deflection gate).
///
/// P17 (operator 2026-11-06): four cards. The depth-of-cut card went: its
/// line (the rigidity depth cap) was the force budget one step removed, so
/// the force card carries the budget and the depth is a plain reading
/// under it. The engagement card went: it had no line and read in degrees,
/// a unit the operator types nowhere; the width x depth chart
/// (`ui/sim_cut_chart.rs`) shows the engaged width as a share of D. The
/// depth row of `criteria()` keeps its one painted place in the "Other
/// limits" table. `DistributionMetric::Engagement` stays in core; the GUI
/// builds no card for it.
pub const CUT_METRIC_ORDER: [DistributionMetric; 4] = [
    DistributionMetric::Criterion(CriterionKind::Chipload),
    DistributionMetric::Criterion(CriterionKind::Power),
    DistributionMetric::Criterion(CriterionKind::Deflection),
    DistributionMetric::CutForce,
];

/// One card of the "Cut metrics" section: the metric and what core said.
#[derive(Debug, Clone)]
pub struct CutMetricCard {
    pub metric: DistributionMetric,
    pub outcome: DistributionOutcome,
    /// The gate population in trace order, as `(toolpath-local move, value
    /// in core's unit)`. The card's "over time" face draws it, so the line
    /// and the histogram read the same samples. A NaN entry marks the tool
    /// in air: an air sample, or air between two samples
    /// (`series_with_breaks`). Empty
    /// unless `outcome` is `Measured`.
    pub series: Vec<(usize, f64)>,
}

/// The cut-metric cards of one toolpath, and the width x depth chart's
/// inputs (P17). A metric that has no card for the operation
/// (`NotApplicableForOp`) is not in `cards`.
#[derive(Debug, Clone)]
pub struct CutMetricSet {
    pub toolpath_id: ToolpathId,
    pub cards: Vec<CutMetricCard>,
    /// The operation's safe envelope (`ProjectSession::safe_envelope`, the
    /// MCP door), the plane the chart draws. `None` on a refusal or with
    /// no tool: the chart does not draw.
    pub envelope: Option<Arc<SafeEnvelope>>,
    /// The deflection gate's population on the width x depth plane
    /// (`tool_load::cut_force::cut_points`), in trace order, with the
    /// same context, environment and S6 stock view the force card bins.
    /// `move_index` is toolpath-local, as the histograms' is.
    pub samples: Vec<CutPoint3>,
    /// The tool diameter D (mm) the width readings share by: the
    /// envelope's `LimitKind::Diameter` when it has one, else the tool's.
    pub diameter_mm: f64,
    /// The force budget line (N), `tool_load::cut_force::budget_line`:
    /// `Some` only under the `ForceBudget` depth-cap rule (lead ruling 3).
    pub budget_n: Option<f64>,
    /// P17b, P29-10 10g: the force plane of the body cut (core
    /// `tool_load::force_field::ForcePlane`, the session door
    /// `ProjectSession::force_plane`): the field at the planned advance per
    /// tooth and its level lines at the shares of the machine force budget,
    /// the ground of the chart. Built for every op with a force line (lead
    /// ruling O4), once per load report; `None` for a drill, no force line
    /// or no envelope.
    pub force_plane: Option<rs_cam_core::tool_load::force_field::ForcePlane>,
}

/// The memo behind [`SimulationState::cached_cut_metrics`].
///
/// The key is the load report the set was built against and the toolpath.
/// The build reads the report's verdict, and otherwise only inputs of the
/// report key: the row's operation and tool, the material, the result's
/// spans and drill op, the machine and the trace. The report stamp
/// ([`LoadReportStamp`]) therefore moves on each of them, a result adoption
/// included. No counter is in the key.
#[derive(Default)]
pub(crate) struct CutMetricCache {
    report: Option<LoadReportStamp>,
    toolpath_id: Option<ToolpathId>,
    set: Option<Arc<CutMetricSet>>,
    /// How many times the memo built a set. Read by the sentries.
    pub(crate) builds: u64,
}

/// P29-10 10e: the limit rows of one toolpath, from the one door
/// (`ProjectSession::limit_rows(..).verdict()`).
pub struct ToolpathLimitRows {
    /// The toolpath.
    pub toolpath_id: ToolpathId,
    /// Its name.
    pub name: String,
    /// Its rows: one per gate and cut group, the gantry row, the drill
    /// rows and the own-material rows, in core order.
    pub rows: Vec<rs_cam_core::limits::CheckRow>,
}

/// The rows of every toolpath of one load report, in report order.
pub type LimitRowSet = Vec<ToolpathLimitRows>;

/// The memo of [`SimulationState::cached_limit_rows`]. Behind a mutex, so a
/// surface that holds the state by `&` (Readiness) reads it too.
#[derive(Default)]
pub(crate) struct LimitRowCache {
    entry: std::sync::Mutex<Option<(LoadReportStamp, Arc<LimitRowSet>)>>,
}

impl SimulationState {
    /// P29-10 10e: the limit rows of every toolpath of the load report,
    /// built once per report through `ProjectSession::limit_rows` (the door
    /// MCP and the CLI read), never per frame.
    pub fn cached_limit_rows(
        &self,
        session: &rs_cam_core::session::ProjectSession,
    ) -> Arc<LimitRowSet> {
        let report = self.cached_load_report(session);
        let mut guard = match self.debug.limit_row_cache.entry.lock() {
            Ok(guard) => guard,
            // A build writes the entry only after it returns, so a poisoned
            // entry is still whole.
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some((stamp, set)) = guard.as_ref()
            && stamp.answers(&report)
        {
            return Arc::clone(set);
        }
        let trace = self.cut_trace_arc();
        let set: LimitRowSet = report
            .per_toolpath
            .iter()
            .filter_map(|verdict| {
                let (index, tc) = session.find_toolpath_config_by_id(verdict.toolpath_id)?;
                let rows = session.limit_rows(index, trace)?.verdict();
                Some(ToolpathLimitRows {
                    toolpath_id: verdict.toolpath_id,
                    name: tc.name.clone(),
                    rows,
                })
            })
            .collect();
        let set = Arc::new(set);
        *guard = Some((LoadReportStamp::of(&report), Arc::clone(&set)));
        set
    }

    /// True when the card of `metric` shows the line over time, not the
    /// histogram.
    pub fn shows_over_time(&self, metric: DistributionMetric) -> bool {
        self.cut_metric_over_time.contains(&metric)
    }

    /// Flip the card of `metric` to its other face. The other cards keep
    /// their face.
    pub fn flip_cut_metric(&mut self, metric: DistributionMetric) {
        if self.shows_over_time(metric) {
            self.cut_metric_over_time.retain(|shown| *shown != metric);
        } else {
            self.cut_metric_over_time.push(metric);
        }
    }

    /// The cut-metric distributions of `toolpath_id`, built once per load
    /// report and toolpath. Never per frame.
    ///
    /// The verdict comes from [`Self::cached_load_report`], so the cards and
    /// the limit rows read one gate answer. The population comes from
    /// `rs_cam_core::tool_load::metric_distribution`, which runs the gate's
    /// own filters. A hit costs the report memo's key compare, which reads
    /// no move.
    pub fn cached_cut_metrics(
        &mut self,
        session: &rs_cam_core::session::ProjectSession,
        toolpath_id: ToolpathId,
    ) -> Arc<CutMetricSet> {
        let report = self.cached_load_report(session);
        let cache = &self.debug.cut_metric_cache;
        if cache
            .report
            .as_ref()
            .is_some_and(|stamp| stamp.answers(&report))
            && cache.toolpath_id == Some(toolpath_id)
            && let Some(set) = &cache.set
        {
            return Arc::clone(set);
        }
        let trace = self.cut_trace_arc().map(Arc::clone);
        let verdict = report
            .per_toolpath
            .iter()
            .find(|verdict| verdict.toolpath_id == toolpath_id);
        let start = std::time::Instant::now();
        let set = Arc::new(build_cut_metric_set(
            session,
            verdict,
            trace.as_deref(),
            toolpath_id,
        ));
        let elapsed = start.elapsed();
        if elapsed > std::time::Duration::from_millis(8) {
            tracing::debug!(
                elapsed_ms = elapsed.as_secs_f64() * 1000.0,
                "slow cut-metric distribution build"
            );
        }
        let cache = &mut self.debug.cut_metric_cache;
        cache.report = Some(LoadReportStamp::of(&report));
        cache.toolpath_id = Some(toolpath_id);
        cache.set = Some(Arc::clone(&set));
        cache.builds += 1;
        set
    }
}

/// Build the cards for one toolpath.
///
/// The context is the one `ProjectSession::build_tool_load_report` builds
/// for the same toolpath: the same tool, material, LUT family, pass role,
/// feed, spans filter, drill payload, machine and strict tolerance. The
/// trace goes to the gates only when `sim_trace_is_fresh_for` accepts it, which
/// is the rule the load report applies. A stale trace therefore gives no
/// engagement histogram, because engagement has no verdict to refuse it.
///
/// F070: the context comes from `ProjectSession::load_context_parts`, the
/// door the load report reads, so the two cannot build different contexts.
fn build_cut_metric_set(
    session: &rs_cam_core::session::ProjectSession,
    verdict: Option<&ToolpathLoadVerdict>,
    trace: Option<&SimulationCutTrace>,
    toolpath_id: ToolpathId,
) -> CutMetricSet {
    let mut set = CutMetricSet {
        toolpath_id,
        cards: Vec::new(),
        envelope: None,
        samples: Vec::new(),
        diameter_mm: 0.0,
        budget_n: None,
        force_plane: None,
    };
    let Some(verdict) = verdict else {
        return set;
    };
    let Some((index, tc)) = session
        .toolpath_configs()
        .iter()
        .enumerate()
        .find(|(_, config)| config.id == toolpath_id)
    else {
        return set;
    };
    // F070: the context door the export load report reads. `None` for a
    // removed tool or a tool outside its domain (F029): no load set.
    let Some(parts) = session.load_context_parts(index) else {
        return set;
    };
    let ctx = parts.ctx();
    let tolerance = ToleranceBands::default();
    let env = GateEnv {
        // G-STALECARDS: this operation's own provenance, not the whole
        // project's. An edit to another row leaves these cards measured.
        sim_trace: trace.filter(|trace| session.sim_trace_is_fresh_for(trace, index)),
        machine: Some(session.machine()),
        tolerance: &tolerance,
    };
    let breaks = AirSamples::of(env.sim_trace, ctx.toolpath_id());
    for metric in CUT_METRIC_ORDER {
        let Some(outcome) =
            rs_cam_core::tool_load::metric_distribution(metric, verdict, &ctx, &env)
        else {
            continue;
        };
        let series = match &outcome {
            DistributionOutcome::Measured(_) => series_with_breaks(
                &rs_cam_core::tool_load::distribution::gate_population(metric, &ctx, &env),
                &breaks,
            ),
            DistributionOutcome::NotMeasured(_) => Vec::new(),
        };
        set.cards.push(CutMetricCard {
            metric,
            outcome,
            series,
        });
    }
    // P17: the chart's plane and its samples. The envelope is the MCP
    // door's; the Passes-tab memo is filled only while the Toolpaths
    // workspace draws that op. The samples read the S6 stock view the
    // force card bins (`metric_distribution`), so the chart and the card
    // hold one population.
    set.envelope = session.safe_envelope(tc).and_then(Result::ok).map(Arc::new);
    set.diameter_mm = set
        .envelope
        .as_deref()
        .and_then(envelope_diameter_mm)
        .unwrap_or_else(|| rs_cam_core::tool::MillingCutter::diameter(ctx.tool()));
    set.budget_n = rs_cam_core::tool_load::cut_force::budget_line(&ctx, &env);
    let stock_view = env
        .sim_trace
        .and_then(|t| t.stock_population_view(ctx.toolpath_id(), ctx.material()));
    set.samples = match &stock_view {
        Some(view) => {
            let view_env = GateEnv {
                sim_trace: Some(view),
                ..env
            };
            rs_cam_core::tool_load::cut_force::cut_points(&ctx, &view_env)
        }
        None => rs_cam_core::tool_load::cut_force::cut_points(&ctx, &env),
    };
    // P17b, P29-10 10g: the force plane of the body cut through the one
    // core door (the field, its chip and its level lines: assembly sites 18
    // to 20 left the viz), for every op with a force line (lead ruling O4).
    // The view top is the top of the scene the chart draws
    // (`EnvelopeScene::with_depth_mark` at the deepest sample, as
    // `draw_cut_chart` builds it), which bounds every range the chart
    // picks (P17b round 1: the envelope's own view top stopped the field
    // under the 25 % level on the rivmap Face 5).
    if let Some(env_arc) = set.envelope.as_deref() {
        let ap_top = force_field::field_top(env_arc, &set.samples);
        set.force_plane = session.force_plane(index, set.diameter_mm, ap_top);
    }
    set
}

/// The tool diameter of `env`: the width frame D, when the envelope has
/// the `Diameter` limit (the envelope plot's own read).
fn envelope_diameter_mm(env: &SafeEnvelope) -> Option<f64> {
    match env
        .limit(rs_cam_core::feeds::envelope::LimitKind::Diameter)?
        .edge
    {
        rs_cam_core::feeds::envelope::Edge::AeCeiling { mm } if mm.is_finite() && mm > 0.0 => {
            Some(mm)
        }
        rs_cam_core::feeds::envelope::Edge::AeCeiling { .. }
        | rs_cam_core::feeds::envelope::Edge::ApCeiling { .. }
        | rs_cam_core::feeds::envelope::Edge::ApFloor { .. }
        | rs_cam_core::feeds::envelope::Edge::AeFloor { .. }
        | rs_cam_core::feeds::envelope::Edge::ApCurve { .. }
        | rs_cam_core::feeds::envelope::Edge::AeCurve { .. }
        | rs_cam_core::feeds::envelope::Edge::PerPoint
        | rs_cam_core::feeds::envelope::Edge::Unmodelled { .. } => None,
    }
}

/// The air samples of one toolpath in a cut trace.
///
/// A sample is air when `SimulationCutSample::is_air` says so: a rapid or a
/// retract (`is_cutting == false`), or a fed move under the simulator's
/// air-cut radial engagement (`AIR_CUT_RADIAL_WOC_FRACTION`). That is the
/// predicate the chipload and power gates use to leave a sample out. Built
/// once per card set.
pub struct AirSamples {
    /// One flag per trace sample: an air sample of this toolpath.
    air: Vec<bool>,
    /// `prefix[k]` is the number of air samples before trace index `k`.
    prefix: Vec<usize>,
}

impl AirSamples {
    /// The air samples of `toolpath_id` in `trace`. No trace gives no air
    /// samples, and then no series has a break.
    pub fn of(trace: Option<&SimulationCutTrace>, toolpath_id: ToolpathId) -> Self {
        let Some(trace) = trace else {
            return Self::from_flags(&[]);
        };
        let flags: Vec<bool> = trace
            .samples
            .iter()
            .map(|sample| sample.toolpath_id == toolpath_id && sample.is_air())
            .collect();
        Self::from_flags(&flags)
    }

    /// The air samples of a flag per trace sample: `true` is air.
    pub fn from_flags(air: &[bool]) -> Self {
        let mut prefix = Vec::with_capacity(air.len() + 1);
        let mut count = 0usize;
        prefix.push(count);
        for &flag in air {
            if flag {
                count += 1;
            }
            prefix.push(count);
        }
        Self {
            air: air.to_vec(),
            prefix,
        }
    }

    /// True when trace sample `index` is air.
    pub fn is_air(&self, index: usize) -> bool {
        self.air.get(index).copied().unwrap_or(false)
    }

    /// True when an air sample lies strictly between trace indices
    /// `before` and `after`.
    pub fn between(&self, before: usize, after: usize) -> bool {
        let at = |index: usize| self.prefix.get(index).copied().unwrap_or(0);
        after > before + 1 && at(after) > at(before + 1)
    }
}

/// The card series of a gate population: `(toolpath-local move, value)` in
/// trace order, with a break (a NaN) wherever the tool is in air.
///
/// Operator, 2026-10-02: "we dont link lines going to 0, because thats air
/// moves. So we get the lines when cutting but nothing in travel". The line
/// is drawn only across cutting samples:
///
/// - A population sample that is itself air (a zero power, depth or
///   engagement reading in air) becomes a NaN. It is not a point at zero,
///   and the column median and band do not see it.
/// - Where air samples lie between two population samples (a rapid, a
///   retract, an air move that the population already left out), a NaN
///   goes between them, so no join crosses the air.
/// - Samples the gate leaves out while the tool still cuts (an
///   acceleration ramp, a transit sample) do not break the line: the tool
///   cut through those moves (round 4).
pub fn series_with_breaks(
    population: &[rs_cam_core::tool_load::distribution::PopulationSample],
    air: &AirSamples,
) -> Vec<(usize, f64)> {
    let mut series = Vec::with_capacity(population.len());
    let mut previous: Option<(usize, usize)> = None;
    for sample in population {
        if air.is_air(sample.sample_index) {
            series.push((sample.move_index, f64::NAN));
        } else {
            if let Some((before_index, before_move)) = previous
                && air.between(before_index, sample.sample_index)
            {
                // The gap sits on the first move after the last cutting
                // sample, so the hover over it reads "in air".
                series.push(((before_move + 1).min(sample.move_index), f64::NAN));
            }
            series.push((sample.move_index, sample.value));
        }
        previous = Some((sample.sample_index, sample.move_index));
    }
    series
}

/// Cached [`rs_cam_core::stock::sim_triage::SimulationTriage`] for the
/// inspector, and the [`rs_cam_core::session::VerdictFindings`] (S1C) of
/// the same build.
///
/// The entry sits behind a `Mutex`, so a `&self` reader (Readiness, the
/// status bar) can refresh it, as in [`LimitRowCache`]. A build runs with
/// the lock released.
///
/// The key is the inputs the triage reads, in three parts, and no counter:
///
/// - `report` — the load report the triage read its kinematic rows from
///   ([`LoadReportStamp`]). It moves on a row, result, tool, material,
///   post, machine or trace change, a result adoption included.
/// - `session` — the session parts the triage reads beside the report key
///   ([`TriageSessionKey`]): names, stock sources, the stock and the
///   setup faces.
/// - `evidence_fp` — the evidence that is not the trace (see
///   [`SimulationState::evidence_fingerprint`]). The holder-collision
///   report comes from a separate async job that replaces no trace, so the
///   trace identity alone does not see it.
#[derive(Default)]
pub(crate) struct SimulationTriageCache {
    entry: std::sync::Mutex<Option<TriageEntry>>,
    /// How many times the cache built an entry. Read by the sentries.
    builds: std::sync::atomic::AtomicU64,
}

/// One build of [`SimulationTriageCache`] and its key.
pub(crate) struct TriageEntry {
    report: LoadReportStamp,
    session: TriageSessionKey,
    /// Fingerprint over the non-trace [`rs_cam_core::session::ProjectEvidence`]
    /// inputs — see [`SimulationState::evidence_fingerprint`].
    pub(crate) evidence_fp: u64,
    pub(crate) triage: Arc<rs_cam_core::stock::sim_triage::SimulationTriage>,
    /// S1C: the verdict findings of the same build.
    pub(crate) findings: Arc<rs_cam_core::session::VerdictFindings>,
}

impl TriageEntry {
    /// True when this entry answers for exactly this report, session and
    /// evidence fingerprint. It allocates nothing and reads no move.
    fn matches(
        &self,
        report: &Arc<rs_cam_core::tool_load::ToolLoadReport>,
        session: &rs_cam_core::session::ProjectSession,
        evidence_fp: u64,
    ) -> bool {
        self.report.answers(report)
            && self.evidence_fp == evidence_fp
            && self.session.matches(session)
    }
}

impl SimulationTriageCache {
    /// The lock on the entry. A poisoned lock still holds a whole entry.
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Option<TriageEntry>> {
        match self.entry.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// How many times the cache built an entry.
    #[cfg(test)]
    pub(crate) fn builds(&self) -> u64 {
        self.builds.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The evidence fingerprint of the held entry; 0 with no entry.
    #[cfg(test)]
    pub(crate) fn evidence_fp(&self) -> u64 {
        self.lock().as_ref().map_or(0, |entry| entry.evidence_fp)
    }
}

/// The inputs the issue list reads, and nothing else.
///
/// The list reads the accepted run (its cut trace, its boundaries and its
/// collision checks), the per-toolpath debug and semantic traces in
/// `GuiState::toolpath_rt`, and the feed bound. It reads no session state,
/// so `GuiState::edit_counter` is not in the key: that counter misses each
/// MCP edit and each result adoption, and it moved on edits that change no
/// issue.
///
/// Every trace is keyed by [`Weak`] identity, compared with
/// [`Weak::ptr_eq`]. The held `Weak` keeps the allocation reserved, so a new
/// trace cannot get the address of a dropped one (the ABA hazard that a bare
/// `Arc::as_ptr` key has; see [`weak_matches`]). The held `Weak` also makes
/// `Arc::make_mut` move a trace that the feed modulation rewrites into a new
/// allocation, so an in-place rewrite changes the identity too.
#[derive(Clone, Debug)]
struct IssueListCacheKey {
    cut_trace: Option<Weak<rs_cam_core::stock::simulation_cut::SimulationCutTrace>>,
    /// One entry per boundary, in boundary order.
    toolpath_traces: Vec<IssueTraceIdentity>,
    /// The boundary ids and move ranges. The list maps each local move to a
    /// run move through them.
    boundary_fingerprint: u64,
    max_feed_bits: u64,
    collision_fingerprint: u64,
}

/// The debug and semantic trace identities of one toolpath.
#[derive(Clone, Debug)]
struct IssueTraceIdentity {
    debug: Option<Weak<rs_cam_core::trace::debug_trace::ToolpathDebugTrace>>,
    semantic: Option<Weak<rs_cam_core::trace::semantic_trace::ToolpathSemanticTrace>>,
}

/// Identity of two optional `Weak`s. Sound without an upgrade because the
/// stored side holds its allocation reserved (see [`IssueListCacheKey`]).
fn same_weak<T>(left: Option<&Weak<T>>, right: Option<&Weak<T>>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(l), Some(r)) => Weak::ptr_eq(l, r),
        _ => false,
    }
}

impl PartialEq for IssueTraceIdentity {
    fn eq(&self, other: &Self) -> bool {
        same_weak(self.debug.as_ref(), other.debug.as_ref())
            && same_weak(self.semantic.as_ref(), other.semantic.as_ref())
    }
}

impl PartialEq for IssueListCacheKey {
    fn eq(&self, other: &Self) -> bool {
        same_weak(self.cut_trace.as_ref(), other.cut_trace.as_ref())
            && self.toolpath_traces == other.toolpath_traces
            && self.boundary_fingerprint == other.boundary_fingerprint
            && self.max_feed_bits == other.max_feed_bits
            && self.collision_fingerprint == other.collision_fingerprint
    }
}

/// Cached issue list. Held behind an `Arc<[_]>` rather than a `Vec` because
/// the list runs to tens of thousands of entries (each with a `String`) and
/// three or four panels ask for it every frame — a cache hit must not deep
/// copy it. `hotspot_count` is folded in at build time so the timeline's
/// hotspot pill needs no scan at all.
struct IssueListCache {
    key: Option<IssueListCacheKey>,
    issues: Arc<[SimulationIssue]>,
    hotspot_count: usize,
}

impl Default for IssueListCache {
    fn default() -> Self {
        Self {
            key: None,
            issues: Arc::from(Vec::new()),
            hotspot_count: 0,
        }
    }
}

/// Per-(toolpath, span) aggregate of cut samples whose `span_path` contains
/// the span. Mirrors what the per-span breakdown displays: counts, mean and
/// peak engagement / chipload, peak axial DOC, and MRR.
#[derive(Default, Clone, Copy)]
pub struct SpanAggregate {
    pub n_samples: usize,
    pub n_cutting: usize,
    pub sum_eng: f64,
    pub peak_eng: f64,
    /// Running sum / peak of the **achieved advance per tooth**
    /// (`effective_feed / (rpm · flutes)`), over the `n_advance` samples
    /// that could state one.
    pub sum_advance: f64,
    pub peak_advance: f64,
    pub n_advance: usize,
    /// Running sum / peak of the **arc-mean chip thickness**, over the
    /// `n_chip` samples that resolved a chip model.
    ///
    /// Until 2026-08-08 there was a single `sum_chip` fed by
    /// `effective_chip_thickness_mm.unwrap_or(chipload_mm_per_tooth)` and
    /// printed under one label with unit `mm`. On a trace where some
    /// samples resolve a chip model and some do not, that average was a
    /// **mean of two different physical quantities** (A-1 census row V4).
    /// The blend is gone: each quantity now has its own accumulator, its
    /// own denominator, and its own row.
    pub sum_chip: f64,
    pub peak_chip: f64,
    pub n_chip: usize,
    pub peak_doc: f64,
    pub sum_mrr: f64,
    pub peak_mrr: f64,
}

impl SpanAggregate {
    pub fn ingest(
        &mut self,
        sample: &SimulationCutSample,
        predicted_feeds: &rs_cam_core::machine::kinematics::PredictedFeedMap,
    ) {
        self.n_samples += 1;
        if !sample.is_cutting {
            return;
        }
        self.n_cutting += 1;
        self.sum_eng += sample.engagement.radial_woc_fraction;
        if sample.engagement.radial_woc_fraction > self.peak_eng {
            self.peak_eng = sample.engagement.radial_woc_fraction;
        }
        if let Some(advance) =
            rs_cam_core::tool_load::display::achieved_advance_per_tooth(sample, predicted_feeds)
        {
            self.n_advance += 1;
            self.sum_advance += advance.mm();
            if advance.mm() > self.peak_advance {
                self.peak_advance = advance.mm();
            }
        }
        if let Some(chip) = rs_cam_core::tool_load::display::arc_mean_chip_thickness(sample) {
            self.n_chip += 1;
            self.sum_chip += chip.mm();
            if chip.mm() > self.peak_chip {
                self.peak_chip = chip.mm();
            }
        }
        if sample.axial_engagement_mm > self.peak_doc {
            self.peak_doc = sample.axial_engagement_mm;
        }
        self.sum_mrr += sample.mrr_mm3_s;
        if sample.mrr_mm3_s > self.peak_mrr {
            self.peak_mrr = sample.mrr_mm3_s;
        }
    }

    pub fn avg_engagement(&self) -> f64 {
        if self.n_cutting == 0 {
            0.0
        } else {
            self.sum_eng / self.n_cutting as f64
        }
    }

    /// Mean **achieved advance per tooth**. Denominator is the number of
    /// samples that produced one, not the cutting-sample count — a mean
    /// must divide by its own population.
    pub fn avg_advance_per_tooth(&self) -> f64 {
        if self.n_advance == 0 {
            0.0
        } else {
            self.sum_advance / self.n_advance as f64
        }
    }

    /// Mean **arc-mean chip thickness**, over the samples that resolved a
    /// chip model.
    pub fn avg_chip_thickness(&self) -> f64 {
        if self.n_chip == 0 {
            0.0
        } else {
            self.sum_chip / self.n_chip as f64
        }
    }

    pub fn avg_mrr(&self) -> f64 {
        if self.n_cutting == 0 {
            0.0
        } else {
            self.sum_mrr / self.n_cutting as f64
        }
    }
}

/// One-shot cache of derived per-trace data, keyed by the
/// `Arc<SimulationCutTrace>` pointer so it invalidates automatically when
/// a new sim trace lands. Currently caches:
///
/// - per-`(toolpath, span)` `SpanAggregate` for the inspector's Selected
///   section (replaces a per-frame full sample scan)
/// - per-toolpath cutting-sample indices for the signal-spine grouping
///   (replaces a per-frame `O(samples × toolpaths)` linear bucket find)
///
/// The full sample list is scanned exactly once per trace; subsequent
/// lookups are O(1).
#[derive(Default)]
pub struct SpanAggregateCache {
    /// Weak-pinned identity of the trace this cache reflects. `None` = no
    /// cache yet. We compare via object identity rather than content because
    /// the trace is large and immutable behind an `Arc`; the identity is a
    /// [`Weak`] and not a raw pointer for the reason [`weak_matches`] states
    /// — this cache used to hold a bare `Option<usize>` with no edit counter
    /// beside it, the strictest form of the hazard in the tree.
    cached_trace: Option<Weak<SimulationCutTrace>>,
    aggregates: HashMap<(ToolpathId, u32), SpanAggregate>,
    /// Indices into `trace.samples` of cutting samples, partitioned by
    /// toolpath. Used by `draw_signal_spine` to avoid re-grouping
    /// hundreds of thousands of samples every frame.
    cutting_indices: HashMap<ToolpathId, Vec<usize>>,
}

impl SpanAggregateCache {
    /// Rebuild caches from `trace` if this is a new (or first) trace.
    /// Cheap when the trace pointer matches the cached one.
    pub fn ensure_built(&mut self, trace: &Arc<SimulationCutTrace>) {
        if weak_matches(self.cached_trace.as_ref(), Some(trace)) {
            return;
        }
        self.aggregates.clear();
        self.cutting_indices.clear();
        for (idx, sample) in trace.samples.iter().enumerate() {
            let key_tp = sample.toolpath_id;
            for sid in &sample.span_path {
                self.aggregates
                    .entry((key_tp, sid.0))
                    .or_default()
                    .ingest(sample, &trace.predicted_feeds);
            }
            if sample.is_cutting {
                self.cutting_indices.entry(key_tp).or_default().push(idx);
            }
        }
        self.cached_trace = Some(Arc::downgrade(trace));
    }

    pub fn get(&self, toolpath_id: ToolpathId, span_id: u32) -> Option<&SpanAggregate> {
        self.aggregates.get(&(toolpath_id, span_id))
    }

    /// Indices of cutting samples for `toolpath_id`. Empty slice when the
    /// toolpath has no cutting samples in the cached trace.
    pub fn cutting_indices_for(&self, toolpath_id: ToolpathId) -> &[usize] {
        self.cutting_indices
            .get(&toolpath_id)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn invalidate(&mut self) {
        self.cached_trace = None;
        self.aggregates.clear();
        self.cutting_indices.clear();
    }
}

/// Inspector-pane span scope. `toolpath_id` selects the toolpath; `span_id`
/// optionally narrows to one span within that toolpath (the deepest-selected
/// chip in the filter row). A sample/issue/hotspot is "in scope" when its
/// `toolpath_id` matches and `span_id` (if set) appears in its `span_path`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpanScope {
    pub toolpath_id: Option<ToolpathId>,
    pub span_id: Option<u32>,
}

impl SpanScope {
    pub fn is_active(&self) -> bool {
        self.toolpath_id.is_some() || self.span_id.is_some()
    }

    pub fn clear(&mut self) {
        self.toolpath_id = None;
        self.span_id = None;
    }

    /// True if a sample/issue/hotspot with this `toolpath_id` and `span_path`
    /// is in scope. Empty/unset filter matches everything.
    pub fn matches(&self, toolpath_id: rs_cam_core::ToolpathId, span_path: &[SpanId]) -> bool {
        if let Some(tp) = self.toolpath_id
            && tp != toolpath_id
        {
            return false;
        }
        if let Some(sid) = self.span_id
            && !span_path.iter().any(|s| s.0 == sid)
        {
            return false;
        }
        true
    }
}

/// How the simulation stock mesh is colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockVizMode {
    /// Default wood-tone gradient.
    Solid,
    /// Green/yellow/red/blue deviation from model surface.
    Deviation,
    /// Height gradient (low=blue, high=red).
    ByHeight,
}

/// Per-toolpath boundary in the simulation: toolpath ID and cumulative
/// move count at its end.
///
/// The core type, under the name the viz surfaces use. Viz held a
/// field-identical copy until 2026-09-16.
pub use rs_cam_core::compute::simulate::SimBoundary as ToolpathBoundary;

/// Per-setup boundary in the simulation: marks where a setup begins.
#[derive(Debug, Clone)]
pub struct SetupBoundary {
    pub setup_id: SetupId,
    pub setup_name: String,
    pub start_move: usize,
}

/// Checkpoint: a snapshot of the stock at a toolpath boundary.
///
/// **Shared with the core simulation result, not owned** (S5,
/// `rs_cam_core::compute::sim_prefix`). A checkpoint carries a full dexel
/// grid (its local stock), so it is the heaviest per-toolpath artifact a
/// simulation produces; deep-copying it here would put a second copy of
/// every checkpoint in GUI state while the fixpoint prefix memo holds the
/// first. Read through [`Self::mesh`] / [`Self::scrub_stock`].
///
/// **The display mesh is built on demand** (M2, memory programme 2026-10-01).
/// The core checkpoint keeps the inputs of its mesh, not the mesh.
/// [`Self::mesh`] builds it on the first read and keeps it in a one-slot
/// cache. [`Self::release_mesh`] empties the slot; the scrub path releases
/// every checkpoint but the one it shows, so the view holds at most one
/// checkpoint mesh.
pub struct SimCheckpoint {
    pub boundary_index: usize,
    /// The core checkpoint: the inputs of the display mesh, which are also
    /// the inputs of the scrub stock.
    pub core: Arc<rs_cam_core::compute::simulate::SimCheckpointMesh>,
    /// The display mesh after the first [`Self::mesh`] read. Empty until then.
    mesh_cache: std::sync::OnceLock<StockMesh>,
}

impl SimCheckpoint {
    /// Wrap a core checkpoint. The display mesh is not built here.
    #[must_use]
    pub fn new(
        boundary_index: usize,
        core: Arc<rs_cam_core::compute::simulate::SimCheckpointMesh>,
    ) -> Self {
        Self {
            boundary_index,
            core,
            mesh_cache: std::sync::OnceLock::new(),
        }
    }

    /// Composited stock mesh at this boundary, in the global stock frame.
    ///
    /// The first read builds the mesh (one marching-cubes pass,
    /// `SimCheckpointMesh::build_mesh`) and caches it. Later reads return the
    /// cached mesh until [`Self::release_mesh`].
    ///
    /// Kept grids (stage 2): a viewer run keeps every checkpoint stock. A
    /// dropped stock (a batch run) gives an empty mesh and a warning.
    #[must_use]
    pub fn mesh(&self) -> &StockMesh {
        self.mesh_cache
            .get_or_init(|| match self.core.build_mesh() {
                Ok(mesh) => mesh,
                Err(dropped) => {
                    tracing::warn!("{dropped}");
                    StockMesh::empty()
                }
            })
    }

    /// Drop the cached display mesh, if any. The next [`Self::mesh`] read
    /// builds it again, with the same result.
    pub fn release_mesh(&mut self) {
        let _ = self.mesh_cache.take();
    }

    /// A new tri-dexel stock at this boundary, for resuming incremental
    /// simulation (`SimCheckpointMesh::scrub_stock`, item A). `stock_bbox` is
    /// the WORLD stock box.
    ///
    /// Each call builds one grid; the caller keeps it. Read
    /// [`Self::stock_local_to_global`] alongside it — the frame is not the
    /// same for every setup.
    ///
    /// # Errors
    /// `CheckpointStockDropped` when a batch run dropped the stock. A
    /// viewer run keeps every checkpoint stock.
    pub fn scrub_stock(
        &self,
        stock_bbox: &rs_cam_core::geo::BoundingBox3,
    ) -> Result<TriDexelStock, rs_cam_core::compute::simulate::CheckpointStockDropped> {
        self.core.scrub_stock(stock_bbox)
    }

    /// Frame of [`Self::scrub_stock`]: `None` for the zero-rooted global playback
    /// frame, `Some(info)` for a setup-local one (lateral setups). See
    /// `rs_cam_core::compute::simulate::SimCheckpointMesh::stock_local_to_global`.
    #[must_use]
    pub fn stock_local_to_global(&self) -> Option<&rs_cam_core::compute::SetupTransformInfo> {
        self.core.stock_local_to_global.as_ref()
    }
}

// ---------------------------------------------------------------------------
// Sub-structs
// ---------------------------------------------------------------------------

/// Cached outputs from a simulation run. Treated as an artifact that persists
/// across workspace switches until the user explicitly resets.
pub struct SimulationResults {
    /// The fully-simulated stock mesh (at end of all toolpaths).
    ///
    /// The SAME `Arc` as the `mesh` of the simulation the session adopted
    /// (M4, memory programme 2026-10-01): the view and the session hold one
    /// mesh, not two.
    pub mesh: Arc<StockMesh>,
    /// Total move count across all simulated toolpaths.
    pub total_moves: usize,
    /// Per-toolpath boundaries for progress tracking and checkpoint lookup.
    pub boundaries: Vec<ToolpathBoundary>,
    /// Per-setup boundaries for setup transition markers.
    pub setup_boundaries: Vec<SetupBoundary>,
    /// Checkpoints at each toolpath boundary for rewind.
    pub checkpoints: Vec<SimCheckpoint>,
    /// Which toolpaths were included (None = all enabled).
    pub selected_toolpaths: Option<Vec<ToolpathId>>,
    /// Pre-transformed toolpath data for incremental playback. See
    /// [`crate::compute::worker::PlaybackToolpath`] for entry semantics.
    pub playback_data: Vec<crate::compute::worker::PlaybackToolpath>,
    /// Global stock bounding box used for this simulation (for fresh-stock reset).
    pub stock_bbox: rs_cam_core::geo::BoundingBox3,
    /// Simulation-time cutting metrics captured during the run.
    pub cut_trace: Option<Arc<SimulationCutTrace>>,
    /// Artifact path for the simulation cutting metrics trace.
    pub cut_trace_path: Option<PathBuf>,
    /// The dexel COLUMN grid cell this simulation used (mm). See
    /// `crate::compute::worker::SimulationResult::column_grid_cell_mm` — it
    /// is a property of THIS trace, not of `SimulationState::resolution`,
    /// which is the dial the next run will use.
    pub column_grid_cell_mm: f64,
    /// Per-toolpath snapshots of the material stock *before* that toolpath
    /// carves, keyed by toolpath id (F.4). Mirrors core's
    /// `rs_cam_core::compute::simulate::SimulationResult::prior_stocks` —
    /// includes real per-toolpath snapshots AND any phantom snapshot for
    /// the first pending `FromRemainingStock` toolpath in each group.
    ///
    /// This is a VIEW copy (the `Arc`s are shared). Rest generation does
    /// not read it: `ProjectSession::snapshot_is_current` and the generate
    /// path read the session's own `SimulationResult::prior_stocks`. That
    /// is why [`SimulationState::release_for_new_run`] can drop this map
    /// and a rest cascade still starts.
    pub prior_stocks: HashMap<ToolpathId, Arc<TriDexelStock>>,
}

/// Transport / playback state — independent of whether results exist.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent flag of the playback transport"
)]
pub struct SimulationPlayback {
    /// Animation playback state.
    pub playing: bool,
    /// Current move index for timeline scrubbing.
    pub current_move: usize,
    /// Sub-integer move accumulator. Carries the fractional part of
    /// `speed * dt` across frames so slow playback rates (< 60 mv/s at
    /// 60 fps) actually run at the requested rate instead of being
    /// floored to "advance at least one move per frame". Reset to 0
    /// on scrub / play-pause toggles.
    pub partial_move: f32,
    /// Playback speed (moves per second).
    pub speed: f32,
    /// Tool position during playback (X, Y, Z).
    pub tool_position: Option<[f64; 3]>,
    /// Tool radius for the current operation during playback.
    pub tool_radius: f64,
    /// Tool type label for current operation during playback.
    pub tool_type_label: String,
    /// Total stickout for the current tool during playback.
    pub tool_stickout: f64,
    /// Cutting length for the current tool during playback.
    pub tool_cutting_length: f64,
    /// Predicted tip deflection for the current cutting sample, in mm.
    /// `None` on rapids, when metrics are unavailable, or when the current
    /// sample cannot be modeled.
    pub tool_deflection_mm: Option<f64>,
    /// Live tri-dexel stock for incremental playback simulation.
    pub live_stock: Option<TriDexelStock>,
    /// Setup group [`Self::live_stock`] belongs to, or `None` when it has not
    /// been claimed by one yet.
    ///
    /// The live stock is not frame-agnostic: a lateral setup replays into a
    /// SETUP-LOCAL stock (G-LATERALSCRUB) while every other setup replays into
    /// the shared zero-rooted global one. Crossing a group boundary can
    /// therefore mean the stock in hand is in the wrong frame entirely, which
    /// a move-index comparison alone would never notice.
    pub live_stock_group: Option<usize>,
    /// Move index the live heightmap has been simulated up to.
    pub live_sim_move: usize,
    /// Current display mesh (may differ from final mesh during scrubbing).
    pub display_mesh: Option<StockMesh>,
    /// Move index represented by `display_mesh` / uploaded GPU stock mesh.
    pub display_mesh_move: Option<usize>,
    /// Wall-clock time of the last live stock remesh/upload. Used to throttle
    /// playback rendering without slowing the timeline/tool marker.
    pub last_mesh_upload_at: Option<std::time::Instant>,
    /// Move index represented by the uploaded tool wireframe. The geometry is
    /// tiny, but recreating its GPU buffer every frame is still avoidable.
    pub tool_gpu_move: Option<usize>,
    /// True when `display_mesh` is the fast top-surface playback preview
    /// rather than the fully closed simulation mesh. When playback pauses,
    /// the next live-sim update replaces it with a full mesh for inspection.
    pub display_mesh_preview: bool,
    /// True for the current frame while the user is dragging a simulation
    /// scrubber/plot. Live stock replay is intentionally deferred until the
    /// drag releases so the UI tracks the pointer immediately.
    pub scrub_drag_active: bool,
    /// Per-vertex deviations from model surface (for deviation coloring).
    ///
    /// One value per vertex of the run's FINAL composite mesh
    /// (`SimulationResults::mesh`), and of no other mesh. The colours go on
    /// the shown stock only when [`Self::display_mesh_is_final`] is true
    /// (render review 2026-10-09, F4).
    pub display_deviations: Option<Vec<f32>>,
    /// True when `display_mesh` is the run's final composite mesh
    /// (`SimulationResults::mesh`, frame-mapped), the one mesh that
    /// [`Self::display_deviations`] belongs to.
    ///
    /// A live, preview or checkpoint mesh has other vertices, also when its
    /// vertex count is the same. Render review 2026-10-09, F4: the deviation
    /// colours were mapped by vertex index onto whatever mesh was shown, so
    /// the uncut block at move 0 showed the final deviations.
    pub display_mesh_is_final: bool,
    /// The scrub stock request of the playback. `Waiting` while the
    /// analysis lane builds the start stock of a backward scrub; the frame
    /// maps no stock (sim perf, scrub off the UI thread).
    pub scrub_stock: ScrubStock,
}

/// The one owner of an open scrub stock request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrubStock {
    /// No request is open. The forward stamp runs on `live_stock`.
    #[default]
    Ready,
    /// A request is open. The playback keeps the stock it shows and stamps
    /// nothing until the answer of this generation arrives.
    Waiting(ScrubWait),
    /// The build for this start stock and group failed. The playback keeps
    /// the stock it shows and stamps nothing. The frame asks again only for
    /// another start stock or group, so a build that fails each time asks
    /// once (sim perf, scrub off the UI thread, stage 2).
    Failed(ScrubFailure),
}

/// The scrub target whose start stock build failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrubFailure {
    /// The stock that the failed request built.
    pub start: ScrubStart,
    /// The setup group of the failed request.
    pub group: usize,
}

/// The open scrub stock request: what the answer installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrubWait {
    /// The generation of the request (`AppController` counts it). The
    /// drain drops an answer of any other generation.
    pub generation: u64,
    /// The stock that the request builds.
    pub start: ScrubStart,
    /// The setup group of the new live stock.
    pub group: usize,
    /// The move index that the new live stock is simulated up to.
    pub resume_move: usize,
}

/// The start stock of a scrub reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrubStart {
    /// The carried start stock of a Z-axis group with no checkpoint.
    Carried,
    /// The checkpoint at this index of `SimulationResults::checkpoints`.
    Checkpoint(usize),
    /// A fresh stock.
    Fresh,
}

impl SimulationPlayback {
    /// Whether the deviation colours belong to the shown stock mesh: it is
    /// the final composite mesh, and it has one vertex per deviation value.
    #[must_use]
    pub fn deviations_fit_display(&self) -> bool {
        self.display_mesh_is_final
            && match (&self.display_deviations, &self.display_mesh) {
                (Some(devs), Some(mesh)) => devs.len() == mesh.vertices.len() / 3,
                _ => false,
            }
    }
}

/// The population one holder-clearance verdict covers (F2.13, G-HOLDERSCOPE).
///
/// `AppController::request_collision_check` examines ONE toolpath — the first
/// that has a result, a cutter and a mesh — while the row it feeds is titled
/// "Holder clearance" for the whole job. A verdict that does not carry its own
/// population cannot say so, and a clear reading off one operation then
/// presents as a clean job-wide verdict.
///
/// `Default` is the EMPTY population: `examined` 0, and [`Self::covers_the_job`]
/// is `false`. A gate handed an empty population must not pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HolderCheckScope {
    /// ENABLED toolpaths the verdict examined — one, or zero, on every
    /// shipped path today.
    ///
    /// Zero is reachable: the selection takes the first toolpath that has a
    /// result and a mesh, with no `enabled` test, and a switched-off
    /// operation keeps its GUI result. A verdict about motion the job does
    /// not contain examines none of the job.
    pub examined: usize,
    /// Enabled toolpaths in the job when the check was submitted — the
    /// population the row is labelled for.
    ///
    /// Deliberately NOT "toolpaths a check could examine". An operation with
    /// no mesh is one this checker cannot reach, and counting it out of the
    /// denominator would let the row read Clear for a job most of which was
    /// never asked about — the same overstatement through a different door.
    pub population: usize,
    /// 1-based position, in the operation list, of the one toolpath examined.
    /// `None` when the verdict covers none, or more than one.
    pub position: Option<usize>,
    /// The id of the one toolpath examined. `None` when no check has run.
    ///
    /// G-RAPIDFRAME: the check walks ONE toolpath, so every
    /// `CollisionEvent::move_index` in its report is that toolpath's OWN
    /// move index, not a run-global one. This id is the only way to place a
    /// holder collision on the simulation timeline. Read
    /// [`SimulationState::located_holder_collisions`], not the raw index.
    pub toolpath_id: Option<ToolpathId>,
}

impl HolderCheckScope {
    /// True only when the verdict covers every enabled operation.
    ///
    /// An empty population is false, not true. Three gates on this repo once
    /// returned `Within` over `sample_range 0..0`.
    pub fn covers_the_job(self) -> bool {
        self.examined > 0 && self.population > 0 && self.examined == self.population
    }

    /// Enabled operations this verdict never examined.
    pub fn unexamined(self) -> usize {
        self.population.saturating_sub(self.examined)
    }
}

/// Verification / check outputs.
#[derive(Default)]
pub struct SimulationChecks {
    /// Rapid-through-stock collisions from last simulation.
    pub rapid_collisions: Vec<RapidCollision>,
    /// Move indices with rapid collisions (for timeline markers).
    pub rapid_collision_move_indices: Vec<usize>,
    /// K1: the obstacle hits of the last simulation
    /// (`SimulationResult::obstacle_collisions`). Each is a collision.
    pub obstacle_collisions: Vec<rs_cam_core::compute::obstacle::ObstacleCollision>,
    /// P22-0c-3: the core contacts of the contact kernel in the last
    /// simulation (`SimulationResult::non_centre_cutting_descents`).
    pub core_contacts: Vec<rs_cam_core::compute::simulate::ToolpathCoreDescent>,
    /// P22-0c-3: the flute-top contacts of the contact kernel in the last
    /// simulation (`SimulationResult::flute_overreach`).
    pub flute_contacts: Vec<rs_cam_core::compute::simulate::ToolpathFluteOverreach>,
    /// P22-0c-4: the shank, holder and shoe contacts of the contact kernel
    /// in the last simulation (`SimulationResult::body_contacts`).
    pub body_contacts: Vec<rs_cam_core::compute::simulate::ToolpathBodyContact>,
    /// Row 5d: the rapids that the cell of the last simulation cannot decide
    /// (`SimulationResult::undecided_rapids`). They are not collisions.
    pub undecided_rapids: Vec<rs_cam_core::compute::simulate::ToolpathUndecidedRapid>,
    /// Row 34, stage 2: the thin, tall wood at the end of each setup of the
    /// last simulation (`SimulationResult::thin_wood`).
    pub thin_wood: Vec<rs_cam_core::stock::standing_islands::ThinWoodReading>,
    /// Full collision report from last dedicated collision check.
    pub collision_report: Option<CollisionReport>,
    /// Min safe stickout from last collision check.
    ///
    /// Written only when the check FOUND collisions; a clear check leaves it
    /// `None`. It therefore says nothing about whether a check has run, and
    /// [`crate::ui::readiness::holder_clearance_check`] no longer reads it as
    /// if it did — see [`Self::checked_at_epoch`].
    pub min_safe_stickout: Option<f64>,
    /// `ProjectSession::simulation_epoch` as it stood when the collision
    /// check that produced the verdict above was SUBMITTED (F2.12,
    /// G-HOLDERSTALE).
    ///
    /// `None` means no check has run. Any other value is compared against the
    /// live epoch by [`SimulationState::collision_check_is_stale`], which is
    /// how the holder-clearance row says its evidence is old. The check reads
    /// the holder assembly, the workholding obstacles, the emitted motion and
    /// the setup frame. Every core door that writes one of those reaches
    /// `ProjectSession::drop_simulation`, so the one epoch follows them all.
    ///
    /// W4: this was the GUI edit counter. The counter moved for edits that
    /// write no project data, so an export wizard field withdrew a verdict it
    /// could not have changed; the epoch moves only where the core drops the
    /// simulation.
    ///
    /// Staleness withdraws a CLEARANCE claim; it never withdraws a measured
    /// STRIKE. See [`crate::ui::readiness::holder_clearance_check`].
    pub checked_at_epoch: Option<u64>,
    /// The population [`Self::collision_report`] was measured over
    /// (F2.13, G-HOLDERSCOPE), stamped at SUBMIT like the counter above.
    ///
    /// `HolderCheckScope::default()` (`examined: 0`) means no check has run.
    /// [`crate::ui::readiness::holder_clearance_check`] reads
    /// [`HolderCheckScope::covers_the_job`] before it lets the row read
    /// `Pass`, so a verdict about one operation of four is never published as
    /// the job's.
    pub checked_scope: HolderCheckScope,
}

impl SimulationChecks {
    /// Total safety-relevant collisions: holder-clearance + rapid-through-stock.
    ///
    /// The single source of truth for every collision tally in the UI
    /// (status bar, workspace badges, timeline, diagnostics). Before W0.3
    /// the status bar counted holder-only while the workspace bar counted
    /// holder+rapid, so the same project could read "0 collisions" at the
    /// bottom and "2!" on the Simulation tab (SHE-002).
    pub fn total_collision_count(&self) -> usize {
        self.holder_strikes() + self.rapid_collisions.len()
    }

    /// The hits of the last dedicated holder check, of each kind (the
    /// workpiece, an obstacle, the stock box). 0 when no check has run.
    ///
    /// The marker and readiness surfaces read it. The findings and the
    /// export read the record of the session instead
    /// (`ProjectSession::current_holder_check`).
    pub fn holder_strikes(&self) -> usize {
        self.collision_report
            .as_ref()
            .map_or(0, |report| report.collisions.len())
    }
}

/// The marker of an accepted simulation run.
///
/// `SimulationState::last_run` holds it from the drain that adopts a run
/// until an edit or a Reset clears it. A re-run releases the view result
/// and keeps the marker, so `SimFreshness::Released` can tell a released
/// run from no run.
pub struct SimulationRunMeta {
    /// `ProjectSession::simulation_epoch` as it stood when the run was
    /// submitted, or `None` for a result with no submit stamp. The
    /// freshness read compares it with the core's drop record to name why
    /// a stale run is stale.
    pub epoch: Option<u64>,
    /// `ProjectSession::simulation_run` right after the core adopted this
    /// run, or `None` when the core refused it (lead amendment to S7-L12).
    /// [`crate::state::freshness::core_holds_the_view_run`] compares it
    /// with the core's run number: presence alone is not identity once
    /// the view keeps its result across an edit.
    pub core_run: Option<u64>,
}

// ---------------------------------------------------------------------------
// Top-level simulation state
// ---------------------------------------------------------------------------

/// Simulation state: results artifact + playback transport + verification checks.
pub struct SimulationState {
    /// Cached simulation results (None = no results yet).
    pub results: Option<SimulationResults>,
    /// Transport / playback state.
    pub playback: SimulationPlayback,
    /// Verification outputs (collisions, etc.).
    pub checks: SimulationChecks,
    /// The last accepted simulation run, if one exists.
    pub last_run: Option<SimulationRunMeta>,
    /// [`crate::state::runtime::GuiState::edit_counter`] as it stood when the
    /// in-flight simulation was SUBMITTED (F2.10, G-LATESIM).
    ///
    /// The drain used to stamp `last_sim_edit_counter` from the live counter
    /// on ARRIVAL, which folded any edit made while the simulation ran into
    /// the record of when it was run — so a result answering a discarded
    /// configuration was recorded as current evidence and
    /// `SimulationState::is_stale` said `false`. Same defect shape as
    /// F2.4's late toolpath result, on the surface an operator reads
    /// collision counts and engagement off.
    ///
    /// `None` means no submit has been seen through this controller, in which
    /// case the drain falls back to the live counter — the old behaviour, and
    /// not a claim this guard can make.
    ///
    /// The analysis lane runs one job at a time and a second submit cancels
    /// the first (`ThreadedComputeBackend::submit_analysis` clears the queue
    /// and sets the cancel flag), so at most one result can arrive per stamp.
    pub submitted_edit_counter: Option<u64>,
    /// `ProjectSession::simulation_epoch` as it stood when the in-flight
    /// simulation was submitted (D7, W0c).
    ///
    /// The core refuses an adopt whose epoch has moved, so this stamp is
    /// what lets a run reach the session at all. `None` means no submit
    /// has been seen through this controller, and then the drain adopts
    /// NOTHING: there is no fallback, because an unstamped result is a
    /// claim this guard cannot make. The view keeps the result and reads
    /// it as not current, which is what F2.10 already asks for.
    pub submitted_simulation_epoch: Option<u64>,
    /// `ProjectSession::simulation_epoch` as it stood when the in-flight
    /// COLLISION check was submitted (F2.12, G-HOLDERSTALE; W4 moved it off
    /// the GUI edit counter).
    ///
    /// The collision lane is the analysis lane, so `submit_analysis` clears
    /// the queue and cancels any in-flight job before queuing a new one. At
    /// most one collision result can therefore arrive per stamp, which is
    /// what makes a single `Option<u64>` sound rather than a map keyed by
    /// run. The drain `take()`s it, so a result with no submit of its own
    /// leaves [`SimulationChecks::checked_at_epoch`] at `None` and the row
    /// reads "Not checked". An unstamped result cannot say when it was
    /// measured, and a holder verdict is a safety claim.
    ///
    /// The simulation carries the same stamp for the same reason
    /// ([`Self::submitted_simulation_epoch`]), and neither one falls back to
    /// a live read.
    pub submitted_collision_epoch: Option<u64>,
    /// The population of the in-flight collision check, stamped at SUBMIT
    /// beside [`Self::submitted_collision_epoch`] (F2.13,
    /// G-HOLDERSCOPE).
    ///
    /// Stamped at submit rather than read live at render, for the reason the
    /// epoch is: it describes what the check COVERED, and the operation list
    /// can move under it while the lane works. An operation added afterwards
    /// moves the epoch, so the row withdraws the claim through staleness
    /// instead of quietly re-scoping a verdict that never saw it.
    pub submitted_collision_scope: Option<HolderCheckScope>,
    /// Row 6c, S2: the toolpath and the inputs of the in-flight collision
    /// check, taken at SUBMIT beside the two stamps above. The drain gives
    /// them to the session with the answer (`Command::AdoptHolderCheck`).
    ///
    /// `None` when no check is in flight, or when the session did not hold
    /// the path that the check walks: the session then stores no answer.
    pub submitted_collision_stamp: Option<(ToolpathId, rs_cam_core::session::HolderCheckStamp)>,
    /// The Simulation panel's slider value while a drag is in progress, in
    /// mm. `None` when no drag is open.
    ///
    /// A draft only (UI-09): the value the project uses is the ONE stored
    /// `ProjectSession::simulation_resolution` (G-RESTRES). The panel sends
    /// one `Command::SetSimulationResolution` when the drag ends, not one
    /// per frame, because each write drops the simulation and the rest
    /// results.
    pub resolution_draft: Option<f64>,
    /// Stock visualization mode.
    pub stock_viz_mode: StockVizMode,
    /// Stock opacity (0.0 = transparent, 1.0 = solid).
    pub stock_opacity: f32,
    /// Runtime-only debugger state and semantic lookup cache.
    pub debug: SimulationDebugState,
    /// The cut metrics whose Inspector card shows the line over time in
    /// place of the histogram. The flip button of each card adds or removes
    /// its metric. Runtime-only: the choice lasts while the app runs, and
    /// `SimulationState` is not saved with the project.
    pub cut_metric_over_time: Vec<DistributionMetric>,
    /// The cut metric whose trace the trace modal shows large, for the
    /// focused toolpath. `None` when the modal is closed. Runtime-only.
    /// Open it through `AppState::open_cut_metric_trace`, which closes the
    /// other modals first.
    pub open_trace: Option<DistributionMetric>,
    /// The move window the trace modal shows, as toolpath-local moves.
    /// `None` is the whole run. Runtime-only; opening a trace resets it.
    pub trace_window: Option<(f64, f64)>,
    /// The tab the Simulation inspector shows (inspector clean-up round 3).
    /// Runtime-only: the choice lasts while the app runs, and it is not
    /// saved with the project.
    pub inspector_tab: SimInspectorTab,
    /// P29-10 10e: the "Cut groups" drawer of the Metrics tab is open.
    /// Closed by default (operator intent: the panel stays quiet; the
    /// detail sits in a closed drawer). Runtime-only.
    pub cut_groups_open: bool,
    /// G-ROUGHCOV A2: the 3D Rough coverage readings of the adopted run,
    /// computed ONCE at adopt from the view's checkpoints. The session copy
    /// of a run keeps no checkpoint (W2-E), so the readings, not the stock,
    /// reach the session, through `ProjectEvidence::rough_coverage`.
    /// [`Self::rough_coverage_of_results`] gives them only while
    /// [`Self::results`] is the run they were read from.
    pub rough_coverage: Option<RoughCoverageMemo>,
}

/// The coverage readings of one run and the run they belong to.
pub struct RoughCoverageMemo {
    run: RoughCoverageRunKey,
    pub readings: Vec<rs_cam_core::stock::standing_islands::RoughCoverageReading>,
}

/// The identity of a run as the view holds it: its boundaries (toolpaths
/// and move ranges) and the address of its first checkpoint `Arc`. The
/// address is stable while the view holds the `Arc`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RoughCoverageRunKey {
    boundaries: Vec<(ToolpathId, usize, usize)>,
    first_checkpoint: Option<usize>,
}

impl RoughCoverageRunKey {
    fn of(results: &SimulationResults) -> Self {
        Self {
            boundaries: results
                .boundaries
                .iter()
                .map(|b| (b.id, b.start_move, b.end_move))
                .collect(),
            first_checkpoint: results
                .checkpoints
                .first()
                .map(|c| Arc::as_ptr(&c.core) as usize),
        }
    }
}

impl RoughCoverageMemo {
    /// The readings of `results`, computed by `session` from the view's
    /// checkpoints (`ProjectSession::rough_coverage_for_run`). The view
    /// keeps the checkpoints; this copies no stock.
    pub fn read(
        session: &rs_cam_core::session::ProjectSession,
        results: &SimulationResults,
    ) -> Self {
        let ids: Vec<ToolpathId> = results.boundaries.iter().map(|b| b.id).collect();
        let checkpoints: Vec<&rs_cam_core::compute::simulate::SimCheckpointMesh> = results
            .checkpoints
            .iter()
            .map(|c| c.core.as_ref())
            .collect();
        Self {
            run: RoughCoverageRunKey::of(results),
            readings: session.rough_coverage_for_run(&ids, &checkpoints),
        }
    }
}

impl SimulationState {
    /// The coverage readings of [`Self::results`], or `None` when the memo
    /// belongs to another run (or there is none). `None` makes the session
    /// read its own stored run or abstain per rough.
    pub fn rough_coverage_of_results(
        &self,
    ) -> Option<&[rs_cam_core::stock::standing_islands::RoughCoverageReading]> {
        let results = self.results.as_ref()?;
        let memo = self.rough_coverage.as_ref()?;
        (memo.run == RoughCoverageRunKey::of(results)).then_some(memo.readings.as_slice())
    }
}

/// A tab of the Simulation inspector (inspector clean-up round 3).
///
/// Operator, 2026-10-13: "can we de-clutter by moving the sections into
/// tabs. default to showing cut metric graphs."
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SimInspectorTab {
    /// The cut-metric charts of the operation under the playhead, then the
    /// limits they do not chart. The default tab.
    #[default]
    Metrics,
    /// The findings of the run: the triage items, the counts, the issue
    /// kinds and the hotspot jump list.
    Warnings,
    /// The operation and the span under the playhead, with their jumps.
    Navigate,
    /// The run as a whole: cycle time, moves and distances.
    Project,
}

impl SimInspectorTab {
    /// The tabs in strip order.
    pub const ALL: [Self; 4] = [Self::Metrics, Self::Warnings, Self::Navigate, Self::Project];

    /// The label on the tab.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Metrics => "Metrics",
            Self::Warnings => "Warnings",
            Self::Navigate => "Navigate",
            Self::Project => "Project",
        }
    }
}

impl Default for SimulationState {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulationDebugState {
    pub fn is_toolpath_expanded(&self, toolpath_id: ToolpathId) -> bool {
        self.expanded_toolpaths.contains(&toolpath_id)
    }

    pub fn set_toolpath_expanded(&mut self, toolpath_id: ToolpathId, expanded: bool) {
        if expanded {
            self.expanded_toolpaths.insert(toolpath_id);
        } else {
            self.expanded_toolpaths.remove(&toolpath_id);
        }
    }

    pub fn toggle_toolpath_expanded(&mut self, toolpath_id: ToolpathId) {
        let expanded = !self.is_toolpath_expanded(toolpath_id);
        self.set_toolpath_expanded(toolpath_id, expanded);
    }

    fn sync_semantic_indexes(&mut self, gui: &GuiState, boundaries: &[ToolpathBoundary]) {
        let boundary_ids: HashSet<_> = boundaries.iter().map(|boundary| boundary.id).collect();
        self.semantic_indexes
            .retain(|toolpath_id, _| boundary_ids.contains(toolpath_id));
        self.expanded_toolpaths
            .retain(|toolpath_id| boundary_ids.contains(toolpath_id));

        for toolpath_id in boundary_ids {
            let Some(trace) = gui
                .toolpath_rt
                .get(&toolpath_id)
                .and_then(|rt| rt.semantic_trace.as_ref())
            else {
                self.semantic_indexes.remove(&toolpath_id);
                continue;
            };

            let needs_rebuild = self
                .semantic_indexes
                .get(&toolpath_id)
                .is_none_or(|index| index.trace_item_count != trace.items.len());
            if needs_rebuild {
                self.semantic_indexes
                    .insert(toolpath_id, SimulationSemanticIndex::build(trace));
            }
        }
    }
}

impl SimulationSemanticIndex {
    #[expect(
        clippy::indexing_slicing,
        reason = "item_index from enumerate(), bounded by trace.items"
    )]
    fn build(trace: &ToolpathSemanticTrace) -> Self {
        let mut item_index_by_id = HashMap::with_capacity(trace.items.len());
        let mut child_indices_by_parent: HashMap<Option<u64>, Vec<usize>> = HashMap::new();
        let mut move_item_indices = Vec::new();

        for (item_index, item) in trace.items.iter().enumerate() {
            item_index_by_id.insert(item.id, item_index);
            child_indices_by_parent
                .entry(item.parent_id)
                .or_default()
                .push(item_index);
            if item.move_start.is_some() && item.move_end.is_some() {
                move_item_indices.push(item_index);
            }
        }

        let mut depths = vec![0; trace.items.len()];
        for (item_index, item) in trace.items.iter().enumerate() {
            let mut depth = 0usize;
            let mut current_parent = item.parent_id;
            while let Some(parent_id) = current_parent {
                depth += 1;
                current_parent = item_index_by_id
                    .get(&parent_id)
                    .and_then(|parent_index| trace.items.get(*parent_index))
                    .and_then(|parent| parent.parent_id);
            }
            depths[item_index] = depth;
        }

        Self {
            trace_item_count: trace.items.len(),
            move_item_indices,
            item_index_by_id,
            child_indices_by_parent,
            depths,
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "item indices from move_item_indices, bounded by trace.items"
    )]
    fn active_item_index(&self, trace: &ToolpathSemanticTrace, local_move: usize) -> Option<usize> {
        self.move_item_indices
            .iter()
            .copied()
            .filter(|item_index| {
                let item = &trace.items[*item_index];
                item.move_start.is_some_and(|start| start <= local_move)
                    && item.move_end.is_some_and(|end| local_move <= end)
            })
            .max_by(|left, right| {
                let left_item = &trace.items[*left];
                let right_item = &trace.items[*right];
                let left_span =
                    left_item.move_end.unwrap_or(usize::MAX) - left_item.move_start.unwrap_or(0);
                let right_span =
                    right_item.move_end.unwrap_or(usize::MAX) - right_item.move_start.unwrap_or(0);
                self.depths[*left]
                    .cmp(&self.depths[*right])
                    .then_with(|| right_span.cmp(&left_span))
                    .then_with(|| left_item.id.cmp(&right_item.id))
            })
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "index from item_index_by_id, bounded by trace.items"
    )]
    fn ancestry(
        &self,
        trace: &ToolpathSemanticTrace,
        item_index: usize,
    ) -> Vec<ToolpathSemanticItem> {
        let mut ancestry = Vec::new();
        let mut cursor = Some(item_index);
        while let Some(index) = cursor {
            let item = trace.items[index].clone();
            cursor = item
                .parent_id
                .and_then(|parent_id| self.item_index_by_id.get(&parent_id).copied());
            ancestry.push(item);
        }
        ancestry.reverse();
        ancestry
    }
}

impl SimulationPlayback {
    /// Drop the live scrub stock and leave it unclaimed.
    ///
    /// The live stock is LAZY (M5, memory programme 2026-10-01). The first
    /// scrub or playback frame (`app::simulation::update_live_sim`) reads
    /// `live_stock_group == None` and allocates a stock in the frame of the
    /// group under the playhead. A run that nobody scrubs holds no live grid.
    ///
    /// It also drops the open scrub request: the drain then drops its
    /// answer, which belongs to the released stock.
    pub fn release_live_stock(&mut self) {
        self.live_stock = None;
        self.live_stock_group = None;
        self.live_sim_move = 0;
        self.scrub_stock = ScrubStock::Ready;
    }
}

impl SimulationState {
    /// Release the view artifacts of the previous run before a new run
    /// starts (M1, memory programme 2026-10-01).
    ///
    /// Before M1 the old result stayed in memory for the whole new run. The
    /// drain replaced it only when it adopted the new result, so old and new
    /// existed together: 8.1 + 6.7 = 14.8 GB peak on rivmap350 at 0.2 mm.
    ///
    /// This call drops every artifact that the view owns for the old run:
    /// the composite mesh, the checkpoint handles, the playback stream, the
    /// view copy of the prior stocks, the live stock, the display mesh, the
    /// display deviations and the rapid collisions of that run. It keeps the
    /// holder-clearance verdict, because a different lane owns it and it
    /// carries its own epoch. It keeps `last_run`, so
    /// `SimFreshness::Released` can name the released run. It does NOT
    /// touch the session: the core `SimulationResult` keeps the prior stocks
    /// that rest generation reads, so a rest cascade still starts.
    ///
    /// What the operator sees:
    /// - While the new run works, [`crate::state::freshness::SimFreshness`]
    ///   reads `Running` and the viewport shows no simulated stock.
    /// - When the run lands, the drain adopts it as before.
    /// - When the run is cancelled or fails, the view holds no result and
    ///   reads `NoRun` ("Not run"). The drain posts a notification that
    ///   names the release, so the old result does not vanish silently.
    ///   The core still holds the old simulation, so rest operations still
    ///   generate and export still reads its trace.
    pub fn release_for_new_run(&mut self) {
        self.results = None;
        let playback = &mut self.playback;
        playback.release_live_stock();
        playback.playing = false;
        playback.current_move = 0;
        playback.partial_move = 0.0;
        playback.tool_position = None;
        playback.display_mesh = None;
        playback.display_mesh_move = None;
        playback.display_mesh_preview = false;
        playback.display_deviations = None;
        playback.display_mesh_is_final = false;
        playback.last_mesh_upload_at = None;
        playback.tool_gpu_move = None;
        self.checks.rapid_collisions = Vec::new();
        self.checks.rapid_collision_move_indices = Vec::new();
        self.checks.obstacle_collisions = Vec::new();
        self.checks.core_contacts = Vec::new();
        self.checks.flute_contacts = Vec::new();
        self.checks.body_contacts = Vec::new();
        self.checks.undecided_rapids = Vec::new();
        self.checks.thin_wood = Vec::new();
    }
}

impl Default for SimulationPlayback {
    fn default() -> Self {
        Self {
            playing: false,
            current_move: 0,
            partial_move: 0.0,
            speed: 500.0,
            tool_position: None,
            tool_radius: 0.0,
            tool_type_label: String::new(),
            tool_stickout: 0.0,
            tool_cutting_length: 0.0,
            tool_deflection_mm: None,
            live_stock: None,
            live_stock_group: None,
            live_sim_move: 0,
            display_mesh: None,
            display_mesh_move: None,
            last_mesh_upload_at: None,
            tool_gpu_move: None,
            display_mesh_preview: false,
            scrub_drag_active: false,
            display_deviations: None,
            display_mesh_is_final: false,
            scrub_stock: ScrubStock::Ready,
        }
    }
}

#[cfg(test)]
mod tests;
