//! The operation registry data: one `REG_*` static per operation.
//!
//! W5: a row's parameter table is `<Config>::PARAMS`, which
//! `#[derive(OpParams)]` writes from the config struct in
//! `compute/operation_configs.rs`. No hand `ParamDef` array is left.
//!
//! Split out of `compute/catalog.rs` (P4). Pure data — the parent's
//! `OperationType::registry_entry` is the only reader of the `REG_*`
//! statics, so they carry `pub(super)`.

use crate::compute::execute::LinkCeilingNeed;
use crate::compute::operation_configs::{
    Adaptive3dConfig, AdaptiveConfig, AlignmentPinDrillConfig, BoreConfig, ChamferConfig,
    DrillConfig, DropCutterConfig, FaceConfig, HorizontalFinishConfig, InlayConfig,
    InlayPlugConfig, PencilConfig, PocketConfig, ProfileConfig, ProjectCurveConfig,
    RadialFinishConfig, RampFinishConfig, ScallopConfig, SpiralFinishConfig, SteepShallowConfig,
    TraceConfig, UnifiedFinishConfig, VCarveConfig, WaterlineConfig, ZigzagConfig,
};
use crate::feeds::support::MILLING_FORMULA_SOURCE;
use crate::feeds::{CutterKind, OperationFamily as FeedsOperationFamily, PassRole};
use crate::selection::HoleFitRule;

use super::capabilities::{
    AIR_CUT_BAR_CLEARING_PCT, AIR_CUT_BAR_PROJECT_CURVE_PCT, AIR_CUT_BAR_SURFACE_FINISH_PCT,
    AirCutHint, AxialEnvelope, Capabilities, DocBasis, EntryProbeRule, FaceTopRule, FloorOwner,
    ItemUse, LutRoute, ModelGougeRule, MoveCountModel, RestUse, TRANSFORM_ADAPTIVE_2D,
    TRANSFORM_ADAPTIVE_3D, TRANSFORM_BARRIERED_NODES, TRANSFORM_CONTINUOUS, TRANSFORM_DEPTH_ORDER,
    TRANSFORM_FACE, TRANSFORM_ORDERED_LINKABLE, TRANSFORM_PROFILE, TRANSFORM_TRACE,
    TRANSFORM_V_WIDTH, TRANSFORM_XY_INDEPENDENT, TerritoryXy,
};
use super::schema::{
    Kinematics, LeadLinkPolicy, OpParams as _, OpPolicy, OpRegistryEntry, ToolConstraintsDef,
};
use super::{
    AxialRule, CoreRamp, CutRule, EntryContract, EntryKind, EntrySet, GeometryRequirement,
    NoneEntry, OperationFamily, OperationSpec, OperationType, PlungeFeedRule, RadialRule,
    RoleDefault, UiOperationFamily, UiProcessRole,
};

/// K4 (feeds contract P3): the reason text of each `StraightPlunge` row.
/// The `strip_all` policy and the entry contract of the row read the same
/// `const`, so the text is not typed twice.
const VCARVE_NO_ENTRY: &str = "Incompatible with V-carve: each run starts on the design outline at \
         zero depth, so a lead or an entry there cuts outside the design.";
const INLAY_NO_ENTRY: &str = "Incompatible with inlay V walls: a lead or an entry at the design \
         outline cuts outside the design.";
const INLAY_PLUG_NO_ENTRY: &str = "Incompatible with inlay V walls: a lead or an entry at the design \
         outline cuts outside the design.";
const DROP_CUTTER_NO_ENTRY: &str = "Incompatible with Parallel finish: each raster segment's ramp entry would carve a diagonal trench across the stock.";
const PROJECT_CURVE_NO_ENTRY: &str =
    "Incompatible with Project Curve: each ring would get a phantom diagonal cut.";
/// Trace strips no lead and no link. Its entry is the straight plunge of
/// the generator onto the line (`Toolpath::emit_path_segment_with_intent`).
/// Row 16c: for a tool that does not cut at its centre, a ramp along the
/// line replaces a plunge that the core refuses (`CoreRamp::OnOwnCut`).
const TRACE_NO_ENTRY: &str = "No entry dressup on Trace: the op plunges straight onto the traced \
         line. A bit that does not cut at its centre ramps along the line.";

/// UX-7b: the fix sentence of the model gouge guard on a floor op that
/// clears areas (Pocket, Zigzag, Adaptive 2D).
const FIX_FLOOR_EACH_FACE: &str = "Set the floor to 'Each picked face' (depth 0), so each area \
                                   cuts to its own face";
