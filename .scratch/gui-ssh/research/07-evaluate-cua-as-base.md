# 07 - Evaluate trycua/cua as gui-ssh base

Date: 2026-11-04. Facts only; no decision. Sources via page fetch (summarized by a fetch tool; line-level quotes not independently checked). Unverified items marked [U].

## Component map
Source: https://github.com/trycua/cua (README table)

| Component | Path | Purpose | License | Platform |
|---|---|---|---|---|
| Cua Driver | libs/cua-driver | background computer-use for native apps/browsers; MCP server | MIT | macOS, Windows, Linux |
| cua SDK + CLI | libs/cua (Rust core; py/ts/swift) | sandboxes, runtimes, images, Spaces | MIT | not stated |
| cua-sandbox | libs/python/cua-sandbox | Python Sandbox/Image/Pool API | MIT | not stated |
| cua-spacesd | libs/cua-spacesd | in-sandbox daemon, port 3211 (processes, files, desktop, streaming, gRPC) | FSL-1.1-MIT | Spaces images |
| Cua Spaces (macOS app) | apps/cua-spaces-macos | menu bar, live streams, teleport, agent threads | FSL-1.1-MIT | macOS |
| Cua Spaces core + Tauri app | apps/cua-spaces | shared core | FSL-1.1-MIT | Linux, Windows |
| cua-bench | libs/cua-bench | benchmarks/RL envs | MIT | n/s |
| cua-driver-bench | libs/cua-driver-bench | benchmark | FSL-1.1-MIT (versions before 2026-10-11 were MIT) | n/s |
| Lume / Lumier | libs/lume, libs/lumier | local macOS/Linux VMs on Apple Silicon; Docker-ish wrapper | MIT | macOS Apple Silicon |
| CUA-S1 | libs/cua-s1 | small form-decision models | MIT source; model cards [U] | n/s |
| Kasm | libs/kasm | third-party component | MIT | n/s |
| cua-som | libs/python/som | optional | AGPL-3.0-or-later | n/s |
| cua-perception | separate signed install | optional extension | not MIT; AGPL-3.0 parts (OmniParser icon detector AGPL-3.0-only) | n/s |

Deprecated, no updates: cuabot (README says do not run, known security issues), cua-computer, cua-computer-server, cua-agent, cua-som (PyPI). Same README.
Driver README license note: https://raw.githubusercontent.com/trycua/cua/main/libs/cua-driver/README.md
Per-package LICENSE files were not opened; table is from README. [U]

## Remote Linux host
- Yes for the Driver (Linux listed) and for Spaces hosts. Linux machine connects via `cua host setup` (flags --name, --share desktop|spaces|both, --runner). Installs systemd user unit `cua-spacesd-host.service`; without systemd runs as plain process, not restarted on reboot. Linux hosts cannot run macOS Spaces. https://cua.ai/docs/spaces/guides/add-a-computer
- Network: outbound connection to cua.ai relay (no open ports), or skip relay with `--direct ip:port` (LAN, env token) or `--tailnet`. Direct/Tailscale needs "no account". Relay use counts against plan live sessions/remote hours. https://cua.ai/docs/spaces/concepts/how-spaces-works
- Headless Linux (no desktop session) allowed? Docs silent. [U]
- Cua Cloud (hosted) has ended; self-host or own AWS/GCP/Modal. Same page.

## Human view in a browser
- Docs do not describe a browser viewer. How-Spaces-works says cua-spacesd "streams the screen"; viewing is via the Cua Spaces app (macOS/Tauri on Linux/Windows). Add-a-computer mentions "from the app or web" for adding machines, so some web surface exists; whether it renders live desktops is not documented. [U]
- Multiplayer: shared desktop with separate cursors per README (Spaces feature). https://github.com/trycua/cua
- TS SDK is browser-capable and has `@trycua/cua/spaces`; viewer clients are FSL. README.

## Claude Code connection
`claude mcp add --transport stdio cua-driver -- cua-driver mcp` (local stdio MCP). Source: Driver README above. Stdio means the driver runs on the same host as Claude Code; remote use would need SSH-stdio wrapping or running Claude on the target [inference]. Connect-your-agent guide: https://cua.ai/docs/cua-driver/guides/connect-your-agent (not fetched).

