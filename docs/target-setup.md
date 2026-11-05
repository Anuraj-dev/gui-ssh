# Target setup and running (v0)

The **Target** is a Linux machine running KDE Plasma 6 on Wayland (verified: Fedora 43, KWin 6.6.5). gui-ssh runs
there as the logged-in user and opens one xdg-desktop-portal RemoteDesktop + ScreenCast session on the live desktop.
Nothing needs root.

## One-time setup (user level)

1. Build: `cargo build --release` in a checkout, then `cd web && npm install && npm run build` (output in
   `web/dist`).
2. Desktop file, so the portal can register the app id `dev.anuraj.GuiSsh`. `Exec` must be an absolute path that
   exists, otherwise `Registry.Register` fails:

   ```ini
   # ~/.local/share/applications/dev.anuraj.GuiSsh.desktop
   [Desktop Entry]
   Type=Application
   Name=gui-ssh
   Exec=/home/<user>/gui-ssh-build/target/release/gui-ssh
   NoDisplay=true
   ```

3. Pre-grant remote desktop access, so starting a session shows no consent dialog:

   ```sh
   gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \
     -o /org/freedesktop/impl/portal/PermissionStore \
     -m org.freedesktop.impl.portal.PermissionStore.SetPermission \
     kde-authorized true remote-desktop dev.anuraj.GuiSsh "['yes']"
   ```

   Grant only this app id. Never grant the empty app id: that would authorize every unsandboxed process.

## Run

On the Target, as a transient user service. It inherits the session bus from the user manager:

```sh
systemd-run --user --unit=gui-ssh /home/<user>/gui-ssh-build/target/release/gui-ssh \
  serve --web-dir /home/<user>/gui-ssh-build/web/dist
journalctl --user -u gui-ssh -f      # logs
systemctl --user stop gui-ssh        # stop (closes the portal session)
```

From a plain SSH shell instead, set `DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$UID/bus`.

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

## The `wait` tool

`wait(duration=2, until_change=true, region=null)` replaces sleep-and-screenshot. It returns a full screenshot and
"changed after 0.42 s" or "no change in 2.0 s". With `until_change` it returns once the screen (or only `region`,
`[x0, y0, x1, y1]` in screenshot pixels) differs from how it looked at call time and then stays quiet for 150 ms,
or at `duration` (max 10 s). Change is judged on a coarse grayscale grid (about 30 px cells), so a blinking text
cursor or the mouse pointer is ignored; a single typed letter may be too. Thresholds are constants in
`crates/agent/src/change.rs`. With `until_change=false` it just sleeps.

## Input reliability

While a Viewer holds keys or buttons it sends a keepalive every 150 ms. If the daemon hears no keepalive, key, or
button message from it (frame acks and hover do not count), it releases held keys after 500 ms (under the Target's 600 ms repeat delay, so a stalled link cannot leave the Target
autorepeating), and held modifiers and buttons after 2 seconds, since those type nothing by themselves and a
release mid-stall would type what follows in the wrong case. Each release logs the silence and the keys. A key the
user is still holding when the link stalls stays released until it is pressed again. A closed connection releases everything at once, and a late release for a key already let go is dropped.

The daemon sends one input event at a time: it waits for the compositor to read each event, and rests 4 ms after
each key or button event. KWin reorders modifier changes around events it reads in one batch, which types the
wrong case, so this spacing applies however bursty the link is. A burst from a slow link therefore drains at
about 100 key events per second.

On Wi-Fi with power saving on, the link can stall for hundreds of milliseconds (the reference Target on LAN Wi-Fi:
ping max 628 ms, average 70 ms). Held keys then get released and typing lags. Ethernet, or turning power saving
off (`sudo iw dev <device> set power_save off`, not tried here), should avoid it.

## Undo

```sh
systemctl --user stop gui-ssh
gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \
  -o /org/freedesktop/impl/portal/PermissionStore \
  -m org.freedesktop.impl.portal.PermissionStore.DeletePermission kde-authorized remote-desktop dev.anuraj.GuiSsh
rm ~/.local/share/applications/dev.anuraj.GuiSsh.desktop
```
