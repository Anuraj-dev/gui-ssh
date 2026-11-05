//! The `wait` tool: pause, optionally until the screen changes and settles, then screenshot.
//!
//! Observation only. Runs on the shared frame watch (no second capture) and wakes only on a
//! new frame or a timer, never by polling.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use gui_ssh_capture::{Frame, Frames, latest};
use gui_ssh_geometry::{MAX_SHOT, Mapper, PixelRect, ScreenRect, fit_within};
use tokio::time::{Instant, sleep_until};

use crate::actions::{Desktop, FRAME_WAIT, Shot, encode};
use crate::change::Thumb;

pub const DEFAULT_WAIT: Duration = Duration::from_secs(2);
pub const MAX_WAIT: Duration = Duration::from_secs(10);
/// How long the screen must stay quiet after a change before it counts as settled, so the
/// returned screenshot is not mid-animation.
const SETTLE_QUIET: Duration = Duration::from_millis(150);
/// After an action: stop waiting for a reaction after this long...
const ACTION_GIVE_UP: Duration = Duration::from_millis(150);
/// ...and treat the screen as settled after this much quiet (shorter than `wait`'s, because the
/// Agent pays this on every action; a few frames at 30-60 Hz).
const ACTION_QUIET: Duration = Duration::from_millis(80);
/// ...and never wait longer than this for the screen to settle.
const ACTION_CAP: Duration = Duration::from_millis(1500);

/// What a wait observed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The screen changed this long after the call started (the first meaningful change).
    Changed(Duration),
    /// No meaningful change for the whole wait.
    Unchanged(Duration),
    /// A plain sleep (`until_change` off).
    Slept(Duration),
}

impl Outcome {
    pub fn describe(self) -> String {
        match self {
            Self::Changed(t) => format!("changed after {:.2} s", t.as_secs_f64()),
            Self::Unchanged(t) => format!("no change in {:.1} s", t.as_secs_f64()),
            Self::Slept(t) => format!("waited {:.1} s", t.as_secs_f64()),
        }
    }
}

/// Parameters of one wait, already clamped to `0..=MAX_WAIT`.
#[derive(Clone, Copy, Debug)]
pub struct WaitSpec {
    pub duration: Duration,
    pub until_change: bool,
    /// `[x0, y0, x1, y1]` in screenshot pixels; the whole screen if `None`.
    pub region: Option<[i64; 4]>,
    /// Stop with [`Outcome::Unchanged`] if nothing has changed by then (at most `duration`).
    /// Once a change is seen the wait runs on to settle, up to `duration`.
    pub give_up: Duration,
    /// How long the screen must stay quiet after a change to count as settled.
    pub quiet: Duration,
}

impl WaitSpec {
    /// Applies the tool defaults and rejects values that are not a sane number of seconds.
    pub fn new(seconds: Option<f64>, until_change: Option<bool>, region: Option<[i64; 4]>) -> Result<Self> {
        let seconds = seconds.unwrap_or(DEFAULT_WAIT.as_secs_f64());
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(anyhow!("duration must be a number of seconds from 0 to {}", MAX_WAIT.as_secs()));
        }
        let duration = Duration::from_secs_f64(seconds).min(MAX_WAIT);
        Ok(Self { duration, until_change: until_change.unwrap_or(true), region, give_up: duration, quiet: SETTLE_QUIET })
    }

    /// The short look after an Agent action: report "no change" if nothing moves within
    /// [`ACTION_GIVE_UP`], otherwise return once the screen settles, at most [`ACTION_CAP`] in.
    pub fn after_action() -> Self {
        Self { duration: ACTION_CAP, until_change: true, region: None, give_up: ACTION_GIVE_UP, quiet: ACTION_QUIET }
    }
}

impl Desktop {
    /// Waits per `spec`, then screenshots the whole screen as it is at the end.
    pub async fn wait(&self, spec: WaitSpec) -> Result<(Shot, Outcome)> {
        let (frame, outcome) = wait_frames(&mut self.frames.clone(), spec).await?;
        let size = fit_within(frame.size, MAX_SHOT);
        Ok((encode(frame, None, size).await?, outcome))
    }
}

/// The wait itself, over a frame watch; returns the last frame seen and the outcome.
pub(crate) async fn wait_frames(frames: &mut Frames, spec: WaitSpec) -> Result<(Arc<Frame>, Outcome)> {
    let base = latest(frames, FRAME_WAIT).await?;
    watch_change(frames, base, spec).await
}

