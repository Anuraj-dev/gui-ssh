# Screen capture and input injection on Wayland/Hyprland (and Windows)

Type: research
Status: resolved
Blocked by: —

## Question

What does it take to capture and inject input into (1) a live Wayland session on Hyprland/wlroots, (2) a headless/virtual Linux display, and (3) a Windows desktop? Cover: wayvnc, xdg-desktop-portal ScreenCast/RemoteDesktop + PipeWire, wlr-screencopy / ext-image-copy-capture, virtual-keyboard/virtual-pointer protocols, libei/EIS, ydotool/uinput, Hyprland headless outputs (`hyprctl output create headless`), Xvfb/Xvnc/Weston-headless/sway-headless, GNOME Remote Desktop / KRdp for comparison; NVIDIA-specific caveats; Windows options (built-in RDP, FreeRDP, RustDesk server, Sunshine, Desktop Duplication API). Which options run without a human approving a portal dialog each time?

## Answer

Findings: [research/03-wayland-and-windows-capture.md](../research/03-wayland-and-windows-capture.md).
On Raja's Hyprland 0.56.2: XDPH has no RemoteDesktop portal (only Screenshot/ScreenCast/GlobalShortcuts/InputCapture), so portal+EIS input is out. Prompt-free path = wlroots protocols directly: wlr-screencopy (deprecated but supported; ext-image-copy-capture support on 0.56 unverified) + virtual-keyboard/virtual-pointer — exactly what wayvnc does — or uinput/ydotool (raja already in `input` group). `hyprctl output create headless` can give the agent its own virtual screen on the same session (syntax/behaviour unverified). wayvnc and ydotool not installed. NVIDIA: dmabuf-import risk (cf. Chrome crash memory); SHM fallback exists. Windows is a separate backend: RDP (Pro+ only), Sunshine as service (one-time PIN), or custom Desktop Duplication + SendInput; UAC/secure-desktop limits unverified.
