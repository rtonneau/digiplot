// The canvas: draws what `Editor.scene()` says and forwards pointer, wheel and key input to the
// binding. All behaviour (zoom, pan, fit, crop) lives in the binding; nothing is decided here.
import { drawLoupe, type LoupeInfo } from "./loupe";
import type { Editor, Scene } from "./wasm";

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
    this.editor.pointerDown(e.button, x, y, this.spaceHeld);
    this.changed();
  }

  private pointerMove(e: PointerEvent): void {
    const [x, y] = this.at(e);
    this.editor.pointerMove(x, y, e.altKey);
    this.invalidate();
    this.onHover();
  }

  private pointerUp(e: PointerEvent): void {
    const [x, y] = this.at(e);
    this.editor.pointerUp(e.button, x, y, e.altKey);
    if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
    this.changed();
  }

  private cancel(): void {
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
      ctx.strokeStyle = "#2a9d8f";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.arc(toX(s.x), toY(s.y), 6, 0, Math.PI * 2);
      ctx.stroke();
    }
    const loupe = this.editor.loupe() as LoupeInfo | null;
    if (loupe) drawLoupe(ctx, loupe, this.bitmap && this.bitmapKey === key ? this.bitmap : null);
  }
}
