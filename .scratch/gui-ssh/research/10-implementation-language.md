# 10 - Implementation language for gui-ssh

Date: 2026-11-04. Facts and trade-offs only; no pick (made in architecture grilling).
Method: crates.io JSON API, npm registry, PyPI, pkg.go.dev, GitHub pages via a summarizing fetcher. GitHub REST API partly returned 403 (rate limit), so several release dates and all repo language breakdowns were NOT obtained. [U] = unverified (from background knowledge or not shown by the fetcher). Version/date figures are "as of fetch".

## 1. MCP SDK status (official, modelcontextprotocol org)

Source: https://modelcontextprotocol.io/docs/sdk (tier table) and https://modelcontextprotocol.io/community/sdk-tiers.md

| Language | Repo | Tier | Latest seen |
|---|---|---|---|
| TypeScript | https://github.com/modelcontextprotocol/typescript-sdk | 1 | npm `@modelcontextprotocol/sdk` latest 1.32.2 (https://registry.npmjs.org/@modelcontextprotocol/sdk); publish date not shown |
| Python | https://github.com/modelcontextprotocol/python-sdk | 1 | v2.3.0, 2026-10-02 (GitHub API) |
| Go | https://github.com/modelcontextprotocol/go-sdk | 1 | v1.8.0, 2026-09-14 (GitHub API) |
| Rust | https://github.com/modelcontextprotocol/rust-sdk | 1 | `rmcp` 3.8.0, 2026-10-26; 44.7M downloads (https://crates.io/crates/rmcp) |

All four candidate languages have a Tier 1 official SDK. MCP SDK maturity is therefore not a differentiator. Each SDK adopts protocol revisions on its own schedule (docs page above); which spec revision each supports was not checked.

## 2. Component x language matrix

Download counts are all-time crates.io figures where given. "Maturity" is my reading of version/recency/downloads, not a quality test.

### 2a. RFB / VNC (client to a VNC server, or server)

| | Library | Maturity / note | Link |
|---|---|---|---|
| Rust | `vnc-rs` 0.6.0 (async RFB client) | updated 2026-09-21, 2.4M dl | https://crates.io/crates/vnc-rs |
| Rust | `vnc` 0.4.0 | stale since 2016 | https://crates.io/crates/vnc |
| Rust | VNC server lib | none seen in search; only app-specific `ferroui-headless-vnc` | https://crates.io/crates/ferroui-headless-vnc |
| TS | noVNC `RFB` class (browser JS) | v1.7.0, 2026-04-28 (research 01); browser-side client, ESM | https://github.com/novnc/noVNC |
| TS | Node RFB client libs | not searched [U] | - |
| Go | `mitchellh/go-vnc` | last commit 2015, client only | https://pkg.go.dev/github.com/mitchellh/go-vnc |
| Python | `vncdotool` / `asyncvnc` | not fetched [U] | - |

### 2b. WebRTC (daemon to browser)

| | Library | Maturity / note | Link |
|---|---|---|---|
| Rust | `webrtc` (webrtc-rs) 0.21.1 | updated 2026-10-11, 9.0M dl | https://crates.io/crates/webrtc |
| TS | `werift` 0.26.0 "WebRTC implementation for TypeScript (Node.js)" | pre-1.0; pure TS | https://registry.npmjs.org/werift/latest |
| TS | `node-datachannel`, `wrtc` (native bindings) | not fetched [U] | - |
| Go | `pion/webrtc` v4 (v4.2.26 shown, 2026-10-28; newer exists) | "pure Go implementation of the WebRTC API"; the basis of Neko-style stacks [U on Neko internals] | https://pkg.go.dev/github.com/pion/webrtc/v4 |
| Python | `aiortc` 1.15.0 "WebRTC and ORTC" | mature, asyncio | https://pypi.org/project/aiortc/ |

Note: WebRTC video needs an encoder (H.264/VP8/AV1). None of these libs encode; the daemon needs GStreamer/ffmpeg/hw-encode regardless of language [inference]. Selkies defaults to WebSockets, WebRTC opt-in (research 01), so WebRTC is optional for v0.

### 2c. D-Bus + xdg-desktop-portal (ScreenCast, RemoteDesktop)

