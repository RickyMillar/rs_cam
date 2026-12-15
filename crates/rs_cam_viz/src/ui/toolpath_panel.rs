use std::collections::HashMap;
use std::sync::Arc;

use rs_cam_core::compute::catalog::{OpCategory, OpGroup};
use rs_cam_core::session::dependencies::{self, EdgeKind, EdgeState};

use super::AppEvent;
use crate::render::toolpath_render::palette_color;
use crate::state::AppState;
use crate::state::freshness::{FreshnessState, freshness};
use crate::state::job::SetupId;
use crate::state::selection::Selection;
use crate::state::toolpath::{OperationType, ToolpathId};
use crate::state::viewport::{ToolpathDrawFilter, ViewportState, toolpaths_to_draw};
use crate::ui::actions;
use crate::ui::automation::{self, Recorded, WidgetKind};
use crate::ui::components::{Role, RowMenu, RowMenuItem, eye, eye_dim, row_menu};
use crate::ui::overlays::registry;
use crate::ui::theme;
use crate::ui::tokens;
use crate::ui_command::UiCommand;

/// How heavy a connector draws.
///
/// Two points, never a hairline. The first drawing used a 1 point line in
/// `HAIRLINE` grey for a ready edge, and the operator's verdict on screen
/// was "once it's done, you can see nothing" (2026-09-18).
const CONNECTOR_WIDTH: f32 = 2.0;

/// How heavy a BROKEN connector draws.
///
/// Stroke width is the THIRD channel of section 2.6 rule 3, after colour and
/// the dash pattern. The gutter cannot hold a glyph, so a broken edge says
/// "fault" by being heavier as well as red and dashed.
const CONNECTOR_BROKEN_WIDTH: f32 = 2.5;

/// How long one dash and one gap of an unready connector are.
const CONNECTOR_DASH: f32 = tokens::SPACE_1;

/// The size of the arrowhead that lands in the dependent row.
const CONNECTOR_ARROW: f32 = tokens::SPACE_2;

/// How far above the dependent row's swatch the arrowhead stops.
const CONNECTOR_TIP_GAP: f32 = tokens::SPACE_1 / 2.0;

/// How long the stub is when the source is not drawn.
///
/// Long enough to hold the arrowhead, a dash or two and the up glyph above
/// them, and short enough that it cannot be read as reaching a row.
const CONNECTOR_STUB: f32 = tokens::SPACE_5;

/// How heavy the simulating ring draws.
const RING_WIDTH: f32 = 1.5;

/// Minimal snapshot of a `ToolpathConfig` with just the fields the card reads.
/// Cloning this releases the `state.session()` borrow so `state.viewport` can be
/// borrowed mutably inside the card body.
struct CardInfo {
    id: rs_cam_core::ToolpathId,
    name: String,
    /// THE label of the row (core `ProjectSession::op_label`): "#N name".
    label: String,
    enabled: bool,
    tool_id: Option<rs_cam_core::ids::ToolId>,
}

/// Minimal snapshot of `ToolpathRuntime` fields the card needs.
///
/// Built for EVERY row, including a row with no runtime entry at all. A
/// never-generated operation that machines the remaining stock is exactly
/// the pending connector the gutter exists to draw, and an `Option` here
/// dropped it.
struct RuntimeSnapshot {
    visible: bool,
    has_result: bool,
    /// The one state every surface should read (R0.1 §4.4). Derived
    /// here, beside the core result cache the derivation needs, because the
    /// card body no longer holds the session borrow.
    freshness: FreshnessState,
    /// Every dependency this row declares, read forward from the core's
    /// [`dependencies::primary_edges`]. Never stored; re-read each frame
    /// beside `freshness`. The MCP `depends_on` row reads the same door
    /// (W5), so the card and the wire cannot disagree.
    edges_in: Vec<EdgeRow>,
    /// What a worker is doing to this row now. A SEPARATE read from
    /// `freshness`, which keeps its seven arms.
    in_flight: Option<InFlight>,
    /// F20 (SAFETY visibility), K6: the message and the danger of the first
    /// warning finding of the stored result ([`warning_finding`]), or `None`.
    warning: Option<(String, rs_cam_core::diagnostics::Danger)>,
}

/// One dependency, as the connector draws it.
///
/// The connector draws one row per declared edge. Its state is
/// [`EdgeState`]: `Ready`, `Pending` or `Broken`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeRow {
    /// The source row, or `None` when the declaration resolves to no
    /// toolpath. A `None` source is always [`EdgeState::Broken`].
    pub source: Option<ToolpathId>,
    pub kind: EdgeKind,
    pub state: EdgeState,
}

/// What a worker is doing to one row right now.
///
/// **Not a [`FreshnessState`] arm.** Freshness is derived from the core
/// result cache, and "a worker is chewing on this" is a lane fact the cache
/// cannot express. The seven state function keeps its seven arms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InFlight {
    /// The toolpath lane owns this row.
    Generating,
    /// The analysis lane is simulating a run that covers this row.
    Simulating,
}

/// What the generation plan is doing, reduced to the two facts a row needs.
///
/// `simulating_upto` is a setup POSITION, not a setup id: a prefix
/// simulation covers every enabled operation in setups `0..=position`, so
/// the row question is a comparison of positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlanFocus {
    /// The operation the plan generates now.
    pub generating: Option<ToolpathId>,
    /// The last setup position the plan's simulation step covers.
    pub simulating_upto: Option<usize>,
}

/// The facts about one row that the in-flight question reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowFacts {
    pub id: ToolpathId,
    /// Position of this row's setup in the project's setup order.
    pub setup_position: usize,
    pub enabled: bool,
    /// The GUI holds geometry for this row, so a simulation carves it.
    pub has_result: bool,
}

/// Is a worker chewing on this row? Pure, so the sentry drives it.
///
/// **Precedence, one line:** `Generating` beats `Simulating` beats the dot.
///
/// The generating arm comes from the freshness state, which already folds
/// the toolpath lane, or from the plan naming this row as its Generate step.
/// The simulating arm cannot come from freshness: the analysis lane is
/// project wide and the result cache says nothing about it. It reads the
/// plan's own simulation step first, and otherwise a running lane plus the
/// rows that run carves.
///
/// The lane guard is deliberate. A claim that outlives its run still draws
/// no ring, because the lane is quiet. The residual failure is a MISSING
/// ring, never a stuck one.
#[must_use]
pub fn in_flight(
    freshness: &FreshnessState,
    plan: PlanFocus,
    analysis_simulating: bool,
    row: RowFacts,
) -> Option<InFlight> {
    if matches!(freshness, FreshnessState::Regenerating) || plan.generating == Some(row.id) {
        return Some(InFlight::Generating);
    }
    if !row.enabled {
        return None;
    }
    // The plan's own prefix simulation covers setups `0..=position`.
    if plan
        .simulating_upto
        .is_some_and(|upto| row.setup_position <= upto)
    {
        return Some(InFlight::Simulating);
    }
    // A simulation started outside a plan carves what the project holds.
    if analysis_simulating && row.has_result {
        return Some(InFlight::Simulating);
    }
    None
}

/// What the operation panel needs that `AppState` does not hold.
///
/// One context struct, so the signature grows once and not per feature.
/// Neither the compute lanes nor the generation plan is mirrored onto
/// `AppState`: a mirrored copy is a second store, which is the defect class
/// this sweep closes.
pub struct PanelContext {
    /// The analysis lane is running a SIMULATION, not a collision check.
    pub analysis_simulating: bool,
    /// Where the plan in flight has got to, or `None` when none runs.
    pub plan: Option<crate::controller::generate_all::GenerationPlanProgress>,
    /// The question a plan waits on. The button is disabled while it
    /// stands, and this is the hover that says why.
    pub pending_confirm: Option<String>,
}

/// The plan's position, resolved against this project's setup order.
fn plan_focus(
    plan: Option<&crate::controller::generate_all::GenerationPlanProgress>,
    session: &rs_cam_core::session::ProjectSession,
) -> PlanFocus {
    use crate::controller::generate_all::Activity;

    let Some(plan) = plan else {
        return PlanFocus::default();
    };
    match &plan.activity {
        Activity::Generating(id, _) => PlanFocus {
            generating: Some(*id),
            simulating_upto: None,
        },
        Activity::Simulating(setup, _) => PlanFocus {
            generating: None,
            simulating_upto: session.find_setup_by_id(*setup).map(|(at, _)| at),
        },
    }
}

/// Where one drawn row landed this frame.
///
/// The connector needs BOTH rects. It leaves the source row's swatch and it
/// lands beside the dependent row's swatch, so a card rect alone cannot
/// place either end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowGeometry {
    /// The card's own frame.
    pub card: egui::Rect,
    /// The colour swatch inside it, which is also the drag grip.
    pub swatch: egui::Rect,
    /// That swatch's colour. The rail runs THROUGH the swatch column, so
    /// the connector pass repaints every swatch it crosses on top of the
    /// line, and it needs the colour to do that.
    pub colour: egui::Color32,
}

