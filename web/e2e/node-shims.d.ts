// The e2e reads fixtures with these two Node modules; only what it uses is declared (the web
// package has no @types/node).
declare module "node:fs" {
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function readFileSync(path: string): { equals(other: unknown): boolean };
}
declare module "node:path" {
  const path: { resolve(...parts: string[]): string; join(...parts: string[]): string };
  export default path;
}
