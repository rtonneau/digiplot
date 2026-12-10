//! Snap: moving a position onto the centre of the nearest straight horizontal or vertical line
//! of the image (a tick, a gridline, an axis or frame line), or onto the crossing of two such
//! lines, so a Calibration point lands where the user means it. [`snap_to_line`] is cheap enough
//! to call on every pointer move: it reads only a window around the position.
//!
//! The method is deliberately plain, in the spirit of [`crate::axes`]:
//!
//! 1. **Window.** Only the pixels within `reach` of the position are read, where `reach` is four
//!    times the radius, at least [`MIN_REACH`] and at most [`MAX_REACH`] pixels; the radius itself
//!    is capped at [`MAX_RADIUS`]. A line outside the window is ignored, so the cost does not
//!    grow with the image. The window runs beyond the radius so a line's straightness and length
//!    can be judged.
//! 2. **Ink.** The local background is the per-channel median colour of the window (pixels
//!    composited over white, so a transparent pixel is white). A pixel is *ink* when some channel
//!    differs from the background by more than [`INK_DIFFERENCE`] (of 255): a black axis, a
//!    coloured frame and a light grey gridline (RGB 200 on white differs by 55) pass; a pale one
//!    under that (RGB 230 on white, an antialiased hairline) does not.
//! 3. **Runs.** In each pixel row (and, for vertical lines, column) the ink forms *runs*, gaps of
//!    up to [`GAP_BRIDGE`] pixels bridged, so a dashed or dotted line is one run. A run counts
//!    when at least [`MIN_DUTY`] of it is ink. A run of at least [`MIN_RUN`] pixels is a line
//!    piece; a shorter one is a tick piece only when it leaves a long perpendicular line (a
//!    stem of at least [`MIN_STEM`] pixels, an axis) by at least [`MIN_TICK`] pixels.
//! 4. **Bands.** Runs of successive rows that overlap by at least half of the shorter one are
//!    stacked into a band, the thickness of the line. A band is a line when it is at most
//!    [`MAX_THICKNESS`] rows thick: a sloped stroke drifts through the rows and stacks into a
//!    thick band, so a stroke drifting 1 pixel per 4 or more is not a line (a locally flat stretch
//!    of a curve, drifting less, may count), nor is a filled shape. A short blob or a text glyph
//!    has no run of [`MIN_RUN`] pixels and no long stem, so it is not a line either. The line's
//!    position is the centre of its band across its thickness: a line one pixel thick on pixel
//!    row 100 is at 100.5, the centre of that pixel, like in [`crate::axes`].
//! 5. **Choice.** A line is a candidate when its distance to the position is within the radius:
//!    the distance across it, and along it when the position is beyond its end. When a
//!    horizontal and a vertical candidate cross (each runs through the other's position, give or
//!    take [`CROSS_SLACK`] pixels), the crossing nearest to the position wins and both
//!    coordinates snap. Otherwise the nearest single candidate wins and only the coordinate
//!    across it snaps. Of two parallel lines (a tick beside a gridline) the nearest is taken;
//!    ties go to the lower position, so the result is deterministic.
//!
//! Known limits: a figure's text can show a horizontal run now and then (the top of a row of
//! capitals); a line paler than [`INK_DIFFERENCE`] is not seen; dotted lines with fewer than
//! [`MIN_DUTY`] of their length inked or gaps over [`GAP_BRIDGE`] pixels are not bridged.
//!
//! Positions are `f64` pixels in the full source image, y down, the same convention as
//! [`crate::axes`].

use image::RgbaImage;

/// Largest radius used, in image pixels: a larger one is cut to it, so a pointer move at a low zoom
/// stays cheap.
pub const MAX_RADIUS: f64 = 50.0;
/// The window reaches this many times the radius around the position, at least [`MIN_REACH`]
/// and at most [`MAX_REACH`] pixels.
const REACH_FACTOR: f64 = 4.0;
/// Smallest reach of the window, in pixels.
pub const MIN_REACH: f64 = 40.0;
/// Largest reach of the window, in pixels.
pub const MAX_REACH: f64 = 200.0;
/// A pixel is ink when a channel (over white) differs from the local background by more than this (of 255).
pub const INK_DIFFERENCE: u8 = 30;
/// Gaps in a line (dashes, dots, antialiasing, a crossing stroke) up to this many pixels are bridged.
pub const GAP_BRIDGE: usize = 4;
/// A run needs at least this share of its pixels to be ink (a dotted line is about a third).
pub const MIN_DUTY: f64 = 0.3;
/// Shortest line piece, in pixels, on its own.
pub const MIN_RUN: usize = 20;
/// A tick is a shorter piece leaving a long perpendicular line (a stem) by at least this many pixels.
pub const MIN_TICK: usize = 3;
/// Shortest stem a tick can leave, in pixels.
pub const MIN_STEM: usize = 30;
/// Thickest band that is a line; thicker is a sloped stroke or a filled shape.
pub const MAX_THICKNESS: usize = 6;
/// A horizontal and a vertical line cross when each runs through the other's position, give or
/// take this many pixels.
pub const CROSS_SLACK: f64 = 2.0;

