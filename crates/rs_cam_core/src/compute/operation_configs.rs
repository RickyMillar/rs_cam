use rs_cam_derive::{OpParams, ParamEnum};
use serde::{Deserialize, Serialize};

use super::catalog::{DepthSemantics, OperationParams};
use super::floor::Floor;
use super::tool_config::ToolId;
use crate::finish::finish_planner::FinishPlannerParams;
use crate::selection::Selection;
use crate::selection::hole_fit::DrillSize;
use crate::selection::key::CAD_ROUNDING_MM;

// Re-export operation parameter enums from core (single source of truth).
pub use crate::finish::ramp_finish::CutDirection;
pub use crate::finish::scallop::ScallopDirection;
pub use crate::finish::spiral_finish::SpiralDirection;
pub use crate::finish::unified_finish::{ClaimsReference, CreaseReference};
pub use crate::ops::chamfer::ChamferSide;
pub use crate::ops::face::FaceDirection;
pub use crate::ops::profile::ProfileSide;
pub use crate::ops::trace_path::TraceCompensation;

// ── W5: shared parameter help and driver-set reasons ─────────────────────
//
// `#[derive(OpParams)]` reads `#[param(help = ...)]` and
// `#[param(driver_set = ...)]`. A text that two or more fields publish is a
// const here, so the fields cannot drift apart.

const HELP_STEPOVER: &str =
    "Distance between passes. 40-60% of diameter for roughing, 10-20% for finishing.";

const HELP_DEPTH: &str = "Total cut depth from stock surface.";

const HELP_DEPTH_PER_PASS: &str =
    "Max depth per Z level. Wood: 1-3mm small tools, up to half diameter for large.";

const HELP_PROJECT_CURVE_KEEP_WITHIN_FLUTE: &str = "Keep the tool within its flute length. Where the wood over the tip is more than the flute \
     length of the tool, the op lifts the tip, so the cut is shallower there and no part of the \
     tool above the flute meets wood. It reads the remaining stock: set the stock source to \
     remaining stock. The op reports the count of lifted samples and the largest lift.";
const HELP_PROJECT_CURVE_LATERAL_OFFSET: &str = "Lateral offset (mm) of the tool centre from the drawn curve, in XY, before the projection. \
     Empty or 0 cuts on the curve. An open path: a positive value is to the left of the drawn \
     direction, a negative value to the right. A closed ring: a positive value moves the ring \
     out of its own area, a negative value into it. The value adds to Side. A curve with no \
     room for the offset is cut in pieces or not cut, with a warning.";
const HELP_PROJECT_CURVE_DEPTH_PER_PASS: &str = "Largest depth of one pass. Empty cuts the full depth in one pass. With a value the \
     toolpath cuts the curve in equal passes from the op top Z (Heights) down to the full depth; \
     each pass is the projected curve at a smaller depth, and the last pass is the full depth.";

const RAMP_FEED_RATE_HELP: &str = "Feed (mm/min) of a helix or ramp entry through material. Empty uses the plunge rate. A \
     straight feed through air and a straight plunge keep their own feeds.";

const HELP_ANGLE: &str = "Zigzag/raster angle in degrees. 0 = along X axis.";

const HELP_REGION_ORDERING: &str = "by_area (the default): each outline goes to full depth before the next. global: each depth \
     level cuts every outline before the next level.";

const HELP_TOLERANCE: &str =
    "Geometric tolerance for path approximation. Smaller = more accurate, slower.";

const HELP_MIN_CUTTING_RADIUS: &str = "Blend sharp corners with arcs of at least this radius.";

const HELP_PECK_DEPTH: &str = "Depth of each peck (mm), rooted at the R-plane like Fanuc G83. Must be at least 0.5 mm \
     and finite: `drill::fed_descents` degrades a zero, negative or non-finite peck to a single \
     full-depth descent (DR-LIVE), and a tiny positive peck emits a descent count with no cap \
     (floor in the schema: operator ruling 2026-10-15).";

const HELP_SLOPE_FROM: &str =
    "Minimum surface slope (degrees) to machine. Faces shallower than this are skipped.";

const HELP_SLOPE_TO: &str =
    "Maximum surface slope (degrees) to machine. Steeper faces are skipped.";

const HELP_STOCK_TO_LEAVE_RADIAL: &str = "Radial stock to leave (mm). Empty or 0 cuts on the line that Side gives. A positive value \
     leaves material on the wall. A negative value cuts past the line. Outside moves the tool out, \
     Inside moves it in, and On the line moves each closed loop out of its own area (negative: \
     into it). An open path with a value refuses.";
const HELP_STOCK_TO_LEAVE_AXIAL: &str = "Finishing allowance kept on the surface for a later pass. Applied as a vertical offset: on a \
     wall sloped at angle A, what remains measured normal to the surface is this value x cos(A).";

const HELP_Z_STEP: &str = "Vertical distance between waterline Z levels.";

const HELP_SAMPLING: &str = "XY grid resolution for push-cutter sampling.";

const HELP_SCALLOP_HEIGHT: &str = "Target cusp height between passes. 0.05-0.2mm for finishing.";

const HELP_OVERLAP_MM: &str = "Overlap between steep and shallow regions.";

const DRIVER_SET_SELECTION: &str =
    "the selection command writes the selection (rules and picks), not the parameter setter";

/// The floor of Pocket, Profile, Zigzag, Adaptive 2D and Bore is one value with a
/// reference (geometry selection P3.2, ruling D9), not a number. The GUI
/// writes it through the whole config; MCP and the CLI write it through the
/// `SetToolpathFloor` command (P3.3, the MCP tool `set_toolpath_floor`).
const DRIVER_SET_FLOOR: &str = "the floor names its reference (operation.params.floor, for example \
     { from = \"top\", depth = 6.0 }), so the parameter setter does not write it. Write it with \
     set_toolpath_floor { index, floor }";

/// The three runtime numbers every finishing `…Params` carries and no
/// config holds (FIN-02).
///
/// The feed and plunge rates are the RESOLVED ones — `OperationConfig::
/// feed_rate()` and `plunge_rate()`, which read the tool and the feeds
/// model — not the `feed_rate` field on the config beside them. The retract
/// height comes from the operation's resolved heights. Named fields, so a
/// caller cannot swap two `f64`s without the compiler seeing it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpMotion {
    /// Resolved cutting feed (mm/min).
    pub feed_rate: f64,
    /// Resolved plunge feed (mm/min).
    pub plunge_rate: f64,
    /// Retract height (mm) links and rapids travel at.
    pub safe_z: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum PocketPattern {
    Contour,
    Zigzag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum Adaptive3dEntryStyle {
    Plunge,
    Helix,
    Ramp,
}

/// The order in which an op visits its regions and its Z levels.
///
/// 3D Rough (`Adaptive3dConfig`) defaults to `Global`. A Layered 2.5D op
/// (Pocket, Zigzag, Trace, Profile) defaults to `ByArea` (ruling R4, W3.0);
/// there a region is one input outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum RegionOrdering {
    /// Level-first: each Z level visits every region before the op descends.
    Global,
    /// Region-first: each region goes to full depth before the next.
    ByArea,
}

/// The default order of a Layered 2.5D op: region-first (ruling R4).
pub(crate) fn default_layered_region_ordering() -> RegionOrdering {
    RegionOrdering::ByArea
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum ClearingStrategy {
    /// Fast contour-parallel offset clearing via EDT. Default.
    ///
    /// Removal step R2 (operator ruling 2026-10-28): the values `adaptive`,
    /// `agent_search` and `contour_spiral` left this enum. A project file
    /// that names one refuses at load and names the fix
    /// (`session/project_file.rs`, `RETIRED_VALUES`).
    ContourParallel,
    /// Geodesic Adaptive (integration step 7.4): the geodesic-wavefront
    /// plan per slice piece (`adaptive::geodesic`). It clears the body
    /// under the pass load, with the stock-depth step split and the routed
    /// keep-down travel; a piece it cannot plan is left to a rest op. New,
    /// not yet machine-tested.
    GeodesicAdaptive,
}

/// The dwell at the hole bottom of the Dwell cycle (G82), in seconds. The
/// one fixed dwell of the Drill and the Pin Drill. The value is the dwell
/// that both ops shipped before (`DrillConfig::dwell_time` default and the
/// Pin Drill fixed dwell). Decision D2 (feeds contract P0, 2026-11-03)
/// deleted the Drill field: the Peck and Chip-break cycles never read it,
/// and no tracked project used the Dwell cycle.
pub const DRILL_DWELL_S: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum DrillCycleType {
    Simple,
    Dwell,
    Peck,
    ChipBreak,
}

/// Cap a configured peck depth at the depth of the hole it is drilling.
///
/// G-WANAKA-PECK (2026-08-19). Auto-applied feeds set `peck_depth = 15.0`
/// on a hole whose `depth` was `12.0`. A peck bigger than the hole is not
/// a peck: the cycle takes one oversized bite and the chip-evacuation the
/// operator selected the cycle for never happens — in white oak with a
/// 6 mm end mill that is the difference between a cleared hole and a
/// welded one. Nothing flagged it. The peck-adequacy gate read `Within`,
/// but that gate divides by the ENVELOPE radius (R-12) and is not
/// evidence about anything here.
///
/// **Clamp, not refuse.** A refusal would fire on the product's own
/// defaults: `DrillConfig::default()` ships `peck_depth = 3.0`, so every
/// hole shallower than 3 mm — a perfectly ordinary shallow bore — would
/// stop generating. And unlike a ramped drill hole (G-WANAKA-DRILL-RAMP,
/// which asks for geometry that has no correct form) this request is
/// coherent and has an obviously-correct reading: nothing may be deeper
/// than the hole. So the request is honoured at the largest value that
/// still means what it says.
///
/// The cap is `depth`, not something strictly below it, and that is
/// enough because the cycle is **rooted at the R-plane**, not at the hole
/// top (Fanuc G83 — see [`crate::ops::drill::fed_descents`]). The R-plane sits
/// at `effective_safe_z(retract_z, top_z) >= top_z + SAFE_Z_CLEARANCE_MM`,
/// strictly above the stock, so the first descent of a `peck == depth`
/// cycle stops at `R - depth > top_z - depth = bottom_z` and a second
/// descent always follows. The cycle pecks.
///
/// A non-positive or non-finite `depth` is left alone: it is nonsense the
/// emitter's own guard in `fed_descents` already degrades deliberately,
/// and clamping to it would turn one degenerate value into another.
pub(crate) fn clamp_peck_depth(peck_depth: f64, depth: f64) -> f64 {
    if depth.is_finite() && depth > 0.0 {
        peck_depth.min(depth)
    } else {
        peck_depth
    }
}

impl DrillCycleType {
    /// Convert to core `DrillCycle` using parameters from the config struct.
    ///
    /// The peck depth passes through [`clamp_peck_depth`] so the emitted
    /// cycle and the `DrillOp` summary built beside it (§6.E dual-rep)
    /// describe the same cycle — both consumers go through here.
    ///
    /// # Errors
    ///
    /// P10: a peck cycle (Peck, ChipBreak) with an unset `peck_depth`.
    pub fn to_core(
        self,
        cfg: &DrillConfig,
    ) -> Result<crate::ops::drill::DrillCycle, crate::compute::not_set::NotSet> {
        use crate::ops::drill::DrillCycle;
        // A floor that is not a depth below the top (each hole floor, a Z)
        // states no one depth, so the peck is not clamped here.
        let peck = || -> Result<f64, crate::compute::not_set::NotSet> {
            Ok(clamp_peck_depth(
                crate::compute::not_set::required_geometry(
                    cfg.peck_depth,
                    crate::compute::catalog::OperationType::Drill.label(),
                    "peck_depth",
                )?,
                cfg.floor.depth_below_top().unwrap_or(f64::NAN),
            ))
        };
        Ok(match self {
            Self::Simple => DrillCycle::Simple,
            Self::Dwell => DrillCycle::Dwell(DRILL_DWELL_S),
            Self::Peck => DrillCycle::Peck(peck()?),
            Self::ChipBreak => DrillCycle::ChipBreak(peck()?, cfg.retract_amount),
        })
    }

    /// P10: true when the cycle reads `peck_depth` (Peck, ChipBreak).
    #[must_use]
    pub const fn reads_peck(self) -> bool {
        match self {
            Self::Peck | Self::ChipBreak => true,
            Self::Simple | Self::Dwell => false,
        }
    }
}

/// Whether tool compensation is computed in CAM or on the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum CompensationType {
    InComputer,
    InControl,
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct FaceConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.5..=100.0)]
    pub stepover: Option<f64>,
    #[param(help = HELP_DEPTH, range = 0.0..=50.0)]
    pub depth: f64,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH_PER_PASS, range = 0.1..=20.0)]
    pub depth_per_pass: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    /// `None` = the tool radius (S11): the tool edge then reaches past the
    /// stock edge, so the face covers it. It follows a tool change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Extra distance beyond stock boundary to ensure full coverage. Empty: the tool \
                radius.",
        range = 0.0..=50.0,
    )]
    pub stock_offset: Option<f64>,
    pub direction: FaceDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The regions this op faces (geometry selection P4.2, decision D5). A
    /// file with no `selection` key loads the default of this op: the
    /// stock outline of the setup. Only the stock region grows by
    /// `stock_offset`; the op faces any other region inside its outline
    /// (ruling O-3).
    #[serde(
        default = "Selection::stock",
        skip_serializing_if = "Selection::is_stock"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl FaceConfig {
    /// The distance (mm) the stock region grows by for a tool of radius
    /// `tool_radius`: the set value, else the tool radius (S11).
    #[must_use]
    pub fn stock_offset_for(&self, tool_radius: f64) -> f64 {
        self.stock_offset.unwrap_or(tool_radius)
    }
}

impl Default for FaceConfig {
    fn default() -> Self {
        Self {
            stepover: None,
            depth: 0.0,
            depth_per_pass: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            stock_offset: None,
            direction: FaceDirection::Zigzag,
            spindle_rpm: None,
            selection: Selection::stock(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct TraceConfig {
    /// S11: a drawing has no depth, so a new op has none. Generation
    /// refuses until it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH, range = 0.1..=50.0)]
    pub depth: Option<f64>,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH_PER_PASS, range = 0.1..=20.0)]
    pub depth_per_pass: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    pub compensation: TraceCompensation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// Region-first (`ByArea`, the default) or level-first (`Global`)
    /// (ruling R4). The Layered runner reads it.
    #[serde(default = "default_layered_region_ordering")]
    #[param(help = HELP_REGION_ORDERING)]
    pub region_ordering: RegionOrdering,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl Default for TraceConfig {
    fn default() -> Self {
        Self {
            depth: None,
            depth_per_pass: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            compensation: TraceCompensation::None,
            spindle_rpm: None,
            region_ordering: default_layered_region_ordering(),
            selection: Selection::drawing(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct DrillConfig {
    /// The floor and its reference (R-B, F19; geometry selection D9). A
    /// depth below the Top Z counts from the rim of each hole of a STEP
    /// model. `Floor::EachHole` drills each hole to its own floor. A file
    /// with no key loads `Floor::Unset` (S11): generation refuses until a
    /// floor is set.
    #[serde(default, skip_serializing_if = "Floor::is_unset")]
    #[param(driver_set = DRIVER_SET_FLOOR)]
    pub floor: Floor,
    pub cycle: DrillCycleType,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_PECK_DEPTH, min = 0.5, max = 50.0)]
    pub peck_depth: Option<f64>,
    #[param(range = 0.1..=5.0)]
    pub retract_amount: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(range = 1.0..=5000.0)]
    pub feed_rate: Option<f64>,
    #[param(frame_dependent)]
    pub retract_z: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The size tolerance (mm, operator ruling 2026-10-22): the Drill
    /// drills a circle whose diameter is within this value of the tool
    /// diameter, on either side (`selection::hole_fit`). The default is
    /// `CAD_ROUNDING_MM`, the P6.5 rule. A file with no key loads the
    /// default.
    ///
    /// The domain is `>= CAD_ROUNDING_MM`: a smaller value refuses the
    /// CAD rounding itself, so one size drawn twice would be two sizes.
    /// The upper bound comes from the tool, so the domain does not state
    /// it: `hole_fit` tests the `2 D` bound first, and no tolerance makes
    /// a circle that leaves a core a fit.
    #[serde(default = "default_size_tolerance")]
    #[param(
        help = "A circle whose diameter is within this value of the tool diameter is drilled. \
                A circle outside it is left out (or refused when picked).",
        min = CAD_ROUNDING_MM,
    )]
    pub size_tolerance: f64,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h). The
    /// drill holes are the points and circle centres of the selected
    /// items (P2.3c); an empty selection refuses (`Empty`).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl Default for DrillConfig {
    fn default() -> Self {
        Self {
            // S11: no rule gives a floor for a drawing.
            floor: Floor::Unset,
            cycle: DrillCycleType::Peck,
            peck_depth: None,
            retract_amount: 0.5,
            feed_rate: None,
            retract_z: 2.0,
            spindle_rpm: None,
            size_tolerance: default_size_tolerance(),
            selection: Selection::drawing(),
        }
    }
}

/// The default size tolerance of a Drill: the CAD rounding (P6.5).
fn default_size_tolerance() -> f64 {
    CAD_ROUNDING_MM
}

impl super::catalog::OperationConfig {
    /// The size a tool of `tool_diameter` drills in this op (the hole fit,
    /// P6.5): a Drill reads its `size_tolerance`; every other op has the
    /// default tolerance. An op with no fit rule does not read it.
    pub fn drill_size(&self, tool_diameter: f64) -> DrillSize {
        match self {
            super::catalog::OperationConfig::Drill(cfg) => DrillSize {
                diameter: tool_diameter,
                tolerance: cfg.size_tolerance,
            },
            super::catalog::OperationConfig::Face(_)
            | super::catalog::OperationConfig::Pocket(_)
            | super::catalog::OperationConfig::Profile(_)
            | super::catalog::OperationConfig::Adaptive(_)
            | super::catalog::OperationConfig::VCarve(_)
            | super::catalog::OperationConfig::Inlay(_)
            | super::catalog::OperationConfig::InlayPlug(_)
            | super::catalog::OperationConfig::Zigzag(_)
            | super::catalog::OperationConfig::Trace(_)
            | super::catalog::OperationConfig::Bore(_)
            | super::catalog::OperationConfig::Chamfer(_)
            | super::catalog::OperationConfig::DropCutter(_)
            | super::catalog::OperationConfig::Adaptive3d(_)
            | super::catalog::OperationConfig::Waterline(_)
            | super::catalog::OperationConfig::Pencil(_)
            | super::catalog::OperationConfig::Scallop(_)
            | super::catalog::OperationConfig::UnifiedFinish(_)
            | super::catalog::OperationConfig::SteepShallow(_)
            | super::catalog::OperationConfig::RampFinish(_)
            | super::catalog::OperationConfig::SpiralFinish(_)
            | super::catalog::OperationConfig::RadialFinish(_)
            | super::catalog::OperationConfig::HorizontalFinish(_)
            | super::catalog::OperationConfig::ProjectCurve(_)
            | super::catalog::OperationConfig::AlignmentPinDrill(_) => {
                DrillSize::strict(tool_diameter)
            }
        }
    }

