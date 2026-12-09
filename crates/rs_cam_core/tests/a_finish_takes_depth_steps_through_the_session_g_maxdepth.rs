//! G-MAXDEPTH B2b — the max depth of cut of a finishing op, through the
//! session (`ProjectSession`, the door every surface uses).
//!
//! The kernel (`finish::depth_steps`) has its own sentries
//! (`a_finish_through_thick_stock_takes_depth_steps_g_maxdepth`,
//! `a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth`).
//! This file holds the wiring: the setting, the capability, the stage in
//! `JobPhases::run_stages`, the links, the C1 door and the findings.
//!
//! # The fixture
//!
//! The fixture of G-FINISHDEPTH
//! (`a_finish_that_slots_through_left_stock_exceeds_g_finishdepth.rs`): the
//! Wanaka R1 x 6 x 20 mm tapered ball on white oak, a Drop Cutter finish
//! over a flat plate at Z 10, the stock top `leave` over the plate. The op
//! reads the remaining stock (`FromRemainingStock`), so the stock before
//! the op is the board.
//!
//! # The claims
//!
//! - S-SET: the setting. Off writes no key; a stated value and "auto" go
//!   through the file; a change stales the result; a value that is not
//!   finite and positive is refused at the setter and at load.
//! - S-TAIL: with the option on, the toolpath ends with the toolpath of the
//!   option off, move for move; the moves before it are the extra cuts and
//!   their links, and the last of them is a retract. On thin stock the two
//!   toolpaths are equal.
//! - S-RULE: before each fed chain of the toolpath, on the stock at that
//!   time, the layer over the cutter surface is at most `d + eps` (the
//!   level epsilon; the swept stamp needs no slope allowance since
//!   G-SWEPTSLOPE); the finish alone reads more (the control).
//! - S-GATE: the vendor depth finding with the option Off and Auto (numbers
//!   printed; the assertion is what is true).
//! - S-WALK: exactly the nine finishing rows take the option; on a tenth row
//!   the option changes no move and warns.
//! - S-FRESH: a `Fresh` op with the option: the same toolpath and a warning.
//! - S-AUTO: Auto takes the depth of the vendor row (read through the same
//!   door); with no row it warns.
//! - S-ZIGZAG: a band of parallel extra cuts links (a run may go reversed);
//!   its only retract is the last extra move.
//! - S-HOP (task 4): two areas whose gap is over the area join and under
//!   the op's link hookup dial: the hop between them is a link, not a
//!   retract, and no link move cuts stock.
//! - S-LIVE (task 4): over a trench that ends each finish chain in thick
//!   stock, the links of the extra cuts read the live stock of
//!   their chain, so a link between neighbour runs over ground that the
//!   chain cleared lands without a plunge.
//!
//! `cargo test -p rs_cam_core -q --test a_finish_takes_depth_steps_through_the_session_g_maxdepth`

#![expect(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stderr,
    reason = "test code: a panic is how a test reports a failure; the numbers go to stderr for the report"
)]

mod common;

use std::sync::atomic::AtomicBool;

use common::meshes::height_field;
use common::session::{generate_all_in_plan_order, mesh_model, single_op_session_with, stock_over};
use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::config::{DressupConfig, MaxDepthOfCut, StockSource};
use rs_cam_core::compute::domain::DomainRefusal;
use rs_cam_core::compute::operation_configs::DropCutterConfig;
use rs_cam_core::compute::tool_config::{ToolConfig, ToolFact, ToolId, ToolType};
use rs_cam_core::compute::toolpath_stats::{MaxDepthSource, MaxDepthStepsFinding};
use rs_cam_core::dexel_stock::{StockCutDirection, TriDexelStock};
use rs_cam_core::diagnostics::ids;
use rs_cam_core::finish::depth_steps::level_epsilon_mm;
use rs_cam_core::geo::P3;
use rs_cam_core::material::{Material, WoodSpecies};
use rs_cam_core::session::{
    Command, ProjectSession, SessionError, SetDressupFieldArgs, SimulationOptions,
    SimulationResolution,
};
use rs_cam_core::stock::radial_profile::{LUT_SAMPLES, RadialProfileLUT};
use rs_cam_core::tool::MillingCutter;
use rs_cam_core::tool_load::vendor_depth::VendorDepthVerdict;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType, Toolpath};

/// The plate top (mm).
const PLATE_Z_MM: f64 = 10.0;
/// The half width of the plate (mm).
const HALF_MM: f64 = 6.0;
/// The Wanaka peak depth of the slotting finish (G-FINISHDEPTH).
const THICK_MM: f64 = 5.75;
/// A stock thinner than the depth below.
const THIN_MM: f64 = 0.2;
/// The stated depth of S-TAIL and S-RULE, mm. With `THICK_MM` it gives
/// `ceil(5.75 / 2) - 1 = 2` extra levels.
const D_MM: f64 = 2.0;
/// The tip of the Wanaka tool (G-FINISHDEPTH: `diameter = 2.0`).
const TIP_MM: f64 = 2.0;
/// The simulation cell of the fixture, mm (G-FINISHDEPTH reads 0.25).
const CELL_MM: f64 = 0.25;

/// The Wanaka R1 x 6 x 20 mm 2F tapered ball (G-FINISHDEPTH).
fn wanaka_tool() -> ToolConfig {
    let mut t = ToolConfig::test_default(ToolId::from_raw(1), ToolType::TaperedBallNose);
    t.diameter = TIP_MM;
    t.set_flute_count(ToolFact::Stated(2));
    t.set_cutting_length(ToolFact::Stated(20.0));
    t.set_taper_half_angle(ToolFact::Stated(5.7106));
    t.set_shank_diameter(ToolFact::Stated(6.0));
    t.shaft_diameter = 6.0;
    t.set_stickout(ToolFact::Stated(28.0));
    t
}

fn white_oak() -> Material {
    Material::SolidWood {
        species: WoodSpecies::WhiteOak,
    }
}

fn drop_cutter() -> OperationConfig {
    OperationConfig::DropCutter(DropCutterConfig {
        stepover: Some(0.5),
        feed_rate: Some(3657.0),
        plunge_rate: Some(240.0),
        spindle_rpm: Some(24_000),
        ..DropCutterConfig::default()
    })
}

/// The plate session: one op, the stock top `leave_mm` over the plate.
fn plate_session(
    leave_mm: f64,
    material: Material,
    op: OperationConfig,
    source: StockSource,
    setting: MaxDepthOfCut,
) -> ProjectSession {
    session_on(
        height_field(HALF_MM, 1.0, |_, _| PLATE_Z_MM),
        leave_mm,
        material,
        op,
        source,
        setting,
    )
}

