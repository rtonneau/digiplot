// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { BeforeUnloadGuard, closeTabConfirmed, hasUnsaved, renderTabs } from "./tabs";
import { Editor, initSync } from "../pkg/digiplot_wasm.js";
import type { TabInfo } from "./wasm";

const tab = (over: Partial<TabInfo> = {}): TabInfo => ({
  id: 1,
  title: "figure",
  dirty: false,
  active: true,
  ...over,
});

describe("beforeunload", () => {
  it("is armed exactly while a tab has unsaved changes", () => {
    const guard = new BeforeUnloadGuard(window);
    const fire = () => {
      const e = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(fire()).toBe(false);
    guard.update(hasUnsaved([tab({ dirty: true })]));
    expect(guard.isArmed).toBe(true);
    expect(fire()).toBe(true);
    guard.update(hasUnsaved([tab({ dirty: true })])); // again: still one listener
    guard.update(hasUnsaved([tab(), tab({ id: 2, dirty: true })]));
    expect(fire()).toBe(true);
    guard.update(hasUnsaved([tab(), tab({ id: 2 })]));
    expect(guard.isArmed).toBe(false);
    expect(fire()).toBe(false);
  });

  it("does not add the listener twice", () => {
    const add = vi.spyOn(window, "addEventListener");
    const guard = new BeforeUnloadGuard(window);
    guard.update(true);
    guard.update(true);
    expect(add.mock.calls.filter(([t]) => t === "beforeunload")).toHaveLength(1);
    guard.update(false);
    add.mockRestore();
  });
});

describe("closing a tab", () => {
  const editor = (tabs: TabInfo[]) => ({ tabs: () => tabs, closeTab: vi.fn(() => true) });

  it("closes a clean tab without asking", () => {
    const e = editor([tab()]);
    const confirm = vi.fn(() => false);
    expect(closeTabConfirmed(e, 0, confirm)).toBe(true);
    expect(confirm).not.toHaveBeenCalled();
    expect(e.closeTab).toHaveBeenCalledWith(0);
  });

  it("asks for a dirty tab and keeps it when declined", () => {
    const e = editor([tab({ dirty: true, title: "fig" })]);
    const confirm = vi.fn(() => false);
    expect(closeTabConfirmed(e, 0, confirm)).toBe(false);
    expect(confirm).toHaveBeenCalledOnce();
    expect(String(confirm.mock.calls[0][0])).toContain("fig");
    expect(e.closeTab).not.toHaveBeenCalled();
  });

  it("closes a dirty tab once confirmed", () => {
    const e = editor([tab({ dirty: true })]);
    expect(closeTabConfirmed(e, 0, () => true)).toBe(true);
    expect(e.closeTab).toHaveBeenCalledWith(0);
  });
});

describe("tab strip", () => {
  it("draws the tabs, the Start page tab and +, and reports clicks", () => {
    const el = document.createElement("div");
    const h = { onSwitch: vi.fn(), onClose: vi.fn(), onNew: vi.fn(), onCloseStart: vi.fn() };
    renderTabs(el, [tab({ dirty: true, title: "a" }), tab({ id: 2, title: "b", active: false })], true, h);
    expect(el.querySelectorAll(".tab")).toHaveLength(3);
    expect(el.querySelector(".tab-label")!.textContent).toBe("a *");
    (el.querySelectorAll(".tab-label")[1] as HTMLElement).click();
    expect(h.onSwitch).toHaveBeenCalledWith(1);
    (el.querySelectorAll(".tab-close")[0] as HTMLElement).click();
    expect(h.onClose).toHaveBeenCalledWith(0);
    (el.querySelector(".tab-new") as HTMLElement).click();
    expect(h.onNew).toHaveBeenCalled();
  });
});

describe("binding", () => {
  it("opens a PNG into a tab through the real wasm", () => {
    // vitest runs from web/
    initSync({ module: readFileSync("pkg/digiplot_wasm_bg.wasm") });
    const png = readFileSync("e2e/fixtures/curve.png");
    const editor = new Editor();
    editor.openImage("curve.png", new Uint8Array(png), 0);
    const tabs = editor.tabs() as TabInfo[];
    expect(tabs).toHaveLength(1);
    expect(closeTabConfirmed(editor, 0, () => true)).toBe(true);
    expect(editor.tabCount()).toBe(0);
  });
});
