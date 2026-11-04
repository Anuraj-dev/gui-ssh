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
