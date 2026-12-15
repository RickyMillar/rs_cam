//! GUI fix plan Stage 6 P3: the map row of the inspector.
//!
//! A map is a registry overlay row that colours the model or marks it
//! (`reach_map`, `rest_heatmap`, `area_regions`, `tier_map`, `pin_ghost`).
//! Its home is ONE `PropRow` beside the setting that makes it: the label
//! is the map name, the value is the reading or the state word, and the
//! row has ONE action. The action by [`RowState`]:
//!
//! - `Off`: "Show". `Showing` and `Stale`: "Hide". Both are one word, so
//!   the reading keeps its width ("Unreachable 9 %" does not truncate).
//! - `NeedsCompute`: the compute action of the row ("Compute…",
//!   "Generate", "Plan…"), never a greyed "Show".
//! - `Failed`: "Retry" (`panel::run_recovery`).
//! - `Computing` and `Blocked`: no action. The reason is the hover.
//!
//! The draw only reads. It records the click in [`MapView`], and the
//! caller applies it after the frame with [`MapView::apply`]: a switch
//! goes through `registry::set_overlay` or `registry::toggle_overlay`, the
//! one write path.
//!
//! Automation ids: the field records as `<scope>.<label slug>` (the kit
//! `PropRow`), and the action as `<scope>.<row id>.show_on_model`.

use crate::state::AppState;
use crate::ui::AppEvent;
use crate::ui::automation::{self, WidgetKind};
use crate::ui::components::{PropRow, PropRowResponse, Role};
use crate::ui::overlays::panel::{self, ComputeOutcome, RowState};
use crate::ui::overlays::registry::{self, OverlayAction};

/// The local automation id of the action of a map row, under the row id.
pub const ACTION_ID: &str = "show_on_model";

/// The action label that shows a map that can draw now.
pub const SHOW: &str = "Show";

/// The action label that hides a map that draws now.
pub const HIDE: &str = "Hide";

/// The action label of a failed map.
pub const RETRY: &str = "Retry";

/// One map row as the inspector reads it this frame, and the click of its
/// action. The state is derived each frame ([`RowState::of`]); the view
/// is never stored.
#[derive(Debug, Clone)]
pub struct MapView {
    id: &'static str,
    state: RowState,
    clicked: bool,
}

impl MapView {
    /// The map row `id` now, or `None` when the registry has no such row
    /// or the row is not listed in the workspace (a map row never shows
    /// where its map cannot draw).
    pub fn of(state: &AppState, id: &'static str) -> Option<Self> {
        let row = registry::row(id)?;
        row.listed_in(state.workspace).then(|| Self {
            id: row.id,
            state: RowState::of(state, row),
            clicked: false,
        })
    }

    /// The registry row id.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// The row state this frame.
    pub fn state(&self) -> &RowState {
        &self.state
    }

    /// The operator clicked the action this frame.
    pub fn clicked(&self) -> bool {
        self.clicked
    }

