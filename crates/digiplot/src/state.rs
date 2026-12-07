//! The UI's interaction logic, without Slint, so it is unit-tested: the mode and pointer state
//! machine of the canvas (what a press, a move and a release do in each mode), hit-testing of
//! Points and Calibration crosses, the click-versus-drag threshold, the Calibration slot
//! sequence, the selection, and the text of the side panel's fields (values, snap-x, metadata).
//!
//! Nothing here changes a Project: a release returns an [`Action`] that `main.rs` applies through
//! core's `History`. Screen positions are logical pixels from the canvas's top-left corner;
//! image positions are pixels of the full source image (see [`View`]).

use digiplot_core::{
    Calibration, CalibrationPoint, CalibrationSlot, Metadata, Project, RecordType, Source,
    XCondition, export_order, format_value,
};

use crate::view::View;

/// A press on a Point or a Calibration cross hits it within this distance, in screen pixels.
pub const HIT_RADIUS: f64 = 8.0;
/// A pointer that moves less than this (screen pixels) between press and release is a click.
pub const CLICK_SLOP: f64 = 4.0;

/// Mouse buttons as the canvas reports them.
pub const BUTTON_LEFT: i32 = 0;
pub const BUTTON_RIGHT: i32 = 2;

/// Name of the Dataset created by the first Point picked in a Project without one.
pub const FIRST_DATASET: &str = "dataset 1";

/// What a left press on the canvas does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Left drag pans.
    Navigate,
    /// Left drag sets the Crop region.
    Crop,
    /// Left click places the current Calibration point; a drag on a cross moves it (except
    /// while an unset point is being placed: see [`Scene::placing`]).
    Calibrate,
    /// Left click adds a Point; a drag on a Point moves it; right click on one removes it.
    Pick,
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

fn slot_index(slot: CalibrationSlot) -> usize {
    SLOTS.iter().position(|s| *s == slot).unwrap_or(0)
}

/// The first unset slot after `after` (in X1, X2, Y1, Y2 order, wrapping round), or from X1
/// without `after`; `None` when all four are set.
pub fn next_unset(cal: &Calibration, after: Option<CalibrationSlot>) -> Option<CalibrationSlot> {
    let start = after.map_or(0, |s| slot_index(s) + 1);
    (0..SLOTS.len())
        .map(|i| SLOTS[(start + i) % SLOTS.len()])
        .find(|s| cal.point(*s).is_none())
}

/// Calibrate mode: the slot the next click places and the position placed but not yet given a
/// value. The point goes into the Project only with its value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Calibrate {
    pub slot: Option<CalibrationSlot>,
    /// Image pixel clicked for `slot`, waiting for its value.
    pub pending: Option<(f64, f64)>,
}

impl Calibrate {
    /// Entering Calibrate mode: the first unset slot.
    pub fn start(cal: &Calibration) -> Self {
        Self {
            slot: next_unset(cal, None),
            pending: None,
        }
    }

    /// Choose the slot the next click (or value) sets; drops a pending position.
    pub fn select(&mut self, slot: CalibrationSlot) {
        self.slot = Some(slot);
        self.pending = None;
    }

    /// A click at image pixel `at`: becomes the pending position of the current slot.
    pub fn place(&mut self, at: (f64, f64)) -> Result<CalibrationSlot, String> {
        let slot = self.slot.ok_or_else(|| {
            "The Calibration is complete: choose X1, X2, Y1 or Y2 to place it again.".to_string()
        })?;
        self.pending = Some(at);
        Ok(slot)
    }

    /// The Calibration point the typed `value` sets: at the pending position, else where the
    /// slot already is (changing only its value).
    pub fn point_for(
        &self,
        cal: &Calibration,
        value: f64,
    ) -> Result<(CalibrationSlot, CalibrationPoint), String> {
        let slot = self
            .slot
            .ok_or_else(|| "Choose X1, X2, Y1 or Y2 first.".to_string())?;
        let (px, py) = match (self.pending, cal.point(slot)) {
            (Some(at), _) => at,
            (None, Some(p)) => (p.px, p.py),
            (None, None) => {
                return Err(format!(
                    "Click on the image to place {} first.",
                    slot_name(slot)
                ));
            }
        };
        Ok((slot, CalibrationPoint { px, py, value }))
    }

