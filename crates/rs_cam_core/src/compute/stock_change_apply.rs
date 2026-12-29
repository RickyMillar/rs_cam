//! S3 (`planning/stock_additions_2026-10-09/PLAN.md`): apply a setup's stock
//! changes to the simulated stock.
//!
//! The simulation calls [`apply_group_stock_changes`] once per group, after
//! the S0 carry and before the group's first toolpath. For each enabled
//! change, in order:
//!
//! 1. The geometry goes into the SETUP frame: the outlines like a 2D drawing
//!    (`SetupTransformInfo::apply_to_drawing_polygons`), the mesh like the
//!    model mesh of a toolpath (`SetupTransformInfo::apply_to_mesh`). An
//!    identity group has no transform: its frame is the world frame.
//! 2. A cell scan (`dexel_stock::stock_edit`) makes the column edits on the
//!    group stock. The outline fill reads the group stock as it is after
//!    the changes before it. A node on an outline edge is in for an `Add`
//!    and follows the half-open rule for a `Remove` (row 51, `OutlineEdge`).
//! 3. The edits go to the group stock: `Add` unions them as the change's
//!    material (a slot from `MaterialSlotTable::slot_for`), `Remove`
//!    subtracts them from every material.
//!
//! The scrub stock of a checkpoint comes from the group stock
//! (`SimCheckpointMesh::scrub_stock`, item A), so it holds the changes too.
//!
//! The result records the volume that each change added and removed
//! ([`StockChangeVolume`]), measured on the group stock.

use serde::{Deserialize, Serialize};

use crate::compute::simulate::{SimGroupEntry, SimulationError};
use crate::compute::stock_change::{
    ResolvedStockChange, StockChangeOp, StockChangeSource, StockGeometry, is_closed_outline,
};
use crate::dexel_stock::TriDexelStock;
use crate::dexel_stock::stock_edit::{
    ColumnEdit, ColumnEditOp, MESH_ODD_CELL_SHARE_LIMIT, OutlineEdge, apply_column_edits,
    mesh_cast_edits, outline_extrude_edits, outline_fill_edits,
};
use crate::ids::StockChangeId;
use crate::polygon::Polygon2;
use crate::stock::material_slot::MaterialSlot;

/// The volume one stock change added to and removed from its group stock.
///
/// The volume is the change in material length of each edited column times
/// the cell area: the measure the stamp kernels use for removed volume. An
/// `Add` that overlaps material adds only the empty part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StockChangeVolume {
    /// The `SetupData::id` of the setup that owns the change.
    pub setup_id: crate::ids::SetupId,
    /// The change id, unique within the setup.
    pub change_id: StockChangeId,
    /// The change name, for a surface to print.
    pub name: String,
    /// Add or remove.
    pub op: StockChangeOp,
    /// The material slot that an `Add` wrote. `None` for a `Remove`.
    pub material_slot: Option<MaterialSlot>,
    /// The volume added, in mm³.
    pub added_mm3: f64,
    /// The volume removed, in mm³.
    pub removed_mm3: f64,
}

impl StockChangeVolume {
    /// The volume added, in ml (1 ml = 1000 mm³).
    #[must_use]
    pub fn added_ml(&self) -> f64 {
        self.added_mm3 / 1000.0
    }

    /// The volume removed, in ml (1 ml = 1000 mm³).
    #[must_use]
    pub fn removed_ml(&self) -> f64 {
        self.removed_mm3 / 1000.0
    }

    /// The net volume, in ml: added minus removed.
    #[must_use]
    pub fn net_ml(&self) -> f64 {
        self.added_ml() - self.removed_ml()
    }

    /// The volume text every surface prints: the net volume with its sign,
    /// to 0.01 ml, for example `+12.35 ml` or `-3.20 ml`.
    ///
    /// The one formatter. The GUI row, the MCP reply and the CLI line read
    /// it, so the three surfaces print the same text for the same run.
    #[must_use]
    pub fn volume_label(&self) -> String {
        format!("{:+.2} ml", self.net_ml())
    }
}

/// The refusal for one change, with the change named.
fn refuse(resolved: &ResolvedStockChange, reason: String) -> SimulationError {
    SimulationError::StockChangeRefused {
        setup_id: resolved.setup_id,
        change_id: resolved.change.id,
        change_name: resolved.change.name.clone(),
        reason,
    }
}

/// The closed outlines of every source, in the setup frame, as one union.
fn setup_outlines(
    resolved: &ResolvedStockChange,
    group: &SimGroupEntry,
) -> Result<Vec<Polygon2>, SimulationError> {
    let mut closed: Vec<Polygon2> = Vec::new();
    for source in &resolved.sources {
        match source {
            StockChangeSource::Outlines(polygons) => {
                closed.extend(polygons.iter().filter(|p| is_closed_outline(p)).cloned());
            }
            StockChangeSource::Missing(model_id) => {
                return Err(missing(resolved, model_id.raw()));
            }
            StockChangeSource::Mesh(_) => {
                return Err(refuse(
                    resolved,
                    "an outline geometry received a mesh source".to_owned(),
                ));
            }
        }
    }
    let closed = match &group.local_to_global {
        Some(info) => info.apply_to_drawing_polygons(&closed),
        None => closed,
    };
    let union = Polygon2::union_all(&closed);
    if union.is_empty() {
        return Err(refuse(
            resolved,
            "the outline models hold no closed outline with an area".to_owned(),
        ));
    }
    Ok(union)
}

