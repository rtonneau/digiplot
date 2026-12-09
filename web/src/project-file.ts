// The Project file (`<name>.digiplot.zip`): Save downloads it, Open reopens one in a tab. The
// zip itself is made and read by the binding (digiplot-core); this only moves the bytes.
import { download } from "./export";
import type { Editor } from "./wasm";

/** True for a zip: by its first bytes, or by its name. */
export function isProjectFile(name: string, bytes: Uint8Array): boolean {
  const zip = bytes.length > 3 && bytes[0] === 0x50 && bytes[1] === 0x4b;
  return zip || name.toLowerCase().endsWith(".zip");
}

/** Save the shown Project as a Project file download; the tab is then clean. Throws on a refusal. */
export function saveProjectFile(editor: Editor): void {
  const bytes = editor.saveProjectFile();
  download(editor.projectFileName(), bytes, "application/zip");
}

/** Open `bytes` as a Project file in a new tab. Throws on a refusal (the message says why). */
export function openProjectFile(editor: Editor, bytes: Uint8Array): void {
  editor.openProjectFile(bytes);
}
