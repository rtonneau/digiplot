// Release builds are GUI programs without a console window; debug builds keep it for panics.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! digiplot: the standalone figure digitiser, a Slint UI over `digiplot-core`.
//!
//! The window holds a list of tabs (`tabs.rs`), each one open Project or the Start page. The UI
//! keeps only view state per tab (mode, [`View`], the drag in progress, the active Dataset and
//! selected Point, the Calibration run in progress); every Project change goes through that tab's
//! core [`History`], so it can be undone, and a Project is saved back into its own folder. The
//! interaction rules live in `state.rs` and `tabs.rs` (pure, unit-tested); this file wires them
//! to the window.
//!
//! A new Project (opened image, paste, drop) is a Draft in `drafts` of the config directory,
//! written after every change; the first Save moves it where the user chooses (ADR 0009).
//!
//! `digiplot [<name>.digiplot]` opens the given Project folder at start, after the tabs of the last
//! run (kept in the Settings, read fresh from disk). With
//! `--control [<port>]` (default 7994) the window also listens on 127.0.0.1 for
//! `digiplot-mcp --connect <port>` (Live mode, ADR 0005): each request runs on the UI thread
//! through the active tab's History, as a user's edit would (`control.rs`).

mod control;
mod settings;
mod state;
mod tabs;
mod view;

use std::cell::{Cell, RefCell};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use digiplot_core::control::{Hello, Reply, Request};
use digiplot_core::{
    AxisScale, CalibrationPoint, CalibrationSlot, CropRegion, DatasetRef, Dropped, ExportFormats,
    Figure, IoError, Operation, PointSnapKind, Project, ProjectError, ProjectFile, RgbaImage,
    SnapKind, SnapOptions, add_figure, apply, apply_shared_field, apply_with_image,
    classify_dropped, digitise_command, export_all, export_csv, export_file_name, export_name,
    export_to, format_value, overlay_file_name, pasted_name, plan_export_to, remove_figure,
    rename_figure, save_export, save_overlay, set_shared_field,
};
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{
    CloseRequestResponse, Color, ComponentHandle, Image, Model, ModelRc, Rgba8Pixel,
    SharedPixelBuffer, SharedString, VecModel,
};

use digiplot_core::{ColourMetric, Metadata, TraceKind, ZoneMode, ZoneStamp, rasterise_zones};
use settings::{CsvLayoutSetting, MarkerSize, Settings, ThemeSetting};
use state::{
    Action, Brush, Calibrate, Command, Drag, MetaField, SLOTS, Scene, Selection, SidePanel,
    run_slot_name, slot_name,
};
use tabs::{CloseAsk, Opened, Session, Tab, Tabs, Unsaved};
use view::{
    DEFAULT_LOUPE_FACTOR, LOUPE_FACTORS, LOUPE_SIZE, Rect, TAB_BUTTON_WIDTH, loupe_visible,
    tab_strip, wheel_factor, zone_overlay,
};

slint::include_modules!();

/// The list models shown by the window, updated in place only when their rows change.
struct Models {
    tabs: Rc<VecModel<TabItem>>,
    markers: Rc<VecModel<PointMarker>>,
    crosses: Rc<VecModel<CalCross>>,
    slots: Rc<VecModel<SlotItem>>,
    datasets: Rc<VecModel<DatasetItem>>,
    tree: Rc<VecModel<TreeItem>>,
    points: Rc<VecModel<PointItem>>,
    marker_rows: Rc<VecModel<MarkerItem>>,
    listed_markers: Rc<VecModel<ListedMark>>,
    image_colours: Rc<VecModel<Color>>,
}

impl Models {
    fn new() -> Self {
        Self {
            tabs: Rc::new(VecModel::default()),
            markers: Rc::new(VecModel::default()),
            crosses: Rc::new(VecModel::default()),
            slots: Rc::new(VecModel::default()),
            datasets: Rc::new(VecModel::default()),
            tree: Rc::new(VecModel::default()),
            points: Rc::new(VecModel::default()),
            marker_rows: Rc::new(VecModel::default()),
            listed_markers: Rc::new(VecModel::default()),
            image_colours: Rc::new(VecModel::default()),
        }
    }

    fn attach(&self, ui: &AppWindow) {
        ui.set_tabs(ModelRc::from(self.tabs.clone()));
        ui.set_markers(ModelRc::from(self.markers.clone()));
        ui.set_crosses(ModelRc::from(self.crosses.clone()));
        ui.set_cal_slots(ModelRc::from(self.slots.clone()));
        ui.set_datasets(ModelRc::from(self.datasets.clone()));
        ui.set_tree(ModelRc::from(self.tree.clone()));
        ui.set_points(ModelRc::from(self.points.clone()));
        ui.set_marker_rows(ModelRc::from(self.marker_rows.clone()));
        ui.set_listed_markers(ModelRc::from(self.listed_markers.clone()));
        ui.set_image_colours(ModelRc::from(self.image_colours.clone()));
    }
}

/// Replace the rows of `model` if they differ from `rows`.
fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() || !model.iter().eq(rows.iter().cloned()) {
        model.set_vec(rows);
    }
}

/// What the Trace zone overlay shown in the window was drawn from: the active Dataset's stamps
/// (and the stroke being painted) over the Crop region. The picture is rebuilt only when this
/// changes.
#[derive(Debug, Clone, PartialEq)]
struct ZoneView {
    dataset: usize,
    stamps: Vec<ZoneStamp>,
    crop: Option<CropRegion>,
}

/// A Figure just added to a Project (see `App::try_add_figure`): its name, and whether the tab
/// shows it (it does not if its image cannot be read: the reason).
struct Added {
    name: String,
    shown: Result<(), String>,
}

/// An edit that came to nothing, as the status line says it (see `App::edit`): the refusal of
/// the edit itself, or of the History for a Figure that is not there.
struct Refused(String);

impl From<ProjectError> for Refused {
    fn from(e: ProjectError) -> Self {
        Self(e.to_string())
    }
}

struct App {
    /// The open tabs, each with its own Project and interaction state.
    tabs: Tabs,
    /// The first tab shown in the tab strip, once there are more than fit (see
    /// [`view::tab_strip`]).
    strip_first: usize,
    /// The tabs saved in the Settings were read at start (or there were none): from then on the
    /// Settings follow the tabs. Until then they are left as they are.
    tabs_restored: bool,
    /// The id of the tab whose metadata the window's fields show. A field commits when it loses
    /// the focus, possibly after another tab was shown: the commit carries the owner it was typed
    /// under and is dropped if that tab is no longer the active one, so text typed on one tab
    /// can never be written into another.
    fields_owner: Rc<Cell<u64>>,
    /// The side panel shown (none: collapsed). Kept per window, not per tab.
    side_panel: Option<SidePanel>,
    /// The Trace zone brush of Zone mode (not part of the Project).
    brush: Brush,
    /// The zone overlay last pushed to the window (`None`: none shown).
    shown_zones: Option<ZoneView>,
    /// Brush radius last pushed to the slider: set again only when it changes.
    shown_brush_radius: Option<f64>,
    /// Alt was held at the last button release: a Calibration click then does not snap.
    alt: bool,
    /// Alt is held now (from the pointer moves and the canvas's Alt key events): the Snap preview
    /// then shows nothing, as the click would not snap.
    hover_alt: bool,
    /// Image pixel under the pointer, if it is over the shown region.
    cursor: Option<(f64, f64)>,
    /// Screen position of the pointer over the canvas, for the Loupe.
    pointer: Option<(f64, f64)>,
    /// Loupe magnification of the view (0 is off) and "Always show". Not part of the Project.
    loupe_factor: u8,
    loupe_always: bool,
    /// Per-user settings and the directory they are saved in (none if it cannot be resolved).
    settings: Settings,
    config_dir: Option<PathBuf>,
    status: String,
    status_error: bool,
    /// The last error message shown, for Help > Report a bug.
    last_error: Option<String>,
    /// Texts last pushed to the four Calibration value fields. A field is set only when its text
    /// changes (or `force_cal_values`), so a refresh never overwrites what the user is typing.
    shown_cal_values: Option<[String; 4]>,
    force_cal_values: bool,
    /// One-shot requests to the window: `focus_cal_value` and the others below are applied by
    /// [`push`]; `focus_canvas` by [`refresh`], after `push` has set what the window shows.
    focus_cal_value: bool,
    focus_canvas: bool,
    clear_dataset_name: bool,
    /// Set the Trace control's kind and N from the Settings defaults (a new Dataset, or a
    /// changed default).
    apply_trace_defaults: bool,
    /// Trace metric and tolerance last pushed for the active Dataset, and the Settings
    /// Auto-trace defaults last pushed: set again only when they change, so a refresh never
    /// moves a slider the user is dragging.
    shown_trace: Option<(i32, f64)>,
    shown_default_trace: Option<(i32, f64, i32, usize, i32, bool)>,
    /// Text last pushed to each metadata text field ([`MetaField::TEXT`] order). A field is set
    /// only when its text changes, so a refresh never overwrites what the user is typing in
    /// another field; `None` sets them all.
    shown_fields: Option<Vec<String>>,
    /// A field to set again even if its text did not change (after the user edited it).
    refresh_field: Option<MetaField>,
    /// The same two for the Shared metadata text fields of the Project panel ([`SHARED_TEXT`]
    /// order).
    shown_shared: Option<Vec<String>>,
    refresh_shared: Option<MetaField>,
    /// Hex text last pushed to the colour field; set again only when it changes (or after a
    /// refused entry), so a refresh never overwrites what the user is typing.
    shown_hex: Option<String>,
    /// Recent Projects as last pushed to the menu.
    shown_recent: Option<Vec<PathBuf>>,
    refresh_hex: bool,
    /// The Control port the window listens on (`--control`), shown in the title.
    control_port: Option<u16>,
    /// The Drafts still to ask about (Save, Keep draft or Discard), when tabs or the window are
    /// being closed.
    closing: Option<Closing>,
    models: Models,
}

/// The Drafts a close of tabs, or of the window, still asks about: the id of each tab, the one
/// being asked first. `quit`: the window is closing, so the event loop ends once all were asked
/// (a Draft kept then stays in its tab, which the next start reopens).
struct Closing {
    queue: std::collections::VecDeque<u64>,
    quit: bool,
}

/// The user's answer to the question about a Draft (the Slint dialog's buttons).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DraftAnswer {
    Save,
    Keep,
    Discard,
    Cancel,
}

impl DraftAnswer {
    fn from_index(index: i32) -> Self {
        match index {
            0 => Self::Save,
            1 => Self::Keep,
            2 => Self::Discard,
            _ => Self::Cancel,
        }
    }
}

impl App {
    fn new(settings: Settings, config_dir: Option<PathBuf>) -> Self {
        let loupe_factor = Some(settings.loupe_factor)
            .filter(|f| LOUPE_FACTORS.contains(f))
            .unwrap_or(DEFAULT_LOUPE_FACTOR);
        let mut app = Self {
            tabs: Tabs::new(),
            strip_first: 0,
            tabs_restored: false,
            fields_owner: Rc::new(Cell::new(0)),
            side_panel: Some(SidePanel::STARTUP),
            brush: Brush::default(),
            shown_zones: None,
            shown_brush_radius: None,
            alt: false,
            hover_alt: false,
            cursor: None,
            pointer: None,
            loupe_factor,
            loupe_always: settings.loupe_always,
            settings,
            config_dir,
            status: String::new(),
            status_error: false,
            last_error: None,
            shown_cal_values: None,
            force_cal_values: false,
            focus_cal_value: false,
            focus_canvas: false,
            clear_dataset_name: false,
            apply_trace_defaults: true,
            shown_trace: None,
            shown_default_trace: None,
            shown_fields: None,
            refresh_field: None,
            shown_shared: None,
            refresh_shared: None,
            shown_hex: None,
            shown_recent: None,
            refresh_hex: false,
            control_port: None,
            closing: None,
            models: Models::new(),
        };
        app.set_drafts_dir();
        app
    }

    /// Where the Drafts live (ADR 0009), if the config directory could be resolved.
    fn drafts_dir(&self) -> Option<PathBuf> {
        self.config_dir.as_deref().map(settings::drafts_dir)
    }

    /// Tell the tabs where the Drafts are: a Project in a folder under it is one.
    fn set_drafts_dir(&mut self) {
        let dir = self.drafts_dir();
        self.tabs.set_drafts_dir(dir);
    }

    /// Remember a Project folder in the Recent Projects and save the settings. A failed save is
    /// reported in the status line but never stops the work.
    fn remember_folder(&mut self, folder: &std::path::Path) {
        self.settings.push_recent(folder);
        self.save_settings();
    }

    /// Drop a Project folder that failed to open from the Recent Projects (saved if it was
    /// there). Call before reporting the open error, so a failed save cannot hide it.
    fn forget_folder(&mut self, folder: &std::path::Path) {
        let before = self.settings.recent.len();
        self.settings.remove_recent(folder);
        if self.settings.recent.len() != before {
            self.save_settings();
        }
    }

    /// Empty the Recent Projects list.
    fn clear_recent(&mut self) {
        self.settings.recent.clear();
        self.save_settings();
    }

    /// Settings dialog: the Loupe magnification default. Saved, and applied now.
    fn set_default_loupe_factor(&mut self, factor: u8) {
        self.settings.loupe_factor = factor;
        self.loupe_factor = factor;
        self.save_settings();
    }

    /// Settings dialog: the Loupe "Always show" default. Saved, and applied now.
    fn set_default_loupe_always(&mut self, on: bool) {
        self.settings.loupe_always = on;
        self.loupe_always = on;
        self.save_settings();
    }

    /// Toolbar: Snap of Calibration clicks and moves on or off. Saved, and applied now.
    fn set_snap(&mut self, on: bool) {
        self.settings.snap = on;
        self.save_settings();
    }

    /// Toolbar popup or Settings: one Snap option (0 Grid, 1 Lines, 2 Markers) on or off. Saved,
    /// and applied now.
    fn set_snap_option(&mut self, option: i32, on: bool) {
        match option {
            0 => self.settings.snap_grid = on,
            1 => self.settings.snap_lines = on,
            2 => self.settings.snap_markers = on,
            _ => return,
        }
        self.save_settings();
    }

    /// The Snap options from the settings, for every snap call.
    fn snap_options(&self) -> SnapOptions {
        SnapOptions {
            grid: self.settings.snap_grid,
            lines: self.settings.snap_lines,
            markers: self.settings.snap_markers,
        }
    }

    /// Settings dialog: reopen the last tabs at the next start. Saved. The tabs are tracked
    /// whatever it is, so turning it on keeps the ones open now.
    fn set_reopen_tabs(&mut self, on: bool) {
        self.settings.reopen_tabs = on;
        self.save_settings();
    }

    /// A click on an item of the side toolbar: open its panel, or collapse the one shown.
    fn side_panel_click(&mut self, index: i32) {
        if let Some(panel) = SidePanel::from_index(index) {
            self.side_panel = state::side_panel_after_click(self.side_panel, panel);
        }
    }

    /// Export panel: the column layout of Export CSV. Saved.
    fn set_csv_layout(&mut self, layout: CsvLayoutSetting) {
        self.settings.csv_layout = layout;
        self.save_settings();
    }

    fn set_default_folder(&mut self, folder: Option<PathBuf>) {
        self.settings.default_folder = folder;
        self.save_settings();
    }

    fn set_marker_size(&mut self, size: MarkerSize) {
        self.settings.marker_size = size;
        self.save_settings();
    }

    fn set_theme(&mut self, theme: ThemeSetting) {
        self.settings.theme = theme;
        self.save_settings();
    }

    /// Settings ▸ Auto-trace: the default colour metric (another metric resets the tolerance).
    fn set_default_trace_metric(&mut self, metric: ColourMetric) {
        self.settings.set_trace_metric(metric);
        self.save_settings();
    }

    fn set_default_trace_tolerance(&mut self, tolerance: f64) {
        self.settings.trace_tolerance =
            state::slider_tolerance(self.settings.trace_metric, tolerance);
        self.save_settings();
    }

    fn set_default_trace_kind(&mut self, kind: TraceKind) {
        self.settings.trace_kind = kind;
        self.apply_trace_defaults = true;
        self.save_settings();
    }

    fn set_default_trace_sampling(&mut self, sampling: digiplot_core::LineSampling) {
        self.settings.trace_sampling = sampling;
        self.apply_trace_defaults = true;
        self.save_settings();
    }

    fn set_default_trace_follow_hidden(&mut self, on: bool) {
        self.settings.trace_follow_hidden = on;
        self.apply_trace_defaults = true;
        self.save_settings();
    }

    fn set_default_trace_n(&mut self, text: &str) {
        match state::parse_trace_n(text) {
            Ok(n) => {
                self.settings.trace_n = n;
                self.apply_trace_defaults = true;
                self.save_settings();
            }
            Err(message) => self.error(message),
        }
        // Show the saved value again (also when the text was refused or left empty).
        self.shown_default_trace = None;
    }

    /// The Trace control's colour metric for the active Dataset, through the same Operation as
    /// the agent tool (one undo step). Another metric resets the tolerance to its default.
    fn set_trace_metric(&mut self, metric: ColourMetric) {
        self.set_trace_settings(Some(metric), None);
    }

    /// The Trace control's tolerance for the active Dataset (one undo step).
    fn set_trace_tolerance(&mut self, tolerance: f64) {
        let metric = self
            .tab()
            .selection
            .active
            .and_then(|d| self.figure()?.datasets.get(d))
            .map(|d| d.effective_metric());
        let Some(metric) = metric else {
            return;
        };
        self.set_trace_settings(None, Some(state::slider_tolerance(metric, tolerance)));
    }

    fn set_trace_settings(&mut self, metric: Option<ColourMetric>, tolerance: Option<f64>) {
        let Some(d) = self.tab().selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let Some(s) = self.session_mut() else {
            return;
        };
        let op = Operation::SetTraceSettings {
            dataset: DatasetRef::Index(d),
            metric,
            tolerance,
        };
        let active = s.active_figure;
        match apply(&mut s.history, active, op) {
            Ok(outcome) if outcome.changed => {
                self.info(format!("{}. Ctrl+Z undoes it.", outcome.message))
            }
            Ok(_) => {}
            Err(e) => self.error(format!("Refused: {e}")),
        }
        // Show the Dataset's value again, also when nothing changed.
        self.shown_trace = None;
    }

    fn save_settings(&mut self) {
        if let Some(dir) = &self.config_dir
            && let Err(e) = self.settings.save(dir)
        {
            let message = format!("Could not save the settings in {}: {e}", dir.display());
            self.error(message);
        }
    }

    fn info(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_error = false;
    }

    fn error(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.last_error = Some(self.status.clone());
        self.status_error = true;
    }

    /// The active tab.
    fn tab(&self) -> &Tab {
        self.tabs.active()
    }

    fn tab_mut(&mut self) -> &mut Tab {
        self.tabs.active_mut()
    }

    /// The Project of the active tab (none on the Start page).
    fn session(&self) -> Option<&Session> {
        self.tabs.session()
    }

    fn session_mut(&mut self) -> Option<&mut Session> {
        self.tabs.session_mut()
    }

    fn figure(&self) -> Option<&Figure> {
        self.session().map(Session::figure)
    }

    /// Where a Calibration click or move of `slot` at image pixel `at` goes: through the Snap of
    /// the image (see [`state::snap_calibration`]), unless Snap is off or `alt` is held (`shared`:
    /// the position is the shared X1/Y1 cross's). Unchanged without a Project.
    fn snapped_calibration(
        &self,
        slot: CalibrationSlot,
        shared: bool,
        at: (f64, f64),
        alt: bool,
    ) -> state::CalibrationSnap {
        let Some(s) = self.session() else {
            return state::CalibrationSnap {
                at,
                kind: SnapKind::None,
            };
        };
        let rotation = s.figure().calibration.rotation_correction;
        let reads = state::calibration_reads(slot, shared, rotation);
        state::snap_calibration(
            &s.image,
            reads,
            at,
            s.view.zoom(),
            self.snap_options(),
            self.settings.snap,
            alt,
        )
    }

    /// The Snap preview now: where the next Calibration click, or the cross being dragged, would
    /// land on a line or crossing (see [`state::snap_preview`]), through the same
    /// [`App::snapped_calibration`] as the click, so the two agree.
    fn snap_preview(&self) -> Option<state::CalibrationSnap> {
        let tab = self.tab();
        let s = self.session()?;
        if tab.eyedropper {
            return None;
        }
        let (slot, shared, at) = match &tab.drag {
            // Hovering, or pressed and not yet moved: the click would place the next slot.
            Drag::None | Drag::Click { .. } => {
                (tab.calibrate.next_slot(), tab.calibrate.shared, self.cursor)
            }
            // A cross being dragged lands where the release puts it, also off the shown region.
            drag => {
                let (slot, at) = drag.moving_cross().unzip();
                (slot, s.figure().calibration.shared_origin, at)
            }
        };
        // Without a position the pointer is off the shown image.
        let at = at?;
        state::snap_preview(
            tab.mode,
            slot,
            true,
            self.snap_options(),
            self.settings.snap,
            self.hover_alt,
            |slot| self.snapped_calibration(slot, shared, at, self.hover_alt),
        )
    }

    /// A Pick click or Point drag released at its position, resolved through the Point snap (see
    /// [`state::snap_point_action`]): onto the Marker symbol or curve of the Dataset colour, else refused, unless
    /// Snap is off or Alt was held at the release. Any other action is returned as it is.
    fn snapped_point_action(&self, action: Action) -> Action {
        let Some(s) = self.session() else {
            return action;
        };
        state::snap_point_action(
            action,
            &s.image,
            s.figure(),
            self.tab().selection.active,
            s.view.zoom(),
            self.snap_options(),
            self.settings.snap,
            self.alt,
        )
    }

    /// The Point snap now, in Pick mode: for a Point being dragged where it is shown (and what it
    /// snapped to, if anything), else for the pointer hovering the image, where the next click
    /// would land. The same [`state::snap_dataset_point`] as the release, so the two agree.
    fn point_snap_now(&self) -> PointSnapNow {
        let tab = self.tab();
        let none = PointSnapNow {
            moving: None,
            preview: None,
        };
        let Some(s) = self.session() else {
            return none;
        };
        if tab.mode != state::Mode::Pick || tab.eyedropper {
            return none;
        }
        let zoom = s.view.zoom();
        let on = self.settings.snap;
        let options = self.snap_options();
        if let Some((hit, snap)) = state::moving_point_snapped(&tab.drag) {
            return PointSnapNow {
                moving: Some((hit, (snap.x, snap.y))),
                preview: Some(snap).filter(|s| s.snapped()),
            };
        }
        let hovering = matches!(tab.drag, Drag::None | Drag::Click { .. });
        let at = self.cursor.filter(|_| hovering);
        let active = tab
            .selection
            .active
            .and_then(|d| s.figure().datasets.get(d));
        PointSnapNow {
            moving: None,
            preview: at.and_then(|at| {
                state::point_snap_preview(
                    tab.mode,
                    true,
                    &s.image,
                    at,
                    active,
                    zoom,
                    options,
                    on,
                    self.hover_alt,
                )
            }),
        }
    }

    /// Recompute the cached Image colours if the Crop region changed since they were computed
    /// (or they never were). Every Crop change and every load goes through [`App::frame`].
    fn refresh_colours(&mut self) {
        if let Some(s) = self.session_mut() {
            let crop = s.figure().crop;
            if s.colours_for != Some(crop) {
                s.image_colours = digiplot_core::image_colours(&s.image, crop);
                s.colours_for = Some(crop);
            }
        }
    }

    /// The cached Image colours (empty without a Project).
    fn image_colours(&self) -> Vec<[u8; 3]> {
        self.session()
            .map(|s| s.image_colours.clone())
            .unwrap_or_default()
    }

    /// Show the Crop region (or the whole image) and fit it. Crop mode shows the whole image,
    /// with the current Crop region outlined, so a new one can be dragged anywhere.
    fn frame(&mut self, ui: &AppWindow) {
        self.refresh_colours();
        let mode = self.tab().mode;
        if let Some(s) = self.session_mut() {
            let crop = match mode {
                state::Mode::Crop => None,
                _ => s.figure().crop.map(Rect::from),
            };
            s.view.set_crop(crop);
            fit(ui, s);
        }
    }

    fn set_mode(&mut self, ui: &AppWindow, mode: state::Mode) {
        self.tab_mut().eyedropper = false;
        self.end_nudge_run();
        if self.session().is_none() || mode == self.tab().mode {
            return;
        }
        // Only entering or leaving Crop mode changes the region shown; keep the zoom otherwise.
        let reframe = (mode == state::Mode::Crop) != (self.tab().mode == state::Mode::Crop);
        self.side_panel = state::side_panel_after_mode(self.side_panel, self.tab().mode, mode);
        // Leaving Calibrate mode drops a run; entering it starts one if there is no Calibration.
        let tab = self.tabs.active_mut();
        tab.mode = mode;
        tab.drag = Drag::None;
        // Marker mode works on the Markers table: show it.
        if mode == state::Mode::Marker {
            tab.markers_view = true;
        }
        tab.calibrate = match tab.session.as_ref().map(Session::figure) {
            Some(p) if mode == state::Mode::Calibrate => Calibrate::start(&p.calibration),
            _ => Calibrate::default(),
        };
        self.force_cal_values = true;
        if reframe {
            self.frame(ui);
        }
        self.info(mode_hint(mode));
    }

    /// Apply an edit of the tab's Figure through the History; a refusal from core goes to the
    /// status line.
    fn edit<R, E: Display>(&mut self, f: impl FnOnce(&mut Figure) -> Result<R, E>) -> Option<R> {
        let tab = self.tabs.active_mut();
        let s = tab.session.as_mut()?;
        let active = s.active_figure;
        match s
            .history
            .edit_figure(active, |p| f(p).map_err(|e| Refused(e.to_string())))
        {
            Ok(r) => {
                tab.selection.normalise(s.figure());
                Some(r)
            }
            Err(Refused(e)) => {
                self.error(format!("Refused: {e}"));
                None
            }
        }
    }

    /// Undo (`back`) or redo one step. A step that changed another Figure shows that Figure
    /// first, so the change is seen where it happened.
    fn history_step(&mut self, ui: &AppWindow, back: bool) {
        if self.tab().drag != Drag::None || self.session().is_none() {
            return;
        }
        let stepped = self.tab_mut().step_history(back);
        self.force_cal_values = true;
        if stepped.figure_switched {
            self.show_active(ui);
            self.focus_canvas = true;
        } else if stepped.crop_changed {
            self.frame(ui);
        }
        if let Some(e) = stepped.error {
            self.error(format!("Cannot show that Figure: {e}"));
            return;
        }
        let figure = match self.session() {
            Some(s) if stepped.figure_switched => {
                format!(" (Figure {})", state::figure_label(s.figure()))
            }
            _ => String::new(),
        };
        match (back, stepped.done) {
            (true, true) => self.info(format!("Undone{figure}.")),
            (false, true) => self.info(format!("Redone{figure}.")),
            (true, false) => self.info("Nothing to undo."),
            (false, false) => self.info("Nothing to redo."),
        }
    }

    /// Calibrate mode with a Calibration run active (see [`Scene::placing`]).
    fn placing(&self) -> bool {
        self.tab().mode == state::Mode::Calibrate && self.tab().calibrate.placing()
    }

    /// End the run of arrow-key nudges: the next one is a new undo step. Called whenever the
    /// selection may change.
    fn end_nudge_run(&mut self) {
        if let Some(s) = self.session_mut() {
            s.history.end_run();
        }
    }

