// The build date of this page, set by Vite's `define` (vite.config.ts, vitest.config.ts).
declare const __BUILD_DATE__: string;

/** "built YYYY-MM-DD HH:MM UTC" for an ISO date, in UTC whatever the viewer's time zone. */
export function buildText(iso: string = __BUILD_DATE__): string {
  const d = new Date(iso);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `built ${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())} UTC`;
}
