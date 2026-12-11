//! The synthetic input sequencer of the MCP `ui_input` tool.
//!
//! The sequencer is pure: it holds no window, no context and no
//! controller. It takes a validated action list and gives, frame by
//! frame, the `egui::Event`s of that frame. `RsCamApp::raw_input_hook`
//! appends them to the raw input; the end of the pass spends the step.
//!
//! Rules:
//!
//! - A click is `PointerMoved` on one frame, the press on the next frame
//!   and the release on the next frame. A press and its release never
//!   share a frame.
//! - A double click repeats the press and the release, so egui counts two
//!   clicks.
//! - A drag is a press, [`DRAG_STEPS`] interpolated `PointerMoved` frames
//!   and a release.
//! - After the last action, [`InputSequencer::is_done`] stays false for
//!   `settle_frames` more frames.
//! - The sequencer never emits `PointerGone`, so a hover stays.
//! - egui 0.36 keeps the modifier state from `Event::ModifiersChanged`
//!   (the raw input has no modifier field). An action with modifiers puts
//!   `ModifiersChanged(modifiers)` first on its first frame, and one more
//!   frame after its last frame gives `ModifiersChanged(Modifiers::NONE)`.
//!   So the click or the key frame reads the modifiers in `InputState`.
//!
//! Two calls advance it, and they are separate on purpose. eframe calls
//! the raw input hook also when the window is minimised, and then keeps
//! the raw input for the next pass. [`InputSequencer::emit`] gives each
//! step one time only, and only [`InputSequencer::advance`] (at the end of
//! a real pass) moves to the next step. So a step cannot repeat, and two
//! steps cannot fall into one pass.

use std::collections::VecDeque;

use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, TouchPhase, Vec2};

/// The most actions one `ui_input` call takes.
pub const MAX_ACTIONS: usize = 16;

/// The most frames one `wait` action lets pass.
pub const MAX_WAIT_FRAMES: u8 = 120;

/// The settle frames after the last action when the call gives none.
pub const DEFAULT_SETTLE_FRAMES: u8 = 2;

/// The interpolated `PointerMoved` frames of a drag, between the press and
/// the release.
pub const DRAG_STEPS: u8 = 6;

/// One validated input action.
#[derive(Debug, Clone, PartialEq)]
pub enum InputAction {
    /// Move the pointer (a hover).
    Move {
        /// The pointer position in logical points.
        pos: Pos2,
    },
    /// Move the pointer, then press and release a button `count` times.
    Click {
        /// The pointer position in logical points.
        pos: Pos2,
        /// The button.
        button: PointerButton,
        /// 1 for a click, 2 for a double click.
        count: u8,
        /// The modifier keys held during the click.
        modifiers: Modifiers,
    },
    /// Press at `from`, move in steps, release at `to`.
    Drag {
        /// The press position in logical points.
        from: Pos2,
        /// The release position in logical points.
        to: Pos2,
        /// The button.
        button: PointerButton,
    },
    /// Move the pointer, then turn the wheel.
    Scroll {
        /// The pointer position in logical points.
        pos: Pos2,
        /// The wheel delta in logical points.
        delta: Vec2,
    },
    /// Press and release one key.
    Key {
        /// The key.
        key: Key,
        /// The modifier keys held during the key press.
        modifiers: Modifiers,
    },
    /// Type text.
    Text {
        /// The text.
        text: String,
    },
    /// Let frames pass with no input.
    Wait {
        /// The frames to let pass.
        frames: u8,
    },
}

impl InputAction {
    /// The positions this action puts the pointer at.
    fn positions(&self) -> Vec<Pos2> {
        match self {
            Self::Move { pos } | Self::Click { pos, .. } | Self::Scroll { pos, .. } => vec![*pos],
            Self::Drag { from, to, .. } => vec![*from, *to],
            Self::Key { .. } | Self::Text { .. } | Self::Wait { .. } => Vec::new(),
        }
    }
}

/// Check an action list against the window. `Err` names the first fault;
/// a refused list applies no action.
pub fn validate(actions: &[InputAction], screen: Rect) -> Result<(), String> {
    if actions.is_empty() || actions.len() > MAX_ACTIONS {
        return Err(format!(
            "ui_input REFUSED: `actions` holds {} actions; give 1 to {MAX_ACTIONS}. \
             No action was applied.",
            actions.len()
        ));
    }
    for (index, action) in actions.iter().enumerate() {
        for pos in action.positions() {
            if !pos.x.is_finite() || !pos.y.is_finite() {
                return Err(format!(
                    "ui_input REFUSED: action {index} has a coordinate that is not a finite \
                     number. No action was applied."
                ));
            }
            let inside = pos.x >= screen.min.x
                && pos.x <= screen.max.x
                && pos.y >= screen.min.y
                && pos.y <= screen.max.y;
            if !inside {
                return Err(format!(
                    "ui_input REFUSED: action {index} puts the pointer at [{}, {}], outside \
                     the window [{}, {}] to [{}, {}] in logical points. Divide a screenshot \
                     pixel by pixels_per_point. No action was applied.",
                    pos.x, pos.y, screen.min.x, screen.min.y, screen.max.x, screen.max.y
                ));
            }
        }
        match action {
            InputAction::Click { count, .. } if !(1..=2).contains(count) => {
                return Err(format!(
                    "ui_input REFUSED: action {index} has click count {count}; give 1 or 2. \
                     No action was applied."
                ));
            }
            InputAction::Scroll { delta, .. } if !delta.x.is_finite() || !delta.y.is_finite() => {
                return Err(format!(
                    "ui_input REFUSED: action {index} has a wheel delta that is not a finite \
                     number. No action was applied."
                ));
            }
            InputAction::Wait { frames } if !(1..=MAX_WAIT_FRAMES).contains(frames) => {
                return Err(format!(
                    "ui_input REFUSED: action {index} waits {frames} frames; give 1 to \
                     {MAX_WAIT_FRAMES}. No action was applied."
                ));
            }
            InputAction::Move { .. }
            | InputAction::Click { .. }
            | InputAction::Drag { .. }
            | InputAction::Scroll { .. }
            | InputAction::Key { .. }
            | InputAction::Text { .. }
            | InputAction::Wait { .. } => {}
        }
    }
    Ok(())
}

