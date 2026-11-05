# `wait` tool: return when the screen changes

Type: task (AFK)
Status: in progress (branch feat/agent-wait-tool)
Blocked by: —

## Question

Agents sleep-and-screenshot to see whether an action landed. Add MCP `wait` (duration ≤10 s, until_change default true, optional region) that returns the next settled screenshot after a meaningful change, or at the deadline. Done when the Agent's demo needs fewer screenshot calls on the Target.

## Answer

—
