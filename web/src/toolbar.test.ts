// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { ICONS, Toolbar, type SnapState, type ToolbarActions, type ToolbarState } from "./toolbar";

const OPEN: ToolbarState = { open: true, canUndo: true, canRedo: true, mode: "pick" };
const SNAP_ON: SnapState = { snap: true, snapGrid: true, snapLines: false, snapMarkers: true };
const CLOSED: ToolbarState = { open: false, canUndo: false, canRedo: false, mode: "" };
const OPTIONS = ["snap-grid", "snap-lines", "snap-markers"];

function make(state: ToolbarState = OPEN, snap: SnapState = SNAP_ON) {
  const actions = {
    undo: vi.fn(),
    redo: vi.fn(),
    setMode: vi.fn(),
    save: vi.fn(),
    setSnap: vi.fn(),
    setSnapOption: vi.fn(),
  } satisfies ToolbarActions;
  const toolbar = new Toolbar(actions);
  document.body.append(toolbar.element);
  toolbar.update(state);
  toolbar.syncSnap(snap);
  return { toolbar, actions };
}
const q = (toolbar: Toolbar, testid: string) => toolbar.element.querySelector<HTMLElement>(`[data-testid="${testid}"]`)!;
const box = (toolbar: Toolbar, testid: string) => q(toolbar, testid) as HTMLInputElement;
const popover = (toolbar: Toolbar) => q(toolbar, "snap-popover");
const escape = () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));

afterEach(() => {
  document.body.replaceChildren();
});

