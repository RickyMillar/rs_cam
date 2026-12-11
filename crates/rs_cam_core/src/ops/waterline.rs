//! Waterline algorithm — generates closed contour toolpaths at constant Z heights.
//!
//! Uses the push-cutter algorithm to find cutter contact intervals on X and Y fibers,
//! then extracts CL boundary points and connects them into closed contours.
//!
//! The algorithm:
//! 1. Generate grids of X-fibers and Y-fibers at the target Z height
//! 2. Run batch push-cutter on both fiber sets
//! 3. Extract CL boundary points from interval endpoints
//! 4. Connect boundary points into closed loops using nearest-neighbor chaining

use crate::geo::{P2, P3};
use crate::geometry::contour_extract::weave_contours;
use crate::geometry::fiber::Fiber;
use crate::geometry::region_set::RegionSet;
use crate::interrupt::{CancelCheck, Cancelled, check_cancel};
use crate::machine::kinematics::{LinkKinematics, RetractDescent, retract_saves_time};
use crate::mesh::{SpatialIndex, TriangleMesh};
use crate::polygon::Polygon2;
use crate::surface::pushcutter::{ReadRect, batch_push_cutter_with_cancel};
use crate::tool::MillingCutter;
use crate::tool::body::CoreZone;
use crate::toolpath::{MoveIntent, RingMaterial, Toolpath};

/// Parameters for waterline toolpath generation.
pub struct WaterlineParams {
    /// Fiber sampling spacing (mm). Smaller = more accurate but slower.
    pub sampling: f64,
    /// Feed rate for cutting moves (mm/min).
    pub feed_rate: f64,
    /// Plunge rate (mm/min).
    pub plunge_rate: f64,
    /// Safe Z for rapid moves.
    pub safe_z: f64,
    /// Stock to leave (mm), applied as a **+Z shift on every emitted contour
    /// point** — the repo-wide finish convention (`scallop.rs`'s
    /// `cl.z + stock_to_leave`, `steep_shallow.rs`'s `z_adjusted = z +
    /// stock_to_leave` for exactly this contour shape).
    ///
    /// Added by F3 / D-16.2 (2026-08-06). Until then `WaterlineParams` had no
    /// such field, so the `UnifiedFinish` VerySteep band **could not** pass
    /// one and silently dropped the operator's dial — the twin of the Shallow
    /// band's defect, found while mapping it
    /// (`planning/review_2026-08-04/FINISHING_OPEN_DEFECTS_EVIDENCE.md` §3.B).
    /// Fixing only Shallow would have put a `stock_to_leave`-sized step at
    /// the shallow↔waterline seam that does not exist today, so both bands
    /// were fixed together.
    ///
    /// `0.0` reproduces the pre-fix toolpath byte-for-byte: the lift is
    /// skipped entirely, not applied as `+0.0`.
    ///
    /// **Known approximation, deliberately shared rather than corrected
    /// here.** A vertical lift leaves `stock_to_leave·cos θ` measured normal
    /// to the surface, which on the near-vertical walls this band exists for
    /// is a small fraction of the dialled value. Every finish op in the repo
    /// makes the same approximation; whether the convention should become
    /// normal-direction is a separate repo-wide question and is NOT coupled
    /// to this field.
    pub stock_to_leave: f64,
    /// The cut direction of each ring ([`in_cut_order`]). True: climb with
    /// a clockwise (M3) spindle. False: conventional.
    pub climb: bool,
}

/// THE waterline cut-order rule. The weave gives each ring with the
/// material on its right, which is a climb cut with a clockwise (M3)
/// spindle. `climb == true` keeps the ring as it is. `climb == false`
/// reverses the ring and rotates it by one, so the ring keeps its first
/// point: `[p0, pn-1, .., p1]`. A closed ring of the weave does not repeat
/// its first point at its end.
pub(crate) fn in_cut_order(mut contour: Vec<P3>, climb: bool) -> Vec<P3> {
    // `rotate_right(1)` panics on an empty ring: an empty ring stays.
    if !climb && !contour.is_empty() {
        contour.reverse();
        contour.rotate_right(1);
    }
    contour
}

/// Generate a single waterline contour at a given Z height.
///
/// Returns boundary CL points organized as closed loops.
pub fn waterline_contours(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    z: f64,
    sampling: f64,
) -> Vec<Vec<P3>> {
    crate::interrupt::run_uncancellable(|cancel| {
        waterline_contours_with_cancel(mesh, index, cutter, z, sampling, None, cancel)
    })
}

/// Inclusive-bounds epsilon for waterline's Z ladder.
///
/// Eight orders of magnitude tighter than
/// [`crate::ops::depth::Z_LADDER_DEFAULT_EPSILON`], which is what
/// `steep_shallow` uses. That is not an oversight on either side: this value
/// reproduces the generator's original `while z >= final_z - 1e-10` loop
/// exactly, and waterline's callers pass ladder bounds taken straight from a
/// mesh bbox, where a 0.01 mm tolerance would silently add a level.
pub const WATERLINE_LADDER_EPSILON: f64 = 1e-10;

/// Z levels a waterline pass will cut at, from `start_z` down to `final_z`.
///
/// Exposed so callers building depth-run spans can pass waterline's REAL
/// level ladder (R2.8) instead of an empty slice; the generator below
/// consumes the same helper, so there is one ladder per operation and — since
/// C3 — one ladder IMPLEMENTATION for the crate.
///
/// C3: this was a private copy of [`crate::ops::depth::z_ladder`]'s
/// `snap_to_bottom = false` arm, differing only in hard-coding its epsilon
/// where the shared version takes one. It is now an adapter that names the
/// epsilon and delegates. `tests/waterline_shared_finish_setup_c3.rs` pins
/// the two against each other across the boundary cases (exact multiples, a
/// remainder, an inverted range, a zero range).
pub fn waterline_z_levels(start_z: f64, final_z: f64, z_step: f64) -> Vec<f64> {
    crate::ops::depth::z_ladder(
        start_z,
        final_z,
        z_step,
        crate::ops::depth::LadderMode::ConstantStep {
            epsilon: WATERLINE_LADDER_EPSILON,
            snap_to_bottom: false,
        },
    )
}

/// A facet whose unit normal has `|n.z|` above this is horizontal for the
/// flat-face nudge in [`waterline_ladder`].
pub const FLAT_FACET_NORMAL_Z: f64 = 0.999;
/// A level within this of a horizontal facet's Z is ON that face.
pub const FLAT_FACE_SNAP_MM: f64 = 1e-3;
/// How far the nudge moves a level DOWN off a horizontal facet.
pub const FLAT_FACE_NUDGE_MM: f64 = 0.01;
/// A level at or below `stock_bottom_z + this` is dropped (R4).
pub const STOCK_BOTTOM_FLOOR_EPS_MM: f64 = 1e-6;

/// What [`waterline_ladder`] did to the requested ladder.
///
/// The counts are the adapter's finding material: `planned_levels` is the
/// raw [`waterline_z_levels`] count, `nudged_levels` how many of those the
/// flat-face nudge moved, `dropped_below_stock` how many the stock-bottom
/// floor removed, and `levels` the ladder that is cut AND spanned.
#[derive(Debug, Clone, PartialEq)]
pub struct WaterlineLadder {
    /// The levels to cut, top first, after the nudge and the floor.
    pub levels: Vec<f64>,
    /// Levels the raw ladder asked for.
    pub planned_levels: usize,
    /// Levels moved down off a horizontal facet.
    pub nudged_levels: usize,
    /// Levels removed because they sat at or below the stock bottom.
    pub dropped_below_stock: usize,
}

/// Unique Z values of the mesh's horizontal facets, rounded to 1e-6 and
/// sorted ascending.
pub fn flat_facet_z_values(mesh: &TriangleMesh) -> Vec<f64> {
    let mut zs: Vec<f64> = mesh
        .faces
        .iter()
        .filter(|f| f.normal.z.abs() > FLAT_FACET_NORMAL_Z)
        // A horizontal facet's bbox has one Z.
        .map(|f| (f.bbox.min.z * 1e6).round() / 1e6)
        .collect();
    zs.sort_by(f64::total_cmp);
    zs.dedup();
    zs
}

/// The ladder a standalone waterline cuts, built ONCE for the generator and
/// the span builder (R3 / R4, Corne case 2026-09-18).
///
/// Three steps, in this order:
///
/// 1. [`waterline_z_levels`]`(start_z, final_z, z_step)` — the raw ladder.
/// 2. The flat-face nudge (§4.5 of the analysis): a level within
///    [`FLAT_FACE_SNAP_MM`] of a horizontal facet's Z moves DOWN by
///    [`FLAT_FACE_NUDGE_MM`], never up. On the Corne case the levels at
///    18.0 (the wall top) and 15.0 (the USB notch floor) wove junk across
///    those faces; a fibre exactly on a flat face reads it as a wall.
/// 3. The stock-bottom floor (R4): every level at or below
///    `stock_bottom_z` is dropped. A level AT the stock bottom cuts the bed
///    by definition; the pinned `-1.37` top on the Corne waterline gave one
///    level below the part that cut the bed.
///
/// Nudge before floor, so a level at a flat model bottom that coincides
/// with the stock bottom nudges to below the stock and is then dropped.
pub fn waterline_ladder(
    mesh: &TriangleMesh,
    start_z: f64,
    final_z: f64,
    z_step: f64,
    stock_bottom_z: f64,
) -> WaterlineLadder {
    let raw = waterline_z_levels(start_z, final_z, z_step);
    let planned_levels = raw.len();
    let flats = flat_facet_z_values(mesh);
    let mut nudged_levels = 0;
    let mut dropped_below_stock = 0;
    let mut levels = Vec::with_capacity(planned_levels);
    for z in raw {
        let on_flat = flats.iter().any(|fz| (fz - z).abs() < FLAT_FACE_SNAP_MM);
        let z = if on_flat {
            nudged_levels += 1;
            z - FLAT_FACE_NUDGE_MM
        } else {
            z
        };
        if z <= stock_bottom_z + STOCK_BOTTOM_FLOOR_EPS_MM {
            dropped_below_stock += 1;
            continue;
        }
        levels.push(z);
    }
    WaterlineLadder {
        levels,
        planned_levels,
        nudged_levels,
        dropped_below_stock,
    }
}

/// PR-8d's minimum-segment floor, inherited by waterline at C3.
///
/// `contour_extract::weave_contours` places each cell-edge vertex at an
/// EXACT fiber interval boundary, so two adjacent cells whose boundaries
/// resolve to the same crossing chain two vertices that are coincident to
/// floating-point noise. `steep_shallow.rs` fixed this at its emission site
/// in PR-8d and left waterline alone to keep that commit one operation wide
/// — but waterline is where the offenders Checkpoint B §8.1 attributed to
/// the steep half actually came from: `steep_shallow` generates its steep
/// passes by calling `waterline_contours`.
///
/// Measured on the §8.1 mixed-slope ribbon: 2 cutting segments of
/// **0.000891 mm** — the same value §8.1 reports, bit for bit — removed at
/// zero cost in cutting length.
///
/// `closed` matches the emitter chosen at the call site: a whole-contour
/// survivor chords back to its start, so a trailing vertex within the floor
/// of the FIRST would make THAT move the degenerate one.
fn floor_contour(points: &[P3], closed: bool) -> Vec<P3> {
    crate::toolpath::drop_sub_minimum_segments(
        points,
        crate::toolpath::MIN_EMITTED_SEGMENT_MM,
        closed,
    )
}

