// The Settings that are not part of a Project: theme, marker size, CSV layout and Snap. They are kept
// in `localStorage`, so they outlive the page. Wording and defaults follow crates/digiplot/ui/app.slint
// (Settings dialog); the binding applies marker size, CSV layout and Snap.

export type Theme = "system" | "light" | "dark";

export interface Settings {
  theme: Theme;
  /** Marker size factor: 1 is the base size. */
  markerSize: number;
  /** CSV layout: 0 long (`dataset,x,y`), 1 side by side (WPD). */
  csvLayout: 0 | 1;
  snap: boolean;
  /** Snap options: Grid (lines and crossings), Lines (centre line of a curve), Markers (Marker symbol centres). */
  snapGrid: boolean;
  snapLines: boolean;
  snapMarkers: boolean;
}

export const STORAGE_KEY = "digiplot.settings";
export const MARKER_SIZES = { min: 0.5, max: 3, step: 0.25 } as const;
export const CSV_LAYOUTS = ["Long", "WPD"] as const;
export const THEMES: [Theme, string][] = [
  ["system", "System"],
  ["light", "Light"],
  ["dark", "Dark"],
];

export const DEFAULT_SETTINGS: Settings = {
  theme: "system",
  markerSize: 1,
  csvLayout: 0,
  snap: true,
  snapGrid: true,
  snapLines: false,
  snapMarkers: true,
};

/** The least of the storage `loadSettings` and `saveSettings` use (a `Storage`, or a stand-in). */
export interface SettingsStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Settings from whatever was stored: a value that is missing or not valid falls back to its default. */
export function parseSettings(raw: unknown): Settings {
  const out: Settings = { ...DEFAULT_SETTINGS };
  if (typeof raw !== "object" || raw === null) return out;
  const r = raw as Record<string, unknown>;
  if (r.theme === "system" || r.theme === "light" || r.theme === "dark") out.theme = r.theme;
  if (typeof r.markerSize === "number" && Number.isFinite(r.markerSize)) {
    out.markerSize = Math.min(MARKER_SIZES.max, Math.max(MARKER_SIZES.min, r.markerSize));
  }
  if (r.csvLayout === 0 || r.csvLayout === 1) out.csvLayout = r.csvLayout;
  if (typeof r.snap === "boolean") out.snap = r.snap;
  if (typeof r.snapGrid === "boolean") out.snapGrid = r.snapGrid;
  if (typeof r.snapLines === "boolean") out.snapLines = r.snapLines;
  if (typeof r.snapMarkers === "boolean") out.snapMarkers = r.snapMarkers;
  return out;
}

export function loadSettings(storage: SettingsStorage | null = safeStorage()): Settings {
  try {
    const text = storage?.getItem(STORAGE_KEY);
    return parseSettings(text ? JSON.parse(text) : null);
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

/** Keep the settings; false when the browser refuses (private mode, full storage). */
export function saveSettings(settings: Settings, storage: SettingsStorage | null = safeStorage()): boolean {
  try {
    if (!storage) return false;
    storage.setItem(STORAGE_KEY, JSON.stringify(settings));
    return true;
  } catch {
    return false;
  }
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/** Show the theme on the page (CSS reads `data-theme`; `system` follows the browser). */
export function applyTheme(theme: Theme, root: HTMLElement = document.documentElement): void {
  if (theme === "system") delete root.dataset.theme;
  else root.dataset.theme = theme;
}

/** What the Settings dialog edits and tells. */
export interface SettingsDialog {
  readonly element: HTMLDialogElement;
  /** Show the dialog with `settings`. */
  open(settings: Settings): void;
}

export function createSettingsDialog(onChange: (next: Settings) => void): SettingsDialog {
  const dialog = document.createElement("dialog");
  dialog.className = "settings-dialog";
  dialog.dataset.testid = "settings-dialog";
  const title = document.createElement("h3");
  title.textContent = "Settings";
  let current: Settings = { ...DEFAULT_SETTINGS };
  const change = (patch: Partial<Settings>) => {
    current = { ...current, ...patch };
    onChange(current);
  };

  const row = (label: string, control: HTMLElement): HTMLLabelElement => {
    const l = document.createElement("label");
    l.className = "setting-row";
    l.append(label + " ", control);
    return l;
  };

  const theme = document.createElement("select");
  theme.dataset.testid = "setting-theme";
  for (const [value, label] of THEMES) theme.append(new Option(label, value));
  theme.addEventListener("change", () => change({ theme: theme.value as Theme }));

  const marker = document.createElement("input");
  marker.type = "range";
  marker.min = String(MARKER_SIZES.min);
  marker.max = String(MARKER_SIZES.max);
  marker.step = String(MARKER_SIZES.step);
  marker.dataset.testid = "setting-marker";
  const markerValue = document.createElement("span");
  const showMarker = () => (markerValue.textContent = `${Number(marker.value)}×`);
  marker.addEventListener("input", () => {
    showMarker();
    change({ markerSize: Number(marker.value) });
  });

  const layout = document.createElement("select");
  layout.dataset.testid = "setting-csv";
  CSV_LAYOUTS.forEach((label, i) => layout.append(new Option(label, String(i))));
  layout.addEventListener("change", () => change({ csvLayout: layout.value === "1" ? 1 : 0 }));

  const snap = document.createElement("input");
  snap.type = "checkbox";
  snap.dataset.testid = "setting-snap";
  snap.addEventListener("change", () => change({ snap: snap.checked }));

  const option = (testid: string, key: "snapGrid" | "snapLines" | "snapMarkers"): HTMLInputElement => {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.dataset.testid = testid;
    box.addEventListener("change", () => change({ [key]: box.checked }));
    return box;
  };
  const snapGrid = option("setting-snap-grid", "snapGrid");
  const snapLines = option("setting-snap-lines", "snapLines");
  const snapMarkers = option("setting-snap-markers", "snapMarkers");

  const close = document.createElement("button");
  close.type = "button";
  close.textContent = "Close";
  close.dataset.testid = "settings-close";
  close.addEventListener("click", () => dialog.close());

  const markerRow = row("Marker size", marker);
  markerRow.append(markerValue);
  dialog.append(
    title,
    row("Theme", theme),
    markerRow,
    row("CSV layout", layout),
    row("Snap", snap),
    row("Snap to Grid", snapGrid),
    row("Snap to Lines", snapLines),
    row("Snap to Markers", snapMarkers),
    close,
  );

  return {
    element: dialog,
    open(settings) {
      current = { ...settings };
      theme.value = settings.theme;
      marker.value = String(settings.markerSize);
      showMarker();
      layout.value = String(settings.csvLayout);
      snap.checked = settings.snap;
      snapGrid.checked = settings.snapGrid;
      snapLines.checked = settings.snapLines;
      snapMarkers.checked = settings.snapMarkers;
      dialog.showModal();
    },
  };
}
