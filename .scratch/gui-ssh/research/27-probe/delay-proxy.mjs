// User-space TCP delay proxy standing in for `tc netem` (no sudo here).
//   node delay-proxy.mjs --listen 7880 --target 7878 --rtt 150 [--down-mbit 10] [--up-mbit 0]
// Each direction is a FIFO "link": a chunk leaves the link after its serialization time at the
// cap (if any), then arrives one-way-delay (= rtt/2) later. The first byte of a connection also
// waits one extra RTT (stands in for the TCP handshake). Not modelled: loss, reordering, jitter,
// TCP slow start / congestion windows (both legs are loopback TCP), bufferbloat limits (the queue
// is unbounded).
import net from "node:net";

const arg = (name, dflt) => {
  const i = process.argv.indexOf("--" + name);
  return i < 0 ? dflt : Number(process.argv[i + 1]);
};
const listen = arg("listen", 7880);
const target = arg("target", 7878);
const rtt = arg("rtt", 0);
const down = arg("down-mbit", 0); // target -> client
const up = arg("up-mbit", 0); // client -> target
const oneWay = rtt / 2;

function link(src, dst, mbit, startAt) {
  const queue = []; // {at, buf}
  let freeAt = startAt; // when the link finishes serializing what is queued
  let timer;
  const pump = () => {
    timer = undefined;
    const t = performance.now();
    while (queue.length && queue[0].at <= t) dst.write(queue.shift().buf);
    if (queue.length) timer = setTimeout(pump, Math.max(0, queue[0].at - t));
  };
  src.on("data", (buf) => {
    const t = performance.now();
    const start = Math.max(t, freeAt);
    freeAt = mbit > 0 ? start + (buf.length * 8) / (mbit * 1000) : start; // ms
    queue.push({ at: freeAt + oneWay, buf });
    if (!timer) timer = setTimeout(pump, Math.max(0, queue[0].at - performance.now()));
  });
  src.on("end", () => {
    // Deliver the tail, then half-close.
    const finish = () => (queue.length ? setTimeout(finish, 5) : dst.end());
    finish();
  });
}

net.createServer((client) => {
  const upstream = net.connect(target, "127.0.0.1");
  client.setNoDelay(true);
  upstream.setNoDelay(true);
  const start = performance.now() + rtt;
  link(client, upstream, up, start);
  link(upstream, client, down, start);
  const kill = () => { client.destroy(); upstream.destroy(); };
  client.on("error", kill);
  upstream.on("error", kill);
  client.on("close", kill);
  upstream.on("close", kill);
}).listen(listen, "127.0.0.1", () => console.error(`delay-proxy pid=${process.pid} :${listen} -> :${target} rtt=${rtt}ms down=${down || "inf"}Mbit up=${up || "inf"}Mbit`));