/// One op on `mesh`, the stock top `leave_mm` over the plate top.
fn session_on(
    mesh: rs_cam_core::mesh::TriangleMesh,
    leave_mm: f64,
    material: Material,
    op: OperationConfig,
    source: StockSource,
    setting: MaxDepthOfCut,
) -> ProjectSession {
    let stock = StockConfig {
        material,
        ..stock_over(HALF_MM, PLATE_Z_MM + leave_mm)
    };
    let mut session = single_op_session_with(
        stock,
        wanaka_tool(),
        mesh_model(mesh, "plate"),
        "Finish",
        op,
        |tc| {
            tc.stock_source = source;
            tc.dressups.max_depth_of_cut = setting;
        },
    );
    let _ = session
        .apply(Command::SetSimulationResolution(
            rs_cam_core::session::SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(CELL_MM),
            },
        ))
        .expect("the resolution is in its domain");
    session
}

/// Generate every op in plan order (a rest op simulates first).
fn generate(session: &mut ProjectSession) {
    let failures = generate_all_in_plan_order(session, &AtomicBool::new(false));
    assert!(failures.is_empty(), "generation fails: {failures:?}");
}

fn simulate(session: &mut ProjectSession) {
    session
        .run_simulation(
            &SimulationOptions {
                resolution: SimulationResolution::Fixed(CELL_MM),
                ..SimulationOptions::default()
            },
            &AtomicBool::new(false),
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .expect("the session simulates");
}

fn moves(session: &ProjectSession) -> Vec<Move> {
    session
        .result_at(0)
        .expect("the op has a result")
        .toolpath()
        .moves
        .clone()
}

fn finding(session: &ProjectSession) -> Option<MaxDepthStepsFinding> {
    session
        .result_at(0)
        .expect("the op has a result")
        .stats
        .max_depth_steps
        .clone()
}

fn diagnostic_ids(session: &ProjectSession) -> Vec<String> {
    session
        .diagnose_toolpath(0)
        .expect("the toolpath")
        .iter()
        .map(|d| d.id.as_str().to_owned())
        .collect()
}

/// Two moves are the same move: target, kind and feed, intent, feed cap.
fn same_move(a: &Move, b: &Move) -> bool {
    a.target == b.target
        && a.move_type == b.move_type
        && a.intent == b.intent
        && a.feed_cap == b.feed_cap
}

/// The index of the first move of the option-off toolpath `off` at the end
/// of `on`, when `on` ends with `off` move for move.
fn tail_start(on: &[Move], off: &[Move]) -> Option<usize> {
    let k = on.len().checked_sub(off.len())?;
    on[k..]
        .iter()
        .zip(off)
        .all(|(a, b)| same_move(a, b))
        .then_some(k)
}

fn set_field(session: &mut ProjectSession, value: serde_json::Value) -> Result<(), SessionError> {
    session
        .apply(Command::SetDressupField(SetDressupFieldArgs {
            index: 0,
            key: "max_depth_of_cut".to_owned(),
            value,
        }))
        .map(|_| ())
}

/// The plate session generated with the option off, then on (`setting`).
/// Returns (off moves, on session).
fn off_then_on(leave_mm: f64, setting: serde_json::Value) -> (Vec<Move>, ProjectSession) {
    let mut session = plate_session(
        leave_mm,
        white_oak(),
        drop_cutter(),
        StockSource::FromRemainingStock,
        MaxDepthOfCut::Off,
    );
    generate(&mut session);
    let off = moves(&session);
    assert!(
        finding(&session).is_none(),
        "the option off records nothing"
    );
    set_field(&mut session, setting).expect("the setter takes the value");
    generate(&mut session);
    (off, session)
}

// ── S-SET ───────────────────────────────────────────────────────────────

fn round_trip(
    name: &str,
    session: &ProjectSession,
) -> (String, Result<ProjectSession, SessionError>) {
    let dir = std::env::temp_dir().join(format!("rs_cam_g_maxdepth_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("project.toml");
    session.save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let loaded = ProjectSession::load(&path);
    let _ = std::fs::remove_dir_all(&dir);
    (text, loaded)
}

#[test]
fn s_set_the_setting_goes_through_every_door() {
    let make = |setting| {
        plate_session(
            THICK_MM,
            white_oak(),
            drop_cutter(),
            StockSource::FromRemainingStock,
            setting,
        )
    };
    // Off writes no key.
    let (text, loaded) = round_trip("off", &make(MaxDepthOfCut::Off));
    assert!(
        !text.contains("max_depth_of_cut"),
        "the option off writes no key"
    );
    assert_eq!(
        loaded.expect("loads").toolpath_configs()[0]
            .dressups
            .max_depth_of_cut,
        MaxDepthOfCut::Off
    );
    // A stated value and auto go through the file.
    for setting in [MaxDepthOfCut::Stated(D_MM), MaxDepthOfCut::Auto] {
        let (text, loaded) = round_trip("on", &make(setting));
        assert!(
            text.contains("max_depth_of_cut"),
            "{setting:?} writes a key"
        );
        assert_eq!(
            loaded.expect("loads").toolpath_configs()[0]
                .dressups
                .max_depth_of_cut,
            setting
        );
    }
    // The JSON forms of the field setter (MCP `set_dressup_field`).
    let mut session = make(MaxDepthOfCut::Off);
    for (value, want) in [
        (serde_json::json!(1.5), MaxDepthOfCut::Stated(1.5)),
        (serde_json::json!("0.75"), MaxDepthOfCut::Stated(0.75)),
        (serde_json::json!("auto"), MaxDepthOfCut::Auto),
        (serde_json::json!("off"), MaxDepthOfCut::Off),
        (serde_json::json!(2), MaxDepthOfCut::Stated(2.0)),
        (serde_json::Value::Null, MaxDepthOfCut::Off),
    ] {
        set_field(&mut session, value.clone()).expect("the setter takes the value");
        assert_eq!(
            session.toolpath_configs()[0].dressups.max_depth_of_cut,
            want,
            "{value}"
        );
    }
    // A value outside the domain is refused at the setter, and the stored
    // value stays.
    for value in [serde_json::json!(-1.0), serde_json::json!(0.0)] {
        let err = set_field(&mut session, value.clone()).expect_err("refused");
        assert!(
            matches!(
                err,
                SessionError::OutOfDomain(DomainRefusal::Dressup {
                    field: "max_depth_of_cut",
                    ..
                })
            ),
            "{value}: {err:?}"
        );
        assert_eq!(
            session.toolpath_configs()[0].dressups.max_depth_of_cut,
            MaxDepthOfCut::Off
        );
    }
    assert!(set_field(&mut session, serde_json::json!("deep")).is_err());
    // The whole-block setter is the same door.
    let mut block: DressupConfig = session.toolpath_configs()[0].dressups.clone();
    block.max_depth_of_cut = MaxDepthOfCut::Stated(f64::INFINITY);
    assert!(matches!(
        session.apply(Command::SetDressupConfig(
            rs_cam_core::session::SetDressupConfigArgs {
                index: 0,
                dressups: Box::new(block),
            }
        )),
        Err(SessionError::OutOfDomain(DomainRefusal::Dressup { .. }))
    ));
    // The loader: a file with a value outside the domain is refused, the
    // way the loader refuses every value outside its domain (W6b).
    let (_, loaded) = round_trip("bad", &make(MaxDepthOfCut::Stated(-1.0)));
    assert!(
        matches!(
            loaded,
            Err(SessionError::OutOfDomain(DomainRefusal::Dressup { .. }))
        ),
        "{:?}",
        loaded.err()
    );
}

/// Item 1: a change of the field stales the result of the op (the setter
/// calls `invalidate_result_chain`).
#[test]
fn s_set_a_change_stales_the_result() {
    let mut session = plate_session(
        THIN_MM,
        white_oak(),
        drop_cutter(),
        StockSource::FromRemainingStock,
        MaxDepthOfCut::Off,
    );
    generate(&mut session);
    assert!(session.result_at(0).is_some());
    let effects = session
        .apply(Command::SetDressupField(SetDressupFieldArgs {
            index: 0,
            key: "max_depth_of_cut".to_owned(),
            value: serde_json::json!(D_MM),
        }))
        .expect("the setter takes the value");
    assert!(effects.stale.contains(&0), "the op is stale: {effects:?}");
    assert!(session.result_at(0).is_none(), "the result is dropped");
}

// ── S-TAIL ──────────────────────────────────────────────────────────────

#[test]
fn s_tail_the_finish_follows_the_extra_cuts_unchanged() {
    let (off, session) = off_then_on(THICK_MM, serde_json::json!(D_MM));
    let on = moves(&session);
    let k = tail_start(&on, &off).expect("the toolpath ends with the option-off toolpath");
    eprintln!(
        "S-TAIL: off {} moves, on {} moves, extra {} moves; {:?}",
        off.len(),
        on.len(),
        k,
        finding(&session)
    );
    assert!(k > 0, "the thick stock takes extra cuts");
    let extra = &on[..k];
    // The last extra-cut move is a retract.
    let last = extra.last().expect("extra moves");
    assert_eq!(last.move_type, MoveType::Rapid);
    assert_eq!(last.intent, MoveIntent::Retract);
    // The extra cuts are fed cuts over the finish.
    let finish_z = off
        .iter()
        .filter(|m| matches!(m.intent, MoveIntent::FinishingCut | MoveIntent::ClearingCut))
        .map(|m| m.target.z)
        .fold(f64::INFINITY, f64::min);
    let cuts: Vec<&Move> = extra
        .iter()
        .filter(|m| {
            m.move_type.is_cutting()
                && matches!(m.intent, MoveIntent::FinishingCut | MoveIntent::ClearingCut)
        })
        .collect();
    assert!(!cuts.is_empty(), "the extra moves hold cuts");
    for level in 1..=2_u32 {
        let z = finish_z + f64::from(level) * D_MM;
        assert!(
            cuts.iter().any(|m| (m.target.z - z).abs() < 1e-9),
            "a cut at level {level} (Z {z})"
        );
    }
    assert!(
        cuts.iter().all(|m| m.target.z > finish_z + D_MM - 1e-9),
        "every extra cut is at least d over the finish"
    );
    let Some(MaxDepthStepsFinding::Planned {
        depth_mm,
        source,
        runs,
        highest_level,
        ..
    }) = finding(&session)
    else {
        panic!("the stage records its plan");
    };
    assert_eq!(depth_mm, D_MM);
    assert_eq!(source, MaxDepthSource::Stated);
    assert!(runs > 0);
    assert_eq!(highest_level, 2, "5.75 mm at d = 2 gives two levels");
    assert!(diagnostic_ids(&session).contains(&ids::LOAD_MAX_DEPTH_STEPS.to_owned()));
}

#[test]
fn s_tail_on_thin_stock_the_toolpath_is_the_option_off_toolpath() {
    let (off, session) = off_then_on(THIN_MM, serde_json::json!(D_MM));
    let on = moves(&session);
    assert_eq!(on.len(), off.len());
    assert_eq!(tail_start(&on, &off), Some(0), "the same toolpath");
    assert!(matches!(
        finding(&session),
        Some(MaxDepthStepsFinding::Planned { runs: 0, .. })
    ));
}

// ── S-RULE ──────────────────────────────────────────────────────────────

fn lut(cutter: &dyn MillingCutter) -> RadialProfileLUT {
    rs_cam_core::tool::body::cut_table(cutter, LUT_SAMPLES)
}

/// Points along a straight move, at a quarter cell.
fn fine_points(a: P3, b: P3) -> Vec<P3> {
    let n = (((b - a).norm()) / (CELL_MM / 4.0)).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            P3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            )
        })
        .collect()
}

