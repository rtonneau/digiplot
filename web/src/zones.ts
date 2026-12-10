// The Trace zones panel: the brush's mode (Include, Exclude, Eraser), its shape (brush, rectangle,
// circle), the brush radius and Clear zones. The stamps themselves, their undo steps and the green
// and red overlay come from the binding; the canvas draws the overlay and forwards the painting.
import type { DatasetInfo } from "./datasets";
import type { Editor } from "./wasm";

export type ZoneShape = "brush" | "rect" | "circle";

const MODES: [string, string][] = [
  ["include", "Include"],
  ["exclude", "Exclude"],
  ["erase", "Eraser"],
];
const SHAPES: [ZoneShape, string][] = [
  ["brush", "Brush"],
  ["rect", "Rectangle"],
  ["circle", "Circle"],
];

export class ZonesPanel {
  readonly element = document.createElement("section");
  private readonly modeButtons: HTMLButtonElement[] = [];
  private readonly shapeButtons: HTMLButtonElement[] = [];
  private readonly radius = document.createElement("input");
  private readonly radiusText = document.createElement("span");
  private readonly info = document.createElement("p");
  private readonly clear = document.createElement("button");
  private brush = 0;
  private shape: ZoneShape = "brush";

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
    private readonly onShape: (shape: ZoneShape) => void,
  ) {
    const el = this.element;
    el.className = "panel zones-panel";
    el.dataset.testid = "zones-panel";
    const title = document.createElement("h3");
    title.textContent = "Trace zone";

    const modes = document.createElement("div");
    modes.className = "row";
    MODES.forEach(([id, label], i) => {
      const b = this.button(label, `Paint ${label.toLowerCase()} zones on the active Dataset`, `zone-${id}`, () => {
        this.brush = i;
        this.editor.setBrush(i); // also switches to Zone mode
        this.onChange();
      });
      this.modeButtons.push(b);
      modes.append(b);
    });

    const shapes = document.createElement("div");
    shapes.className = "row";
    for (const [id, label] of SHAPES) {
      const b = this.button(label, `${label}: how a zone is drawn`, `zone-shape-${id}`, () => {
        this.shape = id;
        this.onShape(id);
        this.editor.setBrush(this.brush);
        this.onChange();
      });
      this.shapeButtons.push(b);
      shapes.append(b);
    }

    this.radius.type = "range";
    this.radius.min = "1";
    this.radius.max = "100";
    this.radius.step = "1";
    this.radius.value = "10"; // the binding's default radius
    this.radius.dataset.testid = "zone-radius";
    this.radius.setAttribute("aria-label", "Brush radius, in image pixels");
    this.radius.addEventListener("input", () => {
      this.editor.setBrushRadius(Number(this.radius.value));
      this.radiusText.textContent = this.radius.value;
      this.onChange();
    });
    this.radiusText.textContent = this.radius.value;
    const radius = document.createElement("div");
    radius.className = "row";
    radius.append("Radius", this.radius, this.radiusText);

    this.info.className = "place";
    this.info.dataset.testid = "zone-info";
    this.clear.type = "button";
    this.clear.textContent = "Clear zones";
    this.clear.dataset.testid = "zone-clear";
    this.clear.addEventListener("click", () => {
      this.editor.clearZones();
      this.onChange();
    });
    const last = document.createElement("div");
    last.className = "row";
    last.append(this.info, this.clear);

    const hint = document.createElement("p");
    hint.className = "place";
    hint.dataset.testid = "zone-hint";
    hint.textContent = "Drag: chosen brush · Ctrl: exclude · Shift: erase";

    el.append(title, modes, shapes, radius, hint, last);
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

  update(): void {
    const active = (this.editor.datasets() as DatasetInfo[]).find((d) => d.active);
    const zoneMode = this.editor.mode() === "zone";
    for (const b of [...this.modeButtons, ...this.shapeButtons, this.radius]) b.disabled = !active;
    this.modeButtons.forEach((b, i) => b.classList.toggle("active", zoneMode && i === this.brush));
    this.shapeButtons.forEach((b, i) => b.classList.toggle("active", SHAPES[i][0] === this.shape));
    this.radius.disabled = !active || this.shape !== "brush";
    const zones = active?.zones ?? 0;
    this.info.textContent = !active
      ? ""
      : zones === 0
        ? `No zone on ${active.name}: Trace searches the whole region.`
        : `${zones} zone stamps on ${active.name}: Trace uses them.`;
    this.clear.disabled = zones === 0;
  }
}
