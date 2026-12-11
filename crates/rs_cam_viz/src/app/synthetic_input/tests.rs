//! Sentries of the `ui_input` sequencer: the frame order of each action
//! (pure), and a bare `egui::Context` that the events drive.

use super::*;

/// Play the whole sequence with no pass in between, one frame per step.
fn all_frames(actions: &[InputAction], settle: u8) -> Vec<SyntheticFrame> {
    let mut sequencer = InputSequencer::new(actions, settle);
    let mut frames = Vec::new();
    while let Some(frame) = sequencer.emit().cloned() {
        // A second emit before the pass spends the step gives nothing.
        assert!(sequencer.emit().is_none());
        assert!(sequencer.advance());
        frames.push(frame);
    }
    assert!(sequencer.is_done());
    assert_eq!(sequencer.frames_used() as usize, frames.len());
    assert_eq!(sequencer.actions_applied(), actions.len());
    frames
}

fn press(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    }
}

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))
}

#[test]
fn a_click_moves_then_presses_then_releases_on_three_frames() {
    let pos = egui::pos2(10.0, 20.0);
    let frames = all_frames(
        &[InputAction::Click {
            pos,
            button: PointerButton::Primary,
            count: 1,
            modifiers: Modifiers::NONE,
        }],
        0,
    );
    let events: Vec<Vec<Event>> = frames.into_iter().map(|f| f.events).collect();
    assert_eq!(
        events,
        vec![
            vec![Event::PointerMoved(pos)],
            vec![press(pos, PointerButton::Primary, true, Modifiers::NONE)],
            vec![press(pos, PointerButton::Primary, false, Modifiers::NONE)],
        ]
    );
}

#[test]
fn a_double_click_presses_and_releases_two_times() {
    let pos = egui::pos2(5.0, 5.0);
    let modifiers = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let frames = all_frames(
        &[InputAction::Click {
            pos,
            button: PointerButton::Secondary,
            count: 2,
            modifiers,
        }],
        0,
    );
    assert_eq!(frames.len(), 6);
    let b = PointerButton::Secondary;
    assert_eq!(
        frames[0].events,
        vec![Event::ModifiersChanged(modifiers), Event::PointerMoved(pos)]
    );
    assert_eq!(frames[1].events, vec![press(pos, b, true, modifiers)]);
    assert_eq!(frames[2].events, vec![press(pos, b, false, modifiers)]);
    assert_eq!(frames[3].events, vec![press(pos, b, true, modifiers)]);
    assert_eq!(frames[4].events, vec![press(pos, b, false, modifiers)]);
    assert_eq!(
        frames[5].events,
        vec![Event::ModifiersChanged(Modifiers::NONE)]
    );
}

#[test]
fn a_drag_presses_moves_in_steps_and_releases() {
    let from = egui::pos2(0.0, 0.0);
    let to = egui::pos2(60.0, 120.0);
    let frames = all_frames(
        &[InputAction::Drag {
            from,
            to,
            button: PointerButton::Primary,
        }],
        0,
    );
    let steps = usize::from(DRAG_STEPS);
    assert!(steps >= 4);
    assert_eq!(frames.len(), 3 + steps);
    assert_eq!(frames[0].events, vec![Event::PointerMoved(from)]);
    assert_eq!(
        frames[1].events,
        vec![press(from, PointerButton::Primary, true, Modifiers::NONE)]
    );
    for (i, frame) in frames[2..2 + steps].iter().enumerate() {
        let t = (i + 1) as f32 / steps as f32;
        assert_eq!(frame.events, vec![Event::PointerMoved(from.lerp(to, t))]);
    }
    assert_eq!(
        frames[2 + steps].events,
        vec![press(to, PointerButton::Primary, false, Modifiers::NONE)]
    );
}

#[test]
fn a_wait_and_the_settle_frames_carry_no_events() {
    let frames = all_frames(
        &[
            InputAction::Move {
                pos: egui::pos2(1.0, 1.0),
            },
            InputAction::Wait { frames: 3 },
        ],
        DEFAULT_SETTLE_FRAMES,
    );
    assert_eq!(frames.len(), 1 + 3 + usize::from(DEFAULT_SETTLE_FRAMES));
    assert!(frames[1..].iter().all(|f| f.events.is_empty()));
    assert!(
        frames
            .iter()
            .flat_map(|f| &f.events)
            .all(|e| !matches!(e, Event::PointerGone))
    );
}

