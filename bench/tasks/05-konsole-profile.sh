# Create a new, named Konsole profile without changing the default.
TASK_ID=konsole-profile
TASK_PROMPT='In Konsole, create a new profile named exactly gui-ssh-bench. Keep the current default profile as the default.'
TASK_TIMEOUT=300
TASK_RISK='Adds a .profile file under ~/.local/share/konsole; restore deletes any file the run added. Low.'

_konsole_dir="${XDG_DATA_HOME:-$HOME/.local/share}/konsole"

_bench_profiles() { grep -l -x 'Name=gui-ssh-bench' "$_konsole_dir"/*.profile 2>/dev/null; }

snapshot() {
  snap_kde konsolerc "Desktop Entry" DefaultProfile
  snap_glob "$_konsole_dir" '*.profile'
  snap_names "$_konsole_dir"
  snap_procs konsole
}

reset() { _bench_profiles | while read -r f; do rm -f -- "$f"; done; return 0; }

check() {
  [ -n "$(_bench_profiles)" ] || return 1
  [ "$(kde_value konsolerc "Desktop Entry" DefaultProfile)" = "$(snap_kde_value konsolerc "Desktop Entry" DefaultProfile)" ]
}

solve() {
  mkdir -p "$_konsole_dir"
  printf '[General]\nName=gui-ssh-bench\nParent=FALLBACK/\n' >"$_konsole_dir/gui-ssh-bench.profile"
}

restore() { restore_snapshot; }
