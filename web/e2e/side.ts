import type { Page } from "@playwright/test";

export type Item = "project" | "figure" | "calibration" | "datasets" | "metadata" | "export";

/** Open the side bar item's group (a click on the active item would close it). */
export async function openPanel(page: Page, item: Item): Promise<void> {
  const button = page.getByTestId(`side-${item}`);
  if ((await button.getAttribute("aria-pressed")) !== "true") await button.click();
}
