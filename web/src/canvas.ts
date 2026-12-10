// The canvas: draws what `Editor.scene()` says and forwards pointer, wheel and key input to the
// binding. All behaviour (zoom, pan, fit, crop) lives in the binding; nothing is decided here.
import { drawLoupe, type LoupeInfo } from "./loupe";
import type { Editor, Rect, Scene } from "./wasm";
import type { ZoneShape } from "./zones";

const BACKGROUND = "#1d2a30";
const CROP_DIM = "rgba(0, 0, 0, 0.56)";
const CROP_OUTLINE = "#ffb000";

export class CanvasView {
  private readonly ctx: CanvasRenderingContext2D;
  private bitmap: ImageBitmap | null = null;
  private bitmapKey = "";
  private loading = "";
  private frame = 0;
  private spaceHeld = false;
  private cssWidth = 0;
  private cssHeight = 0;
  private resizeObserver: ResizeObserver | null = null;
  /** How Zone mode paints: the core's brush, or a rectangle or circle dragged out here. */
  zoneShape: ZoneShape = "brush";
  /** A rectangle or circle being dragged (screen pixels); the binding adds it when released. */
  private shapeDrag: { x0: number; y0: number; x1: number; y1: number; ctrl: boolean; shift: boolean } | null = null;
  private zoneKey = "";
  private zoneBitmap: ImageBitmap | null = null;
  private zoneRect: Rect | null = null;
  private zoneLoading = "";

  constructor(
    readonly canvas: HTMLCanvasElement,
    private readonly editor: Editor,
    private readonly onChange: () => void,
    private readonly onHover: () => void = () => {},
  ) {
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("This browser has no 2D canvas.");
    this.ctx = ctx;
    canvas.addEventListener("pointerdown", (e) => this.pointerDown(e));
    canvas.addEventListener("pointermove", (e) => this.pointerMove(e));
    canvas.addEventListener("pointerup", (e) => this.pointerUp(e));
    canvas.addEventListener("pointercancel", () => this.cancel());
    canvas.addEventListener("lostpointercapture", () => this.cancel());
    canvas.addEventListener("pointerleave", () => {
      this.editor.pointerLeave();
      this.invalidate();
      this.onHover();
    });
    canvas.addEventListener("wheel", (e) => this.wheel(e), { passive: false });
    canvas.addEventListener("contextmenu", (e) => e.preventDefault());
    window.addEventListener("keydown", (e) => {
      if (e.code === "Space") this.spaceHeld = true;
    });
    window.addEventListener("keyup", (e) => {
      if (e.code === "Space") this.spaceHeld = false;
    });
    window.addEventListener("blur", () => {
      this.spaceHeld = false;
      this.cancel();
    });
  }

  /** Follow the size of `host` (CSS pixels); the backing store is scaled by devicePixelRatio. */
  observe(host: HTMLElement): void {
    this.resizeObserver = new ResizeObserver(() => this.resize(host));
    this.resizeObserver.observe(host);
    this.resize(host);
  }

  resize(host: HTMLElement): void {
    const width = Math.max(1, Math.floor(host.clientWidth));
    const height = Math.max(1, Math.floor(host.clientHeight));
    const dpr = window.devicePixelRatio || 1;
    this.cssWidth = width;
    this.cssHeight = height;
    this.canvas.style.width = `${width}px`;
    this.canvas.style.height = `${height}px`;
    this.canvas.width = Math.round(width * dpr);
    this.canvas.height = Math.round(height * dpr);
    this.editor.setViewport(width, height);
    this.invalidate();
  }

