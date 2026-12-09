// The tab strip and what depends on the tabs: the unsaved-changes confirm on close and the
// `beforeunload` guard. No editing behaviour: the tabs and their dirty marks come from the binding.
import type { TabInfo } from "./wasm";

/** True while any tab holds unsaved changes. */
export function hasUnsaved(tabs: readonly TabInfo[]): boolean {
  return tabs.some((t) => t.dirty);
}

/** Arms the browser's "leave this page?" prompt exactly while `update(true)` was the last call. */
export class BeforeUnloadGuard {
  private armed = false;
  private readonly handler = (e: BeforeUnloadEvent) => {
    e.preventDefault();
    // Some browsers still read returnValue.
    e.returnValue = "";
  };

  constructor(private readonly target: Window) {}

  update(unsaved: boolean): void {
    if (unsaved === this.armed) return;
    this.armed = unsaved;
    if (unsaved) this.target.addEventListener("beforeunload", this.handler);
    else this.target.removeEventListener("beforeunload", this.handler);
  }

  get isArmed(): boolean {
    return this.armed;
  }
}

/** What closing needs from the editor. */
export interface TabCloser {
  tabs(): TabInfo[];
  closeTab(index: number): boolean;
}

/** Close tab `index`, asking first when it has unsaved changes. True when it was closed. */
export function closeTabConfirmed(
  editor: TabCloser,
  index: number,
  confirm: (message: string) => boolean,
): boolean {
  const tab = editor.tabs()[index];
  if (!tab) return false;
  if (tab.dirty && !confirm(`${tab.title} has unsaved changes. Close it anyway?`)) return false;
  return editor.closeTab(index);
}

export interface TabHandlers {
  onSwitch(index: number): void;
  onClose(index: number): void;
  onNew(): void;
  onCloseStart(): void;
}

/**
 * Draw the strip: one button per tab, then the Start page's own tab while it is shown beside the
 * others (`startShown`), then `+`.
 */
export function renderTabs(
  container: HTMLElement,
  tabs: readonly TabInfo[],
  startShown: boolean,
  handlers: TabHandlers,
): void {
  container.replaceChildren();
  tabs.forEach((tab, index) => {
    const el = document.createElement("div");
    el.className = "tab" + (tab.active && !startShown ? " active" : "");
    el.setAttribute("role", "tab");
    el.dataset.testid = "tab";
    const label = document.createElement("button");
    label.type = "button";
    label.className = "tab-label";
    label.textContent = tab.dirty ? `${tab.title} *` : tab.title;
    label.addEventListener("click", () => handlers.onSwitch(index));
    const close = document.createElement("button");
    close.type = "button";
    close.className = "tab-close";
    close.textContent = "×";
    close.title = "Close tab";
    close.setAttribute("aria-label", `Close ${tab.title}`);
    close.addEventListener("click", () => handlers.onClose(index));
    el.append(label, close);
    container.append(el);
  });
  if (startShown) {
    const el = document.createElement("div");
    el.className = "tab active";
    el.setAttribute("role", "tab");
    el.dataset.testid = "tab";
    const label = document.createElement("button");
    label.type = "button";
    label.className = "tab-label";
    label.textContent = "New tab";
    const close = document.createElement("button");
    close.type = "button";
    close.className = "tab-close";
    close.textContent = "×";
    close.title = "Close tab";
    close.addEventListener("click", () => handlers.onCloseStart());
    el.append(label, close);
    container.append(el);
  }
  const plus = document.createElement("button");
  plus.type = "button";
  plus.className = "tab-new";
  plus.textContent = "+";
  plus.title = "New tab";
  plus.addEventListener("click", () => handlers.onNew());
  container.append(plus);
}
