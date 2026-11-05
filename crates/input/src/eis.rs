//! EIS connection state shared between the event thread and the input thread: tracked devices,
//! the keyboard layout, and the types callers see.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};

use reis::event::{Device, DeviceCapability};
use thiserror::Error;

use crate::emitter::FLUSH_BUDGET;
use crate::layout::Layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    pub(crate) fn evdev(self) -> u32 {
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
    #[error("the compositor has not read input events for {FLUSH_BUDGET:?}; they stay queued in order")]
    CompositorBusy,
    #[error("EIS connection lost: {0}")]
    Io(rustix::io::Errno),
    #[error("no keyboard layout received from the compositor")]
    NoLayout,
    #[error("the input thread stopped; no more input can be sent")]
    Stopped,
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
    pub(crate) held_buttons: BTreeSet<Button>,
    pub(crate) held_keys: BTreeSet<u32>,
}

impl State {
    pub(crate) fn device(&self, cap: DeviceCapability) -> Result<&Device, InputError> {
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

pub(crate) fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}
