//! The Viewer's WebSocket: live JPEG frames out (a bounded window of unacked frames), human input and Hand back in.
//! Input is read by its own task, so a frame stuck on a slow link never delays input or the
//! release of held keys.

mod clip;
mod held;
mod human;
mod protocol;
mod watch;
mod window;
mod adapt;
mod encode;
mod step;
#[cfg(test)]
mod sim;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Extension;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::stream::SplitStream;
use futures_util::{SinkExt, StreamExt};
use gui_ssh_agent::Activity;
use gui_ssh_capture::Frames;
use gui_ssh_clipboard::Clipboard;
use gui_ssh_control::{Control, Controller, ViewerId};
use gui_ssh_input::Input;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};

use crate::auth::Access;
use clip::Clip;
use human::Human;
use protocol::{ClientMsg, ServerMsg};
use adapt::Adapter;
use encode::Encoder;
use window::Window;

/// At most this many frames per second per Viewer; the in-flight window slows it further on a slow link.
const MAX_FPS: u64 = 20;

static NEXT_VIEWER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct Hub {
    pub frames: Frames,
    pub input: Input,
    pub control: Control,
    pub activity: Activity,
    /// Shared by every Viewer so one encode serves all that want the same step.
    pub encoder: Encoder,
    pub clipboard: Option<Clipboard>,
}

pub async fn upgrade(ws: WebSocketUpgrade, headers: HeaderMap, Extension(access): Extension<Access>, State(hub): State<Hub>) -> Response {
    // Only the Viewer page itself may drive the desktop (see `guard`).
    if !crate::guard::is_viewer_origin(&headers) {
        return (StatusCode::FORBIDDEN, "cross-origin WebSocket refused").into_response();
    }
    ws.on_upgrade(move |socket| async move {
        if let Err(e) = serve(socket, hub, access).await {
            tracing::info!("viewer disconnected: {e:#}");
        }
    })
}

/// What the input task tells the frame loop.
enum Inbound {
    /// The Viewer drew frame `seq` (`None` from a Viewer that does not say which).
    Ack(Option<u64>),
    /// Input `id` was applied while `seq` was the newest frame: the next newer frame reports it.
    Applied { id: u64, seq: u64 },
}

