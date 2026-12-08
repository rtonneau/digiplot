//! Axis detection: the plot frame's axis lines and their tick marks, found by pixels.
//!
//! The point is to let a Calibration point be placed on a tick pixel instead of a guess; the
//! values still come from the tick labels, which are read by the user or the agent. Detection
//! returns candidates and never sets the Calibration.
//!
//! The method is deliberately plain. A pixel is dark when its luminance (over white, so a
//! transparent pixel is white) is under [`DARK_LUMINANCE`] and it is near-neutral (its channels
//! differ by at most `MAX_NEUTRAL_SPREAD`): black and dark grey strokes pass, light grey gridlines
//! do not, and neither does a dark coloured curve (a dark green or navy line), which would
//! otherwise pass for an axis and cut the auto-trace search area. A row (or column) is a line candidate when its longest dark run, gaps of
//! up to two pixels bridged, is long enough; adjacent such rows form a band, the thickness of the
//! line. The x axis is the longest band in the lower half of the region (the lowest if several
//! tie, as in a box frame) and the y axis the longest in the left half (the leftmost). A top or
//! right frame line is reported when a similar band spans the same extent on the other side.
//!
//! Ticks are short dark runs (4 to 40 pixels) leaving the axis band at right angles, inside or
//! outside, 8 pixels wide at most; a column whose dark run is longer than a tick on either side
//! is a stroke crossing the axis (a curve, the other axis) and is not a tick. The ticks of a plot
//! point the same way (inside, outside or both), so a kind with fewer than half the commonest
//! kind's count is dropped: a curve's short overshoot is not mistaken for a tick. A tick that coincides with the other axis (the origin
//! of a plot with both axes at zero) is a long stroke too, so it is not reported.
//!
//! Real figures are best cropped to the plot first (the Crop region): the axis is looked for
//! in the lower and left halves of the searched region.
//!
//! All positions are `f64` pixels in the full source image, y down. A line one pixel thick on
//! pixel row 100 has position 100.5, the centre of that pixel, like the grid of the Agent view
//! names the left edge of a pixel.

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::project::CropRegion;

/// A pixel is dark when its luminance over white is under this (0 black, 255 white).
pub const DARK_LUMINANCE: f64 = 160.0;
/// Most spread between a pixel's channels (over white) for it to count as an axis pixel: axes
/// are black or grey, while a dark coloured stroke (a green or navy curve) is a curve.
const MAX_NEUTRAL_SPREAD: f64 = 60.0;
/// Shortest axis line, in pixels, whatever the region size.
const MIN_LINE_PX: usize = 20;
/// Shortest axis line, as a share of the region side it runs along.
const MIN_LINE_SHARE: f64 = 0.25;
/// Gap in a line (a crossing stroke of another colour, antialiasing) that is bridged.
const LINE_GAP: usize = 2;
/// Thickest band that is a line; thicker is a filled shape.
const MAX_LINE_THICKNESS: usize = 12;
/// Shortest and longest tick, in pixels perpendicular to the axis.
const MIN_TICK: usize = 4;
const MAX_TICK: usize = 40;
/// Widest tick, in pixels along the axis.
const MAX_TICK_WIDTH: usize = 8;
/// Two ticks closer than this (centres, pixels) are one: a tick crossing the axis seen from both sides.
const MERGE_DISTANCE: f64 = 2.0;
/// A frame line opposite an axis must be at least this share of the axis' length.
const FRAME_LENGTH_SHARE: f64 = 0.8;

/// One detected line: where it is and how far it runs.
///
/// For the x axis and the top frame line it is horizontal: `position` is its y, `start` and
/// `end` are x. For the y axis and the right frame line it is vertical: `position` is its x,
/// `start` and `end` are y.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxisLine {
    /// Centre of the line across its thickness, in full-image pixels.
    pub position: f64,
    /// How many pixels thick the dark band is.
    pub thickness: f64,
    /// Where the line starts along its length (left or top edge).
    pub start: f64,
    /// Where the line ends along its length (right or bottom edge).
    pub end: f64,
}

