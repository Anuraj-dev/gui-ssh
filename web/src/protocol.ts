// Viewer WebSocket messages; mirrors crates/server/src/viewer/protocol.rs.

/** Human input. Points are normalized (0..1) over the displayed frame. */
export type InputMsg =
  | { type: "move"; x: number; y: number; id: number }
  | { type: "button"; button: number; down: boolean; x: number; y: number; id: number }
  | { type: "wheel"; dx: number; dy: number; x: number; y: number; id: number }
  | { type: "key"; code: string; down: boolean; id: number };

/** Sent while keys or buttons are held, so the daemon can tell a held key from a dead link. */
export type KeepaliveMsg = { type: "keepalive" };

export type ClientMsg = InputMsg | KeepaliveMsg | { type: "hand_back" } | { type: "take_control" } | { type: "ack" };

/** Who is driving, from this Viewer's point of view. */
export type Holder = "agent" | "you" | "other_viewer";

export type ServerMsg =
  | { type: "control"; holder: Holder }
  | { type: "frame"; seq: number; width: number; height: number; after_input?: number };
