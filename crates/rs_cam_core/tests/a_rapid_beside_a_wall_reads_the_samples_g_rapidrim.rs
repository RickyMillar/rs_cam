//! **A rapid beside a wall is a strike only when wood stands in the tool
//! disc (G-RAPIDRIM, row 5d of the cut safety review).**
//!
//! The high channel of the live rapid check charges the whole square of each
//! cell at the tool edge at its `conservative_top`. A cell that a groove
//! wall crosses keeps the full wood height, so a rapid into the tool's own
//! groove read as a hit. The check now opens a candidate there, and the 16
//! coverage sub-samples of the running replay decide it
//! (`TriDexelStock::wood_in_footprint`).
//!
//! The arms, each on a stock that a real replay cut:
//!
//! - a wall outside the tool: never a strike;
//! - a wall, a rib or a sliver inside the tool: always a strike;
//! - an entry below the sub-sample pitch: a strike or undecided, never
//!   clear where the high channel opens;
//! - the tool's own vertical cut removes the information line of an
//!   undecided rapid, and nothing else does;
//! - a shank in wood stays a rapid hit when the cutter is clear.
//!
//! The entries of the curved tools are the "new" column of section 9 of
//! `planning/cut_safety_review_2026-12-23/design_5d_false_rapid.md`.
//!
//! `cargo test -p rs_cam_core -q --test a_rapid_beside_a_wall_reads_the_samples_g_rapidrim`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::tool_config::{
    CentreCutting, NonCentreCuttingGeometry, ToolConfig, ToolFact, ToolId, ToolType,
};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::P3;
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::stock::collision::{RapidClearanceCheck, RapidVerdict};
use rs_cam_core::stock::contact::{WalkChecks, WalkFindings};
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill};
use rs_cam_core::toolpath::Toolpath;

/// The radius (mm) of each tool envelope of this file.
const R: f64 = 3.0;
/// The top of the block, and of each wall.
const TOP_Z: f64 = 8.0;
/// The wall stands this far over the tip of the rapid (section 9).
const WALL_MM: f64 = 3.0;
/// The end of the rapid.
const TIP_Z: f64 = TOP_Z - WALL_MM;
/// The cut floor, 0.5 mm under the rapid (section 9).
const FLOOR_Z: f64 = TIP_Z - 0.5;
/// The cut floor beside a rib of one sub-sample pitch. The rib fills at most
/// 1/4 of a cell, so the mean height of that cell is at most
/// `0.25 * 3.0 - 0.75 * 1.5 < 0` over the tip: the low channel is blind.
const RIB_FLOOR_Z: f64 = TIP_Z - 1.5;
/// The start of the rapid.
const SAFE_Z: f64 = TOP_Z + 10.0;
/// The simulation cells (mm).
const CELLS: [f64; 4] = [0.5, 0.25, 0.2, 0.1];
/// The wall directions (degrees from the X axis).
const ANGLES: [f64; 5] = [0.0, 17.0, 45.0, 71.0, 90.0];
/// The grid phases per axis.
const PHASES: usize = 4;

fn flat() -> FlatEndmill {
    FlatEndmill::new(2.0 * R, 25.0)
}

fn ball() -> BallEndmill {
    BallEndmill::new(2.0 * R, 25.0)
}

/// The taper of section 9: tip radius 0.5 mm, 7 degrees, shaft radius 3 mm.
fn taper() -> TaperedBallEndmill {
    TaperedBallEndmill::new(1.0, 7.0, 2.0 * R, 25.0).expect("a valid taper")
}

/// A wall direction and the place of the tool axis on the grid.
#[derive(Clone, Copy, Debug)]
struct Frame {
    x: f64,
    y: f64,
    deg: f64,
}

impl Frame {
    /// The point `along` the wall and `off` from the frame origin toward
    /// the wood.
    fn at(self, along: f64, off: f64, z: f64) -> P3 {
        let (s, c) = self.deg.to_radians().sin_cos();
        P3::new(
            self.x + along * c - off * s,
            self.y + along * s + off * c,
            z,
        )
    }
}

/// Every phase and angle at the cell `cs`.
fn frames(cs: f64) -> Vec<Frame> {
    let mut all = Vec::new();
    for deg in ANGLES {
        for i in 0..PHASES {
            for j in 0..PHASES {
                all.push(Frame {
                    x: 15.0 + i as f64 / PHASES as f64 * cs,
                    y: 15.0 + j as f64 / PHASES as f64 * cs,
                    deg,
                });
            }
        }
    }
    all
}

