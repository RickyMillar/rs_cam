//! The viewport legend: one small chip per active colour encoding, in the
//! bottom-right corner of the 3D view (operator ruling 2026-10-02).
//!
//! The legend reads derived state each frame. It writes its own view state
//! (`OverlayPanelState::legend_collapsed`, `legend_open`) and, through the
//! switches of a chip popover, the overlay rows by `registry::set_overlay`
//! and `registry::toggle_overlay` only. It starts no compute.
//!
//! "Active" means the RENDERED result, not the flag. Three kinds of line
//! exist:
//!
//! - [`RailLine::Scale`] — a scalar encoding with a scale: a gradient or a
//!   set of classes, with units where the data has them.
//! - [`RailLine::Categories`] — a categorical encoding: one entry per
//!   category, with its swatch where a render colour source exists.
//! - [`RailLine::Status`] — a preferred encoding that does not draw its
//!   colours now (computing, failed, or no data). The line says why, so a
//!   plain model or a grey move never reads as a result.
//!
//! # The layout
//!
//! - A [`Chip`] holds the lines of one overlay. It paints a small swatch,
//!   the two end labels of a gradient ([`chip_ends`]) and the short name
//!   with its target (`#n`, `all drawn`, a count). The reach chip also
//!   gives the unreachable share as an upper bound. A chip with a stale or
//!   under-the-floor caveat carries the caution glyph.
//! - A chip is a button (Stage 6 P4). A click opens its popover
//!   ([`POPOVER_AREA_ID`]): the switches of the chip, then the full legend
//!   of each line — the scale, every category and every caveat line. The
//!   "Moves" chip holds the move switches, the "Collisions" chip its check;
//!   every other chip holds one "Hide". One popover shows at a time.
//! - The legend is ONE line. The chips that do not fit fold into one "+n"
//!   chip; its popover lists them.
//! - The legend sits beside the dock when the viewport has the width, and
//!   above the dock when it does not ([`LegendPlacement`]). It never covers
//!   the dock bar or the view cube corner.
//! - One quiet button folds the legend to one `Legend (n)` chip.
//! - The legend has no motion.

use crate::render::colors;
use crate::state::AppState;
use crate::state::viewport::ToolpathColorMode;
use crate::ui::automation;
use crate::ui::components::Button;
use crate::ui::tokens;
use crate::ui::viewport_overlay::DOCK_GUTTER;

use super::live;
use super::panel::{self, COMPUTING_WORD, FAILED_WORD, RowState};
use super::registry::{self, Legend};

// ── the layout ─────────────────────────────────────────────────────────────

/// The egui id of the legend area.
pub const LEGEND_AREA_ID: &str = "viewport_legend";

/// The egui id of the one popover area: the open legend chip popover. The
/// state keeps one chip popover open at a time.
pub const POPOVER_AREA_ID: &str = "viewport_dock_popover";

/// The widest legend.
pub const LEGEND_MAX_WIDTH: f32 = 300.0;

/// The narrowest legend that sits beside the dock. With less room, the
/// legend goes above the dock at its full width.
pub const LEGEND_MIN_WIDTH_BESIDE: f32 = 200.0;

/// The widest legend chip popover.
pub const LEGEND_POPOVER_MAX_WIDTH: f32 = 320.0;

/// The highest share of the viewport height that the legend may take. The
/// legend is one chip row, so it stays far under this bound.
pub const LEGEND_MAX_HEIGHT_FRACTION: f32 = 0.25;

/// The space kept free under the top edge of the viewport for the view
/// cube and its projection toggle (`interaction::view_cube::corner_rect`):
/// the margin, the cube, the gap, the toggle and one more gap.
pub const GIZMO_CLEARANCE: f32 = crate::interaction::view_cube::VIEW_CUBE_MARGIN
    + tokens::VIEW_CUBE_PX
    + tokens::SPACE_2
    + crate::interaction::view_cube::PROJECTION_TOGGLE_HEIGHT
    + tokens::SPACE_2;

/// The text on the collapsed legend chip.
pub const COLLAPSED_WORD: &str = "Legend";

/// The glyph of the button that folds the legend.
pub const FOLD_GLYPH: &str = "\u{25BE}";

/// The height of the swatch on a chip.
const CHIP_SWATCH_HEIGHT: f32 = 8.0;

/// The number of colour samples in a gradient.
const RAMP_SAMPLES: usize = 24;

/// Where the legend goes in one viewport, from the dock rect of this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegendPlacement {
    /// The bottom-right corner of the legend.
    pub anchor: egui::Pos2,
    pub max_width: f32,
    pub max_height: f32,
    /// `true` when the legend sits beside the dock, on the viewport bottom.
    /// `false` when it sits above the dock.
    pub beside_dock: bool,
}

impl LegendPlacement {
    /// The legend is right-aligned in the dock gutter. It goes on the
    /// viewport bottom when at least `LEGEND_MIN_WIDTH_BESIDE` clears the
    /// dock on the right, and above the dock when it does not. Its height
    /// stops under the gizmo clearance.
    pub fn new(viewport: egui::Rect, dock: egui::Rect) -> Self {
        let right = viewport.right() - DOCK_GUTTER;
        let beside_room = right - (dock.right() + tokens::SPACE_3);
        let beside_dock = beside_room >= LEGEND_MIN_WIDTH_BESIDE;
        let max_width = if beside_dock {
            LEGEND_MAX_WIDTH.min(beside_room)
        } else {
            LEGEND_MAX_WIDTH
                .min(viewport.width() - 2.0 * DOCK_GUTTER)
                .max(1.0)
        };
        let bottom = if beside_dock {
            viewport.bottom() - tokens::SPACE_3
        } else {
            dock.top() - tokens::SPACE_2
        };
        let room = (bottom - viewport.top() - GIZMO_CLEARANCE).max(0.0);
        Self {
            anchor: egui::pos2(right, bottom),
            max_width,
            max_height: (viewport.height() * LEGEND_MAX_HEIGHT_FRACTION).min(room),
            beside_dock,
        }
    }
}

// ── the lines ──────────────────────────────────────────────────────────────

/// One block of the rail.
#[derive(Debug, Clone, PartialEq)]
pub enum RailLine {
    /// A scalar encoding with a scale legend.
    Scale(Legend),
    /// A categorical encoding with one entry per category.
    Categories(Categories),
    /// A preferred encoding that does not draw its colours now.
    Status(StatusLine),
}

impl RailLine {
    /// Is the line the legend of a colour on screen? A status line is not:
    /// it says why a colour is NOT on screen.
    pub fn is_encoding(&self) -> bool {
        matches!(self, Self::Scale(_) | Self::Categories(_))
    }

    /// A stable key for the encoding: the registry id of a scale legend,
    /// the name of a categorical one, `status` for a status line.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Scale(legend) => legend_row(legend),
            Self::Categories(kind) => kind.name(),
            Self::Status(_) => "status",
        }
    }
}

/// The name that the rail draws for `line`, with its target.
pub fn line_name(state: &AppState, line: &RailLine) -> String {
    match line {
        RailLine::Scale(legend) => scale_name(state, legend),
        RailLine::Categories(kind) => categories_name(state, *kind),
        RailLine::Status(status) => status.name.clone(),
    }
}

/// The categorical encodings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Categories {
    /// The per-toolpath palette colour of the drawn toolpaths.
    ToolpathPalette,
    /// Cut, rapid and span-kind colours in Palette move colour.
    Moves,
    /// The entry-path preview of the selected toolpath.
    EntryMarkers,
    /// The five Z planes of the selected toolpath.
    HeightPlanes,
    /// The collision markers and their density ramp.
    Collisions,
    /// The By Area regions of the selected 3D Rough, one colour each.
    AreaRegions,
    /// S5: the materials of the simulated stock, one colour each.
    StockMaterials,
    /// P4.4: the selection states of the drawing of the selected toolpath,
    /// the open path ends and the boundary outline.
    Selection,
}

impl Categories {
    /// The name the rail draws before the target.
    pub fn name(self) -> &'static str {
        match self {
            Self::ToolpathPalette => "Toolpaths",
            Self::Moves => "Moves",
            Self::EntryMarkers => "Entry markers",
            Self::HeightPlanes => "Height planes",
            Self::Collisions => "Collisions",
            Self::AreaRegions => "By Area regions",
            Self::StockMaterials => "Stock materials",
            Self::Selection => "Selection",
        }
    }
}

/// How a status line is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Muted,
    Caution,
    Danger,
}

/// A preferred encoding that does not draw its colours now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
    /// The legend name with its target: `Reach · #12`.
    pub name: String,
    pub glyph: &'static str,
    /// What the operator sees instead, and why.
    pub text: String,
    pub tone: StatusTone,
    /// The key of the [`Chip`] that holds the line.
    pub chip: &'static str,
}

/// Is the row switched on AND able to draw now?
fn ready_on(state: &AppState, id: &str) -> bool {
    registry::row(id).is_some_and(|r| (r.get)(state) && r.precondition(state).is_ready())
}

/// Is the row's flag on?
fn flag_on(state: &AppState, id: &str) -> bool {
    registry::row(id).is_some_and(|r| (r.get)(state))
}

fn row_state(state: &AppState, id: &str) -> Option<RowState> {
    registry::row(id).map(|row| RowState::of(state, row))
}

/// `#n` for the selected toolpath, or `none`.
fn selected_tag(state: &AppState) -> String {
    live::selected_toolpath(state)
        .map_or_else(|| "none".to_owned(), |id| live::toolpath_tag(state, id))
}

/// The target word of a move legend: `#n` with `Paths: Selected`,
/// `all drawn` with `Paths: All`.
fn moves_target(state: &AppState) -> String {
    if state.viewport.show_all_toolpaths {
        "all drawn".to_owned()
    } else {
        selected_tag(state)
    }
}

/// The number of collision markers the viewport draws.
fn collision_count(state: &AppState) -> usize {
    state
        .simulation
        .checks
        .collision_report
        .as_ref()
        .map_or(0, |report| report.collisions.len())
}

