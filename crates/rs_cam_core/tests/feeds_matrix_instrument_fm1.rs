//! FM1 — the feeds matrix instrument.
//!
//! Programme: feeds matrix 2026-09-23, Phase 1
//! (`planning/feeds_matrix_2026-09-23/PLAN.md` §4 and §6).
//!
//! This file is an instrument, not a sentry. It walks every cell of the
//! matrix and RECORDS what the product doors already answer:
//!
//! - rows: `ToolType::ALL` at two diameters each;
//! - columns: `OperationType::ALL`;
//! - depth: the four wood material families.
//!
//! Per cell it calls `suggest_params`, the diagnostic adapters on the
//! suggested recipe, and `force_budget::rigidity_depth_cap`. A second table
//! generates and simulates a small subset of cells and reads the
//! post-simulation load verdicts.
//!
//! The instrument adds no arithmetic, no threshold and no verdict.
//!
//! # The golden gate (2026-09-30)
//!
//! The committed CSVs are the golden files. Each test compares the walk
//! with its file and fails on any cell that differs. The failure prints one
//! line per cell: operation, tool, diameter, material, column, and
//! `committed -> now`. Every column is compared as the text the CSV
//! prints (4 decimals on a number), with no extra tolerance.
//!
//! - `the_feeds_matrix_is_the_committed_csv_fm1`: the 1000 pre-simulation
//!   cells, `matrix_2026-09-23.csv`. The walk takes under a second. It runs
//!   in every run of this binary.
//! - `the_sim_subset_is_the_committed_csv_fm1`: the simulation subset,
//!   `matrix_2026-09-23_sim.csv` (about 150 s in a test build). It runs
//!   with the `heavy-tests` feature (the core full gate), else it is
//!   ignored. The subset has no wall-clock column and no wall-clock budget:
//!   [`sim_left_out`] names the cells it does not simulate.
//!
//! A feeds change re-blesses the files in the same commit, and its commit
//! message names the moved cells. Re-bless (both tests write, then fail on
//! purpose; read the diff, then re-run without the variable):
//!
//! ```text
//! RS_CAM_UPDATE_FEEDS_MATRIX=1 scripts/cargo_lane.sh test -p rs_cam_core -q --features heavy-tests --test feeds_matrix_instrument_fm1
//! ```
//!
//! The simulation test also rewrites `MATRIX_SUMMARY.md`. The summary is
//! not compared: it prints the wall-clock of the subset.
//!
//! Outputs, under `tests/fixtures/feeds_matrix_2026-09-23/`:
//! `matrix_2026-09-23.csv`, `matrix_2026-09-23_sim.csv`, `MATRIX_SUMMARY.md`.
//! W14a (F155) copied them there from `planning/feeds_matrix_2026-09-23/`,
//! which now holds the programme record only: a gate reads no
//! `planning/` file.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "test code: a panic is how a test reports a failure; the test prints its measurements for the reader"
)]

mod common;

use rs_cam_core::compute::tool_config::ToolFact;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use common::meshes::height_field;
use common::session::{
    mesh_model, pinned_heights, polygon_model, single_op_session_with, square_polygon, stock_under,
};

use rs_cam_core::compute::StockConfig;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType};
use rs_cam_core::compute::tool_config::{ToolConfig, ToolId, ToolType};
use rs_cam_core::diagnostics::Diagnostic;
use rs_cam_core::diagnostics::adapters::from_feeds::{
    diagnostic_from_suggest_warning, diagnostics_from_feeds_result,
    heuristic_hints_from_recommendation,
};
use rs_cam_core::diagnostics::adapters::from_static_checks::diagnostics_from_static_checks;
use rs_cam_core::feeds::plunge::resolve_plunge;
use rs_cam_core::feeds::suggest::{
    NoProject, StockContext, SuggestContext, SuggestWarning, SuggestedParams,
};
use rs_cam_core::feeds::vendor_lookup::vbit_key_text;
use rs_cam_core::feeds::vendor_lut::{MaterialFamily, VendorObservation};
use rs_cam_core::feeds::{EMBEDDED_LUT, FeedsSupport, PlungeBasis, SpindleStrategy};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::machine::MachineProfile;
use rs_cam_core::material::{Material, PlywoodGrade, SheetGoodKind, WoodSpecies};
use rs_cam_core::session::SimulationOptions;
use rs_cam_core::tool_load::cut_force::CutForceReading;
use rs_cam_core::tool_load::{
    ChiploadVerdict, DeflectionVerdict, DepthVerdict, PowerVerdict, ToolpathLoadVerdict,
};

/// The date in every output name. Fixed, so a rerun on another day does
/// not fork the files.
const DATE: &str = "2026-09-23";

/// The golden folder of the programme, relative to the repository root.
const OUT_DIR: &str = "crates/rs_cam_core/tests/fixtures/feeds_matrix_2026-09-23";

/// The re-bless command, printed into the summary and the failure text.
const RUN_COMMAND: &str = "RS_CAM_UPDATE_FEEDS_MATRIX=1 scripts/cargo_lane.sh test -p \
                           rs_cam_core -q --features heavy-tests --test \
                           feeds_matrix_instrument_fm1";

/// The variable that rewrites the golden files.
const UPDATE_VAR: &str = "RS_CAM_UPDATE_FEEDS_MATRIX";

/// The columns that name a matrix cell, in the order of the diff line.
const MATRIX_KEY: &[&str] = &["operation", "tool_type", "diameter_mm", "material"];

/// The columns that name a simulation cell.
const SIM_KEY: &[&str] = &["operation", "tool_type", "diameter_mm", "material"];

/// Flute count for every tool. The V-bit LUT rows are mixed: the 13
/// single-flute rows are 15°-45° and 120° engraving and V-groove cutters;
/// the 60° rows (the angle `tool_of` sets) are two-flute.
const FLUTES: u32 = 2;

/// The common diameter of the simulation subset. It is the one diameter at
/// which every milling family except the V-bit has a wood row.
const SIM_DIAMETER: f64 = 6.0;

// ── Cell definition ─────────────────────────────────────────────────────

/// The four wood material families of the matrix, one material each.
fn wood_materials() -> [(&'static str, Material); 4] {
    [
        (
            "softwood",
            Material::SolidWood {
                species: WoodSpecies::GenericSoftwood,
            },
        ),
        (
            "hardwood",
            Material::SolidWood {
                species: WoodSpecies::GenericHardwood,
            },
        ),
        (
            "mdf",
            Material::SheetGood {
                kind: SheetGoodKind::Mdf,
            },
        ),
        (
            "plywood_hardwood",
            Material::Plywood {
                grade: PlywoodGrade::BalticBirch,
            },
        ),
    ]
}

/// The LUT material families that the four materials above resolve to.
/// Used only to filter the printed diameter table.
fn is_wood_family(f: MaterialFamily) -> bool {
    matches!(
        f,
        MaterialFamily::Softwood
            | MaterialFamily::Hardwood
            | MaterialFamily::Mdf
            | MaterialFamily::PlywoodHardwood
    )
}

/// The two diameters walked per tool type: `[small, common]`. The choice
/// and its reason per type are in [`diameter_reason`].
fn diameters(kind: ToolType) -> [f64; 2] {
    match kind {
        ToolType::EndMill | ToolType::BallNose | ToolType::BullNose | ToolType::TaperedBallNose => {
            [3.175, 6.0]
        }
        ToolType::VBit => [6.35, 12.7],
    }
}

fn diameter_reason(kind: ToolType) -> &'static str {
    match kind {
        ToolType::EndMill => {
            "flat_end wood rows carry 3.175 (16 rows) and 6.0 (8 rows); 6.0 is shared with the other families"
        }
        ToolType::BallNose => "ball_nose wood rows carry 3.175 (4 rows) and 6.0 (4 rows)",
        ToolType::BullNose => {
            "bull_nose wood rows carry only 6.0 (3 rows); 3.175 has NO bull_nose row and is the small size of the other families"
        }
        ToolType::VBit => {
            "chamfer_vbit 60° rows (the angle the tool uses) carry 6.35 and 12.7 (Whiteside 1540 / 1550)"
        }
        ToolType::TaperedBallNose => {
            "tapered_ball_nose wood rows carry 3.175 (4 rows) and 6.0 (4 rows) as the tip diameter"
        }
    }
}

