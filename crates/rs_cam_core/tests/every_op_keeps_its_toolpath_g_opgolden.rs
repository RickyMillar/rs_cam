//! G-OPGOLDEN — every operation keeps its toolpath.
//!
//! # Why this exists
//!
//! The operation-architecture refactor (`planning/op_architecture_2026-10-14/`
//! PLAN.md, wave W0) moves every op adapter onto shared kernels. Each step
//! claims "no change in output". This file is the proof of that claim: it
//! generates every operation in `OperationType::ALL` through the real
//! session path and compares a fingerprint of each result with a blessed
//! file.
//!
//! # The path
//!
//! Each case builds a `ProjectSession` and calls `generate_toolpath`, the
//! door the GUI worker, MCP and the CLI share. So the fingerprint covers the
//! generator, the dressups, the boundary clip and the entry-descent split.
//!
//! # The fixtures
//!
//! `common::op_fixtures`: one fixture for each `GeometryRequirement` kind
//! (a flat board with an outline, two drill targets and a pin; a spherical
//! cap on flat ground, plus a curve for `Both`), and the registry tool. W4
//! (`every_op_conforms_w4.rs`) builds its sessions from the same module.
//!
//! # The arms
//!
//! - `fresh`: every op, default parameters, fresh stock.
//! - A non-default arm for each op with a cheap pattern or mode switch.
//! - `rest`: every op that reads the remaining stock in its adapter
//!   (`Prepared::territory`). A prior op cuts part of the stock, the session
//!   simulates it, and the op then generates with `FromRemainingStock`.
//! - `regions` (W6.3.0): each height-field op whose territory is a region
//!   set, with a selection boundary rectangle that cuts through the
//!   cap ([`REGION_RECT`]). It pins the region keep of each kernel and the
//!   ring boundaries of Scallop.
//! - W6.3.0 non-default arms of the height-field ops: an active slope band
//!   and the link stage of Drop Cutter, the iso field of Scallop, the
//!   outside-in Spiral and the bottom-up Ramp.
//! - `each_face` (geometry selection P3.5, design 5.7): Pocket, Zigzag and
//!   Profile under the floor "each picked face" on two picked faces at two
//!   Z (`op_fixtures::each_face_model`), and the Pocket on a flipped setup.
//!   P3.6 adds the Adaptive 2D arm (its own loop, ruling L-5).
//!
//! # The fingerprint
//!
//! Move counts, cut and rapid length, the XYZ bounding box and an FNV-1a
//! hash (`common::fingerprint`) of the quantized moves. The quantum of a
//! coordinate is the finest precision a shipped post emits (the most
//! decimals over the four posts in `gcode::post`). A change below that
//! quantum cannot change a G-code word, and float noise across platforms
//! (about 1e-12 relative) is many decades below it. The hash also covers the
//! move kind, the feed (at the finest feed precision) and the move intent.
//!
//! The record also holds a span digest (W6.3.0): the span count and a hash
//! of each span's kind, label and move range.
//!
//! # Blessing
//!
//! `RS_CAM_BLESS_OPGOLDEN=1` rewrites the golden file. Without it the test
//! compares and prints one line per changed field: op/arm, field, old, new.
//! Re-bless only the ops that a change names on purpose, and say so in the
//! commit body.
//!
//! `RS_CAM_BLESS_OPGOLDEN_FIELDS=<f1,f2>` is a field-only bless: it writes
//! only the named fields into the stored record of each arm and keeps every
//! other stored value. `RS_CAM_BLESS_OPGOLDEN_ARMS=<op/arm,..>` limits it to
//! the named arms. Use it when the file holds rows that no change owns.
//!
//! The record also holds `gcode_hash` (feeds contract P3, D4): a hash of the
//! program that the session export door writes. A change of a move intent
//! or a span label moves `moves_hash` or `spans_hash`, not `gcode_hash`.
//!
//! Bless log (scoped blesses with their reason):
//! - P22f-2a (2026-11-10, lead ruling): field-only bless of
//!   `adaptive3d/ramp_geodesic` (`move_count` 1122 -> 1145, `linear_count`
//!   1100 -> 1123, `cutting_length_mm` 2428.636 -> 2412.764, `span_count`
//!   95 -> 92, `moves_hash`, `spans_hash`, `gcode_hash`). A flat step that the
//!   3D stock read caps (`FeedCapSource::StockRead3d`) is a cut of its own,
//!   so the per-cut RDP moves its points inside the chord tolerance, as
//!   D65's `CappedSplit3d` steps do; the cap sits in the move hash.
//! - P29-5b-1 (2026-11-12, lead ruling Q4): field-only bless of
//!   `moves_hash` of `profile/each_face`, `profile/fresh`,
//!   `profile/inside`, `profile/on_closed`, `profile/on_open` and
//!   `profile/rest`. The fed moves of a Profile level are now
//!   `ClearingCut` (they were `FinishingCut`). The intent sits in the move
//!   hash; `gcode_hash` and every other field stay.
//! - P29-8 8b (2026-11-13, operator ruling O2, Easel): field-only bless of
//!   22 arms (107 fields): `adaptive/rest`, `adaptive3d/ramp_geodesic`, the
//!   `pocket`, `profile` and `zigzag` arms, and `gcode_hash` alone of
//!   `bore/rest`, `chamfer/rest`, `drill/rest`, `face/rest`, `trace/rest`.
//!   The fixtures build their dressups from `DressupConfig::for_op`, so a
//!   ramp now holds the rule of the stock (generic softwood: 20 degrees,
//!   was 3; the 3D Rough was 10). A rest arm exports its prior Pocket, whose
//!   ramps moved. No known row moved.
//! - P29-8 8c (2026-11-13, operator ruling O1): field-only bless of
//!   `moves_hash` and `gcode_hash` of `adaptive/rest`, `pocket/rest`,
//!   `profile/rest` and `zigzag/rest`. The dressup air lead and fallback
//!   plunge now run at the op plunge rate (they ran at half the first
//!   linear feed). Only feeds move: no count, length or box moved, and no
//!   fresh arm moved. No known row moved.
//! - P29-8e e4 (2026-11-13, lead ruling Q8, F6): field-only bless of
//!   `arc_count`, `cutting_length_mm`, `gcode_hash`, `linear_count`,
//!   `move_count`, `moves_hash`, `span_count` and `spans_hash` of
//!   `pocket/each_face_flipped`, `pocket/extend_open`, `profile/each_face`,
//!   `profile/fresh` and `profile/rest` (40 fields, `P29-8e_TAB_REPLUNGE.md`
//!   section 15.2). The fold walk holds at least the run its gate asks for,
//!   so a ring start on a fine polyline at the 20 degree rule folds along
//!   the cut instead of the straight plunge. No known row moved.
//! - P39 (blessed 2026-11-22, operator go-ahead of that day): field-only
//!   bless of `cutting_length_mm`, `gcode_hash`, `linear_count`,
//!   `move_count`, `moves_hash` and `spans_hash` of
//!   `adaptive3d/ramp_geodesic` (6 fields). The cells moved with the rest
//!   rough work of P39 and stood red through P41 to P46, which moved no
//!   other cell. The 46 known rows did not move and are not blessed.
//! - P48 (2026-11-22, lead, the lead chord hold): field-only bless of the
//!   fields that moved on `horizontal_finish/fresh`, `pencil/fresh`,
//!   `pencil/rest_depth`, `radial_finish/regions`, `ramp_finish/bottom_up`,
//!   `ramp_finish/fresh`, `ramp_finish/regions`, `spiral_finish/outside_in`,
//!   `spiral_finish/regions`, `steep_shallow/fresh`, `steep_shallow/rest`
//!   and `steep_shallow/rest_hookup`, plus `gcode_hash`, `linear_count`,
//!   `move_count`, `spans_hash` of `scallop/iso_field_rest` and
//!   `arc_count`, `gcode_hash`, `rapid_count`, `span_count` of
//!   `steep_shallow/rest_regions` (the other fields of those two arms are
//!   known rows and are not blessed). Each chord of a lead over a surface
//!   probe now holds the leave (`dressup::hold_lead_chords`); a straight
//!   lead chord cut 0.71 mm into the front relief of the Wanaka job. The
//!   46 known rows did not move.
//! - P48b (2026-11-22, lead): the closing chord of a lead over a probe ends
//!   at the generator's cut start, so the first cut starts at a generator
//!   point. The P48 closing chord ended at the first cut point; on
//!   `steep_shallow/rest_regions` its lifted point stood 0.27 mm outside the
//!   region, the fitted cut arc crossed the boundary, the clip dropped the
//!   arc and re-entered with a straight plunge into stock. Field-only bless
//!   of the new fields of the 26 lead arms (12 scoped runs, one per field
//!   set; no field of a known row). The 46 known rows did not move.
//! - G-LIVELINK (2026-12-05, lead, operator go-ahead "commit"): field-only
//!   bless of `cutting_length_mm`, `gcode_hash`, `linear_count`,
//!   `move_count`, `moves_hash`, `rapid_count`, `rapid_length_mm`,
//!   `span_count` and `spans_hash` of `project_curve/split_chained`,
//!   `scallop/iso_field_rest`, `scallop/regions_rest`, `scallop/rest`,
//!   `steep_shallow/rest_hookup`, `unified_finish/claims_rest_clip` and
//!   `unified_finish/rest`. The shared link kernel lifts 0.5 mm over machined
//!   ground (not 2 mm), shapes a lifted link as a taut string with sloped
//!   ends, lands on a skim as a ride, and the boundary clip and the air
//!   filter keep a recorded lifted link. Measured against HEAD 4335ef3a0 by
//!   an A/B run: no fresh arm moved; HEAD itself showed the 46 known rows.
//!   The bless also takes 13 known fields that lie in these arms and fields
//!   (this change moved them again); 33 known rows remain, none owned here.
//! - Entry feeds in the plan, Stage 2 (2026-12-20, lead brief): field-only
//!   bless of `moves_hash` (27 arms) and `gcode_hash` (41 arms). The
//!   generation stage of `EntryFeedRule` lowers the lap ladders, the
//!   feedopt ramps and helices and the vertical fed links to the plunge or
//!   ramp feed. Only F values move: `planning/multitool_2026-11-26/
//!   entry_feeds_stage2/diff_golden.py` compares the programs and the moves
//!   before and after. The fields of the 36 known rows (`pencil/rest` and
//!   four `unified_finish` arms) are not blessed.
//! - Entry feeds in the plan, Stage 4 (2026-12-20, lead ruling): field-only
//!   bless of `moves_hash` and `gcode_hash` of `adaptive/each_face` and
//!   `adaptive/fresh`. Reason: ramp feed held before smoothing. Feed
//!   optimisation reads `EntryFeedRule` before `smooth_feed_rates`, so the
//!   cuts after a helix climb from the ramp feed. Only F values move, each
//!   down: `planning/multitool_2026-11-26/entry_feeds_stage4/
//!   diff_golden_stage4.py`. The 36 known rows are not blessed.
//! - G-SEEDRING (2026-12-20, lead ruling): field-only bless of the 7 arms
//!   `scallop/{fresh,rest,continuous_flipped,iso_field,iso_field_rest}`
//!   (`gcode_hash`, `linear_count`, `move_count`, `moves_hash`,
//!   `spans_hash`) and `scallop/{regions,regions_rest}` (those fields plus
//!   `bbox_max`, `bbox_min`, `cutting_length_mm`, `rapid_count`,
//!   `rapid_length_mm`). Reason: seed ring through the one sample bound,
//!   gouge fix 2026-12-20 (`FlattenPolicy::apply_sample_bound`). Each new
//!   fed target is at most 1e-3 mm under the drop-cutter tip of the cap:
//!   `planning/territory_finish_2026-12-20/seedring_fix/diff_golden.py`.
//!   The 36 known rows are not blessed.
//! - G-SEEDEDGE (2026-12-20, lead ruling option A): field-only bless of
//!   `scallop/{regions,regions_rest}` (`arc_count`, `bbox_max`,
//!   `cutting_length_mm`, `gcode_hash`, `linear_count`, `move_count`,
//!   `moves_hash`, `rapid_count`, `rapid_length_mm`, `span_count`,
//!   `spans_hash`). Reason: a seed ring skips the half-open region test,
//!   so the top and right edges of the region are cut. Each new target is
//!   on the region rectangle and each new fed target is at most 1e-3 mm
//!   under the drop-cutter tip (same `diff_golden.py`). Option A also
//!   moves 5 `unified_finish` arms: none is blessed. The known rows of
//!   `claims`, `fresh`, `no_c2_no_hookup` and `rest` now also hold the
//!   option A change (and new rows: `rapid_count` of each, plus
//!   `cutting_length_mm`, `gcode_hash`, `moves_hash` of `rest`).
//!   These 7 join the 36 known rows: 43 known rows.
//! - G-SEEDEDGE (2026-12-20, lead ruling): field-only bless of
//!   `unified_finish/claims_rest_clip` (`cutting_length_mm`, `gcode_hash`,
//!   `linear_count`, `move_count`, `moves_hash`, `rapid_count`,
//!   `rapid_length_mm`, `span_count`, `spans_hash`). Reason: option A cuts
//!   the seed edges of its scallop band regions. No new fed target is under
//!   the drop-cutter tip (`seedring_fix/diff_golden.py`, `ARM=surface`), and
//!   `seedring_fix/classify_lower.py` finds no move target lower than
//!   before and no lower sample on a changed segment away from a skipped
//!   seed edge.
//!
//! `RS_CAM_OPGOLDEN_DUMP_GCODE=<dir>` writes the program of each arm into
//! `<dir>/<op>__<arm>.nc`. Use it to show that a change of `gcode_hash`
//! changes only header lines: dump before and after the change, then diff.
//! With the same switch, `every_arm_obeys_the_entry_feed_rule` writes the
//! rule and the moves of each arm into `<dir>/<op>__<arm>.moves.tsv`.
//!
//! # The entry feed rule
//!
//! `every_arm_obeys_the_entry_feed_rule` generates every arm again and
//! checks each fed move against `EntryFeedRule::limit` (O1 and the ramp
//! rule). Its arm table and session path are the ones above.
//!
//! ```text
//! cargo test -p rs_cam_core -q --test every_op_keeps_its_toolpath_g_opgolden
//! RS_CAM_BLESS_OPGOLDEN=1 cargo test -p rs_cam_core -q --test every_op_keeps_its_toolpath_g_opgolden
//! RS_CAM_BLESS_OPGOLDEN_FIELDS=gcode_hash cargo test -p rs_cam_core -q --test every_op_keeps_its_toolpath_g_opgolden
//! ```

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
#![expect(
    clippy::print_stderr,
    reason = "The per-field diff and the bless notice ARE the record."
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use common::op_fixtures::{
    CaseSpec, Fixture, Frame, Golden, Prior, case_session, run_prior, unknown_intents,
};
use rayon::prelude::*;
use rs_cam_core::compute::catalog::{OperationConfig, OperationType, RestUse};
use rs_cam_core::compute::config::{
    BoundaryConfig, BoundaryContainment, BoundarySource, StockSource,
};
use rs_cam_core::compute::floor::Floor;
use rs_cam_core::compute::operation_configs::{
    Adaptive3dEntryStyle, ClearingStrategy, DrillCycleType, OpenPaths, PocketPattern,
    ProjectCurveDirection, ProjectCurveProjection, ProjectCurveSide, RegionOrdering,
    SpiralDirection,
};
use rs_cam_core::finish::pencil::PencilDetector;
use rs_cam_core::finish::unified_finish::ClaimsReference;
use rs_cam_core::ids::ModelId;
use rs_cam_core::ops::profile::ProfileSide;
use rs_cam_core::ops::trace_path::TraceCompensation;
use rs_cam_core::selection::{MatchKey, Selection, SelectionEdit};
use rs_cam_core::session::{
    AddModelArgs, Command, EditSelectionArgs, ProjectSession, SelectionTarget,
    SetBoundaryConfigArgs, SetToolpathModelArgs,
};
use rs_cam_core::toolpath::MoveIntent;

