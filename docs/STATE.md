# gui-ssh — State
> "SSH, but for the desktop": a coding agent drives a remote Linux GUI over MCP while a human watches/takes over in a Chrome page · Last checkpoint: 2026-11-05 (v0.1 merged)

## 🚧 In progress / next
- v0.1 build merged (PRs #7–#16, 2026-11-05). Raja tested the F1 keyboard lock by hand: works.
- Next: far-link latency — how fast/responsive gui-ssh is against a far Target and how to cut it (research note `.scratch/gui-ssh/research/27-remote-latency.md`, branch `docs/research-remote-latency`, in progress). Then clipboard build (19), a11y tool build (21), v0.1 success test (20), setup benchmark (24).
- Deferred nice-to-have: mask typed secrets in the action log, log `wait` (ticket 26).
- Planning is wayfinder: read `.scratch/gui-ssh/map.md` before choosing work; new questions become tickets in `.scratch/gui-ssh/issues/`.

## Status
- v0.1 on main @ 488903c: token auth on `/ws` + `/mcp`; `gui-ssh install`/`uninstall` (user-level: binary, Viewer, desktop file, systemd user unit); `gui-ssh connect <host>` (start unit, tunnel, open Viewer, print/register MCP); input on a dedicated EIS thread (byte-exact typing verified); `wait` tool (11 MCP tools); Viewer F1 keyboard lock (fullscreen + Keyboard Lock API); Agent action overlay + log.
- Verified on the real Target + Chrome: install, service start without consent dialog, 401s without/with bad token, connect tunnel, MCP tools over the tunnel, typing exact, action log. Keyboard lock verified by Raja by hand.
- Tests: Rust 127, clippy `-D warnings` clean, web 53. No CI: PRs are gated by local runs.
- Research done: clipboard (19: portal Clipboard on the RemoteDesktop session), accessibility tree (21: conditional GO; `GetExtents(SCREEN)` is wrong, use KWin geometry; a11y is off by default on a Target).
- Not done: clipboard, a11y tool, audio, file transfer, multi-monitor, recording, off-LAN, Windows.

## Architecture map
- Decision + rationale -> `docs/adr/0001-own-rust-daemon-on-live-kde-session.md`, ticket 05
- v0 spec / success test -> `.scratch/gui-ssh/issues/06-prototype-v0-spec.md`
- Portal session (ashpd, PermissionStore app id) -> `crates/portal`
- PipeWire capture + JPEG encode -> `crates/capture`
- EIS input (reis), keymap, backpressure/roundtrip -> `crates/input` (`eis.rs`, `wire.rs`, `layout.rs`)
- Screenshot↔logical coordinate mapping -> `crates/geometry`
- Takeover state (per-Viewer holder) -> `crates/control`
- MCP tools (rmcp), `wait` change detection, Agent action events -> `crates/agent` (`mcp.rs`, `actions.rs`, `actions/reported.rs`, `wait.rs`, `change.rs`, `events.rs`)
- HTTP/WS server, guard, token auth, Viewer socket, held-input release, CLI install/connect -> `crates/server` (`guard.rs`, `token.rs`, `auth.rs`, `viewer/`, `install/`, `connect/`)
- EIS input thread (one FIFO) -> `crates/input` (`worker.rs`, `emitter.rs`, `input.rs`)
- Viewer page -> `web/src` (`viewer.ts`, `input.ts`, `stats.ts`, `protocol.ts`, `auth.ts`, keyboard lock `lock.ts`/`hotkey.ts`/`frame.ts`/`lockui.ts`, overlay `action.ts`/`layout.ts`/`overlay.ts`/`actionlog.ts`)
- Target setup, takeover/input semantics, undo -> `docs/target-setup.md`
- Glossary (Target, Viewer, Agent, Takeover, Daemon, Tunnel) -> `CONTEXT.md`

## Stack & run
- Stack: Rust workspace (tokio, axum, rmcp, ashpd, reis, pipewire) + TypeScript Viewer (esbuild, node test).
- Build/install on Target: see `docs/target-setup.md` (sync to `~/gui-ssh-v01`, `cargo build --release`, `./target/release/gui-ssh install`, `systemctl --user start gui-ssh`).
- Operator: `gui-ssh connect fedora-kde` (tunnel + Viewer with `#token=` + prints the `claude mcp add … --header "Authorization: Bearer …"` command; `--register-mcp` runs it).
- Test: `cargo test --workspace` · `cargo clippy --workspace --all-targets -- -D warnings` (clippy not installed on the Target; run locally) · `cd web && npm test`.

## Key decisions (top 3–5)
- Own Rust daemon on the live Plasma session via xdg portal RemoteDesktop+ScreenCast (PipeWire + EIS); one capture feeds Viewer and MCP (ADR 0001).
- Localhost-only + `ssh -L`; Host/Origin guard against DNS rebinding; token (0600, `~/.config/gui-ssh/token`) required on `/ws` and `/mcp`.
- Takeover: a press in any Viewer takes control (last press wins), wheel/hover never; control stays with the human when the holder's tab closes; any Viewer can hand back.
- EAGAIN on the EIS socket is backpressure: wait for writable and retry in order; one roundtrip + 4 ms gap per key/button event (KWin reorders modifiers within a batch).
- Full log: `docs/decisions.md`; planning decisions: map "Decisions so far".

## Gotchas
- Target = `ssh fedora-kde` (Fedora 43, KWin 6.6.5, 1920x1080 physical / 1536x864 logical at 125%). Sudo needs Raja's password: he runs sudo himself; never ask for it in chat.
- Portal grant and desktop file were installed by Raja (agent classifier refuses them). Desktop file `Exec` must be an absolute existing path, else `Registry.Register` fails ("App info not found").
- Deploying to the Target: `rsync -a` keeps old mtimes, so cargo can reuse stale crates; do a clean rebuild and compare sha256 when results look impossible.
- The Target's Wi-Fi power save causes link stalls (ping max ~630 ms); held keys get released after 500 ms of silence.
- Never type into or close Raja's own windows on the Target; test in your own Konsole/Firefox and close them after.
- v0.1 was built by parallel Sonnet workers in worktrees under `../gui-ssh-wt/`, integrated on a local test branch, gated on the Target, then merged one PR per branch. Don't run `cargo fmt --all` (repo isn't rustfmt-clean). Overlay and keyboard lock both touch `web/index.html`/`viewer.ts`/`style.css`.
- No AI/model attribution in commits, PRs, or comments, even if a harness suggests it (AGENTS.md).
