import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { openPanel } from "./side";

// The golden fixture `format-1` of digiplot-core: a red curve rising from (20, 160) to the right
// edge of a 240x180 image, with the Calibration its Points were picked under.
const FIXTURE = path.resolve("../crates/digiplot-core/tests/fixtures/projects/format-1");
const IMAGE = path.join(FIXTURE, "project/image.png");
const project = JSON.parse(readFileSync(path.join(FIXTURE, "project/project.json"), "utf8"));

interface Scene {
  mode: string;
  view: { zoom: number; offsetX: number; offsetY: number };
  points: { x: number; y: number; dataset: number }[];
}
interface DatasetRow {
  name: string;
  colour: string;
  points: number;
  zones: number;
  metric: number;
  tolerance: number;
  active: boolean;
}
const scene = (page: Page): Promise<Scene> => page.evaluate(() => (window as any).__digiplot.scene());
const datasets = (page: Page): Promise<DatasetRow[]> => page.evaluate(() => (window as any).__digiplot.editor.datasets());
const zones = async (page: Page): Promise<number> => (await datasets(page)).find((d) => d.active)!.zones;

async function open(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForFunction(() => !!(window as any).__digiplot);
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await expect.poll(async () => (await scene(page))?.view.zoom ?? 0).toBeGreaterThan(0);
}

/** The page position of image pixel (ix, iy), through the scene's View. */
async function at(page: Page, ix: number, iy: number): Promise<[number, number]> {
  const box = (await page.getByTestId("canvas").boundingBox())!;
  const { view } = await scene(page);
  return [box.x + ix * view.zoom + view.offsetX, box.y + iy * view.zoom + view.offsetY];
}

async function click(page: Page, ix: number, iy: number): Promise<void> {
  const [x, y] = await at(page, ix, iy);
  await page.mouse.move(x, y);
  await page.mouse.click(x, y);
}

async function drag(page: Page, from: [number, number], to: [number, number]): Promise<void> {
  const [x0, y0] = await at(page, ...from);
  const [x1, y1] = await at(page, ...to);
  await page.mouse.move(x0, y0);
  await page.mouse.down();
  await page.mouse.move((x0 + x1) / 2, (y0 + y1) / 2, { steps: 4 });
  await page.mouse.move(x1, y1, { steps: 4 });
  await page.mouse.up();
}

async function calibrate(page: Page): Promise<void> {
  const c = project.calibration;
  await page.getByTestId("snap").uncheck();
  await page.getByTestId("mode-calibrate").click();
  await page.getByTestId("cal-shared").check();
  await click(page, c.x1.px, c.x1.py);
  await click(page, c.x2.px, c.x2.py);
  await click(page, c.y2.px, c.y2.py);
  const values = [c.x1.value, c.x2.value, c.y1.value, c.y2.value].map(String);
  for (const [i, name] of ["X1", "X2", "Y1", "Y2"].entries()) {
    await page.getByTestId(`cal-${name}`).fill(values[i]);
  }
  await page.getByTestId("cal-apply").click();
  await expect(page.getByTestId("cal-status")).toHaveText("Complete.");
  await openPanel(page, "datasets");
}

async function addRedDataset(page: Page): Promise<void> {
  await openPanel(page, "datasets");
  await page.getByTestId("dataset-new-name").fill("red");
  await page.getByTestId("dataset-add").click();
  await expect(page.getByTestId("dataset").first()).toContainText("red");
  // The fixture's own Dataset colour is outside the tolerance of the drawn curve (ticket 06): the
  // user picks the Image colour that is the curve's, the reddest one the panel offers.
  const reddest = await page.evaluate(() => {
    const c: number[] = Array.from((window as any).__digiplot.editor.imageColours());
    let best = 0;
    for (let i = 0; i + 2 < c.length; i += 3) {
      if (c[i] - (c[i + 1] + c[i + 2]) / 2 > c[best * 3] - (c[best * 3 + 1] + c[best * 3 + 2]) / 2) best = i / 3;
    }
    return best;
  });
  await page.getByTestId(`image-colour-${reddest}`).click();
}

/** The canvas pixel at image pixel (ix, iy), as [r, g, b], in device pixels. */
async function shown(page: Page, ix: number, iy: number): Promise<number[]> {
  const { view } = await scene(page);
  return page.evaluate(
    ([sx, sy]) => {
      const c = document.querySelector("canvas")!;
      const dpr = window.devicePixelRatio || 1;
      return Array.from(c.getContext("2d")!.getImageData(Math.round(sx * dpr), Math.round(sy * dpr), 1, 1).data).slice(0, 3);
    },
    [ix * view.zoom + view.offsetX, iy * view.zoom + view.offsetY],
  );
}