    /// R-C: the distance (mm) from a chamfered edge to the far side of the
    /// cone of the V-bit at the top of the bevel: `w + 2 t` (the tip runs
    /// `t` into the air, and the cone radius at the top is `w + t`). The
    /// buried check of a model edge reads material within it. `None` for
    /// every op that bevels no edge.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: OperationConfig::Chamfer)"
    )]
    pub fn bevel_reach_mm(&self) -> Option<f64> {
        match self {
            super::catalog::OperationConfig::Chamfer(cfg) => {
                Some(cfg.chamfer_width + 2.0 * cfg.tip_offset)
            }
            _ => None,
        }
    }

    /// R-C: the depth (mm) of a bevel below its edge, for the half angle
    /// `half_angle_rad` and the tip radius `tip_radius` of the V-bit: the
    /// depth of the tip below the CL Z where the tool touches the corner of
    /// a sharp edge. The tip runs `o` (the tip offset) into the air at the
    /// height `H(w + o)` under the edge, with `H` the owner
    /// `tool::vbit_height_at_cone_radius`:
    ///
    /// - `o >= r_tip`: the flank touches the corner, so the bevel is the
    ///   flank run `w`, `H(r_tip + w)` (`w / tan(a)` for a sharp bit).
    /// - `o < r_tip`: the tip face touches the corner, so the CL Z is the
    ///   edge Z and the bevel is `H(w + o)`.
    ///
    /// The model gouge guard of a Chamfer allows a cut this deep below the
    /// model (`ModelGougeRule::Bevel`). `None` for every op that bevels no
    /// edge.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: OperationConfig::Chamfer)"
    )]
    pub fn bevel_depth_mm(&self, half_angle_rad: f64, tip_radius: f64) -> Option<f64> {
        match self {
            super::catalog::OperationConfig::Chamfer(cfg) => {
                let tan_half = half_angle_rad.tan();
                let radius = if cfg.tip_offset >= tip_radius {
                    tip_radius + cfg.chamfer_width
                } else {
                    cfg.chamfer_width + cfg.tip_offset
                };
                Some(crate::tool::vbit_height_at_cone_radius(
                    tan_half, tip_radius, radius,
                ))
            }
            _ => None,
        }
    }

    /// Chamfer Clearance: the chamfer width `w` and the tip offset `t`
    /// (mm) that the wall trim of the model edges reads
    /// (`compute::edge_clear`). `None` for every op that bevels no edge.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: OperationConfig::Chamfer)"
    )]
    pub fn bevel_width_and_tip_mm(&self) -> Option<(f64, f64)> {
        match self {
            super::catalog::OperationConfig::Chamfer(cfg) => {
                Some((cfg.chamfer_width, cfg.tip_offset))
            }
            _ => None,
        }
    }

    /// "Cut past open sides" (operator ruling 2026-10-23): true when the op
    /// grows the area of each model face out through its open sides to the
    /// stock edge (`compute::open_sides`). Only a Pocket has the setting.
    pub fn cuts_past_open_sides(&self) -> bool {
        match self {
            super::catalog::OperationConfig::Pocket(cfg) => cfg.cut_past_open_sides,
            super::catalog::OperationConfig::Face(_)
            | super::catalog::OperationConfig::Profile(_)
            | super::catalog::OperationConfig::Adaptive(_)
            | super::catalog::OperationConfig::VCarve(_)
            | super::catalog::OperationConfig::Inlay(_)
            | super::catalog::OperationConfig::InlayPlug(_)
            | super::catalog::OperationConfig::Zigzag(_)
            | super::catalog::OperationConfig::Trace(_)
            | super::catalog::OperationConfig::Drill(_)
            | super::catalog::OperationConfig::Bore(_)
            | super::catalog::OperationConfig::Chamfer(_)
            | super::catalog::OperationConfig::DropCutter(_)
            | super::catalog::OperationConfig::Adaptive3d(_)
            | super::catalog::OperationConfig::Waterline(_)
            | super::catalog::OperationConfig::Pencil(_)
            | super::catalog::OperationConfig::Scallop(_)
            | super::catalog::OperationConfig::UnifiedFinish(_)
            | super::catalog::OperationConfig::SteepShallow(_)
            | super::catalog::OperationConfig::RampFinish(_)
            | super::catalog::OperationConfig::SpiralFinish(_)
            | super::catalog::OperationConfig::RadialFinish(_)
            | super::catalog::OperationConfig::HorizontalFinish(_)
            | super::catalog::OperationConfig::ProjectCurve(_)
            | super::catalog::OperationConfig::AlignmentPinDrill(_) => false,
        }
    }
}

/// The Bore op (geometry selection P6.6, design 4.4, lead ruling L-11): a
/// helix mills each selected circle to its drawn size. The tool centre
/// runs on the radius `r = (d - D) / 2`, so the tool edge cuts the wall at
/// `d / 2`. The op cuts a circle larger than the tool and at most two tool
/// diameters (`HoleFitRule::LargerThanTool`, L-12): a larger circle leaves
/// a core.
#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct BoreConfig {
    /// The floor and its reference (geometry selection P3.2, ruling D9).
    /// `Floor::StockBottom` gives a through hole. A file with no key loads
    /// `Floor::Unset` (S11): generation refuses until a floor is set.
    #[serde(default, skip_serializing_if = "Floor::is_unset")]
    #[param(driver_set = DRIVER_SET_FLOOR)]
    pub floor: Floor,
    /// The helix pitch (mm per turn). The op divides the depth into whole
    /// turns, so the pitch it cuts is this value or less. The default is
    /// the dressup helix pitch (`feeds::entry_rule`, a repo rule with
    /// no source); the range is the existing range of the 3D Rough helix
    /// pitch (`Adaptive3dConfig::helix_pitch`).
    #[param(
        help = "Depth of one helix turn (mm). The op cuts whole turns, so each turn is this \
                value or less.",
        range = 0.1..=10.0,
    )]
    pub pitch: f64,
    /// True: the helix turns counter-clockwise, so the wall is on the
    /// right of the travel (a climb cut with a clockwise spindle). False:
    /// clockwise (a conventional cut).
    pub climb: bool,
    /// The radial finish allowance (mm). `0` cuts the hole in one helix.
    /// A value `a > 0` cuts the helix at `r - a`, then one turn at `r` on
    /// the floor and a helix up the wall. The upper bound comes from each
    /// hole (`a < r`), so the generator refuses it, not the domain.
    #[param(
        help = "Radial stock the rough helix leaves on the wall (mm). Above 0, a finish turn on \
                the floor and a helix up the wall cut it. 0 = one helix.",
        min = 0.0
    )]
    pub finish_allowance: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// The feed of the helix when `ramp_feed_rate` is empty (as a Pocket
    /// helix entry).
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// The feed (mm/min) of the helix down through the material. `None`
    /// uses the plunge rate. The op holds it at or below `feed_rate`
    /// (`OperationConfig::entry_feed_rate`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Feed (mm/min) of the helix down through the material. Empty uses the plunge rate.",
        gt = 0.0
    )]
    pub ramp_feed_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h). The op cuts
    /// the circles larger than the tool (P6.6); a point states no size, so
    /// a Bore does not cut it.
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl Default for BoreConfig {
    /// The floor depth, the feed and the plunge rate are the Pocket
    /// defaults (the 2.5D clearing family, L-14).
    fn default() -> Self {
        Self {
            // S11: no rule gives a floor for a drawing.
            floor: Floor::Unset,
            // The dressup door's helix pitch rule (`feeds::entry_rule`).
            pitch: crate::feeds::entry_rule::stored_default(
                crate::feeds::entry_rule::EntryDoor::Dressup,
            )
            .helix_pitch_mm,
            climb: true,
            finish_allowance: 0.0,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            spindle_rpm: None,
            selection: Selection::drawing(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct AlignmentPinDrillConfig {
    /// The diameter of the pins this operation drills, in mm (R1,
    /// 2026-10-12). The pin door keeps one pin-drill operation for each pin
    /// diameter. The operation drills the pins of this diameter (within
    /// `CAD_ROUNDING_MM`) and no other pin. The field is required: a
    /// project file without it does not load.
    #[param(
        driver_set = "the pin door keeps one pin-drill operation per pin diameter and writes the \
                      diameter it drills (R1); an edit would make the operation drill no pin. Edit \
                      the pin set instead"
    )]
    pub diameter: f64,
    /// How far below stock bottom to drill into spoilboard (mm).
    #[param(
        help = "How far the drill penetrates into the spoilboard below the stock.",
        range = 0.5..=20.0,
    )]
    pub spoilboard_penetration: f64,
    pub cycle: DrillCycleType,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_PECK_DEPTH, min = 0.5, max = 50.0)]
    pub peck_depth: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(range = 1.0..=5000.0)]
    pub feed_rate: Option<f64>,
    #[param(frame_dependent)]
    pub retract_z: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The extra holes this op drills (geometry selection P2.3b, DESIGN
    /// 3.1, decision D6). A file with no `selection` key loads the
    /// default of this op: no item. The stock pins are not part of it:
    /// the op reads them live (`ExecutionContext::alignment_pins`, W6.5)
    /// and drills the points and circle centres of this selection beside
    /// them.
    #[serde(
        default = "Selection::empty",
        skip_serializing_if = "Selection::is_empty"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl AlignmentPinDrillConfig {
    /// Convert to the core [`crate::ops::drill::DrillCycle`]. Pin drilling
    /// fixes dwell to [`DRILL_DWELL_S`] and chip-break retract to 0.5 mm — the
    /// config carries no knobs for them (alignment pins are a fixture
    /// cycle, not a tunable drill op). T11 dedup: this conversion was
    /// previously inlined at both consumer sites in `execute.rs`
    /// (toolpath arm + `build_drill_op_for_config`).
    ///
    /// `depth` is the hole depth this cycle will drill — for pin holes
    /// that is `stock height + spoilboard_penetration`, which this config
    /// cannot compute on its own (it has no stock bbox), so the two
    /// `execute.rs` consumers hand it in. It exists only to cap
    /// `peck_depth`; see [`clamp_peck_depth`] for why the cap is a clamp
    /// and not a refusal (G-WANAKA-PECK).
    ///
    /// # Errors
    ///
    /// P10: a peck cycle with an unset `peck_depth`.
    pub fn drill_cycle(
        &self,
        depth: f64,
    ) -> Result<crate::ops::drill::DrillCycle, crate::compute::not_set::NotSet> {
        use crate::ops::drill::DrillCycle;
        let peck = || -> Result<f64, crate::compute::not_set::NotSet> {
            Ok(clamp_peck_depth(
                crate::compute::not_set::required_geometry(
                    self.peck_depth,
                    crate::compute::catalog::OperationType::AlignmentPinDrill.label(),
                    "peck_depth",
                )?,
                depth,
            ))
        };
        Ok(match self.cycle {
            DrillCycleType::Simple => DrillCycle::Simple,
            DrillCycleType::Dwell => DrillCycle::Dwell(DRILL_DWELL_S),
            DrillCycleType::Peck => DrillCycle::Peck(peck()?),
            DrillCycleType::ChipBreak => DrillCycle::ChipBreak(peck()?, 0.5),
        })
    }
}

impl Default for AlignmentPinDrillConfig {
    fn default() -> Self {
        Self {
            diameter: crate::compute::alignment_pins::NOMINAL_DOWEL_MM,
            spoilboard_penetration: 2.0,
            cycle: DrillCycleType::Peck,
            peck_depth: None,
            feed_rate: None,
            retract_z: 2.0,
            spindle_rpm: None,
            selection: Selection::empty(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct ChamferConfig {
    /// Where the material is (W1.3b): `Outside` chamfers a part, `Inside`
    /// chamfers a pocket or a hole. Every ring of the outline is chamfered
    /// into the material; `ops/chamfer.rs` states the rule for hole rings.
    #[param(
        help = "Where the material is. Outside: the outline is a part; its outer edge and the edges \
                of its holes are chamfered. Inside: the outline is a pocket or a hole; its walls \
                are chamfered. The bevel always goes into the material."
    )]
    pub side: ChamferSide,
    #[param(
        help = "Width of the chamfer on the face (mm). Depth computed from tool angle.",
        range = 0.1..=10.0,
    )]
    pub chamfer_width: f64,
    #[param(
        help = "Distance (mm) the V-bit tip runs off the edge into the air, so the tip does not \
                cut. Increases cut depth slightly.",
        range = 0.0..=2.0,
    )]
    pub tip_offset: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl Default for ChamferConfig {
    fn default() -> Self {
        Self {
            side: ChamferSide::Outside,
            chamfer_width: 1.0,
            tip_offset: 0.1,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            spindle_rpm: None,
            selection: Selection::drawing(),
        }
    }
}

/// What a Pocket does with an open path of its selection (geometry
/// selection P6.4, operator ruling O-2). The default is `Skip`: the open
/// path is left out with a note, as before P6.4.
///
/// `ExtendLeft` and `ExtendRight` close each open path by its tangent
/// extension to the stock edge, one tool radius past it (O-2 (B): the tool
/// centre reaches the stock edge), and cut the area on that side of the
/// drawn direction (`selection::extend_to_stock`). The side is in the
/// drawing frame. The GUI "Flip" changes one into the other. A unit enum,
/// so the parameter schema (W5) publishes it as a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum OpenPaths {
    /// Leave the open paths out, with a note.
    #[default]
    Skip,
    /// Extend each open path to the stock and cut the area on its left.
    ExtendLeft,
    /// Extend each open path to the stock and cut the area on its right.
    ExtendRight,
}

impl OpenPaths {
    /// The side the op cuts, or `None` for `Skip`.
    pub fn side(self) -> Option<crate::selection::PathSide> {
        match self {
            OpenPaths::Skip => None,
            OpenPaths::ExtendLeft => Some(crate::selection::PathSide::Left),
            OpenPaths::ExtendRight => Some(crate::selection::PathSide::Right),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OpenPaths::Skip => "Skip",
            OpenPaths::ExtendLeft => "Extend to stock, left",
            OpenPaths::ExtendRight => "Extend to stock, right",
        }
    }
}

/// The help text of the Pocket `cut_past_open_sides` parameter (operator
/// ruling 2026-10-23). The GUI shows it as the hover of the checkbox.
pub const HELP_CUT_PAST_OPEN_SIDES: &str =
    "Clear the stock beyond the edges of the face that have no wall, out to the stock edge.";

/// The help text of the Pocket `open_paths` parameter.
const HELP_OPEN_PATHS: &str = "What the Pocket does with an open path: skip it (with a note), \
     or extend each end along its tangent to one tool radius past the stock edge and cut the \
     area on the left or the right of the drawn direction.";

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct PocketConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=50.0)]
    pub stepover: Option<f64>,
    /// The floor and its reference (geometry selection P3.2, ruling D9).
    /// A file with no key loads `Floor::Unset` (S11): generation refuses
    /// until a floor is set.
    #[serde(default, skip_serializing_if = "Floor::is_unset")]
    #[param(driver_set = DRIVER_SET_FLOOR)]
    pub floor: Floor,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH_PER_PASS, range = 0.1..=50.0)]
    pub depth_per_pass: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    pub climb: bool,
    pub pattern: PocketPattern,
    #[param(help = HELP_ANGLE, range = 0.0..=360.0)]
    pub angle: f64,
    #[param(range = 0.0..=10.0)]
    pub finishing_passes: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// Region-first (`ByArea`, the default) or level-first (`Global`)
    /// (ruling R4). The Layered runner reads it.
    #[serde(default = "default_layered_region_ordering")]
    #[param(help = HELP_REGION_ORDERING)]
    pub region_ordering: RegionOrdering,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
    /// Geometry selection P6.4 (ruling O-2): what the op does with an open
    /// path of its selection. Default `Skip`; a file with no key loads it.
    /// The file always writes the key: the parameter schema (W5) reads the
    /// default from the written config, and W4 check 6 holds that a
    /// required param names a written field.
    #[serde(default)]
    #[param(help = HELP_OPEN_PATHS)]
    pub open_paths: OpenPaths,
    /// Operator ruling 2026-10-23 ("Cut past open sides", opt-in): the
    /// area of each model face (a face or a Z ring) grows out through each
    /// side of the face that has no wall, to the stock edge
    /// (`compute::open_sides`). Default off; a file with no key loads it
    /// off, and the file writes the key only when it is on. The param is
    /// optional, so the schema does not need a written field (W4 check 6).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[param(help = HELP_CUT_PAST_OPEN_SIDES, optional)]
    pub cut_past_open_sides: bool,
}

