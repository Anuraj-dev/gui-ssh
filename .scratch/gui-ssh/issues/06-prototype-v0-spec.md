# Spec prototype v0: scope, demo, and success test

Type: grilling
Status: resolved
Blocked by: 05

## Question

What exactly does prototype v0 do end-to-end (the demo script), what's deliberately left out, and what observable test proves it works — e.g. "Claude Code, via MCP, opens a terminal on the remote desktop and runs a command while Raja watches in a browser tab"?

## Answer

Grilled with Raja 2026-11-04. Raja picked the demo; the rest was proposed and not objected to.

**Setup.** The Daemon runs on `fedora-kde` as a user service, started over SSH. On Omarchy, Raja runs one `ssh -L` and opens `localhost:<port>` in Chrome (the Viewer). Claude Code on Omarchy connects to the Agent surface (MCP over Streamable HTTP) through the same tunnel.

**Demo script** (Raja: option c):
1. Claude Code, using only the gui-ssh MCP tools, opens Konsole on the live Plasma desktop, runs `uname -a; uptime`, and reports the output it read from a screenshot.
2. It opens Firefox, searches for something, and starts summarising the page.
3. Midway, Raja clicks in the Viewer and takes over. The Agent's next input action is refused with "human has control". Raja types something himself.
4. Raja presses **Hand back**. The Agent takes a screenshot, notices what changed, and finishes the task.

**Success test** (all pass, with evidence: screenshots or a recording plus command output):
1. The Daemon starts with **no consent dialog** on the Target.
2. The Viewer shows the live desktop; frames per second and action→visible latency are measured and reported (the bar is "feels interactive on LAN"; numbers recorded, not gated).
3. Claude Code completes the demo script through the MCP tools only.
4. Takeover: a Viewer click refuses the Agent's next input with "human has control"; Hand back restores it.
5. The Daemon listens only on 127.0.0.1 (`ss -ltnp` on the Target).
6. `cargo test` and `cargo clippy --workspace --all-targets` are clean.

**Left out of v0:** audio, clipboard sync, file transfer, multiple monitors, session recording, packaging/installer, auth, access off the LAN.