    /// Arrow key (`dx`, `dy` signs on the screen): move the selected Point, or the selected
    /// Calibration cross (in Calibrate mode, or in Navigate mode when one is selected), by 1
    /// screen pixel (10 with `shift`). A run of nudges of the same target is one undo step.
    fn nudge(&mut self, dx: i32, dy: i32, shift: bool) {
        let tab = self.tabs.active_mut();
        if tab.drag != Drag::None || tab.eyedropper {
            return;
        }
        let Some(s) = tab.session.as_mut() else {
            return;
        };
        let Some(delta) = state::nudge_delta(dx, dy, shift, s.view.zoom()) else {
            return;
        };
        let slot_selected = tab.mode == state::Mode::Navigate && tab.calibrate.slot.is_some();
        if tab.mode == state::Mode::Calibrate || slot_selected {
            if tab.calibrate.run {
                return;
            }
            let Some(slot) = tab.calibrate.slot else {
                return;
            };
            let Some(old) = s.figure().calibration.point(slot) else {
                return;
            };
            let point = CalibrationPoint {
                px: old.px + delta.0,
                py: old.py + delta.1,
                value: old.value,
            };
            let key = format!("nudge:cal:{}", slot_name(slot));
            let active = s.active_figure;
            match s.history.edit_figure_merged(active, &key, |p| {
                p.calibration
                    .set_point(slot, point)
                    .map_err(ProjectError::from)
            }) {
                Ok(()) => self.info(format!(
                    "{} moved to px {:.1}, py {:.1}.",
                    slot_name(slot),
                    point.px,
                    point.py
                )),
                Err(e) => self.error(format!("Refused: {e}")),
            }
            return;
        }
        let Some((d, i)) = tab.selection.point else {
            return;
        };
        let Some(old) = s.figure().datasets.get(d).and_then(|ds| ds.points.get(i)) else {
            return;
        };
        let to = (old.px + delta.0, old.py + delta.1);
        let key = format!("nudge:point:{d}:{i}");
        let active = s.active_figure;
        match s
            .history
            .edit_figure_merged(active, &key, |p| p.move_point(d, i, to.0, to.1))
        {
            Ok(()) => {
                let text = self.point_text(d, i);
                self.info(format!("Moved {text}."));
            }
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    fn drag_start(
        &mut self,
        ui: &AppWindow,
        pan: bool,
        button: i32,
        at: (f64, f64),
        ctrl: bool,
        shift: bool,
    ) {
        let action = self.begin_drag(pan, button, at, ctrl, shift);
        self.apply(ui, action);
    }

    /// The press of a drag, without the window: starts `tab.drag` and returns what to do at once.
    /// `ctrl`, `shift`: the modifiers held at the press, which pick the brush of a Zone drag.
    fn begin_drag(
        &mut self,
        pan: bool,
        button: i32,
        at: (f64, f64),
        ctrl: bool,
        shift: bool,
    ) -> Action {
        if self.tab().drag != Drag::None {
            return Action::None;
        }
        self.end_nudge_run();
        if self.tab().eyedropper && !pan && button == state::BUTTON_LEFT {
            self.sample_colour(at);
            return Action::None;
        }
        let (placing, marker_scale) = (self.placing(), self.settings.marker_size.scale());
        let brush = self.brush.for_drag(ctrl, shift);
        let tab = self.tabs.active_mut();
        let Some(s) = tab.session.as_ref() else {
            return Action::None;
        };
        let scene = Scene {
            mode: tab.mode,
            view: &s.view,
            figure: s.figure(),
            active: tab.selection.active,
            placing,
            marker_scale,
            brush,
        };
        let (drag, action) = Drag::press(&scene, pan, button, at);
        tab.drag = drag;
        action
    }

    fn pointer_moved(&mut self, at: (f64, f64), alt: bool) {
        self.hover_alt = alt;
        let tab = self.tabs.active_mut();
        let Some(s) = tab.session.as_mut() else {
            return;
        };
        if tab.drag.moved(&mut s.view, at) {
            s.auto_fit = false;
        }
        self.pointer = Some(at);
        self.cursor = s
            .view
            .shows(at.0, at.1)
            .then(|| s.view.screen_to_image(at.0, at.1));
    }

    fn drag_end(&mut self, ui: &AppWindow, button: i32, at: (f64, f64), alt: bool) {
        self.alt = alt;
        let (placing, marker_scale, brush) = (
            self.placing(),
            self.settings.marker_size.scale(),
            self.brush,
        );
        let tab = self.tabs.active_mut();
        let Some(s) = tab.session.as_ref() else {
            return;
        };
        let scene = Scene {
            mode: tab.mode,
            view: &s.view,
            figure: s.figure(),
            active: tab.selection.active,
            placing,
            marker_scale,
            brush,
        };
        let (drag, action) = std::mem::take(&mut tab.drag).release(&scene, button, at);
        tab.drag = drag;
        let action = self.snapped_point_action(action);
        self.apply(ui, action);
    }

    fn apply(&mut self, ui: &AppWindow, action: Action) {
        match action {
            Action::None => {}
            Action::SelectPoint { dataset, point } => {
                self.tab_mut().selection.select_point(dataset, point);
                // A Point and a Calibration cross are never selected together.
                self.tab_mut().calibrate.slot = None;
                let text = self.point_text(dataset, point);
                let how = if self.tab().mode == state::Mode::Pick {
                    "Drag it to move it; Delete removes it."
                } else {
                    "Delete removes it; the arrow keys nudge it."
                };
                self.info(format!("Selected {text}. {how}"));
            }
            Action::AddPoint { at } => self.add_point(at),
            Action::MovePoint { dataset, point, to } => {
                if self
                    .edit(|p| p.move_point(dataset, point, to.0, to.1))
                    .is_some()
                {
                    let text = self.point_text(dataset, point);
                    self.info(format!("Moved {text}."));
                }
            }
            Action::DeletePoint { dataset, point } => self.delete_point(dataset, point),
            Action::PlaceCalibration { at } => self.place_calibration(at),
            Action::SelectSlot(slot) => self.select_slot(ui, slot),
            Action::Deselect => {
                self.end_nudge_run();
                self.tab_mut().selection.point = None;
                self.tab_mut().calibrate.slot = None;
            }
            Action::MoveCross { slot, to } => self.move_cross(slot, to),
            Action::Crop { start, end } => self.finish_crop(ui, start, end),
            Action::Outside => self.error("Click on the image."),
            Action::PickRefused { reason } => self.error(reason.message()),
            Action::NoDataset => self.error("No active Dataset: add or select one first."),
            Action::Paint { dataset, stamp } => self.paint_zone(dataset, stamp),
            Action::AddMarker {
                dataset,
                x,
                y,
                width,
                height,
            } => self.add_marker_box(dataset, [x, y, width, height]),
            Action::SelectMarker { dataset, marker } => {
                self.select_marker_on_canvas(dataset, marker)
            }
        }
    }

    /// A finished stroke: one Trace zone stamp on the Dataset through the shared Operation, so
    /// it is one undo step.
    fn paint_zone(&mut self, dataset: usize, stamp: ZoneStamp) {
        let tab = self.tabs.active_mut();
        let Some(s) = tab.session.as_mut() else {
            return;
        };
        let what = match stamp.mode {
            ZoneMode::Include => "include",
            ZoneMode::Exclude => "exclude",
            ZoneMode::Erase => "erase",
        };
        let active = s.active_figure;
        match state::add_zone_stamp(&mut s.history, active, dataset, stamp) {
            Ok(outcome) => {
                tab.selection.normalise(s.figure());
                self.info(format!(
                    "Painted {what} zone: {}. Ctrl+Z undoes it.",
                    outcome.message
                ));
            }
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    /// Choose the brush (`index`: Include, Exclude, Eraser) and paint with it.
    fn set_brush(&mut self, ui: &AppWindow, index: i32) {
        self.brush.mode = state::brush_mode(index);
        self.set_mode(ui, state::Mode::Zone);
        self.info(mode_hint(state::Mode::Zone));
    }

    fn set_brush_radius(&mut self, value: f64) {
        self.brush.radius = state::slider_radius(value);
    }

    /// Remove every Trace zone of the active Dataset (one undo step).
    fn clear_zones(&mut self) {
        let Some(d) = self.tab().selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let Some(s) = self.session_mut() else {
            return;
        };
        let active = s.active_figure;
        match state::clear_zone_stamps(&mut s.history, active, d) {
            Ok(outcome) => self.info(format!("{}. Ctrl+Z undoes it.", outcome.message)),
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    /// Remove every Point of the active Dataset (one undo step); the dialog has confirmed.
    fn clear_points(&mut self) {
        let Some(d) = self.tab().selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let Some(s) = self.session_mut() else {
            return;
        };
        let active = s.active_figure;
        match state::clear_points(&mut s.history, active, d) {
            Ok(outcome) => {
                self.tab_mut().selection.point = None;
                self.info(format!("{}. Ctrl+Z undoes it.", outcome.message));
            }
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    /// Run an Operation on the Marker list of the active tab's Figure through the History (one
    /// undo step), with the Figure's loaded image for the ones that read it. A refusal goes to
    /// the status line.
    fn marker_op(&mut self, op: Operation) -> Option<digiplot_core::OpOutcome> {
        let tab = self.tabs.active_mut();
        let s = tab.session.as_mut()?;
        let (_, editor) = s.parts();
        match apply_with_image(
            &mut editor.history,
            editor.active_figure,
            op,
            Some(&editor.image),
        ) {
            Ok(outcome) => {
                tab.selection.normalise(s.figure());
                Some(outcome)
            }
            Err(e) => {
                self.error(format!("Refused: {e}"));
                None
            }
        }
    }

    /// The active Dataset for a Marker list edit, or the refusal on the status line.
    fn marker_dataset(&mut self) -> Option<usize> {
        let d = self.tab().selection.active;
        if d.is_none() {
            self.error("No active Dataset: add or select one first.");
        }
        d
    }

    /// The rows selected in the Markers table of the active Dataset `d`.
    fn selected_marker_rows(&self, d: usize) -> Vec<usize> {
        match self.figure() {
            Some(p) => self.tab().marker_selection.rows(p, d),
            None => Vec::new(),
        }
    }

    /// The Datasets panel shows the Markers table (`on`) or the Points table.
    fn set_markers_view(&mut self, on: bool) {
        self.tab_mut().markers_view = on;
    }

    /// The Markers table's Detect: rebuild the active Dataset's detected markers (one undo step).
    fn detect_markers(&mut self) {
        let Some(d) = self.marker_dataset() else {
            return;
        };
        let op = Operation::DetectMarkers {
            dataset: DatasetRef::Index(d),
        };
        if let Some(outcome) = self.marker_op(op) {
            // Detected markers took new indices: no row stays selected.
            self.tab_mut().marker_selection.clear();
            self.info(format!("{}. Ctrl+Z undoes it.", outcome.message));
        }
    }

    /// The Markers table's Add as Points: a Point at each selected marker, or at every listed
    /// marker when none is selected (one undo step).
    fn markers_to_points(&mut self) {
        let Some(d) = self.marker_dataset() else {
            return;
        };
        let indices = state::markers_to_add(&self.selected_marker_rows(d));
        let op = Operation::MarkersToPoints {
            dataset: DatasetRef::Index(d),
            indices,
        };
        if let Some(outcome) = self.marker_op(op) {
            self.info(format!("{}. Ctrl+Z undoes it.", outcome.message));
        }
    }

    /// The Markers table's Remove: the selected markers leave the list, last first so the
    /// indices still to remove stay valid; each is one undo step.
    fn remove_markers(&mut self) {
        let Some(d) = self.marker_dataset() else {
            return;
        };
        let rows = self.selected_marker_rows(d);
        if rows.is_empty() {
            self.error("Select a marker in the table first (Ctrl+click selects several).");
            return;
        }
        let mut removed = 0;
        for &row in rows.iter().rev() {
            let op = Operation::RemoveMarker {
                dataset: DatasetRef::Index(d),
                index: row,
            };
            if self.marker_op(op).is_none() {
                break;
            }
            removed += 1;
        }
        if removed > 0 {
            self.tab_mut().marker_selection.clear();
            let steps = if removed == 1 {
                "Ctrl+Z brings it back".to_string()
            } else {
                format!("Ctrl+Z brings them back, one at a time ({removed} steps)")
            };
            self.info(format!(
                "Removed {removed} {}. {steps}.",
                if removed == 1 { "marker" } else { "markers" }
            ));
        }
    }

    /// A click on row `row` of the Markers table (`ctrl`: toggle it in the selection): select it
    /// and pan the view to it (centred in a canvas of `viewport`, zoom unchanged).
    fn select_marker_row(&mut self, row: usize, ctrl: bool, viewport: (f64, f64)) {
        self.end_nudge_run();
        let Some(d) = self.tab().selection.active else {
            return;
        };
        let tab = self.tabs.active_mut();
        let Some(s) = tab.session.as_mut() else {
            return;
        };
        let Some(m) = s
            .figure()
            .datasets
            .get(d)
            .and_then(|ds| ds.markers.as_ref())
            .and_then(|list| list.listed().nth(row))
        else {
            return;
        };
        if ctrl {
            tab.marker_selection.toggle(d, row);
        } else {
            tab.marker_selection.only(d, row);
        }
        if tab.marker_selection.rows(s.figure(), d).contains(&row) {
            state::centre_on(&mut s.view, viewport, (m.px, m.py));
            s.auto_fit = false;
        }
    }

    /// A click on a listed marker of the canvas in Marker mode: select its row (the table is
    /// shown; the view stays, the marker is under the pointer).
    fn select_marker_on_canvas(&mut self, dataset: usize, marker: usize) {
        self.end_nudge_run();
        let tab = self.tab_mut();
        tab.marker_selection.only(dataset, marker);
        tab.markers_view = true;
        let name = self
            .figure()
            .and_then(|p| p.datasets.get(dataset))
            .map(|d| d.name.clone())
            .unwrap_or_default();
        self.info(format!("Selected marker {} of {name}.", marker + 1));
    }

    /// A finished box in Marker mode: add a boxed marker to the Dataset, or select the listed
    /// marker already inside the box (one undo step for an addition).
    fn add_marker_box(&mut self, dataset: usize, [x, y, width, height]: [f64; 4]) {
        let op = Operation::AddMarker {
            dataset: DatasetRef::Index(dataset),
            x,
            y,
            width,
            height,
        };
        let Some(outcome) = self.marker_op(op) else {
            return;
        };
        let tab = self.tab_mut();
        tab.markers_view = true;
        if let Some(i) = outcome.new_marker {
            tab.marker_selection.only(dataset, i);
            self.info(format!("Added boxed marker {}. Ctrl+Z undoes it.", i + 1));
        } else if let Some(i) = outcome.selected_marker {
            tab.marker_selection.only(dataset, i);
            self.info(format!(
                "Marker {} is already listed inside the box: selected, none added.",
                i + 1
            ));
        } else {
            self.info(outcome.message);
        }
    }

    /// `point 3 of OH (x 1.5, y 20.0)`, values while the Calibration is complete.
    fn point_text(&self, dataset: usize, point: usize) -> String {
        let Some(p) = self.figure() else {
            return String::new();
        };
        let name = p.dataset(dataset).map(|d| d.name.as_str()).unwrap_or("?");
        match p.point_value(dataset, point) {
            Ok((x, y)) => format!(
                "point {} of {name} (x {}, y {})",
                point + 1,
                format_value(x),
                format_value(y)
            ),
            Err(_) => format!("point {} of {name}", point + 1),
        }
    }

    /// Pick mode click: a Point in the active Dataset; without any Dataset, a first one named
    /// [`state::FIRST_DATASET`] is created with it, in one undo step.
    fn add_point(&mut self, at: (f64, f64)) {
        let created = self.tab().selection.active.is_none();
        let colours = self.image_colours();
        let added = match self.tab().selection.active {
            Some(d) => self.edit(|p| p.add_point(d, at.0, at.1)).map(|i| (d, i)),
            None => self.edit(|p| {
                let d = p.add_dataset_with_image_colours(state::FIRST_DATASET, &colours)?;
                let i = p.add_point(d, at.0, at.1)?;
                Ok::<_, ProjectError>((d, i))
            }),
        };
        if let Some((d, i)) = added {
            self.tab_mut().selection.select_point(d, i);
            let text = self.point_text(d, i);
            if created {
                self.info(format!(
                    "Added {text}. No Dataset existed, so `{}` was created: rename it in the Datasets panel.",
                    state::FIRST_DATASET
                ));
            } else {
                self.info(format!("Added {text}."));
            }
        }
    }

    fn delete_point(&mut self, dataset: usize, point: usize) {
        let text = self.point_text(dataset, point);
        if self.edit(|p| p.remove_point(dataset, point)).is_some() {
            self.tab_mut().selection.point = None;
            self.info(format!("Deleted {text}. Ctrl+Z brings it back."));
        }
    }

    fn delete_selected(&mut self) {
        // A drag holds the index of the Point it moves: deleting now would move another one.
        if self.tab().drag != Drag::None {
            return;
        }
        match self.tab().selection.point {
            Some((d, i)) => self.delete_point(d, i),
            None => self.info("No Point selected: click one in Pick mode, or in the point list."),
        }
    }

    /// A click in Calibrate mode: the next pending cross of the run. After the fourth, the X1
    /// value field takes the keyboard focus. Without a run (the Calibration is set) it does
    /// nothing but say what to do.
    fn place_calibration(&mut self, at: (f64, f64)) {
        // Snap to a line or crossing (unless Snap is off or Alt): only for a click that will be
        // taken.
        let at = match self.tab().calibrate.next_slot() {
            Some(slot) => {
                let shared = self.tab().calibrate.shared;
                self.snapped_calibration(slot, shared, at, self.alt).at
            }
            None => at,
        };
        match self.tab_mut().calibrate.place(at) {
            Ok(slot) => {
                let shared = self.tab().calibrate.shared;
                let message = match self.tab().calibrate.next_slot() {
                    Some(next) => format!(
                        "{} placed at px {:.1}, py {:.1}. Next: click {}. Esc takes the last one back.",
                        run_slot_name(slot, shared),
                        at.0,
                        at.1,
                        run_slot_name(next, shared)
                    ),
                    None => {
                        self.focus_cal_value = true;
                        // The value fields are in the Calibration panel.
                        self.side_panel = Some(SidePanel::Calibration);
                        format!(
                            "{} placed at px {:.1}, py {:.1}. Type the four values (Enter moves on), then Apply.",
                            run_slot_name(slot, shared),
                            at.0,
                            at.1
                        )
                    }
                };
                self.info(message);
            }
            Err(message) => self.info(message),
        }
    }

    /// A press on a Calibration cross outside a run: select it for the arrow keys.
    fn select_slot(&mut self, ui: &AppWindow, slot: CalibrationSlot) {
        self.end_nudge_run();
        // Navigate only selects: it stays in Navigate. Elsewhere a cross press means Calibrate.
        if self.tab().mode != state::Mode::Navigate {
            self.set_mode(ui, state::Mode::Calibrate);
        }
        if self.tab().calibrate.run {
            return;
        }
        self.tab_mut().calibrate.slot = Some(slot);
        self.tab_mut().selection.point = None;
        let how = if self.tab().mode == state::Mode::Navigate {
            "use the arrow keys (Shift for 10 pixels)"
        } else {
            "drag its cross, or use the arrow keys (Shift for 10 pixels)"
        };
        self.info(format!("{} selected: {how}.", slot_name(slot)));
    }

    /// The Recalibrate button: a Calibration run over the existing Calibration, whose crosses
    /// stay until Apply and whose values fill the fields.
    fn recalibrate(&mut self, ui: &AppWindow) {
        self.set_mode(ui, state::Mode::Calibrate);
        let Some(cal) = self.figure().map(|p| p.calibration.clone()) else {
            return;
        };
        self.tab_mut().calibrate.recalibrate(&cal);
        self.force_cal_values = true;
        self.info(if cal.shared_origin {
            "Recalibrate: click X1/Y1, X2 and Y2 in turn. Esc takes the last one back."
        } else {
            "Recalibrate: click X1, X2, Y1 and Y2 in turn. Esc takes the last one back."
        });
    }

    /// Apply the four typed values: with a run, all four points (the pending positions) in one
    /// edit; without, the values at the current positions. A refusal shows the error and keeps
    /// the run and the Project.
    fn apply_calibration(&mut self, texts: [String; 4]) {
        let Some(p) = self.figure() else {
            return;
        };
        let was_run = self.tab().calibrate.run;
        let built = self.tab().calibrate.apply(&p.calibration, &texts);
        let cal = match built {
            Ok(cal) => cal,
            Err(message) => {
                self.error(format!("Refused: {message}"));
                return;
            }
        };
        let edited = self.edit(|p| {
            p.calibration = cal.clone();
            Ok::<_, std::convert::Infallible>(())
        });
        if edited.is_none() {
            return;
        }
        self.tab_mut().calibrate.applied(&cal);
        self.force_cal_values = true;
        self.focus_canvas = true;
        self.info(if was_run {
            "Calibration applied."
        } else {
            "Calibration values applied."
        });
    }

    /// The user edited the four value fields: keep their texts with the tab, so they are still
    /// there when it is shown again after another tab.
    fn cal_values_edited(&mut self, texts: [String; 4]) {
        if self.session().is_none() {
            return;
        }
        // The fields already show these: `push` must not set them again under the user's cursor.
        self.shown_cal_values = Some(texts.clone());
        self.tab_mut().calibrate.edited(texts);
    }

    fn move_cross(&mut self, slot: CalibrationSlot, to: (f64, f64)) {
        let Some(old) = self.figure().and_then(|p| p.calibration.point(slot)) else {
            return;
        };
        // The drag shows the cross where the pointer is; it lands on a line or crossing on release.
        let shared = self.figure().is_some_and(|p| p.calibration.shared_origin);
        let to = self.snapped_calibration(slot, shared, to, self.alt).at;
        let point = CalibrationPoint {
            px: to.0,
            py: to.1,
            value: old.value,
        };
        if self
            .edit(|p| p.calibration.set_point(slot, point))
            .is_some()
        {
            self.info(format!(
                "{} moved to px {:.1}, py {:.1}.",
                slot_name(slot),
                to.0,
                to.1
            ));
        }
    }

    fn set_scale(&mut self, x_axis: bool, log: bool) {
        let scale = if log {
            AxisScale::Log10
        } else {
            AxisScale::Linear
        };
        let done = self.edit(|p| {
            if x_axis {
                p.calibration.set_x_scale(scale)
            } else {
                p.calibration.set_y_scale(scale)
            }
        });
        if done.is_some() {
            let axis = if x_axis { "x" } else { "y" };
            let kind = if log { "log10" } else { "linear" };
            self.info(format!("The {axis} axis is {kind}."));
        }
    }

    /// The "X1 = Y1 (shared origin)" checkbox: one Figure edit, so one undo step; on moves Y1 to
    /// X1's pixel, off keeps the positions. A run's click order changes with it.
    fn set_shared_origin(&mut self, on: bool) {
        if self.edit(|p| p.calibration.set_shared_origin(on)).is_some() {
            if let Some(cal) = self.figure().map(|p| p.calibration.clone()) {
                self.tab_mut().calibrate.shared_origin_changed(&cal);
            }
            self.info(if on {
                "Shared origin is on: X1 and Y1 share one pixel, with separate values."
            } else {
                "Shared origin is off."
            });
        }
    }

    fn set_rotation_correction(&mut self, on: bool) {
        if self
            .edit(|p| p.calibration.set_rotation_correction(on))
            .is_some()
        {
            self.info(if on {
                "Rotation correction is on."
            } else {
                "Rotation correction is off."
            });
        }
    }

    fn select_dataset(&mut self, index: usize) {
        self.end_nudge_run();
        let Some(name) = self
            .figure()
            .and_then(|p| p.datasets.get(index))
            .map(|d| d.name.clone())
        else {
            return;
        };
        self.tab_mut().selection.select_dataset(index);
        self.info(format!("Active Dataset: {name}."));
    }

    /// A click on row `row` of the Project panel's tree: a Figure row shows that Figure, a
    /// Dataset row shows its Figure and makes the Dataset the active one, the Project row does
    /// nothing.
    fn select_tree_row(&mut self, ui: &AppWindow, row: usize) {
        let Some(s) = self.session() else {
            return;
        };
        let rows = state::tree_rows(s.project(), s.active_figure, self.tab().selection.active);
        let Some(row) = rows.get(row) else {
            return;
        };
        let (Some(figure), dataset) = (row.figure, row.dataset) else {
            return;
        };
        // The Dataset is selected only on the Figure that was asked for: when that Figure could
        // not be shown, its error stays on the status line and nothing else changes.
        if self.select_figure(ui, figure)
            && let Some(dataset) = dataset
        {
            self.select_dataset(dataset);
        }
    }

    /// Show Figure `index` of the active tab: its image, with the zoom and pan it was left at.
    /// The selection and the Calibration run belong to the Figure that was shown, so they start
    /// afresh. A Figure whose image cannot be read stays unshown, with the reason in the status
    /// line. True if Figure `index` is the one shown when it returns.
    fn select_figure(&mut self, ui: &AppWindow, index: usize) -> bool {
        self.end_nudge_run();
        let tab = self.tabs.active_mut();
        match tab.show_figure(index) {
            Ok(false) => return tab.session.as_ref().is_some_and(|s| s.shows_figure(index)),
            Ok(true) => {}
            Err(e) => {
                self.error(format!("Cannot show that Figure: {e}"));
                return false;
            }
        }
        let message = tab
            .session
            .as_ref()
            .map(|s| format!("Figure: {}.", state::figure_label(s.figure())))
            .unwrap_or_default();
        self.show_active(ui);
        self.focus_canvas = true;
        self.info(message);
        true
    }

    /// Add a Figure to the active tab's Project and show it: `make` copies the image into a new
    /// Figure folder and gives the Figure (see [`ProjectFile::new_figure_from_file`]), the
    /// History records the add as one undo step, and the Shared metadata is copied into the
    /// Figure. Returns the Figure's name, or what went wrong.
    fn add_figure(
        &mut self,
        ui: &AppWindow,
        make: impl FnOnce(&mut ProjectFile, &Project) -> Result<Figure, IoError>,
    ) -> Result<String, String> {
        let added = self.try_add_figure(make)?;
        match added.shown {
            Ok(()) => {
                self.show_active(ui);
                self.focus_canvas = true;
                Ok(added.name)
            }
            // The Figure is in the Project (Ctrl+Z takes it back), but its image cannot be read.
            Err(e) => Err(format!(
                "Figure {} was added but cannot be shown: {e}",
                added.name
            )),
        }
    }

    /// [`App::add_figure`] without the window: the Figure is added and the tab shows it.
    fn try_add_figure(
        &mut self,
        make: impl FnOnce(&mut ProjectFile, &Project) -> Result<Figure, IoError>,
    ) -> Result<Added, String> {
        self.end_nudge_run();
        let tab = self.tabs.active_mut();
        let Some(s) = tab.session.as_mut() else {
            return Err("Open an image or a Project first.".into());
        };
        let (file, editor) = s.parts();
        let figure = make(file, editor.history.project()).map_err(|e| e.to_string())?;
        let index = add_figure(&mut editor.history, figure).map_err(|e| format!("Refused: {e}"))?;
        let name = state::figure_label(&s.project().figures[index]);
        let shown = tab
            .show_figure(index)
            .map(|_| ())
            .map_err(|e| e.to_string());
        Ok(Added { name, shown })
    }

    /// Project ▸ Add Figure from image…: each PNG or JPEG becomes a Figure of the Project, the
    /// last one shown. What could not be added is reported once, after all were tried.
    fn add_figures_from_files(&mut self, ui: &AppWindow, paths: &[PathBuf]) {
        let mut added = Vec::new();
        let mut problems = Vec::new();
        for path in paths {
            let result = match classify_dropped(path) {
                Dropped::Image(image) => self.add_figure(ui, |file, project| {
                    file.new_figure_from_file(project, &image)
                }),
                Dropped::Project(_) => Err("a Project folder is not an image".into()),
                Dropped::ProjectFile(_) => Err("a Project file is not an image".into()),
                Dropped::Unsupported(_) => Err("not a PNG or JPEG image".into()),
            };
            match result {
                Ok(name) => added.push(name),
                Err(reason) => problems.push(format!("{} ({reason})", file_name(path))),
            }
        }
        match (added.as_slice(), problems.is_empty()) {
            ([name], true) => self.info(format!("Added Figure {name}. Ctrl+Z undoes it.")),
            _ => {
                if let Some((message, error)) = count_summary(added.len(), "added", &problems) {
                    if error {
                        self.error(message)
                    } else {
                        self.info(message)
                    }
                }
            }
        }
    }

    /// Project ▸ Add Figure from clipboard: the image on the clipboard becomes a Figure named
    /// `pasted-<timestamp>`.
    fn add_figure_from_image(&mut self, ui: &AppWindow, image: &RgbaImage) {
        let name = pasted_name(unix_now());
        match self.add_figure(ui, |file, project| {
            file.new_figure_from_image(project, image, &name)
        }) {
            Ok(name) => self.info(format!("Added Figure {name}. Ctrl+Z undoes it.")),
            Err(reason) => self.error(format!("Could not add the pasted image: {reason}")),
        }
    }

    /// Rename the shown Figure (its metadata `figure`; its folder keeps its name). One undo step.
    fn rename_figure(&mut self, name: &str) {
        let Some(s) = self.session_mut() else {
            return;
        };
        let before = state::figure_label(s.figure());
        if state::rename_is_noop(s.figure(), name) {
            // OK with the name it shows (the prefilled one): no undo step for nothing.
            return;
        }
        let active = s.active_figure;
        match rename_figure(&mut s.history, active, name) {
            Ok(()) => {
                let after = state::figure_label(s.figure());
                if after != before {
                    self.info(format!(
                        "Figure {before} renamed {after}. Ctrl+Z undoes it."
                    ));
                }
            }
            Err(e) => self.error(format!("Refused: {e}")),
        }
        self.refresh_field = Some(MetaField::Figure);
    }

    /// Remove the Figure `slug` of tab `id` (the one the user confirmed; the tab or the Figure
    /// may have changed while the question was open). If it is the one shown, the next one is
    /// shown first (so a Figure that cannot be read refuses the removal rather than leaving the
    /// tab on a Figure that is gone). One undo step; the folder goes at the next Save.
    fn remove_figure(&mut self, ui: &AppWindow, id: u64, slug: &str) {
        match self.try_remove_figure(id, slug) {
            Ok(message) => {
                if self.tabs.is_active_id(id) {
                    self.show_active(ui);
                    self.focus_canvas = true;
                }
                self.info(message);
            }
            Err(message) => self.error(message),
        }
    }

    fn try_remove_figure(&mut self, id: u64, slug: &str) -> Result<String, String> {
        let tab = self
            .tabs
            .by_id_mut(id)
            .ok_or("The tab was closed: nothing removed.")?;
        let s = tab
            .session
            .as_ref()
            .ok_or("The tab holds no Project: nothing removed.")?;
        let figures = &s.project().figures;
        let index = figures
            .iter()
            .position(|f| f.slug == slug)
            .ok_or_else(|| format!("Figure {slug} is already gone: nothing removed."))?;
        let name = state::figure_label(&figures[index]);
        if !state::can_remove_figure(s.project()) {
            return Err(ProjectError::LastFigure.to_string());
        }
        if s.shows_figure(index) {
            let next = if index + 1 < figures.len() {
                index + 1
            } else {
                index - 1
            };
            tab.show_figure(next).map_err(|e| {
                format!("Not removed: the Figure to show instead cannot be read: {e}")
            })?;
        }
        let s = tab.session.as_mut().ok_or("The tab holds no Project.")?;
        remove_figure(&mut s.history, index).map_err(|e| format!("Refused: {e}"))?;
        // Nothing is kept for it; the index of the Figure shown may have moved.
        s.forget_figure(slug);
        if s.resync(None).changed {
            tab.figure_switched();
        }
        Ok(format!(
            "Removed Figure {name}. Ctrl+Z brings it back until the next Save."
        ))
    }

    /// A Shared metadata field was committed (see [`App::fields_owner`] for `owner`). Sets it
    /// (one undo step) and returns the offer to apply the new value to the Figures that still
    /// hold the old one, if there are some.
    fn commit_shared(&mut self, owner: u64, key: &str, text: &str) -> Option<state::SharedOffer> {
        if !self.tabs.is_active_id(owner) {
            return None;
        }
        let field = MetaField::from_key(key).filter(|f| f.is_shared())?;
        let old = self.session()?.project().shared.field_text(field)?;
        if old == text {
            // Nothing typed: the field already shows what the Project has.
            return None;
        }
        self.refresh_shared = Some(field);
        let s = self.session_mut()?;
        if let Err(e) = set_shared_field(&mut s.history, field, text) {
            self.error(format!("Refused: {e}"));
            return None;
        }
        let project = self.session()?.project();
        let offer = state::shared_offer(project, field, &old);
        if project.shared.field_text(field).as_deref() != Some(old.as_str()) {
            self.info(format!(
                "Shared {} set. New Figures start with it. Ctrl+Z undoes it.",
                state::shared_field_label(field)
            ));
        }
        offer
    }

    /// The user agreed to give the Figures of tab `id` that hold `old` the Shared value of `field`.
    fn apply_shared(&mut self, id: u64, field: MetaField, old: &str) {
        let Some(s) = self.tabs.by_id_mut(id).and_then(|tab| tab.session.as_mut()) else {
            self.error("The tab was closed: nothing applied.");
            return;
        };
        match apply_shared_field(&mut s.history, field, old) {
            Ok(n) => self.info(format!(
                "Shared {} applied to {n} Figure(s). Ctrl+Z undoes it.",
                state::shared_field_label(field)
            )),
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    /// The Trace control: Auto-trace the Dataset `dataset` (the active one when the button was
    /// pressed) of tab `id` in its colour, through the same Operation as the agent tool, so the
    /// result is one undo step. The tab is the one the button was pressed on, whatever tab is
    /// shown by now (a dialog may have been open). A refusal goes to the status line. A non-empty
    /// Dataset is replaced only with `replace` (the user confirmed).
    fn auto_trace(
        &mut self,
        id: u64,
        dataset: Option<usize>,
        kind: TraceKind,
        n: usize,
        (sampling, follow_hidden): (digiplot_core::LineSampling, bool),
        replace: bool,
    ) {
        let Some(d) = dataset else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let Some(tab) = self.tabs.by_id_mut(id) else {
            self.error("The tab was closed: nothing traced.");
            return;
        };
        let Some(s) = tab.session.as_mut() else {
            return;
        };
        let op = Operation::AutoTrace {
            dataset: DatasetRef::Index(d),
            kind,
            n: Some(n),
            metric: None,
            tolerance: None,
            replace,
            sampling,
            follow_hidden: Some(follow_hidden),
        };
        let (_, editor) = s.parts();
        match apply_with_image(
            &mut editor.history,
            editor.active_figure,
            op,
            Some(&editor.image),
        ) {
            Ok(outcome) => {
                tab.selection.point = None;
                tab.selection.normalise(s.figure());
                self.info(format!("{}. Ctrl+Z undoes it.", outcome.message));
            }
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    fn add_dataset(&mut self, name: &str) {
        let colours = self.image_colours();
        let trace = self.settings.new_dataset_trace();
        if let Some(i) =
            self.edit(|p| state::add_dataset_with_trace_defaults(p, name, &colours, trace))
        {
            self.tab_mut().selection.select_dataset(i);
            self.clear_dataset_name = true;
            self.apply_trace_defaults = true;
            let name = self.figure().map(|p| p.datasets[i].name.clone());
            self.info(format!(
                "Added Dataset `{}`; it is the active one.",
                name.unwrap_or_default()
            ));
        }
    }

    /// Set the colour of the active Dataset through the History (one undo step).
    fn set_colour(&mut self, colour: [u8; 3]) {
        let Some(d) = self.tab().selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let name = self
            .figure()
            .and_then(|p| p.datasets.get(d))
            .map(|d| d.name.clone());
        if self.edit(|p| p.set_dataset_colour(d, colour)).is_some() {
            self.info(format!(
                "Colour of `{}` set to {}.",
                name.unwrap_or_default(),
                state::format_hex(colour)
            ));
        }
    }

    fn colour_preset(&mut self, index: usize) {
        if let Some(c) = state::PRESET_COLOURS.get(index) {
            self.set_colour(*c);
        }
    }

    fn colour_image(&mut self, index: usize) {
        if let Some(c) = self.image_colours().get(index) {
            self.set_colour(*c);
        }
    }

    /// The typed `#rrggbb`: refused text leaves the colour as it is and the field shows it again.
    fn commit_colour_hex(&mut self, text: &str) {
        let Some(d) = self.tab().selection.active else {
            return;
        };
        self.refresh_hex = true;
        match state::parse_hex(text) {
            Ok(c) if self.figure().is_some_and(|p| p.colour_of(d) == c) => {}
            Ok(c) => self.set_colour(c),
            Err(message) => self.error(message),
        }
    }

    /// Arm the one-shot eyedropper (a second press disarms it).
    fn arm_eyedropper(&mut self) {
        if self.tab().eyedropper {
            self.tab_mut().eyedropper = false;
            self.info("Eyedropper cancelled.");
        } else if self.session().is_some() && self.tab().selection.active.is_none() {
            self.error("No active Dataset: add or select one first.");
        } else if self.session().is_some() {
            self.tab_mut().eyedropper = true;
            self.info(EYEDROPPER_HINT);
        }
    }

    /// The armed eyedropper's click, at screen position `at`: read that pixel of the source image.
    fn sample_colour(&mut self, at: (f64, f64)) {
        let Some(s) = self.session() else {
            return;
        };
        let pixel = s
            .view
            .shows(at.0, at.1)
            .then(|| state::pixel_at(&s.image, s.view.screen_to_image(at.0, at.1)))
            .flatten();
        match pixel {
            Some(colour) => {
                self.tab_mut().eyedropper = false;
                self.set_colour(colour);
            }
            None => self.error("Click on the image to read a colour. Esc cancels the eyedropper."),
        }
    }

    fn rename_dataset(&mut self, name: &str) {
        let Some(d) = self.tab().selection.active else {
            return;
        };
        let old = self.figure().map(|p| p.datasets[d].name.clone());
        if self.edit(|p| p.rename_dataset(d, name)).is_some() {
            self.clear_dataset_name = true;
            let new = self.figure().map(|p| p.datasets[d].name.clone());
            self.info(format!(
                "Renamed `{}` to `{}`.",
                old.unwrap_or_default(),
                new.unwrap_or_default()
            ));
        }
    }

    fn delete_dataset(&mut self) {
        let Some(d) = self.tab().selection.active else {
            return;
        };
        if let Some(removed) = self.edit(|p| p.remove_dataset(d)) {
            self.tab_mut().selection.point = None;
            self.info(format!(
                "Deleted Dataset `{}` ({} Points). Ctrl+Z brings it back.",
                removed.name,
                removed.points.len()
            ));
        }
    }

    fn select_point(&mut self, point: usize) {
        self.end_nudge_run();
        if let Some(d) = self.tab().selection.active
            && self
                .figure()
                .is_some_and(|p| point < p.datasets[d].points.len())
        {
            self.tab_mut().selection.select_point(d, point);
        }
    }

    /// A metadata field was committed. `owner` is the tab the field showed when it was typed
    /// (see [`App::fields_owner`]): a commit for a tab that is not the active one is dropped.
    fn commit_metadata(&mut self, owner: u64, key: &str, text: &str) {
        if !self.tabs.is_active_id(owner) {
            return;
        }
        let Some(field) = MetaField::from_key(key) else {
            return;
        };
        let Some(before) = self.figure().map(|p| p.metadata.clone()) else {
            return;
        };
        if state::field_text(&before, field) == text {
            // Nothing typed: the field already shows what the Project has.
            return;
        }
        self.refresh_field = Some(field);
        if self
            .edit(|p| state::set_field(&mut p.metadata, field, text))
            .is_some()
            && self.figure().is_some_and(|p| p.metadata != before)
        {
            let shown = self
                .figure()
                .map(|p| state::field_text(&p.metadata, field))
                .unwrap_or_default();
            if shown.is_empty() || shown == state::UNSET {
                self.info(format!("Metadata `{key}` unset."));
            } else {
                self.info(format!("Metadata `{key}`: {shown}."));
            }
        }
    }

    fn export_json(&mut self) {
        let Some(s) = self.session() else {
            return;
        };
        match save_export(s.figure(), &s.figure_folder()) {
            Ok(path) => self.info(format!("Exported {}.", path.display())),
            Err(e) => self.error(e.to_string()),
        }
    }

    /// Export the Figure as CSV, in the layout chosen in the Export panel, next to its JSON.
    fn export_csv(&mut self) {
        let Some(s) = self.session() else {
            return;
        };
        let figure = s.figure();
        let path = s
            .figure_folder()
            .join(format!("{}.csv", export_name(figure)));
        let result = export_csv(figure, self.settings.csv_layout.layout())
            .map_err(|e| e.to_string())
            .and_then(|text| {
                std::fs::write(&path, text).map_err(|e| format!("Could not write the CSV: {e}"))
            });
        match result {
            Ok(()) => self.info(format!("CSV written to {}.", path.display())),
            Err(e) => self.error(e),
        }
    }

    /// Export all: every calibrated Figure with Points into `out`, in the chosen CSV layout.
    fn export_all(&mut self, out: &Path) {
        let Some(s) = self.session() else {
            return;
        };
        match export_all(
            s.project(),
            s.folder(),
            out,
            self.settings.csv_layout.layout(),
        ) {
            Ok(report) => {
                let message = state::export_all_message(&report, out);
                if report.written.is_empty() {
                    self.error(message);
                } else {
                    self.tab_mut().export_folder = Some(out.to_path_buf());
                    self.info(message);
                }
            }
            Err(e) => self.error(format!("Could not export all: {e}")),
        }
    }

    /// Export panel > Export to...: fill the dialog (the tab's Export folder, else the Figure's
    /// folder; the Figure's export name; all formats) and show it.
    fn open_export_to(&mut self, ui: &AppWindow) {
        let Some(s) = self.session() else {
            return;
        };
        let folder = state::export_to_default_folder(
            self.tab().export_folder.as_deref(),
            &s.figure_folder(),
        );
        let name = state::export_to_default_name(s.figure());
        ui.set_export_to_json(true);
        ui.set_export_to_csv(true);
        ui.set_export_to_overlay(true);
        ui.set_export_to_folder(folder.display().to_string().into());
        ui.set_export_to_name(name.into());
        ui.set_export_to_error("".into());
        ui.set_export_to_clashes("".into());
        ui.set_export_to_confirm(false);
        ui.invoke_show_export_to_dialog();
    }

    /// The Export to... dialog's Export (`overwrite` false) or Overwrite (true). The input is
    /// checked and the clash list made first ([`plan_export_to`]): a refusal is shown in the
    /// dialog; files that would be replaced make the dialog ask first and nothing is written until
    /// it is answered with `overwrite`. After the write the folder becomes the tab's Export folder.
    fn export_to(
        &mut self,
        ui: &AppWindow,
        folder: &str,
        name: &str,
        formats: ExportFormats,
        overwrite: bool,
    ) {
        let refuse = |ui: &AppWindow, message: String| {
            ui.set_export_to_confirm(false);
            ui.set_export_to_clashes("".into());
            ui.set_export_to_error(message.into());
        };
        let Some(s) = self.session() else {
            refuse(ui, "There is no Figure to export.".to_string());
            return;
        };
        let folder = folder.trim();
        if folder.is_empty() {
            refuse(ui, "Choose a destination folder.".to_string());
            return;
        }
        let dest = PathBuf::from(folder);
        let plan = match plan_export_to(&dest, name, formats) {
            Ok(plan) => plan,
            Err(e) => {
                refuse(ui, e.to_string());
                return;
            }
        };
        if !plan.clashes.is_empty() && !overwrite {
            ui.set_export_to_error("".into());
            ui.set_export_to_clashes(state::export_to_clash_text(&plan.clashes).into());
            ui.set_export_to_confirm(true);
            return;
        }
        let layout = self.settings.csv_layout.layout();
        match export_to(s.figure(), &s.figure_folder(), &dest, name, formats, layout) {
            Ok(done) => {
                let message = state::export_to_message(&done, &dest);
                self.tab_mut().export_folder = Some(dest);
                self.info(message);
                ui.set_export_to_error("".into());
                ui.set_export_to_clashes("".into());
                ui.set_export_to_confirm(false);
                ui.invoke_hide_export_to_dialog();
            }
            Err(e) => refuse(ui, e.to_string()),
        }
    }

    /// Export panel > Open Figure folder.
    fn open_figure_folder(&mut self) {
        let Some(s) = self.session() else {
            return;
        };
        let folder = s.figure_folder();
        self.open_folder(&folder);
    }

    /// Export panel > Open export folder: where Export all... last wrote in this tab.
    fn open_export_folder(&mut self) {
        let Some(folder) = self.tab().export_folder.clone() else {
            return;
        };
        self.open_folder(&folder);
    }

    fn open_folder(&mut self, folder: &Path) {
        if let Err(e) = state::open_folder(folder) {
            self.error(e);
        }
    }

    fn export_overlay(&mut self) {
        let Some(s) = self.session() else {
            return;
        };
        match save_overlay(s.figure(), &s.figure_folder()) {
            Ok(path) => self.info(format!("Overlay written to {}.", path.display())),
            Err(e) => self.error(format!("Could not write the Overlay: {e}")),
        }
    }

    fn escape(&mut self, ui: &AppWindow) {
        if self.tab().eyedropper {
            self.tab_mut().eyedropper = false;
            self.tab_mut().drag = Drag::None;
            self.info("Eyedropper cancelled.");
            return;
        }
        if self.tab().drag != Drag::None {
            self.tab_mut().drag = Drag::None;
            return;
        }
        self.end_nudge_run();
        match self.tab().mode {
            state::Mode::Crop => self.set_mode(ui, state::Mode::Navigate),
            state::Mode::Calibrate if self.tab().calibrate.run => self.escape_run(),
            _ if self.tab().selection.point.is_some() => self.tab_mut().selection.point = None,
            state::Mode::Navigate if self.tab().calibrate.slot.is_some() => {
                self.tab_mut().calibrate.slot = None
            }
            _ => {}
        }
    }

    /// Esc during a Calibration run: take back the last pending cross; with none left, end a
    /// run over an existing Calibration (the first one has nothing to go back to).
    fn escape_run(&mut self) {
        if let Some(slot) = self.tab_mut().calibrate.step_back() {
            let shared = self.tab().calibrate.shared;
            self.info(format!(
                "{} taken back: click the image to place it again.",
                run_slot_name(slot, shared)
            ));
            return;
        }
        let Some(cal) = self.figure().map(|p| p.calibration.clone()) else {
            return;
        };
        if state::point_count(&cal) > 0 {
            self.tab_mut().calibrate.cancel_run(&cal);
            self.force_cal_values = true;
            self.info("Recalibrate cancelled: the Calibration is as it was.");
        }
    }

    /// `start` in image pixels, `end` on the screen.
    fn finish_crop(&mut self, ui: &AppWindow, start: (f64, f64), end: (f64, f64)) {
        let Some(s) = self.session() else {
            return;
        };
        let start = s.view.image_to_screen(start.0, start.1);
        let Some(r) = s.view.drag_rect(start, end) else {
            self.error("Crop region too small: drag a larger rectangle over the image.");
            return;
        };
        let crop = match CropRegion::new(r.x, r.y, r.width, r.height) {
            Ok(c) => c,
            Err(e) => {
                self.error(format!("Refused: {e}"));
                return;
            }
        };
        if self.edit(|p| p.set_crop(Some(crop))).is_some() {
            self.tab_mut().mode = state::Mode::Navigate;
            self.frame(ui);
            self.info(format!("Crop region set: {}.", crop_text(Some(crop))));
        }
    }

    fn clear_crop(&mut self, ui: &AppWindow) {
        let has_crop = self.figure().is_some_and(|p| p.crop.is_some());
        if has_crop && self.edit(|p| p.set_crop(None)).is_some() {
            self.frame(ui);
            self.info("Crop region cleared.");
        }
    }

    /// Save `project.json` of tab `id` (the one the user saved, whatever tab is shown by now)
    /// through the two-writer guard; `overwrite` writes over a file changed on disk, which only
    /// the user may agree to ([`Ctx::save`] asks).
    fn save(&mut self, id: u64, overwrite: bool) {
        let Some(s) = self.tabs.by_id_mut(id).and_then(|tab| tab.session.as_mut()) else {
            self.error("The tab was closed: nothing saved.");
            return;
        };
        let folder = s.folder().display().to_string();
        let project = s.project().clone();
        let result = if overwrite {
            s.file.save_overwriting(&project)
        } else {
            s.file.save_checked(&project)
        };
        match result {
            Ok(()) => {
                // The Save deleted the folders of removed Figures: no undo brings one back.
                s.saved_as(project);
                self.info(format!("Saved {folder}."));
            }
            Err(IoError::ChangedOnDisk(_)) => self.error(format!(
                "Not saved: the Project files in {folder} changed on disk just now. Save again to choose whether to overwrite them."
            )),
            Err(e) => self.error(format!("Could not save {folder}: {e}")),
        }
    }

    /// Write the Drafts that changed since they were last written (ADR 0009): after every step of
    /// a History, whoever made it. A Draft whose files another writer changed is not overwritten:
    /// that is reported, once, and tried again after its next change.
    fn autosave_drafts(&mut self) {
        let mut failure = None;
        for id in self.tabs.drafts_to_write() {
            let Some(s) = self.tabs.by_id_mut(id).and_then(|t| t.session.as_mut()) else {
                continue;
            };
            if let Err(e) = s.autosave() {
                failure = Some(format!(
                    "The Draft {} was not written: {e}",
                    s.folder().display()
                ));
            }
        }
        if let Some(message) = failure {
            self.error(message);
        }
    }

    /// The first Save of the Draft in tab `id`, as the Project `name` in the folder `target`: the
    /// folder moves there (see [`Session::save_draft_as`]), then the tab, the file guard and the
    /// Recent Projects follow. `overwrite`: over files changed on disk, which the user agreed to.
    /// True only if the Project is saved in its new folder: a Draft that moved but was not
    /// written there (the files changed on disk, say) is reported and stays unsaved.
    fn save_draft(&mut self, id: u64, target: PathBuf, name: &str, overwrite: bool) -> bool {
        if self.tabs.is_draft(&target) {
            self.error(format!(
                "Not saved: {} is where the Drafts are kept. Choose another folder.",
                target.display()
            ));
            return false;
        }
        let Some(s) = self.tabs.by_id_mut(id).and_then(|tab| tab.session.as_mut()) else {
            self.error("The tab was closed: nothing saved.");
            return false;
        };
        let from = s.folder().to_path_buf();
        let outcome = s.save_draft_as(&target, name, overwrite);
        let left = match &outcome {
            Ok(done) => match &done.moved {
                digiplot_core::Moved::Copied {
                    left_behind: Some(e),
                } => format!(
                    " The Draft folder {} could not be deleted completely: {e}.",
                    from.display()
                ),
                _ => String::new(),
            },
            Err(_) => String::new(),
        };
        match outcome {
            Err(e) => {
                self.error(format!(
                    "Not saved: the Draft could not be moved to {}: {e}. It stays a Draft.",
                    target.display()
                ));
                false
            }
            Ok(done) => {
                self.settings.remove_recent(&from);
                self.remember_folder(&target);
                let saved = done.saved.is_ok();
                match done.saved {
                    Ok(()) => self.info(format!("Saved as {}.{left}", target.display())),
                    // Moved, but not written there: the Project is at its new place, unsaved.
                    Err(IoError::ChangedOnDisk(_)) => self.error(format!(
                        "Moved to {}, not saved: the Project files changed on disk just now. Save again to choose whether to overwrite them.{left}",
                        target.display()
                    )),
                    Err(e) => self.error(format!(
                        "Moved to {}, but could not save it: {e}{left}",
                        target.display()
                    )),
                }
                saved
            }
        }
    }

    /// Delete the Draft of tab `id` and close the tab; true if it is gone.
    fn discard_draft(&mut self, ui: &AppWindow, id: u64) -> bool {
        let Some(folder) = self.remove_draft(id) else {
            return false;
        };
        self.close_tab(ui, id);
        self.info(format!("Discarded the Draft {}.", folder.display()));
        true
    }

    /// Delete the folder of the Draft in tab `id`, and drop it from the Recent Projects: the
    /// folder, once it is gone. Only a real folder (not a link) that, once every `..` and link is
    /// resolved, is inside the drafts directory is ever deleted.
    fn remove_draft(&mut self, id: u64) -> Option<PathBuf> {
        let folder = self
            .tabs
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.folder().map(Path::to_path_buf))?;
        let drafts = self.drafts_dir().filter(|_| self.tabs.is_draft(&folder));
        let Some(drafts) = drafts else {
            self.error(format!("{} is not a Draft: not deleted.", folder.display()));
            return None;
        };
        // A folder that is not there is as good as deleted.
        let there = std::fs::symlink_metadata(&folder).is_ok();
        if there && !is_real_draft_folder(&folder, &drafts) {
            self.error(format!(
                "{} is not a folder in the drafts directory ({}): not deleted.",
                folder.display(),
                drafts.display()
            ));
            return None;
        }
        if there && let Err(e) = std::fs::remove_dir_all(&folder) {
            self.error(format!(
                "Could not delete the Draft {}: {e}",
                folder.display()
            ));
            return None;
        }
        self.settings.remove_recent(&folder);
        self.save_settings();
        Some(folder)
    }

    /// Write the changes of the Draft in tab `id` that are not on disk yet (an autosave that was
    /// refused leaves some): what must hold before its tab is closed or left behind. `Err`: why
    /// they could not be written, for the user.
    fn write_draft(&mut self, id: u64) -> Result<(), String> {
        let Some(s) = self.tabs.by_id_mut(id).and_then(|t| t.session.as_mut()) else {
            return Ok(());
        };
        if !s.is_dirty() {
            return Ok(());
        }
        s.autosave().map_err(|e| {
            format!(
                "The latest changes of {} are not written: {e}",
                s.folder().display()
            )
        })
    }

    /// The active tab changed (a Project opened into it, another tab shown, a tab closed or
    /// added): push its image, drop what the window cached about the tab before, and fit its
    /// view to the canvas (a view the user zoomed or panned is kept as it was).
    fn show_active(&mut self, ui: &AppWindow) {
        match self.session() {
            Some(s) => {
                let (w, h) = s.image.dimensions();
                let pixels =
                    SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(s.image.as_raw(), w, h);
                ui.set_source(Image::from_rgba8(pixels));
            }
            None => ui.set_source(Image::default()),
        }
        self.cursor = None;
        self.pointer = None;
        self.force_cal_values = true;
        self.clear_dataset_name = true;
        self.shown_fields = None;
        self.shown_trace = None;
        self.shown_hex = None;
        // The previous tab's Trace zone picture goes; `push` draws the shown tab's, if any.
        self.shown_zones = None;
        ui.set_zone_visible(false);
        self.sync_view(ui);
    }

    /// Give the active tab's view the canvas size as it is now, and frame it again if the user
    /// has not zoomed or panned it since. A tab may have been in the background while the
    /// canvas was resized, or never shown at all.
    fn sync_view(&mut self, ui: &AppWindow) {
        self.refresh_colours();
        let tab = self.tabs.active_mut();
        let mode = tab.mode;
        if let Some(s) = tab.session.as_mut() {
            let crop = match mode {
                state::Mode::Crop => None,
                _ => s.figure().crop.map(Rect::from),
            };
            s.view.set_crop(crop);
            s.view.set_viewport(
                f64::from(ui.get_canvas_width()),
                f64::from(ui.get_canvas_height()),
            );
            if s.auto_fit {
                s.view.fit();
            }
        }
    }

    /// `+`, the New tab command: an empty tab with the Start page, made active.
    fn new_tab(&mut self, ui: &AppWindow) {
        self.tabs.new_tab();
        self.show_active(ui);
        self.focus_canvas = true;
        self.info("New tab: open an image or a Project, or pick a Recent Project.");
    }

    /// Show tab `index`.
    fn select_tab(&mut self, ui: &AppWindow, index: usize) {
        if self.tabs.activate(index) {
            self.show_active(ui);
            self.focus_canvas = true;
            let tab = self.tab();
            let message = match tab.folder() {
                Some(folder) => format!("{} ({})", tab.title(), folder.display()),
                None => "New tab.".into(),
            };
            self.info(message);
        }
    }

    /// Close the tab with `id` (the user agreed to discard its unsaved changes, if it had any).
    fn close_tab(&mut self, ui: &AppWindow, id: u64) {
        let Some(index) = self.tabs.index_of(id) else {
            return;
        };
        let was_active = index == self.tabs.active_index();
        let Some(closed) = self.tabs.close(index) else {
            return;
        };
        if was_active {
            self.show_active(ui);
            self.focus_canvas = true;
        }
        self.info(format!("Closed {}.", closed.title()));
    }

    /// Put a Project just opened or created by the user in a tab (see [`Tabs::open`]) and show
    /// it. `message` says what happened to it ("Opened …").
    fn place_session(&mut self, ui: &AppWindow, session: Session, message: String) {
        let folder = session.folder().to_path_buf();
        let name = session.project().name.clone();
        match self.tabs.open(session) {
            Opened::Switched(_) => {
                self.show_active(ui);
                self.focus_canvas = true;
                self.info(format!("{name} is already open: its tab is shown."));
            }
            Opened::Filled(_) | Opened::Added(_) => {
                self.show_active(ui);
                self.focus_canvas = true;
                self.info(message);
                self.remember_folder(&folder);
            }
        }
    }

    /// The user opened a Project that is open in tab `id`, has no unsaved changes, and whose
    /// `project.json` changed on disk since: show that tab with the Project read again (its undo
    /// history is dropped, as for an agent's open_project). `session` is the Project as it is on
    /// disk now.
    fn reload_tab(&mut self, ui: &AppWindow, id: u64, session: Session) {
        let folder = session.folder().to_path_buf();
        let Some(index) = self.tabs.index_of(id) else {
            let message = format!("Opened {}.", folder.display());
            self.place_session(ui, session, message);
            return;
        };
        if self.tabs.get(index).is_some_and(Tab::is_dirty) {
            // Edited since it was checked: keep the edits.
            self.show_open_tab(ui, index);
            return;
        }
        self.tabs.reopen(index, session);
        self.show_active(ui);
        self.focus_canvas = true;
        let name = self.tab().title();
        self.info(format!(
            "{name} reloaded: its files had changed on disk (the undo history of this tab is dropped)."
        ));
        self.remember_folder(&folder);
    }

    /// The Project of an open tab was asked for again: show its tab.
    fn show_open_tab(&mut self, ui: &AppWindow, index: usize) {
        self.tabs.activate(index);
        self.show_active(ui);
        self.focus_canvas = true;
        let name = self.tab().title();
        self.info(format!("{name} is already open: its tab is shown."));
    }

    /// Keep the Settings' list of open tabs and the active one in step with the window, so the
    /// next start reopens them. Not before the saved ones were read at start.
    fn persist_tabs(&mut self) {
        if !self.tabs_restored {
            return;
        }
        let (folders, active) = self.tabs.saved_state();
        if self.settings.set_open_tabs(folders, active) {
            self.save_settings();
        }
    }

    /// Follow what an agent's request did (see [`control::dispatch`]), as after the user's own
    /// edit, undo or Open.
    fn after_agent(&mut self, ui: &AppWindow, change: control::Change, status: Option<String>) {
        match change {
            control::Change::None => {}
            // A Figure the tab does not show was changed (or added): `refresh` shows the new
            // counts and the unsaved mark; the view, selection and Calibration run of the Figure
            // shown are as the user left them.
            control::Change::OtherFigure { .. } => {}
            control::Change::Switched => {
                self.show_active(ui);
                self.focus_canvas = true;
            }
            control::Change::FigureSwitched { tab: id } => {
                if let Some(tab) = self.tabs.by_id_mut(id) {
                    tab.figure_switched();
                }
                if self.tabs.is_active_id(id) {
                    self.force_cal_values = true;
                    self.show_active(ui);
                    self.focus_canvas = true;
                }
            }
            control::Change::Loaded => {
                self.show_active(ui);
                self.focus_canvas = true;
                if let Some(folder) = self.tab().folder().map(Path::to_path_buf) {
                    self.remember_folder(&folder);
                }
            }
            control::Change::Edited {
                tab: id,
                crop,
                calibration,
            } => {
                // The edited tab may be a background one: its own state is kept right now, and
                // what only the shown tab needs (the Calibration fields, the framing) waits for
                // the user to show it: `show_active` pushes the fields, and frames the view if
                // `auto_fit` is set, which a changed Crop region of a background tab sets.
                let shown = self.tabs.is_active_id(id);
                if let Some(tab) = self.tabs.by_id_mut(id) {
                    // A drag in progress holds indexes the agent may just have changed: drop it.
                    tab.drag = Drag::None;
                    // Indexes may now name other Points: drop the selected one.
                    tab.selection.point = None;
                    tab.marker_selection.clear();
                    if let Some(s) = &tab.session {
                        tab.selection.normalise(s.figure());
                        if calibration {
                            let cal = &s.figure().calibration;
                            tab.calibrate.typed = None;
                            if tab.mode == state::Mode::Calibrate {
                                tab.calibrate.after_history(cal);
                            } else if tab
                                .calibrate
                                .slot
                                .is_some_and(|slot| cal.point(slot).is_none())
                            {
                                tab.calibrate.slot = None;
                            }
                        }
                    }
                }
                if shown {
                    if calibration {
                        self.force_cal_values = true;
                    }
                    if crop {
                        self.frame(ui);
                    }
                } else if crop {
                    self.tabs.frame_when_shown(id);
                }
            }
        }
        if let Some(status) = status {
            self.info(status);
        }
    }
}

const EYEDROPPER_HINT: &str =
    "Eyedropper: click a pixel of the image to use its colour for the active Dataset. Esc cancels.";

/// The hint under the canvas: the eyedropper's while it is armed, else the mode's.
fn hint(app: &App) -> &'static str {
    if app.tab().eyedropper {
        EYEDROPPER_HINT
    } else {
        mode_hint(app.tab().mode)
    }
}

/// The Slint `snap-point-kind` of a Point snap: 1 a Marker symbol centre, 2 a curve, 3 a vertical
/// Grid line, 4 a horizontal one, 5 a crossing, else 0.
fn point_snap_kind(kind: PointSnapKind) -> i32 {
    match kind {
        PointSnapKind::None => 0,
        PointSnapKind::MarkerSymbol => 1,
        PointSnapKind::Curve => 2,
        PointSnapKind::Vertical => 3,
        PointSnapKind::Horizontal => 4,
        PointSnapKind::Crossing => 5,
    }
}

fn mode_hint(mode: state::Mode) -> &'static str {
    match mode {
        state::Mode::Navigate => {
            "Navigate: left drag pans; a click selects a Point or a Calibration cross (and never adds one), a click on empty canvas deselects. In every mode the wheel zooms, and a middle or right drag, or Space + drag, pans."
        }
        state::Mode::Crop => "Crop: drag a rectangle over the region to keep. Esc leaves.",
        state::Mode::Calibrate => state::CALIBRATE_HINT,
        state::Mode::Pick => state::PICK_HINT,
        state::Mode::Marker => state::MARKER_HINT,
        state::Mode::Zone => {
            "Zone: drag to paint the active Dataset's Trace zone with the brush (green include, red exclude, Eraser removes either). Trace then searches only the included pixels, never the excluded ones."
        }
    }
}

fn ui_mode(mode: state::Mode) -> Mode {
    match mode {
        state::Mode::Navigate => Mode::Navigate,
        state::Mode::Crop => Mode::Crop,
        state::Mode::Calibrate => Mode::Calibrate,
        state::Mode::Pick => Mode::Pick,
        state::Mode::Zone => Mode::Zone,
        state::Mode::Marker => Mode::Marker,
    }
}

fn state_mode(mode: Mode) -> state::Mode {
    match mode {
        Mode::Navigate => state::Mode::Navigate,
        Mode::Crop => state::Mode::Crop,
        Mode::Calibrate => state::Mode::Calibrate,
        Mode::Pick => state::Mode::Pick,
        Mode::Zone => state::Mode::Zone,
        Mode::Marker => state::Mode::Marker,
    }
}

/// Fit the view to the canvas, and keep it fitted on resize until the user zooms or pans.
fn fit(ui: &AppWindow, s: &mut Session) {
    s.view.set_viewport(
        f64::from(ui.get_canvas_width()),
        f64::from(ui.get_canvas_height()),
    );
    s.view.fit();
    s.auto_fit = true;
}

fn crop_text(crop: Option<CropRegion>) -> String {
    match crop {
        Some(c) => format!(
            "x {:.0}, y {:.0}, {:.0} × {:.0} px",
            c.x, c.y, c.width, c.height
        ),
        None => "none".into(),
    }
}

fn image_rect(r: Rect) -> ImageRect {
    ImageRect {
        x: r.x as f32,
        y: r.y as f32,
        width: r.width as f32,
        height: r.height as f32,
    }
}

fn rgb_color([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb_u8(r, g, b)
}

fn colour(p: &Figure, index: usize) -> Color {
    rgb_color(p.colour_of(index))
}

/// What the Point snap shows in Pick mode (see [`App::point_snap_now`]).
struct PointSnapNow {
    /// The Point being dragged and where it is shown: snapped, if the release would snap.
    moving: Option<((usize, usize), (f64, f64))>,
    /// The preview marker: where the drag or the next click lands, when it snaps.
    preview: Option<digiplot_core::PointSnap>,
}

/// The Points to draw: every Dataset in its colour, the active one last (on top), the Point
/// being dragged where `moving` shows it (see [`PointSnapNow`]).
fn markers(
    p: &Figure,
    sel: &Selection,
    moving: Option<((usize, usize), (f64, f64))>,
) -> Vec<PointMarker> {
    let n = p.datasets.len();
    let order = (0..n)
        .filter(|d| Some(*d) != sel.active)
        .chain(sel.active.filter(|a| *a < n));
    let mut out = Vec::new();
    for d in order {
        let color = colour(p, d);
        for (i, pt) in p.datasets[d].points.iter().enumerate() {
            let (x, y) = match moving {
                Some((hit, at)) if hit == (d, i) => at,
                _ => (pt.px, pt.py),
            };
            out.push(PointMarker {
                x: x as f32,
                y: y as f32,
                color,
                selected: sel.point == Some((d, i)),
                active: sel.active == Some(d),
            });
        }
    }
    out
}

/// The Calibration crosses to draw: each set point tagged with its value (the old ones stay
/// during a run, until Apply), the one being dragged where it is dragged, and the run's pending
/// crosses, still waiting for their values.
fn crosses(p: &Figure, calibrate: &Calibrate, mode: state::Mode, drag: &Drag) -> Vec<CalCross> {
    let cal = &p.calibration;
    let moving = drag.moving_cross();
    let mut out = Vec::new();
    for slot in SLOTS {
        // With Shared origin on and X1 set, X1 and Y1 are drawn as one cross, tagged X1/Y1.
        if state::shared_cross(cal) && slot == CalibrationSlot::Y1 {
            continue;
        }
        if let Some(pt) = cal.point(slot) {
            let (x, y) = match moving {
                Some((s, at)) if s == slot => at,
                _ => (pt.px, pt.py),
            };
            let tag = match (state::shared_cross(cal), slot, cal.y1) {
                (true, CalibrationSlot::X1, Some(y1)) => format!(
                    "X1/Y1 = {} / {}",
                    format_value(pt.value),
                    format_value(y1.value)
                ),
                _ => format!("{} = {}", slot_name(slot), format_value(pt.value)),
            };
            out.push(CalCross {
                x: x as f32,
                y: y as f32,
                tag: tag.into(),
                pending: false,
                x_axis: matches!(slot, CalibrationSlot::X1 | CalibrationSlot::X2),
            });
        }
    }
    if mode == state::Mode::Calibrate && calibrate.run {
        let slots = state::run_slots(calibrate.shared);
        for (slot, (x, y)) in slots.iter().copied().zip(calibrate.pending.iter().copied()) {
            out.push(CalCross {
                x: x as f32,
                y: y as f32,
                tag: format!("{} ?", run_slot_name(slot, calibrate.shared)).into(),
                pending: true,
                x_axis: matches!(slot, CalibrationSlot::X1 | CalibrationSlot::X2),
            });
        }
    }
    out
}

fn calibration_prompt(app: &App, p: &Figure) -> String {
    let cal = &app.tab().calibrate;
    if app.tab().mode == state::Mode::Calibrate && cal.run {
        return match cal.next_slot() {
            Some(slot) => format!(
                "Click the image to place {} ({} of {} placed). Esc takes the last one back. {}",
                run_slot_name(slot, cal.shared),
                cal.pending.len(),
                state::run_slots(cal.shared).len(),
                state::CALIBRATE_PANEL_HINT
            ),
            None => "All placed. Type the four values (Enter or Tab moves on), then Apply. Esc takes the last one back."
                .into(),
        };
    }
    match state::point_count(&p.calibration) {
        0 if p.calibration.shared_origin => {
            "Choose Calibrate, then click X1/Y1, X2 and Y2 on the image.".into()
        }
        0 => "Choose Calibrate, then click X1, X2, Y1 and Y2 on the image.".into(),
        4 => {
            format!(
                "Drag a cross to move it, or edit a value and Apply. Recalibrate places the points again. {}",
                state::CALIBRATE_PANEL_HINT
            )
        }
        _ => "Calibration incomplete: click Recalibrate to place all four points.".into(),
    }
}

fn set_meta_text(ui: &AppWindow, field: MetaField, text: SharedString) {
    match field {
        MetaField::Paper => ui.set_meta_paper(text),
        MetaField::Page => ui.set_meta_page(text),
        MetaField::Figure => ui.set_meta_figure(text),
        MetaField::XUnit => ui.set_meta_x_unit(text),
        MetaField::YUnit => ui.set_meta_y_unit(text),
        MetaField::Note => ui.set_meta_note(text),
        MetaField::SnapX => ui.set_meta_snap_x(text),
        MetaField::Source | MetaField::RecordType | MetaField::XCondition => {}
    }
}

/// Set the metadata fields from the Project: text fields only where their text changed (or the
/// user just edited them), combo boxes always.
fn push_metadata(ui: &AppWindow, app: &mut App, p: Option<&Figure>) {
    app.fields_owner.set(app.tab().id);
    let meta = p.map(|p| p.metadata.clone()).unwrap_or_default();
    let texts: Vec<String> = MetaField::TEXT
        .iter()
        .map(|f| state::field_text(&meta, *f))
        .collect();
    for (i, f) in MetaField::TEXT.iter().enumerate() {
        let shown = app.shown_fields.as_ref().map(|s| &s[i]);
        if shown != Some(&texts[i]) || app.refresh_field == Some(*f) {
            set_meta_text(ui, *f, texts[i].as_str().into());
        }
    }
    app.shown_fields = Some(texts);
    app.refresh_field = None;
    ui.set_meta_source(state::choice_index(&meta, MetaField::Source));
    ui.set_meta_type(state::choice_index(&meta, MetaField::RecordType));
    ui.set_meta_x(state::choice_index(&meta, MetaField::XCondition));
}

/// The Shared metadata fields of the Project panel that are text fields (the others are combo
/// boxes).
const SHARED_TEXT: [MetaField; 3] = [MetaField::Paper, MetaField::XUnit, MetaField::YUnit];

fn set_shared_text(ui: &AppWindow, field: MetaField, text: SharedString) {
    match field {
        MetaField::Paper => ui.set_shared_paper(text),
        MetaField::XUnit => ui.set_shared_x_unit(text),
        MetaField::YUnit => ui.set_shared_y_unit(text),
        _ => {}
    }
}

/// Set the Shared metadata fields of the Project panel from the Project, as [`push_metadata`]
/// does for a Figure's own: text fields only where their text changed (or the user just edited
/// them), combo boxes always.
fn push_shared(ui: &AppWindow, app: &mut App, meta: &Metadata) {
    let texts: Vec<String> = SHARED_TEXT
        .iter()
        .map(|f| state::field_text(meta, *f))
        .collect();
    for (i, f) in SHARED_TEXT.iter().enumerate() {
        let shown = app.shown_shared.as_ref().map(|s| &s[i]);
        if shown != Some(&texts[i]) || app.refresh_shared == Some(*f) {
            set_shared_text(ui, *f, texts[i].as_str().into());
        }
    }
    app.shown_shared = Some(texts);
    app.refresh_shared = None;
    ui.set_shared_source(state::choice_index(meta, MetaField::Source));
    ui.set_shared_type(state::choice_index(meta, MetaField::RecordType));
    ui.set_shared_x(state::choice_index(meta, MetaField::XCondition));
}

/// The window title's note that an agent can drive the window.
fn port_tag(port: Option<u16>) -> String {
    port.map(|p| format!(" (control port {p})"))
        .unwrap_or_default()
}

/// The App state the zone overlay and brush depend on.
struct ZoneInputs<'a> {
    selection: &'a Selection,
    drag: &'a Drag,
    pointer: Option<(f64, f64)>,
    mode: state::Mode,
    brush: Brush,
}

/// The Trace zone overlay and brush of the window: the active Dataset's stamps (other Datasets'
/// are hidden) plus the stroke being painted, rasterised over the Crop region into a picture
/// that is rebuilt only when the stamps change.
fn push_zones(
    ui: &AppWindow,
    s: &Session,
    app: &ZoneInputs,
    shown_zones: &mut Option<ZoneView>,
    shown_radius: &mut Option<f64>,
) {
    let p = s.figure();
    let active = app.selection.active.filter(|d| *d < p.datasets.len());
    ui.set_has_zones(active.is_some_and(|d| !p.datasets[d].zones.is_empty()));
    ui.set_zone_info(
        match active {
            Some(d) if !p.datasets[d].zones.is_empty() => format!(
                "{} zone stamps on {}: Trace uses them.",
                p.datasets[d].zones.len(),
                p.datasets[d].name
            ),
            Some(d) => format!(
                "No zone on {}: Trace searches the whole region.",
                p.datasets[d].name
            ),
            None => String::new(),
        }
        .into(),
    );
    let wanted = active.and_then(|d| {
        let mut stamps = p.datasets[d].zones.clone();
        if let Some((_, stroke)) = app.drag.painting().filter(|(g, _)| *g == d) {
            stamps.push(stroke);
        }
        (!stamps.is_empty()).then_some(ZoneView {
            dataset: d,
            stamps,
            crop: p.crop,
        })
    });
    if wanted != *shown_zones {
        let overlay = wanted.as_ref().and_then(|z| {
            let (w, h) = s.image.dimensions();
            zone_overlay(&rasterise_zones(&z.stamps, z.crop, w, h))
        });
        match overlay {
            Some((at, pixels)) => {
                let (w, h) = (at.width as u32, at.height as u32);
                let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&pixels, w, h);
                ui.set_zone_image(Image::from_rgba8(buffer));
                ui.set_zone_rect(image_rect(at));
                ui.set_zone_visible(true);
            }
            None => ui.set_zone_visible(false),
        }
        *shown_zones = wanted;
    }

    // The brush: its colour, radius and a ring of its size under the pointer.
    ui.set_brush_index(state::brush_index(app.brush.mode));
    if *shown_radius != Some(app.brush.radius) {
        ui.set_brush_radius(app.brush.radius as f32);
        *shown_radius = Some(app.brush.radius);
    }
    let v = &s.view;
    let ring = app
        .pointer
        .filter(|&(x, y)| app.mode == state::Mode::Zone && !app.drag.is_panning() && v.shows(x, y))
        .filter(|_| active.is_some());
    ui.set_brush_ring_visible(ring.is_some());
    if let Some((x, y)) = ring {
        ui.set_brush_ring_x(x as f32);
        ui.set_brush_ring_y(y as f32);
        ui.set_brush_ring_size((2.0 * app.brush.radius * v.zoom()) as f32);
    }
}

/// After every change: write the Drafts that changed, keep the Settings' tabs in step with the
/// window, then show the App.
fn refresh(ui: &AppWindow, app: &mut App) {
    app.autosave_drafts();
    app.persist_tabs();
    push(ui, app);
    // The keyboard focus that what just changed asked for (a tab shown, a Project opened, Apply).
    // Here, after `push` has set what the window shows, and not inside it, so it holds for the
    // Start page as well as for a Project: the window then focuses whichever the tab needs.
    if std::mem::take(&mut app.focus_canvas) {
        ui.invoke_focus_canvas();
    }
}

/// Set the tab strip: one row per tab, and how the strip lays them out.
fn push_tabs(ui: &AppWindow, app: &mut App) {
    let active = app.tabs.active_index();
    let rows: Vec<TabItem> = app
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| TabItem {
            title: t.title().into(),
            dirty: t.is_dirty(),
            active: i == active,
        })
        .collect();
    let strip = tab_strip(
        rows.len(),
        active,
        f64::from(ui.get_tab_strip_width()),
        app.strip_first,
    );
    app.strip_first = strip.first;
    ui.set_tab_button_width(TAB_BUTTON_WIDTH as f32);
    ui.set_tab_width(strip.tab_width as f32);
    ui.set_tab_first(strip.first as i32);
    ui.set_tab_visible(strip.visible as i32);
    ui.set_tab_overflow(strip.overflow);
    sync(&app.models.tabs, rows);
}

/// Copy the App's state into the window (everything but the image itself).
fn push(ui: &AppWindow, app: &mut App) {
    push_tabs(ui, app);
    ui.set_status(app.status.as_str().into());
    ui.set_status_error(app.status_error);
    ui.set_mode(ui_mode(app.tab().mode));
    ui.set_mode_hint(hint(app).into());
    ui.set_eyedropper_armed(app.tab().eyedropper);
    ui.set_loupe_factor(i32::from(app.loupe_factor));
    ui.set_loupe_always(app.loupe_always);
    ui.set_snap(app.settings.snap);
    ui.set_snap_grid(app.settings.snap_grid);
    ui.set_snap_lines(app.settings.snap_lines);
    ui.set_snap_markers(app.settings.snap_markers);
    ui.set_settings_loupe_factor(i32::from(app.settings.loupe_factor));
    ui.set_settings_loupe_always(app.settings.loupe_always);
    ui.set_settings_reopen_tabs(app.settings.reopen_tabs);
    ui.set_default_folder(
        app.settings
            .default_folder
            .as_deref()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_side_panel(state::side_panel_index(app.side_panel));
    ui.set_csv_layout(app.settings.csv_layout.index());
    ui.set_marker_size(app.settings.marker_size.index());
    ui.set_theme(app.settings.theme.index());
    ui.global::<Palette>()
        .set_color_scheme(match app.settings.theme {
            ThemeSetting::System => slint::language::ColorScheme::Unknown,
            ThemeSetting::Light => slint::language::ColorScheme::Light,
            ThemeSetting::Dark => slint::language::ColorScheme::Dark,
        });
    ui.set_marker_scale(app.settings.marker_size.scale() as f32);
    ui.set_panning(app.tab().drag.is_panning());
    if app.shown_recent.as_ref() != Some(&app.settings.recent) {
        let drafts = app.drafts_dir();
        let titles: Vec<SharedString> = app
            .settings
            .recent
            .iter()
            .map(|p| tabs::recent_title(p, drafts.as_deref()).into())
            .collect();
        ui.set_recent_titles(ModelRc::new(VecModel::from(titles)));
        app.shown_recent = Some(app.settings.recent.clone());
    }
    if std::mem::take(&mut app.clear_dataset_name) {
        ui.set_dataset_name("".into());
    }
    if std::mem::take(&mut app.apply_trace_defaults) {
        ui.set_trace_kind(match app.settings.trace_kind {
            TraceKind::Line => 0,
            TraceKind::Markers => 1,
        });
        ui.set_trace_n(app.settings.trace_n.to_string().into());
        ui.set_trace_sampling(state::line_sampling_index(app.settings.trace_sampling));
        ui.set_trace_follow_hidden(app.settings.trace_follow_hidden);
    }
    let default_trace = (
        state::metric_index(app.settings.trace_metric),
        app.settings.new_dataset_trace().1,
        match app.settings.trace_kind {
            TraceKind::Line => 0,
            TraceKind::Markers => 1,
        },
        app.settings.trace_n,
        state::line_sampling_index(app.settings.trace_sampling),
        app.settings.trace_follow_hidden,
    );
    ui.set_settings_trace_max(state::tolerance_max(app.settings.trace_metric) as f32);
    if app.shown_default_trace != Some(default_trace) {
        ui.set_settings_trace_metric(default_trace.0);
        ui.set_settings_trace_tolerance(default_trace.1 as f32);
        ui.set_settings_trace_kind(default_trace.2);
        ui.set_settings_trace_n(default_trace.3.to_string().into());
        ui.set_settings_trace_sampling(default_trace.4);
        ui.set_settings_trace_follow_hidden(default_trace.5);
        app.shown_default_trace = Some(default_trace);
    }

    let Some(s) = app.tabs.session() else {
        ui.set_window_title(format!("digiplot{}", port_tag(app.control_port)).into());
        ui.set_has_project(false);
        ui.set_has_crop(false);
        ui.set_show_crop(false);
        ui.set_rubber_visible(false);
        ui.set_zone_visible(false);
        ui.set_has_zones(false);
        ui.set_brush_ring_visible(false);
        app.shown_zones = None;
        ui.set_can_undo(false);
        ui.set_can_redo(false);
        ui.set_cursor_info("".into());
        ui.set_loupe_visible(false);
        ui.set_snap_visible(false);
        ui.set_has_dataset(false);
        ui.set_has_selection(false);
        ui.set_cal_can_apply(false);
        ui.set_cal_can_recalibrate(false);
        ui.set_cal_run(false);
        ui.set_points_title("Points".into());
        ui.set_digitise_command("".into());
        ui.set_export_names("".into());
        ui.set_has_export_folder(false);
        ui.set_cal_status("".into());
        ui.set_cal_prompt("".into());
        sync(&app.models.markers, Vec::new());
        sync(&app.models.listed_markers, Vec::new());
        sync(&app.models.marker_rows, Vec::new());
        ui.set_markers_view(false);
        ui.set_markers_title("Markers".into());
        ui.set_markers_add_text("Add as Points".into());
        ui.set_can_markers_add(false);
        ui.set_can_marker_remove(false);
        sync(&app.models.crosses, Vec::new());
        sync(&app.models.slots, Vec::new());
        sync(&app.models.datasets, Vec::new());
        sync(&app.models.tree, Vec::new());
        ui.set_figure_status("".into());
        sync(&app.models.points, Vec::new());
        sync(&app.models.image_colours, Vec::new());
        ui.set_dataset_colour(Color::from_rgb_u8(0, 0, 0));
        ui.set_colour_hex("".into());
        app.shown_hex = None;
        app.shown_trace = None;
        push_metadata(ui, app, None);
        push_shared(ui, app, &Metadata::default());
        ui.set_figure_count(0);
        ui.set_can_remove_figure(false);
        ui.set_figure_name("".into());
        return;
    };
    let tab = app.tabs.active();
    let project = s.project();
    let p = s.figure();
    let dirty = if s.is_dirty() { "*" } else { "" };
    let draft = if app.tabs.is_draft(s.folder()) {
        " (Draft)"
    } else {
        ""
    };
    ui.set_window_title(
        format!(
            "{}{dirty}{draft} - digiplot{}",
            project.name,
            port_tag(app.control_port)
        )
        .into(),
    );
    ui.set_has_project(true);
    ui.set_can_undo(s.history.can_undo());
    ui.set_can_redo(s.history.can_redo());
    ui.set_project_folder(s.folder().display().to_string().into());
    ui.set_image_info(format!("{} × {} px", p.image_width, p.image_height).into());
    ui.set_crop_info(crop_text(p.crop).into());
    ui.set_has_crop(p.crop.is_some());
    ui.set_cursor_info(state::readout_text(app.cursor, &p.calibration).into());

    // Canvas.
    let v = &s.view;
    let image = v.image();
    ui.set_image_width(image.width as f32);
    ui.set_image_height(image.height as f32);
    ui.set_zoom(v.zoom() as f32);
    ui.set_offset_x(v.offset().0 as f32);
    ui.set_offset_y(v.offset().1 as f32);
    ui.set_region(image_rect(v.region()));
    ui.set_show_crop(tab.mode == state::Mode::Crop && p.crop.is_some());
    if let Some(c) = p.crop {
        ui.set_crop(image_rect(Rect::from(c)));
    }
    let rubber = match tab.drag {
        Drag::Crop { start, current } => v.drag_area(
            v.image_to_screen(start.0, start.1),
            v.image_to_screen(current.0, current.1),
        ),
        // The Marker box in progress, shown as the Crop one is.
        _ => tab
            .drag
            .marker_box()
            .and_then(|(_, [a, b])| Rect::from_corners(a, b).intersect(&v.region())),
    };
    ui.set_rubber_visible(rubber.is_some());
    if let Some(r) = rubber {
        ui.set_rubber(image_rect(r));
    }
    let aiming = matches!(tab.mode, state::Mode::Calibrate | state::Mode::Pick);
    let loupe_pointer = app
        .pointer
        .filter(|_| loupe_visible(app.loupe_factor, app.loupe_always, aiming, true));
    ui.set_loupe_visible(loupe_pointer.is_some());
    if let Some(at) = loupe_pointer {
        let l = v.loupe(at, app.loupe_factor);
        ui.set_loupe_x(l.x as f32);
        ui.set_loupe_y(l.y as f32);
        ui.set_loupe_zoom(l.zoom as f32);
        ui.set_loupe_ix(l.image_x as f32);
        ui.set_loupe_iy(l.image_y as f32);
    }
    push_zones(
        ui,
        s,
        &ZoneInputs {
            selection: &tab.selection,
            drag: &tab.drag,
            pointer: app.pointer,
            mode: tab.mode,
            brush: app.brush,
        },
        &mut app.shown_zones,
        &mut app.shown_brush_radius,
    );
    let point_snap = app.point_snap_now();
    let moving = point_snap.moving.or_else(|| tab.drag.moving_point());
    sync(&app.models.markers, markers(p, &tab.selection, moving));
    let marked = tab
        .selection
        .active
        .map(|d| tab.marker_selection.rows(p, d))
        .unwrap_or_default();
    sync(
        &app.models.listed_markers,
        state::marker_squares(p, tab.selection.active, &marked)
            .into_iter()
            .map(|m| ListedMark {
                x: m.x as f32,
                y: m.y as f32,
                color: colour(p, m.dataset),
                selected: m.selected,
                active: m.active,
            })
            .collect(),
    );
    sync(
        &app.models.crosses,
        crosses(p, &tab.calibrate, tab.mode, &tab.drag),
    );
    let preview = app.snap_preview();
    ui.set_snap_visible(preview.is_some() || point_snap.preview.is_some());
    ui.set_snap_point_kind(0);
    if let Some(snap) = preview {
        ui.set_snap_x(snap.at.0 as f32);
        ui.set_snap_y(snap.at.1 as f32);
        ui.set_snap_crossing(snap.kind == SnapKind::Crossing);
    } else if let Some(snap) = point_snap.preview {
        ui.set_snap_x(snap.x as f32);
        ui.set_snap_y(snap.y as f32);
        ui.set_snap_crossing(false);
        ui.set_snap_point_kind(point_snap_kind(snap.kind));
    }

    // Calibration panel: during a run the pending positions, else the Calibration's.
    let calibrating = tab.mode == state::Mode::Calibrate;
    let run = calibrating && tab.calibrate.run;
    let shared_run = run && tab.calibrate.shared;
    let slots = SLOTS
        .iter()
        .enumerate()
        .map(|(i, slot)| SlotItem {
            name: slot_name(*slot).into(),
            text: match (
                run,
                // With Shared origin the run has no Y1 click: Y1 reads X1's.
                tab.calibrate
                    .pending
                    .get(if shared_run { [0, 1, 0, 2][i] } else { i }),
            ) {
                (true, Some((x, y))) => format!("px {x:.1}, py {y:.1} (pending)"),
                (true, None) => "click to place".into(),
                (false, _) => state::slot_text(&p.calibration, *slot),
            }
            .into(),
            current: if run {
                let next = tab.calibrate.next_slot();
                next == Some(*slot)
                    || (shared_run
                        && next == Some(CalibrationSlot::X1)
                        && *slot == CalibrationSlot::Y1)
            } else {
                (calibrating || tab.mode == state::Mode::Navigate)
                    && tab.calibrate.slot == Some(*slot)
            },
        })
        .collect();
    sync(&app.models.slots, slots);
    let values = tab.calibrate.field_texts(&p.calibration);
    if app.shown_cal_values.as_ref() != Some(&values) || std::mem::take(&mut app.force_cal_values) {
        ui.set_cal_value_0(values[0].as_str().into());
        ui.set_cal_value_1(values[1].as_str().into());
        ui.set_cal_value_2(values[2].as_str().into());
        ui.set_cal_value_3(values[3].as_str().into());
        app.shown_cal_values = Some(values);
    }
    ui.set_cal_prompt(calibration_prompt(app, p).into());
    ui.set_cal_run(run);
    ui.set_cal_can_apply(tab.calibrate.can_apply(&p.calibration));
    ui.set_cal_can_recalibrate(!run);
    ui.set_x_log(p.calibration.x_scale == AxisScale::Log10);
    ui.set_y_log(p.calibration.y_scale == AxisScale::Log10);
    ui.set_rotation_correction(p.calibration.rotation_correction);
    ui.set_shared_origin(p.calibration.shared_origin);
    ui.set_cal_status(state::calibration_status(&p.calibration).into());

    // Datasets and point list.
    let datasets = p
        .datasets
        .iter()
        .enumerate()
        .map(|(i, d)| DatasetItem {
            name: d.name.as_str().into(),
            count: d.points.len() as i32,
            color: colour(p, i),
            active: tab.selection.active == Some(i),
        })
        .collect();
    sync(&app.models.datasets, datasets);
    let tree = state::tree_rows(project, s.active_figure, tab.selection.active)
        .into_iter()
        .map(|r| TreeItem {
            kind: match r.kind {
                state::TreeKind::Project => 0,
                state::TreeKind::Figure => 1,
                state::TreeKind::Dataset => 2,
            },
            depth: r.depth as i32,
            label: r.label.into(),
            count: r.count.map_or(-1, |n| n as i32),
            active: r.active,
        })
        .collect();
    sync(&app.models.tree, tree);
    ui.set_figure_status(state::status_figure(project, s.active_figure).into());
    ui.set_figure_count(project.figures.len() as i32);
    ui.set_can_remove_figure(state::can_remove_figure(project));
    ui.set_figure_name(state::figure_label(p).into());
    sync(
        &app.models.image_colours,
        s.image_colours.iter().copied().map(rgb_color).collect(),
    );
    let active_colour = tab.selection.active.map(|d| p.colour_of(d));
    ui.set_dataset_colour(active_colour.map_or(Color::from_rgb_u8(0, 0, 0), rgb_color));
    let hex = active_colour.map(state::format_hex).unwrap_or_default();
    if app.shown_hex.as_ref() != Some(&hex) || std::mem::take(&mut app.refresh_hex) {
        ui.set_colour_hex(hex.as_str().into());
    }
    app.shown_hex = Some(hex);
    ui.set_has_dataset(tab.selection.active.is_some());
    let trace = tab
        .selection
        .active
        .map(|d| &p.datasets[d])
        .map_or(app.settings.new_dataset_trace(), |d| {
            (d.effective_metric(), d.effective_tolerance())
        });
    ui.set_trace_tolerance_max(state::tolerance_max(trace.0) as f32);
    let trace = (state::metric_index(trace.0), trace.1);
    if app.shown_trace != Some(trace) {
        ui.set_trace_metric(trace.0);
        ui.set_trace_tolerance(trace.1 as f32);
        app.shown_trace = Some(trace);
    }
    ui.set_has_selection(tab.selection.point.is_some());
    let (title, rows) = match tab.selection.active {
        Some(d) => (
            format!(
                "Points of {} ({})",
                p.datasets[d].name,
                p.datasets[d].points.len()
            ),
            state::point_rows(p, d)
                .into_iter()
                .map(|r| PointItem {
                    pick: r.pick as i32,
                    x: r.x.into(),
                    y: r.y.into(),
                    selected: tab.selection.point == Some((d, r.pick)),
                })
                .collect(),
        ),
        None => ("Points (no Dataset yet)".to_string(), Vec::new()),
    };
    ui.set_points_title(title.into());
    let (question, can_clear) = match tab.selection.active {
        Some(d) => state::clear_points_prompt(&p.datasets[d].name, p.datasets[d].points.len()),
        None => (String::new(), false),
    };
    ui.set_clear_points_question(question.into());
    ui.set_can_clear_points(can_clear);
    sync(&app.models.points, rows);

    // The Markers table of the active Dataset, beside the Points table.
    ui.set_markers_view(tab.markers_view);
    let (rows, selected, title) = match tab.selection.active {
        Some(d) => {
            let selected = tab.marker_selection.rows(p, d);
            let rows = state::marker_rows(p, d);
            let title = state::markers_title(&p.datasets[d].name, rows.len());
            (rows, selected, title)
        }
        None => (
            Vec::new(),
            Vec::new(),
            "Markers (no Dataset yet)".to_string(),
        ),
    };
    ui.set_markers_title(title.into());
    ui.set_markers_add_text(state::markers_add_text(selected.len(), rows.len()).into());
    ui.set_can_markers_add(!rows.is_empty());
    ui.set_can_marker_remove(!selected.is_empty());
    sync(
        &app.models.marker_rows,
        rows.into_iter()
            .map(|r| MarkerItem {
                index: r.index as i32,
                x: r.x.into(),
                y: r.y.into(),
                detected: r.kind == state::MarkerKind::Detected,
                selected: selected.contains(&r.index),
            })
            .collect(),
    );

    // Export.
    let figure_folder = s.figure_folder();
    let export_path = figure_folder.join(export_file_name(p));
    ui.set_digitise_command(digitise_command(p, &export_path).into());
    ui.set_has_export_folder(tab.export_folder.is_some());
    let place = match figure_folder.strip_prefix(s.folder()) {
        Ok(inside) if !inside.as_os_str().is_empty() => {
            format!("{} in the Project folder", inside.display())
        }
        _ => "the Project folder".to_string(),
    };
    ui.set_export_names(
        format!(
            "Writes {}, {}.csv and {} into {place}.",
            export_file_name(p),
            export_name(p),
            overlay_file_name(p)
        )
        .into(),
    );

    let p = p.clone();
    let shared = state::shared_metadata(project);
    push_metadata(ui, app, Some(&p));
    push_shared(ui, app, &shared);

    if std::mem::take(&mut app.focus_cal_value) {
        ui.invoke_focus_cal_value();
    }
}

/// Shared handle for the callbacks: the window and the App state.
#[derive(Clone)]
struct Ctx {
    ui: slint::Weak<AppWindow>,
    app: Rc<RefCell<App>>,
}

impl Ctx {
    /// Run `f` on the window and the App, then refresh the window. Never call a (modal) dialog
    /// inside `f`: the App stays borrowed until it returns. A callback that fires while the App
    /// is borrowed (a focus change during an update) runs right after instead.
    fn update(&self, f: impl FnOnce(&AppWindow, &mut App) + 'static) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let Ok(mut app) = self.app.try_borrow_mut() else {
            let c = self.clone();
            slint::Timer::single_shot(Duration::ZERO, move || c.update(f));
            return;
        };
        f(&ui, &mut app);
        refresh(&ui, &mut app);
    }

    /// Ask whether to drop the unsaved changes of a Project (its tab is closed, or the window).
    fn ask_discard(&self, unsaved: &Unsaved) -> bool {
        let mut dialog = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Unsaved changes")
            .set_description(format!(
                "{} ({}) has unsaved changes. Discard them?",
                unsaved.name,
                unsaved.folder.display()
            ))
            .set_buttons(MessageButtons::YesNo);
        if let Some(ui) = self.ui.upgrade() {
            dialog = dialog.set_parent(&ui.window().window_handle());
        }
        dialog.show() == MessageDialogResult::Yes
    }

    /// Commit what the user typed in the text fields that commit when they lose the focus (the
    /// Metadata fields and the Dataset colour), now and to the tab it was typed on, before
    /// anything reads or changes the state: a tab or a Project is shown, a file is saved, the
    /// window closes. (Moving the focus would not do: the field's own commit runs after the
    /// caller, when the tab has changed.) The focus itself stays where it is.
    fn commit_fields(&self) {
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_commit_fields();
        }
    }

    /// Before the window closes: ask about each Project with unsaved changes (the first
    /// refusal keeps the window); true if there is none or the user agreed to discard them all.
    /// The Drafts are asked about afterwards, one at a time, in the window itself (Save, Keep
    /// draft or Discard): the window stays until the last answer, which then ends the event loop,
    /// so this is false while there is a Draft.
    fn confirm_quit(&self) -> bool {
        self.commit_fields();
        let (unsaved, drafts) = {
            let app = self.app.borrow();
            (app.tabs.unsaved(), app.tabs.drafts())
        };
        if !tabs::confirm_all(&unsaved, |u| self.ask_discard(u)) {
            return false;
        }
        if drafts.is_empty() {
            return true;
        }
        self.ask_drafts(drafts.iter().map(|u| u.id).collect(), true);
        false
    }

    /// Ask what to do with each Draft of tabs `ids`, in order: the window's dialog shows the
    /// first, and each answer (see [`Ctx::draft_answer`]) goes on to the next. `quit`: the
    /// window is closing (see [`Closing`]).
    fn ask_drafts(&self, ids: Vec<u64>, quit: bool) {
        self.app.borrow_mut().closing = Some(Closing {
            queue: ids.into(),
            quit,
        });
        self.next_draft();
    }

    /// Show the question about the next Draft still open, or end the asking (and the window, if
    /// it was closing).
    fn next_draft(&self) {
        enum Step {
            Ask(Unsaved, bool, Option<String>),
            Quit,
            Done,
        }
        let step = {
            let mut app = self.app.borrow_mut();
            loop {
                let Some(closing) = app.closing.as_mut() else {
                    break Step::Done;
                };
                let quit = closing.quit;
                let Some(&id) = closing.queue.front() else {
                    app.closing = None;
                    break if quit { Step::Quit } else { Step::Done };
                };
                // A tab closed or saved since is not asked about.
                match app.tabs.drafts().into_iter().find(|u| u.id == id) {
                    Some(draft) => {
                        // Its latest changes must be on disk for Keep draft to lose nothing.
                        let unwritten = app.write_draft(id).err();
                        break Step::Ask(draft, quit, unwritten);
                    }
                    None => {
                        if let Some(closing) = app.closing.as_mut() {
                            closing.queue.pop_front();
                        }
                    }
                }
            }
        };
        match step {
            Step::Ask(draft, quit, unwritten) => {
                let Some(ui) = self.ui.upgrade() else {
                    return;
                };
                ui.set_draft_question(draft_question(&draft, quit, unwritten.as_deref()).into());
                ui.set_draft_unwritten(unwritten.is_some());
                ui.invoke_show_draft_dialog();
            }
            Step::Quit => {
                let _ = slint::quit_event_loop();
            }
            Step::Done => {}
        }
    }

    /// The answer to the question about the first Draft of the queue. Save asks for the name and
    /// place (see [`Ctx::save_tab`]) and, once saved, closes the tab; Keep draft closes the tab
    /// and leaves the Draft in the Recent Projects (while the window closes, the tab stays, so
    /// the next start reopens it); Discard deletes the Draft and closes the tab; Cancel (and a
    /// Save that did not happen) ends the asking and keeps everything open.
    fn draft_answer(&self, answer: DraftAnswer) {
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_hide_draft_dialog();
        }
        let (id, quit) = {
            let app = self.app.borrow();
            match app
                .closing
                .as_ref()
                .and_then(|c| Some((*c.queue.front()?, c.quit)))
            {
                Some(front) => front,
                None => return,
            }
        };
        let go_on = match answer {
            DraftAnswer::Cancel => false,
            DraftAnswer::Keep => {
                // Never leave or close a Draft whose latest changes are not on disk.
                let kept = Rc::new(Cell::new(false));
                let seen = kept.clone();
                self.update(move |ui, app| match app.write_draft(id) {
                    Ok(()) => {
                        if !quit {
                            app.close_tab(ui, id);
                        }
                        seen.set(true);
                    }
                    Err(message) => app.error(message),
                });
                kept.get()
            }
            DraftAnswer::Discard => {
                let gone = Rc::new(Cell::new(false));
                let seen = gone.clone();
                self.update(move |ui, app| seen.set(app.discard_draft(ui, id)));
                gone.get()
            }
            DraftAnswer::Save => {
                if self.save_tab(id) {
                    self.update(move |ui, app| app.close_tab(ui, id));
                    true
                } else {
                    false
                }
            }
        };
        if go_on {
            if let Some(closing) = self.app.borrow_mut().closing.as_mut() {
                closing.queue.pop_front();
            }
            self.next_draft();
        } else {
            self.app.borrow_mut().closing = None;
        }
    }

    fn file_dialog(&self, title: &str) -> FileDialog {
        let dialog = FileDialog::new().set_title(title);
        match self.ui.upgrade() {
            Some(ui) => dialog.set_parent(&ui.window().window_handle()),
            None => dialog,
        }
    }

    /// The folder to create a new Project in when the drafts directory cannot be resolved (see
    /// [`Ctx::new_project_parent`]): the default Project folder, else (unset, or gone) one the
    /// user is asked for, starting near `near`. `None` if they cancel. The answer is not kept:
    /// only Settings sets the default.
    fn project_parent(&self, near: Option<&Path>) -> Option<PathBuf> {
        let default_folder = self.app.borrow().settings.default_folder.clone();
        match default_folder {
            Some(dir) if dir.is_dir() => Some(dir),
            missing => {
                if let Some(dir) = missing {
                    let message = format!(
                        "The default Project folder {} no longer exists; choose where to create the Project.",
                        dir.display()
                    );
                    self.update(move |_, app| app.info(message));
                }
                let mut folder_dialog =
                    self.file_dialog("Choose where to create the Project folder");
                if let Some(dir) = near {
                    folder_dialog = folder_dialog.set_directory(dir);
                }
                folder_dialog.pick_folder()
            }
        }
    }

    /// Where a new Project (opened image, paste, drop) is created, and how its message begins: the
    /// drafts directory (ADR 0009: no question), or, when the config directory cannot be
    /// resolved, the folder [`Ctx::project_parent`] finds. `None` if the user cancels.
    fn new_project_parent(&self, near: Option<&Path>) -> Option<(PathBuf, &'static str)> {
        let drafts = self.app.borrow().drafts_dir();
        match drafts {
            Some(dir) => Some((dir, "Created Draft")),
            None => self.project_parent(near).map(|dir| (dir, "Created")),
        }
    }

    /// Open image…: pick a PNG/JPEG; the Project is created as a Draft (a taken name gets a
    /// `-2`, `-3`... suffix).
    fn open_image(&self) {
        self.commit_fields();
        let Some(image) = self
            .file_dialog("Open a figure image")
            .add_filter("Images (PNG, JPEG)", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        let Some((parent, verb)) = self.new_project_parent(image.parent()) else {
            return;
        };
        match ProjectFile::create_available(&image, &parent) {
            Ok((file, project)) => self.load(file, project, verb),
            Err(e) => self.update(move |_, app| {
                app.error(format!(
                    "Could not create a Project from {} in {}: {e}",
                    image.display(),
                    parent.display()
                ))
            }),
        }
    }

    /// Paste (Ctrl+V): create the Draft `pasted-<timestamp>.digiplot/` from the image on the
    /// clipboard, and open it in a tab (see [`Tabs::open`]).
    /// Files copied in the file manager are handled as if they were dropped (see [`Ctx::import`]).
    fn paste_image(&self) {
        self.commit_fields();
        let image = match clipboard_content() {
            Ok(Pasted::Image(image)) => image,
            Ok(Pasted::Files(files)) => {
                self.import(files);
                return;
            }
            Err(message) => {
                self.update(move |_, app| app.error(message));
                return;
            }
        };
        let Some((parent, verb)) = self.new_project_parent(None) else {
            return;
        };
        match ProjectFile::create_pasted(&image, &parent, unix_now()) {
            Ok((file, project)) => self.load(file, project, verb),
            Err(e) => self.update(move |_, app| {
                app.error(format!(
                    "Could not create a Project from the pasted image in {}: {e}",
                    parent.display()
                ))
            }),
        }
    }

    /// Files and folders dropped on the window (or copied, then pasted), in order (see
    /// [`Dropped`]): each PNG or JPEG becomes a Draft (a name already taken gets a `-2`, `-3`...
    /// suffix), a Project folder, or the
    /// `project.json` of one, is opened as by Open Project (see [`Ctx::open_folder`]). Each lands
    /// as [`Tabs::open`] decides: the first fills an empty Start page, the others get new tabs.
    /// What could not be opened is reported once, after all were tried (see [`import_summary`]).
    fn import(&self, paths: Vec<PathBuf>) {
        self.commit_fields();
        // `None` until asked; `Some(None)`: the user cancelled, so no image of this drop is made.
        let mut parent: Option<Option<(PathBuf, &'static str)>> = None;
        let mut opened = 0;
        let mut problems: Vec<String> = Vec::new();
        for dropped in paths.iter().map(|p| classify_dropped(p)) {
            let (name, outcome) = match dropped {
                Dropped::Project(folder) => (file_name(&folder), self.try_open_folder(folder)),
                Dropped::ProjectFile(zip) => {
                    let Some((parent, verb)) = parent
                        .get_or_insert_with(|| self.new_project_parent(zip.parent()))
                        .clone()
                    else {
                        continue;
                    };
                    (
                        file_name(&zip),
                        self.try_open_project_file(&zip, &parent, verb),
                    )
                }
                Dropped::Image(image) => {
                    let Some((parent, verb)) = parent
                        .get_or_insert_with(|| self.new_project_parent(image.parent()))
                        .clone()
                    else {
                        continue;
                    };
                    let outcome = match ProjectFile::create_available(&image, &parent) {
                        Ok((file, project)) => self.try_load(file, project, verb),
                        Err(e) => Err(Failed::new(
                            format!("Could not create a Project from {}", image.display()),
                            e,
                        )),
                    };
                    (file_name(&image), outcome)
                }
                Dropped::Unsupported(path) => (
                    file_name(&path),
                    Err(Failed::new(
                        String::new(),
                        "not a PNG or JPEG image, nor a Project folder or Project file",
                    )),
                ),
            };
            match outcome {
                Ok(()) => opened += 1,
                Err(failed) => problems.push(format!("{name} ({})", failed.reason)),
            }
        }
        if let Some((message, error)) = import_summary(opened, &problems) {
            self.update(move |_, app| {
                if error {
                    app.error(message)
                } else {
                    app.info(message)
                }
            });
        }
    }

    /// Settings ▸ default Project folder ▸ Choose… (where the Save dialog of a Draft starts)
    fn choose_default_folder(&self) {
        let current = self.app.borrow().settings.default_folder.clone();
        let mut dialog = self.file_dialog("Choose the default Project folder");
        if let Some(dir) = current.filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.update(move |_, app| app.set_default_folder(Some(folder)));
        }
    }

    /// Export panel ▸ Export all…: ask for a folder, then export every calibrated Figure with
    /// Points into it.
    fn export_all(&self) {
        let Some(project) = self
            .app
            .borrow()
            .session()
            .map(|s| s.folder().to_path_buf())
        else {
            return;
        };
        let Some(out) = self
            .file_dialog("Choose the folder to export all Figures into")
            .set_directory(&project)
            .pick_folder()
        else {
            return;
        };
        self.update(move |_, app| app.export_all(&out));
    }

    /// Export to... dialog > Browse...: pick the destination folder, starting from the one typed.
    fn export_to_browse(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let typed = PathBuf::from(ui.get_export_to_folder().trim());
        let mut dialog = self.file_dialog("Choose the folder to export into");
        if typed.is_dir() {
            dialog = dialog.set_directory(typed);
        }
        if let Some(folder) = dialog.pick_folder() {
            ui.set_export_to_folder(folder.display().to_string().into());
            ui.set_export_to_error("".into());
        }
    }

    /// Edit ▸ Undo, Redo, Ctrl+Z and Ctrl+Y. A field typed in is committed first, to the Figure it
    /// was typed under: the step may show another one.
    fn history_step(&self, back: bool) {
        self.commit_fields();
        self.update(move |ui, app| app.history_step(ui, back));
    }

    /// Project ▸ Add Figure from image…: pick PNG or JPEG files to add as Figures.
    fn add_figure_from_image(&self) {
        if self.app.borrow().session().is_none() {
            return;
        }
        self.commit_fields();
        let Some(images) = self
            .file_dialog("Add a figure image to the Project")
            .add_filter("Images (PNG, JPEG)", &["png", "jpg", "jpeg"])
            .pick_files()
        else {
            return;
        };
        self.update(move |ui, app| app.add_figures_from_files(ui, &images));
    }

    /// Project ▸ Add Figure from clipboard: the image on the clipboard, or the image files copied
    /// in the file manager, as Figures of the Project.
    fn add_figure_from_clipboard(&self) {
        if self.app.borrow().session().is_none() {
            return;
        }
        self.commit_fields();
        match clipboard_content() {
            Ok(Pasted::Image(image)) => {
                self.update(move |ui, app| app.add_figure_from_image(ui, &image))
            }
            Ok(Pasted::Files(files)) => {
                self.update(move |ui, app| app.add_figures_from_files(ui, &files))
            }
            Err(message) => self.update(move |_, app| app.error(message)),
        }
    }

    /// The Rename dialog's OK: the shown Figure gets this name.
    fn rename_figure(&self, name: String) {
        self.commit_fields();
        self.update(move |_, app| app.rename_figure(&name));
    }

    /// The Remove Figure button: ask, then remove the Figure that was shown when it was pressed
    /// (never the last one).
    fn remove_figure(&self) {
        self.commit_fields();
        let target = {
            let app = self.app.borrow();
            let tab = app.tab();
            tab.session.as_ref().and_then(|s| {
                state::can_remove_figure(s.project()).then(|| {
                    (
                        tab.id,
                        s.figure().slug.clone(),
                        state::remove_figure_message(s.figure()),
                    )
                })
            })
        };
        let Some((id, slug, question)) = target else {
            self.update(|_, app| app.error(ProjectError::LastFigure.to_string()));
            return;
        };
        let mut dialog = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Remove the Figure?")
            .set_description(question)
            .set_buttons(MessageButtons::YesNo);
        if let Some(ui) = self.ui.upgrade() {
            dialog = dialog.set_parent(&ui.window().window_handle());
        }
        if dialog.show() != MessageDialogResult::Yes {
            return;
        }
        self.update(move |ui, app| app.remove_figure(ui, id, &slug));
    }

    /// A Shared metadata field was committed in the Project panel. If it changed and Figures
    /// still hold the old value, ask whether to apply the new one to them.
    fn commit_shared(&self, owner: u64, key: String, text: String) {
        let ctx = self.clone();
        self.update(move |_, app| {
            if let Some(offer) = app.commit_shared(owner, &key, &text) {
                // The question is a modal dialog: ask once this update has ended.
                slint::Timer::single_shot(Duration::ZERO, move || ctx.offer_shared(owner, offer));
            }
        });
    }

    /// Ask whether to apply a changed Shared value to the Figures of tab `id` that hold the old
    /// one, and do so on Yes.
    fn offer_shared(&self, id: u64, offer: state::SharedOffer) {
        let question = {
            let app = self.app.borrow();
            let Some(s) = app
                .tabs
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| t.session.as_ref())
            else {
                return;
            };
            state::shared_offer_message(&offer, s.project())
        };
        let mut dialog = MessageDialog::new()
            .set_level(MessageLevel::Info)
            .set_title("Apply the Shared value to the Figures?")
            .set_description(question)
            .set_buttons(MessageButtons::YesNo);
        if let Some(ui) = self.ui.upgrade() {
            dialog = dialog.set_parent(&ui.window().window_handle());
        }
        if dialog.show() == MessageDialogResult::Yes {
            self.update(move |_, app| app.apply_shared(id, offer.field, &offer.old));
        }
    }

    /// Open Project…: pick a `<name>.digiplot` folder.
    fn open_project(&self) {
        self.commit_fields();
        if let Some(folder) = self
            .file_dialog("Open a Project folder (<name>.digiplot)")
            .pick_folder()
        {
            self.open_folder(folder);
        }
    }

    /// Open Project file…: pick a `<name>.digiplot.zip`; it is unzipped to a new Draft.
    fn open_project_file(&self) {
        self.commit_fields();
        let Some(zip) = self
            .file_dialog("Open a Project file (<name>.digiplot.zip)")
            .add_filter("digiplot Project file", &["zip"])
            .pick_file()
        else {
            return;
        };
        let Some((parent, verb)) = self.new_project_parent(zip.parent()) else {
            return;
        };
        self.report(self.try_open_project_file(&zip, &parent, verb));
    }

    /// Unzip a Project file into a new Project folder in `parent` and open it in a tab (see
    /// [`tabs::open_project_zip`]).
    fn try_open_project_file(
        &self,
        zip: &Path,
        parent: &Path,
        verb: &'static str,
    ) -> Result<(), Failed> {
        let drafts = self.app.borrow().drafts_dir();
        match tabs::open_project_zip(zip, parent, drafts.as_deref()) {
            Ok((file, project)) => self.try_load(file, project, verb),
            Err(e) => Err(Failed::new(format!("Could not open {}", zip.display()), e)),
        }
    }

    /// Save as Project file…: write the active Project as a `<name>.digiplot.zip` (see
    /// [`tabs::save_project_zip`]). Unsaved changes are saved first (a Draft asks for its name
    /// and place then), as the file holds the folder as it is on disk.
    fn save_project_file(&self) {
        self.commit_fields();
        let (id, dirty) = {
            let app = self.app.borrow();
            let tab = app.tab();
            match tab.session.as_ref() {
                Some(session) => (tab.id, session.is_dirty()),
                None => {
                    drop(app);
                    self.update(|_, app| app.error("Open a Project first."));
                    return;
                }
            }
        };
        if dirty && !self.save_tab(id) {
            return;
        }
        let Some((folder, name)) =
            self.app
                .borrow()
                .tabs
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| {
                    t.session
                        .as_ref()
                        .map(|s| (s.folder().to_path_buf(), s.project().name.clone()))
                })
        else {
            return;
        };
        let start = self
            .app
            .borrow()
            .settings
            .default_folder
            .clone()
            .filter(|dir| dir.is_dir())
            .or_else(|| folder.parent().map(Path::to_path_buf));
        let mut dialog = self
            .file_dialog("Save as Project file")
            .add_filter("digiplot Project file", &["zip"])
            .set_file_name(format!(
                "{name}{}",
                digiplot_core::project_file::FILE_SUFFIX
            ));
        if let Some(dir) = start {
            dialog = dialog.set_directory(dir);
        }
        let Some(chosen) = dialog.save_file() else {
            return;
        };
        let Some((target, _)) = tabs::project_zip_target(&chosen) else {
            self.update(|_, app| app.error("Not saved: that is not a name for a Project file."));
            return;
        };
        match tabs::save_project_zip(&folder, &target) {
            Ok(()) => self.update(move |_, app| {
                app.info(format!("Saved the Project file {}.", target.display()))
            }),
            Err(e) => self.update(move |_, app| {
                app.error(format!(
                    "Could not write the Project file {}: {e}",
                    target.display()
                ))
            }),
        }
    }

    /// Open a Project folder in a tab (see [`Ctx::try_open_folder`]); a failure goes to the
    /// status line.
    fn open_folder(&self, folder: PathBuf) {
        self.report(self.try_open_folder(folder));
    }

    /// Show the failure of an open, if there was one, on the status line.
    fn report(&self, outcome: Result<(), Failed>) {
        if let Err(failed) = outcome {
            self.update(move |_, app| app.error(failed.message()));
        }
    }

    /// Open a Project folder in a tab (see [`Tabs::open`]). One that is open already shows its
    /// tab; if that tab has no unsaved changes and `project.json` changed on disk since (another
    /// writer), the tab is reloaded from disk first, the rule of an agent's open_project. With
    /// unsaved changes, nothing is read again.
    fn try_open_folder(&self, folder: PathBuf) -> Result<(), Failed> {
        let open = self.app.borrow().tabs.open_again(&folder);
        if let Some(open) = open {
            return match open {
                Ok(again) if again.reload => self.try_reload_tab(again.id, &folder),
                Ok(again) => {
                    self.update(move |ui, app| app.show_open_tab(ui, again.index));
                    Ok(())
                }
                Err(e) => Err(Failed::new(
                    format!("Could not check project.json in {}", folder.display()),
                    e,
                )),
            };
        }
        let drafts = self.app.borrow().drafts_dir();
        match tabs::open_project(&folder, drafts.as_deref()) {
            Ok((file, project)) => self.try_load(file, project, "Opened"),
            Err(e) => {
                let failed = Failed::new(format!("Could not open {}", folder.display()), e);
                self.update(move |_, app| app.forget_folder(&folder));
                Err(failed)
            }
        }
    }

    /// Read tab `id`'s Project again from `folder` (see [`Ctx::try_open_folder`]). If that fails
    /// the tab stays as it is.
    fn try_reload_tab(&self, id: u64, folder: &Path) -> Result<(), Failed> {
        let drafts = self.app.borrow().drafts_dir();
        let session = tabs::open_project(folder, drafts.as_deref())
            .and_then(|(file, project)| Session::new(file, project))
            .map_err(|e| Failed::new(format!("Could not reload {}", folder.display()), e))?;
        self.update(move |ui, app| app.reload_tab(ui, id, session));
        Ok(())
    }

    /// Open Recent ▸ entry `index`.
    fn open_recent(&self, index: usize) {
        self.commit_fields();
        let Some(folder) = self.app.borrow().settings.recent.get(index).cloned() else {
            return;
        };
        self.open_folder(folder);
    }

    /// Quit: ask about each Project with unsaved changes, then end the event loop.
    fn quit(&self) {
        if self.confirm_quit() {
            let _ = slint::quit_event_loop();
        }
    }

    /// Put a Project in a tab (see [`Ctx::try_load`]); a failure goes to the status line.
    fn load(&self, file: ProjectFile, project: Project, verb: &'static str) {
        self.report(self.try_load(file, project, verb));
    }

    /// Put a Project in a tab: decode its image, with a fresh History, view and selection.
    fn try_load(
        &self,
        file: ProjectFile,
        project: Project,
        verb: &'static str,
    ) -> Result<(), Failed> {
        let folder = file.folder().to_path_buf();
        match Session::new(file, project) {
            Ok(session) => {
                self.update(move |ui, app| {
                    app.place_session(ui, session, format!("{verb} {}.", folder.display()));
                });
                Ok(())
            }
            Err(e) => {
                let failed = Failed::new(
                    format!("Could not read the image of {}", folder.display()),
                    e,
                );
                self.update(move |_, app| app.forget_folder(&folder));
                Err(failed)
            }
        }
    }

    /// Save the active tab (see [`Ctx::save_tab`]). The tab is the one active when Save was
    /// pressed: another tab shown while a question is open is not saved in its place.
    fn save(&self) {
        self.commit_fields();
        // As in `update`: if the App is borrowed (a callback in progress), save right after.
        let id = match self.app.try_borrow() {
            Ok(app) => app.tab().id,
            Err(_) => {
                let c = self.clone();
                slint::Timer::single_shot(Duration::ZERO, move || c.save());
                return;
            }
        };
        self.save_tab(id);
    }

    /// Save tab `id`; when `project.json` changed on disk since it was opened or saved (an agent
    /// working on the folder, another digiplot window), ask before overwriting it. The first Save
    /// of a Draft asks for its name and place and moves it there (see [`Ctx::save_draft`]). True
    /// if the Project is saved (false: the user said no, or it failed, a Draft that moved but
    /// was not written included, and the message says why).
    fn save_tab(&self, id: u64) -> bool {
        let check = {
            let app = self.app.borrow();
            app.tabs
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| t.session.as_ref())
                .map(|s| {
                    (
                        s.file.changed_on_disk(),
                        s.folder().display().to_string(),
                        app.tabs.is_draft(s.folder()),
                        s.project().name.clone(),
                    )
                })
        };
        let Some((changed, folder, draft, name)) = check else {
            return false;
        };
        let overwrite = match changed {
            Ok(false) => false,
            Ok(true) if self.confirm_overwrite(&folder) => true,
            Ok(true) => {
                self.update(move |_, app| {
                    app.info(format!(
                        "Not saved: the Project files in {folder} (project.json or a figure.json) were changed by another program, and stay as they are. To see that version, close this tab (its changes would be lost) and open the Project again; or save again to overwrite it."
                    ))
                });
                return false;
            }
            Err(e) => {
                self.update(move |_, app| {
                    app.error(format!(
                        "Could not check the Project files in {folder}: {e}"
                    ))
                });
                return false;
            }
        };
        if draft {
            return self.save_draft(id, &name, overwrite);
        }
        self.update(move |_, app| app.save(id, overwrite));
        true
    }

    /// The first Save of the Draft in tab `id` (ADR 0009): a save dialog for the name and the
    /// place, starting in the default Project folder (Settings) when there is one, then the
    /// folder moves there. True if it did.
    fn save_draft(&self, id: u64, name: &str, overwrite: bool) -> bool {
        let start = self
            .app
            .borrow()
            .settings
            .default_folder
            .clone()
            .filter(|dir| dir.is_dir());
        let mut dialog = self
            .file_dialog("Save the Draft as a Project")
            .add_filter("digiplot Project folder", &["digiplot"])
            .set_file_name(format!("{name}.digiplot"));
        if let Some(dir) = start {
            dialog = dialog.set_directory(dir);
        }
        let Some(chosen) = dialog.save_file() else {
            self.update(|_, app| app.info("Not saved: the Project stays a Draft."));
            return false;
        };
        let Some((target, name)) = tabs::project_target(&chosen) else {
            self.update(|_, app| app.error("Not saved: that is not a name for a Project folder."));
            return false;
        };
        let saved = Rc::new(Cell::new(false));
        let seen = saved.clone();
        self.update(move |_, app| seen.set(app.save_draft(id, target, &name, overwrite)));
        saved.get()
    }

    /// The Trace button: confirm before replacing the Points of a non-empty Dataset, then trace.
    fn trace(&self, kind: TraceKind, n_text: &str, sampling: (digiplot_core::LineSampling, bool)) {
        let n = match state::parse_trace_n(n_text) {
            Ok(n) => n,
            Err(message) => {
                self.update(move |_, app| app.error(message));
                return;
            }
        };
        // The tab and the Dataset the button was pressed on: the question below may stay open
        // while another tab is shown, and the trace goes where it was asked.
        let (id, dataset, existing) = {
            let app = self.app.borrow();
            let tab = app.tab();
            let dataset = tab.selection.active;
            let existing = dataset
                .and_then(|d| app.figure()?.datasets.get(d))
                .map(|d| (d.name.clone(), d.points.len()));
            (tab.id, dataset, existing)
        };
        let replace = match existing {
            Some((name, points)) if points > 0 => {
                let mut dialog = MessageDialog::new()
                    .set_level(MessageLevel::Warning)
                    .set_title("Replace the Points?")
                    .set_description(format!(
                        "`{name}` has {points} Points. Tracing replaces them (Ctrl+Z brings them back). Replace?"
                    ))
                    .set_buttons(MessageButtons::YesNo);
                if let Some(ui) = self.ui.upgrade() {
                    dialog = dialog.set_parent(&ui.window().window_handle());
                }
                if dialog.show() != MessageDialogResult::Yes {
                    return;
                }
                true
            }
            _ => false,
        };
        self.update(move |_, app| app.auto_trace(id, dataset, kind, n, sampling, replace));
    }

    /// Ask whether to write over Project files (`project.json`, a `figure.json`) another program
    /// changed.
    fn confirm_overwrite(&self, folder: &str) -> bool {
        let mut dialog = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Project files changed on disk")
            .set_description(format!(
                "The Project files in {folder} (project.json or a figure.json) were changed by another program since you opened or last saved them (an agent working on the folder, or another digiplot window).\n\nOverwrite them with what this window shows? Their changes in the files would be lost. No leaves the files as they are and keeps this window's changes unsaved."
            ))
            .set_buttons(MessageButtons::YesNo);
        if let Some(ui) = self.ui.upgrade() {
            dialog = dialog.set_parent(&ui.window().window_handle());
        }
        dialog.show() == MessageDialogResult::Yes
    }

    /// `+`, File ▸ New tab.
    fn new_tab(&self) {
        self.commit_fields();
        self.update(|ui, app| app.new_tab(ui));
    }

    fn select_tab(&self, index: usize) {
        self.commit_fields();
        self.update(move |ui, app| app.select_tab(ui, index));
    }

    /// A click on row `row` of the Project panel's tree. A field typed in is committed first, to
    /// the Figure it was typed under, not the one the click shows.
    fn select_tree_row(&self, row: usize) {
        self.commit_fields();
        self.update(move |ui, app| app.select_tree_row(ui, row));
    }

    /// Close tab `index`; one with unsaved changes asks first, and stays open on No. A Draft
    /// asks Save, Keep draft or Discard (see [`Ctx::draft_answer`]).
    fn close_tab(&self, index: usize) {
        self.commit_fields();
        let target = {
            // As in `update`: if the App is borrowed (a callback in progress), close right after.
            let Ok(app) = self.app.try_borrow() else {
                let c = self.clone();
                slint::Timer::single_shot(Duration::ZERO, move || c.close_tab(index));
                return;
            };
            app.tabs
                .get(index)
                .map(|t| (t.id, app.tabs.close_ask(index)))
        };
        let Some((id, ask)) = target else {
            return;
        };
        match ask {
            CloseAsk::Nothing => {}
            CloseAsk::Discard(unsaved) => {
                if !self.ask_discard(&unsaved) {
                    return;
                }
            }
            CloseAsk::Draft(_) => {
                self.ask_drafts(vec![id], false);
                return;
            }
        }
        self.update(move |ui, app| app.close_tab(ui, id));
    }

    fn close_active_tab(&self) {
        let index = match self.app.try_borrow() {
            Ok(app) => app.tabs.active_index(),
            Err(_) => {
                let c = self.clone();
                slint::Timer::single_shot(Duration::ZERO, move || c.close_active_tab());
                return;
            }
        };
        self.close_tab(index);
    }

    /// At start: reopen the tabs of the last run, each read fresh from disk, with the active one
    /// shown again. A saved tab whose folder is gone (or no longer a Project) is skipped, with a
    /// notice. Call once, before the event loop runs: the Settings follow the tabs from here on.
    fn start_tabs(&self) {
        let (folders, active) = {
            let app = self.app.borrow();
            app.settings.tabs_to_reopen()
        };
        let drafts = self.app.borrow().drafts_dir();
        let restored = tabs::restore(&folders, active.as_deref(), drafts.as_deref());
        self.update(move |ui, app| {
            app.tabs = restored.tabs;
            app.set_drafts_dir();
            app.tabs_restored = true;
            app.show_active(ui);
            app.focus_canvas = true;
            // A skipped folder stays in the Recent Projects: its drive may only be unmounted.
            if let Some(notice) = tabs::skipped_notice(&restored.skipped) {
                app.error(notice);
            } else if app.session().is_some() && app.control_port.is_none() {
                app.info(format!(
                    "Reopened {} tab(s) of the last run.",
                    app.tabs.len()
                ));
            }
        });
    }

    /// Run one Control port request on the UI thread (see [`control::dispatch`]): change the
    /// Project through its History, refresh the window, and send the reply back. Never shows a
    /// dialog: what would need the user's consent is refused with a message for the agent.
    fn agent(&self, request: Request, reply: mpsc::Sender<Reply>) {
        let Some(ui) = self.ui.upgrade() else {
            let _ = reply.send(Reply::Error("the digiplot window is closed".into()));
            return;
        };
        // As in `update`: if the App is borrowed (a callback in progress), run right after.
        let Ok(mut app) = self.app.try_borrow_mut() else {
            let c = self.clone();
            slint::Timer::single_shot(Duration::ZERO, move || c.agent(request, reply));
            return;
        };
        let handled = control::dispatch(&mut app.tabs, request);
        app.after_agent(&ui, handled.change, handled.status);
        refresh(&ui, &mut app);
        let _ = reply.send(handled.reply);
    }
}

thread_local! {
    /// The window and its App, for the Control port's requests (run on the UI thread only).
    static AGENT_CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) };
}

/// The Control port's handler, called on its listener thread: hand the request to the UI thread
/// and wait for its reply. `hello` is answered here, so a client can connect while the UI thread
/// is busy (a dialog is open).
fn on_ui_thread(request: Request) -> Reply {
    if request == Request::Hello {
        return Reply::Hello(Hello::this());
    }
    let (tx, rx) = mpsc::channel();
    let posted =
        slint::invoke_from_event_loop(move || match AGENT_CTX.with(|c| c.borrow().clone()) {
            Some(ctx) => ctx.agent(request, tx),
            None => {
                let _ = tx.send(Reply::Error("the digiplot window is not ready".into()));
            }
        });
    if let Err(e) = posted {
        return Reply::Error(format!("the digiplot window is closing ({e})"));
    }
    rx.recv().unwrap_or_else(|_| {
        Reply::Error("the digiplot window is closing: the request was not run".into())
    })
}

/// Listen on the Control port (127.0.0.1 only) for `digiplot-mcp --connect`.
fn start_control(ctx: &Ctx, port: u16) {
    match digiplot_core::control::bind(port) {
        Ok(listener) => {
            AGENT_CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
            digiplot_core::control::serve(listener, on_ui_thread);
            ctx.update(move |_, app| {
                app.control_port = Some(port);
                app.info(format!(
                    "Control port 127.0.0.1:{port} open: an agent can drive this window with `digiplot-mcp --connect {port}`. Open an image or a Project to start."
                ));
            });
        }
        Err(e) => ctx.update(move |_, app| {
            app.error(format!(
                "Could not open the Control port {port}: {e}. Is another digiplot using it? Start with --control <another port>."
            ))
        }),
    }
}

/// Why a Project could not be opened or created: what was tried, and the reason alone (for the
/// one-line list of an import).
struct Failed {
    what: String,
    reason: String,
}

impl Failed {
    fn new(what: String, reason: impl Display) -> Self {
        Self {
            what,
            reason: reason.to_string(),
        }
    }

