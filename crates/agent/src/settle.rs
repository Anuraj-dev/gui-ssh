//! "Act, then look" in one tool call: an input action returns the screenshot taken once the
//! screen reacts and settles, so the Agent needs no second round trip to see the result.
//!
//! The look is observation only: it reads the shared frame watch like `wait` and emits no
//! Agent event, so the Viewer still sees exactly one event per action.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use gui_ssh_capture::Frame;
use gui_ssh_geometry::{MAX_SHOT, fit_within};
use tokio::time::Instant;

use crate::actions::{Desktop, Shot, encode};
use crate::wait::{Outcome, WaitSpec, watch_change};

/// What the screen did after an action, with the screenshot that shows it.
pub struct Settled {
    pub shot: Shot,
    pub outcome: Outcome,
    /// How long the look took after the action finished.
    pub took: Duration,
}

/// The look that followed an action.
pub enum Look {
    /// The caller asked for no screenshot.
    Skipped,
    Shot(Settled),
    /// The action succeeded but the screenshot could not be taken.
    Failed(anyhow::Error),
}

impl Desktop {
    /// The frame to compare against; take it before the action.
    pub(crate) async fn baseline(&self) -> Option<Arc<Frame>> {
        self.frame().await.ok()
    }

    /// Waits for the screen to react to an action done since `base`, then screenshots it.
    pub(crate) async fn settled(&self, base: Option<Arc<Frame>>) -> Result<Settled> {
        let mut frames = self.frames.clone();
        let base = match base {
            Some(base) => base,
            None => self.frame().await?,
        };
        let started = Instant::now();
        let (frame, outcome) = watch_change(&mut frames, base, WaitSpec::after_action()).await?;
        let took = started.elapsed();
        let size = fit_within(frame.size, MAX_SHOT);
        Ok(Settled { shot: encode(frame, None, size).await?, outcome, took })
    }
}

/// Runs `act`; if it succeeds and `look` is set, also settles and screenshots. `baseline` runs
/// before `act` and only when `look` is set. A refused or failed action returns its error at
/// once, with no look.
pub(crate) async fn act_and_look<Base, BaseFut, ActFut, SettleFut>(
    look: bool,
    baseline: impl FnOnce() -> BaseFut,
    act: ActFut,
    settle: impl FnOnce(Base) -> SettleFut,
) -> Result<Look>
where
    BaseFut: Future<Output = Base>,
    ActFut: Future<Output = Result<()>>,
    SettleFut: Future<Output = Result<Settled>>,
{
    let base = if look { Some(baseline().await) } else { None };
    act.await?;
    Ok(match base {
        None => Look::Skipped,
        Some(base) => match settle(base).await {
            Ok(settled) => Look::Shot(settled),
            Err(e) => Look::Failed(e),
        },
    })
}

/// One line telling the Agent what happened, e.g. "left-clicked; screen changed, settled after 0.4 s".
pub(crate) fn describe(what: &str, settled: &Settled) -> String {
    let took = settled.took.as_secs_f64();
    match settled.outcome {
        Outcome::Changed(_) if settled.took >= WaitSpec::after_action().duration => {
            format!("{what}; screen still changing after {took:.1} s")
        }
        Outcome::Changed(_) => format!("{what}; screen changed, settled after {took:.1} s"),
        // The detector misses small edits (a pasted word on a dark editor), so do not claim nothing changed.
        _ => format!("{what}; no large change seen (small edits may not register: check the screenshot)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn settled(outcome: Outcome, took_ms: u64) -> Settled {
        Settled { shot: Shot { jpeg: vec![], size: gui_ssh_geometry::Size::new(1, 1) }, outcome, took: Duration::from_millis(took_ms) }
    }

    #[tokio::test]
    async fn refused_action_skips_the_screenshot() {
        let settles = Cell::new(0);
        let r = act_and_look(
            true,
            || async {},
            async { anyhow::bail!("human has control") },
            |()| async {
                settles.set(settles.get() + 1);
                Ok(settled(Outcome::Unchanged(Duration::ZERO), 0))
            },
        )
        .await;
        assert_eq!(r.err().unwrap().to_string(), "human has control");
        assert_eq!(settles.get(), 0, "no screenshot after a refused action");
    }

    #[tokio::test]
    async fn screenshot_false_skips_baseline_and_look() {
        let touched = Cell::new(false);
        let r = act_and_look(
            false,
            || async { touched.set(true) },
            async { Ok(()) },
            |()| async {
                touched.set(true);
                Ok(settled(Outcome::Unchanged(Duration::ZERO), 0))
            },
        )
        .await
        .unwrap();
        assert!(matches!(r, Look::Skipped));
        assert!(!touched.get());
    }

    #[tokio::test]
    async fn baseline_is_taken_before_the_action() {
        let order = std::cell::RefCell::new(vec![]);
        let r = act_and_look(
            true,
            || async { order.borrow_mut().push("baseline") },
            async {
                order.borrow_mut().push("act");
                Ok(())
            },
            |()| async {
                order.borrow_mut().push("settle");
                Ok(settled(Outcome::Changed(Duration::from_millis(100)), 400))
            },
        )
        .await
        .unwrap();
        assert!(matches!(r, Look::Shot(_)));
        assert_eq!(*order.borrow(), ["baseline", "act", "settle"]);
    }

    #[tokio::test]
    async fn screenshot_failure_does_not_fail_the_action() {
        let r = act_and_look(true, || async {}, async { Ok(()) }, |()| async { Err(anyhow::anyhow!("no frame")) })
            .await
            .unwrap();
        assert!(matches!(r, Look::Failed(_)));
    }

    #[test]
    fn describes_the_outcome() {
        let changed = settled(Outcome::Changed(Duration::from_millis(120)), 420);
        assert_eq!(describe("left-clicked", &changed), "left-clicked; screen changed, settled after 0.4 s");
        let none = settled(Outcome::Unchanged(Duration::from_millis(300)), 300);
        assert_eq!(describe("pressed", &none), "pressed; no large change seen (small edits may not register: check the screenshot)");
        let busy = settled(Outcome::Changed(Duration::from_millis(100)), 1500);
        assert_eq!(describe("typed", &busy), "typed; screen still changing after 1.5 s");
    }
}
