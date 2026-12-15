//! GUI fix plan Stage 4, part P2: the Machine panel has ONE Machine list.
//!
//! # What the finding was
//!
//! The Machine panel had three rows for one job: "Machine preset" (the
//! presets), "Library" with "Import…" (the library) and "Save as". The
//! Library row read the library folder on each frame, loaded the file and
//! wrote the machine past the controller door, and the save wrote the file
//! in the draw and marked the project edited after a library save.
//!
//! # What this test measures
//!
//! - Behaviour (headless egui, the real `properties::draw`): the open
//!   `machine.list` holds the presets, a library item and "Manage…". A
//!   click on a library item sends `AppEvent::ImportMachineFromLibrary`; a
//!   click on "Manage…" sends `UiCommand::OpenMachineLibrary`.
//! - Behaviour: the list item "Save as…" opens the Name row, and "Save"
//!   sends `UiCommand::SaveMachineToLibrary` and closes the row.
//! - Source scan: the code of `machine_panel.rs` (comments cut) holds no
//!   `machine_library::load(` and no `machine_library::save(`. Anchor: the
//!   file holds `.automation("list")`.
//!
//! The library item arm installs a temporary library folder through
//! `rs_cam_core::settings::install_paths`. It writes no file in the
//! operator's machine library. The Save arm asserts the command only: no
//! controller runs, so no file is written.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_machine_list_is_one_list_s4
//! ```

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};

use rs_cam_viz::state::AppState;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::automation::{self, UiAutomationSnapshot};
use rs_cam_viz::ui::{AppEvent, properties, tokens};
use rs_cam_viz::ui_command::{NoArgs, UiCommand};

/// The name of the machine in the temporary library folder.
const LIBRARY_MACHINE: &str = "s4_shop_router";

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

/// One frame of the Machine panel with `events`. It gives back the events
/// that the panel sent and the painted texts with their rects.
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    input: Vec<egui::Event>,
) -> (Vec<AppEvent>, Vec<(String, egui::Rect)>) {
    let raw = egui::RawInput {
        events: input,
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(360.0, 1400.0),
        )),
        ..Default::default()
    };
    let mut sent = Vec::new();
    let mut output = ctx.run_ui(raw, |ui| {
        automation::begin_frame(ui.ctx());
        properties::draw(ui, state, &mut sent);
    });
    output.textures_delta.clear();
    let texts = output
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape {
                Some((
                    text.galley.text().to_owned(),
                    clipped.shape.visual_bounding_rect(),
                ))
            } else {
                None
            }
        })
        .collect();
    (sent, texts)
}

/// A primary click at `pos` over two frames. It gives back the events of
/// both frames.
fn click(ctx: &egui::Context, state: &mut AppState, pos: egui::Pos2) -> Vec<AppEvent> {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let (mut sent, _) = frame(
        ctx,
        state,
        vec![egui::Event::PointerMoved(pos), press(true)],
    );
    let (more, _) = frame(ctx, state, vec![press(false)]);
    sent.extend(more);
    sent
}

fn widget_rect(snapshot: &UiAutomationSnapshot, id: &str) -> egui::Rect {
    snapshot
        .widgets
        .get(id)
        .unwrap_or_else(|| {
            panic!(
                "no widget {id} recorded; the frame holds {:?}",
                snapshot.widgets.keys().collect::<Vec<_>>()
            )
        })
        .rect
}

/// The rect of the recorded widget with the label `label` under `prefix`.
fn item_rect(snapshot: &UiAutomationSnapshot, prefix: &str, label: &str) -> egui::Rect {
    snapshot
        .widgets
        .iter()
        .find(|(id, w)| id.starts_with(prefix) && w.label == label)
        .map(|(_, w)| w.rect)
        .unwrap_or_else(|| {
            panic!(
                "no item {label:?} under {prefix}; the frame holds {:?}",
                snapshot
                    .widgets
                    .iter()
                    .map(|(id, w)| format!("{id} = {:?}", w.label))
                    .collect::<Vec<_>>()
            )
        })
}

fn text_rect(texts: &[(String, egui::Rect)], text: &str) -> egui::Rect {
    texts
        .iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("the text {text:?} did not paint: {texts:?}"))
}

fn machine_state() -> AppState {
    let mut state = AppState::new();
    let _ = state.set_focus(Selection::Machine);
    state
}

/// Open the Machine list. It gives back the snapshot of the open frame.
fn open_list(ctx: &egui::Context, state: &mut AppState) -> UiAutomationSnapshot {
    let _ = frame(ctx, state, Vec::new());
    let list = widget_rect(&automation::snapshot(ctx), "machine.list");
    let _ = click(ctx, state, list.center());
    let _ = frame(ctx, state, Vec::new());
    let snapshot = automation::snapshot(ctx);
    assert_eq!(
        snapshot.widgets.get("machine.list").and_then(|w| w.open),
        Some(true),
        "the click did not open machine.list"
    );
    snapshot
}

