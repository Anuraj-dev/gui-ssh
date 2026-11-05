//! The in-flight window: frames sent to a Viewer and not yet acknowledged.
//!
//! Replaces stop-and-wait (one frame per round trip) so a high-latency link stays busy. The window
//! is bounded by count and by bytes; when it is full the sender sends nothing and the next send
//! takes the newest captured frame, so stale frames are dropped, never queued.
//!
//! Times are offsets from the connection start, which keeps the logic deterministic to test.

use std::collections::VecDeque;
use std::time::Duration;

use super::step::Step;

/// Frames in flight at once. Three covers ~3 round trips of pipelining at 20 fps (a 150 ms RTT
/// then still carries ~13 fps).
pub const MAX_FRAMES: usize = 3;
/// Bytes in flight at once. Three full-quality 1080p frames (~85 KB each) fit; more would sit in
/// TCP buffers as latency on a slow link. A frame is admitted while the bytes already in flight are
/// under this, so the real peak is this plus one frame. Frames shrink on slow links (`adapt`), so
/// the budget bounds queueing there too.
pub const MAX_BYTES: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InFlight {
    pub seq: u64,
    pub bytes: usize,
    /// How it was encoded, for the adapter.
    pub step: Step,
    /// Bytes already in flight when it was sent: what its ack waited behind on a slow link.
    pub ahead: usize,
    pub sent_at: Duration,
}

#[derive(Debug)]
pub struct Window {
    frames: VecDeque<InFlight>,
    bytes: usize,
    max_frames: usize,
    max_bytes: usize,
}

impl Default for Window {
    fn default() -> Self {
        Self::with_limits(MAX_FRAMES, MAX_BYTES)
    }
}

impl Window {
    pub fn with_limits(max_frames: usize, max_bytes: usize) -> Self {
        Self { frames: VecDeque::new(), bytes: 0, max_frames, max_bytes }
    }

    /// Whether another frame may be sent now. The next frame's size is unknown until it is
    /// encoded, so this checks the bytes already in flight.
    pub fn has_room(&self) -> bool {
        self.frames.len() < self.max_frames && self.bytes < self.max_bytes
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn sent(&mut self, seq: u64, bytes: usize, step: Step, sent_at: Duration) {
        self.frames.push_back(InFlight { seq, bytes, step, ahead: self.bytes, sent_at });
        self.bytes += bytes;
    }

    /// The Viewer drew frame `seq`. Returns that frame, or `None` for a `seq` not in flight
    /// (a duplicate, a late ack for a frame already passed, or one never sent).
    ///
    /// The link delivers in order, so earlier frames still in flight were skipped by the
    /// Viewer; they leave the window too rather than hold it shut.
    pub fn ack(&mut self, seq: u64) -> Option<InFlight> {
        let at = self.frames.iter().position(|f| f.seq == seq)?;
        let acked = self.frames[at];
        for f in self.frames.drain(..=at) {
            self.bytes -= f.bytes;
        }
        Some(acked)
    }

    /// Acknowledges the oldest frame, for a Viewer whose ack carries no `seq`.
    pub fn ack_oldest(&mut self) -> Option<InFlight> {
        let seq = self.frames.front()?.seq;
        self.ack(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::super::step::BEST;
    use super::*;

    const T: Duration = Duration::ZERO;

    #[test]
    fn fills_by_count() {
        let mut w = Window::default();
        for seq in 1..=MAX_FRAMES as u64 {
            assert!(w.has_room());
            w.sent(seq, 10_000, BEST, T);
        }
        assert!(!w.has_room());
        assert_eq!(w.len(), MAX_FRAMES);
    }

    #[test]
    fn fills_by_bytes_before_count() {
        let mut w = Window::default();
        w.sent(1, MAX_BYTES, BEST, T);
        assert!(!w.has_room(), "one budget-sized frame closes the window");
        assert_eq!(w.bytes(), MAX_BYTES);
        w.ack(1).unwrap();
        assert!(w.has_room());
        assert_eq!(w.bytes(), 0);
    }

    #[test]
    fn a_frame_is_admitted_while_under_budget_even_if_it_overshoots() {
        let mut w = Window::default();
        w.sent(1, MAX_BYTES - 1, BEST, T);
        assert!(w.has_room());
    }

    #[test]
    fn ack_frees_room_and_returns_the_frame() {
        let mut w = Window::default();
        w.sent(1, 100, BEST, Duration::from_millis(5));
        w.sent(2, 200, BEST, Duration::from_millis(55));
        let a = w.ack(1).unwrap();
        assert_eq!((a.seq, a.bytes, a.sent_at), (1, 100, Duration::from_millis(5)));
        assert_eq!((w.len(), w.bytes()), (1, 200));
    }

    #[test]
    fn unknown_or_repeated_seq_is_ignored() {
        let mut w = Window::default();
        w.sent(5, 100, BEST, T);
        assert_eq!(w.ack(99), None);
        assert!(w.ack(5).is_some());
        assert_eq!(w.ack(5), None);
        assert_eq!((w.len(), w.bytes()), (0, 0));
    }

    #[test]
    fn ack_out_of_order_releases_skipped_frames_and_ignores_the_late_one() {
        let mut w = Window::default();
        for seq in 1..=3 {
            w.sent(seq, 100, BEST, T);
        }
        assert_eq!(w.ack(3).unwrap().seq, 3);
        assert_eq!((w.len(), w.bytes()), (0, 0), "frames 1 and 2 were passed over");
        assert_eq!(w.ack(2), None);
    }

    #[test]
    fn ack_without_seq_takes_the_oldest() {
        let mut w = Window::default();
        w.sent(7, 100, BEST, T);
        w.sent(8, 100, BEST, T);
        assert_eq!(w.ack_oldest().unwrap().seq, 7);
        assert_eq!(w.len(), 1);
        assert_eq!(Window::default().ack_oldest(), None);
    }
}
