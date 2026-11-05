// The Viewer: draws the Target's live frames and forwards human input over one WebSocket.

import { NOT_AUTHORIZED, isRejected, loadToken, wsUrl } from "./auth.js";
import { ClipboardBridge } from "./clipboard.js";
import { bindClipboardUi } from "./clipboardui.js";
import { captureInput } from "./input.js";
import { KeyboardLock } from "./lock.js";
import { bindLockUi } from "./lockui.js";
import { ActionLog } from "./actionlog.js";
import { parseAgentAction } from "./action.js";
import { Overlay } from "./overlay.js";
import { WATCH_LABEL, driverText, parseHello } from "./session.js";
import { FrameDrawer } from "./frames.js";
import type { ClientMsg, FrameHeader, Holder, ServerMsg } from "./protocol.js";
import { Stats } from "./stats.js";

const canvas = document.querySelector<HTMLCanvasElement>("#screen")!;
const ctx = canvas.getContext("2d")!;
const driver = document.querySelector<HTMLElement>("#driver")!;
const takeover = document.querySelector<HTMLElement>("#takeover")!;
const takeoverTitle = document.querySelector<HTMLElement>("#takeover-title")!;
const handBackButton = document.querySelector<HTMLButtonElement>("#hand-back")!;
const lockButton = document.querySelector<HTMLButtonElement>("#lock-toggle")!;
const watchBadge = document.querySelector<HTMLElement>("#watch-badge")!;
const lockPill = document.querySelector<HTMLElement>("#lock-pill")!;
const statsEl = document.querySelector<HTMLElement>("#stats")!;
const clipUi = bindClipboardUi(
  document.querySelector<HTMLElement>("#clip-pull")!,
  document.querySelector<HTMLElement>("#clip-notice")!,
  document.querySelector<HTMLElement>("#clip-copy")!,
);
const authError = document.querySelector<HTMLElement>("#auth-error")!;
const overlay = new Overlay(document.querySelector<HTMLElement>("#overlay")!, canvas);
const actionLog = new ActionLog(
  document.querySelector<HTMLElement>("#action-log")!,
  document.querySelector<HTMLButtonElement>("#log-toggle")!,
  document.querySelector<HTMLOListElement>("#log-list")!,
  document.querySelector<HTMLElement>("#log-count")!,
);

const stats = new Stats();
(window as unknown as { guiSsh: { stats: Stats } }).guiSsh = { stats };

let socket: WebSocket | undefined;
/** Set by the daemon's `hello`: this session can see the Target but never act on it. */
let watchOnly = false;
let holderNow: Holder | undefined;
const token = loadToken({ location, storage: sessionStorage, history });

function send(msg: ClientMsg): void {
  // The daemon ignores a watcher's input anyway; not sending it keeps the intent plain.
  if (watchOnly) return;
  if (socket?.readyState !== WebSocket.OPEN) return;
  socket.send(JSON.stringify(msg));
  if ("id" in msg) stats.inputSent(msg.id);
}

function showControl(holder: Holder | undefined): void {
  holderNow = holder;
  const text = driverText(holder, watchOnly);
  driver.dataset.offline = String(holder === undefined);
  driver.dataset.holder = holder ?? "";
  driver.textContent = text;
  // Control stays with the human when its holder closes, so every Viewer can release it.
  takeover.hidden = watchOnly || (holder !== "you" && holder !== "other_viewer");
  takeoverTitle.textContent = `${text}.`;
  document.body.dataset.holder = holder ?? "";
  // Visible in the tab strip even when the Viewer tab is in the background.
  document.title = `${holder === undefined ? "Disconnected" : text} · gui-ssh`;
}

/** Enters (or confirms) the view-only state: no input capture, no takeover or lock controls. */
function setWatchOnly(value: boolean): void {
  watchOnly = value;
  document.body.dataset.watch = String(value);
  watchBadge.hidden = !value;
  if (value) {
    // Not focusable, so keys cannot be captured by tabbing onto it.
    canvas.removeAttribute("tabindex");
    canvas.blur();
    canvas.setAttribute("aria-label", `${WATCH_LABEL}. This session can see the Target but cannot control it.`);
  }
  showControl(holderNow);
}

