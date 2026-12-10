//! Per-user settings, kept in `settings.json` in the config directory (on Windows
//! `%LOCALAPPDATA%\digiplot`). Not part of any Project and not LiterArthur-facing.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use digiplot_core::trace::DEFAULT_POINTS;
use digiplot_core::{ColourMetric, CsvLayout, LineSampling, TraceKind};

use crate::view::DEFAULT_LOUPE_FACTOR;

/// Most Project folders kept in the Recent Projects list.
pub const MAX_RECENT: usize = 10;

const FILE_NAME: &str = "settings.json";

/// The folder of the Drafts, inside the config directory.
const DRAFTS_DIR: &str = "drafts";

/// Size of the point markers on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MarkerSize {
    S,
    #[default]
    M,
    L,
}

impl MarkerSize {
    /// Factor applied to the markers: M is the drawn size as it always was.
    pub fn scale(self) -> f64 {
        match self {
            Self::S => 0.7,
            Self::M => 1.0,
            Self::L => 1.5,
        }
    }

    /// Position in the S/M/L choice shown in the Settings dialog.
    pub fn index(self) -> i32 {
        match self {
            Self::S => 0,
            Self::M => 1,
            Self::L => 2,
        }
    }

    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::S),
            1 => Some(Self::M),
            2 => Some(Self::L),
            _ => None,
        }
    }
}

/// The colour scheme of the window: the OS's, or forced light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeSetting {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeSetting {
    /// Position in the System/Light/Dark choice shown in the Settings dialog.
    pub fn index(self) -> i32 {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::System),
            1 => Some(Self::Light),
            2 => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Column layout of Export CSV (Export panel), saved: core's [`CsvLayout`] in the form the
/// Settings file keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CsvLayoutSetting {
    #[default]
    Long,
    Wpd,
}

impl CsvLayoutSetting {
    pub fn layout(self) -> CsvLayout {
        match self {
            Self::Long => CsvLayout::Long,
            Self::Wpd => CsvLayout::Wpd,
        }
    }

    /// Position in the Long/WPD choice of the Export panel.
    pub fn index(self) -> i32 {
        match self {
            Self::Long => 0,
            Self::Wpd => 1,
        }
    }

    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Long),
            1 => Some(Self::Wpd),
            _ => None,
        }
    }
}

// An old settings file may still hold `show_metadata` (the View > Metadata toggle, now gone):
// unknown fields are ignored, so it loads and the next save drops it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Loupe magnification (0 is off).
    pub loupe_factor: u8,
    /// Loupe "Always show".
    pub loupe_always: bool,
    /// Snap: Calibration clicks and moves land on lines and crossings of the image (Alt places
    /// freely). On by default.
    pub snap: bool,
    /// Snap option Grid: Calibration and Pick clicks land on the plot's lines and crossings. On by
    /// default. Only counts while `snap` is on.
    pub snap_grid: bool,
    /// Snap option Lines: Pick clicks land on the centre line of a curve of the Dataset colour.
    /// Off by default.
    pub snap_lines: bool,
    /// Snap option Markers: Pick clicks land on the centre of a Marker symbol of the Dataset
    /// colour. On by default.
    pub snap_markers: bool,
    /// The folder the Save dialog starts in when a Draft is first saved (none: the dialog's own
    /// start). New Projects are Drafts in the drafts directory, not created here (ADR 0009).
    pub default_folder: Option<PathBuf>,
    pub marker_size: MarkerSize,
    /// Colour scheme: the OS's (default), light or dark.
    pub theme: ThemeSetting,
    /// Column layout of Export CSV in the Export panel.
    pub csv_layout: CsvLayoutSetting,
    /// Auto-trace defaults for new Datasets (Settings ▸ Auto-trace): the colour metric and its
    /// tolerance (in that metric's unit), the kind and the number of points N.
    pub trace_metric: ColourMetric,
    pub trace_tolerance: f64,
    pub trace_kind: TraceKind,
    pub trace_n: usize,
    /// Line sampling of a line trace: how its N Points are spread over the curve.
    pub trace_sampling: LineSampling,
    /// Whether a line trace follows its hidden stretches along the other Datasets' curves
    /// (glossary: Hidden stretch); on by default.
    pub trace_follow_hidden: bool,
    /// Whether the next start reopens the saved tabs (Settings ▸ Reopen last tabs at start); off
    /// by default: the app then starts on one empty Start page. The tabs are tracked either way.
    pub reopen_tabs: bool,
    /// Recent Project folders, newest first.
    pub recent: Vec<PathBuf>,
    /// The Project folder of every open tab, in tab order, reopened fresh from disk at the next
    /// start (a tab with no Project, the Start page, is not kept).
    pub open_tabs: Vec<PathBuf>,
    /// The folder of the tab that was active (none: the Start page was).
    pub active_tab: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            loupe_factor: DEFAULT_LOUPE_FACTOR,
            loupe_always: false,
            snap: true,
            snap_grid: true,
            snap_lines: false,
            snap_markers: true,
            default_folder: None,
            marker_size: MarkerSize::default(),
            theme: ThemeSetting::default(),
            csv_layout: CsvLayoutSetting::default(),
            trace_metric: ColourMetric::default(),
            trace_tolerance: ColourMetric::default().default_tolerance(),
            trace_kind: TraceKind::Line,
            trace_n: DEFAULT_POINTS,
            trace_sampling: LineSampling::default(),
            trace_follow_hidden: true,
            reopen_tabs: false,
            recent: Vec::new(),
            open_tabs: Vec::new(),
            active_tab: None,
        }
    }
}

