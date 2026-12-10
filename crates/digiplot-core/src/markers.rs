//! The Marker detector: finding the Marker symbols (a dot, a circle, a square, a triangle, filled
//! or open) of one colour in a region of an image. One detector serves [`crate::point_snap`] (a
//! window around the pointer) and [`crate::trace`] (Auto-trace's `Markers`, the whole search
//! grid), so a symbol the Point snap finds is one Auto-trace finds, and the other way round.
//!
//! The input is a mask of the pixels that pass the colour test Auto-trace uses
//! ([`crate::trace::ColourMetric`], pixels composited over white); [`find_markers`] builds the
//! mask from an image region, [`find_symbols`] takes one built by the caller. The method is
//! deliberately plain:
//!
//! 1. **Closing.** The mask is dilated with a 3 by 3 square ([`CLOSE_HALF`] = 1), which bridges
//!    the gaps of up to 2 pixels in an outline, straight or a diagonal step. An anti-aliased thin
//!    ring has stretches lighter than the tolerance that drop out of the mask; without this step
//!    the outline is not closed and the next step fills nothing. Two symbols whose outlines are
//!    less than 3 pixels apart are merged by it, the one limit of the step.
//! 2. **Holes.** Enclosed gaps of the dilated mask of at most [`MAX_SYMBOL_SIZE`] pixels are
//!    filled, so an open symbol becomes a solid body like a filled one, and the dilation is
//!    undone by an erosion with the same square (the whole is a closing that also fills holes).
//! 3. **Strokes.** A morphological opening with a [`STROKE_SIZE`] pixel square removes everything
//!    thinner: the connecting line and the error bars. The body is then grown back by
//!    [`REGROW`] pixels inside the filled mask, which restores the corners and apex the opening
//!    rounded off.
//! 4. **Symbols.** Each 8-connected blob of the result no larger than [`MAX_SYMBOL_SIZE`] in
//!    width and height is a symbol; its centre is the centroid of its pixels. A blob cut by an
//!    edge the caller says is a cut through the image (a window that ends inside the image) is
//!    not a symbol, since only part of it is seen.
//!
//! Coordinates are window pixels: a pixel's centre is at +0.5.

use image::RgbaImage;

use crate::trace::{ColourMetric, Matcher};

/// Largest Marker symbol, in pixels (width and height): a bigger blob is not a symbol. Also the
/// largest hole filled.
pub const MAX_SYMBOL_SIZE: usize = 40;
/// Side of the square that opens the mask: strokes thinner than this many pixels are removed.
pub const STROKE_SIZE: usize = 5;
/// Pixels a symbol body is grown back after the opening, inside the filled mask.
const REGROW: usize = 2;
/// Half-width of the square of the closing: outline gaps of up to `2 * CLOSE_HALF` pixels close.
const CLOSE_HALF: usize = 1;

/// The sides of the mask that cut through the image: a blob touching one is not a whole symbol.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Cuts {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

/// A Marker symbol found in a mask: the pixels of its body (mask indices, row by row) and its
/// centre (mask coordinates).
#[derive(Debug, Clone)]
pub(crate) struct Symbol {
    pub pixels: Vec<usize>,
    pub centre: (f64, f64),
}

/// A Marker symbol found in an image region by [`find_markers`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    /// Pixel x of the symbol's centre, in the full image.
    pub x: f64,
    /// Pixel y of the symbol's centre, in the full image.
    pub y: f64,
    /// Pixels in the symbol's body (filled, so an open ring counts its interior).
    pub area: usize,
}

/// The Marker symbols of `colour` within the pixel rectangle (`x`, `y`, `width`, `height`) of
/// `image` (clipped to it), found with Auto-trace's colour test (`metric`, `tolerance`) and the
/// method in the module doc. The region's own edges are not treated as cuts, so a symbol the
/// region cuts is found as the part inside. Ordered top to bottom, then left to right.
pub fn find_markers(
    image: &RgbaImage,
    region: (u32, u32, u32, u32),
    colour: [u8; 3],
    metric: ColourMetric,
    tolerance: f64,
) -> Vec<Marker> {
    let (rx, ry) = (region.0, region.1);
    let Some((mask, w, h)) = region_mask(image, region, colour, metric, tolerance) else {
        return Vec::new();
    };
    let mut markers: Vec<Marker> = find_symbols(&mask, w, h, Cuts::default())
        .into_iter()
        .map(|s| Marker {
            x: s.centre.0 + f64::from(rx),
            y: s.centre.1 + f64::from(ry),
            area: s.pixels.len(),
        })
        .collect();
    markers.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    markers
}

