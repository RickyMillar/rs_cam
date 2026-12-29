//! 3D adaptive orchestration: main loop over Z levels + segment →
//! toolpath conversion for adaptive3d.

use crate::dexel_stock::TriDexelStock;
use crate::feeds::entry_rule::descent_feed;
use crate::geo::P3;
use crate::interrupt::{CancelCheck, Cancelled, check_cancel};
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::stock::radial_profile::RadialProfileLUT;
use crate::surface::chord_lift::lift_chords_to_leave;
use crate::surface::slope::SurfaceHeightmap;
use crate::trace::debug_trace::{DebugSpanKind, ToolpathDebugContext};

/// The Z levels a flat shelf in the surface asks for, top-down order not
/// guaranteed.
///
/// Histogram the surface heights at `tolerance` resolution and take every bin
/// holding more than 2% of the cells as a flat feature. A level lands
/// `stock_to_leave` above the bin centre, and only when it sits inside the
/// working range and no further than one bin from an `existing_levels` entry.
///
/// **One implementation.** `adaptive3d::mod`'s
/// `test_flat_area_detection_finds_shelf` re-implemented this walk verbatim
/// until 2026-09-17, so a change to the detector left the test green.
///
/// Uncovered padding counts in the denominator (see `GridZ`): the grid runs
/// one envelope radius past the mesh bbox, so the cell total over-counts and
/// the 2% threshold is correspondingly harder to clear on small models. C2
/// audit 2026-07-30: LEFT AS IS — every adaptive3d Z-level plan in the repo's
/// history is calibrated against this denominator, and re-basing it on
/// covered cells only changes flat-level insertion on every existing job.
/// Recorded, not silently changed.
#[expect(
    clippy::indexing_slicing,
    reason = "`bin` is tested against `n_bins`, which is `histogram.len()`."
)]
pub(crate) fn flat_shelf_levels(
    surface: &SurfaceHeightmap,
    surface_bottom: f64,
    stock_top_z: f64,
    tolerance: f64,
    stock_to_leave: f64,
    z_bottom: f64,
    existing_levels: &[f64],
) -> Vec<f64> {
    let total_cells = surface.z_or_bbox_floor_values().len();
    if total_cells == 0 {
        return Vec::new();
    }
    // Build histogram of surface Z values binned at tolerance resolution
    let bin_size = tolerance.max(0.05);
    let z_min_surf = surface_bottom;
    let n_bins = ((stock_top_z - z_min_surf) / bin_size).ceil() as usize + 1;
    let mut histogram = vec![0u32; n_bins];
    for &sz in surface.z_or_bbox_floor_values() {
        let bin = ((sz - z_min_surf) / bin_size).floor() as usize;
        if bin < n_bins {
            histogram[bin] += 1;
        }
    }
    // Bins with >2% of total cells represent flat features
    let threshold = (total_cells as f64 * 0.02) as u32;
    let mut flat_levels = Vec::new();
    for (i, &count) in histogram.iter().enumerate() {
        if count > threshold {
            let flat_z = z_min_surf + (i as f64 + 0.5) * bin_size + stock_to_leave;
            // Only insert if within the working range and not too close to
            // existing levels
            if flat_z > z_bottom + bin_size && flat_z < stock_top_z - bin_size {
                let too_close = existing_levels
                    .iter()
                    .any(|&zl| (zl - flat_z).abs() < bin_size);
                if !too_close {
                    flat_levels.push(flat_z);
                }
            }
        }
    }
    flat_levels
}
use crate::tool::MillingCutter;
use crate::tool::body::FedLead;
use crate::toolpath::{Toolpath, simplify_path_3d};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use tracing::{debug, info};

use super::centre_clip::CentreClip;
use super::clearing::{
    AreaMask, ClearZLevelContext, LevelProbeBuffer, MaterialRegion, PlannerCursor,
    clear_z_level_contour_parallel, clear_z_level_slice, detect_material_regions_labeled,
    waterline_cleanup,
};
use super::entry_ramp::EntryRamp;
use super::region_map::AreaRegionMap;
use super::search::{blend_corners_3d, material_remaining_at_level_diag};

use super::{
    Adaptive3dParams, Adaptive3dRuntimeAnnotation, Adaptive3dRuntimeEvent, ClearingStrategy3d,
    EntryStyle3d, RegionOrdering, ZLevelPlanMetrics,
};

/// The stay-down link distance this engine uses. There is no dial.
///
/// When a pass finishes and the next entry point is within this distance, the
/// tool stays down and feeds between them (subject to `is_clear_path_3d`);
/// otherwise it retracts to `safe_z`, rapids, and plunges.
///
/// The formula was once just `tool_radius * 6.0`, a magic constant that
/// under-scaled when the operator chose a coarse stepover, because inter-pass
/// gaps grow with stepover while the tool radius is fixed. The stepover term
/// only takes effect when stepover exceeds the tool radius; for a typical
/// stepover at or below the radius the value is unchanged. See
/// `planning/adaptive_review_2026-04.md` F-6.
///
/// CUT-05: `Adaptive3dParams::max_stay_down_dist` used to sit in front of this
/// value as an override. Its one production construction site always wrote
/// `None`, so the override never applied. The live stay-down dial is
/// `Adaptive3dParams::max_stay_down_distance_mm`, which
/// `segments_to_toolpath` reads; the two names differed only by a unit suffix.
fn default_max_link_dist(tool_radius: f64, stepover: f64) -> f64 {
    (tool_radius * 6.0).max(stepover * 6.0)
}

/// Peck the descent from `start_z` down to `entry.z` at constant XY.
/// Each peck steps down by `params.depth.depth_per_pass` and rapid-retracts a
/// small clearance for chip break before the next peck. Final feed
/// completes the descent to exactly `entry.z`. No-op if `start_z <=
/// entry.z` (already at or below the target).
///
/// Without this, entries chosen at fresh-stock XYs on deep Z levels
/// would carve a column from `start_z` down through full stock
/// thickness in one shot ("punched hole" symptom).
///
/// # The ladder is rooted at the stock, not at `safe_z` — G-PECKROOT
///
/// Callers pass `params.safe_z` as `start_z`, which is
/// `effective_safe_z(...) = max(raw, stock_top + SAFE_Z_CLEARANCE_MM)` and
/// therefore at least 5 mm above the material. This function knew nothing
/// about the stock top, so it began pecking from there: with
/// `depth_per_pass` under 5 mm, the first rung — often the first two —
/// lands entirely **in air**, fed at `plunge_rate`, each with its own
/// retract rapid after it. Measured on the live project at 2.6 mm of fed
/// air on one Z level, once per entry, plus the wasted moves.
///
/// Pecking is a chip-breaking schedule for descending through *material*;
/// above the material there is nothing to break. So the ladder now starts
/// at the stock, reached by a rapid.
///
/// **How far above the stock that rapid stops is not a new decision.**
/// [`crate::dressup::emit_ramp`] and [`crate::dressup::emit_helix`] — the
/// other two entry styles, facing the identical problem — already share one
/// rule: rapid no lower than `stock_top + ENTRY_CLEARANCE`, then feed the
/// rest. That margin exists because `stock_top_z` is a *nominal* flat value
/// and real stock is over-thickness or cupped; rapiding to the nominal
/// surface would meet material at rapid speed. Peck entry uses the same
/// constant rather than inventing a second stock-top margin that could
/// drift from it.
///
/// The consequence, stated so nobody reads this as "zero": a deliberate
/// `ENTRY_CLEARANCE` (2 mm) of fed approach survives, in place of an
/// accidental `SAFE_Z_CLEARANCE_MM` (5 mm) plus whatever rounding
/// `depth_per_pass` added. What changed is that the residual is now a
/// named, shared safety margin instead of a side effect of the retract
/// plane's height.
///
/// G-AIRPECK (D55): the ladder starts where the material starts, as the
/// helix and the ramp do (`dressup::entry_descent::rapid_to_entry_top`,
/// G-AIRRAMP). `start_z` is the sliver-safe rapid floor: the conservative
/// stock top over the cells that touch the tool disc. A cell beside the
/// disc that a previous op left (a holding frame outside the boundary)
/// holds that floor up, so a ladder from it pecked down in Depth/Pass
/// strokes through air the previous op had cleared. `contact_top` is the
/// planner's closer read of the material top (the cell-centre read,
/// `Adaptive3dSegment::RapidWithFloor::contact_z`). From the rapid floor
/// one straight feed goes down through air to `contact_top +
/// entry_clearance_mm`, the start the helix and the ramp take, and the
/// ladder starts there. `None` (a plain `Rapid` entry: no stock read) keeps
/// the ladder from the safe clearance, as before.
///
/// Row 22: `floor` is the rapid floor of the entry. The ladder starts at most
/// [`RAPID_DESCENT_BUFFER_MM`] above it, also where the rapid stopped higher
/// over a nominal top.
fn emit_peck_plunge(
    tp: &mut Toolpath,
    entry: &P3,
    start_z: f64,
    contact_top: Option<f64>,
    floor: Option<RapidFloor>,
    params: &Adaptive3dParams,
) {
    use crate::toolpath::MoveIntent;
    const PECK_CLEARANCE_MM: f64 = 0.5;
    // The shortest vertical move worth a move of its own: a gap below it
    // is not rapided (G-PECKROOT) and not fed through air (G-AIRPECK).
    const MIN_VERTICAL_MOVE_MM: f64 = 0.1;
    let dpp = params.depth.depth_per_pass.max(0.1);

    // G-PECKROOT. Never rapid below the shared stock guard, never below the
    // entry itself, and never *up* — `min(start_z)` keeps the
    // `RapidWithFloor` caller (which has already rapided down through
    // known-cleared air) from being lifted back to the stock top.
    let safe_rapid_floor = params.depth.stock_top_z + crate::dressup::ENTRY_CLEARANCE;
    let ladder_start = entry.z.max(safe_rapid_floor).min(start_z);
    if start_z - ladder_start > MIN_VERTICAL_MOVE_MM {
        tp.rapid_to_with_intent(P3::new(entry.x, entry.y, ladder_start), MoveIntent::Linking);
    }

    let mut current_z = ladder_start;
    // G-AIRPECK: the contact start, never above the ladder start. When the
    // column below it needs a peck, one straight feed goes through the air
    // above it first; when it needs none, the last feed below goes down
    // from the ladder start in one move. An air gap of
    // `MIN_VERTICAL_MOVE_MM` or less gets no feed of its own: the ladder
    // starts at the ladder start, as before, so no sub-micron move is fed.
    let peck_top = contact_top.map_or(ladder_start, |top| {
        let cap = floor.map_or(f64::INFINITY, |f| f.z + RAPID_DESCENT_BUFFER_MM);
        (top.max(entry.z) + params.entry_clearance_mm.max(0.0))
            .min(cap)
            .min(ladder_start)
    });
    if peck_top - entry.z > dpp + 1e-6 {
        if current_z - peck_top > MIN_VERTICAL_MOVE_MM {
            tp.feed_to_with_intent(
                P3::new(entry.x, entry.y, peck_top),
                params.plunge_rate,
                MoveIntent::EntryPlunge,
            );
            current_z = peck_top;
        }
    } else {
        current_z = peck_top;
    }
    while current_z - entry.z > dpp + 1e-6 {
        let next_z = current_z - dpp;
        tp.feed_to_with_intent(
            P3::new(entry.x, entry.y, next_z),
            params.plunge_rate,
            MoveIntent::EntryPlunge,
        );
        let retract_z = next_z + PECK_CLEARANCE_MM;
        tp.rapid_to_with_intent(P3::new(entry.x, entry.y, retract_z), MoveIntent::Retract);
        // Track the committed cut floor, not the retract height. If the
        // retract clearance equals or exceeds depth_per_pass, using the
        // retract height here makes the loop non-progressing.
        current_z = next_z;
    }
    tp.feed_to_with_intent(*entry, params.plunge_rate, MoveIntent::EntryPlunge);
}

/// The planner's stock proof for an F-038b keep-down link.
///
/// The planner reads its own dexel stock at the moment of the entry, so it
/// knows what the op has already cut. The emitter reads only the mesh. The
/// keep-down link therefore runs only with this proof.
#[derive(Debug, Clone, Copy)]
pub(super) struct StayDownProof {
    /// The planner tool position the corridor starts at. The emitter uses
    /// the proof only when its own previous position has this XY. (Before
    /// G-PHANTOMSTAMP an entry that coalescing removed had moved the planner
    /// position, which left a proof for a different corridor; the check
    /// stays as the guard.)
    pub(super) from: P3,
    /// The highest conservative stock top on the swept tool disc from
    /// `from` to the entry, both ends included. A link above this Z plus
    /// the clearance cuts no stock.
    pub(super) ceiling_z: f64,
}

/// P22b (ruling Q1, option (a)): the entry of one `RapidWithFloor`, when the
/// op has a bore rule (`entry_bore_rule`). The planner decides it per entry
/// (`clearing.rs::plan_entry`, `adaptive::Bore`) and stamps the same entry
/// the emitter cuts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum EntryBore {
    /// The op's entry style, unchanged (an op with no bore rule, and a door
    /// with no bore region).
    OpStyle,
    /// A helix bore: the contained helix `radius` at `pitch`. With
    /// `floor_lap` it ends with one turn at the level, so the hole is
    /// `R + radius` with a flat floor ([`super::clearing::BoreAt`]).
    Helix {
        radius: f64,
        pitch: f64,
        floor_lap: bool,
    },
    /// No helix fits here (`fit_mm` under the core floor, or no room): the
    /// entry ramps at `ramp_angle_deg`, the op's own ramp angle (ruling Q1;
    /// P29-8 lead ruling 2026-11-12; the G-CENTRECUT rules bind the ramp).
    Fallback {
        fit_mm: f64,
        core_floor_mm: f64,
        ramp_angle_deg: f64,
    },
}

/// The fixed inputs of a 3D entry's safety (`dressup::EntrySafety`): the
/// emitter and the planner's bore stamp build the safety from here, so the
/// helix the planner stamps is the helix the emitter cuts.
pub(super) struct EntryFrame<'a> {
    pub(super) mesh: &'a crate::mesh::TriangleMesh,
    pub(super) index: &'a crate::mesh::SpatialIndex,
    pub(super) cutter: &'a dyn crate::tool::MillingCutter,
    pub(super) stock_to_leave: f64,
    pub(super) entry_clearance_mm: f64,
    pub(super) ramp_feed: Option<crate::feeds::EntryRampFeed>,
    pub(super) core: Option<crate::tool::body::CoreZone>,
    /// P40: the chord lift of the entries ([`EntryFrame::chord_lift`]).
    pub(super) chord_lift: Option<crate::dressup::ChordLift>,
}

impl<'a> EntryFrame<'a> {
    /// P40: the chord lift of the entries of a 3D Rough: the tolerance of
    /// the lift of its cuts and links (`emitted_cut_path`), on when that
    /// lift is on (the op has the reduced tool of the model gouge guard,
    /// `Adaptive3dGeometry::gouge_probe`). The entry lift reads the cutter
    /// (the tool of the entry clip), not the reduced tool
    /// (`dressup::ChordLift`). The emitter and the stamp both call this.
    pub(super) fn chord_lift(
        probe: Option<&dyn crate::tool::MillingCutter>,
        chord_tolerance: f64,
    ) -> Option<crate::dressup::ChordLift> {
        probe.map(|_| crate::dressup::ChordLift {
            tolerance_mm: chord_tolerance,
        })
    }

    /// The safety of one entry: the material top and whether the planner
    /// measured it, the cell-centre contact top, the stock top under the
    /// core, and whether a helix ends with the floor lap.
    pub(super) fn safety(
        &self,
        stock_top: f64,
        stock_top_measured: bool,
        contact_top: Option<f64>,
        core_top: Option<f64>,
        helix_floor_lap: bool,
    ) -> crate::dressup::EntrySafety<'a> {
        crate::dressup::EntrySafety {
            stock_top,
            stock_top_measured,
            // G-BOARDRAPID: the planner's rapid floor holds the limit
            // (`clearing::plan_entry`).
            rapid_limit_z: f64::NEG_INFINITY,
            contact_clearance: self.entry_clearance_mm,
            contact_top,
            // Row 16i: a core tool starts at the planner floor (`stock_top`).
            core_contact_top: None,
            core_top,
            surface: Some(crate::dressup::EntrySurfaceProbe {
                mesh: self.mesh,
                index: self.index,
                cutter: self.cutter,
                stock_to_leave: self.stock_to_leave,
                // Beyond the mesh footprint stands prism stock a 2.5D
                // rough may cut; the planned leg z stands there
                // (FINDINGS.md amendment 2).
                off_mesh: crate::dressup::OffMeshEntry::Unconstrained,
                // Adaptive3d clears PRISM stock and plans its own peck ladder;
                // the bite-budgeted rest ramp is the surface family's door.
                rest_stock: None,
            }),
            // R10: a rough keeps folding; the cap is for the finishing roles.
            fold_lap_cap: None,
            ramp_feed: self.ramp_feed,
            // The planner floor is already each entry's `stock_top`.
            own_stock: None,
            helix_floor_lap,
            helix_containment: None,
            core: self.core,
            chord_lift: self.chord_lift,
        }
    }
}

/// P22b: the helix bore of one entry, from `(entry.xy, descent_floor)` down
/// to the draped `entry`, with or without the floor lap. The emitter cuts it and
/// the planner stamps the moves it writes (`clearing.rs`), so plan equals
/// cut (G-PLANSIMGAP, G-SIMCORE).
#[expect(
    clippy::too_many_arguments,
    reason = "the entry, its descent floor, the entry reads, the bore and the feed are each one input"
)]
pub(super) fn emit_bore_helix(
    tp: &mut Toolpath,
    frame: &EntryFrame<'_>,
    entry: &P3,
    descent_floor: f64,
    (material_top, measured, contact_top, core_top): (f64, bool, Option<f64>, Option<f64>),
    radius: f64,
    pitch: f64,
    floor_lap: bool,
    feed_rate: f64,
) -> Option<crate::compute::tool_config::NonCentreCuttingRefusal> {
    let start = P3::new(entry.x, entry.y, descent_floor);
    crate::dressup::emit_helix(
        tp,
        &start,
        entry,
        radius,
        pitch,
        feed_rate,
        &frame.safety(material_top, measured, contact_top, core_top, floor_lap),
    )
}

