//! The run book: the page the operator reads at the machine. The export
//! writes it beside the cut file (design: `planning/runbook_2026-11-23/DESIGN.md`).
//!
//! The GUI, MCP and the CLI call [`build`] after their export, with the
//! inputs they gave the export. So one project state gives one run book on
//! every surface. The run book reads the session; it changes nothing.
//!
//! - [`RunBookData`] holds the facts: the setups in program order, the tool
//!   segments (a run of toolpaths on one tool id), the ops with their times
//!   and warnings, the tools with how each value is known.
//! - `scene.rs` and `render.rs` make the images in the program frame of
//!   each setup (`frame.rs`).
//! - `svg.rs` draws the tool profiles and the top views.
//! - `html.rs` writes the one self-contained page.
//! - `split.rs` cuts the program at each tool change.

mod collet;
mod frame;
mod html;
mod render;
mod scene;
mod split;
mod svg;

pub use collet::{ToolNote, ToolNoteKind};
pub use frame::ZeroHeight;
pub use render::{Figure, FigureLabel, LabelKind};
pub use split::SplitFile;

use crate::compute::simulate::SimCheckpointMesh;
use crate::gcode::{ExportedGcode, ProgramOrder};
use crate::ids::{SetupId, ToolId, ToolpathId};
use crate::session::{CycleTime, ProjectSession};
use crate::stock::simulation_cut::SimulationCutTrace;

/// What [`build`] reads. Each field is what the surface gave its export.
pub struct RunBookRequest<'a> {
    /// The result of the export.
    pub exported: &'a ExportedGcode,
    /// The toolpaths the program emits (`ExportRequest::emitted`), in any
    /// order. The run book orders them by [`crate::gcode::program_order`].
    pub emitted: &'a [usize],
    /// The cut trace the export read. It gives the time of each op.
    pub sim_trace: Option<&'a SimulationCutTrace>,
    /// The toolpath of each boundary of the simulation run: a checkpoint
    /// names its boundary by `boundary_index`.
    pub boundary_ids: &'a [ToolpathId],
    /// The checkpoints of the run. The GUI keeps them in the view, not in
    /// the session, so the surface passes them.
    pub checkpoints: &'a [std::sync::Arc<SimCheckpointMesh>],
    /// The file name of the cut file, for the page and the split files.
    pub program_file: &'a str,
    /// The date of the export (`YYYY-MM-DD`). [`today_utc`] gives it.
    pub date: String,
    pub options: RunBookOptions,
}

/// The parts of the run book that cost time.
#[derive(Debug, Clone, Copy)]
pub struct RunBookOptions {
    /// Draw the images.
    pub images: bool,
    /// Cut the program into one file per tool segment.
    pub split: bool,
    /// The width (pixels) of each image.
    pub image_width: u32,
}

/// The default image width (pixels): the reading column of the page at a
/// device pixel ratio of about 1.1.
pub const DEFAULT_IMAGE_WIDTH: u32 = 960;

impl Default for RunBookOptions {
    fn default() -> Self {
        Self {
            images: true,
            split: true,
            image_width: DEFAULT_IMAGE_WIDTH,
        }
    }
}

/// The run book: the page and the split files.
pub struct RunBook {
    pub data: RunBookData,
    /// The self-contained HTML page.
    pub html: String,
    /// One program per tool segment, or empty (see [`RunBookData::split_note`]).
    pub split_files: Vec<SplitFile>,
}

impl RunBook {
    /// Write the page and the split files beside the cut file `program`
    /// (`export::artifact_io::write_run_book_files`).
    ///
    /// # Errors
    /// The first I/O error.
    pub fn write_beside(
        &self,
        program: &std::path::Path,
    ) -> std::io::Result<crate::export::artifact_io::RunBookPaths> {
        let files: Vec<(&str, &str)> = self
            .split_files
            .iter()
            .map(|f| (f.name.as_str(), f.gcode.as_str()))
            .collect();
        crate::export::artifact_io::write_run_book_files(program, &self.html, &files)
    }
}

