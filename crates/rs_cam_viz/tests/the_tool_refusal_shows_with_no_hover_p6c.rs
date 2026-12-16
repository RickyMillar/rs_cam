//! GUI fix plan Stage 5 P6c, ruling L19: the tool Apply is
//! `Button::primary`. A refusal of the draft is the `disabled_reason` of
//! Apply AND a Danger `Banner` with the same text. The refusal text stays
//! visible with no hover: the operator reads why Apply is off before a
//! click.
//!
//! The test draws the real Tool panel (`properties::draw`) with a draft
//! that `ToolConfig::validate` refuses, and with no pointer on the panel.
//! The frame must paint the refusal text, "● Not applied", "Apply" and
//! "Revert". The test writes no file.
//!
//! Red proof: drop the `Banner` of the refusal in `properties/tool.rs`.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_tool_refusal_shows_with_no_hover_p6c
//! ```

#![expect(
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::session::ProjectSessionBuilder;
use rs_cam_viz::state::AppState;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::{automation, properties, tokens};

/// The project tool.
const TOOL: ToolId = ToolId::from_raw(0);

fn project_tool() -> ToolConfig {
    let mut tool = ToolConfig::test_default(TOOL, ToolType::EndMill);
    tool.name = "p6c refusal tool".to_owned();
    tool.diameter = 6.0;
    tool
}

/// One frame of the Tool panel with no input. It gives back the painted
/// texts.
fn frame(ctx: &egui::Context, state: &mut AppState) -> Vec<String> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(360.0, 1400.0),
        )),
        ..Default::default()
    };
    let mut sent = Vec::new();
    let mut out = ctx.run_ui(raw, |ui| {
        automation::begin_frame(ui.ctx());
        properties::draw(ui, state, &mut sent);
    });
    out.textures_delta.clear();
    out.shapes
        .iter()
        .filter_map(|c| {
            if let egui::Shape::Text(t) = &c.shape {
                Some(t.galley.text().to_owned())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_refused_draft_paints_its_reason_with_no_hover_p6c() {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut state = AppState::new();
    state.replace_session(ProjectSessionBuilder::new().tool(project_tool()).build());
    let _ = state.set_focus(Selection::Tool(TOOL));

    // A helix of 95 deg is outside the domain (0, 90) of
    // `ToolDimension::HelixDeg`, so `validate` refuses the draft.
    let mut draft = project_tool();
    draft.helix_deg = 95.0;
    let Err(e) = draft.validate() else {
        panic!("non-vacuity: the draft with a helix of 95 deg is valid");
    };
    let refusal = format!("Cannot apply: {e}");
    state.history.tool_draft = Some((TOOL, draft));

    let _ = frame(&ctx, &mut state);
    let texts = frame(&ctx, &mut state);
    for needle in [refusal.as_str(), "\u{25CF} Not applied", "Apply", "Revert"] {
        assert!(
            texts.iter().any(|t| t == needle),
            "the Tool panel does not paint {needle:?} with no hover: {texts:?}"
        );
    }
}
