//! `gui-ssh snapshot`: the capture spike — one portal session, one frame, one JPEG.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use gui_ssh_capture::Capture;
use gui_ssh_portal::Portal;

pub async fn run(out: &Path) -> Result<()> {
    let started = Instant::now();
    let (portal, granted) = Portal::open().await?;
    println!(
        "portal session started in {:?}: node {}, stream size {:?}",
        started.elapsed(),
        granted.node_id,
        granted.stream_size
    );
    let capture = Capture::start(granted.pipewire_fd, granted.node_id).await?;
    let frame = capture.latest(Duration::from_secs(10)).await?;
    let jpeg = frame.jpeg(None, frame.size, 90)?;
    std::fs::write(out, &jpeg).with_context(|| format!("write {}", out.display()))?;
    println!(
        "frame {} {}x{} {:?} -> {} ({} bytes) in {:?}",
        frame.seq,
        frame.size.width,
        frame.size.height,
        frame.order,
        out.display(),
        jpeg.len(),
        started.elapsed()
    );
    drop(capture);
    portal.close().await
}