const traced = (page: Page) => expect(page.getByTestId("status")).toContainText("traced the line");

test("zones limit Auto-trace to the include zone; each zone and the trace are one undo step", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await addRedDataset(page);

  // Include: a rectangle over the middle of the plot. Exclude: a brush stroke across its right part.
  await page.getByTestId("zone-include").click();
  await page.getByTestId("zone-shape-rect").click();
  await drag(page, [30, 10], [175, 165]);
  expect(await zones(page)).toBe(1);
  await page.getByTestId("zone-exclude").click();
  await page.getByTestId("zone-shape-brush").click();
  await page.getByTestId("zone-radius").fill("20");
  await drag(page, [150, 30], [150, 150]);
  expect(await zones(page)).toBe(2);
  await expect(page.getByTestId("zone-info")).toContainText("2 zone stamps on red");

  // The overlay: green inside the include zone, red where the brush excluded.
  await expect.poll(async () => (await shown(page, 60, 40))[1] - (await shown(page, 60, 40))[0]).toBeGreaterThan(0);
  const [er, eg] = await shown(page, 150, 40);
  expect(er).toBeGreaterThan(eg);

  await page.getByTestId("mode-pick").click();
  await page.getByTestId("trace-run").click();
  await traced(page);
  await expect(page.getByTestId("status")).toContainText("limited by its 2 trace zone stamps");
  const points = (await scene(page)).points;
  expect(points.length).toBeGreaterThanOrEqual(5);
  for (const p of points) {
    expect(p.x).toBeGreaterThanOrEqual(30 - 0.5);
    expect(p.x).toBeLessThanOrEqual(131);
    expect(p.y).toBeGreaterThanOrEqual(10);
    expect(p.y).toBeLessThanOrEqual(165);
  }
  expect((await datasets(page))[0].points).toBe(points.length);

  // One undo step takes all the Points away and leaves both zones.
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  expect((await scene(page)).points).toHaveLength(0);
  expect(await zones(page)).toBe(2);
  await page.getByRole("button", { name: "Redo", exact: true }).click();
  expect((await scene(page)).points).toHaveLength(points.length);
  await page.keyboard.press("Control+z");
  expect((await scene(page)).points).toHaveLength(0);

  // Each zone was one step: the brush stroke, then the rectangle.
  await page.keyboard.press("Control+z");
  expect(await zones(page)).toBe(1);
  await page.keyboard.press("Control+z");
  expect(await zones(page)).toBe(0);

  // Redo brings both zones back.
  await page.keyboard.press("Control+y");
  await page.keyboard.press("Control+y");
  expect(await zones(page)).toBe(2);
});

test("in Zone mode Ctrl + drag paints exclude and Shift + drag erases, for that drag only", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await addRedDataset(page);
  await page.getByTestId("zone-include").click();
  await expect(page.getByTestId("zone-hint")).toHaveText("Drag: chosen brush · Ctrl: exclude · Shift: erase");
  await page.getByTestId("zone-radius").fill("20");
  const blank = await shown(page, 100, 45);

  // Ctrl: an exclude stamp (red overlay) although the chosen brush is Include.
  await page.keyboard.down("Control");
  await drag(page, [100, 30], [100, 60]);
  await page.keyboard.up("Control");
  expect(await zones(page)).toBe(1);
  await expect.poll(async () => (await shown(page, 100, 45))[0] - (await shown(page, 100, 45))[1]).toBeGreaterThan(0);

  // Shift: an erase stamp takes the overlay away; Shift wins over Ctrl.
  await page.keyboard.down("Control");
  await page.keyboard.down("Shift");
  await drag(page, [100, 30], [100, 60]);
  await page.keyboard.up("Shift");
  await page.keyboard.up("Control");
  expect(await zones(page)).toBe(2);
  await expect.poll(() => shown(page, 100, 45)).toEqual(blank);

  // The rectangle takes the override too, captured at the press.
  await page.getByTestId("zone-shape-rect").click();
  await page.keyboard.down("Control");
  await drag(page, [150, 20], [200, 60]);
  await page.keyboard.up("Control");
  expect(await zones(page)).toBe(3);
  await expect.poll(async () => (await shown(page, 175, 40))[0] - (await shown(page, 175, 40))[1]).toBeGreaterThan(0);

  // The panel's brush did not change: a plain drag still includes (green overlay).
  await expect(page.getByTestId("zone-include")).toHaveClass(/active/);
  await drag(page, [40, 100], [90, 140]);
  expect(await zones(page)).toBe(4);
  await expect.poll(async () => (await shown(page, 65, 120))[1] - (await shown(page, 65, 120))[0]).toBeGreaterThan(0);
});

