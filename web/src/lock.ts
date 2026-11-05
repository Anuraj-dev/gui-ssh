// Keyboard lock: the Viewer goes fullscreen and asks the browser (Keyboard Lock API) to hand it
// every key, so Super+Q, Alt+F4, Ctrl+W and the like reach the Target instead of the human's own
// machine. LOCK_HOTKEY (F1) enters and leaves, and is never forwarded. Every way out releases the
// keys and buttons the Viewer holds on the Target, so nothing sticks.
//
// The browser objects are injected so the state machine runs under node with fakes.

import { LOCK_HOTKEY } from "./hotkey.js";

export { LOCK_HOTKEY };

export type ExitReason = "hotkey" | "fullscreen-exit" | "hidden" | "blur" | "hand-back";

/** What the human should be told. */
export type LockNotice = "locked" | "unsupported" | "no-fullscreen";

export interface LockView {
  locked: boolean;
  /** False when fullscreen worked but the browser would not give up system shortcuts. */
  captured: boolean;
  /** Why the lock ended, set on the update that reports it. */
  exitReason?: ExitReason;
}

interface KeyEventLike {
  code: string;
  repeat: boolean;
  ctrlKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
  preventDefault(): void;
  stopImmediatePropagation(): void;
}

export interface LockDeps {
  doc: EventTarget & { fullscreenElement: unknown; hidden: boolean; exitFullscreen(): Promise<void> };
  win: EventTarget;
  /** The element that goes fullscreen. */
  root: { requestFullscreen(): Promise<void> };
  /** `navigator.keyboard`; absent in browsers without the Keyboard Lock API. */
  keyboard?: { lock?(): Promise<void>; unlock?(): void };
  /** Where keys go while locked, and how held input is let go. */
  keys: {
    /** True for a key event that must keep its browser default (Ctrl+V, so the paste event fires). */
    keepsDefault?(e: KeyEventLike, down: boolean): boolean;
    keyDown(e: KeyEventLike): void;
    keyUp(e: KeyEventLike): void;
    releaseAll(): void;
  };
  /** Tells the daemon this Viewer takes control (locking is a deliberate takeover). */
  takeControl(): void;
  /** False in a watch-only session: F1 and the lock button then do nothing. */
  canLock?: () => boolean;
  onChange(view: LockView): void;
  onNotice(notice: LockNotice): void;
}

type Phase = "off" | "entering" | "on";

export class KeyboardLock {
  private phase: Phase = "off";
  /** Bumped on every enter and exit, so a slow enter that was cancelled can tell. */
  private attempt = 0;

  constructor(private readonly d: LockDeps) {
    // Capture phase on the document: F1 and locked keys work whatever has focus.
    d.doc.addEventListener("keydown", (e) => this.key(e as unknown as KeyEventLike, true), true);
    d.doc.addEventListener("keyup", (e) => this.key(e as unknown as KeyEventLike, false), true);
    d.doc.addEventListener("fullscreenchange", () => {
      if (this.phase === "on" && !d.doc.fullscreenElement) this.exit("fullscreen-exit");
    });
    d.doc.addEventListener("visibilitychange", () => {
      if (d.doc.hidden) this.exit("hidden");
    });
    d.win.addEventListener("blur", () => this.exit("blur"));
  }

  /** True while keys go to the Target and the Esc hand-back gesture is off. */
  get active(): boolean {
    return this.phase === "on";
  }

  toggle(): void {
    if (this.d.canLock?.() === false) return;
    if (this.phase === "off") void this.enter();
    else this.exit("hotkey");
  }

  /** Must run inside a user gesture (key press or click): fullscreen needs one. */
  async enter(): Promise<void> {
    if (this.phase !== "off") return;
    this.phase = "entering";
    const attempt = ++this.attempt;
    const fullscreen = this.requestFullscreen();
    this.d.takeControl();
    if (!(await fullscreen)) {
      if (attempt === this.attempt) {
        this.phase = "off";
        this.d.onNotice("no-fullscreen");
      }
      return;
    }
    let captured = false;
    if (this.d.keyboard?.lock) {
      try {
        await this.d.keyboard.lock();
        captured = true;
      } catch {
        // Fullscreen alone still works; the notice says system shortcuts will not.
      }
    }
    if (attempt !== this.attempt) {
      // Cancelled while waiting: undo what this attempt set up.
      if (captured) this.d.keyboard?.unlock?.();
      if (this.d.doc.fullscreenElement) void this.d.doc.exitFullscreen().catch(() => {});
      return;
    }
    if (!this.d.doc.fullscreenElement) {
      this.phase = "on";
      this.exit("fullscreen-exit");
      return;
    }
    this.phase = "on";
    this.d.onChange({ locked: true, captured });
    this.d.onNotice(captured ? "locked" : "unsupported");
  }

  exit(reason: ExitReason): void {
    if (this.phase === "off") return;
    this.phase = "off";
    this.attempt++;
    try {
      this.d.keyboard?.unlock?.();
    } catch {
      // Nothing to undo if the browser already dropped the lock.
    }
    this.d.keys.releaseAll();
    if (this.d.doc.fullscreenElement) void this.d.doc.exitFullscreen().catch(() => {});
    this.d.onChange({ locked: false, captured: false, exitReason: reason });
  }

  private async requestFullscreen(): Promise<boolean> {
    try {
      await this.d.root.requestFullscreen();
      return true;
    } catch {
      return false;
    }
  }

  private key(e: KeyEventLike, down: boolean): void {
    if (e.code === LOCK_HOTKEY && this.d.canLock?.() !== false) {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (down && !e.repeat) this.toggle();
      return;
    }
    if (this.phase !== "on") return;
    // Stopping propagation keeps the canvas handler from seeing the key twice; it does not cancel
    // the browser default, which a paste chord must keep.
    if (!this.d.keys.keepsDefault?.(e, down)) e.preventDefault();
    e.stopImmediatePropagation();
    if (down) this.d.keys.keyDown(e);
    else this.d.keys.keyUp(e);
  }
}
