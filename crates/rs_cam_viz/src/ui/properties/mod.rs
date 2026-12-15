mod feeds_speeds;
mod geometry_tab;
mod getting_started;
pub mod head;
pub mod lineage;
mod linking_dressup;
mod machine_panel;
pub mod map_row;
mod model_sim_panels;
pub mod obstacles;
pub mod operations;
mod panel_apply;
mod pills;
pub mod pins;
mod placement;
mod selection_section;
#[cfg(test)]
pub(crate) use selection_section::counts_text as selection_counts_text;
pub mod post;
pub mod setup;
mod shoe_row;
pub mod stock;
pub mod stock_changes;
mod tab_badges;
pub mod tool;
mod toolpath_panel;

pub(crate) use feeds_speeds::draw_emitted_feeds_line;
#[cfg(test)]
pub(crate) use feeds_speeds::{FEEDS_WARNING_PREFIX, feeds_line_mark};
pub use operations::{
    DepthBeyondStock, DiagramFloor, FaceFloor, FloorInputs, FloorRun, ThroughCut,
    ToolpathValidationContext, admit_heights_edit, bottom_z_pin_note, collect_diagnostics,
    depth_beyond_stock, draw_height_diagram, floor_runs, profile_through_cut,
    profile_through_cut_line, validate_toolpath, validate_toolpath_config,
};
#[cfg(test)]
pub(crate) use panel_apply::apply_head;
pub(crate) use panel_apply::{
    apply_obstacle_draft, apply_stock_draft, commit_tool_draft, part_models_first,
    stock_edit_command,
};
pub use tab_badges::{REST_MACHINING_LABEL, height_order_badge, rest_machining_row};

// The children of this module. Every name below is a private re-export: it
// keeps the item's path at `ui::properties::<name>`, which is what a
// descendant such as `operations/boundary_2d.rs` (`super::super::dv`) or
// `pills.rs` (`super::prov_from_chipload`) resolves through.
use feeds_speeds::prov_from_chipload;
use linking_dressup::{advanced, dv, dv_narrowed, dv_opt, dv_pill_opt, p, through_cut_line};
use machine_panel::draw_machine_panel;
use model_sim_panels::{draw_model_properties, draw_simulation_panel};
use panel_apply::{
    apply_panel_command, apply_setup_draft, flush_machine_snapshot, flush_post_snapshot,
    flush_tool_draft, flush_toolpath_snapshot,
};
use toolpath_panel::draw_toolpath_panel;

use crate::state::AppState;
use crate::state::job::{ModelId, ObstacleId, SetupId, ToolId};
use crate::state::selection::Selection;
use crate::state::toolpath::{BoundarySource, ToolpathEntry, ToolpathId};
use crate::ui::AppEvent;

/// Candidate source toolpath for a `BoundarySource::DerivedRestRegions`
/// picker: (id, display name, whether its cached result already has
/// non-empty rest regions ready to use, and — when ready — the regions
/// themselves). The regions are captured here rather than re-fetched later
/// so the Machining Boundary panel can run
/// [`rs_cam_core::surface::rest_field::classify_rest_regions`] against the SOURCE's
/// regions (sliver-storm / giant-region warning, 2026-07-06 incident)
/// without new session/runtime plumbing.
/// The trailing `Option<f64>` is the SOURCE toolpath's covered XY footprint
/// (mm²), read off its own rest grid — the honest denominator for the
/// giant-region share (`MEASUREMENT_DOMAINS.md` LH-2). `None` when that
/// toolpath carries no rest grid: **not measured**, which classifies as
/// silence (C2 — it used to be spelled `0.0`).
type BoundaryRestCandidate = (
    ToolpathId,
    String,
    bool,
    Option<std::sync::Arc<Vec<rs_cam_core::polygon::Polygon2>>>,
    Option<f64>,
    // G-C (§6): the top Z of the source's regions
    // (`Produced::rest_regions_top_z`).
    Option<f64>,
);

/// G-C (§2): a rest-regions consumer whose tool is larger than its
/// source's (core `ProjectSession::larger_rest_consumer`), and whether
/// `Inside` containment would collapse its boundary.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RestContainment {
    pub larger: rs_cam_core::session::LargerRestConsumer,
    pub inside: crate::state::runtime::InsideAnswer,
}

impl RestContainment {
    /// The hover of a refused containment option (`Center`, `Outside`)
    /// and of the `[Use Inside]` act: the sizes, the overrun and the fix.
    pub fn hover(&self) -> String {
        let l = &self.larger;
        let sizes = format!(
            "This tool (\u{00D8}{:.2}) is larger than the tool of '{}' (\u{00D8}{:.2}). \
             It could cut {:.2} mm past that op's boundary.",
            2.0 * l.tool_radius_mm,
            l.source_name,
            2.0 * l.source_tool_radius_mm,
            l.overrun_mm(),
        );
        match &self.inside {
            crate::state::runtime::InsideAnswer::Keeps => format!("{sizes} Use Inside."),
            crate::state::runtime::InsideAnswer::Collapses(_) => format!(
                "{sizes} Inside leaves no area for this tool here: use a tool no larger \
                 than \u{00D8}{:.2}.",
                2.0 * l.source_tool_radius_mm
            ),
            crate::state::runtime::InsideAnswer::Unknown(why) => format!("{sizes} {why}"),
        }
    }
}

/// G-C: the [`RestContainment`] of the toolpath `id`: `.0` for its stored
/// `DerivedRestRegions` source, `.1` for the source that the `Rest Regions`
/// pick writes (the first candidate, D-2) while the source is another
/// one and the containment is not `Inside`.
fn rest_containment_inputs(
    id: ToolpathId,
    session: &rs_cam_core::session::ProjectSession,
    gui: &crate::state::runtime::GuiState,
    candidates: &[BoundaryRestCandidate],
) -> (Option<RestContainment>, Option<RestContainment>) {
    use rs_cam_core::compute::config::{BoundaryContainment, BoundarySource};
    let Some((index, tc)) = session.find_toolpath_config_by_id(id) else {
        return (None, None);
    };
    if !tc.boundary.enabled {
        return (None, None);
    }
    let check = |source: ToolpathId| {
        let larger = session.larger_rest_consumer(index, source)?;
        let ask = || {
            let mut boundary = tc.boundary.clone();
            boundary.source = BoundarySource::DerivedRestRegions {
                source_toolpath_id: source,
            };
            boundary.containment = BoundaryContainment::Inside;
            match session.boundary_collapse_with(index, &boundary) {
                Ok(None) => crate::state::runtime::InsideAnswer::Keeps,
                Ok(Some(collapse)) => {
                    crate::state::runtime::InsideAnswer::Collapses(collapse.message())
                }
                Err(error) => crate::state::runtime::InsideAnswer::Unknown(error.to_string()),
            }
        };
        let source_result = gui
            .toolpath_rt
            .get(&source)
            .and_then(|rt| rt.run.result())
            .map(|result| &result.annotated);
        let inside = match gui.toolpath_rt.get(&id) {
            Some(rt) => rt.inside_memo.answer(
                session.toolpath_revision_at(index),
                source,
                source_result,
                ask,
            ),
            None => ask(),
        };
        Some(RestContainment { larger, inside })
    };
    match tc.boundary.source {
        BoundarySource::DerivedRestRegions { source_toolpath_id } => {
            (check(source_toolpath_id), None)
        }
        _ if tc.boundary.containment != BoundaryContainment::Inside => (
            None,
            candidates.first().and_then(|candidate| check(candidate.0)),
        ),
        BoundarySource::Stock
        | BoundarySource::ModelSilhouette
        | BoundarySource::Selection { .. }
        | BoundarySource::PlannedTierRegions { .. } => (None, None),
    }
}

/// The part's covered XY footprint (mm²) measured on a rest grid — the
/// denominator [`rs_cam_core::surface::rest_field::classify_rest_regions`] requires.
/// `None` when there is no grid to measure it on.
fn rest_grid_footprint_area(
    grid: Option<&rs_cam_core::surface::rest_field::RestGrid>,
) -> Option<f64> {
    grid.map(rs_cam_core::surface::rest_field::RestGrid::covered_footprint_area_mm2)
}

/// What one frame of a scratch-copy panel did to its draft (WP6).
///
/// An immediate-mode panel writes a CLONE of the project record and
/// applies one `Command` when an edit finishes. This is what the panel
/// reports back, so the caller knows when to apply and when the draft
/// may be dropped.
///
/// Plan §19 ruling 8 sets the two commit rules. A `DragValue` or a
/// `Slider` applies on release or on lost focus, never per frame: each
/// frame of a drag used to push an event that dropped every cached
/// result. A checkbox, a combo, a button and a text field apply on
/// `changed()`, which is one event per operator action already.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PanelEdit {
    /// A widget wrote the draft this frame.
    pub changed: bool,
    /// An edit FINISHED this frame, so the caller applies its command.
    pub committed: bool,
    /// A widget of this panel is still dragged or focused. The draft
    /// must survive the frame; `false` lets the caller drop it and read
    /// the session again, which is how an edit from another surface
    /// reaches the panel.
    pub in_flight: bool,
}

impl PanelEdit {
    /// Read a `DragValue` or a `Slider` response.
    pub fn drag(&mut self, response: &egui::Response) {
        self.changed |= response.changed();
        self.committed |= response.drag_stopped() || response.lost_focus();
        self.in_flight |= response.dragged() || response.has_focus();
    }

    /// Read a checkbox, combo, button or text-field response.
    pub fn click(&mut self, response: &egui::Response) {
        self.changed |= response.changed();
        self.committed |= response.changed();
        self.in_flight |= response.has_focus();
    }

    /// Record a finished edit a `Response` cannot report — a helper that
    /// answers `bool`, or a deferred structural change.
    pub fn commit(&mut self) {
        self.changed = true;
        self.committed = true;
    }
}

pub fn draw(ui: &mut egui::Ui, state: &mut AppState, events: &mut Vec<AppEvent>) {
    // IC1: a combo in the value column must fit the 240-point rail. egui's
    // default minimum (100 points) does not; every inspector combo also
    // truncates its text at the panel edge.
    ui.spacing_mut().combo_width = crate::ui::tokens::INSPECTOR_COMBO_WIDTH;
    // Show simulation panel only when in the Simulation workspace
    if state.workspace == crate::state::Workspace::Simulation && state.simulation.has_results() {
        draw_simulation_panel(ui, state, events);
        return;
    }

    // Flush pending undo snapshots when selection changes away from a tracked panel.
    flush_tool_draft(state);
    flush_post_snapshot(state);
    flush_machine_snapshot(state);
    flush_toolpath_snapshot(state);
    // P4.3: the pick mode and the `+ Rule` draft end when no toolpath is
    // on screen.
    if !matches!(*state.focus(), Selection::Toolpath(_)) {
        state.gui.selection_ui.keep_only(None);
    }

    // UI flow review Stage 0: the automation ids of the panel start with
    // the focus kind ("stock.", "tool."); the toolpath tabs set their own.
    let _scope = crate::ui::automation::Scope::enter(ui.ctx(), state.focus().wire_kind());
    match state.focus().clone() {
        Selection::None => draw_nothing_selected(ui, state, events),
        Selection::Stock => draw_stock_selection(ui, state, events),
        Selection::PostProcessor => draw_post_selection(ui, state),
        Selection::Machine => draw_machine_selection(ui, state, events),
        Selection::Model(id) => draw_model_selection(ui, state, events, id),
        Selection::Tool(id) => draw_tool_selection(ui, state, events, id),
        Selection::Setup(setup_id) => draw_setup_selection(ui, state, events, setup_id),
        Selection::Obstacle(setup_id, obstacle_id) => {
            draw_obstacle_selection(ui, state, events, setup_id, obstacle_id);
        }
        Selection::Toolpath(id) => draw_toolpath_selection(ui, state, events, id),
    }
}

