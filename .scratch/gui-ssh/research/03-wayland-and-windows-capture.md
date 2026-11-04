# 03 - Wayland/Hyprland and Windows capture + input (research, 2026-11-04)

Facts only; no pick. Items marked [UNVERIFIED] were not confirmed from a primary page in this pass (several wiki/gitlab fetches 404'd or hit bot-walls).

## 1. Live Hyprland session: capture + input

Capture paths
- wlr-screencopy-unstable-v1: Hyprland supports it (v3); GNOME Mutter and KWin do not. Protocol is marked deprecated in favour of ext-image-copy-capture-v1. https://wayland.app/protocols/wlr-screencopy-unstable-v1
- ext-image-copy-capture-v1 (+ ext-image-capture-source-v1): staging protocol; the wayland.app table (Hyprland 0.52.1 row) shows Hyprland NOT supporting it, and not the output/toplevel source managers either. Supported: Sway 1.11, COSMIC, labwc, river, Mir, Jay, phoc, Treeland. https://wayland.app/protocols/ext-image-copy-capture-v1 , https://wayland.app/protocols/ext-image-capture-source-v1 . (Table is for 0.52.1; local is 0.56.2, so re-check on current Hyprland [UNVERIFIED for 0.56].)
- xdg-desktop-portal ScreenCast + PipeWire: Hyprland's backend is xdg-desktop-portal-hyprland (XDPH). Needs a human to pick a source via the picker unless a restore token is stored (see section 4). Portal doc: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html (persist_mode / restore_token semantics).
- wayvnc: wlroots-compositors only; GNOME/KDE/Weston unsupported. Listens on localhost by default; auth options VeNCrypt (TLS x509), RSA-AES (TOFU, ssh-keygen key), legacy DES; has `wayvncctl` JSON IPC socket; exposes a single display; creates virtual input devices. https://github.com/any1/wayvnc . README does not name the underlying protocols or NVIDIA notes [protocol names UNVERIFIED here; wayvnc is commonly stated to use wlr-screencopy/ext-image-copy-capture + virtual-keyboard + wlr-virtual-pointer].
- Sunshine on Linux Wayland: capture via XDG Portal (NvFBC is X11-only); KMS capture is the other backend (required for HDR); input via uinput, user must be in `input` group. https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2getting__started.html

Input injection paths
- zwp_virtual_keyboard_v1: Hyprland supported (also Sway, labwc, river, niri, Wayfire, COSMIC); not Mutter/KWin/Weston. Compositors may refuse untrusted clients. https://wayland.app/protocols/virtual-keyboard-unstable-v1
- zwlr_virtual_pointer_v1 (v2): Hyprland supported (v2); not Mutter/KWin/COSMIC/Weston. https://wayland.app/protocols/wlr-virtual-pointer-unstable-v1
- libei/EIS: portal RemoteDesktop.ConnectToEIS (portal v2) hands a libei sender fd after Start(); after that, Notify* methods error. https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html . Compositor-side EIS support in Hyprland: [UNVERIFIED]; libei gitlab was behind Anubis wall.
- ydotool/uinput: kernel-level virtual device, works regardless of compositor/X11/console; `ydotoold` daemon mandatory since v1.0; needs /dev/uinput access ("usually root"); `key` takes raw keycodes; `type` does not follow custom layouts (per-device layout config in Hyprland on `ydotoold-virtual-device`). https://github.com/ReimuNotMoe/ydotool
- Absolute pointer: virtual-pointer supports absolute motion; uinput relative-only unless configured as abs device [UNVERIFIED for ydotool; ydotool README does not say].

## 2. Headless / virtual Linux displays

- Hyprland headless outputs: `hyprctl output create headless [name]` / `hyprctl output remove <name>`. Local `hyprctl output` confirms the subcommand exists (needs >=2 args). Wiki page text not retrievable in this pass (wiki.hypr.land 404 on fetched paths) [exact syntax/behavior UNVERIFIED beyond local usage error]. Headless output is a real output in the compositor, so wayvnc/screencopy can target it.
- wayvnc itself: "session may be headless, so it is possible to run wayvnc without a physical display" (needs a compositor). https://github.com/any1/wayvnc
- Sway headless (`WLR_BACKENDS=headless`), Weston headless, Xvfb, Xvnc: standard, but not fetched/verified here [UNVERIFIED]. Note Weston is unsupported by wayvnc (above) and by ext-image-copy-capture (Weston 15.0.1 row).
- Sunshine over SSH on X11: set DISPLAY=:0 or `startx`; links a guide for headless NVIDIA without dummy plug. Same URL as above.
- GNOME Remote Desktop (comparison): has RDP/VNC, headless mode, grdctl [details not on fetched page, UNVERIFIED]. https://gitlab.gnome.org/GNOME/gnome-remote-desktop . KRdp [not researched, UNVERIFIED].

## 3. Windows

- Built-in RDP: host only on Pro/Enterprise/Education/Server, not Home; only admins + listed users can connect; NLA recommended; opens a port. https://learn.microsoft.com/en-us/windows-server/remote/remote-desktop-services/remotepc/remote-desktop-allow-access . Behavior when a user is logged in locally (RDP locks the console session) [UNVERIFIED, not on page].
- FreeRDP: described as RDP library + clients; fetched page did not confirm a server/shadow component. https://github.com/FreeRDP/FreeRDP [freerdp-shadow UNVERIFIED]. Useful as client library to bridge RDP to browser (e.g. via gateway) [inference].
- RustDesk: self-hostable (rustdesk-server), AGPL-3.0, enigo for input; fetched README silent on unattended/Wayland. https://github.com/rustdesk/rustdesk . docs.rustdesk.com did not resolve [unattended access UNVERIFIED].
- Sunshine on Windows: installer runs it as a service by default; web UI https://localhost:47990 with self-signed cert; Moonlight pairing requires entering a PIN in the web UI once. https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2getting__started.html
- Desktop Duplication API (DXGI): frame-by-frame desktop image as DXGI surface (B8G8R8A8), dirty/move rects, pointer shape separate; returns ACCESS_LOST on mode/desktop changes. https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api . Limits for session 0 / secure desktop (UAC/lock) not on this page [UNVERIFIED]. Input side would be SendInput [not fetched, UNVERIFIED].

## 4. "No human approval dialog" feasibility

| Option | Dialog-free after setup? | Evidence / note |
|---|---|---|
| wayvnc (wlroots screencopy + virtual input) | Yes, no portal; auth is its own (TLS/RSA/password) | wayvnc README |
| Portal ScreenCast w/ restore_token | Conditional: token is single-use, rotates each Start(); ignored and user prompted if monitor/window gone | portal RemoteDesktop doc; XDPH `allow_token_by_default` exists (local) |
| Portal RemoteDesktop (input via EIS) on Hyprland | Not available: local hyprland.portal lists only Screenshot, ScreenCast, GlobalShortcuts, InputCapture | /usr/share/xdg-desktop-portal/portals/hyprland.portal |
| wlr-screencopy direct (grim-style) | Yes, no prompt | wayland.app wlr-screencopy; grim installed locally |
| virtual-keyboard / virtual-pointer direct | Yes unless compositor refuses client | wayland.app pages |
| ydotool / uinput | Yes; needs /dev/uinput perms (here root:input 0660, user in `input`) | README; local `ls -l /dev/uinput`, `id` |
| Sunshine (Linux Wayland) | Portal capture would prompt; KMS capture avoids portal | Sunshine docs |
| Sunshine (Windows) | Yes after one-time PIN pairing, runs as service | Sunshine docs |
| Windows RDP | Yes (credentials, no local prompt) | MS docs |
| RustDesk | [UNVERIFIED] |  |
| GNOME Remote Desktop | [UNVERIFIED]; GNOME portals normally prompt |  |

## 5. NVIDIA caveats

- Local: RTX 5050 Max-Q (GB207M), nvidia-open-dkms 615.78.08, nvidia_drm modeset=Y, fbdev=Y. Env: LIBVA_DRIVER_NAME=nvidia, NVD_BACKEND=direct, __GLX_VENDOR_LIBRARY_NAME=nvidia. (see section 6)
- Memory note (Raja): Wayland Chrome on NVIDIA crashes on dmabuf import; workaround is X11 chrome-nvidia wrapper. Relevant if the browser client or any dmabuf consumer runs on this GPU. (~/.claude/projects/-home-raja/memory/dgpu-browser-crash.md)
- ext-image-copy-capture/screencopy provide DMA-BUF and SHM constraints; clients can fall back to SHM if dmabuf import fails [inference from protocol description: https://wayland.app/protocols/ext-image-copy-capture-v1].
- Sunshine: NVFBC is X11-only; CUDA decided at compile time; prebuilt LizardByte packages include CUDA; Linux HDR not listed for NVIDIA. Sunshine docs URL above.
- wayvnc README has no NVIDIA notes. Hyprland NVIDIA wiki page not retrieved [UNVERIFIED].

## 6. Local machine facts observed (read-only)

- Hyprland 0.56.2 (tag v0.56.2, commit efb5099...), aquamarine 0.15.1; session wayland, desktop Hyprland.
- Monitors: eDP-1 1920x1200@165 scale 1.25 (x=1920), HDMI-A-1 1920x1080.
- Packages: xdg-desktop-portal 1.22.1, xdg-desktop-portal-hyprland 1.4.1, -gtk 1.15.3, pipewire/libpipewire 1.6.9, libei 1.6.0, nvidia-open-dkms 615.78.08. NOT installed: wayvnc, ydotool, wl-mirror. grim present.
- pipewire and wireplumber user units active.
- /usr/share/xdg-desktop-portal/portals/hyprland.portal: Screenshot, ScreenCast, GlobalShortcuts, InputCapture; UseIn wlroots;Hyprland;sway;Wayfire;river. No RemoteDesktop.
- ~/.config/hypr/xdph.conf: `screencopy { allow_token_by_default = true; custom_picker_binary = hyprland-preview-share-picker }`.
- /dev/uinput: crw-rw---- root:input; user raja groups include input, wheel, docker.
- Kernel 7.2.15-1-omarchy; nvidia_drm modeset Y.

## 7. Implications for gui-ssh

1. On Hyprland, portal RemoteDesktop is absent locally, so "portal + EIS" is not an input path here; input must go through wlr virtual-keyboard/virtual-pointer (wayvnc does this) or uinput.
2. wayvnc is the only fetched option giving capture+input on a wlroots compositor with no per-session prompt; the gui-ssh server can speak VNC/WebSocket to it or reimplement via the same protocols.
3. Capture-protocol churn: wlr-screencopy is deprecated and Hyprland 0.52.1 was listed without ext-image-copy-capture; verify current Hyprland support before choosing the capture API.
4. Headless agent desktop: `hyprctl output create headless` gives a second virtual output on the same session (agent can have its own screen without a dummy plug); verify syntax/behavior, and decide whether it shares the seat/input with Raja.
5. Windows is a separate backend: RDP (Pro only), Sunshine service (one-time PIN), or a custom Desktop Duplication + SendInput agent; secure-desktop/UAC limits are unverified and likely matter for agents.

## 8. Sources

- https://github.com/any1/wayvnc
- https://wayland.app/protocols/wlr-screencopy-unstable-v1
- https://wayland.app/protocols/ext-image-copy-capture-v1
- https://wayland.app/protocols/ext-image-capture-source-v1
- https://wayland.app/protocols/virtual-keyboard-unstable-v1
- https://wayland.app/protocols/wlr-virtual-pointer-unstable-v1
- https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html
- https://github.com/ReimuNotMoe/ydotool
- https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2getting__started.html
- https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api
- https://learn.microsoft.com/en-us/windows-server/remote/remote-desktop-services/remotepc/remote-desktop-allow-access
- https://github.com/rustdesk/rustdesk
- https://github.com/FreeRDP/FreeRDP
- https://gitlab.gnome.org/GNOME/gnome-remote-desktop
- Local: hyprctl, pacman, /usr/share/xdg-desktop-portal/portals/hyprland.portal, ~/.config/hypr/xdph.conf
- Failed/blocked fetches: wiki.hypr.land (404 on tried paths), libei gitlab and Arch wiki (Anubis wall), docs.rustdesk.com (DNS).
