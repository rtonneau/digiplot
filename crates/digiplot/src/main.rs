// Release builds are GUI programs without a console window; debug builds keep it for panics.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! digiplot: the standalone figure digitiser, a Slint UI over `digiplot-core`.
//!
//! The UI keeps only view state (mode, [`View`], the drag in progress, the active Dataset and
//! selected Point, the Calibration run in progress); every Project change goes through core's
//! [`History`], so it can be undone, and a Project is saved back into its own folder. The
//! interaction rules live in `state.rs` (pure, unit-tested); this file wires them to the window.
//!
//! `digiplot [<name>.digiplot]` opens the given Project folder at start. With
//! `--control [<port>]` (default 7994) the window also listens on 127.0.0.1 for
//! `digiplot-mcp --connect <port>` (Live mode, ADR 0005): each request runs on the UI thread
//! through the History, as a user's edit would (`control.rs`).

mod control;
mod settings;
mod state;
mod view;

use std::cell::RefCell;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use digiplot_core::control::{Hello, Reply, Request};
use digiplot_core::{
    AxisScale, CalibrationPoint, CalibrationSlot, CropRegion, DatasetRef, DetectedAxes, History,
    IoError, Operation, Project, ProjectError, ProjectFile, apply, apply_with_image, detect_axes,
    digitise_command, export_file_name, format_value, overlay_file_name, save_export, save_overlay,
};
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use slint::{
    CloseRequestResponse, Color, ComponentHandle, Image, Model, ModelRc, Rgba8Pixel,
    SharedPixelBuffer, SharedString, VecModel,
};

use digiplot_core::{ColourMetric, TraceKind, ZoneMode, ZoneStamp, rasterise_zones};
use settings::{MarkerSize, Settings};
use state::{
    Action, Brush, Calibrate, Command, Drag, MetaField, SLOTS, Scene, Selection, slot_name,
};
use view::{
    DEFAULT_LOUPE_FACTOR, LOUPE_FACTORS, LOUPE_SIZE, Rect, View, loupe_visible, wheel_factor,
    zone_overlay,
};

slint::include_modules!();

/// An open Project: its folder (with the stamp of `project.json` as last read or written, for
/// the two-writer guard), its History, the state last saved, and the view of its image.
struct Session {
    file: ProjectFile,
    history: History,
    saved: Project,
    view: View,
    /// Re-fit whenever the canvas is resized, until the user zooms or pans. The canvas goes
    /// through transient sizes while the window opens, so one fit at load time is not enough.
    auto_fit: bool,
    /// The full source image, kept to compute the Image colours.
    image: digiplot_core::RgbaImage,
    /// Image colours of the Crop region in `colours_for` (see [`App::refresh_colours`]).
    image_colours: Vec<[u8; 3]>,
    /// The Crop region `image_colours` was computed for; `None` until first computed.
    colours_for: Option<Option<CropRegion>>,
    /// Axis detection of the image within the Crop region it was run for: computed at the first
    /// Calibration click, and again only when the Crop region changed (see [`App::axes`]).
    axes: Option<(Option<CropRegion>, DetectedAxes)>,
}

impl Session {
    /// A Project as opened or created, with its image decoded.
    fn new(file: ProjectFile, project: Project) -> Result<Self, IoError> {
        let image = project.load_image(file.folder())?.to_rgba8();
        let (w, h) = image.dimensions();
        Ok(Self {
            file,
            history: History::new(project.clone()),
            saved: project,
            view: View::new(f64::from(w), f64::from(h)),
            auto_fit: true,
            image,
            image_colours: Vec::new(),
            colours_for: None,
            axes: None,
        })
    }

    fn folder(&self) -> &Path {
        self.file.folder()
    }

    fn project(&self) -> &Project {
        self.history.project()
    }

    fn is_dirty(&self) -> bool {
        self.history.project() != &self.saved
    }
}

/// The list models shown by the window, updated in place only when their rows change.
struct Models {
    markers: Rc<VecModel<PointMarker>>,
    crosses: Rc<VecModel<CalCross>>,
    slots: Rc<VecModel<SlotItem>>,
    datasets: Rc<VecModel<DatasetItem>>,
    points: Rc<VecModel<PointItem>>,
    image_colours: Rc<VecModel<Color>>,
}

impl Models {
    fn new() -> Self {
        Self {
            markers: Rc::new(VecModel::default()),
            crosses: Rc::new(VecModel::default()),
            slots: Rc::new(VecModel::default()),
            datasets: Rc::new(VecModel::default()),
            points: Rc::new(VecModel::default()),
            image_colours: Rc::new(VecModel::default()),
        }
    }

