//! Toolpath dressups — post-processing transforms applied to toolpaths.
//!
//! Dressups modify an existing toolpath without changing the core operation.
//! They compose: you can chain multiple dressups on the same toolpath.
//!
//! - **Ramp entry**: Replace vertical plunges with helical or ramped entry
//! - **Tab/bridge**: Insert material tabs to hold parts during profile cutting
//!
//! The folder holds the other post-generation transforms too: arc fitting,
//! segment conditioning, feed optimisation, feed modulation, rapid
//! ordering and the entry burial audit. The G-code post-processor is
//! `gcode::post`, which is a different layer.

// F195 (W16): a float or a signed value that becomes a count or an index
// here goes through `util::steps`, or its `#[expect]` names the bound.
#![deny(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

pub mod arcfit;
pub mod condition;
pub mod entry_audit;
pub mod feed_modulation;
pub mod feedopt;
pub mod tsp;

mod air_cut;
mod entry_descent;
mod lead_side;
mod link;
pub mod slot_rows;
pub mod tabs;

pub use entry_descent::ENTRY_CONTACT_CLEARANCE;

/// The clearance (mm) of the air-cut filter ([`filter_air_cuts`], its
/// `tolerance` at the one call of the dressup pipeline): a move is air only
/// when the whole cutter is this far over the stock. P35 G: the margin of
/// the flute-length lift of a Project Curve reads it too.
pub const AIR_CUT_CLEARANCE_MM: f64 = 0.1;
pub(crate) use entry_descent::{
    ENTRY_CLEARANCE, ENTRY_CLIP_SPACING_MM, EntryDescentLaw, HELIX_STEPS_PER_REV, RampLegs,
    emit_helix, emit_ramp, emit_stock_aware_plunge, ramp_leg_cap_mm, ramp_min_run_mm,
    top_is_measured,
};
pub use tabs::{Tab, apply_tabs, even_tabs};

use crate::dexel_stock::TriDexelStock;
use crate::geo::P3;
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::surface::dropcutter::point_drop_cutter;
use crate::tool::MillingCutter;
use crate::toolpath::{Move, MoveType, Toolpath};
use crate::trace::toolpath_spans::{AnnotatedToolpath, MoveRemap, Span, SpanKind};
use crate::trace::transform_provenance::{ReconcileSet, Transformed};

use air_cut::{material_above_cutter, sample_is_air_for_tool, swept_path_is_all_air};
pub use entry_descent::RAMP_FOLD_MAX_LAPS;
use entry_descent::{
    RampFold, collect_following_cut, find_next_xy_direction, fold_min_extent_mm, fold_min_run_mm,
    fold_walk_length, upcoming_run,
};
use link::{LINK_Z_MATCH_TOL, bridge_corridor_is_swept};

/// Two Z heights within this many mm are treated as "the same cutting
/// depth" — used to recognize a run of cutting moves at one Z level
/// (tab placement, lead-in/lead-out cut-Z matching, dogbone corner
/// detection). Not a geometry tolerance; a coarse "same level" test.
const Z_LEVEL_EPS_MM: f64 = 0.01;

/// Two XY positions within this many mm are treated as "the tool didn't
/// move horizontally" — used by [`is_plunge`] to distinguish a vertical
/// plunge from a ramped/angled entry.
const XY_STATIONARY_EPS_MM: f64 = 0.01;

/// How close a closing rapid's XY must be to the cut endpoint a lead-out arc
/// departed from before it is treated as "the generator wrote this as a pure
/// vertical lift and the arc made it stale".
///
/// Deliberately tight — the same coarse "same position" scale as
/// [`XY_STATIONARY_EPS_MM`], not a lead-out radius. A rapid one arc radius
/// away is heading somewhere on purpose and must not be rewritten.
const LEAD_OUT_RETRACT_EPS_MM: f64 = 0.01;

/// Reconcile a dressup result against no provenance channel, and hand back
/// the toolpath alone.
///
/// The one door for a caller that holds no [`ReconcileSet`]: the unit tests,
/// the integration tests and the benches. Production code runs every dressup
/// through `compute::execute::apply_dressups`, which owns the real channel
/// set and reconciles each step itself.
///
/// Until CUT-02 each dressup shipped its own `pub` wrapper that did exactly
/// this, and only a test ever called one. Nine wrappers became one helper.
/// Do not add a tenth.
pub fn without_provenance(transformed: Transformed) -> AnnotatedToolpath {
    transformed
        .reconcile(&mut ReconcileSet::empty())
        .into_inner()
}

// ---------------------------------------------------------------------------
// Ramp / Helix entry
// ---------------------------------------------------------------------------

/// Strategy for entering material (replacing straight plunges).
#[derive(Debug, Clone, Copy)]
pub enum EntryStyle {
    /// Linear ramp: plunge at an angle along the next cutting direction.
    /// `max_angle_deg` is the maximum ramp angle from horizontal (e.g., 3.0°).
    Ramp { max_angle_deg: f64 },
    /// Helical entry: spiral down at the plunge point.
    /// `radius` is the helix radius (mm), `pitch` is Z drop per revolution (mm).
    /// `fallback_ramp_angle_deg` is the angle of the ramp that replaces a
    /// helix with no room (P29-8, lead ruling 2026-11-12: the op's own ramp
    /// angle, from `feeds::entry_rule::ResolvedEntry`).
    Helix {
        radius: f64,
        pitch: f64,
        fallback_ramp_angle_deg: f64,
    },
    /// A straight plunge that goes down through air by rapid: the shared
    /// first half of a helix or ramp entry (`rapid_to_entry_top`, the op's
    /// own replayed stock under the entry), then one straight feed to the
    /// target at the plunge rate. The XY is the plunge's own, so the hole
    /// is the one the operation emitted (G-ADAPTPASSLOAD round 4).
    Plunge,
}

/// Drop-cutter surface context for stock-aware entry moves
/// (G-RAMPTERRAIN, `planning/entry_moves_2026-09-03/`).
///
/// When present, [`emit_ramp`] and [`emit_helix`] lift every leg and
/// turn sample to `max(planned z, cl_z + stock_to_leave)`, and fall
/// back to a straight plunge when the probe loses surface contact.
/// When absent, the entry keeps the legacy straight legs — honest only
/// for operations with no mesh surface (2D prisms), where the legs cut
/// the material between passes by design.
#[derive(Clone, Copy)]
pub struct EntrySurfaceProbe<'a> {
    pub mesh: &'a TriangleMesh,
    pub index: &'a SpatialIndex,
    /// The operation's cutter — the CL surface is tool-profile-aware.
    pub cutter: &'a dyn MillingCutter,
    /// The operation's leave allowance. The probe protects
    /// `surface + stock_to_leave`, not the bare model.
    pub stock_to_leave: f64,
    /// What a sample beyond the mesh footprint means for this caller.
    pub off_mesh: OffMeshEntry,
    /// The stock the operation STARTS from, on a rest-driven pass only
    /// (G-ISOCLIPENTRY, 2026-09-09).
    ///
    /// The mesh floor above says how deep an entry may go. This says how
    /// much material it has to get through to arrive there, which the model
    /// surface cannot: on a `FromRemainingStock` pass the ground the upstream
    /// tool could not reach stands ABOVE the mesh. `Some` only where the
    /// caller's operation is rest driven — `session/compute.rs` passes
    /// `gen_initial_stock`, which is `None` on `StockSource::Fresh` — so a
    /// fresh-stock entry keeps the legacy two-leg ramp exactly.
    pub rest_stock: Option<&'a TriDexelStock>,
}

/// Policy for an entry sample beyond the mesh footprint
/// (G-RAMPTERRAIN design amendment, FINDINGS.md 2026-09-03).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OffMeshEntry {
    /// Full-height uncut stock can stand beyond the part footprint.
    /// Give up the shaped entry and plunge at the entry column — the
    /// generator placed that target on the intended surface, so the
    /// plunge is stock-aware by construction. The dressup door
    /// (surface-riding finish operations) uses this.
    PlungeFallback,
    /// Beyond the mesh footprint stands prism stock the operation is
    /// allowed to cut (2.5D roughing): the planned z stands there.
    /// The adaptive3d door uses this — its entry destination is
    /// draped and its descent floor covers uncut columns.
    Unconstrained,
}

impl EntrySurfaceProbe<'_> {
    /// The protected floor at `(x, y)`: drop-cutter CL height plus the
    /// leave allowance. `None` when the cutter has no surface contact
    /// there (off the mesh footprint).
    pub fn floor_z(&self, x: f64, y: f64) -> Option<f64> {
        let cl = point_drop_cutter(x, y, self.mesh, self.index, self.cutter);
        cl.contacted.then_some(cl.z + self.stock_to_leave)
    }
}

/// The safety context every entry emitter consumes.
///
/// One construction site for "all entry moves should be stock aware"
/// (operator ruling, G-RAMPTERRAIN): both doors into the entry
/// emitters — the dressup layer and adaptive3d's direct calls — build
/// one of these instead of passing loose guard values.
#[derive(Clone, Copy)]
pub struct EntrySafety<'a> {
    /// Z of the top of uncut stock in the cutter frame. Keeps the
    /// entry's initial descent rapid above material (UX-dial-in B1).
    pub stock_top: f64,
    /// Drop-cutter surface probe. See [`EntrySurfaceProbe`].
    pub surface: Option<EntrySurfaceProbe<'a>>,
    /// R10: the most laps a ramp fold may lay over its run, or `None` for
    /// no cap. The dressup door reads it from
    /// `OperationType::ramp_fold_lap_cap` (finishing roles only); the
    /// adaptive3d door passes `None`.
    pub fold_lap_cap: Option<u32>,
    /// The op's own stock, for the dressup door (operator ruling
    /// 2026-09-24). `apply_entry` replays the toolpath on it and reads the
    /// material top under each entry, so a helix or ramp that takes the full
    /// material depth starts at the floor that the op's earlier moves left,
    /// not at the nominal `stock_top`. `None` keeps `stock_top` for every
    /// entry; the adaptive3d door passes `None` (its planner floor is the
    /// `stock_top` of each entry).
    pub own_stock: Option<EntryStockReplay<'a>>,
    /// The feed of a helix or ramp move through material (the operation's
    /// `ramp_feed_rate`), with the slope for which the op made it (row 55).
    /// `None`: the op states no ramp feed, and the move uses the feed the
    /// caller hands the emitter. A straight feed through air and a straight
    /// plunge keep the caller's feed.
    pub ramp_feed: Option<crate::feeds::EntryRampFeed>,
    /// `stock_top` is a MEASURE: a read of a stock of before the op, or a
    /// read of the op's own stock where the op cut the wood lower (row 22,
    /// `entry_descent::top_is_measured`). A measure lets the rapid go down
    /// to the contact clearance; a nominal top keeps the rapid
    /// `ENTRY_CLEARANCE` above it and feeds the rest through air.
    pub stock_top_measured: bool,
    /// G-BOARDRAPID: no rapid of the entry goes below this Z plus the
    /// clearance ([`TriDexelStock::rapid_limit_z`] of the entry target):
    /// the stock bottom when the entry ends below it in a space that this
    /// op did not cut. `f64::NEG_INFINITY`: no limit. `apply_entry` reads it
    /// from the op's replayed stock for each entry; the adaptive3d planner
    /// holds it in its rapid floor.
    pub rapid_limit_z: f64,
    /// The height (mm) above the material top where a helix or ramp starts
    /// (the operation's `entry_clearance_mm`). The rapid floor does not move
    /// with it; see `entry_descent::rapid_to_entry_top`.
    pub contact_clearance: f64,
    /// A closer read of the material top for the helix or ramp start, when
    /// the caller has one: the cell-centre read of the op's replayed stock.
    /// `stock_top` stays the conservative (sliver-safe) read and sets the
    /// rapid floor; the conservative read holds a tube edge cell at the
    /// height above the cut, which started entries up to one level high.
    /// `None` uses `stock_top` for both.
    pub contact_top: Option<f64>,
    /// Row 16e: the highest wood that the straight approach and the ramp or
    /// helix of a tool with a core can meet, read along the whole entry path
    /// (`OwnStockReplay::core_contact_top`). It takes the place of
    /// `contact_top` when `core` is `Some`. `None` uses `stock_top`; the
    /// adaptive3d door passes `None` (row 16i).
    pub core_contact_top: Option<f64>,
    /// G-CENTRECUT (P22-0c-3, lead ruling on item 2): the material top
    /// under the core disc at the entry
    /// (`stock::contact::core_material_top`, the kernel's read), when the
    /// caller holds a stock. The static plunge check measures its depth
    /// from it; `None` measures from `stock_top`. Never from the entry
    /// start: the entry clearance is air.
    pub core_top: Option<f64>,
    /// End a helix with one full lap at the target Z, for a flat floor
    /// (`OperationTransformCapabilities::helix_floor_lap`). The dressup door
    /// reads the capability; the adaptive3d door passes `false`.
    pub helix_floor_lap: bool,
    /// The region a helix circle must stay inside (the part inset by the
    /// tool radius), or `None` for no containment. 2D Adaptive only
    /// (G-ADAPTPASSLOAD round 3): its planner stamps the same fitted hole.
    pub helix_containment: Option<&'a [crate::polygon::Polygon2]>,
    /// G-CENTRECUT: the core zone of a tool that does not cut at its
    /// centre, read from the tool body (`tool::body::core_of`, P22-0c-2).
    /// `Some` clamps the ramp angle and the helix pitch to the core rules,
    /// starts the descent at the conservative material top, and makes an
    /// emitter return a warning when it must plunge deeper than the
    /// protrusion.
    pub core: Option<crate::tool::body::CoreZone>,
    /// P40: the chord lift of the entry (`entry_descent::hold_entry_chords`),
    /// read with `surface`. `None`: the emitter ships the clipped samples
    /// as they are.
    pub chord_lift: Option<ChordLift>,
}

/// P40: the chord lift of an entry
/// (`surface::chord_lift::lift_chords_to_leave`): each chord of a ramp or
/// helix entry holds the model plus the stock to leave, also between two
/// clip samples that stand on the two sides of a wall of the model.
///
/// The lift reads the rest height with the cutter of the surface probe,
/// the tool that the clip of the entry reads. It puts a point within half
/// the tolerance (at least 0.01 mm) of a jump of that rest height. The
/// model gouge guard reads a tool that is smaller on its radius
/// (`compute::model_gouge::probe_radial_tolerance_mm`), so a tolerance of
/// at most twice that radial tolerance leaves no chord under the floor of
/// the guard. (With the reduced tool itself the point stands that far past
/// the jump that the guard reads, and a steep chord is under its floor
/// there: 0.67 mm on the fixture of
/// `an_entry_chord_over_a_model_wall_holds_the_leave_p40`.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChordLift {
    /// The chord tolerance (mm): a chord may sit half of it under the rest
    /// height.
    pub tolerance_mm: f64,
}

impl ChordLift {
    /// The lift of the dressup door (a surface op, `apply_entry`): twice
    /// the radial tolerance of the model gouge guard of such an op
    /// (`MODEL_GOUGE_TOL_MM`), the largest tolerance that puts a lift point
    /// within that radial tolerance of a jump.
    pub const SURFACE_OP: Self = Self {
        tolerance_mm: 2.0 * crate::compute::model_gouge::MODEL_GOUGE_TOL_MM,
    };
}

/// A contained helix whose fitted radius is at most this is a ramp (mm):
/// the circle has no room at all (the entry is on the region boundary).
pub(crate) const HELIX_MIN_FIT_MM: f64 = 1e-6;

