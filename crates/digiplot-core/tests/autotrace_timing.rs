//! Auto-trace timing on a generated 4000x3000 plot.
//!
//! `cargo test --release -p digiplot-core autotrace_timing -- --ignored --nocapture` writes the
//! fixture `tests/fixtures/large-plot.png` (the browser timing, `web/e2e/autotrace-perf.spec.ts`,
//! opens the same file), times what the web page's Auto-trace worker does (decode the PNG and
//! trace) natively, prints the times and stores the median in `web/e2e/fixtures/autotrace-baseline.json`
//! and in `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/autotrace-timing.md`.
//! The browser spec fails above 3x that median.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use digiplot_core::calibration::{CalibrationPoint, CalibrationSlot};
use digiplot_core::{
    Figure, LineSampling, Project, RgbaImage, TraceJob, TraceKind, run_trace_job_bytes,
};
use image::Rgba;

const WIDTH: u32 = 4000;
const HEIGHT: u32 = 3000;
/// The frame of the plot: its left and bottom axes and its top (pixels).
const LEFT: u32 = 400;
const BOTTOM: u32 = 2600;
const TOP: u32 = 200;
const RIGHT: u32 = 3800;
/// The traced curve (the Dataset's colour), and two others that cross it.
const RED: [u8; 3] = [230, 25, 75];
const BLUE: [u8; 3] = [0, 130, 200];
const GREEN: [u8; 3] = [60, 180, 75];
/// The number of Points traced.
const POINTS: usize = 100;
const RUNS: usize = 5;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn disc(image: &mut RgbaImage, cx: f64, cy: f64, r: f64, colour: [u8; 3]) {
    let (x0, x1) = ((cx - r).floor() as i64, (cx + r).ceil() as i64);
    let (y0, y1) = ((cy - r).floor() as i64, (cy + r).ceil() as i64);
    for y in y0..=y1 {
        for x in x0..=x1 {
            if x >= 0
                && y >= 0
                && (x as u32) < WIDTH
                && (y as u32) < HEIGHT
                && ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)) <= r * r
            {
                image.put_pixel(
                    x as u32,
                    y as u32,
                    Rgba([colour[0], colour[1], colour[2], 255]),
                );
            }
        }
    }
}

fn curve(image: &mut RgbaImage, colour: [u8; 3], f: impl Fn(f64) -> f64) {
    for x in (LEFT + 20)..(RIGHT - 20) {
        disc(image, f64::from(x), f(f64::from(x)), 3.5, colour);
    }
}

/// The plot: white, light grid, black axes, and three smooth curves. Deterministic.
fn plot() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(WIDTH, HEIGHT, Rgba([255, 255, 255, 255]));
    for k in 1..10 {
        let x = LEFT + (RIGHT - LEFT) * k / 10;
        let y = TOP + (BOTTOM - TOP) * k / 10;
        for t in 0..2 {
            for v in TOP..=BOTTOM {
                image.put_pixel(x + t, v, Rgba([225, 225, 225, 255]));
            }
            for u in LEFT..=RIGHT {
                image.put_pixel(u, y + t, Rgba([225, 225, 225, 255]));
            }
        }
    }
    for t in 0..4 {
        for v in TOP..=BOTTOM + 3 {
            image.put_pixel(LEFT - 4 + t, v, Rgba([0, 0, 0, 255]));
        }
        for u in LEFT - 4..=RIGHT {
            image.put_pixel(u, BOTTOM + t, Rgba([0, 0, 0, 255]));
        }
    }
    let span = f64::from(RIGHT - LEFT);
    let height = f64::from(BOTTOM - TOP);
    // y = 2600 - height * g(u), u in 0..1 along the x axis.
    let at = |g: fn(f64) -> f64| {
        move |x: f64| f64::from(BOTTOM) - height * g((x - f64::from(LEFT)) / span)
    };
    curve(
        &mut image,
        RED,
        at(|u| 0.1 + 0.7 * u * u + 0.05 * (u * 25.0).sin()),
    );
    curve(
        &mut image,
        BLUE,
        at(|u| 0.85 - 0.6 * u + 0.08 * (u * 12.0).cos()),
    );
    curve(&mut image, GREEN, at(|u| 0.45 + 0.3 * (u * 6.0).sin()));
    image
}