/// The facts of a run book.
#[derive(Debug, Clone)]
pub struct RunBookData {
    pub job: JobHeader,
    /// The setups of the exported scope, in program order.
    pub setups: Vec<SetupPage>,
    /// Each tool the program uses, in the order of first use.
    pub tools: Vec<ToolCard>,
    /// The time of the program: the fold of every op time.
    pub total: CycleTime,
    /// The export warnings, one group per id.
    pub warning_groups: Vec<WarningGroup>,
    /// The machine-safety findings of the export: (total, at error).
    pub machine_safety: (usize, usize),
    /// The feeds cautions of the export.
    pub feeds_cautions: Vec<String>,
    /// The cut file name.
    pub program_file: String,
    /// Why the program has no split files, when it has none.
    pub split_note: Option<String>,
}

/// The job header.
#[derive(Debug, Clone)]
pub struct JobHeader {
    pub name: String,
    pub material: String,
    /// The stock size (mm): x, y, z.
    pub stock_mm: [f64; 3],
    pub machine: String,
    pub date: String,
    /// The build identity of the core that wrote the run book.
    pub build: String,
    /// The post name.
    pub post: String,
}

/// One setup of the run book.
#[derive(Debug, Clone)]
pub struct SetupPage {
    pub id: Option<SetupId>,
    /// The number of the setup in the project (1 = the first setup), or
    /// `None` for the toolpaths of no setup.
    pub number: Option<usize>,
    pub name: String,
    pub face_up: String,
    pub rotation: String,
    /// The flip sentence when the face changes from the setup before.
    pub flip: Option<String>,
    pub xy_datum: String,
    pub z_datum: String,
    /// Where program Z0 is, from the geometry.
    pub zero: ZeroHeight,
    pub notes: String,
    /// One line per enabled obstacle.
    pub clamps: Vec<String>,
    /// One line per alignment pin.
    pub pins: Vec<String>,
    /// The dowel notes of the setup (`ProjectSession::pin_setup_notes`).
    pub pin_lines: Vec<String>,
    /// One line per enabled stock change.
    pub stock_changes: Vec<String>,
    pub segments: Vec<ToolSegment>,
    pub time: CycleTime,
    /// The setup on the bed: stock, model, clamps, pins, zero.
    pub overview: Option<Figure>,
    /// The top view with the dimensions to the zero (SVG).
    pub top_view: Option<String>,
}

/// How a tool segment starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStart {
    /// The first segment of the program: the tool the program loads first.
    First,
    /// The program changes the tool here (an M6 on a post that has one).
    Change,
    /// A new setup starts with the tool that is already in the spindle.
    Kept,
}

/// A run of toolpaths on one tool, inside one setup.
#[derive(Debug, Clone)]
pub struct ToolSegment {
    /// `a`, `b`, .. in the setup.
    pub letter: char,
    /// The index of the tool in [`RunBookData::tools`].
    pub tool: usize,
    pub tool_id: Option<ToolId>,
    pub tool_number: Option<u32>,
    pub start: ToolStart,
    pub ops: Vec<OpRow>,
    pub time: CycleTime,
    /// The stock after the last op of the segment.
    pub sim: Option<Figure>,
    /// The split file of the segment.
    pub file: Option<String>,
}

/// One op of a segment.
#[derive(Debug, Clone)]
pub struct OpRow {
    pub index: usize,
    pub id: ToolpathId,
    pub name: String,
    pub op_label: String,
    /// The time of the op (`session::toolpath_cycle_time` with the trace).
    pub time: CycleTime,
    /// The feeds line of the emitted feeds record.
    pub feeds: Option<String>,
    pub rpm: u32,
    /// The export warnings of the op: `id: face`.
    pub warnings: Vec<String>,
}

