// The Markers view of the points panel: the active Dataset's Marker list (detected markers, then
// boxed ones) with Detect, Add as Points and Remove. All behaviour is the binding's; this only
// shows `Editor.markers()` and forwards the clicks.
import type { Editor } from "./wasm";

export interface MarkerRow {
  /** The marker's index in the Dataset's list. */
  index: number;
  x: string;
  y: string;
  kind: "detected" | "boxed";
  selected: boolean;
}

export interface MarkersInfo {
  /** The Markers view is shown instead of the Points view. */
  view: boolean;
  hasDataset: boolean;
  title: string;
  addText: string;
  canAdd: boolean;
  canRemove: boolean;
  rows: MarkerRow[];
}

/** What the view calls on the binding. */
export type MarkersEditor = Pick<
  Editor,
  "markers" | "detectMarkers" | "markersToPoints" | "removeMarkers" | "selectMarker"
>;

export class MarkersView {
  readonly element = document.createElement("div");
  private readonly title = document.createElement("div");
  private readonly body = document.createElement("tbody");
  private readonly detect = document.createElement("button");
  private readonly add = document.createElement("button");
  private readonly remove = document.createElement("button");
  /** The rows as last drawn: a refresh that changes none keeps the elements (a held Ctrl key
   * refreshes the page, and must not replace the row under the pointer). */
  private rowsKey = "";

  constructor(
    private readonly editor: MarkersEditor,
    private readonly onChange: () => void,
  ) {
    const el = this.element;
    el.className = "markers-view";
    el.dataset.testid = "markers-view";
    this.title.className = "markers-title";
    this.title.dataset.testid = "markers-title";
    this.detect.type = "button";
    this.detect.textContent = "Detect";
    this.detect.title = "List the Marker symbols of the Dataset colour found in the image";
    this.detect.dataset.testid = "marker-detect";
    this.detect.addEventListener("click", () => this.act(() => this.editor.detectMarkers()));
    const table = document.createElement("table");
    table.className = "points-table markers-table";
    table.dataset.testid = "markers-table";
    const head = document.createElement("thead");
    const tr = document.createElement("tr");
    for (const h of ["#", "x", "y", "kind"]) {
      const th = document.createElement("th");
      th.textContent = h;
      tr.append(th);
    }
    head.append(tr);
    table.append(head, this.body);
    this.add.type = "button";
    this.add.dataset.testid = "markers-add";
    this.add.title = "Add a Point at each selected marker, or at every listed marker when none is selected";
    this.add.addEventListener("click", () => this.act(() => this.editor.markersToPoints()));
    this.remove.type = "button";
    this.remove.textContent = "Remove";
    this.remove.title = "Take the selected markers out of the list (Ctrl+click selects several)";
    this.remove.dataset.testid = "marker-remove";
    this.remove.addEventListener("click", () => this.act(() => this.editor.removeMarkers()));
    const buttons = document.createElement("div");
    buttons.className = "row wrap";
    buttons.append(this.add, this.remove);
    el.append(this.title, this.detect, table, buttons);
  }

  private act(run: () => unknown): void {
    run();
    this.onChange();
  }

  update(): void {
    const info = this.editor.markers() as MarkersInfo | null;
    if (!info) return;
    this.title.textContent = info.title;
    this.detect.disabled = !info.hasDataset;
    this.add.textContent = info.addText;
    this.add.disabled = !info.canAdd;
    this.remove.disabled = !info.canRemove;
    const key = JSON.stringify(info.rows);
    if (key === this.rowsKey) return;
    this.rowsKey = key;
    this.body.replaceChildren();
    for (const r of info.rows) {
      const tr = document.createElement("tr");
      tr.dataset.testid = "marker-row";
      tr.dataset.kind = r.kind;
      tr.classList.toggle("selected", r.selected);
      for (const text of [String(r.index + 1), r.x, r.y, r.kind]) {
        const td = document.createElement("td");
        td.textContent = text;
        tr.append(td);
      }
      tr.addEventListener("click", (e) => {
        this.editor.selectMarker(r.index, e.ctrlKey || e.metaKey);
        this.onChange();
      });
      this.body.append(tr);
    }
  }
}
