// Tests of the web binding (crates/digiplot-wasm), run on the built package in web/pkg:
//   bash scripts/build-wasm.sh && node --test crates/digiplot-wasm/tests-node/
//
// The Project files are made here from the golden fixtures of digiplot-core (a Project folder
// zipped without compression: the unwrapped layout the Project file reader accepts), so the
// binding is checked from the page's side: bytes in, bytes out.

import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import zlib from "node:zlib";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "../../../web/pkg");
const fixtures = path.resolve(here, "../../digiplot-core/tests/fixtures/projects");

const wasm = await import(pathToFileURL(path.join(pkg, "digiplot_wasm.js")).href);
wasm.initSync({ module: readFileSync(path.join(pkg, "digiplot_wasm_bg.wasm")) });
const { Editor } = wasm;

// ---- helpers ----

/** Every file under `dir` by `/`-separated relative name. */
function readTree(dir, prefix = "") {
  const out = new Map();
  for (const name of readdirSync(dir).sort()) {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) {
      for (const [k, v] of readTree(full, `${prefix}${name}/`)) out.set(k, v);
    } else {
      out.set(`${prefix}${name}`, readFileSync(full));
    }
  }
  return out;
}

/** A zip of `files` (a Map name -> Buffer), every entry stored (method 0). */
function zip(files) {
  const parts = [];
  const central = [];
  let offset = 0;
  for (const [name, data] of files) {
    const nameBytes = Buffer.from(name);
    const crc = zlib.crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(nameBytes.length, 26);
    parts.push(local, nameBytes, data);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0);
    entry.writeUInt16LE(20, 4);
    entry.writeUInt16LE(20, 6);
    entry.writeUInt32LE(crc, 16);
    entry.writeUInt32LE(data.length, 20);
    entry.writeUInt32LE(data.length, 24);
    entry.writeUInt16LE(nameBytes.length, 28);
    entry.writeUInt32LE(offset, 42);
    central.push(entry, nameBytes);
    offset += local.length + nameBytes.length + data.length;
  }
  const directory = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.size, 8);
  end.writeUInt16LE(files.size, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...parts, directory, end]);
}

const cases = readdirSync(fixtures)
  .filter((n) => statSync(path.join(fixtures, n)).isDirectory())
  .sort();

/** The golden files of a case by the name the Export writes (`x.wpd.json` is written `x.json`). */
function goldens(name) {
  const out = new Map();
  for (const [file, bytes] of readTree(path.join(fixtures, name, "golden"))) {
    out.set(file.replace(/\.wpd\.json$/, ".json"), bytes);
  }
  return out;
}

function projectFile(name) {
  return zip(readTree(path.join(fixtures, name, "project")));
}

/** A named-bytes list as a Map name -> Buffer (and free the wasm objects). */
function collect(list) {
  const out = new Map();
  for (const f of list) {
    out.set(f.name, Buffer.from(f.bytes));
    f.free();
  }
  return out;
}

function assertSameFiles(got, golden, what) {
  assert.deepEqual([...got.keys()].sort(), [...golden.keys()].sort(), `${what}: file names`);
  for (const [name, bytes] of golden) {
    assert.ok(got.get(name).equals(bytes), `${what}: ${name} is not byte for byte the golden file`);
  }
}