/// The environment switch that rewrites the golden file.
const BLESS_ENV: &str = "RS_CAM_BLESS_OPGOLDEN";

/// The environment switch of a field-only bless: a comma list of field
/// names. It writes only those fields from the generated record into the
/// stored record of each arm and keeps every other stored value. With
/// [`BLESS_ARMS_ENV`] it writes only the named arms.
const BLESS_FIELDS_ENV: &str = "RS_CAM_BLESS_OPGOLDEN_FIELDS";

/// A comma list of `op/arm` keys for [`BLESS_FIELDS_ENV`]. Without it the
/// field-only bless writes every arm.
const BLESS_ARMS_ENV: &str = "RS_CAM_BLESS_OPGOLDEN_ARMS";

/// A directory: the test writes the program of each arm there, one file per
/// arm. An instrument for a header-only proof; the compare ignores it.
const DUMP_ENV: &str = "RS_CAM_OPGOLDEN_DUMP_GCODE";

// ── Cases ───────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Fresh,
    Rest,
}

/// A change to an op's default parameters.
type Tweak = fn(&mut OperationConfig);

/// One generated toolpath: an op, an arm name, a parameter change, a
/// stock source and the boundary.
#[derive(Clone, Copy)]
struct Case {
    op: OperationType,
    arm: &'static str,
    tweak: Tweak,
    source: Source,
    /// True: a selection boundary of [`REGION_RECT`] (W6.3.0; P2.5 moved
    /// the `ModelOutline` boundary onto `BoundarySource::Selection` with no
    /// change of output).
    regions: bool,
    /// The setup of the op (W6.5.0: the flipped Project Curve arm).
    frame: Frame,
    /// The curve the op projects (W6.5.0).
    curve: CurveModel,
}

impl Case {
    fn key(&self) -> String {
        format!("{}/{}", self.op.kind_str(), self.arm)
    }
}

fn no_tweak(_: &mut OperationConfig) {}

