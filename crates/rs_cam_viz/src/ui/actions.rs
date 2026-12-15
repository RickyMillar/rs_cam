//! The one action table of the app (GUI fix plan Stage 3, P2).
//!
//! [`ACTIONS`] holds each command that a menu or a key reaches: its menu,
//! its label, its keys and the scope of its keys. The menu bar draws each
//! menu from this table ([`menu_items`]), a row menu takes an item from it
//! ([`row_item`]), and the key dispatch reads it ([`dispatch_keys`]). One
//! predicate ([`enabled`]) and one door ([`event`]) serve all three, so a
//! menu item and its key cannot disagree.
//!
//! The keys (Stage 3 P5): `menu_bar::draw` dispatches the
//! [`KeyScope::Global`] rows. `app/input.rs` calls
//! [`dispatch_workspace_keys`] for the other scopes of the workspace
//! ([`workspace_scopes`]). Two key readers stay outside the dispatch:
//! the pick mode keys (`app/input.rs` reads the keys of the
//! [`KeyScope::PickMode`] rows) and F12 ([`ActionId::Screenshot`], read in
//! `app.rs`). Escape closes one surface and never changes the workspace
//! (R5); each surface owns its own Escape.

use std::borrow::Cow;

use egui::{Key, KeyboardShortcut, Modifiers};

use super::AppEvent;
use super::automation::{self, Recorded, WidgetKind};
use super::components::row_menu;
use super::overlays::panel::RowState;
use super::overlays::registry::{self, DockGroup};
use crate::render::camera::ViewPreset;
use crate::state::job::SetupId;
use crate::state::overlays::StockDisplay;
use crate::state::selection::Selection;
use crate::state::toolpath::ToolpathId;
use crate::state::{AppState, Workspace};
use crate::ui_command::{NoArgs, UiCommand};

/// One action of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionId {
    NewProject,
    OpenProject,
    OpenRecent,
    SaveProject,
    SaveProjectAs,
    Import,
    Export,
    /// The "Direct export (skip wizard)" submenu ([`MenuId::DirectExport`]).
    DirectExport,
    ExportAll,
    ExportCombined,
    /// One item for each setup of the project ([`Target::Setup`]).
    ExportSetup,
    ExportSetupSheet,
    ExportSvgPreview,
    Preferences,
    Quit,
    Undo,
    Redo,
    Delete,
    /// The add menu of the setup of the selection.
    AddToolpath,
    Generate,
    GenerateAll,
    Duplicate,
    ToggleEnabled,
    PlanMultiTool,
    ToolLibrary,
    Workspace(Workspace),
    RunSimulation,
    ResetSimulation,
    CheckHolderClearance,
    PlayPause,
    StepBack,
    StepForward,
    JumpToStart,
    JumpToEnd,
    Slower,
    Faster,
    ResetView,
    FitSelection,
    Preset(ViewPreset),
    ShowAllToolpaths,
    ToggleSelectedVisibility,
    /// An overlay of the registry, by its registry id.
    Overlay(&'static str),
    /// The View ▸ Display submenu: one submenu per `DockGroup`, one
    /// [`ActionId::Overlay`] item per registry row that the workspace
    /// lists ([`display_items`]).
    OverlayRows,
    NextModelColour,
    NextStockColour,
    ShowShortcuts,
    /// Space in an authoring workspace: open Simulation.
    GoToSimulation,
    /// F12: save a screenshot. `app.rs` reads the key; the row has no
    /// event.
    Screenshot,
    /// Pick mode: Escape cancels the box, else ends the mode
    /// (`app/input.rs` sends the event).
    PickEnd,
    /// Pick mode: Tab steps the candidates (`app/input.rs`).
    PickCycle,
    /// Pick mode: Ctrl+A selects every item of the chip kinds
    /// (`app/input.rs`).
    PickSelectAll,
}

/// The menu that shows a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuId {
    File,
    /// The "Direct export (skip wizard)" submenu of File.
    DirectExport,
    Edit,
    Toolpath,
    Tools,
    Workspace,
    Simulation,
    View,
    Help,
    /// A key only: no menu shows the row.
    None,
}

/// Where a key of a row acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyScope {
    /// Every workspace.
    Global,
    /// The Setup, Toolpaths and Readiness workspaces.
    Authoring,
    /// Each workspace that draws the viewport.
    Viewport,
    /// The Simulation workspace.
    Simulation,
    /// The viewport pick mode.
    PickMode,
}

/// What an action acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The focus of the app (the menu bar and the keys).
    Selection,
    /// One toolpath (a row menu).
    Toolpath(ToolpathId),
    /// One setup (the setup items of the direct export).
    Setup(SetupId),
}

/// A view action that writes view state and has no `UiCommand` row.
/// The controller applies it with [`apply_view_action`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewAction {
    /// Switch an overlay of the registry, by its registry id.
    ToggleOverlay(&'static str),
    /// Set the stock look (`registry::set_stock_display`, the one write of
    /// the two stock rows). The stock eye of the Setup rail sends it.
    SetStockDisplay(StockDisplay),
    /// Step the model colour source (`registry::COMMA_SURFACE`).
    NextModelColour,
    /// Step the stock colour source (`registry::PERIOD_SURFACE`).
    NextStockColour,
    /// Halve the playback speed.
    Slower,
    /// Double the playback speed.
    Faster,
}

/// The factor of one Slower or Faster step. Value from the `[` and `]`
/// arms of `handle_simulation_shortcuts` in `app/input.rs` at commit
/// `d2b86e0fb`; Stage 3 P5 deleted the arms and these rows replace them.
pub const PLAYBACK_SPEED_STEP: f32 = 2.0;
/// The lowest playback speed. Value from the `[` arm (see
/// [`PLAYBACK_SPEED_STEP`]).
pub const PLAYBACK_SPEED_MIN: f32 = 10.0;
/// The highest playback speed. Value from the `]` arm (see
/// [`PLAYBACK_SPEED_STEP`]).
pub const PLAYBACK_SPEED_MAX: f32 = 50000.0;

