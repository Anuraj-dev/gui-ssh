# Add a second keyboard layout (kxkbrc [Layout]).
TASK_ID=keyboard-layout
TASK_PROMPT='Configure my keyboard layouts so I have English (US) first and German as a second layout. Do not switch the active layout away from US.'
TASK_TIMEOUT=300
TASK_RISK='Briefly changes the available layouts; the active layout stays US, so typing through the Viewer is unaffected. Restore puts kxkbrc back and notifies the keyboard daemon. Low.'

_kxkb="${XDG_CONFIG_HOME:-$HOME/.config}/kxkbrc"

snapshot() { snap_file "$_kxkb"; snap_procs systemsettings; }

reset() { rm -f "$_kxkb"; kxkb_reload; rm -f "$_kxkb"; }

_kb_done() {
  local list
  [ "$(kde_value kxkbrc Layout Use)" = true ] || return 1
  list=",$(kde_value kxkbrc Layout LayoutList),"
  case $list in ,us,*) ;; *) return 1 ;; esac
  case $list in *,de,*) ;; *) return 1 ;; esac
}
check() { check_wait _kb_done; }

solve() {
  kde_write kxkbrc Layout Use true
  kde_write kxkbrc Layout LayoutList us,de
  kde_write kxkbrc Layout VariantList ,
  kxkb_reload
}

# Restore the file, notify the daemon, then restore again (the notify write recreates an absent file).
restore() { restore_snapshot; kxkb_reload; restore_snapshot; }