fn pocket_zigzag(op: &mut OperationConfig) {
    let OperationConfig::Pocket(cfg) = op else {
        unreachable!("pocket arm on a non-pocket op")
    };
    cfg.pattern = PocketPattern::Zigzag;
}

fn profile_inside(op: &mut OperationConfig) {
    let OperationConfig::Profile(cfg) = op else {
        unreachable!("profile arm on a non-profile op")
    };
    cfg.side = ProfileSide::Inside;
}

fn scallop_continuous(op: &mut OperationConfig) {
    let OperationConfig::Scallop(cfg) = op else {
        unreachable!("scallop arm on a non-scallop op")
    };
    cfg.continuous = !cfg.continuous;
}

fn drill_simple_cycle(op: &mut OperationConfig) {
    let OperationConfig::Drill(cfg) = op else {
        unreachable!("drill arm on a non-drill op")
    };
    cfg.cycle = DrillCycleType::Simple;
}

/// An active slope band: only the cap's mid slopes.
fn drop_cutter_slope_band(op: &mut OperationConfig) {
    let OperationConfig::DropCutter(cfg) = op else {
        unreachable!("drop cutter arm on another op")
    };
    cfg.slope_from = 20.0;
    cfg.slope_to = 60.0;
}

/// The link stage on (`hookup_mm > 0`).
fn drop_cutter_hookup(op: &mut OperationConfig) {
    let OperationConfig::DropCutter(cfg) = op else {
        unreachable!("drop cutter arm on another op")
    };
    cfg.hookup_mm = DROP_CUTTER_HOOKUP_MM;
}

/// The slope band splits each row at the flat cap top, and the link
/// stage joins the two runs over it.
fn drop_cutter_slope_band_hookup(op: &mut OperationConfig) {
    drop_cutter_slope_band(op);
    drop_cutter_hookup(op);
}

fn scallop_iso_field(op: &mut OperationConfig) {
    let OperationConfig::Scallop(cfg) = op else {
        unreachable!("scallop arm on a non-scallop op")
    };
    cfg.iso_field = true;
}

/// W6.4.0: the claims pipeline on (the crease detector and node).
fn unified_claims(op: &mut OperationConfig) {
    let OperationConfig::UnifiedFinish(cfg) = op else {
        unreachable!("unified arm on another op")
    };
    cfg.pencil_claims = true;
}

/// W6.4.0: the claims pipeline against the machined stock, with the S4
/// territory clip.
fn unified_claims_rest_clip(op: &mut OperationConfig) {
    unified_claims(op);
    let OperationConfig::UnifiedFinish(cfg) = op else {
        unreachable!("unified arm on another op")
    };
    cfg.claims_reference = ClaimsReference::MachinedStock;
    cfg.territory_clip = true;
}

/// W6.4.0: no C2 monotone cells and no intra-region link stage.
fn unified_no_c2_no_hookup(op: &mut OperationConfig) {
    let OperationConfig::UnifiedFinish(cfg) = op else {
        unreachable!("unified arm on another op")
    };
    cfg.monotone_cell_decomposition = false;
    cfg.intra_region_hookup_mm = 0.0;
}

fn pencil_rest_depth(op: &mut OperationConfig) {
    let OperationConfig::Pencil(cfg) = op else {
        unreachable!("pencil arm on another op")
    };
    cfg.detector = PencilDetector::RestDepth;
}

fn pencil_curvature(op: &mut OperationConfig) {
    let OperationConfig::Pencil(cfg) = op else {
        unreachable!("pencil arm on another op")
    };
    cfg.detector = PencilDetector::Curvature;
}

/// W6.4.6: the link stage of Steep and Shallow on.
fn steep_shallow_hookup(op: &mut OperationConfig) {
    let OperationConfig::SteepShallow(cfg) = op else {
        unreachable!("steep and shallow arm on another op")
    };
    cfg.hookup_mm = STEEP_SHALLOW_HOOKUP_MM;
}

fn spiral_outside_in(op: &mut OperationConfig) {
    let OperationConfig::SpiralFinish(cfg) = op else {
        unreachable!("spiral arm on another op")
    };
    cfg.direction = SpiralDirection::OutsideIn;
}

fn ramp_bottom_up(op: &mut OperationConfig) {
    let OperationConfig::RampFinish(cfg) = op else {
        unreachable!("ramp arm on another op")
    };
    cfg.order_bottom_up = true;
}

/// Removal step R1 (`integration/removal_design.md` §1.5): By Area order
/// and a helix entry on Contour Parallel. The By Area and helix coverage of
/// `by_area_helix_spiral` stayed when ContourSpiral left (R2).
fn adaptive3d_by_area_helix_cp(op: &mut OperationConfig) {
    let OperationConfig::Adaptive3d(cfg) = op else {
        unreachable!("adaptive3d arm on another op")
    };
    cfg.region_ordering = RegionOrdering::ByArea;
    cfg.entry_style = Adaptive3dEntryStyle::Helix;
    cfg.clearing_strategy = ClearingStrategy::ContourParallel;
}

/// Removal step R1: a ramp entry on Geodesic Adaptive. The ramp coverage of
/// `ramp_agent` stayed when AgentSearch left (R2).
fn adaptive3d_ramp_geodesic(op: &mut OperationConfig) {
    let OperationConfig::Adaptive3d(cfg) = op else {
        unreachable!("adaptive3d arm on another op")
    };
    cfg.entry_style = Adaptive3dEntryStyle::Ramp;
    cfg.clearing_strategy = ClearingStrategy::GeodesicAdaptive;
}

/// W6.5.0: radius compensation inside the closed fixture curve.
fn project_curve_side_inside(op: &mut OperationConfig) {
    let OperationConfig::ProjectCurve(cfg) = op else {
        unreachable!("project curve arm on another op")
    };
    cfg.side = ProjectCurveSide::Inside;
}

/// W6.5.0: the point projection.
fn project_curve_point(op: &mut OperationConfig) {
    let OperationConfig::ProjectCurve(cfg) = op else {
        unreachable!("project curve arm on another op")
    };
    cfg.projection = ProjectCurveProjection::Point;
}

/// W6.5.0: the link stage of Project Curve on (`chain_distance_mm`).
fn project_curve_chained(op: &mut OperationConfig) {
    let OperationConfig::ProjectCurve(cfg) = op else {
        unreachable!("project curve arm on another op")
    };
    cfg.chain_distance_mm = PROJECT_CURVE_CHAIN_MM;
}

/// W6.5.0: projection from below.
fn project_curve_from_below(op: &mut OperationConfig) {
    let OperationConfig::ProjectCurve(cfg) = op else {
        unreachable!("project curve arm on another op")
    };
    cfg.direction = ProjectCurveDirection::FromBelow;
}

/// The Project Curve link-stage cap (mm) of the `split_chained` arm. It is
/// wider than each gap of [`split_curve_model`] (1 mm and 2 mm).
const PROJECT_CURVE_CHAIN_MM: f64 = 3.0;

/// The curve a Project Curve case projects, or the faces an `each_face`
/// case cuts.
#[derive(Clone, Copy)]
enum CurveModel {
    /// The fixture curve (`common::op_fixtures::curve_model`).
    Fixture,
    /// [`split_curve_model`]: three open curves (the link stage).
    Split,
    /// [`square_curve_model`]: one closed square (the side compensation).
    Square,
    /// P3.5: `common::op_fixtures::each_face_model` (mirrored on a flipped
    /// setup), with both faces picked ([`use_faces`]).
    Faces,
    /// P6.5: `common::op_fixtures::hole_model` (design 6), the hole fit of
    /// a Drill.
    Holes,
    /// P6.4: [`open_l_model`], one open L on the flat board (Pocket with
    /// Extend to stock).
    OpenL,
}

/// P3.5: the floor "each picked face", depth 0: each face is its own
/// floor.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "test: an unexpected variant panics"
)]
fn each_face(op: &mut OperationConfig) {
    let floor = Floor::EachFace { depth: 0.0 };
    match op {
        OperationConfig::Pocket(cfg) => cfg.floor = floor,
        OperationConfig::Zigzag(cfg) => cfg.floor = floor,
        OperationConfig::Profile(cfg) => cfg.floor = floor,
        OperationConfig::Adaptive(cfg) => cfg.floor = floor,
        _ => unreachable!("an each_face arm on an op with no P3.5 floor"),
    }
}

/// The P3.5 arms (and the P3.6 Adaptive 2D arm): op, arm, frame. All on
/// fresh stock, on [`CurveModel::Faces`].
const P35_CASES: &[(OperationType, &str, Frame)] = &[
    (OperationType::Pocket, "each_face", Frame::TopUp),
    (OperationType::Zigzag, "each_face", Frame::TopUp),
    (OperationType::Profile, "each_face", Frame::TopUp),
    (OperationType::Pocket, "each_face_flipped", Frame::Flipped),
    (OperationType::Adaptive, "each_face", Frame::TopUp),
];

