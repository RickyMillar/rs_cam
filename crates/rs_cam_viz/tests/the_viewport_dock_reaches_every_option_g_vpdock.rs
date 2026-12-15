//! G-VPDOCK: the viewport dock and the All viewport options catalogue reach
//! every registry row (viewport redesign, phase 2).
//!
//! The dock replaced the strip above the 3D view, and the catalogue replaced
//! the Overlays panel. These arms hold the promises the redesign made:
//!
//! - (a) every registry row has exactly one dock section, and the catalogue
//!   walks every section, so every row is reachable. DOCK_DECLUTTER
//!   (2026-10-29): every row has ONE dock home, the bar (`BAR_ROWS`, 6
//!   rows) or `More` (the other rows, under their section titles);
//! - (b) `More` is the one popover, and `Escape` closes one surface at a
//!   time;
//! - (c) the dock constructs the three commands the strip alone constructed;
//! - (d) Stage 6 P5: no row binds a bare or a shifted `O`, and the
//!   "Viewport options" row is gone (the dock "More" popup still opens the
//!   window until P6);
//! - (e) at a 320 pt viewport, the dock and `More` stay inside the
//!   viewport width;
//! - (f) R5c (the More menu review): `More` lists a row only in the
//!   workspaces where it can apply (`RowScope`). R6 (the operator rulings
//!   of 2026-10-30): 12 rows in Setup, 28 in Toolpaths, 29 in Simulation,
//!   of the 35; out of its scope a row is refused with a reason; the two
//!   rows with no renderer are gone; a section with no row there shows no
//!   title; the Scene section is one group per scene object;
//! - (g) R6 (ruling Q5): the context rail lists exactly the context rows
//!   whose precondition holds, a rail toggle and a `More` toggle give one
//!   state, and the rail never overlaps the dock;
//! - (h) Stage 6 P5: View ▸ Display, generated from the registry, lists in
//!   each workspace exactly the rows `listed_in` it; a row that cannot
//!   draw is unchecked and greyed with its reason as the hover; the
//!   action table holds no second list of overlay ids or labels;
//! - (i) Stage 6 §2.1: each id has ONE primary home, with a source anchor
//!   in the file of each home that is built.
//!
//! P6 deletes `More`, the catalogue and the context rail, and with them
//! the arms (a) to (c), (e) to (g) that pin them.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rs_cam_viz::compute::{ComputeLane, LaneSnapshot, LaneState};
use rs_cam_viz::state::overlays::{DockSection, OverlayPanelState};
use rs_cam_viz::state::{AppState, Workspace};
use rs_cam_viz::ui::actions;
use rs_cam_viz::ui::automation::{self, UiAutomationSnapshot, WidgetKind};
use rs_cam_viz::ui::overlays::context_rail;
use rs_cam_viz::ui::overlays::legend_rail::POPOVER_AREA_ID;
use rs_cam_viz::ui::overlays::panel::RowState;
use rs_cam_viz::ui::overlays::registry::{self, DockGroup};
use rs_cam_viz::ui::viewport_overlay::{self, BAR_ROWS, DOCK_AREA_ID};
use rs_cam_viz::ui::{AppEvent, menu_bar, tokens};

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

// ── (a) every row is reachable ───────────────────────────────────────

