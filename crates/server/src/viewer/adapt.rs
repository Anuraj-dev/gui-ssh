//! Picks the quality/scale [`Step`] for one Viewer from how its link is doing.
//!
//! A frame's ack latency is the round trip plus the time to carry the frame's bytes (and any queue
//! ahead of it): `latency = rtt + bytes / rate`. Passively that cannot tell a slow link from a long
//! round trip, so the adapter measures it: when frames are delivered slowly with the window full
//! ("pressure"), it tries the smallest step for a moment and compares. Two steps give two (bytes,
//! latency) points, and the slope is the link rate; if the link was saturated the queue inflates
//! the slope's denominator, so the rate delivered before the trial is a floor for the estimate.
//! A long round trip shows no slope (smaller frames do not help), so the adapter goes back and
//! waits longer before trying again.
//!
//! Frames are then sized so the stream uses about half of that rate at the frame cap: the other
//! half keeps the Agent's MCP calls, which share the ssh tunnel, from queueing behind frames.
//! A step below the best is re-checked now and then the same way (a trial at the best step), so a
//! recovered link gets its quality back; trials that change nothing back off exponentially.

use std::collections::VecDeque;
use std::time::Duration;

use super::step::{STEPS, Step};
use super::window::InFlight;

/// Frames per second the stream is sized for.
const TARGET_FPS: f64 = 20.0;
/// Fraction of the link rate the stream may use.
const STREAM_SHARE: f64 = 0.5;
/// Going to a better step needs it to fit this fraction of the budget.
const UP_MARGIN: f64 = 0.8;
/// Below this delivered rate, with the window full, the stream is under pressure.
const PRESSURE_FPS: f64 = 16.0;
/// "Window full" means a frame's load is at least this many of its own sizes.
const CROWDED: f64 = 1.8;
/// Acks per step before judging it, after skipping those still carrying the previous step.
const SAMPLES: usize = 8;
const SKIP: usize = 3;
/// Latency differences below this are noise: the link is fast.
const MIN_DELTA: f64 = 0.008;
/// A trial that gets no samples within this long is abandoned.
const TRIAL_TIMEOUT: Duration = Duration::from_secs(4);
const PRESSURE_HOLD: Duration = Duration::from_secs(30);
const RECHECK_EVERY: Duration = Duration::from_secs(20);
const MAX_BACKOFF: u32 = 8;
/// Smoothing for the observed full-quality frame size.
const SIZE_ALPHA: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Pressure,
    Recheck,
}

/// What one step looked like over its samples.
#[derive(Clone, Copy, Debug)]
struct Stats {
    latency: f64,
    /// Mean frame size.
    bytes: f64,
    /// Bytes per second delivered over the last couple of seconds.
    delivered: f64,
}

#[derive(Debug)]
struct Trial {
    why: Why,
    from: usize,
    before: Stats,
    started: Duration,
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    latency: f64,
    load: f64,
    own: f64,
}

#[derive(Debug)]
struct Backoff {
    factor: u32,
    next: Duration,
}

impl Backoff {
    fn new(first: Duration) -> Self {
        Self { factor: 1, next: first }
    }

    fn failed(&mut self, now: Duration, every: Duration) {
        self.factor = (self.factor * 2).min(MAX_BACKOFF);
        self.next = now + every * self.factor;
    }

    fn worked(&mut self, now: Duration, every: Duration) {
        self.factor = 1;
        self.next = now + every;
    }
}

#[derive(Debug)]
pub struct Adapter {
    index: usize,
    /// Samples at the current step, newest last.
    samples: Vec<Sample>,
    skip: usize,
    trial: Option<Trial>,
    /// Observed frame size, normalized to the best step.
    full_bytes: Option<f64>,
    acked: VecDeque<(Duration, usize)>,
    first_ack: Option<Duration>,
    pressure: Backoff,
    recheck: Backoff,
}

impl Default for Adapter {
    fn default() -> Self {
        Self {
            index: 0,
            samples: Vec::new(),
            skip: 0,
            trial: None,
            full_bytes: None,
            acked: VecDeque::new(),
            first_ack: None,
            pressure: Backoff::new(Duration::ZERO),
            recheck: Backoff::new(RECHECK_EVERY),
        }
    }
}

fn mean(values: impl Iterator<Item = f64> + Clone) -> f64 {
    values.clone().sum::<f64>() / values.count().max(1) as f64
}

impl Adapter {
    pub fn step(&self) -> Step {
        STEPS[self.index].0
    }

