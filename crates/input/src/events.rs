//! The EIS event loop: handshake, seat binding, device lifecycle, keymap.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use reis::ei;
use reis::event::{Connection, Device, DeviceCapability, EiEvent};
use tokio::sync::watch;

use crate::eis::{State, Tracked, lock};
use crate::layout::Layout;

pub(crate) async fn run(
    fd: OwnedFd,
    state: Arc<Mutex<State>>,
    ready: watch::Sender<bool>,
    conn_tx: tokio::sync::oneshot::Sender<anyhow::Result<Connection>>,
) {
    let handshake = async {
        let context = ei::Context::new(UnixStream::from(fd))?;
        Ok::<_, anyhow::Error>(context.handshake_tokio("gui-ssh", ei::handshake::ContextType::Sender).await?)
    };
    let (conn, mut events) = match handshake.await {
        Ok(pair) => pair,
        Err(e) => {
            let _ = conn_tx.send(Err(e));
            return;
        }
    };
    let _ = conn_tx.send(Ok(conn.clone()));
    while let Some(event) = events.next().await {
        match event {
            Ok(event) => handle_event(&conn, &state, event),
            Err(e) => {
                tracing::error!("EIS event error: {e}");
                break;
            }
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