/// UX-7b: the fix sentence of the guard on a Profile.
const FIX_PROFILE: &str =
    "Pick the part outline, or set the floor no lower than the material beside the ring";
/// UX-7b: the fix sentence of the guard on a Face.
const FIX_FACE: &str = "Set the Face depth so that the face stays above the model";
/// UX-7b: the fix sentence of the guard on a Drill.
const FIX_DRILL: &str = "Set the drill floor no deeper than the hole floor of the model (the floor \
     \"Each hole floor\" with depth 0 stops at it)";
/// R-C: the fix sentence of the guard on a Chamfer.
const FIX_CHAMFER: &str = "Remove from the selection each edge that runs into a wall (the cone \
                           of the V-bit cuts into that wall), or set a smaller chamfer width";
/// UX-7b: the fix sentence of the guard on a Bore.
const FIX_BORE: &str = "Set the floor no lower than the hole floor of the model";
/// G-ROUGHGOUGE: the fix sentence of the guard on a 3D Rough. The planner
/// holds the leave on every cut, so a finding is a planner defect or a
/// tool that enters a wall: the operator reads the move and reports it.
const FIX_ROUGH_3D: &str = "Look at the move named here: a cut below the model surface is a \
                            planner defect, so report it";

pub(super) static REG_FACE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Face,
    spec: OperationSpec {
        label: "Face",
        description: "Level the stock top surface",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Pocket,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: FaceConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::FACE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_FACE,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::LevelClip,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: true,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Surface { fix: FIX_FACE },
    },
    generate: crate::compute::execute::generate_face,
};

pub(super) static REG_POCKET: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Pocket,
    spec: OperationSpec {
        label: "Pocket",
        description: "Clear material inside a closed region",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Pocket,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: PocketConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::POCKET,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_DEPTH_ORDER,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpFloor,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::PocketCell,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::LevelClip,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: true,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Surface {
            fix: FIX_FLOOR_EACH_FACE,
        },
    },
    generate: crate::compute::execute::generate_pocket,
};

pub(super) static REG_PROFILE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Profile,
    spec: OperationSpec {
        label: "Profile",
        description: "Cut along the outside or inside of a boundary",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Contour,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Contour,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: ProfileConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::PROFILE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_PROFILE,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpFloor,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Slot,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::LevelSkip,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::AsStated,
        // Sides Outside and Inside. `OperationConfig::capabilities` states
        // `Curves` for side `On` (P6.3).
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Surface { fix: FIX_PROFILE },
    },
    generate: crate::compute::execute::generate_profile,
};

pub(super) static REG_ADAPTIVE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Adaptive,
    spec: OperationSpec {
        label: "Adaptive 2D",
        description: "Constant-engagement rough clearing",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Adaptive,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: AdaptiveConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    // Roadmap B.5 — 2D adaptive pocketing has natural circular
    // boundaries, so a new toolpath starts with Helix. G10 D3: an
    // operator Ramp is never upgraded afterwards, but for a tool that does
    // not cut at its centre (row 16b, `EntryContract::dressup_style`).
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::Dressup {
        allowed: EntrySet::ALL_DRESSUP,
        default: RoleDefault::Helix,
        none_is: NoneEntry::StockAwarePlunge,
        own: None,
    },
    geometry: crate::compute::geometry_default::ADAPTIVE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_ADAPTIVE_2D,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpFloor,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::Adaptive2d,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::Roughing,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::LevelMask,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: true,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Surface {
            fix: FIX_FLOOR_EACH_FACE,
        },
    },
    generate: crate::compute::execute::generate_adaptive,
};

pub(super) static REG_VCARVE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::VCarve,
    spec: OperationSpec {
        label: "V-carve",
        description: "V-bit engraving with variable depth",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Trace,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Trace,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: VCarveConfig::PARAMS,
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::VBit],
        supports_v_bit: true,
    },
    // G-VCARVELEAD (W1.4b): every scan-line run starts and ends on the
    // design outline at zero depth (depth = distance to the outline /
    // tan(half angle)), so the V-bit needs no lead and no entry: it starts
    // at the surface. A lead arc there takes the V-bit outside the design
    // (measured: 238 cells, up to 0.75 mm outside, 0.060 mm deep with the
    // Finish-role lead-in). Same rule as Inlay.
    lead_link_policy: LeadLinkPolicy::strip(VCARVE_NO_ENTRY),
    entry: EntryContract::StraightPlunge {
        reason: VCARVE_NO_ENTRY,
        feed: PlungeFeedRule::OpPlungeRate,
        core_ramp: CoreRamp::No,
    },
    geometry: crate::compute::geometry_default::STEPOVER_ONLY,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_V_WIDTH,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Groove,
            axial: AxialRule::SurfaceCapped,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::VBitDepth,
        air_cut_hint: AirCutHint::CurveFollowing,
        relink_dial: None,
        axial_envelope: AxialEnvelope::VBitGroove,
        rest_use: RestUse::None,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::RefuseBuried,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_vcarve,
};

