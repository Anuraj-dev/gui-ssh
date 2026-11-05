//! Find and press UI elements by role and name through AT-SPI, instead of guessing pixels.
//!
//! Pipeline: [`apps`] lists windows -> [`pick`] chooses one -> [`tree`] walks it with limits ->
//! [`select`] filters, places boxes ([`anchor`] + `gui-ssh-geometry`) and issues [`ids`] ->
//! [`format`] renders text. [`actions`] runs `DoAction` / reads text; [`windows`] asks KWin
//! where windows are, since Wayland clients cannot know.

mod actions;
mod anchor;
mod apps;
mod bus;
mod format;
mod ids;
mod model;
mod pick;
mod proxy;
mod select;
mod service;
mod tree;
mod windows;

pub use actions::{MAX_TEXT_CHARS, NoAction, Performed};
pub use ids::StaleId;
pub use model::Element;
pub use pick::WindowSel;
pub use select::Select;
pub use service::{A11y, Acted, Query, Report};