/// One tool, with how each value is known.
#[derive(Debug, Clone)]
pub struct ToolCard {
    pub id: Option<ToolId>,
    pub number: Option<u32>,
    pub name: String,
    pub kind: String,
    pub facts: Vec<FactRow>,
    /// The collet lines: the nut torque, the lever caution and the bore
    /// check (`collet::tool_notes`, read from the machine collet).
    pub notes: Vec<ToolNote>,
    /// The profile to scale (SVG), or `None` when the tool does not build.
    pub profile: Option<String>,
}

/// One value of a tool card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactRow {
    pub label: &'static str,
    pub value: String,
    /// How the value is known: the K3 fact kind word, or "set" for a plain
    /// field of the tool.
    pub known: String,
}

/// The export warnings of one id.
#[derive(Debug, Clone)]
pub struct WarningGroup {
    pub id: &'static str,
    pub face: String,
    pub danger: String,
    /// One line per warning: `toolpath: detail`.
    pub lines: Vec<String>,
}

/// Today (UTC) as `YYYY-MM-DD`.
#[must_use]
pub fn today_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = days_to_ymd(secs / 86_400);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since the Unix epoch to (year, month, day): the civil-from-days
/// algorithm of Howard Hinnant's date library (public domain).
fn days_to_ymd(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// Build the run book of one export: [`prepare`], then
/// [`PreparedRunBook::finish`] on this thread. The CLI and the tests take
/// this door; the GUI and MCP run the two steps as the `write_run_book`
/// job (the render off the frame loop).
#[must_use]
pub fn build(session: &ProjectSession, request: &RunBookRequest<'_>) -> RunBook {
    prepare(session, request).finish(&std::sync::atomic::AtomicBool::new(false))
}

/// Step (i) of a run book: the facts and the owned inputs of the images.
/// It reads the session and renders nothing, so it is cheap on the frame
/// loop.
#[must_use]
pub fn prepare(session: &ProjectSession, request: &RunBookRequest<'_>) -> PreparedRunBook {
    let data = collect(session, request);
    let scenes = if request.options.images {
        scene::prepare_scenes(session, request, &data)
    } else {
        Vec::new()
    };
    PreparedRunBook {
        data,
        scenes,
        gcode: request.exported.gcode.clone(),
        program_file: request.program_file.to_owned(),
        options: request.options,
    }
}

/// What [`prepare`] captured: the whole input of [`Self::finish`], which
/// reads no session.
pub struct PreparedRunBook {
    data: RunBookData,
    scenes: Vec<scene::SetupScene>,
    gcode: String,
    program_file: String,
    options: RunBookOptions,
}

impl PreparedRunBook {
    /// Step (ii) of a run book: the images, the split files and the page.
    /// It reads no session. A set `cancel` stops the images early; the
    /// caller reads the flag and drops the result.
    #[must_use]
    pub fn finish(&self, cancel: &std::sync::atomic::AtomicBool) -> RunBook {
        let mut data = self.data.clone();
        scene::render_scenes(&self.scenes, self.options.image_width, &mut data, cancel);
        let split_files = if self.options.split {
            match split::split_by_tool(&self.gcode, &data, &self.program_file) {
                Ok(files) => {
                    let mut k = 0usize;
                    for setup in &mut data.setups {
                        for seg in &mut setup.segments {
                            seg.file = files.get(k).map(|f| f.name.clone());
                            k += 1;
                        }
                    }
                    files
                }
                Err(note) => {
                    data.split_note = Some(note);
                    Vec::new()
                }
            }
        } else {
            data.split_note = Some("The split files were not asked for.".to_owned());
            Vec::new()
        };
        let html = html::page(&data, &split_files);
        RunBook {
            data,
            html,
            split_files,
        }
    }
}

/// The facts of the run book, with no image.
fn collect(session: &ProjectSession, request: &RunBookRequest<'_>) -> RunBookData {
    let emitted = request.emitted;
    let order = crate::gcode::program_order(session, |idx| emitted.contains(&idx));
    // (setup, its toolpaths in program order). A setup with no emitted
    // toolpath and no enabled op that lies between two exported setups
    // (a stock change such as an epoxy pour) is in the scope too.
    let groups: Vec<(Option<SetupId>, Vec<usize>)> = match &order {
        ProgramOrder::OneSetup(indices) => {
            let setup = indices
                .first()
                .and_then(|i| session.find_setup_for_toolpath_index(*i).map(|s| s.id));
            vec![(setup, indices.clone())]
        }
        ProgramOrder::Setups(groups) => groups
            .iter()
            .map(|g| (g.setup, g.toolpaths.clone()))
            .collect(),
    };
    let groups = with_idle_setups(session, groups);

    let mut tools: Vec<ToolCard> = Vec::new();
    let mut setups: Vec<SetupPage> = Vec::new();
    let mut total = CycleTime::NONE;
    let mut prev_tool: Option<Option<ToolId>> = None;
    for (setup_id, indices) in groups {
        let setup = setup_id.and_then(|id| session.list_setups().iter().find(|s| s.id == id));
        let mut page = setup_page(session, setup);
        let mut letter = b'a';
        for idx in indices {
            let Some(tc) = session.toolpath_configs().get(idx) else {
                continue;
            };
            let tool = session.toolpath_tool(tc);
            let tool_id = tool.map(|t| t.id);
            let Some(op) = op_row(session, request, idx) else {
                continue;
            };
            let same = page
                .segments
                .last()
                .is_some_and(|seg: &ToolSegment| seg.tool_id == tool_id);
            if !same {
                let start = match prev_tool {
                    None => ToolStart::First,
                    Some(prev) if prev == tool_id => ToolStart::Kept,
                    Some(_) => ToolStart::Change,
                };
                let card = tool_card_index(&mut tools, tool, session.machine().collet);
                page.segments.push(ToolSegment {
                    letter: char::from(letter),
                    tool: card,
                    tool_id,
                    tool_number: tool.map(|t| t.tool_number),
                    start,
                    ops: Vec::new(),
                    time: CycleTime::NONE,
                    sim: None,
                    file: None,
                });
                letter = letter.saturating_add(1);
            }
            prev_tool = Some(tool_id);
            if let Some(seg) = page.segments.last_mut() {
                seg.time.fold(op.time);
                page.time.fold(op.time);
                total.fold(op.time);
                seg.ops.push(op);
            }
        }
        setups.push(page);
    }

    RunBookData {
        job: job_header(session, request),
        setups,
        tools,
        total,
        warning_groups: warning_groups(request.exported),
        machine_safety: (
            request.exported.machine_safety.len(),
            request
                .exported
                .machine_safety
                .iter()
                .filter(|f| f.severity == crate::export::gcode_validator::Severity::Error)
                .count(),
        ),
        feeds_cautions: request.exported.feeds_cautions.clone(),
        program_file: request.program_file.to_owned(),
        split_note: None,
    }
}

/// Add each setup that holds no enabled toolpath and lies between two
/// setups of `groups` (a stock change, a pour), at its place.
fn with_idle_setups(
    session: &ProjectSession,
    groups: Vec<(Option<SetupId>, Vec<usize>)>,
) -> Vec<(Option<SetupId>, Vec<usize>)> {
    let all = session.list_setups();
    let pos = |id: Option<SetupId>| id.and_then(|id| all.iter().position(|s| s.id == id));
    let positions: Vec<usize> = groups.iter().filter_map(|(id, _)| pos(*id)).collect();
    let (Some(first), Some(last)) = (positions.iter().min(), positions.iter().max()) else {
        return groups;
    };
    let mut out: Vec<(Option<SetupId>, Vec<usize>)> = Vec::new();
    for (i, setup) in all.iter().enumerate() {
        if let Some(group) = groups.iter().find(|(id, _)| *id == Some(setup.id)) {
            out.push(group.clone());
            continue;
        }
        let idle = !setup.toolpath_indices().iter().any(|i| {
            session
                .toolpath_configs()
                .get(*i)
                .is_some_and(|tc| tc.enabled)
        });
        if idle && i > *first && i < *last {
            out.push((Some(setup.id), Vec::new()));
        }
    }
    // The toolpaths of no setup stay at the end.
    out.extend(groups.into_iter().filter(|(id, _)| id.is_none()));
    out
}

fn job_header(session: &ProjectSession, request: &RunBookRequest<'_>) -> JobHeader {
    let stock = session.stock_config();
    JobHeader {
        name: session.name().to_owned(),
        material: stock.material.label(),
        stock_mm: [stock.x, stock.y, stock.box_height()],
        machine: session.machine().name.clone(),
        date: request.date.clone(),
        build: crate::util::build_info::summary(),
        post: session.post_config().format.label().to_owned(),
    }
}

fn setup_page(session: &ProjectSession, setup: Option<&crate::session::SetupData>) -> SetupPage {
    let frame = frame::ProgramFrame::of_setup(session, setup);
    let zero = ZeroHeight::of(&frame.stock_box());
    let pins = session
        .stock_config()
        .alignment_pins
        .iter()
        .enumerate()
        .map(|(i, pin)| {
            format!(
                "Dowel {}: X {:.2}, Y {:.2}, diameter {:.2} mm",
                i + 1,
                pin.at.x(),
                pin.at.y(),
                pin.diameter
            )
        })
        .collect();
    let Some(setup) = setup else {
        return SetupPage {
            id: None,
            number: None,
            name: "Unassigned".to_owned(),
            face_up: crate::compute::transform::FaceUp::default()
                .label()
                .to_owned(),
            rotation: crate::compute::transform::ZRotation::default()
                .label()
                .to_owned(),
            flip: None,
            xy_datum: crate::session::XYDatum::default().label().to_owned(),
            z_datum: crate::session::ZDatum::default().label(),
            zero,
            notes: String::new(),
            clamps: Vec::new(),
            pins,
            pin_lines: Vec::new(),
            stock_changes: Vec::new(),
            segments: Vec::new(),
            time: CycleTime::NONE,
            overview: None,
            top_view: None,
        };
    };
    let clamps = setup
        .obstacles
        .iter()
        .filter(|o| o.enabled)
        .map(|o| obstacle_line(o, &frame))
        .collect();
    let stock_changes = setup
        .stock_changes
        .iter()
        .filter(|c| c.enabled)
        .map(|c| {
            let verb = match c.op {
                crate::compute::stock_change::StockChangeOp::Add => "adds",
                crate::compute::stock_change::StockChangeOp::Remove => "removes",
            };
            format!(
                "{}: {verb} material ({}) before the first op.",
                c.name,
                c.material.label()
            )
        })
        .collect();
    let pin_lines = session
        .pin_setup_notes(setup.id)
        .map(|notes| {
            let mut lines = notes.pin_lines.clone();
            if notes.drills_holes {
                lines.push(format!(
                    "This setup drills the dowel holes {}.",
                    notes.dowel_range
                ));
            }
            lines.extend(notes.seat.iter().map(|s| format!("{s}.")));
            lines.extend(notes.cue.iter().chain(&notes.warning).cloned());
            lines
        })
        .unwrap_or_default();
    // The flip and the number read the setup list of the project, not the
    // pages of this run book: the book of one setup still says that the
    // part turns from the setup before it.
    let position = session.list_setups().iter().position(|s| s.id == setup.id);
    let flip = position
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| session.list_setups().get(i))
        .filter(|prev| prev.face_up != setup.face_up)
        .map(|_| setup.face_up.flip_instruction().to_owned());
    SetupPage {
        id: Some(setup.id),
        number: position.map(|i| i + 1),
        name: setup.name.clone(),
        face_up: setup.face_up.label().to_owned(),
        rotation: setup.z_rotation.label().to_owned(),
        flip,
        xy_datum: setup.datum.xy_method.label().to_owned(),
        z_datum: setup.datum.z_method.label(),
        zero,
        notes: setup.datum.notes.clone(),
        clamps,
        pins,
        pin_lines,
        stock_changes,
        segments: Vec::new(),
        time: CycleTime::NONE,
        overview: None,
        top_view: None,
    }
}

