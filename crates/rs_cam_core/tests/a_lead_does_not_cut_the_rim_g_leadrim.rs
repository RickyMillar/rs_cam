//! G-LEADRIM (cut safety row 10a, finding E-7, 2026-12-26): a lead arc over
//! a surface does not cut the part on its way into the cut or out of it.
//!
//! # The defect
//!
//! `dressup::apply_lead_in_out` lifts each chord of a lead over the model.
//! Beside the wall of a pocket the lift also raised the cut start: a lead
//! that comes over the rim cannot reach the cut start from the side. The
//! code then put the cut start of the generator back at its depth, and the
//! last move of the lead went down through the rim. Steep and Shallow with a
//! flat 6 mm tool cut 0.6 to 1.6 mm into the rim of a pocket at the default
//! values.
//!
//! # The rule
//!
//! A lead whose chord into the cut start (or out of the last cut) needs a
//! higher end than the cut is not made. The pass keeps the plunge or the
//! retract of the generator.
//!
//! The ramp entry had the same defect. The lift raised the entry column at
//! the wall, the emitter dropped that raised point, and the first chord left
//! from the low tool position through the rim (0.23 mm). The raised point
//! ships now (`entry_descent::hold_chords_over_probe`).
//!
//! # The judge
//!
//! The part is a block with a pocket with vertical walls, so the depth of a
//! flat tool in the part is exact: the smaller of the sideways way out and
//! the way up. The judge reads each fed move at steps of 0.02 mm, not only
//! its ends. Both ends of each bad move are clean.
//!
//! The judge reads each fed move but the cuts of the generator
//! ([`MoveIntent::FinishingCut`]): a raster chord of this op that climbs the
//! wall also cuts the rim (finding E-2, a different row of the queue).
//!
//! The pocket moves in steps of 0.13 mm. The wall touches the tool at the cut
//! start, so at one shift the last bit of a coordinate decides if the lead
//! lifts. The series holds shifts with a bad lead-in and shifts with a bad
//! lead-out, and the message names each.
//!
//! Red: no test of the raised end; the test on the lifted lead start; the
//! test on the lead-in only; the raised entry column dropped. With the raised
//! column shipped, a lead-out with no test does not cut the rim: it climbs in
//! place at the cut feed. The judge refuses that climb too.
//!
//! `cargo test -p rs_cam_core -q --test a_lead_does_not_cut_the_rim_g_leadrim`

#![expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use common::session::{generate, mesh_model, single_op_session_with};
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::DressupEntryStyle;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::geo::P3;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType};

/// The stock: the part and 5 mm on each side.
const STOCK_XY: f64 = 50.0;
/// The part in the stock, X and Y from and to (mm).
const PART: [f64; 2] = [5.0, 45.0];
/// The pocket, X and Y from and to (mm): 24 x 24, sides on whole mm.
const POCKET: [f64; 2] = [13.0, 37.0];
/// The top of the part and the floor of the pocket (mm).
const TOP: f64 = 15.0;
const FLOOR: f64 = 5.0;
const TOOL_D: f64 = 6.0;
/// The bar of the row: no feed goes deeper into the part (mm).
const BAR_MM: f64 = 0.05;
const STEP_MM: f64 = 0.02;
/// The shift of the row (mm), and how many steps of it the series takes.
const SHIFT_MM: f64 = 0.13;
const SHIFTS: u32 = 12;

