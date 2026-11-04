// Esc handling in the Viewer's input capture: a tap reaches the Target, a long hold hands back
// and never reaches it. Runs against the built module (`npm test` builds first).
import assert from "node:assert/strict";
import { beforeEach, afterEach, mock, test } from "node:test";
import { captureInput } from "../dist/input.js";

let canvas, sent, handBacks;

function key(type, code, repeat = false) {
  canvas.dispatchEvent(Object.assign(new Event(type), { code, repeat }));
}

beforeEach(() => {
  mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  canvas = Object.assign(new EventTarget(), {
    focus() {},
    setPointerCapture() {},
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 100 }),
  });
  sent = [];
  handBacks = 0;
  captureInput(canvas, (msg) => sent.push(msg), () => handBacks++);
});
afterEach(() => mock.timers.reset());

test("holding Esc for 1 s hands back and sends nothing to the Target", () => {
  key("keydown", "Escape");
  mock.timers.tick(999);
  assert.equal(handBacks, 0);
  mock.timers.tick(1);
  assert.equal(handBacks, 1);
  key("keyup", "Escape");
  assert.deepEqual(sent, []);
});

test("tapping Esc forwards a press and release and does not hand back", () => {
  key("keydown", "Escape");
  mock.timers.tick(200);
  key("keyup", "Escape");
  assert.deepEqual(sent.map((m) => [m.code, m.down]), [["Escape", true], ["Escape", false]]);
  mock.timers.tick(5000);
  assert.equal(handBacks, 0);
});

test("browser auto-repeat does not restart the Esc hold", () => {
  key("keydown", "Escape");
  mock.timers.tick(600);
  key("keydown", "Escape", true);
  mock.timers.tick(400);
  assert.equal(handBacks, 1);
});

test("losing focus cancels an Esc hold without sending anything", () => {
  key("keydown", "Escape");
  canvas.dispatchEvent(new Event("blur"));
  mock.timers.tick(5000);
  assert.equal(handBacks, 0);
  key("keyup", "Escape");
  assert.deepEqual(sent, []);
});

test("other keys are forwarded immediately", () => {
  key("keydown", "KeyA");
  key("keyup", "KeyA");
  assert.deepEqual(sent.map((m) => [m.code, m.down]), [["KeyA", true], ["KeyA", false]]);
  assert.equal(handBacks, 0);
});

function keepalives() {
  return sent.filter((m) => m.type === "keepalive").length;
}

function pointer(type, button = 0) {
  canvas.dispatchEvent(Object.assign(new Event(type), { button, pointerId: 1, clientX: 5, clientY: 5 }));
}

test("a keepalive runs only while a key is held", () => {
  key("keydown", "KeyA");
  mock.timers.tick(450);
  assert.equal(keepalives(), 3);
  key("keyup", "KeyA");
  mock.timers.tick(1000);
  assert.equal(keepalives(), 3);
});

test("a keepalive runs while a button is held, and pointercancel releases the button", () => {
  pointer("pointerdown");
  mock.timers.tick(150);
  assert.equal(keepalives(), 1);
  pointer("pointercancel");
  assert.deepEqual(sent.filter((m) => m.type === "button").map((m) => m.down), [true, false]);
  mock.timers.tick(1000);
  assert.equal(keepalives(), 1);
});

test("losing focus releases held keys and buttons and stops the keepalive", () => {
  key("keydown", "ShiftLeft");
  pointer("pointerdown");
  canvas.dispatchEvent(new Event("blur"));
  assert.deepEqual(sent.map((m) => [m.code ?? m.button, m.down]), [["ShiftLeft", true], [0, true], ["ShiftLeft", false], [0, false]]);
  mock.timers.tick(1000);
  assert.equal(keepalives(), 0);
});