/// The input of one frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyntheticFrame {
    /// The events to append to the raw input of the frame.
    pub events: Vec<Event>,
    /// True on the last frame of an action.
    ends_action: bool,
}

impl SyntheticFrame {
    fn new(events: Vec<Event>) -> Self {
        Self {
            events,
            ends_action: false,
        }
    }
}

/// The frame-by-frame player of one action list.
#[derive(Debug, Clone)]
pub struct InputSequencer {
    frames: VecDeque<SyntheticFrame>,
    emitted: bool,
    frames_used: u32,
    actions_applied: usize,
    action_count: usize,
}

impl InputSequencer {
    /// Build the frames of a validated action list, then `settle_frames`
    /// empty frames.
    pub fn new(actions: &[InputAction], settle_frames: u8) -> Self {
        let mut frames = VecDeque::new();
        for action in actions {
            let start = frames.len();
            push_action_frames(&mut frames, action);
            if frames.len() > start
                && let Some(last) = frames.back_mut()
            {
                last.ends_action = true;
            }
        }
        for _ in 0..settle_frames {
            frames.push_back(SyntheticFrame::default());
        }
        Self {
            frames,
            emitted: false,
            frames_used: 0,
            actions_applied: 0,
            action_count: actions.len(),
        }
    }

    /// The input of the current step, one time only. `None` when the step
    /// was given already and no pass spent it yet, or when the sequence is
    /// done.
    pub fn emit(&mut self) -> Option<&SyntheticFrame> {
        if self.emitted {
            return None;
        }
        let frame = self.frames.front()?;
        self.emitted = true;
        Some(frame)
    }

    /// Spend the step that [`Self::emit`] gave. Call this at the end of a
    /// real pass. Returns true when a step was spent.
    pub fn advance(&mut self) -> bool {
        if !self.emitted {
            return false;
        }
        self.emitted = false;
        let Some(frame) = self.frames.pop_front() else {
            return false;
        };
        self.frames_used += 1;
        if frame.ends_action {
            self.actions_applied += 1;
        }
        true
    }

    /// True when every step and every settle frame is spent.
    pub fn is_done(&self) -> bool {
        self.frames.is_empty()
    }

    /// The frames spent so far.
    pub fn frames_used(&self) -> u32 {
        self.frames_used
    }

    /// The actions that are fully applied.
    pub fn actions_applied(&self) -> usize {
        self.actions_applied
    }

    /// The actions of the list.
    pub fn action_count(&self) -> usize {
        self.action_count
    }
}

fn button_event(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    }
}

fn push_action_frames(frames: &mut VecDeque<SyntheticFrame>, action: &InputAction) {
    let start = frames.len();
    let held = match action {
        InputAction::Move { pos } => {
            frames.push_back(SyntheticFrame::new(vec![Event::PointerMoved(*pos)]));
            Modifiers::NONE
        }
        InputAction::Click {
            pos,
            button,
            count,
            modifiers,
        } => {
            frames.push_back(SyntheticFrame::new(vec![Event::PointerMoved(*pos)]));
            for _ in 0..*count {
                for pressed in [true, false] {
                    frames.push_back(SyntheticFrame::new(vec![button_event(
                        *pos, *button, pressed, *modifiers,
                    )]));
                }
            }
            *modifiers
        }
        InputAction::Drag { from, to, button } => {
            frames.push_back(SyntheticFrame::new(vec![Event::PointerMoved(*from)]));
            frames.push_back(SyntheticFrame::new(vec![button_event(
                *from,
                *button,
                true,
                Modifiers::NONE,
            )]));
            for step in 1..=DRAG_STEPS {
                let t = f32::from(step) / f32::from(DRAG_STEPS);
                frames.push_back(SyntheticFrame::new(vec![Event::PointerMoved(
                    from.lerp(*to, t),
                )]));
            }
            frames.push_back(SyntheticFrame::new(vec![button_event(
                *to,
                *button,
                false,
                Modifiers::NONE,
            )]));
            Modifiers::NONE
        }
        InputAction::Scroll { pos, delta } => {
            frames.push_back(SyntheticFrame::new(vec![Event::PointerMoved(*pos)]));
            frames.push_back(SyntheticFrame::new(vec![Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: *delta,
                phase: TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }]));
            Modifiers::NONE
        }
        InputAction::Key { key, modifiers } => {
            for pressed in [true, false] {
                frames.push_back(SyntheticFrame::new(vec![Event::Key {
                    key: *key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: *modifiers,
                }]));
            }
            *modifiers
        }
        InputAction::Text { text } => {
            frames.push_back(SyntheticFrame::new(vec![Event::Text(text.clone())]));
            Modifiers::NONE
        }
        InputAction::Wait { frames: count } => {
            for _ in 0..*count {
                frames.push_back(SyntheticFrame::new(Vec::new()));
            }
            Modifiers::NONE
        }
    };
    if !held.is_none() {
        if let Some(first) = frames.get_mut(start) {
            first.events.insert(0, Event::ModifiersChanged(held));
        }
        frames.push_back(SyntheticFrame::new(vec![Event::ModifiersChanged(
            Modifiers::NONE,
        )]));
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests;
