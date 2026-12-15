//! The UI automation snapshot: the id, label, kind, rect, enabled state
//! and open state of each recorded widget of a frame.
//!
//! The MCP tool `get_ui_widgets` reads the snapshot of the LAST painted
//! frame ([`last_frame`]), so an agent can click a widget with `ui_input`
//! and type no coordinate. [`begin_frame`] moves the current map into the
//! last slot and starts an empty map.
//!
//! An id is a dotted path, for example `menu.file.save` or
//! `linking.entry_style`. The absolute doors ([`record`], [`record_as`])
//! take the whole id. The scoped doors ([`record_in`], [`menu_button`],
//! [`combo`], [`Recorded`], [`record_field`]) put the current scope in
//! front of a local part; a [`Scope`] guard sets the scope for a panel or
//! a popup. A second widget with an id that the frame already holds gets
//! the suffix `#2`, `#3` and so on, so no widget hides another.
//!
//! A record mutates the map in place: it clones no map.

use std::collections::BTreeMap;

/// The kind of a recorded widget. The MCP tool filters on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetKind {
    /// A button that opens a menu.
    Menu,
    /// An item of an open menu.
    MenuItem,
    /// A tab of a tab strip or of the workspace bar.
    Tab,
    /// A button that opens a drop-down list.
    Dropdown,
    /// An item of an open drop-down list.
    DropdownItem,
    /// A header that opens or closes a section.
    Drawer,
    /// A plain button.
    Button,
    /// A row of a rail list.
    Row,
    /// The button of a row that opens the row menu.
    RowMenu,
    /// A segmented control or one of its options.
    Segmented,
    /// A field row: the control area of the row.
    Field,
    /// A modal window or a control of its frame.
    Modal,
}

impl WidgetKind {
    /// Every kind, in the order of the enum.
    pub const ALL: [Self; 12] = [
        Self::Menu,
        Self::MenuItem,
        Self::Tab,
        Self::Dropdown,
        Self::DropdownItem,
        Self::Drawer,
        Self::Button,
        Self::Row,
        Self::RowMenu,
        Self::Segmented,
        Self::Field,
        Self::Modal,
    ];

    /// The wire token of the kind.
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Menu => "menu",
            Self::MenuItem => "menu_item",
            Self::Tab => "tab",
            Self::Dropdown => "dropdown",
            Self::DropdownItem => "dropdown_item",
            Self::Drawer => "drawer",
            Self::Button => "button",
            Self::Row => "row",
            Self::RowMenu => "row_menu",
            Self::Segmented => "segmented",
            Self::Field => "field",
            Self::Modal => "modal",
        }
    }
}

/// The recorded widgets of one frame, by id.
#[derive(Clone, Default)]
pub struct UiAutomationSnapshot {
    pub widgets: BTreeMap<String, UiWidgetState>,
}

impl UiAutomationSnapshot {
    /// The widgets in record order (the paint order of the frame).
    #[must_use]
    pub fn in_record_order(&self) -> Vec<(&String, &UiWidgetState)> {
        let mut rows: Vec<_> = self.widgets.iter().collect();
        rows.sort_by_key(|(_, w)| w.order);
        rows
    }
}

/// One recorded widget.
#[derive(Clone)]
pub struct UiWidgetState {
    pub label: String,
    pub kind: WidgetKind,
    /// The rect in logical points. A widget response gives its
    /// `interact_rect`: egui clips it to the visible area, so the centre
    /// of a widget in a scroll area is on that widget.
    pub rect: egui::Rect,
    pub enabled: bool,
    /// `Some` for a widget that opens: a menu, a drop-down list, a drawer.
    pub open: Option<bool>,
    /// The record order in the frame.
    pub order: u32,
}

impl Default for UiWidgetState {
    fn default() -> Self {
        Self {
            label: String::new(),
            kind: WidgetKind::Button,
            rect: egui::Rect::NOTHING,
            enabled: false,
            open: None,
            order: 0,
        }
    }
}

