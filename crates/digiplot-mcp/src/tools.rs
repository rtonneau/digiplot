//! The MCP tool layer: tool definitions, argument parsing and result formatting.
//!
//! The tools never touch a Project themselves: they decode their arguments into an [`Operation`]
//! or a query and hand it to an [`Executor`]. [`crate::headless::Headless`] works on Project
//! folders; [`digiplot_core::control::Remote`] (Live mode, ADR 0005) forwards the same calls to a
//! window through its Control port. The instructions and tool texts say which mode runs. Every
//! failure, a bad argument included where it can be caught here, comes back as an MCP tool error
//! (`isError: true` with a message that says what was wrong and what is available).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
pub use digiplot_core::control::{Exported, ProjectInfo, Saved, Step, TabInfo, View, ViewRequest};
use digiplot_core::{
    AxisScale, CalibrationPoint, ColourMetric, ColourSpec, CropRegion, DatasetRef, DetectedAxes,
    MetaField, MetaValue, OpOutcome, Operation, Point, TraceKind, ZoneMode, ZoneShape, format_hex,
};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// What an executor call gives back: the result, or a message for the agent.
pub type ExecResult<T> = Result<T, String>;

/// Which executor the tools run on; the server's instructions describe it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Project folders, no window; every change saved at once.
    Headless,
    /// The digiplot window listening on this Control port.
    Live { port: u16 },
}

/// Where the tools' work is done. Every method acts on the Project named by `project` (a Project
/// folder, one of those [`Executor::list_tabs`] gives), else on the current one (set by
/// `open_project` / `new_project`; in Live mode, the window's active tab), and fails with a
/// readable message when there is none or when `project` is not open.
pub trait Executor: Send {
    /// Headless or Live.
    fn mode(&self) -> Mode;
    /// Open a Project folder and make it the current Project.
    fn open_project(&mut self, folder: &Path) -> ExecResult<ProjectInfo>;
    /// Create a Project folder from an image inside `parent` and make it the current Project.
    fn new_project(&mut self, image: &Path, parent: &Path) -> ExecResult<ProjectInfo>;
    /// The open Projects (Live mode: the window's tabs that hold one), in order.
    fn list_tabs(&mut self) -> ExecResult<Vec<TabInfo>>;
    /// The Project.
    fn state(&mut self, project: Option<&Path>) -> ExecResult<ProjectInfo>;
    /// Apply one Operation as one undo step.
    fn apply(&mut self, project: Option<&Path>, op: Operation) -> ExecResult<OpOutcome>;
    /// Render the Agent view (of the Project named by `request.project`).
    fn view(&mut self, request: ViewRequest) -> ExecResult<View>;
    /// Axis detection in `region`, else the Crop region, else the whole image.
    fn detect_axes(
        &mut self,
        project: Option<&Path>,
        region: Option<CropRegion>,
    ) -> ExecResult<DetectedAxes>;
    /// The saturated colours of the image in `region`, else the Crop region, else all of it.
    fn image_colours(
        &mut self,
        project: Option<&Path>,
        region: Option<CropRegion>,
    ) -> ExecResult<Vec<[u8; 3]>>;
    fn undo(&mut self, project: Option<&Path>) -> ExecResult<Step>;
    fn redo(&mut self, project: Option<&Path>) -> ExecResult<Step>;
    /// Write `project.json`.
    fn save(&mut self, project: Option<&Path>) -> ExecResult<Saved>;
    /// Write the Export and the Overlay into the Project folder.
    fn export(&mut self, project: Option<&Path>) -> ExecResult<Exported>;
}

const INSTRUCTIONS: &str = "Digitise a plot image with digiplot: calibrate its axes, find its \
    curves and write an Export that LiterArthur imports. Tools act on the current Project, a \
    folder `<name>.digiplot` holding project.json and a copy of the image: new_project creates \
    one from a PNG or JPEG, open_project opens one. Positions are pixels of the full source \
    image (x to the right, y down, fractions allowed); values are data values in the figure's \
    own units. A dataset is named by its index (from 0, as in project_state) or its exact name.\n\
    Workflow: 1. new_project or open_project. 2. view the whole image; set_crop to the figure if \
    the image holds more (a page). 3. detect_axes: axis lines and tick pixels. 4. view zoomed on \
    each axis and read the tick labels: the values come only from the labels you read. \
    5. set_calibration with two x ticks and two y ticks far apart, pixel from detect_axes and \
    value from the label (log10 for a log axis). 6. image_colours, then add_dataset per curve \
    with its colour, named as the LiterArthur record text (species, reaction, particle). \
    7. auto_trace (a line, or markers) or add_points by hand; fix with move_point and \
    remove_point. add_zone (include, exclude) keeps auto_trace off a legend or a neighbouring \
    curve of the same colour; view with zones_of shows them. 8. view again and project_state to check the Points and their values against \
    the figure. 9. set_metadata (paper, page, figure, source, record_type, x_condition, x_unit, \
    y_unit, note, snap_x). 10. export: writes the Export and the Overlay into the Project folder \
    and returns the `literarthur digitise …` line, which you run yourself (digiplot never runs \
    literarthur). A human then compares the Overlay with the figure on the PDF page before \
    LiterArthur's `verified` is set; never set it yourself.\n";

const HEADLESS: &str = "Headless mode: this server works on Project folders, with no window. \
    Every change is saved to project.json at once; undo and redo work while this server runs. \
    If a change is refused because project.json changed on disk, the Project is probably open \
    in the digiplot window: drive the window instead (Live mode: start the window with \
    `digiplot --control 7994` and this server with `digiplot-mcp --connect 7994`), or call \
    open_project again to reload the folder.";

/// The server's instructions: the workflow, then how the running mode keeps the Project.
fn instructions(mode: Mode) -> String {
    let mode = match mode {
        Mode::Headless => HEADLESS.to_string(),
        Mode::Live { port } => format!(
            "Live mode: this server drives the digiplot window listening on 127.0.0.1:{port}, \
             where the user sees every change. Each change is one undo step in the window (the \
             user can take it back with Ctrl+Z) and leaves the Project unsaved (`unsaved: true` \
             in project_state, `*` in the window title) until the save tool or the user saves \
             it. The user may edit at the same time: read project_state again before relying on \
             indices, and know that undo takes back the last change in the window, whoever made \
             it. The window holds its Projects in tabs: list_tabs shows them, and a tool acts on the \
             active tab (the one the user is on) unless you pass `project`, a Project folder from \
             list_tabs, which acts on that tab without showing it, so you can work on a Project \
             while the user looks at another. open_project and new_project open a tab and show \
             it, as the user's Open does (an empty tab is filled, a Project that is open \
             already is shown), so no unsaved changes are replaced. If a tool says no window \
             listens, ask the user to start `digiplot --control {port}`."
        ),
    };
    format!("{INSTRUCTIONS}{mode}")
}

