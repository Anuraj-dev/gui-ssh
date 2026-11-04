// Captures human input on the screen canvas. Pointer down and key down take control (the daemon
// decides); hover and wheel are sent but only applied while the human already has control.
// Holding Esc for HAND_BACK_HOLD_MS hands control back and never reaches the Target.

import type { InputMsg } from "./protocol.js";

/** Browser wheel pixels per notch (Chrome reports ±100 for one mouse-wheel step). */
const PIXELS_PER_DETENT = 100;
const LINE_PIXELS = 40;
const HAND_BACK_HOLD_MS = 1000;

export function captureInput(
  canvas: HTMLCanvasElement,
  send: (msg: InputMsg) => void,
  handBack: () => void,
): void {
  let id = 0;
  const next = () => ++id;
  const held = new Set<string>();
  let wheelX = 0;
  let wheelY = 0;
  // Esc is held back until release: a tap is forwarded as Esc, a long hold hands back instead.
  let escTimer: ReturnType<typeof setTimeout> | undefined;

  const point = (e: MouseEvent) => {
    const r = canvas.getBoundingClientRect();
    return { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height };
  };

  canvas.addEventListener("pointermove", (e) => {
    send({ type: "move", ...point(e), id: next() });
  });
  canvas.addEventListener("pointerdown", (e) => {
    canvas.focus();
    canvas.setPointerCapture(e.pointerId);
    send({ type: "button", button: e.button, down: true, ...point(e), id: next() });
    e.preventDefault();
  });
  canvas.addEventListener("pointerup", (e) => {
    send({ type: "button", button: e.button, down: false, ...point(e), id: next() });
  });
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
  canvas.addEventListener("keydown", (e) => {
    e.preventDefault();
    if (e.repeat) return;
    if (e.code === "Escape") {
      escTimer = setTimeout(() => {
        escTimer = undefined;
        handBack();
      }, HAND_BACK_HOLD_MS);
      return;
    }
    held.add(e.code);
    send({ type: "key", code: e.code, down: true, id: next() });
  });
  canvas.addEventListener("keyup", (e) => {
    e.preventDefault();
    if (e.code === "Escape") {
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
    send({ type: "key", code: e.code, down: false, id: next() });
  });
  // Keys released while the page lacked focus would otherwise stay held on the Target.
  canvas.addEventListener("blur", () => {
    clearTimeout(escTimer);
    escTimer = undefined;
    for (const code of held) send({ type: "key", code, down: false, id: next() });
    held.clear();
  });
}
