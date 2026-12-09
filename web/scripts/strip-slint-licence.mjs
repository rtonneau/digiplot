// The shared about.hbs always carries the Slint licence section, which the desktop app needs.
// The Web app uses no Slint (ADR 0011), so this drops that section from its generated page.
import { readFileSync, writeFileSync } from "node:fs";

const file = process.argv[2];
const html = readFileSync(file, "utf8");
const start = html.indexOf("<h2>Slint Royalty-free");
const end = html.indexOf("<h2>Overview of the other licences</h2>");
if (start < 0 || end < 0 || end < start) {
  console.error(`strip-slint-licence: section markers not found in ${file}; update this script with about.hbs`);
  process.exit(1);
}
writeFileSync(file, html.slice(0, start) + html.slice(end));