// ---------------------------------------------------------------------------------------------
// Argument types. Fields an agent may get wrong in shape (a dataset reference, a colour, a
// metadata value) are taken as raw JSON and parsed here, so the error can say what was expected.
// ---------------------------------------------------------------------------------------------

// Only the JSON schema of a dataset reference; the argument itself is parsed by `dataset_ref`.
/// A dataset: its index (from 0, as in project_state) or its exact name.
#[derive(schemars::JsonSchema)]
#[serde(untagged)]
#[allow(dead_code, reason = "only describes the JSON schema")]
enum DatasetSchema {
    /// Index of the dataset, from 0 (as in project_state).
    Index(usize),
    /// Exact name of the dataset.
    Name(String),
}

// Only the JSON schema of a colour; the argument itself is parsed by `colour`.
/// A colour: `#rrggbb` text or `[r, g, b]`.
#[derive(schemars::JsonSchema)]
#[serde(untagged)]
#[allow(dead_code, reason = "only describes the JSON schema")]
enum ColourSchema {
    /// `#rrggbb` (the `#` is optional).
    Hex(String),
    /// `[r, g, b]`, each 0 to 255.
    Rgb([u8; 3]),
}

/// Which Project a tool acts on, taken by every tool that works on one.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
struct Target {
    /// The Project to act on: its folder, as list_tabs gives it. Default: the active tab in Live
    /// mode (the one the user is on), else the current Project. In Live mode a tab that is not
    /// shown is changed in the background, without showing it.
    project: Option<String>,
}

impl Target {
    fn path(&self) -> Option<&Path> {
        self.project.as_deref().map(Path::new)
    }

    fn buf(&self) -> Option<PathBuf> {
        self.path().map(Path::to_path_buf)
    }
}

/// A rectangle in full-image pixels; `x`, `y` is its top-left corner.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
struct RegionArg {
    x: f64,
    y: f64,
    /// Greater than 0.
    width: f64,
    /// Greater than 0.
    height: f64,
}

impl RegionArg {
    fn region(self) -> Result<CropRegion, String> {
        CropRegion::new(self.x, self.y, self.width, self.height).map_err(|_| {
            "`region` needs finite x and y and a width and height greater than 0".to_string()
        })
    }
}

fn region(arg: Option<RegionArg>) -> Result<Option<CropRegion>, String> {
    arg.map(RegionArg::region).transpose()
}

/// Arguments of `open_project`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct OpenProjectArgs {
    /// The Project folder (`<name>.digiplot`, the one holding project.json). Prefer an absolute
    /// path.
    folder: String,
}

/// Arguments of `new_project`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct NewProjectArgs {
    /// The PNG or JPEG image of the figure or page. Prefer an absolute path.
    image: String,
    /// The folder to create the Project folder `<image name>.digiplot` in. It must not hold one
    /// of that name already.
    parent: String,
}

/// Arguments of `view`.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
struct ViewArgs {
    #[serde(flatten)]
    target: Target,
    /// The part of the image to show, in full-image pixels. Default: the Crop region, else the
    /// whole image.
    region: Option<RegionArg>,
    /// Output pixels per image pixel (e.g. 4 to read tick labels). Default: fit the region to
    /// max_size, at most 8. Reduced if the output would exceed max_size.
    zoom: Option<f64>,
    /// Longest side of the output image in pixels. Default 1568.
    max_size: Option<u32>,
    /// A dataset (index or exact name) whose trace zones are tinted on the picture: include
    /// green, exclude red. Default: none are drawn.
    #[schemars(with = "Option<DatasetSchema>")]
    zones_of: Option<Value>,
}

/// Arguments of `detect_axes` and `image_colours`.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
struct RegionArgs {
    #[serde(flatten)]
    target: Target,
    /// Where to look, in full-image pixels. Default: the Crop region, else the whole image.
    region: Option<RegionArg>,
}

/// Arguments of `set_crop`.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
struct SetCropArgs {
    #[serde(flatten)]
    target: Target,
    /// Left edge, full-image pixels.
    x: Option<f64>,
    /// Top edge, full-image pixels.
    y: Option<f64>,
    /// Width in pixels, greater than 0.
    width: Option<f64>,
    /// Height in pixels, greater than 0.
    height: Option<f64>,
    /// True to remove the Crop region (the whole image is used again); then leave out the rest.
    clear: Option<bool>,
}

/// One Calibration point: a tick's pixel and the value of its label.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
struct CalPointArg {
    /// Pixel x of the tick.
    px: f64,
    /// Pixel y of the tick.
    py: f64,
    /// The data value printed on the tick label.
    value: f64,
}

impl From<CalPointArg> for CalibrationPoint {
    fn from(a: CalPointArg) -> Self {
        Self {
            px: a.px,
            py: a.py,
            value: a.value,
        }
    }
}

/// Scale of an axis.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ScaleArg {
    Linear,
    Log10,
}

impl From<ScaleArg> for AxisScale {
    fn from(s: ScaleArg) -> Self {
        match s {
            ScaleArg::Linear => Self::Linear,
            ScaleArg::Log10 => Self::Log10,
        }
    }
}

/// Arguments of `set_calibration`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SetCalibrationArgs {
    #[serde(flatten)]
    target: Target,
    /// First x axis tick (e.g. the leftmost labelled one).
    x1: CalPointArg,
    /// Second x axis tick, far from x1, with a different value.
    x2: CalPointArg,
    /// First y axis tick (e.g. the lowest labelled one).
    y1: CalPointArg,
    /// Second y axis tick, far from y1, with a different value.
    y2: CalPointArg,
    /// `linear` or `log10`. Default: keep the current setting (linear for a new Project).
    x_scale: Option<ScaleArg>,
    /// `linear` or `log10`. Default: keep the current setting (linear for a new Project).
    y_scale: Option<ScaleArg>,
    /// Map pixels with all four points, for a rotated or skewed scan. Default: keep the current
    /// setting (off for a new Project).
    rotation_correction: Option<bool>,
}

