# 32 — gliff (Omarchy 4.5) and a cross-platform Agent surface (research, 2026-11-05)

Question (Raja): read Omarchy 4.5's remote-desktop app, compare its architecture and direction with gui-ssh, say what to adopt. Then: ship Hyprland/Omarchy and Windows too, so the Agent can drive any PC.

Labels: **[M]** measured/observed on this machine, **[D]** from gliff's docs, **[I]** inferred, **[U]** unverified.

## 1. What gliff is

- Omarchy 4.5 adds `gliff` (PR omacom/omarchy#14712): a Hyprland-to-Hyprland remote desktop over SSH. Package `gliff 0.4.2` is in `omarchy-base.packages`; a migration installs it on upgrade. MIT, repo github.com/omacom/gliff (286 stars, 322 commits at read time). [M] `pacman -Qi gliff`, `/usr/share/omarchy/migrations/1791542175.sh`
- Two binaries: `gliff` (GTK4/libadwaita window on the client) and `gliff-server` (spawned by `ssh -T host gliff-server --stdio`). SSH is the only transport; the server opens no port. `--listen`/`--connect` are dev-only, unauthenticated. [D architecture.md]
- 12 Rust crates: `gliff-proto` (CBOR wire messages, AVC444 split/recombine CPU reference), `gliff-transport` (framing, clipboard engine, ssh spawn), `hypr-ipc`, `hypr-wl`, `hypr-capture`, `hypr-input`, `gliff-va` (libva), `gliff-vk` (Vulkan compute), `gliff-sw` (OpenH264 CPU fallback), `gliff-server`, `gliff`, `gliff-probe`. [D]
- Capture: Wayland `ext-image-copy-capture` into GBM dmabufs (no portal, no PipeWire). Input: Wayland virtual keyboard and virtual pointer; the client uploads its keymap; shortcuts are captured while the pointer is over the picture, `Shift+Esc` releases. [D]
- Video: Vulkan compute splits 4:4:4 into two 4:2:0 streams (AVC444), two VA-API H.264 encoders, lossless recombine on the client. CPU tier with OpenH264 when VA-API is absent (NVIDIA, VMs). [D]
- Rate control: link estimator (base RTT, mdev, BBR-style delivered rate), GCC-shaped controller (3 Mbit/s start, 0.85x cuts only after sustained queueing), 7-level ladder: 60, 30, 15 fps, then drop aux chroma, then 10 fps, then half resolution, 5 fps floor. Still screens are re-encoded up to 8 times to sharpen. Bytes-in-flight pacing, latest-frame-wins, one writer task with at most one queued frame. [D]
- Why not UDP: measured on Wi-Fi over Tailscale, TCP in SSH held 58 fps at 0.7-6.5% retransmits; on a 2.5 Mbit/s, 550 ms, 10%-loss link TCP gave 4.3 fps with seconds-long stalls. UDP is the documented later option for high-RTT lossy links only. [D]
- Clipboard: lazy and typed (mime-type offers, data on paste), 256 KiB chunks, 4 in flight, 32 MiB cap in memory, files streamed to a spool dir, loop guard, progress bar with cancel; `x-kde-passwordManagerHint` is not shared; `--no-clipboard` disables. Clipboard sharing trusts the host (it can request the clipboard without a local paste). [D README]
- Omarchy integration: the window follows the Omarchy theme; `remote-session` bar plugin (`/usr/share/omarchy/shell/plugins/services/remote-session/`) lists running `gliff-server` processes and re-probes on Hyprland's `screencast` event. [M]
- Features: tabs per machine, reconnect, `--output` mirror, `--headless` private output sized to the window and removed on disconnect, `gliff-probe all` doctor (PASS/FAIL). [D]
- No MCP, agent, accessibility, screenshot, or audit code appears in README, architecture, development docs or the 4.5 release notes. [D, I: source not read]
- Known gaps (theirs): no UDP, outputs above 4096 wide are downscaled (VCN H.264 limit), AV1 not built, NVIDIA has no GPU tier. [D]

## 2. Local observations [M]

`gliff-probe all` on this Omarchy box (Hyprland 0.56.2, RTX 5050 Laptop GPU):
- PASS: `ext_image_copy_capture_manager_v1`, `ext_output_image_capture_source_manager_v1`, `zwp_virtual_keyboard_manager_v1`, `zwlr_virtual_pointer_manager_v1`, `ext_data_control_manager_v1`, dmabuf capture buffers, Vulkan Video H.264 encode, VA-API H.264 decode. `zwlr_screencopy_manager_v1` v3 also present.
- FAIL: GPU round trip (`NV12 with modifier ... is not importable`); gliff falls back to its CPU pipeline.
- Hyprland has no portal RemoteDesktop (ticket 03), so the portal+EIS route used on KDE is unavailable here; virtual keyboard/pointer replace it.
- Omarchy ships `omarchy-windows-vm`; not used (Raja has a real Windows PC).

**Correction to research 03:** it recorded that Hyprland did not support `ext-image-copy-capture` (table for 0.52.1). On 0.56.2 it does, and gliff depends on it.

## 3. gliff vs gui-ssh

| | gliff | gui-ssh |
|---|---|---|
| User | a human at a window | a coding Agent, human watching |
| Targets | Hyprland only | KDE today; Hyprland and Windows planned |
| Capture / input | screencopy dmabuf / virtual kbd+pointer | portal PipeWire / EIS |
| Viewer | native GTK4 | web page in Chrome |
| Video | GPU H.264 4:4:4, adaptive ladder | JPEG over WebSocket, pipelined, adaptive steps |
| Transport | SSH stdio pipe | `ssh -L` to a localhost daemon, token auth |
| Agent surface | none | 17 MCP tools (settled screenshots, `wait`, a11y, clipboard) |
| Handoff | n/a | takeover/hand back, watch-only, overlay, audit log |

Direction: gliff optimises pixels for human eyes; gui-ssh optimises the control loop for an Agent. They barely overlap; gliff is not an Agent layer.

## 4. Adopt / not adopt

Adopt: Hyprland capture/input/ipc crates (vendor with MIT NOTICE, Raja OK'd reuse); `--headless` private output; link estimator + ladder + pacing + still-frame sharpening (ticket 37, also answers 30); lazy typed clipboard and file transfer (38); `probe`-style doctor (32, 38); bar indicator (38); OPR package (38).
Not adopt: GPU H.264 4:4:4 stack and the native client. They serve human text sharpness; the GPU path already fails on this NVIDIA box [M].

## 5. Unattended / VPS Targets (Raja's question)

Idea: can this run on a VPS if the user installs a GUI session? Yes in principle, tracked as ticket 39. Notes:
- A VPS has no monitor and usually no GPU. The compositor needs a virtual output and software rendering, with `wl_shm` capture and CPU JPEG, which is our current path. [I]
- Candidates: sway headless (`WLR_BACKENDS=headless`; sway supports `ext-image-copy-capture` per research 03), Hyprland headless backend [U on a VPS], KWin `--virtual` (ticket 09: screenshot-only, and ADR 0001 rejected it for the live-session Target; a VPS has no live session, so this needs revisiting).
- gliff benchmarks a nested Hyprland with `--video cpu` [D], so a CPU-only Wayland session is a tested shape for them. [I for VPS]
- The Agent needs a persistent user session (logind, `XDG_RUNTIME_DIR`, autologin or lingering) so the compositor survives SSH logout. [I]
- Windows VPS: Desktop Duplication needs an interactive session; behaviour when the RDP session disconnects is [U].
- Product note (Raja): users may use it mostly when first setting up a computer. That fits the setup-task benchmark (24); VPS and CI-style GUI testing would be the repeat-use case. Untested hypothesis.

## Sources

- https://github.com/omacom/gliff and its `docs/architecture.md`, `docs/development.md`, `docs/hardware-quirks.md`
- https://newreleases.io/project/github/omacom/omarchy/release/v4.5.0-rc3
- Local: `/usr/share/doc/gliff/README.md`, `/usr/share/omarchy/shell/plugins/services/remote-session/`, `gliff-probe all`
- Research 03, 09; ADR 0001