/** A PNG (RGB, 8 bits) of `width` x `height`, white with a black frame. */
function png(width, height) {
  const crcOf = (buf) => Buffer.from(new Uint8Array(new Uint32Array([zlib.crc32(buf)]).buffer)).reverse();
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type), data]);
    return Buffer.concat([len, body, crcOf(body)]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = 2;
  const raw = Buffer.alloc((width * 3 + 1) * height, 255);
  for (let y = 0; y < height; y++) {
    raw[y * (width * 3 + 1)] = 0; // filter: none
    for (let x = 0; x < width; x++) {
      if (x === 0 || y === 0 || x === width - 1 || y === height - 1) {
        raw.fill(0, y * (width * 3 + 1) + 1 + x * 3, y * (width * 3 + 1) + 4 + x * 3);
      }
    }
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", zlib.deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const close = (a, b, eps = 1e-6) => Math.abs(a - b) <= eps;

/** Screen position of image pixel (ix, iy) in the editor's scene. */
function screen(editor, ix, iy) {
  const { view } = editor.scene();
  return [ix * view.zoom + view.offsetX, iy * view.zoom + view.offsetY];
}

function click(editor, ix, iy, button = 0) {
  const [x, y] = screen(editor, ix, iy);
  editor.pointerMove(x, y, false);
  editor.pointerDown(button, x, y, false);
  editor.pointerUp(button, x, y, false);
}

// ---- tests ----

test("there are at least three golden fixtures", () => {
  assert.ok(cases.length >= 3, cases.join(", "));
});

for (const name of cases) {
  test(`fixture ${name}: opened as a Project file, the Exports are the golden files`, () => {
    const editor = new Editor();
    editor.openProjectFile(projectFile(name));
    assert.equal(editor.tabCount(), 1);
    const got = collect(editor.exportAll());
    assertSameFiles(got, goldens(name), `${name} (exportAll)`);
    editor.free();
  });

  test(`fixture ${name}: each Figure's own Export is the golden files`, () => {
    const editor = new Editor();
    editor.openProjectFile(projectFile(name));
    const figures = editor.project().figures;
    const golden = goldens(name);
    for (const figure of figures) {
      assert.ok(editor.switchFigure(figure.index));
      const got = collect(editor.exportFigure());
      assert.ok(got.size > 0);
      for (const [file, bytes] of got) {
        assert.ok(golden.get(file)?.equals(bytes), `${name}: ${file}`);
      }
    }
    editor.free();
  });

  test(`fixture ${name}: saved and reopened, the Exports are still the golden files`, () => {
    const editor = new Editor();
    editor.openProjectFile(projectFile(name));
    const saved = editor.saveProjectFile();
    assert.ok(saved.length > 0);
    assert.equal(editor.project().dirty, false);
    editor.openProjectFile(saved);
    assert.equal(editor.tabCount(), 2);
    assert.equal(editor.activeTab(), 1);
    assertSameFiles(collect(editor.exportAll()), goldens(name), `${name} (reopened)`);
    editor.free();
  });
}

test("a Project file that is not one is refused", () => {
  const editor = new Editor();
  assert.throws(() => editor.openProjectFile(new Uint8Array([1, 2, 3])));
  assert.equal(editor.tabCount(), 0);
  editor.free();
});

test("a fresh image: calibrate, pick, read back the scene, the Export and undo", () => {
  const editor = new Editor();
  editor.setViewport(800, 600);
  editor.openImage("curve.png", png(400, 300), Date.UTC(2026, 11, 9, 12, 0, 0));
  editor.setSnap(false);
  assert.equal(editor.tabCount(), 1);

  let scene = editor.scene();
  assert.equal(scene.imageWidth, 400);
  assert.equal(scene.imageHeight, 300);
  assert.ok(scene.view.zoom > 1);
  assert.deepEqual(scene.points, []);
  assert.equal(editor.project().name, "curve.png");

  // Calibrate: X1, X2, Y1, Y2 in turn, then the four values.
  assert.ok(editor.setMode("calibrate"));
  let cal = editor.calibration();
  assert.equal(cal.run, true);
  assert.equal(cal.nextSlot, "X1");
  click(editor, 50, 250);
  click(editor, 350, 250);
  click(editor, 50, 250);
  assert.equal(editor.calibration().placed, 3);
  assert.equal(editor.calibration().canApply, false);
  assert.equal(editor.applyCalibration(["0", "10", "0", "100"]), false, "three of four placed");
  assert.equal(editor.status().error, true);
  click(editor, 50, 50);
  cal = editor.calibration();
  assert.equal(cal.placed, 4);
  assert.equal(cal.canApply, true);
  assert.equal(scene.crosses.length, 0);
  assert.equal(editor.scene().crosses.length, 4);
  assert.ok(editor.scene().crosses.every((c) => c.pending));

  assert.ok(editor.applyCalibration(["0", "10", "0", "100"]));
  cal = editor.calibration();
  assert.equal(cal.run, false);
  assert.equal(cal.status, "Complete.");
  assert.deepEqual(
    cal.slots.map((s) => [s.name, s.px, s.py, s.value]),
    [
      ["X1", 50, 250, 0],
      ["X2", 350, 250, 10],
      ["Y1", 50, 250, 0],
      ["Y2", 50, 50, 100],
    ],
  );
  scene = editor.scene();
  assert.deepEqual(scene.crosses.map((c) => c.tag), ["X1 = 0.0", "X2 = 10.0", "Y1 = 0.0", "Y2 = 100.0"]);

  // Pick: the first click creates the first Dataset.
  assert.ok(editor.setMode("pick"));
  click(editor, 200, 250);
  click(editor, 200, 150);
  click(editor, 350, 50);
  scene = editor.scene();
  assert.equal(scene.points.length, 3);
  assert.ok(close(scene.points[0].x, 200, 1e-6) && close(scene.points[0].y, 250, 1e-6));
  assert.ok(close(scene.points[1].x, 200, 1e-6) && close(scene.points[1].y, 150, 1e-6));
  const datasets = editor.datasets();
  assert.equal(datasets.length, 1);
  assert.equal(datasets[0].name, "dataset 1");
  assert.equal(datasets[0].points, 3);
  const rows = editor.pointRows();
  assert.deepEqual(rows.map((r) => [r.x, r.y]), [["5.0", "0.0"], ["5.0", "50.0"], ["10.0", "100.0"]]);

  // Drag the last Point, then undo it.
  const [sx, sy] = screen(editor, 350, 50);
  editor.pointerDown(0, sx, sy, false);
  editor.pointerMove(sx - 40, sy + 20, false);
  editor.pointerUp(0, sx - 40, sy + 20, false);
  const moved = editor.scene().points.find((p) => p.index === 2);
  assert.ok(moved.x < 350 && moved.y > 50);
  assert.ok(editor.undo());
  const back = editor.scene().points.find((p) => p.index === 2);
  assert.ok(close(back.x, 350) && close(back.y, 50));

  // Right click deletes a Point; undo and redo bring it back and take it away.
  click(editor, 200, 150, 2);
  assert.equal(editor.scene().points.length, 2);
  assert.ok(editor.undo());
  assert.equal(editor.scene().points.length, 3);
  assert.ok(editor.redo());
  assert.equal(editor.scene().points.length, 2);
  assert.ok(editor.undo());

  // Keys: arrows nudge the selected Point; Escape deselects; Ctrl+Z undoes.
  assert.equal(editor.keyDown("Escape", false, false), "");
  click(editor, 200, 250);
  assert.equal(editor.selection().point, 0);
  editor.keyDown("ArrowRight", false, true);
  editor.keyDown("ArrowRight", false, true);
  const nudged = editor.scene().points.find((p) => p.index === 0);
  assert.ok(nudged.x > 200);
  assert.equal(editor.keyDown("z", true, false), "");
  assert.ok(close(editor.scene().points.find((p) => p.index === 0).x, 200));
  assert.equal(editor.keyDown("s", true, false), "save");

  // Metadata and the Dataset's name.
  assert.ok(editor.setMetadata("paper", "Smith 2020"));
  assert.equal(editor.metadata().find((f) => f.key === "paper").text, "Smith 2020");
  assert.ok(editor.renameDataset("OH"));
  assert.equal(editor.datasets()[0].name, "OH");
  assert.ok(editor.setColourHex("#ff0000"));
  assert.equal(editor.datasets()[0].colour, "#ff0000");
  assert.equal(editor.scene().points[0].colour, "#ff0000");

  // The Export: names and the values of the Points.
  const files = collect(editor.exportFigure());
  assert.deepEqual(
    [...files.keys()].map((n) => n.replace(/^.*?\./, "")).sort(),
    ["csv", "json", "overlay.png"],
  );
  const csv = files.get([...files.keys()].find((n) => n.endsWith(".csv"))).toString();
  const lines = csv.trim().split("\n");
  assert.equal(lines[0], "dataset,x,y");
  const values = lines.slice(1).map((l) => l.split(",").slice(1).map(Number));
  assert.equal(values.length, 3);
  assert.ok(values.some(([x, y]) => close(x, 5) && close(y, 0, 1e-6)));
  assert.ok(values.some(([x, y]) => close(x, 10) && close(y, 100, 1e-6)));
  const png8 = files.get([...files.keys()].find((n) => n.endsWith(".overlay.png")));
  assert.deepEqual([...png8.subarray(1, 4)], [0x50, 0x4e, 0x47]);

  // The image comes back as stored, for the page to draw.
  const stored = Buffer.from(editor.imageBytes());
  assert.deepEqual([...stored.subarray(1, 4)], [0x50, 0x4e, 0x47]);

  // Save, reopen: the same Points.
  assert.equal(editor.project().dirty, true);
  const saved = editor.saveProjectFile();
  assert.equal(editor.project().dirty, false);
  assert.match(editor.projectFileName(), /\.digiplot\.zip$/);
  editor.openProjectFile(saved);
  assert.equal(editor.datasets()[0].points, 3);
  assert.equal(editor.metadata().find((f) => f.key === "paper").text, "Smith 2020");

  // Tabs: switch back, close the reopened one.
  assert.equal(editor.tabs().length, 2);
  assert.ok(editor.switchTab(0));
  assert.ok(editor.closeTab(1));
  assert.equal(editor.tabCount(), 1);
  assert.equal(editor.activeTab(), 0);
  editor.free();
});

test("a cancelled press applies nothing and the next press and undo work", () => {
  const editor = new Editor();
  editor.setViewport(800, 600);
  editor.openImage("p.png", png(200, 100), 0);
  editor.setMode("pick");
  editor.setSnap(false); // the Dataset has no colour: a snapped click would be refused
  click(editor, 50, 50);
  assert.equal(editor.scene().points.length, 1);
  const [sx, sy] = screen(editor, 50, 50);
  editor.pointerDown(0, sx, sy, false);
  editor.pointerMove(sx + 40, sy + 20, false);
  editor.pointerCancel();
  editor.pointerUp(0, sx + 40, sy + 20, false);
  const p = editor.scene().points[0];
  assert.ok(close(p.x, 50) && close(p.y, 50), "the Point did not move");
  click(editor, 120, 60);
  assert.equal(editor.scene().points.length, 2);
  assert.ok(editor.undo());
  assert.equal(editor.scene().points.length, 1);
  editor.free();
});

test("view: zoom with the wheel, fit again, resize", () => {
  const editor = new Editor();
  editor.setViewport(500, 400);
  editor.openImage("v.png", png(100, 100), 0);
  const fitted = editor.scene().view.zoom;
  editor.wheel(250, 200, -120);
  const zoomed = editor.scene().view.zoom;
  assert.notEqual(zoomed, fitted);
  editor.setViewport(600, 500); // the user zoomed: no refit
  assert.equal(editor.scene().view.zoom, zoomed);
  editor.fit();
  assert.ok(editor.scene().view.zoom > 3 && editor.scene().view.zoom < 6);
  editor.free();
});

test("a pasted image is named after the time given", () => {
  const editor = new Editor();
  editor.openImage("", png(20, 20), Date.UTC(2026, 11, 9, 13, 14, 15));
  assert.equal(editor.project().name, "pasted-20261209-131415");
  editor.free();
});

test("Figures: add from an image, switch, rename, remove, undo", () => {
  const editor = new Editor();
  editor.openProjectFile(projectFile("multi-figure"));
  const before = editor.project().figures.length;
  editor.addFigure("extra.png", png(60, 40), 0);
  let project = editor.project();
  assert.equal(project.figures.length, before + 1);
  assert.equal(project.activeFigure, before);
  assert.equal(editor.scene().imageWidth, 60);
  assert.ok(editor.switchFigure(0));
  assert.ok(editor.switchFigure(before));
  assert.ok(editor.renameFigure("Panel B"));
  assert.equal(editor.project().figures[before].label, "Panel B");
  assert.ok(editor.removeFigure());
  assert.equal(editor.project().figures.length, before);
  assert.ok(editor.undo()); // brings the removed Figure back
  assert.equal(editor.project().figures.length, before + 1);
  assert.equal(editor.imageBytes().length > 0, true);
  // The added Figure survives a Save and a reopen with its image.
  const saved = editor.saveProjectFile();
  editor.openProjectFile(saved);
  assert.equal(editor.project().figures.length, before + 1);
  assert.ok(editor.switchFigure(before));
  assert.equal(editor.scene().imageWidth, 60);
  assert.throws(() => editor.addFigure("bad.png", new Uint8Array([1, 2, 3]), 0));
  editor.free();
});

test("the last Figure cannot be removed", () => {
  const editor = new Editor();
  editor.openImage("one.png", png(30, 30), 0);
  assert.equal(editor.removeFigure(), false);
  assert.equal(editor.status().error, true);
  editor.free();
});

test("Trace zones: the overlay of the zoned fixture, Auto-trace, clearing", () => {
  const editor = new Editor();
  editor.openProjectFile(projectFile("trace-zones"));
  assert.ok(editor.selectDataset(0));
  const rect = editor.zoneRect();
  assert.ok(rect, "the active Dataset has Trace zones");
  const rgba = editor.zoneRgba();
  assert.equal(rgba.length, rect.width * rect.height * 4);
  assert.ok(rgba.some((v) => v !== 0));

  const before = editor.datasets()[0].points;
  // The fixture curve is (200, 30, 30): give the Dataset that colour, as a user would.
  assert.ok(editor.colourFromImage(0));
  const traced = editor.autoTrace(0, "20", 0, true, true);
  assert.equal(traced, true);
  assert.equal(editor.datasets()[0].points, 20); // the 3 Points become the 20 asked for
  assert.equal(before, 3);
  assert.ok(editor.clearZones());
  assert.equal(editor.zoneRect(), null);
  assert.ok(editor.undo());
  assert.ok(editor.zoneRect());

  // Painting a stroke in Zone mode adds one stamp.
  editor.setViewport(800, 600);
  const stamps = editor.datasets()[0].zones;
  editor.setBrush(0);
  assert.equal(editor.mode(), "zone");
  const [x, y] = screen(editor, 30, 30);
  editor.pointerDown(0, x, y, false);
  editor.pointerMove(x + 30, y + 10, false);
  editor.pointerUp(0, x + 30, y + 10, false);
  assert.equal(editor.datasets()[0].zones, stamps + 1);
  assert.equal(editor.setTraceMetric(1), true);
  assert.equal(editor.datasets()[0].metric, 1);
  editor.free();
});

test("Image colours, the Loupe and the zone-less scene", () => {
  const editor = new Editor();
  editor.setViewport(800, 600);
  editor.openImage("c.png", png(100, 80), 0);
  const colours = editor.imageColours();
  assert.equal(colours.length % 3, 0);
  assert.equal(editor.presetColours().length, 16 * 3);
  assert.equal(editor.zoneRect(), null);
  assert.equal(editor.zoneRgba().length, 0);

  editor.setLoupe(4, true);
  const [x, y] = screen(editor, 50, 40);
  editor.pointerMove(x, y, false);
  const loupe = editor.loupe();
  assert.equal(loupe.visible, true);
  assert.ok(close(loupe.imageX, 50, 1e-6) && close(loupe.imageY, 40, 1e-6));
  assert.ok(close(loupe.zoom, editor.scene().view.zoom * 4));
  const sample = editor.loupeSample(0, 0, 5);
  assert.equal(sample.length, 5 * 5 * 4);
  // The centre pixel of the sample (the image's corner) is the black frame; off-image is clear.
  assert.deepEqual([...sample.subarray((2 * 5 + 2) * 4, (2 * 5 + 2) * 4 + 4)], [0, 0, 0, 255]);
  assert.deepEqual([...sample.subarray(0, 4)], [0, 0, 0, 0]);
  editor.pointerLeave();
  assert.equal(editor.loupe().visible, false);
  editor.free();
});

test("metadata: a Shared field offers to reach the Figures that hold the old value", () => {
  const editor = new Editor();
  editor.openProjectFile(projectFile("multi-figure"));
  const offer = editor.setSharedMetadata("paper", "Shared Paper 1999");
  assert.ok(offer === null || Array.isArray(offer.figures));
  assert.equal(editor.sharedMetadata().find((f) => f.key === "paper").text, "Shared Paper 1999");
  if (offer) assert.ok(editor.applyShared("paper", offer.old));
  assert.equal(editor.setSharedMetadata("page", "3"), null, "page is not a Shared field");
  assert.equal(editor.status().error, true);
  editor.free();
});

test("shortcut help and modes", () => {
  const editor = new Editor();
  assert.ok(editor.shortcutHelp().length > 5);
  assert.equal(editor.setMode("pick"), false, "no tab open");
  editor.openImage("m.png", png(30, 30), 0);
  assert.equal(editor.setMode("nonsense"), false);
  assert.equal(editor.status().error, true);
  for (const m of ["crop", "calibrate", "pick", "zone", "marker", "navigate"]) {
    assert.ok(editor.setMode(m));
    assert.equal(editor.mode(), m);
  }
  editor.free();
});

/** A PNG (RGB, 8 bits) of `width` x `height` whose pixel (x, y) is `pixel(x, y)` as [r, g, b]. */
function pixelPng(width, height, pixel) {
  const crcOf = (buf) => Buffer.from(new Uint8Array(new Uint32Array([zlib.crc32(buf)]).buffer)).reverse();
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type), data]);
    return Buffer.concat([len, body, crcOf(body)]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = 2;
  const stride = width * 3 + 1;
  const raw = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const [r, g, b] = pixel(x, y);
      raw.set([r, g, b], y * stride + 1 + x * 3);
    }
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", zlib.deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