#[derive(Clone)]
pub(super) enum Adaptive3dSegment {
    /// 3D cutting path with variable Z.
    ///
    /// `descents` (G-DROPFEED): one flag for each fed move that the emitter
    /// writes for this cut, `true` where the move goes down into wood. The
    /// planner stamp writes it from the polyline that ships
    /// (`clearing.rs::stamp_emitted_segment`); it is empty before the stamp
    /// ([`Adaptive3dSegment::cut`]).
    ///
    /// `load` (row 27): `Some` for a cut that asks the stamp for the load of
    /// each fed move too. Only the perimeter sweep asks.
    Cut {
        path: Vec<P3>,
        descents: Vec<bool>,
        load: Option<PassLoadRead>,
    },
    /// Retract to safe_z, rapid XY, peck-plunge from safe_z to entry.
    Rapid(P3),
    /// Retract to safe_z, rapid XY, **rapid Z-descent through cleared
    /// air down to `rapid_floor`**, then peck-plunge from there to
    /// entry. Used when the clearing function knows the previous Z
    /// level already cleared above this XY — turning what would be a
    /// long peck-feed through cleared air into a fast rapid descent
    /// followed by a short peck through the remaining fresh material.
    /// Falls back to plain `Rapid` semantics when `rapid_floor >=
    /// safe_z` (no air gap to skip).
    ///
    /// `rapid_floor` is the conservative stock top over the entry
    /// footprint, read from the planner stock before the entry is stamped
    /// (`clearing.rs::plan_entry`). `stay_down` is the planner's stock proof
    /// for a keep-down link; without it the emitter always retracts.
    /// `contact_z` is the cell-centre stock top over the same footprint: the
    /// helix or ramp starts above it (the conservative read holds a cut
    /// edge cell at the height above the cut).
    /// `core_top_z` (P22-0c-3): for a tool that does not cut at its
    /// centre, the planner stock's top under the core disc at the entry
    /// (`stock::contact::core_material_top`, the kernel's read); the static
    /// plunge check measures from it. `None` for any other tool.
    RapidWithFloor {
        entry: P3,
        rapid_floor: RapidFloor,
        contact_z: f64,
        core_top_z: Option<f64>,
        stay_down: Option<StayDownProof>,
        /// P22b: the bore of a helix entry with a bore rule, as the
        /// planner stamped it (`clearing.rs::plan_entry`).
        bore: EntryBore,
        /// P39: the ramp of the entry, as the planner chose and stamped it
        /// (`entry_ramp::plan`). With `Legs`, `rapid_floor` and
        /// `contact_z` are the reads over the swept footprint of the legs.
        ramp: EntryRamp,
    },
    /// Feed directly at cutting depth (no retract). `descents`: as for a cut
    /// ([`Adaptive3dSegment::link`] makes it empty).
    Link { target: P3, descents: Vec<bool> },
    /// Structured runtime marker at the current point in the toolpath
    Marker(Adaptive3dRuntimeEvent),
}

impl Adaptive3dSegment {
    /// A cut that the planner stamp has not read yet.
    pub(super) fn cut(path: Vec<P3>) -> Self {
        Self::cut_with_load(path, None)
    }

    /// [`Self::cut`] that asks the stamp for `load` (row 27).
    pub(super) fn cut_with_load(path: Vec<P3>, load: Option<PassLoadRead>) -> Self {
        Self::Cut {
            path,
            descents: Vec::new(),
            load,
        }
    }

    /// A link that the planner stamp has not read yet.
    pub(super) fn link(target: P3) -> Self {
        Self::Link {
            target,
            descents: Vec::new(),
        }
    }
}

/// Row 27: the load read of a cut that the 2D plan does not plan under the
/// pass load. The planner makes it (`ClearZLevelContext::pass_load_read`), the
/// stamp fills it (`clearing::stamp_fed_moves`), the emitter caps the feeds
/// ([`emit_fed_moves`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PassLoadRead {
    /// The pass ceiling (`ClearZLevelContext::pass_ceiling`).
    pub(super) ceiling: f64,
    /// The Depth/Pass that the load normalises by.
    pub(super) depth_per_pass: f64,
    /// The feed factor of each fed move (`clearing::capped_step_factor`); 1
    /// for a move at or under the ceiling. Empty before the stamp.
    pub(super) factors: Vec<f64>,
}

/// What the planner stamp read of the fed moves of one cut or link.
struct FedReads<'a> {
    descents: &'a [bool],
    load: Option<&'a PassLoadRead>,
}

// ── Per-Z debug span ──────────────────────────────────────────────────

/// Per-Z tally returned by [`tally_segments_for_z_level`].
///
/// `cut_path_points` is the upper bound on planner stamp calls for the
/// level (each Cut path point becomes one `stamp_tool_at`). Pair it
/// with `rapid_segs + link_segs` — each rapid expands to at least one
/// peck-plunge feed that the simulator stamps but the planner does
/// not, so a large `rapid_segs` value next to a small
/// `material_remaining_post` is a hint the planner's accounting is
/// missing real material removal happening at entry/transit moves.
pub(super) struct ZLevelSegmentTally {
    pub(super) cut_segs: u64,
    pub(super) rapid_segs: u64,
    pub(super) link_segs: u64,
    pub(super) cut_mm: f64,
    pub(super) cut_path_points: u64,
}

/// Tally Cut/Rapid/Link counts and Cut path length+points for a slice
/// of segments emitted by one Z-level's clearing dispatch.
pub(super) fn tally_segments_for_z_level(segments: &[Adaptive3dSegment]) -> ZLevelSegmentTally {
    let mut tally = ZLevelSegmentTally {
        cut_segs: 0,
        rapid_segs: 0,
        link_segs: 0,
        cut_mm: 0.0,
        cut_path_points: 0,
    };
    for seg in segments {
        match seg {
            Adaptive3dSegment::Cut { path, .. } => {
                tally.cut_segs += 1;
                tally.cut_path_points += path.len() as u64;
                for pair in path.windows(2) {
                    if let [a, b] = pair {
                        let dx = b.x - a.x;
                        let dy = b.y - a.y;
                        let dz = b.z - a.z;
                        tally.cut_mm += (dx * dx + dy * dy + dz * dz).sqrt();
                    }
                }
            }
            Adaptive3dSegment::Rapid(_) | Adaptive3dSegment::RapidWithFloor { .. } => {
                tally.rapid_segs += 1;
            }
            Adaptive3dSegment::Link { .. } => tally.link_segs += 1,
            Adaptive3dSegment::Marker(_) => {}
        }
    }
    tally
}

// ── The Z levels ──────────────────────────────────────────────────────

/// The Z where the level plan starts (G-LADDERANCHOR, plan Phase 2c).
///
/// On fresh stock (`reads_prior_stock` false) it is `stock_top_z`, the top
/// of the stock box, as before. On prior stock it is the highest stock top
/// over the planner cells that still have material above
/// `surface + stock_to_leave` (the test of the material grid). The border
/// and the boundary clears run first, so a cell outside the mesh footprint
/// or outside the machining boundary does not count. The anchor is never
/// above `stock_top_z`. When no cell has material left, it is
/// `stock_top_z`.
///
/// Why: after a Face that took the stock from Z 14 to Z 12, a plan from
/// the box top put the first 8 mm level at Z 6, not at Z 4, and the
/// first level held 2 mm of air.
pub(super) fn level_anchor_z(
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    stock_to_leave: f64,
    stock_top_z: f64,
    reads_prior_stock: bool,
) -> f64 {
    if !reads_prior_stock {
        return stock_top_z;
    }
    let grid = &material_stock.z_grid;
    let mut top = f64::NEG_INFINITY;
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            let floor = surface_hm.z_or_bbox_floor_at(row, col) + stock_to_leave;
            if super::stock_has_material_above(material_stock, row, col, floor + 0.01) {
                top = top.max(super::stock_top_z_at(material_stock, row, col));
            }
        }
    }
    if top.is_finite() {
        top.min(stock_top_z)
    } else {
        stock_top_z
    }
}

/// D50: the level anchor of a consumer of a source's derived rest regions
/// (`Adaptive3dDepth::rest_top_z`): the anchor rule with the source's left
/// stock top as its ceiling, on remaining stock only. On fresh stock the
/// planner holds the stock above that top, so the anchor stays.
///
/// The top lowers only the START of the plan, never its floor:
/// [`step_levels`] always ends at `z_bottom`, and a top at or below
/// `z_bottom` is not applied (it would leave no level, so the floor would
/// move). Integration design §3.1.
pub(super) fn rest_capped_level_top(
    anchor: f64,
    rest_top_z: Option<f64>,
    z_bottom: f64,
    reads_prior_stock: bool,
) -> f64 {
    match rest_top_z {
        Some(rest_top) if reads_prior_stock && rest_top > z_bottom => anchor.min(rest_top),
        _ => anchor,
    }
}

/// D50: true when a first level at `first_level` cuts no more than one
/// Depth/Pass of stock axially at any cell the tool can reach. The anchor
/// rule ([`level_anchor_z`]) holds this by construction: the first level is
/// one Depth/Pass under the highest stock. A rest top under the anchor can
/// break it where the source left a skin thicker than one Depth/Pass of
/// this op (a source `stock_to_leave` above this op's by more than that):
/// the first level would take the whole skin. Then the caller keeps the
/// anchor.
///
/// A cell counts when its centre is inside the centre containment
/// (`Adaptive3dGeometry::centre_boundary`; empty: every cell): the level
/// plan sets the cut depth where the tool centre goes. A cell only under
/// the edge of the disc is cut at the drape of a centre beside it, with or
/// without the rest top, so it does not count. A cell's floor is THE level
/// floor ([`super::intended_floor::level_floor_z`]); a cell with no
/// material above it is skipped with the margin [`level_anchor_z`] uses.
pub(super) fn rest_ceiling_keeps_doc(
    material_stock: &TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    params: &Adaptive3dParams,
    first_level: f64,
) -> bool {
    // G-RAYCASTSLAB: the slab index gives the bit of `contains_point`.
    let reach: Vec<crate::polygon::IndexedPolygon<'_>> = params
        .geometry
        .centre_boundary
        .iter()
        .map(crate::polygon::IndexedPolygon::new)
        .collect();
    let limit = params.depth.depth_per_pass + params.geometry.tolerance;
    let grid = &material_stock.z_grid;
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            if !reach.is_empty() {
                let (x, y) = grid.cell_to_world(row, col);
                let p = crate::geo::P2::new(x, y);
                if !reach.iter().any(|q| q.contains(&p)) {
                    continue;
                }
            }
            let floor = super::intended_floor::level_floor_z(
                surface_hm.z_or_bbox_floor_at(row, col),
                params.depth.stock_to_leave,
                first_level,
            );
            if super::stock_has_material_above(material_stock, row, col, floor + 0.01)
                && super::stock_top_z_at(material_stock, row, col) - floor > limit
            {
                return false;
            }
        }
    }
    true
}

/// C4 (D63 port, `805368f98`; G-RESTDOC): the planner cells a tool whose
/// centre stays in `centre_boundary` can meet: the cells inside the
/// containment grown by R + cs/2 (the cell reach of the stamp). `None` when
/// there is no containment: every cell is in reach.
pub(super) fn tool_reach_cells(
    stock: &TriDexelStock,
    centre_boundary: &[crate::polygon::Polygon2],
    tool_radius: f64,
) -> Option<Vec<bool>> {
    if centre_boundary.is_empty() {
        return None;
    }
    let grid = &stock.z_grid;
    let grow = tool_radius.max(0.0) + grid.cell_size * 0.5;
    let reach: Vec<crate::polygon::Polygon2> = centre_boundary
        .iter()
        .flat_map(|p| crate::polygon::offset_polygon(p, -grow))
        .collect();
    // G-RAYCASTSLAB: the slab index gives the bit of `contains_point`.
    let reach: Vec<crate::polygon::IndexedPolygon<'_>> = reach
        .iter()
        .map(crate::polygon::IndexedPolygon::new)
        .collect();
    let mut cells = Vec::with_capacity(grid.rows * grid.cols);
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            let (x, y) = grid.cell_to_world(row, col);
            let p = crate::geo::P2::new(x, y);
            cells.push(reach.iter().any(|q| q.contains(&p)));
        }
    }
    Some(cells)
}

/// C4 (D63 port, G-RESTDOC): the column tops of the cells in the tool's
/// reach ([`tool_reach_cells`]), read after the border clear and BEFORE the
/// boundary clear, so a cell beyond the raw boundary that the disc meets
/// still counts. Read only with `Adaptive3dLinking::level_contour` on, on
/// prior stock.
pub(super) struct PriorStockTops {
    /// Row-major; `None` for a cell out of reach or with no material.
    pub(super) tops: Vec<Option<f64>>,
    pub(super) cols: usize,
}

impl PriorStockTops {
    pub(super) fn read(
        stock: &TriDexelStock,
        centre_boundary: &[crate::polygon::Polygon2],
        tool_radius: f64,
    ) -> Self {
        let reach = tool_reach_cells(stock, centre_boundary, tool_radius);
        let grid = &stock.z_grid;
        let mut tops = Vec::with_capacity(grid.rows * grid.cols);
        for row in 0..grid.rows {
            for col in 0..grid.cols {
                let in_reach = reach
                    .as_ref()
                    .is_none_or(|r| r.get(row * grid.cols + col).copied().unwrap_or(false));
                tops.push(
                    in_reach
                        .then(|| crate::stock::dexel::ray_top(grid.ray(row, col)).map(f64::from))
                        .flatten(),
                );
            }
        }
        Self {
            tops,
            cols: grid.cols,
        }
    }

    /// `(row, col, top)` of every reach cell that holds material.
    pub(super) fn cells(&self) -> impl Iterator<Item = (usize, usize, f64)> + '_ {
        let cols = self.cols.max(1);
        self.tops
            .iter()
            .enumerate()
            .filter_map(move |(i, top)| top.map(|t| (i / cols, i % cols, t)))
    }
}

/// C4 (D63 port): [`level_anchor_z`] on the tops the tool can reach
/// ([`PriorStockTops`]): the highest of them above `surface +
/// stock_to_leave`, never above `stock_top_z`.
pub(super) fn level_anchor_z_in_reach(
    prior: &PriorStockTops,
    surface_hm: &SurfaceHeightmap,
    stock_to_leave: f64,
    stock_top_z: f64,
) -> f64 {
    let mut top = f64::NEG_INFINITY;
    for (row, col, cell_top) in prior.cells() {
        let floor = surface_hm.z_or_bbox_floor_at(row, col) + stock_to_leave;
        if cell_top > floor + 0.01 {
            top = top.max(cell_top);
        }
    }
    if top.is_finite() {
        top.min(stock_top_z)
    } else {
        stock_top_z
    }
}

/// C4 (D63 port): [`rest_ceiling_keeps_doc`] on the tops the tool can reach
/// ([`PriorStockTops`]), so a cell under the edge of the disc beyond the raw
/// boundary counts too.
pub(super) fn rest_ceiling_keeps_doc_in_reach(
    prior: &PriorStockTops,
    surface_hm: &SurfaceHeightmap,
    params: &Adaptive3dParams,
    first_level: f64,
) -> bool {
    let limit = params.depth.depth_per_pass + params.geometry.tolerance;
    prior.cells().all(|(row, col, top)| {
        let floor = super::intended_floor::level_floor_z(
            surface_hm.z_or_bbox_floor_at(row, col),
            params.depth.stock_to_leave,
            first_level,
        );
        top <= floor + 0.01 || top - floor <= limit
    })
}

/// The levels from `z_top` down to `z_bot`: `z_top - step`,
/// `z_top - 2 step`, … while above `z_bot`, then `z_bot` itself.
///
/// The loop subtracts the step again and again, as the planner always did,
/// so that the plan keeps its exact float values.
pub(super) fn step_levels(z_top: f64, z_bot: f64, step: f64) -> Vec<f64> {
    let mut levels = Vec::new();
    if step.is_nan() || step <= 0.0 {
        if z_bot < z_top {
            levels.push(z_bot);
        }
        return levels;
    }
    let mut z = z_top - step;
    while z > z_bot {
        levels.push(z);
        z -= step;
    }
    if z_bot < z_top {
        levels.push(z_bot); // Always include final level at the surface
    }
    levels
}

/// Where a level sits in its run: its index and the run length for the
/// runtime marker, and the cell mask of the job for By Area.
#[derive(Clone, Copy)]
struct LevelSlot<'r> {
    index: usize,
    total: usize,
    region: Option<&'r AreaMask>,
    /// The Z of the next level of this plan (of the By Area job, or of the
    /// op), or `None` at its last level. The wall pass of the level reads
    /// it (`level_contour::region_wall_pass`, P42).
    next_z: Option<f64>,
}

/// Clear one Z level. The ByArea and the Global branches both call this
/// function; it pushes the level marker, runs the clearing strategy and
/// fills the `z_level_clear` debug span.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn clear_planned_level(
    ctx: &ClearZLevelContext<'_>,
    material_stock: &mut TriDexelStock,
    surface_hm: &SurfaceHeightmap,
    z_level: f64,
    slot: LevelSlot<'_>,
    segments: &mut Vec<Adaptive3dSegment>,
    cursor: &mut PlannerCursor,
    cancel: &dyn CancelCheck,
) -> Result<(), Cancelled> {
    let level_event = match slot.region {
        Some(mask) => Adaptive3dRuntimeEvent::RegionZLevel {
            region_index: mask.job + 1,
            z_level,
            level_index: slot.index + 1,
            level_total: slot.total,
            metrics: ZLevelPlanMetrics::default(),
        },
        None => Adaptive3dRuntimeEvent::GlobalZLevel {
            z_level,
            level_index: slot.index + 1,
            level_total: slot.total,
            metrics: ZLevelPlanMetrics::default(),
        },
    };
    let region = slot.region;
    let level_scope = ctx.debug.as_ref().map(|dctx| {
        let title = match slot.region {
            Some(mask) => format!(
                "Region {} Z {:.3} ({}/{})",
                mask.job + 1,
                z_level,
                slot.index + 1,
                slot.total
            ),
            None => format!("Z {:.3} ({}/{})", z_level, slot.index + 1, slot.total),
        };
        let scope = dctx.start_span(DebugSpanKind::ZLevelClear, title);
        scope.set_z_level(z_level);
        if let Some(mask) = slot.region {
            scope.set_counter("region_index", (mask.job + 1) as f64);
        }
        let diag = material_remaining_at_level_diag(
            material_stock,
            surface_hm,
            z_level,
            ctx.stock_to_leave,
        );
        scope.set_counter("material_remaining_pre", diag.fraction);
        scope.set_counter("floor_cells_total", diag.cells_total as f64);
        scope.set_counter("floor_cells_at_z", diag.cells_at_z as f64);
        scope.set_counter("floor_cells_surf_above", diag.cells_surf_above as f64);
        scope.set_counter("floor_cells_with_material", diag.cells_with_material as f64);
        scope
    });
    let segs_before = segments.len();
    match ctx.clearing_strategy {
        ClearingStrategy3d::ContourParallel => {
            segments.push(Adaptive3dSegment::Marker(level_event));
            clear_z_level_contour_parallel(
                ctx,
                material_stock,
                surface_hm,
                z_level,
                segments,
                cursor,
                region,
                cancel,
            )?;
        }
        // Geodesic Adaptive: the slice dispatch, with the geodesic plan as
        // the per-slice generator (`clearing.rs`, `plan_one_outline`).
        ClearingStrategy3d::GeodesicAdaptive => {
            clear_z_level_slice(
                ctx,
                material_stock,
                surface_hm,
                z_level,
                segments,
                cursor,
                region,
                Some(level_event),
                slot.next_z,
                cancel,
            )?;
        }
    }
    // C4: the contour of this level along the containment where the reach
    // band stands (G-RESTDOC). No band: nothing.
    let contour = super::level_contour::level_contour_pass(
        ctx,
        material_stock,
        surface_hm,
        z_level,
        segments,
        cursor,
    );
    // Repair 5: the wood of this level that the next level would take over
    // the one-pass limit. Geodesic Adaptive on fresh stock.
    let completed = match ctx.clearing_strategy {
        ClearingStrategy3d::GeodesicAdaptive => super::complete_level::complete_level(
            ctx,
            material_stock,
            surface_hm,
            super::complete_level::LevelStep {
                z_level,
                next_z: slot.next_z,
                region,
            },
            segments,
            cursor,
            cancel,
        )?,
        ClearingStrategy3d::ContourParallel => super::level_contour::LevelContourStats::default(),
    };
    if let Some(scope) = level_scope.as_ref()
        && completed.runs > 0
    {
        scope.set_counter("complete_level_runs", completed.runs as f64);
        scope.set_counter("complete_level_peak_load", completed.peak_load);
        scope.set_counter("complete_level_min_cap_factor", completed.min_factor);
    }
    if let Some(scope) = level_scope.as_ref()
        && ctx.band_edge.borrow().is_some()
    {
        scope.set_counter("contour_runs", contour.runs as f64);
        scope.set_counter("contour_peak_load", contour.peak_load);
        scope.set_counter("contour_min_cap_factor", contour.min_factor);
    }
    if let Some(scope) = level_scope {
        let tally = tally_segments_for_z_level(segments.get(segs_before..).unwrap_or(&[]));
        scope.set_counter("planner_cut_segments", tally.cut_segs as f64);
        scope.set_counter("planner_rapid_segments", tally.rapid_segs as f64);
        scope.set_counter("planner_link_segments", tally.link_segs as f64);
        scope.set_counter("planner_cut_mm", tally.cut_mm);
        scope.set_counter("planner_cut_path_points", tally.cut_path_points as f64);
        let diag_post = material_remaining_at_level_diag(
            material_stock,
            surface_hm,
            z_level,
            ctx.stock_to_leave,
        );
        scope.set_counter("material_remaining_post", diag_post.fraction);
        scope.set_counter(
            "floor_cells_with_material_post",
            diag_post.cells_with_material as f64,
        );
        scope.finish();
    }
    Ok(())
}

