# Set the Firefox homepage through its Settings page. Uses a throwaway profile directory so the real
# Firefox profile is never touched; reset opens that Firefox for the Agent.
TASK_ID=firefox-homepage
TASK_PROMPT='A separate Firefox window (a throwaway benchmark profile) is open on the desktop. In that Firefox, use Settings > Home to set the homepage and new windows to the custom URL https://example.org/ , and make sure the setting is saved.'
TASK_TIMEOUT=420
TASK_RISK='Opens a second Firefox window on the desktop with an empty throwaway profile under ~/.cache/gui-ssh-bench. Restore kills only Firefox processes started with that --profile path and deletes the directory. Low.'

_ff_dir="$BENCH_CACHE/firefox-profile"

_ff_running() { pgrep -f -- "--profile $_ff_dir" >/dev/null; }
_ff_gone() { ! _ff_running; }
_ff_kill() {
  pkill -f -- "--profile $_ff_dir" 2>/dev/null
  retry_until 10 _ff_gone || pkill -9 -f -- "--profile $_ff_dir" 2>/dev/null
  return 0
}

snapshot() { snap_path "$_ff_dir"; }

reset() {
  _ff_kill
  rm -rf -- "$_ff_dir"
  mkdir -p "$_ff_dir"
  if live; then
    MOZ_ENABLE_WAYLAND=1 setsid nohup firefox --no-remote --profile "$_ff_dir" about:blank \
      >/dev/null 2>&1 </dev/null &
    retry_until 40 test -s "$_ff_dir/prefs.js" || die "Firefox did not initialise its profile"
  else
    : >"$_ff_dir/prefs.js"
  fi
}

_ff_done() {
  grep -q -E '^user_pref\("browser\.startup\.homepage", "https?://(www\.)?example\.org/?"\);' "$_ff_dir/prefs.js" 2>/dev/null
}
check() { check_wait _ff_done; }

solve() {
  _ff_kill
  printf 'user_pref("browser.startup.homepage", "https://example.org/");\n' >>"$_ff_dir/prefs.js"
}

restore() { _ff_kill; restore_snapshot; rm -rf -- "$_ff_dir"; rmdir "$BENCH_CACHE" 2>/dev/null; return 0; }
