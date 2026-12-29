//! **The rapid check has no tolerance for wood whose height it knows
//! (G-RAPIDRIM2, row 23 of the cut safety review).**
//!
//! The high channel of the live rapid check opened a candidate only
//! `RAPID_CLEARANCE_TOLERANCE_CELLS` (2.207 cells) under its bound. So a
//! rapid that entered a wall lower than that over the tip (1.10 mm at a
//! 0.5 mm cell) gave no line. The candidate now has the float slack only.
//! The footprint read (`TriDexelStock::wood_in_footprint`) says if it knows
//! the height of the wood. The tolerance holds only where it does not.
//!
//! The arms. Each stock comes from a real replay, and the truth comes from
//! the wall lines, not from the grid:
//!
//! 1. a wall 0.1 to 1.1 mm over the tip and 0.3 mm inside the rim: a strike
//!    (never clear for the taper at a 0.5 mm cell, see claim 6);
//! 2. the same wall 0.05 mm outside the rim: never a strike;
//! 3. low wood of an earlier toolpath in a cell cut in part: undecided, as
//!    wood of an unknown height;
//! 4. a wall 0.035 mm inside the rim, under the sub-sample pitch: undecided,
//!    as narrow wood;
//! 5. a rapid in its own through groove, below the block bottom: never a
//!    strike. A wall or a shelf at the same depth: a strike;
//! 6. a curved tool back in its own shallow groove: never a strike. The
//!    stamp takes the tool height at the cell centre, so it leaves samples
//!    uncut that the tool did cut;
//! 7. a rapid 0.05 mm beside the block: no strike. The edge cells reach past
//!    the block, also when a cut took the edge away. A rapid inside the block
//!    edge is never clear, and added material past the edge is never clear.
//!    The same holds for added material that ends on the block edge (row 51).
//!
//! `cargo test -p rs_cam_core -q --test a_rapid_reads_known_wood_with_no_tolerance_g_rapidrim2`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::simulate::{ContactFrame, ToolpathUndecidedRapid, undecided_rapid_row};
use rs_cam_core::compute::stock_carry::carry_stock_into_group;
use rs_cam_core::compute::transform::{FaceUp, SetupTransformInfo, ZRotation};
use rs_cam_core::dexel_stock::stock_edit::{
    ColumnEditOp, OutlineEdge, apply_column_edits, outline_extrude_edits,
};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::polygon::Polygon2;
use rs_cam_core::stock::collision::{
    RapidClearanceCheck, RapidVerdict, UndecidedRapidMove, UndecidedWhy,
};
use rs_cam_core::stock::material_slot::MaterialSlot;
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::tool::{BallEndmill, FlatEndmill, MillingCutter, TaperedBallEndmill};
use rs_cam_core::toolpath::Toolpath;

/// The radius (mm) of each tool envelope of this file.
const R: f64 = 3.0;
/// The top of the block. Its bottom is Z 0.
const TOP_Z: f64 = 8.0;
/// The start of each rapid.
const SAFE_Z: f64 = TOP_Z + 10.0;
/// The simulation cells (mm).
const CELLS: [f64; 2] = [0.5, 0.2];
/// The height of the wall over the tip (mm). 1.10 mm is the old tolerance at
/// a 0.5 mm cell.
const WALLS_MM: [f64; 5] = [0.1, 0.3, 0.5, 0.8, 1.1];
/// The wall directions (degrees from the X axis).
const ANGLES: [f64; 5] = [0.0, 17.0, 45.0, 71.0, 90.0];
/// The grid phases per axis.
const PHASES: usize = 4;

/// The blocks (mm) of claim 7: a whole number of cells and not.
const BLOCKS: [(f64, f64); 3] = [(30.0, 24.0), (30.1, 24.3), (29.9, 23.95)];

fn flat() -> FlatEndmill {
    FlatEndmill::new(2.0 * R, 25.0)
}