/// The levels of one By Area job, top down (PLAN §3.4, defect 2).
///
/// The job takes the global levels down to and including the first level at
/// or below `floor_z` (the job's lowest surface plus stock-to-leave). That
/// level drapes onto the floor, so a floor between two levels is cut. When
/// no level is at or below `floor_z`, the job takes every level.
fn job_levels(z_levels: &[f64], floor_z: f64) -> Vec<f64> {
    let end = z_levels
        .iter()
        .position(|&z| z <= floor_z + 0.01)
        .map_or(z_levels.len(), |i| i + 1);
    z_levels.iter().take(end).copied().collect()
}

/// One cell mask per kept region, in the order of `regions`.
///
/// A region owns the cells with its flood-fill label. The detector drops a
/// region with fewer than 4 cells, but those cells still hold material. The
/// first (largest) region owns them, so every material cell has a job and
/// By Area cuts the same cells as Global.
fn region_masks(regions: &[MaterialRegion], bfs_labels: &[usize], cols: usize) -> Vec<AreaMask> {
    let orphan =
        |label: usize| label != usize::MAX && !regions.iter().any(|r| r.bfs_label == label);
    let orphan_count = bfs_labels.iter().filter(|&&l| orphan(l)).count();
    if orphan_count > 0 {
        debug!(
            cells = orphan_count,
            "By Area: cells of dropped regions go to region 1"
        );
    }
    regions
        .iter()
        .enumerate()
        .filter_map(|(job, r)| {
            let owned = bfs_labels
                .iter()
                .map(|&l| l == r.bfs_label || (job == 0 && orphan(l)))
                .collect();
            AreaMask::from_owned(job, owned, cols)
        })
        .collect()
}

// ── Main loop ─────────────────────────────────────────────────────────

/// Output of [`adaptive_3d_segments`]. The `final_material_stock` and
/// `surface_heightmap` fields are exposed so tests can compare the
/// planner's internal dexel state against an independent simulator
/// replay of the emitted toolpath — see
/// `tests/adaptive3d_planner_sim_dexel_parity.rs`.
pub(super) struct Adaptive3dSegmentsResult {
    pub segments: Vec<Adaptive3dSegment>,
    /// The regions that By Area detected, for the overlay and MCP. `None`
    /// for Global. Evidence only: no planner stage reads it.
    pub area_regions: Option<AreaRegionMap>,
    /// D44: the pieces the run left to a rest pass
    /// (`ClearZLevelContext::left_pieces`; only Geodesic Adaptive leaves
    /// one). D50: each with the top Z of the slab it leaves
    /// ([`super::rest_regions::slab_top_z`]), not its level Z.
    pub left_pieces: Vec<(f64, crate::polygon::Polygon2)>,
    /// P37: the stock the plan held as material and did not plan, read on
    /// the planner stock at the end of the plan (`left_stock::left_stock`).
    pub left_stock: Option<super::LeftStock>,
    /// P22f-1: the opening decision of each region at each level
    /// (`ClearZLevelContext::region_openings`).
    pub region_openings: Vec<super::RegionOpening>,
    /// P22f-2a probe: one read per level the slice planned (empty unless
    /// the run was a probe run).
    #[cfg_attr(
        not(feature = "test-support"),
        expect(
            dead_code,
            reason = "only the `test-support` level probe reads it, so the default build reads it nowhere"
        )
    )]
    pub level_probes: Vec<super::LevelPlanProbe>,
    /// Row 44, unit tests only: the sub-sample tops of each planner cell, read
    /// from the live record of the op at its end (empty unless the run was a
    /// probe run).
    #[cfg(test)]
    pub planned_sub_samples: Vec<[crate::stock::dexel::SubSampleTop; 16]>,
    /// Test-only: planner's internal dexel state at the end of the run.
    /// The F-029 probe and the `#[cfg(test)]` module read it.
    #[cfg_attr(
        not(any(test, feature = "test-support")),
        expect(
            dead_code,
            reason = "only the `test-support` probe and the unit tests read it, so the default build reads it nowhere"
        )
    )]
    pub final_material_stock: TriDexelStock,
    /// Test-only: heightmap used to surface-drape Cut paths. Only the
    /// `#[cfg(test)]` module reads it.
    #[cfg_attr(not(test), expect(dead_code, reason = "only the unit tests read it"))]
    pub surface_heightmap: SurfaceHeightmap,
}

/// P22f-2a probe (`P22f-2_DESIGN.md` ruling 4): run the planner and return,
/// per level the Geodesic Adaptive slice planned, the cells its 2D plans
/// hold cut, each with the level's floor and the 3D planner stock top after
/// the level. A cell where the top stands above the floor is stock the 2D
/// plan holds cut. **Test door** behind `test-support`; no product reader.
#[cfg(feature = "test-support")]
pub fn debug_level_plan_probe(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    params: &super::Adaptive3dParams,
    cancel: &dyn CancelCheck,
) -> Result<Vec<super::LevelPlanProbe>, Cancelled> {
    Ok(adaptive_3d_segments_probed(mesh, index, cutter, params, None, cancel, true)?.level_probes)
}

/// F-029 probe: build the planner-internal segments + final material_stock
/// for an adaptive3d run with the given params. Exposed so the F-029
/// acceptance test can compare planner stock state to simulator stock state
/// at the same cell layout to confirm parity.
///
/// **Test door** behind `test-support` (F085). The harnesses under
/// `crates/rs_cam_core/tests` are the only callers.
#[expect(
    clippy::type_complexity,
    reason = "diagnostic probe; returns raw cell-grid metadata"
)]
#[cfg(feature = "test-support")]
pub fn debug_adaptive_3d_segments_for_f029_probe(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    params: &super::Adaptive3dParams,
    cancel: &dyn CancelCheck,
) -> Result<(Vec<f32>, usize, usize, f64, f64, f64, f64, f64), Cancelled> {
    let res = adaptive_3d_segments(mesh, index, cutter, params, None, cancel)?;
    let grid = &res.final_material_stock.z_grid;
    // Return the ray top z values (using top of last segment) per cell
    let mut tops = Vec::with_capacity(grid.rows * grid.cols);
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            let ray = grid.ray(row, col);
            let top = ray.iter().map(|s| s.exit).fold(f32::NEG_INFINITY, f32::max);
            tops.push(top);
        }
    }
    Ok((
        tops,
        grid.rows,
        grid.cols,
        grid.cell_size,
        grid.origin_u,
        grid.origin_v,
        res.final_material_stock.stock_bbox.min.z,
        res.final_material_stock.stock_bbox.max.z,
    ))
}

pub(super) fn adaptive_3d_segments(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    params: &Adaptive3dParams,
    debug_ctx: Option<&ToolpathDebugContext>,
    cancel: &dyn CancelCheck,
) -> Result<Adaptive3dSegmentsResult, Cancelled> {
    adaptive_3d_segments_probed(mesh, index, cutter, params, debug_ctx, cancel, false)
}

