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

The daemon listens on `127.0.0.1:7878` only (`--port` to change). It has no authentication: reach it through SSH.

On the operator machine:

```sh
ssh -N -L 7878:127.0.0.1:7878 <target>
```

- **Viewer**: open `http://localhost:7878/` in Chrome.
- **Agent**: Claude Code MCP server `{"type": "http", "url": "http://localhost:7878/mcp"}`, for example
  `claude mcp add --transport http gui-ssh http://localhost:7878/mcp`.

## Takeover

The first click or key press in the Viewer gives the human control. Hovering or scrolling over the Viewer does
not: while the Agent drives, those are dropped, not forwarded. While the human holds control, an amber banner
reads "You have control", Agent input tools fail with "human has control", and `screenshot` and `zoom` keep
working. **Hand back to agent** in the banner, or holding Esc for 1 second on the Viewer, returns control to the
Agent; that Esc hold never reaches the Target, while a short Esc tap is forwarded as Esc. Input on the Target's
own physical keyboard and mouse is not tracked.

Known v0 limitation: the Target autorepeats any key held longer than its repeat delay. If the Viewer's
connection stalls between a key press and its release, the key keeps repeating on the Target until the release
arrives or the connection closes.

## Undo

```sh
systemctl --user stop gui-ssh
gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \
  -o /org/freedesktop/impl/portal/PermissionStore \
  -m org.freedesktop.impl.portal.PermissionStore.DeletePermission kde-authorized remote-desktop dev.anuraj.GuiSsh
rm ~/.local/share/applications/dev.anuraj.GuiSsh.desktop
```
