// The Export panel: JSON, CSV and Overlay of the shown Figure, and all Figures as one zip. The
// files, their names and the CSV layout come from the binding; this only hands them to the browser.
import type { Editor } from "./wasm";

/** Offer `bytes` to the user as a download named `name`. */
export function download(name: string, bytes: Uint8Array, type: string): void {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  // The click has started the download; the URL is not needed after it.
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** The kinds of the Figure's Exports, by the ending of the file name the binding gives them. */
export const FIGURE_EXPORTS = [
  { id: "json", label: "Export JSON", suffix: ".json", type: "application/json", title: "Download the WebPlotDigitizer JSON of the shown Figure" },
  { id: "csv", label: "Export CSV", suffix: ".csv", type: "text/csv", title: "Download the Points of the shown Figure as CSV, in the layout of Settings" },
  { id: "overlay", label: "Export Overlay", suffix: ".overlay.png", type: "image/png", title: "Download the image of the shown Figure with its Points drawn on it" },
] as const;

export class ExportPanel {
  readonly element = document.createElement("section");

  constructor(
    private readonly editor: Editor,
    private readonly onDone: () => void,
  ) {
    const el = this.element;
    el.className = "panel export-panel";
    el.dataset.testid = "export-panel";
    const title = document.createElement("h3");
    title.textContent = "Export";
    const row = document.createElement("div");
    row.className = "row wrap";
    for (const kind of FIGURE_EXPORTS) {
      row.append(this.button(kind.label, kind.title, `export-${kind.id}`, () => this.exportOne(kind)));
    }
    const all = document.createElement("div");
    all.className = "row";
    all.append(
      this.button(
        "Export all",
        "Every calibrated Figure with Points, as JSON, CSV and Overlay, in one zip.",
        "export-all",
        () => this.exportAll(),
      ),
    );
    el.append(title, row, all);
  }

  private button(label: string, title: string, testid: string, run: () => void): HTMLButtonElement {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.title = title;
    b.dataset.testid = testid;
    b.addEventListener("click", run);
    return b;
  }

  private exportOne(kind: (typeof FIGURE_EXPORTS)[number]): void {
    try {
      const files = this.editor.exportFigure();
      try {
        const file = files.find((f) => f.name.endsWith(kind.suffix));
        if (file) {
          download(file.name, file.bytes, kind.type);
        }
      } finally {
        for (const f of files) f.free();
      }
    } catch (err) {
      this.editor.reportError(message(err));
    }
    this.onDone();
  }

  private exportAll(): void {
    try {
      const zip = this.editor.exportAllZip();
      try {
        download(zip.name, zip.bytes, "application/zip");
      } finally {
        zip.free();
      }
    } catch (err) {
      this.editor.reportError(message(err));
    }
    this.onDone();
  }
}

export function message(err: unknown): string {
  return String(err instanceof Error ? err.message : err);
}
