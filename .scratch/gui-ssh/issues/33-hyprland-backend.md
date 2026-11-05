# Hyprland / Omarchy backend (P1)

Type: task (AFK, then real-session gate)
Status: open
Blocked by: 32

## Question

Add a Hyprland backend: capture via `ext-image-copy-capture` (`wlr-screencopy` as fallback, `wl_shm` default because the NVIDIA dmabuf path fails here), input via virtual keyboard + virtual pointer with the keymap uploaded (unicode typing byte-exact), outputs/scale/windows via `hyprctl`, clipboard via `ext-data-control`, and `--headless` private output (`hyprctl output create headless`, removed on disconnect). Vendor from gliff's `hypr-ipc`, `hypr-capture`, `hypr-input` where useful (MIT; keep NOTICE).

Accessibility must reach parity with KDE (agent-first, ADR 0002): AT-SPI tree with boxes placed from `hyprctl clients` instead of KWin. Known risks: terminals (foot) expose little, Chromium/Electron need an accessibility flag; record per-app coverage and give those apps a documented fallback (`ui_text`, window metadata) rather than dropping the tools.

Done when: conformance suite (32) passes in a nested Hyprland; ported setup tasks pass; then, after Raja says go, on his live Omarchy session (takes over his input). Mirror is the default mode; `--headless` ships here.

## Answer

—
