//! Sends one event at a time on the EIS socket. Everything here blocks, so it only ever runs on
//! the input thread (see [`crate::worker`]), never on an async runtime.

use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reis::ei;
use reis::event::{Connection, Device, DeviceCapability};

use crate::eis::{InputError, State, lock};
use crate::wire::{Roundtrips, flush_all};
use crate::worker::{Down, Emit, Event};

/// How long one event may wait for room on a full socket. Its bytes stay queued after that.
pub(crate) const FLUSH_BUDGET: Duration = Duration::from_secs(2);
/// A busy compositor answers within a few frames; never hold input back longer than this.
const ROUNDTRIP_TIMEOUT: Duration = Duration::from_millis(250);
/// Rest after each key or button event, on top of the roundtrip, so the compositor finishes sending
/// it to the client first. Measured on KWin 6.6: without it a burst typed wrong-case characters on
/// every run; 0.5 ms already gave none. This keeps a wide margin for a busy compositor.
const PRESS_GAP: Duration = Duration::from_millis(4);
/// `ei_callback` interface version: the protocol has only ever had version 1.
const CALLBACK_VERSION: u32 = 1;

pub(crate) struct Emitter {
    pub(crate) conn: Connection,
    pub(crate) state: Arc<Mutex<State>>,
    pub(crate) socket: OwnedFd,
    pub(crate) roundtrips: Arc<Roundtrips>,
    /// Roundtrips issued so far; the next reply to wait for.
    pub(crate) issued: u64,
}

impl Emit for Emitter {
    /// Sends one event and waits for the compositor to read it (see [`crate::wire`]). This blocks
    /// the calling thread, normally for about a millisecond.
    fn emit(&mut self, event: Event) -> Result<(), InputError> {
        let cap = capability(event);
        {
            let mut state = lock(&self.state);
            let device = state.device(cap)?.clone();
            write(event, &mut state, &device);
            device.device().frame(self.conn.serial(), now_us());
        }
        // The reply only proves ordering, so its callback object needs no handler of its own.
        let _ = self.conn.connection().sync(CALLBACK_VERSION);
        self.issued += 1;
        flush_all(self.socket.as_fd(), FLUSH_BUDGET, || self.conn.flush()).map_err(|e| match e {
            rustix::io::Errno::AGAIN => InputError::CompositorBusy,
            e => InputError::Io(e),
        })?;
        if !self.roundtrips.wait(self.issued, ROUNDTRIP_TIMEOUT) {
            tracing::debug!("compositor slow to acknowledge an input event");
        }
        if matches!(cap, DeviceCapability::Keyboard | DeviceCapability::Button) {
            std::thread::sleep(PRESS_GAP);
        }
        Ok(())
    }

    fn down(&self) -> Down {
        let state = lock(&self.state);
        Down { buttons: state.held_buttons.clone(), keys: state.held_keys.clone() }
    }
}

fn capability(event: Event) -> DeviceCapability {
    match event {
        Event::MoveTo { .. } => DeviceCapability::PointerAbsolute,
        Event::Button { .. } => DeviceCapability::Button,
        Event::Scroll { .. } | Event::ScrollPixels { .. } => DeviceCapability::Scroll,
        Event::Key { .. } => DeviceCapability::Keyboard,
    }
}

/// Queues `event` on `device` and records what it leaves held.
fn write(event: Event, state: &mut State, d: &Device) {
    match event {
        Event::MoveTo { x, y } => {
            if let Some(p) = d.interface::<ei::PointerAbsolute>() {
                p.motion_absolute(x, y);
            }
        }
        Event::Button { button, pressed } => {
            if let Some(b) = d.interface::<ei::Button>() {
                let s = if pressed { ei::button::ButtonState::Press } else { ei::button::ButtonState::Released };
                b.button(button.evdev(), s);
            }
            if pressed {
                state.held_buttons.insert(button);
            } else {
                state.held_buttons.remove(&button);
            }
        }
        Event::Scroll { dx, dy } => {
            if let Some(s) = d.interface::<ei::Scroll>() {
                s.scroll_discrete(dx * 120, dy * 120);
            }
        }
        Event::ScrollPixels { dx, dy } => {
            if let Some(s) = d.interface::<ei::Scroll>() {
                s.scroll(dx, dy);
            }
        }
        Event::Key { evdev, pressed } => {
            if let Some(k) = d.interface::<ei::Keyboard>() {
                let s = if pressed { ei::keyboard::KeyState::Press } else { ei::keyboard::KeyState::Released };
                k.key(evdev, s);
            }
            if pressed {
                state.held_keys.insert(evdev);
            } else {
                state.held_keys.remove(&evdev);
            }
        }
    }
}

fn now_us() -> u64 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1_000
}
