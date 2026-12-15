//! The row renderer that the viewport dock and the legend chip popovers
//! share (viewport redesign, MOCKUPS §10), the row state, and the compute
//! actions of a row.
//!
//! It is a **viewer, not an editor** (UX §6.6). Choosing a rest source or
//! setting a boundary offset stays in the properties panel; a row's compute
//! button runs the thing its reason names and nothing else.
//!
//! It **caches nothing**. Every flag is read from [`AppState`] each frame,
//! because the multi-tool planner writes `show_tier_preview` on its own and
//! the workspace switch rewrites a dozen flags behind its back (audit §5,
//! rule 2). Every home of a row calls the SAME setter,
//! [`registry::set_overlay`], so a second home is a second view of one
//! state, not a second writer.

use crate::state::AppState;
use crate::state::overlays::PendingShow;
use crate::state::toolpath::ToolpathId;
use crate::ui::AppEvent;
use crate::ui::components;
use crate::ui::tokens;
use crate::ui_command::{NoArgs, UiCommand};

use super::live::{self, JobLane, Live, Recovery};
use super::registry::{self, OverlayAction, OverlayRow, OverlaySurface};

/// The 3D view's floor, in points.
///
/// P6, 2026-09-08: `screenshot_gui` at the window's own 1400 x 900 came back
/// with **no 3D viewport at all** — the operation list and the inspector
/// filled the frame. The old docked Overlays column took a fixed width out
/// of whatever the two side panels had left, and `app.rs` then handed
/// `ui.available_size()` straight to `allocate_exact_size`, so once the side
/// panels had been dragged wide (egui remembers a resizable panel's width
/// across frames and windows, and does not shrink it when the window does)
/// the remainder went to zero and the viewport vanished silently. A viewport
/// that can reach zero width is a screenshot surface that can return a
/// picture of nothing.
///
/// The viewport redesign removed the docked column. The dock and the
/// legend float over the 3D view and take no width from it. The floor
/// stays: `app/viewport.rs` floors its own allocation at this width, and
/// the dock and the legend fit themselves inside a viewport this narrow.
pub const MIN_VIEWPORT_WIDTH: f32 = 320.0;

// ── the row state ──────────────────────────────────────────────────────────

/// The word the dock shows while a job runs. It matches the inspector's
/// `reach: computing…`.
pub const COMPUTING_WORD: &str = "computing\u{2026}";

/// The word the dock shows after a run failed.
pub const FAILED_WORD: &str = "failed";

/// How a registry row presents now. It is derived each frame from the flag,
/// the precondition and the live analysis state ([`super::live`]), and never
/// stored.
///
/// The plan names seven states, and each one is an arm here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowState {
    /// The row can draw, and its flag is off.
    Off,
    /// The row can draw, and its flag is on. This is the FLAG, not the
    /// rendered result; the legend rail reads the rendered result.
    Showing,
    /// The row cannot draw until the named work runs.
    NeedsCompute {
        reason: String,
        action: OverlayAction,
    },
    /// A job for the row's analysis runs now. `switchable` is `true` when
    /// the precondition lets the operator set the flag while it runs (the
    /// reach map: the scheduler follows the selection, not the flag).
    Computing { lane: JobLane, switchable: bool },
    /// The row cannot draw, and no button makes it drawable here.
    Blocked { reason: String },
    /// The row draws a result that is older than its inputs.
    Stale {
        note: String,
        recovery: Option<Recovery>,
    },
    /// The last run of the row's analysis ended in an error.
    Failed { message: String, recovery: Recovery },
}

