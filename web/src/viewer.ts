// The Viewer: draws the Target's live frames and forwards human input over one WebSocket.

import { captureInput } from "./input.js";
import type { ClientMsg, Holder, ServerMsg } from "./protocol.js";
import { Stats } from "./stats.js";

const canvas = document.querySelector<HTMLCanvasElement>("#screen")!;
const ctx = canvas.getContext("2d")!;
const driver = document.querySelector<HTMLElement>("#driver")!;
const takeover = document.querySelector<HTMLElement>("#takeover")!;
const takeoverTitle = document.querySelector<HTMLElement>("#takeover-title")!;
const handBackButton = document.querySelector<HTMLButtonElement>("#hand-back")!;
const statsEl = document.querySelector<HTMLElement>("#stats")!;

const stats = new Stats();
(window as unknown as { guiSsh: { stats: Stats } }).guiSsh = { stats };

let socket: WebSocket | undefined;

function send(msg: ClientMsg): void {
  if (socket?.readyState !== WebSocket.OPEN) return;
  socket.send(JSON.stringify(msg));
  if ("id" in msg) stats.inputSent(msg.id);
}

const DRIVER_TEXT: Record<Holder, string> = {
  agent: "Agent is driving",
  you: "You have control",
  other_viewer: "Another Viewer has control",
};

function showControl(holder: Holder | undefined): void {
  const text = holder === undefined ? "Disconnected, retrying…" : DRIVER_TEXT[holder];
  driver.dataset.offline = String(holder === undefined);
  driver.dataset.holder = holder ?? "";
  driver.textContent = text;
  // Control stays with the human when its holder closes, so every Viewer can release it.
  takeover.hidden = holder !== "you" && holder !== "other_viewer";
  takeoverTitle.textContent = `${text}.`;
  document.body.dataset.holder = holder ?? "";
  // Visible in the tab strip even when the Viewer tab is in the background.
  document.title = `${holder === undefined ? "Disconnected" : text} · gui-ssh`;
}

function handBack(): void {
  send({ type: "hand_back" });
  canvas.blur();
}

function connect(): void {
  const ws = new WebSocket(`ws://${location.host}/ws`);
  ws.binaryType = "blob";
  socket = ws;
  // Each frame header is followed by exactly one binary JPEG message.
  let header: Extract<ServerMsg, { type: "frame" }> | undefined;

  ws.onmessage = async (event) => {
    if (typeof event.data === "string") {
      const msg = JSON.parse(event.data) as ServerMsg;
      if (msg.type === "control") showControl(msg.holder);
      else header = msg;
      return;
    }
    const frame = header;
    header = undefined;
    const bitmap = await createImageBitmap(event.data as Blob);
    if (canvas.width !== bitmap.width || canvas.height !== bitmap.height) {
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
    }
    ctx.drawImage(bitmap, 0, 0);
    bitmap.close();
    stats.frameDrawn(frame?.after_input);
    ws.send(JSON.stringify({ type: "ack" } satisfies ClientMsg));
  };
  ws.onclose = () => {
    showControl(undefined);
    setTimeout(connect, 1000);
  };
}

handBackButton.addEventListener("click", handBack);
captureInput(canvas, send, handBack);
setInterval(() => (statsEl.textContent = stats.summary()), 500);
connect();
