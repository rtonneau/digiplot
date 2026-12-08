//! The Agent view: a region of the image at a chosen zoom, with a labelled pixel grid and the
//! Calibration points and Points drawn on it, returned to an agent (as a PNG, encoded by the
//! caller) so it can see where things are and name full-image pixels from the grid labels.
//!
//! The region is scaled with nearest-neighbour, so every source pixel stays a crisp block.
//! Grid lines sit at multiples of a "nice" step (1, 2, 5, 10, 20, 50, ...) in full-image pixel
//! coordinates, on the left edge of the pixel they name, and are labelled with that coordinate:
//! x labels along the top edge, y labels along the left edge. The marks are drawn by the same
//! code as the Overlay's. The Trace zones of one Dataset, when asked for, are tinted on the
//! picture: include green, exclude red, translucent.

use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::overlay::{draw_marks, draw_text, text_width};
use crate::project::{CropRegion, Project};
use crate::trace::{ZoneCell, rasterise_zones};

/// Default cap on the long side of the output, in pixels (fits a vision model).
pub const DEFAULT_MAX_SIZE: u32 = 1568;
/// Largest scale chosen automatically (an explicit zoom may go higher, up to the size cap).
const MAX_AUTO_ZOOM: f64 = 8.0;
/// Least spacing between two grid lines on the output, so their labels do not touch.
const MIN_GRID_SPACING: f64 = 90.0;
const GRID_COLOUR: [u8; 3] = [255, 0, 255];
/// Weight of a grid line over the picture, out of 255.
const GRID_ALPHA: u32 = 140;
/// Colours of the Trace zones, and the weight of their tint over the picture, out of 255.
const INCLUDE_COLOUR: [u8; 3] = [0, 200, 0];
const EXCLUDE_COLOUR: [u8; 3] = [230, 0, 0];
const ZONE_ALPHA: u32 = 90;

/// What the Agent view shows, and how: returned with the image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentViewInfo {
    /// Left edge of the region shown, in full-image pixels.
    pub x: u32,
    /// Top edge of the region shown, in full-image pixels.
    pub y: u32,
    /// Width of the region shown, in full-image pixels.
    pub width: u32,
    /// Height of the region shown, in full-image pixels.
    pub height: u32,
    /// Output pixels per image pixel.
    pub scale: f64,
    /// Spacing of the grid lines, in image pixels.
    pub grid_step: u32,
    /// Size of the output image.
    pub output_width: u32,
    pub output_height: u32,
}

/// Why no Agent view was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentViewError {
    /// The region does not overlap the image.
    OutsideImage,
    /// The zoom or the size cap is not a positive finite number.
    BadScale,
}

impl std::fmt::Display for AgentViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OutsideImage => write!(f, "the region is outside the image"),
            Self::BadScale => write!(f, "the zoom and max size must be positive numbers"),
        }
    }
}

impl std::error::Error for AgentViewError {}

/// Render the Agent view of `project` over `image` (its full source image).
///
/// `region` is in full-image pixels and is rounded outwards and clamped to the image; `None`
/// means the Crop region, else the whole image. It is refused if it misses the image. `zoom` is
/// output pixels per image pixel; `None` fits the region to `max_size` (at most 8x). Either way
/// the long side of the output never exceeds `max_size` ([`DEFAULT_MAX_SIZE`] if `None`), so an
/// over-large zoom is reduced and [`AgentViewInfo::scale`] tells the scale actually used.
pub fn render_agent_view(
    project: &Project,
    image: &RgbaImage,
    region: Option<CropRegion>,
    zoom: Option<f64>,
    max_size: Option<u32>,
) -> Result<(RgbaImage, AgentViewInfo), AgentViewError> {
    render_agent_view_with_zones(project, image, region, zoom, max_size, None)
}

