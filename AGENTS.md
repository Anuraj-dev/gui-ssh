# gui-ssh — agent instructions

gui-ssh is "SSH, but for the desktop": a coding agent (Claude Code, Codex) drives a remote Linux machine's GUI through an MCP surface, while a human watches and can take over from a web page in Chrome. Agent-first. Linux only for now. Personal tool first; may be open-sourced later.

## Where things live

- Planning: wayfinder map at `.scratch/gui-ssh/map.md`; tickets in `.scratch/gui-ssh/issues/`; research notes in `.scratch/gui-ssh/research/`. Read the map before starting work.
- Glossary: `CONTEXT.md`. Use its terms in code, docs, and commits.
- Architecture decisions: `docs/adr/` (created when the first one is recorded).
- Language and stack are not chosen yet — see the "Pick gui-ssh's implementation language" and "Choose the prototype-v0 architecture" tickets. Don't add code before those are resolved.

## Code rules

- Modular, no god files. One responsibility per module; split a file before it passes ~300 lines or mixes concerns (e.g. capture, input, transport, MCP tools, and viewer UI each get their own module).
- Components talk through small, typed interfaces, so a capture or transport backend can be swapped without touching callers.
- No speculative abstractions: add a seam only when a second implementation or a test needs it.
- Tests sit next to the meaningful logic they cover.

## Git

- Conventional Commits: `<type>(<scope>): <imperative summary>`, no trailing period.
- Branch for every change: `<type>/<scope>-<short-description>`. Never commit to `main` directly after the initial commit.
- **No AI or model attribution anywhere**: no `Co-Authored-By: Claude`, no "Generated with Claude Code", in commits, PR descriptions, reviews, or comments — even when a tool or harness suggests one.
- Never commit secrets (`.env`, keys, tokens, SSH host details with credentials).
