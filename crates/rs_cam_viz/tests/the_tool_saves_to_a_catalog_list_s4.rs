//! GUI fix plan Stage 4, part P4: the Tool panel saves to a catalog list.
//!
//! # What the finding was
//!
//! The Tool panel had a text field "Save to library" with a "Save" action.
//! The draw called the core file write `add_or_replace_tool` itself, with
//! the DRAFT, and printed its own status line. Under the fields the mark
//! "✓ saved" meant "the draft equals the project tool", while the status
//! bar "Modified" means "the project is not saved" (M09).
//!
//! # What this test measures
//!
//! - Behaviour (headless egui, the real `properties::draw`): a catalog item
//!   of `tool.save_catalog` sends `UiCommand::SaveToolToLibrary` with that
//!   catalog and the selected `ToolId`. The panel writes no file.
//! - Behaviour: "New catalog…" opens the Name row; "Save" sends the command
//!   with the trimmed name and closes the row; an empty name sends nothing.
//! - Behaviour: an edited draft disables the list, shows "● Not applied",
//!   and no frame of the panel paints the text "saved".
//! - Behaviour (the controller): the handler writes the PROJECT tool, sets
//!   the status line, refreshes the Tool Library snapshot and leaves
//!   `gui.dirty` as it was.
//! - Source scan: the code of `properties/tool.rs` (comments cut) holds no
//!   `add_or_replace_tool`. Anchor: the file holds `SaveToolToLibrary`.
//!
//! Each library arm installs a temporary library folder through
//! `rs_cam_core::settings::install_paths`. It writes no file in the
//! operator's tool library.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_tool_saves_to_a_catalog_list_s4
//! ```

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::session::ProjectSessionBuilder;
use rs_cam_viz::compute::{
    CollisionRequest, ComputeBackend, ComputeLane, ComputeMessage, ComputeRequest,
    GenerationControl, LaneSnapshot, SimulationRequest, ToolpathSubmitOutcome,
};
use rs_cam_viz::controller::AppController;
use rs_cam_viz::state::AppState;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::automation::{self, UiAutomationSnapshot};
use rs_cam_viz::ui::{AppEvent, properties, tokens};
use rs_cam_viz::ui_command::{NoArgs, SaveToolToLibraryArgs, UiCommand};

/// The catalog in the temporary library folder.
const CATALOG: &str = "s4_endmills";

/// The project tool.
const TOOL: ToolId = ToolId::from_raw(0);

/// The name of the project tool.
const TOOL_NAME: &str = "s4 project tool";

/// The library folder is one value of the process: the tests that install
/// it run one at a time.
static LIBRARY: Mutex<()> = Mutex::new(());

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn project_tool() -> ToolConfig {
    let mut tool = ToolConfig::test_default(TOOL, ToolType::EndMill);
    tool.name = TOOL_NAME.to_owned();
    tool.diameter = 6.0;
    tool
}

fn tool_state() -> AppState {
    let mut state = AppState::new();
    state.replace_session(ProjectSessionBuilder::new().tool(project_tool()).build());
    let _ = state.set_focus(Selection::Tool(TOOL));
    state
}

/// One frame of the Tool panel with `input`. It gives back the events that
/// the panel sent and the painted texts with their rects.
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

