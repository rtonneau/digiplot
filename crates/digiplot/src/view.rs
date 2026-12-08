//! Screen ↔ image coordinate mapping for the canvas: zoom, pan, fit and the Crop region.
//!
//! Pure Rust, no Slint, so it is unit-tested. Screen coordinates are logical pixels relative to
//! the canvas's top-left corner; image coordinates are pixels of the full source image (y down),
//! the same space as everything stored in a Project. The mapping is
//! `screen = image * zoom + offset`; the Crop region only changes what is shown and what
//! [`View::fit`] frames, never the mapping's space.

use digiplot_core::{CropRegion, ZoneCell, ZoneMask};

/// Smallest and largest zoom (screen pixels per image pixel).
pub const MIN_ZOOM: f64 = 0.01;
pub const MAX_ZOOM: f64 = 64.0;

/// Free space kept around the region by [`View::fit`], in screen pixels on each side.
pub const FIT_MARGIN: f64 = 12.0;

/// A drag shorter than this on either side (in image pixels) sets no Crop region.
pub const MIN_CROP_SIZE: f64 = 2.0;

/// Side of the Loupe's square, in screen pixels.
pub const LOUPE_SIZE: f64 = 160.0;

/// Free space between the pointer and the Loupe, in screen pixels.
pub const LOUPE_GAP: f64 = 20.0;

/// The Loupe magnifications the side panel offers; 0 is off.
pub const LOUPE_FACTORS: [u8; 4] = [0, 2, 4, 8];

/// The Loupe magnification at start (not saved in the Project).
pub const DEFAULT_LOUPE_FACTOR: u8 = 4;

/// A rectangle, in image or screen pixels depending on where it comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The rectangle spanned by two opposite corners, in either order.
    pub fn from_corners(a: (f64, f64), b: (f64, f64)) -> Self {
        Self::new(
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )
    }

    /// The common part of two rectangles, if they overlap with a positive area.
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

impl From<CropRegion> for Rect {
    fn from(c: CropRegion) -> Self {
        Rect::new(c.x, c.y, c.width, c.height)
    }
}

/// Zoom factor for a mouse-wheel step: positive `delta_y` (wheel away from the user) zooms in.
/// One wheel notch (60 logical pixels in Slint's winit backend) zooms by 1.2.
pub fn wheel_factor(delta_y: f64) -> f64 {
    if !delta_y.is_finite() {
        return 1.0;
    }
    1.2_f64.powf(delta_y / 60.0).clamp(0.25, 4.0)
}

/// Where one side of the Loupe starts along an axis of length `extent`: just after the pointer
/// (`gap` away), flipped to just before it when that would stick out, then kept inside
/// `0..extent` (at 0 if the Loupe is larger than the canvas).
fn loupe_axis(pointer: f64, extent: f64, size: f64, gap: f64) -> f64 {
    let after = pointer + gap;
    let start = if after + size <= extent {
        after
    } else {
        pointer - gap - size
    };
    start.min(extent - size).max(0.0)
}

/// Top-left corner of the Loupe's `size` square for a pointer at `pointer`, on a canvas of
/// `canvas` (width, height): below and right of the pointer, flipped to the other side of it near
/// the right and bottom edges, and always inside the canvas.
pub fn loupe_origin(pointer: (f64, f64), canvas: (f64, f64), size: f64, gap: f64) -> (f64, f64) {
    (
        loupe_axis(pointer.0, canvas.0, size, gap),
        loupe_axis(pointer.1, canvas.1, size, gap),
    )
}

/// Whether the Loupe is shown: it needs a magnification (`factor` above 0) and a pointer over the
/// canvas, and in a mode where the user aims (`aiming`: Calibrate and Pick) unless `always`.
pub fn loupe_visible(factor: u8, always: bool, aiming: bool, over_canvas: bool) -> bool {
    factor > 0 && over_canvas && (aiming || always)
}

