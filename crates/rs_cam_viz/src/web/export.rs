//! The export of the Readiness page.
//!
//! `GET /api/export` prepares the files and gives their facts, and
//! `/api/export/text/{n}` gives the text of one file. The save writes the
//! prepared text, so the files on the disk are the files on the screen. A
//! save with an old key is refused.
//!
//! The options are the wizard record of the desktop
//! ([`crate::state::wizard::WizardState`]). The two that belong to the
//! project (the controller and its options) are rows of
//! [`super::edits::Edit`], so the undo covers them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rs_cam_core::export::artifact_io::run_book_page_path;
use rs_cam_core::export::gcode_validator::{Finding, Severity as FindingSeverity};
use rs_cam_core::gcode::{ExportedGcode, PostFormat, ToolChangeMode, WcsCode};
use serde::{Deserialize, Serialize};

use crate::app::{RsCamApp, render_filename};
use crate::io::export::{
    RunBookScope, export_gcode_from_session_reporting, export_per_setup_files,
    export_single_toolpath_reporting, exported_of_setup_file, setups_with_enabled_ops,
    validate_export,
};
use crate::state::wizard::OutputLayout;
use crate::ui::components::format::slugify;

use super::views::export_key;

/// The layout of the files, as the wire names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Layout {
    One,
    Setup,
    Toolpath,
}

impl From<OutputLayout> for Layout {
    fn from(layout: OutputLayout) -> Self {
        match layout {
            OutputLayout::SingleFile => Self::One,
            OutputLayout::PerSetup => Self::Setup,
            OutputLayout::PerToolpath => Self::Toolpath,
        }
    }
}

impl From<Layout> for OutputLayout {
    fn from(layout: Layout) -> Self {
        match layout {
            Layout::One => Self::SingleFile,
            Layout::Setup => Self::PerSetup,
            Layout::Toolpath => Self::PerToolpath,
        }
    }
}

/// The options that no project file holds. A write replaces all of them.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Options {
    /// `None` takes the layout that the controller prefers.
    layout: Option<Layout>,
    /// The file name with `{job}`, `{setup}` and `{toolpath}`.
    name: String,
    /// `None` takes the default of the controller.
    wcs: Option<WcsCode>,
    /// `None` takes the safe Z of the project.
    safe_z: Option<f64>,
    warmup_s: u32,
    dry_run: bool,
    /// `None` takes the default of the controller.
    tool_change: Option<ToolChange>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ToolChange {
    Pause,
    M6,
    Suppress,
}

/// One controller of the list.
#[derive(Debug, Serialize)]
struct PostChoice {
    value: &'static str,
    label: &'static str,
}

/// The values of the project that the export reads.
#[derive(Debug, Serialize)]
struct ProjectValues {
    post: &'static str,
    posts: Vec<PostChoice>,
    safe_z: f64,
    /// `null` reads the machine profile.
    waits_for_spindle: Option<bool>,
    mist_output: Option<bool>,
    native_drill_cycles: Option<bool>,
    /// The setups that hold a toolpath that is on.
    setups: usize,
    /// The stops of a program in one file: before each setup but the first.
    pauses: Vec<PauseView>,
}

/// The message of the stop before one setup.
#[derive(Debug, Serialize)]
struct PauseView {
    setup_id: usize,
    name: String,
    /// `null` takes the message of the controller file.
    message: Option<String>,
}

/// One line of the program with a finding.
#[derive(Debug, Serialize)]
struct LineFinding {
    severity: &'static str,
    /// From 1.
    line: usize,
    text: String,
}

/// One thing that the export names in the header of the file.
#[derive(Debug, Serialize)]
struct WarningView {
    id: &'static str,
    toolpath_id: Option<usize>,
    danger: &'static str,
    face: String,
    detail: String,
}

/// One file of the export, without its text.
#[derive(Debug, Serialize)]
struct FileView {
    name: String,
    lines: usize,
    bytes: usize,
    findings: Vec<LineFinding>,
    warnings: Vec<WarningView>,
    /// The text about the feeds and the loads.
    cautions: Vec<String>,
}

/// The answer of `GET /api/export`.
#[derive(Debug, Serialize)]
pub(super) struct ExportView {
    /// Names the prepared text. The save must send it.
    key: String,
    options: Options,
    /// The layout in use, also when the options hold none.
    layout: Layout,
    project: ProjectValues,
    /// The folder of the last save, else the folder of the project.
    folder: Option<PathBuf>,
    files: Vec<FileView>,
    /// Why there is no file.
    error: Option<String>,
}