/// `boundary_regions` (P2.3): after each Z level's closed contours come back
/// from [`waterline_contours_with_cancel`], every contour is run through the
/// shared run-splitter with a "point is inside a boundary region" keep
/// predicate. A contour where every point survives is still a genuine
/// closed loop — emitted via [`Toolpath::emit_closed_contour_with_intent`]
/// exactly as before. A contour with only a partial survivor set is an open
/// run: emitted via [`Toolpath::emit_path_segment_with_intent`] instead, so
/// the excluded stretch becomes a retract/replunge gap rather than a
/// straight-line close across material outside the boundary. `None`
/// reproduces today's unconditional closed-contour emission byte-for-byte.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub fn waterline_toolpath_with_cancel(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    start_z: f64,
    final_z: f64,
    z_step: f64,
    params: &WaterlineParams,
    boundary_regions: Option<&RegionSet<'_>>,
    cancel: &dyn CancelCheck,
) -> Result<Toolpath, Cancelled> {
    // R4: the raw ladder, byte-identical to the pre-2026-09-18 loop. The
    // `UnifiedFinish` very-steep band ladders through here. The Waterline
    // op is Layered: `run_layered` walks `waterline_ladder` and calls
    // `waterline_level` per level.
    let levels = waterline_z_levels(start_z, final_z, z_step);
    waterline_toolpath_at_levels(
        mesh,
        index,
        cutter,
        &levels,
        params,
        boundary_regions,
        cancel,
    )
}

/// [`waterline_toolpath_with_cancel`] over an EXPLICIT ladder.
///
/// The caller owns the levels, so the ladder it cuts is the ladder it hands
/// to the span builder — one `Vec`, two readers. `levels` is walked in the
/// order given; [`waterline_ladder`] hands them top first.
fn waterline_toolpath_at_levels(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    levels: &[f64],
    params: &WaterlineParams,
    boundary_regions: Option<&RegionSet<'_>>,
    cancel: &dyn CancelCheck,
) -> Result<Toolpath, Cancelled> {
    let mut toolpath = Toolpath::new();
    let grid = if boundary_regions.is_some() {
        GridScope::AroundBoundary
    } else {
        GridScope::Whole
    };
    let filter = RunFilter {
        boundary_regions,
        keep: None,
        split_timing: None,
        outer_floor_z: None,
        grid,
    };
    if tracing::enabled!(tracing::Level::DEBUG) {
        log_push_work(mesh, cutter, levels.len(), params.sampling, &filter);
    }
    for &z in levels {
        check_cancel(cancel)?;
        let level = waterline_level(mesh, index, cutter, z, params, &filter, cancel)?;
        toolpath.moves.extend(level.toolpath.moves);
    }
    Ok(toolpath)
}

/// The push work of one waterline ladder, as one debug line: the level
/// count, the fibers of the whole grid, the fibers of the window, the
/// fibers pushed per level and the region bbox. `work_share` is the window
/// work over the whole-grid work, with the work of one fiber taken as its
/// queried length (the span of its query rect along the fiber).
fn log_push_work(
    mesh: &TriangleMesh,
    cutter: &dyn MillingCutter,
    levels: usize,
    sampling: f64,
    filter: &RunFilter<'_>,
) {
    let grid = FiberGrid::over(&mesh.bbox, cutter.radius(), sampling);
    let reach = crate::surface::pushcutter::fiber_lateral_reach_mm(cutter);
    let (span_x, span_y) = (grid.x_max - grid.x_min, grid.y_max - grid.y_min);
    let whole_work =
        grid.ny as f64 * (span_x + 2.0 * reach) + grid.nx as f64 * (span_y + 2.0 * reach);
    let window = filter
        .boundary_regions
        .and_then(|regions| NodeWindow::around(&grid, regions));
    let (window_fibers, window_work) = window.as_ref().map_or((0, 0.0), |w| {
        let rect = w.read_rect(&grid);
        let along_x = (rect.x_hi - rect.x_lo + 2.0 * reach).min(span_x + 2.0 * reach);
        let along_y = (rect.y_hi - rect.y_lo + 2.0 * reach).min(span_y + 2.0 * reach);
        let (rows, cols) = (w.pushed_rows(&grid).count(), w.pushed_cols(&grid).count());
        (rows + cols, rows as f64 * along_x + cols as f64 * along_y)
    });
    let pushed = match (filter.grid, window.as_ref()) {
        (GridScope::AroundBoundary, Some(w)) => w.pushed_fiber_count(&grid),
        (GridScope::AroundBoundary | GridScope::Whole, _) => grid.ny + grid.nx,
    };
    let bbox = filter.boundary_regions.map(|regions| {
        regions
            .as_slice()
            .iter()
            .map(Polygon2::bbox)
            .collect::<Vec<_>>()
    });
    tracing::debug!(
        levels,
        grid_ny = grid.ny,
        grid_nx = grid.nx,
        grid_fibers = grid.ny + grid.nx,
        window_rows = ?window.as_ref().map(|w| w.rows.clone()),
        window_cols = ?window.as_ref().map(|w| w.cols.clone()),
        window_fibers,
        pushed_per_level = pushed,
        work_share = window_work / whole_work,
        region_bbox = ?bbox,
        "waterline push work"
    );
}
/// Where a waterline level pushes its fibers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GridScope {
    /// The whole mesh grid; the runs keep the weave order. The standalone
    /// Waterline, `steep_shallow`, `ramp_finish` and `adaptive3d` use it.
    #[default]
    Whole,
    /// Only the nodes near [`RunFilter::boundary_regions`] ([`NodeWindow`]);
    /// the runs are sorted by [`run_order_key`]. With no boundary regions
    /// this is a contract error: a debug build panics, a release build
    /// reads the whole grid.
    AroundBoundary,
}

/// The run order of a [`GridScope::AroundBoundary`] level: the first
/// point (Y, then X, by `f64::total_cmp`), then the second point, then the
/// point count. A tie then compares every point and the `whole` flag, so
/// the order is a function of the runs only, not of the weave order.
fn run_order_key(a: &LevelRun, b: &LevelRun) -> std::cmp::Ordering {
    let point = |p: &P3, q: &P3| {
        p.y.total_cmp(&q.y)
            .then_with(|| p.x.total_cmp(&q.x))
            .then_with(|| p.z.total_cmp(&q.z))
    };
    let at = |run: &LevelRun, i: usize| run.path.get(i).copied();
    let nth = |i: usize| match (at(a, i), at(b, i)) {
        (Some(p), Some(q)) => point(&p, &q),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    };
    nth(0)
        .then_with(|| nth(1))
        .then_with(|| a.path.len().cmp(&b.path.len()))
        .then_with(|| {
            a.path
                .iter()
                .zip(&b.path)
                .map(|(p, q)| point(p, q))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .then_with(|| a.whole.cmp(&b.whole))
}

/// Which points of a contour one waterline level keeps.
///
/// With no rule, each contour is a closed loop. With a rule, the shared
/// run-splitter cuts each contour into the runs of kept points: a whole
/// surviving loop stays closed, and a part is an open run, so the dropped
/// stretch becomes a retract and a replunge, not a straight close across
/// it.
#[derive(Clone, Copy, Default)]
pub struct RunFilter<'f> {
    /// P2.3: a point is kept only inside a boundary region. A hard rule:
    /// a stretch outside the boundary is always dropped.
    pub boundary_regions: Option<&'f RegionSet<'f>>,
    /// W6.1 (`RestUse::ContourFilter`): a point is kept only where the rule
    /// says so (the rest stock at the level).
    pub keep: Option<&'f dyn Fn(P2) -> bool>,
    /// W6.1: the machine envelope that times a stretch `keep` drops. A
    /// dropped stretch between two kept points stays dropped only when the
    /// feed through it takes longer than a retract and a re-entry
    /// ([`retract_saves_time`], with a plunge at the op's plunge feed: the
    /// motion the emitter makes at a run end and a run start). `None`: no
    /// time model, so `keep` drops nothing (cut more, never less).
    pub split_timing: Option<&'f LinkKinematics>,
    /// W4 (D69 §4): the web Z of a through cut. At a level at or below it
    /// (to within [`WATERLINE_LADDER_EPSILON`]), an OUTER ring (one that no
    /// other ring of the level holds, [`ring_inside`] to within the op's
    /// `sampling`) is not cut: only an outer ring separates the part from
    /// the stock. A hole ring or an inner wall ring keeps its level.
    /// `None`: every ring is cut.
    pub outer_floor_z: Option<f64>,
    /// Where the level pushes its fibers.
    pub grid: GridScope,
}

impl RunFilter<'_> {
    /// True when no rule drops a point.
    fn keeps_all(&self) -> bool {
        self.boundary_regions.is_none() && self.keep.is_none()
    }

    /// W4: true when `z` is at or below [`Self::outer_floor_z`].
    fn below_web(&self, z: f64) -> bool {
        self.outer_floor_z
            .is_some_and(|web| z <= web + WATERLINE_LADDER_EPSILON)
    }

    /// True when the boundary rule keeps `p`.
    fn inside(&self, p: &P3) -> bool {
        self.boundary_regions
            .is_none_or(|r| r.contains(&P2::new(p.x, p.y)))
    }
}

/// One waterline level, as [`waterline_level`] gives it.
pub struct WaterlineLevel {
    /// The cut of the level.
    pub toolpath: Toolpath,
    /// True when [`RunFilter::keep`] kept a point inside the boundary,
    /// after the time rule.
    pub rest_kept: bool,
    /// True when [`RunFilter::keep`] dropped a point inside the boundary,
    /// after the time rule.
    pub rest_dropped: bool,
    /// W4: the outer rings [`RunFilter::outer_floor_z`] kept from the cut.
    pub outer_rings_skipped: usize,
}

/// The motion a run end and a run start make, which
/// [`bridge_air_stretches`] times against the feed through a stretch.
pub(crate) struct AirBridge<'t> {
    pub feed_rate: f64,
    /// The feed (mm/min) of the plunge that enters a run.
    pub plunge_rate: f64,
    pub safe_z: f64,
    /// `None`: no time model, so every stretch between two kept points is
    /// fed through (cut more, never less).
    pub timing: Option<&'t LinkKinematics>,
}