// ── Toolpath property tab system ─────────────────────────────────────────
// The per-toolpath properties panel has four concern tabs (operator ruling
// R2, 2026-10-30; P5b, 2026-11-03: the Feeds tab merged into Passes).
// Geometry (what the op cuts: the input model, the selected items, the
// floor face, the machining boundary and the reach row) comes first.
// Passes holds the envelope plot, the nomogram, the start stock, the op
// parameters, the speeds and the Suggest card (the "Cut" and "Feeds" tabs
// before). Then Heights (Z planes) and Linking (how moves connect, arc
// fitting and dogbone; the Dressup tab before R2).
// The tool is not on a tab: it is the Tool row of the inspector header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolpathTab {
    Geometry,
    Passes,
    Heights,
    Linking,
}

impl ToolpathTab {
    /// The tabs in strip order (R2).
    pub const ALL: &[ToolpathTab] = &[
        ToolpathTab::Geometry,
        ToolpathTab::Passes,
        ToolpathTab::Heights,
        ToolpathTab::Linking,
    ];

    fn label(self) -> &'static str {
        match self {
            ToolpathTab::Geometry => "Geometry",
            ToolpathTab::Passes => "Passes",
            ToolpathTab::Heights => "Heights",
            ToolpathTab::Linking => "Linking",
        }
    }

    /// The canonical agent-facing key of this tab.
    ///
    /// UI-06: this is the ONE key table of the GUI. [`Self::parse`] reads
    /// every key back to its own variant.
    pub fn key(self) -> &'static str {
        match self {
            ToolpathTab::Geometry => "geometry",
            ToolpathTab::Passes => "passes",
            ToolpathTab::Heights => "heights",
            ToolpathTab::Linking => "linking",
        }
    }

    /// Parse the agent-facing tab key used by the MCP `set_ui_view` tool.
    ///
    /// Every [`Self::key`] parses back to its own variant. P5b: the Feeds tab
    /// merged into Passes, so `feeds` and `feeds_speeds` open Passes (a
    /// link to the feeds rows opens the tab that holds them).
    /// W2b: the old keys `cut` and `dressup` are gone (no-legacy ruling).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "geometry" => Some(ToolpathTab::Geometry),
            "passes" | "feeds" | "feeds_speeds" => Some(ToolpathTab::Passes),
            "heights" => Some(ToolpathTab::Heights),
            "linking" => Some(ToolpathTab::Linking),
            _ => None,
        }
    }

    /// R2: true when the tab holds a control for `operation`. A tab with no
    /// control is not drawn. Each answer reads the op catalog:
    ///
    /// - Geometry: every op reads an input model (the Input row).
    /// - Passes: every op has a registry editor
    ///   (`operations::registry::OP_UI_ROWS`, held against
    ///   `OperationType::ALL` by `operations_registry`) and a feed.
    /// - Heights: every op has a Z plane set.
    /// - Linking: arc fitting applies to every op.
    ///
    /// No shipped op hides a tab today; the predicate is the one place that
    /// decides it.
    pub fn applies(self, operation: &crate::state::toolpath::OperationConfig) -> bool {
        let _ = operation;
        match self {
            ToolpathTab::Geometry
            | ToolpathTab::Passes
            | ToolpathTab::Heights
            | ToolpathTab::Linking => true,
        }
    }
}

/// Owned inputs assembled for the production toolpath-properties panel.
///
/// The entry and both static diagnostic contexts are captured together so a
/// caller cannot render a resolved toolpath while accidentally substituting
/// `None` for one of the contexts.
pub struct ToolpathPanelSnapshot {
    pub entry: ToolpathEntry,
    pub preconditions: rs_cam_core::diagnostics::diagnose::PreconditionContext,
    pub model_refs: rs_cam_core::diagnostics::diagnose::ModelRefContext,
    /// F114, P29-9: the session door's Suggest slots of this toolpath
    /// (`ProjectSession::suggest_slots`): the model box (Q1), the stock,
    /// the setup fact and the earlier leave. Every feeds door of the panel
    /// (the memo, the pills, the envelope and the card) builds its context
    /// from them with the entry's dressups (`SuggestSlots::context`), so
    /// the GUI reads the plan facts that MCP and the CLI read.
    pub suggest_slots: rs_cam_core::feeds::suggest::SuggestSlots,
    /// The records of the Suggest run behind this toolpath's recipe, from
    /// `ProjectSession::suggest_warnings_for_toolpath`. The diagnostics
    /// ribbon reads them, so the GUI and MCP report the same rule ids
    /// (ruling R4, 2026-09-24). `None` when no field carries a Suggest
    /// source, or when Suggest refuses the pairing.
    pub suggest_warnings: Option<Vec<rs_cam_core::feeds::suggest::SuggestWarning>>,
}

/// Build the production panel snapshot from session config + GUI runtime.
///
/// This is public only so integration sentries can exercise the exact assembly
/// used by [`draw`], rather than manually recreating its contexts.
pub fn toolpath_panel_snapshot(
    id: crate::state::toolpath::ToolpathId,
    session: &rs_cam_core::session::ProjectSession,
    gui: &crate::state::runtime::GuiState,
) -> Option<ToolpathPanelSnapshot> {
    let (_, tc) = session.find_toolpath_config_by_id(id)?;
    let rt = gui.toolpath_rt.get(&id);
    let default_rt = crate::state::runtime::ToolpathRuntime::new(true);
    let rt = rt.unwrap_or(&default_rt);
    let entry = ToolpathEntry {
        id: tc.id,
        pill_stamped_fields: Vec::new(),
        feeds_lock: tc.feeds_lock,
        name: tc.name.clone(),
        enabled: tc.enabled,
        visible: rt.visible,
        locked: rt.locked,
        tool_id: tc.tool_id,
        model_id: tc.model_id,
        operation: tc.operation.clone(),
        dressups: tc.dressups.clone(),
        heights: tc.heights.clone(),
        boundary: tc.boundary.clone(),
        rest_analysis: tc.rest_analysis.clone(),
        coolant: tc.coolant,
        pre_gcode: tc.pre_gcode.clone().unwrap_or_default(),
        post_gcode: tc.post_gcode.clone().unwrap_or_default(),
        stock_source: tc.stock_source,
        run: rt.run.clone(),
        stale_since: rt.stale_since,
        auto_regen: rt.auto_regen,
        feeds_result: rt.feeds_result.clone(),
        feeds_memo: rt.feeds_memo.clone(),
        feeds_provenance: tc.feeds_provenance.clone(),
        planner_origin: tc.planner_origin.clone(),
        debug_options: tc.debug_options,
        debug_trace: rt.debug_trace.clone(),
        semantic_trace: rt.semantic_trace.clone(),
        debug_trace_path: rt.debug_trace_path.clone(),
    };
    Some(ToolpathPanelSnapshot {
        entry,
        preconditions: session.precondition_context_for_toolpath(tc),
        model_refs: session.model_ref_context_for_toolpath(tc),
        // F114, P29-9: the one place the panel's Suggest slots enter: the
        // session door of the STORED toolpath.
        suggest_slots: session.suggest_slots(tc),
        suggest_warnings: session
            .tools()
            .iter()
            .find(|tool| Some(tool.id) == tc.tool_id)
            .and_then(|tool| session.suggest_warnings_for_toolpath(tc, tool)),
    })
}

