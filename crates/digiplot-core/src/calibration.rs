//! Calibration: the mapping from image pixels to data values.
//!
//! Four Calibration points (X1, X2, Y1, Y2), each a pixel position plus a typed value; each axis
//! linear or log10.
//!
//! By default there is no rotation or skew: the x value depends on the pixel x of the X points
//! only, the y value on the pixel y of the Y points only. With Rotation correction on (ADR 0004)
//! the plot may be rotated or slightly skewed: a pixel p is split along the X1->X2 and Y1->Y2
//! directions, (p - X1) and (p - Y1) decomposed in the basis u = X2 - X1, v = Y2 - Y1; the share
//! along u gives x, the share along v gives y, each interpolated on its linear or log10 axis.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Scale of one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisScale {
    #[default]
    Linear,
    Log10,
}

/// One of the four Calibration points: a pixel position and the data value typed for it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CalibrationPoint {
    pub px: f64,
    pub py: f64,
    pub value: f64,
}

/// Why a Calibration change or a conversion was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalibrationError {
    /// A pixel position or value is NaN or infinite.
    NotFinite,
    /// A log axis needs values > 0.
    LogNeedsPositive,
    /// Both points of an axis have the same pixel position along that axis.
    SamePixel,
    /// Both points of an axis have the same value.
    SameValue,
    /// One of the four points is missing.
    Incomplete,
    /// Rotation correction needs the X1->X2 and Y1->Y2 directions to differ.
    ParallelAxes,
}

impl fmt::Display for CalibrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFinite => "calibration positions and values must be finite numbers",
            Self::LogNeedsPositive => "a log axis needs calibration values greater than 0",
            Self::SamePixel => {
                "the two calibration points of an axis must be at different pixel positions"
            }
            Self::SameValue => "the two calibration points of an axis must have different values",
            Self::Incomplete => "the calibration is incomplete: X1, X2, Y1 and Y2 are all required",
            Self::ParallelAxes => {
                "rotation correction needs the X axis (X1 to X2) and the Y axis (Y1 to Y2) to point in different directions"
            }
        })
    }
}

impl std::error::Error for CalibrationError {}

/// Identifies a Calibration point. Serialised as `x1`, `x2`, `y1`, `y2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalibrationSlot {
    X1,
    X2,
    Y1,
    Y2,
}

impl fmt::Display for CalibrationSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::X1 => "x1",
            Self::X2 => "x2",
            Self::Y1 => "y1",
            Self::Y2 => "y2",
        })
    }
}

/// The Calibration of a Project; points are filled in one by one, so it may be incomplete.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Calibration {
    pub x_scale: AxisScale,
    pub y_scale: AxisScale,
    pub x1: Option<CalibrationPoint>,
    pub x2: Option<CalibrationPoint>,
    pub y1: Option<CalibrationPoint>,
    pub y2: Option<CalibrationPoint>,
    /// Map pixels with all four points so a rotated or skewed scan reads right (ADR 0004). Off by
    /// default, and off for a Project saved before it existed.
    #[serde(default)]
    pub rotation_correction: bool,
    /// Shared origin: X1 and Y1 sit at one pixel position (often the plot origin) but keep their
    /// own typed values, so a Calibration run takes three clicks. Off by default, off for a file
    /// that does not have it, and not written while off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared_origin: bool,
}

impl Calibration {
    pub fn new() -> Self {
        Self::default()
    }

    /// The point in `slot`, if set.
    pub fn point(&self, slot: CalibrationSlot) -> Option<CalibrationPoint> {
        match slot {
            CalibrationSlot::X1 => self.x1,
            CalibrationSlot::X2 => self.x2,
            CalibrationSlot::Y1 => self.y1,
            CalibrationSlot::Y2 => self.y2,
        }
    }

    /// Set (or replace) a Calibration point. Refused, leaving the Calibration unchanged, if a
    /// number is not finite, the value is <= 0 on a log axis, or the point coincides (pixel along
    /// the axis, or value) with the other point of the same axis. With Rotation correction on, the
    /// pixel check is on the 2D position, and a point that would make a complete Calibration's
    /// two axes parallel is refused. With Shared origin on, setting X1 or Y1 also moves the other
    /// one to the same pixel (it keeps its value), and both must pass those rules.
    pub fn set_point(
        &mut self,
        slot: CalibrationSlot,
        point: CalibrationPoint,
    ) -> Result<(), CalibrationError> {
        if !(point.px.is_finite() && point.py.is_finite() && point.value.is_finite()) {
            return Err(CalibrationError::NotFinite);
        }
        self.check_point(slot, point)?;
        let partner = self.shared_partner(slot, point);
        if let Some((partner_slot, partner_point)) = partner {
            self.check_point(partner_slot, partner_point)?;
        }
        if self.rotation_correction {
            let mut next = self.clone();
            next.store(slot, Some(point));
            if let Some((partner_slot, partner_point)) = partner {
                next.store(partner_slot, Some(partner_point));
            }
            if next.axes().err() == Some(CalibrationError::ParallelAxes) {
                return Err(CalibrationError::ParallelAxes);
            }
        }
        self.store(slot, Some(point));
        if let Some((partner_slot, partner_point)) = partner {
            self.store(partner_slot, Some(partner_point));
        }
        Ok(())
    }