/// A status line for a flagged row that computes or failed.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: RowState::Computing, RowState::Failed)"
)]
fn live_status(
    state: &AppState,
    id: &str,
    chip: &'static str,
    name: String,
    instead: &str,
) -> Option<StatusLine> {
    match row_state(state, id)? {
        RowState::Computing { .. } => Some(StatusLine {
            name,
            glyph: super::panel::GLYPH_COMPUTING,
            text: format!("{COMPUTING_WORD} {instead} until it is done"),
            tone: StatusTone::Muted,
            chip,
        }),
        RowState::Failed { .. } => Some(StatusLine {
            name,
            glyph: tokens::GLYPH_DANGER,
            text: format!("{FAILED_WORD} \u{2014} {instead}"),
            tone: StatusTone::Danger,
            chip,
        }),
        _ => None,
    }
}

/// Every rail line, in rail order.
pub fn active_lines(state: &AppState) -> Vec<RailLine> {
    let legends = registry::active_legends(state);
    let has_legend = |wanted: fn(&Legend) -> bool| legends.iter().any(wanted);
    let mut status = Vec::new();

    // The model surface: a preferred colour source that has no colours on
    // screen yet says so (MOCKUPS §5 and §9, G2).
    if flag_on(state, "reach_map") && !has_legend(|l| matches!(l, Legend::Reach(_))) {
        status.extend(live_status(
            state,
            "reach_map",
            "reach",
            format!("Reach \u{00B7} {}", selected_tag(state)),
            "the model draws plain",
        ));
    }
    if flag_on(state, "rest_heatmap") && !has_legend(|l| matches!(l, Legend::RestHeatmap(..))) {
        status.extend(live_status(
            state,
            "rest_heatmap",
            "rest",
            format!("Rest \u{00B7} {}", selected_tag(state)),
            "the model draws plain",
        ));
    }
    // Two modes that paint a substitute colour without their data
    // (inventory §2.3, items 3 and 4). The renderer is not in this file;
    // the rail says what the operator sees.
    if flag_on(state, "stock_colour_deviation")
        && registry::sim_stock_drawn(state)
        && state.simulation.playback.display_deviations.is_none()
    {
        status.push(StatusLine {
            name: "Stock deviation".to_owned(),
            glyph: tokens::GLYPH_UNKNOWN,
            text: "no deviation data \u{2014} the stock draws in a plain colour; run a simulation"
                .to_owned(),
            tone: StatusTone::Muted,
            chip: "deviation",
        });
    }
    // F4 (render review 2026-10-09): the deviations belong to the final
    // stock mesh only. Away from it, the stock draws plain; say so.
    if flag_on(state, "stock_colour_deviation")
        && registry::sim_stock_drawn(state)
        && state.simulation.playback.display_deviations.is_some()
        && !state.simulation.playback.deviations_fit_display()
    {
        status.push(StatusLine {
            name: "Stock deviation".to_owned(),
            glyph: tokens::GLYPH_UNKNOWN,
            text: concat!(
                "shows on the final stock only \u{2014} the stock draws in a plain colour; ",
                "move the playhead to the end and pause"
            )
            .to_owned(),
            tone: StatusTone::Muted,
            chip: "deviation",
        });
    }
    if flag_on(state, "move_colour_advance_per_tooth")
        && state.viewport.show_cutting
        && registry::any_toolpath_drawn(state)
        && !state.simulation.has_results()
    {
        status.push(StatusLine {
            name: format!(
                "Move colour: Advance / tooth \u{00B7} {}",
                moves_target(state)
            ),
            glyph: tokens::GLYPH_UNKNOWN,
            text: "needs a simulation \u{2014} the moves draw grey".to_owned(),
            tone: StatusTone::Muted,
            chip: MOVES_CHIP,
        });
    }

    let mut out: Vec<RailLine> = legends.into_iter().map(RailLine::Scale).collect();
    let drawn = registry::any_toolpath_drawn(state);
    let palette = matches!(
        state.viewport.toolpath_color_mode,
        ToolpathColorMode::Normal
    );
    if drawn && palette && (ready_on(state, "cutting_moves") || ready_on(state, "rapids")) {
        out.push(RailLine::Categories(Categories::ToolpathPalette));
        out.push(RailLine::Categories(Categories::Moves));
    }
    let selected = live::selected_toolpath(state).is_some();
    if drawn && selected && ready_on(state, "entry_markers") {
        out.push(RailLine::Categories(Categories::EntryMarkers));
    }
    // Live look round 3: the legend names what draws, the row or the
    // Heights tab (`height_planes_drawn`).
    if crate::state::viewport::height_planes_drawn(state) {
        out.push(RailLine::Categories(Categories::HeightPlanes));
    }
    if ready_on(state, "collisions") && collision_count(state) > 0 {
        out.push(RailLine::Categories(Categories::Collisions));
    }
    if registry::area_regions_drawn(state) {
        out.push(RailLine::Categories(Categories::AreaRegions));
    }
    if stock_draws_materials(state) && !state.session().stock_material_legend().is_empty() {
        out.push(RailLine::Categories(Categories::StockMaterials));
    }
    if ready_on(state, "selection_states")
        || ready_on(state, "open_path_ends")
        || ready_on(state, "boundary_outline")
    {
        out.push(RailLine::Categories(Categories::Selection));
    }
    out.extend(status.into_iter().map(RailLine::Status));
    out
}

/// S5: the simulated stock is drawn in its plain colours, which show the
/// material of each vertex (`app::gpu_upload::compute_sim_colors`). The
/// height colours and the deviation colours hide the materials.
fn stock_draws_materials(state: &AppState) -> bool {
    use crate::state::simulation::StockVizMode;
    registry::sim_stock_drawn(state)
        && match state.simulation.stock_viz_mode {
            StockVizMode::Solid => true,
            StockVizMode::Deviation => !state.simulation.playback.deviations_fit_display(),
            StockVizMode::ByHeight => false,
        }
}

// ── drawing ────────────────────────────────────────────────────────────────

/// The short text on the chip of `line`: the name with its target, and for
/// the reach map the unreachable share as an upper bound. The grid's bias is
/// non-negative, so the true share is AT OR BELOW the figure; the chip
/// popover gives the full sentence.
pub fn chip_text(state: &AppState, line: &RailLine) -> String {
    let name = line_name(state, line);
    match line {
        RailLine::Scale(Legend::Reach(_)) => match state.gui.reach_overlay.ready_map() {
            Some(map) if map.is_measured() => format!(
                "{name} \u{00B7} \u{2264} {:.1} % unreachable",
                map.unreachable_pct()
            ),
            Some(_) => format!("{name} \u{00B7} not measured"),
            None => name,
        },
        RailLine::Scale(_) | RailLine::Categories(_) | RailLine::Status(_) => name,
    }
}

/// Every caveat line of `line`, in the order the chip popover draws them.
/// A status line gives its reason here.
pub fn caveat_lines(state: &AppState, line: &RailLine) -> Vec<(String, egui::Color32)> {
    let mut caveats = Caveats::default();
    match line {
        RailLine::Scale(legend) => {
            scale_caveats(state, *legend, &mut caveats);
            live_caveat(state, legend, &mut caveats);
        }
        RailLine::Categories(kind) => categories_caveats(state, *kind, &mut caveats),
        RailLine::Status(status) => caveats.push(
            format!("{} {}", status.glyph, status.text),
            status_colour(status.tone),
        ),
    }
    caveats.lines
}

// ── the chips ──────────────────────────────────────────────────────────────

/// The key of the "Moves" chip. It holds the move switches.
pub const MOVES_CHIP: &str = "moves";

/// The key of the "Collisions" chip. It holds the `collisions` check.
pub const COLLISIONS_CHIP: &str = "collisions";

/// The key of the "+n" chip that holds the chips that do not fit the one
/// line of the legend.
pub const FOLDED_CHIP: &str = "folded";

/// The rows that the "Hide" of a chip switches off, by chip key. A radio
/// row goes back to the plain choice of its surface
/// (`registry::toggle_overlay`). The "Moves" and "Collisions" chips have
/// their own checks, so they have no "Hide".
const HIDE_ROWS: [(&str, &[&str]); 9] = [
    ("reach", &["reach_map"]),
    ("rest", &["rest_heatmap"]),
    ("tier_map", &["tier_map"]),
    ("area_regions", &["area_regions"]),
    ("height_planes", &["height_planes"]),
    ("deviation", &["stock_colour_deviation"]),
    ("by_height", &["stock_colour_by_height"]),
    (
        "selection",
        &["selection_states", "open_path_ends", "boundary_outline"],
    ),
    ("stock_materials", &["simulated_stock"]),
];

/// The move colour rows of the "Colour" choice, with the word of each.
const MOVE_COLOUR_ROWS: [(&str, &str); 3] = [
    ("move_colour_palette", "Palette"),
    ("move_colour_engagement", "Engagement"),
    ("move_colour_advance_per_tooth", "Advance per tooth"),
];

/// The span rows, with the short word of each chip and its swatch colour.
/// They change the Palette colours only. `None` is the dressup colour: the
/// toolpath colour, lighter (`mirrored::dressup_rgb`).
const SPAN_ROWS: [(&str, &str, Option<[f32; 3]>); 4] = [
    ("span_entry", "Entry", Some(mirrored::SPAN_ENTRY_RGB)),
    (
        "span_lead_out",
        "Lead-out",
        Some(mirrored::SPAN_LEAD_OUT_RGB),
    ),
    (
        "span_link_bridge",
        "Link bridge",
        Some(mirrored::SPAN_LINK_BRIDGE_RGB),
    ),
    ("span_dressup", "Dressup", None),
];

/// One chip of the legend: a switch that also shows its key (Stage 6 P4).
/// A chip holds the rail lines of one overlay. With Cutting moves and Rapids
/// both off, the "Moves" chip stays and paints dim, so its switches stay in
/// reach (ruling L5).
#[derive(Debug, Clone, PartialEq)]
pub struct Chip {
    /// The stable key. `legend.chip.<key>` is the automation id.
    pub key: &'static str,
    /// The rail lines of the chip, in rail order.
    pub lines: Vec<RailLine>,
    /// True for the "Moves" chip with Cutting moves and Rapids both off,
    /// and for a chip with no line on screen.
    pub dim: bool,
}

