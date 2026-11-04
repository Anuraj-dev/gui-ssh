# gui-ssh

Browser GUI access to remote machines — "SSH, but for the desktop" — drivable by humans and coding agents (Claude Code, Codex).

Status: prototype v0. A Rust daemon (`crates/`) on a KDE Plasma Wayland Target serves a live Viewer (`web/`) and an
MCP surface with computer-use actions, both on localhost behind `ssh -L`. Setup and running: `docs/target-setup.md`.

Planning lives in `.scratch/gui-ssh/map.md` (wayfinder map).
