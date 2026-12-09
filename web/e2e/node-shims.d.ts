// The e2e reads and writes fixtures and evidence with these two Node modules; only what it uses is
// declared (the web package has no @types/node).
declare module "node:fs" {
  export function readFileSync(path: string, encoding: "utf8"): string;
  export function readFileSync(path: string): Uint8Array & { equals(other: unknown): boolean };
  export function writeFileSync(path: string, data: string): void;
  export function mkdirSync(path: string, options: { recursive: boolean }): void;
}
declare module "node:path" {
  const path: { resolve(...parts: string[]): string; join(...parts: string[]): string; dirname(p: string): string };
  export default path;
}
declare module "node:zlib" {
  export function inflateRawSync(data: Uint8Array): Uint8Array;
}
// The Playwright configs read CI from the environment.
declare const process: { env: Record<string, string | undefined> };