/// The Snap options: which targets the Snap may use, each turned on separately under the Snap
/// setting. Grid is the horizontal and vertical lines and their crossings ([`snap_to_line`]:
/// Calibration and Points); Lines is the centre line of a curve stroke of the Dataset colour and
/// Markers the centre of a Marker symbol of that colour (both Points only, see
/// [`crate::point_snap`]). For a Point, Markers is tried first, then Lines, then Grid.
///
/// The default is Grid on, Lines off, Markers on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapOptions {
    /// Snap onto the lines of the image and their crossings.
    pub grid: bool,
    /// Snap onto the centre line of a curve stroke.
    pub lines: bool,
    /// Snap onto the centre of a Marker symbol.
    pub markers: bool,
}

impl Default for SnapOptions {
    fn default() -> Self {
        SnapOptions {
            grid: true,
            lines: false,
            markers: true,
        }
    }
}

/// What a position snapped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    /// Nothing near: the position is unchanged.
    None,
    /// A vertical line: only x changed.
    Vertical,
    /// A horizontal line: only y changed.
    Horizontal,
    /// A vertical and a horizontal line crossing: both changed.
    Crossing,
}

/// The result of [`snap_to_line`]: the position, snapped or not, and what it snapped to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    /// Pixel x of the position (the line's centre when snapped to a vertical line or a crossing).
    pub x: f64,
    /// Pixel y of the position (the line's centre when snapped to a horizontal line or a crossing).
    pub y: f64,
    /// What it snapped to.
    pub kind: SnapKind,
}

impl Snap {
    /// Whether the position moved onto a line.
    pub fn snapped(&self) -> bool {
        self.kind != SnapKind::None
    }
}

/// Snap the pixel position (`x`, `y`) of `image` onto the nearest horizontal or vertical line
/// within `radius` pixels, or onto a crossing of two; see the module doc for the method.
///
/// With nothing near, a position outside the image by more than `radius`, a NaN or infinite
/// position, or a radius that is zero, negative or NaN, the result is the position unchanged
/// ([`SnapKind::None`]). A radius over [`MAX_RADIUS`] is cut to it.
pub fn snap_to_line(image: &RgbaImage, x: f64, y: f64, radius: f64) -> Snap {
    let unchanged = Snap {
        x,
        y,
        kind: SnapKind::None,
    };
    if !(x.is_finite() && y.is_finite() && radius > 0.0) {
        return unchanged;
    }
    let r = radius.min(MAX_RADIUS);
    let (iw, ih) = (f64::from(image.width()), f64::from(image.height()));
    if iw == 0.0 || ih == 0.0 || x < -r || y < -r || x > iw + r || y > ih + r {
        return unchanged;
    }

    let reach = (REACH_FACTOR * r).ceil().clamp(MIN_REACH, MAX_REACH) as i64;
    let (cx, cy) = (x.floor() as i64, y.floor() as i64);
    let x0 = (cx - reach).max(0);
    let y0 = (cy - reach).max(0);
    let x1 = (cx + reach + 1).min(i64::from(image.width()));
    let y1 = (cy + reach + 1).min(i64::from(image.height()));
    if x1 <= x0 || y1 <= y0 {
        return unchanged;
    }

    let rows = Ink::from_image(
        image,
        x0 as u32,
        y0 as u32,
        (x1 - x0) as usize,
        (y1 - y0) as usize,
    );
    let cols = rows.transposed();
    let (hbands, vbands) = find_bands(&rows, &cols);
    let (ox, oy) = (x0 as f64, y0 as f64);
    let horizontal: Vec<Line> = hbands.iter().map(|b| b.line(oy, ox)).collect();
    let vertical: Vec<Line> = vbands.iter().map(|b| b.line(ox, oy)).collect();
    choose(&horizontal, &vertical, x, y, r).unwrap_or(unchanged)
}

/// The ink of the window, row by row.
struct Ink {
    w: usize,
    h: usize,
    ink: Vec<bool>,
}

impl Ink {
    fn from_image(image: &RgbaImage, x0: u32, y0: u32, w: usize, h: usize) -> Self {
        let mut colours = Vec::with_capacity(w * h);
        let mut hist = [[0u32; 256]; 3];
        for y in y0..y0 + h as u32 {
            for x in x0..x0 + w as u32 {
                let c = over_white(image.get_pixel(x, y).0);
                for (h, v) in hist.iter_mut().zip(c) {
                    h[usize::from(v)] += 1;
                }
                colours.push(c);
            }
        }
        let background = hist.map(|h| median(&h, colours.len()));
        let ink = colours
            .iter()
            .map(|c| {
                c.iter()
                    .zip(background)
                    .any(|(&v, bg)| v.abs_diff(bg) > INK_DIFFERENCE)
            })
            .collect();
        Self { w, h, ink }
    }

