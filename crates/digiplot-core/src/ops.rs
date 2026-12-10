//! Operations: the one vocabulary in which a Project is changed from outside the canvas (an AI
//! agent through `digiplot-mcp`, headless or live; ADR 0005), with the same meaning everywhere.
//!
//! An [`Operation`] is a serde enum (JSON object with an `"op"` tag in snake case) applied to one
//! Figure of a [`History`]'s Project, named by its index, by [`apply`]: each Operation is exactly
//! one undo step, or refused and leaving the History untouched. Positions are pixels of the full
//! source image (y down); `value`s are data values. [`ProjectState`] is the matching read side: a
//! serialisable summary of one Figure.
//!
//! Most Operations need only the Figure. `auto_trace` also reads the source image, which the
//! History does not hold: give it to [`apply_with_image`]; [`apply`] refuses `auto_trace` with a
//! readable error.
//!
//! ```json
//! {"op": "set_calibration",
//!  "x1": {"px": 100, "py": 400, "value": 0},  "x2": {"px": 300, "py": 400, "value": 10},
//!  "y1": {"px": 100, "py": 400, "value": 0},  "y2": {"px": 100, "py": 200, "value": 100},
//!  "x_scale": "linear", "y_scale": "log10"}
//! {"op": "add_dataset", "name": "OH", "colour": "#e6194b"}
//! {"op": "add_points", "dataset": "OH", "points": [{"px": 120, "py": 380}, {"px": 140, "py": 350}]}
//! {"op": "set_metadata", "fields": {"paper": "Doe2020", "page": 7, "snap_x": [1, 10, 100]}}
//! {"op": "auto_trace", "dataset": "OH", "kind": "line", "n": 40, "metric": "rgb", "tolerance": 60, "replace": true}
//! {"op": "set_trace_settings", "dataset": "OH", "metric": "delta_e", "tolerance": 12}
//! {"op": "add_zone", "dataset": "OH", "mode": "include",
//!  "shape": {"kind": "rect", "x": 100, "y": 120, "width": 300, "height": 200}}
//! {"op": "clear_zones", "dataset": "OH"}
//! {"op": "clear_points", "dataset": "OH"}
//! ```

use std::collections::BTreeMap;
use std::fmt;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::calibration::{
    AxisScale, Calibration, CalibrationError, CalibrationPoint, CalibrationSlot,
};
use crate::colours::{format_hex, parse_hex};
use crate::history::History;
use crate::metadata::{MetaField, Metadata, format_snap_x, set_field};
use crate::project::{
    CropRegion, Figure, Point, Project, ProjectError, ZoneMode, ZoneShape, ZoneStamp,
};
use crate::trace::{ColourMetric, LineSampling, TraceError, TraceKind};
use crate::trace_job::{TraceIdentity, TraceJob};

/// A Dataset, by its index (as in [`ProjectState`]) or by its exact name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DatasetRef {
    Index(usize),
    Name(String),
}

impl From<usize> for DatasetRef {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

impl From<&str> for DatasetRef {
    fn from(name: &str) -> Self {
        Self::Name(name.to_string())
    }
}

/// A Figure of a Project, by its index (from 0, as in [`FigureInfo`]) or by its exact slug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FigureRef {
    Index(usize),
    Slug(String),
}

impl From<usize> for FigureRef {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

impl From<&str> for FigureRef {
    fn from(slug: &str) -> Self {
        Self::Slug(slug.to_string())
    }
}

/// One Figure of a Project, as `list_figures` gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigureInfo {
    /// The index to pass as `figure` (from 0).
    pub index: usize,
    /// The Figure's slug, which also names its folder `figures/<slug>/`: the other way to pass
    /// `figure`.
    pub slug: String,
    /// The Figure's name (its metadata `figure`, e.g. "Fig. 3"), if set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The window shows this Figure, so a call with no `figure` acts on it (Live mode only).
    #[serde(default, skip_serializing_if = "is_false")]
    pub active: bool,
    pub image_width: u32,
    pub image_height: u32,
    /// The Calibration is complete and usable.
    pub calibrated: bool,
    pub datasets: usize,
    /// Points in all its Datasets.
    pub points: usize,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl FigureInfo {
    /// The Figures of `project` in order; `active` is the one the window shows, if any.
    pub fn list(project: &Project, active: Option<usize>) -> Vec<Self> {
        (0..project.figures.len())
            .map(|i| Self::of(project, i, active == Some(i)))
            .collect()
    }

    fn of(project: &Project, index: usize, active: bool) -> Self {
        let f = &project.figures[index];
        Self {
            index,
            slug: f.slug.clone(),
            name: f.metadata.figure.clone().filter(|n| !n.trim().is_empty()),
            active,
            image_width: f.image_width,
            image_height: f.image_height,
            calibrated: f.calibration.to_value(0.0, 0.0).is_ok(),
            datasets: f.datasets.len(),
            points: f.datasets.iter().map(|d| d.points.len()).sum(),
        }
    }

    /// The Figure at `index` of `project`; `None` if there is no such Figure.
    pub fn at(project: &Project, index: usize, active: Option<usize>) -> Option<Self> {
        (index < project.figures.len()).then(|| Self::of(project, index, active == Some(index)))
    }

    /// `0 `fig` ("Fig. 2")`: how an error names a Figure.
    fn label(&self) -> String {
        match &self.name {
            Some(name) => format!("{} `{}` (\"{}\")", self.index, self.slug, name),
            None => format!("{} `{}`", self.index, self.slug),
        }
    }
}

/// The Figures of `project`, in a sentence part for an error: ``0 `fig`; 1 `fig-2` ("Fig. 3")``.
fn figure_labels(project: &Project) -> String {
    FigureInfo::list(project, None)
        .iter()
        .map(FigureInfo::label)
        .collect::<Vec<_>>()
        .join("; ")
}

/// The index of the Figure a call acts on. With `figure`, that Figure (an index, or an exact
/// slug), or an error listing the Figures there are. Without it, `default` (Live mode: the Figure
/// the window shows), else the Project's only Figure; a Project of several Figures with no
/// default is an error that lists them, so a call never guesses which one was meant.
pub fn resolve_figure(
    project: &Project,
    figure: Option<&FigureRef>,
    default: Option<usize>,
) -> Result<usize, String> {
    let count = project.figures.len();
    match figure {
        Some(FigureRef::Index(i)) if *i < count => Ok(*i),
        Some(FigureRef::Slug(slug)) => project
            .figures
            .iter()
            .position(|f| f.slug == slug.trim())
            .ok_or_else(|| {
                format!(
                    "no Figure with slug `{slug}`: the Figures are {}. Pass `figure` as one of \
                     these indices or slugs",
                    figure_labels(project)
                )
            }),
        Some(FigureRef::Index(i)) => Err(format!(
            "no Figure with index {i}: the Figures are {}. Pass `figure` as one of these \
             indices or slugs",
            figure_labels(project)
        )),
        None => match default {
            Some(i) if i < count => Ok(i),
            _ if count == 1 => Ok(0),
            _ => Err(format!(
                "this Project has {count} Figures, so say which one with `figure` (an index or \
                 a slug): {}",
                figure_labels(project)
            )),
        },
    }
}

/// A colour: `"#rrggbb"` (the `#` is optional) or `[r, g, b]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ColourSpec {
    Hex(String),
    Rgb([u8; 3]),
}

impl ColourSpec {
    fn rgb(&self) -> Result<[u8; 3], OpError> {
        match self {
            Self::Hex(text) => parse_hex(text).map_err(OpError::BadColour),
            Self::Rgb(rgb) => Ok(*rgb),
        }
    }
}

/// The value of a metadata field in `set_metadata`: text, a number (a page, a snap-x value), a
/// list of numbers (snap-x) or `null` to unset the field. Parsed by the same rules as the GUI's
/// metadata panel ([`set_field`]); an enum field takes LiterArthur's values as text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MetaValue {
    Null,
    Text(String),
    Number(f64),
    List(Vec<f64>),
}

impl MetaValue {
    fn text(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Text(t) => t.clone(),
            Self::Number(n) => n.to_string(),
            Self::List(values) => format_snap_x(values),
        }
    }
}

/// One Project change an agent can ask for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    /// Set the Crop region (full-image pixels): `x`, `y` is its top-left corner.
    SetCrop {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    /// Remove the Crop region (the whole image is used again).
    ClearCrop,
    /// Set (or replace) one Calibration point: `slot` is `x1`, `x2`, `y1` or `y2`, `px`/`py` its
    /// pixel position and `value` the data value read from the axis label at that position.
    SetCalibrationPoint {
        slot: CalibrationSlot,
        px: f64,
        py: f64,
        value: f64,
    },
    /// Clear one Calibration point.
    ClearCalibrationPoint {
        slot: CalibrationSlot,
    },
    /// Replace the whole Calibration with four points. A scale or `rotation_correction` left out
    /// keeps its current setting.
    SetCalibration {
        x1: CalibrationPoint,
        x2: CalibrationPoint,
        y1: CalibrationPoint,
        y2: CalibrationPoint,
        x_scale: Option<AxisScale>,
        y_scale: Option<AxisScale>,
        rotation_correction: Option<bool>,
    },
    /// Change the scale (`linear` or `log10`) of one or both axes.
    SetAxisScales {
        x_scale: Option<AxisScale>,
        y_scale: Option<AxisScale>,
    },
    /// Turn Rotation correction (all four points map a rotated or skewed scan) on or off.
    SetRotationCorrection {
        on: bool,
    },
    /// Turn Shared origin (X1 and Y1 at one pixel, each with its own value) on or off. On moves
    /// Y1 to X1's pixel when both are set; off keeps every position.
    SetSharedOrigin {
        on: bool,
    },
    /// Add an empty Dataset; without `colour` it takes the next unused palette colour.
    AddDataset {
        name: String,
        colour: Option<ColourSpec>,
    },
    RenameDataset {
        dataset: DatasetRef,
        name: String,
    },
    RecolourDataset {
        dataset: DatasetRef,
        colour: ColourSpec,
    },
    /// Remove a Dataset with its Points.
    RemoveDataset {
        dataset: DatasetRef,
    },
    /// Append Points (pixel positions) to a Dataset, all or none.
    AddPoints {
        dataset: DatasetRef,
        points: Vec<Point>,
    },
    /// Move the Point at index `point` of a Dataset to a new pixel position.
    MovePoint {
        dataset: DatasetRef,
        point: usize,
        px: f64,
        py: f64,
    },
    /// Remove the Point at index `point` of a Dataset.
    RemovePoint {
        dataset: DatasetRef,
        point: usize,
    },
    /// Remove every Point of a Dataset (one undo step). Refused when it has none.
    ClearPoints {
        dataset: DatasetRef,
    },
    /// Set metadata fields (`paper`, `page`, `source`, `figure`, `record_type`, `x_condition`,
    /// `x_unit`, `y_unit`, `note`, `snap_x`), all or none; blank text or `null` unsets a field.
    SetMetadata {
        fields: BTreeMap<MetaField, MetaValue>,
    },
    /// Fill a Dataset with Points found from its colour in the image (needs
    /// [`apply_with_image`]): `kind` `line` follows a curve and samples it at the snap-x values
    /// when set, else at `n` points even in data x (default 20; log-even on a log x axis), and
    /// needs a complete Calibration; `markers` takes the centroid of each marker symbol. Colours
    /// are compared by `metric`: `delta_e` (CIELAB ΔE; the default) or `rgb` (Euclidean RGB
    /// distance), within `tolerance` in that metric's unit (default 10 for `delta_e`, 60 for
    /// `rgb`). A metric or tolerance left out is the Dataset's own (see `set_trace_settings`),
    /// else the default; a `metric` that differs from the Dataset's takes its own default
    /// tolerance. The search stays inside the Crop region and the detected frame, clear of the
    /// axis lines. A Dataset that already has Points is refused unless `replace` is true; the
    /// Points are then replaced in one undo step.
    AutoTrace {
        dataset: DatasetRef,
        kind: TraceKind,
        n: Option<usize>,
        metric: Option<ColourMetric>,
        tolerance: Option<f64>,
        #[serde(default)]
        replace: bool,
        /// How a `line` without snap-x values spreads its `n` Points: `along_curve` (the default;
        /// equal arc length in image pixels, the first and last Points the curve's ends) or
        /// `even_x` (equal steps in data x, in log x on a log axis). Snap-x values override both.
        #[serde(default)]
        sampling: LineSampling,
        /// Whether a `line` follows its hidden stretches (glossary: Hidden stretch): where its
        /// colour does not show, it may run along another Dataset's curve, matched by that
        /// Dataset's own colour, metric and tolerance, while keeping to its own colour wherever
        /// that shows. Absent means `true`; `false` traces the colour alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        follow_hidden: Option<bool>,
    },
    /// Store a Dataset's Auto-trace `metric` and `tolerance` (the Dataset keeps them with the
    /// Project). Changing the metric resets the tolerance to the new metric's default unless
    /// `tolerance` is given; with the metric unchanged, a `tolerance` left out is kept.
    SetTraceSettings {
        dataset: DatasetRef,
        metric: Option<ColourMetric>,
        tolerance: Option<f64>,
    },
    /// Add a Trace zone stamp to a Dataset (full-image pixels). `mode` is `include` (Auto-trace
    /// searches only included pixels, once any is included), `exclude` (never searched, even
    /// over an include) or `erase` (clears what earlier stamps did there). `shape` is
    /// `{"kind": "rect", "x", "y", "width", "height"}` (`x`, `y` the top-left corner),
    /// `{"kind": "circle", "cx", "cy", "radius"}` or
    /// `{"kind": "stroke", "points": [{"px", "py"}, ...], "radius"}` (a brush stroke along the
    /// polyline). Stamps apply in order, a later one replacing an earlier one where they overlap.
    AddZone {
        dataset: DatasetRef,
        mode: ZoneMode,
        shape: ZoneShape,
    },
    /// Remove all Trace zone stamps of a Dataset.
    ClearZones {
        dataset: DatasetRef,
    },
}

