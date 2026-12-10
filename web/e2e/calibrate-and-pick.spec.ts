import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { openPanel, openSnapMenu, setSnap } from "./side";

// The golden fixture `format-1` of digiplot-core: its image, its Calibration pixels and values and
// its Points (project.json), and the WebPlotDigitizer JSON the Export must give for them.
const FIXTURE = path.resolve("../crates/digiplot-core/tests/fixtures/projects/format-1");
const IMAGE = path.join(FIXTURE, "project/image.png");
const project = JSON.parse(readFileSync(path.join(FIXTURE, "project/project.json"), "utf8"));
const golden = readFileSync(path.join(FIXTURE, "golden/fig-1.wpd.json"));

interface Scene {
  mode: string;
  view: { zoom: number; offsetX: number; offsetY: number };
  crosses: { x: number; y: number; tag: string; pending: boolean }[];
  points: { x: number; y: number; dataset: number; index: number; colour: string; selected: boolean }[];
}
/** What the canvas draws of a Project: the Points and Calibration crosses (not the pointer or selection). */
async function drawn(page: Page): Promise<unknown> {
  const sc = await scene(page);
  return {
    crosses: sc.crosses,
    points: sc.points.map(({ selected: _s, ...p }) => p),
    view: sc.view,
  };
}

const scene = (page: Page): Promise<Scene> => page.evaluate(() => window.__digiplot.scene());

// The Points of the fixture sit on quarter pixels. At zoom 4 (and a whole-pixel offset) every one
// of them is a whole screen pixel, so a real mouse reaches it exactly in every engine, whatever
// the engine does with fractional coordinates.
const ZOOM = 4;
const FIT_MARGIN = 12; // View::fit: free space on each side, screen pixels
const SIDE_WIDTH = 364; // the side panel and the side bar, see style.css

/**
 * Resize the window and wait until the canvas follows. The canvas takes its size from a
 * ResizeObserver, which runs in a later frame than the resize; measuring before then sees the old
 * size and makes the sizing loop below overshoot.
 */
async function resize(page: Page, size: { width: number; height: number }): Promise<void> {
  await page.setViewportSize(size);
  await page.evaluate(
    () => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
  );
}

async function open(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForFunction(() => !!window.__digiplot);
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await expect.poll(async () => (await scene(page))?.view.zoom ?? 0).toBeGreaterThan(0);
  // Size the window so that the fit zoom is exactly ZOOM and the image offset is whole pixels.
  const w = project.image_width * ZOOM + 2 * FIT_MARGIN;
  const h = project.image_height * ZOOM + 2 * FIT_MARGIN + 40;
  await resize(page, { width: SIDE_WIDTH + w, height: 900 });
  for (let i = 0; i < 4; i++) {
    const box = (await page.getByTestId("canvas").boundingBox())!;
    const dw = w - box.width;
    const dh = box.height - h;
    if (dw === 0 && dh >= 0 && Math.round(box.y) === box.y && (box.height - project.image_height * ZOOM) % 2 === 0) break;
    const size = page.viewportSize()!;
    await resize(page, {
      width: size.width + dw,
      height: size.height + (dh < 0 ? -dh : (box.height - project.image_height * ZOOM) % 2),
    });
  }
  await expect.poll(async () => (await scene(page))?.view.zoom ?? 0).toBe(ZOOM);
  const view = (await scene(page)).view;
  expect(Number.isInteger(view.offsetX) && Number.isInteger(view.offsetY)).toBe(true);
}

/** The page position of image pixel (ix, iy), through the scene's View. */
async function at(page: Page, ix: number, iy: number): Promise<[number, number]> {
  const box = (await page.getByTestId("canvas").boundingBox())!;
  const { view } = await scene(page);
  return [box.x + ix * view.zoom + view.offsetX, box.y + iy * view.zoom + view.offsetY];
}

async function click(page: Page, ix: number, iy: number, button: "left" | "right" = "left"): Promise<void> {
  const [x, y] = await at(page, ix, iy);
  await page.mouse.move(x, y);
  await page.mouse.click(x, y, { button });
}