/// MOCKUPS §1 gives each row ONE dock home. R6: the home is the section of
/// the row's group (`OverlayRow::group`), so a new row names its home.
#[test]
fn every_registry_row_has_one_dock_home_g_vpdock() {
    let rows = registry::rows();
    assert!(
        rows.len() >= 39,
        "the registry lists only {} rows; this arm reads the wrong list",
        rows.len()
    );

    let mut homes: BTreeMap<&str, Vec<DockSection>> = BTreeMap::new();
    for section in DockSection::ALL {
        for row in registry::rows_in_section(section) {
            homes.entry(row.id).or_default().push(section);
        }
    }
    for row in rows {
        let found = homes.get(row.id).cloned().unwrap_or_default();
        assert_eq!(
            found,
            vec![registry::dock_section(row)],
            "row `{}` must have exactly one dock home; it is listed under {found:?}",
            row.id
        );
    }
    assert_eq!(
        homes.len(),
        rows.len(),
        "the dock sections do not cover the registry"
    );

    // The MOCKUPS §1 table, as it stood when the dock was built.
    let count = |section| registry::rows_in_section(section).count();
    assert_eq!(count(DockSection::View), 1, "View holds the view cube row");
    // R6 (2026-10-30): the Inspect section went. Scene holds 25 rows: the
    // 17 of R5c less Derived rest regions (deleted), plus 9 from Inspect
    // (the two model colours, the tier map, the By Area regions, the three
    // stock colours, collisions and the tool deflection). Paths holds 15:
    // the 13 of R5c plus Generator steps and Highlight active step.
    assert_eq!(count(DockSection::Scene), 25, "Scene holds 25 rows");
    assert_eq!(count(DockSection::Paths), 15, "Paths holds 15 rows");
    for (id, section) in [
        ("orientation_gizmo", DockSection::View),
        ("simulated_stock", DockSection::Scene),
        ("boundary_outline", DockSection::Scene),
        ("selection_states", DockSection::Scene),
        ("open_path_ends", DockSection::Scene),
        ("selection_outline", DockSection::Scene),
        ("move_colour_engagement", DockSection::Paths),
        ("all_toolpaths", DockSection::Paths),
        ("reach_map", DockSection::Scene),
        ("area_regions", DockSection::Scene),
        ("stock_colour_deviation", DockSection::Scene),
        ("tool_deflection", DockSection::Scene),
        ("generator_steps", DockSection::Paths),
        ("active_step_highlight", DockSection::Paths),
    ] {
        let row = registry::row(id).unwrap_or_else(|| panic!("row `{id}` is gone"));
        assert_eq!(registry::dock_section(row), section, "`{id}` moved section");
    }
    // Ruling Q1: the object groups, as data.
    for (id, group) in [
        ("model", DockGroup::Model),
        ("reach_map", DockGroup::Model),
        ("rest_heatmap", DockGroup::Model),
        ("tier_map", DockGroup::Model),
        ("area_regions", DockGroup::Model),
        ("simulated_stock", DockGroup::Stock),
        ("stock_colour_solid", DockGroup::Stock),
        ("stock_colour_deviation", DockGroup::Stock),
        ("stock_colour_by_height", DockGroup::Stock),
        ("tool_deflection", DockGroup::Tool),
        ("obstacles", DockGroup::Obstacles),
        ("alignment_pins", DockGroup::Pins),
        ("flip_axis", DockGroup::Pins),
        ("pin_ghost", DockGroup::Pins),
        ("origin_axes", DockGroup::Scene),
        ("datum", DockGroup::Scene),
        ("curves", DockGroup::Scene),
        ("selection_outline", DockGroup::Scene),
        ("selection_states", DockGroup::Scene),
        ("open_path_ends", DockGroup::Scene),
        ("boundary_outline", DockGroup::Scene),
    ] {
        assert_eq!(registry::row(id).unwrap().group, group, "`{id}` group");
    }

    // DOCK_DECLUTTER: the bar owns six rows (Grid, the two Stock rows
    // behind the Stock control, Cutting moves, Rapids, Collisions), each a
    // registry row; `More` lists the other 37 under their section titles.
    assert_eq!(
        BAR_ROWS,
        [
            "grid",
            "stock_box",
            "stock_solid",
            "cutting_moves",
            "rapids",
            "collisions"
        ]
    );
    for id in BAR_ROWS {
        assert!(
            registry::row(id).is_some(),
            "bar row `{id}` is not a registry row"
        );
    }
    let more = rows.iter().filter(|r| !BAR_ROWS.contains(&r.id)).count();
    assert_eq!(more + BAR_ROWS.len(), rows.len());
    assert_eq!(more, 35, "More holds 35 rows (41 less the 6 bar rows)");
}

