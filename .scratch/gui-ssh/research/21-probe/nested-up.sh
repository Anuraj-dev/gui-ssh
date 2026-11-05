#!/bin/bash
# isolated nested KWin (virtual fb) + private session bus + private a11y bus; touches nothing of the real session
S=$HOME/gui-ssh-spike-a11y
RT=/run/user/$(id -u)/spike-rt
mkdir -p -m700 $RT $S/cfg $S/data $S/cache
cat > $S/env.sh <<EOT
export XDG_RUNTIME_DIR=$RT XDG_CONFIG_HOME=$S/cfg XDG_DATA_HOME=$S/data XDG_CACHE_HOME=$S/cache
export DBUS_SESSION_BUS_ADDRESS=unix:path=$RT/bus WAYLAND_DISPLAY=spike-wl
unset DISPLAY XDG_SESSION_TYPE QT_QPA_PLATFORM
export XDG_CURRENT_DESKTOP=KDE KDE_FULL_SESSION=true XDG_DATA_DIRS=/usr/local/share:/usr/share
EOT
. $S/env.sh
dbus-daemon --session --address=$DBUS_SESSION_BUS_ADDRESS --fork --print-pid > $S/dbus.pid
KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 setsid kwin_wayland --virtual --width 1536 --height 864 --scale 1.25 --socket spike-wl --no-lockscreen --no-global-shortcuts --no-kactivities > $S/kwin.log 2>&1 &
echo $! > $S/kwin.pid
sleep 4
echo dbus $(cat $S/dbus.pid) kwin $(cat $S/kwin.pid); ls $RT; tail -5 $S/kwin.log
setsid /usr/libexec/at-spi-bus-launcher --launch-immediately > $S/atspi.log 2>&1 &
echo $! > $S/atspi.pid
sleep 2
setsid /usr/libexec/at-spi2-registryd > $S/registryd.log 2>&1 &
echo $! > $S/registryd.pid
sleep 1
echo a11y: $(busctl --user get-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled)
