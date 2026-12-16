use rs_cam_core::session::{
    Command, ReplaceToolArgs, RestoreToolpathSnapshotArgs, SetMachineArgs, SetMachineHeadArgs,
    SetPostConfigArgs, SetStockConfigArgs, SetToolpathShoeArgs,
};

use crate::compute::ComputeBackend;
use crate::state::history::UndoAction;
use crate::state::job::{StockConfig, ToolConfig, ToolId};

use super::super::AppController;

impl<B: ComputeBackend> AppController<B> {
    pub(crate) fn undo(&mut self) {
        if let Some(action) = self.state.history.undo() {
            match action {
                UndoAction::StockChange { old, .. } => {
                    self.apply_stock_snapshot(old);
                }
                UndoAction::PostChange { old, .. } => {
                    // F072: the session holds the only post config.
                    let command = Command::SetPostConfig(SetPostConfigArgs {
                        post: Box::new(old),
                    });
                    let _ = self.apply_quietly(command);
                }
                UndoAction::ToolChange { tool_id, old, .. } => {
                    self.apply_tool_snapshot(tool_id, old);
                }
                UndoAction::ToolpathParamChange {
                    tp_id,
                    old_op,
                    old_dressups,
                    old_boundary,
                    old_feeds_provenance,
                    ..
                } => {
                    self.apply_toolpath_snapshot(
                        tp_id,
                        old_op,
                        old_dressups,
                        old_boundary,
                        old_feeds_provenance,
                    );
                }
                UndoAction::MachineChange { old, .. } => {
                    let command = Command::SetMachine(SetMachineArgs {
                        machine: Box::new(old),
                    });
                    let _ = self.apply_quietly(command);
                    self.mark_simulation_out_of_date();
                }
                UndoAction::ObstacleChange {
                    setup_id,
                    obstacle_id,
                    old,
                    ..
                } => {
                    self.apply_obstacle_snapshot(setup_id, obstacle_id, old);
                }
                UndoAction::HeadChange { old, .. } => {
                    self.apply_head_snapshot(*old);
                }
                UndoAction::ToolpathShoeChange { tp_id, old, .. } => {
                    self.apply_toolpath_shoe_snapshot(tp_id, old);
                }
                UndoAction::ModelDrawingEdits {
                    model_id, before, ..
                } => {
                    self.apply_model_drawing_snapshot(model_id, before);
                }
                UndoAction::BoreAdded { bore_id, .. } => {
                    self.handle_remove_toolpath(bore_id);
                }
            }
            // F2.5 (G-UNDOFRESH) — EVERY arm, at the one place all of them
            // pass through.
            //
            // `mark_edited` does two things nothing else here did: it sets
            // `dirty`, so an undone project is offered for saving and the
            // close interception warns; and it bumps `edit_counter`, which is
            // what `SimulationState::is_stale` compares against. Without it an
            // undo left the GUI showing a simulation computed from the
            // configuration the undo had just discarded, and calling it fresh.
            //
            // Placed after the match rather than in each arm so a sixth
            // `UndoAction` cannot be added without it — the defect this
            // closes is that five arms each had to remember, and none did.
            self.state.gui.mark_edited();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(action) = self.state.history.redo() {
            match action {
                UndoAction::StockChange { new, .. } => {
                    self.apply_stock_snapshot(new);
                }
                UndoAction::PostChange { new, .. } => {
                    // F072: the session holds the only post config.
                    let command = Command::SetPostConfig(SetPostConfigArgs {
                        post: Box::new(new),
                    });
                    let _ = self.apply_quietly(command);
                }
                UndoAction::ToolChange { tool_id, new, .. } => {
                    self.apply_tool_snapshot(tool_id, new);
                }
                UndoAction::ToolpathParamChange {
                    tp_id,
                    new_op,
                    new_dressups,
                    new_boundary,
                    new_feeds_provenance,
                    ..
                } => {
                    self.apply_toolpath_snapshot(
                        tp_id,
                        new_op,
                        new_dressups,
                        new_boundary,
                        new_feeds_provenance,
                    );
                }
                UndoAction::MachineChange { new, .. } => {
                    let command = Command::SetMachine(SetMachineArgs {
                        machine: Box::new(new),
                    });
                    let _ = self.apply_quietly(command);
                    self.mark_simulation_out_of_date();
                }
                UndoAction::ObstacleChange {
                    setup_id,
                    obstacle_id,
                    new,
                    ..
                } => {
                    self.apply_obstacle_snapshot(setup_id, obstacle_id, new);
                }
                UndoAction::HeadChange { new, .. } => {
                    self.apply_head_snapshot(*new);
                }
                UndoAction::ToolpathShoeChange { tp_id, new, .. } => {
                    self.apply_toolpath_shoe_snapshot(tp_id, new);
                }
                UndoAction::ModelDrawingEdits {
                    model_id, after, ..
                } => {
                    self.apply_model_drawing_snapshot(model_id, after);
                }
                UndoAction::BoreAdded { drill_id, bore_id } => {
                    if let Some(new_id) = self.add_bore_from_drill(drill_id) {
                        self.state.history.rebind_bore(bore_id, new_id);
                    }
                }
            }
            // Redo carries the identical defect and takes the identical fix.
            // It is the same edit, applied in the other direction.
            self.state.gui.mark_edited();
        }
    }

    /// H2: install a machine head snapshot (an undo or a redo) through the
    /// `SetMachineHead` row, the door the head editor writes through. An
    /// open editor draft predates the snapshot, so it closes.
    fn apply_head_snapshot(&mut self, head: rs_cam_core::machine::head::MachineHead) {
        let command = Command::SetMachineHead(SetMachineHeadArgs {
            head: Box::new(head),
        });
        let _ = self.apply_quietly(command);
        self.state.panels.head_editor = None;
    }

    /// P4.9: install a drawing edit ledger (an undo or a redo) through the
    /// `EditModelDrawing` row, the door the model panel writes through. A
    /// model that is gone takes no write.
    fn apply_model_drawing_snapshot(
        &mut self,
        model_id: crate::state::job::ModelId,
        edits: Vec<rs_cam_core::selection::DrawingEdit>,
    ) {
        let _ = self.apply_model_drawing_edit(
            model_id,
            rs_cam_core::session::LedgerEdit::Replace(edits),
            false,
        );
    }

    /// H2: install a toolpath shoe setting (an undo or a redo) through the
    /// `SetToolpathShoe` row. A toolpath that is gone takes no write.
    fn apply_toolpath_shoe_snapshot(
        &mut self,
        tp_id: crate::state::toolpath::ToolpathId,
        shoe: rs_cam_core::machine::head::ShoeSetting,
    ) {
        let Some((index, _)) = self.state.session().find_toolpath_config_by_id(tp_id) else {
            return;
        };
        let command = Command::SetToolpathShoe(SetToolpathShoeArgs { index, shoe });
        let _ = self.apply_quietly(command);
    }

    /// Install a stock snapshot the way the stock panel installs an edit.
    ///
    /// P4: an undo that moves only the pins is `SetAlignmentPins`
    /// ([`crate::ui::properties::stock_edit_command`], the panel's own
    /// split), and it stales only the pin-drill operations. Every other
    /// stock undo is `SetStockConfig` and drops every result, also when
    /// the snapshot equals the stored stock: a restore invalidates by
    /// contract and compares nothing (WP8). The pins move the pin-drill
    /// holes, so a pin undo takes the pin-edit door (`pins.rs`).
    fn apply_stock_snapshot(&mut self, stock: StockConfig) {
        // P7: a snapshot that differs in the part-model choice and the pins
        // takes the choice row first, so the pins stay a narrow edit.
        if let Some(first) =
            crate::ui::properties::part_models_first(self.state.session().stock_config(), &stock)
        {
            let _ = self.apply_quietly(first);
        }
        let command = crate::ui::properties::stock_edit_command(
            self.state.session().stock_config(),
            stock.clone(),
        )
        .unwrap_or_else(|| {
            Command::SetStockConfig(SetStockConfigArgs {
                stock: Box::new(stock),
            })
        });
        if matches!(command, Command::SetAlignmentPins(_)) {
            // P5: the one pin-edit door, so the undo moves the pin-drill
            // operation the way the edit did.
            if let Ok(edit) = self.apply_pin_edit(command) {
                for size in edit.pin_drill {
                    if let super::pins::PinDrillSync::Refused(reason) = size.outcome {
                        self.push_notification(reason, super::super::Severity::Warning);
                    }
                }
            }
        } else {
            let _ = self.apply_quietly(command);
            self.mark_simulation_out_of_date();
        }
    }

    /// Install a tool snapshot the way a hand tool edit installs one.
    ///
    /// F2.5 (G-UNDOFRESH). Both undo arms used to write `tools_mut()`
    /// directly and then clear the simulation, which left every operation
    /// this tool machines holding a CORE result generated with the other
    /// tool's geometry — reading `Current` on every surface F2.2 wired, and
    /// exportable through the gate F2.3 built. `invalidate_tool` is the door
    /// `commit_tool_draft` goes through, and it knows about the second
    /// dependency door too (a planned-tier ladder that names the tool).
    ///
    /// The regeneration request mirrors `commit_tool_draft` for the same
    /// reason it exists there: the affected operations did not ask to be
    /// invalidated, so the sweep should pick them up rather than the operator
    /// hunting for them.
    fn apply_tool_snapshot(&mut self, tool_id: ToolId, tool: ToolConfig) {
        // `Command::ReplaceTool` writes the record and runs
        // `invalidate_tool` in ONE mutation, so the write and the drop
        // cannot drift apart. The row is the one the tool panel's
        // `commit_tool_draft` takes (WP6).
        let command = Command::ReplaceTool(ReplaceToolArgs {
            tool_id,
            config: Box::new(tool),
        });
        self.apply_controller_command(command, "the tool");
        self.mark_simulation_out_of_date();
    }

    /// Install an operation, dressup, boundary and provenance snapshot.
    ///
    /// `Command::RestoreToolpathSnapshot` drops the core result and bumps
    /// the revision, so the operation reads `EditedSince` afterwards —
    /// including when the undo has restored the exact configuration the
    /// retained geometry was generated from. **That is deliberate; see
    /// `F2.5.md` §3.** In short: nothing records which configuration the
    /// retained `ToolpathRuntime::result` actually answers, the snapshot
    /// restores three fields out of the nine that decide the geometry, and
    /// being wrong the conservative way costs a regeneration while being
    /// wrong the other way exports a program that does not match the
    /// project. The command is unconditional for that reason, and a
    /// signature-gated command cannot take its place.
    ///
    /// WP8 (N14) widened both halves of this. The command drops the
    /// downstream stock chain, not the edited index alone, and the stamp
    /// below follows `Effects::stale` rather than naming one toolpath.
    fn apply_toolpath_snapshot(
        &mut self,
        tp_id: crate::state::toolpath::ToolpathId,
        operation: crate::state::toolpath::OperationConfig,
        dressups: crate::state::toolpath::DressupConfig,
        boundary: rs_cam_core::compute::config::BoundaryConfig,
        feeds_provenance: rs_cam_core::feeds::FeedsProvenance,
    ) {
        if let Some((idx, _)) = self.state.session().find_toolpath_config_by_id(tp_id) {
            // `apply_quietly` mirrors the answer, and its door logs a
            // refusal (F096, F056).
            let _ = self.apply_quietly(Command::RestoreToolpathSnapshot(
                RestoreToolpathSnapshotArgs {
                    index: idx,
                    operation: Box::new(operation),
                    dressups: Box::new(dressups),
                    boundary: Box::new(boundary),
                    feeds_provenance: Some(Box::new(feeds_provenance)),
                },
            ));
        }
        // WP19 (plan §28) replaced the rule this arm used to follow. It
        // used to clear nothing, because a hand parameter edit only staled
        // the simulation under the F2.5 banner. A hand parameter edit now
        // CLEARS it, so the undo still leaves the project where the same
        // edit made by hand would — the property F2.5 §3 asks for, over
        // the one rule the operator ruled for every row. The core row
        // drops the session's simulation for a parameter edit exactly as
        // it does for a stock edit, and the viewport holds the same one.
        // The `mark_edited` at the end of the caller still runs.
    }
}