/// A temporary library folder with one machine, installed as the
/// `[paths] machine_library` of this test process.
fn install_temp_library() -> PathBuf {
    assert!(
        std::env::var_os(rs_cam_core::settings::MACHINE_DIR_ENV).is_none(),
        "{} is set: it overrides the temporary folder, and this test does not \
         write in the operator's machine library. Unset it to run the test.",
        rs_cam_core::settings::MACHINE_DIR_ENV
    );
    let dir = std::env::temp_dir().join(format!("rs_cam_s4_machine_list_{}", std::process::id()));
    rs_cam_core::settings::install_paths(&rs_cam_core::settings::PathSettings {
        machine_library: Some(dir.clone()),
        ..rs_cam_core::settings::PathSettings::default()
    });
    assert_eq!(
        rs_cam_core::io::machine_library::library_dir().as_deref(),
        Some(dir.as_path()),
        "the temporary folder is not the library folder"
    );
    let _ = rs_cam_core::io::machine_library::save_to(
        &dir,
        LIBRARY_MACHINE,
        &rs_cam_core::machine::MachineProfile::shapeoko_vfd(),
    )
    .unwrap();
    dir
}

fn remove_temp_library(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_library_item_and_manage_send_their_doors_s4() {
    let dir = install_temp_library();

    // A library item sends the import event.
    let ctx = ctx();
    let mut state = machine_state();
    let open = open_list(&ctx, &mut state);
    for preset in rs_cam_core::machine::MachineProfile::presets() {
        let _ = item_rect(&open, "machine.list.", preset.0);
    }
    let item = item_rect(&open, "machine.list.", LIBRARY_MACHINE);
    let sent = click(&ctx, &mut state, item.center());
    assert!(
        sent.iter().any(
            |e| matches!(e, AppEvent::ImportMachineFromLibrary(name) if name == LIBRARY_MACHINE)
        ),
        "a library item did not send ImportMachineFromLibrary: {sent:?}"
    );
    assert_eq!(
        state.session().machine().name,
        rs_cam_core::machine::MachineProfile::default().name,
        "the panel wrote the library machine past the controller door"
    );

    // "Manage…" sends the command of the library manager.
    let ctx = self::ctx();
    let mut state = machine_state();
    let open = open_list(&ctx, &mut state);
    let manage = item_rect(&open, "machine.list.", "Manage\u{2026}");
    let sent = click(&ctx, &mut state, manage.center());
    assert!(
        sent.iter()
            .any(|e| matches!(e, AppEvent::Ui(UiCommand::OpenMachineLibrary(NoArgs)))),
        "Manage… did not send OpenMachineLibrary: {sent:?}"
    );

    remove_temp_library(&dir);
}

#[test]
fn save_as_opens_the_name_row_and_save_sends_the_command_s4() {
    let ctx = ctx();
    let mut state = machine_state();
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    assert!(
        !texts.iter().any(|(t, _)| t == "Name"),
        "the Name row shows before Save as…: {texts:?}"
    );
    // Lead ruling L10: "Save as…" is an item of the list, so the closed
    // box keeps the row width for the machine name.
    assert!(
        !texts.iter().any(|(t, _)| t == "Save as\u{2026}"),
        "\"Save as…\" shows beside the closed list: {texts:?}"
    );
    let open = open_list(&ctx, &mut state);
    let save_as = item_rect(&open, "machine.list.", "Save as\u{2026}");
    let _ = click(&ctx, &mut state, save_as.center());
    assert_eq!(
        state.panels.machine_save_name.as_deref(),
        Some(""),
        "Save as… did not open the Name row"
    );
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    let _ = text_rect(&texts, "Name");

    state.panels.machine_save_name = Some("  s4 router ".to_owned());
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    let save = text_rect(&texts, "Save");
    let sent = click(&ctx, &mut state, save.center());
    assert!(
        sent.iter().any(|e| matches!(
            e,
            AppEvent::Ui(UiCommand::SaveMachineToLibrary(name)) if name == "s4 router"
        )),
        "Save did not send SaveMachineToLibrary with the trimmed name: {sent:?}"
    );
    assert_eq!(
        state.panels.machine_save_name, None,
        "Save did not close the Name row"
    );
}

/// The source with every `//` comment cut, so a doc line that names the
/// old call does not match.
fn code_only(text: &str) -> String {
    text.lines()
        .map(|line| {
            line.find("//")
                .map_or(line, |at| line.get(..at).unwrap_or(line))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_machine_panel_reads_and_writes_no_library_file_s4() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/properties/machine_panel.rs");
    let code = code_only(&std::fs::read_to_string(&path).unwrap());
    assert!(
        code.contains(".automation(\"list\")") && code.contains("ImportMachineFromLibrary"),
        "the anchor moved: machine_panel.rs no longer draws machine.list with the import door"
    );
    for needle in [
        "machine_library::load(",
        "machine_library::save(",
        "mark_edited(",
    ] {
        assert!(
            !code.contains(needle),
            "machine_panel.rs holds `{needle}`: a library import or save goes through \
             AppEvent::ImportMachineFromLibrary or UiCommand::SaveMachineToLibrary"
        );
    }
}
