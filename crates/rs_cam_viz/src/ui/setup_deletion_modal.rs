//! The shared confirmation for deleting a setup.

use crate::state::AppState;
use crate::ui::AppEvent;

/// Draw the confirmation requested by either setup surface.
pub fn draw(ctx: &egui::Context, state: &AppState, events: &mut Vec<AppEvent>) {
    let Some(confirm) = state.panels.pending_setup_removal.as_ref() else {
        return;
    };
    let setup_id = confirm.setup_id;
    let response = egui::Modal::new(egui::Id::new("remove_setup_confirm")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.heading("Delete setup?");
        ui.add_space(8.0);
        // Stage 2 P4: THE setup label while the setup exists.
        let label = state.session().find_setup_by_id(setup_id).map_or_else(
            || confirm.setup_name.clone(),
            |_| state.session().setup_label(setup_id),
        );
        ui.label(format!("Delete '{label}' and all toolpaths it contains?"));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                events.push(AppEvent::CancelRemoveSetup);
            }
            if ui
                .button(egui::RichText::new("Delete setup").color(crate::ui::tokens::DANGER))
                .clicked()
            {
                events.push(AppEvent::RemoveSetup(setup_id));
            }
        });
    });
    crate::ui::automation::modal(ctx, "remove_setup_confirm", &response.response);
    if response.should_close() {
        events.push(AppEvent::CancelRemoveSetup);
    }
}
