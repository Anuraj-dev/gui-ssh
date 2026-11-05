//! The Agent's view of the Target's clipboard. Writing replaces what the human copied; reading is
//! limited to text the Agent's own actions put there (see `gui_ssh_clipboard::policy`).
//!
//! The fresh-copy rule needs to know what the clipboard looked like when the Agent last sent
//! input: `mark_input` records the offer number at the start of every click, drag, key and type.
//! A copy the Agent causes (`key ctrl+c`) then has a higher number than the mark.

use std::sync::atomic::Ordering;

use anyhow::{Result, anyhow};
use gui_ssh_clipboard::Clipboard;

use super::Desktop;

impl Desktop {
    pub(super) fn mark_input(&self) {
        if let Some(clipboard) = &self.clipboard {
            self.input_mark.store(clipboard.seq(), Ordering::SeqCst);
        }
    }

    pub(super) async fn clipboard_read_raw(&self) -> Result<String> {
        let clipboard = self.clipboard()?;
        // Like input, a human at the Viewer may be copying something private right now.
        self.gate()?;
        Ok(clipboard.read_text_for_agent(self.input_mark.load(Ordering::SeqCst)).await?)
    }

    pub(super) async fn clipboard_write_raw(&self, text: &str) -> Result<()> {
        let clipboard = self.clipboard()?;
        self.gate()?;
        Ok(clipboard.set_text(text.to_owned()).await?)
    }

    fn clipboard(&self) -> Result<&Clipboard> {
        self.clipboard.as_ref().ok_or_else(|| anyhow!("clipboard is not available on this Target (the portal session started without it)"))
    }
}
