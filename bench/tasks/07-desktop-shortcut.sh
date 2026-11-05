# Put a Konsole launcher on the Desktop folder.
TASK_ID=desktop-shortcut
TASK_PROMPT='Put a launcher for Konsole on my desktop, an icon on the Desktop that starts Konsole when opened.'
TASK_TIMEOUT=300
TASK_RISK='Adds a file to ~/Desktop; restore removes entries the run added and puts back any Konsole launcher that existed. Assumes you are not saving files to the Desktop during the run. Low.'

_desk() {
  local d
  d=$(xdg-user-dir DESKTOP 2>/dev/null) || d=
  [ -n "$d" ] && [ -d "$d" ] || d="$HOME/Desktop"
  printf '%s' "$d"
}

_konsole_launchers() {
  local f
  for f in "$(_desk)"/*.desktop; do
    [ -e "$f" ] && grep -q -E '^Exec=(/usr/bin/)?konsole([[:space:]]|$)' "$f" && echo "$f"
  done
}

snapshot() {
  snap_glob "$(_desk)" '*.desktop'
  snap_names "$(_desk)"
  snap_procs dolphin konsole
}

reset() { _konsole_launchers | while read -r f; do rm -f -- "$f"; done; return 0; }

check() { [ -n "$(_konsole_launchers)" ]; }

solve() { cp /usr/share/applications/org.kde.konsole.desktop "$(_desk)/"; }

restore() { restore_snapshot; }
