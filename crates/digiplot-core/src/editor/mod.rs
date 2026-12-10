//! The UI's interaction logic, without Slint, so it is unit-tested: the mode and pointer state
//! machine of the canvas (what a press, a move and a release do in each mode), hit-testing of
//! Points and Calibration crosses, the click-versus-drag threshold, the Calibration run,
//! the selection, and the text of the side panel's fields (values, snap-x, metadata).
//!
//! Nothing here changes a Figure: a release returns an [`Action`] that `main.rs` applies through
//! core's `History`. Screen positions are logical pixels from the canvas's top-left corner;
//! image positions are pixels of the full source image (see [`View`]).
//!
//! [`session::Session`] is what an open Project keeps besides where it lives: its History, the
//! state last saved, the Figure shown with its view and image, and what is kept for the other
//! Figures. It never touches a file: the host passes it the images it needs.

use crate::{
    Calibration, CalibrationPoint, CalibrationSlot, ColourMetric, Dataset, DatasetRef, Figure,
    History, MarkerList, Metadata, OpError, OpOutcome, Operation, Point, ProjectError, RgbaImage,
    SnapKind, SnapOptions, TraceKind, ZoneMode, ZoneShape, ZoneStamp, apply, export_order,
    format_value, snap_to_line,
};
// The text rules of the fields live in core (an agent's Operations use them too).
pub use crate::{MetaField, UNSET, field_text, format_hex, parse_hex, parse_value, set_field};

pub mod session;
pub mod storage;
pub mod view;
use crate::point_snap::{self, PointSnap, PointSnapKind};
use view::View;

/// A press on a Point or a Calibration cross hits it within this distance, in screen pixels.
pub const HIT_RADIUS: f64 = 8.0;
/// A Calibration click snaps to a line or crossing within this distance, in screen pixels.
pub const SNAP_RADIUS: f64 = 8.0;
/// A pointer that moves less than this (screen pixels) between press and release is a click.
pub const CLICK_SLOP: f64 = 4.0;

/// Mouse buttons as the canvas reports them.
pub const BUTTON_LEFT: i32 = 0;
pub const BUTTON_RIGHT: i32 = 2;

/// Name of the Dataset created by the first Point picked in a Figure without one.
pub const FIRST_DATASET: &str = "dataset 1";

/// What a left press on the canvas does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Left drag pans.
    Navigate,
    /// Left drag sets the Crop region.
    Crop,
    /// Left click places the next point of a Calibration run; otherwise a drag on a cross moves
    /// it (a run ignores the crosses: see [`Scene::placing`]).
    Calibrate,
    /// Left click adds a Point; a drag on a Point moves it; right click on one removes it.
    Pick,
    /// Left drag paints the active Dataset's Trace zone with the [`Brush`].
    Zone,
    /// Left drag draws a box that adds a Marker to the active Dataset's Marker list; a click on a
    /// listed marker selects it.
    Marker,
}

/// The Trace zone brush: what a stroke does (include, exclude, or erase either) and its radius
/// in image pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brush {
    pub mode: ZoneMode,
    pub radius: f64,
}

/// Radius of the brush at start, and the range of the slider, in image pixels.
pub const DEFAULT_BRUSH_RADIUS: f64 = 10.0;
pub const MIN_BRUSH_RADIUS: f64 = 1.0;
pub const MAX_BRUSH_RADIUS: f64 = 100.0;

impl Default for Brush {
    fn default() -> Self {
        Self {
            mode: ZoneMode::Include,
            radius: DEFAULT_BRUSH_RADIUS,
        }
    }
}

impl Brush {
    /// The brush of one Zone drag, given the modifier keys held at its start: Shift erases, Ctrl
    /// (or Cmd) excludes (Shift wins when both are held); else the chosen brush. Only this drag
    /// changes: the chosen brush does not.
    pub fn for_drag(self, ctrl: bool, shift: bool) -> Brush {
        let mode = if shift {
            ZoneMode::Erase
        } else if ctrl {
            ZoneMode::Exclude
        } else {
            self.mode
        };
        Brush { mode, ..self }
    }
}

/// The brush mode of the panel's button `index` (Include, Exclude, Eraser); out of range reads
/// as Include.
pub fn brush_mode(index: i32) -> ZoneMode {
    match index {
        1 => ZoneMode::Exclude,
        2 => ZoneMode::Erase,
        _ => ZoneMode::Include,
    }
}

/// The button index of a brush mode.
pub fn brush_index(mode: ZoneMode) -> i32 {
    match mode {
        ZoneMode::Include => 0,
        ZoneMode::Exclude => 1,
        ZoneMode::Erase => 2,
    }
}

/// A slider position as a brush radius: a whole number within the range.
pub fn slider_radius(value: f64) -> f64 {
    value.round().clamp(MIN_BRUSH_RADIUS, MAX_BRUSH_RADIUS)
}

/// The stamp of a finished stroke: the brush's mode and radius along `points`.
pub fn stroke_stamp(brush: Brush, points: Vec<Point>) -> ZoneStamp {
    ZoneStamp {
        mode: brush.mode,
        shape: ZoneShape::Stroke {
            points,
            radius: brush.radius,
        },
    }
}

/// Add a Trace zone stamp to a Dataset of the Figure at index `figure` through the shared
/// Operation: one undo step.
pub fn add_zone_stamp(
    history: &mut History,
    figure: usize,
    dataset: usize,
    stamp: ZoneStamp,
) -> Result<OpOutcome, OpError> {
    apply(
        history,
        figure,
        Operation::AddZone {
            dataset: DatasetRef::Index(dataset),
            mode: stamp.mode,
            shape: stamp.shape,
        },
    )
}

/// Remove every Trace zone stamp of a Dataset of the Figure at index `figure` through the shared
/// Operation: one undo step.
pub fn clear_zone_stamps(
    history: &mut History,
    figure: usize,
    dataset: usize,
) -> Result<OpOutcome, OpError> {
    apply(
        history,
        figure,
        Operation::ClearZones {
            dataset: DatasetRef::Index(dataset),
        },
    )
}

/// Remove every Point of a Dataset of the Figure at index `figure` through the shared Operation:
/// one undo step. Refused when the Dataset has no Points.
pub fn clear_points(
    history: &mut History,
    figure: usize,
    dataset: usize,
) -> Result<OpOutcome, OpError> {
    apply(
        history,
        figure,
        Operation::ClearPoints {
            dataset: DatasetRef::Index(dataset),
        },
    )
}

/// The "Clear points" button under the Points table: the confirmation text and whether the
/// button is enabled (a Dataset with no Points has nothing to clear).
pub fn clear_points_prompt(dataset_name: &str, points: usize) -> (String, bool) {
    let question = if points == 1 {
        format!("Delete the 1 Point of {dataset_name}?")
    } else {
        format!("Delete all {points} Points of {dataset_name}?")
    };
    (question, points > 0)
}

/// The Calibration points in the order they are set.
pub const SLOTS: [CalibrationSlot; 4] = [
    CalibrationSlot::X1,
    CalibrationSlot::X2,
    CalibrationSlot::Y1,
    CalibrationSlot::Y2,
];

pub fn slot_name(slot: CalibrationSlot) -> &'static str {
    match slot {
        CalibrationSlot::X1 => "X1",
        CalibrationSlot::X2 => "X2",
        CalibrationSlot::Y1 => "Y1",
        CalibrationSlot::Y2 => "Y2",
    }
}

/// The Calibration points a run places, in click order: X1, X2, Y1, Y2, or with Shared origin on
/// X1 (it places Y1 too), X2, Y2.
pub fn run_slots(shared: bool) -> &'static [CalibrationSlot] {
    if shared { &RUN_SLOTS_SHARED } else { &SLOTS }
}

const RUN_SLOTS_SHARED: [CalibrationSlot; 3] = [
    CalibrationSlot::X1,
    CalibrationSlot::X2,
    CalibrationSlot::Y2,
];

/// How a run names the point a click places: `X1/Y1` for the shared click, else the slot's name.
pub fn run_slot_name(slot: CalibrationSlot, shared: bool) -> &'static str {
    if shared && slot == CalibrationSlot::X1 {
        "X1/Y1"
    } else {
        slot_name(slot)
    }
}

/// X1 and Y1 are drawn and hit as one cross: Shared origin is on and X1 is set (without X1, Y1
/// stands alone, so it can still be seen and moved).
pub fn shared_cross(cal: &Calibration) -> bool {
    cal.shared_origin && cal.x1.is_some()
}

/// How many of the four Calibration points are set.
pub fn point_count(cal: &Calibration) -> usize {
    SLOTS.iter().filter(|s| cal.point(**s).is_some()).count()
}

/// The four value texts of a Calibration in slot order, each written so it reads back exactly;
/// empty for a slot that is not set.
pub fn value_texts(cal: &Calibration) -> [String; 4] {
    SLOTS.map(|slot| {
        cal.point(slot)
            .map(|p| p.value.to_string())
            .unwrap_or_default()
    })
}

/// Calibrate mode: the Calibration run and the Calibration cross selected for the arrow keys.
///
/// A run is the four clicks that place X1, X2, Y1 and Y2 in that order (three with Shared origin
/// on: X1/Y1, X2, Y2), then one Apply of their four typed values. Until Apply the placed positions are `pending` and not in the Figure, so
/// a refused Apply leaves the Figure and the run as they were. Without a run, the Calibration
/// is only edited in place: a cross is dragged or nudged, or the four values are re-typed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Calibrate {
    /// The Calibration cross the arrow keys nudge (outside a run).
    pub slot: Option<CalibrationSlot>,
    /// A run is active: the clicks place the pending positions.
    pub run: bool,
    /// Image pixels clicked so far in this run, in [`run_slots`] order (at most four; three with
    /// Shared origin).
    pub pending: Vec<(f64, f64)>,
    /// The Figure's Shared origin: it sets the run's click order. Kept in step with the Figure by
    /// every method that takes its Calibration, and by [`Self::shared_origin_changed`].
    pub shared: bool,
    /// The texts the four value fields start with: the current values (empty if not set).
    pub values: [String; 4],
    /// What the user typed in the four value fields and has not applied: kept here, per tab, so
    /// it comes back when the tab is shown again. Dropped whenever the fields start afresh (a
    /// run starts or ends, Apply, undo or redo, the mode changes).
    pub typed: Option<[String; 4]>,
}

impl Calibrate {
    /// Entering Calibrate mode: a run is active when the Figure has no Calibration points.
    pub fn start(cal: &Calibration) -> Self {
        Self {
            slot: None,
            run: point_count(cal) == 0,
            pending: Vec::new(),
            shared: cal.shared_origin,
            values: value_texts(cal),
            typed: None,
        }
    }

    /// Shared origin was turned on or off: a run's click order changes, so its pending positions
    /// are dropped (the Figure's own Calibration is not touched).
    pub fn shared_origin_changed(&mut self, cal: &Calibration) {
        if self.shared != cal.shared_origin {
            self.pending.clear();
        }
        self.shared = cal.shared_origin;
    }

    /// The four texts the value fields show: what was typed and not applied, else the run's start
    /// texts in a run, else the current values of `cal`.
    pub fn field_texts(&self, cal: &Calibration) -> [String; 4] {
        match &self.typed {
            Some(typed) => typed.clone(),
            None if self.run => self.values.clone(),
            None => value_texts(cal),
        }
    }

    /// The user edited the value fields: these are their four texts now.
    pub fn edited(&mut self, texts: [String; 4]) {
        self.typed = Some(texts);
    }

    /// Start a run over an existing Calibration: its crosses stay in the Figure until Apply, and
    /// the value fields start with the current values.
    pub fn recalibrate(&mut self, cal: &Calibration) {
        self.slot = None;
        self.run = true;
        self.pending.clear();
        self.shared = cal.shared_origin;
        self.values = value_texts(cal);
        self.typed = None;
    }

    /// Abandon the run, keeping the Calibration as it is.
    pub fn cancel_run(&mut self, cal: &Calibration) {
        self.run = false;
        self.pending.clear();
        self.shared = cal.shared_origin;
        self.values = value_texts(cal);
        self.typed = None;
    }

    /// A run is active: every click on the image is for it, even on a cross (X1 and Y1 often
    /// share the origin), so crosses are not hit-tested.
    pub fn placing(&self) -> bool {
        self.run
    }

    /// The slot the next click places; `None` outside a run or once all four are placed.
    pub fn next_slot(&self) -> Option<CalibrationSlot> {
        if self.run {
            run_slots(self.shared).get(self.pending.len()).copied()
        } else {
            None
        }
    }

    /// A click at image pixel `at`: the next pending position.
    pub fn place(&mut self, at: (f64, f64)) -> Result<CalibrationSlot, String> {
        if !self.run {
            return Err(
                "The Calibration is set: drag a cross to move it, or click Recalibrate.".into(),
            );
        }
        let Some(slot) = self.next_slot() else {
            return Err("All points are placed: type the four values, then Apply.".into());
        };
        self.pending.push(at);
        Ok(slot)
    }

    /// Take back the last pending position; the slot it was for.
    pub fn step_back(&mut self) -> Option<CalibrationSlot> {
        self.pending.pop()?;
        run_slots(self.shared).get(self.pending.len()).copied()
    }

    /// After an undo or redo: the pending positions are dropped, and a run goes on only while the
    /// Figure has no Calibration points (undoing the first Calibration places it again).
    pub fn after_history(&mut self, cal: &Calibration) {
        self.pending.clear();
        self.run = point_count(cal) == 0;
        self.shared = cal.shared_origin;
        self.values = value_texts(cal);
        self.typed = None;
        if self.slot.is_some_and(|s| cal.point(s).is_none()) {
            self.slot = None;
        }
    }

    /// The value fields can be applied: all four points are placed in a run, or all four are set
    /// outside one (the values change in place).
    pub fn can_apply(&self, cal: &Calibration) -> bool {
        if self.run {
            self.pending.len() == run_slots(self.shared).len()
        } else {
            point_count(cal) == SLOTS.len()
        }
    }

    /// The Calibration that Apply with the four typed `texts` gives: the pending positions in a
    /// run, else the current positions (so only the values change), over `base`'s axis settings.
    /// Built on a copy, so a refusal (bad value, X1 = X2, log of a value <= 0, incomplete) leaves
    /// `base` and the run untouched.
    pub fn apply(&self, base: &Calibration, texts: &[String; 4]) -> Result<Calibration, String> {
        let mut positions = [(0.0, 0.0); 4];
        if self.run {
            let needed = run_slots(self.shared).len();
            if self.pending.len() < needed {
                let all = if self.shared { "three" } else { "four" };
                return Err(format!(
                    "Place all {all} points first: {} of {needed} placed.",
                    self.pending.len()
                ));
            }
            if self.shared {
                // X1/Y1, X2, Y2: the first click is both X1 and Y1.
                let p = &self.pending;
                positions = [p[0], p[1], p[0], p[2]];
            } else {
                positions.copy_from_slice(&self.pending[..SLOTS.len()]);
            }
        } else {
            for (at, slot) in positions.iter_mut().zip(SLOTS) {
                let p = base.point(slot).ok_or_else(|| {
                    "Calibration incomplete: Recalibrate to place all four points.".to_string()
                })?;
                *at = (p.px, p.py);
            }
        }
        let mut next = base.clone();
        for slot in SLOTS {
            next.clear_point(slot);
        }
        for ((slot, at), text) in SLOTS.iter().zip(positions).zip(texts) {
            let value = parse_value(text).map_err(|e| format!("{}: {e}", slot_name(*slot)))?;
            let point = CalibrationPoint {
                px: at.0,
                py: at.1,
                value,
            };
            next.set_point(*slot, point)
                .map_err(|e| format!("{}: {e}", slot_name(*slot)))?;
        }
        next.to_value(0.0, 0.0)
            .map_err(|e| format!("Not usable: {e}."))?;
        Ok(next)
    }

    /// After the Calibration `cal` was applied: the run is over.
    pub fn applied(&mut self, cal: &Calibration) {
        self.run = false;
        self.pending.clear();
        self.slot = None;
        self.values = value_texts(cal);
        self.typed = None;
    }
}

/// The pixel coordinates a Calibration position is read through, so which of the snapped
/// coordinates count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reads {
    /// Pixel x only (X1, X2): a vertical line or a crossing moves it.
    X,
    /// Pixel y only (Y1, Y2): a horizontal line or a crossing moves it.
    Y,
    /// Both: with Rotation correction on, or for the shared X1/Y1 cross.
    Both,
}

/// What `slot` reads: pixel x for X1 and X2, pixel y for Y1 and Y2, both with `rotation` (Rotation
/// correction on) or for the shared X1/Y1 cross (`shared`: Shared origin on and the slot X1 or
/// Y1, whose click or move places both).
pub fn calibration_reads(slot: CalibrationSlot, shared: bool, rotation: bool) -> Reads {
    let shared_cross = shared && matches!(slot, CalibrationSlot::X1 | CalibrationSlot::Y1);
    match slot {
        _ if rotation || shared_cross => Reads::Both,
        CalibrationSlot::X1 | CalibrationSlot::X2 => Reads::X,
        CalibrationSlot::Y1 | CalibrationSlot::Y2 => Reads::Y,
    }
}

/// A Calibration position after the Snap, and what it snapped to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalibrationSnap {
    /// Image pixel position: the click as it is, or moved onto the line or crossing.
    pub at: (f64, f64),
    /// What the position snapped to, as far as the slot reads it: a line the slot does not read
    /// (a horizontal one for X1) is [`SnapKind::None`] and leaves the position as it is.
    pub kind: SnapKind,
}

/// Where a Calibration click or move at image pixel `at` goes: onto the nearest straight line or
/// crossing of `image` within [`SNAP_RADIUS`] screen pixels (`zoom` screen pixels per image
/// pixel), through [`snap_to_line`]. Nothing moves when `on` (the Snap setting) or
/// [`SnapOptions::grid`] is off, `alt` is held (place freely), `zoom` is not positive or nothing
/// is near. A crossing sets both
/// coordinates; a single line the coordinate it fixes, when `reads` has it (a vertical line
/// snaps X1 and X2, a horizontal one Y1 and Y2; with [`Reads::Both`] either does).
#[allow(clippy::too_many_arguments)]
pub fn snap_calibration(
    image: &RgbaImage,
    reads: Reads,
    at: (f64, f64),
    zoom: f64,
    options: SnapOptions,
    on: bool,
    alt: bool,
) -> CalibrationSnap {
    let unchanged = CalibrationSnap {
        at,
        kind: SnapKind::None,
    };
    if !on || !options.grid || alt || zoom.is_nan() || zoom <= 0.0 {
        return unchanged;
    }
    let snap = snap_to_line(image, at.0, at.1, SNAP_RADIUS / zoom);
    let used = match (snap.kind, reads) {
        (SnapKind::Crossing, _) => SnapKind::Crossing,
        (SnapKind::Vertical, Reads::X | Reads::Both) => SnapKind::Vertical,
        (SnapKind::Horizontal, Reads::Y | Reads::Both) => SnapKind::Horizontal,
        _ => SnapKind::None,
    };
    if used == SnapKind::None {
        return unchanged;
    }
    CalibrationSnap {
        at: (snap.x, snap.y),
        kind: used,
    }
}

/// The Snap preview of Calibrate mode: where the click about to be placed, or the cross being
/// dragged (`slot`: the next slot of the run, or the dragged one), would land on a line or
/// crossing. `inside` is whether the pointer is over the image (a click off it places nothing).
/// `snap` is the Snap of the pointer position for that slot (see [`snap_calibration`]); it is not
/// called, so costs nothing, unless a marker is possible. Nothing shows outside Calibrate mode,
/// without a slot, off the image, with Snap or [`SnapOptions::grid`] off or Alt held (place
/// freely), or when nothing is near: the result is the marker position and what it snapped to,
/// never [`SnapKind::None`].
pub fn snap_preview(
    mode: Mode,
    slot: Option<CalibrationSlot>,
    inside: bool,
    options: SnapOptions,
    on: bool,
    alt: bool,
    snap: impl FnOnce(CalibrationSlot) -> CalibrationSnap,
) -> Option<CalibrationSnap> {
    let slot = slot.filter(|_| mode == Mode::Calibrate && inside && options.grid && on && !alt)?;
    Some(snap(slot)).filter(|s| s.kind != SnapKind::None)
}

/// Why a Pick click was refused instead of placing a Point (see [`resolve_point_click`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickRefusal {
    /// No Marker symbol or curve of the Dataset colour near the click.
    NoMatch,
    /// Snap is on but Markers and Lines are both off: nothing could match.
    OptionsOff,
    /// The active Dataset has no colour to match.
    NoColour,
}

impl PickRefusal {
    /// The status text for the refusal; every one ends by naming Alt.
    pub fn message(self) -> &'static str {
        match self {
            PickRefusal::NoMatch => {
                "No Marker or curve of the Dataset colour near the click: click on one, or hold Alt to place freely."
            }
            PickRefusal::OptionsOff => {
                "Snap has nothing to match, as Markers and Lines are both off: turn one on, turn Snap off, or hold Alt to place freely."
            }
            PickRefusal::NoColour => {
                "The active Dataset has no colour to match: set one, turn Snap off, or hold Alt to place freely."
            }
        }
    }
}

/// Where a Pick click or Point drag at image pixel `at` goes, within [`SNAP_RADIUS`] screen
/// pixels (`zoom` screen pixels per image pixel), by the enabled `options`, tried in this order:
/// Markers (the centre of the Marker symbol of `colour`), then Lines (the centre line of the
/// curve of that colour); both through [`point_snap::snap_point`]. Grid is for the Calibration
/// only ([`snap_calibration`]) and is never tried for a Point, whatever `options.grid` says.
/// `metric` and `tolerance` are the Dataset's own, `None` meaning the defaults Auto-trace uses
/// ([`ColourMetric::default`], its `default_tolerance`). Nothing moves (the result is
/// [`PointSnapKind::None`]) when `on` (the Snap setting) is off, `alt` is held (place freely),
/// `zoom` is not positive, there is no `colour` or nothing is near.
#[allow(clippy::too_many_arguments)]
pub fn snap_point(
    image: &RgbaImage,
    at: (f64, f64),
    colour: Option<[u8; 3]>,
    metric: Option<ColourMetric>,
    tolerance: Option<f64>,
    zoom: f64,
    options: SnapOptions,
    on: bool,
    alt: bool,
) -> PointSnap {
    let unchanged = PointSnap {
        x: at.0,
        y: at.1,
        kind: PointSnapKind::None,
    };
    if !on || alt || zoom.is_nan() || zoom <= 0.0 {
        return unchanged;
    }
    let Some(colour) = colour else {
        return unchanged;
    };
    let radius = SNAP_RADIUS / zoom;
    let metric = metric.unwrap_or_default();
    let tolerance = tolerance.unwrap_or_else(|| metric.default_tolerance());
    let options = SnapOptions {
        grid: false,
        ..options
    };
    let snap = point_snap::snap_point(
        image, at.0, at.1, radius, colour, metric, tolerance, options,
    );
    if snap.snapped() { snap } else { unchanged }
}

/// The listed marker of `list` nearest to `at` within `radius` image pixels of its centre, if
/// any; of markers equally near, the lower position (smaller y, then x), so the result is
/// deterministic. Removed positions are not listed, so they are never found.
fn nearest_listed_marker(list: &MarkerList, at: (f64, f64), radius: f64) -> Option<(f64, f64)> {
    let mut best: Option<(f64, (f64, f64))> = None;
    for m in list.listed() {
        let d = distance(at, (m.px, m.py));
        if d > radius {
            continue;
        }
        let better = match &best {
            None => true,
            Some((bd, (bx, by))) => d < *bd || (d == *bd && (m.py, m.px) < (*by, *bx)),
        };
        if better {
            best = Some((d, (m.px, m.py)));
        }
    }
    best.map(|(_, c)| c)
}