impl Chip {
    /// True when the chip paints dim (ruling L5).
    pub fn is_dim(&self) -> bool {
        self.dim || self.lines.is_empty()
    }
}

/// The chip that holds `line`.
fn chip_key(line: &RailLine) -> &'static str {
    match line {
        RailLine::Scale(legend) => match legend {
            Legend::RestHeatmap(..) => "rest",
            Legend::Reach(_) => "reach",
            Legend::TierMap(_) => "tier_map",
            Legend::Deviation => "deviation",
            Legend::ByHeight => "by_height",
            Legend::Engagement | Legend::AdvancePerTooth => MOVES_CHIP,
        },
        RailLine::Categories(kind) => match kind {
            Categories::ToolpathPalette | Categories::Moves | Categories::EntryMarkers => {
                MOVES_CHIP
            }
            Categories::HeightPlanes => "height_planes",
            Categories::Collisions => COLLISIONS_CHIP,
            Categories::AreaRegions => "area_regions",
            Categories::StockMaterials => "stock_materials",
            Categories::Selection => "selection",
        },
        RailLine::Status(status) => status.chip,
    }
}

/// Can a toolpath result draw in this workspace? Then the "Moves" chip
/// shows, also with Cutting moves and Rapids both off (ruling L5).
fn moves_can_draw(state: &AppState) -> bool {
    registry::row("cutting_moves")
        .is_some_and(|row| row.listed_in(state.workspace) && row.precondition(state).is_ready())
}

/// Every chip, in legend order (lead ruling L8): the chips that paint a
/// scale first, in rail order, then the "Moves" chip, then the other chips
/// in rail order. The first chip never folds, so a scale stays on the
/// legend line while one draws (F19).
pub fn active_chips(state: &AppState) -> Vec<Chip> {
    let mut chips: Vec<Chip> = Vec::new();
    if moves_can_draw(state) {
        chips.push(Chip {
            key: MOVES_CHIP,
            lines: Vec::new(),
            dim: !(ready_on(state, "cutting_moves") || ready_on(state, "rapids")),
        });
    }
    for line in active_lines(state) {
        let key = chip_key(&line);
        match chips.iter_mut().find(|chip| chip.key == key) {
            Some(chip) => chip.lines.push(line),
            None => chips.push(Chip {
                key,
                lines: vec![line],
                dim: false,
            }),
        }
    }
    // A stable sort keeps the rail order inside each class.
    chips.sort_by_key(|chip| {
        let scale = chip.lines.iter().any(|line| match line {
            RailLine::Scale(legend) => chip_ends(state, legend).is_some(),
            RailLine::Categories(_) | RailLine::Status(_) => false,
        });
        match (scale, chip.key == MOVES_CHIP) {
            (true, _) => 0_u8,
            (false, true) => 1,
            (false, false) => 2,
        }
    });
    chips
}

/// The text on `chip`: the name with its target.
pub fn chip_label(state: &AppState, chip: &Chip) -> String {
    if chip.key == MOVES_CHIP {
        return format!(
            "{} \u{00B7} {}",
            Categories::Moves.name(),
            moves_target(state)
        );
    }
    chip.lines
        .first()
        .map_or_else(String::new, |line| chip_text(state, line))
}

/// The two end labels that the chip of `legend` paints beside its swatch
/// (F19). They come from the gradient labels of [`scale_key`], the source
/// of the full key, through one shortening rule ([`short_end`]). A legend
/// with no two-ended gradient on its chip gives `None`: Reach (its chip
/// text gives the unreachable share), the tier map and advance per tooth
/// (classes).
pub fn chip_ends(state: &AppState, legend: &Legend) -> Option<(String, String)> {
    match legend {
        Legend::Reach(_) | Legend::TierMap(_) | Legend::AdvancePerTooth => None,
        Legend::RestHeatmap(..) | Legend::Deviation | Legend::ByHeight | Legend::Engagement => {
            match scale_key(state, *legend) {
                Key::Ramp { left, right, .. } => Some((short_end(&left), short_end(&right))),
                Key::Entries(_) => None,
            }
        }
    }
}

/// The short form of one gradient label: the first number (a digit, or a
/// sign and a digit) and its unit (`mm` or `%`) when the unit follows it.
/// A label with no number stays whole ("low", "high").
fn short_end(label: &str) -> String {
    let is_number = |word: &str| {
        let mut chars = word.chars();
        match chars.next() {
            Some(first) if first.is_ascii_digit() => true,
            Some('+' | '-' | '\u{2212}') => chars.next().is_some_and(|c| c.is_ascii_digit()),
            Some(_) | None => false,
        }
    };
    let words: Vec<&str> = label.split_whitespace().collect();
    let Some(at) = words.iter().position(|word| is_number(word)) else {
        return label.to_owned();
    };
    let number = words.get(at).copied().unwrap_or(label);
    match words
        .get(at + 1)
        .filter(|unit| matches!(**unit, "mm" | "%"))
    {
        Some(unit) => format!("{number} {unit}"),
        None => number.to_owned(),
    }
}

/// The egui id of the chip with the key `key`. The key is stable from frame
/// to frame.
pub fn chip_id(key: &str) -> egui::Id {
    egui::Id::new(("viewport_legend_chip", key))
}

/// Close the open legend chip popover when a click lands outside it and
/// outside the legend. Returns `true` when it closed it. The rects are
/// those of the frame before, the frame that the operator saw. The click
/// still reaches whatever is under it; the viewport does not select with it
/// (`DockOutcome`).
pub fn close_on_outside_click(ctx: &egui::Context, state: &mut AppState) -> bool {
    if state.overlays.legend_open.is_none() {
        return false;
    }
    let (clicked, pos) = ctx.input(|i| (i.pointer.any_click(), i.pointer.interact_pos()));
    let Some(pos) = pos.filter(|_| clicked) else {
        return false;
    };
    let inside = ctx.memory(|m| {
        [LEGEND_AREA_ID, POPOVER_AREA_ID].iter().any(|id| {
            m.area_rect(egui::Id::new(*id))
                .is_some_and(|r| r.contains(pos))
        })
    });
    if inside {
        return false;
    }
    state.overlays.legend_open = None;
    true
}

/// What the operator did on the legend this frame.
#[derive(Default)]
struct LegendClicks {
    /// The chip that was clicked.
    chip: Option<&'static str>,
    /// The fold button or the folded chip was clicked.
    fold: Option<bool>,
    /// The rect of each chip drawn, by key.
    rects: Vec<(&'static str, egui::Rect)>,
}

/// Draw the legend when at least one chip is active, beside or above the
/// dock rect `dock` of this frame. Returns the legend rect when it drew.
///
/// The legend is ONE line. The chips that do not fit fold into one "+n"
/// chip. A click on a chip opens its popover above the legend; one popover
/// shows at a time ([`POPOVER_AREA_ID`]).
pub fn draw(
    ctx: &egui::Context,
    state: &mut AppState,
    viewport: egui::Rect,
    dock: egui::Rect,
) -> Option<egui::Rect> {
    let chips = active_chips(state);
    if chips.is_empty() {
        state.overlays.legend_open = None;
        return None;
    }
    let place = LegendPlacement::new(viewport, dock);
    let collapsed = state.overlays.legend_collapsed;
    let open = state.overlays.legend_open;
    let mut shown_count = chips.len();
    let shown: &AppState = state;
    let area = egui::Area::new(egui::Id::new(LEGEND_AREA_ID))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(place.anchor)
        .constrain_to(viewport)
        .show(ctx, |ui| {
            let _scope = automation::Scope::enter(ui.ctx(), "legend");
            let mut clicks = LegendClicks::default();
            ui.set_max_width(place.max_width);
            egui::Frame::default()
                .fill(tokens::SURFACE_OVERLAY)
                .stroke(egui::Stroke::new(1.0, tokens::HAIRLINE))
                .corner_radius(tokens::RADIUS_MD)
                .inner_margin(egui::Margin::same(tokens::SPACE_2 as i8))
                .show(ui, |ui| {
                    if collapsed {
                        let text = format!("{COLLAPSED_WORD} ({})", chips.len());
                        if ui
                            .add(Button::quiet(text))
                            .on_hover_text("Show the legend: one chip for each colour on screen")
                            .clicked()
                        {
                            clicks.fold = Some(false);
                        }
                        return;
                    }
                    // The width comes from the chips of THIS frame, not from
                    // the area size of the frame before. The frame adds its
                    // margin and a 1 pt stroke on each side.
                    let inner = place.max_width - 2.0 * tokens::SPACE_2 - 2.0;
                    let gap = tokens::SPACE_2;
                    let fold_width = ui
                        .painter()
                        .layout_no_wrap(
                            FOLD_GLYPH.to_owned(),
                            egui::TextStyle::Button.resolve(ui.style()),
                            tokens::TEXT_BODY,
                        )
                        .size()
                        .x
                        + 2.0 * ui.spacing().button_padding.x;
                    let plus = plain_chip(ui, FOLDED_CHIP, format!("+{}", chips.len()));
                    // The first chip always shows; it truncates so that the
                    // "+n" chip and the fold button fit beside it.
                    let chip_width = (inner - fold_width - plus.size.x - 2.0 * gap).max(1.0);
                    let mut layouts: Vec<ChipLayout> = chips
                        .iter()
                        .map(|chip| chip_layout(ui, shown, chip, chip_width))
                        .collect();
                    while shown_count > 1 {
                        let used: f32 = layouts
                            .iter()
                            .take(shown_count)
                            .map(|chip| chip.size.x + gap)
                            .sum();
                        let fold = if shown_count < layouts.len() {
                            plus.size.x + gap
                        } else {
                            0.0
                        };
                        if used + fold + fold_width <= inner {
                            break;
                        }
                        shown_count -= 1;
                    }
                    layouts.truncate(shown_count);
                    if shown_count < chips.len() {
                        layouts.push(plain_chip(
                            ui,
                            FOLDED_CHIP,
                            format!("+{}", chips.len() - shown_count),
                        ));
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                        for layout in layouts {
                            let key = layout.key;
                            let label = layout.label.clone();
                            let is_open = open == Some(key)
                                || (key == FOLDED_CHIP
                                    && open.is_some_and(|open| {
                                        chips.iter().skip(shown_count).any(|chip| chip.key == open)
                                    }));
                            let response = paint_chip(ui, layout, is_open)
                                .on_hover_text(format!("{label}: click for its key and switches"));
                            automation::record_in(
                                ui.ctx(),
                                &format!("chip.{key}"),
                                automation::WidgetKind::Button,
                                &response,
                                &label,
                                Some(is_open),
                            );
                            if response.clicked() {
                                clicks.chip = Some(key);
                            }
                            clicks.rects.push((key, response.rect));
                        }
                        if ui
                            .add(Button::quiet(FOLD_GLYPH))
                            .on_hover_text("Fold the legend to one chip")
                            .clicked()
                        {
                            clicks.fold = Some(true);
                        }
                    });
                });
            clicks
        });
    let rect = area.response.rect;
    let clicks = area.inner;
    if let Some(fold) = clicks.fold {
        state.overlays.legend_collapsed = fold;
        state.overlays.legend_open = None;
    }
    if let Some(key) = clicks.chip {
        state.overlays.toggle_legend(key);
    }
    let Some(open) = state.overlays.legend_open else {
        return Some(rect);
    };
    let folded: Vec<&'static str> = chips
        .iter()
        .skip(shown_count)
        .map(|chip| chip.key)
        .collect();
    let anchor_key = if folded.contains(&open) {
        FOLDED_CHIP
    } else {
        open
    };
    match clicks
        .rects
        .iter()
        .find(|(key, _)| *key == anchor_key)
        .map(|(_, anchor)| *anchor)
    {
        Some(anchor) => {
            let at = PopoverPlace {
                viewport,
                legend: rect,
                anchor,
            };
            draw_popover(ctx, state, &chips, open, &folded, at);
        }
        // The chip went away (its layer went off): the popover closes too.
        None => state.overlays.legend_open = None,
    }
    Some(rect)
}