    fn get(&self, x: usize, y: usize) -> bool {
        self.ink[y * self.w + x]
    }

    /// Rows become columns, so the code for horizontal lines also finds vertical ones.
    fn transposed(&self) -> Self {
        let mut ink = Vec::with_capacity(self.ink.len());
        for x in 0..self.w {
            for y in 0..self.h {
                ink.push(self.get(x, y));
            }
        }
        Self {
            w: self.h,
            h: self.w,
            ink,
        }
    }
}

/// A pixel's channels composited over white: a transparent pixel is white.
fn over_white([r, g, b, a]: [u8; 4]) -> [u8; 3] {
    let a = u32::from(a);
    [r, g, b].map(|c| (255 - ((255 - u32::from(c)) * a + 127) / 255) as u8)
}

/// The median of the `count` values counted by `hist`.
fn median(hist: &[u32; 256], count: usize) -> u8 {
    let half = (count as u32).div_ceil(2);
    let mut seen = 0;
    for (value, &n) in hist.iter().enumerate() {
        seen += n;
        if seen >= half {
            return value as u8;
        }
    }
    255
}

/// A stretch of ink along one row (or column) of the window, gaps bridged: first and last
/// pixel, and how many of them are ink.
#[derive(Debug, Clone, Copy)]
struct Run {
    start: usize,
    end: usize,
    ink: usize,
}

impl Run {
    fn len(&self) -> usize {
        self.end - self.start + 1
    }

    /// Enough of the run is ink.
    fn dense(&self) -> bool {
        self.ink as f64 >= MIN_DUTY * self.len() as f64
    }
}

/// The runs of the ink along `n` pixels.
fn runs_of(n: usize, ink: impl Fn(usize) -> bool) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut cur: Option<Run> = None;
    for i in (0..n).filter(|&i| ink(i)) {
        cur = match cur {
            Some(r) if i - r.end <= GAP_BRIDGE + 1 => Some(Run {
                end: i,
                ink: r.ink + 1,
                ..r
            }),
            Some(r) => {
                runs.push(r);
                Some(Run {
                    start: i,
                    end: i,
                    ink: 1,
                })
            }
            None => Some(Run {
                start: i,
                end: i,
                ink: 1,
            }),
        };
    }
    runs.extend(cur);
    runs
}

/// A horizontal line in window coordinates: rows `lo..=hi`, columns `start..=end` (the union of
/// its rows' runs). The code works on rows; vertical lines use the transposed window.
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

    /// In full-image pixels, given the offsets of the window across and along the line.
    fn line(&self, across: f64, along: f64) -> Line {
        Line {
            centre: across + (self.lo + self.hi + 1) as f64 / 2.0,
            from: along + self.start as f64,
            to: along + (self.end + 1) as f64,
        }
    }
}

/// Stack the runs of successive rows that overlap by half of the shorter one into bands, and keep
/// the bands that are no thicker than [`MAX_THICKNESS`].
fn stack(rows: &[Vec<Run>]) -> Vec<Band> {
    let mut done = Vec::new();
    let mut open: Vec<(Band, Run)> = Vec::new();
    for (y, runs) in rows.iter().enumerate() {
        let mut taken = vec![false; open.len()];
        let mut next = Vec::with_capacity(runs.len());
        for run in runs {
            let best = open
                .iter()
                .enumerate()
                .filter(|(i, _)| !taken[*i])
                .filter_map(|(i, (_, last))| {
                    let overlap =
                        (run.end.min(last.end) + 1).saturating_sub(run.start.max(last.start));
                    (overlap * 2 >= run.len().min(last.len())).then_some((overlap, i))
                })
                .max();
            match best {
                Some((_, i)) => {
                    taken[i] = true;
                    let mut band = open[i].0;
                    band.hi = y;
                    band.start = band.start.min(run.start);
                    band.end = band.end.max(run.end);
                    next.push((band, *run));
                }
                None => next.push((
                    Band {
                        lo: y,
                        hi: y,
                        start: run.start,
                        end: run.end,
                    },
                    *run,
                )),
            }
        }
        done.extend(
            open.iter()
                .zip(&taken)
                .filter(|(_, taken)| !**taken)
                .map(|((band, _), _)| *band),
        );
        open = next;
    }
    done.extend(open.into_iter().map(|(band, _)| band));
    done.retain(|b| b.hi - b.lo < MAX_THICKNESS);
    done
}