/// Arguments of `set_rotation_correction`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RotationArgs {
    #[serde(flatten)]
    target: Target,
    /// True to map pixels with all four Calibration points (a rotated or skewed scan).
    on: bool,
}

/// Arguments of `add_dataset`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AddDatasetArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset (curve) name, unique, as the LiterArthur record text will be (species,
    /// reaction, particle).
    name: String,
    /// The curve's colour in the image, e.g. from image_colours: `#rrggbb` or `[r, g, b]`.
    /// Default: the next unused palette colour. auto_trace follows this colour.
    #[schemars(with = "Option<ColourSchema>")]
    colour: Option<Value>,
}

/// Arguments of `rename_dataset`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RenameDatasetArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// The new name, unique.
    name: String,
}

/// Arguments of `recolour_dataset`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RecolourDatasetArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// The new colour: `#rrggbb` or `[r, g, b]`.
    #[schemars(with = "ColourSchema")]
    colour: Value,
}

/// Arguments of `remove_dataset`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DatasetArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
}

/// A pixel position.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
struct PointArg {
    /// Pixel x in the full image.
    px: f64,
    /// Pixel y in the full image (down).
    py: f64,
}

/// Arguments of `add_points`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AddPointsArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// The points to append, in pixels (at least one). All are added or none.
    points: Vec<PointArg>,
}

/// Arguments of `move_point`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct MovePointArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// Index of the point in the dataset (as in project_state).
    point: usize,
    /// New pixel x.
    px: f64,
    /// New pixel y.
    py: f64,
}

/// Arguments of `remove_point`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RemovePointArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// Index of the point in the dataset (as in project_state); later points move down one.
    point: usize,
}

/// What auto_trace looks for.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum TraceKindArg {
    /// A curve drawn as a line (solid or dashed).
    Line,
    /// Marker symbols, one point at the centre of each.
    Markers,
}

impl From<TraceKindArg> for TraceKind {
    fn from(k: TraceKindArg) -> Self {
        match k {
            TraceKindArg::Line => Self::Line,
            TraceKindArg::Markers => Self::Markers,
        }
    }
}

/// How the n points of a line are spread over the curve (Line sampling).
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum LineSamplingArg {
    /// Equal arc length along the curve, so a steep stretch gets as many points as a flat one;
    /// the first and last points are the curve's ends. The default.
    AlongCurve,
    /// Equal steps in data x (log x on a log axis).
    EvenX,
}

impl From<LineSamplingArg> for digiplot_core::LineSampling {
    fn from(s: LineSamplingArg) -> Self {
        match s {
            LineSamplingArg::AlongCurve => Self::EvenAlongCurve,
            LineSamplingArg::EvenX => Self::EvenInX,
        }
    }
}

/// How colours are compared by auto_trace.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ColourMetricArg {
    /// CIELAB delta E (sRGB, D65, CIE76), the default: 2 to 3 is barely visible, 10 a clearly
    /// lighter or darker shade of the same hue, over 50 another colour. Default tolerance 10.
    DeltaE,
    /// Euclidean distance in RGB, 0 to about 441. Default tolerance 60.
    Rgb,
}

impl From<ColourMetricArg> for ColourMetric {
    fn from(m: ColourMetricArg) -> Self {
        match m {
            ColourMetricArg::DeltaE => Self::DeltaE,
            ColourMetricArg::Rgb => Self::Rgb,
        }
    }
}

/// Arguments of `auto_trace`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AutoTraceArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset whose colour is followed: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// `line` or `markers`.
    kind: TraceKindArg,
    /// Line only, without snap_x metadata: how many points, 2 to 10000, spread by `sampling`.
    /// Default 20. With snap_x set, the line is sampled at those x values.
    n: Option<usize>,
    /// Line sampling, line only, without snap_x metadata: `along_curve` (the default) spaces the
    /// n points evenly along the curve, so a steep stretch gets as many as a flat one and the
    /// curve's ends are the first and last points; `even_x` spaces them evenly in data x (log x
    /// on a log axis), as before.
    sampling: Option<LineSamplingArg>,
    /// How colours are compared: `delta_e` (CIELAB, the default) or `rgb`. Default: the metric
    /// stored with the dataset (set_trace_settings), else `delta_e`.
    metric: Option<ColourMetricArg>,
    /// Colour distance still counted as the curve, in the unit of the metric: delta E (default
    /// 10) or an RGB distance (0 to about 441, default 60). Default: the dataset's stored
    /// tolerance when the metric is its own, else the metric's default. Lower it if other curves
    /// are picked up, raise it for a faint or anti-aliased curve.
    tolerance: Option<f64>,
    /// Must be true to replace the points of a dataset that already has some (one undo step).
    replace: Option<bool>,
}

/// Arguments of `set_trace_settings`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SetTraceSettingsArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// `delta_e` (CIELAB, the default) or `rgb`. Changing the metric resets the tolerance to the
    /// new metric's default unless a tolerance is given.
    metric: Option<ColourMetricArg>,
    /// In the unit of the metric: delta E (default 10) or an RGB distance (default 60).
    tolerance: Option<f64>,
}

/// What a trace zone stamp does.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ZoneModeArg {
    /// auto_trace searches only included pixels, once any pixel is included.
    Include,
    /// auto_trace never searches these pixels, even where included.
    Exclude,
    /// Clears what earlier stamps did here (neither included nor excluded).
    Erase,
}

impl From<ZoneModeArg> for ZoneMode {
    fn from(m: ZoneModeArg) -> Self {
        match m {
            ZoneModeArg::Include => Self::Include,
            ZoneModeArg::Exclude => Self::Exclude,
            ZoneModeArg::Erase => Self::Erase,
        }
    }
}

/// The shape of a trace zone stamp.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ZoneShapeArg {
    /// Needs x, y, width, height.
    Rect,
    /// Needs cx, cy, radius.
    Circle,
    /// A brush stroke: discs of `radius` along the polyline through `points`. Needs points,
    /// radius.
    Stroke,
}

