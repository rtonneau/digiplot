//! The Overlay: the image (cropped to the Crop region) with the Calibration points and the
//! Datasets drawn on it, saved next to the Export as evidence of what was digitised.
//!
//! Everything is drawn by hand with the embedded `font8x8` bitmap font, so the output depends on
//! no system font and is byte-identical from one run to the next. Nothing here needs a complete
//! Calibration or Points inside the Crop region: what is set is drawn, what falls outside is
//! clipped.

#[cfg(feature = "fs")]
use std::path::Path;
use std::path::PathBuf;

use font8x8::{BASIC_FONTS, UnicodeFonts};
use image::{DynamicImage, Rgba, RgbaImage};

use crate::calibration::{AxisScale, CalibrationSlot};
use crate::export::{export_name, format_value};
use crate::io::IoError;
use crate::project::Figure;

/// Per-Dataset colours, cycled.
pub const PALETTE: [[u8; 3]; 8] = [
    [230, 25, 75],
    [0, 114, 255],
    [60, 180, 75],
    [245, 130, 48],
    [145, 30, 180],
    [0, 170, 190],
    [160, 110, 20],
    [240, 50, 230],
];

/// Colour of the Calibration crosses and their labels.
const CALIBRATION_COLOUR: [u8; 3] = [0, 0, 0];
const TEXT_SCALE: i64 = 2;
const MARKER_RADIUS: i64 = 3;
const CROSS_ARM: i64 = 8;

/// Colour of the Dataset at `index`.
pub fn dataset_colour(index: usize) -> Rgba<u8> {
    let [r, g, b] = PALETTE[index % PALETTE.len()];
    Rgba([r, g, b, 255])
}

/// Colour of the Dataset at `index` as the Figure stores it.
fn stored_colour(figure: &Figure, index: usize) -> Rgba<u8> {
    let [r, g, b] = figure.colour_of(index);
    Rgba([r, g, b, 255])
}

/// File name of the Overlay: `<export_name>.overlay.png`.
pub fn overlay_file_name(figure: &Figure) -> String {
    overlay_file_name_for(&export_name(figure))
}

/// File name of the Overlay under the base name `base`: `<base>.overlay.png`.
pub fn overlay_file_name_for(base: &str) -> String {
    format!("{base}.overlay.png")
}

/// The image part the Overlay shows: the Crop region rounded outwards to whole pixels and
/// limited to the image; the whole image if there is no Crop region or it misses the image.
fn view_rect(figure: &Figure, width: u32, height: u32) -> (u32, u32, u32, u32) {
    if let Some(c) = figure.crop {
        let x0 = c.x.floor().clamp(0.0, f64::from(width)) as u32;
        let y0 = c.y.floor().clamp(0.0, f64::from(height)) as u32;
        let x1 = (c.x + c.width).ceil().clamp(0.0, f64::from(width)) as u32;
        let y1 = (c.y + c.height).ceil().clamp(0.0, f64::from(height)) as u32;
        if x1 > x0 && y1 > y0 {
            return (x0, y0, x1 - x0, y1 - y0);
        }
    }
    (0, 0, width, height)
}

/// Draw the Overlay of `figure` over `image` (the Figure's full source image). The result has
/// image area (the Crop region, or the whole image without one) at the top-left, with a white
/// band below it holding the Calibration values and the legend; the band is as wide as the area,
/// or wider when its text needs it. Nothing is drawn over the image area but crosses, tags,
/// markers and polylines.
pub fn render_overlay(figure: &Figure, image: &RgbaImage) -> RgbaImage {
    let (vx, vy, vw, vh) = view_rect(figure, image.width(), image.height());
    let mut area = image::imageops::crop_imm(image, vx, vy, vw, vh).to_image();
    let (ox, oy) = (f64::from(vx), f64::from(vy));
    let to_canvas = |px: f64, py: f64| (px - ox, py - oy);

    draw_marks(&mut area, figure, to_canvas);

    compose_with_band(figure, &area)
}