impl RowState {
    /// Derive the state of `row` now.
    ///
    /// The live analysis state speaks first: a running job is Computing even
    /// when an old result could draw (inventory §2.3, item 1), and a failed
    /// run is Failed rather than a Blocked reason with the wrong words
    /// (item 2). A stale result needs a drawable row, so Stale follows a
    /// `Ready` precondition only.
    pub fn of(state: &AppState, row: &OverlayRow) -> Self {
        let precondition = row.precondition(state);
        match live::live(state, row) {
            Live::Computing(lane) => {
                return Self::Computing {
                    lane,
                    switchable: precondition.is_ready(),
                };
            }
            Live::Failed { message, recovery } => return Self::Failed { message, recovery },
            Live::Stale { note, recovery } if precondition.is_ready() => {
                return Self::Stale { note, recovery };
            }
            Live::Stale { .. } | Live::Idle => {}
        }
        match (precondition.reason(), precondition.compute()) {
            (None, _) => {
                if (row.get)(state) {
                    Self::Showing
                } else {
                    Self::Off
                }
            }
            (Some(reason), Some(action)) => Self::NeedsCompute {
                reason: reason.to_owned(),
                action,
            },
            (Some(reason), None) => Self::Blocked {
                reason: reason.to_owned(),
            },
        }
    }

    /// Can the operator switch the row now?
    pub fn is_ready(&self) -> bool {
        match self {
            Self::Off | Self::Showing | Self::Stale { .. } => true,
            Self::Computing { switchable, .. } => *switchable,
            Self::NeedsCompute { .. } | Self::Blocked { .. } | Self::Failed { .. } => false,
        }
    }

    /// Does the row draw its data now, from a current or a stale result?
    pub fn draws(&self) -> bool {
        matches!(self, Self::Showing | Self::Stale { .. })
    }

    /// The text that says why the row does not simply draw, when it does
    /// not.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Off | Self::Showing => None,
            Self::NeedsCompute { reason, .. } | Self::Blocked { reason } => Some(reason.as_str()),
            Self::Computing { .. } => Some(COMPUTING_WORD),
            Self::Stale { note, .. } => Some(note.as_str()),
            Self::Failed { message, .. } => Some(message.as_str()),
        }
    }

    /// The button that makes the row drawable, when one exists.
    pub fn action(&self) -> Option<OverlayAction> {
        match self {
            Self::NeedsCompute { action, .. } => Some(*action),
            Self::Off
            | Self::Showing
            | Self::Computing { .. }
            | Self::Blocked { .. }
            | Self::Stale { .. }
            | Self::Failed { .. } => None,
        }
    }

    /// The glyph that marks the state on a section button and in a hover.
    pub fn glyph(&self) -> &'static str {
        match self {
            Self::Off | Self::Showing => "",
            Self::NeedsCompute { .. } | Self::Blocked { .. } => tokens::GLYPH_UNKNOWN,
            Self::Computing { .. } => GLYPH_COMPUTING,
            Self::Stale { .. } => tokens::GLYPH_CAUTION,
            Self::Failed { .. } => tokens::GLYPH_DANGER,
        }
    }

    /// A stable name for the arm, for the sentries.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Showing => "showing",
            Self::NeedsCompute { .. } => "needs_compute",
            Self::Computing { .. } => "computing",
            Self::Blocked { .. } => "blocked",
            Self::Stale { .. } => "stale",
            Self::Failed { .. } => "failed",
        }
    }
}

/// The glyph of a running job (MOCKUPS §5). The row itself draws a spinner;
/// a section button, which holds text only, draws this glyph.
pub const GLYPH_COMPUTING: &str = "\u{25CC}";

// ── the shared row renderer ────────────────────────────────────────────────

/// The control of one row: a check with a label the caller chooses. Its
/// reason is in the hover, never a second line (Stage 6 P6). Every home of
/// a row (the dock, the legend popovers) draws it with this function, so
/// the setter is the same.
pub(crate) fn draw_control(
    ui: &mut egui::Ui,
    state: &mut AppState,
    row: &'static OverlayRow,
    label: &str,
) -> egui::Response {
    let ready = RowState::of(state, row).is_ready();
    let mut on = (row.get)(state);
    let hover = row_hover(state, row);
    let response = ui.add_enabled(ready, egui::Checkbox::new(&mut on, label));
    if response.changed() {
        registry::set_overlay(state, row, on);
    }
    // UI flow review Stage 0: the row records under the current scope by
    // its stable id (`dock.grid`, `dock.guides.datum`, `legend.moves.rapids`).
    crate::ui::automation::record_in(
        ui.ctx(),
        row.id,
        crate::ui::automation::WidgetKind::Button,
        &response,
        label,
        None,
    );
    // A disabled control gives its reason on hover too.
    response
        .on_hover_text(hover.clone())
        .on_disabled_hover_text(hover)
}

