# Move input emission to a dedicated thread

Type: task (AFK)
Status: in progress (branch fix/input-dedicated-thread)
Blocked by: —

## Question

EIS emission can block a tokio worker for up to 2 s while the compositor is busy. Move it to a dedicated OS thread fed by a channel, keeping FIFO order, EAGAIN backpressure, one roundtrip + 4 ms gap per key/button event, and held-input release. Done when tests/clippy pass and byte-exact typing (Viewer and MCP) still passes on the Target.

## Answer

—