/// [`adaptive_3d_segments`] with the P22f-2a level probe on (`probe`): the
/// result's `level_probes` then holds one [`super::LevelPlanProbe`] per
/// level the slice planned. Off on every product path.
pub(super) fn adaptive_3d_segments_probed(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    params: &Adaptive3dParams,
    debug_ctx: Option<&ToolpathDebugContext>,
    cancel: &dyn CancelCheck,
    probe: bool,
) -> Result<Adaptive3dSegmentsResult, Cancelled> {
    let tool_radius = params.geometry.tool_radius;
    let r = cutter.radius();

    // Grid geometry: expand mesh bbox by cutter radius. If a world stock
    // XY bbox is provided (F-027), union it with the mesh-derived bounds
    // so the planner's internal `material_stock` extends across every
    // cell the simulator's per-setup dexel grid will look at. Without
    // this, cells inside the simulator grid but outside the planner grid
    // never see planner stamps; the simulator carries them as virgin
    // material across the entire toolpath, and the final pass scrapes
    // the full pre-stamp ray in one stamp → axial spike → deflection
    // Exceeds at the model-edge outliers. See finding F-027.
    let bbox = &mesh.bbox;
    let (origin_x, origin_y, extent_x, extent_y) =
        if let Some((wx_min, wy_min, wx_max, wy_max)) = params.geometry.world_stock_xy_bbox {
            (
                (bbox.min.x - r).min(wx_min),
                (bbox.min.y - r).min(wy_min),
                (bbox.max.x + r).max(wx_max),
                (bbox.max.y + r).max(wy_max),
            )
        } else {
            (
                bbox.min.x - r,
                bbox.min.y - r,
                bbox.max.x + r,
                bbox.max.y + r,
            )
        };
    let cell_size = (tool_radius / 6.0).max(params.geometry.tolerance);

    // Initialize tri-dexel material stock
    let mut material_stock = match &params.initial_stock {
        Some(stock) => stock.clone(),
        None => {
            // Stopgap validation: stock_top_z has no auto-derivation from
            // stock or mesh, and its default (30.0) is arbitrary. Warn when
            // it's clearly below the mesh — in that case the top of the
            // model won't be cut and the user probably forgot to set it.
            // See planning/adaptive_review_2026-04.md F-4.
            if params.depth.stock_top_z < bbox.max.z - 0.5 {
                tracing::warn!(
                    stock_top_z = params.depth.stock_top_z,
                    mesh_top_z = bbox.max.z,
                    "stock_top_z is below mesh top by {:.1}mm — that band of material will \
                     NOT be cut. Set stock_top_z to match your actual stock height.",
                    bbox.max.z - params.depth.stock_top_z
                );
            }
            // Sim perf item A: the grid has no cap of its own, so this
            // transient planner stock takes the legacy 16 M cap through its
            // policy role; the stock keeps the bits of before.
            let stock_cell = crate::budget::GridCapRole::TransientGrid.capped_cell(
                cell_size,
                extent_x - origin_x,
                extent_y - origin_y,
            );
            TriDexelStock::from_stock(
                origin_x,
                origin_y,
                extent_x,
                extent_y,
                bbox.min.z,
                params.depth.stock_top_z,
                stock_cell,
            )
            // G-BOARDRAPID: the grid starts at the model bottom, which can be
            // below the block.
            .with_block_bottom(params.depth.stock_bottom_z.unwrap_or(bbox.min.z))
        }
    };

    // Precompute surface heightmap (rayon parallel drop-cutter)
    #[cfg(not(target_arch = "wasm32"))]
    let t_surface = Instant::now();
    let surface_scope =
        debug_ctx.map(|ctx| ctx.start_span(DebugSpanKind::SurfaceHeightmap, "Surface heightmap"));
    debug!(
        cols = material_stock.z_grid.cols,
        rows = material_stock.z_grid.rows,
        "Precomputing surface heightmap"
    );
    let surface_hm = SurfaceHeightmap::from_mesh_with_cancel(
        mesh,
        index,
        cutter,
        material_stock.z_grid.origin_u,
        material_stock.z_grid.origin_v,
        material_stock.z_grid.rows,
        material_stock.z_grid.cols,
        material_stock.z_grid.cell_size,
        bbox.min.z,
        cancel,
    )?;
    #[cfg(not(target_arch = "wasm32"))]
    info!(
        elapsed_ms = t_surface.elapsed().as_millis() as u64,
        "Surface heightmap complete"
    );
    #[cfg(target_arch = "wasm32")]
    info!("Surface heightmap complete");
    if let Some(scope) = surface_scope.as_ref() {
        scope.set_counter("rows", material_stock.z_grid.rows as f64);
        scope.set_counter("cols", material_stock.z_grid.cols as f64);
    }

    // Compute slope map for slope-aware pre-stamping and selective waterline cleanup.
    let slope_map = surface_hm.slope_map();

    // Clear material at cells outside the mesh XY footprint.
    // Drop-cutter returns min_z for cells beyond the mesh edge, creating phantom
    // "deep material" that the tool can never reach. Mark these as already cleared
    // so the adaptive doesn't waste passes trying to cut in empty space.
    // Only clear cells whose XY center is outside the mesh bbox (with tolerance).
    //
    // F-027: when `world_stock_xy_bbox` is supplied, the planner grid was
    // widened to enclose the world stock footprint (potentially much
    // larger than `mesh.bbox + tool_radius`). The cells between the mesh
    // boundary and the world stock boundary are **real stock material**
    // that the simulator carries from the start of the toolpath — they
    // sit under workholding / off-model fixturing, not phantom drop-
    // cutter floor. Pre-fix the planner pre-cleared them (mesh-boundary
    // condition above) and emitted no cuts to touch them; the simulator
    // then carried them as virgin material until the cutter's footprint
    // swept in and the simulator's first stamp removed the full pre-
    // stamp ray (axial_engagement_mm reading the full stock height →
    // deflection Exceeds). Treating those cells as already-cleared in
    // the planner is what causes the planner↔simulator mismatch.
    //
    // Fix: only border-clear cells outside the world stock bbox. Cells
    // inside the world stock bbox keep their planner-side material so
    // the planner's clearing strategy (region detection + EDT-based
    // contour parallel / adaptive) plans passes that stamp them down
    // DPP at a time. The simulator then sees pre-cleared rays at the
    // boundary cells the same way it does for in-mesh cells.
    let border_scope =
        debug_ctx.map(|ctx| ctx.start_span(DebugSpanKind::BorderClear, "Border clear"));
    let border_margin = r * 0.5;
    let world_xy = params.geometry.world_stock_xy_bbox;
    let mut border_cleared = 0u32;
    for row in 0..material_stock.z_grid.rows {
        if row % 16 == 0 {
            check_cancel(cancel)?;
        }
        for col in 0..material_stock.z_grid.cols {
            let (x, y) = material_stock.z_grid.cell_to_world(row, col);
            let outside_mesh = x < bbox.min.x - border_margin
                || x > bbox.max.x + border_margin
                || y < bbox.min.y - border_margin
                || y > bbox.max.y + border_margin;
            if !outside_mesh {
                continue;
            }
            // F-027 inhibition: keep cells inside the world stock bbox as
            // material so the planner emits cuts to clear them in step
            // with the simulator. Outside-world-stock cells are still
            // border-cleared (they're phantom — neither in the model nor
            // in the user's stock block).
            if let Some((wx_min, wy_min, wx_max, wy_max)) = world_xy
                && x >= wx_min
                && x <= wx_max
                && y >= wy_min
                && y <= wy_max
            {
                continue;
            }
            // Clear material above the surface Z at this cell. Uncovered
            // cells (no triangle under the ray) carry a BFS rim-fill in
            // `z_values` post-audit; pre-audit they read the drop-cutter
            // floor, which made this a full-ray clear — preserve that by
            // clearing from the grid bottom for uncovered cells.
            let i = row * material_stock.z_grid.cols + col;
            let clear_z = surface_hm
                .z_at_index(i)
                .covered()
                .map_or(material_stock.stock_bbox.min.z as f32, |z| z as f32);
            material_stock
                .z_grid
                .ray_mut(row, col)
                .subtract_above(clear_z);
            border_cleared += 1;
        }
    }
    if border_cleared > 0 {
        debug!(
            cells = border_cleared,
            "Cleared border cells outside mesh footprint"
        );
    }
    if let Some(scope) = border_scope.as_ref() {
        scope.set_counter("cells", border_cleared as f64);
    }

    // C4 (D63 port, G-RESTDOC): with the contour on each level, on prior
    // stock, the column tops the tool can meet, read now, after the border
    // clear and before the boundary clear. Off: `None`, and the anchor
    // reads as before.
    let prior_tops = (params.linking.level_contour.is_some() && params.initial_stock.is_some())
        .then(|| {
            PriorStockTops::read(
                &material_stock,
                &params.geometry.centre_boundary,
                tool_radius,
            )
        });

    // Boundary clip on the internal stock. When a 2D boundary polygon is
    // provided (e.g. the model silhouette inset by tool_radius), clear
    // cells whose center is outside the boundary. This forces the bool-grid
    // polygon at every z-level to respect the boundary, so cuts emitted by
    // GeodesicAdaptive and ContourParallel stay inside it. Without this,
    // toolpath generation produces cuts across the full stock, the
    // post-generation toolpath clip then converts outside-boundary cuts to
    // rapids, and the dexel for those cells is left unstamped — deeper
    // z-levels then bite through fresh stock with full-depth axial DOC.
    // See planning/AGENTSEARCH_INVESTIGATION_LOG.md O5b for repro details.
    // Geodesic Adaptive (research C38 §11, G-CLIPAIR): the stock a disc
    // centred inside the boundary reaches stays; the region mask keeps
    // centres inside.
    let mut region_clip: Option<super::outer_band::RegionClip> = None;
    if let Some(ref boundary) = params.geometry.boundary {
        // Geodesic Adaptive with Global ordering only (§13.8: the strategy
        // test sits here, the helper is geometry only).
        let reach = (params.clearing_strategy == ClearingStrategy3d::GeodesicAdaptive
            && matches!(params.linking.region_ordering, RegionOrdering::Global))
        .then(|| super::outer_band::boundary_reach(boundary, tool_radius))
        .flatten();
        // G-RAYCASTSLAB: the slab index gives the bit of `contains_point`.
        let boundary_index = crate::polygon::IndexedPolygon::new(boundary);
        let reach_index: Option<Vec<crate::polygon::IndexedPolygon<'_>>> = reach
            .as_ref()
            .map(|r| r.iter().map(crate::polygon::IndexedPolygon::new).collect());
        let mut inside_mask: Vec<bool> = Vec::new();
        let mut boundary_cleared = 0u32;
        for row in 0..material_stock.z_grid.rows {
            if row % 16 == 0 {
                check_cancel(cancel)?;
            }
            for col in 0..material_stock.z_grid.cols {
                let (x, y) = material_stock.z_grid.cell_to_world(row, col);
                let p = crate::geo::P2::new(x, y);
                let inside = boundary_index.contains(&p);
                // Geodesic Adaptive (G-CLIPAIR): keep the cells a disc
                // centred inside the boundary reaches.
                let kept = match &reach_index {
                    Some(reach) => {
                        inside_mask.push(inside);
                        inside || reach.iter().any(|q| q.contains(&p))
                    }
                    None => inside,
                };
                if !kept {
                    // Same covered/uncovered split as the border clear:
                    // uncovered cells outside the boundary must stay fully
                    // cleared or O5b's unstamped-cell deep bite returns.
                    let i = row * material_stock.z_grid.cols + col;
                    let clear_z = surface_hm
                        .z_at_index(i)
                        .covered()
                        .map_or(material_stock.stock_bbox.min.z as f32, |z| z as f32);
                    material_stock
                        .z_grid
                        .ray_mut(row, col)
                        .subtract_above(clear_z);
                    boundary_cleared += 1;
                }
            }
        }
        if boundary_cleared > 0 {
            debug!(
                cells = boundary_cleared,
                "Cleared cells outside boundary polygon"
            );
        }
        if reach.is_some() {
            region_clip = super::outer_band::RegionClip::new(
                inside_mask,
                material_stock.z_grid.rows,
                material_stock.z_grid.cols,
            );
        }
    }

    // Row 44: one sub-sample record for the op, as the simulation keeps one
    // for the toolpath. It starts after both clears, because it reads the
    // tops at its start: a clear is not a cut.
    material_stock.begin_planned_cut();

    // Compute Z levels: the level top down to surface bottom +
    // stock_to_leave. A user-pinned heights `bottom_z`
    // (params.depth.z_floor) clamps the plan — the surface heightmap reads
    // the mesh-bbox floor through holes in open meshes, and pre-clamp there
    // was no lever to stop the final level diving there (heights audit
    // 2026-06-12, findings 2 + 3).
    let z_plan_scope =
        debug_ctx.map(|ctx| ctx.start_span(DebugSpanKind::ZLevelPlan, "Compute Z levels"));
    let surface_bottom = surface_hm.min_z_or_bbox_floor();
    let z_bottom = super::intended_floor::plan_bottom_z(
        surface_bottom,
        params.depth.stock_to_leave,
        params.depth.z_floor,
    );
    // G-LADDERANCHOR: an operation on prior stock starts the levels at the
    // top of the material it can still cut, not at the stock box top.
    let anchor = match prior_tops.as_ref() {
        Some(prior) => level_anchor_z_in_reach(
            prior,
            &surface_hm,
            params.depth.stock_to_leave,
            params.depth.stock_top_z,
        ),
        None => level_anchor_z(
            &material_stock,
            &surface_hm,
            params.depth.stock_to_leave,
            params.depth.stock_top_z,
            params.initial_stock.is_some(),
        ),
    };
    // D50: a consumer of a source's derived rest regions starts no higher
    // than the top of the stock the source left in them, but only while no
    // level then cuts more than one Depth/Pass (`rest_ceiling_keeps_doc`).
    let capped = rest_capped_level_top(
        anchor,
        params.depth.rest_top_z,
        z_bottom,
        params.initial_stock.is_some(),
    );
    let first_level = (capped - params.depth.depth_per_pass).max(z_bottom);
    let level_top = if capped < anchor
        && !match prior_tops.as_ref() {
            Some(prior) => rest_ceiling_keeps_doc_in_reach(prior, &surface_hm, params, first_level),
            None => rest_ceiling_keeps_doc(&material_stock, &surface_hm, params, first_level),
        } {
        debug!(
            anchor,
            capped,
            "D50: the rest top would put more than one Depth/Pass on the first level; kept the anchor"
        );
        anchor
    } else {
        capped
    };
    if let Some(scope) = z_plan_scope.as_ref() {
        scope.set_counter("level_top", level_top);
    }
    let mut z_levels = step_levels(level_top, z_bottom, params.depth.depth_per_pass);

    // Fix 5: Flat area detection — histogram surface Z, insert levels at shelves
    if params.depth.detect_flat_areas {
        let flat_levels = flat_shelf_levels(
            &surface_hm,
            surface_bottom,
            level_top,
            params.geometry.tolerance,
            params.depth.stock_to_leave,
            z_bottom,
            &z_levels,
        );
        if !flat_levels.is_empty() {
            debug!(count = flat_levels.len(), "Detected flat area Z levels");
            z_levels.extend(flat_levels);
            z_levels.sort_by(|a, b| b.total_cmp(a)); // Top-down order
            z_levels.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        }
    }

    info!(
        count = z_levels.len(),
        z_top = z_levels.first().copied().unwrap_or(0.0),
        z_bottom = z_levels.last().copied().unwrap_or(0.0),
        depth_per_pass = params.depth.depth_per_pass,
        "Z levels computed"
    );
    if let Some(scope) = z_plan_scope.as_ref() {
        scope.set_counter("count", z_levels.len() as f64);
        scope.set_counter("z_top", z_levels.first().copied().unwrap_or(0.0));
        scope.set_counter("z_bottom", z_levels.last().copied().unwrap_or(0.0));
    }

    let step_len = cell_size * 1.5;
    let max_link_dist = default_max_link_dist(tool_radius, params.geometry.stepover);

    let luts = PlannerLuts::of(cutter);
    // G-BOUNDARYPHANTOM: the session clips this path to the containment
    // polygons after generation; the planner applies the same clip before it
    // stamps (`centre_clip.rs`).
    let centre_clip = CentreClip::new(
        &params.geometry.centre_boundary,
        material_stock.z_grid.origin_u,
        material_stock.z_grid.origin_v,
        material_stock.z_grid.cell_size,
        material_stock.z_grid.rows,
        material_stock.z_grid.cols,
    );
    let ctx = ClearZLevelContext {
        mesh,
        index,
        cutter,
        probe: params.geometry.gouge_probe.as_deref(),
        lut: &luts.cut,
        entry_lut: luts.entry(),
        debug: debug_ctx.cloned(),
        tool_radius,
        stepover: params.geometry.stepover,
        stock_to_leave: params.depth.stock_to_leave,
        depth_per_pass: params.depth.depth_per_pass,
        tolerance: params.geometry.tolerance,
        cut_tolerance: params.emission_chord_tolerance(),
        feed_rate: params.feed_rate,
        plunge_rate: params.plunge_rate,
        step_len,
        max_link_dist,
        clearing_strategy: params.clearing_strategy,
        trochoid_cap_mult: params.trochoid_cap_mult,
        engagement_measure: params.engagement_measure,
        safe_z: params.safe_z,
        min_cutting_radius: params.geometry.min_cutting_radius,
        min_region_cut_length_mm: params.linking.min_region_cut_length_mm,
        rest_region_filter: params.linking.rest_region_filter,
        entry_floor_radius: entry_floor_radius(params, cutter.radius()),
        fresh_top: params
            .initial_stock
            .is_none()
            .then_some(params.depth.stock_top_z),
        entry_bore: entry_bore_rule(params, cutter),
        entry_ramp: entry_ramp_rule(params, cutter),
        stay_down_mm: resolved_stay_down_mm(params, cutter.radius()),
        centre_clip: centre_clip.as_ref(),
        stay_down_clearance_mm: params.linking.stay_down_clearance_mm.max(0.0),
        step_split: super::effective_step_split(params),
        keep_down_route: super::effective_keep_down_route(params),
        region_clip,
        left_pieces: std::cell::RefCell::new(Vec::new()),
        unplanned: std::cell::RefCell::new(Vec::new()),
        dropped_cut_groups: std::cell::Cell::new(0),
        one_pass: super::one_pass::OnePass::new(
            params.depth.depth_per_pass,
            params.linking.stay_down_clearance_mm,
            matches!(
                params.linking.one_pass_hold,
                super::OnePassHold::RemainingStock { .. }
            ),
        ),
        wall_pass: match &params.linking.one_pass_hold {
            super::OnePassHold::Off => None,
            super::OnePassHold::RemainingStock { link_kinematics } => {
                Some(super::level_contour::WallPass {
                    link_kinematics: link_kinematics.clone(),
                    rule: super::level_contour::WallRule::RemainingStock,
                })
            }
            super::OnePassHold::FreshStock { link_kinematics } => {
                Some(super::level_contour::WallPass {
                    link_kinematics: link_kinematics.clone(),
                    rule: super::level_contour::WallRule::FreshStock,
                })
            }
        },
        region_openings: std::cell::RefCell::new(Vec::new()),
        level_probe: probe.then(|| std::cell::RefCell::new(LevelProbeBuffer::default())),
        // C4: the reach band, when the option is on and the rough meets
        // stock beyond its containment.
        band_edge: std::cell::RefCell::new(params.linking.level_contour.as_ref().and_then(
            |contour| {
                let (prior, clip) = (prior_tops.as_ref()?, centre_clip.as_ref()?);
                super::level_contour::BandEdge::new(
                    &material_stock,
                    prior,
                    clip,
                    tool_radius,
                    params.emission_chord_tolerance(),
                    contour.link_kinematics.clone(),
                )
            },
        )),
    };

    let mut segments = Vec::new();
    let mut cursor = PlannerCursor::default();
    let mut area_regions: Option<AreaRegionMap> = None;

    match params.linking.region_ordering {
        RegionOrdering::ByArea => {
            let region_scope =
                debug_ctx.map(|ctx| ctx.start_span(DebugSpanKind::RegionDetect, "Detect regions"));
            let (regions, bfs_labels) = detect_material_regions_labeled(
                &material_stock,
                &surface_hm,
                params.depth.stock_to_leave,
            );
            // Record the detection for the overlay. No planner stage reads it.
            let mut region_map =
                AreaRegionMap::from_detection(&material_stock, &bfs_labels, &regions);
            let masks = region_masks(&regions, &bfs_labels, material_stock.z_grid.cols);
            drop(bfs_labels);
            info!(
                regions = regions.len(),
                "Detected material regions for by-area ordering"
            );
            if regions.len() == 1 {
                info!(
                    "region_ordering=ByArea detected a single material region — \
                     pass ordering matches Global. If you expected multiple \
                     regions, check mesh for connected islands or adjust \
                     min_cells detection threshold."
                );
            }
            if let Some(scope) = region_scope.as_ref() {
                scope.set_counter("regions", regions.len() as f64);
            }

            for mask in &masks {
                check_cancel(cancel)?;
                let region_idx = mask.job;
                let Some(region) = regions.get(region_idx) else {
                    continue;
                };
                let bbox = region_map
                    .regions
                    .get(region_idx)
                    .map_or([0.0; 4], |r| r.bbox_xy);
                debug!(
                    region = region_idx,
                    cells = region.cell_count,
                    z_min = format!("{:.1}", region.surface_z_min),
                    z_max = format!("{:.1}", region.surface_z_max),
                    bbox_xy = format!(
                        "[{:.1}, {:.1}, {:.1}, {:.1}]",
                        bbox[0], bbox[1], bbox[2], bbox[3]
                    ),
                    "Processing region"
                );
                segments.push(Adaptive3dSegment::Marker(
                    Adaptive3dRuntimeEvent::RegionStart {
                        region_index: region_idx + 1,
                        region_total: regions.len(),
                        cell_count: region.cell_count,
                    },
                ));

                let region_levels = job_levels(
                    &z_levels,
                    region.surface_z_min + params.depth.stock_to_leave,
                );
                region_map.set_levels(
                    u16::try_from(region_idx + 1).unwrap_or(u16::MAX),
                    &region_levels,
                );

                for (li, &z_level) in region_levels.iter().enumerate() {
                    check_cancel(cancel)?;
                    clear_planned_level(
                        &ctx,
                        &mut material_stock,
                        &surface_hm,
                        z_level,
                        LevelSlot {
                            index: li,
                            total: region_levels.len(),
                            region: Some(mask),
                            next_z: region_levels.get(li + 1).copied(),
                        },
                        &mut segments,
                        &mut cursor,
                        cancel,
                    )?;
                    // C4b (`level_contour`, the F9 fix): the walls of this
                    // region at this level, masked to the points whose tool
                    // meets no stock of another region above the level
                    // (`level_contour::keeps_to_region`). Off: the walls
                    // are cut once, at the bottom, below.
                    if params.linking.level_contour.is_some() {
                        let reach = tool_radius + cell_size * 0.5;
                        let keep = |stock: &TriDexelStock, p: P3| {
                            super::level_contour::keeps_to_region(
                                stock,
                                &surface_hm,
                                params.depth.stock_to_leave,
                                mask,
                                p,
                                z_level,
                                reach,
                            )
                        };
                        segments.push(Adaptive3dSegment::Marker(
                            Adaptive3dRuntimeEvent::WaterlineCleanup,
                        ));
                        waterline_cleanup(
                            mesh,
                            index,
                            cutter,
                            &luts.cut,
                            &slope_map,
                            &mut material_stock,
                            z_level,
                            tool_radius,
                            entry_floor_radius(params, tool_radius),
                            cell_size,
                            params.safe_z,
                            params.emission_chord_tolerance(),
                            params.geometry.min_cutting_radius,
                            params.depth.stock_to_leave,
                            &ctx,
                            Some(&keep),
                            &mut segments,
                            &mut cursor,
                            debug_ctx,
                            cancel,
                        )?;
                    }
                }
            }

            area_regions = Some(region_map);

            // Waterline cleanup once at bottom Z, after every region.
            //
            // F9 (2026-09-24): an UNMASKED per-region run would cut the
            // contours of regions that are not roughed yet, through their
            // full stock. With "Contour each level" (C4b) the region-level
            // runs above are masked; this bottom run, after every region,
            // takes the points they left.
            if let Some(&bottom) = z_levels.last() {
                segments.push(Adaptive3dSegment::Marker(
                    Adaptive3dRuntimeEvent::WaterlineCleanup,
                ));
                waterline_cleanup(
                    mesh,
                    index,
                    cutter,
                    &luts.cut,
                    &slope_map,
                    &mut material_stock,
                    bottom,
                    tool_radius,
                    entry_floor_radius(params, tool_radius),
                    cell_size,
                    params.safe_z,
                    params.emission_chord_tolerance(),
                    params.geometry.min_cutting_radius,
                    params.depth.stock_to_leave,
                    &ctx,
                    None,
                    &mut segments,
                    &mut cursor,
                    debug_ctx,
                    cancel,
                )?;
            }
        }
        RegionOrdering::Global => {
            for (level_idx, &z_level) in z_levels.iter().enumerate() {
                check_cancel(cancel)?;
                clear_planned_level(
                    &ctx,
                    &mut material_stock,
                    &surface_hm,
                    z_level,
                    LevelSlot {
                        index: level_idx,
                        total: z_levels.len(),
                        region: None,
                        next_z: z_levels.get(level_idx + 1).copied(),
                    },
                    &mut segments,
                    &mut cursor,
                    cancel,
                )?;

                // Waterline cleanup after every level. Historically this only
                // ran on `is_last_level`, which meant adaptive misses at upper
                // levels stayed for the finish pass to deal with. Running it
                // per-level trades some generation time for cleaner roughing
                // output and reduces load on the subsequent finish.
                segments.push(Adaptive3dSegment::Marker(
                    Adaptive3dRuntimeEvent::WaterlineCleanup,
                ));
                waterline_cleanup(
                    mesh,
                    index,
                    cutter,
                    &luts.cut,
                    &slope_map,
                    &mut material_stock,
                    z_level,
                    tool_radius,
                    entry_floor_radius(params, tool_radius),
                    cell_size,
                    params.safe_z,
                    params.emission_chord_tolerance(),
                    params.geometry.min_cutting_radius,
                    params.depth.stock_to_leave,
                    &ctx,
                    None,
                    &mut segments,
                    &mut cursor,
                    debug_ctx,
                    cancel,
                )?;
            }
        }
    }

    // P45: the strip pass of an op on remaining stock, after its last
    // level (`level_contour::strip_pass`).
    if let Some(&bottom) = z_levels.last()
        && params.clearing_strategy == ClearingStrategy3d::GeodesicAdaptive
    {
        check_cancel(cancel)?;
        super::level_contour::strip_pass(
            &ctx,
            &mut material_stock,
            &surface_hm,
            bottom,
            &mut segments,
            &mut cursor,
        );
    }
    let left_stock = super::left_stock::left_stock(
        &ctx.unplanned.take(),
        ctx.dropped_cut_groups.get(),
        &ctx.one_pass,
        &material_stock,
        &surface_hm,
        params.depth.stock_to_leave,
        // P44: the stock that stands where the tool fits at the end of the
        // plan (the strip read only on remaining stock, where the planner
        // cell is the simulation cell).
        || {
            z_levels
                .last()
                .map(|&bottom| super::left_stock::StandingRead {
                    standing: super::standing::standing_cells(
                        &ctx,
                        &material_stock,
                        &surface_hm,
                        bottom,
                        ctx.one_pass.on,
                    ),
                    z_level: bottom,
                    line_inset_mm: super::level_contour::contour_line_inset(
                        material_stock.z_grid.cell_size,
                        ctx.cut_tolerance,
                    ),
                })
        },
        tool_radius,
    );
    #[cfg(test)]
    let planned_sub_samples = if probe {
        let grid = &material_stock.z_grid;
        (0..grid.rows * grid.cols)
            .map(|i| grid.sub_sample_tops(i / grid.cols, i % grid.cols))
            .collect()
    } else {
        Vec::new()
    };
    material_stock.end_planned_cut();
    Ok(Adaptive3dSegmentsResult {
        segments,
        area_regions,
        left_stock,
        // D50: a piece left at a level leaves the slab from that level up to
        // the level above it, so the result carries the slab top.
        left_pieces: ctx
            .left_pieces
            .take()
            .into_iter()
            .map(|(z, piece)| {
                (
                    super::rest_regions::slab_top_z(z, level_top, &z_levels),
                    piece,
                )
            })
            .collect(),
        region_openings: ctx.region_openings.take(),
        level_probes: ctx
            .level_probe
            .as_ref()
            .map(|probe| probe.take().done)
            .unwrap_or_default(),
        #[cfg(test)]
        planned_sub_samples,
        final_material_stock: material_stock,
        surface_heightmap: surface_hm,
    })
}

