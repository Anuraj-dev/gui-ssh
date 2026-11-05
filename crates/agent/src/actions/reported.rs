//! The public Agent actions: each runs its `_raw` twin in `actions.rs`, then tells every Viewer
//! what was done (or refused) through [`Activity`]. This is the only place events are emitted.

use anyhow::Result;
use gui_ssh_geometry::{MAX_SHOT, Size, fit_within};
use gui_ssh_input::Button;

use super::{Desktop, ScrollDirection, Shot};
use crate::events::{Action, Activity, Outcome, now_ms};

impl Desktop {
    /// The channel Viewers subscribe to for what the Agent does. Shared by all clones.
    pub fn activity(&self) -> Activity {
        self.activity.clone()
    }

    pub async fn screenshot(&self) -> Result<Shot> {
        let result = self.screenshot_raw().await;
        self.report(Action::Screenshot, &result).await;
        result
    }

    pub async fn zoom(&self, region: [i64; 4]) -> Result<Shot> {
        let result = self.zoom_raw(region).await;
        self.report(Action::Zoom, &result).await;
        result
    }

    pub async fn mouse_move(&self, at: [i64; 2]) -> Result<()> {
        let result = self.mouse_move_raw(at).await;
        self.report(Action::MouseMove(at), &result).await;
        result
    }

    pub async fn click(&self, button: Button, at: [i64; 2], count: u32) -> Result<()> {
        self.mark_input();
        let result = self.click_raw(button, at, count).await;
        self.report(Action::Click(button, at, count), &result).await;
        result
    }

    pub async fn drag(&self, from: [i64; 2], to: [i64; 2]) -> Result<()> {
        self.mark_input();
        let result = self.drag_raw(from, to).await;
        self.report(Action::Drag { from, to }, &result).await;
        result
    }

    pub async fn type_text(&self, text: &str) -> Result<()> {
        self.mark_input();
        let result = self.type_text_raw(text).await;
        self.report(Action::Type(text), &result).await;
        result
    }

    pub async fn key(&self, spec: &str) -> Result<()> {
        self.mark_input();
        let result = self.key_raw(spec).await;
        self.report(Action::Key(spec), &result).await;
        result
    }

    pub async fn scroll(&self, at: [i64; 2], direction: ScrollDirection, amount: u32) -> Result<()> {
        let result = self.scroll_raw(at, direction, amount).await;
        self.report(Action::Scroll { at, direction, amount }, &result).await;
        result
    }

    pub async fn clipboard_read(&self) -> Result<String> {
        let result = self.clipboard_read_raw().await;
        self.report(Action::ClipboardRead, &result).await;
        result
    }

    pub async fn clipboard_write(&self, text: &str) -> Result<()> {
        let result = self.clipboard_write_raw(text).await;
        self.report(Action::ClipboardWrite(text), &result).await;
        result
    }

    pub(super) async fn report<T>(&self, action: Action<'_>, result: &Result<T>) {
        if !self.activity.has_listeners() {
            return;
        }
        let outcome = Outcome::of(result);
        self.activity.emit(action.event(self.shot_size().await, outcome, now_ms()));
    }

    /// Size of the screenshot the Agent's coordinates refer to, or `None` before the first frame.
    async fn shot_size(&self) -> Option<Size> {
        let frame = self.frame().await.ok()?;
        Some(fit_within(frame.size, MAX_SHOT))
    }
}
