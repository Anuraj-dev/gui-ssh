//! The libei sender connection: device tracking and low-level event emission.

use std::collections::BTreeSet;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gui_ssh_geometry::ScreenRect;
use reis::ei;
use reis::event::{Connection, Device, DeviceCapability};
use thiserror::Error;
use tokio::sync::watch;

use crate::layout::{KeyStroke, Layout};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    fn evdev(self) -> u32 {
        match self {
            Self::Left => crate::evdev::BTN_LEFT,
            Self::Right => crate::evdev::BTN_RIGHT,
            Self::Middle => crate::evdev::BTN_MIDDLE,
        }
    }
}

#[derive(Debug, Error)]
pub enum InputError {
    #[error("no active {0:?} input device (the compositor paused or removed it)")]
    NoDevice(DeviceCapability),
    #[error("EIS connection lost: {0}")]
    Io(#[from] rustix::io::Errno),
    #[error("no keyboard layout received from the compositor")]
    NoLayout,
}

pub(crate) struct Tracked {
    pub(crate) device: Device,
    pub(crate) resumed: bool,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) devices: Vec<Tracked>,
    pub(crate) layout: Option<Arc<Layout>>,
    pub(crate) sequence: u32,
    /// Buttons and keys this process currently holds down, so they can be released.
    held_buttons: BTreeSet<Button>,
    held_keys: BTreeSet<u32>,
}

impl State {
    fn device(&self, cap: DeviceCapability) -> Result<&Device, InputError> {
        self.devices
            .iter()
            .find(|t| t.resumed && t.device.has_capability(cap))
            .map(|t| &t.device)
            .ok_or(InputError::NoDevice(cap))
    }

    pub(crate) fn ready(&self) -> bool {
        let has = |cap| self.device(cap).is_ok();
        has(DeviceCapability::PointerAbsolute)
            && has(DeviceCapability::Button)
            && has(DeviceCapability::Keyboard)
            && self.layout.is_some()
    }
}

/// Handle to the EIS connection. Cheap to clone.
#[derive(Clone)]
pub struct Input {
    conn: Connection,
    state: Arc<Mutex<State>>,
}

impl Input {
    /// Handshakes on the portal's EIS socket and waits until pointer, button, and keyboard
    /// devices are usable.
    pub async fn connect(fd: OwnedFd, timeout: Duration) -> anyhow::Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let (ready_tx, mut ready_rx) = watch::channel(false);
        let (conn_tx, conn_rx) = tokio::sync::oneshot::channel();
        // reis' event stream is not `Send`, so it gets its own thread and single-threaded runtime.
        let thread_state = state.clone();
        std::thread::Builder::new().name("eis".into()).spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = conn_tx.send(Err(anyhow::Error::from(e)));
                    return;
                }
            };
            runtime.block_on(crate::events::run(fd, thread_state, ready_tx, conn_tx));
        })?;
        let conn = conn_rx.await.map_err(|_| anyhow::anyhow!("EIS thread exited during setup"))??;
        tokio::time::timeout(timeout, ready_rx.wait_for(|r| *r))
            .await
            .map_err(|_| anyhow::anyhow!("EIS devices not ready within {timeout:?}"))?
            .map_err(|_| anyhow::anyhow!("EIS connection closed during setup"))?;
        Ok(Self { conn, state })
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

    pub fn move_to(&self, x: f32, y: f32) -> Result<(), InputError> {
        self.emit(DeviceCapability::PointerAbsolute, |_, d| {
            if let Some(p) = d.interface::<ei::PointerAbsolute>() {
                p.motion_absolute(x, y);
            }
        })
    }

    pub fn button(&self, button: Button, pressed: bool) -> Result<(), InputError> {
        self.emit(DeviceCapability::Button, |state, d| {
            if let Some(b) = d.interface::<ei::Button>() {
                let s = if pressed { ei::button::ButtonState::Press } else { ei::button::ButtonState::Released };
                b.button(button.evdev(), s);
            }
            if pressed {
                state.held_buttons.insert(button);
            } else {
                state.held_buttons.remove(&button);
            }
        })
    }

    /// Wheel scroll in detents; positive `dy` scrolls down, positive `dx` scrolls right.
    pub fn scroll(&self, dx: i32, dy: i32) -> Result<(), InputError> {
        self.emit(DeviceCapability::Scroll, |_, d| {
            if let Some(s) = d.interface::<ei::Scroll>() {
                s.scroll_discrete(dx * 120, dy * 120);
            }
        })
    }

    /// Smooth scroll in logical pixels (trackpad-style, from the Viewer's wheel events).
    pub fn scroll_pixels(&self, dx: f32, dy: f32) -> Result<(), InputError> {
        self.emit(DeviceCapability::Scroll, |_, d| {
            if let Some(s) = d.interface::<ei::Scroll>() {
                s.scroll(dx, dy);
            }
        })
    }

    pub fn key(&self, evdev: u32, pressed: bool) -> Result<(), InputError> {
        self.emit(DeviceCapability::Keyboard, |state, d| {
            if let Some(k) = d.interface::<ei::Keyboard>() {
                let s = if pressed { ei::keyboard::KeyState::Press } else { ei::keyboard::KeyState::Released };
                k.key(evdev, s);
            }
            if pressed {
                state.held_keys.insert(evdev);
            } else {
                state.held_keys.remove(&evdev);
            }
        })
    }

    /// Press and release one stroke (with its modifiers).
    pub fn stroke(&self, stroke: &KeyStroke) -> Result<(), InputError> {
        for &m in &stroke.mods {
            self.key(m, true)?;
        }
        self.key(stroke.key, true)?;
        self.key(stroke.key, false)?;
        for &m in stroke.mods.iter().rev() {
            self.key(m, false)?;
        }
        Ok(())
    }

    /// Releases every button and key this process holds (used on takeover).
    pub fn release_all(&self) {
        let (buttons, keys) = {
            let s = lock(&self.state);
            (s.held_buttons.clone(), s.held_keys.clone())
        };
        for b in buttons {
            let _ = self.button(b, false);
        }
        for k in keys.into_iter().rev() {
            let _ = self.key(k, false);
        }
    }

    fn emit(&self, cap: DeviceCapability, send: impl FnOnce(&mut State, &Device)) -> Result<(), InputError> {
        let mut state = lock(&self.state);
        let device = state.device(cap)?.clone();
        send(&mut state, &device);
        device.device().frame(self.conn.serial(), now_us());
        self.conn.flush()?;
        Ok(())
    }
}

pub(crate) fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_us() -> u64 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1_000
}
