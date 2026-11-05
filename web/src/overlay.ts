// Draws the Agent's actions over the video: ripples for clicks, an arrow for a drag, a pointer for
// moves and scrolls, each with a short label, gone after about a second. The layer never takes
// pointer events (CSS), so a click still reaches the canvas and takes control.

import { hasMarker, markerText } from "./action.js";
import { contentBox, labelFlip, relativeRect, toPixels, type Rect } from "./layout.js";
import type { AgentAction } from "./protocol.js";

// A little longer than the CSS animation, so nothing is cut off.
const LIFETIME_MS = 1100;
const MAX_MARKS = 30;
const POINTER_SVG =
  '<svg viewBox="0 0 16 18" width="16" height="18" aria-hidden="true"><path d="M1.5 1.5v13l3.4-3.1 2.4 5 2.2-1-2.4-4.9h4.6z"/></svg>';

export class Overlay {
  constructor(
    private readonly layer: HTMLElement,
    private readonly canvas: HTMLCanvasElement,
  ) {
    // The canvas is letterboxed by CSS and resizes with the window and the frame size: keep the
    // layer exactly on top of it.
    const sync = () => this.sync();
    new ResizeObserver(sync).observe(canvas);
    new ResizeObserver(sync).observe(layer.parentElement ?? canvas);
    sync();
  }

  show(action: AgentAction): void {
    if (!hasMarker(action) || !action.points[0]) return;
    const content = this.content();
    const start = toPixels(action.points[0], content);
    const end = action.points[1] ? toPixels(action.points[1], content) : undefined;
    const mark = document.createElement("div");
    mark.className = `mark mark-${action.kind}`;
    if (action.outcome === "refused") mark.classList.add("refused");

    const labelAt = end && action.kind === "drag" ? end : start;
    const flip = labelFlip(labelAt, content);
    const tag = document.createElement("span");
    tag.className = "tag";
    tag.textContent = markerText(action);

    if (action.kind === "drag" && end) {
      // The label sits at the end of the drag, relative to the start the mark is placed at.
      const anchor = el("anchor");
      place(anchor, { x: end.x - start.x, y: end.y - start.y });
      anchor.append(tag);
      mark.append(drawDrag(start, end), anchor);
      place(mark, start);
    } else {
      mark.append(...glyphs(action), tag);
      place(mark, start);
    }
    mark.classList.toggle("flip-x", flip.x);
    mark.classList.toggle("flip-y", flip.y);
    this.layer.append(mark);
    while (this.layer.childElementCount > MAX_MARKS) this.layer.firstElementChild?.remove();
    setTimeout(() => mark.remove(), LIFETIME_MS);
  }

  /** The area of the layer the frame occupies. */
  private content(): Rect {
    return contentBox({ width: this.layer.clientWidth, height: this.layer.clientHeight }, this.frameSize());
  }

  private frameSize() {
    return this.canvas.width > 0 ? { width: this.canvas.width, height: this.canvas.height } : undefined;
  }

  private sync(): void {
    const parent = this.layer.parentElement;
    if (!parent) return;
    const r = relativeRect(this.canvas.getBoundingClientRect(), parent.getBoundingClientRect());
    Object.assign(this.layer.style, {
      left: `${r.left}px`,
      top: `${r.top}px`,
      width: `${r.width}px`,
      height: `${r.height}px`,
    });
  }
}

function place(el: HTMLElement, at: { x: number; y: number }): void {
  el.style.left = `${at.x}px`;
  el.style.top = `${at.y}px`;
}

function el(className: string): HTMLElement {
  const e = document.createElement("i");
  e.className = className;
  return e;
}

/** The shapes drawn at a single point. */
function glyphs(action: AgentAction): HTMLElement[] {
  switch (action.kind) {
    case "left_click":
    case "right_click":
      return [el("ring"), el("dot")];
    case "double_click":
      return [el("ring"), el("ring second"), el("dot")];
    default: {
      const pointer = el("pointer");
      pointer.innerHTML = POINTER_SVG;
      return [pointer];
    }
  }
}

/** A line from `start` to `end` with a head at `end`, positioned relative to `start`. */
function drawDrag(start: { x: number; y: number }, end: { x: number; y: number }): HTMLElement {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  const angle = `${Math.atan2(dy, dx)}rad`;
  const wrap = el("drag");
  const line = el("line");
  line.style.width = `${Math.hypot(dx, dy)}px`;
  line.style.transform = `rotate(${angle})`;
  const head = el("head");
  head.style.transform = `translate(${dx}px, ${dy}px) rotate(${angle})`;
  const from = el("origin");
  wrap.append(line, head, from);
  return wrap;
}
