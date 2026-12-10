//! End-to-end test of `digiplot-mcp` over stdio.
//!
//! Spawns the binary, speaks newline-delimited JSON-RPC 2.0 to it and digitises a synthetic plot
//! the way an agent would: new_project, view, detect_axes, set_calibration, image_colours,
//! add_dataset, auto_trace, set_metadata, export. The Export file is then read back and its
//! values checked against the line drawn; the two-writer guard and undo/redo are exercised too.
//! Also: `--project` at start, and Live mode (`--connect`) against a stand-in window on an
//! in-process Control port, and with no window at all.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use base64::Engine as _;
use image::{Rgba, RgbaImage};
use serde_json::{Value, json};

/// How long to wait for one response before failing the test.
const TIMEOUT: Duration = Duration::from_secs(60);

const RED: [u8; 3] = [230, 25, 75];

/// A running server and the pipes to talk to it.
struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    next_id: u64,
}

/// Outcome of a tool call: the `isError` flag and the content items.
struct ToolOutput {
    is_error: bool,
    content: Vec<Value>,
}

impl ToolOutput {
    /// The first text item.
    fn text(&self) -> &str {
        self.content
            .iter()
            .find_map(|c| c["text"].as_str())
            .unwrap_or_default()
    }

    /// Text of a successful call parsed as JSON; panics with the server's message otherwise.
    fn json(&self) -> Value {
        assert!(!self.is_error, "tool call failed: {}", self.text());
        serde_json::from_str(self.text()).expect("tool result is JSON")
    }

    /// Text of a failed call; panics if it succeeded.
    fn error(&self) -> &str {
        assert!(
            self.is_error,
            "tool call should have failed: {}",
            self.text()
        );
        self.text()
    }
}

impl Client {
    fn start() -> Self {
        Self::start_with(&[])
    }

