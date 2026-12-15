//! Source sentry for the one GUI setup-deletion route (the rail row menu)
//! and its shared confirmation. The setup inspector has no Delete control.

#![expect(
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

const INSPECTOR: &str = include_str!("../src/ui/properties/setup.rs");
const SETUP_PANEL: &str = include_str!("../src/ui/setup_panel.rs");
const CONFIRMATION: &str = include_str!("../src/ui/setup_deletion_modal.rs");

fn strip_comments(text: &str) -> String {
    text.lines()
        .map(|line| match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn function_region<'a>(text: &'a str, start: &str, end: &str, file: &str) -> &'a str {
    let start_at = text
        .find(start)
        .unwrap_or_else(|| panic!("non-vacuity anchor `{start}` is missing from {file}"));
    let tail = &text[start_at..];
    let end_at = tail
        .find(end)
        .unwrap_or_else(|| panic!("function boundary `{end}` is missing from {file}"));
    let region = &tail[..end_at];
    assert!(
        region.len() > 500,
        "the bounded function region in {file} is unexpectedly empty"
    );
    region
}

fn between<'a>(text: &'a str, start: &str, end: &str, file: &str) -> &'a str {
    let start_at = text
        .find(start)
        .unwrap_or_else(|| panic!("branch anchor `{start}` is missing from {file}"));
    let tail = &text[start_at..];
    let end_at = tail
        .find(end)
        .unwrap_or_else(|| panic!("branch boundary `{end}` is missing from {file}"));
    &tail[..end_at]
}

fn from_anchor<'a>(text: &'a str, start: &str, file: &str) -> &'a str {
    let start_at = text
        .find(start)
        .unwrap_or_else(|| panic!("branch anchor `{start}` is missing from {file}"));
    &text[start_at..]
}

/// GUI fix plan Stage 4 P5: the rail row menu is the one Delete control of
/// a setup. The setup inspector holds no Delete control and sends no
/// remove request.
#[test]
fn the_setup_inspector_has_no_delete_control_s4() {
    let source = strip_comments(INSPECTOR);
    // Non-vacuity: the stripped text is the setup inspector.
    let draw = from_anchor(&source, "pub fn draw(", "src/ui/properties/setup.rs");
    assert!(
        draw.contains("ui.heading(\"Setup Properties\")"),
        "the bounded region must be the setup inspector"
    );
    for needle in ["RequestRemoveSetup", "RemoveSetup", "Delete setup"] {
        assert!(
            !source.contains(needle),
            "src/ui/properties/setup.rs holds `{needle}`; the rail row menu is \
             the one Delete control of a setup"
        );
    }
}

#[test]
fn setup_card_row_menu_requests_the_shared_confirmation() {
    let source = strip_comments(SETUP_PANEL);
    let card = function_region(
        &source,
        "fn draw_setup_card(",
        "fn setup_detail(",
        "src/ui/setup_panel.rs",
    );
    assert!(
        card.contains("Card::new()"),
        "the bounded region must be the setup card"
    );

    // Stage 2 P4: the card attaches THE setup row menu. The last setup
    // gets no Delete item: the card gives `can_delete` false.
    let attach = from_anchor(
        card,
        "let can_delete = state.session().list_setups().len() > 1;",
        "src/ui/setup_panel.rs",
    );
    assert!(attach.contains("setup_row_menu("));
    assert!(attach.contains("can_delete,"));
    assert!(!card.contains(".context_menu("));

    let menu = between(
        &source,
        "fn setup_row_menu<",
        "fn empty_tools_row_event(",
        "src/ui/setup_panel.rs",
    );
    let delete = from_anchor(menu, "if can_delete {", "src/ui/setup_panel.rs");
    assert!(delete.contains("\"Delete setup\\u{2026}\""));
    assert!(delete.contains("AppEvent::RequestRemoveSetup(setup_id)"));
    assert!(!menu.contains("AppEvent::RemoveSetup(setup_id)"));
}

#[test]
fn shared_confirmation_names_the_setup_and_its_toolpaths() {
    let source = strip_comments(CONFIRMATION);
    assert!(source.contains("pending_setup_removal"));
    assert!(source.contains("confirm.setup_name"));
    assert!(source.contains("all toolpaths it contains?"));
    assert!(source.contains("AppEvent::CancelRemoveSetup"));
    assert!(source.contains("AppEvent::RemoveSetup(setup_id)"));
}
