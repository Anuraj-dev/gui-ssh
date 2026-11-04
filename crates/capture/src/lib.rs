//! Screen frames from one PipeWire node, published as the latest [`Frame`].
//!
//! PipeWire objects are not `Send`, so the stream lives on its own thread with its own
//! main loop; frames cross to async code through a `tokio::sync::watch` channel.

mod encode;
mod stream;

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use gui_ssh_geometry::Size;
use tokio::sync::{oneshot, watch};

pub use encode::{encode_jpeg, scale};

/// Byte order of each 4-byte pixel. The fourth byte is padding or alpha and is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelOrder {
    Bgrx,
    Rgbx,
}

/// One captured frame, tightly packed (`width * 4` bytes per row), physical pixels.
#[derive(Clone, Debug)]
pub struct Frame {
    pub size: Size,
    pub order: PixelOrder,
    pub pixels: Vec<u8>,
    /// Increments for every frame the compositor sends.
    pub seq: u64,
}

pub type Frames = watch::Receiver<Option<Arc<Frame>>>;

/// A running capture. Dropping it stops the PipeWire thread.
pub struct Capture {
    frames: Frames,
    quit: pipewire::channel::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// Connects to `node_id` through the portal's PipeWire remote `fd`.
    pub async fn start(fd: OwnedFd, node_id: u32) -> Result<Self> {
        let (frame_tx, frames) = watch::channel(None);
        let (ready_tx, ready_rx) = oneshot::channel();
        let (quit, quit_rx) = pipewire::channel::channel();
        let thread = std::thread::Builder::new()
            .name("pipewire-capture".into())
            .spawn(move || stream::run(fd, node_id, frame_tx, ready_tx, quit_rx))
            .context("spawn capture thread")?;
        ready_rx.await.map_err(|_| anyhow!("capture thread exited during setup"))??;
        Ok(Self { frames, quit, thread: Some(thread) })
    }

    pub fn frames(&self) -> Frames {
        self.frames.clone()
    }

    /// Latest frame, waiting up to `timeout` for the first one.
    pub async fn latest(&self, timeout: Duration) -> Result<Arc<Frame>> {
        latest(&mut self.frames(), timeout).await
    }
}

/// Latest frame from `frames`, waiting up to `timeout` for the first one.
pub async fn latest(frames: &mut Frames, timeout: Duration) -> Result<Arc<Frame>> {
    let waited = tokio::time::timeout(timeout, frames.wait_for(Option::is_some)).await;
    match waited {
        Ok(Ok(frame)) => Ok(frame.clone().expect("wait_for guarantees Some")),
        Ok(Err(_)) => Err(anyhow!("capture stopped")),
        Err(_) => Err(anyhow!("no screen frame within {timeout:?}")),
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.quit.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
