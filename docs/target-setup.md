# Target setup and running (v0)

The **Target** is a Linux machine running KDE Plasma 6 on Wayland (verified: Fedora 43, KWin 6.6.5). gui-ssh runs
there as the logged-in user and opens one xdg-desktop-portal RemoteDesktop + ScreenCast session on the live desktop.
Nothing needs root.

## Install (user level)

Build in a checkout, then install from the Target:

```sh
cargo build --release
(cd web && npm install && npm run build)    # output in web/dist
target/release/gui-ssh install --enable     # --web-dir <dir> if the build is elsewhere
```

`install` copies the running binary and `web/dist` into place, writes the desktop file and systemd user unit, and
runs `systemctl --user daemon-reload`. `--enable` also enables the service so it starts with the graphical session.
It is idempotent, and restarts the service if it is running. It respects `XDG_DATA_HOME` and `XDG_CONFIG_HOME`.

| Written | Path |
|---|---|
| Binary | `~/.local/bin/gui-ssh` |
| Viewer | `~/.local/share/gui-ssh/web/` |
| Desktop file | `~/.local/share/applications/dev.anuraj.GuiSsh.desktop` |
| Unit | `~/.config/systemd/user/gui-ssh.service` |

The desktop file registers the portal app id `dev.anuraj.GuiSsh`; its `Exec=` is the absolute installed binary path,
because GIO ignores a desktop file whose `Exec` is not found and the portal then rejects the app id.

**Portal grant (once).** `install` checks whether the portal already authorizes remote desktop for this app id, and
if not prints the command below but does not run it. Without the grant the portal shows a consent dialog on the
Target at every session start, which blocks an unattended Agent. Run it once on the Target:

```sh
gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \
  -o /org/freedesktop/impl/portal/PermissionStore \
  -m org.freedesktop.impl.portal.PermissionStore.SetPermission \
  kde-authorized true remote-desktop dev.anuraj.GuiSsh "['yes']"
```

Grant only this app id. Never grant the empty app id: that would authorize every unsandboxed process.

### Manual fallback

What `install` does, by hand: write the desktop file (`[Desktop Entry]`, `Type=Application`, `Name=gui-ssh`,
`Exec=<absolute path to gui-ssh>`, `NoDisplay=true`) and run the grant command above. A transient service replaces
the unit:

```sh
systemd-run --user --unit=gui-ssh /abs/path/gui-ssh serve --web-dir /abs/path/web/dist
```

## Run

```sh
systemctl --user start gui-ssh       # or enable it at install time with --enable
journalctl --user -u gui-ssh -f      # logs
systemctl --user stop gui-ssh        # stop (closes the portal session)
```

From a plain SSH shell, `systemctl --user` needs `DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$UID/bus` and
`XDG_RUNTIME_DIR=/run/user/$UID`.

The daemon listens on `127.0.0.1:7878` only (`--port` to change). Reach it through SSH. `/ws` and `/mcp` also
need a token (below); the static Viewer files do not.

## Token

`gui-ssh serve` loads `${XDG_CONFIG_HOME:-$HOME/.config}/gui-ssh/token` at startup, creating it if missing (32
random bytes as 64 lowercase hex characters, file mode 0600, directory 0700). It is never regenerated when
present; delete the file and restart `serve` to rotate it. The log names the path, never the token.

```sh
gui-ssh token        # prints the token (creating the file if missing), nothing else on stdout
```

- `/mcp` requires the header `Authorization: Bearer <token>`.
- `/ws` requires the query `?token=<token>` (a browser cannot set headers on a WebSocket). The check runs before
  the upgrade and answers 401. The Host/Origin guard still applies on top.
- A malformed token file stops `serve` and `token` with an error instead of being replaced.

On the operator machine:

```sh
ssh -N -L 7878:127.0.0.1:7878 <target>
TOKEN=$(ssh <target> '~/.local/bin/gui-ssh token')   # or the path of your binary
```