    fn start_with(args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_digiplot-mcp"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn digiplot-mcp");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("piped stdout");
        let (tx, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
            next_id: 0,
        }
    }

    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        writeln!(stdin, "{message}").expect("write request");
        stdin.flush().expect("flush request");
    }

    /// Sends a request and returns the response with the matching id.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let line = self
                .lines
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|e| panic!("no response to {method}: {e}"));
            let message: Value = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("server wrote non-JSON to stdout ({e}): {line}"));
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }

    fn handshake(&mut self) -> Value {
        let response = self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "mcp_stdio test", "version": "0"}
            }),
        );
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        response["result"].clone()
    }

    fn call(&mut self, tool: &str, arguments: Value) -> ToolOutput {
        let response = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        let result = response
            .get("result")
            .unwrap_or_else(|| panic!("protocol error calling {tool}: {response}"));
        ToolOutput {
            is_error: result["isError"].as_bool().unwrap_or(false),
            content: result["content"].as_array().cloned().unwrap_or_default(),
        }
    }

    /// Closes stdin and waits for the server to exit on its own.
    fn shutdown(mut self) {
        drop(self.stdin.take());
        let deadline = std::time::Instant::now() + TIMEOUT;
        loop {
            match self.child.try_wait().expect("poll server") {
                Some(status) => {
                    assert!(status.success(), "server exited with {status}");
                    return;
                }
                None if std::time::Instant::now() > deadline => {
                    let _ = self.child.kill();
                    panic!("server did not exit after stdin was closed");
                }
                None => thread::sleep(Duration::from_millis(20)),
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Reaps the process when a test fails before shutdown().
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The red curve: a straight line from pixel (60, 240) to (370, 40).
fn curve_py(px: f64) -> f64 {
    240.0 - (px - 60.0) * 200.0 / 310.0
}

/// Data value of a pixel under the test's Calibration: x 0 at px 50, 30 at px 350; y 0 at
/// py 250, 100 at py 50.
fn data(px: f64, py: f64) -> (f64, f64) {
    ((px - 50.0) / 10.0, (250.0 - py) / 2.0)
}

/// A 400 x 300 white plot: black axes (x axis rows 250-251 from x 50 to 380, y axis columns
/// 50-51 from y 20 to 251), outward ticks every 50 px, and the red line 3 px thick.
fn write_plot(path: &Path) {
    let black = Rgba([0, 0, 0, 255]);
    let mut img = RgbaImage::from_pixel(400, 300, Rgba([255, 255, 255, 255]));
    for x in 50..381 {
        for y in 250..252 {
            img.put_pixel(x, y, black);
        }
    }
    for y in 20..252 {
        for x in 50..52 {
            img.put_pixel(x, y, black);
        }
    }
    for tick in (50..=350).step_by(50) {
        for y in 252..258 {
            img.put_pixel(tick, y, black);
            img.put_pixel(tick + 1, y, black);
        }
    }
    for tick in (50..=250).step_by(50) {
        for x in 44..50 {
            img.put_pixel(x, tick, black);
            img.put_pixel(x, tick + 1, black);
        }
    }
    // The line, by distance from each pixel centre to the segment.
    let (a, b) = ((60.0, 240.0), (370.0, 40.0));
    let (dx, dy): (f64, f64) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    for y in 0..300 {
        for x in 0..400 {
            let (cx, cy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let t = (((cx - a.0) * dx + (cy - a.1) * dy) / len2).clamp(0.0, 1.0);
            let d = (cx - (a.0 + t * dx)).hypot(cy - (a.1 + t * dy));
            if d <= 1.5 {
                img.put_pixel(x, y, Rgba([RED[0], RED[1], RED[2], 255]));
            }
        }
    }
    img.save(path).expect("write the plot PNG");
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("read file")).expect("JSON file")
}

#[test]
fn digitises_a_synthetic_plot_over_stdio() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("fig2.png");
    write_plot(&image);

    let mut c = Client::start();

    // Handshake and tool catalog.
    let init = c.handshake();
    assert_eq!(init["serverInfo"]["name"], "digiplot-mcp");
    assert!(init["capabilities"]["tools"].is_object());
    assert!(
        init["instructions"]
            .as_str()
            .is_some_and(|i| i.contains("detect_axes") && i.contains("literarthur digitise")),
        "instructions teach the workflow: {init}"
    );
    let listed = c.request("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().expect("tools array");
    let mut names: Vec<&str> = tools
        .iter()
        .map(|t| t["name"].as_str().expect("tool name"))
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "add_dataset",
            "add_figure",
            "add_marker",
            "add_points",
            "add_zone",
            "auto_trace",
            "clear_points",
            "clear_zones",
            "detect_axes",
            "detect_markers",
            "export",
            "export_all",
            "export_csv",
            "image_colours",
            "list_figures",
            "list_markers",
            "list_tabs",
            "markers_to_points",
            "move_point",
            "new_project",
            "open_project",
            "project_state",
            "recolour_dataset",
            "redo",
            "remove_dataset",
            "remove_marker",
            "remove_point",
            "rename_dataset",
            "save",
            "set_calibration",
            "set_crop",
            "set_metadata",
            "set_rotation_correction",
            "set_shared_origin",
            "set_trace_settings",
            "undo",
            "view",
        ]
    );
    for t in tools {
        assert!(
            t["description"].as_str().is_some_and(|d| d.len() > 30),
            "{t}"
        );
        assert_eq!(t["inputSchema"]["type"], "object", "{t}");
        // Every tool that works on a Project takes the optional `project`; none requires it.
        let name = t["name"].as_str().unwrap();
        let takes_project = t["inputSchema"]["properties"].get("project").is_some();
        let on_a_project = !matches!(name, "list_tabs" | "new_project" | "open_project");
        assert_eq!(takes_project, on_a_project, "{t}");
        let required = t["inputSchema"]["required"].as_array();
        assert!(
            required.is_none_or(|r| !r.iter().any(|n| n == "project" || n == "figure")),
            "{t}"
        );
        // The tools that work on one Figure take the optional `figure`; the others do not.
        let takes_figure = t["inputSchema"]["properties"].get("figure").is_some();
        let on_a_figure = !matches!(
            name,
            "list_tabs"
                | "new_project"
                | "open_project"
                | "list_figures"
                | "add_figure"
                | "export_all"
                | "undo"
                | "redo"
                | "save"
        );
        assert_eq!(takes_figure, on_a_figure, "{t}");
        // The descriptions are one line of single-spaced text (no continuation indent).
        assert!(
            !t["description"].as_str().unwrap().contains("  "),
            "{name}: {}",
            t["description"]
        );
    }

    // Nothing open yet.
    let err = c.call("project_state", json!({}));
    assert!(err.error().contains("new_project"), "{}", err.text());

    // new_project: the folder and project.json exist at once.
    let info = c
        .call(
            "new_project",
            json!({"image": image.to_str().unwrap(), "parent": dir.path().to_str().unwrap()}),
        )
        .json();
    let folder = PathBuf::from(info["folder"].as_str().expect("folder"));
    assert!(folder.ends_with("fig2.digiplot"), "{info}");
    assert!(folder.join("project.json").is_file());
    // Format 2: the Figure's work is in its own file.
    let figure_json = folder.join("figures").join("fig2").join("figure.json");
    assert!(figure_json.is_file());
    assert_eq!(
        (info["image_width"].clone(), info["image_height"].clone()),
        (json!(400), json!(300))
    );
    assert_eq!(info["calibration"]["complete"], false);

    // view: a PNG and the region/scale text.
    let view = c.call("view", json!({}));
    assert!(!view.is_error, "{}", view.text());
    assert_eq!(view.content[0]["type"], "image");
    assert_eq!(view.content[0]["mimeType"], "image/png");
    let png = base64::engine::general_purpose::STANDARD
        .decode(view.content[0]["data"].as_str().expect("image data"))
        .expect("base64");
    assert_eq!(&png[1..4], b"PNG");
    let view_info: Value = serde_json::from_str(view.text()).expect("view info JSON");
    assert_eq!(
        (view_info["width"].clone(), view_info["height"].clone()),
        (json!(400), json!(300))
    );
    assert!(view_info["scale"].as_f64().unwrap() > 0.0);

    // detect_axes: both axis lines and ticks.
    let axes = c.call("detect_axes", json!({})).json();
    let x_axis = axes["x_axis"]["position"].as_f64().expect("x axis found");
    let y_axis = axes["y_axis"]["position"].as_f64().expect("y axis found");
    assert!((x_axis - 251.0).abs() <= 1.0, "{axes}");
    assert!((y_axis - 51.0).abs() <= 1.0, "{axes}");
    assert!(!axes["x_ticks"].as_array().unwrap().is_empty(), "{axes}");

    // set_calibration from the ticks (values as if read from the labels).
    let o = c
        .call(
            "set_calibration",
            json!({
                "x1": {"px": 50, "py": 250, "value": 0},
                "x2": {"px": 350, "py": 250, "value": 30},
                "y1": {"px": 50, "py": 250, "value": 0},
                "y2": {"px": 50, "py": 50, "value": 100},
                "x_scale": "linear"
            }),
        )
        .json();
    assert!(
        o["message"]
            .as_str()
            .unwrap()
            .contains("calibration complete"),
        "{o}"
    );

    // image_colours finds the curve's colour; add_dataset takes it.
    let colours = c.call("image_colours", json!({})).json();
    assert_eq!(colours["colours"][0]["hex"], "#e6194b", "{colours}");
    let o = c
        .call(
            "add_dataset",
            json!({"name": "OH", "colour": colours["colours"][0]["hex"]}),
        )
        .json();
    assert_eq!(o["dataset"], 0);
    // Saved at once.
    let on_disk = read_json(&figure_json);
    assert_eq!(on_disk["datasets"][0]["name"], "OH");

    // A badly shaped argument gets a hint, not serde's untagged-enum text.
    let err = c.call(
        "add_points",
        json!({"dataset": {"name": "OH"}, "points": [{"px": 100, "py": 100}]}),
    );
    assert!(err.error().contains("dataset index"), "{}", err.text());
    assert!(!err.text().contains("untagged"), "{}", err.text());

    // auto_trace the line.
    let o = c
        .call(
            "auto_trace",
            json!({"dataset": "OH", "kind": "line", "n": 12}),
        )
        .json();
    assert_eq!(o["new_points"].as_array().map(Vec::len), Some(12), "{o}");
    let err = c.call("auto_trace", json!({"dataset": 0, "kind": "line"}));
    assert!(err.error().contains("replace"), "{}", err.text());

    // The colour metric: ΔE unless said otherwise, stored per dataset by set_trace_settings
    // (saved at once), and taken by auto_trace as `metric`. The Export does not carry it.
    assert!(
        read_json(&figure_json)["datasets"][0]
            .get("metric")
            .is_none(),
        "a dataset without settings stores none"
    );
    let o = c
        .call(
            "set_trace_settings",
            json!({"dataset": "OH", "metric": "rgb"}),
        )
        .json();
    assert!(
        o["message"].as_str().unwrap().contains("metric `rgb`"),
        "{o}"
    );
    let on_disk = read_json(&figure_json);
    assert_eq!(on_disk["datasets"][0]["metric"], "rgb");
    assert_eq!(on_disk["datasets"][0]["tolerance"], 60.0);
    let err = c.call("set_trace_settings", json!({"dataset": "OH"}));
    assert!(err.error().contains("metric"), "{}", err.text());
    let err = c.call(
        "set_trace_settings",
        json!({"dataset": "OH", "metric": "lab"}),
    );
    assert!(
        err.error().contains("delta_e") || err.error().contains("lab"),
        "{}",
        err.text()
    );
    let o = c
        .call(
            "auto_trace",
            json!({"dataset": "OH", "kind": "line", "n": 12, "metric": "delta_e", "tolerance": 12, "replace": true}),
        )
        .json();
    assert_eq!(o["new_points"].as_array().map(Vec::len), Some(12), "{o}");
    assert!(
        o["message"]
            .as_str()
            .unwrap()
            .contains("colour metric delta_e, tolerance 12"),
        "{o}"
    );
    c.call(
        "set_trace_settings",
        json!({"dataset": "OH", "metric": "delta_e"}),
    )
    .json();
    assert_eq!(read_json(&figure_json)["datasets"][0]["tolerance"], 10.0);

    // Trace zones: stamps stored per dataset (saved at once), limiting auto_trace, drawn by view.
    assert!(
        read_json(&figure_json)["datasets"][0]
            .get("zones")
            .is_none(),
        "a dataset without zones stores none"
    );
    let max_px = |c: &mut Client| -> f64 {
        let state = c.call("project_state", json!({})).json();
        let xs: Vec<f64> = state["datasets"][0]["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["px"].as_f64().unwrap())
            .collect();
        assert!(!xs.is_empty(), "{state}");
        xs.into_iter().fold(f64::MIN, f64::max)
    };
    assert!(
        max_px(&mut c) > 350.0,
        "the unzoned trace reaches the right end"
    );
    let o = c
        .call(
            "add_zone",
            json!({"dataset": "OH", "mode": "include", "shape": "rect",
                   "x": 0, "y": 0, "width": 200, "height": 300}),
        )
        .json();
    assert!(
        o["message"].as_str().unwrap().contains("1 zone stamps"),
        "{o}"
    );
    let zones = read_json(&figure_json)["datasets"][0]["zones"].clone();
    assert_eq!(
        zones,
        json!([{"mode": "include",
                "shape": {"kind": "rect", "x": 0.0, "y": 0.0, "width": 200.0, "height": 300.0}}])
    );
    let o = c
        .call(
            "auto_trace",
            json!({"dataset": "OH", "kind": "line", "n": 12, "replace": true}),
        )
        .json();
    assert!(
        o["message"]
            .as_str()
            .unwrap()
            .contains("1 trace zone stamps"),
        "{o}"
    );
    assert!(max_px(&mut c) <= 200.5, "only the included part is traced");
    c.call(
        "add_zone",
        json!({"dataset": 0, "mode": "exclude", "shape": "circle",
               "cx": 150, "cy": 190, "radius": 80}),
    )
    .json();
    c.call(
        "add_zone",
        json!({"dataset": 0, "mode": "erase", "shape": "stroke", "radius": 5,
               "points": [{"px": 150, "py": 190}, {"px": 160, "py": 190}]}),
    )
    .json();
    let state = c.call("project_state", json!({})).json();
    assert_eq!(state["datasets"][0]["zone_stamps"], 3, "{state}");
    // The view tints the zones of the dataset it is asked for, and only those.
    let tinted = |c: &mut Client, args: Value| {
        let view = c.call("view", args);
        assert!(!view.is_error, "{}", view.text());
        let png = base64::engine::general_purpose::STANDARD
            .decode(view.content[0]["data"].as_str().expect("image data"))
            .expect("base64");
        image::load_from_memory(&png).expect("PNG").to_rgba8()
    };
    let plain = tinted(&mut c, json!({"zoom": 1}));
    let with_zones = tinted(&mut c, json!({"zoom": 1, "zones_of": "OH"}));
    // Pixel (110, 110): included by the rectangle (green tint); (155, 191): erased, so open.
    assert_ne!(plain.get_pixel(110, 110), with_zones.get_pixel(110, 110));
    assert_eq!(plain.get_pixel(155, 191), with_zones.get_pixel(155, 191));
    let p = with_zones.get_pixel(110, 110).0;
    assert!(
        p[1] > p[0] && p[1] > p[2],
        "included pixels tint green: {p:?}"
    );
    let p = with_zones.get_pixel(130, 150).0;
    assert!(
        p[0] > p[1] && p[0] > p[2],
        "excluded pixels tint red: {p:?}"
    );
    let err = c.call("view", json!({"zones_of": "nope"}));
    assert!(err.error().contains("nope"), "{}", err.text());
    // Refusals say what is wrong.
    let err = c.call(
        "add_zone",
        json!({"dataset": 0, "mode": "include", "shape": "circle", "cx": 1, "cy": 2}),
    );
    assert!(err.error().contains("radius"), "{}", err.text());
    let err = c.call(
        "add_zone",
        json!({"dataset": 0, "mode": "include", "shape": "rect",
               "x": 1, "y": 2, "width": 3, "height": 4, "radius": 5}),
    );
    assert!(err.error().contains("not radius"), "{}", err.text());
    let err = c.call(
        "add_zone",
        json!({"dataset": 0, "mode": "include", "shape": "rect",
               "x": 1, "y": 2, "width": 0, "height": 4}),
    );
    assert!(err.error().contains("positive width"), "{}", err.text());
    let err = c.call(
        "add_zone",
        json!({"dataset": 0, "mode": "paint", "shape": "rect"}),
    );
    assert!(err.error().contains("paint"), "{}", err.text());
    // clear_zones is one undo step: the trace reaches the end again, undo brings the zones back.
    let o = c.call("clear_zones", json!({"dataset": "OH"})).json();
    assert!(
        o["message"].as_str().unwrap().contains("3 zone stamps"),
        "{o}"
    );
    assert!(
        read_json(&figure_json)["datasets"][0]
            .get("zones")
            .is_none()
    );
    c.call(
        "auto_trace",
        json!({"dataset": "OH", "kind": "line", "n": 12, "replace": true}),
    )
    .json();
    assert!(max_px(&mut c) > 350.0, "no zones: the whole curve again");
    c.call("undo", json!({})).json();
    c.call("undo", json!({})).json();
    let state = c.call("project_state", json!({})).json();
    assert_eq!(state["datasets"][0]["zone_stamps"], 3, "{state}");
    c.call("clear_zones", json!({"dataset": "OH"})).json();
    c.call(
        "auto_trace",
        json!({"dataset": "OH", "kind": "line", "n": 12, "replace": true}),
    )
    .json();

    // clear_points removes every point at once (no confirmation) in one undo step; an empty
    // dataset is refused.
    let count = |c: &mut Client| {
        c.call("project_state", json!({})).json()["datasets"][0]["points"]
            .as_array()
            .unwrap()
            .len()
    };
    let traced = count(&mut c);
    assert!(traced > 1);
    c.call("clear_points", json!({"dataset": "OH"})).json();
    assert_eq!(count(&mut c), 0);
    let err = c.call("clear_points", json!({"dataset": "OH"}));
    assert!(err.error().contains("has no Points"), "{}", err.text());
    c.call("undo", json!({})).json();
    assert_eq!(count(&mut c), traced);

    // Metadata, then the export.
    c.call(
        "set_metadata",
        json!({"fields": {
            "paper": "Doe_2020", "page": 7, "figure": "Fig. 2", "record_type": "gvalue",
            "x_condition": "dose", "x_unit": "Gy", "y_unit": "molecules/100 eV"}}),
    )
    .json();
    let exported = c.call("export", json!({})).json();
    let export = PathBuf::from(exported["export"].as_str().expect("export path"));
    let overlay = PathBuf::from(exported["overlay"].as_str().expect("overlay path"));
    // Into the Figure's folder, beside its figure.json.
    let figure_folder = figure_json.parent().unwrap();
    assert_eq!(export, figure_folder.join("fig-2.json"));
    assert_eq!(overlay, figure_folder.join("fig-2.overlay.png"));
    assert!(overlay.is_file());
    let line = exported["digitise_command"].as_str().unwrap();
    assert!(
        line.starts_with("literarthur digitise Doe_2020 ")
            && line.contains("--page 7")
            && line.contains("--type gvalue"),
        "{line}"
    );
    assert_eq!(exported["notes"], json!([]), "{exported}");

    // The Export: one dataset, 12 points on the drawn line, x ascending.
    let wpd = read_json(&export);
    assert!(!wpd["axesColl"].as_array().unwrap().is_empty());
    let datasets = wpd["datasetColl"].as_array().unwrap();
    assert_eq!(datasets.len(), 1);
    assert_eq!(datasets[0]["name"], "OH");
    let values: Vec<(f64, f64)> = datasets[0]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["value"][0].as_f64().unwrap(),
                d["value"][1].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(values.len(), 12);
    assert!(values.windows(2).all(|w| w[0].0 < w[1].0), "{values:?}");
    for &(x, y) in &values {
        let px = x * 10.0 + 50.0;
        let (_, expected) = data(px, curve_py(px));
        assert!(
            (y - expected).abs() < 1.0,
            "point ({x}, {y}) is off the line (expected y {expected})"
        );
        assert!((0.9..=32.1).contains(&x), "x {x} outside the curve");
    }

    // undo and redo are saved at once.
    let step = c.call("undo", json!({})).json();
    assert_eq!(step["can_redo"], true);
    assert_eq!(read_json(&figure_json)["metadata"]["paper"], Value::Null);
    c.call("redo", json!({})).json();
    assert_eq!(read_json(&figure_json)["metadata"]["paper"], "Doe_2020");

    // Two-writer guard: the window (here: this test) rewrites project.json.
    let theirs = std::fs::read_to_string(folder.join("project.json")).unwrap() + "\n";
    std::fs::write(folder.join("project.json"), &theirs).unwrap();
    let err = c.call(
        "add_points",
        json!({"dataset": 0, "points": [{"px": 100, "py": 100}]}),
    );
    assert!(
        err.error().contains("changed on disk") && err.text().contains("Live mode"),
        "{}",
        err.text()
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("project.json")).unwrap(),
        theirs,
        "nothing written over the other writer's file"
    );
    let state = c.call("project_state", json!({})).json();
    assert_eq!(
        state["datasets"][0]["points"].as_array().map(Vec::len),
        Some(12),
        "the refused change was rolled back"
    );
    // Reopening reloads the folder; changes work again.
    let reopened = c
        .call("open_project", json!({"folder": folder.to_str().unwrap()}))
        .json();
    assert!(
        reopened["note"].as_str().unwrap().contains("reloaded"),
        "{reopened}"
    );
    c.call(
        "add_points",
        json!({"dataset": "OH", "points": [{"px": 100, "py": 100}]}),
    )
    .json();
    assert_eq!(
        read_json(&figure_json)["datasets"][0]["points"]
            .as_array()
            .map(Vec::len),
        Some(13)
    );

    c.shutdown();
}

/// A plot with the axes of [`write_plot`] and three red 10 px squares at (100, 100), (200, 150)
/// and (300, 100) (top-left corners).
fn write_marker_plot(path: &Path) {
    write_plot(path);
    let mut img = image::open(path).expect("read the plot").to_rgba8();
    // Drop the red line, keep the axes.
    for p in img.pixels_mut() {
        if p.0[..3] == RED {
            *p = Rgba([255, 255, 255, 255]);
        }
    }
    for (cx, cy) in [(100, 100), (200, 150), (300, 100)] {
        for y in cy..cy + 10 {
            for x in cx..cx + 10 {
                img.put_pixel(x, y, Rgba([RED[0], RED[1], RED[2], 255]));
            }
        }
    }
    img.save(path).expect("write the marker plot PNG");
}

#[test]
fn headless_marker_list_detects_boxes_removes_and_turns_into_points() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("markers.png");
    write_marker_plot(&image);
    let mut c = Client::start();
    c.handshake();
    c.call(
        "new_project",
        json!({"image": image.to_str().unwrap(), "parent": dir.path().to_str().unwrap()}),
    )
    .json();
    c.call("add_dataset", json!({"name": "OH", "colour": "#e6194b"}))
        .json();

    // Before any detect the list is empty.
    let o = c.call("list_markers", json!({"dataset": "OH"})).json();
    assert_eq!(o["markers"].as_array().unwrap().len(), 0, "{o}");
    assert_eq!(o["calibrated"], false);

    // detect_markers finds the three squares, ordered top to bottom then left to right.
    c.call("detect_markers", json!({"dataset": 0})).json();
    let o = c.call("list_markers", json!({"dataset": "OH"})).json();
    let m = o["markers"].as_array().unwrap();
    assert_eq!(m.len(), 3, "{o}");
    for (i, (px, py)) in [(105.0, 105.0), (305.0, 105.0), (205.0, 155.0)]
        .iter()
        .enumerate()
    {
        assert_eq!(m[i]["index"], i, "{o}");
        assert_eq!(m[i]["kind"], "detected");
        assert!((m[i]["px"].as_f64().unwrap() - px).abs() < 1.0, "{o}");
        assert!((m[i]["py"].as_f64().unwrap() - py).abs() < 1.0, "{o}");
        assert!(m[i].get("x").is_none(), "no value before the Calibration");
    }

    // Calibrated: the markers carry data values.
    c.call(
        "set_calibration",
        json!({
            "x1": {"px": 50, "py": 250, "value": 0},
            "x2": {"px": 350, "py": 250, "value": 30},
            "y1": {"px": 50, "py": 250, "value": 0},
            "y2": {"px": 50, "py": 50, "value": 100},
            "x_scale": "linear"
        }),
    )
    .json();
    let o = c.call("list_markers", json!({"dataset": "OH"})).json();
    assert_eq!(o["calibrated"], true);
    let (ex, ey) = data(
        o["markers"][0]["px"].as_f64().unwrap(),
        o["markers"][0]["py"].as_f64().unwrap(),
    );
    assert!(
        (o["markers"][0]["x"].as_f64().unwrap() - ex).abs() < 1e-9,
        "{o}"
    );
    assert!(
        (o["markers"][0]["y"].as_f64().unwrap() - ey).abs() < 1e-9,
        "{o}"
    );

    // A box over white holds no pixel of the dataset colour: refused, nothing added.
    let e = c.call(
        "add_marker",
        json!({"dataset": "OH", "x": 140, "y": 200, "width": 30, "height": 20}),
    );
    assert!(
        e.error().contains("no pixel of the Dataset colour"),
        "{}",
        e.text()
    );
    let o = c.call("list_markers", json!({"dataset": "OH"})).json();
    assert_eq!(o["markers"].as_array().unwrap().len(), 3, "{o}");

    // A box round a symbol that is not listed (here a removed detection) adds a boxed marker; a
    // box over a listed one selects it instead.
    c.call("remove_marker", json!({"dataset": "OH", "index": 2}))
        .json();
    let o = c
        .call(
            "add_marker",
            json!({"dataset": "OH", "x": 195, "y": 145, "width": 20, "height": 20}),
        )
        .json();
    assert_eq!(o["new_marker"], 2, "{o}");
    let o = c
        .call(
            "add_marker",
            json!({"dataset": "OH", "x": 95, "y": 95, "width": 20, "height": 20}),
        )
        .json();
    assert_eq!(o["selected_marker"], 0, "{o}");
    assert_eq!(o["changed"], false);
    let o = c.call("list_markers", json!({"dataset": "OH"})).json();
    assert_eq!(o["markers"].as_array().unwrap().len(), 3);
    assert_eq!(o["markers"][2]["kind"], "boxed");

    // remove_marker drops one; a re-detect does not bring it back.
    c.call("remove_marker", json!({"dataset": "OH", "index": 1}))
        .json();
    c.call("detect_markers", json!({"dataset": "OH"})).json();
    let o = c.call("list_markers", json!({"dataset": "OH"})).json();
    assert_eq!(o["markers"].as_array().unwrap().len(), 2, "{o}");
    // Box the removed symbol: it is listed again, as a boxed marker.
    c.call(
        "add_marker",
        json!({"dataset": "OH", "x": 295, "y": 95, "width": 20, "height": 20}),
    )
    .json();
    let o = c.call("list_markers", json!({"dataset": "OH"})).json();
    assert_eq!(o["markers"].as_array().unwrap().len(), 3, "{o}");
    let err = c.call("remove_marker", json!({"dataset": "OH", "index": 9}));
    assert!(err.is_error, "{}", err.text());

    // markers_to_points: some by index, then all (the repeated one is skipped).
    let o = c
        .call(
            "markers_to_points",
            json!({"dataset": "OH", "indices": [2, 0]}),
        )
        .json();
    assert_eq!(o["new_points"], json!([0, 1]), "{o}");
    let o = c.call("markers_to_points", json!({"dataset": "OH"})).json();
    assert_eq!(o["new_points"], json!([2]), "{o}");
    let state = c.call("project_state", json!({})).json();
    assert_eq!(
        state["datasets"][0]["points"].as_array().unwrap().len(),
        3,
        "{state}"
    );
    c.call("undo", json!({})).json();
    let state = c.call("project_state", json!({})).json();
    assert_eq!(
        state["datasets"][0]["points"].as_array().unwrap().len(),
        2,
        "{state}"
    );
    let err = c.call("list_markers", json!({"dataset": "nope"}));
    assert!(err.error().contains("OH"), "{}", err.text());
    c.shutdown();
}

