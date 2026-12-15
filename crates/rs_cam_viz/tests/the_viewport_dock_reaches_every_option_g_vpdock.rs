//! G-VPDOCK: the viewport dock reaches the rows of its sections, and each
//! registry row keeps one primary home (GUI fix plan Stage 6).
//!
//! These arms hold the promises of `STAGE6_DESIGN.md`:
//!
//! - (a) `Escape` is consumed before the workspace handler;
//! - (d) Stage 6 P5: no row binds a bare or a shifted `O`, and the
//!   "Viewport options" row is gone;
//! - (b) Stage 6 P6 (§2.5): the bar of each workspace holds its sections
//!   (Look with a 3D model outside Simulation; Stock; Grid; `Guides ▾`;
//!   the simulation block in Simulation only; no bar in Readiness);
//!   `Guides ▾` lists the Guides rows; the dock fits a 320 pt viewport;
//! - (h) Stage 6 P5: View ▸ Display, generated from the registry, lists in
//!   each workspace exactly the rows `listed_in` it; a row that cannot
//!   draw is unchecked and greyed with its reason as the hover; the
//!   action table holds no second list of overlay ids or labels;
//! - (i) Stage 6 §2.1: each id has ONE primary home, with a source anchor
//!   in the file of that home.
//!
//! P6 deleted `More`, the All viewport options catalogue and the context
//! rail, and with them the arms that pinned them.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits};
use rs_cam_core::ids::ModelId;
use rs_cam_core::mesh::make_test_flat;
use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder};
use rs_cam_viz::compute::{ComputeLane, LaneSnapshot, LaneState};
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::actions;
use rs_cam_viz::ui::automation::{self, UiAutomationSnapshot, WidgetKind};
use rs_cam_viz::ui::overlays::panel::RowState;
use rs_cam_viz::ui::overlays::registry::{self, DockGroup};
use rs_cam_viz::ui::viewport_overlay::{self, DOCK_AREA_ID};
use rs_cam_viz::ui::{AppEvent, menu_bar, status_bar, tokens};
use rs_cam_viz::ui_command::UiCommand;

// ── fixtures ─────────────────────────────────────────────────────────

fn source(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert!(
        text.len() > 500,
        "{} is too short to be the file this scan means",
        path.display()
    );
    text
}

/// The source with every `//` comment removed, so a scan never matches the
/// prose that explains a deletion.
fn code_only(text: &str) -> String {
    text.lines()
        .map(|line| match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ── (a) Escape ───────────────────────────────────────────────────

/// The keyboard guard runs before the Simulation Escape arm, so an open
/// popover never also switches the workspace.
#[test]
fn escape_is_consumed_before_the_workspace_handler_g_vpdock() {
    let input = code_only(&source("src/app/input.rs"));
    let guard = "self.escape_closes_a_viewport_surface(ctx);";
    let sim_start = input
        .find("fn handle_simulation_shortcuts(")
        .expect("the Simulation shortcut handler is gone");
    let sim = &input[sim_start..];
    let guard_at = sim
        .find(guard)
        .expect("the Simulation handler lost the guard");
    // Stage 3 P5: the Simulation keys come from the action table.
    let escape_at = sim
        .find("self.dispatch_workspace_keys(ctx);")
        .expect("the Simulation handler no longer reads the action table");
    assert!(
        guard_at < escape_at,
        "the popover guard must run before the Simulation keys"
    );
    let main_start = input
        .find("fn handle_keyboard_shortcuts(")
        .expect("the main shortcut handler is gone");
    assert!(
        input[main_start..].contains(guard),
        "the main handler lost the guard"
    );
    assert!(
        input.contains("consume_key(egui::Modifiers::NONE, egui::Key::Escape)"),
        "the guard no longer consumes the key"
    );
}

// ── (d) the keys ─────────────────────────────────────────────────────

/// Stage 6 P5: the `O` key and the "Viewport options" menu row went. View ▸
/// Display reaches each row. No row binds a bare or a shifted `O`.
#[test]
fn no_row_binds_a_bare_o_and_the_options_row_is_gone_g_vpdock() {
    // Stage 3 P5: the keys live in the one action table.
    let table = code_only(&source("src/ui/actions.rs"));
    assert!(
        table.contains("pub const ACTIONS: &[ActionRow]"),
        "non-vacuity: actions.rs no longer holds the table"
    );
    for gone in [
        "ViewportOptions",
        "ToggleViewportOptions",
        "key(NONE, Key::O)",
    ] {
        assert!(
            !table.contains(gone),
            "`{gone}` is back in the action table"
        );
    }
    // A key matches its exact modifiers, so Shift+O has no meaning.
    assert!(
        table.contains("i.modifiers.matches_exact(shortcut.modifiers)"),
        "the dispatch no longer matches exact modifiers; Shift+O would fire a row"
    );
    let input = code_only(&source("src/app/input.rs"));
    assert!(
        !input.contains("pinned"),
        "input.rs still writes a pinned panel; Shift+O pinned the retired column"
    );

    // The only O row is Ctrl+O (Open project), with no Shift.
    let other: Vec<&str> = table
        .lines()
        .filter(|line| line.contains("Key::O)"))
        .collect();
    assert_eq!(
        other,
        vec!["        &[key(COMMAND, Key::O)],"],
        "a second O binding is in the table"
    );
    let state = code_only(&source("src/state/overlays.rs"));
    assert!(
        !state.contains("pub pinned"),
        "the pinned field is back; nothing may pin a column that does not exist"
    );
    // The rows in the table agree with the source scan.
    let bare_o = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::O);
    assert!(
        actions::ACTIONS
            .iter()
            .all(|row| !row.keys.contains(&bare_o)),
        "a row binds the bare O"
    );
}

// ── (b) the dock of each workspace (§2.5) ───────────────────────

fn ctx(width: f32, height: f32) -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(raw_input(width, height), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn raw_input(width: f32, height: f32) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        )),
        ..Default::default()
    }
}

