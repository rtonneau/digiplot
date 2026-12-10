//! The UI's interaction logic lives in `digiplot_core::editor` (Slint-free, so it is unit-tested
//! and shared with a web build); re-exported here so the window code reaches it as `state::`.
//! What stays in this file is what needs the OS: opening a folder, and the status lines of the
//! folder Exports.

pub use digiplot_core::editor::*;

use digiplot_core::Figure;

/// The program and arguments that show `folder` in the OS file manager: `explorer` on Windows,
/// `open` on macOS, `xdg-open` elsewhere. `os` is `std::env::consts::OS`.
pub fn open_folder_command(
    os: &str,
    folder: &std::path::Path,
) -> (&'static str, Vec<std::ffi::OsString>) {
    let program = match os {
        "windows" => "explorer",
        "macos" => "open",
        _ => "xdg-open",
    };
    (program, vec![folder.as_os_str().to_owned()])
}

/// Show `folder` in the OS file manager. An error text (for the status line) if it is not a
/// folder or the opener could not be started. Explorer's exit code is not checked: it is 1 even
/// on success.
pub fn open_folder(folder: &std::path::Path) -> Result<(), String> {
    if !folder.is_dir() {
        return Err(format!("{} is not a folder.", folder.display()));
    }
    let (program, args) = open_folder_command(std::env::consts::OS, folder);
    std::process::Command::new(program)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open {}: {e}", folder.display()))
}

/// Where a listed marker came from: the detector, or a box the user drew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    Detected,
    Boxed,
}

/// One row of the Markers table: the marker's index in [`digiplot_core::MarkerList::listed`],
/// its data values (as the Points table shows them, [`NO_VALUE`] until the Calibration is
/// complete) and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerRow {
    pub index: usize,
    pub x: String,
    pub y: String,
    pub kind: MarkerKind,
}

/// The Markers table of a Dataset: its listed markers, detected then boxed. Empty without a
/// Marker list.
pub fn marker_rows(figure: &Figure, dataset: usize) -> Vec<MarkerRow> {
    let Some(list) = figure
        .datasets
        .get(dataset)
        .and_then(|d| d.markers.as_ref())
    else {
        return Vec::new();
    };
    list.listed()
        .enumerate()
        .map(|(index, m)| {
            let (x, y) = match figure.calibration.to_value(m.px, m.py) {
                Ok((x, y)) => (
                    digiplot_core::format_value(x),
                    digiplot_core::format_value(y),
                ),
                Err(_) => (NO_VALUE.to_string(), NO_VALUE.to_string()),
            };
            let kind = if index < list.detected.len() {
                MarkerKind::Detected
            } else {
                MarkerKind::Boxed
            };
            MarkerRow { index, x, y, kind }
        })
        .collect()
}

/// The listed markers selected in the Markers table: rows of one Dataset's list (a window's own
/// state, not the Project's). A click selects one row, Ctrl+click toggles one in or out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkerSelection {
    dataset: Option<usize>,
    rows: Vec<usize>,
}

impl MarkerSelection {
    /// Select only the marker `row` of `dataset`.
    pub fn only(&mut self, dataset: usize, row: usize) {
        self.dataset = Some(dataset);
        self.rows = vec![row];
    }

