// The points table of the active Dataset: pixel-picked Points with their calibrated values.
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

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
    private readonly confirm: (message: string) => boolean = (m) => window.confirm(m),
  ) {
    const el = this.element;
    el.className = "panel points-panel";
    el.dataset.testid = "points-panel";
    const title = document.createElement("h3");
    title.textContent = "Points";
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
    el.append(title, table, del, this.clear);
  }

  update(): void {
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
  }
}
