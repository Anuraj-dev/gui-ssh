//! Deterministic simulation of the frame path over a delayed, rate-limited link, in virtual time:
//! the compositor delivers frames at 35 fps, the daemon encodes and sends under the real [`Window`],
//! pacing rule and [`Adapter`], the link serializes bytes and delays them, the Viewer decodes and
//! acks. It compares stop-and-wait with the pipelined window and fixed with adaptive quality; the
//! numbers are in `docs/decisions.md`. The probes in `.scratch/gui-ssh/research/27-probe` measure
//! the real thing.

use std::time::Duration;

use super::adapt::Adapter;
use super::step::{STEPS, Step};
use super::window::Window;

/// What the Target's compositor delivered in the research 27 runs.
const CAPTURE_FPS: u64 = 35;
const MAX_FPS: u64 = 20;
const ENCODE_MS: u64 = 17;
const DECODE_MS: u64 = 10;
/// A 1080p frame at the best step, as measured on a video desktop.
const FULL_BYTES: f64 = 85_000.0;

pub struct Link {
    /// Round trip, split evenly across both directions.
    pub rtt_ms: u64,
    /// Bytes per second from each `(start ms, rate)` on (`None`: unlimited).
    pub rate: Vec<(u64, Option<f64>)>,
}

impl Link {
    fn new(rtt_ms: u64, mbit: Option<f64>) -> Self {
        Self { rtt_ms, rate: vec![(0, mbit.map(|m| m * 1e6 / 8.0))] }
    }

    fn rate_at(&self, ms: u64) -> Option<f64> {
        self.rate.iter().rev().find(|(from, _)| *from <= ms).and_then(|(_, r)| *r)
    }
}

pub struct Outcome {
    pub fps: f64,
    pub kb_per_frame: f64,
    /// Step index of each frame, in send order.
    pub steps: Vec<usize>,
}

