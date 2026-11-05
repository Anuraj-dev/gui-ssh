# Move input emission to a dedicated thread

Type: task (AFK)
Status: resolved
Blocked by: —

## Question

EIS emission can block a tokio worker for up to 2 s while the compositor is busy. Move it to a dedicated OS thread fed by a channel, keeping FIFO order, EAGAIN backpressure, one roundtrip + 4 ms gap per key/button event, and held-input release. Done when tests/clippy pass and byte-exact typing (Viewer and MCP) still passes on the Target.

## Answer

Merged in PR #14 (2026-11-05). Verified on the real Target and in Chrome as part of the v0.1 integration run; see the PR description for evidence.