/// The rest mask of one run of points: `keep[i]` for each point. A stretch
/// that only the rest rule dropped, between two kept points, comes back as
/// kept when the feed through it is not slower than a retract
/// ([`retract_saves_time`]). A stretch next to a point outside the
/// boundary stays dropped: the boundary ends the run there in any case.
/// `closed`: the points are a loop, so the last point leads to the first
/// (a waterline contour). Open (a raster row, W6.4.6): a stretch at an end
/// of the row has no kept point after it and stays dropped.
pub(crate) fn bridge_air_stretches(
    points: &[P3],
    inside: &[bool],
    keep: &mut [bool],
    closed: bool,
    bridge: &AirBridge<'_>,
) {
    let n = points.len();
    let Some(first_kept) = keep.iter().position(|&k| k) else {
        return;
    };
    // The count of points from `first_kept` that the walk visits.
    let len = if closed { n } else { n - first_kept };
    let at = |j: usize| {
        if closed {
            (first_kept + j) % n
        } else {
            first_kept + j
        }
    };
    let mut k = 1;
    while k < len {
        let i = at(k);
        if keep.get(i).copied().unwrap_or(true) {
            k += 1;
            continue;
        }
        // A dropped stretch starts at `i`; `from` is the kept point before
        // it. Walk to its end.
        let start = k;
        while k < len && !keep.get(at(k)).copied().unwrap_or(true) {
            k += 1;
        }
        if !closed && k >= len {
            // An open run ends in the stretch: no kept point follows it.
            break;
        }
        let stretch: Vec<usize> = (start..k).map(at).collect();
        let to = at(k % len);
        let only_rest = stretch
            .iter()
            .all(|&j| inside.get(j).copied().unwrap_or(false));
        let bounded = inside.get(to).copied().unwrap_or(false);
        let from_i = at(start - 1);
        let (Some(&from), Some(&end)) = (points.get(from_i), points.get(to)) else {
            continue;
        };
        let feed_through = only_rest
            && bounded
            && bridge.timing.is_none_or(|t| {
                let mut path: Vec<P3> = stretch
                    .iter()
                    .filter_map(|&j| points.get(j).copied())
                    .collect();
                path.push(end);
                !retract_saves_time(
                    from,
                    &path,
                    bridge.feed_rate,
                    bridge.safe_z,
                    RetractDescent::Plunge {
                        rate_mm_min: bridge.plunge_rate,
                    },
                    t,
                )
            });
        if feed_through {
            for j in stretch {
                if let Some(m) = keep.get_mut(j) {
                    *m = true;
                }
            }
        }
    }
}

/// One waterline level: the contours at `z`, the leave lift, the run split
/// of `filter` and the emit. Every waterline ladder (the standalone op on
/// the Layered runner, and [`waterline_toolpath_at_levels`]) cuts its
/// levels here, or through [`waterline_level_rings`] and
/// [`helical_waterline`] when the op joins its levels (D69 §2).
///
/// # Errors
///
/// [`Cancelled`] when `cancel` fires inside the push cutter.
pub fn waterline_level(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    z: f64,
    params: &WaterlineParams,
    filter: &RunFilter<'_>,
    cancel: &dyn CancelCheck,
) -> Result<WaterlineLevel, Cancelled> {
    let rings = waterline_level_rings(mesh, index, cutter, z, params, filter, cancel)?;
    let mut toolpath = Toolpath::new();
    for run in &rings.runs {
        emit_run(&mut toolpath, run, params);
    }
    Ok(WaterlineLevel {
        toolpath,
        rest_kept: rings.rest_kept,
        rest_dropped: rings.rest_dropped,
        outer_rings_skipped: rings.outer_rings_skipped,
    })
}

/// One run of a waterline level, ready to emit: a whole ring, or an open
/// stretch of one.
#[derive(Debug, Clone)]
pub struct LevelRun {
    /// The points, after the minimum-segment floor.
    pub path: Vec<P3>,
    /// True when the whole contour survived the filter: a closed ring.
    pub whole: bool,
    /// The index of the contour in [`LevelRings::contours`] that holds the
    /// run.
    pub contour: usize,
}

/// One waterline level before the emit (D69 §2).
#[derive(Debug, Clone)]
pub struct LevelRings {
    /// The contours at the level, after the leave lift. They are the
    /// topology of the level: a contour that the filter drops still
    /// separates two rings of the levels above and below.
    pub contours: Vec<Vec<P3>>,
    /// The runs to cut, in the emit order of [`waterline_level`].
    pub runs: Vec<LevelRun>,
    /// See [`WaterlineLevel::rest_kept`].
    pub rest_kept: bool,
    /// See [`WaterlineLevel::rest_dropped`].
    pub rest_dropped: bool,
    /// See [`WaterlineLevel::outer_rings_skipped`].
    pub outer_rings_skipped: usize,
}

/// The contours at `z`, the leave lift and the run split of `filter`:
/// [`waterline_level`] without the emit.
///
/// # Errors
///
/// [`Cancelled`] when `cancel` fires inside the push cutter.
pub fn waterline_level_rings(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    z: f64,
    params: &WaterlineParams,
    filter: &RunFilter<'_>,
    cancel: &dyn CancelCheck,
) -> Result<LevelRings, Cancelled> {
    let mut runs = Vec::new();
    let (mut rest_kept, mut rest_dropped) = (false, false);
    debug_assert!(
        filter.grid == GridScope::Whole || filter.boundary_regions.is_some(),
        "GridScope::AroundBoundary needs boundary regions"
    );
    let around = filter.grid == GridScope::AroundBoundary && filter.boundary_regions.is_some();
    // GEN_PUSHCUTTER: a boundary level pushes only the fibers near its
    // regions. The runs inside the regions keep their bits; the sort below
    // gives them the order of the whole grid.
    let window = filter
        .boundary_regions
        .filter(|_| around)
        .and_then(|regions| {
            let grid = FiberGrid::over(&mesh.bbox, cutter.radius(), params.sampling);
            NodeWindow::around(&grid, regions)
        });
    // The cut direction acts before the split, the floor and the chain:
    // a whole ring, a split run and a helical chain get one direction.
    let mut contours: Vec<Vec<P3>> = waterline_contours_with_cancel(
        mesh,
        index,
        cutter,
        z,
        params.sampling,
        window.as_ref(),
        cancel,
    )?
    .into_iter()
    .map(|contour| in_cut_order(contour, params.climb))
    .collect();

    // D-16.2: the whole contour rides up by `stock_to_leave`. Applied to
    // the CL points BEFORE the boundary run-splitter and the
    // minimum-segment floor, so neither the run topology nor the emitted
    // point count can change with the dial — only Z. Skipped entirely at
    // `0.0`, so the pre-fix path is byte-identical there.
    if params.stock_to_leave != 0.0 {
        for contour in &mut contours {
            for p in contour.iter_mut() {
                p.z += params.stock_to_leave;
            }
        }
    }

    // W4: at a level at or below the web, the outer rings are not cut.
    let outer = if filter.below_web(z) {
        outer_contours(&contours, params.sampling)
    } else {
        vec![false; contours.len()]
    };
    let mut outer_rings_skipped = 0;
    for (c, contour) in contours.iter().enumerate() {
        if contour.len() < 3 {
            continue;
        }
        if outer.get(c).copied().unwrap_or(false) {
            outer_rings_skipped += 1;
            continue;
        }
        if filter.keeps_all() {
            let path = floor_contour(contour, true);
            if path.len() < 3 {
                continue;
            }
            runs.push(LevelRun {
                path,
                whole: true,
                contour: c,
            });
            continue;
        }
        let inside: Vec<bool> = contour.iter().map(|p| filter.inside(p)).collect();
        let mut keep: Vec<bool> = contour
            .iter()
            .zip(&inside)
            .map(|(p, &inside)| inside && filter.keep.is_none_or(|k| k(P2::new(p.x, p.y))))
            .collect();
        if filter.keep.is_some() {
            bridge_air_stretches(
                contour,
                &inside,
                &mut keep,
                true,
                &AirBridge {
                    feed_rate: params.feed_rate,
                    plunge_rate: params.plunge_rate,
                    safe_z: params.safe_z,
                    timing: filter.split_timing,
                },
            );
            for (&inside, &kept) in inside.iter().zip(&keep) {
                if inside {
                    rest_kept |= kept;
                    rest_dropped |= !kept;
                }
            }
        }
        let split = crate::geometry::point_runs::split_runs(
            contour,
            |i, _: &P3| keep.get(i).copied().unwrap_or(false),
            crate::geometry::point_runs::RunTopology::Closed,
            2,
        );
        for run in split {
            if run.len() < 2 {
                continue;
            }
            // Decided on the RAW run: whether this is a whole surviving
            // loop is a question about the filter, not about the
            // degeneracy floor.
            let whole_loop = run.len() == contour.len();
            let path = floor_contour(&run, whole_loop);
            if path.len() < 2 {
                continue;
            }
            runs.push(LevelRun {
                path,
                whole: whole_loop,
                contour: c,
            });
        }
    }
    if around {
        runs.sort_by(run_order_key);
    }
    Ok(LevelRings {
        contours,
        runs,
        rest_kept,
        rest_dropped,
        outer_rings_skipped,
    })
}

/// W4: for each contour of one level, true when it is an OUTER ring: a ring
/// of three or more points that no other ring of the level holds
/// ([`ring_inside`] to within `tol`).
fn outer_contours(contours: &[Vec<P3>], tol: f64) -> Vec<bool> {
    let polygons: Vec<Option<Polygon2>> = contours.iter().map(|c| ring_polygon(c)).collect();
    polygons
        .iter()
        .enumerate()
        .map(|(i, ring)| {
            ring.as_ref().is_some_and(|ring| {
                !polygons.iter().enumerate().any(|(j, other)| {
                    j != i
                        && other
                            .as_ref()
                            .is_some_and(|other| ring_inside(ring, other, tol))
                })
            })
        })
        .collect()
}

/// Emit one run as its own pass: retract, rapid, plunge, cut, retract.
fn emit_run(toolpath: &mut Toolpath, run: &LevelRun, params: &WaterlineParams) {
    if run.whole {
        // The whole loop survived — safe to close it.
        // P6.0c: a surface op states no material side: the lead
        // dressup's surface probe lifts each lead sample onto the model.
        let _ = toolpath.emit_closed_contour_with_intent(
            &run.path,
            params.safe_z,
            params.feed_rate,
            params.plunge_rate,
            MoveIntent::FinishingCut,
            RingMaterial::NotStated,
        );
    } else {
        // Partial survivor: an open run, not a closed loop — closing it
        // would chord straight across the dropped stretch.
        toolpath.emit_path_segment_with_intent(
            &run.path,
            params.safe_z,
            params.feed_rate,
            params.plunge_rate,
            MoveIntent::FinishingCut,
        );
    }
}

/// The ring of `points` as a polygon in XY, or `None` for fewer than three
/// points.
fn ring_polygon(points: &[P3]) -> Option<Polygon2> {
    (points.len() >= 3).then(|| Polygon2::new(points.iter().map(|p| P2::new(p.x, p.y)).collect()))
}

