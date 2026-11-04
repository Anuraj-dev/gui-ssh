# 01 — Open-source stacks that stream a Linux GUI into a browser

Checked: 2026-11-04. Release dates/licenses come from the GitHub REST API (`api.github.com/repos/<r>/releases/latest`, `/repos/<r>` spdx_id); feature claims come from each project's README (WebFetch summaries of the GitHub pages). "unverified" = not found in the sources fetched; it does not mean the feature is absent.

## Comparison table

| Project | Transport | X11 / Wayland | Attach vs headless | Latency notes | Clipboard / audio / resize | License | Last release | Install footprint | Embed / API |
|---|---|---|---|---|---|---|---|---|---|
| noVNC + websockify | RFB over WebSocket; websockify bridges WS to TCP for servers lacking WS | Whatever the VNC server provides (client is protocol-only) | Either; depends on the VNC backend | No numbers published (unverified) | Clipboard w/ Unicode; scaling/clip/resize; audio not mentioned | MPL-2.0 mainly (API reports NOASSERTION, mixed components); websockify LGPL-3.0 | noVNC v1.7.0 (2026-04-28); websockify v0.13.0 (2025-02-12) | Static JS + small Python proxy; no build | README links separate docs for embedding the app and the JS library (EMBEDDING.md, API.md) |
| KasmVNC | Non-RFB, browser-only (breaks legacy VNC clients); WebSocket, optional WebRTC UDP, WebCodecs H.264/H.265/AV1 listed | Xorg display (`:1`); Wayland not mentioned | Starts its own X server via `vncserver` (headless/virtual); attaching to an existing desktop not stated (unverified) | WebCodecs + optional WebRTC UDP listed; no numbers | Binary clipboard (text/images, Chromium browsers) with DLP controls; `allow_resize` default on; audio and file transfer not mentioned on README | GPL-2.0 | v1.5.2 (2026-10-24) | .deb for Debian/Ubuntu/Kali, .rpm Oracle 8; other RPMs not released; SSL on by default | Web API to control/query server, multi-user perms (wiki, not read) |
| Selkies (selkies-project/selkies) | WebSockets by default; WebRTC opt-in | README: "Linux X11 and Wayland" (detail unverified) | Both: native packages attach to an existing display/sound server; AppImage / `selkies session` start missing display/sound; Docker image bundles desktop | Goal stated: >=60 fps at Full HD, zero-copy rendering; no measurements | Two-way clipboard (text/images), audio, mic and webcam; resize not mentioned | MPL-2.0 (GPL third-party parts noted in docs) | 2.2.1 (2026-11-04) | pip (Python 3.9+), .deb/.rpm/.apk/Arch/AppImage, Docker (`--shm-size=2g`); GPU optional | README points to docs + Settings Reference; no API described |
| Xpra (HTML5 client) | Single TCP port multiplexes SSL, SSH, HTTP/WebSocket, RFB; HTML5 client built into server | X11 ("persistent remote applications for X11"); Wayland not mentioned | All three: seamless apps, `shadow` an existing desktop, or new desktop session; reconnect without losing state | No numbers in README | Clipboard + audio in/out forwarded; DPI honored; resize not explicitly mentioned | GPL-2.0-or-later | v6.5.5 (2026-10-12) | Signed RPM/DEB, Windows, macOS; or `setup.py install` | HTML5 client code in separate repo; server-side control API not read (unverified) |
| Neko (m1k1o) | WebRTC | X11 implied ("your X server"); Wayland not mentioned | Docker default, but "does not need to run in a container" and can attach to an existing X server; headless not addressed | WebRTC, no numbers | Audio built in; clipboard/resize not mentioned on README | Apache-2.0 | v3.2.0 (2026-10-15) | Per-browser Docker images, docker-compose; sizes not stated | Embed in web app; neko-rooms API; docs at neko.m1k1o.net (not read) |
| Apache Guacamole | Custom text-based Guacamole protocol; guacd proxies RDP (FreeRDP), VNC (libvncserver), SSH, telnet | Via backend (VNC/RDP server) | Attaches to whatever VNC/RDP server you point it at | No numbers | PulseAudio audio for VNC; SFTP file transfer (VNC/RDP); WebP compression optional; clipboard/resize not stated on server README | Apache-2.0 | guacamole-server 1.6.0 (tag; GitHub "releases" API empty) | Build from source (Cairo, libjpeg, libpng, UUID + optional libs); needs separate Java web app (guacamole-client, not read) | Guacamole JS client API + libguac C API; embed details not on server README |
| RustDesk | Own protocol; self-hosted rendezvous/relay servers | Wayland "experimentally supported ... with some limitations" (old FAQ, 1.2 nightly) | Attach (remote-control a running desktop) | No numbers | Not read | AGPL-3.0 | 1.5.1 (2026-11-01) | Native client per OS + hbbs/hbbr servers | Browser client: FAQ mentions only a Pro web *console* for server admin, not a remote-control web client; no open-source web client confirmed (unverified) |
| Sunshine + Moonlight-web | Sunshine = GameStream-compatible host (Moonlight protocol); browser needs a bridge | Sunshine X11/Wayland support not verified here | Attach to the live session | No numbers | Not read | Sunshine GPL-3.0; moonlight-web-stream GPL-3.0 (API) | Sunshine v2026.914.233613 (2026-09-15); moonlight-web: community forks only (MrCreativ3001/moonlight-web-stream pushed 2026-11-01; no release checked) | Sunshine native pkg + web bridge | Moonlight-web is third-party, not official (unverified details) |
| TigerVNC (backend) | RFB | Xvnc (own X server) and x0vncserver (shares existing X display) | Both (per project design; README not fetched, unverified) | RFB; no numbers | n/a | GPL-2.0 | v1.16.2 (2026-03-26) | Distro packages | none; pair with noVNC |
| x11vnc (backend) | RFB | X11 only | Attach to existing X display (by design; unverified here) | RFB | n/a | GPL-2.0 | 0.9.17 (2025-05-01) | Distro packages | none; pair with noVNC |
| wayvnc (backend) | RFB | wlroots compositors only; GNOME, KDE, Weston "not supported" | Attaches to running Wayland session; session may be headless | RFB | not read | ISC | v0.10.2 (2026-09-25) | Build with meson; wlroots-based | none; pair with noVNC |