/// The flat tool, the ball tool and the tapered ball tool.
fn tools() -> [(&'static str, Box<dyn MillingCutter>); 3] {
    [
        ("flat", Box::new(flat())),
        ("ball", Box::new(BallEndmill::new(2.0 * R, 25.0))),
        (
            "taper",
            Box::new(TaperedBallEndmill::new(1.0, 7.0, 2.0 * R, 25.0).expect("a valid taper")),
        ),
    ]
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

/// One toolpath of `tool`: a pass along the wall direction at each
/// `(offset, tip Z)`. The replay record of it stays on the stock.
fn cut(stock: &mut TriDexelStock, tool: &dyn MillingCutter, f: Frame, passes: &[(f64, f64)]) {
    let mut tp = Toolpath::new();
    for &(off, z) in passes {
        tp.rapid_to(f.at(-7.0, off, SAFE_Z));
        tp.feed_to(f.at(-7.0, off, z), 500.0);
        tp.feed_to(f.at(7.0, off, z), 1000.0);
        tp.rapid_to(f.at(7.0, off, SAFE_Z));
    }
    let lut = RadialProfileLUT::from_cutter(tool, LUT_SAMPLES);
    let _ = stock.simulate_toolpath_with_lut_cancel(
        &tp,
        &lut,
        tool.radius(),
        StockCutDirection::FromTop,
        &|| false,
    );
}

/// The flat tool cuts to `floor`: wood stands at offset 0 and past it.
fn cut_wall(stock: &mut TriDexelStock, f: Frame, floor: f64) {
    cut(
        stock,
        &flat(),
        f,
        &[(-R, floor), (-R - 2.0, floor), (-R - 4.0, floor)],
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

/// The reason of an undecided verdict; `None` for a strike or a clear rapid.
fn why(v: RapidVerdict) -> Option<UndecidedWhy> {
    match v {
        RapidVerdict::Undecided(rapid) => Some(rapid.why()),
        RapidVerdict::Clear | RapidVerdict::Strike => None,
    }
}

/// The low channel at `p`: `true` when it sees no wood over the tip.
fn low_is_blind(stock: &TriDexelStock, tool: &dyn MillingCutter, p: P3) -> bool {
    let lut = RadialProfileLUT::from_cutter(tool, LUT_SAMPLES);
    stock
        .clearance_bounds_for_profile(p.x, p.y, tool.radius(), tool, &lut)
        .and_then(|(low, _)| low)
        .is_none_or(|low| low <= p.z)
}

/// The radius of `tool` where its surface stands `wall` over the tip: a
/// vertical wall of that height meets the tool there.
fn contact_radius(tool: &dyn MillingCutter, wall: f64) -> f64 {
    let under = |r: f64| tool.height_at_radius(r).is_some_and(|h| h <= wall);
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

/// Claims 1 and 2: one wall, 0.3 mm inside the rim and 0.05 mm outside it.
#[test]
fn a_low_wall_is_a_strike_inside_the_rim_only() {
    for cs in CELLS {
        let mut blind = 0usize;
        for f in frames(cs) {
            for wall in WALLS_MM {
                let tip = TOP_Z - wall;
                let mut stock = block(cs);
                cut_wall(&mut stock, f, tip - 0.5);
                for (name, tool) in tools() {
                    let tool = tool.as_ref();
                    let rim = -contact_radius(tool, wall);
                    let inside = verdict_to(&stock, tool, f, rim + 0.3, tip);
                    // The flank of the taper is steep: in a 0.5 mm cell the
                    // tool height at the cell centre can be over this wall.
                    let steep = name == "taper" && cs == 0.5;
                    assert!(
                        inside == RapidVerdict::Strike
                            || steep && why(inside) == Some(UndecidedWhy::UnknownHeight),
                        "cell {cs}, {f:?}, {name}: a wall {wall} mm over the tip, 0.3 mm inside: \
                         {inside:?}"
                    );
                    assert_ne!(
                        verdict_to(&stock, tool, f, rim - 0.05, tip),
                        RapidVerdict::Strike,
                        "cell {cs}, {f:?}, {name}: a wall {wall} mm over the tip, 0.05 mm outside"
                    );
                    if low_is_blind(&stock, tool, f.at(0.0, rim + 0.3, tip)) {
                        blind += 1;
                    }
                }
            }
        }
        assert!(blind > 0, "cell {cs}: the low channel sees each wall");
    }
}

/// Claim 3: an earlier toolpath left a rib of one sub-sample pitch, so it
/// cut each cell of the rib in part. The wood is there, but the cell does
/// not know its height: a rapid under the tolerance is undecided, not a
/// strike and not clear.
#[test]
fn low_wood_of_an_earlier_toolpath_is_undecided_with_its_reason() {
    let tool = flat();
    for cs in CELLS {
        let rib = cs / 4.0;
        let tolerance = cs * (std::f64::consts::FRAC_1_SQRT_2 + 0.5 + 1.0);
        for f in frames(cs) {
            for share in [0.25, 0.5, 0.95] {
                let tip = TOP_Z - share * tolerance;
                // The rib fills at most 0.36 of a cell, so the area mean of
                // the cell is under the tip and the low channel is blind.
                let floor = tip - 1.5;
                let sides = [-R - 2.0, -R, rib + R, rib + R + 2.0].map(|off| (off, floor));
                let mut stock = block(cs);
                cut(&mut stock, &tool, f, &sides);
                assert_eq!(
                    verdict_to(&stock, &tool, f, 1.5, tip),
                    RapidVerdict::Strike,
                    "cell {cs}, {f:?}, {share}: the running toolpath left the rib"
                );
                // The next toolpath cuts air: it only starts its own record.
                cut(&mut stock, &tool, f, &[(0.0, TOP_Z + 1.0)]);
                assert_eq!(
                    why(verdict_to(&stock, &tool, f, 1.5, tip)),
                    Some(UndecidedWhy::UnknownHeight),
                    "cell {cs}, {f:?}, {share}: an earlier toolpath left the rib"
                );
            }
        }
    }
}

/// A cell that no earlier toolpath cut keeps its whole height, so the next
/// toolpath knows the wall: no tolerance.
#[test]
fn a_whole_cell_is_known_wood_in_the_next_toolpath_too() {
    let tool = flat();
    for cs in CELLS {
        for f in frames(cs) {
            let tip = TOP_Z - 0.3;
            let mut stock = block(cs);
            cut_wall(&mut stock, f, tip - 0.5);
            cut(&mut stock, &tool, f, &[(0.0, TOP_Z + 1.0)]);
            // Two cells of entry: a whole cell stands in the disc.
            assert_eq!(
                verdict_to(&stock, &tool, f, -R + 2.0 * cs, tip),
                RapidVerdict::Strike,
                "cell {cs}, {f:?}"
            );
        }
    }
}

/// Claim 4: an entry under the sub-sample pitch can miss each sample. It is
/// then undecided as narrow wood, never clear.
#[test]
fn a_low_wall_under_the_pitch_is_undecided_as_narrow_wood() {
    let (cs, wall, entry) = (0.5, 1.0, 0.035);
    let tool = flat();
    let tip = TOP_Z - wall;
    let mut narrow = 0usize;
    for f in frames(cs) {
        let mut stock = block(cs);
        cut_wall(&mut stock, f, tip - 0.5);
        let v = verdict_to(&stock, &tool, f, -R + entry, tip);
        assert_ne!(v, RapidVerdict::Clear, "{f:?}: the entry is silent");
        if let Some(why) = why(v) {
            assert_eq!(why, UndecidedWhy::NarrowWood, "{f:?}");
            narrow += 1;
        }
    }
    assert!(narrow > 0, "each entry met a sample");
}

/// Claim 5, the false line: the tool goes back into its own through groove,
/// above its own floor and below the block bottom. No wood is there.
///
/// Flat tool only: a taper in its own deep groove is a false strike of an
/// older cause (row 23 report). Claim 6 has the shallow groove.
#[test]
fn a_rapid_in_its_own_through_groove_is_no_strike_below_the_block() {
    let tool = flat();
    for cs in CELLS {
        for f in frames(cs) {
            let mut stock = block(cs);
            cut(&mut stock, &tool, f, &[(0.0, -0.5)]);
            for tip in [-0.5, -0.3, -0.05] {
                assert_ne!(
                    verdict_to(&stock, &tool, f, 0.0, tip),
                    RapidVerdict::Strike,
                    "cell {cs}, {f:?}: a rapid to Z {tip}"
                );
            }
        }
    }
}

/// Claim 5, the true lines: a rapid below the block bottom that enters the
/// full wall, or a shelf that the running toolpath cut. The entry is less
/// than one cell, so each struck cell is a cell that the running toolpath
/// cut in part. At some phases the low channel is blind.
#[test]
fn a_true_strike_below_the_block_or_in_a_cell_cut_in_part_stays_a_strike() {
    let tool = flat();
    for cs in CELLS {
        let entry = 0.6 * cs;
        let mut blind = 0usize;
        // (tip, floor, shelf): below the block, then in the block.
        for (tip, floor, shelf) in [(-0.3, -0.5, 0.5), (4.0, 3.5, 4.8), (4.0, 3.5, 7.0)] {
            for f in frames(cs) {
                let end = f.at(0.0, -R + entry, tip);
                let mut walled = block(cs);
                cut_wall(&mut walled, f, floor);
                let mut shelved = block(cs);
                let passes = [(R, shelf), (-R, floor), (-R - 2.0, floor)];
                cut(&mut shelved, &tool, f, &passes);
                for (what, stock) in [("wall", &walled), ("shelf", &shelved)] {
                    if low_is_blind(stock, &tool, end) {
                        blind += 1;
                    }
                    assert_eq!(
                        verdict_to(stock, &tool, f, -R + entry, tip),
                        RapidVerdict::Strike,
                        "cell {cs}, {f:?}: the {what} at a rapid to Z {tip}"
                    );
                }
            }
        }
        assert!(blind > 0, "cell {cs}: the low channel sees each entry");
    }
}

/// Claim 6: a ball and a taper go back into their own shallow groove, over
/// its floor. No wood is there.
#[test]
fn a_curved_tool_in_its_own_shallow_groove_is_no_strike() {
    for cs in CELLS {
        for (name, tool) in tools() {
            let tool = tool.as_ref();
            for f in frames(cs) {
                for depth in [0.1, 0.5] {
                    let floor = TOP_Z - depth;
                    let mut stock = block(cs);
                    cut(&mut stock, tool, f, &[(0.0, floor)]);
                    for up in [0.02, 0.05] {
                        assert_ne!(
                            verdict_to(&stock, tool, f, 0.0, floor + up),
                            RapidVerdict::Strike,
                            "cell {cs}, {f:?}, {name}: {up} mm over a floor {depth} mm deep"
                        );
                    }
                }
            }
        }
    }
}

/// The verdict of a straight rapid down to `(x, y, z)`.
fn plunge(
    stock: &TriDexelStock,
    tool: &dyn MillingCutter,
    (x, y): (f64, f64),
    z: f64,
) -> RapidVerdict {
    RapidClearanceCheck::new(tool).verdict(
        stock,
        P3::new(x, y, SAFE_Z),
        P3::new(x, y, z),
        tool.radius(),
    )
}

/// The tool axis for a contact circle of radius `r` that ends `off` mm
/// outside the box (inside it for a negative `off`): the four sides at four
/// grid phases, and the four corners.
fn beside(b: &BoundingBox3, r: f64, off: f64, cs: f64) -> Vec<(f64, f64)> {
    let d = r + off;
    let mut all = Vec::new();
    for i in 0..PHASES {
        let phase = i as f64 / PHASES as f64 * cs;
        let (x, y) = (b.min.x + 12.0 + phase, b.min.y + 11.0 + phase);
        all.extend([(b.min.x - d, y), (b.max.x + d, y)]);
        all.extend([(x, b.min.y - d), (x, b.max.y + d)]);
    }
    let q = d * std::f64::consts::FRAC_1_SQRT_2;
    for x in [b.min.x - q, b.max.x + q] {
        all.extend([(x, b.min.y - q), (x, b.max.y + q)]);
    }
    all
}

/// Claim 7 on one uncut stock: `b` is the exact block.
fn check_block_edge(what: &str, stock: &TriDexelStock, b: &BoundingBox3) {
    let cs = stock.z_grid.cell_size;
    for (name, tool) in tools() {
        let tool = tool.as_ref();
        for depth in [0.3, 5.0] {
            let (r, tip) = (contact_radius(tool, depth), TOP_Z - depth);
            for at in beside(b, r, 0.05, cs) {
                assert_ne!(
                    plunge(stock, tool, at, tip),
                    RapidVerdict::Strike,
                    "{what}, cell {cs}, {name}: {at:?}, {depth} mm deep, 0.05 mm outside the block"
                );
            }
            // One sub-sample pitch more than 0.05 mm.
            for at in beside(b, r, -(0.05 + cs / 4.0), cs) {
                assert_ne!(
                    plunge(stock, tool, at, tip),
                    RapidVerdict::Clear,
                    "{what}, cell {cs}, {name}: {at:?}, {depth} mm deep, inside the block"
                );
            }
        }
    }
}

/// Claim 7: blocks that are and are not a whole number of cells, as cut and
/// as a turned or flipped setup receives them.
#[test]
fn a_rapid_beside_the_block_is_no_strike_and_one_inside_is_not_clear() {
    for cs in CELLS {
        for (w, d) in BLOCKS {
            let b = BoundingBox3 {
                min: P3::new(-3.0, 2.0, 0.0),
                max: P3::new(w - 3.0, d + 2.0, TOP_Z),
            };
            check_block_edge(
                &format!("{w} x {d}"),
                &TriDexelStock::from_bounds(&b, cs),
                &b,
            );

            let b = BoundingBox3 {
                min: P3::origin(),
                max: P3::new(w, d, TOP_Z),
            };
            let turned = BoundingBox3 {
                min: P3::origin(),
                max: P3::new(d, w, TOP_Z),
            };
            let source = TriDexelStock::from_bounds(&b, cs);
            for (face_up, z_rotation, to) in [
                (FaceUp::Bottom, ZRotation::Deg0, b),
                (FaceUp::Top, ZRotation::Deg90, turned),
                (FaceUp::Bottom, ZRotation::Deg270, turned),
            ] {
                let info = SetupTransformInfo {
                    face_up,
                    z_rotation,
                    stock_x: w,
                    stock_y: d,
                    stock_z: TOP_Z,
                    ..SetupTransformInfo::default()
                };
                let (stock, _) =
                    carry_stock_into_group(&source, &None, &to, &Some(info), P3::origin(), cs);
                let what = format!("{w} x {d}, {face_up:?} {z_rotation:?}");
                check_block_edge(&what, &stock, &to);
            }
        }
    }
}

/// One X edge of a block, and the places measured from it.
#[derive(Clone, Copy, Debug)]
enum Edge {
    Near,
    Far,
}

impl Edge {
    /// The X at `out` mm outside this edge of a block `w` mm wide.
    fn x(self, w: f64, out: f64) -> f64 {
        match self {
            Edge::Near => -out,
            Edge::Far => w + out,
        }
    }
}

/// A block `w` mm wide with a groove of the flat tool along one X edge. The
/// rim of the tool ends `out` mm outside the edge (inside it for a negative
/// `out`).
fn edge_groove(edge: Edge, w: f64, out: f64, floor: f64, cs: f64) -> TriDexelStock {
    let b = BoundingBox3 {
        min: P3::origin(),
        max: P3::new(w, 24.3, TOP_Z),
    };
    let mut stock = TriDexelStock::from_bounds(&b, cs);
    let x = edge.x(w, out - R);
    let mut tp = Toolpath::new();
    tp.rapid_to(P3::new(x, -5.0, SAFE_Z));
    tp.feed_to(P3::new(x, -5.0, floor), 500.0);
    tp.feed_to(P3::new(x, 30.0, floor), 1000.0);
    tp.rapid_to(P3::new(x, 30.0, SAFE_Z));
    let lut = RadialProfileLUT::from_cutter(&flat(), LUT_SAMPLES);
    let _ =
        stock
            .simulate_toolpath_with_lut_cancel(&tp, &lut, R, StockCutDirection::FromTop, &|| false);
    stock
}

/// Claim 7 after a cut: a groove takes the edge of the block away. A rapid
/// to the groove floor, at the groove or farther out, meets no wood. The part
/// of an edge cell outside the block stays in the grid, but it is not wood.
#[test]
fn a_rapid_over_a_block_edge_that_is_cut_away_is_no_strike() {
    let floor = TOP_Z - 5.0;
    for cs in CELLS {
        for w in [30.0, 30.1, 30.3, 29.9] {
            for edge in [Edge::Near, Edge::Far] {
                for i in 0..12 {
                    let rim = 0.001 + f64::from(i) * cs / 10.0;
                    let stock = edge_groove(edge, w, rim, floor, cs);
                    for k in 0..20 {
                        let out = f64::from(k) * 0.05;
                        let at = (edge.x(w, rim - R + out), 12.0 + 0.6 * out);
                        assert_ne!(
                            plunge(&stock, &flat(), at, floor),
                            RapidVerdict::Strike,
                            "cell {cs}, {edge:?} edge of {w} mm: the groove ends {rim} mm \
                             outside, {out} mm farther out"
                        );
                    }
                }
            }
        }
    }
}

/// Claim 7 after a cut: the groove stops short of the edge and leaves a strip
/// of the block. A rapid down on that strip is not clear. The 0.05 mm strip
/// is the only part of the block in the last cells.
#[test]
fn a_strip_that_stays_at_the_block_edge_is_not_clear() {
    for cs in CELLS {
        // The lower X side of a cell square.
        let side = (30.0 / cs).round() * cs + 0.5 * cs;
        for (w, strip) in [
            (side + 0.05, 0.05),
            (30.0, 0.3),
            (30.1, 0.3),
            (30.0, 1.0),
            (30.1, 1.0),
        ] {
            for edge in [Edge::Near, Edge::Far] {
                let stock = edge_groove(edge, w, -strip, TOP_Z - 8.0, cs);
                for depth in [0.3, 5.0] {
                    // From 0.05 mm on the strip to the axis over the edge.
                    for k in 1..=60 {
                        let on = f64::from(k) * 0.05;
                        let at = (edge.x(w, on - strip - R), 12.0);
                        assert_ne!(
                            plunge(&stock, &flat(), at, TOP_Z - depth),
                            RapidVerdict::Clear,
                            "cell {cs}, {edge:?} edge of {w} mm, a strip of {strip} mm: the rim \
                             is {on} mm past the groove, {depth} mm deep"
                        );
                    }
                }
            }
        }
    }
}

/// The 30 x 24 mm block with material added on `outline`, 2 mm over its top.
fn block_with_added(cs: f64, outline: Polygon2) -> (BoundingBox3, TriDexelStock) {
    let b = BoundingBox3 {
        min: P3::origin(),
        max: P3::new(30.0, 24.0, TOP_Z),
    };
    let mut stock = TriDexelStock::from_bounds(&b, cs);
    let edits = outline_extrude_edits(
        &stock.z_grid,
        &[outline],
        4.0,
        (TOP_Z + 2.0) as f32,
        OutlineEdge::Taken,
    );
    apply_column_edits(
        &mut stock.z_grid,
        &edits,
        ColumnEditOp::Union(MaterialSlot(1)),
    );
    (b, stock)
}

/// Claim 7: added material goes 5 mm past each side of the block and 2 mm
/// over it. A rapid into it beside the block is not clear. Over the
/// tolerance it is a strike.
#[test]
fn added_material_past_the_block_edge_is_not_clear() {
    let top = TOP_Z + 2.0;
    for cs in CELLS {
        let (b, stock) = block_with_added(cs, Polygon2::rectangle(-5.0, -5.0, 35.0, 29.0));
        for (name, tool) in tools() {
            let tool = tool.as_ref();
            for depth in [0.3, 5.0] {
                for at in beside(&b, contact_radius(tool, depth), 0.05, cs) {
                    let v = plunge(&stock, tool, at, top - depth);
                    assert!(
                        v == RapidVerdict::Strike || depth < 5.0 && v != RapidVerdict::Clear,
                        "cell {cs}, {name}: {at:?}, {depth} mm deep: {v:?}"
                    );
                }
            }
        }
    }
}

/// Row 51: the added material ends on the four edges of the block. Its far
/// edges are on the last grid nodes. A rapid with its rim 0.05 mm or more
/// inside the added material is not clear.
#[test]
fn added_material_that_ends_on_the_block_edge_is_not_clear() {
    let top = TOP_Z + 2.0;
    for cs in CELLS {
        let (b, stock) = block_with_added(cs, Polygon2::rectangle(0.0, 0.0, 30.0, 24.0));
        for (name, tool) in tools() {
            let tool = tool.as_ref();
            for depth in [0.3, 5.0] {
                let r = contact_radius(tool, depth);
                for inside in [0.05, 0.05 + cs / 4.0, 0.5 * cs, cs, 1.0] {
                    for at in beside(&b, r, -inside, cs) {
                        assert_ne!(
                            plunge(&stock, tool, at, top - depth),
                            RapidVerdict::Clear,
                            "cell {cs}, {name}: {at:?}, {depth} mm deep, {inside} mm inside"
                        );
                    }
                }
            }
        }
    }
}

/// Claim 7: material is added from the far X edge outwards, so only the last
/// cells hold it. The low channel reads it there.
#[test]
fn the_low_channel_reads_added_material_past_the_block_edge() {
    for cs in CELLS {
        let (b, stock) = block_with_added(cs, Polygon2::rectangle(29.99, -5.0, 35.0, 29.0));
        // 0.5 mm over the block and 1.5 mm under the top of the added part.
        let p = P3::new(b.max.x, 12.0, TOP_Z + 0.5);
        assert!(!low_is_blind(&stock, &flat(), p), "cell {cs}");
    }
}

/// The information line of a toolpath with `whys`, in the emission frame.
fn row(whys: &[UndecidedWhy]) -> (usize, String, &'static str) {
    let id = ToolpathId::from_raw(7);
    let all: Vec<ToolpathUndecidedRapid> = whys
        .iter()
        .enumerate()
        .map(|(move_index, &why)| ToolpathUndecidedRapid {
            toolpath_id: id,
            rapid: UndecidedRapidMove {
                move_index,
                start: P3::new(1.0, 2.0, 30.0),
                end: P3::new(1.0, 2.0, 3.0),
                why,
            },
        })
        .collect();
    let row = undecided_rapid_row(&all, id, ContactFrame::EMISSION, Some(0.5)).expect("a row");
    (row.count, row.text, row.hint)
}

/// One row for each toolpath. It names each cause that it counts, and only
/// a row with no wood of an unknown height says that no wood was found.
#[test]
fn the_information_line_names_the_cause() {
    let (narrow, unknown) = (UndecidedWhy::NarrowWood, UndecidedWhy::UnknownHeight);
    let cause = "a cell at the tool edge holds wood";
    let not_known = "the height of the wood at the tool is not known";
    let no_wood = "no wood was found";

    let (count, text, hint) = row(&[narrow, narrow]);
    assert_eq!(count, 2);
    assert!(text.contains("not decided on 2 rapids"), "{text}");
    assert!(text.contains("too narrow"), "{text}");
    assert!(!text.contains(cause), "{text}");
    assert!(hint.contains(no_wood), "{hint}");

    let (count, text, hint) = row(&[unknown]);
    assert_eq!(count, 1);
    assert!(text.contains("not decided on 1 rapid,"), "{text}");
    assert!(text.contains(cause) && text.contains(not_known), "{text}");
    assert!(!text.contains("too narrow"), "{text}");
    assert!(!hint.contains(no_wood), "{hint}");

    let (count, text, hint) = row(&[narrow, unknown, narrow]);
    assert_eq!(count, 3);
    assert!(text.contains("on 1 of them"), "{text}");
    assert!(
        text.contains(cause) && text.contains("too narrow"),
        "{text}"
    );
    assert!(!hint.contains(no_wood), "{hint}");
}
