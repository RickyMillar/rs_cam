//! The selection highlight of the viewport (geometry selection P4.4).
//!
//! The viewport colours each drawing item of the selected toolpath by its
//! state in the `selection_status` report (the memo that generation also
//! reads). This module answers which report the viewport draws and when
//! the upload must run again. It resolves nothing itself.
//!
//! Lead ruling L-9: only the selected toolpath is highlighted (WP27), with
//! the foreign items of its selection.

use std::sync::Arc;

use rs_cam_core::compute::config::BoundarySource;
use rs_cam_core::session::{SelectionReport, SelectionTarget, ToolpathConfig};

use super::AppState;
use super::toolpath::ToolpathId;

/// The toolpath whose drawing the viewport draws: the vector source of the
/// polygon upload (`viewport::vector_source_toolpath`).
pub fn highlight_toolpath(state: &AppState) -> Option<&ToolpathConfig> {
    let id = super::viewport::vector_source_toolpath(state)?;
    state
        .session()
        .find_toolpath_config_by_id(id)
        .map(|(_, tc)| tc)
}

/// The selection the highlight shows for `tc`: the op selection when the op
/// holds one, else the boundary selection (an op with no selection slot,
/// P4.1). The same target a face click edits
/// (`SelectionTarget::for_face_pick`).
pub fn highlight_target(tc: &ToolpathConfig) -> SelectionTarget {
    SelectionTarget::for_face_pick(tc)
}

/// The report the highlight draws: the toolpath, the target and the memo's
/// `Arc`. `None` when no toolpath is drawn or the target does not resolve
/// (a boundary whose source is not a selection).
pub fn highlight_report(
    state: &AppState,
) -> Option<(ToolpathId, SelectionTarget, Arc<SelectionReport>)> {
    let tc = highlight_toolpath(state)?;
    let target = highlight_target(tc);
    let report = state.session().selection_status(tc, target).ok()?;
    Some((tc.id, target, report))
}

/// The boundary selection report of the drawn toolpath, for the
/// `boundary_outline` overlay. `None` unless its boundary is on and its
/// source is a selection.
pub fn boundary_report(state: &AppState) -> Option<Arc<SelectionReport>> {
    let tc = highlight_toolpath(state)?;
    if !tc.boundary.enabled || !matches!(tc.boundary.source, BoundarySource::Selection { .. }) {
        return None;
    }
    state
        .session()
        .selection_status(tc, SelectionTarget::Boundary)
        .ok()
}

/// Why the selected toolpath has no highlight, or `None` when it has one.
/// The `selection_states` row prints it.
pub fn highlight_refusal(state: &AppState) -> Option<&'static str> {
    let Some(tc) = highlight_toolpath(state) else {
        return Some("select a toolpath that reads a drawing");
    };
    let has_drawing = state
        .session()
        .models()
        .iter()
        .find(|m| m.id == tc.model_id)
        .is_some_and(|m| m.items.has_drawing() || m.items.has_model_edges());
    if !has_drawing {
        return Some("the selected toolpath reads no drawing");
    }
    if highlight_report(state).is_none() {
        return Some("the selected toolpath holds no selection");
    }
    None
}

/// The upload trigger of the highlight: the last report `Arc` that the
/// upload drew. A report is immutable and the memo gives a new `Arc` for
/// each build, so a change of pointer is a change of the states. The
/// detector holds the `Arc` itself, so the address cannot be reused by a
/// later report (no ABA).
#[derive(Debug, Default)]
pub struct ReportDetector {
    last: Option<Arc<SelectionReport>>,
    boundary: Option<Arc<SelectionReport>>,
}

