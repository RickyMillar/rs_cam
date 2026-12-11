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

/// The verdict and the line of the toolpath inspector banner for the op
/// `id` (`OpReport::line`), or `None` for an op that is not enabled.
///
/// The design puts this function in `operations/validate.rs`. That module
/// is private, and its re-exports live in files of another session, so the
/// function lives here.
#[must_use]
pub fn banner_line(
    session: &rs_cam_core::session::ProjectSession,
    gui: &crate::state::runtime::GuiState,
    sim: &crate::state::simulation::SimulationState,
    id: rs_cam_core::ToolpathId,
) -> Option<(rs_cam_core::session::OpVerdict, String)> {
    crate::state::freshness::verdict_report(session, gui, sim)
        .op(id)
        .map(|op| (op.verdict, op.line()))
}
