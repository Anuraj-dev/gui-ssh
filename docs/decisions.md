# Decisions log

Planning decisions live in the wayfinder map (`.scratch/gui-ssh/map.md`, "Decisions so far") and ADRs in `docs/adr/`. This file logs load-bearing implementation choices.

## 2026-11-04 — Own Rust daemon on the live KDE session, portal + EIS
**Why:** only typed Wayland/portal/libei stack and one capture can feed both Viewer and MCP; rejected wayvnc (no KDE support), KRdp→Guacamole (consent friction, heavy), agent-own virtual desktop (Raja wants the live session). See ADR 0001.

## 2026-11-04 — Localhost bind + SSH tunnel, no auth in v0; Host/Origin guard
**Why:** SSH already authenticates; a loopback bind is still reachable by DNS rebinding from a browser, so every route requires a loopback Host and `/ws` an exact Origin; `/mcp` refuses browser Origins.

## 2026-11-05 — Takeover is per Viewer; last press wins; no auto hand-back
**Why:** a global "human" flag made every open tab claim "You have control". Closing the holder's tab keeps control with the human so the agent never resumes unattended; any Viewer can hand back. Rejected: auto hand-back on disconnect.

## 2026-11-05 — EIS EAGAIN is backpressure; one roundtrip + 4 ms gap per key/button event
**Why:** reis keeps unsent bytes queued on EAGAIN, so treating it as failure stranded key releases (runaway autorepeat). KWin reorders modifier changes within a read batch (wrong case), so events are spaced; cost is ~100 key events/s.

## 2026-11-05 — Release held input when a Viewer goes silent
**Why:** a stalled link left keys autorepeating on the Target. Letters release after 500 ms (under the 600 ms repeat delay), modifiers/buttons after 2 s; only key/button/keepalive messages count as liveness, not frame acks or hover.

## 2026-11-05 — Token on /ws and /mcp; static Viewer stays open
**Why:** the loopback bind and Host/Origin guard stop other web pages but not other local users or processes on the Target (or on the operator machine, once `ssh -L` is open). One 256-bit token per Target, in `~/.config/gui-ssh/token` (0600), is the smallest gate. `/mcp` takes `Authorization: Bearer`; `/ws` takes `?token=` because browsers cannot set WebSocket headers. The Viewer receives it as a URL fragment (never sent to a server), keeps it in `sessionStorage`, and strips the fragment. Compared in constant time; a malformed file is an error, never silently regenerated. A failed WebSocket handshake hides its status from the page, so the Viewer asks `/ws` over plain HTTP: 401 means stop retrying and show "Not authorized". Rejected: token in a cookie (needs a login page), regenerating per start (breaks every saved `claude mcp add`).
## 2026-11-05 — EIS emission runs on its own thread, fed by one FIFO channel
**Why:** emission blocks (up to 2 s waiting for a writable socket, a roundtrip and 4 ms per key/button), which stalled tokio workers while the compositor was busy. Callers queue on a channel and await a reply; one thread keeps the one-event-at-a-time order. A request is queued when the call is made, so a `Drop` can queue releases it cannot await. A multi-event request (stroke, chord, move+button) runs as a unit and releases what it pressed if an event fails.
## 2026-11-05 — Keyboard lock is fullscreen + Keyboard Lock API, toggled by F1; entering sends `take_control`
**Why:** the human's OS/browser shortcuts (Super+Q, Alt+F4, Ctrl+W) hit their own machine while driving the Target. Only a fullscreen page can lock keys in Chrome, so lock = fullscreen + `navigator.keyboard.lock()`. F1 (not Esc) releases it, because Esc must reach the Target and Chrome reserves a long Esc to leave fullscreen. Every exit path (F1, fullscreen exit, tab hidden, blur, Hand back) releases held input so nothing sticks. Entering takes control, which needs a new `take_control` message since F1 is not forwarded and a press is the only other way to take control. Rejected: Esc as the release key (conflicts with the Target's Escape and the Esc-hold hand-back).

## 2026-11-05 — Watch-only Viewer is a second token, enforced by giving the session no input path
**Why:** letting someone watch (a friend, a second screen) must not risk them driving. A separate `watch-token` (same format as `token`) opens `/ws` as `Access::Watch`; the session is built without a `Human`, so no message it sends can reach the desktop or the control state, and the daemon's first message `hello{watch_only}` makes the Viewer show a view-only state. `/mcp` accepts only the full token. Rejected: a role flag on the full token (a hidden UI is not enforcement), a token query flag (the client could omit it), and per-viewer permissions (no second operator yet).

## 2026-11-05 — Agent action audit log is JSONL written from its own thread, rotated once
**Why:** trust needs a record that outlives the Viewer tab. The writer subscribes to the same broadcast the Viewers use, on a dedicated OS thread (`blocking_recv`), so the Agent only does a non-blocking send; when the writer lags, the broadcast drops old events and a `lagged` line says how many instead of back-pressuring the Agent. Plain `actions.jsonl` under `$XDG_STATE_HOME` (0600/0700), renamed to `.1` at ~10 MiB, one old file: bounded disk with no logrotate dependency. `gui-ssh log` just reads the file. Typed text is logged as the overlay labels it, unmasked, until ticket 26 decides masking. Rejected: logging in the MCP tool path (couples I/O to the Agent), a database, and per-action fsync (a crash may lose the last lines; acceptable for a review log).

## 2026-11-05 — Input tools return a settled screenshot by default
**Why:** every Agent action cost a full RTT and returned no image, so act-then-look was two RTTs (~480 ms at +150 ms). Actions now wait (baseline taken before the action, `wait`'s change+settle logic with 80 ms quiet, 150 ms give-up, 1.5 s cap) and attach the same screenshot `screenshot` returns; `screenshot=false` skips it, refusals return text only, and the look emits no Agent event. Cost: Agent tokens per action (an image each time) and the settle wait: ~0.15 s for actions that change nothing, so on a LAN a click plus its screenshot is slower than click then `screenshot`, and at +150 ms RTT only break-even on tool latency (405 vs 427 ms measured). The real saving is the dropped model turn; `screenshot=false` is the opt-out. Rejected: a smaller or zoomed default image (breaks the coordinate space the Agent just used), opt-in only (Agents would not discover it).