/// The block with its pocket, the pocket moved by `shift` in X and Y.
fn part(shift: f64) -> TriangleMesh {
    let square = |[lo, hi]: [f64; 2]| [(lo, lo), (hi, lo), (hi, hi), (lo, hi)];
    let outer = square(PART);
    let inner = square(POCKET.map(|v| v + shift));
    let mut vertices: Vec<P3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut quad = |corners: [P3; 4]| {
        let n = u32::try_from(vertices.len()).expect("a small mesh");
        vertices.extend(corners);
        triangles.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
    };
    let at = |(x, y): (f64, f64), z: f64| P3::new(x, y, z);
    let next = |ring: [(f64, f64); 4]| ring.into_iter().cycle().skip(1);
    for (((o, p), i), j) in outer
        .into_iter()
        .zip(next(outer))
        .zip(inner)
        .zip(next(inner))
    {
        quad([at(o, TOP), at(p, TOP), at(j, TOP), at(i, TOP)]);
        quad([at(o, 0.0), at(p, 0.0), at(p, TOP), at(o, TOP)]);
        quad([at(j, FLOOR), at(i, FLOOR), at(i, TOP), at(j, TOP)]);
    }
    quad(inner.map(|p| at(p, FLOOR)));
    let [a, b, c, d] = outer.map(|p| at(p, 0.0));
    quad([d, c, b, a]);
    TriangleMesh::from_raw(vertices, triangles)
}

/// How deep the flat tool with its tip at `p` is in the part (mm).
fn depth_in_part(p: P3, shift: f64) -> f64 {
    let r = TOOL_D / 2.0;
    let [lo, hi] = POCKET.map(|v| v + shift);
    let to_wall = (p.x - lo).min(hi - p.x).min(p.y - lo).min(hi - p.y);
    // Off the part: the distance to its outline.
    let off = |v: f64| (PART[0] - v).max(v - PART[1]).max(0.0);
    let to_solid = if to_wall > 0.0 {
        to_wall
    } else {
        off(p.x).hypot(off(p.y))
    };
    let in_wall = (r - to_solid).min(TOP - p.z).max(0.0);
    let in_floor = if to_wall > -r { FLOOR - p.z } else { 0.0 };
    in_wall.max(in_floor)
}

/// The points of the move `from` to `to`, at most [`STEP_MM`] apart.
fn samples(from: P3, to: &Move) -> Vec<P3> {
    let end = to.target;
    let steps = |len: f64| {
        rs_cam_core::util::steps::steps(len, STEP_MM)
            .unwrap_or(0)
            .max(1)
    };
    let line = |t: f64| from.z + (end.z - from.z) * t;
    let arc = |i: f64, j: f64, ccw: bool| {
        let (cx, cy) = (from.x + i, from.y + j);
        let start = (from.y - cy).atan2(from.x - cx);
        let turn = (end.y - cy).atan2(end.x - cx) - start;
        let full = std::f64::consts::TAU;
        let sweep = if ccw {
            turn.rem_euclid(full)
        } else {
            -(-turn).rem_euclid(full)
        };
        let radius = i.hypot(j);
        let n = steps(sweep.abs() * radius);
        (0..=n)
            .map(|k| {
                let t = k as f64 / n as f64;
                let (sin, cos) = (start + sweep * t).sin_cos();
                P3::new(cx + radius * cos, cy + radius * sin, line(t))
            })
            .collect()
    };
    match to.move_type {
        MoveType::Rapid => Vec::new(),
        MoveType::Linear { .. } => {
            let n = steps((end - from).norm());
            (0..=n)
                .map(|k| {
                    let t = k as f64 / n as f64;
                    P3::new(
                        from.x + (end.x - from.x) * t,
                        from.y + (end.y - from.y) * t,
                        line(t),
                    )
                })
                .collect()
        }
        MoveType::ArcCW { i, j, .. } => arc(i, j, false),
        MoveType::ArcCCW { i, j, .. } => arc(i, j, true),
    }
}