/// Every read-only value the toolpath inspector draws from, assembled once.
///
/// UI-01: `draw_toolpath_panel` took 25 parameters, 21 of which were this
/// read side. A caller that assembles that list by hand can pass a default
/// for one and still get a panel that renders, so the list is a struct and
/// one function builds it. [`ToolpathPanelSnapshot`] beside it carries the
/// part the panel EDITS; this carries the part it only READS.
pub(crate) struct ToolpathPanelInputs {
    pub tools: Vec<(crate::state::job::ToolId, String, f64)>,
    /// R2 / 6.F4: the refusal of each project tool that the op does not
    /// accept, from core `ProjectSession::tool_fit` (the acceptance door of
    /// the add). The Tool combo greys these tools and shows the text.
    pub tool_refusals: Vec<(crate::state::job::ToolId, String)>,
    /// R2: the no-tool state of the op (`ProjectSession::no_tool_state`),
    /// or `None` when it has a tool.
    pub no_tool_state: Option<String>,
    pub models: Vec<(crate::state::job::ModelId, String)>,
    /// The "Selection" boundary source is enabled: a model of the project
    /// holds a drawing item or a face item (geometry selection P4.3).
    pub boundary_selection_enabled: bool,
    /// The boundary selection that the "Selection" source button writes,
    /// and that a boundary `Reset` restores
    /// (`ProjectSession::boundary_selection_default`).
    pub boundary_default: rs_cam_core::selection::Selection,
    /// The `selection_status` answer for the op selection (P4.3), through
    /// the `SelectionStatus` query. `None` for an op that holds no
    /// selection; `Err` is an error that is not a selection refusal.
    pub selection_report: Option<SelectionRead>,
    /// The `selection_status` answer for the boundary selection. `None`
    /// when the boundary source is not a selection.
    pub boundary_report: Option<SelectionRead>,
    /// P4.4: the keys that "Show me" frames for each note of
    /// `selection_report` and of `boundary_report`
    /// (`selection_highlight::note_item_keys`).
    pub selection_note_items: Vec<Vec<rs_cam_core::selection::MatchKey>>,
    pub boundary_note_items: Vec<Vec<rs_cam_core::selection::MatchKey>>,
    /// The item kinds that the model of the toolpath holds
    /// (`state::pick::held_kinds`). The Selection section reads it for the
    /// placeholder of an empty list and the rule presets (W3h).
    pub toolpath_model_kinds: std::collections::BTreeSet<rs_cam_core::selection::ItemKind>,
    /// The "Rule…" offers of the open row menu of the Geometry tab
    /// (GT-3, core `ProjectSession::rule_offers`). Empty while no menu of
    /// this toolpath is open: the offers are read only for the open menu.
    pub rule_offers: Vec<rs_cam_core::session::RuleOffer>,
    pub tool_configs: Vec<(crate::state::job::ToolId, crate::state::job::ToolConfig)>,
    pub boundary_source_candidates: Vec<BoundaryRestCandidate>,
    /// Names of toolpaths currently consuming THIS one's rest-depth analysis
    /// as a `DerivedRestRegions` machining boundary (P2 pencil-panel
    /// consolidation, §2) — empty when nothing depends on it yet.
    pub rest_region_consumers: Vec<String>,
    /// The rest-heatmap overlay is on. The inspector draws the SELECTED
    /// toolpath, so this is the overlay demand for THIS operation. W2
    /// (G-STARTFROM): the second demand for the rest dials, beside a
    /// regions consumer. The disclosure appears for either.
    pub rest_heatmap_on: bool,
    pub validation: ToolpathValidationContext,
    pub material: rs_cam_core::material::Material,
    pub machine: rs_cam_core::machine::MachineProfile,
    pub spindle_strategy: rs_cam_core::feeds::SpindleStrategy,
    /// Feeds contract P21b: the stored operator RPM ceiling
    /// (`PostConfig::spindle_rpm_ceiling`), kept under `MatchChart` too.
    pub spindle_rpm_ceiling: Option<u32>,
    pub model_is_step_missing_brep: bool,
    /// THE heights of the toolpath (geometry selection P3.1:
    /// `ProjectSession::toolpath_heights`), or the text of its error.
    pub toolpath_heights: Option<Result<rs_cam_core::session::ToolpathHeights, String>>,
    pub stale_default_defects: Vec<rs_cam_core::compute::validate::StaleDefault>,
    /// The project load report, shared with every other surface through
    /// the session memo. The panel reads one row of it through
    /// [`Self::load_verdict`]. The row is not cloned: a verdict carries the
    /// kinematic move rows, and a clone per frame cost more than the frame.
    pub load_report: std::sync::Arc<rs_cam_core::tool_load::ToolLoadReport>,
    /// The index of this toolpath's row in `load_report`, or `None` when
    /// the report holds no row for it (disabled, or no tool).
    pub load_verdict_index: Option<usize>,
    /// K5 ReachFlute: what a fresh simulation measured for this toolpath
    /// (core `ProjectSession::flute_reach_measured` with the GUI's cut
    /// trace), or `None`.
    pub flute_reach: Option<rs_cam_core::compute::simulate::FluteReach>,
    /// G-CENTRECUT (P22-0c-3): what a fresh simulation measured on the core
    /// of this toolpath (core `ProjectSession::core_contact_measured` with
    /// the GUI's cut trace), or `None`.
    pub core_contact: Option<rs_cam_core::compute::simulate::CoreContact>,
    pub tab_override: Option<ToolpathTab>,
    /// The holes of a drill op as generation resolves them
    /// (`ProjectSession::hole_selection`, geometry selection P2.3c):
    /// the items to pick, which of them the selection holds, and the
    /// refusal. `None` for every other op.
    pub holes: Option<rs_cam_core::session::HoleSelection>,
    /// W5 (F12): the hole centres a Pin Drill drills, in the emission
    /// frame (core `ProjectSession::pin_drill_holes`: the stock pins of its
    /// size and its picked holes). Empty for every other op.
    pub pin_holes: Vec<[f64; 2]>,
    /// What the Reach row of the Geometry tab prints (P5, R3).
    pub reach: ReachPanelSummary,
    /// F2.2 — the header prints this in place of the raw `ComputeStatus`,
    /// which cannot say "generated, then edited".
    pub freshness: crate::state::freshness::FreshnessState,
    /// W2.5 (D10): the feed stage of the stored result, the one export
    /// emits. `None` when the toolpath has no stored result.
    pub feed_stage: Option<rs_cam_core::session::FeedStage>,
    /// P30-1: the record of the feeds that an export of this toolpath emits
    /// now (`ProjectSession::emitted_feeds`, memoised in core). The Passes
    /// tab prints its line. `None` when the toolpath has no stored result.
    pub emitted_feeds: Option<rs_cam_core::session::EmittedFeeds>,
    /// P30-2: the feed modulation of this toolpath's stored result
    /// (`ProjectSession::run_modulation_of`), the value every session door
    /// of the limit rows reads. The feeds memo builds the card rows with it.
    pub run_modulation: rs_cam_core::dressup::feed_modulation::RunModulation,
    /// G-B: the feed caps of the stored result, counted once per result
    /// (`ToolpathRuntime::caps`). `None` when no move has a cap.
    pub caps: Option<crate::state::runtime::CapFigures>,
    /// G-E (3): why this toolpath's rest-regions boundary refuses
    /// generation (`ProjectSession::rest_boundary_refusal`), or `None`.
    /// The header draws a short face with an action for it.
    pub rest_boundary_refusal: Option<rs_cam_core::session::RestBoundaryRefusal>,
    /// G-C (§2): the D53 state of the stored rest-regions source.
    pub rest_containment: Option<RestContainment>,
    /// G-C (D-2): the D53 state of the source the `Rest Regions` pick
    /// writes.
    pub rest_pick: Option<RestContainment>,
    /// Operator ruling 2026-10-15: this rest toolpath's current comparison
    /// with fresh stock, when one was asked for
    /// (`ProjectSession::current_rest_fresh_comparisons`).
    pub rest_fresh: Option<rs_cam_core::compute::toolpath_stats::FreshTwinTime>,
    /// H2: the dust shoe row of the Heights tab. `None` when the machine
    /// head has no dust shoe.
    pub shoe: Option<ShoeRowInputs>,
    /// W2b: THE run state of the toolpath (`freshness::run_state_of`, the
    /// door MCP `list_toolpaths` reads). The status line reads it.
    pub run_state: Option<rs_cam_core::session::RunState>,
    /// S1C (F11): the verdict, the status text and the line of the op from
    /// the one verdict door ([`inspector_banner`]). The status line prints
    /// them. The
    /// builder leaves it `None`: it has no simulation state. The draw site
    /// fills it.
    pub banner: Option<crate::ui::verdict::OpBanner>,
    /// G-MAXDEPTH (C2): THE read of the max depth of cut of this toolpath
    /// (`ProjectSession::max_depth_of_cut_state`). The Linking tab row
    /// reads the Auto depth and the warning states from it.
    pub max_depth: Option<rs_cam_core::session::MaxDepthOfCutState>,
}

/// One `selection_status` read: the report, or the error text of an error
/// that is not a selection refusal.
pub(crate) type SelectionRead =
    Result<std::sync::Arc<rs_cam_core::session::SelectionReport>, String>;

/// The `selection_status` answer for `target` of toolpath `index`, through
/// the `SelectionStatus` query (the GUI reach of the row, P4.3).
fn selection_read(
    session: &rs_cam_core::session::ProjectSession,
    index: usize,
    target: rs_cam_core::session::SelectionTarget,
) -> SelectionRead {
    use rs_cam_core::session::{Query, QueryAnswer, SelectionStatusArgs};
    match session.query(Query::SelectionStatus(SelectionStatusArgs {
        index,
        target,
    })) {
        Ok(QueryAnswer::SelectionStatus(report)) => Ok(report),
        Ok(other) => Err(format!("the selection_status read answered {other:?}")),
        Err(error) => Err(error.to_string()),
    }
}

/// H2: what the toolpath panel's dust shoe row reads. Every text comes from
/// the core shoe plan (`state::shoe_plan`), the plan `inspect_machine`
/// prints.
#[derive(Debug, Clone)]
pub(crate) struct ShoeRowInputs {
    /// The stored setting of this toolpath.
    pub setting: rs_cam_core::machine::head::ShoeSetting,
    /// The text under the Auto choice: the solver's answer for this run.
    pub auto_text: String,
    /// The solver's lowest clear gap (mm) for this toolpath's run.
    pub needed_gap_mm: Option<f64>,
    /// The shoe's normal gap (mm): a switch to Gap starts here when the
    /// solver has no answer.
    pub normal_gap_mm: f64,
    /// The `project.shoe_gap_too_low` finding of this toolpath, when the
    /// stated gap is below the solver gap. The panel footer shows it.
    pub finding: Option<rs_cam_core::diagnostics::Diagnostic>,
}

/// H2: build the shoe row inputs of toolpath `id`.
fn shoe_row_inputs(
    id: crate::state::toolpath::ToolpathId,
    session: &rs_cam_core::session::ProjectSession,
    gui: &crate::state::runtime::GuiState,
) -> Option<ShoeRowInputs> {
    let normal_gap_mm = session.machine().head.shoe.as_ref()?.normal_gap_mm;
    let (index, tc) = session.find_toolpath_config_by_id(id)?;
    let plan = gui.shoe_plan.plan(session);
    let row = plan.row(index);
    Some(ShoeRowInputs {
        setting: tc.shoe,
        auto_text: crate::state::shoe_plan::auto_text(&plan, index),
        needed_gap_mm: row.and_then(|row| row.needed_gap_mm),
        normal_gap_mm,
        finding: row
            .and_then(rs_cam_core::session::ShoePlanRow::gap_too_low_verdict)
            .map(|verdict| {
                rs_cam_core::diagnostics::adapters::from_project_diagnostics::verdict_to_diagnostic(
                    &verdict,
                )
            }),
    })
}

impl ToolpathPanelInputs {
    /// This toolpath's row of the project load report, or `None` when the
    /// report holds no row for it.
    pub fn load_verdict(&self) -> Option<&rs_cam_core::tool_load::ToolpathLoadVerdict> {
        self.load_verdict_index
            .and_then(|index| self.load_report.per_toolpath.get(index))
    }
}