fn is_cut(m: &Move) -> bool {
    m.move_type.is_cutting()
        && matches!(m.intent, MoveIntent::FinishingCut | MoveIntent::ClearingCut)
}

/// The fed chains of a toolpath: maximal runs of consecutive cut moves, as
/// (first move index, end index).
fn chains(moves: &[Move]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, m) in moves.iter().enumerate() {
        match (is_cut(m), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            (true, Some(_)) | (false, None) => {}
        }
    }
    if let Some(s) = start {
        out.push((s, moves.len()));
    }
    out
}

/// The largest layer over the cutter surface at the cut points of the
/// chain `[s, e)`, on `stock`.
fn chain_layer(
    stock: &TriDexelStock,
    table: &RadialProfileLUT,
    moves: &[Move],
    s: usize,
    e: usize,
) -> f64 {
    let mut worst = 0.0_f64;
    for i in s..e {
        let Some(a) = i.checked_sub(1).map(|p| moves[p].target) else {
            continue;
        };
        let b = moves[i].target;
        assert!(
            matches!(moves[i].move_type, MoveType::Linear { .. }),
            "the plate fixture emits lines"
        );
        for p in fine_points(a, b) {
            worst = worst.max(stock.standing_layer_mm(p, table));
        }
    }
    worst
}