/// One row of the table.
#[derive(Debug, Clone, Copy)]
pub struct ActionRow {
    pub id: ActionId,
    pub menu: MenuId,
    /// The label. A workspace row and an overlay row read the label of
    /// their owner; see [`ActionRow::label`].
    text: &'static str,
    /// The keys. The first key is the shortcut text of the menu item.
    pub keys: &'static [KeyboardShortcut],
    pub scope: KeyScope,
    /// The menu draws a separator before the row.
    pub separator: bool,
    /// The hover text of an enabled item.
    pub hover: Option<&'static str>,
}

impl ActionRow {
    const fn new(
        id: ActionId,
        menu: MenuId,
        text: &'static str,
        keys: &'static [KeyboardShortcut],
        scope: KeyScope,
    ) -> Self {
        Self {
            id,
            menu,
            text,
            keys,
            scope,
            separator: false,
            hover: None,
        }
    }

    const fn after_separator(mut self) -> Self {
        self.separator = true;
        self
    }

    const fn with_hover(mut self, hover: &'static str) -> Self {
        self.hover = Some(hover);
        self
    }

    /// The label of the row. A workspace row reads `Workspace::label`; an
    /// overlay row reads the label of its registry row.
    #[must_use]
    pub fn label(&self) -> &'static str {
        if let ActionId::Workspace(workspace) = self.id {
            return workspace.label();
        }
        if let ActionId::Overlay(id) = self.id
            && let Some(row) = registry::row(id)
        {
            return row.label;
        }
        self.text
    }
}

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const COMMAND: Modifiers = Modifiers::COMMAND;
const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const COMMAND_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

const NO_KEYS: &[KeyboardShortcut] = &[];

use ActionId as A;
use KeyScope as S;
use MenuId as M;

