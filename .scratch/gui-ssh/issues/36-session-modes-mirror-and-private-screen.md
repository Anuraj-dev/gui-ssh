# Session modes: mirror (default) and private screen

Type: grilling
Status: partly decided
Blocked by: 33, 34

## Question

Two modes. **Mirror** (the real screen) is the default. **Private screen** (`--headless`: a virtual screen that exists only for the session, same Viewer, same overlay) is a second mode. Why private screens help the Agent: no fighting your mouse and keyboard, fixed resolution/scale (no fractional-scale coordinate bugs), no DPMS or lock-screen surprises, parallel Agents each get a screen, reproducible benchmarks, and it cannot type into the human's windows. Costs: the Agent only sees apps it launches there (hence ticket 35).

Decided (Raja, 2026-11-05): keep both; mirror is default; ship the private screen on Hyprland (proven by gliff `--headless`, ticket 33).
Open: private screen on KDE (`kwin_wayland --virtual` was screenshot-only, ticket 09) and on Windows (virtual display driver). Decide per OS after the spikes.

## Answer

—
