# Night Light: always on at a warm temperature (kwinrc [NightColor]).
TASK_ID=night-light
TASK_PROMPT='Turn on Night Light so it is always on (not scheduled by time of day) at a colour temperature of about 3000K. Change nothing else.'
TASK_TIMEOUT=300
TASK_RISK='Tints the whole screen warm while it runs; restore writes the original keys back and asks KWin to reload. Low.'

_NL_KEYS="Active Mode NightTemperature"

snapshot() {
  local k
  for k in $_NL_KEYS; do snap_kde kwinrc NightColor "$k"; done
  snap_procs systemsettings
}

reset() {
  kde_write kwinrc NightColor Active true
  kde_write kwinrc NightColor Mode --delete
  kde_write kwinrc NightColor NightTemperature --delete
  kwin_reconfigure
}

_nl_done() {
  local mode temp
  [ "$(kde_value kwinrc NightColor Active)" = true ] || return 1
  mode=$(kde_value kwinrc NightColor Mode)
  case $mode in 0 | Constant) ;; *) return 1 ;; esac
  temp=$(kde_value kwinrc NightColor NightTemperature)
  case $temp in '' | *[!0-9]*) return 1 ;; esac
  [ "$temp" -ge 2500 ] && [ "$temp" -le 3500 ]
}
check() { check_wait _nl_done; }

solve() {
  kde_write kwinrc NightColor Active true
  kde_write kwinrc NightColor Mode 0
  kde_write kwinrc NightColor NightTemperature 3000
  kwin_reconfigure
}

restore() { restore_snapshot; kwin_reconfigure; }
