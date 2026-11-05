# `gui-ssh connect <host>`: one command to connect

Type: task (AFK)
Status: resolved
Blocked by: 16, 18

## Question

Replace the three manual steps (ssh -L, open Chrome, claude mcp add). On the operator machine: start `gui-ssh.service` and read the token over one ssh call, open the forward (default 7878→7878, stable port), wait until it answers, open the Viewer with `#token=`, print the `claude mcp add ... --header` command (`--register-mcp` runs it at user scope), stay in the foreground until Ctrl-C. Done when Raja goes from nothing to a live Viewer + working MCP with one command.

## Answer

Merged in PR #13 (2026-11-05). Verified on the real Target and in Chrome as part of the v0.1 integration run; see the PR description for evidence.
