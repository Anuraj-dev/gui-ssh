# gui-ssh — State
> "SSH, but for the desktop": a coding agent drives a remote Linux GUI over MCP while a human watches/takes over in a Chrome page · Last checkpoint: 2026-11-05

## 🚧 In progress / next
- v0 is merged and works end to end (Raja confirmed 2026-11-05 while testing). Raja noticed "some things that are not right" and will report them next session: **start by asking for that list**, then triage each one against the real Target before fixing.
- Then, roughly in order: hardening items in the map's "Not yet specified" (input emission blocks a tokio worker for up to 2 s; Viewer auth); the next milestone, off-LAN Targets (a friend's laptop): Tailscale first, then a built-in outbound relay (`gui-ssh share`).
- Planning is wayfinder: read `.scratch/gui-ssh/map.md` before choosing work; new questions become tickets in `.scratch/gui-ssh/issues/`.

## Status
- Prototype v0 done: ticket 13 resolved (`.scratch/gui-ssh/issues/13-build-prototype-v0.md` has the full evidence). PRs #1–#5 merged; main @ e725ad8 plus this checkpoint.
- Works: prompt-free portal session (no consent dialog); live JPEG Viewer (≤20 fps, ~13 fps typing over Wi-Fi, input→visible median ~88 ms); 10 MCP computer-use tools; Takeover per Viewer ("You have control" / "Another Viewer has control"), Hand back from any Viewer or Esc held 1 s; byte-exact typing via Viewer and MCP; held-input release on a silent link; loopback-only bind + DNS-rebinding guard.
- Tests: Rust 47 (all pass), clippy `-D warnings` clean, web 10/10.
- Not done: auth, packaging/installer, audio, clipboard, file transfer, multi-monitor, recording, off-LAN, Windows.

## Architecture map
- Decision + rationale -> `docs/adr/0001-own-rust-daemon-on-live-kde-session.md`, ticket 05
- v0 spec / success test -> `.scratch/gui-ssh/issues/06-prototype-v0-spec.md`
- Portal session (ashpd, PermissionStore app id) -> `crates/portal`
- PipeWire capture + JPEG encode -> `crates/capture`
- EIS input (reis), keymap, backpressure/roundtrip -> `crates/input` (`eis.rs`, `wire.rs`, `layout.rs`)
- Screenshot↔logical coordinate mapping -> `crates/geometry`
- Takeover state (per-Viewer holder) -> `crates/control`
- MCP tools (rmcp) -> `crates/agent` (`mcp.rs`, `actions.rs`)
- HTTP/WS server, guard, Viewer socket, held-input release -> `crates/server` (`guard.rs`, `viewer/`)
- Viewer page -> `web/src` (`viewer.ts`, `input.ts`, `stats.ts`, `protocol.ts`)
- Target setup, takeover/input semantics, undo -> `docs/target-setup.md`
- Glossary (Target, Viewer, Agent, Takeover, Daemon, Tunnel) -> `CONTEXT.md`

## Stack & run
- Stack: Rust workspace (tokio, axum, rmcp, ashpd, reis, pipewire) + TypeScript Viewer (esbuild, node test).
- Build/run on Target: see `docs/target-setup.md` (build in `~/gui-ssh-build` on the laptop, `systemd-run --user --unit=gui-ssh ... serve --web-dir .../web/dist`).
- Operator: `ssh -N -L 7878:127.0.0.1:7878 fedora-kde`, open http://localhost:7878, `claude mcp add --transport http gui-ssh http://localhost:7878/mcp`.
- Test: `cargo test --workspace` · `cargo clippy --workspace --all-targets -- -D warnings` (clippy not installed on the Target; run locally) · `cd web && npm test`.

## Key decisions (top 3–5)
- Own Rust daemon on the live Plasma session via xdg portal RemoteDesktop+ScreenCast (PipeWire + EIS); one capture feeds Viewer and MCP (ADR 0001).
- Localhost-only + `ssh -L`, no auth in v0; Host/Origin guard against DNS rebinding.
- Takeover: a press in any Viewer takes control (last press wins), wheel/hover never; control stays with the human when the holder's tab closes; any Viewer can hand back.
- EAGAIN on the EIS socket is backpressure: wait for writable and retry in order; one roundtrip + 4 ms gap per key/button event (KWin reorders modifiers within a batch).
- Full log: `docs/decisions.md`; planning decisions: map "Decisions so far".

## Gotchas
- Target = `ssh fedora-kde` (Fedora 43, KWin 6.6.5, 1920x1080 physical / 1536x864 logical at 125%). Sudo needs Raja's password: he runs sudo himself; never ask for it in chat.
- Portal grant and desktop file were installed by Raja (agent classifier refuses them). Desktop file `Exec` must be an absolute existing path, else `Registry.Register` fails ("App info not found").
- Deploying to the Target: `rsync -a` keeps old mtimes, so cargo can reuse stale crates; do a clean rebuild and compare sha256 when results look impossible.
- The Target's Wi-Fi power save causes link stalls (ping max ~630 ms); held keys get released after 500 ms of silence.
- Never type into or close Raja's own windows on the Target; test in your own Konsole/Firefox and close them after.
- Agent-session role split used for v0: a maintainer session owns map/tickets/review/merge; a builder session implements on a branch. Raja has granted merge-and-decide authority until v0 "works flawlessly".
- No AI/model attribution in commits, PRs, or comments, even if a harness suggests it (AGENTS.md).
