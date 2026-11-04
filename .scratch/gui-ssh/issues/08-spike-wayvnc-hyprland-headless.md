# Spike: wayvnc + noVNC on a Hyprland headless output

Type: task (HITL)
Status: closed (out of scope)
Blocked by: —

## Question

Before choosing a live-session route on Hyprland, prove the documented path works on Raja's machine (Hyprland 0.56.2, RTX 5050, nvidia-open 615): install wayvnc (+ noVNC/websockify), `hyprctl output create headless`, point wayvnc at that output bound to localhost, open it in Chrome via noVNC, and check capture, mouse, keyboard, and whether NVIDIA dmabuf issues appear. Record exact commands, what worked, what broke. Needs Raja's OK to install packages (pacman) — HITL checklist if not approved for AFK. Only needed if the destination grilling keeps "live Hyprland session" in v0 scope.

## Answer

Closed out of scope 2026-11-04: v0 target is the Fedora KDE laptop, not Hyprland.