/// Key under which two folder paths count as the same: separators and a trailing one are
/// ignored, and case on Windows.
fn normalised(path: &Path) -> Vec<String> {
    path.components()
        .map(|c| {
            let s = c.as_os_str().to_string_lossy().into_owned();
            if cfg!(windows) { s.to_lowercase() } else { s }
        })
        .collect()
}

impl Settings {
    /// Set the default colour metric. Another metric resets the tolerance to that metric's
    /// default, as on a Dataset.
    pub fn set_trace_metric(&mut self, metric: ColourMetric) {
        if metric != self.trace_metric {
            self.trace_metric = metric;
            self.trace_tolerance = metric.default_tolerance();
        }
    }

    /// The metric and tolerance a new Dataset starts with. A tolerance that a hand-edited
    /// file made unusable gives the metric's default.
    pub fn new_dataset_trace(&self) -> (ColourMetric, f64) {
        let t = self.trace_tolerance;
        let t = if t.is_finite() && t >= 0.0 {
            t
        } else {
            self.trace_metric.default_tolerance()
        };
        (self.trace_metric, t)
    }

    /// Put `folder` first in the Recent Projects (once), keeping at most [`MAX_RECENT`].
    pub fn push_recent(&mut self, folder: &Path) {
        let key = normalised(folder);
        self.recent.retain(|p| normalised(p) != key);
        self.recent.insert(0, folder.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    /// Keep the open tabs for the next start; true if that changed what is kept.
    pub fn set_open_tabs(&mut self, folders: Vec<PathBuf>, active: Option<PathBuf>) -> bool {
        let changed = self.open_tabs != folders || self.active_tab != active;
        self.open_tabs = folders;
        self.active_tab = active;
        changed
    }

    /// The tabs to reopen at start and the active one: the saved ones when `reopen_tabs` is on,
    /// none when it is off.
    pub fn tabs_to_reopen(&self) -> (Vec<PathBuf>, Option<PathBuf>) {
        if self.reopen_tabs {
            (self.open_tabs.clone(), self.active_tab.clone())
        } else {
            (Vec::new(), None)
        }
    }

    /// Drop `folder` from the Recent Projects.
    pub fn remove_recent(&mut self, folder: &Path) {
        let key = normalised(folder);
        self.recent.retain(|p| normalised(p) != key);
    }

    /// Read `settings.json` in `dir`. A missing or unreadable file, or one that is not valid
    /// Settings JSON, gives the defaults; unknown fields are ignored.
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE_NAME))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Write `settings.json` in `dir`, creating the directory.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(dir.join(FILE_NAME), text)
    }
}