/// The hover of a row: its own text, then its reason when it is not
/// ready. Every home of the row shows this one text.
pub(crate) fn row_hover(state: &AppState, row: &OverlayRow) -> String {
    let row_state = RowState::of(state, row);
    match row_state.reason() {
        Some(reason) => format!("{}\n\n{} {reason}", row.hover, row_state.glyph()),
        None => row.hover.to_owned(),
    }
}

/// Run a recovery. Each arm is an intent: the scheduler or the controller
/// does the work, and the draw loop starts no compute.
pub fn run_recovery(state: &mut AppState, events: &mut Vec<AppEvent>, recovery: Recovery) {
    match recovery {
        // The same move as the stall recovery in
        // `AppController::process_reach_overlay`: forget the key, and the
        // next sweep submits again.
        Recovery::RetryReach => state.gui.reach_overlay.clear(),
        Recovery::Generate(id) => events.push(AppEvent::GenerateToolpath(id)),
        Recovery::RunCollisionCheck => events.push(AppEvent::RunCollisionCheck),
    }
}

/// The two outcomes of a compute button (PLAN, "Compute and Compute & show
/// have distinct outcomes").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeOutcome {
    /// Run the work. The flag stays as it is.
    ComputeOnly,
    /// Run the work, and show the row when its data lands, if the target
    /// and the preferred mode still match the request.
    ComputeAndShow,
}

/// Run the compute action of `row` when the row needs compute. Returns
/// `false`, and does nothing, for a row in any other state.
///
/// `Compute rest` opens its confirm here; the confirm's own buttons start
/// the work through [`compute_rest`].
pub fn request_compute(
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    row: &'static OverlayRow,
    outcome: ComputeOutcome,
) -> bool {
    let RowState::NeedsCompute { action, .. } = RowState::of(state, row) else {
        return false;
    };
    run_action(state, events, action, row, outcome);
    true
}

/// Run a row's compute affordance.
///
/// `row` is the row whose precondition offered `action`. With
/// [`ComputeOutcome::ComputeAndShow`], the row is switched on later by
/// [`settle_pending_show`], never here: switching it on at the click would
/// let the result take over the rendering whatever the operator did while
/// the work ran.
fn run_action(
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    action: OverlayAction,
    row: &'static registry::OverlayRow,
    outcome: ComputeOutcome,
) {
    match action {
        OverlayAction::RunCollisionCheck => events.push(AppEvent::RunCollisionCheck),
        OverlayAction::OpenPlanner => {
            events.push(AppEvent::Ui(UiCommand::OpenMultitoolPlanner(NoArgs)));
        }
        OverlayAction::GenerateAll => events.push(AppEvent::GenerateAll),
        OverlayAction::RecordGeneratorTrace => {
            events.push(AppEvent::SetGeneratorTraceCaptureAll(true));
            events.push(AppEvent::GenerateAll);
        }
        // W2 (G-STARTFROM): switching the heatmap on IS the demand for a
        // rest grid. The viewport redesign puts a confirm before the work,
        // because the regeneration can replace the simulation (MOCKUPS §4,
        // B2). The confirm's buttons call `compute_rest`.
        OverlayAction::EnableRestAnalysis => {
            if let Some(id) = live::selected_toolpath(state) {
                state.overlays.rest_confirm = Some(id);
            }
            return;
        }
    }
    if outcome == ComputeOutcome::ComputeAndShow && action.is_compute() {
        record_pending_show(state, row, live::selected_toolpath(state));
    }
}