#[test]
fn s_rule_no_chain_meets_more_than_d_and_the_finish_alone_does() {
    let (off, mut session) = off_then_on(THICK_MM, serde_json::json!(D_MM));
    let on = moves(&session);
    simulate(&mut session);
    let id = session.toolpath_configs()[0].id;
    let prior: TriDexelStock = session
        .simulation_result()
        .expect("simulated")
        .prior_stocks
        .get(&id)
        .expect("the stock before the op")
        .as_ref()
        .clone();
    let tool = rs_cam_core::compute::cutter::build_cutter(&wanaka_tool()).expect("the tool builds");
    let table = lut(&tool);
    let eps = level_epsilon_mm(&prior);

    // The control: the finish alone, on the stock before the op.
    let control = chains(&off)
        .iter()
        .map(|&(s, e)| chain_layer(&prior, &table, &off, s, e))
        .fold(0.0, f64::max);
    assert!(
        control > D_MM + 1.0,
        "the finish alone meets more than d: {control} mm"
    );

    // The rule: before each chain, on the stock at that time.
    let mut stock = prior;
    let mut done = 0usize;
    let mut worst = 0.0_f64;
    let mut worst_at = (0usize, P3::origin());
    for (s, e) in chains(&on) {
        let mut tp = Toolpath::new();
        if let Some(p) = done.checked_sub(1) {
            tp.rapid_to(on[p].target);
        }
        tp.moves.extend(on[done..s].iter().cloned());
        stock.simulate_toolpath(&tp, &tool, StockCutDirection::FromTop);
        done = s;
        let layer = chain_layer(&stock, &table, &on, s, e);
        if layer > worst {
            worst = layer;
            worst_at = (s, on[s].target);
        }
    }
    eprintln!(
        "S-RULE: control {control:.4} mm, worst {worst:.6} mm at chain move {} {:?}, eps {eps:.2e}, chains {}",
        worst_at.0,
        worst_at.1,
        chains(&on).len()
    );
    assert!(
        worst <= D_MM + eps,
        "a chain meets {worst} mm > d = {D_MM} mm at move {} {:?}",
        worst_at.0,
        worst_at.1
    );
    assert!(
        worst > D_MM - 0.5,
        "the rule is tight somewhere: {worst} mm"
    );
}

// ── S-ZIGZAG ────────────────────────────────────────────────────────────

/// The stock top over the plate in S-ZIGZAG, mm.
const ZIGZAG_LEAVE_MM: f64 = 0.5;
/// The fall of the left half of the S-ZIGZAG plate (dZ / dX for X < 0).
const ZIGZAG_SLOPE: f64 = 0.5;

/// S-ZIGZAG (operator ruling 2026-12-09): a Scallop finish (discrete
/// rings) over a plate whose left half falls at `ZIGZAG_SLOPE`. The stock
/// top is `ZIGZAG_LEAVE_MM` over the plate top, so the layer is
/// `ZIGZAG_LEAVE_MM - ZIGZAG_SLOPE x X` for X < 0, over `d` where
/// `X < (ZIGZAG_LEAVE_MM - d) / ZIGZAG_SLOPE = -3 mm`. The rings cross that
/// strip as a band of parallel extra cuts, one ring step apart, all in the
/// ring direction. A run may go reversed, so the neighbour runs are a ring
/// step apart, under the link cap, and the link step joins them: the only
/// retract of the extra cuts is the last move.
#[test]
fn s_zigzag_a_band_of_parallel_extra_cuts_links_and_does_not_retract() {
    let mesh = height_field(HALF_MM, 0.5, |x, _| {
        if x < 0.0 {
            PLATE_Z_MM + ZIGZAG_SLOPE * x
        } else {
            PLATE_Z_MM
        }
    });
    let op = OperationConfig::Scallop(rs_cam_core::compute::operation_configs::ScallopConfig {
        feed_rate: Some(3657.0),
        plunge_rate: Some(240.0),
        spindle_rpm: Some(24_000),
        ..rs_cam_core::compute::operation_configs::ScallopConfig::default()
    });
    let mut session = session_on(
        mesh,
        ZIGZAG_LEAVE_MM,
        white_oak(),
        op,
        StockSource::FromRemainingStock,
        MaxDepthOfCut::Off,
    );
    generate(&mut session);
    let off = moves(&session);
    set_field(&mut session, serde_json::json!(D_MM)).expect("the setter takes the value");
    generate(&mut session);
    let on = moves(&session);
    let k = tail_start(&on, &off).expect("the toolpath ends with the option-off toolpath");
    let extra = &on[..k];
    let fed = chains(extra).len();
    let retracts = extra
        .iter()
        .filter(|m| m.move_type == MoveType::Rapid && m.intent == MoveIntent::Retract)
        .count();
    eprintln!(
        "S-ZIGZAG: {} extra moves, {fed} fed chains, {retracts} retracts; {:?}",
        extra.len(),
        finding(&session)
    );
    // One level and one area: the layer is at most
    // `ZIGZAG_LEAVE_MM + ZIGZAG_SLOPE x HALF_MM = 3.5 mm < 2 d`, and the
    // band is one strip.
    let Some(MaxDepthStepsFinding::Planned {
        runs,
        areas,
        highest_level,
        ..
    }) = finding(&session)
    else {
        panic!("the stage records its plan");
    };
    assert_eq!((areas, highest_level), (1, 1));
    assert!(
        runs >= 4,
        "the strip gives a band of extra cuts: {runs} runs"
    );
    assert_eq!(fed, runs, "each run is one fed chain");
    // Each run goes the other way from its neighbour, so each junction is
    // one ring step, under the link cap (task 4: the larger of the op's
    // `intra_pass_hookup_mm`, 3 mm, and the area join, 6 mm: the shaft
    // diameter of the tapered ball): the link step joins every junction,
    // and the only retract is the last extra move (S-TAIL). The cap is
    // the old cap (the area join), so the count stays 1.
    assert_eq!(
        retracts, 1,
        "{retracts} retracts for {runs} runs: the neighbour runs must link"
    );
}

// ── S-HOP and S-LIVE (task 4) ──────────────────────────────────────────

/// The Drop Cutter of the fixture with the stepover `stepover_mm` and the
/// link hookup dial `hookup_mm`.
fn drop_cutter_with(stepover_mm: f64, hookup_mm: f64) -> OperationConfig {
    let OperationConfig::DropCutter(cfg) = drop_cutter() else {
        unreachable!("drop_cutter is a Drop Cutter");
    };
    OperationConfig::DropCutter(DropCutterConfig {
        stepover: Some(stepover_mm),
        hookup_mm,
        ..cfg
    })
}

