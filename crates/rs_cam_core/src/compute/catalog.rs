use serde::{Deserialize, Serialize};

use crate::feeds::{OperationFamily as FeedsOperationFamily, PassRole};

use super::config::{ResolvedHeights, StockSource};
use super::operation_configs::{
    Adaptive3dConfig, AdaptiveConfig, AlignmentPinDrillConfig, BoreConfig, ChamferConfig,
    DrillConfig, DropCutterConfig, FaceConfig, HorizontalFinishConfig, InlayConfig,
    InlayPlugConfig, PencilConfig, PocketConfig, ProfileConfig, ProjectCurveConfig,
    RadialFinishConfig, RampFinishConfig, ScallopConfig, SpiralFinishConfig, SteepShallowConfig,
    TraceConfig, UnifiedFinishConfig, VCarveConfig, WaterlineConfig, ZigzagConfig,
};

mod capabilities;
mod cut_spec;
mod cuts;
mod entry_contract;
mod registry;
mod schema;

pub use capabilities::{
    AIR_CUT_BAR_CLEARING_PCT, AIR_CUT_BAR_PROJECT_CURVE_PCT, AIR_CUT_BAR_SURFACE_FINISH_PCT,
    AirCutHint, AxialEnvelope, Capabilities, DocBasis, EntryProbe, EntryProbeRule, FaceFeedback,
    FaceTopRule, FloorOwner, ItemUse, LutRoute, ModelGougeRule, MoveCountModel, OutlineUse,
    RestUse, RowCapabilities, TRANSFORM_DISCRETE_SCALLOP, TerritoryXy,
};

pub use cut_spec::{
    Axial, AxialRule, CutRule, CutSpec, DEPTH_AFTER_SIMULATION, FirstPass, Mm, PlannerWidth,
    Radial, RadialRule, Stated, TotalDepth,
};

pub use cuts::{
    CutContext, CutList, CutListFull, DeclaredCut, DeclaredDepth, DeclaredFeed, DeclaredWidth,
    DrillHole, MAX_DECLARED_CUTS, MayOccur, OwnDepth, OwnDepthRule, Presence, RasterRows, TipDepth,
    ToolDepth,
};

pub(crate) use entry_contract::entry_records;
pub use entry_contract::{
    CoreRamp, EntryContract, EntryKind, EntryRecord, EntrySet, NoneEntry, PlungeFeedRule,
    RoleDefault, entry_contract_refusals,
};

pub use schema::{
    DriverSetField, Kinematics, LeadLinkPolicy, OpParams, OpPolicy, OpRegistryEntry,
    OperationParamSchema, OperationSchema, ParamDef, ParamHint, ParamKind, ParamRange, ParamTable,
    ParamType, SkippedField, TOOLPATH_PARAM_DEFS, ToolConstraints, ToolConstraintsDef,
    driver_set_field,
};

use registry::{
    REG_ADAPTIVE, REG_ADAPTIVE3D, REG_ALIGNMENT_PIN_DRILL, REG_BORE, REG_CHAMFER, REG_DRILL,
    REG_DROP_CUTTER, REG_FACE, REG_HORIZONTAL_FINISH, REG_INLAY, REG_INLAY_PLUG, REG_PENCIL,
    REG_POCKET, REG_PROFILE, REG_PROJECT_CURVE, REG_RADIAL_FINISH, REG_RAMP_FINISH, REG_SCALLOP,
    REG_SPIRAL_FINISH, REG_STEEP_SHALLOW, REG_TRACE, REG_UNIFIED_FINISH, REG_VCARVE, REG_WATERLINE,
    REG_ZIGZAG,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationFamily {
    TwoPointFiveD,
    ThreeD,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryRequirement {
    /// The selected items of a drawing (geometry selection P2.3a; was
    /// `Polygons` and `DrillTargets`). The prologue runs `selection::view`
    /// with the op's `Capabilities::item_use`: a `Regions` op gets closed
    /// areas, a `Curves` op lines, a `Holes` op hole positions. The view
    /// refuses with a `SelectionRefusal` (`OperationError::Selection`).
    Items,
    /// A 3D mesh and its spatial index.
    Mesh,
    /// The selected items of a drawing and a 3D mesh (was `Both`).
    ItemsAndMesh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiOperationFamily {
    Pocket,
    Contour,
    Trace,
    Parallel,
    Scallop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiProcessRole {
    Roughing,
    SemiFinish,
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DepthSemantics {
    Explicit(f64),
    DerivedStockTop(f64),
    /// The tool gives the depth ([`ToolDepth`]): the Chamfer states a bevel
    /// width, and the cone of the V-bit gives how deep the tip goes. A
    /// reader with a tool calls [`ToolDepth::mm`]. The session does it once
    /// (`HeightContext::op_depth`).
    OfTool(ToolDepth),
    None,
    /// The floor of the op names a reference other than its Top Z
    /// (`Floor`, geometry selection P3.2). The session resolves it; read
    /// `ResolvedHeights::bottom_z`. A reader with no height context treats
    /// it as "no depth" (ruling L-6).
    Resolved,
    /// S11: the op takes an explicit depth, and it is not set. Generation
    /// refuses (`OperationError::NotSet`); a reader with no depth treats
    /// it as "no depth".
    Unset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationSpec {
    pub label: &'static str,
    pub description: &'static str,
    pub family: OperationFamily,
    pub geometry: GeometryRequirement,
    pub default_auto_regen: bool,
    pub ui_family: UiOperationFamily,
    pub ui_process_role: UiProcessRole,
    pub feeds_family: FeedsOperationFamily,
    pub feeds_pass_role: PassRole,
    /// The static half of the feeds support declaration
    /// ([`crate::feeds::FeedsSupport`]).
    ///
    /// `Some(source)`: when no vendor row matches, the calculator's formula
    /// may answer, and `source` is its citation. `None`: the operation has
    /// no formula basis, so a cell with no row refuses with
    /// [`crate::feeds::FeedsError::Unbacked`]. Every row is `Some` today
    /// (feeds-matrix Phase 0); ruling R1 decides which rows change.
    pub feeds_formula_source: Option<&'static str>,
}

/// Safety metadata for dressups that can alter topology or move order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent dressup permission that the dressups read by name; the constructor takes enums"
)]
pub struct OperationTransformCapabilities {
    /// Master permission for either rapid-order transform. Operations may
    /// independently impose the narrower global/depth/continuity constraints
    /// below, but this veto disables all rapid-order permutation.
    pub allows_rapid_reorder: bool,
    /// Cutting segments can be globally reordered by XY proximity without
    /// violating depth/material assumptions.
    pub allows_global_rapid_reorder: bool,
    /// The emitted toolpath must maintain its depth-pass ordering.
    pub requires_depth_order: bool,
    /// The operation encodes a continuous trace/finish path where reordering
    /// or stay-down linking can change the intended cut.
    pub continuous_path_required: bool,
    /// Whether `apply_link_moves` may bridge two consecutive fragment
    /// endpoints with a straight feed move.
    ///
    /// This is a GEOMETRIC question — is a straight feed between two
    /// consecutive fragment endpoints clear of material? — not a structural
    /// one, which is why it cannot be derived from `requires_depth_order` /
    /// `continuous_path_required` the way the reorder predicates can. Those
    /// two fields describe move-ORDER safety (can segments be visited in a
    /// different sequence); this field describes move-PATH safety (can two
    /// endpoints be bridged with a straight cutting move). The two can and
    /// do diverge: discrete-ring Scallop (`ScallopConfig::continuous ==
    /// false`) can be safely globally reordered — holding link_moves
    /// constant and varying only `optimize_rapid_order`, measured cutting
    /// distance was byte-identical (2437.8mm → 2437.8mm, only rapids
    /// changed) while rapid travel dropped 27% — but it cannot safely take
    /// link moves: `apply_link_moves` collapses a retract→rapid→plunge
    /// triple into a straight feed bridge, which on a 3D surface plows
    /// laterally through material — measured 9.7mm of over-cut. See
    /// `crates/rs_cam_core/tests/capability_link_moves_safety.rs`.
    ///
    /// Forward pointer: the principled long-term fix is for
    /// `apply_link_moves` to gouge-check candidate bridges the way
    /// `surface_link::build_surface_link` already does for
    /// pencil/unified_finish, rather than trusting a static per-op boolean.
    /// This field is the interim guard, not the end state.
    pub allows_link_moves: bool,
    /// R10 (operator ruling 2026-09-18): the most laps a ramp entry may
    /// fold over the run it enters on, or `None` for no cap. Set from the
    /// operation's process role by [`OperationType::ramp_fold_lap_cap`]:
    /// the finishing roles get [`crate::dressup::RAMP_FOLD_MAX_LAPS`], a
    /// rough keeps folding. `new` leaves it `None`.
    pub ramp_fold_lap_cap: Option<u32>,
    /// G-PLANSIMGAP (2026-09-26): the planner applies the segment merge to
    /// each cut before it stamps the cut into its own stock
    /// (`Adaptive3dGeometry::segment_merge_tolerance`), so the dressup
    /// pipeline does not merge again. A merge after the planner moves cuts
    /// the planner stock already holds. `new` leaves it `false`.
    ///
    /// 2D Adaptive sets it too (G-ADAPTPASSLOAD, 2026-09-26): its planner
    /// emits the path it walked (it drops only collinear points) and holds
    /// every step to the pass load on its own stock, so a 0.3 mm merge
    /// after it moves cuts off that stock (the six-island mop read 0.65
    /// where a merged run crossed a sliver the planner had left).
    pub planner_applies_segment_merge: bool,
    /// G-ADAPTPASSLOAD (2026-09-26): a helix entry ends with one full lap
    /// at the target Z, so the hole it leaves has a flat floor of radius
    /// `R + helix radius`. Without it the last turn leaves a helical step
    /// up to one pitch high across the ring, and the first cut out of the
    /// hole reads that step as fresh stock on both sides (sim radial 0.58
    /// on the six-island starter). The 2D Adaptive planner stamps the hole
    /// as cut, so its entries need the lap. `new` leaves it `false`.
    pub helix_floor_lap: bool,
    /// G-ADAPTPASSLOAD round 4 (2026-09-27): with entry style None, a
    /// plunge goes down through air by rapid to the clearance over the
    /// op's own replayed stock (the helix's first half) and feeds only the
    /// rest (`dressup::EntryStyle::Plunge`). The 2D Adaptive planner
    /// models a plunge as its own disc, which the XY-unchanged plunge
    /// keeps. `new` leaves it `false`.
    pub stock_aware_plunge: bool,
    /// P1b (geometry selection, lead ruling 2026-10-19): the lead-in/out
    /// dressup gives a lead only to a pass that ends where it starts
    /// ([`crate::dressup::LeadScope::ClosedPassesOnly`]). Trace sets it, so
    /// an open path is cut exactly on the drawn line: no lead arc goes past
    /// its start or its end. A closed loop keeps its leads. `new` leaves it
    /// `false`.
    pub leads_on_closed_passes_only: bool,
    /// P6.0b (geometry selection, SAFETY): the op's cut can be a finished
    /// edge (a wall, a groove or a surface). The dressup segment merge then
    /// runs at most at [`crate::polygon::FlattenPolicy::UNTOLERANCED_MM`]
    /// ([`Self::segment_merge_tolerance`]). The merge does not know the
    /// material side, and a merged chord at a corner moves toward the
    /// material: at 0.3 mm a Profile cut 0.228 mm into its corner band.
    /// `new` sets it to `true`; only an op with no finished edge clears
    /// it ([`Self::without_finished_edge`]).
    pub finished_edge: bool,
    /// G-MAXDEPTH (B2b): the op reads `DressupConfig::max_depth_of_cut`.
    /// The session stage `max_depth_steps` puts extra cuts before the
    /// finish where the stock before the op is thicker than the depth. A
    /// finishing op cuts to the final surface in one pass, so only the
    /// nine finishing rows set it ([`Self::with_max_depth_of_cut`]). `new`
    /// leaves it `false`.
    pub takes_max_depth_of_cut: bool,
}

/// May cutting segments be reordered globally by XY proximity?
/// The first argument of [`OperationTransformCapabilities::new`] (F027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalReorder {
    Allowed,
    Forbidden,
}

/// Must the toolpath keep its depth-pass order?
/// The second argument of [`OperationTransformCapabilities::new`] (F027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepthOrder {
    Required,
    Free,
}

/// Is the toolpath one continuous trace that a reorder or a link can break?
/// The third argument of [`OperationTransformCapabilities::new`] (F027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathContinuity {
    Required,
    Free,
}

/// May `apply_link_moves` bridge two fragments with a stay-down link?
/// The fourth argument of [`OperationTransformCapabilities::new`] (F027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkMoves {
    Allowed,
    Forbidden,
}