/// The catalogue walks every section with the registry's own section list,
/// and `More` walks every section too, drawing each row the bar does not
/// own. So a row can never exist in the registry and be missing from the
/// dock or the catalogue.
#[test]
fn the_catalogue_and_more_walk_the_section_lists_g_vpdock() {
    let catalogue = code_only(&source("src/ui/overlays/panel.rs"));
    assert!(
        catalogue.contains("for section in DockSection::ALL")
            && catalogue.contains("registry::rows_in_section(section)"),
        "the catalogue no longer lists every section's rows"
    );
    assert!(
        !catalogue.contains("RunSimulation"),
        "the catalogue restores a Run Simulation route"
    );

    let dock = code_only(&source("src/ui/viewport_overlay.rs"));
    assert!(
        dock.contains("for section in DockSection::ALL"),
        "More no longer walks every section"
    );
    for section in ["View", "Paths"] {
        let call = format!("draw_remaining_rows(ui, state, events, DockSection::{section}");
        assert!(
            dock.contains(&call),
            "the {section} group no longer draws the rows it does not place itself"
        );
    }
    // R6: Scene walks every group of the registry and draws every row of
    // each group that `More` lists; a row of the bar is not listed.
    assert!(
        dock.contains("for group in DockGroup::ALL")
            && dock.contains("registry::rows_in_group(group)")
            && dock.contains("!BAR_ROWS.contains(&row.id) && row.listed_in(ws)"),
        "More no longer walks the Scene groups, or no longer skips the bar rows"
    );
    // The bar, in the ruled order: the display mode, Grid, Stock, Cutting
    // moves, Rapids, Collisions, then More.
    let bar_at = dock.find("fn dock_bar(").expect("the bar is gone");
    let bar = &dock[bar_at..];
    let mut at = 0;
    for needle in [
        "panel::draw_display_mode(ui, state)",
        "bar_toggle(ui, state, \"grid\")",
        "panel::draw_stock_display(ui, state)",
        "bar_toggle(ui, state, \"cutting_moves\")",
        "bar_toggle(ui, state, \"rapids\")",
        "bar_toggle(ui, state, \"collisions\")",
        "\"More \\u{25B4}\"",
    ] {
        let found = bar[at..]
            .find(needle)
            .unwrap_or_else(|| panic!("the bar lost `{needle}` or its order"));
        at += found + needle.len();
    }
    // The section popovers went: no section button, no section state.
    let state = code_only(&source("src/state/overlays.rs"));
    assert!(
        !state.contains("open_section") && !dock.contains("toggle_section"),
        "a section popover is back"
    );
}

// ── (b) More is the one popover ──────────────────────────────────────

#[test]
fn more_is_the_one_popover_g_vpdock() {
    let mut overlays = OverlayPanelState::new();
    assert!(!overlays.more_open, "the dock opens closed");
    overlays.toggle_more();
    assert!(overlays.more_open);
    overlays.toggle_more();
    assert!(!overlays.more_open, "More again closes it");

    // Escape closes More first, then the catalogue, then nothing.
    overlays.open = true;
    overlays.toggle_more();
    assert!(overlays.close_one_for_escape());
    assert!(!overlays.more_open);
    assert!(overlays.open, "the first Escape closes More only");
    assert!(overlays.close_one_for_escape());
    assert!(!overlays.open, "the second Escape closes the catalogue");
    assert!(
        !overlays.close_one_for_escape(),
        "with nothing open, Escape keeps its workspace meaning"
    );
}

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

// ── (c) the three commands ───────────────────────────────────────────