pub(super) static REG_INLAY: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Inlay,
    spec: OperationSpec {
        label: "Inlay pocket",
        description: "V walls of an inlay pocket; a flat Pocket clears the floor",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Trace,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Trace,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: InlayConfig::PARAMS,
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::VBit],
        supports_v_bit: true,
    },
    // G-INLAYSPLIT: a run starts on the design outline at almost zero
    // depth. A lead arc or an entry there takes the V-bit outside the
    // design (measured: 2 089 cells, 0.2-0.8 mm outside, 0.067 mm deep
    // with the Finish-role lead-in).
    lead_link_policy: LeadLinkPolicy::strip(INLAY_NO_ENTRY),
    entry: EntryContract::StraightPlunge {
        reason: INLAY_NO_ENTRY,
        feed: PlungeFeedRule::OpPlungeRate,
        core_ramp: CoreRamp::No,
    },
    geometry: crate::compute::geometry_default::STEPOVER_ONLY,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_V_WIDTH,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Groove,
            axial: AxialRule::OnePass,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::None,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::RefuseBuried,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_inlay,
};

pub(super) static REG_INLAY_PLUG: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::InlayPlug,
    spec: OperationSpec {
        label: "Inlay plug",
        description: "Mirrored V-bit plug for an inlay pocket, on its own board",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Trace,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Trace,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: InlayPlugConfig::PARAMS,
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::VBit],
        supports_v_bit: true,
    },
    // G-INLAYSPLIT: a run starts on the design outline at almost zero
    // depth. A lead arc or an entry there takes the V-bit outside the
    // design (measured: 2 089 cells, 0.2-0.8 mm outside, 0.067 mm deep
    // with the Finish-role lead-in).
    lead_link_policy: LeadLinkPolicy::strip(INLAY_PLUG_NO_ENTRY),
    entry: EntryContract::StraightPlunge {
        reason: INLAY_PLUG_NO_ENTRY,
        feed: PlungeFeedRule::OpPlungeRate,
        core_ramp: CoreRamp::No,
    },
    geometry: crate::compute::geometry_default::INLAY_PLUG,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_V_WIDTH,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Groove,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::None,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::RefuseBuried,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_inlay_plug,
};

pub(super) static REG_ZIGZAG: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Zigzag,
    spec: OperationSpec {
        label: "Zigzag",
        description: "Back-and-forth raster clearing at an angle",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Pocket,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: ZigzagConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::POCKET,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_DEPTH_ORDER,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpFloor,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::LevelClip,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: true,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Regions,
        model_gouge: ModelGougeRule::Surface {
            fix: FIX_FLOOR_EACH_FACE,
        },
    },
    generate: crate::compute::execute::generate_zigzag,
};

pub(super) static REG_TRACE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Trace,
    spec: OperationSpec {
        label: "Trace",
        description: "Follow a path exactly for engraving or scoring",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Trace,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Trace,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: TraceConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    // Roadmap B.5 — single-pass engraving: no entry style applies.
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::StraightPlunge {
        reason: TRACE_NO_ENTRY,
        feed: PlungeFeedRule::OpPlungeRate,
        core_ramp: CoreRamp::OnOwnCut,
    },
    geometry: crate::compute::geometry_default::TRACE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_TRACE,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Slot,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::CurveFollowing,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::LevelSkip,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::FlatAsRoughPocket,
        // Every compensation reads `Curves`: open paths and loops (P6.2).
        item_use: ItemUse::Curves,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_trace,
};