/// G-SIMCORE (P22-0b): the smallest helix radius (mm) that cuts the centre
/// of a tool that does not cut at its centre: the core radius
/// (`CoreZone::radius_mm`; `HelixRadius::resolve`, the core floor). 0 for a
/// tool that cuts at its centre.
#[must_use]
pub fn helix_core_floor_mm(core: Option<crate::tool::body::CoreZone>) -> f64 {
    core.map_or(0.0, |core| core.radius_mm)
}

/// True when a contained helix of fitted radius `fit` is a helix: the
/// circle has room ([`HELIX_MIN_FIT_MM`]) and the radius is at least the
/// core floor ([`helix_core_floor_mm`]). Else the entry ramps. The entry
/// dressup and the 2D planner hole (`adaptive::path::LinkLoad::entry_hole`)
/// both read this, so the plan and the cut agree.
#[must_use]
pub(crate) fn helix_fit_holds(fit: f64, core_floor_mm: f64) -> bool {
    fit > HELIX_MIN_FIT_MM && fit >= core_floor_mm - HELIX_MIN_FIT_MM
}

/// The largest helix radius, at most `radius`, whose circle about `(x, y)`
/// stays inside `region`: the distance from the point to the boundary of
/// the region polygon that contains it (every edge, holes included). 0
/// when no polygon contains the point.
pub(crate) fn contained_helix_radius(
    region: &[crate::polygon::Polygon2],
    x: f64,
    y: f64,
    radius: f64,
) -> f64 {
    let p = crate::geo::P2::new(x, y);
    let Some(poly) = region.iter().find(|poly| poly.contains_point(&p)) else {
        return 0.0;
    };
    let mut d = f64::INFINITY;
    for ring in std::iter::once(&poly.exterior).chain(poly.holes.iter()) {
        let n = ring.len();
        for i in 0..n {
            let (Some(a), Some(b)) = (ring.get(i), ring.get((i + 1) % n)) else {
                continue;
            };
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len_sq = dx * dx + dy * dy;
            let t = if len_sq > 1e-20 {
                (((x - a.x) * dx + (y - a.y) * dy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            d = d.min((x - (a.x + t * dx)).hypot(y - (a.y + t * dy)));
        }
    }
    radius.min(d)
}

/// What `apply_entry` needs to replay an op's own moves on a stock.
#[derive(Clone, Copy)]
pub struct EntryStockReplay<'a> {
    /// The op's cutter. The replay stamps its real profile, so the read
    /// material top is never below the true one.
    pub cutter: &'a dyn MillingCutter,
    /// The stock before the op, when the session has one. `None` starts a
    /// prism at `EntrySafety::stock_top` over the toolpath's XY box.
    pub prior: Option<&'a TriDexelStock>,
}

/// The op's own stock, replayed move by move as `apply_entry` walks the
/// toolpath. See [`EntrySafety::own_stock`].
///
/// G-LIVELINK: the link stage (`finish::surface_link`) replays the op's
/// moves with this same type. No pass keeps a second replay.
pub(crate) struct OwnStockReplay {
    stock: TriDexelStock,
    lut: crate::stock::radial_profile::RadialProfileLUT,
    radius: f64,
    /// Row 22: the nominal top of a stock that this replay built itself;
    /// `None` for a copy of a stock of before the op. See
    /// [`entry_descent::top_is_measured`].
    fresh_top: Option<f64>,
    /// G-LIVELINK: one Z-grid cell box (`row_lo`, `row_hi`, `col_lo`,
    /// `col_hi`) for each stamp since the last [`Self::restore_from`]: the
    /// cells that the stamp can have changed. Only a replay that restores
    /// keeps it ([`Self::from_prior`]).
    dirty: Option<Vec<(usize, usize, usize, usize)>>,
}

impl OwnStockReplay {
    /// Most Z-grid cells the fresh prism may hold. A larger box gets
    /// coarser cells; the conservative read only errs high, so a coarse
    /// cell costs air time, never a collision. B2: the value comes from
    /// the one grid-cap source, [`crate::budget::GridCapRole::EntryReplay`].
    const MAX_CELLS: usize = crate::budget::GridCapRole::EntryReplay.cell_cap();

    fn new(replay: EntryStockReplay<'_>, toolpath: &Toolpath, stock_top: f64) -> Option<Self> {
        let radius = replay.cutter.radius();
        let stock = match replay.prior {
            Some(prior) => prior.clone(),
            None => {
                let (mut x0, mut y0, mut z0) = (f64::INFINITY, f64::INFINITY, f64::INFINITY);
                let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
                for m in &toolpath.moves {
                    x0 = x0.min(m.target.x);
                    y0 = y0.min(m.target.y);
                    z0 = z0.min(m.target.z);
                    x1 = x1.max(m.target.x);
                    y1 = y1.max(m.target.y);
                }
                if !(x0.is_finite() && z0 < stock_top) {
                    return None;
                }
                // Entries are read at move XYs. A lap outside the box is not
                // stamped, which can only leave a read top higher (safe).
                let margin = radius + 5.0;
                let (w, h) = (x1 - x0 + 2.0 * margin, y1 - y0 + 2.0 * margin);
                let cell = (radius / 6.0)
                    .clamp(0.1, 0.25)
                    .max(crate::budget::grid::cell_for_cap(w, h, Self::MAX_CELLS));
                // G-BOARDRAPID: the prism goes below each move, so it holds
                // wood in the place of the board, and past each move by more
                // than the tool. A place that the op did not cut has wood
                // under the disc, and the material top holds the rapid.
                TriDexelStock::from_bounds(
                    &crate::geo::BoundingBox3 {
                        min: P3::new(x0 - margin, y0 - margin, z0 - 1.0),
                        max: P3::new(x1 + margin, y1 + margin, stock_top),
                    },
                    cell,
                )
            }
        };
        Some(Self {
            stock,
            // G-SIMCORE (P22-0b): the simulation's table. A non-centre-cutting
            // tool cuts with its blade ring only, so a replayed plunge keeps the
            // wood under its core, and the next entry reads that wood.
            lut: crate::tool::body::cut_table(
                replay.cutter,
                crate::stock::radial_profile::LUT_SAMPLES,
            ),
            radius,
            fresh_top: replay.prior.is_none().then_some(stock_top),
            dirty: None,
        })
    }

    /// G-LIVELINK: a replay on a copy of `prior`, for `cutter`.
    pub(crate) fn from_prior(cutter: &dyn MillingCutter, prior: &TriDexelStock) -> Self {
        Self {
            stock: prior.clone(),
            lut: crate::tool::body::cut_table(cutter, crate::stock::radial_profile::LUT_SAMPLES),
            radius: cutter.radius(),
            fresh_top: None,
            dirty: Some(Vec::new()),
        }
    }

    /// G-LIVELINK: the stock with every stamped move cut out.
    pub(crate) fn stock(&self) -> &TriDexelStock {
        &self.stock
    }

    /// Stamp one move. A feed cuts; a rapid does not; an arc is left out,
    /// which can only leave the read material top higher (safe).
    pub(crate) fn stamp(&mut self, from: P3, m: &Move) {
        if let MoveType::Linear { .. } = m.move_type {
            self.stock.stamp_linear_segment(
                &self.lut,
                self.radius,
                from,
                m.target,
                crate::dexel_stock::StockCutDirection::FromTop,
            );
            self.mark_dirty(from, m.target);
        }
    }

    /// Stamp the moves of `moves` from index `*stamped` on, and move
    /// `*stamped` to the end. The first move of a toolpath has no start
    /// point and stamps nothing.
    pub(crate) fn catch_up(&mut self, moves: &[Move], stamped: &mut usize) {
        while let Some(m) = moves.get(*stamped) {
            if let Some(prev) = stamped.checked_sub(1).and_then(|i| moves.get(i)) {
                self.stamp(prev.target, m);
            }
            *stamped += 1;
        }
    }

    /// Record in [`Self::dirty`] the cells a stamp from `a` to `b` can
    /// change: the box of the two points, grown by the stamp radius and two
    /// cells.
    fn mark_dirty(&mut self, a: P3, b: P3) {
        let grid = &self.stock.z_grid;
        let Some(dirty) = self.dirty.as_mut() else {
            return;
        };
        if grid.rows == 0 || grid.cols == 0 {
            return;
        }
        let cs = grid.cell_size;
        let pad = self.radius + 2.0 * cs;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the value is clamped to the cell range of the grid"
        )]
        let cell = |v: f64, origin: f64, count: usize| -> usize {
            let last = count.saturating_sub(1) as f64;
            ((v - origin) / cs).round().clamp(0.0, last) as usize
        };
        let row_lo = cell(a.y.min(b.y) - pad, grid.origin_v, grid.rows);
        let row_hi = cell(a.y.max(b.y) + pad, grid.origin_v, grid.rows);
        let col_lo = cell(a.x.min(b.x) - pad, grid.origin_u, grid.cols);
        let col_hi = cell(a.x.max(b.x) + pad, grid.origin_u, grid.cols);
        dirty.push((row_lo, row_hi, col_lo, col_hi));
    }

    /// G-LIVELINK: put back the cells of `prior` that the stamps since the
    /// last call changed. After it the stock is `prior` again. `prior` is
    /// the stock this replay was built from ([`Self::from_prior`]).
    ///
    /// Returns `false` when the grids differ; the stock then keeps its
    /// stamps, and the caller must not read it as `prior`.
    pub(crate) fn restore_from(&mut self, prior: &TriDexelStock) -> bool {
        let Some(dirty) = self.dirty.as_mut() else {
            return false;
        };
        let mut restored = true;
        for (r0, r1, c0, c1) in dirty.drain(..) {
            restored &= self.stock.restore_z_window_from(prior, r0..=r1, c0..=c1);
        }
        restored
    }

    /// The highest material may stand under a disc of `reach` at `(x, y)`
    /// (the sliver-safe bound, for the rapid floor).
    fn material_top(&self, x: f64, y: f64, reach: f64) -> Option<f64> {
        self.stock.max_conservative_top_z_in_disc(x, y, reach)
    }

    /// G-CENTRECUT (P22-0c-3): the material top under the core disc, the
    /// kernel's read (`stock::contact::core_material_top`).
    fn core_top(&self, core: &crate::tool::body::CoreZone, x: f64, y: f64) -> Option<f64> {
        crate::stock::contact::core_material_top(&self.stock, core, x, y)
    }

    /// The highest cell-centre material top under a disc of `reach` (for
    /// the helix or ramp start).
    fn contact_top(&self, x: f64, y: f64, reach: f64) -> Option<f64> {
        self.stock.max_top_z_in_disc(x, y, reach)
    }

    /// Row 16e: the highest wood that a tool with `core` can meet along the
    /// polyline `path`, read each [`entry_descent::FOLD_ARC_SPACING_MM`]. At
    /// each point it is the higher of two reads:
    ///
    /// - the top of each cell that is whole inside the tool disc of `reach`.
    ///   A cell that the edge of the disc crosses holds a blend of the floor
    ///   and the wall of a groove (the coverage blend of the stamp), so along
    ///   a groove it reads wood where none stands under the tool;
    /// - the conservative top under the core disc, which keeps a sliver under
    ///   the core visible.
    ///
    /// `None` when `path` is empty or one point has no read.
    fn core_contact_top(
        &self,
        core: &crate::tool::body::CoreZone,
        path: &[P3],
        reach: f64,
    ) -> Option<f64> {
        let whole_cells = reach - self.stock.z_grid.cell_size * std::f64::consts::FRAC_1_SQRT_2;
        let read = |p: P3| {
            let under_core = self.material_top(p.x, p.y, core.radius_mm)?;
            Some(
                self.contact_top(p.x, p.y, whole_cells)
                    .map_or(under_core, |top| top.max(under_core)),
            )
        };
        let mut from = *path.first()?;
        let mut highest = read(from)?;
        for &to in path.iter().skip(1) {
            let run = (to.x - from.x).hypot(to.y - from.y);
            let pieces = crate::util::steps::steps(run, entry_descent::FOLD_ARC_SPACING_MM)
                .unwrap_or(1)
                .max(1);
            for k in 1..=pieces {
                highest = highest.max(read(from + (to - from) * (k as f64 / pieces as f64))?);
            }
            from = to;
        }
        Some(highest)
    }
}

/// Replace straight plunges in a toolpath with ramped or helical entries.
///
/// A "plunge" is detected as a feed move that goes from safe_z (or higher)
/// down to cutting depth with no XY movement. The plunge move is replaced
/// in-place by one or more ramp/helix moves; the remap reflects the 1→K
/// expansion. The inserted moves are tagged with [`SpanKind::Entry`] when
/// the input has valid spans.
///
/// `safety` carries the stock-top rapid guard (UX-dial-in B1) and the
/// optional drop-cutter surface probe (G-RAMPTERRAIN) — see
/// [`EntrySafety`].
///
/// Hands back the 1→K plunge expansion under the C1 provenance contract,
/// so channels other than the spans can follow it.
pub fn apply_entry(
    annotated: AnnotatedToolpath,
    style: EntryStyle,
    plunge_rate: f64,
    safety: EntrySafety<'_>,
    tool_radius_mm: f64,
) -> Transformed {
    apply_entry_at(
        annotated,
        style,
        plunge_rate,
        safety,
        tool_radius_mm,
        EntrySites::EveryVerticalDescent,
        EntryScope::EachSite,
    )
}

/// The descents an entry pass converts (P29-8e). Typed, so no pass guesses
/// a site from the move shape.
#[derive(Debug, Clone, Copy)]
pub enum EntrySites<'a> {
    /// Every vertical descent: the dressup pipeline.
    EveryVerticalDescent,
    /// Only the re-entry descents of the clips: the entry step after the
    /// clips (`compute::execute::enter_clip_reentries`).
    ClipReentries(&'a crate::geometry::boundary::ClipReentries),
}

impl EntrySites<'_> {
    /// Whether the descent at input index `index` is a site.
    fn selects(self, index: usize) -> bool {
        match self {
            Self::EveryVerticalDescent => true,
            Self::ClipReentries(list) => list.indices().binary_search(&index).is_ok(),
        }
    }
}

/// Which of its sites an entry pass converts (cut safety row 16c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryScope {
    /// Each site.
    EachSite,
    /// Only a site whose straight plunge the core of the tool refuses
    /// (deeper into wood than the blade protrusion). Each other descent, and
    /// a descent for which no ramp has room, keeps its move
    /// (`EntryContract::ramps_only_for_the_core`).
    CoreRefusals,
}