/// Left panel for the Toolpath workspace: the operation queue.
pub fn draw(
    ui: &mut egui::Ui,
    state: &mut AppState,
    ctx: &PanelContext,
    events: &mut Vec<AppEvent>,
) {
    // DC2 — the heading and its rule leave the panel. A panel inside a
    // workspace tab named "Toolpaths" does not need a second word for the
    // same idea, and the rule separated that word from nothing. The one
    // action this panel is FOR takes the space, at the full section width.
    ui.add_space(tokens::SPACE_2);
    draw_generate_all(ui, ctx, &show_all_eye(state), events);

    ui.add_space(tokens::SPACE_4);

    // Clone per-setup metadata up front so we can borrow `state.viewport`
    // mutably inside the draw loop without fighting the borrow checker.
    let setups_data: Vec<(SetupId, String, Vec<usize>)> = state
        .session()
        .list_setups()
        .iter()
        .map(|s| {
            (
                s.id,
                state.session().setup_label(s.id),
                s.toolpath_indices().to_vec(),
            )
        })
        .collect();
    let multi_setup = setups_data.len() > 1;
    let mut global_idx = 0usize;

    // W3 - every dependency in the project, read ONCE per frame. Per card
    // this walk is O(n^2) and buys nothing. `primary_edges` keeps the
    // nearest enabled source per (consumer, kind), which is exactly the one
    // line per row the gutter draws.
    let mut edges: HashMap<ToolpathId, Vec<EdgeRow>> = HashMap::new();
    for edge in dependencies::primary_edges(state.session()) {
        let row = EdgeRow {
            source: edge.on,
            kind: edge.kind,
            state: dependencies::state(&edge, state.session()),
        };
        edges.entry(edge.from).or_default().push(row);
    }
    let focus = plan_focus(ctx.plan.as_ref(), state.session());
    let names: HashMap<ToolpathId, String> = state
        .session()
        .toolpath_configs()
        .iter()
        .map(|tc| (tc.id, tc.name.clone()))
        .collect();
    // G-RESTRES (ruling Q8): the Stock rail's hover names the stock the rest
    // operation read — its cell — or why its snapshot is not current. The
    // full record is on MCP and the CLI.
    let stock_notes = stock_notes(state.session());
    // Where each drawn card landed THIS frame. A local, so it cannot
    // outlive the layout it describes, and a second pass in the SAME frame,
    // because the panel sits in a scroll area and a lagged map is wrong by
    // the scroll delta on every scrolling frame.
    let mut row_rects: Vec<(ToolpathId, RowGeometry, Vec<EdgeRow>)> = Vec::new();
    // Each setup's list frame. The band BETWEEN two of them is the setup
    // header, and a rail must not draw across it.
    let mut setup_frames: Vec<egui::Rect> = Vec::new();

    for (setup_position, (setup_id, setup_name, toolpath_indices)) in
        setups_data.into_iter().enumerate()
    {
        // Setup header (only if multi-setup)
        if multi_setup {
            ui.add_space(tokens::SPACE_2);
            // Stage 2 P4: the header is a row with a click sense BELOW its
            // widgets, so `+` keeps its clicks and the row takes the right
            // click of the setup's row menu.
            let scope = format!("rail.toolpaths.setup.{setup_position}");
            let header =
                ui.scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.set_min_height(tokens::ROW_DENSE);
                        // Not selectable: a selectable label takes the click
                        // and the right click from the header row.
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&setup_name)
                                    .strong()
                                    .color(tokens::TEXT_STRONG),
                            )
                            .selectable(false),
                        );
                        // DC2 — the `{ready}/{total}` fraction leaves this header.
                        // The setup card carries the state indicator instead.
                        let _scope = automation::Scope::enter(ui.ctx(), &scope);
                        add_toolpath_menu(ui, setup_id, state, events);
                    });
                });
            automation::record_as(
                ui,
                &scope,
                WidgetKind::Row,
                &header.response,
                &setup_name,
                None,
            );
            setup_menu(ui, scope, &header.response, setup_id, ctx, events);
            ui.separator();
        }

        // Drop zone for this setup. The left margin W3 widened for a
        // gutter is gone again: the rail runs down the SWATCH column, which
        // is inside the card, so the list keeps its full width.
        let drop_frame = egui::Frame::default().inner_margin(2.0);
        let tp_count = toolpath_indices.len();
        let (inner_resp, dropped_payload) = ui.dnd_drop_zone::<ToolpathId, ()>(drop_frame, |ui| {
            if toolpath_indices.is_empty() {
                crate::ui::components::EmptyState::new("No toolpaths")
                    .detail("Add an operation to begin.")
                    .show(ui);
                // The empty state's one action (§4.8). It opens the same
                // menu as `+`: with no row in the list, a lone `+` under
                // the empty state is the only way in, and the operator did
                // not find it (2026-09-28).
                ui.vertical_centered(|ui| {
                    add_toolpath_empty_action(ui, setup_id, state, events);
                });
            }

            for (local_idx, &tp_idx) in toolpath_indices.iter().enumerate() {
                let i = global_idx;
                global_idx += 1;
                // Snapshot just the fields the card reads, releasing the
                // session/gui borrow before we re-enter `state` for viewport.
                let Some(tc_src) = state.session().toolpath_config_at(tp_idx) else {
                    continue;
                };
                let card = CardInfo {
                    id: tc_src.id,
                    name: tc_src.name.clone(),
                    label: state.session().op_label(tc_src.id),
                    enabled: tc_src.enabled,
                    tool_id: tc_src.tool_id,
                };
                let rt = state.gui.toolpath_rt.get(&card.id);
                let row_freshness =
                    freshness(tc_src, rt, state.session().result_at(tp_idx).is_some());
                let has_result = rt.is_some_and(|r| r.run.result().is_some());
                let flight = in_flight(
                    &row_freshness,
                    focus,
                    ctx.analysis_simulating,
                    RowFacts {
                        id: card.id,
                        setup_position,
                        enabled: card.enabled,
                        has_result,
                    },
                );
                let warning =
                    warning_finding(state.session().result_at(tp_idx).map(|r| &r.stats), card.id)
                        .map(|(d, danger)| (d.message, danger));
                let rt_snap = RuntimeSnapshot {
                    visible: rt.is_none_or(|r| r.visible),
                    has_result,
                    freshness: row_freshness,
                    edges_in: edges.remove(&card.id).unwrap_or_default(),
                    in_flight: flight,
                    warning,
                };
                let geometry = draw_toolpath_card(ui, state, events, &card, &rt_snap, i, local_idx);
                row_rects.push((card.id, geometry, rt_snap.edges_in));
            }
        });

        setup_frames.push(inner_resp.response.rect);

        // Handle drop
        if let Some(payload) = dropped_payload {
            let dragged_tp_id: ToolpathId = Arc::unwrap_or_clone(payload);
            let source_setup = state
                .session()
                .setup_of_toolpath_id(dragged_tp_id)
                .map(|idx| {
                    #[expect(
                        clippy::indexing_slicing,
                        reason = "setup_of_toolpath_id returns a valid index into list_setups"
                    )]
                    state.session().list_setups()[idx].id
                });

            // Determine drop index from pointer position
            let drop_idx = compute_drop_index(&inner_resp.response, ui, tp_count);

            if source_setup == Some(setup_id) {
                // Same setup: reorder
                events.push(AppEvent::ReorderToolpath(dragged_tp_id, drop_idx));
            } else {
                // Different setup: move
                events.push(AppEvent::MoveToolpathToSetup(
                    dragged_tp_id,
                    setup_id,
                    Some(drop_idx),
                ));
            }
        }
    }

    // W3 - the second pass, in the same frame as the cards it joins. A
    // cross-setup edge needs a rect recorded inside an EARLIER setup's drop
    // zone, which a per-zone pass cannot see.
    draw_connectors(
        ui,
        &row_rects,
        &header_bands(&setup_frames),
        &names,
        &stock_notes,
        events,
    );

    // Single-setup: the add menu sits below the operation list. An empty
    // list draws its own action in the empty state instead, so the panel
    // offers one way in, not two.
    if !multi_setup
        && let Some(setup) = state.session().list_setups().first()
        && !setup.toolpath_indices().is_empty()
    {
        let sid = setup.id;
        ui.add_space(tokens::SPACE_2);
        let _scope = automation::Scope::enter(ui.ctx(), "rail.toolpaths");
        add_toolpath_menu(ui, sid, state, events);
    }

    // R29 — the Tool Library left this panel for the Setup workspace. A tool
    // is a project RESOURCE, like the stock, the machine and the models, and
    // Setup is where the resources live. It was a collapsed disclosure at the
    // bottom of the operation queue, which drew one object kind at a weight
    // no other resource carries (Rule D).
}

