//! Computer-use actions in screenshot coordinates. Every input event is gated by takeover:
//! once the human holds control, the next event is refused, even mid-action.

use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use gui_ssh_a11y::A11y;
use gui_ssh_capture::{Frame, Frames};
use gui_ssh_clipboard::Clipboard;
use gui_ssh_control::Control;
use gui_ssh_geometry::{MAX_SHOT, Mapper, ScreenRect, Size, fit_within};
use gui_ssh_input::{Button, Event, Input};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use tokio::sync::{Mutex, OnceCell};
use tokio::time::sleep;

use crate::events::Activity;

mod clipboard;
mod reported;
mod ui;

const SHOT_QUALITY: u8 = 85;
pub(crate) const FRAME_WAIT: Duration = Duration::from_secs(5);
/// Pause between pointer events so apps see hover, press, and release as distinct.
const SETTLE: Duration = Duration::from_millis(30);
const DOUBLE_CLICK_GAP: Duration = Duration::from_millis(60);
const KEY_GAP: Duration = Duration::from_millis(8);
const DRAG_STEPS: u32 = 12;
const DRAG_STEP_GAP: Duration = Duration::from_millis(15);
const MAX_SCROLL: u32 = 50;

/// A JPEG image and its pixel size.
pub struct Shot {
    pub jpeg: Vec<u8>,
    pub size: Size,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

impl ScrollDirection {
    /// Wheel detents `(dx, dy)`; positive is right/down.
    fn detents(self, amount: u32) -> (i32, i32) {
        let n = amount as i32;
        match self {
            Self::Up => (0, -n),
            Self::Down => (0, n),
            Self::Left => (-n, 0),
            Self::Right => (n, 0),
        }
    }
}

/// The Target's desktop as the Agent sees it. Cheap to clone; clones share one input lock so
/// concurrent Agent sessions cannot interleave their events.
#[derive(Clone)]
pub struct Desktop {
    pub(crate) frames: Frames,
    input: Input,
    control: Control,
    busy: Arc<Mutex<()>>,
    activity: Activity,
    clipboard: Option<Clipboard>,
    /// Clipboard offer number when the Agent last sent input; see `clipboard.rs`.
    input_mark: Arc<AtomicU64>,
    /// Accessibility session, connected on first use or by [`Desktop::enable_accessibility`].
    ui: Arc<OnceCell<Arc<A11y>>>,
}

impl Desktop {
    pub fn new(frames: Frames, input: Input, control: Control) -> Self {
        Self {
            frames,
            input,
            control,
            busy: Arc::default(),
            activity: Activity::default(),
            clipboard: None,
            input_mark: Arc::default(),
            ui: Arc::default(),
        }
    }

    /// Gives the Agent the Target's text clipboard (`clipboard_read` / `clipboard_write`).
    pub fn with_clipboard(mut self, clipboard: Option<Clipboard>) -> Self {
        self.clipboard = clipboard;
        self
    }

    /// The whole screen, downscaled to fit [`MAX_SHOT`]. Allowed while the human has control.
    async fn screenshot_raw(&self) -> Result<Shot> {
        let frame = self.frame().await?;
        let size = fit_within(frame.size, MAX_SHOT);
        encode(frame, None, size).await
    }

    /// Region `[x0, y0, x1, y1]` of the last screenshot, at up to full screen resolution.
    async fn zoom_raw(&self, region: [i64; 4]) -> Result<Shot> {
        let frame = self.frame().await?;
        // Zoom only maps shot -> frame, so the screen rect is irrelevant here.
        let any_screen = ScreenRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
        let crop = Mapper::new(frame.size, any_screen, MAX_SHOT).shot_region_to_frame(region)?;
        let size = fit_within(Size::new(crop.width, crop.height), MAX_SHOT);
        encode(frame, Some(crop), size).await
    }

    async fn mouse_move_raw(&self, at: [i64; 2]) -> Result<()> {
        let _busy = self.busy.lock().await;
        self.move_to(at).await
    }

    async fn click_raw(&self, button: Button, at: [i64; 2], count: u32) -> Result<()> {
        let _busy = self.busy.lock().await;
        self.move_to(at).await?;
        sleep(SETTLE).await;
        for i in 0..count {
            if i > 0 {
                sleep(DOUBLE_CLICK_GAP).await;
            }
            self.gate()?;
            self.input.submit(&[Event::Button { button, pressed: true }, Event::Button { button, pressed: false }]).await?;
        }
        Ok(())
    }

