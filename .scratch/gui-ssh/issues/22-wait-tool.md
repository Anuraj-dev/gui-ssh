# `wait` tool: return when the screen changes

Type: task (AFK)
Status: resolved
Blocked by: —

## Question

Agents sleep-and-screenshot to see whether an action landed. Add MCP `wait` (duration ≤10 s, until_change default true, optional region) that returns the next settled screenshot after a meaningful change, or at the deadline. Done when the Agent's demo needs fewer screenshot calls on the Target.

## Answer

Merged in PR #11 (2026-11-05). Verified on the real Target and in Chrome as part of the v0.1 integration run; see the PR description for evidence.