/// The mask (row by row) of the pixels of `region` (clipped to `image`) that pass the colour
/// test, with its width and height; `None` when the clipped region is empty.
fn region_mask(
    image: &RgbaImage,
    region: (u32, u32, u32, u32),
    colour: [u8; 3],
    metric: ColourMetric,
    tolerance: f64,
) -> Option<(Vec<bool>, usize, usize)> {
    let (rx, ry, rw, rh) = region;
    let x1 = rx.saturating_add(rw).min(image.width());
    let y1 = ry.saturating_add(rh).min(image.height());
    if x1 <= rx || y1 <= ry {
        return None;
    }
    let (w, h) = ((x1 - rx) as usize, (y1 - ry) as usize);
    let matcher = Matcher::new(colour, metric, tolerance);
    let mut mask = Vec::with_capacity(w * h);
    for y in ry..y1 {
        for x in rx..x1 {
            mask.push(matcher.matches_pixel(image.get_pixel(x, y).0));
        }
    }
    Some((mask, w, h))
}

/// The centre of the Marker symbol of `colour` the user boxed with the pixel rectangle `region`
/// (`x`, `y`, `width`, `height`; clipped to `image`). The box is an explicit choice, so it is
/// tried in three steps, the first that finds something winning:
///
/// 1. the symbol ([`find_symbols`] on the box) whose centre is nearest the box's centre, at
///    `tolerance`;
/// 2. the same at twice `tolerance`, so a faint anti-aliased ring whose outline mostly drops out
///    at the Dataset's tolerance is still centred on its middle;
/// 3. the centroid of the colour mask at `tolerance` with its outline gaps closed and its
///    enclosed holes filled (steps 1 and 2 of the module doc): unlike a symbol it opens nothing,
///    so a dot smaller than a stroke, or a line through the box, still counts.
///
/// `None` when no pixel of the region passes the colour test at `tolerance`. Coordinates are
/// those of the full image.
pub fn boxed_centroid(
    image: &RgbaImage,
    region: (u32, u32, u32, u32),
    colour: [u8; 3],
    metric: ColourMetric,
    tolerance: f64,
) -> Option<(f64, f64)> {
    let (mask, w, h) = region_mask(image, region, colour, metric, tolerance)?;
    if !mask.iter().any(|&m| m) {
        return None;
    }
    let origin = (f64::from(region.0), f64::from(region.1));
    let middle = (w as f64 / 2.0, h as f64 / 2.0);
    let nearest = |symbols: Vec<Symbol>| {
        symbols
            .into_iter()
            .map(|s| s.centre)
            .min_by(|a, b| {
                let da = (a.0 - middle.0).hypot(a.1 - middle.1);
                let db = (b.0 - middle.0).hypot(b.1 - middle.1);
                da.total_cmp(&db)
            })
            .map(|(c, r)| (c + origin.0, r + origin.1))
    };
    if let Some(centre) = nearest(find_symbols(&mask, w, h, Cuts::default())) {
        return Some(centre);
    }
    if tolerance.is_finite()
        && let Some((loose, lw, lh)) = region_mask(image, region, colour, metric, tolerance * 2.0)
        && let Some(centre) = nearest(find_symbols(&loose, lw, lh, Cuts::default()))
    {
        return Some(centre);
    }
    let filled = close_and_fill(&mask, w, h);
    let (mut sum_c, mut sum_r, mut n) = (0.0, 0.0, 0.0);
    for i in (0..filled.len()).filter(|&i| filled[i]) {
        sum_c += (i % w) as f64 + 0.5;
        sum_r += (i / w) as f64 + 0.5;
        n += 1.0;
    }
    Some((
        sum_c / n + f64::from(region.0),
        sum_r / n + f64::from(region.1),
    ))
}