/// Cut the faces of `each_face_model` with toolpath `index`: bind the
/// model (mirrored on a flipped setup) and pick both faces.
fn use_faces(session: &mut ProjectSession, index: usize, frame: Frame) {
    let model = match frame {
        Frame::TopUp => common::op_fixtures::each_face_model(),
        Frame::Flipped => common::op_fixtures::mirrored_model(
            common::op_fixtures::each_face_model(),
            &common::op_fixtures::flat_stock(),
        ),
    };
    let picks: Vec<MatchKey> = model.items.iter().map(|item| item.key().clone()).collect();
    use_curve(session, index, model);
    let _ = session
        .apply(Command::EditSelection(EditSelectionArgs {
            index,
            target: SelectionTarget::Op,
            edit: SelectionEdit::Replace(Box::new(Selection::from_picks(picks))),
        }))
        .expect("pick both faces");
}

/// The W6.5.0 arms: op, arm, tweak, frame, curve. All on fresh stock.
const W650_CASES: &[(OperationType, &str, Tweak, Frame, CurveModel)] = &[
    (
        OperationType::Adaptive3d,
        "by_area_helix_cp",
        adaptive3d_by_area_helix_cp,
        Frame::TopUp,
        CurveModel::Fixture,
    ),
    (
        OperationType::Adaptive3d,
        "ramp_geodesic",
        adaptive3d_ramp_geodesic,
        Frame::TopUp,
        CurveModel::Fixture,
    ),
    (
        OperationType::ProjectCurve,
        "square",
        no_tweak,
        Frame::TopUp,
        CurveModel::Square,
    ),
    (
        OperationType::ProjectCurve,
        "side_inside",
        project_curve_side_inside,
        Frame::TopUp,
        CurveModel::Square,
    ),
    (
        OperationType::ProjectCurve,
        "point",
        project_curve_point,
        Frame::TopUp,
        CurveModel::Fixture,
    ),
    (
        OperationType::ProjectCurve,
        "split",
        no_tweak,
        Frame::TopUp,
        CurveModel::Split,
    ),
    (
        OperationType::ProjectCurve,
        "split_chained",
        project_curve_chained,
        Frame::TopUp,
        CurveModel::Split,
    ),
    (
        OperationType::ProjectCurve,
        "from_below_topup",
        project_curve_from_below,
        Frame::TopUp,
        CurveModel::Fixture,
    ),
    (
        OperationType::ProjectCurve,
        "from_below_flipped",
        project_curve_from_below,
        Frame::Flipped,
        CurveModel::Fixture,
    ),
];

/// P6.2: Trace offset to the left of each drawn open curve.
fn trace_left(op: &mut OperationConfig) {
    let OperationConfig::Trace(cfg) = op else {
        unreachable!("trace arm on another op")
    };
    cfg.compensation = TraceCompensation::Left;
}

/// P6.2: Trace offset to the right of each drawn open curve.
fn trace_right(op: &mut OperationConfig) {
    let OperationConfig::Trace(cfg) = op else {
        unreachable!("trace arm on another op")
    };
    cfg.compensation = TraceCompensation::Right;
}

/// The P6.2 arms: op, arm, tweak, frame, curve. All on fresh stock, on the
/// three open curves of [`split_curve_model`] (the open offset kernel).
const P62_CASES: &[(OperationType, &str, Tweak, Frame, CurveModel)] = &[
    (
        OperationType::Trace,
        "left_open",
        trace_left,
        Frame::TopUp,
        CurveModel::Split,
    ),
    (
        OperationType::Trace,
        "right_open",
        trace_right,
        Frame::TopUp,
        CurveModel::Split,
    ),
];

/// P6.3: Profile with side `On` (the tool centre on the line).
fn profile_on(op: &mut OperationConfig) {
    let OperationConfig::Profile(cfg) = op else {
        unreachable!("profile arm on another op")
    };
    cfg.side = ProfileSide::On;
}

/// The P6.3 arms: Profile `On` on the three open curves of
/// [`split_curve_model`] and on the closed square of
/// [`square_curve_model`]. Fresh stock.
const P63_CASES: &[(OperationType, &str, Tweak, Frame, CurveModel)] = &[
    (
        OperationType::Profile,
        "on_open",
        profile_on,
        Frame::TopUp,
        CurveModel::Split,
    ),
    (
        OperationType::Profile,
        "on_closed",
        profile_on,
        Frame::TopUp,
        CurveModel::Square,
    ),
];

/// The P6.5 arm: a Drill with the registry tool (an end mill of 6.35 mm)
/// over `common::op_fixtures::hole_model`. Fresh stock.
const P65_CASES: &[(OperationType, &str, Tweak, Frame, CurveModel)] = &[(
    OperationType::Drill,
    "fit_mixed",
    no_tweak,
    Frame::TopUp,
    CurveModel::Holes,
)];

/// P6.6: a Bore with a finish allowance (a rough helix at `r - a`, then a
/// floor turn and a helix up the wall at `r`).
fn bore_finish_pass(op: &mut OperationConfig) {
    let OperationConfig::Bore(cfg) = op else {
        unreachable!("bore arm on another op")
    };
    cfg.finish_allowance = BORE_FINISH_ALLOWANCE_MM;
}

/// The finish allowance (mm) of the `bore/finish_pass` arm: below the
/// tool-centre radius (10 - 6.35) / 2 = 1.825 mm of the 10 mm circle.
const BORE_FINISH_ALLOWANCE_MM: f64 = 0.5;

/// The P6.6 arms beyond `bore/fresh` and `bore/rest`: op, arm, tweak,
/// frame, curve. Fresh stock, on `common::op_fixtures::hole_model` (the
/// Bore fixture of `case_session`, L-16).
const P66_CASES: &[(OperationType, &str, Tweak, Frame, CurveModel)] = &[(
    OperationType::Bore,
    "finish_pass",
    bore_finish_pass,
    Frame::TopUp,
    CurveModel::Fixture,
)];

/// P6.4 (ruling O-2): a Pocket that extends each open path to the stock
/// and cuts the area on its left.
fn pocket_extend_left(op: &mut OperationConfig) {
    let OperationConfig::Pocket(cfg) = op else {
        unreachable!("pocket arm on another op")
    };
    cfg.open_paths = OpenPaths::ExtendLeft;
}

/// The P6.4 arm: a Pocket with Extend to stock (left) on the open L of
/// [`open_l_model`]. Fresh stock.
const P64_CASES: &[(OperationType, &str, Tweak, Frame, CurveModel)] = &[(
    OperationType::Pocket,
    "extend_open",
    pocket_extend_left,
    Frame::TopUp,
    CurveModel::OpenL,
)];

/// One open L on the flat board (X -30 to 30, Y -20 to 20): north from
/// (-10, -5) to (-10, 8), then east to (15, 8). Its start ray goes south
/// and its end ray goes east, so the area on its left is the north-west
/// part of the board.
fn open_l_model() -> rs_cam_core::session::LoadedModel {
    use rs_cam_core::geo::P2;
    use rs_cam_core::polygon::Polygon2;
    common::session::polygon_model(
        vec![Polygon2::open_path(vec![
            P2::new(-10.0, -5.0),
            P2::new(-10.0, 8.0),
            P2::new(15.0, 8.0),
        ])],
        "opgolden_open_l",
    )
}

/// Three open curves over the cap, with gaps of 1 mm and 2 mm between
/// them. Each curve is one chain, so the link stage has two gaps to join.
fn split_curve_model() -> rs_cam_core::session::LoadedModel {
    use rs_cam_core::geo::P2;
    use rs_cam_core::polygon::Polygon2;
    common::session::polygon_model(
        vec![
            Polygon2::open_path(vec![P2::new(-7.0, -2.0), P2::new(-2.0, 2.0)]),
            Polygon2::open_path(vec![P2::new(-1.0, 2.0), P2::new(3.0, -2.0)]),
            Polygon2::open_path(vec![P2::new(5.0, -2.0), P2::new(7.0, 2.0)]),
        ],
        "opgolden_split_curve",
    )
}

/// One closed 8 mm square over the cap.
fn square_curve_model() -> rs_cam_core::session::LoadedModel {
    common::session::polygon_model(
        vec![common::op_fixtures::rectangle(-4.0, -4.0, 4.0, 4.0)],
        "opgolden_square_curve",
    )
}

/// Project `model` with toolpath `index`.
fn use_curve(session: &mut ProjectSession, index: usize, model: rs_cam_core::session::LoadedModel) {
    let model_id = session
        .apply(Command::AddModel(AddModelArgs {
            model: Box::new(model),
        }))
        .expect("add the curve model")
        .created
        .expect("the add reports the model id");
    let _ = session
        .apply(Command::SetToolpathModel(SetToolpathModelArgs {
            index,
            model_id: rs_cam_core::ids::ModelId::from_raw(model_id),
        }))
        .expect("bind the curve model");
}

/// The Drop Cutter link-stage cap (mm) of the `hookup` arms. It is wider
/// than the flat cap top that the slope band leaves out (slope below 20
/// degrees: radius `R sin 20` = 3.4 mm), so the stage can join a row over it.
const DROP_CUTTER_HOOKUP_MM: f64 = 10.0;

