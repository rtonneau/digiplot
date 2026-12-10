// The Datasets panel: add, rename, colour (presets or hex), delete, and the active Dataset.
import type { Editor } from "./wasm";

export interface DatasetInfo {
  index: number;
  name: string;
  colour: string;
  points: number;
  /** Trace zone stamps. */
  zones: number;
  /** Auto-trace colour metric (0 CIELAB delta E, 1 RGB) and tolerance, with the slider's top. */
  metric: number;
  tolerance: number;
  toleranceMax: number;
  active: boolean;
}

/** The preset swatches (`r, g, b` triples in one array) as `#rrggbb` strings. */
export function presetHexes(triples: ArrayLike<number>): string[] {
  const out: string[] = [];
  for (let i = 0; i + 2 < triples.length; i += 3) {
    out.push("#" + [triples[i], triples[i + 1], triples[i + 2]].map((v) => v.toString(16).padStart(2, "0")).join(""));
  }
  return out;
}

export class DatasetsPanel {
  readonly element = document.createElement("section");
  private readonly list = document.createElement("ul");
  private readonly name = document.createElement("input");
  private readonly newName = document.createElement("input");
  private readonly hex = document.createElement("input");
  private readonly swatches = document.createElement("div");
  private readonly eyedropper = document.createElement("button");
  private presetsKey = "";

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
  ) {
    const el = this.element;
    el.className = "panel datasets-panel";
    el.dataset.testid = "datasets-panel";
    const title = document.createElement("h3");
    title.textContent = "Datasets";
    this.list.dataset.testid = "dataset-list";
    this.list.className = "dataset-list";

    const buttons = document.createElement("div");
    buttons.className = "row";
    const add = document.createElement("button");
    add.type = "button";
    add.textContent = "Add";
    add.dataset.testid = "dataset-add";
    add.addEventListener("click", () => {
      // A name is required (the binding refuses a blank one and says so in the status line).
      this.act(() => this.editor.addDataset(this.newName.value.trim()));
      if (!this.editor.status().error) this.newName.value = "";
    });
    const del = document.createElement("button");
    del.type = "button";
    del.textContent = "Delete";
    del.dataset.testid = "dataset-delete";
    del.addEventListener("click", () => this.act(() => this.editor.deleteDataset()));
    this.newName.type = "text";
    this.newName.placeholder = "New Dataset name";
    this.newName.dataset.testid = "dataset-new-name";
    this.newName.setAttribute("aria-label", "Name of the Dataset to add");
    this.newName.addEventListener("keydown", (e) => {
      if (e.key === "Enter") add.click();
      if (e.key === "Escape") this.newName.blur();
    });
    buttons.append(this.newName, add, del);

    this.name.type = "text";
    this.name.placeholder = "Dataset name";
    this.name.dataset.testid = "dataset-name";
    this.name.setAttribute("aria-label", "Name of the active Dataset");
    const rename = () => this.act(() => this.editor.renameDataset(this.name.value));
    this.name.addEventListener("change", rename);
    this.name.addEventListener("keydown", (e) => {
      if (e.key === "Enter") rename();
      if (e.key === "Escape") this.name.blur();
    });

    this.hex.type = "text";
    this.hex.placeholder = "#rrggbb";
    this.hex.maxLength = 7;
    this.hex.dataset.testid = "dataset-colour";
    this.hex.setAttribute("aria-label", "Colour of the active Dataset (#rrggbb)");
    const recolour = () => this.act(() => this.editor.setColourHex(this.hex.value.trim()));
    this.hex.addEventListener("change", recolour);
    this.hex.addEventListener("keydown", (e) => {
      if (e.key === "Enter") recolour();
      if (e.key === "Escape") this.hex.blur();
    });
    this.eyedropper.type = "button";
    this.eyedropper.textContent = "Eyedropper";
    this.eyedropper.dataset.testid = "dataset-eyedropper";
    this.eyedropper.title = "Click a pixel of the image to use its colour for the active Dataset. Esc cancels.";
    this.eyedropper.addEventListener("click", () => this.act(() => this.editor.armEyedropper()));
    this.swatches.className = "swatches";

    const fields = document.createElement("div");
    fields.className = "row";
    fields.append(this.name, this.hex, this.eyedropper);
    el.append(title, this.list, buttons, fields, this.swatches);
  }

  private act(run: () => unknown): void {
    run();
    this.onChange();
  }

  private renderSwatches(): void {
    const hexes = presetHexes(this.editor.presetColours());
    const key = hexes.join();
    if (key === this.presetsKey) return;
    this.presetsKey = key;
    this.swatches.replaceChildren();
    for (const hex of hexes) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "swatch";
      b.style.background = hex;
      b.title = hex;
      b.dataset.testid = `swatch-${hex.slice(1)}`;
      b.setAttribute("aria-label", `Colour ${hex}`);
      b.addEventListener("click", () => this.act(() => this.editor.setColourHex(hex)));
      this.swatches.append(b);
    }
  }

  update(): void {
    const sets = this.editor.datasets() as DatasetInfo[];
    this.list.replaceChildren();
    for (const d of sets) {
      const li = document.createElement("li");
      li.dataset.testid = "dataset";
      li.classList.toggle("active", d.active);
      const row = document.createElement("button");
      row.type = "button";
      row.className = "dataset-row";
      row.setAttribute("aria-pressed", String(d.active));
      const dot = document.createElement("span");
      dot.className = "dot";
      dot.style.background = d.colour;
      row.append(dot, `${d.name} (${d.points})`);
      row.addEventListener("click", () => this.act(() => this.editor.selectDataset(d.index)));
      li.append(row);
      this.list.append(li);
    }
    const active = sets.find((d) => d.active);
    if (document.activeElement !== this.name) this.name.value = active?.name ?? "";
    if (document.activeElement !== this.hex) this.hex.value = active?.colour ?? "";
    this.name.disabled = !active;
    this.hex.disabled = !active;
    const armed = this.editor.eyedropperArmed();
    this.eyedropper.textContent = armed ? "Cancel pick" : "Eyedropper";
    this.eyedropper.classList.toggle("active", armed);
    this.eyedropper.setAttribute("aria-pressed", String(armed));
    this.eyedropper.disabled = !active;
    this.renderSwatches();
  }
}
