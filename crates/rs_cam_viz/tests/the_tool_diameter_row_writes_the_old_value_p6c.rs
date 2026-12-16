//! GUI fix plan Stage 5 P6c: the tool diameter row of the Tool panel is
//! `PropRow::number` with `NumberSpec::length_units`. Before P6c the row
//! drew its own raw `DragValue` (speed 0.1, the `ToolDimension::Diameter`
//! range, no clamp of a stored value, the parser
//! `size_units::parse_length_entry`, and in inches the formatter
//! `size_units::entry_text`). The tool diameter feeds every feed, load and
//! collision number, so the same input must store the same value.
//!
//! The test drives the real Tool panel (`properties::draw`) and the old
//! raw field with the same drags and the same typed entries, in mm and in
//! inches. It compares the stored `f64` bits and the painted value text.
//!
//! The old field lives only in this test: a raw `DragValue` in `tool.rs`
//! fails `component_contracts_up2`. The test writes no file.
//!
//! ```text
//! cargo test -p rs_cam_viz -q --test the_tool_diameter_row_writes_the_old_value_p6c
//! ```

#![expect(
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

use rs_cam_core::compute::tool_config::{SizeUnits, ToolConfig, ToolDimension, ToolId, ToolType};
use rs_cam_core::session::ProjectSessionBuilder;
use rs_cam_core::tool::size_units;
use rs_cam_viz::state::AppState;
use rs_cam_viz::state::selection::Selection;
use rs_cam_viz::ui::{automation, properties, tokens};

/// The project tool.
const TOOL: ToolId = ToolId::from_raw(0);

/// The stored diameter at the start of each case, in mm.
const START_MM: f64 = 6.0;

/// The label of the diameter row of an end mill
/// (`ToolConfig::diameter_field_label`).
const LABEL: &str = "Diameter \u{00D8}";

/// One input of a case: a drag by some points, or a typed text.
#[derive(Clone, Copy, Debug)]
enum Input {
    Drag(f32),
    Type(&'static str),
}

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    tokens::apply(&ctx);
    tokens::apply_fonts(&ctx);
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warmup.textures_delta.clear();
    ctx
}

fn press(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn enter() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// The events of each frame of `input` on a field at `centre`. Frame 0
/// lays the field out; the last frame is idle.
fn script(input: Input, centre: egui::Pos2) -> Vec<Vec<egui::Event>> {
    match input {
        Input::Drag(dx) => {
            let moved = centre + egui::vec2(dx, 0.0);
            vec![
                vec![egui::Event::PointerMoved(centre), press(centre, true)],
                vec![egui::Event::PointerMoved(
                    centre + egui::vec2(dx / 2.0, 0.0),
                )],
                vec![egui::Event::PointerMoved(moved)],
                vec![press(moved, false)],
                Vec::new(),
            ]
        }
        // A click gives the field the focus and selects all its text
        // (egui `DragValue`); the text then replaces it, and Enter commits.
        Input::Type(text) => vec![
            vec![egui::Event::PointerMoved(centre), press(centre, true)],
            vec![press(centre, false)],
            vec![egui::Event::Text(text.to_owned())],
            vec![enter()],
            Vec::new(),
        ],
    }
}

/// The painted texts of one frame.
fn texts(out: &egui::FullOutput) -> Vec<String> {
    out.shapes
        .iter()
        .filter_map(|c| {
            if let egui::Shape::Text(t) = &c.shape {
                Some(t.galley.text().to_owned())
            } else {
                None
            }
        })
        .collect()
}

/// The old raw field: `input` on it. Returns the stored value and the
/// painted texts of the idle frame after the input.
fn old_field(units: SizeUnits, input: Input) -> (f64, Vec<String>) {
    let ctx = ctx();
    let mut value = START_MM;
    let range = ToolDimension::Diameter.ui_range(value);
    let draw = |events: Vec<egui::Event>, value: &mut f64| {
        let mut rect = egui::Rect::NOTHING;
        let raw = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            ui.set_max_width(340.0);
            let drag = egui::DragValue::new(value)
                .speed(0.1)
                .range(range.clone())
                .clamp_existing_to_range(false)
                .custom_parser(move |text| size_units::parse_length_entry(text, units));
            let drag = match units {
                SizeUnits::Imperial => {
                    drag.custom_formatter(move |mm, _| size_units::entry_text(mm, units))
                }
                SizeUnits::Metric => drag,
            };
            rect = ui.add_sized(egui::vec2(120.0, 20.0), drag).rect;
        });
        out.textures_delta.clear();
        (texts(&out), rect)
    };
    let (_, rect) = draw(Vec::new(), &mut value);
    let mut painted = Vec::new();
    for events in script(input, rect.center()) {
        painted = draw(events, &mut value).0;
    }
    (value, painted)
}

fn project_tool(units: SizeUnits) -> ToolConfig {
    let mut tool = ToolConfig::test_default(TOOL, ToolType::EndMill);
    tool.name = "p6c tool".to_owned();
    tool.diameter = START_MM;
    tool.size_units = Some(units);
    tool
}