/// Runs `secs` of virtual time with `window` in flight; `adapt` turns on the adapter (otherwise
/// every frame is at the best step).
pub fn run(link: &Link, mut window: Window, adapt: bool, secs: u64) -> Outcome {
    let owd = link.rtt_ms / 2;
    let mut adapter = Adapter::default();
    let mut acks: Vec<(u64, u64)> = Vec::new(); // (arrives at daemon ms, seq)
    let mut link_free = 0f64; // ms when the link finishes serializing what it has
    let mut viewer_free = 0u64; // ms when the Viewer finishes decoding what it has
    let mut next_send = 0u64;
    let (mut sent_seq, mut delivered, mut bytes_total) = (0u64, 0u64, 0f64);
    let mut last_sent_capture = 0u64;
    let mut steps = Vec::new();
    for ms in 0..secs * 1000 {
        let latest_captured = ms * CAPTURE_FPS / 1000;
        acks.retain(|&(at, seq)| {
            if at <= ms {
                if let Some(f) = window.ack(seq) {
                    adapter.on_ack(Duration::from_millis(ms), &f);
                }
                delivered += 1;
                false
            } else {
                true
            }
        });
        if latest_captured > last_sent_capture && window.has_room() && ms >= next_send {
            sent_seq += 1;
            last_sent_capture = latest_captured;
            let step: Step = if adapt { adapter.step() } else { STEPS[0].0 };
            let index = STEPS.iter().position(|&(s, _)| s == step).unwrap();
            steps.push(index);
            let bytes = FULL_BYTES * STEPS[index].1;
            let encoded_at = ms + ENCODE_MS;
            window.sent(sent_seq, bytes as usize, step, Duration::from_millis(encoded_at));
            let start = link_free.max(encoded_at as f64);
            link_free = start + link.rate_at(ms).map_or(0.0, |r| bytes / r * 1000.0);
            let arrive = link_free as u64 + owd;
            let drawn = arrive.max(viewer_free) + DECODE_MS;
            viewer_free = drawn;
            acks.push((drawn + owd, sent_seq));
            bytes_total += bytes;
            next_send = ms + 1000 / MAX_FPS;
        }
    }
    Outcome { fps: delivered as f64 / secs as f64, kb_per_frame: bytes_total / sent_seq.max(1) as f64 / 1000.0, steps }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop_and_wait() -> Window {
        Window::with_limits(1, usize::MAX)
    }

    fn row(label: &str, o: &Outcome) -> String {
        format!("{label} {:4.1} fps {:3.0} KB/frame", o.fps, o.kb_per_frame)
    }

    fn compare(rtt_ms: u64, mbit: Option<f64>) -> [Outcome; 3] {
        let link = Link::new(rtt_ms, mbit);
        let out = [run(&link, stop_and_wait(), false, 60), run(&link, Window::default(), false, 60), run(&link, Window::default(), true, 60)];
        println!(
            "rtt {rtt_ms:>3} ms, {:>9}: {} | {} | {}",
            mbit.map_or("unlimited".to_string(), |m| format!("{m} Mbit")),
            row("stop-and-wait", &out[0]),
            row("pipelined", &out[1]),
            row("pipelined+adaptive", &out[2]),
        );
        out
    }

    #[test]
    fn pipelining_keeps_a_far_link_near_the_frame_cap() {
        let [before, after, _] = compare(70, None);
        assert!(before.fps < 11.0 && after.fps > 17.0, "{} {}", before.fps, after.fps);
        let [before, after, _] = compare(120, None);
        assert!(before.fps < 7.0 && after.fps > 17.0, "{} {}", before.fps, after.fps);
        // +150 ms over the 70 ms LAN baseline: the research note's target is >= 10 fps.
        let [before, after, _] = compare(220, None);
        assert!(before.fps < 4.5 && after.fps >= 10.0, "{} {}", before.fps, after.fps);
    }

    #[test]
    fn pipelining_never_beats_the_link_rate() {
        let [_, after, _] = compare(220, Some(10.0));
        // 10 Mbit moves 14.7 full frames per second at most.
        assert!((8.0..=14.8).contains(&after.fps), "{}", after.fps);
    }

    #[test]
    fn a_fast_link_stays_at_full_quality_with_adaptation_on() {
        for (rtt, mbit) in [(20, None), (220, None), (70, Some(50.0))] {
            let [_, fixed, adaptive] = compare(rtt, mbit);
            // A long round trip alone looks like pressure, so the adapter tries once and backs
            // off: a few frames at a lower step, no lasting cost.
            let lowered = adaptive.steps.iter().filter(|&&i| i != 0).count();
            assert!(lowered * 10 <= adaptive.steps.len(), "rtt {rtt}: {lowered} of {} frames lowered", adaptive.steps.len());
            assert!(adaptive.fps >= fixed.fps * 0.95, "rtt {rtt}");
        }
    }

    #[test]
    fn adaptation_meets_the_far_slow_link_targets() {
        // The research note's target at +150 ms and 10 Mbit: >= 8 fps at <= 30 KB per frame.
        let [_, pipelined, adaptive] = compare(220, Some(10.0));
        assert!(adaptive.fps >= 8.0 && adaptive.kb_per_frame <= 30.0, "{} fps {} KB", adaptive.fps, adaptive.kb_per_frame);
        assert!(adaptive.fps > pipelined.fps);
        let [_, _, lan_slow] = compare(70, Some(10.0));
        assert!(lan_slow.fps >= 12.0 && lan_slow.kb_per_frame <= 30.0, "{} fps {} KB", lan_slow.fps, lan_slow.kb_per_frame);
    }

    #[test]
    fn quality_returns_when_the_link_recovers() {
        let mut link = Link::new(100, Some(10.0));
        link.rate.push((30_000, None));
        let o = run(&link, Window::default(), true, 120);
        let low = o.steps.iter().position(|&i| i == 3).expect("dropped");
        assert!(low < 100, "dropped within the first seconds: frame {low}");
        assert_eq!(*o.steps.last().unwrap(), 0, "back at full quality by the end");
    }

    #[test]
    fn a_slow_link_does_not_let_the_window_overshoot_its_budget() {
        // A frame is admitted while under budget, so at most one frame over it is ever in flight.
        let mut w = Window::default();
        let mut peak = 0;
        for seq in 1..=50 {
            if w.has_room() {
                w.sent(seq, 85_000, STEPS[0].0, Duration::ZERO);
            }
            peak = peak.max(w.bytes());
        }
        assert!(peak <= super::super::window::MAX_BYTES + 85_000, "{peak}");
    }
}