/// The horizontal and the vertical bands of the window: long ones, and ticks leaving a stem.
fn find_bands(rows: &Ink, cols: &Ink) -> (Vec<Band>, Vec<Band>) {
    let hruns = all_runs(rows);
    let vruns = all_runs(cols);
    let mut horizontal = stack(&long_runs(&hruns));
    let mut vertical = stack(&long_runs(&vruns));
    let hstems = stems(&horizontal);
    let vstems = stems(&vertical);
    horizontal.extend(stack(&tick_runs(&hruns, &vstems)));
    vertical.extend(stack(&tick_runs(&vruns, &hstems)));
    (horizontal, vertical)
}

fn all_runs(ink: &Ink) -> Vec<Vec<Run>> {
    (0..ink.h)
        .map(|y| runs_of(ink.w, |x| ink.get(x, y)))
        .collect()
}

/// The runs of at least [`MIN_RUN`] pixels, row by row.
fn long_runs(runs: &[Vec<Run>]) -> Vec<Vec<Run>> {
    runs.iter()
        .map(|row| {
            row.iter()
                .copied()
                .filter(|r| r.len() >= MIN_RUN && r.dense())
                .collect()
        })
        .collect()
}

/// The bands long enough for a tick to leave.
fn stems(bands: &[Band]) -> Vec<Band> {
    bands
        .iter()
        .copied()
        .filter(|b| b.len() >= MIN_STEM)
        .collect()
}

/// The runs shorter than [`MIN_RUN`] that leave a perpendicular stem (given in the same window
/// coordinates, transposed: its `lo..=hi` are the columns of these rows, its `start..=end` the
/// rows) by at least [`MIN_TICK`] pixels, row by row.
fn tick_runs(runs: &[Vec<Run>], stems: &[Band]) -> Vec<Vec<Run>> {
    runs.iter()
        .enumerate()
        .map(|(y, row)| {
            row.iter()
                .copied()
                .filter(|r| r.len() < MIN_RUN && r.dense())
                .filter(|r| {
                    stems.iter().any(|s| {
                        let (rs, re) = (r.start as i64, r.end as i64);
                        let (lo, hi) = (s.lo as i64, s.hi as i64);
                        let leaves = (lo - rs).max(re - hi);
                        (s.start..=s.end).contains(&y)
                            && rs <= hi + 1
                            && re + 1 >= lo
                            && leaves >= MIN_TICK as i64
                    })
                })
                .collect()
        })
        .collect()
}

/// A line in full-image pixels: where it is across its thickness and how far it runs.
#[derive(Debug, Clone, Copy)]
struct Line {
    /// Centre across the thickness.
    centre: f64,
    /// Where it starts and ends along its length (the edges of the pixels).
    from: f64,
    to: f64,
}

impl Line {
    /// Distance from the position (`across` and `along` the line) to the line: across to its
    /// centre, and along beyond its end.
    fn distance(&self, across: f64, along: f64) -> f64 {
        let beyond = (self.from - along).max(along - self.to).max(0.0);
        (self.centre - across).hypot(beyond)
    }

    /// Whether the line runs through `along`, give or take [`CROSS_SLACK`].
    fn runs_through(&self, along: f64) -> bool {
        self.from - CROSS_SLACK <= along && along <= self.to + CROSS_SLACK
    }
}

/// Order candidates by distance, then by position, so equal ones resolve the same way.
fn order(a: &[f64; 2], b: &[f64; 2]) -> std::cmp::Ordering {
    a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
}