    /// The label of the ONE action, or `None` when the row has no action.
    pub fn action(&self) -> Option<&'static str> {
        match &self.state {
            RowState::Off => Some(SHOW),
            RowState::Showing | RowState::Stale { .. } => Some(HIDE),
            RowState::NeedsCompute { action, .. } => Some(compute_label(*action)),
            RowState::Failed { .. } => Some(RETRY),
            RowState::Computing { .. } | RowState::Blocked { .. } => None,
        }
    }

    /// The state word of the row: the value when the caller has no
    /// reading of its own.
    pub fn state_text(&self) -> &'static str {
        match &self.state {
            RowState::Off => "off",
            RowState::Showing => "shown",
            RowState::Stale { .. } => "shown, stale",
            // "no map", not "not computed": beside the compute action the
            // longer word truncates at 340 pt (`no_field_text_truncates_at_340_w3g`).
            RowState::NeedsCompute { .. } => "no map",
            RowState::Computing { .. } => panel::COMPUTING_WORD,
            RowState::Blocked { .. } => "not drawn",
            RowState::Failed { .. } => panel::FAILED_WORD,
        }
    }

    /// The row with its state and its ONE action: a stale or failed map
    /// draws the Caution line.
    pub fn dress<'a>(&self, row: PropRow<'a>) -> PropRow<'a> {
        let row = match &self.state {
            RowState::Failed { .. } | RowState::Stale { .. } => row.state(Some(Role::Caution)),
            RowState::Off
            | RowState::Showing
            | RowState::NeedsCompute { .. }
            | RowState::Computing { .. }
            | RowState::Blocked { .. } => row,
        };
        match self.action() {
            Some(label) => row.action(label),
            None => row,
        }
    }

    /// The value text: the caller's reading, or the state word of a
    /// computing or failed map.
    pub fn value<'a>(&self, reading: &'a str) -> &'a str {
        match &self.state {
            RowState::Computing { .. } | RowState::Failed { .. } => self.state_text(),
            RowState::Off
            | RowState::Showing
            | RowState::Stale { .. }
            | RowState::NeedsCompute { .. }
            | RowState::Blocked { .. } => reading,
        }
    }

    /// After the draw: the reason on the hover (never a second line), the
    /// automation record of the action under one id whatever its label,
    /// and the click.
    pub fn finish(&mut self, ui: &egui::Ui, out: PropRowResponse<egui::Response>) {
        let PropRowResponse {
            inner,
            action_clicked,
            response,
            rects,
            ..
        } = out;
        if let Some(reason) = self.state.reason() {
            let _ = inner.on_hover_text(reason);
            let _ = response.on_hover_text(reason);
        }
        if let (Some(label), Some(rect)) = (self.action(), rects.action) {
            // The kit button of the action records nothing itself.
            let action = ui.interact(
                rect,
                ui.id().with(("map_row_action", self.id)),
                egui::Sense::hover(),
            );
            let _scope = automation::Scope::child(ui.ctx(), self.id);
            automation::record_in(
                ui.ctx(),
                ACTION_ID,
                WidgetKind::Button,
                &action,
                label,
                None,
            );
        }
        self.clicked |= action_clicked;
    }

    /// Apply the click after the frame. A switch goes through the
    /// registry; a compute action runs `panel::request_compute`, which
    /// shows the map when its data lands; a failed map runs its recovery.
    pub fn apply(&self, state: &mut AppState, events: &mut Vec<AppEvent>) {
        if !self.clicked {
            return;
        }
        let Some(row) = registry::row(self.id) else {
            return;
        };
        match &self.state {
            RowState::Off => registry::set_overlay(state, row, true),
            RowState::Showing | RowState::Stale { .. } => registry::set_overlay(state, row, false),
            RowState::NeedsCompute { .. } => {
                let _ = panel::request_compute(state, events, row, ComputeOutcome::ComputeAndShow);
            }
            RowState::Failed { recovery, .. } => panel::run_recovery(state, events, *recovery),
            RowState::Computing { .. } | RowState::Blocked { .. } => {}
        }
    }
}

/// Draw one map row: the caller's `PropRow` (its label, hover and
/// detail), dressed by the view, with `reading` as the value.
pub fn draw_map_row(ui: &mut egui::Ui, view: &mut MapView, row: PropRow<'_>, reading: &str) {
    let out = view.dress(row).show_read_only(ui, view.value(reading));
    view.finish(ui, out);
}

/// The label of a compute action on a map row. The row offers the work
/// that makes the map; the confirm or the window that follows owns the
/// rest.
fn compute_label(action: OverlayAction) -> &'static str {
    match action {
        // "Compute…", not "Compute rest…": the row label "Rest" names the
        // map, and the longer label pushes the value past its clip in the
        // 240-point rail (`the_inspector_text_is_bounded_ic1`).
        OverlayAction::EnableRestAnalysis => "Compute\u{2026}",
        OverlayAction::GenerateAll => "Generate",
        OverlayAction::OpenPlanner
        | OverlayAction::RunCollisionCheck
        | OverlayAction::RecordGeneratorTrace => action.label(),
    }
}

/// The map rows of the toolpath inspector: Reach on the Geometry tab,
/// Rest and Regions on the Passes tab. The tab decides whether its op
/// kind shows the row; a `None` row is not listed in the workspace.
#[derive(Debug, Clone, Default)]
pub struct ToolpathMaps {
    /// `reach_map`.
    pub reach: Option<MapView>,
    /// `rest_heatmap`.
    pub rest: Option<MapView>,
    /// `area_regions`.
    pub area: Option<MapView>,
}

impl ToolpathMaps {
    /// The three map rows now.
    pub fn of(state: &AppState) -> Self {
        Self {
            reach: MapView::of(state, "reach_map"),
            rest: MapView::of(state, "rest_heatmap"),
            area: MapView::of(state, "area_regions"),
        }
    }

    /// Apply the click of each row after the frame.
    pub fn apply(&self, state: &mut AppState, events: &mut Vec<AppEvent>) {
        for view in [&self.reach, &self.rest, &self.area].into_iter().flatten() {
            view.apply(state, events);
        }
    }
}
