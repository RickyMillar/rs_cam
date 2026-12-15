//! The menu bar. Each menu draws its items from the one action table
//! (`ui/actions.rs`); this file holds the eight menus and no item.

use super::AppEvent;
use super::actions::{self, ActionId, KeyScope, MenuId};
use super::automation::{self, WidgetKind};
use crate::state::AppState;

pub fn draw(ui: &mut egui::Ui, state: &AppState, events: &mut Vec<AppEvent>) {
    // The keys of every workspace: open, save, export, undo and redo.
    actions::dispatch_keys(ui.ctx(), state, KeyScope::Global, events);

    egui::Panel::top("menu_bar").show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            let _scope = automation::Scope::enter(ui.ctx(), "menu");
            automation::menu_button(ui, "", WidgetKind::Menu, "File", |ui| {
                actions::menu_items(ui, MenuId::File, state, events);
            });
            automation::menu_button(ui, "", WidgetKind::Menu, "Edit", |ui| {
                actions::menu_items(ui, MenuId::Edit, state, events);
            });
            automation::menu_button(ui, "", WidgetKind::Menu, "Toolpath", |ui| {
                actions::menu_items(ui, MenuId::Toolpath, state, events);
            });
            automation::menu_button(ui, "", WidgetKind::Menu, "Tools", |ui| {
                actions::menu_items(ui, MenuId::Tools, state, events);
            });
            // Built from `Workspace::ALL`, the same list the switcher bar
            // reads, so a workspace cannot reach one surface and miss the
            // other (G-WSMENU, 2026-09-10).
            automation::menu_button(ui, "", WidgetKind::Menu, "Workspace", |ui| {
                for target in crate::state::Workspace::ALL {
                    actions::menu_item(ui, ActionId::Workspace(target), state, events);
                }
            });
            automation::menu_button(ui, "", WidgetKind::Menu, "Simulation", |ui| {
                actions::menu_items(ui, MenuId::Simulation, state, events);
            });
            automation::menu_button(ui, "", WidgetKind::Menu, "View", |ui| {
                actions::menu_items(ui, MenuId::View, state, events);
            });
            automation::menu_button(ui, "", WidgetKind::Menu, "Help", |ui| {
                actions::menu_items(ui, MenuId::Help, state, events);
            });
        });
    });
}