| | Library | Maturity / note | Link |
|---|---|---|---|
| Rust | `zbus` 6.2.1 (107M dl, updated 2026-11-01) | pure-Rust async D-Bus | https://crates.io/crates/zbus |
| Rust | `ashpd` 0.13.13 (19.7M dl, 2026-07-17) | typed xdg-desktop-portal wrappers (ScreenCast/RemoteDesktop/Input Capture [U on exact list]) | https://crates.io/crates/ashpd |
| TS | `dbus-next` 0.10.2; no portal wrapper seen | generic D-Bus only; last version stale-looking [U on date] | https://registry.npmjs.org/dbus-next/latest |
| Go | `godbus/dbus/v5` v5.2.4 (2026-10-13) | no portal wrapper checked | https://pkg.go.dev/github.com/godbus/dbus/v5 |
| Python | `dbus-fast` 5.2.0 ("faster dbus-next") | generic D-Bus; portal wrapper not checked | https://pypi.org/project/dbus-fast/ |

Portal RemoteDesktop gives both capture and input (per research 03/07 context); Rust has the only dedicated typed portal crate found.

### 2d. libei / input injection

| | Library | Maturity / note | Link |
|---|---|---|---|
| Rust | `reis` 0.7.1 (460k dl, 2026-07-30), libei+EIS in pure Rust | README: API "subject to change", some upstream validation missing | https://github.com/ids1024/reis ; https://crates.io/crates/reis |
| Rust | `evdev` 0.13.2 (2.3M dl, last update 2025-09-15) | evdev interface; uinput virtual device support not stated by fetched page [U] | https://crates.io/crates/evdev |
| Rust | `uinput` 0.1.3 (2018, stale); `uinput-tokio` 0.1.36 (2024) | thin wrappers | https://crates.io/crates/uinput |
| TS / Go / Python | libei: no binding found/searched (not found). Python `python-libevdev` is the known uinput route [U; PyPI lookup 404'd]. Alternative in any language: shell out to `ydotool`/`wtype`/`dotool` or write `/dev/uinput` via ioctl [inference] | - | - |

### 2e. PipeWire capture

| | Library | Maturity / note | Link |
|---|---|---|---|
| Rust | `pipewire` 0.10.1 (3.3M dl, 2026-08-19) | official-ish bindings (pipewire-rs) [U on ownership] | https://crates.io/crates/pipewire |
| TS / Go / Python | no native binding checked. Common path: GStreamer `pipewiresrc` pipeline via `gst-launch`/PyGObject/gstreamer bindings, or FFmpeg [inference] | - | - |

### 2f. Net matrix summary

- Rust: only language with a full native chain for the portal path (zbus, ashpd, pipewire, reis) plus webrtc-rs and rmcp. Weakest: no VNC server lib; libs are 0.x.
- Go: strongest WebRTC (pion) and a Tier 1 SDK; D-Bus generic only; no libei/PipeWire binding found; cgo needed for PipeWire/GStreamer [inference].
- TypeScript: best browser-viewer story (noVNC is JS, viewer is TS regardless); daemon-side bindings thin (generic D-Bus, werift pre-1.0, no libei/PipeWire).
- Python: aiortc + dbus-fast + PyGObject/GStreamer are workable; Selkies uses Python [U] (README lists a pip package, research 01).

## 3. Distribution on Fedora

Facts from sources where cited; the rest is inference.

| Language | Story |
|---|---|
| Rust | `cargo build --release` yields one binary, dynamic against glibc; PipeWire crate links libpipewire (needs `pipewire-devel` at build, runtime lib present on Fedora KDE). Can ship via `cargo install`, GitHub release binary, or Fedora RPM (`cargo-rpm`/`rust2rpm` tooling [U]). Cross-compile from another distro is non-trivial with libpipewire. |
| Go | Static binary easiest if no cgo (pion, godbus are pure Go); PipeWire/GStreamer require cgo [inference]. `go install` or release binary. |
| TypeScript | Needs a runtime. Node/Deno/Bun can compile to a single executable (Node SEA, `deno compile`, `bun build --compile`) [U, not fetched]; native addons (node-datachannel, PipeWire) complicate it. Fedora ships `nodejs` RPM. |
| Python | Fedora ships python3 and `python3-dbus-fast`-style RPMs [U]; pip/pipx or uv install; Selkies precedent: pip + .deb/.rpm + AppImage (research 01, https://github.com/selkies-project/selkies). GStreamer via `python3-gobject` is already in Fedora KDE [U]. |

All options work as a systemd user service (research 07: Cua's host setup installs a systemd user unit, https://cua.ai/docs/spaces/guides/add-a-computer).

## 4. Prior art by language

Repo language breakdowns could not be read (GitHub 403 / empty Languages sections in the fetch). Entries are from READMEs fetched or background knowledge and flagged.

| Project | Language | Evidence |
|---|---|---|
| noVNC | JavaScript (browser client) | README: JS client; research 01 https://github.com/novnc/noVNC |
| websockify | Python (+ other ports) | research 01 (small Python proxy) |
| Selkies | Python backend + JS web client | pip package per README https://github.com/selkies-project/selkies ; Python 3.9+ (research 01); full split [U] |
| Neko | Go server, Vue/TS client [U] | README fetched did not show languages; https://github.com/m1k1o/neko |
| wayvnc | C [U] | README confirms wlroots-only (no GNOME/KDE), https://github.com/any1/wayvnc |
| KRdp | C++/Qt (KDE) [U] | README lists FreeRDP clients only, https://github.com/KDE/krdp |
| RustDesk | Rust core + Flutter UI [U] | https://github.com/rustdesk/rustdesk |
| Cua Driver | not verified; Cua SDK has "Rust core; py/ts/swift" (research 07), Spaces app is Tauri (Rust + web) | https://github.com/trycua/cua |
| KasmVNC | C/C++ (TigerVNC fork) [U] | research 01 |

Reading: capture/streaming servers are mostly C/C++/Rust/Go; web clients are JS/TS; Python appears in glue (websockify, Selkies).

## 5. Mixed options

1. Rust daemon + TS web viewer. Daemon: rmcp, ashpd/zbus (portal), reis (input), pipewire, webrtc-rs; talks to viewer over WebSocket/WebRTC. Viewer: TS page (own canvas/`<video>`, or noVNC). Fits the "viewer is web, daemon is native" split in AGENTS.md. Cost: two toolchains, shared message types need codegen (e.g. ts-rs/specta [U]) or JSON schema.
2. TS everywhere shelling out. TS MCP server (Tier 1 SDK) + viewer; daemon work delegated to existing tools: `wayvnc`-class VNC servers do not support KDE (README), so use KDE-native RDP/VNC (`krdpserver`) or `ydotool`/portal helper binaries, `gst-launch` for PipeWire. Fastest prototype; fragile process management, and Fedora Plasma Wayland lacks a ready attach-to-session VNC server (research 01/03) [inference].
3. Rust (or Go) native binary doing only the portal/PipeWire/input part, exposing a small local socket; TS MCP server + viewer on top. Limits the Rust surface to the hardest bindings.
4. Python daemon (dbus-fast + GStreamer/aiortc) + JS viewer: Selkies-shaped; quick, but distribution and long-term typing are the weak points [inference].
5. Cua-as-base (research 07) keeps Rust/Python/TS mix; not language-driven.

## 6. Implications

1. MCP SDK is a non-factor: Rust, TS, Go, Python all Tier 1 and released within the last ~2 months (sections 1).
2. Only Rust has typed, maintained bindings for the whole Wayland-native path (ashpd, zbus, pipewire, reis). In TS/Go/Python the portal ScreenCast/RemoteDesktop handshake must be written by hand over generic D-Bus, or delegated to GStreamer/helper binaries.
3. The browser viewer is TS/JS in every option (noVNC is JS); the real choice is the daemon language and whether MCP tools live in it or in a separate TS process.
4. The Rust libs that matter are 0.x (`reis` explicitly "subject to change", `evdev` last updated 2025-09, no VNC-server crate); expect API churn and some raw-ioctl work for uinput.
5. WebRTC is not required for v0 (Selkies and noVNC both use WebSockets); dropping it removes the strongest Go advantage (pion) from the decision.

## Sources

- https://modelcontextprotocol.io/docs/sdk
- https://github.com/modelcontextprotocol/{typescript,python,go,rust}-sdk (releases via api.github.com/repos/modelcontextprotocol/{go,rust,python}-sdk/releases/latest)
- https://registry.npmjs.org/@modelcontextprotocol/sdk ; https://registry.npmjs.org/werift/latest ; https://registry.npmjs.org/dbus-next/latest
- https://crates.io/api/v1/crates (queries: reis, ashpd, webrtc, pipewire, vnc, uinput; crates rmcp, zbus, evdev)
- https://pypi.org/pypi/dbus-fast/json ; https://pypi.org/pypi/aiortc/json
- https://pkg.go.dev/github.com/pion/webrtc/v4 ; /godbus/dbus/v5 ; /mitchellh/go-vnc
- https://github.com/ids1024/reis ; https://github.com/any1/wayvnc ; https://github.com/selkies-project/selkies ; https://github.com/m1k1o/neko ; https://github.com/trycua/cua ; https://github.com/KDE/krdp ; https://github.com/rustdesk/rustdesk
- Earlier notes: research/01, 02, 07 in this folder.
