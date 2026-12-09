// The Auto-trace panel: kind, line sampling, N, the colour metric and tolerance of the active
// Dataset, the Image colours of the shown region, and Trace. The trace runs in a Web Worker with
// its own WASM instance; this thread stays the one source of truth and applies the traced Points
// as one undoable edit through the binding. What a trace is, and every message, come from core.
import type { TraceReply, TraceRequest } from "./worker";
import type { DatasetInfo } from "./datasets";
import type { Editor } from "./wasm";

/** The desktop's defaults (crates/digiplot/ui/app.slint). */
export const TRACE_DEFAULTS = { kind: 0, n: "20", sampling: 0, followHidden: true } as const;

/** Runs trace jobs in one worker, started on the first use. */
export class TraceWorker {
  private worker: Worker | null = null;
  private next = 1;
  private readonly pending = new Map<number, { resolve: (text: string) => void; reject: (e: Error) => void }>();

  private start(): Worker {
    if (this.worker) return this.worker;
    const w = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    w.onmessage = (e: MessageEvent<TraceReply>) => {
      const waiting = this.pending.get(e.data.id);
      if (!waiting) return;
      this.pending.delete(e.data.id);
      if (e.data.ok) waiting.resolve(e.data.output);
      else waiting.reject(new Error(e.data.error));
    };
    w.onerror = (e) => {
      const error = new Error(e.message || "The Auto-trace worker failed.");
      for (const waiting of this.pending.values()) waiting.reject(error);
      this.pending.clear();
      this.worker?.terminate();
      this.worker = null;
    };
    this.worker = w;
    return w;
  }

  /** Warm the worker (compile its WASM) before the first trace. */
  warm(): void {
    this.start();
  }

  /** Run `job` on `image` (PNG or JPEG bytes; the buffer is transferred, not copied again). */
  run(image: Uint8Array, job: string): Promise<string> {
    const id = this.next++;
    const buffer = image.buffer.slice(image.byteOffset, image.byteOffset + image.byteLength) as ArrayBuffer;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      const request: TraceRequest = { id, image: buffer, job };
      this.start().postMessage(request, [buffer]);
    });
  }
}

function select(testid: string, label: string, options: string[]): HTMLSelectElement {
  const el = document.createElement("select");
  el.dataset.testid = testid;
  el.setAttribute("aria-label", label);
  options.forEach((text, i) => {
    const o = document.createElement("option");
    o.value = String(i);
    o.textContent = text;
    el.append(o);
  });
  return el;
}