/// True when ring `inner` lies inside ring `outer`, or on it to within
/// `tol` (D69 §2, rule 1).
fn ring_inside(inner: &Polygon2, outer: &Polygon2, tol: f64) -> bool {
    let [ix0, iy0, ix1, iy1] = inner.bbox();
    let [ox0, oy0, ox1, oy1] = outer.bbox();
    // Exact reject: a point within `tol` of `outer` lies in its box grown
    // by `tol`.
    if ix0 < ox0 - tol || iy0 < oy0 - tol || ix1 > ox1 + tol || iy1 > oy1 + tol {
        return false;
    }
    inner
        .exterior
        .iter()
        .all(|p| outer.contains_point_eps(p, tol))
}

/// The chain links of D69 §2 between two consecutive levels: for each ring
/// of `upper`, the ring of `lower` it chains to.
///
/// Ring `u` of `upper` and ring `v` of `lower` chain when:
///
/// 1. one lies inside the other, to within `tol` (the op's `sampling`: the
///    weave places a ring to within it);
/// 2. no third ring of the two levels lies between them; and
/// 3. the match is the only one both ways.
///
/// The rule is topological; it has no distance bound. `None` in a slice is
/// a contour with no ring (fewer than three points).
#[must_use]
pub fn chain_links(
    upper: &[Option<Polygon2>],
    lower: &[Option<Polygon2>],
    tol: f64,
) -> Vec<Option<usize>> {
    // One index space over both levels: `upper` first, then `lower`.
    let ring = |i: usize| {
        if i < upper.len() {
            upper.get(i).and_then(Option::as_ref)
        } else {
            lower.get(i - upper.len()).and_then(Option::as_ref)
        }
    };
    let count = upper.len() + lower.len();
    let mut memo = std::collections::HashMap::new();
    let mut inside = |a: usize, b: usize| -> bool {
        *memo
            .entry((a, b))
            .or_insert_with(|| match (ring(a), ring(b)) {
                (Some(a), Some(b)) => ring_inside(a, b, tol),
                _ => false,
            })
    };
    let area = |i: usize| ring(i).map_or(0.0, Polygon2::area);
    let mut matches = |u: usize, v: usize| -> bool {
        let (outer, inner) = if area(u) >= area(v) { (u, v) } else { (v, u) };
        if !inside(inner, outer) {
            return false;
        }
        // Rule 2. `inside(inner, w)` first: its box test rejects most `w`.
        !(0..count)
            .any(|w| w != u && w != v && inside(inner, w) && inside(w, outer) && !inside(outer, w))
    };
    let n_upper = upper.len();
    let mut candidates: Vec<Vec<usize>> = vec![Vec::new(); n_upper];
    let mut back: Vec<usize> = vec![0; lower.len()];
    for (u, found) in candidates.iter_mut().enumerate() {
        if ring(u).is_none() {
            continue;
        }
        for v in 0..lower.len() {
            if ring(n_upper + v).is_some() && matches(u, n_upper + v) {
                found.push(v);
                if let Some(b) = back.get_mut(v) {
                    *b += 1;
                }
            }
        }
    }
    // Rule 3.
    candidates
        .iter()
        .map(|found| match found.as_slice() {
            [v] if back.get(*v) == Some(&1) => Some(*v),
            _ => None,
        })
        .collect()
}

/// The tool that judges a link between two chained rings (D69 §2): the
/// model gouge guard's reduced tool (the cutter less
/// [`crate::compute::model_gouge::MODEL_GOUGE_TOL_MM`], so a tangent wall
/// does not read as a gouge) and the surface it reads.
pub struct ChainLinkProbe<'a> {
    pub mesh: &'a TriangleMesh,
    pub index: &'a SpatialIndex,
    pub reduced_tool: &'a dyn MillingCutter,
}

impl ChainLinkProbe<'_> {
    /// True when the straight feed from `from` to `to` at the Z of `from`
    /// cuts nothing below the surface: at each sample (at most `sampling`
    /// apart) the tip less `leave` stays at or above the drop-cutter CL Z,
    /// to within the guard's Z tolerance
    /// ([`crate::compute::model_gouge::MODEL_GOUGE_Z_TOL_MM`]).
    fn clear(&self, from: P3, to: P2, leave: f64, sampling: f64) -> bool {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let n = crate::util::steps::steps(dx.hypot(dy), sampling)
            .unwrap_or(0)
            .max(1);
        let tip = from.z - leave + crate::compute::model_gouge::MODEL_GOUGE_Z_TOL_MM;
        (0..=n).all(|k| {
            let t = k as f64 / n as f64;
            let cl = crate::surface::dropcutter::point_drop_cutter(
                from.x + t * dx,
                from.y + t * dy,
                self.mesh,
                self.index,
                self.reduced_tool,
            );
            !cl.contacted || cl.z <= tip
        })
    }
}

/// The XY length of the closed ring `ring`.
fn ring_length(ring: &[P3]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| (b.x - a.x).hypot(b.y - a.y))
        .sum()
}

/// The steepest descent (degrees) of a helical waterline ring
/// ([`lap_count`]): the bottom of the tool cuts on the descent as on a ramp.
///
/// P29-8 (finding F2): a ring descent is a cut path, not an entry, so it has
/// its own constant. It keeps the number it read before, the dressup ramp
/// entry angle of that time (3.0, now the row
/// `entry_rule.ramp_angle_deg.dressup`). No source prints it.
pub const WATERLINE_RING_DESCENT_DEG: f64 = 3.0;

/// The laps a descent of `dz` along the closed ring `ring` takes, so that
/// no lap descends steeper than [`WATERLINE_RING_DESCENT_DEG`]. At least
/// one.
///
/// P22-0c-2: a tool that does not cut at its centre also holds the dwell
/// rule of its core zone on the ring (`CoreZone::max_ring_slope`, the one
/// pitch rule of every helical emitter). `None` when the ring fits inside
/// the core diameter: no descent along it keeps the core out of wood, so
/// the chain ends there.
fn lap_count(dz: f64, ring: &[P3], core: Option<CoreZone>) -> Option<usize> {
    let ramp = WATERLINE_RING_DESCENT_DEG.to_radians().tan();
    let slope = match core {
        Some(core) => ramp.min(core.max_ring_slope(ring)),
        None => ramp,
    };
    if slope <= 0.0 {
        return None;
    }
    let per_lap = ring_length(ring) * slope;
    Some(crate::util::steps::steps(dz, per_lap).unwrap_or(1).max(1))
}

/// Feed `laps` laps of the closed ring `ring` from vertex `start` back to
/// it, Z linear in the XY arc length from `z_from` to `z_to`.
fn emit_laps(
    toolpath: &mut Toolpath,
    ring: &[P3],
    start: usize,
    (z_from, z_to): (f64, f64),
    laps: usize,
    feed: f64,
) {
    let n = ring.len();
    let total = ring_length(ring) * laps as f64;
    let Some(&first) = ring.get(start) else {
        return;
    };
    let mut prev = first;
    let mut s = 0.0;
    for lap in 0..laps {
        for k in 1..=n {
            let Some(&p) = ring.get((start + k) % n) else {
                continue;
            };
            s += (p.x - prev.x).hypot(p.y - prev.y);
            prev = p;
            let z = if lap + 1 == laps && k == n {
                z_to
            } else {
                z_from + (z_to - z_from) * (s / total)
            };
            toolpath.feed_to_with_intent(P3::new(p.x, p.y, z), feed, MoveIntent::FinishingCut);
        }
    }
}

/// The index of the vertex of `ring` nearest to `p` in XY.
fn nearest_vertex(ring: &[P3], p: P3) -> usize {
    ring.iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (a.x - p.x).hypot(a.y - p.y);
            let db = (b.x - p.x).hypot(b.y - p.y);
            da.total_cmp(&db)
        })
        .map_or(0, |(i, _)| i)
}

/// Cut one chain of rings (D69 §2), top level first, with ONE entry.
///
/// The first ring is cut flat at its level. For each next ring: a feed at
/// the upper Z to the nearest vertex of the lower ring, then laps of the
/// LOWER ring that descend linearly to its own level ([`lap_count`]).
/// Last, one flat lap of the last ring. In 3-axis the set the tool cannot
/// enter grows (or stays) as Z falls, so the lower ring at a higher Z is
/// never in it: a lap cannot gouge. A link the probe does not clear ends
/// the chain there: the ring gets its flat lap, the tool retracts, and
/// the next ring starts a new chain.
fn emit_chain(
    toolpath: &mut Toolpath,
    chain: &[&[P3]],
    params: &WaterlineParams,
    probe: &ChainLinkProbe<'_>,
    core: Option<CoreZone>,
) {
    // The ring the tool is on, the vertex it stands at, the ring's level
    // and whether the ring still needs its flat lap.
    let mut on: Option<(&[P3], usize, f64, bool)> = None;
    for &ring in chain {
        let Some(level_z) = ring.first().map(|p| p.z) else {
            continue;
        };
        if let Some((upper, at, z, owed)) = on
            && let Some(&here) = upper.get(at)
        {
            let here = P3::new(here.x, here.y, z);
            let j = nearest_vertex(ring, here);
            if let Some(&to) = ring.get(j)
                && probe.clear(
                    here,
                    P2::new(to.x, to.y),
                    params.stock_to_leave,
                    params.sampling,
                )
                && let Some(laps) = lap_count(z - level_z, ring, core)
            {
                toolpath.feed_to_with_intent(
                    P3::new(to.x, to.y, z),
                    params.feed_rate,
                    MoveIntent::FinishingCut,
                );
                emit_laps(toolpath, ring, j, (z, level_z), laps, params.feed_rate);
                on = Some((ring, j, level_z, true));
                continue;
            }
            if owed {
                emit_laps(toolpath, upper, at, (z, z), 1, params.feed_rate);
            }
            toolpath.final_retract(params.safe_z);
        }
        let Some(&first) = ring.first() else {
            continue;
        };
        toolpath.rapid_to_with_intent(
            P3::new(first.x, first.y, params.safe_z),
            MoveIntent::Linking,
        );
        toolpath.feed_to_with_intent(first, params.plunge_rate, MoveIntent::EntryPlunge);
        emit_laps(toolpath, ring, 0, (level_z, level_z), 1, params.feed_rate);
        on = Some((ring, 0, level_z, false));
    }
    if let Some((ring, at, z, true)) = on {
        emit_laps(toolpath, ring, at, (z, z), 1, params.feed_rate);
    }
    toolpath.final_retract(params.safe_z);
}