/// The one action this panel is FOR, and the plan's ONE progress surface.
///
/// W5: a button is an action; a status is a word. The label stays
/// "Generate All" in every state. While a plan runs, the button carries a
/// bar along its bottom edge and a click cancels; ONE faint line under it
/// says where the plan has got to ("3/7 Pocket", "Simulating Setup 2"). No
/// new panel, and the five second status line no longer carries plan
/// progress, so the plan is reported in one place.
///
/// The button is never disabled while a plan runs: it IS the cancel, and a
/// disabled control with no route would leave a long plan unstoppable from
/// the panel. It IS disabled while a plan waits on the resolution question,
/// because a second plan would be refused, and the hover names the question.
fn draw_generate_all(
    ui: &mut egui::Ui,
    ctx: &PanelContext,
    show_all: &ShowAllEye,
    events: &mut Vec<AppEvent>,
) {
    let label = "Generate All";
    // Stage 6 P2: the "Show all" eye sits right of the button, so the
    // button leaves one eye square and one gap.
    let eye_slot = tokens::ROW_DENSE + ui.spacing().item_spacing.x;
    let mut button = crate::ui::components::Button::primary(label)
        .min_width((ui.available_width() - eye_slot).max(0.0))
        .enabled(ctx.pending_confirm.is_none());
    if let Some(plan) = ctx.plan.as_ref() {
        #[expect(
            clippy::cast_precision_loss,
            reason = "`of` is clamped to 1, so the ratio is finite and in 0..=1, and both counts are plan step positions, far inside f32."
        )]
        let fraction = plan.step as f32 / plan.of.max(1) as f32;
        button = button.progress(fraction);
    }
    let response = ui
        .horizontal(|ui| {
            let response = ui.add(button);
            draw_show_all_eye(ui, show_all, events);
            response
        })
        .inner;
    if let Some(status) = ctx.plan.as_ref().map(plan_status_line) {
        ui.add(
            egui::Label::new(
                egui::RichText::new(status)
                    .small()
                    .color(tokens::TEXT_FAINT),
            )
            .truncate()
            .selectable(false),
        );
    }

    if let Some(question) = ctx.pending_confirm.as_deref() {
        response.on_disabled_hover_text(question);
        return;
    }
    let Some(plan) = ctx.plan.as_ref() else {
        if response
            .on_hover_text("Generate every enabled operation, in dependency order.")
            .clicked()
        {
            events.push(AppEvent::GenerateAll);
        }
        return;
    };
    if plan.cancellable {
        if response.on_hover_text("Click to stop the plan.").clicked() {
            events.push(AppEvent::CancelGeneration);
        }
    } else {
        // A step that cannot be stopped swallows the click rather than
        // raising an event the handler would drop.
        response.on_hover_text("This step cannot be stopped. It finishes first.");
    }
}

/// The state of the "Show all" eye: the `all_toolpaths` registry row.
struct ShowAllEye {
    shown: bool,
    /// Why the row cannot switch on now. A shown eye has none.
    refusal: Option<String>,
}

/// Read the "Show all" eye from its registry row.
fn show_all_eye(state: &AppState) -> ShowAllEye {
    let row = registry::row(SHOW_ALL_ROW);
    let shown = row.is_some_and(|r| (r.get)(state));
    let refusal = if shown {
        None
    } else {
        row.and_then(|r| r.precondition(state).reason().map(str::to_owned))
    };
    ShowAllEye { shown, refusal }
}

/// The registry row of the "Show all" eye.
const SHOW_ALL_ROW: &str = "all_toolpaths";

/// The "Show all" eye (Stage 6 P2): ON draws every visible toolpath, OFF
/// draws the selected one only. One eye for the panel; the flag is global.
/// It records as `rail.toolpaths.show_all`.
fn draw_show_all_eye(ui: &mut egui::Ui, show_all: &ShowAllEye, events: &mut Vec<AppEvent>) {
    let hover = if show_all.shown {
        "Draw the selected toolpath only."
    } else {
        "Draw every visible toolpath."
    };
    let response = ui
        .add_enabled_ui(show_all.refusal.is_none(), |ui| {
            eye(ui, "rail.toolpaths.show_all", show_all.shown, hover)
        })
        .inner;
    let response = match &show_all.refusal {
        Some(reason) => response.on_disabled_hover_text(reason),
        None => response,
    };
    if response.clicked() {
        events.push(AppEvent::Ui(UiCommand::ToggleShowAllToolpaths(
            crate::ui_command::NoArgs,
        )));
    }
}

/// The status line under Generate All while a plan runs: the step and the
/// operation, or the setup that the plan simulates.
fn plan_status_line(plan: &crate::controller::generate_all::GenerationPlanProgress) -> String {
    use crate::controller::generate_all::Activity;
    match &plan.activity {
        Activity::Generating(_, name) => format!("{}/{} {name}", plan.step, plan.of),
        Activity::Simulating(_, setup) => format!("Simulating {setup}"),
    }
}

/// Draw a single toolpath card, wrapped in a drag source.
///
/// R32 — the card is ONE row, at one height, for every operation:
/// `swatch · state dot · name · tool · eye · …`.
///
/// It carried thirteen elements when selected and eight at rest. The four
/// that only READ were loud and always on screen, and the six that DID
/// something were 12-point glyphs that appeared only on hover (Pattern B).
/// Rule B inverts that: the state is one quiet dot, and every action is in
/// the `…` menu, which is always visible. The right-click menu keeps the
/// same list.
fn draw_toolpath_card(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    tc: &CardInfo,
    rt: &RuntimeSnapshot,
    global_idx: usize,
    _local_idx: usize,
) -> RowGeometry {
    let tp_id = tc.id;
    // UI flow review Stage 0: the row records as `rail.toolpaths.<index>`
    // and its menu as `rail.toolpaths.<index>.more`.
    let row_id = format!("rail.toolpaths.{global_idx}");
    let _row_scope = automation::Scope::enter(ui.ctx(), &row_id);
    let selected = *state.focus() == Selection::Toolpath(tp_id);
    let visible = rt.visible;
    // F2.2 — the one state the dot reads. It replaces the
    // `ComputeStatus::effective` call that used to stand here: A/M11's "one
    // taxonomy" rule is unchanged and `enabled` still wins over everything,
    // but `FreshnessState` folds that in itself (`Disabled` is its first
    // arm) and adds the one state `ComputeStatus` cannot express —
    // generated, then edited. A card with no runtime entry at all has never
    // been generated. The dot reads `rt.freshness` (`draw_state_dot`).
    let has_result = rt.has_result;
    // The ring's hover names what the run carves for THIS row, so it needs
    // to know whether the row takes its stock from the ops above it.
    let has_stock_edge = rt.edges_in.iter().any(|e| e.kind == EdgeKind::Stock);
    let dim = !tc.enabled || !visible;
    // Stage 6 P2: does this toolpath draw now, if it is visible and has a
    // result? The one draw rule answers (`toolpaths_to_draw`).
    let draws_now =
        !toolpaths_to_draw(ToolpathDrawFilter::from_state(state), [(tp_id, true, true)]).is_empty();

    // Read every session-derived value HERE. The row body borrows
    // `state.viewport` mutably, so it cannot also hold a `&AppState`.
    // Stage 2 P4: THE tool label (core `ToolConfig::label`) beside the op
    // label. It truncates first (`draw_name_and_tool`).
    let tool_summary = state
        .session()
        .tools()
        .iter()
        .find(|t| Some(t.id) == tc.tool_id)
        .map(|tool| tool.label());
    // The targets of "Move to setup": every other setup, by THE setup label.
    let own_setup = state
        .session()
        .setup_of_toolpath_id(tp_id)
        .and_then(|idx| state.session().list_setups().get(idx))
        .map(|setup| setup.id);
    let other_setups: Vec<(SetupId, String)> = state
        .session()
        .list_setups()
        .iter()
        .filter(|setup| Some(setup.id) != own_setup)
        .map(|setup| (setup.id, state.session().setup_label(setup.id)))
        .collect();
    let pc = palette_color(global_idx);
    let swatch_color = tokens::from_linear_rgb(pc);

    let border_color = if selected {
        swatch_color
    } else {
        tokens::HAIRLINE
    };

    let inner_response = egui::Frame::default()
        .fill(if selected {
            theme::CARD_FILL_SELECTED
        } else {
            egui::Color32::TRANSPARENT
        })
        .stroke(egui::Stroke::new(1.0_f32, border_color))
        .inner_margin(tokens::SPACE_1)
        .corner_radius(tokens::RADIUS_SM)
        .show(ui, |ui| {
            // MCP parameter highlight: glow the card when an MCP action recently
            // changed a parameter on this toolpath.
            #[cfg(feature = "mcp")]
            {
                let prefix = format!("toolpath_{}_", tc.id);
                // Find the most recent highlight timestamp for this toolpath.
                let newest = state
                    .gui
                    .mcp_highlights
                    .iter()
                    .filter(|(k, _)| k.starts_with(&prefix))
                    .map(|(_, when)| *when)
                    .max();
                if let Some(when) = newest {
                    let elapsed = when.elapsed().as_secs_f32();
                    let duration = 2.0;
                    if elapsed < duration {
                        let alpha = ((1.0 - elapsed / duration) * 60.0) as u8;
                        let rect = ui.max_rect();
                        ui.painter().rect_filled(
                            rect,
                            3.0,
                            egui::Color32::from_rgba_unmultiplied(100, 180, 255, alpha),
                        );
                    }
                }
            }

            // Click anywhere on the card to select. This sense is
            // registered BEFORE the row, so egui places it BELOW every
            // widget in the row: the swatch drag, the dot, the eye and the
            // `…` menu keep their own clicks. A label in the row must not
            // sense a click, or it takes the click from the card
            // (`draw_name_and_tool`). The sense covers the one row, so the
            // row menu button is a square of the row height.
            let row_rect = egui::Rect::from_min_size(
                ui.max_rect().min,
                egui::vec2(ui.max_rect().width(), tokens::ROW_ACTION),
            );
            let card_resp = ui.interact(
                row_rect,
                egui::Id::new("tp_card_click").with(tc.id),
                egui::Sense::click(),
            );
            automation::record_as(ui, &row_id, WidgetKind::Row, &card_resp, &tc.label, None);
            if card_resp.clicked() {
                events.push(AppEvent::Ui(UiCommand::Select(Selection::Toolpath(tp_id))));
            }

            // The one row. Rule D: the height does not vary with the
            // content, so every card in the queue is the same height.
            let swatch = ui
                .horizontal(|ui| {
                    ui.set_min_height(tokens::ROW_ACTION);
                    let swatch = draw_swatch(ui, tp_id, swatch_color);
                    draw_state_dot(ui, rt, tp_id, &tc.name, has_stock_edge, events);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // The square of the row menu button (`RowMenu::attach`).
                        ui.add_space(tokens::ROW_ACTION);
                        draw_eye(ui, &row_id, tp_id, visible, draws_now, events);

                        // The name and the tool take the width the controls
                        // leave.
                        let tool = tool_summary.as_deref();
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            draw_name_and_tool(ui, &tc.label, tool, dim);
                        });
                    });
                    swatch
                })
                .inner;

            // The `…` button and the right click carry the same list
            // (`RowMenu`, Stage 2 P4).
            let facts = CardFacts {
                visible,
                enabled: tc.enabled,
                has_result,
            };
            card_menu(row_id.clone(), tp_id, facts, &other_setups, state)
                .attach(ui, &card_resp, events);
            swatch
        });

    let swatch = inner_response.inner;
    let inner_response = inner_response.response;

    // If this card is being hovered while something is dragged, show insertion indicator
    if egui::DragAndDrop::has_payload_of_type::<ToolpathId>(ui.ctx())
        && inner_response.contains_pointer()
    {
        let rect = inner_response.rect;
        let painter = ui.painter();
        // Draw a thin line at the bottom to indicate drop position
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            egui::Stroke::new(2.0_f32, theme::ACCENT),
        );
    }

    RowGeometry {
        card: inner_response.rect,
        swatch,
        colour: swatch_color,
    }
}

