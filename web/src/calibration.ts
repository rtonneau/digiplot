// The Calibrate panel: the four value fields, Apply, Recalibrate, the axis options and the status.
// What a run is, what Apply accepts and every message come from the binding.
import type { Editor } from "./wasm";

export interface SlotInfo {
  name: string;
  set: boolean;
  px: number;
  py: number;
  value: number;
}

export interface CalibrationInfo {
  run: boolean;
  placed: number;
  needed: number;
  nextSlot: string | null;
  values: [string, string, string, string];
  canApply: boolean;
  status: string;
  selectedSlot: string | null;
  sharedOrigin: boolean;
  rotationCorrection: boolean;
  xLog: boolean;
  yLog: boolean;
  slots: SlotInfo[];
}

const SLOTS = ["X1", "X2", "Y1", "Y2"] as const;

function checkbox(label: string, testid: string, change: (on: boolean) => void): [HTMLLabelElement, HTMLInputElement] {
  const wrap = document.createElement("label");
  const input = document.createElement("input");
  input.type = "checkbox";
  input.dataset.testid = testid;
  input.addEventListener("change", () => change(input.checked));
  wrap.append(input, ` ${label}`);
  return [wrap, input];
}

export class CalibrationPanel {
  readonly element = document.createElement("section");
  private readonly inputs: HTMLInputElement[] = [];
  private readonly places: HTMLElement[] = [];
  private readonly runInfo = document.createElement("p");
  private readonly statusLine = document.createElement("p");
  private readonly apply = document.createElement("button");
  private readonly shared: HTMLInputElement;
  private readonly rotation: HTMLInputElement;
  private readonly xLog: HTMLInputElement;
  private readonly yLog: HTMLInputElement;

  constructor(
    private readonly editor: Editor,
    private readonly onChange: () => void,
  ) {
    const el = this.element;
    el.className = "panel calibration-panel";
    el.dataset.testid = "calibration-panel";
    const title = document.createElement("h3");
    title.textContent = "Calibration";
    el.append(title);

    const grid = document.createElement("div");
    grid.className = "value-grid";
    for (const name of SLOTS) {
      const label = document.createElement("label");
      label.textContent = name;
      const input = document.createElement("input");
      input.type = "text";
      input.inputMode = "decimal";
      input.dataset.testid = `cal-${name}`;
      input.setAttribute("aria-label", `${name} value`);
      input.addEventListener("input", () => this.edited());
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter") this.applyValues();
        if (e.key === "Escape") input.blur();
      });
      const place = document.createElement("span");
      place.className = "place";
      this.inputs.push(input);
      this.places.push(place);
      grid.append(label, input, place);
    }
    el.append(grid);

    this.runInfo.dataset.testid = "cal-run";
    this.statusLine.dataset.testid = "cal-status";
    this.statusLine.className = "cal-status";

    const buttons = document.createElement("div");
    buttons.className = "row";
    this.apply.type = "button";
    this.apply.textContent = "Apply";
    this.apply.dataset.testid = "cal-apply";
    this.apply.addEventListener("click", () => this.applyValues());
    const recal = document.createElement("button");
    recal.type = "button";
    recal.textContent = "Recalibrate";
    recal.dataset.testid = "cal-recalibrate";
    recal.addEventListener("click", () => {
      this.editor.recalibrate();
      this.onChange();
    });
    buttons.append(this.apply, recal);

    const [sharedLabel, shared] = checkbox("Shared origin", "cal-shared", (on) => this.act(() => this.editor.setSharedOrigin(on)));
    const [rotationLabel, rotation] = checkbox("Rotation correction", "cal-rotation", (on) =>
      this.act(() => this.editor.setRotationCorrection(on)),
    );
    const [xLabel, xLog] = checkbox("X log10", "cal-xlog", (on) => this.act(() => this.editor.setScale(true, on)));
    const [yLabel, yLog] = checkbox("Y log10", "cal-ylog", (on) => this.act(() => this.editor.setScale(false, on)));
    this.shared = shared;
    this.rotation = rotation;
    this.xLog = xLog;
    this.yLog = yLog;
    const options = document.createElement("div");
    options.className = "options";
    options.append(sharedLabel, rotationLabel, xLabel, yLabel);

    el.append(this.runInfo, buttons, options, this.statusLine);
  }

  private act(run: () => unknown): void {
    run();
    this.onChange();
  }

  private texts(): string[] {
    return this.inputs.map((i) => i.value);
  }

  private edited(): void {
    this.editor.setCalibrationValues(this.texts());
    this.onChange();
  }

  private applyValues(): void {
    this.editor.applyCalibration(this.texts());
    this.onChange();
  }

  /** Show the binding's Calibration state (inputs being typed in are left alone). */
  update(): void {
    const c = this.editor.calibration() as CalibrationInfo | null;
    if (!c) return;
    c.values.forEach((text, i) => {
      const input = this.inputs[i];
      if (document.activeElement !== input && input.value !== text) input.value = text;
    });
    c.slots.forEach((s, i) => {
      this.places[i].textContent = s.set ? `at ${Math.round(s.px)}, ${Math.round(s.py)}` : "";
    });
    this.runInfo.textContent = c.run
      ? c.nextSlot
        ? `Run: click ${c.nextSlot} (${c.placed} of ${c.needed} placed).`
        : `Run: ${c.placed} of ${c.needed} placed; type the values and Apply.`
      : "";
    this.statusLine.textContent = c.status;
    this.shared.checked = c.sharedOrigin;
    this.rotation.checked = c.rotationCorrection;
    this.xLog.checked = c.xLog;
    this.yLog.checked = c.yLog;
  }
}