/// One line of an obstacle, in the program frame.
fn obstacle_line(o: &crate::compute::obstacle::Obstacle, frame: &frame::ProgramFrame) -> String {
    use crate::compute::obstacle::ObstacleGeometry;
    let name = if o.name.is_empty() {
        "Obstacle"
    } else {
        o.name.as_str()
    };
    match &o.geometry {
        ObstacleGeometry::Box { min, max } => {
            let a = frame.emission_to_program(crate::geo::P3::new(min[0], min[1], min[2]));
            let b = frame.emission_to_program(crate::geo::P3::new(max[0], max[1], max[2]));
            format!(
                "{name}: box X {:.1} to {:.1}, Y {:.1} to {:.1}, top Z {:.1}",
                a.x, b.x, a.y, b.y, b.z
            )
        }
        ObstacleGeometry::OutlineExtrude { z_top, .. } => {
            let top = frame.emission_to_program(crate::geo::P3::new(0.0, 0.0, *z_top));
            format!("{name}: outline prism, top Z {:.1}", top.z)
        }
        ObstacleGeometry::Model { .. } => format!("{name}: model solid"),
    }
}

fn op_row(session: &ProjectSession, request: &RunBookRequest<'_>, idx: usize) -> Option<OpRow> {
    let tc = session.toolpath_configs().get(idx)?;
    let (distance, feed) = match (session.result_at(idx), tc.operation.feed_rate()) {
        (Some(result), Some(feed)) => (result.stats.cutting_distance, feed),
        _ => (0.0, 0.0),
    };
    let time = crate::session::toolpath_cycle_time(request.sim_trace, tc.id, distance, feed);
    let warnings = request
        .exported
        .warnings
        .iter()
        .filter(|w| w.toolpath == tc.name)
        .filter(|w| w.id != crate::diagnostics::ids::EXPORT_OP_LEFT_OUT)
        .map(|w| format!("{}: {}", w.id, w.face))
        .collect();
    Some(OpRow {
        index: idx,
        id: tc.id,
        name: tc.name.clone(),
        op_label: tc.operation.label().to_owned(),
        time,
        feeds: session.emitted_feeds(idx).map(|f| f.line()),
        rpm: crate::compute::catalog::effective_spindle_rpm(
            &tc.operation,
            session.post_config().spindle_speed,
        ),
        warnings,
    })
}