/// The per-context store: the frame in progress, the last frame and the
/// current scope.
#[derive(Clone, Default)]
struct Store {
    current: UiAutomationSnapshot,
    last: UiAutomationSnapshot,
    scope: String,
    /// The label of the field row whose control draws now, or empty.
    field: String,
    next_order: u32,
}

fn store_id() -> egui::Id {
    egui::Id::new("rs_cam_ui_automation_snapshot")
}

fn with_store<R>(ctx: &egui::Context, f: impl FnOnce(&mut Store) -> R) -> R {
    ctx.data_mut(|data| f(data.get_temp_mut_or_default::<Store>(store_id())))
}

/// Start a frame: the frame in progress becomes the last frame, and the
/// new frame starts empty with no scope.
pub fn begin_frame(ctx: &egui::Context) {
    with_store(ctx, |store| {
        store.last = std::mem::take(&mut store.current);
        store.scope.clear();
        store.field.clear();
        store.next_order = 0;
    });
}

/// The widgets recorded so far in the frame in progress.
pub fn snapshot(ctx: &egui::Context) -> UiAutomationSnapshot {
    with_store(ctx, |store| store.current.clone())
}

/// The widgets of the last whole frame. `get_ui_widgets` reads this one,
/// because an MCP request runs before the UI pass of its frame.
pub fn last_frame(ctx: &egui::Context) -> UiAutomationSnapshot {
    with_store(ctx, |store| store.last.clone())
}

/// The record order that the next record takes. [`record_field`] uses it
/// to see whether the control of a row recorded itself.
pub fn mark(ctx: &egui::Context) -> u32 {
    with_store(ctx, |store| store.next_order)
}

/// The id slug of a label: lower-case ASCII letters and digits, and one
/// `_` for each run of other characters, with no `_` at either end.
#[must_use]
pub fn slug(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut gap = false;
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('_');
            }
            gap = false;
            out.push(c.to_ascii_lowercase());
        } else {
            gap = true;
        }
    }
    out
}

fn join(scope: &str, local: &str) -> String {
    match (scope.is_empty(), local.is_empty()) {
        (true, _) => local.to_owned(),
        (false, true) => scope.to_owned(),
        (false, false) => format!("{scope}.{local}"),
    }
}

fn insert(store: &mut Store, id: String, mut state: UiWidgetState) {
    use std::collections::btree_map::Entry;
    state.order = store.next_order;
    store.next_order = store.next_order.saturating_add(1);
    let widgets = &mut store.current.widgets;
    let base = match widgets.entry(id) {
        Entry::Vacant(slot) => {
            slot.insert(state);
            return;
        }
        Entry::Occupied(taken) => taken.key().clone(),
    };
    let mut n = 2_u32;
    loop {
        match widgets.entry(format!("{base}#{n}")) {
            Entry::Vacant(slot) => {
                slot.insert(state);
                return;
            }
            Entry::Occupied(_) => n = n.saturating_add(1),
        }
    }
}

fn state_of(response: &egui::Response, kind: WidgetKind, label: &str) -> UiWidgetState {
    UiWidgetState {
        label: label.to_owned(),
        kind,
        rect: response.interact_rect,
        enabled: response.enabled(),
        open: None,
        order: 0,
    }
}

/// Record a plain button under the whole id `automation_id`.
pub fn record(ui: &egui::Ui, automation_id: &str, response: &egui::Response, label: &str) {
    record_as(ui, automation_id, WidgetKind::Button, response, label, None);
}

/// Record a widget of any kind under the whole id `automation_id`.
pub fn record_as(
    ui: &egui::Ui,
    automation_id: &str,
    kind: WidgetKind,
    response: &egui::Response,
    label: &str,
    open: Option<bool>,
) {
    let mut state = state_of(response, kind, label);
    state.open = open;
    with_store(ui.ctx(), |store| {
        insert(store, automation_id.to_owned(), state);
    });
}

/// Record a widget under the current scope. An empty `local` takes the
/// slug of `label`.
pub fn record_in(
    ctx: &egui::Context,
    local: &str,
    kind: WidgetKind,
    response: &egui::Response,
    label: &str,
    open: Option<bool>,
) {
    let mut state = state_of(response, kind, label);
    state.open = open;
    let local = if local.is_empty() {
        slug(label)
    } else {
        local.to_owned()
    };
    with_store(ctx, |store| {
        let id = join(&store.scope, &local);
        insert(store, id, state);
    });
}

