// Frame rate and input-to-visible latency, shown in the header and exposed for measurement.

const WINDOW = 50;
// An input with no visible effect is answered by whatever next changes on screen, possibly much
// later. That gap is not this input's latency, so it is left out of the readout.
const MAX_LATENCY_MS = 5000;

/** The quality/scale step the daemon chose for this link. */
export interface Step {
  quality: number;
  scale: number;
}

/** E.g. "q50 · 75 %". */
export function stepLabel(step: Step | undefined): string | undefined {
  return step ? `q${step.quality} · ${step.scale} %` : undefined;
}

export class Stats {
  private drawn: number[] = [];
  private step: Step | undefined;
  private sent = new Map<number, number>();
  readonly latencies: number[] = [];

  inputSent(id: number): void {
    this.sent.set(id, performance.now());
    // Only the newest inputs can still be answered; drop the rest.
    if (this.sent.size > 500) {
      const oldest = this.sent.keys().next().value;
      if (oldest !== undefined) this.sent.delete(oldest);
    }
  }

  /** A frame was drawn; `afterInput` is the input it is the first to follow, if any. */
  frameDrawn(afterInput: number | undefined, step?: Step): void {
    const now = performance.now();
    this.step = step;
    this.drawn.push(now);
    while (this.drawn.length && now - this.drawn[0] > 1000) this.drawn.shift();
    if (afterInput === undefined) return;
    const t = this.sent.get(afterInput);
    if (t === undefined) return;
    if (now - t <= MAX_LATENCY_MS) {
      this.latencies.push(now - t);
      if (this.latencies.length > WINDOW) this.latencies.shift();
    }
    for (const id of this.sent.keys()) if (id <= afterInput) this.sent.delete(id);
  }

  fps(): number {
    return this.drawn.length;
  }

  medianLatency(): number | undefined {
    if (!this.latencies.length) return undefined;
    const sorted = [...this.latencies].sort((a, b) => a - b);
    return sorted[Math.floor(sorted.length / 2)];
  }

  summary(): string {
    const median = this.medianLatency();
    const last = this.latencies.at(-1);
    const latency = median === undefined || last === undefined
      ? "input→visible –"
      : `input→visible ${Math.round(last)} ms (median ${Math.round(median)} ms, n=${this.latencies.length})`;
    const label = stepLabel(this.step);
    return `${this.fps()} fps · ${latency}${label ? ` · ${label}` : ""}`;
  }
}