impl OperationTransformCapabilities {
    pub const fn new(
        global_reorder: GlobalReorder,
        depth_order: DepthOrder,
        continuity: PathContinuity,
        link_moves: LinkMoves,
    ) -> Self {
        Self {
            allows_rapid_reorder: true,
            allows_global_rapid_reorder: matches!(global_reorder, GlobalReorder::Allowed),
            requires_depth_order: matches!(depth_order, DepthOrder::Required),
            continuous_path_required: matches!(continuity, PathContinuity::Required),
            allows_link_moves: matches!(link_moves, LinkMoves::Allowed),
            ramp_fold_lap_cap: None,
            planner_applies_segment_merge: false,
            helix_floor_lap: false,
            stock_aware_plunge: false,
            leads_on_closed_passes_only: false,
            finished_edge: true,
            takes_max_depth_of_cut: false,
        }
    }

    /// The op takes the max depth of cut (G-MAXDEPTH B2b).
    pub const fn with_max_depth_of_cut(self) -> Self {
        Self {
            takes_max_depth_of_cut: true,
            ..self
        }
    }

    /// True when the op reads `DressupConfig::max_depth_of_cut`.
    pub fn takes_max_depth_of_cut(self) -> bool {
        self.takes_max_depth_of_cut
    }

    /// The op has no finished edge for the segment merge to move (P6.0b):
    /// the merge runs at the operator's tolerance.
    pub const fn without_finished_edge(self) -> Self {
        Self {
            finished_edge: false,
            ..self
        }
    }

    /// The tolerance (mm) the dressup segment merge runs at for this op,
    /// from the `requested` tolerance (P6.0b). An op with a finished edge
    /// gets at most [`crate::polygon::FlattenPolicy::UNTOLERANCED_MM`]: a
    /// merged chord then moves the cut no more than the offset flatten
    /// does. Other ops get `requested`.
    #[must_use]
    pub fn segment_merge_tolerance(self, requested: f64) -> f64 {
        if self.finished_edge {
            requested.min(crate::polygon::FlattenPolicy::UNTOLERANCED_MM)
        } else {
            requested
        }
    }

    /// The lead dressup leaves open passes alone (P1b).
    pub const fn with_leads_on_closed_passes_only(self) -> Self {
        Self {
            leads_on_closed_passes_only: true,
            ..self
        }
    }

    /// The scope the lead-in/out dressup applies for this op.
    pub fn lead_scope(self) -> crate::dressup::LeadScope {
        if self.leads_on_closed_passes_only {
            crate::dressup::LeadScope::ClosedPassesOnly
        } else {
            crate::dressup::LeadScope::EveryPass
        }
    }

    /// With entry style None a plunge rapids through air first
    /// (G-ADAPTPASSLOAD round 4).
    pub const fn with_stock_aware_plunge(self) -> Self {
        Self {
            stock_aware_plunge: true,
            ..self
        }
    }

    /// A helix entry ends with a flat lap at the target Z (G-ADAPTPASSLOAD).
    pub const fn with_helix_floor_lap(self) -> Self {
        Self {
            helix_floor_lap: true,
            ..self
        }
    }

    /// The planner applies the segment merge itself (G-PLANSIMGAP).
    pub const fn with_planner_segment_merge(self) -> Self {
        Self {
            planner_applies_segment_merge: true,
            ..self
        }
    }

    /// Disable both barriered and unbarriered rapid-order permutation.
    pub const fn without_rapid_reorder(self) -> Self {
        Self {
            allows_rapid_reorder: false,
            ..self
        }
    }

    /// The same capabilities with the R10 lap cap set.
    pub const fn with_ramp_fold_lap_cap(self, cap: Option<u32>) -> Self {
        Self {
            ramp_fold_lap_cap: cap,
            ..self
        }
    }

    pub fn allows_barriered_rapid_reorder(self) -> bool {
        self.allows_rapid_reorder && !self.continuous_path_required
    }

    pub fn allows_unbarriered_rapid_reorder(self) -> bool {
        self.allows_rapid_reorder
            && self.allows_global_rapid_reorder
            && !self.requires_depth_order
            && !self.continuous_path_required
    }

    pub fn allows_link_moves(self) -> bool {
        self.allows_link_moves
    }
}

// ── Phase 2 operation X-macro (architectural refactor 2026-06-06) ─────
//
// THE single authoritative operation list. Every row carries
// `(Variant, ConfigType, Category, Group, kind)`; the callback macros
// below generate the pure-list surfaces (`OperationType` decl, `ALL`,
// `category()`, `group()`, and the `OperationConfig` dispatch in the
// next section). Adding an
// operation = adding ONE row here (plus its registry entry and config
// struct — both compile-enforced).
//
// Deliberately NOT generated (plan §3.4): `spec()` bodies, `ParamDef`
// arrays, `OperationConfig` itself (serde-attribute regression risk),
// and execute.rs arms. `ALL_2D`/`ALL_3D` stay hand-written below and
// are sync-tested against the category tokens.
//
// Category tokens are `OpCategory` variant names: `Menu2d` / `Menu3d` /
// `SystemOnly`. A typo'd token fails with E0599 pointing at the row.
//
// The fourth column is the `OpGroup` of the op: the group of the add
// toolpath picker (operator ruling R2, GUI fix plan Stage 3). The
// compiler gives each op exactly one group.
//
// The fifth column is the snake_case kind token. It is BOTH the serde
// representation (`#[serde(rename_all = "snake_case")]` produces it) and
// [`OperationType::kind_str`], which is generated from it.
// `operation_type_serde_repr_pinned` guards that the two still agree.
macro_rules! for_each_op {
    ($m:ident) => {
        $m! {
            //  variant            config type                category     group           serde/kind token
            (Face,               FaceConfig,                Menu2d,      Cuts2d,         "face"),
            (Pocket,             PocketConfig,              Menu2d,      Cuts2d,         "pocket"),
            (Profile,            ProfileConfig,             Menu2d,      Cuts2d,         "profile"),
            (Adaptive,           AdaptiveConfig,            Menu2d,      Cuts2d,         "adaptive"),
            (VCarve,             VCarveConfig,              Menu2d,      EngravingInlay, "v_carve"),
            (Inlay,              InlayConfig,               Menu2d,      EngravingInlay, "inlay"),
            (InlayPlug,          InlayPlugConfig,           Menu2d,      EngravingInlay, "inlay_plug"),
            (Zigzag,             ZigzagConfig,              Menu2d,      Cuts2d,         "zigzag"),
            (Trace,              TraceConfig,               Menu2d,      EngravingInlay, "trace"),
            (Drill,              DrillConfig,               Menu2d,      Holes,          "drill"),
            (Bore,               BoreConfig,                Menu2d,      Holes,          "bore"),
            (Chamfer,            ChamferConfig,             Menu2d,      Cuts2d,         "chamfer"),
            (DropCutter,         DropCutterConfig,          Menu3d,      Finishing,      "drop_cutter"),
            (Adaptive3d,         Adaptive3dConfig,          Menu3d,      Roughing,       "adaptive3d"),
            (Waterline,          WaterlineConfig,           Menu3d,      Finishing,      "waterline"),
            (Pencil,             PencilConfig,              Menu3d,      Finishing,      "pencil"),
            (Scallop,            ScallopConfig,             Menu3d,      Finishing,      "scallop"),
            (UnifiedFinish,      UnifiedFinishConfig,       Menu3d,      Finishing,      "unified_finish"),
            (SteepShallow,       SteepShallowConfig,        Menu3d,      Finishing,      "steep_shallow"),
            (RampFinish,         RampFinishConfig,          Menu3d,      Finishing,      "ramp_finish"),
            (SpiralFinish,       SpiralFinishConfig,        Menu3d,      Finishing,      "spiral_finish"),
            (RadialFinish,       RadialFinishConfig,        Menu3d,      Finishing,      "radial_finish"),
            (HorizontalFinish,   HorizontalFinishConfig,    Menu3d,      Finishing,      "horizontal_finish"),
            (ProjectCurve,       ProjectCurveConfig,        Menu3d,      EngravingInlay, "project_curve"),
            // Auto-generated drilling operation for stock alignment pin
            // holes — in `ALL`, in neither user menu.
            (AlignmentPinDrill,  AlignmentPinDrillConfig,   SystemOnly,  Holes,          "alignment_pin_drill"),
        }
    };
}

/// Menu placement category, generated per op from the X-macro row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpCategory {
    /// Listed in the 2D operations menu (`OperationType::ALL_2D`).
    Menu2d,
    /// Listed in the 3D operations menu (`OperationType::ALL_3D`).
    Menu3d,
    /// In `OperationType::ALL` but in neither user menu (system-generated).
    SystemOnly,
}

/// The group of an operation in the add toolpath picker, from the
/// X-macro row (operator ruling R2). The picker draws the groups in the
/// order of [`OpGroup::ALL`].
///
/// The rule: an op that clears bulk material from a mesh is Roughing; an
/// op that cuts the final 3D surface is Finishing; an op from a drawing
/// that clears, cuts to a line or bevels an edge is a 2D cut; an op that
/// makes a round hole is Holes; an op that engraves or makes an inlay is
/// Engraving and inlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpGroup {
    Roughing,
    Finishing,
    Cuts2d,
    Holes,
    EngravingInlay,
}

impl OpGroup {
    /// Every group, in the order of the picker.
    pub const ALL: [OpGroup; 5] = [
        OpGroup::Roughing,
        OpGroup::Finishing,
        OpGroup::Cuts2d,
        OpGroup::Holes,
        OpGroup::EngravingInlay,
    ];

    /// The header text of the group in the picker.
    pub const fn label(self) -> &'static str {
        match self {
            OpGroup::Roughing => "Roughing",
            OpGroup::Finishing => "Finishing",
            OpGroup::Cuts2d => "2D cuts",
            OpGroup::Holes => "Holes",
            OpGroup::EngravingInlay => "Engraving and inlay",
        }
    }
}

macro_rules! define_operation_type {
    ($( ($variant:ident, $config:ident, $cat:ident, $group:ident, $kind:literal) ),+ $(,)?) => {
        /// Operation type for creating new toolpaths.
        ///
        /// GENERATED from the `for_each_op!` list — edit the list, not
        /// this block.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum OperationType {
            $($variant,)+
        }

        impl OperationType {
            /// Every operation, in canonical (list) order. GENERATED.
            pub const ALL: &[OperationType] = &[$(OperationType::$variant,)+];

            /// Menu placement for this op, from the X-macro category
            /// token. `ALL_2D`/`ALL_3D` stay hand-written and are
            /// sync-tested against this in
            /// `operation_partitions_cover_all_variants_once`.
            pub const fn category(self) -> OpCategory {
                match self {
                    $(OperationType::$variant => OpCategory::$cat,)+
                }
            }

            /// The picker group of this op, from the X-macro group
            /// token. GENERATED, so each op has exactly one group.
            pub const fn group(self) -> OpGroup {
                match self {
                    $(OperationType::$variant => OpGroup::$group,)+
                }
            }

            /// The variant's own name, for diagnostics that must name the
            /// operation that refused a field. GENERATED, so it cannot
            /// fall out of step with the operation list. Not a UI label —
            /// it is the Rust variant spelling.
            pub const fn name(self) -> &'static str {
                match self {
                    $(OperationType::$variant => stringify!($variant),)+
                }
            }

            /// Stable snake_case identifier for serialized / diagnostic
            /// use. GENERATED from the X-macro's fourth column, which is
            /// also what `#[serde(rename_all = "snake_case")]` emits for
            /// the variant — `operation_type_serde_repr_pinned` is the
            /// guard that the two stay one token.
            ///
            /// Unlike [`Self::label`] (human-facing UI text) this is
            /// suitable for JSON wire formats and for consumers that
            /// branch on op kind without parsing the prose label.
            pub const fn kind_str(self) -> &'static str {
                match self {
                    $(OperationType::$variant => $kind,)+
                }
            }
        }
    };
}
for_each_op!(define_operation_type);