/// [`snap_point`] with the colour, metric and tolerance of `dataset`; no Dataset means no snap.
/// When the Dataset has a Marker list (ADR 0013), the Markers step snaps onto the nearest listed
/// marker within [`SNAP_RADIUS`] screen pixels of the position (a removed one is not listed, a
/// boxed one is) and never detects live; without a list it detects live as [`snap_point`] does.
/// Lines are the same either way; Grid is never tried for a Point.
pub fn snap_dataset_point(
    image: &RgbaImage,
    at: (f64, f64),
    dataset: Option<&Dataset>,
    zoom: f64,
    options: SnapOptions,
    on: bool,
    alt: bool,
) -> PointSnap {
    let Some(d) = dataset else {
        return PointSnap {
            x: at.0,
            y: at.1,
            kind: PointSnapKind::None,
        };
    };
    let mut options = options;
    if let Some(list) = d.markers.as_ref().filter(|_| options.markers) {
        if on
            && !alt
            && zoom.is_finite()
            && zoom > 0.0
            && let Some((x, y)) = nearest_listed_marker(list, at, SNAP_RADIUS / zoom)
        {
            return PointSnap {
                x,
                y,
                kind: PointSnapKind::MarkerSymbol,
            };
        }
        // The list decides the Markers step: no live detection behind it.
        options.markers = false;
    }
    snap_point(
        image,
        at,
        d.colour,
        d.metric,
        d.tolerance,
        zoom,
        options,
        on,
        alt,
    )
}

/// Where a Pick click at image pixel `at` adds its Point to `dataset`: with Snap `on` and no `alt`,
/// onto a Marker symbol (Markers on), else a curve (Lines on), of the Dataset colour (see
/// [`snap_point`]); when none matches the click is refused with the reason. Snap off, Alt held,
/// an unusable `zoom` or no `dataset` place it as clicked.
pub fn resolve_point_click(
    image: &RgbaImage,
    at: (f64, f64),
    dataset: Option<&Dataset>,
    zoom: f64,
    options: SnapOptions,
    on: bool,
    alt: bool,
) -> Result<(f64, f64), PickRefusal> {
    let Some(d) = dataset else {
        return Ok(at);
    };
    if !on || alt || zoom.is_nan() || zoom <= 0.0 {
        return Ok(at);
    }
    if !options.markers && !options.lines {
        return Err(PickRefusal::OptionsOff);
    }
    if d.colour.is_none() {
        return Err(PickRefusal::NoColour);
    }
    let s = snap_dataset_point(image, at, Some(d), zoom, options, on, alt);
    if s.snapped() {
        Ok((s.x, s.y))
    } else {
        Err(PickRefusal::NoMatch)
    }
}

/// The Snap preview of Pick mode: where the click about to add a Point to the active `dataset`
/// would land, on a Marker symbol or a curve (see [`snap_point`]; never a Grid line). `inside` is
/// whether the pointer is over the image. Nothing shows outside Pick mode, off the image, without
/// an active Dataset, with Snap off or Alt held (place freely), or when nothing is near: the
/// result is the marker position and what it snapped to, never [`PointSnapKind::None`].
#[allow(clippy::too_many_arguments)]
pub fn point_snap_preview(
    mode: Mode,
    inside: bool,
    image: &RgbaImage,
    at: (f64, f64),
    dataset: Option<&Dataset>,
    zoom: f64,
    options: SnapOptions,
    on: bool,
    alt: bool,
) -> Option<PointSnap> {
    let dataset = dataset.filter(|_| mode == Mode::Pick && inside && on && !alt)?;
    Some(snap_dataset_point(
        image,
        at,
        Some(dataset),
        zoom,
        options,
        on,
        alt,
    ))
    .filter(|s| s.snapped())
}

/// An [`Action::AddPoint`] with its position resolved through the Snap (see
/// [`resolve_point_click`]) into the `active` Dataset, or an [`Action::PickRefused`] when nothing
/// matches. An [`Action::MovePoint`] is never snapped: the Point lands where it is dropped. Any
/// other action, and an add without an active Dataset, is returned as it is.
#[allow(clippy::too_many_arguments)]
pub fn snap_point_action(
    action: Action,
    image: &RgbaImage,
    figure: &Figure,
    active: Option<usize>,
    zoom: f64,
    options: SnapOptions,
    on: bool,
    alt: bool,
) -> Action {
    match action {
        Action::AddPoint { at } => {
            let d = active.and_then(|i| figure.datasets.get(i));
            match resolve_point_click(image, at, d, zoom, options, on, alt) {
                Ok(at) => Action::AddPoint { at },
                Err(reason) => Action::PickRefused { reason },
            }
        }
        other => other,
    }
}

/// Where the Point being dragged in `drag` is shown: its position as the pointer holds it, never
/// snapped (a moved Point lands exactly where it is dropped, see [`snap_point_action`]), so the
/// [`PointSnapKind`] is always [`PointSnapKind::None`]. `None` unless a Point is being moved.
pub fn moving_point_snapped(drag: &Drag) -> Option<((usize, usize), PointSnap)> {
    let ((dataset, point), at) = drag.moving_point()?;
    Some((
        (dataset, point),
        PointSnap {
            x: at.0,
            y: at.1,
            kind: PointSnapKind::None,
        },
    ))
}

/// The hint under the canvas in Pick mode.
pub const PICK_HINT: &str = "Pick: a click adds a Point to the active Dataset, a drag on a Point moves it, a right click or Delete removes it. With Snap on (View toolbar) a click must land near a Marker symbol (Markers on; a marker of the Dataset's Marker list when it has one) or else a curve (Lines on) of the Dataset colour and goes to its centre, otherwise it is refused; hold Alt to place freely. A drag drops the Point exactly where you release it. Grid is for the Calibration only. Ctrl+Z / Ctrl+Y undo, redo.";

/// The hint under the canvas in Marker mode.
pub const MARKER_HINT: &str = "Marker: drag a box around a Marker symbol of the active Dataset to add it to its Marker list, click a listed marker to select it. Snap's Markers option snaps onto the Marker list when the Dataset has one, and detects live otherwise.";

/// The Trace control's kind choices, in the order of the window's list.
pub fn trace_kind(index: i32) -> TraceKind {
    if index == 1 {
        TraceKind::Markers
    } else {
        TraceKind::Line
    }
}

/// The Trace control's Line sampling choices, in the order of the window's list.
pub fn line_sampling(index: i32) -> crate::LineSampling {
    if index == 1 {
        crate::LineSampling::EvenInX
    } else {
        crate::LineSampling::EvenAlongCurve
    }
}

/// Position of a Line sampling in the window's list.
pub fn line_sampling_index(sampling: crate::LineSampling) -> i32 {
    match sampling {
        crate::LineSampling::EvenAlongCurve => 0,
        crate::LineSampling::EvenInX => 1,
    }
}

/// The number of points the Trace control asks for: empty text is the default.
pub fn parse_trace_n(text: &str) -> Result<usize, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(crate::trace::DEFAULT_POINTS);
    }
    match text.parse::<usize>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err(format!(
            "N must be a whole number of 1 or more, not `{text}`."
        )),
    }
}

/// The Trace control's metric choices, in the order of the window's list: ΔE, RGB.
pub fn metric_from_index(index: i32) -> ColourMetric {
    if index == 1 {
        ColourMetric::Rgb
    } else {
        ColourMetric::DeltaE
    }
}

pub fn metric_index(metric: ColourMetric) -> i32 {
    match metric {
        ColourMetric::DeltaE => 0,
        ColourMetric::Rgb => 1,
    }
}

/// The top of the tolerance slider: it follows the metric (ΔE between black and white is 100,
/// the RGB distance goes to 441.7).
pub fn tolerance_max(metric: ColourMetric) -> f64 {
    match metric {
        ColourMetric::DeltaE => 100.0,
        ColourMetric::Rgb => 442.0,
    }
}

/// A slider position as a tolerance: a whole number, within the metric's range.
pub fn slider_tolerance(metric: ColourMetric, value: f64) -> f64 {
    value.round().clamp(0.0, tolerance_max(metric))
}

/// Add a Dataset that starts with the Auto-trace defaults of the Settings (`trace` is
/// `Settings::new_dataset_trace`), in one Figure edit, so one undo step removes it.
pub fn add_dataset_with_trace_defaults(
    p: &mut Figure,
    name: &str,
    image_colours: &[[u8; 3]],
    trace: (ColourMetric, f64),
) -> Result<usize, ProjectError> {
    let i = p.add_dataset_with_image_colours(name, image_colours)?;
    p.set_trace_settings(i, Some(trace.0), Some(trace.1))?;
    Ok(i)
}

/// One line of the Calibration panel: `px 60.0, py 360.0`, or `not set`.
pub fn slot_text(cal: &Calibration, slot: CalibrationSlot) -> String {
    match cal.point(slot) {
        Some(p) => format!("px {:.1}, py {:.1}", p.px, p.py),
        None => "not set".into(),
    }
}

/// The Calibration in one line: not set, incomplete (older Projects can hold 1 to 3 points),
/// usable, or why the four points do not make a Calibration.
pub fn calibration_status(cal: &Calibration) -> String {
    let missing: Vec<&str> = SLOTS
        .iter()
        .filter(|s| cal.point(**s).is_none())
        .map(|s| slot_name(*s))
        .collect();
    if missing.len() == SLOTS.len() {
        return "Not calibrated.".into();
    }
    if !missing.is_empty() {
        return format!(
            "Calibration incomplete: Recalibrate (missing {}).",
            missing.join(", ")
        );
    }
    match cal.to_value(0.0, 0.0) {
        Ok(_) => "Complete.".into(),
        Err(e) => format!("Not usable: {e}."),
    }
}

/// The preset swatches of the colour editor: core's palette, then eight more.
pub const PRESET_COLOURS: [[u8; 3]; 16] = [
    [230, 25, 75],
    [0, 114, 255],
    [60, 180, 75],
    [245, 130, 48],
    [145, 30, 180],
    [0, 170, 190],
    [160, 110, 20],
    [240, 50, 230],
    [0, 0, 0],
    [128, 128, 128],
    [128, 0, 0],
    [0, 0, 128],
    [128, 128, 0],
    [150, 220, 50],
    [255, 200, 0],
    [250, 190, 212],
];

/// The colour of the source-image pixel under image position `at`, or `None` outside the image.
pub fn pixel_at(image: &crate::RgbaImage, at: (f64, f64)) -> Option<[u8; 3]> {
    let (x, y) = (at.0.floor(), at.1.floor());
    if !(x >= 0.0 && y >= 0.0 && x < f64::from(image.width()) && y < f64::from(image.height())) {
        return None;
    }
    let [r, g, b, _] = image.get_pixel(x as u32, y as u32).0;
    Some([r, g, b])
}

/// Index of the field's value in [`MetaField::choices`] (0, unset, for a text field).
pub fn choice_index(m: &Metadata, field: MetaField) -> i32 {
    let text = field_text(m, field);
    field.choices().iter().position(|c| *c == text).unwrap_or(0) as i32
}

/// A keyboard command of the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    Delete,
    Save,
    /// Open an empty tab (the Start page).
    NewTab,
    /// Close the active tab.
    CloseTab,
    /// Make a Project from the image on the clipboard.
    Paste,
}

/// The command of a key press: Ctrl+Z undo; Ctrl+Y and Ctrl+Shift+Z redo; Ctrl+S save; Ctrl+T
/// new tab; Ctrl+W close the tab; Ctrl+V paste the clipboard's image as a Project; Delete or
/// Backspace delete. `text` is Slint's key text (`"z"`, `"Z"`, `"\u{7f}"` for Delete).
pub fn shortcut(text: &str, ctrl: bool, shift: bool) -> Option<Command> {
    let key = text.to_lowercase();
    match (ctrl, key.as_str()) {
        (true, "z") if shift => Some(Command::Redo),
        (true, "z") => Some(Command::Undo),
        (true, "y") => Some(Command::Redo),
        (true, "s") if !shift => Some(Command::Save),
        (true, "t") if !shift => Some(Command::NewTab),
        (true, "w") if !shift => Some(Command::CloseTab),
        (true, "v") if !shift => Some(Command::Paste),
        (false, "\u{7f}" | "\u{8}") => Some(Command::Delete),
        _ => None,
    }
}

/// One line of the Help > Shortcuts dialog: the keys or mouse action, and what it does.
/// `command` is the keyboard command of [`shortcut`] the line describes, if it is one.
pub struct ShortcutHelp {
    pub keys: &'static str,
    pub action: &'static str,
    #[cfg_attr(not(test), allow(dead_code))]
    pub command: Option<Command>,
}

const fn help(keys: &'static str, action: &'static str) -> ShortcutHelp {
    ShortcutHelp {
        keys,
        action,
        command: None,
    }
}

const fn help_command(keys: &'static str, action: &'static str, command: Command) -> ShortcutHelp {
    ShortcutHelp {
        keys,
        action,
        command: Some(command),
    }
}

/// The keyboard and mouse shortcuts of the canvas, as the Help > Shortcuts dialog lists them.
/// Every command [`shortcut`] accepts has a line here (a test checks it).
pub const SHORTCUT_HELP: [ShortcutHelp; 19] = [
    help("Mouse wheel", "Zoom at the cursor"),
    help("Middle or right drag, Space + drag", "Pan"),
    help("Left drag (Navigate)", "Pan"),
    help(
        "Esc",
        "Cancel a drag, the eyedropper or a Crop; take back the last Calibration cross of a run; deselect",
    ),
    help(
        "Arrow keys, Shift + arrow keys",
        "Nudge the selected Point or Calibration cross by 1 pixel, by 10 with Shift",
    ),
    help(
        "Alt (held)",
        "Place or drag a Calibration point or a Pick Point freely, without Snap",
    ),
    help_command(
        "Delete, Backspace",
        "Remove the selected Point",
        Command::Delete,
    ),
    help_command("Ctrl+Z", "Undo", Command::Undo),
    help_command("Ctrl+Y, Ctrl+Shift+Z", "Redo", Command::Redo),
    help_command("Ctrl+S", "Save the Project", Command::Save),
    help_command("Ctrl+T", "New tab (the Start page)", Command::NewTab),
    help_command("Ctrl+W", "Close the tab", Command::CloseTab),
    help_command(
        "Ctrl+V",
        "Make a Project from the image on the clipboard",
        Command::Paste,
    ),
    help(
        "Ctrl + drag (Zone)",
        "Paint Exclude for that drag, whatever brush is chosen (Cmd on a Mac)",
    ),
    help(
        "Shift + drag (Zone)",
        "Erase for that drag, whatever brush is chosen; Shift wins when Ctrl is held too",
    ),
    help(
        "Click (Pick)",
        "Add a Point to the active Dataset (the other Datasets' Points are locked); clicks and Point drags snap (Snap options: Markers, then Lines) to a Marker symbol or curve of the Dataset colour, else the click is refused (Alt places freely); a dragged Point lands where it is dropped; Grid is for the Calibration only",
    ),
    help(
        "Right click on a Point (Pick)",
        "Remove the Point (active Dataset only)",
    ),
    help(
        "Click (Calibrate)",
        "Place the next Calibration point; it snaps to lines and crossings (Snap with its Grid option on)",
    ),
    help(
        "Drag a cross",
        "Move a Calibration cross (it snaps too, with the Grid option on)",
    ),
];

/// The status line on entering Calibrate mode, and the hint under the canvas.
pub const CALIBRATE_HINT: &str = "Calibrate: click X1, X2, Y1 and Y2 on the image in turn (with Shared origin: X1/Y1, X2 and Y2; Esc takes the last back), type the four values, then Apply. Clicks and cross drags snap to lines and crossings (Snap on the View toolbar, with its Grid option on); hold Alt to place freely. Once set, drag a cross to move it; Recalibrate starts over.";

/// Added to the Calibration panel's hint while points are placed or moved.
pub const CALIBRATE_PANEL_HINT: &str =
    "Snap (with its Grid option on) pulls a click to a line or crossing; hold Alt to place freely.";

/// Image-pixel displacement of an arrow-key nudge: 1 screen pixel (10 with Shift) at `zoom`, in
/// the direction (`dx`, `dy`) of signs on the screen. `None` for a zero direction or no usable zoom.
pub fn nudge_delta(dx: i32, dy: i32, shift: bool, zoom: f64) -> Option<(f64, f64)> {
    if (dx == 0 && dy == 0) || !zoom.is_finite() || zoom <= 0.0 {
        return None;
    }
    let step = if shift { 10.0 } else { 1.0 } / zoom;
    Some((f64::from(dx.signum()) * step, f64::from(dy.signum()) * step))
}

/// The active Dataset and the selected Point (always one of the active Dataset's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub active: Option<usize>,
    pub point: Option<(usize, usize)>,
}

impl Selection {
    /// Make the selection valid for `figure` (after an edit, undo or redo): an active Dataset
    /// whenever there is one, the selected Point only if it exists in the active Dataset.
    pub fn normalise(&mut self, figure: &Figure) {
        let n = figure.datasets.len();
        self.active = (n > 0).then(|| self.active.unwrap_or(0).min(n - 1));
        self.point = self.point.filter(|&(d, p)| {
            Some(d) == self.active && figure.datasets.get(d).is_some_and(|ds| p < ds.points.len())
        });
    }

    pub fn select_point(&mut self, dataset: usize, point: usize) {
        self.active = Some(dataset);
        self.point = Some((dataset, point));
    }

    pub fn select_dataset(&mut self, dataset: usize) {
        if self.active != Some(dataset) {
            self.point = None;
        }
        self.active = Some(dataset);
    }
}

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// True if a pointer that went from `start` to `end` (screen) did not move: a click.
pub fn is_click(start: (f64, f64), end: (f64, f64)) -> bool {
    distance(start, end) <= CLICK_SLOP
}

/// The nearest Point of `datasets` within [`HIT_RADIUS`] times `scale` of the screen position
/// `at`; of Points equally near, the later one (drawn on top).
fn nearest_point(
    figure: &Figure,
    view: &View,
    at: (f64, f64),
    datasets: impl Iterator<Item = usize>,
    scale: f64,
) -> Option<(usize, usize)> {
    let mut best: Option<((usize, usize), f64)> = None;
    for d in datasets {
        for (i, p) in figure.datasets[d].points.iter().enumerate() {
            let dist = distance(view.image_to_screen(p.px, p.py), at);
            if dist <= HIT_RADIUS * scale && best.is_none_or(|(_, b)| dist <= b) {
                best = Some(((d, i), dist));
            }
        }
    }
    best.map(|(hit, _)| hit)
}

/// The Point under the screen position `at`, within [`HIT_RADIUS`] times `scale` (the marker
/// size factor): the nearest Point of the
/// active Dataset if one is in reach, else the nearest of the others. Of Points equally near, the
/// later one (drawn on top). Navigate mode's hit test.
pub fn hit_point(
    figure: &Figure,
    view: &View,
    at: (f64, f64),
    active: Option<usize>,
    scale: f64,
) -> Option<(usize, usize)> {
    let n = figure.datasets.len();
    let active = active.filter(|a| *a < n);
    hit_active_point(figure, view, at, active, scale).or_else(|| {
        nearest_point(
            figure,
            view,
            at,
            (0..n).filter(|d| Some(*d) != active),
            scale,
        )
    })
}

/// Like [`hit_point`], but only the active Dataset's Points: the others are locked. Pick mode's
/// hit test, so a click near another Dataset's Point adds a Point instead of grabbing it.
pub fn hit_active_point(
    figure: &Figure,
    view: &View,
    at: (f64, f64),
    active: Option<usize>,
    scale: f64,
) -> Option<(usize, usize)> {
    let active = active.filter(|a| *a < figure.datasets.len())?;
    nearest_point(figure, view, at, std::iter::once(active), scale)
}

/// The Calibration cross under the screen position `at`, within [`HIT_RADIUS`] times `scale` (the
/// nearest; of crosses equally near, the later slot).
pub fn hit_cross(
    cal: &Calibration,
    view: &View,
    at: (f64, f64),
    scale: f64,
) -> Option<CalibrationSlot> {
    let mut best: Option<(CalibrationSlot, f64)> = None;
    for slot in SLOTS {
        // With Shared origin on and X1 set, X1 and Y1 are one cross, and it is X1.
        if shared_cross(cal) && slot == CalibrationSlot::Y1 {
            continue;
        }
        if let Some(p) = cal.point(slot) {
            let dist = distance(view.image_to_screen(p.px, p.py), at);
            if dist <= HIT_RADIUS * scale && best.is_none_or(|(_, b)| dist <= b) {
                best = Some((slot, dist));
            }
        }
    }
    best.map(|(slot, _)| slot)
}

/// The listed marker of the Dataset `dataset` under the screen position `at`, within
/// [`HIT_RADIUS`] times `scale`: its index in [`MarkerList::listed`]. The nearest wins; of markers
/// equally near, the later one. Marker mode's hit test.
pub fn hit_marker(
    figure: &Figure,
    view: &View,
    at: (f64, f64),
    dataset: usize,
    scale: f64,
) -> Option<usize> {
    let list = figure.datasets.get(dataset)?.markers.as_ref()?;
    let mut best: Option<(usize, f64)> = None;
    for (i, m) in list.listed().enumerate() {
        let dist = distance(view.image_to_screen(m.px, m.py), at);
        if dist <= HIT_RADIUS * scale && best.is_none_or(|(_, b)| dist <= b) {
            best = Some((i, dist));
        }
    }
    best.map(|(i, _)| i)
}

/// The box of a Marker drag between two image positions: the top-left corner and the size, or
/// `None` when it has no positive width and height (the Operation refuses such a box).
fn marker_box(a: (f64, f64), b: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    let (width, height) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
    (width > 0.0 && height > 0.0).then_some((x, y, width, height))
}

/// The pointer drag in progress on the canvas.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Drag {
    #[default]
    None,
    /// Moving the image. It starts panning only once the pointer has moved more than
    /// [`CLICK_SLOP`] from `start`, so a right click (delete) does not nudge the view.
    Pan {
        button: i32,
        start: (f64, f64),
        last: (f64, f64),
        moved: bool,
    },
    /// A left press on empty canvas in Navigate, Pick or Calibrate mode: a click (deselect, add a
    /// Point, place the next point of a Calibration run) on release, or a pan once it moves.
    Click { start: (f64, f64) },
    /// Dragging a Crop region from `start` to `current`, in image pixels so a wheel zoom during
    /// the drag keeps both corners on the image.
    Crop {
        start: (f64, f64),
        current: (f64, f64),
    },
    /// Dragging a Point; `current` is where it would go (image), shown once `moved`.
    MovePoint {
        dataset: usize,
        point: usize,
        start: (f64, f64),
        grab: (f64, f64),
        current: (f64, f64),
        moved: bool,
    },
    /// Dragging a Calibration cross, like [`Drag::MovePoint`].
    MoveCross {
        slot: CalibrationSlot,
        start: (f64, f64),
        grab: (f64, f64),
        current: (f64, f64),
        moved: bool,
    },
    /// Drawing a Marker box on the Dataset `dataset` from `from` to `current` (image pixels, so a
    /// wheel zoom during the drag keeps both corners on the image). `start` is the screen
    /// position of the press and `hit` the listed marker (its index in [`MarkerList::listed`])
    /// pressed on, if any: a release that never `moved` selects it, a drag adds a Marker by box.
    MarkerBox {
        dataset: usize,
        start: (f64, f64),
        from: (f64, f64),
        current: (f64, f64),
        hit: Option<usize>,
        moved: bool,
    },
    /// Painting a Trace zone stroke on the Dataset `dataset`: the image positions the pointer
    /// went through (on the shown region), added to the Dataset as one stamp on release.
    Paint {
        dataset: usize,
        brush: Brush,
        points: Vec<Point>,
    },
}

