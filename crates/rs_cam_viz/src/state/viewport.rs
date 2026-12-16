use super::toolpath::ToolpathId;
use std::collections::HashMap;

/// Per-SpanKind visibility toggles for the 3D toolpath renderer. A `false`
/// flag hides cut segments whose innermost span kind matches; rapids and
/// segments with no matching kind are unaffected.
///
/// The filter is applied at GPU upload time and only in the `Palette` colour
/// mode — the Engagement and Advance-per-tooth builders take no filter — so
/// the Overlays panel disables these four rows outside Palette and says why
/// (P6, audit §3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one span-kind row of the Overlays filter"
)]
pub struct SpanKindFilter {
    pub show_entry: bool,
    pub show_lead_out: bool,
    pub show_link_bridge: bool,
    pub show_dressup: bool,
}

impl Default for SpanKindFilter {
    fn default() -> Self {
        Self {
            show_entry: true,
            show_lead_out: true,
            show_link_bridge: true,
            show_dressup: true,
        }
    }
}

/// Per-toolpath move-type visibility. Defaults to both-visible.
///
/// Stays `pub`: it is the value type of the `pub` field
/// `ViewportState::toolpath_move_visibility`, so a crate-private form raises
/// `private_interfaces` (S29, 2026-09-16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolpathMoveVisibility {
    pub show_cutting: bool,
    pub show_rapids: bool,
}

impl Default for ToolpathMoveVisibility {
    fn default() -> Self {
        Self {
            show_cutting: true,
            show_rapids: true,
        }
    }
}

