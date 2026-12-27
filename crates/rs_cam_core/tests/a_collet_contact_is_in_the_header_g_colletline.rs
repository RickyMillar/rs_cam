//! G-COLLETLINE (queue row 5e,
//! `planning/cut_safety_review_2026-12-23/design_21_missing_warnings.md`
//! section 2 "S5"): a holder contact that a fresh simulation measures is in
//! the G-code header, with one line per op and not one line per contact.
//!
//! The model is a plate with two slots. Each slot is 30 mm deep and 14 mm
//! wide, so the holder does not fit in it. The 3D Rough clears the two slots
//! level by level: it cuts below the stick-out of 20 mm (fed contacts), and it
//! goes from slot to slot with a rapid that ends in a slot (rapid contacts).
//! A fed contact is `project.holder_collision`. A rapid contact is
//! `project.rapid_collision`. The third op has a stick-out of 60 mm: it cuts
//! the same slots, and its holder stays above the plate.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::session::{generate, mesh_model, stock_under, toolpath_config};

use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::operation_configs::{Adaptive3dEntryStyle, ClearingStrategy};
use rs_cam_core::compute::simulate::SimulationResult;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::diagnostics::{Danger, ids};
use rs_cam_core::gcode::ExportedGcode;
use rs_cam_core::geo::P3;
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::mesh::TriangleMesh;
use rs_cam_core::session::{
    ProjectSession, ProjectSessionBuilder, SimulationOptions, SimulationResolution,
};
use rs_cam_core::stock::collision::ContactMotion;
use rs_cam_core::tool::body::ContactKind;

/// Half the side of the plate, its thickness and the slot depth (mm).
const HALF: f64 = 20.0;
const PLATE: f64 = 45.0;
const SLOT: f64 = 30.0;
/// The X range of the slot at the right (mm). The left slot is its mirror.
const SLOT_X: (f64, f64) = (3.0, 17.0);
/// A stick-out below [`SLOT`], and one above it.
const SHORT: f64 = 20.0;
const LONG: f64 = 60.0;
/// The ops, in index order, with the stick-out of the tool.
const OPS: [(&str, f64); 3] = [("First", SHORT), ("Second", SHORT), ("Clear", LONG)];

fn two_slots() -> TriangleMesh {
    let (near, far) = SLOT_X;
    let ribbon = [
        (-HALF, 0.0),
        (-far, 0.0),
        (-far, -SLOT),
        (-near, -SLOT),
        (-near, 0.0),
        (near, 0.0),
        (near, -SLOT),
        (far, -SLOT),
        (far, 0.0),
        (HALF, 0.0),
    ];
    let vertices = ribbon
        .iter()
        .flat_map(|&(x, z)| [P3::new(x, -HALF, z), P3::new(x, HALF, z)])
        .collect();
    let triangles = (0..9u32)
        .flat_map(|i| {
            let a = 2 * i;
            [[a, a + 2, a + 1], [a + 1, a + 2, a + 3]]
        })
        .collect();
    TriangleMesh::from_raw(vertices, triangles)
}

/// The project, generated and simulated.
fn simulated() -> ProjectSession {
    let mut stock = stock_under(HALF, PLATE);
    rs_cam_core::compute::fixture_values::fill_unset_stock(&mut stock);
    let mut builder = ProjectSessionBuilder::new().stock(stock);
    let model = builder.add_model(mesh_model(two_slots(), "two_slots"));
    for (name, stickout_mm) in OPS {
        let tool = builder.add_tool(
            ToolConfig::builder(ToolId::from_raw(0), ToolType::EndMill)
                .diameter(6.0)
                .stickout_mm(stickout_mm)
                .build(),
        );
        let tool = builder.tools()[tool].id;
        let mut op = OperationConfig::new_default(OperationType::Adaptive3d);
        if let OperationConfig::Adaptive3d(params) = &mut op {
            params.entry_style = Adaptive3dEntryStyle::Helix;
            params.clearing_strategy = ClearingStrategy::ContourParallel;
            params.depth_per_pass = Some(3.0);
            params.stepover = Some(2.0);
        }
        let _ = builder
            .add_toolpath(0, toolpath_config(name, op, tool, model))
            .expect("a fresh session takes the op");
    }
    let mut session = builder.build();
    for index in 0..OPS.len() {
        generate(&mut session, index);
    }
    let opts = SimulationOptions {
        resolution: SimulationResolution::Fixed(0.5),
        adaptive_feed_modulation: false,
        ..SimulationOptions::default()
    };
    let _ = session
        .run_simulation(
            &opts,
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the simulation completes");
    session
}

/// The moves of `op` with this motion on which the holder meets the stock.
fn holder_moves(sim: &SimulationResult, op: ToolpathId, motion: ContactMotion) -> usize {
    let moves: std::collections::BTreeSet<usize> = sim
        .body_contacts
        .iter()
        .filter(|hit| hit.toolpath_id == op)
        .map(|hit| &hit.contact)
        .filter(|contact| contact.zone == ContactKind::Holder && contact.motion == motion)
        .map(|contact| contact.move_index)
        .collect();
    moves.len()
}

/// The ops that the header names with `id`, one entry per line.
fn named_in_header<'a>(program: &'a ExportedGcode, id: &str) -> Vec<&'a str> {
    let start = format!("(WARNING {} {id} ", Danger::Machine.label());
    program
        .gcode
        .lines()
        .filter_map(|line| line.strip_prefix(start.as_str()))
        .filter_map(|rest| rest.split(':').next())
        .collect()
}

#[test]
fn each_op_with_a_holder_contact_has_one_line_g_colletline() {
    let session = simulated();
    let sim = session.simulation_result().expect("a simulation");
    let program = session
        .export_gcode_checked(sim.cut_trace.as_deref())
        .expect("no finding refuses an export");

    for (id, motion, what) in [
        (
            ids::PROJECT_RAPID_COLLISION,
            ContactMotion::Rapid,
            "rapid move(s)",
        ),
        (
            ids::PROJECT_HOLDER_COLLISION,
            ContactMotion::Fed,
            "fed move(s)",
        ),
    ] {
        assert_eq!(
            named_in_header(&program, id),
            ["First", "Second"],
            "{id}: one line for each op with a contact\n{:?}",
            program.warnings
        );
        for (index, (name, _)) in OPS.iter().enumerate() {
            let op = session.toolpath_configs()[index].id;
            let moves = holder_moves(sim, op, motion);
            let row = program
                .warnings
                .iter()
                .find(|row| row.id == id && row.toolpath_id == Some(op));
            let Some(row) = row else {
                assert_eq!((*name, moves), ("Clear", 0), "{id}: a contact with no row");
                continue;
            };
            assert!(moves > 1, "non-vacuity: {name} has {moves} of {id}");
            // The holder is the only body that meets the stock here, so the
            // count of the row is the count of its moves.
            let count = format!("Toolpath '{name}': {moves} {what}");
            assert!(row.detail.starts_with(&count), "{count} in {}", row.detail);
        }
    }
}
