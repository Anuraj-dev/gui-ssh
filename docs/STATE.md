# gui-ssh — State
> "SSH, but for the desktop": a coding agent drives a remote Linux GUI over MCP while a human watches/takes over in a Chrome page · Last checkpoint: 2026-11-05 (v0.2 + v0.3 groundwork merged)

## 🚧 In progress / next
- Merged 2026-11-05 (PRs #19–#24): watch-only Viewer + audit log, settled screenshot per action, pipelined/adaptive frames, clipboard, accessibility tools, benchmark harness. Built in parallel worktrees, integrated on a local branch, gated on the real Target + Chrome, merged one PR per branch.
- Waiting on Raja: v0.1 success test (20: a week as daily driver), triage list (14), go-ahead for the first benchmark run (24: it changes Target settings and takes over input).
- Open: Agent feedback gaps (31: small-edit detection, `ui_act` screenshot).
- Deferred: latency (30: adapter never steps down on large frames; WebRTC/Tailscale transport; H.264), action-log masking (26).
- Planning is wayfinder: read `.scratch/gui-ssh/map.md` before choosing work; new questions become tickets in `.scratch/gui-ssh/issues/`.

## Status
- On main @ adb493e. v0.1 (token auth, install/connect, EIS thread, `wait`, F1 keyboard lock, action overlay) plus:
  - Watch-only Viewer: second token `~/.config/gui-ssh/watch-token` opens `/ws` only; `connect --watch`.
  - Audit log: `~/.local/state/gui-ssh/actions.jsonl` (0600, rotated at 10 MiB); `gui-ssh log [-n N] [-f]`.
  - Input tools return a settled screenshot (`screenshot: false` skips it).
  - Viewer frames pipelined (3 frames / 200 KB in flight, seq acks) with adaptive JPEG steps shown in the stats line.
  - Clipboard: Viewer paste/pull and MCP `clipboard_read`/`clipboard_write` (fresh-copy, password-hint and human-control refusals).
  - Accessibility: `ui_tree`, `ui_find`, `ui_act`, `ui_text` (17 MCP tools in all); daemon turns a11y on at start.
  - `bench/`: 10 reversible KDE setup tasks + `run.sh` (headless `claude -p`); not run yet.
- Verified on the real Target + Chrome (2026-11-05): watch token 401 on `/mcp`, watch Viewer input ignored, clipboard round trip exact (Unicode), fresh-copy refusal, `ui_find` box aligned at 125 %, `ui_act` Press, stale-id error, audit log perms, overlay shows clipboard/ui_act.
- Tests: Rust 256, clippy `-D warnings` clean, web 76, bench Python 5. No CI: PRs are gated by local runs.
- Not done: audio, file transfer, multi-monitor, video recording, off-LAN, Windows.

## Architecture map
- Decision + rationale -> `docs/adr/0001-own-rust-daemon-on-live-kde-session.md`, ticket 05
- v0 spec / success test -> `.scratch/gui-ssh/issues/06-prototype-v0-spec.md`
- Portal session (ashpd, PermissionStore app id) -> `crates/portal`
- PipeWire capture + JPEG encode -> `crates/capture`
- EIS input (reis), keymap, backpressure/roundtrip -> `crates/input` (`eis.rs`, `wire.rs`, `layout.rs`)
- Screenshot↔logical coordinate mapping -> `crates/geometry`
- Takeover state (per-Viewer holder) -> `crates/control`
- MCP tools (rmcp), `wait` change detection, action settle + screenshot, Agent action events -> `crates/agent` (`mcp.rs`, `actions.rs`, `actions/reported.rs`, `wait.rs`, `settle.rs`, `change.rs`, `events.rs`)
- Clipboard policy (size cap, fresh copy, password hint) -> `crates/clipboard`; portal side `crates/portal/src/clipboard.rs`
- Accessibility tree (AT-SPI walk, KWin-placed boxes, snapshot ids) -> `crates/a11y`
- Watch-only session -> `crates/server/src/viewer/watch.rs`; frame window + adaptive steps -> `viewer/window.rs`, `adapt.rs`, `step.rs`, `encode.rs`
- Audit log + `gui-ssh log` -> `crates/server/src/audit/`
- Setup-task benchmark -> `bench/` (`README.md`, `run.sh`, `tasks/`)
- HTTP/WS server, guard, token auth, Viewer socket, held-input release, CLI install/connect -> `crates/server` (`guard.rs`, `token.rs`, `auth.rs`, `viewer/`, `install/`, `connect/`)
- EIS input thread (one FIFO) -> `crates/input` (`worker.rs`, `emitter.rs`, `input.rs`)
- Viewer page -> `web/src` (`viewer.ts`, `session.ts` watch-only, `frames.ts`, `clipboard.ts`/`clipboardui.ts`, `input.ts`, `stats.ts`, `protocol.ts`, `auth.ts`, keyboard lock `lock.ts`/`hotkey.ts`/`frame.ts`/`lockui.ts`, overlay `action.ts`/`layout.ts`/`overlay.ts`/`actionlog.ts`)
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
- A black screenshot from the Target is usually DPMS off (screen idle); any input (e.g. `mouse_move`) wakes it.
- v0.1 and v0.2 were built by parallel Sonnet workers in worktrees under `../gui-ssh-wt/`, integrated on a local test branch, gated on the Target, then merged one PR per branch. Don't run `cargo fmt --all` (repo isn't rustfmt-clean). Overlay and keyboard lock both touch `web/index.html`/`viewer.ts`/`style.css`.
- No AI/model attribution in commits, PRs, or comments, even if a harness suggests it (AGENTS.md).