fn block(cs: f64) -> TriDexelStock {
    TriDexelStock::from_stock(0.0, 0.0, 30.0, 30.0, 0.0, TOP_Z, cs)
}

/// One toolpath of the flat tool: a pass at `z` along the wall direction at
/// each offset. The replay record of it stays on the stock.
fn cut(stock: &mut TriDexelStock, f: Frame, offsets: &[f64], z: f64) {
    let mut tp = Toolpath::new();
    for &off in offsets {
        tp.rapid_to(f.at(-7.0, off, SAFE_Z));
        tp.feed_to(f.at(-7.0, off, z), 500.0);
        tp.feed_to(f.at(7.0, off, z), 1000.0);
        tp.rapid_to(f.at(7.0, off, SAFE_Z));
    }
    let tool = flat();
    let lut = RadialProfileLUT::from_cutter(&tool, LUT_SAMPLES);
    let _ =
        stock
            .simulate_toolpath_with_lut_cancel(&tp, &lut, R, StockCutDirection::FromTop, &|| false);
}

/// Wood at offset 0 and past it; the floor before it.
fn cut_wall(stock: &mut TriDexelStock, f: Frame) {
    cut(stock, f, &[-R, -R - 2.0, -R - 4.0], FLOOR_Z);
}

/// Wood from offset 0 to `width`; [`RIB_FLOOR_Z`] on the two sides.
fn cut_rib(stock: &mut TriDexelStock, f: Frame, width: f64) {
    cut(
        stock,
        f,
        &[-R, -R - 2.0, width + R, width + R + 2.0],
        RIB_FLOOR_Z,
    );
}

fn verdict_to(
    stock: &TriDexelStock,
    tool: &dyn MillingCutter,
    f: Frame,
    off: f64,
    z: f64,
) -> RapidVerdict {
    RapidClearanceCheck::new(tool).verdict(
        stock,
        f.at(0.0, off, SAFE_Z),
        f.at(0.0, off, z),
        tool.radius(),
    )
}

