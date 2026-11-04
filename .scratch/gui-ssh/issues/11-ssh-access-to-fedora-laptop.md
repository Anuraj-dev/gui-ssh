# Give the agent SSH access to the Fedora KDE laptop

Type: task (HITL)
Status: open
Blocked by: —

## Question

Raja provides SSH access to the v0 target. Checklist for Raja:
1. On the Fedora laptop: `sudo systemctl enable --now sshd`.
2. Pick the route: same LAN (laptop IP) or Tailscale on both machines (works off-campus; see "Reaching the machine and authenticating, SSH-style").
3. Add this machine's public key to the laptop's `~/.ssh/authorized_keys` (`ssh-copy-id <user>@<host>`).
4. Tell the agent: host/IP, username, and whether sudo is allowed for installs.
5. Confirm a graphical Plasma session is logged in on the laptop.
Resolved when `ssh <user>@<host> true` succeeds from Raja's machine. Record host alias and permissions here (no secrets).
