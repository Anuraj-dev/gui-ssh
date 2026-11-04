# Screen capture and input on Fedora KDE Plasma 6

Type: research
Status: claimed
Blocked by: —

## Question

The v0 target is a Fedora KDE (Plasma 6, likely Wayland) laptop. What are the ways to capture its screen and inject mouse/keyboard input from a background service, ideally without a human approving a dialog each session? Cover: KRdp (Plasma's RDP server) and whether it can be bridged to a browser (e.g. via Guacamole/FreeRDP); xdg-desktop-portal-kde RemoteDesktop + ScreenCast with persist/restore tokens and EIS/libei; krfb (VNC) on Wayland; KWin virtual/headless sessions (`kwin_wayland --virtual`, as used by kwin-mcp) so the agent gets its own isolated desktop; Plasma X11 session as a fallback (x11vnc/xdotool); uinput/ydotool; Selkies on KDE Wayland; what Fedora ships (package names in Fedora 42/43). Note which options work with the user's live session vs a separate session.
