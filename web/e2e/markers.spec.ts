import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { openPanel } from "./side";

// 400 x 300, white, five open rings of #e6194b (radius 12, 2 px wide) centred on pixels (80,70)
// (180,110) (280,150) (130,220) (330,230): the marker centres are those plus 0.5.
const IMAGE = path.resolve("e2e/fixtures/markers.png");

interface Scene {
  view: { zoom: number; offsetX: number; offsetY: number };
  points: { x: number; y: number }[];
  markers: { x: number; y: number; selected: boolean; colour: string }[];
  markerDrag: unknown;
  snapPreview: { x: number; y: number; kind: string } | null;
}
const scene = (page: Page): Promise<Scene> => page.evaluate(() => (window as any).__digiplot.scene());

async function open(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForFunction(() => !!(window as any).__digiplot);
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await expect.poll(async () => (await scene(page))?.view.zoom ?? 0).toBeGreaterThan(0);
  await openPanel(page, "datasets");
  await page.getByTestId("dataset-new-name").fill("OH");
  await page.getByTestId("dataset-add").click();
  await expect(page.getByTestId("dataset").first()).toContainText("OH");
  await page.getByTestId("dataset-colour").fill("#e6194b");
  await page.getByTestId("dataset-colour").press("Enter");
  await expect(page.getByTestId("dataset-colour")).toHaveValue("#e6194b");
}

/** The screen position (page coordinates) of image position (ix, iy) in the current view. */
async function screenAt(page: Page, ix: number, iy: number): Promise<[number, number]> {
  const box = (await page.getByTestId("canvas").boundingBox())!;
  const { view } = await scene(page);
  return [box.x + ix * view.zoom + view.offsetX, box.y + iy * view.zoom + view.offsetY];
}

async function drag(page: Page, from: [number, number], to: [number, number]): Promise<void> {
  const [x0, y0] = await screenAt(page, ...from);
  const [x1, y1] = await screenAt(page, ...to);
  await page.mouse.move(x0, y0);
  await page.mouse.down();
  await page.mouse.move((x0 + x1) / 2, (y0 + y1) / 2, { steps: 3 });
  await page.mouse.move(x1, y1, { steps: 3 });
  await page.mouse.up();
}

const rows = (page: Page) => page.getByTestId("marker-row");
const selected = (page: Page) =>
  rows(page).evaluateAll((trs) => trs.map((tr) => tr.classList.contains("selected")));

