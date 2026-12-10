// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { afterClick, afterMode, SideBar, SIDE_ITEMS, STARTUP, type SidePanelId } from "./side-bar";

const groups = (): Record<SidePanelId, HTMLElement[]> => ({
  project: [document.createElement("section")],
  calibration: [document.createElement("section")],
  datasets: [document.createElement("section")],
  metadata: [document.createElement("section")],
  export: [document.createElement("section")],
});
const visible = (bar: SideBar) => SIDE_ITEMS.filter((i) => !bar.panel.querySelector<HTMLElement>(`[data-testid="group-${i.id}"]`)!.hidden).map((i) => i.id);
const button = (bar: SideBar, id: string) => bar.element.querySelector<HTMLButtonElement>(`[data-testid="side-${id}"]`)!;

describe("side bar rules", () => {
  it("has the desktop's five items, glyphs and startup", () => {
    expect(SIDE_ITEMS.map((i) => i.glyph).join("")).toBe("▣✛◉ⓘ⇩");
    expect(SIDE_ITEMS.map((i) => i.name)).toEqual(["Project", "Calibration", "Datasets", "Metadata", "Export"]);
    expect(STARTUP).toBe("calibration");
  });
  it("shows the clicked item, and closes on the active one", () => {
    expect(afterClick("calibration", "datasets")).toBe("datasets");
    expect(afterClick("datasets", "datasets")).toBeNull();
    expect(afterClick(null, "export")).toBe("export");
  });
  it("opens Calibration on entering Calibrate mode only", () => {
    expect(afterMode("datasets", "navigate", "calibrate")).toBe("calibration");
    expect(afterMode(null, "navigate", "calibrate")).toBe("calibration");
    expect(afterMode("datasets", "calibrate", "calibrate")).toBe("datasets");
    expect(afterMode("datasets", "calibrate", "pick")).toBe("datasets");
  });
});

describe("SideBar", () => {
  it("starts on the startup group, shows one group at a time, and toggles closed", () => {
    const bar = new SideBar(groups());
    expect(visible(bar)).toEqual(["calibration"]);
    button(bar, "datasets").click();
    expect(visible(bar)).toEqual(["datasets"]);
    expect(bar.panel.hidden).toBe(false);
    button(bar, "datasets").click();
    expect(visible(bar)).toEqual([]);
    expect(bar.panel.hidden).toBe(true);
    button(bar, "export").click();
    expect(visible(bar)).toEqual(["export"]);
    expect(bar.panel.hidden).toBe(false);
  });
  it("opens Calibration when Calibrate mode is entered", () => {
    const bar = new SideBar(groups());
    bar.setMode("navigate");
    button(bar, "metadata").click();
    bar.setMode("calibrate");
    expect(visible(bar)).toEqual(["calibration"]);
    button(bar, "calibration").click(); // closed by the user
    bar.setMode("calibrate"); // still in Calibrate: stays closed
    expect(visible(bar)).toEqual([]);
  });
});