/// Arguments of `add_zone`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AddZoneArgs {
    #[serde(flatten)]
    target: Target,
    /// The dataset: its index (from 0) or its exact name.
    #[schemars(with = "DatasetSchema")]
    dataset: Value,
    /// `include`, `exclude` or `erase`.
    mode: ZoneModeArg,
    /// `rect`, `circle` or `stroke`; give only the fields of that shape.
    shape: ZoneShapeArg,
    /// rect: left edge, full-image pixels.
    x: Option<f64>,
    /// rect: top edge, full-image pixels (y down).
    y: Option<f64>,
    /// rect: greater than 0.
    width: Option<f64>,
    /// rect: greater than 0.
    height: Option<f64>,
    /// circle: centre x, full-image pixels.
    cx: Option<f64>,
    /// circle: centre y, full-image pixels (y down).
    cy: Option<f64>,
    /// circle and stroke: radius in image pixels, greater than 0.
    radius: Option<f64>,
    /// stroke: the centre points of the brush, in pixels (at least one).
    points: Option<Vec<PointArg>>,
}

impl AddZoneArgs {
    /// The shape, with an error naming what is missing or does not belong to it.
    fn shape(&self) -> Result<ZoneShape, String> {
        let (name, needs, given): (&str, &[&str], [(&str, bool); 8]) = match self.shape {
            ZoneShapeArg::Rect => ("rect", &["x", "y", "width", "height"], self.given()),
            ZoneShapeArg::Circle => ("circle", &["cx", "cy", "radius"], self.given()),
            ZoneShapeArg::Stroke => ("stroke", &["points", "radius"], self.given()),
        };
        let missing: Vec<&str> = needs
            .iter()
            .copied()
            .filter(|n| !given.iter().any(|(g, set)| g == n && *set))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "a `{name}` zone needs {}; missing {}",
                needs.join(", "),
                missing.join(", ")
            ));
        }
        let extra: Vec<&str> = given
            .iter()
            .filter(|(g, set)| *set && !needs.contains(g))
            .map(|(g, _)| *g)
            .collect();
        if !extra.is_empty() {
            return Err(format!(
                "a `{name}` zone takes {}, not {}",
                needs.join(", "),
                extra.join(", ")
            ));
        }
        let num = |v: Option<f64>| v.unwrap_or_default();
        Ok(match self.shape {
            ZoneShapeArg::Rect => ZoneShape::Rect {
                x: num(self.x),
                y: num(self.y),
                width: num(self.width),
                height: num(self.height),
            },
            ZoneShapeArg::Circle => ZoneShape::Circle {
                cx: num(self.cx),
                cy: num(self.cy),
                radius: num(self.radius),
            },
            ZoneShapeArg::Stroke => ZoneShape::Stroke {
                points: self
                    .points
                    .iter()
                    .flatten()
                    .map(|p| Point { px: p.px, py: p.py })
                    .collect(),
                radius: num(self.radius),
            },
        })
    }

    /// Which shape fields were given.
    fn given(&self) -> [(&'static str, bool); 8] {
        [
            ("x", self.x.is_some()),
            ("y", self.y.is_some()),
            ("width", self.width.is_some()),
            ("height", self.height.is_some()),
            ("cx", self.cx.is_some()),
            ("cy", self.cy.is_some()),
            ("radius", self.radius.is_some()),
            ("points", self.points.is_some()),
        ]
    }
}

/// Arguments of `set_metadata`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SetMetadataArgs {
    #[serde(flatten)]
    target: Target,
    /// Fields to set, all or none: `paper` (LiterArthur paper key or folder), `page` (PDF page
    /// index), `source` (`main` or `si`), `figure` (e.g. "Fig. 3"), `record_type` (`gvalue`,
    /// `rate`, `beam` or `amount`), `x_condition` (`dose`, `dose_rate`, `dpp`, `pulse_length`,
    /// `frequency`, `o2`, `ph`, `temperature` or `time`), `x_unit`, `y_unit`, `note` (e.g. the
    /// read-off uncertainty), `snap_x` (list of nominal x values). A value is text, a number, a
    /// list of numbers (snap_x) or null; null or blank text unsets the field.
    fields: Map<String, Value>,
}

// ---------------------------------------------------------------------------------------------
// Parsing with hints.
// ---------------------------------------------------------------------------------------------

fn dataset_ref(value: Value) -> Result<DatasetRef, String> {
    serde_json::from_value(value.clone()).map_err(|_| {
        format!(
            "`dataset` must be a dataset index (a whole number from 0, as in project_state) or \
             its exact name (text), e.g. 0 or \"OH\"; got {value}"
        )
    })
}

fn colour(value: Value) -> Result<ColourSpec, String> {
    serde_json::from_value(value.clone()).map_err(|_| {
        format!(
            "`colour` must be \"#rrggbb\" text or [r, g, b] with each 0 to 255, e.g. \
             \"#e6194b\" or [230, 25, 75]; got {value}"
        )
    })
}

const FIELD_NAMES: &str =
    "paper, page, source, figure, record_type, x_condition, x_unit, y_unit, note, snap_x";

fn metadata_fields(fields: Map<String, Value>) -> Result<BTreeMap<MetaField, MetaValue>, String> {
    let mut out = BTreeMap::new();
    for (key, value) in fields {
        let field: MetaField = serde_json::from_value(Value::String(key.clone()))
            .map_err(|_| format!("unknown metadata field `{key}`; the fields are {FIELD_NAMES}"))?;
        let parsed: MetaValue = serde_json::from_value(value.clone()).map_err(|_| {
            format!(
                "metadata field `{key}` takes text, a number, a list of numbers (snap_x) or \
                 null (to unset); got {value}"
            )
        })?;
        out.insert(field, parsed);
    }
    Ok(out)
}

fn to_text<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| format!("cannot serialise the result: {e}"))
}