/// A painted stroke adds a point once the pointer is this far (screen pixels) from the last.
pub const PAINT_STEP: f64 = 2.0;

/// What a press or release asks the App to do. Positions named `at`/`to` are image pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    None,
    SelectPoint {
        dataset: usize,
        point: usize,
    },
    AddPoint {
        at: (f64, f64),
    },
    MovePoint {
        dataset: usize,
        point: usize,
        to: (f64, f64),
    },
    DeletePoint {
        dataset: usize,
        point: usize,
    },
    PlaceCalibration {
        at: (f64, f64),
    },
    SelectSlot(CalibrationSlot),
    /// A click on empty canvas in Navigate mode: clear the selected Point and Calibration cross.
    Deselect,
    MoveCross {
        slot: CalibrationSlot,
        to: (f64, f64),
    },
    /// Set the Crop region: `start` in image pixels, `end` on the screen.
    Crop {
        start: (f64, f64),
        end: (f64, f64),
    },
    /// A click (Pick or Calibrate) off the shown image.
    Outside,
    /// A press in Zone mode with no active Dataset to paint on.
    NoDataset,
    /// A Pick click refused by the Snap: no Point is added (see [`resolve_point_click`]).
    PickRefused {
        reason: PickRefusal,
    },
    /// A finished stroke: add it to the Dataset as one Trace zone stamp.
    Paint {
        dataset: usize,
        stamp: ZoneStamp,
    },
    /// A finished Marker box (Marker mode): add a Marker to the Dataset's Marker list by the
    /// box of top-left corner (`x`, `y`) and size (`width`, `height`), in image pixels.
    AddMarker {
        dataset: usize,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    /// A click on a listed marker (Marker mode): select it; `marker` is its index in
    /// [`MarkerList::listed`].
    SelectMarker {
        dataset: usize,
        marker: usize,
    },
}

/// What the canvas needs to know at a press.
pub struct Scene<'a> {
    pub mode: Mode,
    pub view: &'a View,
    pub figure: &'a Figure,
    pub active: Option<usize>,
    /// A Calibration run is active: every click is for it, even on a cross (X1 and Y1 often
    /// share the origin), so crosses are not hit-tested.
    pub placing: bool,
    /// Marker size factor (Settings): the hit radius grows with the drawn markers.
    pub marker_scale: f64,
    /// The Trace zone brush, for Zone mode.
    pub brush: Brush,
}

impl Drag {
    /// A button press at screen position `at`. `pan`: the press pans whatever the mode (Space
    /// held). Returns the new drag and what to do at once (selecting what was pressed).
    pub fn press(scene: &Scene, pan: bool, button: i32, at: (f64, f64)) -> (Drag, Action) {
        let pan_drag = Drag::Pan {
            button,
            start: at,
            last: at,
            moved: false,
        };
        if pan || button != BUTTON_LEFT {
            return (pan_drag, Action::None);
        }
        let view = scene.view;
        let image_at = view.screen_to_image(at.0, at.1);
        let grab_from = |px: f64, py: f64| (px - image_at.0, py - image_at.1);
        match scene.mode {
            // Select only: a Point or a cross is selected and the press still pans; a press on
            // empty canvas is a click (Deselect) unless it moves, then a pan.
            Mode::Navigate => {
                if let Some((dataset, point)) =
                    hit_point(scene.figure, view, at, scene.active, scene.marker_scale)
                {
                    (pan_drag, Action::SelectPoint { dataset, point })
                } else if let Some(slot) =
                    hit_cross(&scene.figure.calibration, view, at, scene.marker_scale)
                {
                    (pan_drag, Action::SelectSlot(slot))
                } else {
                    (Drag::Click { start: at }, Action::None)
                }
            }
            Mode::Crop => (
                Drag::Crop {
                    start: image_at,
                    current: image_at,
                },
                Action::None,
            ),
            // Only the active Dataset's Points can be grabbed; the others are locked.
            Mode::Pick => {
                match hit_active_point(scene.figure, view, at, scene.active, scene.marker_scale) {
                    Some((dataset, point)) => {
                        let p = scene.figure.datasets[dataset].points[point];
                        (
                            Drag::MovePoint {
                                dataset,
                                point,
                                start: at,
                                grab: grab_from(p.px, p.py),
                                current: (p.px, p.py),
                                moved: false,
                            },
                            Action::SelectPoint { dataset, point },
                        )
                    }
                    None => (Drag::Click { start: at }, Action::None),
                }
            }
            Mode::Zone => match scene.active {
                Some(dataset) => {
                    let points = if view.shows(at.0, at.1) {
                        vec![Point {
                            px: image_at.0,
                            py: image_at.1,
                        }]
                    } else {
                        Vec::new()
                    };
                    (
                        Drag::Paint {
                            dataset,
                            brush: scene.brush,
                            points,
                        },
                        Action::None,
                    )
                }
                None => (Drag::None, Action::NoDataset),
            },
            Mode::Marker => match scene.active.filter(|a| *a < scene.figure.datasets.len()) {
                Some(dataset) => (
                    Drag::MarkerBox {
                        dataset,
                        start: at,
                        from: image_at,
                        current: image_at,
                        hit: hit_marker(scene.figure, view, at, dataset, scene.marker_scale),
                        moved: false,
                    },
                    Action::None,
                ),
                None => (Drag::None, Action::NoDataset),
            },
            Mode::Calibrate if scene.placing => (Drag::Click { start: at }, Action::None),
            Mode::Calibrate => {
                match hit_cross(&scene.figure.calibration, view, at, scene.marker_scale) {
                    Some(slot) => {
                        let p = scene
                            .figure
                            .calibration
                            .point(slot)
                            .expect("a hit cross is set");
                        (
                            Drag::MoveCross {
                                slot,
                                start: at,
                                grab: grab_from(p.px, p.py),
                                current: (p.px, p.py),
                                moved: false,
                            },
                            Action::SelectSlot(slot),
                        )
                    }
                    None => (Drag::Click { start: at }, Action::None),
                }
            }
        }
    }

    /// The pointer moved to screen position `at`; pans `view` for a pan. Returns true if the
    /// view was panned.
    pub fn moved(&mut self, view: &mut View, at: (f64, f64)) -> bool {
        let image_at = view.screen_to_image(at.0, at.1);
        match self {
            Drag::None => false,
            Drag::Pan {
                start, last, moved, ..
            } => {
                *moved = *moved || !is_click(*start, at);
                if !*moved {
                    return false;
                }
                view.pan(at.0 - last.0, at.1 - last.1);
                *last = at;
                true
            }
            Drag::Click { start } => {
                if is_click(*start, at) {
                    return false;
                }
                let start = *start;
                view.pan(at.0 - start.0, at.1 - start.1);
                *self = Drag::Pan {
                    button: BUTTON_LEFT,
                    start,
                    last: at,
                    moved: true,
                };
                true
            }
            Drag::Crop { current, .. } => {
                *current = image_at;
                false
            }
            Drag::Paint { points, .. } => {
                extend_stroke(points, view, at);
                false
            }
            Drag::MarkerBox {
                start,
                current,
                moved,
                ..
            } => {
                *moved = *moved || !is_click(*start, at);
                *current = image_at;
                false
            }
            Drag::MovePoint {
                start,
                grab,
                current,
                moved,
                ..
            }
            | Drag::MoveCross {
                start,
                grab,
                current,
                moved,
                ..
            } => {
                *moved = *moved || !is_click(*start, at);
                *current = (image_at.0 + grab.0, image_at.1 + grab.1);
                false
            }
        }
    }

    /// A button release at screen position `at`. Returns the drag left after it (unchanged if
    /// the release is not the drag's button) and what to do.
    pub fn release(self, scene: &Scene, button: i32, at: (f64, f64)) -> (Drag, Action) {
        let view = scene.view;
        let ends = match &self {
            Drag::None => false,
            Drag::Pan { button: b, .. } => *b == button,
            _ => button == BUTTON_LEFT,
        };
        if !ends {
            return (self, Action::None);
        }
        let action = match self {
            Drag::None => Action::None,
            Drag::Paint {
                dataset,
                brush,
                mut points,
            } => {
                extend_stroke(&mut points, view, at);
                if points.is_empty() {
                    Action::None
                } else {
                    Action::Paint {
                        dataset,
                        stamp: stroke_stamp(brush, points),
                    }
                }
            }
            Drag::MarkerBox {
                dataset,
                start,
                from,
                hit,
                moved,
                ..
            } => {
                if moved || !is_click(start, at) {
                    let to = view.screen_to_image(at.0, at.1);
                    match marker_box(from, to) {
                        Some((x, y, width, height)) => Action::AddMarker {
                            dataset,
                            x,
                            y,
                            width,
                            height,
                        },
                        None => Action::None,
                    }
                } else {
                    match hit {
                        Some(marker) => Action::SelectMarker { dataset, marker },
                        None => Action::None,
                    }
                }
            }
            Drag::Pan { start, moved, .. } => {
                match (scene.mode, button, moved) {
                    // A right click on a Point of the active Dataset deletes it.
                    (Mode::Pick, BUTTON_RIGHT, false) => {
                        match hit_active_point(
                            scene.figure,
                            view,
                            start,
                            scene.active,
                            scene.marker_scale,
                        ) {
                            Some((dataset, point)) => Action::DeletePoint { dataset, point },
                            None => Action::None,
                        }
                    }
                    _ => Action::None,
                }
            }
            Drag::Click { .. } if scene.mode == Mode::Navigate => Action::Deselect,
            Drag::Click { start } => {
                if !view.shows(start.0, start.1) {
                    Action::Outside
                } else {
                    let at = view.screen_to_image(start.0, start.1);
                    match scene.mode {
                        Mode::Pick => Action::AddPoint { at },
                        Mode::Calibrate => Action::PlaceCalibration { at },
                        _ => Action::None,
                    }
                }
            }
            Drag::Crop { start, .. } => Action::Crop { start, end: at },
            Drag::MovePoint {
                dataset,
                point,
                current,
                moved: true,
                ..
            } => Action::MovePoint {
                dataset,
                point,
                to: current,
            },
            Drag::MoveCross {
                slot,
                current,
                moved: true,
                ..
            } => Action::MoveCross { slot, to: current },
            Drag::MovePoint { .. } | Drag::MoveCross { .. } => Action::None,
        };
        (Drag::None, action)
    }

    /// The Point being dragged and where it is shown (image), once it has moved.
    pub fn moving_point(&self) -> Option<((usize, usize), (f64, f64))> {
        match *self {
            Drag::MovePoint {
                dataset,
                point,
                current,
                moved: true,
                ..
            } => Some(((dataset, point), current)),
            _ => None,
        }
    }

    /// The Calibration cross being dragged and where it is shown (image), once it has moved.
    pub fn moving_cross(&self) -> Option<(CalibrationSlot, (f64, f64))> {
        match *self {
            Drag::MoveCross {
                slot,
                current,
                moved: true,
                ..
            } => Some((slot, current)),
            _ => None,
        }
    }

    pub fn is_panning(&self) -> bool {
        matches!(self, Drag::Pan { moved: true, .. })
    }

    /// The Marker box being drawn: its Dataset and the two corners (image pixels), once the
    /// pointer has moved.
    pub fn marker_box(&self) -> Option<(usize, [(f64, f64); 2])> {
        match *self {
            Drag::MarkerBox {
                dataset,
                from,
                current,
                moved: true,
                ..
            } => Some((dataset, [from, current])),
            _ => None,
        }
    }

    /// The Dataset being painted and the stroke so far as a stamp, once it has a point.
    pub fn painting(&self) -> Option<(usize, ZoneStamp)> {
        match self {
            Drag::Paint {
                dataset,
                brush,
                points,
            } if !points.is_empty() => Some((*dataset, stroke_stamp(*brush, points.clone()))),
            _ => None,
        }
    }
}

/// Extend a stroke to screen position `at` if it is on the shown region and [`PAINT_STEP`] away
/// from the last point.
fn extend_stroke(points: &mut Vec<Point>, view: &View, at: (f64, f64)) {
    if !view.shows(at.0, at.1) {
        return;
    }
    let (px, py) = view.screen_to_image(at.0, at.1);
    let far = points
        .last()
        .is_none_or(|last| (last.px - px).hypot(last.py - py) * view.zoom() >= PAINT_STEP);
    if far {
        points.push(Point { px, py });
    }
}

/// One row of the point list: the Point's pick index and its calibrated x and y.
#[derive(Debug, Clone, PartialEq)]
pub struct PointRow {
    pub pick: usize,
    pub x: String,
    pub y: String,
}

/// Text of a value not available yet (incomplete Calibration).
pub const NO_VALUE: &str = "—";

/// The point list of a Dataset: with a complete Calibration, the Points in Export order with
/// their values as the Export writes them; without one, in pick order with [`NO_VALUE`].
pub fn point_rows(figure: &Figure, dataset: usize) -> Vec<PointRow> {
    let Ok(d) = figure.dataset(dataset) else {
        return Vec::new();
    };
    match figure.dataset_values(dataset) {
        Ok(values) => export_order(&values)
            .into_iter()
            .map(|i| PointRow {
                pick: i,
                x: format_value(values[i].0),
                y: format_value(values[i].1),
            })
            .collect(),
        Err(_) => (0..d.points.len())
            .map(|i| PointRow {
                pick: i,
                x: NO_VALUE.into(),
                y: NO_VALUE.into(),
            })
            .collect(),
    }
}

/// A data value for the pointer readout: 4 significant digits, in scientific notation when
/// |v| >= 1e4 or 0 < |v| < 1e-3 (`1.235e4`, `5.000e-4`).
pub fn readout_value(v: f64) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    if v == 0.0 {
        return "0".to_string();
    }
    let sci = format!("{v:.3e}"); // rounded to 4 digits: the exponent is the final one
    let exp: i32 = sci
        .split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .expect("`{:e}` has an integer exponent");
    if !(-3..4).contains(&exp) {
        return sci;
    }
    let decimals = (3 - exp).max(0) as usize;
    format!("{v:.decimals$}")
}

/// The pointer readout beside the mode buttons: `px X, Y` (whole pixels of the full image) and,
/// with a complete Calibration (its Rotation correction included), `  x … y …`. Empty when the
/// pointer is not over the image (`image` is None).
pub fn readout_text(image: Option<(f64, f64)>, calibration: &Calibration) -> String {
    let Some((x, y)) = image else {
        return String::new();
    };
    let mut text = format!("px {}, {}", x.floor() as i64, y.floor() as i64);
    if let Ok((vx, vy)) = calibration.to_value(x, y) {
        text.push_str(&format!(
            "  x {}  y {}",
            readout_value(vx),
            readout_value(vy)
        ));
    }
    text
}

/// The GitHub page that opens a new issue.
pub const REPORT_URL: &str = "https://github.com/rtonneau/digiplot/issues/new";

/// Percent-encode `text` for a URL query value (everything but the unreserved characters).
fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The URL of Help > Report a bug: an empty title and a body prefilled with the version, the OS
/// and the last error message, if any.
pub fn report_url(version: &str, os: &str, last_error: Option<&str>) -> String {
    let mut body = format!("digiplot version: {version}\nOS: {os}\n");
    if let Some(e) = last_error {
        body.push_str(&format!("Last error: {e}\n"));
    }
    body.push_str("\nWhat happened:\n");
    format!("{REPORT_URL}?title=&body={}", url_encode(&body))
}

/// What a row of the Project panel's tree stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    Project,
    Figure,
    Dataset,
}

/// One row of the Project panel's tree: the Project, its Figures, and their Datasets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub kind: TreeKind,
    /// 0 for the Project, 1 for a Figure, 2 for a Dataset.
    pub depth: usize,
    pub label: String,
    /// The number of Points of a Dataset; none for the Project and a Figure.
    pub count: Option<usize>,
    /// The Figure the row is, or belongs to (none for the Project).
    pub figure: Option<usize>,
    /// The Dataset the row is (none for the Project and a Figure).
    pub dataset: Option<usize>,
    /// The row is the active Figure, or the active Dataset of the active Figure.
    pub active: bool,
}

/// The name of a Figure in the window: its metadata `figure`, else its slug.
pub fn figure_label(figure: &Figure) -> String {
    figure
        .metadata
        .figure
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&figure.slug)
        .to_string()
}

/// The rows of the Project panel's tree, in display order: the Project name, then each Figure
/// (display name) with its Datasets (name and Point count) below it. `active_figure` is the
/// Figure the tab shows, `active_dataset` the active Dataset of that Figure.
pub fn tree_rows(
    project: &crate::Project,
    active_figure: usize,
    active_dataset: Option<usize>,
) -> Vec<TreeRow> {
    let mut rows = vec![TreeRow {
        kind: TreeKind::Project,
        depth: 0,
        label: project.name.clone(),
        count: None,
        figure: None,
        dataset: None,
        active: false,
    }];
    for (f, figure) in project.figures.iter().enumerate() {
        let shown = f == active_figure;
        rows.push(TreeRow {
            kind: TreeKind::Figure,
            depth: 1,
            label: figure_label(figure),
            count: None,
            figure: Some(f),
            dataset: None,
            active: shown,
        });
        for (d, dataset) in figure.datasets.iter().enumerate() {
            rows.push(TreeRow {
                kind: TreeKind::Dataset,
                depth: 2,
                label: dataset.name.clone(),
                count: Some(dataset.points.len()),
                figure: Some(f),
                dataset: Some(d),
                active: shown && active_dataset == Some(d),
            });
        }
    }
    rows
}

/// What the status line says of the shown Figure: its name and place among the Figures when
/// the Project has several, else nothing.
pub fn status_figure(project: &crate::Project, active_figure: usize) -> String {
    match project.figures.get(active_figure) {
        Some(figure) if project.figures.len() > 1 => format!(
            "Figure {} ({} of {})",
            figure_label(figure),
            active_figure + 1,
            project.figures.len()
        ),
        _ => String::new(),
    }
}

/// An item of the side toolbar, and so a panel of the side column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidePanel {
    Project,
    Figure,
    Calibration,
    Datasets,
    Metadata,
    Export,
}

impl SidePanel {
    /// The panel shown at startup.
    pub const STARTUP: SidePanel = SidePanel::Calibration;

    /// Position of the item in the toolbar, which is the window's `side-panel` value.
    pub fn index(self) -> i32 {
        match self {
            Self::Project => 0,
            Self::Figure => 1,
            Self::Calibration => 2,
            Self::Datasets => 3,
            Self::Metadata => 4,
            Self::Export => 5,
        }
    }

    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Project),
            1 => Some(Self::Figure),
            2 => Some(Self::Calibration),
            3 => Some(Self::Datasets),
            4 => Some(Self::Metadata),
            5 => Some(Self::Export),
            _ => None,
        }
    }
}

/// The panel shown after a click on a toolbar item: the active item collapses the panel (`None`),
/// any other item opens its own, and a click while collapsed opens it.
pub fn side_panel_after_click(shown: Option<SidePanel>, clicked: SidePanel) -> Option<SidePanel> {
    if shown == Some(clicked) {
        None
    } else {
        Some(clicked)
    }
}

/// The panel shown once the mode is `mode`: entering Crop mode opens Figure (Crop is its button)
/// and entering Calibrate mode opens Calibration; any other change leaves the panel as it is.
pub fn side_panel_after_mode(
    shown: Option<SidePanel>,
    previous: Mode,
    mode: Mode,
) -> Option<SidePanel> {
    match mode {
        _ if mode == previous => shown,
        Mode::Crop => Some(SidePanel::Figure),
        Mode::Calibrate => Some(SidePanel::Calibration),
        _ => shown,
    }
}

/// The label of a Shared metadata field in the Project panel (the Metadata panel's names).
pub fn shared_field_label(field: MetaField) -> &'static str {
    match field {
        MetaField::Paper => "Paper",
        MetaField::Source => "Source",
        MetaField::RecordType => "Type",
        MetaField::XCondition => "x is",
        MetaField::XUnit => "x unit",
        MetaField::YUnit => "y unit",
        MetaField::Page => "Page",
        MetaField::Figure => "Figure",
        MetaField::Note => "Note",
        MetaField::SnapX => "Snap x",
    }
}

/// The Shared metadata of a Project as the window's fields show it: the Metadata a Figure would
/// copy it into (so the field texts and choice indexes are those of the Metadata panel).
pub fn shared_metadata(project: &crate::Project) -> Metadata {
    project.shared.to_metadata()
}

/// Renaming `figure` to `name` changes nothing: the name typed is the label it shows already
/// (the prefilled one, which is the slug while it has no name of its own).
pub fn rename_is_noop(figure: &Figure, name: &str) -> bool {
    name.trim() == figure_label(figure)
}

/// A Figure can be removed unless it is the last one of the Project.
pub fn can_remove_figure(project: &crate::Project) -> bool {
    project.figures.len() > 1
}

/// What the user is asked after a Shared metadata field changed: the Figures that still hold the
/// value it had before, which the new value could be applied to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedOffer {
    pub field: MetaField,
    /// The text of the Shared field before and after the change.
    pub old: String,
    pub new: String,
    /// The Figures (indexes) whose own copy of the field reads `old`.
    pub figures: Vec<usize>,
}

/// The offer to apply the Shared value of `field`, just changed from `old`, to the Figures that
/// still hold `old`; `None` when no Figure does (or the value did not change).
pub fn shared_offer(project: &crate::Project, field: MetaField, old: &str) -> Option<SharedOffer> {
    let new = project.shared.field_text(field)?;
    if new == old {
        return None;
    }
    let figures: Vec<usize> = project
        .figures
        .iter()
        .enumerate()
        .filter(|(_, f)| field_text(&f.metadata, field) == old)
        .map(|(i, _)| i)
        .collect();
    (!figures.is_empty()).then_some(SharedOffer {
        field,
        old: old.to_string(),
        new,
        figures,
    })
}

/// A field text as a sentence shows it: an empty one reads `(empty)`.
fn quoted_value(text: &str) -> String {
    if text.is_empty() {
        "(empty)".to_string()
    } else {
        format!("`{text}`")
    }
}

/// The question of the apply offer: which field changed, from what to what, and the Figures
/// that still hold the old value (named by their labels).
pub fn shared_offer_message(offer: &SharedOffer, project: &crate::Project) -> String {
    let names: Vec<String> = offer
        .figures
        .iter()
        .filter_map(|i| project.figures.get(*i))
        .map(figure_label)
        .collect();
    let (noun, verb) = if names.len() == 1 {
        ("Figure", "holds")
    } else {
        ("Figures", "hold")
    };
    format!(
        "{} of the Shared metadata is now {} (it was {}). New Figures start with it.

{} {noun} still {verb} the old value: {}.

Apply the new value to {} too? (Ctrl+Z undoes it.)",
        shared_field_label(offer.field),
        quoted_value(&offer.new),
        quoted_value(&offer.old),
        names.len(),
        names.join(", "),
        if names.len() == 1 { "it" } else { "them" },
    )
}

/// The question before a Figure is removed.
pub fn remove_figure_message(figure: &Figure) -> String {
    let points: usize = figure.datasets.iter().map(|d| d.points.len()).sum();
    format!(
        "Remove the Figure `{}` ({} Dataset(s), {points} Point(s))? Its folder is deleted at the next Save; Ctrl+Z brings it back until then.",
        figure_label(figure),
        figure.datasets.len(),
    )
}