/// The one action table. The order is the menu order.
pub const ACTIONS: &[ActionRow] = &[
    // File
    ActionRow::new(A::NewProject, M::File, "New project", NO_KEYS, S::Global),
    ActionRow::new(
        A::OpenProject,
        M::File,
        "Open project\u{2026}",
        &[key(COMMAND, Key::O)],
        S::Global,
    ),
    ActionRow::new(A::OpenRecent, M::File, "Open recent", NO_KEYS, S::Global),
    ActionRow::new(
        A::SaveProject,
        M::File,
        "Save project",
        &[key(COMMAND, Key::S)],
        S::Global,
    ),
    ActionRow::new(
        A::SaveProjectAs,
        M::File,
        "Save project as\u{2026}",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(A::Import, M::File, "Import\u{2026}", NO_KEYS, S::Global).after_separator(),
    ActionRow::new(
        A::Export,
        M::File,
        "Export\u{2026}",
        &[key(COMMAND_SHIFT, Key::E)],
        S::Global,
    ),
    ActionRow::new(
        A::DirectExport,
        M::File,
        "Direct export (skip wizard)",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::ExportSetupSheet,
        M::File,
        "Export setup sheet\u{2026}",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::ExportSvgPreview,
        M::File,
        "Export SVG preview\u{2026}",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::Preferences,
        M::File,
        "Preferences\u{2026}",
        NO_KEYS,
        S::Global,
    )
    .after_separator()
    .with_hover("Display, mouse, simulation, memory and file settings"),
    ActionRow::new(A::Quit, M::File, "Quit", NO_KEYS, S::Global).after_separator(),
    // File ▸ Direct export (skip wizard)
    ActionRow::new(
        A::ExportAll,
        M::DirectExport,
        "All toolpaths",
        &[key(COMMAND_ALT, Key::E)],
        S::Global,
    ),
    ActionRow::new(
        A::ExportCombined,
        M::DirectExport,
        "Combined (M0 pauses)",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(A::ExportSetup, M::DirectExport, "Setup", NO_KEYS, S::Global).after_separator(),
    // Edit
    ActionRow::new(A::Undo, M::Edit, "Undo", &[key(COMMAND, Key::Z)], S::Global),
    ActionRow::new(
        A::Redo,
        M::Edit,
        "Redo",
        &[key(COMMAND_SHIFT, Key::Z)],
        S::Global,
    ),
    ActionRow::new(
        A::Delete,
        M::Edit,
        row_menu::DELETE,
        &[key(NONE, Key::Delete), key(NONE, Key::Backspace)],
        S::Authoring,
    )
    .after_separator(),
    // Toolpath
    ActionRow::new(
        A::AddToolpath,
        M::Toolpath,
        "Add toolpath",
        NO_KEYS,
        S::Authoring,
    ),
    ActionRow::new(
        A::Generate,
        M::Toolpath,
        "Generate",
        &[key(NONE, Key::G)],
        S::Authoring,
    ),
    ActionRow::new(
        A::GenerateAll,
        M::Toolpath,
        "Generate all",
        &[key(SHIFT, Key::G)],
        S::Authoring,
    ),
    ActionRow::new(
        A::Duplicate,
        M::Toolpath,
        row_menu::DUPLICATE,
        NO_KEYS,
        S::Authoring,
    ),
    ActionRow::new(
        A::ToggleEnabled,
        M::Toolpath,
        "Enabled",
        NO_KEYS,
        S::Authoring,
    ),
    ActionRow::new(
        A::PlanMultiTool,
        M::Toolpath,
        "Plan multi-tool finishing\u{2026}",
        NO_KEYS,
        S::Authoring,
    )
    .after_separator(),
    // Tools
    ActionRow::new(
        A::ToolLibrary,
        M::Tools,
        "Tool library\u{2026}",
        NO_KEYS,
        S::Global,
    ),
    // Workspace: the order of `Workspace::ALL` (a unit test holds it).
    ActionRow::new(
        A::Workspace(Workspace::Setup),
        M::Workspace,
        "",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::Workspace(Workspace::Toolpaths),
        M::Workspace,
        "",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::Workspace(Workspace::Simulation),
        M::Workspace,
        "",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::Workspace(Workspace::Readiness),
        M::Workspace,
        "",
        NO_KEYS,
        S::Global,
    ),
    // Simulation
    ActionRow::new(
        A::RunSimulation,
        M::Simulation,
        "Run simulation",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::ResetSimulation,
        M::Simulation,
        "Reset simulation",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::CheckHolderClearance,
        M::Simulation,
        "Check holder clearance",
        NO_KEYS,
        S::Global,
    ),
    ActionRow::new(
        A::PlayPause,
        M::Simulation,
        "Play or pause",
        &[key(NONE, Key::Space)],
        S::Simulation,
    )
    .after_separator(),
    ActionRow::new(
        A::StepBack,
        M::Simulation,
        "Step back",
        &[key(NONE, Key::ArrowLeft)],
        S::Simulation,
    ),
    ActionRow::new(
        A::StepForward,
        M::Simulation,
        "Step forward",
        &[key(NONE, Key::ArrowRight)],
        S::Simulation,
    ),
    ActionRow::new(
        A::JumpToStart,
        M::Simulation,
        "Jump to start",
        &[key(NONE, Key::Home)],
        S::Simulation,
    ),
    ActionRow::new(
        A::JumpToEnd,
        M::Simulation,
        "Jump to end",
        &[key(NONE, Key::End)],
        S::Simulation,
    ),
    ActionRow::new(
        A::Slower,
        M::Simulation,
        "Slower",
        &[key(NONE, Key::OpenBracket)],
        S::Simulation,
    ),
    ActionRow::new(
        A::Faster,
        M::Simulation,
        "Faster",
        &[key(NONE, Key::CloseBracket)],
        S::Simulation,
    ),
    // View
    ActionRow::new(A::ResetView, M::View, "Reset view", NO_KEYS, S::Authoring),
    ActionRow::new(
        A::FitSelection,
        M::View,
        "Fit selection",
        &[key(NONE, Key::F)],
        S::Viewport,
    ),
    ActionRow::new(
        A::Preset(ViewPreset::Top),
        M::View,
        "Top",
        &[key(NONE, Key::Num1)],
        S::Authoring,
    )
    .after_separator(),
    ActionRow::new(
        A::Preset(ViewPreset::Front),
        M::View,
        "Front",
        &[key(NONE, Key::Num2)],
        S::Authoring,
    ),
    ActionRow::new(
        A::Preset(ViewPreset::Right),
        M::View,
        "Right",
        &[key(NONE, Key::Num3)],
        S::Authoring,
    ),
    ActionRow::new(
        A::Preset(ViewPreset::Isometric),
        M::View,
        "Isometric",
        &[key(NONE, Key::Num4)],
        S::Authoring,
    ),
    ActionRow::new(
        A::Preset(ViewPreset::Bottom),
        M::View,
        "Bottom",
        NO_KEYS,
        S::Authoring,
    ),
    ActionRow::new(
        A::Preset(ViewPreset::Back),
        M::View,
        "Back",
        NO_KEYS,
        S::Authoring,
    ),
    ActionRow::new(
        A::Preset(ViewPreset::Left),
        M::View,
        "Left",
        NO_KEYS,
        S::Authoring,
    ),
    ActionRow::new(
        A::ShowAllToolpaths,
        M::View,
        "Show all toolpaths",
        NO_KEYS,
        S::Authoring,
    )
    .after_separator(),
    ActionRow::new(
        A::ToggleSelectedVisibility,
        M::View,
        "Hide or show the selected toolpath",
        &[key(NONE, Key::H)],
        S::Authoring,
    ),
    ActionRow::new(
        A::NextModelColour,
        M::View,
        "Next model colour",
        &[key(NONE, Key::Comma)],
        S::Viewport,
    )
    .after_separator(),
    ActionRow::new(
        A::NextStockColour,
        M::View,
        "Next stock colour",
        &[key(NONE, Key::Period)],
        S::Viewport,
    ),
    ActionRow::new(A::OverlayRows, M::View, "Display", NO_KEYS, S::Viewport),
    // Help
    ActionRow::new(
        A::ShowShortcuts,
        M::Help,
        "Keyboard shortcuts\u{2026}",
        NO_KEYS,
        S::Global,
    ),
    // Keys with no menu. The overlay keys: View ▸ Display draws the item
    // of each overlay row and shows its key from these rows.
    ActionRow::new(
        A::Overlay("stock_box"),
        M::None,
        "",
        &[key(NONE, Key::S)],
        S::Viewport,
    ),
    ActionRow::new(
        A::Overlay("cutting_moves"),
        M::None,
        "",
        &[key(NONE, Key::P)],
        S::Viewport,
    ),
    ActionRow::new(
        A::Overlay("rapids"),
        M::None,
        "",
        &[key(NONE, Key::R)],
        S::Viewport,
    ),
    ActionRow::new(
        A::Overlay("collisions"),
        M::None,
        "",
        &[key(NONE, Key::X)],
        S::Viewport,
    ),
    ActionRow::new(
        A::GoToSimulation,
        M::None,
        "Go to Simulation",
        &[key(NONE, Key::Space)],
        S::Authoring,
    ),
    ActionRow::new(
        A::Screenshot,
        M::None,
        "Screenshot",
        &[key(NONE, Key::F12)],
        S::Global,
    ),
    ActionRow::new(
        A::PickEnd,
        M::None,
        "Cancel the box or end picking",
        &[key(NONE, Key::Escape)],
        S::PickMode,
    ),
    ActionRow::new(
        A::PickCycle,
        M::None,
        "Next candidate",
        &[key(NONE, Key::Tab)],
        S::PickMode,
    ),
    ActionRow::new(
        A::PickSelectAll,
        M::None,
        "Select all",
        &[key(COMMAND, Key::A)],
        S::PickMode,
    ),
];

/// The row of `id`.
#[must_use]
pub fn row(id: ActionId) -> Option<&'static ActionRow> {
    ACTIONS.iter().find(|row| row.id == id)
}

/// The shortcut text of a row: its first key, in the words of the
/// platform.
#[must_use]
pub fn shortcut_text(ctx: &egui::Context, row: &ActionRow) -> Option<String> {
    row.keys.first().map(|key| ctx.format_shortcut(key))
}

/// The window height that the File menu must fit: 700 pt
/// (`planning/ui_flow_review_2026-12-11/STAGE3_DESIGN.md` §2.3).
pub const MENU_WINDOW_HEIGHT: f32 = 700.0;

/// The pitch of one menu row: the row height and the item spacing
/// (`tokens::ROW_ACTION` + `tokens::SPACE_2`, `tokens::apply_style`).
pub const MENU_ROW_PITCH: f32 = super::tokens::ROW_ACTION + super::tokens::SPACE_2;

/// The most paths that File ▸ Open recent keeps and shows.
///
/// The number of submenu rows that fit [`MENU_WINDOW_HEIGHT`] with the
/// File menu open. The submenu starts at the "Open recent" row; above
/// that row are:
///
/// 1. the menu bar row;
/// 2. the rows "New project" and "Open project…".
///
/// The three menu margins (the File menu top, the submenu top and the
/// submenu bottom, egui `Spacing::menu_margin`) take one more pitch. The
/// sentry `new_and_save_as_keep_the_guard_s3` checks that the egui margin
/// fits in that pitch. So (700 − 4 × 30) / 30 = 19.3, and 19 rows fit.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a positive row count far below usize::MAX; the cast floors it"
)]
pub const RECENT_PROJECTS_MAX: usize =
    ((MENU_WINDOW_HEIGHT - 4.0 * MENU_ROW_PITCH) / MENU_ROW_PITCH) as usize;

