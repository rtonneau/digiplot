import { describe, expect, it } from "vitest";
import { buildText } from "./build-info";
import { createStartPage } from "./start-page";

describe("build date", () => {
  it("formats the define in UTC", () => {
    expect(buildText()).toBe("built 2026-12-10 14:32 UTC");
    expect(buildText("2027-01-02T03:04:59+02:00")).toBe("built 2027-01-02 01:04 UTC");
  });

  it("is shown at the bottom of the Start page", () => {
    const page = createStartPage({ onOpenImage() {}, onPaste() {}, onOpenProjectFile() {} });
    expect(page.querySelector('[data-testid="build-date"]')?.textContent).toBe("built 2026-12-10 14:32 UTC");
  });
});