/// The snap among the horizontal and vertical lines for the position (`x`, `y`) within `r`:
/// the nearest crossing, else the nearest line.
fn choose(horizontal: &[Line], vertical: &[Line], x: f64, y: f64, r: f64) -> Option<Snap> {
    let near_h: Vec<&Line> = horizontal
        .iter()
        .filter(|l| l.distance(y, x) <= r)
        .collect();
    let near_v: Vec<&Line> = vertical.iter().filter(|l| l.distance(x, y) <= r).collect();

    let crossing = near_h
        .iter()
        .flat_map(|h| near_v.iter().map(move |v| (*h, *v)))
        .filter(|(h, v)| h.runs_through(v.centre) && v.runs_through(h.centre))
        .min_by(|(ha, va), (hb, vb)| {
            let key =
                |h: &Line, v: &Line| [(v.centre - x).hypot(h.centre - y), h.centre + v.centre];
            order(&key(ha, va), &key(hb, vb))
        });
    if let Some((h, v)) = crossing {
        return Some(Snap {
            x: v.centre,
            y: h.centre,
            kind: SnapKind::Crossing,
        });
    }

    let nearest = |lines: &[&Line], across: f64, along: f64| {
        lines
            .iter()
            .map(|l| ([l.distance(across, along), l.centre], l.centre))
            .min_by(|a, b| order(&a.0, &b.0))
    };
    let h = nearest(&near_h, y, x);
    let v = nearest(&near_v, x, y);
    match (h, v) {
        (Some((hk, hc)), Some((vk, vc))) => Some(if order(&hk, &vk).is_le() {
            Snap {
                x,
                y: hc,
                kind: SnapKind::Horizontal,
            }
        } else {
            Snap {
                x: vc,
                y,
                kind: SnapKind::Vertical,
            }
        }),
        (Some((_, hc)), None) => Some(Snap {
            x,
            y: hc,
            kind: SnapKind::Horizontal,
        }),
        (None, Some((_, vc))) => Some(Snap {
            x: vc,
            y,
            kind: SnapKind::Vertical,
        }),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);
    const GRID: Rgba<u8> = Rgba([200, 200, 200, 255]);

    fn blank(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, WHITE)
    }

    /// Fill the pixels x0..x1 by y0..y1 (end exclusive); parts outside the image are skipped.
    fn rect(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgba<u8>) {
        for y in y0.max(0)..y1.min(img.height() as i32) {
            for x in x0.max(0)..x1.min(img.width() as i32) {
                img.put_pixel(x as u32, y as u32, c);
            }
        }
    }

    /// A thick line from `a` to `b`, by stamping squares along it.
    fn stroke(img: &mut RgbaImage, a: (f64, f64), b: (f64, f64), width: i32, c: Rgba<u8>) {
        let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2.0) as i32 + 1;
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps);
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let (x, y) = (x.round() as i32, y.round() as i32);
            rect(img, x, y, x + width, y + width, c);
        }
    }

    /// A horizontal line of `thickness` rows from row `y`, over columns x0..x1.
    fn hline(img: &mut RgbaImage, y: i32, thickness: i32, x0: i32, x1: i32, c: Rgba<u8>) {
        rect(img, x0, y, x1, y + thickness, c);
    }

    /// A vertical line of `thickness` columns from column `x`, over rows y0..y1.
    fn vline(img: &mut RgbaImage, x: i32, thickness: i32, y0: i32, y1: i32, c: Rgba<u8>) {
        rect(img, x, y0, x + thickness, y1, c);
    }

    /// A dashed horizontal line on row `y`: `on` pixels drawn, `off` skipped, over x0..x1.
    fn dashed(img: &mut RgbaImage, y: i32, x0: i32, x1: i32, on: i32, off: i32, c: Rgba<u8>) {
        let mut x = x0;
        while x < x1 {
            rect(img, x, y, (x + on).min(x1), y + 1, c);
            x += on + off;
        }
    }

    fn snap(img: &RgbaImage, x: f64, y: f64) -> Snap {
        snap_to_line(img, x, y, 8.0)
    }

    #[test]
    fn one_pixel_black_horizontal_line_snaps_to_pixel_centre() {
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 20, 380, BLACK);
        let s = snap(&img, 200.3, 103.0);
        assert_eq!(s.kind, SnapKind::Horizontal);
        assert_eq!(s.y, 100.5);
        assert_eq!(s.x, 200.3, "only the coordinate across the line moves");
        assert!(s.snapped());
    }

    #[test]
    fn vertical_line_snaps_x_only() {
        let mut img = blank(400, 300);
        vline(&mut img, 150, 1, 20, 280, BLACK);
        let s = snap(&img, 146.0, 140.7);
        assert_eq!(s.kind, SnapKind::Vertical);
        assert_eq!((s.x, s.y), (150.5, 140.7));
    }

    #[test]
    fn thick_line_snaps_to_the_centre_across_its_thickness() {
        let mut img = blank(400, 300);
        hline(&mut img, 100, 3, 20, 380, BLACK);
        assert_eq!(snap(&img, 200.0, 105.0).y, 101.5);
        let mut img = blank(400, 300);
        vline(&mut img, 150, 2, 20, 280, BLACK);
        assert_eq!(snap(&img, 155.0, 100.0).x, 151.0);
    }

    #[test]
    fn light_grey_gridline_and_coloured_frame_are_found() {
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 20, 380, GRID);
        let s = snap(&img, 200.0, 96.0);
        assert_eq!((s.kind, s.y), (SnapKind::Horizontal, 100.5));

        let mut img = blank(400, 300);
        vline(&mut img, 60, 2, 20, 280, Rgba([30, 60, 200, 255]));
        let s = snap(&img, 64.0, 100.0);
        assert_eq!((s.kind, s.x), (SnapKind::Vertical, 61.0));
    }

    #[test]
    fn a_line_paler_than_the_threshold_is_not_seen() {
        let mut img = blank(400, 300);
        // 255 - 20 = 235: under INK_DIFFERENCE from white.
        hline(&mut img, 100, 1, 20, 380, Rgba([235, 235, 235, 255]));
        assert_eq!(snap(&img, 200.0, 100.0).kind, SnapKind::None);
    }

    #[test]
    fn a_line_on_a_tinted_background_is_found_by_difference_to_it() {
        // A light line on a dark panel is also a line: the background is the window's median.
        let mut img = RgbaImage::from_pixel(400, 300, Rgba([40, 40, 60, 255]));
        hline(&mut img, 100, 1, 20, 380, Rgba([230, 230, 230, 255]));
        let s = snap(&img, 200.0, 103.0);
        assert_eq!((s.kind, s.y), (SnapKind::Horizontal, 100.5));
    }

    #[test]
    fn a_transparent_image_is_blank() {
        let img = RgbaImage::from_pixel(100, 100, Rgba([0, 0, 0, 0]));
        assert_eq!(snap(&img, 50.0, 50.0).kind, SnapKind::None);
    }

    #[test]
    fn crossing_of_two_lines_snaps_both_coordinates() {
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 20, 380, GRID);
        vline(&mut img, 150, 1, 20, 280, GRID);
        let s = snap(&img, 153.0, 104.0);
        assert_eq!(s.kind, SnapKind::Crossing);
        assert_eq!((s.x, s.y), (150.5, 100.5));
    }

    #[test]
    fn crossing_at_the_corner_of_two_axes() {
        // An L: the lines end at each other, as the two axes at the origin do.
        let mut img = blank(400, 300);
        hline(&mut img, 250, 2, 100, 380, BLACK);
        vline(&mut img, 100, 2, 20, 252, BLACK);
        let s = snap(&img, 104.0, 246.0);
        assert_eq!(s.kind, SnapKind::Crossing);
        assert_eq!((s.x, s.y), (101.0, 251.0));
    }

    #[test]
    fn two_lines_that_do_not_cross_snap_to_the_nearer_one_only() {
        // A horizontal line ending 20 px left of a vertical one, cursor between and near both.
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 20, 130, BLACK);
        vline(&mut img, 150, 1, 80, 280, BLACK);
        let s = snap_to_line(&img, 139.0, 104.0, 16.0);
        assert_eq!(s.kind, SnapKind::Horizontal);
        assert_eq!((s.x, s.y), (139.0, 100.5));
        // Nearer the vertical one.
        let s = snap_to_line(&img, 143.0, 104.0, 16.0);
        assert_eq!(s.kind, SnapKind::Vertical);
        assert_eq!((s.x, s.y), (150.5, 104.0));
    }

    #[test]
    fn a_tick_leaving_an_axis_snaps_to_the_crossing() {
        // y axis on columns 100-101, a 6 px tick to the left on row 300.
        let mut img = blank(400, 400);
        vline(&mut img, 100, 2, 100, 400, BLACK);
        hline(&mut img, 300, 1, 94, 100, BLACK);
        let s = snap(&img, 96.0, 303.0);
        assert_eq!(s.kind, SnapKind::Crossing);
        assert_eq!((s.x, s.y), (101.0, 300.5));
        // Well left of the axis, beyond the radius of it, only the tick is near.
        let s = snap_to_line(&img, 94.0, 304.0, 5.0);
        assert_eq!(s.kind, SnapKind::Horizontal);
        assert_eq!(s.y, 300.5);
    }

    #[test]
    fn a_tick_on_an_x_axis_is_a_vertical_line() {
        let mut img = blank(500, 400);
        hline(&mut img, 300, 2, 50, 450, BLACK);
        vline(&mut img, 200, 1, 301, 308, BLACK);
        let s = snap_to_line(&img, 203.0, 306.0, 4.0);
        assert_eq!(s.kind, SnapKind::Vertical);
        assert_eq!((s.x, s.y), (200.5, 306.0));
    }

    #[test]
    fn nearest_of_two_parallel_lines_wins() {
        // A black tick-like line at column 150 and a grey gridline at column 154.
        let mut img = blank(400, 300);
        vline(&mut img, 150, 1, 20, 280, BLACK);
        vline(&mut img, 154, 1, 20, 280, GRID);
        assert_eq!(snap(&img, 151.0, 100.0).x, 150.5);
        assert_eq!(snap(&img, 153.4, 100.0).x, 154.5);
        // Equidistant (152.5 is 2.0 from both centres): the lower position wins, always.
        let s = snap(&img, 152.5, 100.0);
        assert_eq!(s.x, 150.5);
        assert_eq!(snap(&img, 152.5, 100.0), s);
    }

    #[test]
    fn dashed_and_dotted_gridlines_are_found() {
        let mut img = blank(400, 300);
        dashed(&mut img, 100, 20, 380, 6, 3, GRID);
        let s = snap(&img, 200.0, 104.0);
        assert_eq!((s.kind, s.y), (SnapKind::Horizontal, 100.5));

        // Dotted: one pixel on, two off, a third of the line inked.
        let mut img = blank(400, 300);
        dashed(&mut img, 100, 20, 380, 1, 2, BLACK);
        let s = snap(&img, 200.0, 104.0);
        assert_eq!((s.kind, s.y), (SnapKind::Horizontal, 100.5));

        // The longest gap bridged.
        let mut img = blank(400, 300);
        dashed(&mut img, 100, 20, 380, 6, GAP_BRIDGE as i32, GRID);
        assert_eq!(snap(&img, 200.0, 104.0).kind, SnapKind::Horizontal);
    }

    #[test]
    fn dashes_with_gaps_too_long_are_not_a_line() {
        let mut img = blank(400, 300);
        dashed(&mut img, 100, 20, 380, 6, GAP_BRIDGE as i32 + 1, BLACK);
        assert_eq!(snap(&img, 200.0, 104.0).kind, SnapKind::None);
    }

    #[test]
    fn a_short_blob_is_not_a_line() {
        let mut img = blank(400, 300);
        rect(&mut img, 200, 100, 205, 105, BLACK);
        assert_eq!(
            snap(&img, 202.0, 102.0),
            Snap {
                x: 202.0,
                y: 102.0,
                kind: SnapKind::None
            }
        );
        // Even a bar nearly long enough.
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 190, 190 + MIN_RUN as i32 - 1, BLACK);
        assert_eq!(snap(&img, 195.0, 102.0).kind, SnapKind::None);
        // One long enough.
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 190, 190 + MIN_RUN as i32, BLACK);
        assert_eq!(snap(&img, 195.0, 102.0).kind, SnapKind::Horizontal);
    }

    #[test]
    fn a_text_glyph_is_not_a_line() {
        // An "E" of 16 x 16 pixels with 2 px strokes: bars of 10 pixels, a stem under MIN_STEM.
        let mut img = blank(400, 300);
        let (x, y) = (200, 100);
        vline(&mut img, x, 2, y, y + 16, BLACK);
        for dy in [0, 7, 14] {
            hline(&mut img, y + dy, 2, x, x + 10, BLACK);
        }
        for (px, py) in [
            (205.0, 100.0),
            (205.0, 108.0),
            (200.0, 110.0),
            (205.0, 115.0),
        ] {
            assert_eq!(snap(&img, px, py).kind, SnapKind::None, "at {px},{py}");
        }
    }

    #[test]
    fn a_short_segment_far_from_a_stem_is_not_a_tick() {
        let mut img = blank(400, 400);
        vline(&mut img, 100, 2, 100, 400, BLACK);
        hline(&mut img, 300, 1, 120, 126, BLACK);
        assert_eq!(snap(&img, 123.0, 302.0).kind, SnapKind::None);
    }

    #[test]
    fn a_sloped_stroke_is_not_a_line() {
        // Drifting 1 px per 4 px, and steeper, thin and thick, in both directions.
        for (dx, dy) in [
            (80.0, 20.0),
            (80.0, 40.0),
            (80.0, 80.0),
            (20.0, 80.0),
            (40.0, 80.0),
        ] {
            for width in [1, 3, 5] {
                let mut img = blank(400, 300);
                stroke(
                    &mut img,
                    (160.0, 110.0),
                    (160.0 + dx, 110.0 + dy),
                    width,
                    BLACK,
                );
                for t in [0.2, 0.5, 0.8] {
                    let (px, py) = (160.0 + dx * t, 110.0 + dy * t + width as f64 / 2.0);
                    let s = snap(&img, px, py);
                    assert_eq!(
                        s.kind,
                        SnapKind::None,
                        "slope {dy}/{dx} width {width} at {t}"
                    );
                    assert_eq!((s.x, s.y), (px, py));
                }
            }
        }
    }

    #[test]
    fn a_flat_stretch_of_a_curve_may_count() {
        // Drifting 1 px per 40 px: locally a line; not asserted beyond that it snaps near it.
        let mut img = blank(400, 300);
        stroke(&mut img, (20.0, 100.0), (380.0, 109.0), 1, BLACK);
        let s = snap(&img, 200.0, 104.0);
        assert!(matches!(s.kind, SnapKind::Horizontal | SnapKind::None));
        if s.snapped() {
            assert!((s.y - 104.5).abs() < 3.0);
        }
    }

    #[test]
    fn nothing_near_leaves_the_position_unchanged() {
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 20, 380, BLACK);
        let s = snap(&img, 200.25, 120.75);
        assert_eq!(
            s,
            Snap {
                x: 200.25,
                y: 120.75,
                kind: SnapKind::None
            }
        );
        assert!(!s.snapped());
        // Just inside and just outside the radius.
        assert_eq!(
            snap_to_line(&img, 200.0, 108.5, 8.0).kind,
            SnapKind::Horizontal
        );
        assert_eq!(snap_to_line(&img, 200.0, 109.0, 8.0).kind, SnapKind::None);
    }

    #[test]
    fn a_position_beyond_the_end_of_a_line_is_measured_along_it_too() {
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 20, 100, BLACK);
        assert_eq!(snap(&img, 105.0, 100.0).kind, SnapKind::Horizontal);
        assert_eq!(snap(&img, 112.0, 100.0).kind, SnapKind::None);
    }

    #[test]
    fn positions_outside_the_image_and_bad_numbers_do_not_panic() {
        let mut img = blank(400, 300);
        hline(&mut img, 0, 1, 0, 400, BLACK);
        vline(&mut img, 399, 1, 0, 300, BLACK);
        let none = |s: Snap| s.kind == SnapKind::None;

        // Slightly outside still reaches the border lines.
        let s = snap(&img, 200.0, -3.0);
        assert_eq!((s.kind, s.y), (SnapKind::Horizontal, 0.5));
        let s = snap(&img, 403.0, 150.0);
        assert_eq!((s.kind, s.x), (SnapKind::Vertical, 399.5));

        // Far outside, non-finite and degenerate inputs: unchanged.
        for (x, y) in [
            (-1000.0, 100.0),
            (100.0, 1e12),
            (1e300, -1e300),
            (f64::NAN, 100.0),
            (100.0, f64::NAN),
            (f64::INFINITY, 100.0),
            (100.0, f64::NEG_INFINITY),
        ] {
            let s = snap(&img, x, y);
            assert!(none(s), "{x},{y}");
            assert!(s.x == x || (s.x.is_nan() && x.is_nan()));
            assert!(s.y == y || (s.y.is_nan() && y.is_nan()));
        }
        for radius in [0.0, -1.0, -0.0, f64::NAN, f64::NEG_INFINITY] {
            assert!(
                none(snap_to_line(&img, 200.0, 2.0, radius)),
                "radius {radius}"
            );
        }
        // A huge radius is cut to MAX_RADIUS, not trusted.
        assert_eq!(
            snap_to_line(&img, 200.0, 2.0, f64::INFINITY).kind,
            SnapKind::Horizontal
        );
        assert_eq!(
            snap_to_line(&img, 200.0, 2.0, 1e300).kind,
            SnapKind::Horizontal
        );
        // Tiny radii and tiny images.
        assert_eq!(
            snap_to_line(&img, 200.0, 0.4, 0.2).kind,
            SnapKind::Horizontal
        );
        let one = blank(1, 1);
        assert!(none(snap(&one, 0.5, 0.5)));
        let empty = RgbaImage::new(0, 0);
        assert!(none(snap(&empty, 0.0, 0.0)));
    }

    #[test]
    fn only_a_window_around_the_position_is_scanned() {
        let mut img = blank(2000, 2000);
        hline(&mut img, 1500, 1, 0, 2000, BLACK);
        vline(&mut img, 1700, 1, 0, 2000, BLACK);
        // Far away: ignored, whatever the radius asked.
        assert_eq!(snap(&img, 100.0, 100.0).kind, SnapKind::None);
        assert_eq!(snap_to_line(&img, 100.0, 100.0, 1e6).kind, SnapKind::None);
        // Beyond the capped radius, though inside the largest window.
        let s = snap_to_line(&img, 1000.0, 1500.0 - MAX_RADIUS - 5.0, 1e6);
        assert_eq!(s.kind, SnapKind::None);
        // At the capped radius it is found.
        let s = snap_to_line(&img, 1000.0, 1500.0 - MAX_RADIUS + 2.0, 1e6);
        assert_eq!((s.kind, s.y), (SnapKind::Horizontal, 1500.5));

        // What the window does not hold does not matter: junk outside it changes nothing.
        let mut img = blank(2000, 2000);
        hline(&mut img, 1000, 1, 0, 2000, BLACK);
        let before = snap(&img, 1000.0, 1004.0);
        rect(&mut img, 0, 0, 2000, 900, Rgba([10, 200, 30, 255]));
        rect(&mut img, 1100, 900, 2000, 2000, Rgba([10, 20, 230, 255]));
        assert_eq!(snap(&img, 1000.0, 1004.0), before);
        assert_eq!(before.kind, SnapKind::Horizontal);
    }

    #[test]
    fn a_line_only_partly_in_the_window_is_judged_by_its_part() {
        // The part of the line inside the window is long enough, though the line runs on.
        let mut img = blank(3000, 300);
        hline(&mut img, 100, 1, 0, 3000, BLACK);
        let s = snap(&img, 1500.0, 103.0);
        assert_eq!((s.kind, s.y), (SnapKind::Horizontal, 100.5));
    }

    #[test]
    fn the_result_is_deterministic() {
        let mut img = blank(400, 300);
        hline(&mut img, 100, 1, 20, 380, GRID);
        vline(&mut img, 150, 1, 20, 280, BLACK);
        vline(&mut img, 156, 1, 20, 280, BLACK);
        let first = snap(&img, 153.0, 103.0);
        for _ in 0..5 {
            assert_eq!(snap(&img, 153.0, 103.0), first);
        }
    }
}
