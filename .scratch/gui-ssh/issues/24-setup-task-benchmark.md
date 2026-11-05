# Setup-task benchmark for the Agent

Type: task (AFK)
Status: harness merged in PR #24; first run waits for Raja's go-ahead (it changes Target settings and takes over input)
Blocked by: 21, 22

## Question

v0.2 success measure. Define ~10 repeatable setup tasks on the Target (e.g. install an app via Discover, change display scale, set a wallpaper, add a keyboard layout, configure a Firefox setting, create a Konsole profile), each with a reset step and a check. Run Claude Code through gui-ssh (+ SSH shell allowed) and record pass rate, tool calls, and time per task, before and after 21/22.

## Answer

Harness built under `bench/` (see `bench/README.md`); **results pending first run.**

- 10 tasks in `bench/tasks/`: wallpaper, night-light, keyboard-layout, konsole-font-size, konsole-profile, default-browser, desktop-shortcut, firefox-homepage (throwaway profile), dolphin-place, kwrite-note. Each has a prompt, `reset`, `check` (reads real state), timeout, risk note, a scripted `solve` oracle and a `restore` to the original values captured before the run. Discover installs, display scale, theme/colour scheme, accounts and network were left out as unsafe.
- `bench/run.sh <host> [task-ids]` runs headless Claude Code (`claude -p`, stream-json, strict MCP config, token only via env) against `http://localhost:7878/mcp`; `--ssh` adds an SSH-only Bash; `--model` defaults to `claude-sonnet-5-5`; `--label` tags runs (before-21 / after-22).
- Records pass/fail, wall time, tool calls by name, errors, turns, cost to `bench/results/<ts>.jsonl` (gitignored) and a markdown table.
- `--dry-run` (no Agent: reset, check fails, solve, check passes, restore, drift check) and `--sandbox` (isolated copy of the config on the Target) validate the tasks without touching live settings. `--restore` recovers from an interrupted run.

| Task | Before 21/22 | After 21/22 |
|---|---|---|
| all 10 | pending first run | pending first run |
