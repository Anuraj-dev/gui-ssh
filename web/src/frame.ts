// Maps pointer positions onto the Target's frame when the canvas box is larger than the frame
// (fullscreen letterboxing: the canvas uses object-fit: contain).

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** The part of `box` the frame occupies once fitted inside it without distortion. */
export function frameBox(box: Box, frameWidth: number, frameHeight: number): Box {
  if (frameWidth <= 0 || frameHeight <= 0) return box;
  const scale = Math.min(box.width / frameWidth, box.height / frameHeight);
  const width = frameWidth * scale;
  const height = frameHeight * scale;
  return { left: box.left + (box.width - width) / 2, top: box.top + (box.height - height) / 2, width, height };
}

/** Normalized (0..1) position of a client point over the frame; outside the frame it falls outside 0..1. */
export function normalizedPoint(box: Box, frameWidth: number, frameHeight: number, clientX: number, clientY: number): { x: number; y: number } {
  const f = frameBox(box, frameWidth, frameHeight);
  return { x: (clientX - f.left) / f.width, y: (clientY - f.top) / f.height };
}