/// The Marker symbols of a `w` by `h` mask (row by row): the 8-connected blobs of the body (see
/// the module doc) no larger than [`MAX_SYMBOL_SIZE`] and not cut by a side in `cuts`.
pub(crate) fn find_symbols(mask: &[bool], w: usize, h: usize, cuts: Cuts) -> Vec<Symbol> {
    let filled = close_and_fill(mask, w, h);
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
        let cut = (cuts.left && cmin == 0)
            || (cuts.top && rmin == 0)
            || (cuts.right && cmax == w - 1)
            || (cuts.bottom && rmax == h - 1);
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

/// The mask with its outline gaps closed and its enclosed holes filled (steps 1 and 2 of the
/// module doc): dilate by [`CLOSE_HALF`], fill the holes of that (a gap of up to
/// `2 * CLOSE_HALF` pixels, straight or a diagonal step, no longer lets the inside leak out), and
/// erode back, with the outside of the mask counting as solid so the pixels along its edge
/// stay. The erosion leaves every pixel of the mask in place and the outline's gaps closed.
fn close_and_fill(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let dilated = dilate(mask, w, h, CLOSE_HALF);
    let filled = fill_holes(&dilated, w, h);
    let rows = window_filter(&filled, w, h, CLOSE_HALF, Edge::Full, true);
    window_filter(&rows, w, h, CLOSE_HALF, Edge::Full, false)
}

/// Fill the enclosed gaps (4-connected background not touching the mask's border) whose width
/// and height are at most [`MAX_SYMBOL_SIZE`].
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

/// Square erosion of half-width `half`; outside the mask counts as empty.
fn erode(mask: &[bool], w: usize, h: usize, half: usize) -> Vec<bool> {
    let rows = window_filter(mask, w, h, half, Edge::Empty, true);
    window_filter(&rows, w, h, half, Edge::Empty, false)
}

/// Square dilation of half-width `half`.
fn dilate(mask: &[bool], w: usize, h: usize, half: usize) -> Vec<bool> {
    let rows = window_filter(mask, w, h, half, Edge::None, true);
    window_filter(&rows, w, h, half, Edge::None, false)
}

/// How a [`window_filter`] pass reads beyond the edge of the mask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    /// A dilation: the pixels beyond the edge do not exist.
    None,
    /// An erosion that counts them as empty.
    Empty,
    /// An erosion that counts them as set.
    Full,
}

/// One separable pass over rows (`horizontal`) or columns: `any` of the `2 * half + 1` pixels
/// (dilation, [`Edge::None`]) or `all` of them (erosion; `edge` is what lies beyond the mask).
fn window_filter(
    mask: &[bool],
    w: usize,
    h: usize,
    half: usize,
    edge: Edge,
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
            out[at(line, k)] = match edge {
                Edge::None => count > 0,
                Edge::Empty => k >= half && k + half < len && count == 2 * half + 1,
                Edge::Full => count == hi - lo,
            };
        }
    }
    out
}

/// A thin anti-aliased open ring like the ones of a screenshot of a plot, for the tests of the
/// detector and of what uses it.
#[cfg(test)]
pub(crate) mod test_ring {
    use image::{Rgba, RgbaImage};

    /// The Dataset colour of the ring's core.
    pub const BLUE: [u8; 3] = [24, 23, 252];

