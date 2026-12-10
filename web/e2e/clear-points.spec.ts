import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { openPanel } from "./side";

const IMAGE = path.resolve("../crates/digiplot-core/tests/fixtures/projects/format-1/project/image.png");

interface Scene {
  view: { zoom: number; offsetX: number; offsetY: number };
  points: { x: number; y: number }[];
}
const scene = (page: Page): Promise<Scene> => page.evaluate(() => (window as any).__digiplot.scene());
const pointCount = async (page: Page): Promise<number> => (await scene(page)).points.length;

async function open(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForFunction(() => !!(window as any).__digiplot);
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await expect.poll(async () => (await scene(page))?.view.zoom ?? 0).toBeGreaterThan(0);
}

async function click(page: Page, ix: number, iy: number): Promise<void> {
  const box = (await page.getByTestId("canvas").boundingBox())!;
  const { view } = await scene(page);
  const x = box.x + ix * view.zoom + view.offsetX;
  const y = box.y + iy * view.zoom + view.offsetY;
  await page.mouse.move(x, y);
  await page.mouse.click(x, y);
}

test("Clear points asks first; cancel keeps the Points, confirm removes them, Undo brings them back", async ({
  page,
}) => {
  await open(page);
  await page.getByTestId("snap").uncheck();
  await openPanel(page, "datasets");
  await page.getByTestId("dataset-new-name").fill("MC");
  await page.getByTestId("dataset-add").click();
  await expect(page.getByTestId("dataset").first()).toContainText("MC");

  // No Points yet: the button is disabled.
  const clear = page.getByTestId("points-clear");
  await expect(clear).toBeDisabled();

  await page.getByTestId("mode-pick").click();
  await click(page, 40, 100);
  await click(page, 80, 80);
  await click(page, 120, 60);
  await expect.poll(() => pointCount(page)).toBe(3);
  await expect(clear).toBeEnabled();

  // Cancel: the question names the count and the Dataset; nothing changes.
  const messages: string[] = [];
  page.once("dialog", (d) => {
    messages.push(d.message());
    void d.dismiss();
  });
  await clear.click();
  await expect.poll(() => messages.length).toBe(1);
  expect(messages[0]).toBe("Delete all 3 Points of MC?");
  expect(await pointCount(page)).toBe(3);
  await expect(page.getByTestId("point-row")).toHaveCount(3);

  // Confirm: the Points are gone and the button is disabled again.
  page.once("dialog", (d) => void d.accept());
  await clear.click();
  await expect.poll(() => pointCount(page)).toBe(0);
  await expect(page.getByTestId("point-row")).toHaveCount(0);
  await expect(clear).toBeDisabled();

  // Undo brings them back in one step.
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect.poll(() => pointCount(page)).toBe(3);
  await expect(page.getByTestId("point-row")).toHaveCount(3);
});
