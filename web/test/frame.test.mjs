import assert from "node:assert/strict";
import { test } from "node:test";
import { normalizedPoint } from "../dist/frame.js";

test("unscaled canvas maps straight over its box", () => {
  assert.deepEqual(normalizedPoint({ left: 10, top: 20, width: 200, height: 100 }, 400, 200, 110, 70), { x: 0.5, y: 0.5 });
});

test("pillarboxed frame (wide box): bars left and right", () => {
  const box = { left: 0, top: 0, width: 1000, height: 450 }; // 16:9 frame -> 800 wide, bars of 100
  assert.deepEqual(normalizedPoint(box, 1600, 900, 500, 225), { x: 0.5, y: 0.5 });
  assert.deepEqual(normalizedPoint(box, 1600, 900, 100, 0), { x: 0, y: 0 });
  assert.deepEqual(normalizedPoint(box, 1600, 900, 900, 450), { x: 1, y: 1 });
  assert.ok(normalizedPoint(box, 1600, 900, 50, 0).x < 0, "bar is outside the frame");
});

test("letterboxed frame (tall box): bars above and below", () => {
  const box = { left: 0, top: 0, width: 800, height: 800 };
  const p = normalizedPoint(box, 1600, 800, 400, 400);
  assert.deepEqual(p, { x: 0.5, y: 0.5 });
  assert.equal(normalizedPoint(box, 1600, 800, 0, 200).y, 0);
  assert.equal(normalizedPoint(box, 1600, 800, 800, 600).y, 1);
});

test("a canvas with no frame yet falls back to its box", () => {
  assert.deepEqual(normalizedPoint({ left: 0, top: 0, width: 100, height: 50 }, 0, 0, 50, 25), { x: 0.5, y: 0.5 });
});
