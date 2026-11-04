//! Human input from the Viewer, including takeover: pointer down, wheel, and key down take
//! control from the Agent; hover alone does not.

use gui_ssh_control::{Control, Controller};
use gui_ssh_input::{Button, Input, InputError, dom_code_to_evdev};

use super::protocol::ClientMsg;

pub struct Human {
    pub input: Input,
    pub control: Control,
}

impl Human {
    /// Applies one input message. Returns the input `id` if an event reached the desktop.
    pub fn apply(&self, msg: ClientMsg) -> Result<Option<u64>, InputError> {
        match msg {
            ClientMsg::Move { x, y, id } => {
                if self.control.current() != Controller::Human {
                    return Ok(None);
                }
                self.move_to(x, y)?;
                Ok(Some(id))
            }
            ClientMsg::Button { button, down, x, y, id } => {
                let Some(button) = to_button(button) else { return Ok(None) };
                if !down && self.control.current() != Controller::Human {
                    return Ok(None);
                }
                self.take();
                self.move_to(x, y)?;
                self.input.button(button, down)?;
                Ok(Some(id))
            }
            ClientMsg::Wheel { dx, dy, x, y, id } => {
                self.take();
                self.move_to(x, y)?;
                self.input.scroll(dx, dy)?;
                Ok(Some(id))
            }
            ClientMsg::Key { code, down, id } => {
                let Some(evdev) = dom_code_to_evdev(&code) else {
                    tracing::debug!(code, "unmapped Viewer key");
                    return Ok(None);
                };
                if !down && self.control.current() != Controller::Human {
                    return Ok(None);
                }
                self.take();
                self.input.key(evdev, down)?;
                Ok(Some(id))
            }
            ClientMsg::HandBack => {
                self.input.release_all();
                if self.control.hand_back() {
                    tracing::info!("human handed control back to the Agent");
                }
                Ok(None)
            }
            ClientMsg::Ack => Ok(None),
        }
    }

    /// Takes control for the human; on the switch, releases anything the Agent was holding.
    fn take(&self) {
        if self.control.human_input() {
            self.input.release_all();
            tracing::info!("human took control in the Viewer");
        }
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

fn to_button(b: u8) -> Option<Button> {
    match b {
        0 => Some(Button::Left),
        1 => Some(Button::Middle),
        2 => Some(Button::Right),
        _ => None,
    }
}