## Implications for gui-ssh

- **Wayland is the sharpest split.** Only Selkies (README claim) and wayvnc (wlroots only) are documented as Wayland-capable here; KasmVNC, Xpra and Neko READMEs mention only X11. Raja's host is Hyprland (wlroots-based), so wayvnc + noVNC is a documented path there; GNOME/KDE hosts are explicitly excluded by wayvnc. Whether Xpra/KasmVNC/Neko work on Wayland is unverified, not disproven.
- **"Attach to my real session" vs "headless virtual desktop" decides the stack.** Xpra (`shadow`), Selkies (native packages), wayvnc, x11vnc and x0vncserver attach; KasmVNC and Neko-in-Docker lean toward their own virtual display. Agents driving a dedicated headless display and Raja watching the same display needs a shared-session mode (Xpra shadow/seamless, or multiple VNC viewers) to be confirmed.
- **Agent control is a separate layer from streaming.** None of the READMEs fetched describe a programmatic input/screenshot API for agents; KasmVNC has a control web API and Neko has neko-rooms, but both are admin/session APIs (unverified for input). Agents would likely use the display server directly (xdotool/ydotool, screenshots) alongside the browser stream; this research did not verify those tools.
- **Maintenance is healthy across the board** (all candidates pushed within ~3 weeks of 2026-11-04). The outliers are x11vnc (last release 2025-05-01) and websockify (2025-02-12), which are stable but slow-moving; Guacamole needs a Java client tier on top of guacd.
- **Licensing to flag:** KasmVNC and Xpra are GPL-2.0, RustDesk AGPL-3.0, Sunshine GPL-3.0 (matters only if gui-ssh distributes a derivative); noVNC (MPL-2.0), Selkies (MPL-2.0), Neko and Guacamole (Apache-2.0) are the permissive-leaning options for embedding.

## Not found / unverified

- No project published latency/bandwidth measurements in the READMEs fetched; any comparative numbers need a benchmark or third-party source.
- RustDesk open-source browser client, Sunshine Wayland support, Xpra/Neko/KasmVNC Wayland support, Xpra/Neko resize behavior, Guacamole clipboard: not confirmed.
- Docs sites (neko.m1k1o.net, KasmVNC wiki, Selkies docs, Xpra docs, Guacamole manual) were not read.

## Sources

- noVNC: https://github.com/novnc/noVNC ; API: https://api.github.com/repos/novnc/noVNC/releases/latest
- websockify: https://api.github.com/repos/novnc/websockify/releases/latest
- KasmVNC: https://github.com/kasmtech/KasmVNC ; https://api.github.com/repos/kasmtech/KasmVNC/releases/latest
- Selkies: https://github.com/selkies-project/selkies ; https://raw.githubusercontent.com/selkies-project/selkies/main/README.md ; https://api.github.com/repos/selkies-project/selkies/releases/latest
- Xpra: https://github.com/Xpra-org/xpra ; https://api.github.com/repos/Xpra-org/xpra/releases/latest
- Neko: https://github.com/m1k1o/neko ; https://api.github.com/repos/m1k1o/neko/releases/latest
- Guacamole server: https://github.com/apache/guacamole-server ; https://api.github.com/repos/apache/guacamole-server/tags
- RustDesk: https://github.com/rustdesk/rustdesk/wiki/FAQ ; https://api.github.com/repos/rustdesk/rustdesk/releases/latest
- Sunshine: https://api.github.com/repos/LizardByte/Sunshine/releases/latest
- Moonlight-web (search): https://api.github.com/search/repositories?q=moonlight-web&sort=stars
- TigerVNC: https://api.github.com/repos/TigerVNC/tigervnc/releases/latest
- x11vnc: https://api.github.com/repos/LibVNC/x11vnc/releases/latest
- wayvnc: https://raw.githubusercontent.com/any1/wayvnc/master/README.md ; https://api.github.com/repos/any1/wayvnc/releases/latest