    /// With Shared origin on and `slot` X1 or Y1: the other one of the two, if set, moved to the
    /// pixel of `point` with its own value.
    fn shared_partner(
        &self,
        slot: CalibrationSlot,
        point: CalibrationPoint,
    ) -> Option<(CalibrationSlot, CalibrationPoint)> {
        if !self.shared_origin {
            return None;
        }
        let (partner_slot, partner) = match slot {
            CalibrationSlot::X1 => (CalibrationSlot::Y1, self.y1?),
            CalibrationSlot::Y1 => (CalibrationSlot::X1, self.x1?),
            CalibrationSlot::X2 | CalibrationSlot::Y2 => return None,
        };
        Some((
            partner_slot,
            CalibrationPoint {
                px: point.px,
                py: point.py,
                value: partner.value,
            },
        ))
    }

    /// The per-point rules of [`Self::set_point`]: the log rule, and the pixel and value rules
    /// against the other point of the axis.
    fn check_point(
        &self,
        slot: CalibrationSlot,
        point: CalibrationPoint,
    ) -> Result<(), CalibrationError> {
        let (is_x, other, scale) = match slot {
            CalibrationSlot::X1 => (true, self.x2, self.x_scale),
            CalibrationSlot::X2 => (true, self.x1, self.x_scale),
            CalibrationSlot::Y1 => (false, self.y2, self.y_scale),
            CalibrationSlot::Y2 => (false, self.y1, self.y_scale),
        };
        if scale == AxisScale::Log10 && point.value <= 0.0 {
            return Err(CalibrationError::LogNeedsPositive);
        }
        if let Some(other) = other {
            let same_pixel = if self.rotation_correction {
                point.px == other.px && point.py == other.py
            } else if is_x {
                point.px == other.px
            } else {
                point.py == other.py
            };
            if same_pixel {
                return Err(CalibrationError::SamePixel);
            }
            if point.value == other.value {
                return Err(CalibrationError::SameValue);
            }
        }
        Ok(())
    }

    /// Turn Shared origin on or off. Turning it on moves Y1 to X1's pixel (Y1 keeps its value),
    /// when both are set; refused (unchanged) if that breaks a Calibration rule, for instance Y1
    /// would land on Y2's pixel. Turning it off keeps every position.
    pub fn set_shared_origin(&mut self, on: bool) -> Result<(), CalibrationError> {
        let mut next = self.clone();
        next.shared_origin = false;
        if on && let (Some(x1), Some(y1)) = (self.x1, self.y1) {
            next.set_point(
                CalibrationSlot::Y1,
                CalibrationPoint {
                    px: x1.px,
                    py: x1.py,
                    value: y1.value,
                },
            )?;
        }
        next.shared_origin = on;
        *self = next;
        Ok(())
    }

    fn store(&mut self, slot: CalibrationSlot, point: Option<CalibrationPoint>) {
        match slot {
            CalibrationSlot::X1 => self.x1 = point,
            CalibrationSlot::X2 => self.x2 = point,
            CalibrationSlot::Y1 => self.y1 = point,
            CalibrationSlot::Y2 => self.y2 = point,
        }
    }

    /// Clear a Calibration point.
    pub fn clear_point(&mut self, slot: CalibrationSlot) {
        self.store(slot, None);
    }

    /// Change the x axis scale. Refused (unchanged) if switching to log with a value <= 0.
    pub fn set_x_scale(&mut self, scale: AxisScale) -> Result<(), CalibrationError> {
        check_scale(scale, self.x1, self.x2)?;
        self.x_scale = scale;
        Ok(())
    }

    /// Change the y axis scale. Refused (unchanged) if switching to log with a value <= 0.
    pub fn set_y_scale(&mut self, scale: AxisScale) -> Result<(), CalibrationError> {
        check_scale(scale, self.y1, self.y2)?;
        self.y_scale = scale;
        Ok(())
    }

    /// Turn Rotation correction on or off. Refused (unchanged) if a Calibration that is usable now
    /// would not be with the new setting (the two axes parallel, or an axis whose points share one
    /// pixel coordinate while Rotation correction is off), if turning it on while an X or Y pair
    /// sits at the same 2D pixel, or if turning it off while a set pair shares its pixel coordinate
    /// along its axis.
    pub fn set_rotation_correction(&mut self, on: bool) -> Result<(), CalibrationError> {
        let mut next = self.clone();
        next.rotation_correction = on;
        if on {
            for (a, b) in [(self.x1, self.x2), (self.y1, self.y2)] {
                if let (Some(a), Some(b)) = (a, b)
                    && a.px == b.px
                    && a.py == b.py
                {
                    return Err(CalibrationError::SamePixel);
                }
            }
        } else {
            // Off, each pair must differ along its own axis, even before the Calibration is
            // complete: `set_point` would otherwise complete it in an unusable state.
            if let (Some(a), Some(b)) = (self.x1, self.x2)
                && a.px == b.px
            {
                return Err(CalibrationError::SamePixel);
            }
            if let (Some(a), Some(b)) = (self.y1, self.y2)
                && a.py == b.py
            {
                return Err(CalibrationError::SamePixel);
            }
        }
        if self.is_complete() {
            next.axes()?;
        }
        self.rotation_correction = on;
        Ok(())
    }

    /// True when all four points are set and the Calibration is usable.
    pub fn is_complete(&self) -> bool {
        self.axes().is_ok()
    }

