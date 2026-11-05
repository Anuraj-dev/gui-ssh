# Clipboard between operator, Agent, and Target

Type: research → task
Status: resolved — merged in PR #22 (2026-11-05); verified on the real Target
Blocked by: —

## Question

Text clipboard both ways: Viewer (Chrome) ↔ Target and MCP `clipboard_read`/`clipboard_write` ↔ Target. Research the portal Clipboard interface on xdg-desktop-portal-kde vs Wayland data-control, Chrome clipboard API constraints, and a policy for the Agent reading secrets. Output: `research/19-clipboard.md`, then a build ticket.

## Answer

Built as recommended in `research/19-clipboard.md`: portal Clipboard on the RemoteDesktop session (`crates/portal/src/clipboard.rs`, requested before Start), a typed handle in `crates/clipboard` (size cap, password-hint and fresh-copy policy, fake-backend tests), Viewer messages `clipboard_paste`/`clipboard_pull`/`clipboard`/`clipboard_error`, and MCP `clipboard_read`/`clipboard_write`. The daemon presses V after setting the selection (documented in `docs/target-setup.md`, "Clipboard"). Decision logged in `docs/decisions.md`.
Not covered: images, Mac Cmd+V, a flag to loosen the Agent read policy.
