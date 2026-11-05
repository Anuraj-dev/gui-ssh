// The daemon's session announcement and the status wording derived from it.
import assert from "node:assert/strict";
import { test } from "node:test";
import { KeyboardLock } from "../dist/lock.js";
import { WATCH_LABEL, driverText, parseHello } from "../dist/session.js";

test("a well-formed hello parses", () => {
  assert.deepEqual(parseHello({ type: "hello", watch_only: true }), { watchOnly: true });
  assert.deepEqual(parseHello({ type: "hello", watch_only: false }), { watchOnly: false });
});

test("malformed hello messages are rejected, so the session is never mistaken for view-only", () => {
  assert.equal(parseHello(null), undefined);
  assert.equal(parseHello("hello"), undefined);
  assert.equal(parseHello({ type: "control", watch_only: true }), undefined);
  assert.equal(parseHello({ type: "hello" }), undefined);
  assert.equal(parseHello({ type: "hello", watch_only: "yes" }), undefined);
});

test("driver text says plainly when the session is view-only", () => {
  assert.equal(driverText("agent", false), "Agent is driving");
  assert.equal(driverText("you", false), "You have control");
  assert.equal(driverText(undefined, true), "Disconnected, retrying…");
  assert.equal(driverText("agent", true), `${WATCH_LABEL} · Agent is driving`);
  // A watcher never has control itself.
  assert.equal(driverText("other_viewer", true), `${WATCH_LABEL} · Someone has control`);
  assert.equal(driverText("you", true), `${WATCH_LABEL} · Someone has control`);
});

test("F1 and the lock button do nothing when locking is disallowed", async () => {
  const doc = Object.assign(new EventTarget(), { fullscreenElement: null, hidden: false, async exitFullscreen() {} });
  const calls = [];
  const lock = new KeyboardLock({
    doc,
    win: new EventTarget(),
    root: { async requestFullscreen() { calls.push("fullscreen"); } },
    keys: { keyDown() {}, keyUp() {}, releaseAll() {} },
    takeControl: () => calls.push("take_control"),
    canLock: () => false,
    onChange: () => calls.push("change"),
    onNotice: () => calls.push("notice"),
  });
  const f1 = Object.assign(new Event("keydown", { cancelable: true }), { code: "F1", repeat: false });
  doc.dispatchEvent(f1);
  lock.toggle();
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(calls, []);
  assert.equal(lock.active, false);
});
