# Pick gui-ssh's implementation language

Type: research
Status: resolved
Blocked by: —

## Question

Which language(s) best fit gui-ssh's components — a target-side daemon (screen capture, input injection, streaming to a browser, MCP server for agents), a browser viewer web page, and a small client/CLI — weighing Rust, TypeScript (Node/Bun/Deno), Go, and Python? Evidence wanted: maturity of official/major MCP SDKs per language; RFB/VNC, WebRTC, PipeWire/portal (D-Bus), libei, and uinput bindings; single-binary distribution to Fedora; how the leading projects in the earlier research are built; prototype speed vs long-term robustness. Facts and trade-offs; the pick is made in the architecture grilling.

## Answer

Findings: [research/10-implementation-language.md](../research/10-implementation-language.md). Facts only; the pick happens in "Choose the prototype-v0 architecture".
- MCP SDK is not a differentiator: TS, Python, Go, Rust (`rmcp`) are all Tier 1 and recently released.
- The viewer is TS/JS in every option (noVNC is JS). The real choice is the target-side daemon.
- Only Rust has typed bindings for the whole Wayland-native path (`ashpd` portal, `zbus`, `pipewire`, `reis` libei) — all 0.x, `reis` API unstable; no Rust VNC server crate. TS/Go/Python would hand-roll portal D-Bus or shell out to helper binaries (GStreamer, ydotool, KDE's own servers).
- WebRTC isn't needed for v0 (WebSocket stacks suffice), which removes Go's main edge (pion).
- Candidate shapes: Rust daemon + TS viewer; TS everywhere shelling out to existing KDE/system tools (fastest prototype, fragile); a thin Rust helper for portal/PipeWire/input under a TS MCP server + viewer.
Unverified: prior-art languages for Neko/wayvnc/KRdp/RustDesk/KasmVNC (GitHub API 403'd).
