# Helpers executed ON THE TARGET. bench/run.sh assembles: this file + an optional environment
# prelude + one task file + the snapshot + a final `bench_main <function>` line, and pipes it to
# `ssh <host> bash -s`. Keep the dispatch line last: bash reads the script from stdin, so nothing
# after it may be consumed by a command that reads stdin.
#
# Snapshot format (what `snapshot` prints, what `restore` reads back from $SNAPSHOT): one record
# per line, fields separated by `|`. Paths and values are base64 so they can hold any byte.
#   kde|<file>|<group/path>|<key>|unset            KDE config key that was absent
#   kde|<file>|<group/path>|<key>|set|<b64 value>  KDE config key and its value
#   file|<b64 path>|absent                         file that did not exist
#   file|<b64 path>|present|<mode>|<b64 content>
#   link|<b64 path>|<b64 target>
#   path|<b64 path>|absent|present                 path whose existence is the state (removed if absent before)
#   names|<b64 dir>|<b64 name>                     entry that existed in a dir (new entries are removed)
#   scope|<b64 dir>                                dir whose entries are tracked by `names`
#   proc|<name>|0|1                                process that was not / was running
# Task-specific records (for example `wall|...`) are ignored by restore_snapshot.

BENCH_CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/gui-ssh-bench"
BENCH_UNSET='__bench_unset__'

b64() { base64 -w0; }
unb64() { base64 -d; }
die() { echo "bench: $*" >&2; exit 2; }

# The ssh shell has no desktop session; point it at the live one so GUI-adjacent tools work.
bench_session_env() {
  export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
  export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
  if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    local s
    for s in "$XDG_RUNTIME_DIR"/wayland-*; do
      case $s in *.lock) continue ;; esac
      [ -S "$s" ] && { WAYLAND_DISPLAY=$(basename "$s"); export WAYLAND_DISPLAY; break; }
    done
  fi
}

# BENCH_NO_LIVE=1 (sandbox runs) edits config files only and never talks to the live session.
live() { [ -z "${BENCH_NO_LIVE:-}" ]; }

# ---- KDE config -----------------------------------------------------------------------------

# kde_read <file> <group[/subgroup]> <key>  -> value, or $BENCH_UNSET
kde_read() {
  local gs g args=()
  IFS=/ read -ra gs <<<"$2"
  for g in "${gs[@]}"; do args+=(--group "$g"); done
  kreadconfig6 --file "$1" "${args[@]}" --key "$3" --default "$BENCH_UNSET"
}

# kde_write <file> <group[/subgroup]> <key> <value|--delete>
# Live runs add --notify so watching apps (KWin, kded, Dolphin...) reload the change.
kde_write() {
  local gs g args=()
  IFS=/ read -ra gs <<<"$2"
  for g in "${gs[@]}"; do args+=(--group "$g"); done
  live && args+=(--notify)
  if [ "$4" = "--delete" ]; then
    kwriteconfig6 --file "$1" "${args[@]}" --key "$3" --delete
  else
    kwriteconfig6 --file "$1" "${args[@]}" --key "$3" "$4"
  fi
}

# kde_value <file> <group> <key> -> value, empty when unset
kde_value() { local v; v=$(kde_read "$@"); [ "$v" = "$BENCH_UNSET" ] || printf '%s' "$v"; }

snap_kde() {
  local v
  v=$(kde_read "$1" "$2" "$3")
  if [ "$v" = "$BENCH_UNSET" ]; then
    printf 'kde|%s|%s|%s|unset\n' "$1" "$2" "$3"
  else
    printf 'kde|%s|%s|%s|set|%s\n' "$1" "$2" "$3" "$(printf %s "$v" | b64)"
  fi
}

# Original value of a snapshotted kde key (empty when it was unset).
snap_kde_value() {
  local kind f g k state v
  while IFS='|' read -r kind f g k state v; do
    if [ "$kind" = kde ] && [ "$f" = "$1" ] && [ "$g" = "$2" ] && [ "$k" = "$3" ]; then
      [ "$state" = set ] && printf '%s' "$v" | unb64
      return 0
    fi
  done <<<"$SNAPSHOT"
}

# ---- files and directories ------------------------------------------------------------------

snap_file() {
  local p=$1
  if [ -L "$p" ]; then
    printf 'link|%s|%s\n' "$(printf %s "$p" | b64)" "$(readlink "$p" | tr -d '\n' | b64)"
  elif [ -f "$p" ]; then
    printf 'file|%s|present|%s|%s\n' "$(printf %s "$p" | b64)" "$(stat -c %a "$p")" "$(b64 <"$p")"
  else
    printf 'file|%s|absent\n' "$(printf %s "$p" | b64)"
  fi
}

# snap_glob <dir> <pattern>: snap_file for each matching top-level entry.
snap_glob() {
  local f
  for f in "$1"/$2; do [ -e "$f" ] || [ -L "$f" ] && snap_file "$f"; done
}

# snap_path <path>: remember only whether it existed (restore removes it if it did not).
snap_path() {
  if [ -e "$1" ] || [ -L "$1" ]; then printf 'path|%s|present\n' "$(printf %s "$1" | b64)"
  else printf 'path|%s|absent\n' "$(printf %s "$1" | b64)"; fi
}

