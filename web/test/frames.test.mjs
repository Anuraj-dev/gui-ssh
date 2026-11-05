// Frames are drawn and acked in arrival order even when decodes finish out of order.
import assert from "node:assert/strict";
import { test } from "node:test";
import { FrameDrawer } from "../dist/frames.js";

function setup() {
  const log = [];
  const decodes = new Map();
  const drawer = new FrameDrawer({
    decode: (blob) => new Promise((resolve, reject) => decodes.set(blob, { resolve, reject })),
    draw: (bitmap, header) => log.push(`draw ${header?.seq}:${bitmap}`),
    ack: (seq) => log.push(`ack ${seq}`),
  });
  return { drawer, log, decodes };
}
const tick = () => new Promise((r) => setImmediate(r));

test("a newer frame that decodes first waits for the older one", async () => {
  const { drawer, log, decodes } = setup();
  drawer.push("a", { seq: 1 });
  drawer.push("b", { seq: 2 });
  decodes.get("b").resolve("B");
  await tick();
  assert.deepEqual(log, []);
  decodes.get("a").resolve("A");
  await tick();
  assert.deepEqual(log, ["draw 1:A", "ack 1", "draw 2:B", "ack 2"]);
});

test("a frame that fails to decode is still acked and does not block the next", async () => {
  const { drawer, log, decodes } = setup();
  const warn = console.warn;
  console.warn = () => {};
  drawer.push("a", { seq: 1 });
  drawer.push("b", { seq: 2 });
  decodes.get("a").reject(new Error("bad jpeg"));
  decodes.get("b").resolve("B");
  await tick();
  console.warn = warn;
  assert.deepEqual(log, ["ack 1", "draw 2:B", "ack 2"]);
});
