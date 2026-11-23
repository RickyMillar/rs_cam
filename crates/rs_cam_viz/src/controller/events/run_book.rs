//! The run book beside a cut file (`rs_cam_core::export::runbook`), on the
//! Job lane. The GUI export and MCP `export_gcode` write the program first,
//! then start the `write_run_book` job here: step (i) collects the facts on
//! the frame loop, the worker renders and writes, and the drain lands a
//! notice. The program write never waits for the run book.

use crate::compute::ComputeBackend;

use super::super::AppController;

impl<B: ComputeBackend> AppController<B> {
    /// Start the run book of one export beside the cut file `program`.
    /// `exported` is the export the program was written from; `scope`
    /// names the toolpaths that export covers. A notice says that the run
    /// book is on its way, and another says where it landed.
    pub fn submit_run_book(
        &mut self,
        exported: &rs_cam_core::gcode::ExportedGcode,
        scope: crate::io::export::RunBookScope,
        program: &std::path::Path,
    ) {
        let args = crate::io::export::run_book_args(
            self.state.session(),
            &self.state.gui,
            &self.state.simulation,
            exported,
            scope,
            program,
        );
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        match self
            .state
            .start_job(rs_cam_core::session::Job::WriteRunBook(args), &cancel)
        {
            Ok(handle) => {
                self.submit_gui_job(
                    handle,
                    cancel,
                    crate::controller::GuiJobTarget::RunBook {
                        program: program.to_path_buf(),
                    },
                );
                self.push_notification(
                    format!("Writing the run book beside {}", program.display()),
                    crate::controller::Severity::Info,
                );
            }
            Err(error) => self.push_notification(
                format!("Run book not written: {error}"),
                crate::controller::Severity::Warning,
            ),
        }
    }

    /// Land the answer of a run book job: where the page and the split
    /// files went, or why there is no run book.
    pub(crate) fn handle_run_book_result(
        &mut self,
        program: &std::path::Path,
        result: Result<rs_cam_core::session::RunBookWritten, String>,
    ) {
        let (message, severity) = match result {
            Ok(written) => {
                let split = match (&written.paths.split_dir, &written.split_note) {
                    (Some(dir), _) => format!(
                        " and {} split files in {}",
                        written.paths.split_files.len(),
                        dir.display()
                    ),
                    (None, Some(note)) => format!(". {note}"),
                    (None, None) => String::new(),
                };
                (
                    format!("Wrote the run book {}{split}", written.paths.page.display()),
                    crate::controller::Severity::Info,
                )
            }
            Err(error) => (
                format!("Run book beside {} not written: {error}", program.display()),
                crate::controller::Severity::Warning,
            ),
        };
        tracing::info!("{message}");
        self.push_notification(message, severity);
    }
}