/// The reason of a recent row whose file is not there.
pub const RECENT_FILE_MISSING: &str = "File not found.";

/// The recent projects of the File menu, the newest first.
fn recent_projects(state: &AppState) -> &[std::path::PathBuf] {
    &state.app_settings.paths.recent_projects
}

/// The rows of File ▸ Open recent: each path, with `Ok` or the reason
/// that the row is off. A missing file stays in the list, off, with
/// [`RECENT_FILE_MISSING`]; the operator can restore the file.
#[must_use]
pub fn recent_project_rows(state: &AppState) -> Vec<(&std::path::Path, Result<(), &'static str>)> {
    recent_projects(state)
        .iter()
        .take(RECENT_PROJECTS_MAX)
        .map(|path| {
            let allowed = if path.is_file() {
                Ok(())
            } else {
                Err(RECENT_FILE_MISSING)
            };
            (path.as_path(), allowed)
        })
        .collect()
}

/// Draw the submenu of File ▸ Open recent: one item for each path.
fn recent_items(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    for (path, allowed) in recent_project_rows(state) {
        let label = path.display().to_string();
        let mut response = ui
            .add_enabled(allowed.is_ok(), egui::Button::new(&label))
            .recorded(WidgetKind::MenuItem, &label);
        if let Err(reason) = allowed {
            response = response.on_disabled_hover_text(reason);
        }
        if response.clicked() {
            ui.close();
            events.push(AppEvent::OpenRecentProject(path.to_path_buf()));
        }
    }
}

const NEEDS_TOOLPATH: &str = "Select a toolpath first.";

/// The toolpath that a target names.
fn toolpath_of(state: &AppState, target: Target) -> Option<ToolpathId> {
    match target {
        Target::Toolpath(id) => Some(id),
        Target::Selection => match *state.focus() {
            Selection::Toolpath(id) => Some(id),
            Selection::None
            | Selection::Stock
            | Selection::PostProcessor
            | Selection::Machine
            | Selection::Model(_)
            | Selection::Tool(_)
            | Selection::Setup(_)
            | Selection::Obstacle(..) => None,
        },
        Target::Setup(_) => None,
    }
}

/// The setup of the add menu: the setup of the selected toolpath, else
/// the selected setup, else the first setup.
fn add_setup(state: &AppState) -> Option<SetupId> {
    let session = state.session();
    let setups = session.list_setups();
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only Selection::Toolpath and Selection::Setup name a setup"
    )]
    let chosen = match *state.focus() {
        Selection::Toolpath(id) => session
            .setup_of_toolpath_id(id)
            .and_then(|index| setups.get(index))
            .map(|setup| setup.id),
        Selection::Setup(id) => Some(id),
        _ => None,
    };
    chosen.or_else(|| setups.first().map(|setup| setup.id))
}

/// The delete event of the focus: a toolpath or a tool.
fn delete_event(state: &AppState, target: Target) -> Option<AppEvent> {
    if let Some(id) = toolpath_of(state, target) {
        return Some(AppEvent::RemoveToolpath(id));
    }
    if let (Target::Selection, Selection::Tool(id)) = (target, state.focus()) {
        return Some(AppEvent::RemoveTool(*id));
    }
    None
}

fn needs_results(state: &AppState) -> Result<(), Cow<'static, str>> {
    if state.simulation.has_results() {
        Ok(())
    } else {
        Err(Cow::Borrowed("Run the simulation first."))
    }
}

fn needs_viewport(state: &AppState) -> Result<(), Cow<'static, str>> {
    if state.workspace == Workspace::Readiness {
        Err(Cow::Borrowed("The Readiness workspace draws no viewport."))
    } else {
        Ok(())
    }
}