/// THE entry pass: [`apply_entry`] on the vertical descents that `sites`
/// and `scope` name. The dressup pipeline and the entry step after the clips
/// share it (P29-8e).
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub fn apply_entry_at(
    annotated: AnnotatedToolpath,
    style: EntryStyle,
    plunge_rate: f64,
    safety: EntrySafety<'_>,
    tool_radius_mm: f64,
    sites: EntrySites<'_>,
    scope: EntryScope,
) -> Transformed {
    let AnnotatedToolpath {
        toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;

    let mut result = Toolpath::new();
    let mut old_to_new: Vec<Option<std::ops::Range<usize>>> =
        Vec::with_capacity(toolpath.moves.len());
    let mut entry_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut own = safety
        .own_stock
        .and_then(|r| OwnStockReplay::new(r, &toolpath, safety.stock_top));
    // The stamp walks the EMITTED moves: `stamped` is how many of `result`
    // the replay holds.
    let mut stamped = 0usize;
    let catch_up = |own: &mut Option<OwnStockReplay>, result: &Toolpath, stamped: &mut usize| {
        if let Some(own) = own.as_mut() {
            own.catch_up(&result.moves, stamped);
        } else {
            *stamped = result.moves.len();
        }
    };
    // The entry column's own footprint (the tool radius, not the helix
    // circle). On a 2.5D op the disc of the helix circle reaches the part
    // wall beside the entry, and that wall top is not material the entry
    // descends into: reading it would helix down through the cleared column.
    let entry_reach = tool_radius_mm;

    // G-CENTRECUT: the first entry that had to plunge deeper than the
    // protrusion of a non-centre-cutting tool. The session refuses on it.
    let mut refusal = None;
    // G-SIMCORE: each helix that fell back for want of room for the core.
    let mut helix_core_fallbacks = Vec::new();
    let mut i = 0;
    while i < toolpath.moves.len() {
        let m = &toolpath.moves[i];

        // Detect a plunge: Linear move that goes downward with no XY change
        if let MoveType::Linear { feed_rate } = m.move_type
            && i > 0
            && sites.selects(i)
            && is_plunge(&toolpath.moves[i - 1], m)
        {
            // The material top under this entry: the op's own stock after
            // every move before it, or the nominal stock top.
            catch_up(&mut own, &result, &mut stamped);
            let read = own
                .as_ref()
                .and_then(|o| o.material_top(m.target.x, m.target.y, entry_reach));
            let contact = own
                .as_ref()
                .and_then(|o| o.contact_top(m.target.x, m.target.y, entry_reach));
            let safety = EntrySafety {
                stock_top: read.unwrap_or(safety.stock_top),
                stock_top_measured: own
                    .as_ref()
                    .zip(read)
                    .is_some_and(|(o, top)| top_is_measured(top, o.fresh_top)),
                rapid_limit_z: own.as_ref().map_or(safety.rapid_limit_z, |o| {
                    let at = m.target;
                    o.stock.rapid_limit_z(at.x, at.y, entry_reach, at.z)
                }),
                // Row 22: a read states a contact top, also with no cell centre
                // in the disc.
                contact_top: contact.or(read).or(safety.contact_top),
                core_top: own
                    .as_ref()
                    .zip(safety.core)
                    .and_then(|(o, core)| o.core_top(&core, m.target.x, m.target.y))
                    .or(safety.core_top),
                ..safety
            };
            let entry_start = result.moves.len();
            let core_only = scope == EntryScope::CoreRefusals;
            if core_only && entry_descent::plunge_refusal(&safety, &m.target).is_none() {
                result.moves.push(m.clone());
                old_to_new.push(Some(entry_start..entry_start + 1));
                i += 1;
                continue;
            }
            // G-ADAPTPASSLOAD round 3: a contained helix shrinks to the
            // largest radius that keeps its circle inside the machinable
            // region (`contained_helix_radius`); where none fits it becomes
            // a ramp at the op's own ramp angle (P29-8), folded along the cut
            // it enters.
            //
            // G-SIMCORE (P22-0b): a tool that does not cut at its centre needs
            // the core floor (`helix_fit_holds`); with less room it ramps, and
            // the fallback is a finding (`HelixCoreFallback`).
            let core_floor = helix_core_floor_mm(safety.core);
            let mut core_fallback = None;
            let style = match style {
                EntryStyle::Helix {
                    radius,
                    pitch,
                    fallback_ramp_angle_deg,
                } => match safety.helix_containment {
                    Some(region) => {
                        let fit = contained_helix_radius(region, m.target.x, m.target.y, radius);
                        if helix_fit_holds(fit, core_floor) {
                            EntryStyle::Helix {
                                radius: fit,
                                pitch,
                                fallback_ramp_angle_deg,
                            }
                        } else {
                            if safety.core.is_some() {
                                core_fallback = Some(fit);
                            }
                            EntryStyle::Ramp {
                                max_angle_deg: fallback_ramp_angle_deg,
                            }
                        }
                    }
                    None => style,
                },
                EntryStyle::Ramp { .. } | EntryStyle::Plunge => style,
            };
            // Row 16e: `safety` with the wood that a core tool can meet along
            // the entry path. A surface op keeps the conservative read: its
            // descent rides the surface and does not follow this path.
            let read_along = |path: &[P3]| EntrySafety {
                core_contact_top: own
                    .as_ref()
                    .zip(safety.core)
                    .filter(|_| safety.surface.is_none())
                    .and_then(|(o, core)| o.core_contact_top(&core, path, entry_reach))
                    .or(safety.core_contact_top),
                ..safety
            };
            let refused = match style {
                EntryStyle::Ramp { max_angle_deg } => {
                    // Look ahead for the next XY move to determine ramp direction
                    let ramp_dir = find_next_xy_direction(&toolpath.moves, i);
                    // G-RAMPCONTAIN: the following cut, for the ramp to fold
                    // along. `max_angle_deg` bounds the walk, so the scan is
                    // half a ramp length of path and not the whole pass;
                    // P29-8e (Q8): never less than the run the gate asks for.
                    let min_run = fold_min_run_mm(tool_radius_mm, &safety);
                    let want = fold_walk_length(max_angle_deg, min_run);
                    // Row 16b: a core tool also needs the extent of its core.
                    let min_extent = fold_min_extent_mm(&safety, &m.target);
                    let (follow, extent_at_mm) =
                        collect_following_cut(&toolpath.moves, i, want, min_extent);
                    let closed = follow.len() >= 3
                        && follow.last().is_some_and(|p| {
                            let dx = p.x - m.target.x;
                            let dy = p.y - m.target.y;
                            (dx * dx + dy * dy).sqrt() < XY_STATIONARY_EPS_MM
                        });
                    let fold = RampFold {
                        follow: &follow,
                        closed,
                        min_run_mm: min_run,
                        extent_at_mm,
                        lap_cap: safety.fold_lap_cap,
                    };
                    let refused = emit_ramp(
                        &mut result,
                        &toolpath.moves[i - 1].target,
                        &m.target,
                        RampLegs::along(ramp_dir),
                        max_angle_deg,
                        feed_rate.min(plunge_rate),
                        // The run starts at the entry column, and a fold does
                        // not leave it. With no run the entry is a plunge.
                        &read_along(if follow.is_empty() {
                            std::slice::from_ref(&m.target)
                        } else {
                            &follow
                        }),
                        Some(&fold),
                    );
                    if let Some(fit_mm) = core_fallback {
                        helix_core_fallbacks.push(crate::compute::tool_config::HelixCoreFallback {
                            at: m.target,
                            fit_mm,
                            core_floor_mm: core_floor,
                            fallback: if refused.is_some() {
                                crate::compute::tool_config::EntryFallback::Plunge
                            } else {
                                crate::compute::tool_config::EntryFallback::Ramp
                            },
                        });
                    }
                    refused
                }
                EntryStyle::Plunge => emit_stock_aware_plunge(
                    &mut result,
                    &toolpath.moves[i - 1].target,
                    &m.target,
                    feed_rate.min(plunge_rate),
                    &read_along(std::slice::from_ref(&m.target)),
                ),
                EntryStyle::Helix { radius, pitch, .. } => emit_helix(
                    &mut result,
                    &toolpath.moves[i - 1].target,
                    &m.target,
                    radius,
                    pitch,
                    feed_rate.min(plunge_rate),
                    &read_along(&entry_descent::helix_path(&m.target, radius)),
                ),
            };
            if core_only && refused.is_some() {
                // No room for the core: the plunge of the generator stays.
                result.moves.truncate(entry_start);
                result.moves.push(m.clone());
            }
            refusal = refusal.or(refused);
            let entry_end = result.moves.len();
            // Defensive: if entry emitted no moves, skip the tagging step.
            if entry_end > entry_start {
                old_to_new.push(Some(entry_start..entry_end));
                entry_ranges.push(entry_start..entry_end);
            } else {
                old_to_new.push(None);
            }
            i += 1;
            continue;
        }

        let new_idx = result.moves.len();
        result.moves.push(m.clone());
        old_to_new.push(Some(new_idx..new_idx + 1));
        i += 1;
    }

    let mut produced = produced;
    produced.non_centre_cutting_refusal = produced.non_centre_cutting_refusal.or(refusal);
    produced.helix_core_fallbacks.extend(helix_core_fallbacks);
    let new_n_moves = result.moves.len();
    let remap = MoveRemap { old_to_new };
    let new_spans = if spans_valid {
        let mut remapped = remap.remap_spans(&spans, new_n_moves);
        for r in entry_ranges {
            remapped.push(Span::new(r.start, r.end, SpanKind::Entry));
        }
        remapped
    } else {
        spans
    };

    Transformed::from_remap(
        AnnotatedToolpath {
            toolpath: result,
            spans: new_spans,
            spans_valid,
            produced,
        },
        remap,
    )
}

// ---------------------------------------------------------------------------
// Entry-descent optimization (P1 W2, reworked)
// ---------------------------------------------------------------------------

/// The stock-aware re-entry approach for a REST-DRIVEN surface-riding pass
/// (G-ISOCLIPENTRY, 2026-09-09).
///
/// `Some` on a `FromRemainingStock` operation whose
/// [`crate::compute::catalog::Capabilities::entry_probe`] says it
/// rides the model surface; `None` everywhere else, which reproduces the
/// pre-fix emission move for move.
///
/// # What it repairs
///
/// A boundary clip re-enters its region by rapiding to the target's own XY at
/// `safe_z` and feeding straight down
/// (`crate::geometry::boundary::clip_toolpath_to_boundary_set_with_provenance`), and the
/// scallop family opens every non-helical run the same way. On a fresh-stock
/// pass that descent is air until it reaches the model. On a rest-driven pass
/// the material an upstream tool could not reach stands over exactly those
/// points, so the descent is a full-diameter vertical bite into it — measured
/// on the wanaka200 tier-1 islands as a 1.44 mm ball plunge repeated once per
/// clipped ring re-entry.
///
/// The entry moves the dressups build ARE stock aware (G-RAMPTERRAIN), but
/// they are built before the boundary clip and the clip rapids them away, so
/// the door never sees the descent it invents. This is the post-clip door.
pub struct RestEntryRamp {
    /// The radius that actually nestles into the surface — the tip, never the
    /// envelope. Use [`crate::finish::pencil::tip_contact_radius`].
    pub contact_radius_mm: f64,
    /// The draft feed for the lap moves (the operation's cutting feed). The
    /// laps are `EntryRamp` moves, so the generation stage of
    /// [`crate::feeds::entry_rule::EntryFeedRule`] lowers them to the ramp
    /// feed of the op: the laps run at the ramp feed, not at the cut feed.
    pub feed_rate: f64,
    /// Rate for the vertical air descent down to the lap ladder's ceiling.
    pub plunge_rate: f64,
}

/// P1 W2 (reworked): split long plunge-from-safe_z entries by rapiding
/// down to just above the INPUT STOCK's material ceiling first.
///
/// Scans for the pattern `[Rapid to (x,y, safe-ish z)]` -> `[Linear feed
/// tagged EntryPlunge or EntryApproach (K4), same XY (within eps), descending]`. For each, the
/// split is DECIDED on the flat-disc material ceiling
/// `stock.max_conservative_top_z_in_disc(x, y, tool_radius)` (falling back to
/// `fresh_stock_top_z` when the disc has no intersecting column, or when
/// there is no stock at all). When `ceiling + PLUNGE_CLEARANCE_MM` sits at
/// least 0.5mm below the rapid's z AND above the plunge target z, the plunge
/// is split: a new `Rapid(Linking)` down to the descent TARGET, then the
/// original `EntryPlunge` feed for the remainder. Never touches plunges
/// whose XY differs from the preceding rapid (not a vertical entry) or
/// whose intent is not `EntryPlunge` or `EntryApproach`.
///
/// # Only an approach is split, never a retract inside an entry (G-PECKSPLIT)
///
/// The pattern above also matches the inside of a peck ladder: the adaptive3d
/// planner's inter-peck `Retract` rapid is followed by the next
/// `EntryPlunge` at the same XY. That rapid starts IN the column the ladder
/// has just fed down, and everything below the ladder's last floor is
/// standing material. Splitting it rapids the tool below that floor. On the
/// Wanaka airrun Back Rough it rapided 1.47 mm into stock (move 3448,
/// 11.000 -> 9.033 over a column cut only to 10.5).
///
/// So the pass acts only on a genuine approach: a rapid whose column has not
/// been cut on the way in. The predicate is geometric, not an intent tag:
/// walk back over the emitted moves that end at the rapid's XY; if any of
/// them is a cutting move, the tool is already inside an entry or a cut at
/// this column, and the rapid is left alone ([`column_already_cut`]). A
/// rapid that arrives from another XY, or a vertical rapid from safe Z whose
/// run at this XY is only rapids, is an approach. The rule errs towards
/// feeding through air: a same-XY retract-then-replunge after a cut is not
/// split either. The same gate holds the G-ISOCLIPENTRY ramp arm below.
///
/// With no stock snapshot the ceiling is `fresh_stock_top_z`, which the
/// session passes as the REAL stock top in the emission frame (the frame the
/// adaptive3d rough anchors on), never a user-pinned `top_z`: Back Rough
/// pins `top_z` at the model top, 18 mm under the stock top, and that was
/// the other half of the strike.
///
/// # Descent target — profile-aware (B2)
///
/// `tool_radius` is a SEARCH BOUND, not the tool's shape: it is the furthest
/// lateral offset at which material could reach the cutter at all (the
/// envelope radius). Within it the cutter's own profile decides how high
/// material has to stand before it can touch, so the target height is
/// [`crate::dexel_stock::TriDexelStock::max_clearance_tip_z_for_profile`]
/// `+ PLUNGE_CLEARANCE_MM` — the same primitive
/// [`crate::finish::surface_link::LinkCeiling`] adopted for stay-down links (Track A1).
/// The flat disc demanded clearance over ridges a tapered flank physically
/// clears, so descents stopped higher than needed and the surplus was spent
/// as fed air at plunge rate.
///
/// **HEIGHT, not DECISION.** The gate above is evaluated on the flat-disc
/// answer exactly as it was before B2, so the pass fires on precisely the
/// same entries it always did; only the inserted rapid's Z moves, and only
/// ever DOWNWARD (`height_at_radius >= 0` for every profile, so the profile
/// answer is bounded above by the flat one — and it is `min`-clamped to it
/// regardless). The one exception is the near-unreachable case where the
/// profile ceiling falls at or below the plunge's own target: `h(0) = 0`
/// means a plunge that ends in material at its own XY always has a profile
/// ceiling above that column's top, so only a whole-tool-air plunge can
/// reach it, and those are the air-cut filter's business (S3). There the
/// flat target stands rather than emitting a zero-length or inverted feed.
///
/// SAFETY: the profile query errs HIGH by construction (sliver-safe
/// `conservative_top`, half-cell disc dilation, and the profile evaluated at
/// the cell's nearest possible approach), so the inserted rapid is
/// collision-free — unlike any mesh-derived height, which understates
/// remaining stock on `FromRemainingStock` ops (the 151-collision Rivers
/// lesson, `planning/unified_finishing_pass_plan.md` P1 notes). For a FLAT
/// endmill `height_at_radius(r) == Some(0.0)` throughout the envelope, so
/// the emitted toolpath is byte-identical to the pre-B2 one. Pinned by
/// `tests/entry_descent_profile_b2.rs` (byte-identity, the taper relaxation,
/// the non-relaxation where the flank would strike, and a live
/// `RapidClearanceCheck` replay asserting zero strikes).
///
/// # Ramp instead of plunge on a rest-driven pass (G-ISOCLIPENTRY, 2026-09-09)
///
/// With `ramp` set the pass does not stop at lowering the rapid. Below the
/// stock ceiling the descent still had to feed, and on a `FromRemainingStock`
/// surface-riding pass everything below that ceiling is material an upstream
/// tool could not reach — so the fed part was a full-diameter vertical bite,
/// once per entry. It is now bite-budgeted zig-zag laps along the run's own
/// first millimetre or so ([`crate::finish::pencil::plan_entry_ramp`] with
/// `end_at_start`), which is the same manoeuvre and the same construction site
/// the pencil family already used against G-ENTRYLOAD.
///
/// `ramp` is `None` for every caller that is not a rest-driven surface-riding
/// operation, and the plan itself abstains when the run is too short to ramp
/// along or the stock over the window already sits within one bite budget of
/// the finished surface. Both make the emission byte-identical to the pre-fix
/// one, so `tests/entry_descent_profile_b2.rs` and
/// `tests/descent_resolution_stability_am10.rs` hold unchanged.
///
/// One hole is left open deliberately: the ramp is reached only where the
/// split gate fires or a plan exists, and a plunge whose preceding rapid is
/// ALREADY within `MIN_SPLIT_MM` of the stock ceiling keeps its descent when
/// no plan is produced. Nothing shipped emits that shape — every generator
/// rapids to `safe_z` first — and the post-simulation `project.entry_load`
/// finding reports it if one ever does.
///
/// This is a thin wrapper over
/// [`optimize_entry_descents_with_provenance`] that discards the
/// provenance mapping — use that function directly when the caller needs
/// to remap spans (e.g. after span construction, mirroring
/// [`crate::geometry::boundary::clip_toolpath_to_boundary_with_provenance`]'s
/// contract).
///
/// Returns the number of entries split (for logging/tests).
pub fn optimize_entry_descents(
    tp: &mut Toolpath,
    stock: Option<&TriDexelStock>,
    fresh_stock_top_z: f64,
    tool_radius: f64,
    cutter: &dyn crate::tool::MillingCutter,
    ramp: Option<&RestEntryRamp>,
) -> usize {
    optimize_entry_descents_with_provenance(tp, stock, fresh_stock_top_z, tool_radius, cutter, ramp)
        .0
}

/// The fresh-stock top: the Z where material stands when no dexel snapshot
/// gives an answer (G-PECKSPLIT, ruling R1).
///
/// `stock_top_z` is the STOCK top in the emission frame. A pinned
/// `heights_top_z` ABOVE it raises the answer; a pinned top BELOW it does
/// not lower it, because material stands up to the stock top. The fallback
/// errs high, which is the safe direction for a clearance.
///
/// Two consumers read this one rule: the entry-descent split
/// (`session/compute.rs`) and every link ceiling
/// (`compute::execute::link_ceiling_for`).
pub fn fresh_stock_top_z(stock_top_z: f64, heights_top_z: f64) -> f64 {
    stock_top_z.max(heights_top_z)
}

/// [`optimize_entry_descents`] at the [`AnnotatedToolpath`] level, under the
/// C1 provenance contract: remaps the spans and hands the mapping to every
/// registered channel through [`Transformed::reconcile`].
///
/// This is the shape the pipeline should call. Three call sites used to
/// hand-roll the same three lines — clip/split, `spans.iter().map(remap)`,
/// then remember to poke the semantic trace — and "remember to" is exactly
/// the convention C1 exists to delete. Returns the split count alongside,
/// because callers log it.
///
/// The `if split_count > 0` guard the call sites used to apply is folded in:
/// a zero-split run reports an identity mapping, which is a no-op for every
/// channel and cheaper to state than to branch on.
pub fn optimize_entry_descents_annotated(
    annotated: AnnotatedToolpath,
    stock: Option<&TriDexelStock>,
    fresh_stock_top_z: f64,
    tool_radius: f64,
    cutter: &dyn crate::tool::MillingCutter,
    ramp: Option<&RestEntryRamp>,
) -> (Transformed, usize) {
    let AnnotatedToolpath {
        mut toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;

    let (split_count, mapping) = optimize_entry_descents_with_provenance(
        &mut toolpath,
        stock,
        fresh_stock_top_z,
        tool_radius,
        cutter,
        ramp,
    );

    let spans = if split_count > 0 {
        spans.iter().map(|s| s.remap(&mapping)).collect()
    } else {
        spans
    };

    (
        Transformed::from_mapping(
            AnnotatedToolpath {
                toolpath,
                spans,
                spans_valid,
                produced,
            },
            mapping,
        ),
        split_count,
    )
}

/// A descent that starts less than this above its split height is not
/// split ([`entry_split_z`]).
const MIN_SPLIT_MM: f64 = 0.5;

/// THE split height of an entry descent: the Z that the rapid goes down to
/// before the plunge at `xy` from `rapid_z` to `plunge_z`. `None`: no split.
///
/// [`optimize_entry_descents`] calls it for each descent. G-LIVELINK: the
/// link stage calls it too, to cost a retract as it runs after the split
/// (`finish::surface_link`).
pub(crate) fn entry_split_z(
    stock: Option<&TriDexelStock>,
    fresh_stock_top_z: f64,
    xy: (f64, f64),
    rapid_z: f64,
    plunge_z: f64,
    tool_radius: f64,
    cutter: &dyn crate::tool::MillingCutter,
) -> Option<f64> {
    // A/M10 — resolution honesty, by model rather than by pad.
    //
    // This used to read `max_top_z_in_disc` (cell-centre columns)
    // and add `2 * cell_size` of slack, because the snapshot's
    // disc-max under-reads material the grid smoothed away: the
    // SAME generated chain measured 0/15/20 rapid collisions at
    // 0.5/0.25/0.1 mm (TP15 RCA, 2026-07-13). A cell-scaled pad
    // is the right shape for a ridge CREST, whose error scales
    // with the cell — and no shape at all for an uncut rib
    // narrower than one cell, which stands at whatever the
    // original stock was, an unbounded distance above the
    // blended reading. Padding could only ever chase that class.
    //
    // `max_conservative_top_z_in_disc` answers the question this
    // code is actually asking — *how high can material be
    // ANYWHERE under the tool* — and answers it as an upper
    // bound that refining the grid can only lower. So the pad is
    // gone: the bound is already conservative, and stacking a
    // heuristic on top of a bound just buys air time back.
    //
    // B2 (2026-08-29, PROGRAMME.md Track B) — *how high can
    // material be* is still the right question for the DECISION,
    // and the wrong one for the HEIGHT. The flat disc models the
    // cutter as a cylinder of `tool_radius`; past its tip a real
    // cutter RISES, so material at lateral offset `r` can only
    // strike it if it stands more than `height_at_radius(r)`
    // above the tip. Reading the disc flat demanded clearance
    // over ridges a tapered flank physically clears, and every
    // millimetre of that surplus was then spent as fed air at
    // plunge rate. Same defect Track A1 fixed for stay-down
    // links, same primitive.
    //
    // The split gate stays on the flat answer verbatim, so the
    // pass fires on exactly the entries it always did; only the
    // target moves, and only downward.
    //
    // G-BOARDRAPID: a descent that ends below the stock bottom keeps its
    // rapid above the bottom, in both reads.
    let limit = stock.map_or(f64::NEG_INFINITY, |s| {
        s.rapid_limit_z(xy.0, xy.1, tool_radius, plunge_z)
    });
    let flat_ceiling = stock
        .and_then(|s| s.max_conservative_top_z_in_disc(xy.0, xy.1, tool_radius))
        .unwrap_or(fresh_stock_top_z)
        .max(limit);
    let z_flat = flat_ceiling + crate::toolpath::PLUNGE_CLEARANCE_MM;
    (z_flat <= rapid_z - MIN_SPLIT_MM && z_flat > plunge_z).then(|| {
        // `min(z_flat)` is belt-and-braces: the profile query is
        // bounded above by the flat one whenever both have an
        // answer, and this also covers the case where the
        // profile query abstains (every visited cell past the
        // envelope) while the flat one did not.
        let z_profile = stock
            .and_then(|s| s.max_clearance_tip_z_for_profile(xy.0, xy.1, tool_radius, cutter))
            .map_or(z_flat, |c| {
                (c.max(limit) + crate::toolpath::PLUNGE_CLEARANCE_MM).min(z_flat)
            });
        // Never rapid to or below the plunge's own target: that
        // would emit a zero-length or inverted feed. Near-dead
        // arm (`h(0) = 0` puts the profile ceiling above the
        // column the plunge lands in whenever it lands in
        // material at all), and the flat target — shipped
        // behaviour — is what stands there.
        if z_profile > plunge_z {
            z_profile
        } else {
            z_flat
        }
    })
}

/// Same as [`optimize_entry_descents`] but also returns the per-input-move
/// provenance mapping — same shape as
/// [`crate::geometry::boundary::clip_toolpath_to_boundary_with_provenance`]'s second
/// return value (`mapping[i]` is the first output move index produced from
/// input move `i`; `mapping[tp.moves.len()]` is the output move count).
///
/// Prefer [`optimize_entry_descents_annotated`] when spans exist: it applies
/// the mapping to them and to every other registered channel for you.
pub fn optimize_entry_descents_with_provenance(
    tp: &mut Toolpath,
    stock: Option<&TriDexelStock>,
    fresh_stock_top_z: f64,
    tool_radius: f64,
    cutter: &dyn crate::tool::MillingCutter,
    ramp: Option<&RestEntryRamp>,
) -> (usize, Vec<usize>) {
    use crate::toolpath::MoveIntent;

    const XY_EPS_MM: f64 = 1e-6;

    let moves = std::mem::take(&mut tp.moves);
    // G-ISOCLIPENTRY: the lap window is read off the moves that FOLLOW the
    // plunge, so the run has to be visible before the list is consumed. Two
    // parallel reads, not a clone of the moves.
    // The move type rides along so the run samples an arc move along the
    // arc, not its chord (G-RAMPCHORD).
    let followers: Vec<(P3, MoveType, MoveIntent)> = moves
        .iter()
        .map(|m| (m.target, m.move_type, m.intent))
        .collect();
    let mut new_moves = Vec::with_capacity(moves.len());
    let mut mapping = Vec::with_capacity(moves.len() + 1);
    let mut splits = 0usize;
    let mut ramped = 0usize;

    let mut input_index = 0usize;
    let mut iter = moves.into_iter().peekable();
    while let Some(rapid) = iter.next() {
        mapping.push(new_moves.len());
        let rapid_index = input_index;
        input_index += 1;

        let rapid_xy = (rapid.target.x, rapid.target.y);
        let rapid_z = rapid.target.z;
        // G-PECKSPLIT: only a genuine approach is split or ramped. A rapid
        // inside an entry sequence (a peck ladder's retract) starts in a
        // column this op has already fed down; see the doc above.
        let is_rapid = rapid.move_type == MoveType::Rapid
            && !column_already_cut(&new_moves, rapid_xy.0, rapid_xy.1, XY_EPS_MM);

        let split_z = is_rapid
            .then(|| iter.peek())
            .flatten()
            .filter(|plunge| {
                // K4: an air lead (`EntryApproach`) splits as it did when
                // it was an `EntryPlunge`.
                matches!(
                    plunge.intent,
                    MoveIntent::EntryPlunge | MoveIntent::EntryApproach
                ) && matches!(plunge.move_type, MoveType::Linear { .. })
                    && (plunge.target.x - rapid_xy.0).abs() < XY_EPS_MM
                    && (plunge.target.y - rapid_xy.1).abs() < XY_EPS_MM
                    && plunge.target.z < rapid_z - 1e-6
            })
            .and_then(|plunge| {
                entry_split_z(
                    stock,
                    fresh_stock_top_z,
                    rapid_xy,
                    rapid_z,
                    plunge.target.z,
                    tool_radius,
                    cutter,
                )
            });

        // G-ISOCLIPENTRY: the same peek, asked a second question. `ramp` is
        // `Some` only on a rest-driven surface-riding pass, so every other
        // caller emits move for move what it always did.
        let ramp_plan = ramp.zip(stock).and_then(|(cfg, snapshot)| {
            let plunge = is_rapid.then(|| iter.peek()).flatten()?;
            if !matches!(
                plunge.intent,
                MoveIntent::EntryPlunge | MoveIntent::EntryApproach
            ) || !matches!(plunge.move_type, MoveType::Linear { .. })
                || (plunge.target.x - rapid_xy.0).abs() >= XY_EPS_MM
                || (plunge.target.y - rapid_xy.1).abs() >= XY_EPS_MM
                || plunge.target.z >= rapid_z - 1e-6
            {
                return None;
            }
            // A generator that already ramps its own entry (pencil) is left
            // alone. Its laps follow the descent, so planning over them would
            // stack a second ladder on the first and read the first ladder's
            // own Z range as standing material.
            if followers
                .get(rapid_index + 2)
                .is_some_and(|&(_, _, intent)| intent == MoveIntent::EntryRamp)
            {
                return None;
            }
            let run = upcoming_run(&followers, rapid_index + 1);
            crate::finish::pencil::plan_entry_ramp(
                &run,
                snapshot,
                cfg.contact_radius_mm,
                rapid_z,
                true,
                crate::tool::body::core_of(cutter),
            )
        });

        new_moves.push(rapid);

        if split_z.is_some() || ramp_plan.is_some() {
            if let Some(z) = split_z {
                new_moves.push(Move {
                    target: P3::new(rapid_xy.0, rapid_xy.1, z),
                    move_type: MoveType::Rapid,
                    intent: MoveIntent::Linking,
                    feed_cap: None,
                });
                splits += 1;
            }
            mapping.push(new_moves.len());
            // Both arms only fire when `iter.peek()` above was `Some`, so the
            // plunge move is guaranteed to exist here.
            if let Some(plunge) = iter.next() {
                input_index += 1;
                match (&ramp_plan, ramp) {
                    (Some(plan), Some(cfg)) => {
                        // The vertical part is AIR by construction: the ladder
                        // starts at the conservative stock ceiling read over
                        // the whole lap window, and `max_conservative_top_z_in_disc`
                        // may only ever err high.
                        let from_z = split_z.unwrap_or(rapid_z);
                        if plan.air_descent_z < from_z - 1e-9 {
                            new_moves.push(Move {
                                target: P3::new(rapid_xy.0, rapid_xy.1, plan.air_descent_z),
                                move_type: MoveType::Linear {
                                    feed_rate: cfg.plunge_rate,
                                },
                                // K4: the air lead above the lap ladder.
                                intent: MoveIntent::EntryApproach,
                                feed_cap: None,
                            });
                        }
                        for point in &plan.points {
                            new_moves.push(Move {
                                target: *point,
                                move_type: MoveType::Linear {
                                    feed_rate: cfg.feed_rate,
                                },
                                intent: MoveIntent::EntryRamp,
                                feed_cap: None,
                            });
                        }
                        // `end_at_start` puts the last lap point on the run's
                        // first point at its own finished Z — the plunge's
                        // target. The plunge is therefore consumed, not
                        // emitted; `mapping` already points this input move at
                        // the first lap move, so the no-drop contract holds.
                        ramped += 1;
                    }
                    _ => new_moves.push(plunge),
                }
            }
        }
    }
    mapping.push(new_moves.len());
    if ramped > 0 {
        tracing::debug!(
            ramped,
            splits,
            "rest-driven entry descents ramped instead of plunged"
        );
    }
    tp.moves = new_moves;
    (splits, mapping)
}

/// G-PECKSPLIT: whether the emitted moves have already cut at `(x, y)` on
/// the way to the move being considered.
///
/// Walks back over the trailing run of `emitted` moves whose target sits at
/// `(x, y)` (within `xy_eps`). A cutting move in that run means the tool is
/// inside an entry sequence or a cut at this column (a peck ladder's
/// inter-peck retract, a retract straight up after a cut), so a rapid from
/// here starts over a column whose floor is standing material. Only rapids in
/// the run (a vertical descent from safe Z, or none at all) is an approach.
/// The run is the moves AT this column only, so the walk is bounded by the
/// ladder's length, not the toolpath's.
fn column_already_cut(emitted: &[Move], x: f64, y: f64, xy_eps: f64) -> bool {
    emitted
        .iter()
        .rev()
        .take_while(|m| (m.target.x - x).abs() < xy_eps && (m.target.y - y).abs() < xy_eps)
        .any(|m| m.move_type.is_cutting())
}

/// Which passes [`apply_lead_in_out`] gives a lead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeadScope {
    /// Every pass that starts with a plunge and ends with a retract.
    EveryPass,
    /// Only a pass that ends where it starts (a closed loop). An open pass
    /// keeps its plunge and retract, so no lead goes past its ends (P1b:
    /// Trace cuts exactly the drawn line).
    ClosedPassesOnly,
}

/// True when move `i` is the last cut of a pass: a fed move that a rapid
/// up of more than 1 mm follows. [`apply_lead_in_out`] puts a lead-out
/// there.
#[expect(clippy::indexing_slicing, reason = "i + 1 < moves.len() checked first")]
fn is_pass_end(moves: &[Move], i: usize) -> bool {
    i + 1 < moves.len()
        && matches!(moves[i].move_type, MoveType::Linear { .. })
        && moves[i + 1].move_type == MoveType::Rapid
        && moves[i + 1].target.z > moves[i].target.z + 1.0
}

/// For each move, true when it is the plunge or the last cut of an OPEN
/// pass. A pass runs from a plunge ([`is_plunge`]) to the next pass end
/// ([`is_pass_end`]). It is open when the last cut does not come back to
/// the plunge point in XY (within [`XY_STATIONARY_EPS_MM`]).
#[expect(clippy::indexing_slicing, reason = "i, j < moves.len() by loop bounds")]
fn open_pass_ends(moves: &[Move]) -> Vec<bool> {
    let mut ends = vec![false; moves.len()];
    for i in 1..moves.len() {
        if !is_plunge(&moves[i - 1], &moves[i]) {
            continue;
        }
        let Some(j) = (i..moves.len()).find(|&j| is_pass_end(moves, j)) else {
            continue;
        };
        let start = moves[i].target;
        let end = moves[j].target;
        if (end.x - start.x).hypot(end.y - start.y) >= XY_STATIONARY_EPS_MM {
            ends[i] = true;
            ends[j] = true;
        }
    }
    ends
}

fn is_plunge(prev: &Move, current: &Move) -> bool {
    if let MoveType::Linear { .. } = current.move_type {
        let dz = current.target.z - prev.target.z;
        let pdx = current.target.x - prev.target.x;
        let pdy = current.target.y - prev.target.y;
        let dxy = (pdx * pdx + pdy * pdy).sqrt();
        // Downward move with negligible XY movement
        dz < -0.1 && dxy < XY_STATIONARY_EPS_MM
    } else {
        false
    }
}

// ---------------------------------------------------------------------------
// Lead-in / Lead-out dressup
// ---------------------------------------------------------------------------

/// Lift the lead plunge target and the lead arc samples to the probe
/// floor (G-RAMPTERRAIN S2). Returns `false` when the probe loses
/// surface contact at any point — the caller then skips the lead
/// insertion and keeps the generator's original moves.
fn lift_lead_points(
    probe: &EntrySurfaceProbe<'_>,
    plunge_target: &mut P3,
    arc_pts: &mut [P3],
) -> bool {
    let Some(floor) = probe.floor_z(plunge_target.x, plunge_target.y) else {
        return false;
    };
    plunge_target.z = plunge_target.z.max(floor);
    lift_arc_points(probe, arc_pts)
}

/// P48 (SAFETY): the points of a lead from `seed` with every chord held
/// over the probe surface (`entry_descent::hold_chords_over_probe`, the
/// owner of the lifted profile of an entry, P40).
///
/// `lift_lead_points` and `lift_arc_points` read the floor at the lead
/// samples only. The chord between two samples was straight. The lead-in
/// has two chords of about one lead radius each (from the plunge end to
/// the first arc point, and from the last arc point to the cut start), and
/// such a chord went through a peak of the model between its ends.
/// Measured on the front relief of the Wanaka job (Scallop, tapered ball
/// R1, lead radius 2): 0.71 mm under the model on 17 mm2; 0.0 mm2 with the
/// leads off.
///
/// The lift keeps the XY of the lead: it raises a point and puts points
/// on a chord. With no probe, and with no chord under the surface, the
/// points come back as they are. The lead door has no core zone
/// (`CoreZone`), so no descent rule runs after the lift.
fn hold_lead_chords(surface: Option<&EntrySurfaceProbe<'_>>, seed: P3, points: Vec<P3>) -> Vec<P3> {
    match surface {
        None => points,
        Some(probe) => {
            entry_descent::hold_chords_over_probe(seed, points, probe, ChordLift::SURFACE_OP, None)
        }
    }
}

/// G-LEADRIM (SAFETY): the points of the lead chord between `from`, a held
/// lead point, and `cut`, a cut point of the generator: the lifted points,
/// then `cut` itself. `None` when the chord hold raises `cut` by more than
/// the chord tolerance: the model stands over the cut point for the cutter
/// of the probe, as at the wall of a pocket. The lead then comes from over
/// the rim, and a move from there to the cut point at its depth goes
/// through the rim (0.6 to 1.6 mm, Steep and Shallow, flat 6 mm). The
/// caller makes no lead and keeps the plunge or the retract of the
/// generator. The lead-in and the lead-out both ask here.
///
/// `cut` ships at its own height (P48): the arc fit and the boundary clip
/// need the cut to start at a point of the generator.
fn lead_chord_to_cut(
    surface: Option<&EntrySurfaceProbe<'_>>,
    from: P3,
    cut: P3,
) -> Option<Vec<P3>> {
    let mut held = hold_lead_chords(surface, from, vec![cut]);
    let raised = held.pop()?;
    if raised.z > cut.z + ChordLift::SURFACE_OP.tolerance_mm {
        return None;
    }
    held.push(cut);
    Some(held)
}

/// Lift arc samples to the probe floor; `false` on lost contact.
fn lift_arc_points(probe: &EntrySurfaceProbe<'_>, arc_pts: &mut [P3]) -> bool {
    for q in arc_pts {
        let Some(floor) = probe.floor_z(q.x, q.y) else {
            return false;
        };
        q.z = q.z.max(floor);
    }
    true
}

/// The feeds (mm/min) of the lead arcs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeadFeeds {
    /// The stated lead-in feed. `None`: the feed of the plunge that the
    /// lead-in replaces.
    pub lead_in: Option<f64>,
    /// The stated lead-out feed. `None`: the feed of the last cut move.
    pub lead_out: Option<f64>,
    /// The op plunge rate: the highest Z rate of a lead move that goes down
    /// (row 58). `f64::INFINITY` is no limit.
    pub plunge_rate: f64,
}