    /// The Viewer acked frame `f` at `now`.
    pub fn on_ack(&mut self, now: Duration, f: &InFlight) {
        self.note_delivery(now, f.bytes);
        if let Some(i) = STEPS.iter().position(|&(s, _)| s == f.step) {
            let full = f.bytes as f64 / STEPS[i].1;
            self.full_bytes = Some(self.full_bytes.map_or(full, |old| old + SIZE_ALPHA * (full - old)));
        }
        if f.step != self.step() {
            return; // still draining the previous step
        }
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        self.samples.push(Sample {
            latency: now.saturating_sub(f.sent_at).as_secs_f64(),
            load: (f.ahead + f.bytes) as f64,
            own: f.bytes as f64,
        });
        if self.samples.len() > 2 * SAMPLES {
            self.samples.remove(0);
        }
        if let Some(trial) = &self.trial {
            if self.samples.len() >= SAMPLES {
                self.finish_trial(now);
            } else if now.saturating_sub(trial.started) > TRIAL_TIMEOUT {
                self.abandon_trial(now);
            }
        } else if self.samples.len() >= SAMPLES {
            self.maybe_start_trial(now);
        }
    }

    fn note_delivery(&mut self, now: Duration, bytes: usize) {
        self.first_ack.get_or_insert(now);
        self.acked.push_back((now, bytes));
        while self.acked.front().is_some_and(|&(t, _)| now.saturating_sub(t) > Duration::from_secs(2)) {
            self.acked.pop_front();
        }
    }

    /// (frames, bytes) delivered per second over the last two seconds, once there are two seconds
    /// of data. The oldest ack only marks the start of the span.
    fn delivered(&self, now: Duration) -> Option<(f64, f64)> {
        let warm = self.first_ack.is_some_and(|t| now.saturating_sub(t) >= Duration::from_secs(2));
        let span = now.saturating_sub(self.acked.front()?.0).as_secs_f64();
        if !warm || span <= 0.0 {
            return None;
        }
        let bytes: usize = self.acked.iter().skip(1).map(|&(_, b)| b).sum();
        Some(((self.acked.len() - 1) as f64 / span, bytes as f64 / span))
    }

    fn stats(&self, now: Duration) -> Stats {
        let mut latencies: Vec<f64> = self.samples.iter().map(|s| s.latency).collect();
        latencies.sort_by(f64::total_cmp);
        Stats {
            latency: latencies[latencies.len() / 2],
            bytes: mean(self.samples.iter().map(|s| s.own)),
            delivered: self.delivered(now).map_or(0.0, |(_, bytes)| bytes),
        }
    }

    fn crowded(&self) -> bool {
        mean(self.samples.iter().map(|s| s.load)) >= CROWDED * mean(self.samples.iter().map(|s| s.own))
    }

    fn maybe_start_trial(&mut self, now: Duration) {
        let last = STEPS.len() - 1;
        let pressured = self.index < last && self.crowded() && self.delivered(now).is_some_and(|(fps, _)| fps < PRESSURE_FPS);
        let (why, to) = if pressured && now >= self.pressure.next {
            (Why::Pressure, last)
        } else if self.index > 0 && now >= self.recheck.next {
            (Why::Recheck, 0)
        } else {
            return;
        };
        self.trial = Some(Trial { why, from: self.index, before: self.stats(now), started: now });
        self.set_index(to);
    }

    fn finish_trial(&mut self, now: Duration) {
        let Some(trial) = self.trial.take() else { return };
        let during = self.stats(now);
        let (lo, hi) = if during.bytes < trial.before.bytes { (during, trial.before) } else { (trial.before, during) };
        let rate = if hi.latency - lo.latency > MIN_DELTA && hi.bytes > lo.bytes {
            ((hi.bytes - lo.bytes) / (hi.latency - lo.latency)).max(trial.before.delivered)
        } else {
            f64::INFINITY
        };
        let budget = STREAM_SHARE * rate / TARGET_FPS;
        let target = (0..STEPS.len())
            .find(|&i| self.estimate(i) <= if i < trial.from { budget * UP_MARGIN } else { budget })
            .unwrap_or(STEPS.len() - 1);
        let unchanged = target == trial.from;
        let (backoff, every) = match trial.why {
            Why::Pressure => (&mut self.pressure, PRESSURE_HOLD),
            Why::Recheck => (&mut self.recheck, RECHECK_EVERY),
        };
        if unchanged {
            backoff.failed(now, every);
        } else {
            backoff.worked(now, every);
            self.recheck.next = self.recheck.next.max(now + RECHECK_EVERY);
        }
        if target != self.index {
            self.set_index(target);
        }
    }