/// The index of the card of `tool` in `tools`, added at the end when new.
fn tool_card_index(
    tools: &mut Vec<ToolCard>,
    tool: Option<&crate::compute::tool_config::ToolConfig>,
    collet: Option<crate::machine::collet::ColletSpec>,
) -> usize {
    let id = tool.map(|t| t.id);
    if let Some(i) = tools.iter().position(|c| c.id == id) {
        return i;
    }
    tools.push(tool_card(tool, collet));
    tools.len() - 1
}

fn fact_known<T>(fact: &crate::compute::tool_config::ToolFact<T>) -> String {
    use crate::compute::tool_config::ToolFact;
    match fact {
        ToolFact::Stated(_) => "stated".to_owned(),
        ToolFact::Catalogue { source, .. } => format!("catalogue ({source})"),
        ToolFact::Estimated { basis, .. } => format!("estimated ({basis})"),
        ToolFact::Unknown => "unknown".to_owned(),
    }
}

fn mm_fact(label: &'static str, fact: &crate::compute::tool_config::ToolFact<f64>) -> FactRow {
    FactRow {
        label,
        value: fact
            .planning()
            .map_or_else(|| "not stated".to_owned(), |(v, _)| format!("{v:.2} mm")),
        known: fact_known(fact),
    }
}