impl ReportDetector {
    /// Compare the reports of this frame with the last ones. `true` (once)
    /// when either changed; the caller then asks for one upload.
    pub fn changed(
        &mut self,
        now: Option<Arc<SelectionReport>>,
        boundary: Option<Arc<SelectionReport>>,
    ) -> bool {
        let same = |a: &Option<Arc<SelectionReport>>, b: &Option<Arc<SelectionReport>>| match (a, b)
        {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if same(&self.last, &now) && same(&self.boundary, &boundary) {
            return false;
        }
        self.last = now;
        self.boundary = boundary;
        true
    }

    /// Read this frame's reports from `state` and compare them
    /// ([`Self::changed`]).
    pub fn changed_in(&mut self, state: &AppState) -> bool {
        let now = highlight_report(state).map(|(_, _, report)| report);
        let boundary = boundary_report(state);
        self.changed(now, boundary)
    }
}

/// What the pointer hovers in the viewport (F4, design F §4.5): ONE slot
/// per frame. [`hover_target`] is the one rule that fills it.
#[derive(Debug, Clone, PartialEq)]
pub enum HoverTarget {
    /// A drawing item, a STEP edge or an STL face key: the hover ring
    /// (`hover_lines`) draws it.
    Item(rs_cam_core::selection::MatchKey),
    /// A STEP face: the face state words light it. Outside pick mode any
    /// face under the pointer; in pick mode a pickable face only.
    Face(
        super::job::ModelId,
        rs_cam_core::geometry::enriched_mesh::FaceGroupId,
    ),
}

impl HoverTarget {
    /// True for an item (the hover ring reads it).
    pub fn is_item(&self) -> bool {
        matches!(self, Self::Item(_))
    }

    /// True for a face (the face state words read it).
    pub fn is_face(&self) -> bool {
        matches!(self, Self::Face(..))
    }
}

/// THE hover rule (F4; live look 2026-10-29). In pick mode (`pick_mode_on`):
///
/// 1. a pickable STEP face under the pointer (`pick_face`: the pick-mode
///    hit is a face and its key is `Ok`) lights as a face;
/// 2. else the pick-mode item (`pick_item`, a key that is `Ok`) rings;
/// 3. else the Geometry tab row under the pointer (`row_hover`) rings;
/// 4. else nothing: a face that no chip admits, or whose key is `Err`
///    (a side face), gets no hover.
///
/// Outside pick mode the row rings, else the STEP face under the pointer
/// (`scene_face`) lights, as before.
pub fn hover_target(
    pick_mode_on: bool,
    pick_face: Option<(
        super::job::ModelId,
        rs_cam_core::geometry::enriched_mesh::FaceGroupId,
    )>,
    pick_item: Option<&rs_cam_core::selection::MatchKey>,
    row_hover: Option<&rs_cam_core::selection::MatchKey>,
    scene_face: Option<(
        super::job::ModelId,
        rs_cam_core::geometry::enriched_mesh::FaceGroupId,
    )>,
) -> Option<HoverTarget> {
    let face = |(model, face)| HoverTarget::Face(model, face);
    if pick_mode_on {
        pick_face
            .map(face)
            .or_else(|| pick_item.cloned().map(HoverTarget::Item))
            .or_else(|| row_hover.cloned().map(HoverTarget::Item))
    } else {
        row_hover
            .cloned()
            .map(HoverTarget::Item)
            .or_else(|| scene_face.map(face))
    }
}

/// The pickable face of the pick-mode hit that may light as a face (round
/// 4): an area op (`FaceFeedback::Fill`) lights the face; a contour op
/// (`Ring`) does not, so the hover rings the face's item key instead
/// ([`hover_target`] then takes the pick item).
pub fn pick_mode_face(
    feedback: rs_cam_core::compute::catalog::FaceFeedback,
    pick_face: Option<(
        super::job::ModelId,
        rs_cam_core::geometry::enriched_mesh::FaceGroupId,
    )>,
) -> Option<(
    super::job::ModelId,
    rs_cam_core::geometry::enriched_mesh::FaceGroupId,
)> {
    pick_face.filter(|_| feedback == rs_cam_core::compute::catalog::FaceFeedback::Fill)
}

/// The upload trigger of the hover (geometry selection P4.5, F4): the
/// target that the hover buffers last drew. The viewport asks for one
/// upload on a CHANGE of the target only, never per frame (V13, G-LV.1):
/// the hover ring when an item comes or goes, the face state words when a
/// face comes or goes. A pointer move never rebuilds the drawing buffer or
/// a mesh.
#[derive(Debug, Default)]
pub struct HoverDetector {
    last: Option<HoverTarget>,
}

impl HoverDetector {
    /// Compare the hover target of this frame with the last one. `true`
    /// (once) when it changed; the caller then asks for the uploads.
    pub fn changed(&mut self, now: Option<HoverTarget>) -> bool {
        if self.last == now {
            return false;
        }
        self.last = now;
        true
    }

