//! Auto-trace: filling a Dataset with Points found from a colour in the image.
//!
//! Two kinds. [`TraceKind::Line`] follows a curve of the target colour and samples it where the
//! caller wants it: at the Project's snap-x values when set, else at N points evenly spaced in
//! data x (log-even on a log x axis). [`TraceKind::Markers`] returns the centroid of each blob of
//! the target colour that is the size of a marker symbol.
//!
//! A pixel matches when its colour, over white (a transparent pixel is white), is within the
//! tolerance of the target by a [`ColourMetric`]: CIELAB ΔE (sRGB read under D65, the CIE76
//! distance; the default, tolerance [`DEFAULT_DELTA_E_TOLERANCE`]) or Euclidean RGB distance
//! (tolerance [`DEFAULT_RGB_TOLERANCE`]). Both suit an anti-aliased stroke of a saturated colour,
//! whose edge pixels blend towards white and drop out while the core stays; ΔE follows how
//! different two colours look, so a lighter shade of a green or cyan still counts where the RGB
//! distance would drop it.
//!
//! The search area is the Crop region (else the whole image) cut down to the plot frame found by
//! [`detect_axes`], keeping clear of the axis lines themselves, so the axes are never traced even
//! when the target colour is black. Where no axis is found (an image already cropped to the plot
//! interior) the Crop region or the whole image is searched.
//!
//! Line tracing works column by column. Each pixel column has runs of matching pixels (gaps of
//! two pixels bridged); a run continues the piece of curve whose last run is nearest, within a
//! jump that grows with the columns skipped, so a dashed line, or a curve a second curve crosses,
//! stays one piece, while a legend sample or a label of the same colour starts a piece of its
//! own. The longest piece is the curve; other pieces count only if they are long enough and
//! lie beside it, which keeps a curve with a real hole whole. A run is read at its centre, so a
//! very steep or vertical stretch is a single point per column. The samples are joined by
//! straight lines to read the curve at a wanted x; an x the curve does not reach, or one inside a
//! gap too wide to be a dash, gets no Point, and the caller is told rather than given a guess.
//!
//! A Dataset's Trace zones (ADR 0006) narrow the search: [`rasterise_zones`] stamps them in order
//! over the Crop region, and [`auto_trace_with_zones`] searches only the included pixels when
//! any pixel is included, and never an excluded one.
//!
//! Positions are `f64` pixels in the full source image, y down, the centre of pixel (3, 4) being
//! (3.5, 4.5), like the rest of the crate.

use std::fmt;
use std::sync::OnceLock;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::axes::detect_axes;
use crate::calibration::{AxisScale, CalibrationError};
use crate::colours::format_hex;
use crate::project::{CropRegion, Point, Project, ZoneMode, ZoneShape, ZoneStamp};

/// Default tolerance of [`ColourMetric::Rgb`]: Euclidean distance in RGB, 0 to about 441.
pub const DEFAULT_RGB_TOLERANCE: f64 = 60.0;
/// Default tolerance of [`ColourMetric::DeltaE`]: CIELAB ΔE (CIE76); 2 to 3 is barely visible,
/// 10 a clearly lighter or darker shade of the same hue.
pub const DEFAULT_DELTA_E_TOLERANCE: f64 = 10.0;
/// Default number of points of a line traced without snap-x values.
pub const DEFAULT_POINTS: usize = 20;
/// Most points a line trace may ask for.
pub const MAX_POINTS: usize = 10_000;

/// Pixels kept clear of an axis line, beyond half its thickness.
const AXIS_MARGIN: f64 = 1.5;
/// Gap in a column, in pixels, that does not split a run (anti-aliasing, a thin crossing stroke).
const RUN_GAP: usize = 2;
/// A curve may be missing for this many columns (or this share of the search width, whichever is
/// more) and still be one piece: the gap of a dashed line.
const BRIDGE_MIN: usize = 15;
const BRIDGE_SHARE: f64 = 0.04;
/// How far, in pixels, a run may lie from the piece it continues, plus this much per column skipped.
const JUMP_BASE: f64 = 4.0;
const JUMP_PER_GAP: f64 = 3.0;
/// A piece needs this many columns to be counted as ignored; shorter ones are specks.
const NOTICEABLE_COLUMNS: usize = 3;
/// A second piece of the curve needs this many columns, and this share of the longest piece's.
const MIN_PIECE_COLUMNS: usize = 8;
const MIN_PIECE_SHARE: f64 = 0.2;
/// An interpolation across at least this many missing columns is reported as across a gap.
const NOTICEABLE_GAP: usize = 2;
/// Fewest pixels of a blob that can be a marker.
const MIN_BLOB_PIXELS: usize = 3;
/// A marker blob has between 1/this and this times the median blob's pixels.
const BLOB_SIZE_SPREAD: usize = 3;

/// How two colours are compared by Auto-trace (ADR 0007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColourMetric {
    /// CIELAB ΔE (CIE76, the Euclidean distance in L*a*b*; sRGB, D65 white). The default.
    #[default]
    DeltaE,
    /// Euclidean distance in RGB, 0 to about 441.
    Rgb,
}

impl ColourMetric {
    /// The tolerance that goes with this metric when none is given.
    pub fn default_tolerance(self) -> f64 {
        match self {
            Self::DeltaE => DEFAULT_DELTA_E_TOLERANCE,
            Self::Rgb => DEFAULT_RGB_TOLERANCE,
        }
    }

    /// The name an agent writes: `delta_e` or `rgb`.
    pub fn name(self) -> &'static str {
        match self {
            Self::DeltaE => "delta_e",
            Self::Rgb => "rgb",
        }
    }

    /// For a message: the metric and its default tolerance.
    pub fn describe(self) -> String {
        let what = match self {
            Self::DeltaE => "CIELAB delta E",
            Self::Rgb => "RGB distance",
        };
        format!(
            "{what} (metric `{}`, default tolerance {})",
            self.name(),
            self.default_tolerance()
        )
    }
}

/// sRGB (0 to 255 per channel) to CIELAB (D65 white): `[L*, a*, b*]`.
pub fn srgb_to_lab(rgb: [u8; 3]) -> [f64; 3] {
    let lut = linear_lut();
    let [r, g, b] = rgb.map(|c| lut[usize::from(c)]);
    let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.950_47;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b;
    let z = (0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b) / 1.088_83;
    let (fx, fy, fz) = (lab_f(x), lab_f(y), lab_f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// CIELAB ΔE (CIE76) between two sRGB colours.
pub fn delta_e(a: [u8; 3], b: [u8; 3]) -> f64 {
    lab_distance(srgb_to_lab(a), srgb_to_lab(b))
}

fn lab_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter()
        .zip(&b)
        .map(|(p, q)| (p - q) * (p - q))
        .sum::<f64>()
        .sqrt()
}

fn lab_f(t: f64) -> f64 {
    const DELTA: f64 = 6.0 / 29.0;
    if t > DELTA * DELTA * DELTA {
        t.cbrt()
    } else {
        t / (3.0 * DELTA * DELTA) + 4.0 / 29.0
    }
}

/// The linear-light value of each sRGB channel value.
fn linear_lut() -> &'static [f64; 256] {
    static LUT: OnceLock<[f64; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut lut = [0.0; 256];
        for (i, v) in lut.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            *v = if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
        }
        lut
    })
}

/// What to trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceKind {
    /// A curve, sampled at the snap-x values or at N points even in data x.
    Line,
    /// Marker symbols, one centroid each, ordered by x.
    Markers,
}

/// Why no trace was made.
#[derive(Debug, Clone, PartialEq)]
pub enum TraceError {
    /// A line trace reads data x, so the Calibration must be complete.
    Calibration(CalibrationError),
    /// The tolerance is not a finite number of at least 0.
    BadTolerance {
        metric: ColourMetric,
        tolerance: f64,
    },
    /// `n` is below 2 or above [`MAX_POINTS`].
    BadPointCount(usize),
    /// Nothing is left to search: the Crop region misses the image, or the detected axis lines
    /// leave no room.
    NoRoom,
    /// Nothing of the colour was found (or no curve, or no marker).
    NothingMatched {
        kind: TraceKind,
        colour: [u8; 3],
        metric: ColourMetric,
        tolerance: f64,
        searched: CropRegion,
    },
    /// The line was found, but none of the snap-x values lies where the curve is.
    NoSnapXReached {
        /// The snap-x values asked for, all skipped.
        skipped: Vec<f64>,
        /// The data x range the traced curve covers.
        curve_x: (f64, f64),
    },
}

impl fmt::Display for TraceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Calibration(e) => write!(
                f,
                "tracing a line reads data x, so the calibration must be complete: {e}"
            ),
            Self::BadTolerance { metric, tolerance } => write!(
                f,
                "the tolerance {tolerance} must be a finite number of at least 0, in the unit of the colour metric: {}",
                metric.describe()
            ),
            Self::BadPointCount(n) => write!(
                f,
                "n = {n} points is not allowed: use 2 to {MAX_POINTS} (the default is {DEFAULT_POINTS})"
            ),
            Self::NoRoom => f.write_str(
                "the search area is empty: the crop region misses the image, or the detected axis lines leave no room; set a crop region on the plot interior",
            ),
            Self::NoSnapXReached { skipped, curve_x } => {
                let list: Vec<String> = skipped.iter().map(|x| short(*x)).collect();
                write!(
                    f,
                    "the line was found, covering data x {} to {}, but none of the snap-x values ({}) lies on it; check the snap-x metadata, or clear it to sample N points instead",
                    short(curve_x.0.min(curve_x.1)),
                    short(curve_x.0.max(curve_x.1)),
                    list.join(", ")
                )
            }
            Self::NothingMatched {
                kind,
                colour,
                metric,
                tolerance,
                searched,
            } => {
                let what = match kind {
                    TraceKind::Line => "a line",
                    TraceKind::Markers => "markers",
                };
                write!(
                    f,
                    "found no {what} of colour {} within tolerance {tolerance} in {}, in x {:.0} to {:.0}, y {:.0} to {:.0}; check the dataset colour against the image's colours, raise the tolerance or widen the crop region",
                    format_hex(*colour),
                    metric.describe(),
                    searched.x,
                    searched.x + searched.width,
                    searched.y,
                    searched.y + searched.height,
                )
            }
        }
    }
}

