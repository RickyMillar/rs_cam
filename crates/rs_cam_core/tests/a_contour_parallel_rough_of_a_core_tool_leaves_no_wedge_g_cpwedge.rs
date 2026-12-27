//! G-CPWEDGE (cut safety row 43) — a Contour Parallel 3D Rough with a bit that
//! does not cut at its centre leaves no wedge at the first ring of a level.
//!
//! # The defect that this file pins
//!
//! The first ring of a level is `min(R, stepover / 2)` inside the tool-centre
//! region. The op entered there with its helix at the full radius, so the helix
//! went over the wall and ended at the rim, up to 15.5 mm above the level. A
//! tool with a centre core goes down along its own cut at most
//! `protrusion / core` for each mm of path (1 in 8 here). So the ring went down
//! along the wall and a wedge of wood stayed under its first part. No later
//! ring goes there. In a small pocket the wedge covered the full floor.
//! Numbers:
//! `planning/cut_safety_review_2026-12-23/design_43_contour_parallel_wedge.md`,
//! section E3.
//!
//! The repair is the bore rule of Geodesic Adaptive (`path.rs::entry_bore_rule`):
//! the helix must fit inside the material region of the level, else the entry
//! is the ramp of the op.
//!
//! # The claims
//!
//! They read the EMITTED moves.
//!
//! 1. **No wedge.** The program goes into a fresh stock. The reference program
//!    has only the feed moves inside the pockets, each flat at the floor. The
//!    wedge is the wood that stands over the floor where the reference is at
//!    the floor. A search for closed lines finds nothing here: a ring stops one
//!    planner cell before its start.
//! 2. **Cut moves on each level.** So claim 1 does not hold because a level is
//!    not there.
//! 3. **No core contact** in the simulation.
//! 4. **The entry.** Where no helix fits, one or more records say that the entry
//!    is a ramp, with a fit over zero (so the region is not empty). With a
//!    stepover of 12 mm a helix fits, and one or more entries are a helix.
//! 5. **The floor turn.** A helix ends with one turn at the level at the first
//!    ring and at a ring with no ring inside it, and at no other ring. Without
//!    the turn at the innermost ring a post stays below the core, and a cleanup
//!    pass goes there. The other turns cut nothing: the next ring cuts that wood.
//! 6. **The control.** A tool that cuts at its centre keeps the helix of the op:
//!    the full radius, and no record.

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(clippy::print_stderr, reason = "The measured numbers ARE the record.")]

mod common;

use common::bulk_pocket::{
    CELL_MM, DEPTH_PER_PASS, FLOOR_Z, Pockets, STOCK_TOP_Z, bulk_18, cut, op01, replay,
};
use rs_cam_core::compute::operation_configs::{
    Adaptive3dConfig, Adaptive3dEntryStyle, ClearingStrategy, RegionOrdering,
};
use rs_cam_core::compute::tool_config::EntryFallback;
use rs_cam_core::geo::P3;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, Toolpath};

/// The largest wedge area (mm2). The ramp programs of the design leave 0 in
/// five cases and one cell of 0.25 mm2 in the sixth (section E3).
const WEDGE_AREA_LIMIT_MM2: f64 = 2.0;

/// Wood this much over the floor is a wedge (mm): the measure of the design
/// (section 4). It is over the tolerance of the op (0.1 mm).
const OVER_FLOOR_MM: f64 = 0.3;

/// Two heights with this difference are one height (mm): twice the last printed
/// digit.
const SAME_Z_MM: f64 = 2e-3;

/// How much a helix radius that a chain of moves shows may differ (mm): the
/// tolerance of the segment merge of the op.
const RADIUS_TOL_MM: f64 = 0.05;

struct Case {
    name: &'static str,
    pockets: Pockets,
    centre_cutting: bool,
    ordering: RegionOrdering,
    stepover: f64,
}

const BOX: Case = Case {
    name: "box 137.3 x 101.9, core",
    pockets: Pockets {
        widths: &[137.3],
        depth: 101.9,
    },
    centre_cutting: false,
    ordering: RegionOrdering::Global,
    stepover: 5.5,
};

impl Case {
    fn op(&self) -> Adaptive3dConfig {
        Adaptive3dConfig {
            stepover: Some(self.stepover),
            region_ordering: self.ordering,
            ..op01(
                Adaptive3dEntryStyle::Helix,
                ClearingStrategy::ContourParallel,
            )
        }
    }
}