    /// After the current slot was set: on to the next unset slot.
    pub fn committed(&mut self, cal: &Calibration) {
        self.pending = None;
        self.slot = next_unset(cal, self.slot);
    }

    /// After an undo or redo changed the Calibration: drop the pending position and, when no slot
    /// is chosen, take the first unset one (an undone point is placed again by the next click).
    pub fn after_history(&mut self, cal: &Calibration) {
        self.pending = None;
        if self.slot.is_none() {
            self.slot = next_unset(cal, None);
        }
    }
}

/// The text a value field shows for a slot: its value, written so it reads back exactly.
pub fn slot_value_text(cal: &Calibration, slot: Option<CalibrationSlot>) -> String {
    slot.and_then(|s| cal.point(s))
        .map(|p| p.value.to_string())
        .unwrap_or_default()
}

/// One line of the Calibration panel: `px 60.0, py 360.0 → 0.0`, or `not set`.
pub fn slot_text(cal: &Calibration, slot: CalibrationSlot) -> String {
    match cal.point(slot) {
        Some(p) => format!("px {:.1}, py {:.1} → {}", p.px, p.py, format_value(p.value)),
        None => "not set".into(),
    }
}

/// `complete`, the missing slots, or why the four points do not make a Calibration.
pub fn calibration_status(cal: &Calibration) -> String {
    let missing: Vec<&str> = SLOTS
        .iter()
        .filter(|s| cal.point(**s).is_none())
        .map(|s| slot_name(*s))
        .collect();
    if !missing.is_empty() {
        return format!("Missing: {}.", missing.join(", "));
    }
    match cal.to_value(0.0, 0.0) {
        Ok(_) => "Complete.".into(),
        Err(e) => format!("Not usable: {e}."),
    }
}

/// A number typed by the user: finite, `.` as decimal separator, exponent allowed (`1e-3`).
pub fn parse_value(text: &str) -> Result<f64, String> {
    let t = text.trim().replace('\u{2212}', "-");
    if t.is_empty() {
        return Err("Type a number.".into());
    }
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(format!("`{}` is not a finite number.", text.trim())),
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

/// A colour typed as `#rrggbb` (the `#` is optional, case is free).
pub fn parse_hex(text: &str) -> Result<[u8; 3], String> {
    let t = text.trim();
    let digits = t.strip_prefix('#').unwrap_or(t);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("`{t}` is not a colour: type it as #rrggbb."));
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).expect("hex digits");
    Ok([channel(0), channel(2), channel(4)])
}

/// A colour as the field shows it: `#e6194b`.
pub fn format_hex(colour: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", colour[0], colour[1], colour[2])
}

/// The colour of the source-image pixel under image position `at`, or `None` outside the image.
pub fn pixel_at(image: &digiplot_core::RgbaImage, at: (f64, f64)) -> Option<[u8; 3]> {
    let (x, y) = (at.0.floor(), at.1.floor());
    if !(x >= 0.0 && y >= 0.0 && x < f64::from(image.width()) && y < f64::from(image.height())) {
        return None;
    }
    let [r, g, b, _] = image.get_pixel(x as u32, y as u32).0;
    Some([r, g, b])
}

/// Snap-x values typed as a comma-separated list: `1, 10, 1e2`. Empty items are ignored, so
/// blank text is no values.
pub fn parse_snap_x(text: &str) -> Result<Vec<f64>, String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| parse_value(s).map_err(|_| format!("snap-x: `{s}` is not a finite number")))
        .collect()
}