/// The tool builder of the retired `chipload_thinning_magnitude_survey.rs`, copied.
fn tool_of(kind: ToolType, diameter: f64, flutes: u32) -> ToolConfig {
    let mut t = ToolConfig::test_default(ToolId::from_raw(1), kind);
    t.diameter = diameter;
    t.set_flute_count(ToolFact::Stated(flutes));
    t.set_cutting_length(ToolFact::Stated((diameter * 3.0).max(12.0)));
    t.set_shank_diameter(ToolFact::Stated(diameter.max(3.0)));
    t.shaft_diameter = diameter.max(3.0);
    t.set_stickout(ToolFact::Stated(t.cutting_length_planning_mm() + 8.0));
    if matches!(kind, ToolType::BullNose) {
        t.corner_radius = diameter * 0.15;
        t.corner_radius_mm = diameter * 0.15;
    }
    if matches!(kind, ToolType::TaperedBallNose) {
        // The shank must be larger than the tip: `tool/tapered_ball.rs`
        // panics when it is not.
        t.set_taper_half_angle(ToolFact::Stated(7.0));
        t.set_shank_diameter(ToolFact::Stated((diameter + 3.0).max(6.0)));
        t.shaft_diameter = t.shank_diameter_planning_mm();
    }
    if matches!(kind, ToolType::VBit) {
        t.included_angle = 60.0;
    }
    t
}

fn stock_ctx() -> StockContext {
    StockContext {
        stock_top_z: 0.0,
        stock_bottom_z: -18.0,
        stock_z: Some(18.0),
        stock_padding: 2.0,
    }
}

fn suggest(
    op: OperationType,
    tool: &ToolConfig,
    machine: &MachineProfile,
    material: &Material,
    stock: &StockContext,
) -> Result<SuggestedParams, rs_cam_core::feeds::FeedsError> {
    let operation = add_time_op(op, stock, tool, machine, material);
    let dressups = rs_cam_core::compute::config::DressupConfig::for_op(op);
    rs_cam_core::feeds::suggest::suggest_for_operation(
        rs_cam_core::feeds::suggest::SuggestForOperationInput {
            operation: &operation,
            tool,
            machine,
            material,
            lut: &EMBEDDED_LUT,
            spindle_strategy: SpindleStrategy::default(),
            context: SuggestContext::no_project(NoProject {
                dressups: Some(&dressups),
                ..NoProject::NONE
            }),
        },
    )
}

/// S11 (operator ruling 2026-10-23) removed the underived values of an
/// add: the Pocket and Adaptive 2D floor of a part of the stock, the raw
/// Zigzag and Bore floor, the drawing depths and the raw feeds. Suggest
/// reads the depth of the op (the depth snap, the V-Carve axial hint), so
/// the matrix fixture states the op that an add door gave before S11:
/// `default_operation`, then those values. The RPM stays unset, as it was.
///
/// P10 (operator ruling D8): the add door writes the geometry rule values of
/// the cell's tool (`default_operation_for_tool`), so the cell reads the
/// tool-derived stepover, depth, peck and Z step.
fn add_time_op(
    op: OperationType,
    stock: &StockContext,
    tool: &ToolConfig,
    machine: &MachineProfile,
    material: &Material,
) -> OperationConfig {
    use rs_cam_core::compute::floor::Floor;
    let (mut operation, _) = rs_cam_core::feeds::suggest::default_operation_for_tool(
        op,
        stock,
        rs_cam_core::compute::geometry_default::RuleContext {
            tool,
            material,
            machine,
        },
    );
    let z = stock.stock_z.expect("the matrix stock has a thickness");
    match &mut operation {
        OperationConfig::Pocket(c) => c.floor = Floor::top((z * 0.5).min(5.0)),
        OperationConfig::Adaptive(c) => c.floor = Floor::top(z * 0.5),
        OperationConfig::Face(_)
        | OperationConfig::Profile(_)
        | OperationConfig::VCarve(_)
        | OperationConfig::Inlay(_)
        | OperationConfig::InlayPlug(_)
        | OperationConfig::Zigzag(_)
        | OperationConfig::Trace(_)
        | OperationConfig::Drill(_)
        | OperationConfig::Bore(_)
        | OperationConfig::Chamfer(_)
        | OperationConfig::DropCutter(_)
        | OperationConfig::Adaptive3d(_)
        | OperationConfig::Waterline(_)
        | OperationConfig::Pencil(_)
        | OperationConfig::Scallop(_)
        | OperationConfig::UnifiedFinish(_)
        | OperationConfig::SteepShallow(_)
        | OperationConfig::RampFinish(_)
        | OperationConfig::SpiralFinish(_)
        | OperationConfig::RadialFinish(_)
        | OperationConfig::HorizontalFinish(_)
        | OperationConfig::ProjectCurve(_)
        | OperationConfig::AlignmentPinDrill(_) => {}
    }
    rs_cam_core::compute::fixture_values::fill_unset(&mut operation);
    operation.set_spindle_rpm(None);
    operation
}

/// The three K2b columns of a cell (feeds contract P5): the limit that
/// lowers the proposal below the operator's point (empty when none does),
/// and the proposal's depth and width.
fn envelope_columns(
    op: OperationType,
    tool: &ToolConfig,
    machine: &MachineProfile,
    material: &Material,
    stock: &StockContext,
) -> [String; 3] {
    let operation = add_time_op(op, stock, tool, machine, material);
    match rs_cam_core::feeds::envelope::SafeEnvelope::for_cut(
        rs_cam_core::feeds::envelope::EnvelopeInput {
            operation: &operation,
            tool,
            machine,
            material,
            lut: &EMBEDDED_LUT,
            spindle_strategy: SpindleStrategy::default(),
            context: SuggestContext::no_project(NoProject::NONE),
            modulation: rs_cam_core::dressup::feed_modulation::RunModulation::Off,
        },
    ) {
        Ok(env) => {
            let p = env.proposal.get();
            [
                env.proposal_binding
                    .map(|k| format!("{k:?}"))
                    .unwrap_or_default(),
                num(p.ap_mm()),
                num(Some(p.ae_mm)),
            ]
        }
        Err(e) => [format!("refused: {e}"), String::new(), String::new()],
    }
}

// ── CSV helpers (formatting only) ───────────────────────────────────────

