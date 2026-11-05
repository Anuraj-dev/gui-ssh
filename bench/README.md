# Setup-task benchmark

Repeatable setup tasks for the v0.2 success measure: can a coding Agent
(headless Claude Code) configure the Target's desktop through gui-ssh? Each task has a prompt,
a `reset` that puts the Target in a known "not done" state, a `check` that reads real state
(config files, D-Bus, process list, never screenshots), a timeout, and a `restore` that puts
back the values captured before the run.

Results so far: first run 2026-11-05, 10/10 GUI-only (356 s, 140 tool calls, $0.97) and 10/10 with `--ssh` (184 s, 62 tool calls, $0.43).

## Requirements

Local: `ssh`, `jq`, `python3`, `curl`, `timeout`, `claude` (Claude Code). Target: the gui-ssh
daemon running, a Plasma Wayland session, KDE tools (`kreadconfig6`, `kwriteconfig6`, `gdbus`),
Firefox, Konsole, Dolphin, KWrite.

The Agent reaches the Target at `http://localhost:<port>/mcp`, so open the tunnel first:
`gui-ssh connect <host>` (port 7878). The token comes from `ssh <host> gui-ssh token` and is
passed only through the `GUI_SSH_TOKEN` environment variable of the `claude` process (the MCP
config references `${GUI_SSH_TOKEN}`). It is never printed, never written to disk by the
runner, and it is redacted from saved transcripts.

## Running

```sh
bench/run.sh <host> --list                                   # tasks, timeouts, risk notes

# 1. Validate the task definitions in a throwaway copy of the config (no live session changes):
bench/run.sh <host> --sandbox gui-ssh-bench-sandbox-1 --dry-run

# 2. Same on the REAL session (changes settings temporarily, then restores). Ask first:
bench/run.sh <host> --dry-run [task-id...]

# 3. The benchmark itself (real session, Agent drives gui-ssh):
bench/run.sh <host> --label before-21 [--ssh] [task-id...]

# After an interrupted run:
bench/run.sh <host> --restore
```

Options: `--model <id>` (default `claude-sonnet-5-5`), `--ssh` (also allow the Agent a Bash tool
limited to `ssh <host> ...`), `--label`, `--budget <usd>` (per task, default 3), `--timeout <s>`,
`--port <n>`, `--no-solve`, `--keep-sandbox`.

Run once without `--ssh` (GUI only) and once with it; compare labels such as `before-21` and
`after-22`.

### Dry run

A dry run uses no Agent. Per task: snapshot, reset, `check` (must fail), `solve` (a scripted
oracle that does the task directly), `check` (must pass), restore, then re-snapshot and compare
with the original (drift report). A task whose dry run passes has a working reset, check, and
restore.

## Output

`bench/results/<timestamp>.jsonl` (one record per task) and `<timestamp>.md` (summary table),
plus `<timestamp>/<task>.stream.jsonl` transcripts (image data and the token removed). Both
directories are gitignored. A record has: task, passed, wall seconds, tool calls total and by
name (`tool_use` blocks, deduplicated by id), tool errors, turns, cost, tokens, timed-out flag,
restore status and drift, model, label, SSH-shell flag.

Parsing lives in `lib/parse_stream.py`; tests (fixtures in `fixtures/`) run with
`python3 -I bench/lib/test_bench.py`.

## Tasks

| id | What the Agent is asked to do | Check |
|---|---|---|
| wallpaper | set the wallpaper to a generated solid-colour PNG | screen-0 containments use that image |
| night-light | Night Light always on at about 3000K | `kwinrc` NightColor keys |
| keyboard-layout | add German as a second layout, US stays first and active | `kxkbrc` LayoutList |
| konsole-font-size | default Konsole profile font size 16 | profile file Font= line |
| konsole-profile | create a profile named gui-ssh-bench, default unchanged | profile file exists, default same |
| default-browser | make Firefox the default browser | `mimeapps.list` http/https and `BrowserApplication` |
| desktop-shortcut | put a Konsole launcher on the Desktop | desktop entry in `~/Desktop` starting Konsole |
| firefox-homepage | in a throwaway Firefox profile, set homepage to `https://example.org/` | profile `prefs.js` |
| dolphin-place | add `~/Documents/gui-ssh-bench-places` to Places | `user-places.xbel` entry |
| kwrite-note | create `~/Documents/gui-ssh-bench-note.txt` containing `benchmark ok` | file content |

Deliberately left out: installs (Discover/dnf, needs sudo or network), display scale or
resolution, theme and colour-scheme changes (the `kdeglobals` is heavily customised), accounts,
passwords, network configuration.

## Safety

- **Snapshot before reset.** The original values are written to `bench/state/<host>/<task>.snapshot`
  before anything changes. If one already exists (an earlier run died), the runner refuses to
  start; run `--restore` first.
- **Restore always.** Restore runs after every task and from an EXIT/INT/TERM trap. It removes
  entries the run added in tracked locations, restores files and KDE keys, and stops apps only
  if they were not running before. Afterwards it re-snapshots and compares with the original; any
  difference is reported as drift.
- **Firefox runs in a throwaway profile** under `~/.cache/gui-ssh-bench`. The reset launches a
  second Firefox window with that profile; restore kills only processes started with that path.
- **Do not use the Target during a run.** Tasks change visible settings and open windows, and
  the Agent takes over the mouse and keyboard. Do not edit the touched settings or save files to
  the Desktop or Documents meanwhile; restore would overwrite them.
- **Agent scope.** The Agent runs in an empty temp dir with `--strict-mcp-config`, no setting
  sources, only the gui-ssh MCP tools (plus `Bash(ssh:*)` with `--ssh`), `--permission-mode
  dontAsk`, and a per-task budget cap. Note that `dontAsk` can still auto-allow read-only local
  commands (such as `ls`) under `Bash`.
- **Sandbox mode** redirects HOME and XDG dirs to a copy under `~/gui-ssh-bench-sandbox*` and
  skips live D-Bus and process-killing calls. It validates the file logic, not the live-apply
  paths.

## Not yet verified on the real session

Live Plasma wallpaper apply and restore; `kwriteconfig6 --notify` plus keyboard-daemon reload;
KWin reload for Night Light; the Firefox reset launch and `prefs.js` flush timing; killing apps
started during a run. The first real `--dry-run` confirms these.