pub(super) static REG_DRILL: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Drill,
    spec: OperationSpec {
        label: "Drill",
        description: "Drill holes at drawn points and circle centres",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Drill,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: None,
    },
    params: DrillConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    // Roadmap B.5 — stock-based peck cycle: no entry style applies.
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::DescentIsCut,
    geometry: crate::compute::geometry_default::DRILL,
    policy: OpPolicy::DRILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_XY_INDEPENDENT,
        air_cut_high_threshold_pct: None,
        // R-B, F19: the op `floor` (each hole floor, or a depth from each
        // rim) is the Bottom Z.
        floor_owner: FloorOwner::OpFloor,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::NoRadial,
            axial: AxialRule::Peck,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::PeckDepth,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::StockColumn,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        // F19 (UX-1 reading): the cut starts at the higher of the hole rims
        // and the stock top; the depth counts from each rim.
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::AsStated,
        // P6.5 (O-3): a circle that is not of the tool size is not drilled.
        item_use: ItemUse::Holes {
            may_be_empty: false,
            fit: HoleFitRule::ToolSize,
        },
        model_gouge: ModelGougeRule::Hole {
            fix: FIX_DRILL,
            names_depth: true,
        },
    },
    generate: crate::compute::execute::generate_drill,
};

/// Geometry selection P6.6 (lead ruling L-11): a milling op, not a drill
/// cycle. The simulation sweeps its moves and the export writes them as
/// moves, so `policy` is `MILLING`. Each hole is independent, as for a
/// Drill (`TRANSFORM_XY_INDEPENDENT`). The helix is the entry and the cut,
/// so the dressups that add an entry, a lead or a link are stripped: a lead
/// arc or a link at the floor has only `(d - D) / 2` of room and cuts into
/// the wall. The wall is a finished edge, so the segment merge stays at the
/// untoleranced bound (P6.0b).
pub(super) static REG_BORE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Bore,
    spec: OperationSpec {
        label: "Bore",
        description: "Mill a circle to size with a helix",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        // L-14: the 2.5D clearing family (the Pocket rows).
        feeds_family: FeedsOperationFamily::Pocket,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: BoreConfig::PARAMS,
    // A flat or bull-nose end mill: a ball or a V-bit leaves no flat floor
    // and no straight wall (design 4.4).
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::Flat, CutterKind::Bull],
        supports_v_bit: false,
    },
    lead_link_policy: LeadLinkPolicy::strip(
        "Bore cuts its own helix entry. A lead, a link or a second entry has no room \
         between the tool and the wall of the hole.",
    ),
    entry: EntryContract::DescentIsCut,
    geometry: crate::compute::geometry_default::NONE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_XY_INDEPENDENT,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpFloor,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Slot,
            axial: AxialRule::HelixPitch,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        // D8: each hole starts at the remaining stock top over the hole
        // (the hole radius, not the tool radius).
        rest_use: RestUse::StockColumn,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: true,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::HigherOfFaceAndStock,
        lut_route: LutRoute::AsStated,
        // L-12, L-19: circles larger than the tool, up to `2 D`.
        item_use: ItemUse::Holes {
            may_be_empty: false,
            fit: HoleFitRule::LargerThanTool,
        },
        model_gouge: ModelGougeRule::Hole {
            fix: FIX_BORE,
            names_depth: false,
        },
    },
    generate: crate::compute::execute::generate_bore,
};

pub(super) static REG_CHAMFER: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Chamfer,
    spec: OperationSpec {
        label: "Chamfer",
        description: "Bevel edges with a V-bit",
        family: OperationFamily::TwoPointFiveD,
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Trace,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Trace,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: ChamferConfig::PARAMS,
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::VBit],
        supports_v_bit: true,
    },
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::NONE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_ORDERED_LINKABLE,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Groove,
            axial: AxialRule::ChamferWidth,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::LevelSkip,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::RefuseBuriedEach,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::Edges,
        model_gouge: ModelGougeRule::Bevel { fix: FIX_CHAMFER },
    },
    generate: crate::compute::execute::generate_chamfer,
};

