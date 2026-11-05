#!/usr/bin/env bash
# gui-ssh setup-task benchmark runner. See bench/README.md.
#
#   bench/run.sh <host> [options] [task-id...]
#
# Per task: snapshot the Target's original state -> reset to the pre-task state -> run the Agent
# (Claude Code headless over the gui-ssh MCP tunnel) -> check -> restore the original state.
set -uo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(dirname "$HERE")
TASKS_DIR="$HERE/tasks"
RESULTS_DIR="$HERE/results"
STATE_DIR="$HERE/state"

MODEL=claude-sonnet-5-5
SSH_SHELL=0 DRY=0 SOLVE=1 LABEL="" BUDGET=3 PORT=7878 RESTORE_ONLY=0 LIST=0
SANDBOX="" KEEP_SANDBOX=0 TIMEOUT_OVERRIDE=""
HOST="" IDS=()

usage() {
  cat <<'EOF'
usage: bench/run.sh <host> [options] [task-id...]

  <host>                ssh host of the Target (as in `gui-ssh connect <host>`)
  task-id...            tasks to run (default: all). See --list.

  --dry-run             no Agent: snapshot, reset, check (must fail), solve, check (must pass),
                        restore, verify the restore. Validates the task definitions.
  --no-solve            with --dry-run: stop after the first check (never applies the solution)
  --sandbox <dir>       run against a copy of the Target's config in <dir> (must be named
                        gui-ssh-bench-sandbox*, under the Target's $HOME) instead of the live
                        session; task state changes land only there. Combine with --dry-run to
                        validate tasks, or run the Agent against a stand-in MCP server (--port) to
                        smoke-test the harness.
  --keep-sandbox        keep the sandbox dir afterwards
  --restore             restore any state left by an interrupted run, then exit
  --list                list the tasks and exit

  --model <id>          model for the Agent (default claude-sonnet-5-5)
  --ssh                 also allow the Agent an SSH shell: Bash limited to `ssh <host> ...`
  --label <name>        tag stored in the results, e.g. before-21 / after-22
  --budget <usd>        per-task spend cap (default 3)
  --timeout <seconds>   override every task's timeout
  --port <n>            local end of the gui-ssh tunnel (default 7878)
EOF
}

die() { echo "bench: $*" >&2; exit 2; }
log() { printf '[%s] %s\n' "$(date +%H:%M:%S)" "$*" >&2; }

while [ $# -gt 0 ]; do
  case $1 in
    -h | --help) usage; exit 0 ;;
    --dry-run) DRY=1 ;;
    --no-solve) SOLVE=0 ;;
    --sandbox) SANDBOX=${2:?}; shift ;;
    --keep-sandbox) KEEP_SANDBOX=1 ;;
    --restore) RESTORE_ONLY=1 ;;
    --list) LIST=1 ;;
    --model) MODEL=${2:?}; shift ;;
    --ssh) SSH_SHELL=1 ;;
    --label) LABEL=${2:?}; shift ;;
    --budget) BUDGET=${2:?}; shift ;;
    --timeout) TIMEOUT_OVERRIDE=${2:?}; shift ;;
    --port) PORT=${2:?}; shift ;;
    -*) die "unknown option $1 (see --help)" ;;
    *) if [ -z "$HOST" ]; then HOST=$1; else IDS+=("$1"); fi ;;
  esac
  shift
done

task_meta() { ( set +u; source "$1" 2>/dev/null; printf '%s' "${!2}" ); } # <task file> <variable>
all_task_files() { ls "$TASKS_DIR"/[0-9]*.sh; }
task_file() { # <id>
  local f
  for f in $(all_task_files); do [ "$(task_meta "$f" TASK_ID)" = "$1" ] && { echo "$f"; return; }; done
  die "unknown task: $1"
}

