// Calibrates the proxy: tiny GET / over one keep-alive connection, gap between requests varied.
import http from "node:http";
import { sleep, stats, now } from "./lib.mjs";
const port = Number(process.argv[2]); const gap = Number(process.argv[3] ?? 0);
const agent = new http.Agent({ keepAlive: true, maxSockets: 1 });
const get = () => new Promise((res) => { const t = now(); http.get({ host: "127.0.0.1", port, path: "/", agent }, (r) => { r.resume(); r.on("end", () => res(now() - t)); }); });
await get();
const xs = [];
for (let i = 0; i < 20; i++) { xs.push(await get()); await sleep(gap); }
console.log(`port ${port} gap ${gap}ms`, JSON.stringify(Object.fromEntries(Object.entries(stats(xs)).map(([k, v]) => [k, +v.toFixed(1)]))));
agent.destroy();
