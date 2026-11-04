# Screen capture and input on Fedora KDE Plasma 6

Type: research
Status: resolved
Blocked by: —

## Question

The v0 target is a Fedora KDE (Plasma 6, likely Wayland) laptop. What are the ways to capture its screen and inject mouse/keyboard input from a background service, ideally without a human approving a dialog each session? Cover: KRdp (Plasma's RDP server) and whether it can be bridged to a browser (e.g. via Guacamole/FreeRDP); xdg-desktop-portal-kde RemoteDesktop + ScreenCast with persist/restore tokens and EIS/libei; krfb (VNC) on Wayland; KWin virtual/headless sessions (`kwin_wayland --virtual`, as used by kwin-mcp) so the agent gets its own isolated desktop; Plasma X11 session as a fallback (x11vnc/xdotool); uinput/ydotool; Selkies on KDE Wayland; what Fedora ships (package names in Fedora 42/43). Note which options work with the user's live session vs a separate session.

## Answer

Findings: [research/09-kde-plasma-capture-and-input.md](../research/09-kde-plasma-capture-and-input.md).
Two shapes on KDE:
- **Live Plasma session** — portal RemoteDesktop+ScreenCast (PipeWire + EIS input) is the documented route; prompt-free only via a seeded PermissionStore entry (`kde-authorized`/`remote-desktop`) or stored `restore_data` (single-use, breaks if the screen changes). KRdp ships in Fedora (krdp 6.7.5 F43 / 6.8.2 F44+) and can be bridged to the browser via Guacamole, but prompts per connection and needs a logged-in session (autologin → locked KWallet). krfb on Wayland is buggy (open prompt bug 458191; 26.08.0 listener regression). Direct KWin protocols (`zkde_screencast` + `fake_input`) skip dialogs but rest on one forum recipe.
- **Agent-own isolated desktop** — `dbus-run-session` + `kwin_wayland --virtual` with KWin's EIS for input (kwin-mcp, MIT): no prompts, no monitor, unaffected by lock screen; but screenshot-only (30–70 ms/frame), no live stream for the human, and not the user's own apps/windows.
ydotool/uinput is a session-agnostic input fallback (AGPL-3.0). KWin lacks wlr virtual-pointer/keyboard. Unverified: KRdp input path, lock-screen behaviour, Selkies on KDE Wayland, Guacamole in Fedora repos; kwin-mcp's repo URL differs between research notes (isac322 vs VibeProgramm) — check before relying on it.