/// `ToggleProjection`, `ToggleShowAllToolpaths` and `CancelCompute` had the
/// strip as their ONLY GUI constructor. The dock took each one over in the
/// same change (inventory §1.8, §5.4). R5b: the projection toggle under the
/// view cube (`ui/view_cube.rs`) now constructs `ToggleProjection`.
#[test]
fn the_dock_constructs_the_three_strip_commands_g_vpdock() {
    let dock = code_only(&source("src/ui/viewport_overlay.rs"));
    assert!(
        dock.contains("pub fn draw(") && dock.contains("DockSection::ALL"),
        "non-vacuity: the dock file no longer holds the dock"
    );
    let cube = code_only(&source("src/ui/view_cube.rs"));
    assert!(
        cube.contains("pub fn draw_toggle("),
        "non-vacuity: the view cube file no longer holds the toggle"
    );
    assert!(
        cube.contains("AppEvent::Ui(UiCommand::ToggleProjection(NoArgs))"),
        "the view cube toggle no longer constructs UiCommand::ToggleProjection"
    );
    for command in ["ToggleShowAllToolpaths", "CancelCompute"] {
        let needle = format!("AppEvent::Ui(UiCommand::{command}(NoArgs))");
        assert!(
            dock.contains(&needle),
            "the dock no longer constructs UiCommand::{command}; its row in \
             ui_command.rs claims a GUI reach that nothing makes"
        );
    }
    assert!(
        dock.contains("\"overlay_cancel_all\"") && dock.contains("\"overlay_collision_check\""),
        "the two automation ids the smoke harness reads left the dock"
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

// ── (e) the dock fits a 320 pt viewport ──────────────────────────────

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

/// A lane set with one running job, so the dock also draws its compute
/// activity and the `Cancel all jobs` button: the widest dock.
fn busy_lanes() -> [LaneSnapshot; 4] {
    let mut toolpath = LaneSnapshot::idle(ComputeLane::Toolpath);
    toolpath.state = LaneState::Running;
    toolpath.current_job = Some("Adaptive 3D".to_owned());
    [
        toolpath,
        LaneSnapshot::idle(ComputeLane::Analysis),
        LaneSnapshot::idle(ComputeLane::Job),
        LaneSnapshot::idle(ComputeLane::Reach),
    ]
}

/// Run a few passes (an `Area` sizes itself on its first pass) and give
/// back the rect of each area.
fn render_dock(
    state: &mut AppState,
    viewport: egui::Rect,
) -> (Option<egui::Rect>, Option<egui::Rect>) {
    let ctx = ctx(viewport.width(), viewport.height());
    let lanes = busy_lanes();
    let mut events: Vec<AppEvent> = Vec::new();
    for _ in 0..3 {
        let mut output = ctx.run_ui(raw_input(viewport.width(), viewport.height()), |ui| {
            viewport_overlay::draw(ui, state, &lanes, &mut events, viewport);
        });
        output.textures_delta.clear();
    }
    ctx.memory(|m| {
        (
            m.area_rect(egui::Id::new(DOCK_AREA_ID)),
            m.area_rect(egui::Id::new(POPOVER_AREA_ID)),
        )
    })
}

fn assert_inside(name: &str, rect: egui::Rect, viewport: egui::Rect) {
    assert!(
        rect.left() >= viewport.left() - 0.5 && rect.right() <= viewport.right() + 0.5,
        "{name} overflows a {} pt viewport horizontally: {rect:?}",
        viewport.width()
    );
    assert!(rect.width() > 1.0, "{name} drew nothing: {rect:?}");
}

#[test]
fn the_dock_fits_a_320_pt_viewport_g_vpdock() {
    let viewport = egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(rs_cam_viz::ui::overlays::panel::MIN_VIEWPORT_WIDTH, 600.0),
    );

    // DOCK_DECLUTTER: the bar wraps to a second line at 320 pt; it never
    // hides a control.
    let mut state = AppState::new();
    let (dock, popover) = render_dock(&mut state, viewport);
    let dock = dock.expect("the dock area never drew");
    assert_inside("the dock", dock, viewport);
    assert!(popover.is_none(), "a popover drew with More closed");

    let mut state = AppState::new();
    state.overlays.more_open = true;
    let (dock, popover) = render_dock(&mut state, viewport);
    assert_inside(
        "the dock",
        dock.expect("the dock area never drew"),
        viewport,
    );
    let popover = popover.unwrap_or_else(|| panic!("More never drew"));
    assert_inside("the More popover", popover, viewport);
}

// ── (f) the More menu review ─────────────────────────────────────────

#[test]
fn more_lists_a_row_only_where_it_can_apply_g_vpdock() {
    let listed = |ws: Workspace| -> Vec<&'static str> {
        registry::rows()
            .iter()
            .filter(|r| !BAR_ROWS.contains(&r.id) && r.listed_in(ws))
            .map(|r| r.id)
            .collect()
    };
    let (setup, toolpaths, simulation) = (
        listed(Workspace::Setup),
        listed(Workspace::Toolpaths),
        listed(Workspace::Simulation),
    );
    // R6: Setup lost the 11 Paths rows (ruling Q3) and the selection
    // outline (ruling Q6).
    assert_eq!(setup.len(), 12, "Setup: {setup:?}");
    assert_eq!(toolpaths.len(), 28, "Toolpaths: {toolpaths:?}");
    assert_eq!(simulation.len(), 29, "Simulation: {simulation:?}");
    // Ruling Q4: the two rows with no renderer are gone, from the registry
    // and so from the MCP overlay ids.
    for id in ["planner_islands", "derived_rest_regions"] {
        assert!(registry::row(id).is_none(), "`{id}` is back");
    }
    for id in [
        "simulated_stock",
        "tool_deflection",
        "stock_colour_solid",
        "stock_colour_deviation",
        "stock_colour_by_height",
        "generator_steps",
        "active_step_highlight",
    ] {
        assert!(simulation.contains(&id), "`{id}` is listed in Simulation");
        assert!(
            !toolpaths.contains(&id) && !setup.contains(&id),
            "`{id}` only in Simulation"
        );
    }
    for id in [
        "reach_map",
        "rest_heatmap",
        "tier_map",
        "area_regions",
        "selection_outline",
    ] {
        assert!(toolpaths.contains(&id), "`{id}` is listed in Toolpaths");
        assert!(
            !simulation.contains(&id) && !setup.contains(&id),
            "`{id}` only in Toolpaths"
        );
    }
    assert!(
        !simulation.contains(&"model"),
        "the model is replaced in Simulation"
    );
    // Ruling Q3: no Paths row in Setup, so Paths shows no title there.
    assert_eq!(
        viewport_overlay::more_rows(Workspace::Setup, DockSection::Paths),
        0
    );
    assert!(viewport_overlay::more_rows(Workspace::Toolpaths, DockSection::Paths) > 0);
    // A group with no row in a workspace shows no caption: the Stock and
    // the Tool groups have rows in More in Simulation only.
    for group in [DockGroup::Stock, DockGroup::Tool] {
        assert_eq!(
            viewport_overlay::more_rows_in_group(Workspace::Setup, group),
            0
        );
        assert!(viewport_overlay::more_rows_in_group(Workspace::Simulation, group) > 0);
    }
    // Out of scope a row is refused with a reason; the view cube row is
    // always ready, so it is the control.
    let mut state = AppState::new();
    state.workspace = Workspace::Toolpaths;
    assert!(
        registry::row("orientation_gizmo")
            .unwrap()
            .precondition(&state)
            .is_ready()
    );
    let mut setup_state = AppState::new();
    setup_state.workspace = Workspace::Setup;
    for id in ["reach_map", "entry_markers", "selection_outline"] {
        let pre = registry::row(id).unwrap().precondition(&setup_state);
        assert!(!pre.is_ready(), "`{id}` refuses in Setup");
    }
    // Ruling Q3: the bar keeps Cutting moves and Rapids, greyed in Setup
    // with the ruled reason.
    for id in ["cutting_moves", "rapids"] {
        let pre = registry::row(id).unwrap().precondition(&setup_state);
        assert_eq!(
            pre.reason(),
            Some("toolpaths draw in Toolpaths and Simulation"),
            "`{id}` in Setup"
        );
    }
}