/// Start the rest work for toolpath `id`: the outcome of the `Compute rest`
/// confirm.
///
/// The row does not apply the command itself. It calls the one door that
/// owns the stamp, the edited mark and the simulation invalidation, then
/// asks for the generation that fills the grid.
pub fn compute_rest(
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    id: ToolpathId,
    outcome: ComputeOutcome,
) {
    state.overlays.rest_confirm = None;
    crate::ui::properties::apply_auto_enable(state, id);
    events.push(AppEvent::GenerateToolpath(id));
    if outcome == ComputeOutcome::ComputeAndShow
        && let Some(row) = registry::row("rest_heatmap")
    {
        record_pending_show(state, row, Some(id));
    }
}

/// The preferred mode that a `Compute & show` request is tagged with: the
/// row that is on for the surface of `row`, or for a stacking row, the row
/// itself when it is on.
pub fn preferred_mode(state: &AppState, row: &OverlayRow) -> Option<&'static str> {
    if row.surface == OverlaySurface::None {
        return (row.get)(state).then_some(row.id);
    }
    registry::rows()
        .iter()
        .find(|peer| peer.surface == row.surface && (peer.get)(state))
        .map(|peer| peer.id)
}

fn record_pending_show(state: &mut AppState, row: &'static OverlayRow, target: Option<ToolpathId>) {
    state.overlays.pending_show = Some(PendingShow {
        row_id: row.id,
        target,
        workspace: state.workspace,
        preferred: preferred_mode(state, row),
        seen_computing: false,
    });
}

/// What [`settle_pending_show`] did this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowSettle {
    /// No request waits.
    NoRequest,
    /// The request waits for its data.
    Waiting,
    /// The data landed for the same target and mode; the row is on now.
    Applied,
    /// The request ended without a change: the target or the mode changed,
    /// the run failed, or it ended with no data.
    Dropped,
}

/// Apply the waiting `Compute & show` request when its data has landed.
///
/// This is the landing path. It runs once per frame before the dock draws,
/// and it reads live state only. The request applies only when the
/// selected toolpath, the workspace and the preferred mode all still match
/// the tags that the request carries. Otherwise the request ends and the
/// rendering stays as the operator left it: completion of async work never
/// takes over the rendering after the operator changed the selection or the
/// intent.
pub fn settle_pending_show(state: &mut AppState) -> ShowSettle {
    let Some(request) = state.overlays.pending_show.clone() else {
        return ShowSettle::NoRequest;
    };
    let Some(row) = registry::row(request.row_id) else {
        state.overlays.pending_show = None;
        return ShowSettle::Dropped;
    };
    if live::selected_toolpath(state) != request.target
        || state.workspace != request.workspace
        || preferred_mode(state, row) != request.preferred
    {
        state.overlays.pending_show = None;
        return ShowSettle::Dropped;
    }
    match RowState::of(state, row) {
        RowState::Off => {
            registry::set_overlay(state, row, true);
            state.overlays.pending_show = None;
            ShowSettle::Applied
        }
        RowState::Computing { .. } => {
            if let Some(pending) = state.overlays.pending_show.as_mut() {
                pending.seen_computing = true;
            }
            ShowSettle::Waiting
        }
        // A stale result is the OLD data. Wait for the new one.
        RowState::Stale { .. } => ShowSettle::Waiting,
        RowState::NeedsCompute { .. } | RowState::Blocked { .. } => {
            if request.seen_computing {
                // The work ran and left no data.
                state.overlays.pending_show = None;
                ShowSettle::Dropped
            } else {
                ShowSettle::Waiting
            }
        }
        RowState::Showing | RowState::Failed { .. } => {
            state.overlays.pending_show = None;
            ShowSettle::Dropped
        }
    }
}

// ── the Compute rest confirm ───────────────────────────────────────────────

