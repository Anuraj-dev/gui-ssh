# Make Firefox the default web browser (mimeapps.list handlers).
TASK_ID=default-browser
TASK_PROMPT='Make Firefox my default web browser, so links opened from other applications open in Firefox.'
TASK_TIMEOUT=300
TASK_RISK='Changes which browser opens links while it runs; restore writes the original mimeapps.list and BrowserApplication back. Low.'

_apps=/usr/share/applications
_FF='firefox.desktop org.mozilla.firefox.desktop'

_other_browser() {
  local b
  for b in google-chrome.desktop chromium-browser.desktop org.kde.konqueror.desktop; do
    [ -f "$_apps/$b" ] && { echo "$b"; return; }
  done
  die "no non-Firefox browser installed to reset to"
}

_handler() { kde_value mimeapps.list "Default Applications" "$1" | cut -d';' -f1; }

snapshot() {
  snap_file "${XDG_CONFIG_HOME:-$HOME/.config}/mimeapps.list"
  snap_kde kdeglobals General BrowserApplication
  snap_procs systemsettings
}

reset() {
  local b k
  b=$(_other_browser)
  for k in x-scheme-handler/http x-scheme-handler/https text/html; do
    kde_write mimeapps.list "Default Applications" "$k" "$b"
  done
  kde_write kdeglobals General BrowserApplication "$b"
}

_is_ff() { local h; for h in $_FF; do [ "$1" = "$h" ] && return 0; done; return 1; }
check() {
  _is_ff "$(_handler x-scheme-handler/http)" && _is_ff "$(_handler x-scheme-handler/https)"
}

solve() {
  local k
  for k in x-scheme-handler/http x-scheme-handler/https text/html; do
    kde_write mimeapps.list "Default Applications" "$k" org.mozilla.firefox.desktop
  done
  kde_write kdeglobals General BrowserApplication org.mozilla.firefox.desktop
}

restore() { restore_snapshot; }