/// The result of [`detect_axes`]: candidates, any of which may be missing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectedAxes {
    /// The part of the image searched (the Crop region clamped to the image, else all of it).
    pub region: CropRegion,
    /// The x axis line: the longest dark horizontal run in the lower half.
    pub x_axis: Option<AxisLine>,
    /// The y axis line: the longest dark vertical run in the left half.
    pub y_axis: Option<AxisLine>,
    /// The top frame line, when the plot has a full box.
    pub top_frame: Option<AxisLine>,
    /// The right frame line, when the plot has a full box.
    pub right_frame: Option<AxisLine>,
    /// Pixel x of each tick on the x axis, ascending.
    pub x_ticks: Vec<f64>,
    /// Pixel y of each tick on the y axis, ascending (top to bottom).
    pub y_ticks: Vec<f64>,
}

impl DetectedAxes {
    /// The rectangle between the axis lines' centres, when both axes were found: from the y
    /// axis to the right frame line (else the x axis' end), from the top frame line (else the
    /// y axis' start) to the x axis. Callers that trace curves should keep clear of the lines
    /// themselves, `thickness / 2` plus a margin.
    pub fn plot_area(&self) -> Option<CropRegion> {
        let (x_axis, y_axis) = (self.x_axis?, self.y_axis?);
        let left = y_axis.position;
        let bottom = x_axis.position;
        let right = self.right_frame.map_or(x_axis.end, |l| l.position);
        let top = self.top_frame.map_or(y_axis.start, |l| l.position);
        CropRegion::new(left, top, right - left, bottom - top).ok()
    }

    /// The x tick nearest to pixel `x` within `radius` pixels.
    pub fn nearest_x_tick(&self, x: f64, radius: f64) -> Option<f64> {
        nearest_tick(&self.x_ticks, x, radius)
    }

    /// The y tick nearest to pixel `y` within `radius` pixels.
    pub fn nearest_y_tick(&self, y: f64, radius: f64) -> Option<f64> {
        nearest_tick(&self.y_ticks, y, radius)
    }
}

/// The tick of `ticks` nearest to `at`, if it lies within `radius` (inclusive). The lower one wins a tie.
/// `None` for an empty list, a negative or NaN radius or a NaN `at`.
pub fn nearest_tick(ticks: &[f64], at: f64, radius: f64) -> Option<f64> {
    if at.is_nan() || radius.is_nan() || radius < 0.0 {
        return None;
    }
    ticks
        .iter()
        .copied()
        .filter(|t| t.is_finite() && (t - at).abs() <= radius)
        .min_by(|a, b| {
            (a - at)
                .abs()
                .total_cmp(&(b - at).abs())
                .then(a.total_cmp(b))
        })
}

/// Find the axis lines and ticks in `image`, inside `region` (pass the Project's Crop region)
/// or all of it. A blank image, or a region outside the image, gives no lines and no ticks.
pub fn detect_axes(image: &RgbaImage, region: Option<CropRegion>) -> DetectedAxes {
    let (x0, y0, w, h) = match region {
        Some(r) => clamp_region(r, image.width(), image.height()).unwrap_or((0, 0, 0, 0)),
        None => (0, 0, image.width(), image.height()),
    };
    let searched = CropRegion {
        x: f64::from(x0),
        y: f64::from(y0),
        width: f64::from(w),
        height: f64::from(h),
    };
    let mut found = DetectedAxes {
        region: searched,
        x_axis: None,
        y_axis: None,
        top_frame: None,
        right_frame: None,
        x_ticks: Vec::new(),
        y_ticks: Vec::new(),
    };
    if w == 0 || h == 0 {
        return found;
    }

    let rows = Mask::from_image(image, x0, y0, w, h);
    let cols = rows.transposed();
    let (ox, oy) = (f64::from(x0), f64::from(y0));

    // Horizontal lines: the x axis at the bottom, the top frame line opposite.
    let hbands = bands(&rows);
    if let Some(axis) = main_line(&hbands, rows.h, true) {
        found.x_axis = Some(axis.line(oy, ox));
        found.x_ticks = ticks(&rows, &axis).iter().map(|t| t + ox).collect();
        found.top_frame = opposite_line(&hbands, &axis, true).map(|b| b.line(oy, ox));
    }
    // Vertical lines, on the transposed mask: the y axis at the left, the right frame line opposite.
    let vbands = bands(&cols);
    if let Some(axis) = main_line(&vbands, cols.h, false) {
        found.y_axis = Some(axis.line(ox, oy));
        found.y_ticks = ticks(&cols, &axis).iter().map(|t| t + oy).collect();
        found.right_frame = opposite_line(&vbands, &axis, false).map(|b| b.line(ox, oy));
    }
    found
}