pub(super) static REG_DROP_CUTTER: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::DropCutter,
    spec: OperationSpec {
        label: "Parallel",
        description: "Parallel raster passes following the surface",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Parallel,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Parallel,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: DropCutterConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    // Each raster segment that starts with a Ramp entry would cut a
    // diagonal line from safe_z down to the mesh surface — hundreds per
    // 3D finish, covering the stock in angled trenches. Lead-in/out add
    // arc transitions that produce more diagonals on a zigzag raster.
    lead_link_policy: LeadLinkPolicy::strip(DROP_CUTTER_NO_ENTRY),
    entry: EntryContract::StraightPlunge {
        reason: DROP_CUTTER_NO_ENTRY,
        feed: PlungeFeedRule::OpPlungeRate,
        core_ramp: CoreRamp::No,
    },
    geometry: crate::compute::geometry_default::FINISH,
    policy: OpPolicy::LATERAL_RASTER,
    capabilities: Capabilities {
        transform: TRANSFORM_XY_INDEPENDENT.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFixed { leave_mm: 0.0 },
        link_ceiling: LinkCeilingNeed::WithRemainingStock,
        cut_rule: CutRule {
            radial: RadialRule::ScallopElseStepover,
            axial: AxialRule::Surface,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: Some("hookup_mm"),
        axial_envelope: AxialEnvelope::Finish3d,
        rest_use: RestUse::LinkSafetyOnly,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: true,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::FlatAsRoughPocket,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_drop_cutter,
};

pub(super) static REG_ADAPTIVE3D: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Adaptive3d,
    spec: OperationSpec {
        label: "Adaptive 3D",
        description: "Load-limiting rough mill on a 3D surface",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Adaptive,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: Adaptive3dConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    // F-031 (2026-05-26): the planner already emits its entry sequence
    // per `Adaptive3dParams::entry_style` and stamps it into its
    // internal material_stock. A dressup-level helix/ramp replacement
    // breaks planner↔simulator stamp parity (observed: ~44 mm axial
    // engagement on a 3 mm-commanded DPP, deflection gate Exceeds).
    // Users who want a Helix entry set it at the planner level.
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::Planner {
        kinds: EntrySet::of(&[
            EntryKind::Plunge,
            EntryKind::PeckLadder,
            EntryKind::Ramp,
            EntryKind::Helix,
        ]),
    },
    geometry: crate::compute::geometry_default::ROUGH_3D,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_ADAPTIVE_3D,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_CLEARING_PCT),
        floor_owner: FloorOwner::HeightsBottom,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::DepthPerPass,
        },
        move_count: MoveCountModel::Adaptive3d,
        doc_basis: DocBasis::DepthPerPass,
        air_cut_hint: AirCutHint::Roughing,
        relink_dial: None,
        axial_envelope: AxialEnvelope::Roughing3d,
        rest_use: RestUse::Planner,
        territory_xy: TerritoryXy::PlannerBounds,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: true,
        flat_floor_clearing: false,
        clearing_strategy_dial: Some("clearing_strategy"),
        planner_uniform_engagement: false,
        top_on_stock_box: true,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AdaptiveAsPocket,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Allowance { fix: FIX_ROUGH_3D },
    },
    generate: crate::compute::execute::generate_adaptive3d,
};