#[test]
fn the_sequence_is_done_only_after_the_settle_frames() {
    let mut sequencer = InputSequencer::new(
        &[InputAction::Text {
            text: "a".to_owned(),
        }],
        2,
    );
    // An advance with no emit spends nothing.
    assert!(!sequencer.advance());
    for _ in 0..3 {
        assert!(!sequencer.is_done());
        assert!(sequencer.emit().is_some());
        assert!(sequencer.advance());
    }
    assert!(sequencer.is_done());
    assert_eq!(sequencer.frames_used(), 3);
    assert!(sequencer.emit().is_none());
}

#[test]
fn a_key_presses_then_releases_and_text_is_one_event() {
    let modifiers = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    let frames = all_frames(
        &[
            InputAction::Key {
                key: Key::Escape,
                modifiers,
            },
            InputAction::Text {
                text: "ab".to_owned(),
            },
            InputAction::Scroll {
                pos: egui::pos2(3.0, 4.0),
                delta: egui::vec2(0.0, -40.0),
            },
        ],
        0,
    );
    assert_eq!(frames.len(), 6);
    let key = |pressed| Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    assert_eq!(
        frames[0].events,
        vec![Event::ModifiersChanged(modifiers), key(true)]
    );
    assert_eq!(frames[1].events, vec![key(false)]);
    assert_eq!(
        frames[2].events,
        vec![Event::ModifiersChanged(Modifiers::NONE)]
    );
    assert_eq!(frames[3].events, vec![Event::Text("ab".to_owned())]);
    assert_eq!(
        frames[4].events,
        vec![Event::PointerMoved(egui::pos2(3.0, 4.0))]
    );
    assert!(matches!(
        frames[5].events[..],
        [Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            ..
        }]
    ));
}

#[test]
fn a_bad_action_list_is_refused() {
    let click = |x: f32, y: f32, count: u8| InputAction::Click {
        pos: egui::pos2(x, y),
        button: PointerButton::Primary,
        count,
        modifiers: Modifiers::NONE,
    };
    assert!(validate(&[click(799.0, 599.0, 1), click(0.0, 0.0, 2)], screen()).is_ok());
    let refused: Vec<Vec<InputAction>> = vec![
        Vec::new(),
        vec![InputAction::Wait { frames: 1 }; MAX_ACTIONS + 1],
        vec![click(f32::NAN, 1.0, 1)],
        vec![click(1.0, f32::INFINITY, 1)],
        vec![click(801.0, 1.0, 1)],
        vec![click(1.0, -0.5, 1)],
        vec![click(1.0, 1.0, 3)],
        vec![click(1.0, 1.0, 0)],
        vec![InputAction::Drag {
            from: egui::pos2(1.0, 1.0),
            to: egui::pos2(900.0, 1.0),
            button: PointerButton::Primary,
        }],
        vec![InputAction::Scroll {
            pos: egui::pos2(1.0, 1.0),
            delta: egui::vec2(f32::NAN, 0.0),
        }],
        vec![InputAction::Wait { frames: 0 }],
        vec![InputAction::Wait {
            frames: MAX_WAIT_FRAMES + 1,
        }],
    ];
    for actions in refused {
        let reason = validate(&actions, screen()).unwrap_err();
        assert!(reason.contains("No action was applied"), "{reason}");
    }
}

/// What one pass of the bare test UI saw.
struct Seen {
    menu_button: Rect,
    combo: Rect,
    item: Option<Rect>,
    option_two: Option<Rect>,
    item_clicks: u32,
    popup_open_in_pass: bool,
}

/// A bare `egui::Context` with a menu and a combo box, driven pass by pass.
struct BareUi {
    ctx: egui::Context,
    pass: u32,
    choice: u8,
    seen: Seen,
}

