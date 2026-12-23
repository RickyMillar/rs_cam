//! G-ENVMEMO (queue row 6a-2): the session holds the safe envelope of each
//! toolpath (`session/envelope_memo.rs`), and the held answer is the answer
//! that a session with an empty memo gives.
//!
//! 1. A second question with the same inputs builds nothing. A change that
//!    the envelope does not read (a name) builds nothing.
//! 2. A change of each input of `EnvelopeInput` builds again, for the
//!    readers with the run modulation and for the readers without it. The
//!    answer is then equal to that of a session clone, which starts with an
//!    empty memo. The leaf inputs of the Suggest context each have a row:
//!    the stock box, the padding, the model box, the Z flip of the setup,
//!    the earlier leave and the dressups.
//! 3. The run modulation: a modulated simulation changes the answer.
//! 4. A refused pairing is held too, and a repair of it builds again.
//! 5. The memo holds at most two envelopes for each toolpath, and a deleted
//!    toolpath keeps none.
//!
//! `cargo test -p rs_cam_core -q --test the_envelope_memo_reads_each_input_g_envmemo`

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::kind_fixtures::{FLAT_CELL, TOOL_D};
use common::meshes::height_field;
use common::op_fixtures::{flat_stock, outline_model};
use common::session::{mesh_model, single_op_session, stock_over, toolpath_config};
use common::tools::endmill_tool_config;
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::fixture_values::fixture_op;
use rs_cam_core::compute::operation_configs::PocketConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::compute::transform::FaceUp;
use rs_cam_core::dressup::feed_modulation::RunModulation;
use rs_cam_core::feeds::SpindleStrategyKind;
use rs_cam_core::feeds::envelope::EnvelopeInput;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::session::{
    Command, FeedModulationSwitch, ProjectSession, ProjectSessionBuilder, RemoveToolpathArgs,
    ReplaceToolArgs, SetDressupConfigArgs, SetFeedModulationArgs, SetMachineArgs,
    SetPostConfigArgs, SetSetupFaceArgs, SetSetupNameArgs, SetStockConfigArgs,
    SetToolpathModelArgs, SetToolpathParamArgs, SimulationOptions, SimulationResolution,
};

/// The half width of the first plate (mm). The second plate is wider.
const HALF_MM: f64 = 20.0;
/// The top of each plate (mm).
const PLATE_Z_MM: f64 = 10.0;
/// The index of the finish: the op whose envelope the rows read.
const FINISH: usize = 1;
/// The slots of a toolpath: with the run modulation and without it.
const SLOTS: u64 = 2;

fn stock() -> StockConfig {
    StockConfig {
        material: Material::SolidWood {
            species: WoodSpecies::WhiteOak,
        },
        ..stock_over(HALF_MM, PLATE_Z_MM + 1.0)
    }
}

/// A 3D rough that leaves stock, then a finish of the same plate. A second
/// plate with another box is in the project.
fn session() -> ProjectSession {
    let mut builder = ProjectSessionBuilder::new().stock(stock());
    let rough = builder.add_tool(endmill_tool_config(TOOL_D));
    let ball = builder.add_tool(ToolConfig::test_default(
        ToolId::from_raw(0),
        ToolType::BallNose,
    ));
    let rough = builder.tools()[rough].id;
    let ball = builder.tools()[ball].id;
    let plate = |half: f64| mesh_model(height_field(half, 5.0, |_, _| PLATE_Z_MM), "plate");
    let model = builder.add_model(plate(HALF_MM));
    let _ = builder.add_model(plate(2.0 * HALF_MM));
    for (name, op, tool) in [
        ("Rough", OperationType::Adaptive3d, rough),
        ("Finish", OperationType::DropCutter, ball),
    ] {
        let _ = builder
            .add_toolpath(0, toolpath_config(name, fixture_op(op), tool, model))
            .expect("the op enters the project");
    }
    builder.build()
}

/// What the readers of the envelope of the op at `index` get: the full
/// envelope with the run modulation, its limit rows, and the diagnostic of
/// the stated point, which reads the envelope with no modulation.
fn answer(session: &ProjectSession, index: usize) -> String {
    let tc = session.toolpath_config_at(index).expect("the op");
    let tool = session
        .tools()
        .iter()
        .find(|t| Some(t.id) == tc.tool_id)
        .expect("the tool");
    let rows = session
        .limit_rows(index, None)
        .expect("the op")
        .envelope()
        .expect("a tool");
    format!(
        "{:?}\n{rows:?}\n{:?}",
        session.safe_envelope(tc).expect("a tool"),
        session.suggest_warnings_for_toolpath(tc, tool),
    )
}

/// A clone starts with an empty memo, so it cannot give an old answer.
fn fresh_answer(session: &ProjectSession, index: usize) -> String {
    let clone = session.clone();
    assert_eq!(clone.envelopes_held(), 0, "a clone starts empty");
    answer(&clone, index)
}

