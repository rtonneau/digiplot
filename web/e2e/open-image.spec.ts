import { expect, test, type Page } from "@playwright/test";
import { openPanel } from "./side";

const FIXTURE = "e2e/fixtures/curve.png";

interface Hook {
  editor: { scene(): unknown; tabCount(): number };
}
declare global {
  interface Window {
    __digiplot: Hook & { scene(): any; tabs(): any; armed(): boolean };
  }
}

async function ready(page: Page): Promise<void> {
  await page.goto("/");
  await expect(page.getByTestId("start-page")).toBeVisible();
  await page.waitForFunction(() => !!window.__digiplot);
}

/** The pixel at the canvas centre, in device pixels. */
function centrePixel(page: Page): Promise<number[]> {
  return page.evaluate(() => {
    const c = document.querySelector("canvas")!;
    const ctx = c.getContext("2d")!;
    return Array.from(ctx.getImageData(c.width >> 1, c.height >> 1, 1, 1).data);
  });
}

async function expectImageShown(page: Page): Promise<void> {
  await expect(page.getByTestId("start-page")).toBeHidden();
  // The canvas background is #1d2a30; the fixture's centre is red.
  await expect.poll(async () => (await centrePixel(page))[0], { timeout: 10_000 }).toBeGreaterThan(150);
  const [r, g, b, a] = await centrePixel(page);
  expect([r, g, b].join()).not.toBe([0x1d, 0x2a, 0x30].join());
  expect(a).toBe(255);
}

test("shows the Start page with its actions and no Recent Projects", async ({ page }) => {
  await ready(page);
  await expect(page.getByRole("button", { name: "Open image…" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Paste" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Open Project file…" })).toBeVisible();
  await expect(page.getByTestId("drop-zone")).toBeVisible();
  await expect(page.getByText(/recent/i)).toHaveCount(0);
  await expect(page.getByTestId("build-date")).toHaveText(/^built 20\d\d-\d\d-\d\d \d\d:\d\d UTC$/);
});

test("upload opens the image on the canvas; wheel zooms; crop sets the Crop region", async ({ page }) => {
  await ready(page);
  await page.getByTestId("image-input").setInputFiles(FIXTURE);
  await expectImageShown(page);
  await expect(page.getByTestId("tab")).toHaveCount(1);

  const canvas = page.getByTestId("canvas");
  const box = (await canvas.boundingBox())!;
  const cx = box.x + box.width / 2;
  const cy = box.y + box.height / 2;

  // The backing store follows devicePixelRatio.
  const dims = await canvas.evaluate((c: HTMLCanvasElement) => ({
    w: c.width,
    cssW: c.clientWidth,
    dpr: window.devicePixelRatio,
  }));
  expect(dims.w).toBe(Math.round(dims.cssW * dims.dpr));

  const before = await page.evaluate(() => window.__digiplot.scene().view.zoom);
  await page.mouse.move(cx, cy);
  await page.mouse.wheel(0, -300);
  await expect
    .poll(() => page.evaluate(() => window.__digiplot.scene().view.zoom))
    .toBeGreaterThan(before);

  await openPanel(page, "figure");
  await page.getByTestId("fit").click();
  await expect
    .poll(() => page.evaluate(() => window.__digiplot.scene().view.zoom))
    .toBeCloseTo(before, 3);

  expect(await page.evaluate(() => window.__digiplot.scene().crop)).toBeNull();
  await openPanel(page, "figure");
  await page.getByTestId("mode-crop").click();
  await page.mouse.move(cx - 60, cy - 40);
  await page.mouse.down();
  await page.mouse.move(cx, cy, { steps: 5 });
  await page.mouse.move(cx + 60, cy + 40, { steps: 5 });
  await page.mouse.up();
  const crop = await page.evaluate(() => window.__digiplot.scene().crop);
  expect(crop).not.toBeNull();
  expect(crop.width).toBeGreaterThan(10);
  expect(crop.height).toBeGreaterThan(10);

  // Clear crop (in the Figure panel) is enabled with a crop, and removes it.
  await expect(page.getByTestId("clear-crop")).toBeEnabled();
  await page.getByTestId("clear-crop").click();
  await expect(page.getByTestId("clear-crop")).toBeDisabled();
  expect(await page.evaluate(() => window.__digiplot.scene().crop)).toBeNull();
});

test("a dirty tab arms beforeunload and asks before closing", async ({ page }) => {
  await ready(page);
  await page.getByTestId("image-input").setInputFiles(FIXTURE);
  await expectImageShown(page);
  await openPanel(page, "figure");
  await page.getByTestId("mode-crop").click();
  const box = (await page.getByTestId("canvas").boundingBox())!;
  await page.mouse.move(box.x + box.width / 2 - 40, box.y + box.height / 2 - 30);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 40, box.y + box.height / 2 + 30, { steps: 5 });
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() => window.__digiplot.armed())).toBe(true);

  let asked = "";
  page.once("dialog", (d) => {
    asked = d.message();
    void d.dismiss();
  });
  await page.getByRole("button", { name: /^Close / }).click();
  await expect.poll(() => asked).toContain("unsaved");
  await expect(page.getByTestId("tab")).toHaveCount(1);
});

test("pastes a clipboard image", async ({ page, browserName, context }) => {
  test.skip(browserName !== "chromium", "Clipboard image paste is exercised in Chromium only");
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await ready(page);
  await page.evaluate(async (b64) => {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const blob = new Blob([bytes], { type: "image/png" });
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
  }, await pngBase64(page));
  await page.getByRole("button", { name: "Paste" }).click();
  await expectImageShown(page);
});

test("a synthetic drop opens the image", async ({ page }) => {
  await ready(page);
  const b64 = await pngBase64(page);
  await page.evaluate((data) => {
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
    const dt = new DataTransfer();
    dt.items.add(new File([bytes], "dropped.png", { type: "image/png" }));
    const target = document.querySelector('[data-testid="drop-zone"]')!;
    target.dispatchEvent(new DragEvent("dragenter", { bubbles: true, dataTransfer: dt }));
    target.dispatchEvent(new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: dt }));
    target.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: dt }));
  }, b64);
  await expectImageShown(page);
  await expect(page.getByTestId("tab").first()).toContainText("dropped");
});

/** The fixture as base64, fetched from the page's server (Vite serves e2e/fixtures via /@fs). */
async function pngBase64(page: Page): Promise<string> {
  return page.evaluate(async () => {
    const res = await fetch("/e2e/fixtures/curve.png");
    const bytes = new Uint8Array(await res.arrayBuffer());
    let s = "";
    for (const b of bytes) s += String.fromCharCode(b);
    return btoa(s);
  });
}