/// Like [`wait_frames`] but judges change against `base`, which may predate the call (a frame
/// from before an action). Frames that arrived since `base` are taken into account first.
pub(crate) async fn watch_change(frames: &mut Frames, base: Arc<Frame>, spec: WaitSpec) -> Result<(Arc<Frame>, Outcome)> {
    let start = Instant::now();
    let deadline = start + spec.duration;
    if !spec.until_change {
        sleep_until(deadline).await;
        let end = latest(frames, FRAME_WAIT).await?;
        return Ok((end, Outcome::Slept(spec.duration)));
    }
    let give_up = start + spec.give_up.min(spec.duration);
    let crop = spec.region.map(|r| region_to_crop(&base, r)).transpose()?;
    let baseline = Thumb::of(&base, crop);
    let (mut last, mut last_thumb) = (base, baseline.clone());
    let mut changed_at: Option<Instant> = None;
    let mut quiet_since = start;
    let mut pending = frames.borrow_and_update().clone();
    loop {
        if let Some(frame) = pending.take()
            && frame.seq != last.seq
        {
            let thumb = Thumb::of(&frame, crop.filter(|_| frame.size == last.size));
            let now = Instant::now();
            match changed_at {
                None if thumb.changed_from(&baseline) => {
                    changed_at = Some(now);
                    quiet_since = now;
                }
                Some(_) if thumb.active_since(&last_thumb) => quiet_since = now,
                _ => {}
            }
            (last, last_thumb) = (frame, thumb);
        }
        // Once changed, return when the screen has been quiet long enough; else give up or hit the deadline.
        let wake = changed_at.map_or(give_up, |_| (quiet_since + spec.quiet).min(deadline));
        tokio::select! {
            () = sleep_until(wake) => break,
            res = frames.changed() => {
                res.map_err(|_| anyhow!("capture stopped"))?;
                pending = frames.borrow_and_update().clone();
            }
        }
    }
    let outcome = match changed_at {
        Some(at) => Outcome::Changed(at - start),
        None => Outcome::Unchanged(spec.give_up.min(spec.duration)),
    };
    Ok((last, outcome))
}

