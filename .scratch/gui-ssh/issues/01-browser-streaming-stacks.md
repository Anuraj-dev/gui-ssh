# Open-source stacks that stream a Linux GUI into a browser

Type: research
Status: resolved
Blocked by: —

## Question

Which existing open-source projects can put a Linux desktop into a plain browser tab with mouse/keyboard input, and how do they compare? Candidates include (not limited to): noVNC + websockify, Apache Guacamole, KasmVNC, Selkies-GStreamer (WebRTC), Xpra HTML5 client, Neko (m1k1o/neko), RustDesk web client, TigerVNC/x11vnc/wayvnc as backends, Sunshine/Moonlight-web. For each: transport (VNC/RFB, RDP, WebRTC, custom), latency/bandwidth, X11 vs Wayland support, attach-to-existing-session vs headless virtual display, clipboard/audio/file transfer, resolution resize, license, maintenance activity (last release), embed/API story, install footprint.

## Answer

Findings: [research/01-browser-streaming-stacks.md](../research/01-browser-streaming-stacks.md).
All candidates actively maintained (most released within weeks of 2026-11-04). The deciding split is **attach to a live session vs a headless virtual display**, then **Wayland**. Wayland-documented: only wayvnc (wlroots only, fits Hyprland; pair with noVNC) and Selkies (README claim, X11+Wayland, WebSocket default, WebRTC opt-in, audio/clipboard). Headless-leaning: KasmVNC, Neko-in-Docker. Lightest generic path: VNC server (Xvnc/x11vnc/wayvnc) + noVNC/websockify. Permissive licenses: noVNC/Selkies (MPL-2.0), Neko/Guacamole (Apache-2.0); GPL: KasmVNC, Xpra, TigerVNC; AGPL: RustDesk (no open web client found). No stack offers an agent input/screenshot API — agent control is a separate layer. No published latency numbers anywhere.
