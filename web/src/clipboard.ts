// Text clipboard between this browser and the Target.
//
// Paste: the browser only fires a `paste` event (which is how a page may read the local clipboard)
// when Ctrl+V's keydown keeps its default action. So Ctrl+V is never forwarded as keys: the paste
// event sends `clipboard_paste{text}`, and the daemon sets the Target's clipboard and then presses V
// itself, in order. If no paste event follows (nothing focused to paste into, or a browser that
// withholds it) the held V is forwarded after PASTE_WAIT_MS, so Ctrl+V still reaches the Target.
//
// Copy: Ctrl+C / Ctrl+X are forwarded as usual, but a `clipboard_pull` goes first so the daemon can
// notice the Target's selection change and send the text back. Nothing is streamed on its own.
//
// The browser objects are injected so this runs under node with fakes.

import type { ClipboardMsg } from "./protocol.js";

/** How long a held Ctrl+V waits for the browser's paste event before V is forwarded as a key. */
export const PASTE_WAIT_MS = 200;
/** Mirrors the daemon's cap (crates/clipboard): larger text is refused there, so do not send it. */
export const MAX_TEXT_BYTES = 1 << 20;

/** The parts of a KeyboardEvent the chord detection needs. */
export interface ChordKey {
  code: string;
  ctrlKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
}

/** What the human should be told. */
export type ClipboardNotice =
  /** The Target's text is now on this machine's clipboard. */
  | { kind: "copied" }
  /** The browser refused to write the clipboard; `copyPending()` from a click retries. */
  | { kind: "blocked" }
  | { kind: "error"; message: string };

export interface ClipboardDeps {
  send(msg: ClipboardMsg): void;
  /** `navigator.clipboard.writeText`. */
  writeText(text: string): Promise<void>;
  /** Forwards a key press to the Target (and tracks it as held). */
  press(code: string): void;
  onNotice(notice: ClipboardNotice): void;
}

const isPasteChord = (e: ChordKey) => e.code === "KeyV" && !!e.ctrlKey && !e.altKey && !e.metaKey;
const isCopyChord = (e: ChordKey) => (e.code === "KeyC" || e.code === "KeyX") && !!e.ctrlKey && !e.altKey && !e.metaKey;

export class ClipboardBridge {
  /** A Ctrl+V keydown waiting for its paste event. */
  private waiting: ReturnType<typeof setTimeout> | undefined;
  /** The V key is down and was kept from the Target, so its keyup must be too. */
  private swallowing = false;
  /** Text the browser would not write without a click. */
  private pending: string | undefined;

  constructor(private readonly d: ClipboardDeps) {}

  /** True when this key event must keep its browser default, or `paste` would never fire. */
  keepsDefault(e: ChordKey, down: boolean): boolean {
    return down ? isPasteChord(e) : this.swallowing && e.code === "KeyV";
  }

  /** Returns whether the key should be forwarded to the Target. */
  keyDown(e: ChordKey): boolean {
    if (isPasteChord(e)) {
      if (this.waiting === undefined && !this.swallowing) {
        this.swallowing = true;
        this.waiting = setTimeout(() => this.forwardHeldV(), PASTE_WAIT_MS);
      }
      return false;
    }
    if (isCopyChord(e)) this.d.send({ type: "clipboard_pull", after_copy: true });
    return true;
  }

  /** Returns whether the key release should be forwarded to the Target. */
  keyUp(e: ChordKey): boolean {
    if (e.code !== "KeyV" || !this.swallowing) return true;
    if (this.waiting !== undefined) {
      // Released before any paste event: it was a plain Ctrl+V tap, so send it as one.
      this.forwardHeldV();
      return true;
    }
    this.swallowing = false;
    return false;
  }

  /** The browser's `paste` event; `text` is the local clipboard. */
  paste(text: string): void {
    this.stopWaiting();
    if (text === "") return;
    if (new TextEncoder().encode(text).length > MAX_TEXT_BYTES) {
      this.d.onNotice({ kind: "error", message: "Clipboard is over 1 MiB, so it was not pasted." });
      return;
    }
    this.d.send({ type: "clipboard_paste", text });
  }

  /** The "Pull clipboard" button: fetch the Target's current selection. */
  pull(): void {
    this.d.send({ type: "clipboard_pull", after_copy: false });
  }

  /** Text arrived from the Target. */
  async fromTarget(text: string): Promise<void> {
    try {
      await this.d.writeText(text);
      this.pending = undefined;
      this.d.onNotice({ kind: "copied" });
    } catch {
      // Clipboard writes need a recent user gesture and focus; a button click supplies both.
      this.pending = text;
      this.d.onNotice({ kind: "blocked" });
    }
  }

  /** Retries the blocked write. Call it from a click handler. */
  async copyPending(): Promise<void> {
    const text = this.pending;
    if (text !== undefined) await this.fromTarget(text);
  }

  /** The daemon could not do it (policy, size, timeout). */
  failed(message: string): void {
    this.d.onNotice({ kind: "error", message });
  }

  /** Focus left the page: forget any half-seen chord. */
  reset(): void {
    this.stopWaiting();
    this.swallowing = false;
  }

  private stopWaiting(): void {
    clearTimeout(this.waiting);
    this.waiting = undefined;
  }

  private forwardHeldV(): void {
    this.stopWaiting();
    this.swallowing = false;
    this.d.press("KeyV");
  }
}