    /// The target the hover buffers draw. The hover ring and the face state
    /// upload read this one slot.
    pub fn hovered(&self) -> Option<&HoverTarget> {
        self.last.as_ref()
    }

    /// The hovered item, for the hover ring.
    pub fn hovered_item(&self) -> Option<&rs_cam_core::selection::MatchKey> {
        match self.last.as_ref()? {
            HoverTarget::Item(key) => Some(key),
            HoverTarget::Face(..) => None,
        }
    }

    /// The hovered face, for the face state words.
    pub fn hovered_face(
        &self,
    ) -> Option<(
        super::job::ModelId,
        rs_cam_core::geometry::enriched_mesh::FaceGroupId,
    )> {
        match self.last.as_ref()? {
            HoverTarget::Face(model, face) => Some((*model, *face)),
            HoverTarget::Item(_) => None,
        }
    }
}

/// For each note of `report`, the keys of the items that "Show me" frames.
///
/// - A note of a kind the op does not cut (`NoteCause::KindNotServed`): the
///   `Skipped` items of the note's kind and layer, from `item_states` (the
///   toolpath model `model`) and from `foreign` (P4.4).
/// - A face at the top (`NoteCause::AtTheTop`, P3.7): the one face that the
///   note names (`note.first`). Each such note names one face, so "Show me"
///   frames that face only, not every skipped face of its layer (P3.8).
/// - A circle that is not of the tool size (`NoteCause::HoleFit`, P6.5):
///   the one circle that the note names.
/// - A Chamfer edge that stops short of a wall (`NoteCause::StopsShort`) or
///   that the V-bit cannot reach clear of a wall (`NoteCause::AtAWall`):
///   the first edge that the note names.
/// - A hole with no stock over it (`NoteCause::NoStock`): the hole that the
///   note names.
/// - A hole outside the machining boundary (`NoteCause::OutsideBoundary`), or
///   one that the boundary cuts in part (`NoteCause::CutInPart`): the hole
///   that the note names.
/// - A Pocket with "Cut past open sides" whose faces have no open side
///   (`NoteCause::NoOpenSide`): the first face that the note names; R-A
///   (`NoteCause::FreesThePart`): the part outline.
///
/// The keys carry the source of the item.
pub fn note_item_keys(
    model: Option<&rs_cam_core::session::LoadedModel>,
    report: &SelectionReport,
) -> Vec<Vec<rs_cam_core::selection::MatchKey>> {
    use rs_cam_core::selection::NoteCause;
    use rs_cam_core::session::ItemState;
    report
        .notes
        .iter()
        .map(|note| match note.cause {
            NoteCause::AtTheTop { .. }
            | NoteCause::HoleFit { .. }
            | NoteCause::StopsShort { .. }
            | NoteCause::AtAWall
            | NoteCause::NoStock
            | NoteCause::OutsideBoundary { .. }
            | NoteCause::CutInPart { .. }
            | NoteCause::NoOpenSide
            | NoteCause::FreesThePart => {
                vec![(*note.first.key).clone()]
            }
            NoteCause::KindNotServed => {
                let own = model.into_iter().flat_map(|m| {
                    m.items
                        .iter()
                        .zip(&report.item_states)
                        .filter(|(item, state)| {
                            **state == ItemState::Skipped
                                && item.kind() == note.kind
                                && item.layer() == note.layer.as_deref()
                        })
                        .map(|(item, _)| item.key().clone())
                });
                let foreign = report
                    .foreign
                    .iter()
                    .filter(|(key, state)| {
                        *state == ItemState::Skipped
                            && key.kind == note.kind
                            && key.layer == note.layer
                    })
                    .map(|(key, _)| key.clone());
                own.chain(foreign).collect()
            }
        })
        .collect()
}

/// The side of the drawn direction that the op of `operation` cuts beside
/// an open path (geometry selection P6.7), or `None` when it cuts on the
/// line or does not read open paths. Trace Left and Right (P6.2, O-1: the
/// tool on that side of travel) and a Pocket with Extend to stock (P6.4)
/// have a side. The side is in the DRAWING frame, as core reads it.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: OperationConfig::Trace, OperationConfig::Pocket)"
)]
pub fn open_path_side(
    operation: &rs_cam_core::compute::catalog::OperationConfig,
) -> Option<rs_cam_core::selection::PathSide> {
    use rs_cam_core::compute::catalog::OperationConfig;
    use rs_cam_core::ops::trace_path::TraceCompensation;
    use rs_cam_core::selection::PathSide;
    match operation {
        OperationConfig::Trace(cfg) => match cfg.compensation {
            TraceCompensation::None => None,
            TraceCompensation::Left => Some(PathSide::Left),
            TraceCompensation::Right => Some(PathSide::Right),
        },
        OperationConfig::Pocket(cfg) => cfg.open_paths.side(),
        _ => None,
    }
}

