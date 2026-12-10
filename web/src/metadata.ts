// The metadata panel: the six fields LiterArthur reads, of the shown Figure (Metadata) and of the
// Project (Shared metadata, which new Figures start with). The text rules, the choices and the offer
// to update the Figures that hold the old Shared value come from core.
import type { Editor, MetaFieldInfo, SharedOffer } from "./wasm";

/** The per-Figure fields of the panel, in the order of the desktop window. */
export const FIGURE_FIELDS = ["paper", "source", "type", "x", "x-unit", "y-unit"];

type Scope = "figure" | "shared";

export class MetadataPanel {
  /** The Figure's own metadata (the Metadata item). */
  readonly element = document.createElement("section");
  /** The Shared metadata (the Project item). */
  readonly sharedElement = document.createElement("section");
  private readonly figureBox = document.createElement("div");
  private readonly sharedBox = document.createElement("div");
  private signature = "";

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
    private readonly confirm: (message: string) => boolean = (m) => window.confirm(m),
  ) {
    const el = this.element;
    el.className = "panel metadata-panel";
    el.dataset.testid = "metadata-panel";
    const title = document.createElement("h3");
    title.textContent = "Metadata";
    const shared = this.sharedElement;
    shared.className = "panel shared-metadata-panel";
    shared.dataset.testid = "shared-metadata-panel";
    const sharedTitle = document.createElement("h3");
    sharedTitle.textContent = "Shared metadata";
    const hint = document.createElement("p");
    hint.className = "place";
    hint.textContent =
      "New Figures start with these values; changing one offers to update the Figures that still hold the old value.";
    el.append(title, this.figureBox);
    shared.append(sharedTitle, hint, this.sharedBox);
  }

  private fields(scope: Scope): MetaFieldInfo[] {
    const all = (scope === "figure" ? this.editor.metadata() : this.editor.sharedMetadata()) as MetaFieldInfo[];
    return scope === "figure" ? all.filter((f) => FIGURE_FIELDS.includes(f.key)) : all;
  }

  private commit(scope: Scope, key: string, text: string): void {
    if (scope === "figure") {
      this.editor.setMetadata(key, text);
    } else {
      const offer = this.editor.setSharedMetadata(key, text) as SharedOffer | null;
      if (offer && this.confirm(offer.message)) this.editor.applyShared(offer.field, offer.old);
    }
    this.onChange();
  }

  private build(box: HTMLElement, scope: Scope, fields: MetaFieldInfo[]): void {
    box.replaceChildren();
    box.className = "meta-grid";
    for (const f of fields) {
      const label = document.createElement("label");
      label.textContent = f.label;
      const id = `${scope}-${f.key}`;
      let control: HTMLInputElement | HTMLSelectElement;
      if (f.choices.length > 0) {
        const select = document.createElement("select");
        for (const c of f.choices) select.append(new Option(c, c));
        select.addEventListener("change", () => this.commit(scope, f.key, select.value));
        control = select;
      } else {
        const input = document.createElement("input");
        input.type = "text";
        input.addEventListener("change", () => this.commit(scope, f.key, input.value));
        input.addEventListener("keydown", (e) => {
          if (e.key === "Enter") input.blur();
        });
        control = input;
      }
      control.dataset.testid = `meta-${id}`;
      control.dataset.key = f.key;
      control.id = `meta-${id}`;
      label.htmlFor = control.id;
      box.append(label, control);
    }
  }

  private fill(box: HTMLElement, fields: MetaFieldInfo[]): void {
    for (const f of fields) {
      const control = box.querySelector<HTMLInputElement | HTMLSelectElement>(`[data-key="${f.key}"]`);
      if (control && control !== document.activeElement && control.value !== f.text) control.value = f.text;
    }
  }

  update(): void {
    const figure = this.fields("figure");
    const shared = this.fields("shared");
    const signature = JSON.stringify([figure, shared].map((fs) => fs.map((f) => [f.key, f.label, f.choices])));
    if (signature !== this.signature) {
      this.signature = signature;
      this.build(this.figureBox, "figure", figure);
      this.build(this.sharedBox, "shared", shared);
    }
    this.fill(this.figureBox, figure);
    this.fill(this.sharedBox, shared);
  }
}
