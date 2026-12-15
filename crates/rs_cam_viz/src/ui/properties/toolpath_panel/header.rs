//! The header of the toolpath inspector: the status line (`HeaderRow`,
//! `draw_generate_row`) and its verdict text (`status_text`). The name row and the Tool row
//! call stay in `draw_toolpath_panel`; the Tool row is
//! `tab_badges::draw_tool_row`.

use crate::ui::components::{Notice, StatusLine};

/// What the status line of the header shows (FR-2 F22, W2b, S1C).
pub(in crate::ui::properties) struct HeaderRow<'a> {
    /// THE run state of the toolpath (core `toolpath_run_state`). The
    /// button and the move count read it; the line does not.
    pub run_state: Option<&'a rs_cam_core::session::RunState>,
    /// S1C (F11): the verdict, the status text and the line of the op from
    /// the one verdict door (`ToolpathPanelInputs::banner`). The text, its
    /// colour and its hover come from it.
    pub banner: Option<&'a crate::ui::verdict::OpBanner>,
    /// The GUI can submit a run: the project has a tool and no validator
    /// refusal stands.
    pub can_run: bool,
    /// The sentence of a blocked submit of a waiting rest op, when the GUI
    /// holds one. The hover adds it under the verdict line.
    pub waiting_detail: Option<&'a str>,
    /// The move count of the stored result.
    pub moves: Option<usize>,
    pub feed_stage: Option<rs_cam_core::session::FeedStage>,
    /// G-B: the moves of the stored result that carry a feed cap.
    pub caps: Option<crate::state::runtime::CapFigures>,
}

/// S1C (F11): the painted text, the colour and the hover of the status
/// line for the banner of the one verdict door. F07 (L10): the painted
/// text is the core `OpReport::status_text` (the line when it holds a
/// reason, else the verdict word); the hover starts with the core line;
/// the colour is the tone of the verdict. A missing op draws no text: the
/// header has no second verdict rule.
#[must_use]
pub(in crate::ui::properties) fn status_text(
    banner: Option<&crate::ui::verdict::OpBanner>,
) -> (String, egui::Color32, String) {
    banner.map_or(
        (String::new(), crate::ui::tokens::TEXT_MUTED, String::new()),
        |banner| {
            (
                banner.text.clone(),
                crate::ui::verdict::tone_color(banner.verdict.tone()),
                banner.line.clone(),
            )
        },
    )
}

impl HeaderRow<'_> {
    /// The move count text: "old: N moves" on a result that is out of date.
    fn moves_text(&self) -> Option<String> {
        let moves = self.moves?;
        Some(
            if matches!(
                self.run_state,
                Some(rs_cam_core::session::RunState::OutOfDate)
            ) {
                format!("old: {moves} moves")
            } else {
                format!("{moves} moves")
            },
        )
    }

    /// The one button of the state, or `None` for no button. W2b: a state
    /// that asks for a tool or for a fix of the inputs shows a disabled
    /// Generate; the red Tool row and the issue rows are the call to action.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: RunState::Done)"
    )]
    fn button(&self) -> Option<crate::ui::components::Button> {
        use crate::ui::components::Button;
        use rs_cam_core::session::{NextAction, RunState, next_action};
        let state = self.run_state.cloned().unwrap_or(RunState::Ready);
        let button = match next_action(&state) {
            NextAction::ChooseTool | NextAction::FixInputs => {
                return Some(Button::primary("Generate").enabled(false));
            }
            NextAction::Generate => Button::primary("Generate"),
            NextAction::Regenerate => Button::quiet("Regenerate"),
            NextAction::Retry => Button::quiet("Retry"),
            NextAction::None => match state {
                // A current result can run again on request.
                RunState::Done => Button::quiet("Regenerate"),
                _ => return None,
            },
        };
        Some(button.enabled(self.can_run))
    }
}

/// The status line of the header (FR-2 F22, W2b). The row never grows the
/// panel. True when its button was clicked.
///
/// From the right: the one button, the notes counter, then the move count
/// as faint meta (its hover holds the feed stage and the caps). The verdict
/// text (`status_text`) takes the rest. The kit `StatusLine` rule: the move
/// count draws only when the whole line fits beside it; else the line
/// truncates at the end, and its hover holds the full line and the figures.
pub(in crate::ui::properties) fn draw_generate_row(
    ui: &mut egui::Ui,
    row: &HeaderRow<'_>,
    notes: &[Notice],
) -> bool {
    let (text, colour, hover) = status_text(row.banner);
    let figures = figures_hover(row);
    let hover = [
        Some(hover),
        row.waiting_detail.map(str::to_owned),
        Some(figures.clone()),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    StatusLine::new(&text, colour, hover)
        .meta(row.moves_text().map(|text| (text, figures)))
        .button(row.button())
        .notes(notes)
        .show(ui)
}

/// The figures as one hover line, for a status line that may push them
/// out of the row.
fn figures_hover(row: &HeaderRow<'_>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(text) = row.moves_text() {
        parts.push(text);
    }
    if let Some(caps) = row.caps {
        parts.push(caps.line());
    }
    if let Some(stage) = row.feed_stage {
        parts.push(stage.statement());
    }
    parts.join("\n")
}
