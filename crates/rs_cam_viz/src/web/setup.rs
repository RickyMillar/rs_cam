//! The reads of the Setup page that no MCP tool gives, and the finishing
//! plan with its picture.
//!
//! Every position is in the VIEW frame of the setup (see `bulk`). The rules
//! are the ones of the viewport: `SetupFrame`, `obstacle_display_extent`
//! and the datum mark of `app::gpu_upload::reference`.

use rs_cam_core::compute::alignment_pins::AlignmentPin;
use rs_cam_core::compute::config::effective_safe_z;
use rs_cam_core::compute::stock_change::{StockChange, StockGeometry};
use rs_cam_core::gcode::PostFormat;
use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::ids::{ObstacleId, SetupId, ToolId};
use rs_cam_core::machine::MachineProfile;
use rs_cam_core::material::Material;
use rs_cam_core::session::{Corner, Obstacle, ObstacleGeometry, SetupData, XYDatum};
use serde::Serialize;
use serde_json::{Value, json};

use crate::app::RsCamApp;
use crate::state::job::{SetupFrame, obstacle_display_extent};

/// `GET /api/setup/{id}`.
#[derive(Debug, Serialize)]
pub(super) struct SetupDetail {
    datum: DatumView,
    /// The work zero that the viewport marks. `null` for a zero that the
    /// operator finds by hand or with the pins.
    zero: Option<[f64; 3]>,
    /// `null` means each model.
    models: Option<Vec<usize>>,
    pause_message: Option<String>,
    flip: &'static str,
    /// Add it to a value of an obstacle or a stock change to get the view.
    shift: [f64; 3],
    pins: Vec<PinView>,
    obstacles: Vec<ShownItem>,
    changes: Vec<ShownItem>,
}

#[derive(Debug, Serialize)]
struct DatumView {
    xy: String,
    z: String,
    notes: String,
}

#[derive(Debug, Serialize)]
struct PinView {
    x: f64,
    y: f64,
    diameter: f64,
    z0: f64,
    z1: f64,
}

/// The bounds of one item. Both are `null` when it is off or has no shape.
#[derive(Debug, Serialize)]
struct ShownItem {
    id: usize,
    min: Option<[f64; 3]>,
    max: Option<[f64; 3]>,
}

impl ShownItem {
    fn new(id: usize, bounds: Option<BoundingBox3>, shift: P3) -> Self {
        let at = |p: P3| [p.x + shift.x, p.y + shift.y, p.z + shift.z];
        Self {
            id,
            min: bounds.as_ref().map(|b| at(b.min)),
            max: bounds.as_ref().map(|b| at(b.max)),
        }
    }
}

/// One row of `GET /api/materials`.
#[derive(Debug, Serialize)]
pub(super) struct MaterialView {
    group: &'static str,
    name: String,
    janka_lbf: Option<f64>,
    hardness_index: Option<f64>,
    ks_n_mm2: Option<f64>,
    f_edge_n_mm: Option<f64>,
}

/// `GET /api/output`.
#[derive(Debug, Serialize)]
pub(super) struct OutputView {
    format: PostFormat,
    formats: Vec<FormatName>,
    spindle_rpm: u32,
    safe_z_mm: f64,
    /// The engine lifts a safe Z that is too near to the stock.
    safe_z_in_use_mm: f64,
    safe_rapids: bool,
    high_feed_mm_min: f64,
}

#[derive(Debug, Serialize)]
struct FormatName {
    value: PostFormat,
    label: &'static str,
}

pub(super) fn materials() -> Vec<MaterialView> {
    Material::materials_by_category()
        .iter()
        .flat_map(|(group, all)| {
            all.iter()
                .map(move |(name, material)| (group, name, material))
        })
        .map(|(group, name, material)| {
            let line = material.force_line().ok();
            MaterialView {
                group: group.label(),
                name: name.clone(),
                janka_lbf: material.wood_hardness_lbf(),
                hardness_index: Some(material.feed_scale_factor()),
                ks_n_mm2: line.as_ref().map(|line| line.ks_n_per_mm2()),
                f_edge_n_mm: line.as_ref().map(|line| line.f_edge_n_per_mm()),
            }
        })
        .collect()
}

pub(super) fn machine_presets() -> Vec<&'static str> {
    MachineProfile::presets()
        .into_iter()
        .map(|(label, _)| label)
        .collect()
}