/// Draw the Datasets (polylines in x order, then markers on top) and the Calibration points
/// (crosses with short tags) of `figure` on `img`; `to_canvas` maps full-image pixels to
/// positions on `img`. Shared by the Overlay and the Agent view.
pub(crate) fn draw_marks(
    img: &mut RgbaImage,
    figure: &Figure,
    to_canvas: impl Fn(f64, f64) -> (f64, f64),
) {
    // Datasets: polyline in x order (stable), then the markers on top of every line.
    for (i, d) in figure.datasets.iter().enumerate() {
        let colour = stored_colour(figure, i);
        let mut pts: Vec<(f64, f64)> = d
            .points
            .iter()
            .filter(|p| p.px.is_finite() && p.py.is_finite())
            .map(|p| to_canvas(p.px, p.py))
            .collect();
        // The axis is monotonic in the pixel, so this is the Export's x order (or its reverse
        // on a reversed axis, which draws the same polyline).
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for w in pts.windows(2) {
            draw_line(img, w[0], w[1], colour);
        }
    }
    for (i, d) in figure.datasets.iter().enumerate() {
        let colour = stored_colour(figure, i);
        for p in d
            .points
            .iter()
            .filter(|p| p.px.is_finite() && p.py.is_finite())
        {
            let (cx, cy) = to_canvas(p.px, p.py);
            draw_marker(img, cx, cy, colour);
        }
    }

    // Calibration points: a cross and a short tag, X tags below it, Y tags to its left.
    let [r, g, b] = CALIBRATION_COLOUR;
    let cal_colour = Rgba([r, g, b, 255]);
    let th = 8 * TEXT_SCALE;
    for (slot, tag) in CAL_SLOTS {
        let Some(p) = figure.calibration.point(slot) else {
            continue;
        };
        if !(p.px.is_finite() && p.py.is_finite()) {
            continue;
        }
        let (cx, cy) = to_canvas(p.px, p.py);
        let (cx, cy) = (cx.round() as i64, cy.round() as i64);
        draw_cross(img, cx, cy, cal_colour);
        let tw = text_width(tag);
        let gap = CROSS_ARM + 4;
        let (tx, ty) = match slot {
            CalibrationSlot::X1 | CalibrationSlot::X2 => (cx - tw / 2, cy + gap),
            CalibrationSlot::Y1 | CalibrationSlot::Y2 => (cx - gap - tw, cy - th / 2),
        };
        draw_text(img, tx, ty, tag, cal_colour, true);
    }
}

const CAL_SLOTS: [(CalibrationSlot, &str); 4] = [
    (CalibrationSlot::X1, "X1"),
    (CalibrationSlot::X2, "X2"),
    (CalibrationSlot::Y1, "Y1"),
    (CalibrationSlot::Y2, "Y2"),
];

pub(crate) const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
pub(crate) const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);
const BAND_PAD: i64 = 6;
const ROW_H: i64 = 8 * TEXT_SCALE + 4;

fn scale_name(s: AxisScale) -> &'static str {
    match s {
        AxisScale::Linear => "linear",
        AxisScale::Log10 => "log10",
    }
}

/// The image area at the top-left of a white canvas, with a band below it listing the
/// Calibration values and the legend. The band never overlaps the image area.
fn compose_with_band(figure: &Figure, area: &RgbaImage) -> RgbaImage {
    let cal = &figure.calibration;
    let mut lines: Vec<String> = Vec::new();
    for (slot, tag) in CAL_SLOTS {
        lines.push(match cal.point(slot) {
            Some(p) => format!(
                "{tag} = {}  (px {:.1}, py {:.1})",
                format_value(p.value),
                p.px,
                p.py
            ),
            None => format!("{tag} = not set"),
        });
    }
    lines.push(format!(
        "x axis: {}, y axis: {}",
        scale_name(cal.x_scale),
        scale_name(cal.y_scale)
    ));
    let swatch = 8 * TEXT_SCALE;
    let legend: Vec<String> = figure
        .datasets
        .iter()
        .map(|d| {
            let n = d.points.len();
            format!("{} ({n} point{})", d.name, if n == 1 { "" } else { "s" })
        })
        .collect();

    let text_w = lines.iter().map(|l| text_width(l)).max().unwrap_or(0);
    let legend_w = legend
        .iter()
        .map(|l| swatch + 6 + text_width(l))
        .max()
        .unwrap_or(0);
    let band_w = text_w.max(legend_w) + 2 * BAND_PAD;
    let rows = lines.len() + legend.len();
    let gap = if legend.is_empty() { 0 } else { BAND_PAD };
    let band_h = 2 * BAND_PAD + ROW_H * rows as i64 + gap;

    let width = i64::from(area.width()).max(band_w);
    let height = i64::from(area.height()) + band_h;
    let mut out = RgbaImage::from_pixel(width as u32, height as u32, WHITE);
    image::imageops::replace(&mut out, area, 0, 0);

    let mut y = i64::from(area.height()) + BAND_PAD;
    for l in &lines {
        draw_text(&mut out, BAND_PAD, y, l, BLACK, false);
        y += ROW_H;
    }
    y += gap;
    for (i, l) in legend.iter().enumerate() {
        fill_rect(
            &mut out,
            BAND_PAD,
            y,
            swatch,
            swatch,
            stored_colour(figure, i),
        );
        draw_text(&mut out, BAND_PAD + swatch + 6, y, l, BLACK, false);
        y += ROW_H;
    }
    out
}

