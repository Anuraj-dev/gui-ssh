// The Agent action log: newest first, last LOG_LIMIT entries, collapsible. It never takes focus
// itself, and its toggle ignores mouse-down focus, so keys typed in the Viewer keep going to the
// video while the human has control.

import { LOG_LIMIT, entryText, isObservation, relativeTime } from "./action.js";
import type { AgentAction } from "./protocol.js";

const STORAGE_KEY = "gui-ssh.actionlog.collapsed";
const TICK_MS = 1000;

export class ActionLog {
  private collapsed = readCollapsed();

  constructor(
    private readonly panel: HTMLElement,
    private readonly toggle: HTMLButtonElement,
    private readonly list: HTMLOListElement,
    private readonly count: HTMLElement,
  ) {
    // A mouse click must not move focus off the video; keyboard activation still works.
    toggle.addEventListener("mousedown", (e) => e.preventDefault());
    toggle.addEventListener("click", () => this.setCollapsed(!this.collapsed));
    this.setCollapsed(this.collapsed);
    setInterval(() => this.refreshTimes(), TICK_MS);
  }

  add(action: AgentAction): void {
    const item = document.createElement("li");
    item.dataset.arrived = String(Date.now());
    item.dataset.outcome = action.outcome;
    if (isObservation(action)) item.classList.add("observation");

    const time = document.createElement("time");
    time.textContent = relativeTime(0);
    const text = document.createElement("span");
    text.className = "text";
    text.textContent = entryText(action);
    item.append(time, text);
    if (action.outcome !== "done") {
      const badge = document.createElement("span");
      badge.className = "badge";
      badge.textContent = action.outcome;
      item.append(badge);
    }

    this.list.prepend(item);
    while (this.list.childElementCount > LOG_LIMIT) this.list.lastElementChild?.remove();
    this.count.textContent = String(this.list.childElementCount);
  }

  private setCollapsed(collapsed: boolean): void {
    this.collapsed = collapsed;
    this.panel.hidden = collapsed;
    this.toggle.setAttribute("aria-expanded", String(!collapsed));
    writeCollapsed(collapsed);
    if (!collapsed) this.refreshTimes();
  }

  private refreshTimes(): void {
    if (this.collapsed) return;
    const now = Date.now();
    for (const item of this.list.children) {
      const time = item.querySelector("time");
      if (time) time.textContent = relativeTime(now - Number((item as HTMLElement).dataset.arrived));
    }
  }
}

// Storage can be missing or throw (private windows, blocked site data): the log works without it.
function readCollapsed(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function writeCollapsed(collapsed: boolean): void {
  try {
    localStorage.setItem(STORAGE_KEY, collapsed ? "1" : "0");
  } catch {
    // Not remembered; fine.
  }
}