async function calibrate(page: Page): Promise<void> {
  const c = project.calibration;
  await setSnap(page, false);
  await page.getByTestId("mode-calibrate").click();
  await page.getByTestId("cal-shared").check();
  // Shared origin: X1/Y1, X2, Y2 are three clicks.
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

// Snap is off here (calibrate() turns it off): the Dataset has no colour, so a snapped click would be refused.
async function pick(page: Page, count = project.datasets[0].points.length): Promise<void> {
  await page.getByTestId("mode-pick").click();
  for (const p of project.datasets[0].points.slice(0, count)) await click(page, p.px, p.py);
}

test("calibrate, pick and download the WPD JSON byte for byte", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await pick(page);
  expect((await scene(page)).points).toHaveLength(5);

  const d = project.datasets[0];
  await page.getByTestId("dataset-name").fill(d.name);
  await page.getByTestId("dataset-name").press("Enter");
  const hex = "#" + d.colour.map((v: number) => v.toString(16).padStart(2, "0")).join("");
  await page.getByTestId("dataset-colour").fill(hex);
  await page.getByTestId("dataset-colour").press("Enter");
  await expect(page.getByTestId("dataset").first()).toContainText(d.name);

  await openPanel(page, "export");
  const downloading = page.waitForEvent("download");
  await page.getByTestId("export-json").click();
  const download = await downloading;
  const file = await download.path();
  expect(readFileSync(file).equals(golden)).toBe(true);
});

test("undo and redo of one Point round-trip the scene; the table and readout show values", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await pick(page, 3);
  const rows = page.getByTestId("point-row");
  await expect(rows).toHaveCount(3);
  // Computed values: the first Point is at x = 11.11 in the golden export.
  await expect(rows.first()).toContainText("11.11");

  const before = await drawn(page);
  await click(page, 160, 80.75);
  expect((await scene(page)).points).toHaveLength(4);
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  expect(await drawn(page)).toEqual(before);
  await page.getByRole("button", { name: "Redo", exact: true }).click();
  expect((await scene(page)).points).toHaveLength(4);
  await page.keyboard.press("Control+z");
  expect(await drawn(page)).toEqual(before);
  await page.keyboard.press("Control+y");
  expect((await scene(page)).points).toHaveLength(4);
  await page.keyboard.press("Control+z");
  expect(await drawn(page)).toEqual(before);
  await page.keyboard.press("Control+Shift+z");
  expect((await scene(page)).points).toHaveLength(4);
  await page.keyboard.press("Control+z");
  expect(await drawn(page)).toEqual(before);

  // The cursor readout shows calibrated values (x 100 at pixel 200 on the x axis).
  const [x, y] = await at(page, 200, 160);
  await page.mouse.move(x, y);
  await expect(page.getByTestId("readout")).toHaveText("px 200, 160  x 100.0  y 0");
});

test("select, nudge, drag and delete a Point; datasets are added, recoloured and deleted", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await pick(page, 2);

  await click(page, 40, 150.5);
  await expect.poll(async () => (await scene(page)).points.filter((p) => p.selected).length).toBe(1);
  const start = (await scene(page)).points.find((p) => p.selected)!;
  await page.keyboard.press("ArrowRight");
  const nudged = (await scene(page)).points.find((p) => p.selected)!;
  // The arrow keys nudge by screen pixels: 1 pixel, 10 with Shift.
  expect(nudged.x - start.x).toBeCloseTo(1 / ZOOM, 6);
  await page.keyboard.press("Shift+ArrowDown");
  expect((await scene(page)).points.find((p) => p.selected)!.y - start.y).toBeCloseTo(10 / ZOOM, 6);

  const shifted = (await scene(page)).points.find((p) => p.selected)!;
  const [sx, sy] = await at(page, shifted.x, shifted.y);
  await page.mouse.move(sx, sy);
  await page.mouse.down();
  await page.mouse.move(sx + 30, sy + 20, { steps: 4 });
  await page.mouse.up();
  const dragged = (await scene(page)).points.find((p) => p.selected)!;
  expect(dragged.x).toBeGreaterThan(shifted.x + 1);

  await page.keyboard.press("Delete");
  expect((await scene(page)).points).toHaveLength(1);

  // A second Dataset: add, pick into it, choose a preset colour, make the first one active, delete.
  await page.getByTestId("dataset-add").click();
  await expect(page.getByTestId("status")).toContainText("must not be blank");
  await page.getByTestId("dataset-new-name").fill("OH");
  await page.getByTestId("dataset-add").click();
  await expect(page.getByTestId("dataset")).toHaveCount(2);
  await click(page, 120, 115);
  await page.locator('[data-testid^="swatch-"]').nth(2).click();
  const sets = await page.evaluate(() => (window as any).__digiplot.editor.datasets());
  expect(sets[1].points).toBe(1);
  expect(sets[1].colour).not.toBe(sets[0].colour);
  await page.getByTestId("dataset").first().getByRole("button").click();
  expect((await page.evaluate(() => (window as any).__digiplot.editor.datasets()))[0].active).toBe(true);
  await page.getByTestId("dataset-delete").click();
  await expect(page.getByTestId("dataset")).toHaveCount(1);
});