    /// Data value (x, y) of the pixel (`px`, `py`); `Incomplete` until all four points are set.
    pub fn to_value(&self, px: f64, py: f64) -> Result<(f64, f64), CalibrationError> {
        Ok(match self.axes()? {
            Mapping::Aligned(x, y) => (x.pixel_to_value(px), y.pixel_to_value(py)),
            Mapping::Oblique(o) => o.pixel_to_value(px, py),
        })
    }

    /// Pixel position (px, py) of the data value (`x`, `y`); the inverse of [`Self::to_value`].
    /// Refused on a log axis for a value <= 0.
    pub fn to_pixel(&self, x: f64, y: f64) -> Result<(f64, f64), CalibrationError> {
        match self.axes()? {
            Mapping::Aligned(ax, ay) => Ok((ax.value_to_pixel(x)?, ay.value_to_pixel(y)?)),
            Mapping::Oblique(o) => o.value_to_pixel(x, y),
        }
    }

    /// Validate every point and build the mapping (also catches a hand-edited project file).
    fn axes(&self) -> Result<Mapping, CalibrationError> {
        let (x1, x2, y1, y2) = match (self.x1, self.x2, self.y1, self.y2) {
            (Some(x1), Some(x2), Some(y1), Some(y2)) => (x1, x2, y1, y2),
            _ => return Err(CalibrationError::Incomplete),
        };
        if self.rotation_correction {
            return Ok(Mapping::Oblique(Oblique::new(
                (self.x_scale, self.y_scale),
                [x1, x2, y1, y2],
            )?));
        }
        Ok(Mapping::Aligned(
            Axis::new(self.x_scale, x1.px, x1.value, x2.px, x2.value)?,
            Axis::new(self.y_scale, y1.py, y1.value, y2.py, y2.value)?,
        ))
    }
}

fn check_scale(
    scale: AxisScale,
    p1: Option<CalibrationPoint>,
    p2: Option<CalibrationPoint>,
) -> Result<(), CalibrationError> {
    if scale == AxisScale::Log10 && [p1, p2].iter().flatten().any(|p| p.value <= 0.0) {
        return Err(CalibrationError::LogNeedsPositive);
    }
    Ok(())
}

/// One axis: pixel positions and (transformed) values of its two points.
#[derive(Debug, Clone, Copy)]
struct Axis {
    scale: AxisScale,
    p1: f64,
    t1: f64,
    p2: f64,
    t2: f64,
}

impl Axis {
    fn new(scale: AxisScale, p1: f64, v1: f64, p2: f64, v2: f64) -> Result<Self, CalibrationError> {
        if ![p1, v1, p2, v2].iter().all(|n| n.is_finite()) {
            return Err(CalibrationError::NotFinite);
        }
        if scale == AxisScale::Log10 && (v1 <= 0.0 || v2 <= 0.0) {
            return Err(CalibrationError::LogNeedsPositive);
        }
        if p1 == p2 {
            return Err(CalibrationError::SamePixel);
        }
        if v1 == v2 {
            return Err(CalibrationError::SameValue);
        }
        Ok(Self {
            scale,
            p1,
            t1: forward(scale, v1),
            p2,
            t2: forward(scale, v2),
        })
    }

    fn pixel_to_value(&self, p: f64) -> f64 {
        let t = self.t1 + (p - self.p1) / (self.p2 - self.p1) * (self.t2 - self.t1);
        match self.scale {
            AxisScale::Linear => t,
            AxisScale::Log10 => 10f64.powf(t),
        }
    }

    fn value_to_pixel(&self, v: f64) -> Result<f64, CalibrationError> {
        if !v.is_finite() {
            return Err(CalibrationError::NotFinite);
        }
        if self.scale == AxisScale::Log10 && v <= 0.0 {
            return Err(CalibrationError::LogNeedsPositive);
        }
        let t = forward(self.scale, v);
        Ok(self.p1 + (t - self.t1) / (self.t2 - self.t1) * (self.p2 - self.p1))
    }
}

/// The two ways to map pixels to values.
enum Mapping {
    /// Each axis reads one pixel coordinate.
    Aligned(Axis, Axis),
    /// Rotation correction: both coordinates of a pixel count.
    Oblique(Oblique),
}

/// Rotation correction. With u = X2 - X1 and v = Y2 - Y1, a pixel p has p - X1 = a u + b v and
/// p - Y1 = c u + d v; x is read from the share `a` and y from the share `d`. The shares are
/// interpolated like pixel positions on an axis from 0 (first point) to 1 (second point).
#[derive(Debug, Clone, Copy)]
struct Oblique {
    x1: (f64, f64),
    y1: (f64, f64),
    u: (f64, f64),
    v: (f64, f64),
    det: f64,
    /// Share along v of Y1 - X1 (the offset between the two origins).
    origin_v: f64,
    x: Axis,
    y: Axis,
}

fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

impl Oblique {
    fn new(
        scales: (AxisScale, AxisScale),
        pts: [CalibrationPoint; 4],
    ) -> Result<Self, CalibrationError> {
        let [x1, x2, y1, y2] = pts;
        if !pts
            .iter()
            .all(|p| p.px.is_finite() && p.py.is_finite() && p.value.is_finite())
        {
            return Err(CalibrationError::NotFinite);
        }
        if (x1.px, x1.py) == (x2.px, x2.py) || (y1.px, y1.py) == (y2.px, y2.py) {
            return Err(CalibrationError::SamePixel);
        }
        let x = Axis::new(scales.0, 0.0, x1.value, 1.0, x2.value)?;
        let y = Axis::new(scales.1, 0.0, y1.value, 1.0, y2.value)?;
        let u = (x2.px - x1.px, x2.py - x1.py);
        let v = (y2.px - y1.px, y2.py - y1.py);
        let det = cross(u, v);
        let norms = u.0.hypot(u.1) * v.0.hypot(v.1);
        if !det.is_finite() || det.abs() <= 1e-12 * norms {
            return Err(CalibrationError::ParallelAxes);
        }
        let x1 = (x1.px, x1.py);
        let y1 = (y1.px, y1.py);
        Ok(Self {
            x1,
            y1,
            u,
            v,
            det,
            origin_v: cross(u, (y1.0 - x1.0, y1.1 - x1.1)) / det,
            x,
            y,
        })
    }

