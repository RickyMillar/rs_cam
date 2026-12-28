//! The Bore adapter (geometry selection P6.6, lead ruling L-11): a helix
//! mills each selected circle to its drawn size. It is a milling op, not a
//! drill cycle: the simulation sweeps its moves and the export writes them
//! as moves.
//!
//! The prologue gives the fitted holes ([`Prepared::holes`]): the hole fit
//! step (`selection::fit_holes`, rule `HoleFitRule::LargerThanTool`) keeps
//! only the circles larger than the tool, up to two tool diameters. A
//! point states no size, so the view does not serve it to a Bore.
//!
//! The floor is the op floor (`FloorOwner::OpFloor`, D9), per hole (R-B:
//! `compute::floor::hole_floors`, the spans of the prologue): one Z for
//! most references, a depth from the rim of each hole under the Top Z,
//! and the floor of each hole under "each hole floor". The hole top is the
//! resolved Top Z; on the
//! remaining stock (`RestUse::StockColumn`, D8) it is the column top over
//! the circle, read with the hole radius (the helix sweeps the whole
//! disc), and a hole with no material above its floor is dropped.

use crate::compute::catalog::{OperationConfig, RestUse};
use crate::geo::{BoundingBox3, P2, P3};
use crate::ops::bore::{BoreHole, BoreParams, bore_toolpath};
use crate::selection::{KEY_MATCH_EPS_MM, OpTool, ResolvedSelection, SetupFrame};
use crate::tool::MillingCutter;
use crate::toolpath::Toolpath;

use super::boundary_loss::{cut_holes, cut_moves};
use super::shared::{generated_with_cut_run_spans, with_depth_run_annotation};
use super::standing_material::{ColumnTop, column_top};
use super::{ExecutionContext, GeneratedToolpath, OperationError, Prepared};

/// The span label of a bore.
const SPAN_LABEL: &str = "Bore";

/// One hole that the emitted moves of a Bore cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoredHole {
    /// The XY of the centre, in the emission frame.
    pub at: [f64; 2],
    /// The radius (mm) of the circle that the tool centre goes down on:
    /// `centre_radius` less the finish allowance.
    pub descent_radius_mm: f64,
    /// The pitch (mm per turn) of the emitted helix. The kernel goes down in
    /// whole turns, so it is the pitch of the op or less. `None` when no cut
    /// goes down in a turn.
    pub pitch_mm: Option<f64>,
    /// The lowest Z of the cuts of the hole.
    pub floor_z: f64,
}

/// Row 16d: the holes that `toolpath` cuts, for the core rule of the
/// feasibility stage. It reads the emitted moves, so a hole that the
/// boundary or an obstacle takes out is not one. Empty for every op other
/// than a Bore.
pub(crate) fn bored_holes(
    op: &OperationConfig,
    selection: &ResolvedSelection<SetupFrame>,
    tool: OpTool<'_>,
    toolpath: &Toolpath,
) -> Vec<BoredHole> {
    if !matches!(op, OperationConfig::Bore(_)) {
        return Vec::new();
    }
    let cuts = cut_moves(toolpath);
    cut_holes(op, selection, tool)
        .iter()
        .filter_map(|hole| {
            let floor_z = hole.cuts_in(&cuts).map(|c| c.end.z).reduce(f64::min)?;
            Some(BoredHole {
                at: hole.at,
                descent_radius_mm: hole.descent_radius_mm,
                pitch_mm: hole.descent_pitch_mm(&cuts),
                floor_z,
            })
        })
        .collect()
}

