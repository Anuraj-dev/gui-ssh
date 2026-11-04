//! The EIS event loop: handshake, seat binding, device lifecycle, keymap.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use reis::PendingRequestResult;
use reis::ei;
use reis::event::{Connection, Device, DeviceCapability, EiEvent, EiEventConverter};
use reis::tokio::{EiEventStream, ei_handshake};
use std::time::Duration;
use tokio::sync::watch;

use crate::eis::{State, Tracked, lock};
use crate::layout::Layout;
use crate::wire::Roundtrips;

/// Bytes still queued after a sender gave up on a full socket go out on this tick, so a final key
/// release can never sit unsent while nothing else is happening.
const FLUSH_TICK: Duration = Duration::from_millis(100);

pub(crate) async fn run(
    fd: OwnedFd,
    state: Arc<Mutex<State>>,
    roundtrips: Arc<Roundtrips>,
    ready: watch::Sender<bool>,
    conn_tx: tokio::sync::oneshot::Sender<anyhow::Result<Connection>>,
) {
    let handshake = async {
        let context = ei::Context::new(UnixStream::from(fd))?;
        let mut stream = EiEventStream::new(context.clone())?;
        let resp = ei_handshake(&mut stream, "gui-ssh", ei::handshake::ContextType::Sender).await?;
        Ok::<_, anyhow::Error>((stream, EiEventConverter::new(&context, resp)))
    };
    let (mut stream, mut converter) = match handshake.await {
        Ok(pair) => pair,
        Err(e) => {
            let _ = conn_tx.send(Err(e));
            return;
        }
    };
    let conn = converter.connection().clone();
    let _ = conn_tx.send(Ok(conn.clone()));
    let mut flush_tick = tokio::time::interval(FLUSH_TICK);
    loop {
        let item = tokio::select! {
            item = stream.next() => item,
            _ = flush_tick.tick() => {
                let _ = conn.flush();
                continue;
            }
        };
        let event = match item {
            Some(Ok(PendingRequestResult::Request(event))) => event,
            Some(Ok(PendingRequestResult::InvalidObject(_))) => continue,
            Some(Ok(PendingRequestResult::ParseError(e))) => {
                tracing::error!("EIS parse error: {e}");
                break;
            }
            Some(Err(e)) => {
                tracing::error!("EIS read error: {e}");
                break;
            }
            None => break,
        };
        if matches!(event, ei::Event::Callback(_, ei::callback::Event::Done { .. })) {
            roundtrips.finished();
            continue;
        }
        if let Err(e) = converter.handle_event(event) {
            tracing::error!("EIS event error: {e}");
            break;
        }
        while let Some(event) = converter.next_event() {
            handle_event(&conn, &state, event);
        }
        let _ = conn.flush();
        ready.send_replace(lock(&state).ready());
    }
    tracing::warn!("EIS connection closed");
    lock(&state).devices.clear();
    ready.send_replace(false);
}

fn handle_event(conn: &Connection, state: &Mutex<State>, event: EiEvent) {
    let mut state = lock(state);
    match event {
        EiEvent::SeatAdded(e) => {
            let caps = DeviceCapability::PointerAbsolute
                | DeviceCapability::Button
                | DeviceCapability::Scroll
                | DeviceCapability::Keyboard;
            e.seat.bind_capabilities(caps);
        }
        EiEvent::DeviceAdded(e) => {
            tracing::info!(name = ?e.device.name(), regions = ?e.device.regions(), "EIS device added");
            if e.device.has_capability(DeviceCapability::Keyboard) && state.layout.is_none() {
                match read_layout(&e.device) {
                    Ok(layout) => state.layout = Some(Arc::new(layout)),
                    Err(err) => tracing::warn!("keyboard layout: {err}"),
                }
            }
            state.devices.push(Tracked { device: e.device, resumed: false });
        }
        EiEvent::DeviceResumed(e) => {
            state.sequence += 1;
            e.device.device().start_emulating(conn.serial(), state.sequence);
            set_resumed(&mut state, &e.device, true);
        }
        EiEvent::DevicePaused(e) => set_resumed(&mut state, &e.device, false),
        EiEvent::DeviceRemoved(e) => state.devices.retain(|t| t.device != e.device),
        EiEvent::Disconnected(e) => tracing::warn!(reason = ?e.reason, "EIS disconnected"),
        _ => {}
    }
}

fn set_resumed(state: &mut State, device: &Device, resumed: bool) {
    if let Some(t) = state.devices.iter_mut().find(|t| t.device == *device) {
        t.resumed = resumed;
    }
}

fn read_layout(device: &Device) -> anyhow::Result<Layout> {
    let keymap = device.keymap().ok_or_else(|| anyhow::anyhow!("keyboard has no keymap"))?;
    let file = File::from(keymap.fd.try_clone()?);
    let mut text = vec![0; keymap.size as usize];
    file.read_exact_at(&mut text, 0)?;
    Ok(Layout::from_keymap_text(String::from_utf8(text)?)?)
}

