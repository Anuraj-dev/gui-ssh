# Agent feedback gaps after an action

Type: task (AFK)
Status: open
Blocked by: —

## Question

Two gaps seen in the real-Target gate (2026-11-05):
- The change detector (`crates/agent/src/change.rs`, 30 px cells, delta 24) misses small edits such as a pasted word in a dark editor. The action text now says "no large change seen (small edits may not register)" instead of claiming nothing changed, but `wait` and settle timing still miss such changes.
- `ui_act` returns text only; the other input tools return a settled screenshot.

Done when: small text edits register (finer cells or a per-cell max-delta), with a test on a dark-editor fixture; `ui_act` returns a settled screenshot by default like the other input tools.

## Answer

—