/// The rects that place a legend popover.
#[derive(Debug, Clone, Copy)]
struct PopoverPlace {
    viewport: egui::Rect,
    /// The legend frame.
    legend: egui::Rect,
    /// The chip that opened the popover.
    anchor: egui::Rect,
}

/// The popover of the chip `open`, above its chip: the switches, then the
/// full key and every caveat. For the "+n" chip, the list of the folded
/// chips.
fn draw_popover(
    ctx: &egui::Context,
    state: &mut AppState,
    chips: &[Chip],
    open: &'static str,
    folded: &[&'static str],
    at: PopoverPlace,
) {
    let width = LEGEND_POPOVER_MAX_WIDTH
        .min(at.viewport.width() - 2.0 * DOCK_GUTTER)
        .max(1.0);
    let bottom = at.legend.top() - tokens::SPACE_2;
    // The popover never grows above the viewport top: the content scrolls
    // inside the frame. The frame margin and its stroke are taken off.
    let frame_extra = 2.0 * tokens::SPACE_3 + 2.0;
    let max_height =
        (bottom - at.viewport.top() - tokens::SPACE_3 - frame_extra).max(tokens::ROW_ACTION);
    let right = at
        .anchor
        .right()
        .max(at.viewport.left() + DOCK_GUTTER + width)
        .min(at.viewport.right() - DOCK_GUTTER);
    egui::Area::new(egui::Id::new(POPOVER_AREA_ID))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(egui::pos2(right, bottom))
        .constrain_to(at.viewport)
        .show(ctx, |ui| {
            egui::Frame::default()
                .fill(tokens::SURFACE_OVERLAY)
                .stroke(egui::Stroke::new(1.0, tokens::HAIRLINE))
                .corner_radius(tokens::RADIUS_MD)
                .shadow(tokens::SHADOW_OVERLAY)
                .inner_margin(egui::Margin::same(tokens::SPACE_3 as i8))
                .show(ui, |ui| {
                    ui.set_width(width - frame_extra);
                    // Lead item 2 (Stage 6 P6): the scroll area takes at
                    // most the height that the area had in the last frame
                    // (400 pt, `Spacing::default_area_size`, in the first
                    // frame). So a popover that is taller than that, or
                    // taller than the last popover, cut its last line.
                    // This gives the scroll area the full room again.
                    ui.set_max_height(max_height);
                    egui::ScrollArea::vertical()
                        .id_salt("viewport_legend_popover_scroll")
                        .max_height(max_height)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = tokens::SPACE_1;
                            let _scope =
                                automation::Scope::enter(ui.ctx(), &format!("legend.{open}"));
                            if open == FOLDED_CHIP {
                                folded_list(ui, state, chips, folded);
                            } else if let Some(chip) = chips.iter().find(|chip| chip.key == open) {
                                chip_popover(ui, state, chip);
                            }
                        });
                });
        });
}

/// The list of the folded chips. A click on one opens its own popover.
fn folded_list(ui: &mut egui::Ui, state: &mut AppState, chips: &[Chip], folded: &[&'static str]) {
    for chip in chips.iter().filter(|chip| folded.contains(&chip.key)) {
        let label = chip_label(state, chip);
        let response = ui.add(Button::quiet(label.clone()));
        automation::record_in(
            ui.ctx(),
            chip.key,
            automation::WidgetKind::Button,
            &response,
            &label,
            None,
        );
        if response.clicked() {
            state.overlays.legend_open = Some(chip.key);
        }
    }
}

/// The content of one chip popover: its switches, then the key and the
/// caveats of each line of the chip.
fn chip_popover(ui: &mut egui::Ui, state: &mut AppState, chip: &Chip) {
    match chip.key {
        MOVES_CHIP => moves_switches(ui, state),
        COLLISIONS_CHIP => switch(ui, state, "collisions"),
        key => hide_button(ui, state, key),
    }
    if chip.lines.is_empty() {
        return;
    }
    ui.separator();
    let shown: &AppState = state;
    for line in &chip.lines {
        name_label(ui, &line_name(shown, line));
        if let Some(key) = line_key(shown, line) {
            draw_key(ui, &key);
        }
        for (text, colour) in caveat_lines(shown, line) {
            ui.label(caption(text, colour));
        }
    }
}

/// One check of the registry row `id`, when the row applies in this
/// workspace. It writes through `registry::set_overlay`.
fn switch(ui: &mut egui::Ui, state: &mut AppState, id: &str) {
    if let Some(row) = registry::row(id).filter(|row| row.listed_in(state.workspace)) {
        panel::draw_control(ui, state, row, row.label);
    }
}

/// The switches of the "Moves" chip: Cutting moves, Rapids, the Colour
/// choice, the span chips (Palette only), Entry markers and the
/// tool-profile ghost.
fn moves_switches(ui: &mut egui::Ui, state: &mut AppState) {
    switch(ui, state, "cutting_moves");
    switch(ui, state, "rapids");
    move_colour_choice(ui, state);
    if matches!(
        state.viewport.toolpath_color_mode,
        ToolpathColorMode::Normal
    ) {
        span_chips(ui, state);
    }
    switch(ui, state, "entry_markers");
    switch(ui, state, "tool_profile_ghost");
}

/// Lead item 1 (Stage 6 P6): the four span rows are ONE line of switch
/// chips under the Colour choice. Each chip is the swatch of its span
/// colour and the short word, so the key of the "Moves" line does not
/// repeat them. A chip records as its row id (`legend.moves.span_entry`).
fn span_chips(ui: &mut egui::Ui, state: &mut AppState) {
    let base = legend_base_colour(state);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tokens::SPACE_1;
        for (id, word, colour) in SPAN_ROWS {
            let Some(row) = registry::row(id).filter(|row| row.listed_in(state.workspace)) else {
                continue;
            };
            let colour = colour.or_else(|| base.map(mirrored::dressup_rgb));
            span_chip(ui, state, row, word, colour);
        }
    });
}

/// One span chip: a selectable frame with the swatch and the word. A click
/// switches the row through `registry::set_overlay`. A row that cannot draw
/// is disabled, and its hover gives the reason.
fn span_chip(
    ui: &mut egui::Ui,
    state: &mut AppState,
    row: &'static registry::OverlayRow,
    word: &str,
    colour: Option<[f32; 3]>,
) {
    const SWATCH: egui::Vec2 = egui::vec2(12.0, 10.0);
    let ready = RowState::of(state, row).is_ready();
    let on = (row.get)(state);
    let hover = panel::row_hover(state, row);
    let response = ui
        .add_enabled_ui(ready, |ui| {
            let galley = egui::WidgetText::from(caption(word, tokens::TEXT_BODY)).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Button,
            );
            let pad = ui.spacing().button_padding;
            let size = egui::vec2(
                2.0 * pad.x + SWATCH.x + tokens::SPACE_1 + galley.size().x,
                (galley.size().y.max(SWATCH.y) + 2.0 * pad.y).max(ui.spacing().interact_size.y),
            );
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), on, word)
            });
            if ui.is_rect_visible(rect) {
                let visuals = ui.style().interact_selectable(&response, on);
                let painter = ui.painter();
                painter.rect(
                    rect,
                    visuals.corner_radius,
                    visuals.weak_bg_fill,
                    visuals.bg_stroke,
                    egui::StrokeKind::Inside,
                );
                let swatch = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + pad.x, rect.center().y - SWATCH.y / 2.0),
                    SWATCH,
                );
                match colour {
                    Some(rgb) => {
                        let fill = tokens::from_linear_rgb(rgb);
                        let fill = if on { fill } else { fill.gamma_multiply(0.35) };
                        painter.rect_filled(swatch, 0.0, fill);
                    }
                    None => {
                        painter.rect_stroke(
                            swatch,
                            0.0,
                            egui::Stroke::new(1.0, tokens::HAIRLINE),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                let text_pos = egui::pos2(
                    swatch.right() + tokens::SPACE_1,
                    rect.center().y - galley.size().y / 2.0,
                );
                painter.galley(text_pos, galley, visuals.text_color());
            }
            response
        })
        .inner;
    automation::record_in(
        ui.ctx(),
        row.id,
        automation::WidgetKind::Button,
        &response,
        word,
        Some(on),
    );
    let response = response
        .on_hover_text(hover.clone())
        .on_disabled_hover_text(hover);
    if response.clicked() {
        registry::set_overlay(state, row, !on);
    }
}

