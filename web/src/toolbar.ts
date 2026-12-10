// The Toolbar under the tabs: Undo, Redo | Calibrate | Navigate, Pick, Marker, Zone | the Snap
// split button | Save. Built once; `update` and `syncSnap` follow the state. The page owns the
// Settings and the binding: the Toolbar only calls the actions it is given.
import calibrate from "../../assets/icons/calibrate.svg?raw";
import chevronDown from "../../assets/icons/chevron-down.svg?raw";
import magnet from "../../assets/icons/magnet.svg?raw";
import marker from "../../assets/icons/marker.svg?raw";
import navigate from "../../assets/icons/navigate.svg?raw";
import pick from "../../assets/icons/pick.svg?raw";
import redo from "../../assets/icons/redo.svg?raw";
import save from "../../assets/icons/save.svg?raw";
import undo from "../../assets/icons/undo.svg?raw";
import zone from "../../assets/icons/zone.svg?raw";
import type { Settings } from "./settings";

/** The icons' SVG markup, inlined so the CSS `color` themes them (they stroke with `currentColor`). */
export const ICONS = { undo, redo, calibrate, navigate, pick, marker, zone, magnet, save, chevronDown };

export type SnapOptionKey = "snapGrid" | "snapLines" | "snapMarkers";
export type SnapState = Pick<Settings, "snap" | SnapOptionKey>;

export interface ToolbarActions {
  undo(): void;
  redo(): void;
  setMode(id: string): void;
  save(): void;
  setSnap(on: boolean): void;
  setSnapOption(key: SnapOptionKey, on: boolean): void;
}

export interface ToolbarState {
  /** A Project is shown: otherwise every button is disabled. */
  open: boolean;
  canUndo: boolean;
  canRedo: boolean;
  mode: string;
}

/** One button of the Toolbar. `shortcut` is the key the page already binds (the modes have none). */
interface Tool {
  testid: string;
  name: string;
  icon: string;
  shortcut?: string;
  /** Icon and name, or the icon alone (the name stays as the accessible name and tooltip). */
  label: boolean;
}

export const UNDO: Tool = { testid: "undo", name: "Undo", icon: "undo", shortcut: "Ctrl+Z", label: false };
export const REDO: Tool = { testid: "redo", name: "Redo", icon: "redo", shortcut: "Ctrl+Y", label: false };
export const SAVE: Tool = { testid: "save", name: "Save", icon: "save", shortcut: "Ctrl+S", label: false };
/** The mode buttons, in Toolbar order. */
export const MODE_TOOLS: Tool[] = [
  { testid: "mode-calibrate", name: "Calibrate", icon: "calibrate", label: true },
  { testid: "mode-navigate", name: "Navigate", icon: "navigate", label: true },
  { testid: "mode-pick", name: "Pick", icon: "pick", label: true },
  { testid: "mode-marker", name: "Marker", icon: "marker", label: true },
  { testid: "mode-zone", name: "Zone", icon: "zone", label: true },
];

/** The tooltip of a Tool: its name, and its shortcut when it has one. */
export function tooltip(tool: Tool): string {
  return tool.shortcut ? `${tool.name} (${tool.shortcut})` : tool.name;
}

export const SNAP_TITLE =
  "Snap: calibration clicks and cross drags snap to lines and crossings (Grid); a Pick click snaps to a Marker symbol (Markers; a marker of the Dataset's Marker list when it has one) or else a curve (Lines) of the Dataset colour, or is refused; a dragged Point lands where it is dropped; hold Alt to place freely";

export const SNAP_OPTIONS: { key: SnapOptionKey; text: string; testid: string; title: string }[] = [
  { key: "snapGrid", text: "Grid", testid: "snap-grid", title: "Grid: Calibration only (snap to the lines and crossings of the plot)" },
  { key: "snapLines", text: "Lines", testid: "snap-lines", title: "Pick: snap to the centre line of a curve of the Dataset colour" },
  {
    key: "snapMarkers",
    text: "Markers",
    testid: "snap-markers",
    title: "Pick: snap to the centre of a Marker symbol of the Dataset colour, or to a marker of its Marker list when the Dataset has one",
  },
];

/** A labelled checkbox for one Snap option; `onChange` gets its new value. */
export function snapOptionBox(
  option: (typeof SNAP_OPTIONS)[number],
  testid: string,
  onChange: (on: boolean) => void,
): { label: HTMLLabelElement; box: HTMLInputElement } {
  const box = document.createElement("input");
  box.type = "checkbox";
  box.dataset.testid = testid;
  box.addEventListener("change", () => onChange(box.checked));
  const label = document.createElement("label");
  label.title = option.title;
  label.append(box, " " + option.text);
  return { label, box };
}

function icon(markup: string): HTMLSpanElement {
  const span = document.createElement("span");
  span.className = "icon";
  span.setAttribute("aria-hidden", "true");
  span.innerHTML = markup;
  return span;
}