/// The consequence line of the `Compute rest` confirm. It shows only when a
/// simulation exists.
///
/// `Command::AutoEnableRestAnalysis` never clears the simulation: the core
/// drops the toolpath's cached result only, so `Effects::simulation_cleared`
/// is always `false` for it. The generation that follows is a plan
/// (`handle_generate_toolpath`), and the GUI plan ends with
/// `PlanStep::SimulateAll`, which runs the simulation again when the plan
/// generated anything. The plan can also refuse to start (another plan
/// runs) or wait on the resolution question, so the word is "may".
pub const REST_CONFIRM_CONSEQUENCE: &str =
    "The generation then runs the simulation again, so the current simulation may be replaced.";

/// The body of the `Compute rest` confirm.
pub const REST_CONFIRM_BODY: &str =
    "This switches on rest analysis for this operation and regenerates it.";

/// The `Compute rest` confirm (MOCKUPS §4, B2). A no-op unless a row asked
/// for it. No work starts until the operator picks `Compute` or
/// `Compute & show`.
pub fn draw_rest_confirm(ctx: &egui::Context, state: &mut AppState, events: &mut Vec<AppEvent>) {
    let Some(id) = state.overlays.rest_confirm else {
        return;
    };
    let name = state
        .session()
        .find_toolpath_config_by_id(id)
        .map(|(_, tc)| tc.name.clone())
        .unwrap_or_default();
    let title = format!("Compute rest for {} {name}", live::toolpath_tag(state, id));
    let simulation_exists = state.simulation.has_results();
    let mut choice: Option<Option<ComputeOutcome>> = None;
    let response = egui::Modal::new(egui::Id::new("compute_rest_confirm")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.heading(title.as_str());
        ui.add_space(tokens::SPACE_3);
        ui.label(REST_CONFIRM_BODY);
        if simulation_exists {
            ui.label(
                egui::RichText::new(format!(
                    "{} {REST_CONFIRM_CONSEQUENCE}",
                    tokens::GLYPH_CAUTION
                ))
                .color(tokens::CAUTION),
            );
        }
        ui.add_space(tokens::SPACE_4);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(components::Button::primary("Compute"))
                .on_hover_text("Compute the rest grid. The Rest colour stays off.")
                .clicked()
            {
                choice = Some(Some(ComputeOutcome::ComputeOnly));
            }
            if ui
                .add(components::Button::new("Compute & show"))
                .on_hover_text(
                    "Compute the rest grid, then show it if this operation is still selected and the model colour has not changed.",
                )
                .clicked()
            {
                choice = Some(Some(ComputeOutcome::ComputeAndShow));
            }
            if ui.add(components::Button::new("Cancel")).clicked() {
                choice = Some(None);
            }
        });
    });
    crate::ui::automation::modal(ctx, "compute_rest_confirm", &response.response);
    match choice {
        Some(Some(outcome)) => compute_rest(state, events, id, outcome),
        Some(None) => state.overlays.rest_confirm = None,
        None if response.should_close() => state.overlays.rest_confirm = None,
        None => {}
    }
}

/// The width of the opacity slider of the dock: a short slider beside its
/// parent check, with no row of its own (Stage 6 ruling L10).
pub const STOCK_OPACITY_SLIDER_WIDTH: f32 = 2.0 * tokens::SPACE_7;

/// The simulated stock's opacity, a slider rather than a registry row —
/// named as the one gap against the audit's KEEP set. The dock draws it
/// beside `Simulated stock`, in the same line (Stage 6 ruling L10). It
/// records as `stock_opacity`; the hover gives the value.
pub(crate) fn draw_stock_opacity(ui: &mut egui::Ui, state: &mut AppState) {
    let enabled = state.viewport.show_sim_stock && state.simulation.has_results();
    let hover = format!(
        "Opacity {:.0} %. Affects the simulated stock only \u{2014} the solid stock block and the height planes are pinned at 0.15.",
        state.simulation.stock_opacity * 100.0
    );
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = STOCK_OPACITY_SLIDER_WIDTH;
            ui.add_enabled(
                enabled,
                egui::Slider::new(&mut state.simulation.stock_opacity, 0.0..=1.0).show_value(false),
            )
        })
        .inner;
    crate::ui::automation::record_in(
        ui.ctx(),
        "stock_opacity",
        crate::ui::automation::WidgetKind::Field,
        &response,
        "Opacity",
        None,
    );
    response
        .on_hover_text(hover.as_str())
        .on_disabled_hover_text(hover.as_str());
}

