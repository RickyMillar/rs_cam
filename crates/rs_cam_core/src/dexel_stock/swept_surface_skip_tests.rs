//! K1 sentry (sim perf 2026-12-09): the surface skip of the two chunk
//! kernels changes no bit.
//!
//! Each case runs a script of stamps on two equal copies of a grid: one copy
//! with `SurfaceSkip::On`, one with `SurfaceSkip::Off` (the code before K1).
//! After each stamp the test compares, by bits, the rays, `conservative_top`,
//! `machined`, the replay record, the level pools, and every field of every
//! partial. The test-only probe counts the cells that took the skip; the
//! cases that aim at the skip assert that it fired.

use super::*;
use crate::dexel_stock::stamping::{
    PlaybackPartial, SURFACE_SKIP_SAFETY, SurfaceSkip, SurfaceSkipFloor, segment_cell_coverage,
    stamp_segment_on_band, surface_skip_probe,
};
use crate::geo::{BoundingBox3, P3};
use crate::stock::material_slot::MaterialSlot;
use crate::stock::radial_profile::{DropModel, LUT_SAMPLES, RadialProfileLUT};
use crate::tool::{
    BallEndmill, BullNoseEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill, VBitEndmill,
};

type Pt = (f64, f64, f64);

/// Which chunk kernel a script runs through.
#[derive(Clone, Copy, Debug)]
enum Kernel {
    /// `stamp_chunk` with a `ChunkKind::Swept` job of `bins` bins.
    Swept,
    /// `stamp_segment_on_band`, one call for each subsegment.
    Playback,
}

/// One stamp of a script: a move and its subsegment count.
#[derive(Clone, Copy, Debug)]
struct Stamp {
    s: Pt,
    e: Pt,
    bins: usize,
}

fn stamp(s: Pt, e: Pt, bins: usize) -> Stamp {
    Stamp { s, e, bins }
}

fn tools() -> Vec<(&'static str, Box<dyn MillingCutter>)> {
    vec![
        ("ball_6", Box::new(BallEndmill::new(6.0, 25.0))),
        (
            "tapered_ball_1_7deg",
            Box::new(TaperedBallEndmill::new(1.0, 7.0, 6.0, 25.0).unwrap()),
        ),
        (
            "bullnose_6r1",
            Box::new(BullNoseEndmill::new(6.0, 1.0, 25.0).unwrap()),
        ),
        (
            "vbit_60",
            Box::new(VBitEndmill::new(12.7, 60.0, 0.0, 20.0).unwrap()),
        ),
        ("flat_6", Box::new(FlatEndmill::new(6.0, 25.0))),
    ]
}

fn block() -> DexelGrid {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(30.0, 24.0, 12.0),
    };
    DexelGrid::z_grid_from_bounds(&bbox, 0.25)
}

// ── Bit compares ────────────────────────────────────────────────────────