- **Viewer**: open `http://localhost:7878/#token=$TOKEN` in Chrome. The page moves the token into
  `sessionStorage` and removes the fragment from the address bar, so a reload keeps working but a new tab needs the
  token again. Without a token, or if the daemon rejects it, the page shows "Not authorized" and stops retrying.
- **Agent**: Claude Code MCP server with the bearer header, for example
  `claude mcp add --transport http gui-ssh http://localhost:7878/mcp --header "Authorization: Bearer $TOKEN"`.

## Watch-only Viewer

A second secret lets someone watch the Target live without being able to touch it: a friend, or you on a second
screen. `gui-ssh serve` also loads `watch-token` from the same directory (same format, 0600, created if missing,
never regenerated; if it ever equals `token`, `serve` refuses to start).

```sh
gui-ssh token --watch   # prints the watch token
```

- `/ws?token=<watch token>` is a watch-only session: it gets frames, driver status, and Agent action events. The
  daemon ignores every input or control message from it (pointer, wheel, key, take control, Hand back) and notes
  the first one at debug level. A watcher cannot take control, move the mouse, or hand control back.
- `/mcp` answers 401 to the watch token. The full token is unchanged.
- The daemon's first message on every connection is `hello` with `watch_only`. In a watch-only session the Viewer
  shows "Watching (view only)", hides the takeover banner and the keyboard lock, ignores F1, and does not capture
  the canvas.
- `gui-ssh connect <host> --watch` opens the Viewer with the watch token and prints no MCP command (it cannot be
  combined with `--register-mcp`). Share the watch token only over the same ssh forward: it still shows the whole
  desktop, including anything the Agent types.

## Connect

One command on the operator's machine replaces the manual `ssh -L`, browser, and `claude mcp add` steps. It
needs the Target to have `~/.local/bin/gui-ssh` and the `gui-ssh.service` user unit (`gui-ssh install` on the
Target), and uses the system `ssh`, so `~/.ssh/config`, keys, and ProxyJump apply.

```sh
gui-ssh connect <ssh-host> [--local-port 7878] [--remote-port 7878] [--no-open] [--register-mcp] [--watch]
```

1. One ssh call runs `systemctl --user start gui-ssh.service` (idempotent) and `gui-ssh token`.
2. It forwards `-L <local>:127.0.0.1:<remote>`. A busy local port is an error (use `--local-port`), never a
   silent fallback, because the MCP registration depends on a stable URL.
3. It waits up to 15 s for `GET /` on the forward to answer, then opens `http://localhost:<local>/#token=<token>`
   with `xdg-open` (`open` on macOS) unless `--no-open`.
4. It prints `claude mcp add --transport http gui-ssh-<host> http://localhost:<local>/mcp --header "Authorization: Bearer <token>"`.
   With `--register-mcp` it instead runs `claude mcp remove gui-ssh-<host> -s user`, then the add with `-s user`.
   `<host>` is the ssh destination without `user@`, other characters turned into `-`.
5. It stays in the foreground. Ctrl-C or SIGTERM stops the forward and exits 0; the daemon keeps running. If
   ssh dies, it exits non-zero and prints ssh's stderr.

The token appears only in the printed Viewer URL and `claude` command.

## When the Target cannot be reached: `gui-ssh doctor`

```sh
gui-ssh doctor <ssh-host>
```

Run on the operator's machine. It checks, in order, what `connect` depends on and stops at the first broken layer
with the fix: the effective ssh config (`ssh -G`), name resolution, the ssh port on **every** resolved address,
host key and non-interactive login (`BatchMode`), then on the Target the install, `gui-ssh.service`, and the host
settings below. It changes nothing on either machine. Exit 0 means `connect` should work (warnings included). A
failed `connect` ssh call points here.

Address the Target by key, not by IP. DHCP moves machines; with `HostKeyAlias`, trust follows the key, so a new
address never re-prompts:

