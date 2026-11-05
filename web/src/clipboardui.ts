// The clipboard controls: a "Pull clipboard" button and a notice that can hold a "Copy" button for
// when the browser refuses to write the clipboard outside a click.

import type { ClipboardBridge, ClipboardNotice } from "./clipboard.js";

const NOTICE_MS = 4000;
const TEXT = {
  copied: "Copied from Target to your clipboard",
  blocked: "Target copied some text. Click to put it on your clipboard.",
} as const;

export interface ClipboardUi {
  onNotice(notice: ClipboardNotice): void;
  bind(bridge: ClipboardBridge): void;
}

export function bindClipboardUi(pull: HTMLElement, notice: HTMLElement, copy: HTMLElement): ClipboardUi {
  const text = notice.querySelector<HTMLElement>(".clip-text")!;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const hide = () => {
    notice.hidden = true;
  };
  return {
    onNotice(n) {
      text.textContent = n.kind === "error" ? n.message : TEXT[n.kind];
      copy.hidden = n.kind !== "blocked";
      notice.hidden = false;
      clearTimeout(timer);
      // A blocked write stays until clicked; everything else fades.
      if (n.kind !== "blocked") timer = setTimeout(hide, NOTICE_MS);
    },
    bind(bridge) {
      pull.addEventListener("click", () => bridge.pull());
      copy.addEventListener("click", () => {
        void bridge.copyPending().then(() => {
          // copyPending reports through onNotice; nothing more to do here.
        });
      });
    },
  };
}
