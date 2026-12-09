import { expect, test } from "@playwright/test";

// Runs against `vite preview` of web/dist (npm run e2e:prod, after npm run build).
test("the production build loads the wasm and opens an image without the test hook", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/");
  await expect(page.getByTestId("start-page")).toBeVisible();
  expect(await page.evaluate(() => "__digiplot" in window)).toBe(false);

  await page.getByTestId("image-input").setInputFiles("e2e/fixtures/curve.png");
  await expect(page.getByTestId("start-page")).toBeHidden();
  await expect(page.getByTestId("tab")).toHaveCount(1);
  await expect
    .poll(() =>
      page.evaluate(() => {
        const c = document.querySelector("canvas")!;
        return c.getContext("2d")!.getImageData(c.width >> 1, c.height >> 1, 1, 1).data[0];
      }),
    )
    .toBeGreaterThan(150);
  expect(errors).toEqual([]);
});
