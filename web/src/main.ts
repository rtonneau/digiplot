// The web shell: toolbar, tabs, Start page and the canvas, around the one Editor of the binding.
import "./style.css";
import { inject } from "@vercel/analytics";
import { createAboutDialog } from "./about";
import { AutoTracePanel } from "./autotrace";
import { CalibrationPanel } from "./calibration";
import { CanvasView } from "./canvas";
import { DatasetsPanel } from "./datasets";
import { ExportPanel, message } from "./export";
import { FigurePanel } from "./figure-panel";
import { FiguresPanel } from "./figures";
import { LOUPE_FACTORS } from "./loupe";
import { MetadataPanel } from "./metadata";
import { PointsTable } from "./points-table";
import { SideBar } from "./side-bar";
import { isProjectFile, openProjectFile, saveProjectFile } from "./project-file";
import { applyTheme, createSettingsDialog, loadSettings, saveSettings, type Settings } from "./settings";
import { createHelpPanel, handleKey, isTypingTarget } from "./shortcuts";
import { createStartPage, setDropHover } from "./start-page";
import { BeforeUnloadGuard, closeTabConfirmed, hasUnsaved, renderTabs } from "./tabs";
import { createEditor, type Editor, type ProjectInfo, type TabInfo } from "./wasm";
import { ZonesPanel } from "./zones";

// Crop is a button of the Figure panel.
const MODES: [string, string][] = [
  ["navigate", "Navigate"],
  ["calibrate", "Calibrate"],
  ["pick", "Pick"],
  ["zone", "Zone"],
  ["marker", "Marker"],
];

function button(label: string, title: string, run: () => void, testid?: string): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.textContent = label;
  b.title = title;
  if (testid) b.dataset.testid = testid;
  b.addEventListener("click", run);
  return b;
}

