use crate::state::job::{PostConfig, PostFormat};
use crate::ui::components::UiExt as _;
use crate::ui::components::ValueRow;
use crate::ui::theme;
use rs_cam_core::compute::config::{SAFE_Z_CLEARANCE_MM, effective_safe_z};

pub fn draw(ui: &mut egui::Ui, post: &mut PostConfig, stock_top_z: f64) {
    ui.heading("Post Processor");
    ui.separator();

    ui.param_grid("post_params", |ui| {
        ui.label("Format:");
        crate::ui::automation::combo(
            ui,
            "",
            "Format",
            egui::ComboBox::from_id_salt("post_format")
                .truncate()
                .selected_text(post.format.label()),
            |ui| {
                for &fmt in PostFormat::ALL {
                    crate::ui::automation::selectable_value(ui, &mut post.format, fmt, fmt.label());
                }
            },
        );
        ui.end_row();

        // UI-10: `spindle_speed` is a `u32`. `ValueRow` edits an `f64`, and a
        // temporary f64 would change what a partial edit commits, so the row
        // keeps its own DragValue.
        ui.label("Spindle Speed:");
        ui.add(
            egui::DragValue::new(&mut post.spindle_speed)
                .suffix(" RPM")
                .speed(100)
                .range(0..=60000),
        );
        ui.end_row();

        ValueRow::new("Safe Z:", &mut post.safe_z, " mm", 0.5, 0.0..=500.0)
            .tooltip(Some(
                "Global clearance plane for rapid moves between operations.",
            ))
            .show(ui);
    });

    // Surface the compute-time clamp: `effective_safe_z` floors the user's
    // raw safe_z at `stock_top + SAFE_Z_CLEARANCE_MM`. If that's higher than
    // what the user entered, the UI value is misleading — show the actual
    // effective value so the user knows what compute is using.
    let effective = effective_safe_z(post.safe_z, stock_top_z);
    if effective > post.safe_z + 1e-6 {
        ui.add_space(4.0);
        ui.add(
            crate::ui::components::OneLine::new(format!(
                "\u{26A0} Safe Z raised to {effective:.2} mm"
            ))
            .color(theme::WARNING)
            .detail(format!(
                "Compute clamps Safe Z so rapids clear the uncut stock: the stock top \
                 {stock_top_z:.2} mm + {SAFE_Z_CLEARANCE_MM:.0} mm. Set a value above \
                 that to remove this warning."
            )),
        );
    } else {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Effective: {:.2} mm", effective))
                .small()
                .color(theme::TEXT_DIM),
        );
    }

    ui.add_space(8.0);
    ui.checkbox(
        &mut post.high_feedrate_mode,
        "Safe Rapids (G0 → G1 at feed speed)",
    )
    .on_hover_text(
        "Replace rapids (G0) with G1 at high feedrate for machines with unpredictable rapid motion",
    );
    if post.high_feedrate_mode {
        ui.param_grid("high_feed_p", |ui| {
            ValueRow::new(
                "  High Feed:",
                &mut post.high_feedrate,
                " mm/min",
                50.0,
                500.0..=20000.0,
            )
            .show(ui);
        });
    }
}
