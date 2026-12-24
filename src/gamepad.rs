//! Controllers: from what they send to what it means here.
//!
//! Buttons are named by their position, so the same layout works for every brand: `South` is A
//! on an Xbox controller and the cross on a PlayStation one.

use gilrs::{Axis, Button, EventType, GamepadId, Gilrs, GilrsBuilder, MappingSource};
use serde::{Deserialize, Serialize};

const SONY: u16 = 0x054c;
const MICROSOFT: u16 = 0x045e;

/// How far the stick has to go to count as pressed, and how close to the center to count as
/// released. They are apart so that a hand that trembles does not press many times.
const STICK_PRESS: f32 = 0.6;
const STICK_RELEASE: f32 = 0.4;

/// The symbols of the buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Xbox,
    Playstation,
}

impl Family {
    /// Other brands copy the layout of Xbox.
    pub fn of(vendor: Option<u16>, name: &str) -> Self {
        let name = name.to_lowercase();
        let sony = [
            "dualsense",
            "dualshock",
            "playstation",
            "sony",
            "ps3",
            "ps4",
            "ps5",
        ];
        match vendor {
            Some(SONY) => Self::Playstation,
            Some(MICROSOFT) => Self::Xbox,
            _ if sony.iter().any(|word| name.contains(word)) => Self::Playstation,
            _ => Self::Xbox,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    /// Play the game or press what has the focus
    Accept,
    Back,
    Search,
    GameMenu,
    PreviousSource,
    NextSource,
    MainMenu,
}

impl Action {
    fn of(button: Button) -> Option<Self> {
        Some(match button {
            Button::DPadUp => Self::Up,
            Button::DPadDown => Self::Down,
            Button::DPadLeft => Self::Left,
            Button::DPadRight => Self::Right,
            Button::South => Self::Accept,
            Button::East => Self::Back,
            Button::North => Self::Search,
            Button::West => Self::GameMenu,
            Button::LeftTrigger => Self::PreviousSource,
            Button::RightTrigger => Self::NextSource,
            Button::Start => Self::MainMenu,
            _ => return None,
        })
    }

    fn is_direction(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Left | Self::Right)
    }
}

/// Something a controller did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Connected(usize, Family),
    Disconnected(usize),
    Button(usize, Button, bool),
    /// The left stick: right and up are positive.
    Stick(usize, Axis, f32),
}