pub(super) static REG_WATERLINE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Waterline,
    spec: OperationSpec {
        label: "Waterline",
        description: "Horizontal contours at constant Z levels",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Contour,
        ui_process_role: UiProcessRole::SemiFinish,
        feeds_family: FeedsOperationFamily::Contour,
        feeds_pass_role: PassRole::SemiFinish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: WaterlineConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::WATERLINE,
    policy: OpPolicy::FEATURE_SELECTIVE,
    capabilities: Capabilities {
        transform: TRANSFORM_DEPTH_ORDER,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::HeightsBottom,
        entry_probe: EntryProbeRule::SurfaceFixed { leave_mm: 0.0 },
        link_ceiling: LinkCeilingNeed::WithRemainingStock,
        cut_rule: CutRule {
            radial: RadialRule::SurfaceFollow,
            axial: AxialRule::ZStep,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: Some("hookup_mm"),
        axial_envelope: AxialEnvelope::Finish3d,
        rest_use: RestUse::ContourFilter,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: true,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_waterline,
};

pub(super) static REG_PENCIL: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Pencil,
    spec: OperationSpec {
        label: "Pencil",
        description: "Trace concave edges and creases on the surface",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Trace,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Trace,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: PencilConfig::PARAMS,
    // Feeds matrix R1 (2026-09-23): a ball-tip rule. Since W2.2 the
    // generator prologue, the static check and Suggest all refuse on it.
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::Ball, CutterKind::TaperedBall],
        supports_v_bit: false,
    },
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::Dressup {
        allowed: EntrySet::ALL_DRESSUP,
        default: RoleDefault::FromRole,
        none_is: NoneEntry::GeneratorPlunge,
        own: Some(EntrySet::of(&[EntryKind::Ramp])),
    },
    geometry: crate::compute::geometry_default::PENCIL,
    policy: OpPolicy::FEATURE_SELECTIVE,
    capabilities: Capabilities {
        transform: TRANSFORM_ORDERED_LINKABLE.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        link_ceiling: LinkCeilingNeed::WithRemainingStock,
        cut_rule: CutRule {
            radial: RadialRule::OffsetStepoverElseSurface,
            axial: AxialRule::Surface,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::Reference,
        territory_xy: TerritoryXy::ClipAfter,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_pencil,
};

pub(super) static REG_SCALLOP: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::Scallop,
    spec: OperationSpec {
        label: "Scallop",
        description: "Variable stepover for constant scallop height",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Scallop,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Scallop,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: ScallopConfig::PARAMS,
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::Ball, CutterKind::TaperedBall],
        supports_v_bit: false,
    },
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::NONE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_CONTINUOUS.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        link_ceiling: LinkCeilingNeed::WithRemainingStock,
        cut_rule: CutRule {
            radial: RadialRule::Scallop,
            axial: AxialRule::Surface,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: Some("intra_pass_hookup_mm"),
        axial_envelope: AxialEnvelope::Finish3d,
        rest_use: RestUse::LinkSafetyOnly,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_scallop,
};

/// P2.c orchestrator (`planning/unified_finish_planner_design.md`): bands
/// the surface by true-surface slope and runs waterline/scallop/raster per
/// band. No standard depth-stepping applies — `cutting_levels()`'s wildcard
/// arm correctly falls through for this op (each band's Z range is derived
/// internally per-band, not from a single top/bottom depth-per-pass ladder).
pub(super) static REG_UNIFIED_FINISH: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::UnifiedFinish,
    spec: OperationSpec {
        label: "Unified",
        description: "Waterline, scallop or raster by surface slope",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Scallop,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Scallop,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: UnifiedFinishConfig::PARAMS,
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::Ball, CutterKind::TaperedBall],
        supports_v_bit: false,
    },
    // P2.f Task 2 (2026-07-09): mirrors DropCutter — the op emits raster
    // rows, scallop rings, and waterline contours directly on the mesh
    // surface, plus its OWN router-costed links, so a role-default Ramp
    // entry carves ~20 mm diagonal trenches across the terrain at every
    // plunge (live wanaka: entry_s 6× the headless chain + rapid
    // descents below terrain knobs from `emit_ramp`'s target-relative
    // rapid floor). Lead-in/out and dressup-level link moves are wrong
    // for the same reason.
    lead_link_policy: LeadLinkPolicy::strip(
        "Incompatible with Unified Finish: ramp/lead/link dressups would carve diagonal trenches across the mesh surface; the op emits its own surface-safe entries and links.",
    ),
    entry: EntryContract::Planner {
        kinds: EntrySet::of(&[EntryKind::Plunge]),
    },
    geometry: crate::compute::geometry_default::UNIFIED,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_BARRIERED_NODES.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::HeightsBottom,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        link_ceiling: LinkCeilingNeed::WithRemainingStock,
        cut_rule: CutRule {
            radial: RadialRule::Scallop,
            axial: AxialRule::ZStep,
        },
        move_count: MoveCountModel::NotModelled,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: Some("intra_region_hookup_mm"),
        axial_envelope: AxialEnvelope::Finish3d,
        rest_use: RestUse::Reference,
        territory_xy: TerritoryXy::Regions,
        plans_bands: true,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        // F033b: the VerySteep band ladders from the Top Z with
        // `waterline_z_levels` (`LadderMode::ConstantStep`), so top = bottom
        // is one level. The MidSteep and Shallow bands read neither height.
        ladder_includes_top: true,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_unified_finish,
};