/// The colour swatch, which is also the card's drag grip (R26).
///
/// The card opened with a 10-point grip glyph beside a 6-point swatch: two
/// rectangles, one job each. The swatch takes the drag now, so the thing the
/// operator grabs is the thing that names the row in the viewport.
fn draw_swatch(ui: &mut egui::Ui, tp_id: ToolpathId, swatch_color: egui::Color32) -> egui::Rect {
    let size = egui::vec2(tokens::SPACE_3, tokens::SPACE_5);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::drag());
    let radius = egui::CornerRadius::from(tokens::RADIUS_SM);
    ui.painter().rect_filled(rect, radius, swatch_color);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    if resp.dragged() {
        egui::DragAndDrop::set_payload(ui.ctx(), tp_id);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    resp.on_hover_text("Drag to reorder this operation, or to move it to another setup.");
    rect
}

/// The card's one state indicator (R24).
///
/// The card carried a `StatusChip`, a `Sim` button and a generate button,
/// and one `FreshnessState` drove all three. The dot carries the state, the
/// word arrives on hover, and a click generates when the state asks for
/// generation.
fn draw_state_dot(
    ui: &mut egui::Ui,
    rt: &RuntimeSnapshot,
    tp_id: ToolpathId,
    name: &str,
    has_stock_edge: bool,
    events: &mut Vec<AppEvent>,
) {
    // The mapping is a pure function, so the sentry can drive every state
    // without a `Ui` (F2.2).
    let freshness = &rt.freshness;
    let flight = rt.in_flight;
    let (status_text, status_role, hover) = row_status(
        freshness,
        rt.warning
            .as_ref()
            .map(|(message, danger)| (message.as_str(), *danger)),
    );
    // F2.2: driven by freshness, not `ComputeStatus::needs_generation()`,
    // which answers `false` for `Done` — and an edited operation keeps
    // `Done`, so the route was closed on precisely the card whose whole
    // message is "regenerate me".
    let needs_generation = !matches!(
        freshness,
        FreshnessState::Current | FreshnessState::Regenerating | FreshnessState::Disabled
    );
    let sense = if needs_generation {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let size = egui::vec2(tokens::SPACE_4, tokens::SPACE_4);
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    draw_state_glyph(ui, rect, flight, status_role.text());
    let mut text = match hover {
        Some(message) => format!("{status_text} \u{2014} {message}"),
        None => status_text.to_owned(),
    };
    // One hover carries the state AND the activity, so the row keeps one
    // indicator, one place and one word (R24).
    if flight == Some(InFlight::Simulating) {
        if has_stock_edge {
            text.push_str(&format!("\nSimulating \u{00B7} stock for {name}"));
        } else {
            text.push_str("\nSimulating \u{00B7} this operation carves the stock");
        }
    }
    if needs_generation {
        text.push_str("\nClick to generate this operation.");
    }
    let resp = resp.on_hover_text(text);
    if resp.clicked() {
        events.push(AppEvent::GenerateToolpath(tp_id));
    }
}

/// The one glyph the state box draws: a spinner, a ring, or the dot.
///
/// Three forms in one box of one size, so the card's height never varies
/// with its state (Rule D), and the ring REPLACES the dot rather than
/// standing beside it (R24, one indicator).
///
/// Simulating is a different SHAPE, not a second spinner colour. §2.6 rule 3
/// says colour is never the only channel, and two spinners in two colours
/// make it the only one.
pub fn draw_state_glyph(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    flight: Option<InFlight>,
    dot_colour: egui::Color32,
) {
    match flight {
        // The operator asked for a spinner on anything that generates.
        Some(InFlight::Generating) => {
            ui.put(rect, egui::Spinner::new().size(tokens::SPACE_3));
        }
        Some(InFlight::Simulating) => draw_sim_ring(ui, rect),
        // SPACE_2 is the RADIUS here, so the dot is the 8 points R24 asks
        // for.
        None => {
            ui.painter()
                .circle_filled(rect.center(), tokens::SPACE_2, dot_colour);
        }
    }
}

/// A hollow ring with a rotating gap: the simulating form (R7).
///
/// egui 0.34 has no arc primitive, so the ring is a sampled polyline, which
/// is the pattern the crate already uses for its diagrams. The clock is the
/// frame time rather than an `animate_*` helper: those interpolate towards a
/// target, and a rotation has none. §5 exempts the spinner row from the 200
/// ms cap by naming it "continuous".
fn draw_sim_ring(ui: &mut egui::Ui, rect: egui::Rect) {
    /// 270 degrees, so the gap is a quarter turn.
    const SWEEP: f32 = std::f32::consts::FRAC_PI_2 * 3.0;
    const SEGMENTS: usize = 24;

    let centre = rect.center();
    let radius = tokens::SPACE_2;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the clock is reduced to one turn first, so the cast is exact to well inside f32 precision however long the session has run."
    )]
    let start = ui.input(|i| i.time.rem_euclid(1.0)) as f32 * std::f32::consts::TAU;
    let points: Vec<egui::Pos2> = (0..=SEGMENTS)
        .map(|k| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "k and SEGMENTS are both at most 24, so both casts are exact."
            )]
            let along = k as f32 / SEGMENTS as f32;
            let angle = start + along * SWEEP;
            egui::pos2(
                centre.x + radius * angle.cos(),
                centre.y + radius * angle.sin(),
            )
        })
        .collect();
    // INFO is the accent. A ring is not a verdict, and §2.6 gives INFO to
    // "informational".
    ui.painter().add(egui::Shape::line(
        points,
        egui::Stroke::new(RING_WIDTH, tokens::INFO),
    ));
    // The Spinner does this, and the frame loop repaints while any lane is
    // active. Both, so the ring cannot stall if either route changes.
    ui.ctx().request_repaint();
}

/// The eye of a card (Stage 6 P2). It always draws and means "this
/// toolpath may draw". A visible toolpath that does not draw now (it is
/// not selected and "Show all" is off) paints the dim eye. It records as
/// `<row_id>.eye`.
fn draw_eye(
    ui: &mut egui::Ui,
    row_id: &str,
    tp_id: ToolpathId,
    visible: bool,
    draws_now: bool,
    events: &mut Vec<AppEvent>,
) {
    let id = format!("{row_id}.eye");
    let response = if !visible {
        eye(ui, &id, false, "Show this toolpath in the 3D viewport.")
    } else if draws_now {
        eye(ui, &id, true, "Hide this toolpath in the 3D viewport.")
    } else {
        eye_dim(ui, &id, "Draws when selected, or with Show all.")
    };
    if response.clicked() {
        events.push(AppEvent::Ui(UiCommand::ToggleToolpathVisibility(tp_id)));
    }
}

/// The narrowest tool label worth drawing. A narrower slot shows "…" and
/// little else, so the tool label drops out instead.
const TOOL_LABEL_MIN_WIDTH: f32 = 40.0;