    /// Add the marker `row` of `dataset` to the selection, or take it out if it is in. A row of
    /// another Dataset starts the selection afresh.
    pub fn toggle(&mut self, dataset: usize, row: usize) {
        if self.dataset != Some(dataset) {
            self.only(dataset, row);
        } else if let Some(at) = self.rows.iter().position(|&r| r == row) {
            self.rows.remove(at);
        } else {
            self.rows.push(row);
            self.rows.sort_unstable();
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The selected rows that exist in the Marker list of `dataset` now, in ascending order:
    /// none if the selection is of another Dataset.
    pub fn rows(&self, figure: &Figure, dataset: usize) -> Vec<usize> {
        if self.dataset != Some(dataset) {
            return Vec::new();
        }
        let listed = figure
            .datasets
            .get(dataset)
            .and_then(|d| d.markers.as_ref())
            .map_or(0, |list| list.len());
        self.rows.iter().copied().filter(|&r| r < listed).collect()
    }
}

/// The indices "Add as Points" passes to the Operation: the selected rows, or `None` (every
/// listed marker) when no row is selected.
pub fn markers_to_add(selected: &[usize]) -> Option<Vec<usize>> {
    (!selected.is_empty()).then(|| selected.to_vec())
}

/// The label of the "Add as Points" button: what it adds, by the same rule as
/// [`markers_to_add`].
pub fn markers_add_text(selected: usize, listed: usize) -> String {
    match (selected, listed) {
        (0, 0) => "Add as Points".to_string(),
        (0, n) => format!("Add all {n} as Points"),
        (n, _) => format!("Add {n} selected as Points"),
    }
}

/// The title of the Markers table.
pub fn markers_title(dataset_name: &str, listed: usize) -> String {
    format!("Markers of {dataset_name} ({listed})")
}

/// A listed marker as the canvas draws it: a small square at an image position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerSquare {
    pub dataset: usize,
    pub x: f64,
    pub y: f64,
    /// Selected in the Markers table (`selected` holds the active Dataset's rows).
    pub selected: bool,
    /// Of the active Dataset.
    pub active: bool,
}

/// The listed markers of every Dataset to draw, the active Dataset's last (on top).
pub fn marker_squares(
    figure: &Figure,
    active: Option<usize>,
    selected: &[usize],
) -> Vec<MarkerSquare> {
    let n = figure.datasets.len();
    let order = (0..n)
        .filter(|d| Some(*d) != active)
        .chain(active.filter(|a| *a < n));
    let mut out = Vec::new();
    for dataset in order {
        let Some(list) = &figure.datasets[dataset].markers else {
            continue;
        };
        let is_active = active == Some(dataset);
        for (i, m) in list.listed().enumerate() {
            out.push(MarkerSquare {
                dataset,
                x: m.px,
                y: m.py,
                selected: is_active && selected.contains(&i),
                active: is_active,
            });
        }
    }
    out
}

/// Pan `view` so the image position `at` is at the centre of a canvas of `viewport` (screen
/// pixels); the zoom is unchanged.
pub fn centre_on(
    view: &mut digiplot_core::editor::view::View,
    viewport: (f64, f64),
    at: (f64, f64),
) {
    let (sx, sy) = view.image_to_screen(at.0, at.1);
    view.pan(viewport.0 / 2.0 - sx, viewport.1 / 2.0 - sy);
}

/// The status line after Export all: the files written (names, in `out`) and the Figures left
/// out with their reasons.
pub fn export_all_message(
    report: &digiplot_core::ExportAllReport,
    out: &std::path::Path,
) -> String {
    let names: Vec<String> = report
        .written
        .iter()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    let mut message = if names.is_empty() {
        format!("Nothing exported to {}.", out.display())
    } else {
        format!(
            "Exported {} files to {}: {}.",
            names.len(),
            out.display(),
            names.join(", ")
        )
    };
    if !report.skipped.is_empty() {
        let skipped: Vec<String> = report
            .skipped
            .iter()
            .map(|(slug, why)| format!("{slug} ({why})"))
            .collect();
        message.push_str(&format!(" Skipped: {}.", skipped.join(", ")));
    }
    message
}

/// The folder the Export to... dialog starts with: the tab's Export folder (where an Export all
/// or an Export to last wrote), else the Figure's folder.
pub fn export_to_default_folder(
    export_folder: Option<&std::path::Path>,
    figure_folder: &std::path::Path,
) -> std::path::PathBuf {
    export_folder.unwrap_or(figure_folder).to_path_buf()
}

/// The base name the Export to... dialog starts with: the Figure's export name.
pub fn export_to_default_name(figure: &Figure) -> String {
    digiplot_core::export_name(figure)
}

/// The clash list of an Export to... as the dialog shows it: one file name per line.
pub fn export_to_clash_text(clashes: &[std::path::PathBuf]) -> String {
    clashes
        .iter()
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The status line after an Export to...: the files written (names) and the folder.
pub fn export_to_message(plan: &digiplot_core::ExportToPlan, dest: &std::path::Path) -> String {
    let names: Vec<String> = plan
        .paths()
        .iter()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    let replaced = if plan.clashes.is_empty() {
        String::new()
    } else {
        format!(" ({} replaced)", plan.clashes.len())
    };
    format!(
        "Exported {} {} to {}: {}{replaced}.",
        names.len(),
        if names.len() == 1 { "file" } else { "files" },
        dest.display(),
        names.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use digiplot_core::{ColourMetric, Project, TraceKind};

    #[test]
    fn open_folder_command_picks_the_opener_of_the_os() {
        let folder = std::path::Path::new("some/folder");
        for (os, program) in [
            ("windows", "explorer"),
            ("macos", "open"),
            ("linux", "xdg-open"),
        ] {
            let (p, args) = open_folder_command(os, folder);
            assert_eq!(p, program);
            assert_eq!(args, vec![std::ffi::OsString::from("some/folder")]);
        }
    }

    #[test]
    fn open_folder_refuses_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let err = open_folder(&dir.path().join("nope")).unwrap_err();
        assert!(err.contains("not a folder"));
    }

    #[test]
    fn export_all_message_lists_what_was_written_and_what_was_skipped() {
        use digiplot_core::{ExportAllReport, SkipReason};
        use std::path::{Path, PathBuf};
        let out = Path::new("out");
        let report = ExportAllReport {
            written: vec![
                PathBuf::from("out/a.json"),
                PathBuf::from("out/a.csv"),
                PathBuf::from("out/a.overlay.png"),
            ],
            skipped: vec![
                ("b".to_string(), SkipReason::Uncalibrated),
                ("c".to_string(), SkipReason::NoPoints),
            ],
        };
        let m = export_all_message(&report, out);
        assert!(m.contains("3 files"), "{m}");
        assert!(m.contains("a.json, a.csv, a.overlay.png"), "{m}");
        assert!(
            m.contains("Skipped: b (not calibrated), c (no points)."),
            "{m}"
        );
        let none = ExportAllReport {
            written: vec![],
            skipped: vec![("b".to_string(), SkipReason::NoPoints)],
        };
        let m = export_all_message(&none, out);
        assert!(m.starts_with("Nothing exported"), "{m}");
        assert!(m.contains("b (no points)"), "{m}");
        let clean = export_all_message(&ExportAllReport::default(), out);
        assert!(!clean.contains("Skipped"), "{clean}");
    }

    #[test]
    fn export_to_starts_in_the_export_folder_else_the_figure_folder() {
        use std::path::Path;
        let figure_folder = Path::new("proj/fig-a");
        assert_eq!(
            export_to_default_folder(None, figure_folder),
            Path::new("proj/fig-a")
        );
        assert_eq!(
            export_to_default_folder(Some(Path::new("out")), figure_folder),
            Path::new("out")
        );
    }

    #[test]
    fn export_to_starts_with_the_figures_export_name() {
        let mut figure = Figure::new("fig-a");
        assert_eq!(export_to_default_name(&figure), "fig-a");
        figure.metadata.figure = Some("Fig. 35".to_string());
        assert_eq!(
            export_to_default_name(&figure),
            digiplot_core::export_name(&figure)
        );
        assert_eq!(export_to_default_name(&figure), "fig-35");
        // `figure` would overwrite figure.json: the default name never is one.
        figure.metadata.figure = Some("Figure".to_string());
        assert_ne!(export_to_default_name(&figure), "figure");
        assert!(digiplot_core::validate_base_name(&export_to_default_name(&figure)).is_ok());
    }

    #[test]
    fn export_to_texts_name_the_files() {
        use digiplot_core::{ExportFormat, ExportToPlan};
        use std::path::{Path, PathBuf};
        let plan = ExportToPlan {
            targets: vec![
                (ExportFormat::Json, PathBuf::from("out/a.json")),
                (ExportFormat::Csv, PathBuf::from("out/a.csv")),
            ],
            clashes: vec![PathBuf::from("out/a.csv")],
        };
        assert_eq!(export_to_clash_text(&plan.clashes), "a.csv");
        assert_eq!(export_to_clash_text(&[]), "");
        let m = export_to_message(&plan, Path::new("out"));
        assert!(m.contains("2 files"), "{m}");
        assert!(m.contains("a.json, a.csv"), "{m}");
        assert!(m.contains("1 replaced"), "{m}");
        let one = ExportToPlan {
            targets: vec![(ExportFormat::Json, PathBuf::from("out/a.json"))],
            clashes: vec![],
        };
        let m = export_to_message(&one, Path::new("out"));
        assert!(m.contains("1 file "), "{m}");
        assert!(!m.contains("replaced"), "{m}");
    }

    #[test]
    fn a_new_dataset_takes_the_settings_defaults_and_traces_with_them() {
        use crate::settings::Settings;
        use digiplot_core::{DatasetRef, History, Operation, RgbaImage, apply, apply_with_image};

        assert_eq!(
            metric_from_index(metric_index(ColourMetric::Rgb)),
            ColourMetric::Rgb
        );
        assert_eq!(
            metric_from_index(metric_index(ColourMetric::DeltaE)),
            ColourMetric::DeltaE
        );
        assert!(tolerance_max(ColourMetric::Rgb) > tolerance_max(ColourMetric::DeltaE));
        assert_eq!(slider_tolerance(ColourMetric::DeltaE, 12.4), 12.0);
        assert_eq!(slider_tolerance(ColourMetric::DeltaE, 250.0), 100.0);
        assert_eq!(slider_tolerance(ColourMetric::Rgb, 250.0), 250.0);
        assert_eq!(slider_tolerance(ColourMetric::Rgb, -3.0), 0.0);

        // The defaults chosen in the Settings reach a new Dataset, in one undo step.
        let mut settings = Settings::default();
        settings.set_trace_metric(ColourMetric::Rgb);
        settings.trace_tolerance = 90.0;
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |p| {
            add_dataset_with_trace_defaults(p, "OH", &[], settings.new_dataset_trace())
        })
        .unwrap();
        let d = &h.project().figures[0].datasets[0];
        assert_eq!(
            (d.effective_metric(), d.effective_tolerance()),
            (ColourMetric::Rgb, 90.0)
        );
        assert!(h.undo());
        assert!(h.project().figures[0].datasets.is_empty());
        assert!(h.redo());

        // The Trace control's operation (no metric, no tolerance) reads the Dataset's values;
        // the slider and metric choice store them through the shared Operation.
        let set = |h: &mut History, metric, tolerance| {
            apply(
                h,
                0,
                Operation::SetTraceSettings {
                    dataset: DatasetRef::Index(0),
                    metric,
                    tolerance,
                },
            )
            .unwrap()
        };
        let o = set(&mut h, Some(ColourMetric::DeltaE), None);
        assert!(o.changed);
        assert_eq!(
            h.project().figures[0].datasets[0].effective_tolerance(),
            10.0
        );
        set(
            &mut h,
            None,
            Some(slider_tolerance(ColourMetric::DeltaE, 4.4)),
        );
        assert_eq!(
            h.project().figures[0].datasets[0].effective_tolerance(),
            4.0
        );
        assert!(h.undo());
        assert_eq!(
            h.project().figures[0].datasets[0].effective_tolerance(),
            10.0
        );

        // A pale marker 9 delta E from the Dataset colour is found with tolerance 12 only.
        let mut img = RgbaImage::from_pixel(60, 60, [255, 255, 255, 255].into());
        for y in 20..30 {
            for x in 20..30 {
                img.put_pixel(x, y, [90, 215, 215, 255].into());
            }
        }
        h.edit_figure(0, |p| p.set_dataset_colour(0, [0, 200, 200]))
            .unwrap();
        let trace = |h: &mut History| {
            apply_with_image(
                h,
                0,
                Operation::AutoTrace {
                    dataset: DatasetRef::Index(0),
                    kind: TraceKind::Markers,
                    n: Some(20),
                    metric: None,
                    tolerance: None,
                    replace: true,
                    sampling: digiplot_core::LineSampling::default(),
                    follow_hidden: None,
                },
                Some(&img),
            )
        };
        set(&mut h, None, Some(4.0));
        assert!(trace(&mut h).is_err());
        set(&mut h, None, Some(12.0));
        let o = trace(&mut h).unwrap();
        assert!(
            o.message.contains("delta_e") && o.message.contains("tolerance 12"),
            "{}",
            o.message
        );
        assert_eq!(h.project().figures[0].datasets[0].points.len(), 1);
    }

    /// A Figure with two Datasets: "a" with two detected and one boxed marker, "b" with none. With
    /// `calibrated`, x = px / 10 and y = 1000 - 10 * py.
    fn figure_with_markers(calibrated: bool) -> Figure {
        use digiplot_core::{CalibrationPoint, CalibrationSlot, MarkerList, Point};
        let mut f = Figure::new("fig");
        f.add_dataset("a").unwrap();
        f.add_dataset("b").unwrap();
        f.datasets[0].markers = Some(MarkerList {
            detected: vec![Point { px: 10.0, py: 90.0 }, Point { px: 50.0, py: 50.0 }],
            boxed: vec![Point { px: 70.0, py: 20.0 }],
            removed: vec![],
        });
        if calibrated {
            for (slot, px, py, value) in [
                (CalibrationSlot::X1, 0.0, 100.0, 0.0),
                (CalibrationSlot::X2, 100.0, 100.0, 10.0),
                (CalibrationSlot::Y1, 0.0, 100.0, 0.0),
                (CalibrationSlot::Y2, 0.0, 0.0, 1000.0),
            ] {
                f.calibration
                    .set_point(slot, CalibrationPoint { px, py, value })
                    .unwrap();
            }
        }
        f
    }

    #[test]
    fn the_markers_table_lists_detected_then_boxed_with_values_when_calibrated() {
        let f = figure_with_markers(true);
        let rows = marker_rows(&f, 0);
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r.index, r.x.as_str(), r.y.as_str(), r.kind))
            .collect();
        assert_eq!(
            got,
            vec![
                (0, "1.0", "100.0", MarkerKind::Detected),
                (1, "5.0", "500.0", MarkerKind::Detected),
                (2, "7.0", "800.0", MarkerKind::Boxed),
            ]
        );
        // A Dataset with no Marker list, or none at all, has no rows.
        assert!(marker_rows(&f, 1).is_empty());
        assert!(marker_rows(&f, 5).is_empty());
    }

    #[test]
    fn the_markers_table_shows_no_value_until_the_calibration_is_complete() {
        let rows = marker_rows(&figure_with_markers(false), 0);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.x == NO_VALUE && r.y == NO_VALUE));
        assert_eq!(rows[2].kind, MarkerKind::Boxed);
    }

    #[test]
    fn marker_rows_are_selected_one_at_a_time_or_toggled_and_follow_the_list() {
        let f = figure_with_markers(false);
        let mut sel = MarkerSelection::default();
        assert!(sel.rows(&f, 0).is_empty());
        sel.only(0, 2);
        assert_eq!(sel.rows(&f, 0), vec![2]);
        // Ctrl+click adds a row (kept in order) and takes one out again.
        sel.toggle(0, 0);
        assert_eq!(sel.rows(&f, 0), vec![0, 2]);
        sel.toggle(0, 2);
        assert_eq!(sel.rows(&f, 0), vec![0]);
        // The selection is of one Dataset: it shows for no other, and a row of another starts afresh.
        assert!(sel.rows(&f, 1).is_empty());
        sel.toggle(1, 0);
        assert!(sel.rows(&f, 0).is_empty());
        // A row the list no longer has is not reported.
        sel.only(0, 7);
        assert!(sel.rows(&f, 0).is_empty());
        sel.only(0, 1);
        sel.clear();
        assert!(sel.rows(&f, 0).is_empty());
    }

    #[test]
    fn add_as_points_takes_the_selected_rows_or_every_marker_when_none_is_selected() {
        assert_eq!(markers_to_add(&[]), None);
        assert_eq!(markers_to_add(&[0, 2]), Some(vec![0, 2]));
        assert_eq!(markers_add_text(0, 0), "Add as Points");
        assert_eq!(markers_add_text(0, 3), "Add all 3 as Points");
        assert_eq!(markers_add_text(2, 3), "Add 2 selected as Points");
        assert_eq!(markers_title("OH", 3), "Markers of OH (3)");
    }

    #[test]
    fn listed_markers_are_drawn_as_squares_with_the_active_dataset_last() {
        use digiplot_core::{MarkerList, Point};
        let mut f = figure_with_markers(false);
        f.datasets[1].markers = Some(MarkerList {
            detected: vec![],
            boxed: vec![Point { px: 5.0, py: 6.0 }],
            removed: vec![],
        });
        let squares = marker_squares(&f, Some(0), &[1]);
        let got: Vec<_> = squares
            .iter()
            .map(|s| (s.dataset, s.x, s.y, s.selected, s.active))
            .collect();
        assert_eq!(
            got,
            vec![
                (1, 5.0, 6.0, false, false),
                (0, 10.0, 90.0, false, true),
                (0, 50.0, 50.0, true, true),
                (0, 70.0, 20.0, false, true),
            ]
        );
        // Without an active Dataset nothing is emphasised.
        assert!(marker_squares(&f, None, &[1]).iter().all(|s| !s.selected));
    }

    #[test]
    fn selecting_a_marker_row_centres_the_view_on_it_at_the_same_zoom() {
        let mut view = digiplot_core::editor::view::View::new(200.0, 100.0);
        view.set_viewport(400.0, 300.0);
        view.fit();
        let zoom = view.zoom();
        centre_on(&mut view, (400.0, 300.0), (30.0, 80.0));
        let (sx, sy) = view.image_to_screen(30.0, 80.0);
        assert!(
            (sx - 200.0).abs() < 1e-9 && (sy - 150.0).abs() < 1e-9,
            "{sx} {sy}"
        );
        assert_eq!(view.zoom(), zoom);
    }
}