/// Stops the input task, which lets go of anything it holds, however the frame loop ends.
struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn serve(socket: WebSocket, hub: Hub, access: Access) -> anyhow::Result<()> {
    let viewer: ViewerId = NEXT_VIEWER.fetch_add(1, Ordering::Relaxed);
    let watch_only = access == Access::Watch;
    tracing::info!(viewer, watch_only, "viewer connected");
    let (mut tx, rx) = socket.split();
    let mut frames = hub.frames.clone();
    let mut control = hub.control.subscribe();
    let mut activity = hub.activity.subscribe();
    let interval = Duration::from_millis(1000 / MAX_FPS);

    let (inbound_tx, mut inbound) = mpsc::unbounded_channel();
    // Clipboard replies reach this Viewer only as answers to its own requests; a watch-only
    // Viewer makes none, so it never sees the Target's clipboard.
    let (notify_tx, mut notices) = mpsc::unbounded_channel();
    // A watch-only Viewer gets no `Human` and no `Clip`: its input has nothing to act on.
    let _input_task = AbortOnDrop(match access {
        Access::Full => {
            let clip = Clip::new(hub.clipboard.clone(), notify_tx);
            let human = Human::new(viewer, hub.input.clone(), hub.control.clone(), clip);
            tokio::spawn(read_input(rx, human, inbound_tx, frames.clone()))
        }
        Access::Watch => {
            drop(notify_tx);
            tokio::spawn(watch::read(rx, inbound_tx))
        }
    });

    send(&mut tx, &ServerMsg::Hello { watch_only }).await?;
    let initial = control_msg(*control.borrow_and_update(), viewer);
    send(&mut tx, &initial).await?;
    let mut dirty = true; // a frame newer than the last one sent may exist
    let epoch = Instant::now();
    let mut window = Window::default();
    let mut adapter = Adapter::default();
    let mut next_send = Instant::now();
    let mut pending: Option<(u64, u64)> = None;

    loop {
        tokio::select! {
            msg = inbound.recv() => match msg {
                Some(Inbound::Ack(seq)) => {
                    let acked = match seq {
                        Some(seq) => window.ack(seq),
                        None => window.ack_oldest(),
                    };
                    if let Some(f) = acked {
                        adapter.on_ack(epoch.elapsed(), &f);
                    }
                }
                Some(Inbound::Applied { id, seq }) => pending = Some((id, seq)),
                None => break,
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
                let msg = control_msg(*control.borrow_and_update(), viewer);
                send(&mut tx, &msg).await?;
            }
            Some(notice) = notices.recv() => send(&mut tx, &notice).await?,
            event = activity.recv() => match event {
                Ok(event) => send(&mut tx, &ServerMsg::Action(event)).await?,
                // A stalled link skips old Agent actions rather than delaying frames.
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            },
            () = sleep_until(next_send), if dirty && window.has_room() => {
                let started = Instant::now();
                dirty = false;
                let Some(frame) = frames.borrow_and_update().clone() else { continue };
                let after_input = match pending {
                    Some((id, seq)) if frame.seq > seq => pending.take().map(|_| id),
                    _ => None,
                };
                let step = adapter.step();
                let jpeg = hub.encoder.jpeg(frame.clone(), step).await?;
                let header = ServerMsg::Frame { seq: frame.seq, width: frame.size.width, height: frame.size.height, quality: step.quality, scale: step.scale, after_input };
                send(&mut tx, &header).await?;
                let (bytes, sent_at) = (jpeg.len(), epoch.elapsed());
                tx.send(Message::Binary(jpeg)).await?;
                window.sent(frame.seq, bytes, step, sent_at);
                // Paced from the start of the encode, so encode time does not lower the frame cap.
                next_send = started + interval;
            }
        }
    }
    tracing::info!(viewer, "viewer closed");
    Ok(())
}

/// Applies this Viewer's input until its socket ends, and lets go of held input if it goes silent.
/// Dropping `human` releases whatever is still held.
async fn read_input(mut rx: SplitStream<WebSocket>, mut human: Human, inbound: mpsc::UnboundedSender<Inbound>, frames: Frames) {
    loop {
        let deadline = human.release_deadline();
        tokio::select! {
            // Input already received beats the deadline: the Viewer was not silent.
            biased;
            msg = rx.next() => {
                let text = match msg {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Close(_))) | None => return,
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => {
                        tracing::info!("viewer connection failed: {e}");
                        return;
                    }
                };
                let report = match serde_json::from_str::<ClientMsg>(&text) {
                    Ok(ClientMsg::Ack { seq }) => Some(Inbound::Ack(seq)),
                    Ok(msg) => match human.apply(msg).await {
                        Ok(Some(id)) => Some(Inbound::Applied { id, seq: latest_seq(&frames) }),
                        Ok(None) => None,
                        Err(e) => {
                            tracing::warn!("viewer input failed: {e}");
                            None
                        }
                    },
                    Err(e) => {
                        tracing::warn!("bad viewer message {text:?}: {e}");
                        None
                    }
                };
                if let Some(report) = report
                    && inbound.send(report).is_err()
                {
                    return;
                }
            }
            () = async { sleep_until(deadline.unwrap_or_else(Instant::now)).await }, if deadline.is_some() => {
                human.release_expired(Instant::now());
            }
        }
    }
}

fn control_msg(controller: Controller, viewer: ViewerId) -> ServerMsg {
    ServerMsg::Control { holder: controller.seen_by(viewer).into() }
}

fn latest_seq(frames: &Frames) -> u64 {
    frames.borrow().as_ref().map_or(0, |f| f.seq)
}

async fn send<S>(tx: &mut S, msg: &ServerMsg) -> anyhow::Result<()>
where
    S: SinkExt<Message> + Unpin,
    S::Error: std::error::Error + Send + Sync + 'static,
{
    tx.send(Message::Text(serde_json::to_string(msg)?.into())).await?;
    Ok(())
}