/// W2 (D69 §3): what lets a helical chain cut a vertical wall at a wider
/// step. See [`thin_wall_chain`].
pub struct WallStep<'a> {
    /// The rough's axial step (mm): no gap between two kept rings exceeds
    /// it (`ExecutionContext::rest_axial_step_mm`).
    pub max_step_mm: f64,
    /// The deflection check: true when the tool may cut the wall at axial
    /// depth `ap` (mm, the third argument) along `ring` (the second) at
    /// level index `k` (the first), with the radial skin the remaining
    /// stock shows there.
    pub admits: &'a dyn Fn(usize, &[P3], f64) -> bool,
}

/// W2 (D69 §3): the rings of `chain` that the helix keeps on a vertical
/// wall. Ring `i` (not the first, not the last) is skipped when:
///
/// 1. the rings from the last kept ring to ring `i + 1` coincide (each lies
///    inside the other to within `tol`, the W1 test [`ring_inside`] both
///    ways), and
/// 2. the gap from the last kept ring to ring `i + 1` is at most
///    [`WallStep::max_step_mm`] (to within the ladder's own epsilon
///    [`WATERLINE_LADDER_EPSILON`]), and
/// 3. [`WallStep::admits`] that gap at ring `i + 1`.
///
/// The first and the last ring always stay. The lap from a kept ring then
/// descends over the wider gap ([`lap_count`]).
fn thin_wall_chain<'p>(
    chain: &[(usize, usize)],
    polygons: &[Vec<Option<Polygon2>>],
    path_of: &dyn Fn(usize, usize) -> Option<&'p [P3]>,
    wall: &WallStep<'_>,
    tol: f64,
) -> Vec<(usize, usize)> {
    let polygon = |(k, c): (usize, usize)| {
        polygons
            .get(k)
            .and_then(|l| l.get(c))
            .and_then(Option::as_ref)
    };
    let coincide = |u: (usize, usize), v: (usize, usize)| match (polygon(u), polygon(v)) {
        (Some(a), Some(b)) => ring_inside(a, b, tol) && ring_inside(b, a, tol),
        _ => false,
    };
    let z_of = |at: (usize, usize)| path_of(at.0, at.1).and_then(|p| p.first()).map(|p| p.z);
    let (Some(&first), Some(&last)) = (chain.first(), chain.last()) else {
        return chain.to_vec();
    };
    let mut kept = vec![first];
    let mut anchor = 0;
    for i in 1..chain.len().saturating_sub(1) {
        let (Some(&ring), Some(&next), Some(&from)) =
            (chain.get(i), chain.get(i + 1), chain.get(anchor))
        else {
            continue;
        };
        let skip = (|| {
            let all_coincide = chain
                .get(anchor + 1..=i + 1)?
                .iter()
                .all(|&at| coincide(from, at));
            let gap = z_of(from)? - z_of(next)?;
            let path = path_of(next.0, next.1)?;
            Some(
                all_coincide
                    && gap <= wall.max_step_mm + WATERLINE_LADDER_EPSILON
                    && (wall.admits)(next.0, path, gap),
            )
        })()
        .unwrap_or(false);
        if !skip {
            kept.push(ring);
            anchor = i;
        }
    }
    kept.push(last);
    kept
}

/// The helical waterline (D69 §2, `WaterlineConfig::helical`): the
/// levels of [`waterline_level_rings`], top first, with each chain of
/// whole rings over consecutive levels ([`chain_links`]) cut by ONE entry
/// ([`emit_chain`]).
///
/// `core`: the core zone of a tool that does not cut at its centre
/// (`tool::body::core_of`, P22-0c-2); each descending lap holds its dwell
/// rule ([`lap_count`]). `None`: a centre-cutting tool, move for move as
/// before.
///
/// The order is the level order of the stacked form: each level emits its
/// runs in turn, and a whole ring that starts a chain emits the whole
/// chain at its place. A run that is not a whole ring, and a ring that
/// matches no ring of the next level, keep the stacked form (their own
/// retract and entry). With no chain the output is the stacked form, move
/// for move.
///
/// # Errors
///
/// [`Cancelled`] when `cancel` fires.
pub fn helical_waterline(
    levels: &[LevelRings],
    params: &WaterlineParams,
    probe: &ChainLinkProbe<'_>,
    wall: Option<&WallStep<'_>>,
    core: Option<CoreZone>,
    cancel: &dyn CancelCheck,
) -> Result<Toolpath, Cancelled> {
    let polygons: Vec<Vec<Option<Polygon2>>> = levels
        .iter()
        .map(|level| level.contours.iter().map(|c| ring_polygon(c)).collect())
        .collect();
    let mut links = Vec::with_capacity(levels.len());
    for pair in polygons.windows(2) {
        check_cancel(cancel)?;
        if let [upper, lower] = pair {
            links.push(chain_links(upper, lower, params.sampling));
        }
    }
    // The run of each contour when the contour is ONE whole run: only a
    // whole ring chains (a ring the filter split stays stacked).
    let whole_run: Vec<Vec<Option<usize>>> = levels
        .iter()
        .map(|level| {
            let mut of = vec![None; level.contours.len()];
            let mut count = vec![0_usize; level.contours.len()];
            for (r, run) in level.runs.iter().enumerate() {
                if let Some(n) = count.get_mut(run.contour) {
                    *n += 1;
                }
                if run.whole
                    && let Some(slot) = of.get_mut(run.contour)
                {
                    *slot = Some(r);
                }
            }
            of.iter()
                .zip(&count)
                .map(|(&r, &n)| r.filter(|_| n == 1))
                .collect()
        })
        .collect();
    let mut consumed: Vec<Vec<bool>> = levels
        .iter()
        .map(|level| vec![false; level.contours.len()])
        .collect();
    let path_of = |k: usize, c: usize| -> Option<&[P3]> {
        let r = whole_run.get(k)?.get(c).copied().flatten()?;
        levels.get(k)?.runs.get(r).map(|run| run.path.as_slice())
    };
    let mut toolpath = Toolpath::new();
    for (k, level) in levels.iter().enumerate() {
        check_cancel(cancel)?;
        for run in &level.runs {
            if consumed
                .get(k)
                .and_then(|c| c.get(run.contour))
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            // The chain from this ring: follow the links while the next
            // ring is one whole run.
            let mut chain: Vec<(usize, usize)> = vec![(k, run.contour)];
            if path_of(k, run.contour).is_some() {
                let (mut lk, mut lc) = (k, run.contour);
                while let Some(next) = links.get(lk).and_then(|l| l.get(lc)).copied().flatten()
                    && path_of(lk + 1, next).is_some()
                {
                    lk += 1;
                    lc = next;
                    chain.push((lk, lc));
                }
            }
            if chain.len() < 2 {
                emit_run(&mut toolpath, run, params);
                continue;
            }
            for &(ck, cc) in &chain {
                if let Some(slot) = consumed.get_mut(ck).and_then(|c| c.get_mut(cc)) {
                    *slot = true;
                }
            }
            if let Some(wall) = wall {
                chain = thin_wall_chain(&chain, &polygons, &path_of, wall, params.sampling);
            }
            let rings: Vec<&[P3]> = chain
                .iter()
                .filter_map(|&(ck, cc)| path_of(ck, cc))
                .collect();
            emit_chain(&mut toolpath, &rings, params, probe, core);
        }
    }
    Ok(toolpath)
}

/// The waterline fiber lattice. This is THE one rule for the grid extent
/// and for the node coordinates.
///
/// The grid covers `bbox ± r`, padded by one sampling cell on every side
/// (R9, Corne case 2026-09-18). The cutter-location offset of a vertical
/// wall on a bbox face sits exactly at `bbox ± r`. The weave needs one free
/// node outside a blocked node to place a contour crossing, so without the
/// pad the outer loop of such a wall has no crossing on its straight sides
/// and comes back as open corner arcs. The old edge sampler hid this: its
/// bisection left the blocked interval a hair short of the fiber end, so
/// the end node read free. With exact interval ends the pad is the
/// mechanism. One cell exactly: the span grows by `2 · sampling`, so every
/// interior node keeps its coordinate.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FiberGrid {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    sampling: f64,
    /// The count of X fibers (rows).
    ny: usize,
    /// The count of Y fibers (columns).
    nx: usize,
}

impl FiberGrid {
    /// The lattice of a mesh with bbox `bbox`, for a cutter of radius `r`.
    pub(crate) fn over(bbox: &crate::geo::BoundingBox3, r: f64, sampling: f64) -> Self {
        let x_min = bbox.min.x - r - sampling;
        let x_max = bbox.max.x + r + sampling;
        let y_min = bbox.min.y - r - sampling;
        let y_max = bbox.max.y + r + sampling;
        let ny = crate::util::steps::steps(y_max - y_min, sampling).unwrap_or(0) + 1;
        let nx = crate::util::steps::steps(x_max - x_min, sampling).unwrap_or(0) + 1;
        Self {
            x_min,
            x_max,
            y_min,
            y_max,
            sampling,
            ny,
            nx,
        }
    }

    /// The Y of row `i`.
    fn row_y(&self, i: usize) -> f64 {
        self.y_min + i as f64 * self.sampling
    }

    /// The X of column `j`.
    fn col_x(&self, j: usize) -> f64 {
        self.x_min + j as f64 * self.sampling
    }

    /// The X fiber of row `i` at `z`, over the whole grid span.
    fn x_fiber(&self, i: usize, z: f64) -> Fiber {
        Fiber::new_x(self.row_y(i), z, self.x_min, self.x_max)
    }

    /// The Y fiber of column `j` at `z`, over the whole grid span.
    fn y_fiber(&self, j: usize, z: f64) -> Fiber {
        Fiber::new_y(self.col_x(j), z, self.y_min, self.y_max)
    }
}

/// The count of lattice cells between the region bbox and the free ring of
/// a [`NodeWindow`], on each side. The proof, on the X axis (the Y axis is
/// the same with rows):
///
/// 1. The X fibers (rows, at `row_y`) and the Y fibers (columns, at
///    `col_x`) come from one [`FiberGrid`]: one lattice, no offset.
/// 2. A node reads its X fiber and its Y fiber at that node. A cell reads
///    its 4 nodes and its 4 edges. An edge holds a point only when its two
///    nodes differ. The point of a horizontal edge `(k, k + 1)` is an
///    interval end of its X fiber in `[col_x(k) - 1e-10, col_x(k + 1) +
///    1e-10]` (`find_interval_boundary_x`), else the edge midpoint.
/// 3. A pushed fiber keeps its global ends and, inside the read rect, its
///    whole-grid intervals. So a pushed node and an edge between two
///    pushed nodes give the whole-grid value and point.
/// 4. The chainer links segments by lattice edge and drops a point
///    bit-equal to the point before it. The split keeps a point by a
///    test of that point only (the regions; a windowed level has no rest
///    mask and no web). `floor_contour` reads only its run, and the whole
///    flag reads only the contour length. No stage reads a cell, an edge
///    or a segment across the clip edge.
/// 5. Thus the runs keep their bits when every edge that can hold a point
///    with `x >= lo` has two pushed nodes. With `f = floor((lo - x_min) /
///    s)`, such an edge `(k, k + 1)` has `col_x(k + 1) + 1e-10 >= lo`, so
///    `k + 1 >= f`: the 1e-10 slack (and a `col_x(f)` that rounds above
///    `lo`) admits `k + 1 = f`. Node `f - 1` must be pushed, so the ring
///    sits at `f - 2`. With the ring at `f - 2`, a ring edge holds `x <=
///    col_x(f - 1) + 1e-10 < lo`. The `hi` side is the mirror, with `ceil`.
///
/// Pad 1 fails: a wall offset ON the node `col_x(f) = lo` (the pedestal at
/// X 8.0) puts the same interval end on the ring edge `(f - 1, f)`, inside
/// the region, where the whole grid has no crossing
/// (`a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow`).
const WINDOW_PAD: usize = 2;