test("Detect lists the open rings; a row pans to its marker; Marker mode boxes one back and selects on a click", async ({
  page,
}) => {
  await open(page);

  // The Markers view of the panel, empty until Detect.
  await page.getByTestId("view-markers").click();
  await expect(page.getByTestId("markers-title")).toHaveText("Markers of OH (0)");
  await expect(page.getByTestId("markers-add")).toBeDisabled();
  await page.getByTestId("marker-detect").click();
  await expect(page.getByTestId("markers-title")).toHaveText("Markers of OH (5)");
  await expect(rows(page)).toHaveCount(5);
  await expect(page.getByTestId("markers-add")).toHaveText("Add all 5 as Points");
  // Listed markers are on the canvas, in the Dataset colour, at the ring centres, top to bottom.
  let s = await scene(page);
  expect(s.markers).toHaveLength(5);
  expect(s.markers.every((m) => m.colour === "#e6194b")).toBe(true);
  for (const [i, [cx, cy]] of [[80, 70], [180, 110], [280, 150], [130, 220], [330, 230]].entries()) {
    expect(Math.abs(s.markers[i].x - (cx + 0.5))).toBeLessThan(1);
    expect(Math.abs(s.markers[i].y - (cy + 0.5))).toBeLessThan(1);
  }

  // A row click selects it and centres the view on its marker.
  await rows(page).nth(2).click();
  await expect.poll(() => selected(page)).toEqual([false, false, true, false, false]);
  s = await scene(page);
  expect(s.markers.map((m) => m.selected)).toEqual([false, false, true, false, false]);
  const canvas = (await page.getByTestId("canvas").boundingBox())!;
  const m = s.markers[2];
  expect(Math.abs(m.x * s.view.zoom + s.view.offsetX - canvas.width / 2)).toBeLessThan(1.5);
  expect(Math.abs(m.y * s.view.zoom + s.view.offsetY - canvas.height / 2)).toBeLessThan(1.5);
  await expect(page.getByTestId("markers-add")).toHaveText("Add 1 selected as Points");
  // Ctrl+click adds a row to the selection.
  await rows(page).nth(0).click({ modifiers: ["Control"] });
  await expect.poll(() => selected(page)).toEqual([true, false, true, false, false]);

  // Remove the selected two; three rings are left.
  await page.getByTestId("marker-remove").click();
  await expect(rows(page)).toHaveCount(3);
  await expect(page.getByTestId("marker-remove")).toBeDisabled();

  // Marker mode: drag a box round the ring at (80, 70): it is listed again, as a boxed marker, and
  // selected. (Fit first: the row click panned the view.)
  await openPanel(page, "figure");
  await page.getByTestId("fit").click();
  await openPanel(page, "datasets");
  await page.getByTestId("mode-marker").click();
  await expect(page.getByTestId("hint")).toContainText("Marker:");
  await drag(page, [55, 45], [105, 95]);
  await expect(rows(page)).toHaveCount(4);
  await expect(rows(page).nth(3)).toHaveAttribute("data-kind", "boxed");
  await expect.poll(() => selected(page)).toEqual([false, false, false, true]);
  s = await scene(page);
  expect(s.markers).toHaveLength(4);
  expect(Math.abs(s.markers[3].x - 80.5)).toBeLessThan(1);
  expect(Math.abs(s.markers[3].y - 70.5)).toBeLessThan(1);
  expect(s.markerDrag).toBeNull();

  // A click on a listed marker of the canvas selects its row (the ring at (330, 230) is the
  // third detected one: rings 1, 3 and 4 were left).
  const [x, y] = await screenAt(page, 330.5, 230.5);
  await page.mouse.move(x, y);
  await page.mouse.click(x, y);
  await expect.poll(() => selected(page)).toEqual([false, false, true, false]);

  // Undo takes the boxed marker back out, in one step.
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(rows(page)).toHaveCount(3);
  await page.getByRole("button", { name: "Redo", exact: true }).click();
  await expect(rows(page)).toHaveCount(4);

  // Back to the Points view: Add as Points from the Markers view made Points.
  await page.getByTestId("markers-add").click();
  await page.getByTestId("view-points").click();
  await expect(page.getByTestId("point-row")).toHaveCount(4);
});

test("Pick snaps a click onto a listed marker", async ({ page }) => {
  await open(page);
  await page.getByTestId("view-markers").click();
  await page.getByTestId("marker-detect").click();
  await expect(rows(page)).toHaveCount(5);
  await page.getByTestId("mode-pick").click();

  // A few screen pixels off the ring at (180, 110): the preview and the Point are on its centre.
  const [cx, cy] = await screenAt(page, 180.5, 110.5);
  await page.mouse.move(cx + 4, cy + 3);
  await expect.poll(async () => (await scene(page)).snapPreview?.kind).toBe("marker");
  const { snapPreview } = await scene(page);
  expect(Math.abs(snapPreview!.x - 180.5)).toBeLessThan(0.5);
  expect(Math.abs(snapPreview!.y - 110.5)).toBeLessThan(0.5);
  await page.mouse.click(cx + 4, cy + 3);
  await expect.poll(async () => (await scene(page)).points.length).toBe(1);
  const point = (await scene(page)).points[0];
  expect(Math.abs(point.x - 180.5)).toBeLessThan(0.5);
  expect(Math.abs(point.y - 110.5)).toBeLessThan(0.5);
});

test("A box over white in Marker mode adds no marker and the status says why", async ({ page }) => {
  await open(page);
  await page.getByTestId("view-markers").click();
  await page.getByTestId("marker-detect").click();
  await expect(rows(page)).toHaveCount(5);
  await page.getByTestId("mode-marker").click();

  // An empty corner of the image, away from every ring.
  await drag(page, [200, 20], [250, 60]);
  await expect(page.getByTestId("status")).toHaveClass(/error/);
  await expect(page.getByTestId("status")).toContainText("no pixel of the Dataset colour");
  await expect(rows(page)).toHaveCount(5);
  expect((await scene(page)).markers).toHaveLength(5);
});