/// What the window needs to draw the Loupe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loupe {
    /// Top-left corner on the canvas, in screen pixels (see [`loupe_origin`]).
    pub x: f64,
    pub y: f64,
    /// Screen pixels per image pixel inside the Loupe: the view's zoom times the magnification.
    pub zoom: f64,
    /// The image pixel at the Loupe's centre: the one under the pointer.
    pub image_x: f64,
    pub image_y: f64,
}

/// The canvas view of one image: zoom, offset, viewport size and the region shown.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    image: Rect,
    region: Rect,
    viewport: (f64, f64),
    zoom: f64,
    offset: (f64, f64),
}

impl View {
    /// A view of a `width` × `height` image at zoom 1, with no Crop region and no viewport yet.
    pub fn new(width: f64, height: f64) -> Self {
        let image = Rect::new(0.0, 0.0, width.max(1.0), height.max(1.0));
        Self {
            image,
            region: image,
            viewport: (0.0, 0.0),
            zoom: 1.0,
            offset: (0.0, 0.0),
        }
    }

    /// The full image, as a rectangle in image pixels.
    pub fn image(&self) -> Rect {
        self.image
    }

    /// The region shown: the Crop region (within the image) if set, else the whole image.
    pub fn region(&self) -> Rect {
        self.region
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// Screen position of image pixel (0, 0).
    pub fn offset(&self) -> (f64, f64) {
        self.offset
    }

    /// Set the canvas size in screen pixels. The mapping is unchanged; call [`View::fit`] to
    /// re-frame.
    pub fn set_viewport(&mut self, width: f64, height: f64) {
        self.viewport = (width.max(0.0), height.max(0.0));
    }

    /// Show only `crop` (clipped to the image), or the whole image for `None` or a crop outside
    /// it. The mapping is unchanged; call [`View::fit`] to frame the new region.
    pub fn set_crop(&mut self, crop: Option<Rect>) {
        self.region = crop
            .and_then(|c| c.intersect(&self.image))
            .unwrap_or(self.image);
    }

    /// Zoom and centre so the region fills the viewport, less [`FIT_MARGIN`]. Without a usable
    /// viewport it does nothing.
    pub fn fit(&mut self) {
        let (vw, vh) = self.viewport;
        let avail_w = vw - 2.0 * FIT_MARGIN;
        let avail_h = vh - 2.0 * FIT_MARGIN;
        if avail_w <= 0.0 || avail_h <= 0.0 {
            return;
        }
        let r = self.region;
        self.zoom = (avail_w / r.width)
            .min(avail_h / r.height)
            .clamp(MIN_ZOOM, MAX_ZOOM);
        self.offset = (
            (vw - r.width * self.zoom) / 2.0 - r.x * self.zoom,
            (vh - r.height * self.zoom) / 2.0 - r.y * self.zoom,
        );
    }

    /// Multiply the zoom by `factor` (clamped to [`MIN_ZOOM`]..[`MAX_ZOOM`]), keeping the image
    /// point under the screen point `(sx, sy)` where it is.
    pub fn zoom_at(&mut self, sx: f64, sy: f64, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let (ix, iy) = self.screen_to_image(sx, sy);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.offset = (sx - ix * self.zoom, sy - iy * self.zoom);
    }

    /// Move the image by `(dx, dy)` screen pixels.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.offset.0 += dx;
        self.offset.1 += dy;
    }

    pub fn screen_to_image(&self, sx: f64, sy: f64) -> (f64, f64) {
        (
            (sx - self.offset.0) / self.zoom,
            (sy - self.offset.1) / self.zoom,
        )
    }

    pub fn image_to_screen(&self, ix: f64, iy: f64) -> (f64, f64) {
        (
            ix * self.zoom + self.offset.0,
            iy * self.zoom + self.offset.1,
        )
    }

    /// The Loupe for a pointer at the screen point `pointer`, magnifying the view by `factor`.
    pub fn loupe(&self, pointer: (f64, f64), factor: u8) -> Loupe {
        let (x, y) = loupe_origin(pointer, self.viewport, LOUPE_SIZE, LOUPE_GAP);
        let (image_x, image_y) = self.screen_to_image(pointer.0, pointer.1);
        Loupe {
            x,
            y,
            zoom: self.zoom * f64::from(factor),
            image_x,
            image_y,
        }
    }

