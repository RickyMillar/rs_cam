//! G-BOUNDARYHOLE: the holes that the clip to the machining boundary takes
//! out of a Drill or a Bore, and the holes of a Bore that it cuts in part
//! (G-BOREPART, cut safety row 6f).
//!
//! The clip leaves out each move whose tool centre is outside the area of
//! the boundary (its offset, its containment, less the obstacles). A drill
//! stroke is a move at one XY, so the clip keeps a hole or drops all of it.
//! Of a bore it can keep a part of each turn. The measure of that part is
//! the XY length of the cuts of the hole. The clip adds a re-entry descent
//! for each part that it keeps. A descent adds nothing to the length: it is
//! an entry, not a cut, and it is vertical.
//!
//! The measure reads the moves before and after the clip. It holds no rule
//! of its own for "inside", so it cannot disagree with the clip. A hole that
//! has no cut before the clip (no stock stands over it) is not in the
//! measure, and the obstacle step runs after the clip: one hole gets one
//! reason.

use crate::compute::catalog::OperationConfig;
use crate::compute::obstacle::cuts_asked_material;
use crate::compute::toolpath_stats::SelectionNoteFinding;
use crate::geo::P3;
use crate::machine::kinematics::move_length;
use crate::ops::bore::{STEPS_PER_TURN, centre_radius};
use crate::selection::{
    CAD_ROUNDING_MM, Hole, KEY_MATCH_EPS_MM, NoteCause, OpTool, ResolvedSelection, SelectionNote,
    SetupFrame, op_items,
};
use crate::tool::MillingCutter;
use crate::toolpath::{MoveType, Toolpath};

use super::GenerationFindings;
use super::drilling::{hole_note, same_place};

/// The holes that an op cuts, read from its moves before the clip.
pub(crate) struct HolesBeforeClip {
    op: &'static str,
    /// Each hole, with the XY length (mm) of its cuts.
    holes: Vec<(CutHole, f64)>,
}

/// One hole, the place of the tool centre when it cuts the hole, and the
/// note to record when the clip takes the hole out.
pub(super) struct CutHole {
    pub(super) at: [f64; 2],
    /// The distances (mm) of the tool centre from `at` in a cut of the hole.
    reach: (f64, f64),
    /// The radius (mm) of the circle that the tool centre goes down on. 0
    /// for a drill stroke.
    pub(super) descent_radius_mm: f64,
    note: SelectionNote,
}

impl CutHole {
    fn is_cut_by(&self, cut: &CutMove) -> bool {
        let distance = (cut.end.x - self.at[0]).hypot(cut.end.y - self.at[1]);
        (self.reach.0..=self.reach.1).contains(&distance)
    }

    /// The moves of `cuts` that cut this hole.
    pub(super) fn cuts_in<'c>(&self, cuts: &'c [CutMove]) -> impl Iterator<Item = &'c CutMove> {
        cuts.iter().filter(|cut| self.is_cut_by(cut))
    }

    /// The pitch (mm per turn) of the cuts of this hole that go down: their
    /// drop over their turn. `None` when no such cut turns. A helix has one
    /// pitch, so a part that the clip leaves out does not change it.
    pub(super) fn descent_pitch_mm(&self, cuts: &[CutMove]) -> Option<f64> {
        let (drop_mm, turned_rad) = self.cuts_in(cuts).filter(|cut| cut.drop_mm > 0.0).fold(
            (0.0, 0.0),
            |(drop, turned), cut| {
                (
                    drop + cut.drop_mm,
                    turned + cut.turned_rad(self.descent_radius_mm),
                )
            },
        );
        (turned_rad > 0.0).then(|| drop_mm * std::f64::consts::TAU / turned_rad)
    }

    /// The XY length (mm) of the cuts of this hole in `cuts`, or `None` when
    /// no move cuts it.
    fn cut_length_mm(&self, cuts: &[CutMove]) -> Option<f64> {
        self.cuts_in(cuts).map(|cut| cut.xy_mm).reduce(|a, b| a + b)
    }
}

/// One feed that cuts asked wood.
pub(super) struct CutMove {
    pub(super) end: P3,
    /// The length (mm) of the move seen from above. 0 for a vertical move.
    xy_mm: f64,
    /// How far (mm) the move goes down. Negative for a move up.
    drop_mm: f64,
    /// True for a straight move, false for an arc.
    straight: bool,
}