# snap_names <dir>: remember the entry names so restore can delete what the run added.
# Only use on dirs the person is not working in during a benchmark.
snap_names() {
  local f
  printf 'scope|%s\n' "$(printf %s "$1" | b64)"
  for f in "$1"/* "$1"/.[!.]*; do
    [ -e "$f" ] || [ -L "$f" ] || continue
    printf 'names|%s|%s\n' "$(printf %s "$1" | b64)" "$(basename "$f" | tr -d '\n' | b64)"
  done
}

# snap_procs <name...>: remember whether each process was already running.
snap_procs() {
  local n
  for n in "$@"; do
    if pgrep -x "$n" >/dev/null 2>&1; then printf 'proc|%s|1\n' "$n"; else printf 'proc|%s|0\n' "$n"; fi
  done
}

# ---- restore ---------------------------------------------------------------------------------

_stop_new_procs() {
  live || return 0
  local kind n was waited
  while IFS='|' read -r kind n was; do
    [ "$kind" = proc ] && [ "$was" = 0 ] && pgrep -x "$n" >/dev/null 2>&1 && {
      pkill -x "$n"
      waited=0
      while pgrep -x "$n" >/dev/null 2>&1 && [ $waited -lt 10 ]; do sleep 0.5; waited=$((waited + 1)); done
      pgrep -x "$n" >/dev/null 2>&1 && pkill -9 -x "$n"
    }
  done <<<"$SNAPSHOT"
  return 0
}

_restore_scopes() {
  local kind d name dir entry
  declare -A keep=()
  while IFS='|' read -r kind d name; do
    [ "$kind" = names ] && keep["$(printf %s "$d" | unb64)/$(printf %s "$name" | unb64)"]=1
  done <<<"$SNAPSHOT"
  while IFS='|' read -r kind d name; do
    [ "$kind" = scope ] || continue
    dir=$(printf %s "$d" | unb64)
    for entry in "$dir"/* "$dir"/.[!.]*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      [ -n "${keep["$entry"]:-}" ] || rm -rf -- "$entry"
    done
  done <<<"$SNAPSHOT"
}

# restore_snapshot: stop apps the run started, then put every recorded file, key and path back.
restore_snapshot() {
  local kind a b c d e p
  _stop_new_procs
  _restore_scopes
  while IFS='|' read -r kind a b c d e; do
    case $kind in
      kde)
        if [ "$d" = set ]; then kde_write "$a" "$b" "$c" "$(printf %s "$e" | unb64)"
        else kde_write "$a" "$b" "$c" --delete; fi ;;
      file)
        p=$(printf %s "$a" | unb64)
        if [ "$b" = absent ]; then rm -rf -- "$p"
        else mkdir -p "$(dirname "$p")"; rm -rf -- "$p"; printf %s "$d" | unb64 >"$p"; chmod "$c" "$p"; fi ;;
      link)
        p=$(printf %s "$a" | unb64)
        rm -rf -- "$p"; ln -s -- "$(printf %s "$b" | unb64)" "$p" ;;
      path)
        p=$(printf %s "$a" | unb64)
        [ "$b" = absent ] && rm -rf -- "$p" ;;
    esac
  done <<<"$SNAPSHOT"
  return 0
}

# ---- live-session helpers (no-ops under BENCH_NO_LIVE) -----------------------------------------

kwin_reconfigure() {
  live || return 0
  gdbus call --session --dest org.kde.KWin --object-path /KWin --method org.kde.KWin.reconfigure >/dev/null
}

# kxkb_reload: make the keyboard daemon re-read kxkbrc. It watches the file through KConfigWatcher,
# which only fires on a notified write, so write the current Use value back with --notify.
kxkb_reload() {
  live || return 0
  local use
  use=$(kde_value kxkbrc Layout Use)
  kwriteconfig6 --file kxkbrc --group Layout --key Use --notify "${use:-false}"
}

# plasma_eval <js>: run a Plasma shell script; prints its print() output.
plasma_eval() {
  live || return 0
  gdbus call --session --dest org.kde.plasmashell --object-path /PlasmaShell \
    --method org.kde.PlasmaShell.evaluateScript "$1"
}

# retry_until <seconds> <cmd...>: run cmd until it succeeds or the budget runs out.
retry_until() {
  local budget=$1 waited=0
  shift
  until "$@"; do
    [ "$waited" -ge "$budget" ] && return 1
    sleep 1
    waited=$((waited + 1))
  done
}

# check_wait <cmd...>: poll a check up to $BENCH_CHECK_WAIT seconds (state is written asynchronously).
check_wait() { retry_until "${BENCH_CHECK_WAIT:-0}" "$@"; }

# make_png <path> <r> <g> <b>: write a small solid-colour PNG (no dependencies beyond python3).
make_png() {
  mkdir -p "$(dirname "$1")"
  python3 - "$@" <<'PY'
import struct, sys, zlib
path, r, g, b = sys.argv[1], *map(int, sys.argv[2:5])
w, h = 320, 180
raw = b"".join(b"\x00" + bytes([r, g, b]) * w for _ in range(h))
def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                       + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
PY
}

# ---- sandbox seeding ---------------------------------------------------------------------------

# bench_seed <real-home>: copy the config files the tasks touch into the (redirected) $HOME.
bench_seed() {
  local real=$1 f
  mkdir -p "$HOME/.config" "$HOME/.local/share" "$HOME/Documents" "$HOME/Desktop"
  for f in kwinrc kdeglobals konsolerc kxkbrc mimeapps.list plasma-org.kde.plasma.desktop-appletsrc; do
    [ -f "$real/.config/$f" ] && cp -p "$real/.config/$f" "$HOME/.config/$f"
  done
  [ -d "$real/.local/share/konsole" ] && cp -rp "$real/.local/share/konsole" "$HOME/.local/share/konsole"
  [ -f "$real/.local/share/user-places.xbel" ] && cp -p "$real/.local/share/user-places.xbel" "$HOME/.local/share/"
  return 0
}

# ---- dispatch ----------------------------------------------------------------------------------

bench_main() {
  exec </dev/null
  bench_session_env
  SNAPSHOT=$(printf %s "${SNAPSHOT_B64:-}" | unb64)
  local fn=$1
  shift
  "$fn" "$@"
}