/// A state in `workspace`; `with_mesh` adds one 3D model, so the bar can
/// show Look.
fn dock_state(workspace: Workspace, with_mesh: bool) -> AppState {
    let mut state = AppState::new();
    if with_mesh {
        state.replace_session(
            ProjectSessionBuilder::new()
                .model(LoadedModel {
                    id: ModelId::from_raw(0),
                    path: PathBuf::from("flat.stl"),
                    name: "Flat".to_owned(),
                    kind: Some(ModelKind::Stl),
                    mesh: Some(Arc::new(make_test_flat(40.0))),
                    items: Default::default(),
                    enriched_mesh: None,
                    units: Some(ModelUnits::Millimeters),
                    winding_report: None,
                    load_error: None,
                    import_options: Default::default(),
                    import_report: None,
                    drawing: Default::default(),
                })
                .build(),
        );
    }
    registry::switch_workspace(&mut state, workspace);
    state
}

/// Draw the dock over a `width` x `height` viewport for two frames; give
/// back the record and the dock rect.
fn dock_frame(state: &mut AppState, width: f32, height: f32) -> (UiAutomationSnapshot, egui::Rect) {
    let ctx = ctx(width, height);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
    for _ in 0..2 {
        let mut sent: Vec<AppEvent> = Vec::new();
        let mut out = ctx.run_ui(raw_input(width, height), |ui| {
            automation::begin_frame(ui.ctx());
            let _ = viewport_overlay::draw(ui, state, &mut sent, viewport);
        });
        out.textures_delta.clear();
    }
    let dock = ctx
        .memory(|m| m.area_rect(egui::Id::new(DOCK_AREA_ID)))
        .expect("the dock area is drawn");
    (automation::snapshot(&ctx), dock)
}

/// The recorded `dock.*` ids, sorted.
fn dock_ids(snapshot: &UiAutomationSnapshot) -> Vec<String> {
    snapshot
        .widgets
        .keys()
        .filter(|id| id.starts_with("dock."))
        .cloned()
        .collect()
}

/// §2.5: the bar of each workspace. Look shows only with a 3D model and
/// never in Simulation; Stock, Grid and `Guides ▾` show in Setup,
/// Toolpaths and Simulation; the simulation block shows only in
/// Simulation; Readiness draws no bar. No `More` and no catalogue button
/// exist.
#[test]
fn the_dock_of_each_workspace_holds_its_section_g_vpdock() {
    let sim_ids = [
        "dock.simulated_stock",
        "dock.stock_opacity",
        "dock.stock_colour.solid",
        "dock.tool_deflection",
        "dock.generator_steps",
    ];
    for workspace in [
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
    ] {
        for with_mesh in [false, true] {
            let mut state = dock_state(workspace, with_mesh);
            let (snapshot, _) = dock_frame(&mut state, 1400.0, 900.0);
            let ids = dock_ids(&snapshot);
            let has = |id: &str| ids.iter().any(|x| x == id);
            let look = ids.iter().any(|id| id.starts_with("dock.display_mode."));
            assert_eq!(
                look,
                with_mesh && workspace != Workspace::Simulation,
                "{workspace:?} (3D model: {with_mesh}): Look shows only with a 3D model \
                 outside Simulation: {ids:?}"
            );
            for id in ["dock.stock_display.off", "dock.grid", "dock.guides"] {
                assert!(has(id), "{workspace:?}: the bar records `{id}`: {ids:?}");
            }
            for id in sim_ids {
                assert_eq!(
                    has(id),
                    workspace == Workspace::Simulation,
                    "{workspace:?}: `{id}` shows only in Simulation: {ids:?}"
                );
            }
            assert!(
                !ids.iter().any(|id| id.starts_with("dock.more")
                    || id.contains("catalogue")
                    || id.contains("all_viewport_options")),
                "{workspace:?}: no More and no catalogue control: {ids:?}"
            );
        }
    }
    let mut state = dock_state(Workspace::Readiness, true);
    let (snapshot, _) = dock_frame(&mut state, 1400.0, 900.0);
    assert!(
        dock_ids(&snapshot).is_empty(),
        "Readiness draws no bar: {:?}",
        dock_ids(&snapshot)
    );
}