    /// True if the screen point lies on the shown region (edges included).
    pub fn shows(&self, sx: f64, sy: f64) -> bool {
        let (ix, iy) = self.screen_to_image(sx, sy);
        let r = self.region;
        ix >= r.x && ix <= r.x + r.width && iy >= r.y && iy <= r.y + r.height
    }

    /// The image rectangle a drag between two screen points covers, clipped to the shown region
    /// (not snapped: the rectangle shown while dragging).
    pub fn drag_area(&self, a: (f64, f64), b: (f64, f64)) -> Option<Rect> {
        Rect::from_corners(
            self.screen_to_image(a.0, a.1),
            self.screen_to_image(b.0, b.1),
        )
        .intersect(&self.region)
    }

    /// The Crop region a drag between two screen points sets: [`View::drag_area`] with its edges
    /// rounded to whole image pixels. `None` if under [`MIN_CROP_SIZE`] pixels on a side, or
    /// off the region.
    pub fn drag_rect(&self, a: (f64, f64), b: (f64, f64)) -> Option<Rect> {
        let r = self.drag_area(a, b)?;
        let (x0, y0) = (r.x.round(), r.y.round());
        let (x1, y1) = ((r.x + r.width).round(), (r.y + r.height).round());
        let r = Rect::new(x0, y0, x1 - x0, y1 - y0);
        (r.width >= MIN_CROP_SIZE && r.height >= MIN_CROP_SIZE).then_some(r)
    }
}

/// Translucent colours of the Trace zone overlay (RGBA): green where Auto-trace searches,
/// red where it never does.
pub const ZONE_INCLUDE_RGBA: [u8; 4] = [0, 190, 60, 110];
pub const ZONE_EXCLUDE_RGBA: [u8; 4] = [230, 30, 30, 110];

/// The Trace zones of a [`ZoneMask`] as an RGBA picture of its region, one pixel per image pixel
/// (open pixels transparent), placed at `region` in image pixels. `None` for an empty region or
/// one with no included or excluded pixel.
pub fn zone_overlay(mask: &ZoneMask) -> Option<(Rect, Vec<u8>)> {
    let (x0, y0, w, h) = mask.region();
    if w == 0 || h == 0 {
        return None;
    }
    let mut pixels = vec![0u8; w * h * 4];
    let mut any = false;
    for y in 0..h {
        for x in 0..w {
            let rgba = match mask.cell(x0 + x, y0 + y) {
                ZoneCell::Include => ZONE_INCLUDE_RGBA,
                ZoneCell::Exclude => ZONE_EXCLUDE_RGBA,
                ZoneCell::Open => continue,
            };
            let at = (y * w + x) * 4;
            pixels[at..at + 4].copy_from_slice(&rgba);
            any = true;
        }
    }
    any.then(|| (Rect::new(x0 as f64, y0 as f64, w as f64, h as f64), pixels))
}

/// Narrowest and widest a tab gets, in logical pixels: tabs share the strip, shrinking to the
/// minimum.
pub const TAB_MIN_WIDTH: f64 = 100.0;
pub const TAB_MAX_WIDTH: f64 = 220.0;

/// Width of the `+` and the ▾ buttons at the end of the tab strip (the window draws both).
pub const TAB_BUTTON_WIDTH: f64 = 32.0;

/// How the tab strip is laid out: every tab `tab_width` wide, only `visible` of them shown, from
/// tab `first` on, and the ▾ button (the list of every tab) when some are hidden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabStrip {
    pub tab_width: f64,
    pub first: usize,
    pub visible: usize,
    pub overflow: bool,
}