/// Insert arc lead-in and lead-out moves at the start/end of cutting passes.
///
/// A "cutting pass" is a sequence of feed moves at the same Z bounded by
/// rapids or plunges. The lead-in is a quarter-circle arc that approaches
/// the first cut point tangentially (avoiding a witness mark from a direct
/// plunge). The lead-out is a matching arc departing the last cut point.
///
/// `radius` is the arc radius in mm (typically 1-3mm or ~half the tool radius).
///
/// # The side of the arc (P6.0c, SAFETY)
///
/// Each arc turns away from the material that the op states for the pass
/// (`Produced::closed_passes`), and every arc sample must lie on the air
/// side of the pass ring, else the pass keeps its plunge or retract. A pass
/// with material on both sides gets no lead. A pass with no statement gets
/// a left arc under a surface probe and no lead without one. The module
/// `lead_side` holds the rule and the measured defect.
///
/// Lead-in moves replace the original plunge: the old plunge index maps to
/// the inserted prefix arc range, all tagged [`SpanKind::Entry`]. Lead-out
/// moves are emitted *after* the original cut endpoint: the old cut-end move
/// remaps to the union of itself plus the appended arcs, with the suffix
/// tagged [`SpanKind::LeadOut`].
///
/// Hands back the arc insertions under the C1 provenance contract, so
/// channels other than the spans can follow them.
///
/// # Feed overrides (F-040)
///
/// [`LeadFeeds`] holds the stated feeds and their fallbacks: a lead-in is
/// typically slower than the cut for a softer entry, a lead-out faster to
/// clear the chips.
///
/// Row 58 (SAFETY): the lift over the model can put a lead point high over
/// the next one. A lead move that goes down holds the op plunge rate as its
/// Z rate ([`EntryDescentLaw::of_lead`]), with a `feed_cap`. A flat lead and
/// a lead that goes up keep their feed.
///
/// Lead-in moves are tagged [`MoveIntent::LeadIn`](crate::toolpath::MoveIntent::LeadIn) and lead-out moves
/// [`MoveIntent::LeadOut`](crate::toolpath::MoveIntent::LeadOut) so the F-039 modulator (and future analyses)
/// can treat them as user-tuned rather than modulating them.
///
/// `surface` (G-RAMPTERRAIN S2): with a probe, the lead plunge target
/// and every lead arc sample lift to `max(cut_z, floor)` — the lead
/// stays tangential in XY and follows the surface in Z. If the probe
/// loses contact at any lead sample, the insertion for that pass is
/// SKIPPED and the generator's original plunge / retract stays. The same
/// holds when the chord lift raises the cut start or the last cut point
/// (`lead_chord_to_cut`, G-LEADRIM). When
/// no sample lifts, the emitted moves are byte-identical to the
/// probe-less output.
///
/// # `scope` (P1b, geometry selection)
///
/// [`LeadScope::ClosedPassesOnly`] gives a lead only to a pass that ends
/// where it starts (a closed loop). An open pass keeps the generator's
/// plunge and retract, because both lead arcs go past the ends of the
/// drawn path. Trace states this scope through its transform capabilities.
///
/// # `retract_z` (G-ISOCLIPRAPID, 2026-09-09)
///
/// The height of the lead-in's PRE-POSITION rapid — the one move of the
/// manoeuvre that travels in XY, and therefore the only one that has to
/// clear the stock.
///
/// It used to be read from the move before the plunge
/// (`moves[i - 1].target.z`, documented as "the preceding rapid's Z").
/// That move is not always a rapid and not always safe: a stepped pass
/// and a lead-out / lead-in chain both put a CUTTING move there, and an
/// earlier dressup can lower or consume the generator's retract. The
/// lead-in then traversed the work at cutting depth. Measured on the
/// wanaka200 tier-1 islands (`T2_r20_raster_then_r10_iso_islands.toml`,
/// 0.2 mm): one rapid through stock at move 68538, 4.7 mm of lateral
/// travel with both ends at the same sub-stock height.
///
/// `Some(z)` uses the operation's retract plane, which is clear of the
/// stock by construction ([`crate::compute::config::effective_safe_z`]
/// floors it at `stock_top + SAFE_Z_CLEARANCE_MM`). It is the only
/// height available at this layer that is: the surface probe answers
/// about the MODEL, which on a rest-driven pass sits BELOW the material
/// — the same lesson G-ISOCLIPENTRY records.
///
/// `None` means the caller holds no retract plane (the tests that build a
/// synthetic toolpath): the inherited height stands, which is what this
/// dressup always did. The one production caller,
/// `compute::execute::apply_dressups`, passes its own `safe_z`.
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub fn apply_lead_in_out(
    annotated: AnnotatedToolpath,
    radius: f64,
    feeds: LeadFeeds,
    surface: Option<&EntrySurfaceProbe<'_>>,
    retract_z: Option<f64>,
    scope: LeadScope,
) -> Transformed {
    let AnnotatedToolpath {
        toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;
    let mut result = Toolpath::new();
    let moves = &toolpath.moves;
    if moves.is_empty() {
        return Transformed::index_preserving(AnnotatedToolpath {
            toolpath: result,
            spans,
            spans_valid,
            produced,
        });
    }
    // The plunge and the last cut of each open pass, when the scope keeps
    // leads off open passes.
    let open_pass_ends = match scope {
        LeadScope::EveryPass => None,
        LeadScope::ClosedPassesOnly => Some(open_pass_ends(moves)),
    };
    let no_lead_at = |i: usize| open_pass_ends.as_ref().is_some_and(|ends| ends[i]);

    let mut old_to_new: Vec<Option<std::ops::Range<usize>>> = Vec::with_capacity(moves.len());
    let mut entry_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut leadout_ranges: Vec<std::ops::Range<usize>> = Vec::new();

    // Where the last emitted lead-out arc left the tool, and the cut endpoint
    // it departed from. Consumed by the very next move — see the retract
    // rewrite below.
    let mut lead_out_landed: Option<(P3, P3)> = None;

    let mut i = 0;
    while i < moves.len() {
        // ── The retract must retract from where the tool IS ──────────────
        //
        // A lead-out arc is INSERTED between the last cut and the pass's
        // closing rapid, so a rapid that was emitted at the cut endpoint —
        // a pure vertical lift when the generator wrote it — becomes a
        // diagonal rapid travelling BACKWARDS across the surface it has just
        // finished, while climbing to safe Z. Over a feature taller than the
        // climb at that XY, that is a rapid through stock.
        //
        // Found 2026-08-06 by F2: sharpening scallop's coverage guard moved
        // the last fragment of the corrugated A/M7 fixture from a corner to
        // the plate centre, and the same closing retract that had always
        // been diagonal started clipping a ridge — `scallop_intra_pass_
        // relink_am7::no_new_collisions_at_the_finest_resolution`, 0 -> 1
        // rapid collision at 0.1 mm. The retract was latent, not new: the
        // relinker emits it at the FRAGMENT exit (`surface_link.rs`'s
        // trailing `rapid_to_with_intent`), which this dressup then makes
        // stale by appending the arc.
        //
        // The repair is narrow on purpose: only a rapid that lands exactly
        // on the cut endpoint the arc just departed from is rewritten, and
        // only in XY, to the arc's own endpoint. That turns it back into the
        // pure vertical lift it was written as. A rapid heading anywhere
        // else is a real traverse and is left alone.
        if let Some((cut_end, arc_end)) = lead_out_landed.take()
            && moves[i].move_type == MoveType::Rapid
            && moves[i].target.z > cut_end.z
            && (moves[i].target.x - cut_end.x).abs() < LEAD_OUT_RETRACT_EPS_MM
            && (moves[i].target.y - cut_end.y).abs() < LEAD_OUT_RETRACT_EPS_MM
        {
            let new_idx = result.moves.len();
            let mut lifted = moves[i].clone();
            lifted.target = P3::new(arc_end.x, arc_end.y, moves[i].target.z);
            result.moves.push(lifted);
            old_to_new.push(Some(new_idx..new_idx + 1));
            i += 1;
            continue;
        }

        // Detect the start of a cutting pass: a plunge (downward feed) followed
        // by horizontal feed moves at the same Z.
        if i > 0 && is_plunge(&moves[i - 1], &moves[i]) && !no_lead_at(i) {
            let cut_z = moves[i].target.z;
            let plunge_end = moves[i].target;

            // Find next horizontal cutting move to determine lead-in direction
            if let Some(first_cut_idx) = (i + 1..moves.len()).find(|&j| {
                matches!(moves[j].move_type, MoveType::Linear { .. })
                    && (moves[j].target.z - cut_z).abs() < Z_LEVEL_EPS_MM
            }) {
                let cut_dir_x = moves[first_cut_idx].target.x - plunge_end.x;
                let cut_dir_y = moves[first_cut_idx].target.y - plunge_end.y;
                let cut_dir_len = (cut_dir_x * cut_dir_x + cut_dir_y * cut_dir_y).sqrt();

                // P6.0c: the side of the arc is the side away from the
                // material the op states for this pass (`lead_side`).
                let ring_end = (i..moves.len())
                    .find(|&k| moves[k].move_type == MoveType::Rapid)
                    .unwrap_or(moves.len());
                if cut_dir_len > 0.1
                    && let Some(lead) = lead_side::pass_lead(
                        moves,
                        i,
                        i..ring_end,
                        &produced.closed_passes,
                        surface.is_some(),
                    )
                {
                    let ux = cut_dir_x / cut_dir_len;
                    let uy = cut_dir_y / cut_dir_len;

                    // Lead-in: approach from the side, quarter-circle arc
                    // Start point is offset perpendicular to cut direction
                    let (perp_x, perp_y) = lead.turn.normal(ux, uy);
                    let lead_start = P3::new(
                        plunge_end.x + perp_x * radius - ux * radius,
                        plunge_end.y + perp_y * radius - uy * radius,
                        cut_z,
                    );

                    let plunge_rate = match moves[i].move_type {
                        MoveType::Linear { feed_rate } => feed_rate,
                        // K4 owns this value.
                        MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => 500.0,
                    };
                    // F-040: lead-in uses the dressup's override feed if set,
                    // otherwise falls back to the plunge feed (pre-F-040 default).
                    let li_feed = feeds.lead_in.unwrap_or(plunge_rate);

                    // F-040a: classic lead-in geometry — pre-position rapid
                    // over `lead_start` at safe-Z (read from the preceding
                    // rapid's Z), then pure-Z plunge straight down at
                    // `plunge_rate`, THEN tangent arc into the cut at
                    // `li_feed`. Pre-F-040a behaviour was a diagonal feed
                    // from `(cut_start.xy, safe_z)` to `(lead_start.xy, cut_z)`
                    // followed by the arc — geometrically a slanted plunge,
                    // not a tangent entry. The classic shape matches
                    // production CAM (Fusion HSM / Mastercam) and is what
                    // operators expect when they enable lead_in_out.
                    // G-ISOCLIPRAPID: the pre-position rapid travels in XY,
                    // so it belongs at the operation's retract plane. The
                    // inherited height is kept only where the caller holds no
                    // plane to offer, and it is never LOWERED below one the
                    // caller does offer.
                    let safe_z = match retract_z {
                        Some(plane) => plane.max(moves[i - 1].target.z),
                        None => moves[i - 1].target.z,
                    };

                    // Plan the whole lead before emitting anything, so
                    // the surface probe can lift or veto it
                    // (G-RAMPTERRAIN S2).
                    // Arc from lead_start to plunge_end (quarter circle)
                    let arc_steps = 8;
                    let mut arc_pts: Vec<P3> = Vec::with_capacity(arc_steps);
                    for s in 1..=arc_steps {
                        let t = s as f64 / arc_steps as f64;
                        let angle = std::f64::consts::FRAC_PI_2 * t;
                        let (sin_a, cos_a) = angle.sin_cos();
                        let ax = plunge_end.x + perp_x * radius * (1.0 - sin_a)
                            - ux * radius * (1.0 - cos_a);
                        let ay = plunge_end.y + perp_y * radius * (1.0 - sin_a)
                            - uy * radius * (1.0 - cos_a);
                        arc_pts.push(P3::new(ax, ay, cut_z));
                    }
                    let mut plunge_target = lead_start;
                    // P6.0c: every sample on the air side of the pass ring,
                    // else no lead (a concave start corner).
                    let in_air = lead
                        .air
                        .as_ref()
                        .is_none_or(|air| air.holds(&[lead_start]) && air.holds(&arc_pts));
                    let lead_ok = in_air
                        && match surface {
                            None => true,
                            Some(probe) => {
                                lift_lead_points(probe, &mut plunge_target, &mut arc_pts)
                            }
                        };

                    // P48: each chord of the lead holds the leave over the
                    // probe surface, from the plunge end on.
                    let planned = lead_ok.then(|| {
                        let arc_pts = hold_lead_chords(surface, plunge_target, arc_pts);
                        // P48: the chord from the lead to the cut start
                        // (`plunge_end`, the point of the generator) is a
                        // chord of the lead too. The lifted points of the
                        // chord ship, then the cut start itself, so the
                        // first cut move starts at a point of the
                        // generator. A chord to the first cut point gave a
                        // lifted point before the cut start, the arc fit
                        // began a cut arc there, and the boundary clip
                        // drops an arc with one end outside
                        // (`steep_shallow/rest_regions`: the cut became a
                        // straight plunge into the rest stock).
                        // G-LEADRIM: `None` when no safe chord reaches the
                        // cut start.
                        let closing = match (surface, arc_pts.last()) {
                            (Some(_), Some(&from)) if from != plunge_end => {
                                lead_chord_to_cut(surface, from, plunge_end)
                            }
                            (None | Some(_), None | Some(_)) => Some(Vec::new()),
                        };
                        closing.map(|closing| (arc_pts, closing))
                    });
                    if let Some((arc_pts, closing)) = planned.flatten() {
                        let entry_start = result.moves.len();
                        // Move 0 (G-ISOCLIPRAPID): LIFT before traversing.
                        // Where the tool is still down in the cut, going
                        // straight to `(lead_start.xy, safe_z)` is a rising
                        // DIAGONAL out of the material — safe once the post
                        // splits it (`gcode::program_builder::push_rapid`
                        // retracts first on a rising rapid) but a strike to
                        // every reader of the IR, including
                        // `collision::RapidClearanceCheck`, whose pure-vertical
                        // exemption a diagonal does not get. Emitting the lift
                        // here makes the stored motion say what the machine
                        // does. Skipped when the tool already stands at or
                        // above `safe_z`, so nothing moves where nothing has to.
                        let here = moves[i - 1].target;
                        if safe_z > here.z + 1e-9 {
                            result.rapid_to_with_intent(
                                P3::new(here.x, here.y, safe_z),
                                crate::toolpath::MoveIntent::Retract,
                            );
                        }
                        // Move 1: pre-position rapid at safe_z above lead_start.
                        result.rapid_to_with_intent(
                            P3::new(lead_start.x, lead_start.y, safe_z),
                            crate::toolpath::MoveIntent::LeadIn,
                        );
                        // Move 2: pure-Z plunge down to the lifted target.
                        // Tagged as EntryPlunge so engagement metrics +
                        // modulation treat it as a plunge, not a lead-in arc.
                        result.feed_to_with_intent(
                            plunge_target,
                            plunge_rate,
                            crate::toolpath::MoveIntent::EntryPlunge,
                        );
                        // P48: the lifted points of the chord into the first
                        // cut are lead moves. A cut label on them puts
                        // points that the generator did not make into the
                        // cut population (`scallop_intra_pass_relink_am7`).
                        // Row 58: a lifted point can be high over the next.
                        let mut points = arc_pts;
                        points.extend(closing);
                        EntryDescentLaw::of_lead(li_feed, feeds.plunge_rate).feed(
                            &mut result,
                            plunge_target,
                            &points,
                            crate::toolpath::MoveIntent::LeadIn,
                        );
                        let entry_end = result.moves.len();
                        if entry_end > entry_start {
                            old_to_new.push(Some(entry_start..entry_end));
                            entry_ranges.push(entry_start..entry_end);
                        } else {
                            old_to_new.push(None);
                        }

                        i += 1;
                        continue;
                    }
                    // Probe lost surface contact along the lead, a sample
                    // left the air side, or the lead cannot reach the cut
                    // start (G-LEADRIM): keep the generator's original
                    // plunge (fall through to the plain copy below).
                }
            }
        }

        // Detect end of a cutting pass: feed at cut_z followed by retract (rapid up)
        if is_pass_end(moves, i) && !no_lead_at(i) {
            let cut_z = moves[i].target.z;
            let cut_end = moves[i].target;

            // Find the direction of the last cutting segment
            if i > 0 {
                let prev = moves[i - 1].target;
                let dir_x = cut_end.x - prev.x;
                let dir_y = cut_end.y - prev.y;
                let dir_len = (dir_x * dir_x + dir_y * dir_y).sqrt();

                // P6.0c: the pass that ends here, back to its last rapid.
                let ring_start = (0..i)
                    .rev()
                    .find(|&k| moves[k].move_type == MoveType::Rapid)
                    .map_or(0, |k| k + 1);
                if dir_len > 0.1
                    && (prev.z - cut_z).abs() < Z_LEVEL_EPS_MM
                    && let Some(lead) = lead_side::pass_lead(
                        moves,
                        i,
                        ring_start..i + 1,
                        &produced.closed_passes,
                        surface.is_some(),
                    )
                {
                    let ux = dir_x / dir_len;
                    let uy = dir_y / dir_len;
                    let (perp_x, perp_y) = lead.turn.normal(ux, uy);

                    let cut_feed_rate = match moves[i].move_type {
                        MoveType::Linear { feed_rate } => feed_rate,
                        // K4 owns this value.
                        MoveType::Rapid | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                            1000.0
                        }
                    };
                    // F-040: lead-out uses the dressup's override feed if set,
                    // otherwise falls back to the cut-pass's feed rate.
                    let lo_feed = feeds.lead_out.unwrap_or(cut_feed_rate);

                    // Plan the lead-out arc before emitting anything,
                    // so the surface probe can lift or veto it
                    // (G-RAMPTERRAIN S2).
                    let arc_steps = 8;
                    let mut lo_pts: Vec<P3> = Vec::with_capacity(arc_steps);
                    for s in 1..=arc_steps {
                        let t = s as f64 / arc_steps as f64;
                        let angle = std::f64::consts::FRAC_PI_2 * t;
                        let (sin_a, cos_a) = angle.sin_cos();
                        let ax = cut_end.x + ux * radius * sin_a + perp_x * radius * (1.0 - cos_a);
                        let ay = cut_end.y + uy * radius * sin_a + perp_y * radius * (1.0 - cos_a);
                        lo_pts.push(P3::new(ax, ay, cut_z));
                    }
                    let in_air = lead.air.as_ref().is_none_or(|air| air.holds(&lo_pts));
                    let lead_out_ok = in_air
                        && match surface {
                            None => true,
                            Some(probe) => lift_arc_points(probe, &mut lo_pts),
                        };
                    // G-LEADRIM: the first chord leaves from the cut end at
                    // its own height, so that end must not need a lift.
                    let lead_out_ok = lead_out_ok
                        && lo_pts
                            .first()
                            .is_some_and(|&q| lead_chord_to_cut(surface, q, cut_end).is_some());
                    // P48: each chord of the lead-out holds the leave over
                    // the probe surface.
                    let lo_pts = if lead_out_ok {
                        hold_lead_chords(surface, cut_end, lo_pts)
                    } else {
                        lo_pts
                    };
                    // P48: the retract rewrite below lifts the tool from the
                    // arc end to the Z of the closing rapid. An arc end at
                    // or above that Z makes the rapid a descent onto the
                    // model, so such a pass keeps its retract.
                    let lead_out_ok = lead_out_ok
                        && lo_pts
                            .last()
                            .is_some_and(|end| end.z < moves[i + 1].target.z);
                    if !lead_out_ok {
                        // Probe lost surface contact along the lead-out, a
                        // sample left the air side (P6.0c), the model stands
                        // over the cut end (G-LEADRIM), or the arc ends above
                        // the retract (P48): keep the generator's original
                        // retract (fall through to the plain copy below).
                        let new_idx = result.moves.len();
                        result.moves.push(moves[i].clone());
                        old_to_new.push(Some(new_idx..new_idx + 1));
                        i += 1;
                        continue;
                    }

                    // Emit the original cut endpoint
                    let cut_idx = result.moves.len();
                    result.moves.push(moves[i].clone());

                    // Lead-out: quarter-circle arc departing tangentially
                    let lo_start = result.moves.len();
                    EntryDescentLaw::of_lead(lo_feed, feeds.plunge_rate).feed(
                        &mut result,
                        cut_end,
                        &lo_pts,
                        crate::toolpath::MoveIntent::LeadOut,
                    );
                    let lo_end = result.moves.len();
                    // Remember where the arc left the tool, so a closing
                    // rapid still aimed at `cut_end` can be lifted from HERE
                    // instead of travelling back across the finished surface.
                    if let Some(last) = result.moves.last() {
                        lead_out_landed = Some((cut_end, last.target));
                    }
                    // The old cut-end move covers cut_idx..lo_end (itself plus
                    // the appended lead-out arc).
                    old_to_new.push(Some(cut_idx..lo_end));
                    if lo_end > lo_start {
                        leadout_ranges.push(lo_start..lo_end);
                    }

                    i += 1;
                    continue;
                }
            }
        }

        let new_idx = result.moves.len();
        result.moves.push(moves[i].clone());
        old_to_new.push(Some(new_idx..new_idx + 1));
        i += 1;
    }

    let new_n_moves = result.moves.len();
    let remap = MoveRemap { old_to_new };
    let new_spans = if spans_valid {
        let mut remapped = remap.remap_spans(&spans, new_n_moves);
        for r in entry_ranges {
            remapped.push(Span::new(r.start, r.end, SpanKind::Entry));
        }
        for r in leadout_ranges {
            remapped.push(Span::new(r.start, r.end, SpanKind::LeadOut));
        }
        remapped
    } else {
        spans
    };

    Transformed::from_remap(
        AnnotatedToolpath {
            toolpath: result,
            spans: new_spans,
            spans_valid,
            produced,
        },
        remap,
    )
}