/// Quote a field when it holds a comma, a quote or a line break.
fn q(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// A number with 4 decimals; an absent value is an empty field, not zero.
fn num(v: Option<f64>) -> String {
    v.map_or_else(String::new, |x| format!("{x:.4}"))
}

/// The variant name of a `Debug` string: the text before the first space,
/// brace or parenthesis.
fn variant(debug: &str) -> String {
    debug
        .split([' ', '{', '('])
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn row(fields: &[String]) -> String {
    fields.iter().map(|f| q(f)).collect::<Vec<_>>().join(",")
}

/// The six G10 entry columns of a cell (`G10_PLAN.md` §3 A9): the plunge
/// basis name, its rule id or refusal, the term that sets the shipped
/// plunge, the ramp feed that ships, the arm of the funnel's `RampFeed`
/// record, and the entry-note headlines (a caution note prints "⚠").
fn entry_columns(s: &SuggestedParams) -> [String; 6] {
    let r = &s.feeds_result;
    let rule = match &r.plunge {
        PlungeBasis::Claimed { claim, .. } => claim.rule.id.to_owned(),
        PlungeBasis::MaterialBase { reason, .. } => reason.short(),
        PlungeBasis::DrillCycle { .. } => String::new(),
    };
    let binding = resolve_plunge(
        &r.plunge,
        s.operation.feed_rate().expect("S11: the fixture sets it"),
        s.operation.spindle_rpm().map_or(r.rpm, f64::from),
    )
    .map_or_else(String::new, |p| format!("{:?}", p.binding));
    let record = s.warnings.iter().find_map(|w| match w {
        SuggestWarning::RampFeed { record, notes, .. } => Some((record, notes)),
        SuggestWarning::PlungeClampedToFeed { .. }
        | SuggestWarning::PlungeEntryUnstableAtDpp { .. }
        | SuggestWarning::StrategyRecommendedNotApplied { .. }
        | SuggestWarning::FeedRescaledToFinalGeometry { .. }
        | SuggestWarning::FeedClampedToChiploadFloor { .. }
        | SuggestWarning::PowerRecheckedAfterRescale { .. }
        | SuggestWarning::CutGeometryFieldNotHeld { .. }
        | SuggestWarning::RpmLoweredForFeedCeiling { .. }
        | SuggestWarning::UnsourcedRowsAccepted { .. }
        | SuggestWarning::ComputedWidthAssumptions
        | SuggestWarning::OutsideEnvelope { .. }
        | SuggestWarning::PlungeReDerived { .. } => None,
    });
    let arm = record.map_or_else(String::new, |(record, _)| record.arm_name().to_owned());
    let notes = record.map_or_else(String::new, |(_, notes)| {
        notes
            .as_slice()
            .iter()
            .map(|n| {
                if n.caution {
                    format!("⚠ {}", n.headline)
                } else {
                    n.headline.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" | ")
    });
    [
        r.plunge.name().to_owned(),
        rule,
        binding,
        num(s.operation.ramp_feed_rate()),
        arm,
        notes,
    ]
}

// ── Pre-simulation matrix ───────────────────────────────────────────────

/// One recorded cell of the pre-simulation matrix.
struct Cell {
    kind: ToolType,
    op: OperationType,
    support_arm: String,
    diagnostic_ids: Vec<String>,
    feeds_warnings: Vec<String>,
    suggest_warnings: Vec<String>,
}

const MATRIX_HEADER: &[&str] = &[
    "tool_type",
    "diameter_mm",
    "flutes",
    "operation",
    "material",
    "status",
    "refusal_text",
    "rpm",
    "feed_mm_min",
    "plunge_mm_min",
    "stepover_mm",
    "depth_per_pass_mm",
    "r_axial_depth_mm",
    "r_radial_width_mm",
    "r_chip_load_mm",
    "force_n",
    "power_kw",
    "chipload_bounds_min_mm",
    "chipload_bounds_max_mm",
    "chipload_point_mm",
    "support_arm",
    "support_detail",
    "lut_observation_id",
    "lut_row_pass_role",
    "lut_is_extrapolated",
    "lut_evidence_grade",
    "lut_row_kind",
    "lut_source_id",
    "lut_key",
    "diameter_ratio_raw",
    "claim_form",
    "claim_scale",
    "claim_range",
    "claim_residual",
    "hardness_ratio_raw",
    "hardness_scale",
    "hardness_basis",
    "family_basis",
    "family_home",
    "drill_basis",
    "drill_scale",
    // P16 item 8: the vendor band (`LookupResult::band`). The rule that
    // picked the shipped row, the score winner and why it is not a member,
    // and the members as `id:chip` (lowest first).
    "band_rule",
    "band_score_winner",
    "band_members",
    "chipload_source",
    "vendor_source",
    "diagnostic_ids",
    "diagnostic_severities",
    "feeds_warnings",
    "suggest_warnings",
    "cap_family",
    "cap_role",
    "cap_factor",
    "cap_mm",
    "force_line",
    "chip_regime",
    "plunge_basis",
    "plunge_rule",
    "plunge_binding",
    "ramp_feed_mm_min",
    "ramp_arm",
    "entry_notes",
    // K2b (feeds contract P5): the safe envelope of the cell's op.
    "binding_limit",
    "proposal_ap_mm",
    "proposal_ae_mm",
];

/// P16 item 8: the three band columns of a matched row.
fn band_columns(m: &rs_cam_core::feeds::vendor_lookup::LookupResult) -> [String; 3] {
    let band = &m.band;
    let winner = match band.winner_outside {
        Some(e) => format!("{} ({})", band.score_winner.id(), e.name()),
        None => band.score_winner.id().to_owned(),
    };
    let members: Vec<String> = band
        .members
        .iter()
        .map(|mb| format!("{}:{:.4}", mb.row.id(), mb.chip_mid_mm))
        .collect();
    [band.rule.name().to_owned(), winner, members.join(";")]
}

fn support_columns(s: &FeedsSupport) -> (String, String) {
    match s {
        FeedsSupport::VendorBacked => ("VendorBacked".to_owned(), String::new()),
        FeedsSupport::Extrapolated { claim } => {
            let (headline, detail) = claim.card_text();
            ("Extrapolated".to_owned(), format!("{headline}; {detail}"))
        }
        FeedsSupport::FamilyTransferred { .. } => {
            let (headline, detail) = s.card_text();
            (
                "FamilyTransferred".to_owned(),
                format!("{headline}; {detail}"),
            )
        }
        FeedsSupport::DrillTransferred { .. } => {
            let (headline, detail) = s.card_text();
            (
                "DrillTransferred".to_owned(),
                format!("{headline}; {detail}"),
            )
        }
        FeedsSupport::FormulaOnly { source } => ("FormulaOnly".to_owned(), (*source).to_owned()),
        FeedsSupport::Refuse { reason } => ("Refuse".to_owned(), reason.to_string()),
    }
}

/// The `lut_key` column (ruling B4, 2026-09-25): the matched row's
/// lookup key, in words, from `vendor_lookup::vbit_key_text`. Empty on a
/// non-V-bit row; on a V-bit row it names the printed cutting diameter,
/// or the printed included angle when the chart prints no diameter.
fn lut_key_column(
    tool_family: rs_cam_core::feeds::vendor_lut::ToolFamily,
    m: &rs_cam_core::feeds::vendor_lookup::LookupResult,
) -> String {
    vbit_key_text(tool_family, m).unwrap_or_default()
}

/// The five G1 claim columns of a matched row (extrapolation P1 step 3):
/// the raw diameter ratio, the form (A, B, C, or the basis name when there
/// is no claim), the scale, the range in mm, and the residual.
fn claim_columns(m: &rs_cam_core::feeds::vendor_lookup::LookupResult) -> [String; 5] {
    use rs_cam_core::feeds::extrapolation::ClaimResidual;
    let ratio = num(Some(m.chipload_diameter_ratio_raw));
    match m.size_basis.claim() {
        Some(c) => [
            ratio,
            c.form.name().to_owned(),
            num(Some(c.scale)),
            format!("{:.4}-{:.4}", c.range_mm.start(), c.range_mm.end()),
            match &c.residual {
                ClaimResidual::Bracket { lo_value, hi_value } => {
                    format!("bracket {lo_value:.4}-{hi_value:.4}")
                }
                ClaimResidual::FitRms { fraction } => format!("rms {fraction:.4}"),
                ClaimResidual::VendorSpread { lo, hi, family, .. } => {
                    format!("spread x{lo:.2}-{hi:.2} ({family:?})")
                }
            },
        ],
        None => [
            ratio,
            m.size_basis.name().to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ],
    }
}

/// The three G2 hardness columns of a matched row (extrapolation P2 step
/// 4): the raw hardness ratio, the applied hardness scale, and the basis
/// name (`Unscaled`, `CompositeBoard`, `Law` or `Capped`). A capped row
/// keeps its raw ratio, so the two numbers differ from the law there.
fn hardness_columns(m: &rs_cam_core::feeds::vendor_lookup::LookupResult) -> [String; 3] {
    [
        num(Some(m.chipload_hardness_ratio_raw)),
        num(Some(m.chipload_hardness_scale)),
        m.hardness_basis.name().to_owned(),
    ]
}

/// The two G3 family columns of a matched row (A3): the basis name
/// (`Printed` or `Transferred`) and the home (family/role) of a
/// transferred row, empty for a printed row.
fn family_columns(m: &rs_cam_core::feeds::vendor_lookup::LookupResult) -> [String; 2] {
    [
        m.family_basis.name().to_owned(),
        m.family_basis
            .claim()
            .map(|c| format!("{:?}/{:?}", c.home.0, c.home.1))
            .unwrap_or_default(),
    ]
}

/// The two G6 drill columns of a matched row (ruling B5): the basis name
/// (`Printed` or `Transferred`) and the scale on the row's chip (1 / Z for
/// a claim, empty for a printed row).
fn drill_columns(m: &rs_cam_core::feeds::vendor_lookup::LookupResult) -> [String; 2] {
    [
        m.drill_basis.name().to_owned(),
        m.drill_basis
            .claim()
            .map(|c| num(Some(c.scale)))
            .unwrap_or_default(),
    ]
}

/// The diagnostics every pre-simulation door raises on the suggested recipe.
fn recipe_diagnostics(s: &SuggestedParams, tool: &ToolConfig) -> Vec<Diagnostic> {
    let tp = ToolpathId::from_raw(0);
    let r = &s.feeds_result;
    let mut out = diagnostics_from_static_checks(tp, &s.operation, tool, None);
    out.extend(diagnostics_from_feeds_result(tp, r));
    out.extend(heuristic_hints_from_recommendation(
        tp,
        s.operation.feed_rate().expect("S11: the fixture sets it"),
        s.operation.stepover(),
        s.operation.depth_per_pass(),
        r,
    ));
    // Ruling R4: the Suggest records that carry a rule id
    // (`project.outside_envelope`) are diagnostics too.
    out.extend(
        s.warnings
            .iter()
            .filter_map(|w| diagnostic_from_suggest_warning(tp, w)),
    );
    out
}

/// The cap the one producer gives this cell. Feeds matrix R2
/// (2026-09-23): a one-sided finishing cut prints empty cap columns (no
/// cap); P29-5 (ruling R3): a slot finish prints the force-budget cap.
fn cap_columns(
    machine: &MachineProfile,
    op: &OperationConfig,
    tool: &ToolConfig,
    material: &Material,
) -> [String; 4] {
    // P13c (O1): `cap_factor` is the force budget (N) of the cap (every
    // roughing family since P29-4; a slot or a groove under every role
    // since P29-5); `cap_mm` is the cap. The cap is solved at the op's
    // stated width and chip (`force_budget::cap_cut_of_operation`),
    // through the one producer, for the depth limit of the op's body cut.
    let (family, role) = op.feeds_style();
    let cutter = rs_cam_core::compute::cutter::build_cutter(tool).unwrap();
    let (ae, fz) =
        rs_cam_core::feeds::force_budget::cap_cut_of_operation(op, tool, material, machine)
            .unwrap_or((0.0, 0.0));
    let cap = rs_cam_core::feeds::force_budget::rigidity_depth_cap(
        machine,
        op.cuts(&rs_cam_core::feeds::entry_rule::ConfiguredEntry::registry_default(op))
            .body_facts(),
        &cutter,
        material,
        ae,
        fz,
    );
    use rs_cam_core::feeds::force_budget::RigidityCapOutcome;
    use rs_cam_core::machine::RigidityDepthCap;
    let (factor, mm) = match cap {
        Some(RigidityCapOutcome::Cap(c)) => (
            Some(match c {
                RigidityDepthCap::ForceBudget { budget_n, .. } => budget_n,
            }),
            Some(c.cap_mm()),
        ),
        Some(RigidityCapOutcome::NoLimitBelowFlute | RigidityCapOutcome::Unmodelled(_)) | None => {
            (None, None)
        }
    };
    [
        format!("{family:?}"),
        format!("{role:?}"),
        num(factor),
        num(mm),
    ]
}

/// The two B6 force-line columns of a cell (ruling B6, 2026-09-25):
///
/// - `force_line`: the form id of the material's force line, or
///   `refused:<variant_id>` when `Material::force_line` refuses;
/// - `chip_regime`: the MCP wire id of the chip regime at the shipped
///   point (`feeds::operating_point::force_at_operating_point`), or empty
///   when the door gives no point (no recipe, or a refusal).
///
/// A refused recipe has no shipped operation, so `operation` is `None`.
fn force_line_columns(
    material: &Material,
    operation: Option<&OperationConfig>,
    tool: &ToolConfig,
) -> [String; 2] {
    let line = match material.force_line() {
        Ok(line) => line.form_id().to_owned(),
        Err(refusal) => format!("refused:{}", refusal.variant_id()),
    };
    let regime = operation
        .and_then(|op| {
            rs_cam_core::feeds::operating_point::force_at_operating_point(op, tool, material, None)
                .ok()
        })
        .map(|point| point.chip_regime.wire_id().to_owned())
        .unwrap_or_default();
    [line, regime]
}

fn walk_matrix(
    machine: &MachineProfile,
    rows_by_id: &HashMap<&str, &VendorObservation>,
) -> (String, Vec<Cell>) {
    let stock = stock_ctx();
    let mut csv = String::new();
    writeln!(csv, "{}", MATRIX_HEADER.join(",")).expect("write");
    let mut cells = Vec::new();

    for &kind in ToolType::ALL {
        for diameter in diameters(kind) {
            let tool = tool_of(kind, diameter, FLUTES);
            // The tool family the row-identity `lut_key` column reads
            // (ruling B4): the same family `vendor_normalize::to_lookup_query`
            // derives from the geometry hint, one per tool kind, not per
            // cell.
            let tool_family = kind.cutter_kind().lut_family();
            for &op in OperationType::ALL {
                for (mat_label, material) in &wood_materials() {
                    let head = vec![
                        format!("{kind:?}"),
                        num(Some(diameter)),
                        FLUTES.to_string(),
                        format!("{op:?}"),
                        (*mat_label).to_owned(),
                    ];
                    let mut fields = head;
                    match suggest(op, &tool, machine, material, &stock) {
                        Err(e) => {
                            fields.push("refused".to_owned());
                            fields.push(e.to_string());
                            // 13 recipe columns (incl. the force and power
                            // at the shipped point, and the A2 point), the
                            // support pair, 24 row
                            // columns (7 row incl. `lut_key`, 5 G1 claim,
                            // 3 G2 hardness, 2 G3 family, 2 G6 drill,
                            // 3 P16 band, chipload source, vendor source),
                            // 4 diagnostic / warning columns.
                            fields.extend(std::iter::repeat_n(String::new(), 13));
                            fields.push("Refused".to_owned());
                            fields.push(String::new());
                            fields.extend(std::iter::repeat_n(String::new(), 24));
                            fields.extend(std::iter::repeat_n(String::new(), 4));
                            fields.extend(cap_columns(
                                machine,
                                &add_time_op(op, &stock_ctx(), &tool, machine, material),
                                &tool,
                                material,
                            ));
                            fields.extend(force_line_columns(material, None, &tool));
                            fields.extend(std::iter::repeat_n(String::new(), 6));
                            fields.extend(std::iter::repeat_n(String::new(), 3));
                            cells.push(Cell {
                                kind,
                                op,
                                support_arm: "Refused".to_owned(),
                                diagnostic_ids: Vec::new(),
                                feeds_warnings: Vec::new(),
                                suggest_warnings: Vec::new(),
                            });
                        }
                        Ok(s) => {
                            let r = &s.feeds_result;
                            fields.push("ok".to_owned());
                            fields.push(String::new());
                            fields.push(num(Some(
                                s.operation.spindle_rpm().map_or(r.rpm, f64::from),
                            )));
                            fields.push(num(Some(
                                s.operation.feed_rate().expect("S11: the fixture sets it"),
                            )));
                            fields.push(num(Some(
                                s.operation.plunge_rate().expect("S11: the fixture sets it"),
                            )));
                            fields.push(num(s.operation.stepover()));
                            fields.push(num(s.operation.depth_per_pass()));
                            fields.push(num(Some(r.axial_depth_mm)));
                            fields.push(num(Some(r.radial_width_mm)));
                            fields.push(num(Some(r.chip_load_mm)));
                            // The predicted load at the SHIPPED point (R4 WP3
                            // baseline, 2026-09-24; corrected the same day: the
                            // first version read the calculator's inputs, which
                            // the dial does not move). The depth and width are
                            // the operation's shipped values (the calculator's
                            // when the operation holds none), the advance per
                            // tooth is the shipped feed over the shipped RPM and
                            // the flutes, so the column moves with the dial and
                            // the RPM follow-down. `None` where a model refuses.
                            let shipped_rpm = s.operation.spindle_rpm().map_or(r.rpm, f64::from);
                            let shipped_fz =
                                s.operation.feed_rate().expect("S11: the fixture sets it")
                                    / (shipped_rpm * f64::from(FLUTES));
                            let shipped_ap =
                                s.operation.depth_per_pass().unwrap_or(r.axial_depth_mm);
                            let shipped_ae = s.operation.stepover().unwrap_or(r.radial_width_mm);
                            // P11a (L5): the peak resultant engaged-edge
                            // force of the shipped cut, at the engaged
                            // diameter of the shipped depth.
                            // P16 (review D7): a surface-offset op has no
                            // depth before the simulation, so no force.
                            let depth_known =
                                !s.operation.cut_spec().axial.depth_after_simulation();
                            let force_n = rs_cam_core::compute::cutter::build_cutter(&tool)
                                .ok()
                                .filter(|_| depth_known)
                                .and_then(|tool_def| {
                                    let line = material.force_line().ok()?;
                                    rs_cam_core::feeds::engagement::Engagement::from_tool_cut(
                                        rs_cam_core::feeds::envelope::CutPoint {
                                            ap_mm: shipped_ap,
                                            ae_mm: shipped_ae,
                                        },
                                        &tool_def,
                                    )
                                    .edge_force(
                                        line,
                                        shipped_fz,
                                        tool_def.flute_count,
                                    )
                                })
                                .map(|f| f.peak_resultant_n);
                            fields.push(num(force_n));
                            let power_kw = rs_cam_core::feeds::power_at_operating_point(
                                &s.operation,
                                &tool,
                                material,
                                machine,
                                None,
                            )
                            .ok()
                            .map(|p| p.required_kw);
                            fields.push(num(power_kw));
                            fields.push(num(r.chipload_bounds.map(|b| b.min_mm_per_tooth)));
                            fields.push(num(r.chipload_bounds.map(|b| b.max_mm_per_tooth)));
                            fields.push(num(r.chipload_point_mm));
                            let (arm, detail) = support_columns(&r.support);
                            fields.push(arm.clone());
                            fields.push(detail);
                            match r.matched_lut_row.as_ref() {
                                Some(m) => {
                                    fields.push(m.observation_id.clone());
                                    fields.push(format!("{:?}", m.row_pass_role));
                                    fields.push(m.is_extrapolated.to_string());
                                    match rows_by_id.get(m.observation_id.as_str()) {
                                        Some(o) => {
                                            fields.push(format!("{:?}", o.evidence_grade));
                                            fields.push(format!("{:?}", o.row_kind));
                                            fields.push(o.source_id.clone());
                                        }
                                        None => {
                                            fields.extend(std::iter::repeat_n(
                                                "n/a: id not in EMBEDDED_LUT".to_owned(),
                                                3,
                                            ));
                                        }
                                    }
                                    fields.push(lut_key_column(tool_family, m));
                                    fields.extend(claim_columns(m));
                                    fields.extend(hardness_columns(m));
                                    fields.extend(family_columns(m));
                                    fields.extend(drill_columns(m));
                                    fields.extend(band_columns(m));
                                }
                                None => fields.extend(std::iter::repeat_n(String::new(), 22)),
                            }
                            fields.push(format!("{:?}", r.chipload_source));
                            fields.push(r.vendor_source.clone().unwrap_or_default());

                            let diags = recipe_diagnostics(&s, &tool);
                            let ids: Vec<String> =
                                diags.iter().map(|d| d.id.as_str().to_owned()).collect();
                            let sev: Vec<String> =
                                diags.iter().map(|d| format!("{:?}", d.severity)).collect();
                            let fw: Vec<String> = r
                                .warnings
                                .iter()
                                .map(|w| variant(&format!("{w:?}")))
                                .collect();
                            let sw: Vec<String> = s
                                .warnings
                                .iter()
                                .map(|w| variant(&format!("{w:?}")))
                                .collect();
                            fields.push(ids.join(";"));
                            fields.push(sev.join(";"));
                            fields.push(fw.join(";"));
                            fields.push(sw.join(";"));
                            fields.extend(cap_columns(machine, &s.operation, &tool, material));
                            fields.extend(force_line_columns(material, Some(&s.operation), &tool));
                            fields.extend(entry_columns(&s));
                            fields.extend(envelope_columns(op, &tool, machine, material, &stock));
                            cells.push(Cell {
                                kind,
                                op,
                                support_arm: arm,
                                diagnostic_ids: ids,
                                feeds_warnings: fw,
                                suggest_warnings: sw,
                            });
                        }
                    }
                    assert_eq!(fields.len(), MATRIX_HEADER.len(), "column count");
                    writeln!(csv, "{}", row(&fields)).expect("write");
                }
            }
        }
    }
    (csv, cells)
}

// ── Post-simulation subset ──────────────────────────────────────────────

const SIM_HEADER: &[&str] = &[
    "tool_type",
    "diameter_mm",
    "operation",
    "material",
    "fixture",
    "status",
    "error_text",
    "rpm",
    "feed_mm_min",
    "stepover_mm",
    "depth_per_pass_mm",
    "support_arm",
    "chipload_state",
    "chipload_detail",
    "power_state",
    "power_peak_kw",
    "power_available_kw",
    "power_detail",
    "deflection_state",
    "deflection_peak_mm",
    "deflection_detail",
    "force_state",
    "force_peak_n",
    "force_budget_n",
    "force_detail",
    "depth_state",
    "depth_peak_mm",
    "depth_cap_mm",
    "depth_cap_factor",
    "depth_detail",
    "diagnostic_ids_after_sim",
    "diagnostic_severities_after_sim",
];

/// The simulation cells the subset does not run, and why. A fixed list, so
/// the CSV does not depend on the speed of the machine. Until 2026-09-30 a
/// 150 s wall-clock budget chose them: these three cells come last, and the
/// budget skipped them on every run since the G10 Part A re-take.
fn sim_left_out(cell: &SimCell) -> Option<&'static str> {
    let slow = matches!(
        (cell.op, cell.kind, cell.mat_label),
        (OperationType::DropCutter, ToolType::BallNose, "hardwood")
            | (
                OperationType::DropCutter,
                ToolType::TaperedBallNose,
                "softwood" | "hardwood"
            )
    );
    slow.then_some("not simulated: a slow 3D DropCutter cell left out of the gated subset")
}

struct SimCell {
    op: OperationType,
    kind: ToolType,
    mat_label: &'static str,
    material: Material,
    three_d: bool,
}

fn sim_cells() -> Vec<SimCell> {
    let mut out = Vec::new();
    for op in [
        OperationType::Pocket,
        OperationType::Profile,
        OperationType::Adaptive,
    ] {
        for kind in [ToolType::EndMill, ToolType::BullNose] {
            for (mat_label, material) in wood_materials() {
                out.push(SimCell {
                    op,
                    kind,
                    mat_label,
                    material,
                    three_d: false,
                });
            }
        }
    }
    for (op, kind) in [
        (OperationType::Waterline, ToolType::EndMill),
        (OperationType::DropCutter, ToolType::EndMill),
        (OperationType::Adaptive3d, ToolType::EndMill),
        (OperationType::Scallop, ToolType::BallNose),
        (OperationType::Scallop, ToolType::TaperedBallNose),
        (OperationType::DropCutter, ToolType::BallNose),
        (OperationType::DropCutter, ToolType::TaperedBallNose),
    ] {
        for (mat_label, material) in wood_materials() {
            if matches!(mat_label, "softwood" | "hardwood") {
                out.push(SimCell {
                    op,
                    kind,
                    mat_label,
                    material,
                    three_d: true,
                });
            }
        }
    }
    out
}

/// The 3D fixture: a dome, top at z = 0, on a flat base at z = -8. The
/// footprint (46 mm) is larger than the stock (44 mm), so no sample falls
/// off the mesh edge.
fn dome() -> rs_cam_core::mesh::TriangleMesh {
    height_field(23.0, 1.0, |x, y| {
        (8.0 - (x * x + y * y) / 32.0).max(0.0) - 8.0
    })
}

fn chipload_cols(v: &ChiploadVerdict) -> [String; 2] {
    let detail = match v {
        ChiploadVerdict::Within { .. } => String::new(),
        ChiploadVerdict::Exceeds { side, .. } => format!("side={side:?}"),
        ChiploadVerdict::Unmodeled { reason } => variant(&format!("{reason:?}")),
    };
    [format!("{:?}", v.state()), detail]
}

fn power_cols(v: &PowerVerdict) -> [String; 4] {
    match v {
        PowerVerdict::Within {
            peak_kw,
            available_kw,
            ..
        }
        | PowerVerdict::Exceeds {
            peak_kw,
            available_kw,
            ..
        } => [
            format!("{:?}", v.state()),
            num(Some(*peak_kw)),
            num(Some(*available_kw)),
            String::new(),
        ],
        PowerVerdict::Unmodeled { reason } => [
            format!("{:?}", v.state()),
            String::new(),
            String::new(),
            variant(&format!("{reason:?}")),
        ],
    }
}

fn deflection_cols(v: &DeflectionVerdict) -> [String; 3] {
    match v {
        DeflectionVerdict::Within { peak_mm, .. } | DeflectionVerdict::Exceeds { peak_mm, .. } => [
            format!("{:?}", v.state()),
            num(Some(*peak_mm)),
            String::new(),
        ],
        DeflectionVerdict::Unmodeled { reason } => [
            format!("{:?}", v.state()),
            String::new(),
            variant(&format!("{reason:?}")),
        ],
    }
}

/// P17: the cut-force reading (`ToolpathLoadVerdict::cut_force`). The
/// state is `Within` or `Exceeds` by `boundary::exceeds_high` at zero
/// tolerance under the force-budget line (lead ruling 3), `Reported` with
/// no line, `Vacuous` when no sample reached the force law (X-VAC: the
/// peak is then no reading), and `n/a` with no reading (no trace, a drill,
/// no force line).
fn force_cols(v: Option<&CutForceReading>) -> [String; 4] {
    match v {
        Some(reading) if reading.population.is_vacuous() => [
            "Vacuous".to_owned(),
            String::new(),
            num(reading.budget_n),
            format!(
                "vacuous: 0 of {} samples reached the force law",
                reading.population.offered
            ),
        ],
        Some(CutForceReading {
            peak_n,
            budget_n: Some(budget_n),
            rule,
            ..
        }) => [
            if rs_cam_core::tool_load::boundary::exceeds_high(*peak_n, *budget_n, 0.0) {
                "Exceeds".to_owned()
            } else {
                "Within".to_owned()
            },
            num(Some(*peak_n)),
            num(Some(*budget_n)),
            rule.clone(),
        ],
        Some(CutForceReading {
            peak_n,
            budget_n: None,
            rule,
            ..
        }) => [
            "Reported".to_owned(),
            num(Some(*peak_n)),
            String::new(),
            rule.clone(),
        ],
        None => [
            "n/a".to_owned(),
            String::new(),
            String::new(),
            "no force reading".to_owned(),
        ],
    }
}

fn depth_cols(v: &DepthVerdict) -> [String; 5] {
    match v {
        DepthVerdict::Within { peak_mm, bound, .. }
        | DepthVerdict::Exceeds { peak_mm, bound, .. } => [
            format!("{:?}", v.state()),
            num(Some(*peak_mm)),
            num(Some(bound.cap_mm())),
            // P13c: the budget (N) of the force-budget cap.
            num(Some(match bound {
                rs_cam_core::machine::RigidityDepthCap::ForceBudget { budget_n, .. } => *budget_n,
            })),
            String::new(),
        ],
        // Feeds matrix R2 (2026-09-23): a finishing pass has a peak and
        // no cap.
        DepthVerdict::Reported { peak_mm, .. } => [
            format!("{:?}", v.state()),
            num(Some(*peak_mm)),
            String::new(),
            String::new(),
            "Reported".to_owned(),
        ],
        DepthVerdict::Unmodeled { reason } => [
            format!("{:?}", v.state()),
            String::new(),
            String::new(),
            String::new(),
            variant(&format!("{reason:?}")),
        ],
    }
}

fn verdict_cols(v: Option<&ToolpathLoadVerdict>) -> Vec<String> {
    match v {
        Some(v) => {
            let mut out = Vec::new();
            out.extend(chipload_cols(&v.chipload));
            out.extend(power_cols(&v.power));
            out.extend(deflection_cols(&v.deflection));
            out.extend(force_cols(v.cut_force.as_ref()));
            out.extend(depth_cols(&v.depth));
            out
        }
        None => std::iter::repeat_n("n/a: no verdict row".to_owned(), 18).collect(),
    }
}

/// The result of one simulated cell: the fields after `status`, or an error.
fn run_sim_cell(cell: &SimCell, machine: &MachineProfile) -> Result<Vec<String>, String> {
    let tool = tool_of(cell.kind, SIM_DIAMETER, FLUTES);
    let s = suggest(cell.op, &tool, machine, &cell.material, &stock_ctx())
        .map_err(|e| format!("suggest refused: {e}"))?;
    let stock = StockConfig {
        material: cell.material.clone(),
        ..stock_under(20.0, 18.0)
    };
    let model = if cell.three_d {
        mesh_model(dome(), "fm1_dome")
    } else {
        polygon_model(vec![square_polygon(20.0)], "fm1_square")
    };
    let three_d = cell.three_d;
    let provenance = s.provenance.clone();
    let mut session = single_op_session_with(
        stock,
        tool,
        model,
        &format!("{:?}", cell.op),
        s.operation.clone(),
        |cfg| {
            cfg.feeds_provenance = provenance;
            if three_d {
                cfg.heights = pinned_heights(0.0, -8.0);
            }
        },
    );
    // P32: the committed sim subset reads the feeds of the full feed
    // modulation (the default of the session when the matrix was written).
    // The default is cap only now, so the instrument states the full mode
    // and its numbers do not move.
    let _ = session
        .apply(rs_cam_core::session::Command::SetFeedModulation(
            rs_cam_core::session::SetFeedModulationArgs {
                switch: rs_cam_core::session::FeedModulationSwitch::Full,
            },
        ))
        .map_err(|e| format!("feed modulation: {e}"))?;
    let cancel = AtomicBool::new(false);
    session
        .generate_toolpath(0, &cancel)
        .map_err(|e| format!("generate: {e}"))?;
    session
        .run_simulation(
            &SimulationOptions {
                resolution: rs_cam_core::session::SimulationResolution::Fixed(1.0),
                ..SimulationOptions::default()
            },
            &cancel,
            &rs_cam_core::budget::MemoryRoom::UNLIMITED,
        )
        .map_err(|e| format!("simulate: {e}"))?;
    let report = session.tool_load_report();
    let diags = session
        .diagnose_toolpath(0)
        .map_err(|e| format!("diagnose: {e}"))?;

    let r = &s.feeds_result;
    let mut out = vec![
        num(Some(s.operation.spindle_rpm().map_or(r.rpm, f64::from))),
        num(Some(
            s.operation.feed_rate().expect("S11: the fixture sets it"),
        )),
        num(s.operation.stepover()),
        num(s.operation.depth_per_pass()),
        support_columns(&r.support).0,
    ];
    out.extend(verdict_cols(report.per_toolpath.first()));
    out.push(
        diags
            .iter()
            .map(|d| d.id.as_str().to_owned())
            .collect::<Vec<_>>()
            .join(";"),
    );
    out.push(
        diags
            .iter()
            .map(|d| format!("{:?}", d.severity))
            .collect::<Vec<_>>()
            .join(";"),
    );
    Ok(out)
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "panic with a non-text payload".to_owned())
}

struct SimOutcome {
    csv: String,
    ran: usize,
    errors: Vec<String>,
    skipped: usize,
    elapsed: Duration,
    ids: BTreeMap<String, usize>,
}

fn walk_sim(machine: &MachineProfile) -> SimOutcome {
    let mut csv = String::new();
    writeln!(csv, "{}", SIM_HEADER.join(",")).expect("write");
    let started = Instant::now();
    let mut ran = 0usize;
    let mut skipped = 0usize;
    let mut errors = Vec::new();
    let mut ids: BTreeMap<String, usize> = BTreeMap::new();

    for cell in sim_cells() {
        let mut fields = vec![
            format!("{:?}", cell.kind),
            num(Some(SIM_DIAMETER)),
            format!("{:?}", cell.op),
            cell.mat_label.to_owned(),
            if cell.three_d {
                "dome_46mm_on_base_z-8".to_owned()
            } else {
                "square_40mm_polygon".to_owned()
            },
        ];
        let label = format!("{:?} / {:?} / {}", cell.op, cell.kind, cell.mat_label);
        if let Some(reason) = sim_left_out(&cell) {
            fields.push("skipped".to_owned());
            fields.push(reason.to_owned());
            fields.extend(std::iter::repeat_n(String::new(), SIM_HEADER.len() - 7));
            skipped += 1;
            writeln!(csv, "{}", row(&fields)).expect("write");
            continue;
        }
        let t0 = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| run_sim_cell(&cell, machine)))
            .unwrap_or_else(|p| Err(format!("panic: {}", panic_text(p.as_ref()))));
        let dt = t0.elapsed();
        match result {
            Ok(rest) => {
                fields.push("ok".to_owned());
                fields.push(String::new());
                if let Some(joined) = rest.get(rest.len().saturating_sub(2)) {
                    for id in joined.split(';').filter(|s| !s.is_empty()) {
                        *ids.entry(id.to_owned()).or_default() += 1;
                    }
                }
                fields.extend(rest);
                ran += 1;
            }
            Err(e) => {
                fields.push("error".to_owned());
                fields.push(e.clone());
                fields.extend(std::iter::repeat_n(String::new(), SIM_HEADER.len() - 7));
                errors.push(format!("{label}: {e}"));
            }
        }
        assert_eq!(fields.len(), SIM_HEADER.len(), "sim column count");
        writeln!(csv, "{}", row(&fields)).expect("write");
        println!(
            "  sim {label}: {:.1} s (total {:.1} s)",
            dt.as_secs_f64(),
            started.elapsed().as_secs_f64()
        );
    }
    SimOutcome {
        csv,
        ran,
        errors,
        skipped,
        elapsed: started.elapsed(),
        ids,
    }
}

