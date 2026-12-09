// Loads the binding built into web/pkg (bash scripts/build-wasm.sh) and makes the one Editor.
import init, { Editor } from "../pkg/digiplot_wasm.js";

export type { Editor };

export async function createEditor(): Promise<Editor> {
  await init();
  return new Editor();
}

// The shapes the binding returns as plain objects (see crates/digiplot-wasm/src/lib.rs).
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Scene {
  mode: string;
  imageWidth: number;
  imageHeight: number;
  view: {
    zoom: number;
    offsetX: number;
    offsetY: number;
    viewportWidth: number;
    viewportHeight: number;
    region: Rect;
  };
  crosses: { x: number; y: number; tag: string; pending: boolean; xAxis: boolean }[];
  points: {
    x: number;
    y: number;
    dataset: number;
    index: number;
    colour: string;
    selected: boolean;
    active: boolean;
  }[];
  crop: Rect | null;
  cropDrag: Rect | null;
  snapPreview: { x: number; y: number; kind: string } | null;
  /** The pointer over the canvas (screen pixels) and the brush radius (image pixels). */
  pointer: [number, number] | null;
  brushRadius: number;
}

export interface TabInfo {
  id: number;
  title: string;
  dirty: boolean;
  active: boolean;
}

export interface ProjectInfo {
  name: string;
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
  activeFigure: number;
}
