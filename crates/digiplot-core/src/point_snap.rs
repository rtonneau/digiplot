//! Point snap: moving a picked position onto the centre of the Marker symbol under it (a dot, a
//! circle, a square, a triangle), or, with no symbol near, onto the centre line of the curve
//! stroke, so a Point lands where the user means it. [`snap_point`] is cheap enough to call on
//! every pointer move: it reads only a window around the position.
//!
//! The method is deliberately plain, in the spirit of [`crate::snap`]:
//!
//! 1. **Window.** Only the pixels within `radius + MAX_SYMBOL_SIZE` of the position are read (the
//!    radius is capped at [`MAX_RADIUS`]), so the cost does not grow with the image and a click
//!    on the edge of the largest symbol still sees the whole symbol.
//! 2. **Colour.** A pixel matches when it passes the colour test Auto-trace uses (the metric and
//!    tolerance of [`crate::trace::ColourMetric`], pixels composited over white). Other colours are
//!    ignored, so the symbols and curve of other Datasets never take part.
//! 3. **Holes.** Enclosed gaps of at most [`MAX_SYMBOL_SIZE`] pixels are filled, so an open
//!    symbol (a ring, an outlined square or triangle) becomes a solid body like a filled one.
//! 4. **Strokes.** A morphological opening with a [`STROKE_SIZE`] pixel square removes everything
//!    thinner: the connecting line and the error bars. The body is then grown back by
//!    [`REGROW`] pixels inside the filled mask, which restores the corners and apex the opening
//!    rounded off.
//! 5. **Symbols.** Each 8-connected blob of the result no larger than [`MAX_SYMBOL_SIZE`] in
//!    width and height is a symbol; its centre is the centroid of its pixels. A symbol is a
//!    candidate when the position is inside it or within the radius of its edge; the nearest
//!    wins (ties to the lower position, so the result is deterministic). A blob cut by the edge
//!    of the window (not of the image) is not a symbol.
//! 6. **Curve.** With no symbol candidate, the matching pixel nearest to the position within the
//!    radius is the stroke. The stroke's centre across its thickness is found by moving a disc
//!    of [`CURVE_DISC`] pixels onto the centroid of the matching pixels it holds; the principal
//!    axis of those pixels is the stroke's direction, and the result is the point of that centre
//!    line nearest to the position. A spot with no direction (a speck) snaps to its centre.
//!
//! A symbol wins over a curve when both are within the radius; with neither the position is
//! unchanged ([`PointSnapKind::None`]).
//!
//! The Snap options pick which of the two are tried ([`SnapOptions::markers`] for symbols,
//! [`SnapOptions::lines`] for the curve; Grid is not read here, see [`crate::snap`]). With Lines
//! on, the pixels of every detected symbol body (the filled body grown by [`REGROW`]) are left
//! out of the curve search, whether or not Markers is on: the outline of an open circle is not a
//! curve, so a click on its rim with only Lines on does not snap, while the connecting line
//! beyond the body does.
//!
//! Known limits: a stroke of [`STROKE_SIZE`] pixels or more is taken for a symbol body (a thick
//! curve is then rejected only when longer than [`MAX_SYMBOL_SIZE`]); a symbol smaller than that
//! is treated as a curve stroke and snaps to its centre as a speck; an open symbol whose outline
//! has a gap (low tolerance, a cut-off edge) is not filled; two symbols of the same colour
//! touching each other form one blob (the centre of the pair); a symbol cut by the image edge
//! snaps to the centre of the visible part; the width of strokes beyond about twice
//! [`CURVE_DISC`] is not centred exactly.
//!
//! Positions are `f64` pixels in the full source image, y down; a pixel's centre is at +0.5, the
//! same convention as [`crate::snap`].

use image::RgbaImage;

use crate::snap::{MAX_RADIUS, SnapOptions};
use crate::trace::{ColourMetric, Matcher};

/// Largest Marker symbol, in pixels (width and height): a bigger blob is not a symbol, and the
/// window reaches this far beyond the radius. Also the largest hole filled.
pub const MAX_SYMBOL_SIZE: usize = 40;
/// Side of the square that opens the mask: strokes thinner than this many pixels are removed.
pub const STROKE_SIZE: usize = 5;
/// Pixels a symbol body is grown back after the opening, inside the filled mask.
const REGROW: usize = 2;
/// Radius of the disc that follows a curve stroke, in pixels.
const CURVE_DISC: f64 = 6.0;
/// Steps the disc takes onto the centroid of the stroke.
const CURVE_STEPS: usize = 4;
/// A stroke has a direction when the cross variance is under this share of the long one.
const MAX_ASPECT: f64 = 0.6;