// ── (g) the context rail ─────────────────────────────────────────────

/// A state in Setup whose two pins do not key, so the wrong-orientation
/// ghost (a context row) can draw.
fn unkeyed_pin_state() -> AppState {
    use rs_cam_core::compute::alignment_pins::AlignmentPin;
    let mut state = AppState::new();
    let stock = state.session().stock_config().clone();
    let (x0, x1, y) = (0.15 * stock.x, 0.85 * stock.x, 0.5 * stock.y);
    let _ = state
        .apply(rs_cam_core::session::Command::SetAlignmentPins(
            rs_cam_core::session::SetAlignmentPinsArgs {
                pins: vec![AlignmentPin::new(x0, y, 6.0), AlignmentPin::new(x1, y, 6.0)],
            },
        ))
        .unwrap();
    registry::switch_workspace(&mut state, rs_cam_viz::state::Workspace::Setup);
    state
}

#[test]
fn the_context_rail_lists_the_ready_context_rows_g_vpdock() {
    // The ruled context rows, held by the `context` field.
    let context: Vec<&str> = registry::rows()
        .iter()
        .filter(|r| r.context)
        .map(|r| r.id)
        .collect();
    let mut expected = vec![
        "reach_map",
        "rest_heatmap",
        "tier_map",
        "area_regions",
        "stock_colour_deviation",
        "generator_steps",
        "pin_ghost",
        "tool_deflection",
    ];
    let mut got = context.clone();
    expected.sort_unstable();
    got.sort_unstable();
    assert_eq!(got, expected, "the context rows");

    // The rail lists exactly the context rows whose precondition holds.
    for state in [AppState::new(), unkeyed_pin_state()] {
        let chips: Vec<&str> = context_rail::chips(&state).iter().map(|r| r.id).collect();
        let ready: Vec<&str> = registry::rows()
            .iter()
            .filter(|r| r.context && r.precondition(&state).is_ready())
            .map(|r| r.id)
            .collect();
        assert_eq!(chips, ready);
    }
    let state = unkeyed_pin_state();
    let chips: Vec<&str> = context_rail::chips(&state).iter().map(|r| r.id).collect();
    assert!(
        chips.contains(&"pin_ghost"),
        "non-vacuity: the unkeyed pins give the ghost chip: {chips:?}"
    );
    // The chip goes when the precondition stops holding; the flag stays.
    let mut gone = unkeyed_pin_state();
    let flag_before = gone.viewport.show_pin_ghost;
    let _ = gone
        .apply(rs_cam_core::session::Command::SetAlignmentPins(
            rs_cam_core::session::SetAlignmentPinsArgs { pins: Vec::new() },
        ))
        .unwrap();
    assert!(
        !context_rail::chips(&gone)
            .iter()
            .any(|r| r.id == "pin_ghost"),
        "the ghost chip stays with no pin"
    );
    assert_eq!(
        gone.viewport.show_pin_ghost, flag_before,
        "the flag keeps its value"
    );
    assert_eq!(gone.workspace, Workspace::Setup);
}

