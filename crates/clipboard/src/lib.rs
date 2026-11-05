//! The Target's text clipboard as a typed handle shared by the Viewer path and the Agent path.
//!
//! [`channel`] returns the [`Clipboard`] callers hold and the [`Backend`] a portal session drives:
//! the backend answers [`Command`]s and publishes each change of the Target's selection as an
//! [`Offer`]. Rules about what may be read live in [`policy`]; nothing here touches the portal.

mod policy;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use thiserror::Error;
use tokio::sync::{mpsc, oneshot, watch};

pub use policy::{MAX_TEXT_BYTES, PASSWORD_HINT, TEXT_MIMES, check_size, is_secret, text_mime};

/// How long the backend gets to set or read the selection.
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an Agent read waits for a copy it just caused to be reported.
const FRESH_GRACE: Duration = Duration::from_millis(500);

/// What the Target's selection offers right now. `seq` rises on every change, including clears
/// and our own writes, so "changed since X" is `seq > X`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub seq: u64,
    /// MIME types the owner offers; empty when the clipboard was cleared.
    pub mimes: Vec<String>,
    /// The portal session (gui-ssh) owns the selection: the text came from [`Clipboard::set_text`].
    pub ours: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ClipboardError {
    #[error("clipboard is not available on this Target (the portal session started without it)")]
    Unavailable,
    #[error("clipboard text is {bytes} bytes; the limit is {max}")]
    TooLarge { bytes: usize, max: usize },
    #[error("the clipboard is empty")]
    Empty,
    #[error("the clipboard holds no text (offers {0:?})")]
    NoText(Vec<String>),
    #[error("the clipboard text is not valid UTF-8")]
    NotUtf8,
    #[error("refused: the clipboard holds a password manager's copy, which is never shown to the Agent")]
    PasswordManager,
    #[error(
        "refused: nothing was copied since your last input, so the clipboard holds what the human copied \
         earlier. Copy it yourself first (key ctrl+c), then call clipboard_read"
    )]
    Stale,
    #[error("the Target did not answer in time")]
    Timeout,
    #[error("{0}")]
    Portal(String),
}

impl ClipboardError {
    /// A rule kept the Agent from the text, as opposed to the clipboard failing.
    pub fn is_refusal(&self) -> bool {
        matches!(self, Self::PasswordManager | Self::Stale)
    }
}

/// A request for the backend. Replies go through `done`.
#[derive(Debug)]
pub enum Command {
    /// Become the selection owner offering `text` and serve it to whoever pastes.
    Set { text: String, done: oneshot::Sender<Result<(), ClipboardError>> },
    /// Read the current selection as `mime`, at most [`MAX_TEXT_BYTES`] plus one byte.
    Read { mime: &'static str, done: oneshot::Sender<Result<Vec<u8>, ClipboardError>> },
}

/// The portal side of the channel.
pub struct Backend {
    pub commands: mpsc::Receiver<Command>,
    offers: watch::Sender<Offer>,
}

impl Backend {
    /// Reports that the selection changed.
    pub fn publish(&self, mimes: Vec<String>, ours: bool) {
        self.offers.send_modify(|offer| {
            offer.seq += 1;
            offer.mimes = mimes;
            offer.ours = ours;
        });
    }
}

#[derive(Clone)]
pub struct Clipboard {
    commands: mpsc::Sender<Command>,
    offers: watch::Receiver<Offer>,
    /// The text last set through this handle, which is what an `ours` selection holds.
    own: Arc<Mutex<Option<String>>>,
}

pub fn channel() -> (Clipboard, Backend) {
    let (commands_tx, commands_rx) = mpsc::channel(8);
    let (offers_tx, offers_rx) = watch::channel(Offer::default());
    let clipboard = Clipboard { commands: commands_tx, offers: offers_rx, own: Arc::default() };
    (clipboard, Backend { commands: commands_rx, offers: offers_tx })
}

impl Clipboard {
    pub fn offer(&self) -> Offer {
        self.offers.borrow().clone()
    }

    /// The offer sequence number now; callers keep it to later ask whether anything changed.
    pub fn seq(&self) -> u64 {
        self.offers.borrow().seq
    }

    /// Makes `text` the Target's clipboard.
    pub async fn set_text(&self, text: String) -> Result<(), ClipboardError> {
        check_size(text.len())?;
        let copy = text.clone();
        self.ask(|done| Command::Set { text, done }).await?;
        *self.own.lock().unwrap_or_else(|e| e.into_inner()) = Some(copy);
        Ok(())
    }

    /// The Target's clipboard text, whoever put it there. For the human; Agent reads go through
    /// [`Clipboard::read_text_for_agent`].
    pub async fn read_text(&self) -> Result<String, ClipboardError> {
        self.read_offer(&self.offer()).await
    }

    /// The Target's clipboard text under the Agent's rules (see [`policy::agent_may_read`]).
    /// `since` is [`Clipboard::seq`] from when the Agent last sent input.
    pub async fn read_text_for_agent(&self, since: u64) -> Result<String, ClipboardError> {
        let allowed = |offer: &Offer| policy::agent_may_read(offer, since);
        let mut offers = self.offers.clone();
        // The Target reports a copy a moment after the keys that caused it.
        let settled = tokio::time::timeout(FRESH_GRACE, offers.wait_for(|o| allowed(o) != Err(ClipboardError::Stale))).await;
        let offer = settled.ok().and_then(Result::ok).map(|offer| offer.clone()).unwrap_or_else(|| self.offer());
        allowed(&offer)?;
        self.read_offer(&offer).await
    }

    /// The first selection change after `since` that did not come from us, if one arrives within
    /// `timeout`: how a Viewer's Ctrl+C is told apart from a clipboard that never changed.
    pub async fn wait_copy(&self, since: u64, timeout: Duration) -> Option<Offer> {
        let mut offers = self.offers.clone();
        let found = tokio::time::timeout(timeout, offers.wait_for(|o| o.seq > since && !o.ours)).await;
        found.ok()?.ok().map(|offer| offer.clone())
    }

    async fn read_offer(&self, offer: &Offer) -> Result<String, ClipboardError> {
        if offer.ours
            && let Some(text) = self.own.lock().unwrap_or_else(|e| e.into_inner()).clone()
        {
            return Ok(text);
        }
        let Some(mime) = text_mime(&offer.mimes) else {
            return Err(if offer.mimes.is_empty() { ClipboardError::Empty } else { ClipboardError::NoText(offer.mimes.clone()) });
        };
        let bytes = self.ask(|done| Command::Read { mime, done }).await?;
        check_size(bytes.len())?;
        String::from_utf8(bytes).map_err(|_| ClipboardError::NotUtf8)
    }

    async fn ask<T>(&self, command: impl FnOnce(oneshot::Sender<Result<T, ClipboardError>>) -> Command) -> Result<T, ClipboardError> {
        let (done, reply) = oneshot::channel();
        self.commands.send(command(done)).await.map_err(|_| ClipboardError::Unavailable)?;
        match tokio::time::timeout(REPLY_TIMEOUT, reply).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(ClipboardError::Unavailable),
            Err(_) => Err(ClipboardError::Timeout),
        }
    }
}

#[cfg(test)]
mod tests;