/// What a position snapped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointSnapKind {
    /// Nothing near: the position is unchanged.
    None,
    /// The centre of a Marker symbol.
    MarkerSymbol,
    /// The centre line of a curve stroke.
    Curve,
    /// A vertical line of the Grid: only x changed.
    Vertical,
    /// A horizontal line of the Grid: only y changed.
    Horizontal,
    /// A vertical and a horizontal line of the Grid crossing: both changed.
    Crossing,
}

/// The result of [`snap_point`]: the position, snapped or not, and what it snapped to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointSnap {
    /// Pixel x of the position.
    pub x: f64,
    /// Pixel y of the position.
    pub y: f64,
    /// What it snapped to.
    pub kind: PointSnapKind,
}

impl PointSnap {
    /// Whether the position moved onto a symbol, a curve or a Grid line.
    pub fn snapped(&self) -> bool {
        self.kind != PointSnapKind::None
    }
}

/// Snap the pixel position (`x`, `y`) of `image` onto the centre of the Marker symbol of
/// `colour` within `radius` pixels (when `options.markers` is on), or else onto the centre line
/// of the nearest stroke of that colour (when `options.lines` is on); see the module doc.
/// `metric` and `tolerance` are Auto-trace's colour test. `options.grid` is not read.
///
/// With Markers and Lines both off, with nothing near, with a position outside the image by more
/// than `radius`, a NaN or infinite position, or a radius that is zero, negative or NaN, the
/// result is the position unchanged
/// ([`PointSnapKind::None`]). A radius over [`MAX_RADIUS`] is cut to it. A tolerance that is
/// negative or NaN matches nothing; a huge one matches everything and finds no symbol.
#[allow(clippy::too_many_arguments)]
pub fn snap_point(
    image: &RgbaImage,
    x: f64,
    y: f64,
    radius: f64,
    colour: [u8; 3],
    metric: ColourMetric,
    tolerance: f64,
    options: SnapOptions,
) -> PointSnap {
    let unchanged = PointSnap {
        x,
        y,
        kind: PointSnapKind::None,
    };
    if !(options.markers || options.lines) || !(x.is_finite() && y.is_finite() && radius > 0.0) {
        return unchanged;
    }
    let r = radius.min(MAX_RADIUS);
    let (iw, ih) = (f64::from(image.width()), f64::from(image.height()));
    if iw == 0.0 || ih == 0.0 || x < -r || y < -r || x > iw + r || y > ih + r {
        return unchanged;
    }

    let reach = r.ceil() as i64 + MAX_SYMBOL_SIZE as i64;
    let (cx, cy) = (x.floor() as i64, y.floor() as i64);
    let x0 = (cx - reach).max(0);
    let y0 = (cy - reach).max(0);
    let x1 = (cx + reach + 1).min(i64::from(image.width()));
    let y1 = (cy + reach + 1).min(i64::from(image.height()));
    if x1 <= x0 || y1 <= y0 {
        return unchanged;
    }
    let win = Window {
        x0: x0 as usize,
        y0: y0 as usize,
        w: (x1 - x0) as usize,
        h: (y1 - y0) as usize,
        cut_left: x0 > 0,
        cut_top: y0 > 0,
        cut_right: x1 < i64::from(image.width()),
        cut_bottom: y1 < i64::from(image.height()),
    };

    let matcher = Matcher::new(colour, metric, tolerance);
    let mut mask = Vec::with_capacity(win.w * win.h);
    for wy in 0..win.h {
        for wx in 0..win.w {
            let px = image
                .get_pixel((win.x0 + wx) as u32, (win.y0 + wy) as u32)
                .0;
            mask.push(matcher.matches_pixel(px));
        }
    }
    if !mask.contains(&true) {
        return unchanged;
    }

    // Window coordinates of the position.
    let (px, py) = (x - win.x0 as f64, y - win.y0 as f64);

    let symbols = find_symbols(&win, &mask);
    if options.markers
        && let Some((sx, sy)) = nearest_symbol(&win, &symbols, px, py, r)
    {
        return PointSnap {
            x: sx + win.x0 as f64,
            y: sy + win.y0 as f64,
            kind: PointSnapKind::MarkerSymbol,
        };
    }
    if options.lines {
        // The symbols' own pixels (an outline, the body) are not a curve.
        let mut curve = mask;
        for symbol in &symbols {
            for &i in &symbol.pixels {
                curve[i] = false;
            }
        }
        if let Some((sx, sy)) = curve_centre(&win, &curve, px, py, r) {
            return PointSnap {
                x: sx + win.x0 as f64,
                y: sy + win.y0 as f64,
                kind: PointSnapKind::Curve,
            };
        }
    }
    unchanged
}

/// The window of the image that is read, and which of its sides cut through the image.
struct Window {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cut_left: bool,
    cut_top: bool,
    cut_right: bool,
    cut_bottom: bool,
}