/// Record the control area of a field row under the current scope, with
/// the slug of `label`. The row skips the record when its control
/// recorded the same id after `mark` (a drop-down list in the row records
/// itself with its open state).
pub fn record_field(ui: &egui::Ui, label: &str, rect: egui::Rect, mark: u32) {
    let local = slug(label);
    let enabled = ui.is_enabled();
    with_store(ui.ctx(), |store| {
        let id = join(&store.scope, &local);
        if store
            .current
            .widgets
            .get(&id)
            .is_some_and(|w| w.order >= mark)
        {
            return;
        }
        let state = UiWidgetState {
            label: label.to_owned(),
            kind: WidgetKind::Field,
            rect,
            enabled,
            open: None,
            order: 0,
        };
        insert(store, id, state);
    });
}

/// The record door on a widget response, under the current scope.
pub trait Recorded: Sized {
    /// Record the widget with the id slug of `label`.
    fn recorded(self, kind: WidgetKind, label: &str) -> Self;
    /// Record the widget with the local id `local`.
    fn recorded_id(self, local: &str, kind: WidgetKind, label: &str) -> Self;
}

impl Recorded for egui::Response {
    fn recorded(self, kind: WidgetKind, label: &str) -> Self {
        record_in(&self.ctx, "", kind, &self, label, None);
        self
    }

    fn recorded_id(self, local: &str, kind: WidgetKind, label: &str) -> Self {
        record_in(&self.ctx, local, kind, &self, label, None);
        self
    }
}

/// A scope guard. While it lives, the scoped doors put its scope in front
/// of each local id. The drop puts the scope before it back.
#[must_use = "the scope ends when the guard drops"]
pub struct Scope {
    ctx: egui::Context,
    previous: String,
}

impl Scope {
    /// Set the whole scope to `scope`.
    pub fn enter(ctx: &egui::Context, scope: &str) -> Self {
        let previous = with_store(ctx, |store| {
            std::mem::replace(&mut store.scope, scope.to_owned())
        });
        Self {
            ctx: ctx.clone(),
            previous,
        }
    }

    /// Add `segment` to the end of the current scope.
    pub fn child(ctx: &egui::Context, segment: &str) -> Self {
        let previous = with_store(ctx, |store| {
            let next = join(&store.scope, segment);
            std::mem::replace(&mut store.scope, next)
        });
        Self {
            ctx: ctx.clone(),
            previous,
        }
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let previous = std::mem::take(&mut self.previous);
        with_store(&self.ctx, |store| store.scope = previous);
    }
}

/// A field guard. While it lives, a [`combo`] with no label takes the
/// label of the field row. [`crate::ui::components::PropRow`] sets it
/// around its control, so the drop-down list and the row share one id.
#[must_use = "the field ends when the guard drops"]
pub struct FieldLabel {
    ctx: egui::Context,
    previous: String,
}

impl FieldLabel {
    /// Set the field label to `label`.
    pub fn enter(ctx: &egui::Context, label: &str) -> Self {
        let previous = with_store(ctx, |store| {
            std::mem::replace(&mut store.field, label.to_owned())
        });
        Self {
            ctx: ctx.clone(),
            previous,
        }
    }
}

impl Drop for FieldLabel {
    fn drop(&mut self) {
        let previous = std::mem::take(&mut self.previous);
        with_store(&self.ctx, |store| store.field = previous);
    }
}

/// `ui.selectable_value` with a record: the item records as a drop-down
/// item under the current scope with the slug of its text.
pub fn selectable_value<V: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut V,
    value: V,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let text = text.into();
    let label = text.text().to_owned();
    let response = ui.selectable_value(current, value, text);
    record_in(
        ui.ctx(),
        "",
        WidgetKind::DropdownItem,
        &response,
        &label,
        None,
    );
    response
}