/// The wedge that stays after `toolpath`.
struct Wedge {
    area: f64,
    volume: f64,
    highest: f64,
    /// The area where the reference is at the floor (mm2).
    reference: f64,
}

/// The reference program: each feed move of `toolpath` under the stock top with
/// both ends inside one pocket, flat at the floor. "Inside" reaches to the first
/// ring: `min(R, stepover / 2)` inside the tool-centre region, less half a
/// planner cell (`R / 6`), because marching squares puts the line between two
/// cell centres. A helix that ends at no level is not in the reference: the pass
/// on the rim of a pocket enters with one that swings over the pocket.
fn reference(case: &Case, toolpath: &Toolpath) -> Toolpath {
    let r = bulk_18(case.centre_cutting).diameter / 2.0;
    let inset = r + r.min(case.stepover / 2.0) - r / 6.0 / 2.0;
    let rects = case.pockets.rects();
    let mut flat = Toolpath::new();
    let rim_helix = toolpath
        .moves
        .chunk_by(|a, b| a.intent == b.intent)
        .flat_map(|chain| {
            let rim = chain
                .last()
                .is_some_and(|m| m.intent == MoveIntent::EntryHelix && !at_a_level(m.target.z));
            std::iter::repeat_n(rim, chain.len())
        })
        .skip(1);
    for (w, rim_helix) in toolpath.moves.windows(2).zip(rim_helix) {
        let [a, b] = w else { continue };
        let cuts = !matches!(b.move_type, MoveType::Rapid)
            && !rim_helix
            && a.target.z.min(b.target.z) < STOCK_TOP_Z - SAME_Z_MM;
        let inside = rects.iter().any(|[x0, y0, x1, y1]| {
            [a.target, b.target].iter().all(|p| {
                p.x >= x0 + inset && p.x <= x1 - inset && p.y >= y0 + inset && p.y <= y1 - inset
            })
        });
        if cuts && inside {
            let at = |p: P3, z: f64| P3::new(p.x, p.y, z);
            flat.rapid_to(at(a.target, STOCK_TOP_Z + 5.0));
            flat.feed_to(at(a.target, FLOOR_Z), 1000.0);
            flat.feed_to(at(b.target, FLOOR_Z), 1000.0);
            flat.rapid_to(at(b.target, STOCK_TOP_Z + 5.0));
        }
    }
    flat
}

fn wedge(case: &Case, toolpath: &Toolpath) -> Wedge {
    let now = replay(case.pockets, case.centre_cutting, toolpath);
    let flat = replay(case.pockets, true, &reference(case, toolpath));
    let (now, flat) = (&now.z_grid, &flat.z_grid);
    let cell = CELL_MM * CELL_MM;
    let mut out = Wedge {
        area: 0.0,
        volume: 0.0,
        highest: 0.0,
        reference: 0.0,
    };
    for row in 0..now.rows {
        for col in 0..now.cols {
            let top = |t: Option<f32>| t.map_or(0.0, f64::from);
            if top(flat.top_z_at(row, col)) > FLOOR_Z + SAME_Z_MM {
                continue;
            }
            out.reference += cell;
            let h = top(now.top_z_at(row, col)) - FLOOR_Z;
            if h > OVER_FLOOR_MM {
                out.area += cell;
                out.volume += h * cell;
                out.highest = out.highest.max(h);
            }
        }
    }
    out
}

/// One helix entry of the program.
struct HelixEntry {
    radius: f64,
    /// The entry ends at a level of the op (not on the rim of a pocket).
    at_level: bool,
    /// The entry also ends with one full turn at that level.
    floor_turn: bool,
}

