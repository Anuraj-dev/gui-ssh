// Viewer stream: frames/s, bytes/frame, bandwidth, inter-arrival, over `secs` (first 2 s dropped).
// Acks like the real Viewer (after `decodeMs`). Optional --dump DIR stores the raw JPEGs.
import { Viewer, getToken, sleep, stats } from "./lib.mjs";
import { writeFileSync, mkdirSync } from "node:fs";

export async function runStream(base, token, { secs = 15, decodeMs = 10, dump } = {}) {
  const v = new Viewer(base, token, { decodeMs, keep: !!dump });
  await v.open();
  await sleep(secs * 1000);
  v.close();
  if (dump) {
    mkdirSync(dump, { recursive: true });
    v.jpegs.forEach((b, i) => writeFileSync(`${dump}/f${String(i).padStart(4, "0")}.jpg`, b));
    writeFileSync(`${dump}/times.json`, JSON.stringify(v.frames.map((f) => f.t)));
  }
  const t0 = v.frames[0]?.t ?? 0;
  const fs = v.frames.filter((f) => f.t - t0 > 2000);
  const span = fs.length > 1 ? (fs.at(-1).t - fs[0].t) / 1000 : 1;
  const ia = fs.slice(1).map((f, i) => f.t - fs[i].t);
  const bytes = fs.map((f) => f.bytes);
  const dseq = fs.length > 1 ? (fs.at(-1).seq - fs[0].seq) / span : 0;
  return {
    control: v.control,
    frames: fs.length,
    fps: (fs.length - 1) / span,
    compositorFps: dseq, // PipeWire frames/s the daemon saw (seq advances per compositor frame)
    kbPerFrame: stats(bytes).mean / 1000,
    mbit: (bytes.reduce((a, b) => a + b, 0) * 8) / 1e6 / span,
    interarrivalMs: stats(ia),
    steps: Object.entries(fs.reduce((m, f) => ((m[`q${f.q}@${f.scale}`] = (m[`q${f.q}@${f.scale}`] ?? 0) + 1), m), {})),
    lastStep: fs.length ? `q${fs.at(-1).q}@${fs.at(-1).scale}` : "-",
    firstFrameMs: v.frames[0] ? v.frames[0].t - 0 : undefined,
  };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const base = process.argv[2] ?? "http://127.0.0.1:7878";
  const r = await runStream(base, getToken(), { secs: Number(process.argv[3] ?? 15), dump: process.argv[4] });
  console.log(JSON.stringify(r, null, 1));
}
