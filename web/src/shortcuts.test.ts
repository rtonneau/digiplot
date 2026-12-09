// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { Editor, initSync } from "../pkg/digiplot_wasm.js";
import { createHelpPanel, handleKey, helpRows, isTypingTarget, type KeyLike } from "./shortcuts";

initSync({ module: readFileSync("pkg/digiplot_wasm_bg.wasm") });

const key = (k: string, over: Partial<KeyLike> = {}): KeyLike => ({
  key: k,
  code: k,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...over,
});

/** The key press that a SHORTCUT_HELP entry names, for the entries that are one key chord. */
const CHORDS: Record<string, KeyLike> = {
  "Ctrl+Z": key("z", { ctrlKey: true }),
  "Ctrl+S": key("s", { ctrlKey: true }),
  "Ctrl+T": key("t", { ctrlKey: true }),
  "Ctrl+W": key("w", { ctrlKey: true }),
  "Ctrl+V": key("v", { ctrlKey: true }),
};

describe("the page's keys match core's SHORTCUT_HELP", () => {
  const editor = new Editor();
  const rows = helpRows(editor.shortcutHelp());

  it("lists the shortcuts the page handles", () => {
    expect(rows.length).toBeGreaterThanOrEqual(10);
    const keys = rows.map((r) => r.keys).join(" | ");
    for (const needle of ["wheel", "Esc", "Arrow", "Alt", "Ctrl+Z", "Ctrl+Y", "Ctrl+S", "Delete"]) {
      expect(keys).toContain(needle);
    }
  });

  it("answers the page-level chords as the help says", () => {
    expect(handleKey(editor, CHORDS["Ctrl+S"]).action).toBe("save");
    expect(handleKey(editor, CHORDS["Ctrl+T"]).action).toBe("newTab");
    expect(handleKey(editor, CHORDS["Ctrl+W"]).action).toBe("closeTab");
    expect(handleKey(editor, CHORDS["Ctrl+V"]).action).toBe("paste");
    expect(handleKey(editor, key("z", { ctrlKey: true })).action).toBe("");
    // Ctrl+Y and Ctrl+Shift+Z are both Redo; the Command key counts as Ctrl.
    expect(rows.some((r) => r.keys.includes("Ctrl+Y") && r.keys.includes("Ctrl+Shift+Z"))).toBe(true);
    expect(handleKey(editor, key("y", { metaKey: true })).action).toBe("");
  });

  it("stops the browser's own handling of the keys it takes", () => {
    expect(handleKey(editor, CHORDS["Ctrl+S"]).preventDefault).toBe(true);
    expect(handleKey(editor, key("ArrowLeft")).preventDefault).toBe(true);
    expect(handleKey(editor, key("Delete")).preventDefault).toBe(true);
    expect(handleKey(editor, key("Alt", { altKey: true })).preventDefault).toBe(true);
    expect(handleKey(editor, CHORDS["Ctrl+V"]).preventDefault).toBe(false);
    expect(handleKey(editor, key("a")).preventDefault).toBe(false);
  });

  it("renders the help panel from core's list", () => {
    const panel = createHelpPanel(editor);
    document.body.append(panel.element);
    // jsdom has no showModal; the table is filled before it is called.
    (panel.element as unknown as { showModal: () => void }).showModal = () => {
      panel.element.setAttribute("open", "");
    };
    panel.toggle();
    const trs = panel.element.querySelectorAll("tr");
    expect(trs.length).toBe(rows.length);
    expect(trs[0].querySelector("th")?.textContent).toBe(rows[0].keys);
    expect(trs[0].querySelector("td")?.textContent).toBe(rows[0].action);
  });
});

describe("keys typed into form controls", () => {
  it("belong to the control", () => {
    expect(isTypingTarget(document.createElement("input"))).toBe(true);
    expect(isTypingTarget(document.createElement("select"))).toBe(true);
    expect(isTypingTarget(document.createElement("canvas"))).toBe(false);
    expect(isTypingTarget(null)).toBe(false);
  });
});