test("calibration: Esc steps back, Recalibrate, a cross drags, log axes, hints from core", async ({ page }) => {
  await open(page);
  await setSnap(page, false);
  await page.getByTestId("mode-calibrate").click();
  const hint = await page.evaluate(() => (window as any).__digiplot.editor.calibrateHint());
  await expect(page.getByTestId("hint")).toHaveText(hint);

  await click(page, 20, 160);
  await click(page, 200, 160);
  expect((await scene(page)).crosses).toHaveLength(2);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await scene(page)).crosses.length).toBe(1);

  await click(page, 200, 160);
  await click(page, 20, 160);
  await click(page, 20, 20);
  await page.getByTestId("cal-X1").fill("1");
  await page.getByTestId("cal-X2").fill("1000");
  await page.getByTestId("cal-Y1").fill("1");
  await page.getByTestId("cal-Y2").fill("100");
  await page.getByTestId("cal-xlog").check();
  await page.getByTestId("cal-apply").click();
  await expect(page.getByTestId("cal-status")).toHaveText("Complete.");
  expect(await page.evaluate(() => (window as any).__digiplot.editor.calibration().xLog)).toBe(true);

  // Drag the X2 cross (placed at 20,160 in this run); undo is one step.
  const crosses = (await scene(page)).crosses;
  const x2 = crosses.find((c) => c.tag.startsWith("X2"))!;
  const [px, py] = await at(page, x2.x, x2.y);
  await page.mouse.move(px, py);
  await page.mouse.down();
  await page.mouse.move(px, py - 30, { steps: 4 });
  await page.mouse.up();
  const moved = (await scene(page)).crosses.find((c) => c.tag.startsWith("X2"))!;
  expect(moved.y).toBeLessThan(x2.y - 1);

  await page.getByTestId("cal-recalibrate").click();
  await expect(page.getByTestId("cal-run")).toContainText("click X1");
  await page.getByTestId("cal-rotation").check();
  expect(await page.evaluate(() => (window as any).__digiplot.editor.calibration().rotationCorrection)).toBe(true);

  await page.getByTestId("mode-pick").click();
  await expect(page.getByTestId("hint")).toContainText("Pick: a click adds a Point");
});

test("the Loupe at 2x, 4x and 8x, and the help panel", async ({ page }) => {
  await open(page);
  await page.getByTestId("mode-pick").click();
  const [x, y] = await at(page, 100, 90);
  await page.mouse.move(x, y);
  const { zoom } = (await scene(page)).view;
  for (const factor of [2, 4, 8]) {
    await page.getByTestId("loupe-factor").selectOption(String(factor));
    await page.mouse.move(x + 1, y + 1);
    const loupe = await page.evaluate(() => (window as any).__digiplot.editor.loupe());
    expect(loupe.visible).toBe(true);
    expect(loupe.zoom).toBeCloseTo(zoom * factor, 6);
  }
  await page.getByTestId("loupe-factor").selectOption("0");
  await page.mouse.move(x, y);
  expect((await page.evaluate(() => (window as any).__digiplot.editor.loupe())).visible).toBe(false);

  await page.getByTestId("help").click();
  const shown = await page.getByTestId("help-table").locator("tr").count();
  const core = await page.evaluate(() => (window as any).__digiplot.editor.shortcutHelp().length);
  expect(shown).toBe(core);
  await expect(page.getByTestId("help-table")).toContainText("Ctrl+Z");
});