/// Assemble [`ToolpathPanelInputs`] from the session, the GUI store and the
/// two values that live outside both.
///
/// `sim_cut_trace` is the accepted run's cut trace, which lives on
/// `AppState::simulation`. `tab_override` is the one-shot MCP tab, which the
/// caller CONSUMES (it clears `GuiState::pending_toolpath_tab`) before
/// calling. Both are handed in so this function needs no `AppState`, which
/// is what lets a sentry build it from a `ProjectSession` alone.
pub(crate) fn toolpath_panel_inputs(
    id: crate::state::toolpath::ToolpathId,
    session: &rs_cam_core::session::ProjectSession,
    gui: &crate::state::runtime::GuiState,
    sim_cut_trace: Option<&std::sync::Arc<rs_cam_core::stock::simulation_cut::SimulationCutTrace>>,
    tab_override: Option<ToolpathTab>,
    rest_heatmap_on: bool,
) -> ToolpathPanelInputs {
    // Snapshot tool/model lists to avoid borrow conflict with toolpaths
    let tools: Vec<_> = session
        .tools()
        .iter()
        .map(|t| (t.id, t.label(), t.diameter))
        .collect();
    // NOT filtered by the owning setup's `model_ids` (empty =
    // all). W9 / P-2 gave that field a home on `SetupData` and
    // on the wire, so the operator's choice now survives a save
    // — but this dropdown still lists every model. Stated
    // rather than silently fixed: filtering here changes which
    // models a toolpath can be reassigned to, which is a UI
    // behaviour change P-2 was not scoped to make.
    let models: Vec<_> = session
        .models()
        .iter()
        .map(|m| (m.id, m.name.clone()))
        .collect();
    // P4.3: the "Selection" boundary source needs an item to pick: a
    // drawing item or a face item (`ItemSet::has_selectable_item`, the one
    // rule that the 2D op gate also reads).
    let boundary_selection_enabled = session
        .models()
        .iter()
        .any(|m| m.items.has_selectable_item());
    let boundary_default = session.boundary_selection_default();
    // P4.3: the two selection reads of the section, through the query row.
    let (selection_report, boundary_report, rule_offers) =
        match session.find_toolpath_config_by_id(id) {
            Some((index, tc)) => {
                let op = tc.operation.selection().is_some().then(|| {
                    selection_read(session, index, rs_cam_core::session::SelectionTarget::Op)
                });
                let boundary =
                    matches!(tc.boundary.source, BoundarySource::Selection { .. }).then(|| {
                        selection_read(
                            session,
                            index,
                            rs_cam_core::session::SelectionTarget::Boundary,
                        )
                    });
                // GT-3: the offers of the open "Rule…" menu only.
                let offers = gui
                    .selection_ui
                    .offers_for
                    .as_ref()
                    .filter(|o| o.toolpath_id == id)
                    .and_then(|o| session.rule_offers(tc, o.target, &o.key).ok())
                    .unwrap_or_default();
                (op, boundary, offers)
            }
            None => (None, None, Vec::new()),
        };
    let note_items = |read: &Option<SelectionRead>| -> Vec<Vec<rs_cam_core::selection::MatchKey>> {
        let model = session
            .find_toolpath_config_by_id(id)
            .and_then(|(_, tc)| session.models().iter().find(|m| m.id == tc.model_id));
        match read {
            Some(Ok(report)) => crate::state::selection_highlight::note_item_keys(model, report),
            Some(Err(_)) | None => Vec::new(),
        }
    };
    let selection_note_items = note_items(&selection_report);
    let boundary_note_items = note_items(&boundary_report);
    let toolpath_model_kinds = session
        .find_toolpath_config_by_id(id)
        .and_then(|(_, tc)| session.models().iter().find(|m| m.id == tc.model_id))
        .map(crate::state::pick::held_kinds)
        .unwrap_or_default();
    // Snapshot tool configs for feeds calculation
    let tool_configs: Vec<_> = session.tools().iter().map(|t| (t.id, t.clone())).collect();
    // Candidate source toolpaths for a `DerivedRestRegions` boundary
    // (P2.2): every other toolpath in the session, plus whether its
    // last cached result already has non-empty rest regions ready to
    // use. Toolpaths without a ready result are still selectable —
    // generation fails hard with a clear message if the source turns
    // out to have no usable rest regions.
    let boundary_source_candidates: Vec<BoundaryRestCandidate> = session
        .toolpath_configs()
        .iter()
        .filter(|tc| tc.id != id)
        .map(|tc| {
            let cached = gui.toolpath_rt.get(&tc.id).and_then(|rt| rt.run.result());
            let cached_regions = cached.and_then(|r| r.annotated.produced.rest_regions.clone());
            // LH-2: the source's OWN rest-grid footprint travels with
            // its regions, so the pathology share has an honest
            // denominator without new session plumbing.
            let footprint_area = rest_grid_footprint_area(
                cached.and_then(|r| r.annotated.produced.rest_grid.as_deref()),
            );
            let ready = cached_regions
                .as_ref()
                .is_some_and(|regions| !regions.is_empty());
            let top_z = cached.and_then(|r| r.annotated.produced.rest_regions_top_z);
            (
                tc.id,
                tc.name.clone(),
                ready,
                cached_regions,
                footprint_area,
                top_z,
            )
        })
        .collect();

    // Names of toolpaths that consume THIS toolpath's rest analysis as
    // their machining boundary. W2: they TITLE the rest disclosure
    // ("Rest regions → Lakes, Holes") and they are one of its two
    // demands. Empty means nothing depends on this operation's rest.
    let rest_region_consumer_names: Vec<String> = session
        .rest_region_consumers(id)
        .into_iter()
        .filter_map(|consumer_id| {
            session
                .find_toolpath_config_by_id(consumer_id)
                .map(|(_, tc)| tc.name.clone())
        })
        .collect();

    let validation = ToolpathValidationContext::from_session(session);
    let (rest_containment, rest_pick) =
        rest_containment_inputs(id, session, gui, &boundary_source_candidates);
    let material = session.stock_config().material.clone();
    let machine = session.machine().clone();

    // The model of the toolpath, for the BREP warning below.
    let model_for_panel = session
        .find_toolpath_config_by_id(id)
        .and_then(|(_, tc)| session.models().iter().find(|m| m.id == tc.model_id));
    // Defensive: if a STEP model loaded without BREP (e.g. older
    // project file or future loader regression), surface a warning
    // so the face picker isn't silently absent.
    let model_is_step_missing_brep = model_for_panel
        .map(|m| {
            m.kind == Some(rs_cam_core::compute::stock_config::ModelKind::Step)
                && m.enriched_mesh.is_none()
        })
        .unwrap_or(false);

    // (Removed 2026-07-29, LH-2.) The rest-region pathology caption
    // used to divide a rest-region area by the model's mesh XY
    // BOUNDING RECTANGLE — a mask mismatch that under-reads every
    // non-rectangular part by roughly its bbox fill ratio, so the
    // "single giant region" warning fired late or never. The
    // denominator is now each toolpath's own covered rest-grid
    // footprint (`rest_grid_footprint_area`), measured on the same
    // grid the regions came from. See `MEASUREMENT_DOMAINS.md` X-4.

    // Snapshot the holes of a drill op (point / circle picking) for the
    // drill-op panels: the resolution generation reads (P2.3c).
    let holes = session
        .find_toolpath_config_by_id(id)
        .and_then(|(_, tc)| session.hole_selection(tc));
    let pin_holes = session.pin_drill_holes(id);

    // Snapshot THE heights before the mutable borrow (P3.1): the one
    // session resolver, in the setup frame, with the face top.
    let toolpath_heights = session
        .find_toolpath_config_by_id(id)
        .map(|(_, tc)| session.toolpath_heights(tc).map_err(|e| e.to_string()));
    // Pre-compute stale-default defects for this TP so the panel
    // can render the validator banner without needing a session
    // reference. Defects are recomputed each frame, so a Fix
    // click takes effect immediately on the next render.
    let stale_default_defects = session
        .find_toolpath_config_by_id(id)
        .map(|(_, tc)| {
            let tool = session.tools().iter().find(|t| Some(t.id) == tc.tool_id);
            let stock_bottom_z = session.stock_config().origin_z;
            rs_cam_core::compute::validate::validate_one_toolpath(
                tc,
                tool,
                &session.stock_config().material,
                session.machine(),
                stock_bottom_z,
                &session.setup_context_of_toolpath(tc.id),
            )
        })
        .unwrap_or_default();

    // Compute the load verdict for this TP so the params panel can
    // surface chipload / power / deflection / drill-gate
    // diagnostics in the unified ribbon rather than only in the
    // separate tool-load surface.
    let load_report = session.tool_load_report_for(sim_cut_trace);
    let load_verdict_index = load_report
        .per_toolpath
        .iter()
        .position(|v| v.toolpath_id == id);
    let flute_reach = session
        .toolpath_configs()
        .iter()
        .position(|tc| tc.id == id)
        .and_then(|index| {
            session.flute_reach_measured(index, sim_cut_trace.map(std::sync::Arc::as_ref))
        });
    let core_contact = session
        .toolpath_configs()
        .iter()
        .position(|tc| tc.id == id)
        .and_then(|index| {
            session.core_contact_measured(index, sim_cut_trace.map(std::sync::Arc::as_ref))
        });

    // P5 — the reach map for THIS toolpath, if the overlay is holding
    // one. An overlay pointed at another toolpath reads `Idle`: the
    // sweep has not caught up yet, and showing the other toolpath's
    // percentage here would be worse than showing none.
    let reach_summary = {
        let overlay = &gui.reach_overlay;
        if overlay.toolpath == Some(id) {
            match &overlay.status {
                crate::state::runtime::ReachStatus::Idle => ReachPanelSummary::Idle,
                crate::state::runtime::ReachStatus::Computing => ReachPanelSummary::Computing,
                crate::state::runtime::ReachStatus::Failed(message) => {
                    ReachPanelSummary::Failed(message.clone())
                }
                crate::state::runtime::ReachStatus::Ready(map) => {
                    if map.is_measured() {
                        ReachPanelSummary::Measured {
                            unreachable_pct: map.unreachable_pct(),
                            max_gap_mm: map.max_gap_mm,
                            grid_line: map.grid_line(),
                            area_basis_note: map.area_basis_note(),
                            over_statement_note: map.over_statement_note(),
                            tolerance_below_floor: map.tolerance_below_floor(),
                        }
                    } else {
                        ReachPanelSummary::NotMeasured
                    }
                }
            }
        } else {
            ReachPanelSummary::Idle
        }
    };
    // F2.2 — the one freshness state, derived here where the
    // session and the GUI store are both in hand. The panel takes a
    // `ToolpathEntry`, a snapshot, and cannot derive it itself.
    let freshness_for_tp = session
        .find_toolpath_config_by_id(id)
        .and_then(|(index, _)| crate::state::freshness::freshness_at(session, gui, index))
        .unwrap_or(crate::state::freshness::FreshnessState::NoResult);
    let feed_stage = session
        .find_toolpath_config_by_id(id)
        .and_then(|(index, _)| session.feed_stage(index));
    let emitted_feeds = session
        .find_toolpath_config_by_id(id)
        .and_then(|(index, _)| session.emitted_feeds(index));
    let run_modulation = session.find_toolpath_config_by_id(id).map_or(
        rs_cam_core::dressup::feed_modulation::RunModulation::Off,
        |(index, _)| session.run_modulation_of(index),
    );
    let rest_fresh = session.current_rest_fresh_comparisons().get(&id).copied();
    // R2 / 6.F4: THE acceptance door of the add, per tool, for this op.
    let (tool_refusals, no_tool_state) = match session.find_toolpath_config_by_id(id) {
        Some((index, tc)) => (
            session
                .tools()
                .iter()
                .filter_map(|t| {
                    session
                        .tool_fit(
                            tc.operation.op_type(),
                            t.id,
                            tc.model_id,
                            session.setup_of_toolpath_id(tc.id),
                        )
                        .err()
                        .map(|refusal| (t.id, refusal.to_string()))
                })
                .collect(),
            session.no_tool_state(index),
        ),
        None => (Vec::new(), None),
    };
    ToolpathPanelInputs {
        tools,
        tool_refusals,
        no_tool_state,
        models,
        boundary_selection_enabled,
        boundary_default,
        selection_report,
        boundary_report,
        selection_note_items,
        boundary_note_items,
        toolpath_model_kinds,
        rule_offers,
        tool_configs,
        boundary_source_candidates,
        rest_region_consumers: rest_region_consumer_names,
        rest_heatmap_on,
        validation,
        material,
        machine,
        spindle_strategy: session.post_config().spindle_policy(),
        spindle_rpm_ceiling: session.post_config().spindle_rpm_ceiling,
        model_is_step_missing_brep,
        toolpath_heights,
        stale_default_defects,
        load_report,
        load_verdict_index,
        flute_reach,
        core_contact,
        tab_override,
        holes,
        pin_holes,
        reach: reach_summary,
        freshness: freshness_for_tp,
        feed_stage,
        emitted_feeds,
        run_modulation,
        caps: gui
            .toolpath_rt
            .get(&id)
            .and_then(crate::state::runtime::ToolpathRuntime::caps),
        rest_boundary_refusal: session
            .find_toolpath_config_by_id(id)
            .and_then(|(index, _)| session.rest_boundary_refusal(index)),
        rest_containment,
        rest_pick,
        rest_fresh,
        shoe: shoe_row_inputs(id, session, gui),
        run_state: crate::state::freshness::run_state_of(session, gui, id),
        banner: None,
        max_depth: session
            .find_toolpath_config_by_id(id)
            .and_then(|(index, _)| session.max_depth_of_cut_state(index)),
    }
}