fn assert_grids_equal(a: &DexelGrid, b: &DexelGrid, what: &str) {
    assert_eq!(a.cell_count(), b.cell_count(), "{what}: ray count");
    for (i, (ra, rb)) in a.rays().zip(b.rays()).enumerate() {
        assert_eq!(ra.len(), rb.len(), "{what}: cell {i} segment count");
        for (sa, sb) in ra.iter().zip(rb.iter()) {
            assert_eq!(
                (sa.enter.to_bits(), sa.exit.to_bits(), sa.material),
                (sb.enter.to_bits(), sb.exit.to_bits(), sb.material),
                "{what}: cell {i} ray bits"
            );
        }
    }
    for (i, (ca, cb)) in a
        .conservative_top
        .iter()
        .zip(b.conservative_top.iter())
        .enumerate()
    {
        assert_eq!(
            ca.to_bits(),
            cb.to_bits(),
            "{what}: conservative_top at {i}"
        );
    }
    assert_eq!(a.machined, b.machined, "{what}: machined");
    assert_eq!(
        a.has_added_material, b.has_added_material,
        "{what}: has_added_material"
    );
    assert_eq!(
        a.toolpath_cells.len(),
        b.toolpath_cells.len(),
        "{what}: record length"
    );
    for (i, (ca, cb)) in a
        .toolpath_cells
        .iter()
        .zip(b.toolpath_cells.iter())
        .enumerate()
    {
        assert_eq!(
            (ca.base.to_bits(), ca.slot),
            (cb.base.to_bits(), cb.slot),
            "{what}: record of cell {i}"
        );
    }
    assert_eq!(
        a.toolpath_pools.len(),
        b.toolpath_pools.len(),
        "{what}: pool count"
    );
    for (i, (pa, pb)) in a
        .toolpath_pools
        .iter()
        .zip(b.toolpath_pools.iter())
        .enumerate()
    {
        // `LevelPool` has private fields and no `PartialEq`. Its `Debug`
        // text writes every level (an `f32` prints so that it reads back to
        // the same bits, apart from a NaN payload) and the free list.
        assert_eq!(
            (pa.high_water(), pa.live(), pa.bytes()),
            (pb.high_water(), pb.live(), pb.bytes()),
            "{what}: pool {i} counts"
        );
        assert_eq!(format!("{pa:?}"), format!("{pb:?}"), "{what}: pool {i}");
    }
}

fn partial_bits(p: &StampPartial) -> [u64; 13] {
    [
        p.pre_volume.to_bits(),
        p.post_volume.to_bits(),
        u64::from(p.engaged_top.to_bits()),
        u64::from(p.engaged_low.to_bits()),
        u64::from(p.layer.to_bits()),
        p.perp_min.to_bits(),
        p.perp_max.to_bits(),
        u64::from(p.degenerate),
        p.descent.to_bits(),
        p.removed_volume.to_bits(),
        u64::from(p.bbox_cells),
        u64::from(p.cells_skipped),
        u64::from(p.stamp_skipped),
    ]
}

fn assert_partials_equal(a: &[StampPartial], b: &[StampPartial], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: partial count");
    for (i, (pa, pb)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(partial_bits(pa), partial_bits(pb), "{what}: partial {i}");
        // `SlotTally` derives `PartialEq` over its bytes, so this compares
        // the bits of the tally.
        assert_eq!(
            pa.removed_by_slot, pb.removed_by_slot,
            "{what}: partial {i} slot tally"
        );
    }
}

fn assert_playback_equal(a: &[PlaybackPartial], b: &[PlaybackPartial], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: partial count");
    for (i, (pa, pb)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(
            (pa.bbox_cells, pa.stamp_skipped),
            (pb.bbox_cells, pb.stamp_skipped),
            "{what}: playback partial {i}"
        );
    }
}

// ── The runs ────────────────────────────────────────────────────────────

/// Stamp `st` into `grid` through `kernel` with `skip`. Returns every
/// partial of every band (not merged) and the probe count.
fn run_one(
    grid: &mut DexelGrid,
    lut: &RadialProfileLUT,
    radius: f64,
    st: Stamp,
    kernel: Kernel,
    air_skip: bool,
    skip: SurfaceSkip,
) -> (Vec<StampPartial>, Vec<PlaybackPartial>, u64) {
    let _ = surface_skip_probe::take();
    let mip = air_skip.then(|| TileMaxTop::build(grid));
    let last = grid.rows - 1;
    let mut metric = Vec::new();
    let mut playback = Vec::new();
    match kernel {
        Kernel::Swept => {
            let job = SweptJob {
                m_start: st.s,
                m_end: st.e,
                subsegments: st.bins,
                bin0: 0,
                bins: st.bins,
                first_slot: 0,
                kind: ChunkKind::Swept,
            };
            for mut band in grid.serial_bands(0, last) {
                let mut out = vec![StampPartial::empty(); st.bins];
                stamp_chunk(
                    &mut band,
                    lut,
                    radius,
                    &job,
                    true,
                    mip.as_ref(),
                    &mut out,
                    skip,
                );
                metric.extend(out);
            }
        }
        Kernel::Playback => {
            let fast = CoverageFastPath::new(lut.radius_sq(), grid.cell_size);
            let n = st.bins as f64;
            for j in 0..st.bins {
                let s = lerp3(st.s, st.e, j as f64 / n);
                let e = lerp3(st.s, st.e, (j as f64 + 1.0) / n);
                for mut band in grid.serial_bands(0, last) {
                    playback.push(stamp_segment_on_band(
                        &mut band,
                        lut,
                        radius,
                        s,
                        e,
                        true,
                        mip.as_ref(),
                        fast,
                        skip,
                    ));
                }
            }
        }
    }
    (metric, playback, surface_skip_probe::take())
}

