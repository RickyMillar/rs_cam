//! S1C: the one map from the core verdict tone to the GUI role and colour.
//!
//! The core owns every verdict and every verdict text
//! (`rs_cam_core::session::verdict`). The GUI maps the tone here, once, so
//! two surfaces cannot colour one verdict in two ways
//! (`planning/ui_flow_review_2026-12-11/STAGE1C_DESIGN.md` 2.2).

use rs_cam_core::session::VerdictTone;

use super::components::Role;
use super::tokens;

/// The kit role of `tone`.
#[must_use]
pub const fn tone_role(tone: VerdictTone) -> Role {
    match tone {
        VerdictTone::Danger => Role::Danger,
        VerdictTone::Caution => Role::Caution,
        VerdictTone::Neutral => Role::Info,
        VerdictTone::Good => Role::Ok,
    }
}

/// The text colour of `tone`.
#[must_use]
pub const fn tone_color(tone: VerdictTone) -> egui::Color32 {
    match tone {
        VerdictTone::Danger => tokens::DANGER,
        VerdictTone::Caution => tokens::CAUTION,
        VerdictTone::Neutral => tokens::INFO,
        VerdictTone::Good => tokens::OK,
    }
}

/// The verdict of one op as the toolpath inspector status line paints it
/// (S1C, F07, L10). Every text comes from the core `OpReport`; viz chooses
/// no text by the verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpBanner {
    /// The verdict; the colour reads its tone.
    pub verdict: rs_cam_core::session::OpVerdict,
    /// The painted text (`OpReport::status_text`).
    pub text: String,
    /// The full line (`OpReport::line`); the hover starts with it.
    pub line: String,
}

/// The banner of the toolpath inspector for the op `id`, or `None` for an
/// op that is not enabled.
///
/// The design puts this function in `operations/validate.rs`. That module
/// is private, and its re-exports live in files of another session, so the
/// function lives here.
#[must_use]
pub fn op_banner(
    session: &rs_cam_core::session::ProjectSession,
    gui: &crate::state::runtime::GuiState,
    sim: &crate::state::simulation::SimulationState,
    id: rs_cam_core::ToolpathId,
) -> Option<OpBanner> {
    crate::state::freshness::verdict_report(session, gui, sim)
        .op(id)
        .map(|op| OpBanner {
            verdict: op.verdict,
            text: op.status_text(),
            line: op.line(),
        })
}