impl std::error::Error for TraceError {}

/// A trace: the Points, in order of increasing data x (a line) or pixel x (markers), and what
/// the caller should tell the user about how they came about.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceResult {
    pub kind: TraceKind,
    pub points: Vec<Point>,
    /// Line: the wanted x values (snap-x) the curve does not reach.
    pub skipped: Vec<f64>,
    /// Line: the Points read by joining samples across a gap in the curve (a dash gap, a crossing).
    pub bridged: usize,
    /// Line: sampled at the snap-x values; else evenly over the curve's extent in data x.
    pub at_snap_x: bool,
    /// Line without snap-x values: data x of the first and last sample of the curve.
    pub x_range: Option<(f64, f64)>,
    /// Pieces of the colour left out: other short pieces of line, blobs too small or too large.
    pub ignored: usize,
    /// The part of the image searched, in full-image pixels.
    pub searched: CropRegion,
}

impl TraceResult {
    /// One sentence on what was found, for the agent or the status line.
    pub fn describe(&self) -> String {
        let mut s = match self.kind {
            TraceKind::Line if self.at_snap_x => {
                format!("traced the line at {} snap-x values", self.points.len())
            }
            TraceKind::Line => {
                let range = self.x_range.map_or(String::new(), |(a, b)| {
                    format!(", from x = {} to {}", short(a), short(b))
                });
                format!(
                    "traced the line with {} points evenly spaced in data x{range}",
                    self.points.len()
                )
            }
            TraceKind::Markers => format!("found {} markers, ordered by x", self.points.len()),
        };
        if self.bridged > 0 {
            s.push_str(&format!(
                "; {} of them read across gaps in the line",
                self.bridged
            ));
        }
        if !self.skipped.is_empty() {
            let list: Vec<String> = self.skipped.iter().map(|x| short(*x)).collect();
            s.push_str(&format!(
                "; skipped snap-x {} where the curve is absent",
                list.join(", ")
            ));
        }
        if self.ignored > 0 {
            let what = match self.kind {
                TraceKind::Line => "other pieces of this colour",
                TraceKind::Markers => "blobs of this colour too small or too large for a marker",
            };
            s.push_str(&format!("; ignored {} {what}", self.ignored));
        }
        s.push_str(&format!(
            " (searched x {:.0} to {:.0}, y {:.0} to {:.0})",
            self.searched.x,
            self.searched.x + self.searched.width,
            self.searched.y,
            self.searched.y + self.searched.height
        ));
        s
    }
}

/// A number for a message: at most six significant digits, no trailing noise.
fn short(v: f64) -> String {
    format!("{v:.5e}")
        .parse::<f64>()
        .map_or_else(|_| v.to_string(), |r| r.to_string())
}

/// Trace `colour` in `image` for `project`: its Crop region, Calibration and snap-x values.
/// A pixel matches within `tolerance` of `colour` by `metric` (use
/// [`ColourMetric::default_tolerance`] for the metric's default; a Dataset's own settings are
/// [`crate::Dataset::trace_settings`]). `n` (points of a line without snap-x values) defaults to
/// [`DEFAULT_POINTS`]; it is not used for markers. The whole search area is used, with no Trace
/// zones; see [`auto_trace_with_zones`].
pub fn auto_trace(
    image: &RgbaImage,
    project: &Project,
    colour: [u8; 3],
    kind: TraceKind,
    n: Option<usize>,
    metric: ColourMetric,
    tolerance: f64,
) -> Result<TraceResult, TraceError> {
    auto_trace_with_zones(image, project, colour, kind, n, (metric, tolerance), &[])
}

/// Like [`auto_trace`], with a Dataset's Trace `zones` (its `zones` field) and its
/// `(metric, tolerance)` as [`crate::Dataset::trace_settings`] returns them. With no `zones` the
/// whole search area is used. With zones, [`rasterise_zones`] decides what is searched: only
/// included pixels if any is included, else everything, and never an excluded pixel.
pub fn auto_trace_with_zones(
    image: &RgbaImage,
    project: &Project,
    colour: [u8; 3],
    kind: TraceKind,
    n: Option<usize>,
    (metric, tolerance): (ColourMetric, f64),
    zones: &[ZoneStamp],
) -> Result<TraceResult, TraceError> {
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(TraceError::BadTolerance { metric, tolerance });
    }
    let n = n.unwrap_or(DEFAULT_POINTS);
    if kind == TraceKind::Line {
        if !(2..=MAX_POINTS).contains(&n) && project.metadata.snap_x.is_empty() {
            return Err(TraceError::BadPointCount(n));
        }
        project
            .calibration
            .to_value(0.0, 0.0)
            .map_err(TraceError::Calibration)?;
    }
    let bounds = search_bounds(image, project.crop)?;
    let mask = (!zones.is_empty())
        .then(|| rasterise_zones(zones, project.crop, image.width(), image.height()));
    let grid = Grid::new(image, bounds, colour, metric, tolerance, mask.as_ref())
        .ok_or(TraceError::NoRoom)?;
    let nothing = || TraceError::NothingMatched {
        kind,
        colour,
        metric,
        tolerance,
        searched: grid.region(),
    };
    match kind {
        TraceKind::Line => trace_line(&grid, project, n)?.ok_or_else(nothing),
        TraceKind::Markers => trace_markers(&grid).ok_or_else(nothing),
    }
}

/// What the Trace zones say about one pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneCell {
    /// No stamp covers it, or the last one that did was an erase.
    Open,
    Include,
    Exclude,
}

/// Trace zones rasterised over a region of the image: one [`ZoneCell`] per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneMask {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cells: Vec<ZoneCell>,
    any_include: bool,
}

impl ZoneMask {
    /// The region covered, as (x, y, width, height) in whole image pixels.
    pub fn region(&self) -> (usize, usize, usize, usize) {
        (self.x0, self.y0, self.w, self.h)
    }

    /// True if any pixel of the region is included.
    pub fn any_include(&self) -> bool {
        self.any_include
    }

    /// The cell of image pixel (`x`, `y`); `Open` outside the region.
    pub fn cell(&self, x: usize, y: usize) -> ZoneCell {
        if x < self.x0 || y < self.y0 || x >= self.x0 + self.w || y >= self.y0 + self.h {
            return ZoneCell::Open;
        }
        self.cells[(y - self.y0) * self.w + (x - self.x0)]
    }

    /// The Auto-trace rule: an excluded pixel is never searched; when any pixel is included,
    /// only included pixels are; with no include, every pixel not excluded is.
    pub fn allows(&self, x: usize, y: usize) -> bool {
        match self.cell(x, y) {
            ZoneCell::Exclude => false,
            ZoneCell::Include => true,
            ZoneCell::Open => !self.any_include,
        }
    }
}

/// Rasterise Trace zone stamps, in order, over the Crop region (else the whole image) of an
/// image of `width` x `height` pixels. A pixel is covered by a stamp when its centre is inside
/// the shape (edges included); a later stamp replaces an earlier one where they overlap, and an
/// erase leaves the pixel `Open`. Stamps are in full-image pixels; the parts outside the region
/// are dropped.
pub fn rasterise_zones(
    zones: &[ZoneStamp],
    region: Option<CropRegion>,
    width: u32,
    height: u32,
) -> ZoneMask {
    let (xa, xb, ya, yb) = match region {
        Some(r) => {
            let (xa, xb) = pixel_span(r.x, r.x + r.width, width);
            let (ya, yb) = pixel_span(r.y, r.y + r.height, height);
            (xa, xb, ya, yb)
        }
        None => (0, width as usize, 0, height as usize),
    };
    let (w, h) = if xb > xa && yb > ya {
        (xb - xa, yb - ya)
    } else {
        (0, 0)
    };
    let mut mask = ZoneMask {
        x0: xa,
        y0: ya,
        w,
        h,
        cells: vec![ZoneCell::Open; w * h],
        any_include: false,
    };
    if w == 0 || h == 0 {
        return mask;
    }
    for stamp in zones {
        let value = match stamp.mode {
            ZoneMode::Include => ZoneCell::Include,
            ZoneMode::Exclude => ZoneCell::Exclude,
            ZoneMode::Erase => ZoneCell::Open,
        };
        match &stamp.shape {
            ZoneShape::Rect {
                x,
                y,
                width,
                height,
            } => mask.paint(*x, *y, x + width, y + height, value, |_, _| true),
            ZoneShape::Circle { cx, cy, radius } => {
                let (cx, cy, r) = (*cx, *cy, *radius);
                mask.paint(cx - r, cy - r, cx + r, cy + r, value, |px, py| {
                    (px - cx).hypot(py - cy) <= r
                });
            }
            ZoneShape::Stroke { points, radius } => {
                let r = *radius;
                let mut segment = |a: Point, b: Point| {
                    mask.paint(
                        a.px.min(b.px) - r,
                        a.py.min(b.py) - r,
                        a.px.max(b.px) + r,
                        a.py.max(b.py) + r,
                        value,
                        |px, py| segment_distance((px, py), (a.px, a.py), (b.px, b.py)) <= r,
                    );
                };
                if let [only] = points.as_slice() {
                    segment(*only, *only);
                } else {
                    for pair in points.windows(2) {
                        segment(pair[0], pair[1]);
                    }
                }
            }
        }
    }
    mask.any_include = mask.cells.contains(&ZoneCell::Include);
    mask
}

