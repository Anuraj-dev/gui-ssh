# Action log: mask typed secrets, log `wait`

Type: task (AFK)
Status: deferred — nice to have; Raja picks it up when it feels essential (2026-11-05)
Blocked by: —

## Question

The Viewer's "Agent actions" log (ticket 23) shows the text the Agent types in full, so a password the Agent types is visible to anyone watching the Viewer. Raja: fine for a prototype that developers watch, not fine as a product. Separately, the `wait` tool is not logged at all, because the action event has no variant for it.

Done when:
- Typed text that is likely a secret is masked in the log and overlay (e.g. `Type “••••••••” (12 chars)`). Options to decide: mask when the focused field is a password field (needs the accessibility tree, ticket 21), an explicit `secret: true` argument on the `type` tool, or a heuristic. Prefer the explicit flag plus a11y once it exists; avoid heuristics that mask normal text.
- `wait` appears in the log with its outcome ("changed after 0.8 s" / "no change in 2.0 s").

## Answer

—