/// Run `script` on two copies of `grid`, `On` and `Off`, and compare after
/// each stamp. Returns the total probe count of the `On` copy.
fn on_off(
    what: &str,
    grid: &DexelGrid,
    cutter: &dyn MillingCutter,
    script: &[Stamp],
    kernel: Kernel,
    air_skip: bool,
    record: bool,
) -> u64 {
    let lut = RadialProfileLUT::from_cutter(cutter, LUT_SAMPLES);
    let radius = cutter.radius();
    let mut on = grid.clone();
    let mut off = grid.clone();
    if record {
        on.begin_toolpath(true);
        off.begin_toolpath(true);
    }
    let mut fired = 0;
    for (k, st) in script.iter().enumerate() {
        let tag = format!("{what} stamp {k} {kernel:?} air_skip={air_skip} record={record}");
        let (m_on, p_on, c_on) = run_one(
            &mut on,
            &lut,
            radius,
            *st,
            kernel,
            air_skip,
            SurfaceSkip::On,
        );
        let (m_off, p_off, c_off) = run_one(
            &mut off,
            &lut,
            radius,
            *st,
            kernel,
            air_skip,
            SurfaceSkip::Off,
        );
        assert_eq!(c_off, 0, "{tag}: the skip fired with `Off`");
        assert_partials_equal(&m_on, &m_off, &tag);
        assert_playback_equal(&p_on, &p_off, &tag);
        assert_grids_equal(&on, &off, &tag);
        fired += c_on;
    }
    fired
}

/// A pass and a second pass beside it (1.5 mm over), both at `dz` over
/// `len` mm, and a third pass back over the first one, 0.3 mm higher, in the
/// other direction.
fn beside_script(dz: f64, pieces: usize, bins: usize) -> Vec<Stamp> {
    let (x0, x1) = (6.0, 22.0);
    let z0 = 9.0;
    let passes = [
        ((x0, 10.0, z0), (x1, 10.0, z0 + dz)),
        ((x0, 11.5, z0), (x1, 11.5, z0 + dz)),
        ((x1, 10.2, z0 + dz + 0.3), (x0, 10.2, z0 + 0.3)),
        // A diagonal pass across the cut ground.
        ((x0, 8.0, z0 + 0.6), (x1, 14.0, z0 + 0.6 + dz)),
    ];
    // Each pass is `pieces` moves of `bins` subsegments. The conservative
    // top of a cut cell sits on the high end of its subsegment, so a pass
    // needs short subsegments (as in production, about the sample step) to
    // leave a top that a later pass can test.
    let n = pieces as f64;
    let mut out = Vec::new();
    for (s, e) in passes {
        for k in 0..pieces {
            out.push(stamp(
                lerp3(s, e, k as f64 / n),
                lerp3(s, e, (k as f64 + 1.0) / n),
                bins,
            ));
        }
    }
    out
}