/// The lattice nodes that one region level reads: global row and column
/// indices of a [`FiberGrid`], inclusive.
///
/// The window is the union bbox of the regions, plus [`WINDOW_PAD`] cells
/// on each side, clamped to the grid. An edge row or column of the window that is
/// not an edge of the grid is the free ring: its fiber is not pushed, so
/// its nodes read free and every loop in the window closes. The pushed
/// nodes then hold every cell that can give a point inside the regions.
#[derive(Debug, Clone)]
pub struct NodeWindow {
    rows: std::ops::RangeInclusive<usize>,
    cols: std::ops::RangeInclusive<usize>,
}

impl NodeWindow {
    /// The window of `regions` on `grid`. `None` when the regions are
    /// empty, or when their bbox does not meet the grid: the caller then
    /// reads the whole grid.
    pub(crate) fn around(grid: &FiberGrid, regions: &RegionSet<'_>) -> Option<Self> {
        let (x_lo, y_lo, x_hi, y_hi) = regions.as_slice().iter().map(Polygon2::bbox).fold(
            None,
            |acc: Option<(f64, f64, f64, f64)>, [x0, y0, x1, y1]| {
                Some(match acc {
                    Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
                    None => (x0, y0, x1, y1),
                })
            },
        )?;
        if x_hi < grid.x_min || x_lo > grid.x_max || y_hi < grid.y_min || y_lo > grid.y_max {
            return None;
        }
        let rows = Self::span(y_lo, y_hi, grid.y_min, grid.sampling, grid.ny)?;
        let cols = Self::span(x_lo, x_hi, grid.x_min, grid.sampling, grid.nx)?;
        Some(Self { rows, cols })
    }

    /// The node range of the bbox span `lo..hi` on one axis of the grid:
    /// `[floor - WINDOW_PAD, ceil + WINDOW_PAD]`, clamped to `[0, n - 1]`.
    fn span(
        lo: f64,
        hi: f64,
        min: f64,
        sampling: f64,
        n: usize,
    ) -> Option<std::ops::RangeInclusive<usize>> {
        let last = n.checked_sub(1)?;
        let first = crate::util::steps::whole_steps(lo - min, sampling)?.saturating_sub(WINDOW_PAD);
        let end = crate::util::steps::steps(hi - min, sampling)?
            .saturating_add(WINDOW_PAD)
            .min(last);
        (first <= end).then_some(first..=end)
    }

    /// True when row `i` is a free-ring row: an edge row of the window that
    /// is not an edge row of the grid.
    fn is_free_ring_row(&self, i: usize, grid: &FiberGrid) -> bool {
        Self::is_ring(&self.rows, i, grid.ny)
    }

    /// True when column `j` is a free-ring column.
    fn is_free_ring_col(&self, j: usize, grid: &FiberGrid) -> bool {
        Self::is_ring(&self.cols, j, grid.nx)
    }

    fn is_ring(range: &std::ops::RangeInclusive<usize>, k: usize, n: usize) -> bool {
        (k == *range.start() && k != 0) || (k == *range.end() && k + 1 != n)
    }

    /// The rows whose X fibers the window pushes (the ring excluded).
    fn pushed_rows(&self, grid: &FiberGrid) -> std::ops::RangeInclusive<usize> {
        Self::pushed(&self.rows, grid.ny)
    }

    /// The columns whose Y fibers the window pushes (the ring excluded).
    fn pushed_cols(&self, grid: &FiberGrid) -> std::ops::RangeInclusive<usize> {
        Self::pushed(&self.cols, grid.nx)
    }

    fn pushed(
        range: &std::ops::RangeInclusive<usize>,
        n: usize,
    ) -> std::ops::RangeInclusive<usize> {
        let (s, e) = (*range.start(), *range.end());
        let s = if s != 0 { s + 1 } else { s };
        let e = if e + 1 != n { e.saturating_sub(1) } else { e };
        s..=e
    }

    /// The count of fibers that the window pushes at one level.
    fn pushed_fiber_count(&self, grid: &FiberGrid) -> usize {
        self.pushed_rows(grid).count() + self.pushed_cols(grid).count()
    }

    /// The XY rect of the pushed nodes (the ring excluded).
    fn read_rect(&self, grid: &FiberGrid) -> ReadRect {
        let (rows, cols) = (self.pushed_rows(grid), self.pushed_cols(grid));
        ReadRect {
            x_lo: grid.col_x(*cols.start()),
            x_hi: grid.col_x(*cols.end()),
            y_lo: grid.row_y(*rows.start()),
            y_hi: grid.row_y(*rows.end()),
        }
    }
}

