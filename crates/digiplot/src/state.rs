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
}
