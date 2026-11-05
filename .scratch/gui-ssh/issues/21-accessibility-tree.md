# Accessibility tree tool for the Agent (AT-SPI)

Type: research → task
Status: resolved — merged in PR #23 (2026-11-05); verified on the real Target
Blocked by: —

## Question

Pixel-only clicking is the Agent's main source of misclicks and screenshots. Can AT-SPI on KDE Wayland give element role/name/state and correct screen coordinates (or click without coordinates via Action)? Output: `research/21-accessibility-tree.md` with go/no-go and a tool design.

## Answer

Conditional GO from the research (PR #9), now built. New crate `crates/a11y` (bus, KWin geometry, bounded tree walk, element model, snapshot-scoped ids, actions, text) and four Agent tools in `crates/agent`:

- `ui_tree{app?, include_text?}`: outline of the active window or a named app, one line per element `eN role "name" {states} [actions] x,y WxH` (boxes in screenshot pixels, `no-box` when KWin cannot place the window).
- `ui_find{role?, name?, app?}`: best matches first, at most 25.
- `ui_act{id, action?}`: `DoAction` by name or default (first non-focus action); no action -> left click at the box centre through the normal click. Reported to the Viewer as `ui_act`.
- `ui_text{id}`: text content, capped.

Verified in a nested `kwin_wayland --virtual` session on the Target: KCalc `Seven`, `Add`, `Eight`, `Equals` pressed through `DoAction` and the display read back as `15`; Dolphin, Konsole and Firefox trees walked (Firefox 192 nodes in about 100 ms, Dolphin 115 in about 50 ms, KCalc 70 in about 35 ms). Read-only on the real session: Chrome shows a one-node tree (needs `--force-renderer-accessibility`), the Plasma panel has no KWin window so no boxes. Firefox reports key-binding triples as action names from `GetActions`; names are re-read with `GetName`. Setup and caveats (apps started before enabling, Chrome) in `docs/target-setup.md`. Real-session click gate: with the Viewer open, `ui_tree` on a Konsole, `ui_find` a button, `ui_act`, check the overlay marker lands on the button.
