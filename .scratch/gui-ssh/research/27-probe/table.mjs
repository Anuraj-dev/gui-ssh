import { readFileSync } from "node:fs";
const f = (x) => (x == null ? "-" : Math.round(x));
const g = (x, d = 1) => (x == null || x < 0 ? "-" : x.toFixed(d));
for (const file of process.argv.slice(2)) {
  console.log("##", file);
  console.log("| profile | fps | KB/frame | Mbit/s | frame gap p50/p90/max ms | mouse_move(refused) p50/p90 | screenshot p50/p90 | zoom p50 | wait p50 | mm busy p50 | shot busy p50 |");
  for (const r of JSON.parse(readFileSync(file))) {
    const s = r.stream, m = r.mcp, b = r.mcpWhileStreaming;
    console.log(`| ${r.profile.name} | ${g(s.fps)} | ${g(s.kbPerFrame, 0)} | ${g(s.mbit)} | ${f(s.interarrivalMs.p50)}/${f(s.interarrivalMs.p90)}/${f(s.interarrivalMs.max)} | ${f(m.mouse_move.ms.p50)}/${f(m.mouse_move.ms.p90)} | ${f(m.screenshot.ms.p50)}/${f(m.screenshot.ms.p90)} | ${f(m.zoom.ms.p50)} | ${f(m.wait_sleep_100ms.ms.p50)} | ${f(b.mouse_move.ms.p50)} | ${f(b.screenshot.ms.p50)} |`);
  }
}
