//! Viewer WebSocket messages. JSON text both ways; each `frame` message is followed by one
//! binary message holding that frame's JPEG.

use gui_ssh_agent::AgentEvent;
use gui_ssh_control::Holder;
use serde::{Deserialize, Serialize};

/// Viewer -> daemon. Points are normalized (0..=1) over the displayed frame. `id` numbers human
/// input so the Viewer can measure input-to-visible latency.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    /// Hover. Applied only while the human already has control.
    Move { x: f64, y: f64, id: u64 },
    /// `button` uses `MouseEvent.button` numbering: 0 left, 1 middle, 2 right.
    Button { button: u8, down: bool, x: f64, y: f64, id: u64 },
    /// Wheel detents; positive is right/down.
    Wheel { dx: i32, dy: i32, x: f64, y: f64, id: u64 },
    /// `code` is `KeyboardEvent.code` (physical key), so the Target's own layout applies.
    Key { code: String, down: bool, id: u64 },
    HandBack,
    /// Take control without an input event, when the Viewer locks the keyboard to the Target.
    TakeControl,
    /// The Viewer drew frame `seq`; the daemon may send another. Several frames are in flight at once.
    Ack { seq: Option<u64> },
    /// Sent while keys or buttons are held, so the daemon can tell a held key from a dead link.
    Keepalive,
}

/// Who is driving, from this Viewer's point of view.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HolderView {
    Agent,
    You,
    OtherViewer,
}

impl From<Holder> for HolderView {
    fn from(holder: Holder) -> Self {
        match holder {
            Holder::Agent => Self::Agent,
            Holder::You => Self::You,
            Holder::OtherViewer => Self::OtherViewer,
        }
    }
}

/// Daemon -> Viewer.
#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    /// First message on every connection. A watch-only session can see but never act.
    Hello { watch_only: bool },
    Control { holder: HolderView },
    Frame {
        seq: u64,
        /// The Target's frame size, not the JPEG's: the JPEG may be scaled down (`scale`) and the
        /// Viewer stretches it back over a canvas of this size.
        width: u32,
        height: u32,
        /// JPEG quality of this frame, and its size as a percentage of the Target's.
        quality: u8,
        scale: u8,
        /// Id of the newest human input applied before this frame was captured, the first time a
        /// frame follows it.
        #[serde(skip_serializing_if = "Option::is_none")]
        after_input: Option<u64>,
    },
    /// The Agent did (or was refused) something; points are fractions of the frame.
    Action(AgentEvent),
}

#[cfg(test)]
mod tests {
    use gui_ssh_agent::{ActionKind, Outcome};

    use super::*;

    #[test]
    fn parses_viewer_messages() {
        let m: ClientMsg = serde_json::from_str(r#"{"type":"button","button":2,"down":true,"x":0.5,"y":1,"id":7}"#).unwrap();
        assert_eq!(m, ClientMsg::Button { button: 2, down: true, x: 0.5, y: 1.0, id: 7 });
        let m: ClientMsg = serde_json::from_str(r#"{"type":"key","code":"KeyA","down":false,"id":8}"#).unwrap();
        assert_eq!(m, ClientMsg::Key { code: "KeyA".into(), down: false, id: 8 });
        assert_eq!(serde_json::from_str::<ClientMsg>(r#"{"type":"hand_back"}"#).unwrap(), ClientMsg::HandBack);
        assert_eq!(serde_json::from_str::<ClientMsg>(r#"{"type":"keepalive"}"#).unwrap(), ClientMsg::Keepalive);
        assert_eq!(serde_json::from_str::<ClientMsg>(r#"{"type":"take_control"}"#).unwrap(), ClientMsg::TakeControl);
        assert_eq!(serde_json::from_str::<ClientMsg>(r#"{"type":"ack","seq":12}"#).unwrap(), ClientMsg::Ack { seq: Some(12) });
        assert_eq!(serde_json::from_str::<ClientMsg>(r#"{"type":"ack"}"#).unwrap(), ClientMsg::Ack { seq: None });
        assert!(serde_json::from_str::<ClientMsg>(r#"{"type":"teleport"}"#).is_err());
    }

    #[test]
    fn serializes_frame_header() {
        let m = ServerMsg::Frame { seq: 3, width: 1920, height: 1080, quality: 50, scale: 75, after_input: None };
        assert_eq!(serde_json::to_string(&m).unwrap(), r#"{"type":"frame","seq":3,"width":1920,"height":1080,"quality":50,"scale":75}"#);
        let c = ServerMsg::Control { holder: Holder::OtherViewer.into() };
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"type":"control","holder":"other_viewer"}"#);
    }

    #[test]
    fn serializes_hello() {
        assert_eq!(serde_json::to_string(&ServerMsg::Hello { watch_only: true }).unwrap(), r#"{"type":"hello","watch_only":true}"#);
        assert_eq!(serde_json::to_string(&ServerMsg::Hello { watch_only: false }).unwrap(), r#"{"type":"hello","watch_only":false}"#);
    }

    #[test]
    fn serializes_agent_action() {
        let event = AgentEvent {
            kind: ActionKind::Drag,
            outcome: Outcome::Done,
            points: vec![[0.1, 0.2], [0.5, 0.5]],
            label: "drag".into(),
            at_ms: 1700,
        };
        assert_eq!(
            serde_json::to_string(&ServerMsg::Action(event)).unwrap(),
            r#"{"type":"action","kind":"drag","outcome":"done","points":[[0.1,0.2],[0.5,0.5]],"label":"drag","at_ms":1700}"#
        );
    }
}