/// Whether the action can run now, and if not, why not.
pub fn enabled(id: ActionId, state: &AppState, target: Target) -> Result<(), Cow<'static, str>> {
    let session = state.session();
    let toolpath = || toolpath_of(state, target).ok_or(Cow::Borrowed(NEEDS_TOOLPATH));
    match id {
        ActionId::OpenRecent => {
            if recent_projects(state).is_empty() {
                Err(Cow::Borrowed("No recent projects."))
            } else {
                Ok(())
            }
        }
        ActionId::Delete => delete_event(state, target)
            .map(|_| ())
            .ok_or(Cow::Borrowed("Select a toolpath or a tool first.")),
        ActionId::AddToolpath => add_setup(state)
            .map(|_| ())
            .ok_or(Cow::Borrowed("Add a setup first.")),
        // Stage 6 P2/P5: the toolpath eye always works, so H needs only a
        // toolpath.
        ActionId::Generate
        | ActionId::Duplicate
        | ActionId::ToggleEnabled
        | ActionId::ToggleSelectedVisibility => toolpath().map(|_| ()),
        ActionId::PlanMultiTool => {
            // The tier map is a drop-cutter residual between two cutters
            // over a surface.
            if state.is_job_running() {
                Err(Cow::Borrowed("Wait for the running job to end."))
            } else if session.tools().len() < 2 {
                Err(Cow::Borrowed("Add at least two tools first."))
            } else if !session.models().iter().any(|m| m.mesh.is_some()) {
                Err(Cow::Borrowed("Import a 3D model first."))
            } else {
                Ok(())
            }
        }
        // `ui/CLAUDE.md`: every Run simulation button reads the one
        // buildable predicate.
        ActionId::RunSimulation => {
            if super::readiness::simulation_request_is_buildable(session) {
                Ok(())
            } else {
                Err(Cow::Borrowed(
                    "Generate at least one enabled toolpath before simulation.",
                ))
            }
        }
        ActionId::PlayPause
        | ActionId::StepBack
        | ActionId::StepForward
        | ActionId::JumpToStart
        | ActionId::JumpToEnd
        | ActionId::Slower
        | ActionId::Faster
        | ActionId::GoToSimulation => needs_results(state),
        ActionId::OverlayRows | ActionId::NextModelColour | ActionId::NextStockColour => {
            needs_viewport(state)
        }
        ActionId::Overlay(overlay) => {
            needs_viewport(state)?;
            let Some(row) = registry::row(overlay) else {
                return Err(Cow::Borrowed("The overlay is not in the registry."));
            };
            // Stage 6 P5: the row state of the registry decides. A row that
            // the operator can switch, or that draws, is on; else the
            // reason of the row state is the hover.
            let now = RowState::of(state, row);
            if now.is_ready() || now.draws() {
                Ok(())
            } else {
                Err(Cow::Owned(now.reason().unwrap_or_default().to_owned()))
            }
        }
        ActionId::ExportSetup => match target {
            Target::Setup(_) => Ok(()),
            Target::Selection | Target::Toolpath(_) => Err(Cow::Borrowed("Choose a setup.")),
        },
        ActionId::NewProject
        | ActionId::OpenProject
        | ActionId::SaveProject
        | ActionId::SaveProjectAs
        | ActionId::Import
        | ActionId::Export
        | ActionId::DirectExport
        | ActionId::ExportAll
        | ActionId::ExportCombined
        | ActionId::ExportSetupSheet
        | ActionId::ExportSvgPreview
        | ActionId::Preferences
        | ActionId::Quit
        | ActionId::Undo
        | ActionId::Redo
        | ActionId::GenerateAll
        | ActionId::ToolLibrary
        | ActionId::Workspace(_)
        | ActionId::ResetSimulation
        | ActionId::CheckHolderClearance
        | ActionId::ResetView
        | ActionId::FitSelection
        | ActionId::Preset(_)
        | ActionId::ShowAllToolpaths
        | ActionId::ShowShortcuts
        | ActionId::Screenshot
        | ActionId::PickEnd
        | ActionId::PickCycle
        | ActionId::PickSelectAll => Ok(()),
    }
}

/// The event of the action. `None`: the action has no event here (a
/// submenu, a pick mode key that `app/input.rs` handles, the F12 key that
/// `app.rs` handles, or a target that names nothing).
#[must_use]
pub fn event(id: ActionId, state: &AppState, target: Target) -> Option<AppEvent> {
    let toolpath = toolpath_of(state, target);
    match id {
        ActionId::NewProject => Some(AppEvent::NewProject),
        ActionId::OpenProject => Some(AppEvent::OpenJob),
        ActionId::SaveProject => Some(AppEvent::SaveJob),
        ActionId::SaveProjectAs => Some(AppEvent::SaveProjectAs),
        ActionId::Import => {
            // One owner of the model file dialog: the Setup rail import.
            let mut dialog = Vec::with_capacity(1);
            super::setup_panel::import_model_from_disk(&mut dialog);
            dialog.pop()
        }
        ActionId::Export => Some(AppEvent::Ui(UiCommand::OpenExportWizard(NoArgs))),
        ActionId::ExportAll => Some(AppEvent::Ui(UiCommand::ExportGcode(NoArgs))),
        ActionId::ExportCombined => Some(AppEvent::ExportCombinedGcode),
        ActionId::ExportSetup => match target {
            Target::Setup(id) => Some(AppEvent::ExportSetupGcode(id)),
            Target::Selection | Target::Toolpath(_) => None,
        },
        ActionId::ExportSetupSheet => Some(AppEvent::ExportSetupSheet),
        ActionId::ExportSvgPreview => Some(AppEvent::ExportSvgPreview),
        ActionId::Preferences => Some(AppEvent::OpenPreferences),
        ActionId::Quit => Some(AppEvent::Ui(UiCommand::Quit(NoArgs))),
        ActionId::Undo => Some(AppEvent::Undo),
        ActionId::Redo => Some(AppEvent::Redo),
        ActionId::Delete => delete_event(state, target),
        ActionId::Generate => toolpath.map(AppEvent::GenerateToolpath),
        ActionId::GenerateAll => Some(AppEvent::GenerateAll),
        ActionId::Duplicate => toolpath.map(AppEvent::DuplicateToolpath),
        ActionId::ToggleEnabled => toolpath.map(AppEvent::ToggleToolpathEnabled),
        ActionId::PlanMultiTool => Some(AppEvent::Ui(UiCommand::OpenMultitoolPlanner(NoArgs))),
        ActionId::ToolLibrary => Some(AppEvent::Ui(UiCommand::OpenToolLibrary(NoArgs))),
        ActionId::Workspace(workspace) => Some(AppEvent::Ui(UiCommand::SwitchWorkspace(workspace))),
        ActionId::RunSimulation => Some(AppEvent::RunSimulation),
        ActionId::ResetSimulation => Some(AppEvent::Ui(UiCommand::ResetSimulation(NoArgs))),
        ActionId::CheckHolderClearance => Some(AppEvent::RunCollisionCheck),
        ActionId::PlayPause => Some(AppEvent::Ui(UiCommand::ToggleSimPlayback(NoArgs))),
        ActionId::StepBack => Some(AppEvent::Ui(UiCommand::SimStepBackward(NoArgs))),
        ActionId::StepForward => Some(AppEvent::Ui(UiCommand::SimStepForward(NoArgs))),
        ActionId::JumpToStart => Some(AppEvent::Ui(UiCommand::SimJumpToStart(NoArgs))),
        ActionId::JumpToEnd => Some(AppEvent::Ui(UiCommand::SimJumpToEnd(NoArgs))),
        ActionId::Slower => Some(AppEvent::View(ViewAction::Slower)),
        ActionId::Faster => Some(AppEvent::View(ViewAction::Faster)),
        ActionId::ResetView => Some(AppEvent::Ui(UiCommand::ResetView(NoArgs))),
        ActionId::FitSelection => Some(AppEvent::Ui(UiCommand::FitSelection(NoArgs))),
        ActionId::Preset(preset) => Some(AppEvent::Ui(UiCommand::SetViewPreset(preset))),
        ActionId::ShowAllToolpaths => Some(AppEvent::Ui(UiCommand::ToggleShowAllToolpaths(NoArgs))),
        ActionId::ToggleSelectedVisibility => {
            toolpath.map(|id| AppEvent::Ui(UiCommand::ToggleToolpathVisibility(id)))
        }
        ActionId::Overlay(overlay) => Some(AppEvent::View(ViewAction::ToggleOverlay(overlay))),
        ActionId::NextModelColour => Some(AppEvent::View(ViewAction::NextModelColour)),
        ActionId::NextStockColour => Some(AppEvent::View(ViewAction::NextStockColour)),
        ActionId::ShowShortcuts => Some(AppEvent::Ui(UiCommand::ShowShortcuts(NoArgs))),
        ActionId::GoToSimulation => Some(AppEvent::Ui(UiCommand::SwitchWorkspace(
            Workspace::Simulation,
        ))),
        ActionId::OpenRecent
        | ActionId::DirectExport
        | ActionId::AddToolpath
        | ActionId::OverlayRows
        | ActionId::Screenshot
        | ActionId::PickEnd
        | ActionId::PickCycle
        | ActionId::PickSelectAll => None,
    }
}

