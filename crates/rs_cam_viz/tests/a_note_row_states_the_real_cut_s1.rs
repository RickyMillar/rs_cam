//! A note row of the selection list states what the op does (audit S1,
//! 2026-12-22).
//!
//! # The claim
//!
//! A Profile Outside with no tabs on a part outline, at the model bottom,
//! cuts the part free. The row says so. Before the fix the panel wrote "is
//! not cut" for every note, so this row read "1 closed loop is not cut",
//! which is the opposite of a safety message.
//!
//! Red proof: draw "N <kind> is not cut" for each note in `draw_findings`.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test a_note_row_states_the_real_cut_s1
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod inspector_harness_p6_7;

use inspector_harness_p6_7 as h;
use rs_cam_core::compute::catalog::OperationConfig;
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::ProfileConfig;
use rs_cam_core::compute::stock_config::{ModelKind, ModelUnits, StockConfig};
use rs_cam_core::ops::profile::ProfileSide;

fn painted(tab_count: usize) -> Vec<String> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/gui_step/stepped_block.step");
    let model = rs_cam_core::io::load_model_file(
        &path,
        rs_cam_core::ids::ModelId::from_raw(h::MODEL),
        ModelKind::Step,
        ModelUnits::Millimeters,
        Default::default(),
    )
    .expect("the STEP fixture loads");
    let stock = StockConfig {
        x: 70.0,
        y: 50.0,
        z: Some(30.0),
        origin_x: -5.0,
        origin_y: -5.0,
        auto_from_model: false,
        ..StockConfig::default()
    };
    let profile = OperationConfig::Profile(ProfileConfig {
        side: ProfileSide::Outside,
        floor: Floor::ModelBottom { depth: 0.0 },
        tab_count,
        ..ProfileConfig::default()
    });
    let mut state = h::state(model, 6.0, stock, profile);
    h::render(&h::ctx(), &mut state, h::RAIL_WIDTH)
        .into_iter()
        .map(|p| p.text)
        .collect()
}

#[test]
fn the_row_says_that_the_cut_frees_the_part_s1() {
    let texts = painted(0);
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("This cut frees the part")),
        "the row states the safety fact: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("not cut")),
        "the op cuts the outline: {texts:?}"
    );
}

#[test]
fn tabs_remove_the_row_s1() {
    let texts = painted(4);
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("This cut frees the part")),
        "tabs hold the part: {texts:?}"
    );
}