/// Snap-x values as the field shows them: `1, 10, 0.5`.
pub fn format_snap_x(values: &[f64]) -> String {
    values
        .iter()
        .map(f64::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A field of the metadata panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaField {
    Paper,
    Page,
    Source,
    Figure,
    RecordType,
    XCondition,
    XUnit,
    YUnit,
    Note,
    SnapX,
}

/// The choice of an enum field that leaves it unset.
pub const UNSET: &str = "(unset)";

impl MetaField {
    pub const ALL: [MetaField; 10] = [
        MetaField::Paper,
        MetaField::Page,
        MetaField::Source,
        MetaField::Figure,
        MetaField::RecordType,
        MetaField::XCondition,
        MetaField::XUnit,
        MetaField::YUnit,
        MetaField::Note,
        MetaField::SnapX,
    ];

    /// The fields edited as text (the others are combo boxes).
    pub const TEXT: [MetaField; 7] = [
        MetaField::Paper,
        MetaField::Page,
        MetaField::Figure,
        MetaField::XUnit,
        MetaField::YUnit,
        MetaField::Note,
        MetaField::SnapX,
    ];

    /// The key the UI sends with an edit.
    pub fn key(self) -> &'static str {
        match self {
            MetaField::Paper => "paper",
            MetaField::Page => "page",
            MetaField::Source => "source",
            MetaField::Figure => "figure",
            MetaField::RecordType => "type",
            MetaField::XCondition => "x",
            MetaField::XUnit => "x-unit",
            MetaField::YUnit => "y-unit",
            MetaField::Note => "note",
            MetaField::SnapX => "snap-x",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The choices of an enum field, [`UNSET`] first; empty for a text field.
    pub fn choices(self) -> Vec<&'static str> {
        let values: Vec<&'static str> = match self {
            MetaField::Source => Source::ALL.iter().map(|v| v.as_str()).collect(),
            MetaField::RecordType => RecordType::ALL.iter().map(|v| v.as_str()).collect(),
            MetaField::XCondition => XCondition::ALL.iter().map(|v| v.as_str()).collect(),
            _ => return Vec::new(),
        };
        std::iter::once(UNSET).chain(values).collect()
    }
}

/// The text a field shows for the metadata (an enum field: its value, or [`UNSET`]).
pub fn field_text(m: &Metadata, field: MetaField) -> String {
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    match field {
        MetaField::Paper => text(&m.paper),
        MetaField::Page => m.page.map(|p| p.to_string()).unwrap_or_default(),
        MetaField::Source => m.source.map_or(UNSET, |v| v.as_str()).into(),
        MetaField::Figure => text(&m.figure),
        MetaField::RecordType => m.record_type.map_or(UNSET, |v| v.as_str()).into(),
        MetaField::XCondition => m.x_condition.map_or(UNSET, |v| v.as_str()).into(),
        MetaField::XUnit => text(&m.x_unit),
        MetaField::YUnit => text(&m.y_unit),
        MetaField::Note => text(&m.note),
        MetaField::SnapX => format_snap_x(&m.snap_x),
    }
}

/// Index of the field's value in [`MetaField::choices`] (0, unset, for a text field).
pub fn choice_index(m: &Metadata, field: MetaField) -> i32 {
    let text = field_text(m, field);
    field.choices().iter().position(|c| *c == text).unwrap_or(0) as i32
}

/// Set a field from the text the user typed or chose. Text is trimmed; blank (or [`UNSET`])
/// unsets the field. Refused, leaving the metadata unchanged, for a page that is not a whole
/// number, a snap-x list with a non-number, or a value an enum field does not take.
pub fn set_field(m: &mut Metadata, field: MetaField, text: &str) -> Result<(), String> {
    let t = text.trim();
    let opt = || (!t.is_empty()).then(|| t.to_string());
    let unset = t.is_empty() || t == UNSET;
    match field {
        MetaField::Paper => m.paper = opt(),
        MetaField::Page => {
            m.page = if t.is_empty() {
                None
            } else {
                Some(
                    t.parse::<u32>()
                        .map_err(|_| format!("page: `{t}` is not a whole number (0 or more)"))?,
                )
            }
        }
        MetaField::Source => m.source = if unset { None } else { Some(t.parse()?) },
        MetaField::Figure => m.figure = opt(),
        MetaField::RecordType => m.record_type = if unset { None } else { Some(t.parse()?) },
        MetaField::XCondition => m.x_condition = if unset { None } else { Some(t.parse()?) },
        MetaField::XUnit => m.x_unit = opt(),
        MetaField::YUnit => m.y_unit = opt(),
        MetaField::Note => m.note = opt(),
        MetaField::SnapX => m.snap_x = parse_snap_x(t)?,
    }
    Ok(())
}

/// A keyboard command of the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    Delete,
    Save,
}