/// The on state of a toggle row; `None` for a row that is no toggle.
///
/// An overlay row is on when its flag is on and its row state draws
/// (Stage 6 P5). A row that cannot draw is off, also with its flag on.
#[must_use]
pub fn checked(id: ActionId, state: &AppState, target: Target) -> Option<bool> {
    if let ActionId::Workspace(workspace) = id {
        return Some(state.workspace == workspace);
    }
    if let ActionId::Overlay(overlay) = id {
        return registry::row(overlay)
            .map(|row| (row.get)(state) && RowState::of(state, row).draws());
    }
    match id {
        ActionId::ToggleEnabled => {
            let id = toolpath_of(state, target)?;
            Some(
                state
                    .session()
                    .find_toolpath_config_by_id(id)
                    .is_some_and(|(_, config)| config.enabled),
            )
        }
        ActionId::ShowAllToolpaths => Some(state.viewport.show_all_toolpaths),
        ActionId::NewProject
        | ActionId::OpenProject
        | ActionId::OpenRecent
        | ActionId::SaveProject
        | ActionId::SaveProjectAs
        | ActionId::Import
        | ActionId::Export
        | ActionId::DirectExport
        | ActionId::ExportAll
        | ActionId::ExportCombined
        | ActionId::ExportSetup
        | ActionId::ExportSetupSheet
        | ActionId::ExportSvgPreview
        | ActionId::Preferences
        | ActionId::Quit
        | ActionId::Undo
        | ActionId::Redo
        | ActionId::Delete
        | ActionId::AddToolpath
        | ActionId::Generate
        | ActionId::GenerateAll
        | ActionId::Duplicate
        | ActionId::PlanMultiTool
        | ActionId::ToolLibrary
        | ActionId::Workspace(_)
        | ActionId::RunSimulation
        | ActionId::ResetSimulation
        | ActionId::CheckHolderClearance
        | ActionId::PlayPause
        | ActionId::StepBack
        | ActionId::StepForward
        | ActionId::JumpToStart
        | ActionId::JumpToEnd
        | ActionId::Slower
        | ActionId::Faster
        | ActionId::ResetView
        | ActionId::FitSelection
        | ActionId::Preset(_)
        | ActionId::ToggleSelectedVisibility
        | ActionId::Overlay(_)
        | ActionId::OverlayRows
        | ActionId::NextModelColour
        | ActionId::NextStockColour
        | ActionId::ShowShortcuts
        | ActionId::GoToSimulation
        | ActionId::Screenshot
        | ActionId::PickEnd
        | ActionId::PickCycle
        | ActionId::PickSelectAll => None,
    }
}

/// Draw the items of `menu`, in table order. Each item records under the
/// current scope with the slug of its label.
pub fn menu_items(ui: &mut egui::Ui, menu: MenuId, state: &AppState, events: &mut Vec<AppEvent>) {
    let setups = state.session().list_setups().len();
    for row in ACTIONS.iter().filter(|row| row.menu == menu) {
        // One setup: the combined file and the setup file equal the file
        // of all toolpaths, so the menu shows neither.
        if setups < 2 && matches!(row.id, ActionId::ExportCombined | ActionId::ExportSetup) {
            continue;
        }
        if row.separator {
            ui.separator();
        }
        match row.id {
            ActionId::DirectExport => {
                automation::menu_button(ui, "", WidgetKind::Menu, row.label(), |ui| {
                    menu_items(ui, MenuId::DirectExport, state, events);
                });
            }
            ActionId::AddToolpath => match add_setup(state) {
                Some(setup_id) => {
                    automation::menu_button(ui, "", WidgetKind::Menu, row.label(), |ui| {
                        super::toolpath_panel::add_menu_items(ui, setup_id, state, events);
                    });
                }
                None => item(ui, row, state, Target::Selection, row.label(), events),
            },
            ActionId::OpenRecent => {
                if recent_projects(state).is_empty() {
                    item(ui, row, state, Target::Selection, row.label(), events);
                } else {
                    automation::menu_button(ui, "", WidgetKind::Menu, row.label(), |ui| {
                        recent_items(ui, state, events);
                    });
                }
            }
            ActionId::ExportSetup => {
                for setup in state.session().list_setups() {
                    let label = format!("{}: {}", row.label(), setup.name);
                    item(ui, row, state, Target::Setup(setup.id), &label, events);
                }
            }
            ActionId::OverlayRows => {
                if needs_viewport(state).is_ok() {
                    automation::menu_button(ui, "", WidgetKind::Menu, row.label(), |ui| {
                        display_menus(ui, state, events);
                    });
                } else {
                    item(ui, row, state, Target::Selection, row.label(), events);
                }
            }
            ActionId::NewProject
            | ActionId::OpenProject
            | ActionId::SaveProject
            | ActionId::SaveProjectAs
            | ActionId::Import
            | ActionId::Export
            | ActionId::ExportAll
            | ActionId::ExportCombined
            | ActionId::ExportSetupSheet
            | ActionId::ExportSvgPreview
            | ActionId::Preferences
            | ActionId::Quit
            | ActionId::Undo
            | ActionId::Redo
            | ActionId::Delete
            | ActionId::Generate
            | ActionId::GenerateAll
            | ActionId::Duplicate
            | ActionId::ToggleEnabled
            | ActionId::PlanMultiTool
            | ActionId::ToolLibrary
            | ActionId::Workspace(_)
            | ActionId::RunSimulation
            | ActionId::ResetSimulation
            | ActionId::CheckHolderClearance
            | ActionId::PlayPause
            | ActionId::StepBack
            | ActionId::StepForward
            | ActionId::JumpToStart
            | ActionId::JumpToEnd
            | ActionId::Slower
            | ActionId::Faster
            | ActionId::ResetView
            | ActionId::FitSelection
            | ActionId::Preset(_)
            | ActionId::ShowAllToolpaths
            | ActionId::ToggleSelectedVisibility
            | ActionId::Overlay(_)
            | ActionId::NextModelColour
            | ActionId::NextStockColour
            | ActionId::ShowShortcuts
            | ActionId::GoToSimulation
            | ActionId::Screenshot
            | ActionId::PickEnd
            | ActionId::PickCycle
            | ActionId::PickSelectAll => {
                item(ui, row, state, Target::Selection, row.label(), events);
            }
        }
    }
}