/// The "Colour" choice of the moves (`panel::colour_choice`).
fn move_colour_choice(ui: &mut egui::Ui, state: &mut AppState) {
    panel::colour_choice(
        ui,
        state,
        "Colour",
        "legend_moves_colour",
        "The colour of the moves.",
        &MOVE_COLOUR_ROWS,
    );
}

/// The one "Hide" of a chip whose choice lives in its home. It switches
/// the rows of the chip off; it draws nothing when none of them is on
/// (the Heights tab draws the planes without the row, for example).
fn hide_button(ui: &mut egui::Ui, state: &mut AppState, key: &str) {
    let rows: Vec<&'static registry::OverlayRow> = HIDE_ROWS
        .iter()
        .filter(|(chip, _)| *chip == key)
        .flat_map(|(_, ids)| ids.iter())
        .filter_map(|id| registry::row(id))
        .filter(|row| (row.get)(state))
        .collect();
    if rows.is_empty() {
        return;
    }
    let names: Vec<&str> = rows.iter().map(|row| row.label).collect();
    let response = ui
        .add(Button::new("Hide"))
        .on_hover_text(format!("Switch off: {}", names.join(", ")));
    automation::record_in(
        ui.ctx(),
        "hide",
        automation::WidgetKind::Button,
        &response,
        "Hide",
        None,
    );
    if response.clicked() {
        for row in rows {
            registry::toggle_overlay(state, row);
        }
        state.overlays.legend_open = None;
    }
}

/// The width of one single-colour cell in a chip swatch.
const SWATCH_CELL: f32 = 5.0;

/// The width of the gradient part of a chip swatch.
const SWATCH_RAMP: f32 = 18.0;

/// The swatch on a chip: cells side by side, each `(colour, width)`. It
/// shows EVERY colour its overlay draws: each single colour as a cell, and
/// a gradient as a strip of its samples.
enum Swatch {
    None,
    Cells(Vec<(egui::Color32, f32)>),
}

impl Swatch {
    fn width(&self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Cells(cells) => cells.iter().map(|(_, width)| width).sum(),
        }
    }
}

fn chip_swatch(state: &AppState, line: &RailLine) -> Swatch {
    let Some(key) = line_key(state, line) else {
        return Swatch::None;
    };
    let single = |entries: &[LegendEntry]| -> Vec<(egui::Color32, f32)> {
        let mut cells: Vec<(egui::Color32, f32)> = Vec::new();
        for colour in entries.iter().filter_map(|(_, colour)| *colour) {
            let colour = tokens::from_linear_rgb(colour);
            // A palette that repeats paints one colour once.
            if !cells.iter().any(|(c, _)| *c == colour) {
                cells.push((colour, SWATCH_CELL));
            }
        }
        cells
    };
    let cells = match &key {
        Key::Ramp {
            lead,
            colours,
            tail,
            ..
        } => {
            let step = SWATCH_RAMP / RAMP_SAMPLES as f32;
            single(lead)
                .into_iter()
                .chain(colours.iter().map(|c| (tokens::from_linear_rgb(*c), step)))
                .chain(single(tail))
                .collect()
        }
        Key::Entries(entries) => single(entries),
    };
    if cells.is_empty() {
        Swatch::None
    } else {
        Swatch::Cells(cells)
    }
}

/// The glyph after a chip's text: the status glyph of a status line, the
/// caution glyph when a caveat is in the caution colour.
fn chip_glyph(state: &AppState, line: &RailLine) -> Option<(&'static str, egui::Color32)> {
    match line {
        RailLine::Status(status) => Some((status.glyph, status_colour(status.tone))),
        RailLine::Scale(_) | RailLine::Categories(_) => caveat_lines(state, line)
            .iter()
            .any(|(_, colour)| *colour == tokens::CAUTION)
            .then_some((tokens::GLYPH_CAUTION, tokens::CAUTION)),
    }
}

/// One chip, laid out but not yet placed.
struct ChipLayout {
    key: &'static str,
    label: String,
    swatch: Swatch,
    swatch_width: f32,
    /// The two end labels of the swatch, when the chip has a gradient.
    ends: Option<(std::sync::Arc<egui::Galley>, std::sync::Arc<egui::Galley>)>,
    text: std::sync::Arc<egui::Galley>,
    glyph: Option<std::sync::Arc<egui::Galley>>,
    size: egui::Vec2,
}

/// The font of the chip texts.
fn chip_font() -> egui::FontId {
    egui::FontId::proportional(tokens::SIZE_CAPTION)
}

/// Lay out one chip on one row of `ROW_DENSE` height: the swatch between
/// its end labels, the short text and an optional glyph. A long text
/// truncates at `max_width`. A dim chip (no line on screen) has no swatch
/// and paints its text in the muted colour.
fn chip_layout(ui: &egui::Ui, state: &AppState, chip: &Chip, max_width: f32) -> ChipLayout {
    let font = chip_font();
    let pad = tokens::SPACE_2;
    let swatch = chip
        .lines
        .iter()
        .find(|line| line.is_encoding() && !chip.is_dim())
        .map_or(Swatch::None, |line| chip_swatch(state, line));
    let swatch_width = match &swatch {
        Swatch::None => 0.0,
        Swatch::Cells(_) => swatch.width() + pad,
    };
    let ends = chip
        .lines
        .iter()
        .find_map(|line| match line {
            RailLine::Scale(legend) => chip_ends(state, legend),
            RailLine::Categories(_) | RailLine::Status(_) => None,
        })
        .map(|(left, right)| {
            let painter = ui.painter();
            (
                painter.layout_no_wrap(left, font.clone(), tokens::TEXT_MUTED),
                painter.layout_no_wrap(right, font.clone(), tokens::TEXT_MUTED),
            )
        });
    let ends_width = ends.as_ref().map_or(0.0, |(left, right)| {
        left.size().x + right.size().x + 2.0 * pad
    });
    let glyph = chip
        .lines
        .iter()
        .find_map(|line| chip_glyph(state, line))
        .map(|(glyph, colour)| {
            ui.painter()
                .layout_no_wrap(glyph.to_owned(), font.clone(), colour)
        });
    let glyph_width = glyph.as_ref().map_or(0.0, |g| g.size().x + pad);
    let text_width =
        (max_width - 2.0 * pad - swatch_width - ends_width - glyph_width).max(tokens::SPACE_7);
    let label = chip_label(state, chip);
    let colour = if chip.is_dim() {
        tokens::TEXT_MUTED
    } else {
        tokens::TEXT_BODY
    };
    let mut job = egui::text::LayoutJob::simple_singleline(label.clone(), font, colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width(text_width);
    let text = ui.painter().layout_job(job);

    let size = egui::vec2(
        2.0 * pad + ends_width + swatch_width + text.size().x + glyph_width,
        tokens::ROW_DENSE,
    );
    ChipLayout {
        key: chip.key,
        label,
        swatch,
        swatch_width,
        ends,
        text,
        glyph,
        size,
    }
}

/// Lay out a chip with a text only: the "+n" chip.
fn plain_chip(ui: &egui::Ui, key: &'static str, label: String) -> ChipLayout {
    let text = ui
        .painter()
        .layout_no_wrap(label.clone(), chip_font(), tokens::TEXT_BODY);
    let size = egui::vec2(2.0 * tokens::SPACE_2 + text.size().x, tokens::ROW_DENSE);
    ChipLayout {
        key,
        label,
        swatch: Swatch::None,
        swatch_width: 0.0,
        ends: None,
        text,
        glyph: None,
        size,
    }
}

/// Place and paint one chip. The chip is a button: a click opens or closes
/// its popover. An open chip keeps the hover fill.
fn paint_chip(ui: &mut egui::Ui, chip: ChipLayout, open: bool) -> egui::Response {
    let ChipLayout {
        key,
        swatch,
        swatch_width,
        ends,
        text,
        glyph,
        size,
        ..
    } = chip;
    let pad = tokens::SPACE_2;
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, chip_id(key), egui::Sense::click());

    let painter = ui.painter();
    let fill = if response.hovered() || open {
        tokens::hover_lift(tokens::SURFACE_RAISED)
    } else {
        tokens::SURFACE_RAISED
    };
    painter.rect_filled(rect, tokens::RADIUS_SM, fill);
    let mut x = rect.left() + pad;
    let (left, right) = ends.map_or((None, None), |(left, right)| (Some(left), Some(right)));
    if let Some(left) = left {
        let top = rect.center().y - left.size().y * 0.5;
        let width = left.size().x;
        painter.galley(egui::pos2(x, top), left, tokens::TEXT_MUTED);
        x += width + pad;
    }
    if let Swatch::Cells(cells) = &swatch {
        let top = rect.center().y - CHIP_SWATCH_HEIGHT * 0.5;
        let mut left = x;
        for (colour, width) in cells {
            let cell = egui::Rect::from_min_size(
                egui::pos2(left, top),
                egui::vec2(*width, CHIP_SWATCH_HEIGHT),
            );
            painter.rect_filled(cell, 0.0, *colour);
            left += width;
        }
        x += swatch_width;
    }
    if let Some(right) = right {
        let top = rect.center().y - right.size().y * 0.5;
        let width = right.size().x;
        painter.galley(egui::pos2(x, top), right, tokens::TEXT_MUTED);
        x += width + pad;
    }
    let text_top = rect.center().y - text.size().y * 0.5;
    let text_right = x + text.size().x;
    painter.galley(egui::pos2(x, text_top), text, tokens::TEXT_BODY);
    if let Some(glyph) = glyph {
        let top = rect.center().y - glyph.size().y * 0.5;
        painter.galley(egui::pos2(text_right + pad, top), glyph, tokens::TEXT_BODY);
    }
    response
}

/// The caveat lines of one legend.
#[derive(Default)]
struct Caveats {
    lines: Vec<(String, egui::Color32)>,
}

impl Caveats {
    fn push(&mut self, text: impl Into<String>, color: egui::Color32) {
        self.lines.push((text.into(), color));
    }
}