    /// The whole sentence, for the status line.
    fn message(&self) -> String {
        if self.what.is_empty() {
            self.reason.clone()
        } else {
            format!("{}: {}", self.what, self.reason)
        }
    }
}

/// The last component of a path, for lists of what was dropped.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// True if `folder` is a real folder (not a link) strictly inside `drafts` once every `..` and
/// link is resolved: the only kind of folder a Discard deletes.
fn is_real_draft_folder(folder: &Path, drafts: &Path) -> bool {
    let is_dir = std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir());
    let (Ok(real), Ok(real_drafts)) =
        (std::fs::canonicalize(folder), std::fs::canonicalize(drafts))
    else {
        return false;
    };
    is_dir && real != real_drafts && real.starts_with(&real_drafts)
}

/// The question the dialog asks about a Draft: what it is, and what each button does.
fn draft_question(draft: &Unsaved, quit: bool, unwritten: Option<&str>) -> String {
    if let Some(why) = unwritten {
        return format!(
            "{why}

Keeping the Draft would lose them. Save… asks for a name and a place and moves it there, writing what the window shows; Cancel keeps the tab open."
        );
    }
    let keep = if quit {
        "Keep draft leaves it as it is: it opens again at the next start."
    } else {
        "Keep draft closes the tab and leaves it in the Recent Projects."
    };
    format!(
        "{} is a Draft, written automatically in {}.\n\nSave… asks for a name and a place and moves it there. {keep} Discard deletes it.",
        draft.name,
        draft.folder.display()
    )
}

