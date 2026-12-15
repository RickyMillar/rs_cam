//! The viewport dock: a floating bar at the bottom centre of the 3D view,
//! with the target line above it. The legend is a separate area in the
//! bottom-right corner (`crate::ui::overlays::legend_rail`); it never
//! covers the dock.
//!
//! GUI fix plan Stage 6 (`planning/ui_flow_review_2026-12-11/STAGE6_DESIGN.md`
//! §2.5): a viewport control lives with the thing it changes. The dock
//! holds the global view controls only, each with a label before it:
//!
//! - Setup, Toolpaths: "Look" (Wireframe · Shaded · Edges, only with a 3D
//!   model), "Stock" (Off · Box · Solid), Grid, "Guides ▾".
//! - Simulation: "Stock", Grid, "Guides ▾"; then a second line, the
//!   simulation block: Simulated stock (its opacity slider beside it),
//!   "Colour", Tool deflection, Generator steps (Active step beside it).
//! - Readiness: no bar.
//!
//! The bar is one `horizontal_wrapped` layout, so it is at most two lines
//! in a wide viewport and wraps in a narrow one (Stage 6 ruling L10).
//!
//! The other rows have their homes on the object eyes, the legend chips
//! and the inspector map rows. View ▸ Display lists every row too.
//!
//! The dock is an `egui::Area`, not a panel, so it takes no width from the
//! 3D view. It takes pointer input only inside its own rect: a drag that
//! starts outside it orbits the camera as before.
//!
//! ## Rules
//!
//! - Every overlay write goes through `registry::set_overlay`, through the
//!   shared row renderer in `panel.rs`, or through a registry setter.
//! - A control draws only where its row is `listed_in` the workspace, so
//!   every dock control works. A reason is a hover, never a second line.
//! - The draw loop writes no core state and starts no compute.
//! - A row's state is derived each frame from live state
//!   (`panel::RowState`, `overlays::live`). The dock stores no copy of it.
//! - A `Compute & show` result applies only when the target and the mode
//!   still match the request (`panel::settle_pending_show`).

use super::AppEvent;
use crate::state::selection::Selection;
use crate::state::{AppState, Workspace};
use crate::ui::automation;
use crate::ui::components::text;
use crate::ui::overlays::legend_rail;
use crate::ui::overlays::panel;
use crate::ui::overlays::registry;
use crate::ui::tokens;

/// The egui id of the dock area. It also holds the target line.
pub const DOCK_AREA_ID: &str = "viewport_dock";

/// The rows of the "Guides ▾" menu, in menu order (§2.1, home Guides).
pub const GUIDES_ROWS: [&str; 9] = [
    "origin_axes",
    "datum",
    "flip_axis",
    "curves",
    "selection_outline",
    "selection_states",
    "open_path_ends",
    "boundary_outline",
    "height_planes",
];

/// The stock colour rows of the simulation block, with the word of each.
pub const STOCK_COLOUR_ROWS: [(&str, &str); 3] = [
    ("stock_colour_solid", "Solid"),
    ("stock_colour_deviation", "Deviation"),
    ("stock_colour_by_height", "By height"),
];

/// The dock's side gutter: the space kept free between the dock and each
/// side of the viewport.
pub const DOCK_GUTTER: f32 = tokens::SPACE_5;

/// The highest share of the viewport height that the target line and the
/// dock bar may take together. The phase 4 sentry
/// measures the stack at 320 × 600 pt against this budget.
pub const DOCK_STACK_MAX_HEIGHT_FRACTION: f32 = 0.6;

/// The target line above the dock bar (MOCKUPS §2).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: Selection::Toolpath)"
)]
pub fn target_text(state: &AppState) -> String {
    let numbered = |id: crate::state::toolpath::ToolpathId| {
        state
            .session()
            .toolpath_configs()
            .iter()
            .enumerate()
            .find(|(_, tc)| tc.id == id)
            .map(|(index, tc)| format!("#{} {}", index + 1, tc.name))
    };
    let none = || "Target: none \u{2014} select an operation".to_owned();
    match state.workspace {
        Workspace::Setup => state
            .active_setup_index()
            .map_or_else(none, |index| format!("Target: setup {}", index + 1)),
        Workspace::Simulation => state
            .simulation
            .focused_toolpath()
            .and_then(numbered)
            .map_or_else(none, |text| format!("Target: {text} (playback)")),
        Workspace::Toolpaths | Workspace::Readiness => match *state.focus() {
            Selection::Toolpath(id) => {
                numbered(id).map_or_else(none, |text| format!("Target: {text}"))
            }
            _ => none(),
        },
    }
}

/// What the dock did with the pointer this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DockOutcome {
    /// A click outside the legend popover closed it. The viewport does not
    /// also select with that click (MOCKUPS §12, Q1).
    pub closed_popover_on_click: bool,
}