/// `Guides ▾` opens a menu with one check per Guides row that the
/// workspace lists, under `dock.guides.`; a click on a check sets the row.
#[test]
fn the_guides_menu_lists_the_guide_rows_g_vpdock() {
    for workspace in [
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
    ] {
        let mut state = dock_state(workspace, true);
        let width = 1400.0;
        let height = 900.0;
        let ctx = ctx(width, height);
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        let run = |state: &mut AppState, events: Vec<egui::Event>| {
            let mut sent: Vec<AppEvent> = Vec::new();
            let mut input = raw_input(width, height);
            input.events = events;
            let mut out = ctx.run_ui(input, |ui| {
                automation::begin_frame(ui.ctx());
                let _ = viewport_overlay::draw(ui, state, &mut sent, viewport);
            });
            out.textures_delta.clear();
            automation::snapshot(&ctx)
        };
        // The dock area takes some frames to settle its size and so the
        // place of `Guides ▾`; the place must then hold still.
        for _ in 0..4 {
            let _ = run(&mut state, Vec::new());
        }
        let first = run(&mut state, Vec::new());
        let at = centre_of(&first, "dock.guides");
        let again = run(&mut state, Vec::new());
        assert_eq!(
            centre_of(&again, "dock.guides"),
            at,
            "{workspace:?}: the dock moves between two idle frames"
        );
        let _ = run(&mut state, vec![egui::Event::PointerMoved(at)]);
        let _ = run(&mut state, vec![press(at, true)]);
        let _ = run(&mut state, vec![press(at, false)]);
        let open = run(&mut state, Vec::new());
        let expected: Vec<String> = {
            let mut ids: Vec<String> = viewport_overlay::GUIDES_ROWS
                .iter()
                .filter(|id| registry::row(id).unwrap().listed_in(workspace))
                .map(|id| (*id).to_owned())
                .collect();
            ids.sort_unstable();
            ids
        };
        assert!(!expected.is_empty(), "{workspace:?} lists a Guides row");
        assert_eq!(
            children(&open, "dock.guides"),
            expected,
            "{workspace:?}: Guides lists exactly the listed Guides rows"
        );
        let id = &expected[0];
        let row = registry::row(id).unwrap();
        let before = (row.get)(&state);
        let at = centre_of(&open, &format!("dock.guides.{id}"));
        let _ = run(&mut state, vec![egui::Event::PointerMoved(at)]);
        let _ = run(&mut state, vec![press(at, true)]);
        let _ = run(&mut state, vec![press(at, false)]);
        if RowState::of(&state, row).is_ready() {
            assert_ne!(
                (row.get)(&state),
                before,
                "{workspace:?}: a click on `dock.guides.{id}` sets the row"
            );
        }
    }
}

/// `Guides ▾` is a menu of checks: a click on a check leaves the menu
/// open, so a second click on a second row sets that row too. A click
/// outside the menu closes it.
#[test]
fn the_guides_menu_stays_open_for_a_second_click_g_vpdock() {
    let mut state = dock_state(Workspace::Toolpaths, true);
    let width = 1400.0;
    let height = 900.0;
    let ctx = ctx(width, height);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
    let run = |state: &mut AppState, events: Vec<egui::Event>| {
        let mut sent: Vec<AppEvent> = Vec::new();
        let mut input = raw_input(width, height);
        input.events = events;
        let mut out = ctx.run_ui(input, |ui| {
            automation::begin_frame(ui.ctx());
            let _ = viewport_overlay::draw(ui, state, &mut sent, viewport);
        });
        out.textures_delta.clear();
        automation::snapshot(&ctx)
    };
    let click = |state: &mut AppState, at: egui::Pos2| {
        let _ = run(state, vec![egui::Event::PointerMoved(at)]);
        let _ = run(state, vec![press(at, true)]);
        let _ = run(state, vec![press(at, false)]);
        let _ = run(state, Vec::new());
        run(state, Vec::new())
    };
    for _ in 0..4 {
        let _ = run(&mut state, Vec::new());
    }
    let at = centre_of(&run(&mut state, Vec::new()), "dock.guides");
    let open = click(&mut state, at);
    let ready: Vec<&'static str> = viewport_overlay::GUIDES_ROWS
        .iter()
        .copied()
        .filter(|id| {
            let row = registry::row(id).unwrap();
            row.listed_in(Workspace::Toolpaths) && RowState::of(&state, row).is_ready()
        })
        .collect();
    assert!(
        ready.len() >= 2,
        "non-vacuity: two Guides rows are ready: {ready:?}"
    );
    let mut flipped = Vec::new();
    let mut record = open;
    for id in &ready[..2] {
        let row = registry::row(id).unwrap();
        let before = (row.get)(&state);
        let at = centre_of(&record, &format!("dock.guides.{id}"));
        record = click(&mut state, at);
        assert_ne!(
            (row.get)(&state),
            before,
            "a click on `dock.guides.{id}` sets the row"
        );
        assert_eq!(
            record.widgets.get("dock.guides").and_then(|w| w.open),
            Some(true),
            "the Guides menu stays open after a click on `{id}`"
        );
        flipped.push(*id);
    }
    assert_eq!(flipped.len(), 2);
    // A click outside the menu (the top-left corner of the viewport, far
    // from the bottom dock) closes it.
    let closed = click(&mut state, egui::pos2(20.0, 20.0));
    assert_eq!(
        closed.widgets.get("dock.guides").and_then(|w| w.open),
        Some(false),
        "a click outside closes the Guides menu"
    );
}