/// The command of a key press: Ctrl+Z undo; Ctrl+Y and Ctrl+Shift+Z redo; Ctrl+S save; Delete
/// or Backspace delete. `text` is Slint's key text (`"z"`, `"Z"`, `"\u{7f}"` for Delete).
pub fn shortcut(text: &str, ctrl: bool, shift: bool) -> Option<Command> {
    let key = text.to_lowercase();
    match (ctrl, key.as_str()) {
        (true, "z") if shift => Some(Command::Redo),
        (true, "z") => Some(Command::Undo),
        (true, "y") => Some(Command::Redo),
        (true, "s") if !shift => Some(Command::Save),
        (false, "\u{7f}" | "\u{8}") => Some(Command::Delete),
        _ => None,
    }
}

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
    /// Make the selection valid for `project` (after an edit, undo or redo): an active Dataset
    /// whenever there is one, the selected Point only if it exists in the active Dataset.
    pub fn normalise(&mut self, project: &Project) {
        let n = project.datasets.len();
        self.active = (n > 0).then(|| self.active.unwrap_or(0).min(n - 1));
        self.point = self.point.filter(|&(d, p)| {
            Some(d) == self.active
                && project
                    .datasets
                    .get(d)
                    .is_some_and(|ds| p < ds.points.len())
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

/// The Point under the screen position `at`, within [`HIT_RADIUS`] times `scale` (the marker
/// size factor): the nearest Point of the
/// active Dataset if one is in reach, else the nearest of the others. Of Points equally near, the
/// later one (drawn on top).
pub fn hit_point(
    project: &Project,
    view: &View,
    at: (f64, f64),
    active: Option<usize>,
    scale: f64,
) -> Option<(usize, usize)> {
    let nearest = |datasets: &mut dyn Iterator<Item = usize>| {
        let mut best: Option<((usize, usize), f64)> = None;
        for d in datasets {
            for (i, p) in project.datasets[d].points.iter().enumerate() {
                let dist = distance(view.image_to_screen(p.px, p.py), at);
                if dist <= HIT_RADIUS * scale && best.is_none_or(|(_, b)| dist <= b) {
                    best = Some(((d, i), dist));
                }
            }
        }
        best.map(|(hit, _)| hit)
    };
    let n = project.datasets.len();
    let active = active.filter(|a| *a < n);
    active
        .and_then(|a| nearest(&mut std::iter::once(a)))
        .or_else(|| nearest(&mut (0..n).filter(|d| Some(*d) != active)))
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
        if let Some(p) = cal.point(slot) {
            let dist = distance(view.image_to_screen(p.px, p.py), at);
            if dist <= HIT_RADIUS * scale && best.is_none_or(|(_, b)| dist <= b) {
                best = Some((slot, dist));
            }
        }
    }
    best.map(|(slot, _)| slot)
}

/// The pointer drag in progress on the canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    None,
    /// Moving the image. It starts panning only once the pointer has moved more than
    /// [`CLICK_SLOP`] from `start`, so a right click (delete) does not nudge the view.
    Pan {
        button: i32,
        start: (f64, f64),
        last: (f64, f64),
        moved: bool,
    },
    /// A left press on empty canvas in Pick or Calibrate mode: a click (add a Point, place a
    /// Calibration point) on release, or a pan once it moves.
    Click {
        start: (f64, f64),
    },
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
}

/// What a press or release asks the App to do. Positions named `at`/`to` are image pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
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
}