/// The radius of `tool` where its surface stands [`WALL_MM`] over the tip:
/// a vertical wall of that height meets the tool there.
fn contact_radius(tool: &dyn MillingCutter) -> f64 {
    let under = |r: f64| tool.height_at_radius(r).is_some_and(|h| h <= WALL_MM);
    if under(tool.radius()) {
        return tool.radius();
    }
    let (mut lo, mut hi) = (0.0, tool.radius());
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if under(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

fn is_strike(v: RapidVerdict) -> bool {
    v == RapidVerdict::Strike
}

/// Does the high channel open a candidate at the end of the rapid? The slack
/// is `RAPID_CLEARANCE_TOLERANCE_CELLS` of `src/stock/collision.rs`: the
/// half-diagonal, the half-cell dilation and one cell of over-read.
fn high_channel_opens(stock: &TriDexelStock, tool: &dyn MillingCutter, p: P3) -> bool {
    let lut = RadialProfileLUT::from_cutter(tool, LUT_SAMPLES);
    let slack = stock.z_grid.cell_size * (std::f64::consts::FRAC_1_SQRT_2 + 0.5 + 1.0);
    stock
        .clearance_bounds_for_profile(p.x, p.y, tool.radius(), tool, &lut)
        .is_some_and(|(_, high)| p.z < high - slack)
}

#[test]
fn a_wall_outside_the_tool_is_never_a_strike() {
    let (flat, ball, taper) = (flat(), ball(), taper());
    let tools: [(&str, &dyn MillingCutter); 3] =
        [("flat", &flat), ("ball", &ball), ("taper", &taper)];
    for cs in CELLS {
        let mut opened = 0usize;
        for f in frames(cs) {
            let mut stock = block(cs);
            cut_wall(&mut stock, f);
            for (name, tool) in tools {
                for gap in [0.001, 0.01, 0.05, 0.1] {
                    let off = -contact_radius(tool) - gap;
                    let v = verdict_to(&stock, tool, f, off, TIP_Z);
                    assert!(
                        !is_strike(v),
                        "cell {cs}, {f:?}, {name}: the wall stands {gap} mm outside the tool"
                    );
                    if matches!(v, RapidVerdict::Undecided(_)) {
                        opened += 1;
                    }
                }
            }
        }
        assert!(
            opened > 0,
            "cell {cs}: the high channel opened no candidate"
        );
    }
}

#[test]
fn a_wall_inside_the_tool_is_a_strike() {
    let (flat, ball, taper) = (flat(), ball(), taper());
    for (k, cs) in CELLS.into_iter().enumerate() {
        let pitch = cs / 4.0;
        // Section 9, "new", plus one sub-sample pitch.
        let ball_entry = [0.160, 0.050, 0.040, 0.020].get(k).expect("a cell") + pitch;
        let taper_entry = [0.100, 0.0475, 0.032, 0.018].get(k).expect("a cell") + pitch;
        let arms: [(&str, &dyn MillingCutter, Vec<f64>); 3] = [
            ("flat", &flat, vec![pitch, 0.3, 1.0]),
            ("ball", &ball, vec![ball_entry, 1.0]),
            ("taper", &taper, vec![taper_entry, 0.5]),
        ];
        for f in frames(cs) {
            let mut stock = block(cs);
            cut_wall(&mut stock, f);
            for (name, tool, entries) in &arms {
                for entry in entries {
                    let off = -contact_radius(*tool) + entry;
                    assert!(
                        is_strike(verdict_to(&stock, *tool, f, off, TIP_Z)),
                        "cell {cs}, {f:?}, {name}: the tool enters the wall by {entry} mm"
                    );
                }
            }
        }
    }
}

/// An entry below the sub-sample pitch can miss each sample. Where the high
/// channel opens, the rapid is a strike or undecided, never clear.
#[test]
fn an_entry_below_the_pitch_is_never_clear_where_the_high_channel_opens() {
    let tool = flat();
    for cs in CELLS {
        let (mut opened, mut undecided) = (0usize, 0usize);
        for f in frames(cs) {
            let mut stock = block(cs);
            cut_wall(&mut stock, f);
            for share in [0.1, 0.4, 0.7, 0.95] {
                let off = -R + share * cs / 4.0;
                let v = verdict_to(&stock, &tool, f, off, TIP_Z);
                if high_channel_opens(&stock, &tool, f.at(0.0, off, TIP_Z)) {
                    opened += 1;
                    assert!(
                        v != RapidVerdict::Clear,
                        "cell {cs}, {f:?}: an entry of {share} pitch is silent"
                    );
                }
                if matches!(v, RapidVerdict::Undecided(_)) {
                    undecided += 1;
                }
            }
        }
        assert!(
            opened > 0 && undecided > 0,
            "cell {cs}: {opened} opened, {undecided} undecided"
        );
    }
}

#[test]
fn a_rib_of_one_pitch_in_the_tool_is_a_strike() {
    let tool = flat();
    for cs in CELLS {
        for f in frames(cs) {
            let mut stock = block(cs);
            cut_rib(&mut stock, f, cs / 4.0);
            for off in [1.5, 0.0, -1.5] {
                assert!(
                    is_strike(verdict_to(&stock, &tool, f, off, TIP_Z)),
                    "cell {cs}, {f:?}: a rib {off} mm from the axis"
                );
            }
        }
    }
}

/// An earlier toolpath cut the cells of the rib in part. The next toolpath
/// starts a new replay record, so no sub-sample of the rib is known: the
/// bound of the cell decides, as before row 5d.
#[test]
fn wood_that_an_earlier_toolpath_left_is_a_strike() {
    let tool = flat();
    for cs in CELLS {
        let lut = RadialProfileLUT::from_cutter(&tool, LUT_SAMPLES);
        let mut low_is_blind = 0usize;
        for f in frames(cs) {
            let mut stock = block(cs);
            cut_rib(&mut stock, f, cs / 4.0);
            // The next toolpath cuts air: it only starts its own record.
            cut(&mut stock, f, &[0.0], TOP_Z + 1.0);
            let end = f.at(0.0, 1.5, TIP_Z);
            let low = stock
                .clearance_bounds_for_profile(end.x, end.y, R, &tool, &lut)
                .and_then(|(low, _)| low);
            if low.is_some_and(|low| low < TIP_Z) {
                low_is_blind += 1;
            }
            assert!(
                is_strike(verdict_to(&stock, &tool, f, 1.5, TIP_Z)),
                "cell {cs}, {f:?}: a sliver of an earlier toolpath"
            );
        }
        assert!(low_is_blind > 0, "cell {cs}: the low channel sees each rib");
    }
}

// ── The walks: what a run records ───────────────────────────────────────

/// Every third frame: 16 phases per angle, so each angle keeps 5 or 6 of
/// them. A walk costs more than one verdict.
fn walk_frames(cs: f64) -> impl Iterator<Item = Frame> {
    frames(cs).into_iter().step_by(3)
}

fn tool_config(diameter: f64, flute: f64, shank: f64, stickout: f64) -> ToolConfig {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = diameter;
    tool.set_cutting_length(ToolFact::Stated(flute));
    tool.set_shank_diameter(ToolFact::Stated(shank));
    tool.set_stickout(ToolFact::Stated(stickout));
    tool.set_flute_count(ToolFact::Stated(2));
    tool
}

fn plain() -> ToolConfig {
    tool_config(2.0 * R, 25.0, 2.0 * R, 40.0)
}

/// The metric walk (the walk of the product) of `tp` on `stock`.
fn metric_walk(stock: &mut TriDexelStock, tool: &ToolConfig, tp: &Toolpath) -> WalkFindings {
    let def = rs_cam_core::compute::cutter::build_cutter(tool).expect("a valid tool");
    let lut = RadialProfileLUT::from_cutter(&def, LUT_SAMPLES);
    let mounted = def.body().mounted(Vec::new());
    let mut checks = WalkChecks::mounted(&def, &mounted);
    stock
        .simulate_toolpath_with_lut_metrics_rapid_checked(
            tp,
            &lut,
            &def,
            def.radius(),
            StockCutDirection::FromTop,
            ToolpathId::from_raw(0),
            18_000,
            2,
            5000.0,
            0.25,
            None,
            &[],
            &[],
            true,
            &|| false,
            Some(&mut checks),
        )
        .expect("the walk completes");
    checks.into_findings()
}

/// `(hits, undecided)` of the playback walk of `tp`.
fn playback_walk(stock: &mut TriDexelStock, tool: &ToolConfig, tp: &Toolpath) -> (usize, usize) {
    let def = rs_cam_core::compute::cutter::build_cutter(tool).expect("a valid tool");
    let lut = RadialProfileLUT::from_cutter(&def, LUT_SAMPLES);
    let mut check = RapidClearanceCheck::new(&def);
    let _ = stock.simulate_toolpath_with_lut_cancel_rapid_checked(
        tp,
        &lut,
        def.radius(),
        StockCutDirection::FromTop,
        &|| false,
        Some(&mut check),
    );
    (check.hits().len(), check.undecided().len())
}

/// `(hits, undecided)` of `tp` on a fresh block: the two walks must agree.
fn counts(cs: f64, tool: &ToolConfig, tp: &Toolpath) -> (usize, usize) {
    let found = metric_walk(&mut block(cs), tool, tp);
    let metric = (found.rapids.len(), found.undecided_rapids.len());
    assert_eq!(
        metric,
        playback_walk(&mut block(cs), tool, tp),
        "the metric walk and the playback walk give one answer"
    );
    metric
}

/// The tool cuts one groove of its own width at `FLOOR_Z`, goes up, and
/// comes back down with a rapid to `end_z` at the start of the groove.
fn own_groove(f: Frame, end_z: f64) -> Toolpath {
    let mut tp = Toolpath::new();
    tp.rapid_to(f.at(-5.0, 0.0, SAFE_Z));
    tp.feed_to(f.at(-5.0, 0.0, FLOOR_Z), 500.0);
    tp.feed_to(f.at(5.0, 0.0, FLOOR_Z), 1000.0);
    tp.rapid_to(f.at(5.0, 0.0, SAFE_Z));
    tp.rapid_to(f.at(-5.0, 0.0, SAFE_Z));
    tp.rapid_to(f.at(-5.0, 0.0, end_z));
    tp
}

#[test]
fn a_rapid_into_its_own_groove_is_clear() {
    let tool = plain();
    for cs in CELLS {
        for f in walk_frames(cs) {
            assert_eq!(
                counts(cs, &tool, &own_groove(f, FLOOR_Z + 0.5)),
                (0, 0),
                "cell {cs}, {f:?}: (hits, undecided) over the own floor"
            );
            assert_eq!(
                counts(cs, &tool, &own_groove(f, FLOOR_Z - 0.3)),
                (1, 0),
                "cell {cs}, {f:?}: (hits, undecided) 0.3 mm in the floor"
            );
        }
    }
}

/// The tool cuts a groove two passes wide, then comes down with a rapid
/// 0.01 mm beside the wall, between the ends of the passes. `own_cut` is the
/// depth of a straight plunge that the tool makes first at the XY of the
/// rapid.
fn beside_the_wall(f: Frame, own_cut: Option<f64>) -> Toolpath {
    let off = -R - 0.01;
    let mut tp = Toolpath::new();
    if let Some(z) = own_cut {
        tp.rapid_to(f.at(0.0, off, SAFE_Z));
        tp.feed_to(f.at(0.0, off, z), 500.0);
        tp.rapid_to(f.at(0.0, off, SAFE_Z));
    }
    for pass in [-R, -R - 2.0] {
        tp.rapid_to(f.at(-5.0, pass, SAFE_Z));
        tp.feed_to(f.at(-5.0, pass, FLOOR_Z), 500.0);
        tp.feed_to(f.at(5.0, pass, FLOOR_Z), 1000.0);
        tp.rapid_to(f.at(5.0, pass, SAFE_Z));
    }
    tp.rapid_to(f.at(0.0, off, SAFE_Z));
    tp.rapid_to(f.at(0.0, off, TIP_Z));
    tp
}

/// Only an own cut at the XY of the rapid, down to its end or deeper, proves
/// an undecided rapid clear. A cut that stops above the end proves nothing:
/// the deeper wood was cut from another XY.
#[test]
fn only_an_own_cut_to_the_end_of_the_rapid_removes_the_line() {
    let tool = plain();
    for cs in CELLS {
        let mut undecided = 0usize;
        for f in walk_frames(cs) {
            let none = counts(cs, &tool, &beside_the_wall(f, None));
            assert_eq!(none.0, 0, "cell {cs}, {f:?}: the wall is outside the tool");
            assert_eq!(
                counts(cs, &tool, &beside_the_wall(f, Some(TOP_Z - 0.5))),
                none,
                "cell {cs}, {f:?}: a shallow cut proves nothing"
            );
            assert_eq!(
                counts(cs, &tool, &beside_the_wall(f, Some(TIP_Z))),
                (0, 0),
                "cell {cs}, {f:?}: the tool stood at the end of the rapid before"
            );
            undecided += none.1;
        }
        assert!(undecided > 0, "cell {cs}: no rapid is undecided");
    }
}

/// The plunge of a tool with a core leaves the core, so its own cut proves
/// nothing.
#[test]
fn the_own_cut_of_a_tool_with_a_core_is_no_proof() {
    let mut tool = plain();
    tool.set_centre_cutting(ToolFact::Stated(CentreCutting::No(
        NonCentreCuttingGeometry {
            centre_core_diameter_mm: 2.0,
            blade_protrusion_mm: 0.5,
        },
    )));
    for cs in CELLS {
        for f in walk_frames(cs) {
            // The rapid ends at the START of the groove, where the plunge
            // left the core, and at the END, which the ring passed over.
            let mut tp = own_groove(f, FLOOR_Z + 0.5);
            tp.rapid_to(f.at(-5.0, 0.0, SAFE_Z));
            tp.rapid_to(f.at(5.0, 0.0, SAFE_Z));
            tp.rapid_to(f.at(5.0, 0.0, FLOOR_Z + 0.5));
            let found = metric_walk(&mut block(cs), &tool, &tp);
            assert_eq!(
                found.rapids.len() + found.undecided_rapids.len(),
                2,
                "cell {cs}, {f:?}: an own cut of a core tool hid a rapid"
            );
        }
    }
}

/// The shank is wider than the cutter and the groove is deeper than the
/// flute: the cutter is clear in its own groove, the shank is in the wood.
#[test]
fn a_shank_in_wood_is_a_rapid_hit_when_the_cutter_is_clear() {
    let tool = tool_config(2.0 * R, 1.0, 2.0 * R + 3.0, 40.0);
    for cs in CELLS {
        let f = Frame {
            x: 15.0,
            y: 15.0,
            deg: 17.0,
        };
        let tp = own_groove(f, FLOOR_Z + 0.5);
        let last = tp.moves.len() - 1;
        let found = metric_walk(&mut block(cs), &tool, &tp);
        assert!(
            found.rapids.iter().any(|h| h.move_index == last),
            "cell {cs}: the shank meets the wall"
        );
        assert!(
            found.undecided_rapids.is_empty(),
            "cell {cs}: a hit is not an information line too"
        );
    }
}
