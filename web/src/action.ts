// Pure helpers for Agent actions: validating what the daemon sent, and the text the log shows.

import type { ActionKind, ActionOutcome, AgentAction } from "./protocol.js";

/** The log keeps this many entries, newest first. */
export const LOG_LIMIT = 50;

const KINDS: readonly ActionKind[] = [
  "mouse_move", "left_click", "right_click", "double_click", "drag",
  "type", "key", "scroll", "screenshot", "zoom", "clipboard_read", "clipboard_write", "ui_act",
];
const OUTCOMES: readonly ActionOutcome[] = ["done", "refused", "failed"];
/** Looking, not acting: logged without a marker. */
const OBSERVATIONS: readonly ActionKind[] = ["screenshot", "zoom", "clipboard_read"];

function isFraction(v: unknown): v is number {
  return typeof v === "number" && v >= 0 && v <= 1;
}

/** Returns the action, or undefined when `msg` is not a well-formed `action` message. */
export function parseAgentAction(msg: unknown): AgentAction | undefined {
  if (typeof msg !== "object" || msg === null) return undefined;
  const m = msg as Record<string, unknown>;
  if (!KINDS.includes(m.kind as ActionKind) || !OUTCOMES.includes(m.outcome as ActionOutcome)) return undefined;
  if (typeof m.label !== "string" || typeof m.at_ms !== "number") return undefined;
  if (!Array.isArray(m.points)) return undefined;
  const points: [number, number][] = [];
  for (const p of m.points) {
    if (!Array.isArray(p) || p.length !== 2 || !isFraction(p[0]) || !isFraction(p[1])) return undefined;
    points.push([p[0], p[1]]);
  }
  return { kind: m.kind as ActionKind, outcome: m.outcome as ActionOutcome, points, label: m.label, at_ms: m.at_ms };
}

export function isObservation(action: AgentAction): boolean {
  return OBSERVATIONS.includes(action.kind);
}

/** Whether the overlay draws something for this action: it has a place on screen and was attempted. */
export function hasMarker(action: AgentAction): boolean {
  return action.outcome !== "failed" && action.points.length > 0;
}

/** The log line for an action, without the outcome (shown separately). */
export function entryText(action: AgentAction): string {
  switch (action.kind) {
    case "type": return `Type “${action.label}”`;
    case "key": return `Key ${action.label}`;
    default: return action.label.charAt(0).toUpperCase() + action.label.slice(1);
  }
}

/** The floating label by the marker. */
export function markerText(action: AgentAction): string {
  return action.outcome === "refused" ? `Refused: ${action.label}` : action.label;
}

/** "just now", "3 s ago", "2 min ago", "1 h ago". */
export function relativeTime(ageMs: number): string {
  const s = Math.max(0, Math.floor(ageMs / 1000));
  if (s < 1) return "just now";
  if (s < 60) return `${s} s ago`;
  const min = Math.floor(s / 60);
  if (min < 60) return `${min} min ago`;
  return `${Math.floor(min / 60)} h ago`;
}

/** `entries` newest first with `entry` added on top, cut to `limit`. */
export function pushNewest<T>(entries: readonly T[], entry: T, limit = LOG_LIMIT): T[] {
  return [entry, ...entries].slice(0, limit);
}
