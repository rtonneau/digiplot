// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  DEFAULT_SETTINGS,
  STORAGE_KEY,
  applyTheme,
  loadSettings,
  parseSettings,
  saveSettings,
  type SettingsStorage,
} from "./settings";

function memory(initial: Record<string, string> = {}): SettingsStorage & { data: Record<string, string> } {
  const data = { ...initial };
  return {
    data,
    getItem: (k) => (k in data ? data[k] : null),
    setItem: (k, v) => {
      data[k] = v;
    },
  };
}

describe("settings", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("start at the defaults when nothing is stored", () => {
    expect(loadSettings(memory())).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(null)).toEqual(DEFAULT_SETTINGS);
  });

  it("persist: what is saved is what the next page load reads", () => {
    const store = memory();
    const chosen = { theme: "dark", markerSize: 2, csvLayout: 1, snap: false } as const;
    expect(saveSettings(chosen, store)).toBe(true);
    expect(JSON.parse(store.data[STORAGE_KEY])).toEqual(chosen);
    expect(loadSettings(store)).toEqual(chosen);
  });

  it("persist in localStorage by default, under one key", () => {
    const store = memory();
    vi.stubGlobal("localStorage", store);
    saveSettings({ theme: "light", markerSize: 1.5, csvLayout: 1, snap: false });
    expect(Object.keys(store.data)).toEqual([STORAGE_KEY]);
    expect(loadSettings()).toEqual({ theme: "light", markerSize: 1.5, csvLayout: 1, snap: false });
  });

  it("fall back per value on stored text that is not valid", () => {
    expect(loadSettings(memory({ [STORAGE_KEY]: "{not json" }))).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings({ theme: "pink", markerSize: "big", csvLayout: 7, snap: "yes" })).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings({ theme: "dark", snap: false })).toEqual({ ...DEFAULT_SETTINGS, theme: "dark", snap: false });
    expect(parseSettings(null)).toEqual(DEFAULT_SETTINGS);
  });

  it("keep the marker size within its range", () => {
    expect(parseSettings({ markerSize: 100 }).markerSize).toBe(3);
    expect(parseSettings({ markerSize: -1 }).markerSize).toBe(0.5);
    expect(parseSettings({ markerSize: Number.NaN }).markerSize).toBe(1);
  });

  it("report a refusing storage instead of throwing", () => {
    const refusing: SettingsStorage = {
      getItem: () => {
        throw new Error("denied");
      },
      setItem: () => {
        throw new Error("full");
      },
    };
    expect(saveSettings(DEFAULT_SETTINGS, refusing)).toBe(false);
    expect(loadSettings(refusing)).toEqual(DEFAULT_SETTINGS);
  });

  it("show the theme on the page; system follows the browser", () => {
    const root = document.createElement("div");
    applyTheme("dark", root);
    expect(root.dataset.theme).toBe("dark");
    applyTheme("system", root);
    expect(root.dataset.theme).toBeUndefined();
  });
});