impl CutMove {
    /// The angle (radians) that the move turns on a circle of `radius_mm`.
    /// A straight move is a chord of the circle.
    fn turned_rad(&self, radius_mm: f64) -> f64 {
        if self.straight {
            2.0 * (self.xy_mm / (2.0 * radius_mm)).min(1.0).asin()
        } else {
            self.xy_mm / radius_mm
        }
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
        let holes = cut_holes(op, selection, tool);
        let cuts = if holes.is_empty() {
            Vec::new()
        } else {
            cut_moves(toolpath)
        };
        Self {
            op: op.op_type().label(),
            holes: holes
                .into_iter()
                .filter_map(|hole| {
                    let whole_mm = hole.cut_length_mm(&cuts)?;
                    Some((hole, whole_mm))
                })
                .collect(),
        }
    }

    /// Record one [`NoteCause::OutsideBoundary`] note for each hole that
    /// `clipped` does not cut, then one [`NoteCause::CutInPart`] note for
    /// each hole of which it cuts a part. A loss of [`CAD_ROUNDING_MM`] or
    /// less is a contact at the edge of the boundary, not a lost cut.
    pub(crate) fn record_lost(self, clipped: &Toolpath, findings: &mut GenerationFindings) {
        if self.holes.is_empty() {
            return;
        }
        let cuts = cut_moves(clipped);
        let mut notes = Vec::new();
        let mut in_part = Vec::new();
        for (hole, whole_mm) in self.holes {
            match hole.cut_length_mm(&cuts) {
                None => notes.push(hole.note),
                Some(kept_mm) if kept_mm + CAD_ROUNDING_MM < whole_mm => {
                    in_part.push(SelectionNote {
                        cause: NoteCause::CutInPart { at: hole.at },
                        ..hole.note
                    });
                }
                Some(_) => {}
            }
        }
        notes.append(&mut in_part);
        if !notes.is_empty() {
            findings.record(&SelectionNoteFinding { op: self.op, notes });
        }
    }
}

/// Each hole of the selection of `op`, one time. Empty for an op that cuts
/// no hole.
pub(super) fn cut_holes(
    op: &OperationConfig,
    selection: &ResolvedSelection<SetupFrame>,
    tool: OpTool<'_>,
) -> Vec<CutHole> {
    let mut found: Vec<CutHole> = Vec::new();
    let Ok(outcome) = op_items(selection, op, Some(tool), None) else {
        return found;
    };
    let Some(holes) = outcome.items.holes() else {
        return found;
    };
    for (index, hole) in holes.as_slice().iter().enumerate() {
        let at = [hole.xy.x, hole.xy.y];
        let Some((reach, descent_radius_mm)) = reach(op, hole, tool.cutter.diameter()) else {
            continue;
        };
        // Two items can name one hole (G-DRILLTWICE).
        let repeat = found
            .iter()
            .any(|h| same_place(h.at, at) && (h.reach.1 - reach.1).abs() < KEY_MATCH_EPS_MM);
        if repeat {
            continue;
        }
        let cause = NoteCause::OutsideBoundary { at };
        if let Some(note) = hole_note(selection.items(), holes, index, op, cause) {
            found.push(CutHole {
                at,
                reach,
                descent_radius_mm,
                note,
            });
        }
    }
    found
}

/// The distances of the tool centre from the hole centre in a cut of `hole`,
/// and the radius of the circle that the tool centre goes down on.
///
/// A drill stroke stands on the centre. A bore runs on the circle of
/// [`centre_radius`], less the finish allowance for the rough helix; the
/// middle of a chord of a turn is nearer by the factor `cos(pi / steps)`.
/// The lower limit keeps two bores of different size on one centre apart.
/// `None` for an op that cuts no hole.
fn reach(op: &OperationConfig, hole: &Hole, tool_diameter: f64) -> Option<((f64, f64), f64)> {
    if matches!(op, OperationConfig::Drill(_)) {
        return Some(((0.0, KEY_MATCH_EPS_MM), 0.0));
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
    let descent = radius - cfg.finish_allowance;
    let nearest = descent * half_step.cos();
    let reach = (nearest - KEY_MATCH_EPS_MM, radius + KEY_MATCH_EPS_MM);
    Some((reach, descent))
}

/// Each feed that cuts asked wood. The first move of a program starts at an
/// unknown point, so it is not one: a program starts with a rapid.
pub(super) fn cut_moves(toolpath: &Toolpath) -> Vec<CutMove> {
    let from_above = |p: P3| P3::new(p.x, p.y, 0.0);
    toolpath
        .moves
        .windows(2)
        .filter_map(|pair| {
            let [from, m] = pair else { return None };
            (m.move_type.is_cutting() && cuts_asked_material(m.intent)).then(|| CutMove {
                end: m.target,
                xy_mm: move_length(&from_above(from.target), &from_above(m.target), m.move_type),
                drop_mm: from.target.z - m.target.z,
                straight: matches!(m.move_type, MoveType::Linear { .. }),
            })
        })
        .collect()
}
