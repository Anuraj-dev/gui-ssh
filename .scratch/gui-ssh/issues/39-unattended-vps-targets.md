# Unattended / VPS Targets with a GUI session

Type: research
Status: open
Blocked by: 33

## Question

Can gui-ssh drive a VPS or headless server if the user installs a GUI session package? Raja's hypothesis: people mostly use this when first setting up a computer, so VPS and cloud GUI work may be the repeat use.

Find: which compositor gives a virtual output with software rendering (sway headless, Hyprland headless backend, `kwin_wayland --virtual`); whether `wl_shm` capture plus CPU JPEG is fast enough; how the session survives SSH logout (logind user session, `XDG_RUNTIME_DIR`, autologin or lingering); portal consent without a human on KDE; Windows VPS behaviour when the RDP session disconnects (Desktop Duplication needs an interactive session). Test on a throwaway VPS or a local VM.

Done when: a short note says which stacks work, the install steps, and whether a `gui-ssh up` ephemeral-session command is worth building. Starting notes are in research 32 §5.

## Answer

—