/// `op` on `mesh`, the stock top `leave_mm` over the plate top, the
/// simulation cell `cell_mm`, generated with the option off and then at
/// `D_MM`. Returns (off moves, on session).
fn off_then_on_over(
    mesh: rs_cam_core::mesh::TriangleMesh,
    leave_mm: f64,
    op: OperationConfig,
    cell_mm: f64,
) -> (Vec<Move>, ProjectSession) {
    let mut session = session_on(
        mesh,
        leave_mm,
        white_oak(),
        op,
        StockSource::FromRemainingStock,
        MaxDepthOfCut::Off,
    );
    let _ = session
        .apply(Command::SetSimulationResolution(
            rs_cam_core::session::SetSimulationResolutionArgs {
                resolution: SimulationResolution::Fixed(cell_mm),
            },
        ))
        .expect("the resolution is in its domain");
    generate(&mut session);
    let off = moves(&session);
    set_field(&mut session, serde_json::json!(D_MM)).expect("the setter takes the value");
    generate(&mut session);
    (off, session)
}

fn retract_count(extra: &[Move]) -> usize {
    extra
        .iter()
        .filter(|m| m.move_type == MoveType::Rapid && m.intent == MoveIntent::Retract)
        .count()
}

/// The landings of the links that are plunges: the move before a chain
/// start is an `EntryPlunge`, and the move before that is a fed link move
/// (not the rapid of a retract descent).
fn link_plunges(extra: &[Move]) -> usize {
    chains(extra)
        .iter()
        .filter(|&&(s, _)| {
            let (Some(landing), Some(before)) = (
                s.checked_sub(1).map(|i| &extra[i]),
                s.checked_sub(2).map(|i| &extra[i]),
            ) else {
                return false;
            };
            landing.intent == MoveIntent::EntryPlunge
                && before.move_type != MoveType::Rapid
                && before.intent == MoveIntent::Linking
        })
        .count()
}

/// The XY hops between consecutive fed chains of `extra`, mm.
fn chain_hops(extra: &[Move]) -> Vec<f64> {
    chains(extra)
        .windows(2)
        .map(|w| {
            let (a, b) = (extra[w[0].1 - 1].target, extra[w[1].0].target);
            (a.x - b.x).hypot(a.y - b.y)
        })
        .collect()
}

/// The largest layer over the cutter surface along the fed link moves
/// (`MoveIntent::Linking`) of the extra moves `on[..k]`, each read on the
/// stock as it is before that move (the way S-RULE reads a chain).
/// Returns (the traverse, the ride landing onto a chain start), mm.
fn link_layers(session: &mut ProjectSession, on: &[Move], k: usize) -> (f64, f64) {
    simulate(session);
    let id = session.toolpath_configs()[0].id;
    let mut stock: TriDexelStock = session
        .simulation_result()
        .expect("simulated")
        .prior_stocks
        .get(&id)
        .expect("the stock before the op")
        .as_ref()
        .clone();
    let tool = rs_cam_core::compute::cutter::build_cutter(&wanaka_tool()).expect("the tool builds");
    let table = lut(&tool);
    let (mut traverse, mut landing) = (0.0_f64, 0.0_f64);
    let mut done = 0usize;
    for i in 1..k {
        let m = &on[i];
        if m.move_type == MoveType::Rapid || m.intent != MoveIntent::Linking {
            continue;
        }
        assert!(
            matches!(m.move_type, MoveType::Linear { .. }),
            "a link move is a line"
        );
        let mut tp = Toolpath::new();
        if let Some(p) = done.checked_sub(1) {
            tp.rapid_to(on[p].target);
        }
        tp.moves.extend(on[done..i].iter().cloned());
        stock.simulate_toolpath(&tp, &tool, StockCutDirection::FromTop);
        done = i;
        let layer = fine_points(on[i - 1].target, m.target)
            .into_iter()
            .map(|p| stock.standing_layer_mm(p, &table))
            .fold(0.0, f64::max);
        if on.get(i + 1).is_some_and(is_cut) {
            landing = landing.max(layer);
        } else {
            traverse = traverse.max(layer);
        }
    }
    (traverse, landing)
}

/// The skim that a ride landing may take (G-LIVELINK part C): over it the
/// landing is an `EntryPlunge`. A copy of the private
/// `const FLUSH_EPS_MM: f64 = 0.15;` in `src/finish/surface_link.rs`
/// (beside `landing_at`); an integration test cannot reach it.
const FLUSH_EPS_MM: f64 = 0.15;

/// The stock top over the plate in S-HOP, mm.
const HOP_LEAVE_MM: f64 = 0.5;
/// The depth of the two troughs of S-HOP under the plate top, mm.
const HOP_TROUGH_MM: f64 = 2.0;
/// The troughs of S-HOP: `|X| >= HOP_TROUGH_IN`, out to the plate edge, mm.
const HOP_TROUGH_IN: f64 = 3.0;
/// The Drop Cutter stepover of S-HOP, mm.
const HOP_STEPOVER_MM: f64 = 0.5;
/// The link hookup dial of S-HOP, mm.
const HOP_HOOKUP_MM: f64 = 12.0;

