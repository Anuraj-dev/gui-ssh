//! A Viewer's clipboard traffic: its paste, and its copy chords. Paste is the human's own action
//! (the browser's `paste` event), so it needs no policy beyond the size cap; the Agent's rules are
//! in `gui_ssh_clipboard`.
//!
//! Ctrl+V is split in two by the Viewer: it forwards Ctrl and keeps V back. The daemon sets the
//! Target's clipboard and only then presses V, so the Target never pastes the old clipboard.

use std::collections::BTreeSet;
use std::time::Duration;

use gui_ssh_clipboard::Clipboard;
use gui_ssh_input::{Event, Layout, dom_code_to_evdev};
use tokio::sync::mpsc::UnboundedSender;

use super::protocol::ServerMsg;

/// How long after a copy chord the Target may take to report its new selection.
const COPY_WAIT: Duration = Duration::from_millis(1500);

const LEFT_CTRL: u32 = 29;
const RIGHT_CTRL: u32 = 97;

/// One Viewer's clipboard: requests in, [`ServerMsg`]s out through `notify`.
pub struct Clip {
    clipboard: Option<Clipboard>,
    notify: UnboundedSender<ServerMsg>,
}

impl Clip {
    pub fn new(clipboard: Option<Clipboard>, notify: UnboundedSender<ServerMsg>) -> Self {
        Self { clipboard, notify }
    }

    /// Sets the Target's clipboard to `text` and returns the keys that paste it, or `None` after
    /// telling the Viewer why not.
    pub async fn paste(&self, text: String, held: &BTreeSet<u32>, layout: Option<&Layout>) -> Option<Vec<Event>> {
        let clipboard = self.available()?;
        if let Err(e) = clipboard.set_text(text).await {
            tracing::info!("viewer paste refused: {e}");
            self.error(e.to_string());
            return None;
        }
        Some(paste_keys(held, layout))
    }

    /// Reads the Target's clipboard in the background and sends it to the Viewer. With
    /// `after_copy`, first waits for the Target's selection to change: the Viewer sent this just
    /// before a copy chord, so what changes next is that copy.
    pub fn pull(&self, after_copy: bool) {
        // Every Ctrl+C would complain on a Target without clipboard; only an explicit pull does.
        let clipboard = if after_copy { self.clipboard.as_ref() } else { self.available() };
        let Some(clipboard) = clipboard else { return };
        let (clipboard, notify) = (clipboard.clone(), self.notify.clone());
        let since = clipboard.seq();
        tokio::spawn(async move {
            if after_copy && clipboard.wait_copy(since, COPY_WAIT).await.is_none() {
                return; // the chord copied nothing (empty selection, or not a copy in this app)
            }
            let msg = match clipboard.read_text().await {
                Ok(text) => ServerMsg::Clipboard { text, seq: clipboard.seq() },
                Err(e) => ServerMsg::ClipboardError { message: e.to_string() },
            };
            let _ = notify.send(msg);
        });
    }

    fn available(&self) -> Option<&Clipboard> {
        if self.clipboard.is_none() {
            self.error("The Target has no clipboard access (the portal session started without it).".into());
        }
        self.clipboard.as_ref()
    }

    fn error(&self, message: String) {
        let _ = self.notify.send(ServerMsg::ClipboardError { message });
    }
}

/// The keys that make the Target paste, given the keys this Viewer holds. When the human already
/// holds Ctrl (and maybe Shift for terminals) only V is tapped, so the Target sees the chord the
/// human pressed. Without Ctrl (a paste by other means) a full Ctrl+V is sent.
fn paste_keys(held: &BTreeSet<u32>, layout: Option<&Layout>) -> Vec<Event> {
    let tap = |evdev| [Event::Key { evdev, pressed: true }, Event::Key { evdev, pressed: false }];
    if held.contains(&LEFT_CTRL) || held.contains(&RIGHT_CTRL) {
        return tap(dom_code_to_evdev("KeyV").unwrap_or(47)).to_vec();
    }
    let chord = layout.and_then(|l| l.combo("ctrl+v").ok()).unwrap_or_else(|| vec![LEFT_CTRL, 47]);
    let Some((&key, mods)) = chord.split_last() else { return Vec::new() };
    let down = |evdev| Event::Key { evdev, pressed: true };
    let up = |evdev| Event::Key { evdev, pressed: false };
    mods.iter().map(|&m| down(m)).chain([down(key), up(key)]).chain(mods.iter().rev().map(|&m| up(m))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(events: &[Event]) -> Vec<(u32, bool)> {
        events
            .iter()
            .map(|e| match e {
                Event::Key { evdev, pressed } => (*evdev, *pressed),
                other => panic!("not a key: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn held_ctrl_means_only_v_is_tapped() {
        let events = paste_keys(&BTreeSet::from([LEFT_CTRL, 42]), None);
        assert_eq!(pressed(&events), [(47, true), (47, false)]);
        let events = paste_keys(&BTreeSet::from([RIGHT_CTRL]), None);
        assert_eq!(pressed(&events), [(47, true), (47, false)]);
    }

    #[test]
    fn no_ctrl_held_sends_a_whole_ctrl_v() {
        let events = paste_keys(&BTreeSet::new(), None);
        assert_eq!(pressed(&events), [(LEFT_CTRL, true), (47, true), (47, false), (LEFT_CTRL, false)]);
    }

    #[tokio::test]
    async fn pull_without_clipboard_says_so() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        Clip::new(None, tx).pull(false);
        assert!(matches!(rx.recv().await, Some(ServerMsg::ClipboardError { .. })));
    }

    #[tokio::test]
    async fn paste_too_large_is_refused_without_keys() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (clipboard, _backend) = gui_ssh_clipboard::channel();
        let clip = Clip::new(Some(clipboard), tx);
        let big = "x".repeat(gui_ssh_clipboard::MAX_TEXT_BYTES + 1);
        assert!(clip.paste(big, &BTreeSet::new(), None).await.is_none());
        assert!(matches!(rx.recv().await, Some(ServerMsg::ClipboardError { .. })));
    }

    #[tokio::test]
    async fn paste_sets_the_clipboard_before_returning_keys() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let (clipboard, mut backend) = gui_ssh_clipboard::channel();
        let clip = Clip::new(Some(clipboard), tx);
        let held = BTreeSet::from([LEFT_CTRL]);
        let pasting = tokio::spawn(async move { clip.paste("hi".into(), &held, None).await });
        let Some(gui_ssh_clipboard::Command::Set { text, done }) = backend.commands.recv().await else { panic!("no set") };
        assert_eq!(text, "hi");
        assert!(!pasting.is_finished(), "keys must wait for the backend");
        done.send(Ok(())).unwrap();
        assert_eq!(pasting.await.unwrap().map(|e| e.len()), Some(2));
    }
}