if [ "$LIST" = 1 ]; then
  for f in $(all_task_files); do printf '%-18s %4ss  %s\n' "$(task_meta "$f" TASK_ID)" "$(task_meta "$f" TASK_TIMEOUT)" "$(task_meta "$f" TASK_PROMPT | cut -c1-90)"; done
  exit 0
fi

[ -n "$HOST" ] || { usage >&2; exit 2; }
for t in jq python3 ssh base64; do command -v "$t" >/dev/null || die "missing local tool: $t"; done
[ "$DRY" = 0 ] && [ "$RESTORE_ONLY" = 0 ] && { command -v claude >/dev/null || die "missing local tool: claude"; command -v curl >/dev/null || die "missing local tool: curl"; }

SSH_OPTS=(-o BatchMode=yes -o ConnectTimeout=10)
REAL_HOME=$(ssh "${SSH_OPTS[@]}" "$HOST" 'printf %s "$HOME"') || die "cannot ssh to $HOST"
[ -n "$REAL_HOME" ] || die "empty remote HOME"

PRELUDE=""
STATE_SUB=$HOST
if [ -n "$SANDBOX" ]; then
  case $(basename "$SANDBOX") in gui-ssh-bench-sandbox*) ;; *) die "sandbox dir must be named gui-ssh-bench-sandbox*" ;; esac
  case $SANDBOX in /*) ;; *) SANDBOX="$REAL_HOME/$SANDBOX" ;; esac
  [ "$SANDBOX" != "$REAL_HOME" ] || die "sandbox must not be the real home"
  PRELUDE="export HOME='$SANDBOX' XDG_CONFIG_HOME='$SANDBOX/.config' XDG_DATA_HOME='$SANDBOX/.local/share' XDG_CACHE_HOME='$SANDBOX/.cache' BENCH_NO_LIVE=1"
  STATE_SUB="$HOST-sandbox"
fi

mkdir -p "$STATE_DIR/$STATE_SUB" "$RESULTS_DIR"
chmod 700 "$STATE_DIR" "$STATE_DIR/$STATE_SUB"
umask 077

if [ ${#IDS[@]} -eq 0 ]; then
  for f in $(all_task_files); do IDS+=("$(task_meta "$f" TASK_ID)"); done
fi

CHECK_WAIT=0
# run_remote <task file|-> <function> [snapshot file]: run one function on the Target.
run_remote() {
  local tf=$1 fn=$2 snap=${3:-}
  {
    [ -n "$PRELUDE" ] && printf '%s\n' "$PRELUDE"
    cat "$HERE/lib/remote.sh"
    [ "$tf" != - ] && cat "$tf"
    [ -n "$snap" ] && printf 'SNAPSHOT_B64=%s\n' "$(base64 -w0 <"$snap")"
    printf 'BENCH_CHECK_WAIT=%s\n' "$CHECK_WAIT"
    if [ "$fn" = bench_seed ]; then printf 'bench_seed %q\n' "$REAL_HOME"; else printf 'bench_main %s\n' "$fn"; fi
  } | ssh "${SSH_OPTS[@]}" "$HOST" bash -s
}

CURRENT=""   # task id whose original state is captured but not yet restored
snap_path() { echo "$STATE_DIR/$STATE_SUB/$1.snapshot"; }

take_snapshot() { # <id> <task file> <out>
  run_remote "$2" snapshot >"$3.tmp" && mv "$3.tmp" "$3"
}

restore_task() { # <id> <task file>: restore, verify against the snapshot, drop the snapshot on success
  local id=$1 tf=$2 snap again drift=0 try
  snap=$(snap_path "$id")
  RESTORE_OK=0 RESTORE_DRIFT=0
  if run_remote "$tf" restore "$snap"; then
    again=$(mktemp)
    for try in 1 2 3 4; do
      run_remote "$tf" snapshot >"$again" || true
      if cmp -s "$snap" "$again"; then drift=0; break; fi
      drift=1
      sleep 4
    done
    if [ $drift = 1 ]; then
      log "restore drift in $id (state differs from the original):"
      python3 -I "$HERE/lib/snapdiff.py" "$snap" "$again" >&2
    fi
    rm -f "$again"
    RESTORE_OK=1 RESTORE_DRIFT=$drift
    rm -f "$snap"
  else
    log "RESTORE FAILED for $id; original state kept in $snap. Fix, then: bench/run.sh $HOST --restore $id"
  fi
  [ $RESTORE_OK = 1 ]
}

on_exit() {
  if [ -n "$CURRENT" ]; then
    log "interrupted; restoring $CURRENT"
    restore_task "$CURRENT" "$(task_file "$CURRENT")" || true
  fi
  [ -n "${WORK:-}" ] && rm -rf "$WORK"
  if [ -n "$SANDBOX" ] && [ "$KEEP_SANDBOX" = 0 ]; then
    case $(basename "$SANDBOX") in gui-ssh-bench-sandbox*) ssh "${SSH_OPTS[@]}" "$HOST" "rm -rf -- '$SANDBOX'" ;; esac
  fi
}
trap on_exit EXIT
trap 'exit 130' INT TERM

# --- restore-only ---------------------------------------------------------------------------
if [ "$RESTORE_ONLY" = 1 ]; then
  rc=0
  for id in "${IDS[@]}"; do
    [ -f "$(snap_path "$id")" ] || continue
    log "restoring $id from its saved snapshot"
    restore_task "$id" "$(task_file "$id")" || rc=1
  done
  exit $rc
fi

# Refuse to start over an unrestored run: re-snapshotting would record the modified state as original.
for id in "${IDS[@]}"; do
  [ -f "$(snap_path "$id")" ] && die "unrestored snapshot for '$id' ($(snap_path "$id")). Run: bench/run.sh $HOST --restore"
done

RUN_ID=$(date +%Y%m%dT%H%M%S)
OUT_JSONL="$RESULTS_DIR/$RUN_ID.jsonl"
OUT_DIR="$RESULTS_DIR/$RUN_ID"
mkdir -p "$OUT_DIR"
WORK=$(mktemp -d)

if [ -n "$SANDBOX" ]; then
  log "seeding sandbox $SANDBOX"
  run_remote - bench_seed || die "sandbox seeding failed"
fi

# --- Agent plumbing ------------------------------------------------------------------------
GUI_SSH_TOKEN=""
agent_preflight() {
  local code
  code=$(curl -s -o /dev/null -m 5 -w '%{http_code}' "http://localhost:$PORT/mcp")
  [ "$code" = 401 ] || die "no gui-ssh daemon behind localhost:$PORT (got HTTP $code; expected 401). Start the tunnel: gui-ssh connect $HOST"
  GUI_SSH_TOKEN=$(ssh "${SSH_OPTS[@]}" "$HOST" 'PATH="$HOME/.local/bin:$PATH" gui-ssh token') || die "could not read the token from $HOST"
  [ -n "$GUI_SSH_TOKEN" ] || die "empty token"
  printf 'header = "Authorization: Bearer %s"\n' "$GUI_SSH_TOKEN" >"$WORK/curl.cfg"
  code=$(curl -s -o /dev/null -m 5 -w '%{http_code}' -K "$WORK/curl.cfg" "http://localhost:$PORT/mcp")
  [ "$code" != 401 ] && [ "$code" != 403 ] && [ "$code" != 000 ] || die "daemon rejected the token (HTTP $code)"
  # The token reaches Claude Code only through the environment; the file holds a placeholder.
  cat >"$WORK/mcp.json" <<JSON
{"mcpServers":{"gui-ssh":{"type":"http","url":"http://localhost:$PORT/mcp","headers":{"Authorization":"Bearer \${GUI_SSH_TOKEN}"}}}}
JSON
}

SYS_PROMPT="You are operating a remote Linux desktop (KDE Plasma 6, Wayland) through the gui-ssh MCP tools: you see it by screenshot and act with mouse and keyboard. Complete the user's task on that desktop. When finished, reply with one line: DONE, or FAILED: <reason>."
[ "$SSH_SHELL" = 1 ] && SYS_PROMPT="$SYS_PROMPT You may also run commands on the machine with the Bash tool, but only as \`ssh $HOST '<command>'\`."

run_agent() { # <id> <prompt> <timeout> -> sets AGENT_JSON, TIMED_OUT
  local id=$1 prompt=$2 limit=$3 rc tools allowed
  if [ "$SSH_SHELL" = 1 ]; then tools=Bash allowed="mcp__gui-ssh,Bash(ssh:*)"; else tools="" allowed="mcp__gui-ssh"; fi
  (
    cd "$WORK" && GUI_SSH_TOKEN=$GUI_SSH_TOKEN timeout --kill-after=15 "$limit" claude -p "$prompt" \
      --model "$MODEL" --mcp-config "$WORK/mcp.json" --strict-mcp-config --setting-sources "" \
      --tools "$tools" --allowedTools "$allowed" --permission-mode dontAsk \
      --max-budget-usd "$BUDGET" --append-system-prompt "$SYS_PROMPT" \
      --output-format stream-json --verbose --no-session-persistence \
      2>"$OUT_DIR/$id.stderr.txt" </dev/null
  ) | GUI_SSH_TOKEN=$GUI_SSH_TOKEN python3 -I "$HERE/lib/parse_stream.py" --out "$OUT_DIR/$id.stream.jsonl" >"$WORK/summary.json"
  rc=${PIPESTATUS[0]}
  TIMED_OUT=false
  [ "$rc" = 124 ] || [ "$rc" = 137 ] && TIMED_OUT=true
  AGENT_JSON=$(cat "$WORK/summary.json" 2>/dev/null)
  [ -n "$AGENT_JSON" ] || AGENT_JSON='{}'
}

now() { date +%s.%N; }
yn() { [ "$1" = 0 ] && echo true || echo false; } # shell status -> JSON bool

# --- main loop -----------------------------------------------------------------------------
rc_all=0
for id in "${IDS[@]}"; do
  tf=$(task_file "$id")
  prompt=$(task_meta "$tf" TASK_PROMPT)
  prompt=${prompt//__HOME__/$REAL_HOME}
  limit=${TIMEOUT_OVERRIDE:-$(task_meta "$tf" TASK_TIMEOUT)}
  snap=$(snap_path "$id")

  log "== $id: $(task_meta "$tf" TASK_RISK)"
  log "snapshot"
  take_snapshot "$id" "$tf" "$snap" || { log "snapshot failed; skipping $id"; rc_all=1; continue; }
  CURRENT=$id

  reset_rc=0
  log "reset"
  run_remote "$tf" reset "$snap" || reset_rc=$?

  if [ "$DRY" = 1 ]; then
    pre=1 solve_rc=0 post=1
    if [ $reset_rc = 0 ]; then
      CHECK_WAIT=0 run_remote "$tf" check "$snap" && pre=0
      if [ "$SOLVE" = 1 ]; then
        log "solve"
        run_remote "$tf" solve "$snap" || solve_rc=$?
        CHECK_WAIT=15 run_remote "$tf" check "$snap" && post=0
      fi
    fi
    restore_task "$id" "$tf"; CURRENT=""
    ok=false
    if [ $reset_rc = 0 ] && [ $pre != 0 ] && [ $RESTORE_OK = 1 ] && [ $RESTORE_DRIFT = 0 ] && { [ "$SOLVE" = 0 ] || { [ $solve_rc = 0 ] && [ $post = 0 ]; }; }; then ok=true; fi
    [ $ok = true ] || rc_all=1
    log "dry-run $id: reset_rc=$reset_rc check_before_rc=$pre solve_rc=$solve_rc check_after_rc=$post restore_ok=$RESTORE_OK drift=$RESTORE_DRIFT -> $([ $ok = true ] && echo ok || echo FAIL)"
    jq -cn --arg run_id "$RUN_ID" --arg host "$HOST" --arg task "$id" --arg label "$LABEL" \
      --argjson reset_ok "$(yn $reset_rc)" --argjson pre_check_failed "$([ $pre != 0 ] && echo true || echo false)" \
      --argjson solve_ok "$(yn $solve_rc)" --argjson post_check_passed "$(yn $post)" \
      --argjson restore_ok "$(yn $((1 - RESTORE_OK)))" --argjson restore_drift "$([ $RESTORE_DRIFT = 1 ] && echo true || echo false)" \
      --argjson solve_ran "$([ $SOLVE = 1 ] && echo true || echo false)" --argjson ok "$ok" \
      '{mode:"dry-run",run_id:$run_id,host:$host,task:$task,label:$label,reset_ok:$reset_ok,
        pre_check:(if $pre_check_failed then "fails (expected)" else "PASSES (bad)" end),
        solve:(if ($solve_ran | not) then "skipped" elif $solve_ok then "ok" else "failed" end),
        post_check:(if ($solve_ran | not) then "skipped" elif $post_check_passed then "passes" else "FAILS" end),
        restore_ok:$restore_ok,restore_drift:$restore_drift,ok:$ok}' >>"$OUT_JSONL"
    continue
  fi

  if [ $reset_rc != 0 ]; then
    log "reset failed for $id; not running the Agent"
    restore_task "$id" "$tf"; CURRENT=""; rc_all=1
    continue
  fi

  [ -n "$GUI_SSH_TOKEN" ] || agent_preflight
  log "agent ($MODEL, ssh shell: $([ $SSH_SHELL = 1 ] && echo yes || echo no), limit ${limit}s)"
  t0=$(now)
  run_agent "$id" "$prompt" "$limit"
  t1=$(now)
  wall=$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.1f", b - a}')

  log "check"
  CHECK_WAIT=20 run_remote "$tf" check "$snap"; check_rc=$?
  restore_task "$id" "$tf"; CURRENT=""
  [ $check_rc = 0 ] || rc_all=1
  log "$id: $([ $check_rc = 0 ] && echo PASS || echo FAIL) in ${wall}s"

  jq -cn --arg ts "$(date -Is)" --arg run_id "$RUN_ID" --arg label "$LABEL" --arg host "$HOST" --arg model "$MODEL" \
    --argjson ssh_shell "$([ $SSH_SHELL = 1 ] && echo true || echo false)" --arg task "$id" \
    --argjson passed "$(yn $check_rc)" --argjson wall_s "$wall" --argjson timed_out "$TIMED_OUT" \
    --argjson restore_ok "$(yn $((1 - RESTORE_OK)))" --argjson restore_drift "$([ $RESTORE_DRIFT = 1 ] && echo true || echo false)" \
    --argjson agent "$AGENT_JSON" \
    '{mode:"agent",ts:$ts,run_id:$run_id,label:$label,host:$host,model:$model,ssh_shell:$ssh_shell,task:$task,
      passed:$passed,wall_s:$wall_s,timed_out:$timed_out,restore_ok:$restore_ok,restore_drift:$restore_drift}
     + ($agent | {tool_calls:(.tool_calls // 0),tool_calls_by_name:(.tool_calls_by_name // {}),tool_errors:(.tool_errors // 0),
                  turns,cost_usd,is_error,input_tokens,output_tokens,final_text})' >>"$OUT_JSONL"
done

if [ -s "$OUT_JSONL" ]; then
  python3 -I "$HERE/lib/report.py" "$OUT_JSONL" | tee "$RESULTS_DIR/$RUN_ID.md"
  log "results: $OUT_JSONL (summary $RESULTS_DIR/$RUN_ID.md, transcripts $OUT_DIR/)"
fi
exit $rc_all