/// §2.5 and the 320 pt rule: in each workspace the dock stays inside a
/// 320 x 600 viewport.
#[test]
fn the_dock_fits_a_320_pt_viewport_g_vpdock() {
    for workspace in [
        Workspace::Setup,
        Workspace::Toolpaths,
        Workspace::Simulation,
    ] {
        let mut state = dock_state(workspace, true);
        let (_, dock) = dock_frame(&mut state, 320.0, 600.0);
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 600.0));
        assert!(
            viewport.expand(0.5).contains_rect(dock),
            "{workspace:?}: the dock {dock:?} leaves the 320 pt viewport"
        );
    }
}

/// Four idle lanes; with `running`, the toolpath lane runs one job.
fn lanes(running: bool) -> [LaneSnapshot; 4] {
    let mut toolpath = LaneSnapshot::idle(ComputeLane::Toolpath);
    if running {
        toolpath.state = LaneState::Running;
        toolpath.current_job = Some("Adaptive 3D".to_owned());
    }
    [
        toolpath,
        LaneSnapshot::idle(ComputeLane::Analysis),
        LaneSnapshot::idle(ComputeLane::Job),
        LaneSnapshot::idle(ComputeLane::Reach),
    ]
}

/// Draw the status bar for one frame; give back the record and the events.
fn status_frame(
    ctx: &egui::Context,
    state: &AppState,
    lanes: &[LaneSnapshot; 4],
    events: Vec<egui::Event>,
) -> (UiAutomationSnapshot, Vec<AppEvent>) {
    let mut sent: Vec<AppEvent> = Vec::new();
    let mut input = raw_input(1400.0, 900.0);
    input.events = events;
    let mut out = ctx.run_ui(input, |ui| {
        automation::begin_frame(ui.ctx());
        let _ = status_bar::draw(ui, state, 0, lanes, &[], &mut sent);
    });
    out.textures_delta.clear();
    (automation::snapshot(ctx), sent)
}

/// Stage 6 P6: "Cancel all jobs" left the dock with `More`. The status
/// bar shows it while a lane runs, with the id `overlay_cancel_all`, and
/// a click sends `CancelCompute`. With every lane idle it is not shown.
#[test]
fn cancel_all_jobs_lives_in_the_status_bar_g_vpdock() {
    let state = AppState::new();
    let ctx = ctx(1400.0, 900.0);
    let (idle, _) = status_frame(&ctx, &state, &lanes(false), Vec::new());
    assert!(
        !idle.widgets.contains_key("overlay_cancel_all"),
        "Cancel all jobs shows with every lane idle"
    );
    let busy = lanes(true);
    let _ = status_frame(&ctx, &state, &busy, Vec::new());
    let (shown, _) = status_frame(&ctx, &state, &busy, Vec::new());
    let at = centre_of(&shown, "overlay_cancel_all");
    let _ = status_frame(&ctx, &state, &busy, vec![egui::Event::PointerMoved(at)]);
    let _ = status_frame(&ctx, &state, &busy, vec![press(at, true)]);
    let (_, sent) = status_frame(&ctx, &state, &busy, vec![press(at, false)]);
    assert!(
        sent.iter()
            .any(|event| matches!(event, AppEvent::Ui(UiCommand::CancelCompute(_)))),
        "a click on Cancel all jobs sends no CancelCompute: {} events",
        sent.len()
    );
    let dock = code_only(&source("src/ui/viewport_overlay.rs"));
    assert!(
        !dock.contains("CancelCompute") && !dock.contains("overlay_cancel_all"),
        "the dock holds a second Cancel all jobs button"
    );
}

// ── (h) View ▸ Display (Stage 6 P5) ──────────────────────────────────

/// The workspaces that draw the viewport.
const VIEWPORT_WORKSPACES: [Workspace; 3] = [
    Workspace::Setup,
    Workspace::Toolpaths,
    Workspace::Simulation,
];

