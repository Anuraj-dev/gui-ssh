// Keyboard lock state machine, run with fakes for the document, window and Keyboard Lock API,
// wired to the real input capture so held-key release and F1 filtering are tested end to end.
import assert from "node:assert/strict";
import { beforeEach, afterEach, mock, test } from "node:test";
import { captureInput } from "../dist/input.js";
import { KeyboardLock, LOCK_HOTKEY } from "../dist/lock.js";

let canvas, doc, win, sent, handBacks, log, lock, views, notices, keyboard;

const tick = () => new Promise((r) => setImmediate(r));

function fire(target, type, props = {}) {
  const e = Object.assign(new Event(type, { cancelable: true }), props);
  target.dispatchEvent(e);
  return e;
}
const keydown = (code, extra = {}) => fire(doc, "keydown", { code, repeat: false, ...extra });
const keyup = (code) => fire(doc, "keyup", { code, repeat: false });
const codes = () => sent.filter((m) => m.type === "key").map((m) => [m.code, m.down]);

function setup({ keyboardApi = "ok", fullscreen = "ok" } = {}) {
  canvas = Object.assign(new EventTarget(), {
    focus() {}, setPointerCapture() {},
    width: 100, height: 100,
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 100 }),
  });
  doc = Object.assign(new EventTarget(), {
    fullscreenElement: null,
    hidden: false,
    async exitFullscreen() { log.push("exitFullscreen"); doc.fullscreenElement = null; },
  });
  win = new EventTarget();
  sent = []; handBacks = 0; log = []; views = []; notices = [];
  keyboard = keyboardApi === "missing" ? undefined : {
    async lock() { log.push("lock"); if (keyboardApi === "reject") throw new Error("denied"); },
    unlock() { log.push("unlock"); },
  };
  const root = {
    async requestFullscreen() {
      log.push("requestFullscreen");
      if (fullscreen === "reject") throw new Error("blocked");
      doc.fullscreenElement = root;
    },
  };
  const input = captureInput(canvas, (m) => sent.push(m), () => handBacks++, () => lock.active);
  lock = new KeyboardLock({
    doc, win, root, keyboard, keys: input,
    takeControl: () => sent.push({ type: "take_control" }),
    onChange: (v) => views.push(v),
    onNotice: (n) => notices.push(n),
  });
}

beforeEach(() => mock.timers.enable({ apis: ["setTimeout", "setInterval"] }));
afterEach(() => mock.timers.reset());

async function lockOn() {
  keydown(LOCK_HOTKEY);
  await tick();
  assert.equal(lock.active, true);
}

test("F1 enters fullscreen, locks the keyboard, takes control, and is not forwarded", async () => {
  setup();
  const e = keydown("F1");
  assert.equal(e.defaultPrevented, true);
  await tick();
  keyup("F1");
  assert.deepEqual(log, ["requestFullscreen", "lock"]);
  assert.deepEqual(sent, [{ type: "take_control" }]);
  assert.deepEqual(views.at(-1), { locked: true, captured: true });
  assert.deepEqual(notices, ["locked"]);
});

test("F1 toggles lock off, unlocks, and leaves fullscreen; F1 is never forwarded", async () => {
  setup();
  await lockOn();
  keydown("F1");
  keyup("F1");
  assert.equal(lock.active, false);
  assert.deepEqual(log, ["requestFullscreen", "lock", "unlock", "exitFullscreen"]);
  assert.equal(views.at(-1).exitReason, "hotkey");
  assert.deepEqual(sent.filter((m) => m.type === "key"), []);
});

test("browser auto-repeat of F1 does not toggle", async () => {
  setup();
  await lockOn();
  keydown("F1", { repeat: true });
  assert.equal(lock.active, true);
});

test("F1 is not forwarded by the input capture even on the canvas", () => {
  setup();
  fire(canvas, "keydown", { code: "F1", repeat: false });
  fire(canvas, "keyup", { code: "F1", repeat: false });
  assert.deepEqual(sent, []);
});

test("locked: every key reaches the Target and is prevented, including Meta, Alt+F4, Ctrl+W", async () => {
  setup();
  await lockOn();
  for (const code of ["MetaLeft", "KeyQ", "AltLeft", "F4", "ControlLeft", "KeyW"]) {
    assert.equal(keydown(code).defaultPrevented, true, code);
  }
  assert.deepEqual(codes().map((c) => c[0]), ["MetaLeft", "KeyQ", "AltLeft", "F4", "ControlLeft", "KeyW"]);
  assert.ok(codes().every(([, down]) => down));
});