/// The operation name and its tool, truncated and never wrapped.
///
/// A wrapped name is what made two cards different heights, which Rule D
/// forbids. R3 took the rest-dependency badge out from between them: the
/// gutter connector says the same three things for every dependency kind,
/// and the card loses two words at rest.
///
/// W5: the name has priority. The name takes the width it needs; the tool
/// label takes what is left and truncates, and it drops first when less
/// than [`TOOL_LABEL_MIN_WIDTH`] is left. The name truncates only when it
/// alone is wider than the row.
fn draw_name_and_tool(ui: &mut egui::Ui, name: &str, tool_summary: Option<&str>, dim: bool) {
    let text_color = if dim {
        tokens::TEXT_FAINT
    } else {
        tokens::TEXT_STRONG
    };
    let available = ui.available_width();
    // `selectable(false)`: a selectable label senses click-and-drag for
    // text selection, and it sits ABOVE the card's click sense, so a click
    // on the name selected nothing (operator, 2026-10-16). The setup cards
    // use the same rule.
    let name_text = egui::RichText::new(name).color(text_color);
    let name_width = egui::WidgetText::from(name_text.clone())
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x;
    ui.add(egui::Label::new(name_text).truncate().selectable(false));
    let Some(summary) = tool_summary else {
        return;
    };
    let left = available - name_width.min(available) - ui.spacing().item_spacing.x;
    if left < TOOL_LABEL_MIN_WIDTH {
        return;
    }
    let tool_text = egui::RichText::new(summary)
        .small()
        .color(tokens::TEXT_MUTED);
    ui.scope(|ui| {
        ui.set_max_width(left);
        ui.add(egui::Label::new(tool_text).truncate().selectable(false));
    });
}

/// The facts of one card that its row menu reads.
#[derive(Clone, Copy)]
struct CardFacts {
    visible: bool,
    enabled: bool,
    has_result: bool,
}

/// Everything one operation card can do, as one [`RowMenu`].
///
/// The `…` button and the right-click menu both draw this one menu, so the
/// two lists cannot drift apart. Rule B: no action on this card is
/// hover-only, and no action lost its route when the hover row went away.
///
/// Stage 3 P4: Generate, Duplicate and Delete read the action table
/// (`actions::row_item`, `actions::event`), so the row menu and the
/// Toolpath menu send the same event for the same word.
fn card_menu<'a>(
    scope: String,
    tp_id: ToolpathId,
    facts: CardFacts,
    other_setups: &[(SetupId, String)],
    state: &AppState,
) -> RowMenu<'a> {
    let viewport = &state.viewport;
    let target = actions::Target::Toolpath(tp_id);
    let mut run: Vec<RowMenuItem<'a>> =
        actions::row_item(actions::ActionId::Generate, state, target)
            .into_iter()
            .collect();
    if facts.has_result {
        run.push(RowMenuItem::new(
            "Inspect in Simulation",
            AppEvent::Ui(UiCommand::InspectToolpathInSimulation(tp_id)),
        ));
    }

    // Stage 6 P2: Hide / Show is always offered, as the eye always draws.
    let vis_label = if facts.visible { "Hide" } else { "Show" };
    let mut view = vec![RowMenuItem::new(
        vis_label,
        AppEvent::Ui(UiCommand::ToggleToolpathVisibility(tp_id)),
    )];
    view.extend(move_visibility_items(tp_id, viewport));

    // The operator ruled the enable toggle into this menu. The CONTROL is
    // buried; the STATE is not — a disabled operation dims its name on the
    // card and its dot takes the Unknown role. Nobody walks to the machine
    // unaware that an operation is off.
    let (en_label, en_hover) = if facts.enabled {
        (
            "Disable",
            "Disable this operation. Generation, simulation and output all skip it.",
        )
    } else {
        ("Enable", "Enable this operation.")
    };
    let move_to = other_setups
        .iter()
        .map(|(setup_id, label)| {
            RowMenuItem::new(
                label.clone(),
                AppEvent::MoveToolpathToSetup(tp_id, *setup_id, None),
            )
        })
        .collect();
    let order = vec![
        RowMenuItem::new(en_label, AppEvent::ToggleToolpathEnabled(tp_id)).hover(en_hover),
        RowMenuItem::new("Move up", AppEvent::MoveToolpathUp(tp_id)),
        RowMenuItem::new("Move down", AppEvent::MoveToolpathDown(tp_id)),
        RowMenuItem::submenu("Move to setup", move_to),
    ];

    let menu = RowMenu::new(scope)
        .section(run)
        .section(view)
        .section(order)
        .rename(Some(AppEvent::RenameRow(Selection::Toolpath(tp_id))))
        .duplicate(actions::event(actions::ActionId::Duplicate, state, target));
    match actions::event(actions::ActionId::Delete, state, target) {
        Some(door) => menu.delete(row_menu::DELETE, door),
        None => menu,
    }
}

/// The per-toolpath cutting and rapid move filters, as two toggle items
/// (R23). The toolpath card menu and the Simulation row menu both use them.
///
/// DC1 asked for these to move to the Overlays panel. They cannot:
/// `ViewportState::toolpath_move_visibility` is keyed per TOOLPATH and the
/// Overlays rows are global, so that move would delete the capability rather
/// than relocate it.
///
/// The global toggles gate these, so a per-toolpath filter does nothing
/// while its global toggle is off. The item greys out, and its hover names
/// the control that blocks it (P4-004). A click sends
/// `AppEvent::SetToolpathMoveVisibility` with the new value of both filters.
pub(crate) fn move_visibility_items<'a>(
    tp_id: ToolpathId,
    viewport: &ViewportState,
) -> Vec<RowMenuItem<'a>> {
    let current = viewport
        .toolpath_move_visibility
        .get(&tp_id)
        .copied()
        .unwrap_or_default();
    let mut cutting = RowMenuItem::toggle(
        "Cutting moves",
        current.show_cutting,
        AppEvent::SetToolpathMoveVisibility(
            tp_id,
            crate::state::viewport::ToolpathMoveVisibility {
                show_cutting: !current.show_cutting,
                ..current
            },
        ),
    )
    .enabled(viewport.show_cutting);
    if !viewport.show_cutting {
        cutting = cutting.hover(
            "Cutting moves are hidden globally (Overlays \u{25B8} Toolpath \u{25B8} \
             Cutting moves). Enable them there to use this per-toolpath filter.",
        );
    }
    let mut rapids = RowMenuItem::toggle(
        "Rapid moves",
        current.show_rapids,
        AppEvent::SetToolpathMoveVisibility(
            tp_id,
            crate::state::viewport::ToolpathMoveVisibility {
                show_rapids: !current.show_rapids,
                ..current
            },
        ),
    )
    .enabled(viewport.show_rapids);
    if !viewport.show_rapids {
        rapids = rapids.hover(
            "Rapid moves are hidden globally (Overlays \u{25B8} Toolpath \u{25B8} \
             Rapids). Enable them there to use this per-toolpath filter.",
        );
    }
    vec![cutting, rapids]
}

/// Compute the drop index based on pointer position relative to the drop zone.
fn compute_drop_index(response: &egui::Response, ui: &egui::Ui, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    // Simple heuristic: use the Y position within the drop zone
    let pointer_y = ui
        .input(|i| i.pointer.hover_pos())
        .unwrap_or(response.rect.center())
        .y;
    let zone_top = response.rect.top();
    let zone_height = response.rect.height().max(1.0);
    let fraction = ((pointer_y - zone_top) / zone_height).clamp(0.0, 1.0);
    let idx = (fraction * count as f32).round() as usize;
    idx.min(count)
}

/// Chip text, colour and hover for one freshness state — the card's whole
/// vocabulary, as a pure function so it can be tested without a `Ui`.
///
/// The card draws the colour as one dot and the word on hover since R24, so
/// the word no longer appears on screen at rest. The mapping itself is
/// unchanged, and it stays public so the DC1 sentry can drive all seven
/// states from outside the crate.
///
/// F2.2: driven by [`FreshnessState`], not `ComputeStatus`. The two agree on
/// six of seven; the seventh is the point. An operation whose inputs moved
/// after it was generated still carries `ComputeStatus::Done` — the
/// generation that produced the drawn geometry really did finish — so this
/// chip used to read a confident green `OK` over geometry the project can no
/// longer reproduce.
/// F20 (SAFETY visibility, flow review FR-1), K6 (ruling Q6): the first
/// generation finding of a stored result that warns at `Critical` or above,
/// with its danger, through the one generation adapter that the
/// diagnostics ribbon reads (`diagnostics_from_generation`): a cut into the
/// model, a non-centre-cutting plunge, a buried face. The export names it,
/// so the row and the inspector header must not read "OK".
pub fn warning_finding(
    stats: Option<&rs_cam_core::compute::toolpath_stats::ToolpathStats>,
    id: ToolpathId,
) -> Option<(
    rs_cam_core::diagnostics::Diagnostic,
    rs_cam_core::diagnostics::Danger,
)> {
    use rs_cam_core::diagnostics::Severity;
    rs_cam_core::diagnostics::adapters::from_generation::diagnostics_from_generation(id, stats?)
        .into_iter()
        .find_map(|d| {
            if !matches!(d.severity, Severity::Severe | Severity::Critical) {
                return None;
            }
            let danger = rs_cam_core::diagnostics::ids::warn_danger(d.id.as_str())?;
            Some((d, danger))
        })
}

