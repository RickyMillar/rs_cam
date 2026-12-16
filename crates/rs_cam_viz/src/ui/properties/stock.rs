use rs_cam_core::geo::BoundingBox3;

use super::PanelEdit;
use super::pins::PinSummary;
use crate::state::job::StockConfig;
use crate::ui::components::{DropDown, NumberSpec, PanelTitle, PropRow, SectionHeader};
use rs_cam_core::compute::stock_domain::StockDimension;

/// Reconcile a finished stock draft with the `auto_from_model` rule.
///
/// R12 (Corne case §1 footnote): a saved project carried
/// `auto_from_model = true` beside dimensions that no bounding box
/// produced. The MCP `set_stock_config` door already clears the flag when
/// a dimension or an origin is set explicitly; the panel let the operator
/// drag a dimension under a ticked checkbox, and the next load re-derived
/// the numbers from the model. This is the one rule both surfaces follow:
///
/// - A dimension or an origin that differs from `previous` is a manual
///   stock. The flag clears and the numbers stand.
/// - Otherwise a draft under `auto_from_model` refits to `model_bbox`.
///   That covers the flag flipped on, a padding edit under auto, and a
///   record whose stored numbers lag the model.
/// - Without a model the flag keeps its value and nothing refits.
///
/// `previous` is the session's record, which the draft was cloned from
/// when the edit began.
#[must_use]
pub fn reconcile_auto_from_model(
    previous: &StockConfig,
    mut draft: StockConfig,
    model_bbox: Option<&BoundingBox3>,
) -> StockConfig {
    // S11: the first thickness of a stock that has none keeps the stock
    // top where it is and completes the auto stock: it is not a manual
    // stock.
    let first_thickness =
        previous.z.is_none() && draft.z.is_some() && draft.origin_z == previous.origin_z;
    if first_thickness && let Some(z) = draft.z {
        draft.origin_z = previous.origin_z - z;
    }
    let geometry_edited = draft.x != previous.x
        || draft.y != previous.y
        || (!first_thickness && (draft.z != previous.z || draft.origin_z != previous.origin_z))
        || draft.origin_x != previous.origin_x
        || draft.origin_y != previous.origin_y;
    if geometry_edited {
        draft.auto_from_model = false;
        return draft;
    }
    if draft.auto_from_model
        && let Some(bbox) = model_bbox
    {
        draft.update_from_bbox(bbox);
    }
    draft
}