fn tool_card(
    tool: Option<&crate::compute::tool_config::ToolConfig>,
    collet: Option<crate::machine::collet::ColletSpec>,
) -> ToolCard {
    use crate::compute::tool_config::CentreCutting;
    use crate::compute::tool_config::{BitCutDirection, ToolType};
    let Some(tool) = tool else {
        return ToolCard {
            id: None,
            number: None,
            name: "No tool".to_owned(),
            kind: String::new(),
            facts: Vec::new(),
            notes: Vec::new(),
            profile: None,
        };
    };
    let set = |label: &'static str, value: String| FactRow {
        label,
        value,
        known: "set".to_owned(),
    };
    let mut facts = vec![
        set("Diameter", format!("{:.2} mm", tool.diameter)),
        mm_fact("Flute length", tool.cutting_length_fact()),
        mm_fact("Shank", tool.shank_diameter_fact()),
        mm_fact("Stick-out", tool.stickout_fact()),
        FactRow {
            label: "Flutes",
            value: tool
                .flute_count_fact()
                .planning()
                .map_or_else(|| "not stated".to_owned(), |(n, _)| n.to_string()),
            known: fact_known(tool.flute_count_fact()),
        },
    ];
    match tool.tool_type {
        ToolType::VBit => {
            facts.push(set(
                "Included angle",
                format!("{:.1} deg", tool.included_angle),
            ));
            facts.push(mm_fact("Tip flat", tool.v_tip_diameter_fact()));
        }
        ToolType::TaperedBallNose => {
            facts.push(FactRow {
                label: "Taper (half angle)",
                value: tool
                    .taper_half_angle_fact()
                    .planning()
                    .map_or_else(|| "not stated".to_owned(), |(v, _)| format!("{v:.2} deg")),
                known: fact_known(tool.taper_half_angle_fact()),
            });
        }
        ToolType::BullNose => {
            facts.push(set(
                "Corner radius",
                format!("{:.2} mm", tool.corner_radius),
            ));
        }
        ToolType::EndMill | ToolType::BallNose => {}
    }
    let direction = match tool.cut_direction {
        BitCutDirection::UpCut => "up cut",
        BitCutDirection::DownCut => "down cut",
        BitCutDirection::Compression => "compression",
        BitCutDirection::Straight => "straight flute",
    };
    facts.push(set("Cut direction", direction.to_owned()));
    let centre = match tool.centre_cutting_fact().planning() {
        Some((CentreCutting::Yes, _)) => "yes".to_owned(),
        Some((CentreCutting::No(g), _)) => format!(
            "no (core {:.2} mm, protrusion {:.2} mm)",
            g.centre_core_diameter_mm, g.blade_protrusion_mm
        ),
        None => "not stated".to_owned(),
    };
    facts.push(FactRow {
        label: "Centre cutting",
        value: centre,
        known: fact_known(tool.centre_cutting_fact()),
    });
    ToolCard {
        id: Some(tool.id),
        number: Some(tool.tool_number),
        name: tool.name.clone(),
        kind: tool.tool_type.label().to_owned(),
        facts,
        notes: collet::tool_notes(
            collet,
            tool.shank_diameter_fact().planning().map(|(d, _)| *d),
            tool.diameter,
        ),
        profile: svg::tool_profile(tool),
    }
}

fn warning_groups(exported: &ExportedGcode) -> Vec<WarningGroup> {
    let mut groups: Vec<WarningGroup> = Vec::new();
    for w in &exported.warnings {
        let line = format!("{}: {}", w.toolpath, w.detail);
        if let Some(g) = groups.iter_mut().find(|g| g.id == w.id) {
            g.lines.push(line);
        } else {
            groups.push(WarningGroup {
                id: w.id,
                face: w.face.clone(),
                danger: format!("{:?}", w.danger),
                lines: vec![line],
            });
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::days_to_ymd;

    #[test]
    fn days_to_ymd_reads_known_dates() {
        assert_eq!(days_to_ymd(0), (1970, 1, 1));
        // 2024-01-01 is day 19723 since the epoch.
        assert_eq!(days_to_ymd(19_723), (2024, 1, 1));
    }
}