// ── Summary ─────────────────────────────────────────────────────────────

fn lut_diameter_table() -> String {
    let mut by_family: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let mut flutes: BTreeMap<String, BTreeMap<u32, usize>> = BTreeMap::new();
    for o in EMBEDDED_LUT
        .observations
        .iter()
        .filter(|o| is_wood_family(o.material_family))
    {
        let fam = format!("{:?}", o.tool_family);
        let d = o
            .diameter_mm
            .map_or_else(|| "none".to_owned(), |d| format!("{d:.4}"));
        *by_family
            .entry(fam.clone())
            .or_default()
            .entry(d)
            .or_default() += 1;
        *flutes
            .entry(fam)
            .or_default()
            .entry(o.flute_count)
            .or_default() += 1;
    }
    let mut out = String::new();
    writeln!(
        out,
        "| LUT tool family | wood-row diameters (mm: rows) | flute counts (flutes: rows) |"
    )
    .expect("write");
    writeln!(out, "|---|---|---|").expect("write");
    for (fam, ds) in &by_family {
        let d: Vec<String> = ds.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        let f: Vec<String> = flutes[fam]
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect();
        writeln!(out, "| {fam} | {} | {} |", d.join(", "), f.join(", ")).expect("write");
    }
    out
}

fn summary(machine: &MachineProfile, cells: &[Cell], sim: &SimOutcome) -> String {
    let mut md = String::new();
    let w = &mut md;
    writeln!(w, "# Feeds matrix {DATE}: summary (FM1 instrument)").expect("write");
    writeln!(w).expect("write");
    writeln!(
        w,
        "The test `crates/rs_cam_core/tests/feeds_matrix_instrument_fm1.rs` writes this file. \
         It records what the product doors answer. It adds no arithmetic and no verdict."
    )
    .expect("write");
    writeln!(w).expect("write");
    writeln!(
        w,
        "The two tests compare the CSVs with the walk. This command rewrites the CSVs and \
         this file:"
    )
    .expect("write");
    writeln!(w).expect("write");
    writeln!(w, "```text\n{RUN_COMMAND}\n```").expect("write");
    writeln!(w).expect("write");

    writeln!(w, "## Walk").expect("write");
    writeln!(w).expect("write");
    writeln!(
        w,
        "- Machine: `MachineProfile::default()` = `{}`. The repository holds no measured \
         rigidity or power profile. The presets `shapeoko_vfd` and `shapeoko_makita` and the \
         kinematics preset `shapeoko_xxl_ricky_tuned` exist; the instrument does not walk them.",
        machine.name
    )
    .expect("write");
    writeln!(
        w,
        "- `SpindleStrategy::default()`, `SuggestContext::default()`, \
         stock context top 0, bottom -18, height 18, padding 2."
    )
    .expect("write");
    writeln!(
        w,
        "- Cells: {} tool types × 2 diameters × {} operations × 4 materials = {} cells. \
         Flutes: {FLUTES} on every tool.",
        ToolType::ALL.len(),
        OperationType::ALL.len(),
        cells.len()
    )
    .expect("write");
    writeln!(w).expect("write");
    writeln!(w, "Diameters walked (small, common):").expect("write");
    writeln!(w).expect("write");
    for &kind in ToolType::ALL {
        let [a, b] = diameters(kind);
        writeln!(
            w,
            "- `{kind:?}`: {a} and {b} mm. {}.",
            diameter_reason(kind)
        )
        .expect("write");
    }
    writeln!(
        w,
        "- V-bit flutes: 2. The LUT V-bit rows are mixed (13 single-flute, 12 two-flute); \
         the single-flute rows are 15°-45° and 120° cutters, and the 60° rows are two-flute."
    )
    .expect("write");
    writeln!(w).expect("write");
    writeln!(w, "Wood rows in `EMBEDDED_LUT`, read by the instrument:").expect("write");
    writeln!(w).expect("write");
    w.push_str(&lut_diameter_table());
    writeln!(w).expect("write");

    // Cell classes.
    writeln!(w, "## Cell classes per tool type").expect("write");
    writeln!(w).expect("write");
    writeln!(
        w,
        "The support arm is one axis: `Refused` (Suggest returned an error), `VendorBacked`, \
         `Extrapolated` (a G1 size claim), `FamilyTransferred` (a G3 family claim), \
         `DrillTransferred` (the G6 drill claim), \
         `FormulaOnly`, `Refuse` (the `FeedsSupport` arm). `fires-a-diagnostic` is a separate \
         flag: the cell has one or more diagnostic ids from the three pre-simulation doors. \
         A vendor-backed cell can also fire. The `FeedsWarning` and `SuggestWarning` counts \
         are separate columns."
    )
    .expect("write");
    writeln!(w).expect("write");
    let classes = [
        "Refused",
        "VendorBacked",
        "Extrapolated",
        "FamilyTransferred",
        "DrillTransferred",
        "FormulaOnly",
        "Refuse",
    ];
    write!(w, "| class |").expect("write");
    for &kind in ToolType::ALL {
        write!(w, " {kind:?} |").expect("write");
    }
    writeln!(w, " all |").expect("write");
    write!(w, "|---|").expect("write");
    for _ in 0..=ToolType::ALL.len() {
        write!(w, "---|").expect("write");
    }
    writeln!(w).expect("write");
    let count_line = |w: &mut String, name: &str, pred: &dyn Fn(&Cell) -> bool| {
        write!(w, "| {name} |").expect("write");
        for &kind in ToolType::ALL {
            let n = cells.iter().filter(|c| c.kind == kind && pred(c)).count();
            write!(w, " {n} |").expect("write");
        }
        let n = cells.iter().filter(|c| pred(c)).count();
        writeln!(w, " {n} |").expect("write");
    };
    for class in classes {
        count_line(w, class, &|c: &Cell| c.support_arm == class);
    }
    count_line(w, "fires-a-diagnostic", &|c: &Cell| {
        !c.diagnostic_ids.is_empty()
    });
    count_line(w, "has a FeedsWarning", &|c: &Cell| {
        !c.feeds_warnings.is_empty()
    });
    count_line(w, "has a SuggestWarning", &|c: &Cell| {
        !c.suggest_warnings.is_empty()
    });
    count_line(w, "total", &|_| true);
    writeln!(w).expect("write");

    // Per operation.
    writeln!(
        w,
        "## Cell classes per operation (all tools, diameters and materials)"
    )
    .expect("write");
    writeln!(w).expect("write");
    writeln!(
        w,
        "| operation | Refused | VendorBacked | Extrapolated | FamilyTransferred | \
         DrillTransferred | FormulaOnly | Refuse | fires-a-diagnostic |"
    )
    .expect("write");
    writeln!(w, "|---|---|---|---|---|---|---|---|---|").expect("write");
    for &op in OperationType::ALL {
        let of = |class: &str| {
            cells
                .iter()
                .filter(|c| c.op == op && c.support_arm == class)
                .count()
        };
        let fires = cells
            .iter()
            .filter(|c| c.op == op && !c.diagnostic_ids.is_empty())
            .count();
        writeln!(
            w,
            "| {op:?} | {} | {} | {} | {} | {} | {} | {} | {fires} |",
            of("Refused"),
            of("VendorBacked"),
            of("Extrapolated"),
            of("FamilyTransferred"),
            of("DrillTransferred"),
            of("FormulaOnly"),
            of("Refuse")
        )
        .expect("write");
    }
    writeln!(w).expect("write");

    // Distinct ids.
    let tally = |f: &dyn Fn(&Cell) -> &Vec<String>| {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for c in cells {
            // Count a cell once per distinct id.
            let distinct: BTreeSet<&String> = f(c).iter().collect();
            for id in distinct {
                *m.entry(id.clone()).or_default() += 1;
            }
        }
        m
    };
    let write_tally = |w: &mut String, title: &str, m: &BTreeMap<String, usize>| {
        writeln!(w, "## {title}").expect("write");
        writeln!(w).expect("write");
        if m.is_empty() {
            writeln!(w, "None.").expect("write");
        } else {
            writeln!(w, "| id | cells |").expect("write");
            writeln!(w, "|---|---|").expect("write");
            for (id, n) in m {
                writeln!(w, "| `{id}` | {n} |").expect("write");
            }
        }
        writeln!(w).expect("write");
    };
    write_tally(
        w,
        "Pre-simulation diagnostic ids (cells that fire each id)",
        &tally(&|c: &Cell| &c.diagnostic_ids),
    );
    write_tally(
        w,
        "FeedsWarning variants (cells that carry each)",
        &tally(&|c: &Cell| &c.feeds_warnings),
    );
    write_tally(
        w,
        "SuggestWarning variants (cells that carry each)",
        &tally(&|c: &Cell| &c.suggest_warnings),
    );

    // Simulation subset.
    writeln!(w, "## Simulation subset (`matrix_{DATE}_sim.csv`)").expect("write");
    writeln!(w).expect("write");
    writeln!(
        w,
        "- 2D: Pocket, Profile, Adaptive on a 40 mm square polygon, stock 44 × 44 × 18 below \
         z = 0; end_mill and bull_nose at {SIM_DIAMETER} mm; the four materials."
    )
    .expect("write");
    writeln!(
        w,
        "- 3D: a dome height field (top z = 0, flat base z = -8, 46 mm footprint) in the same \
         stock; heights pinned to top 0 and bottom -8 on all 3D cells (`bottom_z: Auto` \
         collapses a waterline band). Waterline, DropCutter, Adaptive3d with end_mill; Scallop \
         and DropCutter with ball_nose and tapered_ball_nose; {SIM_DIAMETER} mm; softwood and \
         hardwood."
    )
    .expect("write");
    writeln!(
        w,
        "- Simulation: resolution 1.0, metrics on, auto resolution off, other fields from \
         `SimulationOptions::default()`. That default has `adaptive_feed_modulation: true`, so \
         the post-simulation verdicts read the modulated feed, as the GUI default does."
    )
    .expect("write");
    writeln!(
        w,
        "- Cells run: {}; errors: {}; left out (a fixed list, `sim_left_out`): {}; \
         wall-clock of the subset: {:.1} s.",
        sim.ran,
        sim.errors.len(),
        sim.skipped,
        sim.elapsed.as_secs_f64()
    )
    .expect("write");
    writeln!(w).expect("write");
    if !sim.errors.is_empty() {
        writeln!(w, "Cells recorded as error:").expect("write");
        writeln!(w).expect("write");
        for e in &sim.errors {
            writeln!(w, "- {e}").expect("write");
        }
        writeln!(w).expect("write");
    }
    write_tally(
        w,
        "Post-simulation diagnostic ids (cells that fire each id)",
        &sim.ids,
    );

    writeln!(w, "## Doors that could not answer").expect("write");
    writeln!(w).expect("write");
    writeln!(
        w,
        "- `lut_evidence_grade`, `lut_row_kind`, `lut_source_id` are not on `FeedsResult`. \
         The instrument joins `matched_lut_row.observation_id` to `EMBEDDED_LUT.observations`. \
         A cell whose id is absent from the LUT records `n/a`."
    )
    .expect("write");
    writeln!(
        w,
        "- A refused cell has no recipe, so its recipe, row and diagnostic columns are empty; \
         its cap columns come from the registry default of the operation."
    )
    .expect("write");
    writeln!(
        w,
        "- `force_state`, `force_peak_n`, `force_budget_n`, `force_detail` (P17) are the \
         cut-force reading of the simulated toolpath (`ToolpathLoadVerdict::cut_force`): the \
         peak engaged-edge force of the deflection gate's population, against the machine \
         force budget on an op under the `ForceBudget` depth-cap rule (`Within` / `Exceeds`), \
         `Reported` with no line, `Vacuous` when no sample reached the force law, `n/a` with \
         no reading."
    )
    .expect("write");
    writeln!(
        w,
        "- `force_line` is the form id of the material's force line, or \
         `refused:<variant>` (ruling B6). `chip_regime` is the chip regime at the shipped \
         point from `force_at_operating_point`; it is empty on a refused cell and where the \
         door gives no point."
    )
    .expect("write");
    md
}

