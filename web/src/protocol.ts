// Viewer WebSocket messages; mirrors crates/server/src/viewer/protocol.rs.

/** Human input. Points are normalized (0..1) over the displayed frame. */
export type InputMsg =
  | { type: "move"; x: number; y: number; id: number }
  | { type: "button"; button: number; down: boolean; x: number; y: number; id: number }
  | { type: "wheel"; dx: number; dy: number; x: number; y: number; id: number }
  | { type: "key"; code: string; down: boolean; id: number };

/** Sent while keys or buttons are held, so the daemon can tell a held key from a dead link. */
export type KeepaliveMsg = { type: "keepalive" };

/** Text clipboard. A paste carries the local clipboard; a pull asks for the Target's selection. */
export type ClipboardMsg = { type: "clipboard_paste"; text: string } | { type: "clipboard_pull"; after_copy: boolean };

export type ClientMsg = InputMsg | KeepaliveMsg | ClipboardMsg | { type: "hand_back" } | { type: "take_control" } | { type: "ack"; seq: number };

/** Who is driving, from this Viewer's point of view. */
export type Holder = "agent" | "you" | "other_viewer";

export type ActionKind =
  | "mouse_move"
  | "left_click"
  | "right_click"
  | "double_click"
  | "drag"
  | "type"
  | "key"
  | "scroll"
  | "screenshot"
  | "zoom"
  | "clipboard_read"
  | "clipboard_write"
  | "ui_act";

/** `refused`: the human has control, so the input was not sent. `failed`: any other error. */
export type ActionOutcome = "done" | "refused" | "failed";

/** One Agent action. `points` are fractions (0..1) of the whole frame; none for keys and observations. */
export interface AgentAction {
  kind: ActionKind;
  outcome: ActionOutcome;
  points: [number, number][];
  label: string;
  /** Daemon wall clock (ms since epoch); may disagree with this browser's clock, so ages use arrival time. */
  at_ms: number;
}

/** Header of a frame; one binary JPEG message follows it. */
export interface FrameHeader {
  type: "frame";
  seq: number;
  /** The Target's frame size; pointer positions are normalized over it. */
  width: number;
  height: number;
  /** JPEG quality (1-100) and percent scale the daemon picked for this link. The bitmap is
   *  `scale` % of width x height and is stretched to the full frame when drawn. */
  quality: number;
  scale: number;
  after_input?: number;
}

export type ServerMsg =
  | { type: "hello"; watch_only: boolean }
  | { type: "control"; holder: Holder }
  | ({ type: "action" } & AgentAction)
  | { type: "clipboard"; text: string; seq: number }
  | { type: "clipboard_error"; message: string }
  | FrameHeader;
