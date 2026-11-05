// The header's input-to-visible readout must not count an input that changed nothing on screen.
import assert from "node:assert/strict";
import { afterEach, mock, test } from "node:test";
import { Stats } from "../dist/stats.js";

function at(ms) {
  mock.method(performance, "now", () => ms);
}
afterEach(() => mock.restoreAll());

test("a frame soon after an input counts as its latency", () => {
  const stats = new Stats();
  at(1000);
  stats.inputSent(1);
  at(1040);
  stats.frameDrawn(1);
  assert.deepEqual(stats.latencies, [40]);
});

test("an input answered only by a much later screen change is left out", () => {
  const stats = new Stats();
  at(1000);
  stats.inputSent(1);
  at(46000);
  stats.frameDrawn(1);
  assert.deepEqual(stats.latencies, []);
  assert.equal(stats.medianLatency(), undefined);
});

test("the summary names the quality step the daemon chose", () => {
  const stats = new Stats();
  at(1000);
  stats.frameDrawn(undefined, { quality: 50, scale: 75 });
  assert.match(stats.summary(), /· q50 · 75 %$/);
  stats.frameDrawn(undefined);
  assert.doesNotMatch(stats.summary(), /q\d+/);
});
