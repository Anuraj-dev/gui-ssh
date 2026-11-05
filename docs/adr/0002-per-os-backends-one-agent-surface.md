# 0002 — Per-OS backends behind one Agent surface

Status: accepted (2026-11-05, Raja)

## Context

ADR 0001 built the daemon around the KDE portal. Raja wants the Agent to drive any PC: Fedora KDE today, Hyprland/Omarchy and Windows next. gliff (Omarchy 4.5) proved the Hyprland capture and input path and a private headless output (research 32).

## Decision

- One Agent surface (the MCP tools, Viewer, takeover, audit log) with a **Backend** seam under it: capture, input, clipboard, accessibility, windows, geometry. KDE (portal + PipeWire + EIS) stays; Hyprland (screencopy + virtual keyboard/pointer + hyprctl) and Windows (Desktop Duplication + SendInput + UI Automation + Win32 clipboard) are added.
- Agent-first: every backend must give the Agent the same capabilities under the same tool names and coordinates, including named controls (a11y), window list/focus/launch, settled screenshots and clear errors. Screenshot-only is not an acceptable fallback.
- Session modes: **mirror** (the real screen) is the default; **private screen** (`--headless`) is a second mode, shipped on Hyprland where it is proven, undecided on KDE and Windows.
- A shared conformance suite gates each backend; real-host gates stay with the active agent and Raja.
- gliff code may be vendored (MIT, NOTICE kept) for the Hyprland backend.

## Why

A second and third implementation now justify the seam (AGENTS.md: no seam before a second implementation). Keeping the surface identical lets prompts and the benchmark port across OSes.

## Consequences

- `portal`, `capture`, `input` and `a11y` get a trait boundary (ticket 32) before new backends land.
- Hyprland a11y needs `hyprctl` window placement instead of KWin; terminals and unflagged Chromium/Electron apps may expose little through AT-SPI (ticket 33).
- Windows must run in the interactive user session; UAC prompts and the lock screen block capture and must surface as clear Agent errors (ticket 34).
- GPU H.264 4:4:4 and a native client are not adopted from gliff.
