# Keyboard lock: all input goes to the Target until F1

Type: task (AFK)
Status: resolved
Blocked by: —

## Question

Raja (2026-11-05): while controlling the Target from the Viewer, Super+Q, Alt+F4, Ctrl+W hit his own PC/browser instead of the Target. Lock mode: F1 (or a button) enters fullscreen + `navigator.keyboard.lock()`, so every key — including compositor binds, via Chrome's Wayland keyboard-shortcuts-inhibit — goes to the Target; F1 (or fullscreen exit, blur, hidden tab) releases it and lifts every held key. Esc-hold hand back is disabled while locked. Done when Raja, on Omarchy/Hyprland in Chrome, presses Super+Q and Alt+F4 in lock mode and only the Target reacts.

## Answer

Merged in PR #15 (2026-11-05). Verified on the real Target and in Chrome as part of the v0.1 integration run; see the PR description for evidence.
