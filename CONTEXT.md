# gui-ssh glossary

- **Target** — the remote Linux machine whose desktop is being driven (v0: Raja's Fedora KDE laptop).
- **Viewer** — the web page in Chrome where a human watches the Target's desktop and can take over. Not a native app, not a custom browser.
- **Agent** — a coding agent (Claude Code, Codex) that observes and acts on the Target's desktop. The primary user.
- **Agent surface** — the MCP server that gives an Agent screenshot/click/type/key/scroll actions on the Target.
- **Takeover** — the human seizing input from the Agent in the Viewer (and handing it back).
- **Tunnel** — the private network path from Viewer/Agent to the Target (SSH port-forward or Tailscale); nothing is exposed publicly.