// ---------------------------------------------------------------------------
// Dogbone / overcut dressup
// ---------------------------------------------------------------------------

/// Insert dogbone overcuts at inside corners of a toolpath.
///
/// At each corner sharper than `max_angle_deg`, a small extension is cut
/// along the corner bisector so that a mating part with a sharp corner can
/// fit into the CNC-cut pocket. The overcut distance is `tool_radius`,
/// creating a clearance notch at each inside corner.
///
/// Only operates on consecutive linear feed moves at the same Z.
///
/// The corner move at old index `i` remaps to the union of itself plus the
/// (overcut, return) pair appended after it. Each inserted overcut+return
/// pair is tagged with [`SpanKind::DressupArtifact`] (label `"dogbone"`).
///
/// Hands back the overcut insertions under the C1 provenance contract, so
/// channels other than the spans can follow them.
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub fn apply_dogbones(
    annotated: AnnotatedToolpath,
    tool_radius: f64,
    max_angle_deg: f64,
) -> Transformed {
    let AnnotatedToolpath {
        toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;
    let max_angle_rad = max_angle_deg.to_radians();
    let mut result = Toolpath::new();

    let moves = &toolpath.moves;
    if moves.len() < 3 {
        // Pass-through with whatever spans were provided.
        return Transformed::index_preserving(AnnotatedToolpath {
            toolpath,
            spans,
            spans_valid,
            produced,
        });
    }

    let mut old_to_new: Vec<Option<std::ops::Range<usize>>> = Vec::with_capacity(moves.len());
    let mut dogbone_ranges: Vec<std::ops::Range<usize>> = Vec::new();

    // First move (always emitted as-is).
    let first_idx = result.moves.len();
    result.moves.push(moves[0].clone());
    old_to_new.push(Some(first_idx..first_idx + 1));

    for i in 1..moves.len() - 1 {
        let corner_idx = result.moves.len();
        result.moves.push(moves[i].clone());

        // Only process consecutive linear feed moves at the same Z
        let is_linear = |m: &Move| matches!(m.move_type, MoveType::Linear { .. });
        let mut emitted_overcut = false;

        if is_linear(&moves[i - 1]) && is_linear(&moves[i]) && is_linear(&moves[i + 1]) {
            let a = moves[i - 1].target;
            let b = moves[i].target;
            let c = moves[i + 1].target;

            // Must be at same Z (cutting depth)
            if (a.z - b.z).abs() <= Z_LEVEL_EPS_MM && (b.z - c.z).abs() <= Z_LEVEL_EPS_MM {
                let v1x = b.x - a.x;
                let v1y = b.y - a.y;
                let v2x = c.x - b.x;
                let v2y = c.y - b.y;
                let len1 = (v1x * v1x + v1y * v1y).sqrt();
                let len2 = (v2x * v2x + v2y * v2y).sqrt();

                if len1 >= 1e-10 && len2 >= 1e-10 {
                    let u1x = v1x / len1;
                    let u1y = v1y / len1;
                    let u2x = v2x / len2;
                    let u2y = v2y / len2;

                    let dot = u1x * u2x + u1y * u2y;
                    let angle = dot.clamp(-1.0, 1.0).acos();

                    if angle >= (std::f64::consts::PI - max_angle_rad) {
                        let bx = -u1x + u2x;
                        let by = -u1y + u2y;
                        let blen = (bx * bx + by * by).sqrt();

                        if blen >= 1e-10 {
                            let dx = -(bx / blen);
                            let dy = -(by / blen);

                            let feed_rate = match moves[i].move_type {
                                MoveType::Linear { feed_rate } => feed_rate,
                                // K4 owns this value.
                                MoveType::Rapid
                                | MoveType::ArcCW { .. }
                                | MoveType::ArcCCW { .. } => 1000.0,
                            };

                            let overcut_x = b.x + dx * tool_radius;
                            let overcut_y = b.y + dy * tool_radius;
                            let overcut_start = result.moves.len();
                            // B11: the overcut cuts as the corner cuts, so
                            // it carries the corner's intent.
                            let intent = moves[i].intent;
                            result.feed_to_with_intent(
                                P3::new(overcut_x, overcut_y, b.z),
                                feed_rate,
                                intent,
                            );
                            result.feed_to_with_intent(b, feed_rate, intent);
                            let overcut_end = result.moves.len();
                            // C38 §15: and the corner's feed cap.
                            for m in result.moves.iter_mut().skip(overcut_start) {
                                m.feed_cap = moves[i].feed_cap;
                            }
                            dogbone_ranges.push(overcut_start..overcut_end);
                            emitted_overcut = true;
                        }
                    }
                }
            }
        }

        // Old corner move at index i remaps to corner_idx, optionally extended
        // through the appended overcut pair.
        let new_end = if emitted_overcut {
            result.moves.len()
        } else {
            corner_idx + 1
        };
        old_to_new.push(Some(corner_idx..new_end));
    }

    // Last move (always emitted as-is).
    let last_old = moves.len() - 1;
    let last_new = result.moves.len();
    result.moves.push(moves[last_old].clone());
    old_to_new.push(Some(last_new..last_new + 1));

    let new_n_moves = result.moves.len();
    let remap = MoveRemap { old_to_new };
    let new_spans = if spans_valid {
        let mut remapped = remap.remap_spans(&spans, new_n_moves);
        for r in dogbone_ranges {
            remapped
                .push(Span::new(r.start, r.end, SpanKind::DressupArtifact).with_label("dogbone"));
        }
        remapped
    } else {
        spans
    };

    Transformed::from_remap(
        AnnotatedToolpath {
            toolpath: result,
            spans: new_spans,
            spans_valid,
            produced,
        },
        remap,
    )
}

// ---------------------------------------------------------------------------
// Link-vs-Retract dressup
// ---------------------------------------------------------------------------

/// Parameters for the link-move optimization.
pub struct LinkMoveParams {
    /// Maximum XY distance between passes to replace retract with direct feed.
    /// Default: 3× tool_diameter.
    pub max_link_distance: f64,
    /// Feed rate for link moves (mm/min).
    pub link_feed_rate: f64,
    /// Z threshold: moves to Z at or above this are considered rapids/retracts.
    pub safe_z_threshold: f64,
    /// Cutter radius (mm), used by [`bridge_corridor_is_swept`] to decide
    /// whether a candidate link bridge crosses only ground this toolpath has
    /// already cut. See that function's doc comment for why this replaced
    /// the earlier distance/Z-only guard.
    pub tool_radius: f64,
}

/// Replace short retract→rapid→plunge sequences with direct feed moves.
///
/// Detects 3-move windows of (retract to safe_z, rapid reposition, plunge to cut_z)
/// where the XY distance is short, and replaces them with a single feed move.
///
/// Safety rules:
/// - Never links the first entry (tool hasn't cut yet)
/// - Only links when cut Z before and after are within 0.1mm (same depth level)
/// - max_link_distance caps risk
/// - **Never links across a `RapidOrderBarrier` or `DepthPass` boundary** — the
///   wanaka safety guarantee. If the linked window would erase a barrier, the
///   3-move sequence is preserved as-is.
/// - **Never emits a bridge whose straight-line corridor crosses uncut
///   ground** — see [`bridge_corridor_is_swept`]. This is the fix for a
///   measured defect (Face/Inlay/VCarve/discrete-Scallop gouges); see that
///   function's doc comment and `tests/capability_link_moves_safety.rs`.
///
/// Spans on the input are remapped through the transform, and a `LinkBridge`
/// span is appended for each inserted bridge. `spans_valid` is preserved.
///
/// Hands back the retract-triple → bridge collapse under the C1 provenance
/// contract, so channels other than the spans can follow it.
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub fn apply_link_moves(annotated: AnnotatedToolpath, params: &LinkMoveParams) -> Transformed {
    // Barriers we must not collapse across. A barrier at index `b` sits before
    // moves[b]; collapsing the window (i, i+1, i+2) into one bridge erases the
    // gap between i and i+3 — so any barrier at i+1 or i+2 must block the link.
    // (A barrier at i is *before* the link and is preserved by the remap.)
    let barriers: std::collections::BTreeSet<usize> = if annotated.spans_valid {
        annotated.rapid_order_barriers().into_iter().collect()
    } else {
        std::collections::BTreeSet::new()
    };

    let AnnotatedToolpath {
        toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;
    let moves = &toolpath.moves;
    if moves.len() < 4 {
        return Transformed::index_preserving(AnnotatedToolpath {
            toolpath,
            spans,
            spans_valid,
            produced,
        });
    }

    let mut result = Toolpath::new();
    let mut old_to_new: Vec<Option<std::ops::Range<usize>>> = Vec::with_capacity(moves.len());
    let mut bridge_positions: Vec<usize> = Vec::new();

    let mut i = 0;
    let mut has_cut = false;

    while i < moves.len() {
        let m = &moves[i];

        if !has_cut {
            if matches!(m.move_type, MoveType::Linear { .. })
                && m.target.z < params.safe_z_threshold - 1.0
            {
                has_cut = true;
            }
            let new_idx = result.moves.len();
            result.moves.push(m.clone());
            old_to_new.push(Some(new_idx..new_idx + 1));
            i += 1;
            continue;
        }

        let blocked_by_barrier = barriers.contains(&(i + 1)) || barriers.contains(&(i + 2));

        if !blocked_by_barrier
            && i + 2 < moves.len()
            && m.move_type == MoveType::Rapid
            && m.target.z >= params.safe_z_threshold - 0.1
            && moves[i + 1].move_type == MoveType::Rapid
            && moves[i + 1].target.z >= params.safe_z_threshold - 0.1
            && matches!(moves[i + 2].move_type, MoveType::Linear { .. })
            && moves[i + 2].target.z < params.safe_z_threshold - 1.0
        {
            let plunge_target = moves[i + 2].target;

            let prev_cut_z = result
                .moves
                .iter()
                .rev()
                .find(|mv| {
                    matches!(mv.move_type, MoveType::Linear { .. })
                        && mv.target.z < params.safe_z_threshold - 1.0
                })
                .map(|mv| mv.target.z);

            if let Some(prev_z) = prev_cut_z
                && (prev_z - plunge_target.z).abs() < LINK_Z_MATCH_TOL
                && let Some(prev) = result.moves.last().map(|mv| mv.target)
            {
                let dx = moves[i + 1].target.x - prev.x;
                let dy = moves[i + 1].target.y - prev.y;
                let dist = (dx * dx + dy * dy).sqrt();

                if dist < params.max_link_distance {
                    // GOUGE FIX: don't just check distance/Z — verify the
                    // straight bridge crosses only ground this toolpath has
                    // already cut. See `bridge_corridor_is_swept`'s doc
                    // comment for the four measured gouges this closes
                    // (Face 9.21mm, Inlay 8.21mm, VCarve 5.78mm, discrete
                    // Scallop 9.71mm) and why `prior_stock` can't be used
                    // for this check instead.
                    if bridge_corridor_is_swept(
                        &result.moves,
                        prev,
                        plunge_target,
                        params.tool_radius,
                        LINK_Z_MATCH_TOL,
                    ) {
                        let bridge_idx = result.moves.len();
                        // B11: a stay-down bridge is a fed link.
                        result.feed_to_with_intent(
                            plunge_target,
                            params.link_feed_rate,
                            crate::toolpath::MoveIntent::Linking,
                        );
                        bridge_positions.push(bridge_idx);
                        let r = bridge_idx..bridge_idx + 1;
                        old_to_new.push(Some(r.clone()));
                        old_to_new.push(Some(r.clone()));
                        old_to_new.push(Some(r));
                        i += 3;
                        continue;
                    }
                    tracing::debug!(
                        from_x = prev.x,
                        from_y = prev.y,
                        from_z = prev.z,
                        to_x = plunge_target.x,
                        to_y = plunge_target.y,
                        to_z = plunge_target.z,
                        tool_radius = params.tool_radius,
                        "apply_link_moves: refusing link bridge — corridor is not \
                         fully covered by already-cut material at this Z; keeping \
                         the retract/rapid/plunge triple instead"
                    );
                }
            }
        }

        let new_idx = result.moves.len();
        result.moves.push(m.clone());
        old_to_new.push(Some(new_idx..new_idx + 1));
        i += 1;
    }

    let new_n_moves = result.moves.len();
    let remap = MoveRemap { old_to_new };
    let new_spans = if spans_valid {
        let mut remapped = remap.remap_spans(&spans, new_n_moves);
        for pos in bridge_positions {
            remapped.push(Span::new(pos, pos + 1, SpanKind::LinkBridge));
        }
        remapped
    } else {
        spans
    };

    Transformed::from_remap(
        AnnotatedToolpath {
            toolpath: result,
            spans: new_spans,
            spans_valid,
            produced,
        },
        remap,
    )
}

// ---------------------------------------------------------------------------
// Air-cut filter dressup
// ---------------------------------------------------------------------------

/// A4: how deep a toolpath's CUTTING geometry gets into a reference stock,
/// and how many positions that verdict rests on.
///
/// Report-only. Nothing gates on it, and the operation is not refused —
/// see [`reference_engagement_of_cutting_moves`].
///
/// Stays `pub`: `reference_engagement_of_cutting_moves` returns it, so a
/// crate-private form raises `private_interfaces` (S29, 2026-09-16).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReferenceEngagement {
    /// Deepest the tip reached below the reference surface, mm. `<= 0` means
    /// it never got under the surface at all, so the pass can remove nothing.
    pub deepest_mm: f64,
    /// Positions sampled. `0` = nothing was measured (no cutting moves, or
    /// none of them landed on the grid) — which is NOT a zero depth, and
    /// callers must not read it as one.
    pub sampled_positions: usize,
}

/// Walk every cutting move of `toolpath` against `stock` and report the
/// deepest the tip got below its surface.
///
/// Sampled along the swept path at the stock grid's own cell size, exactly
/// as [`swept_path_is_all_air`] does and for the same reason: a move whose
/// ENDS are both above the surface can still plough through it in the
/// middle, and an endpoint-only reading is biased in one direction (always
/// toward "nothing here").
///
/// The tip column only, not a disc under the whole cutter. That is a stated
/// limit, not an oversight: material inside the cutter's radius sits above
/// the tip by the tool's own profile, so a disc-max reads positive on any
/// curved surface and the measure would never be able to say "nothing". The
/// price is that a pass which removes material ONLY under its flank —
/// nothing a 3-axis surface-following pass does — reads as zero.
#[must_use]
pub fn reference_engagement_of_cutting_moves(
    toolpath: &Toolpath,
    stock: &TriDexelStock,
    cutter: &dyn crate::tool::MillingCutter,
) -> ReferenceEngagement {
    let step = stock.z_grid.cell_size.max(1.0e-6);
    let mut deepest = f64::NEG_INFINITY;
    let mut sampled = 0usize;
    let mut arc_buf: Vec<P3> = Vec::new();

    let sample = |p: &P3, deepest: &mut f64, sampled: &mut usize| {
        if let Some(depth) = material_above_cutter(stock, cutter, p.x, p.y, p.z) {
            *sampled += 1;
            if depth > *deepest {
                *deepest = depth;
            }
        }
    };

    for (i, m) in toolpath.moves.iter().enumerate() {
        if m.move_type == MoveType::Rapid {
            continue;
        }
        let prev = i
            .checked_sub(1)
            .and_then(|k| toolpath.moves.get(k))
            .map(|p| p.target);
        let Some(prev) = prev else {
            sample(&m.target, &mut deepest, &mut sampled);
            continue;
        };
        match m.move_type {
            MoveType::ArcCW { i: ci, j: cj, .. } | MoveType::ArcCCW { i: ci, j: cj, .. } => {
                let clockwise = matches!(m.move_type, MoveType::ArcCW { .. });
                crate::geometry::arc_util::linearize_arc_into(
                    &mut arc_buf,
                    prev,
                    m.target,
                    ci,
                    cj,
                    clockwise,
                    step,
                );
                for p in &arc_buf {
                    sample(p, &mut deepest, &mut sampled);
                }
            }
            MoveType::Rapid | MoveType::Linear { .. } => {
                let (dx, dy, dz) = (
                    m.target.x - prev.x,
                    m.target.y - prev.y,
                    m.target.z - prev.z,
                );
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                let steps = crate::util::steps::steps(len, step).unwrap_or(0).max(1);
                for k in 0..=steps {
                    let t = k as f64 / steps as f64;
                    sample(
                        &P3::new(prev.x + dx * t, prev.y + dy * t, prev.z + dz * t),
                        &mut deepest,
                        &mut sampled,
                    );
                }
            }
        }
    }

    ReferenceEngagement {
        deepest_mm: if sampled == 0 { 0.0 } else { deepest },
        sampled_positions: sampled,
    }
}

/// What the air-cut filter times an air run with: the feed through it
/// against a retract bridge over it ([`crate::machine::kinematics::retract_saves_time`]).
///
/// MEASURED CONTEXT (2026-08-03, `planning/unified_v3_design.md` §10): the
/// filter used to bridge EVERY air run regardless of length. Each bridge is
/// a retract to `safe_z`, a traverse, and a descent — on wanaka ×2 roughly
/// 35 mm of travel — so skipping a 2 mm sliver of air costs ~17× the
/// distance it saves. Operator ruling 2026-10-15: a bridge replaces an air
/// run only when it is the faster of the two.
#[derive(Debug, Clone, Copy)]
pub struct AirBridgeTiming<'a> {
    /// The operation's cutting feed (mm/min): the feed through an air run.
    pub feed_rate_mm_min: f64,
    /// The machine envelope (`MachineProfile::link_kinematics`).
    pub link: &'a crate::machine::kinematics::LinkKinematics,
}