    fn attach(&self, ui: &AppWindow) {
        ui.set_markers(ModelRc::from(self.markers.clone()));
        ui.set_crosses(ModelRc::from(self.crosses.clone()));
        ui.set_cal_slots(ModelRc::from(self.slots.clone()));
        ui.set_datasets(ModelRc::from(self.datasets.clone()));
        ui.set_points(ModelRc::from(self.points.clone()));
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

struct App {
    session: Option<Session>,
    mode: state::Mode,
    drag: Drag,
    /// The Trace zone brush of Zone mode (not part of the Project).
    brush: Brush,
    /// The zone overlay last pushed to the window (`None`: none shown).
    shown_zones: Option<ZoneView>,
    /// Brush radius last pushed to the slider: set again only when it changes.
    shown_brush_radius: Option<f64>,
    /// Alt was held at the last button release: a Calibration click then does not snap.
    alt: bool,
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
    selection: Selection,
    calibrate: Calibrate,
    /// Texts last pushed to the four Calibration value fields. A field is set only when its text
    /// changes (or `force_cal_values`), so a refresh never overwrites what the user is typing.
    shown_cal_values: Option<[String; 4]>,
    force_cal_values: bool,
    /// One-shot requests to the window, applied by [`push`].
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
    shown_default_trace: Option<(i32, f64, i32, usize)>,
    /// Text last pushed to each metadata text field ([`MetaField::TEXT`] order). A field is set
    /// only when its text changes, so a refresh never overwrites what the user is typing in
    /// another field; `None` sets them all.
    shown_fields: Option<Vec<String>>,
    /// A field to set again even if its text did not change (after the user edited it).
    refresh_field: Option<MetaField>,
    /// The eyedropper is armed: the next click on the canvas reads a colour from the image. The
    /// mode is unchanged, so it is the one the click returns to.
    eyedropper: bool,
    /// Hex text last pushed to the colour field; set again only when it changes (or after a
    /// refused entry), so a refresh never overwrites what the user is typing.
    shown_hex: Option<String>,
    /// Recent Projects as last pushed to the menu.
    shown_recent: Option<Vec<PathBuf>>,
    refresh_hex: bool,
    /// The Control port the window listens on (`--control`), shown in the title.
    control_port: Option<u16>,
    models: Models,
}

impl App {
    fn new(settings: Settings, config_dir: Option<PathBuf>) -> Self {
        let loupe_factor = Some(settings.loupe_factor)
            .filter(|f| LOUPE_FACTORS.contains(f))
            .unwrap_or(DEFAULT_LOUPE_FACTOR);
        Self {
            session: None,
            mode: state::Mode::Navigate,
            drag: Drag::None,
            brush: Brush::default(),
            shown_zones: None,
            shown_brush_radius: None,
            alt: false,
            cursor: None,
            pointer: None,
            loupe_factor,
            loupe_always: settings.loupe_always,
            settings,
            config_dir,
            status: String::new(),
            status_error: false,
            selection: Selection::default(),
            calibrate: Calibrate::default(),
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
            eyedropper: false,
            shown_hex: None,
            shown_recent: None,
            refresh_hex: false,
            control_port: None,
            models: Models::new(),
        }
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

    /// View menu: show or hide the Metadata panel. Saved.
    fn set_show_metadata(&mut self, on: bool) {
        self.settings.show_metadata = on;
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
            .selection
            .active
            .and_then(|d| self.project()?.datasets.get(d))
            .map(|d| d.effective_metric());
        let Some(metric) = metric else {
            return;
        };
        self.set_trace_settings(None, Some(state::slider_tolerance(metric, tolerance)));
    }

    fn set_trace_settings(&mut self, metric: Option<ColourMetric>, tolerance: Option<f64>) {
        let Some(d) = self.selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let Some(s) = self.session.as_mut() else {
            return;
        };
        let op = Operation::SetTraceSettings {
            dataset: DatasetRef::Index(d),
            metric,
            tolerance,
        };
        match apply(&mut s.history, op) {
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
        self.status_error = true;
    }

    fn project(&self) -> Option<&Project> {
        self.session.as_ref().map(Session::project)
    }

    /// The detected axes of the image within the Project's Crop region, cached until either
    /// the image (a new Session) or the Crop region changes.
    fn axes(&mut self) -> Option<&DetectedAxes> {
        let s = self.session.as_mut()?;
        let crop = s.history.project().crop;
        if s.axes
            .as_ref()
            .is_none_or(|(for_crop, _)| *for_crop != crop)
        {
            s.axes = Some((crop, detect_axes(&s.image, crop)));
        }
        s.axes.as_ref().map(|(_, a)| a)
    }

    /// Recompute the cached Image colours if the Crop region changed since they were computed
    /// (or they never were). Every Crop change and every load goes through [`App::frame`].
    fn refresh_colours(&mut self) {
        if let Some(s) = &mut self.session {
            let crop = s.project().crop;
            if s.colours_for != Some(crop) {
                s.image_colours = digiplot_core::image_colours(&s.image, crop);
                s.colours_for = Some(crop);
            }
        }
    }

    /// The cached Image colours (empty without a Project).
    fn image_colours(&self) -> Vec<[u8; 3]> {
        self.session
            .as_ref()
            .map(|s| s.image_colours.clone())
            .unwrap_or_default()
    }

    /// Show the Crop region (or the whole image) and fit it. Crop mode shows the whole image,
    /// with the current Crop region outlined, so a new one can be dragged anywhere.
    fn frame(&mut self, ui: &AppWindow) {
        self.refresh_colours();
        let mode = self.mode;
        if let Some(s) = &mut self.session {
            let crop = match mode {
                state::Mode::Crop => None,
                _ => s.project().crop.map(Rect::from),
            };
            s.view.set_crop(crop);
            fit(ui, s);
        }
    }

    fn set_mode(&mut self, ui: &AppWindow, mode: state::Mode) {
        self.eyedropper = false;
        self.end_nudge_run();
        if self.session.is_none() || mode == self.mode {
            return;
        }
        // Only entering or leaving Crop mode changes the region shown; keep the zoom otherwise.
        let reframe = (mode == state::Mode::Crop) != (self.mode == state::Mode::Crop);
        self.mode = mode;
        self.drag = Drag::None;
        // Leaving Calibrate mode drops a run; entering it starts one if there is no Calibration.
        self.calibrate = match self.session.as_ref().map(Session::project) {
            Some(p) if mode == state::Mode::Calibrate => Calibrate::start(&p.calibration),
            _ => Calibrate::default(),
        };
        self.force_cal_values = true;
        if reframe {
            self.frame(ui);
        }
        self.info(mode_hint(mode));
    }

    /// Apply a Project edit through the History; a refusal from core goes to the status line.
    fn edit<R, E: Display>(&mut self, f: impl FnOnce(&mut Project) -> Result<R, E>) -> Option<R> {
        let s = self.session.as_mut()?;
        match s.history.edit(f) {
            Ok(r) => {
                self.selection.normalise(s.project());
                Some(r)
            }
            Err(e) => {
                self.error(format!("Refused: {e}"));
                None
            }
        }
    }

    /// Undo (`back`) or redo one step.
    fn history_step(&mut self, ui: &AppWindow, back: bool) {
        if self.drag != Drag::None {
            return;
        }
        let Some(s) = &mut self.session else {
            return;
        };
        let crop = s.project().crop;
        let done = if back {
            s.history.undo()
        } else {
            s.history.redo()
        };
        let crop_changed = s.project().crop != crop;
        // Indexes may now name other Points: drop the selected one.
        self.selection.point = None;
        self.selection.normalise(s.project());
        // A run's pending crosses are dropped (the value fields follow the Calibration again).
        if self.mode == state::Mode::Calibrate {
            self.calibrate.after_history(&s.project().calibration);
        }
        self.force_cal_values = true;
        if crop_changed {
            self.frame(ui);
        }
        match (back, done) {
            (true, true) => self.info("Undone."),
            (false, true) => self.info("Redone."),
            (true, false) => self.info("Nothing to undo."),
            (false, false) => self.info("Nothing to redo."),
        }
    }

    /// Calibrate mode with a Calibration run active (see [`Scene::placing`]).
    fn placing(&self) -> bool {
        self.mode == state::Mode::Calibrate && self.calibrate.placing()
    }

    /// End the run of arrow-key nudges: the next one is a new undo step. Called whenever the
    /// selection may change.
    fn end_nudge_run(&mut self) {
        if let Some(s) = &mut self.session {
            s.history.end_run();
        }
    }

    /// Arrow key (`dx`, `dy` signs on the screen): move the selected Point, or the selected
    /// Calibration cross (in Calibrate mode, or in Navigate mode when one is selected), by 1
    /// screen pixel (10 with `shift`). A run of nudges of the same target is one undo step.
    fn nudge(&mut self, dx: i32, dy: i32, shift: bool) {
        if self.drag != Drag::None || self.eyedropper {
            return;
        }
        let Some(s) = &self.session else {
            return;
        };
        let Some(delta) = state::nudge_delta(dx, dy, shift, s.view.zoom()) else {
            return;
        };
        let slot_selected = self.mode == state::Mode::Navigate && self.calibrate.slot.is_some();
        if self.mode == state::Mode::Calibrate || slot_selected {
            if self.calibrate.run {
                return;
            }
            let Some(slot) = self.calibrate.slot else {
                return;
            };
            let Some(old) = s.project().calibration.point(slot) else {
                return;
            };
            let point = CalibrationPoint {
                px: old.px + delta.0,
                py: old.py + delta.1,
                value: old.value,
            };
            let key = format!("nudge:cal:{}", slot_name(slot));
            let Some(s) = &mut self.session else {
                return;
            };
            match s
                .history
                .edit_merged(&key, |p| p.calibration.set_point(slot, point))
            {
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
        let Some((d, i)) = self.selection.point else {
            return;
        };
        let Some(old) = s.project().datasets.get(d).and_then(|ds| ds.points.get(i)) else {
            return;
        };
        let to = (old.px + delta.0, old.py + delta.1);
        let key = format!("nudge:point:{d}:{i}");
        let Some(s) = &mut self.session else {
            return;
        };
        match s
            .history
            .edit_merged(&key, |p| p.move_point(d, i, to.0, to.1))
        {
            Ok(()) => {
                let text = self.point_text(d, i);
                self.info(format!("Moved {text}."));
            }
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    fn drag_start(&mut self, ui: &AppWindow, pan: bool, button: i32, at: (f64, f64)) {
        if self.drag != Drag::None {
            return;
        }
        self.end_nudge_run();
        if self.eyedropper && !pan && button == state::BUTTON_LEFT {
            self.sample_colour(at);
            return;
        }
        let Some(s) = &self.session else {
            return;
        };
        let scene = Scene {
            mode: self.mode,
            view: &s.view,
            project: s.project(),
            active: self.selection.active,
            placing: self.placing(),
            marker_scale: self.settings.marker_size.scale(),
            brush: self.brush,
        };
        let (drag, action) = Drag::press(&scene, pan, button, at);
        self.drag = drag;
        self.apply(ui, action);
    }

    fn pointer_moved(&mut self, at: (f64, f64)) {
        let Some(s) = &mut self.session else {
            return;
        };
        if self.drag.moved(&mut s.view, at) {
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
        let Some(s) = &self.session else {
            return;
        };
        let scene = Scene {
            mode: self.mode,
            view: &s.view,
            project: s.project(),
            active: self.selection.active,
            placing: self.placing(),
            marker_scale: self.settings.marker_size.scale(),
            brush: self.brush,
        };
        let (drag, action) = std::mem::take(&mut self.drag).release(&scene, button, at);
        self.drag = drag;
        self.apply(ui, action);
    }

    fn apply(&mut self, ui: &AppWindow, action: Action) {
        match action {
            Action::None => {}
            Action::SelectPoint { dataset, point } => {
                self.selection.select_point(dataset, point);
                // A Point and a Calibration cross are never selected together.
                self.calibrate.slot = None;
                let text = self.point_text(dataset, point);
                let how = if self.mode == state::Mode::Pick {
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
                self.selection.point = None;
                self.calibrate.slot = None;
            }
            Action::MoveCross { slot, to } => self.move_cross(slot, to),
            Action::Crop { start, end } => self.finish_crop(ui, start, end),
            Action::Outside => self.error("Click on the image."),
            Action::NoDataset => self.error("No active Dataset: add or select one first."),
            Action::Paint { dataset, stamp } => self.paint_zone(dataset, stamp),
        }
    }

    /// A finished stroke: one Trace zone stamp on the Dataset through the shared Operation, so
    /// it is one undo step.
    fn paint_zone(&mut self, dataset: usize, stamp: ZoneStamp) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        let what = match stamp.mode {
            ZoneMode::Include => "include",
            ZoneMode::Exclude => "exclude",
            ZoneMode::Erase => "erase",
        };
        match state::add_zone_stamp(&mut s.history, dataset, stamp) {
            Ok(outcome) => {
                self.selection.normalise(s.project());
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
        let Some(d) = self.selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let Some(s) = self.session.as_mut() else {
            return;
        };
        match state::clear_zone_stamps(&mut s.history, d) {
            Ok(outcome) => self.info(format!("{}. Ctrl+Z undoes it.", outcome.message)),
            Err(e) => self.error(format!("Refused: {e}")),
        }
    }

    /// `point 3 of OH (x 1.5, y 20.0)`, values while the Calibration is complete.
    fn point_text(&self, dataset: usize, point: usize) -> String {
        let Some(p) = self.project() else {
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
        let created = self.selection.active.is_none();
        let colours = self.image_colours();
        let added = match self.selection.active {
            Some(d) => self.edit(|p| p.add_point(d, at.0, at.1)).map(|i| (d, i)),
            None => self.edit(|p| {
                let d = p.add_dataset_with_image_colours(state::FIRST_DATASET, &colours)?;
                let i = p.add_point(d, at.0, at.1)?;
                Ok::<_, ProjectError>((d, i))
            }),
        };
        if let Some((d, i)) = added {
            self.selection.select_point(d, i);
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
            self.selection.point = None;
            self.info(format!("Deleted {text}. Ctrl+Z brings it back."));
        }
    }

    fn delete_selected(&mut self) {
        // A drag holds the index of the Point it moves: deleting now would move another one.
        if self.drag != Drag::None {
            return;
        }
        match self.selection.point {
            Some((d, i)) => self.delete_point(d, i),
            None => self.info("No Point selected: click one in Pick mode, or in the point list."),
        }
    }

    /// A click in Calibrate mode: the next pending cross of the run. After the fourth, the X1
    /// value field takes the keyboard focus. Without a run (the Calibration is set) it does
    /// nothing but say what to do.
    fn place_calibration(&mut self, at: (f64, f64)) {
        // Snap to a detected tick (unless Alt): only for a click that will be taken.
        let at = match self.calibrate.next_slot() {
            Some(slot) => {
                let zoom = self.session.as_ref().map_or(1.0, |s| s.view.zoom());
                let alt = self.alt;
                state::snap_calibration(slot, at, zoom, alt, self.axes())
            }
            None => at,
        };
        match self.calibrate.place(at) {
            Ok(slot) => {
                let message = match self.calibrate.next_slot() {
                    Some(next) => format!(
                        "{} placed at px {:.1}, py {:.1}. Next: click {}. Esc takes the last one back.",
                        slot_name(slot),
                        at.0,
                        at.1,
                        slot_name(next)
                    ),
                    None => {
                        self.focus_cal_value = true;
                        format!(
                            "{} placed at px {:.1}, py {:.1}. Type the four values (Enter moves on), then Apply.",
                            slot_name(slot),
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
        if self.mode != state::Mode::Navigate {
            self.set_mode(ui, state::Mode::Calibrate);
        }
        if self.calibrate.run {
            return;
        }
        self.calibrate.slot = Some(slot);
        self.selection.point = None;
        let how = if self.mode == state::Mode::Navigate {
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
        let Some(cal) = self.project().map(|p| p.calibration.clone()) else {
            return;
        };
        self.calibrate.recalibrate(&cal);
        self.force_cal_values = true;
        self.info("Recalibrate: click X1, X2, Y1 and Y2 in turn. Esc takes the last one back.");
    }

    /// Apply the four typed values: with a run, all four points (the pending positions) in one
    /// edit; without, the values at the current positions. A refusal shows the error and keeps
    /// the run and the Project.
    fn apply_calibration(&mut self, texts: [String; 4]) {
        let Some(p) = self.project() else {
            return;
        };
        let was_run = self.calibrate.run;
        let built = self.calibrate.apply(&p.calibration, &texts);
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
        self.calibrate.applied(&cal);
        self.force_cal_values = true;
        self.focus_canvas = true;
        self.info(if was_run {
            "Calibration applied."
        } else {
            "Calibration values applied."
        });
    }

    fn move_cross(&mut self, slot: CalibrationSlot, to: (f64, f64)) {
        let Some(old) = self.project().and_then(|p| p.calibration.point(slot)) else {
            return;
        };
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
            .project()
            .and_then(|p| p.datasets.get(index))
            .map(|d| d.name.clone())
        else {
            return;
        };
        self.selection.select_dataset(index);
        self.info(format!("Active Dataset: {name}."));
    }

    /// The Trace control: Auto-trace the active Dataset in its colour, through the same
    /// Operation as the agent tool, so the result is one undo step. A refusal goes to the status
    /// line. A non-empty Dataset is replaced only with `replace` (the user confirmed).
    fn auto_trace(&mut self, kind: TraceKind, n: usize, replace: bool) {
        let Some(d) = self.selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let Some(s) = self.session.as_mut() else {
            return;
        };
        let op = Operation::AutoTrace {
            dataset: DatasetRef::Index(d),
            kind,
            n: Some(n),
            metric: None,
            tolerance: None,
            replace,
        };
        match apply_with_image(&mut s.history, op, Some(&s.image)) {
            Ok(outcome) => {
                self.selection.point = None;
                self.selection.normalise(s.project());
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
            self.selection.select_dataset(i);
            self.clear_dataset_name = true;
            self.apply_trace_defaults = true;
            let name = self.project().map(|p| p.datasets[i].name.clone());
            self.info(format!(
                "Added Dataset `{}`; it is the active one.",
                name.unwrap_or_default()
            ));
        }
    }

    /// Set the colour of the active Dataset through the History (one undo step).
    fn set_colour(&mut self, colour: [u8; 3]) {
        let Some(d) = self.selection.active else {
            self.error("No active Dataset: add or select one first.");
            return;
        };
        let name = self
            .project()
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
        let Some(d) = self.selection.active else {
            return;
        };
        self.refresh_hex = true;
        match state::parse_hex(text) {
            Ok(c) if self.project().is_some_and(|p| p.colour_of(d) == c) => {}
            Ok(c) => self.set_colour(c),
            Err(message) => self.error(message),
        }
    }

    /// Arm the one-shot eyedropper (a second press disarms it).
    fn arm_eyedropper(&mut self) {
        if self.eyedropper {
            self.eyedropper = false;
            self.info("Eyedropper cancelled.");
        } else if self.session.is_some() && self.selection.active.is_none() {
            self.error("No active Dataset: add or select one first.");
        } else if self.session.is_some() {
            self.eyedropper = true;
            self.info(EYEDROPPER_HINT);
        }
    }

    /// The armed eyedropper's click, at screen position `at`: read that pixel of the source image.
    fn sample_colour(&mut self, at: (f64, f64)) {
        let Some(s) = &self.session else {
            return;
        };
        let pixel = s
            .view
            .shows(at.0, at.1)
            .then(|| state::pixel_at(&s.image, s.view.screen_to_image(at.0, at.1)))
            .flatten();
        match pixel {
            Some(colour) => {
                self.eyedropper = false;
                self.set_colour(colour);
            }
            None => self.error("Click on the image to read a colour. Esc cancels the eyedropper."),
        }
    }

    fn rename_dataset(&mut self, name: &str) {
        let Some(d) = self.selection.active else {
            return;
        };
        let old = self.project().map(|p| p.datasets[d].name.clone());
        if self.edit(|p| p.rename_dataset(d, name)).is_some() {
            self.clear_dataset_name = true;
            let new = self.project().map(|p| p.datasets[d].name.clone());
            self.info(format!(
                "Renamed `{}` to `{}`.",
                old.unwrap_or_default(),
                new.unwrap_or_default()
            ));
        }
    }

    fn delete_dataset(&mut self) {
        let Some(d) = self.selection.active else {
            return;
        };
        if let Some(removed) = self.edit(|p| p.remove_dataset(d)) {
            self.selection.point = None;
            self.info(format!(
                "Deleted Dataset `{}` ({} Points). Ctrl+Z brings it back.",
                removed.name,
                removed.points.len()
            ));
        }
    }

    fn select_point(&mut self, point: usize) {
        self.end_nudge_run();
        if let Some(d) = self.selection.active
            && self
                .project()
                .is_some_and(|p| point < p.datasets[d].points.len())
        {
            self.selection.select_point(d, point);
        }
    }

    fn commit_metadata(&mut self, key: &str, text: &str) {
        let Some(field) = MetaField::from_key(key) else {
            return;
        };
        let Some(before) = self.project().map(|p| p.metadata.clone()) else {
            return;
        };
        self.refresh_field = Some(field);
        if self
            .edit(|p| state::set_field(&mut p.metadata, field, text))
            .is_some()
            && self.project().is_some_and(|p| p.metadata != before)
        {
            let shown = self
                .project()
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
        let Some(s) = &self.session else {
            return;
        };
        match save_export(s.project(), s.folder()) {
            Ok(path) => self.info(format!("Exported {}.", path.display())),
            Err(e) => self.error(e.to_string()),
        }
    }

    fn export_overlay(&mut self) {
        let Some(s) = &self.session else {
            return;
        };
        match save_overlay(s.project(), s.folder()) {
            Ok(path) => self.info(format!("Overlay written to {}.", path.display())),
            Err(e) => self.error(format!("Could not write the Overlay: {e}")),
        }
    }

    fn escape(&mut self, ui: &AppWindow) {
        if self.eyedropper {
            self.eyedropper = false;
            self.drag = Drag::None;
            self.info("Eyedropper cancelled.");
            return;
        }
        if self.drag != Drag::None {
            self.drag = Drag::None;
            return;
        }
        self.end_nudge_run();
        match self.mode {
            state::Mode::Crop => self.set_mode(ui, state::Mode::Navigate),
            state::Mode::Calibrate if self.calibrate.run => self.escape_run(),
            _ if self.selection.point.is_some() => self.selection.point = None,
            state::Mode::Navigate if self.calibrate.slot.is_some() => self.calibrate.slot = None,
            _ => {}
        }
    }

    /// Esc during a Calibration run: take back the last pending cross; with none left, end a
    /// run over an existing Calibration (the first one has nothing to go back to).
    fn escape_run(&mut self) {
        if let Some(slot) = self.calibrate.step_back() {
            self.info(format!(
                "{} taken back: click the image to place it again.",
                slot_name(slot)
            ));
            return;
        }
        let Some(cal) = self.project().map(|p| p.calibration.clone()) else {
            return;
        };
        if state::point_count(&cal) > 0 {
            self.calibrate.cancel_run(&cal);
            self.force_cal_values = true;
            self.info("Recalibrate cancelled: the Calibration is as it was.");
        }
    }

    /// `start` in image pixels, `end` on the screen.
    fn finish_crop(&mut self, ui: &AppWindow, start: (f64, f64), end: (f64, f64)) {
        let Some(s) = &self.session else {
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
            self.mode = state::Mode::Navigate;
            self.frame(ui);
            self.info(format!("Crop region set: {}.", crop_text(Some(crop))));
        }
    }

    fn clear_crop(&mut self, ui: &AppWindow) {
        let has_crop = self.project().is_some_and(|p| p.crop.is_some());
        if has_crop && self.edit(|p| p.set_crop(None)).is_some() {
            self.frame(ui);
            self.info("Crop region cleared.");
        }
    }

    /// Save `project.json` through the two-writer guard; `overwrite` writes over a file changed
    /// on disk, which only the user may agree to ([`Ctx::save`] asks).
    fn save(&mut self, overwrite: bool) {
        let Some(s) = &mut self.session else {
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
                s.saved = project;
                self.info(format!("Saved {folder}."));
            }
            Err(IoError::ChangedOnDisk(_)) => self.error(format!(
                "Not saved: project.json in {folder} changed on disk just now. Save again to choose whether to overwrite it."
            )),
            Err(e) => self.error(format!("Could not save {folder}: {e}")),
        }
    }

    /// Show the Session just made current (opened or created, by the user or the agent): its
    /// image, a fitted view, Navigate mode and a fresh selection.
    fn show_session(&mut self, ui: &AppWindow, message: String) {
        let Some(s) = &self.session else {
            return;
        };
        let (w, h) = s.image.dimensions();
        let pixels = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(s.image.as_raw(), w, h);
        ui.set_source(Image::from_rgba8(pixels));
        let mut selection = Selection::default();
        selection.normalise(s.project());
        let remembered = s.folder().to_path_buf();
        self.mode = state::Mode::Navigate;
        self.eyedropper = false;
        self.drag = Drag::None;
        self.cursor = None;
        self.pointer = None;
        self.selection = selection;
        self.calibrate = Calibrate::default();
        self.force_cal_values = true;
        self.clear_dataset_name = true;
        self.shown_fields = None;
        self.shown_zones = None;
        self.frame(ui);
        self.info(message);
        self.remember_folder(&remembered);
    }

    /// Follow what an agent's request did (see [`control::dispatch`]), as after the user's own
    /// edit, undo or Open.
    fn after_agent(&mut self, ui: &AppWindow, change: control::Change, status: Option<String>) {
        match change {
            control::Change::None => {}
            control::Change::Loaded => {
                self.show_session(ui, status.unwrap_or_default());
                return;
            }
            control::Change::Edited { crop, calibration } => {
                // A drag in progress holds indexes the agent may just have changed: drop it.
                self.drag = Drag::None;
                // Indexes may now name other Points: drop the selected one.
                self.selection.point = None;
                if let Some(s) = &self.session {
                    self.selection.normalise(s.project());
                    if calibration {
                        let cal = &s.project().calibration;
                        if self.mode == state::Mode::Calibrate {
                            self.calibrate.after_history(cal);
                        } else if self
                            .calibrate
                            .slot
                            .is_some_and(|slot| cal.point(slot).is_none())
                        {
                            self.calibrate.slot = None;
                        }
                        self.force_cal_values = true;
                    }
                }
                if crop {
                    self.frame(ui);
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
    if app.eyedropper {
        EYEDROPPER_HINT
    } else {
        mode_hint(app.mode)
    }
}

fn mode_hint(mode: state::Mode) -> &'static str {
    match mode {
        state::Mode::Navigate => {
            "Navigate: left drag pans; a click selects a Point or a Calibration cross (and never adds one), a click on empty canvas deselects. In every mode the wheel zooms, and a middle or right drag, or Space + drag, pans."
        }
        state::Mode::Crop => "Crop: drag a rectangle over the region to keep. Esc leaves.",
        state::Mode::Calibrate => {
            "Calibrate: click X1, X2, Y1 and Y2 on the image in turn (Esc takes the last back), type the four values, then Apply. Once set, drag a cross to move it; Recalibrate starts over."
        }
        state::Mode::Pick => {
            "Pick: a click adds a Point to the active Dataset, a drag on a Point moves it, a right click or Delete removes it. Ctrl+Z / Ctrl+Y undo, redo."
        }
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
    }
}

fn state_mode(mode: Mode) -> state::Mode {
    match mode {
        Mode::Navigate => state::Mode::Navigate,
        Mode::Crop => state::Mode::Crop,
        Mode::Calibrate => state::Mode::Calibrate,
        Mode::Pick => state::Mode::Pick,
        Mode::Zone => state::Mode::Zone,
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

fn colour(p: &Project, index: usize) -> Color {
    rgb_color(p.colour_of(index))
}

/// The Points to draw: every Dataset in its colour, the active one last (on top), the Point
/// being dragged where it is dragged.
fn markers(p: &Project, sel: &Selection, drag: &Drag) -> Vec<PointMarker> {
    let moving = drag.moving_point();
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
fn crosses(p: &Project, calibrate: &Calibrate, mode: state::Mode, drag: &Drag) -> Vec<CalCross> {
    let cal = &p.calibration;
    let moving = drag.moving_cross();
    let mut out = Vec::new();
    for slot in SLOTS {
        if let Some(pt) = cal.point(slot) {
            let (x, y) = match moving {
                Some((s, at)) if s == slot => at,
                _ => (pt.px, pt.py),
            };
            out.push(CalCross {
                x: x as f32,
                y: y as f32,
                tag: format!("{} = {}", slot_name(slot), format_value(pt.value)).into(),
                pending: false,
                x_axis: matches!(slot, CalibrationSlot::X1 | CalibrationSlot::X2),
            });
        }
    }
    if mode == state::Mode::Calibrate && calibrate.run {
        for (slot, (x, y)) in SLOTS.into_iter().zip(calibrate.pending.iter().copied()) {
            out.push(CalCross {
                x: x as f32,
                y: y as f32,
                tag: format!("{} ?", slot_name(slot)).into(),
                pending: true,
                x_axis: matches!(slot, CalibrationSlot::X1 | CalibrationSlot::X2),
            });
        }
    }
    out
}

fn calibration_prompt(app: &App, p: &Project) -> String {
    let cal = &app.calibrate;
    if app.mode == state::Mode::Calibrate && cal.run {
        return match cal.next_slot() {
            Some(slot) => format!(
                "Click the image to place {} ({} of 4 placed). Esc takes the last one back.",
                slot_name(slot),
                cal.pending.len()
            ),
            None => "All four placed. Type the four values (Enter or Tab moves on), then Apply. Esc takes the last one back."
                .into(),
        };
    }
    match state::point_count(&p.calibration) {
        0 => "Choose Calibrate, then click X1, X2, Y1 and Y2 on the image.".into(),
        4 => {
            "Drag a cross to move it, or edit a value and Apply. Recalibrate places all four again."
                .into()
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
fn push_metadata(ui: &AppWindow, app: &mut App, p: Option<&Project>) {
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
    let p = s.project();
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

/// Copy the App's state into the window (everything but the image itself).
fn push(ui: &AppWindow, app: &mut App) {
    ui.set_status(app.status.as_str().into());
    ui.set_status_error(app.status_error);
    ui.set_mode(ui_mode(app.mode));
    ui.set_mode_hint(hint(app).into());
    ui.set_eyedropper_armed(app.eyedropper);
    ui.set_loupe_factor(i32::from(app.loupe_factor));
    ui.set_loupe_always(app.loupe_always);
    ui.set_settings_loupe_factor(i32::from(app.settings.loupe_factor));
    ui.set_settings_loupe_always(app.settings.loupe_always);
    ui.set_default_folder(
        app.settings
            .default_folder
            .as_deref()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_show_metadata(app.settings.show_metadata);
    ui.set_marker_size(app.settings.marker_size.index());
    ui.set_marker_scale(app.settings.marker_size.scale() as f32);
    ui.set_panning(app.drag.is_panning());
    if app.shown_recent.as_ref() != Some(&app.settings.recent) {
        let titles: Vec<SharedString> = app
            .settings
            .recent
            .iter()
            .map(|p| recent_title(p))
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
    }
    let default_trace = (
        state::metric_index(app.settings.trace_metric),
        app.settings.new_dataset_trace().1,
        match app.settings.trace_kind {
            TraceKind::Line => 0,
            TraceKind::Markers => 1,
        },
        app.settings.trace_n,
    );
    ui.set_settings_trace_max(state::tolerance_max(app.settings.trace_metric) as f32);
    if app.shown_default_trace != Some(default_trace) {
        ui.set_settings_trace_metric(default_trace.0);
        ui.set_settings_trace_tolerance(default_trace.1 as f32);
        ui.set_settings_trace_kind(default_trace.2);
        ui.set_settings_trace_n(default_trace.3.to_string().into());
        app.shown_default_trace = Some(default_trace);
    }

    let Some(s) = &app.session else {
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
        ui.set_has_dataset(false);
        ui.set_has_selection(false);
        ui.set_cal_can_apply(false);
        ui.set_cal_can_recalibrate(false);
        ui.set_cal_run(false);
        ui.set_points_title("Points".into());
        ui.set_digitise_command("".into());
        ui.set_export_names("".into());
        ui.set_cal_status("".into());
        ui.set_cal_prompt("".into());
        sync(&app.models.markers, Vec::new());
        sync(&app.models.crosses, Vec::new());
        sync(&app.models.slots, Vec::new());
        sync(&app.models.datasets, Vec::new());
        sync(&app.models.points, Vec::new());
        sync(&app.models.image_colours, Vec::new());
        ui.set_dataset_colour(Color::from_rgb_u8(0, 0, 0));
        ui.set_colour_hex("".into());
        app.shown_hex = None;
        app.shown_trace = None;
        push_metadata(ui, app, None);
        return;
    };
    let p = s.project();
    let dirty = if s.is_dirty() { "*" } else { "" };
    ui.set_window_title(
        format!("{}{dirty} - digiplot{}", p.name, port_tag(app.control_port)).into(),
    );
    ui.set_has_project(true);
    ui.set_can_undo(s.history.can_undo());
    ui.set_can_redo(s.history.can_redo());
    ui.set_project_folder(s.folder().display().to_string().into());
    ui.set_image_info(format!("{} × {} px", p.image_width, p.image_height).into());
    ui.set_crop_info(crop_text(p.crop).into());
    ui.set_has_crop(p.crop.is_some());
    ui.set_cursor_info(match app.cursor {
        Some((x, y)) => match p.calibration.to_value(x, y) {
            Ok((vx, vy)) => format!(
                "px {x:.1}, py {y:.1} → x {}, y {}",
                format_value(vx),
                format_value(vy)
            )
            .into(),
            Err(_) => format!("px {x:.1}, py {y:.1}").into(),
        },
        None => "".into(),
    });

    // Canvas.
    let v = &s.view;
    let image = v.image();
    ui.set_image_width(image.width as f32);
    ui.set_image_height(image.height as f32);
    ui.set_zoom(v.zoom() as f32);
    ui.set_offset_x(v.offset().0 as f32);
    ui.set_offset_y(v.offset().1 as f32);
    ui.set_region(image_rect(v.region()));
    ui.set_show_crop(app.mode == state::Mode::Crop && p.crop.is_some());
    if let Some(c) = p.crop {
        ui.set_crop(image_rect(Rect::from(c)));
    }
    let rubber = match app.drag {
        Drag::Crop { start, current } => v.drag_area(
            v.image_to_screen(start.0, start.1),
            v.image_to_screen(current.0, current.1),
        ),
        _ => None,
    };
    ui.set_rubber_visible(rubber.is_some());
    if let Some(r) = rubber {
        ui.set_rubber(image_rect(r));
    }
    let aiming = matches!(app.mode, state::Mode::Calibrate | state::Mode::Pick);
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
            selection: &app.selection,
            drag: &app.drag,
            pointer: app.pointer,
            mode: app.mode,
            brush: app.brush,
        },
        &mut app.shown_zones,
        &mut app.shown_brush_radius,
    );
    sync(&app.models.markers, markers(p, &app.selection, &app.drag));
    sync(
        &app.models.crosses,
        crosses(p, &app.calibrate, app.mode, &app.drag),
    );

    // Calibration panel: during a run the pending positions, else the Calibration's.
    let calibrating = app.mode == state::Mode::Calibrate;
    let run = calibrating && app.calibrate.run;
    let slots = SLOTS
        .iter()
        .enumerate()
        .map(|(i, slot)| SlotItem {
            name: slot_name(*slot).into(),
            text: match (run, app.calibrate.pending.get(i)) {
                (true, Some((x, y))) => format!("px {x:.1}, py {y:.1} (pending)"),
                (true, None) => "click to place".into(),
                (false, _) => state::slot_text(&p.calibration, *slot),
            }
            .into(),
            current: if run {
                app.calibrate.next_slot() == Some(*slot)
            } else {
                (calibrating || app.mode == state::Mode::Navigate)
                    && app.calibrate.slot == Some(*slot)
            },
        })
        .collect();
    sync(&app.models.slots, slots);
    let values = if run {
        app.calibrate.values.clone()
    } else {
        state::value_texts(&p.calibration)
    };
    if app.shown_cal_values.as_ref() != Some(&values) || std::mem::take(&mut app.force_cal_values) {
        ui.set_cal_value_0(values[0].as_str().into());
        ui.set_cal_value_1(values[1].as_str().into());
        ui.set_cal_value_2(values[2].as_str().into());
        ui.set_cal_value_3(values[3].as_str().into());
        app.shown_cal_values = Some(values);
    }
    ui.set_cal_prompt(calibration_prompt(app, p).into());
    ui.set_cal_run(run);
    ui.set_cal_can_apply(app.calibrate.can_apply(&p.calibration));
    ui.set_cal_can_recalibrate(!run);
    ui.set_x_log(p.calibration.x_scale == AxisScale::Log10);
    ui.set_y_log(p.calibration.y_scale == AxisScale::Log10);
    ui.set_rotation_correction(p.calibration.rotation_correction);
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
            active: app.selection.active == Some(i),
        })
        .collect();
    sync(&app.models.datasets, datasets);
    sync(
        &app.models.image_colours,
        s.image_colours.iter().copied().map(rgb_color).collect(),
    );
    let active_colour = app.selection.active.map(|d| p.colour_of(d));
    ui.set_dataset_colour(active_colour.map_or(Color::from_rgb_u8(0, 0, 0), rgb_color));
    let hex = active_colour.map(state::format_hex).unwrap_or_default();
    if app.shown_hex.as_ref() != Some(&hex) || std::mem::take(&mut app.refresh_hex) {
        ui.set_colour_hex(hex.as_str().into());
    }
    app.shown_hex = Some(hex);
    ui.set_has_dataset(app.selection.active.is_some());
    let trace = app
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
    ui.set_has_selection(app.selection.point.is_some());
    let (title, rows) = match app.selection.active {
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
                    selected: app.selection.point == Some((d, r.pick)),
                })
                .collect(),
        ),
        None => ("Points (no Dataset yet)".to_string(), Vec::new()),
    };
    ui.set_points_title(title.into());
    sync(&app.models.points, rows);

    // Export.
    let export_path = s.folder().join(export_file_name(p));
    ui.set_digitise_command(digitise_command(p, &export_path).into());
    ui.set_export_names(
        format!(
            "Writes {} and {} into the Project folder.",
            export_file_name(p),
            overlay_file_name(p)
        )
        .into(),
    );

    let p = p.clone();
    push_metadata(ui, app, Some(&p));

    if std::mem::take(&mut app.focus_cal_value) {
        ui.invoke_focus_cal_value();
    }
    if std::mem::take(&mut app.focus_canvas) {
        ui.invoke_focus_canvas();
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
        push(&ui, &mut app);
    }

    /// Ask before dropping unsaved changes; true if there are none or the user agrees.
    fn confirm_discard(&self) -> bool {
        let name = {
            let app = self.app.borrow();
            match &app.session {
                Some(s) if s.is_dirty() => s.project().name.clone(),
                _ => return true,
            }
        };
        let mut dialog = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Unsaved changes")
            .set_description(format!("{name} has unsaved changes. Discard them?"))
            .set_buttons(MessageButtons::YesNo);
        if let Some(ui) = self.ui.upgrade() {
            dialog = dialog.set_parent(&ui.window().window_handle());
        }
        dialog.show() == MessageDialogResult::Yes
    }

    fn file_dialog(&self, title: &str) -> FileDialog {
        let dialog = FileDialog::new().set_title(title);
        match self.ui.upgrade() {
            Some(ui) => dialog.set_parent(&ui.window().window_handle()),
            None => dialog,
        }
    }

    /// Open image…: pick a PNG/JPEG, then the folder to create `<stem>.digiplot/` in.
    fn open_image(&self) {
        if !self.confirm_discard() {
            return;
        }
        let Some(image) = self
            .file_dialog("Open a figure image")
            .add_filter("Images (PNG, JPEG)", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        let default_folder = self.app.borrow().settings.default_folder.clone();
        let parent = match default_folder {
            Some(dir) if dir.is_dir() => dir,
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
                if let Some(dir) = image.parent() {
                    folder_dialog = folder_dialog.set_directory(dir);
                }
                let Some(parent) = folder_dialog.pick_folder() else {
                    return;
                };
                parent
            }
        };
        match ProjectFile::create(&image, &parent) {
            Ok((file, project)) => self.load(file, project, "Created"),
            Err(e) => self.update(move |_, app| {
                app.error(format!(
                    "Could not create a Project from {} in {}: {e}",
                    image.display(),
                    parent.display()
                ))
            }),
        }
    }

    /// Settings ▸ default Project folder ▸ Choose…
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

    /// Open Project…: pick a `<name>.digiplot` folder.
    fn open_project(&self) {
        if !self.confirm_discard() {
            return;
        }
        if let Some(folder) = self
            .file_dialog("Open a Project folder (<name>.digiplot)")
            .pick_folder()
        {
            self.open_folder(folder);
        }
    }

    fn open_folder(&self, folder: PathBuf) {
        match ProjectFile::open(&folder) {
            Ok((file, project)) => self.load(file, project, "Opened"),
            Err(e) => self.update(move |_, app| {
                app.forget_folder(&folder);
                app.error(format!("Could not open {}: {e}", folder.display()))
            }),
        }
    }

    /// Open Recent ▸ entry `index`: ask before discarding unsaved changes, then open it.
    fn open_recent(&self, index: usize) {
        let Some(folder) = self.app.borrow().settings.recent.get(index).cloned() else {
            return;
        };
        if self.confirm_discard() {
            self.open_folder(folder);
        }
    }

    /// Quit: ask before discarding unsaved changes, then end the event loop.
    fn quit(&self) {
        if self.confirm_discard() {
            let _ = slint::quit_event_loop();
        }
    }

    /// Show a Project: decode its image, reset the History, the view and the selection.
    fn load(&self, file: ProjectFile, project: Project, verb: &'static str) {
        let folder = file.folder().to_path_buf();
        match Session::new(file, project) {
            Ok(session) => self.update(move |ui, app| {
                app.session = Some(session);
                app.show_session(ui, format!("{verb} {}.", folder.display()));
            }),
            Err(e) => self.update(move |_, app| {
                app.forget_folder(&folder);
                app.error(format!(
                    "Could not read the image of {}: {e}",
                    folder.display()
                ))
            }),
        }
    }

    /// Save; when `project.json` changed on disk since it was opened or saved (an agent working
    /// on the folder, another digiplot window), ask before overwriting it.
    fn save(&self) {
        let check = {
            // As in `update`: if the App is borrowed (a callback in progress), save right after.
            let Ok(app) = self.app.try_borrow() else {
                let c = self.clone();
                slint::Timer::single_shot(Duration::ZERO, move || c.save());
                return;
            };
            app.session
                .as_ref()
                .map(|s| (s.file.changed_on_disk(), s.folder().display().to_string()))
        };
        let Some((changed, folder)) = check else {
            return;
        };
        match changed {
            Ok(false) => self.update(|_, app| app.save(false)),
            Ok(true) if self.confirm_overwrite(&folder) => self.update(|_, app| app.save(true)),
            Ok(true) => self.update(move |_, app| {
                app.info(format!(
                    "Not saved: project.json in {folder} was changed by another program, and stays as it is. Reopen the Project to see that version (this window's changes would be lost), or save again to overwrite it."
                ))
            }),
            Err(e) => self.update(move |_, app| {
                app.error(format!("Could not check project.json in {folder}: {e}"))
            }),
        }
    }

    /// The Trace button: confirm before replacing the Points of a non-empty Dataset, then trace.
    fn trace(&self, kind: TraceKind, n_text: &str) {
        let n = match state::parse_trace_n(n_text) {
            Ok(n) => n,
            Err(message) => {
                self.update(move |_, app| app.error(message));
                return;
            }
        };
        let existing = {
            let app = self.app.borrow();
            app.selection
                .active
                .and_then(|d| app.project()?.datasets.get(d))
                .map(|d| (d.name.clone(), d.points.len()))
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
        self.update(move |_, app| app.auto_trace(kind, n, replace));
    }

    /// Ask whether to write over a `project.json` another program changed.
    fn confirm_overwrite(&self, folder: &str) -> bool {
        let mut dialog = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("project.json changed on disk")
            .set_description(format!(
                "project.json in {folder} was changed by another program since you opened or last saved it (an agent working on the folder, or another digiplot window).\n\nOverwrite it with what this window shows? Their changes in the file would be lost. No leaves the file as it is and keeps this window's changes unsaved."
            ))
            .set_buttons(MessageButtons::YesNo);
        if let Some(ui) = self.ui.upgrade() {
            dialog = dialog.set_parent(&ui.window().window_handle());
        }
        dialog.show() == MessageDialogResult::Yes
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
        let handled = control::dispatch(&mut app.session, request);
        app.after_agent(&ui, handled.change, handled.status);
        push(&ui, &mut app);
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

/// Menu line of a Recent Project: its folder name, then the full path.
fn recent_title(folder: &std::path::Path) -> SharedString {
    let name = folder.file_name().map_or_else(
        || folder.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    format!("{name}  ({})", folder.display()).into()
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
    ui.on_quit(move || c.quit());
    let c = ctx.clone();
    ui.on_save_project(move || c.save());
    let c = ctx.clone();
    ui.on_undo(move || c.update(|ui, app| app.history_step(ui, true)));
    let c = ctx.clone();
    ui.on_redo(move || c.update(|ui, app| app.history_step(ui, false)));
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
    ui.on_fit_view(move || {
        c.update(|ui, app| {
            if let Some(s) = &mut app.session {
                fit(ui, s);
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_resized(move || {
        c.update(|ui, app| {
            if let Some(s) = &mut app.session {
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
    ui.on_canvas_drag_start(move |pan, button, x, y| {
        c.update(move |ui, app| app.drag_start(ui, pan, button, (f64::from(x), f64::from(y))))
    });
    let c = ctx.clone();
    ui.on_canvas_moved(move |x, y| {
        c.update(move |_, app| app.pointer_moved((f64::from(x), f64::from(y))))
    });
    let c = ctx.clone();
    ui.on_canvas_drag_end(move |button, x, y, alt| {
        c.update(move |ui, app| app.drag_end(ui, button, (f64::from(x), f64::from(y)), alt))
    });
    let c = ctx.clone();
    ui.on_canvas_drag_cancel(move || c.update(|_, app| app.drag = Drag::None));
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
            if let Some(s) = &mut app.session {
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
            Command::Undo => c.update(|ui, app| app.history_step(ui, true)),
            Command::Redo => c.update(|ui, app| app.history_step(ui, false)),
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
    ui.on_set_show_metadata(move |on| c.update(move |_, app| app.set_show_metadata(on)));
    let c = ctx.clone();
    ui.on_loupe_set_always(move |on| c.update(move |_, app| app.loupe_always = on));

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
    ui.on_dataset_select(move |i| {
        if let Ok(i) = usize::try_from(i) {
            c.update(move |_, app| app.select_dataset(i));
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
    ui.on_trace(move |kind, n| c.trace(state::trace_kind(kind), &n));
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
    ui.on_meta_commit(move |field, text| {
        c.update(move |_, app| app.commit_metadata(&field, &text))
    });
    let c = ctx.clone();
    ui.on_export_json(move || c.update(|_, app| app.export_json()));
    let c = ctx.clone();
    ui.on_export_overlay(move || c.update(|_, app| app.export_overlay()));
    let c = ctx.clone();
    ui.on_command_copied(move || {
        c.update(|_, app| app.info("The literarthur digitise command is in the clipboard."))
    });

    let c = ctx.clone();
    ui.window().on_close_requested(move || {
        if c.confirm_discard() {
            CloseRequestResponse::HideWindow
        } else {
            CloseRequestResponse::KeepWindowShown
        }
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let command_line = control::parse_command_line(std::env::args_os().skip(1));
    let ui = AppWindow::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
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
    if let Some(folder) = command_line.folder {
        let c = ctx.clone();
        // After the event loop starts, so the canvas has its size for the first fit.
        slint::Timer::single_shot(Duration::ZERO, move || c.open_folder(folder));
    }
    ui.run()
}