/// Like [`render_agent_view`], also tinting the Trace zones of the Dataset at index `zones_of`
/// (include green, exclude red, translucent; none if the index is out of range).
pub fn render_agent_view_with_zones(
    project: &Project,
    image: &RgbaImage,
    region: Option<CropRegion>,
    zoom: Option<f64>,
    max_size: Option<u32>,
    zones_of: Option<usize>,
) -> Result<(RgbaImage, AgentViewInfo), AgentViewError> {
    let max_size = max_size.unwrap_or(DEFAULT_MAX_SIZE);
    if max_size == 0 || zoom.is_some_and(|z| !(z.is_finite() && z > 0.0)) {
        return Err(AgentViewError::BadScale);
    }
    let region = region.or(project.crop);
    let (x0, y0, rw, rh) = match region {
        Some(r) => {
            clamp_region(r, image.width(), image.height()).ok_or(AgentViewError::OutsideImage)?
        }
        None if image.width() > 0 && image.height() > 0 => (0, 0, image.width(), image.height()),
        None => return Err(AgentViewError::OutsideImage),
    };

    let long = f64::from(rw.max(rh));
    let cap = f64::from(max_size) / long;
    let scale = match zoom {
        Some(z) => z.min(cap),
        None => cap.min(MAX_AUTO_ZOOM),
    };
    let ow = ((f64::from(rw) * scale).round() as u32).max(1);
    let oh = ((f64::from(rh) * scale).round() as u32).max(1);

    // Nearest-neighbour: output pixel o shows source pixel floor(o / scale).
    let mut out = RgbaImage::new(ow, oh);
    let src = |o: u32, n: u32| ((f64::from(o) / scale).floor() as u32).min(n - 1);
    let xs: Vec<u32> = (0..ow).map(|o| x0 + src(o, rw)).collect();
    let zones = zones_of
        .and_then(|d| project.datasets.get(d))
        .filter(|d| !d.zones.is_empty())
        .map(|d| {
            let shown = CropRegion {
                x: f64::from(x0),
                y: f64::from(y0),
                width: f64::from(rw),
                height: f64::from(rh),
            };
            rasterise_zones(&d.zones, Some(shown), image.width(), image.height())
        });
    for oy in 0..oh {
        let sy = y0 + src(oy, rh);
        for (ox, &sx) in xs.iter().enumerate() {
            let mut pixel = *image.get_pixel(sx, sy);
            if let Some(mask) = &zones {
                let tint = match mask.cell(sx as usize, sy as usize) {
                    ZoneCell::Open => None,
                    ZoneCell::Include => Some(INCLUDE_COLOUR),
                    ZoneCell::Exclude => Some(EXCLUDE_COLOUR),
                };
                if let Some(tint) = tint {
                    for (c, t) in pixel.0.iter_mut().zip(tint) {
                        let mix = u32::from(*c) * (255 - ZONE_ALPHA) + u32::from(t) * ZONE_ALPHA;
                        *c = (mix / 255) as u8;
                    }
                }
            }
            out.put_pixel(ox as u32, oy, pixel);
        }
    }

    let step = grid_step(scale);
    let xticks = grid_ticks(x0, rw, scale, step);
    let yticks = grid_ticks(y0, rh, scale, step);
    for &(_, pos) in &xticks {
        fill_line(&mut out, pos, true);
    }
    for &(_, pos) in &yticks {
        fill_line(&mut out, pos, false);
    }

    let (fx, fy) = (f64::from(x0), f64::from(y0));
    draw_marks(&mut out, project, |px, py| {
        ((px - fx) * scale, (py - fy) * scale)
    });

    // Labels last, over everything: the coordinate sits right of / below its line.
    let grid = Rgba([GRID_COLOUR[0] / 2, 0, GRID_COLOUR[2] / 2, 255]);
    for &(coord, pos) in &xticks {
        draw_text(&mut out, pos + 3, 2, &coord.to_string(), grid, true);
    }
    for &(coord, pos) in &yticks {
        let label = coord.to_string();
        let w = text_width(&label);
        // Keep the label inside the picture; skip it at the top-left where x labels are.
        let x = 2.min((i64::from(ow) - w).max(0));
        draw_text(&mut out, x, pos - 18, &label, grid, true);
    }

    let info = AgentViewInfo {
        x: x0,
        y: y0,
        width: rw,
        height: rh,
        scale,
        grid_step: step,
        output_width: ow,
        output_height: oh,
    };
    Ok((out, info))
}

