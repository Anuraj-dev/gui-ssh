//! The caller-facing input handle: async methods that queue work for the input thread.

use std::future::Future;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gui_ssh_geometry::ScreenRect;
use reis::event::DeviceCapability;
use tokio::sync::watch;

use crate::eis::{Button, InputError, State, lock};
use crate::emitter::Emitter;
use crate::layout::{KeyStroke, Layout};
use crate::wire::Roundtrips;
use crate::worker::{Event, Worker};

/// Handle to the EIS connection. Cheap to clone.
///
/// Sending never blocks the calling thread: events go to a dedicated input thread (see
/// [`crate::worker`]) and the returned future resolves when they have been emitted. Events run in
/// the order they were queued, across all clones. A method queues its events when it is called
/// ([`Input::submit`] and [`Input::release_all`]) or on first poll (the `async fn`s); dropping the
/// future afterwards does not cancel them.
#[derive(Clone)]
pub struct Input {
    state: Arc<Mutex<State>>,
    worker: Worker,
}

impl Input {
    /// Handshakes on the portal's EIS socket and waits until pointer, button, and keyboard
    /// devices are usable.
    pub async fn connect(fd: OwnedFd, timeout: Duration) -> anyhow::Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let roundtrips = Arc::new(Roundtrips::default());
        let socket = fd.try_clone()?;
        let (ready_tx, mut ready_rx) = watch::channel(false);
        let (conn_tx, conn_rx) = tokio::sync::oneshot::channel();
        // reis' event stream is not `Send`, so it gets its own thread and single-threaded runtime.
        let thread_state = state.clone();
        let thread_roundtrips = roundtrips.clone();
        std::thread::Builder::new().name("eis".into()).spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = conn_tx.send(Err(anyhow::Error::from(e)));
                    return;
                }
            };
            runtime.block_on(crate::events::run(fd, thread_state, thread_roundtrips, ready_tx, conn_tx));
        })?;
        let conn = conn_rx.await.map_err(|_| anyhow::anyhow!("EIS thread exited during setup"))??;
        tokio::time::timeout(timeout, ready_rx.wait_for(|r| *r))
            .await
            .map_err(|_| anyhow::anyhow!("EIS devices not ready within {timeout:?}"))?
            .map_err(|_| anyhow::anyhow!("EIS connection closed during setup"))?;
        let emitter = Emitter { conn, state: state.clone(), socket, roundtrips, issued: 0 };
        Ok(Self { state, worker: Worker::spawn(emitter)? })
    }

    /// Screen area covered by the absolute pointer, in compositor logical coordinates.
    pub fn screen(&self) -> Option<ScreenRect> {
        let state = lock(&self.state);
        let device = state.device(DeviceCapability::PointerAbsolute).ok()?;
        let r = device.regions().first()?;
        Some(ScreenRect { x: r.x.into(), y: r.y.into(), width: r.width.into(), height: r.height.into() })
    }

    pub fn layout(&self) -> Result<Arc<Layout>, InputError> {
        lock(&self.state).layout.clone().ok_or(InputError::NoLayout)
    }

    /// Queues `events` now, as one unit: no other caller's events run between them, and if one
    /// fails the rest are skipped and any key or button the batch pressed is released. The future
    /// resolves when they have been emitted; drop it to not wait.
    pub fn submit(&self, events: &[Event]) -> impl Future<Output = Result<(), InputError>> + use<> {
        self.worker.events(events.to_vec())
    }

    /// Queues the release of every button and key this process holds (used on takeover and close).
    pub fn release_all(&self) -> impl Future<Output = Result<(), InputError>> + use<> {
        self.worker.release_all()
    }

    pub async fn move_to(&self, x: f32, y: f32) -> Result<(), InputError> {
        self.submit(&[Event::MoveTo { x, y }]).await
    }

    pub async fn button(&self, button: Button, pressed: bool) -> Result<(), InputError> {
        self.submit(&[Event::Button { button, pressed }]).await
    }

    /// Wheel scroll in detents; positive `dy` scrolls down, positive `dx` scrolls right.
    pub async fn scroll(&self, dx: i32, dy: i32) -> Result<(), InputError> {
        self.submit(&[Event::Scroll { dx, dy }]).await
    }

    /// Smooth scroll in logical pixels (trackpad-style, from the Viewer's wheel events).
    pub async fn scroll_pixels(&self, dx: f32, dy: f32) -> Result<(), InputError> {
        self.submit(&[Event::ScrollPixels { dx, dy }]).await
    }

    pub async fn key(&self, evdev: u32, pressed: bool) -> Result<(), InputError> {
        self.submit(&[Event::Key { evdev, pressed }]).await
    }

    /// Press and release one stroke (with its modifiers).
    pub async fn stroke(&self, stroke: &KeyStroke) -> Result<(), InputError> {
        self.submit(&chord(&stroke.mods, stroke.key)).await
    }

    /// Press `keys` in order, then release them in reverse.
    pub async fn chord(&self, keys: &[u32]) -> Result<(), InputError> {
        let Some((&last, mods)) = keys.split_last() else { return Ok(()) };
        self.submit(&chord(mods, last)).await
    }
}

/// Modifiers down, key tapped, modifiers up in reverse.
fn chord(mods: &[u32], key: u32) -> Vec<Event> {
    let key_event = |evdev, pressed| Event::Key { evdev, pressed };
    mods.iter()
        .map(|&m| key_event(m, true))
        .chain([key_event(key, true), key_event(key, false)])
        .chain(mods.iter().rev().map(|&m| key_event(m, false)))
        .collect()
}