/// One file with its text.
struct Prepared {
    name: String,
    exported: ExportedGcode,
    /// The toolpaths that a run book of this file covers. A file of one
    /// toolpath has no run book.
    scope: Option<RunBookScope>,
}

/// The program that the page shows.
pub(crate) struct PreparedExport {
    key: String,
    files: Result<Vec<Prepared>, String>,
    view: Vec<FileFacts>,
}

struct FileFacts {
    lines: usize,
    findings: Vec<Finding>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SaveExport {
    key: String,
    folder: PathBuf,
    /// Write over the files that are there.
    #[serde(default)]
    replace: bool,
    #[serde(default)]
    run_book: bool,
}

/// What a save did.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case", tag = "outcome")]
pub(super) enum Saved {
    Written {
        paths: Vec<PathBuf>,
        /// The run book pages. A job writes them after this answer.
        run_books: Vec<PathBuf>,
    },
    /// Nothing is written: these files are there already.
    Exists { names: Vec<String> },
}

/// Put `suffix` before the extension of `name`.
fn before_extension(name: &str, suffix: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}{suffix}.{extension}"),
        None => format!("{name}{suffix}"),
    }
}

/// Two files never have one name. A name with no `{setup}` and no
/// `{toolpath}` gets the number and the name of its part, as the MCP tool
/// `export_gcode` writes it.
fn file_names(template: &str, job: &str, parts: &[Part<'_>]) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(parts.len());
    for (at, part) in parts.iter().enumerate() {
        let (setup, toolpath, own) = match *part {
            Part::All => (None, None, None),
            Part::Setup(name) => (Some(name), None, Some(name)),
            Part::Toolpath { setup, name } => (Some(setup), Some(name), Some(name)),
        };
        let mut name = render_filename(template, job, setup, toolpath);
        let named =
            template.contains("{toolpath}") || (template.contains("{setup}") && toolpath.is_none());
        if let Some(own) = own
            && !named
        {
            name = before_extension(&name, &format!("_{}_{}", at + 1, slugify(own)));
        }
        if names.contains(&name) {
            name = before_extension(&name, &format!("_{}", at + 1));
        }
        names.push(name);
    }
    names
}

enum Part<'a> {
    All,
    Setup(&'a str),
    Toolpath { setup: &'a str, name: &'a str },
}

/// A name is one file in the chosen folder and never a path.
fn plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(std::path::Component::Normal(_))) && parts.next().is_none()
}

impl RsCamApp {
    /// The layout that the next export uses.
    fn export_layout(&self) -> OutputLayout {
        let state = self.controller.state();
        state.gui.wizard.effective_layout(
            state.session().post_config().format.definition(),
            setups_with_enabled_ops(state.session()),
        )
    }

    /// The facts of the export, and the prepared text behind them.
    pub(super) fn export_view(&mut self) -> ExportView {
        self.prepare_export();
        let layout = self.export_layout();
        let state = self.controller.state();
        let (session, wizard) = (state.session(), &state.gui.wizard);
        let post = session.post_config();
        let (key, files, error) = match &self.host_export {
            Some(PreparedExport { key, files, view }) => match files {
                Ok(files) => (
                    key.clone(),
                    files
                        .iter()
                        .zip(view)
                        .map(|(file, facts)| file_view(file, facts))
                        .collect(),
                    None,
                ),
                Err(error) => (key.clone(), Vec::new(), Some(error.clone())),
            },
            None => (String::new(), Vec::new(), None),
        };
        ExportView {
            key,
            options: Options {
                layout: wizard.layout_chosen.then(|| wizard.output_layout.into()),
                name: wizard.filename_template.clone(),
                wcs: wizard.wcs_override,
                safe_z: wizard.safe_z_override,
                warmup_s: wizard.spindle_warmup_secs,
                dry_run: wizard.dry_run,
                tool_change: wizard.tool_change_override.map(|mode| match mode {
                    ToolChangeMode::Pause => ToolChange::Pause,
                    ToolChangeMode::M6 => ToolChange::M6,
                    ToolChangeMode::Suppress => ToolChange::Suppress,
                }),
            },
            layout: layout.into(),
            project: ProjectValues {
                post: post.format.to_token(),
                posts: PostFormat::ALL
                    .iter()
                    .map(|post| PostChoice {
                        value: post.to_token(),
                        label: post.label(),
                    })
                    .collect(),
                safe_z: post.safe_z,
                waits_for_spindle: post.controller_waits_for_spindle,
                mist_output: post.mist_output,
                native_drill_cycles: post.native_drill_cycles,
                setups: setups_with_enabled_ops(session),
                pauses: session
                    .list_setups()
                    .iter()
                    .filter(|setup| {
                        let configs = session.toolpath_configs();
                        let mut of_setup = setup.toolpath_indices().iter();
                        of_setup.any(|i| configs.get(*i).is_some_and(|config| config.enabled))
                    })
                    .skip(1)
                    .map(|setup| PauseView {
                        setup_id: setup.id.raw(),
                        name: setup.name.clone(),
                        message: setup.pause_message.clone(),
                    })
                    .collect(),
            },
            folder: wizard.last_save_dir.clone().or_else(|| {
                let project = state.gui.file_path.as_deref()?;
                let folder = std::path::absolute(project).ok()?;
                folder.parent().map(Path::to_path_buf)
            }),
            files,
            error,
        }
    }

