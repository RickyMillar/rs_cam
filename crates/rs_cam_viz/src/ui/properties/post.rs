use crate::state::job::{PostConfig, PostFormat};
use crate::ui::components::{NumberSpec, PropRow, choice};
use crate::ui::theme;
use rs_cam_core::compute::config::{SAFE_Z_CLEARANCE_MM, effective_safe_z};

pub fn draw(ui: &mut egui::Ui, post: &mut PostConfig, stock_top_z: f64) {
    ui.heading("Post Processor");
    ui.separator();

    let formats: Vec<(PostFormat, &str)> =
        PostFormat::ALL.iter().map(|&f| (f, f.label())).collect();
    let _ = choice::pick(
        ui,
        PropRow::new("Format"),
        "post_format",
        &mut post.format,
        &formats,
    );
    let _ = PropRow::new("Spindle Speed").unit("RPM").number(
        ui,
        &mut post.spindle_speed,
        &NumberSpec::new(100.0).range(0.0..=60000.0),
    );
    let _ = PropRow::new("Safe Z")
        .unit("mm")
        .hover(Some(
            "Global clearance plane for rapid moves between operations.",
        ))
        .number(
            ui,
            &mut post.safe_z,
            &NumberSpec::new(0.5).range(0.0..=500.0),
        );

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
        let _ = PropRow::new("High Feed").unit("mm/min").number(
            ui,
            &mut post.high_feedrate,
            &NumberSpec::new(50.0).range(500.0..=20000.0),
        );
    }
}