/// W2b: where the toolpath inspector puts each finding of toolpath `id`,
/// by the one placement rule (`placement::place`). Each list holds the
/// findings of one place, in list order. A sentry reads it beside the
/// painted text (`one_place_per_diagnostic_w2b`).
#[derive(Debug, Clone, Default)]
pub struct PlacedFindings {
    /// The header Tool row (state and hover only).
    pub tool: Vec<rs_cam_core::diagnostics::Diagnostic>,
    /// The field `PropRow`s (state and hover only).
    pub by_field: Vec<rs_cam_core::diagnostics::Diagnostic>,
    /// W3f: the tab of the row of each `by_field` finding, by finding id
    /// (`placement::field_tab` for the op of the toolpath).
    pub field_tabs: std::collections::BTreeMap<String, ToolpathTab>,
    /// The issue rows under the header.
    pub issues: Vec<rs_cam_core::diagnostics::Diagnostic>,
    /// The notes counter (popover only).
    pub notes: Vec<rs_cam_core::diagnostics::Diagnostic>,
    /// Not drawn in the toolpath inspector (project, view, not current).
    pub elsewhere: Vec<rs_cam_core::diagnostics::Diagnostic>,
}

/// W2b: [`PlacedFindings`] of toolpath `id`, from the same list and the
/// same placement the panel draws. `None` when no toolpath has the id.
pub fn placed_findings(
    id: crate::state::toolpath::ToolpathId,
    state: &crate::state::AppState,
) -> Option<PlacedFindings> {
    let snapshot = toolpath_panel_snapshot(id, state.session(), &state.gui)?;
    let inputs = toolpath_panel_inputs(
        id,
        state.session(),
        &state.gui,
        state
            .simulation
            .results
            .as_ref()
            .and_then(|r| r.cut_trace.as_ref()),
        None,
        state.viewport.show_rest_heatmap,
    );
    let list = toolpath_panel::panel_diagnostics(
        &snapshot.entry,
        &snapshot.preconditions,
        &snapshot.model_refs,
        snapshot.suggest_warnings.as_deref(),
        &inputs,
    );
    let placement = placement::place(&list, &snapshot.entry.operation, &snapshot.entry.dressups);
    let owned = |v: &[placement::Finding<'_>]| {
        v.iter()
            .map(|f| f.to_owned_diagnostic())
            .collect::<Vec<_>>()
    };
    let field_tabs = placement
        .by_field
        .values()
        .flatten()
        .filter_map(|f| {
            f.field_tab(&snapshot.entry.operation, &snapshot.entry.dressups)
                .map(|tab| (f.id().to_owned(), tab))
        })
        .collect();
    Some(PlacedFindings {
        field_tabs,
        tool: owned(&placement.tool),
        by_field: placement
            .by_field
            .values()
            .flatten()
            .map(|f| f.to_owned_diagnostic())
            .collect(),
        issues: owned(&placement.issues),
        notes: owned(&placement.notes),
        elsewhere: owned(&placement.elsewhere),
    })
}

/// S1C (F11): the verdict, the status text and the line of the toolpath
/// inspector status line for op `id`, from the one verdict door
/// (`ui::verdict::op_banner`).
/// The draw site fills `ToolpathPanelInputs::banner` from it. `None` when
/// the report has no op `id`.
#[must_use]
pub fn inspector_banner(
    id: crate::state::toolpath::ToolpathId,
    state: &crate::state::AppState,
) -> Option<crate::ui::verdict::OpBanner> {
    crate::ui::verdict::op_banner(state.session(), &state.gui, &state.simulation, id)
}

/// S1C (F11): the text and the hover that the toolpath inspector status
/// line paints for op `id` (`toolpath_panel::status_text` of
/// [`inspector_banner`]). F07 (L10): the text is the core
/// `OpReport::status_text`; the hover starts with the core line. The S1C
/// sentry reads it beside the other surfaces.
#[must_use]
pub fn inspector_status_text(
    id: crate::state::toolpath::ToolpathId,
    state: &crate::state::AppState,
) -> (String, String) {
    let banner = inspector_banner(id, state);
    let (text, _, hover) = toolpath_panel::status_text(banner.as_ref());
    (text, hover)
}

/// Test-only entry projection used by the inspector write-back sentries.
#[cfg(test)]
pub(crate) fn build_entry_from_session_and_gui(
    id: crate::state::toolpath::ToolpathId,
    session: &rs_cam_core::session::ProjectSession,
    gui: &crate::state::runtime::GuiState,
) -> Option<ToolpathEntry> {
    toolpath_panel_snapshot(id, session, gui).map(|snapshot| snapshot.entry)
}

/// The hover of the Passes tab's boundary `Source:` combo (UX-R03-009,
/// G-BOUNDARYINHERIT; a row until G-D, ruling D-1). It names the STORED
/// `boundary.source`,
/// which is the boundary generation clips to. `auto` appends "(auto)" when
/// the caller can prove the controller assigned the source on add; the
/// panel cannot today (no provenance is stored), so it passes `false`.
///
/// `models` is the project model list. A selection source that holds the
/// closed shapes of one model names that model from it, or says that the id
/// names no model.
pub fn boundary_summary_line(
    boundary: &crate::state::toolpath::BoundaryConfig,
    auto: bool,
    models: &[(crate::state::job::ModelId, String)],
) -> String {
    let source = match &boundary.source {
        BoundarySource::Stock => "stock rectangle".to_owned(),
        BoundarySource::ModelSilhouette => "model silhouette".to_owned(),
        BoundarySource::Selection { selection, holes } => {
            let what = if *holes { "outline holes" } else { "outline" };
            match selection.closed_shapes_model() {
                Some(model_id) => match models.iter().find(|(id, _)| *id == model_id) {
                    Some((_, name)) => format!("{what} of model '{name}'"),
                    None => format!(
                        "{what} of model id {} (not in this project)",
                        model_id.raw()
                    ),
                },
                None => format!(
                    "{what} of a selection ({} rules, {} picks)",
                    selection.rules().len(),
                    selection.picks().len()
                ),
            }
        }
        BoundarySource::DerivedRestRegions { source_toolpath_id } => {
            format!("rest regions of toolpath {}", source_toolpath_id.raw())
        }
        BoundarySource::PlannedTierRegions { .. } => "planned tier regions".to_owned(),
    };
    let suffix = if auto { " (auto)" } else { "" };
    format!("Boundary: {source}{suffix}")
}

/// Project the panel's owned entry onto the STORED toolpath config, and
/// report the result as the configuration the session should carry.
///
/// The projection CLONES the stored config and applies the entry's
/// fields onto the clone. It never builds a fresh literal.
/// `ToolpathConfig` carries fields that `ToolpathEntry` cannot supply:
/// `id` (the entry's own id names the row to write, not a value to
/// write), the retained boundary-inherit flag (no widget reads or writes
/// it, and the core field survives for project-file compatibility —
/// G-BOUNDARYINHERIT), `planner_origin` (the multi-tool planner owns it,
/// and a duplicate must start hand-owned) and `shoe` (the shoe row writes
/// it through its own command). A fresh literal clobbers them.
///
/// F209: the entry is destructured with no `..`. Each field is written,
/// or it is ignored with a reason. A new `ToolpathEntry` field does not
/// compile here until it states which.
///
/// The boundary-inherit flag is named in prose here, not as the
/// identifier. The G-BOUNDARYINHERIT source sentry scans every line under
/// `src/ui` for that identifier and allows only a constant struct write.
///
/// `feeds_provenance` is derived here, not in core, because both passes
/// need the entry. The order is load-bearing and is the reason this stays
/// viz-side.
pub(crate) fn project_entry_onto(
    stored: &rs_cam_core::session::ToolpathConfig,
    entry: &ToolpathEntry,
) -> Box<rs_cam_core::session::ToolpathConfig> {
    let ToolpathEntry {
        // The id names the row to write, not a value to write.
        id: _,
        name,
        enabled,
        // View state. `write_entry_runtime_to_gui` writes these to the
        // runtime row; the project file does not carry them.
        visible: _,
        locked: _,
        auto_regen: _,
        tool_id,
        model_id,
        operation,
        dressups,
        heights,
        boundary,
        rest_analysis,
        coolant,
        pre_gcode,
        post_gcode,
        stock_source,
        // Runtime state. The run, the stale stamp, the feeds memo and the
        // traces live on `ToolpathRuntime`, not in the config.
        run: _,
        stale_since: _,
        feeds_result: _,
        feeds_memo: _,
        debug_trace: _,
        semantic_trace: _,
        debug_trace_path: _,
        feeds_provenance,
        pill_stamped_fields,
        feeds_lock,
        // The multi-tool planner owns it; the clone keeps the stored copy.
        planner_origin: _,
        debug_options,
    } = entry;
    let mut config = stored.clone();
    // W2.1: stamp Manual on any feeds dimension the user hand-edited in the
    // param widgets this frame (value moved but provenance didn't). It reads
    // the STORED operation and the STORED provenance, which the clone above
    // keeps whole until the field writes below run.
    let mut new_provenance = feeds_provenance.clone();
    new_provenance.detect_manual_edits(&stored.operation, operation, &stored.feeds_provenance);
    // G-PILLCLAMP: a per-field ⚡ pill wrote these fields this frame and
    // stamped the recommendation's provenance on the entry. When that
    // stamp equals the stored one (same row, value moved) the pass above
    // cannot tell it from a hand edit and relabels it Manual — restore
    // the pill's stamp, because the funnel produced the value.
    for field in pill_stamped_fields {
        if let Some(stamp) = feeds_provenance.get(*field) {
            new_provenance.set(*field, stamp.clone());
        }
    }
    config.name = name.clone();
    config.enabled = *enabled;
    config.tool_id = *tool_id;
    config.model_id = *model_id;
    config.operation = operation.clone();
    config.dressups = dressups.clone();
    config.heights = heights.clone();
    config.boundary = boundary.clone();
    config.rest_analysis = rest_analysis.clone();
    config.coolant = *coolant;
    config.pre_gcode = if pre_gcode.is_empty() {
        None
    } else {
        Some(pre_gcode.clone())
    };
    config.post_gcode = if post_gcode.is_empty() {
        None
    } else {
        Some(post_gcode.clone())
    };
    config.stock_source = *stock_source;
    config.debug_options = *debug_options;
    config.feeds_provenance = new_provenance;
    config.feeds_lock = *feeds_lock;
    Box::new(config)
}

