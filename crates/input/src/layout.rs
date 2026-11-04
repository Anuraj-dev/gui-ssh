//! Keyboard layout lookups: text and key combos -> evdev key strokes.

use std::collections::HashMap;

use thiserror::Error;
use xkbcommon::xkb::{self, Keycode, Keysym};

use crate::keynames;

/// xkb keycodes are evdev codes offset by 8.
const EVDEV_OFFSET: u32 = 8;

/// One key press: hold `mods` (evdev codes, in order), tap `key`, release `mods` in reverse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyStroke {
    pub mods: Vec<u32>,
    pub key: u32,
}

#[derive(Debug, Error, PartialEq)]
pub enum LayoutError {
    #[error("the compositor's keymap could not be compiled")]
    BadKeymap,
    #[error("{0:?} cannot be typed with the Target's keyboard layout")]
    Untypable(char),
    #[error("unknown key name {0:?}; use xdotool-style names such as ctrl, alt, shift, super, Return, Escape, Tab, F5, Page_Up, a")]
    UnknownKey(String),
    #[error("key {0:?} is not on the Target's keyboard layout")]
    NotOnLayout(String),
    #[error("empty key combo")]
    EmptyCombo,
}

/// The Target's keyboard layout (first xkb layout group), flattened into a keysym -> stroke
/// table at load time (xkb keymaps are not `Send`).
pub struct Layout {
    strokes: HashMap<u32, KeyStroke>,
}

impl Layout {
    /// Compiles an xkb text keymap, as sent by the compositor.
    pub fn from_keymap_text(text: String) -> Result<Self, LayoutError> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let text = text.trim_end_matches('\0').to_owned();
        let keymap =
            xkb::Keymap::new_from_string(&context, text, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS)
                .ok_or(LayoutError::BadKeymap)?;
        Ok(Self { strokes: build_table(&keymap) })
    }

    /// Strokes to type `text` literally.
    pub fn strokes_for_text(&self, text: &str) -> Result<Vec<KeyStroke>, LayoutError> {
        text.chars().map(|c| self.stroke_for_char(c)).collect()
    }

    pub fn stroke_for_char(&self, c: char) -> Result<KeyStroke, LayoutError> {
        let sym = match c {
            '\n' | '\r' => Keysym::Return,
            '\t' => Keysym::Tab,
            _ => Keysym::from_char(c),
        };
        self.stroke_for_keysym(sym).ok_or(LayoutError::Untypable(c))
    }

    /// Keys to press, in order, for a combo such as `ctrl+shift+t` (released in reverse).
    pub fn combo(&self, spec: &str) -> Result<Vec<u32>, LayoutError> {
        let spec = spec.trim();
        // A trailing "+" names the plus key itself: "ctrl++".
        let tokens: Vec<&str> = match spec.strip_suffix("++") {
            Some(head) => head.split('+').chain(std::iter::once("plus")).collect(),
            None if spec == "+" => vec!["plus"],
            None => spec.split('+').collect(),
        };
        let mut keys = Vec::new();
        for token in tokens.iter().map(|t| t.trim()) {
            if token.is_empty() {
                return Err(LayoutError::EmptyCombo);
            }
            let sym = resolve_name(token).ok_or_else(|| LayoutError::UnknownKey(token.to_owned()))?;
            let stroke = self.stroke_for_keysym(sym).ok_or_else(|| LayoutError::NotOnLayout(token.to_owned()))?;
            for k in stroke.mods.into_iter().chain([stroke.key]) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        Ok(keys)
    }

    pub fn stroke_for_keysym(&self, sym: Keysym) -> Option<KeyStroke> {
        self.strokes.get(&sym.raw()).cloned()
    }
}