// ── Public API ────────────────────────────────────────────────────────

/// F-038b: maximum mesh Z along the XY straight line between two points.
///
/// Drops a flat-tip probe down at evenly-spaced samples along
/// `from`→`to` using `crate::surface::dropcutter::point_drop_cutter`. Returns the
/// maximum Z reported by any sample, or `None` if the cutter never
/// contacted the mesh along the line (line is entirely off-mesh).
///
/// Used by `segments_to_toolpath` to decide whether a `Rapid` / `RapidWithFloor`
/// transition can be replaced with a keep-tool-down feed link.
///
/// Note we use the operative `cutter` so the height respects the tool's
/// actual contact geometry (ball-tip vs flat-tip vs taper). Sampling
/// frequency is 10 stations (incl. endpoints) — matches the F-038b spec.
fn max_mesh_z_along_line(
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
    from_xy: (f64, f64),
    to_xy: (f64, f64),
    samples: usize,
) -> Option<f64> {
    let samples = samples.max(2);
    let mut max_z = f64::NEG_INFINITY;
    let mut any_contact = false;
    for i in 0..samples {
        let t = i as f64 / (samples - 1) as f64;
        let x = from_xy.0 + t * (to_xy.0 - from_xy.0);
        let y = from_xy.1 + t * (to_xy.1 - from_xy.1);
        let cl = crate::surface::dropcutter::point_drop_cutter(x, y, mesh, index, cutter);
        if cl.contacted && cl.z.is_finite() && cl.z > max_z {
            max_z = cl.z;
            any_contact = true;
        }
    }
    if any_contact { Some(max_z) } else { None }
}

/// F-038b: the resolved stay-down distance. `None` on the ONE dial
/// `max_stay_down_distance_mm` gives 8 x tool diameter (the Fusion HSM
/// roughing default); `Some(0.0)` turns the keep-down link off. The planner
/// (for the stock proof) and the emitter (for the link) read this one value.
pub(super) fn resolved_stay_down_mm(params: &Adaptive3dParams, tool_radius: f64) -> f64 {
    params
        .linking
        .max_stay_down_distance_mm
        .unwrap_or(tool_radius * 2.0 * crate::compute::config::LINK_MAX_DISTANCE_OVER_D)
}

/// G-SIMCORE (P22-0b): the two tables of the planner stock.
///
/// - `cut`: the table of the cut and link stamps, the simulation's own
///   (`RadialProfileLUT::for_stock_stamp`): a non-centre-cutting tool cuts
///   with its blade ring only, so the planner stock keeps the wood that the
///   simulation keeps.
/// - `entry`: the table of the entry stamps (`Rapid`, `RapidWithFloor` in
///   `clearing.rs::stamp_emitted_segment`). The planner models an entry as a
///   vertical descent, but the emitter ships the ramp at the limit angle or
///   a helix with `r_h >= d_core / 2` for such a tool, and both cut the core
///   column. A ring stamp of the vertical model would leave a post that the
///   shipped entry does not leave, so the entry keeps the envelope
///   (`RadialProfileLUT::from_cutter`).
///
/// A centre-cutting tool has one table: the two are the same object.
pub(super) struct PlannerLuts {
    pub(super) cut: RadialProfileLUT,
    envelope: Option<RadialProfileLUT>,
}

impl PlannerLuts {
    pub(super) fn of(cutter: &dyn MillingCutter) -> Self {
        let samples = crate::stock::radial_profile::LUT_SAMPLES;
        let cut = crate::tool::body::cut_table(cutter, samples);
        let envelope = cut
            .blade_ring_core_sq()
            .is_some()
            .then(|| crate::tool::body::envelope_table(cutter, samples));
        Self { cut, envelope }
    }

    /// The table of the entry stamps.
    pub(super) fn entry(&self) -> &RadialProfileLUT {
        self.envelope.as_ref().unwrap_or(&self.cut)
    }
}

/// P22b (ruling Q1, option (a)): the helix bore rule of the op, or `None`.
/// The ONE owner of the question "does this op plan its helix as a bore":
///
/// - Geodesic Adaptive with a helix entry: yes, for each tool.
/// - Contour Parallel with a helix entry: only for a tool that does not cut
///   at its centre (cut safety row 43). Its first ring runs beside the wall. A
///   helix that goes over the wall ends at the rim, and the ring then goes
///   down only at the core limit, so a wedge of wood stays. A tool that cuts
///   at its centre goes down to the level at the entry and keeps its motion.
/// - A ramp or plunge op keeps its entry (ruling Q1: no lie to the user).
fn entry_bore_rule(
    params: &Adaptive3dParams,
    cutter: &dyn crate::tool::MillingCutter,
) -> Option<super::clearing::EntryBoreRule> {
    let core = crate::tool::body::core_of(cutter);
    let plans_a_bore = match params.clearing_strategy {
        ClearingStrategy3d::GeodesicAdaptive => true,
        ClearingStrategy3d::ContourParallel => core.is_some(),
    };
    match effective_entry_style(params.entry_style, cutter) {
        EntryStyle3d::Helix {
            radius,
            pitch,
            fallback_ramp_angle_deg,
        } => plans_a_bore.then(|| super::clearing::EntryBoreRule {
            helix_radius: radius,
            pitch,
            core_floor_mm: crate::dressup::helix_core_floor_mm(core),
            entry_clearance_mm: params.entry_clearance_mm,
            fallback_ramp_angle_deg,
        }),
        EntryStyle3d::Ramp { .. } | EntryStyle3d::Plunge => None,
    }
}

/// P39: the ramp rule of the op, when its entries ramp (a stated ramp, or
/// the G-CENTRECUT ramp of a plunge op); else `None`.
fn entry_ramp_rule(
    params: &Adaptive3dParams,
    cutter: &dyn crate::tool::MillingCutter,
) -> Option<super::entry_ramp::RampRule> {
    match effective_entry_style(params.entry_style, cutter) {
        EntryStyle3d::Ramp { max_angle_deg } => Some(super::entry_ramp::RampRule {
            angle_deg: max_angle_deg,
            entry_clearance_mm: params.entry_clearance_mm,
        }),
        EntryStyle3d::Plunge | EntryStyle3d::Helix { .. } => None,
    }
}

/// The radius over which the planner reads an entry's rapid floor: the tool
/// radius, plus the helix radius for a helix entry, whose turns sweep that
/// far from the entry XY.
pub(super) fn entry_floor_radius(params: &Adaptive3dParams, tool_radius: f64) -> f64 {
    match params.entry_style {
        EntryStyle3d::Helix { radius, .. } => tool_radius + radius.max(0.0),
        EntryStyle3d::Plunge | EntryStyle3d::Ramp { .. } => tool_radius,
    }
}

/// The emitter uses a [`StayDownProof`] only when its previous tool position
/// is this close in XY to the proof's `from`. The drape, the RDP and the
/// corner blend keep a cut's end point, so a matching corridor agrees to
/// far less than this.
const STAY_DOWN_FROM_XY_EPS_MM: f64 = 0.05;

/// F-038b: the Z of the keep-tool-down feed link from a previous tool
/// position `from` to a new entry point `to`, or `None` when the link is
/// refused (the caller then retracts). The emitter
/// ([`try_emit_stay_down_link`]) and Geodesic Adaptive's region score
/// (`clearing.rs`, C29) both call it, so the score reads the emitter's own
/// test.
///
/// Algorithm:
///   1. Reject if `xy_distance(from, to) > max_stay_down_distance_mm`.
///   2. Sample mesh heightfield (`samples` evenly spaced incl. endpoints).
///   3. `link_z = max(samples_max + clearance, from.z, to.z,
///      stock_ceiling + clearance, descend_to_z)`. `stock_ceiling` is the
///      planner's [`StayDownProof::ceiling_z`]: the traverse cuts no stock.
///   4. Reject if `link_z > safe_z` (the retract is no longer).
///   5. Reject if `link_z > to.z + cutter_length` (the shank would enter
///      uncut material above the new entry point that the tool can't cut).
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn stay_down_link_z(
    from: P3,
    to: P3,
    descend_to_z: f64,
    stock_ceiling: f64,
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
    max_stay_down_distance_mm: f64,
    clearance_mm: f64,
    stock_to_leave: f64,
    safe_z: f64,
) -> Option<f64> {
    if max_stay_down_distance_mm <= 0.0 {
        return None;
    }
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let xy_dist = (dx * dx + dy * dy).sqrt();
    if xy_dist > max_stay_down_distance_mm {
        return None;
    }

    // F-038b spec sample count = 10 (incl. endpoints).
    let max_mesh = max_mesh_z_along_line(mesh, index, cutter, (from.x, from.y), (to.x, to.y), 10);
    // If the line is entirely off-mesh, the terrain doesn't constrain
    // us; fall back to from.z/to.z as the height ceiling.
    let terrain_max = max_mesh.unwrap_or(f64::NEG_INFINITY);
    // Hold the stock-to-leave under the link, not just a bare clearance: the
    // link must clear `terrain + stock_to_leave` so it doesn't shave the leave
    // off material it passes over. Still at least `clearance_mm` above terrain.
    // The stock ceiling is the planner's reading of what the op has NOT cut
    // yet; the surface alone let the link descend into that stock.
    let link_z = (terrain_max + stock_to_leave.max(clearance_mm))
        .max(stock_ceiling + clearance_mm)
        .max(from.z)
        .max(to.z)
        .max(descend_to_z);

    // Safety guard 1: link Z above safe_z means the terrain peak is
    // above the safe height. Retract is the right answer.
    if link_z > safe_z + 1e-9 {
        return None;
    }
    // Safety guard 2: the cutter's cutting length bounds how far above
    // `to.z` the shank can engage material. If the link Z requires the
    // shank to rise above `to.z + cutter_length`, the un-cuttable shank
    // would intersect the heightfield-sampled material. Retract.
    let cutter_length = cutter.length();
    if cutter_length > 0.0 && link_z > to.z + cutter_length + 1e-9 {
        return None;
    }
    Some(link_z)
}

/// F-038b: attempt to emit a keep-tool-down feed link between a previous
/// tool position and a new entry point. Returns `true` if the link was
/// emitted (caller skips the retract and the rapids), `false` otherwise
/// (caller falls back to the retract path).
///
/// The link ends at `(to.xy, descend_to_z)`, the entry's rapid floor. It
/// never descends into stock: the entry style emitter (peck, helix, ramp)
/// takes the material below `descend_to_z`, as it does after a retract.
///
/// [`stay_down_link_z`] decides the link and its Z. Then this emits up to
/// three feed moves @ feed_rate, all tagged `MoveIntent::Linking`: (a)
/// ascend at the start XY to link_z, (b) XY traverse at link_z to the entry
/// XY, (c) descend through air to `descend_to_z`. Each step is skipped if
/// it has no length.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
fn try_emit_stay_down_link(
    tp: &mut Toolpath,
    from: P3,
    to: P3,
    descend_to_z: f64,
    stock_ceiling: f64,
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
    max_stay_down_distance_mm: f64,
    clearance_mm: f64,
    stock_to_leave: f64,
    safe_z: f64,
    feed_rate: f64,
) -> bool {
    let Some(link_z) = stay_down_link_z(
        from,
        to,
        descend_to_z,
        stock_ceiling,
        mesh,
        index,
        cutter,
        max_stay_down_distance_mm,
        clearance_mm,
        stock_to_leave,
        safe_z,
    ) else {
        return false;
    };
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let xy_dist = (dx * dx + dy * dy).sqrt();

    use crate::toolpath::MoveIntent;
    // Step (a): ascend at the current XY to link_z if needed.
    if link_z > from.z + 1e-9 {
        tp.feed_to_with_intent(
            P3::new(from.x, from.y, link_z),
            feed_rate,
            MoveIntent::Linking,
        );
    }
    // Step (b): XY traverse at link_z.
    if xy_dist > 1e-9 {
        tp.feed_to_with_intent(P3::new(to.x, to.y, link_z), feed_rate, MoveIntent::Linking);
    }
    // Step (c): descend through air to the entry's rapid floor.
    if descend_to_z < link_z - 1e-9 {
        tp.feed_to_with_intent(
            P3::new(to.x, to.y, descend_to_z),
            feed_rate,
            MoveIntent::Linking,
        );
    }
    true
}

/// The height (mm) above the planner's rapid floor at which an entry's
/// rapid descent stops and the entry style takes over at the plunge feed.
/// The emitter, the planner's stamp mirror and the air-run crossover cost
/// all read this one value.
pub(super) const RAPID_DESCENT_BUFFER_MM: f64 = 0.5;

/// The rapid floor of one entry: the planner's conservative stock top over
/// the entry footprint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RapidFloor {
    pub(super) z: f64,
    /// Row 22: `z` is a measure, not the nominal top of the planner's own
    /// fresh stock (`dressup::top_is_measured`).
    pub(super) measured: bool,
}

impl RapidFloor {
    /// How far above the floor the rapid stops (mm).
    fn clearance_mm(self) -> f64 {
        if self.measured {
            RAPID_DESCENT_BUFFER_MM
        } else {
            crate::dressup::ENTRY_CLEARANCE
        }
    }
}

/// The Z at which an entry's rapid descent stops: the rapid floor plus its
/// clearance ([`RAPID_DESCENT_BUFFER_MM`], or `dressup::ENTRY_CLEARANCE`
/// over a nominal top), never above `safe_z` and never below the entry. With
/// no floor (off the stock grid) the column below `safe_z` may hold uncut
/// stock, so the descent stops at `safe_z` (UX-dial-in B1).
///
/// The emitter ([`segments_to_toolpath`]) and the planner's stamp mirror
/// (`clearing.rs::stamp_emitted_segment`) both call this, so the planner
/// stamps the descent the emitter writes.
pub(super) fn descent_start_z(floor: Option<RapidFloor>, safe_z: f64, entry_z: f64) -> f64 {
    floor.map_or(safe_z, |floor| {
        (floor.z + floor.clearance_mm()).min(safe_z).max(entry_z)
    })
}

/// The Z at which a keep-down link to an entry ends. The link is a feed, so
/// it goes down to [`RAPID_DESCENT_BUFFER_MM`] above the floor, also over a
/// nominal top (row 22).
fn link_end_z(floor: Option<RapidFloor>, safe_z: f64, entry_z: f64) -> f64 {
    let fed = floor.map(|floor| RapidFloor {
        measured: true,
        ..floor
    });
    descent_start_z(fed, safe_z, entry_z)
}

/// Convert segments to a toolpath and collect annotations.
///
/// `mesh` + `index` + `cutter` were added in F-038b to enable per-link
/// mesh-heightfield queries for the keep-tool-down planner. Call sites
/// that don't have a real mesh handy (pure-unit tests of segment shape)
/// can still build a trivial flat mesh via `crate::mesh::make_test_flat`
/// — the F-038b probe is a no-op when `params.linking.max_stay_down_distance_mm`
/// resolves to 0.0, so the cutter/mesh values don't affect behaviour in
/// that case.
/// Hold the stock-to-leave along a cut path ("drape" / gouge guard).
///
/// The per-Z-level lift sets each cut point's Z from a SINGLE grid-cell
/// surface lookup (`SurfaceHeightmap::z_or_bbox_floor_at_world` rounds to one cell),
/// and straight segments are emitted between possibly-sparse points. Over a
/// textured / high-frequency surface this leaks two ways: (1) a point that
/// rounds to a lower neighbouring cell, and (2) a segment whose interior
/// crosses a surface peak that neither endpoint sampled — both let the flat
/// tool's footprint cut below `surface + stock_to_leave`, eating the leave or
/// gouging the part. (Measured on wanaka: scattered cells cut to/below the
/// keep surface vs a held ~4 mm leave elsewhere.)
///
/// This resamples the path to `<= max_step` XY spacing and lifts every point
/// (original and inserted) to at least the radius-aware tool rest height
/// (`point_drop_cutter`, the true footprint maximum) plus `stock_to_leave`.
/// It only ever RAISES Z (`max` with the planned cut Z), so a legitimately
/// deep cut into a genuinely deep, tool-reachable region is preserved while a
/// dip into adjacent higher material is lifted back to the leave. Sampling at
/// `max_step <= tool_radius` does NOT stop a straight segment between two
/// samples from dipping under the surface: a point beside the path can be
/// within a tool radius of the tool between the samples and farther than a
/// radius from both (G-DRAPEGAP). [`lift_chords_to_leave`] closes that gap on
/// the path that ships (`emitted_cut_path`, `emitted_link_path`).
/// Single-point counterpart of [`drape_path_to_leave`]: lift one point to at
/// least the radius-aware rest height + `stock_to_leave`. Used to protect
/// entry destinations (peck-plunge / helix / ramp descend to this Z) so an
/// entry whose footprint laps higher neighbouring material can't plunge below
/// the leave. Only ever raises Z.
pub(super) fn drape_point(
    p: &P3,
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
    stock_to_leave: f64,
) -> P3 {
    let cl = crate::surface::dropcutter::point_drop_cutter(p.x, p.y, mesh, index, cutter);
    if cl.contacted && cl.z.is_finite() {
        P3::new(p.x, p.y, p.z.max(cl.z + stock_to_leave))
    } else {
        *p
    }
}

pub(super) fn drape_path_to_leave(
    path: &[P3],
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
    stock_to_leave: f64,
    max_step: f64,
) -> Vec<P3> {
    if path.len() < 2 {
        return path.to_vec();
    }
    let step = max_step.max(0.1);
    let drape_pt = |x: f64, y: f64, z: f64| -> P3 {
        let cl = crate::surface::dropcutter::point_drop_cutter(x, y, mesh, index, cutter);
        if cl.contacted && cl.z.is_finite() {
            P3::new(x, y, z.max(cl.z + stock_to_leave))
        } else {
            P3::new(x, y, z)
        }
    };
    let mut out: Vec<P3> = Vec::with_capacity(path.len() * 2);
    if let Some(p0) = path.first() {
        out.push(drape_pt(p0.x, p0.y, p0.z));
    }
    for w in path.windows(2) {
        if let [a, b] = w {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let dist = (dx * dx + dy * dy).sqrt();
            let n = (dist / step).ceil().max(1.0) as usize;
            for i in 1..=n {
                let t = i as f64 / n as f64;
                out.push(drape_pt(a.x + t * dx, a.y + t * dy, a.z + t * (b.z - a.z)));
            }
        }
    }
    out
}

