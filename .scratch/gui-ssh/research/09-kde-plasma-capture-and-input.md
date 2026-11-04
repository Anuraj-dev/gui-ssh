# 09 - Screen capture + input on Fedora KDE Plasma 6 (research, 2026-11-04)

Facts and trade-offs only; no pick. [UNVERIFIED] = not confirmed on a primary page in this pass.
Many invent.kde.org pages fetched as stubs (README did not render); where only a forum/bug thread confirms a claim it is labelled as such.

## 1. Options table

| Option | Capture | Input | Live vs separate session | Approval dialog? Persistable? | Browser-reachable how | Fedora package | License | Maturity |
|---|---|---|---|---|---|---|---|---|
| KRdp (`krdpserver`) | PipeWire stream (AbstractSession holds PipeWire fd/node id; origin of the fd, portal vs KWin, not shown in the file read) [1][2] | Not shown in files read [UNVERIFIED]; clipboard is text-only [2] | Live session by default; a setting lets "only one session" show a virtual display [1]. Needs a logged-in user session [1] | Forum: each incoming connection prompts for approval; one user suppressed it with a `flatpak permission-set` command; "permanent/IP allowlist" listed as open wish [3] | RDP only. Bridge via Guacamole (RDP via libguac-client-rdp, FreeRDP; GFX pipeline default-on since 1.6.0) [4]. Not tested with KRdp [UNVERIFIED] | `krdp` F43 6.7.5, F44/F45/Rawhide 6.8.2 [5] | LGPL-2.1-only OR LGPL-3.0-only [5] | Plasma-shipped; known-good clients xfreerdp, wlfreerdp, Remmina, Thincast, MS RDC, MS Android [1] |
| xdg-desktop-portal-kde RemoteDesktop+ScreenCast (direct D-Bus) | PipeWire node via ScreenCast | EIS/libei via `ConnectToEIS` (portal docs prefer it; once connected, `Notify*` calls error) [6]; KDE impl calls KWin `org.kde.KWin.EIS.RemoteDesktop.connectToEIS` and hands the fd back [7] | Live session | Dialog unless (a) app is "mega-authorized" via PermissionStore table `kde-authorized`/`remote-desktop` = "yes", or (b) restore data matches. Persist modes 0/1/2; token single-use, falls back to prompt if stale [6][7]. KDE impl returns `restore_data` and the caller must store it [7] | You write the glue: PipeWire frames -> encoder -> WebRTC/WS | `xdg-desktop-portal-kde` (name from upstream repo; Fedora page not fetched [UNVERIFIED]) | Plasma component | Mature; persistence reliability has reported bugs (see krfb row) |
| krfb (VNC) | Wayland: PipeWire via portal (project description) [8] | Portal remote-desktop [8] | Live session | Wayland still prompts "Remote control requested" even with Unattended Access ticked; bug 458191 open, reproduced on git-master 6.7.80; `--nodialog` plus unattended reportedly worked for one user [9][10] | VNC -> noVNC/websockify (generic, see note 01) | `krfb` F43 26.04.3, F44/F45 26.08.2 [11] | GPL-2.0-only AND LGPL-2.1-only AND GFDL-1.2 [11] | Wayland path flaky: report that krfb 26.08.0 never opens VNC port, bug 524610 (not opened; from forum summary) [12] |
| kwin-mcp, virtual mode | KWin ScreenShot2 D-Bus (spectacle fallback); 30-70 ms/frame [13][14] | KWin private `org.kde.KWin.EIS.RemoteDesktop` -> libei fd, absolute pointer, evdev keycodes (US QWERTY map), touch emulated [13] | Separate: private `dbus-run-session` + `kwin_wayland --virtual` [13][14] | No prompts: owned session, bypasses portal [13][14] | Screenshots are PNG via MCP, not a stream; you would add a streamer | not packaged (PyPI `kwin-mcp`; needs Python 3.12+, spectacle, at-spi2-core) [13] | MIT [13] | Community fork; "built for sandboxed E2E testing" per author [14] |
| kwin-mcp, live mode (`session_connect`) | same ScreenShot2 | same EIS | Live (uses `$DBUS_SESSION_BUS_ADDRESS` + `$WAYLAND_DISPLAY`), `session_stop` only disconnects [13] | README mentions none; does not say whether KWin gates the EIS call [UNVERIFIED]; edge-triggered panels do not respond to EIS input [13] | as above | as above | MIT | as above |
| Direct KWin Wayland protocols (`zkde_screencast`, `org_kde_kwin_fake_input`) | zkde_screencast (KWin ScreencastManager: streamWindow/Output/Region/virtual output) [15] | fake_input | Live | No dialog, but KWin exposes them only to apps whose `.desktop` has a matching `X-KDE-Wayland-Interfaces`; reporter says works on 6.6.6 via wayvnc-style client [16]; KWin source read showed no D-Bus gate [15] | Own glue | in KWin / `kwin` | GPL-2.0-or-later [UNVERIFIED] | Third-party recipe, single forum post, no KDE-dev reply [16] |
| Plasma X11 session + x11vnc/xdotool | X11 | XTEST | Live | None (X11 has no consent model) | VNC -> noVNC | `x11vnc`, `xdotool` [UNVERIFIED on Fedora 43]; Plasma X11 session availability on F43/44 not checked [UNVERIFIED] | GPL | Not checked: KDE Plasma 6.8 is Wayland-only? [UNVERIFIED] |
| uinput / ydotool | none (input only) | kernel uinput | Live (kernel-level, session-agnostic) | None; needs `/dev/uinput` access via root or `input` group [uinput perms UNVERIFIED here] | n/a | `ydotool` F43 1.0.4-7, F44/F45 1.0.4-8 [17] | AGPL-3.0-only [17] | Pair with a capture source |
| KHeadless (3rd party, wraps KRdp) | KPipeWire per virtual output (up to 16) [18] | RDP; input limited to elected controller [18] | Live-style host-native Plasma session with persistent KWin virtual outputs [18] | Page silent [18] | RDP | not packaged | LICENSE file present, type not stated [18] | 1 star, first release; lead only [18] |
| Selkies on KDE Wayland | Docs page did not render (redirect to docs.selkies.io/latest/ not read); note 01 says README claims "X11 and Wayland" | -- | -- | -- | WebSocket/WebRTC to browser (note 01) | pip/rpm/AppImage per note 01 | MPL-2.0 (note 01) | KDE-Wayland specifics: not found [UNVERIFIED] |

