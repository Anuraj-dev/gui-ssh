# Could trycua/cua be gui-ssh's base instead of building one?

Type: research
Status: resolved
Blocked by: —

## Question

Surfaced by "How coding agents should see and act on a remote desktop": trycua/cua claims Linux/Omarchy images, an MCP-capable Cua Driver, and Spaces ("you and your agents on the same desktop, each with your own cursor"). Can it run on a remote Linux box (or Raja's own machine) and be reached from a browser tab + Claude Code MCP? Exactly which components carry which license (MIT / FSL-1.1-MIT / AGPL), and what that means for a personal tool vs a product? Install footprint, Wayland/Hyprland support, browser viewer story, maturity.

## Answer

Findings: [research/07-evaluate-cua-as-base.md](../research/07-evaluate-cua-as-base.md).
Not a drop-in base. Reusable: **Cua Driver** (MIT) — ready MCP server for Linux (`claude mcp add --transport stdio cua-driver -- cua-driver mcp`), but local stdio, so it must run on the target (or be SSH-wrapped). Not reusable for a product: **Spaces** (human view + shared cursors) is FSL-1.1-MIT (competing-use restriction), app-based with no documented browser viewer, optional cua.ai relay. Hyprland/Omarchy unvalidated — only GNOME Wayland (portal/libei) is accepted, and Hyprland lacks the RemoteDesktop portal. Very high churn (daily releases, deprecations, license changes). So: the browser viewer still has to come from the streaming stacks; Cua Driver is a candidate for the agent MCP layer, compared against writing our own.