/// What an applied Operation did, for the agent to read.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OpOutcome {
    /// One sentence on the result, including what a Calibration still lacks.
    pub message: String,
    /// True if the Project changed, so one undo step was recorded; false for an Operation that
    /// asked for what already was (no step).
    pub changed: bool,
    /// The Dataset the Operation created or worked on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset: Option<usize>,
    /// Indices (in the Dataset) of the Points an `add_points` or `auto_trace` created.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_points: Vec<usize>,
}

/// Why an Operation was refused; the History is unchanged. The text is meant to be read by an
/// agent: it says what was wrong and what is available.
#[derive(Debug, Clone, PartialEq)]
pub enum OpError {
    Project(ProjectError),
    /// A Calibration rule failed; `slot` is the point concerned, if one.
    Calibration {
        slot: Option<CalibrationSlot>,
        error: CalibrationError,
    },
    NoSuchDataset {
        wanted: DatasetRef,
        available: Vec<String>,
    },
    NoSuchPoint {
        dataset: String,
        point: usize,
        count: usize,
    },
    /// `add_points` with an empty list.
    NoPoints,
    /// `clear_points` on a Dataset without Points.
    NothingToClear {
        dataset: String,
    },
    /// `set_metadata` with no fields.
    NoFields,
    /// `set_trace_settings` with neither metric nor tolerance.
    NoTraceSettings,
    BadColour(String),
    Metadata {
        field: MetaField,
        message: String,
    },
    /// `auto_trace` was applied without the source image.
    NoImage,
    /// `auto_trace` on a Dataset that has Points, without `replace`.
    DatasetNotEmpty {
        dataset: String,
        points: usize,
    },
    Trace(TraceError),
    /// A traced result arrived after the Project changed (see [`apply_traced_points`]).
    StaleTrace {
        dataset: String,
    },
}

impl fmt::Display for OpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(e) => e.fmt(f),
            Self::Calibration {
                slot: Some(slot),
                error,
            } => write!(f, "calibration point {slot}: {error}"),
            Self::Calibration { slot: None, error } => error.fmt(f),
            Self::NoSuchDataset { wanted, available } => {
                match wanted {
                    DatasetRef::Index(i) => write!(f, "no dataset with index {i}")?,
                    DatasetRef::Name(n) => write!(f, "no dataset named `{n}`")?,
                }
                if available.is_empty() {
                    f.write_str("; the project has no datasets yet (use add_dataset first)")
                } else {
                    let list: Vec<String> = available
                        .iter()
                        .enumerate()
                        .map(|(i, n)| format!("{i} `{n}`"))
                        .collect();
                    write!(f, "; the project has: {}", list.join(", "))
                }
            }
            Self::NoSuchPoint {
                dataset,
                point,
                count,
            } => match count {
                0 => write!(f, "dataset `{dataset}` has no points, so no point {point}"),
                n => write!(
                    f,
                    "dataset `{dataset}` has {n} points (indices 0 to {}), so no point {point}",
                    n - 1
                ),
            },
            Self::NoPoints => f.write_str("add_points needs at least one point"),
            Self::NothingToClear { dataset } => write!(f, "Dataset {dataset} has no Points"),
            Self::NoFields => f.write_str("set_metadata needs at least one field"),
            Self::NoTraceSettings => f.write_str(
                "set_trace_settings needs a metric (`delta_e` or `rgb`), a tolerance, or both",
            ),
            Self::BadColour(e) => f.write_str(e),
            Self::Metadata { field, message } => {
                write!(f, "metadata field `{}`: {message}", field_name(*field))
            }
            Self::NoImage => f.write_str(
                "auto_trace needs the source image, and none is loaded here; open the project together with its image",
            ),
            Self::DatasetNotEmpty { dataset, points } => write!(
                f,
                "dataset `{dataset}` already has {points} points; auto_trace would replace them, so pass \"replace\": true to do that (one undo step), or trace into a new dataset"
            ),
            Self::Trace(e) => e.fmt(f),
            Self::StaleTrace { dataset } => write!(
                f,
                "the Project changed while dataset `{dataset}` was being traced, so the traced Points were not applied; trace again"
            ),
        }
    }
}

impl std::error::Error for OpError {}

impl From<ProjectError> for OpError {
    fn from(e: ProjectError) -> Self {
        Self::Project(e)
    }
}

impl From<TraceError> for OpError {
    fn from(e: TraceError) -> Self {
        Self::Trace(e)
    }
}

/// The serialised name of a field (`record_type`), as an agent writes it.
fn field_name(field: MetaField) -> String {
    serde_json::to_value(field)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| format!("{field:?}"))
}

/// Apply one Operation to the Figure at index `figure` of the History's Project: one undo step if
/// it changed the Project, nothing if it asked for what already was, and on `Err` the History
/// (Project, undo and redo) is untouched. A `figure` that does not exist is refused.
///
/// An Operation that reads the image (`auto_trace`) is refused here; see [`apply_with_image`].
pub fn apply(history: &mut History, figure: usize, op: Operation) -> Result<OpOutcome, OpError> {
    apply_with_image(history, figure, op, None)
}

/// Like [`apply`], with the Figure's loaded source image for the Operations that read it
/// (`auto_trace`; the others ignore it). With `None`, `auto_trace` is refused with
/// [`OpError::NoImage`].
pub fn apply_with_image(
    history: &mut History,
    figure: usize,
    op: Operation,
    image: Option<&RgbaImage>,
) -> Result<OpOutcome, OpError> {
    let before = history.project().clone();
    let mut outcome = history.edit_figure(figure, |f| run(f, op, image))?;
    outcome.changed = *history.project() != before;
    if !outcome.changed {
        outcome.message = format!("no change (already so): {}", outcome.message);
    }
    Ok(outcome)
}

/// Put the Points an Auto-trace found elsewhere (a worker: see [`TraceJob`]) into the Dataset its
/// `identity` names, as `Operation::AutoTrace` would: one undo step, refused with the History
/// untouched when the Dataset has Points and `replace` is false, or when the Project is no longer
/// in the state the job was made from ([`OpError::StaleTrace`]). `message` is the job's sentence
/// ([`TraceJob::describe`]).
pub fn apply_traced_points(
    history: &mut History,
    identity: &TraceIdentity,
    points: Vec<Point>,
    message: &str,
    replace: bool,
) -> Result<OpOutcome, OpError> {
    let (figure, dataset) = (identity.figure, identity.dataset);
    let current = history.project();
    let Some(figure_now) = current.figures.get(figure) else {
        return Err(OpError::StaleTrace {
            dataset: identity.dataset_name.clone(),
        });
    };
    if dataset >= figure_now.datasets.len() {
        return Err(OpError::NoSuchDataset {
            wanted: DatasetRef::Index(dataset),
            available: figure_now.datasets.iter().map(|d| d.name.clone()).collect(),
        });
    }
    if TraceIdentity::of(current, figure, dataset) != *identity {
        return Err(OpError::StaleTrace {
            dataset: identity.dataset_name.clone(),
        });
    }
    let before = history.project().clone();
    let mut outcome = history.edit_figure(figure, |f| {
        let d = &f.datasets[dataset];
        let existing = d.points.len();
        if existing > 0 && !replace {
            return Err(OpError::DatasetNotEmpty {
                dataset: d.name.clone(),
                points: existing,
            });
        }
        let mut message = message.to_string();
        if existing > 0 {
            message.push_str(&format!("; replaced its {existing} earlier points"));
        }
        let mut outcome = on_dataset(dataset, message);
        outcome.new_points = (0..points.len()).collect();
        f.datasets[dataset].points = points;
        Ok(outcome)
    })?;
    outcome.changed = *history.project() != before;
    Ok(outcome)
}

// Project-level operations: the Figures of a Project and its Shared metadata. Each one is one undo
// step or is refused with the History untouched. The step records the Figure it changed (none for
// the Shared metadata), which `History::undo_step` and `History::redo_step` report.

/// Add a Figure at the end of the Project (one undo step); returns its index. It takes the
/// Shared metadata as its own copy (see [`Project::add_figure`]). The image copy is not made
/// here: `ProjectFile::new_figure_from_file` / `new_figure_from_image` copy the image into its
/// folder and return the `figure` to pass, so an undo never touches the disk.
pub fn add_figure(history: &mut History, figure: Figure) -> Result<usize, ProjectError> {
    let index = history.project().figures.len();
    history.edit_at(Some(index), |p| p.add_figure(figure))
}

/// Name the Figure at `index` (one undo step): its metadata `figure`, never its slug.
pub fn rename_figure(history: &mut History, index: usize, name: &str) -> Result<(), ProjectError> {
    history.edit_at(Some(index), |p| p.rename_figure(index, name))
}

/// Remove the Figure at `index` (one undo step) and return it; refused for the last one. Its
/// folder is deleted only by a Save, so an undo before then brings the Figure back whole.
pub fn remove_figure(history: &mut History, index: usize) -> Result<Figure, ProjectError> {
    history.edit_at(Some(index), |p| p.remove_figure(index))
}

/// Set a Shared metadata field from text (one undo step, no Figure; no step if the value is
/// the one it had). The Figures already made keep their own copy: see [`apply_shared_field`].
pub fn set_shared_field(
    history: &mut History,
    field: MetaField,
    text: &str,
) -> Result<(), ProjectError> {
    history.edit_at(None, |p| p.set_shared_field(field, text))
}

/// Copy the current Shared value of `field` into the Figures whose value is `old` (one undo
/// step, no Figure; no step if none matches). `old` is the text the Shared field showed before
/// its change ([`crate::project::SharedMetadata::field_text`]). Returns how many Figures changed.
pub fn apply_shared_field(
    history: &mut History,
    field: MetaField,
    old: &str,
) -> Result<usize, ProjectError> {
    history.edit_at(None, |p| p.apply_shared_field(field, old))
}