/// The main identity net for the tool `tool` of [`tools`]: both kernels,
/// descents and climbs at several slopes, a pass beside an earlier lower
/// pass, `air_skip` on and off, one bin and many bins, with and without a
/// replay record. One test for each tool, so that they run in parallel.
#[expect(
    clippy::print_stderr,
    reason = "test: the skip counts go into K1_REPORT.md"
)]
fn identity_net(tool: usize) {
    let grid = block();
    let mut report = Vec::new();
    for (name, cutter) in tools().into_iter().skip(tool).take(1) {
        for dz in [-0.4, -2.0, -5.0, 1.5] {
            for (kernel, pieces, bins) in [
                (Kernel::Swept, 64, 1),
                (Kernel::Swept, 4, 16),
                (Kernel::Playback, 64, 1),
                (Kernel::Playback, 8, 8),
            ] {
                for air_skip in [false, true] {
                    for record in [false, true] {
                        let what = format!("{name} dz={dz} bins={bins}");
                        let fired = on_off(
                            &what,
                            &grid,
                            cutter.as_ref(),
                            &beside_script(dz, pieces, bins),
                            kernel,
                            air_skip,
                            record,
                        );
                        report.push((name, dz, kernel, bins, air_skip, record, fired));
                    }
                }
            }
        }
    }
    // The skip must fire on the passes beside cut ground, for every tool,
    // kernel and mode.
    for (name, dz, kernel, bins, air_skip, record, fired) in &report {
        let what =
            format!("{name} dz={dz} {kernel:?} bins={bins} air_skip={air_skip} record={record}");
        // A flat end mill has `h_center == 0.0`, so its floor is under
        // `tip_lo`. In the playback kernel the driver's own air skip
        // (`reject_depth: tip_lo`) then takes every cell that the floor
        // would take, before the visit: the probe must read zero.
        let flat_behind_air_skip =
            *name == "flat_6" && matches!(kernel, Kernel::Playback) && *air_skip;
        if flat_behind_air_skip {
            assert_eq!(*fired, 0, "{what}: the skip fired behind the air skip");
        } else {
            assert!(*fired > 0, "{what}: the skip never fired");
        }
    }
    // The counts for the report: the sum over `dz`, `air_skip` and `record`
    // for each tool and kernel run.
    let mut sums: Vec<(&str, String, u64)> = Vec::new();
    for (name, _, kernel, bins, _, _, fired) in &report {
        let run = format!("{kernel:?} bins={bins}");
        match sums.iter_mut().find(|(n, r, _)| n == name && *r == run) {
            Some(entry) => entry.2 += fired,
            None => sums.push((name, run, *fired)),
        }
    }
    for (name, run, fired) in sums {
        eprintln!("K1 skip count: {name} {run}: {fired} cells");
    }
}

#[test]
fn the_surface_skip_changes_no_bit_ball_k1() {
    identity_net(0);
}

#[test]
fn the_surface_skip_changes_no_bit_tapered_ball_k1() {
    identity_net(1);
}

#[test]
fn the_surface_skip_changes_no_bit_bull_nose_k1() {
    identity_net(2);
}

#[test]
fn the_surface_skip_changes_no_bit_vbit_k1() {
    identity_net(3);
}

#[test]
fn the_surface_skip_changes_no_bit_flat_k1() {
    identity_net(4);
}

