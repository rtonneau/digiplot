// The side bar: six items, one panel group shown at a time. The rules mirror the desktop's
// (`SidePanel`, `STARTUP` and `side_panel_after_click` of digiplot-core).

export type SidePanelId = "project" | "figure" | "calibration" | "datasets" | "metadata" | "export";

/** The items, in the desktop's order, with its glyphs and tooltips. */
export const SIDE_ITEMS: { id: SidePanelId; glyph: string; name: string; tip: string }[] = [
  { id: "project", glyph: "▣", name: "Project", tip: "Project: folder and Figures" },
  { id: "figure", glyph: "⛶", name: "Figure", tip: "Figure: Crop, Clear crop, Fit" },
  { id: "calibration", glyph: "✛", name: "Calibration", tip: "Calibration: axes, values, log scales" },
  { id: "datasets", glyph: "◉", name: "Datasets", tip: "Datasets: Points, Auto-trace, zones" },
  { id: "metadata", glyph: "ⓘ", name: "Metadata", tip: "Metadata: paper, Figure, units" },
  { id: "export", glyph: "⇩", name: "Export", tip: "Export: JSON, CSV, Overlay, all Figures" },
];

/** The panel shown when a tab opens (the desktop's `SidePanel::STARTUP`). */
export const STARTUP: SidePanelId = "calibration";

/** The panel shown after a click on an item: the active item closes the panel (`null`). */
export function afterClick(shown: SidePanelId | null, clicked: SidePanelId): SidePanelId | null {
  return shown === clicked ? null : clicked;
}

/** The panel shown once the mode is `mode`: entering Crop mode opens Figure, Calibrate mode Calibration. */
export function afterMode(shown: SidePanelId | null, previous: string, mode: string): SidePanelId | null {
  if (mode === previous) return shown;
  if (mode === "crop") return "figure";
  return mode === "calibrate" ? "calibration" : shown;
}

export class SideBar {
  readonly element = document.createElement("nav");
  /** The column that holds the groups; hidden while no panel is shown. */
  readonly panel = document.createElement("aside");
  shown: SidePanelId | null = STARTUP;
  private previousMode = "";
  private readonly buttons = new Map<SidePanelId, HTMLButtonElement>();
  private readonly groups = new Map<SidePanelId, HTMLElement>();

  constructor(
    groups: Record<SidePanelId, HTMLElement[]>,
    private readonly onChange: () => void = () => {},
  ) {
    this.element.className = "side-bar";
    this.element.dataset.testid = "side-bar";
    this.panel.className = "side";
    this.panel.dataset.testid = "side";
    for (const item of SIDE_ITEMS) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "side-item";
      b.title = item.tip;
      b.dataset.testid = `side-${item.id}`;
      const glyph = document.createElement("span");
      glyph.className = "side-glyph";
      glyph.textContent = item.glyph;
      const name = document.createElement("span");
      name.textContent = item.name;
      b.append(glyph, name);
      b.addEventListener("click", () => this.click(item.id));
      this.buttons.set(item.id, b);
      this.element.append(b);
      const group = document.createElement("div");
      group.className = "side-group";
      group.dataset.testid = `group-${item.id}`;
      group.append(...groups[item.id]);
      this.groups.set(item.id, group);
      this.panel.append(group);
    }
    this.render();
  }

  click(id: SidePanelId): void {
    this.shown = afterClick(this.shown, id);
    this.render();
    this.onChange();
  }

  /** Called on every refresh with the active tab's mode ("" while no tab is shown). */
  setMode(mode: string): void {
    const next = afterMode(this.shown, this.previousMode, mode);
    this.previousMode = mode;
    if (next !== this.shown) {
      this.shown = next;
      this.render();
    }
  }

  private render(): void {
    for (const [id, b] of this.buttons) {
      b.classList.toggle("active", id === this.shown);
      b.setAttribute("aria-pressed", String(id === this.shown));
    }
    for (const [id, g] of this.groups) g.hidden = id !== this.shown;
    this.panel.hidden = this.shown === null;
  }

  /** Hide the whole bar and its panel (no Project open). */
  setVisible(on: boolean): void {
    this.element.hidden = !on;
    this.panel.hidden = !on || this.shown === null;
  }
}