/// The caption of a group in View ▸ Display: the caption of the group,
/// else the name of the group.
#[must_use]
pub fn display_caption(group: DockGroup) -> &'static str {
    match group.caption() {
        Some(caption) => caption,
        None => match group {
            DockGroup::View => "View",
            DockGroup::Paths => "Paths",
            DockGroup::Scene
            | DockGroup::Model
            | DockGroup::Stock
            | DockGroup::Tool
            | DockGroup::Obstacles
            | DockGroup::Pins => "Scene",
        },
    }
}

/// Draw View ▸ Display, in `DockGroup::ALL` order: one submenu per
/// `DockGroup` that holds two or more rows of the workspace. A group with
/// one listed row draws that row as a direct item of Display, with no
/// submenu (Stage 6 ruling L9); its id is `menu.view.display.<slug(label)>`.
fn display_menus(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    for group in DockGroup::ALL {
        let listed = registry::rows_in_group(group)
            .filter(|row| row.listed_in(state.workspace))
            .count();
        match listed {
            0 => {}
            1 => display_items(ui, group, state, events),
            _ => {
                automation::menu_button(ui, "", WidgetKind::Menu, display_caption(group), |ui| {
                    display_items(ui, group, state, events);
                });
            }
        }
    }
}

/// Draw the items of one group of View ▸ Display: one
/// [`ActionId::Overlay`] item per registry row of the group that the
/// workspace lists, in `registry::ROWS` order. The registry row gives the
/// label; a keyed row of [`ACTIONS`] gives the key text.
pub fn display_items(
    ui: &mut egui::Ui,
    group: DockGroup,
    state: &AppState,
    events: &mut Vec<AppEvent>,
) {
    for overlay in registry::rows_in_group(group).filter(|row| row.listed_in(state.workspace)) {
        let id = ActionId::Overlay(overlay.id);
        let action = row(id).copied().unwrap_or(ActionRow::new(
            id,
            MenuId::View,
            "",
            NO_KEYS,
            KeyScope::Viewport,
        ));
        item(ui, &action, state, Target::Selection, overlay.label, events);
    }
}

/// Draw the item of a menu with one label.
pub fn menu_item(ui: &mut egui::Ui, id: ActionId, state: &AppState, events: &mut Vec<AppEvent>) {
    if let Some(row) = row(id) {
        item(ui, row, state, Target::Selection, row.label(), events);
    }
}

fn item(
    ui: &mut egui::Ui,
    row: &ActionRow,
    state: &AppState,
    target: Target,
    label: &str,
    events: &mut Vec<AppEvent>,
) {
    let allowed = enabled(row.id, state, target);
    let mut button = match checked(row.id, state, target) {
        Some(on) => egui::Button::selectable(on, label),
        None => egui::Button::new(label),
    };
    if let Some(text) = shortcut_text(ui.ctx(), row) {
        button = button.shortcut_text(text);
    }
    let mut response = ui
        .add_enabled(allowed.is_ok(), button)
        .recorded(WidgetKind::MenuItem, label);
    if let Some(hover) = row.hover {
        response = response.on_hover_text(hover);
    }
    if let Err(reason) = &allowed {
        response = response.on_disabled_hover_text(reason.as_ref());
    }
    if response.clicked() {
        ui.close();
        if let Some(event) = event(row.id, state, target) {
            events.push(event);
        }
    }
}

/// The row menu item of an action, with the label, the enabled state and
/// the reason of the table. `None` when the action has no event for the
/// target.
#[must_use]
pub fn row_item(id: ActionId, state: &AppState, target: Target) -> Option<row_menu::Item<'static>> {
    let row = row(id)?;
    let door = event(id, state, target)?;
    let item = match checked(id, state, target) {
        Some(on) => row_menu::Item::toggle(row.label(), on, door),
        None => row_menu::Item::new(row.label(), door),
    };
    Some(match enabled(id, state, target) {
        Ok(()) => item,
        Err(reason) => item.enabled(false).hover(reason),
    })
}

/// Read the keys of `scope` and push the event of each pressed key.
///
/// The function returns at once while a widget has focus, so a text field
/// keeps its keys (Ctrl+Z undoes the text). A key matches only with its
/// exact modifiers. The function consumes a key and pushes the event only
/// when the row is enabled.
pub fn dispatch_keys(
    ctx: &egui::Context,
    state: &AppState,
    scope: KeyScope,
    events: &mut Vec<AppEvent>,
) {
    let field_has_focus = ctx.memory(|memory| memory.focused().is_some());
    for row in ACTIONS.iter().filter(|row| row.scope == scope) {
        for shortcut in row.keys {
            if field_has_focus && text_field_owns(shortcut) {
                continue;
            }
            let pressed = ctx.input(|i| {
                i.modifiers.matches_exact(shortcut.modifiers) && i.key_pressed(shortcut.logical_key)
            });
            if !pressed || enabled(row.id, state, Target::Selection).is_err() {
                continue;
            }
            let Some(event) = event(row.id, state, Target::Selection) else {
                continue;
            };
            ctx.input_mut(|i| i.consume_shortcut(shortcut));
            events.push(event);
        }
    }
}

