//! GUI fix plan Stage 3, P3: New project, Save project as and Open recent.
//!
//! `planning/ui_flow_review_2026-12-11/STAGE3_DESIGN.md` §2.3 and §4. This
//! sentry checks:
//!
//! 1. New project and Open recent on a project with unsaved changes ask
//!    through the one unsaved guard, and change nothing before the answer;
//!    on a saved project they go on at once;
//! 2. Save project as always opens the save dialog off the frame, also
//!    with a stored path, and then saves through `AfterPick::SaveJob`;
//! 3. `app/input.rs` sends the three events through `project_file_step`,
//!    and the dialog of the guard runs the two new guards;
//! 4. the recent list: the newest path first, no repeat, a length cap that
//!    fits the 700 pt window, and a missing file off with its reason.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use std::path::PathBuf;

use rs_cam_viz::app::file_dialog::AfterPick;
use rs_cam_viz::app::{ProjectFileStep, UnsavedGuard, project_file_step};
use rs_cam_viz::state::AppState;
use rs_cam_viz::ui::AppEvent;
use rs_cam_viz::ui::actions::{
    MENU_ROW_PITCH, MENU_WINDOW_HEIGHT, RECENT_FILE_MISSING, RECENT_PROJECTS_MAX,
    recent_project_rows,
};

const INPUT_SRC: &str = include_str!("../src/app/input.rs");
const DIALOG_SRC: &str = include_str!("../src/app/export.rs");

fn dirty_state() -> AppState {
    let mut state = AppState::new();
    state.gui.dirty = true;
    state
}

#[test]
fn new_project_on_unsaved_changes_asks_first() {
    let state = dirty_state();
    let before = state.session().list_setups().len();
    let step = project_file_step(&state, &AppEvent::NewProject);
    assert_eq!(step, Some(ProjectFileStep::Ask(UnsavedGuard::NewProject)));
    assert!(state.gui.dirty, "the step decides; it changes nothing");
    assert_eq!(state.session().list_setups().len(), before);
}

#[test]
fn new_project_on_a_saved_project_goes_on() {
    let state = AppState::new();
    assert!(!state.gui.dirty);
    let step = project_file_step(&state, &AppEvent::NewProject);
    assert_eq!(
        step,
        Some(ProjectFileStep::Proceed(UnsavedGuard::NewProject))
    );
}

#[test]
fn open_recent_keeps_the_guard() {
    let path = PathBuf::from("/jobs/a.toml");
    let event = AppEvent::OpenRecentProject(path.clone());
    assert_eq!(
        project_file_step(&dirty_state(), &event),
        Some(ProjectFileStep::Ask(UnsavedGuard::OpenRecent(path.clone())))
    );
    assert_eq!(
        project_file_step(&AppState::new(), &event),
        Some(ProjectFileStep::Proceed(UnsavedGuard::OpenRecent(path)))
    );
}

#[test]
fn save_as_always_opens_the_save_dialog() {
    for stored in [None, Some(PathBuf::from("/jobs/stored.toml"))] {
        let mut state = AppState::new();
        state.gui.file_path.clone_from(&stored);
        let step = project_file_step(&state, &AppEvent::SaveProjectAs);
        let Some(ProjectFileStep::Dialog { request, then }) = step else {
            panic!("Save project as with {stored:?} gives {step:?}, not a dialog");
        };
        assert_eq!(then, AfterPick::SaveJob, "the save path saves the pick");
        let shown = format!("{request:?}");
        assert!(shown.contains("SaveFile"), "a save dialog: {shown}");
        assert!(shown.contains("project"), "R1 word: {shown}");
        if stored.is_some() {
            assert!(shown.contains("stored.toml"), "the stored name: {shown}");
        }
    }
}

#[test]
fn other_events_take_no_project_file_step() {
    let state = dirty_state();
    assert_eq!(project_file_step(&state, &AppEvent::SaveJob), None);
    assert_eq!(project_file_step(&state, &AppEvent::OpenJob), None);
}

