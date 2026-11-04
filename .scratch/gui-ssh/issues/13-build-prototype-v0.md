# Build prototype v0

Type: task (AFK)
Status: resolved
Blocked by: 06

## Question

Build the v0 described by "Spec prototype v0: scope, demo, and success test" via the `ship` skill, in a worktree on a feature branch. A worker agent (opus-high) implements; the map driver scopes, reviews, integrates, and runs the real-laptop gate. Done when the spec's success test passes on the Fedora laptop, with evidence (screenshots or recording). Not before the spec is decided.

## Answer

Built and merged: PR #4 (`feat/daemon-v0`, head c762fc2, merged as 7f08e4f on 2026-11-05). The spec's success test passed on the Fedora laptop:

- No consent dialog: the portal session starts from the PermissionStore grant (`session ready elapsed=26ms`).
- MCP-only demo (`claude -p` with only the gui-ssh tools, 113 turns): Konsole `uname -a; uptime` quoted exactly; Firefox search and summary; a Viewer click mid-run refused the agent's next input with "human has control ..."; the human typed; Hand back; the agent screenshotted, noticed the change, and finished.
- Per-Viewer control labels (You / Another Viewer / Agent); last press wins; wheel never takes control; closing the holder's tab keeps control with the human; any Viewer can hand back.
- Measured over an SSH tunnel on the laptop's Wi-Fi: MCP `type` to next frame median 149 ms (n=20); Viewer input to visible median 88 ms; 13 fps typing burst (20 fps cap).
- Byte-compare typing (509 B and 4005 B, zero and realistic gaps, Viewer and MCP): identical; 0 EAGAIN warnings since the backpressure fix.
- Listens on 127.0.0.1:7878 only (`ss -ltnp`); loopback Host/Origin guard returns 403 to a rebinding Host.
- `cargo test --workspace` all pass, `clippy -D warnings` clean, web tests 10/10 (maintainer re-ran all three).

Known limits are in `docs/target-setup.md`: a key held through a link stall over 500 ms is released, Wi-Fi power save on the Target causes stalls, and input drains at about 100 key events per second.