macro_rules! define_operation_config_dispatch {
    ($( ($variant:ident, $config:ident, $cat:ident, $group:ident, $kind:literal) ),+ $(,)?) => {
        /// Per-variant dispatch surfaces. GENERATED from `for_each_op!`
        /// — edit the list, not this block.
        impl OperationConfig {
            pub fn op_type(&self) -> OperationType {
                match self {
                    $(OperationConfig::$variant(_) => OperationType::$variant,)+
                }
            }

            pub fn new_default(op_type: OperationType) -> Self {
                match op_type {
                    $(OperationType::$variant =>
                        OperationConfig::$variant(<$config>::default()),)+
                }
            }

            pub fn as_params(&self) -> &dyn OperationParams {
                match self {
                    $(OperationConfig::$variant(c) => c,)+
                }
            }

            pub fn as_params_mut(&mut self) -> &mut dyn OperationParams {
                match self {
                    $(OperationConfig::$variant(c) => c,)+
                }
            }
        }
    };
}
for_each_op!(define_operation_config_dispatch);

impl OperationType {
    pub const ALL_2D: &[OperationType] = &[
        OperationType::Face,
        OperationType::Pocket,
        OperationType::Profile,
        OperationType::Adaptive,
        OperationType::VCarve,
        OperationType::Inlay,
        OperationType::InlayPlug,
        OperationType::Zigzag,
        OperationType::Trace,
        OperationType::Drill,
        OperationType::Bore,
        OperationType::Chamfer,
    ];

    pub const ALL_3D: &[OperationType] = &[
        OperationType::DropCutter,
        OperationType::Adaptive3d,
        OperationType::Waterline,
        OperationType::Pencil,
        OperationType::Scallop,
        OperationType::UnifiedFinish,
        OperationType::SteepShallow,
        OperationType::RampFinish,
        OperationType::SpiralFinish,
        OperationType::RadialFinish,
        OperationType::HorizontalFinish,
        OperationType::ProjectCurve,
    ];

    pub const fn spec(self) -> OperationSpec {
        self.registry_entry().spec
    }

    /// W2.2: the registry's refusal of a tool of this kind, or `None` when
    /// the row's `tool_constraints` admit it. The generation prologue, the
    /// static diagnostic and the GUI validation all read this one text.
    pub fn tool_refusal(self, kind: crate::feeds::CutterKind) -> Option<String> {
        self.registry_entry()
            .tool_constraints
            .refusal(self.spec().label, kind)
    }

    /// K6 (decision E1): the tool refusal when the generator cannot compute
    /// with a tool of this kind (a missing input, ruling Q10), else `None`.
    /// A kind the row refuses but the generator can compute with is a
    /// warning ([`Self::tool_refusal`], `compat.tool_kind_refused`).
    pub fn tool_cannot_compute(self, kind: crate::feeds::CutterKind) -> Option<String> {
        let constraints = self.registry_entry().tool_constraints;
        if constraints.computes_with(kind) {
            return None;
        }
        constraints.refusal(self.spec().label, kind)
    }

    /// R2: the tool kinds the op needs, as words ("needs a flat end mill
    /// or a ball nose"), from the registry `tool_constraints`.
    pub fn needs_text(self) -> String {
        self.registry_entry().tool_constraints.needs_text()
    }

    /// The geometry the operation reads, from its registry row.
    pub fn geometry_requirement(self) -> GeometryRequirement {
        self.spec().geometry
    }

    /// True when the op can run with no model: an `Items` row whose
    /// default selection reads no model and gives the op something to cut
    /// (geometry selection P4.2). Face: the default is the stock outline
    /// (decision D5). Pin Drill: the default is empty and its item use may
    /// be empty (the stock pins are its holes, and a model only adds extra
    /// holes). The session, the GUI and the model-reference check read
    /// this to decide whether an op needs a model.
    pub fn is_stock_based(self) -> bool {
        match self.geometry_requirement() {
            GeometryRequirement::Items => {
                let may_be_empty = matches!(
                    self.capabilities().item_use,
                    ItemUse::Holes {
                        may_be_empty: true,
                        ..
                    }
                );
                OperationConfig::new_default(self)
                    .default_selection()
                    .is_some_and(|s| s.reads_no_model() && (may_be_empty || !s.is_empty()))
            }
            GeometryRequirement::Mesh | GeometryRequirement::ItemsAndMesh => false,
        }
    }

    /// Phase 1 registry accessor (architectural refactor 2026-06-06):
    /// THE single place to ask "what is this operation?". Exhaustive
    /// match — adding an `OperationType` variant does not compile until
    /// it has a registry entry, and an entry cannot be written without
    /// explicitly deciding its spec, settable-param schema, and tool
    /// constraints. Behavior (generation) stays in `compute::execute`
    /// until the Phase 5 adapters.
    pub const fn registry_entry(self) -> &'static OpRegistryEntry {
        match self {
            OperationType::Face => &REG_FACE,
            OperationType::Pocket => &REG_POCKET,
            OperationType::Profile => &REG_PROFILE,
            OperationType::Adaptive => &REG_ADAPTIVE,
            OperationType::VCarve => &REG_VCARVE,
            OperationType::Inlay => &REG_INLAY,
            OperationType::InlayPlug => &REG_INLAY_PLUG,
            OperationType::Zigzag => &REG_ZIGZAG,
            OperationType::Trace => &REG_TRACE,
            OperationType::Drill => &REG_DRILL,
            OperationType::Bore => &REG_BORE,
            OperationType::Chamfer => &REG_CHAMFER,
            OperationType::DropCutter => &REG_DROP_CUTTER,
            OperationType::Adaptive3d => &REG_ADAPTIVE3D,
            OperationType::Waterline => &REG_WATERLINE,
            OperationType::Pencil => &REG_PENCIL,
            OperationType::Scallop => &REG_SCALLOP,
            OperationType::UnifiedFinish => &REG_UNIFIED_FINISH,
            OperationType::SteepShallow => &REG_STEEP_SHALLOW,
            OperationType::RampFinish => &REG_RAMP_FINISH,
            OperationType::SpiralFinish => &REG_SPIRAL_FINISH,
            OperationType::RadialFinish => &REG_RADIAL_FINISH,
            OperationType::HorizontalFinish => &REG_HORIZONTAL_FINISH,
            OperationType::ProjectCurve => &REG_PROJECT_CURVE,
            OperationType::AlignmentPinDrill => &REG_ALIGNMENT_PIN_DRILL,
        }
    }

    pub fn label(self) -> &'static str {
        self.spec().label
    }

    /// Does a per-tool reach map ([`crate::maps::reach_map`]) say anything about
    /// this operation? P5, 2026-09-08.
    ///
    /// **Derived from the registry, not a name list**: the operation must
    /// read a 3D mesh ([`GeometryRequirement::Mesh`]) and must not be a
    /// roughing pass ([`UiProcessRole::Roughing`]). A reach map answers
    /// "which of this surface can this cutter form", which is a finishing
    /// question — a rough leaves stock everywhere on purpose.
    ///
    /// On the registry as it stands that yields exactly ten operations:
    /// `drop_cutter`, `waterline`, `pencil`, `scallop`, `unified_finish`,
    /// `steep_shallow`, `ramp_finish`, `spiral_finish`, `radial_finish` and
    /// `horizontal_finish`. `waterline` is in because it rides the same
    /// surface, even though its registry role is
    /// [`UiProcessRole::SemiFinish`]; `adaptive3d` is out because it is
    /// roughing; `project_curve` is out because its geometry requirement is
    /// [`GeometryRequirement::ItemsAndMesh`] and its reach question is about a
    /// curve, not a surface.
    ///
    /// There is deliberately **no tool precondition.** The reach walk is a
    /// min-filter with the cutter's own
    /// [`crate::tool::MillingCutter::height_at_radius`] profile, which is
    /// exact for every shipped shape — ball, tapered ball, flat, bull nose
    /// and V-bit alike — so a shape gate would only refuse answers it can
    /// give.
    #[must_use]
    pub fn supports_reach_map(self) -> bool {
        let spec = self.spec();
        matches!(spec.geometry, GeometryRequirement::Mesh)
            && !matches!(spec.ui_process_role, UiProcessRole::Roughing)
    }

    /// Is this operation's `stepover()` a **lateral pass spacing over the
    /// surface** — the distance that leaves a cusp between neighbouring
    /// passes of a spherical tip?
    ///
    /// Only true where the closed form
    /// `cusp = R − sqrt(R² − (stepover/2)²)` describes what the operator
    /// will actually feel on the part, because
    /// [`crate::session::ProjectSession::reach_tolerance_for`] uses it as the
    /// reach map's bar for an op that declares no scallop height of its own
    /// (F2, 2026-09-08). The default 0.05 mm bar is a **finish-quality
    /// guess**; the raster's own cusp is a measurement of the same surface,
    /// and on the operator's wanaka case the two were 0.146 against 0.050 —
    /// so the map was judging a 1.5 mm raster against a bar three times
    /// finer than the pass spacing could ever deliver.
    ///
    /// Declared one arm at a time rather than derived from "has a
    /// `stepover()`", because four of the ten reach-map operations carry a
    /// `stepover()` that is NOT a surface raster spacing:
    ///
    /// * `Waterline` — its step is `z_step`, a VERTICAL drop between
    ///   contours, and it publishes no `stepover()` at all.
    /// * `Pencil` — `offset_stepover` is the spacing of an offset fan either
    ///   side of one valley seam, and only exists when
    ///   `num_offset_passes > 1`. A pencil pass does not cover the surface,
    ///   so it has no raster cusp.
    /// * `RadialFinish` — spokes at an `angular_step`, so the spacing varies
    ///   from zero at the hub to a maximum at the rim. One cusp number would
    ///   be wrong nearly everywhere.
    /// * `RampFinish` — publishes no `stepover()`.
    ///
    /// `Scallop` and `UnifiedFinish` are absent for the opposite reason:
    /// they declare a `scallop_height()`, which is consulted first.
    ///
    /// CMP-07: the membership list moved onto the registry row
    /// (`OpPolicy::raster_stepover_is_lateral`). As a `matches!` it failed
    /// OPEN — a 25th operation joined the false side without a compiler
    /// word. The set is pinned by `lateral_raster_stepover_set_is_pinned`.
    #[must_use]
    pub fn lateral_raster_stepover(self) -> bool {
        self.registry_entry().policy.raster_stepover_is_lateral
    }

    /// True for op kinds whose kinematics are Z-only (peck-plunge drilling).
    /// Used by the verdict layer to suppress rapid:cut-ratio and engagement
    /// signals that don't apply to drilling — see fix-plan §1 A12.
    ///
    /// THE canonical drill-family predicate (Phase 1 T4 consolidated the
    /// open-coded `Drill | AlignmentPinDrill` matches in the chipload /
    /// power / deflection gates and the narrate
    /// `is_drill_cycle` flag onto this). The membership set is pinned by
    /// `drill_kinematics_set_is_pinned`; extend it deliberately.
    ///
    /// CMP-07: the class is a registry row field (`OpPolicy::kinematics`)
    /// and no longer a `matches!` list that fails open.
    pub fn is_drill_kinematics(self) -> bool {
        self.registry_entry().policy.kinematics == Kinematics::DrillZOnly
    }

    /// R10: the ramp-fold lap cap for this operation's process role. The
    /// finishing roles (`Finish`, `SemiFinish`) get
    /// [`crate::dressup::RAMP_FOLD_MAX_LAPS`]; a rough gets `None` and
    /// keeps folding (operator ruling 2026-09-18: a rough that laps a
    /// short run cuts material that has to go, and the alternative is a
    /// flat end mill plunging into fresh stock).
    pub fn ramp_fold_lap_cap(self) -> Option<u32> {
        match self.spec().ui_process_role {
            UiProcessRole::Finish | UiProcessRole::SemiFinish => {
                Some(crate::dressup::RAMP_FOLD_MAX_LAPS)
            }
            UiProcessRole::Roughing => None,
        }
    }

    /// W2.4: the op kind's capabilities, from its registry row. The row's
    /// transform gets the R10 lap cap of the process role here. A caller
    /// with an [`OperationConfig`] in hand calls
    /// [`OperationConfig::capabilities`], which also reads the config.
    pub fn capabilities(self) -> RowCapabilities {
        let row = self.registry_entry().capabilities;
        Capabilities {
            transform: row
                .transform
                .with_ramp_fold_lap_cap(self.ramp_fold_lap_cap()),
            ..row
        }
    }

    /// R-A (SAFETY): what the op kind does with the part outline of a
    /// mesh model ([`OutlineUse`]). The match names every op, so a new op
    /// states its rule. [`OperationConfig::outline_use`] reads the Profile
    /// side on top of it.
    pub const fn outline_use(self) -> OutlineUse {
        match self {
            // The config arm refuses side Inside and On.
            OperationType::Profile => OutlineUse::Default,
            // Each follows a line the operator names; the default does not
            // take the outline.
            OperationType::Trace | OperationType::ProjectCurve => OutlineUse::PickOnly,
            // These ops have no selection slot; their boundary reads
            // `BOUNDARY_OUTLINE_USE`.
            OperationType::DropCutter
            | OperationType::Adaptive3d
            | OperationType::Waterline
            | OperationType::Pencil
            | OperationType::Scallop
            | OperationType::UnifiedFinish
            | OperationType::SteepShallow
            | OperationType::RampFinish
            | OperationType::SpiralFinish
            | OperationType::RadialFinish
            | OperationType::HorizontalFinish => OutlineUse::PickOnly,
            // An area or an edge of the outline is the whole part.
            OperationType::Face
            | OperationType::Pocket
            | OperationType::Adaptive
            | OperationType::VCarve
            | OperationType::Inlay
            | OperationType::InlayPlug
            | OperationType::Zigzag
            | OperationType::Drill
            | OperationType::Bore
            | OperationType::Chamfer
            | OperationType::AlignmentPinDrill => OutlineUse::Refuse,
        }
    }
}

