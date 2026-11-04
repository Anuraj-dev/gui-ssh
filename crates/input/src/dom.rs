//! Browser `KeyboardEvent.code` (physical key position) -> Linux evdev key code.
//!
//! The Viewer sends physical positions, so the Target's own layout decides the character,
//! exactly like a USB keyboard plugged into the Target.

pub fn dom_code_to_evdev(code: &str) -> Option<u32> {
    if let Some(letter) = code.strip_prefix("Key") {
        return letter_code(letter);
    }
    if let Some(digit) = code.strip_prefix("Digit") {
        return match digit {
            "0" => Some(11),
            d => d.parse::<u32>().ok().filter(|n| (1..=9).contains(n)).map(|n| n + 1),
        };
    }
    if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return match n {
            1..=10 => Some(58 + n),
            11 => Some(87),
            12 => Some(88),
            _ => None,
        };
    }
    Some(match code {
        "Escape" => 1,
        "Minus" => 12,
        "Equal" => 13,
        "Backspace" => 14,
        "Tab" => 15,
        "BracketLeft" => 26,
        "BracketRight" => 27,
        "Enter" => 28,
        "ControlLeft" => 29,
        "Semicolon" => 39,
        "Quote" => 40,
        "Backquote" => 41,
        "ShiftLeft" => 42,
        "Backslash" => 43,
        "Comma" => 51,
        "Period" => 52,
        "Slash" => 53,
        "ShiftRight" => 54,
        "NumpadMultiply" => 55,
        "AltLeft" => 56,
        "Space" => 57,
        "CapsLock" => 58,
        "NumLock" => 69,
        "ScrollLock" => 70,
        "Numpad7" => 71,
        "Numpad8" => 72,
        "Numpad9" => 73,
        "NumpadSubtract" => 74,
        "Numpad4" => 75,
        "Numpad5" => 76,
        "Numpad6" => 77,
        "NumpadAdd" => 78,
        "Numpad1" => 79,
        "Numpad2" => 80,
        "Numpad3" => 81,
        "Numpad0" => 82,
        "NumpadDecimal" => 83,
        "IntlBackslash" => 86,
        "NumpadEnter" => 96,
        "ControlRight" => 97,
        "NumpadDivide" => 98,
        "PrintScreen" => 99,
        "AltRight" => 100,
        "Home" => 102,
        "ArrowUp" => 103,
        "PageUp" => 104,
        "ArrowLeft" => 105,
        "ArrowRight" => 106,
        "End" => 107,
        "ArrowDown" => 108,
        "PageDown" => 109,
        "Insert" => 110,
        "Delete" => 111,
        "Pause" => 119,
        "MetaLeft" => 125,
        "MetaRight" => 126,
        "ContextMenu" => 127,
        _ => return None,
    })
}

fn letter_code(letter: &str) -> Option<u32> {
    const QWERTY_ROWS: [(&str, u32); 3] = [("QWERTYUIOP", 16), ("ASDFGHJKL", 30), ("ZXCVBNM", 44)];
    let mut chars = letter.chars();
    let (c, None) = (chars.next()?, chars.next()) else { return None };
    QWERTY_ROWS
        .iter()
        .find_map(|(row, start)| row.find(c).map(|i| start + i as u32))
}

#[cfg(test)]
mod tests {
    use super::dom_code_to_evdev as code;

    #[test]
    fn maps_letters_digits_and_function_keys() {
        assert_eq!(code("KeyQ"), Some(16));
        assert_eq!(code("KeyA"), Some(30));
        assert_eq!(code("KeyM"), Some(50));
        assert_eq!(code("Digit1"), Some(2));
        assert_eq!(code("Digit0"), Some(11));
        assert_eq!(code("F1"), Some(59));
        assert_eq!(code("F12"), Some(88));
    }

    #[test]
    fn maps_named_keys_and_rejects_unknown() {
        assert_eq!(code("Enter"), Some(28));
        assert_eq!(code("MetaLeft"), Some(125));
        assert_eq!(code("ArrowDown"), Some(108));
        assert_eq!(code("Keyq"), None);
        assert_eq!(code("F13"), None);
        assert_eq!(code("Fn"), None);
    }
}
