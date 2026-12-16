//! GUI fix plan Stage 5 P6b: the junction deviation row of the Machine
//! panel is `PropRow::number` with `NumberSpec::max_decimals(4)`. Before
//! P6b the row drew its own raw `DragValue`. The same drag must write the
//! same value, so the machine stores what it stored before.
//!
//! The old field lives only in this test: a raw `DragValue` in
//! `machine_panel.rs` fails `component_contracts_up2`.

use rs_cam_core::machine::domain::MachineDimension;
use rs_cam_viz::ui::components::{NumberSpec, PropRow};
use rs_cam_viz::ui::tokens;

/// Press, drag by `dx` points and release on the field that `draw`
/// paints. Returns the value after the release.
fn drag_field(dx: f32, draw: impl Fn(&mut egui::Ui, &mut f64) -> egui::Response) -> f64 {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut value = 0.020_f64;
    let mut rect = egui::Rect::NOTHING;
    let press = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    for step in 0..5 {
        let centre = rect.center();
        let moved = centre + egui::vec2(dx, 0.0);
        let events = match step {
            1 => vec![egui::Event::PointerMoved(centre), press(centre, true)],
            2 => vec![egui::Event::PointerMoved(
                centre + egui::vec2(dx / 2.0, 0.0),
            )],
            3 => vec![egui::Event::PointerMoved(moved)],
            4 => vec![press(moved, false)],
            _ => Vec::new(),
        };
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            ui.set_max_width(340.0);
            rect = draw(ui, &mut value).rect;
        });
        out.textures_delta.clear();
    }
    value
}

/// GUI fix plan Stage 5 P6b: the junction deviation row is
/// `PropRow::number` now. The same drag writes the same value as the
/// old raw `DragValue` of that row (speed 0.001, the
/// `MachineDimension::JunctionDeviation` range, no clamp of a stored
/// value, at most 4 decimals). `draw_machine_kinematics` writes that
/// value to `kin.junction_deviation_mm`.
#[test]
fn the_junction_row_writes_what_the_old_field_wrote_p6b() {
    let range = MachineDimension::JunctionDeviation.ui_range();
    for dx in [7.0_f32, 23.0, -11.0] {
        let old = drag_field(dx, |ui, v| {
            ui.add(
                egui::DragValue::new(v)
                    .speed(0.001)
                    .range(range.clone())
                    .clamp_existing_to_range(false)
                    .max_decimals(4),
            )
        });
        let new = drag_field(dx, |ui, v| {
            PropRow::new("Junction dev")
                .unit("mm")
                .number(
                    ui,
                    v,
                    &NumberSpec::new(0.001)
                        .range(range.clone())
                        .keep_out_of_range()
                        .max_decimals(4),
                )
                .inner
        });
        assert!(
            (old - 0.020).abs() > 1e-9,
            "non-vacuity: the drag of {dx} moves the old field ({old})"
        );
        assert_eq!(
            new.to_bits(),
            old.to_bits(),
            "drag {dx}: new {new}, old {old}"
        );
    }
}