function showAgentAction(msg: unknown): void {
  const action = parseAgentAction(msg);
  if (!action) return;
  overlay.show(action);
  actionLog.add(action);
}

function handBack(): void {
  // Release held keys while this Viewer still holds control, then give it up.
  lock.exit("hand-back");
  send({ type: "hand_back" });
  canvas.blur();
}

function notAuthorized(): void {
  authError.textContent = NOT_AUTHORIZED;
  authError.hidden = false;
  driver.textContent = "Not authorized";
  document.title = "Not authorized · gui-ssh";
}

function connect(): void {
  if (token === undefined) return notAuthorized();
  const url = wsUrl(location.host, token);
  const ws = new WebSocket(url);
  ws.binaryType = "blob";
  socket = ws;
  // Each frame header is followed by exactly one binary JPEG message; several frames may be in flight.
  let header: FrameHeader | undefined;
  const drawer = new FrameDrawer<ImageBitmap>({
    decode: (blob) => createImageBitmap(blob),
    draw: (bitmap, frame) => {
      // The canvas stays at the Target's frame size and a scaled-down bitmap is stretched over it,
      // so pointer, keyboard-lock and overlay mapping never see the step.
      const width = frame?.width ?? bitmap.width;
      const height = frame?.height ?? bitmap.height;
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      bitmap.close();
      stats.frameDrawn(frame?.after_input, frame && { quality: frame.quality, scale: frame.scale });
    },
    ack: (seq) => {
      if (seq !== undefined && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: "ack", seq } satisfies ClientMsg));
    },
  });

  ws.onmessage = (event) => {
    if (typeof event.data === "string") {
      const msg = JSON.parse(event.data) as ServerMsg;
      if (msg.type === "hello") setWatchOnly(parseHello(msg)?.watchOnly ?? false);
      else if (msg.type === "control") showControl(msg.holder);
      else if (msg.type === "action") showAgentAction(msg);
      else if (msg.type === "clipboard") void clipboard.fromTarget(msg.text);
      else if (msg.type === "clipboard_error") clipboard.failed(msg.message);
      else header = msg;
      return;
    }
    const frame = header;
    header = undefined;
    drawer.push(event.data as Blob, frame);
  };
  let opened = false;
  ws.onopen = () => (opened = true);
  ws.onclose = async () => {
    showControl(undefined);
    // A socket that never opened may have been refused for its token: retrying would not help.
    if (!opened && (await isRejected(url))) return notAuthorized();
    setTimeout(connect, 1000);
  };
}

handBackButton.addEventListener("click", handBack);
const clipboard = new ClipboardBridge({
  send,
  writeText: (text) => navigator.clipboard.writeText(text),
  press: (code) => input.press(code),
  onNotice: (notice) => clipUi.onNotice(notice),
});
clipUi.bind(clipboard);
const input = captureInput(canvas, send, handBack, () => lock.active, clipboard);
const lockUi = bindLockUi(lockButton, lockPill);
const lock = new KeyboardLock({
  doc: document,
  win: window,
  root: document.documentElement,
  keyboard: (navigator as Navigator & { keyboard?: { lock?(): Promise<void>; unlock?(): void } }).keyboard,
  keys: input,
  takeControl: () => send({ type: "take_control" }),
  canLock: () => !watchOnly,
  ...lockUi,
});
lockButton.addEventListener("click", () => lock.toggle());
// Ctrl+V reaches the page as a paste event only; it is the one place a page may read the clipboard.
// Only while typing into the Target: elsewhere on the page a paste means nothing to it.
document.addEventListener("paste", (e) => {
  if (!lock.active && document.activeElement !== canvas) return;
  e.preventDefault();
  clipboard.paste(e.clipboardData?.getData("text/plain") ?? "");
});
setInterval(() => (statsEl.textContent = stats.summary()), 500);
connect();
