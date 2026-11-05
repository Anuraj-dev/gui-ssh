//! One portal session shared by every consumer: frames, input, and takeover state.

use std::time::{Duration, Instant};

use anyhow::Result;
use gui_ssh_agent::Desktop;
use gui_ssh_capture::{Capture, Frames};
use gui_ssh_clipboard::Clipboard;
use gui_ssh_control::Control;
use gui_ssh_input::Input;
use gui_ssh_portal::Portal;

const INPUT_READY: Duration = Duration::from_secs(10);

pub struct Session {
    portal: Portal,
    capture: Capture,
    pub input: Input,
    pub control: Control,
    /// `None` when the portal did not grant the clipboard.
    pub clipboard: Option<Clipboard>,
}

impl Session {
    pub async fn open() -> Result<Self> {
        let started = Instant::now();
        let (portal, granted) = Portal::open().await?;
        let capture = Capture::start(granted.pipewire_fd, granted.node_id).await?;
        let input = Input::connect(granted.eis_fd, INPUT_READY).await?;
        tracing::info!(elapsed = ?started.elapsed(), screen = ?input.screen(), "session ready");
        Ok(Self { portal, capture, input, control: Control::new(), clipboard: granted.clipboard })
    }

    pub fn frames(&self) -> Frames {
        self.capture.frames()
    }

    pub fn desktop(&self) -> Desktop {
        Desktop::new(self.frames(), self.input.clone(), self.control.clone()).with_clipboard(self.clipboard.clone())
    }

    /// Releases anything still held, stops capture, and closes the portal session.
    pub async fn close(self) -> Result<()> {
        let _ = self.input.release_all().await;
        drop(self.capture);
        self.portal.close().await
    }
}