fn name_label(ui: &mut egui::Ui, name: &str) {
    ui.label(
        egui::RichText::new(name)
            .size(tokens::SIZE_CAPTION)
            .color(tokens::TEXT_BODY),
    );
}

fn caption(text: impl Into<String>, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text.into())
        .size(tokens::SIZE_CAPTION)
        .color(color)
}

fn status_colour(tone: StatusTone) -> egui::Color32 {
    match tone {
        StatusTone::Muted => tokens::TEXT_MUTED,
        StatusTone::Caution => tokens::CAUTION,
        StatusTone::Danger => tokens::DANGER,
    }
}

/// The registry row whose data a scale legend draws.
fn legend_row(legend: &Legend) -> &'static str {
    match legend {
        Legend::RestHeatmap(..) => "rest_heatmap",
        Legend::Reach(_) => "reach_map",
        Legend::TierMap(_) => "tier_map",
        Legend::Deviation => "stock_colour_deviation",
        Legend::ByHeight => "stock_colour_by_height",
        Legend::Engagement => "move_colour_engagement",
        Legend::AdvancePerTooth => "move_colour_advance_per_tooth",
    }
}

/// A scale legend on screen can still draw an old result, or an old result
/// while a new one computes. The legend says so; the one stale cue is the
/// `!` glyph in the caution colour, as on the dock row.
fn live_caveat(state: &AppState, legend: &Legend, caveats: &mut Caveats) {
    match row_state(state, legend_row(legend)) {
        Some(RowState::Stale { note, .. }) => caveats.push(
            format!("{} stale \u{2014} {note}", tokens::GLYPH_CAUTION),
            tokens::CAUTION,
        ),
        Some(RowState::Computing { .. }) => caveats.push(
            format!("{COMPUTING_WORD} this shows the last result until the new one lands"),
            tokens::TEXT_MUTED,
        ),
        _ => {}
    }
}

/// The name of one scale legend, with its target (MOCKUPS §6).
fn scale_name(state: &AppState, legend: &Legend) -> String {
    match legend {
        Legend::RestHeatmap(..) => format!("Rest \u{00B7} {}", selected_tag(state)),
        Legend::Reach(_) => format!("Reach \u{00B7} {}", selected_tag(state)),
        Legend::TierMap(_) => match state.multitool_planner.as_ref() {
            Some(planner) => format!("Tier map \u{00B7} setup {}", planner.setup_index + 1),
            None => "Tier map".to_owned(),
        },
        Legend::Deviation => "Stock deviation".to_owned(),
        Legend::ByHeight => "Stock height".to_owned(),
        Legend::Engagement => format!("Move colour: Engagement \u{00B7} {}", moves_target(state)),
        Legend::AdvancePerTooth => {
            format!(
                "Move colour: Advance / tooth \u{00B7} {}",
                moves_target(state)
            )
        }
    }
}

/// The name of one categorical legend, with its target.
fn categories_name(state: &AppState, kind: Categories) -> String {
    match kind {
        Categories::ToolpathPalette | Categories::Moves => {
            format!("{} \u{00B7} {}", kind.name(), moves_target(state))
        }
        Categories::EntryMarkers
        | Categories::HeightPlanes
        | Categories::AreaRegions
        | Categories::Selection => {
            format!("{} \u{00B7} {}", kind.name(), selected_tag(state))
        }
        Categories::Collisions => {
            format!("{} \u{00B7} {}", kind.name(), collision_count(state))
        }
        Categories::StockMaterials => format!(
            "{} \u{00B7} {}",
            kind.name(),
            state.session().stock_material_legend().len()
        ),
    }
}

// ── the keys ───────────────────────────────────────────────────────────────

/// The colour key of one legend.
enum Key {
    /// A gradient with its end labels. `colours` are samples of the
    /// overlay's OWN colour function at `i / (RAMP_SAMPLES - 1)`, so a legend
    /// cannot drift from what is drawn. `lead` and `tail` are the single
    /// colours the same function paints outside the gradient (the reach
    /// green before it, its greys after it), from the same function.
    Ramp {
        lead: Vec<LegendEntry>,
        left: String,
        right: String,
        colours: Vec<[f32; 3]>,
        tail: Vec<LegendEntry>,
    },
    /// A set of classes or categories.
    Entries(Vec<LegendEntry>),
}

fn ramp(
    left: impl Into<String>,
    right: impl Into<String>,
    sample: impl Fn(f32) -> [f32; 3],
) -> Key {
    Key::Ramp {
        lead: Vec::new(),
        left: left.into(),
        right: right.into(),
        colours: (0..RAMP_SAMPLES)
            // Both ends: t runs 0 to 1 inclusive, so the far-end colour
            // (the deepest miss, the clustered red) is in the key.
            .map(|i| sample(i as f32 / (RAMP_SAMPLES - 1) as f32))
            .collect(),
        tail: Vec::new(),
    }
}

/// `key` with single colours before and after its gradient.
fn with_ends(key: Key, before: Vec<LegendEntry>, after: Vec<LegendEntry>) -> Key {
    match key {
        Key::Ramp {
            left,
            right,
            colours,
            ..
        } => Key::Ramp {
            lead: before,
            left,
            right,
            colours,
            tail: after,
        },
        Key::Entries(entries) => Key::Entries(entries),
    }
}

impl Key {
    /// Every colour the key shows, in key order: the lead colours, the
    /// gradient samples, the tail colours, or each entry colour.
    fn colours(&self) -> Vec<[f32; 3]> {
        match self {
            Self::Ramp {
                lead,
                colours,
                tail,
                ..
            } => lead
                .iter()
                .filter_map(|(_, colour)| *colour)
                .chain(colours.iter().copied())
                .chain(tail.iter().filter_map(|(_, colour)| *colour))
                .collect(),
            Self::Entries(entries) => entries.iter().filter_map(|(_, colour)| *colour).collect(),
        }
    }
}

/// The colour key of `line`, or `None` for a status line.
fn line_key(state: &AppState, line: &RailLine) -> Option<Key> {
    match line {
        RailLine::Scale(legend) => {
            let key = scale_key(state, *legend);
            let moves = matches!(legend, Legend::Engagement | Legend::AdvancePerTooth);
            Some(if moves && capped_moves_drawn(state) {
                with_capped_move_entry(key)
            } else {
                key
            })
        }
        RailLine::Categories(kind) => Some(categories_key(state, *kind)),
        RailLine::Status(_) => None,
    }
}

/// Every colour the chip popover of `line` shows, in key order. A status
/// line shows none.
pub fn key_colours(state: &AppState, line: &RailLine) -> Vec<[f32; 3]> {
    line_key(state, line).map_or_else(Vec::new, |key| key.colours())
}

/// Every label the chip popover of `line` shows in its key, in key order:
/// the lead, the gradient end labels, the tail, or each entry. A status
/// line shows none.
pub fn key_labels(state: &AppState, line: &RailLine) -> Vec<String> {
    match line_key(state, line) {
        Some(Key::Ramp {
            lead,
            left,
            right,
            tail,
            ..
        }) => lead
            .into_iter()
            .map(|(label, _)| label)
            .chain([left, right])
            .chain(tail.into_iter().map(|(label, _)| label))
            .collect(),
        Some(Key::Entries(entries)) => entries.into_iter().map(|(label, _)| label).collect(),
        None => Vec::new(),
    }
}

/// Every colour the chip swatch of `line` paints, in order.
pub fn swatch_colours(state: &AppState, line: &RailLine) -> Vec<egui::Color32> {
    match chip_swatch(state, line) {
        Swatch::None => Vec::new(),
        Swatch::Cells(cells) => cells.into_iter().map(|(colour, _)| colour).collect(),
    }
}

fn draw_key(ui: &mut egui::Ui, key: &Key) {
    match key {
        Key::Ramp {
            lead,
            left,
            right,
            colours,
            tail,
        } => {
            if !lead.is_empty() {
                entry_row(ui, lead);
            }
            gradient_strip(ui, left, right, colours);
            if !tail.is_empty() {
                entry_row(ui, tail);
            }
        }
        Key::Entries(entries) => entry_row(ui, entries),
    }
}

/// Paint `colours` as equal segments across `rect`.
fn paint_ramp(painter: &egui::Painter, rect: egui::Rect, colours: &[egui::Color32]) {
    let count = colours.len().max(1) as f32;
    for (i, colour) in colours.iter().enumerate() {
        let t0 = i as f32 / count;
        let t1 = (i + 1) as f32 / count;
        let segment = egui::Rect::from_min_max(
            egui::pos2(rect.left() + t0 * rect.width(), rect.top()),
            egui::pos2(rect.left() + t1 * rect.width(), rect.bottom()),
        );
        painter.rect_filled(segment, 0.0, *colour);
    }
}

/// A horizontal gradient bar plus its end labels. The row wraps at a
/// narrow width; it never pushes the detail past the viewport.
fn gradient_strip(ui: &mut egui::Ui, left: &str, right: &str, colours: &[[f32; 3]]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(caption(left, tokens::TEXT_MUTED));
        let (rect, _resp) = ui.allocate_exact_size(egui::vec2(96.0, 10.0), egui::Sense::hover());
        let colours: Vec<egui::Color32> = colours
            .iter()
            .map(|c| tokens::from_linear_rgb(*c))
            .collect();
        paint_ramp(ui.painter(), rect, &colours);
        ui.label(caption(right, tokens::TEXT_MUTED));
    });
}

/// A row of labelled entries, for a legend whose scale is a set of classes
/// or categories. An entry with a colour gets a swatch; an entry without
/// one names its colour in words.
fn entry_row(ui: &mut egui::Ui, entries: &[(String, Option<[f32; 3]>)]) {
    ui.horizontal_wrapped(|ui| {
        for (label, colour) in entries {
            if let Some(colour) = colour {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(12.0, 10.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 0.0, tokens::from_linear_rgb(*colour));
            }
            ui.label(caption(label.as_str(), tokens::TEXT_MUTED));
        }
    });
}