test("Pick clicks snap to a Marker symbol of the Dataset colour or are refused, Alt places freely, drags never snap", () => {
  const editor = new Editor();
  editor.setViewport(800, 800);
  // 80 x 80 white, one red disk (radius 5) centred on pixel (40, 40), whose centre is (39.5, 39.5).
  const image = pixelPng(80, 80, (x, y) =>
    (x - 39.5) ** 2 + (y - 39.5) ** 2 <= 25 ? [255, 0, 0] : [255, 255, 255],
  );
  editor.openImage("marker.png", image, 0);
  assert.ok(editor.addDataset("red"));
  assert.ok(editor.setColourHex("#ff0000"));
  assert.ok(editor.setMode("pick"));
  const near = [43, 38];
  const at = (editor, ix, iy, alt) => {
    const [x, y] = screen(editor, ix, iy);
    editor.pointerMove(x, y, alt);
    return [x, y];
  };

  // Hovering near the symbol previews the snap, of kind "marker", on its centre.
  at(editor, ...near, false);
  const preview = editor.scene().snapPreview;
  assert.equal(preview.kind, "marker");
  assert.ok(Math.abs(preview.x - 39.5) < 1 && Math.abs(preview.y - 39.5) < 1, `preview at ${preview.x}, ${preview.y}`);
  at(editor, ...near, true);
  assert.equal(editor.scene().snapPreview, null, "no preview with Alt");

  // A click lands on the centre.
  let [x, y] = at(editor, ...near, false);
  editor.pointerDown(0, x, y, false);
  editor.pointerUp(0, x, y, false);
  let points = editor.scene().points;
  assert.equal(points.length, 1);
  assert.ok(Math.abs(points[0].x - 39.5) < 1 && Math.abs(points[0].y - 39.5) < 1, `snapped to ${points[0].x}, ${points[0].y}`);

  // A click with nothing of the Dataset colour near is refused: no Point, an error status.
  [x, y] = at(editor, 10, 10, false);
  editor.pointerDown(0, x, y, false);
  editor.pointerUp(0, x, y, false);
  assert.equal(editor.scene().points.length, 1, "a refused click adds no Point");
  let status = editor.status();
  assert.equal(status.error, true);
  assert.match(status.text, /or hold Alt to place freely.$/);

  // With Alt it does not: the Point is where the pointer was.
  [x, y] = at(editor, ...near, true);
  editor.pointerDown(0, x, y, false); // the last argument is pan, Alt is given to pointerMove and pointerUp
  editor.pointerUp(0, x, y, true);
  points = editor.scene().points;
  assert.equal(points.length, 2);
  const free = points.find((p) => p.index === 1);
  assert.ok(close(free.x, near[0], 1e-6) && close(free.y, near[1], 1e-6), `free at ${free.x}, ${free.y}`);

  // With Snap off a click is free too.
  editor.setSnap(false);
  [x, y] = at(editor, 41, 42, false);
  editor.pointerDown(0, x, y, false);
  editor.pointerUp(0, x, y, false);
  const off = editor.scene().points.find((p) => p.index === 2);
  assert.ok(close(off.x, 41, 1e-6) && close(off.y, 42, 1e-6));
  editor.setSnap(true);

  // Dragging the free Point near the symbol never snaps: it is shown, and dropped, at the pointer.
  const [sx, sy] = screen(editor, near[0], near[1]);
  editor.pointerDown(0, sx, sy, false);
  const [tx, ty] = screen(editor, 36, 41);
  editor.pointerMove(tx, ty, false);
  const dragged = editor.scene().points.find((p) => p.index === 1);
  assert.ok(Math.abs(dragged.x - 36) < 0.5 && Math.abs(dragged.y - 41) < 0.5, "shown unsnapped while dragging");
  assert.equal(editor.scene().snapPreview, null, "no snap preview during a drag");
  editor.pointerUp(0, tx, ty, false);
  const dropped = editor.scene().points.find((p) => p.index === 1);
  assert.ok(Math.abs(dropped.x - 36) < 0.5 && Math.abs(dropped.y - 41) < 0.5, `dropped at ${dropped.x}, ${dropped.y}`);
  editor.free();
});