/// The cut path the emitter ships and the planner stamps for a cut `path`:
/// [`drape_path_to_leave`], then `simplify_path_3d` at `tolerance`, then
/// `blend_corners_3d` at `min_cutting_radius`, then [`lift_chords_to_leave`]
/// with `probe` (`None`: no lift), then [`clamp_descents_to_limit`].
/// ONE function: `segments_to_toolpath` and `clearing::shipped_cut_path` both
/// call it, so the stamp and the emission cannot drift (G-PHANTOMSTAMP).
///
/// `anchor` is where the tool stands before the cut. `lead` is the fed
/// chain of that tool (P36 B, [`FedLead`]): each caller keeps ONE lead per
/// tool and gives it to every cut and link, so the core rule reads the
/// chain across the joins.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn emitted_cut_path(
    path: &[P3],
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
    probe: Option<&dyn crate::tool::MillingCutter>,
    stock_to_leave: f64,
    tolerance: f64,
    min_cutting_radius: f64,
    anchor: Option<P3>,
    lead: &mut FedLead,
) -> Vec<P3> {
    let draped = drape_path_to_leave(path, mesh, index, cutter, stock_to_leave, cutter.radius());
    let simplified = simplify_path_3d(&draped, tolerance);
    let blended = blend_corners_3d(&simplified, min_cutting_radius);
    let lifted = match probe {
        Some(probe) => {
            lift_chords_to_leave(&blended, mesh, index, probe, stock_to_leave, tolerance)
        }
        None => blended,
    };
    clamp_descents_to_limit(lifted, anchor, lead, cutter)
}

/// K5 CentreCut, the plan stage (feeds contract P7 commit C): a tool that
/// does not cut at its centre (`tool::body::core_of`) never descends along a
/// cut or a link faster than its core zone allows. P22-0c-2: the core zone
/// owns the rule (`CoreZone::clamp_descents`, the dwell rule): no piece of
/// the path with an XY diameter of at most the core diameter descends more
/// than the blade protrusion, and no segment is steeper than the
/// straight-line limit. A point only rises, so the path stays above the
/// draped path and its chords (no gouge). A centre-cutting tool keeps the
/// path as it is. The emitter and the planner's stamp call it through
/// [`emitted_cut_path`] and [`emitted_link_path`], so they cannot drift.
///
/// `anchor` is where the tool stands before the path: the emitter feeds
/// from there to `path[1]` (G-PHANTOMSTAMP), so the first descent is read
/// from it. A cut that follows a cut whose end the clamp raised starts
/// there. `None`: `path[0]`.
///
/// P36 B: the rule reads the fed chain (`lead`), not this path alone. The
/// chain goes on when `anchor` is where it ends, and starts again at
/// `anchor` when a move that is not in the chain came between
/// ([`FedLead::resume_at`]: an entry, a retract). After the clamp the path
/// joins the chain ([`CoreZone::follow`](crate::tool::body::CoreZone::follow)).
/// The wanaka front rough broke the rule by 0.06 mm over the joins of four
/// short cut pieces, each clamped alone. A centre-cutting tool reads and
/// writes no lead.
pub(super) fn clamp_descents_to_limit(
    mut path: Vec<P3>,
    anchor: Option<P3>,
    lead: &mut FedLead,
    cutter: &dyn crate::tool::MillingCutter,
) -> Vec<P3> {
    if let Some(core) = crate::tool::body::core_of(cutter) {
        lead.resume_at(anchor);
        core.clamp_descents(&mut path, lead);
        // With no chain the path starts it: `path[0]` is where the feed
        // starts.
        let fed_from = usize::from(lead.position().is_some());
        core.follow(lead, path.get(fed_from..).unwrap_or(&[]));
    }
    path
}

/// The link path the emitter ships and the planner stamps from `from` to
/// `target`: [`drape_path_to_leave`], then [`lift_chords_to_leave`]. ONE
/// function, as [`emitted_cut_path`].
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub(super) fn emitted_link_path(
    from: P3,
    target: P3,
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
    probe: Option<&dyn crate::tool::MillingCutter>,
    stock_to_leave: f64,
    tolerance: f64,
    lead: &mut FedLead,
) -> Vec<P3> {
    let draped = drape_path_to_leave(
        &[from, target],
        mesh,
        index,
        cutter,
        stock_to_leave,
        cutter.radius(),
    );
    let lifted = match probe {
        Some(probe) => lift_chords_to_leave(&draped, mesh, index, probe, stock_to_leave, tolerance),
        None => draped,
    };
    // The link feeds from `from`, where the tool stands (the drape can
    // raise `lifted[0]`, which no move goes to).
    clamp_descents_to_limit(lifted, Some(from), lead, cutter)
}

#[cfg(test)]
pub(super) fn segments_to_toolpath(
    segments: &[Adaptive3dSegment],
    params: &Adaptive3dParams,
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
) -> (Toolpath, Vec<Adaptive3dRuntimeAnnotation>) {
    let (tp, annotations, _refusal, _fallbacks) =
        segments_to_toolpath_checked(segments, params, mesh, index, cutter);
    (tp, annotations)
}

/// The entry style the emitter uses with `cutter`. G-CENTRECUT: a tool that
/// does not cut at its centre takes no peck plunge; its entries go through
/// the shared limited ramp at the tool's zigzag angle (G-SIMCORE,
/// `max_ramp_angle_deg`; `emit_ramp` clamps a ramp or a helix itself).
pub(super) fn effective_entry_style(
    style: EntryStyle3d,
    cutter: &dyn crate::tool::MillingCutter,
) -> EntryStyle3d {
    match (style, crate::tool::body::core_of(cutter)) {
        (EntryStyle3d::Plunge, Some(core)) => EntryStyle3d::Ramp {
            max_angle_deg: core.max_ramp_angle_deg(),
        },
        (style, _) => style,
    }
}

/// Feed the shipped polyline of a cut ([`emitted_cut_path`]) or of a link
/// ([`emitted_link_path`]) from where the tool stands to `points[1..]`. A cut
/// goes at the open cap or the op feed. A link goes at the op feed: the open
/// cap is the load of a cut.
///
/// G-DROPFEED: a move that `descents` marks goes down into wood. It gets at
/// most the feed that holds its Z rate at the plunge rate ([`descent_feed`]),
/// as its feed and as its `feed_cap`. The polyline stays whole: only the
/// annotations close the open cap and name `DescentRate3d` over each run of
/// moves that the rule slows.
///
/// Row 27: a move of a cut that asked for its load goes at most at the feed of
/// its load factor, with the source `StockRead3d`. The lowest of the open cap,
/// the load feed and the descent feed holds.
///
/// The planner stamp reads the same polyline, so the reads and the moves have
/// one count. If they do not, each descent holds the rate, and each move holds
/// the lowest load factor of the cut.
fn emit_fed_moves(
    tp: &mut Toolpath,
    annotations: &mut Vec<Adaptive3dRuntimeAnnotation>,
    points: &[P3],
    reads: &FedReads<'_>,
    intent: crate::toolpath::MoveIntent,
    open_cap: Option<(f64, super::FeedCapSource)>,
    params: &Adaptive3dParams,
) {
    use super::FeedCapSource::{DescentRate3d, StockRead3d};
    use Adaptive3dRuntimeEvent::{FeedCapEnd, FeedCapStart};
    let start = |(factor, source)| FeedCapStart { factor, source };
    let capped_feed = open_cap
        .filter(|_| intent == crate::toolpath::MoveIntent::ClearingCut)
        .map(|(factor, _)| params.feed_rate * factor);
    let feed = capped_feed.unwrap_or(params.feed_rate);
    let moves = points.len().saturating_sub(1);
    let read = reads.descents.len() == moves && reads.load.is_none_or(|l| l.factors.len() == moves);
    if !read {
        tracing::warn!(
            flags = reads.descents.len(),
            moves,
            "G-DROPFEED: the planner read a different path; each descent holds the plunge rate"
        );
    }
    let lowest = reads
        .load
        .map_or(1.0, |l| l.factors.iter().copied().fold(1.0, f64::min));
    // The open run of slowed moves with one source: the index in
    // `annotations` of its start.
    let mut run: Option<(usize, super::FeedCapSource)> = None;
    let mut from = tp
        .moves
        .last()
        .map(|m| m.target)
        .or(points.first().copied());
    for (k, pt) in points.iter().skip(1).enumerate() {
        let into_wood = !read || reads.descents.get(k) == Some(&true);
        let descent = from
            .filter(|_| into_wood)
            .and_then(|from| descent_feed(from, *pt, params.plunge_rate));
        let factor = reads
            .load
            .and_then(|l| l.factors.get(k).copied().filter(|_| read))
            .unwrap_or(lowest);
        let slowed = [
            (params.feed_rate * factor, StockRead3d),
            (descent.unwrap_or(f64::INFINITY), DescentRate3d),
        ]
        .into_iter()
        .filter(|(held, _)| *held < feed)
        .min_by(|a, b| a.0.total_cmp(&b.0));
        let move_index = tp.moves.len();
        let mut note = |event| {
            annotations.push(Adaptive3dRuntimeAnnotation { move_index, event });
            annotations.len() - 1
        };
        match (slowed, run) {
            // The item states the lowest factor of its run.
            (Some((held, source)), Some((at, open))) if source == open => {
                if let Some(FeedCapStart { factor, .. }) =
                    annotations.get_mut(at).map(|a| &mut a.event)
                {
                    *factor = factor.min(held / params.feed_rate);
                }
            }
            (Some((held, source)), _) => {
                if run.is_some() || open_cap.is_some() {
                    note(FeedCapEnd);
                }
                run = Some((note(start((held / params.feed_rate, source))), source));
            }
            (None, Some(_)) => {
                note(FeedCapEnd);
                if let Some(cap) = open_cap {
                    note(start(cap));
                }
                run = None;
            }
            (None, None) => {}
        }
        let slowed = slowed.map(|(held, _)| held);
        tp.feed_to_with_intent(*pt, slowed.unwrap_or(feed), intent);
        if let Some(m) = tp.moves.last_mut() {
            m.feed_cap = slowed.or(capped_feed);
        }
        from = Some(*pt);
    }
    if run.is_some() {
        let move_index = tp.moves.len();
        let mut note = |event| annotations.push(Adaptive3dRuntimeAnnotation { move_index, event });
        note(FeedCapEnd);
        if let Some(cap) = open_cap {
            note(start(cap));
        }
    }
}