fn run(p: &mut Figure, op: Operation, image: Option<&RgbaImage>) -> Result<OpOutcome, OpError> {
    match op {
        Operation::SetCrop {
            x,
            y,
            width,
            height,
        } => {
            p.set_crop(Some(CropRegion::new(x, y, width, height)?))?;
            Ok(say(format!(
                "crop set to x {x}, y {y}, {width} wide, {height} high"
            )))
        }
        Operation::ClearCrop => {
            p.set_crop(None)?;
            Ok(say("crop cleared"))
        }
        Operation::SetCalibrationPoint {
            slot,
            px,
            py,
            value,
        } => {
            let before = p.calibration.clone();
            p.calibration
                .set_point(slot, CalibrationPoint { px, py, value })
                .map_err(|error| cal_error(Some(slot), error))?;
            // With Shared origin on, X1 and Y1 move together: say so when the other one moved.
            let partner = match slot {
                CalibrationSlot::X1 => Some(CalibrationSlot::Y1),
                CalibrationSlot::Y1 => Some(CalibrationSlot::X1),
                CalibrationSlot::X2 | CalibrationSlot::Y2 => None,
            };
            let moved = |q: &Calibration, s| q.point(s).map(|c| (c.px, c.py));
            let note = match partner {
                Some(other)
                    if p.calibration.shared_origin
                        && moved(&before, other).is_some()
                        && moved(&before, other) != moved(&p.calibration, other) =>
                {
                    format!("; shared origin: {other} moved to the same pixel")
                }
                _ => String::new(),
            };
            Ok(say(format!(
                "calibration point {slot} set to ({px}, {py}) = {value}; {}{note}",
                calibration_note(&p.calibration)
            )))
        }
        Operation::ClearCalibrationPoint { slot } => {
            p.calibration.clear_point(slot);
            Ok(say(format!(
                "calibration point {slot} cleared; {}",
                calibration_note(&p.calibration)
            )))
        }
        Operation::SetCalibration {
            x1,
            x2,
            y1,
            y2,
            x_scale,
            y_scale,
            rotation_correction,
        } => {
            let mut next = Calibration::new();
            // A Figure with Shared origin on keeps it: Y1 then takes X1's pixel.
            let shared_origin = p.calibration.shared_origin;
            next.x_scale = x_scale.unwrap_or(p.calibration.x_scale);
            next.y_scale = y_scale.unwrap_or(p.calibration.y_scale);
            next.rotation_correction =
                rotation_correction.unwrap_or(p.calibration.rotation_correction);
            for (slot, point) in [
                (CalibrationSlot::X1, x1),
                (CalibrationSlot::X2, x2),
                (CalibrationSlot::Y1, y1),
                (CalibrationSlot::Y2, y2),
            ] {
                next.set_point(slot, point)
                    .map_err(|error| cal_error(Some(slot), error))?;
            }
            let mut note = String::new();
            if shared_origin {
                next.set_shared_origin(true)
                    .map_err(|error| cal_error(Some(CalibrationSlot::Y1), error))?;
                if next.y1 != Some(y1) {
                    note = "; shared origin: y1 moved to x1's pixel".to_string();
                }
            }
            next.to_value(0.0, 0.0)
                .map_err(|error| cal_error(None, error))?;
            p.calibration = next;
            Ok(say(format!(
                "calibration replaced; {}{note}",
                calibration_note(&p.calibration)
            )))
        }
        Operation::SetAxisScales { x_scale, y_scale } => {
            let mut next = p.calibration.clone();
            if let Some(scale) = x_scale {
                next.set_x_scale(scale)
                    .map_err(|error| cal_error(None, error))?;
            }
            if let Some(scale) = y_scale {
                next.set_y_scale(scale)
                    .map_err(|error| cal_error(None, error))?;
            }
            p.calibration = next;
            Ok(say(format!(
                "axis scales are now x {:?}, y {:?}; {}",
                p.calibration.x_scale,
                p.calibration.y_scale,
                calibration_note(&p.calibration)
            )))
        }
        Operation::SetRotationCorrection { on } => {
            p.calibration
                .set_rotation_correction(on)
                .map_err(|error| cal_error(None, error))?;
            Ok(say(format!(
                "rotation correction {}",
                if on { "on" } else { "off" }
            )))
        }
        Operation::SetSharedOrigin { on } => {
            p.calibration
                .set_shared_origin(on)
                .map_err(|error| cal_error(None, error))?;
            Ok(say(format!(
                "shared origin {}",
                if on { "on" } else { "off" }
            )))
        }
        Operation::AddDataset { name, colour } => {
            let colour = colour.as_ref().map(ColourSpec::rgb).transpose()?;
            let index = p.add_dataset(&name)?;
            if let Some(colour) = colour {
                p.set_dataset_colour(index, colour)?;
            }
            Ok(on_dataset(
                index,
                format!("added dataset {index} `{}`", p.datasets[index].name),
            ))
        }
        Operation::RenameDataset { dataset, name } => {
            let index = resolve(p, &dataset)?;
            p.rename_dataset(index, &name)?;
            Ok(on_dataset(
                index,
                format!("dataset {index} is now named `{}`", p.datasets[index].name),
            ))
        }
        Operation::RecolourDataset { dataset, colour } => {
            let index = resolve(p, &dataset)?;
            let colour = colour.rgb()?;
            p.set_dataset_colour(index, colour)?;
            Ok(on_dataset(
                index,
                format!(
                    "dataset {index} `{}` is now {}",
                    p.datasets[index].name,
                    format_hex(colour)
                ),
            ))
        }
        Operation::RemoveDataset { dataset } => {
            let index = resolve(p, &dataset)?;
            let removed = p.remove_dataset(index)?;
            Ok(say(format!(
                "removed dataset {index} `{}` with {} points; later datasets moved down one index",
                removed.name,
                removed.points.len()
            )))
        }
        Operation::AddPoints { dataset, points } => {
            let index = resolve(p, &dataset)?;
            if points.is_empty() {
                return Err(OpError::NoPoints);
            }
            let mut new_points = Vec::with_capacity(points.len());
            for point in &points {
                new_points.push(p.add_point(index, point.px, point.py)?);
            }
            let mut outcome = on_dataset(
                index,
                format!(
                    "added {} points to dataset {index} `{}`, which now has {}",
                    points.len(),
                    p.datasets[index].name,
                    p.datasets[index].points.len()
                ),
            );
            outcome.new_points = new_points;
            Ok(outcome)
        }
        Operation::MovePoint {
            dataset,
            point,
            px,
            py,
        } => {
            let index = resolve(p, &dataset)?;
            check_point(p, index, point)?;
            p.move_point(index, point, px, py)?;
            Ok(on_dataset(
                index,
                format!(
                    "moved point {point} of dataset {index} `{}` to ({px}, {py})",
                    p.datasets[index].name
                ),
            ))
        }
        Operation::RemovePoint { dataset, point } => {
            let index = resolve(p, &dataset)?;
            check_point(p, index, point)?;
            p.remove_point(index, point)?;
            Ok(on_dataset(
                index,
                format!(
                    "removed point {point} of dataset {index} `{}`; later points moved down one index",
                    p.datasets[index].name
                ),
            ))
        }
        Operation::ClearPoints { dataset } => {
            let index = resolve(p, &dataset)?;
            let name = p.datasets[index].name.clone();
            if p.datasets[index].points.is_empty() {
                return Err(OpError::NothingToClear { dataset: name });
            }
            let removed = std::mem::take(&mut p.datasets[index].points).len();
            Ok(on_dataset(
                index,
                format!("dataset {index} `{name}`: removed its {removed} points"),
            ))
        }
        Operation::SetMetadata { fields } => {
            if fields.is_empty() {
                return Err(OpError::NoFields);
            }
            let mut next = p.metadata.clone();
            for (field, value) in &fields {
                set_field(&mut next, *field, &value.text()).map_err(|message| {
                    OpError::Metadata {
                        field: *field,
                        message,
                    }
                })?;
            }
            p.metadata = next;
            let names: Vec<String> = fields.keys().map(|f| field_name(*f)).collect();
            Ok(say(format!("metadata set: {}", names.join(", "))))
        }
        Operation::AutoTrace {
            dataset,
            kind,
            n,
            metric,
            tolerance,
            replace,
            sampling,
            follow_hidden,
        } => {
            let index = resolve(p, &dataset)?;
            let image = image.ok_or(OpError::NoImage)?;
            let existing = p.datasets[index].points.len();
            if existing > 0 && !replace {
                return Err(OpError::DatasetNotEmpty {
                    dataset: p.datasets[index].name.clone(),
                    points: existing,
                });
            }
            let job = TraceJob::new(
                p,
                index,
                kind,
                (n, sampling),
                (metric, tolerance),
                follow_hidden,
            );
            let traced = job.run(image)?;
            let mut message = job.describe(&traced);
            if existing > 0 {
                message.push_str(&format!("; replaced its {existing} earlier points"));
            }
            let mut outcome = on_dataset(index, message);
            outcome.new_points = (0..traced.points.len()).collect();
            p.datasets[index].points = traced.points;
            Ok(outcome)
        }
        Operation::SetTraceSettings {
            dataset,
            metric,
            tolerance,
        } => {
            let index = resolve(p, &dataset)?;
            if metric.is_none() && tolerance.is_none() {
                return Err(OpError::NoTraceSettings);
            }
            let (metric, tol) = p.datasets[index].trace_settings(metric, tolerance);
            if !tol.is_finite() || tol < 0.0 {
                return Err(TraceError::BadTolerance {
                    metric,
                    tolerance: tol,
                }
                .into());
            }
            p.set_trace_settings(index, Some(metric), Some(tol))?;
            Ok(on_dataset(
                index,
                format!(
                    "dataset {index} `{}` traces by {} with tolerance {tol}",
                    p.datasets[index].name,
                    metric.describe()
                ),
            ))
        }
        Operation::AddZone {
            dataset,
            mode,
            shape,
        } => {
            let index = resolve(p, &dataset)?;
            let what = describe_zone(&shape);
            let count = p.add_zone(index, ZoneStamp { mode, shape })?;
            Ok(on_dataset(
                index,
                format!(
                    "dataset {index} `{}`: added {} zone {what}; it now has {count} zone stamps",
                    p.datasets[index].name,
                    mode.name()
                ),
            ))
        }
        Operation::ClearZones { dataset } => {
            let index = resolve(p, &dataset)?;
            let removed = p.clear_zones(index)?;
            Ok(on_dataset(
                index,
                format!(
                    "dataset {index} `{}`: removed its {removed} zone stamps",
                    p.datasets[index].name
                ),
            ))
        }
    }
}

/// A shape in a few words, for a message.
fn describe_zone(shape: &ZoneShape) -> String {
    match shape {
        ZoneShape::Rect {
            x,
            y,
            width,
            height,
        } => format!("rectangle at ({x}, {y}), {width} wide, {height} high"),
        ZoneShape::Circle { cx, cy, radius } => {
            format!("circle at ({cx}, {cy}), radius {radius}")
        }
        ZoneShape::Stroke { points, radius } => {
            format!("stroke of {} points, radius {radius}", points.len())
        }
    }
}

fn say(message: impl Into<String>) -> OpOutcome {
    OpOutcome {
        message: message.into(),
        ..OpOutcome::default()
    }
}

fn on_dataset(index: usize, message: String) -> OpOutcome {
    OpOutcome {
        dataset: Some(index),
        ..say(message)
    }
}

fn cal_error(slot: Option<CalibrationSlot>, error: CalibrationError) -> OpError {
    OpError::Calibration { slot, error }
}

/// The index of the referenced Dataset, or an error naming the Datasets there are.
pub(crate) fn resolve(p: &Figure, wanted: &DatasetRef) -> Result<usize, OpError> {
    let found = match wanted {
        DatasetRef::Index(i) => (*i < p.datasets.len()).then_some(*i),
        DatasetRef::Name(n) => p.datasets.iter().position(|d| d.name == n.trim()),
    };
    found.ok_or_else(|| OpError::NoSuchDataset {
        wanted: wanted.clone(),
        available: p.datasets.iter().map(|d| d.name.clone()).collect(),
    })
}

fn check_point(p: &Figure, dataset: usize, point: usize) -> Result<(), OpError> {
    let d = &p.datasets[dataset];
    if point < d.points.len() {
        Ok(())
    } else {
        Err(OpError::NoSuchPoint {
            dataset: d.name.clone(),
            point,
            count: d.points.len(),
        })
    }
}

/// What a Calibration lacks, in a sentence part: `calibration complete`, or what is missing.
fn calibration_note(cal: &Calibration) -> String {
    let state = CalibrationState::of(cal);
    if state.complete {
        "calibration complete".to_string()
    } else if let Some(problem) = &state.problem {
        format!("calibration not usable: {problem}")
    } else {
        let missing: Vec<String> = state.missing.iter().map(ToString::to_string).collect();
        format!(
            "calibration incomplete, still missing {}",
            missing.join(", ")
        )
    }
}

/// A serialisable summary of one Figure of a Project, for an agent to read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectState {
    pub name: String,
    /// Index of the Figure this state describes (from 0), and its slug: pass either as `figure`.
    #[serde(default)]
    pub figure: usize,
    #[serde(default)]
    pub figure_slug: String,
    /// How many Figures the Project has (`list_figures` names them).
    #[serde(default)]
    pub figure_count: usize,
    /// Pixel size of the image (0 for a Figure not yet created on disk).
    pub image_width: u32,
    pub image_height: u32,
    pub crop: Option<CropRegion>,
    pub calibration: CalibrationState,
    pub datasets: Vec<DatasetState>,
    pub metadata: Metadata,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// The Calibration, with whether it can convert pixels yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibrationState {
    /// True when all four points are set and usable; Points have data values only then.
    pub complete: bool,
    /// The slots (`x1`, `x2`, `y1`, `y2`) still unset.
    pub missing: Vec<CalibrationSlot>,
    /// Why four set points are not usable (same pixel, same value, log of a value <= 0...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    pub x_scale: AxisScale,
    pub y_scale: AxisScale,
    pub rotation_correction: bool,
    /// X1 and Y1 share one pixel position (each keeps its value).
    #[serde(default)]
    pub shared_origin: bool,
    pub x1: Option<CalibrationPoint>,
    pub x2: Option<CalibrationPoint>,
    pub y1: Option<CalibrationPoint>,
    pub y2: Option<CalibrationPoint>,
}

impl CalibrationState {
    pub fn of(cal: &Calibration) -> Self {
        let missing: Vec<CalibrationSlot> = [
            CalibrationSlot::X1,
            CalibrationSlot::X2,
            CalibrationSlot::Y1,
            CalibrationSlot::Y2,
        ]
        .into_iter()
        .filter(|slot| cal.point(*slot).is_none())
        .collect();
        let problem = if missing.is_empty() {
            cal.to_value(0.0, 0.0).err().map(|e| e.to_string())
        } else {
            None
        };
        Self {
            complete: cal.is_complete(),
            missing,
            problem,
            x_scale: cal.x_scale,
            y_scale: cal.y_scale,
            rotation_correction: cal.rotation_correction,
            shared_origin: cal.shared_origin,
            x1: cal.x1,
            x2: cal.x2,
            y1: cal.y1,
            y2: cal.y2,
        }
    }
}

/// One Dataset with its Points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasetState {
    pub index: usize,
    pub name: String,
    /// Display colour, `#rrggbb`.
    pub colour: String,
    pub points: Vec<PointState>,
    /// How many Trace zone stamps the Dataset has (none: Auto-trace searches the whole Crop
    /// region).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub zone_stamps: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One Point: its pixel position and, when the Calibration is complete, its data value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointState {
    pub index: usize,
    pub px: f64,
    pub py: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

impl ProjectState {
    /// The state of the Figure at index `figure` of `project` (named after the Project); `Err` if
    /// there is no such Figure.
    pub fn new(
        project: &Project,
        figure: usize,
        can_undo: bool,
        can_redo: bool,
    ) -> Result<Self, ProjectError> {
        let index = figure;
        let figure = project.figure(index)?;
        let calibration = CalibrationState::of(&figure.calibration);
        let datasets = figure
            .datasets
            .iter()
            .enumerate()
            .map(|(index, d)| DatasetState {
                index,
                name: d.name.clone(),
                colour: format_hex(figure.colour_of(index)),
                points: d
                    .points
                    .iter()
                    .enumerate()
                    .map(|(i, point)| {
                        let value = figure.calibration.to_value(point.px, point.py).ok();
                        PointState {
                            index: i,
                            px: point.px,
                            py: point.py,
                            x: value.map(|v| v.0),
                            y: value.map(|v| v.1),
                        }
                    })
                    .collect(),
                zone_stamps: d.zones.len(),
            })
            .collect();
        Ok(Self {
            name: project.name.clone(),
            figure: index,
            figure_slug: figure.slug.clone(),
            figure_count: project.figures.len(),
            image_width: figure.image_width,
            image_height: figure.image_height,
            crop: figure.crop,
            calibration,
            datasets,
            metadata: figure.metadata.clone(),
            can_undo,
            can_redo,
        })
    }