/// A long chunk (300 mm) with a small ball: the cancellation term of the
/// margin grows with the square of the distance from the segment start.
#[test]
fn a_long_chunk_with_a_small_ball_changes_no_bit_k1() {
    let bbox = BoundingBox3 {
        min: P3::new(0.0, 0.0, 0.0),
        max: P3::new(310.0, 6.0, 12.0),
    };
    let grid = DexelGrid::z_grid_from_bounds(&bbox, 0.25);
    let cutter = BallEndmill::new(1.0, 8.0);
    // One chunk of 1200 bins (0.25 mm each) for each pass: the floor of
    // the swept kernel is made from the whole 300 mm chunk.
    let script = [
        stamp((4.0, 3.0, 9.0), (304.0, 3.0, 8.0), 1200),
        stamp((4.0, 3.3, 9.0), (304.0, 3.3, 8.0), 1200),
        stamp((304.0, 3.1, 8.2), (4.0, 3.1, 9.2), 1200),
    ];
    for kernel in [Kernel::Swept, Kernel::Playback] {
        for air_skip in [false, true] {
            let fired = on_off(
                "ball_1 300 mm",
                &grid,
                &cutter,
                &script,
                kernel,
                air_skip,
                false,
            );
            assert!(
                fired > 0,
                "{kernel:?} air_skip={air_skip}: the skip never fired"
            );
        }
    }
}

/// A stock with added material stays on the path of today: the skip does
/// not fire, and the bits do not change.
#[test]
fn a_band_with_added_material_takes_no_skip_k1() {
    let mut grid = block();
    let cols = grid.cols;
    for row in 30..50 {
        for col in 20..100 {
            grid.union_interval_at(row * cols + col, 12.0, 12.5, MaterialSlot(1));
        }
    }
    assert!(grid.has_added_material);
    for (name, cutter) in tools() {
        for (kernel, pieces, bins) in [
            (Kernel::Swept, 64, 1),
            (Kernel::Swept, 4, 16),
            (Kernel::Playback, 16, 4),
        ] {
            for record in [false, true] {
                let fired = on_off(
                    name,
                    &grid,
                    cutter.as_ref(),
                    &beside_script(-2.0, pieces, bins),
                    kernel,
                    true,
                    record,
                );
                assert_eq!(
                    fired, 0,
                    "{name} {kernel:?}: the skip fired on added material"
                );
            }
        }
    }
}

