# Add a folder to Dolphin's Places panel (user-places.xbel).
TASK_ID=dolphin-place
TASK_PROMPT='In Dolphin, add the folder __HOME__/Documents/gui-ssh-bench-places to the Places panel on the left so it shows up there permanently.'
TASK_TIMEOUT=300
TASK_RISK='Creates a folder under ~/Documents and adds a Places entry; restore writes the original user-places.xbel back and removes the folder if the run created it. Dolphin is stopped on restore only if the run started it. Low.'

_xbel="${XDG_DATA_HOME:-$HOME/.local/share}/user-places.xbel"
_place="$HOME/Documents/gui-ssh-bench-places"

snapshot() { snap_file "$_xbel"; snap_path "$_place"; snap_procs dolphin; }

reset() {
  mkdir -p "$_place"
  [ -f "$_xbel" ] || return 0
  python3 - "$_xbel" "$_place" <<'PY'
import re, sys
path, place = sys.argv[1:3]
text = open(path, encoding="utf-8").read()
pat = re.compile(r'\s*<bookmark href="file://' + re.escape(place) + r'/?".*?</bookmark>', re.S)
open(path, "w", encoding="utf-8").write(pat.sub("", text))
PY
}

_place_done() { grep -q -E "href=\"file://$_place/?\"" "$_xbel" 2>/dev/null; }
check() { check_wait _place_done; }

solve() {
  python3 - "$_xbel" "$_place" <<'PY'
import sys
path, place = sys.argv[1:3]
text = open(path, encoding="utf-8").read()
entry = f'<bookmark href="file://{place}"><title>gui-ssh-bench-places</title></bookmark>\n'
open(path, "w", encoding="utf-8").write(text.replace("</xbel>", entry + "</xbel>"))
PY
}

restore() { restore_snapshot; }