/// Viewport rendering state.
///
/// Every `show_*: bool` here is one row of the Overlays registry
/// (`crate::ui::overlays::registry`), and the completeness sentry
/// `overlays_registry.rs` fails if a field is added without a row. Add the
/// row in the same commit as the field.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each `show_*` bool is one row of the Overlays registry; the doc above names the sentry that holds the pairing"
)]
pub struct ViewportState {
    pub show_grid: bool,
    /// The imported model surface — the plain (STL) draw loop AND the
    /// enriched (STEP) one.
    ///
    /// This replaces `RenderMode::Wireframe`, which drew nothing: the crate
    /// has no wireframe pipeline, so "Wireframe" hid an STL model and left a
    /// STEP model untouched (audit §3.1, fix §6.2). One flag, both loops,
    /// one honest meaning.
    pub show_model: bool,
    /// The model look (FOLLOW_UPS §1): wireframe, shaded, or shaded with
    /// the STEP face edges (D4). It applies only with `show_model`. The one
    /// write is `registry::set_display_mode` (the dock control and
    /// `set_ui_view display_mode`).
    pub display_mode: rs_cam_core::settings::DisplayMode,
    /// The stock wireframe box.
    pub show_stock: bool,
    /// The opaque stock block. Split from `show_stock` (audit §3.2 — one
    /// flag drove three consumers with two different preconditions).
    pub show_stock_solid: bool,
    /// The XYZ axis triad at the stock origin. Split from `show_stock`.
    pub show_origin_axes: bool,
    /// The magenta datum crosshair — the XY zero the export writes.
    /// Split out of the old five-way `show_fixtures` coupling (audit §3.3).
    pub show_datum: bool,
    /// The obstacles of the displayed setup (K2: fixtures and keep-out
    /// zones are one concept). The four overlays that used to ride the old
    /// `show_fixtures` flag have their own.
    pub show_obstacles: bool,
    pub show_alignment_pins: bool,
    pub show_flip_axis: bool,
    /// The wrong-orientation ghost: the holes after the closest wrong
    /// seating of the pins, as red dashed circles (P7). It draws only when
    /// the pins do not key.
    pub show_pin_ghost: bool,
    pub show_polygons: bool,
    /// Geometry selection P4.4: colour each drawing item of the selected
    /// toolpath by its selection state (cut, island, skipped, excluded,
    /// not selected), and draw its lost picks. Off draws the drawing in
    /// one colour. Consumed at GPU-upload time.
    pub show_selection_states: bool,
    /// D §4: the selection outline: ink on silhouettes and folds, accent
    /// just outside a selected face (the ID pass, `render::outline`).
    pub show_selection_outline: bool,
    /// Geometry selection P4.4: a triangle at the start and a square at
    /// the end of each open path. Consumed at GPU-upload time.
    pub show_open_path_ends: bool,
    /// Geometry selection P4.4: the boundary regions of the selected
    /// toolpath, when its boundary source is a selection. Consumed at
    /// GPU-upload time.
    pub show_boundary_outline: bool,
    /// The camera-axis triad painted in the viewport corner by egui.
    pub show_orientation_gizmo: bool,
    pub show_cutting: bool,
    pub show_rapids: bool,
    /// Cyan markers where each entry / ramp / helix starts. Before P6 these
    /// drew whenever a toolpath was selected, ignoring `show_cutting`, the
    /// per-toolpath entry and the scrub move limit (audit §6.10).
    pub show_entry_markers: bool,
    /// The five Z planes: clearance, retract, feed, top, bottom.
    pub show_height_planes: bool,
    pub show_collisions: bool,
    /// Render a ghost of the cutter silhouette stacked along the selected
    /// toolpath — visualizes swept material before running a simulation.
    ///
    /// Consumed at GPU-upload time, so it needs an upload trigger; the
    /// composite `overlay_upload_key` detector in `app.rs` is that trigger.
    /// Without one the checkbox did nothing until an unrelated event
    /// happened to fire an upload (audit §3.6, fix §6.1).
    pub show_tool_profile_preview: bool,
    /// Rest-depth heatmap overlay. **Any** operation attaches a `rest_grid`
    /// when its `rest_analysis.enabled` is set and a mesh plus spatial index
    /// are present (`compute::execute::attach_generic_rest_analysis`); the
    /// pencil `RestDepth` arm and the UnifiedFinish claims pipeline are two
    /// further writers. The older "only the pencil detector" claim was
    /// stale (audit §2c, fix §6.4/6.5).
    ///
    /// Defaults **off** since P6. It shares the model surface with
    /// `show_reach_map`, and the Overlays panel makes that surface exclusive
    /// (UX §6.5), so exactly one of the two may be on. The reach map takes
    /// the default because the operator asked for it as the always-on answer
    /// ("show the reach map when ANY finishing op is selected"); the rest
    /// heatmap is the diagnostic they switch on to inspect rest regions.
    /// Switching it on clears Reach, and the panel says so on both rows.
    pub show_rest_heatmap: bool,
    /// Multi-tool tier-map preview overlay (Phase U). Its own flag, its own
    /// upload key and its own GPU slot alongside the rest heatmap rather than
    /// multiplexed onto it: a selected toolpath's rest grid and a plan
    /// preview are different questions and can be wanted at once.
    ///
    /// Defaults **off**. The planner switches it on when a preview lands and
    /// off again when the operator vetoes it, so a default-on flag would just
    /// be a checkbox the planner keeps overwriting. It is a TERRITORY
    /// overlay, so it stacks with whatever colours the model surface.
    pub show_tier_preview: bool,
    /// The By Area regions overlay: the regions that the SELECTED 3D Rough
    /// detected with By Area ordering, one colour per region, with its
    /// order number. It reads `Produced::area_regions`.
    ///
    /// Defaults **off**. It is a diagnostic that the operator switches on.
    /// It is a TERRITORY overlay, so it stacks with the model colour.
    pub show_area_regions: bool,
    /// Per-tool reach-map overlay (P5). The model is drawn in the reach
    /// colours of the SELECTED toolpath's cutter: green where the cutter can
    /// form the surface to the operation's tolerance, red where it cannot.
    ///
    /// Defaults **on in the Toolpaths workspace**, which is where it draws:
    /// the operator's ask for P5 was "show the reach map when ANY finishing
    /// op is selected". It is self-gating, so on every selection that carries
    /// no reach question the derived
    /// `ViewportCallback::show_reach_overlay` gate is false and the plain
    /// model draws.
    ///
    /// It shares the model surface with `show_rest_heatmap`, and the Overlays
    /// panel makes that surface exclusive (UX §6.5), so switching this on
    /// clears the rest heatmap and the reverse. The rest heatmap is the side
    /// that defaults off.
    pub show_reach_map: bool,
    /// The dexel stock as cut. Before P6 no control could hide it — the
    /// derived gate read the workspace and `has_results()` only, while a
    /// comment claimed `show_stock` covered it (audit §2b, fix §6.8).
    pub show_sim_stock: bool,
    /// The tool-deflection panel egui paints over the viewport. Before P6
    /// it had no switch of any kind.
    pub show_tool_deflection: bool,
    /// Draw every generated toolpath of the active setup, rather than the
    /// selected one alone (WP27, plan §32).
    ///
    /// Defaults **off**. The operator ruled that a project with many
    /// toolpaths must not pay for all of them on every frame: the renderer
    /// issues a pipeline, a bind group, a vertex buffer and a draw per
    /// resident toolpath per frame, and the upload pass holds a GPU buffer
    /// for each one. The selected toolpath is what the operator reads, so it
    /// is what the viewport draws.
    ///
    /// Consumed at GPU-upload time, so it needs an upload trigger; the
    /// composite `overlay_upload_key` detector in `app.rs` is that trigger,
    /// and it carries the derived selection beside this flag.
    ///
    /// Simulation also defaults off, so entering playback never floods the
    /// viewport. The Toolpaths workspace names NO default, so an operator
    /// override survives a round trip.
    pub show_all_toolpaths: bool,
    /// Color mode for toolpath lines.
    pub toolpath_color_mode: ToolpathColorMode,
    /// Per-toolpath move-type visibility overlay — AND'd with the global
    /// `show_cutting` / `show_rapids` flags. Missing entries default to visible.
    ///
    /// Per-object, so it stays on the operation row (eye / C / R)
    /// and is deliberately NOT an Overlays registry row: the panel is
    /// per-scene (UX §6.7).
    pub toolpath_move_visibility: HashMap<ToolpathId, ToolpathMoveVisibility>,
    /// SpanKind visibility filter for the 3D renderer. When a kind is hidden,
    /// cut segments with that innermost span kind are dropped at upload time.
    pub span_kind_filter: SpanKindFilter,
    /// Geometry selection P4.4 ("Show me"): the items that the viewport
    /// flashes in the hover colour, until a time. A request, not an
    /// overlay flag: the frame loop clears it when the time passes.
    pub selection_flash: Option<SelectionFlash>,
}