/// The status line after an import: what failed, once, with how many were opened. `None` when
/// nothing failed and at most one Project was opened (that one's own message stands). The flag is
/// true for an error. For example "2 opened; not opened: a.png (...); notes.txt (...)."
fn import_summary(opened: usize, problems: &[String]) -> Option<(String, bool)> {
    count_summary(opened, "opened", problems)
}

/// [`import_summary`] for any verb: "2 added; not added: a.png (...)."
fn count_summary(done: usize, verb: &str, problems: &[String]) -> Option<(String, bool)> {
    if problems.is_empty() {
        return (done > 1).then(|| (format!("{done} {verb}."), false));
    }
    let done = if done > 0 {
        format!("{done} {verb}; ")
    } else {
        String::new()
    };
    Some((format!("{done}not {verb}: {}.", problems.join("; ")), true))
}

/// What the clipboard holds that digiplot can use.
enum Pasted {
    Image(RgbaImage),
    /// Files copied in the file manager: handled as if dropped.
    Files(Vec<PathBuf>),
}

/// The image on the clipboard (Slint's clipboard is text only, hence `arboard`), else the files
/// copied there, or what to tell the user.
fn clipboard_content() -> Result<Pasted, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Could not open the clipboard: {e}"))?;
    match clipboard.get_image() {
        Ok(data) => rgba_from_clipboard(data.width, data.height, data.bytes.into_owned())
            .map(Pasted::Image)
            .ok_or_else(|| "The image on the clipboard could not be read.".to_string()),
        Err(arboard::Error::ContentNotAvailable) => match clipboard.get().file_list() {
            Ok(files) if !files.is_empty() => Ok(Pasted::Files(files)),
            _ => Err(
                "The clipboard holds no image: copy an image (or take a screenshot), then paste."
                    .into(),
            ),
        },
        Err(e) => Err(format!("Could not read the image on the clipboard: {e}")),
    }
}

