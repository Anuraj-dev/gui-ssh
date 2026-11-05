# Token auth for the Viewer and MCP

Type: task (AFK)
Status: resolved
Blocked by: —

## Question

Anyone who can reach the tunnel can drive the desktop. Contract: token at `${XDG_CONFIG_HOME:-~/.config}/gui-ssh/token` (0600, 64 hex chars, never regenerated); `gui-ssh token` prints it; `/mcp` needs `Authorization: Bearer <token>`; `/ws` needs `?token=`; Viewer reads `#token=` once, keeps it in sessionStorage, strips the fragment; static files unauthenticated. Done when unauthenticated /ws and /mcp return 401 on the Target and the Viewer + Claude Code work with the token.

## Answer

Merged in PR #10 (2026-11-05). Verified on the real Target and in Chrome as part of the v0.1 integration run; see the PR description for evidence.