/// The window's `side-panel` value for the panel shown (-1: collapsed).
pub fn side_panel_index(shown: Option<SidePanel>) -> i32 {
    shown.map_or(-1, SidePanel::index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AxisScale, History, Project};
    use CalibrationSlot::*;

    #[test]
    fn readout_off_image_is_empty() {
        assert_eq!(readout_text(None, &Calibration::new()), "");
    }

    #[test]
    fn readout_pixels_only_without_calibration() {
        assert_eq!(
            readout_text(Some((12.9, 34.2)), &Calibration::new()),
            "px 12, 34"
        );
    }

    fn calibrated() -> Calibration {
        let mut cal = Calibration::new();
        for (slot, px, py, v) in [
            (X1, 0.0, 100.0, 0.0),
            (X2, 100.0, 100.0, 10.0),
            (Y1, 0.0, 100.0, 0.0),
            (Y2, 0.0, 0.0, 1000.0),
        ] {
            cal.set_point(slot, CalibrationPoint { px, py, value: v })
                .unwrap();
        }
        cal
    }

    #[test]
    fn readout_calibrated_shows_values() {
        // x = px / 10, y = 1000 - 10 * py
        assert_eq!(
            readout_text(Some((50.0, 50.0)), &calibrated()),
            "px 50, 50  x 5.000  y 500.0"
        );
    }

    #[test]
    fn readout_scientific_both_ways() {
        assert_eq!(readout_value(12346.0), "1.235e4");
        assert_eq!(readout_value(-12346.0), "-1.235e4");
        assert_eq!(readout_value(0.0005), "5.000e-4");
        assert_eq!(readout_value(0.001), "0.001000");
        assert_eq!(readout_value(9999.0), "9999");
        assert_eq!(readout_value(9999.9), "1.000e4");
        assert_eq!(readout_value(0.0), "0");
        assert_eq!(readout_value(1.23456), "1.235");
    }

    #[test]
    fn report_url_has_empty_title_and_encoded_body() {
        let url = report_url("1.2.3", "windows x86_64", None);
        assert!(url.starts_with("https://github.com/rtonneau/digiplot/issues/new?title=&body="));
        assert!(
            url.contains("digiplot%20version%3A%201.2.3") || url.contains("version%3A%201.2.3")
        );
        assert!(url.contains("OS%3A%20windows%20x86_64"));
        assert!(!url.contains("Last%20error"));
        assert!(!url.contains(' ') && !url.contains('\n'));
    }

    #[test]
    fn report_url_includes_last_error_encoded() {
        let url = report_url("1", "linux", Some("bad & worse: 100%"));
        assert!(url.contains("Last%20error%3A%20bad%20%26%20worse%3A%20100%25"));
        // Only the separator between title and body is a raw `&`.
        assert_eq!(url.matches('&').count(), 1);
    }

    /// A white 400x300 image with lines: vertical x=100 (whole height) and horizontal y=250
    /// (whole width), crossing at (100.5, 250.5); a vertical line at x=300 over rows 100..200 and
    /// a horizontal one at y=50 over columns 150..350, each crossing nothing.
    fn lines_image() -> crate::RgbaImage {
        let mut img = crate::RgbaImage::from_pixel(400, 300, [255, 255, 255, 255].into());
        let black = [0, 0, 0, 255].into();
        for y in 0..300 {
            img.put_pixel(100, y, black);
        }
        for x in 0..400 {
            img.put_pixel(x, 250, black);
        }
        for y in 100..200 {
            img.put_pixel(300, y, black);
        }
        for x in 150..350 {
            img.put_pixel(x, 50, black);
        }
        img
    }

    fn snap(reads: Reads, at: (f64, f64)) -> CalibrationSnap {
        snap_calibration(
            &lines_image(),
            reads,
            at,
            1.0,
            SnapOptions::default(),
            true,
            false,
        )
    }

    #[test]
    fn a_crossing_sets_both_coordinates_whatever_the_slot_reads() {
        for reads in [Reads::X, Reads::Y, Reads::Both] {
            assert_eq!(
                snap(reads, (103.0, 247.0)),
                CalibrationSnap {
                    at: (100.5, 250.5),
                    kind: SnapKind::Crossing
                },
                "{reads:?}"
            );
        }
    }

    #[test]
    fn a_vertical_line_snaps_x_for_the_slots_that_read_x() {
        let at = (303.0, 150.0);
        let snapped = CalibrationSnap {
            at: (300.5, 150.0),
            kind: SnapKind::Vertical,
        };
        let free = CalibrationSnap {
            at,
            kind: SnapKind::None,
        };
        assert_eq!(snap(Reads::X, at), snapped);
        assert_eq!(snap(Reads::Both, at), snapped);
        assert_eq!(snap(Reads::Y, at), free);
    }

    #[test]
    fn a_horizontal_line_snaps_y_for_the_slots_that_read_y() {
        let at = (250.0, 53.0);
        let snapped = CalibrationSnap {
            at: (250.0, 50.5),
            kind: SnapKind::Horizontal,
        };
        let free = CalibrationSnap {
            at,
            kind: SnapKind::None,
        };
        assert_eq!(snap(Reads::Y, at), snapped);
        assert_eq!(snap(Reads::Both, at), snapped);
        assert_eq!(snap(Reads::X, at), free);
    }

    #[test]
    fn nothing_near_leaves_the_click_as_it_is() {
        let at = (200.0, 150.0);
        for reads in [Reads::X, Reads::Y, Reads::Both] {
            assert_eq!(
                snap(reads, at),
                CalibrationSnap {
                    at,
                    kind: SnapKind::None
                }
            );
        }
    }

    #[test]
    fn snap_radius_is_in_screen_pixels() {
        let img = lines_image();
        let x_after = |at_x: f64, zoom: f64| {
            snap_calibration(
                &img,
                Reads::X,
                (at_x, 150.0),
                zoom,
                SnapOptions::default(),
                true,
                false,
            )
            .at
            .0
        };
        // 8 screen px: 8 image px at zoom 1, 4 at zoom 2, 16 at zoom 0.5 (line centre 300.5).
        assert_eq!(x_after(308.0, 1.0), 300.5);
        assert_eq!(x_after(309.5, 1.0), 309.5);
        assert_eq!(x_after(304.0, 2.0), 300.5);
        assert_eq!(x_after(305.5, 2.0), 305.5);
        assert_eq!(x_after(316.0, 0.5), 300.5);
        assert_eq!(x_after(318.0, 0.5), 318.0);
    }

    #[test]
    fn alt_snap_off_or_no_zoom_places_the_click_as_it_is() {
        let img = lines_image();
        let at = (103.0, 247.0);
        let free = CalibrationSnap {
            at,
            kind: SnapKind::None,
        };
        assert_eq!(
            snap_calibration(
                &img,
                Reads::Both,
                at,
                1.0,
                SnapOptions::default(),
                true,
                true
            ),
            free
        );
        assert_eq!(
            snap_calibration(
                &img,
                Reads::Both,
                at,
                1.0,
                SnapOptions::default(),
                false,
                false
            ),
            free
        );
        assert_eq!(
            snap_calibration(
                &img,
                Reads::Both,
                at,
                0.0,
                SnapOptions::default(),
                true,
                false
            ),
            free
        );
        assert_eq!(
            snap_calibration(
                &img,
                Reads::Both,
                at,
                f64::NAN,
                SnapOptions::default(),
                true,
                false
            ),
            free
        );
    }

    /// The preview of a pointer at `at` over `lines_image` for the slot X1 (reads X).
    fn preview(
        mode: Mode,
        slot: Option<CalibrationSlot>,
        inside: bool,
        on: bool,
        alt: bool,
        at: (f64, f64),
    ) -> Option<CalibrationSnap> {
        let img = lines_image();
        snap_preview(mode, slot, inside, SnapOptions::default(), on, alt, |_| {
            snap_calibration(&img, Reads::X, at, 1.0, SnapOptions::default(), on, alt)
        })
    }

    #[test]
    fn the_preview_shows_a_line_and_a_crossing_where_the_click_would_land() {
        let line = preview(Mode::Calibrate, Some(X1), true, true, false, (103.0, 150.0));
        assert_eq!(
            line,
            Some(CalibrationSnap {
                at: (100.5, 150.0),
                kind: SnapKind::Vertical
            })
        );
        let crossing = preview(Mode::Calibrate, Some(X1), true, true, false, (103.0, 247.0));
        assert_eq!(
            crossing,
            Some(CalibrationSnap {
                at: (100.5, 250.5),
                kind: SnapKind::Crossing
            })
        );
        // Both are what the click places, so preview and click agree.
        assert_eq!(
            crossing,
            Some(snap(Reads::X, (103.0, 247.0))),
            "the click snaps to the same position"
        );
    }

    #[test]
    fn the_preview_is_empty_when_nothing_is_near_or_the_line_is_not_read() {
        let nothing = (200.0, 150.0);
        assert_eq!(
            preview(Mode::Calibrate, Some(X1), true, true, false, nothing),
            None
        );
        // A horizontal line does not move X1 (reads X): the click would not move, so no marker.
        let horizontal = (250.0, 53.0);
        assert_eq!(
            preview(Mode::Calibrate, Some(X1), true, true, false, horizontal),
            None
        );
    }

    #[test]
    fn the_preview_is_empty_with_snap_off_alt_held_or_off_the_image() {
        let near = (103.0, 247.0);
        let never = |_: CalibrationSlot| -> CalibrationSnap { panic!("no detection needed") };
        // Snap off, Alt held and outside the image skip the detection altogether.
        assert_eq!(
            snap_preview(
                Mode::Calibrate,
                Some(X1),
                true,
                SnapOptions::default(),
                false,
                false,
                never
            ),
            None
        );
        assert_eq!(
            snap_preview(
                Mode::Calibrate,
                Some(X1),
                true,
                SnapOptions::default(),
                true,
                true,
                never
            ),
            None
        );
        assert_eq!(
            snap_preview(
                Mode::Calibrate,
                Some(X1),
                false,
                SnapOptions::default(),
                true,
                false,
                never
            ),
            None
        );
        // Also through the real Snap.
        assert_eq!(
            preview(Mode::Calibrate, Some(X1), true, false, false, near),
            None
        );
        assert_eq!(
            preview(Mode::Calibrate, Some(X1), true, true, true, near),
            None
        );
    }

    #[test]
    fn the_preview_needs_calibrate_mode_and_a_slot() {
        let near = (103.0, 247.0);
        for mode in [Mode::Navigate, Mode::Crop, Mode::Pick, Mode::Zone] {
            assert_eq!(preview(mode, Some(X1), true, true, false, near), None);
        }
        // No next slot (no run, or all placed).
        assert_eq!(
            preview(Mode::Calibrate, None, true, true, false, near),
            None
        );
    }

    #[test]
    fn rotation_correction_and_the_shared_cross_read_both_coordinates() {
        assert_eq!(calibration_reads(X1, false, false), Reads::X);
        assert_eq!(calibration_reads(X2, false, false), Reads::X);
        assert_eq!(calibration_reads(Y1, false, false), Reads::Y);
        assert_eq!(calibration_reads(Y2, false, false), Reads::Y);
        for slot in [X1, X2, Y1, Y2] {
            assert_eq!(calibration_reads(slot, false, true), Reads::Both);
        }
        // Shared origin: the X1/Y1 cross places both, X2 and Y2 stay on their own axis.
        assert_eq!(calibration_reads(X1, true, false), Reads::Both);
        assert_eq!(calibration_reads(Y1, true, false), Reads::Both);
        assert_eq!(calibration_reads(X2, true, false), Reads::X);
        assert_eq!(calibration_reads(Y2, true, false), Reads::Y);
    }

    #[test]
    fn trace_inputs_read_as_the_agent_tool_does() {
        assert_eq!(trace_kind(0), TraceKind::Line);
        assert_eq!(trace_kind(1), TraceKind::Markers);
        assert_eq!(line_sampling(0), crate::LineSampling::EvenAlongCurve);
        assert_eq!(line_sampling(1), crate::LineSampling::EvenInX);
        assert_eq!(line_sampling_index(line_sampling(1)), 1);
        assert_eq!(line_sampling_index(line_sampling(0)), 0);
        assert_eq!(parse_trace_n(""), Ok(crate::trace::DEFAULT_POINTS));
        assert_eq!(parse_trace_n(" 35 "), Ok(35));
        assert!(parse_trace_n("0").is_err());
        assert!(parse_trace_n("-3").is_err());
        assert!(parse_trace_n("2.5").is_err());
    }

    #[test]
    fn hex_formats_lowercase_and_round_trips() {
        assert_eq!(format_hex([230, 25, 75]), "#e6194b");
        assert_eq!(format_hex([0, 0, 0]), "#000000");
        for c in PRESET_COLOURS {
            assert_eq!(parse_hex(&format_hex(c)), Ok(c));
        }
    }

    #[test]
    fn presets_are_sixteen_distinct_colours() {
        let mut all = PRESET_COLOURS.to_vec();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 16);
    }

    #[test]
    fn pixel_lookup_uses_the_pixel_containing_the_position() {
        let mut image = crate::RgbaImage::new(4, 3);
        image.get_pixel_mut(0, 0).0 = [1, 2, 3, 255];
        image.get_pixel_mut(3, 2).0 = [9, 8, 7, 255];
        assert_eq!(pixel_at(&image, (0.0, 0.0)), Some([1, 2, 3]));
        assert_eq!(pixel_at(&image, (0.99, 0.5)), Some([1, 2, 3]));
        assert_eq!(pixel_at(&image, (3.5, 2.5)), Some([9, 8, 7]));
        assert_eq!(pixel_at(&image, (4.0, 1.0)), None);
        assert_eq!(pixel_at(&image, (1.0, 3.0)), None);
        assert_eq!(pixel_at(&image, (-0.1, 1.0)), None);
        assert_eq!(pixel_at(&image, (f64::NAN, 1.0)), None);
    }

    fn cp(px: f64, py: f64, value: f64) -> CalibrationPoint {
        CalibrationPoint { px, py, value }
    }

    /// x: px 100 → 0, px 500 → 100; y: py 400 → 0, py 100 → 30. Datasets A (2 Points), B (1).
    fn figure() -> Figure {
        let mut p = Figure::new("fig");
        let c = &mut p.calibration;
        c.set_point(X1, cp(100.0, 400.0, 0.0)).unwrap();
        c.set_point(X2, cp(500.0, 400.0, 100.0)).unwrap();
        c.set_point(Y1, cp(100.0, 400.0, 0.0)).unwrap();
        c.set_point(Y2, cp(100.0, 100.0, 30.0)).unwrap();
        let a = p.add_dataset("A").unwrap();
        p.add_point(a, 300.0, 200.0).unwrap(); // (50, 20)
        p.add_point(a, 200.0, 300.0).unwrap(); // (25, 10)
        let b = p.add_dataset("B").unwrap();
        p.add_point(b, 302.0, 200.0).unwrap(); // 2 px right of A's first
        p
    }

    /// A view at zoom 2, offset (10, 20).
    fn view() -> View {
        let mut v = View::new(600.0, 500.0);
        v.zoom_at(0.0, 0.0, 2.0);
        v.pan(10.0, 20.0);
        v
    }

    fn screen(v: &View, px: f64, py: f64) -> (f64, f64) {
        v.image_to_screen(px, py)
    }

    fn scene<'a>(mode: Mode, view: &'a View, figure: &'a Figure) -> Scene<'a> {
        Scene {
            mode,
            view,
            figure,
            active: Some(0),
            placing: false,
            marker_scale: 1.0,
            brush: Brush::default(),
        }
    }

    /// Drag from `from` to `to` (image pixels, at zoom 1 and no offset: screen = image) in Zone
    /// mode with `brush`, returning what the release asks for.
    fn paint(
        figure: &Figure,
        active: Option<usize>,
        brush: Brush,
        path: &[(f64, f64)],
    ) -> (Drag, Action) {
        let mut v = View::new(60.0, 60.0);
        let shown = v.clone();
        let s = Scene {
            active,
            brush,
            ..scene(Mode::Zone, &shown, figure)
        };
        let (mut d, action) = Drag::press(&s, false, BUTTON_LEFT, path[0]);
        assert_eq!(action, Action::None);
        for at in &path[1..] {
            assert!(!d.moved(&mut v, *at), "painting never pans");
        }
        d.release(&s, BUTTON_LEFT, *path.last().unwrap())
    }

    #[test]
    fn a_painted_stroke_becomes_one_undoable_stamp_that_trace_honours() {
        use crate::{DatasetRef, Operation, RgbaImage, apply_with_image};

        // Two 10 px markers of the Dataset colour, at (20..30, 20..30) and (40..50, 40..50).
        let mut img = RgbaImage::from_pixel(60, 60, [255, 255, 255, 255].into());
        for o in [20, 40] {
            for y in o..o + 10 {
                for x in o..o + 10 {
                    img.put_pixel(x, y, [0, 200, 200, 255].into());
                }
            }
        }
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |p| {
            let d = p.add_dataset("OH")?;
            p.set_dataset_colour(d, [0, 200, 200])
        })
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
                    sampling: crate::LineSampling::default(),
                    follow_hidden: None,
                },
                Some(&img),
            )
            .unwrap()
        };
        assert_eq!(trace(&mut h).new_points.len(), 2);

        // Dragging with the Include brush: a press, two moves and a release are one stamp, the
        // points in image pixels, the brush's radius.
        let brush = Brush {
            mode: ZoneMode::Include,
            radius: 8.0,
        };
        let path = [(42.0, 45.0), (45.0, 45.0), (48.0, 45.0)];
        let (d, action) = paint(&h.project().figures[0], Some(0), brush, &path);
        assert_eq!(d, Drag::None);
        let Action::Paint { dataset, stamp } = action else {
            panic!("a stroke was expected: {action:?}");
        };
        assert_eq!(dataset, 0);
        assert_eq!(stamp.mode, ZoneMode::Include);
        assert_eq!(
            stamp.shape,
            ZoneShape::Stroke {
                points: path.iter().map(|&(px, py)| Point { px, py }).collect(),
                radius: 8.0,
            }
        );
        let o = add_zone_stamp(&mut h, 0, dataset, stamp.clone()).unwrap();
        assert!(o.changed && o.message.contains("include"), "{o:?}");
        assert_eq!(h.project().figures[0].datasets[0].zones, [stamp]);

        // Trace now searches only the painted marker.
        let o = trace(&mut h);
        assert_eq!(o.new_points.len(), 1);
        let p = h.project().figures[0].datasets[0].points[0];
        assert!(
            (40.0..50.0).contains(&p.px) && (40.0..50.0).contains(&p.py),
            "{p:?}"
        );

        // The stroke was one step: undoing the trace and then the stamp restores the whole line.
        assert!(h.undo());
        assert!(h.undo());
        assert!(h.project().figures[0].datasets[0].zones.is_empty());
        assert_eq!(trace(&mut h).new_points.len(), 2);
        assert!(h.undo());
        assert!(h.redo());
        assert!(h.redo());
        assert_eq!(h.project().figures[0].datasets[0].zones.len(), 1);

        // An Exclude stroke over the include replaces it: the other marker is the one found.
        let click = |h: &History, mode, at: (f64, f64)| {
            let brush = Brush { mode, radius: 12.0 };
            match paint(&h.project().figures[0], Some(0), brush, &[at]) {
                (_, Action::Paint { dataset: 0, stamp }) => stamp,
                other => panic!("a click paints a disc: {other:?}"),
            }
        };
        let stamp = click(&h, ZoneMode::Exclude, (45.0, 45.0));
        assert_eq!(
            stamp.shape,
            ZoneShape::Stroke {
                points: vec![Point { px: 45.0, py: 45.0 }],
                radius: 12.0,
            }
        );
        add_zone_stamp(&mut h, 0, 0, stamp).unwrap();
        assert_eq!(trace(&mut h).new_points.len(), 1);
        let p = h.project().figures[0].datasets[0].points[0];
        assert!(
            (20.0..30.0).contains(&p.px) && (20.0..30.0).contains(&p.py),
            "{p:?}"
        );

        // Painting the include back over the exclude replaces it again.
        let stamp = click(&h, ZoneMode::Include, (45.0, 45.0));
        add_zone_stamp(&mut h, 0, 0, stamp).unwrap();
        assert_eq!(trace(&mut h).new_points.len(), 1);
        let p = h.project().figures[0].datasets[0].points[0];
        assert!((40.0..50.0).contains(&p.px), "{p:?}");

        // The Eraser removes either colour: with the zones erased the whole line is traced.
        let stamp = click(&h, ZoneMode::Erase, (45.0, 45.0));
        add_zone_stamp(&mut h, 0, 0, stamp).unwrap();
        assert_eq!(h.project().figures[0].datasets[0].zones.len(), 4);
        assert_eq!(trace(&mut h).new_points.len(), 2);

        // Clear zones empties the list in one undo step.
        let o = clear_zone_stamps(&mut h, 0, 0).unwrap();
        assert!(o.message.contains("4 zone stamps"), "{o:?}");
        assert!(h.project().figures[0].datasets[0].zones.is_empty());
        assert!(h.undo());
        assert_eq!(h.project().figures[0].datasets[0].zones.len(), 4);
    }

    #[test]
    fn clear_points_helper_clears_in_one_undo_step() {
        let mut h = History::new(Project::new("fig"));
        h.edit_figure(0, |p| {
            let d = p.add_dataset("OH")?;
            p.add_point(d, 1.0, 2.0)?;
            p.add_point(d, 3.0, 4.0)
        })
        .unwrap();
        let o = clear_points(&mut h, 0, 0).unwrap();
        assert!(o.message.contains("2 points"), "{o:?}");
        assert!(h.project().figures[0].datasets[0].points.is_empty());
        // Nothing left: refused, and no undo step is added.
        let before = h.clone();
        assert!(clear_points(&mut h, 0, 0).is_err());
        assert_eq!(h, before);
        assert!(h.undo());
        assert_eq!(h.project().figures[0].datasets[0].points.len(), 2);
    }

    #[test]
    fn clear_points_prompt_text_and_enabled_state() {
        assert_eq!(
            clear_points_prompt("MC", 12),
            ("Delete all 12 Points of MC?".to_string(), true)
        );
        assert_eq!(
            clear_points_prompt("MC", 1),
            ("Delete the 1 Point of MC?".to_string(), true)
        );
        assert!(!clear_points_prompt("MC", 0).1);
    }

    #[test]
    fn painting_needs_an_active_dataset_and_a_point_on_the_image() {
        let p = figure();
        let v = View::new(60.0, 60.0);
        let none = Scene {
            active: None,
            ..scene(Mode::Zone, &v, &p)
        };
        assert_eq!(
            Drag::press(&none, false, BUTTON_LEFT, (5.0, 5.0)),
            (Drag::None, Action::NoDataset)
        );

        // A press and release off the shown region paints nothing; a stroke leaving the image
        // keeps only the points on it.
        let brush = Brush::default();
        let (_, action) = paint(&p, Some(0), brush, &[(-30.0, 5.0), (-20.0, 5.0)]);
        assert_eq!(action, Action::None);
        let (_, action) = paint(&p, Some(0), brush, &[(50.0, 30.0), (80.0, 30.0)]);
        let Action::Paint { stamp, .. } = action else {
            panic!("the part on the image paints");
        };
        let ZoneShape::Stroke { points, .. } = stamp.shape else {
            panic!("a stroke");
        };
        assert_eq!(points, [Point { px: 50.0, py: 30.0 }]);

        // The stroke so far is visible while dragging; Space or a right button pans instead.
        let s = scene(Mode::Zone, &v, &p);
        let (d, _) = Drag::press(&s, false, BUTTON_LEFT, (10.0, 10.0));
        let (dataset, stamp) = d.painting().unwrap();
        assert_eq!((dataset, stamp.mode), (0, ZoneMode::Include));
        assert!(!d.is_panning());
        let (d, _) = Drag::press(&s, true, BUTTON_LEFT, (10.0, 10.0));
        assert!(matches!(d, Drag::Pan { .. }) && d.painting().is_none());
        let (d, _) = Drag::press(&s, false, BUTTON_RIGHT, (10.0, 10.0));
        assert!(matches!(d, Drag::Pan { .. }));

        // The brush buttons and the radius slider.
        assert_eq!(
            [0, 1, 2, 9].map(brush_mode),
            [
                ZoneMode::Include,
                ZoneMode::Exclude,
                ZoneMode::Erase,
                ZoneMode::Include
            ]
        );
        assert_eq!(brush_index(brush_mode(2)), 2);
        assert_eq!(slider_radius(0.2), MIN_BRUSH_RADIUS);
        assert_eq!(slider_radius(12.4), 12.0);
        assert_eq!(slider_radius(500.0), MAX_BRUSH_RADIUS);
    }

    #[test]
    fn zone_drag_modifiers_override_the_chosen_brush_for_that_drag_only() {
        let p = figure();
        let v = View::new(60.0, 60.0);
        let chosen = Brush {
            mode: ZoneMode::Include,
            radius: 7.0,
        };
        // (ctrl, shift) -> the mode of the stroke a press builds: Shift (erase) wins over Ctrl.
        for (ctrl, shift, mode) in [
            (false, false, ZoneMode::Include),
            (true, false, ZoneMode::Exclude),
            (false, true, ZoneMode::Erase),
            (true, true, ZoneMode::Erase),
        ] {
            let s = Scene {
                brush: chosen.for_drag(ctrl, shift),
                ..scene(Mode::Zone, &v, &p)
            };
            let (d, _) = Drag::press(&s, false, BUTTON_LEFT, (10.0, 10.0));
            let (dataset, stamp) = d.painting().unwrap();
            assert_eq!(
                (dataset, stamp.mode),
                (0, mode),
                "ctrl {ctrl} shift {shift}"
            );
            assert!(matches!(
                stamp.shape,
                ZoneShape::Stroke { radius, .. } if radius == 7.0
            ));
        }
        // The chosen brush is what it was; the override holds from another chosen brush too.
        assert_eq!(chosen.mode, ZoneMode::Include);
        let erase = Brush {
            mode: ZoneMode::Erase,
            ..chosen
        };
        assert_eq!(erase.for_drag(true, false).mode, ZoneMode::Exclude);
        assert_eq!(erase.for_drag(false, false), erase);

        let keys: Vec<_> = SHORTCUT_HELP.iter().map(|h| h.keys).collect();
        assert!(keys.contains(&"Ctrl + drag (Zone)") && keys.contains(&"Shift + drag (Zone)"));
    }

    #[test]
    fn a_run_clicks_through_crosses() {
        // X1 is set at the origin; a run places Y1 there too.
        let mut p = Figure::new("fig");
        p.calibration.set_point(X1, cp(60.0, 360.0, 0.0)).unwrap();
        let v = view();
        let origin = screen(&v, 60.0, 360.0);
        let placing = Scene {
            placing: true,
            ..scene(Mode::Calibrate, &v, &p)
        };
        let (d, action) = Drag::press(&placing, false, BUTTON_LEFT, origin);
        assert_eq!(action, Action::None);
        match d.release(&placing, BUTTON_LEFT, origin).1 {
            Action::PlaceCalibration { at } => {
                assert!((at.0 - 60.0).abs() < 1e-9 && (at.1 - 360.0).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }
        // Not placing (no run is active): the cross is hit.
        let (_, action) = Drag::press(&scene(Mode::Calibrate, &v, &p), false, BUTTON_LEFT, origin);
        assert_eq!(action, Action::SelectSlot(X1));
    }

    #[test]
    fn click_threshold() {
        assert!(is_click((10.0, 10.0), (10.0, 10.0)));
        assert!(is_click((10.0, 10.0), (13.0, 12.0)));
        assert!(!is_click((10.0, 10.0), (14.5, 10.0)));
        assert!(!is_click((10.0, 10.0), (13.0, 13.5)));
    }

    #[test]
    fn hit_point_prefers_the_active_dataset_then_the_nearest() {
        let p = figure();
        let v = view();
        // A's first Point and B's are 4 screen px apart; both in reach.
        let at = screen(&v, 301.5, 200.0);
        assert_eq!(hit_point(&p, &v, at, Some(0), 1.0), Some((0, 0)));
        assert_eq!(hit_point(&p, &v, at, Some(1), 1.0), Some((1, 0)));
        // Without an active Dataset in reach, the nearest of any.
        let near_a2 = screen(&v, 203.0, 300.0);
        assert_eq!(hit_point(&p, &v, near_a2, Some(1), 1.0), Some((0, 1)));
        // Radius is in screen pixels: 3 image px at zoom 2 is 6 screen px (in), 5 is 10 (out).
        assert_eq!(
            hit_point(&p, &v, screen(&v, 200.0, 303.0), None, 1.0),
            Some((0, 1))
        );
        assert_eq!(hit_point(&p, &v, screen(&v, 200.0, 305.0), None, 1.0), None);
        // An out-of-range active index is ignored.
        assert_eq!(hit_point(&p, &v, near_a2, Some(9), 1.0), Some((0, 1)));
        assert_eq!(hit_point(&Figure::new("e"), &v, at, Some(0), 1.0), None);
    }

    #[test]
    fn hit_radius_follows_the_marker_scale() {
        let p = figure();
        let v = view();
        // 5 image px at zoom 2 is 10 screen px: out at 1.0, in at 1.5 (radius 12).
        let at = screen(&v, 200.0, 305.0);
        assert_eq!(hit_point(&p, &v, at, None, 1.0), None);
        assert_eq!(hit_point(&p, &v, at, None, 1.5), Some((0, 1)));
        assert_eq!(
            hit_cross(&p.calibration, &v, screen(&v, 100.0, 404.0), 0.7),
            None
        );
        assert_eq!(
            hit_cross(&p.calibration, &v, screen(&v, 100.0, 404.0), 1.0),
            Some(Y1)
        );
    }

    #[test]
    fn hit_point_takes_the_later_of_equal_points() {
        let mut p = Figure::new("fig");
        let d = p.add_dataset("A").unwrap();
        p.add_point(d, 50.0, 50.0).unwrap();
        p.add_point(d, 50.0, 50.0).unwrap();
        let v = View::new(100.0, 100.0);
        assert_eq!(hit_point(&p, &v, (50.0, 50.0), Some(0), 1.0), Some((0, 1)));
    }

    #[test]
    fn hit_cross_finds_the_nearest_set_point() {
        let p = figure();
        let v = view();
        // X1 and Y1 coincide at (100, 400): the later slot wins.
        assert_eq!(
            hit_cross(&p.calibration, &v, screen(&v, 100.0, 400.0), 1.0),
            Some(Y1)
        );
        assert_eq!(
            hit_cross(&p.calibration, &v, screen(&v, 497.0, 401.0), 1.0),
            Some(X2)
        );
        assert_eq!(
            hit_cross(&p.calibration, &v, screen(&v, 300.0, 300.0), 1.0),
            None
        );
        assert_eq!(hit_cross(&Calibration::new(), &v, (0.0, 0.0), 1.0), None);
    }

    fn texts(v: [&str; 4]) -> [String; 4] {
        v.map(String::from)
    }

    /// A run with the four positions of `figure()` placed.
    fn placed_run() -> Calibrate {
        let mut cal = Calibrate::start(&Calibration::new());
        for at in [
            (100.0, 400.0),
            (500.0, 400.0),
            (100.0, 400.0),
            (100.0, 100.0),
        ] {
            cal.place(at).unwrap();
        }
        cal
    }

    #[test]
    fn a_run_is_active_without_calibration_points_and_places_in_order() {
        let mut cal = Calibrate::start(&Calibration::new());
        assert!(cal.run && cal.placing());
        assert_eq!(cal.next_slot(), Some(X1));
        for (slot, at) in [
            (X1, (60.0, 360.0)),
            (X2, (560.0, 360.0)),
            (Y1, (60.0, 360.0)),
            (Y2, (60.0, 24.0)),
        ] {
            assert_eq!(cal.place(at), Ok(slot));
        }
        assert_eq!(
            cal.pending,
            [(60.0, 360.0), (560.0, 360.0), (60.0, 360.0), (60.0, 24.0)]
        );
        assert_eq!(cal.next_slot(), None);
        // Points present: no run, and a click is refused with a hint.
        let mut set = Calibrate::start(&figure().calibration);
        assert!(!set.run && !set.placing());
        assert!(set.place((1.0, 1.0)).unwrap_err().contains("Recalibrate"));
        assert!(set.pending.is_empty());
        // A partial Calibration (an older Project) is no run either.
        let mut partial = Calibration::new();
        partial.set_point(X1, cp(60.0, 360.0, 0.0)).unwrap();
        assert!(!Calibrate::start(&partial).run);
    }

    #[test]
    fn a_fifth_click_places_nothing() {
        let mut cal = placed_run();
        let before = cal.clone();
        assert!(cal.place((9.0, 9.0)).unwrap_err().contains("Apply"));
        assert_eq!(cal, before);
        assert_eq!(cal.pending.len(), 4);
    }

    #[test]
    fn stepping_back_takes_the_last_pending_position() {
        let mut cal = placed_run();
        assert_eq!(cal.step_back(), Some(Y2));
        assert_eq!(cal.pending.len(), 3);
        assert_eq!(cal.next_slot(), Some(Y2));
        assert_eq!(cal.step_back(), Some(Y1));
        assert_eq!(cal.step_back(), Some(X2));
        assert_eq!(cal.step_back(), Some(X1));
        assert_eq!(cal.step_back(), None, "nothing left to take back");
        assert!(cal.run, "the run goes on");
        assert_eq!(cal.place((5.0, 5.0)), Ok(X1));
    }

    #[test]
    fn apply_builds_the_four_points_in_one_edit() {
        let mut history = History::new(Project::new("fig"));
        let mut cal = Calibrate::start(&history.project().figures[0].calibration);
        let early = texts(["0", "100", "0", "30"]);
        assert!(!cal.can_apply(&history.project().figures[0].calibration));
        assert!(
            cal.apply(&history.project().figures[0].calibration, &early)
                .unwrap_err()
                .contains("0 of 4")
        );
        cal = placed_run();
        assert!(cal.can_apply(&history.project().figures[0].calibration));
        let built = cal
            .apply(&history.project().figures[0].calibration, &early)
            .expect("a usable Calibration");
        history
            .edit(|p| {
                p.figures[0].calibration = built;
                Ok::<_, std::convert::Infallible>(())
            })
            .unwrap();
        assert_eq!(
            history.project().figures[0].calibration,
            figure().calibration
        );
        assert!(history.project().figures[0].calibration.is_complete());
        cal.applied(&history.project().figures[0].calibration);
        assert!(!cal.run && cal.pending.is_empty());
        assert_eq!(cal.values, texts(["0", "100", "0", "30"]));
        // One undo step brings back the empty Calibration.
        assert!(history.undo());
        assert_eq!(history.project().figures[0].calibration, Calibration::new());
        assert!(!history.can_undo());
    }

    #[test]
    fn recalibrate_prefills_the_values_and_keeps_the_old_points() {
        let p = figure();
        let mut cal = Calibrate::start(&p.calibration);
        cal.slot = Some(X2);
        assert_eq!(cal.values, texts(["0", "100", "0", "30"]));
        cal.recalibrate(&p.calibration);
        assert!(cal.run && cal.pending.is_empty() && cal.slot.is_none());
        assert_eq!(cal.values, texts(["0", "100", "0", "30"]));
        // New clicks go to pending; the Project's Calibration is not touched until Apply.
        for at in [
            (110.0, 410.0),
            (510.0, 410.0),
            (110.0, 410.0),
            (110.0, 110.0),
        ] {
            cal.place(at).unwrap();
        }
        assert_eq!(p.calibration.point(X1), Some(cp(100.0, 400.0, 0.0)));
        let built = cal.apply(&p.calibration, &cal.values).unwrap();
        assert_eq!(built.point(X1), Some(cp(110.0, 410.0, 0.0)));
        assert_eq!(built.point(Y2), Some(cp(110.0, 110.0, 30.0)));
        assert_eq!(built.x_scale, p.calibration.x_scale);
        // Cancelling the run drops the pending positions.
        cal.cancel_run(&p.calibration);
        assert!(!cal.run && cal.pending.is_empty());
    }

    #[test]
    fn apply_without_a_run_changes_only_the_values() {
        let p = figure();
        let cal = Calibrate::start(&p.calibration);
        assert!(cal.can_apply(&p.calibration));
        let built = cal
            .apply(&p.calibration, &texts(["10", "110", "5", "35"]))
            .unwrap();
        assert_eq!(built.point(X1), Some(cp(100.0, 400.0, 10.0)));
        assert_eq!(built.point(X2), Some(cp(500.0, 400.0, 110.0)));
        assert_eq!(built.point(Y1), Some(cp(100.0, 400.0, 5.0)));
        assert_eq!(built.point(Y2), Some(cp(100.0, 100.0, 35.0)));
        // A swap of values the old state would have refused midway still works.
        assert!(
            cal.apply(&p.calibration, &texts(["100", "0", "30", "0"]))
                .is_ok()
        );
        // Unchanged texts give the unchanged Calibration (no undo step).
        assert_eq!(
            cal.apply(&p.calibration, &cal.values).unwrap(),
            p.calibration
        );
        // A partial Calibration refuses cleanly.
        let mut partial = Calibration::new();
        partial.set_point(X1, cp(60.0, 360.0, 0.0)).unwrap();
        let cal = Calibrate::start(&partial);
        assert!(!cal.can_apply(&partial));
        assert!(
            cal.apply(&partial, &texts(["0", "1", "0", "1"]))
                .unwrap_err()
                .contains("incomplete: Recalibrate")
        );
    }

    #[test]
    fn an_invalid_apply_keeps_the_run_and_the_calibration() {
        let base = Calibration::new();
        let cal = placed_run();
        let before = cal.clone();
        for bad in [
            texts(["0", "x", "0", "30"]),     // not a number
            texts(["0", "", "0", "30"]),      // empty
            texts(["5", "5", "0", "30"]),     // X1 = X2
            texts(["0", "100", "30", "30"]),  // Y1 = Y2
            texts(["0", "100", "inf", "30"]), // not finite
        ] {
            assert!(cal.apply(&base, &bad).is_err(), "{bad:?}");
        }
        assert_eq!(cal, before, "the run is kept");
        assert_eq!(base, Calibration::new(), "the Calibration is untouched");
        // A log axis refuses a value of 0 or less.
        let mut log = Calibration::new();
        log.set_x_scale(AxisScale::Log10).unwrap();
        let err = cal
            .apply(&log, &texts(["0", "100", "0", "30"]))
            .unwrap_err();
        assert!(
            err.starts_with("X1: ") && err.contains("greater than 0"),
            "{err}"
        );
        assert!(
            cal.apply(&log, &texts(["1", "100", "0", "30"])).is_ok(),
            "positive x values work on a log x axis"
        );
        // Same pixel along an axis (X1 and X2 at one px) is refused too.
        let mut same = Calibrate::start(&Calibration::new());
        for at in [
            (100.0, 400.0),
            (100.0, 300.0),
            (100.0, 400.0),
            (100.0, 100.0),
        ] {
            same.place(at).unwrap();
        }
        assert!(same.apply(&base, &texts(["0", "100", "0", "30"])).is_err());
    }

    #[test]
    fn undo_or_redo_drops_the_pending_positions() {
        let p = figure();
        let mut cal = Calibrate::start(&Calibration::new());
        cal.place((1.0, 1.0)).unwrap();
        // The undone Calibration is empty: a fresh run.
        cal.after_history(&Calibration::new());
        assert!(cal.run && cal.pending.is_empty());
        // The redone one has points: no run.
        cal.after_history(&p.calibration);
        assert!(!cal.run);
        assert_eq!(cal.values, texts(["0", "100", "0", "30"]));
        // A Recalibrate run is dropped, and a selected cross that is gone is unselected.
        cal.recalibrate(&p.calibration);
        cal.place((1.0, 1.0)).unwrap();
        cal.slot = Some(Y2);
        let mut partial = p.calibration.clone();
        partial.clear_point(Y2);
        cal.after_history(&partial);
        assert!(!cal.run && cal.pending.is_empty() && cal.slot.is_none());
    }

    #[test]
    fn typed_value_texts_are_kept_until_the_fields_start_afresh() {
        let p = figure();
        let typed = texts(["1", "2", "3", "4"]);
        let mut cal = Calibrate::start(&p.calibration);
        // Nothing typed: the Calibration's own values.
        assert_eq!(
            cal.field_texts(&p.calibration),
            texts(["0", "100", "0", "30"])
        );
        // Typed and not applied: the fields keep it (a tab switch shows them again).
        cal.edited(typed.clone());
        assert_eq!(cal.field_texts(&p.calibration), typed);
        // A refused Apply leaves the run and the typed texts as they were.
        assert!(
            cal.apply(&p.calibration, &texts(["1", "1", "3", "3"]))
                .is_err()
        );
        assert_eq!(cal.field_texts(&p.calibration), typed);
        // Esc and the arrow keys do not touch them either.
        cal.slot = Some(X1);
        assert_eq!(cal.step_back(), None);
        assert_eq!(cal.field_texts(&p.calibration), typed);

        // In a run, the typed texts win over the run's start texts.
        cal.recalibrate(&p.calibration);
        assert_eq!(
            cal.field_texts(&p.calibration),
            texts(["0", "100", "0", "30"])
        );
        cal.edited(typed.clone());
        assert_eq!(cal.field_texts(&p.calibration), typed);
        // Every fresh start drops them: end of a run, Apply, undo or redo.
        cal.cancel_run(&p.calibration);
        assert_eq!(cal.typed, None);
        cal.edited(typed.clone());
        cal.after_history(&p.calibration);
        assert_eq!(
            cal.field_texts(&p.calibration),
            texts(["0", "100", "0", "30"])
        );
        cal.edited(typed);
        cal.applied(&p.calibration);
        assert_eq!(
            cal.field_texts(&p.calibration),
            texts(["0", "100", "0", "30"])
        );
        // A new Calibrate (mode change) has none.
        assert_eq!(Calibrate::default().typed, None);
        assert_eq!(Calibrate::start(&p.calibration).typed, None);
    }

    #[test]
    fn calibration_texts() {
        let mut c = Calibration::new();
        assert_eq!(calibration_status(&c), "Not calibrated.");
        assert_eq!(slot_text(&c, X1), "not set");
        assert_eq!(value_texts(&c), texts(["", "", "", ""]));
        c.set_point(X1, cp(60.0, 360.0, 0.5)).unwrap();
        assert_eq!(slot_text(&c, X1), "px 60.0, py 360.0");
        assert_eq!(value_texts(&c)[0], "0.5");
        assert_eq!(point_count(&c), 1);
        assert_eq!(
            calibration_status(&c),
            "Calibration incomplete: Recalibrate (missing X2, Y1, Y2)."
        );
        assert_eq!(calibration_status(&figure().calibration), "Complete.");
        let mut bad = figure().calibration;
        bad.x2 = bad.x1;
        assert!(calibration_status(&bad).starts_with("Not usable: "));
        let mut log = figure().calibration;
        assert!(log.set_y_scale(AxisScale::Log10).is_err());
        log.x_scale = AxisScale::Log10; // hand-edited: X1 is 0 on a log axis
        assert!(calibration_status(&log).contains("greater than 0"));
    }

    #[test]
    fn choice_index_is_the_position_in_the_choices() {
        let mut m = Metadata::default();
        set_field(&mut m, MetaField::Source, "si").unwrap();
        set_field(&mut m, MetaField::XCondition, "dose_rate").unwrap();
        assert_eq!(choice_index(&m, MetaField::Source), 2);
        assert_eq!(choice_index(&m, MetaField::XCondition), 2);
        assert_eq!(choice_index(&m, MetaField::Paper), 0);
        set_field(&mut m, MetaField::Source, UNSET).unwrap();
        assert_eq!(field_text(&m, MetaField::Source), UNSET);
        assert_eq!(choice_index(&m, MetaField::Source), 0);
    }

    #[test]
    fn shortcut_help_lists_every_command() {
        // The exhaustive match makes a new Command a compile error until it is listed here.
        let all = [
            Command::Undo,
            Command::Redo,
            Command::Delete,
            Command::Save,
            Command::NewTab,
            Command::CloseTab,
            Command::Paste,
        ];
        for command in all {
            match command {
                Command::Undo
                | Command::Redo
                | Command::Delete
                | Command::Save
                | Command::NewTab
                | Command::CloseTab
                | Command::Paste => {}
            }
        }
        let mut accepted = Vec::new();
        for text in ["z", "y", "s", "t", "w", "v", "\u{7f}", "\u{8}"] {
            for (ctrl, shift) in [(false, false), (true, false), (true, true)] {
                accepted.extend(shortcut(text, ctrl, shift));
            }
        }
        for command in all {
            assert!(accepted.contains(&command), "{command:?} has no probe");
            assert!(
                SHORTCUT_HELP.iter().any(|h| h.command == Some(command)),
                "{command:?} is not in SHORTCUT_HELP"
            );
        }
        for keys in ["wheel", "Esc", "Arrow", "Alt"] {
            assert!(
                SHORTCUT_HELP.iter().any(|h| h.keys.contains(keys)),
                "{keys} missing"
            );
        }
        assert!(
            SHORTCUT_HELP
                .iter()
                .all(|h| !h.keys.is_empty() && !h.action.is_empty())
        );
    }

    #[test]
    fn calibrate_hints_mention_snap_and_alt() {
        for text in [CALIBRATE_HINT, CALIBRATE_PANEL_HINT] {
            assert!(text.contains("Snap") && text.contains("Alt"), "{text}");
        }
    }

    #[test]
    fn shortcuts() {
        assert_eq!(shortcut("z", true, false), Some(Command::Undo));
        assert_eq!(shortcut("Z", true, true), Some(Command::Redo));
        assert_eq!(shortcut("y", true, false), Some(Command::Redo));
        assert_eq!(shortcut("s", true, false), Some(Command::Save));
        assert_eq!(shortcut("t", true, false), Some(Command::NewTab));
        assert_eq!(shortcut("w", true, false), Some(Command::CloseTab));
        assert_eq!(shortcut("v", true, false), Some(Command::Paste));
        assert_eq!(shortcut("V", true, true), None);
        assert_eq!(shortcut("v", false, false), None);
        assert_eq!(shortcut("t", false, false), None);
        assert_eq!(shortcut("W", true, true), None);
        assert_eq!(shortcut("\u{7f}", false, false), Some(Command::Delete));
        assert_eq!(shortcut("\u{8}", false, false), Some(Command::Delete));
        assert_eq!(shortcut("z", false, false), None);
        assert_eq!(shortcut("\u{7f}", true, false), None);
        assert_eq!(shortcut("a", true, false), None);
    }

    #[test]
    fn nudge_steps_are_screen_pixels() {
        assert_eq!(nudge_delta(1, 0, false, 1.0), Some((1.0, 0.0)));
        assert_eq!(nudge_delta(-1, 0, false, 4.0), Some((-0.25, 0.0)));
        assert_eq!(nudge_delta(0, 1, true, 2.0), Some((0.0, 5.0)));
        assert_eq!(nudge_delta(0, -1, true, 0.5), Some((0.0, -20.0)));
        assert_eq!(nudge_delta(0, 0, false, 1.0), None);
        assert_eq!(nudge_delta(1, 0, false, 0.0), None);
        assert_eq!(nudge_delta(1, 0, false, f64::NAN), None);
    }

    #[test]
    fn selection_stays_valid() {
        let mut p = figure();
        let mut s = Selection::default();
        s.normalise(&p);
        assert_eq!(
            s,
            Selection {
                active: Some(0),
                point: None
            }
        );
        s.select_point(1, 0);
        assert_eq!(
            s,
            Selection {
                active: Some(1),
                point: Some((1, 0))
            }
        );
        // Choosing another Dataset drops the Point; the same one keeps it.
        s.select_dataset(1);
        assert_eq!(s.point, Some((1, 0)));
        s.select_dataset(0);
        assert_eq!(s.point, None);
        // The selected Point disappears (e.g. an undo): dropped.
        s.select_point(0, 1);
        p.remove_point(0, 1).unwrap();
        s.normalise(&p);
        assert_eq!(
            s,
            Selection {
                active: Some(0),
                point: None
            }
        );
        // The active Dataset disappears: the last one becomes active; none left: none.
        s.select_dataset(1);
        p.remove_dataset(1).unwrap();
        s.normalise(&p);
        assert_eq!(s.active, Some(0));
        p.remove_dataset(0).unwrap();
        s.normalise(&p);
        assert_eq!(s, Selection::default());
    }

    #[test]
    fn pick_click_adds_and_drag_on_empty_pans() {
        let p = figure();
        let mut v = view();
        let at = screen(&v, 400.0, 150.0);
        let (drag, action) = Drag::press(&scene(Mode::Pick, &v, &p), false, BUTTON_LEFT, at);
        assert_eq!(drag, Drag::Click { start: at });
        assert_eq!(action, Action::None);
        // A jitter under the slop is still a click.
        let mut d = drag;
        assert!(!d.moved(&mut v, (at.0 + 2.0, at.1 + 1.0)));
        let (d, action) = d.release(&scene(Mode::Pick, &v, &p), BUTTON_LEFT, (at.0 + 2.0, at.1));
        assert_eq!(d, Drag::None);
        match action {
            Action::AddPoint { at: (x, y) } => {
                assert!((x - 400.0).abs() < 1e-9 && (y - 150.0).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }

        // Moving past the slop turns it into a pan; the release then adds nothing.
        let (mut d, _) = Drag::press(&scene(Mode::Pick, &v, &p), false, BUTTON_LEFT, at);
        let before = v.offset();
        assert!(d.moved(&mut v, (at.0 + 10.0, at.1)));
        assert!(d.is_panning());
        assert_eq!(v.offset(), (before.0 + 10.0, before.1));
        let (d, action) = d.release(&scene(Mode::Pick, &v, &p), BUTTON_LEFT, (at.0 + 10.0, at.1));
        assert_eq!((d, action), (Drag::None, Action::None));
    }

    #[test]
    fn click_off_the_image_is_reported() {
        let p = figure();
        let v = view();
        let at = screen(&v, -20.0, 100.0);
        for mode in [Mode::Pick, Mode::Calibrate] {
            let (d, _) = Drag::press(&scene(mode, &v, &p), false, BUTTON_LEFT, at);
            assert_eq!(
                d.release(&scene(mode, &v, &p), BUTTON_LEFT, at).1,
                Action::Outside
            );
        }
    }

    #[test]
    fn pick_drag_on_a_point_moves_it() {
        let p = figure();
        let mut v = view();
        // Grab 2 image px off the Point's centre: it keeps that offset (no jump).
        let at = screen(&v, 202.0, 300.0);
        let (mut d, action) = Drag::press(&scene(Mode::Pick, &v, &p), false, BUTTON_LEFT, at);
        assert_eq!(
            action,
            Action::SelectPoint {
                dataset: 0,
                point: 1
            }
        );
        assert_eq!(d.moving_point(), None);
        let to = screen(&v, 252.0, 280.0);
        assert!(!d.moved(&mut v, to));
        let (idx, shown) = d.moving_point().unwrap();
        assert_eq!(idx, (0, 1));
        assert!((shown.0 - 250.0).abs() < 1e-9 && (shown.1 - 280.0).abs() < 1e-9);
        let (d, action) = d.release(&scene(Mode::Pick, &v, &p), BUTTON_LEFT, to);
        assert_eq!(d, Drag::None);
        match action {
            Action::MovePoint {
                dataset: 0,
                point: 1,
                to,
            } => {
                assert!((to.0 - 250.0).abs() < 1e-9 && (to.1 - 280.0).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }

        // Press and release without moving: only the selection (done at the press).
        let (d, _) = Drag::press(&scene(Mode::Pick, &v, &p), false, BUTTON_LEFT, at);
        assert_eq!(
            d.release(&scene(Mode::Pick, &v, &p), BUTTON_LEFT, at).1,
            Action::None
        );
    }

    #[test]
    fn pick_locks_the_points_of_other_datasets() {
        let p = figure();
        let mut v = view();
        // B is active; A's second Point is far from B's.
        fn s<'a>(v: &'a View, p: &'a Figure) -> Scene<'a> {
            Scene {
                active: Some(1),
                ..scene(Mode::Pick, v, p)
            }
        }
        let on_a = screen(&v, 200.0, 300.0);
        assert_eq!(hit_active_point(&p, &v, on_a, Some(1), 1.0), None);
        assert_eq!(hit_active_point(&p, &v, on_a, Some(0), 1.0), Some((0, 1)));
        assert_eq!(hit_active_point(&p, &v, on_a, None, 1.0), None);

        // A left click on it adds a Point to the active Dataset; nothing is selected.
        let (d, action) = Drag::press(&s(&v, &p), false, BUTTON_LEFT, on_a);
        assert_eq!((&d, action), (&Drag::Click { start: on_a }, Action::None));
        match d.release(&s(&v, &p), BUTTON_LEFT, on_a).1 {
            Action::AddPoint { at: (x, y) } => {
                assert!((x - 200.0).abs() < 1e-9 && (y - 300.0).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }

        // A left drag from it pans; it does not move the Point.
        let (mut d, _) = Drag::press(&s(&v, &p), false, BUTTON_LEFT, on_a);
        assert!(d.moved(&mut v, (on_a.0 + 10.0, on_a.1)));
        assert_eq!(d.moving_point(), None);
        let on_a = screen(&v, 200.0, 300.0);

        // A right click on it deletes nothing.
        let (d, _) = Drag::press(&s(&v, &p), true, BUTTON_RIGHT, on_a);
        assert_eq!(d.release(&s(&v, &p), BUTTON_RIGHT, on_a).1, Action::None);

        // Navigate still selects it (and so makes A active).
        let n = Scene {
            active: Some(1),
            ..scene(Mode::Navigate, &v, &p)
        };
        assert_eq!(
            Drag::press(&n, false, BUTTON_LEFT, on_a).1,
            Action::SelectPoint {
                dataset: 0,
                point: 1
            }
        );
    }

    #[test]
    fn right_click_on_a_point_deletes_it_and_right_drag_pans() {
        let p = figure();
        let mut v = view();
        let on = screen(&v, 300.0, 200.0);
        let s = scene(Mode::Pick, &v, &p);
        let (mut d, action) = Drag::press(&s, true, BUTTON_RIGHT, on);
        assert_eq!(action, Action::None);
        let before = v.offset();
        // Under the slop: no pan at all.
        assert!(!d.moved(&mut v, (on.0 + 3.0, on.1)));
        assert_eq!(v.offset(), before);
        let (d, action) = d.release(&scene(Mode::Pick, &v, &p), BUTTON_RIGHT, (on.0 + 3.0, on.1));
        assert_eq!(d, Drag::None);
        assert_eq!(
            action,
            Action::DeletePoint {
                dataset: 0,
                point: 0
            }
        );

        // A right drag pans and deletes nothing.
        let (mut d, _) = Drag::press(&scene(Mode::Pick, &v, &p), true, BUTTON_RIGHT, on);
        assert!(d.moved(&mut v, (on.0 + 30.0, on.1)));
        let (_, action) = d.release(&scene(Mode::Pick, &v, &p), BUTTON_RIGHT, (on.0, on.1));
        assert_eq!(action, Action::None);

        // A right click on empty canvas, or in another mode, deletes nothing.
        let empty = screen(&v, 450.0, 450.0);
        let (d, _) = Drag::press(&scene(Mode::Pick, &v, &p), true, BUTTON_RIGHT, empty);
        assert_eq!(
            d.release(&scene(Mode::Pick, &v, &p), BUTTON_RIGHT, empty).1,
            Action::None
        );
        let on = screen(&v, 300.0, 200.0);
        let (d, _) = Drag::press(&scene(Mode::Navigate, &v, &p), true, BUTTON_RIGHT, on);
        assert_eq!(
            d.release(&scene(Mode::Navigate, &v, &p), BUTTON_RIGHT, on)
                .1,
            Action::None
        );
    }

    #[test]
    fn a_release_of_another_button_keeps_the_drag() {
        let p = figure();
        let v = view();
        let at = (50.0, 50.0);
        let (d, _) = Drag::press(&scene(Mode::Navigate, &v, &p), true, 1, at);
        let (kept, action) = d
            .clone()
            .release(&scene(Mode::Navigate, &v, &p), BUTTON_LEFT, at);
        assert_eq!((kept, action), (d, Action::None));
        let (d, _) = Drag::press(&scene(Mode::Pick, &v, &p), false, BUTTON_LEFT, at);
        assert_eq!(
            d.clone()
                .release(&scene(Mode::Pick, &v, &p), BUTTON_RIGHT, at)
                .0,
            d
        );
    }

    #[test]
    fn calibrate_click_places_and_drag_on_a_cross_moves_it() {
        let p = figure();
        let mut v = view();
        let s = scene(Mode::Calibrate, &v, &p);
        let empty = screen(&v, 250.0, 250.0);
        let (d, action) = Drag::press(&s, false, BUTTON_LEFT, empty);
        assert_eq!(action, Action::None);
        match d.release(&s, BUTTON_LEFT, empty).1 {
            Action::PlaceCalibration { at } => {
                assert!((at.0 - 250.0).abs() < 1e-9 && (at.1 - 250.0).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }

        let on_x2 = screen(&v, 500.0, 400.0);
        let (mut d, action) = Drag::press(&s, false, BUTTON_LEFT, on_x2);
        assert_eq!(action, Action::SelectSlot(X2));
        // A click on a cross only selects its slot.
        assert_eq!(d.clone().release(&s, BUTTON_LEFT, on_x2).1, Action::None);
        let to = screen(&v, 520.0, 400.0);
        d.moved(&mut v, to);
        assert_eq!(d.moving_cross().map(|(s, _)| s), Some(X2));
        match d
            .release(&scene(Mode::Calibrate, &v, &p), BUTTON_LEFT, to)
            .1
        {
            Action::MoveCross { slot: X2, to } => {
                assert!((to.0 - 520.0).abs() < 1e-9 && (to.1 - 400.0).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }
    }

    /// `figure()` with Shared origin on (its X1 and Y1 already share the pixel (100, 400)).
    fn shared_figure() -> Figure {
        let mut p = figure();
        p.calibration.set_shared_origin(true).unwrap();
        p
    }

    #[test]
    fn shared_origin_run_is_three_clicks_then_apply() {
        let mut shared = Calibration::new();
        shared.set_shared_origin(true).unwrap();
        let mut cal = Calibrate::start(&shared);
        assert!(cal.run && cal.shared);
        assert_eq!(run_slots(true), [X1, X2, Y2]);
        assert_eq!(cal.next_slot(), Some(X1));
        assert_eq!(run_slot_name(X1, true), "X1/Y1");
        assert_eq!(run_slot_name(X1, false), "X1");
        assert_eq!(run_slot_name(Y2, true), "Y2");
        assert!(!cal.can_apply(&shared));
        assert_eq!(cal.place((100.0, 400.0)), Ok(X1));
        assert_eq!(cal.place((500.0, 400.0)), Ok(X2));
        assert_eq!(cal.next_slot(), Some(Y2));
        assert!(cal.apply(&shared, &texts(["0", "100", "0", "30"])).is_err());
        assert_eq!(cal.place((100.0, 100.0)), Ok(Y2));
        assert_eq!(cal.next_slot(), None);
        assert!(cal.place((1.0, 1.0)).unwrap_err().contains("All points"));
        assert_eq!(cal.pending.len(), 3);
        assert!(cal.can_apply(&shared));

        // Four typed values: X1 and Y1 at one pixel, each with its own value.
        let built = cal
            .apply(&shared, &texts(["0", "100", "-5", "30"]))
            .expect("a usable Calibration");
        assert!(built.shared_origin);
        assert_eq!(built.point(X1), Some(cp(100.0, 400.0, 0.0)));
        assert_eq!(built.point(Y1), Some(cp(100.0, 400.0, -5.0)));
        assert_eq!(built.point(X2), Some(cp(500.0, 400.0, 100.0)));
        assert_eq!(built.point(Y2), Some(cp(100.0, 100.0, 30.0)));

        // The same four points a four-click run places map pixels to the same values.
        let mut four = Calibrate::start(&Calibration::new());
        for at in [
            (100.0, 400.0),
            (500.0, 400.0),
            (100.0, 400.0),
            (100.0, 100.0),
        ] {
            four.place(at).unwrap();
        }
        let plain = four
            .apply(&Calibration::new(), &texts(["0", "100", "-5", "30"]))
            .unwrap();
        for at in [(100.0, 400.0), (250.0, 250.0), (500.0, 100.0)] {
            assert_eq!(built.to_value(at.0, at.1), plain.to_value(at.0, at.1));
        }

        // Esc takes the last click back, then the shared one.
        assert_eq!(cal.step_back(), Some(Y2));
        assert_eq!(cal.step_back(), Some(X2));
        assert_eq!(cal.step_back(), Some(X1));
        assert_eq!(cal.step_back(), None);
    }

    #[test]
    fn shared_origin_run_goes_through_history_in_one_step() {
        let mut history = History::new(Project::new("fig"));
        history
            .edit_figure(0, |p| {
                p.calibration
                    .set_shared_origin(true)
                    .map_err(ProjectError::from)
            })
            .unwrap();
        let before = history.project().figures[0].calibration.clone();
        let mut cal = Calibrate::start(&before);
        for at in [(100.0, 400.0), (500.0, 400.0), (100.0, 100.0)] {
            cal.place(at).unwrap();
        }
        let built = cal.apply(&before, &texts(["0", "100", "0", "30"])).unwrap();
        history
            .edit_figure(0, |p| {
                p.calibration = built.clone();
                Ok::<_, ProjectError>(())
            })
            .unwrap();
        assert!(history.project().figures[0].calibration.is_complete());
        assert!(history.undo());
        assert_eq!(history.project().figures[0].calibration, before);
    }

    #[test]
    fn shared_origin_toggle_mid_run_drops_pending_and_changes_the_order() {
        let mut cal = Calibrate::start(&Calibration::new());
        cal.place((1.0, 1.0)).unwrap();
        cal.place((2.0, 2.0)).unwrap();
        let mut on = Calibration::new();
        on.set_shared_origin(true).unwrap();
        cal.shared_origin_changed(&on);
        assert!(cal.run && cal.pending.is_empty() && cal.shared);
        assert_eq!(cal.next_slot(), Some(X1));
        cal.place((1.0, 1.0)).unwrap();
        cal.place((2.0, 2.0)).unwrap();
        assert_eq!(cal.next_slot(), Some(Y2));
        // The same setting again keeps the clicks.
        cal.shared_origin_changed(&on);
        assert_eq!(cal.pending.len(), 2);
        // After an undo the run follows the Figure.
        cal.after_history(&Calibration::new());
        assert!(!cal.shared && cal.pending.is_empty());
    }

    #[test]
    fn shared_origin_one_cross_and_a_drag_moves_x1_and_y1_together() {
        let p = shared_figure();
        let mut v = view();
        // X1 and Y1 are one cross: a press on it is always X1.
        assert_eq!(
            hit_cross(&p.calibration, &v, screen(&v, 100.0, 400.0), 1.0),
            Some(X1)
        );
        assert_eq!(
            hit_cross(&figure().calibration, &v, screen(&v, 100.0, 400.0), 1.0),
            Some(Y1),
            "without Shared origin the later slot wins, as before"
        );
        let s = scene(Mode::Calibrate, &v, &p);
        let on = screen(&v, 100.0, 400.0);
        let (mut d, action) = Drag::press(&s, false, BUTTON_LEFT, on);
        assert_eq!(action, Action::SelectSlot(X1));
        let to = screen(&v, 130.0, 380.0);
        d.moved(&mut v, to);
        let to_image = match d
            .release(&scene(Mode::Calibrate, &v, &p), BUTTON_LEFT, to)
            .1
        {
            Action::MoveCross { slot: X1, to } => to,
            other => panic!("{other:?}"),
        };
        assert!((to_image.0 - 130.0).abs() < 1e-9 && (to_image.1 - 380.0).abs() < 1e-9);

        // What the window then does (`move_cross`): one Figure edit, one undo step.
        let mut history = History::new(Project::new("fig"));
        history
            .edit_figure(0, |q| {
                q.calibration = p.calibration.clone();
                Ok::<_, ProjectError>(())
            })
            .unwrap();
        let old = p.calibration.point(X1).unwrap();
        let point = CalibrationPoint {
            px: to_image.0,
            py: to_image.1,
            value: old.value,
        };
        history
            .edit_figure(0, |q| {
                q.calibration
                    .set_point(X1, point)
                    .map_err(ProjectError::from)
            })
            .unwrap();
        let c = &history.project().figures[0].calibration;
        assert_eq!(c.point(X1), Some(cp(130.0, 380.0, 0.0)));
        assert_eq!(c.point(Y1), Some(cp(130.0, 380.0, 0.0)));
        assert_eq!(c.point(X2), p.calibration.point(X2));
        // Their values stay separate.
        history
            .edit_figure(0, |q| {
                q.calibration
                    .set_point(Y1, cp(130.0, 380.0, 7.0))
                    .map_err(ProjectError::from)
            })
            .unwrap();
        let c = &history.project().figures[0].calibration;
        assert_eq!(c.point(X1).unwrap().value, 0.0);
        assert_eq!(c.point(Y1).unwrap().value, 7.0);
        assert!(history.undo());
        assert_eq!(
            history.project().figures[0].calibration.point(Y1),
            Some(cp(130.0, 380.0, 0.0))
        );
        assert!(history.undo());
        assert_eq!(
            history.project().figures[0].calibration.point(Y1),
            Some(cp(100.0, 400.0, 0.0))
        );
    }

    #[test]
    fn shared_origin_y1_alone_is_drawn_and_hit_while_x1_is_missing() {
        let v = view();
        let mut cal = Calibration::new();
        cal.set_shared_origin(true).unwrap();
        cal.set_point(Y1, cp(100.0, 400.0, 0.0)).unwrap();
        assert!(!shared_cross(&cal));
        assert_eq!(hit_cross(&cal, &v, screen(&v, 100.0, 400.0), 1.0), Some(Y1));
        // With X1 set the two are one cross, hit as X1.
        cal.set_point(X1, cp(100.0, 400.0, 0.0)).unwrap();
        assert!(shared_cross(&cal));
        assert_eq!(hit_cross(&cal, &v, screen(&v, 100.0, 400.0), 1.0), Some(X1));
    }

    #[test]
    fn navigate_selects_and_never_adds() {
        let p = figure();
        let mut v = view();
        let s = scene(Mode::Navigate, &v, &p);

        // A press on a Point selects it and still pans; a click there changes nothing more.
        let on = screen(&v, 300.0, 200.0);
        let (d, action) = Drag::press(&s, false, BUTTON_LEFT, on);
        assert_eq!(
            action,
            Action::SelectPoint {
                dataset: 0,
                point: 0
            }
        );
        assert!(matches!(d, Drag::Pan { .. }));
        assert_eq!(d.release(&s, BUTTON_LEFT, on).1, Action::None);
        // Dragging from it pans the view and moves nothing.
        let (mut d, _) = Drag::press(&s, false, BUTTON_LEFT, on);
        assert!(d.moved(&mut v, (on.0 + 30.0, on.1)));
        assert!(d.moving_point().is_none());
        assert_eq!(
            d.release(
                &scene(Mode::Navigate, &v, &p),
                BUTTON_LEFT,
                (on.0 + 30.0, on.1)
            )
            .1,
            Action::None
        );

        // A press on a Calibration cross selects its slot, and also pans.
        let v = view();
        let s = scene(Mode::Navigate, &v, &p);
        let on_x2 = screen(&v, 500.0, 400.0);
        let (d, action) = Drag::press(&s, false, BUTTON_LEFT, on_x2);
        assert_eq!(action, Action::SelectSlot(X2));
        assert!(matches!(d, Drag::Pan { .. }));
        assert_eq!(d.clone().release(&s, BUTTON_LEFT, on_x2).1, Action::None);

        // A click on empty canvas deselects; off the image too. Nothing is added.
        let empty = screen(&v, 250.0, 250.0);
        let (d, action) = Drag::press(&s, false, BUTTON_LEFT, empty);
        assert_eq!(action, Action::None);
        assert_eq!(d.release(&s, BUTTON_LEFT, empty).1, Action::Deselect);

        // A drag on empty canvas pans and does nothing else.
        let mut v = view();
        let (mut d, action) =
            Drag::press(&scene(Mode::Navigate, &v, &p), false, BUTTON_LEFT, empty);
        assert_eq!(action, Action::None);
        assert!(d.moved(&mut v, (empty.0 + 30.0, empty.1)));
        assert_eq!(
            d.release(
                &scene(Mode::Navigate, &v, &p),
                BUTTON_LEFT,
                (empty.0 + 30.0, empty.1)
            )
            .1,
            Action::None
        );
    }

    #[test]
    fn navigate_and_crop_presses() {
        let p = figure();
        let v = view();
        let at = screen(&v, 10.0, 20.0);
        let (d, _) = Drag::press(&scene(Mode::Navigate, &v, &p), false, BUTTON_LEFT, at);
        assert!(matches!(d, Drag::Click { .. }));
        let (d, _) = Drag::press(&scene(Mode::Crop, &v, &p), false, BUTTON_LEFT, at);
        assert!(matches!(d, Drag::Crop { .. }));
        let end = (at.0 + 40.0, at.1 + 40.0);
        match d.release(&scene(Mode::Crop, &v, &p), BUTTON_LEFT, end).1 {
            Action::Crop { start, end: e } => {
                assert!((start.0 - 10.0).abs() < 1e-9 && (start.1 - 20.0).abs() < 1e-9);
                assert_eq!(e, end);
            }
            other => panic!("{other:?}"),
        }
        // Space + left drag pans in every mode, even on a Point.
        let on = screen(&v, 300.0, 200.0);
        let (d, action) = Drag::press(&scene(Mode::Pick, &v, &p), true, BUTTON_LEFT, on);
        assert!(matches!(d, Drag::Pan { .. }));
        assert_eq!(action, Action::None);
    }

    #[test]
    fn point_list_follows_the_export_order() {
        let mut p = figure();
        let rows = point_rows(&p, 0);
        assert_eq!(
            rows,
            [
                PointRow {
                    pick: 1,
                    x: "25.0".into(),
                    y: "10.0".into()
                },
                PointRow {
                    pick: 0,
                    x: "50.0".into(),
                    y: "20.0".into()
                },
            ]
        );
        assert!(point_rows(&p, 7).is_empty());
        p.calibration.clear_point(Y2);
        let rows = point_rows(&p, 0);
        assert_eq!(rows.iter().map(|r| r.pick).collect::<Vec<_>>(), [0, 1]);
        assert!(rows.iter().all(|r| r.x == NO_VALUE && r.y == NO_VALUE));
    }

    #[test]
    fn side_panel_starts_on_calibration() {
        assert_eq!(SidePanel::STARTUP, SidePanel::Calibration);
        assert_eq!(side_panel_index(Some(SidePanel::STARTUP)), 2);
    }

    #[test]
    fn side_panel_follows_crop_and_calibrate_modes() {
        let shown = Some(SidePanel::Datasets);
        assert_eq!(
            side_panel_after_mode(shown, Mode::Navigate, Mode::Crop),
            Some(SidePanel::Figure)
        );
        assert_eq!(
            side_panel_after_mode(None, Mode::Pick, Mode::Calibrate),
            Some(SidePanel::Calibration)
        );
        // Staying in the mode, or entering another one, leaves the panel as the user set it.
        assert_eq!(side_panel_after_mode(shown, Mode::Crop, Mode::Crop), shown);
        assert_eq!(side_panel_after_mode(None, Mode::Crop, Mode::Crop), None);
        assert_eq!(side_panel_after_mode(shown, Mode::Crop, Mode::Pick), shown);
    }

    #[test]
    fn side_panel_opens_from_collapsed() {
        for panel in ALL_PANELS {
            assert_eq!(side_panel_after_click(None, panel), Some(panel));
        }
    }

    #[test]
    fn side_panel_switches_to_another_item() {
        for from in ALL_PANELS {
            for to in ALL_PANELS.into_iter().filter(|&to| to != from) {
                assert_eq!(side_panel_after_click(Some(from), to), Some(to));
            }
        }
    }

    #[test]
    fn side_panel_collapses_on_a_click_of_the_active_item() {
        for panel in ALL_PANELS {
            assert_eq!(side_panel_after_click(Some(panel), panel), None);
        }
        // Click again: it opens again.
        let closed = side_panel_after_click(Some(SidePanel::Export), SidePanel::Export);
        assert_eq!(
            side_panel_after_click(closed, SidePanel::Export),
            Some(SidePanel::Export)
        );
    }

    #[test]
    fn side_panel_indexes_follow_the_toolbar_order() {
        for (i, panel) in ALL_PANELS.into_iter().enumerate() {
            assert_eq!(panel.index(), i as i32);
            assert_eq!(SidePanel::from_index(i as i32), Some(panel));
            assert_eq!(side_panel_index(Some(panel)), i as i32);
        }
        assert_eq!(side_panel_index(None), -1);
        assert_eq!(SidePanel::from_index(-1), None);
        assert_eq!(SidePanel::from_index(6), None);
    }

    /// A Project "paper" of two Figures: "fig-a" (one Dataset of 2 Points, one of none) and
    /// "fig-b", named "Second" (one Dataset of 1 Point).
    fn two_figure_project() -> crate::Project {
        let mut project = crate::Project::new("paper");
        project.figures[0].slug = "fig-a".into();
        let a = &mut project.figures[0];
        let oh = a.add_dataset("OH").unwrap();
        a.add_point(oh, 1.0, 2.0).unwrap();
        a.add_point(oh, 3.0, 4.0).unwrap();
        a.add_dataset("H2O2").unwrap();
        let b = project.add_figure(Figure::new("fig-b")).unwrap();
        project.rename_figure(b, "Second").unwrap();
        let e = project.figures[b].add_dataset("e-aq").unwrap();
        project.figures[b].add_point(e, 5.0, 6.0).unwrap();
        project
    }

    fn row(
        kind: TreeKind,
        depth: usize,
        label: &str,
        count: Option<usize>,
    ) -> (TreeKind, usize, String, Option<usize>) {
        (kind, depth, label.to_string(), count)
    }

    fn shape(rows: &[TreeRow]) -> Vec<(TreeKind, usize, String, Option<usize>)> {
        rows.iter()
            .map(|r| (r.kind, r.depth, r.label.clone(), r.count))
            .collect()
    }

    #[test]
    fn tree_rows_of_one_figure_are_the_project_the_figure_and_its_datasets() {
        let mut project = crate::Project::new("solo");
        let d = project.figures[0].add_dataset("OH").unwrap();
        project.figures[0].add_point(d, 1.0, 1.0).unwrap();
        let rows = tree_rows(&project, 0, Some(0));
        assert_eq!(
            shape(&rows),
            vec![
                row(TreeKind::Project, 0, "solo", None),
                row(TreeKind::Figure, 1, "solo", None),
                row(TreeKind::Dataset, 2, "OH", Some(1)),
            ]
        );
        assert_eq!(
            rows.iter().map(|r| r.active).collect::<Vec<_>>(),
            [false, true, true]
        );
        // A Figure without Datasets, and none active.
        let empty = crate::Project::new("empty");
        let rows = tree_rows(&empty, 0, None);
        assert_eq!(rows.len(), 2);
        assert!(rows[1].active);
    }

    #[test]
    fn tree_rows_of_two_figures_list_each_figures_datasets_below_it() {
        let project = two_figure_project();
        let rows = tree_rows(&project, 1, Some(0));
        assert_eq!(
            shape(&rows),
            vec![
                row(TreeKind::Project, 0, "paper", None),
                row(TreeKind::Figure, 1, "fig-a", None),
                row(TreeKind::Dataset, 2, "OH", Some(2)),
                row(TreeKind::Dataset, 2, "H2O2", Some(0)),
                row(TreeKind::Figure, 1, "Second", None),
                row(TreeKind::Dataset, 2, "e-aq", Some(1)),
            ]
        );
        // Each row names what a click selects.
        let at = |i: usize| (rows[i].figure, rows[i].dataset);
        assert_eq!(at(0), (None, None));
        assert_eq!(at(1), (Some(0), None));
        assert_eq!(at(3), (Some(0), Some(1)));
        assert_eq!(at(4), (Some(1), None));
        assert_eq!(at(5), (Some(1), Some(0)));
        // Only the shown Figure and its active Dataset are marked: the same Dataset index in the
        // other Figure is not.
        assert_eq!(
            rows.iter().map(|r| r.active).collect::<Vec<_>>(),
            [false, false, false, false, true, true]
        );
        let rows = tree_rows(&project, 0, Some(1));
        assert_eq!(
            rows.iter().map(|r| r.active).collect::<Vec<_>>(),
            [false, true, false, true, false, false]
        );
    }

    #[test]
    fn the_apply_offer_lists_only_the_figures_holding_the_old_value() {
        let mut project = two_figure_project();
        let c = project.add_figure(Figure::new("fig-c")).unwrap();
        // The second Figure has its own paper; the first and the third have none.
        project.figures[1].metadata.paper = Some("Own2019".into());
        let old = project.shared.field_text(MetaField::Paper).unwrap();
        assert_eq!(old, "");
        project
            .set_shared_field(MetaField::Paper, "Doe2020")
            .unwrap();

        let offer = shared_offer(&project, MetaField::Paper, &old).unwrap();
        assert_eq!(offer.figures, [0, c]);
        assert_eq!((offer.old.as_str(), offer.new.as_str()), ("", "Doe2020"));
        let message = shared_offer_message(&offer, &project);
        assert!(
            message.contains("Paper") && message.contains("`Doe2020`"),
            "{message}"
        );
        assert!(message.contains("(empty)"), "{message}");
        // The Figures are named by label, the one with its own value is not listed.
        assert!(message.contains("fig-a, fig-c"), "{message}");
        assert!(!message.contains("Second"), "{message}");

        // Once they follow the value, or when the value did not change, there is nothing to offer.
        project.apply_shared_field(MetaField::Paper, &old).unwrap();
        assert_eq!(shared_offer(&project, MetaField::Paper, &old), None);
        assert_eq!(shared_offer(&project, MetaField::Paper, "Doe2020"), None);
        // A field that is not Shared has no offer.
        assert_eq!(shared_offer(&project, MetaField::Page, ""), None);
    }

    #[test]
    fn the_apply_offer_works_for_a_choice_field_and_names_one_figure_in_the_singular() {
        let mut project = two_figure_project();
        project.figures[0].metadata.source = Some("si".parse().unwrap());
        let old = project.shared.field_text(MetaField::Source).unwrap();
        assert_eq!(old, UNSET);
        project.set_shared_field(MetaField::Source, "si").unwrap();
        let offer = shared_offer(&project, MetaField::Source, &old).unwrap();
        // Only the second Figure still holds the old (unset) value.
        assert_eq!(offer.figures, [1]);
        let message = shared_offer_message(&offer, &project);
        assert!(message.contains("1 Figure still holds"), "{message}");
        assert!(
            message.contains("Apply the new value to it too"),
            "{message}"
        );
    }

    #[test]
    fn renaming_a_figure_to_the_name_it_shows_is_no_rename() {
        let project = two_figure_project();
        // The first Figure shows its slug, the second its own name.
        assert!(rename_is_noop(&project.figures[0], "fig-a"));
        assert!(rename_is_noop(&project.figures[0], "  fig-a "));
        assert!(rename_is_noop(&project.figures[1], "Second"));
        assert!(!rename_is_noop(&project.figures[0], "Fig. 35"));
        assert!(!rename_is_noop(&project.figures[1], ""));
    }

    #[test]
    fn a_figure_can_be_removed_unless_it_is_the_last_one() {
        let mut project = crate::Project::new("solo");
        assert!(!can_remove_figure(&project));
        project.add_figure(Figure::new("two")).unwrap();
        assert!(can_remove_figure(&project));
        let message = remove_figure_message(&two_figure_project().figures[0]);
        assert!(message.contains("`fig-a`") && message.contains("2 Dataset(s), 2 Point(s)"));
    }

    #[test]
    fn the_shared_fields_show_as_the_metadata_panel_shows_them() {
        let mut project = two_figure_project();
        project
            .set_shared_field(MetaField::XCondition, "dose_rate")
            .unwrap();
        project.set_shared_field(MetaField::XUnit, "Gy/s").unwrap();
        let meta = shared_metadata(&project);
        assert_eq!(field_text(&meta, MetaField::XUnit), "Gy/s");
        assert_eq!(
            MetaField::XCondition.choices()[choice_index(&meta, MetaField::XCondition) as usize],
            "dose_rate"
        );
        assert_eq!(choice_index(&meta, MetaField::Source), 0);
        for field in crate::SHARED_FIELDS {
            assert!(!shared_field_label(field).is_empty());
        }
    }

    #[test]
    fn a_figure_is_named_by_its_metadata_then_its_slug() {
        let project = two_figure_project();
        assert_eq!(figure_label(&project.figures[0]), "fig-a");
        assert_eq!(figure_label(&project.figures[1]), "Second");
    }

    #[test]
    fn the_status_line_names_the_figure_only_when_there_are_several() {
        let project = two_figure_project();
        assert_eq!(status_figure(&project, 0), "Figure fig-a (1 of 2)");
        assert_eq!(status_figure(&project, 1), "Figure Second (2 of 2)");
        assert_eq!(status_figure(&crate::Project::new("solo"), 0), "");
        assert_eq!(status_figure(&project, 7), "");
    }

    const ALL_PANELS: [SidePanel; 6] = [
        SidePanel::Project,
        SidePanel::Figure,
        SidePanel::Calibration,
        SidePanel::Datasets,
        SidePanel::Metadata,
        SidePanel::Export,
    ];

    /// A white 200x100 image with a red 11x11 square symbol centred at (50.5, 50.5) and a blue
    /// one centred at (150.5, 50.5).
    fn symbols_image() -> crate::RgbaImage {
        let mut img = crate::RgbaImage::from_pixel(200, 100, [255, 255, 255, 255].into());
        for (cx, rgb) in [(45, [255, 0, 0, 255]), (145, [0, 0, 255, 255])] {
            for x in cx..cx + 11 {
                for y in 45..56 {
                    img.put_pixel(x, y, rgb.into());
                }
            }
        }
        img
    }

    const RED: Option<[u8; 3]> = Some([255, 0, 0]);

    fn snap_red(at: (f64, f64), zoom: f64, on: bool, alt: bool) -> PointSnap {
        snap_point(
            &symbols_image(),
            at,
            RED,
            None,
            None,
            zoom,
            SnapOptions::default(),
            on,
            alt,
        )
    }

    #[test]
    fn a_pick_click_near_a_symbol_snaps_to_its_centre() {
        let s = snap_red((53.0, 48.0), 1.0, true, false);
        assert_eq!(s.kind, point_snap::PointSnapKind::MarkerSymbol);
        assert!(
            (s.x - 50.5).abs() < 0.01 && (s.y - 50.5).abs() < 0.01,
            "{s:?}"
        );
        // The blue symbol is another Dataset's: it never takes part.
        let other = snap_red((153.0, 48.0), 1.0, true, false);
        assert_eq!(other.kind, point_snap::PointSnapKind::None);
        assert_eq!((other.x, other.y), (153.0, 48.0));
    }

    #[test]
    fn the_point_snap_radius_is_in_screen_pixels() {
        // 12 image pixels left of the symbol edge (x = 45): out of reach at zoom 1, in at 0.1.
        let at = (33.0, 50.5);
        assert!(!snap_red(at, 1.0, true, false).snapped());
        assert!(snap_red(at, 0.1, true, false).snapped());
    }

    #[test]
    fn snap_off_alt_or_no_zoom_places_the_point_as_it_is() {
        let at = (53.0, 48.0);
        for s in [
            snap_red(at, 1.0, false, false),
            snap_red(at, 1.0, true, true),
            snap_red(at, 0.0, true, false),
            snap_red(at, f64::NAN, true, false),
        ] {
            assert_eq!(
                (s.x, s.y, s.kind),
                (at.0, at.1, point_snap::PointSnapKind::None)
            );
        }
    }

    #[test]
    fn a_dataset_without_colour_never_snaps() {
        let s = snap_point(
            &symbols_image(),
            (53.0, 48.0),
            None,
            None,
            None,
            1.0,
            SnapOptions::default(),
            true,
            false,
        );
        assert_eq!(s.kind, point_snap::PointSnapKind::None);
        assert_eq!((s.x, s.y), (53.0, 48.0));
    }

    #[test]
    fn a_missing_metric_or_tolerance_falls_back_to_the_trace_defaults() {
        let img = symbols_image();
        let at = (53.0, 48.0);
        let default = snap_point(
            &img,
            at,
            RED,
            None,
            None,
            1.0,
            SnapOptions::default(),
            true,
            false,
        );
        let explicit = snap_point(
            &img,
            at,
            RED,
            Some(ColourMetric::default()),
            Some(ColourMetric::default().default_tolerance()),
            1.0,
            SnapOptions::default(),
            true,
            false,
        );
        assert_eq!(default, explicit);
        assert!(default.snapped());
        // A tolerance of zero is a Dataset's own and matches (almost) nothing.
        let strict = snap_point(
            &img,
            at,
            RED,
            None,
            Some(-1.0),
            1.0,
            SnapOptions::default(),
            true,
            false,
        );
        assert!(!strict.snapped());
    }

    fn figure_with(colour: Option<[u8; 3]>) -> Figure {
        let mut fig = Figure::new("f");
        fig.add_dataset("d").unwrap();
        fig.datasets[0].colour = colour;
        fig.add_point(0, 10.0, 10.0).unwrap();
        fig
    }

    fn pick_preview(
        mode: Mode,
        inside: bool,
        dataset: Option<&Dataset>,
        on: bool,
        alt: bool,
    ) -> Option<PointSnap> {
        point_snap_preview(
            mode,
            inside,
            &symbols_image(),
            (53.0, 48.0),
            dataset,
            1.0,
            SnapOptions::default(),
            on,
            alt,
        )
    }

    #[test]
    fn the_pick_preview_shows_where_the_click_would_land() {
        let fig = figure_with(RED);
        let d = fig.datasets.first();
        let p = pick_preview(Mode::Pick, true, d, true, false).unwrap();
        assert_eq!(p.kind, point_snap::PointSnapKind::MarkerSymbol);
        // The click places the same position.
        let act = snap_point_action(
            Action::AddPoint { at: (53.0, 48.0) },
            &symbols_image(),
            &fig,
            Some(0),
            1.0,
            SnapOptions::default(),
            true,
            false,
        );
        assert_eq!(act, Action::AddPoint { at: (p.x, p.y) });
    }

    #[test]
    fn the_pick_preview_is_empty_when_it_cannot_snap() {
        let fig = figure_with(RED);
        let d = fig.datasets.first();
        assert_eq!(pick_preview(Mode::Calibrate, true, d, true, false), None);
        assert_eq!(pick_preview(Mode::Navigate, true, d, true, false), None);
        assert_eq!(pick_preview(Mode::Pick, false, d, true, false), None);
        assert_eq!(pick_preview(Mode::Pick, true, None, true, false), None);
        assert_eq!(pick_preview(Mode::Pick, true, d, false, false), None);
        assert_eq!(pick_preview(Mode::Pick, true, d, true, true), None);
        let nothing = point_snap_preview(
            Mode::Pick,
            true,
            &symbols_image(),
            (100.0, 90.0),
            d,
            1.0,
            SnapOptions::default(),
            true,
            false,
        );
        assert_eq!(nothing, None);
        let bare = figure_with(None);
        assert_eq!(
            pick_preview(Mode::Pick, true, bare.datasets.first(), true, false),
            None
        );
    }

    #[test]
    fn calibrate_mode_is_unaffected_by_point_snap() {
        // The Calibration preview still comes from snap_preview alone.
        let line = preview(Mode::Calibrate, Some(X1), true, true, false, (103.0, 150.0));
        assert_eq!(line.map(|s| s.kind), Some(SnapKind::Vertical));
        let act = snap_point_action(
            Action::PlaceCalibration { at: (103.0, 150.0) },
            &lines_image(),
            &figure_with(RED),
            Some(0),
            1.0,
            SnapOptions::default(),
            true,
            false,
        );
        assert_eq!(act, Action::PlaceCalibration { at: (103.0, 150.0) });
    }

    #[test]
    fn a_moved_point_is_never_snapped() {
        let mut fig = figure_with(RED);
        fig.add_dataset("e").unwrap();
        fig.datasets[1].colour = Some([0, 0, 255]);
        let mv = Action::MovePoint {
            dataset: 1,
            point: 0,
            to: (153.0, 48.0),
        };
        // Right beside a blue symbol of its own colour, with every option on, Snap on, no Alt:
        // the Point still lands exactly where it is dropped.
        for active in [Some(0), Some(1), None] {
            for alt in [false, true] {
                assert_eq!(
                    snap_point_action(
                        mv.clone(),
                        &symbols_image(),
                        &fig,
                        active,
                        1.0,
                        ALL_OPTIONS,
                        true,
                        alt,
                    ),
                    mv
                );
            }
        }
        // Other actions pass through.
        assert_eq!(
            snap_point_action(
                Action::Outside,
                &symbols_image(),
                &fig,
                None,
                1.0,
                SnapOptions::default(),
                true,
                false
            ),
            Action::Outside
        );
    }

    #[test]
    fn an_in_drag_position_is_never_snapped() {
        let drag = Drag::MovePoint {
            dataset: 0,
            point: 0,
            start: (0.0, 0.0),
            grab: (0.0, 0.0),
            current: (53.0, 48.0),
            moved: true,
        };
        // Beside the red symbol: the shown position is the pointer's, with no snap kind.
        let ((d, p), s) = moving_point_snapped(&drag).unwrap();
        assert_eq!((d, p), (0, 0));
        assert_eq!(
            (s.x, s.y, s.kind),
            (53.0, 48.0, point_snap::PointSnapKind::None)
        );
        assert!(!s.snapped());
        // No Point drag: nothing to show.
        assert!(moving_point_snapped(&Drag::None).is_none());
    }

    const MARKERS_ONLY: SnapOptions = SnapOptions {
        grid: false,
        lines: false,
        markers: true,
    };
    const LINES_ONLY: SnapOptions = SnapOptions {
        grid: false,
        lines: true,
        markers: false,
    };
    const GRID_ONLY: SnapOptions = SnapOptions {
        grid: true,
        lines: false,
        markers: false,
    };
    const ALL_OPTIONS: SnapOptions = SnapOptions {
        grid: true,
        lines: true,
        markers: true,
    };

    fn paint_rect(img: &mut crate::RgbaImage, x: u32, y: u32, w: u32, h: u32, rgb: [u8; 4]) {
        for yy in y..y + h {
            for xx in x..x + w {
                img.put_pixel(xx, yy, rgb.into());
            }
        }
    }

    /// 300 x 200, white: a black vertical line at x = 150 (rows 0..200), a red 11x11 symbol
    /// centred (50.5, 50.5), a red horizontal curve of 2 rows (120, 121) over columns 20..280,
    /// and a red symbol on the black line centred (150.5, 50.5).
    fn options_image() -> crate::RgbaImage {
        let mut img = crate::RgbaImage::from_pixel(300, 200, [255, 255, 255, 255].into());
        paint_rect(&mut img, 150, 0, 1, 200, [0, 0, 0, 255]);
        paint_rect(&mut img, 45, 45, 11, 11, [255, 0, 0, 255]);
        paint_rect(&mut img, 20, 120, 260, 2, [255, 0, 0, 255]);
        paint_rect(&mut img, 145, 45, 11, 11, [255, 0, 0, 255]);
        img
    }

    fn snap_with(img: &crate::RgbaImage, at: (f64, f64), options: SnapOptions) -> PointSnap {
        snap_point(img, at, RED, None, None, 1.0, options, true, false)
    }

    #[test]
    fn each_point_snap_option_alone_snaps_only_to_its_target() {
        let img = options_image();
        let symbol = (53.0, 48.0);
        let curve = (100.0, 124.0);
        let gridline = (153.0, 100.0);
        for (options, symbol_kind, curve_kind) in [
            (
                MARKERS_ONLY,
                PointSnapKind::MarkerSymbol,
                PointSnapKind::None,
            ),
            (LINES_ONLY, PointSnapKind::None, PointSnapKind::Curve),
        ] {
            assert_eq!(snap_with(&img, symbol, options).kind, symbol_kind);
            assert_eq!(snap_with(&img, curve, options).kind, curve_kind);
            assert_eq!(snap_with(&img, gridline, options).kind, PointSnapKind::None);
        }
        let none = SnapOptions {
            grid: false,
            lines: false,
            markers: false,
        };
        for at in [symbol, curve, gridline] {
            let s = snap_with(&img, at, none);
            assert_eq!((s.x, s.y, s.kind), (at.0, at.1, PointSnapKind::None));
        }
    }

    #[test]
    fn the_default_options_are_grid_and_markers_but_a_point_ignores_the_grid() {
        let d = SnapOptions::default();
        assert_eq!((d.grid, d.lines, d.markers), (true, false, true));
        let img = options_image();
        assert_eq!(
            snap_with(&img, (53.0, 48.0), d).kind,
            PointSnapKind::MarkerSymbol
        );
        // Lines is off and the Grid is not for Points: the curve does not snap.
        let s = snap_with(&img, (100.0, 124.0), d);
        assert_eq!((s.x, s.y, s.kind), (100.0, 124.0, PointSnapKind::None));
    }

    #[test]
    fn the_grid_is_never_tried_for_a_point() {
        let img = lines_image();
        for at in [(103.0, 150.0), (250.0, 253.0), (103.0, 247.0)] {
            // Grid alone, or with every option, on a bare Dataset or a coloured one: no snap.
            let s = snap_point(&img, at, None, None, None, 1.0, GRID_ONLY, true, false);
            assert_eq!((s.x, s.y, s.kind), (at.0, at.1, PointSnapKind::None));
            let s = snap_point(&img, at, RED, None, None, 1.0, ALL_OPTIONS, true, false);
            assert_eq!((s.x, s.y, s.kind), (at.0, at.1, PointSnapKind::None));
            let bare = figure_with(None);
            assert_eq!(
                point_snap_preview(
                    Mode::Pick,
                    true,
                    &img,
                    at,
                    bare.datasets.first(),
                    1.0,
                    GRID_ONLY,
                    true,
                    false
                ),
                None
            );
            // The Calibration still has it.
            assert!(
                snap_calibration(&img, Reads::Both, at, 1.0, GRID_ONLY, true, false).kind
                    != SnapKind::None
            );
        }
    }

    /// A click at `at` on `image` for the dataset coloured `colour`.
    fn click(
        image: &crate::RgbaImage,
        at: (f64, f64),
        colour: Option<[u8; 3]>,
        options: SnapOptions,
        on: bool,
        alt: bool,
    ) -> Action {
        let fig = figure_with(colour);
        snap_point_action(
            Action::AddPoint { at },
            image,
            &fig,
            Some(0),
            1.0,
            options,
            on,
            alt,
        )
    }

    #[test]
    fn a_click_snaps_to_a_marker_else_a_curve_of_the_dataset_colour() {
        let img = options_image();
        let to = |a: Action| match a {
            Action::AddPoint { at } => at,
            other => panic!("{other:?}"),
        };
        let m = to(click(&img, (53.0, 48.0), RED, ALL_OPTIONS, true, false));
        assert!(
            (m.0 - 50.5).abs() < 0.01 && (m.1 - 50.5).abs() < 0.01,
            "{m:?}"
        );
        let c = to(click(&img, (100.0, 124.0), RED, ALL_OPTIONS, true, false));
        assert!((c.1 - 121.0).abs() < 0.5, "{c:?}");
        // Markers off: the symbol is not matched, the curve (Lines) is not near.
        assert_eq!(
            click(&img, (53.0, 48.0), RED, LINES_ONLY, true, false),
            Action::PickRefused {
                reason: PickRefusal::NoMatch
            }
        );
    }

    #[test]
    fn a_click_with_no_match_is_refused_and_adds_nothing() {
        let img = options_image();
        // A blank area, and the black Grid line (a far colour): both refused.
        for at in [(220.0, 170.0), (153.0, 100.0)] {
            assert_eq!(
                click(&img, at, RED, ALL_OPTIONS, true, false),
                Action::PickRefused {
                    reason: PickRefusal::NoMatch
                }
            );
        }
    }

    #[test]
    fn a_click_with_markers_and_lines_off_is_refused() {
        let none = SnapOptions {
            grid: true,
            lines: false,
            markers: false,
        };
        assert_eq!(
            click(&options_image(), (53.0, 48.0), RED, none, true, false),
            Action::PickRefused {
                reason: PickRefusal::OptionsOff
            }
        );
    }

    #[test]
    fn a_click_for_a_dataset_without_colour_is_refused() {
        assert_eq!(
            click(
                &options_image(),
                (53.0, 48.0),
                None,
                ALL_OPTIONS,
                true,
                false
            ),
            Action::PickRefused {
                reason: PickRefusal::NoColour
            }
        );
    }

    #[test]
    fn alt_or_snap_off_places_the_click_freely() {
        let img = options_image();
        for at in [(53.0, 48.0), (220.0, 170.0)] {
            for colour in [RED, None] {
                assert_eq!(
                    click(&img, at, colour, ALL_OPTIONS, true, true),
                    Action::AddPoint { at }
                );
                assert_eq!(
                    click(&img, at, colour, ALL_OPTIONS, false, false),
                    Action::AddPoint { at }
                );
            }
        }
        // Even with both options off.
        let none = SnapOptions {
            grid: false,
            lines: false,
            markers: false,
        };
        assert_eq!(
            click(&img, (53.0, 48.0), RED, none, true, true),
            Action::AddPoint { at: (53.0, 48.0) }
        );
    }

    #[test]
    fn every_refusal_has_a_status_ending_with_alt() {
        let all = [
            PickRefusal::NoMatch,
            PickRefusal::OptionsOff,
            PickRefusal::NoColour,
        ];
        for r in all {
            assert!(
                r.message().ends_with("or hold Alt to place freely."),
                "{r:?}"
            );
        }
        let texts: std::collections::HashSet<_> = all.iter().map(|r| r.message()).collect();
        assert_eq!(texts.len(), 3);
    }

    #[test]
    fn the_pick_preview_never_shows_a_grid_snap() {
        let img = options_image();
        let fig = figure_with(RED);
        let d = fig.datasets.first();
        // On the black line (Grid) and nothing else near: no preview, with every option on.
        let p = point_snap_preview(
            Mode::Pick,
            true,
            &img,
            (153.0, 100.0),
            d,
            1.0,
            ALL_OPTIONS,
            true,
            false,
        );
        assert_eq!(p, None);
        // Lines off: the red curve is a horizontal Grid line too, but never shown as one.
        let p = point_snap_preview(
            Mode::Pick,
            true,
            &img,
            (100.0, 124.0),
            d,
            1.0,
            MARKERS_ONLY,
            true,
            false,
        );
        assert_eq!(p, None);
        let p = point_snap_preview(
            Mode::Pick,
            true,
            &img,
            (100.0, 124.0),
            d,
            1.0,
            ALL_OPTIONS,
            true,
            false,
        );
        assert_eq!(p.map(|p| p.kind), Some(PointSnapKind::Curve));
    }

    #[test]
    fn an_empty_circle_snaps_to_its_centre_with_markers_and_not_with_lines_alone() {
        let mut img = crate::RgbaImage::from_pixel(120, 120, [255, 255, 255, 255].into());
        for y in 0..120 {
            for x in 0..120 {
                let d = (f64::from(x) + 0.5 - 60.0).hypot(f64::from(y) + 0.5 - 60.0);
                if d <= 8.0 && d > 6.5 {
                    img.put_pixel(x, y, [255, 0, 0, 255].into());
                }
            }
        }
        let rim = (68.0, 60.0);
        let both = SnapOptions {
            grid: false,
            lines: true,
            markers: true,
        };
        let s = snap_with(&img, rim, both);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert!(
            (s.x - 60.0).abs() < 0.5 && (s.y - 60.0).abs() < 0.5,
            "{s:?}"
        );
        let s = snap_with(&img, rim, LINES_ONLY);
        assert_eq!((s.x, s.y, s.kind), (rim.0, rim.1, PointSnapKind::None));
    }

    #[test]
    fn the_calibration_snaps_only_with_snap_and_grid_both_on() {
        let img = lines_image();
        let at = (103.0, 247.0);
        let free = CalibrationSnap {
            at,
            kind: SnapKind::None,
        };
        let no_grid = SnapOptions {
            grid: false,
            lines: true,
            markers: true,
        };
        assert_eq!(
            snap_calibration(&img, Reads::Both, at, 1.0, no_grid, true, false),
            free
        );
        assert_eq!(
            snap_calibration(&img, Reads::Both, at, 1.0, GRID_ONLY, true, false).kind,
            SnapKind::Crossing
        );
        // Lines and Markers have no say: Grid alone is enough.
        assert_eq!(
            snap_calibration(&img, Reads::Both, at, 1.0, GRID_ONLY, false, false),
            free
        );
        // The preview does not even call the detection with Grid off.
        let never = |_: CalibrationSlot| -> CalibrationSnap { panic!("no detection needed") };
        assert_eq!(
            snap_preview(Mode::Calibrate, Some(X1), true, no_grid, true, false, never),
            None
        );
        assert!(
            snap_preview(
                Mode::Calibrate,
                Some(X1),
                true,
                GRID_ONLY,
                true,
                false,
                |_| { snap_calibration(&img, Reads::X, at, 1.0, GRID_ONLY, true, false) }
            )
            .is_some()
        );
    }

    #[test]
    fn the_hints_describe_the_snap_options() {
        for name in ["Markers", "Lines", "Grid"] {
            assert!(PICK_HINT.contains(name), "{PICK_HINT}");
        }
        assert!(CALIBRATE_HINT.contains("Grid"), "{CALIBRATE_HINT}");
        assert!(CALIBRATE_PANEL_HINT.contains("Grid"));
        for h in SHORTCUT_HELP
            .iter()
            .filter(|h| h.keys == "Click (Pick)" || h.keys == "Click (Calibrate)")
        {
            assert!(
                h.action.contains("Grid") || h.action.contains("Snap options"),
                "{}",
                h.action
            );
        }
    }

    // --- Marker list: snap and Marker mode (ticket 04, ADR 0013) ---

    fn listed(detected: &[(f64, f64)], boxed: &[(f64, f64)], removed: &[(f64, f64)]) -> MarkerList {
        let pts = |v: &[(f64, f64)]| v.iter().map(|&(px, py)| Point { px, py }).collect();
        MarkerList {
            detected: pts(detected),
            boxed: pts(boxed),
            removed: pts(removed),
        }
    }

    /// A red-coloured Dataset with the Marker `list`.
    fn dataset_with_list(list: Option<MarkerList>) -> Figure {
        let mut fig = figure_with(RED);
        fig.datasets[0].markers = list;
        fig
    }

    fn snap_list(fig: &Figure, at: (f64, f64), options: SnapOptions, zoom: f64) -> PointSnap {
        snap_dataset_point(
            &options_image(),
            at,
            fig.datasets.first(),
            zoom,
            options,
            true,
            false,
        )
    }

    #[test]
    fn snap_goes_onto_a_boxed_marker_of_the_list() {
        // (220, 20) is blank white image: only the list knows a marker there.
        let fig = dataset_with_list(Some(listed(&[], &[(220.0, 20.0)], &[])));
        let s = snap_list(&fig, (224.0, 23.0), MARKERS_ONLY, 1.0);
        assert_eq!(
            (s.x, s.y, s.kind),
            (220.0, 20.0, PointSnapKind::MarkerSymbol)
        );
        // The radius is in screen pixels: 12 image pixels away is out of reach at zoom 1, in at 0.5.
        let far = (232.0, 20.0);
        assert!(!snap_list(&fig, far, MARKERS_ONLY, 1.0).snapped());
        assert!(snap_list(&fig, far, MARKERS_ONLY, 0.5).snapped());
        // Detected markers are listed too, and the nearer of two wins.
        let fig = dataset_with_list(Some(listed(&[(100.0, 20.0)], &[(106.0, 20.0)], &[])));
        let s = snap_list(&fig, (104.0, 20.0), MARKERS_ONLY, 1.0);
        assert_eq!((s.x, s.y), (106.0, 20.0));
        let s = snap_list(&fig, (101.0, 20.0), MARKERS_ONLY, 1.0);
        assert_eq!((s.x, s.y), (100.0, 20.0));
    }

    #[test]
    fn snap_ignores_a_removed_marker_and_does_not_detect_live() {
        // The red symbol at (50.5, 50.5) is in `removed`: it is not a target, and with a list
        // the image is not searched, so nothing is found there.
        let fig = dataset_with_list(Some(listed(&[(220.0, 20.0)], &[], &[(50.5, 50.5)])));
        let near_symbol = (53.0, 48.0);
        let s = snap_list(&fig, near_symbol, MARKERS_ONLY, 1.0);
        assert_eq!((s.x, s.y, s.kind), (53.0, 48.0, PointSnapKind::None));
        // An empty list is still a list: no live detection either.
        let empty = dataset_with_list(Some(MarkerList::default()));
        assert!(!snap_list(&empty, near_symbol, MARKERS_ONLY, 1.0).snapped());
    }

    #[test]
    fn snap_without_a_list_still_detects_live() {
        let fig = dataset_with_list(None);
        let s = snap_list(&fig, (53.0, 48.0), MARKERS_ONLY, 1.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert!(
            (s.x - 50.5).abs() < 0.01 && (s.y - 50.5).abs() < 0.01,
            "{s:?}"
        );
    }

    #[test]
    fn a_list_is_read_only_with_the_markers_option_on() {
        let fig = dataset_with_list(Some(listed(&[], &[(220.0, 20.0)], &[])));
        let at = (224.0, 23.0);
        assert!(!snap_list(&fig, at, LINES_ONLY, 1.0).snapped());
        assert!(!snap_list(&fig, at, GRID_ONLY, 1.0).snapped());
        // Snap off, Alt held or no zoom: the position is as it is.
        let go = |on, alt, zoom| {
            snap_dataset_point(
                &options_image(),
                at,
                fig.datasets.first(),
                zoom,
                MARKERS_ONLY,
                on,
                alt,
            )
        };
        for s in [
            go(false, false, 1.0),
            go(true, true, 1.0),
            go(true, false, 0.0),
        ] {
            assert_eq!((s.x, s.y, s.kind), (at.0, at.1, PointSnapKind::None));
        }
    }

    #[test]
    fn lines_are_unchanged_by_a_list_and_grid_is_never_tried() {
        let list = Some(listed(&[], &[(220.0, 20.0)], &[]));
        let fig = dataset_with_list(list);
        let bare = dataset_with_list(None);
        let curve = (100.0, 124.0);
        let gridline = (153.0, 100.0);
        // The curve is found with the list, as without it.
        let with = snap_list(&fig, curve, LINES_ONLY, 1.0);
        assert!(with.snapped(), "{with:?}");
        assert_eq!(with, snap_list(&bare, curve, LINES_ONLY, 1.0));
        // Grid is for the Calibration only: a Point never snaps to it, list or not.
        for at in [gridline, curve] {
            assert!(!snap_list(&fig, at, GRID_ONLY, 1.0).snapped());
            assert!(!snap_list(&bare, at, GRID_ONLY, 1.0).snapped());
        }
        // With all three on, the list still comes first, then Lines; never Grid.
        assert_eq!(
            snap_list(&fig, (224.0, 23.0), ALL_OPTIONS, 1.0).kind,
            PointSnapKind::MarkerSymbol
        );
        assert_eq!(
            snap_list(&fig, curve, ALL_OPTIONS, 1.0).kind,
            PointSnapKind::Curve
        );
        assert!(!snap_list(&fig, gridline, ALL_OPTIONS, 1.0).snapped());
        // A removed symbol is no marker, and no curve either: Lines skips its pixels as before.
        let removed = dataset_with_list(Some(listed(&[], &[], &[(50.5, 50.5)])));
        assert!(!snap_list(&removed, (53.0, 48.0), ALL_OPTIONS, 1.0).snapped());
    }

    #[test]
    fn a_click_snaps_onto_the_list_and_a_drag_drops_where_released() {
        let fig = dataset_with_list(Some(listed(&[], &[(220.0, 20.0)], &[])));
        let img = options_image();
        let click = snap_point_action(
            Action::AddPoint { at: (224.0, 23.0) },
            &img,
            &fig,
            Some(0),
            1.0,
            MARKERS_ONLY,
            true,
            false,
        );
        assert_eq!(click, Action::AddPoint { at: (220.0, 20.0) });
        let preview = point_snap_preview(
            Mode::Pick,
            true,
            &img,
            (224.0, 23.0),
            fig.datasets.first(),
            1.0,
            MARKERS_ONLY,
            true,
            false,
        )
        .unwrap();
        assert_eq!((preview.x, preview.y), (220.0, 20.0));
        let moved = snap_point_action(
            Action::MovePoint {
                dataset: 0,
                point: 0,
                to: (224.0, 23.0),
            },
            &img,
            &fig,
            Some(0),
            1.0,
            MARKERS_ONLY,
            true,
            false,
        );
        // A drag drops the Point exactly where it is released, list or not.
        assert_eq!(
            moved,
            Action::MovePoint {
                dataset: 0,
                point: 0,
                to: (224.0, 23.0)
            }
        );
    }

    /// The Figure of the other tests, its first Dataset with a Marker list: detected (300, 200),
    /// boxed (200, 300) (indices 0 and 1).
    fn figure_with_markers() -> Figure {
        let mut p = figure();
        p.datasets[0].markers = Some(listed(&[(300.0, 200.0)], &[(200.0, 300.0)], &[]));
        p
    }

    /// A Marker-mode drag from image position `from` to `to`: the press, a move, the release.
    fn marker_drag(
        p: &Figure,
        v: &mut View,
        active: Option<usize>,
        from: (f64, f64),
        to: (f64, f64),
    ) -> (Drag, Action) {
        let (a, b) = (screen(v, from.0, from.1), screen(v, to.0, to.1));
        let s = Scene {
            active,
            ..scene(Mode::Marker, v, p)
        };
        let (mut d, press) = Drag::press(&s, false, BUTTON_LEFT, a);
        assert_eq!(press, Action::None);
        d.moved(v, b);
        let s = Scene {
            active,
            ..scene(Mode::Marker, v, p)
        };
        d.release(&s, BUTTON_LEFT, b)
    }

    #[test]
    fn dragging_a_box_in_marker_mode_adds_a_marker() {
        let p = figure_with_markers();
        let mut v = view();
        // Dragged from the top-left to the bottom-right corner, then the other way: the same box.
        for (from, to) in [
            ((400.0, 100.0), (430.0, 120.0)),
            ((430.0, 120.0), (400.0, 100.0)),
            ((400.0, 120.0), (430.0, 100.0)),
        ] {
            let (d, action) = marker_drag(&p, &mut v, Some(0), from, to);
            assert_eq!(d, Drag::None);
            let Action::AddMarker {
                dataset,
                x,
                y,
                width,
                height,
            } = action
            else {
                panic!("{action:?}");
            };
            assert_eq!(dataset, 0);
            for (got, want) in [(x, 400.0), (y, 100.0), (width, 30.0), (height, 20.0)] {
                assert!((got - want).abs() < 1e-9, "{got} != {want}");
            }
        }
        // The box goes to the active Dataset.
        let (_, action) = marker_drag(&p, &mut v, Some(1), (400.0, 100.0), (430.0, 120.0));
        assert!(
            matches!(action, Action::AddMarker { dataset: 1, .. }),
            "{action:?}"
        );
    }

    #[test]
    fn a_drag_that_starts_on_a_listed_marker_still_draws_a_box() {
        let p = figure_with_markers();
        let mut v = view();
        let (_, action) = marker_drag(&p, &mut v, Some(0), (300.0, 200.0), (330.0, 230.0));
        assert!(matches!(action, Action::AddMarker { .. }), "{action:?}");
    }

    #[test]
    fn a_box_without_width_or_height_adds_nothing() {
        let p = figure_with_markers();
        let mut v = view();
        // Moved far on the screen, but with no height: the Operation would refuse it.
        let (d, action) = marker_drag(&p, &mut v, Some(0), (400.0, 100.0), (430.0, 100.0));
        assert_eq!((d, action), (Drag::None, Action::None));
    }

    #[test]
    fn the_box_being_drawn_is_shown_once_the_pointer_moved() {
        let p = figure_with_markers();
        let mut v = view();
        let s = scene(Mode::Marker, &v, &p);
        let (mut d, _) = Drag::press(&s, false, BUTTON_LEFT, screen(&v, 400.0, 100.0));
        assert_eq!(d.marker_box(), None);
        let b = screen(&v, 430.0, 120.0);
        d.moved(&mut v, b);
        let (dataset, [from, to]) = d.marker_box().unwrap();
        assert_eq!(dataset, 0);
        assert_eq!(from, (400.0, 100.0));
        assert!((to.0 - 430.0).abs() < 1e-9 && (to.1 - 120.0).abs() < 1e-9);
        // Another mode shows none.
        let (d, _) = Drag::press(&scene(Mode::Pick, &v, &p), false, BUTTON_LEFT, (5.0, 5.0));
        assert_eq!(d.marker_box(), None);
    }

    #[test]
    fn clicking_a_listed_marker_in_marker_mode_selects_it() {
        let p = figure_with_markers();
        let v = view();
        let s = scene(Mode::Marker, &v, &p);
        for (marker, at) in [(0, (300.0, 200.0)), (1, (200.0, 300.0))] {
            let on = screen(&v, at.0, at.1);
            let (d, press) = Drag::press(&s, false, BUTTON_LEFT, on);
            assert_eq!(press, Action::None);
            // A small wobble under the click slop is still a click.
            let (d, action) = d.release(&s, BUTTON_LEFT, (on.0 + 2.0, on.1 + 1.0));
            assert_eq!(d, Drag::None);
            assert_eq!(action, Action::SelectMarker { dataset: 0, marker });
        }
    }

    #[test]
    fn a_click_off_the_markers_selects_and_adds_nothing() {
        let p = figure_with_markers();
        let v = view();
        // A removed position is not listed: it is not hit.
        let mut removed = figure_with_markers();
        removed.datasets[0].markers = Some(listed(&[], &[], &[(300.0, 200.0)]));
        for fig in [&p, &removed] {
            let s = scene(Mode::Marker, &v, fig);
            let empty = screen(&v, 400.0, 100.0);
            let (d, _) = Drag::press(&s, false, BUTTON_LEFT, empty);
            let (_, action) = d.release(&s, BUTTON_LEFT, empty);
            assert_eq!(action, Action::None);
        }
        let on_removed = screen(&v, 300.0, 200.0);
        let s2 = scene(Mode::Marker, &v, &removed);
        let (d, _) = Drag::press(&s2, false, BUTTON_LEFT, on_removed);
        assert_eq!(d.release(&s2, BUTTON_LEFT, on_removed).1, Action::None);
        // Only the active Dataset's list is hit.
        let other = Scene {
            active: Some(1),
            ..scene(Mode::Marker, &v, &p)
        };
        let on = screen(&v, 300.0, 200.0);
        let (d, _) = Drag::press(&other, false, BUTTON_LEFT, on);
        assert_eq!(d.release(&other, BUTTON_LEFT, on).1, Action::None);
    }

    #[test]
    fn marker_mode_needs_an_active_dataset() {
        let p = figure_with_markers();
        let v = view();
        for active in [None, Some(9)] {
            let s = Scene {
                active,
                ..scene(Mode::Marker, &v, &p)
            };
            let (d, action) = Drag::press(&s, false, BUTTON_LEFT, (50.0, 50.0));
            assert_eq!((d, action), (Drag::None, Action::NoDataset));
        }
    }

    #[test]
    fn marker_mode_ignores_other_buttons_and_pans_on_request() {
        let p = figure_with_markers();
        let v = view();
        let s = scene(Mode::Marker, &v, &p);
        let at = screen(&v, 300.0, 200.0);
        let (d, action) = Drag::press(&s, false, BUTTON_RIGHT, at);
        assert!(matches!(d, Drag::Pan { .. }));
        assert_eq!(action, Action::None);
        let (d, action) = Drag::press(&s, true, BUTTON_LEFT, at);
        assert!(matches!(d, Drag::Pan { .. }));
        assert_eq!(action, Action::None);
        // A right release does not end a Marker drag.
        let (d, _) = Drag::press(&s, false, BUTTON_LEFT, at);
        let (d, action) = d.release(&s, BUTTON_RIGHT, at);
        assert!(matches!(d, Drag::MarkerBox { .. }));
        assert_eq!(action, Action::None);
    }

    #[test]
    fn the_marker_hints_say_what_a_drag_and_a_click_do() {
        assert!(MARKER_HINT.contains("drag a box"), "{MARKER_HINT}");
        assert!(
            MARKER_HINT.contains("click a listed marker"),
            "{MARKER_HINT}"
        );
        for hint in [MARKER_HINT, PICK_HINT] {
            assert!(hint.contains("Marker list"), "{hint}");
        }
    }
}
