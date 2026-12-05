// Rolling clicks-per-second graph on a canvas.

const WINDOW_MS = 60_000;

interface Sample {
  at: number;
  cps: number;
}

/** Draws the last minute of clicks-per-second as a line. */
export class CpsGraph {
  private readonly canvas: HTMLCanvasElement;
  private readonly context: CanvasRenderingContext2D | null;
  private readonly samples: Sample[] = [];

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    this.context = canvas.getContext("2d");
    window.addEventListener("resize", () => this.draw());
  }

  /** Add one sample and redraw. */
  push(cps: number, at = performance.now()): void {
    this.samples.push({ at, cps });
    this.prune(at);
    this.draw();
  }

  /** Drop the samples of the previous run. */
  clear(): void {
    this.samples.length = 0;
    this.draw();
  }

  private prune(now: number): void {
    const cutoff = now - WINDOW_MS;
    while (this.samples.length > 0 && (this.samples[0]?.at ?? 0) < cutoff) {
      this.samples.shift();
    }
  }

  private draw(): void {
    const context = this.context;
    if (!context) {
      return;
    }
    const dpr = window.devicePixelRatio || 1;
    const width = this.canvas.clientWidth;
    const height = this.canvas.clientHeight;
    if (width === 0 || height === 0) {
      return;
    }
    if (
      this.canvas.width !== Math.round(width * dpr) ||
      this.canvas.height !== Math.round(height * dpr)
    ) {
      this.canvas.width = Math.round(width * dpr);
      this.canvas.height = Math.round(height * dpr);
    }
    context.setTransform(dpr, 0, 0, dpr, 0, 0);
    context.clearRect(0, 0, width, height);

    // Custom properties keep their `var(...)` text in getComputedStyle, which
    // canvas cannot parse. Resolve the token through a probe element.
    const probe = document.createElement("span");
    probe.style.color = "var(--accent)";
    document.body.append(probe);
    const accent = getComputedStyle(probe).color || "#f23d42";
    probe.remove();
    const border =
      getComputedStyle(document.documentElement).getPropertyValue("--border").trim() ||
      "#2a2a30";

    context.strokeStyle = border;
    context.lineWidth = 1;
    context.beginPath();
    context.moveTo(0, height - 0.5);
    context.lineTo(width, height - 0.5);
    context.stroke();

    if (this.samples.length < 2) {
      return;
    }
    const now = performance.now();
    const peak = Math.max(1, ...this.samples.map((sample) => sample.cps));
    const x = (at: number): number => width - ((now - at) / WINDOW_MS) * width;
    const y = (cps: number): number => height - 4 - (cps / peak) * (height - 8);

    context.strokeStyle = accent;
    context.lineWidth = 1.5;
    context.lineJoin = "round";
    context.beginPath();
    let first = true;
    for (const sample of this.samples) {
      if (first) {
        context.moveTo(x(sample.at), y(sample.cps));
        first = false;
      } else {
        context.lineTo(x(sample.at), y(sample.cps));
      }
    }
    context.stroke();
  }
}