fn widget(snapshot: &UiAutomationSnapshot, id: &str) -> automation::UiWidgetState {
    snapshot.widgets.get(id).cloned().unwrap_or_else(|| {
        panic!(
            "no widget {id} recorded; the frame holds {:?}",
            snapshot.widgets.keys().collect::<Vec<_>>()
        )
    })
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

/// Open the "Save to library" list. It gives back the snapshot of the open
/// frame.
fn open_list(ctx: &egui::Context, state: &mut AppState) -> UiAutomationSnapshot {
    let _ = frame(ctx, state, Vec::new());
    let list = widget(&automation::snapshot(ctx), "tool.save_catalog");
    assert!(list.enabled, "tool.save_catalog is disabled");
    let _ = click(ctx, state, list.rect.center());
    let _ = frame(ctx, state, Vec::new());
    let snapshot = automation::snapshot(ctx);
    assert_eq!(
        snapshot
            .widgets
            .get("tool.save_catalog")
            .and_then(|w| w.open),
        Some(true),
        "the click did not open tool.save_catalog"
    );
    snapshot
}

/// A temporary library folder with one empty catalog, installed as the
/// `[paths] tool_library` of this test process. The guard holds the
/// folder for one test.
fn install_temp_library() -> (MutexGuard<'static, ()>, PathBuf) {
    let guard = LIBRARY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert!(
        std::env::var_os(rs_cam_core::settings::TOOL_DIR_ENV).is_none(),
        "{} is set: it overrides the temporary folder, and this test does not \
         write in the operator's tool library. Unset it to run the test.",
        rs_cam_core::settings::TOOL_DIR_ENV
    );
    let dir = std::env::temp_dir().join(format!("rs_cam_s4_tool_save_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    rs_cam_core::settings::install_paths(&rs_cam_core::settings::PathSettings {
        tool_library: Some(dir.clone()),
        ..rs_cam_core::settings::PathSettings::default()
    });
    assert_eq!(
        rs_cam_core::io::tool_library::library_dir().as_deref(),
        Some(dir.as_path()),
        "the temporary folder is not the library folder"
    );
    let _ = rs_cam_core::io::tool_library::create_in(&dir, CATALOG).unwrap();
    (guard, dir)
}

fn remove_temp_library(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// The count of painted "Name" row labels.
fn name_rows(texts: &[(String, egui::Rect)]) -> usize {
    texts.iter().filter(|(t, _)| t == "Name").count()
}

fn saves(sent: &[AppEvent]) -> Vec<SaveToolToLibraryArgs> {
    sent.iter()
        .filter_map(|e| {
            if let AppEvent::Ui(UiCommand::SaveToolToLibrary(args)) = e {
                Some(args.clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_catalog_item_sends_the_save_command_s4() {
    let (_guard, dir) = install_temp_library();
    let ctx = ctx();
    let mut state = tool_state();
    let open = open_list(&ctx, &mut state);
    let item = item_rect(&open, "tool.save_catalog.", CATALOG);
    let sent = click(&ctx, &mut state, item.center());
    assert_eq!(
        saves(&sent),
        vec![SaveToolToLibraryArgs {
            catalog: CATALOG.to_owned(),
            tool: TOOL,
        }],
        "a catalog item did not send SaveToolToLibrary with that catalog: {sent:?}"
    );
    let catalog = rs_cam_core::io::tool_library::load_from(&dir, CATALOG).unwrap();
    assert!(
        catalog.tools.is_empty(),
        "the panel wrote the library file past the controller door: {:?}",
        catalog.tools
    );
    remove_temp_library(&dir);
}

#[test]
fn new_catalog_opens_the_name_row_and_save_sends_the_command_s4() {
    let (_guard, dir) = install_temp_library();
    let ctx = ctx();
    let mut state = tool_state();
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    // The tool fields hold one "Name" row (the tool name).
    assert!(
        name_rows(&texts) == 1 && !texts.iter().any(|(t, _)| t == "Save"),
        "the Name row shows before New catalog…: {texts:?}"
    );
    let _ = text_rect(&texts, "Choose a catalog\u{2026}");
    let open = open_list(&ctx, &mut state);
    let new = item_rect(&open, "tool.save_catalog.", "New catalog\u{2026}");
    let sent = click(&ctx, &mut state, new.center());
    assert!(saves(&sent).is_empty(), "New catalog… saved: {sent:?}");
    assert_eq!(
        state.panels.tool_new_catalog.as_deref(),
        Some(""),
        "New catalog… did not open the Name row"
    );

    // An empty name sends nothing and keeps the row open.
    state.panels.tool_new_catalog = Some("   ".to_owned());
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    assert_eq!(
        name_rows(&texts),
        2,
        "the Name row did not paint: {texts:?}"
    );
    let save = text_rect(&texts, "Save");
    let sent = click(&ctx, &mut state, save.center());
    assert!(saves(&sent).is_empty(), "an empty name saved: {sent:?}");
    assert!(
        state.panels.tool_new_catalog.is_some(),
        "an empty name closed the Name row"
    );

    state.panels.tool_new_catalog = Some("  x ".to_owned());
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    let save = text_rect(&texts, "Save");
    let sent = click(&ctx, &mut state, save.center());
    assert_eq!(
        saves(&sent),
        vec![SaveToolToLibraryArgs {
            catalog: "x".to_owned(),
            tool: TOOL,
        }],
        "Save did not send SaveToolToLibrary with the trimmed name: {sent:?}"
    );
    assert_eq!(
        state.panels.tool_new_catalog, None,
        "Save did not close the Name row"
    );
    remove_temp_library(&dir);
}

#[test]
fn an_edited_draft_disables_the_list_and_reads_not_applied_s4() {
    let ctx = ctx();
    let mut state = tool_state();

    // The draft equals the project tool: no mark, the list is enabled.
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    let _ = frame(&ctx, &mut state, Vec::new());
    assert!(
        widget(&automation::snapshot(&ctx), "tool.save_catalog").enabled,
        "the list is disabled with no edit"
    );
    assert!(
        !texts.iter().any(|(t, _)| t == "\u{25CF} Not applied"),
        "the mark shows with no edit: {texts:?}"
    );
    let mut frames = vec![texts];

    // An edited draft.
    let mut draft = project_tool();
    draft.diameter = 8.0;
    state.history.tool_draft = Some((TOOL, draft));
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    let _ = text_rect(&texts, "\u{25CF} Not applied");
    let _ = text_rect(&texts, "Apply");
    let _ = text_rect(&texts, "Revert");
    let list = widget(&automation::snapshot(&ctx), "tool.save_catalog");
    assert!(
        !list.enabled,
        "the list is enabled while the draft differs from the project tool"
    );
    // A click on the disabled list opens nothing.
    let sent = click(&ctx, &mut state, list.rect.center());
    assert!(saves(&sent).is_empty(), "a disabled list saved: {sent:?}");
    let (_, texts) = frame(&ctx, &mut state, Vec::new());
    assert_ne!(
        automation::snapshot(&ctx)
            .widgets
            .get("tool.save_catalog")
            .and_then(|w| w.open),
        Some(true),
        "the disabled list opened"
    );
    frames.push(texts);

    for texts in &frames {
        assert!(
            !texts
                .iter()
                .any(|(t, _)| t.to_lowercase().contains("saved")),
            "the Tool panel paints the text \"saved\": {texts:?}"
        );
    }
}

/// Accepts every submission, returns nothing.
struct SilentBackend;

impl ComputeBackend for SilentBackend {
    fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
        rs_cam_core::budget::MemoryRoom::UNLIMITED
    }
    fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
        ToolpathSubmitOutcome::Queued
    }
    fn submit_simulation(&mut self, _request: SimulationRequest) {}
    fn submit_collision(&mut self, _request: CollisionRequest) {}
    fn cancel_lane(&mut self, _lane: ComputeLane) {}
    fn drain_results(&mut self) -> Vec<ComputeMessage> {
        Vec::new()
    }
    fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        LaneSnapshot::idle(lane)
    }
    fn generation_control(&self) -> GenerationControl {
        GenerationControl::detached()
    }
}

#[test]
fn the_handler_saves_the_project_tool_and_marks_no_edit_s4() {
    let (_guard, dir) = install_temp_library();
    let mut c = AppController::with_backend(SilentBackend);
    c.state
        .replace_session(ProjectSessionBuilder::new().tool(project_tool()).build());
    // A draft that differs: the handler must save the project tool.
    let mut draft = project_tool();
    draft.name = "s4 draft".to_owned();
    state_draft(&mut c, draft);
    c.handle_internal_event(AppEvent::Ui(UiCommand::OpenToolLibrary(NoArgs)));
    let dirty = c.state.gui.dirty;

    c.handle_internal_event(AppEvent::Ui(UiCommand::SaveToolToLibrary(
        SaveToolToLibraryArgs {
            catalog: CATALOG.to_owned(),
            tool: TOOL,
        },
    )));

    let catalog = rs_cam_core::io::tool_library::load_from(&dir, CATALOG).unwrap();
    let names: Vec<&str> = catalog.tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        vec![TOOL_NAME],
        "the handler did not save the project tool"
    );
    let path = dir.join(format!("{CATALOG}.toml"));
    assert_eq!(
        c.status_message(),
        Some(format!("Saved '{TOOL_NAME}' in {}", path.display()).as_str()),
        "the handler did not set the status line"
    );
    let snapshot = c
        .state
        .tool_library_modal
        .as_ref()
        .expect("the Tool Library modal is open");
    assert!(
        snapshot
            .catalogs
            .iter()
            .any(|(name, cat)| name == CATALOG && cat.tools.iter().any(|t| t.name == TOOL_NAME)),
        "the handler did not refresh the Tool Library snapshot"
    );
    assert_eq!(
        c.state.gui.dirty, dirty,
        "a library file write marked the project edited"
    );
    remove_temp_library(&dir);
}

fn state_draft(c: &mut AppController<SilentBackend>, draft: ToolConfig) {
    c.state.history.tool_draft = Some((TOOL, draft));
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
fn the_tool_panel_writes_no_library_file_s4() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/properties/tool.rs");
    let code = code_only(&std::fs::read_to_string(&path).unwrap());
    assert!(
        code.contains("SaveToolToLibrary"),
        "the anchor moved: tool.rs no longer sends SaveToolToLibrary"
    );
    for needle in ["add_or_replace_tool", "add_or_replace_to(", "mark_edited("] {
        assert!(
            !code.contains(needle),
            "tool.rs holds `{needle}`: a library save goes through \
             UiCommand::SaveToolToLibrary"
        );
    }
}
