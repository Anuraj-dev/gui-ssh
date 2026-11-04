//! The Viewer's WebSocket: live JPEG frames out (paced by acks), human input and Hand back in.

mod human;
mod protocol;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use gui_ssh_capture::{Frame, Frames};
use gui_ssh_control::{Control, Controller};
use gui_ssh_input::Input;
use tokio::time::{Instant, sleep_until};

use human::Human;
use protocol::{ClientMsg, ServerMsg};

/// At most this many frames per second per Viewer; acks slow it further on a slow link.
const MAX_FPS: u64 = 20;
const QUALITY: u8 = 75;

#[derive(Clone)]
pub struct Hub {
    pub frames: Frames,
    pub input: Input,
    pub control: Control,
}

pub async fn upgrade(ws: WebSocketUpgrade, headers: HeaderMap, State(hub): State<Hub>) -> Response {
    // WebSockets bypass CORS, so any page open in the browser could connect to localhost.
    // Only the Viewer page itself (same origin) may drive the desktop.
    if !same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "cross-origin WebSocket refused").into_response();
    }
    ws.on_upgrade(move |socket| async move {
        if let Err(e) = serve(socket, hub).await {
            tracing::info!("viewer disconnected: {e:#}");
        }
    })
}

fn same_origin(headers: &HeaderMap) -> bool {
    let get = |name| headers.get(name).and_then(|v| v.to_str().ok());
    match (get(header::ORIGIN), get(header::HOST)) {
        (Some(origin), Some(host)) => origin == format!("http://{host}"),
        _ => false,
    }
}

async fn serve(socket: WebSocket, hub: Hub) -> anyhow::Result<()> {
    tracing::info!("viewer connected");
    let (mut tx, mut rx) = socket.split();
    let human = Human { input: hub.input.clone(), control: hub.control.clone() };
    let mut frames = hub.frames.clone();
    let mut control = hub.control.subscribe();
    let interval = Duration::from_millis(1000 / MAX_FPS);

    let human_now = *control.borrow_and_update() == Controller::Human;
    send(&mut tx, &ServerMsg::Control { human: human_now }).await?;
    let mut dirty = true; // a frame newer than the last one sent may exist
    let mut awaiting_ack = false;
    let mut next_send = Instant::now();
    // (input id, newest frame seq when it was applied): the next newer frame reports its latency.
    let mut pending: Option<(u64, u64)> = None;

    loop {
        tokio::select! {
            msg = rx.next() => match msg {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<ClientMsg>(&text) {
                    Ok(ClientMsg::Ack) => awaiting_ack = false,
                    Ok(msg) => match human.apply(msg) {
                        Ok(Some(id)) => pending = Some((id, latest_seq(&frames))),
                        Ok(None) => {}
                        Err(e) => tracing::warn!("viewer input failed: {e}"),
                    },
                    Err(e) => tracing::warn!("bad viewer message {text:?}: {e}"),
                },
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.into()),
            },
            changed = frames.changed(), if !dirty => {
                if changed.is_err() {
                    anyhow::bail!("capture stopped");
                }
                dirty = true;
            }
            changed = control.changed() => {
                if changed.is_err() {
                    break;
                }
                let human = *control.borrow_and_update() == Controller::Human;
                send(&mut tx, &ServerMsg::Control { human }).await?;
            }
            () = sleep_until(next_send), if dirty && !awaiting_ack => {
                dirty = false;
                let Some(frame) = frames.borrow_and_update().clone() else { continue };
                let after_input = match pending {
                    Some((id, seq)) if frame.seq > seq => pending.take().map(|_| id),
                    _ => None,
                };
                let jpeg = encode(frame.clone()).await?;
                let header = ServerMsg::Frame { seq: frame.seq, width: frame.size.width, height: frame.size.height, after_input };
                send(&mut tx, &header).await?;
                tx.send(Message::Binary(jpeg.into())).await?;
                awaiting_ack = true;
                next_send = Instant::now() + interval;
            }
        }
    }
    // A closed tab must not leave keys or buttons held on the Target.
    hub.input.release_all();
    tracing::info!("viewer closed");
    Ok(())
}

fn latest_seq(frames: &Frames) -> u64 {
    frames.borrow().as_ref().map_or(0, |f| f.seq)
}

async fn encode(frame: Arc<Frame>) -> anyhow::Result<Vec<u8>> {
    tokio::task::spawn_blocking(move || frame.jpeg(None, frame.size, QUALITY)).await?
}

async fn send<S>(tx: &mut S, msg: &ServerMsg) -> anyhow::Result<()>
where
    S: SinkExt<Message> + Unpin,
    S::Error: std::error::Error + Send + Sync + 'static,
{
    tx.send(Message::Text(serde_json::to_string(msg)?.into())).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(origin: Option<&str>, host: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_str(host).unwrap());
        if let Some(o) = origin {
            h.insert(header::ORIGIN, HeaderValue::from_str(o).unwrap());
        }
        h
    }

    #[test]
    fn only_the_viewer_page_origin_may_connect() {
        assert!(same_origin(&headers(Some("http://localhost:7878"), "localhost:7878")));
        assert!(!same_origin(&headers(Some("https://evil.example"), "localhost:7878")));
        assert!(!same_origin(&headers(Some("http://localhost:3000"), "localhost:7878")));
        assert!(!same_origin(&headers(None, "localhost:7878")));
    }
}