#[test]
fn the_input_arm_and_the_dialog_route_the_new_guards() {
    let arm_start = INPUT_SRC
        .find("event @ (AppEvent::NewProject")
        .expect("anchor: app/input.rs has the arm of the three events");
    let arm_end = INPUT_SRC[arm_start..]
        .find("AppEvent::SaveJob =>")
        .expect("anchor: the SaveJob arm follows");
    let arm = &INPUT_SRC[arm_start..arm_start + arm_end];
    assert!(arm.contains("AppEvent::OpenRecentProject(_)"), "{arm}");
    assert!(arm.contains("AppEvent::SaveProjectAs"), "{arm}");
    assert!(arm.contains("project_file_step("), "{arm}");
    for forbidden in ["new_project(", "open_job_from_picked(", "rfd::"] {
        assert!(
            !arm.contains(forbidden),
            "the arm skips the guard with {forbidden}: {arm}"
        );
    }
    assert!(DIALOG_SRC.contains("UnsavedGuard::NewProject => self.new_project()"));
    assert!(
        DIALOG_SRC.contains("UnsavedGuard::OpenRecent(path) => self.open_job_from_picked(&path)")
    );
    assert_eq!(
        DIALOG_SRC
            .matches("egui::Window::new(\"Unsaved Changes\")")
            .count(),
        1,
        "one unsaved-changes dialog"
    );
}

#[test]
fn the_recent_cap_fits_the_window() {
    // The doc of `RECENT_PROJECTS_MAX` gives one pitch to the three egui
    // menu margins. Check that the margin of this egui fits in it.
    let margin = egui::Style::default().spacing.menu_margin;
    let worst = f32::from(margin.top.max(margin.bottom));
    assert!(3.0 * worst <= MENU_ROW_PITCH, "{margin:?}");
    let rows = RECENT_PROJECTS_MAX as f32;
    assert!(rows >= 1.0);
    // The menu bar row, two File rows, the margins and the submenu rows.
    assert!((4.0 + rows) * MENU_ROW_PITCH <= MENU_WINDOW_HEIGHT);
    assert!(
        (5.0 + rows) * MENU_ROW_PITCH > MENU_WINDOW_HEIGHT,
        "the largest count that fits"
    );
}

#[test]
fn the_recent_rows_put_the_newest_first_and_show_a_missing_file_off() {
    let dir = std::env::temp_dir().join(format!("rs_cam_recent_s3_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let present = dir.join("present.toml");
    std::fs::write(&present, "").expect("temp file");
    let missing = dir.join("missing.toml");

    let mut state = AppState::new();
    let paths = &mut state.app_settings.paths;
    paths.push_recent_project(present.clone(), RECENT_PROJECTS_MAX);
    paths.push_recent_project(missing.clone(), RECENT_PROJECTS_MAX);
    paths.push_recent_project(present.clone(), RECENT_PROJECTS_MAX);
    assert_eq!(
        paths.recent_projects,
        [present.clone(), missing.clone()],
        "front, no repeat"
    );
    for n in 0..RECENT_PROJECTS_MAX + 5 {
        paths.push_recent_project(dir.join(format!("{n}.toml")), RECENT_PROJECTS_MAX);
    }
    assert_eq!(paths.recent_projects.len(), RECENT_PROJECTS_MAX, "the cap");
    paths.push_recent_project(missing.clone(), RECENT_PROJECTS_MAX);
    paths.push_recent_project(present.clone(), RECENT_PROJECTS_MAX);

    let rows = recent_project_rows(&state);
    std::fs::remove_dir_all(&dir).expect("temp dir removed");
    assert_eq!(rows.len(), RECENT_PROJECTS_MAX);
    assert_eq!(
        rows.get(..2),
        Some(
            [
                (present.as_path(), Ok(())),
                (missing.as_path(), Err(RECENT_FILE_MISSING)),
            ]
            .as_slice()
        ),
        "the newest first; a missing file off with its reason"
    );
    assert_eq!(RECENT_FILE_MISSING, "File not found.");
}
