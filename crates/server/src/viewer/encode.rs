//! JPEG encoding of the Viewer stream, shared between Viewers: one encode per captured frame and
//! [`Step`], however many Viewers ask for it. (MCP screenshots are separate and unaffected.)

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use gui_ssh_capture::Frame;
use tokio::sync::OnceCell;

use super::step::Step;

/// Recent (frame, step) results kept. Viewers lag each other by a frame or two.
const KEEP: usize = 8;

type Slot = Arc<OnceCell<Bytes>>;

#[derive(Clone, Default)]
pub struct Encoder {
    recent: Arc<Mutex<VecDeque<(u64, Step, Slot)>>>,
}

impl Encoder {
    /// `frame` as a JPEG at `step`. Concurrent callers for the same frame and step wait for one
    /// encode (on the blocking pool) and share its bytes.
    pub async fn jpeg(&self, frame: Arc<Frame>, step: Step) -> anyhow::Result<Bytes> {
        let slot = self.slot(frame.seq, step);
        let bytes = slot
            .get_or_try_init(|| async move {
                let size = step.size(frame.size);
                let jpeg = tokio::task::spawn_blocking(move || frame.jpeg(None, size, step.quality)).await??;
                anyhow::Ok(Bytes::from(jpeg))
            })
            .await?;
        Ok(bytes.clone())
    }

    fn slot(&self, seq: u64, step: Step) -> Slot {
        let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, slot)) = recent.iter().find(|(s, st, _)| *s == seq && *st == step) {
            return slot.clone();
        }
        let slot = Slot::default();
        recent.push_back((seq, step, slot.clone()));
        if recent.len() > KEEP {
            recent.pop_front();
        }
        slot
    }
}

#[cfg(test)]
mod tests {
    use gui_ssh_capture::PixelOrder;
    use gui_ssh_geometry::Size;

    use super::*;

    fn frame(seq: u64) -> Arc<Frame> {
        let pixels = (0..64 * 32).flat_map(|i| [(i % 251) as u8, (i % 7) as u8, 9, 0]).collect();
        Arc::new(Frame { size: Size::new(64, 32), order: PixelOrder::Bgrx, pixels, seq })
    }

    const FULL: Step = Step { quality: 75, scale: 100 };
    const SMALL: Step = Step { quality: 50, scale: 50 };

    #[tokio::test]
    async fn viewers_at_the_same_step_share_one_encode() {
        let enc = Encoder::default();
        let f = frame(1);
        let (a, b) = tokio::join!(enc.jpeg(f.clone(), FULL), enc.jpeg(f.clone(), FULL));
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_eq!(a.as_ptr(), b.as_ptr(), "same allocation, so one encode");
        let later = enc.jpeg(f, FULL).await.unwrap();
        assert_eq!(a.as_ptr(), later.as_ptr());
    }

    #[tokio::test]
    async fn different_steps_and_frames_encode_separately_at_the_right_size() {
        let enc = Encoder::default();
        let full = enc.jpeg(frame(1), FULL).await.unwrap();
        let small = enc.jpeg(frame(1), SMALL).await.unwrap();
        let next = enc.jpeg(frame(2), FULL).await.unwrap();
        assert_ne!(full.as_ptr(), small.as_ptr());
        assert_ne!(full.as_ptr(), next.as_ptr());
        assert!(small.len() < full.len());
        let sof = |j: &[u8]| {
            let i = j.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
            (u16::from_be_bytes([j[i + 7], j[i + 8]]), u16::from_be_bytes([j[i + 5], j[i + 6]]))
        };
        assert_eq!(sof(&small), (32, 16));
        assert_eq!(sof(&full), (64, 32));
    }
}