    fn pixel_to_value(&self, px: f64, py: f64) -> (f64, f64) {
        let from_x1 = (px - self.x1.0, py - self.x1.1);
        let from_y1 = (px - self.y1.0, py - self.y1.1);
        let a = cross(from_x1, self.v) / self.det;
        let d = cross(self.u, from_y1) / self.det;
        (self.x.pixel_to_value(a), self.y.pixel_to_value(d))
    }

    fn value_to_pixel(&self, x: f64, y: f64) -> Result<(f64, f64), CalibrationError> {
        let a = self.x.value_to_pixel(x)?;
        let b = self.y.value_to_pixel(y)? + self.origin_v;
        Ok((
            self.x1.0 + a * self.u.0 + b * self.v.0,
            self.x1.1 + a * self.u.1 + b * self.v.1,
        ))
    }
}

fn forward(scale: AxisScale, v: f64) -> f64 {
    match scale {
        AxisScale::Linear => v,
        AxisScale::Log10 => v.log10(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CalibrationSlot::*;

    fn cp(px: f64, py: f64, value: f64) -> CalibrationPoint {
        CalibrationPoint { px, py, value }
    }

    /// X: pixel 100 -> 1, pixel 500 -> 1000 ; Y: pixel 400 (bottom) -> 0.1, pixel 50 (top) -> 100.
    fn calibrated(x_scale: AxisScale, y_scale: AxisScale) -> Calibration {
        let mut c = Calibration::new();
        c.set_x_scale(x_scale).unwrap();
        c.set_y_scale(y_scale).unwrap();
        c.set_point(X1, cp(100.0, 420.0, 1.0)).unwrap();
        c.set_point(X2, cp(500.0, 420.0, 1000.0)).unwrap();
        c.set_point(Y1, cp(80.0, 400.0, 0.1)).unwrap();
        c.set_point(Y2, cp(80.0, 50.0, 100.0)).unwrap();
        c
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-300)
    }

    #[test]
    fn calibration_points_map_to_their_values() {
        for xs in [AxisScale::Linear, AxisScale::Log10] {
            for ys in [AxisScale::Linear, AxisScale::Log10] {
                let c = calibrated(xs, ys);
                let (x, _) = c.to_value(100.0, 0.0).unwrap();
                assert!(close(x, 1.0), "{xs:?}/{ys:?} x1 {x}");
                let (x, _) = c.to_value(500.0, 0.0).unwrap();
                assert!(close(x, 1000.0), "{xs:?}/{ys:?} x2 {x}");
                let (_, y) = c.to_value(0.0, 400.0).unwrap();
                assert!(close(y, 0.1), "{xs:?}/{ys:?} y1 {y}");
                let (_, y) = c.to_value(0.0, 50.0).unwrap();
                assert!(close(y, 100.0), "{xs:?}/{ys:?} y2 {y}");
            }
        }
    }

    #[test]
    fn known_midpoints() {
        let lin = calibrated(AxisScale::Linear, AxisScale::Linear);
        let (x, y) = lin.to_value(300.0, 225.0).unwrap();
        assert!(close(x, 500.5));
        assert!(close(y, 50.05));
        let log = calibrated(AxisScale::Log10, AxisScale::Log10);
        let (x, y) = log.to_value(300.0, 225.0).unwrap();
        assert!(close(x, 10f64.powf(1.5)));
        assert!(close(y, 10f64.powf(0.5 * (-1.0 + 2.0))));
    }

    #[test]
    fn round_trips_all_scale_combinations() {
        for xs in [AxisScale::Linear, AxisScale::Log10] {
            for ys in [AxisScale::Linear, AxisScale::Log10] {
                let c = calibrated(xs, ys);
                for (px, py) in [
                    (100.0, 50.0),
                    (123.4, 399.9),
                    (500.0, 400.0),
                    (-20.0, 700.5),
                ] {
                    let (x, y) = c.to_value(px, py).unwrap();
                    let (qx, qy) = c.to_pixel(x, y).unwrap();
                    assert!(
                        close(px, qx) || (px - qx).abs() < 1e-9 * 500.0,
                        "{xs:?} px {px} {qx}"
                    );
                    assert!(
                        close(py, qy) || (py - qy).abs() < 1e-9 * 500.0,
                        "{ys:?} py {py} {qy}"
                    );
                }
                for (x, y) in [(1.0, 0.1), (3.7, 42.0), (999.0, 99.0)] {
                    let (px, py) = c.to_pixel(x, y).unwrap();
                    let (qx, qy) = c.to_value(px, py).unwrap();
                    assert!(close(x, qx), "{xs:?} x {x} {qx}");
                    assert!(close(y, qy), "{ys:?} y {y} {qy}");
                }
            }
        }
    }

    #[test]
    fn y_axis_uses_pixel_y_only_and_x_axis_pixel_x_only() {
        let c = calibrated(AxisScale::Linear, AxisScale::Linear);
        assert_eq!(
            c.to_value(300.0, 10.0).unwrap().0,
            c.to_value(300.0, 999.0).unwrap().0
        );
        assert_eq!(
            c.to_value(10.0, 200.0).unwrap().1,
            c.to_value(999.0, 200.0).unwrap().1
        );
    }

    #[test]
    fn log_axis_refuses_non_positive_values() {
        let mut c = Calibration::new();
        c.set_x_scale(AxisScale::Log10).unwrap();
        assert_eq!(
            c.set_point(X1, cp(0.0, 0.0, 0.0)),
            Err(CalibrationError::LogNeedsPositive)
        );
        assert_eq!(
            c.set_point(X1, cp(0.0, 0.0, -3.0)),
            Err(CalibrationError::LogNeedsPositive)
        );
        assert_eq!(c.x1, None);
        // The linear y axis accepts them.
        c.set_point(Y1, cp(0.0, 0.0, -3.0)).unwrap();
    }

    #[test]
    fn switching_to_log_with_non_positive_values_is_refused() {
        let mut c = Calibration::new();
        c.set_point(X1, cp(0.0, 0.0, 0.0)).unwrap();
        assert_eq!(
            c.set_x_scale(AxisScale::Log10),
            Err(CalibrationError::LogNeedsPositive)
        );
        assert_eq!(c.x_scale, AxisScale::Linear);
        c.set_point(X1, cp(0.0, 0.0, 2.0)).unwrap();
        c.set_x_scale(AxisScale::Log10).unwrap();
        c.set_y_scale(AxisScale::Log10).unwrap();
    }

    #[test]
    fn log_conversion_refuses_non_positive_value() {
        let c = calibrated(AxisScale::Log10, AxisScale::Linear);
        assert_eq!(
            c.to_pixel(0.0, 1.0),
            Err(CalibrationError::LogNeedsPositive)
        );
        assert_eq!(
            c.to_pixel(-1.0, 1.0),
            Err(CalibrationError::LogNeedsPositive)
        );
        assert!(c.to_pixel(1.0, -1.0).is_ok());
    }

    #[test]
    fn identical_pixel_or_value_is_refused() {
        let mut c = Calibration::new();
        c.set_point(X1, cp(100.0, 0.0, 1.0)).unwrap();
        assert_eq!(
            c.set_point(X2, cp(100.0, 50.0, 5.0)),
            Err(CalibrationError::SamePixel)
        );
        assert_eq!(
            c.set_point(X2, cp(300.0, 0.0, 1.0)),
            Err(CalibrationError::SameValue)
        );
        assert_eq!(c.x2, None);
        c.set_point(Y1, cp(0.0, 400.0, 0.0)).unwrap();
        assert_eq!(
            c.set_point(Y2, cp(60.0, 400.0, 9.0)),
            Err(CalibrationError::SamePixel)
        );
        assert_eq!(
            c.set_point(Y2, cp(60.0, 10.0, 0.0)),
            Err(CalibrationError::SameValue)
        );
        // Same pixel y on the X axis is fine (it is the Y axis that uses py).
        c.set_point(X2, cp(300.0, 0.0, 5.0)).unwrap();
    }

    #[test]
    fn errors_have_clear_messages() {
        assert!(
            CalibrationError::SamePixel
                .to_string()
                .contains("different pixel")
        );
        assert!(
            CalibrationError::LogNeedsPositive
                .to_string()
                .contains("greater than 0")
        );
    }

    #[test]
    fn non_finite_input_is_refused() {
        let mut c = Calibration::new();
        assert_eq!(
            c.set_point(X1, cp(f64::NAN, 0.0, 1.0)),
            Err(CalibrationError::NotFinite)
        );
        assert_eq!(
            c.set_point(X1, cp(0.0, 0.0, f64::INFINITY)),
            Err(CalibrationError::NotFinite)
        );
    }

    #[test]
    fn incomplete_calibration_gives_no_values() {
        let mut c = Calibration::new();
        assert!(!c.is_complete());
        assert_eq!(c.to_value(1.0, 1.0), Err(CalibrationError::Incomplete));
        c.set_point(X1, cp(0.0, 0.0, 1.0)).unwrap();
        c.set_point(X2, cp(10.0, 0.0, 2.0)).unwrap();
        c.set_point(Y1, cp(0.0, 0.0, 1.0)).unwrap();
        assert_eq!(c.to_pixel(1.0, 1.0), Err(CalibrationError::Incomplete));
        c.set_point(Y2, cp(0.0, 10.0, 2.0)).unwrap();
        assert!(c.is_complete());
        c.clear_point(Y2);
        assert!(!c.is_complete());
        assert_eq!(c.point(X1), Some(cp(0.0, 0.0, 1.0)));
    }

    #[test]
    fn serde_round_trip() {
        let c = calibrated(AxisScale::Log10, AxisScale::Linear);
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains("\"log10\""));
        let back: Calibration = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
    }

    /// Rotate a pixel by `deg` degrees around (300, 250).
    fn rotate(deg: f64, (px, py): (f64, f64)) -> (f64, f64) {
        let (s, c) = deg.to_radians().sin_cos();
        let (dx, dy) = (px - 300.0, py - 250.0);
        (300.0 + c * dx - s * dy, 250.0 + s * dx + c * dy)
    }

    /// `calibrated`, every Calibration point rotated by `deg`, Rotation correction on.
    fn rotated(deg: f64, x_scale: AxisScale, y_scale: AxisScale) -> Calibration {
        let base = calibrated(x_scale, y_scale);
        let mut c = Calibration::new();
        c.set_x_scale(x_scale).unwrap();
        c.set_y_scale(y_scale).unwrap();
        c.set_rotation_correction(true).unwrap();
        for slot in [X1, X2, Y1, Y2] {
            let p = base.point(slot).unwrap();
            let (px, py) = rotate(deg, (p.px, p.py));
            c.set_point(slot, cp(px, py, p.value)).unwrap();
        }
        c
    }

    const KNOWN: [(f64, f64); 5] = [
        (100.0, 50.0),
        (123.4, 399.9),
        (300.0, 225.0),
        (500.0, 400.0),
        (420.5, 77.25),
    ];

    #[test]
    fn rotated_plot_maps_back_to_its_values() {
        for xs in [AxisScale::Linear, AxisScale::Log10] {
            for ys in [AxisScale::Linear, AxisScale::Log10] {
                let straight = calibrated(xs, ys);
                let c = rotated(3.0, xs, ys);
                assert!(c.rotation_correction && c.is_complete());
                // The Calibration points themselves.
                for (slot, want) in [(X1, 1.0), (X2, 1000.0)] {
                    let p = c.point(slot).unwrap();
                    let (x, _) = c.to_value(p.px, p.py).unwrap();
                    assert!(close(x, want), "{xs:?}/{ys:?} {slot:?} {x} {want}");
                }
                for (slot, want) in [(Y1, 0.1), (Y2, 100.0)] {
                    let p = c.point(slot).unwrap();
                    let (_, y) = c.to_value(p.px, p.py).unwrap();
                    assert!(close(y, want), "{xs:?}/{ys:?} {slot:?} {y}");
                }
                // Five known points: the straight plot's value at the unrotated pixel.
                for at in KNOWN {
                    let (wx, wy) = straight.to_value(at.0, at.1).unwrap();
                    let (rx, ry) = rotate(3.0, at);
                    let (x, y) = c.to_value(rx, ry).unwrap();
                    assert!(close(x, wx), "{xs:?} x {x} {wx} at {at:?}");
                    assert!(close(y, wy), "{ys:?} y {y} {wy} at {at:?}");
                }
            }
        }
    }

    #[test]
    fn rotated_plot_round_trips() {
        for xs in [AxisScale::Linear, AxisScale::Log10] {
            for ys in [AxisScale::Linear, AxisScale::Log10] {
                let c = rotated(3.0, xs, ys);
                for at in KNOWN {
                    let (px, py) = rotate(3.0, at);
                    let (x, y) = c.to_value(px, py).unwrap();
                    let (qx, qy) = c.to_pixel(x, y).unwrap();
                    assert!((px - qx).abs() < 1e-9 * 500.0, "{xs:?} px {px} {qx}");
                    assert!((py - qy).abs() < 1e-9 * 500.0, "{ys:?} py {py} {qy}");
                }
                for (x, y) in [(1.0, 0.1), (3.7, 42.0), (999.0, 99.0)] {
                    let (px, py) = c.to_pixel(x, y).unwrap();
                    let (qx, qy) = c.to_value(px, py).unwrap();
                    assert!(close(x, qx), "{xs:?} x {x} {qx}");
                    assert!(close(y, qy), "{ys:?} y {y} {qy}");
                }
            }
        }
    }

    #[test]
    fn skewed_plot_round_trips() {
        // X1 -> X2 tilted by 3 degrees, Y1 -> Y2 by -2: not a pure rotation.
        let mut c = Calibration::new();
        c.set_rotation_correction(true).unwrap();
        c.set_point(X1, cp(100.0, 420.0, 1.0)).unwrap();
        c.set_point(X2, cp(499.0, 440.9, 1000.0)).unwrap();
        c.set_point(Y1, cp(80.0, 400.0, 0.1)).unwrap();
        c.set_point(Y2, cp(92.2, 50.0, 100.0)).unwrap();
        for at in KNOWN {
            let (x, y) = c.to_value(at.0, at.1).unwrap();
            let (qx, qy) = c.to_pixel(x, y).unwrap();
            assert!((at.0 - qx).abs() < 1e-9 * 500.0 && (at.1 - qy).abs() < 1e-9 * 500.0);
        }
    }

    #[test]
    fn unrotated_calibration_is_the_same_on_and_off() {
        for xs in [AxisScale::Linear, AxisScale::Log10] {
            for ys in [AxisScale::Linear, AxisScale::Log10] {
                let off = calibrated(xs, ys);
                let mut on = off.clone();
                on.set_rotation_correction(true).unwrap();
                for (px, py) in KNOWN {
                    let (x0, y0) = off.to_value(px, py).unwrap();
                    let (x1, y1) = on.to_value(px, py).unwrap();
                    assert!(close(x0, x1) && close(y0, y1), "{xs:?}/{ys:?} at {px},{py}");
                }
                for (x, y) in [(1.0, 0.1), (3.7, 42.0), (999.0, 99.0)] {
                    let (a, b) = off.to_pixel(x, y).unwrap();
                    let (c, d) = on.to_pixel(x, y).unwrap();
                    assert!((a - c).abs() < 1e-9 && (b - d).abs() < 1e-9);
                }
            }
        }
    }

    #[test]
    fn rotation_correction_is_off_by_default_and_in_older_files() {
        assert!(!Calibration::new().rotation_correction);
        let mut json: serde_json::Value =
            serde_json::to_value(calibrated(AxisScale::Linear, AxisScale::Linear)).unwrap();
        json.as_object_mut().unwrap().remove("rotation_correction");
        let c: Calibration = serde_json::from_value(json).unwrap();
        assert!(!c.rotation_correction);
        assert!(c.is_complete());
        let on = rotated(3.0, AxisScale::Linear, AxisScale::Log10);
        let back: Calibration = serde_json::from_str(&serde_json::to_string(&on).unwrap()).unwrap();
        assert_eq!(back, on);
        assert!(back.rotation_correction);
    }

    #[test]
    fn parallel_axes_are_refused() {
        // X1 -> X2 = (400, 10) and Y1 -> Y2 = (-40, -1) are parallel, yet each axis is fine with
        // rotation correction off.
        let mut c = Calibration::new();
        c.set_point(X1, cp(100.0, 400.0, 1.0)).unwrap();
        c.set_point(X2, cp(500.0, 410.0, 2.0)).unwrap();
        c.set_point(Y1, cp(100.0, 300.0, 1.0)).unwrap();
        c.set_point(Y2, cp(60.0, 299.0, 2.0)).unwrap();
        assert!(c.is_complete());
        let before = c.clone();
        assert_eq!(
            c.set_rotation_correction(true),
            Err(CalibrationError::ParallelAxes)
        );
        assert_eq!(c, before);
        // With it on, a point that would make the axes parallel is refused.
        let mut on = Calibration::new();
        on.set_rotation_correction(true).unwrap();
        on.set_point(X1, cp(100.0, 400.0, 1.0)).unwrap();
        on.set_point(X2, cp(500.0, 410.0, 2.0)).unwrap();
        on.set_point(Y1, cp(100.0, 300.0, 1.0)).unwrap();
        let before = on.clone();
        assert_eq!(
            on.set_point(Y2, cp(60.0, 299.0, 2.0)),
            Err(CalibrationError::ParallelAxes)
        );
        assert_eq!(on, before);
        on.set_point(Y2, cp(100.0, 50.0, 2.0)).unwrap();
        // A hand-edited file with it on and parallel axes gives no values.
        let mut hand = on.clone();
        hand.y2 = Some(cp(60.0, 299.0, 2.0));
        assert_eq!(hand.to_value(1.0, 1.0), Err(CalibrationError::ParallelAxes));
        assert_eq!(hand.to_pixel(1.0, 1.0), Err(CalibrationError::ParallelAxes));
        assert!(!hand.is_complete());
        assert_eq!(
            CalibrationError::ParallelAxes.to_string(),
            "rotation correction needs the X axis (X1 to X2) and the Y axis (Y1 to Y2) to point in different directions"
        );
    }

    #[test]
    fn same_2d_pixel_rule_depends_on_the_setting() {
        let mut c = Calibration::new();
        c.set_point(X1, cp(100.0, 420.0, 1.0)).unwrap();
        c.set_point(Y1, cp(80.0, 400.0, 0.1)).unwrap();
        // Off: the same pixel x on the X pair is refused even at another py.
        assert_eq!(
            c.set_point(X2, cp(100.0, 300.0, 5.0)),
            Err(CalibrationError::SamePixel)
        );
        c.set_rotation_correction(true).unwrap();
        // On: only the same 2D pixel is refused.
        assert_eq!(
            c.set_point(X2, cp(100.0, 420.0, 5.0)),
            Err(CalibrationError::SamePixel)
        );
        assert_eq!(
            c.set_point(Y2, cp(80.0, 400.0, 5.0)),
            Err(CalibrationError::SamePixel)
        );
        c.set_point(X2, cp(100.0, 300.0, 5.0)).unwrap();
        // Turning it off would leave the X pair at one pixel x: refused, even while incomplete.
        let incomplete = c.clone();
        assert_eq!(
            c.set_rotation_correction(false),
            Err(CalibrationError::SamePixel)
        );
        assert_eq!(c, incomplete);
        c.set_point(Y2, cp(60.0, 100.0, 5.0)).unwrap();
        let before = c.clone();
        assert_eq!(
            c.set_rotation_correction(false),
            Err(CalibrationError::SamePixel)
        );
        assert_eq!(c, before);
    }

    #[test]
    fn turning_on_with_a_pair_at_one_pixel_is_refused() {
        let mut c = Calibration::new();
        c.set_point(X1, cp(100.0, 420.0, 1.0)).unwrap();
        c.set_point(X2, cp(100.0, 420.0, 2.0)).unwrap_err();
        c.x2 = Some(cp(100.0, 420.0, 2.0)); // hand-edited
        assert_eq!(
            c.set_rotation_correction(true),
            Err(CalibrationError::SamePixel)
        );
        assert!(!c.rotation_correction);
    }

    #[test]
    fn hand_edited_bad_calibration_is_not_used() {
        let mut c = calibrated(AxisScale::Linear, AxisScale::Linear);
        c.x2 = c.x1;
        assert!(!c.is_complete());
        assert_eq!(c.to_value(1.0, 1.0), Err(CalibrationError::SamePixel));
    }

    /// X: pixel 100 -> 0, pixel 500 -> 10; Y: pixel 400 -> 0, pixel 50 -> 5; X1 and Y1 share
    /// the pixel (100, 400).
    fn shared() -> Calibration {
        let mut c = Calibration::new();
        c.set_shared_origin(true).unwrap();
        c.set_point(X1, cp(100.0, 400.0, 0.0)).unwrap();
        c.set_point(X2, cp(500.0, 400.0, 10.0)).unwrap();
        c.set_point(Y1, cp(100.0, 400.0, 0.0)).unwrap();
        c.set_point(Y2, cp(100.0, 50.0, 5.0)).unwrap();
        c
    }

    #[test]
    fn shared_origin_is_off_by_default_and_when_absent() {
        assert!(!Calibration::new().shared_origin);
        let old = r#"{"x_scale":"linear","y_scale":"linear","x1":null,"x2":null,
            "y1":null,"y2":null,"rotation_correction":false}"#;
        let c: Calibration = serde_json::from_str(old).unwrap();
        assert!(!c.shared_origin);
        // Off is not written, so an older file reads back byte for byte.
        assert!(!serde_json::to_string(&c).unwrap().contains("shared_origin"));
        let on: Calibration =
            serde_json::from_str(&old.replace("false}", "false,\"shared_origin\":true}")).unwrap();
        assert!(on.shared_origin);
        assert!(
            serde_json::to_string(&on)
                .unwrap()
                .contains("\"shared_origin\":true")
        );
    }

    #[test]
    fn shared_origin_on_moves_y1_to_x1_and_keeps_its_value() {
        let mut c = calibrated(AxisScale::Linear, AxisScale::Linear);
        c.set_shared_origin(true).unwrap();
        assert!(c.shared_origin);
        assert_eq!(c.x1, Some(cp(100.0, 420.0, 1.0)));
        assert_eq!(c.y1, Some(cp(100.0, 420.0, 0.1)), "Y1 moved, value kept");
    }

    #[test]
    fn shared_origin_off_keeps_the_positions() {
        let mut c = shared();
        let before = (c.x1, c.x2, c.y1, c.y2);
        c.set_shared_origin(false).unwrap();
        assert!(!c.shared_origin);
        assert_eq!((c.x1, c.x2, c.y1, c.y2), before);
        // Moving X1 now leaves Y1 where it is.
        c.set_point(X1, cp(120.0, 410.0, 0.0)).unwrap();
        assert_eq!(c.y1, Some(cp(100.0, 400.0, 0.0)));
    }

    #[test]
    fn shared_origin_with_a_point_missing_changes_no_position() {
        let mut c = Calibration::new();
        c.set_point(Y1, cp(10.0, 20.0, 1.0)).unwrap();
        c.set_shared_origin(true).unwrap();
        assert_eq!(c.y1, Some(cp(10.0, 20.0, 1.0)));
        assert_eq!(c.x1, None);
        // Setting X1 later pulls Y1 to it.
        c.set_point(X1, cp(30.0, 40.0, 5.0)).unwrap();
        assert_eq!(c.y1, Some(cp(30.0, 40.0, 1.0)));
    }

    #[test]
    fn shared_origin_moving_either_point_moves_both_keeping_values() {
        let mut c = shared();
        c.set_point(X1, cp(110.0, 405.0, 0.5)).unwrap();
        assert_eq!(c.x1, Some(cp(110.0, 405.0, 0.5)));
        assert_eq!(c.y1, Some(cp(110.0, 405.0, 0.0)));
        c.set_point(Y1, cp(105.0, 395.0, 0.25)).unwrap();
        assert_eq!(c.x1, Some(cp(105.0, 395.0, 0.5)));
        assert_eq!(c.y1, Some(cp(105.0, 395.0, 0.25)));
        // X2 and Y2 move alone.
        c.set_point(X2, cp(510.0, 400.0, 10.0)).unwrap();
        assert_eq!(c.x1, Some(cp(105.0, 395.0, 0.5)));
        assert_eq!(c.y1, Some(cp(105.0, 395.0, 0.25)));
    }

    #[test]
    fn shared_origin_refusals_leave_the_calibration_unchanged() {
        // Y1 would land on Y2's pixel row.
        let mut c = calibrated(AxisScale::Linear, AxisScale::Linear);
        c.set_point(X1, cp(100.0, 50.0, 1.0)).unwrap(); // X1 on Y2's pixel row
        let before = c.clone();
        assert_eq!(c.set_shared_origin(true), Err(CalibrationError::SamePixel));
        assert_eq!(c, before);
        // A move of the shared cross that breaks the partner's axis is refused whole.
        let mut s = shared();
        let before = s.clone();
        assert_eq!(
            s.set_point(X1, cp(100.0, 50.0, 0.0)),
            Err(CalibrationError::SamePixel)
        );
        assert_eq!(s, before);
    }

    #[test]
    fn shared_origin_gives_the_same_mapping_as_the_same_four_points() {
        let on = shared();
        let mut off = on.clone();
        off.set_shared_origin(false).unwrap();
        assert!(!off.shared_origin);
        for (px, py) in [(100.0, 400.0), (300.0, 225.0), (500.0, 50.0), (-5.0, 999.0)] {
            assert_eq!(on.to_value(px, py), off.to_value(px, py));
        }
        // With Rotation correction too.
        let mut on = on;
        on.set_rotation_correction(true).unwrap();
        let mut off = on.clone();
        off.set_shared_origin(false).unwrap();
        assert_eq!(on.to_value(250.0, 300.0), off.to_value(250.0, 300.0));
    }
}