/// The model look (FOLLOW_UPS §1): one segmented control of three short
/// words, after the "Look" label of the dock. It writes through
/// `registry::set_display_mode`, the write `set_ui_view display_mode`
/// makes too. While the look cannot change, the control is disabled and
/// its hover gives the reason.
pub(crate) fn draw_display_mode(ui: &mut egui::Ui, state: &mut AppState) {
    use rs_cam_core::settings::DisplayMode;
    let refusal = registry::display_mode_refusal(state);
    let current = state.viewport.display_mode;
    let mut chosen = None;
    // The buttons go straight into the caller's layout, so a wrapping bar
    // can wrap between them; a caller that wants one strip wraps the call
    // in `ui.horizontal`.
    for (mode, word, hover) in [
        (
            DisplayMode::Wireframe,
            "Wireframe",
            "No face fill: the triangle edges of every model.",
        ),
        (DisplayMode::Shaded, "Shaded", "The faces with no edges."),
        (
            DisplayMode::ShadedWithEdges,
            "Edges",
            "The faces and the STEP face edges.",
        ),
    ] {
        let selected = current == mode;
        let disabled_hover = match refusal {
            Some(reason) => format!("{hover}\n\n{} {reason}", tokens::GLYPH_UNKNOWN),
            None => hover.to_owned(),
        };
        let response = ui.add_enabled(refusal.is_none(), egui::Button::selectable(selected, word));
        crate::ui::automation::record_in(
            ui.ctx(),
            &format!("display_mode.{}", crate::ui::automation::slug(word)),
            crate::ui::automation::WidgetKind::Segmented,
            &response,
            word,
            None,
        );
        let response = response
            .on_hover_text(hover)
            .on_disabled_hover_text(disabled_hover);
        if response.clicked() && !selected {
            chosen = Some(mode);
        }
    }
    if let Some(mode) = chosen {
        let _ = registry::set_display_mode(state, mode);
    }
}

/// The dock's Stock control (DOCK_DECLUTTER, answer 2): one segmented
/// control, Off · Box · Solid, over the `stock_box` and `stock_solid` rows.
/// It writes through `registry::set_stock_display`. A choice its row cannot
/// draw is disabled, and its hover gives the row's own text and reason.
pub(crate) fn draw_stock_display(ui: &mut egui::Ui, state: &mut AppState) {
    use crate::state::overlays::StockDisplay;
    let current = registry::stock_display(state);
    let mut chosen = None;
    // Straight into the caller's layout, as `draw_display_mode`.
    {
        for (mode, word, row_id) in [
            (StockDisplay::Off, "Off", None),
            (StockDisplay::Box, "Box", Some("stock_box")),
            (StockDisplay::Solid, "Solid", Some("stock_solid")),
        ] {
            let refusal = registry::stock_display_refusal(state, mode);
            let hover = match row_id.and_then(registry::row) {
                Some(row) => match &refusal {
                    Some(reason) => format!("{}\n\n{} {reason}", row.hover, tokens::GLYPH_UNKNOWN),
                    None => row.hover.to_owned(),
                },
                None => "No stock drawn.".to_owned(),
            };
            let selected = current == mode;
            let response = ui.add_enabled(
                refusal.is_none() || selected,
                egui::Button::selectable(selected, word),
            );
            crate::ui::automation::record_in(
                ui.ctx(),
                &format!("stock_display.{}", crate::ui::automation::slug(word)),
                crate::ui::automation::WidgetKind::Segmented,
                &response,
                word,
                None,
            );
            let response = response
                .on_hover_text(hover.clone())
                .on_disabled_hover_text(hover);
            if response.clicked() && !selected {
                chosen = Some(mode);
            }
        }
    }
    if let Some(mode) = chosen {
        let _ = registry::set_stock_display(state, mode);
    }
}

