// The points panel of the active Dataset: its pixel-picked Points with their calibrated values,
// and (Points | Markers toggle) its Marker list.
import { MarkersView } from "./markers";
import type { Editor } from "./wasm";

export interface PointRow {
  pick: number;
  x: string;
  y: string;
  selected: boolean;
}

export class PointsTable {
  readonly element = document.createElement("section");
  private readonly body = document.createElement("tbody");
  private readonly clear = document.createElement("button");
  private readonly pointsView = document.createElement("div");
  private readonly markersView: MarkersView;
  private readonly showPoints = document.createElement("button");
  private readonly showMarkers = document.createElement("button");

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
    private readonly confirm: (message: string) => boolean = (m) => window.confirm(m),
  ) {
    const el = this.element;
    el.className = "panel points-panel";
    el.dataset.testid = "points-panel";
    const toggle = document.createElement("div");
    toggle.className = "row view-toggle";
    for (const [b, label, testid, markers] of [
      [this.showPoints, "Points", "view-points", false],
      [this.showMarkers, "Markers", "view-markers", true],
    ] as const) {
      b.type = "button";
      b.textContent = label;
      b.dataset.testid = testid;
      b.addEventListener("click", () => {
        this.editor.setMarkersView(markers);
        this.onChange();
      });
      toggle.append(b);
    }
    const table = document.createElement("table");
    table.className = "points-table";
    table.dataset.testid = "points-table";
    const head = document.createElement("thead");
    const tr = document.createElement("tr");
    for (const h of ["#", "x", "y"]) {
      const th = document.createElement("th");
      th.textContent = h;
      tr.append(th);
    }
    head.append(tr);
    table.append(head, this.body);
    const del = document.createElement("button");
    del.type = "button";
    del.textContent = "Delete point";
    del.dataset.testid = "point-delete";
    del.addEventListener("click", () => {
      this.editor.deleteSelected();
      this.onChange();
    });
    this.clear.type = "button";
    this.clear.textContent = "Clear points";
    this.clear.dataset.testid = "points-clear";
    this.clear.addEventListener("click", () => {
      const message = this.editor.clearPointsMessage();
      if (message && this.confirm(message)) {
        this.editor.clearPoints();
        this.onChange();
      }
    });
    this.pointsView.dataset.testid = "points-view";
    this.pointsView.append(table, del, this.clear);
    this.markersView = new MarkersView(editor, onChange);
    el.append(toggle, this.pointsView, this.markersView.element);
  }

  update(): void {
    const markers = (this.editor.markers() as { view: boolean } | null)?.view ?? false;
    this.pointsView.hidden = markers;
    this.markersView.element.hidden = !markers;
    for (const [b, on] of [
      [this.showPoints, !markers],
      [this.showMarkers, markers],
    ] as const) {
      b.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
    }
    this.clear.disabled = this.editor.clearPointsMessage() === "";
    const rows = this.editor.pointRows() as PointRow[];
    this.body.replaceChildren();
    for (const r of rows) {
      const tr = document.createElement("tr");
      tr.dataset.testid = "point-row";
      tr.classList.toggle("selected", r.selected);
      for (const text of [String(r.pick + 1), r.x, r.y]) {
        const td = document.createElement("td");
        td.textContent = text;
        tr.append(td);
      }
      tr.addEventListener("click", () => {
        this.editor.selectPoint(r.pick);
        this.onChange();
      });
      this.body.append(tr);
    }
    if (markers) this.markersView.update();
  }
}