test("without zones the trace covers the whole curve; Clear zones is one undo step", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await addRedDataset(page);
  await page.getByTestId("trace-run").click();
  await traced(page);
  const xs = (await scene(page)).points.map((p) => p.x);
  expect(Math.max(...xs)).toBeGreaterThan(200);
  expect(Math.min(...xs)).toBeLessThan(30);

  await page.getByTestId("zone-include").click();
  await page.getByTestId("zone-shape-circle").click();
  await drag(page, [60, 140], [100, 140]);
  await page.getByTestId("zone-erase").click();
  await page.getByTestId("zone-shape-rect").click();
  await drag(page, [70, 100], [90, 160]);
  expect(await zones(page)).toBe(2);
  await page.getByTestId("zone-clear").click();
  expect(await zones(page)).toBe(0);
  await expect(page.getByTestId("zone-clear")).toBeDisabled();
  await page.keyboard.press("Control+z");
  expect(await zones(page)).toBe(2);
  await page.keyboard.press("Control+z");
  expect(await zones(page)).toBe(1);
  await page.keyboard.press("Control+z");
  expect(await zones(page)).toBe(0);

  // A dataset that has Points asks before a new trace replaces them.
  let asked = "";
  page.once("dialog", (d) => {
    asked = d.message();
    void d.dismiss();
  });
  await page.getByTestId("trace-run").click();
  await expect.poll(() => asked).toContain("Replace?");
  expect((await scene(page)).points.length).toBeGreaterThan(5);
});

test("the panel starts with the desktop's defaults and offers the Image colours", async ({ page }) => {
  await open(page);
  await addRedDataset(page);
  await expect(page.getByTestId("trace-kind")).toHaveValue("0"); // Line
  await expect(page.getByTestId("trace-n")).toHaveValue("20");
  await expect(page.getByTestId("trace-sampling")).toHaveValue("0"); // Along curve
  await expect(page.getByTestId("trace-follow")).toBeChecked();
  await expect(page.getByTestId("trace-metric")).toHaveValue("0"); // delta E
  await expect(page.getByTestId("trace-tolerance")).toHaveValue("10");

  await page.getByTestId("trace-metric").selectOption("1");
  const rows = await datasets(page);
  expect(rows[0].metric).toBe(1);
  expect(rows[0].tolerance).toBe(60); // RGB's own default
  await expect(page.getByTestId("trace-tolerance")).toHaveValue("60");
  await page.getByTestId("trace-tolerance").fill("75");
  expect((await datasets(page))[0].tolerance).toBe(75);

  // The Image colours of the region, as the binding lists them; a click gives one to the Dataset.
  const count = (await page.evaluate(() => (window as any).__digiplot.editor.imageColours().length)) / 3;
  expect(count).toBeGreaterThan(0);
  await expect(page.getByTestId("image-colours").locator("button")).toHaveCount(count);
  const first = page.getByTestId("image-colour-0");
  const hex = await first.getAttribute("title");
  await first.click();
  expect((await datasets(page))[0].colour).toBe(hex);
});

test("a trace the core refuses is reported and leaves the page usable", async ({ page }) => {
  await open(page); // no Calibration: a Line cannot be traced
  await addRedDataset(page);
  await page.getByTestId("trace-run").click();
  await expect(page.getByTestId("status")).toHaveClass(/error/);
  await expect(page.getByTestId("status")).toContainText(/alibrat/);
  await expect(page.locator(".workspace")).not.toHaveAttribute("inert", "");
  expect((await scene(page)).points).toHaveLength(0);
  await page.getByTestId("trace-n").fill("x");
  await page.getByTestId("trace-run").click();
  await expect(page.getByTestId("status")).toContainText("N must be a whole number");
});

test("a file dropped during a trace is ignored and the Points go to the traced Dataset", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await addRedDataset(page);
  // The click starts the trace (which freezes the page) and the drop follows in the same task.
  await page.evaluate(() => {
    const hook = (window as any).__digiplot;
    const dt = new DataTransfer();
    dt.items.add(new File([hook.editor.imageBytes()], "dropped.png", { type: "image/png" }));
    (document.querySelector('[data-testid="trace-run"]') as HTMLButtonElement).click();
    window.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: dt }));
  });
  await traced(page);
  await expect(page.locator(".workspace")).not.toHaveAttribute("inert", "");
  await expect(page.getByTestId("tab")).toHaveCount(1);
  expect((await datasets(page))[0].points).toBeGreaterThanOrEqual(5);
  expect((await scene(page)).points.length).toBeGreaterThanOrEqual(5);
});
