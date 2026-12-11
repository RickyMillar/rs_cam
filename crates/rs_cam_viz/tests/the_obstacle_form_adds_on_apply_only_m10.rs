//! M10 (`planning/ui_flow_review_2026-12-11/FIX_PLAN.md`, Stage 1 item 1a):
//! "+ Add Obstacle" opens the form on a draft that the session does not
//! hold. Apply adds it with one command and one undo step. Cancel on the
//! new draft adds nothing.
//!
//! # The defect this exists to catch
//!
//! Before M10 the button applied `Command::AddObstacle` at once. A default
//! 30 x 15 mm box went into the setup before the operator saw the form, the
//! project was dirty, and Cancel only reset the fields: the box stayed.
//!
//! # What the arms hold
//!
//! The arms draw the real inspector (`properties::draw`) and click the
//! buttons by their painted labels.
//!
//! - Arm 1: "+ Add Obstacle" then "Cancel". The setup holds no obstacle,
//!   the history holds no step, the project is clean, and the focus goes
//!   back to the setup.
//! - Arm 2: "+ Add Obstacle" then "Apply". The setup holds one obstacle,
//!   the history holds one step, and the project is dirty. The form of the
//!   stored obstacle then shows "Delete"; the new form does not.

#![expect(
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_viz::state::AppState;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::AppEvent;
use rs_cam_viz::ui::{properties, tokens};
use rs_cam_viz::ui_command::UiCommand;

/// A headless egui context with the application's tokens and fonts.
fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

/// The input of one frame: a tall inspector, so every row is on screen.
fn input(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(360.0, 4000.0),
        )),
        events,
        ..Default::default()
    }
}

/// Draw the inspector once. A selection event goes through the focus door,
/// as the controller does; the frame returns the shapes and every event.
fn frame(
    ctx: &egui::Context,
    state: &mut AppState,
    events: Vec<egui::Event>,
) -> (Vec<egui::epaint::ClippedShape>, Vec<AppEvent>) {
    let mut sent = Vec::new();
    let mut out = ctx.run_ui(input(events), |ui| {
        properties::draw(ui, state, &mut sent);
    });
    out.textures_delta.clear();
    for event in &sent {
        if let AppEvent::Ui(UiCommand::Select(selection)) = event {
            let _ = state.set_focus(selection.clone());
        }
    }
    (out.shapes, sent)
}

/// The centre of the painted text `label`, if the frame painted it.
fn text_center(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
    shapes.iter().find_map(|c| {
        if let egui::epaint::Shape::Text(t) = &c.shape
            && t.galley.job.text == label
        {
            Some(t.visual_bounding_rect().center())
        } else {
            None
        }
    })
}

/// Click the painted label `label`; return every event of the click.
fn click(ctx: &egui::Context, state: &mut AppState, label: &str) -> Vec<AppEvent> {
    let (shapes, _) = frame(ctx, state, Vec::new());
    let pos = text_center(&shapes, label).unwrap_or_else(|| panic!("the form paints {label:?}"));
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut sent = Vec::new();
    for events in [
        vec![egui::Event::PointerMoved(pos)],
        vec![button(true)],
        vec![button(false)],
    ] {
        sent.extend(frame(ctx, state, events).1);
    }
    sent
}

/// A fresh project on its first setup's page, clean and with no history.
fn setup_page() -> (egui::Context, AppState, rs_cam_viz::state::job::SetupId) {
    let ctx = ctx();
    let mut state = AppState::new();
    let setup = state.session().list_setups()[0].id;
    let _ = state.set_focus(Selection::Setup(setup));
    let _ = frame(&ctx, &mut state, Vec::new());
    state.gui.dirty = false;
    assert!(
        state.session().list_setups()[0].obstacles.is_empty(),
        "fixture: the setup starts with no obstacle"
    );
    assert_eq!(state.history.undo_len(), 0, "fixture: no history");
    (ctx, state, setup)
}

#[test]
fn cancel_on_a_new_obstacle_adds_nothing_m10() {
    let (ctx, mut state, setup) = setup_page();

    let _ = click(&ctx, &mut state, "+ Add Obstacle");
    assert!(
        matches!(*state.focus(), Selection::Obstacle(s, _) if s == setup),
        "the add opens the form: {:?}",
        state.focus()
    );
    assert!(
        state.session().list_setups()[0].obstacles.is_empty(),
        "the add writes nothing to the session"
    );
    let (shapes, _) = frame(&ctx, &mut state, Vec::new());
    assert!(
        text_center(&shapes, "New obstacle").is_some(),
        "the form names the draft as new"
    );
    assert!(
        text_center(&shapes, "Delete").is_none(),
        "a new draft has no Delete button"
    );

    let _ = click(&ctx, &mut state, "Cancel");
    assert!(
        state.session().list_setups()[0].obstacles.is_empty(),
        "Cancel on a new draft adds nothing"
    );
    assert_eq!(state.history.undo_len(), 0, "no undo step");
    assert!(!state.gui.dirty, "the project stays clean");
    assert!(state.panels.obstacle_editor.is_none(), "the form closes");
    assert_eq!(*state.focus(), Selection::Setup(setup));
}

#[test]
fn apply_on_a_new_obstacle_adds_it_in_one_step_m10() {
    let (ctx, mut state, setup) = setup_page();

    let _ = click(&ctx, &mut state, "+ Add Obstacle");
    let _ = click(&ctx, &mut state, "Apply");
    let obstacles = state.session().list_setups()[0].obstacles.clone();
    assert_eq!(obstacles.len(), 1, "Apply adds the draft");
    assert_eq!(state.history.undo_len(), 1, "one undo step");
    assert!(state.gui.dirty, "the add marks the project edited");
    assert_eq!(
        *state.focus(),
        Selection::Obstacle(setup, obstacles[0].id),
        "the form stays on the added obstacle"
    );

    // The form of the stored obstacle offers Delete, not Remove.
    let (shapes, _) = frame(&ctx, &mut state, Vec::new());
    assert!(
        text_center(&shapes, "Delete").is_some(),
        "a stored obstacle has Delete"
    );
    assert!(
        text_center(&shapes, "New obstacle").is_none(),
        "the stored obstacle is not new"
    );
}
