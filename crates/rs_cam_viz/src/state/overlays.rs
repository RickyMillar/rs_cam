//! State for the viewport dock and the legend.
//!
//! The dock and the legend hold no copy of any overlay flag. They read
//! every flag from [`crate::state::AppState`] each frame and cache nothing,
//! because the planner and the workspace switch write those flags behind
//! their backs (audit §5, rule 2). What lives here is the shape of the two
//! surfaces plus the per-workspace default bookkeeping.

use std::collections::BTreeSet;

use super::Workspace;
use super::toolpath::ToolpathId;

/// Which models the viewport draws (geometry selection P4.D): the eye of
/// each model row in the Setup rail, and MCP `set_ui_view`
/// `model_visibility`. A model is visible until the operator hides it.
///
/// It is the operator's view choice for this window, as
/// [`OverlayPanelState::legend_collapsed`] is: no project file and no setup
/// sheet reads it. A hidden model draws no mesh and no drawing; the
/// project, generation and the simulation do not change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelVisibility {
    /// The ids of the hidden models.
    hidden: BTreeSet<rs_cam_core::ids::ModelId>,
}

impl ModelVisibility {
    /// True when the viewport draws the model `model_id`.
    pub fn is_visible(&self, model_id: rs_cam_core::ids::ModelId) -> bool {
        !self.hidden.contains(&model_id)
    }

    /// Show or hide the model `model_id`. Returns true when the value
    /// changed, so the caller asks for an upload on a change only.
    pub fn set_visible(&mut self, model_id: rs_cam_core::ids::ModelId, visible: bool) -> bool {
        if visible {
            self.hidden.remove(&model_id)
        } else {
            self.hidden.insert(model_id)
        }
    }
}

/// One section of the viewport options (viewport redesign, MOCKUPS §1).
///
/// Three sections in a fixed order. The registry groups the rows by
/// section (DOCK_DECLUTTER, 2026-10-29). R6
/// (2026-10-30) removed the Inspect section: its rows went to the object
/// groups of Scene and to Paths. This type lives in `state` so that
/// `state` does not depend on `ui`; the section of each registry row is
/// `crate::ui::overlays::registry::dock_section`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DockSection {
    /// The view cube row (R5b: the cube itself turns the view).
    View,
    /// The object groups (model, stock, tool, obstacles, pins) and the
    /// single scene rows.
    Scene,
    /// Draw scope, move colour, spans, entries and the generator steps.
    Paths,
}

impl DockSection {
    /// Every section, in registry order.
    pub const ALL: [Self; 3] = [Self::View, Self::Scene, Self::Paths];

    /// The section button text, without a suffix.
    pub fn label(self) -> &'static str {
        match self {
            Self::View => "View",
            Self::Scene => "Scene",
            Self::Paths => "Paths",
        }
    }
}

/// The stock look of the dock's Stock control (DOCK_DECLUTTER, operator
/// answer 2): one three-way choice over the `stock_box` and `stock_solid`
/// rows. The write is `registry::set_stock_display`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockDisplay {
    /// Neither row draws.
    Off,
    /// The stock wireframe box (`stock_box`).
    Box,
    /// The opaque stock block (`stock_solid`).
    Solid,
}

/// A `Compute & show` request that waits for its data (viewport redesign,
/// PLAN "Interaction and availability model").
///
/// The request carries the target and the preferred mode as they were when
/// the operator clicked. When the data lands, the dock applies the request
/// only if both still match. So a late result can never take over the
/// rendering after the operator changed the selection or the mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingShow {
    /// The registry id of the row to switch on.
    pub row_id: &'static str,
    /// The selected toolpath when the operator clicked.
    pub target: Option<ToolpathId>,
    /// The workspace when the operator clicked.
    pub workspace: Workspace,
    /// The row that was on for the same surface when the operator clicked.
    /// For a row without an exclusive surface, the row itself when it was
    /// on. `None` means that nothing was on.
    pub preferred: Option<&'static str>,
    /// `true` after the dock saw the work run. A row that is back to
    /// Needs compute after that point had no result, and the request
    /// ends.
    pub seen_computing: bool,
}

/// The state of the viewport dock and the legend.
pub struct OverlayPanelState {
    /// The workspace whose defaults are currently applied, and the values
    /// they displaced.
    ///
    /// This generalises the ad-hoc three-flag save/restore that
    /// `UiCommand::SwitchWorkspace` carried before P6 (audit §3.4 asked for
    /// exactly that: generalise the existing mechanism, do not add a second
    /// one beside it). Entering a workspace restores whatever the previous
    /// workspace displaced, then saves and overwrites only the flags that
    /// workspace names a default for.
    pub defaults_applied_for: Option<Workspace>,
    /// `(registry id, value before the default was applied)`.
    pub displaced: Vec<(&'static str, bool)>,
    /// Per workspace, the `(registry id, value)` pairs that the operator
    /// held different from the default of that workspace when the
    /// operator left it (lead ruling L11). The entry to that workspace
    /// applies them after its defaults, so a hidden row stays hidden on a
    /// round trip. One entry per workspace; an exit replaces it. It has
    /// the life of `displaced`.
    pub kept: Vec<(Workspace, Vec<(&'static str, bool)>)>,
    /// The toolpath whose `Compute rest` confirm is open. The confirm
    /// states the consequence before any work starts (MOCKUPS §4, B2).
    pub rest_confirm: Option<ToolpathId>,
    /// The one `Compute & show` request that waits for its data.
    pub pending_show: Option<PendingShow>,
    /// `true` while the viewport legend is folded to one `Legend (n)` chip.
    /// It is the operator's view choice for this window: no project file,
    /// setup sheet or MCP reply reads it.
    pub legend_collapsed: bool,
    /// The key of the legend chip whose popover is open (Stage 6 P4), or
    /// `"folded"` for the list of the chips that do not fit the one line.
    /// One popover at a time. A view choice of this window, as
    /// `legend_collapsed` is.
    pub legend_open: Option<&'static str>,
    /// The models the viewport draws (geometry selection P4.D).
    pub model_visibility: ModelVisibility,
}

impl OverlayPanelState {
    pub fn new() -> Self {
        Self {
            defaults_applied_for: None,
            displaced: Vec::new(),
            kept: Vec::new(),
            rest_confirm: None,
            pending_show: None,
            legend_collapsed: false,
            legend_open: None,
            model_visibility: ModelVisibility::default(),
        }
    }

    /// A click on the legend chip `key`: open its popover, or close it when
    /// it is open. One popover shows at a time.
    pub fn toggle_legend(&mut self, key: &'static str) {
        self.legend_open = if self.legend_open == Some(key) {
            None
        } else {
            Some(key)
        };
    }

    /// Is a surface open that takes `Escape` before any other handler?
    ///
    /// The `Compute rest` confirm and a legend popover take it even when a
    /// widget has focus.
    pub fn takes_escape_first(&self) -> bool {
        self.rest_confirm.is_some() || self.legend_open.is_some()
    }

    /// Escape closes the `Compute rest` confirm first, then the open legend
    /// popover. Returns `true` when it closed something, so the caller
    /// consumes the key. With nothing open, the key keeps the meaning that
    /// the workspace gives it.
    pub fn close_one_for_escape(&mut self) -> bool {
        if self.rest_confirm.is_some() {
            self.rest_confirm = None;
            true
        } else if self.legend_open.is_some() {
            self.legend_open = None;
            true
        } else {
            false
        }
    }
}

impl Default for OverlayPanelState {
    fn default() -> Self {
        Self::new()
    }
}