/// The key scopes that `workspace` runs. A key is unique inside the
/// scopes of one workspace (the sentry
/// `the_shortcut_window_scrolls_and_lists_each_key_once_s3`). Space is "Go
/// to Simulation" in [`KeyScope::Authoring`] and "Play or pause" in
/// [`KeyScope::Simulation`]; no workspace runs both scopes.
///
/// Readiness draws no viewport, so it runs no [`KeyScope::Viewport`] row.
/// It runs the pick mode keys, because `app/input.rs` reads them in the
/// three authoring workspaces.
#[must_use]
pub const fn workspace_scopes(workspace: Workspace) -> &'static [KeyScope] {
    match workspace {
        Workspace::Setup | Workspace::Toolpaths => &[
            KeyScope::Global,
            KeyScope::Authoring,
            KeyScope::Viewport,
            KeyScope::PickMode,
        ],
        Workspace::Readiness => &[KeyScope::Global, KeyScope::Authoring, KeyScope::PickMode],
        Workspace::Simulation => &[KeyScope::Global, KeyScope::Viewport, KeyScope::Simulation],
    }
}

/// Dispatch the keys of the scopes of the current workspace, except
/// [`KeyScope::Global`] (`menu_bar::draw` dispatches that scope in every
/// workspace). `app/input.rs` calls this once per frame, before the
/// layout draws. A [`KeyScope::PickMode`] row has no event, so this sends
/// nothing for it; `app/input.rs` reads those keys itself.
pub fn dispatch_workspace_keys(ctx: &egui::Context, state: &AppState, events: &mut Vec<AppEvent>) {
    for scope in workspace_scopes(state.workspace) {
        if *scope != KeyScope::Global {
            dispatch_keys(ctx, state, *scope, events);
        }
    }
}

/// A focused text field owns a plain key and its own edit keys (undo,
/// redo, select all, copy, paste, cut). Every other shortcut with Ctrl
/// (Save, Open, Export) runs while a field has focus, so the operator can
/// save without first leaving the field.
fn text_field_owns(shortcut: &egui::KeyboardShortcut) -> bool {
    let m = shortcut.modifiers;
    if !(m.ctrl || m.command || m.mac_cmd) {
        return true;
    }
    matches!(
        shortcut.logical_key,
        egui::Key::Z | egui::Key::Y | egui::Key::A | egui::Key::C | egui::Key::V | egui::Key::X
    )
}

/// Apply a view action to the view state. The controller calls this for
/// `AppEvent::View`.
pub fn apply_view_action(state: &mut AppState, action: ViewAction) {
    match action {
        ViewAction::ToggleOverlay(id) => {
            let Some(row) = registry::row(id) else {
                return;
            };
            let on = (row.get)(state);
            // Switching OFF needs no precondition; switching ON does.
            if on || row.precondition(state).is_ready() {
                registry::set_overlay(state, row, !on);
            }
        }
        ViewAction::SetStockDisplay(mode) => {
            // A refusal changes nothing; the eye then shows the state.
            let _ = registry::set_stock_display(state, mode);
        }
        ViewAction::NextModelColour => registry::cycle_surface(state, registry::COMMA_SURFACE),
        ViewAction::NextStockColour => registry::cycle_surface(state, registry::PERIOD_SURFACE),
        ViewAction::Slower => {
            let playback = &mut state.simulation.playback;
            playback.speed = (playback.speed / PLAYBACK_SPEED_STEP).max(PLAYBACK_SPEED_MIN);
        }
        ViewAction::Faster => {
            let playback = &mut state.simulation.playback;
            playback.speed = (playback.speed * PLAYBACK_SPEED_STEP).min(PLAYBACK_SPEED_MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_rows_follow_workspace_all() {
        let rows: Vec<ActionId> = ACTIONS
            .iter()
            .filter(|row| row.menu == MenuId::Workspace)
            .map(|row| row.id)
            .collect();
        let all: Vec<ActionId> = Workspace::ALL
            .into_iter()
            .map(ActionId::Workspace)
            .collect();
        assert_eq!(rows, all);
    }

    #[test]
    fn every_overlay_row_names_a_registry_row() {
        for row in ACTIONS {
            if let ActionId::Overlay(id) = row.id {
                assert!(registry::row(id).is_some(), "no registry row {id}");
            }
        }
    }

    #[test]
    fn each_action_has_one_row_and_a_label() {
        for (at, row) in ACTIONS.iter().enumerate() {
            assert!(!row.label().is_empty(), "{:?} has no label", row.id);
            assert!(
                ACTIONS.iter().skip(at + 1).all(|other| other.id != row.id),
                "{:?} has two rows",
                row.id
            );
        }
    }

    #[test]
    fn no_two_rows_of_one_scope_share_a_key() {
        for (at, row) in ACTIONS.iter().enumerate() {
            for other in ACTIONS.iter().skip(at + 1) {
                if other.scope != row.scope {
                    continue;
                }
                for shortcut in row.keys {
                    assert!(
                        !other.keys.contains(shortcut),
                        "{:?} and {:?} share {shortcut:?}",
                        row.id,
                        other.id
                    );
                }
            }
        }
    }

    #[test]
    fn the_speed_steps_stay_in_their_range() {
        let mut state = AppState::new();
        state.simulation.playback.speed = PLAYBACK_SPEED_MIN;
        apply_view_action(&mut state, ViewAction::Slower);
        assert_eq!(state.simulation.playback.speed, PLAYBACK_SPEED_MIN);
        state.simulation.playback.speed = PLAYBACK_SPEED_MAX;
        apply_view_action(&mut state, ViewAction::Faster);
        assert_eq!(state.simulation.playback.speed, PLAYBACK_SPEED_MAX);
    }
}