/// `ui.selectable_label` with a record, as [`selectable_value`].
pub fn selectable_label(
    ui: &mut egui::Ui,
    selected: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let text = text.into();
    let label = text.text().to_owned();
    let response = ui.selectable_label(selected, text);
    record_in(
        ui.ctx(),
        "",
        WidgetKind::DropdownItem,
        &response,
        &label,
        None,
    );
    response
}

/// `ui.menu_button` with a record. The button records as `kind` (a menu
/// or a row menu) under the current scope with the local id `local` (empty:
/// the slug of `label`) and its open state. The items of the open menu
/// record under `<scope>.<local>`.
pub fn menu_button<R>(
    ui: &mut egui::Ui,
    local: &str,
    kind: WidgetKind,
    label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let local = if local.is_empty() {
        slug(label)
    } else {
        local.to_owned()
    };
    let inner = ui.menu_button(label, |ui| {
        let _scope = Scope::child(ui.ctx(), &local);
        add_contents(ui)
    });
    let open = inner.inner.is_some();
    record_in(ui.ctx(), &local, kind, &inner.response, label, Some(open));
    inner
}

/// [`menu_button`] for a menu of checks: a click on an item does not close
/// the menu, so the operator can set two items in one visit. A click
/// outside the menu or Escape closes it. Not for a submenu: the call is a
/// menu button of its own.
pub fn check_menu_button<R>(
    ui: &mut egui::Ui,
    local: &str,
    kind: WidgetKind,
    label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let local = if local.is_empty() {
        slug(label)
    } else {
        local.to_owned()
    };
    let config = egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let (response, inner) = egui::containers::menu::MenuButton::new(label)
        .config(config)
        .ui(ui, |ui| {
            let _scope = Scope::child(ui.ctx(), &local);
            add_contents(ui)
        });
    let inner = inner.map(|inner| inner.inner);
    record_in(
        ui.ctx(),
        &local,
        kind,
        &response,
        label,
        Some(inner.is_some()),
    );
    egui::InnerResponse::new(inner, response)
}

/// Record a raw `CollapsingHeader` as a drawer under the current scope,
/// with the slug of `label` and its open state.
pub fn drawer<R>(ui: &egui::Ui, label: &str, section: &egui::CollapsingResponse<R>) {
    record_in(
        ui.ctx(),
        "",
        WidgetKind::Drawer,
        &section.header_response,
        label,
        Some(section.body_returned.is_some()),
    );
}

/// Record a shown window or modal under the whole id `modal.<slug>`, with
/// the slug of `label`. The rect is the whole window. Escape or the window
/// buttons close it.
pub fn modal(ctx: &egui::Context, label: &str, response: &egui::Response) {
    let mut state = state_of(response, WidgetKind::Modal, label);
    state.open = Some(true);
    with_store(ctx, |store| {
        insert(store, format!("modal.{}", slug(label)), state);
    });
}

/// `ComboBox::show_ui` with a record. The button records as a drop-down
/// list under the current scope with the local id `local` (empty: the slug
/// of `label`) and its open state. An empty `label` takes the label of the
/// enclosing field row ([`FieldLabel`]), else "dropdown". The items of the
/// open list record under `<scope>.<local>`.
pub fn combo<R>(
    ui: &mut egui::Ui,
    local: &str,
    label: &str,
    combo: egui::ComboBox,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let label = if label.is_empty() {
        let field = with_store(ui.ctx(), |store| store.field.clone());
        if field.is_empty() {
            "dropdown".to_owned()
        } else {
            field
        }
    } else {
        label.to_owned()
    };
    let label = label.as_str();
    let local = if local.is_empty() {
        slug(label)
    } else {
        local.to_owned()
    };
    let inner = combo.show_ui(ui, |ui| {
        let _scope = Scope::child(ui.ctx(), &local);
        add_contents(ui)
    });
    let open = inner.inner.is_some();
    record_in(
        ui.ctx(),
        &local,
        WidgetKind::Dropdown,
        &inner.response,
        label,
        Some(open),
    );
    inner
}

#[cfg(test)]
#[expect(
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests;