/// The inspector header word of a done result with a warning finding
/// (F20, K6): "Done" and the chip word of its danger. No new word.
#[must_use]
pub const fn done_header(danger: rs_cam_core::diagnostics::Danger) -> &'static str {
    use rs_cam_core::diagnostics::Danger;
    match danger {
        Danger::Machine => "Done \u{00B7} Machine",
        Danger::Tool => "Done \u{00B7} Tool",
        Danger::Part => "Done \u{00B7} Part",
    }
}

/// The state of the row dot: [`status_chip`], except that a current result
/// with a warning finding (`warning`, its message and danger) reads the
/// danger chip of the export dialog (`Danger::label`, `preflight::danger_role`),
/// with the message on hover (F20, K6).
pub fn row_status<'a>(
    freshness: &'a FreshnessState,
    warning: Option<(&'a str, rs_cam_core::diagnostics::Danger)>,
) -> (&'static str, crate::ui::components::Role, Option<&'a str>) {
    match (freshness, warning) {
        (FreshnessState::Current, Some((message, danger))) => (
            danger.label(),
            crate::ui::preflight::danger_role(danger),
            Some(message),
        ),
        _ => status_chip(freshness),
    }
}

pub fn status_chip(
    freshness: &FreshnessState,
) -> (&'static str, crate::ui::components::Role, Option<&str>) {
    use crate::ui::components::Role;
    match freshness {
        // UP4: PEND moves to UNKNOWN, which is what the plan called for.
        // OFF joins it, and that is a ruling: both mean "there is no verdict
        // here", the em dash is right for both, and they were only ever
        // separated by 20 units of grey. The WORD separates them now, which
        // is what §2.6 rule 3 asks for.
        FreshnessState::NoResult => ("PEND", Role::Unknown, None),
        FreshnessState::Regenerating => ("GEN", Role::Caution, None),
        FreshnessState::Current => ("OK", Role::Ok, None),
        // Amber, and never green: this is not a fresh result. Amber rather
        // than red because nothing is WRONG — no gate tripped, no collision
        // — the answer on screen is simply the previous question's. Red is
        // what this panel spends on ERR and on collisions, and spending it
        // here would flatten that distinction.
        //
        // The word is "STALE" because that is the vocabulary the simulation
        // badge, `is_stale` and the MCP wire already use, and a second word
        // for one idea is how three stores came to disagree in the first
        // place. The hover carries the weight four letters cannot: what is
        // drawn AND the numbers below it are the previous generation's.
        FreshnessState::EditedSince => (
            "STALE",
            Role::Caution,
            Some(
                "Inputs changed after this was generated. The path drawn in the viewport \
                 and the figures below are from the PREVIOUS generation, not from the \
                 settings now in the project. Regenerate.",
            ),
        ),
        // A/M11: WAIT is a sequencing state, not a failure — it must not
        // read as red. Hover names the blocking op.
        FreshnessState::WaitingOnUpstream(block) => {
            ("WAIT", Role::Caution, Some(block.message.as_str()))
        }
        FreshnessState::Disabled => ("OFF", Role::Unknown, None),
        FreshnessState::Error(msg) => ("ERR", Role::Danger, Some(msg.as_str())),
    }
}

/// The setup header's own row menu (operator, 2026-09-19; Stage 2 P4).
///
/// The Setup rail card offers the same menu (`setup_panel::setup_row_menu`).
/// "Generate setup" is the narrow route beside Generate All, for an operator
/// who knows the setups above are current.
fn setup_menu(
    ui: &mut egui::Ui,
    scope: String,
    header: &egui::Response,
    setup_id: SetupId,
    ctx: &PanelContext,
    events: &mut Vec<AppEvent>,
) {
    // A second plan would race the first one's cursor, and a plan armed
    // behind an unanswered question would submit at a cell size nobody has
    // agreed to. The controller refuses either way; the control says so
    // first.
    let busy = (ctx.plan.is_some() || ctx.pending_confirm.is_some()).then_some(
        "A generation plan is already running. Stop it from the \
         Generate All button first.",
    );
    // The header draws only with two or more setups, so Delete is offered.
    crate::ui::setup_panel::setup_row_menu(scope, setup_id, true, busy).attach(ui, header, events);
}

/// Menu button for adding a toolpath to a specific setup.
/// Emits Select(Setup(id)) first, then AddToolpath, so the handler targets the right setup.
fn add_toolpath_menu(
    ui: &mut egui::Ui,
    setup_id: SetupId,
    state: &AppState,
    events: &mut Vec<AppEvent>,
) {
    // Stage 3 item 5: the rail button names its action. The id stays
    // "add" (it was the slug of the old label "+").
    automation::menu_button(ui, "add", WidgetKind::Menu, ADD_TOOLPATH_MENU, |ui| {
        add_menu_items(ui, setup_id, state, events);
    });
}

/// The empty state's action: a primary "Add toolpath" button that opens
/// the same menu as [`add_toolpath_menu`].
fn add_toolpath_empty_action(
    ui: &mut egui::Ui,
    setup_id: SetupId,
    state: &AppState,
    events: &mut Vec<AppEvent>,
) {
    let response = ui.add(crate::ui::components::Button::primary("Add toolpath"));
    let _scope = automation::Scope::enter(ui.ctx(), "rail.toolpaths");
    let shown = egui::Popup::menu(&response).show(|ui| {
        let _items = automation::Scope::child(ui.ctx(), "add");
        add_menu_items(ui, setup_id, state, events);
    });
    automation::record_in(
        ui.ctx(),
        "add",
        WidgetKind::Menu,
        &response,
        "Add toolpath",
        Some(shown.is_some()),
    );
}

/// The label of the rail button that opens the add menu.
pub const ADD_TOOLPATH_MENU: &str = "+ Add toolpath";

/// Why a 2D op of the add menu is disabled: no model holds a drawing item
/// or a face item.
pub const MENU_2D_REQUIRES: &str = "Needs a drawing (SVG or DXF) or STEP faces";

/// Why a 3D op of the add menu is disabled: no model holds a mesh.
pub const MENU_MESH_REQUIRES: &str = "Needs a mesh (STL or STEP)";

/// Why an op that reads a drawing and a mesh is disabled: no ONE model
/// holds both (M10).
pub const MENU_ITEMS_AND_MESH_REQUIRES: &str = "Needs a drawing and a mesh on one model";

/// The hover of a greyed item of the add menu: the reason only (§2.4).
/// The one owner of the reason text for each geometry need.
#[must_use]
pub fn menu_requires(geometry: crate::state::toolpath::GeometryRequirement) -> &'static str {
    use crate::state::toolpath::GeometryRequirement;
    match geometry {
        GeometryRequirement::Items => MENU_2D_REQUIRES,
        GeometryRequirement::Mesh => MENU_MESH_REQUIRES,
        GeometryRequirement::ItemsAndMesh => MENU_ITEMS_AND_MESH_REQUIRES,
    }
}

/// The add menu's items, one header per core `OpGroup` in the order of
/// `OpGroup::ALL` (operator ruling R2). The core owns the group of each
/// op; this list holds none. One list for every door: the rail button,
/// the empty state and the Toolpath menu of the menu bar
/// (`actions::menu_items`).
///
/// The list scrolls when it is taller than the window. A hover shows at
/// once inside the list (no tooltip delay), so the operator can read the
/// descriptions while the pointer moves down the list.
pub(crate) fn add_menu_items(
    ui: &mut egui::Ui,
    setup_id: SetupId,
    state: &AppState,
    events: &mut Vec<AppEvent>,
) {
    let max_height = (ui.ctx().content_rect().height() - 2.0 * crate::ui::tokens::SPACE_7)
        .max(crate::ui::tokens::ROW_ACTION);
    let ctx = ui.ctx().clone();
    with_instant_tooltips(&ctx, || {
        egui::ScrollArea::vertical()
            .id_salt("add_toolpath_picker")
            .max_height(max_height)
            .show(ui, |ui| {
                for (at, group) in OpGroup::ALL.into_iter().enumerate() {
                    if at > 0 {
                        ui.separator();
                    }
                    ui.label(egui::RichText::new(group.label()).strong());
                    if group == OpGroup::Roughing {
                        // The template is a rough: a Geodesic Adaptive and
                        // its rest op.
                        add_geodesic_pair_menu_item(ui, setup_id, state.session(), events);
                    }
                    for &op in picker_ops(group) {
                        add_op_menu_item(ui, op, setup_id, state.session(), events);
                    }
                }
            });
    });
}

/// Run `draw` with a tooltip delay of zero, then put the old delay back.
///
/// egui 0.36 reads `interaction.tooltip_delay` from the global style
/// (`Context::global_style` in `containers/tooltip.rs`), not from the
/// style of the `Ui`. A `ui.style_mut()` change has no effect. A tooltip
/// decides to show inside the `on_hover_text` call, so a change that lasts
/// only for the draw of the picker touches no other surface.
fn with_instant_tooltips<R>(ctx: &egui::Context, draw: impl FnOnce() -> R) -> R {
    let delay = ctx.global_style().interaction.tooltip_delay;
    ctx.global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
    let out = draw();
    ctx.global_style_mut(|style| style.interaction.tooltip_delay = delay);
    out
}