/// The colour key of one scale legend. `state` gives the reach surface:
/// the top label of a tool-relative reach strip names the tip radius.
fn scale_key(state: &AppState, legend: Legend) -> Key {
    match legend {
        Legend::RestHeatmap(threshold, top) => {
            use rs_cam_core::maps::rest_heatmap_mesh::rest_ramp_color;
            let threshold = threshold as f32;
            let top = top.max(threshold + 1e-6);
            let strip = ramp(
                format!("{threshold:.2} mm"),
                format!("p95 {top:.2} mm"),
                |t| rest_ramp_color(threshold + t * (top - threshold), threshold, top),
            );
            with_ends(
                strip,
                vec![(
                    format!("\u{2264} {threshold:.2} mm"),
                    Some(rest_ramp_color(threshold, threshold, top)),
                )],
                Vec::new(),
            )
        }
        Legend::Reach(reach) => {
            use rs_cam_core::maps::reach_map::reach_color;
            // The strip draws the DEPTH band — the bar to one tip radius
            // (round 7), on the ramp's own log scale. Green (reached), grey
            // (unresolved) and the model colour (not measured) are single
            // colours, so they are entries before and after the strip.
            // Every miss, reached and unresolved colour is a call to
            // `reach_color`, the overlay's own function. A not-measured
            // vertex takes the model material (`reach_overlay_colors`).
            let bar = reach.bar_mm();
            let top = reach.max_gap_mm.max(bar);
            let ratio = (top / bar).max(1.0);
            let tolerance = reach.tolerance_mm;
            // Round 7: a tool-relative strip ends at one tip radius, the
            // `reach_scale_note` words. The ramp must be the surface's own.
            let tip_relative = state
                .gui
                .reach_overlay
                .surface
                .as_ref()
                .is_some_and(|surface| surface.tip_relative && surface.ramp == reach);
            let top_label = if tip_relative {
                format!("R = {top:.2} mm")
            } else {
                format!("{top:.2} mm")
            };
            let miss = ramp(format!("miss {bar:.3} mm"), top_label, move |t| {
                // Inverse of `ReachRamp::depth_t`, nudged past the bar so
                // t = 0 samples the first MISS colour and not the green.
                let gap = bar * ratio.powf(f64::from(t)) * 1.001;
                reach_color(gap as f32, f32::NAN, reach)
            });
            // A gap over the bar and at or under its cell's floor paints the
            // unresolved grey.
            let unresolved_gap = (tolerance * 2.0).max(1e-3) as f32;
            with_ends(
                miss,
                vec![(
                    format!("reached \u{2264} {tolerance:.3} mm"),
                    Some(reach_color((tolerance * 0.5) as f32, f32::NAN, reach)),
                )],
                vec![
                    (
                        "unresolved".to_owned(),
                        Some(reach_color(unresolved_gap, unresolved_gap, reach)),
                    ),
                    (
                        "not measured".to_owned(),
                        Some(colors::MODEL_SURFACE.array()),
                    ),
                ],
            )
        }
        Legend::Deviation => {
            use crate::render::sim_render::deviation_colors;
            ramp("Over-cut \u{2212}1 mm", "+1 mm remaining", |t| {
                let mm = -1.0 + 2.0 * t;
                deviation_colors(&[mm]).first().copied().unwrap_or([0.0; 3])
            })
        }
        Legend::ByHeight => {
            use rs_cam_core::export::ribbon::height_gradient_colors;
            // The function normalises over the vertices it is handed, so one
            // synthetic ramp of Z values reproduces the mesh's own scale.
            let mut vertices = Vec::with_capacity(3 * 25);
            for i in 0..25 {
                vertices.extend_from_slice(&[0.0, 0.0, i as f32 / 24.0]);
            }
            let colors = height_gradient_colors(&vertices);
            ramp("low", "high", move |t| {
                let index = ((t * 24.0).round() as usize).min(24);
                colors.get(index).copied().unwrap_or([0.0; 3])
            })
        }
        Legend::Engagement => {
            use crate::render::toolpath_render::engagement_color;
            // The ramp input is `feed / nominal feed`, and the strip spans
            // 0 to 1.5 of it.
            ramp("0 %", "150 % of nominal feed", |t| {
                engagement_color(f64::from(t) * 1.5, 1.0)
            })
        }
        Legend::AdvancePerTooth => {
            use crate::render::toolpath_render::advance_per_tooth_segment_color;
            use rs_cam_core::feeds::{AdvancePerToothMm, VendorChiploadBand};
            // The band is per matched vendor row, so the legend labels the
            // CLASSES rather than absolute mm/tooth — and it reads them out
            // of the same classifier the lines use. A probe band supplies the
            // class boundaries; the RGB comes from the shipped function.
            let band = VendorChiploadBand::from_advance_range(&(0.05..0.10));
            let at = |mm: f64| {
                advance_per_tooth_segment_color(Some(&band), Some(AdvancePerToothMm::new(mm)))
            };
            Key::Entries(vec![
                ("below".to_owned(), Some(at(0.01))),
                ("within".to_owned(), Some(at(0.075))),
                ("near max".to_owned(), Some(at(0.099))),
                ("above".to_owned(), Some(at(0.2))),
                (
                    "no band".to_owned(),
                    Some(advance_per_tooth_segment_color(
                        None,
                        Some(AdvancePerToothMm::new(0.05)),
                    )),
                ),
            ])
        }
        Legend::TierMap(tier_count) => {
            use rs_cam_core::maps::rest_heatmap_mesh::{tier_fill_color, tier_overlap_color};
            // Tier 0 has no colour: it is the coarse tool's complement and
            // the overlay deliberately draws nothing there.
            let mut entries = Vec::new();
            for tier in 1..=tier_count {
                let Ok(tier) = u8::try_from(tier) else {
                    break;
                };
                if let Some(colour) = tier_fill_color(tier) {
                    entries.push((format!("tier {tier}"), Some(colour)));
                }
            }
            if let Some(overlap) = tier_overlap_color(1) {
                entries.push(("overlap band".to_owned(), Some(overlap)));
            }
            Key::Entries(entries)
        }
    }
}

/// The caveat lines of one scale legend, without the live stale line.
fn scale_caveats(state: &AppState, legend: Legend, caveats: &mut Caveats) {
    match legend {
        Legend::RestHeatmap(..) => caveats.push(
            "grey = at or below the threshold \u{00B7} full red from the 95th percentile up",
            tokens::TEXT_FAINT,
        ),
        Legend::Reach(reach) => {
            caveats.push(
                format!(
                    "green \u{2264} {:.3} mm \u{00B7} grey = unresolved \u{00B7} mid {:.2} mm \u{00B7} log scale",
                    reach.tolerance_mm,
                    reach.mid_stop_mm(),
                ),
                tokens::TEXT_FAINT,
            );
            // P5.3 - the moves are dimmed at DRAW TIME while the shading is
            // on, so the row still reads ON in the dock. Said here, because
            // an operator seeing Cutting moves ticked and faint lines on
            // screen would otherwise be looking at a contradiction.
            if state.viewport.show_cutting || state.viewport.show_rapids {
                caveats.push("moves dimmed while reach map is on", tokens::TEXT_FAINT);
            }
            if let Some(map) = state.gui.reach_overlay.ready_map() {
                let measured = map.is_measured();
                let below = measured && map.tolerance_below_floor();
                // W2b: ONE summary line leads the reach caveats, in the
                // caution colour while the bar is under the grid floor;
                // the notes follow it in this hover, each once (audit WRONG
                // #2, 2026-10-02). The inspector prints none of them (R3).
                caveats.push(
                    if measured {
                        format!(
                            "unreachable {:.1}% {} \u{00B7} worst gap {:.3} mm",
                            map.unreachable_pct(),
                            map.area_basis_note(),
                            map.max_gap_mm
                        )
                    } else {
                        "reach: not measured".to_owned()
                    },
                    if below {
                        tokens::CAUTION
                    } else {
                        tokens::TEXT_FAINT
                    },
                );
                // Round 7: the scale in tool units and the grid floor
                // against the tip radius.
                if measured && let Some(surface) = state.gui.reach_overlay.surface.as_ref() {
                    caveats.push(
                        crate::state::runtime::reach_scale_note(map, surface),
                        tokens::TEXT_FAINT,
                    );
                }
                // The grid: two percentages are comparable only on one grid
                // (F5, 2026-09-08). It carries the "the bar is UNDER the
                // floor" marker. `grid_line` holds neither the area base
                // (in the summary) nor the over-statement sentence (below),
                // so each sentence shows once.
                if measured {
                    caveats.push(map.grid_line(), tokens::TEXT_FAINT);
                    if below {
                        caveats.push(map.over_statement_note(), tokens::TEXT_FAINT);
                    }
                }
            }
        }
        Legend::Deviation => {}
        Legend::ByHeight => caveats.push("scaled to this stock's Z range", tokens::TEXT_FAINT),
        Legend::Engagement => caveats.push("red = heavy load, feed reduced", tokens::TEXT_FAINT),
        Legend::AdvancePerTooth => {
            caveats.push("against the matched vendor band", tokens::TEXT_FAINT);
        }
        Legend::TierMap(_) => caveats.push(
            "each fine tier's overlap band is a lighter tint of its colour",
            tokens::TEXT_FAINT,
        ),
    }
}

// ── the categorical legends ────────────────────────────────────────────────

/// The legend swatches of the move colours. Each one reads its source in
/// `render/colors.rs`, so the swatch and the drawn line cannot drift (W14b).
/// Only the collision density ramp is still a copy of a literal in
/// `app/gpu_upload/`; the sentry `the_dock_states_read_live_state_g_vpstate`
/// pins it.
pub mod mirrored {
    use crate::render::colors;

    /// The entry-span colour of Palette move colour.
    pub const SPAN_ENTRY_RGB: [f32; 3] = colors::SPAN_ENTRY.array();
    /// The lead-out-span colour of Palette move colour.
    pub const SPAN_LEAD_OUT_RGB: [f32; 3] = colors::SPAN_LEAD_OUT.array();
    /// The link-bridge-span colour of Palette move colour.
    pub const SPAN_LINK_BRIDGE_RGB: [f32; 3] = colors::SPAN_LINK_BRIDGE.array();
    /// A rapid is the toolpath colour times this factor.
    pub const RAPID_FACTOR: f32 = colors::PALETTE_RAPID_FACTOR;

