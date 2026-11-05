// Agent action messages: validation, log text, and the log's size and age formatting.
import assert from "node:assert/strict";
import { test } from "node:test";
import { LOG_LIMIT, entryText, hasMarker, isObservation, markerText, parseAgentAction, pushNewest, relativeTime } from "../dist/action.js";

const click = { kind: "left_click", outcome: "done", points: [[0.25, 0.5]], label: "left click", at_ms: 1 };

test("a well-formed action message parses", () => {
  assert.deepEqual(parseAgentAction({ type: "action", ...click }), click);
});

test("an accessibility action parses, gets a marker, and logs its label", () => {
  const press = { kind: "ui_act", outcome: "done", points: [[0.5, 0.5]], label: 'Press "Seven"', at_ms: 1 };
  assert.deepEqual(parseAgentAction(press), press);
  assert.equal(hasMarker(press), true);
  assert.equal(entryText(press), 'Press "Seven"');
});

test("malformed action messages are rejected", () => {
  assert.equal(parseAgentAction(null), undefined);
  assert.equal(parseAgentAction({ ...click, kind: "teleport" }), undefined);
  assert.equal(parseAgentAction({ ...click, outcome: "maybe" }), undefined);
  assert.equal(parseAgentAction({ ...click, points: [[1.5, 0]] }), undefined);
  assert.equal(parseAgentAction({ ...click, points: [[0.1]] }), undefined);
  assert.equal(parseAgentAction({ ...click, points: "x" }), undefined);
  assert.equal(parseAgentAction({ ...click, label: 3 }), undefined);
});

test("observations and failed actions get no marker; refused ones do", () => {
  const shot = parseAgentAction({ kind: "screenshot", outcome: "done", points: [], label: "screenshot", at_ms: 1 });
  assert.equal(isObservation(shot), true);
  assert.equal(hasMarker(shot), false);
  assert.equal(hasMarker({ ...click, outcome: "failed" }), false);
  assert.equal(hasMarker({ ...click, outcome: "refused" }), true);
  assert.equal(hasMarker({ ...click, kind: "key", points: [] }), false);
});

test("log text names typed text and keys, and marks refusals", () => {
  assert.equal(entryText(click), "Left click");
  assert.equal(entryText({ ...click, kind: "type", points: [], label: "hello" }), "Type “hello”");
  assert.equal(entryText({ ...click, kind: "type", points: [], label: `${"a".repeat(40)}…(43 chars)` }), `Type “${"a".repeat(40)}…(43 chars)”`);
  assert.equal(entryText({ ...click, kind: "key", points: [], label: "ctrl+s" }), "Key ctrl+s");
  assert.equal(markerText({ ...click, outcome: "refused" }), "Refused: left click");
  assert.equal(markerText(click), "left click");
});

test("relative time reads naturally and never goes negative", () => {
  assert.equal(relativeTime(-500), "just now");
  assert.equal(relativeTime(400), "just now");
  assert.equal(relativeTime(3200), "3 s ago");
  assert.equal(relativeTime(59_999), "59 s ago");
  assert.equal(relativeTime(60_000), "1 min ago");
  assert.equal(relativeTime(3_600_000), "1 h ago");
});

test("the log keeps the newest 50, newest first", () => {
  let entries = [];
  for (let i = 0; i < 60; i++) entries = pushNewest(entries, i);
  assert.equal(entries.length, LOG_LIMIT);
  assert.equal(entries[0], 59);
  assert.equal(entries.at(-1), 10);
});
