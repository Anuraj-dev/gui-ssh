# Inventory the Fedora KDE laptop's desktop stack

Type: task (AFK)
Status: resolved
Blocked by: 11

## Question

Read-only over SSH: Fedora release, Plasma/KWin version, session type (Wayland/X11), installed portal backends and their interfaces (`/usr/share/xdg-desktop-portal/portals/*.portal`), whether KRdp/krfb/libei/ydotool/pipewire are installed, GPU and driver, `/dev/uinput` permissions and user groups, Claude Code version, network (Tailscale?). Record facts in the answer; change nothing.

## Answer

Collected read-only over SSH on 2026-11-04 (alias `fedora-kde` → 192.168.0.108, user `raja`, key `~/.ssh/id_ed25519_server_192_168_0_108`; set up in Raja's `~/.ssh/config`).

- **OS:** Fedora 43 KDE Plasma Desktop Edition, kernel 7.0.10-101.fc43. **Plasma / KWin 6.6.5.** A **Wayland** session is active on seat0 (session 7, `Desktop=KDE`). There's no Plasma X11 session (`kwin-x11` and `plasma-workspace-x11` aren't installed).
- **Portal:** `kde.portal` implements **RemoteDesktop, ScreenCast, InputCapture, Clipboard**, Screenshot and more. xdg-desktop-portal 1.20.4, xdg-desktop-portal-kde 6.6.5. PermissionStore table `kde-authorized` is empty. Table `remote-desktop` already holds 4 entries (earlier grants or restore data; contents not inspected).
- **Already installed:** krdp 6.6.5 (user service `app-org.kde.krdpserver` is **inactive**), krfb 25.12.3, libei 1.5.0, pipewire 1.4.11 + wireplumber 0.5.14 (running), ydotool 1.0.4, freerdp 3.26.0, gstreamer1 1.26.11, spectacle 6.6.5, at-spi2-core 2.58.5. **Missing:** x11vnc, xdotool.
- **Toolchains:** node 22.22.2, python 3.14.5, rust/cargo 1.96.1, go 1.25.12. Docker in use (user in `docker` group).
- **GPU:** AMD Lucienne iGPU (`amdgpu`), so the NVIDIA caveats don't apply here. Displays: eDP-1 connected, HDMI-A-1 disconnected.
- **uinput:** `/dev/uinput` is `root:root 0600`, and raja is **not** in the `input` group. ydotool would need a udev rule/group or root.
- **Agents:** Claude Code 2.1.318 at `~/.local/bin/claude` (only on PATH in login shells: use `bash -lc` or the full path over SSH); codex at `/usr/local/bin/codex`.
- **Access:** sshd enabled; sudo **needs a password** (Raja allows sudo); no Tailscale; Wi-Fi `wlo1` 192.168.0.108/24.
- **Hardware:** 12 CPU threads, 14 GiB RAM, on AC power.
- **Note:** the installed krdp is 6.6.5, but "Screen capture and input on Fedora KDE Plasma 6" lists 6.7.5 for F43. Either updates are pending on the laptop or the research table is off.
