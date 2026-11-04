# 0001 — Own Rust daemon on the live KDE session

Status: accepted (2026-11-04)

## Context

v0 lets a coding agent drive Raja's Fedora KDE (Plasma 6, Wayland) laptop while Raja watches and takes over from a Chrome tab. Off-the-shelf options exist: KRdp→Guacamole, krfb→noVNC, and an agent-only `kwin_wayland --virtual` desktop (kwin-mcp).

## Decision

gui-ssh is its own daemon on the Target, written in Rust. It opens one portal RemoteDesktop+ScreenCast session on the live Plasma desktop, reads frames from PipeWire, injects input through EIS (libei), and serves both the Viewer (JPEG over WebSocket) and the Agent surface (MCP over Streamable HTTP) from that one session, on localhost only.

## Why

- One capture feeds both Viewer and Agent, so human and agent see the same frame and takeover is enforced in one place.
- KRdp asks for consent on every connection and pulls in Guacamole's Java/Docker stack; krfb is unreliable on Wayland.
- The agent-own virtual desktop is screenshot-only and doesn't contain the user's apps.
- Rust is the only language with typed bindings for the portal (ashpd/zbus), PipeWire, and libei (reis); TypeScript/Node has none. The crates are 0.x, so expect churn.

## Consequences

- We own the capture/input/encoding code instead of configuring existing servers.
- Portal consent: pre-granted on Raja's own laptop; kept as a real prompt on anyone else's.
- The Viewer stays a TypeScript web page; streaming may move to WebRTC when off-LAN access lands.