/// The Figure the browser rebuilds by clicking: shared origin at the lower left.
fn figure() -> Figure {
    let mut figure = Project::new("large-plot").figures.remove(0);
    figure.image_width = WIDTH;
    figure.image_height = HEIGHT;
    for (slot, px, py, value) in [
        (CalibrationSlot::X1, LEFT, BOTTOM, 0.0),
        (CalibrationSlot::X2, RIGHT, BOTTOM, 100.0),
        (CalibrationSlot::Y1, LEFT, BOTTOM, 0.0),
        (CalibrationSlot::Y2, LEFT, TOP, 50.0),
    ] {
        figure
            .calibration
            .set_point(
                slot,
                CalibrationPoint {
                    px: f64::from(px),
                    py: f64::from(py),
                    value,
                },
            )
            .expect("calibration point");
    }
    figure.add_dataset("red").expect("dataset");
    figure.datasets[0].colour = Some(RED);
    figure
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[test]
#[ignore = "timing: run with --release, see the module doc"]
fn autotrace_timing() {
    let png_path = root().join("crates/digiplot-core/tests/fixtures/large-plot.png");
    plot().save(&png_path).expect("write the fixture");
    let bytes = fs::read(&png_path).expect("read the fixture");

    let job = TraceJob::new(
        &figure(),
        0,
        TraceKind::Line,
        (Some(POINTS), LineSampling::EvenAlongCurve),
        (None, None),
        Some(true),
    );
    let job_json = serde_json::to_string(&job).expect("job json");

    // One warm-up, then RUNS timed runs of what the worker does: decode the PNG and trace.
    let mut found = 0;
    let mut total = Vec::new();
    let mut decode = Vec::new();
    for run in 0..=RUNS {
        let t = Instant::now();
        let answer = run_trace_job_bytes(&bytes, &job_json).expect("traces");
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        found = serde_json::from_str::<serde_json::Value>(&answer).expect("json")["points"]
            .as_array()
            .map_or(0, Vec::len);
        let t = Instant::now();
        let _ = image::load_from_memory(&bytes).expect("decode").to_rgba8();
        let d = t.elapsed().as_secs_f64() * 1000.0;
        if run > 0 {
            total.push(ms);
            decode.push(d);
        }
    }
    assert!(found >= POINTS / 2, "the trace found {found} Points");
    let (total, decode) = (median(total), median(decode));
    println!(
        "autotrace_timing: {WIDTH}x{HEIGHT}, {found} Points, decode + trace {total:.1} ms (decode {decode:.1} ms, trace {:.1} ms), median of {RUNS}",
        total - decode
    );

    let baseline = serde_json::json!({
        "image": "crates/digiplot-core/tests/fixtures/large-plot.png",
        "width": WIDTH,
        "height": HEIGHT,
        "points": POINTS,
        "nativeMs": (total * 10.0).round() / 10.0,
        "nativeDecodeMs": (decode * 10.0).round() / 10.0,
        "runs": RUNS,
        "limitFactor": 3,
        "colour": format!("#{:02x}{:02x}{:02x}", RED[0], RED[1], RED[2]),
        "calibration": {
            "x1": [LEFT, BOTTOM], "x2": [RIGHT, BOTTOM], "y2": [LEFT, TOP],
            "values": [0, 100, 0, 50],
        },
    });
    let path = root().join("web/e2e/fixtures/autotrace-baseline.json");
    fs::write(
        &path,
        serde_json::to_string_pretty(&baseline).unwrap() + "\n",
    )
    .expect("baseline");

    let evidence = root().join(".scratch/tests/2026-12-09__web-human-wasm-build/evidence");
    fs::create_dir_all(&evidence).expect("evidence dir");
    fs::write(
        evidence.join("autotrace-timing.md"),
        format!(
            "# Auto-trace timing, {WIDTH}x{HEIGHT} plot, {POINTS} Points\n\n\
             | Where | Median of {RUNS} runs |\n| --- | --- |\n\
             | Native, release (decode PNG + trace) | {total:.1} ms |\n\n\
             The browser time (`web/e2e/autotrace-perf.spec.ts`) has not been run since this file was written.\n"
        ),
    )
    .expect("evidence");
}
