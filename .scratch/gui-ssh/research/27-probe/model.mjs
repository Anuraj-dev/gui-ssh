// Analytic model of the Viewer stream, fed with measured constants. Pure arithmetic, no network.
//   node model.mjs
// Stop-and-wait (as built): the daemon sends one frame, waits for the Viewer's ack, then
// sleeps until >=50 ms after the previous send (MAX_FPS=20). Cycle per frame:
//   cycle = max(E + 50-pacing floor, E + S + RTT + D)       (E encode, S serialization, D decode)
// Pipelined with window W: fps = min(W/cycle, bandwidth cap, pacing cap, compositor ~35 fps).
const E_JPEG = 17;   // ms, inferred from daemon pacing (not directly measured on the Target)
const D = 10;        // ms, decode+draw on a laptop Viewer (matrix used decodeMs=10)
const PACE = 50;     // ms, viewer/mod.rs next_send
const COMPOSITOR = 35;

const sKB = (kb, mbit) => (mbit ? (kb * 8) / mbit : 0) ; // ms to serialize kb KB at mbit Mbit/s (KB*8/Mbit = ms)

function fps({ rtt, kb, mbit = 0, window = 1, enc = E_JPEG, dec = D, pace = PACE }) {
  const S = sKB(kb, mbit);
  const cycle = Math.max(enc + pace, enc + S + rtt + dec);
  const byWindow = (window * 1000) / cycle;
  const byBw = mbit ? (mbit * 1e6) / (kb * 8 * 1000) : Infinity;
  const byPace = 1000 / pace;
  return { fps: Math.min(byWindow, byBw, byPace, COMPOSITOR), cycle, S };
}

// input->visible for a pointer move once the Viewer holds control (inferred, not measured):
// up-link half RTT + EIS inject (~5) + wait for next compositor frame (avg 1/(2*fps_c)) + encode
// + (stall behind in-flight frame: avg half cycle for stop-and-wait, ~0 when pipelined/latest-wins)
// + serialization + down-link half RTT + decode.
function inputToVisible({ rtt, kb, mbit = 0, window = 1, enc = E_JPEG, dec = D }) {
  const { cycle, S } = fps({ rtt, kb, mbit, window, enc, dec });
  const stall = window === 1 ? cycle / 2 : 0;
  return rtt / 2 + 5 + 1000 / COMPOSITOR / 2 + stall + enc + S + rtt / 2 + dec;
}

const rows = [];
// rtt = measured LAN effective RTT (Wi-Fi power save: ~70 ms p50 empty RPC) + simulated add
const BASE = 70;
for (const [name, add, mbit] of [["LAN", 0, 0], ["+50ms", 50, 0], ["+150ms", 150, 0], ["10Mbit", 0, 10], ["+50ms,10Mbit", 50, 10], ["+150ms,10Mbit", 150, 10]]) {
  const rtt = BASE + add;
  const mk = (label, o) => ({ name, label, rtt, ...fps({ rtt, mbit, ...o }), i2v: inputToVisible({ rtt, mbit, ...o }) });
  rows.push(mk("as built (JPEG 84KB, stop-and-wait)", { kb: 84 }));
  rows.push(mk("window=3 (JPEG 84KB)", { kb: 84, window: 3 }));
  rows.push(mk("window=3 + q50/scale (JPEG 25KB)", { kb: 25, window: 3 }));
  rows.push(mk("H.264 veryfast crf28 (13KB, E=10)", { kb: 13, window: 8, enc: 10 }));
}
console.log("| link | option | eff RTT ms | cycle ms | fps | input->visible ms (inferred) |");
console.log("|---|---|---|---|---|---|");
for (const r of rows) console.log(`| ${r.name} | ${r.label} | ${r.rtt} | ${r.cycle.toFixed(0)} | ${r.fps.toFixed(1)} | ${r.i2v.toFixed(0)} |`);
