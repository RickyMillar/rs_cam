//! The `write_run_book` job: the run book beside a cut file
//! (`export::runbook`), written off the frame loop. Step (i)
//! ([`ProjectSession::capture_write_run_book`]) collects the facts and the
//! owned inputs of the images on the frame loop; step (ii)
//! ([`execute_write_run_book`]) renders the images, cuts the split files,
//! writes the page and the files, and reads no session. The GUI export and
//! MCP `export_gcode` start it after the program write, so the program does
//! not wait for the run book.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{ProjectSession, SessionError};
use crate::compute::simulate::SimCheckpointMesh;
use crate::export::runbook;
use crate::ids::ToolpathId;
use crate::stock::simulation_cut::SimulationCutTrace;

/// The checkpoints of the simulation run a run book draws from. The
/// checkpoint type publishes no `Debug`, so this list prints its length.
#[derive(Clone, Default)]
pub struct RunBookCheckpoints(pub Vec<Arc<SimCheckpointMesh>>);

impl std::fmt::Debug for RunBookCheckpoints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RunBookCheckpoints({} checkpoints)", self.0.len())
    }
}

/// The arguments of the `write_run_book` job: what the export emitted and
/// read, and where the cut file is.
#[derive(Debug, Clone)]
pub struct WriteRunBookArgs {
    /// The result of the export (the program text and the warnings).
    pub exported: Box<crate::gcode::ExportedGcode>,
    /// The toolpaths the program emits, in any order.
    pub emitted: Vec<usize>,
    /// The cut trace the export read.
    pub sim_trace: Option<Arc<SimulationCutTrace>>,
    /// The toolpath of each boundary of the run (`boundary_index` order).
    pub boundary_ids: Vec<ToolpathId>,
    /// The checkpoints of the run.
    pub checkpoints: RunBookCheckpoints,
    /// The cut file. The page and the split folder go beside it.
    pub program: PathBuf,
    /// The export date (`YYYY-MM-DD`).
    pub date: String,
}

/// What the `write_run_book` job captured: the whole input of step (ii).
pub struct WriteRunBookHandle {
    prepared: runbook::PreparedRunBook,
    program: PathBuf,
}

impl WriteRunBookHandle {
    /// The cut file the run book goes beside.
    #[must_use]
    pub fn program(&self) -> &std::path::Path {
        &self.program
    }
}

/// The answer of the `write_run_book` job: the paths it wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunBookWritten {
    /// The paths of the page and the split files.
    pub paths: crate::export::artifact_io::RunBookPaths,
    /// Why there are no split files, when there are none.
    pub split_note: Option<String>,
}

impl ProjectSession {
    /// Step (i) of the `write_run_book` job: the facts of the run book and
    /// the owned inputs of its images (`export::runbook::prepare`). It is a
    /// READ: it drops no result and moves no revision.
    pub(crate) fn capture_write_run_book(
        &self,
        args: &WriteRunBookArgs,
    ) -> Result<WriteRunBookHandle, SessionError> {
        let program_file = args
            .program
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| {
                SessionError::InvalidParam(format!(
                    "The run book needs a cut file name, not {}",
                    args.program.display()
                ))
            })?;
        let prepared = runbook::prepare(
            self,
            &runbook::RunBookRequest {
                exported: &args.exported,
                emitted: &args.emitted,
                sim_trace: args.sim_trace.as_deref(),
                boundary_ids: &args.boundary_ids,
                checkpoints: &args.checkpoints.0,
                program_file: &program_file,
                date: args.date.clone(),
                options: runbook::RunBookOptions::default(),
            },
        );
        Ok(WriteRunBookHandle {
            prepared,
            program: args.program.clone(),
        })
    }
}

/// Step (ii) of the `write_run_book` job: render the images, cut the split
/// files and write the run book beside the cut file. It reads no session.
/// A set cancel flag stops it before the write.
///
/// # Errors
/// `Cancelled` when the flag is set, `Io` when a write fails.
pub fn execute_write_run_book(
    handle: &WriteRunBookHandle,
    cancel: &AtomicBool,
) -> Result<RunBookWritten, SessionError> {
    let cancelled = || SessionError::Operation(crate::compute::execute::OperationError::Cancelled);
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    let book = handle.prepared.finish(cancel);
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    let paths = book.write_beside(&handle.program)?;
    Ok(RunBookWritten {
        paths,
        split_note: book.data.split_note,
    })
}