/// Draw the stock panel over a SCRATCH copy of the stock configuration.
///
/// WP6: `stock` is a draft the caller owns, not the session's own record.
/// The caller applies `Command::SetStockConfig` when the returned
/// [`PanelEdit`] reports a finished edit. The panel therefore pushes no
/// `StockChanged` event of its own; the command carries the invalidation
/// the event used to ask for.
///
/// `has_model` says whether a model with geometry is loaded. It gates
/// the caption under the checkbox, because "refit to the model" is not
/// an offer the panel can keep without one.
///
/// `pins` holds the words of the "Alignment pins" block (`super::pins`),
/// and `pin_view` its overlay state and clicks (Stage 6 P3).
/// The block only opens the pin wizard; the wizard edits the pins. The
/// answer carries the panel's edit and the block's request.
pub fn draw(
    ui: &mut egui::Ui,
    stock: &mut StockConfig,
    has_model: bool,
    pins: &PinSummary,
    pin_view: &mut super::pins::PinView,
) -> StockPanelOut {
    let _ = PanelTitle::new("Stock").show(ui);

    let mut edit = PanelEdit::default();

    // Material picker — hierarchical menu so the backend enum shape
    // (flat list of variants) doesn't leak into the UX. Drills
    // Wood ▶ → Softwood/Hardwood ▶ → species; flat leaves for
    // Plywood / Sheet / Plastic / Aluminum / Foam. Wood category
    // merges curated WoodSpecies + wood_species_library() (132
    // additional species, FPL Ch.5 + Wood Database).
    ui.add_space(4.0);
    if draw_hierarchical_material_picker(ui, &mut stock.material) {
        edit.commit();
    }

    // Show material properties (read-only)
    let _ = PropRow::new("Hardness Index")
        .hover(Some(
            "Per-material feed-rate scaling factor (softwood baseline = 1.0). Higher values reduce recommended feed rates and depths of cut.",
        ))
        .show_read_only(ui, format!("{:.2}", stock.material.feed_scale_factor()));

    // One line per material: the Curti 2021 density law, the Goli 2018 MDF
    // line, or a named refusal (ruling B6).
    let force_line = stock.material.force_line();
    let (_, force_hover) = rs_cam_core::material::force_line::card_lines(&force_line);
    // IC1: the two coefficients without their units, so the cell fits the
    // panel. The units are on the hover.
    let force_text = match &force_line {
        Ok(line) => format!(
            "Ks {:.1} \u{00B7} F_edge {:.2}",
            line.ks_n_per_mm2(),
            line.f_edge_n_per_mm()
        ),
        Err(_) => "\u{2014}".to_owned(),
    };
    let force_hover = match &force_line {
        Ok(line) => format!(
            "Ks {:.1} N/mm\u{00B2}, F_edge {:.2} N/mm\n{force_hover}",
            line.ks_n_per_mm2(),
            line.f_edge_n_per_mm()
        ),
        Err(_) => force_hover,
    };
    let force_row_hover = format!(
        "The material's cutting-force line Fc/ap = Ks \u{00B7} h + F_edge (ruling B6). The force and power models read it. A material with no measured line shows \u{2014}.\n\n{force_hover}"
    );
    let _ = PropRow::new("Force line")
        .hover(Some(&force_row_hover))
        .show_read_only(ui, force_text);

    ui.add_space(8.0);

    // R12: a dragged or typed dimension is a manual stock. The checkbox
    // below unticks in the same frame, so the operator sees the rule as
    // it applies; `reconcile_auto_from_model` applies the same rule at
    // the commit, so a draft cannot carry both.
    let mut geometry_edited = false;
    // F210: every drag range below is `StockDimension::ui_range`, a GUI
    // convenience. The domain that refuses a stock is
    // `StockDimension::domain`, which `StockConfig::validate` reads.
    SectionHeader::new("Dimensions").show(ui);
    {
        let _scope = crate::ui::automation::Scope::child(ui.ctx(), "size");
        for (label, value, dimension) in [
            ("X", &mut stock.x, StockDimension::X),
            ("Y", &mut stock.y, StockDimension::Y),
        ] {
            let out = PropRow::new(label).unit("mm").number(
                ui,
                value,
                &NumberSpec::new(0.5)
                    .range(dimension.ui_range())
                    .keep_out_of_range(),
            );
            edit.drag(&out.inner);
            geometry_edited |= out.inner.changed();
        }

        // S11: a drawing stock has no thickness until the operator sets
        // it. The first thickness completes the auto stock (its top stays at
        // the drawing), so it does not clear "Auto from model".
        let was_unset = stock.z.is_none();
        let out = PropRow::new("Z")
            .unit("mm")
            .hover(Some(
                rs_cam_core::compute::stock_config::STOCK_THICKNESS_NOT_SET_TEXT,
            ))
            .optional_number(
                ui,
                &mut stock.z,
                &NumberSpec::new(0.5)
                    .range(StockDimension::Z.ui_range())
                    .empty("set the thickness"),
            );
        if out.inner.1 {
            edit.commit();
            geometry_edited |= !was_unset;
        }
    }

    ui.add_space(8.0);
    SectionHeader::new("Stock corner").show(ui);
    {
        let _scope = crate::ui::automation::Scope::child(ui.ctx(), "corner");
        for (label, value, dimension) in [
            ("X", &mut stock.origin_x, StockDimension::OriginX),
            ("Y", &mut stock.origin_y, StockDimension::OriginY),
            ("Z", &mut stock.origin_z, StockDimension::OriginZ),
        ] {
            let out = PropRow::new(label).unit("mm").number(
                ui,
                value,
                &NumberSpec::new(0.5).range(dimension.ui_range()),
            );
            edit.drag(&out.inner);
            geometry_edited |= out.inner.changed();
        }
    }
    if geometry_edited {
        stock.auto_from_model = false;
    }

    ui.add_space(8.0);
    // IC1: the manual-stock hint is the checkbox's hover, not a caption.
    let auto_hover = if has_model {
        "Fit the stock to the model. An edit to a size or an origin above \
         clears this, and the stock stays manual until you tick it again."
    } else {
        "Fit the stock to the model."
    };
    edit.click(
        &PropRow::new("Auto from model")
            .hover(Some(auto_hover))
            .checkbox(ui, &mut stock.auto_from_model, "")
            .inner,
    );
    if stock.auto_from_model {
        let out = PropRow::new("Padding").unit("mm").number(
            ui,
            &mut stock.padding,
            &NumberSpec::new(0.1)
                .range(StockDimension::Padding.ui_range())
                .keep_out_of_range(),
        );
        edit.drag(&out.inner);
    }

    ui.add_space(12.0);
    let open_pin_wizard = super::pins::draw(ui, pins, pin_view);
    StockPanelOut {
        edit,
        open_pin_wizard,
    }
}