/// [`segments_to_toolpath`], with the first G-CENTRECUT refusal of a shared
/// entry emitter (a non-centre-cutting tool that had to plunge straight
/// into stock deeper than its protrusion). The run puts it in
/// `Produced::non_centre_cutting_refusal`; the session refuses on it.
/// P22b: and each helix entry that fell back for want of room for the core
/// floor (`Produced::helix_core_fallbacks`).
pub(super) fn segments_to_toolpath_checked(
    segments: &[Adaptive3dSegment],
    params: &Adaptive3dParams,
    mesh: &crate::mesh::TriangleMesh,
    index: &crate::mesh::SpatialIndex,
    cutter: &dyn crate::tool::MillingCutter,
) -> (
    Toolpath,
    Vec<Adaptive3dRuntimeAnnotation>,
    Option<crate::compute::tool_config::NonCentreCuttingRefusal>,
    Vec<crate::compute::tool_config::HelixCoreFallback>,
) {
    // G-DRAPEGAP: the chord-lift probe, the one the planner's stamp reads.
    let probe = params.geometry.gouge_probe.as_deref();
    // G-CENTRECUT: the tool's limits and the entry style they allow.
    let core = crate::tool::body::core_of(cutter);
    let entry_style = effective_entry_style(params.entry_style, cutter);
    let mut refusal = None;
    let mut tp = Toolpath::new();
    // P36 B: the fed chain of the tool, for the core dwell rule. The
    // planner stamp keeps its own (`PlannerCursor::lead`) by the same calls.
    let mut lead = FedLead::default();
    let mut annotations = Vec::new();
    // D4 — running pass index for `PassEntry` annotations. Increments
    // once per `Adaptive3dSegment::Rapid` / `RapidWithFloor` (each is
    // an entry into a new pass). Used as the operator-facing pass
    // ordinal in narrate / semantic output and as the structural
    // Entry span's label.
    let mut pass_counter: usize = 0;

    // F-038b: resolve the stay-down distance knob. `None` ⇒ planner
    // default of 8 × tool diameter (Fusion HSM roughing default). The
    // operator can override with `Some(x)` (incl. `Some(0.0)` to disable).
    let stay_down_dist = resolved_stay_down_mm(params, cutter.radius());
    let stay_down_clearance = params.linking.stay_down_clearance_mm.max(0.0);

    // Lift the tool to safe_z above its current XY before any
    // traverse-then-plunge sequence. Without this, a Rapid segment
    // emitted immediately after a Cut (which leaves the tool at cut
    // depth) produces a single diagonal rapid from the cut-depth
    // position to (entry.xy, safe_z) — and that diagonal can cross
    // material the cutter would rather not run through at rapid
    // feed. Skip the lift if the tool is already at or above
    // safe_z. See planning/adaptive_remediation_phase2_probes_2026-04-12.md
    // for the empirical regression this fixes (F-5, F-6).
    let lift_to_safe_z = |tp: &mut Toolpath, safe_z: f64| {
        if let Some(last) = tp.moves.last()
            && last.target.z < safe_z
        {
            tp.rapid_to_with_intent(
                P3::new(last.target.x, last.target.y, safe_z),
                crate::toolpath::MoveIntent::Retract,
            );
        }
    };

    // D4 — operator-facing label of the configured entry style. Used
    // both as the `style_label` field on the emitted `PassEntry`
    // annotation and downstream in `compute::spans` / `compute::annotate`
    // to label the resulting `SpanKind::Entry` / semantic `Entry`.
    let entry_style_label = |style: EntryStyle3d| -> &'static str {
        match style {
            EntryStyle3d::Plunge => "plunge entry",
            EntryStyle3d::Helix { .. } => "helix entry",
            EntryStyle3d::Ramp { .. } => "ramp entry",
        }
    };

    // G-RAMPTERRAIN: hand the entry emitters the drop-cutter surface so
    // ramp legs and helix turns clip to `surface + stock_to_leave` —
    // the same floor `drape_point` holds for the entry destination.
    let frame = EntryFrame {
        mesh,
        index,
        cutter,
        stock_to_leave: params.depth.stock_to_leave,
        entry_clearance_mm: params.entry_clearance_mm,
        ramp_feed: params.ramp_feed_rate,
        core,
        chord_lift: EntryFrame::chord_lift(probe, params.emission_chord_tolerance()),
    };
    // Byte parity: the op-style adaptive3d helix keeps its historical end
    // (no floor lap); a P22b bore ends with the lap.
    let entry_safety = |stock_top: f64,
                        stock_top_measured: bool,
                        contact_top: Option<f64>,
                        core_top: Option<f64>| {
        frame.safety(stock_top, stock_top_measured, contact_top, core_top, false)
    };
    // P22b: each helix entry that fell back for want of room for the core
    // floor (`EntryBore::Fallback` on a non-centre-cutting tool).
    let mut helix_core_fallbacks = Vec::new();

    // Geodesic Adaptive (design part F): the feed of the cut moves between a
    // `FeedCapStart` and a `FeedCapEnd` marker, written as the move's feed
    // and its `Move::feed_cap`. `None` for every other cut. A descent into
    // wood gets a lower feed (`emit_fed_moves`, G-DROPFEED). P22a-2: the
    // pair also stays as annotations (the next arm), so the semantic trace
    // names the rule of each capped run; no move changes.
    let mut open_cap: Option<(f64, super::FeedCapSource)> = None;
    for segment in segments {
        match segment {
            Adaptive3dSegment::Marker(event) => {
                match event {
                    Adaptive3dRuntimeEvent::FeedCapStart { factor, source } => {
                        open_cap = Some((*factor, *source));
                    }
                    Adaptive3dRuntimeEvent::FeedCapEnd => open_cap = None,
                    Adaptive3dRuntimeEvent::RegionStart { .. }
                    | Adaptive3dRuntimeEvent::RegionZLevel { .. }
                    | Adaptive3dRuntimeEvent::GlobalZLevel { .. }
                    | Adaptive3dRuntimeEvent::WaterlineCleanup
                    | Adaptive3dRuntimeEvent::PassEntry { .. }
                    | Adaptive3dRuntimeEvent::PassPreflightSkip { .. }
                    | Adaptive3dRuntimeEvent::PassSummary { .. } => {}
                }
                annotations.push(Adaptive3dRuntimeAnnotation {
                    move_index: tp.moves.len(),
                    event: event.clone(),
                });
            }
            Adaptive3dSegment::Rapid(_) | Adaptive3dSegment::RapidWithFloor { .. } => {
                let (raw_entry, rapid_floor, contact_z, core_top_z, stay_down, bore, ramp) =
                    match segment {
                        Adaptive3dSegment::RapidWithFloor {
                            entry,
                            rapid_floor,
                            contact_z,
                            core_top_z,
                            stay_down,
                            bore,
                            ramp,
                        } => (
                            entry,
                            Some(*rapid_floor),
                            Some(*contact_z),
                            *core_top_z,
                            stay_down.as_ref(),
                            *bore,
                            *ramp,
                        ),
                        Adaptive3dSegment::Rapid(entry) => (
                            entry,
                            None,
                            None,
                            None,
                            None,
                            EntryBore::OpStyle,
                            EntryRamp::OpStyle,
                        ),
                        Adaptive3dSegment::Cut { .. }
                        | Adaptive3dSegment::Link { .. }
                        | Adaptive3dSegment::Marker(_) => continue,
                    };
                // Gouge guard: lift the entry destination to hold the leave, so
                // a peck-plunge / helix / ramp whose footprint laps higher
                // neighbouring material can't descend below `surface + leave`.
                // Both arms apply it; the planner mirror in
                // `clearing.rs::stamp_emitted_segment` does the same.
                let entry =
                    drape_point(raw_entry, mesh, index, cutter, params.depth.stock_to_leave);
                let entry = &entry;
                let entry_start = tp.moves.len();
                // The rapid floor: the planner's conservative stock top over
                // the entry footprint, plus a buffer. Above it is air the op
                // has already cleared (or never had). See `descent_start_z`.
                let rapid_end = descent_start_z(rapid_floor, params.safe_z, entry.z);
                let link_end = link_end_z(rapid_floor, params.safe_z, entry.z);
                // F-038b: try a keep-tool-down feed link from the previous
                // tool position before falling back to retract. Every entry
                // style is a candidate, but only with the planner's stock
                // proof for this corridor. The link ends at the rapid floor;
                // the style emitter below takes the material, as it does after
                // a retract. A link never feeds straight down into stock.
                let prev_pos = tp.moves.last().map(|m| m.target);
                let stay_down_used = match (prev_pos, stay_down) {
                    (Some(from), Some(proof))
                        if (from.x - proof.from.x).abs() < STAY_DOWN_FROM_XY_EPS_MM
                            && (from.y - proof.from.y).abs() < STAY_DOWN_FROM_XY_EPS_MM =>
                    {
                        try_emit_stay_down_link(
                            &mut tp,
                            from,
                            *entry,
                            link_end,
                            proof.ceiling_z,
                            mesh,
                            index,
                            cutter,
                            stay_down_dist,
                            stay_down_clearance,
                            params.depth.stock_to_leave,
                            params.safe_z,
                            params.feed_rate,
                        )
                    }
                    _ => false,
                };
                if !stay_down_used {
                    lift_to_safe_z(&mut tp, params.safe_z);
                    tp.rapid_to_with_intent(
                        P3::new(entry.x, entry.y, params.safe_z),
                        crate::toolpath::MoveIntent::Linking,
                    );
                    if rapid_end < params.safe_z - 1e-6 {
                        tp.rapid_to_with_intent(
                            P3::new(entry.x, entry.y, rapid_end),
                            crate::toolpath::MoveIntent::Linking,
                        );
                    }
                }
                let descent_floor = if stay_down_used { link_end } else { rapid_end };
                // The tool now stands at (entry.xy, descent_floor). The style
                // emitter takes the material below. Its material top is the
                // planner floor, or the op's stock top for an entry off the
                // planner grid (operator ruling 2026-09-24: the helix and the
                // ramp take the full material depth from there). When the
                // floor is at the entry, the column is open: no entry.
                let material_top = rapid_floor.map_or(params.depth.stock_top_z, |f| f.z);
                let measured = rapid_floor.is_some_and(|f| f.measured);
                // P22b: a helix entry with a bore rule cuts the bore the
                // planner stamped, or its ramp fallback (ruling Q1).
                // The fallback of a non-centre-cutting tool is a finding
                // (`HelixCoreFallback`), written once the ramp is cut: a ramp
                // that had to plunge records `Plunge`.
                let mut fallback = None;
                let entry_style = match bore {
                    EntryBore::OpStyle | EntryBore::Helix { .. } => entry_style,
                    EntryBore::Fallback {
                        fit_mm,
                        core_floor_mm,
                        ramp_angle_deg,
                    } => {
                        if core.is_some() {
                            fallback = Some((fit_mm, core_floor_mm));
                        }
                        EntryStyle3d::Ramp {
                            max_angle_deg: ramp_angle_deg,
                        }
                    }
                };
                if descent_floor > entry.z + 1e-6
                    && let EntryBore::Helix {
                        radius,
                        pitch,
                        floor_lap,
                    } = bore
                {
                    let refused = emit_bore_helix(
                        &mut tp,
                        &frame,
                        entry,
                        descent_floor,
                        (material_top, measured, contact_z, core_top_z),
                        radius,
                        pitch,
                        floor_lap,
                        params.plunge_rate,
                    );
                    refusal = refusal.or(refused);
                } else if descent_floor > entry.z + 1e-6 {
                    let start = P3::new(entry.x, entry.y, descent_floor);
                    let refused = match entry_style {
                        EntryStyle3d::Plunge => {
                            emit_peck_plunge(
                                &mut tp,
                                entry,
                                descent_floor,
                                contact_z,
                                rapid_floor,
                                params,
                            );
                            None
                        }
                        EntryStyle3d::Helix { radius, pitch, .. } => crate::dressup::emit_helix(
                            &mut tp,
                            &start,
                            entry,
                            radius,
                            pitch,
                            params.plunge_rate,
                            &entry_safety(material_top, measured, contact_z, core_top_z),
                        ),
                        EntryStyle3d::Ramp { max_angle_deg } => {
                            // P39: the legs are the planner's
                            // (`entry_ramp::plan`); it read the stock under
                            // them and stamped the moves that this call
                            // writes. With no free run the entry is the peck
                            // ladder. `OpStyle` (no stock read, or a tool
                            // that cannot plunge): along +X, as before P39.
                            let (legs, angle_deg) = match ramp {
                                EntryRamp::Legs { legs, rule } => (Some(legs), rule.angle_deg),
                                EntryRamp::OpStyle => (
                                    Some(crate::dressup::RampLegs::along((1.0, 0.0))),
                                    max_angle_deg,
                                ),
                                EntryRamp::Peck => (None, max_angle_deg),
                            };
                            match legs {
                                Some(legs) => super::entry_ramp::emit(
                                    &mut tp,
                                    &frame,
                                    entry,
                                    descent_floor,
                                    (material_top, measured, contact_z, core_top_z),
                                    legs,
                                    angle_deg,
                                    params.plunge_rate,
                                ),
                                None => {
                                    emit_peck_plunge(
                                        &mut tp,
                                        entry,
                                        descent_floor,
                                        contact_z,
                                        rapid_floor,
                                        params,
                                    );
                                    None
                                }
                            }
                        }
                    };
                    refusal = refusal.or(refused);
                    if let Some((fit_mm, core_floor_mm)) = fallback {
                        helix_core_fallbacks.push(crate::compute::tool_config::HelixCoreFallback {
                            at: *entry,
                            fit_mm,
                            core_floor_mm,
                            fallback: if refused.is_some() {
                                crate::compute::tool_config::EntryFallback::Plunge
                            } else {
                                crate::compute::tool_config::EntryFallback::Ramp
                            },
                        });
                    }
                }
                let entry_end = tp.moves.len();
                if entry_end > entry_start {
                    annotations.push(Adaptive3dRuntimeAnnotation {
                        move_index: entry_start,
                        event: Adaptive3dRuntimeEvent::PassEntry {
                            pass_index: pass_counter,
                            entry_x: entry.x,
                            entry_y: entry.y,
                            entry_z: entry.z,
                            entry_end_move_idx: entry_end,
                            style_label: if stay_down_used {
                                "keep-down link"
                            } else if ramp == EntryRamp::Peck {
                                // P39: the entry that shipped is the ladder.
                                entry_style_label(EntryStyle3d::Plunge)
                            } else {
                                entry_style_label(entry_style)
                            },
                        },
                    });
                    pass_counter += 1;
                }
            }
            Adaptive3dSegment::Link { target, descents } => {
                // Gouge guard: a link is a feed at depth, so it holds the leave
                // as a cut does (`drape_path_to_leave`). The planner mirror in
                // `clearing.rs::stamp_emitted_segment` drapes it the same way,
                // from the same tool position (G-PHANTOMSTAMP).
                let from = tp.moves.last().map_or(*target, |m| m.target);
                let draped = emitted_link_path(
                    from,
                    *target,
                    mesh,
                    index,
                    cutter,
                    probe,
                    params.depth.stock_to_leave,
                    params.emission_chord_tolerance(),
                    &mut lead,
                );
                emit_fed_moves(
                    &mut tp,
                    &mut annotations,
                    &draped,
                    &FedReads {
                        descents,
                        load: None,
                    },
                    crate::toolpath::MoveIntent::Linking,
                    open_cap,
                    params,
                );
            }
            Adaptive3dSegment::Cut {
                path,
                descents,
                load,
            } => {
                // G-PHANTOMSTAMP: no move for a cut of fewer than two points;
                // the planner mirror (`clearing.rs::stamp_emitted_segment`)
                // stamps nothing for it and does not move its cursor.
                if path.len() < 2 {
                    continue;
                }
                // Gouge guard: drape the cut to hold `stock_to_leave` against
                // the radius-aware surface BEFORE simplification, so neither a
                // grid-rounded point nor a straight segment interior can cut
                // below the leave on textured / high-frequency meshes. Sample
                // at <= tool radius so no peak hides between points. Drape
                // first (densify + lift), then RDP-simplify away the points the
                // drape didn't need to move.
                // G-PLANSIMGAP: the same tolerance the planner stamp reads
                // (`emission_chord_tolerance`), so the segment merge happens
                // here, before the stamp, and not after it. G-DRAPEGAP: the
                // ONE pipeline (`emitted_cut_path`) ends with the chord lift.
                let blended = emitted_cut_path(
                    path,
                    mesh,
                    index,
                    cutter,
                    probe,
                    params.depth.stock_to_leave,
                    params.emission_chord_tolerance(),
                    params.geometry.min_cutting_radius,
                    tp.moves.last().map(|m| m.target),
                    &mut lead,
                );
                // G-PHANTOMSTAMP: the first feed runs from where the tool
                // stands to `blended[1]`; the planner mirror stamps the same
                // polyline from its `PlannerCursor::tool_pos`.
                emit_fed_moves(
                    &mut tp,
                    &mut annotations,
                    &blended,
                    &FedReads {
                        descents,
                        load: load.as_ref(),
                    },
                    crate::toolpath::MoveIntent::ClearingCut,
                    open_cap,
                    params,
                );
            }
        }
    }

    if let Some(last) = tp.moves.last() {
        tp.rapid_to_with_intent(
            P3::new(last.target.x, last.target.y, params.safe_z),
            crate::toolpath::MoveIntent::Retract,
        );
    }

    (tp, annotations, refusal, helix_core_fallbacks)
}

impl crate::compute::spans::RuntimeLabel for Adaptive3dRuntimeAnnotation {
    fn move_index(&self) -> usize {
        self.move_index
    }

    fn label(&self) -> String {
        self.event.label()
    }
}

#[cfg(test)]
#[expect(
    clippy::panic,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
pub(super) mod tests {
    use super::*;
    use crate::toolpath::{Move, MoveIntent, MoveType};

    // F-038b: legacy `segments_to_toolpath` tests need a mesh + index +
    // cutter trio to call the new signature.
    //
    // 2026-08-04: this helper's doc comment used to claim "the
    // heightfield never gets queried" because `minimal_params` disables
    // keep-tool-down (`max_stay_down_distance_mm: Some(0.0)`). That
    // stopped being true at `fad3a56`, which made `segments_to_toolpath`
    // drape every Cut point (`drape_path_to_leave`) and every plain-Rapid
    // entry (`drape_point`) up to `drop_cutter(x, y) + stock_to_leave`
    // unconditionally. On a flat mesh at z = 0 with `stock_to_leave` 0.5
    // that lifts EVERY fixture point below +0.5 up to +0.5 — which is
    // exactly how two of the tests below went red and vacuous. Use
    // `flat_mesh_at` to place the surface out of the way when a fixture
    // wants the drape inert.
    fn legacy_test_mesh() -> (crate::mesh::TriangleMesh, crate::mesh::SpatialIndex) {
        flat_mesh_at(100.0, 0.0)
    }