// ── The golden gate ─────────────────────────────────────────────────────

/// One parsed CSV: the header and the rows, each field as the text the
/// file prints.
struct Table {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn parse_csv(text: &str, what: &str) -> Table {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(text.as_bytes());
    let header = reader
        .headers()
        .unwrap_or_else(|e| panic!("{what}: read the header: {e}"))
        .iter()
        .map(str::to_owned)
        .collect();
    let rows = reader
        .records()
        .map(|r| {
            r.unwrap_or_else(|e| panic!("{what}: read a row: {e}"))
                .iter()
                .map(str::to_owned)
                .collect()
        })
        .collect();
    Table { header, rows }
}

/// The cell name of a row, from the key columns, in the diff line's order.
fn cell_key(header: &[String], row: &[String], key: &[&str]) -> String {
    key.iter()
        .map(|k| {
            let i = header
                .iter()
                .position(|h| h == k)
                .unwrap_or_else(|| panic!("key column `{k}` is not in the header"));
            row[i].as_str()
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Compare the walk with the committed text. Every column is compared as
/// printed. Returns the report, or `None` when every cell is equal.
/// The number of differing cells a failure prints in full.
const SHOWN: usize = 200;

fn diff_tables(committed: &Table, now: &Table, key: &[&str]) -> Option<String> {
    let mut lines = Vec::new();
    if committed.header != now.header {
        lines.push(format!(
            "the header differs:\n  committed: {}\n  now:       {}",
            committed.header.join(","),
            now.header.join(",")
        ));
        return Some(lines.join("\n"));
    }
    let index = |t: &Table| -> BTreeMap<String, Vec<String>> {
        let mut m = BTreeMap::new();
        for r in &t.rows {
            let k = cell_key(&t.header, r, key);
            assert!(
                m.insert(k.clone(), r.clone()).is_none(),
                "two rows name the cell `{k}`"
            );
        }
        m
    };
    let old = index(committed);
    let new = index(now);
    for k in old.keys().filter(|k| !new.contains_key(*k)) {
        lines.push(format!("{k}: row in the committed file, not in the walk"));
    }
    for k in new.keys().filter(|k| !old.contains_key(*k)) {
        lines.push(format!("{k}: row in the walk, not in the committed file"));
    }
    let mut per_column: BTreeMap<&str, usize> = BTreeMap::new();
    for (k, a) in &old {
        let Some(b) = new.get(k) else { continue };
        for (i, col) in now.header.iter().enumerate() {
            if a[i] != b[i] {
                *per_column.entry(col.as_str()).or_default() += 1;
                lines.push(format!("{k}: {col}: {:?} -> {:?}", a[i], b[i]));
            }
        }
    }
    if lines.is_empty() {
        return None;
    }
    let mut report = format!("differences: {} (committed -> now).\n", lines.len());
    if !per_column.is_empty() {
        report.push_str("per column: ");
        report.push_str(
            &per_column
                .iter()
                .map(|(c, n)| format!("{c} {n}"))
                .collect::<Vec<_>>()
                .join(", "),
        );
        report.push('\n');
    }
    for l in lines.iter().take(SHOWN) {
        report.push_str(l);
        report.push('\n');
    }
    if lines.len() > SHOWN {
        report.push_str(&format!("... and {} more\n", lines.len() - SHOWN));
    }
    Some(report)
}

/// P17: a directory that receives a copy of each walked CSV, under its
/// file name, on every run. A determinism check runs the instrument twice
/// and compares the two copies by checksum. Unset: no copy.
const OUT_DIR_VAR: &str = "RS_CAM_FEEDS_MATRIX_OUT";

/// Compare `now` with the committed file at `path`, or rewrite the file
/// when [`UPDATE_VAR`] is set. Both arms that do not match fail. With
/// [`OUT_DIR_VAR`] set, the walk is also written there first.
fn gate(path: &std::path::Path, now: &str, key: &[&str]) {
    if let Some(dir) = std::env::var_os(OUT_DIR_VAR) {
        let copy = std::path::Path::new(&dir).join(path.file_name().expect("a file name"));
        std::fs::write(&copy, now).unwrap_or_else(|e| panic!("write {}: {e}", copy.display()));
    }
    if std::env::var_os(UPDATE_VAR).is_some() {
        std::fs::write(path, now).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        panic!(
            "wrote {}. Read the diff, name the moved cells in the commit message, \
             then re-run without {UPDATE_VAR}.",
            path.display()
        );
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!(
            "read {}: {e}. Write it with `{RUN_COMMAND}`.",
            path.display()
        )
    });
    let what = path.display().to_string();
    let committed = parse_csv(&text, &what);
    let walked = parse_csv(now, "the walk");
    assert!(
        !committed.rows.is_empty(),
        "{what} holds no row, so the gate compares nothing"
    );
    if let Some(report) = diff_tables(&committed, &walked, key) {
        panic!(
            "the FM1 walk differs from {what}.\n{report}\nA feeds change re-blesses the \
             files in the same commit and names these cells in its commit message: \
             `{RUN_COMMAND}`."
        );
    }
}

fn rows_by_id() -> HashMap<&'static str, &'static VendorObservation> {
    EMBEDDED_LUT
        .observations
        .iter()
        .map(|o| (o.observation_id.as_str(), o))
        .collect()
}

/// The 1000 pre-simulation cells (40 per operation; P6.6 added the Bore
/// cells) equal `matrix_2026-09-23.csv`.
#[test]
fn the_feeds_matrix_is_the_committed_csv_fm1() {
    let machine = MachineProfile::default();
    let t0 = Instant::now();
    let (matrix_csv, cells) = walk_matrix(&machine, &rows_by_id());
    let expected = ToolType::ALL.len() * 2 * OperationType::ALL.len() * 4;
    assert_eq!(cells.len(), expected, "the walk did not visit every cell");
    println!(
        "FM1: {} cells walked in {:.1} s",
        cells.len(),
        t0.elapsed().as_secs_f64()
    );
    let path = common::repo_root()
        .join(OUT_DIR)
        .join(format!("matrix_{DATE}.csv"));
    gate(&path, &matrix_csv, MATRIX_KEY);
}

/// The simulation subset equals `matrix_2026-09-23_sim.csv`. About 150 s in
/// a test build, so it runs with `heavy-tests` (the core full gate).
#[test]
#[cfg_attr(
    not(feature = "heavy-tests"),
    ignore = "heavy: FM1 simulation gate, about 150 s; runs with --features heavy-tests"
)]
fn the_sim_subset_is_the_committed_csv_fm1() {
    let machine = MachineProfile::default();
    let out_dir = common::repo_root().join(OUT_DIR);
    let sim = walk_sim(&machine);
    println!(
        "FM1: simulation subset {} run, {} error, {} left out in {:.1} s",
        sim.ran,
        sim.errors.len(),
        sim.skipped,
        sim.elapsed.as_secs_f64()
    );
    if std::env::var_os(UPDATE_VAR).is_some() {
        let (_, cells) = walk_matrix(&machine, &rows_by_id());
        let md = summary(&machine, &cells, &sim);
        let md_path = out_dir.join("MATRIX_SUMMARY.md");
        std::fs::write(&md_path, &md)
            .unwrap_or_else(|e| panic!("write {}: {e}", md_path.display()));
        println!("FM1: summary -> {}", md_path.display());
    }
    let path = out_dir.join(format!("matrix_{DATE}_sim.csv"));
    gate(&path, &sim.csv, SIM_KEY);
}