#[test]
fn a_rail_toggle_and_a_more_toggle_give_one_state_g_vpdock() {
    let mut state = unkeyed_pin_state();
    let ghost = registry::row("pin_ghost").unwrap();
    let before = (ghost.get)(&state);
    context_rail::toggle(&mut state, ghost);
    assert_ne!((ghost.get)(&state), before, "the rail toggles the flag");
    // `More` writes through `set_overlay`; the rail reads the same flag.
    registry::set_overlay(&mut state, ghost, before);
    assert_eq!((ghost.get)(&state), before);
    assert!(
        context_rail::chip_text(&state, ghost).ends_with(ghost.label),
        "the chip names the row"
    );

    // A radio member goes off to the plain choice of its surface.
    let deviation = registry::row("stock_colour_deviation").unwrap();
    let solid = registry::row("stock_colour_solid").unwrap();
    registry::set_overlay(&mut state, deviation, true);
    context_rail::toggle(&mut state, deviation);
    assert!((solid.get)(&state) && !(deviation.get)(&state));
    // A model colour goes off to the plain model.
    let rest = registry::row("rest_heatmap").unwrap();
    registry::set_overlay(&mut state, rest, true);
    context_rail::toggle(&mut state, rest);
    assert!(!(rest.get)(&state));
}