/// Distance from (`px`, `py`) to the pixel square (`col`, `row`).
fn distance_to_pixel(px: f64, py: f64, col: usize, row: usize) -> f64 {
    let dx = px - px.clamp(col as f64, col as f64 + 1.0);
    let dy = py - py.clamp(row as f64, row as f64 + 1.0);
    dx.hypot(dy)
}

/// A Marker symbol found in the window: the pixels of its body (window indices) and its centre
/// (window coordinates).
struct Symbol {
    pixels: Vec<usize>,
    centre: (f64, f64),
}

/// The Marker symbols of the window: the 8-connected blobs of the body (see the module doc) no
/// larger than [`MAX_SYMBOL_SIZE`] and not cut by the edge of the window.
fn find_symbols(win: &Window, mask: &[bool]) -> Vec<Symbol> {
    let (w, h) = (win.w, win.h);
    let filled = fill_holes(mask, w, h);
    let eroded = erode(&filled, w, h, STROKE_SIZE / 2);
    let mut body = dilate(&eroded, w, h, STROKE_SIZE / 2);
    for _ in 0..REGROW {
        body = dilate(&body, w, h, 1);
        for (b, f) in body.iter_mut().zip(&filled) {
            *b &= *f;
        }
    }

    let mut seen = vec![false; w * h];
    let mut symbols = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !body[start] || seen[start] {
            continue;
        }
        // One 8-connected blob.
        let mut pixels = Vec::new();
        seen[start] = true;
        stack.push(start);
        while let Some(i) = stack.pop() {
            pixels.push(i);
            let (c, rw) = ((i % w) as i64, (i / w) as i64);
            for (dc, dr) in NEIGHBOURS_8 {
                let (nc, nr) = (c + dc, rw + dr);
                if nc < 0 || nr < 0 || nc >= w as i64 || nr >= h as i64 {
                    continue;
                }
                let j = nr as usize * w + nc as usize;
                if body[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        let (mut cmin, mut cmax, mut rmin, mut rmax) = (usize::MAX, 0, usize::MAX, 0);
        let (mut sum_c, mut sum_r) = (0.0, 0.0);
        for &i in &pixels {
            let (c, rw) = (i % w, i / w);
            cmin = cmin.min(c);
            cmax = cmax.max(c);
            rmin = rmin.min(rw);
            rmax = rmax.max(rw);
            sum_c += c as f64 + 0.5;
            sum_r += rw as f64 + 0.5;
        }
        if cmax - cmin + 1 > MAX_SYMBOL_SIZE || rmax - rmin + 1 > MAX_SYMBOL_SIZE {
            continue;
        }
        let cut = (win.cut_left && cmin == 0)
            || (win.cut_top && rmin == 0)
            || (win.cut_right && cmax == w - 1)
            || (win.cut_bottom && rmax == h - 1);
        if cut {
            continue;
        }
        let n = pixels.len() as f64;
        symbols.push(Symbol {
            centre: (sum_c / n, sum_r / n),
            pixels,
        });
    }
    symbols
}

/// The centre (window coordinates) of the symbol nearest to the position within `r`.
fn nearest_symbol(
    win: &Window,
    symbols: &[Symbol],
    px: f64,
    py: f64,
    r: f64,
) -> Option<(f64, f64)> {
    let w = win.w;
    let mut best: Option<(f64, (f64, f64))> = None;
    for symbol in symbols {
        let distance = symbol
            .pixels
            .iter()
            .map(|&i| distance_to_pixel(px, py, i % w, i / w))
            .fold(f64::INFINITY, f64::min);
        if distance > r {
            continue;
        }
        let centre = symbol.centre;
        // Ties go to the lower position (smaller y, then x).
        let better = match &best {
            None => true,
            Some((d, c)) => distance < *d || (distance == *d && (centre.1, centre.0) < (c.1, c.0)),
        };
        if better {
            best = Some((distance, centre));
        }
    }
    best.map(|(_, centre)| centre)
}

const NEIGHBOURS_8: [(i64, i64); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// Fill the enclosed gaps (4-connected background not touching the window's border) whose
/// width and height are at most [`MAX_SYMBOL_SIZE`].
fn fill_holes(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = mask.to_vec();
    let mut seen = vec![false; w * h];
    let mut stack = Vec::new();
    for start in 0..w * h {
        if mask[start] || seen[start] {
            continue;
        }
        let mut pixels = Vec::new();
        let mut border = false;
        let (mut cmin, mut cmax, mut rmin, mut rmax) = (usize::MAX, 0, usize::MAX, 0);
        seen[start] = true;
        stack.push(start);
        while let Some(i) = stack.pop() {
            pixels.push(i);
            let (c, r) = (i % w, i / w);
            border |= c == 0 || r == 0 || c == w - 1 || r == h - 1;
            cmin = cmin.min(c);
            cmax = cmax.max(c);
            rmin = rmin.min(r);
            rmax = rmax.max(r);
            let mut visit = |j: usize| {
                if !mask[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if c > 0 {
                visit(i - 1);
            }
            if c + 1 < w {
                visit(i + 1);
            }
            if r > 0 {
                visit(i - w);
            }
            if r + 1 < h {
                visit(i + w);
            }
        }
        if !border && cmax - cmin < MAX_SYMBOL_SIZE && rmax - rmin < MAX_SYMBOL_SIZE {
            for i in pixels {
                out[i] = true;
            }
        }
    }
    out
}

/// Square erosion of half-width `half`; outside the window counts as empty.
fn erode(mask: &[bool], w: usize, h: usize, half: usize) -> Vec<bool> {
    let rows = window_filter(mask, w, h, half, true, true);
    window_filter(&rows, w, h, half, true, false)
}

/// Square dilation of half-width `half`.
fn dilate(mask: &[bool], w: usize, h: usize, half: usize) -> Vec<bool> {
    let rows = window_filter(mask, w, h, half, false, true);
    window_filter(&rows, w, h, half, false, false)
}

/// One separable pass over rows (`horizontal`) or columns: `all` of the `2 * half + 1` pixels
/// (erosion, outside is empty) or `any` of them (dilation).
fn window_filter(
    mask: &[bool],
    w: usize,
    h: usize,
    half: usize,
    all: bool,
    horizontal: bool,
) -> Vec<bool> {
    let (lines, len) = if horizontal { (h, w) } else { (w, h) };
    let at = |line: usize, k: usize| {
        if horizontal {
            line * w + k
        } else {
            k * w + line
        }
    };
    let mut out = vec![false; w * h];
    let mut prefix = vec![0usize; len + 1];
    for line in 0..lines {
        for k in 0..len {
            prefix[k + 1] = prefix[k] + usize::from(mask[at(line, k)]);
        }
        for k in 0..len {
            let lo = k.saturating_sub(half);
            let hi = (k + half + 1).min(len);
            let count = prefix[hi] - prefix[lo];
            out[at(line, k)] = if all {
                k >= half && k + half < len && count == 2 * half + 1
            } else {
                count > 0
            };
        }
    }
    out
}

/// The point (window coordinates) of the centre line of the stroke nearest to the position.
fn curve_centre(win: &Window, mask: &[bool], px: f64, py: f64, r: f64) -> Option<(f64, f64)> {
    let (w, h) = (win.w, win.h);
    let mut nearest: Option<(f64, usize, usize)> = None;
    for row in 0..h {
        for col in 0..w {
            if !mask[row * w + col] {
                continue;
            }
            let d = distance_to_pixel(px, py, col, row);
            // Scanning rows then columns makes the first of equal distances the lowest.
            if d <= r && nearest.is_none_or(|(best, _, _)| d < best) {
                nearest = Some((d, col, row));
            }
        }
    }
    let (_, col, row) = nearest?;

    let mut centre = (col as f64 + 0.5, row as f64 + 0.5);
    let mut moments = (0.0, 0.0, 0.0);
    for _ in 0..CURVE_STEPS {
        let (mut n, mut sx, mut sy) = (0.0, 0.0, 0.0);
        for_disc(mask, w, h, centre, |x, y| {
            n += 1.0;
            sx += x;
            sy += y;
        });
        if n == 0.0 {
            break;
        }
        centre = (sx / n, sy / n);
        let (mut vxx, mut vyy, mut vxy) = (0.0, 0.0, 0.0);
        for_disc(mask, w, h, centre, |x, y| {
            let (dx, dy) = (x - centre.0, y - centre.1);
            vxx += dx * dx;
            vyy += dy * dy;
            vxy += dx * dy;
        });
        moments = (vxx / n, vyy / n, vxy / n);
    }

    let (vxx, vyy, vxy) = moments;
    let mean = (vxx + vyy) / 2.0;
    let spread = (((vxx - vyy) / 2.0).powi(2) + vxy * vxy).sqrt();
    let (long, cross) = (mean + spread, mean - spread);
    if long <= 1e-9 || cross / long > MAX_ASPECT {
        return Some(centre);
    }
    let angle = 0.5 * (2.0 * vxy).atan2(vxx - vyy);
    let (dx, dy) = (angle.cos(), angle.sin());
    let along = (px - centre.0) * dx + (py - centre.1) * dy;
    Some((centre.0 + along * dx, centre.1 + along * dy))
}

/// Call `visit` with the centre of each matching pixel within [`CURVE_DISC`] of `centre`.
fn for_disc(
    mask: &[bool],
    w: usize,
    h: usize,
    centre: (f64, f64),
    mut visit: impl FnMut(f64, f64),
) {
    let reach = CURVE_DISC.ceil() as i64;
    let (cc, cr) = (centre.0.floor() as i64, centre.1.floor() as i64);
    for row in (cr - reach).max(0)..=(cr + reach).min(h as i64 - 1) {
        for col in (cc - reach).max(0)..=(cc + reach).min(w as i64 - 1) {
            let (x, y) = (col as f64 + 0.5, row as f64 + 0.5);
            if (x - centre.0).hypot(y - centre.1) <= CURVE_DISC
                && mask[row as usize * w + col as usize]
            {
                visit(x, y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const RED: [u8; 3] = [220, 30, 30];
    const BLUE: [u8; 3] = [30, 30, 220];
    /// Markers and Lines on (Grid is not read here).
    const BOTH: SnapOptions = SnapOptions {
        grid: false,
        lines: true,
        markers: true,
    };
    const MARKERS: SnapOptions = SnapOptions {
        grid: false,
        lines: false,
        markers: true,
    };
    const LINES: SnapOptions = SnapOptions {
        grid: false,
        lines: true,
        markers: false,
    };
    const NEITHER: SnapOptions = SnapOptions {
        grid: true,
        lines: false,
        markers: false,
    };

    fn blank(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
    }

    fn ink(img: &mut RgbaImage, x: i64, y: i64, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
            img.put_pixel(x as u32, y as u32, Rgba([c[0], c[1], c[2], 255]));
        }
    }

    /// Paint every pixel whose centre satisfies `inside`.
    fn paint(img: &mut RgbaImage, c: [u8; 3], inside: impl Fn(f64, f64) -> bool) {
        for y in 0..img.height() {
            for x in 0..img.width() {
                if inside(f64::from(x) + 0.5, f64::from(y) + 0.5) {
                    ink(img, i64::from(x), i64::from(y), c);
                }
            }
        }
    }

    fn disc(img: &mut RgbaImage, c: [u8; 3], cx: f64, cy: f64, r: f64) {
        paint(img, c, |x, y| (x - cx).hypot(y - cy) <= r);
    }

    fn ring(img: &mut RgbaImage, c: [u8; 3], cx: f64, cy: f64, r: f64, t: f64) {
        paint(img, c, |x, y| {
            let d = (x - cx).hypot(y - cy);
            d <= r && d > r - t
        });
    }

    fn square(img: &mut RgbaImage, c: [u8; 3], cx: f64, cy: f64, half: f64) {
        paint(img, c, |x, y| {
            (x - cx).abs() <= half && (y - cy).abs() <= half
        });
    }

    fn in_triangle(v: [(f64, f64); 3], x: f64, y: f64) -> bool {
        let s = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
        let (d1, d2, d3) = (s(v[0], v[1]), s(v[1], v[2]), s(v[2], v[0]));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    }

    fn triangle_vertices(cx: f64, cy: f64, size: f64) -> [(f64, f64); 3] {
        [
            (cx, cy - size),
            (cx - size, cy + size * 0.8),
            (cx + size, cy + size * 0.8),
        ]
    }

    fn vertex_centroid(v: [(f64, f64); 3]) -> (f64, f64) {
        (
            (v[0].0 + v[1].0 + v[2].0) / 3.0,
            (v[0].1 + v[1].1 + v[2].1) / 3.0,
        )
    }

    fn snap(img: &RgbaImage, x: f64, y: f64, r: f64) -> PointSnap {
        snap_point(img, x, y, r, RED, ColourMetric::DeltaE, 10.0, BOTH)
    }

    fn snap_with(img: &RgbaImage, x: f64, y: f64, r: f64, options: SnapOptions) -> PointSnap {
        snap_point(img, x, y, r, RED, ColourMetric::DeltaE, 10.0, options)
    }

    fn assert_near(s: PointSnap, x: f64, y: f64, tol: f64) {
        assert!(
            (s.x - x).abs() <= tol && (s.y - y).abs() <= tol,
            "snapped to ({}, {}), wanted ({x}, {y}) within {tol}",
            s.x,
            s.y
        );
    }

    #[test]
    fn filled_dot_snaps_to_its_centre() {
        let mut img = blank(120, 120);
        disc(&mut img, RED, 60.0, 60.0, 5.0);
        let s = snap(&img, 63.0, 58.0, 10.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 60.0, 60.0, 0.3);
    }

    #[test]
    fn edge_of_a_dot_within_the_radius_snaps() {
        let mut img = blank(120, 120);
        disc(&mut img, RED, 60.0, 60.0, 5.0);
        let s = snap(&img, 72.0, 60.0, 10.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 60.0, 60.0, 0.3);
        assert_eq!(snap(&img, 90.0, 60.0, 10.0).kind, PointSnapKind::None);
    }

    #[test]
    fn open_circle_snaps_to_its_centre() {
        let mut img = blank(120, 120);
        ring(&mut img, RED, 60.0, 60.0, 7.0, 1.5);
        let inside = snap(&img, 60.5, 60.5, 8.0);
        assert_eq!(inside.kind, PointSnapKind::MarkerSymbol);
        assert_near(inside, 60.0, 60.0, 0.3);
        let on_ring = snap(&img, 67.0, 60.0, 4.0);
        assert_eq!(on_ring.kind, PointSnapKind::MarkerSymbol);
        assert_near(on_ring, 60.0, 60.0, 0.3);
    }

    #[test]
    fn squares_filled_and_open_snap_to_their_centre() {
        let mut img = blank(120, 120);
        square(&mut img, RED, 40.0, 60.0, 5.0);
        square(&mut img, RED, 90.0, 60.0, 6.0);
        square(&mut img, [255, 255, 255], 90.0, 60.0, 4.5);
        assert_near(snap(&img, 41.0, 61.0, 8.0), 40.0, 60.0, 0.3);
        assert_near(snap(&img, 91.0, 59.0, 8.0), 90.0, 60.0, 0.3);
    }

    #[test]
    fn symbol_on_a_connecting_line_snaps_to_the_body() {
        let mut img = blank(160, 100);
        paint(&mut img, RED, |x, y| (y - 50.0).abs() <= 1.0 && x < 150.0);
        disc(&mut img, RED, 70.0, 50.0, 5.0);
        let s = snap(&img, 74.0, 52.0, 10.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 70.0, 50.0, 0.4);
    }

    #[test]
    fn symbol_with_symmetric_error_bars_snaps_to_the_body() {
        let mut img = blank(120, 140);
        paint(&mut img, RED, |x, y| {
            (x - 60.0).abs() <= 1.0 && (y - 70.0).abs() <= 30.0
        });
        paint(&mut img, RED, |x, y| {
            (y - 40.0).abs() <= 1.0 && (x - 60.0).abs() <= 5.0
        });
        paint(&mut img, RED, |x, y| {
            (y - 100.0).abs() <= 1.0 && (x - 60.0).abs() <= 5.0
        });
        square(&mut img, RED, 60.0, 70.0, 5.0);
        let s = snap(&img, 63.0, 72.0, 10.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 60.0, 70.0, 0.4);
    }

    #[test]
    fn triangles_filled_and_open_snap_to_the_centroid() {
        let v = triangle_vertices(60.0, 60.0, 9.0);
        let (gx, gy) = vertex_centroid(v);
        let mut filled = blank(120, 120);
        paint(&mut filled, RED, |x, y| in_triangle(v, x, y));
        let s = snap(&filled, gx + 2.0, gy, 8.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, gx, gy, 0.5);

        let inner: Vec<(f64, f64)> = v
            .iter()
            .map(|p| (gx + (p.0 - gx) * 0.75, gy + (p.1 - gy) * 0.75))
            .collect();
        let inner = [inner[0], inner[1], inner[2]];
        let mut open = blank(120, 120);
        paint(&mut open, RED, |x, y| {
            in_triangle(v, x, y) && !in_triangle(inner, x, y)
        });
        let s = snap(&open, gx + 2.0, gy, 8.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, gx, gy, 0.5);
    }

    #[test]
    fn other_colours_are_ignored() {
        let mut img = blank(120, 120);
        disc(&mut img, BLUE, 60.0, 60.0, 5.0);
        let s = snap(&img, 62.0, 60.0, 10.0);
        assert_eq!(s.kind, PointSnapKind::None);
        assert_eq!((s.x, s.y), (62.0, 60.0));
        let s = snap_point(
            &img,
            62.0,
            60.0,
            10.0,
            BLUE,
            ColourMetric::DeltaE,
            10.0,
            BOTH,
        );
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
    }

    #[test]
    fn horizontal_curve_snaps_to_the_stroke_centre() {
        let mut img = blank(200, 100);
        paint(&mut img, RED, |_, y| (50.0 - y).abs() <= 1.5);
        let s = snap(&img, 100.0, 54.0, 8.0);
        assert_eq!(s.kind, PointSnapKind::Curve);
        assert_near(s, 100.0, 50.0, 0.3);
        assert_eq!(snap(&img, 100.0, 70.0, 8.0).kind, PointSnapKind::None);
    }

    #[test]
    fn steep_curve_snaps_to_the_stroke_centre() {
        let mut img = blank(200, 200);
        // x = 100 + (y - 100) / 8: a steep line, three pixels thick across.
        paint(&mut img, RED, |x, y| {
            (x - 100.0 - (y - 100.0) / 8.0).abs() <= 1.5
        });
        let s = snap(&img, 105.0, 100.0, 8.0);
        assert_eq!(s.kind, PointSnapKind::Curve);
        // The nearest point of the centre line to (105, 100): the line is x = 100 + k (y - 100).
        let k = 1.0 / 8.0;
        let dy = 5.0 * k / (1.0 + k * k);
        assert_near(s, 100.0 + k * dy, 100.0 + dy, 0.3);
    }

    #[test]
    fn empty_area_does_not_snap() {
        let img = blank(100, 100);
        let s = snap(&img, 50.0, 50.0, 10.0);
        assert_eq!(s.kind, PointSnapKind::None);
        assert_eq!((s.x, s.y), (50.0, 50.0));
        assert!(!s.snapped());
    }

    #[test]
    fn symbol_wins_over_a_curve() {
        let mut img = blank(200, 100);
        paint(&mut img, RED, |_, y| (50.0 - y).abs() <= 1.0);
        disc(&mut img, RED, 100.0, 62.0, 5.0);
        let s = snap(&img, 100.0, 54.0, 12.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 100.0, 62.0, 0.3);
    }

    #[test]
    fn click_on_the_edge_of_a_large_symbol_finds_its_centre() {
        let mut img = blank(200, 200);
        disc(&mut img, RED, 100.0, 100.0, 15.0);
        let s = snap(&img, 100.0 + 15.0 + 4.0, 100.0, 5.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 100.0, 100.0, 0.3);
        let mut open = blank(200, 200);
        ring(&mut open, RED, 100.0, 100.0, 15.0, 2.0);
        let s = snap(&open, 100.0 - 15.0 - 3.0, 100.0, 5.0);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 100.0, 100.0, 0.3);
    }

    #[test]
    fn extreme_tolerances_do_not_panic() {
        let mut img = blank(120, 120);
        disc(&mut img, RED, 60.0, 60.0, 5.0);
        for tol in [0.0, -1.0, f64::NAN, 1e9, f64::INFINITY] {
            for metric in [ColourMetric::DeltaE, ColourMetric::Rgb] {
                let s = snap_point(&img, 62.0, 60.0, 10.0, RED, metric, tol, BOTH);
                assert!(s.x.is_finite() && s.y.is_finite());
            }
        }
        // Tolerance 0 still matches the exact colour.
        let exact = snap_point(
            &img,
            62.0,
            60.0,
            10.0,
            [220, 30, 30],
            ColourMetric::Rgb,
            0.0,
            BOTH,
        );
        assert_eq!(exact.kind, PointSnapKind::MarkerSymbol);
        let none = snap_point(
            &img,
            62.0,
            60.0,
            10.0,
            [221, 30, 30],
            ColourMetric::Rgb,
            0.0,
            BOTH,
        );
        assert_eq!(none.kind, PointSnapKind::None);
    }

    #[test]
    fn degenerate_inputs_leave_the_position_unchanged() {
        let mut img = blank(60, 60);
        disc(&mut img, RED, 30.0, 30.0, 5.0);
        for (x, y, r) in [
            (f64::NAN, 30.0, 5.0),
            (30.0, f64::INFINITY, 5.0),
            (30.0, 30.0, 0.0),
            (30.0, 30.0, -3.0),
            (30.0, 30.0, f64::NAN),
            (-100.0, 30.0, 5.0),
        ] {
            let s = snap(&img, x, y, r);
            assert_eq!(s.kind, PointSnapKind::None);
        }
        let empty = RgbaImage::new(0, 0);
        assert_eq!(snap(&empty, 1.0, 1.0, 5.0).kind, PointSnapKind::None);
    }

    #[test]
    fn ink_far_outside_the_window_does_not_change_the_result() {
        let mut img = blank(1200, 900);
        disc(&mut img, RED, 600.0, 450.0, 5.0);
        let before = snap(&img, 603.0, 452.0, 10.0);
        // Far beyond radius + MAX_SYMBOL_SIZE: a symbol, a curve and a filled block.
        disc(&mut img, RED, 600.0, 100.0, 6.0);
        paint(&mut img, RED, |x, y| {
            y > 800.0 && (y - 850.0).abs() <= 1.0 && x > 10.0
        });
        square(&mut img, RED, 100.0, 450.0, 30.0);
        let after = snap(&img, 603.0, 452.0, 10.0);
        assert_eq!(before, after);
        assert_eq!(after.kind, PointSnapKind::MarkerSymbol);
    }

    /// A circle ring of radius 7 centred (60, 60) with a 1.5 pixel connecting line through it,
    /// along the row y = 60 across the whole width.
    fn empty_circle_on_a_line() -> RgbaImage {
        let mut img = blank(160, 120);
        paint(&mut img, RED, |_, y| (y - 60.0).abs() <= 1.0);
        ring(&mut img, RED, 60.0, 60.0, 7.0, 1.5);
        img
    }

    #[test]
    fn markers_alone_never_return_a_curve() {
        let mut img = blank(200, 100);
        paint(&mut img, RED, |_, y| (50.0 - y).abs() <= 1.5);
        let s = snap_with(&img, 100.0, 54.0, 8.0, MARKERS);
        assert_eq!(s.kind, PointSnapKind::None);
        assert_eq!((s.x, s.y), (100.0, 54.0));
        let mut dot = blank(120, 120);
        disc(&mut dot, RED, 60.0, 60.0, 5.0);
        let s = snap_with(&dot, 63.0, 58.0, 10.0, MARKERS);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
        assert_near(s, 60.0, 60.0, 0.3);
    }

    #[test]
    fn lines_alone_never_return_a_marker_symbol() {
        let mut dot = blank(120, 120);
        disc(&mut dot, RED, 60.0, 60.0, 5.0);
        assert_eq!(
            snap_with(&dot, 63.0, 58.0, 10.0, LINES).kind,
            PointSnapKind::None
        );
        let mut line = blank(200, 100);
        paint(&mut line, RED, |_, y| (50.0 - y).abs() <= 1.5);
        let s = snap_with(&line, 100.0, 54.0, 8.0, LINES);
        assert_eq!(s.kind, PointSnapKind::Curve);
        assert_near(s, 100.0, 50.0, 0.3);
    }

    #[test]
    fn neither_markers_nor_lines_leaves_the_position_alone() {
        let mut img = blank(200, 100);
        paint(&mut img, RED, |_, y| (50.0 - y).abs() <= 1.5);
        disc(&mut img, RED, 100.0, 70.0, 5.0);
        for (x, y) in [(100.0, 54.0), (103.0, 68.0)] {
            let s = snap_with(&img, x, y, 10.0, NEITHER);
            assert_eq!(s.kind, PointSnapKind::None);
            assert_eq!((s.x, s.y), (x, y));
        }
    }

    #[test]
    fn markers_and_lines_together_snap_an_empty_circle_to_its_centre() {
        let img = empty_circle_on_a_line();
        // On the rim, in the interior and on the connecting line just beside the symbol.
        for (x, y) in [(67.0, 60.0), (60.5, 57.0), (60.0, 66.0), (70.0, 61.0)] {
            let s = snap_with(&img, x, y, 6.0, BOTH);
            assert_eq!(s.kind, PointSnapKind::MarkerSymbol, "at ({x}, {y})");
            assert_near(s, 60.0, 60.0, 0.5);
        }
    }

    #[test]
    fn lines_alone_do_not_snap_to_the_rim_of_an_empty_circle() {
        let mut img = blank(160, 120);
        ring(&mut img, RED, 60.0, 60.0, 7.0, 1.5);
        for (x, y) in [(67.0, 60.0), (60.0, 53.0), (53.5, 60.0), (65.0, 65.0)] {
            let s = snap_with(&img, x, y, 4.0, LINES);
            assert_eq!(s.kind, PointSnapKind::None, "at ({x}, {y})");
            assert_eq!((s.x, s.y), (x, y));
        }
        // The same click with Markers on finds the symbol.
        assert_eq!(
            snap_with(&img, 67.0, 60.0, 4.0, BOTH).kind,
            PointSnapKind::MarkerSymbol
        );
    }

    #[test]
    fn lines_alone_still_snap_to_the_connecting_line_outside_the_symbol() {
        let img = empty_circle_on_a_line();
        // 20 pixels from the centre, well past the body (radius 7 plus the regrow margin).
        let s = snap_with(&img, 80.0, 63.0, 6.0, LINES);
        assert_eq!(s.kind, PointSnapKind::Curve);
        assert_near(s, 80.0, 60.0, 0.5);
        // Inside the symbol the line is part of it and is skipped.
        assert_eq!(
            snap_with(&img, 60.0, 62.0, 2.0, LINES).kind,
            PointSnapKind::None
        );
    }

    #[test]
    fn lines_skip_a_filled_symbol_whether_or_not_markers_is_on() {
        let mut img = blank(200, 100);
        paint(&mut img, RED, |_, y| (50.0 - y).abs() <= 1.0);
        disc(&mut img, RED, 100.0, 50.0, 6.0);
        // On the dot, away from the line it hangs on: LINES finds nothing, a click on the line
        // far from the dot finds the line.
        assert_eq!(
            snap_with(&img, 100.0, 55.0, 3.0, LINES).kind,
            PointSnapKind::None
        );
        let s = snap_with(&img, 150.0, 53.0, 6.0, LINES);
        assert_eq!(s.kind, PointSnapKind::Curve);
        assert_near(s, 150.0, 50.0, 0.3);
        let s = snap_with(&img, 100.0, 55.0, 3.0, BOTH);
        assert_eq!(s.kind, PointSnapKind::MarkerSymbol);
    }
}
