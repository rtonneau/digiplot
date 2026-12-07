//! Screen ↔ image coordinate mapping for the canvas: zoom, pan, fit and the Crop region.
//!
//! Pure Rust, no Slint, so it is unit-tested. Screen coordinates are logical pixels relative to
//! the canvas's top-left corner; image coordinates are pixels of the full source image (y down),
//! the same space as everything stored in a Project. The mapping is
//! `screen = image * zoom + offset`; the Crop region only changes what is shown and what
//! [`View::fit`] frames, never the mapping's space.

use digiplot_core::CropRegion;

/// Smallest and largest zoom (screen pixels per image pixel).
pub const MIN_ZOOM: f64 = 0.01;
pub const MAX_ZOOM: f64 = 64.0;

/// Free space kept around the region by [`View::fit`], in screen pixels on each side.
pub const FIT_MARGIN: f64 = 12.0;

/// A drag shorter than this on either side (in image pixels) sets no Crop region.
pub const MIN_CROP_SIZE: f64 = 2.0;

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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn wheel_factor_per_notch() {
        assert!(close(wheel_factor(60.0), 1.2));
        assert!(close(wheel_factor(-60.0), 1.0 / 1.2));
        assert!(close(wheel_factor(0.0), 1.0));
        assert!(close(wheel_factor(1e6), 4.0));
        assert!(close(wheel_factor(f64::NAN), 1.0));
    }
}
