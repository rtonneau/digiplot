// The web shell: toolbar, tabs, Start page and the canvas, around the one Editor of the binding.
import "./style.css";
import { AutoTracePanel } from "./autotrace";
import { CalibrationPanel } from "./calibration";
import { CanvasView } from "./canvas";
import { DatasetsPanel } from "./datasets";
import { LOUPE_FACTORS } from "./loupe";
import { PointsTable } from "./points-table";
import { createHelpPanel, handleKey, isTypingTarget } from "./shortcuts";
import { createStartPage, setDropHover } from "./start-page";
import { BeforeUnloadGuard, closeTabConfirmed, hasUnsaved, renderTabs } from "./tabs";
import { createEditor, type Editor, type ProjectInfo, type TabInfo } from "./wasm";
import { ZonesPanel } from "./zones";

const MODES: [string, string][] = [
  ["navigate", "Navigate"],
  ["crop", "Crop"],
  ["calibrate", "Calibrate"],
  ["pick", "Pick"],
  ["zone", "Zone"],
];

function isProjectFile(name: string, bytes: Uint8Array): boolean {
  const zip = bytes.length > 3 && bytes[0] === 0x50 && bytes[1] === 0x4b;
  return zip || name.toLowerCase().endsWith(".zip");
}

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
  const side = document.createElement("aside");
  side.className = "side";
  side.dataset.testid = "side";
  workspace.append(stage, side);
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
  side.append(
    calibrationPanel.element,
    datasetsPanel.element,
    autotracePanel.element,
    zonesPanel.element,
    pointsTable.element,
  );
  const help = createHelpPanel(editor);
  app.append(help.element);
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
    side.hidden = !open;
    options.hidden = !open;
    hintLine.hidden = !open;
    if (open) {
      const mode = editor.mode();
      calibrationPanel.element.hidden = mode !== "calibrate";
      if (mode === "calibrate") calibrationPanel.update();
      datasetsPanel.update();
      autotracePanel.update();
      zonesPanel.update();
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
    add(button("Clear crop", "Clear the Crop region", () => act(() => editor.clearCrop())));
    add(button("Fit", "Fit the shown region to the canvas", () => act(() => editor.fit())));
    add(button("Save", "Save the Project file", save, "save"));
    // Ticket 10 replaces this with the full Export (JSON, CSV, Overlay, all Figures).
    add(button("Export JSON", "Download the WebPlotDigitizer JSON of the shown Figure", exportJson, "export-json"));
  }

  /** The View options that are not part of a Project: Snap, Loupe, Help, and the pointer readout. */
  function buildOptions(): void {
    const snap = document.createElement("label");
    const snapBox = document.createElement("input");
    snapBox.type = "checkbox";
    snapBox.checked = true; // the binding starts with Snap on
    snapBox.dataset.testid = "snap";
    snapBox.addEventListener("change", () => {
      editor.setSnap(snapBox.checked);
      view.invalidate();
    });
    snap.append(snapBox, " Snap");
    snap.title = "Calibration clicks and cross drags snap to lines and crossings; hold Alt to place freely";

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
    options.append(snap, loupeSelect, always, helpButton, readout);
  }

  function showReadout(): void {
    readout.textContent = editor.tabCount() > 0 ? editor.readout() : "";
  }

  function exportJson(): void {
    const files = editor.exportFigure();
    try {
      for (const f of files) {
        if (!f.name.endsWith(".json")) continue;
        const url = URL.createObjectURL(new Blob([f.bytes as BlobPart], { type: "application/json" }));
        const a = document.createElement("a");
        a.href = url;
        a.download = f.name;
        a.click();
        URL.revokeObjectURL(url);
      }
    } finally {
      for (const f of files) f.free();
    }
    refresh();
  }

  function act(run: () => unknown): void {
    run();
    refresh();
  }

  function save(): void {
    try {
      const bytes = editor.saveProjectFile();
      const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: "application/zip" }));
      const a = document.createElement("a");
      a.href = url;
      a.download = editor.projectFileName();
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      say(String(err), true);
    }
    refresh();
  }

  async function openFile(file: File, addToProject = false): Promise<void> {
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      if (isProjectFile(file.name, bytes)) {
        editor.openProjectFile(bytes);
      } else if (addToProject && !startShown && editor.tabCount() > 0) {
        editor.addFigure(file.name, bytes, Date.now());
      } else {
        editor.openImage(file.name, bytes, Date.now());
      }
      startShown = false;
    } catch (err) {
      say(String(err instanceof Error ? err.message : err), true);
      view.invalidate();
      return;
    }
    refresh();
    view.resize(stage);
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
    for (const f of Array.from(e.dataTransfer?.files ?? [])) void openFile(f);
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

start().catch((err) => {
  document.body.textContent = `digiplot could not start: ${err}`;
});