```
Host fedora-kde
    HostName 192.168.0.107        # or a Tailscale name; .local only once avahi is fixed (below)
    HostKeyAlias fedora-kde
    AddressFamily inet            # skip unscoped link-local IPv6 answers from mDNS
```

Host settings that have made a working Target unreachable. `gui-ssh install` and `doctor` both check them and
print the root-only fix; neither runs it:

- **Wi-Fi power save** drops unicast and ARP replies: "No route to host" while mDNS still answers. Persist with
  `nmcli connection modify <uuid> 802-11-wireless.powersave 2`; apply now with `iw dev <dev> set power_save off`.
- **avahi publishing container bridges** (Docker, podman, libvirt): `<host>.local` can resolve to e.g.
  `172.27.0.1`. Set `allow-interfaces=<LAN interface>` in `/etc/avahi/avahi-daemon.conf`.
- **sshd** not running.

## Takeover

A click or key press in a Viewer gives that Viewer control, from the Agent or from another Viewer (last press
wins). Hovering or scrolling never does: unless a Viewer holds control, those are dropped, not forwarded. While
a human holds control, Agent input tools fail with "human has control", and `screenshot`, `zoom`, and `wait` keep working.

An amber banner reads "You have control" on the Viewer holding control and "Another Viewer has control" on any
other. **Hand back to agent** in the banner, or holding Esc for 1 second on a Viewer, returns control to the
Agent, from any Viewer. That Esc hold never reaches the Target, while a short Esc tap is forwarded as Esc. If the
holder's tab closes or reloads, control stays with the human and nothing resumes on its own: the reconnected
page counts as another Viewer and can hand back. Input on the Target's own physical keyboard and mouse is not
tracked.

### Keyboard lock

Without it, browser and desktop shortcuts hit the human's own machine while they drive the Target (Super+Q,
Alt+F4, Ctrl+W, Ctrl+T). **Lock keyboard (F1)** in the Viewer header, or pressing <kbd>F1</kbd> with the Viewer tab
focused, takes control and sends every key to the Target, including Super, Alt+Tab, Alt+F4 and Esc, until F1
is pressed again. F1 is never forwarded to the Target. The hotkey is `LOCK_HOTKEY` in `web/src/hotkey.ts`.

- It works by going fullscreen and calling `navigator.keyboard.lock()` (Chrome; the Keyboard Lock API only
  captures keys while the page is fullscreen). On Wayland, Chrome asks the compositor to inhibit its own
  shortcuts for the window, so binds like Super+Q should reach the page. Whether a given compositor honors that
  (Hyprland and others) has to be tried on the human's machine. In a browser without the API, or when it
  rejects, the Viewer still goes fullscreen and says that system shortcuts cannot be captured.
- A pill, "Keyboard locked to Target · F1 to release", shows for about 3 s on entry; the header button keeps a
  lock state while locked.
- While locked, the Esc hold for Hand back is off (Esc goes to the Target). Chrome still ends fullscreen, and so
  the lock, when Esc is held for a couple of seconds. **Hand back to agent** still works and also ends the lock.
- The lock also ends when fullscreen ends, the tab is hidden, or the window loses focus. Every exit unlocks the
  keyboard, leaves fullscreen, and releases the keys and buttons the Viewer holds on the Target. Control stays
  with the human until Hand back; leaving the lock only stops capturing.
- Fullscreen letterboxes the frame; pointer positions are mapped onto the frame, not the whole screen
  (`web/src/frame.ts`). The header and banner stay on screen, so the frame is a little smaller than the display.
- Entering the lock sends a `take_control` message, the one way for a Viewer to take control without an input
  event.

## The `wait` tool