impl RsCamApp {
    pub(super) fn setup_detail(&self, id: usize) -> Result<SetupDetail, String> {
        let session = self.controller.state().session();
        let id = SetupId::from_wire(id);
        let setup = session
            .list_setups()
            .iter()
            .find(|setup| setup.id == id)
            .ok_or_else(|| format!("No setup has the id {}", id.raw()))?;
        let stock = session.stock_config();
        let frame = SetupFrame::of(setup);
        let shift = frame.emission_to_display_shift(stock);
        let bounds = |obstacle: &Obstacle| obstacle_display_extent(obstacle, session.models());
        Ok(SetupDetail {
            datum: DatumView {
                xy: setup.datum.xy_method.to_key(),
                z: setup.datum.z_method.to_key(),
                notes: setup.datum.notes.clone(),
            },
            zero: marked_zero(setup, frame.effective_stock(stock)),
            models: (!setup.model_ids.is_empty())
                .then(|| setup.model_ids.iter().map(|id| id.raw()).collect()),
            pause_message: setup.pause_message.clone(),
            flip: setup.face_up.flip_instruction(),
            shift: [shift.x, shift.y, shift.z],
            pins: stock
                .alignment_pins
                .iter()
                .map(|pin| {
                    let end = |z: f64| {
                        let at = P3::new(
                            stock.origin_x + pin.at.x(),
                            stock.origin_y + pin.at.y(),
                            stock.origin_z + z,
                        );
                        frame.transform_point(at, stock)
                    };
                    pin_view(pin, end(0.0), end(stock.box_height()))
                })
                .collect(),
            obstacles: setup
                .obstacles
                .iter()
                .map(|o| {
                    // The page draws the body. The clearance is a value beside it.
                    let mut body = o.clone();
                    body.clearance = 0.0;
                    ShownItem::new(o.id.raw(), bounds(&body), shift)
                })
                .collect(),
            changes: setup
                .stock_changes
                .iter()
                .map(|c| ShownItem::new(c.id.raw(), bounds(&change_body(c)), shift))
                .collect(),
        })
    }

    /// Every stored field of a tool. A fact with no value is `null`.
    pub(super) fn tool_detail(&self, id: usize) -> Result<Value, String> {
        let id = ToolId::from_wire(id);
        let tools = self.controller.state().session().tools();
        let tool = tools
            .iter()
            .find(|tool| tool.id == id)
            .ok_or_else(|| format!("No tool has the id {}", id.raw()))?;
        let mut all = serde_json::to_value(tool).map_err(|error| error.to_string())?;
        if let Some(fields) = all.as_object_mut() {
            fields.remove("taper_half_angle");
            fields.remove("included_angle");
            for (name, value) in [
                ("included_angle_deg", Some(&tool.included_angle)),
                ("v_tip_diameter", tool.v_tip_diameter_fact().known()),
                ("taper_half_angle_deg", tool.taper_half_angle_fact().known()),
                ("shank_diameter", tool.shank_diameter_fact().known()),
                ("stickout", tool.stickout_fact().known()),
                ("cutting_length", tool.cutting_length_fact().known()),
            ] {
                fields.insert(name.to_owned(), json!(value));
            }
            let flutes = tool.flute_count_fact().known();
            fields.insert("flute_count".to_owned(), json!(flutes));
        }
        Ok(all)
    }

    pub(super) fn output_view(&self) -> OutputView {
        let session = self.controller.state().session();
        let post = session.post_config();
        OutputView {
            format: post.format,
            formats: PostFormat::ALL
                .iter()
                .map(|format| FormatName {
                    value: *format,
                    label: format.label(),
                })
                .collect(),
            spindle_rpm: post.spindle_speed,
            safe_z_mm: post.safe_z,
            safe_z_in_use_mm: effective_safe_z(post.safe_z, session.stock_config().top_z()),
            safe_rapids: post.high_feedrate_mode,
            high_feed_mm_min: post.high_feedrate,
        }
    }
}

fn pin_view(pin: &AlignmentPin, low: P3, high: P3) -> PinView {
    PinView {
        x: low.x,
        y: low.y,
        diameter: pin.diameter,
        z0: low.z.min(high.z),
        z1: low.z.max(high.z),
    }
}

/// The mark is on the top of the stock, as in the viewport.
fn marked_zero(setup: &SetupData, (w, d, h): (f64, f64, f64)) -> Option<[f64; 3]> {
    match setup.datum.xy_method {
        XYDatum::CornerProbe(Corner::FrontLeft) => Some([0.0, 0.0, h]),
        XYDatum::CornerProbe(Corner::FrontRight) => Some([w, 0.0, h]),
        XYDatum::CornerProbe(Corner::BackLeft) => Some([0.0, d, h]),
        XYDatum::CornerProbe(Corner::BackRight) => Some([w, d, h]),
        XYDatum::CenterOfStock => Some([w / 2.0, d / 2.0, h]),
        XYDatum::AlignmentPins | XYDatum::Manual => None,
    }
}

/// The shapes of a stock change are shapes of an obstacle too, so the
/// bounds have one rule. A filled outline shows at its level.
fn change_body(change: &StockChange) -> Obstacle {
    let geometry = match &change.geometry {
        StockGeometry::Model { model_id } => ObstacleGeometry::Model {
            model_id: *model_id,
        },
        StockGeometry::OutlineFill { model_ids, level_z } => ObstacleGeometry::OutlineExtrude {
            model_ids: model_ids.clone(),
            z_bottom: *level_z,
            z_top: *level_z,
        },
        StockGeometry::OutlineExtrude {
            model_ids,
            z_bottom,
            z_top,
        } => ObstacleGeometry::OutlineExtrude {
            model_ids: model_ids.clone(),
            z_bottom: *z_bottom,
            z_top: *z_top,
        },
    };
    Obstacle {
        id: ObstacleId::from_wire(change.id.raw()),
        name: change.name.clone(),
        enabled: change.enabled,
        clearance: 0.0,
        geometry,
    }
}
