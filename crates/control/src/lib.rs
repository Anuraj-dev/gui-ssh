//! Takeover state. The human's first input in the Viewer takes control; while the human holds
//! it, Agent input is refused (screenshots still work) until the human presses Hand back.
//! Physical input on the Target is not tracked.

use thiserror::Error;
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controller {
    Agent,
    Human,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("human has control: the person watching in the Viewer has taken over; input is refused until they press Hand back (screenshots still work)")]
pub struct HumanHasControl;

/// Shared takeover state. Cheap to clone; all clones see the same state.
#[derive(Clone, Debug)]
pub struct Control {
    state: watch::Sender<Controller>,
}

impl Default for Control {
    fn default() -> Self {
        Self::new()
    }
}

impl Control {
    pub fn new() -> Self {
        Self { state: watch::Sender::new(Controller::Agent) }
    }

    pub fn current(&self) -> Controller {
        *self.state.borrow()
    }

    /// Records human input from the Viewer. Returns true if this input took control.
    pub fn human_input(&self) -> bool {
        self.state.send_if_modified(|c| std::mem::replace(c, Controller::Human) == Controller::Agent)
    }

    /// The human presses Hand back. Returns true if control changed.
    pub fn hand_back(&self) -> bool {
        self.state.send_if_modified(|c| std::mem::replace(c, Controller::Agent) == Controller::Human)
    }

    /// Gate for every Agent input event.
    pub fn check_agent(&self) -> Result<(), HumanHasControl> {
        match self.current() {
            Controller::Agent => Ok(()),
            Controller::Human => Err(HumanHasControl),
        }
    }

    /// Watch control changes (the Viewer shows who is driving).
    pub fn subscribe(&self) -> watch::Receiver<Controller> {
        self.state.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_drives_by_default() {
        let c = Control::new();
        assert_eq!(c.current(), Controller::Agent);
        assert_eq!(c.check_agent(), Ok(()));
    }

    #[test]
    fn first_human_input_takes_control_and_blocks_agent() {
        let c = Control::new();
        assert!(c.human_input());
        assert!(!c.human_input(), "later input does not re-take");
        assert_eq!(c.check_agent(), Err(HumanHasControl));
    }

    #[test]
    fn hand_back_returns_control_to_agent() {
        let c = Control::new();
        c.human_input();
        assert!(c.hand_back());
        assert!(!c.hand_back(), "second hand back is a no-op");
        assert_eq!(c.check_agent(), Ok(()));
    }

    #[test]
    fn clones_share_state_and_subscribers_see_changes() {
        let c = Control::new();
        let viewer_side = c.clone();
        let mut rx = c.subscribe();
        viewer_side.human_input();
        assert!(rx.has_changed().unwrap());
        assert_eq!(*rx.borrow_and_update(), Controller::Human);
        assert_eq!(c.check_agent(), Err(HumanHasControl));
        c.hand_back();
        assert_eq!(*rx.borrow_and_update(), Controller::Agent);
    }
}