    /// The state of the Figure at index `figure` of the History's current Project, with its undo
    /// and redo availability.
    pub fn of(history: &History, figure: usize) -> Result<Self, ProjectError> {
        Self::new(
            history.project(),
            figure,
            history.can_undo(),
            history.can_redo(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::StepReport;
    use serde_json::json;

    fn history() -> History {
        let mut p = Project::new("fig");
        p.figures[0].image_width = 400;
        p.figures[0].image_height = 500;
        History::new(p)
    }

    fn op(value: serde_json::Value) -> Operation {
        serde_json::from_value(value).unwrap()
    }

    fn run_json(h: &mut History, value: serde_json::Value) -> OpOutcome {
        apply(h, 0, op(value)).unwrap()
    }

    /// Undo steps available.
    fn depth(h: &History) -> usize {
        let mut copy = h.clone();
        let mut n = 0;
        while copy.undo() {
            n += 1;
        }
        n
    }

    /// Apply, check it changed the Project in exactly one undo step, and that undo and redo go
    /// back and forth over it. Returns the outcome.
    fn one_step(h: &mut History, operation: Operation) -> OpOutcome {
        let before = h.project().clone();
        let steps = depth(h);
        let outcome = apply(h, 0, operation).unwrap();
        assert!(outcome.changed, "{outcome:?}");
        assert!(!outcome.message.is_empty());
        assert_ne!(*h.project(), before);
        assert_eq!(depth(h), steps + 1, "exactly one undo step");
        let after = h.project().clone();
        assert!(h.undo());
        assert_eq!(*h.project(), before);
        assert_eq!(depth(h), steps);
        assert!(h.redo());
        assert_eq!(*h.project(), after);
        outcome
    }

    /// The Operation is refused with a readable error and the whole History is as before.
    fn refused(h: &mut History, operation: Operation) -> OpError {
        let before = h.clone();
        let err = apply(h, 0, operation).unwrap_err();
        assert_eq!(*h, before, "a refused Operation changes nothing: {err}");
        assert!(!err.to_string().is_empty());
        err
    }

    fn calibrated() -> History {
        let mut h = history();
        run_json(
            &mut h,
            json!({"op": "set_calibration",
                "x1": {"px": 100, "py": 400, "value": 0},
                "x2": {"px": 300, "py": 400, "value": 10},
                "y1": {"px": 100, "py": 400, "value": 0},
                "y2": {"px": 100, "py": 200, "value": 100}}),
        );
        h
    }

    fn with_dataset() -> History {
        let mut h = calibrated();
        run_json(&mut h, json!({"op": "add_dataset", "name": "OH"}));
        h
    }

    fn with_points() -> History {
        let mut h = with_dataset();
        run_json(
            &mut h,
            json!({"op": "add_points", "dataset": 0,
                "points": [{"px": 100, "py": 400}, {"px": 200, "py": 300}, {"px": 300, "py": 200}]}),
        );
        h
    }

    #[test]
    fn set_and_clear_crop() {
        let mut h = history();
        let o = one_step(
            &mut h,
            op(json!({"op": "set_crop", "x": 10, "y": 20, "width": 300, "height": 200})),
        );
        assert!(o.message.contains("crop set"));
        assert_eq!(
            h.project().figures[0].crop,
            Some(CropRegion::new(10.0, 20.0, 300.0, 200.0).unwrap())
        );
        one_step(&mut h, op(json!({"op": "clear_crop"})));
        assert_eq!(h.project().figures[0].crop, None);
    }

    #[test]
    fn invalid_crops_are_refused() {
        let mut h = history();
        for (w, ht) in [(0.0, 10.0), (10.0, -1.0)] {
            let err = refused(
                &mut h,
                Operation::SetCrop {
                    x: 0.0,
                    y: 0.0,
                    width: w,
                    height: ht,
                },
            );
            assert_eq!(err, OpError::Project(ProjectError::InvalidCrop));
        }
        refused(
            &mut h,
            Operation::SetCrop {
                x: f64::NAN,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
        );
    }

    #[test]
    fn set_and_clear_one_calibration_point() {
        let mut h = history();
        let o = one_step(
            &mut h,
            op(
                json!({"op": "set_calibration_point", "slot": "x1", "px": 100, "py": 400, "value": 0}),
            ),
        );
        assert!(o.message.contains("incomplete"), "{}", o.message);
        assert!(o.message.contains("x2, y1, y2"), "{}", o.message);
        assert_eq!(
            h.project().figures[0].calibration.x1,
            Some(CalibrationPoint {
                px: 100.0,
                py: 400.0,
                value: 0.0
            })
        );
        // Replacing the point is one step too.
        one_step(
            &mut h,
            op(
                json!({"op": "set_calibration_point", "slot": "x1", "px": 110, "py": 400, "value": 1}),
            ),
        );
        let o = one_step(
            &mut h,
            op(json!({"op": "clear_calibration_point", "slot": "x1"})),
        );
        assert!(o.message.contains("cleared"));
        assert_eq!(h.project().figures[0].calibration.x1, None);
    }

    #[test]
    fn calibration_point_rules_refuse_with_the_slot() {
        let mut h = history();
        run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x1", "px": 100, "py": 400, "value": 0}),
        );
        let err = refused(
            &mut h,
            op(
                json!({"op": "set_calibration_point", "slot": "x2", "px": 100, "py": 10, "value": 5}),
            ),
        );
        assert_eq!(
            err,
            OpError::Calibration {
                slot: Some(CalibrationSlot::X2),
                error: CalibrationError::SamePixel
            }
        );
        assert!(err.to_string().starts_with("calibration point x2: "));
        refused(
            &mut h,
            op(
                json!({"op": "set_calibration_point", "slot": "x2", "px": 200, "py": 10, "value": 0}),
            ),
        );
        run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x1", "px": 100, "py": 400, "value": 1}),
        );
        h.edit_figure(0, |p| {
            p.calibration
                .set_x_scale(AxisScale::Log10)
                .map_err(ProjectError::from)
        })
        .unwrap();
        let err = refused(
            &mut h,
            op(
                json!({"op": "set_calibration_point", "slot": "x2", "px": 200, "py": 10, "value": -4}),
            ),
        );
        assert!(err.to_string().contains("greater than 0"), "{err}");
    }

    #[test]
    fn clearing_an_unset_point_is_not_an_undo_step() {
        let mut h = history();
        let o = run_json(
            &mut h,
            json!({"op": "clear_calibration_point", "slot": "y2"}),
        );
        assert!(!o.changed);
        assert!(o.message.starts_with("no change"), "{}", o.message);
        assert!(!h.can_undo());
    }

    #[test]
    fn set_calibration_replaces_all_four_points_and_scales() {
        let mut h = history();
        let o = one_step(
            &mut h,
            op(json!({"op": "set_calibration",
                "x1": {"px": 100, "py": 400, "value": 1},
                "x2": {"px": 300, "py": 400, "value": 100},
                "y1": {"px": 100, "py": 400, "value": 0},
                "y2": {"px": 100, "py": 200, "value": 50},
                "x_scale": "log10"})),
        );
        assert!(o.message.contains("calibration complete"), "{}", o.message);
        let c = &h.project().figures[0].calibration;
        assert!(c.is_complete());
        assert_eq!(
            (c.x_scale, c.y_scale),
            (AxisScale::Log10, AxisScale::Linear)
        );
        let (x, y) = c.to_value(200.0, 300.0).unwrap();
        assert!((x - 10.0).abs() < 1e-9 && (y - 25.0).abs() < 1e-9);

        // A second call replaces; a scale left out keeps its setting.
        one_step(
            &mut h,
            op(json!({"op": "set_calibration",
                "x1": {"px": 100, "py": 400, "value": 1},
                "x2": {"px": 300, "py": 400, "value": 1000},
                "y1": {"px": 100, "py": 400, "value": 0},
                "y2": {"px": 100, "py": 200, "value": 50}})),
        );
        assert_eq!(h.project().figures[0].calibration.x_scale, AxisScale::Log10);
        assert_eq!(h.project().figures[0].calibration.x2.unwrap().value, 1000.0);
    }

    #[test]
    fn set_calibration_with_rotation_correction() {
        let mut h = history();
        one_step(
            &mut h,
            op(json!({"op": "set_calibration", "rotation_correction": true,
                "x1": {"px": 100, "py": 400, "value": 0},
                "x2": {"px": 300, "py": 380, "value": 10},
                "y1": {"px": 100, "py": 400, "value": 0},
                "y2": {"px": 120, "py": 200, "value": 100}})),
        );
        assert!(h.project().figures[0].calibration.rotation_correction);
        // Parallel axes are refused under rotation correction.
        let err = refused(
            &mut h,
            op(json!({"op": "set_calibration",
                "x1": {"px": 100, "py": 400, "value": 0},
                "x2": {"px": 300, "py": 400, "value": 10},
                "y1": {"px": 100, "py": 300, "value": 0},
                "y2": {"px": 300, "py": 300, "value": 100}})),
        );
        assert!(matches!(
            err,
            OpError::Calibration {
                error: CalibrationError::ParallelAxes,
                ..
            }
        ));
    }

    #[test]
    fn a_bad_calibration_is_refused_whole_and_keeps_the_old_one() {
        let mut h = calibrated();
        let old = h.project().figures[0].calibration.clone();
        // y1 and y2 share a value: refused at y2, nothing replaced.
        let err = refused(
            &mut h,
            op(json!({"op": "set_calibration",
                "x1": {"px": 10, "py": 400, "value": 0},
                "x2": {"px": 30, "py": 400, "value": 10},
                "y1": {"px": 10, "py": 400, "value": 5},
                "y2": {"px": 10, "py": 200, "value": 5}})),
        );
        assert_eq!(
            err,
            OpError::Calibration {
                slot: Some(CalibrationSlot::Y2),
                error: CalibrationError::SameValue
            }
        );
        assert_eq!(h.project().figures[0].calibration, old);
        // Log scale with a zero value.
        let err = refused(
            &mut h,
            op(json!({"op": "set_calibration", "y_scale": "log10",
                "x1": {"px": 10, "py": 400, "value": 0},
                "x2": {"px": 30, "py": 400, "value": 10},
                "y1": {"px": 10, "py": 400, "value": 0},
                "y2": {"px": 10, "py": 200, "value": 5}})),
        );
        assert!(err.to_string().contains("y1"), "{err}");
    }

    #[test]
    fn axis_scales_and_rotation_correction() {
        let mut h = history();
        run_json(
            &mut h,
            json!({"op": "set_calibration",
                "x1": {"px": 100, "py": 400, "value": 1},
                "x2": {"px": 300, "py": 400, "value": 100},
                "y1": {"px": 100, "py": 400, "value": 0},
                "y2": {"px": 100, "py": 200, "value": 50}}),
        );
        one_step(
            &mut h,
            op(json!({"op": "set_axis_scales", "x_scale": "log10"})),
        );
        assert_eq!(h.project().figures[0].calibration.x_scale, AxisScale::Log10);
        // y1 is 0: a log y axis is refused.
        let err = refused(
            &mut h,
            op(json!({"op": "set_axis_scales", "y_scale": "log10"})),
        );
        assert!(err.to_string().contains("greater than 0"), "{err}");
        // A refused second half leaves the first half undone too.
        let err = refused(
            &mut h,
            op(json!({"op": "set_axis_scales", "x_scale": "linear", "y_scale": "log10"})),
        );
        assert!(matches!(err, OpError::Calibration { .. }));
        assert_eq!(h.project().figures[0].calibration.x_scale, AxisScale::Log10);

        one_step(
            &mut h,
            op(json!({"op": "set_rotation_correction", "on": true})),
        );
        assert!(h.project().figures[0].calibration.rotation_correction);
        let o = run_json(&mut h, json!({"op": "set_rotation_correction", "on": true}));
        assert!(!o.changed);
        one_step(
            &mut h,
            op(json!({"op": "set_rotation_correction", "on": false})),
        );
    }

    #[test]
    fn shared_origin_toggle_is_one_undo_step() {
        let mut h = history();
        for (slot, px, py, value) in [
            ("x1", 100, 400, 0),
            ("x2", 300, 400, 10),
            ("y1", 90, 380, 5),
            ("y2", 90, 200, 100),
        ] {
            run_json(
                &mut h,
                json!({"op": "set_calibration_point", "slot": slot, "px": px, "py": py, "value": value}),
            );
        }
        let before = h.project().figures[0].calibration.clone();
        assert!(!before.shared_origin);

        let on = one_step(&mut h, op(json!({"op": "set_shared_origin", "on": true})));
        assert!(on.message.contains("shared origin on"), "{}", on.message);
        let c = h.project().figures[0].calibration.clone();
        assert!(c.shared_origin);
        let (x1, y1) = (c.x1.unwrap(), c.y1.unwrap());
        assert_eq!((y1.px, y1.py), (x1.px, x1.py), "Y1 moved to X1's pixel");
        assert_eq!((y1.value, x1.value), (5.0, 0.0), "the values stay apart");
        assert_eq!(c.x2, before.x2);
        assert_eq!(c.y2, before.y2);
        assert!(CalibrationState::of(&c).shared_origin);

        // Asking again changes nothing, and adds no step.
        assert!(!run_json(&mut h, json!({"op": "set_shared_origin", "on": true})).changed);

        // One undo undoes the whole change: the flag and the move.
        assert!(h.undo());
        assert_eq!(h.project().figures[0].calibration, before);

        // Off keeps the positions, also in one step.
        h.redo();
        one_step(&mut h, op(json!({"op": "set_shared_origin", "on": false})));
        let off = h.project().figures[0].calibration.clone();
        assert!(!off.shared_origin);
        assert_eq!((off.x1, off.y1), (c.x1, c.y1));
    }

    #[test]
    fn set_calibration_point_says_when_the_shared_partner_moved() {
        let mut h = calibrated(); // X1 and Y1 at (100, 400)
        // Without Shared origin: no note, Y1 stays.
        let o = run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x1", "px": 110, "py": 410, "value": 0}),
        );
        assert!(!o.message.contains("shared origin"), "{}", o.message);
        assert_eq!(h.project().figures[0].calibration.y1.unwrap().px, 100.0);
        run_json(&mut h, json!({"op": "set_shared_origin", "on": true}));
        // X1 moved: Y1 followed.
        let o = run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x1", "px": 120, "py": 420, "value": 0}),
        );
        assert!(
            o.message
                .contains("shared origin: y1 moved to the same pixel"),
            "{}",
            o.message
        );
        // Y1 moved: X1 followed.
        let o = run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "y1", "px": 130, "py": 430, "value": 0}),
        );
        assert!(
            o.message
                .contains("shared origin: x1 moved to the same pixel"),
            "{}",
            o.message
        );
        // X2 has no partner; X1 set to where Y1 already is moves nothing.
        let o = run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x2", "px": 310, "py": 400, "value": 10}),
        );
        assert!(!o.message.contains("shared origin"), "{}", o.message);
        let o = run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x1", "px": 130, "py": 430, "value": 1}),
        );
        assert!(!o.message.contains("shared origin"), "{}", o.message);
    }

    #[test]
    fn shared_origin_is_refused_when_it_would_break_the_calibration() {
        let mut h = history();
        for (slot, px, py, value) in [
            ("x1", 100, 200, 0),
            ("x2", 300, 400, 10),
            ("y1", 90, 380, 5),
            ("y2", 90, 200, 100),
        ] {
            run_json(
                &mut h,
                json!({"op": "set_calibration_point", "slot": slot, "px": px, "py": py, "value": value}),
            );
        }
        // Y1 would land on Y2's pixel row.
        let err = refused(&mut h, op(json!({"op": "set_shared_origin", "on": true})));
        assert!(err.to_string().contains("different pixel"), "{err}");
    }

    #[test]
    fn set_calibration_keeps_shared_origin_and_aligns_y1() {
        let mut h = calibrated();
        run_json(&mut h, json!({"op": "set_shared_origin", "on": true}));
        let o = run_json(
            &mut h,
            json!({"op": "set_calibration",
                "x1": {"px": 50, "py": 300, "value": 1},
                "x2": {"px": 250, "py": 300, "value": 11},
                "y1": {"px": 40, "py": 290, "value": 2},
                "y2": {"px": 50, "py": 100, "value": 99}}),
        );
        assert!(
            o.message.contains("shared origin: y1 moved to x1's pixel"),
            "{}",
            o.message
        );
        // Points that already share the pixel need no note.
        let o = run_json(
            &mut h,
            json!({"op": "set_calibration",
                "x1": {"px": 50, "py": 300, "value": 1},
                "x2": {"px": 250, "py": 300, "value": 11},
                "y1": {"px": 50, "py": 300, "value": 2},
                "y2": {"px": 50, "py": 100, "value": 99}}),
        );
        assert!(!o.message.contains("shared origin"), "{}", o.message);
        let c = &h.project().figures[0].calibration;
        assert!(c.shared_origin);
        assert_eq!(
            c.y1,
            Some(CalibrationPoint {
                px: 50.0,
                py: 300.0,
                value: 2.0
            })
        );
    }

    #[test]
    fn rotation_correction_is_refused_when_it_would_break_the_calibration() {
        let mut h = history();
        // X points at one pixel along x with rotation correction off cannot exist; build parallel
        // axes under rotation correction by hand instead: with it on, same 2D pixel is refused.
        run_json(&mut h, json!({"op": "set_rotation_correction", "on": true}));
        run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x1", "px": 100, "py": 400, "value": 0}),
        );
        run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x2", "px": 100, "py": 300, "value": 1}),
        );
        // Off: x1 and x2 share px, so the X axis could not be read.
        let err = refused(
            &mut h,
            op(json!({"op": "set_rotation_correction", "on": false})),
        );
        assert!(err.to_string().contains("different pixel"), "{err}");
    }

    #[test]
    fn dataset_add_rename_recolour_remove() {
        let mut h = history();
        let o = one_step(&mut h, op(json!({"op": "add_dataset", "name": " OH "})));
        assert_eq!(o.dataset, Some(0));
        assert_eq!(h.project().figures[0].datasets[0].name, "OH");
        let o = one_step(
            &mut h,
            op(json!({"op": "add_dataset", "name": "H2O2", "colour": "#102030"})),
        );
        assert_eq!(o.dataset, Some(1));
        assert_eq!(
            h.project().figures[0].datasets[1].colour,
            Some([0x10, 0x20, 0x30])
        );
        one_step(
            &mut h,
            op(json!({"op": "add_dataset", "name": "e-", "colour": [1, 2, 3]})),
        );
        assert_eq!(h.project().figures[0].datasets[2].colour, Some([1, 2, 3]));

        // By index or by name.
        one_step(
            &mut h,
            op(json!({"op": "rename_dataset", "dataset": 0, "name": "OH radical"})),
        );
        assert_eq!(h.project().figures[0].datasets[0].name, "OH radical");
        one_step(
            &mut h,
            op(json!({"op": "rename_dataset", "dataset": "H2O2", "name": "peroxide"})),
        );
        assert_eq!(h.project().figures[0].datasets[1].name, "peroxide");
        one_step(
            &mut h,
            op(json!({"op": "recolour_dataset", "dataset": "peroxide", "colour": "ff0000"})),
        );
        assert_eq!(h.project().figures[0].datasets[1].colour, Some([255, 0, 0]));
        let o = one_step(
            &mut h,
            op(json!({"op": "remove_dataset", "dataset": "OH radical"})),
        );
        assert!(o.message.contains("removed dataset 0"), "{}", o.message);
        assert_eq!(h.project().figures[0].datasets.len(), 2);
        assert_eq!(h.project().figures[0].datasets[0].name, "peroxide");
    }

    #[test]
    fn removing_a_dataset_takes_its_points_and_undo_restores_them() {
        let mut h = with_points();
        let before = h.project().clone();
        one_step(&mut h, op(json!({"op": "remove_dataset", "dataset": "OH"})));
        assert!(h.project().figures[0].datasets.is_empty());
        assert!(h.undo());
        assert_eq!(*h.project(), before);
    }

    #[test]
    fn dataset_refusals_are_readable() {
        let mut h = history();
        let err = refused(&mut h, op(json!({"op": "remove_dataset", "dataset": 0})));
        assert!(err.to_string().contains("no datasets yet"), "{err}");
        run_json(&mut h, json!({"op": "add_dataset", "name": "OH"}));
        run_json(&mut h, json!({"op": "add_dataset", "name": "H2O2"}));
        let err = refused(
            &mut h,
            op(json!({"op": "remove_dataset", "dataset": "OH2"})),
        );
        assert_eq!(
            err.to_string(),
            "no dataset named `OH2`; the project has: 0 `OH`, 1 `H2O2`"
        );
        let err = refused(
            &mut h,
            op(json!({"op": "rename_dataset", "dataset": 7, "name": "x"})),
        );
        assert!(
            err.to_string().starts_with("no dataset with index 7"),
            "{err}"
        );
        let err = refused(&mut h, op(json!({"op": "add_dataset", "name": "OH"})));
        assert_eq!(
            err,
            OpError::Project(ProjectError::DuplicateName("OH".into()))
        );
        refused(&mut h, op(json!({"op": "add_dataset", "name": "  "})));
        refused(
            &mut h,
            op(json!({"op": "rename_dataset", "dataset": 0, "name": "H2O2"})),
        );
        let err = refused(
            &mut h,
            op(json!({"op": "add_dataset", "name": "new", "colour": "red"})),
        );
        assert!(matches!(err, OpError::BadColour(_)));
        assert_eq!(
            h.project().figures[0].datasets.len(),
            2,
            "no half-added dataset"
        );
        refused(
            &mut h,
            op(json!({"op": "recolour_dataset", "dataset": 0, "colour": "#12"})),
        );
    }

    #[test]
    fn add_points_is_one_step_and_reports_indices() {
        let mut h = with_dataset();
        let o = one_step(
            &mut h,
            op(json!({"op": "add_points", "dataset": "OH",
                "points": [{"px": 100, "py": 400}, {"px": 200, "py": 300}]})),
        );
        assert_eq!(o.dataset, Some(0));
        assert_eq!(o.new_points, [0, 1]);
        let o = one_step(
            &mut h,
            op(json!({"op": "add_points", "dataset": 0, "points": [{"px": 300, "py": 200}]})),
        );
        assert_eq!(o.new_points, [2]);
        assert_eq!(h.project().figures[0].datasets[0].points.len(), 3);
        // The undo of the second call removes only its Point.
        assert!(h.undo());
        assert_eq!(h.project().figures[0].datasets[0].points.len(), 2);
    }

    #[test]
    fn add_points_refusals() {
        let mut h = with_dataset();
        let err = refused(
            &mut h,
            op(json!({"op": "add_points", "dataset": 0, "points": []})),
        );
        assert_eq!(err, OpError::NoPoints);
        refused(
            &mut h,
            op(json!({"op": "add_points", "dataset": 3, "points": [{"px": 1, "py": 2}]})),
        );
        // A bad point in the middle leaves no earlier one behind.
        refused(
            &mut h,
            Operation::AddPoints {
                dataset: 0.into(),
                points: vec![
                    Point { px: 1.0, py: 2.0 },
                    Point {
                        px: f64::NAN,
                        py: 2.0,
                    },
                ],
            },
        );
        assert!(h.project().figures[0].datasets[0].points.is_empty());
    }

    #[test]
    fn move_and_remove_point() {
        let mut h = with_points();
        one_step(
            &mut h,
            op(json!({"op": "move_point", "dataset": "OH", "point": 1, "px": 210.5, "py": 290.25})),
        );
        assert_eq!(
            h.project().figures[0].datasets[0].points[1],
            Point {
                px: 210.5,
                py: 290.25
            }
        );
        let o = one_step(
            &mut h,
            op(json!({"op": "remove_point", "dataset": 0, "point": 0})),
        );
        assert!(
            o.message.contains("later points moved down"),
            "{}",
            o.message
        );
        assert_eq!(h.project().figures[0].datasets[0].points.len(), 2);
        assert_eq!(h.project().figures[0].datasets[0].points[0].px, 210.5);
    }

    #[test]
    fn point_refusals_are_readable() {
        let mut h = with_points();
        let err = refused(
            &mut h,
            op(json!({"op": "move_point", "dataset": 0, "point": 3, "px": 1, "py": 1})),
        );
        assert_eq!(
            err.to_string(),
            "dataset `OH` has 3 points (indices 0 to 2), so no point 3"
        );
        refused(
            &mut h,
            op(json!({"op": "remove_point", "dataset": "OH", "point": 99})),
        );
        refused(
            &mut h,
            op(json!({"op": "remove_point", "dataset": "nope", "point": 0})),
        );
        refused(
            &mut h,
            Operation::MovePoint {
                dataset: 0.into(),
                point: 0,
                px: f64::INFINITY,
                py: 0.0,
            },
        );
        run_json(&mut h, json!({"op": "add_dataset", "name": "empty"}));
        let err = refused(
            &mut h,
            op(json!({"op": "remove_point", "dataset": "empty", "point": 0})),
        );
        assert!(err.to_string().contains("has no points"), "{err}");
    }

    #[test]
    fn set_metadata_is_one_step_with_the_gui_parsing_rules() {
        let mut h = history();
        let o = one_step(
            &mut h,
            op(json!({"op": "set_metadata", "fields": {
                "paper": " Doe_2020 ", "page": 7, "source": "si", "figure": "Fig. 1",
                "record_type": "gvalue", "x_condition": "dose_rate", "x_unit": "Gy/s",
                "y_unit": "molecules/100 eV", "note": "+-5 %", "snap_x": [1, 10, 100]}})),
        );
        assert!(o.message.contains("snap_x"), "{}", o.message);
        let m = &h.project().figures[0].metadata;
        assert_eq!(m.paper.as_deref(), Some("Doe_2020"));
        assert_eq!(m.page, Some(7));
        assert_eq!(m.source, Some(crate::Source::Si));
        assert_eq!(m.record_type, Some(crate::RecordType::Gvalue));
        assert_eq!(m.x_condition, Some(crate::XCondition::DoseRate));
        assert_eq!(m.snap_x, [1.0, 10.0, 100.0]);
        // Text works for numbers too; null and blank unset.
        one_step(
            &mut h,
            op(
                json!({"op": "set_metadata", "fields": {"page": "8", "snap_x": "2, 4", "paper": null, "source": ""}}),
            ),
        );
        let m = &h.project().figures[0].metadata;
        assert_eq!((m.page, m.paper.clone(), m.source), (Some(8), None, None));
        assert_eq!(m.snap_x, [2.0, 4.0]);
    }

    #[test]
    fn set_metadata_refusals_are_all_or_none() {
        let mut h = history();
        run_json(
            &mut h,
            json!({"op": "set_metadata", "fields": {"paper": "keep"}}),
        );
        let err = refused(
            &mut h,
            op(json!({"op": "set_metadata", "fields": {"paper": "changed", "page": 3.5}})),
        );
        assert!(
            matches!(
                &err,
                OpError::Metadata {
                    field: MetaField::Page,
                    ..
                }
            ),
            "{err:?}"
        );
        assert!(
            err.to_string().starts_with("metadata field `page`: "),
            "{err}"
        );
        assert_eq!(
            h.project().figures[0].metadata.paper.as_deref(),
            Some("keep")
        );
        let err = refused(
            &mut h,
            op(json!({"op": "set_metadata", "fields": {"source": "supplementary"}})),
        );
        assert!(err.to_string().contains("main, si"), "{err}");
        let err = refused(
            &mut h,
            op(json!({"op": "set_metadata", "fields": {"snap_x": "1, x"}})),
        );
        assert!(err.to_string().contains("`x`"), "{err}");
        assert_eq!(
            refused(&mut h, op(json!({"op": "set_metadata", "fields": {}}))),
            OpError::NoFields
        );
    }

    #[test]
    fn setting_what_already_is_makes_no_undo_step() {
        let mut h = history();
        run_json(
            &mut h,
            json!({"op": "set_metadata", "fields": {"paper": "P"}}),
        );
        let steps = depth(&h);
        let o = run_json(
            &mut h,
            json!({"op": "set_metadata", "fields": {"paper": "P"}}),
        );
        assert!(!o.changed);
        assert_eq!(depth(&h), steps);
        let o = run_json(&mut h, json!({"op": "clear_crop"}));
        assert!(!o.changed);
    }

    #[test]
    fn an_operation_clears_the_redo_stack_and_undo_walks_back_in_order() {
        let mut h = history();
        run_json(&mut h, json!({"op": "add_dataset", "name": "A"}));
        run_json(&mut h, json!({"op": "add_dataset", "name": "B"}));
        assert!(h.undo());
        assert!(h.can_redo());
        run_json(&mut h, json!({"op": "add_dataset", "name": "C"}));
        assert!(!h.can_redo());
        let names: Vec<_> = h.project().figures[0]
            .datasets
            .iter()
            .map(|d| d.name.clone())
            .collect();
        assert_eq!(names, ["A", "C"]);
        assert!(h.undo() && h.undo());
        assert!(!h.undo());
        assert!(h.project().figures[0].datasets.is_empty());
    }

    #[test]
    fn json_shapes_are_stable() {
        let cases = [
            json!({"op": "set_crop", "x": 1.0, "y": 2.0, "width": 3.0, "height": 4.0}),
            json!({"op": "clear_crop"}),
            json!({"op": "set_calibration_point", "slot": "y2", "px": 1.0, "py": 2.0, "value": 3.0}),
            json!({"op": "clear_calibration_point", "slot": "x1"}),
            json!({"op": "set_calibration",
                "x1": {"px": 1.0, "py": 2.0, "value": 3.0}, "x2": {"px": 4.0, "py": 5.0, "value": 6.0},
                "y1": {"px": 7.0, "py": 8.0, "value": 9.0}, "y2": {"px": 1.5, "py": 2.5, "value": 3.5},
                "x_scale": "log10", "y_scale": null, "rotation_correction": true}),
            json!({"op": "set_axis_scales", "x_scale": "linear", "y_scale": null}),
            json!({"op": "set_rotation_correction", "on": false}),
            json!({"op": "set_shared_origin", "on": true}),
            json!({"op": "add_dataset", "name": "OH", "colour": "#e6194b"}),
            json!({"op": "add_dataset", "name": "OH", "colour": [1, 2, 3]}),
            json!({"op": "add_dataset", "name": "OH", "colour": null}),
            json!({"op": "rename_dataset", "dataset": 2, "name": "x"}),
            json!({"op": "recolour_dataset", "dataset": "OH", "colour": [9, 8, 7]}),
            json!({"op": "remove_dataset", "dataset": "OH"}),
            json!({"op": "add_points", "dataset": 0, "points": [{"px": 1.0, "py": 2.0}]}),
            json!({"op": "move_point", "dataset": 0, "point": 1, "px": 1.0, "py": 2.0}),
            json!({"op": "remove_point", "dataset": "OH", "point": 4}),
            json!({"op": "set_metadata", "fields": {"page": 3.0, "paper": "P", "snap_x": [1.0, 2.0], "note": null, "source": "main"}}),
            json!({"op": "auto_trace", "dataset": "OH", "kind": "markers", "n": null, "metric": null, "tolerance": null, "replace": false, "sampling": "along_curve"}),
            json!({"op": "auto_trace", "dataset": 1, "kind": "line", "n": 40, "metric": "rgb", "tolerance": 55.5, "replace": true, "sampling": "even_x"}),
            json!({"op": "auto_trace", "dataset": 1, "kind": "line", "n": null, "metric": "delta_e", "tolerance": null, "replace": false, "sampling": "along_curve"}),
            json!({"op": "set_trace_settings", "dataset": "OH", "metric": "delta_e", "tolerance": 12.0}),
            json!({"op": "set_trace_settings", "dataset": 0, "metric": null, "tolerance": 30.0}),
            json!({"op": "add_zone", "dataset": "OH", "mode": "include",
                   "shape": {"kind": "rect", "x": 10.0, "y": 20.0, "width": 30.0, "height": 40.0}}),
            json!({"op": "add_zone", "dataset": 1, "mode": "exclude",
                   "shape": {"kind": "circle", "cx": 5.5, "cy": 6.0, "radius": 7.0}}),
            json!({"op": "add_zone", "dataset": 0, "mode": "erase",
                   "shape": {"kind": "stroke", "radius": 4.0,
                             "points": [{"px": 1.0, "py": 2.0}, {"px": 3.0, "py": 4.0}]}}),
            json!({"op": "clear_zones", "dataset": "OH"}),
        ];
        for case in cases {
            let parsed: Operation =
                serde_json::from_value(case.clone()).unwrap_or_else(|e| panic!("{case}: {e}"));
            assert_eq!(serde_json::to_value(&parsed).unwrap(), case, "{case}");
        }
    }

    #[test]
    fn auto_trace_sampling_is_optional_and_defaults_to_along_curve() {
        let parse = |text: &str| serde_json::from_str::<Operation>(text).unwrap();
        let Operation::AutoTrace { sampling, .. } =
            parse(r#"{"op":"auto_trace","dataset":0,"kind":"line"}"#)
        else {
            panic!("not an auto_trace");
        };
        assert_eq!(sampling, LineSampling::EvenAlongCurve);
        let Operation::AutoTrace { sampling, .. } =
            parse(r#"{"op":"auto_trace","dataset":0,"kind":"line","sampling":"even_x"}"#)
        else {
            panic!("not an auto_trace");
        };
        assert_eq!(sampling, LineSampling::EvenInX);
        assert!(
            serde_json::from_str::<Operation>(
                r#"{"op":"auto_trace","dataset":0,"kind":"line","sampling":"x"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn json_with_a_mistake_is_refused_readably() {
        let bad = |text: &str| {
            serde_json::from_str::<Operation>(text)
                .unwrap_err()
                .to_string()
        };
        let e = bad(r#"{"op":"fly"}"#);
        assert!(
            e.contains("unknown variant `fly`") && e.contains("add_points"),
            "{e}"
        );
        let e = bad(r##"{"op":"add_dataset","name":"A","colur":"#ff0000"}"##);
        assert!(e.contains("unknown field `colur`"), "{e}");
        let e = bad(r#"{"op":"set_calibration_point","slot":"z9","px":1,"py":2,"value":3}"#);
        assert!(
            e.contains("unknown variant `z9`") && e.contains("x1"),
            "{e}"
        );
        let e = bad(r#"{"op":"set_metadata","fields":{"pager":3}}"#);
        assert!(e.contains("unknown variant `pager`"), "{e}");
        let e = bad(r#"{"op":"add_points","dataset":0}"#);
        assert!(e.contains("missing field `points`"), "{e}");
        assert!(serde_json::from_str::<Operation>(r#"{"name":"A"}"#).is_err());
        let e = bad(r#"{"op":"auto_trace","dataset":0,"kind":"curve"}"#);
        assert!(
            e.contains("unknown variant `curve`") && e.contains("markers"),
            "{e}"
        );
        let e = bad(r#"{"op":"auto_trace","dataset":0}"#);
        assert!(e.contains("missing field `kind`"), "{e}");
        let e = bad(r#"{"op":"add_zone","dataset":0,"mode":"paint","shape":{"kind":"rect"}}"#);
        assert!(
            e.contains("unknown variant `paint`") && e.contains("include"),
            "{e}"
        );
        let e = bad(r#"{"op":"add_zone","dataset":0,"mode":"include","shape":{"kind":"star"}}"#);
        assert!(
            e.contains("unknown variant `star`") && e.contains("stroke"),
            "{e}"
        );
        let e = bad(r#"{"op":"add_zone","dataset":0,"mode":"include"}"#);
        assert!(e.contains("missing field `shape`"), "{e}");
    }

    /// 400 x 500 white image with a red line (3 px thick) along the calibrated diagonal of
    /// `calibrated()`: x = 0 to 10 over px 100 to 300 and y = 0 to 100 over py 400 to 200, the
    /// line y = 5 x - 10 drawn from x = 1 to 9.
    fn red_line_image() -> RgbaImage {
        let mut img = RgbaImage::from_pixel(400, 500, image::Rgba([255, 255, 255, 255]));
        for px in 120..=280 {
            let py = 400 - (px - 100);
            for dy in -1..=1 {
                img.put_pixel(px as u32, (py + dy) as u32, image::Rgba([230, 25, 75, 255]));
            }
        }
        img
    }

    fn with_snap_x(h: &mut History, values: &[f64]) {
        run_json(
            h,
            json!({"op": "set_metadata", "fields": {"snap_x": values}}),
        );
    }

    fn auto_trace_op(dataset: usize, kind: TraceKind, replace: bool) -> Operation {
        Operation::AutoTrace {
            dataset: DatasetRef::Index(dataset),
            kind,
            n: None,
            metric: None,
            tolerance: None,
            replace,
            sampling: LineSampling::default(),
            follow_hidden: None,
        }
    }

    #[test]
    fn auto_trace_fills_an_empty_dataset_in_one_undo_step() {
        let img = red_line_image();
        let mut h = with_dataset();
        with_snap_x(&mut h, &[2.0, 5.0, 8.0]);
        let steps = depth(&h);
        let before = h.project().clone();
        let o = apply_with_image(
            &mut h,
            0,
            auto_trace_op(0, TraceKind::Line, false),
            Some(&img),
        )
        .unwrap();
        assert!(o.changed && o.dataset == Some(0), "{o:?}");
        assert_eq!(o.new_points, vec![0, 1, 2]);
        assert!(o.message.contains("snap-x"), "{}", o.message);
        assert_eq!(depth(&h), steps + 1, "exactly one undo step");
        // x = 2, 5, 8 is px 140, 200, 260. The line is drawn on pixel indices, so in pixel-centre
        // coordinates it is py = 401 - (px - 100).
        let points = &h.project().figures[0].datasets[0].points;
        for (pt, x) in points.iter().zip([2.0, 5.0, 8.0]) {
            assert!((pt.px - (100.0 + 20.0 * x)).abs() < 0.1, "{pt:?}");
            assert!((pt.py - (401.0 - 20.0 * x)).abs() < 0.6, "{pt:?}");
        }
        let after = h.project().clone();
        assert!(h.undo());
        assert_eq!(*h.project(), before);
        assert!(h.redo());
        assert_eq!(*h.project(), after);
    }

    #[test]
    fn auto_trace_follows_hidden_stretches_along_other_datasets_unless_told_not_to() {
        // The red line, its left end (px 120 to 160) hidden under a blue Dataset's stroke.
        let mut img = red_line_image();
        for px in 116..=160 {
            let py = 400 - (px - 100);
            for dy in -3..=3 {
                img.put_pixel(px as u32, (py + dy) as u32, image::Rgba([0, 114, 255, 255]));
            }
        }
        let mut h = with_dataset();
        run_json(
            &mut h,
            json!({"op": "add_dataset", "name": "Sim", "colour": "#0072ff"}),
        );
        // x = 1.5 is px 130, under the blue stroke; x = 5 is px 200, red.
        with_snap_x(&mut h, &[1.5, 5.0]);
        let o = apply_with_image(
            &mut h,
            0,
            auto_trace_op(0, TraceKind::Line, false),
            Some(&img),
        )
        .unwrap();
        assert_eq!(o.new_points.len(), 2, "{}", o.message);
        assert!(o.message.contains("hidden under Sim"), "{}", o.message);
        let first = h.project().figures[0].datasets[0].points[0];
        assert!(
            (first.px - 130.0).abs() < 0.1 && (first.py - 371.0).abs() < 1.0,
            "{first:?}"
        );

        let alone = op(json!({"op": "auto_trace", "dataset": 0, "kind": "line",
            "replace": true, "follow_hidden": false}));
        let o = apply_with_image(&mut h, 0, alone, Some(&img)).unwrap();
        assert_eq!(o.new_points.len(), 1, "{}", o.message);
        assert!(o.message.contains("skipped snap-x 1.5"), "{}", o.message);
        assert!(!o.message.contains("hidden under"), "{}", o.message);
    }

    #[test]
    fn auto_trace_markers_through_an_operation() {
        let mut img = RgbaImage::from_pixel(400, 500, image::Rgba([255, 255, 255, 255]));
        for (cx, cy) in [(150, 350), (200, 300), (250, 250)] {
            for dy in -3i32..=3 {
                for dx in -3i32..=3 {
                    img.put_pixel(
                        (cx + dx) as u32,
                        (cy + dy) as u32,
                        image::Rgba([230, 25, 75, 255]),
                    );
                }
            }
        }
        let mut h = with_dataset();
        let o = apply_with_image(
            &mut h,
            0,
            auto_trace_op(0, TraceKind::Markers, false),
            Some(&img),
        )
        .unwrap();
        assert_eq!(o.new_points.len(), 3);
        let points = &h.project().figures[0].datasets[0].points;
        assert_eq!(
            (points[0].px, points[0].py, points[2].px, points[2].py),
            (150.5, 350.5, 250.5, 250.5)
        );
    }

    #[test]
    fn set_trace_settings_is_one_step_and_a_metric_switch_resets_the_tolerance() {
        let mut h = with_dataset();
        let settings = |h: &History| {
            let d = &h.project().figures[0].datasets[0];
            (d.effective_metric(), d.effective_tolerance())
        };
        assert_eq!(settings(&h), (ColourMetric::DeltaE, 10.0));

        let o = one_step(
            &mut h,
            op(json!({"op": "set_trace_settings", "dataset": "OH", "tolerance": 14})),
        );
        assert!(
            o.message.contains("delta_e") && o.message.contains("14"),
            "{o:?}"
        );
        assert_eq!(settings(&h), (ColourMetric::DeltaE, 14.0));

        one_step(
            &mut h,
            op(json!({"op": "set_trace_settings", "dataset": 0, "metric": "rgb"})),
        );
        assert_eq!(settings(&h), (ColourMetric::Rgb, 60.0));
        run_json(
            &mut h,
            json!({"op": "set_trace_settings", "dataset": 0, "metric": "rgb", "tolerance": 75}),
        );
        // The same metric again, without a tolerance, keeps it.
        let o = apply(
            &mut h,
            0,
            op(json!({"op": "set_trace_settings", "dataset": 0, "metric": "rgb"})),
        )
        .unwrap();
        assert!(!o.changed, "{o:?}");
        assert_eq!(settings(&h), (ColourMetric::Rgb, 75.0));
        one_step(
            &mut h,
            op(json!({"op": "set_trace_settings", "dataset": 0, "metric": "delta_e"})),
        );
        assert_eq!(settings(&h), (ColourMetric::DeltaE, 10.0));

        // Refusals: nothing to set, a bad tolerance (named in its metric), no such dataset.
        let e = refused(
            &mut h,
            op(json!({"op": "set_trace_settings", "dataset": 0})),
        );
        assert_eq!(e, OpError::NoTraceSettings);
        let e = refused(
            &mut h,
            op(json!({"op": "set_trace_settings", "dataset": 0, "metric": "rgb", "tolerance": -1})),
        );
        assert!(
            matches!(
                e,
                OpError::Trace(TraceError::BadTolerance {
                    metric: ColourMetric::Rgb,
                    ..
                })
            ),
            "{e}"
        );
        assert!(e.to_string().contains("default tolerance 60"), "{e}");
        let e = refused(
            &mut h,
            op(json!({"op": "set_trace_settings", "dataset": 9, "tolerance": 3})),
        );
        assert!(matches!(e, OpError::NoSuchDataset { .. }));
        let e = serde_json::from_str::<Operation>(
            r#"{"op":"set_trace_settings","dataset":0,"metric":"lab"}"#,
        )
        .unwrap_err()
        .to_string();
        assert!(
            e.contains("unknown variant `lab`") && e.contains("delta_e"),
            "{e}"
        );
    }

    #[test]
    fn auto_trace_reads_the_metric_and_tolerance_from_the_operation_else_the_dataset() {
        // Markers of a lighter cyan: delta E 8.6 from the dataset colour, RGB distance 92.
        let mut img = RgbaImage::from_pixel(400, 500, image::Rgba([255, 255, 255, 255]));
        for (cx, cy) in [(150, 350), (200, 300), (250, 250)] {
            for dy in -3i32..=3 {
                for dx in -3i32..=3 {
                    img.put_pixel(
                        (cx + dx) as u32,
                        (cy + dy) as u32,
                        image::Rgba([90, 215, 215, 255]),
                    );
                }
            }
        }
        let mut h = with_dataset();
        run_json(
            &mut h,
            json!({"op": "recolour_dataset", "dataset": 0, "colour": [0, 200, 200]}),
        );
        let trace = |h: &mut History, fields: serde_json::Value| {
            let mut value =
                json!({"op": "auto_trace", "dataset": 0, "kind": "markers", "replace": true});
            value
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            apply_with_image(h, 0, op(value), Some(&img))
        };

        // No settings anywhere: delta E 10 finds them.
        let o = trace(&mut h, json!({})).unwrap();
        assert_eq!(o.new_points.len(), 3);
        assert!(
            o.message.contains("delta_e") && o.message.contains("tolerance 10"),
            "{}",
            o.message
        );
        // An explicit RGB metric brings its own default (60), which misses.
        let e = trace(&mut h, json!({"metric": "rgb"})).unwrap_err();
        assert!(
            e.to_string().contains("RGB distance") && e.to_string().contains("tolerance 60"),
            "{e}"
        );
        // A tolerance alone is read in the effective metric (delta E here).
        assert!(trace(&mut h, json!({"tolerance": 5})).is_err());
        assert!(trace(&mut h, json!({"tolerance": 9})).is_ok());
        // Stored on the dataset: RGB 60 misses, RGB 100 hits, and an explicit delta_e overrides.
        run_json(
            &mut h,
            json!({"op": "set_trace_settings", "dataset": 0, "metric": "rgb"}),
        );
        assert!(trace(&mut h, json!({})).is_err());
        assert!(trace(&mut h, json!({"metric": "delta_e"})).is_ok());
        run_json(
            &mut h,
            json!({"op": "set_trace_settings", "dataset": 0, "tolerance": 100}),
        );
        let o = trace(&mut h, json!({})).unwrap();
        assert!(
            o.message.contains("rgb") && o.message.contains("tolerance 100"),
            "{}",
            o.message
        );
        // An explicit tolerance wins over the stored one.
        assert!(trace(&mut h, json!({"tolerance": 80})).is_err());
    }

    fn add_zone_json(
        dataset: serde_json::Value,
        mode: &str,
        shape: serde_json::Value,
    ) -> Operation {
        op(json!({"op": "add_zone", "dataset": dataset, "mode": mode, "shape": shape}))
    }

    #[test]
    fn zone_stamps_are_added_in_order_and_cleared_each_in_one_undo_step() {
        let mut h = with_dataset();
        let o = one_step(
            &mut h,
            add_zone_json(
                json!("OH"),
                "include",
                json!({"kind": "rect", "x": 100, "y": 200, "width": 50, "height": 80}),
            ),
        );
        assert_eq!(o.dataset, Some(0));
        assert!(
            o.message.contains("include") && o.message.contains("1 zone stamps"),
            "{o:?}"
        );
        run_json(
            &mut h,
            json!({"op": "add_zone", "dataset": 0, "mode": "exclude",
                   "shape": {"kind": "circle", "cx": 120, "cy": 250, "radius": 9}}),
        );
        one_step(
            &mut h,
            add_zone_json(
                json!(0),
                "erase",
                json!({"kind": "stroke", "points": [{"px": 1, "py": 2}], "radius": 3}),
            ),
        );
        let zones = &h.project().figures[0].datasets[0].zones;
        assert_eq!(
            zones.iter().map(|z| z.mode).collect::<Vec<_>>(),
            [ZoneMode::Include, ZoneMode::Exclude, ZoneMode::Erase]
        );
        assert_eq!(ProjectState::of(&h, 0).unwrap().datasets[0].zone_stamps, 3);

        let o = one_step(&mut h, op(json!({"op": "clear_zones", "dataset": "OH"})));
        assert!(o.message.contains("3 zone stamps"), "{o:?}");
        assert!(h.project().figures[0].datasets[0].zones.is_empty());
        // Nothing left to clear: no change, no undo step.
        let steps = depth(&h);
        let o = apply(&mut h, 0, op(json!({"op": "clear_zones", "dataset": 0}))).unwrap();
        assert!(!o.changed && o.message.starts_with("no change"), "{o:?}");
        assert_eq!(depth(&h), steps);
        // The state of a dataset without zones does not mention them.
        let state = serde_json::to_value(ProjectState::of(&h, 0).unwrap()).unwrap();
        assert!(state["datasets"][0].get("zone_stamps").is_none(), "{state}");
    }

    #[test]
    fn clear_points_is_one_undo_step_and_refused_when_empty() {
        let mut h = with_points();
        let before = h.project().figures[0].datasets[0].points.clone();
        assert_eq!(before.len(), 3);
        let o = one_step(&mut h, op(json!({"op": "clear_points", "dataset": "OH"})));
        assert!(o.message.contains("3 points"), "{o:?}");
        assert!(h.project().figures[0].datasets[0].points.is_empty());
        assert!(h.undo());
        assert_eq!(h.project().figures[0].datasets[0].points, before);
        // Nothing to clear: refused with a message, no undo step.
        let mut h = with_dataset();
        let e = refused(&mut h, op(json!({"op": "clear_points", "dataset": "OH"})));
        assert_eq!(e.to_string(), "Dataset OH has no Points");
        let e = refused(&mut h, op(json!({"op": "clear_points", "dataset": "nope"})));
        assert!(matches!(e, OpError::NoSuchDataset { .. }), "{e}");
    }

    #[test]
    fn bad_zones_and_datasets_are_refused_and_change_nothing() {
        let mut h = with_dataset();
        for shape in [
            json!({"kind": "rect", "x": 1, "y": 1, "width": 0, "height": 5}),
            json!({"kind": "circle", "cx": 1, "cy": 1, "radius": -2}),
            json!({"kind": "stroke", "points": [], "radius": 2}),
            json!({"kind": "stroke", "points": [{"px": 1, "py": 1}], "radius": 0}),
        ] {
            let e = refused(&mut h, add_zone_json(json!(0), "include", shape));
            assert!(
                matches!(e, OpError::Project(ProjectError::BadZone(_))),
                "{e}"
            );
        }
        let e = refused(
            &mut h,
            add_zone_json(
                json!(7),
                "include",
                json!({"kind": "circle", "cx": 1, "cy": 1, "radius": 2}),
            ),
        );
        assert!(matches!(e, OpError::NoSuchDataset { .. }), "{e}");
        let e = refused(&mut h, op(json!({"op": "clear_zones", "dataset": "nope"})));
        assert!(matches!(e, OpError::NoSuchDataset { .. }), "{e}");
    }

    #[test]
    fn auto_trace_searches_only_the_datasets_own_zones() {
        let img = red_line_image();
        let mut h = with_dataset();
        run_json(&mut h, json!({"op": "add_dataset", "name": "other"}));
        for d in 0..2 {
            run_json(
                &mut h,
                json!({"op": "recolour_dataset", "dataset": d, "colour": [230, 25, 75]}),
            );
        }
        // The line runs over px 120..280. Include px 100..200 for OH only.
        run_json(
            &mut h,
            json!({"op": "add_zone", "dataset": "OH", "mode": "include",
                   "shape": {"kind": "rect", "x": 100, "y": 0, "width": 100, "height": 500}}),
        );
        let trace = |h: &mut History, dataset: usize| {
            let mut o = auto_trace_op(dataset, TraceKind::Line, true);
            if let Operation::AutoTrace { n, .. } = &mut o {
                *n = Some(8);
            }
            apply_with_image(h, 0, o, Some(&img)).unwrap()
        };
        let o = trace(&mut h, 0);
        assert!(o.message.contains("1 trace zone stamps"), "{}", o.message);
        let xs = |h: &History, d: usize| -> Vec<f64> {
            h.project().figures[0].datasets[d]
                .points
                .iter()
                .map(|p| p.px)
                .collect()
        };
        assert_eq!(xs(&h, 0).len(), 8);
        assert!(
            xs(&h, 0).iter().all(|x| (119.0..=201.0).contains(x)),
            "{:?}",
            xs(&h, 0)
        );
        // The other dataset has no zones: the whole line.
        let o = trace(&mut h, 1);
        assert!(!o.message.contains("zone"), "{}", o.message);
        let far = xs(&h, 1).iter().cloned().fold(f64::MIN, f64::max);
        assert!(far > 270.0, "{far}");
        // An exclude over the first half cuts it the other way.
        run_json(&mut h, json!({"op": "clear_zones", "dataset": 0}));
        run_json(
            &mut h,
            json!({"op": "add_zone", "dataset": 0, "mode": "exclude",
                   "shape": {"kind": "rect", "x": 0, "y": 0, "width": 200, "height": 500}}),
        );
        trace(&mut h, 0);
        assert!(xs(&h, 0).iter().all(|x| *x >= 199.0), "{:?}", xs(&h, 0));
    }

    #[test]
    fn auto_trace_replaces_a_non_empty_dataset_only_when_asked() {
        let img = red_line_image();
        let mut h = with_points();
        with_snap_x(&mut h, &[4.0, 6.0]);
        let before = h.clone();
        let e = apply_with_image(
            &mut h,
            0,
            auto_trace_op(0, TraceKind::Line, false),
            Some(&img),
        )
        .unwrap_err();
        assert_eq!(
            e,
            OpError::DatasetNotEmpty {
                dataset: "OH".into(),
                points: 3
            }
        );
        assert!(e.to_string().contains("\"replace\": true"), "{e}");
        assert_eq!(h, before, "a refused Operation changes nothing");

        let steps = depth(&h);
        let o = apply_with_image(
            &mut h,
            0,
            auto_trace_op(0, TraceKind::Line, true),
            Some(&img),
        )
        .unwrap();
        assert_eq!(h.project().figures[0].datasets[0].points.len(), 2);
        assert!(
            o.message.contains("replaced its 3 earlier points"),
            "{}",
            o.message
        );
        assert_eq!(depth(&h), steps + 1);
        assert!(h.undo());
        assert_eq!(
            h.project().figures[0].datasets[0].points.len(),
            3,
            "undo brings the 3 back"
        );
    }

    #[test]
    fn auto_trace_without_an_image_is_refused() {
        let mut h = with_dataset();
        let e = refused(&mut h, auto_trace_op(0, TraceKind::Line, false));
        assert_eq!(e, OpError::NoImage);
        assert!(e.to_string().contains("source image"), "{e}");
    }

    #[test]
    fn auto_trace_refusals_leave_the_history_alone() {
        let img = red_line_image();
        let mut h = with_dataset();
        // Nothing of the dataset's colour: recolour it to green.
        run_json(
            &mut h,
            json!({"op": "recolour_dataset", "dataset": 0, "colour": "#00c800"}),
        );
        let before = h.clone();
        let e = apply_with_image(
            &mut h,
            0,
            auto_trace_op(0, TraceKind::Markers, false),
            Some(&img),
        )
        .unwrap_err();
        assert!(
            matches!(e, OpError::Trace(TraceError::NothingMatched { .. })),
            "{e}"
        );
        assert!(e.to_string().contains("#00c800"), "{e}");
        assert_eq!(h, before);

        // No such dataset, bad tolerance, incomplete calibration for a line.
        let e = apply_with_image(
            &mut h,
            0,
            auto_trace_op(3, TraceKind::Line, false),
            Some(&img),
        )
        .unwrap_err();
        assert!(matches!(e, OpError::NoSuchDataset { .. }));
        let bad = Operation::AutoTrace {
            dataset: 0.into(),
            kind: TraceKind::Line,
            n: None,
            metric: None,
            tolerance: Some(-3.0),
            sampling: LineSampling::default(),
            follow_hidden: None,
            replace: false,
        };
        let e = apply_with_image(&mut h, 0, bad, Some(&img)).unwrap_err();
        assert!(matches!(e, OpError::Trace(TraceError::BadTolerance { .. })));
        let mut uncalibrated = history();
        run_json(
            &mut uncalibrated,
            json!({"op": "add_dataset", "name": "OH"}),
        );
        let e = apply_with_image(
            &mut uncalibrated,
            0,
            auto_trace_op(0, TraceKind::Line, false),
            Some(&img),
        )
        .unwrap_err();
        assert!(
            matches!(e, OpError::Trace(TraceError::Calibration(_))),
            "{e}"
        );
        assert_eq!(h, before);
    }

    #[test]
    fn the_other_operations_ignore_the_image() {
        let img = red_line_image();
        let mut h = history();
        let o = apply_with_image(
            &mut h,
            0,
            op(json!({"op": "add_dataset", "name": "A"})),
            Some(&img),
        )
        .unwrap();
        assert!(o.changed);
    }

    #[test]
    fn outcome_json_omits_empty_parts() {
        let mut h = with_dataset();
        let o = run_json(
            &mut h,
            json!({"op": "add_points", "dataset": 0, "points": [{"px": 1, "py": 2}]}),
        );
        let v = serde_json::to_value(&o).unwrap();
        assert_eq!(v["changed"], true);
        assert_eq!(v["dataset"], 0);
        assert_eq!(v["new_points"], json!([0]));
        let o = run_json(&mut h, json!({"op": "clear_crop"}));
        let v = serde_json::to_value(&o).unwrap();
        assert!(v.get("dataset").is_none() && v.get("new_points").is_none());
        let back: OpOutcome = serde_json::from_value(v).unwrap();
        assert_eq!(back, o);
    }

    #[test]
    fn project_state_of_a_calibrated_project() {
        let mut h = with_points();
        run_json(
            &mut h,
            json!({"op": "add_dataset", "name": "empty", "colour": "#000000"}),
        );
        run_json(
            &mut h,
            json!({"op": "set_crop", "x": 50, "y": 100, "width": 300, "height": 350}),
        );
        run_json(
            &mut h,
            json!({"op": "set_metadata", "fields": {"paper": "Doe", "page": 2}}),
        );
        let s = ProjectState::of(&h, 0).unwrap();
        assert_eq!(
            (s.name.as_str(), s.image_width, s.image_height),
            ("fig", 400, 500)
        );
        assert_eq!(
            s.crop,
            Some(CropRegion::new(50.0, 100.0, 300.0, 350.0).unwrap())
        );
        assert!(s.calibration.complete && s.calibration.missing.is_empty());
        assert_eq!(s.calibration.problem, None);
        assert_eq!(s.calibration.x2.unwrap().value, 10.0);
        assert_eq!(s.metadata.paper.as_deref(), Some("Doe"));
        assert!(s.can_undo && !s.can_redo);
        assert_eq!(s.datasets.len(), 2);
        assert_eq!(
            (s.datasets[0].index, s.datasets[0].name.as_str()),
            (0, "OH")
        );
        assert_eq!(s.datasets[1].colour, "#000000");
        assert!(s.datasets[1].points.is_empty());
        let p = &s.datasets[0].points[1];
        assert_eq!((p.index, p.px, p.py), (1, 200.0, 300.0));
        assert!((p.x.unwrap() - 5.0).abs() < 1e-9 && (p.y.unwrap() - 50.0).abs() < 1e-9);
        assert!(s.datasets[0].colour.starts_with('#') && s.datasets[0].colour.len() == 7);

        h.undo();
        assert!(ProjectState::of(&h, 0).unwrap().can_redo);
        // Round trip through JSON.
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<ProjectState>(&json).unwrap(), s);
    }

    #[test]
    fn project_state_without_a_usable_calibration_has_no_values() {
        let mut h = history();
        run_json(&mut h, json!({"op": "add_dataset", "name": "OH"}));
        run_json(
            &mut h,
            json!({"op": "add_points", "dataset": 0, "points": [{"px": 5, "py": 6}]}),
        );
        run_json(
            &mut h,
            json!({"op": "set_calibration_point", "slot": "x1", "px": 100, "py": 400, "value": 0}),
        );
        let s = ProjectState::of(&h, 0).unwrap();
        assert!(!s.calibration.complete);
        assert_eq!(
            s.calibration.missing,
            [
                CalibrationSlot::X2,
                CalibrationSlot::Y1,
                CalibrationSlot::Y2
            ]
        );
        assert_eq!(s.calibration.problem, None);
        assert_eq!(
            (s.datasets[0].points[0].x, s.datasets[0].points[0].y),
            (None, None)
        );
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["calibration"]["missing"], json!(["x2", "y1", "y2"]));
        assert!(v["calibration"].get("problem").is_none());
        assert_eq!(v["datasets"][0]["points"][0]["x"], json!(null));

        // Four points that cannot convert (hand-edited file): `problem` says why.
        let mut p = Project::new("bad");
        for (slot, px, value) in [
            (CalibrationSlot::X1, 10.0, 1.0),
            (CalibrationSlot::X2, 20.0, 2.0),
            (CalibrationSlot::Y1, 10.0, 1.0),
            (CalibrationSlot::Y2, 20.0, 2.0),
        ] {
            p.figures[0]
                .calibration
                .set_point(slot, CalibrationPoint { px, py: px, value })
                .unwrap();
        }
        p.figures[0].calibration.x2 = p.figures[0].calibration.x1;
        let s = ProjectState::new(&p, 0, false, false).unwrap();
        assert!(!s.calibration.complete);
        assert!(s.calibration.problem.is_some());
        assert!(!s.can_undo);
    }

    fn two_figures() -> History {
        let mut p = Project::new("scan");
        p.figures.push(Figure::new("second"));
        p.figures[1].image_width = 70;
        p.figures[1].image_height = 80;
        History::new(p)
    }

    #[test]
    fn an_operation_acts_on_the_figure_it_is_given_in_one_undo_step() {
        let mut h = two_figures();
        let o = apply(&mut h, 1, op(json!({"op": "add_dataset", "name": "B"}))).unwrap();
        assert!(o.changed);
        assert!(h.project().figures[0].datasets.is_empty());
        assert_eq!(h.project().figures[1].datasets[0].name, "B");
        // A Dataset is looked up in that Figure only.
        let e = apply(
            &mut h,
            0,
            op(json!({"op": "rename_dataset", "dataset": "B", "name": "C"})),
        )
        .unwrap_err();
        assert!(matches!(e, OpError::NoSuchDataset { .. }), "{e}");
        let o = apply(
            &mut h,
            1,
            op(json!({"op": "set_crop", "x": 1, "y": 2, "width": 30, "height": 40})),
        )
        .unwrap();
        assert!(o.changed);
        assert_eq!(h.project().figures[0].crop, None);
        // Each Operation was one step of the Project's History.
        assert!(h.undo() && h.undo() && !h.undo());
        assert!(h.project().figures[1].datasets.is_empty());
    }

    #[test]
    fn an_operation_on_a_figure_that_is_not_there_is_refused_and_leaves_the_history_alone() {
        let mut h = two_figures();
        let before = h.clone();
        let e = apply(&mut h, 2, op(json!({"op": "clear_crop"}))).unwrap_err();
        assert_eq!(e, OpError::Project(ProjectError::NoSuchFigure(2)));
        assert_eq!(e.to_string(), "no figure at index 2");
        assert_eq!(h, before);
    }

    #[test]
    fn the_state_is_that_of_the_figure_asked_for_under_the_project_name() {
        let mut h = two_figures();
        run_json_on(&mut h, 1, json!({"op": "add_dataset", "name": "B"}));
        let first = ProjectState::of(&h, 0).unwrap();
        let second = ProjectState::of(&h, 1).unwrap();
        assert_eq!(
            (first.name.as_str(), second.name.as_str()),
            ("scan", "scan")
        );
        assert_eq!((first.image_width, second.image_width), (0, 70));
        assert!(first.datasets.is_empty());
        assert_eq!(second.datasets[0].name, "B");
        assert!(second.can_undo && second.can_redo == h.can_redo());
        assert_eq!(ProjectState::of(&h, 2), Err(ProjectError::NoSuchFigure(2)));
    }

    fn run_json_on(h: &mut History, figure: usize, value: serde_json::Value) -> OpOutcome {
        apply(h, figure, op(value)).unwrap()
    }

    fn history_of_shared() -> History {
        let mut h = history();
        for (field, text) in [
            (MetaField::Paper, "Doe2020"),
            (MetaField::Source, "si"),
            (MetaField::XUnit, "Gy/s"),
        ] {
            set_shared_field(&mut h, field, text).unwrap();
        }
        h
    }

    #[test]
    fn project_operations_are_each_one_undo_step_that_names_its_figure() {
        let mut h = history_of_shared();
        let steps = |h: &History| {
            let mut h = h.clone();
            std::iter::from_fn(|| h.undo_step().map(|s| s.figure)).count()
        };
        assert_eq!(steps(&h), 3, "the three Shared fields");

        assert_eq!(add_figure(&mut h, Figure::new("second")), Ok(1));
        assert_eq!(steps(&h), 4);
        rename_figure(&mut h, 1, "Fig. 2").unwrap();
        assert_eq!(steps(&h), 5);
        set_shared_field(&mut h, MetaField::Paper, "Roe2021").unwrap();
        assert_eq!(steps(&h), 6);
        assert_eq!(
            apply_shared_field(&mut h, MetaField::Paper, "Doe2020"),
            Ok(1)
        );
        assert_eq!(steps(&h), 7);
        assert_eq!(remove_figure(&mut h, 0).unwrap().slug, "fig");
        assert_eq!(steps(&h), 8);

        // Newest first: remove (0), apply, set, rename (1), add (1, but undoing it leaves one
        // Figure, so the report is the last one: 0), then the three Shared fields.
        let mut reported = Vec::new();
        while let Some(step) = h.undo_step() {
            reported.push(step.figure);
        }
        assert_eq!(
            reported,
            [Some(0), None, None, Some(1), Some(0), None, None, None]
        );
        // Redo walks the same steps forward.
        let mut reported = Vec::new();
        while let Some(step) = h.redo_step() {
            reported.push(step.figure);
        }
        assert_eq!(
            reported,
            [None, None, None, Some(1), Some(1), None, None, Some(0)]
        );
    }

    #[test]
    fn a_refused_or_unchanged_project_operation_leaves_the_history_alone() {
        let mut h = history_of_shared();
        let before = h.clone();
        assert_eq!(remove_figure(&mut h, 0), Err(ProjectError::LastFigure));
        assert_eq!(
            rename_figure(&mut h, 4, "x"),
            Err(ProjectError::NoSuchFigure(4))
        );
        assert_eq!(
            add_figure(&mut h, Figure::new("fig")),
            Err(ProjectError::FigureSlugTaken("fig".into()))
        );
        assert_eq!(
            set_shared_field(&mut h, MetaField::Note, "x"),
            Err(ProjectError::NotSharedField(MetaField::Note))
        );
        assert!(set_shared_field(&mut h, MetaField::Source, "nowhere").is_err());
        assert_eq!(h, before);
        // The same value again is no step.
        set_shared_field(&mut h, MetaField::Paper, "Doe2020").unwrap();
        assert_eq!(
            apply_shared_field(&mut h, MetaField::Paper, "nobody"),
            Ok(0)
        );
        assert_eq!(h, before);
    }

    #[test]
    fn a_figure_add_and_its_undo_only_change_the_model() {
        let mut h = history_of_shared();
        let index = add_figure(&mut h, Figure::new("second")).unwrap();
        assert_eq!(
            h.project().figures[index].metadata.paper.as_deref(),
            Some("Doe2020")
        );
        assert_eq!(
            h.project().figures[index].metadata.x_unit.as_deref(),
            Some("Gy/s")
        );
        assert_eq!(h.undo_step(), Some(StepReport { figure: Some(0) }));
        assert_eq!(h.project().figures.len(), 1);
        assert_eq!(h.redo_step(), Some(StepReport { figure: Some(1) }));
        assert_eq!(h.project().figures[1].slug, "second");
    }

    #[test]
    fn a_figure_is_named_by_index_or_slug_and_the_default_never_guesses() {
        let mut p = Project::new("paper");
        p.figures[0].slug = "fig-a".into();
        p.add_figure(Figure::new("fig-b")).unwrap();
        p.figures[1].metadata.figure = Some("Fig. 2".into());

        assert_eq!(resolve_figure(&p, Some(&1.into()), None), Ok(1));
        assert_eq!(resolve_figure(&p, Some(&"fig-a".into()), None), Ok(0));
        // The window's Figure is the default; a named Figure wins over it.
        assert_eq!(resolve_figure(&p, None, Some(1)), Ok(1));
        assert_eq!(resolve_figure(&p, Some(&0.into()), Some(1)), Ok(0));

        // Two Figures and no default: an error that lists them with index, slug and name.
        let err = resolve_figure(&p, None, None).unwrap_err();
        assert!(
            err.contains("2 Figures")
                && err.contains("0 `fig-a`")
                && err.contains("1 `fig-b` (\"Fig. 2\")"),
            "{err}"
        );
        for wrong in [FigureRef::Index(2), FigureRef::from("nope")] {
            let err = resolve_figure(&p, Some(&wrong), Some(0)).unwrap_err();
            assert!(
                err.contains("0 `fig-a`") && err.contains("1 `fig-b`"),
                "{err}"
            );
        }
        // One Figure: it is the default.
        let one = Project::new("one");
        assert_eq!(resolve_figure(&one, None, None), Ok(0));

        // In JSON: a number is an index, text is a slug.
        assert_eq!(
            serde_json::from_value::<FigureRef>(json!(3)).unwrap(),
            FigureRef::Index(3)
        );
        assert_eq!(
            serde_json::from_value::<FigureRef>(json!("fig-b")).unwrap(),
            FigureRef::from("fig-b")
        );

        let list = FigureInfo::list(&p, Some(1));
        assert_eq!(list.len(), 2);
        assert!(!list[0].active && list[1].active);
        assert_eq!(list[1].name.as_deref(), Some("Fig. 2"));
        assert!(!list[0].calibrated);
        let state = ProjectState::of(&History::new(p), 1).unwrap();
        assert_eq!(
            (state.figure, state.figure_slug.as_str(), state.figure_count),
            (1, "fig-b", 2)
        );
    }
}
