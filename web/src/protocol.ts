// Viewer WebSocket messages; mirrors crates/server/src/viewer/protocol.rs.

/** Human input. Points are normalized (0..1) over the displayed frame. */
export type InputMsg =
  | { type: "move"; x: number; y: number; id: number }
  | { type: "button"; button: number; down: boolean; x: number; y: number; id: number }
  | { type: "wheel"; dx: number; dy: number; x: number; y: number; id: number }
  | { type: "key"; code: string; down: boolean; id: number };

export type ClientMsg = InputMsg | { type: "hand_back" } | { type: "ack" };

export type ServerMsg =
  | { type: "control"; human: boolean }
  | { type: "frame"; seq: number; width: number; height: number; after_input?: number };