/// Write config changes from a `ToolpathEntry` back to the session,
/// through the one command door.
///
/// The panel holds no commit event: it rebuilds the entry, draws it, and
/// calls this on EVERY frame it is open. F217: it sends
/// `Command::ReplaceToolpathConfig` only when the projected config differs
/// from the stored one, so a frame where the operator only looks at the
/// panel applies nothing. `ToolpathConfig` has no `PartialEq`, so the
/// compare reads the derived `Debug` text of the two (the `FeedsKey`
/// idiom of `state/runtime.rs`): a derived `Debug` prints every field, so
/// the compare can only send too often, never miss an edit. The
/// generation-input signature is not enough, because the name, the
/// coolant, the pre and post G-code and the debug options are outside it.
///
/// The command always writes the configuration and drops the cached
/// result plus everything downstream of it only when
/// `ToolpathConfig::generation_inputs_signature` moved.
///
/// G-FRESHSTATE: before that gate existed the panel wrote every field
/// through `find_toolpath_config_by_id_mut` and no core setter ran, so
/// the core went on holding — and export went on emitting — geometry
/// from the previous parameter set, and the downstream
/// `FromRemainingStock` chain was never invalidated (R0.1 §2.2 item 1).
///
/// WP5 widened what the GUI stamps. It stamped the edited toolpath alone,
/// so a downstream `FromRemainingStock` row the core had dropped stayed
/// green on screen and the auto-regeneration sweep never queued it. The
/// stamp now covers every index `Effects::stale` names.
///
/// `None` says the session carries no toolpath with the entry's id, the
/// projected config equals the stored one, or the command refused. F033:
/// the order door (`height_order_door`) refuses an edit that adds a
/// refusing break of the height planes; the Heights tab gate
/// (`admit_heights_edit`) refuses the same edit before the draft changes,
/// so the panel does not send it.
pub(crate) fn write_entry_config_to_session(
    entry: &ToolpathEntry,
    state: &mut AppState,
) -> Option<rs_cam_core::session::Effects> {
    let (index, config, lock_moved) = {
        let (index, stored) = state.session().find_toolpath_config_by_id(entry.id)?;
        let config = project_entry_onto(stored, entry);
        if format!("{config:?}") == format!("{stored:?}") {
            return None;
        }
        // W3k: a padlock click moves no generation input, but it is an
        // operator choice that the project file keeps.
        let lock_moved = config.feeds_lock != stored.feeds_lock;
        (index, config, lock_moved)
    };
    let command = rs_cam_core::session::Command::ReplaceToolpathConfig(
        rs_cam_core::session::ReplaceToolpathConfigArgs { index, config },
    );
    // `AppState::apply` stamps `Effects::stale`, raises the simulation
    // flag and logs a refusal (F096, F056).
    let effects = state.apply(command).ok()?;
    // R7b: a model change (the Input combo) dropped the picks that name
    // no item on the new model; core gives the one note. The next frame
    // rebuilds the entry from the session, so the dropped picks do not
    // come back.
    if let Some(note) = effects.picks_dropped_note() {
        state.panel_side_effects.notes.push(note);
    }
    // An empty set is a write that moved no generation input (a name or a
    // coolant edit, for example). Dirtying there would mark a healthy
    // project edited for a write the signature does not see (G-HEIGHTSTAB).
    if !effects.stale.is_empty() || lock_moved {
        state.gui.mark_edited();
    }
    Some(effects)
}

/// Write runtime changes from a `ToolpathEntry` back to the GUI's `ToolpathRuntime`.
///
/// It copies `entry.stale_since`, which several widgets stamp while they
/// draw, so the panel MUST call it BEFORE `write_entry_config_to_session`.
/// The config write-back stamps the fresh value for every index the core
/// dropped; the other order would overwrite that with the value read
/// before the draw.
pub(crate) fn write_entry_runtime_to_gui(
    entry: &ToolpathEntry,
    gui: &mut crate::state::runtime::GuiState,
) {
    if let Some(rt) = gui.toolpath_rt.get_mut(&entry.id) {
        rt.visible = entry.visible;
        rt.locked = entry.locked;
        rt.auto_regen = entry.auto_regen;
        rt.stale_since = entry.stale_since;
        rt.feeds_result = entry.feeds_result.clone();
        rt.feeds_memo = entry.feeds_memo.clone();
        // run, debug_trace, semantic_trace, debug_trace_path are not
        // mutated by the panel — skip to avoid unnecessary Arc clones.
        // F031: the panel used to copy the status back, which was a copy
        // of the value it had read in the same frame.
    }
}

/// What the Reach row of the Geometry tab prints (P5, R3).
///
/// Built by the caller from `GuiState::reach_overlay`. R3: the scale note
/// and the grid floor are in the viewport legend only.
///
/// [`Self::NotMeasured`] is a separate arm from [`Self::Measured`] on
/// purpose. A reach map over a mesh with no upward-facing topmost triangle
/// reports `unreachable_fraction 0.0` — indistinguishable from a fully
/// reachable part unless the population is read first
/// (`ReachMap::is_measured`).
pub(crate) enum ReachPanelSummary {
    /// No answer is held and none is in flight.
    Idle,
    Computing,
    /// The walk found no surface to judge.
    NotMeasured,
    Measured {
        unreachable_pct: f64,
        max_gap_mm: f64,
        /// [`rs_cam_core::maps::reach_map::ReachMap::grid_line`] — the cell, the
        /// floor and the bar, plus the "the bar is UNDER the floor" marker
        /// where that applies. Printed under the percentage, because a
        /// percentage without its grid is not comparable with the next one
        /// (F1 / F5, 2026-09-08). It holds neither the area base nor the
        /// over-statement sentence: the panel prints those on their own
        /// lines (audit WRONG #2, 2026-10-02).
        grid_line: String,
        /// [`rs_cam_core::maps::reach_map::ReachMap::area_basis_note`] - the base
        /// every percentage on every surface owes beside it. Carried rather
        /// than rebuilt: this line printed "of MEASURED area" of its own
        /// while the panel legend printed the shared note, which is the
        /// fourth-surface drift the shared notes exist to stop.
        area_basis_note: String,
        /// [`rs_cam_core::maps::reach_map::ReachMap::over_statement_note`], shown
        /// when the bar is under the floor.
        over_statement_note: String,
        /// True when the tolerance is under
        /// [`rs_cam_core::maps::reach_map::ReachMap::discretisation_floor_mm`]. The
        /// grid's gap bias is NON-NEGATIVE (a minimum over a sampled set sits
        /// at or above the continuum minimum), so the percentage OVER-states
        /// and the truth is at or below it — see
        /// [`rs_cam_core::maps::reach_map::ReachMap::tolerance_below_floor`].
        tolerance_below_floor: bool,
    },
    Failed(String),
}

#[cfg(test)]
mod tests;

/// The `None` arm of [`draw`]'s selection dispatch.
///
/// W5 (P13): while a step before the export is not done, the live
/// Getting started list shows (`getting_started`); then the hint.
fn draw_nothing_selected(ui: &mut egui::Ui, state: &mut AppState, events: &mut Vec<AppEvent>) {
    let progress = getting_started::Progress::of(state);
    if progress.shows_list() {
        getting_started::draw(ui, state, progress, events);
    } else {
        ui.label(
            // Not "the project tree": no panel of that name exists
            // (IA/CURRENT_MAP.md §1). Name the four things that can
            // actually be selected (G-WSMENU, 2026-09-10).
            egui::RichText::new("Select an operation, tool, setup or model")
                .italics()
                .color(crate::ui::tokens::TEXT_FAINT),
        );
    }
}

/// The `Stock` arm of [`draw`]'s selection dispatch.
fn draw_stock_selection(ui: &mut egui::Ui, state: &mut AppState, events: &mut Vec<AppEvent>) {
    // Capture snapshot for undo before editing
    if state.history.stock_snapshot.is_none() {
        state.history.stock_snapshot = Some(state.session().stock_config().clone());
    }
    // WP6: the widgets write a DRAFT, not the session. The draft
    // is re-read from the session on any frame no widget of this
    // panel is dragged or focused, so an edit made on another
    // surface reaches the panel instead of being overwritten.
    let mut draft = match state.history.stock_draft.take() {
        Some(draft) => draft,
        None => state.session().stock_config().clone(),
    };
    // R12: the caption under the checkbox offers a refit only when a
    // model with geometry exists. It reads the two sources
    // `auto_stock_bbox` reads; an empty polygon set counts here and
    // yields no bbox there.
    let has_model = state
        .session()
        .models()
        .iter()
        .any(|model| model.mesh.is_some() || model.items.has_drawing());
    // Round 2: the pin block is one status line, at most one warning and
    // the button that opens the pin wizard. It reads the one core report.
    let pin_report = state.session().pin_set_report_for(&draft.alignment_pins);
    let pin_drill = pins::PinDrillState::of(state.session(), &draft.alignment_pins);
    let pin_summary = pins::summary(&pin_report, &pin_drill, draft.alignment_pins.len());
    if state
        .panels
        .selected_pin
        .is_some_and(|i| i >= draft.alignment_pins.len())
    {
        state.panels.selected_pin = None;
    }
    // Stage 6 P3: the header eye reads the `alignment_pins` row; the ghost
    // map row shows when a pin pair exists.
    let pins_row = crate::ui::overlays::registry::row("alignment_pins");
    let mut pin_view = pins::PinView {
        shown: pins_row.is_some_and(|row| (row.get)(state)),
        drawn: pins_row.is_some_and(|row| row.precondition(state).is_ready()),
        eye_clicked: false,
        ghost: (draft.alignment_pins.len() >= 2)
            .then(|| map_row::MapView::of(state, "pin_ghost"))
            .flatten(),
    };
    let out = stock::draw(ui, &mut draft, has_model, &pin_summary, &mut pin_view);
    if pin_view.eye_clicked {
        events.push(AppEvent::View(
            crate::ui::actions::ViewAction::ToggleOverlay("alignment_pins"),
        ));
    }
    if let Some(ghost) = &pin_view.ghost {
        ghost.apply(state, events);
    }
    if out.open_pin_wizard {
        state.panels.pin_wizard =
            Some(crate::ui::pin_wizard::PinWizardState::open(state.session()));
    }
    let edit = out.edit;
    if edit.committed {
        apply_stock_draft(state, draft.clone());
        // The undo compare runs AFTER the command, so the
        // session already holds the new value and the comparison
        // is true exactly once. It used to compare a session the
        // panel had already written in place.
        if let Some(old) = state.history.stock_snapshot.take()
            && old != *state.session().stock_config()
        {
            state
                .history
                .push(crate::state::history::UndoAction::StockChange {
                    old,
                    new: state.session().stock_config().clone(),
                });
        }
    }
    if edit.in_flight {
        state.history.stock_draft = Some(draft);
    }
}