impl Default for PocketConfig {
    fn default() -> Self {
        Self {
            stepover: None,
            // S11: no rule gives a floor for a drawing.
            floor: Floor::Unset,
            depth_per_pass: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            climb: true,
            pattern: PocketPattern::Contour,
            angle: 0.0,
            finishing_passes: 0,
            spindle_rpm: None,
            region_ordering: default_layered_region_ordering(),
            selection: Selection::drawing(),
            open_paths: OpenPaths::Skip,
            cut_past_open_sides: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct ProfileConfig {
    pub side: ProfileSide,
    /// The floor and its reference (geometry selection P3.2, ruling D9).
    /// A file with no key loads `Floor::Unset` (S11): generation refuses
    /// until a floor is set.
    #[serde(default, skip_serializing_if = "Floor::is_unset")]
    #[param(driver_set = DRIVER_SET_FLOOR)]
    pub floor: Floor,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH_PER_PASS, range = 0.1..=50.0)]
    pub depth_per_pass: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    pub climb: bool,
    /// The minimum count of automatic tabs per loop (P5, S12). Every
    /// straight side that holds a tab gets one, so a loop can take more;
    /// see `dressup::tabs::auto_tabs`. `0` turns the automatic tabs off.
    #[param(
        help = "Minimum holding tabs per loop. Each straight side long enough gets one; extra tabs \
                go to the longest sides. 0 = no automatic tabs.",
        range = 0.0..=20.0,
    )]
    pub tab_count: usize,
    /// The bridge width (P5b, operator ruling 2026-10-19): the width of
    /// the material a tab leaves, not the lift of the tool. The lift is
    /// longer by the tool diameter on a straight side
    /// (`dressup::tabs::straight_tab_lift`).
    #[param(
        help = "Bridge width: the width of the material each holding tab leaves between the part \
                and the stock. The tool lifts over the bridge plus one tool diameter.",
        range = 1.0..=50.0,
    )]
    pub tab_width: f64,
    /// The tab top stands this far above the final floor on every level:
    /// each level below it lifts over the tab (P5b).
    #[param(
        help = "Height of holding tabs from the floor of the cut. Every pass below the tab top lifts \
                over the tab, so the tab keeps this height at any depth per pass.",
        range = 0.5..=20.0,
    )]
    pub tab_height: f64,
    /// Hand-placed tabs (P5, S13): XY points in the drawing frame (the
    /// frame of the model items), each snapped at generation to the
    /// nearest loop the op cuts. A point farther than one tool diameter
    /// from every loop refuses the op. The hand tabs of a loop replace its
    /// automatic tabs; a loop with no hand tab keeps `tab_count`.
    // `optional`: an empty list is not written to the file (no key), so
    // the param is optional by fact.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[param(
        optional,
        help = "Hand-placed tabs: [[x, y], ...] in drawing coordinates. Each snaps to the nearest \
                loop (within one tool diameter) and replaces the automatic tabs of that loop."
    )]
    pub tab_points: Vec<[f64; 2]>,
    #[param(range = 0.0..=10.0)]
    pub finishing_passes: usize,
    pub compensation: CompensationType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// Region-first (`ByArea`, the default) or level-first (`Global`)
    /// (ruling R4). The Layered runner reads it.
    #[serde(default = "default_layered_region_ordering")]
    #[param(help = HELP_REGION_ORDERING)]
    pub region_ordering: RegionOrdering,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
    /// P35 (operator ruling 2026-11-15): the radial stock to leave (mm).
    /// `None` and `0` cut on the line that `side` gives. A positive value
    /// leaves material on the wall; a negative value cuts past the line
    /// (Fusion "Stock to Leave (Radial)",
    /// `research/fusion360_ui_reference.docx`). Where the tool centre goes
    /// per side: `ops::profile::profile_path_reported`. The range is the
    /// magnitude of `stock_to_leave_axial` (10 mm) in the two directions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STOCK_TO_LEAVE_RADIAL, range = -10.0..=10.0)]
    pub stock_to_leave_radial: Option<f64>,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            side: ProfileSide::Outside,
            // S11: no rule gives a floor for a drawing.
            floor: Floor::Unset,
            depth_per_pass: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            climb: true,
            tab_count: 0,
            tab_width: 6.0,
            tab_height: 2.0,
            tab_points: Vec::new(),
            finishing_passes: 0,
            compensation: CompensationType::InComputer,
            spindle_rpm: None,
            region_ordering: default_layered_region_ordering(),
            selection: Selection::drawing(),
            stock_to_leave_radial: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct AdaptiveConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=50.0)]
    pub stepover: Option<f64>,
    /// The floor and its reference (geometry selection P3.2, ruling D9).
    /// A file with no key loads `Floor::Unset` (S11): generation refuses
    /// until a floor is set.
    #[serde(default, skip_serializing_if = "Floor::is_unset")]
    #[param(driver_set = DRIVER_SET_FLOOR)]
    pub floor: Floor,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH_PER_PASS, range = 0.1..=50.0)]
    pub depth_per_pass: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    /// Cut full-width seeding slots before the adaptive passes. Off by
    /// default since G-ADAPTPASSLOAD (2026-09-26): a slot line runs at full
    /// radial immersion, the one 2D Adaptive cut outside the pass load. The
    /// field stays required in a saved file (no serde default), so a project
    /// that saved `true` keeps its slot lines; only a new operation starts
    /// with them off.
    #[param(
        help = "Cut full-width seeding slots before the adaptive passes. A slot line runs at full \
                radial immersion, outside the pass load every other 2D Adaptive cut holds. Off by \
                default."
    )]
    pub slot_clearing: bool,
    #[param(help = HELP_MIN_CUTTING_RADIUS, range = 0.0..=50.0)]
    pub min_cutting_radius: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// Residue cleanup strategy. Defaults to `ContourParallelHybrid`
    /// (helical starter pocket + concentric spiral + gradient-following
    /// in narrow strips + contour-parallel residue sweep). Legacy
    /// behaviour can be restored by setting this to `Legacy`.
    #[serde(default)]
    pub cleanup_strategy: crate::adaptive::CleanupStrategy,
    /// Retired for 2D Adaptive (G-ADAPTPASSLOAD, 2026-09-26): the 2D
    /// planner holds every step to its swept width, the commanded stepover
    /// as radial immersion, whatever this says. Kept so saved projects load
    /// and round-trip unchanged; Adaptive 3D still reads its own field.
    #[serde(default)]
    #[param(
        help = "Not read by 2D Adaptive: every step holds the stepover as radial immersion \
                (sideways width of cut / tool diameter). Kept so saved projects load unchanged."
    )]
    pub engagement_measure: crate::adaptive::EngagementMeasure,
    /// How the main clearing passes are generated: the historical
    /// reactive `Agent`, or the constructive `ContourSpiral` (Stage 1).
    #[serde(default)]
    pub path_strategy: crate::adaptive::PathStrategy2d,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl Default for AdaptiveConfig {
    fn default() -> Self {
        Self {
            stepover: None,
            // S11: no rule gives a floor for a drawing.
            floor: Floor::Unset,
            depth_per_pass: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            tolerance: 0.1,
            // G-ADAPTPASSLOAD (operator decision 2026-09-26): slot lines are
            // full-width slots, outside the pass load; opt-in only.
            slot_clearing: false,
            min_cutting_radius: 0.0,
            spindle_rpm: None,
            cleanup_strategy: crate::adaptive::CleanupStrategy::ContourParallelHybrid,
            engagement_measure: crate::adaptive::EngagementMeasure::DiskArea,
            path_strategy: crate::adaptive::PathStrategy2d::Agent,
            selection: Selection::drawing(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct VCarveConfig {
    /// S11: no rule gives the depth, so a new op has none. Generation
    /// refuses until it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Maximum V-carve plunge depth. Limits how deep the V-bit goes.",
        range = 0.1..=50.0,
    )]
    pub max_depth: Option<f64>,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.01..=10.0)]
    pub stepover: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl Default for VCarveConfig {
    fn default() -> Self {
        Self {
            max_depth: None,
            stepover: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            tolerance: 0.05,
            spindle_rpm: None,
            selection: Selection::drawing(),
        }
    }
}

/// The default glue gap (mm) of an inlay: the vertical gap between the plug
/// face and the pocket floor. The value is the default that the Inlay op
/// shipped with before ruling R2; its help text gave the range
/// 0.05-0.15 mm.
pub const INLAY_GLUE_GAP_DEFAULT_MM: f64 = 0.1;

/// The proud height and the outer margin (mm) of a new Inlay Plug: the
/// Inlay pocket depth before S11. An operator choice, not a derivation; the
/// S11 ruling did not name it, so it stays.
pub const INLAY_PLUG_WASTE_MM: f64 = 3.0;

/// The rule of the Inlay floor band (S11 derivation from the bound tool):
/// `floor_overlap = INLAY_FLOOR_OVERLAP_OVER_D x D`.
///
/// The floor Pocket leaves a strip narrower than one stepover `s` at the
/// wall foot, and a floor corner leaves material at most one cutter radius
/// `r` beyond the foot, so the band is `s + r`. The stepover help text
/// (`HELP_STEPOVER`) gives a roughing stepover of at least 40 % of the
/// diameter: `s = 0.4 D`, `r = 0.5 D`, so the band is `0.9 D`. Before S11
/// the same formula read the raw Pocket stepover 2.0 mm (4.5 mm).
pub const INLAY_FLOOR_OVERLAP_OVER_D: f64 = 0.4 + 0.5;

/// The female pocket of an inlay: the V walls only (ruling R2). A normal
/// Pocket with a flat end mill clears the floor. See `ops::inlay` for the
/// geometry.
#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct InlayConfig {
    /// Pocket depth below the stock top (mm). S11: no rule gives it, so a
    /// new op has none; generation refuses until it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Depth of the inlay pocket below the stock top. This op cuts only the V walls. Add a \
                Pocket with a flat end mill for the floor: the same depth, a Selection machining \
                boundary of the closed shapes of this design, containment Inside, offset minus \
                pocket_depth x \
                tan(half the V angle) (3 mm for a 90 deg bit at 3 mm depth). Cut the Pocket first. \
                Where the floor is narrower than the end mill plus that inset, the Inside \
                clip collapses and the Pocket refuses to generate; use a smaller end mill. Use \
                the same pocket_depth on the Inlay Plug op.",
        range = 0.1..=50.0,
    )]
    pub pocket_depth: Option<f64>,
    /// Width (mm) of the band beyond the wall foot that the V-bit also cuts
    /// at the pocket depth. `None` = the rule from the bound tool
    /// ([`INLAY_FLOOR_OVERLAP_OVER_D`] x D, S11); it follows a tool change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Width of the floor band beyond the wall foot that the V-bit also cuts at the pocket \
                depth. It removes the strip and the corners that the clipped floor Pocket leaves. \
                Use at least the floor Pocket's stepover plus its tool radius. Empty: 0.9 x \
                the tool diameter (a 40 % stepover plus the radius).",
        range = 0.0..=50.0,
    )]
    pub floor_overlap: Option<f64>,
    /// Largest ridge (mm) the V-bit may leave on the floor band. The ring
    /// pitch follows from it and the bit angle (`ops::inlay::floor_ring_pitch`).
    #[param(
        help = "Largest ridge the V-bit may leave on the floor band. The ring pitch is 2 x \
                floor_ridge x tan(half the V angle). Keep it below the glue gap of the plug; the \
                default is half the default gap.",
        range = 0.005..=1.0,
    )]
    pub floor_ridge: f64,
    /// Scan line spacing (mm) over the wall band. The walls do not depend
    /// on it; the first floor ring cuts the whole wall.
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Distance between scan lines over the wall band. The walls do not depend on it: the \
                first floor ring cuts the whole wall.",
        range = 0.05..=50.0,
    )]
    pub stepover: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl InlayConfig {
    /// The floor band (mm) for a tool of diameter `tool_diameter`: the set
    /// value, else [`INLAY_FLOOR_OVERLAP_OVER_D`] x D (S11).
    #[must_use]
    pub fn floor_overlap_for(&self, tool_diameter: f64) -> f64 {
        self.floor_overlap
            .unwrap_or(INLAY_FLOOR_OVERLAP_OVER_D * tool_diameter)
    }
}

impl Default for InlayConfig {
    fn default() -> Self {
        Self {
            // S11: no rule gives the pocket depth.
            pocket_depth: None,
            // S11: the band follows the bound tool
            // (`InlayConfig::floor_overlap_for`).
            floor_overlap: None,
            // Half the default glue gap: a floor ridge then leaves at least
            // half the gap free under the plug face.
            floor_ridge: 0.5 * INLAY_GLUE_GAP_DEFAULT_MM,
            // The Inlay stepover before ruling R2. It sets only the wall
            // band scan, which carries the load and the narrow features.
            stepover: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            tolerance: 0.05,
            spindle_rpm: None,
            selection: Selection::drawing(),
        }
    }
}

/// The male plug of an inlay (ruling R2). It runs in its own project, on
/// the plug board. See `ops::inlay` for the geometry.
#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct InlayPlugConfig {
    /// Depth of the female pocket that the plug fits (mm). Copy it from the
    /// Inlay op. S11: a new op has none; generation refuses until it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Depth of the female pocket that this plug fits. Copy it from the Inlay op. The plug \
                face sits pocket_depth - glue_gap below the design edge (the start depth).",
        range = 0.1..=50.0,
    )]
    pub pocket_depth: Option<f64>,
    /// Vertical gap (mm) between the plug face and the pocket floor.
    #[param(
        help = "Vertical gap between the plug face and the pocket floor, for the glue. The walls \
                touch. 0.05-0.15 mm.",
        range = 0.0..=2.0,
    )]
    pub glue_gap: f64,
    /// Height (mm) that the plug stands proud of the workpiece after it is
    /// seated.
    #[param(
        help = "Height that the plug stands above the workpiece after it is seated. The background \
                is cut to start depth + proud height. Saw or plane this layer off after the glue \
                sets.",
        range = 0.0..=50.0,
    )]
    pub proud_height: f64,
    /// Width (mm) of the flat background ring beyond the wall foot.
    #[param(
        help = "Width of the flat background ring beyond the wall foot. The V-bit clears the design \
                box grown by proud_height x tan(half the V angle) + outer_margin. The board outside \
                stays at full height: saw the plug free inside the ring, or clear the rest with a \
                Face.",
        range = 0.0..=100.0,
    )]
    pub outer_margin: f64,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Max depth per pass of the V-bit through the background.",
        range = 0.1..=50.0,
    )]
    pub depth_per_pass: Option<f64>,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Distance between scan lines. The walls are exact at any stepover; only the \
                background shows ridges.",
        range = 0.05..=50.0,
    )]
    pub stepover: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl InlayPlugConfig {
    /// The plug start depth `pocket_depth - glue_gap` (mm), or `None`
    /// while the pocket depth is not set (S11).
    #[must_use]
    pub fn start_depth(&self) -> Option<f64> {
        self.pocket_depth
            .map(|depth| crate::ops::inlay::plug_start_depth(depth, self.glue_gap))
    }

    /// The deepest cut below the plug board top: start depth plus proud
    /// height (mm), or `None` while the pocket depth is not set (S11).
    #[must_use]
    pub fn total_cut_depth(&self) -> Option<f64> {
        self.start_depth().map(|start| start + self.proud_height)
    }
}

impl Default for InlayPlugConfig {
    fn default() -> Self {
        let pocket = InlayConfig::default();
        Self {
            // S11: no rule gives the pocket depth (copy it from the Inlay).
            pocket_depth: None,
            glue_gap: INLAY_GLUE_GAP_DEFAULT_MM,
            // An operator choice, not a measured constant: the 3 mm Inlay
            // pocket depth before S11, as waste above the joint for the saw
            // cut and the planing. Not in the S11 removal list.
            proud_height: INLAY_PLUG_WASTE_MM,
            // An operator choice: a flat ring as wide as the proud height,
            // where the operator saws the plug free.
            outer_margin: INLAY_PLUG_WASTE_MM,
            depth_per_pass: None,
            // Only the background (waste) shows ridges; the walls are exact
            // at any stepover. The value is the stepover of the Inlay op
            // before ruling R2.
            stepover: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            tolerance: pocket.tolerance,
            spindle_rpm: None,
            selection: Selection::drawing(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct ZigzagConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=50.0)]
    pub stepover: Option<f64>,
    /// The floor and its reference (geometry selection P3.2, ruling D9).
    /// A file with no key loads `Floor::Unset` (S11): generation refuses
    /// until a floor is set.
    #[serde(default, skip_serializing_if = "Floor::is_unset")]
    #[param(driver_set = DRIVER_SET_FLOOR)]
    pub floor: Floor,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH_PER_PASS, range = 0.1..=50.0)]
    pub depth_per_pass: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_ANGLE, range = 0.0..=360.0)]
    pub angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// Region-first (`ByArea`, the default) or level-first (`Global`)
    /// (ruling R4). The Layered runner reads it.
    #[serde(default = "default_layered_region_ordering")]
    #[param(help = HELP_REGION_ORDERING)]
    pub region_ordering: RegionOrdering,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
}

impl Default for ZigzagConfig {
    fn default() -> Self {
        Self {
            stepover: None,
            // S11: no rule gives a floor for a drawing.
            floor: Floor::Unset,
            depth_per_pass: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            angle: 0.0,
            spindle_rpm: None,
            region_ordering: default_layered_region_ordering(),
            selection: Selection::drawing(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct DropCutterConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=50.0)]
    pub stepover: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(
        help = "Lowest Z the tool will descend to during drop-cutter.",
        frame_dependent
    )]
    pub min_z: f64,
    #[param(help = HELP_SLOPE_FROM, range = 0.0..=90.0)]
    pub slope_from: f64,
    #[param(help = HELP_SLOPE_TO, range = 0.0..=90.0)]
    pub slope_to: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// Target scallop (cusp) height in mm for the Suggest pipeline. When
    /// `Some(h)`, the feeds calculator derives `stepover` from the tool's
    /// ball/tapered-ball tip radius via the chord-height formula instead
    /// of the `ae_factor × diameter` default — letting the operator dial a
    /// finish quality directly (e.g. 10 μm scallop → ~0.18 mm step on a
    /// 1 mm ball) rather than a sub-micron formula stepover. `None`
    /// preserves the legacy formula-based stepover and the F-037 smoke
    /// baseline. Has no effect on flat/bull tools (no spherical tip).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Target scallop (cusp) height in mm. When set, Suggest derives stepover from the \
                tool's tip radius instead of the ae_factor formula. No effect on a flat or bull \
                tool.",
        gt = 0.0
    )]
    pub scallop_height: Option<f64>,
    /// G-LINKSTAGE: cap on the XY gap a raster-row-to-row **surface link**
    /// may span, in mm. **Ships at `0.0`, which is OFF** — the input is
    /// returned untouched before the relinker is entered, so this family's
    /// emission is byte-identical to the pre-stage build until an operator
    /// asks for a link (`chain_distance_mm`'s pattern).
    ///
    /// The raster's own linker is the serpentine hookup in
    /// [`crate::toolpath`], whose cap is one grid diagonal
    /// (`hypot(x_step, y_step) * 1.05`). Two runs of one row split by an
    /// excluded cell are two steps apart, so nothing inside a row can link:
    /// on the wanaka island raster that is 953 row fragments and 954 retracts
    /// (`planning/linking_2026-09-09/SPEC.md` §1). With this above zero the
    /// shared stage re-decides each junction on evidence — drop-cutter
    /// sampled so it cannot gouge, lifted clear of anything standing in the
    /// input stock, refused if it leaves the machining regions, and (with
    /// kinematics) kept only when it beats the retract on time.
    #[serde(default)]
    #[param(optional, min = 0.0)]
    pub hookup_mm: f64,
}