/// Rounded outwards and clamped to the image, like the Agent view's region.
fn clamp_region(r: CropRegion, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let lim = |v: f64, max: u32| v.clamp(0.0, f64::from(max)) as u32;
    let x0 = lim(r.x.floor(), width);
    let y0 = lim(r.y.floor(), height);
    let x1 = lim((r.x + r.width).ceil(), width);
    let y1 = lim((r.y + r.height).ceil(), height);
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// Which pixels of the searched region are dark, row by row.
struct Mask {
    w: usize,
    h: usize,
    dark: Vec<bool>,
}

impl Mask {
    fn from_image(image: &RgbaImage, x0: u32, y0: u32, w: u32, h: u32) -> Self {
        let mut dark = Vec::with_capacity(w as usize * h as usize);
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                let [r, g, b, a] = image.get_pixel(x, y).0;
                let luma = 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
                // Over white: a transparent pixel is white.
                let shown = 255.0 - f64::from(a) / 255.0 * (255.0 - luma);
                let over_white =
                    [r, g, b].map(|c| 255.0 - f64::from(a) / 255.0 * (255.0 - f64::from(c)));
                let spread = over_white.iter().copied().fold(f64::MIN, f64::max)
                    - over_white.iter().copied().fold(f64::MAX, f64::min);
                dark.push(shown < DARK_LUMINANCE && spread <= MAX_NEUTRAL_SPREAD);
            }
        }
        Self {
            w: w as usize,
            h: h as usize,
            dark,
        }
    }

    fn get(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.w + x]
    }

    /// Rows become columns, so the code for horizontal lines also finds vertical ones.
    fn transposed(&self) -> Self {
        let mut dark = Vec::with_capacity(self.dark.len());
        for x in 0..self.w {
            for y in 0..self.h {
                dark.push(self.get(x, y));
            }
        }
        Self {
            w: self.h,
            h: self.w,
            dark,
        }
    }
}

/// A horizontal line in mask coordinates: rows `lo..=hi`, columns `start..=end`.
#[derive(Debug, Clone, Copy)]
struct Band {
    lo: usize,
    hi: usize,
    start: usize,
    end: usize,
}

impl Band {
    fn len(&self) -> usize {
        self.end - self.start + 1
    }

    fn centre(&self) -> f64 {
        (self.lo + self.hi + 1) as f64 / 2.0
    }

    /// As an [`AxisLine`] in full-image pixels, given the offsets of the region across and along the line.
    fn line(&self, across: f64, along: f64) -> AxisLine {
        AxisLine {
            position: self.centre() + across,
            thickness: (self.hi - self.lo + 1) as f64,
            start: self.start as f64 + along,
            end: (self.end + 1) as f64 + along,
        }
    }
}

/// The longest run of dark pixels among `n`, bridging gaps of up to `max_gap`: (first, last).
fn longest_run(n: usize, max_gap: usize, dark: impl Fn(usize) -> bool) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    let mut cur: Option<(usize, usize)> = None;
    for i in 0..n {
        if dark(i) {
            let start = match cur {
                Some((s, e)) if i - e <= max_gap + 1 => s,
                _ => i,
            };
            cur = Some((start, i));
            if best.is_none_or(|(s, e)| i - start > e - s) {
                best = cur;
            }
        }
    }
    best
}

/// Every horizontal line candidate of the mask: runs of rows with a long dark run.
fn bands(m: &Mask) -> Vec<Band> {
    let min_len = MIN_LINE_PX.max((m.w as f64 * MIN_LINE_SHARE) as usize);
    let mut out = Vec::new();
    let mut cur: Option<Band> = None;
    let mut close = |band: Option<Band>| {
        if let Some(b) = band
            && b.hi - b.lo < MAX_LINE_THICKNESS
        {
            out.push(b);
        }
    };
    for y in 0..m.h {
        let run =
            longest_run(m.w, LINE_GAP, |x| m.get(x, y)).filter(|&(s, e)| e - s + 1 >= min_len);
        match (run, &mut cur) {
            (Some((s, e)), Some(b)) => {
                b.hi = y;
                if e - s > b.end - b.start {
                    b.start = s;
                    b.end = e;
                }
            }
            (Some((s, e)), None) => {
                cur = Some(Band {
                    lo: y,
                    hi: y,
                    start: s,
                    end: e,
                });
            }
            (None, _) => close(cur.take()),
        }
    }
    close(cur);
    out
}

