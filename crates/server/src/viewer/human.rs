//! Human input from one Viewer connection, including takeover: only a pointer button or key press
//! takes control, from the Agent or from another Viewer. Hover, wheel, and releases are applied
//! only by the Viewer that holds control, so scrolling past a Viewer cannot take over by accident.

use gui_ssh_control::{Control, Holder, ViewerId};
use gui_ssh_input::{Button, Input, InputError, dom_code_to_evdev};
use tokio::time::Instant;

use super::held::{Held, Letting};
use super::protocol::ClientMsg;

pub struct Human {
    viewer: ViewerId,
    input: Input,
    control: Control,
    held: Held,
}

/// What one Viewer input message may do, given whether this Viewer holds control.
#[derive(Debug, PartialEq, Eq)]
enum Effect {
    Ignore,
    Apply,
    /// Take control, then apply.
    Take,
}

fn effect(msg: &ClientMsg, holds_control: bool) -> Effect {
    let presses = matches!(msg, ClientMsg::Button { down: true, .. } | ClientMsg::Key { down: true, .. });
    match (holds_control, presses) {
        (true, _) => Effect::Apply,
        (false, true) => Effect::Take,
        (false, false) => Effect::Ignore,
    }
}

/// Whether this message restarts the silence timer on held input. Frame acks and hover flow during
/// any key press, so counting them would let one arrive mid-stall and push the release past the
/// Target's repeat delay. A press too short to need a keepalive must stay on the press's own timer.
fn vouches_for_holds(msg: &ClientMsg) -> bool {
    match msg {
        ClientMsg::Keepalive | ClientMsg::Key { .. } | ClientMsg::Button { .. } => true,
        ClientMsg::Move { .. } | ClientMsg::Wheel { .. } | ClientMsg::HandBack | ClientMsg::Ack => false,
    }
}

impl Human {
    pub fn new(viewer: ViewerId, input: Input, control: Control) -> Self {
        Self { viewer, input, control, held: Held::new(Instant::now()) }
    }

    /// When this Viewer's holds must be released if it stays silent.
    pub fn release_deadline(&self) -> Option<Instant> {
        self.held.deadline()
    }

    /// Lets go of holds that outlasted this Viewer's silence, and logs what it let go of.
    pub fn release_expired(&mut self, now: Instant) {
        let silent_ms = self.held.silence(now).as_millis();
        let letting = self.held.take_expired(now);
        tracing::info!(viewer = self.viewer, silent_ms, keys = ?letting.keys, buttons = ?letting.buttons, "viewer went silent while holding input; released it");
        self.release(letting);
    }

    /// A Viewer that lost control has nothing left to release: the takeover released it, and the
    /// same key may be held by the new holder by now.
    fn release(&self, letting: Letting) {
        if self.holds_control() {
            for &button in &letting.buttons {
                let _ = self.input.button(button, false);
            }
            for &key in &letting.keys {
                let _ = self.input.key(key, false);
            }
        }
    }

    /// Applies one input message. Returns the input `id` if an event reached the desktop.
    pub fn apply(&mut self, msg: ClientMsg) -> Result<Option<u64>, InputError> {
        if vouches_for_holds(&msg) {
            self.held.heard(Instant::now());
        }
        match msg {
            ClientMsg::HandBack => {
                self.held.clear();
                // While the Agent drives, a stray Hand back must not let go of the keys it holds.
                if self.control.check_agent().is_err() {
                    self.input.release_all();
                    self.control.hand_back();
                    tracing::info!(viewer = self.viewer, "human handed control back to the Agent");
                }
                return Ok(None);
            }
            ClientMsg::Ack | ClientMsg::Keepalive => return Ok(None),
            _ => {}
        }
        let holds_control = self.holds_control();
        if !holds_control {
            self.held.clear();
        }
        match effect(&msg, holds_control) {
            Effect::Ignore => return Ok(None),
            Effect::Apply => {}
            Effect::Take => {
                // An event the Target cannot receive must not take control either.
                if !deliverable(&msg) {
                    return Ok(None);
                }
                if self.control.human_input(self.viewer) {
                    self.input.release_all();
                    tracing::info!(viewer = self.viewer, cause = ?msg, "human took control in the Viewer");
                }
            }
        }
        self.send(msg)
    }

    fn holds_control(&self) -> bool {
        self.control.current().seen_by(self.viewer) == Holder::You
    }

    fn send(&mut self, msg: ClientMsg) -> Result<Option<u64>, InputError> {
        let id = match msg {
            ClientMsg::Move { x, y, id } => {
                self.move_to(x, y)?;
                id
            }
            ClientMsg::Button { button, down, x, y, id } => {
                let Some(button) = to_button(button) else { return Ok(None) };
                // A release for a hold already let go (stalled link) must not reach the Target.
                if !down && !self.held.buttons.remove(&button) {
                    return Ok(None);
                }
                self.move_to(x, y)?;
                self.input.button(button, down)?;
                if down {
                    self.held.buttons.insert(button);
                }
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
                if !down && !self.held.keys.remove(&evdev) {
                    return Ok(None);
                }
                self.input.key(evdev, down)?;
                if down {
                    self.held.keys.insert(evdev);
                }
                id
            }
            ClientMsg::HandBack | ClientMsg::Ack | ClientMsg::Keepalive => return Ok(None),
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

/// Every way out of a connection, including an abrupt reset, lets go of what it holds.
impl Drop for Human {
    fn drop(&mut self) {
        let letting = self.held.take_all();
        self.release(letting);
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
    fn only_presses_take_control_when_this_viewer_does_not_hold_it() {
        assert_eq!(effect(&button(true), false), Effect::Take);
        assert_eq!(effect(&key(true), false), Effect::Take);
    }

    #[test]
    fn wheel_hover_and_releases_are_dropped_unless_this_viewer_holds_control() {
        for msg in [wheel(), hover(), button(false), key(false)] {
            assert_eq!(effect(&msg, false), Effect::Ignore, "{msg:?}");
        }
    }

    #[test]
    fn everything_applies_for_the_viewer_holding_control() {
        for msg in [wheel(), hover(), button(true), button(false), key(true), key(false)] {
            assert_eq!(effect(&msg, true), Effect::Apply, "{msg:?}");
        }
    }

    #[test]
    fn only_keepalives_keys_and_buttons_restart_the_silence_timer() {
        for msg in [ClientMsg::Keepalive, key(true), key(false), button(true), button(false)] {
            assert!(vouches_for_holds(&msg), "{msg:?}");
        }
        for msg in [ClientMsg::Ack, hover(), wheel(), ClientMsg::HandBack] {
            assert!(!vouches_for_holds(&msg), "{msg:?}");
        }
    }

    #[test]
    fn presses_the_target_cannot_receive_do_not_take_control() {
        assert!(!deliverable(&ClientMsg::Button { button: 4, down: true, x: 0.0, y: 0.0, id: 5 }));
        assert!(!deliverable(&ClientMsg::Key { code: "NoSuchKey".into(), down: true, id: 6 }));
        assert!(deliverable(&key(true)));
    }
}
