// The Loupe: a square that magnifies the image around the pointer. Where it sits, its
// magnification and the pixel at its centre come from the binding (`Editor.loupe()`); the page
// only draws it.
import type { Rect } from "./wasm";

export interface LoupeInfo {
  visible: boolean;
  x: number;
  y: number;
  zoom: number;
  imageX: number;
  imageY: number;
  size: number;
}

export const LOUPE_FACTORS: { value: number; label: string }[] = [
  { value: 0, label: "Loupe off" },
  { value: 2, label: "Loupe 2×" },
  { value: 4, label: "Loupe 4×" },
  { value: 8, label: "Loupe 8×" },
];

/** The image pixels the Loupe shows: its square, `size / zoom` image pixels wide, centred on the pixel under the pointer. */
export function loupeSource(l: LoupeInfo): Rect {
  const side = l.size / l.zoom;
  return { x: l.imageX - side / 2, y: l.imageY - side / 2, width: side, height: side };
}

export function drawLoupe(ctx: CanvasRenderingContext2D, l: LoupeInfo, bitmap: ImageBitmap | null): void {
  if (!l.visible || l.zoom <= 0) return;
  ctx.save();
  ctx.beginPath();
  ctx.rect(l.x, l.y, l.size, l.size);
  ctx.clip();
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(l.x, l.y, l.size, l.size);
  if (bitmap) {
    const s = loupeSource(l);
    ctx.imageSmoothingEnabled = false;
    // The source may stick out of the image: clip it and place the part that is left.
    const x0 = Math.max(0, s.x);
    const y0 = Math.max(0, s.y);
    const x1 = Math.min(bitmap.width, s.x + s.width);
    const y1 = Math.min(bitmap.height, s.y + s.height);
    if (x1 > x0 && y1 > y0) {
      ctx.drawImage(
        bitmap,
        x0,
        y0,
        x1 - x0,
        y1 - y0,
        l.x + (x0 - s.x) * l.zoom,
        l.y + (y0 - s.y) * l.zoom,
        (x1 - x0) * l.zoom,
        (y1 - y0) * l.zoom,
      );
    }
  }
  const cx = l.x + l.size / 2;
  const cy = l.y + l.size / 2;
  ctx.strokeStyle = "#e5383b";
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(cx - 10, cy);
  ctx.lineTo(cx + 10, cy);
  ctx.moveTo(cx, cy - 10);
  ctx.lineTo(cx, cy + 10);
  ctx.stroke();
  ctx.restore();
  ctx.strokeStyle = "#ffffff";
  ctx.lineWidth = 2;
  ctx.strokeRect(l.x, l.y, l.size, l.size);
}