/// What the canvas needs to know at a press.
pub struct Scene<'a> {
    pub mode: Mode,
    pub view: &'a View,
    pub project: &'a Project,
    pub active: Option<usize>,
    /// Calibrate mode is placing a slot that is not set yet: every click places it, even on a
    /// cross (X1 and Y1 often share the origin), so crosses are not hit-tested.
    pub placing: bool,
    /// Marker size factor (Settings): the hit radius grows with the drawn markers.
    pub marker_scale: f64,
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
            Mode::Navigate => (pan_drag, Action::None),
            Mode::Crop => (
                Drag::Crop {
                    start: image_at,
                    current: image_at,
                },
                Action::None,
            ),
            Mode::Pick => {
                match hit_point(scene.project, view, at, scene.active, scene.marker_scale) {
                    Some((dataset, point)) => {
                        let p = scene.project.datasets[dataset].points[point];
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
            Mode::Calibrate if scene.placing => (Drag::Click { start: at }, Action::None),
            Mode::Calibrate => {
                match hit_cross(&scene.project.calibration, view, at, scene.marker_scale) {
                    Some(slot) => {
                        let p = scene
                            .project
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
        let ends = match self {
            Drag::None => false,
            Drag::Pan { button: b, .. } => b == button,
            _ => button == BUTTON_LEFT,
        };
        if !ends {
            return (self, Action::None);
        }
        let action = match self {
            Drag::None => Action::None,
            Drag::Pan { start, moved, .. } => {
                match (scene.mode, button, moved) {
                    // A right click on a Point (any Dataset) deletes it.
                    (Mode::Pick, BUTTON_RIGHT, false) => {
                        match hit_point(
                            scene.project,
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
pub fn point_rows(project: &Project, dataset: usize) -> Vec<PointRow> {
    let Ok(d) = project.dataset(dataset) else {
        return Vec::new();
    };
    match project.dataset_values(dataset) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use CalibrationSlot::*;
    use digiplot_core::AxisScale;

    #[test]
    fn hex_parses_with_or_without_hash_and_any_case() {
        assert_eq!(parse_hex("#e6194b"), Ok([230, 25, 75]));
        assert_eq!(parse_hex("  E6194B "), Ok([230, 25, 75]));
        assert_eq!(parse_hex("#000000"), Ok([0, 0, 0]));
        assert_eq!(parse_hex("#ffffff"), Ok([255, 255, 255]));
    }

    #[test]
    fn hex_refuses_malformed_text() {
        for bad in [
            "", "#", "#fff", "#12345", "#1234567", "#gg0000", "red", "##112233", "#é12345",
        ] {
            assert!(parse_hex(bad).is_err(), "{bad:?} must be refused");
        }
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
        let mut image = digiplot_core::RgbaImage::new(4, 3);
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
    fn project() -> Project {
        let mut p = Project::new("fig");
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

    fn scene<'a>(mode: Mode, view: &'a View, project: &'a Project) -> Scene<'a> {
        Scene {
            mode,
            view,
            project,
            active: Some(0),
            placing: false,
            marker_scale: 1.0,
        }
    }

    #[test]
    fn placing_an_unset_point_clicks_through_crosses() {
        // X1 is set at the origin; Y1 is being placed there too.
        let mut p = Project::new("fig");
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
        // Not placing (the current slot is set, or none is current): the cross is hit.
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
        let p = project();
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
        assert_eq!(hit_point(&Project::new("e"), &v, at, Some(0), 1.0), None);
    }

    #[test]
    fn hit_radius_follows_the_marker_scale() {
        let p = project();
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
        let mut p = Project::new("fig");
        let d = p.add_dataset("A").unwrap();
        p.add_point(d, 50.0, 50.0).unwrap();
        p.add_point(d, 50.0, 50.0).unwrap();
        let v = View::new(100.0, 100.0);
        assert_eq!(hit_point(&p, &v, (50.0, 50.0), Some(0), 1.0), Some((0, 1)));
    }

    #[test]
    fn hit_cross_finds_the_nearest_set_point() {
        let p = project();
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

    #[test]
    fn slot_sequence() {
        let mut c = Calibration::new();
        assert_eq!(next_unset(&c, None), Some(X1));
        c.set_point(X1, cp(0.0, 0.0, 1.0)).unwrap();
        assert_eq!(next_unset(&c, Some(X1)), Some(X2));
        c.set_point(Y1, cp(0.0, 10.0, 1.0)).unwrap();
        // After Y1, wraps round past the set X1 to X2.
        assert_eq!(next_unset(&c, Some(Y1)), Some(Y2));
        c.set_point(Y2, cp(0.0, 0.0, 2.0)).unwrap();
        assert_eq!(next_unset(&c, Some(Y2)), Some(X2));
        c.set_point(X2, cp(9.0, 0.0, 2.0)).unwrap();
        assert_eq!(next_unset(&c, Some(X2)), None);
    }

    #[test]
    fn calibrate_places_then_commits_with_a_value() {
        let mut p = Project::new("fig");
        let mut cal = Calibrate::start(&p.calibration);
        assert_eq!(cal.slot, Some(X1));
        // A value before a click is refused, with a hint.
        assert!(
            cal.point_for(&p.calibration, 1.0)
                .unwrap_err()
                .contains("X1")
        );
        assert_eq!(cal.place((60.0, 360.0)), Ok(X1));
        let (slot, point) = cal.point_for(&p.calibration, 0.0).unwrap();
        assert_eq!((slot, point), (X1, cp(60.0, 360.0, 0.0)));
        p.calibration.set_point(slot, point).unwrap();
        cal.committed(&p.calibration);
        assert_eq!(
            cal,
            Calibrate {
                slot: Some(X2),
                pending: None
            }
        );

        for (slot, at, v) in [
            (X2, (560.0, 360.0), 10.0),
            (Y1, (60.0, 360.0), 0.0),
            (Y2, (60.0, 24.0), 6.0),
        ] {
            assert_eq!(cal.place(at), Ok(slot));
            let (s, pt) = cal.point_for(&p.calibration, v).unwrap();
            p.calibration.set_point(s, pt).unwrap();
            cal.committed(&p.calibration);
        }
        assert!(p.calibration.is_complete());
        assert_eq!(cal.slot, None);
        assert!(cal.place((1.0, 1.0)).unwrap_err().contains("complete"));

        // Re-set X2's value only: the point stays where it is.
        cal.select(X2);
        let (s, pt) = cal.point_for(&p.calibration, 20.0).unwrap();
        assert_eq!((s, pt), (X2, cp(560.0, 360.0, 20.0)));
        // A new click moves it; selecting again drops the pending position.
        cal.place((500.0, 300.0)).unwrap();
        assert_eq!(
            cal.point_for(&p.calibration, 20.0).unwrap().1,
            cp(500.0, 300.0, 20.0)
        );
        cal.select(Y1);
        assert_eq!(cal.pending, None);
        assert_eq!(slot_value_text(&p.calibration, Some(Y2)), "6");
        assert_eq!(slot_value_text(&p.calibration, None), "");
    }

    #[test]
    fn calibrate_after_undo_takes_the_unset_slot() {
        let mut p = Project::new("fig");
        for (slot, pt) in [
            (X1, cp(60.0, 360.0, 0.0)),
            (X2, cp(560.0, 360.0, 10.0)),
            (Y1, cp(60.0, 360.0, 0.0)),
        ] {
            p.calibration.set_point(slot, pt).unwrap();
        }
        let before_y2 = p.calibration.clone();
        p.calibration.set_point(Y2, cp(60.0, 24.0, 6.0)).unwrap();
        let mut cal = Calibrate::start(&p.calibration);
        assert_eq!(cal.slot, None, "complete: no slot to place");
        // Undo of Y2: the next click places Y2 again.
        cal.pending = Some((1.0, 1.0));
        cal.after_history(&before_y2);
        assert_eq!(
            cal,
            Calibrate {
                slot: Some(Y2),
                pending: None
            }
        );
        // A slot the user chose is kept.
        cal.select(X1);
        cal.after_history(&before_y2);
        assert_eq!(cal.slot, Some(X1));
    }

    #[test]
    fn calibration_texts() {
        let mut c = Calibration::new();
        assert_eq!(calibration_status(&c), "Missing: X1, X2, Y1, Y2.");
        assert_eq!(slot_text(&c, X1), "not set");
        c.set_point(X1, cp(60.0, 360.0, 0.5)).unwrap();
        assert_eq!(slot_text(&c, X1), "px 60.0, py 360.0 → 0.5");
        assert_eq!(calibration_status(&project().calibration), "Complete.");
        let mut bad = project().calibration;
        bad.x2 = bad.x1;
        assert!(calibration_status(&bad).starts_with("Not usable: "));
        let mut log = project().calibration;
        assert!(log.set_y_scale(AxisScale::Log10).is_err());
        log.x_scale = AxisScale::Log10; // hand-edited: X1 is 0 on a log axis
        assert!(calibration_status(&log).contains("greater than 0"));
    }

    #[test]
    fn numbers_and_snap_x() {
        assert_eq!(parse_value(" 1.5e-3 "), Ok(0.0015));
        assert_eq!(parse_value("\u{2212}2"), Ok(-2.0));
        assert!(parse_value("").is_err());
        assert!(parse_value("1,5").is_err());
        assert!(parse_value("inf").is_err());
        assert!(parse_value("NaN").is_err());
        assert_eq!(parse_snap_x("1, 10,100 ,"), Ok(vec![1.0, 10.0, 100.0]));
        assert_eq!(parse_snap_x("  "), Ok(vec![]));
        let err = parse_snap_x("1, ten").unwrap_err();
        assert!(err.contains("`ten`"), "{err}");
        assert_eq!(format_snap_x(&[1.0, 0.5, 1e-7]), "1, 0.5, 0.0000001");
        assert_eq!(
            parse_snap_x(&format_snap_x(&[1.0, 0.5, 1e-7])),
            Ok(vec![1.0, 0.5, 1e-7])
        );
    }

    #[test]
    fn metadata_fields_round_trip_and_validate() {
        let mut m = Metadata::default();
        for f in MetaField::ALL {
            assert_eq!(MetaField::from_key(f.key()), Some(f));
        }
        assert_eq!(MetaField::from_key("pages"), None);
        set_field(&mut m, MetaField::Paper, " Doe_2020 ").unwrap();
        set_field(&mut m, MetaField::Page, "3").unwrap();
        set_field(&mut m, MetaField::Source, "si").unwrap();
        set_field(&mut m, MetaField::Figure, "Fig. 1").unwrap();
        set_field(&mut m, MetaField::RecordType, "gvalue").unwrap();
        set_field(&mut m, MetaField::XCondition, "dose_rate").unwrap();
        set_field(&mut m, MetaField::XUnit, "Gy/s").unwrap();
        set_field(&mut m, MetaField::YUnit, "molecules/100 eV").unwrap();
        set_field(&mut m, MetaField::Note, "±5 %").unwrap();
        set_field(&mut m, MetaField::SnapX, "1, 10").unwrap();
        assert_eq!(m.paper.as_deref(), Some("Doe_2020"));
        assert_eq!(m.page, Some(3));
        assert_eq!(m.source, Some(Source::Si));
        assert_eq!(m.record_type, Some(RecordType::Gvalue));
        assert_eq!(m.x_condition, Some(XCondition::DoseRate));
        assert_eq!(m.snap_x, [1.0, 10.0]);
        for f in MetaField::ALL {
            // The shown text sets the same value back.
            let mut again = m.clone();
            set_field(&mut again, f, &field_text(&m, f)).unwrap();
            assert_eq!(again, m, "{f:?}");
        }
        assert_eq!(choice_index(&m, MetaField::Source), 2);
        assert_eq!(choice_index(&m, MetaField::XCondition), 2);
        assert_eq!(choice_index(&m, MetaField::Paper), 0);

        // Refusals leave the metadata unchanged.
        let before = m.clone();
        assert!(set_field(&mut m, MetaField::Page, "3.5").is_err());
        assert!(set_field(&mut m, MetaField::Page, "-1").is_err());
        assert!(set_field(&mut m, MetaField::SnapX, "1, x").is_err());
        assert!(set_field(&mut m, MetaField::Source, "supplementary").is_err());
        assert_eq!(m, before);

        // Blank text and the unset choice clear a field.
        set_field(&mut m, MetaField::Paper, "  ").unwrap();
        set_field(&mut m, MetaField::Page, "").unwrap();
        set_field(&mut m, MetaField::Source, UNSET).unwrap();
        set_field(&mut m, MetaField::SnapX, "").unwrap();
        assert_eq!((m.paper.clone(), m.page, m.source), (None, None, None));
        assert!(m.snap_x.is_empty());
        assert_eq!(field_text(&m, MetaField::Source), UNSET);
        assert_eq!(choice_index(&m, MetaField::Source), 0);
    }

    #[test]
    fn enum_choices_start_with_unset() {
        assert_eq!(MetaField::Source.choices(), [UNSET, "main", "si"]);
        assert_eq!(MetaField::RecordType.choices().len(), 5);
        assert_eq!(MetaField::XCondition.choices().len(), 10);
        assert!(MetaField::Note.choices().is_empty());
        for f in MetaField::TEXT {
            assert!(f.choices().is_empty(), "{f:?}");
        }
    }

    #[test]
    fn shortcuts() {
        assert_eq!(shortcut("z", true, false), Some(Command::Undo));
        assert_eq!(shortcut("Z", true, true), Some(Command::Redo));
        assert_eq!(shortcut("y", true, false), Some(Command::Redo));
        assert_eq!(shortcut("s", true, false), Some(Command::Save));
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
        let mut p = project();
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
        let p = project();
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
        let p = project();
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
        let p = project();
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
    fn right_click_on_a_point_deletes_it_and_right_drag_pans() {
        let p = project();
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
        let p = project();
        let v = view();
        let at = (50.0, 50.0);
        let (d, _) = Drag::press(&scene(Mode::Navigate, &v, &p), true, 1, at);
        let (kept, action) = d.release(&scene(Mode::Navigate, &v, &p), BUTTON_LEFT, at);
        assert_eq!((kept, action), (d, Action::None));
        let (d, _) = Drag::press(&scene(Mode::Pick, &v, &p), false, BUTTON_LEFT, at);
        assert_eq!(d.release(&scene(Mode::Pick, &v, &p), BUTTON_RIGHT, at).0, d);
    }

    #[test]
    fn calibrate_click_places_and_drag_on_a_cross_moves_it() {
        let p = project();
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
        assert_eq!(d.release(&s, BUTTON_LEFT, on_x2).1, Action::None);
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

    #[test]
    fn navigate_and_crop_presses() {
        let p = project();
        let v = view();
        let at = screen(&v, 10.0, 20.0);
        let (d, _) = Drag::press(&scene(Mode::Navigate, &v, &p), false, BUTTON_LEFT, at);
        assert!(matches!(
            d,
            Drag::Pan {
                button: BUTTON_LEFT,
                ..
            }
        ));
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
        let mut p = project();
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
}
