# 27 - Latency on a far link

Question (Raja): this runs on my LAN; against a PC far away, what would latency be, and how do we make it faster and more responsive?

Short answer: on the current build the Viewer is **stop-and-wait** (one frame in flight, next frame only after the Viewer's ack), so frame rate collapses as `1 / RTT`: about 8-10 fps on this LAN (whose effective RTT is already ~70 ms because of Wi-Fi power save), 4-6 fps at +50 ms, 3-5 fps at +150 ms. Pipelining the frames is the cheapest big fix. For the Agent, every action costs one full RTT and returns no screenshot, so an act-then-look step costs two.

Labels: **[M]** measured here, **[I]** inferred/modelled, **[U]** unverified claim (external or not testable here). Code refs are on `main` at `edb60da`.

## 1. Pipeline as built

### Frame path (Target -> Viewer)

| Step | Where | Behaviour |
|---|---|---|
| Capture | `crates/portal/src/lib.rs:70` | Portal ScreenCast with `CursorMode::Embedded`: cursor is baked into every frame. |
| Format | `crates/capture/src/stream.rs:160-195` (`format_pod`) | BGRx/BGRA/RGBx/RGBA, up to 30 fps requested, preferred 1920x1080. `MAP_BUFFERS` (line 92): shared-memory frames. |
| Copy | `stream.rs:111-142` (`on_process`, `pack_rows` at 146) | Row-unpadded copy per frame, then `watch::send_replace` (line 142): **latest frame wins** at capture, nothing queues. |
| Scale | `crates/capture/src/encode.rs:13-17` | Viewer stream passes `frame.size` so there is no resize (clone of the pixels). |
| Encode | `encode.rs:31` / `viewer/mod.rs:194` | `jpeg_encoder` baseline, `QUALITY = 75` (`viewer/mod.rs:33`), run in `spawn_blocking`. Full frame every time: no damage, no tiles. |
| Pace | `viewer/mod.rs:32,80,119-131` | `MAX_FPS = 20`. Send only if a new frame exists (`dirty`) **and `!awaiting_ack`**. After sending: `awaiting_ack = true`, `next_send = now + 50 ms` (set after the encode). |
| Wire | `viewer/protocol.rs` | One JSON header (`seq`, size, `after_input`) then one binary WebSocket message. No WS compression. |
| Decode/draw | `web/src/viewer.ts:102-110` | `createImageBitmap(blob)`, `drawImage`, then **sends `{type:"ack"}`**. |
| Ack | `viewer/mod.rs:96` | `Inbound::Ack` clears `awaiting_ack`. |

Consequence **[I, from the code]**: cycle per frame = encode + serialization + RTT + decode, floored at 50 ms. Nothing is ever queued (good: no bufferbloat), but the link idles for one RTT after every frame.

Transport: WS and MCP both go through `ssh -L` (TCP), server bound to loopback only (`serve.rs:59`), Host/Origin guard, token.

### Input path (Viewer -> compositor)

1. `web/src/input.ts:66-96`: `pointermove`, `pointerdown`, `wheel` become JSON messages with an incrementing `id`. Browsers already coalesce `pointermove` to frame rate; no client-side coalescing beyond that.
2. `crates/server/src/viewer/human.rs`: only a press takes control; moves/wheel from a Viewer that does not hold control are ignored.
3. `crates/input/src/worker.rs`: a dedicated `eis-input` thread on a FIFO channel. `emitter.rs:16-22`: one compositor roundtrip per flush (timeout 250 ms), plus a 4 ms gap after key/button events, 2 s flush budget.
4. Input-to-visible plumbing: `web/src/stats.ts` (`inputSent` at line 13, `frameDrawn(afterInput)` at line 23). The daemon marks `after_input` on the first frame newer than the applied input (`viewer/mod.rs:97,122,160`). `docs/STATE.md` records a ~88 ms median on Wi-Fi LAN.

### MCP (Agent) path

- Each tool call is one HTTP request, so **one RTT** (`crates/agent/src/mcp.rs`, `actions.rs`). `Desktop.busy` mutex (`actions.rs:66`) serialises actions.
- `screenshot`: fits 1280x800 (`MAX_SHOT`), `SHOT_QUALITY = 85` (`actions.rs:21`), base64: ~70-85 KB JPEG, ~95-115 KB of text. `zoom` is a crop of the full frame, ~20-25 KB.
- Actions (`mouse_move`, click, key, ...) **return no screenshot**. Only `wait` returns one (`wait.rs`, 150 ms settle, max 10 s). Internal delays: 30 ms settle, 60 ms double-click gap, 8 ms key gap, drag 15 ms x 12 steps (`actions.rs:24-28`).
- So an Agent "act, then look" step is two sequential round trips plus the screenshot transfer.

## 2. Method and honest limits

Probes: `.scratch/gui-ssh/research/27-probe/` (token read at runtime via `gui-ssh token` over ssh, never stored). They speak the real Viewer WebSocket protocol (acking like the browser, simulated decode 10 ms) and the real MCP Streamable-HTTP endpoint.

- `delay-proxy.mjs`: user-space TCP proxy, `127.0.0.1:7880` to the tunnel, configurable one-way delay (rtt/2 each way, extra RTT on the first byte for the handshake) and per-direction bandwidth cap (FIFO, serialization at the cap).
- `matrix.mjs`: per profile, 15 s Viewer stream, then MCP alone, then MCP concurrent with a 14 s stream. Two full passes: `results-run1.json`, `results-run2.json`.
- `model.mjs`: arithmetic model; `table.mjs`: tables.

Limits that matter:

1. **Raja's own Viewer was connected and held control**, playing a full-screen video. MCP `mouse_move` is (correctly) refused while a human has control, and I may not click. So **true input->visible was not measured**, and there is **no idle-desktop baseline**. The `mouse_move` rows below are an *empty RPC* (refused immediately), so they equal "tunnel + HTTP + auth RTT". The input->visible numbers in section 4 are model output **[I]**.
2. **The LAN is not quiet**: Target Wi-Fi power save makes RTT bimodal (~2 ms awake vs 50-200 ms asleep, occasional 1-2 s stalls). "Direct" empty-RPC p50 ranged 51-123 ms across runs. So run-to-run noise is large (e.g. `+50ms` stream: 1.9 fps in run 1, 6.2 in run 2).
3. The delayed profiles go through my proxy then the **shared** `ssh -L 7878` tunnel (the matrix hard-codes upstream 7878); direct profiles used my own tunnel on 7881. Both ride the same Wi-Fi.
4. The proxy models delay and rate, **not loss, jitter, TCP slow start or a bounded router buffer**. Real WANs add those; TCP head-of-line stalls under loss are therefore *not* represented.
5. Frame content was a playing video, 71-116 KB/frame. A mostly static desktop is much smaller, and `dirty` gating means no frames at all when nothing changes.
6. Three stream runs returned **0 frames** (run 1 `direct`, run 2 `direct (repeat)`); cause not established (likely the single-viewer/reconnect interplay with Raja's Viewer). They are excluded; the other run of the same profile is used.
7. Encode time on the Target (E ~17 ms) is inferred from the 20 fps pacing, not profiled. Codec numbers below come from ffmpeg on **this laptop**, on JPEG-decoded frames (second-generation JPEG input, so absolute sizes are approximate; relative ordering is what to trust).

## 3. Measured baseline and simulated far link [M]

Viewer stream (real daemon, acking Viewer). "Frame gap" = WS inter-arrival of frames. The Target compositor delivered ~35 fps in every run, so the daemon's send rate (not capture) is the limit.

| Link | fps (run1 / run2) | KB/frame | Mbit/s | frame gap p50 / p90 ms (run2 unless "-") |
|---|---|---|---|---|
| LAN direct | 7.6 / 9.6 | 82 / 71 | 5.0 / 5.5 | 93 / 163 (run1: 108 / 226) |
| +50 ms RTT | 1.9 / 6.2 | 116 / 90 | 1.9 / 4.5 | 138 / 238 (run1: 521 / 952) |
| +150 ms RTT | 2.9 / 4.7 | 91 / 97 | 2.2 / 3.7 | 210 / 248 (run1: 282 / 437) |
| 10 Mbit cap | 5.2 / - | 108 / - | 4.6 / - | 181 / 274 (run1) |
| +50 ms, 10 Mbit | 4.5 / 3.5 | 79 / 113 | 2.9 / 3.3 | 238 / 457 (run1: 205 / 311) |
| +150 ms, 10 Mbit | 2.8 / 2.7 | 86 / 90 | 2.0 / 2.0 | 313 / 455 (run1: 334 / 494) |

Note the 10 Mbit cap and 5 Mbit/s direct: the stream is *not* bandwidth bound on a LAN; at 10 Mbit it is partly (84 KB = ~67 ms serialization).

MCP round trips, p50 ms (run1 / run2; runs with the Viewer idle):

| Link | empty RPC (refused `mouse_move`) | `screenshot` (~70 KB) | `zoom` (crop) | `wait` 0.1 s |
|---|---|---|---|---|
| LAN direct | 123, 68 / 51, 74 | 69, 58 / 57, 233 | 48, 66 / 46, 56 | 167, 140 / 171, 161 |
| +50 ms | 129 / 136 | 179 / 123 | 70 / 80 | 364 / 236 |
| +150 ms | 208 / 217 | 263 / 287 | 265 / 238 | 367 / 547 |
| 10 Mbit | 64 / - | 133 / - | 51 / - | 341 / - |
| +150 ms, 10 Mbit | 198 / 211 | 483 / 258 | 267 / 239 | 376 / 367 |

Reading: each extra RTT shows up one-for-one on every call (empty RPC +RTT; `screenshot` ~ +RTT plus transfer). While a Viewer stream ran concurrently the same calls were 10-40 % slower (e.g. screenshot 293 vs 263 ms p50 at +150 ms, 98 vs 69 ms direct, run 1); the likely cause is sharing one tunnel and Wi-Fi link **[I]**. **Measured Agent step at +150 ms** (action RPC ~210 ms + screenshot ~270 ms) is ~480 ms, versus ~120 ms on this LAN.

### Model check **[I vs M]**

Model (`model.mjs`): `cycle = max(E + 50, E + S + RTT + D)`, E=17 ms, D=10 ms, S = KB x 8 / Mbit, RTT = 70 ms (LAN effective) + added.

| Link | model fps (stop-and-wait) | measured fps |
|---|---|---|
| LAN | 10.3 | 7.6 - 9.6 |
| +50 ms | 6.8 | 1.9 - 6.2 |
| +150 ms | 4.0 | 2.9 - 4.7 |
| 10 Mbit | 6.1 | 5.2 |
| +50 ms, 10 Mbit | 4.7 | 3.5 - 4.5 |
| +150 ms, 10 Mbit | 3.2 | 2.7 - 2.8 |

The model tracks within ~20-30 % (over-predicts slightly, plausibly Wi-Fi jitter). It is good enough to rank options, not to promise numbers.

## 4. Options, ranked by impact / effort

Model rows for the options (same constants; "pipelined" = window of 3 frames in flight, latest-wins; input->visible is the model's estimate for a pointer move once the Viewer holds control **[I]**):

| Link | as built fps / i2v ms | pipelined x3, same JPEG | pipelined x3 + small JPEG (25 KB) | H.264 13 KB, window 8 |
|---|---|---|---|---|
| LAN (eff 70 ms) | 10 / 165 | 20 / 116 | 20 / 116 | 20 / 109 |
| +50 ms | 6.8 / 240 | 20 / 166 | 20 / 166 | 20 / 159 |
| +150 ms | 4.0 / 390 | 12 / 266 | 12 / 266 | 20 / 259 |
| +50 ms, 10 Mbit | 4.7 / 341 | 14 / 233 | 18 / 186 | 20 / 170 |
| +150 ms, 10 Mbit | 3.2 / 491 | 9.5 / 333 | 11 / 286 | 20 / 270 |

Input->visible has a floor of about one RTT plus encode/decode, so no stream change beats physics: ~+RTT is the best case.

### 1. Pipeline the frames (in-flight window, ack carries `seq`)  - highest value, lowest effort

- Fixes: the link idling for an RTT after each frame; also removes the average half-cycle stall an input waits behind the in-flight frame.
- Change: allow N (2-4) unacked frames; ack `{seq}`; if the window is full, skip (the next send takes the newest frame, as now). `viewer/mod.rs:96-131`, `web/src/viewer.ts:102-110`. Keep the 50 ms pacing floor. Cap in-flight *bytes* too so a slow link does not bufferbloat (the lack of a send queue is a real virtue of today's code; keep it: drop, never queue).
- Expected: +150 ms: ~4 -> ~12 fps; +50 ms: ~7 -> 20 fps; input->visible -100 to -125 ms at +150 ms **[I]**.
- Cost: small (one daemon file, one Viewer file, a protocol field). Risk: with window > 1 and a bandwidth-limited link frames queue in TCP/ssh buffers; bound by bytes in flight (measure ack-to-send rate, not just count). No ADR.
- Proof: rerun `matrix.mjs`; success = fps at +150 ms >= 10 and frame gap p90 not worse than today at 10 Mbit.

### 2. Agent: return the screenshot with the action (and `wait` semantics)  - high value, low effort

- Fixes: the extra RTT + ~70 KB transfer per Agent step. **Measured**: action ~210 ms + screenshot ~270 ms at +150 ms; combined into one call it would be ~270 ms (action RTT plus the same transfer) **[I]**.
- Change: optional `screenshot: true|"none"|"zoom"` on action tools (default for click/key could return a 640-wide settled shot after the 150 ms settle already implemented in `wait.rs`); document `wait(until_change=true)` as the cheap "did it work" check; allow `screenshot` with a `scale`/`max_width` and `region`.
- Expected: ~40 % off every act-and-look step at +150 ms; larger saving in Agent wall time than any stream change, since Agents never watch the Viewer stream.
- Cost: small to medium (tool schemas + action result type, `mcp.rs`/`actions.rs`). Risk: token cost of images on every action, so keep it opt-in/small by default. Tool-contract change; no ADR (note in docs).
- Proof: Agent loop microbenchmark (`mcp.mjs` extension: `click` + result) at +150 ms: step time <= 300 ms (from ~480 ms).

### 3. Adaptive quality / resolution from the ack rate  - medium impact, low-medium effort

- Fixes: bandwidth-bound links. **Measured here (local ffmpeg/ImageMagick on 147 captured frames of a video desktop, 84.5 KB avg)**: q75 -> q50 = 53.6 KB (-24 % vs re-encoded q75 71 KB), q35 = 42 KB; resize 75 % = 46 KB; resize 50 % = 25 KB (-65 %).
- Change: server keeps an EWMA of ack interval and bytes; steps (quality, scale) down when send->ack time exceeds a budget, back up when it recovers. Viewer already scales to canvas.
- Expected: at +150 ms/10 Mbit: ~3 -> ~11 fps combined with option 1 **[I]**. No gain on a fast link (and it trades sharpness for fps; text readability matters for the Agent, whose screenshots stay q85).
- Cost: small. Risk: oscillation; hysteresis needed. No ADR.
- Proof: `+150ms,10Mbit` fps >= 8 with KB/frame <= 30.

### 4. H.264 (x264 zerolatency, or VA-API) with WebCodecs decode

- Fixes: bytes per frame (and encode CPU is the cost). **Measured locally** (ffmpeg, this laptop, JPEG-decoded frames at 7 fps): x264 `veryfast` `-tune zerolatency` crf28 = **13 KB/frame** (6.5x smaller than the 84.5 KB JPEGs); crf23 = 23 KB; `ultrafast` crf28 = 27 KB. Local encode ~25 ms CPU per 1080p frame on 16 threads; the Target (Renoir) CPU cost is **unmeasured**.
- Browser: WebCodecs `VideoDecoder` with `optimizeForLatency` ([Chromium commit](https://github.com/chromium/chromium/commit/585fdc16e1970cf0ee1f050603a3e1b7fe31c0e5); a [W3C issue](https://github.com/w3c/webcodecs/issues/491) reports it can slow decode at 4K - **[U]** for 1080p).
- Hardware: VA-API H.264 on Renoir should work through Mesa; AV1 encode is not available on VCN 2. **[U]**, not checked on the Target.
- Expected: on a bandwidth-bound link it is the real fix (20 fps at +150 ms/10 Mbit in the model), but it adds a keyframe/loss-recovery problem (a dropped or late frame breaks the chain; needs periodic IDR and a "request keyframe" message) and the decode path differs per browser.
- Cost: high (encoder dependency, new protocol, Viewer decode, packaging). Needs an ADR (codec, deps, loss recovery, MJPEG fallback for the Agent screenshots, which stay JPEG). Do after 1 and 3 show what is still missing.
- Proof: same matrix; success = <= 20 KB/frame average and fps >= 15 at `+150ms,10Mbit`.

### 5. Transport: direct overlay (Tailscale/WireGuard) vs `ssh -L`; WebRTC/WebTransport

- `ssh -L` is TCP-in-TCP: packet loss on a WAN stalls *all* later frames (head-of-line blocking), and ssh's channel window is 2 MB, which caps throughput at roughly 250 Mbit/s at 60 ms RTT ([BSDCan SSH performance paper](https://papers.FreeBSD.org/2017/bsdcan/jude-ssh_performance.files/Paper_-_SSH_Performance.pdf)): irrelevant for our ~5 Mbit stream, so windowing is **not** a problem for us **[I]**. Loss/HOL blocking is the real WAN risk, and **I could not measure it** (the proxy has no loss model).
- Tailscale tries a direct UDP WireGuard path and falls back to relays ([Tailscale DERP docs](https://tailscale.com/kb/1232/derp-servers)); that removes the ssh hop but still carries our WS over TCP, so no HOL fix. It helps reach and NAT traversal (already the map's plan) more than latency.
- WebRTC gives UDP media with congestion control built for interactive video (requirements in [RFC 8836](https://www.rfc-editor.org/rfc/rfc8836.html)) and no HOL, and would pair naturally with H.264. WebTransport (QUIC) gives datagrams/streams without TCP HOL and was reported as baseline across Chrome, Firefox and Safari in 2026 ([WebRTC.ventures](https://webrtc.ventures/2026/04/webtransport-is-now-baseline-what-it-means-for-real-time-media/) - **[U]**, secondary source, verify on caniuse).
- Cost: high (NAT/relay, signalling, auth in front of the loopback-only guard). Needs an ADR (ADR 0001 already anticipates WebRTC off-LAN). Defer until a lossy-link measurement says TCP is the problem.
- Proof: add loss (1-2 %) to the proxy; compare p90 frame gap TCP vs QUIC prototype.

### 6. Local cursor rendering in the Viewer

- Fixes: *perceived* pointer latency. With `CursorMode::Embedded` (`portal/src/lib.rs:70`) the cursor moves only when a frame arrives; at +150 ms the pointer feels ~250-400 ms behind **[I]**. Metadata mode would send cursor position/bitmap out of band and the Viewer would draw it at the local pointer immediately.
- Cost: medium (portal option, cursor metadata path in `capture`, Viewer overlay, hide-when-takeover logic). Whether KWin reports usable cursor metadata via this portal flow is **[U]**. Likely no ADR (changes the capture contract, mention in docs).
- Proof: pointer-to-pointer latency in the Viewer ~0 ms independent of RTT; content latency unchanged.

### 7. Damage / tile updates

- Appealing for static desktops but: KWin's damage metadata can be lost when the consumer drops frames, which we do by design (latest-wins) - [KDE bug 510561](https://bugs.kde.org/show_bug.cgi?id=510561) recommends checking sequence gaps and treating the whole frame as damaged (and `DISCONT` is never set on KDE). With latest-wins, most frames would be "full damage" anyway. H.264 gives most of the same win without that bookkeeping. Low priority; high effort.

### 8. Input coalescing

- Browsers already coalesce `pointermove`; the daemon applies in FIFO order with a compositor roundtrip per flush (`emitter.rs:18`). On a far link the uplink is a few hundred bytes per event, so bandwidth is irrelevant; the only risk is a backlog if the daemon is slower than the event rate, which I did not observe and could not test (no control). Skip until a queue depth shows up in stats; if it does, collapse consecutive pointer-motion events to the latest.

## 5. Recommendation: v0.2 "far link" milestone

Do these three, in order. Together they are about three small PRs and cover both audiences (human Viewer and Agent):

1. **`feat(viewer): pipeline frames with a byte-bounded in-flight window`**. Prove: rerun `27-probe/matrix.mjs`; fps at `+150ms` goes from 3-5 to >= 10, `+150ms,10Mbit` frame-gap p90 no worse than 455 ms (today), and Viewer `stats.ts` input->visible median at +150 ms drops by >= 100 ms (needs a human takeover session; run it with Raja driving).
2. **`feat(agent): return a settled screenshot with each action`**. Prove: act-and-look step at `+150ms` <= 300 ms p50 (today ~480 ms measured), and unchanged on LAN.
3. **`feat(viewer): adapt JPEG quality and scale to the link`**. Prove: `+150ms,10Mbit` fps >= 8 and KB/frame <= 30 while LAN stays at q75, full scale.

Then re-measure with a loss/jitter-capable shaper (e.g. `tc netem` on a real far Target, or a mobile hotspot) before committing to H.264 + WebRTC/WebTransport (candidate v0.3, needs two ADRs). Local cursor rendering is the best "feels fast" win after those if pointer lag is the complaint.

## 6. Not measured, and why

- True input->visible on the Viewer path: Raja's Viewer held control; I may not click or take over. Needs a session where the Viewer is driven by the human (STATE.md gives ~88 ms on LAN).
- Idle desktop baseline (bytes/s, fps when nothing changes): a video was playing full screen.
- Packet loss, jitter, slow start, router buffers: the user-space proxy cannot model them. Needs `tc netem` on the Target or a real remote host.
- Target encode time and CPU: not profiled, daemon not to be restarted or instrumented.
- VA-API on Renoir, WebTransport/WebCodecs behaviour per browser: external claims, not run here.
- The pipelined/adaptive/H.264 rows are model output; no prototype was built (read-only on the daemon).