async function start(): Promise<void> {
  const app = document.getElementById("app")!;
  const editor: Editor = await createEditor();
  // The Settings outlive the page (localStorage); the binding applies the three it knows.
  let settings: Settings = loadSettings();
  const applySettings = () => {
    applyTheme(settings.theme);
    editor.setSnap(settings.snap);
    editor.setSnapOptions(settings.snapGrid, settings.snapLines, settings.snapMarkers);
    editor.setMarkerScale(settings.markerSize);
    editor.setCsvLayout(settings.csvLayout);
  };
  applySettings();
  const guard = new BeforeUnloadGuard(window);
  // The Start page is shown beside the open tabs (the `+` button) or alone (no tab open).
  let startShown = true;

  const tabStrip = document.createElement("div");
  tabStrip.className = "tab-strip";
  tabStrip.setAttribute("role", "tablist");
  const toolbar = document.createElement("div");
  toolbar.className = "toolbar";
  const options = document.createElement("div");
  options.className = "toolbar options";
  const workspace = document.createElement("div");
  workspace.className = "workspace";
  const stage = document.createElement("div");
  stage.className = "stage";
  const canvasEl = document.createElement("canvas");
  canvasEl.dataset.testid = "canvas";
  stage.append(canvasEl);
  const hintLine = document.createElement("div");
  hintLine.className = "hint-line";
  hintLine.dataset.testid = "hint";
  const status = document.createElement("div");
  status.className = "status";
  status.dataset.testid = "status";
  app.append(tabStrip, toolbar, options, workspace, hintLine, status);

  const imageInput = document.createElement("input");
  imageInput.type = "file";
  imageInput.accept = "image/png,image/jpeg";
  imageInput.hidden = true;
  imageInput.dataset.testid = "image-input";
  const projectInput = document.createElement("input");
  projectInput.type = "file";
  projectInput.accept = ".zip,application/zip";
  projectInput.hidden = true;
  projectInput.dataset.testid = "project-input";
  app.append(imageInput, projectInput);

  const view = new CanvasView(canvasEl, editor, refresh, showReadout);
  const calibrationPanel = new CalibrationPanel(editor, refresh);
  const datasetsPanel = new DatasetsPanel(editor, refresh);
  const pointsTable = new PointsTable(editor, refresh);
  const figuresPanel = new FiguresPanel(editor, refresh, (files) => void addFiles(files));
  const figurePanel = new FigurePanel(editor, refresh);
  const metadataPanel = new MetadataPanel(editor, refresh);
  const exportPanel = new ExportPanel(editor, refresh);
  // While a trace runs in the worker the page is frozen (no input reaches the Project), so the
  // Points the worker returns are for the state it was given.
  let tracing = false;
  const autotracePanel = new AutoTracePanel(editor, refresh, (on) => {
    tracing = on;
    for (const el of [tabStrip, toolbar, options, workspace]) el.inert = on;
    document.body.classList.toggle("busy", on);
    if (on) say("Tracing…");
    else autotracePanel.update();
  });
  const zonesPanel = new ZonesPanel(editor, refresh, (shape) => {
    view.zoneShape = shape;
    view.invalidate();
  });
  // The Markers and Lines Snap boxes sit in the Datasets group; buildOptions fills this section.
  const snapSection = document.createElement("section");
  snapSection.className = "panel snap-options";
  snapSection.dataset.testid = "snap-options";
  // The Project file picker's button sits in the Project group (the Start page has its own).
  const projectFileSection = document.createElement("section");
  projectFileSection.className = "panel";
  projectFileSection.append(
    button("Open Project file…", "Open a Project file (.digiplot.zip) in a new tab", () => projectInput.click(), "open-project"),
  );
  const sideBar = new SideBar({
    project: [figuresPanel.element, metadataPanel.sharedElement, projectFileSection],
    figure: [figurePanel.element],
    calibration: [calibrationPanel.element],
    datasets: [datasetsPanel.element, snapSection, autotracePanel.element, zonesPanel.element, pointsTable.element],
    metadata: [metadataPanel.element],
    export: [exportPanel.element],
  });
  const side = sideBar.panel;
  workspace.append(stage, side, sideBar.element);
  const help = createHelpPanel(editor);
  const about = createAboutDialog();
  const settingsDialog = createSettingsDialog((next) => {
    settings = next;
    saveSettings(settings);
    applySettings();
    syncSnapBoxes();
    view.invalidate();
  });
  app.append(help.element, about.element, settingsDialog.element);
  const snapBox = document.createElement("input");
  const snapOptionBoxes = {
    snapGrid: document.createElement("input"),
    snapLines: document.createElement("input"),
    snapMarkers: document.createElement("input"),
  };
  /** The toolbar checkboxes show the stored settings; the options are greyed out while Snap is off. */
  function syncSnapBoxes(): void {
    snapBox.checked = settings.snap;
    for (const [key, box] of Object.entries(snapOptionBoxes) as [keyof typeof snapOptionBoxes, HTMLInputElement][]) {
      box.checked = settings[key];
      box.disabled = !settings.snap;
    }
  }
  const readout = document.createElement("span");
  readout.className = "readout";
  readout.dataset.testid = "readout";
  buildOptions();

  const startPage = createStartPage({
    onOpenImage: () => imageInput.click(),
    onPaste: () => void pasteFromClipboard(),
    onOpenProjectFile: () => projectInput.click(),
  });
  stage.append(startPage);

  function say(text: string, error = false): void {
    status.textContent = text;
    status.classList.toggle("error", error);
  }

  function saySource(): void {
    const s = editor.status() as { text: string; error: boolean };
    if (s.text) say(s.text, s.error);
  }

  function refresh(): void {
    const tabs = editor.tabs() as TabInfo[];
    if (tabs.length === 0) startShown = true;
    renderTabs(tabStrip, tabs, startShown, {
      onSwitch: (i) => {
        editor.switchTab(i);
        startShown = false;
        refresh();
      },
      onClose: (i) => {
        if (closeTabConfirmed(editor, i, (m) => window.confirm(m))) refresh();
      },
      onNew: () => {
        startShown = true;
        refresh();
      },
      onCloseStart: () => {
        if (tabs.length > 0) {
          startShown = false;
          refresh();
        }
      },
    });
    guard.update(hasUnsaved(tabs));
    startPage.hidden = !startShown;
    canvasEl.style.visibility = startShown ? "hidden" : "visible";
    const open = tabs.length > 0 && !startShown;
    renderToolbar(open);
    sideBar.setVisible(open);
    options.hidden = !open;
    hintLine.hidden = !open;
    if (!open) sideBar.setMode("");
    if (open) {
      const mode = editor.mode();
      sideBar.setMode(mode);
      calibrationPanel.update();
      datasetsPanel.update();
      autotracePanel.update();
      zonesPanel.update();
      figuresPanel.update();
      figurePanel.update();
      metadataPanel.update();
      pointsTable.update();
      hintLine.textContent = editor.modeHint(mode);
      showReadout();
    }
    document.title = startShown || tabs.length === 0 ? "digiplot" : `${activeTitle(tabs)} - digiplot`;
    saySource();
    view.invalidate();
  }

  function activeTitle(tabs: TabInfo[]): string {
    return tabs.find((t) => t.active)?.title ?? "";
  }

  function renderToolbar(enabled: boolean): void {
    toolbar.replaceChildren();
    const project = (enabled ? editor.project() : null) as ProjectInfo | null;
    const mode = enabled ? editor.mode() : "";
    const add = (b: HTMLButtonElement, on = enabled, active = false) => {
      b.disabled = !on;
      if (active) b.classList.add("active");
      toolbar.append(b);
    };
    add(button("Undo", "Undo", () => act(() => editor.undo())), !!project?.canUndo);
    add(button("Redo", "Redo", () => act(() => editor.redo())), !!project?.canRedo);
    for (const [id, label] of MODES) {
      add(button(label, `${label} mode`, () => act(() => editor.setMode(id)), `mode-${id}`), enabled, mode === id);
    }
    add(button("Save", "Download the Project as a Project file (.digiplot.zip)", save, "save"));
  }

  /** The View options that are not part of a Project: Snap, Loupe, Help, and the pointer readout. */
  function buildOptions(): void {
    const snap = document.createElement("label");
    snapBox.type = "checkbox";
    snapBox.checked = settings.snap;
    snapBox.dataset.testid = "snap";
    snapBox.addEventListener("change", () => {
      settings = { ...settings, snap: snapBox.checked };
      saveSettings(settings);
      editor.setSnap(settings.snap);
      syncSnapBoxes();
      view.invalidate();
    });
    snap.append(snapBox, " Snap");
    snap.title = "Calibration clicks and cross drags snap to lines and crossings (Grid); a Pick click snaps to a Marker symbol (Markers; a marker of the Dataset's Marker list when it has one) or else a curve (Lines) of the Dataset colour, or is refused; a dragged Point lands where it is dropped; hold Alt to place freely";

    const optionLabels: Record<keyof typeof snapOptionBoxes, [string, string, string]> = {
      snapGrid: ["Grid", "snap-grid", "Grid: Calibration only (snap to the lines and crossings of the plot)"],
      snapLines: ["Lines", "snap-lines", "Pick: snap to the centre line of a curve of the Dataset colour"],
      snapMarkers: ["Markers", "snap-markers", "Pick: snap to the centre of a Marker symbol of the Dataset colour, or to a marker of its Marker list when the Dataset has one"],
    };
    const optionNodes: Record<string, HTMLElement> = {};
    for (const [key, box] of Object.entries(snapOptionBoxes) as [keyof typeof snapOptionBoxes, HTMLInputElement][]) {
      const [text, testid, title] = optionLabels[key];
      box.type = "checkbox";
      box.dataset.testid = testid;
      box.addEventListener("change", () => {
        settings = { ...settings, [key]: box.checked };
        saveSettings(settings);
        editor.setSnapOptions(settings.snapGrid, settings.snapLines, settings.snapMarkers);
        view.invalidate();
      });
      const label = document.createElement("label");
      label.title = title;
      label.append(box, " " + text);
      optionNodes[key] = label;
    }
    syncSnapBoxes();

    const loupeSelect = document.createElement("select");
    loupeSelect.dataset.testid = "loupe-factor";
    loupeSelect.setAttribute("aria-label", "Loupe magnification");
    for (const f of LOUPE_FACTORS) {
      const o = document.createElement("option");
      o.value = String(f.value);
      o.textContent = f.label;
      loupeSelect.append(o);
    }
    loupeSelect.value = "4"; // the binding's default
    const always = document.createElement("label");
    const alwaysBox = document.createElement("input");
    alwaysBox.type = "checkbox";
    alwaysBox.dataset.testid = "loupe-always";
    always.append(alwaysBox, " Loupe in every mode");
    const setLoupe = () => {
      editor.setLoupe(Number(loupeSelect.value), alwaysBox.checked);
      view.invalidate();
    };
    loupeSelect.addEventListener("change", setLoupe);
    alwaysBox.addEventListener("change", setLoupe);

    const helpButton = button("Help", "List the keyboard and mouse shortcuts", () => help.toggle(), "help");
    const settingsButton = button("Settings…", "Theme, marker size, CSV layout and the Snap options", () => settingsDialog.open(settings), "settings");
    const aboutButton = button("About", "The version and the licences", () => about.open(), "about");
    // Grid stays on the toolbar; Markers and Lines move to the Datasets group, same nodes.
    const snapTitle = document.createElement("h3");
    snapTitle.textContent = "Snap";
    snapSection.append(snapTitle, optionNodes.snapMarkers, optionNodes.snapLines);
    options.append(snap, optionNodes.snapGrid, loupeSelect, always, helpButton, settingsButton, aboutButton, readout);
  }

  function showReadout(): void {
    readout.textContent = editor.tabCount() > 0 ? editor.readout() : "";
  }

  function act(run: () => unknown): void {
    run();
    refresh();
  }

  function save(): void {
    try {
      saveProjectFile(editor);
    } catch (err) {
      editor.reportError(message(err));
    }
    refresh();
  }

  async function openFile(file: File, addToProject = false): Promise<void> {
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      if (isProjectFile(file.name, bytes)) {
        openProjectFile(editor, bytes);
      } else if (addToProject && !startShown && editor.tabCount() > 0) {
        editor.addFigure(file.name, bytes, Date.now());
      } else {
        editor.openImage(file.name, bytes, Date.now());
      }
      startShown = false;
    } catch (err) {
      say(message(err), true);
      view.invalidate();
      return;
    }
    refresh();
    view.resize(stage);
  }

  /** Images chosen with Add Figure: each becomes a Figure of the shown Project. */
  async function addFiles(files: File[]): Promise<void> {
    for (const f of files) await openFile(f, true);
  }

  async function pasteFromClipboard(): Promise<void> {
    try {
      for (const item of await navigator.clipboard.read()) {
        const type = item.types.find((t) => t.startsWith("image/"));
        if (type) {
          const blob = await item.getType(type);
          await openFile(new File([blob], "", { type }), true);
          return;
        }
      }
      say("The clipboard holds no image.", true);
    } catch {
      say("The browser did not allow reading the clipboard; paste with Ctrl+V.", true);
    }
  }

  imageInput.addEventListener("change", async () => {
    for (const f of Array.from(imageInput.files ?? [])) await openFile(f);
    imageInput.value = "";
  });
  projectInput.addEventListener("change", async () => {
    for (const f of Array.from(projectInput.files ?? [])) await openFile(f);
    projectInput.value = "";
  });

  document.addEventListener("paste", (e) => {
    const files = Array.from(e.clipboardData?.files ?? []).filter((f) => f.type.startsWith("image/"));
    if (files.length === 0) return;
    e.preventDefault();
    if (tracing) return; // the Points of a running trace belong to the Project as it is
    // A pasted image has no name: the binding names it after the time.
    void openFile(new File([files[0]], "", { type: files[0].type }), true);
  });

  let dragDepth = 0;
  window.addEventListener("dragenter", (e) => {
    if (!e.dataTransfer?.types.includes("Files")) return;
    dragDepth++;
    setDropHover(startPage, true);
  });
  window.addEventListener("dragleave", () => {
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) setDropHover(startPage, false);
  });
  window.addEventListener("dragover", (e) => e.preventDefault());
  window.addEventListener("drop", (e) => {
    e.preventDefault();
    dragDepth = 0;
    setDropHover(startPage, false);
    if (tracing) return;
    // On the Start page a dropped image opens a Project; over an open Project it adds a Figure.
    void addFiles(Array.from(e.dataTransfer?.files ?? []));
  });

  window.addEventListener("keydown", (e) => {
    if (isTypingTarget(e.target) || help.element.open || tracing) return;
    const target = e.target as HTMLElement | null;
    if (e.code === "Space" && target === document.body) e.preventDefault();
    if (startShown || editor.tabCount() === 0) return;
    const { action, preventDefault } = handleKey(editor, e);
    if (preventDefault) e.preventDefault();
    if (action === "save") {
      save();
    } else if (action === "newTab") {
      startShown = true;
    } else if (action === "closeTab") {
      if (closeTabConfirmed(editor, editor.activeTab(), (m) => window.confirm(m))) startShown = false;
    }
    refresh();
  });

  view.observe(stage);
  refresh();
  say("Open an image (PNG or JPEG) to start a Project, or open an existing Project.");

  if (!import.meta.env.PROD) {
    // Test hook, present in dev and test builds only.
    (window as unknown as Record<string, unknown>).__digiplot = {
      editor,
      scene: () => editor.scene(),
      tabs: () => editor.tabs(),
      armed: () => guard.isArmed,
      /** The round trip of the last Auto-trace (ms), for the timing spec. */
      traceMs: () => autotracePanel.lastMs,
    };
  }
}

// Vercel Web Analytics: page views of the deployed site. Production builds only, so the dev
// server and its Playwright tests load no analytics script.
if (import.meta.env.PROD) inject({ framework: "vite" });

start().catch((err) => {
  document.body.textContent = `digiplot could not start: ${err}`;
});
