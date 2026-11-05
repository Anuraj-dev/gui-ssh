# Set the desktop wallpaper to a given image (Plasma containment config, applied live).
TASK_ID=wallpaper
TASK_PROMPT='Set my desktop wallpaper to the picture __HOME__/.cache/gui-ssh-bench/wallpaper/target.png (a solid-colour image). Change nothing else.'
TASK_TIMEOUT=300
TASK_RISK='Changes the visible wallpaper of every desktop containment while it runs; restore writes the original image or plugin back live. Low.'

_wall_dir="$BENCH_CACHE/wallpaper"
_wall_target="file://$_wall_dir/target.png"
_wall_other="file://$_wall_dir/other.png"
_appletsrc="${XDG_CONFIG_HOME:-$HOME/.config}/plasma-org.kde.plasma.desktop-appletsrc"
_APPLETS=plasma-org.kde.plasma.desktop-appletsrc

# Containment ids that hold a desktop (folder view), one per line.
_wall_ids() {
  grep -oE '^\[Containments\]\[[0-9]+\]$' "$_appletsrc" 2>/dev/null | grep -oE '[0-9]+' | while read -r id; do
    [ "$(kde_value $_APPLETS Containments/$id plugin)" = org.kde.plasma.folder ] && echo "$id"
  done
}

# wall_set <id> <plugin> <image-or-empty>: live via Plasma scripting, file edit under BENCH_NO_LIVE.
wall_set() {
  case $2$3 in *\"* | *\\*) die "unsafe wallpaper value" ;; esac
  if live; then
    local js="var ds = desktops(); for (var i = 0; i < ds.length; i++) { var d = ds[i]; if (d.id == $1) { d.wallpaperPlugin = \"$2\";"
    [ -n "$3" ] && js="$js d.currentConfigGroup = [\"Wallpaper\", \"org.kde.image\", \"General\"]; d.writeConfig(\"Image\", \"$3\");"
    plasma_eval "$js } }" >/dev/null
  else
    kde_write $_APPLETS "Containments/$1" wallpaperplugin "$2"
    [ -n "$3" ] && kde_write $_APPLETS "Containments/$1/Wallpaper/org.kde.image/General" Image "$3"
  fi
  return 0
}

snapshot() {
  local id plugin image
  for id in $(_wall_ids); do
    plugin=$(kde_value $_APPLETS Containments/$id wallpaperplugin)
    image=$(kde_value $_APPLETS Containments/$id/Wallpaper/org.kde.image/General Image)
    printf 'wall|%s|%s|%s\n' "$id" "$(printf %s "$plugin" | b64)" "$(printf %s "$image" | b64)"
  done
  snap_path "$_wall_dir"
  snap_procs systemsettings
}

reset() {
  local id
  make_png "$_wall_dir/target.png" 200 40 40
  make_png "$_wall_dir/other.png" 30 90 160
  for id in $(_wall_ids); do wall_set "$id" org.kde.image "$_wall_other"; done
}

_wall_done() {
  local id any=
  for id in $(_wall_ids); do
    [ "$(kde_value $_APPLETS Containments/$id lastScreen)" = 0 ] || continue
    any=1
    [ "$(kde_value $_APPLETS Containments/$id/Wallpaper/org.kde.image/General Image)" = "$_wall_target" ] || return 1
  done
  [ -n "$any" ]
}
check() { check_wait _wall_done; }

solve() {
  local id
  for id in $(_wall_ids); do wall_set "$id" org.kde.image "$_wall_target"; done
}

restore() {
  local kind id plugin image
  restore_snapshot
  while IFS='|' read -r kind id plugin image; do
    [ "$kind" = wall ] || continue
    wall_set "$id" "$(printf %s "$plugin" | unb64)" "$(printf %s "$image" | unb64)"
  done <<<"$SNAPSHOT"
}
