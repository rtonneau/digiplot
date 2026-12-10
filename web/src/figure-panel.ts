// The Figure panel: Crop (the mode), Clear crop and Fit. The Crop region and the view are the
// binding's; the panel only calls it and shows whether there is a crop to clear.
import type { Editor, Scene } from "./wasm";

export class FigurePanel {
  readonly element = document.createElement("section");
  private readonly crop: HTMLButtonElement;
  private readonly clear: HTMLButtonElement;

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
  ) {
    const el = this.element;
    el.className = "panel figure-panel";
    el.dataset.testid = "figure-panel";
    const title = document.createElement("h3");
    title.textContent = "Figure";
    this.crop = this.button("Crop", "Crop mode: drag a rectangle over the region to keep", "mode-crop", () => editor.setMode("crop"));
    this.clear = this.button("Clear crop", "Clear the Crop region", "clear-crop", () => editor.clearCrop());
    const fit = this.button("Fit", "Fit the shown region to the canvas", "fit", () => editor.fit());
    const row = document.createElement("div");
    row.className = "row wrap";
    row.append(this.crop, this.clear, fit);
    el.append(title, row);
  }

  private button(label: string, title: string, testid: string, run: () => unknown): HTMLButtonElement {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.title = title;
    b.dataset.testid = testid;
    b.addEventListener("click", () => {
      run();
      this.onChange();
    });
    return b;
  }

  update(): void {
    this.crop.classList.toggle("active", this.editor.mode() === "crop");
    this.clear.disabled = !(this.editor.scene() as Scene | null)?.crop;
  }
}