test("setSnapOptions: Markers only, Lines only on an empty circle, Grid never for Points", () => {
  const hover = (editor, ix, iy) => {
    const [x, y] = screen(editor, ix, iy);
    editor.pointerMove(x, y, false);
    return editor.scene().snapPreview;
  };
  const pickEditor = (name, image) => {
    const editor = new Editor();
    editor.setViewport(800, 800);
    editor.openImage(name, image, 0);
    assert.ok(editor.addDataset("red"));
    assert.ok(editor.setColourHex("#ff0000"));
    assert.ok(editor.setMode("pick"));
    return editor;
  };

  // A red disk: Markers snaps to its centre, Lines and Grid alone do not.
  const disk = pixelPng(80, 80, (x, y) => ((x - 39.5) ** 2 + (y - 39.5) ** 2 <= 25 ? [255, 0, 0] : [255, 255, 255]));
  let editor = pickEditor("disk.png", disk);
  editor.setSnapOptions(false, false, true);
  assert.equal(hover(editor, 43, 38)?.kind, "marker");
  editor.setSnapOptions(false, false, false);
  assert.equal(hover(editor, 43, 38), null, "no option, no preview");
  editor.free();

  // An empty red circle (a ring of radius 20): Lines snaps to its centre line, Markers does not.
  const ring = pixelPng(80, 80, (x, y) => {
    const r = Math.hypot(x - 39.5, y - 39.5);
    return Math.abs(r - 20) <= 1 ? [255, 0, 0] : [255, 255, 255];
  });
  editor = pickEditor("ring.png", ring);
  editor.setSnapOptions(false, true, false);
  const onRing = hover(editor, 60, 40);
  assert.equal(onRing?.kind, "curve");
  editor.setSnapOptions(false, false, true);
  assert.equal(hover(editor, 60, 40), null, "Markers does not take an empty circle");
  editor.free();

  // A horizontal black line: Grid is for the Calibration only, so a Point never previews it.
  const line = pixelPng(80, 80, (x, y) => (Math.abs(y - 40) <= 0.5 ? [0, 0, 0] : [255, 255, 255]));
  editor = pickEditor("line.png", line);
  editor.setSnapOptions(true, false, false);
  assert.equal(hover(editor, 30, 40.4), null);
  editor.setSnapOptions(true, true, true);
  assert.equal(hover(editor, 30, 40.4), null);
  // A click there is refused (the line is not the Dataset colour), whatever the options.
  const [lx, ly] = screen(editor, 30, 40.4);
  editor.pointerDown(0, lx, ly, false);
  editor.pointerUp(0, lx, ly, false);
  assert.equal(editor.scene().points.length, 0);
  assert.equal(editor.status().error, true);
  // Markers and Lines both off: refused, with its own reason.
  editor.setSnapOptions(true, false, false);
  editor.pointerDown(0, lx, ly, false);
  editor.pointerUp(0, lx, ly, false);
  assert.equal(editor.scene().points.length, 0);
  assert.match(editor.status().text, /Markers and Lines are both off/);
  editor.free();
});