/// A window of 1400 x 900 logical points.
fn menu_input(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        events,
        ..Default::default()
    }
}

/// Draw the real menu bar for one frame and give back the record.
fn menu_frame(
    ctx: &egui::Context,
    state: &AppState,
    events: Vec<egui::Event>,
) -> UiAutomationSnapshot {
    let mut sent: Vec<AppEvent> = Vec::new();
    let mut out = ctx.run_ui(menu_input(events), |ui| {
        automation::begin_frame(ui.ctx());
        menu_bar::draw(ui, state, &mut sent);
    });
    out.textures_delta.clear();
    automation::snapshot(ctx)
}

fn centre_of(snapshot: &UiAutomationSnapshot, id: &str) -> egui::Pos2 {
    snapshot
        .widgets
        .get(id)
        .unwrap_or_else(|| panic!("`{id}` is not recorded: {:?}", snapshot.widgets.keys()))
        .rect
        .center()
}

fn press(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Click the widget `id` of the last record; give back the record after
/// two more frames.
fn click_menu(ctx: &egui::Context, state: &AppState, id: &str) -> UiAutomationSnapshot {
    let at = centre_of(&automation::snapshot(ctx), id);
    let _ = menu_frame(ctx, state, vec![egui::Event::PointerMoved(at)]);
    let _ = menu_frame(ctx, state, vec![press(at, true)]);
    let _ = menu_frame(ctx, state, vec![press(at, false)]);
    let _ = menu_frame(ctx, state, Vec::new());
    menu_frame(ctx, state, Vec::new())
}

/// Open View ▸ Display in the real menu bar; give back the context and the
/// record.
fn open_display(state: &AppState) -> (egui::Context, UiAutomationSnapshot) {
    let ctx = ctx(1400.0, 900.0);
    let _ = menu_frame(&ctx, state, Vec::new());
    let view = click_menu(&ctx, state, "menu.view");
    assert_eq!(
        view.widgets.get("menu.view").and_then(|w| w.open),
        Some(true),
        "the View menu opens"
    );
    let display = click_menu(&ctx, state, "menu.view.display");
    assert_eq!(
        display
            .widgets
            .get("menu.view.display")
            .and_then(|w| w.open),
        Some(true),
        "View ▸ Display opens"
    );
    (ctx, display)
}

/// Open View ▸ Display ▸ `group` in the real menu bar and give back the
/// record.
fn open_display_group(state: &AppState, group: &str) -> UiAutomationSnapshot {
    let (ctx, _) = open_display(state);
    click_menu(&ctx, state, &format!("menu.view.display.{group}"))
}

/// The ids one level under `scope.` in the record.
fn children(snapshot: &UiAutomationSnapshot, scope: &str) -> Vec<String> {
    let prefix = format!("{scope}.");
    let mut out: Vec<String> = snapshot
        .widgets
        .keys()
        .filter_map(|id| id.strip_prefix(&prefix))
        .filter(|rest| !rest.contains('.'))
        .map(str::to_owned)
        .collect();
    out.sort_unstable();
    out
}

fn state_in(workspace: Workspace) -> AppState {
    let mut state = AppState::new();
    registry::switch_workspace(&mut state, workspace);
    state
}

/// For each workspace the items of View ▸ Display, as the real menu bar
/// records them, are exactly the registry rows that the workspace lists:
/// one submenu per group with two or more listed rows, one item per row,
/// the label of the row (no id text). A group with one listed row draws
/// that row as a direct item of Display, with no submenu (ruling L9); its
/// id is `menu.view.display.<slug(label)>`.
#[test]
fn view_display_lists_every_row_of_the_workspace_g_vpdock() {
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut direct_items = 0;
    for workspace in VIEWPORT_WORKSPACES {
        let state = state_in(workspace);
        let (_, display) = open_display(&state);
        let mut expected_top: Vec<String> = Vec::new();
        let mut items = 0;
        let check_item = |record: &UiAutomationSnapshot, id: &str, row: &registry::OverlayRow| {
            let widget = record
                .widgets
                .get(id)
                .unwrap_or_else(|| panic!("{workspace:?}: `{id}` is not recorded"));
            assert_eq!(widget.kind, WidgetKind::MenuItem, "`{id}`");
            assert_eq!(widget.label, row.label, "`{id}` shows the row label");
            assert!(
                !widget.label.contains('_'),
                "`{id}` shows id text: {}",
                widget.label
            );
        };
        for group in DockGroup::ALL {
            let rows: Vec<&registry::OverlayRow> = registry::rows_in_group(group)
                .filter(|row| row.listed_in(workspace))
                .collect();
            match rows.as_slice() {
                [] => continue,
                [row] => {
                    let slug = automation::slug(row.label);
                    let id = format!("menu.view.display.{slug}");
                    check_item(&display, &id, row);
                    expected_top.push(slug);
                    reached.insert(row.id);
                    direct_items += 1;
                }
                _ => {
                    let slug = automation::slug(actions::display_caption(group));
                    expected_top.push(slug.clone());
                    let scope = format!("menu.view.display.{slug}");
                    assert_eq!(
                        display.widgets.get(&scope).map(|w| w.kind),
                        Some(WidgetKind::Menu),
                        "{workspace:?}: `{scope}` is a submenu"
                    );
                    let record = open_display_group(&state, &slug);
                    let mut expected: Vec<String> =
                        rows.iter().map(|row| automation::slug(row.label)).collect();
                    expected.sort_unstable();
                    assert_eq!(
                        children(&record, &scope),
                        expected,
                        "{workspace:?}: `{scope}` records the rows of the group"
                    );
                    for row in &rows {
                        let id = format!("{scope}.{}", automation::slug(row.label));
                        check_item(&record, &id, row);
                        reached.insert(row.id);
                    }
                }
            }
            items += rows.len();
        }
        let listed = registry::rows()
            .iter()
            .filter(|row| row.listed_in(workspace))
            .count();
        assert_eq!(items, listed, "{workspace:?}: one item per listed row");
        // The top level of Display: the submenus and the direct items, and
        // nothing for a group with no row here.
        let mut top = children(&display, "menu.view.display");
        top.sort_unstable();
        expected_top.sort_unstable();
        assert_eq!(top, expected_top, "{workspace:?}: the top level of Display");
    }
    // Non-vacuity of ruling L9: the View group (the view cube row) is one
    // row in every viewport workspace.
    assert!(
        direct_items >= VIEWPORT_WORKSPACES.len(),
        "non-vacuity: {direct_items} direct items"
    );
    // Every row is listed in at least one workspace, so every row has its
    // View menu item.
    let all: BTreeSet<&str> = registry::rows().iter().map(|row| row.id).collect();
    assert_eq!(reached, all, "a registry row has no View ▸ Display item");
    assert!(
        all.len() >= 39,
        "non-vacuity: the registry lists {}",
        all.len()
    );
}

/// A row that cannot draw is unchecked and greyed, also with its flag on;
/// its reason is the hover of the disabled item. Reach in Toolpaths with
/// no finishing operation selected is the case.
#[test]
fn a_row_that_cannot_draw_is_unchecked_and_greyed_g_vpdock() {
    let mut state = state_in(Workspace::Toolpaths);
    let reach = registry::row("reach_map").unwrap();
    (reach.set)(&mut state, true);
    assert!((reach.get)(&state), "non-vacuity: the reach flag is on");
    let id = actions::ActionId::Overlay("reach_map");
    let now = RowState::of(&state, reach);
    assert!(
        !now.is_ready() && !now.draws(),
        "the fixture cannot draw Reach"
    );
    assert_eq!(
        actions::checked(id, &state, actions::Target::Selection),
        Some(false),
        "a row that cannot draw is unchecked"
    );
    let refusal = actions::enabled(id, &state, actions::Target::Selection)
        .expect_err("a row that cannot draw is greyed");
    assert_eq!(
        Some(refusal.as_ref()),
        now.reason(),
        "the reason is the row state's"
    );

    let slug = automation::slug(actions::display_caption(reach.group));
    let record = open_display_group(&state, &slug);
    let item = format!("menu.view.display.{slug}.{}", automation::slug(reach.label));
    assert!(!record.widgets[&item].enabled, "`{item}` is greyed");

    // A ready row: the item is on, and checked follows the flag.
    let gizmo = registry::row("orientation_gizmo").unwrap();
    let id = actions::ActionId::Overlay("orientation_gizmo");
    assert!(actions::enabled(id, &state, actions::Target::Selection).is_ok());
    for on in [true, false] {
        (gizmo.set)(&mut state, on);
        assert_eq!(
            actions::checked(id, &state, actions::Target::Selection),
            Some(on)
        );
    }
}

/// The keyed overlay rows (S, P, R, X) stay in the table as keys only. The
/// generated item reads its key from them. Readiness draws no viewport,
/// so its Display row is greyed with a reason.
#[test]
fn the_overlay_keys_stay_and_readiness_greys_display_g_vpdock() {
    let mut keyed: Vec<(&str, egui::Key)> = Vec::new();
    for row in actions::ACTIONS {
        if let actions::ActionId::Overlay(id) = row.id {
            assert_eq!(row.menu, actions::MenuId::None, "`{id}` is a key row");
            let key = row.keys.first().expect("a key row has a key");
            keyed.push((id, key.logical_key));
        }
    }
    assert_eq!(
        keyed,
        vec![
            ("stock_box", egui::Key::S),
            ("cutting_moves", egui::Key::P),
            ("rapids", egui::Key::R),
            ("collisions", egui::Key::X),
        ]
    );
    let display = actions::row(actions::ActionId::OverlayRows).expect("the Display row");
    assert_eq!(display.menu, actions::MenuId::View);
    assert_eq!(display.label(), "Display");
    assert!(display.keys.is_empty());

    let state = state_in(Workspace::Readiness);
    assert!(
        actions::enabled(
            actions::ActionId::OverlayRows,
            &state,
            actions::Target::Selection
        )
        .is_err(),
        "Readiness draws no viewport"
    );
    let ctx = ctx(1400.0, 900.0);
    let _ = menu_frame(&ctx, &state, Vec::new());
    let view = click_menu(&ctx, &state, "menu.view");
    let widget = view
        .widgets
        .get("menu.view.display")
        .expect("Readiness records the Display row");
    assert!(!widget.enabled, "Display is greyed in Readiness");
    assert_eq!(widget.kind, WidgetKind::MenuItem);
}

/// One owner: the registry rows are the list. `actions.rs` holds no
/// overlay label and names an overlay id only in the four key rows.
#[test]
fn the_action_table_holds_no_second_overlay_list_g_vpdock() {
    let table = code_only(&source("src/ui/actions.rs"));
    let registry_code = code_only(&source("src/ui/overlays/registry.rs"));
    assert!(
        table.contains("registry::rows_in_group(group)")
            && table.contains("row.listed_in(state.workspace)"),
        "View ▸ Display no longer reads the registry rows"
    );
    assert_eq!(
        table.matches("A::Overlay(\"").count(),
        4,
        "actions.rs names an overlay id outside the four key rows"
    );
    // A label that names another command of the table (File ▸ Direct
    // export ▸ "All toolpaths") is that command's own text, not a copy.
    let own: BTreeSet<&str> = actions::ACTIONS
        .iter()
        .filter(|row| !matches!(row.id, actions::ActionId::Overlay(_)))
        .map(actions::ActionRow::label)
        .collect();
    for row in registry::rows() {
        let label = format!("\"{}\"", source_text(row.label));
        assert!(
            registry_code.contains(&label),
            "non-vacuity: registry.rs holds the label {label}"
        );
        if own.contains(row.label) {
            continue;
        }
        assert!(
            !table.contains(&label),
            "actions.rs holds a second copy of the label {label}"
        );
    }
}

/// The label as the source writes it: a non-ASCII char as `\u{..}`.
fn source_text(label: &str) -> String {
    label
        .chars()
        .map(|c| {
            if c.is_ascii() {
                c.to_string()
            } else {
                format!("\\u{{{:X}}}", u32::from(c))
            }
        })
        .collect()
}

// ── (i) one primary home for each id (§2.1) ──────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Home {
    Eye,
    Legend,
    Inspector,
    SimDock,
    Dock,
    Guides,
    Menu,
}

