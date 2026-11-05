// MCP tool round trips. mouse_move is REFUSED while a human holds control (the usual state while
// someone watches), so it costs one request/response and no input: a clean "empty RPC" RTT.
import { Mcp, getToken, stats, sleep } from "./lib.mjs";

export async function runMcp(base, token, { moves = 15, shots = 6, zooms = 3, waits = 3 } = {}) {
  const m = await new Mcp(base, token).init();
  const timed = async (name, args, n) => {
    const ms = [], bytes = [];
    let err;
    for (let i = 0; i < n; i++) {
      const r = await m.call(name, args);
      ms.push(r.ms); bytes.push(r.bytes);
      if (r.result.isError) err = r.result.content?.[0]?.text?.slice(0, 40);
      await sleep(150);
    }
    return { ms: stats(ms), kb: stats(bytes).mean / 1000, err };
  };
  const out = {};
  out.mouse_move = await timed("mouse_move", { coordinate: [640, 400] }, moves);
  out.screenshot = await timed("screenshot", {}, shots);
  out.zoom = await timed("zoom", { region: [0, 0, 640, 400] }, zooms);
  out.wait_sleep_100ms = await timed("wait", { duration: 0.1, until_change: false }, waits);
  await m.close();
  return out;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  console.log(JSON.stringify(await runMcp(process.argv[2] ?? "http://127.0.0.1:7878", getToken()), null, 1));
}