test("Eyedropper: arm, a click reads a pixel colour (one undo step), off-image keeps it armed, Esc cancels", () => {
  const editor = new Editor();
  editor.setViewport(800, 800);
  const image = pixelPng(80, 80, (x, y) => (x < 40 ? [0, 128, 255] : [255, 255, 255]));
  editor.openImage("eye.png", image, 0);
  assert.equal(editor.eyedropperArmed(), false);
  assert.equal(editor.armEyedropper(), false, "no active Dataset: not armed");
  assert.ok(editor.addDataset("a"));
  assert.ok(editor.setColourHex("#ff0000"));
  assert.ok(editor.setMode("pick"));
  assert.equal(editor.armEyedropper(), true);
  assert.equal(editor.eyedropperArmed(), true);

  // A click off the image keeps it armed and sets the error status.
  editor.pointerDown(0, -50, -50, false);
  editor.pointerUp(0, -50, -50, false);
  assert.equal(editor.eyedropperArmed(), true);
  assert.equal(editor.status().error, true);
  assert.equal(editor.status().text, "Click on the image to read a colour. Esc cancels the eyedropper.");

  // A click on a pixel sets the colour, adds no Point, disarms.
  const [x, y] = screen(editor, 10, 10);
  editor.pointerDown(0, x, y, false);
  editor.pointerUp(0, x, y, false);
  assert.equal(editor.eyedropperArmed(), false);
  assert.equal(editor.scene().points.length, 0);
  assert.equal(editor.datasets()[0].colour, "#0080ff");
  assert.ok(editor.undo());
  assert.equal(editor.datasets()[0].colour, "#ff0000");

  // Esc, and cancelEyedropper, disarm; a click then places nothing of the eyedropper.
  assert.equal(editor.armEyedropper(), true);
  editor.keyDown("Escape", false, false);
  assert.equal(editor.eyedropperArmed(), false);
  assert.equal(editor.armEyedropper(), true);
  editor.cancelEyedropper();
  assert.equal(editor.eyedropperArmed(), false);
  editor.free();
});