/// S-HOP (task 4): the plate with two troughs, `HOP_TROUGH_MM` deep at
/// `|X| >= HOP_TROUGH_IN`. The stock top is `HOP_LEAVE_MM` over the plate
/// top, so the layer is 0.5 mm on the plate (under `d`) and 2.5 mm on a
/// trough floor: one level, in two areas. The ridge between the troughs is
/// `2 x HOP_TROUGH_IN = 6` mm wide, and a finish point is 2 mm under the
/// stock top only where the tip (radius 1) clears the wall, so the gap
/// between the areas is at least `6 + 2 x 1 = 8` mm: over the area join
/// (`Tool::diameter`, the 6 mm shaft of the tapered ball, plus the
/// stepover: 6.5 mm) and under the dial (`HOP_HOOKUP_MM`). The neighbour
/// runs of one area are one stepover apart.
///
/// The cap is the larger of the dial and the area join, so every hop of
/// the extra cuts is under the cap: the only retract is the last extra
/// move (S-TAIL). With the old cap (the area join) the hop between the
/// areas retracts too: 2 retracts. No link move cuts stock: the traverse
/// reads at most the level epsilon, a ride landing at most the flush skim.
#[test]
fn s_hop_two_areas_under_the_op_hookup_link_and_no_link_cuts_stock() {
    let mesh = height_field(HALF_MM, 0.5, |x, _| {
        if x.abs() >= HOP_TROUGH_IN {
            PLATE_Z_MM - HOP_TROUGH_MM
        } else {
            PLATE_Z_MM
        }
    });
    let (off, mut session) = off_then_on_over(
        mesh,
        HOP_LEAVE_MM,
        drop_cutter_with(HOP_STEPOVER_MM, HOP_HOOKUP_MM),
        CELL_MM,
    );
    let on = moves(&session);
    let k = tail_start(&on, &off).expect("the toolpath ends with the option-off toolpath");
    let extra = &on[..k];
    let Some(MaxDepthStepsFinding::Planned {
        runs,
        areas,
        highest_level,
        ..
    }) = finding(&session)
    else {
        panic!("the stage records its plan");
    };
    // The area join of the stage: the shaft diameter plus the stepover.
    let join = 6.0 + HOP_STEPOVER_MM;
    let hops = chain_hops(extra);
    let widest = hops.iter().copied().fold(0.0, f64::max);
    let retracts = retract_count(extra);
    eprintln!(
        "S-HOP: {runs} runs, {areas} areas, level {highest_level}, {} chains, \
         {retracts} retracts, {} link plunges, widest hop {widest:.3} mm",
        chains(extra).len(),
        link_plunges(extra)
    );
    assert_eq!((areas, highest_level), (2, 1));
    assert!(
        widest > join && widest < HOP_HOOKUP_MM,
        "the hop between the areas is over the join and under the dial: {widest} mm"
    );
    assert_eq!(chains(extra).len(), runs, "each run is one fed chain");
    assert_eq!(
        retracts, 1,
        "{retracts} retracts: the hop between the areas must be a link"
    );
    let (traverse, landing) = link_layers(&mut session, &on, k);
    let id = session.toolpath_configs()[0].id;
    let eps = level_epsilon_mm(
        session
            .simulation_result()
            .expect("simulated")
            .prior_stocks
            .get(&id)
            .expect("the stock before the op")
            .as_ref(),
    );
    eprintln!("S-HOP: link traverse {traverse:.6} mm, ride landing {landing:.6} mm, eps {eps:.2e}");
    assert!(traverse <= eps, "a link traverse cuts {traverse} mm");
    assert!(
        landing <= FLUSH_EPS_MM + eps,
        "a ride landing cuts {landing} mm"
    );
}

/// The stepover of S-LIVE, mm.
const LIVE_STEPOVER_MM: f64 = 0.1;
/// The layer over `d` on the S-LIVE plate, mm.
const LIVE_OVER_MM: f64 = 0.2;
/// The trench of S-LIVE: `|X| <= LIVE_TRENCH_MM`, `LIVE_TRENCH_DEPTH_MM`
/// under the plate.
const LIVE_TRENCH_MM: f64 = 1.5;
const LIVE_TRENCH_DEPTH_MM: f64 = 3.0;
/// The Drop Cutter `min_z` of S-LIVE under the plate top, mm.
const LIVE_MIN_Z_UNDER_MM: f64 = 0.1;
/// The simulation cell of S-LIVE, mm. See the bound in the S-LIVE doc.
const LIVE_CELL_MM: f64 = 0.05;

