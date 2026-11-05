# `gui-ssh install`: user-level installer on the Target

Type: task (AFK)
Status: resolved
Blocked by: —

## Question

Installs `~/.local/bin/gui-ssh`, Viewer assets in `~/.local/share/gui-ssh/web/`, the `dev.anuraj.GuiSsh.desktop` file with an absolute `Exec=`, and a `gui-ssh.service` systemd user unit; checks the PermissionStore grant and prints the one-time grant command if missing (never sets it, never the empty app id). `gui-ssh uninstall` reverses it. Done when a clean install on the Target starts with no consent dialog via `systemctl --user start gui-ssh`.

## Answer

Merged in PR #12 (2026-11-05). Verified on the real Target and in Chrome as part of the v0.1 integration run; see the PR description for evidence.