/// The diameters of the drills of the project, in ascending order and
/// without repeats: the tools that the drilling operations name, and every
/// `VBit` (the project's model of a twist drill). The mixed pin preset
/// and the pin wizard offer them as dowel sizes.
pub(crate) fn drill_tool_diameters(session: &rs_cam_core::session::ProjectSession) -> Vec<f64> {
    let mut out: Vec<f64> = session
        .toolpath_configs()
        .iter()
        // F095: the core drill-family predicate names the drilling operations.
        .filter(|tc| tc.operation.op_type().is_drill_kinematics())
        .filter_map(|tc| session.tools().iter().find(|t| Some(t.id) == tc.tool_id))
        .chain(
            session
                .tools()
                .iter()
                .filter(|t| t.tool_type == rs_cam_core::compute::tool_config::ToolType::VBit),
        )
        .map(|t| t.diameter)
        .filter(|d| *d > 0.0)
        .collect();
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// The `PostProcessor` arm of [`draw`]'s selection dispatch.
///
/// F072: the panel edits a one-frame copy of the session post config. The
/// session holds the only stored copy; [`commit_post_edit`] writes a
/// changed copy back in the same frame.
fn draw_post_selection(ui: &mut egui::Ui, state: &mut AppState) {
    // Capture snapshot for undo before editing
    if state.history.post_snapshot.is_none() {
        state.history.post_snapshot = Some(state.session().post_config().clone());
    }
    let stock_top = state.session().stock_config().top_z();
    let mut edited = state.session().post_config().clone();
    post::draw(ui, &mut edited, stock_top);
    let _ = commit_post_edit(state, edited);
}

/// Write an edited post config through `Command::SetPostConfig` and mark
/// the project edited. The Post panel calls it on every frame.
///
/// The compare guards the write: an idle frame writes nothing, and it does
/// not mark the project edited. WP17: `set_post_config` clears the
/// simulation only for a field that reaches emitted motion.
///
/// UI-08: the Post tab is a panel door, so it marks the project edited as
/// the other seven doors do. Without this the operator changes Safe Z,
/// closes the window, and the `app.rs` close guard reads a clean project.
///
/// Returns `true` when the session took the edit.
pub fn commit_post_edit(state: &mut AppState, edited: rs_cam_core::gcode::PostConfig) -> bool {
    if *state.session().post_config() == edited {
        return false;
    }
    let command =
        rs_cam_core::session::Command::SetPostConfig(rs_cam_core::session::SetPostConfigArgs {
            post: Box::new(edited),
        });
    let applied = apply_panel_command(state, command);
    if applied {
        state.gui.mark_edited();
    }
    applied
}

/// The `Machine` arm of [`draw`]'s selection dispatch.
fn draw_machine_selection(ui: &mut egui::Ui, state: &mut AppState, events: &mut Vec<AppEvent>) {
    // Capture snapshot for undo before editing
    if state.history.machine_snapshot.is_none() {
        state.history.machine_snapshot = Some(state.session().machine().clone());
    }
    draw_machine_panel(ui, state, events);
}

/// The `Model` arm of [`draw`]'s selection dispatch.
fn draw_model_selection(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    id: ModelId,
) {
    draw_model_properties(ui, id, state, events);
}

/// The `Tool` arm of [`draw`]'s selection dispatch.
fn draw_tool_selection(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    id: ToolId,
) {
    // TOO-003 — draft-commit: edit a clone, commit on Apply (or on
    // navigate-away via flush_tool_draft), discard on Revert.
    if let Some(committed) = state.session().tools().iter().find(|t| t.id == id).cloned() {
        // (Re)initialise the draft when entering a different tool.
        if state.history.tool_draft.as_ref().map(|(d, _)| *d) != Some(id) {
            state.history.tool_draft = Some((id, committed.clone()));
        }
        let modified = state
            .history
            .tool_draft
            .as_ref()
            .is_some_and(|(_, draft)| *draft != committed);
        let mut action = tool::ToolEditAction::None;
        // UI-09: the draft and the panel's own typed state are
        // disjoint fields of `AppState`, so both borrow at once.
        let parts = state.split_mut();
        let panels = parts.panels;
        let head = &parts.session.machine().head;
        if let Some((_, draft)) = parts.history.tool_draft.as_mut() {
            action = tool::draw(ui, draft, modified, panels, head, events);
        }
        match action {
            tool::ToolEditAction::Apply => {
                if let Some((_, draft)) = state.history.tool_draft.clone() {
                    commit_tool_draft(state, id, draft);
                }
            }
            tool::ToolEditAction::Revert => {
                state.history.tool_draft = Some((id, committed));
            }
            tool::ToolEditAction::None => {}
        }
    } else {
        // Tool vanished (e.g. deleted while selected).
        state.history.tool_draft = None;
    }
}

/// The `Setup` arm of [`draw`]'s selection dispatch.
fn draw_setup_selection(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    setup_id: SetupId,
) {
    let pin_count = state.session().stock_config().alignment_pins.len();
    let all_models: Vec<_> = state
        .session()
        .models()
        .iter()
        .map(|m| (m.id, m.name.clone()))
        .collect();
    // WP6: the panel writes a DRAFT. The caller compares the
    // draft against the stored setup and applies one command per
    // field group that moved.
    //
    // G-FRESHSTATE: the panel used to write `face_up` /
    // `z_rotation` straight into `SetupData`, so no core setter
    // ran and every toolpath in the setup kept a result
    // generated in the OLD frame. The datum and the model scope
    // had no core door at all.
    let stored = state
        .session()
        .find_setup_by_id(setup_id)
        .map(|(index, setup)| (index, setup.clone()));
    if let Some((setup_index, stored)) = stored {
        let mut draft = match state.history.setup_draft.take() {
            Some((id, data)) if id == setup_id => data,
            _ => stored.clone(),
        };
        let edit = setup::draw(
            ui,
            setup_id,
            &mut draft,
            pin_count,
            &all_models,
            &mut state.panels.focus_name,
            events,
        );
        if edit.committed {
            apply_setup_draft(state, setup_index, &stored, &draft);
        }
        if edit.in_flight {
            state.history.setup_draft = Some((setup_id, draft));
        }
        draw_obstacle_list(ui, state, events, setup_id, &stored);
        draw_stock_changes_section(ui, state, events, setup_id, &stored);
    }
}

/// Every project model, with the facts an editor filters on: the
/// stock-change editor (S4) and the obstacle editor (K2) read one list.
fn model_choices(
    session: &rs_cam_core::session::ProjectSession,
) -> Vec<stock_changes::ModelChoice> {
    session
        .models()
        .iter()
        .map(|m| {
            let id = m.id;
            let facts = session.stock_change_model_facts(id);
            stock_changes::ModelChoice {
                id,
                name: m.name.clone(),
                has_mesh: facts.is_some_and(|f| f.has_mesh),
                has_closed_outline: facts.is_some_and(|f| f.has_closed_outline),
            }
        })
        .collect()
}

/// K2: the setup page's obstacle list. A row whose enabled obstacle does
/// not pass the core validation shows the core text under it (D10).
///
/// M10: "+ Add Obstacle" writes nothing to the session. It opens the
/// editor on a new default box with the next free id and selects that id;
/// [`draw_obstacle_selection`] then draws the form for the new draft.
fn draw_obstacle_list(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    setup_id: SetupId,
    setup: &rs_cam_core::session::SetupData,
) {
    use rs_cam_core::compute::obstacle::{
        ObstacleResolveError, model_geometry_facts, validate_obstacle,
    };
    let models = model_choices(state.session());
    // The validation is the cheap half of the resolve: it reads the model
    // facts only, so the list can ask it each frame.
    let errors: Vec<_> = setup
        .obstacles
        .iter()
        .filter(|o| o.enabled)
        .filter_map(|o| {
            validate_obstacle(o, |id| model_geometry_facts(state.session().models(), id))
                .err()
                .map(|refusal| {
                    let text = ObstacleResolveError {
                        name: o.name.clone(),
                        reason: refusal.to_string(),
                    }
                    .to_string();
                    (o.id, text)
                })
        })
        .collect();
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this"
    )]
    let selected = match *state.focus() {
        Selection::Obstacle(sid, oid) if sid == setup_id => Some(oid),
        _ => None,
    };
    let obstacle_row = crate::ui::overlays::registry::row("obstacles");
    let inputs = obstacles::ObstacleListInputs {
        setup_id,
        obstacles: &setup.obstacles,
        models: &models,
        errors: &errors,
        selected,
        shown: obstacle_row.is_some_and(|row| (row.get)(state)),
        drawn: obstacle_row.is_some_and(|row| row.precondition(state).is_ready()),
    };
    if obstacles::draw_list(ui, &inputs, events) {
        use rs_cam_core::compute::obstacle::{Obstacle, next_obstacle_id};
        let obstacle_id = next_obstacle_id(&setup.obstacles);
        state.panels.obstacle_editor = Some(crate::state::panels::ObstacleEditor {
            setup_id,
            obstacle_id,
            draft: Obstacle::new_default_box(obstacle_id),
            refusal: None,
        });
        events.push(AppEvent::Ui(crate::ui_command::UiCommand::Select(
            Selection::Obstacle(setup_id, obstacle_id),
        )));
    }
}

/// S4: the setup panel's "Stock changes" section, after the obstacle
/// list. The rows come from `ProjectSession::stock_change_rows`,
/// the read every surface prints.
fn draw_stock_changes_section(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    setup_id: SetupId,
    setup: &rs_cam_core::session::SetupData,
) {
    let rows: Vec<_> = state
        .session()
        .stock_change_rows()
        .into_iter()
        .filter(|row| row.setup_id == setup_id)
        .collect();
    let models = model_choices(state.session());
    let frame =
        rs_cam_core::session::SetupEvalContext::build_for_setup(state.session(), Some(setup))
            .heights_stock_bbox;
    let stock_material = state.session().stock_config().material.clone();
    let inputs = stock_changes::StockChangesInputs {
        setup_id,
        rows: &rows,
        models: &models,
        stock_z: (frame.min.z, frame.max.z),
        stock_material: &stock_material,
    };
    stock_changes::draw(ui, &inputs, &mut state.panels.stock_change_editor, events);
}

