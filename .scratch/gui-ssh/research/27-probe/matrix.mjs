// Runs the stream + MCP probes against the real daemon through the delay proxy at several
// simulated link profiles. Starts and stops its own proxy child (pid logged); token read at runtime.
//   node matrix.mjs > results.json
import { spawn } from "node:child_process";
import { getToken, sleep } from "./lib.mjs";
import { runStream } from "./stream.mjs";
import { runMcp } from "./mcp.mjs";

const REAL = process.env.REAL ?? "http://127.0.0.1:7878";
const PROXY_PORT = 7880;
// extra RTT (ms) and caps (Mbit/s, 0 = none) added on top of the real LAN link
const PROFILES = JSON.parse(process.env.PROFILES ?? "null") ?? [
  { name: "direct", rtt: 0, down: 0, up: 0 },
  { name: "+50ms", rtt: 50, down: 0, up: 0 },
  { name: "+150ms", rtt: 150, down: 0, up: 0 },
  { name: "10Mbit", rtt: 0, down: 10, up: 10 },
  { name: "+50ms,10Mbit", rtt: 50, down: 10, up: 10 },
  { name: "+150ms,10Mbit", rtt: 150, down: 10, up: 10 },
  { name: "direct (repeat)", rtt: 0, down: 0, up: 0 },
];
const token = getToken();
const results = [];
for (const p of PROFILES) {
  let proxy, base = REAL;
  if (p.rtt || p.down || p.up) {
    proxy = spawn("node", ["delay-proxy.mjs", "--listen", PROXY_PORT, "--target", 7878, "--rtt", p.rtt, "--down-mbit", p.down, "--up-mbit", p.up], { stdio: ["ignore", "ignore", "inherit"] });
    console.error(`[matrix] ${p.name}: proxy pid ${proxy.pid}`);
    base = `http://127.0.0.1:${PROXY_PORT}`;
    await sleep(400);
  }
  try {
    const r = { profile: p };
    console.error(`[matrix] ${p.name}: stream`);
    r.stream = await runStream(base, token, { secs: 15, decodeMs: 10 });
    console.error(`[matrix] ${p.name}: mcp`);
    r.mcp = await runMcp(base, token);
    console.error(`[matrix] ${p.name}: mcp while viewer streams`);
    const [mcpBusy] = await Promise.all([runMcp(base, token, { moves: 8, shots: 4, zooms: 0, waits: 0 }), runStream(base, token, { secs: 14, decodeMs: 10 })]);
    r.mcpWhileStreaming = { mouse_move: mcpBusy.mouse_move, screenshot: mcpBusy.screenshot };
    results.push(r);
  } finally {
    if (proxy) { proxy.kill(); await sleep(300); }
  }
}
console.log(JSON.stringify(results, null, 1));
