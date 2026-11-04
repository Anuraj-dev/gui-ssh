//! Friendly key names (xdotool / Anthropic computer-use style) -> xkb keysym names.

/// Returns the xkb keysym name for a friendly alias, or `None` if `name` is not an alias.
/// Matching is case-insensitive.
pub(crate) fn alias(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    Some(match lower.as_str() {
        "ctrl" | "control" | "ctrl_l" | "lctrl" => "Control_L",
        "ctrl_r" | "rctrl" => "Control_R",
        "alt" | "option" | "alt_l" | "lalt" => "Alt_L",
        "alt_r" | "ralt" | "altgr" => "ISO_Level3_Shift",
        "shift" | "shift_l" | "lshift" => "Shift_L",
        "shift_r" | "rshift" => "Shift_R",
        "super" | "super_l" | "meta" | "cmd" | "command" | "win" | "windows" => "Super_L",
        "enter" | "return" => "Return",
        "esc" | "escape" => "Escape",
        "backspace" => "BackSpace",
        "tab" => "Tab",
        "space" | "spacebar" => "space",
        "delete" | "del" => "Delete",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "page_up" | "pgup" | "prior" => "Prior",
        "pagedown" | "page_down" | "pgdn" | "next" => "Next",
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "print" | "printscreen" | "prtsc" => "Print",
        "capslock" | "caps_lock" => "Caps_Lock",
        "menu" | "contextmenu" => "Menu",
        "plus" => "plus",
        "minus" => "minus",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::alias;

    #[test]
    fn aliases_are_case_insensitive() {
        assert_eq!(alias("CTRL"), Some("Control_L"));
        assert_eq!(alias("cmd"), Some("Super_L"));
        assert_eq!(alias("Page_Down"), Some("Next"));
        assert_eq!(alias("F5"), None, "F-keys resolve through xkb directly");
    }
}