/// What the stock panel asks of the caller.
#[derive(Debug, Default)]
pub struct StockPanelOut {
    /// The edit of the stock draft.
    pub edit: PanelEdit,
    /// "Set up pins…" or "Edit pins…": open the pin wizard.
    pub open_pin_wizard: bool,
}

/// The material picker: ONE `DropDown` over the material library, in
/// named groups (Softwood, Hardwood, then the other categories), with a
/// filter field at the top. It replaced the nested menus
/// (`Wood ▶ → Softwood/Hardwood ▶ → species`) in the UI flow review
/// Stage 2 (P3); the 2026-05-31 picker before them was a flat ComboBox of
/// 33+ entries that mixed all classes together.
///
/// Backed by [`rs_cam_core::material::Material::materials_by_category`],
/// which merges the curated catalog with `wood_species_library()` and
/// dedups by Janka anchor. The filter serves the long Softwood and
/// Hardwood lists (each has ~60+ species after dedup).
///
/// Returns `true` if a selection was made this frame (the caller records
/// a finished edit).
///
/// S4: the stock panel and the setup panel's stock-change editor share it,
/// so both pick from the one library.
pub(super) fn draw_hierarchical_material_picker(
    ui: &mut egui::Ui,
    material: &mut rs_cam_core::material::Material,
) -> bool {
    use rs_cam_core::material::Material;

    let current_label = material.label();
    let current_category = material.category();

    // Janka indicator on the closed box: the curated
    // `Material::SolidWood { species }` and the parametric
    // `Material::SolidWoodByJanka` both show the lbf annotation.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: Material::SolidWood, Material::SolidWoodByJanka)"
    )]
    let janka_suffix = match &*material {
        Material::SolidWood { species } => Some(species.janka_lbf() as i64),
        Material::SolidWoodByJanka { janka_lbf, .. } => Some(*janka_lbf as i64),
        _ => None,
    };
    let closed_text = match janka_suffix {
        Some(j) => format!("{current_label}  ({j} lbf)"),
        None => current_label.clone(),
    };

    // The group order: Softwood, then the other wood, then the other
    // categories in library order. A group with no entries does not draw.
    let mut groups: Vec<_> = Material::materials_by_category().iter().collect();
    groups.sort_by_key(|(c, _)| group_rank(*c));
    // `DropDown` picks a `Copy` value: the index of the entry in the flat
    // list of every group.
    let flat: Vec<&Material> = groups
        .iter()
        .flat_map(|(_, entries)| entries.iter().map(|(_, m)| m))
        .collect();
    /// One entry of the picker: the flat index and the entry text.
    type Entry<'a> = (Option<usize>, &'a str);
    let mut start = 0;
    let options: Vec<(&str, Vec<Entry<'_>>)> = groups
        .iter()
        .map(|(cat, entries)| {
            let items = entries
                .iter()
                .enumerate()
                .map(|(i, (label, _))| (Some(start + i), label.as_str()))
                .collect();
            start += entries.len();
            (cat.label(), items)
        })
        .collect();
    let grouped: Vec<(&str, &[Entry<'_>])> = options
        .iter()
        .map(|(name, items)| (*name, items.as_slice()))
        .collect();

    let current = flat.iter().position(|m| **m == *material);
    let mut picked = current;
    let hover = format!("Current: {} ({})", current_label, current_category.label());
    let _ = DropDown::new("material_picker", &closed_text)
        .automation("material")
        .filter("material_picker_filter")
        .in_row(PropRow::new("Material").hover(Some(&hover)))
        .groups(ui, &mut picked, &grouped);
    match picked {
        Some(i) if picked != current => match flat.get(i) {
            Some(entry) => {
                *material = (*entry).clone();
                true
            }
            None => false,
        },
        Some(_) | None => false,
    }
}

/// The rank of a material group in the picker: Softwood, then the other
/// wood, then the other categories.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: MaterialCategory::Softwood)"
)]
fn group_rank(category: rs_cam_core::material::MaterialCategory) -> u8 {
    use rs_cam_core::material::MaterialCategory;
    match category {
        MaterialCategory::Softwood => 0,
        _ if category.is_wood() => 1,
        _ => 2,
    }
}
