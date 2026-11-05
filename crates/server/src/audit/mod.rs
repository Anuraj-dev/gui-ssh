//! The Agent action audit log: a durable record of what the Agent did, for review afterwards.
//! One JSON line per action in `${XDG_STATE_HOME:-~/.local/state}/gui-ssh/actions.jsonl`.
//!
//! The writer is a subscriber to the Agent's action broadcast on its own OS thread, so file I/O
//! can never delay an Agent action: the Agent only ever does a non-blocking broadcast send. If
//! the writer falls behind, the broadcast drops its oldest events and the log says how many.

mod line;
mod show;
mod sink;

use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use gui_ssh_agent::{Activity, AgentEvent};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;

pub use show::{Args as LogArgs, run as show};
use sink::Sink;

/// Starts recording `activity` to the audit file. The thread ends when the broadcast closes.
pub fn spawn(activity: &Activity) -> Result<()> {
    let path = sink::default_path()?;
    tracing::info!("recording Agent actions to {} (read with `gui-ssh log`)", path.display());
    let events = activity.subscribe();
    let sink = Sink::new(path, sink::MAX_BYTES);
    thread::Builder::new().name("audit-log".into()).spawn(move || record(events, sink))?;
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Writes every event until the broadcast closes. A failed write is reported and skipped; it never
/// stops the log or touches the Agent.
fn record(mut events: Receiver<AgentEvent>, mut sink: Sink) {
    loop {
        let line = match events.blocking_recv() {
            Ok(event) => line::action(&event),
            Err(RecvError::Lagged(skipped)) => line::lagged(skipped, now_ms()),
            Err(RecvError::Closed) => return,
        };
        if let Err(e) = sink.append(&line) {
            tracing::warn!("audit log write failed (actions are not being recorded): {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gui_ssh_agent::{ActionKind, Outcome};

    use super::*;

    fn event(i: u64) -> AgentEvent {
        AgentEvent { kind: ActionKind::LeftClick, outcome: Outcome::Done, points: vec![[0.5, 0.5]], label: format!("click {i}"), at_ms: i }
    }

    fn lines(path: &std::path::Path) -> Vec<serde_json::Value> {
        fs::read_to_string(path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn every_event_becomes_one_line_in_order() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("actions.jsonl");
        let activity = Activity::default();
        let events = activity.subscribe();
        for i in 0..3 {
            activity.emit(event(i));
        }
        drop(activity);
        record(events, Sink::new(path.clone(), sink::MAX_BYTES));
        let written = lines(&path);
        assert_eq!(written.len(), 3);
        assert_eq!(written[1]["label"], "click 1");
        assert_eq!(written[1]["kind"], "left_click");
    }

    #[test]
    fn a_writer_that_falls_behind_records_how_many_events_it_lost() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("actions.jsonl");
        let activity = Activity::default();
        let events = activity.subscribe();
        // The broadcast keeps far fewer than 500 events, so the oldest are overwritten unread.
        for i in 0..500 {
            activity.emit(event(i));
        }
        drop(activity);
        record(events, Sink::new(path.clone(), sink::MAX_BYTES));
        let written = lines(&path);
        assert_eq!(written[0]["kind"], "lagged");
        let skipped = written[0]["skipped"].as_u64().unwrap();
        assert!(skipped > 0);
        assert_eq!(written.len() as u64 - 1 + skipped, 500, "kept events plus skipped ones account for all of them");
        assert_eq!(written.last().unwrap()["label"], "click 499", "the newest event survives");
    }

    #[test]
    fn the_agent_side_never_waits_for_the_writer() {
        // With nobody draining, emitting far more than the backlog still returns immediately.
        let activity = Activity::default();
        let _stalled = activity.subscribe();
        for i in 0..10_000 {
            activity.emit(event(i));
        }
    }

    #[test]
    fn a_log_that_cannot_be_written_does_not_stop_the_recorder() {
        let root = tempfile::tempdir().unwrap();
        let blocker = root.path().join("file");
        fs::write(&blocker, "x").unwrap();
        let activity = Activity::default();
        let events = activity.subscribe();
        activity.emit(event(1));
        activity.emit(event(2));
        drop(activity);
        // Returns instead of panicking or hanging, even though every write fails.
        record(events, Sink::new(blocker.join("actions.jsonl"), sink::MAX_BYTES));
    }
}