    /// A `size`×`size` flat quad at height `z`. Fixtures that want the
    /// `fad3a56` drape to be provably inert put the surface far BELOW
    /// every commanded Z; fixtures that want it active put it above.
    /// The drape is never disabled — it is a production gouge guard.
    fn flat_mesh_at(size: f64, z: f64) -> (crate::mesh::TriangleMesh, crate::mesh::SpatialIndex) {
        let h = size / 2.0;
        let m = crate::mesh::TriangleMesh::from_raw(
            vec![
                P3::new(-h, -h, z),
                P3::new(h, -h, z),
                P3::new(h, h, z),
                P3::new(-h, h, z),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
        );
        let si = crate::mesh::SpatialIndex::build(&m, 10.0);
        (m, si)
    }

    fn legacy_test_cutter() -> crate::tool::FlatEndmill {
        crate::tool::FlatEndmill::new(6.35, 25.0)
    }

    /// Mirrors the private constant in [`emit_peck_plunge`]. Kept as a
    /// separate literal on purpose: if the production clearance moves,
    /// the peck sentries below must be re-pinned deliberately, not
    /// silently retuned.
    const PECK_CLEARANCE_MM: f64 = 0.5;

    /// Does `m` end at `p` (all three axes, exact-ish)?
    fn at_point(m: &Move, p: P3) -> bool {
        (m.target.x - p.x).abs() < 1e-9
            && (m.target.y - p.y).abs() < 1e-9
            && (m.target.z - p.z).abs() < 1e-9
    }

    /// Z of every `EntryPlunge` feed in `tp`, in emission order.
    fn entry_plunge_zs(tp: &Toolpath) -> Vec<f64> {
        tp.moves
            .iter()
            .filter(|m| m.intent == MoveIntent::EntryPlunge)
            .map(|m| m.target.z)
            .collect()
    }

    pub(in crate::adaptive3d) fn minimal_params() -> Adaptive3dParams {
        Adaptive3dParams {
            entry_clearance_mm: 0.5,
            ramp_feed_rate: None,
            geometry: crate::adaptive3d::Adaptive3dGeometry {
                tool_radius: 3.175,
                envelope_radius: 3.175,
                stepover: 2.0,
                tolerance: 0.1,
                segment_merge_tolerance: None,
                min_cutting_radius: 0.0,
                boundary: None,
                world_stock_xy_bbox: None,
                centre_boundary: Vec::new(),
                gouge_probe: None,
            },
            depth: crate::adaptive3d::Adaptive3dDepth {
                depth_per_pass: 3.0,
                stock_to_leave: 0.5,
                stock_top_z: 5.0,
                stock_bottom_z: None,
                z_floor: None,
                detect_flat_areas: false,
                rest_top_z: None,
            },
            linking: crate::adaptive3d::Adaptive3dLinking {
                region_ordering: RegionOrdering::Global,
                min_region_cut_length_mm: 0.0, // F-038b: legacy `segments_to_toolpath` unit tests expect the
                // pre-F-038b retract-rapid-plunge sequence between Rapid
                // segments. Disable stay-down explicitly (Some(0.0)) so those
                // tests keep their existing structural assertions.
                max_stay_down_distance_mm: Some(0.0),
                stay_down_clearance_mm: 0.5,
                step_split: None,
                keep_down_route: None,
                level_contour: None,
                rest_region_filter: None,
                one_pass_hold: crate::adaptive3d::OnePassHold::Off,
            },
            trochoid_cap_mult: 1.6,
            feed_rate: 1500.0,
            plunge_rate: 500.0,
            safe_z: 10.0,
            entry_style: EntryStyle3d::Plunge,
            initial_stock: None,
            clearing_strategy: ClearingStrategy3d::ContourParallel,
            engagement_measure: crate::adaptive::EngagementMeasure::DiskArea,
        }
    }

    /// G-AIRPECK (D55): the fed descent strokes of the first entry in
    /// `tp`. A stroke is a run of `EntryPlunge` feeds with no move between
    /// them; a retract ends it. Each stroke is `(top Z, bottom Z)`.
    fn plunge_strokes(tp: &Toolpath) -> Vec<(f64, f64)> {
        let mut strokes: Vec<(f64, f64)> = Vec::new();
        let mut open = false;
        let mut prev_z = f64::NAN;
        for m in &tp.moves {
            if m.intent == MoveIntent::EntryPlunge {
                if open {
                    if let Some(last) = strokes.last_mut() {
                        last.1 = m.target.z;
                    }
                } else {
                    strokes.push((prev_z, m.target.z));
                    open = true;
                }
            } else {
                open = false;
            }
            prev_z = m.target.z;
        }
        strokes
    }

    /// The emitted entry for one `RapidWithFloor` segment at the origin.
    fn floor_entry(floor_z: f64, contact_z: f64, params: &Adaptive3dParams) -> Toolpath {
        let measured = RapidFloor {
            z: floor_z,
            measured: true,
        };
        entry_from(measured, contact_z, params)
    }

    fn entry_from(rapid_floor: RapidFloor, contact_z: f64, params: &Adaptive3dParams) -> Toolpath {
        let (mesh, si) = flat_mesh_at(100.0, -50.0);
        let cutter = legacy_test_cutter();
        segments_to_toolpath(
            &[Adaptive3dSegment::RapidWithFloor {
                entry: P3::new(0.0, 0.0, 0.0),
                rapid_floor,
                contact_z,
                core_top_z: None,
                stay_down: None,
                bore: EntryBore::OpStyle,
                ramp: EntryRamp::OpStyle,
            }],
            params,
            &mesh,
            &si,
            &cutter,
        )
        .0
    }

    /// G-AIRPECK (D55): a plunge beside a high wall. The sliver-safe rapid
    /// floor reads the wall top (a cell beside the disc); the contact read
    /// says the column the tool cuts is cleared down to just above the
    /// entry. The entry is ONE fed stroke from the rapid floor, not a peck
    /// ladder through the air.
    #[test]
    fn a_plunge_through_cleared_air_is_one_stroke_d55() {
        let mut params = minimal_params();
        params.safe_z = 20.0;
        params.depth.depth_per_pass = 3.0;
        let wall_top = 10.0;
        params.depth.stock_top_z = wall_top;
        let skin = 0.2;
        let tp = floor_entry(wall_top, skin, &params);
        let strokes = plunge_strokes(&tp);
        assert_eq!(strokes.len(), 1, "the air column pecked: {strokes:?}");
        // No peck retract between the first and the last feed (the lifts
        // to safe Z before and after the entry are retracts too).
        let feeds: Vec<usize> = (0..tp.moves.len())
            .filter(|&i| tp.moves[i].intent == MoveIntent::EntryPlunge)
            .collect();
        let (first, last) = (feeds[0], feeds[feeds.len() - 1]);
        assert!(
            tp.moves[first..=last]
                .iter()
                .all(|m| m.intent != MoveIntent::Retract),
            "a peck retract in a one-stroke entry"
        );
        // The rapid still stops at the sliver-safe floor.
        let (top, bottom) = strokes[0];
        assert!(
            (top - (wall_top + RAPID_DESCENT_BUFFER_MM)).abs() < 1e-9,
            "the stroke starts at {top}, not at the rapid floor"
        );
        assert!(bottom.abs() < 1e-9, "the stroke ends at {bottom}");
    }

    /// G-AIRPECK (D55): real stock above the entry still pecks. With the
    /// stock at the rapid floor (contact = floor) every stroke cuts at most
    /// one Depth/Pass below the floor it left, plus the re-entry from the
    /// retract.
    #[test]
    fn a_plunge_into_real_stock_still_pecks_d55() {
        let mut params = minimal_params();
        params.safe_z = 20.0;
        params.depth.depth_per_pass = 3.0;
        let stock_top = 10.0;
        params.depth.stock_top_z = stock_top;
        let tp = floor_entry(stock_top, stock_top, &params);
        let strokes = plunge_strokes(&tp);
        assert!(strokes.len() > 1, "real stock did not peck: {strokes:?}");
        for (top, bottom) in &strokes {
            assert!(
                top - bottom <= params.depth.depth_per_pass + PECK_CLEARANCE_MM + 1e-9,
                "a stroke {top} -> {bottom} is deeper than one Depth/Pass: {strokes:?}"
            );
        }
    }

    /// Row 22: over a nominal top only the rapid stops higher. A feed goes
    /// down to the ladder start of a measured top, and each later move stays,
    /// also with an entry clearance above the rapid buffer.
    #[test]
    fn a_nominal_top_moves_only_the_rapid_of_a_peck_g_nominaltop() {
        let mut params = minimal_params();
        params.safe_z = 20.0;
        params.depth.depth_per_pass = 3.0;
        let z = 10.0;
        params.depth.stock_top_z = z;
        for clearance in [RAPID_DESCENT_BUFFER_MM, 1.5] {
            params.entry_clearance_mm = clearance;
            let [measured, nominal] = [true, false]
                .map(|measured| entry_from(RapidFloor { z, measured }, z, &params).moves);
            let at = |z: f64| move |m: &crate::toolpath::Move| (m.target.z - z).abs() < 1e-9;
            let low = measured.iter().position(at(z + RAPID_DESCENT_BUFFER_MM));
            let high = nominal
                .iter()
                .position(at(z + crate::dressup::ENTRY_CLEARANCE));
            let (low, high) = (low.expect("a rapid end"), high.expect("a rapid end"));
            assert_eq!(low, high);
            assert!(nominal[high].move_type == MoveType::Rapid);
            assert!(nominal[high + 1].move_type != MoveType::Rapid);
            assert_eq!(nominal[high + 1].target, measured[low].target);
            let ends = |moves: &[crate::toolpath::Move]| {
                moves
                    .iter()
                    .map(|m| (m.target, m.move_type))
                    .collect::<Vec<_>>()
            };
            assert_eq!(ends(&nominal[high + 2..]), ends(&measured[low + 1..]));
        }
    }

    /// G-AIRPECK (D55): air above real stock. One straight stroke goes down
    /// through the air to the contact start (`contact_z +
    /// entry_clearance_mm`); below it the ladder pecks, each stroke at most
    /// one Depth/Pass deep.
    #[test]
    fn air_above_real_stock_feeds_then_pecks_d55() {
        let mut params = minimal_params();
        params.safe_z = 20.0;
        params.depth.depth_per_pass = 3.0;
        let (wall_top, contact) = (10.0, 6.0);
        params.depth.stock_top_z = wall_top;
        let tp = floor_entry(wall_top, contact, &params);
        let strokes = plunge_strokes(&tp);
        let contact_start = contact + params.entry_clearance_mm;
        let feeds = entry_plunge_zs(&tp);
        assert!(
            (feeds[0] - contact_start).abs() < 1e-9,
            "the first feed ends at {}, not at the contact start {contact_start}",
            feeds[0]
        );
        assert!(
            strokes.len() > 1,
            "the stock below the air did not peck: {strokes:?}"
        );
        // Below the contact start every stroke is one Depth/Pass or less.
        let mut floor = contact_start;
        for z in feeds.iter().skip(1) {
            assert!(
                floor - z <= params.depth.depth_per_pass + 1e-9,
                "a peck from {floor} to {z} is deeper than one Depth/Pass: {feeds:?}"
            );
            floor = *z;
        }
    }

    /// Livelock guard, introduced with the F-001/F-002/F-003 batch
    /// (`c1121c6`): when the operator sets the peck depth equal to the
    /// peck retract clearance, the entry plunge must still walk the hole
    /// down. `emit_peck_plunge` advances `current_z` to the **committed
    /// cut floor** (`next_z`); advancing it to the retract height instead
    /// makes the loop non-progressing and the emitter never returns.
    ///
    /// Fixture history (2026-08-04): this test used to enter at z = 0 on
    /// the flat mesh at z = 0 with `stock_to_leave = 0.5` and
    /// `safe_z = 1.0`. From `fad3a56` the drape lifted that entry to
    /// z = +0.5, so `safe_z - entry.z` collapsed to exactly
    /// `depth_per_pass` and the peck loop stopped iterating at all. The
    /// test failed `left: 1, right: 2` — and was simultaneously VACUOUS:
    /// with zero iterations, reverting the progression fix could not
    /// change its output. The surface now sits 50 mm below the entry so
    /// the drape is provably inert (asserted) and the ladder runs.
    ///
    /// Note that under a reverted `current_z = retract_z` this fixture
    /// livelocks rather than failing an assertion — that IS the defect it
    /// guards. The bounded detector for the same production line is
    /// `peck_plunge_commits_the_cut_floor_not_the_retract_height` below.
    #[test]
    fn peck_plunge_progresses_when_depth_per_pass_equals_retract_clearance() {
        let mut params = minimal_params();
        params.safe_z = 5.0;
        params.depth.depth_per_pass = PECK_CLEARANCE_MM;

        // Surface 50 mm below the entry: the drape target is
        // -50 + 0.5 leave, far under z = 0, so `drape_point` cannot lift
        // the entry and the peck ladder is the only thing under test.
        let (mesh, si) = flat_mesh_at(100.0, -50.0);
        let cutter = legacy_test_cutter();
        let entry = P3::new(0.0, 0.0, 0.0);

        // Non-vacuity precondition: prove the drape is inert HERE rather
        // than assuming it. This is the assertion whose absence let the
        // old fixture rot silently for seven weeks.
        let draped = drape_point(&entry, &mesh, &si, &cutter, params.depth.stock_to_leave);
        assert!(
            (draped.z - entry.z).abs() < 1e-12,
            "fixture broken: drape moved the entry from {} to {} — the peck loop \
             below is no longer the thing under test",
            entry.z,
            draped.z
        );

        let (tp, _) = segments_to_toolpath(
            &[Adaptive3dSegment::Rapid(entry)],
            &params,
            &mesh,
            &si,
            &cutter,
        );

        // Pre-registered ladder: the loop starts at safe_z = 5.0 and
        // commits floors 4.5, 4.0, … 0.5 (9 iterations, since the guard
        // is `current_z - entry.z > dpp`), then the terminal feed lands
        // on entry.z = 0.0. Ten EntryPlunge feeds, each 0.5 mm deeper
        // than the last.
        const EXPECTED_PLUNGES: usize = 10;
        let plunges = entry_plunge_zs(&tp);

        // Runaway cap sized from the pre-registered count: a
        // non-progressing loop that somehow terminates trips a bound
        // instead of quietly emitting a long ladder.
        assert!(
            tp.moves.len() <= 4 * EXPECTED_PLUNGES,
            "DPP equal to peck clearance should not create a runaway plunge loop; got {} moves",
            tp.moves.len()
        );
        assert_eq!(
            plunges.len(),
            EXPECTED_PLUNGES,
            "peck ladder from safe_z {} to entry {} at {} mm/peck should emit {} \
             EntryPlunge feeds; got {:?}",
            params.safe_z,
            entry.z,
            params.depth.depth_per_pass,
            EXPECTED_PLUNGES,
            plunges
        );
        // Every peck must commit a strictly deeper floor. This is the
        // property `current_z = next_z` exists to hold: the retract
        // between pecks must not become the next peck's starting height.
        for w in plunges.windows(2) {
            assert!(
                w[1] < w[0] - 1e-9,
                "peck ladder failed to progress: {:?}",
                plunges
            );
        }
        assert!(
            (plunges[EXPECTED_PLUNGES - 1] - entry.z).abs() < 1e-9,
            "final plunge must land exactly on the entry Z; got {:?}",
            plunges
        );
    }

    /// Bounded sibling of the livelock guard above, and the red-first
    /// detector for the same production line (`current_z = next_z` in
    /// `emit_peck_plunge`).
    ///
    /// With `depth_per_pass` at twice the peck clearance the reverted
    /// code still terminates — it just descends by
    /// `dpp - PECK_CLEARANCE_MM` per iteration instead of `dpp` — so the
    /// defect shows up as a countable ladder instead of a hang: 9 plunges
    /// (0.5 mm steps) under `current_z = retract_z` against 5 (1.0 mm
    /// steps) under the shipped code.
    #[test]
    fn peck_plunge_commits_the_cut_floor_not_the_retract_height() {
        let mut params = minimal_params();
        params.safe_z = 5.0;
        params.depth.depth_per_pass = 2.0 * PECK_CLEARANCE_MM;

        let (mesh, si) = flat_mesh_at(100.0, -50.0);
        let cutter = legacy_test_cutter();
        let entry = P3::new(0.0, 0.0, 0.0);
        let draped = drape_point(&entry, &mesh, &si, &cutter, params.depth.stock_to_leave);
        assert!(
            (draped.z - entry.z).abs() < 1e-12,
            "fixture broken: drape moved the entry from {} to {}",
            entry.z,
            draped.z
        );

        let (tp, _) = segments_to_toolpath(
            &[Adaptive3dSegment::Rapid(entry)],
            &params,
            &mesh,
            &si,
            &cutter,
        );

        // Pre-registered: floors 4.0, 3.0, 2.0, 1.0 then the terminal
        // feed to 0.0 — 5 plunges, each a full `depth_per_pass` apart.
        let plunges = entry_plunge_zs(&tp);
        assert_eq!(
            plunges.len(),
            5,
            "each peck must step down by the full depth_per_pass; got {:?}",
            plunges
        );
        for w in plunges.windows(2) {
            assert!(
                (w[0] - w[1] - params.depth.depth_per_pass).abs() < 1e-9,
                "peck step should equal depth_per_pass {}, got ladder {:?}",
                params.depth.depth_per_pass,
                plunges
            );
        }
    }

    /// Body of the F-5/F-6 crash-class guard, run against a flat surface
    /// at `surface_z`.
    ///
    /// Contract, in operator language: when the toolpath finishes a cut
    /// deep in material and the next thing it does is a rapid to a new
    /// entry point, the tool must come STRAIGHT UP to safe height first,
    /// then traverse across at safe height, then descend. A single
    /// diagonal rapid from the bottom of the cut to the next entry
    /// ploughs through material at rapid feed.
    ///
    /// Assertions cover geometry AND intent. Every intent asserted here
    /// is the one `segments_to_toolpath` sets at the emitter — this runs
    /// on the pre-dressup emission, so no downstream rewriter (arcfit's
    /// intent inheritance, R7-H2/W2) can be what makes it pass or fail.
    /// Never re-key these assertions off post-dressup labels.
    ///
    /// See planning/adaptive_remediation_phase2_probes_2026-04-12.md.
    fn check_rapid_lifts_to_safe_z_before_traverse(surface_z: f64, expect_drape_lift: bool) {
        let params = minimal_params();
        // Cut path: end at (5, 5, -3) — tool is deep in material.
        let cut1_end_raw = P3::new(5.0, 5.0, -3.0);
        // Rapid to a new entry point at (20, 20, -2). This is what
        // Package F emits when is_clear_path_3d rejects a would-be Link.
        let entry_raw = P3::new(20.0, 20.0, -2.0);
        let cut1 = Adaptive3dSegment::cut(vec![P3::new(0.0, 0.0, -3.0), cut1_end_raw]);
        let rapid = Adaptive3dSegment::Rapid(entry_raw);
        let cut2 = Adaptive3dSegment::cut(vec![entry_raw, P3::new(25.0, 25.0, -2.0)]);

        let (mesh, si) = flat_mesh_at(100.0, surface_z);
        let cutter = legacy_test_cutter();
        let (tp, _) = segments_to_toolpath(&[cut1, rapid, cut2], &params, &mesh, &si, &cutter);

        // Where fad3a56's drape puts the two landmarks on THIS surface.
        // Derived from the production helper rather than hard-coded, so a
        // drape-semantics change relocates the landmarks instead of
        // silently deleting them (which is how this test went red).
        let cut1_end = drape_point(
            &cut1_end_raw,
            &mesh,
            &si,
            &cutter,
            params.depth.stock_to_leave,
        );
        let entry = drape_point(&entry_raw, &mesh, &si, &cutter, params.depth.stock_to_leave);

        // Non-vacuity: each caller declares whether its surface is meant
        // to engage the drape, and we prove it did (or did not).
        if expect_drape_lift {
            assert!(
                entry.z > entry_raw.z + 1e-9 && cut1_end.z > cut1_end_raw.z + 1e-9,
                "fixture broken: the drape-ACTIVE case did not lift anything \
                 (entry {} -> {}, cut1 end {} -> {})",
                entry_raw.z,
                entry.z,
                cut1_end_raw.z,
                cut1_end.z
            );
            assert!(
                !tp.moves.iter().any(|m| at_point(m, cut1_end_raw)),
                "fixture broken: the raw un-draped cut endpoint {:?} still appears \
                 in the emitted path, so the drape never touched the emission",
                cut1_end_raw
            );
        } else {
            assert!(
                (entry.z - entry_raw.z).abs() < 1e-12
                    && (cut1_end.z - cut1_end_raw.z).abs() < 1e-12,
                "fixture broken: the drape-INERT case moved a landmark \
                 (entry {} -> {}, cut1 end {} -> {})",
                entry_raw.z,
                entry.z,
                cut1_end_raw.z,
                cut1_end.z
            );
        }

        assert!(!tp.moves.is_empty());

        // After cut1 ends at its draped endpoint, expect:
        //   - Rapid to (cut1_end.xy, safe_z)  — lift IN PLACE, Retract
        //   - Rapid to (entry.xy, safe_z)     — traverse at safe_z, Linking
        //   - One or more peck feeds at entry.xy descending toward entry.z
        //     (peck behaviour added 2026-05-02 to avoid punched-hole
        //     plunges; see segments_to_toolpath).
        //   - Feed to entry                    — final plunge, EntryPlunge
        let Some(i) = tp.moves.iter().position(|m| at_point(m, cut1_end)) else {
            panic!(
                "cut1's draped endpoint {cut1_end:?} is not in the emitted path — the \
                 fixture no longer reaches the lift/traverse contract at all. Moves: {:#?}",
                tp.moves
            )
        };
        assert_eq!(
            tp.moves[i].intent,
            MoveIntent::ClearingCut,
            "landmark should be cut1's own cutting feed, got {:?}",
            tp.moves[i]
        );
        assert!(
            matches!(tp.moves[i + 1].move_type, MoveType::Rapid)
                && (tp.moves[i + 1].target.x - cut1_end.x).abs() < 1e-9
                && (tp.moves[i + 1].target.y - cut1_end.y).abs() < 1e-9
                && (tp.moves[i + 1].target.z - params.safe_z).abs() < 1e-9,
            "expected lift in place to safe_z, got {:?}",
            tp.moves[i + 1]
        );
        assert_eq!(
            tp.moves[i + 1].intent,
            MoveIntent::Retract,
            "the in-place lift is a retract, got {:?}",
            tp.moves[i + 1]
        );
        assert!(
            matches!(tp.moves[i + 2].move_type, MoveType::Rapid)
                && (tp.moves[i + 2].target.x - entry.x).abs() < 1e-9
                && (tp.moves[i + 2].target.y - entry.y).abs() < 1e-9
                && (tp.moves[i + 2].target.z - params.safe_z).abs() < 1e-9,
            "expected traverse to (entry.xy, safe_z), got {:?}",
            tp.moves[i + 2]
        );
        assert_eq!(
            tp.moves[i + 2].intent,
            MoveIntent::Linking,
            "the safe-Z traverse is a link, got {:?}",
            tp.moves[i + 2]
        );
        // Walk past peck moves (all at entry XY) until we land at entry.z.
        let final_plunge_idx = tp.moves[i + 3..]
            .iter()
            .position(|m| matches!(m.move_type, MoveType::Linear { .. }) && at_point(m, entry))
            .map(|p| p + i + 3)
            .unwrap_or_else(|| {
                panic!("final plunge to the draped entry {entry:?} not found after lift+traverse")
            });
        assert_eq!(
            tp.moves[final_plunge_idx].intent,
            MoveIntent::EntryPlunge,
            "the descent to entry.z is an entry plunge, got {:?}",
            tp.moves[final_plunge_idx]
        );
        // All moves between traverse and final plunge must be at the
        // entry XY (peck phase doesn't drift in XY). This is the
        // structural half of "no diagonal rapid through material".
        for m in &tp.moves[i + 3..final_plunge_idx] {
            assert!(
                (m.target.x - entry.x).abs() < 1e-9 && (m.target.y - entry.y).abs() < 1e-9,
                "peck move drifted off entry XY: {:?}",
                m
            );
        }
    }

    /// Drape-INERT fixture: the surface sits 50 mm below every commanded
    /// Z, so `drape_path_to_leave` / `drape_point` are provably no-ops and
    /// the lift/traverse/descend ordering is measured on the raw geometry.
    ///
    /// History (2026-08-04): this test used `make_test_flat(100.0)` — a
    /// quad AT z = 0 — with `stock_to_leave = 0.5`. From fad3a56 the drape
    /// lifted every fixture point from -3 / -2 up to +0.5, the landmark
    /// search for (5, 5, -3) found nothing, and the test panicked at
    /// `.expect("cut1 endpoint not found")` BEFORE evaluating any of its
    /// three real assertions. The crash-class contract had zero live
    /// coverage for seven weeks.
    #[test]
    fn rapid_segment_lifts_to_safe_z_before_traverse() {
        check_rapid_lifts_to_safe_z_before_traverse(-50.0, false);
    }

    /// Drape-ACTIVE fixture: the surface sits ABOVE the commanded cut Z,
    /// so fad3a56's drape lifts both the cut and the entry. The
    /// lift-then-traverse-then-descend ordering must survive that. This
    /// is the case that had no coverage at all before 2026-08-04 — it is
    /// the case that silently broke the test above, and it is what a
    /// future drape change would break next.
    #[test]
    fn rapid_lift_ordering_holds_when_the_drape_raises_the_entry() {
        check_rapid_lifts_to_safe_z_before_traverse(0.0, true);
    }

    /// The lift-to-safe-z move should only be emitted when the tool is
    /// currently BELOW safe_z. If the previous move already left the
    /// tool at or above safe_z, we shouldn't add a redundant rapid.
    #[test]
    fn rapid_segment_skips_redundant_lift_when_already_at_safe_z() {
        let params = minimal_params();
        // An empty tp (no previous moves): first Rapid shouldn't emit a
        // spurious lift either. With peck-plunge, the move sequence is
        // rapid_to(safe_z) → peck feeds/retracts → final feed → final
        // retract. The "no spurious lift" property is verified by
        // checking that the first move IS the lateral approach rapid
        // to safe_z, not a redundant in-place lift before it.
        let rapid = Adaptive3dSegment::Rapid(P3::new(20.0, 20.0, -2.0));
        let (mesh, si) = legacy_test_mesh();
        let cutter = legacy_test_cutter();
        let (tp, _) = segments_to_toolpath(&[rapid], &params, &mesh, &si, &cutter);
        assert!(
            matches!(tp.moves[0].move_type, MoveType::Rapid),
            "first move should be Rapid, got {:?}",
            tp.moves[0]
        );
        assert!(
            (tp.moves[0].target.x - 20.0).abs() < 1e-9
                && (tp.moves[0].target.y - 20.0).abs() < 1e-9
                && (tp.moves[0].target.z - params.safe_z).abs() < 1e-9,
            "first move should be the approach rapid to (entry.xy, safe_z), got {:?}",
            tp.moves[0]
        );
    }
}