/// What a LiterArthur import of this Project still lacks, and the reminder about verification.
fn export_notes(info: &ProjectInfo) -> Vec<String> {
    let m = &info.state.metadata;
    let mut notes = Vec::new();
    if info.unsaved {
        notes.push(
            "the window has unsaved changes: the Export and the Overlay show them, project.json \
             does not yet; call save to keep them"
                .to_string(),
        );
    }
    let blank = |v: &Option<String>| v.as_deref().is_none_or(|s| s.trim().is_empty());
    if blank(&m.paper) {
        notes.push(
            "metadata `paper` is not set, so the line has `<paper>`: set_metadata paper (the \
             LiterArthur paper key or folder) and export again"
                .to_string(),
        );
    }
    let mut missing = Vec::new();
    if m.page.is_none() {
        missing.push("page");
    }
    if m.record_type.is_none() {
        missing.push("record_type");
    }
    if m.x_condition.is_none() {
        missing.push("x_condition");
    }
    if blank(&m.x_unit) {
        missing.push("x_unit");
    }
    if blank(&m.y_unit) {
        missing.push("y_unit");
    }
    if !missing.is_empty() {
        notes.push(format!(
            "metadata not set, which literarthur digitise will need: {}",
            missing.join(", ")
        ));
    }
    for d in info.state.datasets.iter().filter(|d| d.points.is_empty()) {
        notes.push(format!(
            "dataset {} `{}` has no points and is left out of the Export",
            d.index, d.name
        ));
    }
    notes
}

// ---------------------------------------------------------------------------------------------
// The server.
// ---------------------------------------------------------------------------------------------

