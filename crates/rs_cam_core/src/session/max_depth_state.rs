//! G-MAXDEPTH (phase C1): THE resolution of the max depth of cut, and the
//! session read of it.
//!
//! [`resolve_auto_depth`] is the one place that turns `Auto` into a depth:
//! the vendor row of the depth gate (`tool_load::chip_envelope_row`), then
//! its printed depth (`feeds::cutter_constraints::vendor_ap_ceiling_mm`).
//! The session stage (`session/compute/max_depth.rs`) and the read
//! [`ProjectSession::max_depth_of_cut_state`] both call it, so no surface
//! derives the depth again.
//!
//! The read is a `Peek`: it reads the stored config, the tool and the stock
//! material. It reads no stock and generates nothing, so a frame can call it.

use crate::compute::catalog::OperationConfig;
use crate::compute::config::MaxDepthOfCut;
use crate::compute::tool_config::ToolConfig;
use crate::compute::toolpath_stats::{MaxDepthSource, MaxDepthStepsFinding};
use crate::material::Material;
use crate::tool::MillingCutter;

use super::ProjectSession;

/// The depth that `Auto` takes: the printed depth of the vendor row of the
/// tool and the material.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoDepth {
    /// The depth, mm.
    pub depth_mm: f64,
    /// The vendor row (`LookupResult::observation_id`).
    pub row: String,
}

/// The depth that `Auto` takes, or why it has none.
///
/// # Errors
///
/// The reason, as one clause, when no vendor row matches the tool and the
/// material, or when the row prints no depth.
pub fn resolve_auto_depth(
    material: &Material,
    tool: &ToolConfig,
    operation: &OperationConfig,
    tool_def: &dyn MillingCutter,
) -> Result<AutoDepth, String> {
    // The row of the vendor depth gate (`tool_load::vendor_depth`): the
    // same door, so the stage and the gate read one row. The key diameter
    // does not read the depth (`feeds::geometry::lut_key_diameter_for_cutter`),
    // so the axial argument is 0.
    let Some(row) = crate::tool_load::chip_envelope_row(material, tool, operation, 0.0) else {
        return Err("no vendor row matches the tool and the material".to_owned());
    };
    match crate::feeds::cutter_constraints::vendor_ap_ceiling_mm(&row, tool_def) {
        Some(depth_mm) => Ok(AutoDepth {
            depth_mm,
            row: row.observation_id,
        }),
        None => Err(format!(
            "the vendor row {} prints no depth",
            row.observation_id
        )),
    }
}

/// The depth of the stage for `setting` and where it came from.
///
/// # Errors
///
/// [`MaxDepthStepsFinding::NoVendorDepth`] when `Auto` finds no depth;
/// [`MaxDepthStepsFinding::NotTaken`] for `Off` (a caller asks for a depth
/// only when the option is on).
pub fn resolve_max_depth(
    setting: MaxDepthOfCut,
    material: &Material,
    tool: &ToolConfig,
    operation: &OperationConfig,
    tool_def: &dyn MillingCutter,
) -> Result<(f64, MaxDepthSource), MaxDepthStepsFinding> {
    match setting {
        MaxDepthOfCut::Stated(mm) => Ok((mm, MaxDepthSource::Stated)),
        MaxDepthOfCut::Auto => resolve_auto_depth(material, tool, operation, tool_def)
            .map(|auto| (auto.depth_mm, MaxDepthSource::Auto { row: auto.row }))
            .map_err(|reason| MaxDepthStepsFinding::NoVendorDepth { reason }),
        MaxDepthOfCut::Off => Err(MaxDepthStepsFinding::NotTaken),
    }
}

/// What the max depth of cut of one toolpath is, before generation
/// ([`ProjectSession::max_depth_of_cut_state`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MaxDepthOfCutState {
    /// The row of the op takes the option
    /// (`OperationTransformCapabilities::takes_max_depth_of_cut`).
    pub takes_option: bool,
    /// The stored setting.
    pub setting: MaxDepthOfCut,
    /// What `Auto` resolves to for this op, tool and material, whatever the
    /// setting. A surface that offers `Auto` shows it.
    pub auto: Result<AutoDepth, String>,
    /// The op reads the remaining stock (`StockSource::reads_machined_stock`).
    /// The stage needs it; a `Fresh` op cuts as with the option off.
    pub reads_remaining_stock: bool,
}

impl MaxDepthOfCutState {
    /// The depth the stage uses and its source: `None` while the setting is
    /// `Off`; the reason when `Auto` has no depth.
    #[must_use]
    pub fn resolved(&self) -> Option<Result<(f64, MaxDepthSource), String>> {
        match self.setting {
            MaxDepthOfCut::Off => None,
            MaxDepthOfCut::Stated(mm) => Some(Ok((mm, MaxDepthSource::Stated))),
            MaxDepthOfCut::Auto => Some(
                self.auto
                    .clone()
                    .map(|auto| (auto.depth_mm, MaxDepthSource::Auto { row: auto.row })),
            ),
        }
    }

    /// The warning the stage gives for this state, before generation: the
    /// finding of the same rule order as the stage (no capability, no
    /// remaining stock, no vendor depth). `None` while the setting is `Off`
    /// or the stage can run.
    #[must_use]
    pub fn warning(&self) -> Option<MaxDepthStepsFinding> {
        if self.setting.is_off() {
            return None;
        }
        if !self.takes_option {
            return Some(MaxDepthStepsFinding::NotTaken);
        }
        if !self.reads_remaining_stock {
            return Some(MaxDepthStepsFinding::NoPriorStock);
        }
        match self.resolved() {
            Some(Err(reason)) => Some(MaxDepthStepsFinding::NoVendorDepth { reason }),
            Some(Ok(_)) | None => None,
        }
    }
}

impl ProjectSession {
    /// THE read of the max depth of cut of the toolpath at `index`
    /// (G-MAXDEPTH C1): whether its row takes the option, the setting, what
    /// `Auto` resolves to, and whether the op reads the remaining stock.
    /// `None` for an index with no toolpath.
    ///
    /// A `Peek`: it reads the stored config, the bound tool and the stock
    /// material, and no stock. With no tool, or a tool outside its domain,
    /// `auto` holds the reason.
    #[must_use]
    pub fn max_depth_of_cut_state(&self, index: usize) -> Option<MaxDepthOfCutState> {
        let tc = self.toolpath_configs.get(index)?;
        let auto = match self.toolpath_tool(tc) {
            None => Err("the op has no tool".to_owned()),
            Some(tool) => match crate::compute::cutter::build_cutter(tool) {
                Ok(tool_def) => {
                    resolve_auto_depth(&self.stock.material, tool, &tc.operation, &tool_def)
                }
                Err(e) => Err(format!("the tool is outside its domain: {e}")),
            },
        };
        Some(MaxDepthOfCutState {
            takes_option: tc
                .operation
                .capabilities()
                .transform
                .takes_max_depth_of_cut(),
            setting: tc.dressups.max_depth_of_cut,
            auto,
            reads_remaining_stock: tc.stock_source.reads_machined_stock(),
        })
    }
}