/// The `Obstacle` arm of [`draw`]'s selection dispatch (K1, K2).
///
/// The page hosts the ONE obstacle editor. It opens the editor on the
/// selected obstacle, seeded from the stored record, and keeps the draft
/// and a refusal across frames in `state.panels.obstacle_editor`.
///
/// M10: when the setup holds no record with this id but the editor is open
/// on it, the draft is NEW ("+ Add Obstacle"). Apply adds it; Cancel closes
/// the form, selects the setup and adds nothing. "New" is derived from the
/// session each frame, not stored.
fn draw_obstacle_selection(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    setup_id: SetupId,
    obstacle_id: ObstacleId,
) {
    let Some((setup_index, setup)) = state
        .session()
        .find_setup_by_id(setup_id)
        .map(|(index, setup_data)| (index, setup_data.clone()))
    else {
        state.panels.obstacle_editor = None;
        return;
    };
    let stored = setup
        .obstacles
        .iter()
        .find(|obstacle| obstacle.id == obstacle_id)
        .cloned();
    let open_here = state
        .panels
        .obstacle_editor
        .as_ref()
        .is_some_and(|e| e.setup_id == setup_id && e.obstacle_id == obstacle_id);
    match (&stored, open_here) {
        (Some(_), true) | (None, true) => {}
        (Some(record), false) => {
            state.panels.obstacle_editor = Some(crate::state::panels::ObstacleEditor {
                setup_id,
                obstacle_id,
                draft: record.clone(),
                refusal: None,
            });
        }
        // No record and no draft: nothing to edit.
        (None, false) => {
            state.panels.obstacle_editor = None;
            return;
        }
    }
    let models = model_choices(state.session());
    let frame =
        rs_cam_core::session::SetupEvalContext::build_for_setup(state.session(), Some(&setup))
            .heights_stock_bbox;
    let inputs = obstacles::ObstacleEditorInputs {
        models: &models,
        stock_z: (frame.min.z, frame.max.z),
        is_new: stored.is_none(),
    };
    let Some(mut editor) = state.panels.obstacle_editor.take() else {
        return;
    };
    match obstacles::draw_editor(ui, &inputs, &mut editor) {
        obstacles::EditorAction::None => {}
        obstacles::EditorAction::Apply => {
            match apply_obstacle_draft(state, setup_index, stored.as_ref(), editor.draft.clone()) {
                // The next frame re-seeds the draft from the new record.
                Ok(applied_id) => {
                    if applied_id != obstacle_id {
                        events.push(AppEvent::Ui(crate::ui_command::UiCommand::Select(
                            Selection::Obstacle(setup_id, applied_id),
                        )));
                    }
                    return;
                }
                Err(text) => editor.refusal = Some(text),
            }
        }
        obstacles::EditorAction::Cancel => match stored {
            Some(record) => {
                editor.draft = record;
                editor.refusal = None;
            }
            None => {
                events.push(AppEvent::Ui(crate::ui_command::UiCommand::Select(
                    Selection::Setup(setup_id),
                )));
                return;
            }
        },
        obstacles::EditorAction::Delete => {
            events.push(AppEvent::RemoveObstacle(setup_id, obstacle_id));
        }
    }
    state.panels.obstacle_editor = Some(editor);
}

/// The `Toolpath` arm of [`draw`]'s selection dispatch.
fn draw_toolpath_selection(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    id: ToolpathId,
) {
    // Capture snapshot for undo before editing
    if state.history.toolpath_snapshot.is_none()
        && let Some((_, tc)) = state.session().find_toolpath_config_by_id(id)
    {
        state.history.toolpath_snapshot = Some((
            id,
            tc.operation.clone(),
            tc.dressups.clone(),
            tc.boundary.clone(),
            tc.feeds_provenance.clone(),
        ));
    }

    // Snapshot heights and boundary for the two side effects
    // below. WP5 deleted the operation snapshot beside them: the
    // operation is inside the generation-inputs signature, so the
    // command door reports it stale, and no side effect here
    // needs to know that it was the operation that moved.
    let heights_before = state
        .session()
        .find_toolpath_config_by_id(id)
        .map(|(_, tc)| format!("{:?}", tc.heights));
    // P2.2: boundary source/containment/offset changes (including
    // picking a `DerivedRestRegions` source toolpath) also affect
    // the generated toolpath. The command door stamps them stale;
    // this snapshot drives the rest-analysis hook below.
    let boundary_before = state
        .session()
        .find_toolpath_config_by_id(id)
        .map(|(_, tc)| format!("{:?}", tc.boundary));

    // One-shot tab override from the MCP set_ui_view tool. Consumed
    // only when the panel renders the override's TARGET toolpath —
    // a blind take() here used to fire on whatever toolpath rendered
    // first (workspace/selection changes from the same set_ui_view
    // call land on different frames), persisting the tab onto the
    // wrong toolpath. The tab bar persists the applied value via
    // the regular temp-memory path.
    // UI-06: the pending tab is already a `ToolpathTab`. The MCP
    // boundary parses the agent's key once, so no string reaches
    // here and no second key table can drift from the parser.
    let tab_override = match state.gui.pending_toolpath_tab {
        Some((target, tab)) if target == id => {
            state.gui.pending_toolpath_tab = None;
            Some(tab)
        }
        _ => None,
    };

    // Stage 6 P3 (R3 before it): the map rows read the overlay registry
    // rows and record a click; `ToolpathMaps::apply` below switches through
    // `registry::set_overlay` (so the per-surface exclusivity holds, F5) or
    // runs the compute action. The panel never writes a map flag.
    let mut maps = map_row::ToolpathMaps::of(state);
    // P4.3: the pick mode and the `+ Rule` draft belong to the toolpath
    // on screen. A change of the selected toolpath ends both.
    state.gui.selection_ui.keep_only(Some(id));

    // UI-01: the panel's whole read side, assembled by one
    // function. The 21 arguments it replaces were built here by
    // hand, so a caller could substitute a default for one and
    // still get a panel that rendered.
    let mut inputs = toolpath_panel_inputs(
        id,
        state.session(),
        &state.gui,
        state
            .simulation
            .results
            .as_ref()
            .and_then(|r| r.cut_trace.as_ref()),
        tab_override,
        state.viewport.show_rest_heatmap,
    );
    // S1C (F11): the status line prints the verdict of the one door.
    inputs.banner = inspector_banner(id, state);

    // Build the temporary entry and its canonical session diagnostic
    // contexts together. Keeping them in one snapshot makes it
    // impossible for this production call chain to draw an entry while
    // silently omitting either static context.
    if let Some(mut snapshot) = toolpath_panel_snapshot(id, state.session(), &state.gui) {
        // The panel takes the whole snapshot. The entry, both
        // static diagnostic contexts and the model bbox travel as
        // one value, so no caller can draw the entry while
        // silently substituting a default for one of the others.
        // Taken out and put back: the section edits
        // the view state while `inputs` holds its read of the session.
        let mut selection_ui = std::mem::take(&mut state.gui.selection_ui);
        let mut heights_refusal = std::mem::take(&mut state.panels.heights_refusal);
        let mut containment_autocorrect = std::mem::take(&mut state.panels.containment_autocorrect);
        let mut envelope_candidates = std::mem::take(&mut state.panels.envelope_candidates);
        let mut card_limits_open = state.panels.card_limits_open;
        let mut passes_charts_open = state.panels.passes_charts_open;
        let mut focus_name = state.panels.focus_name;
        let active_tab = draw_toolpath_panel(
            ui,
            &mut snapshot,
            &inputs,
            &mut maps,
            &mut selection_ui,
            &mut heights_refusal,
            &mut containment_autocorrect,
            &mut envelope_candidates,
            &mut card_limits_open,
            &mut passes_charts_open,
            &mut focus_name,
            events,
        );

        maps.apply(state, events);
        state.gui.active_toolpath_tab = Some((id, active_tab));
        state.gui.selection_ui = selection_ui;
        state.panels.heights_refusal = heights_refusal;
        state.panels.containment_autocorrect = containment_autocorrect;
        state.panels.envelope_candidates = envelope_candidates;
        state.panels.card_limits_open = card_limits_open;
        state.panels.passes_charts_open = passes_charts_open;
        state.panels.focus_name = focus_name;

        // ORDER IS LOAD-BEARING. The runtime write-back runs
        // FIRST, because it copies `entry.stale_since` — the
        // value read before the draw — back onto the runtime row.
        // The config write-back stamps the fresh value, so the
        // other order would erase the stamp on every edited
        // frame and leave the card green over dropped geometry.
        write_entry_runtime_to_gui(&snapshot.entry, &mut state.gui);
        // Write config changes back to the session, through the
        // one command door. The call stamps `stale_since` on
        // every index the core dropped, and dirties the project,
        // so no caller keeps a staleness model of its own.
        let _ = write_entry_config_to_session(&snapshot.entry, state);
    }

    // Two side effects need to know WHICH field moved, and
    // `Effects::stale` cannot say. Both fields are inside the
    // generation-inputs signature, so the command reports the
    // toolpath stale either way; these comparisons say which of
    // the two caused it (plan §17 ruling 4).
    //
    // Demand-driven rest-analysis producer hook (P2 pencil-panel
    // consolidation): captured here (while `tc` is borrowed) and
    // applied below, once the session borrow above is released —
    // see the comment on the follow-up block.
    let mut auto_enable_rest_source: Option<ToolpathId> = None;
    let mut heights_moved = false;
    if let Some((_, tc)) = state.session().find_toolpath_config_by_id(id) {
        let heights_changed = heights_before
            .as_ref()
            .is_some_and(|b| *b != format!("{:?}", tc.heights));
        let boundary_changed = boundary_before
            .as_ref()
            .is_some_and(|b| *b != format!("{:?}", tc.boundary));
        if heights_changed {
            // Re-upload only. The heights edit itself already
            // dirtied the project and dropped that toolpath's
            // result. WP6 replaced the `HeightPlanesChanged`
            // event with the flag the frame loop reads.
            heights_moved = true;
        }
        if boundary_changed
            && tc.boundary.enabled
            && let BoundarySource::DerivedRestRegions { source_toolpath_id } = &tc.boundary.source
        {
            auto_enable_rest_source = Some(*source_toolpath_id);
        }
    }
    if heights_moved {
        state.panel_side_effects.upload = true;
    }
    // The GUI's boundary picker (Machining Boundary section, above)
    // writes `tc.boundary` through `write_entry_config_to_session`
    // rather than going through `session::set_boundary_config` — the
    // MCP entry point (`app/mcp/commands.rs`, the `SetBoundaryConfig`
    // arm of the describe step) is the
    // one caller of that setter. Run the same demand-driven producer
    // hook here so picking "Rest Regions" in the GUI has the same
    // effect: the source toolpath's rest analysis turns on and its
    // cached result invalidates, so it actually produces regions on
    // next generation.
    // WP3: the setter reports `Option<Effects>`. `None` says the
    // call changed nothing, which is the old `false`.
    //
    // WP15a: the row FOLDS that `None` into an empty `Effects`,
    // so the answer is `Ok` either way. `Effects::revision` is
    // the discriminator — the setter names the source index on
    // the arm that changed something, and the fold names none.
    if let Some(source_id) = auto_enable_rest_source {
        apply_auto_enable(state, source_id);
    }
}

/// Switch `source_id`'s rest analysis on, through the one core command.
///
/// W2 (G-STARTFROM). Two GUI doors demand a rest grid: this panel's
/// boundary picker, and the Overlays panel's "Compute rest" action beside
/// the disabled rest-heatmap row. Both end here, so the stamp, the edited
/// mark and the simulation invalidation keep ONE home. A draw pass never
/// writes the flag itself; that was D5.
///
/// WP3: the setter reports `Option<Effects>`, and WP15a folds a `None`
/// into an empty `Effects`, so the answer is `Ok` either way.
/// `Effects::revision` is the discriminator — a fold that changed nothing
/// reports no revision and clears nothing.
pub(crate) fn apply_auto_enable(
    state: &mut AppState,
    source_id: crate::state::toolpath::ToolpathId,
) {
    let command = rs_cam_core::session::Command::AutoEnableRestAnalysis(
        rs_cam_core::session::AutoEnableRestAnalysisArgs { source_id },
    );
    // `AppState::apply` stamps and raises the simulation flag (WP19,
    // F096). The edited mark stays on `revision`.
    if let Ok(effects) = state.apply(command)
        && effects.revision.is_some()
    {
        state.gui.mark_edited();
    }
}