    fn abandon_trial(&mut self, now: Duration) {
        let Some(trial) = self.trial.take() else { return };
        match trial.why {
            Why::Pressure => self.pressure.failed(now, PRESSURE_HOLD),
            Why::Recheck => self.recheck.failed(now, RECHECK_EVERY),
        }
        self.set_index(trial.from);
    }

    /// Frame size this step would produce at the current content.
    fn estimate(&self, index: usize) -> f64 {
        self.full_bytes.unwrap_or(0.0) * STEPS[index].1
    }

    fn set_index(&mut self, index: usize) {
        self.index = index;
        self.samples.clear();
        self.skip = SKIP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: f64 = 85_000.0;

    /// A link with a round trip of `rtt` seconds and `rate` bytes/s, frames kept two deep (so each
    /// waits behind two others), sent as fast as the link and the 57 ms pacing allow.
    fn drive(a: &mut Adapter, from: Duration, until: Duration, rtt: f64, rate: f64) -> Vec<usize> {
        let mut changes = Vec::new();
        let mut t = from;
        let mut last = a.index;
        while t < until {
            let step = a.step();
            let bytes = FULL * STEPS[a.index].1;
            let latency = rtt + 3.0 * bytes / rate;
            let f = InFlight { seq: 0, bytes: bytes as usize, step, ahead: (2.0 * bytes) as usize, sent_at: t.saturating_sub(Duration::from_secs_f64(latency)) };
            a.on_ack(t, &f);
            if a.index != last {
                changes.push(a.index);
                last = a.index;
            }
            t += Duration::from_secs_f64((bytes / rate).max(0.057));
        }
        changes
    }

    const fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn a_fast_link_never_changes() {
        let mut a = Adapter::default();
        let changes = drive(&mut a, s(0), s(300), 0.07, 10e6);
        assert!(changes.is_empty(), "{changes:?}");
    }

    #[test]
    fn a_slow_link_drops_to_the_smallest_step_within_seconds() {
        let mut a = Adapter::default();
        drive(&mut a, s(0), s(8), 0.22, 1.25e6);
        assert_eq!(a.index, 3);
    }

    #[test]
    fn a_long_round_trip_alone_does_not_cost_quality_and_the_retries_back_off() {
        let mut a = Adapter::default();
        // Delivery is slow (RTT-bound), but frame size does not change the latency.
        let changes = drive_rtt_bound(&mut a, s(0), s(600));
        assert!(changes.iter().filter(|&&i| i == 3).count() <= 5, "{changes:?}");
        assert_eq!(a.index, 0);
    }

    /// Latency independent of frame size, delivery under 15 fps.
    fn drive_rtt_bound(a: &mut Adapter, from: Duration, until: Duration) -> Vec<usize> {
        let mut changes = Vec::new();
        let mut t = from;
        let mut last = a.index;
        while t < until {
            let step = a.step();
            let bytes = FULL * STEPS[a.index].1;
            let f = InFlight { seq: 0, bytes: bytes as usize, step, ahead: (2.0 * bytes) as usize, sent_at: t.saturating_sub(Duration::from_millis(300)) };
            a.on_ack(t, &f);
            if a.index != last {
                changes.push(a.index);
                last = a.index;
            }
            t += Duration::from_millis(83); // 12 fps
        }
        changes
    }

    #[test]
    fn steps_back_up_when_the_link_recovers() {
        let mut a = Adapter::default();
        drive(&mut a, s(0), s(10), 0.1, 1.25e6);
        assert_eq!(a.index, 3);
        drive(&mut a, s(10), s(200), 0.1, 40e6);
        assert_eq!(a.index, 0);
    }

    #[test]
    fn a_steady_slow_link_stays_low_and_rechecks_back_off() {
        let mut a = Adapter::default();
        let changes = drive(&mut a, s(0), s(600), 0.1, 1.25e6);
        let probes = changes.iter().filter(|&&i| i == 0).count();
        assert!(probes <= 6, "{changes:?}");
        assert_eq!(a.index, 3);
    }

    #[test]
    fn a_static_desktop_is_left_alone() {
        // Few frames, none crowded: no pressure, no trial.
        let mut a = Adapter::default();
        let mut t = s(0);
        while t < s(120) {
            let f = InFlight { seq: 0, bytes: 85_000, step: a.step(), ahead: 0, sent_at: t.saturating_sub(Duration::from_millis(300)) };
            a.on_ack(t, &f);
            t += Duration::from_millis(500);
        }
        assert_eq!(a.index, 0);
    }
}
