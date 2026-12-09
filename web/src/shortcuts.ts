// Keyboard input: the page forwards keys to the binding (which knows the shortcuts) and acts on
// what the binding says is the page's own business (save, new tab, close tab, paste). The help
// panel lists `SHORTCUT_HELP` of core, as the binding returns it.
import type { Editor } from "./wasm";

/** What the page does itself after a key: the binding's answer, or nothing. */
export type PageAction = "save" | "newTab" | "closeTab" | "paste" | "";

export interface HelpRow {
  keys: string;
  action: string;
}

/** The part of a DOM `KeyboardEvent` the shortcuts read. */
export interface KeyLike {
  key: string;
  code: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

export interface KeyOutcome {
  action: PageAction;
  /** The browser's own handling of the key must be stopped (scrolling, menu bar, tab keys). */
  preventDefault: boolean;
}

const ARROWS = new Set(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"]);

/** Keys typed into a form control belong to the control. */
export function isTypingTarget(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  return !!el && /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName ?? "");
}

/** Forward one key press to the binding and say what else the page must do. */
export function handleKey(editor: Pick<Editor, "keyDown">, e: KeyLike): KeyOutcome {
  const ctrl = e.ctrlKey || e.metaKey;
  const action = editor.keyDown(e.key, ctrl, e.shiftKey) as PageAction;
  const command = ctrl && ["z", "y", "s", "t", "w"].includes(e.key.toLowerCase());
  const preventDefault =
    action === "save" ||
    action === "newTab" ||
    action === "closeTab" ||
    command ||
    ARROWS.has(e.key) ||
    e.key === "Delete" ||
    e.key === "Alt";
  return { action, preventDefault };
}

/** The help rows from the binding's `shortcutHelp()`. */
export function helpRows(raw: unknown): HelpRow[] {
  return (raw as HelpRow[]).map((r) => ({ keys: r.keys, action: r.action }));
}

/** Fill `table` with the shortcuts, one row per entry of core's list. */
export function renderHelp(table: HTMLTableElement, rows: HelpRow[]): void {
  table.replaceChildren();
  for (const row of rows) {
    const tr = document.createElement("tr");
    const keys = document.createElement("th");
    keys.scope = "row";
    keys.textContent = row.keys;
    const action = document.createElement("td");
    action.textContent = row.action;
    tr.append(keys, action);
    table.append(tr);
  }
}

/** The help panel: a dialog opened by the Help button or `?`. */
export function createHelpPanel(editor: Pick<Editor, "shortcutHelp">): {
  element: HTMLDialogElement;
  toggle(): void;
} {
  const dialog = document.createElement("dialog");
  dialog.className = "help-panel";
  dialog.dataset.testid = "help-panel";
  const title = document.createElement("h2");
  title.textContent = "Shortcuts";
  const table = document.createElement("table");
  table.dataset.testid = "help-table";
  const close = document.createElement("button");
  close.type = "button";
  close.textContent = "Close";
  close.addEventListener("click", () => dialog.close());
  dialog.append(title, table, close);
  return {
    element: dialog,
    toggle() {
      if (dialog.open) {
        dialog.close();
        return;
      }
      renderHelp(table, helpRows(editor.shortcutHelp()));
      dialog.showModal();
    },
  };
}