/// The MCP tools of digiplot: an [`Executor`] behind a lock.
#[derive(Clone)]
pub struct DigiplotMcp {
    executor: Arc<Mutex<Box<dyn Executor>>>,
    mode: Mode,
    #[allow(dead_code, reason = "read by the code generated by #[tool_handler]")]
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl DigiplotMcp {
    /// A server whose tools run on `executor`.
    pub fn new(executor: Box<dyn Executor>) -> Self {
        Self {
            mode: executor.mode(),
            executor: Arc::new(Mutex::new(executor)),
            tool_router: Self::tool_router(),
        }
    }

    fn exec(&self) -> MutexGuard<'_, Box<dyn Executor>> {
        // A panic in one call must not make every later call fail.
        self.executor.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn apply(&self, project: Option<&Path>, op: Operation) -> Result<String, String> {
        to_text(&self.exec().apply(project, op)?)
    }

    #[tool(
        description = "Open a Project folder (`<name>.digiplot`, holding project.json and the \
                       image) and make it the current Project; returns its state. Opening the \
                       current Project again reloads it from disk when project.json changed \
                       there (the undo history is then dropped). In Live mode the window shows \
                       it in a tab and makes that the active tab (the active one if it is \
                       empty, else a new one; the tab that already holds it, if open), so \
                       unsaved changes are never replaced.",
        annotations(read_only_hint = false)
    )]
    fn open_project(&self, Parameters(a): Parameters<OpenProjectArgs>) -> Result<String, String> {
        to_text(&self.exec().open_project(Path::new(&a.folder))?)
    }

    #[tool(
        description = "Create a Project from a PNG or JPEG image (a figure, or a page rendered by \
                       `literarthur page --png`): makes `<image name>.digiplot` inside `parent` \
                       with a copy of the image and makes it the current Project. Next: view, \
                       then detect_axes.",
        annotations(read_only_hint = false)
    )]
    fn new_project(&self, Parameters(a): Parameters<NewProjectArgs>) -> Result<String, String> {
        to_text(
            &self
                .exec()
                .new_project(Path::new(&a.image), Path::new(&a.parent))?,
        )
    }

    #[tool(
        description = "List the Projects that can be named as `project`: in Live mode the window's \
                       tabs that hold one, in order, in Headless mode the Projects this server \
                       opened. Each has its `folder`, `name`, `active` (the tab the other tools \
                       act on when `project` is left out; Headless: the current Project) and \
                       `dirty` (unsaved changes; never set in Headless mode, which saves at \
                       once). A tab with no Project (the Start page) is not listed.",
        annotations(read_only_hint = true)
    )]
    fn list_tabs(&self) -> Result<String, String> {
        to_text(&json!({ "tabs": self.exec().list_tabs()? }))
    }

    #[tool(
        description = "The current Project (or the one named by `project`): folder, image size, Crop region, Calibration \
                       (`complete`, what is `missing`, any `problem`), datasets with their \
                       colour and points (pixel px/py and, once the Calibration is complete, \
                       data values x/y), metadata, and whether undo/redo are available.",
        annotations(read_only_hint = true)
    )]
    fn project_state(&self, Parameters(a): Parameters<Target>) -> Result<String, String> {
        to_text(&self.exec().state(a.path())?)
    }

    #[tool(
        description = "See the image: a PNG of a region (default: the Crop region, else the whole \
                       image) scaled with a labelled magenta pixel grid, the Calibration points \
                       and the datasets' points drawn on it, plus a JSON text with the region \
                       shown (x, y, width, height in image pixels), the scale (output pixels per \
                       image pixel) and the grid step. Grid labels are full-image pixel \
                       coordinates, x along the top and y along the left edge; image pixel = \
                       region x/y + output pixel / scale. Zoom in (region + zoom) to read tick \
                       labels and to place points precisely. zones_of tints one dataset's trace \
                       zones: include green, exclude red.",
        annotations(read_only_hint = true)
    )]
    fn view(&self, Parameters(a): Parameters<ViewArgs>) -> Result<CallToolResult, String> {
        let request = ViewRequest {
            region: region(a.region)?,
            zoom: a.zoom,
            max_size: a.max_size,
            zones_of: a.zones_of.map(dataset_ref).transpose()?,
            project: a.target.buf(),
        };
        let view = self.exec().view(request)?;
        let data = base64::engine::general_purpose::STANDARD.encode(&view.png);
        Ok(CallToolResult::success(vec![
            ContentBlock::image(data, "image/png"),
            ContentBlock::text(to_text(&view.info)?),
        ]))
    }

    #[tool(
        description = "Set the Crop region (x, y = top-left corner, width, height, in full-image \
                       pixels) to the figure, or remove it with clear: true. view, detect_axes, \
                       image_colours, auto_trace and the Overlay keep to it.",
        annotations(read_only_hint = false)
    )]
    fn set_crop(&self, Parameters(a): Parameters<SetCropArgs>) -> Result<String, String> {
        let op = match (a.clear.unwrap_or(false), a.x, a.y, a.width, a.height) {
            (true, None, None, None, None) => Operation::ClearCrop,
            (true, ..) => {
                return Err("set_crop with clear: true takes no x, y, width or height".into());
            }
            (false, Some(x), Some(y), Some(width), Some(height)) => Operation::SetCrop {
                x,
                y,
                width,
                height,
            },
            (false, ..) => {
                return Err(
                    "set_crop needs x, y, width and height (or clear: true to remove the crop)"
                        .into(),
                );
            }
        };
        self.apply(a.target.path(), op)
    }

    #[tool(
        description = "Find the plot's axis lines (x axis, y axis, top and right frame) and the \
                       pixel positions of their tick marks, in the region (default: the Crop \
                       region, else the whole image). Use a tick pixel for each Calibration \
                       point: its x from x_ticks with the x axis' position as y, its y from \
                       y_ticks with the y axis' position as x. The values come from the tick \
                       labels, which you read in a zoomed view; nothing here guesses them.",
        annotations(read_only_hint = true)
    )]
    fn detect_axes(&self, Parameters(a): Parameters<RegionArgs>) -> Result<String, String> {
        let region = region(a.region)?;
        to_text(&self.exec().detect_axes(a.target.path(), region)?)
    }

    #[tool(
        description = "Calibrate the axes with four points: two ticks on the x axis (x1, x2) and \
                       two on the y axis (y1, y2), each its pixel (from detect_axes) and the \
                       value printed on its label. Pick ticks far apart. Replaces the whole \
                       Calibration in one undo step; x_scale / y_scale `log10` for a log axis \
                       (values must then be > 0). The message says when the Calibration is \
                       complete, or what is wrong.",
        annotations(read_only_hint = false)
    )]
    fn set_calibration(
        &self,
        Parameters(a): Parameters<SetCalibrationArgs>,
    ) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::SetCalibration {
                x1: a.x1.into(),
                x2: a.x2.into(),
                y1: a.y1.into(),
                y2: a.y2.into(),
                x_scale: a.x_scale.map(Into::into),
                y_scale: a.y_scale.map(Into::into),
                rotation_correction: a.rotation_correction,
            },
        )
    }

    #[tool(
        description = "Turn Rotation correction on or off: with it on, all four Calibration \
                       points map pixels, so a rotated or skewed scan reads right. Refused when \
                       the current Calibration would not work with the new setting.",
        annotations(read_only_hint = false)
    )]
    fn set_rotation_correction(
        &self,
        Parameters(a): Parameters<RotationArgs>,
    ) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::SetRotationCorrection { on: a.on },
        )
    }

    #[tool(
        description = "Add an empty dataset (one per curve) named as the LiterArthur record text \
                       will be (species, reaction, particle), with the curve's colour in the \
                       image (take it from image_colours) so auto_trace can follow it. Returns \
                       its index.",
        annotations(read_only_hint = false)
    )]
    fn add_dataset(&self, Parameters(a): Parameters<AddDatasetArgs>) -> Result<String, String> {
        let colour = a.colour.map(colour).transpose()?;
        self.apply(
            a.target.path(),
            Operation::AddDataset {
                name: a.name,
                colour,
            },
        )
    }

    #[tool(
        description = "Rename a dataset (by index or exact name).",
        annotations(read_only_hint = false)
    )]
    fn rename_dataset(
        &self,
        Parameters(a): Parameters<RenameDatasetArgs>,
    ) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::RenameDataset {
                dataset: dataset_ref(a.dataset)?,
                name: a.name,
            },
        )
    }

    #[tool(
        description = "Change a dataset's colour (by index or exact name); auto_trace follows \
                       the new colour.",
        annotations(read_only_hint = false)
    )]
    fn recolour_dataset(
        &self,
        Parameters(a): Parameters<RecolourDatasetArgs>,
    ) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::RecolourDataset {
                dataset: dataset_ref(a.dataset)?,
                colour: colour(a.colour)?,
            },
        )
    }

    #[tool(
        description = "Remove a dataset (by index or exact name) with its points; later datasets \
                       move down one index.",
        annotations(read_only_hint = false, destructive_hint = true)
    )]
    fn remove_dataset(&self, Parameters(a): Parameters<DatasetArgs>) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::RemoveDataset {
                dataset: dataset_ref(a.dataset)?,
            },
        )
    }

    #[tool(
        description = "The saturated colours of the image (in the region, default the Crop \
                       region, else the whole image), most frequent first, at most 8, as \
                       `#rrggbb` and [r, g, b]. Grey, black, white and anti-aliasing blends are \
                       left out. Use one as a dataset's colour for auto_trace.",
        annotations(read_only_hint = true)
    )]
    fn image_colours(&self, Parameters(a): Parameters<RegionArgs>) -> Result<String, String> {
        let region = region(a.region)?;
        let colours = self.exec().image_colours(a.target.path(), region)?;
        let list: Vec<Value> = colours
            .iter()
            .map(|c| json!({"hex": format_hex(*c), "rgb": c}))
            .collect();
        to_text(&json!({ "colours": list }))
    }

    #[tool(
        description = "Append points (pixel positions on the curve) to a dataset, in one undo \
                       step, all or none. Returns their indices. Zoom in with view first to \
                       place them on the curve's centre line.",
        annotations(read_only_hint = false)
    )]
    fn add_points(&self, Parameters(a): Parameters<AddPointsArgs>) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::AddPoints {
                dataset: dataset_ref(a.dataset)?,
                points: a
                    .points
                    .iter()
                    .map(|p| Point { px: p.px, py: p.py })
                    .collect(),
            },
        )
    }

    #[tool(
        description = "Move one point of a dataset (point index as in project_state) to a new \
                       pixel position.",
        annotations(read_only_hint = false)
    )]
    fn move_point(&self, Parameters(a): Parameters<MovePointArgs>) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::MovePoint {
                dataset: dataset_ref(a.dataset)?,
                point: a.point,
                px: a.px,
                py: a.py,
            },
        )
    }

    #[tool(
        description = "Remove one point of a dataset (point index as in project_state); later \
                       points move down one index.",
        annotations(read_only_hint = false)
    )]
    fn remove_point(&self, Parameters(a): Parameters<RemovePointArgs>) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::RemovePoint {
                dataset: dataset_ref(a.dataset)?,
                point: a.point,
            },
        )
    }

    #[tool(
        description = "Fill a dataset with points found from its colour: kind `line` follows the \
                       curve and samples it at the snap_x metadata values when set, else at n \
                       points spread by `sampling` (Line sampling): `along_curve`, the default, \
                       evenly along the curve, or `even_x`, evenly in data x (needs a complete \
                       Calibration); kind `markers` \
                       takes the centre of each marker symbol. The search keeps inside the Crop \
                       region and the detected axis frame, clear of the axis lines. A dataset \
                       that has points is refused unless replace is true. One undo step. Check \
                       the result with view; a black curve, or one touching others, may need a \
 Crop region, a lower tolerance or points by hand. Colours are compared by `metric`: `delta_e` (CIELAB, the default; tolerance default 10) or `rgb` (tolerance default 60); tolerance is read in the metric used, which is the explicit one, else the dataset's (set_trace_settings), else delta_e. Note: a tolerance written for the old RGB distance (60) is now a delta E unless metric is `rgb`. \
                       The dataset's trace zones (add_zone) narrow the search: only included \
                       pixels once any is included, never excluded ones.",
        annotations(read_only_hint = false)
    )]
    fn auto_trace(&self, Parameters(a): Parameters<AutoTraceArgs>) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::AutoTrace {
                dataset: dataset_ref(a.dataset)?,
                kind: a.kind.into(),
                n: a.n,
                metric: a.metric.map(Into::into),
                tolerance: a.tolerance,
                replace: a.replace.unwrap_or(false),
                sampling: a.sampling.map(Into::into).unwrap_or_default(),
            },
        )
    }

    #[tool(
        description = "Store a dataset's auto_trace colour metric (`delta_e`, the default, or `rgb`) and tolerance with the project, so later auto_trace calls and the window use them. Changing the metric resets the tolerance to the new metric's default (delta E 10, RGB 60) unless a tolerance is given; with the metric unchanged, a missing tolerance is kept. Give at least one of metric and tolerance. One undo step.",
        annotations(read_only_hint = false)
    )]
    fn set_trace_settings(
        &self,
        Parameters(a): Parameters<SetTraceSettingsArgs>,
    ) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::SetTraceSettings {
                dataset: dataset_ref(a.dataset)?,
                metric: a.metric.map(Into::into),
                tolerance: a.tolerance,
            },
        )
    }

    #[tool(
        description = "Add a trace zone stamp to a dataset, in pixels of the full image: a rect \
                       (x, y, width, height), a circle (cx, cy, radius) or a brush stroke \
                       (points, radius), each include, exclude or erase. auto_trace of that \
                       dataset then searches only the included pixels once any is included \
                       (else the whole Crop region), and never an excluded pixel. Stamps apply in \
                       order, a later one replacing an earlier one where they overlap; erase \
                       clears what earlier stamps did. Check with view and zones_of. One undo \
                       step.",
        annotations(read_only_hint = false)
    )]
    fn add_zone(&self, Parameters(a): Parameters<AddZoneArgs>) -> Result<String, String> {
        let shape = a.shape()?;
        self.apply(
            a.target.path(),
            Operation::AddZone {
                dataset: dataset_ref(a.dataset)?,
                mode: a.mode.into(),
                shape,
            },
        )
    }

    #[tool(
        description = "Remove all trace zone stamps of a dataset (by index or exact name), so \
                       auto_trace searches the whole Crop region again. One undo step.",
        annotations(read_only_hint = false, destructive_hint = true)
    )]
    fn clear_zones(&self, Parameters(a): Parameters<DatasetArgs>) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::ClearZones {
                dataset: dataset_ref(a.dataset)?,
            },
        )
    }

    #[tool(
        description = "Set metadata fields for the LiterArthur import, all or none, in one undo \
                       step: paper, page, source, figure, record_type, x_condition, x_unit, \
                       y_unit, note, snap_x. null or blank text unsets a field.",
        annotations(read_only_hint = false)
    )]
    fn set_metadata(&self, Parameters(a): Parameters<SetMetadataArgs>) -> Result<String, String> {
        self.apply(
            a.target.path(),
            Operation::SetMetadata {
                fields: metadata_fields(a.fields)?,
            },
        )
    }

    #[tool(
        description = "Undo the last change of the current Project (or the one named by `project`), as Ctrl+Z does. Headless \
                       mode saves the result at once; in Live mode it is the window's last \
                       change, whoever made it, and stays unsaved until save. Fails when there \
                       is nothing to undo.",
        annotations(read_only_hint = false)
    )]
    fn undo(&self, Parameters(a): Parameters<Target>) -> Result<String, String> {
        to_text(&self.exec().undo(a.path())?)
    }

    #[tool(
        description = "Redo the last undone change of the current Project, as Ctrl+Y does. \
                       Headless mode saves the result at once; in Live mode it stays unsaved \
                       until save. Fails when there is nothing to redo.",
        annotations(read_only_hint = false)
    )]
    fn redo(&self, Parameters(a): Parameters<Target>) -> Result<String, String> {
        to_text(&self.exec().redo(a.path())?)
    }

    #[tool(
        description = "Write project.json; refused, writing nothing, when project.json changed \
                       on disk since it was opened or last saved (another writer). In Headless \
                       mode every change is already saved, so this only confirms the folder is \
                       in step; in Live mode it saves the window's Project, as the user's Save \
                       does.",
        annotations(read_only_hint = false)
    )]
    fn save(&self, Parameters(a): Parameters<Target>) -> Result<String, String> {
        to_text(&self.exec().save(a.path())?)
    }

    #[tool(
        description = "Write the Export (WebPlotDigitizer JSON that LiterArthur imports) and the \
                       Overlay (PNG of the Calibration and the points over the figure) into the \
                       Project folder, and return their paths and the `literarthur digitise …` \
                       line, plus notes on missing metadata. Needs a complete Calibration. In \
                       Live mode it exports what the window shows, saved or not. Run \
                       the line yourself; digiplot never runs literarthur. A human must then \
                       compare the Overlay with the figure on the PDF page before LiterArthur's \
                       `verified` is set; never set it yourself.",
        annotations(read_only_hint = false)
    )]
    fn export(&self, Parameters(a): Parameters<Target>) -> Result<String, String> {
        let mut exec = self.exec();
        let exported = exec.export(a.path())?;
        let notes = exec
            .state(a.path())
            .map(|i| export_notes(&i))
            .unwrap_or_default();
        let mut out = serde_json::to_value(&exported)
            .map_err(|e| format!("cannot serialise the result: {e}"))?;
        if let Value::Object(map) = &mut out {
            map.insert("notes".into(), json!(notes));
            map.insert(
                "next".into(),
                json!(
                    "run digitise_command yourself; a human compares the Overlay with the PDF \
                     page before the records are marked verified"
                ),
            );
        }
        Ok(out.to_string())
    }
}