/// Lay out `count` tabs in a strip `strip` pixels wide, the `+` button after the last shown tab.
/// Tabs shrink from [`TAB_MAX_WIDTH`] to [`TAB_MIN_WIDTH`] to fit; past that the strip shows what
/// fits (at least one tab), reserves the ▾ button and keeps the `active` tab shown: it moves the
/// first shown tab (`first` is where the strip was) only when the active tab is out of sight.
pub fn tab_strip(count: usize, active: usize, strip: f64, first: usize) -> TabStrip {
    if count == 0 {
        return TabStrip {
            tab_width: TAB_MAX_WIDTH,
            first: 0,
            visible: 0,
            overflow: false,
        };
    }
    let room = (strip - TAB_BUTTON_WIDTH).max(0.0);
    let overflow = count as f64 * TAB_MIN_WIDTH > room;
    let room = if overflow {
        (room - TAB_BUTTON_WIDTH).max(0.0)
    } else {
        room
    };
    let visible = if overflow {
        ((room / TAB_MIN_WIDTH).floor() as usize).clamp(1, count)
    } else {
        count
    };
    let tab_width = (room / visible as f64).clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH);
    let mut first = first.min(count - visible);
    if active < first {
        first = active;
    } else if active >= first + visible {
        first = (active + 1).saturating_sub(visible);
    }
    TabStrip {
        tab_width,
        first,
        visible,
        overflow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zone_overlay_paints_include_green_and_exclude_red_over_the_crop_region() {
        use digiplot_core::{Point, ZoneMode, ZoneShape, ZoneStamp, rasterise_zones};
        let rect = |mode, x| ZoneStamp {
            mode,
            shape: ZoneShape::Rect {
                x,
                y: 2.0,
                width: 2.0,
                height: 2.0,
            },
        };
        let crop = CropRegion::new(2.0, 1.0, 6.0, 5.0).unwrap();
        let zones = [rect(ZoneMode::Include, 2.0), rect(ZoneMode::Exclude, 5.0)];
        let mask = rasterise_zones(&zones, Some(crop), 10, 8);
        let (at, pixels) = zone_overlay(&mask).unwrap();
        assert_eq!(at, Rect::new(2.0, 1.0, 6.0, 5.0));
        assert_eq!(pixels.len(), 6 * 5 * 4);
        let pixel = |x: usize, y: usize| {
            let i = ((y - 1) * 6 + (x - 2)) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        assert_eq!(pixel(2, 2), ZONE_INCLUDE_RGBA);
        assert_eq!(pixel(3, 3), ZONE_INCLUDE_RGBA);
        assert_eq!(pixel(5, 2), ZONE_EXCLUDE_RGBA);
        assert_eq!(pixel(4, 2), [0, 0, 0, 0]);
        assert_eq!(pixel(7, 5), [0, 0, 0, 0]);

        // An erase over the include leaves it open; with nothing left there is no overlay.
        let erase = ZoneStamp {
            mode: ZoneMode::Erase,
            shape: ZoneShape::Stroke {
                points: vec![Point { px: 0.0, py: 0.0 }, Point { px: 9.0, py: 7.0 }],
                radius: 20.0,
            },
        };
        let mask = rasterise_zones(&[zones[0].clone(), erase], Some(crop), 10, 8);
        assert!(zone_overlay(&mask).is_none());
        assert!(zone_overlay(&rasterise_zones(&[], None, 10, 8)).is_none());
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn close2(a: (f64, f64), b: (f64, f64)) -> bool {
        close(a.0, b.0) && close(a.1, b.1)
    }

    /// The shown region, in screen pixels.
    fn region_on_screen(v: &View) -> Rect {
        let r = v.region();
        let (x, y) = v.image_to_screen(r.x, r.y);
        Rect::new(x, y, r.width * v.zoom(), r.height * v.zoom())
    }

    fn view(w: f64, h: f64, vw: f64, vh: f64) -> View {
        let mut v = View::new(w, h);
        v.set_viewport(vw, vh);
        v
    }

    #[test]
    fn mapping_round_trips() {
        let mut v = view(400.0, 300.0, 800.0, 600.0);
        v.zoom_at(10.0, 20.0, 2.5);
        v.pan(-37.0, 12.5);
        for &(ix, iy) in &[(0.0, 0.0), (123.4, 56.7), (400.0, 300.0), (-5.0, 1e4)] {
            let (sx, sy) = v.image_to_screen(ix, iy);
            assert!(close2(v.screen_to_image(sx, sy), (ix, iy)));
        }
    }

    #[test]
    fn new_view_is_identity() {
        let v = View::new(100.0, 50.0);
        assert!(close2(v.screen_to_image(12.0, 34.0), (12.0, 34.0)));
        assert_eq!(v.region(), Rect::new(0.0, 0.0, 100.0, 50.0));
    }

    #[test]
    fn fit_centres_the_image_with_a_margin() {
        // A wide image in a square viewport: width is the limiting side.
        let mut v = view(1000.0, 500.0, 624.0, 624.0);
        v.fit();
        assert!(close(v.zoom(), 0.6));
        let s = region_on_screen(&v);
        assert!(close(s.x, FIT_MARGIN) && close(s.width, 600.0));
        assert!(close(s.y + s.height / 2.0, 312.0), "centred vertically");
        // A tall image: height limits.
        let mut v = view(100.0, 400.0, 824.0, 424.0);
        v.fit();
        assert!(close(v.zoom(), 1.0));
        let s = region_on_screen(&v);
        assert!(close(s.y, FIT_MARGIN) && close(s.x + s.width / 2.0, 412.0));
    }

    #[test]
    fn fit_without_viewport_does_nothing() {
        let mut v = View::new(100.0, 100.0);
        v.pan(5.0, 5.0);
        let before = v.clone();
        v.fit();
        assert_eq!(v, before);
        v.set_viewport(10.0, 10.0); // smaller than the margins
        v.fit();
        assert_eq!(v.offset(), before.offset());
    }

    #[test]
    fn zoom_at_keeps_the_point_under_the_cursor() {
        let mut v = view(400.0, 300.0, 800.0, 600.0);
        v.fit();
        let cursor = (321.0, 123.0);
        let under = v.screen_to_image(cursor.0, cursor.1);
        v.zoom_at(cursor.0, cursor.1, 3.0);
        assert!(close2(v.screen_to_image(cursor.0, cursor.1), under));
        v.zoom_at(cursor.0, cursor.1, 0.1);
        assert!(close2(v.screen_to_image(cursor.0, cursor.1), under));
    }

    #[test]
    fn zoom_is_clamped_and_bad_factors_ignored() {
        let mut v = view(400.0, 300.0, 800.0, 600.0);
        v.zoom_at(0.0, 0.0, 1e9);
        assert!(close(v.zoom(), MAX_ZOOM));
        v.zoom_at(0.0, 0.0, 1e-12);
        assert!(close(v.zoom(), MIN_ZOOM));
        let before = v.clone();
        v.zoom_at(5.0, 5.0, 0.0);
        v.zoom_at(5.0, 5.0, -2.0);
        v.zoom_at(5.0, 5.0, f64::NAN);
        assert_eq!(v, before);
    }

    #[test]
    fn pan_moves_in_screen_pixels() {
        let mut v = view(400.0, 300.0, 800.0, 600.0);
        v.zoom_at(0.0, 0.0, 2.0);
        let before = v.image_to_screen(10.0, 10.0);
        v.pan(30.0, -20.0);
        let after = v.image_to_screen(10.0, 10.0);
        assert!(close2(after, (before.0 + 30.0, before.1 - 20.0)));
    }

    #[test]
    fn crop_changes_what_fit_frames_not_the_space() {
        let mut v = view(1000.0, 1000.0, 224.0, 124.0);
        v.set_crop(Some(Rect::new(300.0, 400.0, 200.0, 100.0)));
        v.fit();
        assert!(close(v.zoom(), 1.0));
        // The crop's top-left lands at the margin; screen maps back to full-image pixels.
        assert!(close2(
            v.image_to_screen(300.0, 400.0),
            (FIT_MARGIN, FIT_MARGIN)
        ));
        assert!(close2(
            v.screen_to_image(FIT_MARGIN + 5.0, FIT_MARGIN + 7.0),
            (305.0, 407.0)
        ));
        assert!(v.shows(FIT_MARGIN + 1.0, FIT_MARGIN + 1.0));
        assert!(!v.shows(FIT_MARGIN - 1.0, FIT_MARGIN + 1.0));
        // Clearing it frames the whole image again.
        v.set_crop(None);
        v.fit();
        assert_eq!(v.region(), v.image());
        assert!(close(v.zoom(), 0.1));
    }

    #[test]
    fn crop_is_clipped_to_the_image() {
        let mut v = View::new(100.0, 100.0);
        v.set_crop(Some(Rect::new(80.0, -10.0, 50.0, 30.0)));
        assert_eq!(v.region(), Rect::new(80.0, 0.0, 20.0, 20.0));
        v.set_crop(Some(Rect::new(200.0, 200.0, 10.0, 10.0)));
        assert_eq!(
            v.region(),
            v.image(),
            "a crop outside the image shows the image"
        );
    }

    #[test]
    fn crop_region_converts_to_rect() {
        let c = CropRegion::new(1.0, 2.0, 3.0, 4.0).unwrap();
        assert_eq!(Rect::from(c), Rect::new(1.0, 2.0, 3.0, 4.0));
    }

    #[test]
    fn drag_rect_maps_and_clips() {
        let mut v = view(200.0, 100.0, 424.0, 224.0);
        v.fit(); // zoom 2, image at (12, 12)
        assert!(close(v.zoom(), 2.0));
        // Corners in either order give the same rectangle.
        let r = v.drag_rect((112.0, 62.0), (32.0, 22.0)).unwrap();
        assert_eq!(r, Rect::new(10.0, 5.0, 40.0, 20.0));
        assert_eq!(v.drag_rect((32.0, 22.0), (112.0, 62.0)), Some(r));
        // Past the image edge: clipped to it.
        let r = v.drag_rect((0.0, 0.0), (52.0, 32.0)).unwrap();
        assert_eq!(r, Rect::new(0.0, 0.0, 20.0, 10.0));
        // Too small, or entirely outside: none.
        assert_eq!(v.drag_rect((30.0, 30.0), (32.0, 60.0)), None);
        assert_eq!(v.drag_rect((0.0, 0.0), (5.0, 5.0)), None);
        // Edges are rounded to whole pixels; the drag area itself is not.
        let a = v.drag_area((33.2, 22.0), (112.6, 62.0)).unwrap();
        assert!(close(a.x, 10.6) && close(a.width, 39.7));
        let r = v.drag_rect((33.2, 22.0), (112.6, 62.0)).unwrap();
        assert_eq!(r, Rect::new(11.0, 5.0, 39.0, 20.0));
    }

    #[test]
    fn drag_rect_stays_inside_the_crop() {
        let mut v = view(1000.0, 1000.0, 224.0, 124.0);
        v.set_crop(Some(Rect::new(300.0, 400.0, 200.0, 100.0)));
        v.fit();
        let r = v.drag_rect((0.0, 0.0), (500.0, 500.0)).unwrap();
        assert_eq!(r, Rect::new(300.0, 400.0, 200.0, 100.0));
    }

    #[test]
    fn rect_helpers() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(
            a.intersect(&Rect::new(5.0, 5.0, 10.0, 10.0)),
            Some(Rect::new(5.0, 5.0, 5.0, 5.0))
        );
        assert_eq!(a.intersect(&Rect::new(10.0, 0.0, 5.0, 5.0)), None);
        assert_eq!(
            Rect::from_corners((3.0, 9.0), (1.0, 2.0)),
            Rect::new(1.0, 2.0, 2.0, 7.0)
        );
    }

    const CANVAS: (f64, f64) = (800.0, 600.0);

    fn origin(pointer: (f64, f64)) -> (f64, f64) {
        loupe_origin(pointer, CANVAS, LOUPE_SIZE, LOUPE_GAP)
    }

    #[test]
    fn loupe_sits_below_right_of_the_pointer() {
        assert_eq!(origin((100.0, 50.0)), (100.0 + LOUPE_GAP, 50.0 + LOUPE_GAP));
        assert_eq!(origin((0.0, 0.0)), (LOUPE_GAP, LOUPE_GAP));
    }

    #[test]
    fn loupe_flips_at_the_right_and_bottom_edges() {
        // Fits exactly: no flip. One pixel more: flips to the left of the pointer.
        let fits = CANVAS.0 - LOUPE_SIZE - LOUPE_GAP;
        assert_eq!(origin((fits, 50.0)).0, fits + LOUPE_GAP);
        assert_eq!(
            origin((fits + 1.0, 50.0)).0,
            fits + 1.0 - LOUPE_GAP - LOUPE_SIZE
        );
        // Bottom edge flips upwards.
        let fits = CANVAS.1 - LOUPE_SIZE - LOUPE_GAP;
        assert_eq!(origin((100.0, fits)).1, fits + LOUPE_GAP);
        assert_eq!(
            origin((100.0, fits + 1.0)).1,
            fits + 1.0 - LOUPE_GAP - LOUPE_SIZE
        );
        // The far corner flips both ways, and then clears the pointer.
        let (x, y) = origin((790.0, 590.0));
        assert_eq!(
            (x, y),
            (
                790.0 - LOUPE_GAP - LOUPE_SIZE,
                590.0 - LOUPE_GAP - LOUPE_SIZE
            )
        );
        assert!(x + LOUPE_SIZE < 790.0 && y + LOUPE_SIZE < 590.0);
    }

    #[test]
    fn loupe_stays_inside_the_canvas() {
        // Every pointer position, including ones past the edges, keeps the square inside.
        for px in (-50..=850).step_by(25) {
            for py in (-50..=650).step_by(25) {
                let (x, y) = origin((f64::from(px), f64::from(py)));
                assert!(x >= 0.0 && x + LOUPE_SIZE <= CANVAS.0, "x at {px}");
                assert!(y >= 0.0 && y + LOUPE_SIZE <= CANVAS.1, "y at {py}");
            }
        }
        // A canvas smaller than the Loupe pins it to the top-left corner.
        assert_eq!(
            loupe_origin((50.0, 50.0), (100.0, 100.0), LOUPE_SIZE, LOUPE_GAP),
            (0.0, 0.0)
        );
    }

    #[test]
    fn loupe_does_not_cover_the_pointer_when_there_is_room() {
        for px in (0..=800).step_by(20) {
            for py in (0..=600).step_by(20) {
                let p = (f64::from(px), f64::from(py));
                let (x, y) = origin(p);
                let covers = p.0 >= x && p.0 <= x + LOUPE_SIZE && p.1 >= y && p.1 <= y + LOUPE_SIZE;
                assert!(!covers, "pointer {p:?} under the Loupe at ({x}, {y})");
            }
        }
    }

    #[test]
    fn loupe_visibility_rules() {
        // Aiming modes show it; other modes only with "Always show".
        assert!(loupe_visible(4, false, true, true));
        assert!(!loupe_visible(4, false, false, true));
        assert!(loupe_visible(4, true, false, true));
        // Off, or the pointer away from the canvas: hidden whatever the rest says.
        assert!(!loupe_visible(0, true, true, true));
        assert!(!loupe_visible(4, true, true, false));
    }

    #[test]
    fn loupe_factors() {
        assert_eq!(LOUPE_FACTORS, [0, 2, 4, 8]);
        assert!(LOUPE_FACTORS.contains(&DEFAULT_LOUPE_FACTOR));
        assert_eq!(DEFAULT_LOUPE_FACTOR, 4);
    }

    #[test]
    fn loupe_magnifies_the_view_around_the_pointer() {
        let mut v = view(400.0, 300.0, 800.0, 600.0);
        v.zoom_at(0.0, 0.0, 2.5);
        v.pan(-37.0, 12.5);
        let pointer = (321.0, 123.0);
        let l = v.loupe(pointer, 8);
        assert!(close(l.zoom, v.zoom() * 8.0));
        assert!(close2(
            (l.image_x, l.image_y),
            v.screen_to_image(pointer.0, pointer.1)
        ));
        assert_eq!((l.x, l.y), origin(pointer));
    }

    #[test]
    fn wheel_factor_per_notch() {
        assert!(close(wheel_factor(60.0), 1.2));
        assert!(close(wheel_factor(-60.0), 1.0 / 1.2));
        assert!(close(wheel_factor(0.0), 1.0));
        assert!(close(wheel_factor(1e6), 4.0));
        assert!(close(wheel_factor(f64::NAN), 1.0));
    }

    #[test]
    fn few_tabs_share_the_strip_up_to_the_maximum_width_with_no_overflow_button() {
        let strip = tab_strip(3, 0, 1000.0, 0);
        assert_eq!(
            strip,
            TabStrip {
                tab_width: TAB_MAX_WIDTH,
                first: 0,
                visible: 3,
                overflow: false
            }
        );
        // Tabs shrink to share a narrower strip, the `+` button taking its part.
        let strip = tab_strip(6, 5, 700.0, 0);
        assert!(!strip.overflow && strip.visible == 6);
        assert!((strip.tab_width - (700.0 - TAB_BUTTON_WIDTH) / 6.0).abs() < 1e-9);
        assert!(strip.tab_width >= TAB_MIN_WIDTH);
        // One tab fills at most the maximum; none (impossible, but safe) shows nothing.
        assert_eq!(tab_strip(1, 0, 1000.0, 0).tab_width, TAB_MAX_WIDTH);
        assert_eq!(tab_strip(0, 0, 1000.0, 0).visible, 0);
    }

    #[test]
    fn past_the_minimum_width_the_strip_shows_what_fits_and_the_list_button_takes_the_rest() {
        // 700 px: room for the `+` and the ▾ buttons leaves 636, six tabs of 100.
        let strip = tab_strip(10, 0, 700.0, 0);
        assert!(strip.overflow);
        assert_eq!((strip.first, strip.visible), (0, 6));
        assert!((strip.tab_width - 636.0 / 6.0).abs() < 1e-9);
        assert!(strip.tab_width >= TAB_MIN_WIDTH);
        // Exactly full is not an overflow; one more tab is.
        let room = 5.0 * TAB_MIN_WIDTH + TAB_BUTTON_WIDTH;
        assert!(!tab_strip(5, 0, room, 0).overflow);
        assert!(tab_strip(6, 0, room, 0).overflow);
        // A strip too narrow for one tab still shows one, at the minimum width.
        let tiny = tab_strip(4, 2, 50.0, 0);
        assert_eq!(
            (tiny.visible, tiny.first, tiny.tab_width),
            (1, 2, TAB_MIN_WIDTH)
        );
        assert!(tab_strip(4, 0, 0.0, 0).visible == 1);
    }

    #[test]
    fn the_active_tab_stays_shown_and_the_strip_scrolls_only_when_it_has_to() {
        let at = |active, first| tab_strip(10, active, 700.0, first).first;
        // Shown tabs 0..6: moving inside them scrolls nothing.
        assert_eq!(at(3, 0), 0);
        assert_eq!(at(5, 0), 0);
        // Past the right end: the active tab becomes the last one shown.
        assert_eq!(at(6, 0), 1);
        assert_eq!(at(9, 0), 4);
        // Back inside the shown tabs (2..8): the strip stays.
        assert_eq!(at(3, 2), 2);
        assert_eq!(at(7, 2), 2);
        // Past the left end: the active tab becomes the first one shown.
        assert_eq!(at(1, 2), 1);
        // Closing tabs leaves no empty room on the right.
        assert_eq!(tab_strip(8, 7, 700.0, 4).first, 2);
        assert_eq!(tab_strip(5, 1, 700.0, 4).first, 0);
    }
}
