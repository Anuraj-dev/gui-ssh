# Stream adapter never steps down on large frames

Type: task (AFK)
Status: deferred — latency work is on hold (Raja, 2026-11-05)
Blocked by: —

## Question

The adaptive quality controller (`crates/server/src/viewer/adapt.rs`, PR #21) only starts a trial when the in-flight window looks crowded: mean `ahead + own` ≥ 1.8 × own frame size. The window is capped at 200 KB, so a frame of about 110 KB or more travels alone (`ahead = 0`) and the window never looks crowded. Measured 2026-11-05 on the real Target with a noisy full-screen test pattern (344 KB frames): 2.2 fps direct, 1.3 fps at +150 ms, 1.4 fps at +150 ms/10 Mbit, and the step stayed q75@100 in every profile. Pipelining is also defeated for such frames (one in flight). Not a regression versus stop-and-wait, but the adapter does not help where it matters most.

Done when:
- Pressure is detected from the window blocking the sender (a newer frame ready but the byte cap reached), not from load/own ratio, so large frames step down.
- Long-RTT links where the frame-count cap (not bytes) is the limit do not step down needlessly.
- `27-probe` matrix: ≥ 8 fps and ≤ 30 KB/frame at +150 ms/10 Mbit on video content; quality recovers to q75@100 on LAN. Consider replacing the slope/trial machinery with a simpler blocked-by-bytes rule.

Probe note: the `27-probe` Viewer now acks with `seq` and reports the steps it saw (`steps`, `lastStep`).

## Answer

—