function toolButton(tool: Tool, run: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.dataset.testid = tool.testid;
  b.title = tooltip(tool);
  b.setAttribute("aria-label", tool.name);
  b.append(icon(ICONS[tool.icon as keyof typeof ICONS]));
  if (tool.label) b.append(tool.name);
  b.addEventListener("click", run);
  return b;
}

function separator(): HTMLSpanElement {
  const s = document.createElement("span");
  s.className = "toolbar-sep";
  s.setAttribute("role", "separator");
  return s;
}

export class Toolbar {
  readonly element = document.createElement("div");
  private readonly undo: HTMLButtonElement;
  private readonly redo: HTMLButtonElement;
  private readonly save: HTMLButtonElement;
  private readonly modes = new Map<string, HTMLButtonElement>();
  private readonly snap = document.createElement("button");
  private readonly menu = document.createElement("button");
  private readonly popover = document.createElement("div");
  private readonly boxes = new Map<SnapOptionKey, HTMLInputElement>();
  private readonly split = document.createElement("div");
  private snapOn = false;

  constructor(actions: ToolbarActions) {
    this.element.className = "toolbar";
    this.undo = toolButton(UNDO, actions.undo);
    this.redo = toolButton(REDO, actions.redo);
    this.save = toolButton(SAVE, actions.save);
    for (const tool of MODE_TOOLS) {
      const id = tool.testid.slice("mode-".length);
      this.modes.set(id, toolButton(tool, () => actions.setMode(id)));
    }
    this.buildSnap(actions);
    const mode = (id: string) => this.modes.get(id)!;
    this.element.append(
      this.undo,
      this.redo,
      separator(),
      mode("calibrate"),
      separator(),
      mode("navigate"),
      mode("pick"),
      mode("marker"),
      mode("zone"),
      separator(),
      this.split,
      separator(),
      this.save,
    );
  }

  /** The magnet toggle and the ▾ that opens the Grid / Lines / Markers popover. */
  private buildSnap(actions: ToolbarActions): void {
    const { snap, menu, popover } = this;
    snap.type = "button";
    snap.dataset.testid = "snap";
    snap.title = SNAP_TITLE;
    snap.setAttribute("aria-label", "Snap");
    snap.append(icon(ICONS.magnet));
    snap.addEventListener("click", () => actions.setSnap(!this.snapOn));

    menu.type = "button";
    menu.dataset.testid = "snap-menu";
    menu.title = "Snap options: Grid, Lines, Markers";
    menu.setAttribute("aria-label", "Snap options");
    menu.setAttribute("aria-haspopup", "true");
    menu.setAttribute("aria-expanded", "false");
    menu.append(icon(ICONS.chevronDown));
    menu.addEventListener("click", () => this.setOpen(!this.isOpen));

    popover.className = "snap-popover";
    popover.dataset.testid = "snap-popover";
    popover.hidden = true;
    for (const option of SNAP_OPTIONS) {
      const { label, box } = snapOptionBox(option, option.testid, (on) => actions.setSnapOption(option.key, on));
      this.boxes.set(option.key, box);
      popover.append(label);
    }

    this.split.className = "snap-split";
    this.split.append(snap, menu, popover);
  }

  private readonly outside = (e: Event) => {
    if (!this.split.contains(e.target as Node)) this.setOpen(false);
  };
  private readonly escape = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    // Escape closes the popover and nothing else: the page's own Escape (deselect) does not run.
    e.stopPropagation();
    this.setOpen(false);
    this.menu.focus();
  };

  private get isOpen(): boolean {
    return this.popover.hidden === false;
  }

  /** Open or close the popover; the closing listeners exist only while it is open. */
  private setOpen(open: boolean): void {
    if (open === this.isOpen) return;
    this.popover.hidden = !open;
    this.menu.setAttribute("aria-expanded", String(open));
    if (open) {
      document.addEventListener("pointerdown", this.outside);
      document.addEventListener("keydown", this.escape);
    } else {
      document.removeEventListener("pointerdown", this.outside);
      document.removeEventListener("keydown", this.escape);
    }
  }

  /** The state of the Project: what is enabled, and the active mode. */
  update(state: ToolbarState): void {
    this.undo.disabled = !(state.open && state.canUndo);
    this.redo.disabled = !(state.open && state.canRedo);
    this.save.disabled = !state.open;
    for (const [id, b] of this.modes) {
      b.disabled = !state.open;
      b.classList.toggle("active", state.open && state.mode === id);
    }
    this.snap.disabled = !state.open;
    this.menu.disabled = !state.open;
    if (!state.open) this.setOpen(false);
  }

  /** Show the stored Snap settings: the magnet, the three boxes (greyed out while Snap is off). */
  syncSnap(s: SnapState): void {
    this.snapOn = s.snap;
    this.snap.setAttribute("aria-pressed", String(s.snap));
    this.snap.classList.toggle("active", s.snap);
    this.popover.classList.toggle("snap-off", !s.snap);
    for (const [key, box] of this.boxes) {
      box.checked = s[key];
      box.disabled = !s.snap;
    }
  }
}
