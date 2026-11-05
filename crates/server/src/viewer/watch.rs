//! The input side of a watch-only Viewer. It has no `Human`, so nothing it sends can reach the
//! desktop or the control state: the only message it may act on is `ack`, which paces its frames.

use axum::extract::ws::{Message, WebSocket};
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use tokio::sync::mpsc;

use super::Inbound;
use super::protocol::ClientMsg;

/// Reads a watch-only Viewer's socket until it ends, forwarding acks and dropping the rest.
pub async fn read(mut rx: SplitStream<WebSocket>, inbound: mpsc::UnboundedSender<Inbound>) {
    let mut watcher = Watcher::default();
    while let Some(msg) = rx.next().await {
        match msg {
            Ok(Message::Text(text)) => {
                if let Some(report) = watcher.handle(&text)
                    && inbound.send(report).is_err()
                {
                    return;
                }
            }
            Ok(Message::Close(_)) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

#[derive(Default)]
struct Watcher {
    warned: bool,
}

impl Watcher {
    /// What one message from a watch-only Viewer does: only `ack` has an effect. Anything else
    /// that is input or control is ignored, and the first one is noted at debug level.
    fn handle(&mut self, text: &str) -> Option<Inbound> {
        match serde_json::from_str::<ClientMsg>(text) {
            Ok(ClientMsg::Ack { seq }) => Some(Inbound::Ack(seq)),
            // Not input; a Viewer sends it only while holding keys, which a watcher never does.
            Ok(ClientMsg::Keepalive) => None,
            Ok(msg) => {
                if !std::mem::replace(&mut self.warned, true) {
                    tracing::debug!("watch-only viewer sent {msg:?}; ignoring it and any further input");
                }
                None
            }
            Err(e) => {
                tracing::warn!("bad viewer message {text:?}: {e}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `ClientMsg` variant that changes state, injects input, or reads the clipboard.
    const STATE_CHANGING: [&str; 9] = [
        r#"{"type":"move","x":0.5,"y":0.5,"id":1}"#,
        r#"{"type":"button","button":0,"down":true,"x":0.5,"y":0.5,"id":2}"#,
        r#"{"type":"button","button":0,"down":false,"x":0.5,"y":0.5,"id":3}"#,
        r#"{"type":"wheel","dx":0,"dy":1,"x":0.5,"y":0.5,"id":4}"#,
        r#"{"type":"key","code":"KeyA","down":true,"id":5}"#,
        r#"{"type":"hand_back"}"#,
        r#"{"type":"take_control"}"#,
        r#"{"type":"clipboard_paste","text":"x"}"#,
        r#"{"type":"clipboard_pull","after_copy":false}"#,
    ];

    #[test]
    fn input_and_control_have_no_effect() {
        let mut watcher = Watcher::default();
        for msg in STATE_CHANGING {
            assert!(watcher.handle(msg).is_none(), "{msg} must be ignored");
        }
    }

    #[test]
    fn the_list_covers_every_state_changing_variant() {
        // Adding a ClientMsg variant fails to compile here until it is classified.
        let classify = |m: ClientMsg| match m {
            ClientMsg::Ack { .. } | ClientMsg::Keepalive => false,
            ClientMsg::Move { .. }
            | ClientMsg::Button { .. }
            | ClientMsg::Wheel { .. }
            | ClientMsg::Key { .. }
            | ClientMsg::HandBack
            | ClientMsg::TakeControl
            | ClientMsg::ClipboardPaste { .. }
            | ClientMsg::ClipboardPull { .. } => true,
        };
        let covered: Vec<_> = STATE_CHANGING.iter().map(|m| serde_json::from_str::<ClientMsg>(m).unwrap()).collect();
        assert!(covered.into_iter().all(classify));
    }

    #[test]
    fn acks_still_pace_frames() {
        let mut watcher = Watcher::default();
        assert!(matches!(watcher.handle(r#"{"type":"ack"}"#), Some(Inbound::Ack(_))));
        // Ignored input does not stop acks from working afterwards.
        assert!(watcher.handle(STATE_CHANGING[0]).is_none());
        assert!(matches!(watcher.handle(r#"{"type":"ack"}"#), Some(Inbound::Ack(_))));
    }

    #[test]
    fn keepalive_and_garbage_are_ignored() {
        let mut watcher = Watcher::default();
        assert!(watcher.handle(r#"{"type":"keepalive"}"#).is_none());
        assert!(watcher.handle("not json").is_none());
        assert!(watcher.handle(r#"{"type":"teleport"}"#).is_none());
    }

    #[test]
    fn only_the_first_ignored_message_is_flagged() {
        let mut watcher = Watcher::default();
        assert!(!watcher.warned);
        watcher.handle(STATE_CHANGING[0]);
        assert!(watcher.warned);
        watcher.handle(STATE_CHANGING[1]);
        assert!(watcher.warned);
    }
}