/// The clipboard's RGBA bytes as an image, `None` if they do not fit `width` x `height` (or are
/// empty). A figure is opaque: when every pixel is fully transparent, the source did not set the
/// alpha channel (some programs leave it zero), so the pixels are made opaque.
fn rgba_from_clipboard(width: usize, height: usize, mut bytes: Vec<u8>) -> Option<RgbaImage> {
    if width == 0 || height == 0 {
        return None;
    }
    if bytes.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
        bytes
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|px| px[3] = 255);
    }
    RgbaImage::from_raw(
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
        bytes,
    )
}

/// Seconds since 1970-01-01 UTC (0 if the clock is before that).
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The window waits this long after a dropped file before it acts, to gather the others of the
/// same drop (winit reports a drop one file at a time).
const DROP_BATCH_DELAY: Duration = Duration::from_millis(60);

/// Receive the files dropped on the window (Slint does not pass the OS's file drops on, so they
/// are read from winit's window events): the files of one drop are gathered, then handed to
/// [`Ctx::import`]. While files are held over the window the Start page's drop zone lights up.
fn accept_drops(ui: &AppWindow, ctx: &Ctx) {
    let pending: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
    let weak = ui.as_weak();
    let ctx = ctx.clone();
    let hover = move |on: bool| {
        if let Some(ui) = weak.upgrade() {
            ui.set_drop_hover(on);
        }
    };
    ui.window().on_winit_window_event(move |_, event| {
        match event {
            winit::event::WindowEvent::HoveredFile(_) => hover(true),
            winit::event::WindowEvent::HoveredFileCancelled => hover(false),
            winit::event::WindowEvent::DroppedFile(path) => {
                hover(false);
                let first = {
                    let mut paths = pending.borrow_mut();
                    paths.push(path.clone());
                    paths.len() == 1
                };
                if first {
                    let pending = pending.clone();
                    let ctx = ctx.clone();
                    slint::Timer::single_shot(DROP_BATCH_DELAY, move || {
                        let paths = std::mem::take(&mut *pending.borrow_mut());
                        ctx.import(paths);
                    });
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

fn choices(field: MetaField) -> ModelRc<SharedString> {
    let items: Vec<SharedString> = field.choices().into_iter().map(Into::into).collect();
    ModelRc::new(VecModel::from(items))
}

fn connect(ui: &AppWindow, ctx: &Ctx) {
    let c = ctx.clone();
    ui.on_open_image(move || c.open_image());
    let c = ctx.clone();
    ui.on_open_project(move || c.open_project());
    let c = ctx.clone();
    ui.on_open_project_file(move || c.open_project_file());
    let c = ctx.clone();
    ui.on_save_project_file(move || c.save_project_file());
    let c = ctx.clone();
    ui.on_paste_image(move || c.paste_image());
    let c = ctx.clone();
    ui.on_tab_new(move || c.new_tab());
    let c = ctx.clone();
    ui.on_tab_select(move |index| {
        if let Ok(index) = usize::try_from(index) {
            c.select_tab(index);
        }
    });
    let c = ctx.clone();
    ui.on_tab_close(move |index| {
        if let Ok(index) = usize::try_from(index) {
            c.close_tab(index);
        }
    });
    let c = ctx.clone();
    ui.on_tab_close_active(move || c.close_active_tab());
    let c = ctx.clone();
    ui.on_draft_answer(move |answer| c.draft_answer(DraftAnswer::from_index(answer)));
    let c = ctx.clone();
    // The strip's width changed: `push` lays the tabs out again.
    ui.on_tab_strip_resized(move || c.update(|_, _| {}));
    let c = ctx.clone();
    ui.on_open_recent(move |index| c.open_recent(usize::try_from(index).unwrap_or(usize::MAX)));
    let c = ctx.clone();
    ui.on_clear_recent(move || c.update(|_, app| app.clear_recent()));
    let c = ctx.clone();
    ui.on_set_default_loupe_factor(move |factor| {
        if let Some(factor) = u8::try_from(factor)
            .ok()
            .filter(|f| LOUPE_FACTORS.contains(f))
        {
            c.update(move |_, app| app.set_default_loupe_factor(factor));
        }
    });
    let c = ctx.clone();
    ui.on_set_default_loupe_always(move |on| {
        c.update(move |_, app| app.set_default_loupe_always(on))
    });
    let c = ctx.clone();
    ui.on_set_reopen_tabs(move |on| c.update(move |_, app| app.set_reopen_tabs(on)));
    let c = ctx.clone();
    ui.on_settings_choose_folder(move || c.choose_default_folder());
    let c = ctx.clone();
    ui.on_settings_clear_folder(move || c.update(|_, app| app.set_default_folder(None)));
    let c = ctx.clone();
    ui.on_settings_marker_size(move |index| {
        if let Some(size) = MarkerSize::from_index(index) {
            c.update(move |_, app| app.set_marker_size(size));
        }
    });
    let c = ctx.clone();
    ui.on_settings_theme(move |index| {
        if let Some(theme) = ThemeSetting::from_index(index) {
            c.update(move |_, app| app.set_theme(theme));
        }
    });
    let c = ctx.clone();
    ui.on_quit(move || c.quit());
    let c = ctx.clone();
    ui.on_save_project(move || c.save());
    let c = ctx.clone();
    ui.on_undo(move || c.history_step(true));
    let c = ctx.clone();
    ui.on_redo(move || c.history_step(false));
    let c = ctx.clone();
    ui.on_set_mode(move |mode| c.update(move |ui, app| app.set_mode(ui, state_mode(mode))));
    let c = ctx.clone();
    ui.on_clear_crop(move || c.update(|ui, app| app.clear_crop(ui)));
    let c = ctx.clone();
    ui.on_brush_choose(move |index| c.update(move |ui, app| app.set_brush(ui, index)));
    let c = ctx.clone();
    ui.on_brush_radius_set(move |value| {
        c.update(move |_, app| app.set_brush_radius(f64::from(value)))
    });
    let c = ctx.clone();
    ui.on_clear_zones(move || c.update(|_, app| app.clear_zones()));
    let c = ctx.clone();
    ui.on_clear_points(move || c.update(|_, app| app.clear_points()));
    let c = ctx.clone();
    ui.on_markers_view_set(move |on| c.update(move |_, app| app.set_markers_view(on)));
    let c = ctx.clone();
    ui.on_marker_detect(move || c.update(|_, app| app.detect_markers()));
    let c = ctx.clone();
    ui.on_markers_add_points(move || c.update(|_, app| app.markers_to_points()));
    let c = ctx.clone();
    ui.on_marker_remove(move || c.update(|_, app| app.remove_markers()));
    let c = ctx.clone();
    ui.on_marker_select(move |i, ctrl| {
        if let Ok(i) = usize::try_from(i) {
            c.update(move |ui, app| {
                let viewport = (
                    f64::from(ui.get_canvas_width()),
                    f64::from(ui.get_canvas_height()),
                );
                app.select_marker_row(i, ctrl, viewport);
            });
        }
    });
    let c = ctx.clone();
    ui.on_fit_view(move || {
        c.update(|ui, app| {
            if let Some(s) = app.session_mut() {
                fit(ui, s);
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_resized(move || {
        c.update(|ui, app| {
            if let Some(s) = app.session_mut() {
                s.view.set_viewport(
                    f64::from(ui.get_canvas_width()),
                    f64::from(ui.get_canvas_height()),
                );
                if s.auto_fit {
                    s.view.fit();
                }
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_drag_start(move |pan, button, x, y, ctrl, shift| {
        c.update(move |ui, app| {
            app.drag_start(ui, pan, button, (f64::from(x), f64::from(y)), ctrl, shift)
        })
    });
    let c = ctx.clone();
    ui.on_report_bug(move || {
        c.update(|_, app| {
            let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
            let url = state::report_url(env!("CARGO_PKG_VERSION"), &os, app.last_error.as_deref());
            if let Err(e) = open_url(&url) {
                app.error(format!("Could not open the browser: {e}"));
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_moved(move |x, y, alt| {
        c.update(move |_, app| app.pointer_moved((f64::from(x), f64::from(y)), alt))
    });
    let c = ctx.clone();
    ui.on_canvas_alt_changed(move |alt| c.update(move |_, app| app.hover_alt = alt));
    let c = ctx.clone();
    ui.on_canvas_drag_end(move |button, x, y, alt| {
        c.update(move |ui, app| app.drag_end(ui, button, (f64::from(x), f64::from(y)), alt))
    });
    let c = ctx.clone();
    ui.on_canvas_drag_cancel(move || c.update(|_, app| app.tab_mut().drag = Drag::None));
    let c = ctx.clone();
    ui.on_canvas_left(move || {
        c.update(|_, app| {
            app.cursor = None;
            app.pointer = None;
        })
    });
    let c = ctx.clone();
    ui.on_canvas_wheel(move |x, y, delta| {
        c.update(move |_, app| {
            if let Some(s) = app.session_mut() {
                s.view
                    .zoom_at(f64::from(x), f64::from(y), wheel_factor(f64::from(delta)));
                s.auto_fit = false;
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_escape(move || c.update(|ui, app| app.escape(ui)));
    let c = ctx.clone();
    ui.on_canvas_nudge(move |dx, dy, shift| c.update(move |_, app| app.nudge(dx, dy, shift)));
    let c = ctx.clone();
    ui.on_canvas_key(move |text, ctrl, shift| {
        let Some(command) = state::shortcut(&text, ctrl, shift) else {
            return false;
        };
        match command {
            // Saving may ask the user (project.json changed on disk): not inside `update`.
            Command::Save => c.save(),
            Command::NewTab => c.new_tab(),
            Command::CloseTab => c.close_active_tab(),
            Command::Paste => c.paste_image(),
            Command::Undo => c.history_step(true),
            Command::Redo => c.history_step(false),
            Command::Delete => c.update(|_, app| app.delete_selected()),
        }
        true
    });

    let c = ctx.clone();
    ui.on_loupe_set_factor(move |factor| {
        if let Some(factor) = u8::try_from(factor)
            .ok()
            .filter(|f| LOUPE_FACTORS.contains(f))
        {
            c.update(move |_, app| app.loupe_factor = factor);
        }
    });
    let c = ctx.clone();
    ui.on_side_panel_click(move |index| c.update(move |_, app| app.side_panel_click(index)));
    let c = ctx.clone();
    ui.on_loupe_set_always(move |on| c.update(move |_, app| app.loupe_always = on));
    let c = ctx.clone();
    ui.on_snap_set(move |on| c.update(move |_, app| app.set_snap(on)));
    let c = ctx.clone();
    ui.on_snap_option_set(move |option, on| {
        c.update(move |_, app| app.set_snap_option(option, on))
    });

    let c = ctx.clone();
    ui.on_cal_apply(move |x1, x2, y1, y2| {
        let texts = [x1, x2, y1, y2].map(String::from);
        c.update(move |_, app| app.apply_calibration(texts));
    });
    let c = ctx.clone();
    ui.on_cal_recalibrate(move || c.update(|ui, app| app.recalibrate(ui)));
    let c = ctx.clone();
    ui.on_cal_scale(move |x_axis, log| c.update(move |_, app| app.set_scale(x_axis, log)));
    let c = ctx.clone();
    ui.on_cal_rotation(move |on| c.update(move |_, app| app.set_rotation_correction(on)));
    let c = ctx.clone();
    ui.on_cal_shared_origin(move |on| c.update(move |_, app| app.set_shared_origin(on)));
    let c = ctx.clone();
    ui.on_dataset_select(move |i| {
        if let Ok(i) = usize::try_from(i) {
            c.update(move |_, app| app.select_dataset(i));
        }
    });
    let c = ctx.clone();
    ui.on_tree_select(move |row| {
        if let Ok(row) = usize::try_from(row) {
            c.select_tree_row(row);
        }
    });
    let c = ctx.clone();
    ui.on_dataset_add(move |name| c.update(move |_, app| app.add_dataset(&name)));
    let c = ctx.clone();
    ui.on_dataset_rename(move |name| c.update(move |_, app| app.rename_dataset(&name)));
    let c = ctx.clone();
    ui.on_trace_metric_set(move |index| {
        c.update(move |_, app| app.set_trace_metric(state::metric_from_index(index)))
    });
    let c = ctx.clone();
    ui.on_trace_tolerance_set(move |value| {
        c.update(move |_, app| app.set_trace_tolerance(f64::from(value)))
    });
    let c = ctx.clone();
    ui.on_settings_set_trace_metric(move |index| {
        c.update(move |_, app| app.set_default_trace_metric(state::metric_from_index(index)))
    });
    let c = ctx.clone();
    ui.on_settings_set_trace_tolerance(move |value| {
        c.update(move |_, app| app.set_default_trace_tolerance(f64::from(value)))
    });
    let c = ctx.clone();
    ui.on_settings_set_trace_kind(move |index| {
        c.update(move |_, app| app.set_default_trace_kind(state::trace_kind(index)))
    });
    let c = ctx.clone();
    ui.on_settings_set_trace_n(move |text| c.update(move |_, app| app.set_default_trace_n(&text)));
    let c = ctx.clone();
    ui.on_trace(move |kind, n, sampling, follow_hidden| {
        c.trace(
            state::trace_kind(kind),
            &n,
            (state::line_sampling(sampling), follow_hidden),
        )
    });
    let c = ctx.clone();
    ui.on_settings_set_trace_sampling(move |index| {
        c.update(move |_, app| app.set_default_trace_sampling(state::line_sampling(index)))
    });
    let c = ctx.clone();
    ui.on_settings_set_trace_follow_hidden(move |on| {
        c.update(move |_, app| app.set_default_trace_follow_hidden(on))
    });
    let c = ctx.clone();
    ui.on_dataset_delete(move || c.update(|_, app| app.delete_dataset()));
    let c = ctx.clone();
    ui.on_colour_preset(move |i| {
        if let Ok(i) = usize::try_from(i) {
            c.update(move |_, app| app.colour_preset(i));
        }
    });
    let c = ctx.clone();
    ui.on_colour_image(move |i| {
        if let Ok(i) = usize::try_from(i) {
            c.update(move |_, app| app.colour_image(i));
        }
    });
    let c = ctx.clone();
    ui.on_colour_hex_commit(move |text| c.update(move |_, app| app.commit_colour_hex(&text)));
    let c = ctx.clone();
    ui.on_eyedropper(move || c.update(|_, app| app.arm_eyedropper()));
    let c = ctx.clone();
    ui.on_point_select(move |i| {
        if let Ok(i) = usize::try_from(i) {
            c.update(move |_, app| app.select_point(i));
        }
    });
    let c = ctx.clone();
    ui.on_point_delete(move || c.update(|_, app| app.delete_selected()));
    let c = ctx.clone();
    let owner = ctx.app.borrow().fields_owner.clone();
    ui.on_meta_commit(move |field, text| {
        // The tab the fields showed when this was typed: read now, not when the update runs.
        let owner = owner.get();
        c.update(move |_, app| app.commit_metadata(owner, &field, &text))
    });
    let c = ctx.clone();
    ui.on_cal_values_edited(move |x1, x2, y1, y2| {
        let texts = [x1, x2, y1, y2].map(String::from);
        c.update(move |_, app| app.cal_values_edited(texts));
    });
    let c = ctx.clone();
    ui.on_export_json(move || c.update(|_, app| app.export_json()));
    let c = ctx.clone();
    ui.on_export_overlay(move || c.update(|_, app| app.export_overlay()));
    let c = ctx.clone();
    ui.on_export_csv(move || c.update(|_, app| app.export_csv()));
    let c = ctx.clone();
    ui.on_csv_layout_set(move |index| {
        if let Some(layout) = CsvLayoutSetting::from_index(index) {
            c.update(move |_, app| app.set_csv_layout(layout));
        }
    });
    let c = ctx.clone();
    ui.on_export_all(move || c.export_all());
    let c = ctx.clone();
    ui.on_export_to_open(move || {
        // A Figure name typed in the Metadata panel is the default name: commit it first.
        c.commit_fields();
        c.update(|ui, app| app.open_export_to(ui));
    });
    let c = ctx.clone();
    ui.on_export_to_browse(move || c.export_to_browse());
    let c = ctx.clone();
    ui.on_export_to_run(move |folder, name, json, csv, overlay, overwrite| {
        let (folder, name) = (folder.to_string(), name.to_string());
        let formats = ExportFormats { json, csv, overlay };
        c.update(move |ui, app| app.export_to(ui, &folder, &name, formats, overwrite));
    });
    let c = ctx.clone();
    ui.on_open_figure_folder(move || c.update(|_, app| app.open_figure_folder()));
    let c = ctx.clone();
    ui.on_open_export_folder(move || c.update(|_, app| app.open_export_folder()));
    let c = ctx.clone();
    ui.on_add_figure_image(move || c.add_figure_from_image());
    let c = ctx.clone();
    ui.on_add_figure_clipboard(move || c.add_figure_from_clipboard());
    let c = ctx.clone();
    ui.on_figure_rename(move |name| c.rename_figure(name.to_string()));
    let c = ctx.clone();
    ui.on_figure_remove(move || c.remove_figure());
    let c = ctx.clone();
    let owner = ctx.app.borrow().fields_owner.clone();
    ui.on_shared_commit(move |field, text| {
        // The tab the fields showed when this was typed: read now, not when the update runs.
        c.commit_shared(owner.get(), field.to_string(), text.to_string())
    });
    let c = ctx.clone();
    ui.on_command_copied(move || {
        c.update(|_, app| app.info("The literarthur digitise command is in the clipboard."))
    });

    let c = ctx.clone();
    ui.window().on_close_requested(move || {
        if c.confirm_quit() {
            CloseRequestResponse::HideWindow
        } else {
            CloseRequestResponse::KeepWindowShown
        }
    });
    accept_drops(ui, ctx);
}

fn main() -> Result<(), slint::PlatformError> {
    let command_line = control::parse_command_line(std::env::args_os().skip(1));
    let ui = AppWindow::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_shortcut_rows(ModelRc::new(VecModel::from(
        state::SHORTCUT_HELP
            .iter()
            .map(|h| ShortcutItem {
                keys: h.keys.into(),
                action: h.action.into(),
            })
            .collect::<Vec<_>>(),
    )));
    ui.set_loupe_size(LOUPE_SIZE as f32);
    ui.set_source_choices(choices(MetaField::Source));
    ui.set_type_choices(choices(MetaField::RecordType));
    ui.set_x_choices(choices(MetaField::XCondition));
    let presets: Vec<Color> = state::PRESET_COLOURS
        .iter()
        .copied()
        .map(rgb_color)
        .collect();
    ui.set_colour_presets(ModelRc::new(VecModel::from(presets)));
    let config_dir = settings::config_dir();
    let settings = config_dir
        .as_deref()
        .map(Settings::load)
        .unwrap_or_default();
    let app = App::new(settings, config_dir);
    app.models.attach(&ui);
    let ctx = Ctx {
        ui: ui.as_weak(),
        app: Rc::new(RefCell::new(app)),
    };
    connect(&ui, &ctx);
    ctx.update(|_, app| app.info("Open an image (PNG or JPEG) or a Project to start."));

    let command_line = command_line.unwrap_or_else(|e| {
        // Release builds have no console: the status line says it.
        eprintln!("digiplot: {e}");
        ctx.update(move |_, app| app.error(format!("Command line: {e}")));
        control::CommandLine::default()
    });
    if let Some(port) = command_line.control {
        start_control(&ctx, port);
    }
    // The tabs of the last run first (an agent's request waits for the event loop, so it finds
    // them), then the Project of the command line, in a tab of its own.
    ctx.start_tabs();
    if let Some(folder) = command_line.folder {
        let c = ctx.clone();
        // After the event loop starts, so the canvas has its size for the first fit.
        slint::Timer::single_shot(Duration::ZERO, move || c.open_folder(folder));
    }
    ui.run()
}

/// Open `url` in the default browser. No shell parses it (a `&` in the URL is safe).
fn open_url(url: &str) -> std::io::Result<()> {
    use std::process::Command;
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use digiplot_core::ProjectError;

    /// The body of the Toolbar's `IconButton { .. }` whose tooltip starts with `tip`.
    fn toolbar_button(tip: &str) -> &'static str {
        let slint = include_str!("../ui/app.slint");
        let start = slint
            .find(&format!("tip: \"{tip}"))
            .unwrap_or_else(|| panic!("the Toolbar has no button \"{tip}\""));
        let body = &slint[start..];
        &body[..body.find("hover(").expect("a button reports its hover")]
    }

    /// The Toolbar's Save button runs what Ctrl+S runs: both reach `Ctx::save`, through the
    /// `save-project` callback and the `Command::Save` of the canvas's key handler.
    #[test]
    fn the_toolbar_save_runs_the_ctrl_s_action() {
        assert_eq!(state::shortcut("s", true, false), Some(Command::Save));
        assert!(toolbar_button("Save (Ctrl+S)").contains("root.save-project();"));
        // Not asserted as one literal: this test's own text is part of the source it reads.
        let main = include_str!("main.rs");
        for wiring in [
            concat!("ui.on_save_project(move || c.", "save());"),
            concat!("Command::Save => c.", "save(),"),
        ] {
            assert_eq!(main.matches(wiring).count(), 1, "{wiring}");
        }
    }

    /// The Toolbar's Snap popup greys out Grid, Lines and Markers while Snap is off (their boxes
    /// are enabled by `root.snap`), and turning Snap off keeps the three options as they were.
    #[test]
    fn snap_off_disables_the_grid_lines_and_markers_boxes() {
        let slint = include_str!("../ui/app.slint");
        let popup = &slint[slint.find("snap-popup := PopupWindow").unwrap()..];
        let popup = &popup[..popup.find("ToolbarSeparator").unwrap()];
        for name in ["Grid", "Lines", "Markers"] {
            let at = popup.find(&format!("text: \"{name}\";")).unwrap();
            let check = &popup[at..];
            let check = &check[..check.find('}').unwrap()];
            assert!(check.contains("enabled: root.snap;"), "{name}");
        }
        // The magnet toggles Snap, and the options are still the stored ones with Snap off.
        assert!(toolbar_button("Snap: ").contains("root.snap-set(!root.snap);"));
        let mut app = App::new(Settings::default(), None);
        app.set_snap_option(0, false);
        app.set_snap_option(1, true);
        app.set_snap_option(2, false);
        app.set_snap(true);
        app.set_snap(false);
        assert!(!app.settings.snap);
        let options = app.snap_options();
        assert!(!options.grid && options.lines && !options.markers);
    }

    /// The side toolbar's items send their index (app.slint), and the window shows the panel
    /// whose index `side_panel_index` returns: a click on each index shows that very panel, a
    /// second one collapses it. A shift of the indexes in only one of the two would fail here.
    #[test]
    fn a_click_on_each_side_index_shows_that_panel() {
        let mut app = App::new(Settings::default(), None);
        let order = [
            (SidePanel::Project, "Project"),
            (SidePanel::Figure, "Figure"),
            (SidePanel::Calibration, "Calibration"),
            (SidePanel::Datasets, "Datasets"),
            (SidePanel::Metadata, "Metadata"),
            (SidePanel::Export, "Export"),
        ];
        // Each SideItem of the window sends its panel's index and is active on it.
        let slint = include_str!("../ui/app.slint");
        for (panel, name) in order {
            let item = &slint[slint.find(&format!("name: \"{name}\";")).unwrap()..];
            let item = &item[..item.find("focus-canvas").unwrap()];
            let n = panel.index();
            assert!(
                item.contains(&format!("active: root.side-panel == {n};")),
                "{name}"
            );
            assert!(
                item.contains(&format!("root.side-panel-click({n});")),
                "{name}"
            );
            assert!(
                slint.contains(&format!("visible: root.side-panel == {n};")),
                "{name}"
            );
        }
        assert_eq!(
            state::side_panel_index(app.side_panel),
            2,
            "startup is Calibration"
        );
        for (index, (panel, _)) in order.into_iter().enumerate() {
            let index = index as i32;
            app.side_panel_click(index);
            assert_eq!(app.side_panel, Some(panel));
            assert_eq!(state::side_panel_index(app.side_panel), index);
            app.side_panel_click(index);
            assert_eq!(app.side_panel, None);
            assert_eq!(state::side_panel_index(app.side_panel), -1);
        }
        // An index no item has changes nothing.
        app.side_panel_click(6);
        assert_eq!(app.side_panel, None);
    }

    #[test]
    fn an_import_reports_its_failures_once() {
        let failed = vec![
            "a.png (already exists)".to_string(),
            "notes.txt (unsupported)".to_string(),
        ];
        assert_eq!(
            import_summary(2, &failed),
            Some((
                "2 opened; not opened: a.png (already exists); notes.txt (unsupported).".into(),
                true
            ))
        );
        assert_eq!(
            import_summary(0, &failed[1..]),
            Some(("not opened: notes.txt (unsupported).".into(), true))
        );
        // Without a failure, one Project says "Opened ..." itself; several are counted.
        assert_eq!(import_summary(1, &[]), None);
        assert_eq!(import_summary(0, &[]), None);
        assert_eq!(import_summary(3, &[]), Some(("3 opened.".into(), false)));
    }

    #[test]
    fn a_failure_reads_as_one_sentence() {
        assert_eq!(
            Failed::new("Could not open x".into(), "no project.json").message(),
            "Could not open x: no project.json"
        );
        assert_eq!(
            Failed::new(String::new(), "unsupported").message(),
            "unsupported"
        );
    }

    #[test]
    fn clipboard_pixels_become_an_image() {
        let bytes = vec![10, 20, 30, 255, 40, 50, 60, 128];
        let image = rgba_from_clipboard(2, 1, bytes.clone()).unwrap();
        assert_eq!(image.dimensions(), (2, 1));
        assert_eq!(image.into_raw(), bytes);
        // The size must fit the bytes, and an empty image is none.
        assert!(rgba_from_clipboard(3, 1, bytes.clone()).is_none());
        assert!(rgba_from_clipboard(0, 0, Vec::new()).is_none());
        assert!(rgba_from_clipboard(2, 0, bytes).is_none());
    }

    #[test]
    fn clipboard_pixels_without_alpha_are_made_opaque() {
        let image = rgba_from_clipboard(2, 1, vec![1, 2, 3, 0, 4, 5, 6, 0]).unwrap();
        assert_eq!(image.into_raw(), vec![1, 2, 3, 255, 4, 5, 6, 255]);
        // One visible pixel is real transparency: kept.
        let image = rgba_from_clipboard(2, 1, vec![1, 2, 3, 0, 4, 5, 6, 9]).unwrap();
        assert_eq!(image.into_raw(), vec![1, 2, 3, 0, 4, 5, 6, 9]);
    }

    /// The body of the window's `commit-fields` function.
    fn commit_fields_body() -> &'static str {
        let slint = include_str!("../ui/app.slint");
        let start = slint
            .find("public function commit-fields()")
            .expect("app.slint has commit-fields");
        let body = &slint[start..];
        &body[..body
            .find(
                "
    }",
            )
            .expect("commit-fields ends")]
    }

    #[test]
    fn commit_fields_commits_every_field_that_commits_when_it_loses_the_focus() {
        let body = commit_fields_body();
        // Every Metadata text field, with the property its row is bound to.
        for field in MetaField::TEXT {
            let key = field.key();
            let call = format!("root.meta-commit(\"{key}\", root.meta-{key});");
            assert!(body.contains(&call), "commit-fields lacks {call}");
        }
        // The Shared metadata text fields of the Project panel, too.
        for field in SHARED_TEXT {
            let key = field.key();
            let call = format!("root.shared-commit(\"{key}\", root.shared-{key});");
            assert!(body.contains(&call), "commit-fields lacks {call}");
        }
        // The Dataset colour field commits on focus loss too.
        assert!(body.contains("root.colour-hex-commit(root.colour-hex);"));
        // And no Metadata row that commits text on focus loss is missing from the list: each
        // FieldRow in the window is one of the text fields.
        let slint = include_str!("../ui/app.slint");
        let rows: Vec<&str> = slint
            .lines()
            .filter_map(|l| l.trim().strip_prefix("commit(t) => { root.meta-commit(\""))
            .filter_map(|l| l.split('"').next())
            .collect();
        let text_keys: Vec<&str> = MetaField::TEXT.iter().map(|f| f.key()).collect();
        assert_eq!(rows, text_keys, "FieldRows and MetaField::TEXT differ");
        let shared_rows: Vec<&str> = slint
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix("commit(t) => { root.shared-commit(\"")
            })
            .filter_map(|l| l.split('"').next())
            .collect();
        let shared_keys: Vec<&str> = SHARED_TEXT.iter().map(|f| f.key()).collect();
        assert_eq!(shared_rows, shared_keys, "FieldRows and SHARED_TEXT differ");
    }

    /// An App with one tab on a Project of one Figure, `a` (an 8 x 6 image).
    fn app_with_project(dir: &Path) -> App {
        let image = dir.join("a.png");
        image_file(&image, 8, 6);
        let (file, project) = ProjectFile::create(&image, dir).unwrap();
        let mut app = App::new(Settings::default(), None);
        app.tabs = tabs::Tabs::from_sessions(vec![Session::new(file, project).unwrap()], None);
        app
    }

    /// An App in Pick mode on a 40 x 40 white figure with a red disk (radius 5) centred on pixel
    /// (20, 20) and a red 2 pixel line along rows 34 and 35, and an active Dataset of that red. The view is at zoom 1.
    fn app_with_red_marker(dir: &Path) -> App {
        let image = dir.join("m.png");
        let mut raw = Vec::new();
        for y in 0..40 {
            for x in 0..40 {
                let (dx, dy) = (x as f64 - 19.5, y as f64 - 19.5);
                let red = dx * dx + dy * dy <= 25.0 || y == 34 || y == 35;
                raw.extend_from_slice(if red {
                    &[255, 0, 0, 255]
                } else {
                    &[255, 255, 255, 255]
                });
            }
        }
        let img = RgbaImage::from_raw(40, 40, raw).unwrap();
        img.save(&image).unwrap();
        let (file, project) = ProjectFile::create(&image, dir).unwrap();
        let mut app = App::new(Settings::default(), None);
        app.tabs = tabs::Tabs::from_sessions(vec![Session::new(file, project).unwrap()], None);
        let d = app
            .edit(|p| {
                let d = p.add_dataset("red")?;
                p.set_dataset_colour(d, [255, 0, 0])?;
                Ok::<_, ProjectError>(d)
            })
            .unwrap();
        app.tab_mut().selection.active = Some(d);
        app.tab_mut().mode = state::Mode::Pick;
        let view = &mut app.session_mut().unwrap().view;
        view.zoom_at(0.0, 0.0, 1.0 / view.zoom());
        app
    }

    #[test]
    fn a_pick_click_snaps_to_the_marker_symbol_unless_snap_is_off_or_alt_is_held() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        let near = (22.0, 19.0);
        // Snap on, no Alt: the Point lands on the symbol centre, not where the pointer was.
        app.alt = false;
        let Action::AddPoint { at } = app.snapped_point_action(Action::AddPoint { at: near })
        else {
            panic!("an AddPoint stays an AddPoint");
        };
        assert!(
            (at.0 - 19.5).abs() < 1.0 && (at.1 - 19.5).abs() < 1.0,
            "snapped to {at:?}"
        );
        // Alt held at the release: placed freely.
        app.alt = true;
        assert!(matches!(
            app.snapped_point_action(Action::AddPoint { at: near }),
            Action::AddPoint { at } if at == near
        ));
        // Snap off: placed freely.
        app.alt = false;
        app.settings.snap = false;
        assert!(matches!(
            app.snapped_point_action(Action::AddPoint { at: near }),
            Action::AddPoint { at } if at == near
        ));
        // Snap on, no Alt, nothing of the colour near: refused, with the reason.
        app.settings.snap = true;
        assert_eq!(
            app.snapped_point_action(Action::AddPoint { at: (2.0, 2.0) }),
            Action::PickRefused {
                reason: state::PickRefusal::NoMatch
            }
        );
        // A moved Point is never snapped.
        let mv = Action::MovePoint {
            dataset: 0,
            point: 0,
            to: near,
        };
        assert_eq!(app.snapped_point_action(mv.clone()), mv);
    }

    #[test]
    fn a_pick_hover_previews_the_snap_and_the_drag_shows_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.cursor = Some((22.0, 19.0));
        let now = app.point_snap_now();
        let preview = now.preview.expect("a preview near the symbol");
        assert_eq!(preview.kind, PointSnapKind::MarkerSymbol);
        assert_eq!(point_snap_kind(preview.kind), 1);
        // On the line: Lines is off by default and Grid is never a Point snap, so nothing shows.
        app.cursor = Some((5.0, 37.0));
        assert!(app.point_snap_now().preview.is_none());
        // With Lines on, the centre line of the curve shows.
        app.settings.snap_lines = true;
        let line = app
            .point_snap_now()
            .preview
            .expect("a preview near the line");
        assert_eq!(line.kind, PointSnapKind::Curve);
        assert_eq!(point_snap_kind(line.kind), 2);
        assert!((line.y - 35.0).abs() < 1.0, "centre line, got {}", line.y);
        app.settings.snap_lines = false;
        app.cursor = Some((22.0, 19.0));
        // Alt, or Snap off: no preview.
        app.hover_alt = true;
        assert!(app.point_snap_now().preview.is_none());
        app.hover_alt = false;
        app.settings.snap = false;
        assert!(app.point_snap_now().preview.is_none());
        // Away from every symbol: no preview.
        app.settings.snap = true;
        app.cursor = Some((2.0, 2.0));
        assert!(app.point_snap_now().preview.is_none());
        // Not in Pick mode: none.
        app.cursor = Some((22.0, 19.0));
        app.tab_mut().mode = state::Mode::Navigate;
        assert!(app.point_snap_now().preview.is_none());
    }

    #[test]
    fn ctrl_and_shift_at_the_drag_start_pick_the_zone_brush_for_that_drag_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.tab_mut().mode = state::Mode::Zone;
        // The chosen brush is Include; (ctrl, shift) -> the mode of the stamp the stroke adds.
        let cases = [
            (false, false, ZoneMode::Include),
            (true, false, ZoneMode::Exclude),
            (false, true, ZoneMode::Erase),
            (true, true, ZoneMode::Erase),
        ];
        for (i, (ctrl, shift, mode)) in cases.into_iter().enumerate() {
            let action = app.begin_drag(false, state::BUTTON_LEFT, (10.0, 10.0), ctrl, shift);
            assert_eq!(action, Action::None);
            let (dataset, stamp) = app.tab().drag.painting().expect("a stroke is under way");
            app.tab_mut().drag = Drag::None;
            app.paint_zone(dataset, stamp);
            let zones = &app.session().unwrap().project().figures[0].datasets[dataset].zones;
            assert_eq!(zones.len(), i + 1);
            assert_eq!(zones[i].mode, mode, "ctrl {ctrl} shift {shift}");
            assert_eq!(app.brush.mode, ZoneMode::Include, "the panel's brush stays");
        }
    }

    fn image_file(path: &Path, width: u32, height: u32) {
        RgbaImage::from_raw(width, height, vec![255u8; (width * height * 4) as usize])
            .unwrap()
            .save(path)
            .unwrap();
    }

    /// Add the image `name` (a `width` x `height` PNG in `dir`) as a Figure, as the menu does.
    fn add_image(app: &mut App, dir: &Path, name: &str, width: u32, height: u32) -> Added {
        let path = dir.join(name);
        image_file(&path, width, height);
        app.try_add_figure(|file, project| file.new_figure_from_file(project, &path))
            .unwrap()
    }

    fn paper_of(app: &App, figure: usize) -> Option<String> {
        app.session().unwrap().project().figures[figure]
            .metadata
            .paper
            .clone()
    }

    #[test]
    fn a_new_figure_is_selected_and_starts_with_the_shared_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_project(dir.path());
        let owner = app.tab().id;
        // Nothing holds a value yet but the first Figure, with no paper: it is offered the value.
        assert!(app.commit_shared(owner, "paper", "Doe2020").is_some());

        let added = add_image(&mut app, dir.path(), "second.png", 20, 10);
        assert_eq!(added.name, "second");
        assert!(added.shown.is_ok());
        let s = app.session().unwrap();
        assert_eq!(s.project().figures.len(), 2);
        assert!(s.shows_figure(1));
        assert_eq!(s.image.dimensions(), (20, 10));
        assert_eq!(paper_of(&app, 1).as_deref(), Some("Doe2020"));
        // The first Figure kept its own (empty) value.
        assert_eq!(paper_of(&app, 0), None);

        // One undo step: the Figure is gone again and the first one is shown.
        let stepped = app.tab_mut().step_history(true);
        assert!(stepped.done && stepped.figure_switched);
        let s = app.session().unwrap();
        assert_eq!(s.project().figures.len(), 1);
        assert!(s.shows_figure(0));
    }

    #[test]
    fn a_shared_change_offers_only_the_figures_holding_the_old_value() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_project(dir.path());
        let owner = app.tab().id;
        add_image(&mut app, dir.path(), "second.png", 20, 10);
        add_image(&mut app, dir.path(), "third.png", 12, 12);
        // The second Figure has its own paper; the first and the third follow the (empty) Shared.
        app.session_mut()
            .unwrap()
            .history
            .edit_figure(1, |f| {
                f.metadata.paper = Some("Own2019".into());
                Ok::<_, ProjectError>(())
            })
            .unwrap();

        let offer = app.commit_shared(owner, "paper", "Doe2020").unwrap();
        assert_eq!(offer.field, MetaField::Paper);
        assert_eq!((offer.old.as_str(), offer.new.as_str()), ("", "Doe2020"));
        assert_eq!(offer.figures, [0, 2]);
        // Nothing is applied until the user agrees.
        assert_eq!(paper_of(&app, 0), None);
        assert_eq!(
            app.session().unwrap().project().shared.paper.as_deref(),
            Some("Doe2020")
        );

        app.apply_shared(owner, offer.field, &offer.old);
        assert_eq!(paper_of(&app, 0).as_deref(), Some("Doe2020"));
        assert_eq!(paper_of(&app, 1).as_deref(), Some("Own2019"));
        assert_eq!(paper_of(&app, 2).as_deref(), Some("Doe2020"));

        // Typing the value the field already has is no change and offers nothing; a change when
        // every Figure follows the value already offers nothing either.
        assert!(app.commit_shared(owner, "paper", "Doe2020").is_none());
        // A commit for a tab that is not the active one is dropped.
        assert!(app.commit_shared(owner + 1, "paper", "Roe2021").is_none());
        // Only the Shared fields are Shared: the page is the Figure's own.
        assert!(app.commit_shared(owner, "page", "3").is_none());
        assert_eq!(
            app.session().unwrap().project().shared.paper.as_deref(),
            Some("Doe2020")
        );
    }

    #[test]
    fn the_last_figure_cannot_be_removed_and_removing_the_shown_one_shows_another() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_project(dir.path());
        let id = app.tab().id;
        assert!(!state::can_remove_figure(app.session().unwrap().project()));
        let err = app.try_remove_figure(id, "a").unwrap_err();
        assert!(err.contains("at least one figure"), "{err}");
        assert_eq!(app.session().unwrap().project().figures.len(), 1);
        assert!(!app.session().unwrap().history.can_undo());

        add_image(&mut app, dir.path(), "second.png", 20, 10);
        assert!(state::can_remove_figure(app.session().unwrap().project()));
        // The second Figure is shown; removing it shows the first (the index stays in range).
        app.tab_mut().selection.active = Some(0);
        let message = app.try_remove_figure(id, "second").unwrap();
        assert!(message.contains("Removed Figure second"), "{message}");
        let s = app.session().unwrap();
        assert_eq!(s.project().figures.len(), 1);
        assert!(s.shows_figure(0));
        assert_eq!(s.image.dimensions(), (8, 6));
        assert_eq!(app.tab().selection.active, None);

        // The folder stays until a Save: the undo brings the Figure back, shown.
        let stepped = app.tab_mut().step_history(true);
        assert!(stepped.done && stepped.figure_switched && stepped.error.is_none());
        let s = app.session().unwrap();
        assert_eq!(s.project().figures.len(), 2);
        assert!(s.shows_figure(1));
        assert_eq!(s.image.dimensions(), (20, 10));

        // A Figure that is not there (the tab changed under the question) is not removed.
        let err = app.try_remove_figure(id, "nowhere").unwrap_err();
        assert!(err.contains("already gone"), "{err}");
    }

    #[test]
    fn removing_a_figure_that_is_not_shown_keeps_the_one_shown() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_project(dir.path());
        let id = app.tab().id;
        add_image(&mut app, dir.path(), "second.png", 20, 10);
        add_image(&mut app, dir.path(), "third.png", 12, 12);
        // Third is shown; removing the first one moves its index, not the Figure.
        app.try_remove_figure(id, "a").unwrap();
        let s = app.session().unwrap();
        assert_eq!(s.project().figures.len(), 2);
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (1, "third"));
        assert!(s.shows_figure(1));
    }

    #[test]
    fn a_figure_is_renamed_without_moving_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_project(dir.path());
        // OK on the prefilled label (the slug) records nothing.
        app.rename_figure("a");
        assert!(!app.session().unwrap().history.can_undo());
        assert_eq!(app.session().unwrap().figure().metadata.figure, None);
        app.rename_figure("Fig. 35");
        let s = app.session().unwrap();
        assert_eq!(state::figure_label(s.figure()), "Fig. 35");
        assert_eq!(s.figure().slug, "a");
        assert!(app.tab_mut().step_history(true).done);
        assert_eq!(state::figure_label(app.session().unwrap().figure()), "a");
    }

    /// An App whose config directory (settings, Drafts) is `config`, with a Draft open in its
    /// only tab, made as a new Project is.
    fn app_with_draft(dir: &Path, config: &Path) -> App {
        let image = dir.join("pasted.png");
        image_file(&image, 8, 6);
        let mut app = App::new(Settings::default(), Some(config.to_path_buf()));
        let drafts = app.drafts_dir().unwrap();
        let (file, project) = ProjectFile::create_available(&image, &drafts).unwrap();
        app.tabs = tabs::Tabs::from_sessions(vec![Session::new(file, project).unwrap()], None);
        app.set_drafts_dir();
        app
    }

    #[test]
    fn draft_each_step_of_the_history_writes_the_draft_and_a_saved_project_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut app = app_with_draft(dir.path(), &config);
        assert_eq!(
            app.drafts_dir().unwrap(),
            config.join("drafts"),
            "the Drafts live under the config directory, never anywhere else"
        );
        let folder = app.session().unwrap().folder().to_path_buf();
        assert!(folder.starts_with(config.join("drafts")));

        app.autosave_drafts();
        assert!(app.tabs.drafts_to_write().is_empty());
        app.add_dataset("OH");
        assert_eq!(app.tabs.drafts_to_write().len(), 1);
        app.autosave_drafts();
        assert_eq!(
            &Project::open(&folder).unwrap(),
            app.session().unwrap().project()
        );
        assert!(!app.session().unwrap().is_dirty());
        // Undo is a step too.
        assert!(app.tab_mut().step_history(true).done);
        assert_eq!(app.tabs.drafts_to_write().len(), 1);
        app.autosave_drafts();
        assert!(
            Project::open(&folder).unwrap().figures[0]
                .datasets
                .is_empty()
        );

        // A Project that is not in the drafts directory is not written by an edit.
        let saved = tempfile::tempdir().unwrap();
        let mut app = app_with_project(saved.path());
        app.set_drafts_dir();
        app.add_dataset("OH");
        assert!(app.tabs.drafts_to_write().is_empty());
        app.autosave_drafts();
        let folder = app.session().unwrap().folder().to_path_buf();
        assert!(
            Project::open(&folder).unwrap().figures[0]
                .datasets
                .is_empty()
        );
    }

    #[test]
    fn draft_the_first_save_moves_it_and_updates_the_recent_projects() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut app = app_with_draft(dir.path(), &config);
        let id = app.tab().id;
        let from = app.session().unwrap().folder().to_path_buf();
        app.remember_folder(&from);
        app.add_dataset("OH");
        let target = dir.path().join("papers").join("kept.digiplot");

        // Not into the drafts directory itself: it would stay a Draft.
        app.save_draft(
            id,
            config.join("drafts").join("again.digiplot"),
            "again",
            false,
        );
        assert!(app.status_error && from.is_dir());
        assert_eq!(app.session().unwrap().folder(), from);

        app.save_draft(id, target.clone(), "kept", false);
        assert!(!app.status_error, "{}", app.status);
        assert!(!from.exists());
        let s = app.session().unwrap();
        assert_eq!((s.folder(), s.project().name.as_str()), (&*target, "kept"));
        assert!(!s.is_dirty());
        assert_eq!(&Project::open(&target).unwrap(), s.project());
        assert!(!app.tabs.is_draft(&target));
        assert_eq!(app.settings.recent, std::slice::from_ref(&target));
        // The Settings were saved in the config directory (the one given, not the real one).
        assert_eq!(
            Settings::load(&config).recent,
            std::slice::from_ref(&target)
        );
        assert_eq!(app.tabs.saved_state().0, [tabs::absolute(&target)]);
    }

    #[test]
    fn draft_discarding_deletes_a_draft_folder_and_never_another() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut app = app_with_draft(dir.path(), &config);
        let id = app.tab().id;
        let folder = app.session().unwrap().folder().to_path_buf();
        app.remember_folder(&folder);
        assert_eq!(app.remove_draft(id), Some(folder.clone()));
        assert!(!folder.exists());
        assert!(app.settings.recent.is_empty());

        // A saved Project is refused, with its folder untouched.
        let saved = tempfile::tempdir().unwrap();
        let mut app = app_with_project(saved.path());
        app.set_drafts_dir();
        let folder = app.session().unwrap().folder().to_path_buf();
        let id = app.tab().id;
        assert_eq!(app.remove_draft(id), None);
        assert!(folder.join("project.json").is_file());
        assert!(app.status_error);
    }

    /// Another writer saves the Project in `folder` (an agent, a second window).
    fn another_writer_adds_a_dataset(folder: &Path) {
        let mut theirs = Project::open(folder).unwrap();
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(folder).unwrap();
    }

    #[test]
    fn draft_keeping_a_draft_whose_changes_were_not_written_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut app = app_with_draft(dir.path(), &config);
        let id = app.tab().id;
        let folder = app.session().unwrap().folder().to_path_buf();
        // Written changes: nothing to hold the tab back.
        app.add_dataset("OH");
        assert_eq!(app.write_draft(id), Ok(()));
        assert!(!app.session().unwrap().is_dirty());

        // Another writer changes the files; the next autosave is refused and the change stays
        // only in the window.
        another_writer_adds_a_dataset(&folder);
        app.add_dataset("H2");
        app.autosave_drafts();
        assert!(app.status_error && app.session().unwrap().is_dirty());
        let refused = app.write_draft(id).unwrap_err();
        assert!(refused.contains("not written"), "{refused}");
        // The tab is still there with its changes, and the files are the other writer's.
        assert_eq!(app.tabs.len(), 1);
        assert!(app.session().unwrap().is_dirty());
        let on_disk = Project::open(&folder).unwrap();
        let names: Vec<_> = on_disk.figures[0]
            .datasets
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(names, ["OH", "theirs"], "no H2: it is only in the window");
        assert!(app.tabs.drafts().iter().any(|u| u.id == id));
    }

    #[test]
    fn draft_a_draft_that_moved_but_was_not_written_is_not_reported_as_saved() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut app = app_with_draft(dir.path(), &config);
        let id = app.tab().id;
        let from = app.session().unwrap().folder().to_path_buf();
        app.add_dataset("OH");
        app.autosave_drafts();
        another_writer_adds_a_dataset(&from);
        app.add_dataset("H2");
        let target = dir.path().join("papers").join("kept.digiplot");

        assert!(!app.save_draft(id, target.clone(), "kept", false));
        // It moved, and what the window shows is not written there: the tab stays, unsaved.
        assert!(app.status_error);
        let s = app.session().unwrap();
        assert_eq!(s.folder(), target);
        assert!(s.is_dirty());
        assert!(!app.tabs.is_draft(&target));
        let on_disk = Project::open(&target).unwrap();
        let names: Vec<_> = on_disk.figures[0]
            .datasets
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(names, ["OH", "theirs"], "no H2: it is only in the window");
    }

    /// Make `link` a link to the folder `target` (a symbolic link, a junction on Windows).
    fn link_folder(link: &Path, target: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        }
    }

    #[test]
    fn draft_a_discard_deletes_nothing_that_only_reads_like_a_draft_folder() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let drafts = config.join("drafts");
        let image = dir.path().join("a.png");
        image_file(&image, 8, 6);
        let (_, real) = ProjectFile::create_available(&image, &config).unwrap();
        let real_folder = config.join("a.digiplot");
        drop(real);

        // `..` in the path: under the drafts directory as written, outside it as resolved.
        std::fs::create_dir_all(drafts.join("x")).unwrap();
        let dotted = drafts.join("x").join("..").join("..").join("a.digiplot");
        // A link in the drafts directory to a Project outside it.
        let link = drafts.join("link.digiplot");
        link_folder(&link, &real_folder);

        for folder in [dotted, link] {
            let mut app = App::new(Settings::default(), Some(config.clone()));
            let (file, project) = ProjectFile::open(&folder).unwrap();
            app.tabs = tabs::Tabs::from_sessions(vec![Session::new(file, project).unwrap()], None);
            app.set_drafts_dir();
            let id = app.tab().id;
            assert_eq!(app.remove_draft(id), None, "{}", folder.display());
            assert!(app.status_error);
            assert!(
                real_folder.join("project.json").is_file(),
                "{} was deleted",
                folder.display()
            );
        }
    }

    type Xy = (f64, f64);

    /// The listed markers of the active Dataset of `app`: (detected, boxed).
    fn marker_lists(app: &App) -> (Vec<Xy>, Vec<Xy>) {
        let d = app.tab().selection.active.unwrap();
        let list = app.figure().unwrap().datasets[d]
            .markers
            .clone()
            .unwrap_or_default();
        let at = |v: Vec<digiplot_core::Point>| v.into_iter().map(|p| (p.px, p.py)).collect();
        (at(list.detected), at(list.boxed))
    }

    fn points_of(app: &App) -> usize {
        let d = app.tab().selection.active.unwrap();
        app.figure().unwrap().datasets[d].points.len()
    }

    #[test]
    fn detect_lists_the_symbols_and_is_one_undo_step_that_dirties_the_tab() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.session_mut().unwrap().save().unwrap();
        assert!(!app.tab().is_dirty());
        app.detect_markers();
        assert!(!app.status_error, "{}", app.status);
        let (detected, boxed) = marker_lists(&app);
        assert!(boxed.is_empty());
        let disk = detected
            .iter()
            .find(|m| (m.0 - 19.5).abs() < 1.0 && (m.1 - 19.5).abs() < 1.0);
        assert!(disk.is_some(), "the disk is listed: {detected:?}");
        assert!(app.tab().is_dirty(), "the Tab is dirty");
        // One undo step takes the whole list back, and drops the selection with it.
        app.tab_mut().marker_selection.only(0, 0);
        assert!(app.tab_mut().step_history(true).done);
        assert!(marker_lists(&app).0.is_empty());
        assert!(
            app.tab()
                .marker_selection
                .rows(app.figure().unwrap(), 0)
                .is_empty()
        );
        assert!(app.tab_mut().step_history(false).done);
        assert_eq!(marker_lists(&app).0, detected);
    }

    #[test]
    fn a_box_adds_a_boxed_marker_or_selects_the_one_already_inside() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.detect_markers();
        let listed = marker_lists(&app).0.len();
        assert!(listed >= 1);
        // A box round the disk: the listed marker is selected, nothing is added or undone.
        app.add_marker_box(0, [10.0, 10.0, 20.0, 20.0]);
        assert!(!app.status_error, "{}", app.status);
        assert!(marker_lists(&app).1.is_empty());
        let disk = app.tab().marker_selection.rows(app.figure().unwrap(), 0);
        assert_eq!(disk.len(), 1);
        // A box round the red line (rows 34, 35) that Detect did not list: a boxed marker, selected.
        let line_listed = marker_lists(&app).0.iter().any(|m| m.1 > 30.0);
        if !line_listed {
            app.add_marker_box(0, [2.0, 30.0, 36.0, 8.0]);
            let (_, boxed) = marker_lists(&app);
            assert_eq!(boxed.len(), 1, "{}", app.status);
            assert!((boxed[0].1 - 35.0).abs() < 1.5, "{boxed:?}");
            let now = app.tab().marker_selection.rows(app.figure().unwrap(), 0);
            assert_eq!(now, vec![listed]);
            assert!(app.tab().markers_view);
            assert!(app.tab_mut().step_history(true).done);
            assert!(marker_lists(&app).1.is_empty());
        }
        // A box with no area is refused on the status line, the list unchanged.
        app.add_marker_box(0, [5.0, 5.0, 0.0, 4.0]);
        assert!(app.status_error, "{}", app.status);
        // A box over white: refused, with the reason, the list unchanged.
        let lists = marker_lists(&app);
        app.add_marker_box(0, [30.0, 2.0, 6.0, 6.0]);
        assert!(app.status_error, "{}", app.status);
        assert!(
            app.status.contains("no pixel of the Dataset colour"),
            "{}",
            app.status
        );
        assert_eq!(marker_lists(&app), lists);
    }

    #[test]
    fn add_as_points_adds_the_selected_markers_or_all_when_none_is_selected() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.detect_markers();
        // A second, boxed marker on the line, so there are two rows.
        app.add_marker_box(0, [2.0, 30.0, 36.0, 8.0]);
        let (detected, boxed) = marker_lists(&app);
        let listed = detected.len() + boxed.len();
        assert!(listed >= 2, "{detected:?} {boxed:?}");
        // One row selected: one Point, at that marker.
        app.tab_mut().marker_selection.only(0, 0);
        app.markers_to_points();
        assert!(!app.status_error, "{}", app.status);
        assert_eq!(points_of(&app), 1);
        // None selected: every marker, but the one that has its Point already.
        app.tab_mut().marker_selection.clear();
        app.markers_to_points();
        assert_eq!(points_of(&app), listed);
        // Each is one undo step.
        assert!(app.tab_mut().step_history(true).done);
        assert_eq!(points_of(&app), 1);
    }

    #[test]
    fn remove_takes_the_selected_markers_out_and_each_removal_undoes() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.detect_markers();
        app.add_marker_box(0, [2.0, 30.0, 36.0, 8.0]);
        let before = marker_lists(&app);
        let listed = before.0.len() + before.1.len();
        // Nothing selected: refused with a hint, nothing removed.
        app.tab_mut().marker_selection.clear();
        app.remove_markers();
        assert!(app.status_error);
        assert_eq!(marker_lists(&app), before);
        // The first and the last row: both go, the selection with them.
        app.tab_mut().marker_selection.only(0, 0);
        app.tab_mut().marker_selection.toggle(0, listed - 1);
        app.remove_markers();
        assert!(!app.status_error, "{}", app.status);
        let after = marker_lists(&app);
        assert_eq!(after.0.len() + after.1.len(), listed - 2);
        assert!(
            app.tab()
                .marker_selection
                .rows(app.figure().unwrap(), 0)
                .is_empty()
        );
        // A removed detection is not brought back by a new Detect.
        app.detect_markers();
        assert!(
            !marker_lists(&app)
                .0
                .iter()
                .any(|m| (m.0 - 19.5).abs() < 1.0 && (m.1 - 19.5).abs() < 1.0)
        );
        // Undo steps bring them back one at a time.
        assert!(app.tab_mut().step_history(true).done);
        assert!(app.tab_mut().step_history(true).done);
        assert!(app.tab_mut().step_history(true).done);
        assert_eq!(
            marker_lists(&app).0.len() + marker_lists(&app).1.len(),
            listed - 1
        );
    }

    #[test]
    fn clicking_a_marker_row_selects_it_pans_to_it_and_ctrl_click_toggles() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.detect_markers();
        app.add_marker_box(0, [2.0, 30.0, 36.0, 8.0]);
        let (detected, boxed) = marker_lists(&app);
        let all: Vec<_> = detected.into_iter().chain(boxed).collect();
        let last = all.len() - 1;
        let viewport = (300.0, 200.0);
        app.select_marker_row(last, false, viewport);
        let s = app.session().unwrap();
        let (sx, sy) = s.view.image_to_screen(all[last].0, all[last].1);
        assert!(
            (sx - 150.0).abs() < 1e-6 && (sy - 100.0).abs() < 1e-6,
            "{sx} {sy}"
        );
        assert_eq!(app.selected_marker_rows(0), vec![last]);
        // Ctrl+click on another row adds it (and pans to it); on a selected row takes it out.
        app.select_marker_row(0, true, viewport);
        assert_eq!(app.selected_marker_rows(0), vec![0, last]);
        app.select_marker_row(last, true, viewport);
        assert_eq!(app.selected_marker_rows(0), vec![0]);
        // A click on a row that is not there changes nothing.
        app.select_marker_row(99, false, viewport);
        assert_eq!(app.selected_marker_rows(0), vec![0]);
    }

    #[test]
    fn a_marker_mode_drag_adds_a_marker_and_a_click_selects_a_listed_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_with_red_marker(dir.path());
        app.tab_mut().mode = state::Mode::Marker;
        // The Marker button's mode shows the Markers table.
        app.set_markers_view(false);
        let scene_action = |app: &mut App, from: (f64, f64), to: (f64, f64)| {
            let tab = app.tabs.active_mut();
            let s = tab.session.as_mut().unwrap();
            let scene = Scene {
                mode: tab.mode,
                view: &s.view,
                figure: s.figure(),
                active: tab.selection.active,
                placing: false,
                marker_scale: 1.0,
                brush: Brush::default(),
            };
            let (drag, _) = Drag::press(&scene, false, state::BUTTON_LEFT, from);
            let mut drag = drag;
            let mut view = s.view.clone();
            drag.moved(&mut view, to);
            let box_shown = drag.marker_box();
            let (_, action) = drag.release(&scene, state::BUTTON_LEFT, to);
            (box_shown, action)
        };
        // Drag a box round the disk (zoom 1, offset 0: screen = image).
        let (shown, action) = scene_action(&mut app, (10.0, 10.0), (30.0, 30.0));
        assert!(shown.is_some(), "the box is shown while dragging");
        let Action::AddMarker {
            dataset,
            x,
            y,
            width,
            height,
        } = action
        else {
            panic!("a drag adds a marker: {action:?}");
        };
        app.add_marker_box(dataset, [x, y, width, height]);
        assert!(!app.status_error, "{}", app.status);
        let (detected, boxed) = marker_lists(&app);
        assert_eq!(detected.len() + boxed.len(), 1);
        assert!(app.tab().markers_view);
        // A click on the listed marker selects its row.
        app.tab_mut().marker_selection.clear();
        let at = (detected.iter().chain(&boxed).next().copied()).unwrap();
        let (_, action) = scene_action(&mut app, at, at);
        let Action::SelectMarker { dataset, marker } = action else {
            panic!("a click selects: {action:?}");
        };
        app.select_marker_on_canvas(dataset, marker);
        assert_eq!(app.selected_marker_rows(0), vec![0]);
    }
}