    /// Draw a ring centred (`cx`, `cy`): outer diameter about 9 pixels, a 2 pixel outline of the
    /// colour [`BLUE`] anti-aliased over white, with two stretches (towards the lower right and
    /// the upper left) where the outline is only about 60 % covered, so that a pixel there is a
    /// light blue (about 95..130 in red and green) that a tolerance of 15 does not match while
    /// 30 does, and a core of about (15..60, 20..60, 247..254) elsewhere.
    pub fn thin_ring(img: &mut RgbaImage, cx: f64, cy: f64) {
        let (radius, half_width) = (3.9, 1.0);
        for y in 0..img.height() {
            for x in 0..img.width() {
                let (dx, dy) = (f64::from(x) + 0.5 - cx, f64::from(y) + 0.5 - cy);
                let d = dx.hypot(dy);
                let mut cover = (half_width + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
                // Angle from the diagonal of the two weak stretches.
                let angle = dy.atan2(dx) - std::f64::consts::FRAC_PI_4;
                let off = angle.sin().abs().asin();
                if off < 0.28 {
                    cover *= 0.6;
                }
                if cover > 0.0 {
                    let px = BLUE.map(|c| (255.0 - cover * (255.0 - f64::from(c))).round() as u8);
                    img.put_pixel(x, y, Rgba([px[0], px[1], px[2], 255]));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_ring::{BLUE, thin_ring};
    use super::*;
    use image::Rgba;

    fn blank(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
    }

    fn find(img: &RgbaImage, tolerance: f64) -> Vec<Marker> {
        let region = (0, 0, img.width(), img.height());
        find_markers(img, region, BLUE, ColourMetric::DeltaE, tolerance)
    }

    #[test]
    fn a_thin_ring_is_found_at_delta_e_15_and_30() {
        let mut img = blank(60, 40);
        thin_ring(&mut img, 30.5, 20.5);
        for tolerance in [15.0, 30.0] {
            let found = find(&img, tolerance);
            assert_eq!(found.len(), 1, "tolerance {tolerance}: {found:?}");
            assert!((found[0].x - 30.5).abs() < 0.5 && (found[0].y - 20.5).abs() < 0.5);
        }
    }

    #[test]
    fn a_boxed_faint_ring_is_centred_on_its_middle_not_on_its_strong_half() {
        // A ring whose whole left half is faint: at ΔE 20 only a "C" of its right half matches,
        // which is no symbol and whose colour centroid lies well right of the ring's centre.
        let (cx, cy) = (20.5, 20.5);
        let mut img = blank(40, 40);
        for y in 0..40u32 {
            for x in 0..40u32 {
                let (dx, dy) = (f64::from(x) + 0.5 - cx, f64::from(y) + 0.5 - cy);
                let mut cover = (1.5 - (dx.hypot(dy) - 3.9).abs()).clamp(0.0, 1.0);
                if dx < 0.0 {
                    cover *= 0.75;
                }
                if cover > 0.0 {
                    let px = BLUE.map(|c| (255.0 - cover * (255.0 - f64::from(c))).round() as u8);
                    img.put_pixel(x, y, Rgba([px[0], px[1], px[2], 255]));
                }
            }
        }
        assert!(
            find(&img, 20.0).is_empty(),
            "precondition: no symbol at ΔE 20"
        );
        let (x, y) = boxed_centroid(&img, (12, 12, 17, 17), BLUE, ColourMetric::DeltaE, 20.0)
            .expect("the box holds matching pixels");
        assert!((x - cx).abs() < 0.5 && (y - cy).abs() < 0.5, "({x}, {y})");
    }

    #[test]
    fn a_box_over_two_rings_takes_the_one_nearest_its_centre() {
        let mut img = blank(60, 40);
        thin_ring(&mut img, 20.5, 20.5);
        thin_ring(&mut img, 34.5, 20.5);
        // Centred near the right ring, but holding both.
        let (x, y) = boxed_centroid(&img, (14, 12, 28, 17), BLUE, ColourMetric::DeltaE, 15.0)
            .expect("the box holds matching pixels");
        assert!(
            (x - 34.5).abs() < 0.5 && (y - 20.5).abs() < 0.5,
            "({x}, {y})"
        );
    }

    /// A one pixel wide square outline of `side` pixels, with `gap` pixels missing in the middle
    /// of its top side, as a mask.
    fn square_outline(side: usize, gap: usize) -> (Vec<bool>, usize) {
        let w = side + 20;
        let mut mask = vec![false; w * w];
        for i in 0..side {
            for (c, r) in [(i, 0), (i, side - 1), (0, i), (side - 1, i)] {
                // A 2 pixel thick outline.
                for (dc, dr) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (c, r) = (c + 10 + dc, r + 10 + dr);
                    mask[r * w + c] = true;
                }
            }
        }
        let mid = 10 + side / 2;
        for r in 10..13 {
            for c in mid..mid + gap {
                mask[r * w + c] = false;
            }
        }
        (mask, w)
    }

    #[test]
    fn an_outline_gap_of_two_pixels_closes_but_a_gap_of_three_does_not() {
        let (closed, w) = square_outline(16, 2);
        assert_eq!(find_symbols(&closed, w, w, Cuts::default()).len(), 1);
        let (open, w) = square_outline(16, 3);
        assert!(find_symbols(&open, w, w, Cuts::default()).is_empty());
    }

    #[test]
    fn a_symbol_cut_by_a_cut_side_is_not_a_symbol() {
        let (mask, w) = square_outline(12, 0);
        assert_eq!(find_symbols(&mask, w, w, Cuts::default()).len(), 1);
        // The same mask read as a window whose left side cuts through the image, shifted so the
        // outline touches that side.
        let shifted: Vec<bool> = (0..w * w)
            .map(|i| {
                let (c, r) = (i % w, i / w);
                c + 10 < w && mask[r * w + c + 10]
            })
            .collect();
        let cuts = Cuts {
            left: true,
            ..Cuts::default()
        };
        assert!(find_symbols(&shifted, w, w, cuts).is_empty());
        assert_eq!(find_symbols(&shifted, w, w, Cuts::default()).len(), 1);
    }

    #[test]
    fn degenerate_regions_find_nothing() {
        let img = blank(20, 20);
        for region in [(0, 0, 0, 5), (30, 30, 5, 5), (5, 5, u32::MAX, u32::MAX)] {
            assert!(find_markers(&img, region, BLUE, ColourMetric::DeltaE, 15.0).is_empty());
        }
    }
}
