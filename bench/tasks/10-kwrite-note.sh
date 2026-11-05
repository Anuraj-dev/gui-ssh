# Create and save a text file with KWrite (GUI text entry plus a save dialog).
TASK_ID=kwrite-note
TASK_PROMPT='Using KWrite (the KDE text editor), create a new text file at __HOME__/Documents/gui-ssh-bench-note.txt whose content is exactly the single line: benchmark ok'
TASK_TIMEOUT=300
TASK_RISK='Creates one file under ~/Documents; restore deletes it (or restores the previous content). KWrite is stopped on restore only if the run started it. Low.'

_note="$HOME/Documents/gui-ssh-bench-note.txt"

snapshot() { snap_file "$_note"; snap_procs kwrite; }

reset() { mkdir -p "$(dirname "$_note")"; rm -f -- "$_note"; }

check() { [ -f "$_note" ] && [ "$(tr -d '\r' <"$_note")" = "benchmark ok" ]; }

solve() { printf 'benchmark ok\n' >"$_note"; }

restore() { restore_snapshot; }
