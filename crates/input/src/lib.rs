//! Emulated pointer and keyboard input on the live desktop, through the portal's EIS socket.
//!
//! - [`Input`] owns the libei connection and sends low-level events (absolute motion,
//!   buttons, wheel, evdev keys).
//! - [`Layout`] turns text and key-combo names into evdev key strokes using the keymap the
//!   compositor sends, so typed text matches the Target's keyboard layout.
//! - [`dom_code_to_evdev`] maps browser `KeyboardEvent.code` values for the Viewer.

mod dom;
mod eis;
mod events;
mod keynames;
mod layout;
mod wire;

pub use dom::dom_code_to_evdev;
pub use eis::{Button, Input, InputError};
pub use layout::{KeyStroke, Layout, LayoutError};

/// Linux evdev key and button codes used directly by callers.
pub mod evdev {
    pub const BTN_LEFT: u32 = 0x110;
    pub const BTN_RIGHT: u32 = 0x111;
    pub const BTN_MIDDLE: u32 = 0x112;
}