/// Shot-space region -> frame-space crop (the screen rect is irrelevant for this mapping).
fn region_to_crop(frame: &Frame, region: [i64; 4]) -> Result<PixelRect> {
    let any_screen = ScreenRect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
    Ok(Mapper::new(frame.size, any_screen, MAX_SHOT).shot_region_to_frame(region)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gui_ssh_capture::PixelOrder;
    use gui_ssh_geometry::Size;
    use tokio::sync::watch;

    const W: u32 = 1920;
    const H: u32 = 1080;

    fn frame(seq: u64, gray: u8, rect: Option<(u32, u32, u32, u32, u8)>) -> Arc<Frame> {
        let mut pixels = [gray, gray, gray, 0].repeat((W * H) as usize);
        if let Some((x, y, w, h, v)) = rect {
            for row in y..y + h {
                for col in x..x + w {
                    let i = ((row * W + col) * 4) as usize;
                    pixels[i..i + 3].fill(v);
                }
            }
        }
        Arc::new(Frame { size: Size::new(W, H), order: PixelOrder::Bgrx, pixels, seq })
    }

    fn spec(secs: f64, region: Option<[i64; 4]>) -> WaitSpec {
        WaitSpec::new(Some(secs), Some(true), region).unwrap()
    }

    /// Sends `frames` at the given offsets (ms from now) from a background task.
    fn feed(tx: watch::Sender<Option<Arc<Frame>>>, schedule: Vec<(u64, Arc<Frame>)>) {
        tokio::spawn(async move {
            let start = Instant::now();
            for (ms, f) in schedule {
                sleep_until(start + Duration::from_millis(ms)).await;
                tx.send_replace(Some(f));
            }
            std::future::pending::<()>().await; // keep the sender alive
        });
    }

    #[tokio::test(start_paused = true)]
    async fn returns_after_change_and_settle() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        let window = Some((50, 50, 400, 250, 30));
        // Change at 400 ms, still moving at 500 ms, quiet afterwards.
        feed(tx, vec![(400, frame(2, 255, window)), (500, frame(3, 255, Some((50, 50, 400, 250, 60))))]);
        let t0 = Instant::now();
        let (last, outcome) = wait_frames(&mut rx, spec(5.0, None)).await.unwrap();
        assert_eq!(outcome, Outcome::Changed(Duration::from_millis(400)));
        assert_eq!(last.seq, 3, "returned the settled frame, not the first changed one");
        assert_eq!(t0.elapsed(), Duration::from_millis(500) + SETTLE_QUIET);
    }

    #[tokio::test(start_paused = true)]
    async fn reports_no_change_at_the_deadline() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        // Cursor blink every 530 ms never counts.
        let blink = |n: u64| frame(n, 255, n.is_multiple_of(2).then_some((300, 200, 2, 20, 0)));
        feed(tx, (1..=8).map(|n| (n * 530, blink(n))).collect());
        let t0 = Instant::now();
        let (_, outcome) = wait_frames(&mut rx, spec(3.0, None)).await.unwrap();
        assert_eq!(outcome, Outcome::Unchanged(Duration::from_secs(3)));
        assert_eq!(t0.elapsed(), Duration::from_secs(3));
    }

    #[tokio::test(start_paused = true)]
    async fn change_near_the_deadline_returns_at_the_deadline() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        feed(tx, vec![(1900, frame(2, 255, Some((0, 0, 300, 300, 0))))]);
        let t0 = Instant::now();
        let (_, outcome) = wait_frames(&mut rx, spec(2.0, None)).await.unwrap();
        assert_eq!(outcome, Outcome::Changed(Duration::from_millis(1900)));
        assert_eq!(t0.elapsed(), Duration::from_secs(2), "settle is bounded by the deadline");
    }

    #[tokio::test(start_paused = true)]
    async fn only_changes_inside_the_region_count() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        // Big change at the bottom right; the watched region is the top-left shot corner.
        feed(tx, vec![(300, frame(2, 255, Some((400, 250, 200, 140, 0))))]);
        let (_, outcome) = wait_frames(&mut rx, spec(1.0, Some([0, 0, 200, 150]))).await.unwrap();
        assert_eq!(outcome, Outcome::Unchanged(Duration::from_secs(1)));
    }

    #[tokio::test(start_paused = true)]
    async fn plain_sleep_ignores_changes() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        feed(tx, vec![(100, frame(2, 0, None))]);
        let s = WaitSpec::new(Some(1.5), Some(false), None).unwrap();
        let t0 = Instant::now();
        let (last, outcome) = wait_frames(&mut rx, s).await.unwrap();
        assert_eq!(outcome, Outcome::Slept(Duration::from_millis(1500)));
        assert_eq!(t0.elapsed(), Duration::from_millis(1500));
        assert_eq!(last.seq, 2, "the screenshot shows the screen at the end");
    }

    fn after_action() -> WaitSpec {
        WaitSpec::after_action()
    }

    #[tokio::test(start_paused = true)]
    async fn after_action_gives_up_when_nothing_changes() {
        let (_tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        let t0 = Instant::now();
        let (_, outcome) = wait_frames(&mut rx, after_action()).await.unwrap();
        assert_eq!(outcome, Outcome::Unchanged(ACTION_GIVE_UP));
        assert_eq!(t0.elapsed(), ACTION_GIVE_UP);
    }

    #[tokio::test(start_paused = true)]
    async fn after_action_settles_a_change_past_the_give_up_time() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        // The reaction arrives at 140 ms (inside the give-up window); settling runs past it.
        feed(tx, vec![(140, frame(2, 255, Some((50, 50, 400, 250, 30))))]);
        let t0 = Instant::now();
        let (last, outcome) = wait_frames(&mut rx, after_action()).await.unwrap();
        assert_eq!(outcome, Outcome::Changed(Duration::from_millis(140)));
        assert_eq!(last.seq, 2);
        assert_eq!(t0.elapsed(), Duration::from_millis(140) + ACTION_QUIET);
    }

    #[tokio::test(start_paused = true)]
    async fn after_action_is_capped_while_the_screen_keeps_moving() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        // A frame every 50 ms, each different, so the screen never goes quiet.
        feed(tx, (1..=60).map(|n| (n * 50, frame(n + 1, 255, Some((50, 50, 400, 250, (n * 7) as u8))))).collect());
        let t0 = Instant::now();
        let (_, outcome) = wait_frames(&mut rx, after_action()).await.unwrap();
        assert_eq!(outcome, Outcome::Changed(Duration::from_millis(50)));
        assert_eq!(t0.elapsed(), ACTION_CAP);
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_made_before_the_look_started_counts() {
        // The action finished (and the screen reacted) before the look began.
        let before = frame(1, 255, None);
        let (_tx, mut rx) = watch::channel(Some(frame(2, 255, Some((50, 50, 400, 250, 30)))));
        let t0 = Instant::now();
        let (last, outcome) = watch_change(&mut rx, before, after_action()).await.unwrap();
        assert_eq!(outcome, Outcome::Changed(Duration::ZERO));
        assert_eq!(last.seq, 2);
        assert_eq!(t0.elapsed(), ACTION_QUIET);
    }

    #[tokio::test(start_paused = true)]
    async fn bad_region_fails_before_waiting() {
        let (_tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        let t0 = Instant::now();
        assert!(wait_frames(&mut rx, spec(5.0, Some([10, 10, 10, 10]))).await.is_err());
        assert_eq!(t0.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn stopped_capture_is_an_error() {
        let (tx, mut rx) = watch::channel(Some(frame(1, 255, None)));
        drop(tx);
        assert!(wait_frames(&mut rx, spec(5.0, None)).await.is_err());
    }

    #[test]
    fn spec_defaults_clamps_and_validates() {
        let d = WaitSpec::new(None, None, None).unwrap();
        assert_eq!((d.duration, d.until_change), (DEFAULT_WAIT, true));
        assert_eq!(WaitSpec::new(Some(99.0), None, None).unwrap().duration, MAX_WAIT);
        assert!(WaitSpec::new(Some(-1.0), None, None).is_err());
        assert!(WaitSpec::new(Some(f64::NAN), None, None).is_err());
    }

    #[test]
    fn outcome_text() {
        assert_eq!(Outcome::Changed(Duration::from_millis(420)).describe(), "changed after 0.42 s");
        assert_eq!(Outcome::Unchanged(Duration::from_secs(2)).describe(), "no change in 2.0 s");
    }
}