impl ZoneMask {
    /// Set `value` on the pixels of the region whose centre is inside the box `left..=right`,
    /// `top..=bottom` and passes `inside`.
    fn paint(
        &mut self,
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
        value: ZoneCell,
        inside: impl Fn(f64, f64) -> bool,
    ) {
        let reach = |lo: f64, hi: f64, start: usize, len: usize| {
            let a = (lo - 0.5).ceil().max(start as f64);
            let b = ((hi - 0.5).floor() + 1.0).min((start + len) as f64);
            if b > a {
                (a as usize, b as usize)
            } else {
                (0, 0)
            }
        };
        let (xa, xb) = reach(left, right, self.x0, self.w);
        let (ya, yb) = reach(top, bottom, self.y0, self.h);
        for y in ya..yb {
            for x in xa..xb {
                if inside(x as f64 + 0.5, y as f64 + 0.5) {
                    self.cells[(y - self.y0) * self.w + (x - self.x0)] = value;
                }
            }
        }
    }
}

/// Distance from `p` to the segment `a`-`b` (a point when they coincide).
fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// A rectangle in full-image pixels, as edges.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// The Crop region (else the image) inside the detected frame, clear of the axis lines.
fn search_bounds(image: &RgbaImage, crop: Option<CropRegion>) -> Result<Bounds, TraceError> {
    let axes = detect_axes(image, crop);
    let r = axes.region;
    if r.width <= 0.0 || r.height <= 0.0 {
        return Err(TraceError::NoRoom);
    }
    let mut b = Bounds {
        left: r.x,
        top: r.y,
        right: r.x + r.width,
        bottom: r.y + r.height,
    };
    let clear = |thickness: f64| thickness / 2.0 + AXIS_MARGIN;
    let both = axes.x_axis.is_some() && axes.y_axis.is_some();
    if let Some(l) = axes.x_axis {
        b.bottom = b.bottom.min(l.position - clear(l.thickness));
        if both && axes.right_frame.is_none() {
            b.right = b.right.min(l.end);
        }
    }
    if let Some(l) = axes.y_axis {
        b.left = b.left.max(l.position + clear(l.thickness));
        if both && axes.top_frame.is_none() {
            b.top = b.top.max(l.start);
        }
    }
    if let Some(l) = axes.top_frame {
        b.top = b.top.max(l.position + clear(l.thickness));
    }
    if let Some(l) = axes.right_frame {
        b.right = b.right.min(l.position - clear(l.thickness));
    }
    if b.right - b.left < 1.0 || b.bottom - b.top < 1.0 {
        return Err(TraceError::NoRoom);
    }
    Ok(b)
}

/// Pixels whose centre lies within `lo..=hi`, as a half-open index range.
fn pixel_span(lo: f64, hi: f64, max: u32) -> (usize, usize) {
    let start = (lo - 0.5).ceil().max(0.0);
    let end = ((hi - 0.5).floor() + 1.0).min(f64::from(max));
    if end <= start {
        (0, 0)
    } else {
        (start as usize, end as usize)
    }
}

/// Which pixels of the search area match the target colour.
struct Grid {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    matched: Vec<bool>,
}

impl Grid {
    fn new(
        image: &RgbaImage,
        b: Bounds,
        colour: [u8; 3],
        metric: ColourMetric,
        tolerance: f64,
        zones: Option<&ZoneMask>,
    ) -> Option<Self> {
        let (xa, xb) = pixel_span(b.left, b.right, image.width());
        let (ya, yb) = pixel_span(b.top, b.bottom, image.height());
        if xb <= xa || yb <= ya {
            return None;
        }
        let limit = tolerance * tolerance;
        let target = colour.map(f64::from);
        let target_lab = srgb_to_lab(colour);
        let mut matched = Vec::with_capacity((xb - xa) * (yb - ya));
        for y in ya..yb {
            for x in xa..xb {
                let [r, g, bl, a] = image.get_pixel(x as u32, y as u32).0;
                let cover = f64::from(a) / 255.0;
                let shown = [r, g, bl].map(|c| cover * f64::from(c) + (1.0 - cover) * 255.0);
                let close = match metric {
                    ColourMetric::Rgb => {
                        let d2: f64 = shown
                            .iter()
                            .zip(&target)
                            .map(|(s, t)| (s - t) * (s - t))
                            .sum();
                        d2 <= limit
                    }
                    ColourMetric::DeltaE => {
                        let lab = srgb_to_lab(shown.map(|c| c.round() as u8));
                        lab_distance(lab, target_lab) <= tolerance
                    }
                };
                matched.push(close && zones.is_none_or(|z| z.allows(x, y)));
            }
        }
        Some(Self {
            x0: xa,
            y0: ya,
            w: xb - xa,
            h: yb - ya,
            matched,
        })
    }

    fn region(&self) -> CropRegion {
        CropRegion {
            x: self.x0 as f64,
            y: self.y0 as f64,
            width: self.w as f64,
            height: self.h as f64,
        }
    }

    fn at(&self, col: usize, row: usize) -> bool {
        self.matched[row * self.w + col]
    }

    /// The runs of matching pixels in one column, top to bottom; runs closer than [`RUN_GAP`]
    /// non-matching pixels are one.
    fn column_runs(&self, col: usize) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        for row in 0..self.h {
            if !self.at(col, row) {
                continue;
            }
            match runs.last_mut() {
                Some(last) if row - last.hi - 1 <= RUN_GAP => last.hi = row,
                _ => runs.push(Run { lo: row, hi: row }),
            }
        }
        runs
    }
}

/// Matching pixels of one column, rows `lo..=hi` of the grid.
#[derive(Debug, Clone, Copy)]
struct Run {
    lo: usize,
    hi: usize,
}

/// A stretch of the curve found column by column.
struct Piece {
    samples: Vec<Sample>,
    /// The span in y (full-image pixels, `[from, to)`) of the last run added.
    last: (f64, f64),
}

impl Piece {
    fn last_col(&self) -> usize {
        self.samples.last().map_or(0, |s| s.col)
    }
}

/// The curve in one column: the column index in the grid and the centre of the run.
#[derive(Debug, Clone, Copy)]
struct Sample {
    col: usize,
    px: f64,
    py: f64,
}

/// How many columns without a match still leave the curve one piece.
fn bridge_limit(width: usize) -> usize {
    BRIDGE_MIN.max((BRIDGE_SHARE * width as f64).round() as usize)
}

