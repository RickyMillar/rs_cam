//! `RowMenu` — the one row menu of the app (UI flow review Stage 2, M08).
//!
//! One builder draws two menus of a row: the "…" button at the right end of
//! the row and the right-click menu of the row. Both menus call ONE private
//! `fill`, so the two always hold the same items in the same order.
//!
//! `fill` draws the order by construction, and no caller can change it:
//!
//! 1. the extra sections, with a separator between two sections;
//! 2. Rename and Duplicate;
//! 3. a separator, then Delete in `tokens::DANGER`.
//!
//! The menu omits an item that has no command behind it: a `None` door
//! gives no Rename or Duplicate, a missing [`RowMenu::delete`] gives no
//! Delete, and a submenu with no items does not draw.
//!
//! Records: `attach` enters the whole scope `scope`. The "…" button records
//! as `<scope>.more` (`row_menu`, with its open state). Each item of an open
//! menu records as `<scope>.more.<slug of the label>` (`menu_item`). The
//! right-click menu records as `<scope>.context` (`row_menu`, open) and
//! gives its items the same ids as the "…" menu.

use crate::ui::{
    AppEvent,
    automation::{self, Recorded, WidgetKind},
    tokens,
};

/// The text of the row menu button.
pub const ELLIPSIS: &str = "\u{2026}";

/// The kit word of the Rename item.
pub const RENAME: &str = "Rename";

/// The kit word of the Duplicate item. The action table
/// (`ui/actions.rs`) reads it for the Toolpath menu.
pub const DUPLICATE: &str = "Duplicate";

/// The kit word of the Delete item. The action table (`ui/actions.rs`)
/// reads it for the Edit menu.
pub const DELETE: &str = "Delete";

/// The local id of the "…" button: the Stage 0 rail id `<row>.more`.
const BUTTON_LOCAL: &str = "more";

/// One item of an extra section.
pub struct Item<'a> {
    label: std::borrow::Cow<'a, str>,
    kind: ItemKind<'a>,
    enabled: bool,
    hover: Option<std::borrow::Cow<'a, str>>,
}

enum ItemKind<'a> {
    /// A click sends the door.
    Action(AppEvent),
    /// A click sends the door; the item shows `on` as a selected state.
    Toggle(bool, AppEvent),
    /// A submenu of more items.
    Submenu(Vec<Item<'a>>),
}

impl<'a> Item<'a> {
    /// An item whose click sends `door`.
    pub fn new(label: impl Into<std::borrow::Cow<'a, str>>, door: AppEvent) -> Self {
        Self::of(label.into(), ItemKind::Action(door))
    }

    /// An on/off item: it shows `on` as a selected state, and a click sends
    /// `door`.
    pub fn toggle(label: impl Into<std::borrow::Cow<'a, str>>, on: bool, door: AppEvent) -> Self {
        Self::of(label.into(), ItemKind::Toggle(on, door))
    }

    /// A submenu. With no items it does not draw.
    pub fn submenu(label: impl Into<std::borrow::Cow<'a, str>>, items: Vec<Item<'a>>) -> Self {
        Self::of(label.into(), ItemKind::Submenu(items))
    }

    /// A disabled item draws grey and takes no click.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The hover of the item (for a disabled item: the reason).
    #[must_use]
    pub fn hover(mut self, hover: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        self.hover = Some(hover.into());
        self
    }

    fn of(label: std::borrow::Cow<'a, str>, kind: ItemKind<'a>) -> Self {
        Self {
            label,
            kind,
            enabled: true,
            hover: None,
        }
    }

    /// True when the item draws: a submenu needs one item that draws.
    fn draws(&self) -> bool {
        match &self.kind {
            ItemKind::Action(_) | ItemKind::Toggle(..) => true,
            ItemKind::Submenu(items) => items.iter().any(Item::draws),
        }
    }

    /// Draw the item; return the path of the clicked leaf under it.
    fn show(&self, ui: &mut egui::Ui) -> Option<Vec<usize>> {
        let label = self.label.as_ref();
        match &self.kind {
            ItemKind::Action(_) | ItemKind::Toggle(..) => {
                let button = match &self.kind {
                    ItemKind::Toggle(on, _) => egui::Button::selectable(*on, label),
                    ItemKind::Action(_) | ItemKind::Submenu(_) => egui::Button::new(label),
                };
                let mut response = ui
                    .add_enabled(self.enabled, button)
                    .recorded(WidgetKind::MenuItem, label);
                if let Some(hover) = &self.hover {
                    // egui shows `on_hover_text` only on an enabled widget;
                    // a disabled item states its reason through
                    // `on_disabled_hover_text`.
                    response = response
                        .on_hover_text(hover.as_ref())
                        .on_disabled_hover_text(hover.as_ref());
                }
                response.clicked().then(Vec::new)
            }
            ItemKind::Submenu(items) => {
                let inner = ui
                    .add_enabled_ui(self.enabled, |ui| {
                        automation::menu_button(ui, "", WidgetKind::Menu, label, |ui| {
                            show_items(ui, items)
                        })
                    })
                    .inner;
                inner.inner.flatten()
            }
        }
    }

    /// Take the door of the leaf at `path` under this item.
    fn take(self, path: &[usize]) -> Option<AppEvent> {
        match (self.kind, path.split_first()) {
            (ItemKind::Action(door) | ItemKind::Toggle(_, door), None) => Some(door),
            (ItemKind::Submenu(items), Some((&i, rest))) => {
                items.into_iter().nth(i).and_then(|item| item.take(rest))
            }
            (ItemKind::Action(_) | ItemKind::Toggle(..), Some(_))
            | (ItemKind::Submenu(_), None) => None,
        }
    }
}