/** A 200 x 200 white image with an open red ring (radius 10, 2 px wide) at each of `centres`. */
function ringsImage(centres) {
  return pixelPng(200, 200, (x, y) =>
    centres.some(([cx, cy]) => Math.abs(Math.hypot(x - cx, y - cy) - 10) <= 1) ? [255, 0, 0] : [255, 255, 255],
  );
}

const RINGS = [
  [40, 40],
  [100, 80],
  [160, 150],
];

/** The binding's Editor with the rings image and (unless `dataset` is false) an active red Dataset. */
function ringsEditor(dataset = true) {
  const editor = new Editor();
  editor.setViewport(800, 800);
  editor.openImage("rings.png", ringsImage(RINGS), 0);
  if (dataset) {
    assert.ok(editor.addDataset("red"));
    assert.ok(editor.setColourHex("#ff0000"));
  }
  return editor;
}

const markerAt = (m, [cx, cy]) => Math.abs(m.x - (cx + 0.5)) < 1 && Math.abs(m.y - (cy + 0.5)) < 1;

test("Marker list: Detect, rows, selection that pans, Add as Points, Remove, all undoable", () => {
  let editor = new Editor();
  editor.setViewport(800, 800);
  assert.equal(editor.markers(), null, "no tab open");
  assert.equal(editor.detectMarkers(), false);
  editor.free();

  // No Dataset yet: the panel says so and every Operation is refused on the status line.
  editor = ringsEditor(false);
  let panel = editor.markers();
  assert.equal(panel.hasDataset, false);
  assert.equal(panel.title, "Markers (no Dataset yet)");
  assert.equal(panel.addText, "Add as Points");
  assert.equal(panel.view, false);
  for (const refused of [() => editor.detectMarkers(), () => editor.markersToPoints(), () => editor.removeMarkers()]) {
    assert.equal(refused(), false);
    assert.equal(editor.status().error, true);
  }
  assert.equal(editor.addMarker(10, 10, 20, 20), false);
  editor.free();

  editor = ringsEditor();
  panel = editor.markers();
  assert.equal(panel.hasDataset, true);
  assert.equal(panel.title, "Markers of red (0)");
  assert.deepEqual([panel.canAdd, panel.canRemove, panel.rows.length], [false, false, 0]);
  assert.equal(editor.scene().markers.length, 0);

  // Detect lists the three rings, top to bottom, in one undo step, with no value until the
  // Calibration is complete.
  assert.ok(editor.detectMarkers(), editor.status().text);
  panel = editor.markers();
  assert.equal(panel.title, "Markers of red (3)");
  assert.equal(panel.addText, "Add all 3 as Points");
  assert.deepEqual(panel.rows.map((r) => r.kind), ["detected", "detected", "detected"]);
  assert.deepEqual(panel.rows.map((r) => [r.x, r.y]), [["—", "—"], ["—", "—"], ["—", "—"]]);
  const drawn = editor.scene().markers;
  assert.equal(drawn.length, 3);
  assert.ok(drawn.every((m) => m.colour === "#ff0000" && m.active && !m.selected));
  RINGS.forEach((c, i) => assert.ok(markerAt(drawn[i], c), `marker ${i} at ${drawn[i].x}, ${drawn[i].y}`));
  assert.ok(editor.undo());
  assert.equal(editor.markers().rows.length, 0);
  assert.ok(editor.redo());
  assert.equal(editor.markers().rows.length, 3);

  // A row click selects it and pans the view so the marker is at the canvas centre, zoom unchanged.
  const zoom = editor.scene().view.zoom;
  assert.ok(editor.selectMarker(2, false));
  const [sx, sy] = screen(editor, drawn[2].x, drawn[2].y);
  assert.ok(close(sx, 400, 1e-6) && close(sy, 400, 1e-6), `centred at ${sx}, ${sy}`);
  assert.equal(editor.scene().view.zoom, zoom);
  assert.deepEqual(editor.markers().rows.map((r) => r.selected), [false, false, true]);
  assert.deepEqual(editor.scene().markers.map((m) => m.selected), [false, false, true]);
  assert.equal(editor.markers().addText, "Add 1 selected as Points");
  assert.equal(editor.markers().canRemove, true);
  // Ctrl+click adds a row (and pans to it) and takes a selected one out.
  assert.ok(editor.selectMarker(0, true));
  assert.deepEqual(editor.markers().rows.map((r) => r.selected), [true, false, true]);
  assert.ok(editor.selectMarker(2, true));
  assert.deepEqual(editor.markers().rows.map((r) => r.selected), [true, false, false]);
  assert.equal(editor.selectMarker(99, false), false, "no such row");

  // Add as Points: the selected row, then every marker, each one undo step.
  assert.ok(editor.markersToPoints());
  assert.equal(editor.scene().points.length, 1);
  assert.ok(markerAt(editor.scene().points[0], RINGS[0]));
  assert.ok(editor.selectMarker(0, true)); // out of the selection: none selected
  assert.equal(editor.markers().addText, "Add all 3 as Points");
  assert.ok(editor.markersToPoints());
  assert.equal(editor.scene().points.length, 3, "the marker that has its Point is skipped");
  assert.ok(editor.undo());
  assert.equal(editor.scene().points.length, 1);
  assert.ok(editor.undo());
  assert.equal(editor.scene().points.length, 0);

  // Remove: nothing selected is refused with a hint; two selected go, last first, one undo step
  // each; a re-Detect does not bring a removed one back.
  editor.selectMarker(0, false);
  editor.selectMarker(0, true);
  assert.equal(editor.removeMarkers(), false);
  assert.equal(editor.status().error, true);
  editor.selectMarker(0, false);
  editor.selectMarker(2, true);
  assert.ok(editor.removeMarkers());
  assert.equal(editor.markers().rows.length, 1);
  assert.ok(markerAt(editor.scene().markers[0], RINGS[1]));
  assert.equal(editor.markers().canRemove, false, "the selection went with them");
  assert.ok(editor.detectMarkers());
  assert.equal(editor.markers().rows.length, 1, "removed detections stay removed");
  // The re-Detect changed nothing, so it is no undo step: two undos bring both rings back.
  assert.ok(editor.undo());
  assert.equal(editor.markers().rows.length, 2);
  assert.ok(editor.undo());
  assert.equal(editor.markers().rows.length, 3);
  assert.deepEqual(editor.markers().rows.map((r) => r.selected), [false, false, false], "undo drops the selection");
  editor.free();
});