/// The user ops of one picker group, in the canonical order of
/// `OperationType::ALL`. A system op (Pin Drill) is not in the picker.
fn picker_ops(group: OpGroup) -> impl Iterator<Item = &'static OperationType> {
    OperationType::ALL
        .iter()
        .filter(move |op| op.group() == group && op.category() != OpCategory::SystemOnly)
}

/// Step 7.8: the label of the add menu's template item.
pub const MENU_GEODESIC_PAIR: &str = "Geodesic body + edges";

/// Step 7.8: the hover of the template item.
pub const MENU_GEODESIC_PAIR_HOVER: &str = "A Geodesic Adaptive rough, then a Contour \
     Parallel rest op on the regions it leaves, with the same tool. The edge op is an \
     ordinary op: untick it in the queue to skip it.";

/// Step 7.8 (operator ruling 2026-10-28): the template "Geodesic body +
/// edges", the first item of the Roughing group. It is offered under the 3D Rough's
/// rule (a model with a mesh), and off with that rule's reason.
fn add_geodesic_pair_menu_item(
    ui: &mut egui::Ui,
    setup_id: SetupId,
    session: &rs_cam_core::session::ProjectSession,
    events: &mut Vec<AppEvent>,
) {
    if add_menu_offers(session, OperationType::Adaptive3d) {
        if ui
            .button(MENU_GEODESIC_PAIR)
            .recorded(WidgetKind::MenuItem, MENU_GEODESIC_PAIR)
            .on_hover_text(MENU_GEODESIC_PAIR_HOVER)
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::Select(Selection::Setup(setup_id))));
            events.push(AppEvent::AddGeodesicPair);
            ui.close();
        }
    } else {
        ui.add_enabled(false, egui::Button::new(MENU_GEODESIC_PAIR))
            .recorded(WidgetKind::MenuItem, MENU_GEODESIC_PAIR)
            .on_disabled_hover_text(menu_requires(OperationType::Adaptive3d.spec().geometry));
    }
}

/// True when the add menu offers `op` for the models of `session`.
///
/// M10: one model must serve the op (`LoadedModel::serves`, the Q7 rule
/// of the core). A drawing and a separate mesh do not serve an op that
/// needs items and a mesh on one model (Project Curve). Face and Pin Drill
/// run with no model (the stock outline, the stock pins):
/// `is_stock_based`.
pub fn add_menu_offers(session: &rs_cam_core::session::ProjectSession, op: OperationType) -> bool {
    op.is_stock_based() || session.models().iter().any(|m| m.serves(op))
}

fn add_op_menu_item(
    ui: &mut egui::Ui,
    op: OperationType,
    setup_id: SetupId,
    session: &rs_cam_core::session::ProjectSession,
    events: &mut Vec<AppEvent>,
) {
    let spec = op.spec();
    if add_menu_offers(session, op) {
        if ui
            .button(spec.label)
            .recorded(WidgetKind::MenuItem, spec.label)
            .on_hover_text(spec.description)
            .clicked()
        {
            events.push(AppEvent::Ui(UiCommand::Select(Selection::Setup(setup_id))));
            events.push(AppEvent::AddToolpath(op));
            ui.close();
        }
    } else {
        // §2.4: the hover of a greyed item is the reason only.
        ui.add_enabled(false, egui::Button::new(spec.label))
            .recorded(WidgetKind::MenuItem, spec.label)
            .on_disabled_hover_text(menu_requires(spec.geometry));
    }
}

// ── the gutter connector (W3, R3, R10) ──────────────────────────────────

/// The role one edge state carries.
///
/// Ready is `Ok`, and it DRAWS as `Ok`: a green line. The first drawing read
/// a ready edge as structure rather than a verdict and gave it a grey
/// hairline, which the operator could not see at all on screen. A dependency
/// that is satisfied is a thing the operator wants confirmed, so it takes
/// the pass colour like any other verdict (ruling, 2026-09-18).
#[must_use]
pub fn edge_role(state: EdgeState) -> Role {
    match state {
        EdgeState::Ready => Role::Ok,
        EdgeState::Pending => Role::Caution,
        EdgeState::Broken => Role::Danger,
    }
}

/// How one connector draws: a colour, a width, and a dash.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectorStroke {
    pub colour: egui::Color32,
    pub width: f32,
    /// The dash and gap length, or `None` for a solid line.
    pub dash: Option<f32>,
}

/// The stroke for one edge state.
///
/// The three states are the three verdict colours. **Colour is not the only
/// channel**: §2.6 rule 3 asks for a glyph beside every colour, and a twelve
/// point gutter cannot hold one legibly. A ready edge is the only SOLID one,
/// which is the second channel, and the stroke width is the third. The WORD
/// still reaches the operator, through the connector's hover and through the
/// row's own state dot.
///
/// No arm is thinner than [`CONNECTOR_WIDTH`]. A line the operator cannot
/// see reports nothing.
#[must_use]
pub fn edge_stroke(state: EdgeState) -> ConnectorStroke {
    match state {
        EdgeState::Ready => ConnectorStroke {
            colour: Role::Ok.text(),
            width: CONNECTOR_WIDTH,
            dash: None,
        },
        EdgeState::Pending => ConnectorStroke {
            colour: Role::Caution.text(),
            width: CONNECTOR_WIDTH,
            dash: Some(CONNECTOR_DASH),
        },
        EdgeState::Broken => ConnectorStroke {
            colour: Role::Danger.text(),
            width: CONNECTOR_BROKEN_WIDTH,
            dash: Some(CONNECTOR_DASH),
        },
    }
}

/// One line per rest operation for its Stock rail's hover (G-RESTRES, Q8):
/// the cell of the stock its result read, or why its snapshot is not
/// current.
fn stock_notes(session: &rs_cam_core::session::ProjectSession) -> HashMap<ToolpathId, String> {
    use rs_cam_core::compute::config::StockSource;
    use rs_cam_core::session::SnapshotMiss;

    let mut notes = HashMap::new();
    for (index, tc) in session.toolpath_configs().iter().enumerate() {
        if !tc.enabled || tc.stock_source != StockSource::FromRemainingStock {
            continue;
        }
        let read = session
            .result_at(index)
            .and_then(|result| result.stats.source_stock.as_ref())
            .map(|source| format!("Stock read at {:.3} mm cells.", source.cell_mm));
        let note = read.or_else(|| match session.snapshot_is_current(tc.id) {
            Ok(()) | Err(SnapshotMiss::Missing) => None,
            Err(miss) => Some(format!("Not current: {}.", miss.describe())),
        });
        if let Some(note) = note {
            let _ = notes.insert(tc.id, note);
        }
    }
    notes
}

/// What one connector says on hover.
///
/// Pure, so the sentry drives all nine `(kind, state)` pairs. `selectable`
/// adds the click line, and it is false when the source is not drawn: there
/// is no row to select.
#[must_use]
pub fn edge_hover(
    source_name: Option<&str>,
    kind: EdgeKind,
    state: EdgeState,
    selectable: bool,
) -> String {
    let source = source_name.unwrap_or("an operation that is gone");
    let mut text = match (kind, state) {
        (EdgeKind::Stock, EdgeState::Ready) => format!("After {source}"),
        (EdgeKind::Stock, EdgeState::Pending) => {
            format!("After {source} \u{00B7} waiting for simulation")
        }
        (EdgeKind::Stock, EdgeState::Broken) => {
            format!("After {source} \u{00B7} no upstream stock")
        }
        (EdgeKind::Regions, EdgeState::Ready) => format!("Rest regions of {source}"),
        (EdgeKind::Regions, EdgeState::Pending) => {
            format!("Rest regions of {source} \u{00B7} {source} is not current")
        }
        (EdgeKind::Regions, EdgeState::Broken) => {
            format!("Rest regions of {source} \u{00B7} source missing")
        }
    };
    if selectable {
        text.push_str("\nClick to select it.");
    }
    text
}

/// The one edge a row draws, when it declares several.
///
/// A rest operation can declare both a Stock edge and a Regions edge. One
/// line per row keeps the gutter one column wide and R32's "one row"
/// honest, so the WORSE state wins, ranked by `Role::severity_rank`.
#[must_use]
pub fn worst_edge(rows: &[EdgeRow]) -> Option<EdgeRow> {
    rows.iter()
        .min_by_key(|row| edge_role(row.state).severity_rank())
        .copied()
}

/// Where one connector runs: straight down the swatch column.
///
/// One vertical rail, from the bottom centre of the SOURCE row's swatch to
/// the top centre of the dependent row's swatch, ending in an arrowhead
/// that points DOWN into it. No horizontal jog anywhere.
///
/// The first drawing hung the line in a gutter left of the cards, with a jog
/// out of the source and a jog back in. On screen it read as a bracket
/// beside the list rather than a line between two rows, and the operator's
/// verdict was that the lines "look a bit off center" (2026-09-18). The
/// swatch column is the one x every row already shares, so a rail on it
/// threads the swatches instead of bracketing them.
///
/// A chain A to B to C is two COLLINEAR segments, A's bottom to B's top and
/// B's bottom to C's top, so the three swatches read as beads on one rail.
///
/// A `None` source is a source that is not DRAWN: a collapsed setup, a
/// filtered list, or a row the session no longer holds. It draws a short
/// rail above the row instead, on the same x, and the caller puts the up
/// glyph at [`ConnectorPath::stub`].
#[must_use]
pub fn connector_path(source: Option<RowGeometry>, target: RowGeometry) -> ConnectorPath {
    let tip = arrow_tip(target);
    let foot = egui::pos2(tip.x, tip.y - CONNECTOR_ARROW);
    match source {
        Some(source) => ConnectorPath {
            points: vec![egui::pos2(tip.x, source.swatch.bottom()), foot],
            tip,
            stub: None,
        },
        None => {
            let head = egui::pos2(tip.x, tip.y - CONNECTOR_STUB);
            ConnectorPath {
                points: vec![head, foot],
                tip,
                stub: Some(head),
            }
        }
    }
}