/// The dressed Steep and Shallow at its default values, and with `ramps` the
/// ramp entry in place of the default one.
fn steep_shallow(shift: f64, ramps: bool) -> Vec<Move> {
    let mut tool = ToolConfig::test_default(ToolId::from_raw(0), ToolType::EndMill);
    tool.diameter = TOOL_D;
    let stock = StockConfig {
        x: STOCK_XY,
        y: STOCK_XY,
        z: Some(TOP),
        origin_x: 0.0,
        origin_y: 0.0,
        origin_z: 0.0,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let mut session = single_op_session_with(
        stock,
        tool,
        mesh_model(part(shift), "pocket"),
        "finish",
        OperationConfig::new_default(OperationType::SteepShallow),
        |tc| {
            if ramps {
                tc.dressups.entry_style = DressupEntryStyle::Ramp;
            }
        },
    );
    generate(&mut session, 0);
    let result = session.result_at(0).expect("a result");
    result.toolpath().moves.clone()
}

/// The deepest fed move with the intent `keep`: depth, move, start, end.
fn deepest(
    moves: &[Move],
    shift: f64,
    keep: impl Fn(MoveIntent) -> bool,
) -> Option<(f64, usize, P3, P3)> {
    let mut worst: Option<(f64, usize, P3, P3)> = None;
    for (k, (from, to)) in moves.iter().zip(moves.iter().skip(1)).enumerate() {
        if !keep(to.intent) {
            continue;
        }
        for p in samples(from.target, to) {
            let depth = depth_in_part(p, shift);
            if worst.is_none_or(|w| depth > w.0) {
                worst = Some((depth, k + 1, from.target, to.target));
            }
        }
    }
    worst
}

/// The faults of one pocket: each kind of move that goes deeper than the bar
/// into the part.
fn faults(shift: f64) -> Vec<String> {
    let moves = steep_shallow(shift, false);
    let kinds = [
        ("lead-in", MoveIntent::LeadIn),
        ("lead-out", MoveIntent::LeadOut),
        ("plunge", MoveIntent::EntryPlunge),
        ("link", MoveIntent::Linking),
        ("retract", MoveIntent::Retract),
    ];
    let mut out = Vec::new();
    for (name, intent) in kinds {
        let worst = deepest(&moves, shift, |i| i == intent);
        // Not vacuous: the op still ships leads where they are safe.
        let is_lead = matches!(intent, MoveIntent::LeadIn | MoveIntent::LeadOut);
        assert!(
            worst.is_some() || !is_lead,
            "pocket moved by {shift}: no {name}"
        );
        if let Some((depth, at, from, to)) = worst.filter(|w| w.0 > BAR_MM) {
            out.push(format!(
                "moved by {shift}: {name} {depth:.3} mm at move {at}, {from:?} to {to:?}"
            ));
        }
    }
    // The pass keeps the retract where the model stands over the cut end. A
    // lead-out there climbs in place at the cut feed, then leaves over the rim.
    let climb = moves.iter().zip(moves.iter().skip(1)).find(|(from, to)| {
        let [from, end] = [from.target, to.target];
        let in_place = (end.x - from.x).hypot(end.y - from.y) < STEP_MM;
        to.intent == MoveIntent::LeadOut && in_place && end.z - from.z > BAR_MM
    });
    if let Some((from, to)) = climb {
        out.push(format!(
            "moved by {shift}: a lead-out climbs in place, {:?} to {:?}",
            from.target, to.target
        ));
    }
    out
}

#[test]
fn a_lead_holds_the_rim_of_a_pocket_on_whole_millimetres() {
    let faults = faults(0.0);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_lead_holds_the_rim_of_a_pocket_off_the_lattice() {
    let faults: Vec<String> = (1..=SHIFTS)
        .flat_map(|k| faults(f64::from(k) * SHIFT_MM))
        .collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_ramp_entry_beside_the_wall_holds_the_rim() {
    let faults: Vec<String> = (0..=SHIFTS)
        .filter_map(|k| {
            let shift = f64::from(k) * SHIFT_MM;
            let moves = steep_shallow(shift, true);
            let (depth, at, from, to) = deepest(&moves, shift, |i| i == MoveIntent::EntryRamp)
                .expect("the op ships ramp entries");
            (depth > BAR_MM).then(|| {
                format!("moved by {shift}: ramp {depth:.3} mm at move {at}, {from:?} to {to:?}")
            })
        })
        .collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
