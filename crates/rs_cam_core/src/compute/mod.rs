//! Compute configuration, execution helpers, simulation, and collision checking.
//!
//! This module contains the shared config types (Phase 1), execution helpers
//! (Phase 2), and simulation/collision logic (Phase 3) extracted from
//! `rs_cam_viz` so they can be used by both the GUI and CLI.

pub mod alignment_pins;
pub mod annotate;
pub mod catalog;
pub mod collision_check;
pub mod config;
pub mod cutter;
pub mod domain;
pub mod edge_clear;
pub mod execute;
pub mod feasibility;
#[cfg(feature = "test-support")]
pub mod fixture_values;
pub mod floor;
pub mod generated_empty;
pub mod geometry_default;
pub mod model_gouge;
pub mod not_set;
pub mod obstacle;
pub mod open_sides;
pub mod operation_configs;
pub mod plan_carve;
pub mod shoe;
pub mod sim_prefix;
pub mod simulate;
pub mod source_stock;
pub mod spans;
pub mod stats;
pub mod stock_carry;
pub mod stock_change;
pub mod stock_change_apply;
pub mod stock_config;
pub mod stock_domain;
pub mod stock_retention;
pub mod tool_config;
mod tool_fact;
pub mod toolpath_stats;
pub mod transform;
pub mod validate;

// ── Phase 1: Config type re-exports ──

pub use catalog::{
    DepthSemantics, GeometryRequirement, OperationConfig, OperationFamily, OperationParams,
    OperationSpec, OperationType, UiOperationFamily, UiProcessRole,
    feed_optimization_unavailable_reason,
};

pub use config::{
    AwaitingPriorStock, BoundaryConfig, BoundaryContainment, BoundarySource, ComputeStatus,
    DressupConfig, DressupEntryStyle, HeightContext, HeightMode, HeightReference, HeightsConfig,
    ReferenceOffset, ResolvedHeights, StockSource, ToolpathId,
};

pub use tool_config::{
    BitCutDirection, NonCentreCuttingGeometry, NonCentreCuttingRefusal, ToolConfig, ToolId,
    ToolMaterial, ToolType,
};

pub use stock_config::{ModelKind, ModelUnits, StockConfig};

pub use transform::{FaceUp, SetupTransformInfo, ZRotation};

// ── Phase 2: Execution helper re-exports ──

pub use cutter::build_cutter;
pub use execute::{GeneratedToolpath, OperationError};
pub use generated_empty::{
    EmptyGenerationInputs, EmptyGenerationVerdict, GeneratedEmptyRefusal, LegitimateEmptyReason,
};
pub use spans::{operation_spans, spans_from_adaptive3d_annotations};
pub use stats::{
    compute_retract_trips, compute_stats, compute_stats_with_spans, stats_with_findings,
};