impl Default for DropCutterConfig {
    fn default() -> Self {
        Self {
            stepover: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            min_z: -50.0,
            slope_from: 0.0,
            slope_to: 90.0,
            spindle_rpm: None,
            scallop_height: None,
            // OFF. See the field doc: byte-identity for a family that has
            // not opted in is the gate this dial exists to hold.
            hookup_mm: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct Adaptive3dConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=50.0)]
    pub stepover: Option<f64>,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH_PER_PASS, range = 0.1..=50.0)]
    pub depth_per_pass: Option<f64>,
    /// Vertical leave allowance above the surface heightmap. The only
    /// leave-stock dial the `adaptive3d` planner applies, and since L2
    /// the only one it carries: the drop-cutter / dexel heightmap engine
    /// offsets in Z alone. See
    /// `compute::execute::adaptive3d_effective_stock_to_leave`.
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave_axial: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    #[param(help = HELP_MIN_CUTTING_RADIUS, range = 0.0..=50.0)]
    pub min_cutting_radius: f64,
    pub entry_style: Adaptive3dEntryStyle,
    /// Ramp entry: maximum descent angle in degrees, stated or the rule of
    /// the stock material (P29-8 8b, `feeds::entry_rule::EntryAngle`). The
    /// Ramp style reads it; the geodesic helix that has no room falls back
    /// to a ramp at it. Absent (or `"rule"`) is the rule; the writer omits
    /// the rule.
    #[serde(
        default,
        skip_serializing_if = "crate::feeds::entry_rule::EntryAngle::is_rule"
    )]
    #[param(
        help = "Ramp entry angle from horizontal (degrees), for the Ramp entry style. Empty = the rule of the stock material (Easel: 5 hardwood, 20 softwood, plywood, MDF).",
        range = 0.5..=45.0,
    )]
    pub ramp_angle_deg: crate::feeds::entry_rule::EntryAngle,
    /// Helix entry: helix radius as a fraction of the tool's nominal cutting
    /// diameter (`compute::config::helix_entry_diameter_mm`; the tip ball on
    /// a tapered ball, not the shaft). Only honored when `entry_style == Helix`. The engine caps
    /// the radius at the flat bottom (G10 Q6): [`Self::helix_radius_for`].
    #[serde(default = "default_adaptive3d_helix_radius_factor")]
    #[param(
        help = "Helix entry radius as a multiple of the tool diameter.",
        range = 0.05..=0.5,
    )]
    pub helix_radius_factor: f64,
    /// Helix entry: vertical pitch in mm. Only honored when `entry_style == Helix`.
    #[serde(default = "default_adaptive3d_helix_pitch")]
    #[param(
        help = "Vertical drop per revolution of the helical entry move.",
        range = 0.1..=10.0,
    )]
    pub helix_pitch: f64,
    /// Helix or ramp entry: the height (mm) above the material top where
    /// the helix or ramp starts. Below the rapid, the air above that height
    /// is a straight move (operator ruling 2026-09-25: never helix air).
    #[serde(default = "crate::compute::config::default_entry_clearance_mm")]
    #[param(
        help = "Height (mm) above the material top where the helix or ramp entry starts. The air \
                above it is a straight move.",
        range = 0.0..=5.0,
    )]
    pub entry_clearance_mm: f64,
    pub detect_flat_areas: bool,
    pub region_ordering: RegionOrdering,
    #[serde(default = "default_clearing_strategy")]
    pub clearing_strategy: ClearingStrategy,
    /// Load-only field. It was the trochoid trigger cap of the removed
    /// ContourSpiral strategy. No 3D Rough strategy reads it; saved
    /// projects keep it so that they load unchanged.
    #[serde(default = "default_trochoid_cap_mult")]
    #[param(
        gt = 0.0,
        help = "Not read by 3D Rough: the strategy that read it is removed. \
                Kept so saved projects load unchanged."
    )]
    pub trochoid_cap_mult: f64,
    /// Load-only field. It was the engagement quantity of the removed
    /// AgentSearch 2D sub-pass. No 3D Rough strategy reads it; saved
    /// projects keep it so that they load unchanged.
    #[serde(default)]
    #[param(help = "Not read by 3D Rough: the strategy that read it is removed. \
                Kept so saved projects load unchanged.")]
    pub engagement_measure: crate::adaptive::EngagementMeasure,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// F-038: minimum total horizontal cutting length (mm) a marching-squares
    /// region must produce in its 2D adaptive sub-pass (perimeter sweep +
    /// adaptive walk) before the planner commits an entry plunge to it.
    /// Regions whose forecast cut length is below this threshold are dropped
    /// — the entry plunge + tiny cut + retract would otherwise spend more
    /// cycle time on travel than on material removal.
    ///
    /// Row 34: on remaining stock a shorter cut stays when it removes as much
    /// wood (plan area) as a cut of this length at one stepover does.
    #[serde(default = "default_min_region_cut_length_mm")]
    #[param(min = 0.0)]
    pub min_region_cut_length_mm: f64,
    /// F-038b: maximum XY distance (mm) to attempt a keep-tool-down link
    /// between cut groups instead of retract-rapid-plunge. `None` falls
    /// back to a planner-side default of 8 × tool diameter (Fusion HSM's
    /// typical "stay down distance" for roughing). `Some(0.0)` disables
    /// the feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(min = 0.0)]
    pub max_stay_down_distance_mm: Option<f64>,
    /// F-038b: vertical clearance (mm) added on top of the maximum mesh
    /// heightfield sample along a stay-down link. Default 0.5 mm absorbs
    /// dexel/mesh discretisation noise.
    #[serde(default = "default_stay_down_clearance_mm")]
    #[param(min = 0.0)]
    pub stay_down_clearance_mm: f64,
    /// C4 (G-RESTDOC, operator ruling D69 2026-10-28): after each level,
    /// contour the edge of the machining boundary where stock the tool can
    /// reach still stands, so no later level cuts deeper than Depth/Pass
    /// there. Off by default; with it off the output is today's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[param(help = HELP_CONTOUR_EACH_LEVEL)]
    pub contour_each_level: bool,
    /// Rest region filter, area bound (mm²). On remaining stock, at each
    /// Z level a region of material is cut only when its area is at most
    /// this value; a larger region is skipped at that level. `None`: off.
    /// Bound: an area is positive (math), so the value is above 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_REST_MAX_REGION_AREA, gt = 0.0)]
    pub rest_max_region_area_mm2: Option<f64>,
    /// Rest region filter, width bound (mm). On remaining stock, at each
    /// Z level a region of material is cut only when its width (the
    /// diameter of the largest circle inside it) is at most this value; a
    /// broader region is skipped at that level. `None`: off. Bound: a
    /// width is positive (math), so the value is above 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_REST_MAX_REGION_WIDTH, gt = 0.0)]
    pub rest_max_region_width_mm: Option<f64>,
}

/// The help of [`Adaptive3dConfig::rest_max_region_area_mm2`].
const HELP_REST_MAX_REGION_AREA: &str = "Rest only: at each level, cut a region of remaining \
    material only when its area (mm²) is at most this value. A larger region is skipped at that \
    level, not clipped. Empty: off.";

/// The help of [`Adaptive3dConfig::rest_max_region_width_mm`].
const HELP_REST_MAX_REGION_WIDTH: &str = "Rest only: at each level, cut a region of remaining \
    material only when its width (the diameter of the largest circle inside it) is at most this \
    value. Narrow valleys and corners are cut; broad areas are skipped at that level. Empty: off.";

/// The help of [`Adaptive3dConfig::contour_each_level`].
const HELP_CONTOUR_EACH_LEVEL: &str = "After each level, contour the edge of the machining \
    boundary where stock the tool can reach still stands above the level, so no later level \
    cuts deeper than Depth/Pass there. Acts on a rest rough (remaining stock) with a machining \
    boundary. With By Area ordering, fresh or rest, it also cuts the walls of each region at \
    each level. Off by default. Costs time where stock stands beyond the boundary.";

fn default_stay_down_clearance_mm() -> f64 {
    // F-038b: matches dexel cell-height resolution at standard sim
    // settings (~0.5 mm). Larger values forfeit cycle-time savings on
    // tight terrain; smaller values risk grazing the surface on
    // imprecise heightfields.
    0.5
}

fn default_min_region_cut_length_mm() -> f64 {
    // Threshold tuned against the Wanaka Back Rough wall-clock measurement
    // (F-038 finding, 2026-05-27). At 5.0 mm the entry-plunge count dropped
    // from 131→93 (29 %); at 10.0 mm it dropped to 65 (50 %); at 15.0 mm
    // it dropped further with no measurable surface-quality regression on
    // the synthetic terrain fixture. The 15.0 mm value keeps the smoke
    // suite green and represents the "amortise entry overhead over at
    // least 2× tool diameter of cut" heuristic for the Wanaka 6 mm tool.
    15.0
}

impl Default for Adaptive3dConfig {
    fn default() -> Self {
        Self {
            stepover: None,
            depth_per_pass: None,
            stock_to_leave_axial: 0.5,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            tolerance: 0.1,
            min_cutting_radius: 0.0,
            entry_style: Adaptive3dEntryStyle::Plunge,
            ramp_angle_deg: crate::feeds::entry_rule::EntryAngle::Rule,
            helix_radius_factor: default_adaptive3d_helix_radius_factor(),
            helix_pitch: default_adaptive3d_helix_pitch(),
            entry_clearance_mm: crate::compute::config::default_entry_clearance_mm(),
            detect_flat_areas: false,
            region_ordering: RegionOrdering::Global,
            clearing_strategy: ClearingStrategy::ContourParallel,
            trochoid_cap_mult: default_trochoid_cap_mult(),
            engagement_measure: crate::adaptive::EngagementMeasure::DiskArea,
            spindle_rpm: None,
            min_region_cut_length_mm: default_min_region_cut_length_mm(),
            // F-038b: leave the planner to pick 8×diameter at toolpath
            // build time (None) unless the operator explicitly overrides
            // it through the per-op config / CLI flag.
            max_stay_down_distance_mm: None,
            stay_down_clearance_mm: default_stay_down_clearance_mm(),
            contour_each_level: false,
            rest_max_region_area_mm2: None,
            rest_max_region_width_mm: None,
        }
    }
}

/// The load default of the inert `trochoid_cap_mult` field. It keeps the
/// value that the removed ContourSpiral strategy used, so that a project
/// saved without the key reads back the same value.
fn default_trochoid_cap_mult() -> f64 {
    1.6
}

fn default_clearing_strategy() -> ClearingStrategy {
    ClearingStrategy::ContourParallel
}

/// P29-8: the entry values of a new 3D Rough op are the 3D Rough door's
/// rule (`feeds::entry_rule`).
fn adaptive3d_stored_entry() -> crate::feeds::entry_rule::StoredDefault {
    crate::feeds::entry_rule::stored_default(crate::feeds::entry_rule::EntryDoor::Adaptive3d)
}

fn default_adaptive3d_helix_radius_factor() -> f64 {
    adaptive3d_stored_entry().helix_radius_over_d
}

fn default_adaptive3d_helix_pitch() -> f64 {
    adaptive3d_stored_entry().helix_pitch_mm
}

impl Adaptive3dConfig {
    /// The rest region filter of this config: `None` when no bound is set.
    /// The adapter applies it only on remaining stock (`rough_3d.rs`).
    #[must_use]
    pub fn rest_region_filter(&self) -> Option<crate::adaptive3d::RestRegionFilter> {
        (self.rest_max_region_area_mm2.is_some() || self.rest_max_region_width_mm.is_some())
            .then_some(crate::adaptive3d::RestRegionFilter {
                max_area_mm2: self.rest_max_region_area_mm2,
                max_width_mm: self.rest_max_region_width_mm,
            })
    }

    /// The helix radius this config emits on `cutter`: D x
    /// `helix_radius_factor`, capped at the flat bottom (G10 Q6). The rule
    /// is [`crate::feeds::entry_rule::adaptive3d_helix_radius`].
    #[must_use]
    pub fn helix_radius_for(
        &self,
        cutter: &dyn crate::tool::MillingCutter,
    ) -> crate::compute::config::HelixRadius {
        crate::feeds::entry_rule::adaptive3d_helix_radius(self, cutter)
    }
}

/// The help of `WaterlineConfig::helical` (D69 §2).
const HELP_WATERLINE_HELICAL: &str = "Cut each stack of matching rings (a hole, a wall) with one entry: the tool \
     descends along the lower ring from level to level. Off: one entry per ring and level.";

/// The helical waterline is on by default (D69, operator ruling
/// 2026-10-28), also for a file with no `helical` key (W1b).
fn default_waterline_helical() -> bool {
    true
}

/// The help of `WaterlineConfig::climb` and
/// `UnifiedFinishConfig::waterline_climb`.
const HELP_WATERLINE_CLIMB: &str = "True: each waterline ring runs with the material on its right \
     (a climb cut with a clockwise spindle). False: the ring runs the other way (a conventional \
     cut) and keeps its start point.";

/// A waterline ring cuts climb by default (operator ruling 2026-12-11),
/// also for a file with no `climb` or `waterline_climb` key. The one owner
/// of the default of both fields.
fn default_waterline_climb() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct WaterlineConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_Z_STEP, range = 0.05..=20.0)]
    pub z_step: Option<f64>,
    #[param(help = HELP_SAMPLING, range = 0.1..=5.0)]
    pub sampling: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    /// D69 §2 (G-WLCONTINUOUS): the helical waterline. `true`: each chain
    /// of whole rings over consecutive levels (one ring inside the other,
    /// no ring between them, one to one) is ONE entry; the tool descends
    /// along the lower ring (`ops::waterline::helical_waterline`).
    /// `false`: one entry per ring and level.
    ///
    /// W1b (operator ruling 2026-10-28): the key was `continuous`, a dial
    /// no generator read. A file with no `helical` key loads `true`; the
    /// loader reads an old `continuous` key as the old default and says so
    /// (`ProjectLoadWarning::WaterlineHelical`).
    #[serde(default = "default_waterline_helical")]
    #[param(help = HELP_WATERLINE_HELICAL)]
    pub helical: bool,
    /// The cut direction of each ring (`ops::waterline::in_cut_order`).
    /// True: the material is on the right of the travel (a climb cut with a
    /// clockwise spindle). False: the ring runs the other way (a
    /// conventional cut) and keeps its first point. A file with no `climb`
    /// key loads `true`.
    #[serde(default = "default_waterline_climb")]
    #[param(help = HELP_WATERLINE_CLIMB)]
    pub climb: bool,
    /// W1b: the old key `continuous`, as a file before W1b stored it. The
    /// loader reads it ONLY to name the migration: it sets `helical` and
    /// pushes `ProjectLoadWarning::WaterlineHelical`, then clears this
    /// field (`session::project_file`). Never written.
    #[serde(default, rename = "continuous", skip_serializing)]
    #[param(skip = "W1b: the retired key `continuous`, read only by the loader's migration")]
    pub legacy_continuous: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// G-LINKSTAGE: cap on the XY gap a level-to-level **surface link** may
    /// span, in mm. **Ships at `0.0`, which is OFF** — same contract and same
    /// reason as [`DropCutterConfig::hookup_mm`].
    ///
    /// Waterline levels are closed loops, so this family has the most to gain
    /// from the stage's loop rotation — but it does not declare a
    /// [`crate::finish::surface_link::FragmentKind`] yet (the adapter cannot tell a
    /// whole level from a boundary-split arc), so today the stage links and
    /// reorders it without rotating. Declaring the kinds in the generator is
    /// the follow-up.
    #[serde(default)]
    #[param(optional, min = 0.0)]
    pub hookup_mm: f64,
}

impl Default for WaterlineConfig {
    fn default() -> Self {
        Self {
            z_step: None,
            sampling: 0.5,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            // D69: on by default (operator ruling 2026-10-28).
            helical: default_waterline_helical(),
            climb: default_waterline_climb(),
            legacy_continuous: None,
            spindle_rpm: None,
            // OFF. See the field doc.
            hookup_mm: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct PencilConfig {
    #[param(
        help = "Minimum dihedral angle to detect concave edges. 140-170 deg typical.",
        range = 90.0..=180.0,
    )]
    pub bitangency_angle: f64,
    #[param(
        help = "Minimum polyline length to include as a pencil pass.",
        range = 0.5..=50.0,
    )]
    pub min_cut_length: f64,
    #[param(
        help = "Max gap between pencil segments to connect into one pass.",
        range = 0.5..=50.0,
    )]
    pub hookup_distance: f64,
    #[param(range = 0.0..=10.0)]
    pub num_offset_passes: usize,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Lateral step between offset cleanup passes around pencil traces.",
        range = 0.05..=10.0,
    )]
    pub offset_stepover: Option<f64>,
    #[param(help = HELP_SAMPLING, range = 0.1..=5.0)]
    pub sampling: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave: f64,
    /// Reach-gap tolerance (mm): minimum uncut valley depth for the tool-radius-
    /// aware gate to keep a concave seam. Higher = ignore shallow surface texture,
    /// keep only deeper channels. `#[serde(default)]` so older project files load.
    #[serde(default = "crate::finish::pencil::reach_gap_threshold")]
    #[param(
        help = "Keep only valleys this much deeper than the reference finish tool reaches. 0 = \
                trace every detected valley.",
        range = 0.0..=5.0,
    )]
    pub min_valley_depth: f64,
    /// Bisector positioning strength (0 = off, 1 = geometrically correct). Shifts
    /// the trace out along the wall bisector in asymmetric corners so the ball
    /// nestles instead of riding up the steep wall. `#[serde(default)]` so older
    /// project files load.
    #[serde(default = "crate::finish::pencil::bisector_strength_default")]
    #[param(min = 0.0)]
    pub bisector_strength: f64,
    /// Diameter (mm) of the bigger reference (finishing) tool this pencil pass
    /// cleans up after. The gate keeps a seam by how much deeper the pencil tool
    /// reaches than this reference could, so it traces the valleys a bigger bit
    /// missed and skips reachable walls + sub-pencil texture. `#[serde(default)]`
    /// so older project files load.
    #[serde(default = "crate::finish::pencil::reference_tool_diameter_default")]
    #[param(
        help = "Nominal reference-tool diameter the rest gate measures against. Applies only when \
                no library tool is chosen.",
        range = 0.5..=25.0,
    )]
    pub reference_tool_diameter: f64,
    /// Valley-detection algorithm: `dihedral` (mesh crease detection, the
    /// default), `curvature` (curvature crest lines, best for noisy organic
    /// relief) or `rest_depth` (the dual-tool rest field).
    ///
    /// FIN-09 typed this field. It was a `String` parsed by a fallback map,
    /// so a project file that said `rest-depth` ran the dihedral detector and
    /// reported nothing. An unknown token now refuses the load and names the
    /// key. `#[serde(default)]` so a project file that omits it loads.
    #[serde(default)]
    pub detector: crate::finish::pencil::PencilDetector,
    /// Minimum concave curvature |κ₂| (1/mm) a valley must reach for the
    /// `curvature` detector to trace it — the valley significance dial. Low →
    /// every concave seam; high → only deep sharp valleys. `#[serde(default)]`.
    #[serde(default = "crate::finish::pencil::valley_saliency_default")]
    #[param(
        help = "Smallest concave curvature (1/mm) a valley must reach. Low traces every seam; high \
                keeps only deep sharp valleys.",
        range = 0.0..=2.0,
    )]
    pub valley_saliency: f64,
    /// Curvature-tensor smoothing iterations for the `curvature` detector (the
    /// literature denoise — smooths the curvature field, not the geometry).
    /// `#[serde(default)]` so older project files load.
    #[serde(default = "crate::finish::pencil::curvature_smoothing_default")]
    #[param(range = 0.0..=20.0)]
    pub curvature_smoothing: usize,
    /// XY grid cell size (mm) for the `rest_depth` detector's rest field. Smaller
    /// = finer regions, more drops. `#[serde(default)]` so older files load.
    #[serde(default = "crate::finish::pencil::rest_cell_default")]
    #[param(
        help = "XY grid resolution of the rest field the rest-depth detector reads.",
        range = 0.1..=2.0,
    )]
    pub rest_cell_mm: f64,
    /// R1: optional library tool id whose *real* cutter geometry defines the
    /// rest reference (all three detectors). `None` = legacy nominal-diameter
    /// behaviour via `reference_tool_diameter`.
    /// `#[serde(default, skip_serializing_if)]` so older project files load
    /// and files that never set it stay byte-identical on save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Library tool id whose real geometry defines the pencil rest reference (else nominal \
                diameter)"
    )]
    pub reference_tool_id: Option<ToolId>,
    /// G-LINKSTAGE: the reach (mm) of the CLEARANCE-HOP link tier, which is
    /// separate from [`Self::hookup_distance`]. That dial caps the at-depth
    /// tier.
    ///
    /// The two tiers do not give the same result. A link that arrives at
    /// cutting depth removes the next fragment's entry outright. A link that
    /// LIFTS clear of standing material lands from above, so the fragment
    /// keeps its descent, and the lift itself costs travel time.
    ///
    /// * `None` — one cap for both tiers, `hookup_distance`. This is the
    ///   shipped emission, byte for byte. Do NOT read `None` as "the hop
    ///   tier is off": the `gap > hookup_distance` test returns first, so
    ///   the hop test cannot run at `None` (G-PENCILHOP, retracted in
    ///   `fe0227a2`).
    /// * `Some(0.0)` — the OFF switch for the hop tier alone. The pass
    ///   refuses every lifted candidate and counts it in
    ///   [`crate::finish::pencil::PencilLinkReport::hop_too_far`]. The at-depth tier
    ///   does not change, so this is the control arm that separates the two
    ///   tiers on one fixture.
    /// * `Some(d)` — hops reach `d` mm; at-depth links keep
    ///   `hookup_distance`.
    ///
    /// `#[serde(default, skip_serializing_if)]` so older project files load,
    /// and a file that never sets it stays byte-identical on save. The GUI
    /// panel has no widget for it yet — the dial is reachable from a project
    /// file and from MCP `set_toolpath_param`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Reach (mm) of the CLEARANCE-HOP link tier only; hookup_distance caps the at-depth \
                tier. Absent = one cap for both tiers (the shipped emission, byte for byte) — \
                absent does NOT mean the hop tier is off. 0 refuses every hop and keeps the \
                at-depth tier, which is the control arm that separates the two tiers.",
        min = 0.0
    )]
    pub link_hop_distance_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
}