/// The contours at `z` from the push cutter and the weave.
///
/// `window`: `None` pushes the whole [`FiberGrid`]. `Some` pushes only the
/// fibers of the window ([`NodeWindow`]), on the same lattice and with the
/// same global fiber ends. Every contour point inside the regions of the
/// window is then the same `f64` as in the whole grid. The contour order
/// and the loop starts can differ, so a windowed caller sorts its runs
/// ([`run_order_key`]).
pub fn waterline_contours_with_cancel(
    mesh: &TriangleMesh,
    index: &SpatialIndex,
    cutter: &dyn MillingCutter,
    z: f64,
    sampling: f64,
    window: Option<&NodeWindow>,
    cancel: &dyn CancelCheck,
) -> Result<Vec<Vec<P3>>, Cancelled> {
    let grid = FiberGrid::over(&mesh.bbox, cutter.radius(), sampling);
    // The X fibers first, then the Y fibers, in one batch. A fiber is
    // pushed on its own, so one batch gives each fiber the interval two
    // batches give it. W6.1: the batch polls `cancel` between its chunks,
    // so a cancel stops a level inside the push cutter. The two batches of
    // the uncancellable `rayon::join` could not: `&dyn CancelCheck` is not
    // `Sync`, so that join polled only after both batches ended. One batch
    // keeps the parallelism; it runs each chunk of fibers on the pool.
    let Some(window) = window else {
        let mut fibers: Vec<Fiber> = Vec::with_capacity(grid.ny + grid.nx);
        fibers.extend((0..grid.ny).map(|i| grid.x_fiber(i, z)));
        fibers.extend((0..grid.nx).map(|j| grid.y_fiber(j, z)));
        batch_push_cutter_with_cancel(&mut fibers, mesh, index, cutter, None, cancel)?;
        // The batch polls before each chunk; this poll covers the last one.
        check_cancel(cancel)?;
        let (x_fibers, y_fibers) = fibers.split_at(grid.ny);
        return Ok(weave_contours(x_fibers, y_fibers, z));
    };
    // The windowed sub-grid. Each fiber keeps the GLOBAL ends, so `tval`
    // and `point` give the same bits as in the whole grid. The pushed
    // fibers go in one batch; the free-ring fibers stay empty.
    let (rows, cols) = (window.pushed_rows(&grid), window.pushed_cols(&grid));
    let n_rows = rows.clone().count();
    let mut pushed: Vec<Fiber> = Vec::with_capacity(window.pushed_fiber_count(&grid));
    pushed.extend(rows.map(|i| grid.x_fiber(i, z)));
    pushed.extend(cols.map(|j| grid.y_fiber(j, z)));
    let read = window.read_rect(&grid);
    batch_push_cutter_with_cancel(&mut pushed, mesh, index, cutter, Some(read), cancel)?;
    check_cancel(cancel)?;
    let pushed_y = pushed.split_off(n_rows);
    let mut pushed_x = pushed.into_iter();
    let mut pushed_y = pushed_y.into_iter();
    let x_fibers: Vec<Fiber> = window
        .rows
        .clone()
        .filter_map(|i| {
            if window.is_free_ring_row(i, &grid) {
                Some(grid.x_fiber(i, z))
            } else {
                pushed_x.next()
            }
        })
        .collect();
    let y_fibers: Vec<Fiber> = window
        .cols
        .clone()
        .filter_map(|j| {
            if window.is_free_ring_col(j, &grid) {
                Some(grid.y_fiber(j, z))
            } else {
                pushed_y.next()
            }
        })
        .collect();
    Ok(weave_contours(&x_fibers, &y_fibers, z))
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::mesh::{SpatialIndex, make_test_hemisphere};
    use crate::tool::{BallEndmill, TaperedBallEndmill};
    use crate::toolpath::MoveType;

    #[test]
    fn z_levels_matches_generator_ladder() {
        // R2.8: the exposed ladder must match the generator's own
        // start-down-to-final stepping exactly (same 1e-10 tail epsilon).
        let levels = waterline_z_levels(10.0, 0.0, 2.5);
        assert_eq!(levels, vec![10.0, 7.5, 5.0, 2.5, 0.0]);
    }

    #[test]
    fn z_levels_empty_when_start_below_final() {
        assert!(waterline_z_levels(-1.0, 0.0, 1.0).is_empty());
    }

    #[test]
    fn test_waterline_hemisphere_midheight() {
        let mesh = make_test_hemisphere(20.0, 32);
        let index = SpatialIndex::build(&mesh, 10.0);
        let tool = BallEndmill::new(6.0, 25.0);

        let contours = waterline_contours(&mesh, &index, &tool, 10.0, 2.0);
        // At z=10 (midway), should find at least one contour
        assert!(
            !contours.is_empty(),
            "Should find contours at z=10 on hemisphere"
        );
    }

    #[test]
    fn test_waterline_above_mesh() {
        let mesh = make_test_hemisphere(20.0, 16);
        let index = SpatialIndex::build(&mesh, 10.0);
        let tool = BallEndmill::new(6.0, 25.0);

        let contours = waterline_contours(&mesh, &index, &tool, 25.0, 2.0);
        assert!(contours.is_empty(), "No contours above mesh");
    }

    #[test]
    fn test_waterline_well_below_mesh() {
        let mesh = make_test_hemisphere(20.0, 16);
        let index = SpatialIndex::build(&mesh, 10.0);
        let tool = BallEndmill::new(6.0, 25.0);

        // Well below the mesh — z=-30. G-FLUTETOP: the cutter has no top (the
        // shank and the holder stand above the 25 mm flutes), so the
        // hemisphere still blocks the tool under it. One loop: the base rim
        // (radius 20) offset by the ball radius 3. It used to read free.
        let contours = waterline_contours(&mesh, &index, &tool, -30.0, 2.0);
        assert_eq!(contours.len(), 1, "one loop round the footprint");
        let mean_r = contours[0]
            .iter()
            .map(|p| (p.x * p.x + p.y * p.y).sqrt())
            .sum::<f64>()
            / contours[0].len() as f64;
        assert!(
            (mean_r - 23.0).abs() < 1.0,
            "loop mean radius {mean_r}, expected about 23"
        );
    }

    #[test]
    fn test_waterline_toolpath_multiple_z() {
        let mesh = make_test_hemisphere(20.0, 32);
        let index = SpatialIndex::build(&mesh, 10.0);
        let tool = BallEndmill::new(6.0, 25.0);

        let params = WaterlineParams {
            sampling: 2.0,
            feed_rate: 1000.0,
            plunge_rate: 500.0,
            safe_z: 25.0,
            stock_to_leave: 0.0,
            climb: true,
        };

        let tp = crate::interrupt::run_uncancellable(|cancel| {
            waterline_toolpath_with_cancel(
                &mesh, &index, &tool, 15.0, 5.0, 5.0, &params, None, cancel,
            )
        });
        // Should have multiple Z levels: 15, 10, 5
        assert!(!tp.moves.is_empty(), "Waterline toolpath should have moves");

        // Should have rapids (retracts between contours)
        let rapids = tp
            .moves
            .iter()
            .filter(|m| m.move_type == MoveType::Rapid)
            .count();
        assert!(rapids >= 2, "Should have retracts between Z levels");
    }

    #[test]
    fn test_waterline_contour_is_roughly_circular() {
        let mesh = make_test_hemisphere(20.0, 32);
        let index = SpatialIndex::build(&mesh, 10.0);
        let tool = BallEndmill::new(6.0, 25.0);

        let contours = waterline_contours(&mesh, &index, &tool, 10.0, 1.5);
        if contours.is_empty() {
            return; // Skip if no contours found (sampling too coarse)
        }

        let contour = &contours[0];
        // Hemisphere at z=10: radius = sqrt(20^2 - 10^2) = sqrt(300) ≈ 17.3
        // With ball cutter r=3, CL radius ≈ 17.3 + 3 = 20.3 (outer) or 17.3 - 3 = 14.3 (inner)
        // Points should be roughly equidistant from center
        let cx: f64 = contour.iter().map(|p| p.x).sum::<f64>() / contour.len() as f64;
        let cy: f64 = contour.iter().map(|p| p.y).sum::<f64>() / contour.len() as f64;

        // Check that points are approximately on a circle
        let radii: Vec<f64> = contour
            .iter()
            .map(|p| {
                let dx = p.x - cx;
                let dy = p.y - cy;
                (dx * dx + dy * dy).sqrt()
            })
            .collect();
        let mean_r = radii.iter().sum::<f64>() / radii.len() as f64;

        // All radii should be within 50% of mean (rough check for circular shape)
        for &r in &radii {
            assert!(
                r > mean_r * 0.5 && r < mean_r * 1.5,
                "Point radius {} far from mean {}, contour may not be circular",
                r,
                mean_r
            );
        }
    }

    /// A 40 mm floor at Z 0 with a 10 mm box at its centre, 10 mm tall:
    /// four vertical walls at X ±5 and Y ±5.
    fn pedestal_mesh() -> TriangleMesh {
        let vertices = vec![
            P3::new(-20.0, -20.0, 0.0),
            P3::new(20.0, -20.0, 0.0),
            P3::new(20.0, 20.0, 0.0),
            P3::new(-20.0, 20.0, 0.0),
            P3::new(-5.0, -5.0, 0.0),
            P3::new(5.0, -5.0, 0.0),
            P3::new(5.0, 5.0, 0.0),
            P3::new(-5.0, 5.0, 0.0),
            P3::new(-5.0, -5.0, 10.0),
            P3::new(5.0, -5.0, 10.0),
            P3::new(5.0, 5.0, 10.0),
            P3::new(-5.0, 5.0, 10.0),
        ];
        let mut triangles = vec![[0, 1, 2], [0, 2, 3], [8, 9, 10], [8, 10, 11]];
        for k in 0..4_u32 {
            let n = (k + 1) % 4;
            triangles.push([4 + k, 4 + n, 8 + n]);
            triangles.push([4 + k, 8 + n, 8 + k]);
        }
        TriangleMesh::from_raw(vertices, triangles)
    }

    /// WATERLINE_DIRECTION_DESIGN S2: the pedestal at Z 5.0 with a 6 mm
    /// ball and sampling 0.5 puts the cutter-location walls at X ±8.0 and
    /// Y ±8.0, ON lattice nodes. The crossing points of two lattice edges
    /// are then bit-equal, and the old chainer by distance ran this boss
    /// ring counter-clockwise (`pcw/step3_lib.log`). The chainer by lattice
    /// edge keeps the material on the right of every segment: the point a
    /// quarter `sampling` to the right of each segment midpoint lies in the
    /// analytic blocked set (closer than the tool radius to the box).
    #[test]
    fn a_ring_on_lattice_nodes_keeps_its_direction() {
        let mesh = pedestal_mesh();
        let index = SpatialIndex::build(&mesh, 2.0);
        let tool = BallEndmill::new(6.0, 25.0);
        let sampling = 0.5;
        let contours = waterline_contours(&mesh, &index, &tool, 5.0, sampling);
        assert_eq!(
            contours.len(),
            1,
            "the pedestal gives {} rings",
            contours.len()
        );
        let ring = &contours[0];
        let box_distance = |x: f64, y: f64| {
            let dx = (x.abs() - 5.0).max(0.0);
            let dy = (y.abs() - 5.0).max(0.0);
            (dx * dx + dy * dy).sqrt()
        };
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = (dx * dx + dy * dy).sqrt();
            assert!(len > 0.0, "segment {i} has zero length: {a:?}");
            // A segment of a few ulps joins two crossing points of one
            // node. It runs across the wall, so its side carries no
            // direction; the segments on each side of it do.
            if len < 1e-9 {
                continue;
            }
            let probe_x = 0.5 * (a.x + b.x) + 0.25 * sampling * dy / len;
            let probe_y = 0.5 * (a.y + b.y) - 0.25 * sampling * dx / len;
            assert!(
                box_distance(probe_x, probe_y) < 3.0,
                "segment {i} {a:?} -> {b:?} has the material on its left"
            );
        }
    }

    /// The count of the segments of `path` (closed when `closed`) whose
    /// point a quarter `sampling` to the side `side` (+1 right, -1 left)
    /// of the midpoint is NOT in the blocked set of the pedestal (closer
    /// than the 3 mm tool radius to the box). Zero: the material is on that
    /// side of every segment.
    fn segments_without_material(path: &[P3], closed: bool, side: f64, sampling: f64) -> usize {
        let box_distance = |x: f64, y: f64| {
            let dx = (x.abs() - 5.0).max(0.0);
            let dy = (y.abs() - 5.0).max(0.0);
            (dx * dx + dy * dy).sqrt()
        };
        let n = path.len();
        let count = if closed { n } else { n.saturating_sub(1) };
        (0..count)
            .filter(|&i| {
                let (a, b) = (path[i], path[(i + 1) % n]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let len = (dx * dx + dy * dy).sqrt();
                // A segment of a few ulps runs across the wall: no side.
                if len < 1e-9 {
                    return false;
                }
                let probe_x = 0.5 * (a.x + b.x) + side * 0.25 * sampling * dy / len;
                let probe_y = 0.5 * (a.y + b.y) - side * 0.25 * sampling * dx / len;
                box_distance(probe_x, probe_y) >= 3.0
            })
            .count()
    }

    /// WATERLINE_DIRECTION_DESIGN S4 (`in_cut_order`): `climb == false`
    /// gives the exact reverse of each ring of the level, with the same
    /// first point (`[p0, pn-1, .., p1]`). The emitted runs, whole and
    /// split by a boundary region, then have the material on their LEFT
    /// (a conventional cut); `climb == true` keeps it on their right.
    #[test]
    fn a_conventional_ring_is_the_exact_reverse_g_wlclimb() {
        let mesh = pedestal_mesh();
        let index = SpatialIndex::build(&mesh, 2.0);
        let tool = BallEndmill::new(6.0, 25.0);
        let sampling = 0.5;
        let params = |climb| WaterlineParams {
            sampling,
            feed_rate: 1000.0,
            plunge_rate: 500.0,
            safe_z: 25.0,
            stock_to_leave: 0.0,
            climb,
        };
        // The left half of the floor: it splits the boss ring into one
        // open run.
        let left_half = crate::polygon::Polygon2::new(vec![
            crate::geo::P2::new(-20.0, -20.0),
            crate::geo::P2::new(0.0, -20.0),
            crate::geo::P2::new(0.0, 20.0),
            crate::geo::P2::new(-20.0, 20.0),
        ]);
        let regions = std::slice::from_ref(&left_half);
        let region_set = RegionSet::from_slice(regions);
        let never_cancel = || false;
        for boundary in [None, Some(&region_set)] {
            let filter = RunFilter {
                boundary_regions: boundary,
                ..RunFilter::default()
            };
            let level = |climb| {
                waterline_level_rings(
                    &mesh,
                    &index,
                    &tool,
                    5.0,
                    &params(climb),
                    &filter,
                    &never_cancel,
                )
                .unwrap()
            };
            let (climb, conventional) = (level(true), level(false));
            assert_eq!(climb.contours.len(), 1, "the pedestal gives one ring");
            assert_eq!(climb.contours.len(), conventional.contours.len());
            for (c, (r_true, r_false)) in climb
                .contours
                .iter()
                .zip(&conventional.contours)
                .enumerate()
            {
                let n = r_true.len();
                assert!(n >= 3, "ring {c} has {n} points");
                assert_eq!(r_false.len(), n, "ring {c}: the reverse changes the count");
                assert_eq!(r_false[0], r_true[0], "ring {c}: the first point moves");
                for i in 1..n {
                    assert_eq!(
                        r_false[i],
                        r_true[n - i],
                        "ring {c}: point {i} is not the reverse"
                    );
                }
            }
            assert!(!climb.runs.is_empty(), "the level gives no run");
            assert_eq!(climb.runs.len(), conventional.runs.len());
            for (run_true, run_false) in climb.runs.iter().zip(&conventional.runs) {
                assert_eq!(run_true.whole, boundary.is_none());
                assert_eq!(run_false.whole, run_true.whole);
                let closed = run_true.whole;
                assert_eq!(
                    segments_without_material(&run_true.path, closed, 1.0, sampling),
                    0,
                    "climb: a segment has the material on its left"
                );
                assert_eq!(
                    segments_without_material(&run_false.path, closed, -1.0, sampling),
                    0,
                    "conventional: a segment has the material on its right"
                );
            }
        }
    }

    // ── P2.3: boundary_regions pre-clip ──────────────────────────────

    #[test]
    fn waterline_boundary_regions_confines_cuts_to_region() {
        let mesh = make_test_hemisphere(20.0, 32);
        let index = SpatialIndex::build(&mesh, 10.0);
        let tool = BallEndmill::new(6.0, 25.0);
        let params = WaterlineParams {
            sampling: 2.0,
            feed_rate: 1000.0,
            plunge_rate: 500.0,
            safe_z: 25.0,
            stock_to_leave: 0.0,
            climb: true,
        };
        let never_cancel = || false;

        // Left half of the hemisphere's XY footprint.
        let bbox = &mesh.bbox;
        let left_half = crate::polygon::Polygon2::new(vec![
            crate::geo::P2::new(bbox.min.x, bbox.min.y),
            crate::geo::P2::new(0.0, bbox.min.y),
            crate::geo::P2::new(0.0, bbox.max.y),
            crate::geo::P2::new(bbox.min.x, bbox.max.y),
        ]);

        let left_half_regions = std::slice::from_ref(&left_half);
        let region_set = RegionSet::from_slice(left_half_regions);
        let tp = waterline_toolpath_with_cancel(
            &mesh,
            &index,
            &tool,
            15.0,
            5.0,
            5.0,
            &params,
            Some(&region_set),
            &never_cancel,
        )
        .unwrap();

        let tol = 1e-6;
        let mut saw_cut = false;
        for m in &tp.moves {
            if let MoveType::Linear { .. } = m.move_type {
                saw_cut = true;
                assert!(
                    m.target.x <= tol,
                    "feed move X={:.3} escaped the left-half boundary region",
                    m.target.x
                );
            }
        }
        assert!(saw_cut, "expected at least one feed move");
    }
    // ── GEN_PUSHCUTTER: the windowed level ───────────────────────────

    fn window_params() -> WaterlineParams {
        WaterlineParams {
            sampling: 0.5,
            feed_rate: 1000.0,
            plunge_rate: 500.0,
            safe_z: 30.0,
            stock_to_leave: 0.0,
            climb: true,
        }
    }

    /// The runs of one level of `regions`, pushed on `grid`.
    fn level_runs(
        mesh: &TriangleMesh,
        index: &SpatialIndex,
        cutter: &dyn MillingCutter,
        z: f64,
        regions: &RegionSet<'_>,
        grid: GridScope,
    ) -> Vec<LevelRun> {
        let filter = RunFilter {
            boundary_regions: Some(regions),
            grid,
            ..RunFilter::default()
        };
        crate::interrupt::run_uncancellable(|cancel| {
            waterline_level_rings(mesh, index, cutter, z, &window_params(), &filter, cancel)
        })
        .runs
    }

    /// One case of the window sentry.
    struct WindowCase {
        name: &'static str,
        mesh: TriangleMesh,
        cutter: Box<dyn MillingCutter>,
        regions: Vec<Polygon2>,
        levels: Vec<f64>,
    }

    /// What one case shows, for the non-vacuity checks.
    #[derive(Default)]
    struct WindowSeen {
        runs: usize,
        partial: usize,
        /// The most runs that one contour of one level gives.
        runs_per_contour: usize,
        /// The window starts at grid row 0 and grid column 0.
        at_grid_edge: bool,
        /// The oracle runs, for a case that checks a lattice line.
        oracle: Vec<LevelRun>,
        /// The whole-grid weave gives its runs out of the run order at one
        /// level at least, so a level without the sort shows a change.
        weave_out_of_order: bool,
    }

    #[expect(
        clippy::panic,
        reason = "test code: a case with no window is a broken fixture"
    )]
    fn check_window_case(case: &WindowCase) -> WindowSeen {
        let index = SpatialIndex::build(&case.mesh, 2.0);
        let cutter = case.cutter.as_ref();
        let regions = RegionSet::from_slice(&case.regions);
        let grid = FiberGrid::over(&case.mesh.bbox, cutter.radius(), window_params().sampling);
        let window = NodeWindow::around(&grid, &regions)
            .unwrap_or_else(|| panic!("{}: the regions give no window", case.name));
        assert!(
            window.pushed_fiber_count(&grid) < grid.ny + grid.nx,
            "{}: the window is not a strict sub-grid",
            case.name
        );
        let mut seen = WindowSeen {
            at_grid_edge: *window.rows.start() == 0 && *window.cols.start() == 0,
            ..WindowSeen::default()
        };
        for &z in &case.levels {
            let got = level_runs(
                &case.mesh,
                &index,
                cutter,
                z,
                &regions,
                GridScope::AroundBoundary,
            );
            let whole = level_runs(&case.mesh, &index, cutter, z, &regions, GridScope::Whole);
            let mut counts = std::collections::HashMap::new();
            for run in &whole {
                *counts.entry(run.contour).or_insert(0_usize) += 1;
            }
            seen.runs_per_contour = seen
                .runs_per_contour
                .max(counts.values().copied().max().unwrap_or(0));
            seen.weave_out_of_order |= !whole.is_sorted_by(|a, b| run_order_key(a, b).is_le());
            let mut want = whole;
            want.sort_by(run_order_key);
            assert_eq!(
                got.len(),
                want.len(),
                "{} z {z}: the window gives {} runs, the whole grid {}",
                case.name,
                got.len(),
                want.len()
            );
            for (k, (g, w)) in got.iter().zip(&want).enumerate() {
                assert_eq!(g.whole, w.whole, "{} z {z} run {k}: whole flag", case.name);
                assert_eq!(
                    g.path.len(),
                    w.path.len(),
                    "{} z {z} run {k}: point count",
                    case.name
                );
                for (i, (p, q)) in g.path.iter().zip(&w.path).enumerate() {
                    assert!(
                        p.x.to_bits() == q.x.to_bits()
                            && p.y.to_bits() == q.y.to_bits()
                            && p.z.to_bits() == q.z.to_bits(),
                        "{} z {z} run {k} point {i}: window {p:?}, whole grid {q:?}",
                        case.name
                    );
                }
            }
            seen.runs += want.len();
            seen.partial += want.iter().filter(|r| !r.whole).count();
            seen.oracle.extend(want);
        }
        assert!(seen.runs > 0, "{}: no run in the regions", case.name);
        assert!(seen.partial > 0, "{}: no partial run", case.name);
        seen
    }

    /// GEN_PUSHCUTTER_DESIGN section 4: a level that pushes only the
    /// fibers near its regions gives the runs of the whole grid, in the
    /// run order, bit for bit.
    #[test]
    fn a_windowed_level_keeps_the_whole_grid_runs_g_pcwindow() {
        let ball = || -> Box<dyn MillingCutter> { Box::new(BallEndmill::new(6.0, 25.0)) };
        let pedestal = pedestal_mesh();
        let lattice = FiberGrid::over(&pedestal.bbox, 3.0, 0.5);
        let (x0, y0) = (lattice.col_x(59), lattice.row_y(43));
        // The wall offset of the pedestal: the wall at X 5.0 plus the ball
        // radius 3.0. It sits on lattice column 63: x_min = -20.0 - 3.0 -
        // 0.5 = -23.5, and -23.5 + 63 · 0.5 = 8.0.
        let wall_x = lattice.col_x(63);
        assert_eq!(wall_x.to_bits(), (5.0_f64 + 3.0).to_bits());
        let cases = [
            WindowCase {
                name: "a wall ring crosses the region edge",
                mesh: pedestal_mesh(),
                cutter: ball(),
                regions: vec![
                    Polygon2::rectangle(6.3, -3.1, 10.2, 4.6),
                    Polygon2::rectangle(-10.4, -2.7, -6.2, 3.3),
                ],
                levels: vec![2.5, 5.0, 7.5],
            },
            WindowCase {
                name: "the region touches the grid edge",
                mesh: pedestal_mesh(),
                cutter: ball(),
                regions: vec![Polygon2::rectangle(-30.0, -30.0, -6.6, 2.2)],
                levels: vec![2.5, 5.0, 7.5],
            },
            WindowCase {
                name: "the region bbox edge lies on a lattice line",
                mesh: pedestal_mesh(),
                cutter: ball(),
                regions: vec![Polygon2::rectangle(x0, y0, 12.0, 9.0)],
                levels: vec![2.5, 5.0, 7.5],
            },
            WindowCase {
                name: "a tapered shaft wider than the tip",
                mesh: pedestal_mesh(),
                cutter: Box::new(TaperedBallEndmill::new(2.0, 30.0, 6.0, 4.0).unwrap()),
                regions: vec![Polygon2::rectangle(7.0, -3.3, 12.0, 3.6)],
                levels: vec![1.0, 2.5, 4.0],
            },
            WindowCase {
                name: "a curved surface",
                mesh: make_test_hemisphere(20.0, 32),
                cutter: ball(),
                regions: vec![Polygon2::rectangle(-6.2, 12.3, 6.4, 20.9)],
                levels: vec![4.0, 8.0, 12.0],
            },
            WindowCase {
                name: "the ring order is not the run order",
                mesh: pedestal_mesh(),
                cutter: ball(),
                regions: vec![
                    Polygon2::rectangle(6.3, -3.1, 10.2, 4.6),
                    Polygon2::rectangle(-3.3, 6.4, 3.7, 10.1),
                    Polygon2::rectangle(-10.4, -1.2, -6.2, 3.3),
                ],
                levels: vec![2.5, 5.0, 7.5],
            },
            // WINDOW_PAD: the region bbox starts ON the wall offset node.
            // The interval end 8.0 is then also the crossing of the edge
            // (7.5, 8.0). With pad 1 that edge touches the free ring, and
            // the window gives a crossing that the whole grid does not.
            WindowCase {
                name: "the region edge lies on a wall offset node",
                mesh: pedestal_mesh(),
                cutter: ball(),
                regions: vec![Polygon2::rectangle(wall_x, -3.0, 12.0, 3.0)],
                levels: vec![2.5, 5.0, 7.5],
            },
        ];
        let seen: Vec<WindowSeen> = cases.iter().map(check_window_case).collect();
        assert!(
            seen[6]
                .oracle
                .iter()
                .any(|run| run.path.iter().any(|p| p.x.to_bits() == wall_x.to_bits())),
            "the wall node case has no run point on the wall offset"
        );
        assert!(
            seen[0].runs_per_contour >= 2,
            "the wall ring case gives no contour with two runs"
        );
        assert!(seen[1].at_grid_edge, "the grid edge case does not clamp");
        let on_line = |run: &LevelRun| {
            run.path
                .iter()
                .any(|p| p.x.to_bits() == x0.to_bits() || p.y.to_bits() == y0.to_bits())
        };
        assert!(
            seen[2].oracle.iter().any(on_line),
            "the lattice line case has no run point on the bbox edge"
        );
        assert!(
            seen[5].weave_out_of_order,
            "the ring order case gives its runs in the run order"
        );
    }
}