/// The offer of one colour choice over the rows `rows` (id, word) of one
/// surface: each row that can apply here and draw now, plus the row in
/// force; the hover names the reason of each row it leaves out. `None`
/// when no row of the set is on.
struct ColourOffer<'a> {
    rows: Vec<(&'static OverlayRow, &'a str)>,
    current: usize,
    options: Vec<(usize, &'a str)>,
    hover: String,
}

fn colour_offer<'a>(
    state: &AppState,
    head_hover: &str,
    rows: &[(&str, &'a str)],
) -> Option<ColourOffer<'a>> {
    let rows: Vec<(&'static OverlayRow, &'a str)> = rows
        .iter()
        .filter_map(|(id, word)| registry::row(id).map(|row| (row, *word)))
        .filter(|(row, _)| row.listed_in(state.workspace))
        .collect();
    let current = rows.iter().position(|(row, _)| (row.get)(state))?;
    let mut options: Vec<(usize, &'a str)> = Vec::new();
    let mut hover = vec![head_hover.to_owned()];
    for (index, (row, word)) in rows.iter().enumerate() {
        match row.precondition(state).reason() {
            Some(reason) if index != current => hover.push(format!("{word}: {reason}")),
            Some(_) | None => options.push((index, *word)),
        }
    }
    Some(ColourOffer {
        rows,
        current,
        options,
        hover: hover.join("\n"),
    })
}

/// One colour choice over the rows `rows` (id, word) of one surface: the
/// move colour of the legend popover. It draws nothing when no row of the
/// set is on. The ids are `<slug(label)>.<slug(word)>`.
pub(crate) fn colour_choice(
    ui: &mut egui::Ui,
    state: &mut AppState,
    label: &str,
    id_salt: &str,
    head_hover: &str,
    rows: &[(&str, &str)],
) {
    let Some(offer) = colour_offer(state, head_hover, rows) else {
        return;
    };
    let mut value = offer.current;
    let prop = components::PropRow::new(label).hover(Some(&offer.hover));
    if components::choice::pick(ui, prop, id_salt, &mut value, &offer.options)
        && let Some((row, _)) = offer.rows.get(value)
    {
        registry::set_overlay(state, row, true);
    }
}

/// The same colour choice in one line of a wrapping bar: the caption, then
/// one segment per offered word, straight into the caller's layout, as
/// [`draw_stock_display`]. The dock simulation block draws it (Stage 6
/// ruling L10), so the block stays one line. The choice records as `id`
/// and each word as `<id>.<slug(word)>`, the ids of `colour_choice`.
pub(crate) fn colour_segments(
    ui: &mut egui::Ui,
    state: &mut AppState,
    caption: &str,
    id: &str,
    head_hover: &str,
    rows: &[(&str, &str)],
) {
    let Some(offer) = colour_offer(state, head_hover, rows) else {
        return;
    };
    let head = ui
        .label(components::text::caption(caption))
        .on_hover_text(offer.hover.as_str());
    crate::ui::automation::record_in(
        ui.ctx(),
        id,
        crate::ui::automation::WidgetKind::Segmented,
        &head,
        caption,
        None,
    );
    let mut chosen = None;
    for (index, word) in &offer.options {
        let selected = *index == offer.current;
        let response = ui.add(egui::Button::selectable(selected, *word));
        crate::ui::automation::record_in(
            ui.ctx(),
            &format!("{id}.{}", crate::ui::automation::slug(word)),
            crate::ui::automation::WidgetKind::Segmented,
            &response,
            word,
            None,
        );
        if response.on_hover_text(offer.hover.as_str()).clicked() && !selected {
            chosen = Some(*index);
        }
    }
    if let Some((row, _)) = chosen.and_then(|index| offer.rows.get(index)) {
        registry::set_overlay(state, row, true);
    }
}
