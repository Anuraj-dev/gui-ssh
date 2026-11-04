# Research 02: agent control interfaces for a remote Linux GUI

Date: 2026-11-04. Scope: issue 02. Facts and trade-offs only; no pick.
Method note: pages were read via a summarizing fetcher; items it did not show are marked "not found" or "unverified". Last-activity dates were mostly not exposed by the fetch.

## (a) Agent drives a browser tab showing the remote desktop (browser MCP on a noVNC page)

Flow: the browser MCP (e.g. Claude in Chrome, open_browser_use) opens the noVNC/web-client URL; observation is a page screenshot of the tab; actions are browser-level clicks/keys on the canvas, which the web client forwards over RFB/WebSocket. No remote-side agent code needed.

Trade-offs:
- Zero new server component; reuses whatever web client the human already uses, so human and agent share one session by construction (same VNC server). Human can watch the same tab or another tab (shared sessions; KasmVNC lists concurrent-connection settings: https://github.com/kasmtech/KasmVNC).
- Two coordinate layers: tab viewport -> canvas scaling -> remote screen. Browser tool screenshot size is set by the browser tool, not by the remote resolution. (inference)
- Latency per action = browser-tool round trip + VNC frame update; not measured by any primary source found. Not found.
- Keyboard fidelity to a canvas element (focus, modifier combos, browser-reserved shortcuts like Ctrl+W/T) is a known risk class for canvas-based remote clients. Unverified; test needed.
- Uses a general browser tool as a generic "computer" tool, so the model's computer-use training (below) may apply only loosely. Inference.
- Only works while a browser with the extension is running; poor for headless CI/agent-only use.

## (b) Dedicated MCP server exposing screenshot/click/type/key/scroll against the remote machine

Flow: MCP server holds a connection to the target (VNC/RFB client, or runs xdotool/ydotool/X11 on the target) and returns image content from `screenshot` tools; click/type/key tools take pixel x/y in the screenshot space. MCP spec supports image content in tool results (spec: https://modelcontextprotocol.io/specification, not fetched in this run; unverified detail).

Examples seen (third-party listings; repos not all opened):
- hrrrsn/mcp-vnc: tools vnc_click, vnc_move_mouse, vnc_key_press, vnc_type_text, vnc_type_multiline, vnc_screenshot; stdio or HTTP; MIT; 10 commits, no releases, 61 stars; scaling not documented. https://github.com/hrrrsn/mcp-vnc (one directory page marks it inactive: https://glama.ai/mcp/servers/hrrrsn/mcp-vnc/tree)
- volkan-m/vnc-mcp-server: multi-action batching, clipboard, launch-GUI-app tool. https://glama.ai/mcp/servers/volkan-m/vnc-mcp-server/tree (listing only; license unverified)
- mcvnc (PyPI): FastMCP + asyncvnc2; full/region screenshots, scroll, drag, key combos, clipboard. https://pypi.org/project/mcvnc/ (license unverified)
- ARAS-Workspace/claude-kvm: MCP proxy over a Swift VNC daemon on macOS, scales screenshots for the model. https://dev.to/remrearas/claude-kvm-1ffc (macOS-specific)
- scrapybara-mcp: MIT, JS, 17 stars; targets the Scrapybara hosted service. https://github.com/scrapybara

Trade-offs:
- VNC-backed: works against any VNC server and the human can connect to the same server concurrently. Small mostly one-person projects; maturity low.
- xdotool/ydotool-backed: X11 vs Wayland split. xdotool is X11; ydotool uses uinput (works on Wayland). linux-desktop-mcp lists "xdotool or ydotool" for input: https://pypi.org/project/linux-desktop-mcp/
- Server owns coordinate scaling; if it returns a downscaled screenshot it must map clicks back (see Anthropic scaling rule in (c)). Most READMEs seen do not document this. Check per project.
- Claude Code/Codex consume it natively as an MCP server; you control the tool surface (can add zoom, batch, wait-for-change).

## (c) Vendor computer-use tool specs

### Anthropic
Source: https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool
- Client-side tool: the model emits tool_use actions; your code executes them and returns screenshots. Versions: `computer_toolset_20260801` (Claude 5.5+, no beta header, 17 member tools), `computer_20251124` (beta header computer-use-2025-11-24; Opus 4.7/4.6, Sonnet 4.6, Opus 4.5), `computer_20250124` (earlier). Claude 5.5+ rejects the older tool versions with 400.
- Actions: screenshot, zoom, left/right/middle/double/triple click, left_click_drag, mouse_move, left_mouse_down/up, cursor_position, scroll, type, key, hold_key, wait.
- Zoom: region [x0,y0,x1,y1] returned at full resolution; coordinates stay in full-screenshot space.
- Scaling: coordinates are in the pixel space of screenshots you return. Image limit 2,576 px long edge / 4,784 visual tokens (about 3.75 MP) for Opus 4.7+ and toolset models; 1,568 px / about 1.15 MP earlier. API does not downscale; oversized images are rejected. Recommended 1024x768 or 1280x720 (desktop), 1280x800/1366x768 (web apps); avoid above 1920x1080. Client must divide coordinates by its scale factor.
- Reference container (Docker): Xvfb, Mutter, Tint2, Firefox/LibreOffice etc., agent loop, port mappings. Quickstart at https://github.com/anthropics/claude-quickstarts/tree/main/computer-use-demo exposes 8080 (chat+desktop), 6080 (noVNC /vnc.html), 5900 (raw VNC), 8501 (Streamlit). WIDTH/HEIGHT env vars; 1024x768 recommended. Human can watch via noVNC/VNC on the same display. License file exists but type not shown in the fetch: unverified.
- Latency per action: not stated in the docs read. Page text was truncated at 100k of 128k chars, so a limitations section may exist: unverified.
- Security guidance: dedicated VM/container, no credentials, domain allowlist, human confirmation, prompt-injection classifiers on screenshots.

### OpenAI
Source: https://developers.openai.com/api/docs/guides/tools-computer-use
- Loop: model returns `computer_call` with an ordered `actions` array (click, double_click, drag, move, scroll, keypress, type, wait, screenshot); app executes and returns `computer_call_output` with a screenshot, chained by previous_response_id. Models in examples: gpt-6.1-sol (computer tool), gpt-6-astra (code-execution variant).
- Alternative "code execution" mode: model writes PyAutoGUI/Playwright code that your runtime executes.
- Supported environments named: Playwright, PyAutoGUI desktops, partners Browserbase, Browser Use, Daytona, E2B Desktop, plus an OpenAI-hosted browser.
- No recommended display size stated; examples use 1440x900 and 1024x768. Session state is not restored by continuing a response; the app keeps the environment alive. Pending safety checks require a human approval callback.
- Note: neither spec is directly usable from Claude Code/Codex CLIs as-is; they are API tools. A CLI agent needs an MCP server that mirrors the same action vocabulary (inference).

## (d) Accessibility tree (AT-SPI) as structured observation

Flow: a server walks AT-SPI (python3-pyatspi / PyGObject Atspi) and returns a text tree of roles, names, states, coordinates, actions, usually with ref IDs; the agent targets refs instead of pixels; input injected via xdotool/ydotool or AT-SPI actions.
- linux-desktop-mcp (PyPI 0.1.0, early): snapshot tool returns tree with ref IDs; depends on at-spi2-core and xdotool/ydotool; AT-SPI discovery claimed on X11, Wayland, XWayland. https://pypi.org/project/linux-desktop-mcp/ (listing; repo URL unclear, license unverified)
- kwin-mcp: KDE Plasma 6 Wayland in isolated KWin virtual sessions; accessibility_tree and find-elements tools; docs warn some apps do not expose full trees. https://pypi.org/project/kwin-mcp/0.2.0/ ; https://github.com/isac322/kwin-mcp (not opened; license unverified)
- Trade-offs: far fewer tokens than images and exact element targeting (inference); but coverage varies by toolkit (GTK/Qt generally exposed; Electron, Chromium, games, custom canvases often partial; "unverified" for specifics); needs a11y enabled on the target session; tied to the DE/session bus, so it must run on the remote machine, not through a pure VNC pixel link. Best as a complement to screenshots, not replacement. OSWorld's harness also cites an a11y-tree observation mode, but the repo page I fetched only showed screenshot examples (not confirmed): https://github.com/xlang-ai/OSWorld

## (e) Sandboxes and prior art

- trycua/cua: toolkit (Cua Driver, Lume VMs, Spaces desktop app, SDK/CLI, Cua Bench). Backends: Apple Virtualization VMs, gVisor containers, Linux/Omarchy images. MCP via Cua Driver. Spaces: "you and your agents work on the same desktop, each with your own cursor"; human can step in. License mostly MIT; Spaces and Driver Bench FSL-1.1-MIT; cua-perception has AGPL-3.0 parts. 6,232 commits; Spaces 0.9.4. https://github.com/trycua/cua
- Bytebot: Ubuntu 22.04 XFCE container, NestJS agent, Next.js UI; Takeover Mode for humans; Apache-2.0; ARCHIVED read-only 2026-03-07; MCP only as a topic tag. https://github.com/bytebot-ai/bytebot
- e2b-dev/desktop: Xfce Linux sandbox with Python/JS SDK (click, scroll, drag, write, press, screenshot, windows, run bash); streaming URL with auth key and view-only mode; only one stream at a time; Apache-2.0; SDK moved to the E2B monorepo. https://github.com/e2b-dev/desktop. Hosted service, so remote-machine use needs self-hosting (inference).
- HuggingFace ScreenEnv: Docker-only Ubuntu XFCE4; full MCP support (30+ tools, Streamable HTTP); MIT; 459 stars. https://github.com/huggingface/screenenv. Human view not documented.
- OSWorld: VM harness (VMware, VirtualBox, Docker+KVM, AWS etc.), pyautogui action space; Apache-2.0; benchmark not a product. https://github.com/xlang-ai/OSWorld. Benchmark success rates: not found in this run (paper not fetched).
- KasmVNC: web-native VNC server/client (not RFB-compatible with legacy viewers); GPL-2.0; multi-user with permissions; Web API; view-only not confirmed from page. https://github.com/kasmtech/KasmVNC
- Scrapybara: hosted computer-use service; SDKs plus scrapybara-mcp (MIT). https://github.com/scrapybara. Service status not found.

## Table of projects

| Name | Backend | MCP? | Human watch/take over same session? | License | Last activity |
|---|---|---|---|---|---|
| Anthropic computer-use-demo | Docker, X11+VNC+noVNC | No (API loop) | Yes (6080/5900/8080) | file in repo, type unverified | not found |
| hrrrsn/mcp-vnc | Any VNC server | Yes | Yes (any VNC client concurrently; inference) | MIT | not found (10 commits; listing says inactive) |
| volkan-m/vnc-mcp-server | VNC | Yes | Inference yes | unverified | not found |
| mcvnc | VNC (asyncvnc2) | Yes | Inference yes | unverified | not found |
| claude-kvm | VNC (macOS daemon) | Yes | unverified | unverified | not found |
| linux-desktop-mcp | AT-SPI + xdotool/ydotool | Yes | Runs on the live session, so yes (inference) | unverified | v0.1.0 |
| kwin-mcp | KWin virtual session + AT-SPI | Yes | No (isolated virtual session) | unverified | not found |
| trycua/cua | VMs, gVisor | Yes (Driver) | Yes (Spaces shared desktop) | MIT + FSL + AGPL parts | 6,232 commits; Spaces 0.9.4 |
| Bytebot | Docker XFCE | No (tag only) | Yes (Takeover) | Apache-2.0 | archived 2026-03-07 |
| e2b-dev/desktop | E2B sandbox Xfce | Not in repo | Yes (stream URL, view-only option) | Apache-2.0 | not found |
| HF ScreenEnv | Docker XFCE4 | Yes | not documented | MIT | not found |
| OSWorld | VMs | No | n/a | Apache-2.0 | OSWorld-Verified 2025-07-28 |
| KasmVNC | X + web VNC | No | Yes (multi-user) | GPL-2.0 | not found |
| scrapybara-mcp | Scrapybara cloud | Yes | unverified | MIT | not found |

## Implications for gui-ssh

- Pixels + a VNC/noVNC session is the common denominator: the Anthropic reference container, mcp-vnc, KasmVNC and Cua all share the "one display, human and agent both attached" shape. Human takeover is nearly free if the agent is just another client of the same display server.
- Coordinate scaling is the client's job in both vendor specs. gui-ssh should own it (pick one agent-facing resolution such as 1280x800 or 1024x768, cap long edge per model limits, map clicks back), rather than depend on each MCP server doing it.
- A custom MCP server is cheap to write; existing VNC MCP servers are small, low-star, and often undated, so treat as reference or fork material rather than dependencies. Cua is the most developed but has mixed licenses (AGPL parts in the perception extension; FSL on Spaces).
- Approach (a) works with today's Claude Code browser tooling without new code but adds a canvas and keyboard-focus uncertainty; an MCP server (b) gives a stable, versioned action vocabulary matching Anthropic's toolset (including zoom) and OpenAI's actions.
- AT-SPI (d) is an optional second observation channel; it requires a remote-side component and is weakest on Chromium/Electron/canvas apps (partial coverage unverified). Wayland vs X11 on the target decides the input stack (xdotool vs ydotool/uinput).

## Sources

- https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool
- https://github.com/anthropics/claude-quickstarts/tree/main/computer-use-demo
- https://developers.openai.com/api/docs/guides/tools-computer-use
- https://github.com/trycua/cua
- https://github.com/bytebot-ai/bytebot
- https://github.com/e2b-dev/desktop
- https://github.com/huggingface/screenenv
- https://github.com/xlang-ai/OSWorld
- https://github.com/kasmtech/KasmVNC
- https://github.com/scrapybara
- https://github.com/hrrrsn/mcp-vnc
- https://glama.ai/mcp/servers/hrrrsn/mcp-vnc/tree
- https://glama.ai/mcp/servers/volkan-m/vnc-mcp-server/tree
- https://pypi.org/project/mcvnc/
- https://dev.to/remrearas/claude-kvm-1ffc
- https://pypi.org/project/linux-desktop-mcp/
- https://pypi.org/project/kwin-mcp/0.2.0/
- https://github.com/isac322/kwin-mcp
