// The Start page: shown while no tab is open (or beside the others in a new tab). Wording follows
// crates/digiplot/ui/app.slint. There is no Recent Projects here.
import { buildText } from "./build-info";

export interface StartHandlers {
  onOpenImage(): void;
  onPaste(): void;
  onOpenProjectFile(): void;
}

export function createStartPage(handlers: StartHandlers): HTMLElement {
  const page = document.createElement("div");
  page.className = "start-page";
  page.dataset.testid = "start-page";

  const zone = document.createElement("div");
  zone.className = "drop-zone";
  zone.dataset.testid = "drop-zone";

  const text = document.createElement("p");
  text.textContent = "Open an image (PNG or JPEG) to start a Project, or open an existing Project.";
  const hint = document.createElement("p");
  hint.className = "hint";
  hint.textContent = "Drop an image or a Project file here.";

  const buttons = document.createElement("div");
  buttons.className = "start-buttons";
  const make = (label: string, id: string, run: () => void) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.dataset.testid = id;
    b.addEventListener("click", run);
    return b;
  };
  buttons.append(
    make("Open image…", "open-image", handlers.onOpenImage),
    make("Paste", "paste", handlers.onPaste),
    make("Open Project file…", "open-project-file", handlers.onOpenProjectFile),
  );

  zone.append(text, hint, buttons);
  const footer = document.createElement("p");
  footer.className = "build-date";
  footer.dataset.testid = "build-date";
  footer.textContent = buildText();
  page.append(zone, footer);
  return page;
}

/** Light the drop zone while files are held over the window. */
export function setDropHover(page: HTMLElement, on: boolean): void {
  page.classList.toggle("drop-hover", on);
}