impl Default for PencilConfig {
    fn default() -> Self {
        Self {
            bitangency_angle: 160.0,
            min_cut_length: 2.0,
            hookup_distance: 5.0,
            num_offset_passes: 1,
            offset_stepover: None,
            sampling: 0.5,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            stock_to_leave: 0.0,
            min_valley_depth: crate::finish::pencil::reach_gap_threshold(),
            bisector_strength: crate::finish::pencil::bisector_strength_default(),
            reference_tool_diameter: crate::finish::pencil::reference_tool_diameter_default(),
            detector: crate::finish::pencil::PencilDetector::default(),
            valley_saliency: crate::finish::pencil::valley_saliency_default(),
            curvature_smoothing: crate::finish::pencil::curvature_smoothing_default(),
            rest_cell_mm: crate::finish::pencil::rest_cell_default(),
            reference_tool_id: None,
            // One cap for both tiers — the shipped emission. See the field.
            link_hop_distance_mm: None,
            spindle_rpm: None,
        }
    }
}

impl PencilConfig {
    /// Build the [`crate::finish::pencil::PencilParams`] this operation
    /// traces with — the ONE translation site (FIN-02).
    ///
    /// The two borrowed arguments are what the config cannot hold: the R1
    /// reference cutter, resolved from the library tool the op names, and
    /// the machine envelope the link stage costs against.
    pub fn params(
        &self,
        motion: OpMotion,
        reference_cutter: Option<crate::tool::ToolDefinition>,
        link_kinematics: Option<crate::machine::kinematics::LinkKinematics>,
    ) -> Result<crate::finish::pencil::PencilParams, crate::compute::not_set::NotSet> {
        // P10: the RestDepth detector routes against `cap x offset_stepover`
        // at any pass count, so every pencil reads it.
        let offset_stepover = crate::compute::not_set::required_geometry(
            self.offset_stepover,
            crate::compute::catalog::OperationType::Pencil.label(),
            "offset_stepover",
        )?;
        Ok(self.params_at(motion, reference_cutter, link_kinematics, offset_stepover))
    }

    /// [`Self::params`] with the offset stepover `offset_stepover` (P10:
    /// the caller holds a set value).
    #[must_use]
    pub fn params_at(
        &self,
        motion: OpMotion,
        reference_cutter: Option<crate::tool::ToolDefinition>,
        link_kinematics: Option<crate::machine::kinematics::LinkKinematics>,
        offset_stepover: f64,
    ) -> crate::finish::pencil::PencilParams {
        crate::finish::pencil::PencilParams {
            bitangency_angle: self.bitangency_angle,
            min_cut_length: self.min_cut_length,
            hookup_distance: self.hookup_distance,
            num_offset_passes: self.num_offset_passes,
            offset_stepover,
            sampling: self.sampling,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            stock_to_leave: self.stock_to_leave,
            min_valley_depth: self.min_valley_depth,
            bisector_strength: self.bisector_strength,
            reference_tool_diameter: self.reference_tool_diameter,
            detector: self.detector,
            valley_saliency: self.valley_saliency,
            curvature_smoothing: self.curvature_smoothing,
            rest_cell_mm: self.rest_cell_mm,
            // R1: real reference tool geometry when the op names one; else
            // `None` → the pencil detectors fall back to the nominal
            // `reference_tool_diameter`.
            reference_cutter,
            // P1 W4a: cost the surface-link-vs-retract emit decision against
            // the real machine envelope when one is in scope.
            link_kinematics,
            // G-LINKSTAGE: the clearance-hop tier's own cap. `None` — the
            // default — keeps the at-depth tier's cap, which is the shipped
            // emission byte for byte. `Some(0.0)` refuses every hop and
            // leaves the at-depth tier alone, which is the control arm the
            // measured pair needs (`planning/pencil_linking_2026-09-04.md`,
            // `planning/linking_2026-09-09/SPEC.md` §8).
            link_hop_distance_mm: self.link_hop_distance_mm,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct ScallopConfig {
    #[param(help = HELP_SCALLOP_HEIGHT, range = 0.01..=2.0)]
    pub scallop_height: f64,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    pub direction: ScallopDirection,
    pub continuous: bool,
    #[param(help = HELP_SLOPE_FROM, range = 0.0..=90.0)]
    pub slope_from: f64,
    #[param(help = HELP_SLOPE_TO, range = 0.0..=90.0)]
    pub slope_to: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// A/M7 — cap (mm) on the XY gap a ring-to-ring surface link may span
    /// instead of a full `retract → rapid → replunge` round trip. `0.0`
    /// disables it. See [`crate::finish::scallop::ScallopParams::intra_pass_hookup_mm`]
    /// for what the relink does and refuses to do.
    #[serde(default = "default_scallop_intra_pass_hookup_mm")]
    #[param(min = 0.0)]
    pub intra_pass_hookup_mm: f64,
    /// M8 (2026-09-03) — take the rings from the iso-scallop FIELD instead
    /// of the offset cascade: per-point spacing (no per-ring min-reduction
    /// crawl), the SPEC-CORRECT cosine slope law, and a termination
    /// invariant instead of the `max_rings` cap (retires the
    /// G-SCALLOPBASIN truncation class). Measured on the wanaka board
    /// against the production unified op: 0.875× its time at 2.5 pp better
    /// envelope coverage (`planning/metrology_2026-09-02/FINDINGS.md`
    /// §M7–M8). Default OFF: an absent key loads the legacy cascade
    /// byte-identically. Speed is traded at `scallop_height` and the tool
    /// — never across the surface (operator ruling, 2026-09-03).
    #[serde(default)]
    #[param(optional)]
    pub iso_field: bool,
}

/// 3.0 mm — a little over one Ø3-ball diameter: far enough to catch
/// adjacent-ring junctions, short enough that a link never crosses a
/// feature it did not machine.
///
/// **ON since wave 12**, on a measurement that took two waves to read
/// correctly. On a corrugated all-over scallop fixture: retract round trips
/// 24 → 3 (−87.5%), integrated cycle time 407.9 s → 166.2 s (−59.3%),
/// swept-footprint throughput 4.68 → 11.47 mm²/s (+144.9%), **zero** new
/// collisions at the finest 0.1 mm grid.
///
/// Wave 11 measured all of that and shipped the dial OFF, because a fourth
/// gate reported that `surface_link::relink_fragments` dropped one cut
/// position per link. It does not. The positions it removes are `LeadOut`
/// arc endpoints, relabelled `FinishingCut` by an arc fitter that groups by
/// feed rate rather than intent — one per link because a link deletes a
/// fragment boundary and a lead-out is what terminates one. See
/// `tests/scallop_intra_pass_relink_am7.rs`, which now gates on surface
/// membership rather than on a label, and on the relinker's own
/// position-preservation unit tests in `crate::finish::surface_link`.
///
/// The value is a CAP, not a target: every candidate within it is still
/// drop-cutter sampled for gouge, refused if it would leave the operation's
/// boundary, and (with kinematics) kept only when it beats the retract it
/// replaces.
fn default_scallop_intra_pass_hookup_mm() -> f64 {
    3.0
}

// G-MAXDEPTH (task 4): THE read of each op's link hookup dial, the field
// that `Capabilities::relink_dial` names. The runners and the extra-cut
// link stage read the dial here, so the two cannot read different fields.
// `OperationConfig::link_hookup_mm` dispatches to these.

impl DropCutterConfig {
    /// The link hookup dial (mm): [`Self::hookup_mm`].
    #[must_use]
    pub const fn link_hookup_mm(&self) -> f64 {
        self.hookup_mm
    }
}

impl WaterlineConfig {
    /// The link hookup dial (mm): [`Self::hookup_mm`].
    #[must_use]
    pub const fn link_hookup_mm(&self) -> f64 {
        self.hookup_mm
    }
}

impl ScallopConfig {
    /// The link hookup dial (mm): [`Self::intra_pass_hookup_mm`].
    #[must_use]
    pub const fn link_hookup_mm(&self) -> f64 {
        self.intra_pass_hookup_mm
    }
}

impl UnifiedFinishConfig {
    /// The link hookup dial (mm): [`Self::intra_region_hookup_mm`].
    #[must_use]
    pub const fn link_hookup_mm(&self) -> f64 {
        self.intra_region_hookup_mm
    }
}

impl SteepShallowConfig {
    /// The link hookup dial (mm): [`Self::hookup_mm`].
    #[must_use]
    pub const fn link_hookup_mm(&self) -> f64 {
        self.hookup_mm
    }
}

impl ProjectCurveConfig {
    /// The link hookup dial (mm): [`Self::chain_distance_mm`].
    #[must_use]
    pub const fn link_hookup_mm(&self) -> f64 {
        self.chain_distance_mm
    }
}

impl Default for ScallopConfig {
    fn default() -> Self {
        Self {
            scallop_height: 0.1,
            tolerance: 0.05,
            direction: ScallopDirection::OutsideIn,
            continuous: false,
            slope_from: 0.0,
            slope_to: 90.0,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            stock_to_leave: 0.0,
            spindle_rpm: None,
            intra_pass_hookup_mm: default_scallop_intra_pass_hookup_mm(),
            iso_field: false,
        }
    }
}

impl ScallopConfig {
    /// Build the [`crate::finish::scallop::ScallopParams`] this operation
    /// rings with — the ONE translation site (FIN-02).
    #[must_use]
    pub fn params(
        &self,
        motion: OpMotion,
        link_kinematics: Option<crate::machine::kinematics::LinkKinematics>,
    ) -> crate::finish::scallop::ScallopParams {
        crate::finish::scallop::ScallopParams {
            scallop_height: self.scallop_height,
            tolerance: self.tolerance,
            direction: self.direction,
            continuous: self.continuous,
            slope_from: self.slope_from,
            slope_to: self.slope_to,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            stock_to_leave: self.stock_to_leave,
            // A/M7: the standalone all-over pass is where the unconditional
            // ring retract actually costs — nothing above it relinks.
            intra_pass_hookup_mm: self.link_hookup_mm(),
            link_kinematics,
        }
    }
}

/// P2.c orchestrator config (`planning/unified_finish_planner_design.md`):
/// bands the surface by true-surface slope and runs waterline/scallop/raster
/// per band. Field defaults mirror the standalone `ScallopConfig` /
/// `WaterlineConfig` / `DropCutterConfig` so switching between the
/// standalone three-op stack and this orchestrator at the same tool
/// doesn't silently change feeds/quality (see
/// `unified_finish::UnifiedFinishParams::default`'s doc comment).
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent operator dial of the config file; \
              `waterline_climb` is the fourth (operator ruling 2026-12-11)"
)]
#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct UnifiedFinishConfig {
    /// Slope entering the mid-steep scallop band (deg from horizontal).
    /// Primary new dial — the raster→scallop boundary.
    #[param(
        help = "Slope entering the mid-steep scallop band (deg). Below this: raster.",
        range = 5.0..=85.0,
    )]
    pub steep_threshold_deg: f64,
    /// Slope entering the very-steep waterline band (deg). Advanced
    /// dial — the scallop→waterline boundary.
    #[param(
        help = "Slope entering the very-steep waterline band (deg). Above this: waterline.",
        range = 0.0..=90.0,
    )]
    pub waterline_threshold_deg: f64,
    /// Band overlap at polygon extraction (mm) — `steep_shallow`'s
    /// `overlap_distance` analogue.
    #[param(help = HELP_OVERLAP_MM, range = 0.0..=10.0)]
    pub overlap_mm: f64,
    #[param(help = HELP_SCALLOP_HEIGHT, range = 0.01..=2.0)]
    pub scallop_height: f64,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Distance between raster passes in the shallow band.",
        range = 0.05..=50.0,
    )]
    pub raster_stepover: Option<f64>,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_Z_STEP, range = 0.05..=20.0)]
    pub z_step: Option<f64>,
    #[param(help = HELP_SAMPLING, range = 0.1..=5.0)]
    pub sampling: f64,
    /// Material left on the finished surface (mm), applied as a vertical
    /// `+Z` offset on the cut.
    ///
    /// Honoured by **all three bands** — shallow raster, mid-steep scallop
    /// and very-steep waterline — since F3 / D-16.2 (2026-08-06). Before
    /// that only the scallop band applied it and the other two silently
    /// dropped it; the field carried no doc comment at all, and neither the
    /// GUI dial nor the MCP `ParamDef` said so.
    ///
    /// It is a VERTICAL offset, not a surface-normal one: on a wall at angle
    /// θ from horizontal what remains measured normal to the surface is
    /// `stock_to_leave · cos θ`. That is the repo-wide convention for every
    /// finish operation, so bands and their links stay flush with each other.
    #[param(
        help = "Material left on the finished surface (mm), applied as a VERTICAL +Z offset on the \
                cut. Honoured by all three bands (shallow raster, mid-steep scallop, very-steep \
                waterline) since 2026-08-06 — before that only the scallop band applied it. \
                Vertical, not surface-normal: on a wall at angle theta from horizontal what remains \
                measured normal to the surface is stock_to_leave * cos(theta).",
        range = 0.0..=10.0,
    )]
    pub stock_to_leave: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// v3 S1 claims pipeline (`planning/unified_v3_design.md` §2.1): run
    /// the rest-depth detector inside this op's own generation (against
    /// its own tip cutter) and let claimed creases cut a pencil pass
    /// ADDITIVELY alongside the banded regions (S1 — corridors are not
    /// carved). `false` reproduces the pre-v3 op exactly — no detector
    /// run, no crease claims, no crease node.
    ///
    /// Default `false` (EXPERIMENTAL): the 2026-07-13 A/B measured the
    /// self-probe crease signal as self-defeating for a single-tool op —
    /// the float field marks exactly the valleys the tool cannot reach,
    /// so the crease node cost +22.5% finish time for zero measured
    /// quality gain (on-size share unchanged to the column). A follow-on
    /// region-level territory filter (informally "S2") was tried and
    /// measured ineffective on real terrain (see `min_rest_depth_mm` and
    /// `unified_finish` module doc); `territory_clip` below is the
    /// mechanism that actually delivers rest-territory confinement.
    #[serde(default = "default_unified_finish_pencil_claims")]
    pub pencil_claims: bool,
    /// Territory gate (mm) for the rest-island MEASUREMENT (design doc
    /// §2.1 step 4): under a machined-stock reference, cells where the
    /// measured rest (stock top − pencil drop) is below this are the
    /// skippable territory `territory_clip` (S4) masks into coverage
    /// BEFORE `decompose` runs. An earlier region-level drop filter
    /// (informally "S2") consumed a separate per-cell verdict grid built
    /// from this same threshold and was removed 2026-07-27: it measured
    /// dead on both sides of `territory_clip` (see `unified_finish`
    /// module doc for the full account). Default 0.02mm.
    #[serde(default = "default_unified_finish_min_rest_depth_mm")]
    #[param(
        help = "Smallest rest depth a claimed region must reach before the pencil pass cuts it.",
        range = 0.0..=1.0,
    )]
    pub min_rest_depth_mm: f64,
    /// Which reference the crease detector runs against — a three-valued
    /// dial since A/M6 (`unified_finish::ClaimsReference` doc), resolved to
    /// the two-valued `CreaseReference` at generation time by
    /// `ClaimsReferenceResolution::resolve` and recorded in
    /// [`crate::compute::toolpath_stats::ClaimsReferenceFinding`].
    ///
    /// `Auto` (**the default since A/M6**) uses the machined prior stock when
    /// one is in scope and the analytic self-probe when none is. `SelfProbe`
    /// and `MachinedStock` pin the choice; both keep their exact pre-A/M6
    /// wire names and meanings, so no existing project file changes
    /// behaviour. Only an ABSENT field is affected, and only for an
    /// operation running `pencil_claims` over remaining stock — which is the
    /// case A/M6 measured at −88.7% cutting once corrected.
    ///
    /// Pin `SelfProbe` on a rough→finish chain: a stock-referenced detector
    /// reads roughing terraces as a phantom dendritic crease network (the S1
    /// lesson). `Auto` cannot see the difference — it keys on the presence of
    /// a prior stock, not on its quality — and says so in its finding.
    #[serde(default = "default_unified_finish_claims_reference")]
    pub claims_reference: ClaimsReference,
    /// S4 rest-territory CONFINEMENT (`unified_finish::ClaimsConfig::
    /// territory_clip` doc, process-proof build-list, `planning/
    /// unified_v3_design.md` §0.a / §2.1 step 4): AND a per-cell rest
    /// keep-mask (built from the claims detector's own stock-referenced
    /// rest field, thresholded at `min_rest_depth_mm`) into coverage
    /// BEFORE `decompose` runs, so the conditioning pipeline itself
    /// normalizes the rest islands and every emitted band region IS a
    /// conditioned rest island. Landed because an earlier region-level
    /// whole-island keep-or-drop filter couldn't shrink a giant
    /// conditioned island that merely CONTAINS above-dial rest
    /// somewhere — the wanaka ×2 cascade A/B measured Op B at +47% over
    /// the all-over-tip baseline for exactly that reason (unified_finish
    /// module doc). Meaningful only alongside `pencil_claims = true` and
    /// `claims_reference = MachinedStock`; under `SelfProbe` the
    /// orchestrator warns and skips clipping (the "rest islands" there are
    /// geometric, not material). Default `false` = off, byte-identical to
    /// the pre-S4 op.
    #[serde(default = "default_unified_finish_territory_clip")]
    pub territory_clip: bool,
    /// C2 (`planning/thin_organic_2026-08-27/PROGRAMME.md` Track C, measured
    /// in `FINDINGS.md` §0g–§0k): split every SHALLOW region into monotone
    /// **cells** on the region's own raster lattice, and rotate that lattice
    /// to the region's PCA-minor axis when the region clears
    /// [`crate::geometry::monotone_cells::ELONGATION_GATE`] (3.0). Each cell is
    /// rastered on that ONE shared lattice, so the relinker sees cell-shaped
    /// fragments instead of one dendritic region's worth of them.
    ///
    /// Default `true` since 2026-09-01 (C4 operator surface review passed —
    /// `FINDINGS.md` §7, "C4 ruling"). Pin `false` on an operation to get
    /// the pre-C2 op byte-for-byte.
    ///
    /// What it is NOT, each having been measured and refuted: no per-cell
    /// sweep direction (§0j, a 0.917× cost), no cell TSP (§0j, byte-identical
    /// to emission order because the relinker already reorders), no contour
    /// or per-cell pattern choice (§0k, 0.686×).
    ///
    /// Measured value on the operator's wanaka relief under the realistic
    /// machined-stock link ceiling (§0i): **1.155×** across the top-three
    /// shallow regions, **1.215×** on the one region that clears the
    /// elongation gate. Those are RIG ceilings to approach, not promises.
    /// The C4 rendered-surface review bound adoption because cell seams
    /// change the cusp pattern; the operator passed it 2026-09-01.
    #[serde(default = "default_unified_finish_monotone_cell_decomposition")]
    #[param(
        help = "Split each SHALLOW region into monotone CELLS on the region's own raster lattice, \
                and rotate that lattice to the region's PCA-minor axis when its elongation clears \
                3.0. Every cell is rastered on that ONE shared lattice, so the relinker sees \
                cell-shaped fragments. Default true since 2026-09-01 (C4 operator surface review \
                passed); set false for the pre-C2 op byte-for-byte. NOT a per-cell strategy: \
                per-cell sweep direction (0.917x), cell TSP (byte-identical to emission order) and \
                contour-per-cell (0.686x) were each measured and refuted. Measured value under a \
                realistic machined-stock link ceiling: 1.155x across the reference relief's \
                top-three shallow regions, 1.215x on the one region that clears the elongation gate \
                — rig figures, not promises. Cell seams change the cusp pattern, which is why a \
                rendered-surface review bound adoption."
    )]
    pub monotone_cell_decomposition: bool,
    /// INTRA-region stay-down linking (`planning/unified_v3_design.md`
    /// §9): the maximum XY gap (mm) a gouge-checked, surface-following
    /// link may span between two consecutive cut fragments inside ONE
    /// region. `0.0` disables the pass and reproduces the previous op
    /// byte-for-byte.
    ///
    /// The router has always linked BETWEEN regions this way. Within a
    /// region every fragment junction still paid a full retract-to-safe-Z
    /// round trip, and §9 measured that as the dominant cost: on wanaka ×2
    /// the unified rest-clearer makes 12 780 of them for 17 077 s of
    /// rapids, of which the XY hop — the only part reordering can shorten
    /// — is roughly a tenth.
    ///
    /// A candidate must be within this gap AND gouge-safe (every sampled
    /// point keeps surface contact) AND, when machine kinematics are in
    /// scope, actually faster than the retract it replaces.
    #[serde(default = "default_unified_finish_intra_region_hookup_mm")]
    #[param(min = 0.0)]
    pub intra_region_hookup_mm: f64,
    /// XY gap (mm) the crease-claims node's emitter may bridge with a
    /// stay-down surface feed instead of retracting. See
    /// [`crate::finish::unified_finish::ClaimsConfig::crease_hookup_mm`] — that
    /// emitter links with NO territory boundary, so this is the only lever
    /// on crease links leaving their rest island. Meaningful only
    /// alongside `pencil_claims = true`. Default 5.0 (the historical
    /// `PencilParams::default()` value); `0.0` disables crease linking.
    #[serde(default = "default_unified_finish_crease_hookup_mm")]
    #[param(min = 0.0)]
    pub crease_hookup_mm: f64,
    /// F2 (multi-tool island finishing): island **absorption floor** (mm²)
    /// for [`crate::finish::finish_planner::decompose`]'s min-area step — a
    /// connected band island smaller than this is absorbed into its
    /// surrounding band instead of becoming its own region.
    ///
    /// `None` (**the default, and byte-identical to every pre-F2 project**)
    /// keeps the tool-derived value
    /// [`crate::finish::finish_planner::FinishPlannerParams::for_tool`] computes:
    /// `(2 · cusp_radius)² · 4`, i.e. roughly four tool-diameters². `Some(v)`
    /// overrides that ONE dial and leaves every other planner dial derived.
    ///
    /// Read `for_tool`'s doc before setting this: these are FEATURE SCALES
    /// sized off the tool's CUSP (tip) radius, not its envelope. On a Ø1-tip
    /// / Ø6-shank taper the derived value is 4 mm², not 144 mm².
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Island absorption floor (mm^2) for the finish planner's min-area step: a connected \
                band island smaller than this is absorbed into its surrounding band. null = derive \
                from the tool as (2 * cusp_radius)^2 * 4 (roughly four tool-diameters^2). CUSP \
                radius, not envelope: on a 1 mm-tip / 6 mm-shank taper the derived value is 4 mm^2, \
                not 144 mm^2.",
        min = 0.0
    )]
    pub min_region_area_mm2: Option<f64>,
    /// F2: island **merge radius** (mm) — the morphological close radius
    /// applied to each band mask before regions are extracted. Larger values
    /// merge neighbouring islands into one region; smaller values keep them
    /// apart.
    ///
    /// `None` (**the default, byte-identical to every pre-F2 project**) keeps
    /// the tool-derived `cusp_radius · 0.5` from
    /// [`crate::finish::finish_planner::FinishPlannerParams::for_tool`]. `Some(v)`
    /// overrides that one dial only.
    ///
    /// Cusp radius, not envelope radius — same footgun as
    /// [`Self::min_region_area_mm2`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Island merge radius (mm) — the morphological close radius applied to each band mask \
                before regions are extracted. Larger merges neighbouring islands into one region. \
                null = derive from the tool as cusp_radius * 0.5 (cusp radius, not envelope).",
        min = 0.0
    )]
    pub close_radius_mm: Option<f64>,
    /// F2: band **hysteresis width** (degrees) — a cell leaves a band only
    /// once its slope falls below `enter − hysteresis_deg`, which is what
    /// stops the raw slope masks from storming into O(100) speckled islands.
    ///
    /// `None` (**the default, byte-identical to every pre-F2 project**) keeps
    /// [`crate::finish::finish_planner::FinishPlannerParams::for_tool`]'s fixed
    /// `10.0` — the only one of the three that is a constant rather than a
    /// tool-derived scale. `Some(v)` overrides it.
    ///
    /// It is load-bearing: `for_tool`'s own doc records that `0` makes the
    /// masks storm to O(100) islands. Lower it deliberately or not at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Band hysteresis width (deg): a cell leaves a band only once its slope falls below \
                (enter - hysteresis_deg). null = the planner's fixed 10.0. Load-bearing — at 0 the \
                raw slope masks storm to O(100) speckled islands.",
        range = 0.0..=90.0,
    )]
    pub hysteresis_deg: Option<f64>,
    /// Which sampler builds this op's classification grid (M3 wave 7b —
    /// `planning/review_2026-07-29/CLASSIFICATION_PERF_STUDY.md`).
    ///
    /// **Not a quality or speed dial for users to tune.** It exists so the
    /// M3 COLUMNS A/B can drive the pre-switch drop-cutter classifier and the
    /// production tile-raster one through the identical pipeline, and so a
    /// project that hits a regression has a documented escape hatch that does
    /// not need a rebuild.
    ///
    /// `None` (absent, or null on the wire) runs
    /// [`ClassificationSampler::PRODUCTION`]. A `None` is omitted from
    /// serialisation, so a default project file grows no key. The field is an
    /// `Option` so the schema's null default is a value the setter accepts
    /// (W4 check 6b): null means "not pinned".
    ///
    /// [`ClassificationSampler::PRODUCTION`]: crate::finish::classify_probe::ClassificationSampler::PRODUCTION
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Which sampler fills the classification height grid (M3 COLUMNS). NOT a quality or \
                speed dial: it exists so an A/B can drive the pre-switch drop-cutter classifier and \
                the production tile-raster one through one pipeline, and so a project that hits a \
                regression has an escape hatch that needs no rebuild. Null or absent = tile_raster, \
                the production sampler."
    )]
    pub classification_sampler: Option<crate::finish::classify_probe::ClassificationSampler>,
    /// The cut direction of each ring of the waterline (VerySteep) band,
    /// the same dial as [`WaterlineConfig::climb`]. The scallop and raster
    /// bands do not read it. A file with no `waterline_climb` key loads
    /// `true`.
    #[serde(default = "default_waterline_climb")]
    #[param(help = HELP_WATERLINE_CLIMB)]
    pub waterline_climb: bool,
}