/// The §2.1 table of `STAGE6_DESIGN.md`: each id, its primary home and
/// the source anchor in the file of that home. `None`: the home is the
/// View menu only (`orientation_gizmo`).
/// A source anchor: the file of a home and the text it holds.
type Anchor = Option<(&'static str, &'static str)>;

const HOMES: &[(&str, Home, Anchor)] = &[
    (
        "model",
        Home::Eye,
        Some(("src/ui/setup_panel.rs", "\"model\"")),
    ),
    (
        "stock_box",
        Home::Eye,
        Some(("src/ui/setup_panel.rs", "ViewAction::SetStockDisplay(")),
    ),
    (
        "stock_solid",
        Home::Eye,
        Some(("src/ui/setup_panel.rs", "ViewAction::SetStockDisplay(")),
    ),
    (
        "obstacles",
        Home::Eye,
        Some(("src/ui/properties/obstacles.rs", "\"obstacles\"")),
    ),
    (
        "alignment_pins",
        Home::Eye,
        Some(("src/ui/properties/mod.rs", "\"alignment_pins\"")),
    ),
    (
        "all_toolpaths",
        Home::Eye,
        Some(("src/ui/toolpath_panel.rs", "\"all_toolpaths\"")),
    ),
    (
        "cutting_moves",
        Home::Legend,
        Some((LEGEND, "\"cutting_moves\"")),
    ),
    ("rapids", Home::Legend, Some((LEGEND, "\"rapids\""))),
    (
        "entry_markers",
        Home::Legend,
        Some((LEGEND, "\"entry_markers\"")),
    ),
    (
        "tool_profile_ghost",
        Home::Legend,
        Some((LEGEND, "\"tool_profile_ghost\"")),
    ),
    ("span_entry", Home::Legend, Some((LEGEND, "\"span_entry\""))),
    (
        "span_lead_out",
        Home::Legend,
        Some((LEGEND, "\"span_lead_out\"")),
    ),
    (
        "span_link_bridge",
        Home::Legend,
        Some((LEGEND, "\"span_link_bridge\"")),
    ),
    (
        "span_dressup",
        Home::Legend,
        Some((LEGEND, "\"span_dressup\"")),
    ),
    (
        "move_colour_palette",
        Home::Legend,
        Some((LEGEND, "\"move_colour_palette\"")),
    ),
    (
        "move_colour_engagement",
        Home::Legend,
        Some((LEGEND, "\"move_colour_engagement\"")),
    ),
    (
        "move_colour_advance_per_tooth",
        Home::Legend,
        Some((LEGEND, "\"move_colour_advance_per_tooth\"")),
    ),
    ("collisions", Home::Legend, Some((LEGEND, "\"collisions\""))),
    (
        "reach_map",
        Home::Inspector,
        Some((MAP_ROW, "\"reach_map\"")),
    ),
    (
        "rest_heatmap",
        Home::Inspector,
        Some((MAP_ROW, "\"rest_heatmap\"")),
    ),
    (
        "area_regions",
        Home::Inspector,
        Some((MAP_ROW, "\"area_regions\"")),
    ),
    (
        "tier_map",
        Home::Inspector,
        Some(("src/ui/multitool_planner.rs", "\"tier_map\"")),
    ),
    (
        "pin_ghost",
        Home::Inspector,
        Some(("src/ui/properties/mod.rs", "\"pin_ghost\"")),
    ),
    (
        "simulated_stock",
        Home::SimDock,
        Some((DOCK, "\"simulated_stock\"")),
    ),
    (
        "stock_colour_solid",
        Home::SimDock,
        Some((DOCK, "\"stock_colour_solid\"")),
    ),
    (
        "stock_colour_deviation",
        Home::SimDock,
        Some((DOCK, "\"stock_colour_deviation\"")),
    ),
    (
        "stock_colour_by_height",
        Home::SimDock,
        Some((DOCK, "\"stock_colour_by_height\"")),
    ),
    (
        "tool_deflection",
        Home::SimDock,
        Some((DOCK, "\"tool_deflection\"")),
    ),
    (
        "generator_steps",
        Home::SimDock,
        Some((DOCK, "\"generator_steps\"")),
    ),
    (
        "active_step_highlight",
        Home::SimDock,
        Some((DOCK, "\"active_step_highlight\"")),
    ),
    ("grid", Home::Dock, Some((DOCK, "\"grid\""))),
    ("origin_axes", Home::Guides, Some((DOCK, "\"origin_axes\""))),
    ("datum", Home::Guides, Some((DOCK, "\"datum\""))),
    ("flip_axis", Home::Guides, Some((DOCK, "\"flip_axis\""))),
    ("curves", Home::Guides, Some((DOCK, "\"curves\""))),
    (
        "selection_outline",
        Home::Guides,
        Some((DOCK, "\"selection_outline\"")),
    ),
    (
        "selection_states",
        Home::Guides,
        Some((DOCK, "\"selection_states\"")),
    ),
    (
        "open_path_ends",
        Home::Guides,
        Some((DOCK, "\"open_path_ends\"")),
    ),
    (
        "boundary_outline",
        Home::Guides,
        Some((DOCK, "\"boundary_outline\"")),
    ),
    (
        "height_planes",
        Home::Guides,
        Some((DOCK, "\"height_planes\"")),
    ),
    ("orientation_gizmo", Home::Menu, None),
];