/// The helix entries: a chain of `EntryHelix` moves ends at the centre of its
/// turns. The flat moves of a chain are that move to the centre (one radius)
/// and the floor turn, so a chain with a turn has over half a turn more.
fn helix_entries(moves: &[Move]) -> Vec<HelixEntry> {
    moves
        .chunk_by(|a, b| a.intent == b.intent)
        .filter(|chain| {
            chain
                .first()
                .is_some_and(|m| m.intent == MoveIntent::EntryHelix)
        })
        .filter_map(|chain| {
            let end = chain.last()?.target;
            let radius = chain.iter().fold(0.0, |r: f64, m| {
                r.max((m.target.x - end.x).hypot(m.target.y - end.y))
            });
            let flat: f64 = chain
                .windows(2)
                .filter_map(|w| {
                    let [a, b] = w else { return None };
                    let (a, b) = (a.target, b.target);
                    let level =
                        (a.z - end.z).abs() <= SAME_Z_MM && (b.z - end.z).abs() <= SAME_Z_MM;
                    level.then(|| (b.x - a.x).hypot(b.y - a.y))
                })
                .sum();
            Some(HelixEntry {
                radius,
                at_level: at_a_level(end.z),
                floor_turn: at_a_level(end.z) && flat > radius + std::f64::consts::PI * radius,
            })
        })
        .collect()
}

/// What a case ships, for the claims on its entries.
struct Shipped {
    helix_radii: Vec<f64>,
    /// How many helix entries end at a level of the op.
    level_helices: usize,
    /// How many of them end with one turn there.
    floor_turns: usize,
    /// The fit (mm) and the shipped entry of each fallback record.
    fallbacks: Vec<(f64, EntryFallback)>,
}

/// The levels of the op.
fn levels() -> usize {
    ((STOCK_TOP_Z - FLOOR_Z) / DEPTH_PER_PASS).round() as usize
}

fn level_heights() -> impl Iterator<Item = f64> {
    (1..=levels()).map(|level| STOCK_TOP_Z - level as f64 * DEPTH_PER_PASS)
}

fn at_a_level(z: f64) -> bool {
    level_heights().any(|level| (z - level).abs() <= SAME_Z_MM)
}

/// Claims 1 to 3. The control has no claim on the wedge.
#[track_caller]
fn check(case: &Case) -> Shipped {
    let session = cut(case.pockets, case.centre_cutting, case.op());
    let result = session.result_at(0).expect("a result");
    let toolpath = result.toolpath();
    let wedge = wedge(case, toolpath);
    let entries = helix_entries(&toolpath.moves);
    let shipped = Shipped {
        helix_radii: entries.iter().map(|e| e.radius).collect(),
        level_helices: entries.iter().filter(|e| e.at_level).count(),
        floor_turns: entries.iter().filter(|e| e.floor_turn).count(),
        fallbacks: result
            .annotated()
            .produced
            .helix_core_fallbacks
            .iter()
            .map(|f| (f.fit_mm, f.fallback))
            .collect(),
    };
    let sim = session.simulation_result().expect("a simulation");
    eprintln!(
        "{}: {} moves, wedge {:.1} mm2 of {:.0}, {:.1} mm3, {:.2} mm high, core contacts {}, \
         helix radii {:.2?}, floor turns {}, fallbacks {:.2?}",
        case.name,
        toolpath.moves.len(),
        wedge.area,
        wedge.reference,
        wedge.volume,
        wedge.highest,
        sim.non_centre_cutting_descents.len(),
        shipped.helix_radii,
        shipped.floor_turns,
        shipped.fallbacks
    );
    if !case.centre_cutting {
        assert!(
            wedge.area <= WEDGE_AREA_LIMIT_MM2,
            "{}: a wedge of {:.1} mm2 ({:.1} mm3) stays under the first rings, {:.2} mm high \
             (limit {WEDGE_AREA_LIMIT_MM2} mm2)",
            case.name,
            wedge.area,
            wedge.volume,
            wedge.highest
        );
        assert!(
            sim.non_centre_cutting_descents.is_empty(),
            "{}: {} core contacts, first {:?}",
            case.name,
            sim.non_centre_cutting_descents.len(),
            sim.non_centre_cutting_descents.first()
        );
    }
    for z in level_heights() {
        assert!(
            toolpath
                .moves
                .iter()
                .any(|m| m.intent == MoveIntent::ClearingCut
                    && (m.target.z - z).abs() <= SAME_Z_MM),
            "{}: no cut move on the level Z {z}",
            case.name
        );
    }
    shipped
}

/// Claim 4 where no helix fits: each record is a ramp, and the region holds a
/// circle about the entry.
#[track_caller]
fn check_ramps(case: &Case) {
    let shipped = check(case);
    assert!(
        !shipped.fallbacks.is_empty(),
        "{}: no record of a fallback",
        case.name
    );
    for (fit, fallback) in &shipped.fallbacks {
        assert!(
            *fallback == EntryFallback::Ramp && *fit > 0.0,
            "{}: the fallback is {fallback:?} with a fit of {fit} mm",
            case.name
        );
    }
}