/// Draw the dock, the target line and the legend over `viewport_rect`.
pub fn draw(
    ui: &mut egui::Ui,
    state: &mut AppState,
    events: &mut Vec<AppEvent>,
    viewport_rect: egui::Rect,
) -> DockOutcome {
    let ctx = ui.ctx().clone();
    // Two settles before anything draws, so the dock, the legend and the
    // viewport callback that the frame builds after the dock all read one
    // state. Both write view state only; neither starts compute.
    registry::settle_exclusive_surfaces(state);
    panel::settle_pending_show(state);
    let outcome = DockOutcome {
        closed_popover_on_click: legend_rail::close_on_outside_click(&ctx, state),
    };
    let max_width = (viewport_rect.width() - 2.0 * DOCK_GUTTER).max(1.0);

    let bar = egui::Area::new(egui::Id::new(DOCK_AREA_ID))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(egui::pos2(
            viewport_rect.center().x,
            viewport_rect.max.y - tokens::SPACE_3,
        ))
        .constrain_to(viewport_rect)
        .show(&ctx, |ui| {
            ui.set_max_width(max_width);
            ui.spacing_mut().item_spacing.y = tokens::SPACE_2;
            let target = target_text(state);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(target.as_str())
                        .size(tokens::SIZE_CAPTION)
                        .color(tokens::TEXT_MUTED),
                )
                .truncate(),
            )
            .on_hover_text(target.as_str());
            if state.workspace != Workspace::Readiness {
                dock_bar(ui, state);
            }
        });
    // The legend reads the dock rect of THIS frame, so it can never sit on
    // the dock bar.
    legend_rail::draw(&ctx, state, viewport_rect, bar.response.rect);
    panel::draw_rest_confirm(&ctx, state, events);
    outcome
}

/// The bar of §2.5. Every toggle is the row's own control
/// (`panel::draw_control`): its precondition, its reason on hover and its
/// workspace default stay the row's.
fn dock_bar(ui: &mut egui::Ui, state: &mut AppState) {
    egui::Frame::default()
        .fill(tokens::SURFACE_OVERLAY)
        .stroke(egui::Stroke::new(1.0, tokens::HAIRLINE))
        .corner_radius(tokens::RADIUS_MD)
        .shadow(tokens::SHADOW_OVERLAY)
        .inner_margin(egui::Margin::same(tokens::SPACE_2 as i8))
        .show(ui, |ui| {
            // UI flow review Stage 0: the dock controls record as
            // `dock.<row id>`.
            let _scope = automation::Scope::enter(ui.ctx(), "dock");
            ui.horizontal_wrapped(|ui| {
                if shows_look(state) {
                    ui.label(text::caption("Look"));
                    panel::draw_display_mode(ui, state);
                    ui.separator();
                }
                ui.label(text::caption("Stock"));
                panel::draw_stock_display(ui, state);
                ui.separator();
                if let Some(grid) = listed(state, "grid") {
                    panel::draw_control(ui, state, grid, grid.label);
                    ui.separator();
                }
                guides_menu(ui, state);
                if state.workspace == Workspace::Simulation {
                    // Ruling L10: the simulation block is the second line
                    // of the same wrapping layout, not a stack of rows.
                    ui.end_row();
                    simulation_block(ui, state);
                }
            });
        });
}

/// The registry row `id` when it can apply in the current workspace.
fn listed(state: &AppState, id: &str) -> Option<&'static registry::OverlayRow> {
    registry::row(id).filter(|row| row.listed_in(state.workspace))
}

/// True when the bar shows the Look control: not in Simulation (the
/// simulated stock replaces the model there), and only with a 3D model.
fn shows_look(state: &AppState) -> bool {
    state.workspace != Workspace::Simulation
        && state
            .session()
            .models()
            .iter()
            .any(|model| model.mesh.is_some())
}

/// The "Guides ▾" menu: one check per Guides row that can apply here. A
/// menu of checks stays open after a click, so the operator can set two
/// rows in one visit; a click outside or Escape closes it.
fn guides_menu(ui: &mut egui::Ui, state: &mut AppState) {
    let rows: Vec<&'static registry::OverlayRow> = GUIDES_ROWS
        .iter()
        .filter_map(|id| listed(state, id))
        .collect();
    if rows.is_empty() {
        return;
    }
    automation::check_menu_button(
        ui,
        "guides",
        automation::WidgetKind::Menu,
        "Guides \u{25BE}",
        |ui| {
            for row in rows {
                panel::draw_control(ui, state, row, row.label);
            }
        },
    );
}

/// The simulation block (§2.5, ruling L10): the layers that exist only in
/// Simulation, in one line of the caller's wrapping layout. A child control
/// sits beside its parent, not one step in under it.
fn simulation_block(ui: &mut egui::Ui, state: &mut AppState) {
    if let Some(row) = listed(state, "simulated_stock") {
        panel::draw_control(ui, state, row, row.label);
        panel::draw_stock_opacity(ui, state);
        ui.separator();
    }
    panel::colour_segments(
        ui,
        state,
        "Colour",
        "stock_colour",
        "The colour of the simulated stock.",
        &STOCK_COLOUR_ROWS,
    );
    ui.separator();
    if let Some(row) = listed(state, "tool_deflection") {
        panel::draw_control(ui, state, row, row.label);
    }
    // Ruling Q2: Active step is a child of Generator steps. It shows
    // beside its parent, only while Generator steps is on.
    if let Some(steps) = listed(state, "generator_steps") {
        panel::draw_control(ui, state, steps, steps.label);
        if (steps.get)(state)
            && let Some(child) = listed(state, "active_step_highlight")
        {
            panel::draw_control(ui, state, child, "Active step");
        }
    }
}
