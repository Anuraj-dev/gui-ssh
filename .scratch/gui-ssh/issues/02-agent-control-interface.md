# How coding agents should see and act on a remote desktop

Type: research
Status: resolved
Blocked by: —

## Question

What are the existing ways for an LLM coding agent (Claude Code, Codex) to observe and control a remote GUI desktop, and which open-source projects already do it? Cover: (a) agent drives a browser tab showing the remote desktop (Chrome MCP on a noVNC page); (b) a dedicated MCP server exposing screenshot/click/type/key/scroll against the remote machine (VNC-, xdotool/ydotool-, or RDP-backed); (c) Anthropic computer-use tool spec + reference container, OpenAI computer-use; (d) accessibility-tree access on Linux (AT-SPI) as a cheaper structured alternative to pixels; (e) agent desktop sandboxes / prior art: trycua/cua, Bytebot, e2b desktop, HuggingFace ScreenEnv, OSWorld harness, Kasm, Scrapybara, any existing VNC/RDP MCP servers. For each: how screenshots/actions flow, coordinate scaling, latency per action, license, maturity, whether a human can watch/take over the same session.

## Answer

Findings: [research/02-agent-control-interface.md](../research/02-agent-control-interface.md).
Common shape across prior art: one display (Xvfb/X + VNC), human attaches via noVNC, agent is just another client → takeover is nearly free. For Claude Code/Codex the clean agent surface is a custom MCP server mirroring Anthropic's `computer_toolset_20260801` vocabulary (screenshot, zoom, click, type, key, scroll…), with gui-ssh owning coordinate scaling (≤2,576 px long edge; ~1280×800 recommended). Driving a noVNC tab via a browser MCP works with zero code but has canvas/keyboard-focus risk (untested). Existing VNC MCP servers are small/low-maturity → reference or fork, not dependency. trycua/cua is the most developed prior art (shared human/agent cursors) but mixed MIT/FSL/AGPL licensing; Bytebot archived 2026-03-07. AT-SPI is an optional second channel, needs a remote-side component.