describe("Toolbar", () => {
  it("has the buttons in order, each with its tooltip (name and shortcut)", () => {
    const { toolbar } = make();
    const buttons = Array.from(toolbar.element.querySelectorAll<HTMLButtonElement>("button"));
    expect(buttons.map((b) => b.dataset.testid)).toEqual([
      "undo",
      "redo",
      "mode-calibrate",
      "mode-navigate",
      "mode-pick",
      "mode-marker",
      "mode-zone",
      "snap",
      "snap-menu",
      "save",
    ]);
    const tips = Object.fromEntries(buttons.map((b) => [b.dataset.testid, b.title]));
    expect(tips.undo).toBe("Undo (Ctrl+Z)");
    expect(tips.redo).toBe("Redo (Ctrl+Y)");
    expect(tips.save).toBe("Save (Ctrl+S)");
    // The modes have no keyboard shortcut: their tooltip is the name.
    expect(tips["mode-calibrate"]).toBe("Calibrate");
    expect(tips["mode-navigate"]).toBe("Navigate");
    expect(tips["mode-pick"]).toBe("Pick");
    expect(tips["mode-marker"]).toBe("Marker");
    expect(tips["mode-zone"]).toBe("Zone");
    expect(tips.snap).toMatch(/^Snap: .*hold Alt to place freely/);
    expect(tips["snap-menu"]).toMatch(/^Snap options/);
    // Undo, Redo and Save are icons only (the name stays as the accessible name); the modes show a label.
    for (const id of ["undo", "redo", "save"]) expect(q(toolbar, id).textContent!.trim()).toBe("");
    expect(q(toolbar, "mode-zone").textContent!.trim()).toBe("Zone");
    expect(q(toolbar, "undo").getAttribute("aria-label")).toBe("Undo");
    for (const b of buttons) expect(b.querySelector("svg")).not.toBeNull();
  });

  it("marks the active mode and disables what the Project cannot do", () => {
    const { toolbar } = make();
    const active = Array.from(toolbar.element.querySelectorAll<HTMLElement>("button.active")).map((b) => b.dataset.testid);
    // The pressed magnet shares the look of the active mode.
    expect(active).toEqual(["mode-pick", "snap"]);
    toolbar.update({ open: true, canUndo: false, canRedo: true, mode: "zone" });
    expect(q(toolbar, "mode-pick").classList.contains("active")).toBe(false);
    expect(q(toolbar, "mode-zone").classList.contains("active")).toBe(true);
    expect((q(toolbar, "undo") as HTMLButtonElement).disabled).toBe(true);
    expect((q(toolbar, "redo") as HTMLButtonElement).disabled).toBe(false);
    toolbar.update(CLOSED);
    for (const b of toolbar.element.querySelectorAll("button")) expect(b.disabled).toBe(true);
  });

  it("runs the actions of its buttons", () => {
    const { toolbar, actions } = make();
    q(toolbar, "undo").click();
    q(toolbar, "redo").click();
    q(toolbar, "mode-marker").click();
    q(toolbar, "save").click();
    expect(actions.undo).toHaveBeenCalledOnce();
    expect(actions.redo).toHaveBeenCalledOnce();
    expect(actions.setMode).toHaveBeenCalledWith("marker");
    expect(actions.save).toHaveBeenCalledOnce();
  });

  it("toggles Snap with the magnet and shows it pressed", () => {
    const { toolbar, actions } = make();
    expect(q(toolbar, "snap").getAttribute("aria-pressed")).toBe("true");
    q(toolbar, "snap").click();
    expect(actions.setSnap).toHaveBeenCalledWith(false);
    toolbar.syncSnap({ ...SNAP_ON, snap: false });
    expect(q(toolbar, "snap").getAttribute("aria-pressed")).toBe("false");
    q(toolbar, "snap").click();
    expect(actions.setSnap).toHaveBeenLastCalledWith(true);
  });

  it("opens the Snap popover with the chevron, closes it on an outside click or Escape", () => {
    const { toolbar } = make();
    expect(popover(toolbar).hidden).toBe(true);
    q(toolbar, "snap-menu").click();
    expect(popover(toolbar).hidden).toBe(false);
    expect(q(toolbar, "snap-menu").getAttribute("aria-expanded")).toBe("true");
    // A press inside the popover keeps it open; one outside closes it.
    popover(toolbar).dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(popover(toolbar).hidden).toBe(false);
    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(popover(toolbar).hidden).toBe(true);

    q(toolbar, "snap-menu").click();
    escape();
    expect(popover(toolbar).hidden).toBe(true);
    expect(q(toolbar, "snap-menu").getAttribute("aria-expanded")).toBe("false");
  });

  it("keeps Escape from the page only while the popover is open", () => {
    const { toolbar } = make();
    const reached = vi.fn();
    window.addEventListener("keydown", reached);
    try {
      q(toolbar, "snap-menu").click();
      escape();
      expect(reached).not.toHaveBeenCalled();
      escape(); // closed now: the page's own Escape works again
      expect(reached).toHaveBeenCalledOnce();
    } finally {
      window.removeEventListener("keydown", reached);
    }
  });

  it("shows the Grid / Lines / Markers settings, greyed out while Snap is off", () => {
    const { toolbar, actions } = make();
    expect(OPTIONS.map((id) => box(toolbar, id).checked)).toEqual([true, false, true]);
    for (const id of OPTIONS) expect(box(toolbar, id).disabled).toBe(false);

    box(toolbar, "snap-lines").checked = true;
    box(toolbar, "snap-lines").dispatchEvent(new Event("change"));
    expect(actions.setSnapOption).toHaveBeenCalledWith("snapLines", true);

    // The page stores the change and syncs back: the boxes follow the settings, not the clicks.
    toolbar.syncSnap({ snap: false, snapGrid: false, snapLines: true, snapMarkers: false });
    expect(OPTIONS.map((id) => box(toolbar, id).checked)).toEqual([false, true, false]);
    for (const id of OPTIONS) expect(box(toolbar, id).disabled).toBe(true);
    expect(popover(toolbar).classList.contains("snap-off")).toBe(true);
    toolbar.syncSnap(SNAP_ON);
    for (const id of OPTIONS) expect(box(toolbar, id).disabled).toBe(false);
    expect(popover(toolbar).classList.contains("snap-off")).toBe(false);
  });

  it("closes the popover when no Project is shown", () => {
    const { toolbar } = make();
    q(toolbar, "snap-menu").click();
    toolbar.update(CLOSED);
    expect(popover(toolbar).hidden).toBe(true);
  });
});

describe("icons", () => {
  it("are the ten of assets/icons, stroked with currentColor so the theme colours them", () => {
    expect(Object.keys(ICONS).sort()).toEqual(
      ["calibrate", "chevronDown", "magnet", "marker", "navigate", "pick", "redo", "save", "undo", "zone"].sort(),
    );
    for (const [name, svg] of Object.entries(ICONS)) {
      expect(svg, name).toContain('stroke="currentColor"');
      expect(svg, name).toContain('fill="none"');
      // No colour of its own: a hex or named stroke/fill would ignore the theme.
      expect(svg, name).not.toMatch(/(?:stroke|fill)="(?!none|currentColor)/);
    }
  });
});
