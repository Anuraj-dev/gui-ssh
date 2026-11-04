//! Human input from the Viewer, including takeover: only a pointer button or key press takes
//! control from the Agent. Hover, wheel, and releases are applied only while the human already
//! has control, so scrolling past the Viewer cannot take over by accident.

use gui_ssh_control::{Control, Controller};
use gui_ssh_input::{Button, Input, InputError, dom_code_to_evdev};

use super::protocol::ClientMsg;

pub struct Human {
    pub input: Input,
    pub control: Control,
}

/// What one Viewer input message may do, given who holds control.
#[derive(Debug, PartialEq, Eq)]
enum Effect {
    Ignore,
    Apply,
    /// Take control from the Agent, then apply.
    Take,
}

fn effect(msg: &ClientMsg, human_has_control: bool) -> Effect {
    let presses = matches!(msg, ClientMsg::Button { down: true, .. } | ClientMsg::Key { down: true, .. });
    match (human_has_control, presses) {
        (true, _) => Effect::Apply,
        (false, true) => Effect::Take,
        (false, false) => Effect::Ignore,
    }
}

impl Human {
    /// Applies one input message. Returns the input `id` if an event reached the desktop.
    pub fn apply(&self, msg: ClientMsg) -> Result<Option<u64>, InputError> {
        match msg {
            ClientMsg::HandBack => {
                self.input.release_all();
                if self.control.hand_back() {
                    tracing::info!("human handed control back to the Agent");
                }
                return Ok(None);
            }
            ClientMsg::Ack => return Ok(None),
            _ => {}
        }
        match effect(&msg, self.control.current() == Controller::Human) {
            Effect::Ignore => return Ok(None),
            Effect::Apply => {}
            Effect::Take => {
                // An event the Target cannot receive must not take control either.
                if !deliverable(&msg) {
                    return Ok(None);
                }
                if self.control.human_input() {
                    self.input.release_all();
                    tracing::info!(cause = ?msg, "human took control in the Viewer");
                }
            }
        }
        self.send(msg)
    }

    fn send(&self, msg: ClientMsg) -> Result<Option<u64>, InputError> {
        let id = match msg {
            ClientMsg::Move { x, y, id } => {
                self.move_to(x, y)?;
                id
            }
            ClientMsg::Button { button, down, x, y, id } => {
                let Some(button) = to_button(button) else { return Ok(None) };
                self.move_to(x, y)?;
                self.input.button(button, down)?;
                id
            }
            ClientMsg::Wheel { dx, dy, x, y, id } => {
                self.move_to(x, y)?;
                self.input.scroll(dx, dy)?;
                id
            }
            ClientMsg::Key { code, down, id } => {
                let Some(evdev) = dom_code_to_evdev(&code) else {
                    tracing::debug!(code, "unmapped Viewer key");
                    return Ok(None);
                };
                self.input.key(evdev, down)?;
                id
            }
            ClientMsg::HandBack | ClientMsg::Ack => return Ok(None),
        };
        Ok(Some(id))
    }

    fn move_to(&self, nx: f64, ny: f64) -> Result<(), InputError> {
        // Without a reported screen area there is nowhere to aim; buttons still press in place.
        if let Some(screen) = self.input.screen() {
            let (x, y) = screen.point_at(nx, ny);
            self.input.move_to(x, y)?;
        }
        Ok(())
    }
}

fn deliverable(msg: &ClientMsg) -> bool {
    match msg {
        ClientMsg::Button { button, .. } => to_button(*button).is_some(),
        ClientMsg::Key { code, .. } => dom_code_to_evdev(code).is_some(),
        _ => true,
    }
}

fn to_button(b: u8) -> Option<Button> {
    match b {
        0 => Some(Button::Left),
        1 => Some(Button::Middle),
        2 => Some(Button::Right),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(down: bool) -> ClientMsg {
        ClientMsg::Button { button: 0, down, x: 0.5, y: 0.5, id: 1 }
    }
    fn key(down: bool) -> ClientMsg {
        ClientMsg::Key { code: "KeyA".into(), down, id: 2 }
    }
    fn wheel() -> ClientMsg {
        ClientMsg::Wheel { dx: 0, dy: 3, x: 0.5, y: 0.5, id: 3 }
    }
    fn hover() -> ClientMsg {
        ClientMsg::Move { x: 0.5, y: 0.5, id: 4 }
    }

    #[test]
    fn only_presses_take_control_from_the_agent() {
        assert_eq!(effect(&button(true), false), Effect::Take);
        assert_eq!(effect(&key(true), false), Effect::Take);
    }

    #[test]
    fn wheel_hover_and_releases_are_dropped_while_the_agent_drives() {
        for msg in [wheel(), hover(), button(false), key(false)] {
            assert_eq!(effect(&msg, false), Effect::Ignore, "{msg:?}");
        }
    }

    #[test]
    fn everything_applies_once_the_human_has_control() {
        for msg in [wheel(), hover(), button(true), button(false), key(true), key(false)] {
            assert_eq!(effect(&msg, true), Effect::Apply, "{msg:?}");
        }
    }

    #[test]
    fn presses_the_target_cannot_receive_do_not_take_control() {
        assert!(!deliverable(&ClientMsg::Button { button: 4, down: true, x: 0.0, y: 0.0, id: 5 }));
        assert!(!deliverable(&ClientMsg::Key { code: "NoSuchKey".into(), down: true, id: 6 }));
        assert!(deliverable(&key(true)));
    }
}