/// The Steep and Shallow link-stage cap (mm) of the `rest_hookup` arm: the
/// Drop Cutter cap, so the two raster families link on one rule.
const STEEP_SHALLOW_HOOKUP_MM: f64 = DROP_CUTTER_HOOKUP_MM;

/// The boundary rectangle `[x0, y0, x1, y1]` (mm) of the `regions` arms.
/// It is off centre and cuts through the cap (foot radius about 9.2 mm),
/// so a kernel keeps only a part of the cap.
const REGION_RECT: [f64; 4] = [-12.0, -10.0, 5.0, 9.0];

/// The height-field ops whose territory is a region set (W6.3.0). Each
/// gets a `regions` arm.
const REGION_OPS: &[OperationType] = &[
    OperationType::DropCutter,
    OperationType::Scallop,
    OperationType::HorizontalFinish,
    OperationType::RadialFinish,
    OperationType::SpiralFinish,
    OperationType::RampFinish,
];

/// The ops whose adapter reads the remaining stock today
/// (`Prepared::territory` in `compute/execute/`): Pocket, Zigzag, Profile,
/// Trace, Face and 2D Adaptive (`clearing_2d.rs`, the Layered rest rules
/// of W3.4), Chamfer (`curve_engrave.rs`, the Layered level skip of W3.5),
/// Drill (`drilling.rs`, the stock column of D8), Bore (`bore.rs`, the
/// stock column over the circle, P6.6), Adaptive3d,
/// Pencil and Unified Finish (`finish_3d.rs`), the raster link stage of
/// Drop Cutter and Scallop, the contour filter of Waterline
/// (`finish_raster.rs`, W6.1), Project Curve (`curve_engrave.rs`), and the
/// contour filter of both halves of Steep and Shallow (`finish_3d.rs`,
/// W6.4.6). Each is an op whose `Capabilities::rest_use` is not
/// `RestUse::None`.
const REST_READERS: &[OperationType] = &[
    OperationType::Pocket,
    OperationType::Zigzag,
    OperationType::Profile,
    OperationType::Trace,
    OperationType::Face,
    OperationType::Chamfer,
    OperationType::Drill,
    OperationType::Bore,
    OperationType::Adaptive,
    OperationType::Adaptive3d,
    OperationType::Pencil,
    OperationType::UnifiedFinish,
    OperationType::DropCutter,
    OperationType::Scallop,
    OperationType::Waterline,
    OperationType::ProjectCurve,
    OperationType::SteepShallow,
];

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = OperationType::ALL
        .iter()
        .map(|&op| Case {
            op,
            arm: "fresh",
            tweak: no_tweak,
            source: Source::Fresh,
            regions: false,
            frame: Frame::TopUp,
            curve: CurveModel::Fixture,
        })
        .collect();
    let variants: [(OperationType, &'static str, Tweak, Source, bool); 20] = [
        (
            OperationType::Pocket,
            "zigzag",
            pocket_zigzag,
            Source::Fresh,
            false,
        ),
        (
            OperationType::Profile,
            "inside",
            profile_inside,
            Source::Fresh,
            false,
        ),
        (
            OperationType::Scallop,
            "continuous_flipped",
            scallop_continuous,
            Source::Fresh,
            false,
        ),
        (
            OperationType::Drill,
            "simple_cycle",
            drill_simple_cycle,
            Source::Fresh,
            false,
        ),
        // W6.3.0: the non-default arms of the height-field ops.
        (
            OperationType::DropCutter,
            "slope_band",
            drop_cutter_slope_band,
            Source::Fresh,
            false,
        ),
        (
            OperationType::DropCutter,
            "slope_band_hookup",
            drop_cutter_slope_band_hookup,
            Source::Fresh,
            false,
        ),
        (
            OperationType::DropCutter,
            "regions_hookup_rest",
            drop_cutter_hookup,
            Source::Rest,
            true,
        ),
        (
            OperationType::Scallop,
            "iso_field",
            scallop_iso_field,
            Source::Fresh,
            false,
        ),
        // D1: the iso field over the remaining stock reads the one link
        // ceiling (ruling R1).
        (
            OperationType::Scallop,
            "iso_field_rest",
            scallop_iso_field,
            Source::Rest,
            false,
        ),
        (
            OperationType::Scallop,
            "regions_rest",
            no_tweak,
            Source::Rest,
            true,
        ),
        (
            OperationType::SpiralFinish,
            "outside_in",
            spiral_outside_in,
            Source::Fresh,
            false,
        ),
        (
            OperationType::RampFinish,
            "bottom_up",
            ramp_bottom_up,
            Source::Fresh,
            false,
        ),
        // W6.4.0: the composed-surface ops and the rest detector stage.
        (
            OperationType::UnifiedFinish,
            "claims",
            unified_claims,
            Source::Fresh,
            false,
        ),
        (
            OperationType::UnifiedFinish,
            "claims_rest_clip",
            unified_claims_rest_clip,
            Source::Rest,
            false,
        ),
        (
            OperationType::UnifiedFinish,
            "no_c2_no_hookup",
            unified_no_c2_no_hookup,
            Source::Fresh,
            false,
        ),
        (
            OperationType::Pencil,
            "rest_depth",
            pencil_rest_depth,
            Source::Fresh,
            false,
        ),
        (
            OperationType::Pencil,
            "rest_depth_rest",
            pencil_rest_depth,
            Source::Rest,
            false,
        ),
        (
            OperationType::Pencil,
            "curvature",
            pencil_curvature,
            Source::Fresh,
            false,
        ),
        // W6.4.6: Steep and Shallow over the remaining stock in a region
        // (its `rest` arm is a `REST_READERS` arm), and its link stage over
        // the remaining stock.
        (
            OperationType::SteepShallow,
            "rest_regions",
            no_tweak,
            Source::Rest,
            true,
        ),
        (
            OperationType::SteepShallow,
            "rest_hookup",
            steep_shallow_hookup,
            Source::Rest,
            false,
        ),
    ];
    for (op, arm, tweak, source, regions) in variants {
        cases.push(Case {
            op,
            arm,
            tweak,
            source,
            regions,
            frame: Frame::TopUp,
            curve: CurveModel::Fixture,
        });
    }
    for (op, arm, tweak, frame, curve) in W650_CASES
        .iter()
        .chain(P62_CASES)
        .chain(P63_CASES)
        .chain(P65_CASES)
        .chain(P66_CASES)
        .chain(P64_CASES)
    {
        cases.push(Case {
            op: *op,
            arm,
            tweak: *tweak,
            source: Source::Fresh,
            regions: false,
            frame: *frame,
            curve: *curve,
        });
    }
    for (op, arm, frame) in P35_CASES {
        cases.push(Case {
            op: *op,
            arm,
            tweak: each_face,
            source: Source::Fresh,
            regions: false,
            frame: *frame,
            curve: CurveModel::Faces,
        });
    }
    for &op in REGION_OPS {
        cases.push(Case {
            op,
            arm: "regions",
            tweak: no_tweak,
            source: Source::Fresh,
            regions: true,
            frame: Frame::TopUp,
            curve: CurveModel::Fixture,
        });
    }
    for &op in REST_READERS {
        cases.push(Case {
            op,
            arm: "rest",
            tweak: no_tweak,
            source: Source::Rest,
            regions: false,
            frame: Frame::TopUp,
            curve: CurveModel::Fixture,
        });
    }
    cases
}

/// Put the `regions` boundary on toolpath `index`: a polygon model of
/// [`REGION_RECT`] and a selection boundary on its closed shapes, `Center`
/// containment. A selection boundary fills the region set of the op
/// (`pre_boundary_regions`).
fn add_region_boundary(session: &mut ProjectSession, index: usize) {
    let [x0, y0, x1, y1] = REGION_RECT;
    let model = common::session::polygon_model(
        vec![common::op_fixtures::rectangle(x0, y0, x1, y1)],
        "opgolden_regions",
    );
    let model_id = session
        .apply(Command::AddModel(AddModelArgs {
            model: Box::new(model),
        }))
        .expect("add the region model")
        .created
        .expect("the add reports the model id");
    let _ = session
        .apply(Command::SetBoundaryConfig(SetBoundaryConfigArgs {
            index,
            boundary: BoundaryConfig {
                enabled: true,
                source: BoundarySource::Selection {
                    selection: Selection::closed_shapes_of(ModelId::from_raw(model_id)),
                    holes: false,
                },
                containment: BoundaryContainment::Center,
                offset: 0.0,
            },
        }))
        .expect("set the region boundary");
}

/// One generated case: its fingerprint and the count of its moves with
/// `MoveIntent::Unknown` (B11).
struct Generated {
    golden: Golden,
    unknown_intents: usize,
}

/// Generate one case and fingerprint it. A refusal is a result too: a
/// refactor must not change it.
fn run(case: &Case) -> Generated {
    let (mut session, index) = case_ready(case);
    let cancel = AtomicBool::new(false);
    let generated = match session.generate_toolpath(index, &cancel) {
        Ok(result) => Generated {
            golden: Golden::of(result.annotated()),
            unknown_intents: unknown_intents(result.toolpath()),
        },
        Err(e) => {
            return Generated {
                golden: Golden::refused(&e.to_string()),
                unknown_intents: 0,
            };
        }
    };
    with_gcode_hash(generated, &session, &case.key())
}

