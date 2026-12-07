//! Calibration: the mapping from image pixels to data values.
//!
//! Four Calibration points (X1, X2, Y1, Y2), each a pixel position plus a typed value; each axis
//! linear or log10; no rotation or skew. The x value depends on the pixel x of the X points only,
//! the y value on the pixel y of the Y points only.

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
        })
    }
}

impl std::error::Error for CalibrationError {}

/// Identifies a Calibration point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalibrationSlot {
    X1,
    X2,
    Y1,
    Y2,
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
    /// the axis, or value) with the other point of the same axis.
    pub fn set_point(
        &mut self,
        slot: CalibrationSlot,
        point: CalibrationPoint,
    ) -> Result<(), CalibrationError> {
        if !(point.px.is_finite() && point.py.is_finite() && point.value.is_finite()) {
            return Err(CalibrationError::NotFinite);
        }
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
            let (pixel, other_pixel) = if is_x {
                (point.px, other.px)
            } else {
                (point.py, other.py)
            };
            if pixel == other_pixel {
                return Err(CalibrationError::SamePixel);
            }
            if point.value == other.value {
                return Err(CalibrationError::SameValue);
            }
        }
        match slot {
            CalibrationSlot::X1 => self.x1 = Some(point),
            CalibrationSlot::X2 => self.x2 = Some(point),
            CalibrationSlot::Y1 => self.y1 = Some(point),
            CalibrationSlot::Y2 => self.y2 = Some(point),
        }
        Ok(())
    }

    /// Clear a Calibration point.
    pub fn clear_point(&mut self, slot: CalibrationSlot) {
        match slot {
            CalibrationSlot::X1 => self.x1 = None,
            CalibrationSlot::X2 => self.x2 = None,
            CalibrationSlot::Y1 => self.y1 = None,
            CalibrationSlot::Y2 => self.y2 = None,
        }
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

    /// True when all four points are set and the Calibration is usable.
    pub fn is_complete(&self) -> bool {
        self.axes().is_ok()
    }

    /// Data value (x, y) of the pixel (`px`, `py`); `Incomplete` until all four points are set.
    pub fn to_value(&self, px: f64, py: f64) -> Result<(f64, f64), CalibrationError> {
        let (x, y) = self.axes()?;
        Ok((x.pixel_to_value(px), y.pixel_to_value(py)))
    }

    /// Pixel position (px, py) of the data value (`x`, `y`); the inverse of [`Self::to_value`].
    /// Refused on a log axis for a value <= 0.
    pub fn to_pixel(&self, x: f64, y: f64) -> Result<(f64, f64), CalibrationError> {
        let (ax, ay) = self.axes()?;
        Ok((ax.value_to_pixel(x)?, ay.value_to_pixel(y)?))
    }

    /// Validate every point and build both axis maps (also catches a hand-edited project file).
    fn axes(&self) -> Result<(Axis, Axis), CalibrationError> {
        let (x1, x2, y1, y2) = match (self.x1, self.x2, self.y1, self.y2) {
            (Some(x1), Some(x2), Some(y1), Some(y2)) => (x1, x2, y1, y2),
            _ => return Err(CalibrationError::Incomplete),
        };
        Ok((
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

    #[test]
    fn hand_edited_bad_calibration_is_not_used() {
        let mut c = calibrated(AxisScale::Linear, AxisScale::Linear);
        c.x2 = c.x1;
        assert!(!c.is_complete());
        assert_eq!(c.to_value(1.0, 1.0), Err(CalibrationError::SamePixel));
    }
}
