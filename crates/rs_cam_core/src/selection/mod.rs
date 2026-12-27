//! Geometry selection: the items of a model and the selection of an op.
//!
//! An item is a loop, an open path, a point, a circle or a flat face. The
//! import doors fill `LoadedModel::items`; the stock source runs per setup
//! (P2.1); the flat regions of a mesh are faces too (P4.7,
//! `flat_regions`). A [`Selection`] holds rules and picks; [`resolve`](fn@resolve)
//! matches it against the items, [`ResolvedSelection::to_setup_frame`]
//! moves the items into the setup frame, and [`view`](fn@view) gives the items an
//! op cuts or a [`SelectionRefusal`] (P2.2). [`fit_holes`] then leaves out a
//! drill circle that is not of the tool size (P6.5). [`op_items`](fn@op_items)
//! is THE item pipeline of an op (H1): every reader calls it. A Pocket with Extend to
//! stock closes each open path by the stock edge in `view` (P6.4,
//! [`extend_to_stock`]).

pub mod drawing_edit;
pub mod extend;
pub mod flat_regions;
pub mod hole_fit;
pub mod item;
pub mod join;
pub mod key;
pub mod near;
pub mod op_items;
pub mod outline;
pub mod refusal;
pub mod resolve;
pub mod rule;
pub mod stock;
pub mod view;

#[cfg(test)]
mod tests;

pub use drawing_edit::{
    DrawingEdit, DrawingLedger, EditEffect, EditLost, EditOutcome, OpenShape, apply_drawing_edits,
    open_shapes,
};
pub use extend::{CannotExtend, ExtendedEnds, PathSide, StockXy, extend_ends, extend_to_stock};
pub use flat_regions::{FLAT_REGION_Z_BAND_MM, flat_region_items};
pub use hole_fit::{HoleFit, HoleFitRule, fit_holes, hole_fit};
pub use item::{
    EdgeForm, EdgeMaterial, FaceItem, HoleDepth, Item, ItemCounts, ItemError, ItemKind, ItemSet,
    ModelEdge, ModelHole, PartOutline, Shape, SourceRef, coaxial_circles,
};
pub use key::{CAD_ROUNDING_MM, KEY_MATCH_EPS_MM, MatchKey};
pub use near::{PickLine, items_near, polyline_distance};
pub use op_items::{
    OpItemsOutcome, OpMesh, OpTool, edge_clear_bevel, fit_size, needs_edge_clear, needs_mesh,
    op_items, open_sides_radius, stock_growth,
};
pub use outline::{PART_OUTLINE_LABEL, part_outline_item, part_outline_ring};
pub use refusal::{
    EdgeRefusal, ItemRef, NO_OPEN_SIDE_TEXT, NoteCause, PART_FREE_TEXT, RefusalCause,
    SelectionNote, SelectionRefusal, kind_not_cut_reason, kind_noun,
};
pub(crate) use refusal::{cut_in_part_text, outside_boundary_text};
pub use resolve::{
    ExcludedItem, LostPick, MatchedBy, MeshFaces, ModelFrame, ResolveScope, ResolvedItem,
    ResolvedSelection, SelectionFrame, SetupFrame, face_in_setup_frame, item_z_in_setup_frame,
    resolve,
};
pub use rule::{
    DiameterRange, FaceFilter, FacesByFacing, Facing, Filter, KindFilter, Rule, Selection,
    SelectionEdit, ZRange,
};
pub use stock::stock_items;
pub use view::{
    Curves, DownFaces, EdgeLine, Edges, Hole, Holes, ItemRole, OpItems, Regions,
    drop_part_free_note, view, view_boundary,
};