`wait(duration=2, until_change=true, region=null)` replaces sleep-and-screenshot. It returns a full screenshot and
"changed after 0.42 s" or "no change in 2.0 s". With `until_change` it returns once the screen (or only `region`,
`[x0, y0, x1, y1]` in screenshot pixels) differs from how it looked at call time and then stays quiet for 150 ms,
or at `duration` (max 10 s). Change is judged on a coarse grayscale grid (about 30 px cells), so a blinking text
cursor or the mouse pointer is ignored; a single typed letter may be too. Thresholds are constants in
`crates/agent/src/change.rs`. With `until_change=false` it just sleeps.

## Input tools return a screenshot

`left_click`, `right_click`, `double_click`, `left_click_drag`, `type`, `key`, `scroll`, and `mouse_move` return, in the
same tool result, a screenshot of the screen after it reacted, so act-then-look is one tool call instead of two (and the
Agent skips a model turn). The image is exactly what `screenshot` returns (same size, JPEG quality, and coordinate space),
followed by one line such as "left-clicked; screen changed, settled after 0.2 s" or "pressed; no large change seen (…check the screenshot)". It uses
the `wait` machinery (`crates/agent/src/wait.rs`, `WaitSpec::after_action`): the baseline is the frame from before the
action; it returns once the screen differs and has been quiet for 80 ms, says "no large change seen" after 150 ms with no
change (so `mouse_move` and hover-only actions take ~0.15 s), and never waits longer than 1.5 s ("still changing after
1.5 s"; call `wait` for slow apps). A blinking cursor or the pointer is not a change, and the change test is coarse (about
30 px cells), so a single typed letter or a pasted word may read "no large change seen" while the screenshot still shows it.

The tool call saves one RTT but adds the settle wait, so it is faster than action + `screenshot` only when the link RTT
exceeds that wait (about 0.15-0.3 s) and slower on a LAN; `screenshot=false` keeps the fast path. Measured in an isolated
nested KWin: LAN 91 ms (click, then screenshot) vs 225 ms (click with screenshot); +150 ms RTT 427 vs 405 ms.

Pass `screenshot=false` on any of them to get just the text, for chained actions (type, then `key` Return). A refused
action ("human has control") or failed action returns only its error text, immediately. The look emits no Agent event,
so the Viewer overlay and log still show one entry per action. Standalone `screenshot`, `zoom`, and `wait` are unchanged.

## Seeing what the Agent does

Every Agent action is shown in every open Viewer once it ends. The overlay on the video draws a ripple for clicks
(dashed for right click, double ring for double click), an arrow for a drag, and a small pointer for mouse moves
and scrolls, each with a short label, fading out in about a second. It ignores the pointer, so clicking through it
still takes control. Input the Agent attempted while you hold control shows in red as "Refused".

The **Agent actions** button in the header opens a log of the last 50 actions, newest first, with ages like
"3 s ago"; refused and failed ones carry a badge, and screenshots and zooms appear dimmed without a marker. Typed text
is shown up to 40 characters, then `…(N chars)`. The collapsed state is remembered per browser. The toggle never takes
keyboard focus on click, so keys typed in the Viewer keep going to the Target. A Viewer sees only actions from after it
connected. Ages count from when the Viewer received the action, not the Target's clock.

## Agent action audit log

For after-the-fact review, the daemon appends every Agent action to
`${XDG_STATE_HOME:-$HOME/.local/state}/gui-ssh/actions.jsonl` (directory 0700, file 0600), one JSON line each:

```json
{"ts":"2026-11-05T12:34:56.789Z","kind":"left_click","outcome":"done","points":[[0.50,0.42]],"label":"left click"}
```