/// The cells at the bound. For one cell at a time, set the ray top and
/// `conservative_top` to a value `c` near the bound of the skip, stamp one
/// sloped move with `On` and `Off`, and compare. The cells: one past the low
/// end of the move (there the surface is `tip_lo + h_center`, so the bound
/// is tight), one at the middle, and one on the rim (a partial mask). The
/// values: the largest `f32` that takes the skip, one `f32` step each side
/// of it, and the middle between the bound and the projection surface
/// `depth + h_center`.
#[test]
fn the_cells_at_the_bound_change_no_bit_k1() {
    let grid0 = block();
    let segments = [
        // A descent and a climb (the low end is the end, then the start).
        ((6.0, 10.0, 9.3), (20.0, 13.0, 6.0)),
        ((6.0, 10.0, 6.0), (20.0, 13.0, 9.3)),
        // A steep descent.
        ((8.0, 12.0, 10.0), (14.0, 13.1, 3.0)),
    ];
    let mut fired_at = 0;
    let mut own_fired = 0;
    let mut skipped_above = 0;
    let mut cases = 0;
    for (name, cutter) in tools() {
        let lut = RadialProfileLUT::from_cutter(cutter.as_ref(), LUT_SAMPLES);
        let radius = cutter.radius();
        for (s, e) in segments {
            // The kernels read the move end as `lerp3(s, e, 1.0)` (the job
            // and the playback split both do), which need not be `e`.
            let e1 = lerp3(s, e, 1.0);
            let (su, sv, sd) = s;
            let (seg_du, seg_dv, seg_dd) = (e1.0 - su, e1.1 - sv, e1.2 - sd);
            let seg_len_sq = seg_du * seg_du + seg_dv * seg_dv;
            let cs = grid0.cell_size;
            let scan_radius = radius + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
            let fast = CoverageFastPath::new(lut.radius_sq(), cs);
            let rule = SegmentSurface::new(&lut, s, (seg_du, seg_dv, seg_dd), true);
            let tip_lo = segment_tip_low(sd, seg_dd);
            let floor = SurfaceSkipFloor::new(
                SurfaceSkip::On,
                &lut,
                &rule,
                true,
                false,
                scan_radius,
                cs,
                tip_lo,
            )
            .expect("a sloped segment from the high side has a floor");
            // Pick the cells: the kernel's own coverage gives `t_center` and
            // the squared distance.
            let mut past_end = None;
            let mut middle = None;
            let mut rim = None;
            for row in 0..grid0.rows {
                for col in 0..grid0.cols {
                    let cu = grid0.origin_u + col as f64 * cs;
                    let cv = grid0.origin_v + row as f64 * cs;
                    let (mask, t, d_sq) = segment_cell_coverage(
                        cu,
                        cv,
                        su,
                        sv,
                        seg_du,
                        seg_dv,
                        1.0 / seg_len_sq,
                        lut.radius_sq(),
                        cs,
                        fast,
                    );
                    if mask == 0 {
                        continue;
                    }
                    let low_end = if seg_dd < 0.0 { t == 1.0 } else { t == 0.0 };
                    let pick = (row, col, t, d_sq);
                    if mask == u16::MAX && low_end && d_sq > 0.25 && past_end.is_none() {
                        past_end = Some(pick);
                    }
                    let nearer = middle.is_none_or(|(_, _, _, m)| d_sq < m);
                    if mask == u16::MAX && (0.3..0.7).contains(&t) && nearer {
                        middle = Some(pick);
                    }
                    if mask != u16::MAX && (0.2..0.8).contains(&t) && rim.is_none() {
                        rim = Some(pick);
                    }
                }
            }
            for (cell_name, pick) in [("past_end", past_end), ("middle", middle), ("rim", rim)] {
                let Some((row, col, t, d_sq)) = pick else {
                    panic!("{name} {s:?}->{e:?}: no {cell_name} cell");
                };
                let h_center = lut_h_with_edge_fallback(&lut, d_sq).expect("total table");
                let bound = floor.bound(h_center);
                let depth = sd + t * seg_dd;
                let old = depth + h_center;
                // The largest `f32` `c` with `next_up(c) <= bound`.
                let mut c_at = bound as f32;
                while f64::from(c_at.next_up()) > bound {
                    c_at = c_at.next_down();
                }
                while f64::from(c_at.next_up().next_up()) <= bound {
                    c_at = c_at.next_up();
                }
                let values = [
                    ("below", c_at.next_down(), true),
                    ("at", c_at, true),
                    ("above", c_at.next_up(), false),
                    ("window", (0.5 * (bound + old)) as f32, false),
                ];
                // The probe counts of each value, per kernel and `air_skip`.
                // The grids differ only in this cell, so the counts differ
                // by the verdict of this cell in the kernel.
                let mut counts = Vec::new();
                for (value_name, c, expect_skip) in values {
                    let mut grid = grid0.clone();
                    let idx = row * grid.cols + col;
                    let mut segs = grid.ray(row, col).to_vec();
                    segs[0].exit = c;
                    grid.set_ray(idx, &segs);
                    grid.conservative_top[idx] = c;
                    let what = format!("{name} {s:?}->{e:?} {cell_name} {value_name}");
                    for kernel in [Kernel::Swept, Kernel::Playback] {
                        for air_skip in [false, true] {
                            let fired = on_off(
                                &what,
                                &grid,
                                cutter.as_ref(),
                                &[stamp(s, e, 1)],
                                kernel,
                                air_skip,
                                false,
                            );
                            // The cell reaches the floor test unless the
                            // playback driver's air skip takes it first
                            // (`reject_depth: tip_lo`). The swept kernel
                            // counts before its inert test.
                            let behind = matches!(kernel, Kernel::Playback)
                                && air_skip
                                && !cell_can_remove(c, tip_lo);
                            let own = u64::from(!behind && floor.cannot_cut(c, h_center));
                            counts.push((what.clone(), kernel, air_skip, fired, own));
                            cases += 1;
                        }
                    }
                    let skip_here = floor.cannot_cut(c, h_center);
                    if expect_skip {
                        assert!(skip_here, "{what}: the cell must take the skip");
                        fired_at += 1;
                    } else if skip_here {
                        skipped_above += 1;
                    }
                }
                // Each value against the first ("below"), for the same
                // kernel and `air_skip`: `fired - own` is the count of the
                // other cells, which must not move.
                for (what, kernel, air_skip, fired, own) in &counts {
                    let base = counts
                        .iter()
                        .find(|(_, k, a, _, _)| {
                            matches!(
                                (k, kernel),
                                (Kernel::Swept, Kernel::Swept)
                                    | (Kernel::Playback, Kernel::Playback)
                            ) && a == air_skip
                        })
                        .map(|(_, _, _, f, o)| f - o)
                        .unwrap();
                    assert_eq!(
                        fired - own,
                        base,
                        "{what} {kernel:?} air_skip={air_skip}: the kernel's verdict on the cell is not the floor's"
                    );
                    if *own == 1 {
                        own_fired += 1;
                    }
                }
            }
        }
    }
    assert_eq!(skipped_above, 0, "a value above the bound took the skip");
    assert!(fired_at > 0 && cases > 0 && own_fired > 0);
}