pub(super) static REG_STEEP_SHALLOW: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::SteepShallow,
    spec: OperationSpec {
        label: "Steep and shallow",
        description: "Waterline on steep areas, raster on shallow",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Contour,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Contour,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: SteepShallowConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::STEEP_SHALLOW,
    policy: OpPolicy::LATERAL_RASTER,
    capabilities: Capabilities {
        transform: TRANSFORM_BARRIERED_NODES.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        // W6.4.6: the `hookup_mm` link stage reads the remaining stock.
        link_ceiling: LinkCeilingNeed::WithRemainingStock,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::ZStep,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: Some("hookup_mm"),
        axial_envelope: AxialEnvelope::Finish3d,
        // W6.4.6 (ruling R-W6.4b): both halves keep only the points that
        // pass material, by the Waterline rule.
        rest_use: RestUse::ContourFilter,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: true,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_steep_shallow,
};

pub(super) static REG_RAMP_FINISH: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::RampFinish,
    spec: OperationSpec {
        label: "Ramp",
        description: "Continuous Z descent along contours, no retract",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Parallel,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Parallel,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: RampFinishConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::RAMP,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_CONTINUOUS.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::SurfaceFollow,
            axial: AxialRule::SurfaceCapped,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::None,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: true,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: true,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::FlatAsRoughPocket,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_ramp_finish,
};

pub(super) static REG_SPIRAL_FINISH: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::SpiralFinish,
    spec: OperationSpec {
        label: "Spiral",
        description: "Archimedean spiral passes over the surface",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Scallop,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Scallop,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: SpiralFinishConfig::PARAMS,
    // Feeds matrix R1 (2026-09-23, EVIDENCE 2-1): the row declares the
    // Scallop feeds family, so it carries Scallop's tool rule. Before, the
    // scallop refusal fired from the family alone while the row accepted
    // any tool.
    tool_constraints: ToolConstraintsDef {
        required_kinds: &[CutterKind::Ball, CutterKind::TaperedBall],
        supports_v_bit: false,
    },
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::FINISH,
    policy: OpPolicy::LATERAL_RASTER,
    capabilities: Capabilities {
        transform: TRANSFORM_CONTINUOUS.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::Surface,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: None,
        axial_envelope: AxialEnvelope::Finish3d,
        rest_use: RestUse::None,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AsStated,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_spiral_finish,
};

pub(super) static REG_RADIAL_FINISH: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::RadialFinish,
    spec: OperationSpec {
        label: "Radial",
        description: "Spoke-pattern passes radiating from center",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Parallel,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Parallel,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: RadialFinishConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::NONE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_ORDERED_LINKABLE.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::AngularStep,
            axial: AxialRule::Surface,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: None,
        axial_envelope: AxialEnvelope::Finish3d,
        rest_use: RestUse::None,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::FlatAsRoughPocket,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_radial_finish,
};

pub(super) static REG_HORIZONTAL_FINISH: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::HorizontalFinish,
    spec: OperationSpec {
        label: "Horizontal",
        description: "Finish only flat areas of the surface",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::Mesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Parallel,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Parallel,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: HorizontalFinishConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::ANY_DRESSUP_FROM_ROLE,
    geometry: crate::compute::geometry_default::FINISH,
    policy: OpPolicy {
        // The only op that is both: a lateral raster pitch AND a
        // feature-selective empty. It cuts near-flat areas only, so a
        // model with no flats legitimately yields nothing.
        raster_stepover_is_lateral: true,
        kinematics: Kinematics::Milling,
        empty_is_feature_selective: true,
    },
    capabilities: Capabilities {
        transform: TRANSFORM_ORDERED_LINKABLE.with_max_depth_of_cut(),
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_SURFACE_FINISH_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::SurfaceFromConfig,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::Stepover,
            axial: AxialRule::Surface,
        },
        move_count: MoveCountModel::Raster,
        doc_basis: DocBasis::SurfaceHeights,
        air_cut_hint: AirCutHint::SurfaceFinish,
        relink_dial: None,
        axial_envelope: AxialEnvelope::Finish3d,
        rest_use: RestUse::None,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: true,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::FlatAsRoughPocket,
        item_use: ItemUse::None,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_horizontal_finish,
};

pub(super) static REG_PROJECT_CURVE: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::ProjectCurve,
    spec: OperationSpec {
        label: "Project curve",
        description: "Project 2D curves onto a 3D mesh surface",
        family: OperationFamily::ThreeD,
        geometry: GeometryRequirement::ItemsAndMesh,
        default_auto_regen: false,
        ui_family: UiOperationFamily::Trace,
        ui_process_role: UiProcessRole::Finish,
        feeds_family: FeedsOperationFamily::Trace,
        feeds_pass_role: PassRole::Finish,
        feeds_formula_source: Some(MILLING_FORMULA_SOURCE),
    },
    params: ProjectCurveConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    // Entry ramps, lead-in/out, and link moves produce phantom
    // lateral cuts on multi-ring DXFs.
    lead_link_policy: LeadLinkPolicy::strip(PROJECT_CURVE_NO_ENTRY),
    entry: EntryContract::StraightPlunge {
        reason: PROJECT_CURVE_NO_ENTRY,
        feed: PlungeFeedRule::OpPlungeRate,
        core_ramp: CoreRamp::No,
    },
    geometry: crate::compute::geometry_default::NONE,
    policy: OpPolicy::MILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_XY_INDEPENDENT,
        air_cut_high_threshold_pct: Some(AIR_CUT_BAR_PROJECT_CURVE_PCT),
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::Always,
        cut_rule: CutRule {
            radial: RadialRule::Slot,
            axial: AxialRule::SurfaceOffset,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::CurveOnSurface,
        air_cut_hint: AirCutHint::CurveFollowing,
        // D2: the curve runner records the chain-link totals, and the
        // narration names this dial as their lever.
        relink_dial: Some("chain_distance_mm"),
        axial_envelope: AxialEnvelope::CurveRough,
        // P35: the remaining stock sets the top of the pass ladder.
        rest_use: RestUse::LadderTop,
        territory_xy: TerritoryXy::Regions,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: false,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::ByCutter,
        item_use: ItemUse::Curves,
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_project_curve,
};

pub(super) static REG_ALIGNMENT_PIN_DRILL: OpRegistryEntry = OpRegistryEntry {
    op_type: OperationType::AlignmentPinDrill,
    spec: OperationSpec {
        label: "Pin drill",
        description: "Drill alignment pin holes through stock",
        family: OperationFamily::TwoPointFiveD,
        // The stock pins, plus extra holes from the drawing items
        // (`ItemUse::Holes { may_be_empty: true, .. }`): it runs with no model.
        geometry: GeometryRequirement::Items,
        default_auto_regen: true,
        ui_family: UiOperationFamily::Pocket,
        ui_process_role: UiProcessRole::Roughing,
        feeds_family: FeedsOperationFamily::Drill,
        feeds_pass_role: PassRole::Roughing,
        feeds_formula_source: None,
    },
    params: AlignmentPinDrillConfig::PARAMS,
    tool_constraints: ToolConstraintsDef::ANY_TOOL,
    // K4 `EntryContract::DescentIsCut` (was FORCE_NO_ENTRY), matching REG_DRILL. A ramp or helix entry on a
    // registration-pin hole cuts an oval slot, which destroys the flip
    // registration the op exists to provide (G-WANAKA-DRILL-RAMP). The
    // generator hard-strips it either way, but leaving the policy at
    // ANY_DRESSUP meant `DressupConfig::for_op` SHIPPED a Ramp here, so
    // the UI offered a control that silently did nothing and the strip
    // warned on the product's own default.
    lead_link_policy: LeadLinkPolicy::AS_CONFIGURED,
    entry: EntryContract::DescentIsCut,
    geometry: crate::compute::geometry_default::DRILL,
    policy: OpPolicy::DRILLING,
    capabilities: Capabilities {
        transform: TRANSFORM_XY_INDEPENDENT,
        air_cut_high_threshold_pct: None,
        floor_owner: FloorOwner::OpDial,
        entry_probe: EntryProbeRule::Prism,
        link_ceiling: LinkCeilingNeed::NoLink,
        cut_rule: CutRule {
            radial: RadialRule::NoRadial,
            axial: AxialRule::Peck,
        },
        move_count: MoveCountModel::FeatureDriven,
        doc_basis: DocBasis::PeckDepth,
        air_cut_hint: AirCutHint::NoHint,
        relink_dial: None,
        axial_envelope: AxialEnvelope::NotApplied,
        rest_use: RestUse::None,
        // D2 ruling: the pin holes are absolute setup-map positions
        // through the whole stock. No territory XY clip applies, before
        // or after generation; the obstacle step still applies.
        territory_xy: TerritoryXy::SetupMap,
        plans_bands: false,
        supports_scallop_override: false,
        ramp_descent: false,
        adaptive_woc: false,
        flat_floor_clearing: false,
        clearing_strategy_dial: None,
        planner_uniform_engagement: false,
        top_on_stock_box: false,
        floor_inside_stock: false,
        ladder_includes_top: false,
        face_top: FaceTopRule::Face,
        lut_route: LutRoute::AsStated,
        // L-19: the pins have their own diameter; every hole is drilled.
        item_use: ItemUse::Holes {
            may_be_empty: true,
            fit: HoleFitRule::None,
        },
        model_gouge: ModelGougeRule::Exempt,
    },
    generate: crate::compute::execute::generate_alignment_pin_drill,
};