export class AutoTracePanel {
  readonly element = document.createElement("section");
  /** The round trip of the last trace, in ms: from the click to the Points applied. */
  lastMs = 0;
  private readonly worker = new TraceWorker();
  private readonly kind = select("trace-kind", "What to trace", ["Line", "Markers"]);
  private readonly n = document.createElement("input");
  private readonly sampling = select("trace-sampling", "How a line's N Points are spread", ["Along curve", "Even in x"]);
  private readonly follow = document.createElement("input");
  private readonly metric = select("trace-metric", "Colour metric", ["ΔE", "RGB"]);
  private readonly tolerance = document.createElement("input");
  private readonly toleranceText = document.createElement("span");
  private readonly run = document.createElement("button");
  private readonly colours = document.createElement("div");
  private coloursKey = "";
  private busy = false;

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
    private readonly setBusy: (on: boolean) => void,
  ) {
    const el = this.element;
    el.className = "panel autotrace-panel";
    el.dataset.testid = "autotrace-panel";
    const title = document.createElement("h3");
    title.textContent = "Auto-trace";

    this.n.type = "text";
    this.n.value = TRACE_DEFAULTS.n;
    this.n.placeholder = "N";
    this.n.size = 4;
    this.n.dataset.testid = "trace-n";
    this.n.setAttribute("aria-label", "Number of Points (empty: the default)");
    this.n.addEventListener("keydown", (e) => {
      if (e.key === "Enter") void this.trace();
      if (e.key === "Escape") this.n.blur();
    });
    this.run.type = "button";
    this.run.textContent = "Trace";
    this.run.title = "Auto-trace the active Dataset in its colour";
    this.run.dataset.testid = "trace-run";
    this.run.addEventListener("click", () => void this.trace());
    const first = document.createElement("div");
    first.className = "row";
    first.append(this.kind, this.n, this.run);

    this.sampling.value = String(TRACE_DEFAULTS.sampling);
    this.sampling.title = "Line sampling: how a line's N Points are spread";
    const sampling = document.createElement("div");
    sampling.className = "row";
    sampling.append(this.sampling);

    this.follow.type = "checkbox";
    this.follow.checked = TRACE_DEFAULTS.followHidden;
    this.follow.dataset.testid = "trace-follow";
    const follow = document.createElement("label");
    follow.append(this.follow, " Follow other curves where hidden");

    this.metric.addEventListener("change", () => this.act(() => this.editor.setTraceMetric(Number(this.metric.value))));
    this.tolerance.type = "range";
    this.tolerance.min = "0";
    this.tolerance.step = "1";
    this.tolerance.dataset.testid = "trace-tolerance";
    this.tolerance.setAttribute("aria-label", "Tolerance of the colour match");
    this.tolerance.addEventListener("input", () => (this.toleranceText.textContent = this.tolerance.value));
    this.tolerance.addEventListener("change", () => this.act(() => this.editor.setTraceTolerance(Number(this.tolerance.value))));
    this.toleranceText.dataset.testid = "trace-tolerance-value";
    const match = document.createElement("div");
    match.className = "row";
    match.append(this.metric, this.tolerance, this.toleranceText);

    const coloursTitle = document.createElement("p");
    coloursTitle.className = "place";
    coloursTitle.textContent = "Image colours of the shown region (click to give one to the active Dataset)";
    this.colours.className = "swatches";
    this.colours.dataset.testid = "image-colours";

    el.append(title, first, sampling, follow, match, coloursTitle, this.colours);
  }

  private act(run: () => unknown): void {
    run();
    this.onChange();
  }

  /** Refresh from the binding: the active Dataset's metric and tolerance, the Image colours. */
  update(): void {
    const active = (this.editor.datasets() as DatasetInfo[]).find((d) => d.active);
    const enabled = !!active && !this.busy;
    for (const c of [this.kind, this.n, this.run, this.sampling, this.follow, this.metric, this.tolerance]) c.disabled = !enabled;
    if (active) {
      this.worker.warm();
      this.metric.value = String(active.metric);
      this.tolerance.max = String(active.toleranceMax);
      if (document.activeElement !== this.tolerance) this.tolerance.value = String(active.tolerance);
      this.toleranceText.textContent = String(Math.round(Number(this.tolerance.value)));
    }
    this.renderColours(enabled);
  }

  private renderColours(enabled: boolean): void {
    const rgb = this.editor.imageColours();
    const key = `${Array.from(rgb).join(",")}:${enabled}`;
    if (key === this.coloursKey) return;
    this.coloursKey = key;
    this.colours.replaceChildren();
    for (let i = 0, k = 0; i + 2 < rgb.length; i += 3, k++) {
      const hex = "#" + [rgb[i], rgb[i + 1], rgb[i + 2]].map((v) => v.toString(16).padStart(2, "0")).join("");
      const b = document.createElement("button");
      b.type = "button";
      b.className = "swatch";
      b.style.background = hex;
      b.title = hex;
      b.disabled = !enabled;
      b.dataset.testid = `image-colour-${k}`;
      b.setAttribute("aria-label", `Image colour ${hex}`);
      const index = k;
      b.addEventListener("click", () => this.act(() => this.editor.colourFromImage(index)));
      this.colours.append(b);
    }
  }

  /** Trace the active Dataset in the worker and apply the Points as one undoable edit. */
  async trace(): Promise<boolean> {
    if (this.busy) return false;
    const started = performance.now();
    const job = this.editor.traceJob(
      Number(this.kind.value),
      this.n.value,
      Number(this.sampling.value),
      this.follow.checked,
    );
    if (!job) {
      this.onChange(); // the binding's status line says why
      return false;
    }
    const dataset = (JSON.parse(job) as { dataset: number }).dataset;
    const existing = (this.editor.datasets() as DatasetInfo[]).find((d) => d.index === dataset)?.points ?? 0;
    if (existing > 0) {
      const name = (this.editor.datasets() as DatasetInfo[])[dataset].name;
      if (!window.confirm(`\`${name}\` has ${existing} Points. Tracing replaces them (Ctrl+Z brings them back). Replace?`)) {
        return false;
      }
    }
    this.busy = true;
    this.setBusy(true);
    try {
      const image = this.editor.imageBytes();
      const output = await this.worker.run(image, job);
      const applied = this.editor.applyTrace(output, existing > 0);
      this.lastMs = performance.now() - started;
      return applied;
    } catch (err) {
      this.editor.reportError(String(err instanceof Error ? err.message : err));
      return false;
    } finally {
      this.busy = false;
      this.setBusy(false);
      this.onChange();
    }
  }
}
