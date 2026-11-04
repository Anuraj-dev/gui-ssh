# Choose the prototype-v0 architecture

Type: grilling
Status: resolved
Blocked by: 01, 02, 03, 04, 07, 09, 10, 12

## Question

Given the research, which stack goes into prototype v0: target display (Raja's live Plasma session vs an agent-own `kwin_wayland --virtual` desktop), streaming/viewer stack, agent control interface (browser-driven vs MCP vs both on one session), and connectivity? What do we build vs reuse?

## Answer

Grilled with Raja 2026-11-04. Rationale for the hard-to-reverse parts: [ADR 0001](../../../docs/adr/0001-own-rust-daemon-on-live-kde-session.md).

Raja's choices:

- **Target display:** Raja's live Plasma session on `fedora-kde`, via the KDE portal (RemoteDesktop + ScreenCast → PipeWire frames + EIS input). The agent-own `kwin_wayland --virtual` desktop is dropped, not deferred.
- **Where the Agent runs:** anywhere. The daemon serves MCP over Streamable HTTP on the Target's localhost, so Claude Code works on the laptop itself or on Raja's Omarchy machine through `ssh -L`. The demo uses Omarchy.
- **Agent control:** MCP only (screenshot, zoom, click, type, key, scroll; Anthropic computer-use action names). gui-ssh owns screenshot↔screen coordinate scaling. The Agent never drives the Viewer page.
- **Connectivity:** `ssh -L` on the LAN. The daemon binds localhost only; no auth layer of its own.
- **Remote machines (a friend's laptop off-LAN):** not v0. Next milestone: Tailscale first (zero code), then a built-in outbound relay (`gui-ssh share` → code) if it becomes a product. On someone else's machine the portal consent dialog stays, as their consent.
- **Takeover:** the human's first input in the Viewer takes control automatically. While the human holds control, Agent input tools are refused with "human has control"; screenshots still work. A **Hand back** button returns control. Input from the Target's physical keyboard/mouse is not tracked in v0. ("b for now" — may be revisited.)

Derived (Raja did not object):

- **Build our own daemon**, not KRdp+Guacamole / krfb+noVNC: one capture feeds both the Viewer and the Agent's screenshots.
- **Language:** Rust daemon (ashpd, pipewire, reis, rmcp) + TypeScript Viewer page.
- **Viewer stream:** JPEG frames over WebSocket for v0; WebRTC/H.264 only when off-LAN use needs it.
- **Consent dialog on Raja's laptop:** pre-grant gui-ssh once in the PermissionStore on `fedora-kde`.
- **Lock screen:** v0 assumes the Target stays unlocked; auto-lock/sleep disabled on `fedora-kde` during testing (reversible).
- **Layout:** Cargo workspace of small crates (capture, input, mcp, server) + `web/` for the Viewer. No god files.
- **Delivery:** once v0 is specced, a worker agent builds it; the map's driver session stays the maintainer that owns context, review, integration, and the real-laptop gate.