/// The items that "Show me" flashes (geometry selection P4.4).
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionFlash {
    /// The toolpath whose items flash.
    pub toolpath: ToolpathId,
    /// The keys of the items, as the selection report gives them.
    pub keys: Vec<rs_cam_core::selection::MatchKey>,
    /// The egui time (s) at which the flash ends.
    pub until: f64,
}

/// How toolpath cutting moves are colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolpathColorMode {
    /// Standard palette color with Z-depth blend (per toolpath).
    #[default]
    Normal,
    /// Color by feed rate: green = nominal, yellow = reduced, red = heavily loaded.
    Engagement,
    /// Color each segment by the **achieved advance per tooth**
    /// (`effective_feed / (rpm × flutes)` — the quantity the chipload
    /// gate observes) against the matched vendor row's band. Blue =
    /// under-engaged, green = within band, orange/red = approaching or
    /// above the band ceiling, grey = no band or no sample.
    ///
    /// Named `Chipload` until 2026-08-08, when it also *measured*
    /// something else: an arc-mean chip thickness compared to an
    /// advance-per-tooth band (F-HEATMAP). The variant is GUI-session
    /// state only — it is not serialised into any project file — so the
    /// rename carries no wire compatibility.
    AdvancePerTooth,
}

impl ViewportState {
    /// The Setup column of the per-workspace default table (UX §6.4).
    ///
    /// The app opens an empty project in `Workspace::Setup` (operator
    /// ruling O4), so the constructed state must equal that column.
    /// Otherwise the first frame contradicts the table and the
    /// workspace-default sentry passes vacuously.
    pub fn new() -> Self {
        Self {
            show_grid: true,
            show_model: true,
            display_mode: rs_cam_core::settings::DisplayMode::ShadedWithEdges,
            show_stock: true,
            show_stock_solid: true,
            show_origin_axes: true,
            show_datum: true,
            show_obstacles: true,
            show_alignment_pins: true,
            show_flip_axis: true,
            show_pin_ghost: true,
            show_polygons: true,
            show_selection_states: false,
            show_selection_outline: false,
            show_open_path_ends: true,
            show_boundary_outline: false,
            show_orientation_gizmo: true,
            show_cutting: false,
            show_rapids: false,
            show_entry_markers: false,
            show_height_planes: false,
            show_collisions: false,
            show_tool_profile_preview: false,
            show_rest_heatmap: false,
            show_tier_preview: false,
            show_area_regions: false,
            show_reach_map: false,
            show_sim_stock: false,
            show_tool_deflection: false,
            show_all_toolpaths: false,
            toolpath_color_mode: ToolpathColorMode::Normal,
            toolpath_move_visibility: HashMap::new(),
            span_kind_filter: SpanKindFilter::default(),
            selection_flash: None,
        }
    }
}