    /// Write the options. The next `export_view` prepares the files again.
    pub(super) fn set_export_options(&mut self, options: &Options) -> Result<(), String> {
        let name = options.name.trim();
        if !plain_name(name) {
            return Err("A file name has at least one letter and no folder in it".to_owned());
        }
        if options.safe_z.is_some_and(|z| !z.is_finite()) {
            return Err("The safe Z is not a number".to_owned());
        }
        let wizard = &mut self.controller.state_mut().gui.wizard;
        wizard.layout_chosen = options.layout.is_some();
        wizard.output_layout = options
            .layout
            .map_or_else(OutputLayout::default, Into::into);
        wizard.filename_template = name.to_owned();
        wizard.wcs_override = options.wcs;
        wizard.safe_z_override = options.safe_z;
        wizard.spindle_warmup_secs = options.warmup_s;
        wizard.dry_run = options.dry_run;
        wizard.tool_change_override = options.tool_change.map(|mode| match mode {
            ToolChange::Pause => ToolChangeMode::Pause,
            ToolChange::M6 => ToolChangeMode::M6,
            ToolChange::Suppress => ToolChangeMode::Suppress,
        });
        Ok(())
    }

    fn prepare_export(&mut self) {
        let key = export_key(self);
        if self.host_export.as_ref().is_some_and(|e| e.key == key) {
            return;
        }
        let files = self.export_files();
        let state = self.controller.state();
        let view = files.as_ref().map_or_else(
            |_| Vec::new(),
            |files| {
                files
                    .iter()
                    .map(|file| {
                        let gcode = &file.exported.gcode;
                        let mut findings = validate_export(state.session(), &state.gui, gcode);
                        findings.extend(file.exported.machine_safety.iter().cloned());
                        FileFacts {
                            lines: gcode.lines().count(),
                            findings,
                        }
                    })
                    .collect()
            },
        );
        self.host_export = Some(PreparedExport { key, files, view });
    }

    /// The files of the layout in use, through the doors of the desktop.
    fn export_files(&self) -> Result<Vec<Prepared>, String> {
        let state = self.controller.state();
        let (session, gui, sim) = (state.session(), &state.gui, &state.simulation);
        let job = if session.name().is_empty() {
            "untitled".to_owned()
        } else {
            slugify(session.name())
        };
        let template = gui.wizard.filename_template.as_str();
        let (names, files): (Vec<String>, Vec<(ExportedGcode, Option<RunBookScope>)>) =
            match self.export_layout() {
                OutputLayout::SingleFile => {
                    let exported = export_gcode_from_session_reporting(session, gui, sim)
                        .map_err(|error| error.to_string())?;
                    (
                        file_names(template, &job, &[Part::All]),
                        vec![(exported, Some(RunBookScope::All))],
                    )
                }
                OutputLayout::PerSetup => {
                    let files = export_per_setup_files(session, gui, sim)
                        .map_err(|error| error.to_string())?;
                    let parts: Vec<_> = files.iter().map(|f| Part::Setup(&f.name)).collect();
                    (
                        file_names(template, &job, &parts),
                        files
                            .iter()
                            .map(|file| {
                                let scope = RunBookScope::Setup(file.setup_id);
                                (exported_of_setup_file(file), Some(scope))
                            })
                            .collect(),
                    )
                }
                OutputLayout::PerToolpath => {
                    let mut parts = Vec::new();
                    let mut files = Vec::new();
                    for setup in session.list_setups() {
                        for index in setup.toolpath_indices() {
                            let config = session.toolpath_configs().get(*index);
                            let Some(config) = config.filter(|config| config.enabled) else {
                                continue;
                            };
                            let exported =
                                export_single_toolpath_reporting(session, gui, sim, config.id)
                                    .map_err(|error| error.to_string())?;
                            parts.push(Part::Toolpath {
                                setup: &setup.name,
                                name: &config.name,
                            });
                            files.push((exported, None));
                        }
                    }
                    (file_names(template, &job, &parts), files)
                }
            };
        if files.is_empty() {
            return Err("No toolpath is on".to_owned());
        }
        Ok(names
            .into_iter()
            .zip(files)
            .map(|(name, (exported, scope))| Prepared {
                name,
                exported,
                scope,
            })
            .collect())
    }

