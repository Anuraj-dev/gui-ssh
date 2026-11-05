# Link quality: port gliff's rate control into the Viewer stream (P3)

Type: task (AFK)
Status: open
Blocked by: 32

## Question

Port the ideas from gliff's `rate.rs` (research 32 §1): link estimator (base RTT, delivered rate), controller that cuts only after sustained queueing, a ladder that gives up frame rate before sharpness, bytes-in-flight pacing, one writer with at most one queued frame, still-frame re-encode to sharpen. Includes ticket 30 (the adapter never steps down on large frames). WebCodecs H.264, WebRTC and a UDP path stay deferred until a measured need; gliff measured TCP-over-SSH as sufficient except on high-RTT lossy links.

Done when: on shaped links (`tc netem` presets: LAN, DSL, high latency with loss) frame rate and arrival gaps are measured before and after, and large frames now step down (closes 30).

## Answer

—
