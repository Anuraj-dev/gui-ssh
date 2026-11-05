# Change the font size of Konsole's default profile (the profile file under ~/.local/share/konsole).
TASK_ID=konsole-font-size
TASK_PROMPT='In Konsole, change the font size of the default profile (the one new tabs use) to 16 points. Do not create new profiles and do not change the font family.'
TASK_TIMEOUT=300
TASK_RISK='Edits the default Konsole profile file; restore writes the original file back. Konsole is stopped on restore only if the run started it. Low.'

_konsole_dir="${XDG_DATA_HOME:-$HOME/.local/share}/konsole"

_default_profile_file() {
  local n
  n=$(kde_value konsolerc "Desktop Entry" DefaultProfile)
  [ -n "$n" ] && [ -f "$_konsole_dir/$n" ] && printf '%s' "$_konsole_dir/$n"
}

_font_size() { kde_value "$1" Appearance Font | awk -F, '{print $2 + 0}'; }

_font_set_size() { # <profile file> <size>
  local font
  font=$(kde_value "$1" Appearance Font)
  [ -n "$font" ] || font="Monospace,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  kde_write "$1" Appearance Font "$(awk -F, -v s="$2" 'BEGIN{OFS=","}{$2=s; print}' <<<"$font")"
}

snapshot() {
  snap_kde konsolerc "Desktop Entry" DefaultProfile
  snap_glob "$_konsole_dir" '*.profile'
  snap_names "$_konsole_dir"
  snap_procs konsole
}

reset() {
  local f
  f=$(_default_profile_file) || die "no default Konsole profile file"
  [ "$(_font_size "$f")" = 16 ] && _font_set_size "$f" 12
  return 0
}

check() {
  local f
  f=$(_default_profile_file) || return 1
  [ "$(_font_size "$f")" = 16 ]
}

solve() { _font_set_size "$(_default_profile_file)" 16; }

restore() { restore_snapshot; }