#[test]
fn the_context_rail_never_overlaps_the_dock_g_vpdock() {
    for (width, height) in [(1400.0, 900.0), (480.0, 600.0), (320.0, 600.0)] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        let mut state = unkeyed_pin_state();
        let ctx = ctx(width, height);
        let lanes = busy_lanes();
        let mut events: Vec<AppEvent> = Vec::new();
        for _ in 0..3 {
            let mut output = ctx.run_ui(raw_input(width, height), |ui| {
                viewport_overlay::draw(ui, &mut state, &lanes, &mut events, viewport);
            });
            output.textures_delta.clear();
        }
        let (dock, rail) = ctx.memory(|m| {
            (
                m.area_rect(egui::Id::new(DOCK_AREA_ID)),
                m.area_rect(egui::Id::new(context_rail::CONTEXT_AREA_ID)),
            )
        });
        let dock = dock.expect("the dock never drew");
        let rail = rail.unwrap_or_else(|| panic!("non-vacuity: the rail never drew at {width}"));
        assert!(
            !rail.intersects(dock),
            "the context rail {rail:?} overlaps the dock {dock:?} at {width} x {height}"
        );
        assert_inside("the context rail", rail, viewport);
    }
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

/// Open View ▸ Display ▸ `group` in the real menu bar and give back the
/// record.
fn open_display_group(state: &AppState, group: &str) -> UiAutomationSnapshot {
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
/// one submenu per group with a listed row, one item per row, the label
/// of the row (no id text).
#[test]
fn view_display_lists_every_row_of_the_workspace_g_vpdock() {
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    for workspace in VIEWPORT_WORKSPACES {
        let state = state_in(workspace);
        let mut expected_groups: Vec<String> = Vec::new();
        let mut items = 0;
        for group in DockGroup::ALL {
            let rows: Vec<&registry::OverlayRow> = registry::rows_in_group(group)
                .filter(|row| row.listed_in(workspace))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let slug = automation::slug(actions::display_caption(group));
            expected_groups.push(slug.clone());
            let scope = format!("menu.view.display.{slug}");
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
                let widget = &record.widgets[&id];
                assert_eq!(widget.kind, WidgetKind::MenuItem, "`{id}`");
                assert_eq!(widget.label, row.label, "`{id}` shows the row label");
                assert!(
                    !widget.label.contains('_'),
                    "`{id}` shows id text: {}",
                    widget.label
                );
                reached.insert(row.id);
            }
            items += rows.len();
        }
        let listed = registry::rows()
            .iter()
            .filter(|row| row.listed_in(workspace))
            .count();
        assert_eq!(items, listed, "{workspace:?}: one item per listed row");
        // No submenu for a group with no row here.
        let record = open_display_group(&state, &expected_groups[0]);
        let mut groups = children(&record, "menu.view.display");
        groups.sort_unstable();
        let mut want = expected_groups.clone();
        want.sort_unstable();
        assert_eq!(groups, want, "{workspace:?}: the Display groups");
    }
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
/// View menu only (`orientation_gizmo`), or P6 builds it (the SimDock
/// block and the "Guides" menu).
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
    ("simulated_stock", Home::SimDock, None),
    ("stock_colour_solid", Home::SimDock, None),
    ("stock_colour_deviation", Home::SimDock, None),
    ("stock_colour_by_height", Home::SimDock, None),
    ("tool_deflection", Home::SimDock, None),
    ("generator_steps", Home::SimDock, None),
    ("active_step_highlight", Home::SimDock, None),
    (
        "grid",
        Home::Dock,
        Some((
            "src/ui/viewport_overlay.rs",
            "bar_toggle(ui, state, \"grid\")",
        )),
    ),
    ("origin_axes", Home::Guides, None),
    ("datum", Home::Guides, None),
    ("flip_axis", Home::Guides, None),
    ("curves", Home::Guides, None),
    ("selection_outline", Home::Guides, None),
    ("selection_states", Home::Guides, None),
    ("open_path_ends", Home::Guides, None),
    ("boundary_outline", Home::Guides, None),
    ("height_planes", Home::Guides, None),
    ("orientation_gizmo", Home::Menu, None),
];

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
    assert_eq!(anchors, 24, "non-vacuity: 24 ids have a built home");
}