/// The axis line: the longest band in the far half (`far`: the lower half or the right) or the
/// near half of `size` rows; among bands about as long, the outermost on that side.
fn main_line(bands: &[Band], size: usize, far: bool) -> Option<Band> {
    let half = size as f64 / 2.0;
    let side: Vec<&Band> = bands
        .iter()
        .filter(|b| (b.centre() >= half) == far)
        .collect();
    let longest = side.iter().map(|b| b.len()).max()?;
    let tolerance = 3.max((longest as f64 * 0.02) as usize);
    let close = side.into_iter().filter(|b| b.len() + tolerance >= longest);
    let outermost = if far {
        close.max_by(|a, b| a.centre().total_cmp(&b.centre()))
    } else {
        close.min_by(|a, b| a.centre().total_cmp(&b.centre()))
    };
    outermost.copied()
}

/// The frame line facing `axis`: on its other side, nearly as long and spanning the same
/// extent. The longest wins, the outermost among equals.
fn opposite_line(bands: &[Band], axis: &Band, far: bool) -> Option<Band> {
    let slack = 4.max((axis.len() as f64 * 0.05) as usize);
    let min_len = axis.len() as f64 * FRAME_LENGTH_SHARE;
    bands
        .iter()
        .filter(|b| {
            let across = if far {
                b.centre() < axis.centre()
            } else {
                b.centre() > axis.centre()
            };
            across
                && b.len() as f64 >= min_len
                && b.start.abs_diff(axis.start) <= slack
                && b.end.abs_diff(axis.end) <= slack
        })
        .max_by(|a, b| {
            let outer = if far {
                b.centre().total_cmp(&a.centre())
            } else {
                a.centre().total_cmp(&b.centre())
            };
            a.len().cmp(&b.len()).then(outer)
        })
        .copied()
}

/// Dark pixels in a row, counted up to `cap`, from `first` going on (`step` +1) or back (-1).
fn run_from(m: &Mask, x: usize, first: Option<usize>, down: bool, cap: usize) -> usize {
    let Some(mut y) = first else { return 0 };
    let mut n = 0;
    while n < cap && m.get(x, y) {
        n += 1;
        if down {
            if y + 1 >= m.h {
                break;
            }
            y += 1;
        } else {
            if y == 0 {
                break;
            }
            y -= 1;
        }
    }
    n
}

/// Tick centres along a horizontal axis band, in mask columns, ascending.
fn ticks(m: &Mask, axis: &Band) -> Vec<f64> {
    // Per side of the band (below, above): which columns have a tick-long run leaving it.
    let mut below = Vec::new();
    let mut above = Vec::new();
    for x in axis.start..=axis.end {
        let first_below = (axis.hi + 1 < m.h).then_some(axis.hi + 1);
        let first_above = axis.lo.checked_sub(1);
        let b = run_from(m, x, first_below, true, MAX_TICK + 1);
        let a = run_from(m, x, first_above, false, MAX_TICK + 1);
        // A longer run on either side is a stroke through the axis, not a tick.
        let through = a > MAX_TICK || b > MAX_TICK;
        below.push(!through && b >= MIN_TICK);
        above.push(!through && a >= MIN_TICK);
    }
    let below = groups(&below, axis.start);
    let above = groups(&above, axis.start);

    // A tick crossing the axis is seen from both sides: one tick.
    let mut all: Vec<(f64, bool, bool)> = below
        .into_iter()
        .map(|c| (c, true, false))
        .chain(above.into_iter().map(|c| (c, false, true)))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, usize, bool, bool)> = Vec::new();
    for (c, below, above) in all {
        match merged.last_mut() {
            Some((sum, n, b, a)) if c - *sum / *n as f64 <= MERGE_DISTANCE => {
                *sum += c;
                *n += 1;
                *b |= below;
                *a |= above;
            }
            _ => merged.push((c, 1, below, above)),
        }
    }

    // The ticks of a plot all point the same way: below, above or both. A kind with fewer than
    // half the commonest one's count is strokes crossing or ending near the axis, not ticks.
    let kind = |below: bool, above: bool| usize::from(below) + 2 * usize::from(above) - 1;
    let mut count = [0_usize; 3];
    for &(_, _, b, a) in &merged {
        count[kind(b, a)] += 1;
    }
    let most = count.into_iter().max().unwrap_or(0);
    merged
        .into_iter()
        .filter(|&(_, _, b, a)| count[kind(b, a)] * 2 >= most)
        .map(|(sum, n, _, _)| sum / n as f64)
        .collect()
}

