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
  mock.timers.enable({ apis: ["setTimeout"] });
  canvas = new EventTarget();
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