#[test]
fn opens_the_project_given_at_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("fig2.png");
    write_plot(&image);
    let (_, folder) = digiplot_core::Project::create(&image, dir.path()).expect("create project");

    let mut c = Client::start_with(&["--project", folder.to_str().unwrap()]);
    let init = c.handshake();
    assert!(
        init["instructions"]
            .as_str()
            .is_some_and(|i| i.contains("Headless mode")),
        "{init}"
    );
    let state = c.call("project_state", json!({})).json();
    assert_eq!(state["name"], "fig2", "{state}");
    assert_eq!(PathBuf::from(state["folder"].as_str().unwrap()), folder);
    assert!(
        state.get("unsaved").is_none(),
        "Headless mode saves at once"
    );
    c.shutdown();
}

#[test]
fn headless_lists_the_opened_projects_and_acts_on_a_named_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("fig2.png");
    write_plot(&image);
    let other_image = dir.path().join("fig3.png");
    write_plot(&other_image);

    let mut c = Client::start();
    c.handshake();
    assert!(
        c.call("list_tabs", json!({})).json()["tabs"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let first = c
        .call(
            "new_project",
            json!({"image": image.to_str().unwrap(), "parent": dir.path().to_str().unwrap()}),
        )
        .json();
    let second = c
        .call(
            "new_project",
            json!({"image": other_image.to_str().unwrap(), "parent": dir.path().to_str().unwrap()}),
        )
        .json();
    let (first, second) = (
        first["folder"].as_str().unwrap().to_string(),
        second["folder"].as_str().unwrap().to_string(),
    );
    let tabs = c.call("list_tabs", json!({})).json();
    let names: Vec<&str> = tabs["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["fig2", "fig3"], "{tabs}");
    assert_eq!(tabs["tabs"][1]["active"], true, "{tabs}");

    // An Operation with `project` lands there; the current Project does not change.
    c.call("add_dataset", json!({"name": "OH", "project": first}))
        .json();
    let state = c.call("project_state", json!({"project": first})).json();
    assert_eq!(state["datasets"][0]["name"], "OH");
    let current = c.call("project_state", json!({})).json();
    assert_eq!(current["name"], "fig3");
    assert!(current["datasets"].as_array().unwrap().is_empty());
    let err = c.call(
        "project_state",
        json!({"project": dir.path().join("x.digiplot").to_str().unwrap()}),
    );
    assert!(
        err.error().contains("no open tab holds") && err.text().contains(&second),
        "{}",
        err.text()
    );
    c.shutdown();
}

/// A 200 x 120 white plot with a blue 20 px block at (60, 40), for the second Figure.
fn write_blue_plot(path: &Path) {
    let mut img = RgbaImage::from_pixel(200, 120, Rgba([255, 255, 255, 255]));
    for x in 60..80 {
        for y in 40..60 {
            img.put_pixel(x, y, Rgba([0, 0, 255, 255]));
        }
    }
    img.save(path).expect("write the blue PNG");
}

#[test]
fn headless_works_on_two_figures_named_by_figure() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("fig2.png");
    write_plot(&image);
    let blue = dir.path().join("blue.png");
    write_blue_plot(&blue);

    let mut c = Client::start();
    c.handshake();
    let info = c
        .call(
            "new_project",
            json!({"image": image.to_str().unwrap(), "parent": dir.path().to_str().unwrap()}),
        )
        .json();
    let folder = PathBuf::from(info["folder"].as_str().unwrap());
    assert_eq!(info["figure_count"], 1, "{info}");

    // One Figure: it is the default.
    let figures = c.call("list_figures", json!({})).json();
    assert_eq!(figures["figures"][0]["slug"], "fig2", "{figures}");
    assert_eq!(figures["figures"][0]["calibrated"], false);
    c.call("add_dataset", json!({"name": "OH", "colour": "#e6194b"}))
        .json();

    // add_figure: saved at once, with the Figure's own folder and the name.
    let added = c
        .call(
            "add_figure",
            json!({"image": blue.to_str().unwrap(), "name": "Fig. 2"}),
        )
        .json();
    assert_eq!(added["figure"]["index"], 1, "{added}");
    assert_eq!(added["figure"]["slug"], "blue");
    assert_eq!(added["metadata"]["figure"], "Fig. 2");
    assert!(folder.join("figures/blue/image.png").is_file());
    assert_eq!(
        read_json(&folder.join("figures/blue/figure.json"))["metadata"]["figure"],
        "Fig. 2"
    );
    let figures = c.call("list_figures", json!({})).json();
    let slugs: Vec<&str> = figures["figures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["slug"].as_str().unwrap())
        .collect();
    assert_eq!(slugs, ["fig2", "blue"], "{figures}");
    assert_eq!(figures["figures"][1]["name"], "Fig. 2");

    // Two Figures and no `figure`: every tool that acts on one fails with the list.
    for (tool, args) in [
        ("project_state", json!({})),
        ("add_dataset", json!({"name": "H2O2"})),
        ("view", json!({})),
        ("detect_axes", json!({})),
        ("image_colours", json!({})),
        ("export", json!({})),
        ("export_csv", json!({})),
        ("set_shared_origin", json!({"on": true})),
    ] {
        let err = c.call(tool, args);
        let text = err.error();
        assert!(
            text.contains("2 Figures")
                && text.contains("0 `fig2`")
                && text.contains("1 `blue` (\"Fig. 2\")")
                && text.contains("`figure`"),
            "{tool}: {text}"
        );
    }
    let err = c.call("project_state", json!({"figure": "nope"}));
    assert!(err.error().contains("`blue`"), "{}", err.text());
    let err = c.call("project_state", json!({"figure": 2}));
    assert!(err.error().contains("index 2"), "{}", err.text());
    let err = c.call("project_state", json!({"figure": {"x": 1}}));
    assert!(err.error().contains("Figure index"), "{}", err.text());

    // An Operation on the second Figure, by slug and by index: it lands there only.
    c.call(
        "add_dataset",
        json!({"name": "blob", "colour": "#0000ff", "figure": "blue"}),
    )
    .json();
    let traced = c
        .call(
            "auto_trace",
            json!({"dataset": "blob", "kind": "markers", "figure": 1}),
        )
        .json();
    assert_eq!(traced["new_points"], json!([0]), "{traced}");
    let second = c.call("project_state", json!({"figure": "blue"})).json();
    assert_eq!(second["figure"], 1, "{second}");
    assert_eq!(second["figure_slug"], "blue");
    let point = &second["datasets"][0]["points"][0];
    assert!(
        (point["px"].as_f64().unwrap() - 70.0).abs() < 1.0
            && (point["py"].as_f64().unwrap() - 50.0).abs() < 1.0,
        "{point}"
    );
    let first = c.call("project_state", json!({"figure": 0})).json();
    assert_eq!(first["datasets"].as_array().map(Vec::len), Some(1));
    assert_eq!(first["datasets"][0]["name"], "OH");
    let disk = read_json(&folder.join("figures/blue/figure.json"));
    assert_eq!(
        disk["datasets"][0]["points"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        read_json(&folder.join("figures/fig2/figure.json"))["datasets"][0]["points"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );

    // Calibrate both (Shared origin on the second), trace the first, then export.
    let cal = json!({
        "x1": {"px": 50, "py": 250, "value": 0}, "x2": {"px": 350, "py": 250, "value": 30},
        "y1": {"px": 50, "py": 250, "value": 0}, "y2": {"px": 50, "py": 50, "value": 100}
    });
    for figure in [json!("fig2"), json!("blue")] {
        let mut args = cal.clone();
        args["figure"] = figure;
        c.call("set_calibration", args).json();
    }
    let origin = c
        .call("set_shared_origin", json!({"on": true, "figure": "blue"}))
        .json();
    assert!(
        origin["message"].as_str().unwrap().contains("origin"),
        "{origin}"
    );
    let state = c.call("project_state", json!({"figure": "blue"})).json();
    assert_eq!(state["calibration"]["shared_origin"], true, "{state}");
    let state = c.call("project_state", json!({"figure": "fig2"})).json();
    assert_eq!(state["calibration"]["shared_origin"], false, "{state}");
    c.call(
        "auto_trace",
        json!({"dataset": "OH", "kind": "line", "n": 5, "figure": 0}),
    )
    .json();

    let csv = c
        .call("export_csv", json!({"figure": "blue", "layout": "wpd"}))
        .json();
    let csv_path = PathBuf::from(csv["csv"].as_str().unwrap());
    assert_eq!(csv_path, folder.join("figures/blue/fig-2.csv"));
    assert!(
        csv["text"].as_str().unwrap().starts_with("blob,\nX,Y\n"),
        "{csv}"
    );
    let exported = c.call("export", json!({"figure": 1})).json();
    assert_eq!(
        PathBuf::from(exported["export"].as_str().unwrap()),
        folder.join("figures/blue/fig-2.json")
    );

    let out = dir.path().join("all");
    let all = c
        .call("export_all", json!({"folder": out.to_str().unwrap()}))
        .json();
    let written: Vec<&str> = all["written"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert_eq!(written.len(), 6, "{all}");
    for name in [
        "fig2.json",
        "fig2.csv",
        "fig2.overlay.png",
        "fig-2.json",
        "fig-2.csv",
        "fig-2.overlay.png",
    ] {
        assert!(out.join(name).is_file(), "{name} in {all}");
    }
    assert_eq!(all["skipped"], json!([]));

    // Undoing an add_figure is saved at once: the Figure and its folder are gone, and so is the
    // redo that would bring back a Figure with no image.
    let uncalibrated = dir.path().join("plain.png");
    write_blue_plot(&uncalibrated);
    c.call(
        "add_figure",
        json!({"image": uncalibrated.to_str().unwrap()}),
    )
    .json();
    assert!(folder.join("figures/plain/image.png").is_file());
    let figures = c.call("list_figures", json!({})).json();
    assert_eq!(figures["figures"].as_array().map(Vec::len), Some(3));
    c.call("undo", json!({})).json();
    assert!(!folder.join("figures/plain").exists());
    assert_eq!(
        read_json(&folder.join("project.json"))["figures"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    let err = c.call("redo", json!({}));
    assert_eq!(err.error(), "nothing to redo");
    c.shutdown();
}

#[test]
fn live_mode_forwards_the_tools_to_the_window() {
    use digiplot_core::control::{Hello, ProjectInfo, Reply, Request, TabInfo, View, bind, serve};

    // A stand-in window on an in-process Control port, with a Project that has unsaved changes.
    let mut history = digiplot_core::History::new(digiplot_core::Project::new("fig2"));
    history
        .edit_figure(0, |p| {
            p.image_width = 40;
            p.add_dataset("OH").map(|_| ())
        })
        .unwrap();
    let image = RgbaImage::from_pixel(40, 30, Rgba([255, 255, 255, 255]));
    let listener = bind(0).expect("bind a free port");
    let port = listener.local_addr().unwrap().port();
    serve(listener, move |request| match request {
        Request::Hello => Reply::Hello(Hello::this()),
        Request::ListTabs => Reply::Tabs(vec![
            TabInfo {
                folder: "/w/fig2.digiplot".into(),
                name: "fig2".into(),
                active: true,
                dirty: true,
            },
            TabInfo {
                folder: "/w/other.digiplot".into(),
                name: "other".into(),
                active: false,
                dirty: false,
            },
        ]),
        // `project` is passed on to the window as it was given (made absolute); this stand-in
        // knows one of the two tabs.
        Request::State { project, .. } => match project {
            Some(p) if !p.ends_with("other.digiplot") && !p.ends_with("fig2.digiplot") => {
                Reply::Error("no open tab holds that Project".into())
            }
            Some(p) if p.ends_with("other.digiplot") => {
                let other = digiplot_core::History::new(digiplot_core::Project::new("other"));
                Reply::Project(Box::new(ProjectInfo::new(&p, &other, 0).unwrap()))
            }
            _ => Reply::Project(Box::new(ProjectInfo {
                unsaved: true,
                ..ProjectInfo::new(Path::new("/w/fig2.digiplot"), &history, 0).unwrap()
            })),
        },
        Request::View(view) => match View::render(&history.project().figures[0], &image, view) {
            Ok(view) => Reply::View(view),
            Err(e) => Reply::Error(e),
        },
        Request::Undo { .. } => Reply::Error("nothing to undo".into()),
        other => Reply::Error(format!("not in this stand-in: {other:?}")),
    });

    let mut c = Client::start_with(&["--connect", &port.to_string()]);
    let init = c.handshake();
    let instructions = init["instructions"].as_str().unwrap_or_default();
    assert!(
        instructions.contains("Live mode") && instructions.contains(&format!("127.0.0.1:{port}")),
        "{init}"
    );
    let state = c.call("project_state", json!({})).json();
    assert_eq!(
        (&state["name"], &state["unsaved"]),
        (&json!("fig2"), &json!(true))
    );
    assert_eq!(state["datasets"][0]["name"], "OH");
    let view = c.call("view", json!({"zoom": 2}));
    assert!(!view.is_error, "{}", view.text());
    let png = base64::engine::general_purpose::STANDARD
        .decode(view.content[0]["data"].as_str().expect("image data"))
        .expect("base64");
    assert_eq!(&png[1..4], b"PNG");
    let info: Value = serde_json::from_str(view.text()).expect("view info JSON");
    assert_eq!(info["output_width"], 80);
    let err = c.call("undo", json!({}));
    assert_eq!(err.error(), "nothing to undo");

    // list_tabs, and `project` reaching the window as an absolute folder.
    let tabs = c.call("list_tabs", json!({})).json();
    assert_eq!(tabs["tabs"][0]["name"], "fig2", "{tabs}");
    assert_eq!(
        (&tabs["tabs"][0]["active"], &tabs["tabs"][1]["dirty"]),
        (&json!(true), &json!(false))
    );
    let other = c
        .call("project_state", json!({"project": "/w/other.digiplot"}))
        .json();
    assert_eq!(other["name"], "other", "{other}");
    let err = c.call("project_state", json!({"project": "/w/nowhere.digiplot"}));
    assert_eq!(err.error(), "no open tab holds that Project");
    c.shutdown();
}

#[test]
fn live_mode_without_a_window_says_how_to_start_it() {
    // A port nothing listens on: bound, then released.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut c = Client::start_with(&["--connect", &port.to_string()]);
    c.handshake();
    let err = c.call("project_state", json!({}));
    assert!(
        err.error().contains(&format!("digiplot --control {port}")),
        "{}",
        err.text()
    );
    c.shutdown();
}