/// Draw `items` (the ones that draw); return the path of the clicked leaf.
fn show_items(ui: &mut egui::Ui, items: &[Item<'_>]) -> Option<Vec<usize>> {
    let mut clicked = None;
    for (i, item) in items.iter().enumerate() {
        if !item.draws() {
            continue;
        }
        if let Some(mut path) = item.show(ui) {
            path.insert(0, i);
            clicked = Some(path);
        }
    }
    clicked
}

/// The item that a click chose.
enum Choice {
    /// An item of an extra section: the section, then the item path.
    Extra(usize, Vec<usize>),
    Rename,
    Duplicate,
    Delete,
}

/// The row menu builder. See the module doc.
#[must_use]
pub struct RowMenu<'a> {
    scope: String,
    sections: Vec<Vec<Item<'a>>>,
    rename: Option<AppEvent>,
    duplicate: Option<AppEvent>,
    delete: Option<(&'static str, AppEvent)>,
}

impl<'a> RowMenu<'a> {
    /// A row menu that records under the whole scope `scope`, for example
    /// `format!("rail.toolpaths.{i}")`.
    pub fn new(scope: String) -> Self {
        Self {
            scope,
            sections: Vec::new(),
            rename: None,
            duplicate: None,
            delete: None,
        }
    }

    /// An extra section. The sections draw first, in call order, with a
    /// separator between two sections.
    pub fn section(mut self, items: Vec<Item<'a>>) -> Self {
        self.sections.push(items);
        self
    }

    /// The Rename door. `None`: no Rename item.
    pub fn rename(mut self, door: Option<AppEvent>) -> Self {
        self.rename = door;
        self
    }

    /// The Duplicate door. `None`: no Duplicate item.
    pub fn duplicate(mut self, door: Option<AppEvent>) -> Self {
        self.duplicate = door;
        self
    }

    /// The Delete item, last, after a separator: `label` is "Delete" or a
    /// text that asks first ("Delete setup…").
    pub fn delete(mut self, label: &'static str, door: AppEvent) -> Self {
        self.delete = Some((label, door));
        self
    }

    /// Draw the "…" button at the right end of `row` and add the same menu
    /// as the right-click menu of `row`. A click pushes the door of the item
    /// into `events`. The caller keeps a square of the row height free at
    /// the right end of the row.
    pub fn attach(mut self, ui: &mut egui::Ui, row: &egui::Response, events: &mut Vec<AppEvent>) {
        let _scope = automation::Scope::enter(ui.ctx(), &self.scope);
        let side = row.rect.height();
        let rect = egui::Rect::from_min_max(
            egui::pos2(row.rect.right() - side, row.rect.top()),
            row.rect.right_bottom(),
        );
        let mut button_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let mut choice = automation::menu_button(
            &mut button_ui,
            BUTTON_LOCAL,
            WidgetKind::RowMenu,
            ELLIPSIS,
            |ui| self.fill(ui),
        )
        .inner
        .flatten();
        let context = row.context_menu(|ui| {
            let _items = automation::Scope::child(ui.ctx(), BUTTON_LOCAL);
            if let Some(clicked) = self.fill(ui) {
                choice = Some(clicked);
            }
        });
        if let Some(context) = context {
            automation::record_in(
                ui.ctx(),
                "context",
                WidgetKind::RowMenu,
                &context.response,
                ELLIPSIS,
                Some(true),
            );
        }
        if let Some(door) = choice.and_then(|choice| self.take(choice)) {
            events.push(door);
        }
    }

    /// The one menu body. See the module doc for the order.
    fn fill(&self, ui: &mut egui::Ui) -> Option<Choice> {
        let mut choice = None;
        let mut drew = false;
        for (s, items) in self.sections.iter().enumerate() {
            if !items.iter().any(Item::draws) {
                continue;
            }
            if drew {
                ui.separator();
            }
            drew = true;
            if let Some(path) = show_items(ui, items) {
                choice = Some(Choice::Extra(s, path));
            }
        }
        let base = [
            (self.rename.is_some(), RENAME, Choice::Rename),
            (self.duplicate.is_some(), DUPLICATE, Choice::Duplicate),
        ];
        if drew && base.iter().any(|(has, _, _)| *has) {
            ui.separator();
        }
        for (has, label, item) in base {
            if has
                && ui
                    .button(label)
                    .recorded(WidgetKind::MenuItem, label)
                    .clicked()
            {
                choice = Some(item);
            }
        }
        if let Some((label, _)) = self.delete {
            ui.separator();
            let text = egui::RichText::new(label).color(tokens::DANGER);
            if ui
                .button(text)
                .recorded(WidgetKind::MenuItem, label)
                .clicked()
            {
                choice = Some(Choice::Delete);
            }
        }
        if choice.is_some() {
            ui.close();
        }
        choice
    }

    /// Move the door of `choice` out of the menu.
    fn take(&mut self, choice: Choice) -> Option<AppEvent> {
        match choice {
            Choice::Extra(s, path) => {
                let (&i, rest) = path.split_first()?;
                let section = std::mem::take(self.sections.get_mut(s)?);
                section.into_iter().nth(i)?.take(rest)
            }
            Choice::Rename => self.rename.take(),
            Choice::Duplicate => self.duplicate.take(),
            Choice::Delete => self.delete.take().map(|(_, door)| door),
        }
    }
}

/// Focus `field` once when `flag` is set, and clear the flag. Each name
/// field of an editor calls it, so the Rename item of a row menu focuses
/// the name field of the row.
pub fn take_name_focus(ui: &egui::Ui, field: &egui::Response, flag: &mut bool) {
    if std::mem::take(flag) {
        field.request_focus();
        ui.scroll_to_rect(field.rect, None);
    }
}
