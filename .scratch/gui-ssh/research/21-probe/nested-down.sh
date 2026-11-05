#!/bin/bash
# kill only the PIDs this spike recorded
S=/home/raja/gui-ssh-spike-a11y
for f in app konsole firefox dolphin kcalc registryd atspi kwin dbus; do [ -f $S/$f.pid ] && kill $(cat $S/$f.pid) 2>/dev/null; done
sleep 1
rm -f /home/raja/gui-ssh-spike-a11y/*.pid
rm -rf /run/user/1000/spike-rt
