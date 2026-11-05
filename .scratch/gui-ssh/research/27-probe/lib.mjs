// Shared helpers for the remote-latency probes. The token is read from $GUI_SSH_TOKEN, else from
// the Target over ssh at runtime; it is never printed or stored.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const now = () => performance.now();

export function getToken() {
  if (process.env.GUI_SSH_TOKEN) return process.env.GUI_SSH_TOKEN.trim();
  return execFileSync("ssh", ["fedora-kde", "~/.local/bin/gui-ssh", "token"], { encoding: "utf8" }).trim();
}

export function stats(xs) {
  if (!xs.length) return { n: 0 };
  const s = [...xs].sort((a, b) => a - b);
  const q = (p) => s[Math.min(s.length - 1, Math.floor(p * s.length))];
  const mean = xs.reduce((a, b) => a + b, 0) / xs.length;
  return { n: xs.length, min: s[0], p50: q(0.5), p90: q(0.9), max: s[s.length - 1], mean };
}
export const fmt = (x) => (x === undefined ? "-" : x.toFixed(0));

/**
 * A Viewer socket. `ack` controls whether it acks frames like the real Viewer (it must, or the
 * daemon stops sending). `decodeMs` simulates browser decode+draw time before the ack.
 */
export class Viewer {
  constructor(base, token, { ack = true, decodeMs = 0, keep = false } = {}) {
    this.keep = keep;
    this.jpegs = [];
    this.base = base;
    this.token = token;
    this.ack = ack;
    this.decodeMs = decodeMs;
    this.frames = []; // {t, seq, bytes, hash, w, h, afterInput}
    this.control = undefined;
    this.actions = []; // {t, kind, outcome}
    this.header = undefined;
    this.onframe = [];
  }
  async open() {
    const host = new URL(this.base).host;
    const url = `ws://${host}/ws?token=${this.token}`;
    this.ws = new WebSocket(url, { headers: { Origin: `http://${host}` } });
    this.ws.binaryType = "arraybuffer";
    await new Promise((res, rej) => {
      this.ws.onopen = res;
      this.ws.onerror = (e) => rej(new Error("ws error " + (e.message ?? "")));
    });
    this.ws.onmessage = (ev) => this.#msg(ev);
    return this;
  }
  #msg(ev) {
    const t = now();
    if (typeof ev.data === "string") {
      const m = JSON.parse(ev.data);
      if (m.type === "control") this.control = m.holder;
      else if (m.type === "action") this.actions.push({ t, kind: m.kind, outcome: m.outcome });
      else if (m.type === "frame") this.header = m;
      return;
    }
    const buf = Buffer.from(ev.data);
    const h = this.header ?? {};
    const f = { t, seq: h.seq, bytes: buf.length, w: h.width, h: h.height, afterInput: h.after_input, q: h.quality, scale: h.scale, hash: createHash("sha1").update(buf).digest("hex").slice(0, 12) };
    this.header = undefined;
    if (this.keep) this.jpegs.push(buf);
    this.frames.push(f);
    for (const cb of this.onframe) cb(f);
    if (this.ack) setTimeout(() => this.ws.readyState === 1 && this.ws.send(JSON.stringify({ type: "ack", seq: f.seq })), this.decodeMs);
  }
  send(msg) { this.ws.send(JSON.stringify(msg)); }
  close() { try { this.ws.close(); } catch {} }
  /** Resolves with the first frame (arriving after this call) that satisfies `pred`, or undefined on timeout. */
  waitFrame(pred, timeoutMs) {
    return new Promise((res) => {
      const timer = setTimeout(() => { this.onframe = this.onframe.filter((c) => c !== cb); res(undefined); }, timeoutMs);
      const cb = (f) => { if (pred(f)) { clearTimeout(timer); this.onframe = this.onframe.filter((c) => c !== cb); res(f); } };
      this.onframe.push(cb);
    });
  }
}

/** Minimal MCP Streamable HTTP client (JSON or SSE replies). */
export class Mcp {
  constructor(base, token) { this.url = base + "/mcp"; this.token = token; this.id = 0; }
  async #post(body) {
    const headers = { "content-type": "application/json", accept: "application/json, text/event-stream", authorization: `Bearer ${this.token}` };
    if (this.session) headers["mcp-session-id"] = this.session;
    const res = await fetch(this.url, { method: "POST", headers, body: JSON.stringify(body) });
    const sid = res.headers.get("mcp-session-id");
    if (sid) this.session = sid;
    const text = await res.text();
    if (!body.id) return undefined;
    const ct = res.headers.get("content-type") ?? "";
    const payload = ct.includes("text/event-stream")
      ? text.split("\n").filter((l) => l.startsWith("data:")).map((l) => l.slice(5).trim()).filter((l) => l.startsWith("{")).map((l) => JSON.parse(l)).find((m) => m.id === body.id)
      : JSON.parse(text);
    if (!payload) throw new Error("no MCP reply: " + text.slice(0, 200));
    return { payload, bytes: text.length };
  }
  async init() {
    await this.#post({ jsonrpc: "2.0", id: ++this.id, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "latency-probe", version: "0" } } });
    await this.#post({ jsonrpc: "2.0", method: "notifications/initialized" });
    return this;
  }
  /** Returns {ms, bytes, result}. */
  async call(name, args = {}) {
    const t = now();
    const r = await this.#post({ jsonrpc: "2.0", id: ++this.id, method: "tools/call", params: { name, arguments: args } });
    return { ms: now() - t, bytes: r.bytes, result: r.payload.result ?? r.payload };
  }
  async close() {
    if (!this.session) return;
    try { await fetch(this.url, { method: "DELETE", headers: { authorization: `Bearer ${this.token}`, "mcp-session-id": this.session } }); } catch {}
  }
}
