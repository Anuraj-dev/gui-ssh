// Mapping frame fractions onto the (possibly letterboxed) video element.
import assert from "node:assert/strict";
import { test } from "node:test";
import { contentBox, labelFlip, relativeRect, toPixels } from "../dist/layout.js";

const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);

test("a box with the frame's aspect is filled completely", () => {
  assert.deepEqual(contentBox({ width: 960, height: 540 }, { width: 1920, height: 1080 }), { left: 0, top: 0, width: 960, height: 540 });
});

test("a wider box letterboxes left and right", () => {
  const r = contentBox({ width: 1000, height: 500 }, { width: 1920, height: 1080 });
  near(r.height, 500);
  near(r.width, 500 * (1920 / 1080));
  near(r.left, (1000 - r.width) / 2);
  near(r.top, 0);
});

test("a taller box letterboxes top and bottom", () => {
  const r = contentBox({ width: 800, height: 800 }, { width: 1920, height: 1080 });
  near(r.width, 800);
  near(r.height, 450);
  near(r.top, 175);
});

test("without a usable frame size the whole box is the content", () => {
  assert.deepEqual(contentBox({ width: 300, height: 200 }), { left: 0, top: 0, width: 300, height: 200 });
  assert.deepEqual(contentBox({ width: 300, height: 200 }, { width: 0, height: 0 }), { left: 0, top: 0, width: 300, height: 200 });
});

test("fractions land inside the letterboxed content", () => {
  const content = contentBox({ width: 800, height: 800 }, { width: 1920, height: 1080 });
  assert.deepEqual(toPixels([0, 0], content), { x: 0, y: 175 });
  assert.deepEqual(toPixels([1, 1], content), { x: 800, y: 625 });
  assert.deepEqual(toPixels([0.5, 0.5], content), { x: 400, y: 400 });
});

test("a rect is made relative to its container", () => {
  const r = relativeRect({ left: 120, top: 80, width: 640, height: 360 }, { left: 20, top: 50, width: 900, height: 500 });
  assert.deepEqual(r, { left: 100, top: 30, width: 640, height: 360 });
});

test("labels flip away from the right and bottom edges", () => {
  const content = { left: 0, top: 0, width: 800, height: 600 };
  assert.deepEqual(labelFlip({ x: 100, y: 100 }, content), { x: false, y: false });
  assert.deepEqual(labelFlip({ x: 700, y: 590 }, content), { x: true, y: true });
});
