//! G-BOUNDARYHOLE: the holes that the clip to the machining boundary takes
//! out of a Drill or a Bore.
//!
//! The clip leaves out each move whose tool centre is outside the area of
//! the boundary (its offset, its containment, less the obstacles). A drill
//! stroke is a move at one XY, so the clip keeps a hole or drops all of it.
//!
//! The measure reads the moves before and after the clip. It holds no rule
//! of its own for "inside", so it cannot disagree with the clip. A hole that
//! has no cut before the clip (no stock stands over it) is not in the
//! measure, and the obstacle step runs after the clip: one hole gets one
//! reason.

use crate::compute::catalog::OperationConfig;
use crate::compute::obstacle::cuts_asked_material;
use crate::compute::toolpath_stats::SelectionNoteFinding;
use crate::ops::bore::{STEPS_PER_TURN, centre_radius};
use crate::selection::{
    Hole, KEY_MATCH_EPS_MM, NoteCause, OpTool, ResolvedSelection, SelectionNote, SetupFrame,
    op_items,
};
use crate::tool::MillingCutter;
use crate::toolpath::Toolpath;

use super::GenerationFindings;
use super::drilling::{hole_note, same_place};

/// The holes that an op cuts, read from its moves before the clip.
pub(crate) struct HolesBeforeClip {
    op: &'static str,
    holes: Vec<CutHole>,
}

/// One hole, the place of the tool centre when it cuts the hole, and the
/// note to record when the clip takes the hole out.
struct CutHole {
    at: [f64; 2],
    /// The distances (mm) of the tool centre from `at` in a cut of the hole.
    reach: (f64, f64),
    note: SelectionNote,
}

impl CutHole {
    fn is_cut_at(&self, tool: [f64; 2]) -> bool {
        let distance = (tool[0] - self.at[0]).hypot(tool[1] - self.at[1]);
        (self.reach.0..=self.reach.1).contains(&distance)
    }
}

impl HolesBeforeClip {
    /// The holes of `op` that `toolpath` cuts. Empty for an op that cuts no
    /// hole.
    pub(crate) fn of(
        op: &OperationConfig,
        selection: &ResolvedSelection<SetupFrame>,
        tool: OpTool<'_>,
        toolpath: &Toolpath,
    ) -> Self {
        let mut found = Self {
            op: op.op_type().label(),
            holes: Vec::new(),
        };
        let Ok(outcome) = op_items(selection, op, Some(tool), None) else {
            return found;
        };
        let Some(holes) = outcome.items.holes() else {
            return found;
        };
        for (index, hole) in holes.as_slice().iter().enumerate() {
            let at = [hole.xy.x, hole.xy.y];
            let Some(reach) = reach(op, hole, tool.cutter.diameter()) else {
                continue;
            };
            // Two items can name one hole (G-DRILLTWICE).
            let repeat = found
                .holes
                .iter()
                .any(|h| same_place(h.at, at) && (h.reach.1 - reach.1).abs() < KEY_MATCH_EPS_MM);
            if repeat {
                continue;
            }
            let cause = NoteCause::OutsideBoundary { at };
            if let Some(note) = hole_note(selection.items(), holes, index, op, cause) {
                found.holes.push(CutHole { at, reach, note });
            }
        }
        let cuts = cut_places(toolpath);
        found
            .holes
            .retain(|hole| cuts.iter().any(|&place| hole.is_cut_at(place)));
        found
    }

    /// Record one [`NoteCause::OutsideBoundary`] note for each hole that
    /// `clipped` does not cut.
    pub(crate) fn record_lost(self, clipped: &Toolpath, findings: &mut GenerationFindings) {
        if self.holes.is_empty() {
            return;
        }
        let cuts = cut_places(clipped);
        let notes: Vec<SelectionNote> = self
            .holes
            .into_iter()
            .filter(|hole| !cuts.iter().any(|&place| hole.is_cut_at(place)))
            .map(|hole| hole.note)
            .collect();
        if !notes.is_empty() {
            findings.record(&SelectionNoteFinding { op: self.op, notes });
        }
    }
}

/// The distances of the tool centre from the hole centre in a cut of `hole`.
///
/// A drill stroke stands on the centre. A bore runs on the circle of
/// [`centre_radius`], less the finish allowance for the rough helix; the
/// middle of a chord of a turn is nearer by the factor `cos(pi / steps)`.
/// The lower limit keeps two bores of different size on one centre apart.
/// `None` for an op that cuts no hole.
fn reach(op: &OperationConfig, hole: &Hole, tool_diameter: f64) -> Option<(f64, f64)> {
    if matches!(op, OperationConfig::Drill(_)) {
        return Some((0.0, KEY_MATCH_EPS_MM));
    }
    let OperationConfig::Bore(cfg) = op else {
        return None;
    };
    let radius = centre_radius(hole.diameter?, tool_diameter);
    #[expect(
        clippy::cast_precision_loss,
        reason = "the step count of a turn is a small number"
    )]
    let half_step = std::f64::consts::PI / STEPS_PER_TURN as f64;
    let rough = (radius - cfg.finish_allowance) * half_step.cos();
    Some((rough - KEY_MATCH_EPS_MM, radius + KEY_MATCH_EPS_MM))
}

/// The XY of the end of each feed that cuts asked wood. The strokes of one
/// hole follow each other, so they give one place.
fn cut_places(toolpath: &Toolpath) -> Vec<[f64; 2]> {
    let mut places: Vec<[f64; 2]> = toolpath
        .moves
        .iter()
        .filter(|m| m.move_type.is_cutting() && cuts_asked_material(m.intent))
        .map(|m| [m.target.x, m.target.y])
        .collect();
    places.dedup();
    places
}