## Wayland / Hyprland / Omarchy
- Hyprland: not mentioned in Driver Linux validation doc. https://raw.githubusercontent.com/trycua/cua/main/libs/cua-driver/docs/linux-desktop-validation.md
- GNOME/Mutter Wayland: accepted; input via portal/libei, capture via portal; needs Wayland user session + portal grant. KDE Plasma 6: observed only, no accepted matrix. Sway: CI only. Real Xorg: not yet validated (needs /dev/uinput). Same doc.
- Driver README says test runners exist for X11, Sway, niri, nested sessions (README, Driver). Hyprland uses wlroots-style protocols not xdg-desktop-portal RemoteDesktop by default (needs xdg-desktop-portal-hyprland; ScreenCast yes, input injection status [U]) [inference, unverified].
- Omarchy: README shows an Omarchy desktop demo/image in Spaces; add-a-computer page does not mention Omarchy. Linux/Omarchy images are Spaces images (VM/container), not necessarily the user's own live Hyprland session.

## Install footprint
Driver: `curl -fsSL https://cua.ai/driver/install.sh | bash` (binary; Rust "driver-rs" nightlies). Spaces/CLI: `curl -fsSL https://cua.ai/install.sh | sh` (README says macOS 26+; Linux via https://cua.ai/install). Python SDK `pip install cua`. Sizes not stated. [U] Curl-pipe-bash installers.

## Maturity (as of 2026-11-04)
- ~31.7k stars, 2.4k forks, 737 open issues, 665 PRs (snapshot). https://github.com/trycua/cua
- Very active: releases daily. Latest stable Cua Spaces v0.20.0 (03 Nov); v0.21.0-beta.3 (04 Nov); cua SDK 0.10.1; cua-spacesd 0.10.1; Driver nightly 0.38.1 (04 Nov); Lume nightly 0.6.2. https://github.com/trycua/cua/releases
- Churn: several packages deprecated; cuabot flagged insecure; license changes (bench to FSL on 2026-10-11).
- Spaces pricing: free individuals, Pro $18/mo, Teams $30/seat/mo. Relay is Cua-operated.

## License implications
- MIT parts (Driver, SDK, CLI, Lume): free for personal and commercial use, attribution only.
- FSL-1.1-MIT (Spaces, spacesd, driver-bench): source-available; use allowed except competing commercial use (standard FSL terms, from general knowledge, not fetched [U]); each release converts to MIT two years after release (README). Personal use fine. A product that offers a similar remote-desktop-for-agents service would likely be a competing use.
- AGPL (cua-som, cua-perception): optional; avoid in a sold product or isolate; network-service use triggers source disclosure.
- Relay/service terms for resale not checked. [U]

## Implications for gui-ssh
1. Driver (MIT) is the reusable piece: a ready MCP server (`cua-driver mcp`) for agent control on Linux; usable without Spaces.
2. Spaces (the human-viewing + multiplayer part) is FSL, app-centric, with an optional Cua-run relay; browser-tab viewing is undocumented, so a browser viewer likely still has to be built (or Tailscale + direct mode inspected).
3. Hyprland is unvalidated; supported Wayland path is GNOME portal/libei. Omarchy risk sits on input injection and capture under Hyprland; needs a hands-on test before relying on it.
4. Driver is local stdio, so Claude Code must run on (or SSH-tunnel to) the target host; fits "remote Linux" only with that wrapper.
5. Velocity and churn are high (deprecations, license changes within weeks): pinning versions matters; selling a product on FSL components carries competing-use risk.

## Sources
- https://github.com/trycua/cua ; /releases
- https://raw.githubusercontent.com/trycua/cua/main/libs/cua-driver/README.md
- https://raw.githubusercontent.com/trycua/cua/main/libs/cua-driver/docs/linux-desktop-validation.md
- https://cua.ai/docs ; /docs/spaces/concepts/how-spaces-works ; /docs/spaces/guides/add-a-computer