#[cfg(feature = "fs")]
/// Render the Overlay of the Figure whose folder (holding its image copy, see
/// [`crate::ProjectFile::figure_folder`]) is `folder` and write it there as
/// [`overlay_file_name`], replacing an earlier one; returns its path.
pub fn save_overlay(figure: &Figure, folder: &Path) -> Result<PathBuf, IoError> {
    let overlay = render_saved_overlay(figure, folder)?;
    let path = folder.join(overlay_file_name(figure));
    write_overlay_png(&overlay, &path)?;
    Ok(path)
}

/// Render the Overlay of the Figure from the image copy in `folder` (see
/// [`crate::ProjectFile::figure_folder`]).
#[cfg(feature = "fs")]
pub(crate) fn render_saved_overlay(figure: &Figure, folder: &Path) -> Result<RgbaImage, IoError> {
    let image = figure.load_image(folder)?.to_rgba8();
    Ok(render_overlay(figure, &image))
}

/// A rendered Overlay as the bytes of a PNG file (what [`save_overlay`] writes).
pub fn overlay_png_bytes(overlay: &RgbaImage) -> Result<Vec<u8>, IoError> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(overlay.clone())
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|e| IoError::BadImage(PathBuf::from("overlay.png"), e.to_string()))?;
    Ok(bytes)
}

/// Write a rendered Overlay as a PNG file at `path`.
#[cfg(feature = "fs")]
pub(crate) fn write_overlay_png(overlay: &RgbaImage, path: &Path) -> Result<(), IoError> {
    let bad = |e: String| IoError::BadImage(path.to_path_buf(), e);
    let bytes = overlay_png_bytes(overlay).map_err(|e| match e {
        IoError::BadImage(_, e) => bad(e),
        other => other,
    })?;
    std::fs::write(path, bytes).map_err(|e| bad(e.to_string()))
}

pub(crate) fn put(img: &mut RgbaImage, x: i64, y: i64, c: Rgba<u8>) {
    if x >= 0 && y >= 0 && x < i64::from(img.width()) && y < i64::from(img.height()) {
        img.put_pixel(x as u32, y as u32, c);
    }
}

pub(crate) fn fill_rect(img: &mut RgbaImage, x: i64, y: i64, w: i64, h: i64, c: Rgba<u8>) {
    for yy in y..y + h {
        for xx in x..x + w {
            put(img, xx, yy, c);
        }
    }
}