/// Remove cutting moves that pass through empty stock (no remaining material).
///
/// For each cutting move, checks whether material exists anywhere along the
/// swept path in the prior stock — see [`swept_path_is_all_air`]. Only moves
/// that are in air for their WHOLE length become rapids, so a move that
/// contacts material at any point is preserved, entire.
///
/// # The cutter is not optional (S3)
///
/// Each sample is judged for the whole tool by
/// [`sample_is_air_for_tool`]: cheap centerline test first, envelope-disc
/// profile clearance to confirm any air verdict. Until 2026-08-28 the
/// parameter in `cutter`'s place was a `tool_radius: f64` documented as
/// "reserved for future per-cell radius checks" and never read, so the
/// classifier was a zero-radius point probe. That is the emitter S1 measured:
/// a fed `EntryPlunge` whose exact-XY column reads clear but whose flank
/// stands inside an off-axis crest was reclassified all-air, dropped, and
/// replaced below by a rapid descending to the resume Z — 982 rapid descents
/// into standing hardwood on one shipped job
/// (`planning/rapid_safety_2026-08-28/S1_RESULTS.md`, S3).
///
/// The all-or-nothing whole-move rule is what turns that classifier fix into
/// a safe path: a plunge whose tail strikes crest material stays fed for its
/// whole length. `session::compute`'s `optimize_entry_descents` then re-splits
/// the airborne top of such a plunge against its own envelope-disc ceiling.
///
/// # Bridge or feed (operator ruling 2026-10-15)
///
/// A run of air moves becomes a retract bridge only when the bridge is the
/// faster of the two: [`crate::machine::kinematics::retract_saves_time`]
/// times a rapid up, across and down against the feed through the run at
/// `timing.feed_rate_mm_min`. Otherwise the run stays fed, verbatim: the
/// tool cuts air for less time than a retract would take. A tie keeps the
/// feed. The Waterline contour filter reads the same rule (W6.1).
///
/// # Ramp and helix entries are never air
///
/// A fed `EntryRamp` or `EntryHelix` move keeps its feed whatever the prior
/// stock says. `entry_descent` already chose where the run starts, and its
/// air part is at most `entry_clearance_mm`. Filtering it made the same op
/// generate different moves before and after a simulation (a fresh pocket's
/// first ramp leg over the board top became a round trip to `safe_z`), which
/// dropped the rest result on an equal regenerate (G-RESTRES). This arm only
/// keeps a move fed, so it cannot put a rapid into material. `EntryPlunge`
/// is not exempt: `optimize_entry_descents` handles its airborne top.
/// B19: a `Fresh` op now gets no prior stock at all, so this filter never
/// runs on it. The exemption stays for the entries of a rest op.
///
/// # Below the stock bottom (G-BOARDRAPID)
///
/// Unknown space below the stock bottom is no air: the board can stand there,
/// also beside the block and in a through opening
/// ([`TriDexelStock::rapid_limit_z`]). A straight descent that goes there
/// through air keeps its feed only from the clearance above the bottom; the
/// part above it becomes a rapid ([`air_descent_hold`]).
///
/// Span behavior: dropped air moves remap to `None`. Each inserted
/// retract/rapid/plunge that bridges across a dropped run is tagged with
/// [`SpanKind::LinkBridge`] (these inserts serve the same role as link
/// bridges and should not block downstream link/TSP passes).
///
/// # The bridge moves (B11)
///
/// Each inserted move carries a known intent: the lift to `safe_z` is a
/// `Retract`, the travel at `safe_z` and the rapid descent to the resume
/// point are `Linking`. A bridge move that would not move the tool is not
/// emitted. A run that stays in one column and ends at a rapid that lifts
/// in that column (a drill peck through air, [`air_run_is_a_column`]) gets
/// no bridge: the peck ladder's own retract and positioning rapid follow,
/// so the hole still reads back as a canned cycle. A kept rapid after the
/// run that does not move the tool is dropped.
///
/// # Provenance
///
/// This is the one dressup that DELETES moves, so its provenance is the one
/// that makes channels unlink — see
/// [`crate::trace::semantic_trace::ToolpathSemanticItem::move_end`].
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub fn filter_air_cuts(
    annotated: AnnotatedToolpath,
    prior_stock: &TriDexelStock,
    cutter: &dyn crate::tool::MillingCutter,
    safe_z: f64,
    tolerance: f64,
    timing: AirBridgeTiming<'_>,
) -> Transformed {
    let AnnotatedToolpath {
        toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;
    let moves = &toolpath.moves;
    if moves.is_empty() {
        return Transformed::index_preserving(AnnotatedToolpath {
            toolpath,
            spans,
            spans_valid,
            produced,
        });
    }

    // Phase 1: classify each move as "in air" or not.
    // `holds`: where the rapid of a descent below the stock bottom ends.
    let mut air_flags: Vec<bool> = Vec::with_capacity(moves.len());
    let mut holds: Vec<Option<P3>> = vec![None; moves.len()];
    let airborne_keys = produced.airborne_links.keys();

    let mut arc_buf: Vec<P3> = Vec::new();
    for (i, m) in moves.iter().enumerate() {
        // A ramp or helix entry is never air: its emitter chose the start.
        // G-LIVELINK: a recorded lifted link is never air either
        // (`Produced::airborne_links`). The link stage chose it against the
        // retract it replaces, and it touches no stock by design. As air it
        // was deleted here and a retract to the safe plane took its place.
        // Only the recorded moves are kept: another op's `Linking` move in
        // air still becomes a rapid.
        let recorded_link = i
            .checked_sub(1)
            .and_then(|k| moves.get(k))
            .is_some_and(|p| {
                airborne_keys.contains(&crate::trace::produced::AirborneLinks::key(
                    p.target, m.target,
                ))
            });
        if m.move_type == MoveType::Rapid
            || recorded_link
            || matches!(
                m.intent,
                crate::toolpath::MoveIntent::EntryRamp | crate::toolpath::MoveIntent::EntryHelix
            )
        {
            air_flags.push(false);
            continue;
        }

        let Some(prev) = i
            .checked_sub(1)
            .and_then(|k| moves.get(k))
            .map(|p| p.target)
        else {
            // No predecessor: only the target is knowable.
            air_flags.push(sample_is_air_for_tool(
                prior_stock,
                cutter,
                m.target.x,
                m.target.y,
                m.target.z,
                tolerance,
            ));
            continue;
        };

        air_flags.push(swept_path_is_all_air(
            prior_stock,
            cutter,
            prev,
            m,
            tolerance,
            &mut arc_buf,
        ));
        if let (Some(hold), Some(before)) = (holds.get_mut(i), moves.get(i - 1)) {
            *hold = air_descent_hold(prior_stock, cutter, before, m, tolerance, &mut arc_buf);
        }
    }

    // Phase 1b (operator ruling 2026-10-15): a bridge replaces an air run
    // only when it saves time. A run whose feed is not slower than the
    // bridge is un-flagged, so phase 2 emits its moves verbatim. A tie keeps
    // the feed. A run that the toolpath leaves by a rapid (or that ends the
    // toolpath) needs no descent back to it: phase 2 lifts the tool at the
    // run start and the kept rapid goes on from `safe_z`, so it is always
    // dropped. A drill peck through air is such a run.
    let mut i = 0usize;
    while i < air_flags.len() {
        if !air_flags.get(i).copied().unwrap_or(false) {
            i += 1;
            continue;
        }
        let run_start = i;
        while air_flags.get(i).copied().unwrap_or(false) {
            i += 1;
        }
        let run_end = i; // exclusive

        // Where the tool is when the run begins: the bridge's start.
        let Some(from) = run_start
            .checked_sub(1)
            .and_then(|k| moves.get(k))
            .map(|m| m.target)
        else {
            continue; // run starts the toolpath: nothing to bridge from
        };
        if moves
            .get(run_end)
            .is_none_or(|m| m.move_type == MoveType::Rapid)
        {
            continue;
        }
        // The air path as the tool feeds it: an arc at its own samples.
        let mut path: Vec<P3> = Vec::new();
        let mut prev = from;
        for m in moves.get(run_start..run_end).unwrap_or_default() {
            match m.move_type {
                MoveType::ArcCW { i, j, .. } | MoveType::ArcCCW { i, j, .. } => {
                    let clockwise = matches!(m.move_type, MoveType::ArcCW { .. });
                    crate::geometry::arc_util::linearize_arc_into(
                        &mut arc_buf,
                        prev,
                        m.target,
                        i,
                        j,
                        clockwise,
                        prior_stock.z_grid.cell_size.max(1.0e-6),
                    );
                    path.extend(arc_buf.iter().skip(1).copied());
                }
                MoveType::Rapid | MoveType::Linear { .. } => path.push(m.target),
            }
            prev = m.target;
        }
        let bridge = crate::machine::kinematics::retract_saves_time(
            from,
            &path,
            timing.feed_rate_mm_min,
            safe_z,
            crate::machine::kinematics::RetractDescent::Rapid,
            timing.link,
        );
        if !bridge {
            for f in air_flags.get_mut(run_start..run_end).unwrap_or_default() {
                *f = false;
            }
        }
    }

    // Phase 2: emit the filtered toolpath. Track per-old-move where it landed
    // (or `None` if dropped) and which inserted moves are bridges.
    let mut result = Toolpath::new();
    let mut old_to_new: Vec<Option<std::ops::Range<usize>>> = Vec::with_capacity(moves.len());
    let mut bridge_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut in_air_run = false;

    for (i, m) in moves.iter().enumerate() {
        if air_flags[i] {
            // This cutting move is in air.
            if !in_air_run {
                let prev_target = if let Some(last) = result.moves.last() {
                    last.target
                } else if i > 0 {
                    moves[i - 1].target
                } else {
                    m.target
                };
                if prev_target.z < safe_z - 0.001
                    && !air_run_is_a_column(moves, &air_flags, i, prev_target)
                {
                    let b_start = result.moves.len();
                    push_bridge_rapid(
                        &mut result,
                        P3::new(prev_target.x, prev_target.y, safe_z),
                        crate::toolpath::MoveIntent::Retract,
                    );
                    let b_end = result.moves.len();
                    if b_end > b_start {
                        bridge_ranges.push(b_start..b_end);
                    }
                }
                in_air_run = true;
            }
            // Drop this move from the output.
            old_to_new.push(None);
        } else {
            // This move is NOT in air (or is a rapid).
            let hold = holds.get(i).copied().flatten();
            if in_air_run {
                if m.move_type != MoveType::Rapid {
                    let source = if i > 0 { moves[i - 1].target } else { m.target };
                    let b_start = result.moves.len();
                    push_bridge_rapid(
                        &mut result,
                        P3::new(source.x, source.y, safe_z),
                        crate::toolpath::MoveIntent::Linking,
                    );
                    if source.z < safe_z - 0.001 {
                        // A hold is in the column of `source`, below it.
                        push_bridge_rapid(
                            &mut result,
                            hold.unwrap_or(source),
                            crate::toolpath::MoveIntent::Linking,
                        );
                    }
                    let b_end = result.moves.len();
                    if b_end > b_start {
                        bridge_ranges.push(b_start..b_end);
                    }
                } else if result
                    .moves
                    .last()
                    .is_some_and(|last| (last.target - m.target).norm() <= SAME_POINT_MM)
                {
                    // B11: the first kept move after the run is a rapid to
                    // where the tool already stands (the retract of a drill
                    // peck through air, `air_run_is_a_column`). It moves
                    // nothing, so it is dropped.
                    in_air_run = false;
                    old_to_new.push(None);
                    continue;
                }
                in_air_run = false;
            }
            if let Some(hold) = hold {
                // After a bridge the tool stands at the hold already, and
                // this pushes nothing.
                let b_start = result.moves.len();
                push_bridge_rapid(&mut result, hold, crate::toolpath::MoveIntent::Linking);
                let b_end = result.moves.len();
                if b_end > b_start {
                    bridge_ranges.push(b_start..b_end);
                }
            }
            let new_idx = result.moves.len();
            result.moves.push(m.clone());
            old_to_new.push(Some(new_idx..new_idx + 1));
        }
    }

    let new_n_moves = result.moves.len();
    let remap = MoveRemap { old_to_new };
    let new_spans = if spans_valid {
        let mut remapped = remap.remap_spans(&spans, new_n_moves);
        for r in bridge_ranges {
            remapped.push(Span::new(r.start, r.end, SpanKind::LinkBridge));
        }
        remapped
    } else {
        spans
    };

    Transformed::from_remap(
        AnnotatedToolpath {
            toolpath: result,
            spans: new_spans,
            spans_valid,
            produced,
        },
        remap,
    )
}

/// B11: the distance (mm) under which [`filter_air_cuts`] reads a rapid as
/// one that does not move the tool.
const SAME_POINT_MM: f64 = 1e-9;

/// G-BOARDRAPID: where the rapid of a straight descent `m` from `prev` ends
/// when `m` goes below the stock bottom: one
/// [`crate::toolpath::PLUNGE_CLEARANCE_MM`] above the bottom, in the column
/// of `m`. `None`: `m` is no such descent, its part above the bottom is not
/// all air for the cutter, or that part is too short to split
/// ([`MIN_SPLIT_MM`]).
///
/// [`optimize_entry_descents`] cannot do this split beside the block: with
/// no column under the tool it takes the fresh stock top.
fn air_descent_hold(
    stock: &TriDexelStock,
    cutter: &dyn crate::tool::MillingCutter,
    prev: &Move,
    m: &Move,
    tolerance: f64,
    arc_buf: &mut Vec<P3>,
) -> Option<P3> {
    if !is_plunge(prev, m) {
        return None;
    }
    let radius = cutter.envelope_radius_mm();
    let limit = stock.rapid_limit_z(m.target.x, m.target.y, radius, m.target.z);
    let hold = P3::new(
        m.target.x,
        m.target.y,
        limit + crate::toolpath::PLUNGE_CLEARANCE_MM,
    );
    if !limit.is_finite() || prev.target.z - hold.z < MIN_SPLIT_MM {
        return None;
    }
    let above = Move {
        target: hold,
        ..m.clone()
    };
    swept_path_is_all_air(stock, cutter, prev.target, &above, tolerance, arc_buf).then_some(hold)
}

/// B11: push a bridge rapid of [`filter_air_cuts`] with its intent. A
/// rapid to the point where the tool already stands moves nothing, so it
/// is not emitted.
fn push_bridge_rapid(result: &mut Toolpath, target: P3, intent: crate::toolpath::MoveIntent) {
    if result
        .moves
        .last()
        .is_some_and(|last| (last.target - target).norm() <= SAME_POINT_MM)
    {
        return;
    }
    result.rapid_to_with_intent(target, intent);
}

/// B11: true when the air run of [`filter_air_cuts`] that starts at move
/// `start` stays in the column of `from` (the tool position before the
/// run), and the first kept move after it is a rapid that lifts in that
/// column. A drill peck through air has this shape: the peck ladder's own
/// retract follows it. The tool then needs no bridge to `safe_z`: the kept
/// retract lifts it along the path the dropped air move ran down.
fn air_run_is_a_column(moves: &[Move], air_flags: &[bool], start: usize, from: P3) -> bool {
    const XY_EPS_MM: f64 = 1e-6;
    let in_column = |p: P3| (p.x - from.x).abs() < XY_EPS_MM && (p.y - from.y).abs() < XY_EPS_MM;
    let mut k = start;
    while air_flags.get(k).copied().unwrap_or(false) {
        match moves.get(k) {
            Some(m) if in_column(m.target) => k += 1,
            _ => return false,
        }
    }
    moves.get(k).is_some_and(|m| {
        m.move_type == MoveType::Rapid && in_column(m.target) && m.target.z >= from.z
    })
}

#[cfg(test)]
mod tests;