    /// A dressup span is the toolpath colour halfway to mid grey.
    pub fn dressup_rgb(base: [f32; 3]) -> [f32; 3] {
        colors::palette_dressup(base)
    }

    /// A rapid in Palette move colour.
    pub fn rapid_rgb(base: [f32; 3]) -> [f32; 3] {
        colors::palette_rapid(base)
    }

    /// The collision marker colour at local density `t` in `0..=1`:
    /// yellow when isolated, red when clustered.
    pub fn collision_density_rgb(t: f32) -> [f32; 3] {
        [0.95, 0.8 * (1.0 - t) + 0.1, 0.1 * (1.0 - t)]
    }
}

/// The colour of the entry-path preview, read from the preview builder
/// itself on a two-move ramp.
pub fn entry_preview_rgb() -> Option<[f32; 3]> {
    use crate::render::toolpath_render::{EntryPreviewConfig, EntryStyle, entry_preview_vertices};
    use rs_cam_core::geo::P3;
    let mut path = rs_cam_core::toolpath::Toolpath::new();
    path.rapid_to(P3::new(0.0, 0.0, 5.0));
    path.feed_to(P3::new(10.0, 0.0, 0.0), 100.0);
    let config = EntryPreviewConfig {
        entry_style: EntryStyle::Ramp,
        ramp_angle_deg: 3.0,
        helix_radius: 1.0,
        helix_pitch: 1.0,
        lead_in_out: false,
        lead_radius: 0.0,
        feed_z: 5.0,
        top_z: 0.0,
    };
    entry_preview_vertices(&path, &config)
        .first()
        .map(|vertex| vertex.color)
}

/// The palette colour of the toolpath the move legend describes: the
/// selected one when it is drawn, else the first drawn one.
fn legend_base_colour(state: &AppState) -> Option<[f32; 3]> {
    let drawn = registry::drawn_toolpaths(state);
    let selected = live::selected_toolpath(state);
    drawn
        .iter()
        .find(|(_, id)| Some(*id) == selected)
        .or_else(|| drawn.first())
        .map(|(index, _)| colors::palette_color(*index))
}

/// One entry of a categorical legend: the label, and the swatch colour
/// when a render colour source exists.
pub type LegendEntry = (String, Option<[f32; 3]>);

/// G-B: the legend text of a move with a feed cap. Every move colour mode
/// draws such a move dashed (`toolpath_render::ToolpathLines::walk`).
pub const CAPPED_MOVE_LABEL: &str = "dashed: fed at a load cap";

/// The capped-move entry. It has no swatch: the dash is a line style in
/// the mode's own colour, not a colour.
fn capped_move_entry() -> LegendEntry {
    (CAPPED_MOVE_LABEL.to_owned(), None)
}

/// True when a drawn toolpath holds a capped move (G-B2). The legend
/// shows the capped-move entry only then. `ToolpathRuntime::caps` counts
/// the moves once per result, so this does not scan the moves each frame.
pub fn capped_moves_drawn(state: &AppState) -> bool {
    registry::drawn_toolpaths(state).into_iter().any(|(_, id)| {
        state
            .gui
            .toolpath_rt
            .get(&id)
            .and_then(crate::state::runtime::ToolpathRuntime::caps)
            .is_some()
    })
}

/// `key` with the capped-move entry at its end: the ramp's tail, or the
/// last entry.
fn with_capped_move_entry(key: Key) -> Key {
    match key {
        Key::Ramp {
            lead,
            left,
            right,
            colours,
            mut tail,
        } => {
            tail.push(capped_move_entry());
            Key::Ramp {
                lead,
                left,
                right,
                colours,
                tail,
            }
        }
        Key::Entries(mut entries) => {
            entries.push(capped_move_entry());
            Key::Entries(entries)
        }
    }
}

/// The entries of a categorical legend, in drawing order. For the
/// collisions the two entries are the ends of the density ramp.
pub fn category_entries(state: &AppState, kind: Categories) -> Vec<LegendEntry> {
    match kind {
        Categories::ToolpathPalette => {
            let configs = state.session().toolpath_configs();
            registry::drawn_toolpaths(state)
                .into_iter()
                .map(|(index, id)| {
                    let name = configs
                        .get(index)
                        .map_or_else(String::new, |tc| tc.name.clone());
                    (
                        format!("{} {name}", live::toolpath_tag(state, id)),
                        Some(colors::palette_color(index)),
                    )
                })
                .collect()
        }
        Categories::Moves => {
            let base = legend_base_colour(state);
            let mut entries = Vec::new();
            if state.viewport.show_cutting {
                entries.push(("cut = toolpath colour".to_owned(), base));
            }
            if state.viewport.show_rapids {
                entries.push((
                    "rapid = darker toolpath colour".to_owned(),
                    base.map(mirrored::rapid_rgb),
                ));
            }
            // Lead item 1 (Stage 6 P6): the span colours are on the span
            // chips of the popover, so the key does not repeat them.
            if state.viewport.show_cutting && capped_moves_drawn(state) {
                entries.push(capped_move_entry());
            }
            entries
        }
        Categories::EntryMarkers => vec![(
            "entry path: ramp, helix or lead-in".to_owned(),
            entry_preview_rgb(),
        )],
        Categories::HeightPlanes => vec![
            ("clearance".to_owned(), Some(colors::HEIGHT_CLEARANCE)),
            ("retract".to_owned(), Some(colors::HEIGHT_RETRACT)),
            ("feed".to_owned(), Some(colors::HEIGHT_FEED)),
            ("top".to_owned(), Some(colors::HEIGHT_TOP)),
            ("bottom".to_owned(), Some(colors::HEIGHT_BOTTOM)),
        ],
        Categories::AreaRegions => registry::selected_area_regions(state)
            .map(|map| {
                if map.regions.is_empty() {
                    // A By Area run that found no region is evidence too:
                    // the rail says so rather than draw a name over nothing.
                    return vec![("no region detected".to_owned(), None)];
                }
                map.regions
                    .iter()
                    .map(|r| {
                        (
                            format!("{} \u{00B7} {} cells", r.order, r.cell_count),
                            rs_cam_core::maps::rest_heatmap_mesh::area_region_color(r.order),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Categories::StockMaterials => state
            .session()
            .stock_material_legend()
            .into_iter()
            .map(|swatch| (swatch.label, Some(swatch.colour)))
            .collect(),
        Categories::Selection => {
            let mut entries = Vec::new();
            if ready_on(state, "selection_states") {
                entries.extend([
                    ("cut".to_owned(), Some(colors::SELECTION_CUT)),
                    (
                        "island (cut round)".to_owned(),
                        Some(colors::SELECTION_ISLAND),
                    ),
                    ("skipped".to_owned(), Some(colors::SELECTION_SKIPPED)),
                    (
                        "removed by hand".to_owned(),
                        Some(colors::SELECTION_EXCLUDED),
                    ),
                    ("not selected".to_owned(), Some(colors::SELECTION_IDLE)),
                    ("lost pick".to_owned(), Some(colors::SELECTION_LOST)),
                ]);
            } else {
                entries.push(("open path".to_owned(), Some(colors::OPEN_PATH)));
            }
            if ready_on(state, "open_path_ends") {
                entries.push(("path start".to_owned(), Some(colors::PATH_START)));
                entries.push(("path end".to_owned(), Some(colors::PATH_END)));
            }
            if ready_on(state, "boundary_outline") {
                entries.push(("boundary".to_owned(), Some(colors::BOUNDARY_OUTLINE)));
            }
            entries
        }
        Categories::Collisions => vec![
            (
                "isolated".to_owned(),
                Some(mirrored::collision_density_rgb(0.0)),
            ),
            (
                "clustered".to_owned(),
                Some(mirrored::collision_density_rgb(1.0)),
            ),
        ],
    }
}

/// The colour key of one categorical legend. The collisions draw their
/// density ramp, with the two entries as its end labels.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: Categories::Collisions)"
)]
fn categories_key(state: &AppState, kind: Categories) -> Key {
    let entries = category_entries(state, kind);
    match kind {
        Categories::Collisions => {
            let left = entries.first().map_or("", |(label, _)| label.as_str());
            let right = entries.last().map_or("", |(label, _)| label.as_str());
            ramp(left, right, mirrored::collision_density_rgb)
        }
        _ => Key::Entries(entries),
    }
}

/// The caveat lines of one categorical legend.
fn categories_caveats(state: &AppState, kind: Categories, caveats: &mut Caveats) {
    match kind {
        Categories::ToolpathPalette => {
            if state.viewport.show_all_toolpaths && category_entries(state, kind).len() > 1 {
                caveats.push("the selected toolpath draws brighter", tokens::TEXT_FAINT);
            }
        }
        Categories::Moves => caveats.push(
            "a cut is darker lower down \u{00B7} spans draw over the cut colour",
            tokens::TEXT_FAINT,
        ),
        Categories::EntryMarkers => caveats.push(
            "where an entry starts, not how hard it cuts \u{00B7} only an operation with an entry style draws one",
            tokens::TEXT_FAINT,
        ),
        Categories::HeightPlanes => caveats.push(
            "the Heights tab of the inspector gives each Z in mm",
            tokens::TEXT_FAINT,
        ),
        Categories::AreaRegions => {
            if category_entries(state, kind).len() == 1 {
                caveats.push(
                    "one region: By Area cuts the part as Global does",
                    tokens::TEXT_FAINT,
                );
            }
            caveats.push(
                "detected once, before the first level \u{00B7} the box is the cut filter",
                tokens::TEXT_FAINT,
            );
        }
        Categories::Collisions => caveats.push("holder and shank strike points", tokens::TEXT_FAINT),
        Categories::Selection => caveats.push(
            "what the selection of this toolpath does to each item \u{00B7} the same states as selection_status",
            tokens::TEXT_FAINT,
        ),
        Categories::StockMaterials => caveats.push(
            "the material at the surface \u{00B7} a surface is darker lower down",
            tokens::TEXT_FAINT,
        ),
    }
}