/// Follow the matching runs from column to column into pieces of curve.
fn follow(grid: &Grid) -> Vec<Piece> {
    let max_gap = bridge_limit(grid.w);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    for col in 0..grid.w {
        active.retain(|&i| col - pieces[i].last_col() - 1 <= max_gap);
        let runs = grid.column_runs(col);
        if runs.is_empty() {
            continue;
        }
        let span = |run: &Run| {
            (
                grid.y0 as f64 + run.lo as f64,
                grid.y0 as f64 + run.hi as f64 + 1.0,
            )
        };
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for (ri, run) in runs.iter().enumerate() {
            let (from, to) = span(run);
            for &ti in &active {
                let (lf, lt) = pieces[ti].last;
                let gap = col - pieces[ti].last_col() - 1;
                let allowed = JUMP_BASE + JUMP_PER_GAP * gap as f64;
                let distance = (from - lt).max(lf - to).max(0.0);
                if distance <= allowed {
                    pairs.push((distance, ti, ri));
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut run_taken = vec![false; runs.len()];
        let mut piece_taken: Vec<usize> = Vec::new();
        for (_, ti, ri) in pairs {
            if run_taken[ri] || piece_taken.contains(&ti) {
                continue;
            }
            run_taken[ri] = true;
            piece_taken.push(ti);
            let (from, to) = span(&runs[ri]);
            pieces[ti].samples.push(sample(grid, col, from, to));
            pieces[ti].last = (from, to);
        }
        for (ri, run) in runs.iter().enumerate() {
            if !run_taken[ri] {
                let (from, to) = span(run);
                pieces.push(Piece {
                    samples: vec![sample(grid, col, from, to)],
                    last: (from, to),
                });
                active.push(pieces.len() - 1);
            }
        }
    }
    pieces
}

fn sample(grid: &Grid, col: usize, from: f64, to: f64) -> Sample {
    Sample {
        col,
        px: (grid.x0 + col) as f64 + 0.5,
        py: (from + to) / 2.0,
    }
}

/// The curve out of the pieces: the longest, and any long piece beside it. Returns the samples
/// in column order and the number of noticeable pieces left out.
fn choose(mut pieces: Vec<Piece>) -> (Vec<Sample>, usize) {
    pieces.sort_by_key(|p| std::cmp::Reverse(p.samples.len()));
    let mut kept: Vec<Sample> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut ignored = 0;
    let longest = pieces.first().map_or(0, |p| p.samples.len());
    for piece in &pieces {
        let len = piece.samples.len();
        let first = piece.samples[0].col;
        let last = piece.last_col();
        let long_enough =
            len >= MIN_PIECE_COLUMNS && len as f64 >= MIN_PIECE_SHARE * longest as f64;
        let beside = spans.iter().all(|&(a, b)| last < a || first > b);
        if spans.is_empty() || (long_enough && beside) {
            kept.extend_from_slice(&piece.samples);
            spans.push((first, last));
        } else if len >= NOTICEABLE_COLUMNS {
            ignored += 1;
        }
    }
    kept.sort_by_key(|s| s.col);
    (kept, ignored)
}

/// A curve sample with the data x it stands at.
struct Read {
    sample: Sample,
    x: f64,
}

/// `Ok(None)` when no line of the colour was found; `Err` when one was, but no snap-x value
/// lies on it.
fn trace_line(grid: &Grid, project: &Project, n: usize) -> Result<Option<TraceResult>, TraceError> {
    let (samples, ignored) = choose(follow(grid));
    if samples.len() < 2 {
        return Ok(None);
    }
    let cal = &project.calibration;
    let Some(reads) = samples
        .iter()
        .map(|s| {
            cal.to_value(s.px, s.py)
                .ok()
                .map(|(x, _)| Read { sample: *s, x })
        })
        .collect::<Option<Vec<Read>>>()
    else {
        return Ok(None);
    };
    let log = cal.x_scale == AxisScale::Log10;
    let transform = |x: f64| if log { x.ln() } else { x };
    let max_gap = bridge_limit(grid.w);

    // Where the curve is read: the snap-x values, else N points over the curve's extent.
    let snap: Vec<f64> = {
        let mut s = project.metadata.snap_x.clone();
        s.sort_by(f64::total_cmp);
        s.dedup();
        s
    };
    let at_snap_x = !snap.is_empty();
    let first_x = reads[0].x;
    let last_x = reads[reads.len() - 1].x;
    let (lo, hi) = (first_x.min(last_x), first_x.max(last_x));
    let wanted: Vec<f64> = if at_snap_x {
        snap
    } else {
        (0..n)
            .map(|i| {
                if i == 0 {
                    lo
                } else if i == n - 1 {
                    hi
                } else {
                    let f = i as f64 / (n - 1) as f64;
                    let (tl, th) = (transform(lo), transform(hi));
                    let t = tl + f * (th - tl);
                    if log { t.exp() } else { t }
                }
            })
            .collect()
    };

    let mut points = Vec::with_capacity(wanted.len());
    let mut skipped = Vec::new();
    let mut bridged = 0;
    for x in wanted {
        match read_at(&reads, x, log, max_gap) {
            Some((point, across)) => {
                points.push(point);
                bridged += usize::from(across);
            }
            None => skipped.push(x),
        }
    }
    if points.is_empty() {
        if at_snap_x && !skipped.is_empty() {
            return Err(TraceError::NoSnapXReached {
                skipped,
                curve_x: (lo, hi),
            });
        }
        return Ok(None);
    }
    Ok(Some(TraceResult {
        kind: TraceKind::Line,
        points,
        skipped,
        bridged,
        at_snap_x,
        x_range: (!at_snap_x).then_some((lo, hi)),
        ignored,
        searched: grid.region(),
    }))
}

/// The curve at data x `x`, by joining the two samples that straddle it; whether that crosses
/// missing columns. `None` where the curve is not (outside its extent, or in a gap too wide).
fn read_at(reads: &[Read], x: f64, log: bool, max_gap: usize) -> Option<(Point, bool)> {
    if log && x <= 0.0 {
        return None;
    }
    let t = |v: f64| if log { v.ln() } else { v };
    let target = t(x);
    for pair in reads.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let missing = b.sample.col - a.sample.col - 1;
        if missing > max_gap {
            continue;
        }
        let (ta, tb) = (t(a.x), t(b.x));
        let (lo, hi) = (ta.min(tb), ta.max(tb));
        let slack = 1e-6 * (hi - lo) + 1e-12 * target.abs();
        if target < lo - slack || target > hi + slack {
            continue;
        }
        let f = if tb == ta {
            0.0
        } else {
            ((target - ta) / (tb - ta)).clamp(0.0, 1.0)
        };
        let point = Point {
            px: a.sample.px + f * (b.sample.px - a.sample.px),
            py: a.sample.py + f * (b.sample.py - a.sample.py),
        };
        return Some((point, missing >= NOTICEABLE_GAP));
    }
    None
}

fn trace_markers(grid: &Grid) -> Option<TraceResult> {
    // 8-connected blobs of matching pixels: pixel count and the sums of the pixel centres.
    let mut seen = vec![false; grid.matched.len()];
    let mut blobs: Vec<(usize, f64, f64)> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for row in 0..grid.h {
        for col in 0..grid.w {
            if !grid.at(col, row) || seen[row * grid.w + col] {
                continue;
            }
            seen[row * grid.w + col] = true;
            stack.push((col, row));
            let (mut count, mut sx, mut sy) = (0usize, 0.0, 0.0);
            while let Some((c, r)) = stack.pop() {
                count += 1;
                sx += (grid.x0 + c) as f64 + 0.5;
                sy += (grid.y0 + r) as f64 + 0.5;
                for dr in -1i64..=1 {
                    for dc in -1i64..=1 {
                        let (nc, nr) = (c as i64 + dc, r as i64 + dr);
                        if nc < 0 || nr < 0 || nc >= grid.w as i64 || nr >= grid.h as i64 {
                            continue;
                        }
                        let (nc, nr) = (nc as usize, nr as usize);
                        if grid.at(nc, nr) && !seen[nr * grid.w + nc] {
                            seen[nr * grid.w + nc] = true;
                            stack.push((nc, nr));
                        }
                    }
                }
            }
            blobs.push((count, sx / count as f64, sy / count as f64));
        }
    }
    blobs.retain(|b| b.0 >= MIN_BLOB_PIXELS);
    if blobs.is_empty() {
        return None;
    }
    let mut sizes: Vec<usize> = blobs.iter().map(|b| b.0).collect();
    sizes.sort_unstable();
    let median = sizes[sizes.len() / 2];
    let total = blobs.len();
    blobs.retain(|b| b.0 * BLOB_SIZE_SPREAD >= median && b.0 <= median * BLOB_SIZE_SPREAD);
    let ignored = total - blobs.len();
    let mut points: Vec<Point> = blobs.iter().map(|b| Point { px: b.1, py: b.2 }).collect();
    points.sort_by(|a, b| a.px.total_cmp(&b.px).then(a.py.total_cmp(&b.py)));
    Some(TraceResult {
        kind: TraceKind::Markers,
        points,
        skipped: Vec::new(),
        bridged: 0,
        at_snap_x: false,
        x_range: None,
        ignored,
        searched: grid.region(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::{Calibration, CalibrationPoint};
    use image::Rgba;
    use std::f64::consts::PI;

    const RED: [u8; 3] = [230, 25, 75];
    const BLUE: [u8; 3] = [0, 114, 255];
    const BLACK: [u8; 3] = [0, 0, 0];

    /// 800 x 600, white, with black axes: x axis rows 500-501, y axis columns 100-101.
    fn blank() -> RgbaImage {
        let mut img = RgbaImage::from_pixel(800, 600, Rgba([255, 255, 255, 255]));
        for x in 100..701 {
            for y in 500..502 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        for y in 100..502 {
            for x in 100..102 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        img
    }

    /// Draw a polyline of the given half width with anti-aliased edges, over what is there.
    fn stroke(img: &mut RgbaImage, points: &[(f64, f64)], colour: [u8; 3], half: f64) {
        let (w, h) = img.dimensions();
        let mut cover = vec![0.0f64; (w * h) as usize];
        let mut stamp = |cx: f64, cy: f64| {
            let reach = half + 1.0;
            for y in (cy - reach).floor().max(0.0) as u32
                ..=(cy + reach).ceil().min(f64::from(h - 1)) as u32
            {
                for x in (cx - reach).floor().max(0.0) as u32
                    ..=(cx + reach).ceil().min(f64::from(w - 1)) as u32
                {
                    let d = ((f64::from(x) + 0.5 - cx).powi(2) + (f64::from(y) + 0.5 - cy).powi(2))
                        .sqrt();
                    let c = (half + 0.5 - d).clamp(0.0, 1.0);
                    let slot = &mut cover[(y * w + x) as usize];
                    *slot = slot.max(c);
                }
            }
        };
        for pair in points.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            let steps = ((x1 - x0).hypot(y1 - y0) * 4.0).ceil().max(1.0) as usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                stamp(x0 + f * (x1 - x0), y0 + f * (y1 - y0));
            }
        }
        for y in 0..h {
            for x in 0..w {
                let c = cover[(y * w + x) as usize];
                if c > 0.0 {
                    let old = img.get_pixel(x, y).0;
                    let mix =
                        |o: u8, n: u8| (f64::from(o) * (1.0 - c) + f64::from(n) * c).round() as u8;
                    img.put_pixel(
                        x,
                        y,
                        Rgba([
                            mix(old[0], colour[0]),
                            mix(old[1], colour[1]),
                            mix(old[2], colour[2]),
                            255,
                        ]),
                    );
                }
            }
        }
    }

    /// The curve y = 300 - 100 sin(2 pi (px - 150) / 500), as pixels from `from` to `to`.
    fn wave(from: f64, to: f64) -> Vec<(f64, f64)> {
        let mut pts = Vec::new();
        let mut px = from;
        while px <= to {
            pts.push((px, wave_y(px)));
            px += 1.0;
        }
        pts
    }

    fn wave_y(px: f64) -> f64 {
        300.0 - 100.0 * (2.0 * PI * (px - 150.0) / 500.0).sin()
    }

    fn calibration(x_scale: AxisScale, x_reversed: bool) -> Calibration {
        let (a, b, va, vb) = match x_scale {
            AxisScale::Linear => (100.0, 700.0, 0.0, 10.0),
            AxisScale::Log10 => (100.0, 700.0, 1.0, 1000.0),
        };
        let (a, b) = if x_reversed { (b, a) } else { (a, b) };
        Calibration {
            x_scale,
            y_scale: AxisScale::Linear,
            x1: Some(CalibrationPoint {
                px: a,
                py: 500.0,
                value: va,
            }),
            x2: Some(CalibrationPoint {
                px: b,
                py: 500.0,
                value: vb,
            }),
            y1: Some(CalibrationPoint {
                px: 100.0,
                py: 500.0,
                value: 0.0,
            }),
            y2: Some(CalibrationPoint {
                px: 100.0,
                py: 100.0,
                value: 100.0,
            }),
            rotation_correction: false,
        }
    }

    fn project(x_scale: AxisScale, snap_x: &[f64]) -> Project {
        let mut p = Project::new("t");
        p.image_width = 800;
        p.image_height = 600;
        p.calibration = calibration(x_scale, false);
        p.metadata.snap_x = snap_x.to_vec();
        p
    }

    fn trace(
        img: &RgbaImage,
        p: &Project,
        colour: [u8; 3],
        kind: TraceKind,
        n: Option<usize>,
    ) -> Result<TraceResult, TraceError> {
        auto_trace(
            img,
            p,
            colour,
            kind,
            n,
            ColourMetric::DeltaE,
            DEFAULT_DELTA_E_TOLERANCE,
        )
    }

    fn near(a: f64, b: f64, tol: f64, what: &str) {
        assert!(
            (a - b).abs() <= tol,
            "{what}: {a} is not within {tol} of {b}"
        );
    }

    /// The curve of the wave image, a red wave from px 150 to 650.
    fn wave_image() -> RgbaImage {
        let mut img = blank();
        stroke(&mut img, &wave(150.0, 650.0), RED, 1.5);
        img
    }

    #[test]
    fn line_at_snap_x_on_linear_axes() {
        let img = wave_image();
        let p = project(AxisScale::Linear, &[9.0, 1.0, 2.5, 5.0]);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert!(r.at_snap_x && r.skipped.is_empty(), "{r:?}");
        assert_eq!(r.points.len(), 4);
        // Ascending x, whatever the order the snap-x values were given in.
        for (pt, x) in r.points.iter().zip([1.0, 2.5, 5.0, 9.0]) {
            let px = 100.0 + 60.0 * x;
            near(pt.px, px, 0.05, "px");
            near(pt.py, wave_y(px), 1.0, "py");
        }
    }

    #[test]
    fn line_at_snap_x_on_a_log_x_axis() {
        let mut img = blank();
        stroke(&mut img, &wave(150.0, 650.0), RED, 1.5);
        let p = project(AxisScale::Log10, &[10.0, 100.0, 30.0, 500.0]);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.points.len(), 4, "{r:?}");
        for (pt, x) in r.points.iter().zip([10.0f64, 30.0, 100.0, 500.0]) {
            let px = 100.0 + 200.0 * x.log10();
            near(pt.px, px, 0.05, "px");
            near(pt.py, wave_y(px), 1.0, "py");
        }
    }

    #[test]
    fn n_points_even_in_data_x() {
        let img = wave_image();
        let p = project(AxisScale::Linear, &[]);
        let r = trace(&img, &p, RED, TraceKind::Line, Some(11)).unwrap();
        assert!(!r.at_snap_x && r.skipped.is_empty());
        assert_eq!(r.points.len(), 11);
        let xs: Vec<f64> = r
            .points
            .iter()
            .map(|pt| p.calibration.to_value(pt.px, pt.py).unwrap().0)
            .collect();
        let step = (xs[10] - xs[0]) / 10.0;
        for (i, x) in xs.iter().enumerate() {
            near(*x, xs[0] + step * i as f64, 1e-6, "even in x");
        }
        // The ends are the curve's ends (150 and 650 px, give or take the round caps).
        near(r.points[0].px, 150.0, 2.5, "first");
        near(r.points[10].px, 650.0, 2.5, "last");
        for pt in &r.points {
            near(pt.py, wave_y(pt.px), 1.2, "on the curve");
        }
        assert!(r.describe().contains("evenly spaced"), "{}", r.describe());
    }

    #[test]
    fn n_points_log_even_on_a_log_x_axis() {
        let img = wave_image();
        let p = project(AxisScale::Log10, &[]);
        let r = trace(&img, &p, RED, TraceKind::Line, Some(6)).unwrap();
        assert_eq!(r.points.len(), 6);
        let xs: Vec<f64> = r
            .points
            .iter()
            .map(|pt| p.calibration.to_value(pt.px, pt.py).unwrap().0)
            .collect();
        let ratio = (xs[5] / xs[0]).powf(1.0 / 5.0);
        for (i, x) in xs.iter().enumerate() {
            near(
                x.ln(),
                xs[0].ln() + ratio.ln() * i as f64,
                1e-6,
                "even in log x",
            );
        }
        // Even in log x is not even in pixels' data x: the last gap in data is the largest.
        assert!(xs[5] - xs[4] > 5.0 * (xs[1] - xs[0]));
    }

    #[test]
    fn a_reversed_x_axis_reads_the_same_curve() {
        let img = wave_image();
        let mut p = project(AxisScale::Linear, &[2.0, 8.0]);
        p.calibration = calibration(AxisScale::Linear, true);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.points.len(), 2, "{r:?}");
        for (pt, x) in r.points.iter().zip([2.0, 8.0]) {
            let px = 700.0 - 60.0 * x;
            near(pt.px, px, 0.05, "px");
            near(pt.py, wave_y(px), 1.0, "py");
        }
    }

    #[test]
    fn a_dashed_line_is_followed_through_its_gaps() {
        let mut img = blank();
        // Dashes 14 px long with 8 px gaps.
        let mut from = 150.0;
        while from < 650.0 {
            stroke(&mut img, &wave(from, (from + 14.0).min(650.0)), RED, 1.5);
            from += 22.0;
        }
        let snap = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];
        let p = project(AxisScale::Linear, &snap);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.points.len(), 9, "{r:?}");
        assert!(r.skipped.is_empty());
        assert!(r.bridged > 0, "some of the Points sit in a dash gap");
        for (pt, x) in r.points.iter().zip(snap) {
            let px = 100.0 + 60.0 * x;
            near(pt.px, px, 0.05, "px");
            near(pt.py, wave_y(px), 1.5, "py");
        }
        assert!(r.describe().contains("across gaps"));
    }

    #[test]
    fn a_curve_absent_at_a_snap_x_is_skipped_not_invented() {
        let mut img = blank();
        // A hole from px 330 to 500 (170 px: more than a dash gap); the curve stops at 600.
        stroke(&mut img, &wave(150.0, 330.0), RED, 1.5);
        stroke(&mut img, &wave(500.0, 600.0), RED, 1.5);
        // x = 0.5 is left of the curve (px 130), 4 is in the hole (px 340), 6 and 7 are on the
        // second stretch (px 460 is in the hole, 520 on it), 9.5 is past its end.
        let snap = [0.5, 1.0, 3.0, 4.0, 6.0, 7.0, 9.5];
        let p = project(AxisScale::Linear, &snap);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        // Hole px 330-500 is x 3.83 to 6.67: 4 and 6 are in it; 6.67..: 7 is px 520.
        assert_eq!(r.skipped, vec![0.5, 4.0, 6.0, 9.5], "{r:?}");
        assert_eq!(r.points.len(), 3);
        for (pt, x) in r.points.iter().zip([1.0, 3.0, 7.0]) {
            let px = 100.0 + 60.0 * x;
            near(pt.px, px, 0.05, "px");
            near(pt.py, wave_y(px), 1.0, "py");
        }
        let text = r.describe();
        assert!(text.contains("skipped snap-x 0.5, 4, 6, 9.5"), "{text}");
    }

    #[test]
    fn snap_x_values_all_off_the_curve_are_named_not_a_colour_problem() {
        let mut img = blank();
        stroke(&mut img, &wave(150.0, 600.0), RED, 1.5);
        let p = project(AxisScale::Linear, &[0.2, 1000.0]);
        let e = trace(&img, &p, RED, TraceKind::Line, None).unwrap_err();
        assert!(
            matches!(&e, TraceError::NoSnapXReached { skipped, .. } if skipped == &vec![0.2, 1000.0]),
            "{e}"
        );
        let text = e.to_string();
        assert!(text.contains("snap-x values (0.2, 1000)"), "{text}");
        assert!(!text.contains("tolerance"), "{text}");
    }

    #[test]
    fn two_curves_of_different_colours_are_told_apart() {
        let mut img = blank();
        stroke(&mut img, &wave(150.0, 650.0), RED, 1.5);
        // A blue curve across the red one, over it.
        let blue: Vec<(f64, f64)> = (150..=650)
            .map(|x| (f64::from(x), 450.0 - 0.6 * f64::from(x - 150)))
            .collect();
        stroke(&mut img, &blue, BLUE, 1.5);
        let snap = [1.0, 3.0, 5.0, 7.0, 9.0];
        let p = project(AxisScale::Linear, &snap);

        let red = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        let blue_trace = trace(&img, &p, BLUE, TraceKind::Line, None).unwrap();
        assert_eq!(red.points.len(), 5, "{red:?}");
        assert_eq!(blue_trace.points.len(), 5, "{blue_trace:?}");
        for (i, x) in snap.iter().enumerate() {
            let px = 100.0 + 60.0 * x;
            near(red.points[i].py, wave_y(px), 1.2, "red py");
            near(
                blue_trace.points[i].py,
                450.0 - 0.6 * (px - 150.0),
                1.2,
                "blue py",
            );
        }
    }

    #[test]
    fn a_curve_crossed_by_another_stays_whole() {
        let mut img = blank();
        stroke(&mut img, &wave(150.0, 650.0), RED, 1.5);
        // A steep blue line over the red curve near px 400, hiding some red columns.
        let cross: Vec<(f64, f64)> = vec![(398.0, 150.0), (402.0, 480.0)];
        stroke(&mut img, &cross, BLUE, 2.5);
        let p = project(AxisScale::Linear, &[4.0, 5.0, 5.1]);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.points.len(), 3, "{r:?}");
        for (pt, x) in r.points.iter().zip([4.0, 5.0, 5.1]) {
            near(
                pt.py,
                wave_y(100.0 + 60.0 * x),
                1.5,
                "py across the crossing",
            );
        }
        assert!(r.bridged >= 1, "5.0 sits under the blue line");
    }

    #[test]
    fn a_legend_sample_of_the_same_colour_is_not_the_curve() {
        let mut img = wave_image();
        // A legend swatch in the plot, above the curve and inside its x range.
        stroke(&mut img, &[(300.0, 130.0), (340.0, 130.0)], RED, 1.5);
        let p = project(AxisScale::Linear, &[3.0, 4.0]);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.points.len(), 2);
        assert_eq!(r.ignored, 1, "{r:?}");
        for (pt, x) in r.points.iter().zip([3.0, 4.0]) {
            near(pt.py, wave_y(100.0 + 60.0 * x), 1.0, "py");
        }
    }

    #[test]
    fn a_steep_stretch_is_read_within_a_pixel_or_two() {
        let mut img = blank();
        let pts: Vec<(f64, f64)> = vec![
            (150.0, 450.0),
            (300.0, 450.0),
            (320.0, 150.0),
            (650.0, 150.0),
        ];
        stroke(&mut img, &pts, RED, 1.5);
        let p = project(AxisScale::Linear, &[2.5, 3.5, 5.0, 8.0]);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.points.len(), 4);
        near(r.points[0].py, 450.0, 1.0, "before the rise");
        near(r.points[2].py, 150.0, 1.0, "after the rise");
        // px 310 is half way up: x = 3.5.
        near(r.points[1].py, 300.0, 15.0, "on the rise");
    }

    #[test]
    fn the_axes_are_never_traced_even_for_a_black_curve() {
        let mut img = blank();
        // A box frame too, and a black diagonal curve.
        for x in 100..701 {
            for y in 100..102 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        for y in 100..502 {
            for x in 699..701 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        let diag: Vec<(f64, f64)> = (150..=650)
            .map(|x| (f64::from(x), 450.0 - 0.6 * f64::from(x - 150)))
            .collect();
        stroke(&mut img, &diag, [0, 0, 0], 1.5);
        let p = project(AxisScale::Linear, &[]);
        for colour in [BLACK, [40, 40, 40]] {
            let r = auto_trace(
                &img,
                &p,
                colour,
                TraceKind::Line,
                Some(20),
                ColourMetric::Rgb,
                80.0,
            )
            .unwrap();
            assert_eq!(r.points.len(), 20, "{r:?}");
            for pt in &r.points {
                assert!(
                    pt.px > 103.0 && pt.px < 697.0 && pt.py > 103.0 && pt.py < 498.0,
                    "{pt:?}"
                );
                near(pt.py, 450.0 - 0.6 * (pt.px - 150.0), 1.5, "on the diagonal");
            }
            let m = auto_trace(
                &img,
                &p,
                colour,
                TraceKind::Markers,
                None,
                ColourMetric::Rgb,
                80.0,
            );
            // The diagonal is one huge blob and the only one: it is the median, so it is kept;
            // what matters is that no blob is the axis or the frame.
            if let Ok(m) = m {
                for pt in &m.points {
                    assert!(pt.px > 103.0 && pt.px < 697.0 && pt.py > 103.0 && pt.py < 498.0);
                }
            }
        }
    }

    #[test]
    fn the_axes_alone_leave_nothing_to_trace() {
        let img = blank();
        let p = project(AxisScale::Linear, &[]);
        let e = trace(&img, &p, BLACK, TraceKind::Line, None).unwrap_err();
        assert!(matches!(e, TraceError::NothingMatched { .. }), "{e}");
        let e = trace(&img, &p, BLACK, TraceKind::Markers, None).unwrap_err();
        assert!(matches!(e, TraceError::NothingMatched { .. }), "{e}");
    }

    fn disc(img: &mut RgbaImage, cx: f64, cy: f64, r: f64, colour: [u8; 3]) {
        for y in 0..img.height() {
            for x in 0..img.width() {
                let d =
                    ((f64::from(x) + 0.5 - cx).powi(2) + (f64::from(y) + 0.5 - cy).powi(2)).sqrt();
                if d <= r {
                    img.put_pixel(x, y, Rgba([colour[0], colour[1], colour[2], 255]));
                }
            }
        }
    }

    #[test]
    fn markers_are_centroids_ordered_by_x() {
        let mut img = blank();
        let centres = [
            (520.3, 210.6),
            (180.0, 400.0),
            (300.5, 330.5),
            (410.2, 250.9),
            (600.0, 150.0),
        ];
        for (cx, cy) in centres {
            disc(&mut img, cx, cy, 4.5, RED);
        }
        // Other things: a blue marker, a one-pixel speck of red, a legend text-sized smudge.
        disc(&mut img, 250.0, 200.0, 4.5, BLUE);
        img.put_pixel(350, 420, Rgba([RED[0], RED[1], RED[2], 255]));
        let p = project(AxisScale::Linear, &[1.0, 2.0]); // snap-x is for lines only
        let r = trace(&img, &p, RED, TraceKind::Markers, Some(3)).unwrap();
        let mut expected = centres.to_vec();
        expected.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(r.points.len(), 5, "{r:?}");
        for (pt, (cx, cy)) in r.points.iter().zip(expected) {
            near(pt.px, cx, 0.4, "centroid x");
            near(pt.py, cy, 0.4, "centroid y");
        }
        assert!(r.skipped.is_empty());
    }

    #[test]
    fn markers_of_the_wrong_size_are_filtered() {
        let mut img = blank();
        for (cx, cy) in [
            (200.0, 300.0),
            (300.0, 300.0),
            (400.0, 300.0),
            (500.0, 300.0),
        ] {
            disc(&mut img, cx, cy, 4.5, RED);
        }
        // A big red disc (a swatch) and a tiny blob.
        disc(&mut img, 600.0, 200.0, 14.0, RED);
        disc(&mut img, 250.5, 420.5, 0.6, RED);
        let p = project(AxisScale::Linear, &[]);
        let r = trace(&img, &p, RED, TraceKind::Markers, None).unwrap();
        assert_eq!(r.points.len(), 4, "{r:?}");
        assert_eq!(r.ignored, 1, "the swatch; the speck is below any marker");
        for (pt, cx) in r.points.iter().zip([200.0, 300.0, 400.0, 500.0]) {
            near(pt.px, cx, 0.3, "x");
            near(pt.py, 300.0, 0.3, "y");
        }
    }

    #[test]
    fn markers_need_no_calibration() {
        let mut img = blank();
        disc(&mut img, 300.0, 300.0, 4.5, RED);
        let mut p = project(AxisScale::Linear, &[]);
        p.calibration = Calibration::new();
        let r = trace(&img, &p, RED, TraceKind::Markers, None).unwrap();
        assert_eq!(r.points.len(), 1);
    }

    #[test]
    fn the_crop_region_limits_the_search() {
        let img = wave_image();
        let mut p = project(AxisScale::Linear, &[1.0, 3.0, 7.0]);
        // The left half of the plot: px 100 to 400 is x 0 to 5.
        p.crop = Some(CropRegion::new(100.0, 50.0, 300.0, 500.0).unwrap());
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.points.len(), 2, "{r:?}");
        assert_eq!(r.skipped, vec![7.0]);
        // A crop of the interior alone, with no axes in sight, is searched whole.
        p.crop = Some(CropRegion::new(140.0, 150.0, 520.0, 300.0).unwrap());
        p.metadata.snap_x = vec![5.0];
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        near(r.points[0].py, wave_y(400.0), 1.0, "py");
        assert!(r.searched.x >= 140.0 && r.searched.x + r.searched.width <= 660.0);
    }

    #[test]
    fn a_tight_tolerance_still_finds_the_core_of_an_antialiased_line() {
        let img = wave_image();
        let p = project(AxisScale::Linear, &[5.0]);
        let r = auto_trace(&img, &p, RED, TraceKind::Line, None, ColourMetric::Rgb, 8.0).unwrap();
        near(r.points[0].py, wave_y(400.0), 1.0, "py");
        // Blue is nowhere near, even at a generous tolerance.
        let e = auto_trace(
            &img,
            &p,
            BLUE,
            TraceKind::Line,
            None,
            ColourMetric::Rgb,
            120.0,
        )
        .unwrap_err();
        assert!(matches!(e, TraceError::NothingMatched { .. }));
    }

    #[test]
    fn rotation_correction_with_straight_axes_gives_the_same_points() {
        let img = wave_image();
        let snap = [2.0, 5.5, 8.0];
        let plain = project(AxisScale::Linear, &snap);
        let mut rotated = plain.clone();
        rotated.calibration.rotation_correction = true;
        let a = trace(&img, &plain, RED, TraceKind::Line, None).unwrap();
        let b = trace(&img, &rotated, RED, TraceKind::Line, None).unwrap();
        for (p, q) in a.points.iter().zip(&b.points) {
            near(p.px, q.px, 1e-6, "px");
            near(p.py, q.py, 1e-6, "py");
        }
    }

    #[test]
    fn refusals_are_readable() {
        let img = wave_image();
        let mut p = project(AxisScale::Linear, &[]);
        let say = |e: TraceError| e.to_string();

        p.calibration = Calibration::new();
        let e = trace(&img, &p, RED, TraceKind::Line, None).unwrap_err();
        assert!(matches!(
            e,
            TraceError::Calibration(CalibrationError::Incomplete)
        ));
        assert!(say(e).contains("calibration must be complete"));

        let p = project(AxisScale::Linear, &[]);
        for bad in [f64::NAN, -1.0, f64::INFINITY] {
            let e = auto_trace(
                &img,
                &p,
                RED,
                TraceKind::Line,
                None,
                ColourMetric::DeltaE,
                bad,
            )
            .unwrap_err();
            assert!(matches!(e, TraceError::BadTolerance { .. }), "{e}");
            assert!(say(e).contains("tolerance"));
        }
        for bad in [0, 1, MAX_POINTS + 1] {
            let e = trace(&img, &p, RED, TraceKind::Line, Some(bad)).unwrap_err();
            assert_eq!(e, TraceError::BadPointCount(bad));
        }
        // With snap-x values n is not used, so a bad n is no reason to refuse.
        let snapped = project(AxisScale::Linear, &[5.0]);
        assert!(trace(&img, &snapped, RED, TraceKind::Line, Some(0)).is_ok());

        let e = trace(&img, &p, [0, 200, 0], TraceKind::Line, None).unwrap_err();
        let text = say(e);
        assert!(
            text.contains("#00c800")
                && text.contains("tolerance 10")
                && text.contains("metric `delta_e`")
                && text.contains("default tolerance 10")
                && !text.contains("RGB distance"),
            "{text}"
        );
        // Under the RGB metric the message names that metric and its default instead.
        let e = auto_trace(
            &img,
            &p,
            [0, 200, 0],
            TraceKind::Line,
            None,
            ColourMetric::Rgb,
            DEFAULT_RGB_TOLERANCE,
        )
        .unwrap_err();
        let text = say(e);
        assert!(
            text.contains("tolerance 60")
                && text.contains("RGB distance")
                && text.contains("metric `rgb`")
                && text.contains("default tolerance 60")
                && !text.contains("delta E"),
            "{text}"
        );

        let mut p = project(AxisScale::Linear, &[]);
        p.crop = Some(CropRegion::new(2000.0, 2000.0, 10.0, 10.0).unwrap());
        assert_eq!(
            trace(&img, &p, RED, TraceKind::Line, None),
            Err(TraceError::NoRoom)
        );
    }

    #[test]
    fn lab_conversion_matches_known_colours() {
        let [l, a, b] = srgb_to_lab([255, 255, 255]);
        assert!((l - 100.0).abs() < 0.01 && a.abs() < 0.01 && b.abs() < 0.01);
        let [l, a, b] = srgb_to_lab([0, 0, 0]);
        assert!(l.abs() < 1e-9 && a.abs() < 1e-9 && b.abs() < 1e-9);
        // sRGB red under D65: L* 53.24, a* 80.09, b* 67.20.
        let [l, a, b] = srgb_to_lab([255, 0, 0]);
        near(l, 53.24, 0.05, "L");
        near(a, 80.09, 0.05, "a");
        near(b, 67.20, 0.05, "b");
        near(delta_e([0, 0, 0], [255, 255, 255]), 100.0, 0.01, "dE");
        assert_eq!(delta_e(RED, RED), 0.0);
    }

    /// A cyan target, a lighter shade of it (RGB distance 92, delta E 8.6) and a different hue.
    const CYAN: [u8; 3] = [0, 200, 200];
    const LIGHT_CYAN: [u8; 3] = [90, 215, 215];

    fn wave_image_of(colour: [u8; 3]) -> RgbaImage {
        let mut img = blank();
        stroke(&mut img, &wave(150.0, 650.0), colour, 1.5);
        img
    }

    #[test]
    fn delta_e_follows_a_lighter_shade_that_rgb_60_misses() {
        assert!(delta_e(CYAN, LIGHT_CYAN) < DEFAULT_DELTA_E_TOLERANCE);
        let rgb_distance = CYAN
            .iter()
            .zip(&LIGHT_CYAN)
            .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(rgb_distance > DEFAULT_RGB_TOLERANCE);

        let img = wave_image_of(LIGHT_CYAN);
        let p = project(AxisScale::Linear, &[5.0]);
        let r = trace(&img, &p, CYAN, TraceKind::Line, None).unwrap();
        near(r.points[0].py, wave_y(400.0), 1.0, "py");

        let e = auto_trace(
            &img,
            &p,
            CYAN,
            TraceKind::Line,
            None,
            ColourMetric::Rgb,
            DEFAULT_RGB_TOLERANCE,
        )
        .unwrap_err();
        assert!(
            matches!(
                e,
                TraceError::NothingMatched {
                    metric: ColourMetric::Rgb,
                    ..
                }
            ),
            "{e}"
        );
    }

    #[test]
    fn delta_e_does_not_match_a_different_hue() {
        let p = project(AxisScale::Linear, &[5.0]);
        // The wave is red; the target is cyan, then green, then blue.
        let img = wave_image();
        for target in [CYAN, [0, 200, 0], [60, 60, 255]] {
            let e = trace(&img, &p, target, TraceKind::Line, None).unwrap_err();
            assert!(matches!(e, TraceError::NothingMatched { .. }), "{e}");
        }
        // Even a generous delta E of 40 keeps cyan and red apart.
        let e = auto_trace(
            &img,
            &p,
            CYAN,
            TraceKind::Line,
            None,
            ColourMetric::DeltaE,
            40.0,
        )
        .unwrap_err();
        assert!(matches!(e, TraceError::NothingMatched { .. }), "{e}");
    }

    #[test]
    fn a_bad_tolerance_names_the_metric() {
        let img = wave_image();
        let p = project(AxisScale::Linear, &[5.0]);
        for metric in [ColourMetric::DeltaE, ColourMetric::Rgb] {
            let e = auto_trace(&img, &p, RED, TraceKind::Line, None, metric, -1.0).unwrap_err();
            let text = e.to_string();
            assert!(
                text.contains(metric.name())
                    && text.contains(&format!("{}", metric.default_tolerance())),
                "{text}"
            );
        }
    }

    #[test]
    fn a_snap_x_value_off_a_log_axis_is_skipped() {
        let img = wave_image();
        let p = project(AxisScale::Log10, &[-5.0, 0.0, 10.0]);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        assert_eq!(r.skipped, vec![-5.0, 0.0]);
        assert_eq!(r.points.len(), 1);
    }

    #[test]
    fn a_transparent_background_counts_as_white() {
        let mut img = wave_image();
        for pixel in img.pixels_mut() {
            if pixel.0 == [255, 255, 255, 255] {
                *pixel = Rgba([0, 0, 0, 0]);
            }
        }
        let p = project(AxisScale::Linear, &[5.0]);
        let r = trace(&img, &p, RED, TraceKind::Line, None).unwrap();
        near(r.points[0].py, wave_y(400.0), 1.0, "py");
    }

    // ---- Trace zones ----------------------------------------------------------------------

    fn rect(mode: ZoneMode, x: f64, y: f64, width: f64, height: f64) -> ZoneStamp {
        ZoneStamp {
            mode,
            shape: ZoneShape::Rect {
                x,
                y,
                width,
                height,
            },
        }
    }

    fn circle(mode: ZoneMode, cx: f64, cy: f64, radius: f64) -> ZoneStamp {
        ZoneStamp {
            mode,
            shape: ZoneShape::Circle { cx, cy, radius },
        }
    }

    fn brush(mode: ZoneMode, points: &[(f64, f64)], radius: f64) -> ZoneStamp {
        ZoneStamp {
            mode,
            shape: ZoneShape::Stroke {
                points: points.iter().map(|&(px, py)| Point { px, py }).collect(),
                radius,
            },
        }
    }

    use ZoneCell::{Exclude, Include, Open};

    fn cells(mask: &ZoneMask, pixels: &[(usize, usize)]) -> Vec<ZoneCell> {
        pixels.iter().map(|&(x, y)| mask.cell(x, y)).collect()
    }

    #[test]
    fn a_rectangle_covers_the_pixels_whose_centre_is_inside_it() {
        // Pixels 2..=5 across and 1..=2 down have their centres in x 2..6, y 1..3.
        let m = rasterise_zones(&[rect(ZoneMode::Include, 2.0, 1.0, 4.0, 2.0)], None, 10, 6);
        assert_eq!(m.region(), (0, 0, 10, 6));
        assert!(m.any_include());
        let inside = [(2, 1), (5, 2), (3, 1)];
        let outside = [(1, 1), (6, 1), (2, 0), (2, 3), (9, 5)];
        assert_eq!(cells(&m, &inside), vec![Include; 3]);
        assert_eq!(cells(&m, &outside), vec![Open; 5]);
        // Edges count: a pixel whose centre is on the edge is covered, one past it is not.
        let m = rasterise_zones(&[rect(ZoneMode::Include, 0.5, 0.0, 1.9, 1.0)], None, 10, 6);
        assert_eq!(
            cells(&m, &[(0, 0), (1, 0), (2, 0)]),
            vec![Include, Include, Open]
        );
    }

    #[test]
    fn a_circle_and_a_stroke_are_discs_and_capsules() {
        let m = rasterise_zones(&[circle(ZoneMode::Exclude, 10.0, 10.0, 3.0)], None, 20, 20);
        // Centre (10.5, 10.5) is 0.7 from the circle's centre; (12, 10) is 2.6; (13, 10) is 3.5.
        assert_eq!(cells(&m, &[(10, 10), (12, 10), (7, 10)]), vec![Exclude; 3]);
        assert_eq!(cells(&m, &[(13, 10), (6, 10), (12, 12)]), vec![Open; 3]);
        assert!(!m.any_include());

        // A stroke along y = 5.5 from x = 3 to 10, radius 1.5: a capsule.
        let m = rasterise_zones(
            &[brush(ZoneMode::Include, &[(3.0, 5.5), (10.0, 5.5)], 1.5)],
            None,
            20,
            20,
        );
        assert_eq!(
            cells(&m, &[(3, 5), (6, 4), (6, 6), (10, 5), (11, 5)]),
            vec![Include; 5]
        );
        assert_eq!(cells(&m, &[(6, 3), (6, 7), (12, 5), (0, 5)]), vec![Open; 4]);
        // One point is a disc; a polyline bends.
        let m = rasterise_zones(
            &[brush(ZoneMode::Include, &[(5.0, 5.0)], 2.0)],
            None,
            20,
            20,
        );
        assert_eq!(cells(&m, &[(5, 5), (4, 4), (3, 5)]), vec![Include; 3]);
        assert_eq!(cells(&m, &[(8, 5), (5, 8)]), vec![Open; 2]);
        let m = rasterise_zones(
            &[brush(
                ZoneMode::Include,
                &[(2.0, 2.0), (10.0, 2.0), (10.0, 10.0)],
                0.6,
            )],
            None,
            20,
            20,
        );
        assert_eq!(cells(&m, &[(6, 1), (10, 6), (10, 9)]), vec![Include; 3]);
        assert_eq!(cells(&m, &[(6, 6), (2, 9)]), vec![Open; 2]);
    }

    #[test]
    fn a_later_stamp_replaces_an_earlier_one_and_erase_clears() {
        let big = |mode| rect(mode, 0.0, 0.0, 10.0, 10.0);
        let small = |mode| rect(mode, 4.0, 4.0, 2.0, 2.0);
        let probe = [(1, 1), (4, 4), (5, 5)];

        let m = rasterise_zones(
            &[big(ZoneMode::Include), small(ZoneMode::Exclude)],
            None,
            12,
            12,
        );
        assert_eq!(cells(&m, &probe), vec![Include, Exclude, Exclude]);
        let m = rasterise_zones(
            &[small(ZoneMode::Exclude), big(ZoneMode::Include)],
            None,
            12,
            12,
        );
        assert_eq!(cells(&m, &probe), vec![Include; 3]);
        let m = rasterise_zones(
            &[big(ZoneMode::Exclude), small(ZoneMode::Include)],
            None,
            12,
            12,
        );
        assert_eq!(cells(&m, &probe), vec![Exclude, Include, Include]);
        // Erase opens what was included or excluded, and a later stamp can fill it again.
        let m = rasterise_zones(
            &[big(ZoneMode::Include), small(ZoneMode::Erase)],
            None,
            12,
            12,
        );
        assert_eq!(cells(&m, &probe), vec![Include, Open, Open]);
        let m = rasterise_zones(
            &[
                big(ZoneMode::Exclude),
                big(ZoneMode::Erase),
                small(ZoneMode::Include),
            ],
            None,
            12,
            12,
        );
        assert_eq!(cells(&m, &probe), vec![Open, Include, Include]);
        // Everything included then everything erased leaves no include at all.
        let m = rasterise_zones(
            &[big(ZoneMode::Include), big(ZoneMode::Erase)],
            None,
            12,
            12,
        );
        assert!(!m.any_include());
    }

    #[test]
    fn zones_are_rasterised_over_the_crop_region_only() {
        let crop = CropRegion::new(4.0, 2.0, 5.0, 3.0).unwrap();
        let stamps = [rect(ZoneMode::Include, 0.0, 0.0, 100.0, 100.0)];
        let m = rasterise_zones(&stamps, Some(crop), 20, 10);
        assert_eq!(m.region(), (4, 2, 5, 3));
        assert_eq!(cells(&m, &[(4, 2), (8, 4)]), vec![Include; 2]);
        // Outside the region a pixel reads as open.
        assert_eq!(cells(&m, &[(3, 2), (9, 2), (4, 5)]), vec![Open; 3]);
        // A stamp wholly outside the region leaves nothing included.
        let outside = [rect(ZoneMode::Include, 15.0, 0.0, 4.0, 4.0)];
        assert!(!rasterise_zones(&outside, Some(crop), 20, 10).any_include());
        // A crop that misses the image gives an empty mask.
        let off = CropRegion::new(50.0, 50.0, 5.0, 5.0).unwrap();
        assert_eq!(rasterise_zones(&stamps, Some(off), 20, 10).region().2, 0);
    }

    /// Four markers along y = 300 at x = 200, 300, 400 and 500.
    fn four_markers() -> RgbaImage {
        let mut img = blank();
        for cx in [200.0, 300.0, 400.0, 500.0] {
            disc(&mut img, cx, 300.0, 4.5, RED);
        }
        img
    }

    /// The x of each marker found with these zones (None: the search failed).
    fn marker_xs(img: &RgbaImage, p: &Project, zones: &[ZoneStamp]) -> Vec<f64> {
        let settings = (ColourMetric::DeltaE, DEFAULT_DELTA_E_TOLERANCE);
        match auto_trace_with_zones(img, p, RED, TraceKind::Markers, None, settings, zones) {
            Ok(r) => r.points.iter().map(|pt| pt.px.round()).collect(),
            Err(TraceError::NothingMatched { .. }) => Vec::new(),
            Err(e) => panic!("{e}"),
        }
    }

    /// A tall box around the markers at the given x values.
    fn around(mode: ZoneMode, xs: &[f64]) -> ZoneStamp {
        let (lo, hi) = (xs[0], xs[xs.len() - 1]);
        rect(mode, lo - 20.0, 200.0, hi - lo + 40.0, 200.0)
    }

    #[test]
    fn with_no_include_zone_the_whole_search_area_is_used_less_the_excluded() {
        let img = four_markers();
        let p = project(AxisScale::Linear, &[]);
        let all = vec![200.0, 300.0, 400.0, 500.0];
        assert_eq!(marker_xs(&img, &p, &[]), all);
        // No zones at all is the plain auto_trace.
        let plain = trace(&img, &p, RED, TraceKind::Markers, None).unwrap();
        assert_eq!(plain.points.len(), 4);
        // Exclude only: those markers drop out and the rest stay.
        let ex = [around(ZoneMode::Exclude, &[300.0, 400.0])];
        assert_eq!(marker_xs(&img, &p, &ex), vec![200.0, 500.0]);
        // A disc and a stroke exclude too.
        let ex = [circle(ZoneMode::Exclude, 200.0, 300.0, 10.0)];
        assert_eq!(marker_xs(&img, &p, &ex), vec![300.0, 400.0, 500.0]);
        let ex = [brush(
            ZoneMode::Exclude,
            &[(380.0, 300.0), (520.0, 300.0)],
            12.0,
        )];
        assert_eq!(marker_xs(&img, &p, &ex), vec![200.0, 300.0]);
        // Excluding everything leaves nothing to find.
        let ex = [rect(ZoneMode::Exclude, 0.0, 0.0, 800.0, 600.0)];
        assert!(marker_xs(&img, &p, &ex).is_empty());
    }

    #[test]
    fn with_an_include_zone_only_the_included_is_searched() {
        let img = four_markers();
        let p = project(AxisScale::Linear, &[]);
        let inc = [around(ZoneMode::Include, &[300.0, 400.0])];
        assert_eq!(marker_xs(&img, &p, &inc), vec![300.0, 400.0]);
        // Two include zones add up.
        let inc = [
            circle(ZoneMode::Include, 200.0, 300.0, 10.0),
            circle(ZoneMode::Include, 500.0, 300.0, 10.0),
        ];
        assert_eq!(marker_xs(&img, &p, &inc), vec![200.0, 500.0]);
        // An include that holds none of the colour finds nothing, it does not fall back.
        let inc = [rect(ZoneMode::Include, 220.0, 200.0, 40.0, 200.0)];
        assert!(marker_xs(&img, &p, &inc).is_empty());
    }

    #[test]
    fn an_exclude_zone_wins_over_an_include_zone_whichever_is_stamped_last() {
        let img = four_markers();
        let p = project(AxisScale::Linear, &[]);
        let first_three = around(ZoneMode::Include, &[200.0, 300.0, 400.0]);
        // The exclude is inside the include and stamped after it.
        let zones = [
            first_three.clone(),
            circle(ZoneMode::Exclude, 300.0, 300.0, 10.0),
        ];
        assert_eq!(marker_xs(&img, &p, &zones), vec![200.0, 400.0]);
        // Stamped before the include, the include replaces it on the overlap (stamp order)...
        let zones = [
            circle(ZoneMode::Exclude, 300.0, 300.0, 10.0),
            first_three.clone(),
        ];
        assert_eq!(marker_xs(&img, &p, &zones), vec![200.0, 300.0, 400.0]);
        // ...while an exclude stamped over the whole include removes the include altogether:
        // no pixel is included any more, so only the exclusion limits the search.
        let zones = [
            first_three,
            rect(ZoneMode::Exclude, 150.0, 200.0, 300.0, 200.0),
        ];
        assert_eq!(marker_xs(&img, &p, &zones), vec![500.0]);
    }

    #[test]
    fn an_erased_include_leaves_no_include_so_the_whole_area_is_searched() {
        let img = four_markers();
        let p = project(AxisScale::Linear, &[]);
        let inc = around(ZoneMode::Include, &[300.0, 400.0]);
        let erase_all = rect(ZoneMode::Erase, 0.0, 0.0, 800.0, 600.0);
        assert_eq!(
            marker_xs(&img, &p, &[inc.clone(), erase_all]),
            vec![200.0, 300.0, 400.0, 500.0]
        );
        // Erasing part of it keeps the rest included.
        let erase_part = circle(ZoneMode::Erase, 300.0, 300.0, 10.0);
        assert_eq!(marker_xs(&img, &p, &[inc.clone(), erase_part]), vec![400.0]);
        // Erase also lifts an exclusion.
        let ex = rect(ZoneMode::Exclude, 0.0, 0.0, 800.0, 600.0);
        let lift = around(ZoneMode::Erase, &[300.0, 300.0]);
        assert_eq!(marker_xs(&img, &p, &[ex, lift]), vec![300.0]);
    }

    #[test]
    fn zones_outside_the_crop_region_do_not_count_as_includes() {
        let img = four_markers();
        let mut p = project(AxisScale::Linear, &[]);
        p.crop = Some(CropRegion::new(120.0, 150.0, 400.0, 300.0).unwrap());
        let elsewhere = [rect(ZoneMode::Include, 600.0, 100.0, 80.0, 80.0)];
        // The only include is off the Crop region: the whole Crop region is searched.
        assert_eq!(
            marker_xs(&img, &p, &elsewhere),
            vec![200.0, 300.0, 400.0, 500.0]
        );
    }

    #[test]
    fn a_line_stays_inside_its_include_zone() {
        let img = wave_image();
        let p = project(AxisScale::Linear, &[]);
        let settings = (ColourMetric::DeltaE, DEFAULT_DELTA_E_TOLERANCE);
        let zone = [rect(ZoneMode::Include, 300.0, 0.0, 200.0, 600.0)];
        let r = auto_trace_with_zones(&img, &p, RED, TraceKind::Line, Some(9), settings, &zone)
            .unwrap();
        assert_eq!(r.points.len(), 9);
        for pt in &r.points {
            assert!((299.0..=501.0).contains(&pt.px), "{pt:?}");
            near(pt.py, wave_y(pt.px), 1.0, "py");
        }
        near(r.points[0].px, 300.0, 1.5, "first");
        near(r.points[8].px, 500.0, 1.5, "last");
        // An exclusion cutting the line in two long pieces keeps the longer one.
        let cut = [rect(ZoneMode::Exclude, 560.0, 0.0, 200.0, 600.0)];
        let r =
            auto_trace_with_zones(&img, &p, RED, TraceKind::Line, Some(9), settings, &cut).unwrap();
        assert!(r.points.iter().all(|pt| pt.px <= 560.0), "{r:?}");
    }
}
