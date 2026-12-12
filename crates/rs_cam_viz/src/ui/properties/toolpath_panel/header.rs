//! The header of the toolpath inspector: the status line (`HeaderRow`,
//! `draw_generate_row`) and its verdict word (`status_word`). The name row and the Tool row
//! call stay in `draw_toolpath_panel`; the Tool row is
//! `tab_badges::draw_tool_row`.

use crate::ui::components::{Notice, StatusLine};

/// What the status line of the header shows (FR-2 F22, W2b, S1C).
pub(in crate::ui::properties) struct HeaderRow<'a> {
    /// THE run state of the toolpath (core `toolpath_run_state`). The
    /// button and the move count read it; the word does not.
    pub run_state: Option<&'a rs_cam_core::session::RunState>,
    /// S1C (F11): the verdict and the line of the op from the one verdict
    /// door (`ToolpathPanelInputs::banner`). The word, its colour and its
    /// hover come from it.
    pub banner: Option<(rs_cam_core::session::OpVerdict, &'a str)>,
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

/// S1C (F11): the word, the colour and the hover of the status line for
/// the verdict and the line of the one verdict door. A missing op draws
/// no word: the header has no second verdict rule.
#[must_use]
pub(in crate::ui::properties) fn status_word(
    banner: Option<(rs_cam_core::session::OpVerdict, &str)>,
) -> (&'static str, egui::Color32, String) {
    banner.map_or(
        ("", crate::ui::tokens::TEXT_MUTED, String::new()),
        |(verdict, line)| {
            (
                verdict.word(),
                crate::ui::verdict::tone_color(verdict.tone()),
                line.to_owned(),
            )
        },
    )
}

impl HeaderRow<'_> {
    /// True when the verdict asks the operator to act: the word takes its
    /// full width first (K6).
    fn keeps_whole(&self) -> bool {
        matches!(
            self.banner,
            Some((rs_cam_core::session::OpVerdict::ActOn, _))
        )
    }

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
/// word (`status_word`) takes the rest and truncates, except "To act on"
/// (K6): it takes its full width first and the move count drops.
pub(in crate::ui::properties) fn draw_generate_row(
    ui: &mut egui::Ui,
    row: &HeaderRow<'_>,
    notes: &[Notice],
) -> bool {
    let (word, colour, hover) = status_word(row.banner);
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
    StatusLine::new(word, colour, hover)
        .keep_whole(row.keeps_whole())
        .meta(row.moves_text().map(|text| (text, figures)))
        .button(row.button())
        .notes(notes)
        .show(ui)
}

/// The figures as one hover line, for a state word that may push them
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