/// The session of one case, ready to generate: the op with its tweak, the
/// boundary, the curve model and (a rest arm) the simulated prior op.
/// Returns the session and the index of the case op.
fn case_ready(case: &Case) -> (ProjectSession, usize) {
    let mut op = OperationConfig::new_default(case.op);
    (case.tweak)(&mut op);
    let rest = case.source == Source::Rest;
    let (mut session, index) = case_session(CaseSpec {
        name: &case.key(),
        op,
        prior: if rest { Prior::RestPrior } else { Prior::None },
        stock_source: if rest {
            StockSource::FromRemainingStock
        } else {
            StockSource::Fresh
        },
        frame: case.frame,
        fixture: Fixture::Standard,
        tool: None,
    });
    if case.regions {
        add_region_boundary(&mut session, index);
    }
    match case.curve {
        CurveModel::Fixture => {}
        CurveModel::Split => use_curve(&mut session, index, split_curve_model()),
        CurveModel::Square => use_curve(&mut session, index, square_curve_model()),
        CurveModel::Faces => use_faces(&mut session, index, case.frame),
        CurveModel::Holes => use_curve(&mut session, index, common::op_fixtures::hole_model()),
        CurveModel::OpenL => use_curve(&mut session, index, open_l_model()),
    }
    if rest {
        run_prior(&mut session);
    }
    (session, index)
}

/// Feeds contract P3 (D4): add the hash of the program that the session
/// export door writes. The door is `export_gcode_checked` with no
/// simulation trace: the K6 warning header, the post of the session and
/// the rapid rewrite are in the bytes. A rest arm also exports its prior
/// op. A change of a move intent or a span label keeps this hash; a change
/// of a G-code byte moves it.
fn with_gcode_hash(mut generated: Generated, session: &ProjectSession, key: &str) -> Generated {
    let hash = match session.export_gcode_checked(None) {
        Ok(exported) => {
            if let Some(dir) = std::env::var_os(DUMP_ENV) {
                let path = PathBuf::from(dir).join(format!("{}.nc", key.replace('/', "__")));
                std::fs::write(&path, &exported.gcode).expect("write the dumped program");
            }
            format!("{:016x}", common::fingerprint::fnv1a_debug(&exported.gcode))
        }
        Err(e) => format!("err: {e}"),
    };
    generated.golden.gcode_hash = Some(hash);
    generated
}

/// The non-default arms W6.3.0 added (the `regions*` arms are found by
/// their boundary).
const W630_ARMS: &[&str] = &[
    "slope_band",
    "slope_band_hookup",
    "iso_field",
    "outside_in",
    "bottom_up",
];

/// The non-default arms W6.4.0 added: the composed-surface ops (Unified
/// Finish) and the rest detector stage (Pencil).
const W640_ARMS: &[&str] = &[
    "claims",
    "claims_rest_clip",
    "no_c2_no_hookup",
    "rest_depth",
    "rest_depth_rest",
    "curvature",
];

// ── The golden file ─────────────────────────────────────────────────────

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/op_golden_g_opgolden.toml")
}

const GOLDEN_HEADER: &str = "\
# G-OPGOLDEN: blessed toolpath fingerprints of every operation.
# Written by tests/every_op_keeps_its_toolpath_g_opgolden.rs with
# RS_CAM_BLESS_OPGOLDEN=1. Do not edit by hand. Re-bless only the ops a
# change names on purpose, and say so in the commit body.

";

fn write_golden(actual: &BTreeMap<String, Golden>) {
    let body = toml::to_string(actual).expect("the goldens serialize");
    std::fs::write(golden_path(), format!("{GOLDEN_HEADER}{body}")).expect("write the goldens");
}

/// A field-only bless: write the named fields of `actual` into the stored
/// records and keep every other stored value. Returns one line per written
/// `op/arm  field`. An arm that is not stored is not written.
fn bless_fields(
    actual: &BTreeMap<String, Golden>,
    fields: &BTreeSet<String>,
    arms: Option<&BTreeSet<String>>,
) -> Vec<String> {
    let mut stored = read_golden();
    let mut written = Vec::new();
    for (key, new) in actual {
        if arms.is_some_and(|arms| !arms.contains(key)) {
            continue;
        }
        let Some(old) = stored.get_mut(key) else {
            continue;
        };
        let new_v = toml::Value::try_from(new).expect("a table");
        let mut old_v = toml::Value::try_from(&*old).expect("a table");
        let (Some(new_t), Some(old_t)) = (new_v.as_table(), old_v.as_table_mut()) else {
            unreachable!("a struct serializes to a table")
        };
        for field in fields {
            let before = old_t.get(field).cloned();
            match new_t.get(field) {
                Some(v) => {
                    old_t.insert(field.clone(), v.clone());
                }
                None => {
                    old_t.remove(field);
                }
            }
            if old_t.get(field) != before.as_ref() {
                written.push(format!("{key}  {field}"));
            }
        }
        *old = old_v.try_into().expect("the record parses back");
    }
    write_golden(&stored);
    written
}

/// A comma list from the environment, or `None` when the switch is unset.
fn env_list(name: &str) -> Option<BTreeSet<String>> {
    std::env::var(name).ok().map(|v| {
        v.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

fn read_golden() -> BTreeMap<String, Golden> {
    let path = golden_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "missing golden file {} ({e}); bless it with {BLESS_ENV}=1",
            path.display()
        )
    });
    toml::from_str(&text).expect("the golden file parses")
}