    async fn drag_raw(&self, from: [i64; 2], to: [i64; 2]) -> Result<()> {
        let _busy = self.busy.lock().await;
        let mapper = self.mapper().await?;
        let start = mapper.shot_to_screen(from[0], from[1])?;
        let end = mapper.shot_to_screen(to[0], to[1])?;
        self.gate()?;
        self.input.move_to(start.0, start.1).await?;
        sleep(SETTLE).await;
        self.gate()?;
        self.input.button(Button::Left, true).await?;
        // Intermediate motion lets toolkits recognise a drag rather than a jump.
        let result = async {
            for step in 1..=DRAG_STEPS {
                sleep(DRAG_STEP_GAP).await;
                self.gate()?;
                let t = step as f32 / DRAG_STEPS as f32;
                self.input.move_to(start.0 + (end.0 - start.0) * t, start.1 + (end.1 - start.1) * t).await?;
            }
            sleep(SETTLE).await;
            Ok::<_, anyhow::Error>(())
        }
        .await;
        // Never leave the button held, even when the human took over mid-drag.
        let released = self.input.button(Button::Left, false).await;
        result?;
        Ok(released?)
    }

    /// Types `text` literally. Every character is checked against the layout before any is sent.
    async fn type_text_raw(&self, text: &str) -> Result<()> {
        let _busy = self.busy.lock().await;
        let strokes = self.input.layout()?.strokes_for_text(text)?;
        for stroke in &strokes {
            self.gate()?;
            self.input.stroke(stroke).await?;
            sleep(KEY_GAP).await;
        }
        Ok(())
    }

    /// Presses xdotool-style combos, e.g. `ctrl+s` or `ctrl+a BackSpace` (space-separated
    /// combos are pressed in sequence).
    async fn key_raw(&self, spec: &str) -> Result<()> {
        let _busy = self.busy.lock().await;
        let layout = self.input.layout()?;
        let combos = spec.split_whitespace().map(|c| layout.combo(c)).collect::<Result<Vec<_>, _>>()?;
        if combos.is_empty() {
            bail!("no key given");
        }
        for keys in &combos {
            self.gate()?;
            // A failure part-way through releases the keys already pressed, inside the input layer.
            self.input.chord(keys).await?;
            sleep(KEY_GAP).await;
        }
        Ok(())
    }

    async fn scroll_raw(&self, at: [i64; 2], direction: ScrollDirection, amount: u32) -> Result<()> {
        if !(1..=MAX_SCROLL).contains(&amount) {
            bail!("scroll_amount must be 1..={MAX_SCROLL}, got {amount}");
        }
        let _busy = self.busy.lock().await;
        self.move_to(at).await?;
        sleep(SETTLE).await;
        self.gate()?;
        let (dx, dy) = direction.detents(amount);
        Ok(self.input.scroll(dx, dy).await?)
    }

    fn gate(&self) -> Result<()> {
        Ok(self.control.check_agent()?)
    }

    async fn move_to(&self, at: [i64; 2]) -> Result<()> {
        let (x, y) = self.mapper().await?.shot_to_screen(at[0], at[1])?;
        self.gate()?;
        Ok(self.input.move_to(x, y).await?)
    }

    pub(crate) async fn frame(&self) -> Result<Arc<Frame>> {
        gui_ssh_capture::latest(&mut self.frames.clone(), FRAME_WAIT).await
    }

    async fn mapper(&self) -> Result<Mapper> {
        let frame = self.frame().await?;
        let screen = self.input.screen().ok_or_else(|| anyhow!("the compositor has not reported the screen area"))?;
        Ok(Mapper::new(frame.size, screen, MAX_SHOT))
    }
}

pub(crate) async fn encode(frame: Arc<Frame>, crop: Option<gui_ssh_geometry::PixelRect>, size: Size) -> Result<Shot> {
    tokio::task::spawn_blocking(move || frame.jpeg(crop, size, SHOT_QUALITY))
        .await
        .context("JPEG encoder task failed")?
        .map(|jpeg| Shot { jpeg, size })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_directions_map_to_signed_detents() {
        assert_eq!(ScrollDirection::Down.detents(3), (0, 3));
        assert_eq!(ScrollDirection::Up.detents(2), (0, -2));
        assert_eq!(ScrollDirection::Left.detents(1), (-1, 0));
        assert_eq!(ScrollDirection::Right.detents(5), (5, 0));
    }
}
