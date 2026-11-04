//! Takeover state. A press in any Viewer takes control; while a human holds it, Agent input is
//! refused (screenshots still work) until someone presses Hand back. Control stays with the human
//! when the holder's Viewer closes, so nothing resumes unattended; any other Viewer can release it.
//! Physical input on the Target is not tracked.

use thiserror::Error;
use tokio::sync::watch;

/// One Viewer connection. A reloaded tab is a new Viewer.
pub type ViewerId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controller {
    Agent,
    Human { viewer: ViewerId },
}

/// Who is driving, as one Viewer should show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Agent,
    You,
    OtherViewer,
}

impl Controller {
    pub fn seen_by(self, viewer: ViewerId) -> Holder {
        match self {
            Self::Agent => Holder::Agent,
            Self::Human { viewer: holder } if holder == viewer => Holder::You,
            Self::Human { .. } => Holder::OtherViewer,
        }
    }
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

    /// A press in `viewer` takes control, from the Agent or from another Viewer. Returns true if
    /// the holder changed.
    pub fn human_input(&self, viewer: ViewerId) -> bool {
        let holder = Controller::Human { viewer };
        self.state.send_if_modified(|c| std::mem::replace(c, holder) != holder)
    }

    /// Hand back, from any Viewer. Returns true if control changed.
    pub fn hand_back(&self) -> bool {
        self.state.send_if_modified(|c| std::mem::replace(c, Controller::Agent) != Controller::Agent)
    }

    /// Gate for every Agent input event.
    pub fn check_agent(&self) -> Result<(), HumanHasControl> {
        match self.current() {
            Controller::Agent => Ok(()),
            Controller::Human { .. } => Err(HumanHasControl),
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

    const A: ViewerId = 1;
    const B: ViewerId = 2;

    #[test]
    fn agent_drives_by_default() {
        let c = Control::new();
        assert_eq!(c.current(), Controller::Agent);
        assert_eq!(c.check_agent(), Ok(()));
    }

    #[test]
    fn first_human_input_takes_control_and_blocks_agent() {
        let c = Control::new();
        assert!(c.human_input(A));
        assert!(!c.human_input(A), "later input does not re-take");
        assert_eq!(c.check_agent(), Err(HumanHasControl));
    }

    #[test]
    fn hand_back_returns_control_to_agent() {
        let c = Control::new();
        c.human_input(A);
        assert!(c.hand_back());
        assert!(!c.hand_back(), "second hand back is a no-op");
        assert_eq!(c.check_agent(), Ok(()));
    }

    #[test]
    fn each_viewer_sees_itself_as_you_and_the_other_as_another_viewer() {
        let c = Control::new();
        assert_eq!((c.current().seen_by(A), c.current().seen_by(B)), (Holder::Agent, Holder::Agent));
        c.human_input(A);
        assert_eq!((c.current().seen_by(A), c.current().seen_by(B)), (Holder::You, Holder::OtherViewer));
    }

    #[test]
    fn a_press_in_another_viewer_takes_control_from_the_holder() {
        let c = Control::new();
        c.human_input(A);
        assert!(c.human_input(B), "last input wins");
        assert_eq!((c.current().seen_by(A), c.current().seen_by(B)), (Holder::OtherViewer, Holder::You));
        assert_eq!(c.check_agent(), Err(HumanHasControl), "the Agent stays locked out throughout");
    }

    #[test]
    fn a_closed_holder_keeps_control_with_the_human_until_another_viewer_hands_back() {
        let c = Control::new();
        c.human_input(A);
        // A's tab closes or reloads: nothing resumes, and its reconnect is a new Viewer.
        let reconnected = 3;
        assert_eq!(c.check_agent(), Err(HumanHasControl));
        assert_eq!(c.current().seen_by(reconnected), Holder::OtherViewer);
        assert!(c.hand_back());
        assert_eq!(c.current().seen_by(reconnected), Holder::Agent);
        assert_eq!(c.check_agent(), Ok(()));
    }

    #[test]
    fn clones_share_state_and_subscribers_see_changes() {
        let c = Control::new();
        let viewer_side = c.clone();
        let mut rx = c.subscribe();
        viewer_side.human_input(A);
        assert!(rx.has_changed().unwrap());
        assert_eq!(*rx.borrow_and_update(), Controller::Human { viewer: A });
        assert_eq!(c.check_agent(), Err(HumanHasControl));
        c.human_input(B);
        assert_eq!(*rx.borrow_and_update(), Controller::Human { viewer: B });
        c.hand_back();
        assert_eq!(*rx.borrow_and_update(), Controller::Agent);
    }
}
