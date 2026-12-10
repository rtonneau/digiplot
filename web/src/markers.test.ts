// @vitest-environment jsdom
// The Markers view and the Points | Markers toggle, over the real binding.
import { readFileSync } from "node:fs";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor, initSync } from "../pkg/digiplot_wasm.js";
import { MarkersView, type MarkersInfo } from "./markers";
import { PointsTable } from "./points-table";

// Five open rings, at (80,70) (180,110) (280,150) (130,220) (330,230), in #e6194b.
const FIXTURE = "e2e/fixtures/markers.png";

beforeAll(() => {
  // vitest runs from web/
  initSync({ module: readFileSync("pkg/digiplot_wasm_bg.wasm") });
});

function editorWithDataset(): Editor {
  const editor = new Editor();
  editor.setViewport(800, 600);
  editor.openImage("markers.png", new Uint8Array(readFileSync(FIXTURE)), 0);
  expect(editor.addDataset("OH")).toBe(true);
  expect(editor.setColourHex("#e6194b")).toBe(true);
  return editor;
}

const rows = (el: HTMLElement) => Array.from(el.querySelectorAll<HTMLElement>('[data-testid="marker-row"]'));
const button = (el: HTMLElement, id: string) => el.querySelector<HTMLButtonElement>(`[data-testid="${id}"]`)!;
const panel = (editor: Editor) => editor.markers() as MarkersInfo;