impl Default for UnifiedFinishConfig {
    /// Thresholds locked by the P2.e sweep (2026-07-08) — mirrors
    /// `FinishPlannerParams::for_tool` (see its doc comment for the
    /// measured tradeoffs; waterline 75 because Z-contouring is the most
    /// expensive strategy per area, and 65→55 measured +27% finish time).
    fn default() -> Self {
        Self {
            steep_threshold_deg: 45.0,
            waterline_threshold_deg: 75.0,
            overlap_mm: 2.0,
            scallop_height: 0.1,
            tolerance: 0.05,
            raster_stepover: None,
            z_step: None,
            sampling: 0.5,
            stock_to_leave: 0.0,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            spindle_rpm: None,
            pencil_claims: default_unified_finish_pencil_claims(),
            min_rest_depth_mm: default_unified_finish_min_rest_depth_mm(),
            claims_reference: default_unified_finish_claims_reference(),
            territory_clip: default_unified_finish_territory_clip(),
            monotone_cell_decomposition: default_unified_finish_monotone_cell_decomposition(),
            intra_region_hookup_mm: default_unified_finish_intra_region_hookup_mm(),
            crease_hookup_mm: default_unified_finish_crease_hookup_mm(),
            // F2: absent = derive from the tool, which is what every project
            // written before F2 asks for by construction (the keys are
            // skipped while `None`, so a round-trip adds no noise either).
            min_region_area_mm2: None,
            close_radius_mm: None,
            hysteresis_deg: None,
            classification_sampler: None,
            waterline_climb: default_waterline_climb(),
        }
    }
}

impl UnifiedFinishConfig {
    /// Build the [`crate::finish::finish_planner::FinishPlannerParams`] this
    /// operation decomposes with — the ONE construction site, shared by the
    /// generator (`compute::execute::generate_unified_finish`) and by the F2
    /// sentries.
    ///
    /// Two layers, in order:
    ///
    /// 1. [`crate::finish::finish_planner::FinishPlannerParams::for_tool`] derives
    ///    every dial from `cusp_radius_mm`. **`cusp_radius_mm` must be the
    ///    tool's cusp-forming (TIP) radius** — `MillingCutter::cusp_radius`,
    ///    never `radius()`. Every dial `for_tool` derives is a feature scale,
    ///    and on a tapered ball `radius()` reports the SHANK: a Ø1 tip on a
    ///    6 mm shank made `min_region_area_mm2` 144 mm² instead of 4 and
    ///    `close_radius_mm` 1.5 mm instead of 0.25, which closed and absorbed
    ///    every steep ribbon (design doc §14q).
    /// 2. The op's own dials are written over that. The three band
    ///    thresholds (`steep_threshold_deg`, `waterline_threshold_deg`,
    ///    `overlap_mm`) always apply; the three F2 island-filter dials
    ///    ([`Self::min_region_area_mm2`], [`Self::close_radius_mm`],
    ///    [`Self::hysteresis_deg`]) apply only when `Some`, so `None` leaves
    ///    the derivation of that single field untouched.
    ///
    /// An all-`None` config therefore reproduces the pre-F2 planner params
    /// exactly — byte-identical output, which is what
    /// `unified_finish_planner_dials_f2.rs` pins.
    #[must_use]
    pub fn planner_params(&self, cusp_radius_mm: f64) -> FinishPlannerParams {
        let mut planner = FinishPlannerParams::for_tool(cusp_radius_mm);
        planner.steep_threshold_deg = self.steep_threshold_deg;
        planner.waterline_threshold_deg = self.waterline_threshold_deg;
        planner.overlap_mm = self.overlap_mm;
        if let Some(v) = self.min_region_area_mm2 {
            planner.min_region_area_mm2 = v;
        }
        if let Some(v) = self.close_radius_mm {
            planner.close_radius_mm = v;
        }
        if let Some(v) = self.hysteresis_deg {
            planner.hysteresis_deg = v;
        }
        planner
    }

    /// Build the [`crate::finish::unified_finish::UnifiedFinishParams`] the
    /// three band arms cut with — the ONE translation site (FIN-02), and the
    /// sibling of [`Self::planner_params`].
    ///
    /// The config carries 25 fields and this takes 13. The rest are not
    /// forgotten: [`Self::planner_params`] takes the decomposition dials,
    /// and the claims dials are read by the operation adapter, which is the
    /// only layer that can see the stock in scope.
    ///
    /// # Errors
    ///
    /// P10: an unset `z_step` or `raster_stepover`.
    pub fn params(
        &self,
        motion: OpMotion,
    ) -> Result<crate::finish::unified_finish::UnifiedFinishParams, crate::compute::not_set::NotSet>
    {
        let label = crate::compute::catalog::OperationType::UnifiedFinish.label();
        Ok(self.params_at(
            motion,
            crate::compute::not_set::required_geometry(self.z_step, label, "z_step")?,
            crate::compute::not_set::required_geometry(
                self.raster_stepover,
                label,
                "raster_stepover",
            )?,
        ))
    }

    /// [`Self::params`] with the Z step `z_step` and the raster stepover
    /// `raster_stepover` (P10: the caller holds set values).
    #[must_use]
    pub fn params_at(
        &self,
        motion: OpMotion,
        z_step: f64,
        raster_stepover: f64,
    ) -> crate::finish::unified_finish::UnifiedFinishParams {
        crate::finish::unified_finish::UnifiedFinishParams {
            scallop_height: self.scallop_height,
            tolerance: self.tolerance,
            raster_stepover,
            z_step,
            sampling: self.sampling,
            stock_to_leave: self.stock_to_leave,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            intra_region_hookup_mm: self.link_hookup_mm(),
            classification_sampler: self
                .classification_sampler
                .unwrap_or(crate::finish::classify_probe::ClassificationSampler::PRODUCTION),
            monotone_cell_decomposition: self.monotone_cell_decomposition,
            waterline_climb: self.waterline_climb,
        }
    }
}

fn default_unified_finish_pencil_claims() -> bool {
    false
}

fn default_unified_finish_min_rest_depth_mm() -> f64 {
    0.02
}

/// A/M6: **`Auto`, not `SelfProbe`.**
///
/// The decision, and why it is not "keep the old default and warn":
/// `self_probe` is the right reference for a first finish op and the wrong
/// one for a rest op in a cascade, so the correct value is contextual and a
/// fixed default is wrong half the time by construction. Deriving it makes
/// the common case right; the two explicit variants remain for the case the
/// derivation cannot see (a rough prior).
///
/// The blast radius is deliberately small. `pencil_claims` defaults `false`,
/// and with it off this dial is inert — no claims pipeline runs at all — so
/// the only projects whose behaviour can move are those that turned claims
/// on AND left `claims_reference` unwritten AND cut remaining stock. Any
/// project file that names a value keeps it (`ClaimsReference` doc: the two
/// pre-A/M6 wire names are unchanged), and every resolution is recorded in
/// [`crate::compute::toolpath_stats::ClaimsReferenceFinding`], so a behaviour change
/// arrives with its own explanation rather than silently.
fn default_unified_finish_claims_reference() -> ClaimsReference {
    ClaimsReference::Auto
}

fn default_unified_finish_territory_clip() -> bool {
    false
}

/// **ON since 2026-09-01 — an operator's call, on the C4 surface review.**
///
/// C2 shipped INERT (X5) until the C4 rendered-surface review passed
/// (`planning/thin_organic_2026-08-27/FINDINGS.md` §7, "C4 ruling"). An
/// absent key now loads `true`: a legacy project file gets the cell
/// decomposition. A project that pins `false` keeps `false` — that is the
/// per-operation opt-out, and the X5 back-compat test pins both directions.
///
/// Kept in lockstep with
/// [`crate::finish::unified_finish::UnifiedFinishParams::default`]'s own value — a
/// core default and a serde default that disagree is a divergence class this
/// repo has already found twice.
fn default_unified_finish_monotone_cell_decomposition() -> bool {
    true
}

/// **ON at 6.0 mm since 2026-08-03 — an operator's call, on measured
/// evidence.**
///
/// This dial was default-OFF through waves 11 and 12 on the rule "flip after
/// the measurement, not before it". Wave 12 took the measurement, on the
/// synthetic two-groove plateau, and cleared the blocker wave 11 had cited
/// (`relink_fragments` does not drop cut positions — bisected four ways):
///
/// | | off | on (6.0 mm) |
/// |---|---|---|
/// | moves | 1437 | 1301 |
/// | retract trips | 85 | **8** (−90.6%) |
/// | cycle time | 238.94 s | **130.65 s** (−45.3%) |
/// | swept footprint | 850 mm² | **850 mm²** (identical) |
/// | mm²/s | 3.5574 | **6.5061** (+82.9%) |
///
/// Wave 12 still declined to flip it, and was right to: unlike scallop's
/// ring-to-ring case this is a region-level trade whose value depends on how
/// the planner's router links regions afterwards, and that belongs to an
/// operator with a real part in front of them rather than to a synthetic
/// plateau. **That operator was asked directly, in the Checkpoint D session
/// (2026-08-03), with the table above as the evidence, and answered: ON at
/// 6.0** — to be re-checked at the end-of-programme live validation.
///
/// So the authority for this value is not a measurement and not a default
/// anyone drifted into; it is the ruling wave 12 explicitly deferred to.
/// The safety invariant travels with it: keeping the tool down must never ADD
/// retract round trips
/// (`retract_trip_channel_am7::intra_region_hookup_ships_on_by_operator_ruling`).
fn default_unified_finish_intra_region_hookup_mm() -> f64 {
    6.0
}

/// Historical `PencilParams::default().hookup_distance`: what every
/// crease-node measurement before 2026-07-27 ran with.
fn default_unified_finish_crease_hookup_mm() -> f64 {
    5.0
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct SteepShallowConfig {
    #[param(
        help = "Angle dividing steep (waterline) from shallow (raster) regions.",
        range = 10.0..=80.0,
    )]
    pub threshold_angle: f64,
    #[param(help = HELP_OVERLAP_MM, range = 0.0..=10.0)]
    pub overlap_distance: f64,
    #[param(
        help = "Extra clearance from vertical walls.",
        range = 0.0..=10.0,
    )]
    pub wall_clearance: f64,
    pub steep_first: bool,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=50.0)]
    pub stepover: Option<f64>,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_Z_STEP, range = 0.05..=20.0)]
    pub z_step: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_SAMPLING, range = 0.1..=5.0)]
    pub sampling: f64,
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave: f64,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// G-LINKSTAGE (W6.4.6): cap on the XY gap a link between two runs of
    /// one half may span, in mm. **Ships at `0.0`, which is OFF**: the same
    /// contract and the same reason as [`DropCutterConfig::hookup_mm`]. The
    /// steep half links inside one Z level only, so its depth order stays.
    /// On a rest pass each link reads the op's link ceiling
    /// (`LinkCeilingNeed::WithRemainingStock`).
    #[serde(default)]
    #[param(optional, min = 0.0)]
    pub hookup_mm: f64,
}

impl Default for SteepShallowConfig {
    fn default() -> Self {
        Self {
            threshold_angle: 45.0,
            overlap_distance: 1.0,
            wall_clearance: 0.5,
            steep_first: true,
            stepover: None,
            z_step: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            sampling: 0.5,
            stock_to_leave: 0.0,
            tolerance: 0.05,
            spindle_rpm: None,
            // OFF. See the field doc.
            hookup_mm: 0.0,
        }
    }
}

impl SteepShallowConfig {
    /// Build the [`crate::finish::steep_shallow::SteepShallowParams`] this
    /// operation bands with — the ONE translation site (FIN-02).
    ///
    /// # Errors
    ///
    /// P10: an unset `stepover` or `z_step`.
    pub fn params(
        &self,
        motion: OpMotion,
    ) -> Result<crate::finish::steep_shallow::SteepShallowParams, crate::compute::not_set::NotSet>
    {
        Ok(crate::finish::steep_shallow::SteepShallowParams {
            threshold_angle: self.threshold_angle,
            overlap_distance: self.overlap_distance,
            wall_clearance: self.wall_clearance,
            steep_first: self.steep_first,
            stepover: crate::compute::not_set::required_geometry(
                self.stepover,
                crate::compute::catalog::OperationType::SteepShallow.label(),
                "stepover",
            )?,
            z_step: crate::compute::not_set::required_geometry(
                self.z_step,
                crate::compute::catalog::OperationType::SteepShallow.label(),
                "z_step",
            )?,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            sampling: self.sampling,
            stock_to_leave: self.stock_to_leave,
            tolerance: self.tolerance,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct RampFinishConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(
        help = "Maximum Z step between ramp passes.",
        range = 0.05..=10.0,
    )]
    pub max_stepdown: Option<f64>,
    #[param(help = HELP_SLOPE_FROM, range = 0.0..=90.0)]
    pub slope_from: f64,
    #[param(help = HELP_SLOPE_TO, range = 0.0..=90.0)]
    pub slope_to: f64,
    pub direction: CutDirection,
    pub order_bottom_up: bool,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_SAMPLING, range = 0.1..=5.0)]
    pub sampling: f64,
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave: f64,
    #[param(help = HELP_TOLERANCE, range = 0.01..=1.0)]
    pub tolerance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
}

