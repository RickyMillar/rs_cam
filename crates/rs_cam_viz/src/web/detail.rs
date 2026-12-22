//! `GET /api/toolpath/{id}`: what an operation holds besides its parameters.
//!
//! Each rule is the one that the desktop Linking and Heights tabs read. A
//! field that the operation cannot use is not in the list.

use std::collections::HashSet;

use rs_cam_core::compute::config::{DressupConfig, DressupKey, HeightMode, StockSource};
use rs_cam_core::ids::ToolpathId;
use rs_cam_core::machine::head::ShoeSetting;
use rs_cam_core::session::ToolpathConfig;
use serde::Serialize;
use serde_json::Value;

use crate::app::RsCamApp;
use crate::state::toolpath::feed_optimization_unavailable_reason;
use crate::ui::properties::dressup_range;

#[derive(Debug, Serialize)]
pub(super) struct ToolpathDetail {
    stock_source: StockSource,
    dressups: Vec<DressupView>,
    /// The heights that a person set. The others follow a rule.
    heights_set: Vec<&'static str>,
    shoe: ShoeSetting,
    /// In the frame of the heights. `null` when the heights do not resolve.
    stock_bottom_z: Option<f64>,
}

/// One dressup field, in the shape of a parameter of the operation schema.
#[derive(Debug, Serialize)]
struct DressupView {
    name: &'static str,
    description: &'static str,
    #[serde(rename = "type")]
    kind: String,
    /// `null` is a value: the rule of the engine, or off.
    optional: bool,
    value: Value,
    range: Option<RangeView>,
    /// The switch that must be on before the value can change.
    owner: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct RangeView {
    min: f64,
    max: f64,
}

/// The fields that this operation cannot use.
fn unusable(tc: &ToolpathConfig) -> HashSet<&'static str> {
    let row = tc.operation.op_type().registry_entry();
    let transform = tc.operation.capabilities().transform;
    let mut out = HashSet::new();
    if !row.entry_style_applies() {
        out.extend([
            "entry_style",
            "ramp_angle",
            "helix_radius",
            "helix_pitch",
            "entry_clearance_mm",
        ]);
    }
    if row.lead_link_policy.strip_reason.is_some() {
        out.extend(["lead_in_out", "link_moves"]);
    }
    if !transform.allows_rapid_reorder {
        out.insert("optimize_rapid_order");
    }
    if !transform.takes_max_depth_of_cut() && tc.dressups.max_depth_of_cut.is_off() {
        out.insert("max_depth_of_cut");
    }
    if tc.operation.is_3d() && tc.dressups.dogbone.is_none() {
        out.insert("dogbone");
    }
    if feed_optimization_unavailable_reason(&tc.operation, tc.stock_source).is_some() {
        out.extend(["feed_optimization", "feed_ramp_rate"]);
    }
    out
}

fn dressup_views(tc: &ToolpathConfig) -> Result<Vec<DressupView>, String> {
    let text = |error: serde_json::Error| error.to_string();
    let values = serde_json::to_value(&tc.dressups).map_err(text)?;
    // The defaults say which fields are switches.
    let plain = serde_json::to_value(DressupConfig::default()).map_err(text)?;
    let unusable = unusable(tc);
    let mut out = Vec::new();
    for def in DressupConfig::FIELD_DEFS {
        let owner = def.owner.map(DressupKey::as_key);
        let hidden = |name: &str| unusable.contains(name);
        if hidden(def.name) || owner.is_some_and(hidden) {
            continue;
        }
        let kind = match def.name {
            "entry_style" => "enum:none|ramp|helix",
            name if plain.get(name).is_some_and(Value::is_boolean) => "bool",
            _ => "number",
        };
        let range = dressup_range(def.name);
        let bounded = kind == "number" && range.start().is_finite() && range.end().is_finite();
        out.push(DressupView {
            name: def.name,
            description: def.description,
            kind: kind.to_owned(),
            optional: matches!(
                def.name,
                "ramp_angle"
                    | "helix_radius"
                    | "lead_in_feed_rate"
                    | "lead_out_feed_rate"
                    | "link_max_distance"
                    | "feed_max_rate"
                    | "max_depth_of_cut"
            ),
            value: values.get(def.name).cloned().unwrap_or(Value::Null),
            range: bounded.then(|| RangeView {
                min: *range.start(),
                max: *range.end(),
            }),
            owner,
        });
    }
    Ok(out)
}

impl RsCamApp {
    pub(super) fn toolpath_detail(&self, id: usize) -> Result<ToolpathDetail, String> {
        let id = ToolpathId::from_wire(id);
        let session = self.controller.state().session();
        let (_, tc) = session
            .find_toolpath_config_by_id(id)
            .ok_or_else(|| format!("No toolpath has the id {}", id.raw()))?;
        let heights = &tc.heights;
        Ok(ToolpathDetail {
            stock_source: tc.stock_source,
            dressups: dressup_views(tc)?,
            heights_set: [
                ("clearance_z", &heights.clearance_z),
                ("retract_z", &heights.retract_z),
                ("feed_z", &heights.feed_z),
                ("top_z", &heights.top_z),
                ("bottom_z", &heights.bottom_z),
            ]
            .into_iter()
            .filter(|(_, mode)| !matches!(mode, HeightMode::Auto))
            .map(|(name, _)| name)
            .collect(),
            shoe: tc.shoe,
            stock_bottom_z: session
                .toolpath_heights(tc)
                .ok()
                .map(|answer| answer.context.stock_bottom_z),
        })
    }
}