fn missing(resolved: &ResolvedStockChange, model_id: usize) -> SimulationError {
    refuse(
        resolved,
        format!(
            "model id {model_id} is missing, or it holds no geometry of the kind the {} needs",
            resolved.change.geometry.kind_label()
        ),
    )
}

/// The column edits of one change on the group stock, in the setup frame.
fn change_edits(
    resolved: &ResolvedStockChange,
    group: &SimGroupEntry,
    stock: &TriDexelStock,
) -> Result<Vec<ColumnEdit>, SimulationError> {
    let grid = &stock.z_grid;
    match &resolved.change.geometry {
        StockGeometry::OutlineFill { level_z, .. } => {
            if resolved.change.op == StockChangeOp::Remove {
                return Err(refuse(
                    resolved,
                    "a remove cannot use an outline fill: a fill describes empty space and \
                     holds no material to remove; use an outline extrude or a model"
                        .to_owned(),
                ));
            }
            let outlines = setup_outlines(resolved, group)?;
            Ok(outline_fill_edits(
                grid,
                &outlines,
                *level_z as f32,
                stock.stock_bbox.min.z as f32,
            ))
        }
        StockGeometry::OutlineExtrude {
            z_bottom, z_top, ..
        } => {
            let edge = match resolved.change.op {
                StockChangeOp::Add => OutlineEdge::Taken,
                StockChangeOp::Remove => OutlineEdge::HalfOpen,
            };
            let outlines = setup_outlines(resolved, group)?;
            Ok(outline_extrude_edits(
                grid,
                &outlines,
                *z_bottom as f32,
                *z_top as f32,
                edge,
            ))
        }
        StockGeometry::Model { model_id } => {
            let mesh = match resolved.sources.first() {
                Some(StockChangeSource::Mesh(mesh)) => mesh,
                Some(StockChangeSource::Missing(id)) => return Err(missing(resolved, id.raw())),
                _ => return Err(missing(resolved, model_id.raw())),
            };
            let local;
            let mesh_in_setup = match &group.local_to_global {
                Some(info) => {
                    local = info.apply_to_mesh(mesh);
                    &local
                }
                None => mesh.as_ref(),
            };
            let cast = mesh_cast_edits(grid, mesh_in_setup);
            if cast.is_open() {
                return Err(refuse(
                    resolved,
                    format!(
                        "model id {} is not a closed mesh: {} of the {} columns that \
                         cross it cross it an odd number of times ({:.1} %, the limit is \
                         {:.1} %)",
                        model_id.raw(),
                        cast.odd_cells,
                        cast.hit_cells,
                        cast.odd_share() * 100.0,
                        MESH_ODD_CELL_SHARE_LIMIT * 100.0
                    ),
                ));
            }
            Ok(cast.edits)
        }
    }
}

/// Apply the group's stock changes, in order, to the group stock.
///
/// A group with no stock change does not touch the stock.
///
/// # Errors
/// [`SimulationError::StockChangeRefused`] for the first change that cannot
/// apply: a missing model, an outline set with no area, a mesh that is not
/// closed, an `OutlineFill` with `Remove` (the command doors refuse it too,
/// and the loader warns; a request built by hand can still carry one), or a
/// full material slot table.
pub(crate) fn apply_group_stock_changes(
    stock: &mut TriDexelStock,
    group: &SimGroupEntry,
) -> Result<Vec<StockChangeVolume>, SimulationError> {
    let mut volumes = Vec::with_capacity(group.stock_changes.len());
    for resolved in &group.stock_changes {
        let edits = change_edits(resolved, group, stock)?;
        let (op, slot) = match resolved.change.op {
            StockChangeOp::Add => {
                let slot = stock
                    .materials
                    .slot_for(&resolved.change.material)
                    .map_err(|full| refuse(resolved, full.to_string()))?;
                (ColumnEditOp::Union(slot), Some(slot))
            }
            StockChangeOp::Remove => (ColumnEditOp::Subtract, None),
        };
        let delta = apply_column_edits(&mut stock.z_grid, &edits, op);
        volumes.push(StockChangeVolume {
            setup_id: resolved.setup_id,
            change_id: resolved.change.id,
            name: resolved.change.name.clone(),
            op: resolved.change.op,
            material_slot: slot,
            added_mm3: delta.max(0.0),
            removed_mm3: (-delta).max(0.0),
        });
    }
    Ok(volumes)
}
