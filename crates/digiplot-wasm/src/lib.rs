//! The web page's whole model: digiplot-core's editor behind wasm-bindgen.
//!
//! Everything here wraps `digiplot_core` (the `editor` module, its [`Session`] and
//! [`MemoryStorage`], the in-memory Project and Export API). The binding adds no behaviour of its
//! own: a pointer event goes through [`Drag`] to an [`Action`] that is applied to the Session's
//! History as `crates/digiplot/src/main.rs` does for the desktop window; the page only draws
//! what [`Editor::scene`] and the panel getters return and forwards the user's input.
//!
//! Conventions:
//! - Screen positions are logical pixels from the canvas's top-left corner; image positions are
//!   pixels of the full source image (y down).
//! - A command returns `true` when it did what it was asked, `false` when it was refused or had
//!   nothing to do; the reason is in [`Editor::status`] (text and an error flag), as the desktop
//!   window's status line has it. A call that takes bytes from the page (an image, a Project
//!   file) or writes bytes for it throws instead.
//! - Time comes from the page (`Date.now()`, milliseconds): the library has no clock.
//! - Records come back as plain objects (camelCase), big arrays as typed arrays.
//!
//! The crate also compiles natively (so workspace clippy and tests cover it), but only a
//! `wasm32` build can run it: see `scripts/build-wasm.sh` and `tests-node/`.

use std::fmt::Display;

