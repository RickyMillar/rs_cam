//! Shared helpers for the `rs_cam_core` integration tests.
//!
//! Each integration test file is its own crate, so common fixtures were
//! historically copy-pasted between them. This module holds the helpers
//! that were genuinely byte-identical across files; include it with
//! `mod common;` and import what you need. (Helpers that have drifted
//! into per-test variants — e.g. the F-### terrain/pocket session
//! builders — deliberately stay local to their test file so each
//! regression sentry keeps exercising exactly its own fixture.)
//!
//! `dead_code` is allowed because every consuming test binary only uses
//! a subset of these helpers.
//!
//! # Layout and why it is a directory, not a test target
//!
//! Cargo builds one test binary per `.rs` file *directly* under `tests/`.
//! `tests/common/` is a directory whose `mod.rs` is pulled in with a plain
//! `mod common;`, so it compiles into each consuming binary and is never a
//! target of its own. That is the stock Rust integration-test convention and
//! it is already what 13 files in this suite do, so C6 grew it rather than
//! introducing a second mechanism. (The `#[path]` include style is used
//! elsewhere — `literature_matrix/` — but only to split ONE harness's private
//! internals across files, which is a different job.)
//!
//! # Submodules (C6, the shared fixture library)
//!
//! | module | what it holds |
//! |---|---|
//! | [`adaptive_islands`] | the six-island 2D Adaptive pocket, generated and simulated, and its load limit (G-ADAPTORDER, G-ADAPTLINKLOAD, G-ADAPTPASSLOAD) |
//! | [`adversarial2d`] | R2's hostile 2D fixtures, their non-vacuity measures, the wall-clock/RSS watchdog, the cancellation seam, and the SVG renderers |
//! | [`bandmap`] | the finish-planner band-territory `BandMap` + deviation-histogram instrument (stock-mesh-vertex-deviation lineage — see its module doc for why this is NOT the `column_deviations`/COLUMNS lineage h4 uses) |
//! | [`bulk_pocket`] | the 18 mm bulk rough on a block with a row of pockets, with or without a centre core, and the replay of its program (G-RINGWEDGE, G-CPWEDGE) |
//! | [`feeds_cells`] | the feeds cell walk of the series sentries: the FM1 tool, op and Suggest door at 2 and 3 flutes (ruling 2026-10-31) |
//! | [`column_deviations`] | the column deviations of a finished run, each group from its tail checkpoint through `collect_checkpoint_column_deviations` (the run stores none) |
//! | [`deepest_layer`] | the layer depth of an emitted toolpath of a flat tool on a grid of points, and the wood that stands at the end (`a_rough_takes_one_pass_per_layer`) |
//! | [`chain`] | the F.4 generate/simulate fixpoint ladder + measurement-resolution re-sim, shared by wanaka-chain harnesses |
//! | [`meshes`] | synthetic mesh generators: plateau, grooved block, sawtooth plate, height fields, profile extrusion |
//! | [`monge`] | Monge-quadric heightfield curvature: scale-normalised 6x6 fit, shape operator, `t1` axis, Zou strip width, line-field statistics — extracted from `wanaka_curvature_anisotropy.rs` + `zone_coherence_census.rs`, which keep their own copies per the migration policy below |
//! | [`offset_lab`] | M5's 2D-offset bench: fixtures, cascade runner, per-ring attribution, erosion oracle |
//! | [`op_fixtures`] | the all-op fixtures of G-OPGOLDEN and W4: one fixture per `GeometryRequirement`, the registry tool, the rest-arm prior op, the flipped frame and the post-precision fingerprint |
//! | [`reference_plate`] | **ARP-1**, the analytic reference plate: 16 non-blending closed-form zones with exact normals, curvatures, band areas and tool-reach floors, tessellated per zone in its own natural parameter |
//! | [`tools`] | the shipped taper / ball control as both `MillingCutter` shapes and `ToolConfig` records |
//! | [`session`] | `LoadedModel` / `StockConfig` / the 18-field `ToolpathConfig` / one-op `ProjectSession` builders |
//! | [`kernels`] | one level of Pocket, Profile and Zigzag through the kernels their Layered adapters call (D3) |
//! | [`gcode_fixtures`] | the G-code golden corpus: one builder per fixture, the dialect list and the golden paths (G9) |
//! | [`fingerprint`] | the single canonical FNV-1a-over-`Debug` toolpath fingerprint |
//! | [`scallop_oracle`] | M4's analytic tool-envelope surface scorer + its ground-truth validation helpers |
//! | [`kind_fixtures`] | the five simulated fixtures of the cut-kind sentries (Pocket with a ramp, Pocket with dogbones, Profile with tabs and leads, the D65 shelf, a 2D Adaptive helix) |
//! | [`zladder`] | the commanded Z ladder read from `SpanKind::DepthPass` spans, plus the sample→`pass_index` join — and the measured record that the AS013 ladder has a SHORT FINAL PASS, which is why the F-027/F-031 bars were NOT converted to per-pass ratios |
//!
//! # Migration policy
//!
//! **New tests import from here. Existing tests migrate opportunistically,
//! never in bulk.** A sentry's value is that it has not changed; rewriting
//! working sentries to use a new helper spends that value for tidiness. Move
//! a test over when you are editing it anyway — and when you do, its
//! assertions and any pinned constants must come through untouched.

#![allow(
    dead_code,
    reason = "each test binary that includes this module uses only part of it"
)]
#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

pub mod adaptive_islands;
pub mod adversarial2d;
pub mod bandmap;
pub mod bulk_pocket;
pub mod chain;
pub mod column_deviations;
pub mod deepest_layer;
pub mod feeds_cells;
pub mod fingerprint;
pub mod gcode_fixtures;
pub mod k5_cases;
pub mod kernels;
pub mod kind_fixtures;
pub mod meshes;
// `monge`, `reference_plate` and `scallop_oracle` read `rs_cam_core::metrology`,
// which sits behind `test-support` (F085). A binary that uses one of them
// carries `required-features = ["test-support"]` in `Cargo.toml`.
#[cfg(feature = "test-support")]
pub mod monge;
pub mod offset_lab;
pub mod op_fixtures;
#[cfg(feature = "test-support")]
pub mod reference_plate;
#[cfg(feature = "test-support")]
pub mod scallop_oracle;
pub mod session;
pub mod tools;
pub mod wide_samples;
pub mod zladder;

use std::path::PathBuf;

use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};

/// Absolute path to the workspace root (two levels up from the crate
/// manifest dir), canonicalized.
pub fn repo_root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root resolves")
}

/// The fixture a test reads, which must exist (F153).
///
/// A gate test that returns early when its fixture is missing passes with
/// nothing checked. The fixtures live in the repository, so a missing one
/// is a defect of the checkout, and the test panics and names the path.
pub fn require_fixture(path: &std::path::Path) -> &std::path::Path {
    assert!(
        path.exists(),
        "fixture {} is missing; a gate test does not skip, it fails",
        path.display()
    );
    path
}

/// Canonical 6 mm 2-flute flat end mill used across the F-024/F-035 and
/// lift-bridge pocket sentries (45 mm stickout, 6.35 mm shank).
pub fn make_endmill_6mm() -> ToolConfig {
    ToolConfig::builder(ToolId::from_raw(0), ToolType::EndMill)
        .diameter(6.0)
        .flute_mm(25.0)
        .shank_mm(6.35)
        .stickout_mm(45.0)
        .flutes(2)
        .name("End Mill 6mm")
        .build()
}
