# Backend seam and conformance suite (P0)

Type: task (AFK, then real-Target gate)
Status: open
Blocked by: —

## Question

Extract a `Backend` trait from `crates/portal`, `capture`, `input`, `a11y` (capture, input, clipboard, accessibility, windows, geometry) with KDE as the first implementation and no behaviour change. Add a backend-agnostic **conformance suite** every backend must pass, and a `gui-ssh doctor` skeleton (PASS/FAIL per check, like `gliff-probe`).

Suite checks: a captured frame is non-black; `mouse_move` to (x, y) lands at (x, y) in screenshot coordinates; typing "héllo ✓" arrives byte-exact; clipboard round trip; `ui_find` locates a known control; window list matches reality; takeover blocks Agent input.

Done when: existing Rust (256) and web (76) tests and clippy `-D warnings` pass; the suite runs and passes on the Fedora KDE Target (real-host gate, Raja's laptop); ADR 0002 is the reference. Each module stays under ~300 lines.

## Answer

—
