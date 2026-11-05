//! Deterministic simulation of the frame path over a delayed, rate-limited link, in virtual time:
//! the compositor delivers frames at 30 fps, the daemon encodes and sends under the real [`Window`]
//! and pacing rule, the link serializes bytes and delays them, the Viewer decodes and acks.
//! It exists to compare stop-and-wait (window of one) with the pipelined window, and is the check
//! behind the numbers in `docs/decisions.md`; the probes in `.scratch/.../27-probe` measure the
//! real thing.

use std::time::Duration;

use super::window::Window;

const CAPTURE_FPS: u64 = 30;
const MAX_FPS: u64 = 20;
const ENCODE_MS: u64 = 17;
const DECODE_MS: u64 = 10;
const FRAME_BYTES: usize = 85_000;

pub struct Link {
    /// Round trip, split evenly across both directions.
    pub rtt_ms: u64,
    /// Bytes per millisecond (`None`: unlimited).
    pub bytes_per_ms: Option<f64>,
}

pub struct Outcome {
    pub fps: f64,
    pub kb_per_frame: f64,
}

/// Runs `secs` of virtual time. `window` is the in-flight limit under test.
pub fn run(link: &Link, mut window: Window, secs: u64, frame_bytes: impl Fn(u64) -> usize) -> Outcome {
    let owd = link.rtt_ms / 2;
    let mut acks: Vec<(u64, u64)> = Vec::new(); // (arrives at daemon ms, seq)
    let mut link_free = 0f64; // ms when the link finishes serializing what it has
    let mut viewer_free = 0u64; // ms when the Viewer finishes decoding what it has
    let mut next_send = 0u64;
    let (mut sent_seq, mut delivered, mut bytes_total) = (0u64, 0u64, 0usize);
    let mut latest_captured = 0u64;
    let mut last_sent_capture = 0u64;
    for ms in 0..secs * 1000 {
        latest_captured = (ms * CAPTURE_FPS / 1000).max(latest_captured);
        acks.retain(|&(at, seq)| {
            if at <= ms {
                window.ack(seq);
                delivered += 1;
                false
            } else {
                true
            }
        });
        if latest_captured > last_sent_capture && window.has_room() && ms >= next_send {
            sent_seq += 1;
            last_sent_capture = latest_captured;
            let bytes = frame_bytes(sent_seq);
            let encoded_at = ms + ENCODE_MS;
            window.sent(sent_seq, bytes, Duration::from_millis(encoded_at));
            let start = link_free.max(encoded_at as f64);
            link_free = start + link.bytes_per_ms.map_or(0.0, |r| bytes as f64 / r);
            let arrive = link_free as u64 + owd;
            let drawn = arrive.max(viewer_free) + DECODE_MS;
            viewer_free = drawn;
            acks.push((drawn + owd, sent_seq));
            bytes_total += bytes;
            next_send = ms + 1000 / MAX_FPS;
        }
    }
    Outcome { fps: delivered as f64 / secs as f64, kb_per_frame: bytes_total as f64 / sent_seq.max(1) as f64 / 1000.0 }
}

fn mbit(m: f64) -> Option<f64> {
    Some(m * 1e6 / 8.0 / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compare(rtt_ms: u64, mbit_s: Option<f64>) -> (Outcome, Outcome) {
        let link = Link { rtt_ms, bytes_per_ms: mbit_s.and_then(mbit) };
        let stop_and_wait = run(&link, Window::with_limits(1, usize::MAX), 30, |_| FRAME_BYTES);
        let pipelined = run(&link, Window::default(), 30, |_| FRAME_BYTES);
        println!(
            "rtt {rtt_ms:>3} ms, {:>9}: stop-and-wait {:4.1} fps, pipelined {:4.1} fps, {:.0} KB/frame",
            mbit_s.map_or("unlimited".to_string(), |m| format!("{m} Mbit")),
            stop_and_wait.fps,
            pipelined.fps,
            pipelined.kb_per_frame
        );
        (stop_and_wait, pipelined)
    }

    #[test]
    fn pipelining_keeps_a_far_link_near_the_frame_cap() {
        let (before, after) = compare(70, None);
        assert!(before.fps < 11.0 && after.fps > 17.0, "{} {}", before.fps, after.fps);
        let (before, after) = compare(120, None);
        assert!(before.fps < 7.0 && after.fps > 17.0, "{} {}", before.fps, after.fps);
        // +150 ms over the 70 ms LAN baseline: the research note's target is >= 10 fps.
        let (before, after) = compare(220, None);
        assert!(before.fps < 4.5 && after.fps >= 10.0, "{} {}", before.fps, after.fps);
    }

    #[test]
    fn pipelining_never_beats_the_link_rate() {
        let (_, after) = compare(220, Some(10.0));
        // 10 Mbit moves 14.7 full frames per second at most.
        assert!(after.fps <= 14.8, "{}", after.fps);
        assert!(after.fps >= 8.0, "{}", after.fps);
    }

    #[test]
    fn a_slow_link_does_not_let_the_window_overshoot_its_budget() {
        // A frame is admitted while under budget, so at most one frame over it is ever in flight.
        let mut w = Window::default();
        let mut peak = 0;
        for seq in 1..=50 {
            if w.has_room() {
                w.sent(seq, FRAME_BYTES, Duration::ZERO);
            }
            peak = peak.max(w.bytes());
        }
        assert!(peak <= super::super::window::MAX_BYTES + FRAME_BYTES, "{peak}");
    }
}