use digiplot_core::editor::session::Session;
use digiplot_core::editor::storage::{MemoryStorage, Storage};
use digiplot_core::editor::view::{Rect, wheel_factor, zone_overlay};
use digiplot_core::editor::{
    self, Action, BUTTON_LEFT, Brush, Calibrate, Command, Drag, Mode, NO_VALUE, Scene, Selection,
};
use digiplot_core::{
    CalibrationPoint, CalibrationSlot, ColourMetric, CropRegion, CsvLayout, DatasetRef, Figure,
    MetaField, Operation, PointSnapKind, Project, ProjectBytes, ProjectError, SHARED_FIELDS,
    SnapKind, SnapOptions, add_figure, apply, apply_shared_field, apply_with_image,
    export_all_bytes, export_all_zip, export_all_zip_name, export_figure_bytes, export_name,
    field_text, format_hex, format_value, pasted_name, rasterise_zones, remove_figure,
    rename_figure, set_field, set_shared_field,
};
use digiplot_core::{
    TraceIdentity, TraceJob, TraceOutput, ZoneShape, ZoneStamp, apply_traced_points,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// An edit that came to nothing, as the status line says it (as in the desktop window).
struct Refused(String);

impl From<ProjectError> for Refused {
    fn from(e: ProjectError) -> Self {
        Self(e.to_string())
    }
}

/// One open Project: the Session, where its files live (in memory) and the canvas state of the
/// tab (what the desktop window keeps in `tabs::Tab`).
struct Tab {
    id: u64,
    session: Session,
    storage: MemoryStorage,
    mode: Mode,
    drag: Drag,
    selection: Selection,
    /// The listed markers selected in the Markers table (of one Dataset).
    marker_selection: MarkerSelection,
    /// The Datasets panel shows the Markers table instead of the Points table.
    markers_view: bool,
    calibrate: Calibrate,
    eyedropper: bool,
}

/// The listed markers selected in the Markers table: rows of one Dataset's list (the tab's own
/// state, not the Project's), as the desktop window keeps it. A click selects one row, Ctrl+click
/// toggles one in or out.
#[derive(Debug, Default)]
struct MarkerSelection {
    dataset: Option<usize>,
    rows: Vec<usize>,
}

impl MarkerSelection {
    fn only(&mut self, dataset: usize, row: usize) {
        self.dataset = Some(dataset);
        self.rows = vec![row];
    }

    /// Add `row` of `dataset`, or take it out if it is in; a row of another Dataset starts the
    /// selection afresh.
    fn toggle(&mut self, dataset: usize, row: usize) {
        if self.dataset != Some(dataset) {
            self.only(dataset, row);
        } else if let Some(at) = self.rows.iter().position(|&r| r == row) {
            self.rows.remove(at);
        } else {
            self.rows.push(row);
            self.rows.sort_unstable();
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    /// The selected rows that exist in the Marker list of `dataset` now, ascending; none if the
    /// selection is of another Dataset.
    fn rows(&self, figure: &Figure, dataset: usize) -> Vec<usize> {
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

impl Tab {
    fn new(id: u64, session: Session, storage: MemoryStorage) -> Self {
        let mut selection = Selection::default();
        selection.normalise(session.figure());
        Self {
            id,
            session,
            storage,
            mode: Mode::Navigate,
            drag: Drag::None,
            selection,
            marker_selection: MarkerSelection::default(),
            markers_view: false,
            calibrate: Calibrate::default(),
            eyedropper: false,
        }
    }

    /// Another Figure is shown: the selection and the Calibration run belong to the Figure that
    /// was shown, so they start afresh, and a drag or the eyedropper is dropped.
    fn figure_switched(&mut self) {
        self.drag = Drag::None;
        self.eyedropper = false;
        self.calibrate = if self.mode == Mode::Calibrate {
            Calibrate::start(&self.session.figure().calibration)
        } else {
            Calibrate::default()
        };
        self.selection = Selection::default();
        self.marker_selection.clear();
        self.selection.normalise(self.session.figure());
    }
}

/// A file the page can save: a name and its bytes.
#[wasm_bindgen]
pub struct NamedBytes {
    name: String,
    bytes: Vec<u8>,
}

#[wasm_bindgen]
impl NamedBytes {
    /// The file's name, as the Export writes it (`<name>.json`, `<name>.csv`,
    /// `<name>.overlay.png`).
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.name.clone()
    }

    /// The file's bytes.
    #[wasm_bindgen(getter)]
    pub fn bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }
}

/// The editor: the open tabs and the settings that are not part of a Project.
#[wasm_bindgen]
pub struct Editor {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    /// The canvas size, in screen pixels.
    viewport: (f64, f64),
    brush: Brush,
    /// The tab a trace job was made in, until its result is applied or dropped.
    trace_tab: Option<u64>,
    snap: bool,
    snap_options: SnapOptions,
    marker_scale: f64,
    loupe_factor: u8,
    loupe_always: bool,
    csv_layout: CsvLayout,
    /// The pointer over the canvas (screen), and whether Alt was held at its last move.
    pointer: Option<(f64, f64)>,
    hover_alt: bool,
    status: String,
    status_error: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

// ---- helpers (Rust side only) -------------------------------------------------------------

fn js_err(e: impl Display) -> JsError {
    JsError::new(&e.to_string())
}

/// A value as a plain object: absent values are `null`, maps are objects.
fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsError> {
    let serializer = serde_wasm_bindgen::Serializer::new()
        .serialize_missing_as_null(true)
        .serialize_maps_as_objects(true);
    value.serialize(&serializer).map_err(js_err)
}

/// The version of digiplot this binding was built from (the About dialog shows it).
#[wasm_bindgen(js_name = version)]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// The Web Worker's entry point: run the Auto-trace job `job` (the JSON of [`Editor::trace_job`])
/// on `image` (PNG or JPEG bytes) and answer with the traced Points as JSON, for
/// [`Editor::apply_trace`]. It holds no Editor: the worker has its own instance of this module and
/// only reads what it is given.
#[wasm_bindgen(js_name = runTraceJob)]
pub fn run_trace_job(image: &[u8], job: &str) -> Result<String, JsError> {
    digiplot_core::run_trace_job_bytes(image, job).map_err(js_err)
}

fn secs(unix_ms: f64) -> u64 {
    if unix_ms.is_finite() && unix_ms > 0.0 {
        (unix_ms / 1000.0) as u64
    } else {
        0
    }
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Navigate => "navigate",
        Mode::Crop => "crop",
        Mode::Calibrate => "calibrate",
        Mode::Pick => "pick",
        Mode::Zone => "zone",
        Mode::Marker => "marker",
    }
}

fn mode_from_name(name: &str) -> Option<Mode> {
    Some(match name {
        "navigate" => Mode::Navigate,
        "crop" => Mode::Crop,
        "calibrate" => Mode::Calibrate,
        "pick" => Mode::Pick,
        "zone" => Mode::Zone,
        "marker" => Mode::Marker,
        _ => return None,
    })
}

fn four(texts: Vec<String>) -> Result<[String; 4], String> {
    <[String; 4]>::try_from(texts).map_err(|t| format!("four values are needed, not {}.", t.len()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RectOut {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl From<Rect> for RectOut {
    fn from(r: Rect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ViewOut {
    zoom: f64,
    offset_x: f64,
    offset_y: f64,
    viewport_width: f64,
    viewport_height: f64,
    /// The region shown (the Crop region, or the whole image), in image pixels.
    region: RectOut,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CrossOut {
    x: f64,
    y: f64,
    tag: String,
    /// Placed in the running Calibration run and still waiting for its value.
    pending: bool,
    x_axis: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PointOut {
    x: f64,
    y: f64,
    dataset: usize,
    index: usize,
    colour: String,
    selected: bool,
    active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MarkerOut {
    x: f64,
    y: f64,
    dataset: usize,
    colour: String,
    /// Selected in the Markers table (only the active Dataset's rows are).
    selected: bool,
    active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MarkerRowOut {
    /// The marker's index in the Dataset's list (detected ones, then boxed ones).
    index: usize,
    x: String,
    y: String,
    /// `detected` or `boxed`.
    kind: &'static str,
    selected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MarkersOut {
    /// The Markers table is shown instead of the Points table.
    view: bool,
    /// There is an active Dataset to work on.
    has_dataset: bool,
    title: String,
    /// The label of the Add as Points button: what it adds.
    add_text: String,
    can_add: bool,
    can_remove: bool,
    rows: Vec<MarkerRowOut>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapOut {
    x: f64,
    y: f64,
    kind: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SceneOut {
    mode: &'static str,
    image_width: u32,
    image_height: u32,
    view: ViewOut,
    /// Calibration crosses, the run's pending ones last (a dragged one where it is dragged).
    crosses: Vec<CrossOut>,
    /// Points to draw: every Dataset in its colour, the active one last (on top).
    points: Vec<PointOut>,
    /// The Crop region set on the Figure, and the one being dragged, in image pixels.
    crop: Option<RectOut>,
    crop_drag: Option<RectOut>,
    snap_preview: Option<SnapOut>,
    /// The listed markers of every Dataset (a small square each), the active Dataset's last.
    markers: Vec<MarkerOut>,
    /// The Marker box being dragged (Marker mode), in image pixels, clipped to the shown region.
    marker_drag: Option<RectOut>,
    eyedropper: bool,
    /// The pointer over the canvas, for the brush ring and the Loupe.
    pointer: Option<(f64, f64)>,
    brush_radius: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoupeOut {
    visible: bool,
    x: f64,
    y: f64,
    zoom: f64,
    image_x: f64,
    image_y: f64,
    size: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SlotOut {
    name: &'static str,
    set: bool,
    px: f64,
    py: f64,
    value: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CalibrationOut {
    run: bool,
    placed: usize,
    needed: usize,
    next_slot: Option<String>,
    values: [String; 4],
    can_apply: bool,
    status: String,
    selected_slot: Option<&'static str>,
    shared_origin: bool,
    rotation_correction: bool,
    x_log: bool,
    y_log: bool,
    slots: Vec<SlotOut>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DatasetOut {
    index: usize,
    name: String,
    colour: String,
    points: usize,
    zones: usize,
    /// 0: CIELAB delta E, 1: RGB distance.
    metric: i32,
    tolerance: f64,
    tolerance_max: f64,
    active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PointRowOut {
    pick: usize,
    x: String,
    y: String,
    selected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FigureLabelOut {
    index: usize,
    slug: String,
    label: String,
    active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectOut {
    name: String,
    dirty: bool,
    can_undo: bool,
    can_redo: bool,
    can_remove_figure: bool,
    active_figure: usize,
    figures: Vec<FigureLabelOut>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FieldOut {
    key: &'static str,
    label: &'static str,
    text: String,
    choices: Vec<&'static str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OfferOut {
    field: &'static str,
    old: String,
    new: String,
    figures: Vec<usize>,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TabOut {
    id: u64,
    title: String,
    dirty: bool,
    active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusOut<'a> {
    text: &'a str,
    error: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HelpOut {
    keys: &'static str,
    action: &'static str,
}

fn fields_of(meta: &digiplot_core::Metadata, fields: &[MetaField]) -> Vec<FieldOut> {
    fields
        .iter()
        .map(|&field| FieldOut {
            key: field.key(),
            label: editor::shared_field_label(field),
            text: field_text(meta, field),
            choices: field.choices(),
        })
        .collect()
}

// ---- the editor ---------------------------------------------------------------------------

impl Editor {
    fn say(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_error = false;
    }

    fn fail(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_error = true;
    }

    fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    fn figure(&self) -> Option<&Figure> {
        self.tab().map(|t| t.session.figure())
    }

    /// Put a new tab after the others and show it.
    fn push_tab(&mut self, session: Session, storage: MemoryStorage) {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab::new(id, session, storage));
        self.active = self.tabs.len() - 1;
        self.pointer = None;
        self.show_active(true);
    }

    /// Frame the shown Figure: refresh the Image colours, show the Crop region (the whole image
    /// in Crop mode) and the canvas size; fit it when `fit` or while the view follows the canvas.
    fn show_active(&mut self, fit: bool) {
        let (vw, vh) = self.viewport;
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let mode = tab.mode;
        let s = &mut tab.session;
        let crop = s.figure().crop;
        if s.colours_for != Some(crop) {
            s.image_colours = digiplot_core::image_colours(&s.image, crop);
            s.colours_for = Some(crop);
        }
        s.view.set_crop(match mode {
            Mode::Crop => None,
            _ => crop.map(Rect::from),
        });
        s.view.set_viewport(vw, vh);
        if fit || s.auto_fit {
            s.view.fit();
            s.auto_fit = true;
        }
    }

    /// Apply an edit of the shown Figure through the History; a refusal goes to the status.
    fn edit<R, E: Display>(&mut self, f: impl FnOnce(&mut Figure) -> Result<R, E>) -> Option<R> {
        let tab = self.tabs.get_mut(self.active)?;
        let active = tab.session.active_figure;
        let done = tab
            .session
            .history
            .edit_figure(active, |p| f(p).map_err(|e| Refused(e.to_string())));
        match done {
            Ok(r) => {
                tab.selection.normalise(tab.session.figure());
                Some(r)
            }
            Err(Refused(e)) => {
                self.fail(format!("Refused: {e}"));
                None
            }
        }
    }

    fn end_nudge_run(&mut self) {
        if let Some(tab) = self.tab_mut() {
            tab.session.history.end_run();
        }
    }

    fn placing(&self) -> bool {
        self.tab()
            .is_some_and(|t| t.mode == Mode::Calibrate && t.calibrate.placing())
    }

    fn snapped_calibration(
        &self,
        slot: CalibrationSlot,
        shared: bool,
        at: (f64, f64),
        alt: bool,
    ) -> editor::CalibrationSnap {
        let Some(tab) = self.tab() else {
            return editor::CalibrationSnap {
                at,
                kind: SnapKind::None,
            };
        };
        let s = &tab.session;
        let rotation = s.figure().calibration.rotation_correction;
        let reads = editor::calibration_reads(slot, shared, rotation);
        editor::snap_calibration(
            &s.image,
            reads,
            at,
            s.view.zoom(),
            self.snap_options,
            self.snap,
            alt,
        )
    }

    /// A Pick click or Point drag released at its position, resolved through the Point snap (see
    /// [`editor::snap_point_action`]): onto the Marker symbol or curve of the Dataset colour, else refused,
    /// unless Snap is off or Alt was held. Any other action is returned as it is.
    fn snapped_point_action(&self, action: Action) -> Action {
        let Some(tab) = self.tab() else {
            return action;
        };
        let s = &tab.session;
        editor::snap_point_action(
            action,
            &s.image,
            s.figure(),
            tab.selection.active,
            s.view.zoom(),
            self.snap_options,
            self.snap,
            self.hover_alt,
        )
    }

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

    fn set_mode_inner(&mut self, mode: Mode) {
        if let Some(tab) = self.tab_mut() {
            tab.eyedropper = false;
        }
        self.end_nudge_run();
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if mode == tab.mode {
            return;
        }
        let reframe = (mode == Mode::Crop) != (tab.mode == Mode::Crop);
        tab.mode = mode;
        tab.drag = Drag::None;
        // Marker mode works on the Markers table: show it.
        if mode == Mode::Marker {
            tab.markers_view = true;
        }
        tab.calibrate = if mode == Mode::Calibrate {
            Calibrate::start(&tab.session.figure().calibration)
        } else {
            Calibrate::default()
        };
        if reframe {
            self.show_active(true);
        }
    }

    fn apply_action(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::SelectPoint { dataset, point } => {
                if let Some(tab) = self.tab_mut() {
                    tab.selection.select_point(dataset, point);
                    // A Point and a Calibration cross are never selected together.
                    tab.calibrate.slot = None;
                }
                let text = self.point_text(dataset, point);
                self.say(format!("Selected {text}."));
            }
            Action::AddPoint { at } => {
                self.add_point(at);
            }
            Action::MovePoint { dataset, point, to } => {
                if self
                    .edit(|p| p.move_point(dataset, point, to.0, to.1))
                    .is_some()
                {
                    let text = self.point_text(dataset, point);
                    self.say(format!("Moved {text}."));
                }
            }
            Action::DeletePoint { dataset, point } => {
                self.delete_point(dataset, point);
            }
            Action::PlaceCalibration { at } => self.place_calibration(at),
            Action::SelectSlot(slot) => self.select_slot(slot),
            Action::Deselect => {
                self.end_nudge_run();
                if let Some(tab) = self.tab_mut() {
                    tab.selection.point = None;
                    tab.calibrate.slot = None;
                }
            }
            Action::MoveCross { slot, to } => self.move_cross(slot, to),
            Action::Crop { start, end } => self.finish_crop(start, end),
            Action::Outside => self.fail("Click on the image."),
            Action::PickRefused { reason } => self.fail(reason.message()),
            Action::NoDataset => self.fail("No active Dataset: add or select one first."),
            Action::Paint { dataset, stamp } => {
                let Some(tab) = self.tab_mut() else {
                    return;
                };
                let active = tab.session.active_figure;
                match editor::add_zone_stamp(&mut tab.session.history, active, dataset, stamp) {
                    Ok(outcome) => {
                        tab.selection.normalise(tab.session.figure());
                        self.say(outcome.message);
                    }
                    Err(e) => self.fail(format!("Refused: {e}")),
                }
            }
            Action::AddMarker {
                dataset,
                x,
                y,
                width,
                height,
            } => {
                self.add_marker_box(dataset, [x, y, width, height]);
            }
            Action::SelectMarker { dataset, marker } => {
                self.select_marker_on_canvas(dataset, marker)
            }
        }
    }

    /// Run an Operation on a Marker list through the History (one undo step), with the Figure's
    /// image for the ones that read it. A refusal goes to the status.
    fn marker_op(&mut self, op: Operation) -> Option<digiplot_core::OpOutcome> {
        let tab = self.tabs.get_mut(self.active)?;
        let active = tab.session.active_figure;
        let done = digiplot_core::apply_with_image(
            &mut tab.session.history,
            active,
            op,
            Some(&tab.session.image),
        );
        match done {
            Ok(outcome) => {
                tab.selection.normalise(tab.session.figure());
                Some(outcome)
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                None
            }
        }
    }

    /// The active Dataset for a Marker list edit, or the refusal on the status.
    fn marker_dataset(&mut self) -> Option<usize> {
        let d = self.tab()?.selection.active;
        if d.is_none() {
            self.fail("No active Dataset: add or select one first.");
        }
        d
    }

    /// The rows selected in the Markers table of the active Dataset `d`.
    fn selected_marker_rows(&self, d: usize) -> Vec<usize> {
        match self.tab() {
            Some(tab) => tab.marker_selection.rows(tab.session.figure(), d),
            None => Vec::new(),
        }
    }

    /// A box finished in Marker mode (image pixels, `x`, `y` the top-left corner): add a boxed
    /// marker, or select the listed marker already inside it.
    fn add_marker_box(&mut self, dataset: usize, [x, y, width, height]: [f64; 4]) -> bool {
        self.end_nudge_run();
        let op = Operation::AddMarker {
            dataset: DatasetRef::Index(dataset),
            x,
            y,
            width,
            height,
        };
        let Some(outcome) = self.marker_op(op) else {
            return false;
        };
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        tab.markers_view = true;
        if let Some(i) = outcome.new_marker {
            tab.marker_selection.only(dataset, i);
            self.say(format!("Added boxed marker {}. Ctrl+Z undoes it.", i + 1));
        } else if let Some(i) = outcome.selected_marker {
            tab.marker_selection.only(dataset, i);
            self.say(format!(
                "Marker {} is already listed inside the box: selected, none added.",
                i + 1
            ));
        } else {
            self.say(outcome.message);
        }
        true
    }

    /// A click on a listed marker of the canvas in Marker mode: select its row (the view stays,
    /// the marker is under the pointer).
    fn select_marker_on_canvas(&mut self, dataset: usize, marker: usize) {
        self.end_nudge_run();
        let Some(tab) = self.tab_mut() else {
            return;
        };
        tab.marker_selection.only(dataset, marker);
        tab.markers_view = true;
        let name = tab
            .session
            .figure()
            .datasets
            .get(dataset)
            .map(|d| d.name.clone())
            .unwrap_or_default();
        self.say(format!("Selected marker {} of {name}.", marker + 1));
    }

    fn add_point(&mut self, at: (f64, f64)) -> bool {
        let Some(tab) = self.tab() else {
            return false;
        };
        let active = tab.selection.active;
        let colours = tab.session.image_colours.clone();
        let added = match active {
            Some(d) => self.edit(|p| p.add_point(d, at.0, at.1)).map(|i| (d, i)),
            None => self.edit(|p| {
                let d = p.add_dataset_with_image_colours(editor::FIRST_DATASET, &colours)?;
                let i = p.add_point(d, at.0, at.1)?;
                Ok::<_, ProjectError>((d, i))
            }),
        };
        let Some((d, i)) = added else {
            return false;
        };
        if let Some(tab) = self.tab_mut() {
            tab.selection.select_point(d, i);
        }
        let text = self.point_text(d, i);
        self.say(format!("Added {text}."));
        true
    }

    fn delete_point(&mut self, dataset: usize, point: usize) -> bool {
        let text = self.point_text(dataset, point);
        if self.edit(|p| p.remove_point(dataset, point)).is_none() {
            return false;
        }
        if let Some(tab) = self.tab_mut() {
            tab.selection.point = None;
        }
        self.say(format!("Deleted {text}."));
        true
    }

    fn place_calibration(&mut self, at: (f64, f64)) {
        let alt = self.hover_alt;
        let next = self.tab().and_then(|t| t.calibrate.next_slot());
        let at = match next {
            Some(slot) => {
                let shared = self.tab().is_some_and(|t| t.calibrate.shared);
                self.snapped_calibration(slot, shared, at, alt).at
            }
            None => at,
        };
        let Some(tab) = self.tab_mut() else {
            return;
        };
        match tab.calibrate.place(at) {
            Ok(slot) => {
                let shared = tab.calibrate.shared;
                let name = editor::run_slot_name(slot, shared);
                let text = match tab.calibrate.next_slot() {
                    Some(next) => format!(
                        "{name} placed at px {:.1}, py {:.1}. Next: click {}.",
                        at.0,
                        at.1,
                        editor::run_slot_name(next, shared)
                    ),
                    None => format!(
                        "{name} placed at px {:.1}, py {:.1}. Type the four values, then Apply.",
                        at.0, at.1
                    ),
                };
                self.say(text);
            }
            Err(message) => self.say(message),
        }
    }

    fn select_slot(&mut self, slot: CalibrationSlot) {
        self.end_nudge_run();
        if self.tab().is_some_and(|t| t.mode != Mode::Navigate) {
            self.set_mode_inner(Mode::Calibrate);
        }
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if tab.calibrate.run {
            return;
        }
        tab.calibrate.slot = Some(slot);
        tab.selection.point = None;
        self.say(format!("{} selected.", editor::slot_name(slot)));
    }

    fn move_cross(&mut self, slot: CalibrationSlot, to: (f64, f64)) {
        let Some(old) = self.figure().and_then(|p| p.calibration.point(slot)) else {
            return;
        };
        let shared = self.figure().is_some_and(|p| p.calibration.shared_origin);
        let to = self
            .snapped_calibration(slot, shared, to, self.hover_alt)
            .at;
        let point = CalibrationPoint {
            px: to.0,
            py: to.1,
            value: old.value,
        };
        if self
            .edit(|p| p.calibration.set_point(slot, point))
            .is_some()
        {
            self.say(format!(
                "{} moved to px {:.1}, py {:.1}.",
                editor::slot_name(slot),
                to.0,
                to.1
            ));
        }
    }

    /// `start` in image pixels, `end` on the screen.
    fn finish_crop(&mut self, start: (f64, f64), end: (f64, f64)) {
        let Some(tab) = self.tab() else {
            return;
        };
        let view = &tab.session.view;
        let start = view.image_to_screen(start.0, start.1);
        let Some(r) = view.drag_rect(start, end) else {
            self.fail("Crop region too small: drag a larger rectangle over the image.");
            return;
        };
        let crop = match CropRegion::new(r.x, r.y, r.width, r.height) {
            Ok(c) => c,
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                return;
            }
        };
        if self.edit(|p| p.set_crop(Some(crop))).is_some() {
            if let Some(tab) = self.tab_mut() {
                tab.mode = Mode::Navigate;
            }
            self.show_active(true);
            self.say("Crop region set.");
        }
    }

    fn escape_run(&mut self) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if let Some(slot) = tab.calibrate.step_back() {
            let shared = tab.calibrate.shared;
            let name = editor::run_slot_name(slot, shared);
            self.say(format!(
                "{name} taken back: click the image to place it again."
            ));
            return;
        }
        let cal = tab.session.figure().calibration.clone();
        if editor::point_count(&cal) > 0 {
            tab.calibrate.cancel_run(&cal);
            self.say("Recalibrate cancelled: the Calibration is as it was.");
        }
    }

    fn escape(&mut self) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if tab.eyedropper {
            tab.eyedropper = false;
            tab.drag = Drag::None;
            self.say("Eyedropper cancelled.");
            return;
        }
        if tab.drag != Drag::None {
            tab.drag = Drag::None;
            return;
        }
        tab.session.history.end_run();
        match tab.mode {
            Mode::Crop => self.set_mode_inner(Mode::Navigate),
            Mode::Calibrate if tab.calibrate.run => self.escape_run(),
            _ if tab.selection.point.is_some() => tab.selection.point = None,
            Mode::Navigate if tab.calibrate.slot.is_some() => tab.calibrate.slot = None,
            _ => {}
        }
    }

    fn nudge(&mut self, dx: i32, dy: i32, shift: bool) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if tab.drag != Drag::None {
            return;
        }
        let s = &mut tab.session;
        let Some(delta) = editor::nudge_delta(dx, dy, shift, s.view.zoom()) else {
            return;
        };
        let slot_selected = tab.mode == Mode::Navigate && tab.calibrate.slot.is_some();
        if tab.mode == Mode::Calibrate || slot_selected {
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
            let key = format!("nudge:cal:{}", editor::slot_name(slot));
            let active = s.active_figure;
            let done = s.history.edit_figure_merged(active, &key, |p| {
                p.calibration
                    .set_point(slot, point)
                    .map_err(ProjectError::from)
            });
            match done {
                Ok(()) => self.say(format!(
                    "{} moved to px {:.1}, py {:.1}.",
                    editor::slot_name(slot),
                    point.px,
                    point.py
                )),
                Err(e) => self.fail(format!("Refused: {e}")),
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
        let done = s
            .history
            .edit_figure_merged(active, &key, |p| p.move_point(d, i, to.0, to.1));
        match done {
            Ok(()) => {
                let text = self.point_text(d, i);
                self.say(format!("Moved {text}."));
            }
            Err(e) => self.fail(format!("Refused: {e}")),
        }
    }

    /// Undo (`back`) or redo one step; a step that changed another Figure shows that Figure.
    fn history_step(&mut self, back: bool) -> bool {
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        if tab.drag != Drag::None {
            return false;
        }
        let Some(step) = tab.session.step(back, &tab.storage) else {
            self.say(if back {
                "Nothing to undo."
            } else {
                "Nothing to redo."
            });
            return false;
        };
        let resynced = step.resynced;
        if resynced.changed {
            tab.figure_switched();
        } else {
            // Indexes may now name other Points and markers: drop the selected ones.
            tab.selection.point = None;
            tab.marker_selection.clear();
            tab.selection.normalise(tab.session.figure());
            tab.calibrate.typed = None;
            if tab.mode == Mode::Calibrate {
                let cal = tab.session.figure().calibration.clone();
                tab.calibrate.after_history(&cal);
            }
        }
        if resynced.changed || step.crop_changed {
            self.show_active(true);
        }
        match resynced.error {
            Some(e) => self.fail(format!("Cannot show that Figure: {e}")),
            None => self.say(if back { "Undone." } else { "Redone." }),
        }
        true
    }

    fn set_colour(&mut self, colour: [u8; 3]) -> bool {
        let Some(d) = self.tab().and_then(|t| t.selection.active) else {
            self.fail("No active Dataset: add or select one first.");
            return false;
        };
        if self.edit(|p| p.set_dataset_colour(d, colour)).is_some() {
            self.say(format!("Colour set to {}.", format_hex(colour)));
            return true;
        }
        false
    }

    fn set_trace_settings(&mut self, metric: Option<ColourMetric>, tolerance: Option<f64>) -> bool {
        let Some(d) = self.tab().and_then(|t| t.selection.active) else {
            self.fail("No active Dataset: add or select one first.");
            return false;
        };
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let op = Operation::SetTraceSettings {
            dataset: DatasetRef::Index(d),
            metric,
            tolerance,
        };
        let active = tab.session.active_figure;
        match apply(&mut tab.session.history, active, op) {
            Ok(outcome) => {
                self.say(outcome.message);
                true
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }
}

#[wasm_bindgen]
impl Editor {
    /// An editor with no tab open.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Editor {
        Editor {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            viewport: (0.0, 0.0),
            brush: Brush::default(),
            trace_tab: None,
            snap: true,
            snap_options: SnapOptions::default(),
            marker_scale: 1.0,
            loupe_factor: editor::view::DEFAULT_LOUPE_FACTOR,
            loupe_always: false,
            csv_layout: CsvLayout::Long,
            pointer: None,
            hover_alt: false,
            status: String::new(),
            status_error: false,
        }
    }

    // ---- tabs ----

    /// Open a tab on a new Project made from the bytes of a PNG or JPEG image, named `name`
    /// (the file name; empty for a pasted image, which is named after `unix_ms`).
    #[wasm_bindgen(js_name = openImage)]
    pub fn open_image(&mut self, name: &str, image: &[u8], unix_ms: f64) -> Result<(), JsError> {
        let (project, bytes) = if name.trim().is_empty() {
            Project::pasted_from_image_bytes(image, secs(unix_ms))
        } else {
            Project::from_image_bytes(name, image)
        }
        .map_err(js_err)?;
        let storage = MemoryStorage::new(bytes);
        self.open_project(project, storage)
    }

    /// Open a tab on the Project file (`.digiplot.zip`) given as bytes.
    #[wasm_bindgen(js_name = openProjectFile)]
    pub fn open_project_file(&mut self, zip: &[u8]) -> Result<(), JsError> {
        let bytes = ProjectBytes::from_zip(zip).map_err(js_err)?;
        let project = bytes.open().map_err(js_err)?;
        self.open_project(project, MemoryStorage::new(bytes))
    }

    fn open_project(&mut self, project: Project, storage: MemoryStorage) -> Result<(), JsError> {
        let first = &project.figures[0];
        let image = storage.load_image(first).map_err(js_err)?;
        let stamp = storage.image_stamp(first);
        let session = Session::new(project, image, stamp);
        let name = session.project().name.clone();
        self.push_tab(session, storage);
        self.say(format!("Opened {name}."));
        Ok(())
    }

    /// Close tab `index`. The page asks about unsaved changes first (see [`Editor::tabs`]).
    #[wasm_bindgen(js_name = closeTab)]
    pub fn close_tab(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        self.tabs.remove(index);
        if index < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.pointer = None;
        self.show_active(false);
        true
    }

    /// Show tab `index`.
    #[wasm_bindgen(js_name = switchTab)]
    pub fn switch_tab(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        if let Some(tab) = self.tab_mut() {
            tab.drag = Drag::None;
            tab.eyedropper = false;
            tab.session.history.end_run();
        }
        self.active = index;
        self.pointer = None;
        self.show_active(false);
        true
    }

    #[wasm_bindgen(js_name = tabCount)]
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// The index of the shown tab.
    #[wasm_bindgen(js_name = activeTab)]
    pub fn active_tab(&self) -> usize {
        self.active
    }

    /// The tabs: `[{id, title, dirty, active}]`.
    pub fn tabs(&self) -> Result<JsValue, JsError> {
        let out: Vec<TabOut> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| TabOut {
                id: t.id,
                title: t.session.project().name.clone(),
                dirty: t.session.is_dirty(),
                active: i == self.active,
            })
            .collect();
        to_js(&out)
    }

    // ---- status and settings ----

    /// The status line: `{text, error}`.
    pub fn status(&self) -> Result<JsValue, JsError> {
        to_js(&StatusOut {
            text: &self.status,
            error: self.status_error,
        })
    }

    /// Snap on or off (Calibration clicks and cross drags snap to lines and crossings).
    #[wasm_bindgen(js_name = setSnap)]
    pub fn set_snap(&mut self, on: bool) {
        self.snap = on;
    }

    /// The Snap options: Grid (lines and crossings), Lines (the centre line of a curve) and
    /// Markers (the centre of a Marker symbol). They apply while Snap is on.
    #[wasm_bindgen(js_name = setSnapOptions)]
    pub fn set_snap_options(&mut self, grid: bool, lines: bool, markers: bool) {
        self.snap_options = SnapOptions {
            grid,
            lines,
            markers,
        };
    }

    /// Marker size factor (the hit radius grows with the drawn markers).
    #[wasm_bindgen(js_name = setMarkerScale)]
    pub fn set_marker_scale(&mut self, scale: f64) {
        if scale.is_finite() && scale > 0.0 {
            self.marker_scale = scale;
        }
    }

    /// The Loupe's magnification (0, 2, 4 or 8; 0 is off) and whether it shows in every mode.
    #[wasm_bindgen(js_name = setLoupe)]
    pub fn set_loupe(&mut self, factor: u8, always: bool) {
        if editor::view::LOUPE_FACTORS.contains(&factor) {
            self.loupe_factor = factor;
        }
        self.loupe_always = always;
    }

    /// The CSV Export's layout: 0 long (`dataset,x,y`), 1 side by side.
    #[wasm_bindgen(js_name = setCsvLayout)]
    pub fn set_csv_layout(&mut self, index: i32) {
        self.csv_layout = if index == 1 {
            CsvLayout::Wpd
        } else {
            CsvLayout::Long
        };
    }

    /// The keyboard and mouse shortcuts, as Help lists them: `[{keys, action}]`.
    #[wasm_bindgen(js_name = shortcutHelp)]
    pub fn shortcut_help(&self) -> Result<JsValue, JsError> {
        let out: Vec<HelpOut> = editor::SHORTCUT_HELP
            .iter()
            .map(|h| HelpOut {
                keys: h.keys,
                action: h.action,
            })
            .collect();
        to_js(&out)
    }

    /// The hint of Calibrate mode.
    #[wasm_bindgen(js_name = calibrateHint)]
    pub fn calibrate_hint(&self) -> String {
        editor::CALIBRATE_HINT.to_string()
    }

    /// The hint under the canvas for `mode` (as the desktop app words it); Calibrate's comes from
    /// core.
    #[wasm_bindgen(js_name = modeHint)]
    pub fn mode_hint(&self, mode: &str) -> String {
        match mode_from_name(mode) {
            Some(Mode::Navigate) => "Navigate: left drag pans; a click selects a Point or a Calibration cross (and never adds one), a click on empty canvas deselects. In every mode the wheel zooms, and a middle or right drag, or Space + drag, pans.",
            Some(Mode::Crop) => "Crop: drag a rectangle over the region to keep. Esc leaves.",
            Some(Mode::Calibrate) => editor::CALIBRATE_HINT,
            Some(Mode::Pick) => editor::PICK_HINT,
            Some(Mode::Marker) => editor::MARKER_HINT,
            Some(Mode::Zone) => "Zone: drag to paint the active Dataset's Trace zone with the brush (green include, red exclude, Eraser removes either). Trace then searches only the included pixels, never the excluded ones.",
            None => "",
        }
        .to_string()
    }

    /// The pointer readout: `px X, Y` of the image pixel under the pointer and, with a complete
    /// Calibration, `  x … y …`. Empty when the pointer is not over the image.
    pub fn readout(&self) -> String {
        let Some(tab) = self.tab() else {
            return String::new();
        };
        let view = &tab.session.view;
        let at = self
            .pointer
            .filter(|&(x, y)| view.shows(x, y))
            .map(|(x, y)| view.screen_to_image(x, y));
        editor::readout_text(at, &tab.session.figure().calibration)
    }

    // ---- the canvas: view, mode, pointer, keys ----

    /// The canvas size in screen pixels (call it whenever the canvas is resized). The view is
    /// re-fitted until the user zooms or pans.
    #[wasm_bindgen(js_name = setViewport)]
    pub fn set_viewport(&mut self, width: f64, height: f64) {
        self.viewport = (width, height);
        self.show_active(false);
    }

    /// Fit the shown region to the canvas.
    pub fn fit(&mut self) {
        self.show_active(true);
    }

    /// A wheel turn of `delta_y` at screen position (`x`, `y`): zoom there.
    pub fn wheel(&mut self, x: f64, y: f64, delta_y: f64) {
        if let Some(tab) = self.tab_mut() {
            let s = &mut tab.session;
            s.view.zoom_at(x, y, wheel_factor(delta_y));
            s.auto_fit = false;
        }
    }

    /// The mode of the canvas: `navigate`, `crop`, `calibrate`, `pick`, `zone` or `marker`.
    #[wasm_bindgen(js_name = setMode)]
    pub fn set_mode(&mut self, mode: &str) -> bool {
        let Some(mode) = mode_from_name(mode) else {
            self.fail(format!("Unknown mode `{mode}`."));
            return false;
        };
        if self.tab().is_none() {
            return false;
        }
        self.set_mode_inner(mode);
        true
    }

    pub fn mode(&self) -> String {
        self.tab()
            .map(|t| mode_name(t.mode))
            .unwrap_or("navigate")
            .to_string()
    }

    /// The Trace zone brush: 0 include, 1 exclude, 2 eraser; paints in `zone` mode.
    #[wasm_bindgen(js_name = setBrush)]
    pub fn set_brush(&mut self, index: i32) {
        self.brush.mode = editor::brush_mode(index);
        self.set_mode_inner(Mode::Zone);
    }

    /// The brush radius, in image pixels (1 to 100).
    #[wasm_bindgen(js_name = setBrushRadius)]
    pub fn set_brush_radius(&mut self, value: f64) {
        self.brush.radius = editor::slider_radius(value);
    }

    /// A button press at screen position (`x`, `y`). `pan`: Space is held (the press pans, whatever
    /// the mode). `button`: 0 left, 1 middle, 2 right. `ctrl`, `shift`: Ctrl (or Cmd) and Shift
    /// are held, which change the brush of a Zone drag (exclude, erase; Shift wins).
    #[wasm_bindgen(js_name = pointerDown)]
    pub fn pointer_down(
        &mut self,
        button: i32,
        x: f64,
        y: f64,
        pan: bool,
        ctrl: bool,
        shift: bool,
    ) {
        let at = (x, y);
        let Some(tab) = self.tab() else {
            return;
        };
        if tab.drag != Drag::None {
            return;
        }
        self.end_nudge_run();
        if self.tab().is_some_and(|t| t.eyedropper) && !pan && button == BUTTON_LEFT {
            self.sample_colour(at);
            return;
        }
        let (placing, marker_scale) = (self.placing(), self.marker_scale);
        let brush = self.brush.for_drag(ctrl, shift);
        let Some(tab) = self.tab_mut() else {
            return;
        };
        let scene = Scene {
            mode: tab.mode,
            view: &tab.session.view,
            figure: tab.session.figure(),
            active: tab.selection.active,
            placing,
            marker_scale,
            brush,
        };
        let (drag, action) = Drag::press(&scene, pan, button, at);
        tab.drag = drag;
        self.apply_action(action);
    }

    /// The pointer moved to (`x`, `y`) (also with no button down). `alt`: Alt is held.
    #[wasm_bindgen(js_name = pointerMove)]
    pub fn pointer_move(&mut self, x: f64, y: f64, alt: bool) {
        self.hover_alt = alt;
        self.pointer = Some((x, y));
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let s = &mut tab.session;
        if tab.drag.moved(&mut s.view, (x, y)) {
            s.auto_fit = false;
        }
    }

    /// The press in progress was cancelled (the browser's `pointercancel`, or focus lost): the
    /// drag is dropped and nothing is applied.
    #[wasm_bindgen(js_name = pointerCancel)]
    pub fn pointer_cancel(&mut self) {
        if let Some(tab) = self.tab_mut() {
            tab.drag = Drag::None;
        }
    }

    /// The pointer left the canvas.
    #[wasm_bindgen(js_name = pointerLeave)]
    pub fn pointer_leave(&mut self) {
        self.pointer = None;
    }

    /// A button release at (`x`, `y`).
    #[wasm_bindgen(js_name = pointerUp)]
    pub fn pointer_up(&mut self, button: i32, x: f64, y: f64, alt: bool) {
        self.hover_alt = alt;
        let (placing, marker_scale, brush) = (self.placing(), self.marker_scale, self.brush);
        let Some(tab) = self.tab_mut() else {
            return;
        };
        let scene = Scene {
            mode: tab.mode,
            view: &tab.session.view,
            figure: tab.session.figure(),
            active: tab.selection.active,
            placing,
            marker_scale,
            brush,
        };
        let (drag, action) = std::mem::take(&mut tab.drag).release(&scene, button, (x, y));
        tab.drag = drag;
        let action = self.snapped_point_action(action);
        self.apply_action(action);
    }

    /// A key press: `key` is the DOM `KeyboardEvent.key`. Handles Escape, the arrow keys (nudge),
    /// Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z, and Delete or Backspace. Returns what the page does
    /// itself: `save`, `newTab`, `closeTab` or `paste`, else an empty string.
    #[wasm_bindgen(js_name = keyDown)]
    pub fn key_down(&mut self, key: &str, ctrl: bool, shift: bool) -> String {
        match key {
            "Escape" => self.escape(),
            "ArrowLeft" => self.nudge(-1, 0, shift),
            "ArrowRight" => self.nudge(1, 0, shift),
            "ArrowUp" => self.nudge(0, -1, shift),
            "ArrowDown" => self.nudge(0, 1, shift),
            _ => {
                let text = match key {
                    "Delete" => "\u{7f}",
                    "Backspace" => "\u{8}",
                    other => other,
                };
                match editor::shortcut(text, ctrl, shift) {
                    Some(Command::Undo) => {
                        self.history_step(true);
                    }
                    Some(Command::Redo) => {
                        self.history_step(false);
                    }
                    Some(Command::Delete) => {
                        self.delete_selected();
                    }
                    Some(Command::Save) => return "save".into(),
                    Some(Command::NewTab) => return "newTab".into(),
                    Some(Command::CloseTab) => return "closeTab".into(),
                    Some(Command::Paste) => return "paste".into(),
                    None => {}
                }
            }
        }
        String::new()
    }

    /// Delete the selected Point.
    #[wasm_bindgen(js_name = deleteSelected)]
    pub fn delete_selected(&mut self) -> bool {
        let Some(tab) = self.tab() else {
            return false;
        };
        if tab.drag != Drag::None {
            return false;
        }
        match tab.selection.point {
            Some((d, i)) => self.delete_point(d, i),
            None => {
                self.say("No Point selected: click one in Pick mode, or in the point list.");
                false
            }
        }
    }

    /// Arm the one-shot eyedropper: the next left press reads a colour from the image.
    #[wasm_bindgen(js_name = armEyedropper)]
    pub fn arm_eyedropper(&mut self) -> bool {
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        if tab.eyedropper {
            tab.eyedropper = false;
            self.say("Eyedropper cancelled.");
            false
        } else if tab.selection.active.is_none() {
            self.fail("No active Dataset: add or select one first.");
            false
        } else {
            tab.eyedropper = true;
            self.say("Eyedropper: click the image to read a colour. Esc cancels.");
            true
        }
    }

    /// Disarm the eyedropper (a no-op when it is not armed).
    #[wasm_bindgen(js_name = cancelEyedropper)]
    pub fn cancel_eyedropper(&mut self) {
        if let Some(tab) = self.tab_mut()
            && tab.eyedropper
        {
            tab.eyedropper = false;
            self.say("Eyedropper cancelled.");
        }
    }

    /// Whether the active tab's eyedropper is armed.
    #[wasm_bindgen(js_name = eyedropperArmed)]
    pub fn eyedropper_armed(&self) -> bool {
        self.tab().is_some_and(|t| t.eyedropper)
    }

    fn sample_colour(&mut self, at: (f64, f64)) {
        let Some(tab) = self.tab() else {
            return;
        };
        let s = &tab.session;
        let pixel = s
            .view
            .shows(at.0, at.1)
            .then(|| editor::pixel_at(&s.image, s.view.screen_to_image(at.0, at.1)))
            .flatten();
        match pixel {
            Some(colour) => {
                if let Some(tab) = self.tab_mut() {
                    tab.eyedropper = false;
                }
                self.set_colour(colour);
            }
            None => self.fail("Click on the image to read a colour. Esc cancels the eyedropper."),
        }
    }

    // ---- Calibration ----

    /// The Calibrate panel: the run, the four value texts, the status and the four points.
    pub fn calibration(&self) -> Result<JsValue, JsError> {
        let Some(tab) = self.tab() else {
            return Ok(JsValue::NULL);
        };
        let cal = &tab.session.figure().calibration;
        let c = &tab.calibrate;
        let slots = editor::SLOTS
            .iter()
            .map(|&slot| {
                let p = cal.point(slot);
                SlotOut {
                    name: editor::slot_name(slot),
                    set: p.is_some(),
                    px: p.map_or(0.0, |p| p.px),
                    py: p.map_or(0.0, |p| p.py),
                    value: p.map_or(0.0, |p| p.value),
                }
            })
            .collect();
        to_js(&CalibrationOut {
            run: c.run,
            placed: c.pending.len(),
            needed: editor::run_slots(c.shared).len(),
            next_slot: c
                .next_slot()
                .map(|s| editor::run_slot_name(s, c.shared).to_string()),
            values: c.field_texts(cal),
            can_apply: c.can_apply(cal),
            status: editor::calibration_status(cal),
            selected_slot: c.slot.map(editor::slot_name),
            shared_origin: cal.shared_origin,
            rotation_correction: cal.rotation_correction,
            x_log: matches!(cal.x_scale, digiplot_core::AxisScale::Log10),
            y_log: matches!(cal.y_scale, digiplot_core::AxisScale::Log10),
            slots,
        })
    }

    /// The Recalibrate button: a run over the existing Calibration.
    pub fn recalibrate(&mut self) -> bool {
        if self.tab().is_none() {
            return false;
        }
        self.set_mode_inner(Mode::Calibrate);
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let cal = tab.session.figure().calibration.clone();
        tab.calibrate.recalibrate(&cal);
        self.say("Recalibrate: click the points in turn. Esc takes the last one back.");
        true
    }

    /// The four value fields hold these texts now (X1, X2, Y1, Y2): kept with the tab until Apply.
    #[wasm_bindgen(js_name = setCalibrationValues)]
    pub fn set_calibration_values(&mut self, texts: Vec<String>) -> bool {
        let Ok(texts) = four(texts) else {
            return false;
        };
        match self.tab_mut() {
            Some(tab) => {
                tab.calibrate.edited(texts);
                true
            }
            None => false,
        }
    }

    /// Apply the four typed values (X1, X2, Y1, Y2): with a run, with its four placed points.
    #[wasm_bindgen(js_name = applyCalibration)]
    pub fn apply_calibration(&mut self, texts: Vec<String>) -> bool {
        let texts = match four(texts) {
            Ok(t) => t,
            Err(m) => {
                self.fail(format!("Refused: {m}"));
                return false;
            }
        };
        let Some(tab) = self.tab() else {
            return false;
        };
        let was_run = tab.calibrate.run;
        let cal = match tab
            .calibrate
            .apply(&tab.session.figure().calibration, &texts)
        {
            Ok(cal) => cal,
            Err(message) => {
                self.fail(format!("Refused: {message}"));
                return false;
            }
        };
        let edited = self.edit(|p| {
            p.calibration = cal.clone();
            Ok::<_, std::convert::Infallible>(())
        });
        if edited.is_none() {
            return false;
        }
        if let Some(tab) = self.tab_mut() {
            tab.calibrate.applied(&cal);
        }
        self.say(if was_run {
            "Calibration applied."
        } else {
            "Calibration values applied."
        });
        true
    }

    /// An axis scale: `x_axis` or the y axis, log10 or linear.
    #[wasm_bindgen(js_name = setScale)]
    pub fn set_scale(&mut self, x_axis: bool, log: bool) -> bool {
        let scale = if log {
            digiplot_core::AxisScale::Log10
        } else {
            digiplot_core::AxisScale::Linear
        };
        self.edit(|p| {
            if x_axis {
                p.calibration.set_x_scale(scale)
            } else {
                p.calibration.set_y_scale(scale)
            }
        })
        .is_some()
    }

    /// Shared origin: X1 and Y1 share one pixel position (a run takes three clicks).
    #[wasm_bindgen(js_name = setSharedOrigin)]
    pub fn set_shared_origin(&mut self, on: bool) -> bool {
        if self.edit(|p| p.calibration.set_shared_origin(on)).is_none() {
            return false;
        }
        if let Some(tab) = self.tab_mut() {
            let cal = tab.session.figure().calibration.clone();
            tab.calibrate.shared_origin_changed(&cal);
        }
        true
    }

    #[wasm_bindgen(js_name = setRotationCorrection)]
    pub fn set_rotation_correction(&mut self, on: bool) -> bool {
        self.edit(|p| p.calibration.set_rotation_correction(on))
            .is_some()
    }

    /// Clear the Crop region.
    #[wasm_bindgen(js_name = clearCrop)]
    pub fn clear_crop(&mut self) -> bool {
        if self.figure().is_none_or(|p| p.crop.is_none()) {
            return false;
        }
        if self.edit(|p| p.set_crop(None)).is_none() {
            return false;
        }
        self.show_active(true);
        self.say("Crop region cleared.");
        true
    }

    // ---- Datasets and Points ----

    /// The Datasets of the shown Figure: `[{index, name, colour, points, zones, metric,
    /// tolerance, toleranceMax, active}]`.
    pub fn datasets(&self) -> Result<JsValue, JsError> {
        let Some(tab) = self.tab() else {
            return to_js(&Vec::<DatasetOut>::new());
        };
        let figure = tab.session.figure();
        let out: Vec<DatasetOut> = figure
            .datasets
            .iter()
            .enumerate()
            .map(|(i, d)| DatasetOut {
                index: i,
                name: d.name.clone(),
                colour: format_hex(figure.colour_of(i)),
                points: d.points.len(),
                zones: d.zones.len(),
                metric: editor::metric_index(d.effective_metric()),
                tolerance: d.effective_tolerance(),
                tolerance_max: editor::tolerance_max(d.effective_metric()),
                active: tab.selection.active == Some(i),
            })
            .collect();
        to_js(&out)
    }

    /// The point list of the active Dataset: `[{pick, x, y, selected}]`, in Export order once the
    /// Calibration is complete.
    #[wasm_bindgen(js_name = pointRows)]
    pub fn point_rows(&self) -> Result<JsValue, JsError> {
        let (Some(tab), Some(figure)) = (self.tab(), self.figure()) else {
            return to_js(&Vec::<PointRowOut>::new());
        };
        let Some(d) = tab.selection.active else {
            return to_js(&Vec::<PointRowOut>::new());
        };
        let out: Vec<PointRowOut> = editor::point_rows(figure, d)
            .into_iter()
            .map(|r| PointRowOut {
                selected: tab.selection.point == Some((d, r.pick)),
                pick: r.pick,
                x: r.x,
                y: r.y,
            })
            .collect();
        to_js(&out)
    }

    /// The shown Figure as the Project file stores it (`figure.json`), as a plain object.
    #[wasm_bindgen(js_name = figureJson)]
    pub fn figure_json(&self) -> Result<JsValue, JsError> {
        match self.figure() {
            Some(f) => to_js(f),
            None => Ok(JsValue::NULL),
        }
    }

    /// Add a Dataset named `name` (a blank name is refused, as in the desktop app) and make it the
    /// active one.
    #[wasm_bindgen(js_name = addDataset)]
    pub fn add_dataset(&mut self, name: &str) -> bool {
        let Some(tab) = self.tab() else {
            return false;
        };
        let colours = tab.session.image_colours.clone();
        let Some(i) = self.edit(|p| p.add_dataset_with_image_colours(name, &colours)) else {
            return false;
        };
        if let Some(tab) = self.tab_mut() {
            tab.selection.select_dataset(i);
        }
        self.say(format!("Added Dataset {}; it is the active one.", i + 1));
        true
    }

    #[wasm_bindgen(js_name = selectDataset)]
    pub fn select_dataset(&mut self, index: usize) -> bool {
        self.end_nudge_run();
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        if index >= tab.session.figure().datasets.len() {
            return false;
        }
        tab.selection.select_dataset(index);
        true
    }

    /// Select Point `point` of the active Dataset.
    #[wasm_bindgen(js_name = selectPoint)]
    pub fn select_point(&mut self, point: usize) -> bool {
        self.end_nudge_run();
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let Some(d) = tab.selection.active else {
            return false;
        };
        if point >= tab.session.figure().datasets[d].points.len() {
            return false;
        }
        tab.selection.select_point(d, point);
        true
    }

    /// The active Dataset and the selected Point: `{dataset, point}` (each may be null).
    pub fn selection(&self) -> Result<JsValue, JsError> {
        #[derive(Serialize)]
        struct Out {
            dataset: Option<usize>,
            point: Option<usize>,
        }
        let sel = self.tab().map(|t| t.selection).unwrap_or_default();
        to_js(&Out {
            dataset: sel.active,
            point: sel.point.map(|(_, p)| p),
        })
    }

    #[wasm_bindgen(js_name = renameDataset)]
    pub fn rename_dataset(&mut self, name: &str) -> bool {
        let Some(d) = self.tab().and_then(|t| t.selection.active) else {
            return false;
        };
        self.edit(|p| p.rename_dataset(d, name)).is_some()
    }

    #[wasm_bindgen(js_name = deleteDataset)]
    pub fn delete_dataset(&mut self) -> bool {
        let Some(d) = self.tab().and_then(|t| t.selection.active) else {
            return false;
        };
        if self.edit(|p| p.remove_dataset(d)).is_none() {
            return false;
        }
        if let Some(tab) = self.tab_mut() {
            tab.selection.point = None;
        }
        true
    }

    /// Set the active Dataset's colour from `#rrggbb`.
    #[wasm_bindgen(js_name = setColourHex)]
    pub fn set_colour_hex(&mut self, text: &str) -> bool {
        match editor::parse_hex(text) {
            Ok(c) => self.set_colour(c),
            Err(message) => {
                self.fail(message);
                false
            }
        }
    }

    /// The preset swatches of the colour editor, as `r, g, b` triples in one array.
    #[wasm_bindgen(js_name = presetColours)]
    pub fn preset_colours(&self) -> Vec<u8> {
        editor::PRESET_COLOURS.iter().flatten().copied().collect()
    }

    /// The Image colours of the shown region (what the image is mostly made of), as `r, g, b`
    /// triples in one array.
    #[wasm_bindgen(js_name = imageColours)]
    pub fn image_colours(&self) -> Vec<u8> {
        self.tab()
            .map(|t| t.session.image_colours.iter().flatten().copied().collect())
            .unwrap_or_default()
    }

    /// Give the active Dataset the Image colour number `index`.
    #[wasm_bindgen(js_name = colourFromImage)]
    pub fn colour_from_image(&mut self, index: usize) -> bool {
        let colour = self
            .tab()
            .and_then(|t| t.session.image_colours.get(index).copied());
        colour.is_some_and(|c| self.set_colour(c))
    }

    // ---- history ----

    pub fn undo(&mut self) -> bool {
        self.history_step(true)
    }

    pub fn redo(&mut self) -> bool {
        self.history_step(false)
    }

    // ---- Auto-trace and Trace zones ----

    /// The Trace colour metric of the active Dataset: 0 CIELAB delta E, 1 RGB.
    #[wasm_bindgen(js_name = setTraceMetric)]
    pub fn set_trace_metric(&mut self, index: i32) -> bool {
        self.set_trace_settings(Some(editor::metric_from_index(index)), None)
    }

    /// The Trace tolerance of the active Dataset (in the unit of its metric).
    #[wasm_bindgen(js_name = setTraceTolerance)]
    pub fn set_trace_tolerance(&mut self, value: f64) -> bool {
        let metric = self
            .tab()
            .and_then(|t| t.selection.active.map(|d| (t, d)))
            .and_then(|(t, d)| t.session.figure().datasets.get(d))
            .map(|d| d.effective_metric());
        let Some(metric) = metric else {
            return false;
        };
        self.set_trace_settings(None, Some(editor::slider_tolerance(metric, value)))
    }

    /// Auto-trace the active Dataset in its colour (synchronous). `kind`: 0 line, 1 markers;
    /// `n`: the number of Points (empty: the default); `sampling`: 0 even along the curve,
    /// 1 even in x; `replace`: a Dataset that has Points is replaced only with it.
    #[wasm_bindgen(js_name = autoTrace)]
    pub fn auto_trace(
        &mut self,
        kind: i32,
        n: &str,
        sampling: i32,
        follow_hidden: bool,
        replace: bool,
    ) -> bool {
        let n = match editor::parse_trace_n(n) {
            Ok(n) => n,
            Err(message) => {
                self.fail(message);
                return false;
            }
        };
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let Some(d) = tab.selection.active else {
            self.fail("No active Dataset: add or select one first.");
            return false;
        };
        let op = Operation::AutoTrace {
            dataset: DatasetRef::Index(d),
            kind: editor::trace_kind(kind),
            n: Some(n),
            metric: None,
            tolerance: None,
            replace,
            sampling: editor::line_sampling(sampling),
            follow_hidden: Some(follow_hidden),
        };
        let s = &mut tab.session;
        let active = s.active_figure;
        match apply_with_image(&mut s.history, active, op, Some(&s.image)) {
            Ok(outcome) => {
                tab.selection.point = None;
                tab.selection.normalise(tab.session.figure());
                self.say(outcome.message);
                true
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }

    /// Remove every Trace zone of the active Dataset.
    #[wasm_bindgen(js_name = clearZones)]
    pub fn clear_zones(&mut self) -> bool {
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let Some(d) = tab.selection.active else {
            self.fail("No active Dataset: add or select one first.");
            return false;
        };
        let active = tab.session.active_figure;
        match editor::clear_zone_stamps(&mut tab.session.history, active, d) {
            Ok(outcome) => {
                self.say(outcome.message);
                true
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }

    /// The question before the active Dataset's Points are all removed, or "" when the button is
    /// disabled (no active Dataset, or none of its Points to clear).
    #[wasm_bindgen(js_name = clearPointsMessage)]
    pub fn clear_points_message(&self) -> String {
        let Some(tab) = self.tab() else {
            return String::new();
        };
        let Some(d) = tab.selection.active else {
            return String::new();
        };
        let Ok(dataset) = tab.session.figure().dataset(d) else {
            return String::new();
        };
        match editor::clear_points_prompt(&dataset.name, dataset.points.len()) {
            (text, true) => text,
            (_, false) => String::new(),
        }
    }

    /// Remove every Point of the active Dataset (one undo step).
    #[wasm_bindgen(js_name = clearPoints)]
    pub fn clear_points(&mut self) -> bool {
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let Some(d) = tab.selection.active else {
            self.fail("No active Dataset: add or select one first.");
            return false;
        };
        let active = tab.session.active_figure;
        match editor::clear_points(&mut tab.session.history, active, d) {
            Ok(outcome) => {
                tab.selection.point = None;
                self.say(outcome.message);
                true
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }

    // ---- Markers ----

    /// The Markers panel of the active Dataset: `{view, hasDataset, title, addText, canAdd,
    /// canRemove, rows: [{index, x, y, kind, selected}]}`; the rows are the listed markers,
    /// detected then boxed, with their data values (as the Points table shows them).
    pub fn markers(&self) -> Result<JsValue, JsError> {
        let Some(tab) = self.tab() else {
            return Ok(JsValue::NULL);
        };
        let figure = tab.session.figure();
        let active = tab
            .selection
            .active
            .filter(|&d| figure.datasets.get(d).is_some());
        let mut rows = Vec::new();
        let mut selected = Vec::new();
        let mut title = "Markers (no Dataset yet)".to_string();
        if let Some(d) = active {
            selected = tab.marker_selection.rows(figure, d);
            if let Some(list) = figure.datasets[d].markers.as_ref() {
                for (index, m) in list.listed().enumerate() {
                    let (x, y) = match figure.calibration.to_value(m.px, m.py) {
                        Ok((x, y)) => (format_value(x), format_value(y)),
                        Err(_) => (NO_VALUE.to_string(), NO_VALUE.to_string()),
                    };
                    rows.push(MarkerRowOut {
                        index,
                        x,
                        y,
                        kind: if index < list.detected.len() {
                            "detected"
                        } else {
                            "boxed"
                        },
                        selected: selected.contains(&index),
                    });
                }
            }
            title = format!("Markers of {} ({})", figure.datasets[d].name, rows.len());
        }
        let add_text = match (selected.len(), rows.len()) {
            (0, 0) => "Add as Points".to_string(),
            (0, n) => format!("Add all {n} as Points"),
            (n, _) => format!("Add {n} selected as Points"),
        };
        to_js(&MarkersOut {
            view: tab.markers_view,
            has_dataset: active.is_some(),
            title,
            add_text,
            can_add: !rows.is_empty(),
            can_remove: !selected.is_empty(),
            rows,
        })
    }

    /// Show the Markers table (`on`) or the Points table in the Datasets panel.
    #[wasm_bindgen(js_name = setMarkersView)]
    pub fn set_markers_view(&mut self, on: bool) {
        if let Some(tab) = self.tab_mut() {
            tab.markers_view = on;
        }
    }

    /// Detect: rebuild the active Dataset's detected markers from the image (one undo step).
    #[wasm_bindgen(js_name = detectMarkers)]
    pub fn detect_markers(&mut self) -> bool {
        let Some(d) = self.marker_dataset() else {
            return false;
        };
        self.end_nudge_run();
        let op = Operation::DetectMarkers {
            dataset: DatasetRef::Index(d),
        };
        let Some(outcome) = self.marker_op(op) else {
            return false;
        };
        // Detected markers took new indices: no row stays selected.
        if let Some(tab) = self.tab_mut() {
            tab.marker_selection.clear();
        }
        self.say(format!("{}. Ctrl+Z undoes it.", outcome.message));
        true
    }

    /// Add a boxed marker to the active Dataset by a box in image pixels (`x`, `y` the top-left
    /// corner), or select the listed marker already inside it (one undo step for an addition).
    #[wasm_bindgen(js_name = addMarker)]
    pub fn add_marker(&mut self, x: f64, y: f64, width: f64, height: f64) -> bool {
        let Some(d) = self.marker_dataset() else {
            return false;
        };
        self.add_marker_box(d, [x, y, width, height])
    }

    /// Add as Points: a Point at each selected marker of the active Dataset, or at every listed
    /// marker when none is selected (one undo step).
    #[wasm_bindgen(js_name = markersToPoints)]
    pub fn markers_to_points(&mut self) -> bool {
        let Some(d) = self.marker_dataset() else {
            return false;
        };
        self.end_nudge_run();
        let selected = self.selected_marker_rows(d);
        let op = Operation::MarkersToPoints {
            dataset: DatasetRef::Index(d),
            indices: (!selected.is_empty()).then_some(selected),
        };
        let Some(outcome) = self.marker_op(op) else {
            return false;
        };
        self.say(format!("{}. Ctrl+Z undoes it.", outcome.message));
        true
    }

    /// Remove the selected markers of the active Dataset from its list, last first so the indices
    /// still to remove stay valid; each is one undo step.
    #[wasm_bindgen(js_name = removeMarkers)]
    pub fn remove_markers(&mut self) -> bool {
        let Some(d) = self.marker_dataset() else {
            return false;
        };
        self.end_nudge_run();
        let rows = self.selected_marker_rows(d);
        if rows.is_empty() {
            self.fail("Select a marker in the table first (Ctrl+click selects several).");
            return false;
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
        if removed == 0 {
            return false;
        }
        if let Some(tab) = self.tab_mut() {
            tab.marker_selection.clear();
        }
        let steps = if removed == 1 {
            "Ctrl+Z brings it back".to_string()
        } else {
            format!("Ctrl+Z brings them back, one at a time ({removed} steps)")
        };
        self.say(format!(
            "Removed {removed} {}. {steps}.",
            if removed == 1 { "marker" } else { "markers" }
        ));
        true
    }

    /// A click on row `row` of the Markers table (`ctrl`: toggle it in the selection): select it
    /// and pan the view so the marker is at the centre of the canvas (zoom unchanged).
    #[wasm_bindgen(js_name = selectMarker)]
    pub fn select_marker(&mut self, row: usize, ctrl: bool) -> bool {
        self.end_nudge_run();
        let (vw, vh) = self.viewport;
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let Some(d) = tab.selection.active else {
            return false;
        };
        let s = &mut tab.session;
        let Some(m) = s
            .figure()
            .datasets
            .get(d)
            .and_then(|ds| ds.markers.as_ref())
            .and_then(|list| list.listed().nth(row))
        else {
            return false;
        };
        if ctrl {
            tab.marker_selection.toggle(d, row);
        } else {
            tab.marker_selection.only(d, row);
        }
        if tab.marker_selection.rows(s.figure(), d).contains(&row) {
            let (sx, sy) = s.view.image_to_screen(m.px, m.py);
            s.view.pan(vw / 2.0 - sx, vh / 2.0 - sy);
            s.auto_fit = false;
        }
        true
    }

    /// The Auto-trace of the active Dataset as a job for a worker (JSON; see
    /// `digiplot_core::TraceJob`), or "" when refused (the reason is in [`Editor::status`]).
    /// Arguments as [`Editor::auto_trace`]. The metric and tolerance are the Dataset's own.
    #[wasm_bindgen(js_name = traceJob)]
    pub fn trace_job(&mut self, kind: i32, n: &str, sampling: i32, follow_hidden: bool) -> String {
        let n = match editor::parse_trace_n(n) {
            Ok(n) => n,
            Err(message) => {
                self.fail(message);
                return String::new();
            }
        };
        let Some(tab) = self.tab() else {
            return String::new();
        };
        let figure = tab.session.figure();
        let Some(d) = tab.selection.active.filter(|d| *d < figure.datasets.len()) else {
            self.fail("No active Dataset: add or select one first.");
            return String::new();
        };
        let identity = TraceIdentity::of(
            &tab.session.history.project().clone(),
            tab.session.active_figure,
            d,
        );
        let job = TraceJob::new(
            figure,
            d,
            editor::trace_kind(kind),
            (Some(n), editor::line_sampling(sampling)),
            (None, None),
            Some(follow_hidden),
        )
        .with_identity(identity);
        let tab_id = tab.id;
        match serde_json::to_string(&job) {
            Ok(text) => {
                self.trace_tab = Some(tab_id);
                text
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                String::new()
            }
        }
    }

    /// Show `text` in the status line as an error (a failure the page met, such as a worker's).
    #[wasm_bindgen(js_name = reportError)]
    pub fn report_error(&mut self, text: &str) {
        self.fail(text);
    }

    /// Put the Points a worker traced (the JSON `runTraceJob` answered) into Dataset `dataset` of
    /// the Dataset the job was made for: one undo step. `replace`: a Dataset that has Points is
    /// replaced only with it. Refused when the job's tab or Figure is no longer the shown one, or
    /// the Project changed since the job was made.
    #[wasm_bindgen(js_name = applyTrace)]
    pub fn apply_trace(&mut self, output: &str, replace: bool) -> bool {
        let output: TraceOutput = match serde_json::from_str(output) {
            Ok(o) => o,
            Err(e) => {
                self.fail(format!("The traced Points are not valid: {e}."));
                return false;
            }
        };
        let Some(identity) = output.identity else {
            self.fail("The traced Points carry no identity: trace again.");
            return false;
        };
        let made_in = self.trace_tab.take();
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        if made_in != Some(tab.id) || tab.session.active_figure != identity.figure {
            let name = identity.dataset_name;
            self.fail(format!(
                "Refused: the tab or Figure changed while dataset `{name}` was being traced, so the traced Points were not applied; trace again."
            ));
            return false;
        }
        let s = &mut tab.session;
        match apply_traced_points(
            &mut s.history,
            &identity,
            output.points,
            &output.message,
            replace,
        ) {
            Ok(outcome) => {
                tab.selection.point = None;
                tab.selection.normalise(tab.session.figure());
                self.say(outcome.message);
                true
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }

    /// Add a rectangle or circle Trace zone to the active Dataset, in the brush's mode (include,
    /// exclude or erase). `shape`: "rect" (the two corners) or "circle" (the centre and a point of
    /// its rim). Screen positions, as the pointer events: one undo step. `ctrl`, `shift`: the
    /// modifiers held when the drag started, which override the mode as in `pointerDown`.
    #[wasm_bindgen(js_name = addZoneShape)]
    #[allow(clippy::too_many_arguments)] // the JS call is flat: a shape, two corners, two keys
    pub fn add_zone_shape(
        &mut self,
        shape: &str,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        ctrl: bool,
        shift: bool,
    ) -> bool {
        let mode = self.brush.for_drag(ctrl, shift).mode;
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let Some(d) = tab.selection.active else {
            self.fail("No active Dataset: add or select one first.");
            return false;
        };
        let view = &tab.session.view;
        let (a, b) = (view.screen_to_image(x0, y0), view.screen_to_image(x1, y1));
        let shape = match shape {
            "rect" => {
                let r = Rect::from_corners(a, b);
                ZoneShape::Rect {
                    x: r.x,
                    y: r.y,
                    width: r.width,
                    height: r.height,
                }
            }
            "circle" => ZoneShape::Circle {
                cx: a.0,
                cy: a.1,
                radius: (b.0 - a.0).hypot(b.1 - a.1),
            },
            other => {
                self.fail(format!("Unknown zone shape `{other}`."));
                return false;
            }
        };
        let active = tab.session.active_figure;
        match editor::add_zone_stamp(
            &mut tab.session.history,
            active,
            d,
            ZoneStamp { mode, shape },
        ) {
            Ok(outcome) => {
                self.say(outcome.message);
                true
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }

    // ---- metadata ----

    /// The metadata fields of the shown Figure: `[{key, label, text, choices}]`.
    pub fn metadata(&self) -> Result<JsValue, JsError> {
        match self.figure() {
            Some(f) => to_js(&fields_of(&f.metadata, &MetaField::ALL)),
            None => to_js(&Vec::<FieldOut>::new()),
        }
    }

    /// The Shared metadata fields of the Project: `[{key, label, text, choices}]`.
    #[wasm_bindgen(js_name = sharedMetadata)]
    pub fn shared_metadata(&self) -> Result<JsValue, JsError> {
        match self.tab() {
            Some(t) => to_js(&fields_of(
                &editor::shared_metadata(t.session.project()),
                &SHARED_FIELDS,
            )),
            None => to_js(&Vec::<FieldOut>::new()),
        }
    }

    /// Set a metadata field of the shown Figure (`key` as `metadata()` lists it).
    #[wasm_bindgen(js_name = setMetadata)]
    pub fn set_metadata(&mut self, key: &str, text: &str) -> bool {
        let Some(field) = MetaField::from_key(key) else {
            self.fail(format!("Unknown metadata field `{key}`."));
            return false;
        };
        let Some(before) = self.figure().map(|p| p.metadata.clone()) else {
            return false;
        };
        if field_text(&before, field) == text {
            return false;
        }
        self.edit(|p| set_field(&mut p.metadata, field, text))
            .is_some()
    }

    /// Set a Shared metadata field. Returns the offer to apply the new value to the Figures that
    /// still hold the old one (`{field, old, new, figures, message}`), or null when there is none
    /// (or it was refused).
    #[wasm_bindgen(js_name = setSharedMetadata)]
    pub fn set_shared_metadata(&mut self, key: &str, text: &str) -> Result<JsValue, JsError> {
        let Some(field) = MetaField::from_key(key).filter(|f| f.is_shared()) else {
            self.fail(format!("`{key}` is not a Shared metadata field."));
            return Ok(JsValue::NULL);
        };
        let Some(tab) = self.tab_mut() else {
            return Ok(JsValue::NULL);
        };
        let Some(old) = tab.session.project().shared.field_text(field) else {
            return Ok(JsValue::NULL);
        };
        if old == text {
            return Ok(JsValue::NULL);
        }
        if let Err(e) = set_shared_field(&mut tab.session.history, field, text) {
            self.fail(format!("Refused: {e}"));
            return Ok(JsValue::NULL);
        }
        let project = tab.session.project();
        let offer = editor::shared_offer(project, field, &old);
        let out = offer.map(|o| OfferOut {
            field: o.field.key(),
            message: editor::shared_offer_message(&o, project),
            old: o.old,
            new: o.new,
            figures: o.figures,
        });
        match out {
            Some(o) => to_js(&o),
            None => Ok(JsValue::NULL),
        }
    }

    /// The user agreed to give the Figures that hold `old` the Shared value of `key`.
    #[wasm_bindgen(js_name = applyShared)]
    pub fn apply_shared(&mut self, key: &str, old: &str) -> bool {
        let Some(field) = MetaField::from_key(key) else {
            return false;
        };
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        match apply_shared_field(&mut tab.session.history, field, old) {
            Ok(n) => {
                self.say(format!("Applied to {n} Figure(s)."));
                true
            }
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }

    // ---- Figures ----

    /// The Project: name, dirty mark, undo and redo, and its Figures.
    pub fn project(&self) -> Result<JsValue, JsError> {
        let Some(tab) = self.tab() else {
            return Ok(JsValue::NULL);
        };
        let s = &tab.session;
        let project = s.project();
        to_js(&ProjectOut {
            name: project.name.clone(),
            dirty: s.is_dirty(),
            can_undo: s.history.can_undo(),
            can_redo: s.history.can_redo(),
            can_remove_figure: editor::can_remove_figure(project),
            active_figure: s.active_figure,
            figures: project
                .figures
                .iter()
                .enumerate()
                .map(|(index, f)| FigureLabelOut {
                    index,
                    slug: f.slug.clone(),
                    label: editor::figure_label(f),
                    active: index == s.active_figure,
                })
                .collect(),
        })
    }

    /// Add a Figure to the shown Project from the bytes of a PNG or JPEG image and show it
    /// (`name` empty: named after `unix_ms`, like a pasted image). One undo step.
    #[wasm_bindgen(js_name = addFigure)]
    pub fn add_figure(&mut self, name: &str, image: &[u8], unix_ms: f64) -> Result<(), JsError> {
        self.end_nudge_run();
        let name = if name.trim().is_empty() {
            pasted_name(secs(unix_ms))
        } else {
            name.to_string()
        };
        let Some(tab) = self.tab_mut() else {
            return Err(js_err("Open an image or a Project first."));
        };
        let figure =
            Figure::from_image_bytes(tab.session.project(), &name, image).map_err(js_err)?;
        let index = add_figure(&mut tab.session.history, figure)
            .map_err(|e| js_err(format!("Refused: {e}")))?;
        let added = tab.session.project().figures[index].clone();
        tab.storage.add_image(&added, image.to_vec());
        let shown = tab.session.set_active_figure(index, &tab.storage);
        tab.figure_switched();
        let label = editor::figure_label(&added);
        match shown {
            Ok(_) => {
                self.show_active(true);
                self.say(format!("Added Figure {label}."));
                Ok(())
            }
            Err(e) => Err(js_err(format!(
                "Figure {label} was added but cannot be shown: {e}"
            ))),
        }
    }

    /// Show Figure `index` of the Project.
    #[wasm_bindgen(js_name = switchFigure)]
    pub fn switch_figure(&mut self, index: usize) -> bool {
        self.end_nudge_run();
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        match tab.session.set_active_figure(index, &tab.storage) {
            Ok(false) => tab.session.shows_figure(index),
            Ok(true) => {
                tab.figure_switched();
                self.show_active(true);
                true
            }
            Err(e) => {
                self.fail(format!("Cannot show that Figure: {e}"));
                false
            }
        }
    }

    /// Rename the shown Figure (its metadata `figure`; its slug stays).
    #[wasm_bindgen(js_name = renameFigure)]
    pub fn rename_figure(&mut self, name: &str) -> bool {
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let s = &mut tab.session;
        if editor::rename_is_noop(s.figure(), name) {
            return false;
        }
        let active = s.active_figure;
        match rename_figure(&mut s.history, active, name) {
            Ok(()) => true,
            Err(e) => {
                self.fail(format!("Refused: {e}"));
                false
            }
        }
    }

    /// Remove the shown Figure (refused for the last one). One undo step; the Figure's files go
    /// at the next Save.
    #[wasm_bindgen(js_name = removeFigure)]
    pub fn remove_figure(&mut self) -> bool {
        self.end_nudge_run();
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let s = &mut tab.session;
        let figures = &s.project().figures;
        let index = s.active_figure;
        if !editor::can_remove_figure(s.project()) {
            self.fail(ProjectError::LastFigure.to_string());
            return false;
        }
        let slug = figures[index].slug.clone();
        // The next Figure is shown first, so one that cannot be read refuses the removal.
        let next = if index + 1 < figures.len() {
            index + 1
        } else {
            index - 1
        };
        if let Err(e) = s.set_active_figure(next, &tab.storage) {
            self.fail(format!(
                "Not removed: the Figure to show instead cannot be read: {e}"
            ));
            return false;
        }
        tab.figure_switched();
        let s = &mut tab.session;
        // The index of the Figure to remove is where its slug is now.
        let Some(index) = s.project().figures.iter().position(|f| f.slug == slug) else {
            return false;
        };
        if let Err(e) = remove_figure(&mut s.history, index) {
            self.fail(format!("Refused: {e}"));
            return false;
        }
        s.forget_figure(&slug);
        if s.resync(None, &tab.storage).changed {
            tab.figure_switched();
        }
        self.show_active(true);
        self.say("Removed the Figure.");
        true
    }

    // ---- scene data for drawing ----

    /// What to draw: the view, the Calibration crosses, the Points, the Crop region, the Snap
    /// preview (see `SceneOut` in the source for the fields).
    pub fn scene(&self) -> Result<JsValue, JsError> {
        let Some(tab) = self.tab() else {
            return Ok(JsValue::NULL);
        };
        let s = &tab.session;
        let figure = s.figure();
        let view = &s.view;
        let (offset_x, offset_y) = view.offset();

        // In Pick mode the Point being dragged is shown where the release would put it (the Point
        // snap), and what it snapped to is the Snap preview.
        let pick = tab.mode == Mode::Pick && !tab.eyedropper;
        let moving_snap = if pick {
            editor::moving_point_snapped(&tab.drag)
        } else {
            None
        };
        let moving_point = match moving_snap {
            Some((hit, snap)) => Some((hit, (snap.x, snap.y))),
            None => tab.drag.moving_point(),
        };
        let n = figure.datasets.len();
        let order = (0..n)
            .filter(|d| Some(*d) != tab.selection.active)
            .chain(tab.selection.active.filter(|a| *a < n));
        let mut points = Vec::new();
        for d in order {
            let colour = format_hex(figure.colour_of(d));
            for (i, pt) in figure.datasets[d].points.iter().enumerate() {
                let (x, y) = match moving_point {
                    Some((hit, at)) if hit == (d, i) => at,
                    _ => (pt.px, pt.py),
                };
                points.push(PointOut {
                    x,
                    y,
                    dataset: d,
                    index: i,
                    colour: colour.clone(),
                    selected: tab.selection.point == Some((d, i)),
                    active: tab.selection.active == Some(d),
                });
            }
        }

        // The listed markers, small squares in the Dataset colour; the active Dataset's last.
        let marked = tab
            .selection
            .active
            .map(|d| tab.marker_selection.rows(figure, d))
            .unwrap_or_default();
        let order = (0..n)
            .filter(|d| Some(*d) != tab.selection.active)
            .chain(tab.selection.active.filter(|a| *a < n));
        let mut markers = Vec::new();
        for d in order {
            let Some(list) = &figure.datasets[d].markers else {
                continue;
            };
            let colour = format_hex(figure.colour_of(d));
            let active = tab.selection.active == Some(d);
            for (i, m) in list.listed().enumerate() {
                markers.push(MarkerOut {
                    x: m.px,
                    y: m.py,
                    dataset: d,
                    colour: colour.clone(),
                    selected: active && marked.contains(&i),
                    active,
                });
            }
        }
        let marker_drag = tab
            .drag
            .marker_box()
            .and_then(|(_, [a, b])| Rect::from_corners(a, b).intersect(&view.region()))
            .map(RectOut::from);

        let cal = &figure.calibration;
        let moving_cross = tab.drag.moving_cross();
        let mut crosses = Vec::new();
        for slot in editor::SLOTS {
            // With Shared origin on and X1 set, X1 and Y1 are one cross, tagged X1/Y1.
            if editor::shared_cross(cal) && slot == CalibrationSlot::Y1 {
                continue;
            }
            if let Some(pt) = cal.point(slot) {
                let (x, y) = match moving_cross {
                    Some((s, at)) if s == slot => at,
                    _ => (pt.px, pt.py),
                };
                let tag = match (editor::shared_cross(cal), slot, cal.y1) {
                    (true, CalibrationSlot::X1, Some(y1)) => format!(
                        "X1/Y1 = {} / {}",
                        format_value(pt.value),
                        format_value(y1.value)
                    ),
                    _ => format!("{} = {}", editor::slot_name(slot), format_value(pt.value)),
                };
                crosses.push(CrossOut {
                    x,
                    y,
                    tag,
                    pending: false,
                    x_axis: matches!(slot, CalibrationSlot::X1 | CalibrationSlot::X2),
                });
            }
        }
        if tab.mode == Mode::Calibrate && tab.calibrate.run {
            let slots = editor::run_slots(tab.calibrate.shared);
            for (slot, (x, y)) in slots
                .iter()
                .copied()
                .zip(tab.calibrate.pending.iter().copied())
            {
                crosses.push(CrossOut {
                    x,
                    y,
                    tag: format!("{} ?", editor::run_slot_name(slot, tab.calibrate.shared)),
                    pending: true,
                    x_axis: matches!(slot, CalibrationSlot::X1 | CalibrationSlot::X2),
                });
            }
        }

        let crop_drag = match &tab.drag {
            Drag::Crop { start, current } => {
                let a = view.image_to_screen(start.0, start.1);
                let b = view.image_to_screen(current.0, current.1);
                view.drag_area(a, b).map(RectOut::from)
            }
            _ => None,
        };

        // Where the next Calibration click, or the cross being dragged, would land.
        let point_kind = |kind: PointSnapKind| match kind {
            PointSnapKind::MarkerSymbol => "marker",
            PointSnapKind::Vertical => "vertical",
            PointSnapKind::Horizontal => "horizontal",
            PointSnapKind::Crossing => "crossing",
            PointSnapKind::Curve | PointSnapKind::None => "curve",
        };
        let snap_preview = if tab.eyedropper {
            None
        } else if pick {
            // Pick: where the dragged Point or the next click lands, when it snaps to a Marker
            // symbol or a curve.
            let preview = match moving_snap {
                Some((_, snap)) => Some(snap).filter(|s| s.snapped()),
                None => {
                    let hovering = matches!(tab.drag, Drag::None | Drag::Click { .. });
                    let at = self
                        .pointer
                        .filter(|&(x, y)| hovering && view.shows(x, y))
                        .map(|(x, y)| view.screen_to_image(x, y));
                    let active = tab.selection.active.and_then(|d| figure.datasets.get(d));
                    at.and_then(|at| {
                        editor::point_snap_preview(
                            tab.mode,
                            true,
                            &s.image,
                            at,
                            active,
                            view.zoom(),
                            self.snap_options,
                            self.snap,
                            self.hover_alt,
                        )
                    })
                }
            };
            preview.map(|p| SnapOut {
                x: p.x,
                y: p.y,
                kind: point_kind(p.kind),
            })
        } else {
            let cursor = self
                .pointer
                .filter(|&(x, y)| view.shows(x, y))
                .map(|(x, y)| view.screen_to_image(x, y));
            let (slot, shared, at) = match &tab.drag {
                Drag::None | Drag::Click { .. } => {
                    (tab.calibrate.next_slot(), tab.calibrate.shared, cursor)
                }
                drag => {
                    let (slot, at) = drag.moving_cross().unzip();
                    (slot, cal.shared_origin, at)
                }
            };
            at.and_then(|at| {
                editor::snap_preview(
                    tab.mode,
                    slot,
                    true,
                    self.snap_options,
                    self.snap,
                    self.hover_alt,
                    |slot| self.snapped_calibration(slot, shared, at, self.hover_alt),
                )
            })
            .map(|s| SnapOut {
                x: s.at.0,
                y: s.at.1,
                kind: match s.kind {
                    SnapKind::Vertical => "vertical",
                    SnapKind::Horizontal => "horizontal",
                    _ => "crossing",
                },
            })
        };

        let (viewport_width, viewport_height) = self.viewport;
        to_js(&SceneOut {
            mode: mode_name(tab.mode),
            image_width: figure.image_width,
            image_height: figure.image_height,
            view: ViewOut {
                zoom: view.zoom(),
                offset_x,
                offset_y,
                viewport_width,
                viewport_height,
                region: view.region().into(),
            },
            crosses,
            points,
            crop: figure.crop.map(|c| Rect::from(c).into()),
            crop_drag,
            snap_preview,
            markers,
            marker_drag,
            eyedropper: tab.eyedropper,
            pointer: self.pointer,
            brush_radius: self.brush.radius,
        })
    }

    /// The stamps the zone overlay shows: the active Dataset's, with the stroke being painted.
    fn zone_overlay(&self) -> Option<(Rect, Vec<u8>)> {
        let tab = self.tab()?;
        let s = &tab.session;
        let figure = s.figure();
        let stamps = self.zone_stamps()?;
        let (w, h) = s.image.dimensions();
        zone_overlay(&rasterise_zones(&stamps, figure.crop, w, h))
    }

    /// The stamps of the active Dataset's zones with the stroke being painted; `None` without any.
    fn zone_stamps(&self) -> Option<Vec<ZoneStamp>> {
        let tab = self.tab()?;
        let figure = tab.session.figure();
        let d = tab
            .selection
            .active
            .filter(|d| *d < figure.datasets.len())?;
        let mut stamps = figure.datasets[d].zones.clone();
        if let Some((_, stroke)) = tab.drag.painting().filter(|(g, _)| *g == d) {
            stamps.push(stroke);
        }
        (!stamps.is_empty()).then_some(stamps)
    }

    /// A key of what the zone overlay shows: it changes when the active Dataset, its stamps, the
    /// stroke being painted or the Crop region change, so the page redraws the overlay only then
    /// (it is a picture of the whole region). Empty when there is no zone.
    #[wasm_bindgen(js_name = zoneKey)]
    pub fn zone_key(&self) -> String {
        use std::hash::{Hash, Hasher};
        let Some(stamps) = self.zone_stamps() else {
            return String::new();
        };
        let crop = self.figure().and_then(|f| f.crop);
        let text = serde_json::to_string(&(&stamps, crop)).unwrap_or_default();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut hasher);
        format!("{}:{:x}", stamps.len(), hasher.finish())
    }

    /// Where the Trace zone overlay sits, in image pixels (`{x, y, width, height}`), or null when
    /// the active Dataset has no zone. Its pixels are [`Editor::zone_rgba`].
    #[wasm_bindgen(js_name = zoneRect)]
    pub fn zone_rect(&self) -> Result<JsValue, JsError> {
        match self.zone_overlay() {
            Some((rect, _)) => to_js(&RectOut::from(rect)),
            None => Ok(JsValue::NULL),
        }
    }

    /// The Trace zone overlay as RGBA bytes, one pixel per image pixel of [`Editor::zone_rect`]
    /// (green where Auto-trace searches, red where it never does); empty without a zone.
    #[wasm_bindgen(js_name = zoneRgba)]
    pub fn zone_rgba(&self) -> Vec<u8> {
        self.zone_overlay()
            .map(|(_, rgba)| rgba)
            .unwrap_or_default()
    }

    /// The Loupe for the pointer's last position: `{visible, x, y, zoom, imageX, imageY, size}`
    /// (null without a tab). `x`, `y` are its top-left corner on the canvas; `imageX`, `imageY`
    /// the image pixel at its centre. See [`Editor::loupe_sample`].
    pub fn loupe(&self) -> Result<JsValue, JsError> {
        let Some(tab) = self.tab() else {
            return Ok(JsValue::NULL);
        };
        let aiming = matches!(tab.mode, Mode::Calibrate | Mode::Pick);
        let Some(pointer) = self.pointer.filter(|&(x, y)| tab.session.view.shows(x, y)) else {
            return to_js(&LoupeOut {
                visible: false,
                x: 0.0,
                y: 0.0,
                zoom: 0.0,
                image_x: 0.0,
                image_y: 0.0,
                size: editor::view::LOUPE_SIZE,
            });
        };
        let l = tab.session.view.loupe(pointer, self.loupe_factor);
        to_js(&LoupeOut {
            visible: editor::view::loupe_visible(
                self.loupe_factor,
                self.loupe_always,
                aiming,
                true,
            ),
            x: l.x,
            y: l.y,
            zoom: l.zoom,
            image_x: l.image_x,
            image_y: l.image_y,
            size: editor::view::LOUPE_SIZE,
        })
    }

    /// The `size` x `size` image pixels around image pixel (`x`, `y`) as RGBA bytes (what the
    /// Loupe magnifies); pixels off the image are transparent.
    #[wasm_bindgen(js_name = loupeSample)]
    pub fn loupe_sample(&self, x: f64, y: f64, size: u32) -> Vec<u8> {
        let Some(tab) = self.tab() else {
            return Vec::new();
        };
        let image = &tab.session.image;
        let (w, h) = image.dimensions();
        let half = i64::from(size / 2);
        let (cx, cy) = (x.floor() as i64, y.floor() as i64);
        let mut out = Vec::with_capacity(size as usize * size as usize * 4);
        for row in 0..i64::from(size) {
            for col in 0..i64::from(size) {
                let (px, py) = (cx - half + col, cy - half + row);
                if px >= 0 && py >= 0 && px < i64::from(w) && py < i64::from(h) {
                    out.extend_from_slice(&image.get_pixel(px as u32, py as u32).0);
                } else {
                    out.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
        out
    }

    /// The shown Figure's image as stored (PNG or JPEG bytes), for the page to decode and draw.
    #[wasm_bindgen(js_name = imageBytes)]
    pub fn image_bytes(&self) -> Result<Vec<u8>, JsError> {
        let tab = self.tab().ok_or_else(|| js_err("No tab is open."))?;
        tab.storage.read_image(tab.session.figure()).map_err(js_err)
    }

    // ---- exports and Save ----

    /// The Exports of the shown Figure: its JSON, CSV and Overlay as named byte buffers. Fails
    /// while the Calibration is incomplete.
    #[wasm_bindgen(js_name = exportFigure)]
    pub fn export_figure(&self) -> Result<Vec<NamedBytes>, JsError> {
        let tab = self.tab().ok_or_else(|| js_err("No tab is open."))?;
        let figure = tab.session.figure();
        let name = export_name(figure);
        export_figure_bytes(figure, &tab.session.image, &name, self.csv_layout)
            .map_err(js_err)
            .map(|files| {
                files
                    .into_iter()
                    .map(|(name, bytes)| NamedBytes { name, bytes })
                    .collect()
            })
    }

    /// The Exports of every Figure of the Project as named byte buffers. A Figure that cannot be
    /// exported (no Calibration yet) is left out, and the status line says which.
    #[wasm_bindgen(js_name = exportAll)]
    pub fn export_all(&mut self) -> Result<Vec<NamedBytes>, JsError> {
        let tab = self.tab().ok_or_else(|| js_err("No tab is open."))?;
        let out = export_all_bytes(
            tab.session.project(),
            &tab.storage.bytes().files,
            self.csv_layout,
        );
        if !out.skipped.is_empty() {
            let list: Vec<String> = out
                .skipped
                .iter()
                .map(|(slug, reason)| format!("{slug} ({reason})"))
                .collect();
            self.fail(format!("Not exported: {}.", list.join(", ")));
        }
        Ok(out
            .files
            .into_iter()
            .map(|(name, bytes)| NamedBytes { name, bytes })
            .collect())
    }

    /// The Exports of every Figure of the Project as one zip (`<project>-exports.zip`, the files
    /// at its top level). A Figure that cannot be exported (no Calibration yet, no Points) is
    /// left out, and the status line says which. Fails when no Figure can be exported.
    #[wasm_bindgen(js_name = exportAllZip)]
    pub fn export_all_zip(&mut self) -> Result<NamedBytes, JsError> {
        let tab = self.tab().ok_or_else(|| js_err("No tab is open."))?;
        let project = tab.session.project();
        let out =
            export_all_zip(project, &tab.storage.bytes().files, self.csv_layout).map_err(js_err)?;
        let name = export_all_zip_name(&project.name);
        let list: Vec<String> = out
            .skipped
            .iter()
            .map(|(slug, reason)| format!("{slug} ({reason})"))
            .collect();
        if out.names.is_empty() {
            return Err(js_err(format!(
                "Nothing to export: {}.",
                if list.is_empty() {
                    "no Figure".to_string()
                } else {
                    list.join(", ")
                }
            )));
        }
        if !list.is_empty() {
            self.fail(format!("Not exported: {}.", list.join(", ")));
        } else {
            self.say(format!("Exported {} file(s).", out.names.len()));
        }
        Ok(NamedBytes {
            name,
            bytes: out.zip,
        })
    }

    /// The question before the shown Figure is removed.
    #[wasm_bindgen(js_name = removeFigureMessage)]
    pub fn remove_figure_message(&self) -> String {
        self.tab()
            .map(|t| editor::remove_figure_message(t.session.figure()))
            .unwrap_or_default()
    }

    /// Save: the Project as a Project file (`.digiplot.zip`) for the page to download. The
    /// Project is then the state last saved (the dirty mark goes).
    #[wasm_bindgen(js_name = saveProjectFile)]
    pub fn save_project_file(&mut self) -> Result<Vec<u8>, JsError> {
        let tab = self
            .tabs
            .get_mut(self.active)
            .ok_or_else(|| js_err("No tab is open."))?;
        tab.session.save(&mut tab.storage).map_err(js_err)?;
        let name = tab.session.project().name.clone();
        let zip = tab.storage.bytes().to_zip(&name).map_err(js_err)?;
        self.say(format!("Saved {name}."));
        Ok(zip)
    }

    /// The name the Project file is offered under.
    #[wasm_bindgen(js_name = projectFileName)]
    pub fn project_file_name(&self) -> String {
        self.tab()
            .map(|t| {
                format!(
                    "{}{}",
                    t.session.project().name,
                    digiplot_core::project_file::FILE_SUFFIX
                )
            })
            .unwrap_or_default()
    }
}
