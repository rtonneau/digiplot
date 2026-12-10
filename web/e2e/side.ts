import type { Page } from "@playwright/test";

export type Item = "project" | "figure" | "calibration" | "datasets" | "metadata" | "export";

/** Open the side bar item's group (a click on the active item would close it). */
export async function openPanel(page: Page, item: Item): Promise<void> {
  const button = page.getByTestId(`side-${item}`);
  if ((await button.getAttribute("aria-pressed")) !== "true") await button.click();
}

/** Put the Toolbar's Snap magnet on or off (a click toggles it; `aria-pressed` tells which). */
export async function setSnap(page: Page, on: boolean): Promise<void> {
  const magnet = page.getByTestId("snap");
  if (((await magnet.getAttribute("aria-pressed")) === "true") !== on) await magnet.click();
}

/** Open the Snap popover (Grid / Lines / Markers) if it is closed. */
export async function openSnapMenu(page: Page): Promise<void> {
  if (await page.getByTestId("snap-popover").isHidden()) await page.getByTestId("snap-menu").click();
}