#[tool_handler]
impl ServerHandler for DigiplotMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "digiplot-mcp",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(instructions(self.mode))
    }
}

/// Serve the tools on stdin and stdout until the client disconnects. Stdout carries the
/// protocol, so nothing else may write to it.
pub async fn serve_stdio(
    executor: Box<dyn Executor>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let running = DigiplotMcp::new(executor)
        .serve(rmcp::transport::stdio())
        .await?;
    running.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_ticket_tools() {
        let server = DigiplotMcp::new(Box::new(crate::headless::Headless::new()));
        let mut names: Vec<String> = server
            .tool_router
            .list_all()
            .into_iter()
            .map(|t| t.name.to_string())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "add_dataset",
                "add_points",
                "add_zone",
                "auto_trace",
                "clear_zones",
                "detect_axes",
                "export",
                "image_colours",
                "list_tabs",
                "move_point",
                "new_project",
                "open_project",
                "project_state",
                "recolour_dataset",
                "redo",
                "remove_dataset",
                "remove_point",
                "rename_dataset",
                "save",
                "set_calibration",
                "set_crop",
                "set_metadata",
                "set_rotation_correction",
                "set_trace_settings",
                "undo",
                "view",
            ]
        );
    }

    #[test]
    fn dataset_and_colour_shapes_get_a_hint() {
        assert_eq!(dataset_ref(json!(2)).unwrap(), DatasetRef::Index(2));
        assert_eq!(dataset_ref(json!("OH")).unwrap(), DatasetRef::from("OH"));
        for bad in [json!({"name": "OH"}), json!(-1), json!(1.5), json!(null)] {
            let err = dataset_ref(bad).unwrap_err();
            assert!(err.contains("dataset index"), "{err}");
            assert!(!err.contains("untagged"), "{err}");
        }
        assert_eq!(
            colour(json!([1, 2, 3])).unwrap(),
            ColourSpec::Rgb([1, 2, 3])
        );
        let err = colour(json!([300, 0, 0])).unwrap_err();
        assert!(
            err.contains("#rrggbb") && err.contains("[300,0,0]"),
            "{err}"
        );
    }

    #[test]
    fn metadata_fields_name_the_valid_fields_and_value_shapes() {
        let mut ok = Map::new();
        ok.insert("page".into(), json!(7));
        ok.insert("snap_x".into(), json!([1, 10]));
        ok.insert("paper".into(), json!(null));
        let fields = metadata_fields(ok).unwrap();
        assert_eq!(fields[&MetaField::Page], MetaValue::Number(7.0));
        assert_eq!(fields[&MetaField::Paper], MetaValue::Null);

        let mut bad = Map::new();
        bad.insert("title".into(), json!("x"));
        let err = metadata_fields(bad).unwrap_err();
        assert!(
            err.contains("`title`") && err.contains("record_type"),
            "{err}"
        );

        let mut bad = Map::new();
        bad.insert("page".into(), json!({"n": 7}));
        let err = metadata_fields(bad).unwrap_err();
        assert!(
            err.contains("`page`") && err.contains("list of numbers"),
            "{err}"
        );
    }

    #[test]
    fn auto_trace_takes_an_optional_sampling_argument() {
        let args: AutoTraceArgs =
            serde_json::from_value(json!({"dataset": 0, "kind": "line"})).unwrap();
        assert!(args.sampling.is_none());
        for (text, want) in [
            ("along_curve", digiplot_core::LineSampling::EvenAlongCurve),
            ("even_x", digiplot_core::LineSampling::EvenInX),
        ] {
            let args: AutoTraceArgs =
                serde_json::from_value(json!({"dataset": 0, "kind": "line", "sampling": text}))
                    .unwrap();
            assert_eq!(args.sampling.map(Into::into), Some(want));
        }
        assert!(
            serde_json::from_value::<AutoTraceArgs>(
                json!({"dataset": 0, "kind": "line", "sampling": "x"})
            )
            .is_err()
        );
        let server = DigiplotMcp::new(Box::new(crate::headless::Headless::new()));
        let tool = server
            .tool_router
            .list_all()
            .into_iter()
            .find(|t| t.name == "auto_trace")
            .unwrap();
        let schema = serde_json::to_string(&tool.input_schema).unwrap();
        assert!(
            schema.contains("sampling")
                && schema.contains("along_curve")
                && schema.contains("even_x"),
            "{schema}"
        );
        assert!(
            tool.description
                .as_deref()
                .unwrap_or("")
                .contains("along_curve"),
            "{:?}",
            tool.description
        );
    }

    #[test]
    fn instructions_follow_the_mode() {
        let headless = instructions(Mode::Headless);
        let live = instructions(Mode::Live { port: 7995 });
        for text in [&headless, &live] {
            assert!(
                text.contains("detect_axes") && text.contains("literarthur digitise"),
                "{text}"
            );
        }
        assert!(
            headless.contains("saved to project.json at once"),
            "{headless}"
        );
        assert!(headless.contains("--connect 7994"), "{headless}");
        assert!(!live.contains("saved to project.json at once"), "{live}");
        assert!(
            live.contains("127.0.0.1:7995")
                && live.contains("list_tabs")
                && live.contains("`project`")
                && live.contains("Ctrl+Z")
                && live.contains("`digiplot --control 7995`"),
            "{live}"
        );
        let server = DigiplotMcp::new(Box::new(crate::headless::Headless::new()));
        assert_eq!(server.mode, Mode::Headless);
    }

    #[test]
    fn export_notes_say_when_the_window_has_unsaved_changes() {
        let history = digiplot_core::History::new(digiplot_core::Project::new("fig"));
        let mut info = ProjectInfo::new(Path::new("fig.digiplot"), &history, 0).unwrap();
        assert!(!export_notes(&info).iter().any(|n| n.contains("unsaved")));
        info.unsaved = true;
        let notes = export_notes(&info);
        assert!(
            notes[0].contains("unsaved") && notes[0].contains("call save"),
            "{notes:?}"
        );
    }

    #[test]
    fn bad_regions_are_refused_with_a_reason() {
        let bad = RegionArg {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 10.0,
        };
        assert!(region(Some(bad)).unwrap_err().contains("width"));
        assert_eq!(region(None).unwrap(), None);
    }
}