impl Default for ViewportState {
    fn default() -> Self {
        Self::new()
    }
}

/// The dials that decide which toolpaths the viewport draws (WP27).
///
/// One value, built in one place, so the GPU upload and the click pick cannot
/// answer the question differently. A click that selects geometry the viewport
/// does not draw is the drift a second predicate produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolpathDrawFilter {
    /// The workspace. The Setup workspace draws no toolpath moves (R6,
    /// operator ruling Q3, 2026-10-30).
    pub workspace: super::Workspace,
    /// The selected toolpath, when the selection names one.
    pub selected: Option<ToolpathId>,
    /// Draw every generated toolpath rather than the selected one alone.
    pub show_all: bool,
}

impl ToolpathDrawFilter {
    /// Read the dials, each from the one place it lives.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: Selection::Toolpath)"
    )]
    pub fn from_state(state: &super::AppState) -> Self {
        Self {
            workspace: state.workspace,
            selected: match *state.focus() {
                super::selection::Selection::Toolpath(id) => Some(id),
                _ => None,
            },
            show_all: state.viewport.show_all_toolpaths,
        }
    }
}

/// Which toolpaths the viewport draws, in the order the caller supplied
/// (WP27, plan §32).
///
/// `rows` is `(id, visible, has_result)` in config order. The caller keeps its
/// own setup filter and its own palette index, so a hidden neighbour never
/// moves a toolpath's colour.
///
/// With nothing selected the answer is empty. That is the operator ruling:
/// the model and the stock still draw, and the operations list is the picker.
/// In the Setup workspace the answer is empty too (R6, ruling Q3): toolpaths
/// draw in Toolpaths and Simulation.
pub fn toolpaths_to_draw<I>(filter: ToolpathDrawFilter, rows: I) -> Vec<ToolpathId>
where
    I: IntoIterator<Item = (ToolpathId, bool, bool)>,
{
    if filter.workspace == super::Workspace::Setup {
        return Vec::new();
    }
    rows.into_iter()
        .filter(|&(id, visible, has_result)| {
            visible && has_result && (filter.show_all || filter.selected == Some(id))
        })
        .map(|(id, _, _)| id)
        .collect()
}

/// The one operation whose source vectors may appear in the viewport.
///
/// An explicit selection always wins. During Simulation, playback's current
/// boundary provides the useful fallback; elsewhere an unfocused viewport
/// draws no DXF/SVG source geometry.
pub fn vector_source_focus(
    selected: Option<ToolpathId>,
    simulation_current: Option<ToolpathId>,
) -> Option<ToolpathId> {
    selected.or(simulation_current)
}

pub fn vector_source_toolpath(state: &super::AppState) -> Option<ToolpathId> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "projection: only the named variant(s) carry this (named: Selection::Toolpath)"
    )]
    let selected = match *state.focus() {
        super::selection::Selection::Toolpath(id) => Some(id),
        _ => None,
    };
    let simulation_current = (state.workspace == super::Workspace::Simulation)
        .then(|| state.simulation.focused_toolpath())
        .flatten();
    // Playback is the active operation while simulating; a selection retained
    // from the Toolpaths workspace must not pin an unrelated source vector.
    if state.workspace == super::Workspace::Simulation {
        vector_source_focus(simulation_current, selected)
    } else {
        vector_source_focus(selected, None)
    }
}

/// One model drawing that the viewport draws (geometry selection P4.D).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingDraw {
    /// The drawing of the model of the vector-source toolpath
    /// ([`vector_source_toolpath`]): it draws in the frame of that
    /// toolpath's setup, with the P4.4 state colours.
    Toolpath {
        model_id: rs_cam_core::ids::ModelId,
        toolpath: ToolpathId,
    },
    /// A drawing that no drawn toolpath reads: it draws in the frame of
    /// the active setup, in the neutral colour (`colors::DRAWING_NEUTRAL`).
    Neutral { model_id: rs_cam_core::ids::ModelId },
}