/// Bore family adapter: the fitted circles of the op's selection.
pub(crate) fn generate_bore(
    ctx: &ExecutionContext<'_>,
    prepared: &Prepared<'_>,
    op: &OperationConfig,
) -> Result<GeneratedToolpath, OperationError> {
    let cfg = config_guard!(op, Bore, "generate_bore");
    let spans = prepared.hole_spans().ok_or_else(|| {
        OperationError::Internal("the Bore prologue gave no hole spans".to_owned())
    })?;
    let mut circles: Vec<(P2, f64, f64)> = Vec::new();
    for (hole, span) in prepared.holes()?.as_slice().iter().zip(spans) {
        let Some(d) = hole.diameter else {
            return Err(OperationError::Internal(
                "the Bore fit step gave a hole with no diameter (a point); a Bore serves \
                 circles only"
                    .to_owned(),
            ));
        };
        // Two circles of one size on one centre are one hole: bore it once
        // (G-DRILLTWICE for a Bore).
        let repeat = circles.iter().any(|(c, e, _)| {
            (c.x - hole.xy.x).abs() < KEY_MATCH_EPS_MM
                && (c.y - hole.xy.y).abs() < KEY_MATCH_EPS_MM
                && (e - d).abs() < KEY_MATCH_EPS_MM
        });
        if !repeat {
            circles.push((hole.xy, d, span.floor_z));
        }
    }
    let top_z = ctx.heights.top_z;
    let stock = (op.capabilities().rest_use == RestUse::StockColumn)
        .then(|| prepared.territory().unguarded_stock())
        .flatten();
    let holes = bore_holes(&circles, top_z, stock);
    // The helix is short; the adapter polls once before the kernel.
    if ctx.is_cancelled() {
        return Err(OperationError::Cancelled);
    }
    let params = BoreParams {
        tool_diameter: ctx.tool_def.diameter(),
        pitch: cfg.pitch,
        climb: cfg.climb,
        finish_allowance: cfg.finish_allowance,
        ramp_feed: ctx.entry_ramp_feed,
        plunge_rate: op.cut_feeds()?.plunge_rate,
        feed: op.cut_feeds()?.feed_rate,
        safe_z: ctx.heights.retract_z,
        start_clearance: crate::dressup::ENTRY_CONTACT_CLEARANCE,
    };
    let toolpath = bore_toolpath(&holes, &params)
        .map_err(|refusal| OperationError::InvalidParam(format!("Bore: {refusal}")))?;
    Ok(with_depth_run_annotation(
        generated_with_cut_run_spans(toolpath, SPAN_LABEL),
        ctx.semantic_ctx,
    ))
}

/// The holes to bore, with their tops (D8). Each circle holds its centre,
/// its diameter and its floor. On fresh stock (`stock` is `None`) each
/// hole runs from `top_z` to its floor. On the remaining stock
/// the top of a hole is the highest material within the hole radius of
/// its centre (`column_top`), capped at `top_z`; a hole with no material
/// above its floor is dropped, and a hole that the grid cannot see keeps
/// `top_z`. The stock is read only when the W2.1 guard finds it in the
/// frame of the holes.
fn bore_holes(
    circles: &[(P2, f64, f64)],
    top_z: f64,
    stock: Option<&crate::dexel_stock::TriDexelStock>,
) -> Vec<BoreHole> {
    let Some(first) = circles.first() else {
        return Vec::new();
    };
    let deepest = circles
        .iter()
        .map(|(_, _, floor)| *floor)
        .fold(f64::INFINITY, f64::min);
    let holes_bbox = circles.iter().fold(
        BoundingBox3 {
            min: P3::new(first.0.x, first.0.y, deepest),
            max: P3::new(first.0.x, first.0.y, top_z),
        },
        |mut b, (c, d, _)| {
            let r = d / 2.0;
            b.min.x = b.min.x.min(c.x - r);
            b.min.y = b.min.y.min(c.y - r);
            b.max.x = b.max.x.max(c.x + r);
            b.max.y = b.max.y.max(c.y + r);
            b
        },
    );
    let stock =
        crate::surface::stock_reference::StockReference::resolve(stock, &holes_bbox).stock();
    let mut dropped = 0_usize;
    let holes: Vec<BoreHole> = circles
        .iter()
        .filter_map(|&(centre, diameter, floor_z)| {
            let top = match stock.map(|s| column_top(s, centre, diameter / 2.0)) {
                None | Some(ColumnTop::NoEvidence) => top_z,
                Some(ColumnTop::Top(t)) => t.min(top_z),
                Some(ColumnTop::Empty) => floor_z,
            };
            if top <= floor_z {
                dropped += 1;
                return None;
            }
            Some(BoreHole {
                centre,
                diameter,
                top_z: top,
                floor_z,
            })
        })
        .collect();
    if dropped > 0 {
        tracing::info!(
            holes = holes.len(),
            dropped,
            "bore: dropped holes with no remaining stock above their floor"
        );
    }
    holes
}
