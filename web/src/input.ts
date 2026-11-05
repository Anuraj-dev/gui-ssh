// Captures human input on the screen canvas. Pointer down and key down take control (the daemon
// decides); hover and wheel are sent but only applied while this Viewer holds control.
// Holding Esc for HAND_BACK_HOLD_MS hands control back and never reaches the Target.
// While anything is held a keepalive runs, so the daemon can let go if this page goes silent.

import { LOCK_HOTKEY } from "./hotkey.js";
import { normalizedPoint } from "./frame.js";
import type { ClipboardBridge } from "./clipboard.js";
import type { InputMsg, KeepaliveMsg } from "./protocol.js";

/** Browser wheel pixels per notch (Chrome reports ±100 for one mouse-wheel step). */
const PIXELS_PER_DETENT = 100;
const LINE_PIXELS = 40;
const HAND_BACK_HOLD_MS = 1000;
/** Well inside the daemon's silence limit (crates/server/src/viewer/held.rs). */
const KEEPALIVE_MS = 150;

/** The parts of a KeyboardEvent the capture needs. */
export interface KeyLike {
  code: string;
  repeat: boolean;
  ctrlKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
  preventDefault(): void;
}

export interface InputCapture {
  /** True when the key event must keep its browser default (Ctrl+V, so `paste` fires). */
  keepsDefault(e: KeyLike, down: boolean): boolean;
  keyDown(e: KeyLike): void;
  keyUp(e: KeyLike): void;
  /** Sends a key press and tracks it as held. */
  press(code: string): void;
  /** Sends the release for every key and button held, and cancels a pending Esc hold. */
  releaseAll(): void;
}

/**
 * `isLocked` is true while the keyboard is locked to the Target: Esc is then an ordinary key,
 * because the Esc hold-to-hand-back gesture would eat the Target's Escape.
 */
export function captureInput(
  canvas: HTMLCanvasElement,
  send: (msg: InputMsg | KeepaliveMsg) => void,
  handBack: () => void,
  isLocked: () => boolean = () => false,
  clipboard?: Pick<ClipboardBridge, "keepsDefault" | "keyDown" | "keyUp" | "reset">,
): InputCapture {
  let id = 0;
  const next = () => ++id;
  const held = new Set<string>();
  const heldButtons = new Set<number>();
  let lastPoint = { x: 0, y: 0 };
  let keepalive: ReturnType<typeof setInterval> | undefined;
  const updateKeepalive = () => {
    const holding = held.size > 0 || heldButtons.size > 0;
    if (holding && keepalive === undefined) {
      keepalive = setInterval(() => send({ type: "keepalive" }), KEEPALIVE_MS);
    } else if (!holding && keepalive !== undefined) {
      clearInterval(keepalive);
      keepalive = undefined;
    }
  };
  let wheelX = 0;
  let wheelY = 0;
  // Esc is held back until release: a tap is forwarded as Esc, a long hold hands back instead.
  let escTimer: ReturnType<typeof setTimeout> | undefined;

  const point = (e: MouseEvent) => {
    lastPoint = normalizedPoint(canvas.getBoundingClientRect(), canvas.width, canvas.height, e.clientX, e.clientY);
    return lastPoint;
  };

  canvas.addEventListener("pointermove", (e) => {
    send({ type: "move", ...point(e), id: next() });
  });
  canvas.addEventListener("pointerdown", (e) => {
    canvas.focus();
    canvas.setPointerCapture(e.pointerId);
    heldButtons.add(e.button);
    updateKeepalive();
    send({ type: "button", button: e.button, down: true, ...point(e), id: next() });
    e.preventDefault();
  });
  const releaseButton = (e: PointerEvent) => {
    if (!heldButtons.delete(e.button)) return;
    updateKeepalive();
    send({ type: "button", button: e.button, down: false, ...point(e), id: next() });
  };
  canvas.addEventListener("pointerup", releaseButton);
  canvas.addEventListener("pointercancel", releaseButton);
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());

  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    const scale = e.deltaMode === WheelEvent.DOM_DELTA_LINE ? LINE_PIXELS : e.deltaMode === WheelEvent.DOM_DELTA_PAGE ? 800 : 1;
    wheelX += e.deltaX * scale;
    wheelY += e.deltaY * scale;
    const dx = Math.trunc(wheelX / PIXELS_PER_DETENT);
    const dy = Math.trunc(wheelY / PIXELS_PER_DETENT);
    if (dx === 0 && dy === 0) return;
    wheelX -= dx * PIXELS_PER_DETENT;
    wheelY -= dy * PIXELS_PER_DETENT;
    send({ type: "wheel", dx, dy, ...point(e), id: next() });
  }, { passive: false });

  // Physical key codes, so the Target's own layout decides the character. The Target repeats
  // held keys itself, so browser auto-repeat is ignored.
  const keepsDefault = (e: KeyLike, down: boolean) => clipboard?.keepsDefault(e, down) ?? false;
  /** Sends a key press (used by the clipboard when Ctrl+V gets no paste event). */
  const press = (code: string) => {
    held.add(code);
    updateKeepalive();
    send({ type: "key", code, down: true, id: next() });
  };
  const keyDown = (e: KeyLike) => {
    if (!keepsDefault(e, true)) e.preventDefault();
    // The lock hotkey belongs to the Viewer and never reaches the Target.
    if (e.code === LOCK_HOTKEY || e.repeat) return;
    // Copy and paste chords are the clipboard's: a paste is sent as text, not as keys.
    if (clipboard && !clipboard.keyDown(e)) return;
    if (e.code === "Escape" && !isLocked()) {
      escTimer = setTimeout(() => {
        escTimer = undefined;
        handBack();
      }, HAND_BACK_HOLD_MS);
      return;
    }
    press(e.code);
  };
  const keyUp = (e: KeyLike) => {
    if (!keepsDefault(e, false)) e.preventDefault();
    if (e.code === LOCK_HOTKEY) return;
    if (clipboard && !clipboard.keyUp(e)) return;
    if (e.code === "Escape" && !held.has(e.code)) {
      // Released before the hold completed: it was a tap, meant for the Target.
      if (escTimer !== undefined) {
        clearTimeout(escTimer);
        escTimer = undefined;
        send({ type: "key", code: "Escape", down: true, id: next() });
        send({ type: "key", code: "Escape", down: false, id: next() });
      }
      return;
    }
    held.delete(e.code);
    updateKeepalive();
    send({ type: "key", code: e.code, down: false, id: next() });
  };
  canvas.addEventListener("keydown", (e) => keyDown(e));
  canvas.addEventListener("keyup", (e) => keyUp(e));
  const releaseAll = () => {
    clipboard?.reset();
    clearTimeout(escTimer);
    escTimer = undefined;
    for (const code of held) send({ type: "key", code, down: false, id: next() });
    held.clear();
    for (const button of heldButtons) send({ type: "button", button, down: false, ...lastPoint, id: next() });
    heldButtons.clear();
    updateKeepalive();
  };
  // Input released while the page lacked focus would otherwise stay held on the Target.
  canvas.addEventListener("blur", releaseAll);
  return { keepsDefault, keyDown, keyUp, releaseAll, press };
}