/// One line per changed field: `op/arm  field  old -> new`.
fn diff(expected: &BTreeMap<String, Golden>, actual: &BTreeMap<String, Golden>) -> Vec<String> {
    let mut lines = Vec::new();
    let keys: BTreeSet<&String> = expected.keys().chain(actual.keys()).collect();
    for key in keys {
        match (expected.get(key), actual.get(key)) {
            (Some(_), None) => lines.push(format!("{key}: in the golden file, not generated")),
            (None, Some(_)) => lines.push(format!("{key}: generated, not in the golden file")),
            (Some(old), Some(new)) if old != new => {
                let old_v = toml::Value::try_from(old).expect("a table");
                let new_v = toml::Value::try_from(new).expect("a table");
                let (Some(old_t), Some(new_t)) = (old_v.as_table(), new_v.as_table()) else {
                    unreachable!("a struct serializes to a table")
                };
                // A field can be in one record only (W6.4.0: the optional
                // `produced` digest), so walk the union of the fields.
                let fields: BTreeSet<&String> = old_t.keys().chain(new_t.keys()).collect();
                for field in fields {
                    match (old_t.get(field), new_t.get(field)) {
                        (Some(ov), Some(nv)) if ov != nv => {
                            lines.push(format!("{key}  {field}  {ov} -> {nv}"));
                        }
                        (Some(ov), None) => lines.push(format!("{key}  {field}  {ov} -> (none)")),
                        (None, Some(nv)) => lines.push(format!("{key}  {field}  (none) -> {nv}")),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    lines
}

// ── The test ────────────────────────────────────────────────────────────

#[test]
fn every_op_keeps_its_toolpath() {
    let cases = cases();

    // The case list covers the whole registry.
    let covered: BTreeSet<&str> = cases
        .iter()
        .filter(|c| c.arm == "fresh")
        .map(|c| c.op.kind_str())
        .collect();
    let registered: BTreeSet<&str> = OperationType::ALL.iter().map(|op| op.kind_str()).collect();
    assert_eq!(covered, registered, "every registered op has a fresh arm");

    // W3.4: an op with a rest rule has a rest arm, and no other op has one.
    let with_rest_rule: BTreeSet<&str> = OperationType::ALL
        .iter()
        .filter(|op| op.capabilities().rest_use != RestUse::None)
        .map(|op| op.kind_str())
        .collect();
    let rest_arms: BTreeSet<&str> = REST_READERS.iter().map(|op| op.kind_str()).collect();
    assert_eq!(
        rest_arms, with_rest_rule,
        "the rest arms are the ops whose capabilities state a rest rule"
    );

    let generated: BTreeMap<String, Generated> = cases
        .par_iter()
        .map(|case| (case.key(), run(case)))
        .collect();

    // B11: every move of every arm carries a known intent. A dressup that
    // turns an air row into a rapid tags it; it never leaves `Unknown`.
    let unknown: Vec<(&String, usize)> = generated
        .iter()
        .filter(|(_, g)| g.unknown_intents > 0)
        .map(|(k, g)| (k, g.unknown_intents))
        .collect();
    assert!(
        unknown.is_empty(),
        "these arms emit moves with MoveIntent::Unknown (arm, count): {unknown:?}"
    );

    let actual: BTreeMap<String, Golden> =
        generated.into_iter().map(|(k, g)| (k, g.golden)).collect();

    // Non-vacuity: every op cuts something in its fresh arm, so a golden
    // of an empty toolpath cannot pass for a kept one.
    let empty: Vec<&String> = actual
        .iter()
        .filter(|(k, g)| k.ends_with("/fresh") && g.move_count == 0)
        .map(|(k, _)| k)
        .collect();
    assert!(
        empty.is_empty(),
        "these fresh arms emit no moves, so their golden proves nothing: {empty:?}\n{actual:#?}"
    );

    // W6.3.0 non-vacuity: each new arm cuts, and differs from its op's
    // fresh arm, so its switch acts. A `regions` arm also stays inside the
    // XY box of the fresh arm and is smaller on at least one side.
    for case in cases
        .iter()
        .filter(|c| c.regions || W630_ARMS.contains(&c.arm))
    {
        let key = case.key();
        let got = &actual[&key];
        let fresh = &actual[&format!("{}/fresh", case.op.kind_str())];
        assert!(got.move_count > 0, "{key}: the arm emits no moves");
        if case.source == Source::Fresh {
            assert_ne!(
                got.moves_hash, fresh.moves_hash,
                "{key}: the arm is the fresh toolpath, so its switch does nothing"
            );
        }
        if case.regions {
            let inside = (0..2).all(|i| {
                got.bbox_min[i] >= fresh.bbox_min[i] - 1e-9
                    && got.bbox_max[i] <= fresh.bbox_max[i] + 1e-9
            });
            let smaller = (0..2).any(|i| {
                got.bbox_min[i] > fresh.bbox_min[i] + 1.0
                    || got.bbox_max[i] < fresh.bbox_max[i] - 1.0
            });
            assert!(
                inside && smaller,
                "{key}: the region arm is not confined inside the fresh arm \
                 (got {:?}..{:?}, fresh {:?}..{:?})",
                got.bbox_min,
                got.bbox_max,
                fresh.bbox_min,
                fresh.bbox_max
            );
        }
    }
    // W6.4.0 non-vacuity: each new arm states its move count and whether a
    // rest detector attached its output, and a fresh-source arm differs from
    // its op's fresh arm, so its switch acts.
    for case in cases.iter().filter(|c| W640_ARMS.contains(&c.arm)) {
        let key = case.key();
        let got = &actual[&key];
        let fresh = &actual[&format!("{}/fresh", case.op.kind_str())];
        eprintln!(
            "{key}: {} moves, rest output {}",
            got.move_count,
            got.produced.is_some()
        );
        if case.source == Source::Fresh {
            assert_ne!(
                got.moves_hash, fresh.moves_hash,
                "{key}: the arm is the fresh toolpath, so its switch does nothing"
            );
        }
    }
    // W6.5.0 non-vacuity: each new arm cuts and differs from its op's fresh
    // arm, and the Project Curve link stage joins at least one gap.
    for (op, arm, ..) in W650_CASES {
        let key = format!("{}/{arm}", op.kind_str());
        let got = &actual[&key];
        let fresh = &actual[&format!("{}/fresh", op.kind_str())];
        eprintln!(
            "{key}: {} moves, {} rapids, {}",
            got.move_count, got.rapid_count, got.outcome
        );
        assert!(got.move_count > 0, "{key}: the arm emits no moves");
        assert_ne!(
            got.moves_hash, fresh.moves_hash,
            "{key}: the arm is the fresh toolpath, so its switch does nothing"
        );
    }
    // P6.2 non-vacuity: each open-offset arm cuts (it is no refusal), and
    // the two sides differ.
    for (op, arm, ..) in P62_CASES {
        let key = format!("{}/{arm}", op.kind_str());
        let got = &actual[&key];
        assert!(
            got.move_count > 0,
            "{key}: the arm emits no moves ({})",
            got.outcome
        );
    }
    // P6.3 non-vacuity: each side On arm cuts (it is no refusal). P6.4:
    // the extend arm cuts too.
    for (op, arm, ..) in P63_CASES.iter().chain(P64_CASES) {
        let key = format!("{}/{arm}", op.kind_str());
        let got = &actual[&key];
        assert!(
            got.move_count > 0,
            "{key}: the arm emits no moves ({})",
            got.outcome
        );
    }
    // P6.6 non-vacuity: the Bore arms cut, and the finish allowance acts.
    for key in ["bore/fresh", "bore/finish_pass", "bore/rest"] {
        let got = &actual[key];
        assert!(
            got.move_count > 0,
            "{key}: the arm emits no moves ({})",
            got.outcome
        );
    }
    assert_ne!(
        actual["bore/finish_pass"].moves_hash, actual["bore/fresh"].moves_hash,
        "bore/finish_pass: the finish allowance changes nothing"
    );
    assert_ne!(
        actual["trace/left_open"].moves_hash, actual["trace/right_open"].moves_hash,
        "trace/left_open: the side switch changes nothing on the open curves"
    );
    assert_ne!(
        actual["project_curve/side_inside"].moves_hash, actual["project_curve/square"].moves_hash,
        "project_curve/side_inside: the side switch changes nothing on the square"
    );
    assert!(
        actual["project_curve/split_chained"].rapid_count
            < actual["project_curve/split"].rapid_count,
        "project_curve/split_chained: the link stage joins no gap, so the arm proves nothing"
    );
    // W6.4.6: the Steep and Shallow link stage acts on the rest arm.
    assert_ne!(
        actual["steep_shallow/rest_hookup"].moves_hash, actual["steep_shallow/rest"].moves_hash,
        "steep_shallow/rest_hookup: the link stage changes nothing, so the arm proves nothing"
    );
    // D1: the link ceiling acts on the iso field over the remaining stock.
    // The iso field ignores the stock in its rings, so only the links
    // differ.
    assert_ne!(
        actual["scallop/iso_field_rest"].moves_hash, actual["scallop/iso_field"].moves_hash,
        "scallop/iso_field_rest: the link ceiling changes nothing, so the arm proves nothing"
    );
    // The link stage acts: it changes the arm it is added to.
    assert_ne!(
        actual["drop_cutter/slope_band_hookup"].moves_hash,
        actual["drop_cutter/slope_band"].moves_hash,
        "drop_cutter/slope_band_hookup: the link stage changes nothing, so the arm proves nothing"
    );

    // P3.5 non-vacuity: each `each_face` arm cuts, and its lowest Z is the
    // floor of the lower face, so the floor rule acts. The cut of the
    // flipped arm is the cut of the top-up arm moved by `-origin` (the
    // flipped frame of `op_fixtures`), so the frame door of the face planes
    // holds: the XY box and the lowest Z. The highest Z is the retract
    // plane, which each frame floors at its own stock top, so it is not
    // compared.
    for (op, arm, frame) in P35_CASES {
        let key = format!("{}/{arm}", op.kind_str());
        let got = &actual[&key];
        assert_eq!(got.outcome, "ok", "{key}: the arm refused");
        assert!(got.move_count > 0, "{key}: the arm emits no moves");
        if *frame == Frame::TopUp {
            assert!(
                (got.bbox_min[2] - common::op_fixtures::EACH_FACE_LOWER_Z).abs() < 1e-6,
                "{key}: the lowest Z {} is not the floor of the lower face",
                got.bbox_min[2]
            );
        }
    }
    let stock = common::op_fixtures::flat_stock();
    let origin = [stock.origin_x, stock.origin_y, stock.origin_z];
    let (top_up, flipped) = (
        &actual["pocket/each_face"],
        &actual["pocket/each_face_flipped"],
    );
    for (i, shift) in origin.iter().enumerate() {
        assert!(
            (flipped.bbox_min[i] - (top_up.bbox_min[i] - shift)).abs() < 1e-6
                && (i == 2 || (flipped.bbox_max[i] - (top_up.bbox_max[i] - shift)).abs() < 1e-6),
            "pocket/each_face_flipped is not the top-up arm moved by -origin on axis {i}: \
             {:?}..{:?} against {:?}..{:?}",
            flipped.bbox_min,
            flipped.bbox_max,
            top_up.bbox_min,
            top_up.bbox_max
        );
    }

    if let Some(fields) = env_list(BLESS_FIELDS_ENV) {
        let arms = env_list(BLESS_ARMS_ENV);
        let written = bless_fields(&actual, &fields, arms.as_ref());
        eprintln!(
            "field-only bless: {} fields written into {}:\n{}",
            written.len(),
            golden_path().display(),
            written.join("\n")
        );
        return;
    }
    if std::env::var_os(BLESS_ENV).is_some() {
        write_golden(&actual);
        eprintln!(
            "blessed {} cases into {}",
            actual.len(),
            golden_path().display()
        );
        return;
    }

    let expected = read_golden();
    let lines = diff(&expected, &actual);
    assert!(
        lines.is_empty(),
        "the generated toolpaths moved ({} changes). Re-bless with {BLESS_ENV}=1 only for an \
         intended change:\n{}",
        lines.len(),
        lines.join("\n")
    );
}

// ── The entry feed rule ─────────────────────────────────────────────────

/// One arm under the entry feed rule: the moves above their limit (one
/// line each), the count of fed moves with a limit, the count of those
/// that the ramp feed binds, and the count of fed vertical descents.
struct RuleArm {
    over: Vec<String>,
    limited: usize,
    ramp_bound: usize,
    vertical: usize,
}

/// With [`DUMP_ENV`] set: write the rule and the moves of one arm into
/// `<dir>/<op>__<arm>.moves.tsv`. The first line is `#rule <plunge>
/// <ramp>`; each other line is `<index> <move type> <feed> <intent>`
/// (tab separated). An instrument for the golden diff of the entry feed
/// stage (`planning/multitool_2026-11-26/entry_feeds_stage2/`).
fn dump_moves(
    key: &str,
    rule: &rs_cam_core::feeds::entry_rule::EntryFeedRule,
    moves: &[rs_cam_core::toolpath::Move],
) {
    let Some(dir) = std::env::var_os(DUMP_ENV) else {
        return;
    };
    let mut text = format!(
        "#rule\t{:?}\t{:?}\n",
        rule.plunge().mm_min(),
        rule.ramp_mm_min()
    );
    for (i, m) in moves.iter().enumerate() {
        let feed = m
            .move_type
            .feed_rate()
            .map_or_else(|| "-".to_owned(), |f| format!("{f:?}"));
        text.push_str(&format!(
            "{i}\t{:?}\t{:?}\t{feed}\t{:?}\n",
            m.target, m.move_type, m.intent
        ));
    }
    let path = PathBuf::from(dir).join(format!("{}.moves.tsv", key.replace('/', "__")));
    std::fs::write(&path, text).expect("write the dumped moves");
}

/// The entry feed rule of one case: every fed move after the first runs at
/// or below `EntryFeedRule::limit`. An op with no usable plunge rate has no
/// rule, and a refused arm has no moves: both give an empty row.
fn rule_arm(case: &Case) -> RuleArm {
    let mut row = RuleArm {
        over: Vec::new(),
        limited: 0,
        ramp_bound: 0,
        vertical: 0,
    };
    let (mut session, index) = case_ready(case);
    let op = session.toolpath_configs()[index].operation.clone();
    let Ok(rule) = rs_cam_core::feeds::entry_rule::EntryFeedRule::of_op_for_tests(&op) else {
        return row;
    };
    let cancel = AtomicBool::new(false);
    let Ok(result) = session.generate_toolpath(index, &cancel) else {
        return row;
    };
    let moves = &result.toolpath().moves;
    dump_moves(&case.key(), &rule, moves);
    for (i, pair) in moves.windows(2).enumerate() {
        let (from, m) = (pair[0].target, &pair[1]);
        let Some(feed) = m.move_type.feed_rate() else {
            continue;
        };
        let delta = [
            m.target.x - from.x,
            m.target.y - from.y,
            m.target.z - from.z,
        ];
        // A check that does not read `limit`, so a fault in `limit` itself
        // turns it red: a straight vertical descent (no XY travel) runs at
        // or below the plunge rate, whatever its intent; a ramp or helix
        // entry runs at or below the higher of the two rule feeds.
        let plunge = rule.plunge().mm_min();
        let vertical = delta[0].hypot(delta[1]) <= 1e-9 && delta[2] < 0.0;
        if vertical && m.intent != MoveIntent::Drilling {
            row.vertical += 1;
        }
        if vertical && m.intent != MoveIntent::Drilling && feed > plunge + 1e-9 {
            row.over.push(format!(
                "move {}: vertical {:?} F {feed} above the plunge rate {plunge}",
                i + 1,
                m.intent
            ));
        }
        let ramp_or_helix = matches!(m.intent, MoveIntent::EntryRamp | MoveIntent::EntryHelix);
        if ramp_or_helix && feed > rule.ramp_mm_min().max(plunge) + 1e-9 {
            row.over.push(format!(
                "move {}: {:?} F {feed} above the ramp feed {}",
                i + 1,
                m.intent,
                rule.ramp_mm_min()
            ));
        }
        let Some((cap, binding)) = rule.limit(m.move_type, m.intent, delta) else {
            continue;
        };
        row.limited += 1;
        if binding == rs_cam_core::feeds::entry_rule::EntryFeedBinding::RampFeed {
            row.ramp_bound += 1;
        }
        if feed > cap + 1e-9 {
            row.over.push(format!(
                "move {}: {:?} F {feed} above {cap} ({binding:?})",
                i + 1,
                m.intent
            ));
        }
    }
    row
}

/// Entry feeds in the plan, Stage 2
/// (`planning/multitool_2026-11-26/entry_feeds_in_plan_design_2026-12-20.md`
/// section 4): the generation stage applies `EntryFeedRule` to every op.
/// Feed modulation does not run on this door, so the rule holds on the
/// dressed and split toolpath itself: a descent of the plunge class runs at
/// or below the op plunge rate (O1), and a ramp or helix entry at or below
/// the ramp feed. The lap ladders (`RestEntryRamp`, the pencil entry
/// descent) and the feedopt ramps ran above it before the stage.
#[test]
fn every_arm_obeys_the_entry_feed_rule() {
    let rows: BTreeMap<String, RuleArm> = cases()
        .par_iter()
        .map(|case| (case.key(), rule_arm(case)))
        .collect();

    // Non-vacuity: the rule limits moves, and the ramp arm of the rule
    // binds somewhere.
    let limited: usize = rows.values().map(|r| r.limited).sum();
    let ramp_bound: usize = rows.values().map(|r| r.ramp_bound).sum();
    assert!(
        limited > 0,
        "no fed move of any arm has an entry feed limit"
    );
    assert!(ramp_bound > 0, "no arm has a ramp or helix entry");
    let vertical: usize = rows.values().map(|r| r.vertical).sum();
    assert!(vertical > 0, "no arm has a fed vertical descent");

    let over: Vec<String> = rows
        .iter()
        .filter(|(_, r)| !r.over.is_empty())
        .map(|(key, r)| {
            format!(
                "{key}: {} moves above the limit, first: {}",
                r.over.len(),
                r.over[..r.over.len().min(3)].join("; ")
            )
        })
        .collect();
    assert!(
        over.is_empty(),
        "{} arms run a fed move above the entry feed rule:\n{}",
        over.len(),
        over.join("\n")
    );
}

// ── Instrument: the rest arms' moves and time ──────────────────────────

/// One arm of the instrument: the move count, the simulated runtime (s),
/// and the simulated entry time (s) of the case op, or `None` when the op
/// refuses.
fn timed_arm(op_type: OperationType, source: StockSource) -> Option<(usize, f64, f64)> {
    let (mut session, index) = case_session(CaseSpec {
        name: "timed",
        op: OperationConfig::new_default(op_type),
        prior: Prior::RestPrior,
        stock_source: source,
        frame: Frame::TopUp,
        fixture: Fixture::Standard,
        tool: None,
    });
    // The simulator integrates a runtime only with a kinematics block. The
    // generic block is the one `effective_kinematics` reads without it, so
    // the generated moves do not change.
    let _ = session
        .apply(rs_cam_core::session::Command::SetMachineKinematics(
            rs_cam_core::session::SetMachineKinematicsArgs {
                kinematics: Box::new(
                    rs_cam_core::machine::kinematics::MachineKinematics::generic_wood_router(),
                ),
            },
        ))
        .expect("the kinematics block");
    run_prior(&mut session);
    let cancel = AtomicBool::new(false);
    let result = session.generate_toolpath(index, &cancel).ok()?;
    let moves = result.toolpath().moves.len();
    common::op_fixtures::simulate(&mut session);
    let id = session.toolpath_configs()[index].id;
    let breakdown = session
        .simulation_result()
        .and_then(|sim| sim.cut_trace.as_deref())
        .and_then(|t| t.toolpath_runtimes.iter().find(|r| r.toolpath_id == id))
        .map(|r| r.breakdown)?;
    Some((moves, breakdown.total_s, breakdown.entry_s))
}

/// Instrument (not a gate): for each rest arm and its fresh twin (the same
/// session with the prior op, `StockSource::Fresh`), the move count, the
/// simulated runtime and the simulated entry time. Run it by name:
///
/// ```text
/// cargo test -p rs_cam_core -q --test every_op_keeps_its_toolpath_g_opgolden \
///     -- --ignored rest_arm_times --nocapture
/// ```
#[test]
#[ignore = "instrument: prints the rest arms' moves and times"]
fn rest_arm_times() {
    let rows: Vec<String> = REST_READERS
        .par_iter()
        .map(|&op_type| {
            let fmt = |a: Option<(usize, f64, f64)>| match a {
                Some((n, sim, entry)) => {
                    format!("moves {n:>6} sim {sim:>8.2} s (entry {entry:>7.2} s)")
                }
                None => "refused".to_owned(),
            };
            format!(
                "{:<16} rest: {} | fresh: {}",
                op_type.kind_str(),
                fmt(timed_arm(op_type, StockSource::FromRemainingStock)),
                fmt(timed_arm(op_type, StockSource::Fresh)),
            )
        })
        .collect();
    for row in rows {
        eprintln!("{row}");
    }
}
