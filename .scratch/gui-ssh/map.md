# Map: gui-ssh

Label: wayfinder:map

## Destination

**Prototype v0 running:** a coding agent (Claude Code) drives the live desktop of Raja's Fedora KDE laptop through an MCP agent surface, while Raja watches — and can take over — the same desktop from a web page in Chrome. Linux only. Locked 2026-11-04 by destination grilling.

## Notes

- **Override of "plan, don't do":** this map carries execution through prototype v0. Once the v0 spec is decided, the build ticket runs via the `ship` skill (try stage). Polishing toward a product is a later effort.
- **Agent-first:** the agent is the primary user; the human watches and takes over.
- **Target for v0:** Raja's second laptop, Fedora KDE (Plasma), reached over SSH as `ssh fedora-kde`. It has Claude Code installed (`~/.local/bin/claude`) and can be prompted over SSH. Raja's own Omarchy/Hyprland machine is the client side, not the v0 target.
- **"Browser" means a web page in Chrome** — no custom browser or native app on the viewer side.
- **Code rules:** modular, no god files (see `AGENTS.md`). Implementation language is an open decision (see "Pick gui-ssh's implementation language").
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

## Not yet specified

- Human + agent co-control details: who holds input, handoff/takeover UX, watch-only, conflicts when both act.
- Where the agent runs: on the target (Claude on the Fedora laptop, local MCP) vs on Raja's machine (remote MCP over the tunnel) — likely settled inside the architecture ticket, may split out.
- Multi-machine and "ssh host"-style addressing / CLI UX (`gui-ssh user@host`).
- Install footprint and packaging on the target (single binary, RPM, systemd user unit).
- Path from personal tool to open-source release / product; YouTube demo.
- Session recording / audit log of agent actions.
- Rename (gui-ssh is a working name).

## Out of scope

- Windows targets — Raja: "Windows is later" (2026-11-04). Research already gathered stays in "Screen capture and input injection on Wayland/Hyprland (and Windows)".
- [Spike: wayvnc + noVNC on a Hyprland headless output](issues/08-spike-wayvnc-hyprland-headless.md) — v0 target is Fedora KDE, and wayvnc doesn't support KDE; Hyprland targets are a later effort.
