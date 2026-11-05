//! Emulated pointer and keyboard input on the live desktop, through the portal's EIS socket.
//!
//! - [`Input`] owns the libei connection and sends low-level events (absolute motion,
//!   buttons, wheel, evdev keys) from a dedicated thread, so callers never block an async runtime.
//! - [`Layout`] turns text and key-combo names into evdev key strokes using the keymap the
//!   compositor sends, so typed text matches the Target's keyboard layout.
//! - [`dom_code_to_evdev`] maps browser `KeyboardEvent.code` values for the Viewer.

mod dom;
mod eis;
mod emitter;
mod events;
mod input;
mod keynames;
mod layout;
mod wire;
mod worker;

pub use dom::dom_code_to_evdev;
pub use eis::{Button, InputError};
pub use input::Input;
pub use layout::{KeyStroke, Layout, LayoutError};
pub use worker::Event;

/// Linux evdev key and button codes used directly by callers.
pub mod evdev {
    pub const BTN_LEFT: u32 = 0x110;
    pub const BTN_RIGHT: u32 = 0x111;
    pub const BTN_MIDDLE: u32 = 0x112;
}
