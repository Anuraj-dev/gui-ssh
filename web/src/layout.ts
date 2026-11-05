// Geometry for drawing over the video: where a frame fraction lands on screen.

export interface Size {
  width: number;
  height: number;
}

export interface Rect extends Size {
  left: number;
  top: number;
}

/** Where a frame of `frame` size is drawn inside `box` (object-fit: contain, centred). The whole box without a frame size. */
export function contentBox(box: Size, frame?: Size): Rect {
  if (!frame || frame.width <= 0 || frame.height <= 0 || box.width <= 0 || box.height <= 0) {
    return { left: 0, top: 0, width: box.width, height: box.height };
  }
  const scale = Math.min(box.width / frame.width, box.height / frame.height);
  const width = frame.width * scale;
  const height = frame.height * scale;
  return { left: (box.width - width) / 2, top: (box.height - height) / 2, width, height };
}

/** A frame fraction (0..1) as pixels in the box that `content` is relative to. */
export function toPixels(point: readonly [number, number], content: Rect): { x: number; y: number } {
  return { x: content.left + point[0] * content.width, y: content.top + point[1] * content.height };
}

/** `inner` positioned relative to `outer`, both as `getBoundingClientRect()` gives them. */
export function relativeRect(inner: Rect, outer: Rect): Rect {
  return { left: inner.left - outer.left, top: inner.top - outer.top, width: inner.width, height: inner.height };
}

const LABEL_WIDTH = 190;
const LABEL_HEIGHT = 34;

/** Which way a label by `at` must point to stay inside `content`. */
export function labelFlip(at: { x: number; y: number }, content: Rect): { x: boolean; y: boolean } {
  return {
    x: at.x + LABEL_WIDTH > content.left + content.width,
    y: at.y + LABEL_HEIGHT > content.top + content.height,
  };
}
