# Map: gui-ssh

Label: wayfinder:map

## Destination

**v0.1 — daily driver on the second machine:** Raja connects to the Fedora KDE laptop with one command (`gui-ssh connect fedora-kde`), the Daemon is installed as a user service with auth on, input never stalls the runtime, and he uses it for a week without opening the docs. Then **v0.2 — a smarter Agent:** accessibility tree, `wait`, visible Agent actions, measured on a setup-task benchmark. Chosen by Raja 2026-11-05 ("second machine first").

Previous destination, reached 2026-11-05: prototype v0 (Claude Code drives the live Plasma desktop over MCP while Raja watches and takes over from Chrome).

## Notes

- 2026-11-05: Destination reached: v0 merged (PR #4) and passed its success test (see "Build prototype v0"). The next effort (fixes Raja found while testing, then off-LAN Targets) gets a new destination here or a new map.

- **Override of "plan, don't do":** this map carries execution through prototype v0. Once the v0 spec is decided, the build ticket runs via the `ship` skill (try stage). Polishing toward a product is a later effort.
- **Agent-first:** the agent is the primary user; the human watches and takes over.
- **Target for v0:** Raja's second laptop, Fedora KDE (Plasma), reached over SSH as `ssh fedora-kde`. It has Claude Code installed (`~/.local/bin/claude`) and can be prompted over SSH. Raja's own Omarchy/Hyprland machine is the client side, not the v0 target.
- **"Browser" means a web page in Chrome** — no custom browser or native app on the viewer side.
- **Code rules:** modular, no god files (see `AGENTS.md`). Rust daemon + TypeScript Viewer (see "Choose the prototype-v0 architecture").
- **Build delegation:** once v0 is specced, a worker agent builds it; the driver session stays maintainer — owns context, scope, review, integration, and the real-laptop gate.
- Grilling tickets invoke `/grilling` and `/domain-modeling`; glossary in `CONTEXT.md`, decisions in `docs/adr/`.
- Research output: `.scratch/gui-ssh/research/NN-<slug>.md`, linked from each ticket's `## Answer`.
- Raja's campus ISP intermittently blocks Cloudflare/Vercel (warp-cli fixes it) — don't depend on Cloudflare.

## Decisions so far


- [Open-source stacks that stream a Linux GUI into a browser](issues/01-browser-streaming-stacks.md) — viewers exist and are healthy; VNC server + noVNC is the light path, Selkies the richer one; wayvnc/Selkies are the only documented Wayland options; agent control is a separate layer
- [How coding agents should see and act on a remote desktop](issues/02-agent-control-interface.md) — one shared VNC display, human via noVNC, agent via a custom MCP server mirroring Anthropic's computer-use actions; gui-ssh owns coordinate scaling
- [Screen capture and input injection on Wayland/Hyprland (and Windows)](issues/03-wayland-and-windows-capture.md) — Hyprland has no RemoteDesktop portal; prompt-free route is wlroots screencopy + virtual input (wayvnc) or uinput; headless outputs can give the agent its own screen; Windows is a separate backend
- [Could trycua/cua be gui-ssh's base instead of building one?](issues/07-evaluate-cua-as-base.md) — no; only Cua Driver (MIT MCP, local stdio) is a candidate for the agent layer; Spaces is FSL, app-only, unvalidated on Hyprland
- [Screen capture and input on Fedora KDE Plasma 6](issues/09-kde-plasma-capture-and-input.md) — live session = portal (PipeWire+EIS) or KRdp→Guacamole, both with consent-dialog friction; agent-own `kwin_wayland --virtual` desktop is prompt-free but screenshot-only
- [Pick gui-ssh's implementation language](issues/10-implementation-language.md) — viewer is TS regardless; daemon choice is Rust (only typed Wayland/portal/libei stack, 0.x churn) vs TS shelling out to existing tools; MCP SDKs equal; no WebRTC needed for v0
- [Give the agent SSH access to the Fedora KDE laptop](issues/11-ssh-access-to-fedora-laptop.md) — `ssh fedora-kde` works with key auth; sudo needs a password, so Raja runs sudo steps
- [Inventory the Fedora KDE laptop's desktop stack](issues/12-inventory-fedora-laptop.md) — F43, Plasma/KWin 6.6.5 Wayland, AMD iGPU; KDE portal has RemoteDesktop+ScreenCast; krdp/krfb/libei/ydotool/freerdp installed; uinput root-only; Claude Code 2.1.318 present; sudo needs password
- [Reaching the machine and authenticating, SSH-style](issues/04-connectivity-and-auth.md) — overlay (Tailscale/WireGuard) or SSH port-forward to a localhost-bound viewer; no public exposure for v0-scale; avoid Cloudflare Tunnel
- [Choose the prototype-v0 architecture](issues/05-choose-prototype-architecture.md) — own Rust daemon on the live Plasma session (portal → PipeWire + EIS), JPEG/WebSocket Viewer + MCP-over-HTTP Agent surface from one capture, localhost + `ssh -L`; human input auto-takes control, Hand back returns it
- [Spec prototype v0: scope, demo, and success test](issues/06-prototype-v0-spec.md) — demo: Claude Code drives Konsole + Firefox over MCP, Raja takes over midway and hands back; pass = no consent dialog, live Viewer, MCP-only demo, takeover works, localhost-only, tests/clippy clean
- [Build prototype v0](issues/13-build-prototype-v0.md) — built and merged (PR #4); the spec's success test passed on the Fedora laptop, with per-Viewer control labels and byte-exact typing

## Cross-platform direction (2026-11-05)

Raja: the Agent should drive any PC (Fedora KDE, Hyprland/Omarchy, Windows). Decided: one Agent surface with per-OS backends ([ADR 0002](../../docs/adr/0002-per-os-backends-one-agent-surface.md)); mirror is the default session mode and a private screen (`--headless`) ships on Hyprland first; agent-first parity on every OS (named controls, window tools, clear errors); gliff code may be vendored (MIT). Research: [gliff and a cross-platform Agent surface](research/32-gliff-and-cross-platform.md). Windows target is Raja's real PC (no VM); real-session tests happen only when he gives access. Planned, not started (waiting on Raja's prerequisites):

- [Backend seam and conformance suite](issues/32-backend-seam-and-conformance-suite.md)
- [Hyprland / Omarchy backend](issues/33-hyprland-backend.md)
- [Windows backend: spike, then backend](issues/34-windows-backend.md)
- [Agent-first tools: windows, launch, clear errors](issues/35-agent-first-window-and-error-tools.md)
- [Session modes: mirror and private screen](issues/36-session-modes-mirror-and-private-screen.md)
- [Link quality from gliff](issues/37-link-quality-from-gliff.md) — includes 30
- [Trust, ops and distribution](issues/38-trust-ops-and-distribution.md)
- [Unattended / VPS Targets](issues/39-unattended-vps-targets.md) — research

## Roadmap (2026-11-05)

v0.1 — daily driver (second machine):
- [Triage the v0 issues Raja found](issues/14-triage-v0-issues-raja-found.md)
- [Keyboard lock: all input goes to the Target until F1](issues/25-viewer-keyboard-lock.md)
- [Move input emission to a dedicated thread](issues/15-input-on-dedicated-thread.md)
- [Token auth for the Viewer and MCP](issues/16-auth-token.md)
- [`gui-ssh connect <host>`](issues/17-connect-command.md)
- [`gui-ssh install`](issues/18-install-command.md)
- [Clipboard between operator, Agent, and Target](issues/19-clipboard.md) — research first
- [v0.1 success test: a week as a daily driver](issues/20-v01-success-test.md)

v0.2 — smarter Agent:
- [Accessibility tree tool (AT-SPI)](issues/21-accessibility-tree.md) — research first
- [`wait` tool](issues/22-wait-tool.md)
- [Show the Agent's actions in the Viewer](issues/23-viewer-action-overlay.md)
- [Setup-task benchmark](issues/24-setup-task-benchmark.md)
- [Action log: mask typed secrets, log `wait`](issues/26-action-log-masking-and-wait.md) — deferred, nice to have

v0.3 groundwork — trust and a faster link (from the latency research, `research/27-remote-latency.md`):
- [Watch-only Viewer](issues/28-watch-only-viewer.md)
- [Agent action audit log](issues/29-agent-action-audit-log.md)
- Action returns a settled screenshot; pipelined, adaptive Viewer frames (PRs #20, #21, no tickets)
- [Stream adapter never steps down on large frames](issues/30-stream-adapter-large-frames.md) — deferred with the latency work
- [Agent feedback gaps after an action](issues/31-agent-feedback-gaps.md)

Later, not yet ticketed: v0.3 help a friend's machine (Tailscale, then `gui-ssh share` relay with a code; kill switch, session recording; watch-only and the audit log are done); v1 open source (GNOME via the same portal, Hyprland via wlroots backend, packages, rename, demo video); H.264/WebCodecs stream; phone Viewer; "tell the agent" box in the Viewer; Windows.

Merged 2026-11-05 (PRs #7–#16): 15, 16, 17, 18, 22, 23, 25. Merged 2026-11-05 (PRs #18–#24): latency research (27), watch-only (28), audit log (29), action screenshot, pipelined/adaptive frames, clipboard (19), accessibility tools (21), benchmark harness (24). Open: 20 (Raja's week as daily driver), 14 triage, 24's first run (needs Raja's go-ahead), 31. Deferred: 26, 30, WebRTC/Tailscale transport, H.264.

## Not yet specified

- Takeover polish: physical-keyboard input on the Target, auto hand-back (v0 is "b for now").
- Multi-machine addressing beyond `gui-ssh connect <host>` (ticket 17).
- Distro packages (RPM/AUR) beyond the user-level installer in ticket 18.
- Path from personal tool to open-source release / product; YouTube demo.
- Session recording (video) of agent sessions.
- Rename (gui-ssh is a working name).
- The dropped Space Raja once saw in Google's search box was never reproduced (input thread and auth are now tickets 15, 16).

## Out of scope

- Remote Targets off the LAN (a friend's laptop) — next milestone after v0: Tailscale first, then a built-in outbound relay. See "Choose the prototype-v0 architecture".
- Agent-own hidden desktop (`kwin_wayland --virtual`) — Raja chose the live session only (2026-11-04).
- Windows targets — Raja: "Windows is later" (2026-11-04). Research already gathered stays in "Screen capture and input injection on Wayland/Hyprland (and Windows)".
- [Spike: wayvnc + noVNC on a Hyprland headless output](issues/08-spike-wayvnc-hyprland-headless.md) — v0 target is Fedora KDE, and wayvnc doesn't support KDE; Hyprland targets are a later effort.