/// Clip the segment to the picture (Liang-Barsky), so a far-away Point costs nothing.
fn clip_segment(a: (f64, f64), b: (f64, f64), w: f64, h: f64) -> Option<((f64, f64), (f64, f64))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [(-dx, a.0), (dx, w - a.0), (-dy, a.1), (dy, h - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    Some((
        (a.0 + t0 * dx, a.1 + t0 * dy),
        (a.0 + t1 * dx, a.1 + t1 * dy),
    ))
}

fn draw_line(img: &mut RgbaImage, a: (f64, f64), b: (f64, f64), c: Rgba<u8>) {
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    let Some((a, b)) = clip_segment(a, b, w, h) else {
        return;
    };
    let (mut x, mut y) = (a.0.floor() as i64, a.1.floor() as i64);
    let (x1, y1) = (b.0.floor() as i64, b.1.floor() as i64);
    let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
    let (sx, sy) = (if x < x1 { 1 } else { -1 }, if y < y1 { 1 } else { -1 });
    let mut err = dx + dy;
    loop {
        put(img, x, y, c);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// A filled disc in the Dataset colour with a dark ring; the centre pixel is the colour itself.
fn draw_marker(img: &mut RgbaImage, cx: f64, cy: f64, c: Rgba<u8>) {
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    let m = (MARKER_RADIUS + 2) as f64;
    if cx < -m || cy < -m || cx > w + m || cy > h + m {
        return;
    }
    let (cx, cy) = (cx.floor() as i64, cy.floor() as i64);
    let ring = Rgba([0, 0, 0, 255]);
    let r = MARKER_RADIUS;
    for dy in -(r + 1)..=(r + 1) {
        for dx in -(r + 1)..=(r + 1) {
            let d2 = dx * dx + dy * dy;
            if d2 <= r * r {
                put(img, cx + dx, cy + dy, c);
            } else if d2 <= (r + 1) * (r + 1) {
                put(img, cx + dx, cy + dy, ring);
            }
        }
    }
}

/// A plus sign with a white halo, so it shows on dark and light pictures.
fn draw_cross(img: &mut RgbaImage, cx: i64, cy: i64, c: Rgba<u8>) {
    let white = Rgba([255, 255, 255, 255]);
    let len = 2 * CROSS_ARM + 1;
    // Halo of both arms first, then the cross itself, so one arm never covers the other.
    fill_rect(img, cx - CROSS_ARM - 1, cy - 1, len + 2, 3, white);
    fill_rect(img, cx - 1, cy - CROSS_ARM - 1, 3, len + 2, white);
    fill_rect(img, cx - CROSS_ARM, cy, len, 1, c);
    fill_rect(img, cx, cy - CROSS_ARM, 1, len, c);
}

fn glyph(ch: char) -> [u8; 8] {
    let ch = if ch.is_ascii() && !ch.is_ascii_control() {
        ch
    } else {
        '?'
    };
    BASIC_FONTS.get(ch).unwrap_or([0; 8])
}

pub(crate) fn text_width(text: &str) -> i64 {
    text.chars().count() as i64 * 8 * TEXT_SCALE
}

/// Text at [`TEXT_SCALE`], top-left at (x, y); with `outline`, a white 1px outline keeps it
/// readable on the picture without a box hiding it.
pub(crate) fn draw_text(
    img: &mut RgbaImage,
    x: i64,
    y: i64,
    text: &str,
    c: Rgba<u8>,
    outline: bool,
) {
    if outline {
        for (dx, dy) in [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
        ] {
            draw_glyphs(img, x + dx, y + dy, text, WHITE);
        }
    }
    draw_glyphs(img, x, y, text, c);
}

fn draw_glyphs(img: &mut RgbaImage, x: i64, y: i64, text: &str, c: Rgba<u8>) {
    for (i, ch) in text.chars().enumerate() {
        let gx = x + i as i64 * 8 * TEXT_SCALE;
        for (row, bits) in glyph(ch).iter().enumerate() {
            for col in 0..8 {
                if bits >> col & 1 == 1 {
                    let (px, py) = (gx + col * TEXT_SCALE, y + row as i64 * TEXT_SCALE);
                    fill_rect(img, px, py, TEXT_SCALE, TEXT_SCALE, c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::CalibrationPoint;
    use crate::project::CropRegion;
    #[cfg(feature = "fs")]
    use crate::project::Project;
    #[cfg(feature = "fs")]
    use std::fs;

    fn grey(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([200, 200, 200, 255]))
    }

    fn figure() -> Figure {
        let mut p = Figure::new("fig-7");
        let cal = &mut p.calibration;
        let pt = |px, py, value| CalibrationPoint { px, py, value };
        cal.set_point(CalibrationSlot::X1, pt(50.0, 180.0, 0.0))
            .unwrap();
        cal.set_point(CalibrationSlot::X2, pt(250.0, 180.0, 10.0))
            .unwrap();
        cal.set_point(CalibrationSlot::Y1, pt(50.0, 180.0, 0.0))
            .unwrap();
        cal.set_point(CalibrationSlot::Y2, pt(50.0, 40.0, 100.0))
            .unwrap();
        let a = p.add_dataset("alpha").unwrap();
        let b = p.add_dataset("beta").unwrap();
        for (px, py) in [(150.0, 120.0), (100.0, 150.0), (200.0, 90.0)] {
            p.add_point(a, px, py).unwrap();
        }
        p.add_point(b, 120.0, 60.0).unwrap();
        p
    }

    #[test]
    fn size_is_the_image_or_the_crop() {
        let mut p = figure();
        let img = grey(300, 220);
        let out = render_overlay(&p, &img);
        assert!(out.width() >= 300);
        assert!(out.height() > 220, "the band comes below the image area");
        // The band is white right under the image area.
        assert_eq!(*out.get_pixel(0, 220), Rgba([255, 255, 255, 255]));
        p.set_crop(Some(CropRegion::new(40.0, 30.0, 210.0, 160.0).unwrap()))
            .unwrap();
        let cropped = render_overlay(&p, &img);
        // Same band as before (same text), so the height differs by exactly the crop's height.
        assert_eq!(cropped.height(), out.height() - 220 + 160);
        assert!(cropped.width() >= 210);
        assert_eq!(*cropped.get_pixel(0, 160), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn markers_carry_the_dataset_colour() {
        let mut p = figure();
        let img = grey(300, 220);
        let out = render_overlay(&p, &img);
        assert_eq!(*out.get_pixel(150, 120), dataset_colour(0));
        assert_eq!(*out.get_pixel(120, 60), dataset_colour(1));
        // With a crop, the Point moves with the origin.
        p.set_crop(Some(CropRegion::new(40.0, 30.0, 210.0, 160.0).unwrap()))
            .unwrap();
        let out = render_overlay(&p, &img);
        assert_eq!(*out.get_pixel(110, 90), dataset_colour(0));
        // The polyline joins the first two points (x order: 100,150 then 150,120).
        assert_eq!(*out.get_pixel(85, 105), dataset_colour(0));
    }

    #[test]
    fn markers_and_legend_use_the_stored_colour() {
        let mut p = figure();
        p.set_dataset_colour(0, [10, 200, 30]).unwrap();
        let img = grey(300, 220);
        let out = render_overlay(&p, &img);
        assert_eq!(*out.get_pixel(150, 120), Rgba([10, 200, 30, 255]));
        assert_eq!(*out.get_pixel(120, 60), dataset_colour(1));
        // The legend swatch of the first Dataset: first row after the 4 + 1 text rows.
        let found = (220..out.height())
            .flat_map(|y| (0..out.width()).map(move |x| (x, y)))
            .any(|(x, y)| *out.get_pixel(x, y) == Rgba([10, 200, 30, 255]));
        assert!(found);
    }

    #[test]
    fn image_area_keeps_the_source_pixels_outside_the_marks() {
        let p = figure();
        let img = grey(300, 220);
        let out = render_overlay(&p, &img);
        let changed = (0..220)
            .flat_map(|y| (0..300).map(move |x| (x, y)))
            .filter(|&(x, y)| out.get_pixel(x, y) != img.get_pixel(x, y))
            .count();
        assert!(
            changed > 0 && changed < 300 * 220 / 8,
            "{changed} pixels changed"
        );
        for (x, y) in [(0, 0), (299, 0), (0, 219), (299, 219), (280, 20), (20, 200)] {
            assert_eq!(out.get_pixel(x, y), img.get_pixel(x, y), "({x}, {y})");
        }
    }

    #[test]
    fn close_calibration_tags_do_not_overprint() {
        let mut p = figure();
        let cp = |px, py, value| CalibrationPoint { px, py, value };
        p.calibration
            .set_point(CalibrationSlot::X2, cp(150.0, 180.0, 3.0))
            .unwrap();
        // Tags are black on white outline, below the crosses: x tags sit under y = 180.
        let out = render_overlay(&p, &grey(300, 220));
        let dark = |x0: u32, x1: u32| {
            (x0..x1).any(|x| (190..215).any(|y| out.get_pixel(x, y).0[..3] == [0, 0, 0]))
        };
        assert!(dark(38, 64), "X1 tag under its cross");
        assert!(dark(138, 164), "X2 tag under its cross");
    }

    #[test]
    fn calibration_crosses_are_drawn() {
        let p = figure();
        let out = render_overlay(&p, &grey(300, 220));
        assert_eq!(*out.get_pixel(250 - 4, 180), Rgba([0, 0, 0, 255]));
        assert_eq!(*out.get_pixel(250, 180 - 4), Rgba([0, 0, 0, 255]));
        assert_ne!(
            *out.get_pixel(250 - 4, 180 - 1),
            Rgba([200, 200, 200, 255]),
            "halo"
        );
    }

    #[test]
    fn works_without_calibration_and_clips_far_points() {
        let mut p = Figure::new("x");
        let a = p.add_dataset("d").unwrap();
        p.add_point(a, 1e12, -1e12).unwrap();
        p.add_point(a, 10.0, 10.0).unwrap();
        p.add_point(a, -5e9, 5e9).unwrap();
        p.add_point(a, f64::NAN, 3.0).unwrap_or_default();
        p.calibration
            .set_point(
                CalibrationSlot::X1,
                CalibrationPoint {
                    px: -100.0,
                    py: 1e15,
                    value: 1.0,
                },
            )
            .unwrap();
        let out = render_overlay(&p, &grey(40, 30));
        assert!(out.width() >= 40 && out.height() > 30);
        // A Crop region off the image falls back to the whole image.
        p.set_crop(Some(CropRegion::new(500.0, 500.0, 10.0, 10.0).unwrap()))
            .unwrap();
        assert_eq!(
            render_overlay(&p, &grey(40, 30)).dimensions(),
            out.dimensions()
        );
    }

    #[cfg(feature = "fs")]
    #[test]
    fn rendering_is_deterministic_and_saved_next_to_the_export() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("fig.png");
        grey(300, 220).save(&src).unwrap();
        let (mut project, project_folder) = Project::create(&src, dir.path()).unwrap();
        let q = figure();
        let p = &mut project.figures[0];
        let folder = p.folder(&project_folder);
        p.calibration = q.calibration;
        p.datasets = q.datasets;
        p.metadata.figure = Some("Fig. 7".into());
        let path = save_overlay(p, &folder).unwrap();
        assert_eq!(path, project_folder.join("figures/fig/fig-7.overlay.png"));
        let first = fs::read(&path).unwrap();
        save_overlay(p, &folder).unwrap();
        assert_eq!(first, fs::read(&path).unwrap());
        assert!(image::open(&path).unwrap().width() >= 300);
    }

    #[test]
    fn writes_a_sample_when_asked() {
        let Ok(out) = std::env::var("DIGIPLOT_SAMPLE_OVERLAY") else {
            return;
        };
        let mut img = grey(600, 450);
        for x in 0..600 {
            img.put_pixel(x, 420, Rgba([60, 60, 60, 255]));
        }
        for y in 0..450 {
            img.put_pixel(100, y, Rgba([60, 60, 60, 255]));
        }
        let mut p = Figure::new("fig-7");
        let pt = |px, py, value| CalibrationPoint { px, py, value };
        let cal = &mut p.calibration;
        cal.set_point(CalibrationSlot::X1, pt(100.0, 420.0, 0.0))
            .unwrap();
        cal.set_point(CalibrationSlot::X2, pt(140.0, 420.0, 1.0))
            .unwrap();
        cal.set_point(CalibrationSlot::Y1, pt(100.0, 420.0, 0.0))
            .unwrap();
        cal.set_point(CalibrationSlot::Y2, pt(100.0, 60.0, 100.0))
            .unwrap();
        let a = p.add_dataset("alpha").unwrap();
        let b = p.add_dataset("beta (log)").unwrap();
        for (px, py) in [
            (180.0, 380.0),
            (260.0, 300.0),
            (340.0, 250.0),
            (480.0, 120.0),
        ] {
            p.add_point(a, px, py).unwrap();
        }
        for (px, py) in [(150.0, 400.0), (300.0, 380.0), (450.0, 330.0)] {
            p.add_point(b, px, py).unwrap();
        }
        render_overlay(&p, &img).save(out).unwrap();
    }
}