/// The margin of each shipped shape, for the report: the drop model of the
/// table and the margin of a 10 mm and a 300 mm segment. The margin must be
/// positive. VBIT_TABLE: a cone table (`DropModel::Sqrt(c)`) bounds the drop
/// by `c sqrt(dq)`, so its margin must be at least
/// `SURFACE_SKIP_SAFETY * c * sqrt(u (64 P² + 4 R²))` (injection I4 sets
/// that term to zero). The largest margin is 3.58e-4 mm (vbit_60, 300 mm,
/// VBIT_REPORT.md); the cap 1e-3 mm is the stop rule 5 of the design and
/// only a coarse upper limit.
#[test]
#[expect(
    clippy::print_stderr,
    reason = "test: the margins of the shipped shapes go into K1_REPORT.md"
)]
fn the_margin_of_each_shipped_shape_k1() {
    let mut shapes = tools();
    shapes.push(("ball_1", Box::new(BallEndmill::new(1.0, 8.0))));
    for (name, cutter) in shapes {
        let lut = RadialProfileLUT::from_cutter(cutter.as_ref(), LUT_SAMPLES);
        let radius = cutter.radius();
        let cs = 0.25;
        let scan_radius = radius + cs * SUBSAMPLE_HALF_EXTENT * std::f64::consts::SQRT_2;
        for len in [10.0, 300.0] {
            let (s, d) = ((0.0, 0.0, 10.0), (len, 0.0, -2.0));
            let rule = SegmentSurface::new(&lut, s, d, true);
            let tip_lo = segment_tip_low(s.2, d.2);
            let floor = SurfaceSkipFloor::new(
                SurfaceSkip::On,
                &lut,
                &rule,
                true,
                false,
                scan_radius,
                cs,
                tip_lo,
            )
            .expect("floor");
            let margin = floor.margin(tip_lo);
            let drop = lut.drop_model();
            eprintln!("K1 margin: {name} drop={drop:?} len={len} mm margin={margin:.3e} mm");
            assert!(margin > 0.0 && margin <= 1e-3, "{name}: margin {margin}");
            match drop {
                DropModel::Linear(_) => {}
                DropModel::Sqrt(c) => {
                    let u = 0.5 * f64::EPSILON;
                    let p = len + scan_radius + cs;
                    let r_sq = lut.radius_sq();
                    let floor_term =
                        SURFACE_SKIP_SAFETY * c * (u * (64.0 * p * p + 4.0 * r_sq)).sqrt();
                    assert!(
                        margin >= floor_term,
                        "{name}: the cone margin {margin:e} is under its drop term {floor_term:e}"
                    );
                }
            }
        }
    }
}