impl Default for RampFinishConfig {
    fn default() -> Self {
        Self {
            max_stepdown: None,
            slope_from: 30.0,
            slope_to: 90.0,
            direction: CutDirection::Climb,
            order_bottom_up: false,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            sampling: 0.5,
            stock_to_leave: 0.0,
            tolerance: 0.05,
            spindle_rpm: None,
        }
    }
}

impl RampFinishConfig {
    /// Build the [`crate::finish::ramp_finish::RampFinishParams`] this
    /// operation ramps with — the ONE translation site (FIN-02).
    ///
    /// # Errors
    ///
    /// P10: an unset `max_stepdown`.
    pub fn params(
        &self,
        motion: OpMotion,
    ) -> Result<crate::finish::ramp_finish::RampFinishParams, crate::compute::not_set::NotSet> {
        Ok(self.params_at(
            motion,
            crate::compute::not_set::required_geometry(
                self.max_stepdown,
                crate::compute::catalog::OperationType::RampFinish.label(),
                "max_stepdown",
            )?,
        ))
    }

    /// [`Self::params`] with the step `max_stepdown` (P10: the caller holds
    /// a set value).
    #[must_use]
    pub fn params_at(
        &self,
        motion: OpMotion,
        max_stepdown: f64,
    ) -> crate::finish::ramp_finish::RampFinishParams {
        crate::finish::ramp_finish::RampFinishParams {
            max_stepdown,
            slope_from: self.slope_from,
            slope_to: self.slope_to,
            direction: self.direction,
            order_bottom_up: self.order_bottom_up,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            sampling: self.sampling,
            stock_to_leave: self.stock_to_leave,
            tolerance: self.tolerance,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct SpiralFinishConfig {
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=20.0)]
    pub stepover: Option<f64>,
    pub direction: SpiralDirection,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
}

impl Default for SpiralFinishConfig {
    fn default() -> Self {
        Self {
            stepover: None,
            direction: SpiralDirection::InsideOut,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            stock_to_leave: 0.0,
            spindle_rpm: None,
        }
    }
}

impl SpiralFinishConfig {
    /// Build the [`crate::finish::spiral_finish::SpiralFinishParams`] this
    /// operation spirals with — the ONE translation site (FIN-02).
    ///
    /// # Errors
    ///
    /// P10: an unset `stepover`.
    pub fn params(
        &self,
        motion: OpMotion,
    ) -> Result<crate::finish::spiral_finish::SpiralFinishParams, crate::compute::not_set::NotSet>
    {
        Ok(crate::finish::spiral_finish::SpiralFinishParams {
            stepover: crate::compute::not_set::required_geometry(
                self.stepover,
                crate::compute::catalog::OperationType::SpiralFinish.label(),
                "stepover",
            )?,
            direction: self.direction,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            stock_to_leave: self.stock_to_leave,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct RadialFinishConfig {
    #[param(
        help = "Angle (degrees) between two spokes. Must be at least 1 degree and finite: \
                `radial_finish` computes the spoke count as `360.0 / angular_step`, so a zero gives \
                `inf` and casts to `usize::MAX` spokes, and a negative value casts to zero spokes \
                and emits nothing (N10). Floor in the schema: operator ruling 2026-10-15.",
        min = 1.0,
        max = 90.0
    )]
    pub angular_step: f64,
    #[param(
        help = "Distance (mm) between two sample points along one spoke. Must be at least 0.1 mm \
                and finite: `radial_finish` computes the point count as `max_radius / \
                point_spacing`, so a zero overflows the point allocation and a negative value \
                leaves one point per spoke and emits nothing (N10). Floor in the schema: operator \
                ruling 2026-10-15.",
        min = 0.1,
        max = 5.0
    )]
    pub point_spacing: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
}

impl Default for RadialFinishConfig {
    fn default() -> Self {
        Self {
            angular_step: 5.0,
            point_spacing: 0.5,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            stock_to_leave: 0.0,
            spindle_rpm: None,
        }
    }
}

impl RadialFinishConfig {
    /// Build the [`crate::finish::radial_finish::RadialFinishParams`] this
    /// operation rays with — the ONE translation site (FIN-02).
    #[must_use]
    pub fn params(&self, motion: OpMotion) -> crate::finish::radial_finish::RadialFinishParams {
        crate::finish::radial_finish::RadialFinishParams {
            angular_step: self.angular_step,
            point_spacing: self.point_spacing,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            stock_to_leave: self.stock_to_leave,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct HorizontalFinishConfig {
    #[param(
        help = "Max slope angle (degrees) to consider a surface flat/horizontal.",
        range = 1.0..=30.0,
    )]
    pub angle_threshold: f64,
    /// P10 (ruling D8): `None` until a tool gives the rule value
    /// (`compute::geometry_default`) or the operator sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_STEPOVER, range = 0.05..=20.0)]
    pub stepover: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    #[param(help = HELP_STOCK_TO_LEAVE_AXIAL, range = 0.0..=10.0)]
    pub stock_to_leave: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
}

impl Default for HorizontalFinishConfig {
    fn default() -> Self {
        Self {
            angle_threshold: 5.0,
            stepover: None,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            stock_to_leave: 0.0,
            spindle_rpm: None,
        }
    }
}

impl HorizontalFinishConfig {
    /// Build the
    /// [`crate::finish::horizontal_finish::HorizontalFinishParams`] this
    /// operation slices with — the ONE translation site (FIN-02).
    pub fn params(
        &self,
        motion: OpMotion,
    ) -> Result<
        crate::finish::horizontal_finish::HorizontalFinishParams,
        crate::compute::not_set::NotSet,
    > {
        Ok(crate::finish::horizontal_finish::HorizontalFinishParams {
            angle_threshold: self.angle_threshold,
            stepover: crate::compute::not_set::required_geometry(
                self.stepover,
                crate::compute::catalog::OperationType::HorizontalFinish.label(),
                "stepover",
            )?,
            feed_rate: motion.feed_rate,
            plunge_rate: motion.plunge_rate,
            safe_z: motion.safe_z,
            stock_to_leave: self.stock_to_leave,
        })
    }
}

/// Which side of the mesh to project the curve onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectCurveDirection {
    /// Project from above — tool contacts the top surface.
    #[default]
    FromAbove,
    /// Project from below — tool contacts the bottom surface.
    FromBelow,
}

impl ProjectCurveDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::FromAbove => "From Above",
            Self::FromBelow => "From Below",
        }
    }
}

/// How Project Curve finds the tool tip Z at each sample of the curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectCurveProjection {
    /// Drop the real cutter on the surface. The tool body touches the
    /// surface and the tip stops there, so the surface is protected.
    #[default]
    Cutter,
    /// Put the tip at the surface Z under the sample point, plus the depth.
    /// The tool body is not tested against the surface: on a wall steeper
    /// than the tool flank, the body cuts the far surface. Use it when the
    /// tool cuts from the other side, or into material that a later
    /// operation removes.
    Point,
}

impl ProjectCurveProjection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cutter => "Cutter",
            Self::Point => "Point",
        }
    }
}

/// The caution text for [`ProjectCurveProjection::Point`]. One string for
/// the static diagnostic, the parameter help and the GUI hover text.
pub const PROJECT_CURVE_POINT_CAUTION: &str = "Point projection does not protect the far \
     surface: the tool body can cut it. Use only when the tool cuts from the other side or \
     into material that is removed later.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ParamEnum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectCurveSide {
    /// Tool centerline rides exactly on the curve.
    #[default]
    Center,
    /// Closed rings only — offset inward by tool radius before projecting.
    /// Open rings fall back to Center.
    Inside,
    /// Closed rings only — offset outward by tool radius before projecting.
    /// Open rings fall back to Center.
    Outside,
}

impl ProjectCurveSide {
    pub fn label(self) -> &'static str {
        match self {
            Self::Center => "On Line",
            Self::Inside => "Inside",
            Self::Outside => "Outside",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, OpParams)]
pub struct ProjectCurveConfig {
    /// S11: no rule gives the depth, so a new op has none. Generation
    /// refuses until it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_DEPTH, range = -20.0..=20.0)]
    pub depth: Option<f64>,
    /// P33 (operator ruling 2026-11-15: "For multiple passes that should be
    /// built into the toolpath"): the largest depth (mm) of one pass.
    /// `None`, the default, cuts the full depth in one pass, the path of an
    /// op with no key. With a value the op cuts the curve in passes from
    /// the op top Z down (`ops::project_curve::ladder_passes`); from
    /// remaining stock (P35, P35 H) from the wood that the tool touches at
    /// each sample. The range is the range of the Trace depth per pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_PROJECT_CURVE_DEPTH_PER_PASS, range = 0.1..=20.0)]
    pub depth_per_pass: Option<f64>,
    #[param(
        help = "Distance between sample points along curves. Smaller = smoother. Minimum 0.01 mm (operator ruling 2026-10-15).",
        range = 0.01..=5.0,
    )]
    pub point_spacing: f64,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub feed_rate: Option<f64>,
    /// S11: `None` until Suggest or the operator sets it. Generation
    /// refuses an unset feed ("no feeds data for this tool").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub plunge_rate: Option<f64>,
    /// Feed (mm/min) of a helix or ramp entry through material. `None`
    /// uses the plunge feed (the behaviour before the field). A straight
    /// feed through air and a straight plunge peck keep their own feeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = RAMP_FEED_RATE_HELP, gt = 0.0)]
    pub ramp_feed_rate: Option<f64>,
    /// Optional separate surface model for projection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_model_id: Option<crate::ids::ModelId>,
    /// Project from above (Z-down, default) or below (Z-up).
    #[serde(default)]
    pub direction: ProjectCurveDirection,
    /// Tool radius compensation side. Closed rings only; open rings ignore it.
    #[serde(default)]
    pub side: ProjectCurveSide,
    /// How the tip Z is found at each sample. `Cutter` (the default) drops
    /// the real cutter; `Point` puts the tip at the surface Z plus the
    /// depth. See [`ProjectCurveProjection`].
    #[serde(default)]
    #[param(
        help = "How the tip Z is found at each sample. `cutter` (the default) drops the real cutter \
                on the surface, so the tool body does not cut the surface. `point` puts the tip at \
                the surface Z under the sample plus the depth, at every curve vertex and at most \
                `point_spacing` apart between vertices. Point projection does not protect the far \
                surface: the tool body can cut it. Use only when the tool cuts from the other side \
                or into material that is removed later."
    )]
    pub projection: ProjectCurveProjection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(gt = 0.0)]
    pub spindle_rpm: Option<u32>,
    /// Cap (mm) on the XY gap between two projected chains that may be
    /// joined by a single clearance-height link instead of a full
    /// `retract → rapid → replunge` round trip. `0.0` — the shipped
    /// default — disables chaining entirely and keeps every existing
    /// project byte-identical.
    ///
    /// A rivers/engraving DXF is hundreds of short chains, and each one
    /// costs two safe-Z legs however short the hop between them is, so the
    /// air on this family is COUNT-bound. See
    /// [`crate::finish::surface_link::relink_fragments`] for what the link does and
    /// [`crate::finish::surface_link::LinkCeiling`] for why it travels above the
    /// standing material rather than on the mesh.
    #[serde(default = "default_project_curve_chain_distance_mm")]
    #[param(
        help = "Cap (mm) on the XY gap between two projected chains that may be joined by one \
                clearance-height link instead of a full retract/rapid/replunge round trip. `0.0` \
                (the default) disables chaining and emits exactly what this operation always did. \
                The value is a CAP, not a target: every candidate inside it is still drop-cutter \
                sampled for gouge, refused if it would leave the operation's boundary, lifted clear \
                of standing material, and refused outright when that clearance reaches safe Z.",
        range = 0.0..=25.0,
    )]
    pub chain_distance_mm: f64,
    /// The items this op cuts (geometry selection P2.3b, DESIGN 3.1). A
    /// file with no `selection` key loads the drawing rule: every drawing
    /// item of the toolpath model that the op can cut (the files that omit
    /// the key were written while it was the op default; W3h).
    #[serde(
        default = "Selection::drawing",
        skip_serializing_if = "Selection::is_drawing"
    )]
    #[param(driver_set = DRIVER_SET_SELECTION)]
    pub selection: Selection,
    /// P35 F (operator ruling 2026-11-16, "2 mm tool slot"): the lateral
    /// offset (mm) of the tool centre line from the drawn curve, in XY,
    /// before the projection. `None` and `0` cut on the curve. An open
    /// path: positive is to the left of the drawn direction. A closed
    /// ring: positive is out of the area that the ring closes. It adds to
    /// `side`. See `ops::project_curve::lateral_curves`. The range is the
    /// range of the Profile `stock_to_leave_radial`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(help = HELP_PROJECT_CURVE_LATERAL_OFFSET, range = -10.0..=10.0)]
    pub lateral_offset: Option<f64>,
    /// P35 G (operator ruling 2026-11-16, "Shallower V there"): the op
    /// lifts each sample so that the wood over the tip is never more than
    /// the flute length of the tool (`compute::execute::curve`,
    /// `keep_within_flute`). It reads the remaining stock; with a Fresh
    /// stock source the op refuses. Default off; a file with no key loads
    /// it off, and the file writes the key only when it is on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[param(help = HELP_PROJECT_CURVE_KEEP_WITHIN_FLUTE, optional)]
    pub keep_within_flute_length: bool,
}

/// `0.0` — chaining OFF.
///
/// Unlike scallop's ring relink (which ships on at 3.0 mm), project_curve
/// runs on stock that has usually NOT been cleared down to the mesh, so
/// every link is priced against a material ceiling the operator has not
/// necessarily simulated yet. Shipping it off keeps every saved project and
/// every emitted program byte-identical; an operator who wants the air back
/// opts in per operation.
fn default_project_curve_chain_distance_mm() -> f64 {
    0.0
}

impl Default for ProjectCurveConfig {
    fn default() -> Self {
        Self {
            depth: None,
            depth_per_pass: None,
            point_spacing: 0.5,
            feed_rate: None,
            plunge_rate: None,
            ramp_feed_rate: None,
            surface_model_id: None,
            direction: ProjectCurveDirection::FromAbove,
            side: ProjectCurveSide::Center,
            projection: ProjectCurveProjection::Cutter,
            spindle_rpm: None,
            chain_distance_mm: default_project_curve_chain_distance_mm(),
            selection: Selection::drawing(),
            lateral_offset: None,
            keep_within_flute_length: false,
        }
    }
}

// ---------------------------------------------------------------------------
// OperationParams trait implementations
// ---------------------------------------------------------------------------

/// The `DepthSemantics` value a config reports, from one declared form.
///
/// A separate macro because a `macro_rules!` body cannot take an
/// expression written at the call site that names `self` — hygiene keeps
/// the two `self`s apart. A FORM plus a field name carries the same
/// information and reads as a declaration. `ExplicitOptional(field)` reads an
/// `Option<f64>` depth: `None` is `DepthSemantics::Unset` (S11).
/// `ExplicitFromOptional(method)` names a
/// method for a depth that no single field holds (the inlay plug).
/// `OfTool(method)` names a method that gives the depth rule of the tool.
/// `Floor(field)` reads a [`Floor`] (P3.2): `Top { depth }` is `Explicit`,
/// every other reference is `Resolved`.
macro_rules! depth_semantics_form {
    ($s:ident, Explicit($f:ident)) => {
        DepthSemantics::Explicit($s.$f)
    };
    ($s:ident, ExplicitOptional($f:ident)) => {
        match $s.$f {
            Some(depth) => DepthSemantics::Explicit(depth),
            None => DepthSemantics::Unset,
        }
    };
    ($s:ident, ExplicitFromOptional($m:ident)) => {
        match $s.$m() {
            Some(depth) => DepthSemantics::Explicit(depth),
            None => DepthSemantics::Unset,
        }
    };
    ($s:ident, Floor($f:ident)) => {
        match $s.$f.depth_below_top() {
            Some(depth) => DepthSemantics::Explicit(depth),
            None => DepthSemantics::Resolved,
        }
    };
    ($s:ident, DerivedStockTop($f:ident)) => {
        DepthSemantics::DerivedStockTop($s.$f.abs())
    };
    ($s:ident, OfTool($m:ident)) => {
        DepthSemantics::OfTool($s.$m())
    };
    ($s:ident, None) => {
        DepthSemantics::None
    };
}

/// The accessors of one role clause of `impl_operation_params!` (F163).
///
/// `none` emits nothing: the trait default answers `None` and refuses the
/// write. `extra` (stepover only) emits nothing either, because the
/// config's `extra` block writes the accessors. A field name emits the
/// accessors. The literal arms come first, so `none` is never read as a
/// field name.
macro_rules! op_role {
    (ramp_feed_rate: none) => {};
    (ramp_feed_rate: $f:ident) => {
        fn ramp_feed_rate(&self) -> Option<f64> {
            self.$f
        }
        fn set_ramp_feed_rate(&mut self, value: Option<f64>) -> bool {
            self.$f = value;
            true
        }
    };
    (stepover: none) => {};
    (stepover: extra) => {};
    (stepover: $f:ident) => {
        fn stepover(&self) -> Option<f64> {
            self.$f
        }
        fn set_stepover(&mut self, value: f64) -> bool {
            self.$f = Some(value);
            true
        }
        fn has_stepover(&self) -> bool {
            true
        }
    };
    (depth_per_pass: none) => {};
    (depth_per_pass: (plain $f:ident)) => {
        fn depth_per_pass(&self) -> Option<f64> {
            Some(self.$f)
        }
        fn set_depth_per_pass(&mut self, value: f64) -> bool {
            self.$f = value;
            true
        }
        fn has_depth_per_pass(&self) -> bool {
            true
        }
    };
    (depth_per_pass: $f:ident) => {
        fn depth_per_pass(&self) -> Option<f64> {
            self.$f
        }
        fn set_depth_per_pass(&mut self, value: f64) -> bool {
            self.$f = Some(value);
            true
        }
        fn has_depth_per_pass(&self) -> bool {
            true
        }
    };
    (total_depth: none) => {};
    (total_depth: (optional $f:ident)) => {
        fn total_depth(&self) -> Option<f64> {
            self.$f
        }
    };
    (total_depth: floor) => {
        fn total_depth(&self) -> Option<f64> {
            self.floor.depth_below_top()
        }
    };
    (total_depth: $f:ident) => {
        fn total_depth(&self) -> Option<f64> {
            Some(self.$f)
        }
    };
}

