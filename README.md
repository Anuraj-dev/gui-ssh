<h1 align="center">gui-ssh</h1>

<p align="center">
  SSH, but for the desktop.<br />
  Coding agents drive a remote Linux GUI while you watch from a browser.
</p>

<p align="center">
  <a href="#installation">Install</a>
  ·
  <a href="#running-it">Run</a>
  ·
  <a href="#documentation">Docs</a>
</p>

gui-ssh gives you a live view of a Linux desktop, and gives a coding agent the same screen to work with. You open the desktop in Chrome, watch the Agent click and type, and take over with your first click or key press. The Agent gets screenshots, and mouse, keyboard, clipboard and accessibility tools over MCP.

The daemon runs on the Target, the Linux machine whose desktop you drive, as your own user and without root. It opens one xdg-desktop-portal RemoteDesktop and ScreenCast session on the live KDE Plasma 6 Wayland desktop. It listens on `127.0.0.1:7878` only, so you reach it through an SSH forward. There is no hosted service and no account. This is a v0 prototype, verified on Fedora 43 with KWin 6.6.5.

## What you get

- **A live Viewer in Chrome.** The daemon captures the desktop through PipeWire and streams JPEG frames over a WebSocket at `/ws`. The Viewer keeps up to three frames in flight, so a long link costs latency rather than frame rate.
- **Takeover on your first input.** A click or key press in the Viewer takes control from the Agent. While you hold it, Agent input fails with "human has control", and screenshots keep working. Hold Esc for 1 second, or press "Hand back to agent", to return control.
- **An MCP surface for agents.** The daemon serves MCP over streamable HTTP at `/mcp`. The Agent gets `screenshot`, `zoom`, `wait`, the click and drag tools, `type`, `key`, `scroll`, `clipboard_read` and `clipboard_write`. The `ui_tree`, `ui_find`, `ui_act` and `ui_text` tools read the desktop accessibility tree over AT-SPI, so the Agent can press a control by its name.
- **Settled screenshots after each action.** Click, type, key and scroll return a screenshot once the screen changes and settles, and never wait more than 1.5 s. The Agent sees the result in the same call. Pass `screenshot=false` to skip the image in a chain of actions.
- **Keyboard lock for shortcuts.** Press F1 in the Viewer to go fullscreen and send keys such as Super, Alt+Tab and Ctrl+W to the Target instead of your own machine. F1 itself stays local. How far the compositor honors the lock depends on the desktop, so test it on your machine.
- **Text clipboard in both directions.** Up to 1 MiB of text moves through the portal clipboard. The Agent can read the Target's clipboard only after something was copied since its last click, drag, key or type, and never from a password manager. The clipboard ignores images and other formats.
- **Local only, with tokens.** The daemon rejects any request whose `Host` is not a loopback name, which blocks a web page that rebinds its own hostname. The token lives in `~/.config/gui-ssh/token` with mode 0600. A separate watch-only token opens a view that cannot take control.
- **Every Agent action is logged.** The daemon appends each action to `actions.jsonl` in your state directory, `~/.local/state/gui-ssh/` by default, and rotates the file at about 10 MiB. `gui-ssh log` prints the recent actions. Typed text is not masked yet, so a password the Agent types ends up in that file.

## Installation

gui-ssh runs on the Target, and you control it from your own machine over SSH. The Target needs KDE Plasma 6 on Wayland, Rust 1.90 or newer, and npm for the Viewer build. Nothing needs root.

### Build and install on the Target

Run these in a checkout on the Target:

```sh
cargo build --release
(cd web && npm install && npm run build)
target/release/gui-ssh install --enable
```

`install` copies the binary to `~/.local/bin/gui-ssh` and the Viewer to `~/.local/share/gui-ssh/web/`. It also writes a desktop file and a systemd user unit. `--enable` starts the service with your graphical session. Run `install` again whenever you rebuild, because it replaces the installed files and restarts the service. Pass `--web-dir` if the Viewer was built somewhere else.

### Grant remote desktop access once

Without a grant, KDE shows a consent dialog on the Target at every session start, and that stops an unattended Agent. `install` prints the command below when the grant is missing, but it does not run it. Run it once on the Target:

```sh
gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \
  -o /org/freedesktop/impl/portal/PermissionStore \
  -m org.freedesktop.impl.portal.PermissionStore.SetPermission \
  kde-authorized true remote-desktop dev.anuraj.GuiSsh "['yes']"
```

Grant only `dev.anuraj.GuiSsh`. Never grant the empty app ID, because that authorizes every unsandboxed process.

### Uninstall

```sh
gui-ssh uninstall
```

This stops and disables the service and removes the installed files. It keeps your token and the portal grant, and it prints the command that revokes the grant.

## Running it

### Start the daemon on the Target

```sh
systemctl --user start gui-ssh
journalctl --user -u gui-ssh -f
```

From a plain SSH shell, `systemctl --user` needs `DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$UID/bus` and `XDG_RUNTIME_DIR=/run/user/$UID`.

### Connect from your machine

Run a built `gui-ssh` on your own machine, then:

```sh
gui-ssh connect <ssh-host>
```

`connect` starts the service on the Target, forwards a local port to the daemon over SSH, and opens the Viewer in your browser with the token. It then prints the MCP command for your Agent. Add `--register-mcp` to register the endpoint with the `claude` CLI, or `--watch` to open a view-only Viewer. The command stays in the foreground. Ctrl-C closes the forward, and the daemon keeps running.

Name the Target by its key in `~/.ssh/config` with `HostKeyAlias`, so a new IP address does not prompt you again. The [setup guide](docs/target-setup.md) has an example.

### Tokens

```sh
gui-ssh token            # full token, for the Viewer and /mcp
gui-ssh token --watch    # watch-only token
```

Run these on the Target. The token file is never regenerated once it exists. Delete it and restart the daemon to rotate the token. Share the watch token only over the same SSH forward. A watcher still sees the whole desktop, including anything the Agent types.

### Check a connection that fails

```sh
gui-ssh doctor <ssh-host>
```

`doctor` checks each layer that `connect` depends on, stops at the first broken one, and prints the fix. It changes nothing on either machine.

## Documentation

- [Target setup and running](docs/target-setup.md): install details, tokens, connecting, takeover, keyboard lock, clipboard, accessibility tools, the audit log and uninstalling.
- [Architecture decisions](docs/adr/): one daemon on the live KDE session, and per-OS backends behind one Agent surface.
- [Domain language](CONTEXT.md): what the Target, Viewer, Agent, Takeover, daemon and Tunnel mean in this project.

## License

MIT. See [LICENSE](LICENSE).