  /** Ask for a redraw on the next frame. */
  invalidate(): void {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      this.draw();
    });
  }

  private at(e: MouseEvent): [number, number] {
    const r = this.canvas.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }

  private pointerDown(e: PointerEvent): void {
    const [x, y] = this.at(e);
    this.canvas.setPointerCapture(e.pointerId);
    if (e.button === 0 && !this.spaceHeld && this.zoneShape !== "brush" && this.editor.mode() === "zone" && !this.editor.eyedropperArmed()) {
      // Ctrl (or Cmd) and Shift at the start choose Exclude and Erase for this drag only.
      this.shapeDrag = { x0: x, y0: y, x1: x, y1: y, ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey };
      this.invalidate();
      return;
    }
    this.editor.pointerDown(e.button, x, y, this.spaceHeld, e.ctrlKey || e.metaKey, e.shiftKey);
    this.changed();
  }

  private pointerMove(e: PointerEvent): void {
    const [x, y] = this.at(e);
    this.editor.pointerMove(x, y, e.altKey);
    if (this.shapeDrag) {
      this.shapeDrag.x1 = x;
      this.shapeDrag.y1 = y;
    }
    this.invalidate();
    this.onHover();
  }

  private pointerUp(e: PointerEvent): void {
    const [x, y] = this.at(e);
    const drag = this.shapeDrag;
    if (drag) {
      this.shapeDrag = null;
      if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
      // A click that did not drag adds nothing.
      if (Math.hypot(x - drag.x0, y - drag.y0) >= 3) {
        this.editor.addZoneShape(this.zoneShape, drag.x0, drag.y0, x, y, drag.ctrl, drag.shift);
      }
      this.changed();
      return;
    }
    this.editor.pointerUp(e.button, x, y, e.altKey);
    if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
    this.changed();
  }

  private cancel(): void {
    this.shapeDrag = null;
    this.editor.pointerCancel();
    this.invalidate();
  }

  private wheel(e: WheelEvent): void {
    e.preventDefault();
    const [x, y] = this.at(e);
    const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? this.cssHeight : 1;
    // The binding's delta is positive for a turn that zooms in (as in the Slint app); the DOM's
    // deltaY is positive when scrolling down, so the sign flips here.
    this.editor.wheel(x, y, -e.deltaY * unit);
    this.invalidate();
  }

  private changed(): void {
    this.invalidate();
    this.onChange();
  }

  /** The shown Figure's image, decoded once per tab and Figure. */
  private async ensureBitmap(key: string): Promise<void> {
    if (key === this.bitmapKey || key === this.loading) return;
    this.loading = key;
    try {
      const bytes = this.editor.imageBytes();
      const bitmap = await createImageBitmap(new Blob([bytes as BlobPart]));
      if (this.loading === key) {
        this.bitmap?.close();
        this.bitmap = bitmap;
        this.bitmapKey = key;
        this.invalidate();
      } else {
        bitmap.close();
      }
    } catch {
      this.loading = "";
    }
  }

  /** The Trace zone overlay as a bitmap, rebuilt only when the binding's key for it changes. */
  private ensureZoneBitmap(figure: string): string {
    const zones = this.editor.zoneKey();
    const key = zones && `${figure}|${zones}`;
    if (key === this.zoneKey || key === this.zoneLoading) return key;
    if (!key) {
      this.zoneBitmap?.close();
      this.zoneBitmap = null;
      this.zoneRect = null;
      this.zoneKey = "";
      return key;
    }
    const rect = this.editor.zoneRect() as Rect | null;
    const rgba = this.editor.zoneRgba();
    if (!rect || rgba.length === 0) return key;
    this.zoneLoading = key;
    const data = new ImageData(new Uint8ClampedArray(rgba.buffer as ArrayBuffer), rect.width, rect.height);
    void createImageBitmap(data).then((bitmap) => {
      if (this.zoneLoading !== key) {
        bitmap.close();
        return;
      }
      this.zoneBitmap?.close();
      this.zoneBitmap = bitmap;
      this.zoneRect = rect;
      this.zoneKey = key;
      this.zoneLoading = "";
      this.invalidate();
    });
    return key;
  }

  private figureKey(scene: Scene): string {
    const tab = (this.editor.tabs() as { id: number; active: boolean }[]).find((t) => t.active);
    const project = this.editor.project() as { activeFigure: number } | null;
    return `${tab?.id}:${project?.activeFigure}:${scene.imageWidth}x${scene.imageHeight}`;
  }

  draw(): void {
    const dpr = window.devicePixelRatio || 1;
    const ctx = this.ctx;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = BACKGROUND;
    ctx.fillRect(0, 0, this.cssWidth, this.cssHeight);
    const scene = this.editor.scene() as Scene | null;
    if (!scene) return;
    const key = this.figureKey(scene);
    void this.ensureBitmap(key);
    const { zoom, offsetX, offsetY, region } = scene.view;
    const sx = region.x * zoom + offsetX;
    const sy = region.y * zoom + offsetY;
    const sw = region.width * zoom;
    const sh = region.height * zoom;
    if (this.bitmap && this.bitmapKey === key) {
      ctx.imageSmoothingEnabled = zoom < 3;
      ctx.drawImage(this.bitmap, region.x, region.y, region.width, region.height, sx, sy, sw, sh);
    } else {
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(sx, sy, sw, sh);
    }
    const toX = (ix: number) => ix * zoom + offsetX;
    const toY = (iy: number) => iy * zoom + offsetY;

    if (scene.mode === "crop" && scene.crop) {
      const c = scene.crop;
      ctx.fillStyle = CROP_DIM;
      ctx.fillRect(sx, sy, sw, toY(c.y) - sy);
      ctx.fillRect(sx, toY(c.y + c.height), sw, sy + sh - toY(c.y + c.height));
      ctx.fillRect(sx, toY(c.y), toX(c.x) - sx, c.height * zoom);
      ctx.fillRect(toX(c.x + c.width), toY(c.y), sx + sw - toX(c.x + c.width), c.height * zoom);
      ctx.strokeStyle = CROP_OUTLINE;
      ctx.lineWidth = 2;
      ctx.strokeRect(toX(c.x), toY(c.y), c.width * zoom, c.height * zoom);
    }
    if (scene.cropDrag) {
      const d = scene.cropDrag;
      ctx.strokeStyle = CROP_OUTLINE;
      ctx.lineWidth = 2;
      ctx.setLineDash([6, 4]);
      ctx.strokeRect(toX(d.x), toY(d.y), d.width * zoom, d.height * zoom);
      ctx.setLineDash([]);
    }

    const zoneKey = this.ensureZoneBitmap(key);
    if (zoneKey && this.zoneBitmap && this.zoneRect && zoneKey === this.zoneKey) {
      const z = this.zoneRect;
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(this.zoneBitmap, toX(z.x), toY(z.y), z.width * zoom, z.height * zoom);
    }
    if (this.shapeDrag) this.drawShapeDrag(ctx, this.shapeDrag);
    if (scene.mode === "zone" && this.zoneShape === "brush" && scene.pointer && !this.shapeDrag) {
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(scene.pointer[0], scene.pointer[1], Math.max(scene.brushRadius * zoom, 1), 0, Math.PI * 2);
      ctx.stroke();
    }

    // The Marker lists: a small square in the Dataset colour, a selected one framed (as on the
    // desktop); the Marker box being dragged is dashed like the Crop one.
    for (const m of scene.markers) {
      const x = toX(m.x);
      const y = toY(m.y);
      const side = m.active ? 12 : 10;
      if (m.selected) {
        ctx.strokeStyle = "#000000";
        ctx.lineWidth = 1;
        ctx.strokeRect(x - 11, y - 11, 22, 22);
        ctx.strokeStyle = CROP_OUTLINE;
        ctx.lineWidth = 3;
        ctx.strokeRect(x - 10, y - 10, 20, 20);
      }
      ctx.fillStyle = m.colour;
      ctx.fillRect(x - side / 2, y - side / 2, side, side);
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 1;
      ctx.strokeRect(x - side / 2, y - side / 2, side, side);
    }
    if (scene.markerDrag) {
      const d = scene.markerDrag;
      ctx.strokeStyle = CROP_OUTLINE;
      ctx.lineWidth = 2;
      ctx.setLineDash([6, 4]);
      ctx.strokeRect(toX(d.x), toY(d.y), d.width * zoom, d.height * zoom);
      ctx.setLineDash([]);
    }

    for (const p of scene.points) {
      ctx.beginPath();
      ctx.arc(toX(p.x), toY(p.y), 4, 0, Math.PI * 2);
      ctx.fillStyle = p.colour;
      ctx.fill();
      if (p.selected) {
        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = 2;
        ctx.stroke();
      }
    }
    ctx.font = "12px sans-serif";
    for (const c of scene.crosses) {
      const x = toX(c.x);
      const y = toY(c.y);
      ctx.strokeStyle = c.pending ? "#ff9f1c" : "#e5383b";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(x - 8, y);
      ctx.lineTo(x + 8, y);
      ctx.moveTo(x, y - 8);
      ctx.lineTo(x, y + 8);
      ctx.stroke();
      ctx.fillStyle = ctx.strokeStyle;
      ctx.fillText(c.tag, x + 10, y - 6);
    }
    if (scene.snapPreview) {
      const s = scene.snapPreview;
      const x = toX(s.x);
      const y = toY(s.y);
      ctx.strokeStyle = "#2a9d8f";
      ctx.lineWidth = 1;
      ctx.beginPath();
      if (s.kind === "marker") {
        // A Marker symbol centre: a square around the position.
        ctx.rect(x - 6, y - 6, 12, 12);
      } else if (s.kind === "curve") {
        // A curve: a diamond.
        ctx.moveTo(x, y - 7);
        ctx.lineTo(x + 7, y);
        ctx.lineTo(x, y + 7);
        ctx.lineTo(x - 7, y);
        ctx.closePath();
      } else if (s.kind === "vertical") {
        // A grid line: only its own line.
        ctx.moveTo(x, y - 9);
        ctx.lineTo(x, y + 9);
      } else if (s.kind === "horizontal") {
        ctx.moveTo(x - 9, y);
        ctx.lineTo(x + 9, y);
      } else {
        // A grid crossing: a cross with a ring.
        ctx.moveTo(x - 9, y);
        ctx.lineTo(x + 9, y);
        ctx.moveTo(x, y - 9);
        ctx.lineTo(x, y + 9);
        ctx.moveTo(x + 5, y);
        ctx.arc(x, y, 5, 0, Math.PI * 2);
      }
      ctx.stroke();
    }
    const loupe = this.editor.loupe() as LoupeInfo | null;
    if (loupe) drawLoupe(ctx, loupe, this.bitmap && this.bitmapKey === key ? this.bitmap : null);
  }

  private drawShapeDrag(ctx: CanvasRenderingContext2D, d: { x0: number; y0: number; x1: number; y1: number }): void {
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 2;
    ctx.setLineDash([6, 4]);
    if (this.zoneShape === "rect") {
      ctx.strokeRect(Math.min(d.x0, d.x1), Math.min(d.y0, d.y1), Math.abs(d.x1 - d.x0), Math.abs(d.y1 - d.y0));
    } else {
      ctx.beginPath();
      ctx.arc(d.x0, d.y0, Math.hypot(d.x1 - d.x0, d.y1 - d.y0), 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.setLineDash([]);
  }
}