fn apply(session: &mut ProjectSession, command: Command) {
    let _ = session.apply(command).expect("the change is legal");
}

fn param(session: &mut ProjectSession, index: usize, param: &str, value: f64) {
    apply(
        session,
        Command::SetToolpathParam(SetToolpathParamArgs {
            index,
            param: param.to_owned(),
            value: serde_json::json!(value),
        }),
    );
}

fn edit_stock(session: &mut ProjectSession, edit: impl FnOnce(&mut StockConfig)) {
    let mut stock = session.stock_config().clone();
    edit(&mut stock);
    apply(
        session,
        Command::SetStockConfig(SetStockConfigArgs {
            stock: Box::new(stock),
        }),
    );
}

/// One change of one input of the envelope of the finish.
type Change = (&'static str, fn(&mut ProjectSession));

/// Every field of the envelope input. No `..`: a new field is a compile
/// error here until someone adds a change of it to [`CHANGES`].
fn every_input_has_a_change(input: &EnvelopeInput<'_>) {
    let EnvelopeInput {
        operation: _,
        tool: _,
        machine: _,
        material: _,
        // One embedded table: no command changes it.
        lut: _,
        spindle_strategy: _,
        // The stock box, the padding, the model box, the Z flip, the
        // earlier leave and the dressups.
        context: _,
        // `a_modulated_run_gives_a_new_envelope_g_envmemo`.
        modulation: _,
    } = input;
}

const CHANGES: &[Change] = &[
    ("the operation", |s| param(s, FINISH, "feed_rate", 900.0)),
    ("the tool", |s| {
        let mut tool = s.tools()[1].clone();
        tool.diameter *= 0.5;
        apply(
            s,
            Command::ReplaceTool(ReplaceToolArgs {
                tool_id: tool.id,
                config: Box::new(tool),
            }),
        );
    }),
    ("the machine", |s| {
        let mut machine = s.machine().clone();
        machine.max_cutting_feed_mm_min = Some(800.0);
        apply(
            s,
            Command::SetMachine(SetMachineArgs {
                machine: Box::new(machine),
            }),
        );
    }),
    ("the material", |s| {
        edit_stock(s, |stock| {
            stock.material = Material::SolidWood {
                species: WoodSpecies::GenericSoftwood,
            };
        });
    }),
    ("the spindle policy", |s| {
        let mut post = s.post_config().clone();
        // The ceiling binds under this strategy only.
        post.spindle_strategy = SpindleStrategyKind::ConstantChip;
        post.spindle_rpm_ceiling = Some(11_000);
        apply(
            s,
            Command::SetPostConfig(SetPostConfigArgs {
                post: Box::new(post),
            }),
        );
    }),
    ("the stock box", |s| {
        edit_stock(s, |stock| stock.z = Some(PLATE_Z_MM + 4.0));
    }),
    ("the stock padding", |s| {
        edit_stock(s, |stock| stock.padding += 1.5);
    }),
    // Both ops move to the wide plate, so the earlier leave stays.
    ("the model box", |s| {
        let wide = s.models()[1].id;
        for index in 0..=FINISH {
            apply(
                s,
                Command::SetToolpathModel(SetToolpathModelArgs {
                    index,
                    model_id: wide,
                }),
            );
        }
    }),
    ("the Z flip of the setup", |s| {
        apply(
            s,
            Command::SetSetupFace(SetSetupFaceArgs {
                setup_index: 0,
                face_up: FaceUp::Bottom,
            }),
        );
    }),
    ("the leave of the earlier op", |s| {
        param(s, 0, "stock_to_leave_axial", 0.9);
    }),
    ("the dressups", |s| {
        let mut dressups = s.toolpath_configs()[FINISH].dressups.clone();
        // The door strips an entry style, a lead and a link from a drop cutter.
        dressups.entry_clearance_mm += 0.5;
        apply(
            s,
            Command::SetDressupConfig(SetDressupConfigArgs {
                index: FINISH,
                dressups: Box::new(dressups),
            }),
        );
    }),
];

#[test]
fn a_question_with_the_same_inputs_builds_nothing_g_envmemo() {
    let mut s = session();
    let first = answer(&s, FINISH);
    assert_eq!(s.envelope_builds(), SLOTS, "one envelope for each slot");
    assert_eq!(answer(&s, FINISH), first);
    assert_eq!(
        s.envelope_builds(),
        SLOTS,
        "an unchanged question built again"
    );
    apply(
        &mut s,
        Command::SetSetupName(SetSetupNameArgs {
            setup_index: 0,
            name: "renamed".to_owned(),
        }),
    );
    // A value of the EARLIER op that the finish does not read.
    param(&mut s, 0, "feed_rate", 700.0);
    assert_eq!(answer(&s, FINISH), first);
    assert_eq!(
        s.envelope_builds(),
        SLOTS,
        "a value that the envelope does not read built it again"
    );
}

#[test]
fn a_change_of_each_input_gives_the_answer_of_an_empty_memo_g_envmemo() {
    let _: fn(&EnvelopeInput<'_>) = every_input_has_a_change;
    let mut wrong = Vec::new();
    let mut moved = Vec::new();
    for (name, change) in CHANGES {
        let mut s = session();
        let before = answer(&s, FINISH);
        assert_eq!(s.envelope_builds(), SLOTS);
        change(&mut s);
        let after = answer(&s, FINISH);
        let built = s.envelope_builds() - SLOTS;
        if built != SLOTS {
            wrong.push(format!("{name}: {built} new envelopes, not {SLOTS}"));
        }
        if after != fresh_answer(&s, FINISH) {
            wrong.push(format!("{name}: an old answer"));
        }
        if after != before {
            moved.push(*name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Non-vacuity: these changes move the answer itself on this fixture.
    assert_eq!(moved, MOVES_THE_ANSWER);
}

/// The changes that move the answer of the fixture. The count of new
/// envelopes holds the other four: a drop cutter reads no value of them.
const MOVES_THE_ANSWER: &[&str] = &[
    "the operation",
    "the tool",
    "the machine",
    "the material",
    "the spindle policy",
    "the model box",
    "the leave of the earlier op",
];

#[test]
fn a_modulated_run_gives_a_new_envelope_g_envmemo() {
    let mut s = single_op_session(
        flat_stock(),
        endmill_tool_config(TOOL_D),
        outline_model(),
        "pocket",
        OperationConfig::Pocket(PocketConfig::default()),
    );
    s.generate_toolpath(0, &AtomicBool::new(false))
        .expect("the op generates");
    let planned = answer(&s, 0);
    assert!(matches!(
        s.run_modulation_of(0),
        RunModulation::NotRun { .. }
    ));
    s.run_simulation(
        &SimulationOptions {
            resolution: SimulationResolution::Fixed(FLAT_CELL),
            adaptive_feed_modulation: true,
            ..SimulationOptions::default()
        },
        &AtomicBool::new(false),
        &rs_cam_core::budget::MemoryRoom::UNLIMITED,
    )
    .expect("the session simulates");
    assert!(matches!(
        s.run_modulation_of(0),
        RunModulation::Current { .. }
    ));
    let modulated = answer(&s, 0);
    assert_ne!(planned, modulated, "the rows name the modulation");
    assert_eq!(modulated, fresh_answer(&s, 0));

    apply(
        &mut s,
        Command::SetFeedModulation(SetFeedModulationArgs {
            switch: FeedModulationSwitch::Off,
        }),
    );
    assert_eq!(s.run_modulation_of(0), RunModulation::Off);
    let off = answer(&s, 0);
    assert_ne!(off, modulated);
    assert_eq!(off, fresh_answer(&s, 0));
}

#[test]
fn a_refused_pairing_is_held_g_envmemo() {
    // The engine refuses a flat end mill on a Scallop finish.
    let mut s = single_op_session(
        stock(),
        endmill_tool_config(TOOL_D),
        mesh_model(height_field(HALF_MM, 5.0, |_, _| PLATE_Z_MM), "plate"),
        "Scallop",
        fixture_op(OperationType::Scallop),
    );
    let envelope = |s: &ProjectSession| {
        s.safe_envelope(s.toolpath_config_at(0).expect("the op"))
            .expect("a tool")
    };
    let first = envelope(&s).expect_err("a flat end mill has no scallop");
    let second = envelope(&s).expect_err("the same refusal");
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
    assert_eq!(s.envelope_builds(), 1, "the refusal was not held");

    let mut ball = ToolConfig::test_default(ToolId::from_raw(0), ToolType::BallNose);
    ball.id = s.tools()[0].id;
    apply(
        &mut s,
        Command::ReplaceTool(ReplaceToolArgs {
            tool_id: ball.id,
            config: Box::new(ball),
        }),
    );
    assert!(envelope(&s).is_ok(), "the memo kept an old refusal");
}

#[test]
fn the_memo_holds_two_envelopes_for_each_toolpath_of_the_project_g_envmemo() {
    let mut s = session();
    for feed in [600.0, 700.0, 800.0] {
        param(&mut s, FINISH, "feed_rate", feed);
        let _ = answer(&s, 0);
        let _ = answer(&s, FINISH);
        assert_eq!(s.envelopes_held(), 4, "two ops with two slots");
    }
    apply(
        &mut s,
        Command::RemoveToolpath(RemoveToolpathArgs { index: 0 }),
    );
    let after = answer(&s, 0);
    assert_eq!(s.envelopes_held(), 2, "the deleted op keeps its envelopes");
    assert_eq!(after, fresh_answer(&s, 0));
}