    /// The text of one prepared file.
    pub(super) fn export_text(&self, key: &str, at: usize) -> Result<Arc<str>, String> {
        let file = self.prepared_files(key)?.get(at);
        let file = file.ok_or_else(|| format!("The export has no file {at}"))?;
        Ok(Arc::from(file.exported.gcode.as_str()))
    }

    fn prepared_files(&self, key: &str) -> Result<&[Prepared], String> {
        let prepared = self.host_export.as_ref().filter(|e| e.key == key);
        let prepared = prepared.ok_or("The program changed. Read the export again.")?;
        prepared.files.as_deref().map_err(Clone::clone)
    }

    /// Write the prepared files.
    pub(super) fn save_export(&mut self, save: &SaveExport) -> Result<Saved, String> {
        if export_key(self) != save.key {
            return Err("The program changed after this page showed it. Look at it again.".into());
        }
        let files = self.prepared_files(&save.key)?;
        if !save.folder.is_dir() {
            return Err(format!("{} is not a folder", save.folder.display()));
        }
        if let Some(file) = files.iter().find(|file| !plain_name(&file.name)) {
            return Err(format!("{} is not a file name", file.name));
        }
        let there: Vec<String> = files
            .iter()
            .filter(|file| save.folder.join(&file.name).exists())
            .map(|file| file.name.clone())
            .collect();
        if !there.is_empty() && !save.replace {
            return Ok(Saved::Exists { names: there });
        }
        let mut paths = Vec::with_capacity(files.len());
        let mut books = Vec::new();
        for file in files {
            let path = save.folder.join(&file.name);
            std::fs::write(&path, &file.exported.gcode)
                .map_err(|error| format!("{} is not written: {error}", path.display()))?;
            if let Some(scope) = file.scope.filter(|_| save.run_book) {
                books.push((file.exported.clone(), scope, path.clone()));
            }
            paths.push(path);
        }
        self.controller.state_mut().gui.wizard.last_save_dir = Some(save.folder.clone());
        let mut run_books = Vec::with_capacity(books.len());
        for (exported, scope, path) in books {
            self.controller.submit_run_book(&exported, scope, &path);
            run_books.push(run_book_page_path(&path));
        }
        Ok(Saved::Written { paths, run_books })
    }
}

fn file_view(file: &Prepared, facts: &FileFacts) -> FileView {
    let exported = &file.exported;
    let cautions = [
        exported.load_outcome.report(),
        crate::io::export::feeds_caution_report(&exported.feeds_cautions),
    ];
    FileView {
        name: file.name.clone(),
        lines: facts.lines,
        bytes: exported.gcode.len(),
        findings: facts
            .findings
            .iter()
            .map(|finding| LineFinding {
                severity: match finding.severity {
                    FindingSeverity::Info => "info",
                    FindingSeverity::Warning => "warning",
                    FindingSeverity::Error => "error",
                },
                line: finding.line,
                text: finding.message.clone(),
            })
            .collect(),
        warnings: exported
            .warnings
            .iter()
            .map(|warning| WarningView {
                id: warning.id,
                toolpath_id: warning.toolpath_id.map(rs_cam_core::ToolpathId::raw),
                danger: warning.danger.label(),
                face: warning.face.clone(),
                detail: warning.detail.clone(),
            })
            .collect(),
        cautions: cautions.into_iter().flatten().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_files_never_have_one_name() {
        let parts = [Part::Setup("Top side"), Part::Setup("Top side")];
        let names = file_names("{job}.nc", "box", &parts);
        assert_eq!(names, ["box_1_Top_side.nc", "box_2_Top_side.nc"]);
        let names = file_names("{job}_{setup}.nc", "box", &parts);
        assert_eq!(names, ["box_Top_side.nc", "box_Top_side_2.nc"]);
        assert_eq!(file_names("{job}.nc", "box", &[Part::All]), ["box.nc"]);
    }

    #[test]
    fn a_file_name_is_not_a_path() {
        assert!(plain_name("box.nc"));
        for bad in ["", "..", "a/b.nc", "/box.nc", "../box.nc"] {
            assert!(!plain_name(bad), "{bad}");
        }
    }
}