## 2. KWin virtual / isolated session for an agent-only desktop

- Mechanism (kwin-mcp): each session = `dbus-run-session` (private bus) + `kwin_wayland --virtual` + KWin EIS interface for input; `session_start` takes `screen_width`/`screen_height`, `0` = auto-detect the bounding box of the logical desktop (live host) [13]. Source: https://github.com/VibeProgramm/kwin-mcp , https://discuss.kde.org/t/44678 (author isac322, 29 tools).
- It needs no physical display, no X11, and no portal; README suggests CI runners [13]. Because its D-Bus is private, KWallet/portal/notification daemons are not the host's; apps inside see a fresh environment (inference).
- No streaming interface is in the README: capture is per-call screenshots, so a live view for the human needs extra work. Options visible from sources: KWin ScreenCast `streamVirtualOutput`/`createVirtualOutput` exist in KWin's Wayland ScreencastManager [15]; whether kwin-mcp's virtual KWin exposes it to an external client is [UNVERIFIED]. The forum author says XDG portal capture gave poor mouse control and forced mode-switching, which is why EIS was chosen [14].
- Input: `keyboard_type` US QWERTY only; Unicode needs `wtype`; absolute pointer only; screen-edge triggers (auto-hide panels) don't respond [13][14].
- Human take-over: since the session is separate from the user's login, the human would only see it via a stream you build; no mention of a built-in viewer [13] (inference).
- Persistent virtual outputs inside a live Plasma session are the alternative shown by KHeadless (up to 16, rollback-guarded layout, KRdp-based) [18]. Maturity low.
- Upstream tests the same way: KWin's `--virtual` backend is KDE's own test backend (not verified in this pass) [UNVERIFIED].

## 3. Headless / no-monitor / lock-screen behaviour

- KRdp: "requires a logged-in user session"; docs' workaround is SDDM / Plasma Login Manager autologin; no statement on how the lock screen is treated [1]. Lock-screen capture/input over KRdp: not found.
- Autologin leaves KWallet locked, so krdpserver cannot read stored credentials; workarounds in the thread: empty-password wallet, or log in over VNC via SDDM-under-sway+wayvnc then switch [3]. Thread is on Plasma 6.2.5; newer behaviour not confirmed.
- Fully headless Plasma 6 Wayland (no monitor): thread author found it "not currently practical"; physical-monitor power cycle can reset the permission; a Raspberry Pi worked by forcing a connector on with `video=HDMI-A-1:...D` [3]. A dummy HDMI plug or forced connector is the hardware-side lever [3]; on a laptop, the built-in panel normally exists (inference).
- Lid close / screen off / DPMS on a laptop: not found in any source read.
- Portal restore tokens: if the stored monitor/window is gone or permissions withdrawn, token is ignored and the user is prompted [6]; a screen change on a headless box could therefore reintroduce the dialog (inference from [6]).
- kwin-mcp virtual: unaffected by monitor or lock because it is its own compositor [13]; it does not touch the user's lock screen.

