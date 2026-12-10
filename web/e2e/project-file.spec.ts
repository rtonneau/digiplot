import { readFileSync } from "node:fs";
import { inflateRawSync } from "node:zlib";
import { openPanel, setSnap } from "./side";
import { expect, test, type Page } from "@playwright/test";

const IMAGE = "e2e/fixtures/curve.png";

interface Hook {
  editor: { scene(): unknown; tabCount(): number };
}
declare global {
  interface Window {
    __digiplot: Hook & { scene(): any; tabs(): any; armed(): boolean };
  }
}

/** The files of a zip by name (stored or deflated), read from its central directory. */
function unzip(bytes: Uint8Array): Map<string, Uint8Array> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let eocd = bytes.length - 22;
  while (view.getUint32(eocd, true) !== 0x06054b50) eocd--;
  const count = view.getUint16(eocd + 10, true);
  let at = view.getUint32(eocd + 16, true);
  const out = new Map<string, Uint8Array>();
  for (let i = 0; i < count; i++) {
    const method = view.getUint16(at + 10, true);
    const size = view.getUint32(at + 20, true);
    const nameLen = view.getUint16(at + 28, true);
    const extraLen = view.getUint16(at + 30, true);
    const commentLen = view.getUint16(at + 32, true);
    const local = view.getUint32(at + 42, true);
    const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLen));
    const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
    const data = bytes.subarray(start, start + size);
    out.set(name, method === 0 ? data : inflateRawSync(data));
    at += 46 + nameLen + extraLen + commentLen;
  }
  return out;
}

async function ready(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForFunction(() => !!window.__digiplot);
}

/** The screen position of image pixel (ix, iy). */
async function at(page: Page, ix: number, iy: number): Promise<[number, number]> {
  const box = (await page.getByTestId("canvas").boundingBox())!;
  const { view } = await page.evaluate(() => window.__digiplot.scene());
  return [box.x + ix * view.zoom + view.offsetX, box.y + iy * view.zoom + view.offsetY];
}

async function click(page: Page, ix: number, iy: number): Promise<void> {
  const [x, y] = await at(page, ix, iy);
  await page.mouse.move(x, y);
  await page.mouse.click(x, y);
}

/** Calibrate the shown Figure (Snap off, shared origin) and pick three Points. */
async function calibrateAndPick(page: Page, shift: number): Promise<void> {
  await setSnap(page, false);
  await page.getByTestId("mode-calibrate").click();
  await openPanel(page, "calibration");
  await page.getByTestId("cal-shared").check();
  await click(page, 40, 200);
  await click(page, 240, 200);
  await click(page, 40, 20);
  for (const [name, value] of [["X1", "0"], ["X2", "10"], ["Y1", "0"], ["Y2", "5"]]) {
    await page.getByTestId(`cal-${name}`).fill(value);
  }
  await page.getByTestId("cal-apply").click();
  await expect(page.getByTestId("cal-status")).toHaveText("Complete.");
  await page.getByTestId("mode-pick").click();
  for (const [x, y] of [[60, 150], [120, 100 + shift], [200, 60]]) await click(page, x, y);
  await expect.poll(async () => (await page.evaluate(() => window.__digiplot.scene())).points.length).toBe(3);
}

/** Everything a Figure shows and exports, for the shown Figure of the shown tab. */
async function snapshot(page: Page): Promise<unknown> {
  return page.evaluate(() => {
    const d = window.__digiplot;
    const editor = d.editor as any;
    const sc = d.scene();
    const files = editor.exportFigure();
    const exports = Array.from(files as any[]).map((f: any) => ({ name: f.name, bytes: Array.from(f.bytes as Uint8Array) }));
    for (const f of files) f.free();
    return {
      crosses: sc.crosses,
      points: sc.points.map(({ selected: _s, ...p }: any) => p),
      metadata: editor.metadata(),
      datasets: editor.datasets(),
      exports,
    };
  });
}

async function figures(page: Page): Promise<string[]> {
  return page.getByTestId("figure").allTextContents();
}

/** A two-Figure Project, each calibrated with Points, the first with a Paper set. */
async function twoFigures(page: Page): Promise<void> {
  await ready(page);
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await expect.poll(async () => (await page.evaluate(() => window.__digiplot.scene()))?.view.zoom ?? 0).toBeGreaterThan(0);
  await calibrateAndPick(page, 0);
  await openPanel(page, "metadata");
  await page.getByTestId("meta-figure-paper").fill("smith2020");
  await page.getByTestId("meta-figure-paper").press("Enter");

  await openPanel(page, "project");
  await page.getByTestId("figure-input").setInputFiles({
    name: "second.png",
    mimeType: "image/png",
    buffer: readFileSync(IMAGE) as never,
  });
  await expect(page.getByTestId("figure")).toHaveCount(2);
  await expect.poll(async () => (await page.evaluate(() => window.__digiplot.scene()))?.view.zoom ?? 0).toBeGreaterThan(0);
  await calibrateAndPick(page, 10);
}