impl Event {
    pub fn pad(self) -> usize {
        match self {
            Self::Connected(pad, _)
            | Self::Disconnected(pad)
            | Self::Button(pad, ..)
            | Self::Stick(pad, ..) => pad,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Holder {
    Button(usize, Button),
    Stick(usize),
}

/// Turns events into actions, and knows which direction is held.
#[derive(Default)]
pub struct Input {
    held: Vec<(Holder, Action)>,
    /// The position of the stick of each controller
    sticks: Vec<(usize, f32, f32)>,
}

impl Input {
    pub fn handle(&mut self, event: Event) -> Option<Action> {
        match event {
            Event::Connected(..) => None,
            Event::Disconnected(pad) => {
                self.held.retain(|(holder, _)| match holder {
                    Holder::Button(holder, _) | Holder::Stick(holder) => *holder != pad,
                });
                self.sticks.retain(|(stick, ..)| *stick != pad);
                None
            }
            Event::Button(pad, button, pressed) => {
                let action = Action::of(button)?;
                if !action.is_direction() {
                    return pressed.then_some(action);
                }
                self.hold(Holder::Button(pad, button), pressed.then_some(action))
            }
            Event::Stick(pad, axis, value) => self.stick(pad, axis, value),
        }
    }

    fn stick(&mut self, pad: usize, axis: Axis, value: f32) -> Option<Action> {
        let position = self.sticks.iter().position(|(stick, ..)| *stick == pad);
        let position = position.unwrap_or_else(|| {
            self.sticks.push((pad, 0.0, 0.0));
            self.sticks.len() - 1
        });
        let (_, x, y) = &mut self.sticks[position];
        match axis {
            Axis::LeftStickX => *x = value,
            Axis::LeftStickY => *y = value,
            _ => return None,
        }
        let (x, y) = (*x, *y);
        let holder = Holder::Stick(pad);
        let is_held = self.held.iter().any(|(held, _)| *held == holder);
        let limit = if is_held { STICK_RELEASE } else { STICK_PRESS };
        let direction = match (x.abs().max(y.abs()) >= limit, x.abs() > y.abs()) {
            (false, _) => None,
            (true, true) if x > 0.0 => Some(Action::Right),
            (true, true) => Some(Action::Left),
            (true, false) if y > 0.0 => Some(Action::Up),
            (true, false) => Some(Action::Down),
        };
        self.hold(holder, direction)
    }

    /// Returns the direction if it is a new one.
    fn hold(&mut self, holder: Holder, direction: Option<Action>) -> Option<Action> {
        let old = self.held.iter().position(|(held, _)| *held == holder);
        let old = old.map(|position| self.held.remove(position));
        let direction = direction?;
        self.held.push((holder, direction));
        (old != Some((holder, direction))).then_some(direction)
    }

    /// The direction to repeat: the one pressed last.
    pub fn held(&self) -> Option<Action> {
        self.held.last().map(|(_, action)| *action)
    }

    pub fn release_all(&mut self) {
        self.held.clear();
        self.sticks.clear();
    }
}

/// Listen to the controllers of this computer, in a thread that sleeps until one is used.
pub fn listen() -> async_channel::Receiver<Event> {
    let (sender, receiver) = async_channel::unbounded();
    std::thread::spawn(move || {
        // Vibration is off because it would wake the processor 20 times per second
        let mut gilrs = match GilrsBuilder::new().with_force_feedback(false).build() {
            Ok(gilrs) => gilrs,
            Err(error) => {
                eprintln!("Controllers are not available: {error}");
                return;
            }
        };
        let family = |gilrs: &Gilrs, id: GamepadId| {
            let pad = gilrs.gamepad(id);
            Family::of(pad.vendor_id(), pad.os_name())
        };
        let connected: Vec<_> = gilrs.gamepads().map(|(id, _)| id).collect();
        for id in connected {
            let _ = sender.send_blocking(Event::Connected(id.into(), family(&gilrs, id)));
        }
        while !sender.is_closed() {
            let Some(event) = gilrs.next_event_blocking(None) else {
                continue;
            };
            let id = usize::from(event.id);
            let button = |button| {
                // Linux names X and Y the other way round for the controllers of Microsoft.
                // The mappings know it; this is for the ones without a mapping
                let pad = gilrs.gamepad(event.id);
                let swap = pad.vendor_id() == Some(MICROSOFT)
                    && pad.mapping_source() == MappingSource::Driver;
                match button {
                    Button::North if swap => Button::West,
                    Button::West if swap => Button::North,
                    other => other,
                }
            };
            let event = match event.event {
                EventType::Connected => Event::Connected(id, family(&gilrs, event.id)),
                EventType::Disconnected => Event::Disconnected(id),
                EventType::ButtonPressed(name, _) => Event::Button(id, button(name), true),
                EventType::ButtonReleased(name, _) => Event::Button(id, button(name), false),
                EventType::AxisChanged(axis @ (Axis::LeftStickX | Axis::LeftStickY), value, _) => {
                    Event::Stick(id, axis, value)
                }
                _ => continue,
            };
            if sender.send_blocking(event).is_err() {
                break;
            }
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick(input: &mut Input, x: f32, y: f32) -> Vec<Action> {
        [(Axis::LeftStickX, x), (Axis::LeftStickY, y)]
            .into_iter()
            .filter_map(|(axis, value)| input.handle(Event::Stick(0, axis, value)))
            .collect()
    }

    #[test]
    fn buttons_act_when_pressed() {
        let mut input = Input::default();
        let mut press = |button| {
            let action = input.handle(Event::Button(0, button, true));
            assert_eq!(input.handle(Event::Button(0, button, false)), None);
            assert_eq!(input.held(), None);
            action
        };
        assert_eq!(press(Button::South), Some(Action::Accept));
        assert_eq!(press(Button::West), Some(Action::GameMenu));
        assert_eq!(press(Button::North), Some(Action::Search));
        assert_eq!(press(Button::DPadUp), Some(Action::Up));
        // The one that opens Steam or the menu of the console
        assert_eq!(press(Button::Mode), None);
    }

    #[test]
    fn the_stick_presses_once_and_does_not_tremble() {
        let mut input = Input::default();
        assert_eq!(stick(&mut input, 0.5, 0.0), []);
        assert_eq!(stick(&mut input, 0.7, 0.0), [Action::Right]);
        assert_eq!(stick(&mut input, 0.5, 0.3), []);
        assert_eq!(input.held(), Some(Action::Right));
        assert_eq!(stick(&mut input, 0.3, 0.0), []);
        assert_eq!(input.held(), None);
        assert_eq!(stick(&mut input, 0.0, 0.9), [Action::Up]);
        assert_eq!(stick(&mut input, 0.0, -0.9), [Action::Down]);
    }

    #[test]
    fn the_last_direction_repeats() {
        let mut input = Input::default();
        input.handle(Event::Button(0, Button::DPadDown, true));
        input.handle(Event::Button(1, Button::DPadRight, true));
        assert_eq!(input.held(), Some(Action::Right));
        input.handle(Event::Button(1, Button::DPadRight, false));
        assert_eq!(input.held(), Some(Action::Down));
        // Its cable came off
        input.handle(Event::Disconnected(0));
        assert_eq!(input.held(), None);
    }

    #[test]
    fn families() {
        assert_eq!(
            Family::of(Some(SONY), "Wireless Controller"),
            Family::Playstation
        );
        assert_eq!(Family::of(Some(MICROSOFT), "PS5"), Family::Xbox);
        assert_eq!(Family::of(None, "DualSense Edge"), Family::Playstation);
        assert_eq!(Family::of(Some(0x2dc8), "8BitDo Ultimate"), Family::Xbox);
    }
}