## 4. Implications for gui-ssh

1. Two distinct product shapes: (a) drive the user's live Plasma session (needs portal/KRdp/krfb/fake_input and runs into the dialog/token/KWallet issues), (b) give the agent its own `kwin_wayland --virtual` desktop (no prompts, MIT reference implementation exists, but no stream and not the user's apps/windows). Sources: [3][7][13].
2. Portal path can avoid per-session dialogs only through a seeded PermissionStore entry `kde-authorized`/`remote-desktop`="yes" for the caller's app id, or a persisted `restore_data` kept by gui-ssh; KDE implementation does not write that store itself [7]. The exact command used by forum users was not captured [3] [UNVERIFIED].
3. KRdp is already shipped and auto-startable via systemd user service `app-org.kde.krdpserver.service` [1], so "RDP then Guacamole" is the least custom code, but per-connection prompt and "no persistent allowlist" remain open [3]; Guacamole is not in Fedora's repo list I could verify (404 on packages page) [UNVERIFIED].
4. Version drift matters: krfb Wayland regressions are reported on 26.08.0 and bug 458191 is still open [9][12]; Fedora 44/45 carry krfb 26.08.2 and krdp 6.8.2 while F43 carries 6.7.5 [5][11].
5. Input on KDE: EIS via portal (`ConnectToEIS`) is the documented-preferred route [6]; wlr virtual-pointer/keyboard protocols are not supported by KWin (note 03); ydotool/uinput is a session-agnostic fallback but AGPL-3.0 and needs device permissions [17].

## 5. Sources

[1] KRdp README (raw, rendered via fetch): https://invent.kde.org/plasma/krdp/-/raw/master/README.md
[2] KRdp AbstractSession.cpp: https://invent.kde.org/plasma/krdp/-/raw/master/src/AbstractSession.cpp
[3] KDE Discuss headless KRdp thread: https://discuss.kde.org/t/headless-kde-rdp-wayland-kwallet-plasma-6/30217
[4] Guacamole manual: https://guacamole.apache.org/doc/gug/configuring-guacamole.html
[5] Fedora krdp: https://packages.fedoraproject.org/pkgs/krdp/krdp/
[6] Portal RemoteDesktop docs: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html
[7] xdg-desktop-portal-kde remotedesktop.cpp: https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/master/src/remotedesktop.cpp
[8] krfb project page: https://invent.kde.org/network/krfb
[9] krfb prompt thread: https://discuss.kde.org/t/krfb-on-wayland-have-to-confirm-remote-control-requested/2650
[10] Bug 458191: https://bugs.kde.org/show_bug.cgi?id=458191
[11] Fedora krfb: https://packages.fedoraproject.org/pkgs/krfb/krfb/
[12] krfb listener thread: https://discuss.kde.org/t/krfb-on-wayland-never-opens-a-vnc-listening-port/50054
[13] kwin-mcp README: https://github.com/VibeProgramm/kwin-mcp (PyPI: https://pypi.org/project/kwin-mcp/)
[14] kwin-mcp announcement: https://discuss.kde.org/t/kwin-mcp-mcp-server-for-gui-automation-using-kwin-s-eis-interface-and-virtual-sessions/44678
[15] KWin screencastmanager.cpp: https://invent.kde.org/plasma/kwin/-/raw/master/src/plugins/screencast/screencastmanager.cpp
[16] wayvnc-on-KDE post: https://discuss.kde.org/t/wayvnc-on-kde-plasma-external-client-using-zkde-screencast-org-kde-kwin-fake-input/51054
[17] Fedora ydotool: https://packages.fedoraproject.org/pkgs/ydotool/ydotool/
[18] KHeadless: https://github.com/YiPrograms/KHeadless
Not fetched/confirmed: Fedora xdg-desktop-portal-kde, x11vnc, xdotool, freerdp, guacamole-server packages; Plasma X11 session availability on F43+; Selkies KDE Wayland behaviour; KRdp input path and lock-screen behaviour.