/// The per-user config directory of the app: `%LOCALAPPDATA%\digiplot` on Windows,
/// otherwise `$XDG_CONFIG_HOME/digiplot` or `~/.config/digiplot`.
pub fn config_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let base = if cfg!(windows) {
        PathBuf::from(var("LOCALAPPDATA")?)
    } else if let Some(xdg) = var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg)
    } else {
        PathBuf::from(var("HOME")?).join(".config")
    };
    Some(base.join("digiplot"))
}

/// Where the Drafts live (ADR 0009): `drafts` in the config directory, so
/// `%LOCALAPPDATA%\digiplot\drafts` on Windows. A Project is a Draft when its folder is under it
/// (see [`is_under`]); nothing on disk marks one.
pub fn drafts_dir(config_dir: &Path) -> PathBuf {
    config_dir.join(DRAFTS_DIR)
}

/// True if `folder` is strictly inside `dir`, comparing the paths as written (made absolute,
/// separators and a trailing one ignored, case on Windows) without looking at the disk: it is
/// asked on every refresh of the window. A path with a `..` in it is under nothing: it names
/// another place than it reads like (the paths are not resolved here).
pub fn is_under(folder: &Path, dir: &Path) -> bool {
    let has_parent_dir = |path: &Path| path.components().any(|c| c == Component::ParentDir);
    if has_parent_dir(folder) || has_parent_dir(dir) {
        return false;
    }
    let key = |path: &Path| normalised(&std::path::absolute(path).unwrap_or(path.to_path_buf()));
    let (folder, dir) = (key(folder), key(dir));
    folder.len() > dir.len() && folder.starts_with(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn theme_maps_to_its_index_and_defaults_to_the_system() {
        assert_eq!(ThemeSetting::default(), ThemeSetting::System);
        for t in [
            ThemeSetting::System,
            ThemeSetting::Light,
            ThemeSetting::Dark,
        ] {
            assert_eq!(ThemeSetting::from_index(t.index()), Some(t));
        }
        assert_eq!(ThemeSetting::from_index(3), None);
    }

    #[test]
    fn marker_size_maps_to_the_scale_factor() {
        assert_eq!(MarkerSize::S.scale(), 0.7);
        assert_eq!(MarkerSize::M.scale(), 1.0);
        assert_eq!(MarkerSize::L.scale(), 1.5);
        for size in [MarkerSize::S, MarkerSize::M, MarkerSize::L] {
            assert_eq!(MarkerSize::from_index(size.index()), Some(size));
        }
        assert_eq!(MarkerSize::from_index(3), None);
        assert_eq!(MarkerSize::from_index(-1), None);
    }

    #[test]
    fn defaults_match_todays_behaviour() {
        let s = Settings::default();
        assert_eq!(s.loupe_factor, DEFAULT_LOUPE_FACTOR);
        assert!(!s.loupe_always);
        assert!(s.snap);
        assert!(s.snap_grid && !s.snap_lines && s.snap_markers);
        assert_eq!(s.default_folder, None);
        assert_eq!(s.marker_size, MarkerSize::M);
        assert_eq!(s.csv_layout, CsvLayoutSetting::Long);
        assert_eq!(
            s.new_dataset_trace(),
            (ColourMetric::DeltaE, 10.0),
            "the Auto-trace defaults are the core defaults"
        );
        assert_eq!((s.trace_kind, s.trace_n), (TraceKind::Line, DEFAULT_POINTS));
        assert_eq!(s.trace_sampling, LineSampling::EvenAlongCurve);
        assert!(s.trace_follow_hidden);
        assert!(s.recent.is_empty());
        assert!(s.open_tabs.is_empty() && s.active_tab.is_none());
        assert!(!s.reopen_tabs);
    }

    #[test]
    fn the_auto_trace_defaults_follow_the_metric_and_survive_a_save() {
        let mut s = Settings {
            trace_tolerance: 14.0,
            ..Settings::default()
        };
        s.set_trace_metric(ColourMetric::DeltaE);
        assert_eq!(
            s.trace_tolerance, 14.0,
            "the same metric keeps the tolerance"
        );
        s.set_trace_metric(ColourMetric::Rgb);
        assert_eq!(s.new_dataset_trace(), (ColourMetric::Rgb, 60.0));
        s.trace_tolerance = 75.0;
        s.trace_kind = TraceKind::Markers;
        s.trace_n = 35;
        s.trace_sampling = LineSampling::EvenInX;
        s.trace_follow_hidden = false;
        let dir = tempfile::tempdir().unwrap();
        s.save(dir.path()).unwrap();
        let back = Settings::load(dir.path());
        assert_eq!(back, s);
        assert_eq!(back.new_dataset_trace(), (ColourMetric::Rgb, 75.0));
        // A settings file from before these existed reads as the defaults.
        let old: Settings = serde_json::from_str(r#"{"loupe_factor": 4}"#).unwrap();
        assert_eq!(old.new_dataset_trace(), (ColourMetric::DeltaE, 10.0));
        assert_eq!(old.trace_sampling, LineSampling::EvenAlongCurve);
        assert!(old.trace_follow_hidden);
        let named: Settings = serde_json::from_str(r#"{"trace_sampling": "even_x"}"#).unwrap();
        assert_eq!(named.trace_sampling, LineSampling::EvenInX);
        // A hand-edited tolerance that cannot be used falls back to the metric's default.
        let bad = Settings {
            trace_tolerance: -2.0,
            ..Settings::default()
        };
        assert_eq!(bad.new_dataset_trace(), (ColourMetric::DeltaE, 10.0));
    }

    #[test]
    fn push_puts_newest_first() {
        let mut s = Settings::default();
        s.push_recent(&p("a"));
        s.push_recent(&p("b"));
        assert_eq!(s.recent, [p("b"), p("a")]);
    }

    #[test]
    fn push_moves_existing_to_front_without_duplicate() {
        let mut s = Settings::default();
        s.push_recent(&p("a"));
        s.push_recent(&p("b"));
        s.push_recent(&p("a"));
        assert_eq!(s.recent, [p("a"), p("b")]);
        // A trailing separator is the same folder.
        s.push_recent(&p("b/"));
        assert_eq!(s.recent, [p("b/"), p("a")]);
    }

    #[cfg(windows)]
    #[test]
    fn push_dedupes_case_and_separators_on_windows() {
        let mut s = Settings::default();
        s.push_recent(&p(r"C:\Data\Fig.digiplot"));
        s.push_recent(&p("c:/data/fig.digiplot"));
        assert_eq!(s.recent.len(), 1);
    }

    #[test]
    fn push_caps_at_ten() {
        let mut s = Settings::default();
        for i in 0..15 {
            s.push_recent(&p(&format!("f{i}")));
        }
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], p("f14"));
        assert_eq!(s.recent[9], p("f5"));
    }

    #[test]
    fn remove_drops_the_folder() {
        let mut s = Settings::default();
        s.push_recent(&p("a"));
        s.push_recent(&p("b"));
        s.remove_recent(&p("a/"));
        assert_eq!(s.recent, [p("b")]);
        s.remove_recent(&p("missing"));
        assert_eq!(s.recent, [p("b")]);
    }

    #[test]
    fn json_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings {
            loupe_factor: 8,
            loupe_always: true,
            snap: false,
            snap_grid: false,
            snap_lines: true,
            snap_markers: false,
            default_folder: Some(p("data")),
            marker_size: MarkerSize::L,
            theme: ThemeSetting::Dark,
            trace_metric: ColourMetric::Rgb,
            trace_tolerance: 80.0,
            trace_kind: TraceKind::Markers,
            trace_n: 30,
            trace_sampling: LineSampling::EvenInX,
            trace_follow_hidden: false,
            csv_layout: CsvLayoutSetting::Wpd,
            reopen_tabs: true,
            recent: vec![p("x"), p("y")],
            open_tabs: vec![p("x"), p("z")],
            active_tab: Some(p("z")),
        };
        let nested = dir.path().join("new").join("digiplot");
        s.save(&nested).unwrap();
        assert_eq!(Settings::load(&nested), s);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
        assert_eq!(
            Settings::load(&dir.path().join("nope")),
            Settings::default()
        );
    }

    #[test]
    fn garbage_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        for text in [
            "",
            "not json",
            "{\"loupe_factor\": \"x\"}",
            "[1,2]",
            "\u{0}\u{1}",
        ] {
            std::fs::write(dir.path().join(FILE_NAME), text).unwrap();
            assert_eq!(Settings::load(dir.path()), Settings::default(), "{text:?}");
        }
    }

    #[test]
    fn unknown_and_missing_fields_are_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"loupe_always": true, "future": [1], "marker_size": "S"}"#,
        )
        .unwrap();
        let s = Settings::load(dir.path());
        assert!(s.loupe_always);
        assert_eq!(s.marker_size, MarkerSize::S);
        assert_eq!(s.loupe_factor, DEFAULT_LOUPE_FACTOR);
        // A file from before the CSV layout was kept loads with the default one.
        assert_eq!(s.csv_layout, CsvLayoutSetting::Long);
        // A file from before Snap was kept loads with it on.
        assert!(s.snap);
        // A file from before the Snap options loads with their defaults.
        assert!(s.snap_grid && !s.snap_lines && s.snap_markers);
        // A file from before the tabs loads with none to reopen.
        assert!(s.open_tabs.is_empty() && s.active_tab.is_none());
    }

    #[test]
    fn an_older_file_keeps_its_snap_and_gets_the_option_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE_NAME), r#"{"snap": false}"#).unwrap();
        let s = Settings::load(dir.path());
        assert!(!s.snap);
        assert!(s.snap_grid && !s.snap_lines && s.snap_markers);
        // The options save and reload on their own.
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"snap_grid": false, "snap_lines": true, "snap_markers": false}"#,
        )
        .unwrap();
        let s = Settings::load(dir.path());
        assert!(s.snap && !s.snap_grid && s.snap_lines && !s.snap_markers);
    }

    #[test]
    fn an_old_file_with_the_metadata_toggle_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"loupe_factor": 4, "show_metadata": true, "marker_size": "L"}"#,
        )
        .unwrap();
        let s = Settings::load(dir.path());
        assert_eq!(s.loupe_factor, 4);
        assert_eq!(s.marker_size, MarkerSize::L);
        assert_eq!(s.csv_layout, CsvLayoutSetting::Long);
        // The next save no longer holds the toggle.
        s.save(dir.path()).unwrap();
        let text = std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
        assert!(!text.contains("show_metadata"), "{text}");
    }

    #[test]
    fn the_csv_layout_round_trips_and_maps_to_core() {
        for (setting, layout, index) in [
            (CsvLayoutSetting::Long, CsvLayout::Long, 0),
            (CsvLayoutSetting::Wpd, CsvLayout::Wpd, 1),
        ] {
            assert_eq!(setting.layout(), layout);
            assert_eq!(setting.index(), index);
            assert_eq!(CsvLayoutSetting::from_index(index), Some(setting));
            let dir = tempfile::tempdir().unwrap();
            let s = Settings {
                csv_layout: setting,
                ..Settings::default()
            };
            s.save(dir.path()).unwrap();
            assert_eq!(Settings::load(dir.path()).csv_layout, setting);
        }
        assert_eq!(CsvLayoutSetting::from_index(2), None);
        assert_eq!(CsvLayoutSetting::from_index(-1), None);
        let named: Settings = serde_json::from_str(r#"{"csv_layout": "Wpd"}"#).unwrap();
        assert_eq!(named.csv_layout, CsvLayoutSetting::Wpd);
    }

    #[test]
    fn the_open_tabs_are_kept_in_order_with_the_active_one_and_survive_a_save() {
        let mut s = Settings::default();
        assert!(!s.set_open_tabs(vec![], None), "nothing changed");
        assert!(s.set_open_tabs(vec![p("a"), p("b")], Some(p("b"))));
        assert!(!s.set_open_tabs(vec![p("a"), p("b")], Some(p("b"))));
        assert!(
            s.set_open_tabs(vec![p("a"), p("b")], Some(p("a"))),
            "another active tab is a change"
        );
        assert!(s.set_open_tabs(vec![p("a")], Some(p("a"))));

        let dir = tempfile::tempdir().unwrap();
        s.save(dir.path()).unwrap();
        let back = Settings::load(dir.path());
        assert_eq!(back.open_tabs, [p("a")]);
        assert_eq!(back.active_tab, Some(p("a")));
        // The tabs are not in the Recent Projects, and the other way round.
        assert!(back.recent.is_empty());
    }

    #[test]
    fn reopen_defaults_to_off() {
        assert!(!Settings::default().reopen_tabs);
    }

    #[test]
    fn reopen_an_old_file_without_it_loads_with_it_off() {
        let old: Settings =
            serde_json::from_str(r#"{"open_tabs": ["a"], "active_tab": "a"}"#).unwrap();
        assert!(!old.reopen_tabs);
        assert_eq!(old.open_tabs, [p("a")]);
    }

    #[test]
    fn reopen_round_trips_through_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings {
            reopen_tabs: true,
            ..Settings::default()
        };
        s.save(dir.path()).unwrap();
        assert!(Settings::load(dir.path()).reopen_tabs);
    }

    #[test]
    fn reopen_helper_gives_the_saved_tabs_only_when_on() {
        let mut s = Settings::default();
        s.set_open_tabs(vec![p("a"), p("b")], Some(p("b")));
        assert_eq!(s.tabs_to_reopen(), (vec![], None), "off: nothing");
        s.reopen_tabs = true;
        assert_eq!(
            s.tabs_to_reopen(),
            (vec![p("a"), p("b")], Some(p("b"))),
            "on: the saved tabs"
        );
    }

    #[test]
    fn reopen_tabs_are_still_tracked_while_it_is_off() {
        let mut s = Settings::default();
        assert!(!s.reopen_tabs);
        assert!(s.set_open_tabs(vec![p("a")], Some(p("a"))));
        assert_eq!(s.open_tabs, [p("a")]);
        assert_eq!(s.active_tab, Some(p("a")));
    }

    #[test]
    fn draft_the_drafts_directory_is_in_the_config_directory_and_holds_the_folders_under_it() {
        let config = p("cfg").join("digiplot");
        let drafts = drafts_dir(&config);
        assert_eq!(drafts, config.join("drafts"));
        assert!(is_under(&drafts.join("fig.digiplot"), &drafts));
        // A trailing separator is the same folder.
        assert!(is_under(&p("cfg/digiplot/drafts/fig.digiplot/"), &drafts));
        // The directory itself, a sibling and a folder only named alike are not under it.
        assert!(!is_under(&drafts, &drafts));
        assert!(!is_under(&config.join("fig.digiplot"), &drafts));
        assert!(!is_under(
            &p("cfg/digiplot/drafts-old/fig.digiplot"),
            &drafts
        ));
    }

    #[cfg(windows)]
    #[test]
    fn draft_is_under_ignores_case_and_separators_on_windows() {
        assert!(is_under(
            &p(r"C:\Users\Me\AppData\Local\digiplot\drafts\a.digiplot"),
            &p("c:/users/me/appdata/local/digiplot/drafts"),
        ));
    }

    #[test]
    fn draft_a_path_with_a_parent_component_is_under_nothing() {
        let drafts = drafts_dir(&p("cfg").join("digiplot"));
        // It reads as under the drafts directory, and names a Project outside it.
        assert!(!is_under(
            &drafts
                .join("sub")
                .join("..")
                .join("..")
                .join("real.digiplot"),
            &drafts
        ));
        assert!(!is_under(&p("cfg/digiplot/drafts/../x.digiplot"), &drafts));
        assert!(!is_under(
            &drafts.join("a.digiplot"),
            &p("cfg/digiplot/x/../drafts")
        ));
    }
}