/// For every keysym in layout group 0, the lowest-level key producing it plus the modifier
/// keys that level needs. Only Shift and AltGr (Level3) levels are supported.
fn build_table(keymap: &xkb::Keymap) -> HashMap<u32, KeyStroke> {
    let codes = keymap.min_keycode().raw()..=keymap.max_keycode().raw();
    let level0_key = |sym: Keysym| {
        codes
            .clone()
            .find(|&raw| keymap.key_get_syms_by_level(Keycode::new(raw), 0, 0).contains(&sym))
            .map(|raw| raw - EVDEV_OFFSET)
    };
    let mod_keys = |mask: u32| -> Option<Vec<u32>> {
        let mut keys = Vec::new();
        for index in (0..32u32).filter(|i| mask & (1 << i) != 0) {
            let sym = match keymap.mod_get_name(index) {
                xkb::MOD_NAME_SHIFT => Keysym::Shift_L,
                "Mod5" | "LevelThree" => Keysym::ISO_Level3_Shift,
                _ => return None,
            };
            keys.push(level0_key(sym)?);
        }
        Some(keys)
    };
    let mut best: HashMap<u32, (u32, KeyStroke)> = HashMap::new();
    for raw in codes.clone() {
        let code = Keycode::new(raw);
        for level in 0..keymap.num_levels_for_key(code, 0) {
            let syms = keymap.key_get_syms_by_level(code, 0, level);
            if syms.is_empty() {
                continue;
            }
            let mut masks = [0u32; 8];
            let n = keymap.key_get_mods_for_level(code, 0, level, &mut masks);
            let mut masks = masks[..n].to_vec();
            masks.sort_by_key(|m| m.count_ones()); // simplest modifier combination first
            let Some(mods) = masks.into_iter().find_map(mod_keys) else { continue };
            for sym in syms {
                let candidate = (level, KeyStroke { mods: mods.clone(), key: raw - EVDEV_OFFSET });
                best.entry(sym.raw())
                    .and_modify(|cur| {
                        if level < cur.0 {
                            *cur = candidate.clone();
                        }
                    })
                    .or_insert(candidate);
            }
        }
    }
    best.into_iter().map(|(sym, (_, stroke))| (sym, stroke)).collect()
}

/// Resolves one combo token: alias, then xkb keysym name, then a single literal character.
fn resolve_name(token: &str) -> Option<Keysym> {
    let name = keynames::alias(token).unwrap_or(token);
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Keysym::from_char(c));
    }
    let sym = xkb::keysym_from_name(name, xkb::KEYSYM_NO_FLAGS);
    let sym = if sym == Keysym::NoSymbol { xkb::keysym_from_name(name, xkb::KEYSYM_CASE_INSENSITIVE) } else { sym };
    (sym != Keysym::NoSymbol).then_some(sym)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_A: u32 = 30;
    const KEY_T: u32 = 20;
    const KEY_1: u32 = 2;
    const KEY_ENTER: u32 = 28;
    const KEY_LEFTSHIFT: u32 = 42;
    const KEY_LEFTCTRL: u32 = 29;
    const KEY_EQUAL: u32 = 13;
    const KEY_F5: u32 = 63;

    fn layout(name: &str) -> Layout {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(&context, "evdev", "pc105", name, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .expect("xkeyboard-config data is installed");
        Layout::from_keymap_text(keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)).unwrap()
    }

    #[test]
    fn text_uses_shift_only_when_needed() {
        let us = layout("us");
        assert_eq!(us.stroke_for_char('a').unwrap(), KeyStroke { mods: vec![], key: KEY_A });
        assert_eq!(us.stroke_for_char('A').unwrap(), KeyStroke { mods: vec![KEY_LEFTSHIFT], key: KEY_A });
        assert_eq!(us.stroke_for_char('!').unwrap(), KeyStroke { mods: vec![KEY_LEFTSHIFT], key: KEY_1 });
        assert_eq!(us.stroke_for_char('\n').unwrap(), KeyStroke { mods: vec![], key: KEY_ENTER });
    }

    #[test]
    fn text_follows_the_target_layout() {
        // On a German layout 'z' and 'y' swap places.
        let de = layout("de");
        assert_eq!(de.stroke_for_char('z').unwrap().key, 21, "KEY_Y position");
        // '@' is AltGr+q on de.
        let at = de.stroke_for_char('@').unwrap();
        assert_eq!(at.key, 16);
        assert_eq!(at.mods.len(), 1);
    }

    #[test]
    fn untypable_characters_are_reported() {
        assert_eq!(layout("us").stroke_for_char('ß'), Err(LayoutError::Untypable('ß')));
    }

    #[test]
    fn combos_resolve_aliases_and_keysyms() {
        let us = layout("us");
        assert_eq!(us.combo("ctrl+shift+t").unwrap(), [KEY_LEFTCTRL, KEY_LEFTSHIFT, KEY_T]);
        assert_eq!(us.combo("Return").unwrap(), [KEY_ENTER]);
        assert_eq!(us.combo("F5").unwrap(), [KEY_F5]);
        assert_eq!(us.combo("ctrl+plus").unwrap(), [KEY_LEFTCTRL, KEY_LEFTSHIFT, KEY_EQUAL]);
        assert_eq!(us.combo("ctrl++").unwrap(), [KEY_LEFTCTRL, KEY_LEFTSHIFT, KEY_EQUAL]);
    }

    #[test]
    fn bad_combos_are_rejected() {
        let us = layout("us");
        assert!(matches!(us.combo("ctrl+bogus_key"), Err(LayoutError::UnknownKey(_))));
        assert_eq!(us.combo("ctrl+"), Err(LayoutError::EmptyCombo));
    }
}
