// The Figure tree of the Project: switch, add (upload; paste and drop are in main.ts), rename and
// remove (with the question core words). What may be removed and how a Figure is named come from the
// binding.
import type { Editor, ProjectInfo } from "./wasm";

export class FiguresPanel {
  readonly element = document.createElement("section");
  private readonly list = document.createElement("ul");
  private readonly name = document.createElement("input");
  private readonly remove = document.createElement("button");
  private readonly input = document.createElement("input");

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
    /** Figures chosen with the upload button: add them to the Project. */
    private readonly onAddFiles: (files: File[]) => void,
    private readonly confirm: (message: string) => boolean = (m) => window.confirm(m),
  ) {
    const el = this.element;
    el.className = "panel figures-panel";
    el.dataset.testid = "figures-panel";
    const title = document.createElement("h3");
    title.textContent = "Figures";
    this.list.className = "figure-list dataset-list";
    this.list.dataset.testid = "figure-list";

    this.input.type = "file";
    this.input.accept = "image/png,image/jpeg";
    this.input.multiple = true;
    this.input.hidden = true;
    this.input.dataset.testid = "figure-input";
    this.input.addEventListener("change", () => {
      const files = Array.from(this.input.files ?? []);
      this.input.value = "";
      if (files.length > 0) this.onAddFiles(files);
    });
    const add = document.createElement("button");
    add.type = "button";
    add.textContent = "Add Figure…";
    add.title = "Add an image (PNG or JPEG) to the Project as a new Figure; pasting or dropping one does the same";
    add.dataset.testid = "figure-add";
    add.addEventListener("click", () => this.input.click());

    this.remove.type = "button";
    this.remove.textContent = "Remove Figure";
    this.remove.dataset.testid = "figure-remove";
    this.remove.addEventListener("click", () => this.removeFigure());

    this.name.type = "text";
    this.name.placeholder = "Figure name";
    this.name.dataset.testid = "figure-name";
    this.name.setAttribute("aria-label", "Name of the shown Figure");
    this.name.addEventListener("change", () => {
      this.editor.renameFigure(this.name.value);
      this.onChange();
    });
    this.name.addEventListener("keydown", (e) => {
      if (e.key === "Enter") this.name.blur();
      if (e.key === "Escape") {
        this.name.value = this.shownLabel();
        this.name.blur();
      }
    });

    const row1 = document.createElement("div");
    row1.className = "row";
    row1.append(this.name);
    const row2 = document.createElement("div");
    row2.className = "row";
    row2.append(add, this.remove);
    el.append(title, this.list, row1, row2, this.input);
  }

  private project(): ProjectInfo | null {
    return this.editor.project() as ProjectInfo | null;
  }

  private shownLabel(): string {
    const p = this.project();
    return p?.figures.find((f) => f.active)?.label ?? "";
  }

  private removeFigure(): void {
    if (!this.project()?.canRemoveFigure) {
      // The binding words the refusal (the last Figure stays).
      this.editor.removeFigure();
    } else if (this.confirm(this.editor.removeFigureMessage())) {
      this.editor.removeFigure();
    }
    this.onChange();
  }

  update(): void {
    const p = this.project();
    if (!p) return;
    this.list.replaceChildren();
    for (const f of p.figures) {
      const li = document.createElement("li");
      li.className = f.active ? "active" : "";
      const b = document.createElement("button");
      b.type = "button";
      b.className = "dataset-row figure-row";
      b.dataset.testid = "figure";
      b.textContent = f.label;
      b.title = `Show Figure ${f.label}`;
      b.addEventListener("click", () => {
        this.editor.switchFigure(f.index);
        this.onChange();
      });
      li.append(b);
      this.list.append(li);
    }
    if (document.activeElement !== this.name) this.name.value = this.shownLabel();
    this.remove.disabled = !p.canRemoveFigure;
  }
}