#[test]
fn the_first_ring_of_a_core_tool_leaves_no_wedge() {
    check_ramps(&BOX);
}

/// The wedge covered the full floor here.
#[test]
fn a_small_pocket_keeps_no_wedge() {
    check_ramps(&Case {
        name: "40 x 40, core",
        pockets: Pockets {
            widths: &[40.0],
            depth: 40.0,
        },
        ..BOX
    });
}

#[test]
fn two_pockets_by_area_keep_no_wedge() {
    check_ramps(&Case {
        name: "two pockets 80 x 80, by area, core",
        pockets: Pockets {
            widths: &[80.0, 80.0],
            depth: 80.0,
        },
        ordering: RegionOrdering::ByArea,
        ..BOX
    });
}

/// The first ring is 6 mm inside the region here, so a helix fits.
#[test]
fn a_wide_stepover_enters_with_a_helix_and_leaves_no_wedge() {
    let case = Case {
        name: "box, core, stepover 12 mm",
        stepover: 12.0,
        ..BOX
    };
    let shipped = check(&case);
    assert!(
        !shipped.helix_radii.is_empty(),
        "{}: no entry is a helix",
        case.name
    );
}

/// Two pockets in Global order: the op goes from pocket to pocket, so each ring
/// gets its own entry.
const TWO_GLOBAL: Case = Case {
    name: "two pockets 80 x 80, global, core",
    pockets: Pockets {
        widths: &[80.0, 80.0],
        depth: 80.0,
    },
    ..BOX
};

/// The first ring and the innermost ring of each pocket on each level.
fn first_and_innermost_rings(case: &Case) -> usize {
    2 * case.pockets.widths.len() * levels()
}

/// At 12 mm each ring enters with a helix, so the counts are exact. The
/// tool-centre region is 80 - 18 = 62 mm wide, and the rings are 6, 18 and 30 mm
/// inside it: three for each pocket and level. One more entry is a cleanup pass
/// on a post that a ring left.
#[test]
fn a_helix_turns_at_the_level_at_the_first_and_the_innermost_ring() {
    let case = Case {
        name: "two pockets 80 x 80, global, core, stepover 12 mm",
        stepover: 12.0,
        ..TWO_GLOBAL
    };
    let shipped = check(&case);
    assert_eq!(
        shipped.floor_turns,
        first_and_innermost_rings(&case),
        "{}: the helix entries with a turn at the level",
        case.name
    );
    assert_eq!(
        shipped.level_helices,
        3 * case.pockets.widths.len() * levels(),
        "{}: the helix entries at a level (three rings, and no cleanup pass)",
        case.name
    );
}

/// At 5.5 mm the first ring enters with a ramp, which has no turn.
#[test]
fn a_ring_between_two_rings_has_no_floor_turn() {
    let shipped = check(&TWO_GLOBAL);
    assert!(
        shipped.floor_turns <= first_and_innermost_rings(&TWO_GLOBAL),
        "{}: {} helix entries turn at the level, more than the first and the innermost rings ({})",
        TWO_GLOBAL.name,
        shipped.floor_turns,
        first_and_innermost_rings(&TWO_GLOBAL)
    );
    assert!(
        !shipped.helix_radii.is_empty(),
        "{}: no entry is a helix",
        TWO_GLOBAL.name
    );
}

/// The control: a tool that cuts at its centre keeps the helix of the op.
#[test]
fn a_centre_cutting_tool_keeps_the_helix_of_the_op() {
    let case = Case {
        name: "box, centre-cutting",
        centre_cutting: true,
        ..BOX
    };
    let shipped = check(&case);
    let full = bulk_18(true).diameter * case.op().helix_radius_factor;
    assert!(
        shipped.fallbacks.is_empty(),
        "{}: {} fallback records",
        case.name,
        shipped.fallbacks.len()
    );
    assert!(
        !shipped.helix_radii.is_empty(),
        "{}: no entry is a helix",
        case.name
    );
    for radius in &shipped.helix_radii {
        assert!(
            (radius - full).abs() <= RADIUS_TOL_MM,
            "{}: a helix of {radius:.2} mm, the op asks for {full} mm",
            case.name
        );
    }
}