/// One `impl OperationParams` per config, declared instead of written.
///
/// CMP-06: the 24 hand-written blocks ran 755 lines, of which 432 were the
/// six universal accessors alone — `feed_rate`, `plunge_rate`,
/// `spindle_rpm` and their setters, identical in all 24. Five blocks were
/// byte-identical to each other and five more formed pairs. The macro
/// emits the universal six with no declaration at all and takes only what
/// differs.
///
/// Clauses, in this order. The first five and `depth_semantics` are
/// required (F163): each config states each decision, and a new config
/// that leaves one out does not compile. `none` is the explicit "this
/// config has no such field"; the trait default then answers `None` and
/// refuses the write.
///
/// - `plunge_rate:` the field the plunge rate reads and writes. The two
///   drilling ops name `feed_rate` here: their motion is purely vertical,
///   so the plunge rate IS the feed rate.
/// - `ramp_feed_rate:` the `Option<f64>` field behind `ramp_feed_rate` /
///   `set_ramp_feed_rate`, or `none`.
/// - `stepover:` the field behind `stepover` / `set_stepover`, or `none`,
///   or `extra` when the `extra` block writes the two accessors (Pencil:
///   its stepover is gated on the pass count). RampFinish names
///   `max_stepdown` on `depth_per_pass`. These feed the feeds accessors
///   only: the setter accepts a name only when the registry publishes it
///   (D2: no setter alias remains).
/// - `depth_per_pass:` the field behind `depth_per_pass` /
///   `set_depth_per_pass`, or `none`.
/// - `total_depth:` the field behind `total_depth`, or `none`. `floor`
///   reads the `Floor` field: the depth of `Floor::Top`, else `None` (L-6).
/// - `scallop_height:` an `f64` field; `scallop_height_opt:` an
///   `Option<f64>` field. The two differ only in where the `Option` sits.
/// - `extra { ... }` — verbatim trait methods, for a config whose
///   accessor is not a plain field read. One config uses it.
/// - `depth_semantics:` one of the four forms above. Required, last, and
///   with no trailing comma.
macro_rules! impl_operation_params {
    (
        $config:ty {
            plunge_rate: $plunge:ident,
            ramp_feed_rate: $rf:ident,
            stepover: $so:ident,
            depth_per_pass: $dpp:tt,
            total_depth: $td:tt,
            $(scallop_height: $sh:ident,)?
            $(scallop_height_opt: $sho:ident,)?
            $(extra { $($extra:tt)* })?
            depth_semantics: $($sem:tt)+
        }
    ) => {
        impl OperationParams for $config {
            fn feed_rate(&self) -> Option<f64> {
                self.feed_rate
            }
            fn set_feed_rate(&mut self, value: f64) {
                self.feed_rate = Some(value);
            }
            fn plunge_rate(&self) -> Option<f64> {
                self.$plunge
            }
            fn set_plunge_rate(&mut self, value: f64) {
                self.$plunge = Some(value);
            }
            fn plunge_field(&self) -> &'static str {
                stringify!($plunge)
            }
            fn unset_feed_rate(&mut self) {
                self.feed_rate = None;
            }
            fn unset_plunge_rate(&mut self) {
                self.$plunge = None;
            }
            op_role!(ramp_feed_rate: $rf);
            op_role!(stepover: $so);
            op_role!(depth_per_pass: $dpp);
            op_role!(total_depth: $td);
            $(
                fn scallop_height(&self) -> Option<f64> {
                    Some(self.$sh)
                }
                fn set_scallop_height(&mut self, value: f64) {
                    self.$sh = value;
                }
            )?
            $(
                fn scallop_height(&self) -> Option<f64> {
                    self.$sho
                }
                fn set_scallop_height(&mut self, value: f64) {
                    self.$sho = Some(value);
                }
            )?
            $($($extra)*)?
            fn depth_semantics(&self) -> DepthSemantics {
                depth_semantics_form!(self, $($sem)+)
            }
            fn spindle_rpm(&self) -> Option<u32> {
                self.spindle_rpm
            }
            fn set_spindle_rpm(&mut self, rpm: Option<u32>) {
                self.spindle_rpm = rpm;
            }
        }
    };
}

impl_operation_params!(FaceConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: depth_per_pass,
    total_depth: depth,
    depth_semantics: Explicit(depth)
});

impl_operation_params!(PocketConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: depth_per_pass,
    total_depth: floor,
    depth_semantics: Floor(floor)
});

impl_operation_params!(ProfileConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: depth_per_pass,
    total_depth: floor,
    depth_semantics: Floor(floor)
});

impl_operation_params!(AdaptiveConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: depth_per_pass,
    total_depth: floor,
    depth_semantics: Floor(floor)
});

impl_operation_params!(VCarveConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: ExplicitOptional(max_depth)
});

impl_operation_params!(InlayConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: ExplicitOptional(pocket_depth)
});

impl_operation_params!(InlayPlugConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: depth_per_pass,
    total_depth: none,
    depth_semantics: ExplicitFromOptional(total_cut_depth)
});

impl_operation_params!(ZigzagConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: depth_per_pass,
    total_depth: floor,
    depth_semantics: Floor(floor)
});

impl_operation_params!(TraceConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: depth_per_pass,
    total_depth: (optional depth),
    depth_semantics: ExplicitOptional(depth)
});

// Drilling is purely vertical: the plunge rate IS the feed rate.
impl_operation_params!(DrillConfig {
    plunge_rate: feed_rate,
    ramp_feed_rate: none,
    stepover: none,
    depth_per_pass: none,
    total_depth: floor,
    depth_semantics: Floor(floor)
});

// Geometry selection P6.6: the helix feed is the ramp feed, else the
// plunge rate (as a Pocket helix entry).
impl_operation_params!(BoreConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: none,
    total_depth: floor,
    depth_semantics: Floor(floor)
});

impl_operation_params!(AlignmentPinDrillConfig {
    plunge_rate: feed_rate,
    ramp_feed_rate: none,
    stepover: none,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: Explicit(spoilboard_penetration)
});

impl ChamferConfig {
    /// THE depth rule of the Chamfer: the cone of the V-bit gives the depth
    /// of the tip that cuts the stated width.
    #[must_use]
    pub fn tool_depth(&self) -> super::catalog::ToolDepth {
        super::catalog::ToolDepth::Chamfer {
            width_mm: self.chamfer_width,
            tip_offset_mm: self.tip_offset,
        }
    }
}

impl_operation_params!(ChamferConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: OfTool(tool_depth)
});

impl_operation_params!(DropCutterConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: none,
    total_depth: none,
    scallop_height_opt: scallop_height,
    depth_semantics: DerivedStockTop(min_z)
});

impl_operation_params!(Adaptive3dConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: depth_per_pass,
    total_depth: none,
    depth_semantics: None
});

// `z_step` is the Waterline spelling of the per-pass step.
impl_operation_params!(WaterlineConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: z_step,
    total_depth: none,
    depth_semantics: None
});

impl_operation_params!(PencilConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: extra,
    depth_per_pass: none,
    total_depth: none,
    extra {
        /// Pencil's stepover is the OFFSET stepover, and it only exists
        /// when the pass count asks for offsets. A single-pass pencil has
        /// no stepover to report, so the getter is a gate and not a plain
        /// field read — the one config the macro cannot declare.
        fn stepover(&self) -> Option<f64> {
            if self.num_offset_passes > 1 {
                self.offset_stepover
            } else {
                None
            }
        }
        fn set_stepover(&mut self, value: f64) -> bool {
            self.offset_stepover = Some(value);
            true
        }
        fn has_stepover(&self) -> bool {
            self.num_offset_passes > 1
        }
    }
    depth_semantics: None
});

impl_operation_params!(ScallopConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: none,
    total_depth: none,
    scallop_height: scallop_height,
    depth_semantics: None
});

impl_operation_params!(UnifiedFinishConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: none,
    total_depth: none,
    scallop_height: scallop_height,
    depth_semantics: None
});

impl_operation_params!(SteepShallowConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: None
});

// `max_stepdown` is the RampFinish spelling of the per-pass step.
impl_operation_params!(RampFinishConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: max_stepdown,
    total_depth: none,
    depth_semantics: None
});

impl_operation_params!(SpiralFinishConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: None
});

impl_operation_params!(RadialFinishConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: None
});

impl_operation_params!(HorizontalFinishConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: stepover,
    depth_per_pass: none,
    total_depth: none,
    depth_semantics: None
});

impl_operation_params!(ProjectCurveConfig {
    plunge_rate: plunge_rate,
    ramp_feed_rate: ramp_feed_rate,
    stepover: none,
    depth_per_pass: none,
    total_depth: none,
    extra {
        /// P33: the depth per pass is an OPTIONAL key. An op with no key
        /// cuts one pass, and no feeds door may switch the ladder on: the
        /// Suggest funnel writes the calculator depth to a scratch copy of
        /// every op that takes the write. So the feeds setter writes only
        /// when the op already states a value, and `has_depth_per_pass`
        /// keeps the trait answer (`false`). The operator states the key
        /// through the parameter door (`set_toolpath_param`, the serde
        /// arm) or the project file.
        fn depth_per_pass(&self) -> Option<f64> {
            self.depth_per_pass
        }
        fn set_depth_per_pass(&mut self, value: f64) -> bool {
            if self.depth_per_pass.is_some() {
                self.depth_per_pass = Some(value);
                true
            } else {
                false
            }
        }
    }
    depth_semantics: ExplicitOptional(depth)
});

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    /// ClearingStrategy must serialize and deserialize every variant. This
    /// config-layer enum is the one serde sees from TOML and the one the
    /// MCP's set_toolpath_param dispatches through.
    #[test]
    fn clearing_strategy_serde_round_trip() {
        for variant in [
            ClearingStrategy::ContourParallel,
            ClearingStrategy::GeodesicAdaptive,
        ] {
            let json = serde_json::to_string(&variant).unwrap();
            let round_trip: ClearingStrategy = serde_json::from_str(&json).unwrap();
            assert_eq!(round_trip, variant);
        }
        // The snake_case wire format.
        let json = serde_json::to_string(&ClearingStrategy::ContourParallel).unwrap();
        assert_eq!(json, "\"contour_parallel\"");
        // Removal step R2: a removed value is not a variant any more.
        for removed in ["adaptive", "agent_search", "contour_spiral"] {
            assert!(
                serde_json::from_str::<ClearingStrategy>(&format!("\"{removed}\"")).is_err(),
                "{removed} still deserialises"
            );
        }
        // Integration step 7.4b: the project file and the job file spell
        // Geodesic Adaptive `geodesic_adaptive`.
        let json = serde_json::to_string(&ClearingStrategy::GeodesicAdaptive).unwrap();
        assert_eq!(json, "\"geodesic_adaptive\"");
        let from_wire: ClearingStrategy = serde_json::from_str("\"geodesic_adaptive\"").unwrap();
        assert_eq!(from_wire, ClearingStrategy::GeodesicAdaptive);
    }

    /// The A/M6 deserialization-compatibility matrix, all three cells
    /// pinned in one place.
    ///
    /// | project file says | must mean |
    /// |---|---|
    /// | `"self_probe"` | `ClaimsReference::SelfProbe` — pinned, unchanged |
    /// | `"machined_stock"` | `ClaimsReference::MachinedStock` — pinned, unchanged |
    /// | *field absent* | `ClaimsReference::Auto` — the A/M6 default flip |
    ///
    /// Binding, because the default is the ONLY thing A/M6 was allowed to
    /// move: an operator who wrote a value into a project file keeps it to
    /// the letter, and the wire names are the pre-A/M6 ones so no migration
    /// is needed. `CreaseReference` — now the RESOLVED type rather than the
    /// config type — keeps its own two-variant wire format because it is
    /// still what `ClaimsConfig` carries.
    #[test]
    fn unified_finish_claims_reference_serde_round_trip_and_backcompat() {
        // Explicit values: wire name in, same meaning out, for all three.
        for (wire, expected) in [
            ("\"auto\"", ClaimsReference::Auto),
            ("\"self_probe\"", ClaimsReference::SelfProbe),
            ("\"machined_stock\"", ClaimsReference::MachinedStock),
        ] {
            let parsed: ClaimsReference = serde_json::from_str(wire).unwrap();
            assert_eq!(parsed, expected, "wire {wire} must parse to {expected:?}");
            assert_eq!(
                serde_json::to_string(&expected).unwrap(),
                wire,
                "{expected:?} must serialize back to {wire}"
            );
        }

        // The resolved-side enum keeps its own two-valued wire format —
        // `ClaimsConfig::crease_reference` still carries it.
        for variant in [CreaseReference::SelfProbe, CreaseReference::MachinedStock] {
            let json = serde_json::to_string(&variant).unwrap();
            let round_trip: CreaseReference = serde_json::from_str(&json).unwrap();
            assert_eq!(round_trip, variant);
        }
        assert_eq!(
            serde_json::to_string(&CreaseReference::MachinedStock).unwrap(),
            "\"machined_stock\""
        );

        // Cell 1: a project file that PINS `self_probe` keeps it. This is the
        // A/M6 footgun value, and it stays honoured — the fix reports it, it
        // does not overrule it.
        let pinned_self_probe = r#"{
            "steep_threshold_deg": 45.0,
            "waterline_threshold_deg": 75.0,
            "overlap_mm": 2.0,
            "scallop_height": 0.1,
            "tolerance": 0.05,
            "raster_stepover": 1.0,
            "z_step": 1.0,
            "sampling": 0.5,
            "stock_to_leave": 0.0,
            "feed_rate": 1000.0,
            "plunge_rate": 500.0,
            "claims_reference": "self_probe"
        }"#;
        let cfg: UnifiedFinishConfig = serde_json::from_str(pinned_self_probe).unwrap();
        assert_eq!(cfg.claims_reference, ClaimsReference::SelfProbe);

        // Cell 2: a project file that PINS `machined_stock` keeps it.
        let pinned_machined = pinned_self_probe.replace("self_probe", "machined_stock");
        let cfg: UnifiedFinishConfig = serde_json::from_str(&pinned_machined).unwrap();
        assert_eq!(cfg.claims_reference, ClaimsReference::MachinedStock);

        // Cell 3: legacy payload predating `claims_reference` and its S1/S2
        // siblings entirely — must still deserialize, and the ABSENT field is
        // the one case A/M6 moved: `Auto`, not `SelfProbe`.
        let legacy = r#"{
            "steep_threshold_deg": 45.0,
            "waterline_threshold_deg": 75.0,
            "overlap_mm": 2.0,
            "scallop_height": 0.1,
            "tolerance": 0.05,
            "raster_stepover": 1.0,
            "z_step": 1.0,
            "sampling": 0.5,
            "stock_to_leave": 0.0,
            "feed_rate": 1000.0,
            "plunge_rate": 500.0
        }"#;
        let cfg: UnifiedFinishConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(cfg.claims_reference, ClaimsReference::Auto);
        // …and the flip is INERT on this payload, because claims are off. A
        // legacy project only sees the new default act if it also turned
        // `pencil_claims` on.
        assert!(!cfg.pencil_claims);
        // S4 (`territory_clip`) postdates this legacy payload too — must
        // default off, same backcompat contract as its S1/S2 siblings.
        assert!(!cfg.territory_clip);
        // C2 (`monotone_cell_decomposition`) postdates all of them. The dial
        // shipped inert under X5 until the C4 operator surface review passed
        // (2026-09-01, `planning/thin_organic_2026-08-27/FINDINGS.md` §7 "C4
        // ruling"); the default is now ON. An absent key loads ON: a legacy
        // file gets the cell decomposition.
        assert!(cfg.monotone_cell_decomposition);
        // …and a project that PINS `false` keeps `false`, so per-operation
        // opt-out stays expressible and the dial is reachable through
        // project IO in both directions.
        let pinned = legacy.replace(
            "\"plunge_rate\": 500.0",
            "\"plunge_rate\": 500.0, \"monotone_cell_decomposition\": false",
        );
        let cfg: UnifiedFinishConfig = serde_json::from_str(&pinned).unwrap();
        assert!(!cfg.monotone_cell_decomposition);
    }

    /// A/M6: the resolution table, exhaustively. Six inputs, six outcomes,
    /// and the three properties every consumer reads off them.
    #[test]
    fn claims_reference_resolution_is_total_and_names_its_provenance() {
        use crate::finish::unified_finish::ClaimsReferenceResolution as R;

        let cases = [
            (ClaimsReference::Auto, true, R::DerivedMachinedStock),
            (ClaimsReference::Auto, false, R::DerivedSelfProbeNoPrior),
            (
                ClaimsReference::SelfProbe,
                true,
                R::ExplicitSelfProbeOverridingPrior,
            ),
            (
                ClaimsReference::SelfProbe,
                false,
                R::ExplicitSelfProbeNoPrior,
            ),
            (
                ClaimsReference::MachinedStock,
                true,
                R::ExplicitMachinedStock,
            ),
            (
                ClaimsReference::MachinedStock,
                false,
                R::ExplicitMachinedStockWithoutPrior,
            ),
        ];
        for (setting, prior, expected) in cases {
            let got = R::resolve(setting, prior);
            assert_eq!(got, expected, "resolve({setting:?}, {prior})");
            // Provenance must round-trip the inputs it was built from.
            assert_eq!(got.setting(), setting);
            assert_eq!(got.prior_stock_in_scope(), prior);
            assert_eq!(got.is_derived(), setting == ClaimsReference::Auto);
        }

        // Exactly the two outcomes that must be loud: the footgun, and a
        // `machined_stock` dial that could not be honoured.
        assert!(R::ExplicitSelfProbeOverridingPrior.needs_attention());
        assert!(R::ExplicitMachinedStockWithoutPrior.needs_attention());
        for quiet in [
            R::DerivedMachinedStock,
            R::DerivedSelfProbeNoPrior,
            R::ExplicitSelfProbeNoPrior,
            R::ExplicitMachinedStock,
        ] {
            assert!(!quiet.needs_attention(), "{quiet:?} must not be loud");
        }

        // Only a stock IN SCOPE can produce a machined-stock reference —
        // nothing may degrade silently into claiming one it does not have.
        for r in [
            R::DerivedMachinedStock,
            R::DerivedSelfProbeNoPrior,
            R::ExplicitSelfProbeNoPrior,
            R::ExplicitSelfProbeOverridingPrior,
            R::ExplicitMachinedStock,
            R::ExplicitMachinedStockWithoutPrior,
        ] {
            if r.reference() == CreaseReference::MachinedStock {
                assert!(r.prior_stock_in_scope(), "{r:?} claims stock it lacks");
            }
            assert!(!r.label().is_empty());
            assert!(!r.why().is_empty());
        }
    }

    /// The drill selection round-trips. A payload with no `selection` key
    /// loads the Drill default (every drawing item), and the default
    /// writes no key.
    #[test]
    fn drill_selection_serde_round_trip() {
        use crate::selection::{ItemKind, MatchKey, SourceRef};
        let no_key = r#"{
            "floor": { "from": "top", "depth": 10.0 },
            "cycle": "peck",
            "peck_depth": 3.0,
            "retract_amount": 0.5,
            "feed_rate": 300.0,
            "retract_z": 2.0
        }"#;
        let cfg: DrillConfig = serde_json::from_str(no_key).unwrap();
        assert!(cfg.selection.is_drawing(), "no key => the drawing rule");

        let chosen = DrillConfig {
            selection: Selection::from_picks(vec![MatchKey {
                source: SourceRef::ToolpathModel,
                kind: ItemKind::Circle,
                layer: Some("holes".to_owned()),
                anchor: [1.0, 2.0],
                measure: 5.0,
                brep: None,
                z: None,
            }]),
            ..DrillConfig::default()
        };
        let json = serde_json::to_string(&chosen).unwrap();
        let back: DrillConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.selection, chosen.selection);

        let default_json = serde_json::to_string(&DrillConfig::default()).unwrap();
        assert!(!default_json.contains("selection"));
        // W3h: a new op holds an empty selection. It writes its key and
        // loads back empty (no key would load the drawing rule).
        let empty = DrillConfig {
            selection: Selection::empty(),
            ..DrillConfig::default()
        };
        let empty_json = serde_json::to_string(&empty).unwrap();
        assert!(empty_json.contains("selection"), "{empty_json}");
        let back: DrillConfig = serde_json::from_str(&empty_json).unwrap();
        assert!(back.selection.is_empty(), "the empty selection round-trips");
    }
}
