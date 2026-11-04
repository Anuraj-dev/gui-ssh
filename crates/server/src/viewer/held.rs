//! What one Viewer connection holds down on the Target, and when it was last heard from, so holds
//! can be let go if the link goes silent. The Target autorepeats a held key, so a lost release
//! would otherwise type forever. Links do stall for over half a second and then recover, so only
//! keys that autorepeat go that soon: letting go of a Shift mid-stall would type what follows in
//! the wrong case, for no benefit, since a held modifier or button types nothing by itself.

use std::collections::BTreeSet;
use std::time::Duration;

use gui_ssh_input::Button;
use tokio::time::Instant;

/// Under the Target's usual 600 ms repeat delay, so a stall right after a press types no repeats.
const REPEATING_KEY_LIMIT: Duration = Duration::from_millis(500);
const OTHER_HOLD_LIMIT: Duration = Duration::from_secs(2);

/// Evdev codes of Ctrl, Shift, Alt, and Meta, left and right. These do not autorepeat.
const MODIFIERS: [u32; 8] = [29, 97, 42, 54, 56, 100, 125, 126];

fn repeats(key: u32) -> bool {
    !MODIFIERS.contains(&key)
}

#[derive(Debug)]
pub struct Held {
    pub keys: BTreeSet<u32>,
    pub buttons: BTreeSet<Button>,
    last_heard: Instant,
}

/// Holds taken out of [`Held`], for the caller to release on the Target.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Letting {
    pub keys: Vec<u32>,
    pub buttons: Vec<Button>,
}

impl Held {
    pub fn new(now: Instant) -> Self {
        Self { keys: BTreeSet::new(), buttons: BTreeSet::new(), last_heard: now }
    }

    pub fn heard(&mut self, now: Instant) {
        self.last_heard = now;
    }

    /// How long this Viewer has been silent.
    pub fn silence(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.last_heard)
    }

    pub fn clear(&mut self) {
        self.keys.clear();
        self.buttons.clear();
    }

    /// When a hold is due for release if nothing else is heard; `None` while nothing is held.
    pub fn deadline(&self) -> Option<Instant> {
        let limit = if self.keys.iter().any(|&k| repeats(k)) {
            REPEATING_KEY_LIMIT
        } else if !self.keys.is_empty() || !self.buttons.is_empty() {
            OTHER_HOLD_LIMIT
        } else {
            return None;
        };
        Some(self.last_heard + limit)
    }

    /// Everything still held.
    pub fn take_all(&mut self) -> Letting {
        Letting { keys: std::mem::take(&mut self.keys).into_iter().rev().collect(), buttons: std::mem::take(&mut self.buttons).into_iter().collect() }
    }

    /// The holds that have outlasted their limit at `now`.
    pub fn take_expired(&mut self, now: Instant) -> Letting {
        let silence = self.silence(now);
        if silence >= OTHER_HOLD_LIMIT {
            return self.take_all();
        }
        if silence < REPEATING_KEY_LIMIT {
            return Letting::default();
        }
        let (repeating, modifiers) = std::mem::take(&mut self.keys).into_iter().partition(|&k| repeats(k));
        self.keys = modifiers;
        Letting { keys: repeating.into_iter().rev().collect::<Vec<_>>(), buttons: Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u32 = 30;
    const SHIFT: u32 = 42;

    #[test]
    fn nothing_held_means_no_deadline() {
        let mut held = Held::new(Instant::now());
        assert_eq!(held.deadline(), None);
        held.keys.insert(A);
        assert!(held.deadline().is_some());
        held.clear();
        assert_eq!(held.deadline(), None);
    }

    #[test]
    fn hearing_from_the_viewer_pushes_the_deadline_back() {
        let start = Instant::now();
        let mut held = Held::new(start);
        held.keys.insert(A);
        assert_eq!(held.deadline(), Some(start + REPEATING_KEY_LIMIT));
        let later = start + Duration::from_millis(200);
        held.heard(later);
        assert_eq!(held.deadline(), Some(later + REPEATING_KEY_LIMIT));
        assert!(held.take_expired(start + Duration::from_millis(600)).keys.is_empty(), "heard 400 ms ago");
    }

    #[test]
    fn a_short_stall_lets_go_of_repeating_keys_and_keeps_modifiers_and_buttons() {
        let start = Instant::now();
        let mut held = Held::new(start);
        held.keys.extend([A, SHIFT]);
        held.buttons.insert(Button::Left);
        assert_eq!(held.take_expired(start + Duration::from_millis(499)), Letting::default());
        let let_go = held.take_expired(start + REPEATING_KEY_LIMIT);
        assert_eq!(let_go, Letting { keys: vec![A], buttons: vec![] });
        assert_eq!(held.deadline(), Some(start + OTHER_HOLD_LIMIT), "Shift and the button stay held");
    }

    #[test]
    fn a_long_stall_lets_go_of_everything() {
        let start = Instant::now();
        let mut held = Held::new(start);
        held.keys.insert(SHIFT);
        held.buttons.insert(Button::Left);
        let let_go = held.take_expired(start + OTHER_HOLD_LIMIT);
        assert_eq!(let_go, Letting { keys: vec![SHIFT], buttons: vec![Button::Left] });
        assert_eq!(held.deadline(), None);
    }
}