test("a two-Figure Project saves to a Project file and reopens with the same scene and exports", async ({ page }) => {
  await twoFigures(page);
  await openPanel(page, "project");
  expect((await figures(page)).length).toBe(2);
  await expect(page.getByTestId("tab").first()).toContainText("*");

  const downloading = page.waitForEvent("download");
  await page.getByTestId("save").click();
  const download = await downloading;
  expect(download.suggestedFilename()).toMatch(/\.digiplot\.zip$/);
  // The Tab is clean once saved.
  await expect(page.getByTestId("tab").first()).not.toContainText("*");
  expect(await page.evaluate(() => window.__digiplot.armed())).toBe(false);
  const zip = unzip(readFileSync(await download.path()));
  expect([...zip.keys()].some((n) => /^[^/]+\.digiplot\/project\.json$/.test(n))).toBe(true);

  // Both Figures as they are now.
  const before: unknown[] = [];
  for (const i of [0, 1]) {
    await page.getByTestId("figure").nth(i).click();
    before.push(await snapshot(page));
  }

  // Reopen in another Tab.
  await openPanel(page, "project");
  await page.getByTestId("open-project").click();
  await page.getByTestId("project-input").setInputFiles(await download.path());
  await expect(page.getByTestId("tab")).toHaveCount(2);
  await expect(page.getByTestId("tab").nth(1)).not.toContainText("*");
  expect(await figures(page)).toHaveLength(2);
  const after: unknown[] = [];
  for (const i of [0, 1]) {
    await page.getByTestId("figure").nth(i).click();
    after.push(await snapshot(page));
  }
  expect(after).toEqual(before);
  expect((before[0] as any).metadata.find((f: any) => f.key === "paper").text).toBe("smith2020");
  expect((before[1] as any).points).toHaveLength(3);
});

test("Export all downloads one zip with the JSON, CSV and Overlay of every Figure", async ({ page }) => {
  await twoFigures(page);
  await openPanel(page, "project");
  const first = await (async () => {
    await page.getByTestId("figure").nth(0).click();
    return (await snapshot(page)) as { exports: { name: string; bytes: number[] }[] };
  })();

  await openPanel(page, "export");
  const downloading = page.waitForEvent("download");
  await page.getByTestId("export-all").click();
  const download = await downloading;
  expect(download.suggestedFilename()).toMatch(/-exports\.zip$/);
  const files = unzip(readFileSync(await download.path()));
  const names = [...files.keys()];
  expect(names).toHaveLength(6);
  expect(names.every((n) => !n.includes("/"))).toBe(true);
  for (const ext of [".json", ".csv", ".overlay.png"]) {
    expect(names.filter((n) => n.endsWith(ext))).toHaveLength(2);
  }
  // The files of the first Figure are those of its own Export.
  for (const f of first.exports) {
    expect(Array.from(files.get(f.name) ?? [])).toEqual(f.bytes);
  }
  const png = files.get(names.find((n) => n.endsWith(".overlay.png"))!)!;
  expect(Array.from(png.subarray(1, 4))).toEqual([0x50, 0x4e, 0x47]);
});

test("Export JSON, CSV and Overlay download the shown Figure under its export name", async ({ page }) => {
  await twoFigures(page);
  await openPanel(page, "export");
  for (const [id, suffix] of [["export-json", ".json"], ["export-csv", ".csv"], ["export-overlay", ".overlay.png"]]) {
    const downloading = page.waitForEvent("download");
    await page.getByTestId(id).click();
    const download = await downloading;
    expect(download.suggestedFilename().endsWith(suffix)).toBe(true);
  }
});

test("the Figure tree: switch, rename, remove with the core question, and the Shared metadata offer", async ({ page }) => {
  await twoFigures(page);
  await openPanel(page, "project");
  await page.getByTestId("figure").nth(0).click();
  await page.getByTestId("figure-name").fill("first curve");
  await page.getByTestId("figure-name").press("Enter");
  await expect(page.getByTestId("figure").nth(0)).toHaveText("first curve");

  // The Shared Paper offers to update the Figures that still hold the old value.
  const dialogs: string[] = [];
  page.on("dialog", async (d) => {
    dialogs.push(d.message());
    await d.accept();
  });
  await page.getByTestId("meta-shared-paper").fill("jones2021");
  await page.getByTestId("meta-shared-paper").press("Enter");
  await expect.poll(() => dialogs.length).toBe(1);

  // Remove the shown Figure: core words the question; one Figure stays.
  await page.getByTestId("figure-remove").click();
  await expect.poll(() => dialogs.length).toBe(2);
  expect(dialogs[1]).toContain("Remove the Figure `first curve`");
  await expect(page.getByTestId("figure")).toHaveCount(1);
  await expect(page.getByTestId("figure-remove")).toBeDisabled();
});

test("Settings persist across a reload, and About shows the version and the licence lists", async ({ page }) => {
  await ready(page);
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await page.getByTestId("settings").click();
  await page.getByTestId("setting-theme").selectOption("dark");
  await page.getByTestId("setting-csv").selectOption("1");
  await page.getByTestId("setting-snap").uncheck();
  await page.getByTestId("settings-close").click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");

  await page.reload();
  await page.waitForFunction(() => !!window.__digiplot);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("snap")).toHaveAttribute("aria-pressed", "false");

  await page.getByTestId("about").click();
  await expect(page.getByTestId("about-version")).toContainText(/digiplot \d+\.\d+\.\d+ · built 20\d\d-\d\d-\d\d \d\d:\d\d UTC/);
  for (const id of ["about-licences-rust", "about-licences-npm"]) {
    const href = await page.getByTestId(id).getAttribute("href");
    const res = await page.request.get(new URL(href!, page.url()).toString());
    expect(res.ok()).toBe(true);
  }
});