/// The real Tool panel: `input` on its diameter row. Returns the diameter
/// of the draft and the painted texts of the idle frame after the input.
fn new_row(units: SizeUnits, input: Input) -> (f64, Vec<String>) {
    let ctx = ctx();
    let mut state = AppState::new();
    state.replace_session(
        ProjectSessionBuilder::new()
            .tool(project_tool(units))
            .build(),
    );
    let _ = state.set_focus(Selection::Tool(TOOL));
    let frame = |events: Vec<egui::Event>, state: &mut AppState| {
        let raw = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 1400.0),
            )),
            ..Default::default()
        };
        let mut sent = Vec::new();
        let mut out = ctx.run_ui(raw, |ui| {
            automation::begin_frame(ui.ctx());
            properties::draw(ui, state, &mut sent);
        });
        out.textures_delta.clear();
        texts(&out)
    };
    let _ = frame(Vec::new(), &mut state);
    let _ = frame(Vec::new(), &mut state);
    let snapshot = automation::snapshot(&ctx);
    let Some(field) = snapshot.widgets.values().find(|w| w.label == LABEL) else {
        panic!("no field {LABEL:?} in the Tool panel");
    };
    // The value well is the right part of the control area; the unit
    // slot of a metric row is at its right end.
    let centre = egui::pos2(field.rect.center().x, field.rect.center().y);
    let mut painted = Vec::new();
    for events in script(input, centre) {
        painted = frame(events, &mut state);
    }
    let diameter = state.history.tool_draft.as_ref().map_or_else(
        || {
            state
                .session()
                .tools()
                .iter()
                .find(|t| t.id == TOOL)
                .map_or(f64::NAN, |t| t.diameter)
        },
        |(_, draft)| draft.diameter,
    );
    (diameter, painted)
}

/// The drags and the typed entries of each unit. The typed entries are
/// the grammar of `size_units::parse_length_entry`: a decimal, a fraction,
/// a mixed fraction, each with no unit or with `mm`, `"`, `in`; plus a
/// value over the range and two texts that the parser refuses.
const CASES: &[(SizeUnits, Input)] = &[
    (SizeUnits::Metric, Input::Drag(7.0)),
    (SizeUnits::Metric, Input::Drag(23.0)),
    (SizeUnits::Metric, Input::Drag(-11.0)),
    (SizeUnits::Metric, Input::Type("6.35")),
    (SizeUnits::Metric, Input::Type("8")),
    (SizeUnits::Metric, Input::Type("1/4")),
    (SizeUnits::Metric, Input::Type("1/4\"")),
    (SizeUnits::Metric, Input::Type("0.25in")),
    (SizeUnits::Metric, Input::Type("12mm")),
    (SizeUnits::Metric, Input::Type("500")),
    (SizeUnits::Metric, Input::Type("abc")),
    (SizeUnits::Metric, Input::Type("-3")),
    (SizeUnits::Imperial, Input::Drag(7.0)),
    (SizeUnits::Imperial, Input::Drag(-11.0)),
    (SizeUnits::Imperial, Input::Type("1/4")),
    (SizeUnits::Imperial, Input::Type("0.25")),
    (SizeUnits::Imperial, Input::Type("1-1/4")),
    (SizeUnits::Imperial, Input::Type("1 1/4")),
    (SizeUnits::Imperial, Input::Type("3/8\"")),
    (SizeUnits::Imperial, Input::Type("6mm")),
    (SizeUnits::Imperial, Input::Type("5in")),
    (SizeUnits::Imperial, Input::Type("abc")),
];

/// GUI fix plan Stage 5 P6c: each input of [`CASES`] stores the same
/// diameter through the kit row of the Tool panel as through the old raw
/// field, and the row paints the old value text.
#[test]
fn the_diameter_row_stores_what_the_old_field_stored_p6c() {
    let mut still = Vec::new();
    for &(units, input) in CASES {
        let (old, old_texts) = old_field(units, input);
        let (new, new_texts) = new_row(units, input);
        assert_eq!(
            new.to_bits(),
            old.to_bits(),
            "{units:?} {input:?}: the kit row stores {new}, the old field {old}"
        );
        if old.to_bits() == START_MM.to_bits() {
            still.push(format!("{units:?} {input:?}"));
        }
        let Some(value_text) = old_texts.first() else {
            panic!("{units:?} {input:?}: the old field paints no text");
        };
        assert!(
            new_texts.contains(value_text),
            "{units:?} {input:?}: the kit row does not paint {value_text:?}"
        );
    }
    // Non-vacuity: every input moves the old field, except the texts that
    // the parser refuses ("abc", "-3") and "6mm" (the start value).
    assert_eq!(
        still,
        [
            "Metric Type(\"abc\")",
            "Metric Type(\"-3\")",
            "Imperial Type(\"6mm\")",
            "Imperial Type(\"abc\")",
        ],
        "the inputs that left the old field at {START_MM} mm"
    );
}

/// Non-vacuity of the imperial text: a 1/4" tool paints `1/4"` in the
/// inch row, the text of `size_units::entry_text`.
#[test]
fn an_inch_row_paints_the_inch_text_p6c() {
    let (stored, painted) = new_row(SizeUnits::Imperial, Input::Type("1/4"));
    let inch = size_units::entry_text(stored, SizeUnits::Imperial);
    assert_eq!(inch, "1/4\"", "the parser gives {stored} mm");
    assert!(painted.contains(&inch), "{inch:?} not in {painted:?}");
}
