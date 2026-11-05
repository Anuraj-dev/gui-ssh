// What the daemon says about this Viewer's session, and how the Viewer words it.

import type { Holder } from "./protocol.js";

/** Returns the session, or undefined when `msg` is not a well-formed `hello` message. */
export function parseHello(msg: unknown): { watchOnly: boolean } | undefined {
  if (typeof msg !== "object" || msg === null) return undefined;
  const m = msg as Record<string, unknown>;
  if (m.type !== "hello" || typeof m.watch_only !== "boolean") return undefined;
  return { watchOnly: m.watch_only };
}

export const WATCH_LABEL = "Watching (view only)";

const DRIVER_TEXT: Record<Holder, string> = {
  agent: "Agent is driving",
  you: "You have control",
  other_viewer: "Another Viewer has control",
};

/** A watcher never holds control, so a human holder is "someone", not "you". */
const WATCH_DRIVER_TEXT: Record<Holder, string> = {
  agent: "Agent is driving",
  you: "Someone has control",
  other_viewer: "Someone has control",
};

/** The status line for the driver; `holder` is undefined while disconnected. */
export function driverText(holder: Holder | undefined, watchOnly: boolean): string {
  if (holder === undefined) return "Disconnected, retrying…";
  return watchOnly ? `${WATCH_LABEL} · ${WATCH_DRIVER_TEXT[holder]}` : DRIVER_TEXT[holder];
}