/// One connector's geometry, with the parts the painter needs by NAME.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectorPath {
    /// The rail, source end first. Two points: it is straight.
    pub points: Vec<egui::Pos2>,
    /// Where the arrowhead's point lands, just above the dependent swatch.
    pub tip: egui::Pos2,
    /// Where the up glyph goes, when the source is not drawn.
    pub stub: Option<egui::Pos2>,
}

/// Where the connector's arrowhead lands: on the swatch column, one point
/// above the dependent row's own swatch.
#[must_use]
pub fn arrow_tip(target: RowGeometry) -> egui::Pos2 {
    egui::pos2(
        target.swatch.center().x,
        target.swatch.top() - CONNECTOR_TIP_GAP,
    )
}

/// The filled triangle that points down into the dependent row's swatch.
fn arrow_head(tip: egui::Pos2) -> Vec<egui::Pos2> {
    let half = CONNECTOR_ARROW / 2.0;
    vec![
        tip,
        egui::pos2(tip.x - half, tip.y - CONNECTOR_ARROW),
        egui::pos2(tip.x + half, tip.y - CONNECTOR_ARROW),
    ]
}

/// The band each setup HEADER occupies, from the setup list frames.
///
/// A header sits between two list frames, so the band is the gap between
/// them: the "Setup 2" label, its `+` and its menu, and the air around
/// them. A rail that crossed one drew a line straight through the words
/// (operator, 2026-09-19).
///
/// Pure over the frames, so the sentry drives it.
#[must_use]
pub fn header_bands(setup_frames: &[egui::Rect]) -> Vec<(f32, f32)> {
    setup_frames
        .windows(2)
        .filter_map(|pair| match pair {
            [above, below] if below.top() > above.bottom() => Some((above.bottom(), below.top())),
            _ => None,
        })
        .collect()
}

/// The spans of one rail an operator may aim at.
///
/// The rail runs down the swatch column, so it passes THROUGH the swatch of
/// every row between its two ends. Those bands belong to the row they mark,
/// which is also that row's drag grip, so the connector takes no interaction
/// over them. Pure, so the sentry drives it.
///
/// `blocked` is every crossed swatch as a `(top, bottom)` pair, in any
/// order. The result is `(top, bottom)` pairs in rail order, and it is empty
/// when the crossings cover the whole rail.
#[must_use]
pub fn rail_gaps(top: f32, bottom: f32, blocked: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut bands: Vec<(f32, f32)> = blocked
        .iter()
        .copied()
        .filter(|(band_top, band_bottom)| *band_bottom > top && *band_top < bottom)
        .collect();
    bands.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut out = Vec::new();
    let mut cursor = top;
    for (band_top, band_bottom) in bands {
        if band_top > cursor {
            out.push((cursor, band_top));
        }
        cursor = cursor.max(band_bottom);
    }
    if cursor < bottom {
        out.push((cursor, bottom));
    }
    out
}

/// Draw every row's dependency as one rail down the swatch column.
///
/// The second pass of the frame, after the cards, because a rail needs both
/// rects. Painted in ROW order, sources first, so a ready green goes UNDER a
/// pending amber on a shared span: the overlapping span then reads amber,
/// which is the honest answer.
///
/// Every swatch a rail crosses is repainted LAST, so the swatches sit on top
/// of the rails and read as beads threaded on them. Without that a rail to a
/// row two below would strike a line through the swatch of the row between.
///
/// A setup HEADER is different: it is not a bead, and a rail must not reach
/// it at all. A cross-setup rail therefore draws as two pieces on one
/// column, one down to the source setup's frame and one from the dependent
/// setup's frame, with the header band clear between them.
fn draw_connectors(
    ui: &mut egui::Ui,
    row_rects: &[(ToolpathId, RowGeometry, Vec<EdgeRow>)],
    header_bands: &[(f32, f32)],
    names: &HashMap<ToolpathId, String>,
    stock_notes: &HashMap<ToolpathId, String>,
    events: &mut Vec<AppEvent>,
) {
    // The card rects move while one is dragged, so a rail drawn now is
    // wrong as well as ugly. The insertion indicator owns the picture.
    if egui::DragAndDrop::has_payload_of_type::<ToolpathId>(ui.ctx()) {
        return;
    }
    let mut crossed: Vec<(egui::Rect, egui::Color32)> = Vec::new();

    for (row_id, target, row_edges) in row_rects {
        let Some(edge) = worst_edge(row_edges) else {
            continue;
        };
        let source = edge.source.and_then(|source| {
            row_rects
                .iter()
                .find(|(id, _, _)| *id == source)
                .map(|(_, geometry, _)| *geometry)
        });
        let path = connector_path(source, *target);
        let spec = edge_stroke(edge.state);
        let stroke = egui::Stroke::new(spec.width, spec.colour);

        // The rail's own span, and the pieces of it that are free to draw.
        let rail_top = path.points.first().map_or(path.tip.y, |point| point.y);
        let rail_foot = path.points.last().map_or(path.tip.y, |point| point.y);
        let pieces = rail_gaps(rail_top, rail_foot, header_bands);
        for (top, bottom) in &pieces {
            let piece = [
                egui::pos2(path.tip.x, *top),
                egui::pos2(path.tip.x, *bottom),
            ];
            match spec.dash {
                None => {
                    ui.painter().add(egui::Shape::line(piece.to_vec(), stroke));
                }
                Some(dash) => {
                    ui.painter()
                        .extend(egui::Shape::dashed_line(&piece, stroke, dash, dash));
                }
            }
        }
        // The arrowhead is always solid, whatever the rail does: it says
        // which row the dependency feeds, and a dashed arrow says that less
        // well without saying anything more.
        ui.painter().add(egui::Shape::convex_polygon(
            arrow_head(path.tip),
            spec.colour,
            egui::Stroke::NONE,
        ));
        if let Some(anchor) = path.stub {
            // The stub ends in an up glyph: the source is above, and it is
            // not in this list.
            ui.painter().text(
                anchor,
                egui::Align2::CENTER_BOTTOM,
                "\u{2191}",
                egui::FontId::proportional(tokens::SPACE_4),
                spec.colour,
            );
        }

        // The swatches standing in the rail. They keep their own clicks,
        // because a swatch is that row's drag grip, and they are repainted
        // on top of the rail at the end of the pass.
        let mut blocked: Vec<(f32, f32)> = row_rects
            .iter()
            .filter(|(id, geometry, _)| {
                *id != *row_id
                    && Some(*id) != edge.source
                    && geometry.swatch.bottom() > rail_top
                    && geometry.swatch.top() < rail_foot
                    && geometry.swatch.x_range().contains(path.tip.x)
            })
            .map(|(_, geometry, _)| {
                crossed.push((geometry.swatch, geometry.colour));
                (geometry.swatch.top(), geometry.swatch.bottom())
            })
            .collect();
        blocked.extend_from_slice(header_bands);

        let mut hover = edge_hover(
            edge.source
                .and_then(|id| names.get(&id))
                .map(String::as_str),
            edge.kind,
            edge.state,
            source.is_some(),
        );
        if edge.source.is_some() && source.is_none() {
            hover.push_str("\nIt is not in this list.");
        }
        if edge.kind == EdgeKind::Stock
            && let Some(note) = stock_notes.get(row_id)
        {
            hover.push('\n');
            hover.push_str(note);
        }
        // One hit strip per clear span. A crossed swatch keeps its own
        // clicks, because it is that row's drag grip.
        let half = target.swatch.width() / 2.0;
        for (index, (top, bottom)) in rail_gaps(rail_top, rail_foot, &blocked)
            .into_iter()
            .enumerate()
        {
            let hit = egui::Rect::from_x_y_ranges(
                (path.tip.x - half)..=(path.tip.x + half),
                top..=bottom,
            );
            let response = ui
                .interact(
                    hit,
                    egui::Id::new("tp_edge").with(row_id.raw()).with(index),
                    egui::Sense::click(),
                )
                .on_hover_text(hover.clone());
            if response.clicked()
                && let Some(source_id) = edge.source
                && source.is_some()
            {
                events.push(AppEvent::Ui(UiCommand::Select(Selection::Toolpath(
                    source_id,
                ))));
            }
        }
    }

    // Last, so the swatches read as beads on the rails rather than as
    // rectangles a line was drawn through.
    for (swatch, colour) in crossed {
        ui.painter()
            .rect_filled(swatch, egui::CornerRadius::from(tokens::RADIUS_SM), colour);
    }
}