/// Common parameter accessors for all operation configs.
///
/// Implemented by each config struct to eliminate per-variant match arms.
/// Optional fields (stepover, depth_per_pass) return None by default.
///
/// The two optional setters report whether they wrote. A config that
/// carries the field overrides the setter and returns `true`; a config
/// that has no such field keeps the default body, writes nothing and
/// returns `false`. `ProjectSession::set_toolpath_param` refuses on
/// `false` instead of reporting a success it did not deliver (N5).
pub trait OperationParams {
    /// The cut feed (mm/min), or `None` when it is not set (S11: Suggest
    /// had no data for the tool, and the operator did not set it).
    fn feed_rate(&self) -> Option<f64>;
    fn set_feed_rate(&mut self, value: f64);

    /// Returns the plunge rate. Drill operations return feed_rate since they're purely vertical.
    /// `None` when it is not set (S11).
    fn plunge_rate(&self) -> Option<f64>;
    fn set_plunge_rate(&mut self, value: f64);
    /// The name of the field the plunge rate reads: `plunge_rate`, or
    /// `feed_rate` on a drilling op (its motion is vertical).
    fn plunge_field(&self) -> &'static str;
    /// S11: clear the cut feed (a `null` from a setter).
    fn unset_feed_rate(&mut self);
    /// S11: clear the plunge feed (a `null` from a setter).
    fn unset_plunge_rate(&mut self);

    /// Feed (mm/min) of a helix or ramp entry through material, when the
    /// operator set one. `None` uses the plunge feed.
    fn ramp_feed_rate(&self) -> Option<f64> {
        None
    }
    /// Write the entry ramp feed. Returns `false` when this config has no
    /// such field (a drill cycle has no entry).
    fn set_ramp_feed_rate(&mut self, _value: Option<f64>) -> bool {
        false
    }

    /// The stepover, or `None` when the config has no stepover field or
    /// the field is not set (P10: a tool-derived field with no tool).
    fn stepover(&self) -> Option<f64> {
        None
    }
    /// True when this config has a stepover field (set or not).
    fn has_stepover(&self) -> bool {
        false
    }
    /// Write the stepover. Returns `false` when this config has no such
    /// field, so the caller can refuse instead of discarding the value.
    fn set_stepover(&mut self, _value: f64) -> bool {
        false
    }

    /// The depth per pass, or `None` when the config has no such field or
    /// the field is not set (P10).
    fn depth_per_pass(&self) -> Option<f64> {
        None
    }
    /// True when this config has a depth-per-pass field (set or not).
    fn has_depth_per_pass(&self) -> bool {
        false
    }

    /// TOTAL depth of the cut (mm), when the operation carries one.
    ///
    /// Distinct from [`Self::depth_per_pass`], which is the per-pass step.
    /// The pair is what makes the realised depth a staircase: generation
    /// cuts `total / ceil(total / per_pass)` — see
    /// [`crate::ops::depth::realised_step_down`].
    ///
    /// `None` for operations whose depth comes from the model surface rather
    /// than from a parameter (Adaptive3d, Waterline, RampFinish) and for
    /// every operation with no depth at all. Absence is the honest answer
    /// there: those cuts have no total to divide.
    fn total_depth(&self) -> Option<f64> {
        None
    }
    /// Write the depth per pass. Returns `false` when this config has no
    /// such field, so the caller can refuse instead of discarding the
    /// value.
    fn set_depth_per_pass(&mut self, _value: f64) -> bool {
        false
    }

    /// Maximum scallop ridge height between adjacent passes (mm). Used
    /// by surface-following finish ops (currently only `ScallopConfig`)
    /// where the planner derives stepover from this + tool ball radius
    /// via the chord-height formula. Distinct from `stepover()` because
    /// units and magnitudes differ — a 0.1 mm scallop on a 6 mm ball
    /// gives ~1.55 mm radial step.
    fn scallop_height(&self) -> Option<f64> {
        None
    }
    fn set_scallop_height(&mut self, _value: f64) {}

    fn depth_semantics(&self) -> DepthSemantics;

    /// Per-toolpath spindle speed override. `None` means "use the project
    /// default" (`PostConfig.spindle_speed`); resolve via
    /// [`effective_spindle_rpm`].
    fn spindle_rpm(&self) -> Option<u32>;
    fn set_spindle_rpm(&mut self, rpm: Option<u32>);
}

/// Operation-specific configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "params", rename_all = "snake_case")]
pub enum OperationConfig {
    Face(FaceConfig),
    Pocket(PocketConfig),
    Profile(ProfileConfig),
    Adaptive(AdaptiveConfig),
    VCarve(VCarveConfig),
    Inlay(InlayConfig),
    InlayPlug(InlayPlugConfig),
    Zigzag(ZigzagConfig),
    Trace(TraceConfig),
    Drill(DrillConfig),
    Bore(BoreConfig),
    Chamfer(ChamferConfig),
    DropCutter(DropCutterConfig),
    Adaptive3d(Adaptive3dConfig),
    Waterline(WaterlineConfig),
    Pencil(PencilConfig),
    Scallop(ScallopConfig),
    UnifiedFinish(UnifiedFinishConfig),
    SteepShallow(SteepShallowConfig),
    RampFinish(RampFinishConfig),
    SpiralFinish(SpiralFinishConfig),
    RadialFinish(RadialFinishConfig),
    HorizontalFinish(HorizontalFinishConfig),
    ProjectCurve(ProjectCurveConfig),
    AlignmentPinDrill(AlignmentPinDrillConfig),
}