test("locked: Esc is an ordinary key, so a long hold never hands back", async () => {
  setup();
  await lockOn();
  keydown("Escape");
  mock.timers.tick(5000);
  keyup("Escape");
  assert.equal(handBacks, 0);
  assert.deepEqual(codes(), [["Escape", true], ["Escape", false]]);
});

test("unlocked: the Esc hold still hands back", () => {
  setup();
  fire(canvas, "keydown", { code: "Escape", repeat: false });
  mock.timers.tick(1000);
  assert.equal(handBacks, 1);
});

test("unlocked: other keys are not intercepted by the lock", () => {
  setup();
  const e = keydown("KeyA");
  assert.equal(e.defaultPrevented, false);
  assert.deepEqual(sent, []);
});

async function heldThenExit(exit) {
  await lockOn();
  keydown("MetaLeft");
  keydown("KeyQ");
  fire(canvas, "pointerdown", { button: 0, pointerId: 1, clientX: 10, clientY: 10 });
  sent.length = 0;
  exit();
  assert.equal(lock.active, false);
  assert.deepEqual(codes(), [["MetaLeft", false], ["KeyQ", false]]);
  assert.deepEqual(sent.filter((m) => m.type === "button").map((m) => m.down), [false]);
  mock.timers.tick(1000);
  assert.equal(sent.filter((m) => m.type === "keepalive").length, 0, "keepalive stops");
  assert.ok(log.includes("unlock"));
}

test("fullscreen exit (Chrome's long Esc) releases held input and ends the lock", async () => {
  setup();
  await heldThenExit(() => {
    doc.fullscreenElement = null;
    fire(doc, "fullscreenchange");
  });
  assert.equal(views.at(-1).exitReason, "fullscreen-exit");
  assert.ok(!log.includes("exitFullscreen"), "already out of fullscreen");
});

test("tab hidden releases held input, unlocks, and leaves fullscreen", async () => {
  setup();
  await heldThenExit(() => {
    doc.hidden = true;
    fire(doc, "visibilitychange");
  });
  assert.equal(views.at(-1).exitReason, "hidden");
  assert.ok(log.includes("exitFullscreen"));
});

test("window blur releases held input and ends the lock", async () => {
  setup();
  await heldThenExit(() => fire(win, "blur"));
  assert.equal(views.at(-1).exitReason, "blur");
  assert.ok(log.includes("exitFullscreen"));
});

test("F1 and Hand back release held input", async () => {
  setup();
  await heldThenExit(() => keydown("F1"));
  setup();
  await heldThenExit(() => lock.exit("hand-back"));
  assert.equal(views.at(-1).exitReason, "hand-back");
});

test("exit when not locked does nothing", () => {
  setup();
  lock.exit("blur");
  fire(win, "blur");
  assert.deepEqual(views, []);
  assert.deepEqual(log, []);
});

test("a visibility change that leaves the tab visible does not end the lock", async () => {
  setup();
  await lockOn();
  fire(doc, "visibilitychange");
  assert.equal(lock.active, true);
});

test("missing Keyboard Lock API: still fullscreen, warns that shortcuts are not captured", async () => {
  setup({ keyboardApi: "missing" });
  await lockOn();
  assert.deepEqual(log, ["requestFullscreen"]);
  assert.deepEqual(views.at(-1), { locked: true, captured: false });
  assert.deepEqual(notices, ["unsupported"]);
  keydown("F1");
  assert.equal(lock.active, false);
});

test("rejecting Keyboard Lock API: same fallback, and exit does not need a lock", async () => {
  setup({ keyboardApi: "reject" });
  await lockOn();
  assert.deepEqual(notices, ["unsupported"]);
  assert.deepEqual(views.at(-1), { locked: true, captured: false });
});

test("fullscreen refused: no lock, notice shown, F1 can retry", async () => {
  setup({ fullscreen: "reject" });
  keydown("F1");
  await tick();
  assert.equal(lock.active, false);
  assert.deepEqual(notices, ["no-fullscreen"]);
  assert.deepEqual(views, []);
  keydown("F1");
  await tick();
  assert.equal(log.filter((l) => l === "requestFullscreen").length, 2);
});

test("exiting while entering undoes the late fullscreen", async () => {
  setup();
  keydown("F1");
  fire(win, "blur"); // before the awaits resolve
  await tick();
  assert.equal(lock.active, false);
  assert.ok(log.includes("exitFullscreen"));
  assert.deepEqual(notices, []);
});