/// The model drawings the viewport draws, in draw order (geometry
/// selection P4.D). Every visible model that holds a drawing item draws,
/// with or without a toolpath, so a DXF shows on import. The model of the
/// vector-source toolpath comes first and keeps its state colours; every
/// other visible drawing is [`DrawingDraw::Neutral`]. A model that the
/// operator hid (`OverlayPanelState::model_visibility`) does not draw.
///
/// This decides which MODEL geometry draws; the toolpath draw set stays
/// the selected toolpath only (WP27).
pub fn drawing_draws(state: &super::AppState) -> Vec<DrawingDraw> {
    let visibility = &state.overlays.model_visibility;
    let source = vector_source_toolpath(state).and_then(|id| {
        let (_, tc) = state.session().find_toolpath_config_by_id(id)?;
        Some((tc.model_id, id))
    });
    let mut draws = Vec::new();
    if let Some((model_id, toolpath)) = source
        && visibility.is_visible(model_id)
        && state
            .session()
            .models()
            .iter()
            // UX-7: a STEP model draws the edge items its toolpath
            // selects, at their Z (no neutral drawing).
            .any(|m| m.id == model_id && (m.items.has_drawing() || m.items.has_model_edges()))
    {
        draws.push(DrawingDraw::Toolpath { model_id, toolpath });
    }
    draws.extend(
        state
            .session()
            .models()
            .iter()
            .filter(|m| m.items.has_drawing() && visibility.is_visible(m.id))
            .filter(|m| source.is_none_or(|(model_id, _)| model_id != m.id))
            .map(|m| DrawingDraw::Neutral { model_id: m.id }),
    );
    draws
}

/// The draw gate of the height planes (live look round 3, operator): the
/// planes of the selected toolpath draw while the row is on
/// (`show_height_planes`, which pins them), or while the Heights tab of
/// that toolpath is on screen (`GuiState::active_toolpath_tab`, Toolpaths
/// workspace). The row reports the stored flag only; the tab is no flag.
pub fn height_planes_drawn(state: &super::AppState) -> bool {
    let super::selection::Selection::Toolpath(id) = *state.focus() else {
        return false;
    };
    if state.workspace == super::Workspace::Setup {
        // R6, ruling Q3: Setup draws no toolpath geometry.
        return false;
    }
    let heights_open = state.workspace == super::Workspace::Toolpaths
        && state.gui.active_toolpath_tab == Some((id, crate::ui::properties::ToolpathTab::Heights));
    state.viewport.show_height_planes || heights_open
}

#[cfg(test)]
mod height_planes_tests {
    use super::height_planes_drawn;
    use crate::state::selection::Selection;
    use crate::state::toolpath::ToolpathId;
    use crate::state::{AppState, Workspace};
    use crate::ui::properties::ToolpathTab;

    /// Live look round 3: the planes draw with the row on, or with the
    /// Heights tab of the selected toolpath open in Toolpaths; the row is
    /// off by default.
    #[test]
    fn the_height_planes_draw_with_the_heights_tab_or_the_row() {
        let id = ToolpathId::from_raw(3);
        let mut state = AppState::new();
        state.workspace = Workspace::Toolpaths;
        assert!(!state.viewport.show_height_planes, "off by default");
        assert!(!height_planes_drawn(&state), "no toolpath selected");
        let _ = state.set_focus(Selection::Toolpath(id));
        assert!(!height_planes_drawn(&state), "flag off, no tab");

        state.gui.active_toolpath_tab = Some((id, ToolpathTab::Heights));
        assert!(height_planes_drawn(&state), "the Heights tab shows them");
        state.gui.active_toolpath_tab = Some((id, ToolpathTab::Passes));
        assert!(!height_planes_drawn(&state), "another tab hides them");
        state.gui.active_toolpath_tab = Some((ToolpathId::from_raw(4), ToolpathTab::Heights));
        assert!(
            !height_planes_drawn(&state),
            "the Heights tab of another toolpath does not count"
        );
        state.gui.active_toolpath_tab = Some((id, ToolpathTab::Heights));
        state.workspace = Workspace::Simulation;
        assert!(
            !height_planes_drawn(&state),
            "the properties tab does not show in Simulation"
        );

        state.viewport.show_height_planes = true;
        state.gui.active_toolpath_tab = None;
        assert!(height_planes_drawn(&state), "the row pins them");
        let _ = state.set_focus(Selection::None);
        assert!(!height_planes_drawn(&state), "no toolpath, no planes");
    }
}
