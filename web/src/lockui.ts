// The keyboard-lock controls: the header button (lock state) and the pill that announces it.

import type { LockNotice, LockView } from "./lock.js";

const PILL_MS = 3000;
/** The unsupported-browser notice carries a warning, so it stays a little longer. */
const WARNING_PILL_MS = 6000;

const TEXT: Record<LockNotice, string> = {
  locked: "Keyboard locked to Target · F1 to release",
  unsupported: "Fullscreen only: this browser can't capture system shortcuts · F1 to release",
  "no-fullscreen": "Fullscreen was blocked, so the keyboard is not locked",
};

export function bindLockUi(button: HTMLElement, pill: HTMLElement) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const hidePill = () => {
    pill.dataset.visible = "false";
  };
  return {
    onChange(view: LockView): void {
      button.dataset.locked = String(view.locked);
      button.setAttribute("aria-pressed", String(view.locked));
      if (!view.locked) {
        clearTimeout(timer);
        hidePill();
      }
    },
    onNotice(notice: LockNotice): void {
      pill.textContent = TEXT[notice];
      pill.hidden = false;
      pill.dataset.visible = "true";
      clearTimeout(timer);
      timer = setTimeout(hidePill, notice === "locked" ? PILL_MS : WARNING_PILL_MS);
    },
  };
}