/// S-LIVE (task 4): the plate with a trench (`|X| <= LIVE_TRENCH_MM`,
/// `LIVE_TRENCH_DEPTH_MM` deep), the stock top `d + LIVE_OVER_MM` over the
/// plate, a Drop Cutter at the stepover `s = LIVE_STEPOVER_MM` with `min_z`
/// `LIVE_MIN_Z_UNDER_MM` under the plate top.
///
/// Why a trench: along one fed chain of the finish the layer `D` is
/// continuous, so a run that ends inside a chain ends where `D` falls to
/// `d`, and the extra cut there only touches the stock: no link entry
/// there can stand over the skim, on any read. A link entry stands in
/// stock only where the finish chain itself ends in thick stock. The
/// raster drops each point with the tip at or under `min_z`
/// (`raster_toolpath_from_grid`). The mesh samples at 0.25 mm, so the
/// trench wall runs from `|X| = 1.5` to `1.75`. The R1 tip falls 0.1 mm at
/// `u = sqrt(1 - 0.9^2) = 0.436` mm past the top corner, at
/// `|X| = 1.75 - 0.436 = 1.314`. So each row splits at the trench with a
/// gap of about 2.6 mm, over one cell diagonal: the finish retracts there. Each finish chain is a U
/// (two rows and the fed turn at the plate edge) whose two ends sit at the
/// trench edge, and each kept point has the tip at most 0.1 mm under the
/// plate: `D` is 2.2 to 2.3 mm, one level at `d`. The run ends of
/// neighbour chains are one stepover apart at the trench edge.
///
/// The landing rule (`landing_at`): a plunge when the stock over the entry
/// stands more than the flush skim (0.15 mm) over the cutter.
///
/// - On the stock before the op the entry has `D - d`, 0.2 to 0.3 mm, over
///   the tip: every link between neighbour runs lands as a plunge.
/// - On the live stock of the chain, the run before cut the ground beside
///   the entry. A point of the entry disk at `t` from the entry, away from
///   that run, is `s + t` from its centre line. It stands at
///   `min(c, A(s + t))` over the level, with `c = D - d` and
///   `A(r) = 1 - sqrt(1 - r^2)` the R1 tip; the cutter is `A(t)` over the
///   level there. The exact largest stand is
///   `c - A(sqrt(1 - (1 - c)^2) - s)`: 0.066 mm at `c = 0.2`, 0.089 mm at
///   `c = 0.3`. A point off the line of the two run ends is farther from
///   both, and its stand is not larger.
/// - The kernel reads the stock with an upward error
///   (`TriDexelStock::max_clearance_tip_z_for_profile`): it charges a cell
///   against the tool height at its nearest point, up to the half diagonal
///   `h = cell x sqrt(2) / 2` nearer than its centre. The bound is then
///   `max over t of min(c, A(s + t)) - A(max(0, t - h))`. On the 0.25 mm
///   cell of the other sentries (`h = 0.177`) it is 0.146 / 0.173 /
///   0.199 mm at `c` = 0.2 / 0.25 / 0.3: over the skim, so on that cell the
///   live read does not stop these plunges. On `LIVE_CELL_MM = 0.05`
///   (`h = 0.035`) it is 0.086 / 0.100 / 0.116 mm, under the skim: no link
///   lands as a plunge.
#[test]
fn s_live_a_link_over_cleared_ground_lands_without_a_plunge() {
    let trench = |x: f64, _y: f64| {
        if x.abs() <= LIVE_TRENCH_MM {
            PLATE_Z_MM - LIVE_TRENCH_DEPTH_MM
        } else {
            PLATE_Z_MM
        }
    };
    let OperationConfig::DropCutter(cfg) = drop_cutter_with(LIVE_STEPOVER_MM, 0.0) else {
        unreachable!("drop_cutter_with is a Drop Cutter");
    };
    let op = OperationConfig::DropCutter(DropCutterConfig {
        min_z: PLATE_Z_MM - LIVE_MIN_Z_UNDER_MM,
        ..cfg
    });
    let (off, mut session) = off_then_on_over(
        height_field(HALF_MM, 0.25, trench),
        D_MM + LIVE_OVER_MM,
        op,
        LIVE_CELL_MM,
    );
    let on = moves(&session);
    let k = tail_start(&on, &off).expect("the toolpath ends with the option-off toolpath");
    let extra = &on[..k];
    let Some(MaxDepthStepsFinding::Planned {
        runs,
        areas,
        highest_level,
        ..
    }) = finding(&session)
    else {
        panic!("the stage records its plan");
    };
    let retracts = retract_count(extra);
    let plunges = link_plunges(extra);
    // The links between neighbour runs: a fed link whose hop is at most
    // two stepovers (the next row, or the row after it).
    let (mut near_links, mut near_plunges) = (0_usize, 0_usize);
    let mut far = Vec::new();
    for w in chains(extra).windows(2) {
        let (end, entry) = (extra[w[0].1 - 1].target, extra[w[1].0].target);
        let hop = (end.x - entry.x).hypot(end.y - entry.y);
        let linked = extra[w[0].1..w[1].0]
            .iter()
            .all(|m| m.move_type != MoveType::Rapid);
        if !linked || hop > 2.0 * LIVE_STEPOVER_MM + 1e-6 {
            far.push((end, entry, linked));
            continue;
        }
        near_links += 1;
        if extra[w[1].0 - 1].intent == MoveIntent::EntryPlunge {
            near_plunges += 1;
        }
    }
    eprintln!("S-LIVE: the other junctions (end, entry, linked): {far:?}");
    eprintln!(
        "S-LIVE: {runs} runs, {areas} areas, level {highest_level}, {} chains, \
         {retracts} retracts, {plunges} link plunges, {near_links} neighbour links, \
         {near_plunges} neighbour plunges",
        chains(extra).len()
    );
    assert_eq!(highest_level, 1);
    assert!(areas >= 1, "the plan has an area");
    assert!(runs >= 4, "non-vacuity: a band of runs ({runs})");
    assert_eq!(chains(extra).len(), runs, "each run is one fed chain");
    // Each hop on one side of the trench is one stepover, under the cap;
    // only the hop across the trench (under the 6.1 mm cap, but the link
    // may lift over it) can retract, and the last move retracts (S-TAIL).
    assert!(
        retracts <= 2,
        "{retracts} retracts: the junctions beside the trench must link"
    );
    // Of the `runs - 1` junctions two are not between neighbour runs: the
    // hop across the trench, and on the far side the hop from the plate
    // edge end of a one-row run (a row with no fed turn after it) back to
    // the trench edge.
    assert!(
        near_links + 3 >= runs,
        "non-vacuity: {near_links} neighbour links for {runs} runs"
    );
    assert_eq!(
        near_plunges, 0,
        "a link over cleared ground lands without a plunge"
    );
    // The hop across the trench lands on ground that no run cut: a plunge
    // there is correct, and it is the only other link landing.
    assert!(
        plunges <= 1,
        "{plunges} link plunges: only the hop across the trench may plunge"
    );
    let (traverse, landing) = link_layers(&mut session, &on, k);
    let id = session.toolpath_configs()[0].id;
    let eps = level_epsilon_mm(
        session
            .simulation_result()
            .expect("simulated")
            .prior_stocks
            .get(&id)
            .expect("the stock before the op")
            .as_ref(),
    );
    eprintln!("S-LIVE: link traverse {traverse:.6} mm, ride landing {landing:.6} mm");
    assert!(traverse <= eps, "a link traverse cuts {traverse} mm");
    assert!(
        landing <= FLUSH_EPS_MM + eps,
        "a ride landing cuts {landing} mm"
    );
}

// ── S-GATE ──────────────────────────────────────────────────────────────

fn vendor_verdict(session: &ProjectSession) -> VendorDepthVerdict {
    let trace = session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone());
    session
        .build_tool_load_report(trace.as_deref())
        .per_toolpath
        .into_iter()
        .next()
        .expect("one verdict")
        .vendor_depth
}

#[test]
fn s_gate_the_vendor_depth_finding_off_and_auto() {
    let (_off, mut session) = off_then_on(THICK_MM, serde_json::json!("off"));
    simulate(&mut session);
    let off = vendor_verdict(&session);
    set_field(&mut session, serde_json::json!("auto")).expect("auto");
    generate(&mut session);
    simulate(&mut session);
    let auto = vendor_verdict(&session);
    eprintln!("S-GATE off: {off:?}");
    eprintln!("S-GATE auto: {auto:?}");
    eprintln!("S-GATE finding: {:?}", finding(&session));
    // Where the deepest sample of the Auto run is, and the moves before it.
    if let Some(trace) = session
        .simulation_result()
        .and_then(|s| s.cut_trace.clone())
    {
        let on = moves(&session);
        if let Some(s) = trace
            .samples
            .iter()
            .max_by(|a, b| a.axial_engagement_mm.total_cmp(&b.axial_engagement_mm))
        {
            let m = &on[s.move_index];
            eprintln!(
                "S-GATE deepest auto sample: move {} of {}, {:?} {:?} at {:?}, axial {} mm, layer {} mm",
                s.move_index,
                on.len(),
                m.move_type,
                m.intent,
                s.position,
                s.axial_engagement_mm,
                s.axial_layer_mm
            );
        }
    }
    let peak = |v: &VendorDepthVerdict| match v {
        VendorDepthVerdict::Exceeds { peak_mm, .. }
        | VendorDepthVerdict::Within { peak_mm, .. } => Some(*peak_mm),
        VendorDepthVerdict::ForceBudgetCut | VendorDepthVerdict::Unmodeled { .. } => None,
    };
    let (Some(peak_off), Some(peak_auto)) = (peak(&off), peak(&auto)) else {
        panic!("both runs measure a depth: {off:?} / {auto:?}");
    };
    assert!(
        matches!(off, VendorDepthVerdict::Exceeds { .. }),
        "the finish alone exceeds: {off:?}"
    );
    // The extra cuts do not deepen the deepest cut.
    assert!(
        peak_auto <= peak_off + 1e-6,
        "auto {peak_auto} mm against off {peak_off} mm"
    );
}

// ── S-WALK ──────────────────────────────────────────────────────────────