/// The middle of an open path by length, and the unit direction of travel
/// there, in the frame of `ring` (geometry selection P6.7: the direction
/// arrow and the side mark). `None` for a path with no length.
pub fn path_middle(ring: &[rs_cam_core::geo::P2]) -> Option<(rs_cam_core::geo::P2, [f64; 2])> {
    let lengths: Vec<f64> = ring
        .windows(2)
        .map(|pair| match pair {
            [a, b] => (b.x - a.x).hypot(b.y - a.y),
            _ => 0.0,
        })
        .collect();
    let total: f64 = lengths.iter().sum();
    if total <= f64::EPSILON {
        return None;
    }
    let mut left = total / 2.0;
    for (pair, length) in ring.windows(2).zip(&lengths) {
        let [a, b] = pair else { continue };
        if *length <= f64::EPSILON {
            continue;
        }
        if left <= *length {
            let t = left / length;
            let direction = [(b.x - a.x) / length, (b.y - a.y) / length];
            let middle = rs_cam_core::geo::P2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            return Some((middle, direction));
        }
        left -= length;
    }
    None
}

/// The point at `distance` from `middle` on `side` of the direction of
/// travel `direction` (a unit vector), in the same frame (geometry
/// selection P6.7). Left is the direction turned a quarter turn
/// counter-clockwise. The viewport computes it in the drawing frame and
/// then moves it to the display frame, so a setup that mirrors the drawing
/// (a Bottom setup) shows the mark on the side the tool cuts.
pub fn side_point(
    middle: rs_cam_core::geo::P2,
    direction: [f64; 2],
    side: rs_cam_core::selection::PathSide,
    distance: f64,
) -> rs_cam_core::geo::P2 {
    let [dx, dy] = direction;
    let sign = match side {
        rs_cam_core::selection::PathSide::Left => 1.0,
        rs_cam_core::selection::PathSide::Right => -1.0,
    };
    rs_cam_core::geo::P2::new(
        middle.x - dy * distance * sign,
        middle.y + dx * distance * sign,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(x: f64) -> rs_cam_core::selection::MatchKey {
        rs_cam_core::selection::MatchKey {
            source: rs_cam_core::selection::SourceRef::ToolpathModel,
            kind: rs_cam_core::selection::ItemKind::Loop,
            layer: None,
            anchor: [x, 0.0],
            measure: 1.0,
            brep: None,
            z: None,
        }
    }

    /// F4: one hover slot. Item, then Face, then nothing: each change fires
    /// once; the same target twice does not fire.
    #[test]
    fn one_hover_slot_fires_once_per_change_f4() {
        let face = HoverTarget::Face(
            rs_cam_core::ids::ModelId::from_raw(2),
            rs_cam_core::geometry::enriched_mesh::FaceGroupId(5),
        );
        let mut detector = HoverDetector::default();
        assert!(detector.changed(Some(HoverTarget::Item(key(1.0)))));
        assert!(!detector.changed(Some(HoverTarget::Item(key(1.0)))));
        assert_eq!(detector.hovered_item(), Some(&key(1.0)));
        assert_eq!(detector.hovered_face(), None);
        assert!(detector.changed(Some(face.clone())));
        assert!(!detector.changed(Some(face.clone())));
        assert_eq!(detector.hovered(), Some(&face));
        assert_eq!(detector.hovered_item(), None);
        assert!(detector.hovered_face().is_some());
        assert!(detector.changed(None));
        assert!(!detector.changed(None));
        assert_eq!(detector.hovered(), None);
    }
}
