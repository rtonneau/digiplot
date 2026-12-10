// The About dialog: the version of the build and the generated licence lists (`npm run licences`).
import { version } from "../pkg/digiplot_wasm.js";
import { buildText } from "./build-info";

/** Where the generated lists are served from (web/public). */
export const LICENCE_FILES = [
  { href: "licences-rust.html", label: "Licences of the Rust crates" },
  { href: "licences-npm.txt", label: "Licences of the npm packages" },
] as const;

export function createAboutDialog(): { element: HTMLDialogElement; open(): void } {
  const dialog = document.createElement("dialog");
  dialog.className = "about-dialog";
  dialog.dataset.testid = "about-dialog";
  const title = document.createElement("h3");
  title.textContent = "About digiplot";
  const text = document.createElement("p");
  text.dataset.testid = "about-version";
  text.textContent = `digiplot ${version()} · ${buildText()}`;
  const blurb = document.createElement("p");
  blurb.textContent =
    "Digitise the curves of a plot image: calibrate the axes, pick points, export them. Licensed MIT OR Apache-2.0.";
  const list = document.createElement("ul");
  for (const f of LICENCE_FILES) {
    const li = document.createElement("li");
    const a = document.createElement("a");
    a.href = f.href;
    a.target = "_blank";
    a.rel = "noopener";
    a.textContent = f.label;
    a.dataset.testid = `about-${f.href.replace(/\..*$/, "")}`;
    li.append(a);
    list.append(li);
  }
  const close = document.createElement("button");
  close.type = "button";
  close.textContent = "Close";
  close.addEventListener("click", () => dialog.close());
  dialog.append(title, text, blurb, list, close);
  return { element: dialog, open: () => dialog.showModal() };
}