`ts` is UTC (RFC 3339, the daemon's clock); `kind`, `outcome`, `points` (fractions of the frame) and `label` are the
same as the Viewer's Agent actions log. Typed text is cut to 40 characters plus `…(N chars)` like everywhere else,
but it is **not masked**: a password the Agent types is written to this file (masking is not built yet). Only actions
made through the running daemon's `/mcp` are recorded, not `gui-ssh act`.

- When the file reaches about 10 MiB it is renamed to `actions.jsonl.1` (replacing the previous one) and a new
  file starts, so at most two files exist.
- A separate thread writes the file, so a slow disk never delays the Agent. If it falls behind, the oldest
  unwritten events are dropped and a line `{"ts":...,"kind":"lagged","skipped":N}` records how many.
- If the file cannot be written, the daemon logs a warning per failed write and keeps serving.

```sh
gui-ssh log             # last 20 actions, one per line, oldest first
gui-ssh log -n 100      # last 100, reaching into actions.jsonl.1 if needed
gui-ssh log --follow    # then keep printing new actions (survives rotation); Ctrl-C to stop
```

Run it on the Target (`ssh <target> gui-ssh log -f`). Output is `time  kind  outcome  (x, y)  label`.

## Clipboard

Text only, up to 1 MiB, through the portal's Clipboard interface on the same RemoteDesktop session (the daemon asks
for it before Start; if the Target's portal does not grant it, everything below is off and the MCP tools say so).
Images and other formats are ignored.

- **Viewer to Target.** Press Ctrl+V in the Viewer. The Viewer does not forward the keys: the browser's `paste` event
  hands it the local clipboard text (Chrome only fires `paste` when the Ctrl+V keydown keeps its default, so the
  Viewer leaves that one chord alone, also while the keyboard is locked), and it sends `clipboard_paste`. The daemon
  sets the Target's clipboard, then presses **V itself**, in that order, on the input path, so the paste lands on the
  new text. If you already hold Ctrl (including Ctrl+Shift+V in a terminal) it only taps V; otherwise it sends
  Ctrl+V. If no paste event arrives within 200 ms the held V is forwarded as an ordinary key. Only the Viewer that
  holds control can paste. Mac Cmd+V is not mapped.
- **Target to Viewer.** Ctrl+C, Ctrl+X and Ctrl+Shift+C in the Viewer are forwarded as usual, preceded by a pull
  request. The daemon waits up to 1.5 s for the Target's selection to change, reads it, and sends it to that Viewer,
  which writes it with `navigator.clipboard.writeText`. If Chrome refuses (no recent user gesture or focus), a bar
  offers a **Copy** button. The **Pull clipboard** button in the header fetches the Target's current selection on
  demand. Nothing is mirrored in the background.
- **Agent.** MCP `clipboard_write{text}` sets the Target's clipboard (then use the `key` tool for ctrl+v).
  `clipboard_read` returns the Target's clipboard text. Reading is refused when the offer carries
  `x-kde-passwordManagerHint` (password managers set it), and when nothing was copied since the Agent's last click,
  drag, key or type (a stale clipboard is a leak risk), unless the text is the Agent's own `clipboard_write`. To read
  something, `key ctrl+c` first. Both tools are refused while a human holds control. The events overlay and the
  Agent actions log show "read clipboard" (no content) and "write clipboard: <first 20 characters>".

Limits: text the Agent wrote disappears when the daemon exits (the portal session releases the selection); the
Target's clipboard manager (Klipper) may keep a copy of anything pasted or written, including Viewer pastes; there is
no flag to widen the Agent's read policy yet.

## Accessibility tools (`ui_tree`, `ui_find`, `ui_act`, `ui_text`)

The Agent can read a window's controls by role and name and press them without guessing pixels. This uses AT-SPI
(the desktop accessibility bus) plus a throwaway KWin script for window positions. Nothing to install on Fedora KDE.

- **Switch.** Apps only publish a tree when `org.a11y.Status IsEnabled` is true. The daemon sets it at startup and
  logs `accessibility was off: set org.a11y.Status IsEnabled=true` (or `already enabled`). To set it by hand:
  `busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true`. It is a per-user session
  setting that stays until logout.
- **Apps started earlier.** Qt and Firefox apps that were already running registered when the switch was flipped
  (observed in the research rig); GTK apps were not tested that way, and other toolkits may only read the switch at
  launch. If an app shows up empty in `ui_tree`, restart it after enabling. For Qt,
  `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1` in the app's environment also forces it.
- **Cost.** With accessibility on, apps keep an extra tree up to date. The reference Target (Fedora 43) showed no
  visible slowdown; leave it off (`... IsEnabled b false`) if an app misbehaves.
- **Chrome / Chromium** expose no tree unless started with `--force-renderer-accessibility`; until then `ui_tree`
  returns a one-line window. Use screenshots there.
- **Boxes.** Wayland clients cannot know where their window is, so the daemon asks KWin (`workspace.windowList()`
  from a short-lived KWin script that calls back to a D-Bus service the daemon owns, named
  `org.guissh.Windows.p<pid>`). If KWin cannot say, elements are listed with `no-box` rather than a wrong box.
  Layer-shell surfaces (the Plasma panel and desktop) have no KWin window, so they get no boxes either.
- **Ids** (`e1`, `e2`, ...) belong to the latest `ui_tree`/`ui_find` of a window. Asking again for the same window
  retires its older ids with an error that says so; they are never reused.
- **Limits.** A snapshot visits at most 4000 nodes, depth 30, within 8 s, skips zero-size and not-showing
  subtrees, and clips boxes to the window. Output is capped at about 16000 characters; truncation is stated in
  the last line. A typical Qt/GTK window takes 20 to 100 ms.
- **Takeover.** `ui_act` is input like a click: it is refused while you hold control, and shows in the overlay and
  the Agent actions log as `Press "Save"` with a marker at the element when its box is known. An element with no
  action is clicked at its centre through the normal click, which is what the Viewer then shows.

## Input reliability

While a Viewer holds keys or buttons it sends a keepalive every 150 ms. If the daemon hears no keepalive, key, or
button message from it (frame acks and hover do not count), it releases held keys after 500 ms (under the Target's 600 ms repeat delay, so a stalled link cannot leave the Target
autorepeating), and held modifiers and buttons after 2 seconds, since those type nothing by themselves and a
release mid-stall would type what follows in the wrong case. Each release logs the silence and the keys. A key the
user is still holding when the link stalls stays released until it is pressed again. A closed connection releases everything at once, and a late release for a key already let go is dropped.

The daemon sends one input event at a time, from one dedicated thread that every source (Viewer, Agent, `act`)
queues on in order, so a busy compositor never stalls the async side. It waits for the compositor to read each
event, and rests 4 ms after each key or button event. KWin reorders modifier changes around events it reads in one batch, which types the
wrong case, so this spacing applies however bursty the link is. A burst from a slow link therefore drains at
about 100 key events per second.

On Wi-Fi with power saving on, the link can stall for hundreds of milliseconds (the reference Target on LAN Wi-Fi:
ping max 628 ms, average 70 ms). Held keys then get released and typing lags. Ethernet, or turning power saving
off (`sudo iw dev <device> set power_save off`, not tried here), should avoid it.

## Far links

The Viewer keeps up to three frames in flight, so a long round trip (a Target a continent away, a VPN) costs latency but not frame rate: about 12 fps at +150 ms on top of a LAN, about 20 fps up to +50 ms. When the link is also slow (10 Mbit or less), the daemon lowers JPEG quality and then scale to keep about half the link free for Agent calls; the step shows at the end of the Viewer's stats line (`q50 · 75 %`) and returns to `q75 · 100 %` after the link recovers (it re-checks every 20 s or longer). Text is softer at the low steps. There is no setting for this.

## Undo

```sh
gui-ssh uninstall
```

Stops and disables the service and removes the four installed paths. It keeps the auth token under
`~/.config/gui-ssh/` and the portal grant, and prints the revoke command:

```sh
gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \
  -o /org/freedesktop/impl/portal/PermissionStore \
  -m org.freedesktop.impl.portal.PermissionStore.DeletePermission \
  kde-authorized remote-desktop dev.anuraj.GuiSsh
```