#[test]
fn s_walk_exactly_the_nine_finishing_rows_take_the_option() {
    let nine = [
        OperationType::DropCutter,
        OperationType::Pencil,
        OperationType::Scallop,
        OperationType::UnifiedFinish,
        OperationType::SteepShallow,
        OperationType::RampFinish,
        OperationType::SpiralFinish,
        OperationType::RadialFinish,
        OperationType::HorizontalFinish,
    ];
    for op in OperationType::ALL {
        assert_eq!(
            op.capabilities().transform.takes_max_depth_of_cut(),
            nine.contains(op),
            "{op:?}"
        );
        // The config door (the discrete Scallop override keeps it).
        let config = OperationConfig::new_default(*op);
        assert_eq!(
            config.capabilities().transform.takes_max_depth_of_cut(),
            nine.contains(op),
            "{op:?} config"
        );
    }
    let discrete = rs_cam_core::compute::operation_configs::ScallopConfig {
        continuous: false,
        ..rs_cam_core::compute::operation_configs::ScallopConfig::default()
    };
    assert!(
        OperationConfig::Scallop(discrete)
            .capabilities()
            .transform
            .takes_max_depth_of_cut()
    );
}

#[test]
fn s_walk_a_tenth_row_changes_no_move_and_warns() {
    use rs_cam_core::compute::operation_configs::WaterlineConfig;
    let op = OperationConfig::Waterline(WaterlineConfig {
        z_step: Some(1.0),
        feed_rate: Some(3657.0),
        plunge_rate: Some(240.0),
        spindle_rpm: Some(24_000),
        ..WaterlineConfig::default()
    });
    assert!(!op.capabilities().transform.takes_max_depth_of_cut());
    // A boss on the plate: the waterline needs a wall. The boss rises to
    // the stock top, so the waterline cuts the stock around it.
    let boss = height_field(HALF_MM, 0.5, |x, y| {
        if x.abs() <= HALF_MM / 2.0 && y.abs() <= HALF_MM / 2.0 {
            PLATE_Z_MM + THICK_MM
        } else {
            PLATE_Z_MM
        }
    });
    let mut session = session_on(
        boss,
        THICK_MM,
        white_oak(),
        op,
        StockSource::FromRemainingStock,
        MaxDepthOfCut::Off,
    );
    generate(&mut session);
    let off = moves(&session);
    assert!(!off.is_empty(), "non-vacuity: the waterline cuts");
    set_field(&mut session, serde_json::json!(D_MM)).expect("the setter takes the value");
    generate(&mut session);
    let on = moves(&session);
    assert_eq!(tail_start(&on, &off), Some(0), "no move changes");
    assert_eq!(on.len(), off.len());
    assert_eq!(finding(&session), Some(MaxDepthStepsFinding::NotTaken));
    assert!(diagnostic_ids(&session).contains(&ids::LOAD_MAX_DEPTH_NOT_TAKEN.to_owned()));
}

// ── S-FRESH ─────────────────────────────────────────────────────────────

#[test]
fn s_fresh_a_fresh_op_cuts_as_off_and_warns() {
    let mut session = plate_session(
        THICK_MM,
        white_oak(),
        drop_cutter(),
        StockSource::Fresh,
        MaxDepthOfCut::Off,
    );
    generate(&mut session);
    let off = moves(&session);
    set_field(&mut session, serde_json::json!(D_MM)).expect("the setter takes the value");
    generate(&mut session);
    let on = moves(&session);
    assert_eq!(on.len(), off.len());
    assert_eq!(tail_start(&on, &off), Some(0), "the same toolpath");
    assert_eq!(finding(&session), Some(MaxDepthStepsFinding::NoPriorStock));
    assert!(diagnostic_ids(&session).contains(&ids::LOAD_MAX_DEPTH_NO_PRIOR_STOCK.to_owned()));
}

// ── S-AUTO ──────────────────────────────────────────────────────────────

#[test]
fn s_auto_takes_the_vendor_row_depth() {
    let (_off, session) = off_then_on(THICK_MM, serde_json::json!("auto"));
    // The row through the same door as the vendor depth gate.
    let tool = wanaka_tool();
    let row = rs_cam_core::tool_load::chip_envelope_row(&white_oak(), &tool, &drop_cutter(), 0.0)
        .expect("white oak and the tapered ball have a row");
    let cutter = rs_cam_core::compute::cutter::build_cutter(&tool).expect("the tool builds");
    let want = rs_cam_core::feeds::cutter_constraints::vendor_ap_ceiling_mm(&row, &cutter)
        .expect("the row prints a depth");
    let Some(MaxDepthStepsFinding::Planned {
        depth_mm,
        source,
        runs,
        ..
    }) = finding(&session)
    else {
        panic!("auto plans: {:?}", finding(&session));
    };
    eprintln!("S-AUTO: depth {depth_mm} mm, row {source:?}, runs {runs}");
    assert_eq!(depth_mm.to_bits(), want.to_bits(), "the row depth");
    // C1: the session read gives the depth that the stage used.
    let state = session.max_depth_of_cut_state(0).expect("the op");
    assert_eq!(state.resolved(), Some(Ok((depth_mm, source.clone()))));
    assert_eq!(state.warning(), None);
    assert_eq!(
        source,
        MaxDepthSource::Auto {
            row: row.observation_id
        }
    );
    assert!(runs > 0, "non-vacuity: auto plans extra cuts");
}

#[test]
fn s_auto_with_no_row_warns_and_cuts_as_off() {
    let custom = Material::Custom {
        name: "no row".to_owned(),
        feed_scale_factor: 1.0,
    };
    assert!(
        rs_cam_core::tool_load::chip_envelope_row(&custom, &wanaka_tool(), &drop_cutter(), 0.0)
            .is_none(),
        "a custom material has no row"
    );
    let mut session = plate_session(
        THICK_MM,
        custom,
        drop_cutter(),
        StockSource::FromRemainingStock,
        MaxDepthOfCut::Off,
    );
    generate(&mut session);
    let off = moves(&session);
    set_field(&mut session, serde_json::json!("auto")).expect("auto");
    generate(&mut session);
    let on = moves(&session);
    assert_eq!(tail_start(&on, &off), Some(0));
    assert_eq!(on.len(), off.len());
    assert!(
        matches!(
            finding(&session),
            Some(MaxDepthStepsFinding::NoVendorDepth { .. })
        ),
        "{:?}",
        finding(&session)
    );
    assert!(diagnostic_ids(&session).contains(&ids::LOAD_MAX_DEPTH_NO_VENDOR_DEPTH.to_owned()));
}
