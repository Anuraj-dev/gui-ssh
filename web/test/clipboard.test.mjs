// Clipboard chords in the input capture, with the keyboard lock on and off, and the bridge's
// text handling. Runs against the built modules (`npm test` builds first).
import assert from "node:assert/strict";
import { beforeEach, afterEach, mock, test } from "node:test";
import { ClipboardBridge, MAX_TEXT_BYTES, PASTE_WAIT_MS } from "../dist/clipboard.js";
import { captureInput } from "../dist/input.js";
import { KeyboardLock } from "../dist/lock.js";

let canvas, doc, sent, notices, written, writeFails, bridge, input;

function fire(target, type, props) {
  const e = Object.assign(new Event(type, { cancelable: true }), { repeat: false, ...props });
  target.dispatchEvent(e);
  return e;
}
const down = (target, code, extra) => fire(target, "keydown", { code, ...extra });
const up = (target, code, extra) => fire(target, "keyup", { code, ...extra });
const keys = () => sent.filter((m) => m.type === "key").map((m) => `${m.code}${m.down ? "+" : "-"}`);
const clip = () => sent.filter((m) => m.type.startsWith("clipboard"));

beforeEach(() => {
  mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  canvas = Object.assign(new EventTarget(), {
    focus() {}, setPointerCapture() {},
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 100 }),
  });
  doc = Object.assign(new EventTarget(), { fullscreenElement: null, hidden: false });
  sent = []; notices = []; written = []; writeFails = false;
  bridge = new ClipboardBridge({
    send: (m) => sent.push(m),
    writeText: async (t) => {
      if (writeFails) throw new Error("NotAllowedError");
      written.push(t);
    },
    press: (code) => input.press(code),
    onNotice: (n) => notices.push(n),
  });
  input = captureInput(canvas, (m) => sent.push(m), () => {}, () => false, bridge);
});
afterEach(() => mock.timers.reset());

test("Ctrl+V is not forwarded as keys and keeps its default so the paste event fires", () => {
  down(canvas, "ControlLeft", { ctrlKey: true });
  const v = down(canvas, "KeyV", { ctrlKey: true });
  assert.equal(v.defaultPrevented, false);
  bridge.paste("hello");
  const vUp = up(canvas, "KeyV", { ctrlKey: true });
  assert.equal(vUp.defaultPrevented, false);
  up(canvas, "ControlLeft");
  assert.deepEqual(keys(), ["ControlLeft+", "ControlLeft-"]);
  assert.deepEqual(clip(), [{ type: "clipboard_paste", text: "hello" }]);
});

test("a paste event cancels the fallback, so V is never forwarded", () => {
  down(canvas, "KeyV", { ctrlKey: true });
  bridge.paste("x");
  mock.timers.tick(PASTE_WAIT_MS * 3);
  up(canvas, "KeyV");
  assert.deepEqual(keys(), []);
});

test("with no paste event, V is forwarded after the wait and its release follows", () => {
  down(canvas, "ControlLeft", { ctrlKey: true });
  down(canvas, "KeyV", { ctrlKey: true });
  mock.timers.tick(PASTE_WAIT_MS - 1);
  assert.deepEqual(keys(), ["ControlLeft+"]);
  mock.timers.tick(1);
  assert.deepEqual(keys(), ["ControlLeft+", "KeyV+"]);
  up(canvas, "KeyV");
  assert.deepEqual(keys(), ["ControlLeft+", "KeyV+", "KeyV-"]);
  assert.deepEqual(clip(), []);
});

test("a Ctrl+V tapped before any paste event is forwarded as a press and release", () => {
  down(canvas, "KeyV", { ctrlKey: true });
  up(canvas, "KeyV");
  assert.deepEqual(keys(), ["KeyV+", "KeyV-"]);
  mock.timers.tick(PASTE_WAIT_MS * 2);
  assert.deepEqual(keys(), ["KeyV+", "KeyV-"]);
});

test("V without Ctrl is an ordinary key", () => {
  const v = down(canvas, "KeyV");
  assert.equal(v.defaultPrevented, true);
  up(canvas, "KeyV");
  assert.deepEqual(keys(), ["KeyV+", "KeyV-"]);
});

test("Ctrl+C and Ctrl+X ask the daemon to pull before the key goes out", () => {
  for (const code of ["KeyC", "KeyX"]) {
    sent.length = 0;
    down(canvas, code, { ctrlKey: true });
    up(canvas, code);
    assert.deepEqual(sent.map((m) => m.type), ["clipboard_pull", "key", "key"]);
    assert.equal(sent[0].after_copy, true);
  }
});

test("C without Ctrl pulls nothing", () => {
  down(canvas, "KeyC");
  assert.deepEqual(clip(), []);
});

test("an empty or oversized local clipboard sends nothing", () => {
  bridge.paste("");
  bridge.paste("a".repeat(MAX_TEXT_BYTES + 1));
  assert.deepEqual(clip(), []);
  assert.equal(notices.length, 1);
  assert.equal(notices[0].kind, "error");
  bridge.paste("a".repeat(MAX_TEXT_BYTES));
  assert.equal(clip().length, 1);
});

test("the size cap counts bytes, not characters", () => {
  bridge.paste("é".repeat(MAX_TEXT_BYTES / 2 + 1));
  assert.deepEqual(clip(), []);
});

test("releasing everything cancels a pending fallback", () => {
  down(canvas, "KeyV", { ctrlKey: true });
  input.releaseAll();
  mock.timers.tick(PASTE_WAIT_MS * 2);
  assert.deepEqual(keys(), []);
});

test("the Pull button asks without a copy", () => {
  bridge.pull();
  assert.deepEqual(clip(), [{ type: "clipboard_pull", after_copy: false }]);
});

test("text from the Target is written to the local clipboard", async () => {
  await bridge.fromTarget("from target");
  assert.deepEqual(written, ["from target"]);
  assert.deepEqual(notices, [{ kind: "copied" }]);
});

test("a refused write waits for a click, which retries it", async () => {
  writeFails = true;
  await bridge.fromTarget("later");
  assert.deepEqual(notices, [{ kind: "blocked" }]);
  writeFails = false;
  await bridge.copyPending();
  assert.deepEqual(written, ["later"]);
  assert.equal(notices.at(-1).kind, "copied");
  await bridge.copyPending();
  assert.deepEqual(written, ["later"]);
});

test("a daemon refusal is shown", () => {
  bridge.failed("nope");
  assert.deepEqual(notices, [{ kind: "error", message: "nope" }]);
});

test("with the keyboard locked, Ctrl+V keeps its default and reaches the input once", () => {
  new KeyboardLock({
    doc, win: new EventTarget(), root: { requestFullscreen: async () => {} },
    keys: input, takeControl() {}, onChange() {}, onNotice() {},
  });
  // Put the lock on without going through fullscreen: F1 enters, which needs fullscreen support.
  const lockDoc = doc;
  lockDoc.fullscreenElement = {};
  return (async () => {
    down(lockDoc, "F1");
    await new Promise((r) => setImmediate(r));
    // Locked keys are caught on the document; the canvas never sees them.
    const v = down(lockDoc, "KeyV", { ctrlKey: true });
    assert.equal(v.defaultPrevented, false);
    const other = down(lockDoc, "KeyA");
    assert.equal(other.defaultPrevented, true);
    bridge.paste("locked");
    up(lockDoc, "KeyV");
    assert.deepEqual(clip(), [{ type: "clipboard_paste", text: "locked" }]);
    assert.deepEqual(keys().filter((k) => k.startsWith("KeyV")), []);
  })();
});