/// The region rounded outwards to whole pixels and limited to the image.
fn clamp_region(r: CropRegion, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let lim = |v: f64, max: u32| v.clamp(0.0, f64::from(max)) as u32;
    let x0 = lim(r.x.floor(), width);
    let y0 = lim(r.y.floor(), height);
    let x1 = lim((r.x + r.width).ceil(), width);
    let y1 = lim((r.y + r.height).ceil(), height);
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// Smallest step of 1, 2, 5, 10, 20, 50, ... image pixels whose lines are at least
/// [`MIN_GRID_SPACING`] output pixels apart at `scale`.
fn grid_step(scale: f64) -> u32 {
    let mut decade = 1_u64;
    loop {
        for m in [1_u64, 2, 5] {
            let step = decade * m;
            if step as f64 * scale >= MIN_GRID_SPACING || step >= u64::from(u32::MAX) / 10 {
                return step as u32;
            }
        }
        decade *= 10;
    }
}

/// The grid lines along one axis of a region starting at image pixel `start` and `len` pixels
/// long: each multiple of `step` inside it, as (image coordinate, output position).
fn grid_ticks(start: u32, len: u32, scale: f64, step: u32) -> Vec<(u32, i64)> {
    let first = start.div_ceil(step) * step;
    (first..start + len)
        .step_by(step as usize)
        .map(|c| (c, (f64::from(c - start) * scale).round() as i64))
        .collect()
}

/// A translucent one-pixel grid line across the whole picture: a column at `pos` if `vertical`,
/// else a row.
fn fill_line(img: &mut RgbaImage, pos: i64, vertical: bool) {
    let (w, h) = (i64::from(img.width()), i64::from(img.height()));
    if pos < 0 || pos >= if vertical { w } else { h } {
        return;
    }
    let n = if vertical { h } else { w };
    for i in 0..n {
        let (x, y) = if vertical { (pos, i) } else { (i, pos) } as (i64, i64);
        let p = img.get_pixel_mut(x as u32, y as u32);
        for (c, g) in p.0.iter_mut().zip(GRID_COLOUR) {
            let mix = u32::from(*c) * (255 - GRID_ALPHA) + u32::from(g) * GRID_ALPHA;
            *c = (mix / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::{CalibrationPoint, CalibrationSlot};
    use crate::overlay::{BLACK, dataset_colour};

    fn grey(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([200, 200, 200, 255]))
    }

    fn region(x: f64, y: f64, w: f64, h: f64) -> Option<CropRegion> {
        Some(CropRegion::new(x, y, w, h).unwrap())
    }

    #[test]
    fn grid_steps_are_nice_and_widely_spaced() {
        assert_eq!(grid_step(8.0), 20);
        assert_eq!(grid_step(1.0), 100);
        assert_eq!(grid_step(0.5), 200);
        assert_eq!(grid_step(100.0), 1);
        assert_eq!(grid_step(40.0), 5);
    }

    #[test]
    fn grid_ticks_are_multiples_of_the_step_in_image_coordinates() {
        // Region 105..205 at 2x, step 20: lines at image 120, 140, ..., 200.
        let t = grid_ticks(105, 100, 2.0, 20);
        let coords: Vec<u32> = t.iter().map(|&(c, _)| c).collect();
        assert_eq!(coords, vec![120, 140, 160, 180, 200]);
        assert_eq!(t[0].1, 30);
        assert_eq!(t[4].1, 190);
        // A line at the region's own origin sits at 0.
        assert_eq!(grid_ticks(100, 50, 2.0, 50)[0], (100, 0));
    }

    #[test]
    fn grid_lines_and_labels_land_at_the_tick_positions() {
        let p = Project::new("x");
        let (out, info) = render_agent_view(
            &p,
            &grey(400, 300),
            region(105.0, 45.0, 80.0, 60.0),
            Some(5.0),
            None,
        )
        .unwrap();
        assert_eq!((info.x, info.y, info.width, info.height), (105, 45, 80, 60));
        assert_eq!(info.scale, 5.0);
        assert_eq!(info.grid_step, 20);
        assert_eq!((out.width(), out.height()), (400, 300));
        let plain = Rgba([200, 200, 200, 255]);
        // Image x = 120 is the first vertical line: output column 75.
        assert_ne!(*out.get_pixel(75, 200), plain);
        assert_eq!(*out.get_pixel(74, 200), plain);
        assert_eq!(*out.get_pixel(76, 200), plain);
        // Image y = 60 is the first horizontal line: output row 75.
        assert_ne!(*out.get_pixel(300, 75), plain);
        assert_eq!(*out.get_pixel(300, 76), plain);
        // The x label "120" starts 3 px right of its line, at the top.
        let ink = |x0: u32, x1: u32, y0: u32, y1: u32| {
            (x0..x1).any(|x| (y0..y1).any(|y| out.get_pixel(x, y).0[..3] == [127, 0, 127]))
        };
        assert!(ink(78, 78 + 3 * 16, 2, 18), "x label right of its line");
        assert!(!ink(0, 70, 2, 18), "no x label left of the first line");
        // The y label "60" sits above its line, at the left edge.
        assert!(
            ink(2, 2 + 2 * 16, 75 - 18, 75 - 2),
            "y label above its line"
        );
    }

    #[test]
    fn region_is_clamped_or_refused() {
        let p = Project::new("x");
        let img = grey(100, 80);
        let (_, info) =
            render_agent_view(&p, &img, region(-20.0, 60.5, 500.0, 500.0), None, None).unwrap();
        assert_eq!((info.x, info.y, info.width, info.height), (0, 60, 100, 20));
        let r = render_agent_view(&p, &img, region(100.0, 0.0, 10.0, 10.0), None, None);
        assert_eq!(r.unwrap_err(), AgentViewError::OutsideImage);
        let r = render_agent_view(&p, &img, region(-50.0, -50.0, 40.0, 40.0), None, None);
        assert_eq!(r.unwrap_err(), AgentViewError::OutsideImage);
        let r = render_agent_view(&p, &img, None, Some(0.0), None);
        assert_eq!(r.unwrap_err(), AgentViewError::BadScale);
        let r = render_agent_view(&p, &img, None, None, Some(0));
        assert_eq!(r.unwrap_err(), AgentViewError::BadScale);
    }

    #[test]
    fn default_region_is_the_crop_then_the_whole_image() {
        let mut p = Project::new("x");
        let img = grey(200, 100);
        let (_, whole) = render_agent_view(&p, &img, None, None, None).unwrap();
        assert_eq!(
            (whole.x, whole.y, whole.width, whole.height),
            (0, 0, 200, 100)
        );
        p.set_crop(region(20.0, 10.0, 60.0, 40.0)).unwrap();
        let (_, cropped) = render_agent_view(&p, &img, None, None, None).unwrap();
        assert_eq!(
            (cropped.x, cropped.y, cropped.width, cropped.height),
            (20, 10, 60, 40)
        );
    }

    #[test]
    fn output_is_capped_and_scale_reported() {
        let p = Project::new("x");
        let img = grey(3000, 1000);
        let (out, info) = render_agent_view(&p, &img, None, None, None).unwrap();
        assert!(out.width() <= DEFAULT_MAX_SIZE && out.height() <= DEFAULT_MAX_SIZE);
        assert_eq!(out.width(), DEFAULT_MAX_SIZE);
        assert!((info.scale - 1568.0 / 3000.0).abs() < 1e-12);
        // An explicit zoom over the cap is reduced.
        let (out, info) = render_agent_view(
            &p,
            &img,
            region(0.0, 0.0, 500.0, 500.0),
            Some(10.0),
            Some(1000),
        )
        .unwrap();
        assert_eq!((out.width(), out.height()), (1000, 1000));
        assert_eq!(info.scale, 2.0);
        // A small region is enlarged at most 8x without an explicit zoom.
        let (_, info) =
            render_agent_view(&p, &img, region(0.0, 0.0, 20.0, 10.0), None, None).unwrap();
        assert_eq!(info.scale, 8.0);
    }

    #[test]
    fn scaling_is_nearest_neighbour() {
        let mut img = grey(10, 10);
        img.put_pixel(4, 5, Rgba([10, 20, 30, 255]));
        let p = Project::new("x");
        // Zoom 100: step 1, lines every 100 output px = every image pixel; sample inside a block.
        let (out, _) =
            render_agent_view(&p, &img, region(3.0, 4.0, 3.0, 3.0), Some(100.0), Some(300))
                .unwrap();
        assert_eq!((out.width(), out.height()), (300, 300));
        assert_eq!(*out.get_pixel(150, 150), Rgba([10, 20, 30, 255]));
        assert_eq!(*out.get_pixel(50, 150), Rgba([200, 200, 200, 255]));
    }

    #[test]
    fn marks_appear_at_the_scaled_positions() {
        let mut p = Project::new("x");
        let a = p.add_dataset("a").unwrap();
        p.add_point(a, 130.0, 70.0).unwrap();
        p.calibration
            .set_point(
                CalibrationSlot::X1,
                CalibrationPoint {
                    px: 110.0,
                    py: 100.0,
                    value: 0.0,
                },
            )
            .unwrap();
        let img = grey(400, 300);
        // Region from (100, 50), 3x: the Point is at output (90, 60), the cross at (30, 150).
        let (out, _) =
            render_agent_view(&p, &img, region(100.0, 50.0, 100.0, 100.0), Some(3.0), None)
                .unwrap();
        assert_eq!(*out.get_pixel(90, 60), dataset_colour(0));
        assert_eq!(*out.get_pixel(30 - 4, 150), BLACK);
        assert_eq!(*out.get_pixel(30, 150 + 4), BLACK);
        // A Point outside the region draws nothing and does not panic.
        p.add_point(a, 5000.0, -5000.0).unwrap();
        render_agent_view(&p, &img, region(100.0, 50.0, 100.0, 100.0), Some(3.0), None).unwrap();
    }

    #[test]
    fn trace_zones_of_the_asked_dataset_are_tinted_green_and_red() {
        use crate::project::{ZoneMode, ZoneShape, ZoneStamp};
        let img = grey(100, 80);
        let mut p = Project::new("x");
        let a = p.add_dataset("a").unwrap();
        let b = p.add_dataset("b").unwrap();
        let rect = |mode, x, w| ZoneStamp {
            mode,
            shape: ZoneShape::Rect {
                x,
                y: 0.0,
                width: w,
                height: 80.0,
            },
        };
        // Dataset a: include x 10..40, then exclude x 30..60 over it, erase x 50..60.
        p.add_zone(a, rect(ZoneMode::Include, 10.0, 30.0)).unwrap();
        p.add_zone(a, rect(ZoneMode::Exclude, 30.0, 30.0)).unwrap();
        p.add_zone(a, rect(ZoneMode::Erase, 50.0, 10.0)).unwrap();
        p.add_zone(b, rect(ZoneMode::Include, 70.0, 20.0)).unwrap();
        let region = region(0.0, 0.0, 100.0, 80.0);
        let view = |zones_of| {
            render_agent_view_with_zones(&p, &img, region, Some(1.0), None, zones_of)
                .unwrap()
                .0
        };
        let (plain, shown) = (view(None), view(Some(a)));
        // Pick pixels clear of the grid lines (multiples of 100 at this scale).
        let at = |img: &RgbaImage, x, y| img.get_pixel(x, y).0;
        assert_eq!(at(&plain, 20, 40), [200, 200, 200, 255]);
        let green = at(&shown, 20, 40);
        assert!(green[1] > green[0] && green[1] > green[2], "{green:?}");
        assert!(green[3] == 255, "tinted, not replaced: {green:?}");
        let red = at(&shown, 35, 40);
        assert!(red[0] > red[1] && red[0] > red[2], "{red:?}");
        let red = at(&shown, 45, 40);
        assert!(red[0] > red[1] && red[0] > red[2], "{red:?}");
        // Erased, outside every stamp, and another dataset's zone: left alone.
        for x in [5, 55, 80] {
            assert_eq!(at(&shown, x, 40), at(&plain, x, 40), "x {x}");
        }
        // The other dataset's zones show for it only; none given, none drawn; an unknown index
        // is quietly nothing.
        assert_ne!(at(&view(Some(b)), 80, 40), at(&plain, 80, 40));
        assert_eq!(at(&view(Some(b)), 20, 40), at(&plain, 20, 40));
        assert_eq!(view(Some(9)), plain);
        // Rendering only part of the image keeps the tint where it belongs.
        let (part, _) = render_agent_view_with_zones(
            &p,
            &img,
            self::region(25.0, 0.0, 30.0, 30.0),
            Some(1.0),
            None,
            Some(a),
        )
        .unwrap();
        // Output x 5 is image x 30 (included, then excluded from 30): red; output x 1 is x 26.
        assert!(at(&part, 10, 10)[0] > at(&part, 10, 10)[1]);
    }

    #[test]
    fn writes_a_sample_when_asked() {
        let Ok(out) = std::env::var("DIGIPLOT_SAMPLE_AGENT_VIEW") else {
            return;
        };
        let mut img = grey(600, 450);
        for x in 0..600 {
            img.put_pixel(x, 420, Rgba([60, 60, 60, 255]));
        }
        for y in 0..450 {
            img.put_pixel(100, y, Rgba([60, 60, 60, 255]));
        }
        let mut p = Project::new("Fig. 7");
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
        for (px, py) in [
            (180.0, 380.0),
            (260.0, 300.0),
            (340.0, 250.0),
            (480.0, 120.0),
        ] {
            p.add_point(a, px, py).unwrap();
        }
        let (view, _) = render_agent_view(&p, &img, None, None, None).unwrap();
        view.save(&out).unwrap();
        let (zoomed, _) =
            render_agent_view(&p, &img, region(80.0, 340.0, 140.0, 100.0), None, None).unwrap();
        zoomed.save(format!("{out}.zoom.png")).unwrap();
    }
}
