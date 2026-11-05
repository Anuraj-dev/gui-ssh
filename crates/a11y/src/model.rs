//! What the walk returns and what the Agent sees: raw [`Node`]s from AT-SPI, and the
//! role/state vocabulary used to decide what is worth showing.

use atspi::{Role, State, StateSet};
use gui_ssh_geometry::ShotRect;

/// Integer rectangle as AT-SPI reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl IRect {
    /// Zero or negative sizes are AT-SPI's way of saying "unknown".
    pub fn has_area(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    pub fn intersection(&self, other: &IRect) -> Option<IRect> {
        let (x0, y0) = (self.x.max(other.x), self.y.max(other.y));
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        (x1 > x0 && y1 > y0).then_some(IRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
    }
}

/// An object on the accessibility bus: unique connection name plus object path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObjRef {
    pub bus: String,
    pub path: String,
}

/// One accessible object, as walked. Extents are window-relative.
#[derive(Clone, Debug)]
pub struct Node {
    pub obj: ObjRef,
    pub parent: Option<usize>,
    pub role: Role,
    pub name: String,
    pub states: StateSet,
    pub actions: Vec<String>,
    pub extents: Option<IRect>,
}

impl Node {
    pub fn is_showing(&self) -> bool {
        self.states.contains(State::Showing)
    }

    /// Worth a line in an actionable outline: a control role, or an action beyond "focus".
    pub fn is_interactive(&self) -> bool {
        is_control_role(self.role)
            || (self.role == Role::Text && self.states.contains(State::Editable))
            || self.actions.iter().any(|a| !is_focus_action(a))
    }

    /// Static content that gives context (labels, headings, document text).
    pub fn is_text(&self) -> bool {
        matches!(
            self.role,
            Role::Label | Role::Heading | Role::Paragraph | Role::Static | Role::Caption | Role::Terminal
        ) && !self.name.trim().is_empty()
    }
}

fn is_control_role(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::ToggleButton
            | Role::CheckBox
            | Role::RadioButton
            | Role::CheckMenuItem
            | Role::RadioMenuItem
            | Role::MenuItem
            | Role::Menu
            | Role::Link
            | Role::Entry
            | Role::PasswordText
            | Role::SpinButton
            | Role::ComboBox
            | Role::PageTab
            | Role::ListItem
            | Role::TreeItem
            | Role::Slider
            | Role::PushButtonMenu
    )
}

/// Qt exposes `SetFocus` on nearly every widget; it does not make an element a control.
pub fn is_focus_action(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "setfocus" || n == "focus" || n == "grabfocus"
}

/// The states worth a word in the outline; the rest is noise. Absent ENABLED reads as `disabled`.
pub fn state_words(states: StateSet) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !(states.contains(State::Enabled) || states.contains(State::Sensitive)) {
        out.push("disabled");
    }
    for (state, word) in [
        (State::Checked, "checked"),
        (State::Pressed, "pressed"),
        (State::Selected, "selected"),
        (State::Expanded, "expanded"),
        (State::Focused, "focused"),
        (State::Editable, "editable"),
        (State::Active, "active"),
    ] {
        if states.contains(state) {
            out.push(word);
        }
    }
    out
}

/// A control as the Agent sees it. `bbox` is in screenshot pixels, `None` when it cannot be
/// placed reliably.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub id: String,
    pub role: String,
    pub name: String,
    pub states: Vec<&'static str>,
    pub actions: Vec<String>,
    pub bbox: Option<ShotRect>,
}