impl OperationConfig {
    /// R-A (SAFETY): what this op does with the part outline of a mesh
    /// model. The op kind states it ([`OperationType::outline_use`]); a
    /// Profile takes it by default with side Outside only. Inside cuts the
    /// part away, and On cuts half of the tool into the part.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "delegate: the rest read the exhaustive `OperationType::outline_use` (named: OperationConfig::Profile)"
    )]
    pub fn outline_use(&self) -> OutlineUse {
        match self {
            OperationConfig::Profile(c) => match c.side {
                crate::ops::profile::ProfileSide::Outside => OutlineUse::Default,
                crate::ops::profile::ProfileSide::Inside | crate::ops::profile::ProfileSide::On => {
                    OutlineUse::Refuse
                }
            },
            other => other.op_type().outline_use(),
        }
    }

    /// How the viewport shows a face of this op's selection (round 4): an
    /// area use (`Regions`, `RegionsExtendOpen`) lights the fill, every
    /// line use (`Curves`, `Edges`, `Holes`, `None`) the ring. One
    /// correction that the item use cannot give: a Profile cuts along the
    /// outline of its region on every side (Inside and Outside read
    /// `Regions`, On reads `Curves`), so it lights the ring.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "delegate: the rest read the exhaustive `ItemUse` match (named: OperationConfig::Profile)"
    )]
    pub fn face_feedback(&self) -> FaceFeedback {
        match self {
            OperationConfig::Profile(_) => FaceFeedback::Ring,
            other => match other.capabilities().item_use {
                ItemUse::Regions | ItemUse::RegionsExtendOpen { .. } => FaceFeedback::Fill,
                ItemUse::Curves | ItemUse::Edges | ItemUse::Holes { .. } | ItemUse::None => {
                    FaceFeedback::Ring
                }
            },
        }
    }

    /// R6a (operator ruling 2026-10-30, "facing down shouldn't really be
    /// an issue"): what this op does with a picked face that points down
    /// in the setup. THE answer; `selection::view` reads it from the
    /// resolution. It follows [`Self::face_feedback`]:
    ///
    /// - a ring reader keeps the face and cuts its outline at the face
    ///   plane Z (a Profile on every side, Trace, Project Curve);
    /// - a fill reader refuses `FaceFacesDown`: a fill needs a top to
    ///   stand on;
    /// - an edge reader (Chamfer, `ItemUse::Edges`) refuses too, although
    ///   it lights the ring: a bevel needs the material below the edge
    ///   (R-C, SAFETY).
    pub fn down_faces(&self) -> crate::selection::DownFaces {
        use crate::selection::DownFaces;
        match (self.face_feedback(), self.capabilities().item_use) {
            (FaceFeedback::Fill, _) | (FaceFeedback::Ring, ItemUse::Edges) => DownFaces::Refuse,
            (
                FaceFeedback::Ring,
                ItemUse::Regions
                | ItemUse::RegionsExtendOpen { .. }
                | ItemUse::Curves
                | ItemUse::Holes { .. }
                | ItemUse::None,
            ) => DownFaces::Keep,
        }
    }

    /// R-A: true when a Profile Outside on the part outline frees the part
    /// from the stock: no tab (no automatic tab, no hand tab) and a floor
    /// at or below the model bottom (`Floor::ModelBottom` with a depth of
    /// 0 or more). The "frees the part" note reads it
    /// (`selection::drop_part_free_note`).
    pub fn frees_the_part(&self) -> bool {
        match self {
            OperationConfig::Profile(c) => {
                c.tab_count == 0
                    && c.tab_points.is_empty()
                    && matches!(
                        c.floor,
                        crate::compute::floor::Floor::ModelBottom { depth } if depth >= 0.0
                    )
            }
            OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Adaptive(_)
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
            | OperationConfig::AlignmentPinDrill(_) => false,
        }
    }

    /// W2.4: this operation's capabilities. The registry row
    /// ([`OperationType::capabilities`]) is the default; an arm overrides
    /// only a field that reads this config. The match names every variant,
    /// so a new operation states its overrides, even when it has none.
    pub fn capabilities(&self) -> Capabilities {
        let row = self
            .op_type()
            .capabilities()
            .with_entry_probe(self.entry_probe());
        match self {
            // Discrete-ring Scallop takes global reorder and no links; see
            // `TRANSFORM_DISCRETE_SCALLOP`. Continuous Scallop keeps the row.
            OperationConfig::Scallop(c) => Capabilities {
                transform: if c.continuous {
                    row.transform
                } else if row.transform.takes_max_depth_of_cut() {
                    // G-MAXDEPTH: the row states the max depth of cut.
                    TRANSFORM_DISCRETE_SCALLOP.with_max_depth_of_cut()
                } else {
                    TRANSFORM_DISCRETE_SCALLOP
                },
                ..row
            },
            // P6.3: side On cuts on the line, so it reads the lines of the
            // selection (closed rings and open paths). Outside and Inside
            // keep the row's closed areas.
            OperationConfig::Profile(c) => Capabilities {
                item_use: match c.side {
                    crate::ops::profile::ProfileSide::On => ItemUse::Curves,
                    crate::ops::profile::ProfileSide::Outside
                    | crate::ops::profile::ProfileSide::Inside => row.item_use,
                },
                ..row
            },
            // P6.4 (ruling O-2): Extend to stock closes each open path by
            // the stock edge; Skip keeps the row's closed areas.
            OperationConfig::Pocket(c) => Capabilities {
                item_use: c
                    .open_paths
                    .side()
                    .map_or(row.item_use, |side| ItemUse::RegionsExtendOpen { side }),
                ..row
            },
            OperationConfig::Adaptive(c) => Capabilities {
                planner_uniform_engagement: matches!(
                    c.path_strategy,
                    crate::adaptive::PathStrategy2d::ContourSpiral
                ),
                ..row
            },
            // No field of these configs changes a capability beyond the
            // entry probe, which `entry_probe` resolved above. P6.2: Trace
            // reads `Curves` for every compensation (the row): on the line,
            // or offset to one side of a loop or an open path.
            OperationConfig::Trace(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_)
            | OperationConfig::Face(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Bore(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::ProjectCurve(_)
            | OperationConfig::AlignmentPinDrill(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::DropCutter(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::RampFinish(_)
            // Removal step R2: no 3D Rough strategy left holds a uniform
            // planner engagement (ContourSpiral did), so the row stands.
            | OperationConfig::Adaptive3d(_) => row,
        }
    }

    /// CONTRACT K1: the cut of this op, from its own config fields
    /// (feeds contract P4). The match names every variant and has no
    /// wildcard arm, so a new operation does not compile until it states
    /// its cut. Each arm follows the row's [`CutRule`]
    /// (`Capabilities::cut_rule`); the sentry
    /// `every_op_states_its_cut_k1` holds the two equal.
    ///
    /// The values are the config `f64` values, bit for bit. No stage
    /// refuses a job on a value here (ruling Q6).
    #[must_use]
    pub fn cut_spec(&self) -> CutSpec {
        const SURFACE_DEPTH: &str = "the model sets the depth";
        let mm = |value: f64| Stated::new(Mm::new(value));
        let set = |value: Option<f64>| value.map(mm);
        let known_or_unset = |depth: Option<f64>| match depth {
            Some(depth) => TotalDepth::Known(mm(depth)),
            None => TotalDepth::Unset,
        };
        match self {
            OperationConfig::Face(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: TotalDepth::Known(mm(c.depth)),
                // P29-5b: the stock region grows by `stock_offset`, so its
                // first row is open on one side. Any other region keeps
                // the tool inside the outline as a pocket does (ruling
                // O-3), so its first row is a slot.
                first_pass: if c.selection.is_stock() {
                    FirstPass::NotSlot
                } else {
                    FirstPass::Slot
                },
            },
            OperationConfig::Pocket(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: TotalDepth::FromHeights,
                first_pass: FirstPass::Slot,
            },
            // P4 decision D3: with no prior clearing, the first pass of
            // every side has material on both sides.
            OperationConfig::Profile(c) => CutSpec {
                radial: Radial::Slot,
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: TotalDepth::FromHeights,
                first_pass: FirstPass::Slot,
            },
            OperationConfig::Adaptive(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: TotalDepth::FromHeights,
                first_pass: if c.slot_clearing {
                    FirstPass::Slot
                } else {
                    // P29-5b: the planner holds every fed step to the pass
                    // ceiling `c D` (`adaptive/CLAUDE.md`). The opening is
                    // a helix bore, which the op declares as its entry
                    // (`Entry(Helix)`). So the body cuts no slot.
                    FirstPass::NotSlot
                },
            },
            OperationConfig::VCarve(c) => CutSpec {
                radial: Radial::Groove,
                axial: Axial::Surface {
                    max: c.max_depth.map(mm),
                },
                total: TotalDepth::None("the V depth follows the outline"),
                // P29-5b: the first row is a full V slot.
                first_pass: FirstPass::Slot,
            },
            OperationConfig::Inlay(c) => CutSpec {
                radial: Radial::Groove,
                axial: Axial::OnePass(c.pocket_depth.map(mm)),
                total: known_or_unset(c.pocket_depth),
                // P29-5b: the wall pass is a full V slot at the pocket
                // depth.
                first_pass: FirstPass::Slot,
            },
            OperationConfig::InlayPlug(c) => CutSpec {
                radial: Radial::Groove,
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: known_or_unset(c.total_cut_depth()),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::Zigzag(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: TotalDepth::FromHeights,
                first_pass: FirstPass::Slot,
            },
            // D3: every compensation is a slot on the first pass.
            OperationConfig::Trace(c) => CutSpec {
                radial: Radial::Slot,
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: known_or_unset(c.depth),
                first_pass: FirstPass::Slot,
            },
            OperationConfig::Drill(c) => CutSpec {
                radial: Radial::Axial,
                axial: Axial::Peck(set(c.peck_depth)),
                total: TotalDepth::FromHeights,
                first_pass: FirstPass::NotSlot,
            },
            // D3: the helix has material on both sides of the tool.
            OperationConfig::Bore(c) => CutSpec {
                radial: Radial::Slot,
                axial: Axial::HelixPitch(mm(c.pitch)),
                total: TotalDepth::FromHeights,
                first_pass: FirstPass::Slot,
            },
            OperationConfig::Chamfer(c) => CutSpec {
                radial: Radial::Groove,
                axial: Axial::ChamferWidth(mm(c.chamfer_width)),
                total: TotalDepth::None("from chamfer_width and the tool angle"),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::DropCutter(c) => CutSpec {
                radial: match c.scallop_height {
                    Some(scallop) => Radial::Scallop(mm(scallop)),
                    None => Radial::Width(set(c.stepover)),
                },
                axial: Axial::Surface { max: None },
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::Adaptive3d(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::PerPass(set(c.depth_per_pass)),
                total: TotalDepth::FromHeights,
                // P29-5b (lead ruling Q1, option A): under `ContourParallel`
                // the perimeter sweep opens every level, a full slot at
                // the full depth. Under `GeodesicAdaptive` the sweep runs
                // only where the grow refuses, a fact of the generation.
                first_pass: match c.clearing_strategy {
                    super::operation_configs::ClearingStrategy::ContourParallel => FirstPass::Slot,
                    super::operation_configs::ClearingStrategy::GeodesicAdaptive => {
                        // EXEMPT(U-PerimeterSweep)
                        FirstPass::NotSlot
                    }
                },
            },
            OperationConfig::Waterline(c) => CutSpec {
                radial: Radial::SurfaceFollow,
                axial: Axial::ZStep(set(c.z_step)),
                total: TotalDepth::FromHeights,
                first_pass: FirstPass::NotSlot,
            },
            // The offset stepover exists only when the pass count asks for
            // offsets (the `stepover()` gate of `PencilConfig`).
            OperationConfig::Pencil(c) => CutSpec {
                radial: if c.num_offset_passes > 1 {
                    Radial::Width(set(c.offset_stepover))
                } else {
                    Radial::SurfaceFollow
                },
                axial: Axial::Surface { max: None },
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::Scallop(c) => CutSpec {
                radial: Radial::Scallop(mm(c.scallop_height)),
                axial: Axial::Surface { max: None },
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::UnifiedFinish(c) => CutSpec {
                radial: Radial::Scallop(mm(c.scallop_height)),
                axial: Axial::ZStep(set(c.z_step)),
                total: TotalDepth::FromHeights,
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::SteepShallow(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::ZStep(set(c.z_step)),
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::RampFinish(c) => CutSpec {
                radial: Radial::SurfaceFollow,
                axial: Axial::Surface {
                    max: set(c.max_stepdown),
                },
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::SpiralFinish(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::Surface { max: None },
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::RadialFinish(c) => CutSpec {
                radial: Radial::AngularStep(Stated::new(c.angular_step)),
                axial: Axial::Surface { max: None },
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            OperationConfig::HorizontalFinish(c) => CutSpec {
                radial: Radial::Width(set(c.stepover)),
                axial: Axial::Surface { max: None },
                total: TotalDepth::None(SURFACE_DEPTH),
                first_pass: FirstPass::NotSlot,
            },
            // D3: every side is a slot on the first pass. P16 (review D7):
            // `depth` is a signed offset from the model surface, not a depth
            // into the stock; the simulation gives that depth.
            // P33: with a depth per pass the op cuts in passes from the op
            // top Z, and no pass cuts more than that depth: the stated
            // depth of the cut is the depth of one pass. With no key the
            // one pass keeps the surface offset.
            OperationConfig::ProjectCurve(c) => CutSpec {
                radial: Radial::Slot,
                axial: match c.depth_per_pass {
                    Some(step) => Axial::PerPass(Some(mm(step))),
                    None => Axial::SurfaceOffset(c.depth.map(mm)),
                },
                total: TotalDepth::None(DEPTH_AFTER_SIMULATION),
                first_pass: FirstPass::Slot,
            },
            OperationConfig::AlignmentPinDrill(c) => CutSpec {
                radial: Radial::Axial,
                axial: Axial::Peck(set(c.peck_depth)),
                total: TotalDepth::None("stock thickness plus spoilboard_penetration"),
                first_pass: FirstPass::NotSlot,
            },
        }
    }

    /// The widest width that the op's planner holds at the full feed
    /// (K7, feeds contract P9; P23a). The pre-sim power case `PlannerCap`
    /// and the chip-thinning lift of Suggest read it through the declared
    /// planner-cap cut ([`CutList::full_feed_width`]).
    ///
    /// - 2D Adaptive and 3D Rough under `GeodesicAdaptive`: the pass
    ///   ceiling `c D` ([`PlannerWidth::PassCeiling`]). Both planners hold
    ///   every fed step to it (`adaptive/CLAUDE.md`, `adaptive3d/CLAUDE.md`
    ///   P22f-2a).
    /// - 3D Rough under `ContourParallel`: that plan holds no bound. It
    ///   keeps the multiplier of the load-only `trochoid_cap_mult`
    ///   (`adaptive3d::effective_trochoid_cap_mult`) for the power case
    ///   only. The value has no source (operator ruling Q2); it stays
    ///   until a contour-parallel width rule exists (P23a open item).
    /// - Every other op: no planner bound.
    #[must_use]
    pub fn planner_width(&self) -> PlannerWidth {
        match self {
            OperationConfig::Adaptive3d(c) => match c.clearing_strategy {
                super::operation_configs::ClearingStrategy::GeodesicAdaptive => {
                    PlannerWidth::PassCeiling
                }
                super::operation_configs::ClearingStrategy::ContourParallel => {
                    // EXEMPT(P28-13, P28-14)
                    PlannerWidth::CapMult(crate::adaptive3d::effective_trochoid_cap_mult(
                        c.trochoid_cap_mult,
                    ))
                }
            },
            OperationConfig::Adaptive(_) => PlannerWidth::PassCeiling,
            OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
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
            | OperationConfig::AlignmentPinDrill(_) => PlannerWidth::None,
        }
    }

    /// The row's [`EntryProbeRule`], resolved against this config.
    fn entry_probe(&self) -> EntryProbe {
        match self.op_type().capabilities().entry_probe {
            EntryProbeRule::Prism => EntryProbe::Prism,
            EntryProbeRule::SurfaceFixed { leave_mm } => EntryProbe::Surface { leave_mm },
            EntryProbeRule::SurfaceFromConfig => match self.stock_to_leave_dial() {
                Some(leave_mm) => EntryProbe::Surface { leave_mm },
                // Not reached: `every_op_states_its_capabilities_w2_4`
                // proves that every `SurfaceFromConfig` row has a dial. The
                // CL surface is the side that cannot gouge the part.
                None => EntryProbe::Surface { leave_mm: 0.0 },
            },
        }
    }

    /// W6.2: the surface cell mask this config states, or `None` when the
    /// op masks no cell by slope. The match names every variant, so a new
    /// op states whether it masks. `compute::execute::Territory` reads it.
    pub fn surface_mask(&self) -> Option<crate::compute::execute::SurfaceMask> {
        use crate::compute::execute::SurfaceMask;
        let band = |from_deg: f64, to_deg: f64| {
            crate::finish::finish_setup::slope_filter_active(from_deg, to_deg)
                .then_some(SurfaceMask::SlopeBand { from_deg, to_deg })
        };
        match self {
            OperationConfig::DropCutter(c) => band(c.slope_from, c.slope_to),
            OperationConfig::Scallop(c) => band(c.slope_from, c.slope_to),
            OperationConfig::RampFinish(c) => band(c.slope_from, c.slope_to),
            OperationConfig::SteepShallow(c) => Some(SurfaceMask::SteepShallowSplit {
                threshold_deg: c.threshold_angle,
            }),
            OperationConfig::HorizontalFinish(c) => Some(SurfaceMask::Flat {
                max_slope_deg: c.angle_threshold,
            }),
            OperationConfig::UnifiedFinish(c) => Some(SurfaceMask::Bands {
                steep_threshold_deg: c.steep_threshold_deg,
                waterline_threshold_deg: c.waterline_threshold_deg,
            }),
            OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Bore(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::ProjectCurve(_)
            | OperationConfig::AlignmentPinDrill(_) => None,
        }
    }

    /// P29-9 9c (ruling Q1 (a)): the axial stock (mm) that this op leaves
    /// for the next op, or `None` when the op states none: the 3D Rough
    /// `stock_to_leave_axial` (the planner offsets in Z), else the
    /// `stock_to_leave` dial of a finish op ([`Self::stock_to_leave_dial`]).
    /// The match names every variant.
    #[must_use]
    pub fn axial_stock_to_leave_mm(&self) -> Option<f64> {
        match self {
            OperationConfig::Adaptive3d(c) => Some(c.stock_to_leave_axial),
            OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_)
            | OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Bore(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::DropCutter(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::ProjectCurve(_)
            | OperationConfig::AlignmentPinDrill(_) => self.stock_to_leave_dial(),
        }
    }

    /// The config's `stock_to_leave` dial, or `None` when the op has none.
    /// The match names every variant, so a new op states whether it has
    /// the dial.
    pub fn stock_to_leave_dial(&self) -> Option<f64> {
        match self {
            OperationConfig::Pencil(c) => Some(c.stock_to_leave),
            OperationConfig::Scallop(c) => Some(c.stock_to_leave),
            OperationConfig::UnifiedFinish(c) => Some(c.stock_to_leave),
            OperationConfig::SteepShallow(c) => Some(c.stock_to_leave),
            OperationConfig::RampFinish(c) => Some(c.stock_to_leave),
            OperationConfig::SpiralFinish(c) => Some(c.stock_to_leave),
            OperationConfig::RadialFinish(c) => Some(c.stock_to_leave),
            OperationConfig::HorizontalFinish(c) => Some(c.stock_to_leave),
            OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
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
            | OperationConfig::ProjectCurve(_)
            | OperationConfig::AlignmentPinDrill(_) => None,
        }
    }

    /// The op's link hookup dial (mm): the value of the field that
    /// `Capabilities::relink_dial` names, or `None` when the row names no
    /// dial. Each config reads its dial in one place (`link_hookup_mm` in
    /// `operation_configs.rs`), and the runners read that same method.
    /// The G-MAXDEPTH extra cuts take their link cap from it
    /// (`session::compute::max_depth`). The match names every variant, so
    /// a new op states whether it has the dial.
    pub fn link_hookup_mm(&self) -> Option<f64> {
        match self {
            OperationConfig::DropCutter(c) => Some(c.link_hookup_mm()),
            OperationConfig::Waterline(c) => Some(c.link_hookup_mm()),
            OperationConfig::Scallop(c) => Some(c.link_hookup_mm()),
            OperationConfig::UnifiedFinish(c) => Some(c.link_hookup_mm()),
            OperationConfig::SteepShallow(c) => Some(c.link_hookup_mm()),
            OperationConfig::ProjectCurve(c) => Some(c.link_hookup_mm()),
            OperationConfig::Pencil(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_)
            | OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Bore(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::AlignmentPinDrill(_) => None,
        }
    }

    /// Feeds contract P17: the RADIAL stock to leave of a rough op (mm), or
    /// `None` when the op has no radial leave field. The deflection gate
    /// reads it as the limit of a rough pass (`tool_load::deflection`).
    ///
    /// Only `BoreConfig::finish_allowance` is a radial leave at P17: its
    /// doc says "Radial stock the rough helix leaves on the wall".
    /// `Adaptive3dConfig::stock_to_leave_axial` is axial by its own doc (the
    /// planner offsets in Z alone), so it is not one. Every `stock_to_leave`
    /// field is on a finish op ([`Self::stock_to_leave_dial`]); a finish pass
    /// has no leave after it, so those are not read here. The match names
    /// every variant, so a new rough op states whether it has a radial leave.
    #[must_use]
    pub fn radial_stock_to_leave_mm(&self) -> Option<f64> {
        match self {
            OperationConfig::Bore(c) => Some(c.finish_allowance),
            OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_)
            | OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::DropCutter(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::ProjectCurve(_)
            | OperationConfig::AlignmentPinDrill(_) => None,
        }
    }

    /// G-ROUGHGOUGE: the leave and the chord tolerance that set the model
    /// gouge limit under [`ModelGougeRule::Allowance`], or `None` for an op
    /// without that rule. The match names every variant, so a new op states
    /// its allowance.
    ///
    /// Both terms come from the config that the planner reads; neither is a
    /// typed number:
    ///
    /// - the leave: `Adaptive3dConfig::stock_to_leave_axial`, the one value
    ///   `compute::execute::adaptive3d_effective_stock_to_leave` gives the
    ///   planner (that function is private to `compute::execute`);
    /// - the tolerance:
    ///   [`crate::adaptive3d::Adaptive3dGeometry::chord_tolerance`] of
    ///   `tolerance` and `segment_merge_tolerance`. The emitter drapes each
    ///   cut to CL Z + leave and then simplifies it by RDP at this
    ///   tolerance (`adaptive3d::clearing::stamp_emitted_segment`), so a
    ///   chord may sit this far from a draped point, in Z and in XY.
    ///
    /// `segment_merge_tolerance` is the value the session gives the planner
    /// (`ExecutionContext::segment_merge_tolerance`). The limit is the CL Z
    /// plus the leave less the tolerance (`compute::model_gouge`).
    #[must_use]
    pub fn model_gouge_allowance(
        &self,
        segment_merge_tolerance: Option<f64>,
    ) -> Option<crate::compute::model_gouge::ModelGougeAllowance> {
        match self {
            OperationConfig::Adaptive3d(c) => {
                Some(crate::compute::model_gouge::ModelGougeAllowance {
                    leave_mm: c.stock_to_leave_axial,
                    tolerance_mm: crate::adaptive3d::Adaptive3dGeometry::chord_tolerance(
                        c.tolerance,
                        segment_merge_tolerance,
                    ),
                })
            }
            OperationConfig::Face(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Bore(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::DropCutter(_)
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
            | OperationConfig::AlignmentPinDrill(_) => None,
        }
    }

    /// The floor of the op (geometry selection P3.2, ruling D9): `Some` for
    /// Pocket, Profile, Zigzag, Adaptive 2D and Bore (P6.6), the
    /// `FloorOwner::OpFloor` ops. The match names every variant.
    pub fn floor(&self) -> Option<crate::compute::floor::Floor> {
        match self {
            OperationConfig::Pocket(c) => Some(c.floor.clone()),
            OperationConfig::Bore(c) => Some(c.floor.clone()),
            OperationConfig::Drill(c) => Some(c.floor.clone()),
            OperationConfig::Profile(c) => Some(c.floor.clone()),
            OperationConfig::Adaptive(c) => Some(c.floor.clone()),
            OperationConfig::Zigzag(c) => Some(c.floor.clone()),
            OperationConfig::Face(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Trace(_)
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
            | OperationConfig::AlignmentPinDrill(_) => None,
        }
    }

    /// The floor that the registry gives a new op of this kind
    /// (`OperationConfig::new_default`). `None` for an op that holds no
    /// floor. The add doors write the stock default on top of it
    /// ([`Self::floor_is_default`]).
    pub fn default_floor(&self) -> Option<crate::compute::floor::Floor> {
        Self::new_default(self.op_type()).floor()
    }

    /// True when the op holds a floor and that floor is still a floor that
    /// an add door writes, by value: the registry default
    /// ([`Self::default_floor`]) or the stock default for `stock`
    /// (`feeds::suggest::default_operation`, which every add door of the
    /// GUI, MCP and the CLI calls). Operator ruling Q2 (2026-10-22) and
    /// UX-7b compare with it.
    ///
    /// UX-7b (defect): Q2 compared with the registry default only, so it
    /// never fired on an op that an add door made (the Pocket stock
    /// default is `Top Z` 5 on a 32 mm stock, the registry default 3).
    /// A floor that the operator types equal to one of the two values
    /// reads as the default too: the config holds no other record.
    pub fn floor_is_default(&self, stock: &crate::feeds::suggest::StockContext) -> bool {
        let Some(floor) = self.floor() else {
            return false;
        };
        Some(&floor) == self.default_floor().as_ref()
            || Some(floor)
                == crate::feeds::suggest::default_operation(self.op_type(), stock).floor()
    }

    /// Write the floor of the op (geometry selection P3.3, the
    /// `SetToolpathFloor` door; P3.7, the GUI draft, which the panel writes
    /// back through `ReplaceToolpathConfig`). `false` for an op that holds
    /// no floor ([`Self::floor`] is `None`); nothing is written then.
    pub fn set_floor(&mut self, floor: crate::compute::floor::Floor) -> bool {
        let slot = match self {
            OperationConfig::Pocket(c) => &mut c.floor,
            OperationConfig::Bore(c) => &mut c.floor,
            OperationConfig::Drill(c) => &mut c.floor,
            OperationConfig::Profile(c) => &mut c.floor,
            OperationConfig::Adaptive(c) => &mut c.floor,
            OperationConfig::Zigzag(c) => &mut c.floor,
            OperationConfig::Face(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Trace(_)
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
            | OperationConfig::AlignmentPinDrill(_) => return false,
        };
        *slot = floor;
        true
    }

    /// The selection of the op: the items it cuts (geometry selection
    /// P2.3b, DESIGN 3.1). `None` for an op that cuts no drawing item. The
    /// match names every variant, so a new op states whether it holds a
    /// selection.
    pub fn selection(&self) -> Option<&crate::selection::Selection> {
        match self {
            OperationConfig::Pocket(c) => Some(&c.selection),
            OperationConfig::Profile(c) => Some(&c.selection),
            OperationConfig::Adaptive(c) => Some(&c.selection),
            OperationConfig::VCarve(c) => Some(&c.selection),
            OperationConfig::Inlay(c) => Some(&c.selection),
            OperationConfig::InlayPlug(c) => Some(&c.selection),
            OperationConfig::Zigzag(c) => Some(&c.selection),
            OperationConfig::Trace(c) => Some(&c.selection),
            OperationConfig::Drill(c) => Some(&c.selection),
            OperationConfig::Bore(c) => Some(&c.selection),
            OperationConfig::Chamfer(c) => Some(&c.selection),
            OperationConfig::ProjectCurve(c) => Some(&c.selection),
            OperationConfig::AlignmentPinDrill(c) => Some(&c.selection),
            OperationConfig::Face(c) => Some(&c.selection),
            OperationConfig::DropCutter(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_) => None,
        }
    }

    /// The writable selection of the op, `None` when the op holds none.
    /// Crate-private: only the session commands write a selection (the op
    /// change carries it; P2.6 adds the selection edit).
    pub(crate) fn selection_slot(&mut self) -> Option<&mut crate::selection::Selection> {
        match self {
            OperationConfig::Pocket(c) => Some(&mut c.selection),
            OperationConfig::Profile(c) => Some(&mut c.selection),
            OperationConfig::Adaptive(c) => Some(&mut c.selection),
            OperationConfig::VCarve(c) => Some(&mut c.selection),
            OperationConfig::Inlay(c) => Some(&mut c.selection),
            OperationConfig::InlayPlug(c) => Some(&mut c.selection),
            OperationConfig::Zigzag(c) => Some(&mut c.selection),
            OperationConfig::Trace(c) => Some(&mut c.selection),
            OperationConfig::Drill(c) => Some(&mut c.selection),
            OperationConfig::Bore(c) => Some(&mut c.selection),
            OperationConfig::Chamfer(c) => Some(&mut c.selection),
            OperationConfig::ProjectCurve(c) => Some(&mut c.selection),
            OperationConfig::AlignmentPinDrill(c) => Some(&mut c.selection),
            OperationConfig::Face(c) => Some(&mut c.selection),
            OperationConfig::DropCutter(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_) => None,
        }
    }

    /// The default selection of the op, `None` when the op holds no
    /// selection. It is the selection of a new op (the draft door,
    /// `ProjectSession::draft_toolpath`) and the value that
    /// `SelectionEdit::Reset` restores.
    ///
    /// W3h (operator ruling 2026-10-30): an op that cuts model geometry
    /// starts with nothing selected; it refuses until the operator picks.
    /// Face keeps the stock outline: it machines the stock top, not model
    /// geometry. Two values differ from it on purpose:
    ///
    /// - a file with no `selection` key loads `Selection::drawing()` (the
    ///   `serde(default)` of the config field): the files that omit the
    ///   key were written while the drawing rule was the default, so they
    ///   keep their rule;
    /// - the `Default` of each config struct keeps `Selection::drawing()`:
    ///   it is a test constructor, and no product door adds an op through
    ///   it (S11: one draft door).
    pub fn default_selection(&self) -> Option<crate::selection::Selection> {
        use crate::selection::Selection;
        match self {
            OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::VCarve(_)
            | OperationConfig::Inlay(_)
            | OperationConfig::InlayPlug(_)
            | OperationConfig::Zigzag(_)
            | OperationConfig::Trace(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Bore(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::ProjectCurve(_)
            // Decision D6: the stock pins are the holes of a Pin Drill. A
            // drawing default would drill every circle of the drawing.
            | OperationConfig::AlignmentPinDrill(_) => Some(Selection::empty()),
            // Decision D5: Face faces the stock outline of the setup.
            OperationConfig::Face(_) => Some(Selection::stock()),
            OperationConfig::DropCutter(_)
            | OperationConfig::Adaptive3d(_)
            | OperationConfig::Waterline(_)
            | OperationConfig::Pencil(_)
            | OperationConfig::Scallop(_)
            | OperationConfig::UnifiedFinish(_)
            | OperationConfig::SteepShallow(_)
            | OperationConfig::RampFinish(_)
            | OperationConfig::SpiralFinish(_)
            | OperationConfig::RadialFinish(_)
            | OperationConfig::HorizontalFinish(_) => None,
        }
    }

    pub fn spec(&self) -> OperationSpec {
        self.op_type().spec()
    }

    pub fn label(&self) -> &'static str {
        self.spec().label
    }

    pub fn family(&self) -> OperationFamily {
        self.spec().family
    }

    pub fn geometry_requirement(&self) -> GeometryRequirement {
        self.spec().geometry
    }

    pub fn default_auto_regen(&self) -> bool {
        self.spec().default_auto_regen
    }

    pub fn feeds_style(&self) -> (FeedsOperationFamily, PassRole) {
        let spec = self.spec();
        (spec.feeds_family, spec.feeds_pass_role)
    }

    pub fn is_3d(&self) -> bool {
        self.family() == OperationFamily::ThreeD
    }

    /// True when the op can run with no model ([`OperationType::is_stock_based`]).
    pub fn is_stock_based(&self) -> bool {
        self.op_type().is_stock_based()
    }

    pub fn needs_both(&self) -> bool {
        self.geometry_requirement() == GeometryRequirement::ItemsAndMesh
    }

    /// The cut feed, or `None` when it is not set (S11).
    pub fn feed_rate(&self) -> Option<f64> {
        self.as_params().feed_rate()
    }

    pub fn set_feed_rate(&mut self, value: f64) {
        self.as_params_mut().set_feed_rate(value);
    }

    /// Returns the plunge rate.
    /// Drill ops are purely vertical -- feed_rate IS the plunge rate.
    pub fn plunge_rate(&self) -> Option<f64> {
        self.as_params().plunge_rate()
    }

    /// S11: the depth parameters of this op that no rule gives and that
    /// are not set, in schema order. Empty when every depth is set. The
    /// floor of a floor op is not here: the heights door refuses it
    /// (`FloorRefusal::Unset`).
    pub fn unset_depths(&self) -> Vec<&'static str> {
        let unset = |value: Option<f64>, name: &'static str| value.is_none().then_some(name);
        match self {
            OperationConfig::Trace(c) => unset(c.depth, "depth").into_iter().collect(),
            OperationConfig::VCarve(c) => unset(c.max_depth, "max_depth").into_iter().collect(),
            OperationConfig::Inlay(c) => {
                unset(c.pocket_depth, "pocket_depth").into_iter().collect()
            }
            OperationConfig::InlayPlug(c) => {
                unset(c.pocket_depth, "pocket_depth").into_iter().collect()
            }
            OperationConfig::ProjectCurve(c) => unset(c.depth, "depth").into_iter().collect(),
            OperationConfig::Face(_)
            | OperationConfig::Drill(_)
            | OperationConfig::Bore(_)
            | OperationConfig::AlignmentPinDrill(_)
            | OperationConfig::Chamfer(_)
            | OperationConfig::Pocket(_)
            | OperationConfig::Profile(_)
            | OperationConfig::Adaptive(_)
            | OperationConfig::Zigzag(_)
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
            | OperationConfig::HorizontalFinish(_) => Vec::new(),
        }
    }

    /// S11: the feeds parameters of this op that are not set
    /// (`feed_rate`, `plunge_rate`, `spindle_rpm`), in that order. A
    /// drilling op reads its plunge from `feed_rate`, so it names that
    /// field once.
    pub fn unset_feeds(&self) -> Vec<&'static str> {
        let params = self.as_params();
        let mut fields = Vec::new();
        if params.feed_rate().is_none() {
            fields.push("feed_rate");
        }
        if params.plunge_rate().is_none() && !fields.contains(&params.plunge_field()) {
            fields.push(params.plunge_field());
        }
        if params.spindle_rpm().is_none() {
            fields.push("spindle_rpm");
        }
        fields
    }

    /// P10 (ruling D8): the tool-derived geometry fields of this op that
    /// are not set (`geometry_default::read_fields`). A field the op does
    /// not read with its other settings (a Simple drill `peck_depth`) is
    /// not named.
    pub fn unset_geometry(&self) -> Vec<&'static str> {
        crate::compute::geometry_default::unset_geometry(self)
    }

    /// S11: every field of this op that is not set, in the order generation
    /// refuses them: `floor` (an unset floor), the depths, the tool-derived
    /// geometry (P10), the feeds. The MCP replies list it as `unset`.
    pub fn unset_fields(&self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        if self.floor().is_some_and(|floor| floor.is_unset()) {
            fields.push("floor");
        }
        fields.extend(self.unset_depths());
        fields.extend(self.unset_geometry());
        fields.extend(self.unset_feeds());
        fields
    }

    /// S11 and ruling D12: why this op with `tool` stops for a value that
    /// is not set, or `None`. A depth comes first, then a tool-derived
    /// geometry value (P10), then a required tool
    /// fact ([`crate::compute::not_set::tool_facts_not_set`]), then the
    /// feeds. Generation, the session door and the diagnostics call it.
    pub fn not_set_for_tool(
        &self,
        tool: &crate::compute::tool_config::ToolConfig,
    ) -> Option<crate::compute::not_set::NotSet> {
        use crate::compute::not_set::{NotSetKind, tool_facts_not_set};
        let not_set = self.not_set();
        if let Some(depth) = not_set
            .as_ref()
            .filter(|not_set| matches!(not_set.kind, NotSetKind::Depth | NotSetKind::Geometry))
        {
            return Some(depth.clone());
        }
        tool_facts_not_set(self.op_type().label(), tool).or(not_set)
    }

    /// S11: why this op refuses to generate for a value that is not set,
    /// or `None`. A depth comes first, then the feeds. It reads no tool;
    /// [`Self::not_set_for_tool`] adds the required tool facts (D12).
    pub fn not_set(&self) -> Option<crate::compute::not_set::NotSet> {
        use crate::compute::not_set::{NotSet, NotSetKind};
        let op = self.op_type().label();
        let depths = self.unset_depths();
        if !depths.is_empty() {
            return Some(NotSet {
                op,
                kind: NotSetKind::Depth,
                fields: depths,
                tool: None,
            });
        }
        let geometry = self.unset_geometry();
        if !geometry.is_empty() {
            return Some(NotSet {
                op,
                kind: NotSetKind::Geometry,
                fields: geometry,
                tool: None,
            });
        }
        let feeds = self.unset_feeds();
        (!feeds.is_empty()).then_some(NotSet {
            op,
            kind: NotSetKind::Feeds,
            fields: feeds,
            tool: None,
        })
    }

    /// S11: the feeds the generators read, or the [`NotSet`] refusal
    /// when one of them is not set.
    ///
    /// # Errors
    ///
    /// A [`NotSet`] of kind `Feeds` that names each unset field.
    ///
    /// [`NotSet`]: crate::compute::not_set::NotSet
    pub fn cut_feeds(
        &self,
    ) -> Result<crate::compute::not_set::CutFeeds, crate::compute::not_set::NotSet> {
        use crate::compute::not_set::{CutFeeds, NotSet, NotSetKind};
        let params = self.as_params();
        match (
            params.feed_rate(),
            params.plunge_rate(),
            params.spindle_rpm(),
        ) {
            (Some(feed_rate), Some(plunge_rate), Some(spindle_rpm)) => Ok(CutFeeds {
                feed_rate,
                plunge_rate,
                spindle_rpm,
            }),
            _ => Err(NotSet {
                op: self.op_type().label(),
                kind: NotSetKind::Feeds,
                fields: self.unset_feeds(),
                tool: None,
            }),
        }
    }

    pub fn set_plunge_rate(&mut self, value: f64) {
        self.as_params_mut().set_plunge_rate(value);
    }

    /// The helix and ramp entry feed through material; see
    /// [`OperationParams::ramp_feed_rate`].
    pub fn ramp_feed_rate(&self) -> Option<f64> {
        self.as_params().ramp_feed_rate()
    }

    /// The feed a helix or ramp entry runs at: the ramp feed, held at or
    /// below the cut feed (G-RAMPCLAMP). `None` uses the plunge feed.
    ///
    /// Suggest writes a ramp feed at or below the feed it ships, but an
    /// operator can lower the feed afterwards; the entry follows it down.
    /// The clamp sits here, where the operation's feed is in scope, not in
    /// the entry emitter, whose `feed_rate` is the dressup caller's feed
    /// (G10 F3).
    pub fn entry_feed_rate(&self) -> Option<f64> {
        let feed = self.feed_rate();
        self.ramp_feed_rate()
            .map(|r| feed.map_or(r, |feed| r.min(feed)))
    }

    pub fn stepover(&self) -> Option<f64> {
        self.as_params().stepover()
    }

    /// Write the stepover. Returns `false` when this operation carries no
    /// stepover field and nothing was written (N5).
    pub fn set_stepover(&mut self, value: f64) -> bool {
        self.as_params_mut().set_stepover(value)
    }

    pub fn depth_per_pass(&self) -> Option<f64> {
        self.as_params().depth_per_pass()
    }

    /// True when the feeds role of this op holds a depth-per-pass field
    /// (set or not). P33: a Project Curve answers `false`; its depth per
    /// pass is an optional key that the serde arm of the setter writes.
    pub fn has_depth_per_pass(&self) -> bool {
        self.as_params().has_depth_per_pass()
    }

    pub fn total_depth(&self) -> Option<f64> {
        self.as_params().total_depth()
    }

    /// Write the depth per pass. Returns `false` when this operation
    /// carries no such field and nothing was written (N5).
    pub fn set_depth_per_pass(&mut self, value: f64) -> bool {
        self.as_params_mut().set_depth_per_pass(value)
    }

    pub fn scallop_height(&self) -> Option<f64> {
        self.as_params().scallop_height()
    }

    pub fn set_scallop_height(&mut self, value: f64) {
        self.as_params_mut().set_scallop_height(value);
    }

    pub fn depth_semantics(&self) -> DepthSemantics {
        self.as_params().depth_semantics()
    }

    /// Per-toolpath spindle override. `None` means "use the project default".
    /// Resolve through [`effective_spindle_rpm`] to apply the fallback.
    pub fn spindle_rpm(&self) -> Option<u32> {
        self.as_params().spindle_rpm()
    }

    pub fn set_spindle_rpm(&mut self, rpm: Option<u32>) {
        self.as_params_mut().set_spindle_rpm(rpm);
    }

    /// The depth (mm) of the auto Bottom Z below the depth base, on a tool
    /// of shape `tool`. `0.0` is "no depth": the op states none, or the tool
    /// gives none (no tool, or a Chamfer on a tool that is not a V-bit,
    /// which generation refuses).
    pub fn default_depth_for_heights(&self, tool: Option<crate::feeds::ToolGeometryHint>) -> f64 {
        match self.depth_semantics() {
            DepthSemantics::OfTool(rule) => tool.and_then(|hint| rule.mm(hint).ok()).unwrap_or(0.0),
            DepthSemantics::Explicit(value) | DepthSemantics::DerivedStockTop(value) => value.abs(),
            DepthSemantics::None | DepthSemantics::Resolved | DepthSemantics::Unset => 0.0,
        }
    }

    /// Operation params serialized as a plain object, with optional fields
    /// explicitly present as JSON null instead of omitted by
    /// `skip_serializing_if = "Option::is_none"`.
    ///
    /// A list field ([`ParamKind::List`]) that serde skips when it is empty reads
    /// back as `[]`, not `null`. `null` is not a value of a list, so an
    /// agent that sent the read value back got a refusal. A flag that serde
    /// skips at `false` reads back as `false`.
    pub fn params_value_including_nulls(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}));
        let mut params = value
            .get_mut("params")
            .and_then(|v| v.as_object_mut())
            .cloned()
            .unwrap_or_default();
        for def in param_defs_for_type(self.op_type()) {
            // A flag that the file leaves out is off: an op flag is left out
            // only at `false` (`skip_serializing_if = "std::ops::Not::not"`,
            // Pocket `cut_past_open_sides`), and no op param is an
            // `Option<bool>`.
            let absent = match def.kind {
                ParamKind::List => serde_json::Value::Array(Vec::new()),
                ParamKind::Bool => serde_json::Value::Bool(false),
                ParamKind::Real | ParamKind::Integer | ParamKind::Enum | ParamKind::Id => {
                    serde_json::Value::Null
                }
            };
            params.entry(def.name.to_owned()).or_insert(absent);
        }
        serde_json::Value::Object(params)
    }

    /// Schema hints keyed by param name for this operation kind.
    pub fn param_schema_hints(&self) -> std::collections::BTreeMap<String, ParamHint> {
        let defaults = Self::new_default(self.op_type()).params_value_including_nulls();
        let default_map = defaults.as_object();
        param_defs_for_type(self.op_type())
            .iter()
            .map(|def| {
                let default = default_map
                    .and_then(|m| m.get(def.name))
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                (
                    def.name.to_owned(),
                    ParamHint {
                        type_name: def.type_name.to_owned(),
                        required: !def.optional,
                        optional: def.optional,
                        default,
                    },
                )
            })
            .collect()
    }

    /// Return the schema type string for one settable parameter, if known.
    ///
    /// An alias resolves to the def it names (CMP-08).
    pub fn param_type_name(&self, param: &str) -> Option<&'static str> {
        param_def_for_type(self.op_type(), param).map(|def| def.type_name)
    }

    /// Return the kind of one settable parameter, if known (F023).
    pub fn param_kind(&self, param: &str) -> Option<ParamKind> {
        param_def_for_type(self.op_type(), param).map(|def| def.kind)
    }

    /// Return the declared numeric domain for one settable parameter, if
    /// the registry declares one. See [`ParamRange`] for what "declares
    /// one" is worth — most params carry `None`, which means **no domain
    /// has been stated**, not "any float is fine".
    pub fn param_range(&self, param: &str) -> Option<ParamRange> {
        Self::param_range_for_type(self.op_type(), param)
    }

    /// Type-level sibling of [`Self::param_range`], for callers holding an
    /// [`OperationType`] rather than a config.
    pub fn param_range_for_type(op_type: OperationType, param: &str) -> Option<ParamRange> {
        param_def_for_type(op_type, param).and_then(|def| def.range)
    }

    /// Schema-backed settable param names for this operation.
    pub fn param_names(&self) -> Vec<&'static str> {
        Self::param_names_for_type(self.op_type())
    }

    /// Schema-backed settable param names for an operation type.
    ///
    /// Every def's own name. The refusal message of `set_toolpath_param`
    /// prints this list. A def has one name only (D3 deleted the alias
    /// field), so the setter accepts exactly this list.
    pub fn param_names_for_type(op_type: OperationType) -> Vec<&'static str> {
        param_defs_for_type(op_type)
            .iter()
            .map(|def| def.name)
            .collect()
    }

    /// The names `set_toolpath_param` accepts that are not operation
    /// parameters. The same for every operation — see
    /// [`crate::compute::catalog::TOOLPATH_PARAM_DEFS`].
    pub fn toolpath_param_names() -> Vec<&'static str> {
        TOOLPATH_PARAM_DEFS.iter().map(|def| def.name).collect()
    }

    /// Full operation schema for clients that need to discover params
    /// before a toolpath exists.
    pub fn schema_for_type(op_type: OperationType) -> OperationSchema {
        let defaults = Self::new_default(op_type).params_value_including_nulls();
        let default_map = defaults.as_object();
        let params = param_defs_for_type(op_type)
            .iter()
            .map(|def| OperationParamSchema {
                name: def.name.to_owned(),
                type_name: def.type_name.to_owned(),
                optional: def.optional,
                default: default_map
                    .and_then(|m| m.get(def.name))
                    .cloned()
                    .unwrap_or(serde_json::Value::Null),
                range: def.range.map(ParamRange::to_json),
                description: def.help.map(str::to_owned),
            })
            .collect();
        OperationSchema {
            operation_type: op_type.kind_str().to_owned(),
            label: op_type.label().to_owned(),
            params,
            toolpath_params: TOOLPATH_PARAM_DEFS
                .iter()
                .map(|def| OperationParamSchema {
                    name: def.name.to_owned(),
                    type_name: def.type_name.to_owned(),
                    optional: def.optional,
                    default: serde_json::Value::Null,
                    range: def.range.map(ParamRange::to_json),
                    description: def.help.map(str::to_owned),
                })
                .collect(),
            tool_constraints: tool_constraints_for_type(op_type),
            // P3.3: the floor is driver-set, so `params` leaves it out.
            floor: Self::new_default(op_type).floor().map(|floor| {
                crate::compute::floor::floor_schema_json(&floor, op_type.capabilities().item_use)
            }),
        }
    }
}

/// The def one settable NAME resolves to: the def with that name.
fn param_def_for_type(op_type: OperationType, param: &str) -> Option<&'static ParamDef> {
    param_defs_for_type(op_type)
        .iter()
        .find(|def| def.name == param)
}

fn param_defs_for_type(op_type: OperationType) -> &'static [ParamDef] {
    op_type.registry_entry().params.defs
}

fn tool_constraints_for_type(op_type: OperationType) -> ToolConstraints {
    op_type.registry_entry().tool_constraints.to_schema()
}

impl OperationConfig {
    /// Pre-compute Z levels for depth stepping (top -> bottom).
    ///
    /// Every variant is named — no wildcard arm. An operation that does not
    /// step down uniformly says so in the last arm, which is a recorded
    /// decision and not a fallback: a new 2.5D operation fails to compile
    /// until it decides, instead of silently generating at one Z level.
    ///
    /// P3.2: Pocket, Profile, Zigzag and Adaptive 2D step from
    /// `heights.top_z` to `heights.bottom_z`, which IS their resolved
    /// [`crate::compute::floor::Floor`] (`ops::depth::floor_ladder`). Every
    /// other arm steps from `heights.top_z` to its own depth below
    /// `heights.depth_base_z` (UX-1b: under a face pick on Face or Trace
    /// the top is the stock top and the base is the face top; else the two
    /// are equal, as before).
    pub fn cutting_levels(&self, heights: &ResolvedHeights) -> Vec<f64> {
        use crate::ops::depth::{DepthStepping, floor_ladder};
        let top_z = heights.top_z;
        let base_z = heights.depth_base_z;
        // The uniform steppers had byte-identical arms. One closure now
        // holds the construction; the arms hold only the two fields.
        let uniform = |depth: f64, step: f64| {
            DepthStepping::new(top_z, base_z - depth.abs(), step).all_levels()
        };
        let floor = heights.bottom_z;
        // S11 and P10: an unset depth or an unset depth per pass gives no
        // level (the prologue refuses it first, `OperationError::NotSet`).
        match self {
            Self::Pocket(cfg) => cfg.depth_per_pass.map_or_else(Vec::new, |step| {
                floor_ladder(top_z, floor, step, cfg.finishing_passes)
            }),
            Self::Profile(cfg) => cfg.depth_per_pass.map_or_else(Vec::new, |step| {
                floor_ladder(top_z, floor, step, cfg.finishing_passes)
            }),
            Self::Adaptive(cfg) => cfg
                .depth_per_pass
                .map_or_else(Vec::new, |step| floor_ladder(top_z, floor, step, 0)),
            Self::Zigzag(cfg) => cfg
                .depth_per_pass
                .map_or_else(Vec::new, |step| floor_ladder(top_z, floor, step, 0)),
            Self::Trace(cfg) => match (cfg.depth, cfg.depth_per_pass) {
                (Some(depth), Some(step)) => uniform(depth, step),
                (None, _) | (_, None) => Vec::new(),
            },
            // The plug kernel walks the same `z_ladder` arm over the same
            // total (`ops::inlay::inlay_plug_toolpath_with_cancel`).
            Self::InlayPlug(cfg) => match (cfg.total_cut_depth(), cfg.depth_per_pass) {
                (Some(depth), Some(step)) => uniform(depth, step),
                (None, _) | (_, None) => Vec::new(),
            },
            // The one Face ladder (W3.3): the kernel and the Layered Face
            // read the same function.
            Self::Face(cfg) => cfg.depth_per_pass.map_or_else(Vec::new, |step| {
                crate::ops::face::face_levels(top_z, base_z, cfg.depth, step)
            }),
            // No standard depth stepping. The 3D ops drive their own Z
            // ladder from the surface; VCarve, Chamfer and Inlay derive Z
            // from the cutter geometry; the two drilling ops are Z-only;
            // the Bore helix sets its own Z step (its pitch, P6.6).
            Self::VCarve(_)
            | Self::Inlay(_)
            | Self::Drill(_)
            | Self::Bore(_)
            | Self::Chamfer(_)
            | Self::DropCutter(_)
            | Self::Adaptive3d(_)
            | Self::Waterline(_)
            | Self::Pencil(_)
            | Self::Scallop(_)
            | Self::UnifiedFinish(_)
            | Self::SteepShallow(_)
            | Self::RampFinish(_)
            | Self::SpiralFinish(_)
            | Self::RadialFinish(_)
            | Self::HorizontalFinish(_)
            | Self::ProjectCurve(_)
            | Self::AlignmentPinDrill(_) => vec![],
        }
    }
}

/// Resolve the spindle RPM for an operation, falling back to the project
/// default (`gcode::PostConfig.spindle_speed`)
/// when the operation has no override.
///
/// This is the single source of truth for "what RPM should this toolpath
/// run at"; consumers that emit G-code, drive the simulator, or compute
/// chip load must call this rather than reading `post.spindle_speed`
/// directly so that per-toolpath overrides are honored. Callers pass the
/// project-level default RPM as a plain `u32` so this helper does not need
/// to know about the multiple `PostConfig` types in the workspace.
pub fn effective_spindle_rpm(op: &OperationConfig, project_default_rpm: u32) -> u32 {
    op.spindle_rpm().unwrap_or(project_default_rpm)
}

pub fn feed_optimization_unavailable_reason(
    operation: &OperationConfig,
    stock_source: StockSource,
) -> Option<&'static str> {
    if stock_source == StockSource::FromRemainingStock {
        return Some(
            "Phase 1 feed optimization only supports fresh stock, not remaining-stock workflows.",
        );
    }
    if operation.is_3d() {
        return Some(
            "Phase 1 feed optimization only supports operations that start from flat stock, not mesh-derived surfaces.",
        );
    }
    None
}

#[cfg(test)]
mod tests;