/// Centres of the runs of `true` that are no wider than a tick, `offset` being the first column.
fn groups(flags: &[bool], offset: usize) -> Vec<f64> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        if !flags[i] {
            i += 1;
            continue;
        }
        let first = i;
        while i < flags.len() && flags[i] {
            i += 1;
        }
        if i - first <= MAX_TICK_WIDTH {
            out.push((first + i) as f64 / 2.0 + offset as f64);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, imageops};

    const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);
    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);

    /// Fill the pixels x0..x1 by y0..y1 (end exclusive); parts outside the image are skipped.
    fn rect(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgba<u8>) {
        for y in y0.max(0)..y1.min(img.height() as i32) {
            for x in x0.max(0)..x1.min(img.width() as i32) {
                img.put_pixel(x as u32, y as u32, c);
            }
        }
    }

    /// A thick line from (xa, ya) to (xb, yb), by stamping squares along it.
    fn stroke(img: &mut RgbaImage, a: (f64, f64), b: (f64, f64), width: i32, c: Rgba<u8>) {
        let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2.0) as i32 + 1;
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps);
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let (x, y) = (x.round() as i32, y.round() as i32);
            rect(img, x, y, x + width, y + width, c);
        }
    }

    /// Which way ticks point.
    #[derive(Clone, Copy)]
    enum Side {
        Inward,
        Outward,
        Both,
    }

    /// A synthetic 800x600 plot: x axis on pixel rows 500-501 from column 100 to 700, y axis on
    /// columns 100-101 from row 100 to 501, 1 pixel ticks (position, length) at pixel columns /
    /// rows, optionally with a box frame.
    struct Plot {
        xs: Vec<(i32, i32)>,
        ys: Vec<(i32, i32)>,
        side: Side,
        box_frame: bool,
    }

    impl Plot {
        fn new(xs: &[i32], ys: &[i32], side: Side) -> Self {
            Self {
                xs: xs.iter().map(|&x| (x, 8)).collect(),
                ys: ys.iter().map(|&y| (y, 8)).collect(),
                side,
                box_frame: false,
            }
        }

        fn draw(&self) -> RgbaImage {
            let mut img = RgbaImage::from_pixel(800, 600, WHITE);
            rect(&mut img, 100, 500, 701, 502, BLACK); // x axis, rows 500-501
            rect(&mut img, 100, 100, 102, 502, BLACK); // y axis, columns 100-101
            if self.box_frame {
                rect(&mut img, 100, 100, 701, 102, BLACK); // top
                rect(&mut img, 699, 100, 701, 502, BLACK); // right
            }
            for &(x, len) in &self.xs {
                let (up, down) = match self.side {
                    Side::Inward => (len, 0),
                    Side::Outward => (0, len),
                    Side::Both => (len, len),
                };
                rect(&mut img, x, 500 - up, x + 1, 502 + down, BLACK);
            }
            for &(y, len) in &self.ys {
                let (right, left) = match self.side {
                    Side::Inward => (len, 0),
                    Side::Outward => (0, len),
                    Side::Both => (len, len),
                };
                rect(&mut img, 100 - left, y, 102 + right, y + 1, BLACK);
            }
            img
        }
    }

    fn assert_ticks(found: &[f64], expected: &[i32], tolerance: f64) {
        let expected: Vec<f64> = expected.iter().map(|&p| f64::from(p) + 0.5).collect();
        assert_eq!(
            found.len(),
            expected.len(),
            "ticks {found:?} vs {expected:?}"
        );
        for (f, e) in found.iter().zip(&expected) {
            assert!(
                (f - e).abs() <= tolerance,
                "tick {f} not at {e} in {found:?}"
            );
        }
    }

    fn assert_near(a: f64, b: f64, what: &str) {
        assert!((a - b).abs() <= 1.0, "{what}: {a} is not near {b}");
    }

    fn check_axes(d: &DetectedAxes) {
        let x = d.x_axis.expect("x axis");
        assert_near(x.position, 501.0, "x axis row");
        assert_near(x.thickness, 2.0, "x axis thickness");
        assert_near(x.start, 100.0, "x axis start");
        assert_near(x.end, 701.0, "x axis end");
        let y = d.y_axis.expect("y axis");
        assert_near(y.position, 101.0, "y axis column");
        assert_near(y.start, 100.0, "y axis start");
        assert_near(y.end, 502.0, "y axis end");
    }

    const LINEAR_X: [i32; 6] = [200, 300, 400, 500, 600, 680];
    const LINEAR_Y: [i32; 4] = [150, 250, 350, 450];

    #[test]
    fn linear_ticks_in_every_direction() {
        for side in [Side::Outward, Side::Inward, Side::Both] {
            let img = Plot::new(&LINEAR_X, &LINEAR_Y, side).draw();
            let d = detect_axes(&img, None);
            check_axes(&d);
            assert_ticks(&d.x_ticks, &LINEAR_X, 0.6);
            assert_ticks(&d.y_ticks, &LINEAR_Y, 0.6);
            assert_eq!(d.top_frame, None);
            assert_eq!(d.right_frame, None);
        }
    }

    #[test]
    fn log_spacing_with_minor_ticks() {
        // Three decades over 450 px from column 130: majors (8 px) at decades, minors (5 px).
        let mut xs = Vec::new();
        let mut expected = Vec::new();
        for decade in 0..3 {
            for m in 1..=9 {
                let v = f64::from(m) * 10f64.powi(decade);
                let x = 130 + (150.0 * v.log10()).round() as i32;
                xs.push((x, if m == 1 { 8 } else { 5 }));
                expected.push(x);
            }
        }
        xs.push((580, 8));
        expected.push(580);
        for side in [Side::Outward, Side::Inward] {
            let mut plot = Plot::new(&[], &LINEAR_Y, side);
            plot.xs = xs.clone();
            let d = detect_axes(&plot.draw(), None);
            check_axes(&d);
            assert_ticks(&d.x_ticks, &expected, 0.6);
            assert_ticks(&d.y_ticks, &LINEAR_Y, 0.6);
        }
    }

    #[test]
    fn log_y_axis_ticks_are_uneven_and_sorted() {
        let ys: Vec<i32> = (1..=9)
            .map(|m| 480 - (120.0 * f64::from(m).log10()).round() as i32)
            .collect();
        let mut sorted = ys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        let d = detect_axes(&Plot::new(&LINEAR_X, &ys, Side::Outward).draw(), None);
        assert_ticks(&d.y_ticks, &sorted, 0.6);
        assert!(d.y_ticks.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn slight_blur_still_finds_everything() {
        for side in [Side::Outward, Side::Inward] {
            let img = Plot::new(&LINEAR_X, &LINEAR_Y, side).draw();
            let blurred = imageops::blur(&img, 0.7);
            let d = detect_axes(&blurred, None);
            check_axes(&d);
            assert_ticks(&d.x_ticks, &LINEAR_X, 1.0);
            assert_ticks(&d.y_ticks, &LINEAR_Y, 1.0);
        }
    }

    #[test]
    fn half_pixel_antialiasing_is_one_tick() {
        // A tick straddling two pixel columns at 50% grey each, and a line on two half rows.
        let grey = Rgba([120, 120, 120, 255]);
        let mut img = RgbaImage::from_pixel(400, 300, WHITE);
        rect(&mut img, 50, 250, 351, 251, grey);
        rect(&mut img, 50, 251, 351, 252, grey);
        rect(&mut img, 50, 40, 51, 252, grey);
        rect(&mut img, 200, 252, 202, 262, grey);
        let d = detect_axes(&img, None);
        assert_near(d.x_axis.expect("axis").position, 251.0, "row");
        assert_eq!(d.x_ticks.len(), 1);
        assert_near(d.x_ticks[0], 201.0, "tick");
    }

    #[test]
    fn a_curve_crossing_the_axes_adds_no_tick() {
        let red = Rgba([220, 20, 20, 255]);
        for side in [Side::Outward, Side::Inward] {
            let mut img = Plot::new(&LINEAR_X, &LINEAR_Y, side).draw();
            // Crosses the x axis at about column 350 and goes a few pixels below it,
            // crosses the y axis near row 300 and goes a few pixels left of it.
            stroke(&mut img, (330.0, 560.0), (352.0, 400.0), 2, red);
            stroke(&mut img, (352.0, 400.0), (352.0, 508.0), 2, red);
            stroke(&mut img, (90.0, 306.0), (260.0, 290.0), 2, red);
            stroke(&mut img, (352.0, 400.0), (560.0, 200.0), 2, red);
            // A steep stroke ending a few pixels past the axis on the outer side.
            stroke(&mut img, (455.0, 300.0), (455.0, 510.0), 2, red);
            let d = detect_axes(&img, None);
            check_axes(&d);
            let mut xs = LINEAR_X.to_vec();
            xs.sort_unstable();
            assert_ticks(&d.x_ticks, &xs, 0.6);
            assert_ticks(&d.y_ticks, &LINEAR_Y, 0.6);
        }
    }

    #[test]
    fn light_gridlines_are_not_axes_or_ticks() {
        let mut img = Plot::new(&LINEAR_X, &LINEAR_Y, Side::Outward).draw();
        let grid = Rgba([215, 215, 215, 255]);
        for &x in &LINEAR_X {
            rect(&mut img, x, 102, x + 1, 500, grid);
        }
        for &y in &LINEAR_Y {
            rect(&mut img, 102, y, 699, y + 1, grid);
        }
        let d = detect_axes(&img, None);
        check_axes(&d);
        assert_ticks(&d.x_ticks, &LINEAR_X, 0.6);
        assert_ticks(&d.y_ticks, &LINEAR_Y, 0.6);
        assert_eq!(d.top_frame, None);
        assert_eq!(d.right_frame, None);
    }

    #[test]
    fn a_dark_coloured_curve_is_not_an_axis() {
        // A light-grey frame (too light to be an axis) around a dark-green pulse: a long
        // vertical rise and a long flat baseline, which must not pass for the y and x axes.
        let mut img = RgbaImage::from_pixel(500, 400, WHITE);
        let frame = Rgba([180, 180, 180, 255]);
        rect(&mut img, 80, 30, 81, 317, frame);
        rect(&mut img, 80, 316, 481, 317, frame);
        let green = Rgba([8, 119, 11, 255]);
        rect(&mut img, 100, 50, 103, 295, green);
        rect(&mut img, 100, 50, 190, 53, green);
        rect(&mut img, 190, 50, 193, 295, green);
        rect(&mut img, 190, 292, 460, 295, green);
        let d = detect_axes(&img, None);
        assert_eq!(d.x_axis, None);
        assert_eq!(d.y_axis, None);
        // The same shapes in black are axes.
        let mut black = img;
        for p in black.pixels_mut() {
            if *p == green {
                *p = BLACK;
            }
        }
        let d = detect_axes(&black, None);
        assert!(d.x_axis.is_some() && d.y_axis.is_some());
    }

    #[test]
    fn box_frame_finds_the_bottom_and_left_as_axes() {
        let mut plot = Plot::new(&LINEAR_X, &LINEAR_Y, Side::Inward);
        plot.box_frame = true;
        let d = detect_axes(&plot.draw(), None);
        check_axes(&d);
        let top = d.top_frame.expect("top frame");
        assert_near(top.position, 101.0, "top frame row");
        let right = d.right_frame.expect("right frame");
        assert_near(right.position, 700.0, "right frame column");
        assert_ticks(&d.x_ticks, &LINEAR_X, 0.6);
        assert_ticks(&d.y_ticks, &LINEAR_Y, 0.6);

        let area = d.plot_area().expect("plot area");
        assert_near(area.x, 101.0, "area left");
        assert_near(area.y, 101.0, "area top");
        assert_near(area.x + area.width, 700.0, "area right");
        assert_near(area.y + area.height, 501.0, "area bottom");
    }

    #[test]
    fn plot_area_without_a_box_runs_to_the_axis_ends() {
        let d = detect_axes(&Plot::new(&LINEAR_X, &LINEAR_Y, Side::Outward).draw(), None);
        let area = d.plot_area().expect("plot area");
        assert_near(area.x, 101.0, "left");
        assert_near(area.y, 100.0, "top");
        assert_near(area.x + area.width, 701.0, "right");
        assert_near(area.y + area.height, 501.0, "bottom");
    }

    #[test]
    fn blank_images_have_no_axes() {
        for img in [
            RgbaImage::from_pixel(300, 200, WHITE),
            RgbaImage::from_pixel(300, 200, Rgba([0, 0, 0, 0])),
            RgbaImage::new(0, 0),
            RgbaImage::new(1, 1),
        ] {
            let d = detect_axes(&img, None);
            assert_eq!(d.x_axis, None);
            assert_eq!(d.y_axis, None);
            assert!(d.x_ticks.is_empty() && d.y_ticks.is_empty());
            assert_eq!(d.plot_area(), None);
        }
        // Text-like noise is not a line either.
        let mut img = RgbaImage::from_pixel(300, 200, WHITE);
        for x in (10..290).step_by(6) {
            rect(&mut img, x, 100, x + 3, 104, BLACK);
        }
        assert_eq!(detect_axes(&img, None).x_axis, None);
    }

    #[test]
    fn a_solid_dark_image_is_no_axis() {
        let d = detect_axes(&RgbaImage::from_pixel(200, 200, BLACK), None);
        assert_eq!(d.x_axis, None);
        assert_eq!(d.y_axis, None);
    }

    #[test]
    fn region_outside_the_image_is_empty() {
        let img = Plot::new(&LINEAR_X, &LINEAR_Y, Side::Outward).draw();
        let far = CropRegion::new(5000.0, 5000.0, 100.0, 100.0).unwrap();
        let d = detect_axes(&img, Some(far));
        assert_eq!(d.x_axis, None);
        assert_eq!(d.y_axis, None);
    }

    #[test]
    fn crop_region_limits_the_search_and_keeps_full_image_coordinates() {
        // The plot sits at an offset in a larger page, with a longer rule below it.
        let plot = Plot::new(&LINEAR_X, &LINEAR_Y, Side::Outward).draw();
        let mut page = RgbaImage::from_pixel(1000, 900, WHITE);
        imageops::replace(&mut page, &plot, 150, 40);
        rect(&mut page, 20, 780, 980, 783, BLACK);

        let uncropped = detect_axes(&page, None);
        assert_near(uncropped.x_axis.expect("rule").position, 781.5, "decoy");

        let crop = CropRegion::new(130.0, 20.0, 760.0, 560.0).unwrap();
        let d = detect_axes(&page, Some(crop));
        assert_eq!(d.region, crop);
        let x = d.x_axis.expect("x axis");
        assert_near(x.position, 541.0, "x axis row");
        assert_near(x.start, 250.0, "x axis start");
        assert_near(d.y_axis.expect("y axis").position, 251.0, "y axis column");
        let shifted_x: Vec<i32> = LINEAR_X.iter().map(|x| x + 150).collect();
        let shifted_y: Vec<i32> = LINEAR_Y.iter().map(|y| y + 40).collect();
        assert_ticks(&d.x_ticks, &shifted_x, 0.6);
        assert_ticks(&d.y_ticks, &shifted_y, 0.6);
    }

    #[test]
    fn crop_region_is_clamped_to_the_image() {
        let img = Plot::new(&LINEAR_X, &LINEAR_Y, Side::Outward).draw();
        let crop = CropRegion::new(-50.0, -50.0, 5000.0, 5000.0).unwrap();
        let d = detect_axes(&img, Some(crop));
        assert_eq!(d.region, CropRegion::new(0.0, 0.0, 800.0, 600.0).unwrap());
        check_axes(&d);
    }

    #[test]
    fn nearest_tick_picks_the_closest_within_the_radius() {
        let ticks = [100.5, 200.5, 300.5];
        assert_eq!(nearest_tick(&ticks, 205.0, 8.0), Some(200.5));
        assert_eq!(nearest_tick(&ticks, 250.0, 60.0), Some(200.5)); // tie: the lower
        assert_eq!(nearest_tick(&ticks, 250.6, 60.0), Some(300.5));
        assert_eq!(nearest_tick(&ticks, 212.0, 8.0), None);
        assert_eq!(nearest_tick(&ticks, 208.5, 8.0), Some(200.5)); // edge of the radius
        assert_eq!(nearest_tick(&[], 10.0, 8.0), None);
        assert_eq!(nearest_tick(&ticks, 200.0, -1.0), None);
        assert_eq!(nearest_tick(&ticks, f64::NAN, 8.0), None);
        assert_eq!(nearest_tick(&ticks, 200.0, f64::NAN), None);
    }

    #[test]
    fn detected_axes_snap_helpers_use_their_own_ticks() {
        let d = detect_axes(&Plot::new(&LINEAR_X, &LINEAR_Y, Side::Outward).draw(), None);
        assert_near(
            d.nearest_x_tick(303.0, 8.0).expect("x tick"),
            300.5,
            "x snap",
        );
        assert_near(
            d.nearest_y_tick(253.0, 8.0).expect("y tick"),
            250.5,
            "y snap",
        );
        assert_eq!(d.nearest_x_tick(350.0, 8.0), None);
    }

    #[test]
    fn the_result_round_trips_as_json() {
        let mut plot = Plot::new(&LINEAR_X, &LINEAR_Y, Side::Outward);
        plot.box_frame = true;
        let d = detect_axes(&plot.draw(), None);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"x_ticks\""), "{json}");
        let back: DetectedAxes = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
    }
}
