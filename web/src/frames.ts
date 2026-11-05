// Draws frames in arrival order while several are in flight. Decoding starts as soon as a frame
// arrives (so decodes overlap), but drawing and acking wait for the frames before it: a slow decode
// of an older frame must not be drawn over a newer one.

import type { FrameHeader } from "./protocol.js";

export interface FrameIo<B> {
  decode(blob: Blob): Promise<B>;
  /** Draws a decoded frame and releases it. */
  draw(bitmap: B, header: FrameHeader | undefined): void;
  /** The frame is on screen (or could not be decoded): the daemon may send another. */
  ack(seq: number | undefined): void;
}

export class FrameDrawer<B> {
  private chain: Promise<void> = Promise.resolve();

  constructor(private readonly io: FrameIo<B>) {}

  push(blob: Blob, header: FrameHeader | undefined): void {
    const decoded = this.io.decode(blob);
    // A frame that fails to decode is still acked, or the window would never reopen.
    decoded.catch(() => undefined);
    this.chain = this.chain.then(async () => {
      try {
        this.io.draw(await decoded, header);
      } catch (e) {
        console.warn("frame dropped", e);
      }
      this.io.ack(header?.seq);
    });
  }
}
