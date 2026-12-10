import { readFileSync, mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { openPanel } from "./side";

// Auto-trace on the generated 4000x3000 plot, timed through the page: the worker round trip, from
// the click to the Points applied, with the image copy into the worker. The native time of the same
// work (decode + trace in release mode) is in the baseline, written by
//   cargo test --release -p digiplot-core autotrace_timing -- --ignored --nocapture
// The spec fails above LIMIT times that, and writes both times to the evidence file.
const baseline = JSON.parse(readFileSync(path.resolve("e2e/fixtures/autotrace-baseline.json"), "utf8"));
const IMAGE = path.resolve("..", baseline.image);
const EVIDENCE = path.resolve("../.scratch/tests/2026-12-09__web-human-wasm-build/evidence/autotrace-timing.md");
const LIMIT = baseline.limitFactor as number;
const RUNS = 5;

async function click(page: Page, ix: number, iy: number): Promise<void> {
  const box = (await page.getByTestId("canvas").boundingBox())!;
  const { view } = await page.evaluate(() => (window as any).__digiplot.scene());
  const x = box.x + ix * view.zoom + view.offsetX;
  const y = box.y + iy * view.zoom + view.offsetY;
  await page.mouse.move(x, y);
  await page.mouse.click(x, y);
}

test("Auto-trace of a 4000x3000 plot in the worker stays within 3x of native", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "the timing is taken in Chromium");
  test.setTimeout(300_000);
  await page.goto("/");
  await page.waitForFunction(() => !!(window as any).__digiplot);
  await page.getByTestId("image-input").setInputFiles(IMAGE);
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await expect.poll(async () => (await page.evaluate(() => (window as any).__digiplot.scene())).view.zoom).toBeGreaterThan(0);

  // Calibrate (shared origin: X1/Y1, X2, Y2), as the baseline's Figure has it.
  const c = baseline.calibration;
  await page.getByTestId("snap").uncheck();
  await page.getByTestId("mode-calibrate").click();
  await page.getByTestId("cal-shared").check();
  await click(page, c.x1[0], c.x1[1]);
  await click(page, c.x2[0], c.x2[1]);
  await click(page, c.y2[0], c.y2[1]);
  for (const [i, name] of ["X1", "X2", "Y1", "Y2"].entries()) {
    await page.getByTestId(`cal-${name}`).fill(String(c.values[i]));
  }
  await page.getByTestId("cal-apply").click();
  await expect(page.getByTestId("cal-status")).toHaveText("Complete.");
  await openPanel(page, "datasets");

  // The curve to trace: a Dataset in the baseline's red.
  await page.getByTestId("dataset-new-name").fill("red");
  await page.getByTestId("dataset-add").click();
  await page.getByTestId("dataset-colour").fill(baseline.colour);
  await page.getByTestId("dataset-colour").press("Enter");
  await page.getByTestId("trace-n").fill(String(baseline.points));
  await page.getByTestId("mode-pick").click();
  page.on("dialog", (d) => void d.accept()); // "Replace?" on every run after the first

  const times: number[] = [];
  for (let run = 0; run <= RUNS; run++) {
    const before = await page.evaluate(() => (window as any).__digiplot.traceMs());
    await page.getByTestId("trace-run").click();
    await page.waitForFunction((b) => (window as any).__digiplot.traceMs() !== b, before, { timeout: 120_000 });
    await expect(page.locator(".workspace")).not.toHaveAttribute("inert", "");
    const points = (await page.evaluate(() => (window as any).__digiplot.editor.datasets()))[0].points;
    expect(points).toBeGreaterThanOrEqual(baseline.points / 2);
    // Run 0 is the first: it starts the worker and compiles its WASM; it is reported, not judged.
    times.push(await page.evaluate(() => (window as any).__digiplot.traceMs()));
  }
  const cold = times[0];
  const warm = times.slice(1).sort((a, b) => a - b);
  const median = warm[Math.floor(warm.length / 2)];
  const native = baseline.nativeMs as number;
  const ratio = median / native;
  const f = (v: number) => v.toFixed(1);

  mkdirSync(path.dirname(EVIDENCE), { recursive: true });
  writeFileSync(
    EVIDENCE,
    `# Auto-trace timing, ${baseline.width}x${baseline.height} plot, ${baseline.points} Points

| Where | Time |
| --- | --- |
| Native, release (decode PNG + trace), median of ${baseline.runs} | ${f(native)} ms |
| Browser, Chromium, worker round trip with the image copy, median of ${RUNS} | ${f(median)} ms |
| Browser, first run (starts the worker, compiles its WASM) | ${f(cold)} ms |
| Browser, all warm runs | ${times.slice(1).map(f).join(", ")} ms |
| Ratio browser / native (median) | ${ratio.toFixed(2)}x |
| Bar (planning number, no user requirement) | ${LIMIT}x of native (${f(LIMIT * native)} ms) |
| Result | ${ratio <= LIMIT ? "within the bar" : "ABOVE the bar"} |

Native: \`cargo test --release -p digiplot-core autotrace_timing -- --ignored --nocapture\` (stored in
\`web/e2e/fixtures/autotrace-baseline.json\`). Browser: \`web/e2e/autotrace-perf.spec.ts\`, from the click on
Trace to the Points applied (job built, image bytes copied to the worker, decode + trace there, Points applied).
`,
  );
  console.log(`autotrace: browser median ${f(median)} ms, native ${f(native)} ms, ratio ${ratio.toFixed(2)}x`);
  expect(median).toBeLessThanOrEqual(LIMIT * native);
});