test("Markers view and Marker mode: a box adds a boxed marker, a click selects a listed one", () => {
  const editor = ringsEditor();
  assert.equal(editor.markers().view, false);
  editor.setMarkersView(true);
  assert.equal(editor.markers().view, true);
  editor.setMarkersView(false);
  assert.equal(editor.markers().view, false);
  // Marker mode shows the Markers table and has a hint of its own.
  assert.ok(editor.setMode("marker"));
  assert.equal(editor.mode(), "marker");
  assert.equal(editor.markers().view, true);
  assert.ok(editor.modeHint("marker").startsWith("Marker:"));
  assert.ok(editor.detectMarkers());
  assert.equal(editor.markers().rows.length, 3);

  const drag = (from, to) => {
    const [fx, fy] = screen(editor, ...from);
    const [tx, ty] = screen(editor, ...to);
    editor.pointerMove(fx, fy, false);
    editor.pointerDown(0, fx, fy, false);
    editor.pointerMove(tx, ty, false);
    return () => editor.pointerUp(0, tx, ty, false);
  };

  // A box round a listed ring selects it and adds nothing.
  let release = drag([85, 65], [115, 95]);
  const shown = editor.scene().markerDrag;
  assert.ok(shown && close(shown.x, 85, 1e-6) && close(shown.width, 30, 1e-6), "the box is shown while dragging");
  release();
  assert.equal(editor.scene().markerDrag, null);
  assert.equal(editor.markers().rows.length, 3);
  assert.deepEqual(editor.markers().rows.map((r) => r.selected), [false, true, false]);

  // Remove that ring, then box it again: it comes back as a boxed marker (the last row), selected,
  // in one undo step.
  assert.ok(editor.removeMarkers());
  assert.equal(editor.markers().rows.length, 2);
  release = drag([85, 65], [115, 95]);
  release();
  let rows = editor.markers().rows;
  assert.equal(rows.length, 3);
  assert.deepEqual(rows.map((r) => r.kind), ["detected", "detected", "boxed"]);
  assert.deepEqual(rows.map((r) => r.selected), [false, false, true]);
  assert.ok(markerAt(editor.scene().markers[2], RINGS[1]));
  assert.ok(editor.undo());
  assert.equal(editor.markers().rows.length, 2);
  assert.ok(editor.redo());
  assert.equal(editor.markers().rows.length, 3);

  // A click on a listed marker selects its row.
  editor.selectMarker(0, false);
  click(editor, 160.5, 150.5);
  rows = editor.markers().rows;
  assert.deepEqual(rows.map((r) => r.selected), [false, true, false]);
  assert.ok(editor.status().text.startsWith("Selected marker 2 of red"), editor.status().text);
  click(editor, 40.5, 40.5);
  assert.deepEqual(editor.markers().rows.map((r) => r.selected), [true, false, false]);

  // A box with no area is refused; a drag cancelled applies nothing.
  const before = editor.markers().rows.length;
  assert.equal(editor.addMarker(5, 5, 0, 4), false);
  assert.equal(editor.status().error, true);
  drag([10, 10], [30, 30]);
  editor.pointerCancel();
  assert.equal(editor.markers().rows.length, before);
  editor.free();
});

test("Pick snaps onto a listed marker of the Dataset's Marker list", () => {
  const editor = ringsEditor();
  assert.ok(editor.detectMarkers());
  assert.ok(editor.setMode("pick"));
  const [x, y] = screen(editor, 101.5, 79);
  editor.pointerMove(x, y, false);
  const preview = editor.scene().snapPreview;
  assert.equal(preview?.kind, "marker");
  assert.ok(Math.abs(preview.x - 100.5) < 1 && Math.abs(preview.y - 80.5) < 1, `${preview.x}, ${preview.y}`);
  editor.pointerDown(0, x, y, false);
  editor.pointerUp(0, x, y, false);
  const points = editor.scene().points;
  assert.equal(points.length, 1);
  assert.ok(markerAt(points[0], RINGS[1]), `${points[0].x}, ${points[0].y}`);
  // Alt places freely.
  editor.pointerMove(x, y, true);
  assert.equal(editor.scene().snapPreview, null);
  editor.free();
});