describe("Markers view", () => {
  let editor: Editor;
  let onChange: ReturnType<typeof vi.fn>;
  let view: MarkersView;

  beforeEach(() => {
    editor = editorWithDataset();
    onChange = vi.fn();
    view = new MarkersView(editor, onChange);
    view.update();
  });

  it("starts empty: only Detect is available", () => {
    expect(view.element.querySelector('[data-testid="markers-title"]')!.textContent).toBe("Markers of OH (0)");
    expect(rows(view.element)).toHaveLength(0);
    expect(button(view.element, "marker-detect").disabled).toBe(false);
    expect(button(view.element, "markers-add").textContent).toBe("Add as Points");
    expect(button(view.element, "markers-add").disabled).toBe(true);
    expect(button(view.element, "marker-remove").disabled).toBe(true);
  });

  it("has nothing to do without a Dataset", () => {
    const bare = new Editor();
    bare.setViewport(800, 600);
    bare.openImage("markers.png", new Uint8Array(readFileSync(FIXTURE)), 0);
    const v = new MarkersView(bare, () => {});
    v.update();
    expect(v.element.querySelector('[data-testid="markers-title"]')!.textContent).toBe("Markers (no Dataset yet)");
    expect(button(v.element, "marker-detect").disabled).toBe(true);
  });

  it("Detect lists the rings with their kind, and the Add button says what it adds", () => {
    button(view.element, "marker-detect").click();
    expect(onChange).toHaveBeenCalledTimes(1);
    view.update();
    expect(view.element.querySelector('[data-testid="markers-title"]')!.textContent).toBe("Markers of OH (5)");
    const r = rows(view.element);
    expect(r).toHaveLength(5);
    // Top to bottom; no Calibration yet, so no values.
    expect(Array.from(r[0].children).map((td) => td.textContent)).toEqual(["1", "—", "—", "detected"]);
    expect(r.every((tr) => tr.dataset.kind === "detected")).toBe(true);
    expect(button(view.element, "markers-add").textContent).toBe("Add all 5 as Points");
    expect(button(view.element, "markers-add").disabled).toBe(false);
    // The canvas gets the same markers.
    expect((editor.scene() as { markers: unknown[] }).markers).toHaveLength(5);
  });

  it("a click selects a row, Ctrl+click toggles one, and the Add and Remove buttons follow", () => {
    button(view.element, "marker-detect").click();
    view.update();
    rows(view.element)[1].click();
    view.update();
    expect(rows(view.element).map((tr) => tr.classList.contains("selected"))).toEqual([false, true, false, false, false]);
    expect(button(view.element, "markers-add").textContent).toBe("Add 1 selected as Points");
    expect(button(view.element, "marker-remove").disabled).toBe(false);
    rows(view.element)[3].dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
    view.update();
    expect(rows(view.element).map((tr) => tr.classList.contains("selected"))).toEqual([false, true, false, true, false]);
    expect(button(view.element, "markers-add").textContent).toBe("Add 2 selected as Points");
    rows(view.element)[1].dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
    view.update();
    expect(rows(view.element).map((tr) => tr.classList.contains("selected"))).toEqual([false, false, false, true, false]);
    // The click centred the view on the last selected marker.
    const sel = (editor.scene() as { markers: { x: number; y: number; selected: boolean }[]; view: { zoom: number; offsetX: number; offsetY: number } });
    const m = sel.markers.find((k) => k.selected)!;
    expect(m.x * sel.view.zoom + sel.view.offsetX).toBeCloseTo(400, 6);
    expect(m.y * sel.view.zoom + sel.view.offsetY).toBeCloseTo(300, 6);
  });

  it("Add as Points adds the selected markers, else all, and Remove takes the selected out", () => {
    button(view.element, "marker-detect").click();
    view.update();
    rows(view.element)[0].click();
    rows(view.element)[2].dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
    view.update();
    button(view.element, "markers-add").click();
    view.update();
    expect((editor.scene() as { points: unknown[] }).points).toHaveLength(2);
    // Remove the two selected: three rings are left, nothing selected.
    button(view.element, "marker-remove").click();
    view.update();
    expect(rows(view.element)).toHaveLength(3);
    expect(button(view.element, "marker-remove").disabled).toBe(true);
    expect(button(view.element, "markers-add").textContent).toBe("Add all 3 as Points");
    // Each is one undo step: Undo brings the second removed ring back, then the first.
    expect(editor.undo()).toBe(true);
    view.update();
    expect(rows(view.element)).toHaveLength(4);
    expect(editor.undo()).toBe(true);
    view.update();
    expect(rows(view.element)).toHaveLength(5);
  });

  it("a boxed marker is listed after the detected ones, as boxed", () => {
    button(view.element, "marker-detect").click();
    view.update();
    rows(view.element)[0].click();
    view.update();
    button(view.element, "marker-remove").click();
    view.update();
    expect(rows(view.element)).toHaveLength(4);
    // A box round the ring at (80, 70) puts it back, as a boxed marker, selected.
    expect(editor.addMarker(60, 50, 40, 40)).toBe(true);
    view.update();
    const r = rows(view.element);
    expect(r).toHaveLength(5);
    expect(r[4].dataset.kind).toBe("boxed");
    expect(r[4].classList.contains("selected")).toBe(true);
    expect(r[4].lastElementChild!.textContent).toBe("boxed");
  });
});

describe("Points | Markers toggle", () => {
  it("shows one view at a time and Marker mode switches to the Markers view", () => {
    const editor = editorWithDataset();
    const table = new PointsTable(editor, () => table.update());
    table.update();
    const pointsView = table.element.querySelector<HTMLElement>('[data-testid="points-view"]')!;
    const markersView = table.element.querySelector<HTMLElement>('[data-testid="markers-view"]')!;
    const toPoints = button(table.element, "view-points");
    const toMarkers = button(table.element, "view-markers");
    expect([pointsView.hidden, markersView.hidden]).toEqual([false, true]);
    expect(toPoints.getAttribute("aria-pressed")).toBe("true");
    toMarkers.click();
    expect([pointsView.hidden, markersView.hidden]).toEqual([true, false]);
    expect(toMarkers.getAttribute("aria-pressed")).toBe("true");
    expect(toMarkers.classList.contains("active")).toBe(true);
    // The Markers view works inside the panel.
    button(table.element, "marker-detect").click();
    expect(rows(table.element)).toHaveLength(5);
    toPoints.click();
    expect([pointsView.hidden, markersView.hidden]).toEqual([false, true]);
    // Marker mode shows the Markers view by itself.
    editor.setMode("marker");
    table.update();
    expect([pointsView.hidden, markersView.hidden]).toEqual([true, false]);
  });
});