impl BareUi {
    fn new() -> Self {
        let mut ui = Self {
            ctx: egui::Context::default(),
            pass: 0,
            choice: 1,
            seen: Seen {
                menu_button: Rect::NOTHING,
                combo: Rect::NOTHING,
                item: None,
                option_two: None,
                item_clicks: 0,
                popup_open_in_pass: false,
            },
        };
        ui.run(Vec::new());
        ui
    }

    fn run(&mut self, events: Vec<Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(screen()),
            time: Some(f64::from(self.pass) / 60.0),
            events,
            ..egui::RawInput::default()
        };
        self.pass += 1;
        let mut item = None;
        let mut option_two = None;
        let mut clicks = 0;
        let mut menu_button = Rect::NOTHING;
        let mut combo = Rect::NOTHING;
        let mut popup_open_in_pass = false;
        let choice = &mut self.choice;
        let mut output = self.ctx.run_ui(raw, |ui| {
            let menu = ui.menu_button("File", |ui| {
                let response = ui.button("Item");
                item = Some(response.rect);
                if response.clicked() {
                    clicks += 1;
                }
            });
            menu_button = menu.response.rect;
            let combo_response = egui::ComboBox::from_id_salt("combo")
                .selected_text(format!("{choice}"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(choice, 1, "One");
                    option_two = Some(ui.selectable_value(choice, 2, "Two").rect);
                });
            combo = combo_response.response.rect;
            popup_open_in_pass = ui.ctx().any_popup_open();
        });
        // No painter takes the font texture; drop it on purpose.
        output.textures_delta.clear();
        self.seen = Seen {
            menu_button,
            combo,
            item,
            option_two,
            item_clicks: self.seen.item_clicks + clicks,
            popup_open_in_pass,
        };
    }

    fn play(&mut self, actions: &[InputAction]) {
        validate(actions, screen()).unwrap();
        let mut sequencer = InputSequencer::new(actions, DEFAULT_SETTLE_FRAMES);
        while !sequencer.is_done() {
            let frame = sequencer.emit().cloned().unwrap_or_default();
            self.run(frame.events);
            assert!(sequencer.advance());
        }
    }

    fn popup_open(&self) -> bool {
        egui::Popup::is_any_open(&self.ctx)
    }
}

fn left_click(pos: Pos2) -> InputAction {
    InputAction::Click {
        pos,
        button: PointerButton::Primary,
        count: 1,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn the_events_open_a_menu_click_its_item_and_escape_closes_it() {
    let mut ui = BareUi::new();
    let menu_button = ui.seen.menu_button;
    assert!(menu_button.is_positive());
    assert!(ui.seen.item.is_none());
    assert!(!ui.popup_open());

    // A click on the menu button opens the menu: its item shows.
    ui.play(&[left_click(menu_button.center())]);
    let item = ui.seen.item.expect("the menu shows its item");
    assert!(ui.popup_open());
    assert!(ui.seen.popup_open_in_pass);

    // A click on the item triggers it, and the menu closes.
    ui.play(&[left_click(item.center())]);
    assert_eq!(ui.seen.item_clicks, 1);
    assert!(ui.seen.item.is_none());
    assert!(!ui.popup_open());
    assert!(!ui.seen.popup_open_in_pass);

    // Open it again; Escape closes it.
    ui.play(&[left_click(menu_button.center())]);
    assert!(ui.seen.item.is_some());
    ui.play(&[InputAction::Key {
        key: Key::Escape,
        modifiers: Modifiers::NONE,
    }]);
    assert!(ui.seen.item.is_none());
    assert!(!ui.popup_open());
    assert!(!ui.seen.popup_open_in_pass);
    assert_eq!(ui.seen.item_clicks, 1);
}

#[test]
fn the_events_open_a_combo_box_and_pick_an_option() {
    let mut ui = BareUi::new();
    let combo = ui.seen.combo;
    assert!(combo.is_positive());
    assert_eq!(ui.choice, 1);

    ui.play(&[left_click(combo.center())]);
    assert!(ui.popup_open());
    let option_two = ui
        .seen
        .option_two
        .expect("the open combo box shows its options");

    ui.play(&[left_click(option_two.center())]);
    assert_eq!(ui.choice, 2);
    assert!(ui.seen.option_two.is_none());
    assert!(!ui.popup_open());
}
