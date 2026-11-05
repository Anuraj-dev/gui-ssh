# Agent action audit log

Type: task (AFK)
Status: resolved — merged in PR #19 (2026-11-05); verified on the real Target
Blocked by: —

## Question

Trust needs a durable record of what the Agent did, for review after the Viewer tab is gone. The daemon appends one JSON line per Agent action (timestamp, kind, outcome, points, label) to `${XDG_STATE_HOME:-~/.local/state}/gui-ssh/actions.jsonl` (0600/0700), rotates to `actions.jsonl.1` at about 10 MiB, never slows the Agent, and records a `lagged` line when it falls behind. `gui-ssh log [-n N] [--follow]` prints recent actions readably on the Target. Secret masking stays with ticket 26. Done when a run of Agent clicks and typing shows up in the file and in `gui-ssh log` on the real Target.

## Answer

Built on `feat/viewer-watch-only-and-audit-log`. `crates/server/src/audit/`: `line.rs` (format, RFC 3339 without a date crate), `sink.rs` (private append-only file, rotation), `mod.rs` (subscriber thread via `blocking_recv`, lag marker), `show.rs` (`gui-ssh log`, follow survives rotation). Tests: line format, rotation and the single old file, lag accounting against the real broadcast, a failing disk does not stop the recorder, log rendering. The writer is a plain thread, so tokio test-util time was not needed. Real-Target gate is the driver's; see the PR.