test("the Snap options: popover, Datasets group and Settings stay in sync, greyed out while Snap is off", async ({ page }) => {
  await open(page);
  await openPanel(page, "datasets");
  const magnet = page.getByTestId("snap");
  await setSnap(page, true);
  await expect(magnet).toHaveAttribute("aria-pressed", "true");
  await openSnapMenu(page);
  await expect(page.getByTestId("snap-grid")).toBeChecked();
  await expect(page.getByTestId("snap-lines")).not.toBeChecked();
  await expect(page.getByTestId("snap-markers")).toBeChecked();
  // The popover and the Datasets group show the same Lines and Markers, both ways.
  await expect(page.getByTestId("datasets-snap-lines")).not.toBeChecked();
  await expect(page.getByTestId("datasets-snap-markers")).toBeChecked();
  await page.getByTestId("snap-lines").check();
  await expect(page.getByTestId("datasets-snap-lines")).toBeChecked();
  await page.getByTestId("datasets-snap-markers").uncheck();
  await expect(page.getByTestId("snap-markers")).not.toBeChecked();
  await page.getByTestId("settings").click();
  await expect(page.getByTestId("setting-snap-lines")).toBeChecked();
  await expect(page.getByTestId("setting-snap-markers")).not.toBeChecked();
  await page.getByTestId("setting-snap-grid").uncheck();
  await page.getByTestId("settings-close").click();
  await expect(page.getByTestId("snap-grid")).not.toBeChecked();
  // Off: the boxes are greyed out in the popover and in the Datasets group.
  await setSnap(page, false);
  await expect(magnet).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByTestId("snap-lines")).toBeDisabled();
  await expect(page.getByTestId("datasets-snap-lines")).toBeDisabled();
  await setSnap(page, true);
  await expect(page.getByTestId("snap-lines")).toBeEnabled();
  await expect(page.getByTestId("datasets-snap-lines")).toBeEnabled();
  // Escape closes the popover, and so does a click outside it.
  await openSnapMenu(page);
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("snap-popover")).toBeHidden();
  await openSnapMenu(page);
  await page.getByTestId("canvas").click({ position: { x: 5, y: 5 } });
  await expect(page.getByTestId("snap-popover")).toBeHidden();
});

test("with Snap on a Pick click needs a match of the Dataset colour; Alt places freely", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await pick(page, 1); // the Dataset it creates has no colour yet
  expect((await scene(page)).points).toHaveLength(1);
  await setSnap(page, true);
  await click(page, 100, 100);
  expect((await scene(page)).points).toHaveLength(1);
  await expect(page.getByTestId("status")).toContainText("or hold Alt to place freely.");
  await expect(page.getByTestId("status")).toHaveClass(/error/);
  // Alt places the Point as clicked.
  await page.keyboard.down("Alt");
  await click(page, 100, 100);
  await page.keyboard.up("Alt");
  expect((await scene(page)).points).toHaveLength(2);
});

test("the Eyedropper reads the Dataset colour from a pixel; undo restores it", async ({ page }) => {
  await open(page);
  await calibrate(page);
  await pick(page, 1); // creates the Dataset, with no colour yet
  const button = page.getByTestId("dataset-eyedropper");
  await expect(button).toHaveText("Eyedropper");
  await page.getByTestId("dataset-colour").fill("#00ff00");
  await page.getByTestId("dataset-colour").press("Enter");
  const before = "#00ff00";
  // The fixture's curve is drawn in (200, 30, 30); pixel (124, 123) lies on it.
  const hex = "#c81e1e";
  expect(before).not.toBe(hex);

  await button.click();
  await expect(button).toHaveText("Cancel pick");
  await expect(button).toHaveClass(/active/);
  // Esc disarms it.
  await page.keyboard.press("Escape");
  await expect(button).toHaveText("Eyedropper");
  await button.click();
  // A click adds no Point; it reads the pixel and disarms.
  const count = (await scene(page)).points.length;
  await click(page, 124.5, 123.5);
  expect((await scene(page)).points).toHaveLength(count);
  await expect(button).toHaveText("Eyedropper");
  await expect(page.getByTestId("dataset-colour")).toHaveValue(hex);
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(page.getByTestId("dataset-colour")).toHaveValue(before);
});
