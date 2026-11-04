# gui-ssh glossary

- **Target** — the remote Linux machine whose desktop is being driven (v0: Raja's Fedora KDE laptop).
- **Viewer** — the web page in Chrome where a human watches the Target's desktop and can take over. Not a native app, not a custom browser.
- **Agent** — a coding agent (Claude Code, Codex) that observes and acts on the Target's desktop. The primary user.
- **Agent surface** — the MCP server that gives an Agent screenshot/click/type/key/scroll actions on the Target.
- **Takeover** — the human's first input in the Viewer seizes control from the Agent; while held, Agent input is refused (screenshots still work) until the human presses **Hand back**.
- **Daemon** — the gui-ssh process on the Target: one portal capture/input session serving both the Viewer and the Agent surface, bound to localhost.
- **Tunnel** — the private network path from Viewer/Agent to the Target (v0: SSH port-forward on the LAN; later Tailscale or a relay); nothing is exposed publicly.