const DOCK: &str = "src/ui/viewport_overlay.rs";
const LEGEND: &str = "src/ui/overlays/legend_rail.rs";
const MAP_ROW: &str = "src/ui/properties/map_row.rs";

#[test]
fn each_id_has_one_primary_home_g_vpdock() {
    let mut seen: BTreeMap<&str, Home> = BTreeMap::new();
    for (id, home, _) in HOMES {
        assert!(
            seen.insert(id, *home).is_none(),
            "`{id}` has two homes in the table"
        );
    }
    let registry_ids: BTreeSet<&str> = registry::rows().iter().map(|row| row.id).collect();
    let table_ids: BTreeSet<&str> = seen.keys().copied().collect();
    assert_eq!(
        table_ids, registry_ids,
        "the home table and the registry differ"
    );

    // The §2.1 counts.
    let mut counts: BTreeMap<Home, usize> = BTreeMap::new();
    for home in seen.values() {
        *counts.entry(*home).or_default() += 1;
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            (Home::Eye, 6),
            (Home::Legend, 12),
            (Home::Inspector, 5),
            (Home::SimDock, 7),
            (Home::Dock, 1),
            (Home::Guides, 9),
            (Home::Menu, 1),
        ])
    );

    // Each built home holds its anchor.
    let mut anchors = 0;
    for (id, _, anchor) in HOMES {
        let Some((file, needle)) = anchor else {
            continue;
        };
        assert!(
            code_only(&source(file)).contains(needle),
            "`{id}`: its home {file} lost `{needle}`"
        );
        anchors += 1;
    }
    assert_eq!(anchors, 40, "non-vacuity: 40 ids have a built home");
}
