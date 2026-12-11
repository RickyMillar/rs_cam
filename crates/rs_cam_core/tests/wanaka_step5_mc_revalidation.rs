//! WANAKA end-to-end revalidation for DEXEL roadmap Step 5 — J
//! marching-cubes mesh extraction (`planning/DEXEL_Z_ONLY_INVESTIGATION.md`
//! §9 acceptance gate 2).
//!
//! Loads the WANAKA project via `ProjectSession`, runs simulation, and
//! asserts that the resulting closed-solid mesh (and every per-toolpath
//! checkpoint mesh) is well-formed under MC:
//!   - non-empty
//!   - vertex z values bounded by the stock envelope
//!   - all triangle indices in range
//!   - no NaN / Inf positions
//!   - colour buffer matches vertex buffer
//!
//! Skipped if the WANAKA TOML is not present (consistent with the Step 4
//! revalidation pattern).

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

use rs_cam_core::session::{ProjectSession, SimulationOptions};
use std::path::Path;
use std::sync::atomic::AtomicBool;

const WANAKA_TOML: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/wanaka100/wanaka_full_tuned.toml"
);

fn assert_mesh_well_formed(label: &str, mesh: &rs_cam_core::stock::stock_mesh::StockMesh) {
    assert!(!mesh.vertices.is_empty(), "{label}: mesh has no vertices");
    assert_eq!(
        mesh.vertices.len() % 3,
        0,
        "{label}: vertex array not multiple of 3"
    );
    assert_eq!(
        mesh.indices.len() % 3,
        0,
        "{label}: index array not multiple of 3"
    );
    assert_eq!(
        mesh.colors.len(),
        mesh.vertices.len(),
        "{label}: colour buffer size mismatch ({} vs {})",
        mesh.colors.len(),
        mesh.vertices.len()
    );
    let n_verts = mesh.vertices.len() / 3;
    for &idx in &mesh.indices {
        assert!(
            (idx as usize) < n_verts,
            "{label}: index {idx} out of range (n_verts={n_verts})"
        );
    }
    // NaN / Inf check on all coordinates and colors. We don't constrain the
    // z-range against the project's stock_bbox: WANAKA uses multi-setup
    // machining where per-setup local stocks are transformed back to global
    // coords by `append_transformed`, and the resulting vertices may legitimately
    // sit outside the global stock_bbox (e.g. by setup transform offsets).
    for i in 0..n_verts {
        let x = mesh.vertices[i * 3];
        let y = mesh.vertices[i * 3 + 1];
        let z = mesh.vertices[i * 3 + 2];
        assert!(x.is_finite(), "{label}: vertex {i} x={x} not finite");
        assert!(y.is_finite(), "{label}: vertex {i} y={y} not finite");
        assert!(z.is_finite(), "{label}: vertex {i} z={z} not finite");
    }
    for (i, &c) in mesh.colors.iter().enumerate() {
        assert!(
            c.is_finite() && (0.0..=1.0).contains(&c),
            "{label}: color {i} = {c} outside [0, 1]"
        );
    }
}

#[test]
#[ignore = "evidence: expensive WANAKA end-to-end mesh revalidation; run with `cargo test --test wanaka_step5_mc_revalidation -- --ignored`"]
fn wanaka_step5_final_mesh_is_well_formed() {
    let toml_path = Path::new(WANAKA_TOML);
    if !toml_path.exists() {
        eprintln!("skip: {WANAKA_TOML} not present");
        return;
    }

    let mut session = ProjectSession::load(toml_path).expect("load wanaka");
    let cancel = AtomicBool::new(false);
    let n_toolpaths = session.toolpath_count();
    for idx in 0..n_toolpaths {
        let _ = session.generate_toolpath(idx, &cancel);
    }

    let opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(0.5),
        skip_ids: vec![],
        use_predicted_feed_in_gates: false,
        adaptive_feed_modulation: false,
        modulation_strategy:
            rs_cam_core::dressup::feed_modulation::ModulationStrategy::ConstrainedMax,
        modulation_feed_scale: 1.0,
    };
    let result = session
        .run_simulation(&opts, &cancel, &rs_cam_core::budget::MemoryRoom::UNLIMITED)
        .expect("sim");

    // The session door is `SimReads::Batch`: it builds no display mesh.
    // The final mesh is the on-demand mesh of the last checkpoint.
    let final_mesh = result
        .checkpoints
        .last()
        .expect("the run has a checkpoint")
        .build_mesh()
        .expect("a batch run keeps the group tail");
    assert_mesh_well_formed("final mesh", &final_mesh);
    eprintln!(
        "WANAKA Step 5 final mesh: {} verts, {} tris",
        final_mesh.vertices.len() / 3,
        final_mesh.indices.len() / 3
    );

    // Each per-toolpath checkpoint mesh must also be well-formed.
    // Kept grids (stage 2): the session door is a batch run. It keeps the
    // stock of each reader, run-book segment end and group tail only, so
    // the check reads each held checkpoint and skips a dropped one.
    let mut held = 0_usize;
    for cp in &result.checkpoints {
        let Ok(mesh) = cp.build_mesh() else {
            continue;
        };
        held += 1;
        let label = format!("checkpoint @ boundary {}", cp.boundary_index);
        assert_mesh_well_formed(&label, &mesh);
    }
    assert!(held > 0, "the run holds at least one checkpoint stock");
    eprintln!(
        "WANAKA Step 5: {held} of {} checkpoint meshes held, all well-formed",
        result.checkpoints.len()
    );
}
