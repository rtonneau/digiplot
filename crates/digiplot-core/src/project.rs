//! The Project model: Crop region, Calibration, Datasets of Points, Metadata.
//!
//! Disk I/O lives in `io`. Points are stored as pixels in the full image's space (y down); their data values
//! are computed from the Calibration, and only when it is complete.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::calibration::{Calibration, CalibrationError};
use crate::metadata::Metadata;
use crate::overlay::PALETTE;
use crate::trace::ColourMetric;

/// A rectangle in full-image pixels, limiting the view and the Overlay.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl CropRegion {
    /// A crop rectangle; refused unless finite with positive width and height.
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Result<Self, ProjectError> {
        let finite = [x, y, width, height].iter().all(|n| n.is_finite());
        if !finite || width <= 0.0 || height <= 0.0 {
            return Err(ProjectError::InvalidCrop);
        }
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// True if the pixel lies inside the rectangle (edges included).
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
}

/// A pixel position picked on a curve. Its value is never stored.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub px: f64,
    pub py: f64,
}

/// What a [`ZoneStamp`] does where it lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneMode {
    /// Auto-trace searches only the included pixels, once any is included.
    Include,
    /// Auto-trace never searches these pixels, even where included.
    Exclude,
    /// Clears what earlier stamps did here: neither included nor excluded.
    Erase,
}

impl ZoneMode {
    /// The serialised name, as an agent writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Include => "include",
            Self::Exclude => "exclude",
            Self::Erase => "erase",
        }
    }
}

/// The shape of a [`ZoneStamp`], in full-image pixels (y down).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ZoneShape {
    /// A rectangle: `x`, `y` is its top-left corner.
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    /// A disc around (`cx`, `cy`).
    Circle { cx: f64, cy: f64, radius: f64 },
    /// A brush stroke: the union of discs of `radius` along the polyline through `points` (a
    /// single point is a disc).
    Stroke { points: Vec<Point>, radius: f64 },
}

/// One stamp of a Dataset's Trace zones (ADR 0006): a shape and what it does. Stamps apply in
/// order, a later one replacing an earlier one where they overlap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneStamp {
    pub mode: ZoneMode,
    pub shape: ZoneShape,
}

impl ZoneStamp {
    /// Check the numbers: all finite, a rectangle with a positive width and height, a positive
    /// radius, and at least one point in a stroke.
    pub fn check(&self) -> Result<(), ProjectError> {
        let bad = |what: &str| Err(ProjectError::BadZone(what.to_string()));
        match &self.shape {
            ZoneShape::Rect {
                x,
                y,
                width,
                height,
            } => {
                if ![x, y, width, height].iter().all(|n| n.is_finite()) {
                    return bad("a rectangle needs finite x, y, width and height");
                }
                if *width <= 0.0 || *height <= 0.0 {
                    return bad("a rectangle needs a positive width and height");
                }
            }
            ZoneShape::Circle { cx, cy, radius } => {
                if ![cx, cy, radius].iter().all(|n| n.is_finite()) {
                    return bad("a circle needs a finite cx, cy and radius");
                }
                if *radius <= 0.0 {
                    return bad("a circle needs a positive radius");
                }
            }
            ZoneShape::Stroke { points, radius } => {
                if points.is_empty() {
                    return bad("a stroke needs at least one point");
                }
                if !points.iter().all(|p| p.px.is_finite() && p.py.is_finite()) {
                    return bad("the points of a stroke must be finite numbers");
                }
                if !radius.is_finite() || *radius <= 0.0 {
                    return bad("a stroke needs a positive, finite radius");
                }
            }
        }
        Ok(())
    }
}

/// The picked Points of one curve, under one name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dataset {
    pub name: String,
    pub points: Vec<Point>,
    /// Display colour (RGB). `None` only in a Project read from an older file; opening a Project
    /// fills it in.
    #[serde(default)]
    pub colour: Option<[u8; 3]>,
    /// How Auto-trace compares colours for this Dataset (ADR 0007). `None`, as in a Project saved
    /// before it existed, means CIELAB ΔE.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<ColourMetric>,
    /// Auto-trace tolerance, in the unit of the effective metric. `None` means that metric's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    /// Trace zones (ADR 0006): stamps applied in order, a later one replacing an earlier one
    /// where they overlap. None in a Project saved before they existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<ZoneStamp>,
}

impl Dataset {
    /// The colour metric Auto-trace uses for this Dataset.
    pub fn effective_metric(&self) -> ColourMetric {
        self.metric.unwrap_or_default()
    }

    /// The Auto-trace tolerance for this Dataset, in its effective metric.
    pub fn effective_tolerance(&self) -> f64 {
        self.tolerance
            .unwrap_or_else(|| self.effective_metric().default_tolerance())
    }

    /// The metric and tolerance an Auto-trace uses: an explicit `metric` or `tolerance` first,
    /// else the Dataset's own, else the defaults. A `tolerance` is read in the metric it ends up
    /// with, so when `metric` differs from the Dataset's own and no `tolerance` is given, the
    /// tolerance is that metric's default (the Dataset's was counted in another unit).
    pub fn trace_settings(
        &self,
        metric: Option<ColourMetric>,
        tolerance: Option<f64>,
    ) -> (ColourMetric, f64) {
        let metric = metric.unwrap_or_else(|| self.effective_metric());
        let tolerance = tolerance.unwrap_or_else(|| {
            if metric == self.effective_metric() {
                self.effective_tolerance()
            } else {
                metric.default_tolerance()
            }
        });
        (metric, tolerance)
    }

    /// Data values (x, y) of every Point, in pick order.
    pub fn values(&self, calibration: &Calibration) -> Result<Vec<(f64, f64)>, CalibrationError> {
        self.points
            .iter()
            .map(|p| calibration.to_value(p.px, p.py))
            .collect()
    }
}

/// Why a Project edit was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectError {
    BlankName,
    DuplicateName(String),
    NoSuchDataset(usize),
    NoSuchPoint {
        dataset: usize,
        point: usize,
    },
    InvalidCrop,
    NotFinite,
    /// A trace tolerance that is not a finite number of at least 0.
    BadTolerance(f64),
    /// A Trace zone stamp with unusable numbers.
    BadZone(String),
    Calibration(CalibrationError),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankName => f.write_str("a dataset name must not be blank"),
            Self::DuplicateName(n) => write!(f, "a dataset named `{n}` already exists"),
            Self::NoSuchDataset(i) => write!(f, "no dataset at index {i}"),
            Self::NoSuchPoint { dataset, point } => {
                write!(f, "no point {point} in dataset {dataset}")
            }
            Self::InvalidCrop => {
                f.write_str("the crop region needs finite numbers and a positive width and height")
            }
            Self::NotFinite => f.write_str("pixel positions must be finite numbers"),
            Self::BadTolerance(t) => {
                write!(f, "the tolerance {t} must be a finite number of at least 0")
            }
            Self::BadZone(what) => write!(f, "bad trace zone: {what}"),
            Self::Calibration(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ProjectError {}

impl From<CalibrationError> for ProjectError {
    fn from(e: CalibrationError) -> Self {
        Self::Calibration(e)
    }
}

/// Everything a digitisation holds, apart from the image file itself.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    /// Fixed name of the image copy inside the Project folder (`image.png` or `image.jpg`);
    /// empty for a Project not yet created on disk.
    #[serde(default)]
    pub image_file: String,
    /// Pixel size of the image.
    #[serde(default)]
    pub image_width: u32,
    #[serde(default)]
    pub image_height: u32,
    #[serde(default)]
    pub crop: Option<CropRegion>,
    #[serde(default)]
    pub calibration: Calibration,
    #[serde(default)]
    pub datasets: Vec<Dataset>,
    #[serde(default)]
    pub metadata: Metadata,
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Set or clear the Crop region.
    pub fn set_crop(&mut self, crop: Option<CropRegion>) -> Result<(), ProjectError> {
        if let Some(c) = crop {
            CropRegion::new(c.x, c.y, c.width, c.height)?;
        }
        self.crop = crop;
        Ok(())
    }

    /// Add an empty Dataset; returns its index. The name is trimmed, non-blank and unique.
    pub fn add_dataset(&mut self, name: &str) -> Result<usize, ProjectError> {
        self.add_dataset_with_image_colours(name, &[])
    }

    /// Like [`Project::add_dataset`], but the starting colour is the first of `image_colours`
    /// no other Dataset uses (see [`crate::colours::starting_colour`]).
    pub fn add_dataset_with_image_colours(
        &mut self,
        name: &str,
        image_colours: &[[u8; 3]],
    ) -> Result<usize, ProjectError> {
        let name = self.check_name(name, None)?;
        let colour = crate::colours::starting_colour(self, image_colours);
        self.datasets.push(Dataset {
            name,
            points: Vec::new(),
            colour: Some(colour),
            metric: None,
            tolerance: None,
            zones: Vec::new(),
        });
        Ok(self.datasets.len() - 1)
    }

    /// The first palette colour no Dataset uses; the palette cycled by Dataset count when all
    /// are in use.
    pub(crate) fn next_colour(&self) -> [u8; 3] {
        PALETTE
            .iter()
            .find(|c| !self.datasets.iter().any(|d| d.colour == Some(**c)))
            .copied()
            .unwrap_or(PALETTE[self.datasets.len() % PALETTE.len()])
    }

    /// Give every Dataset without a colour `PALETTE[index % 8]` (Projects from before colours).
    pub fn fill_missing_colours(&mut self) {
        for (i, d) in self.datasets.iter_mut().enumerate() {
            d.colour.get_or_insert(PALETTE[i % PALETTE.len()]);
        }
    }

    /// Display colour of the Dataset at `index`: its own, else the palette colour of its index.
    pub fn colour_of(&self, index: usize) -> [u8; 3] {
        self.datasets
            .get(index)
            .and_then(|d| d.colour)
            .unwrap_or(PALETTE[index % PALETTE.len()])
    }

    /// Set the display colour of a Dataset.
    pub fn set_dataset_colour(
        &mut self,
        index: usize,
        colour: [u8; 3],
    ) -> Result<(), ProjectError> {
        self.dataset_mut(index)?.colour = Some(colour);
        Ok(())
    }

    /// Store a Dataset's Auto-trace metric and tolerance. Changing the metric resets the
    /// tolerance to the new metric's default unless `tolerance` is given; with the metric
    /// unchanged, a missing `tolerance` keeps the current one. Both are then stored explicitly.
    /// A tolerance must be a finite number of at least 0.
    pub fn set_trace_settings(
        &mut self,
        index: usize,
        metric: Option<ColourMetric>,
        tolerance: Option<f64>,
    ) -> Result<(ColourMetric, f64), ProjectError> {
        if let Some(t) = tolerance
            && (!t.is_finite() || t < 0.0)
        {
            return Err(ProjectError::BadTolerance(t));
        }
        let d = self.dataset_mut(index)?;
        let (metric, tolerance) = d.trace_settings(metric, tolerance);
        d.metric = Some(metric);
        d.tolerance = Some(tolerance);
        Ok((metric, tolerance))
    }

    /// Append a Trace zone stamp to a Dataset; returns the number of stamps it now has.
    pub fn add_zone(&mut self, index: usize, stamp: ZoneStamp) -> Result<usize, ProjectError> {
        stamp.check()?;
        let d = self.dataset_mut(index)?;
        d.zones.push(stamp);
        Ok(d.zones.len())
    }

    /// Remove all Trace zone stamps of a Dataset; returns how many there were.
    pub fn clear_zones(&mut self, index: usize) -> Result<usize, ProjectError> {
        Ok(std::mem::take(&mut self.dataset_mut(index)?.zones).len())
    }

    pub fn rename_dataset(&mut self, index: usize, name: &str) -> Result<(), ProjectError> {
        self.dataset(index)?;
        let name = self.check_name(name, Some(index))?;
        self.datasets[index].name = name;
        Ok(())
    }

    pub fn remove_dataset(&mut self, index: usize) -> Result<Dataset, ProjectError> {
        self.dataset(index)?;
        Ok(self.datasets.remove(index))
    }

    pub fn dataset(&self, index: usize) -> Result<&Dataset, ProjectError> {
        self.datasets
            .get(index)
            .ok_or(ProjectError::NoSuchDataset(index))
    }

    /// Append a Point at a pixel position; returns its index in the Dataset.
    pub fn add_point(&mut self, dataset: usize, px: f64, py: f64) -> Result<usize, ProjectError> {
        check_pixel(px, py)?;
        let d = self.dataset_mut(dataset)?;
        d.points.push(Point { px, py });
        Ok(d.points.len() - 1)
    }

    pub fn move_point(
        &mut self,
        dataset: usize,
        point: usize,
        px: f64,
        py: f64,
    ) -> Result<(), ProjectError> {
        check_pixel(px, py)?;
        *self.point_mut(dataset, point)? = Point { px, py };
        Ok(())
    }

    pub fn remove_point(&mut self, dataset: usize, point: usize) -> Result<Point, ProjectError> {
        self.point_mut(dataset, point)?;
        Ok(self.datasets[dataset].points.remove(point))
    }

    /// Data value (x, y) of one Point; `Calibration(Incomplete)` until the Calibration is complete.
    pub fn point_value(&self, dataset: usize, point: usize) -> Result<(f64, f64), ProjectError> {
        let p = self
            .dataset(dataset)?
            .points
            .get(point)
            .ok_or(ProjectError::NoSuchPoint { dataset, point })?;
        Ok(self.calibration.to_value(p.px, p.py)?)
    }

    /// Data values of every Point of a Dataset, in pick order.
    pub fn dataset_values(&self, dataset: usize) -> Result<Vec<(f64, f64)>, ProjectError> {
        Ok(self.dataset(dataset)?.values(&self.calibration)?)
    }

    fn dataset_mut(&mut self, index: usize) -> Result<&mut Dataset, ProjectError> {
        self.datasets
            .get_mut(index)
            .ok_or(ProjectError::NoSuchDataset(index))
    }

    fn point_mut(&mut self, dataset: usize, point: usize) -> Result<&mut Point, ProjectError> {
        self.dataset_mut(dataset)?
            .points
            .get_mut(point)
            .ok_or(ProjectError::NoSuchPoint { dataset, point })
    }

    /// Trimmed name, checked against the other Datasets (all but `except`).
    fn check_name(&self, name: &str, except: Option<usize>) -> Result<String, ProjectError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ProjectError::BlankName);
        }
        let taken = self
            .datasets
            .iter()
            .enumerate()
            .any(|(i, d)| Some(i) != except && d.name == name);
        if taken {
            return Err(ProjectError::DuplicateName(name.to_string()));
        }
        Ok(name.to_string())
    }
}

fn check_pixel(px: f64, py: f64) -> Result<(), ProjectError> {
    if px.is_finite() && py.is_finite() {
        Ok(())
    } else {
        Err(ProjectError::NotFinite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::{AxisScale, CalibrationPoint, CalibrationSlot::*};

    fn cp(px: f64, py: f64, value: f64) -> CalibrationPoint {
        CalibrationPoint { px, py, value }
    }

    fn calibrate(p: &mut Project) {
        let c = &mut p.calibration;
        c.set_point(X1, cp(100.0, 400.0, 0.0)).unwrap();
        c.set_point(X2, cp(300.0, 400.0, 10.0)).unwrap();
        c.set_point(Y1, cp(100.0, 400.0, 0.0)).unwrap();
        c.set_point(Y2, cp(100.0, 200.0, 100.0)).unwrap();
    }

    #[test]
    fn trace_settings_default_to_delta_e_10_and_resolve_per_metric() {
        let mut p = Project::new("fig");
        let a = p.add_dataset("OH").unwrap();
        let d = p.dataset(a).unwrap();
        assert_eq!(d.metric, None);
        assert_eq!(d.trace_settings(None, None), (ColourMetric::DeltaE, 10.0));
        assert_eq!(
            d.trace_settings(Some(ColourMetric::Rgb), None),
            (ColourMetric::Rgb, 60.0)
        );
        assert_eq!(
            d.trace_settings(None, Some(7.0)),
            (ColourMetric::DeltaE, 7.0)
        );

        p.set_trace_settings(a, None, Some(14.0)).unwrap();
        let d = p.dataset(a).unwrap();
        assert_eq!(
            (d.metric, d.tolerance),
            (Some(ColourMetric::DeltaE), Some(14.0))
        );
        // An explicit metric of the Dataset's own keeps its tolerance; another one does not.
        assert_eq!(
            d.trace_settings(Some(ColourMetric::DeltaE), None),
            (ColourMetric::DeltaE, 14.0)
        );
        assert_eq!(
            d.trace_settings(Some(ColourMetric::Rgb), None),
            (ColourMetric::Rgb, 60.0)
        );
        assert_eq!(
            d.trace_settings(Some(ColourMetric::Rgb), Some(80.0)),
            (ColourMetric::Rgb, 80.0)
        );

        // Switching the stored metric resets the tolerance to the new default.
        assert_eq!(
            p.set_trace_settings(a, Some(ColourMetric::Rgb), None)
                .unwrap(),
            (ColourMetric::Rgb, 60.0)
        );
        assert_eq!(p.dataset(a).unwrap().effective_tolerance(), 60.0);
        p.set_trace_settings(a, Some(ColourMetric::Rgb), Some(75.0))
            .unwrap();
        // The same metric again keeps the tolerance.
        p.set_trace_settings(a, Some(ColourMetric::Rgb), None)
            .unwrap();
        assert_eq!(p.dataset(a).unwrap().effective_tolerance(), 75.0);
        p.set_trace_settings(a, Some(ColourMetric::DeltaE), None)
            .unwrap();
        assert_eq!(p.dataset(a).unwrap().effective_tolerance(), 10.0);

        for bad in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                p.set_trace_settings(a, None, Some(bad)),
                Err(ProjectError::BadTolerance(_))
            ));
        }
        assert_eq!(p.dataset(a).unwrap().effective_tolerance(), 10.0);
        assert_eq!(
            p.set_trace_settings(5, None, Some(1.0)),
            Err(ProjectError::NoSuchDataset(5))
        );
    }

    #[test]
    fn a_dataset_saved_without_a_metric_reads_as_delta_e_and_stores_nothing_new() {
        let old = r#"{"name": "OH", "points": [{"px": 1.0, "py": 2.0}], "colour": [1, 2, 3]}"#;
        let d: Dataset = serde_json::from_str(old).unwrap();
        assert_eq!((d.metric, d.tolerance), (None, None));
        assert_eq!(d.effective_metric(), ColourMetric::DeltaE);
        assert_eq!(d.effective_tolerance(), 10.0);
        // Nothing is written for the unset fields, so an old Project reads back byte for byte.
        let text = serde_json::to_string(&d).unwrap();
        assert!(
            !text.contains("metric") && !text.contains("tolerance"),
            "{text}"
        );

        let mut set = d.clone();
        set.metric = Some(ColourMetric::Rgb);
        set.tolerance = Some(55.0);
        let text = serde_json::to_string(&set).unwrap();
        assert!(text.contains(r#""metric":"rgb""#) && text.contains(r#""tolerance":55.0"#));
        assert_eq!(serde_json::from_str::<Dataset>(&text).unwrap(), set);
    }

    fn rect_stamp(mode: ZoneMode) -> ZoneStamp {
        ZoneStamp {
            mode,
            shape: ZoneShape::Rect {
                x: 10.0,
                y: 20.0,
                width: 30.0,
                height: 40.0,
            },
        }
    }

    #[test]
    fn a_dataset_saved_without_zones_has_none_and_stores_none() {
        let old = r#"{"name": "OH", "points": [], "colour": [1, 2, 3], "metric": "rgb"}"#;
        let d: Dataset = serde_json::from_str(old).unwrap();
        assert!(d.zones.is_empty());
        assert!(!serde_json::to_string(&d).unwrap().contains("zones"));

        // A whole Project from before zones loads too, and its Datasets stay as they were.
        let project = r#"{"name": "fig", "datasets": [{"name": "OH", "points": []}]}"#;
        let p: Project = serde_json::from_str(project).unwrap();
        assert!(p.datasets[0].zones.is_empty());
    }

    #[test]
    fn zone_stamps_round_trip_in_order_with_their_documented_json() {
        let mut p = Project::new("fig");
        let a = p.add_dataset("OH").unwrap();
        let stamps = [
            rect_stamp(ZoneMode::Include),
            ZoneStamp {
                mode: ZoneMode::Exclude,
                shape: ZoneShape::Circle {
                    cx: 5.0,
                    cy: 6.0,
                    radius: 7.0,
                },
            },
            ZoneStamp {
                mode: ZoneMode::Erase,
                shape: ZoneShape::Stroke {
                    points: vec![Point { px: 1.0, py: 2.0 }, Point { px: 3.0, py: 4.0 }],
                    radius: 2.5,
                },
            },
        ];
        for (i, s) in stamps.iter().enumerate() {
            assert_eq!(p.add_zone(a, s.clone()).unwrap(), i + 1);
        }
        let json = serde_json::to_value(&p.datasets[0]).unwrap();
        assert_eq!(
            json["zones"],
            serde_json::json!([
                {"mode": "include",
                 "shape": {"kind": "rect", "x": 10.0, "y": 20.0, "width": 30.0, "height": 40.0}},
                {"mode": "exclude", "shape": {"kind": "circle", "cx": 5.0, "cy": 6.0, "radius": 7.0}},
                {"mode": "erase",
                 "shape": {"kind": "stroke", "radius": 2.5,
                           "points": [{"px": 1.0, "py": 2.0}, {"px": 3.0, "py": 4.0}]}}
            ])
        );
        let back: Dataset = serde_json::from_value(json).unwrap();
        assert_eq!(back.zones, stamps);
        // Whole numbers written without a decimal point (as an agent writes them) read as well.
        let text =
            r#"{"mode": "include", "shape": {"kind": "circle", "cx": 5, "cy": 6, "radius": 7}}"#;
        assert!(serde_json::from_str::<ZoneStamp>(text).is_ok());

        assert_eq!(p.clear_zones(a).unwrap(), 3);
        assert!(p.datasets[0].zones.is_empty());
        assert_eq!(p.clear_zones(a).unwrap(), 0);
        assert_eq!(p.clear_zones(4), Err(ProjectError::NoSuchDataset(4)));
        assert_eq!(
            p.add_zone(4, rect_stamp(ZoneMode::Include)),
            Err(ProjectError::NoSuchDataset(4))
        );
    }

    #[test]
    fn unusable_zone_numbers_are_refused() {
        let mut p = Project::new("fig");
        let a = p.add_dataset("OH").unwrap();
        let rect = |x: f64, width: f64| ZoneShape::Rect {
            x,
            y: 0.0,
            width,
            height: 5.0,
        };
        let circle = |radius: f64| ZoneShape::Circle {
            cx: 0.0,
            cy: 0.0,
            radius,
        };
        let stroke = |points: Vec<Point>, radius: f64| ZoneShape::Stroke { points, radius };
        let at = Point { px: 1.0, py: 1.0 };
        let nan = Point {
            px: f64::NAN,
            py: 1.0,
        };
        for shape in [
            rect(f64::NAN, 5.0),
            rect(0.0, 0.0),
            rect(0.0, -3.0),
            circle(0.0),
            circle(-1.0),
            circle(f64::INFINITY),
            stroke(vec![], 2.0),
            stroke(vec![nan], 2.0),
            stroke(vec![at], 0.0),
            stroke(vec![at], f64::NAN),
        ] {
            let stamp = ZoneStamp {
                mode: ZoneMode::Include,
                shape,
            };
            assert!(
                matches!(p.add_zone(a, stamp.clone()), Err(ProjectError::BadZone(_))),
                "{stamp:?}"
            );
        }
        assert!(p.datasets[0].zones.is_empty());
        // A one-point stroke is a disc, and is fine.
        let stamp = ZoneStamp {
            mode: ZoneMode::Erase,
            shape: stroke(vec![at], 2.0),
        };
        assert!(p.add_zone(a, stamp).is_ok());
    }

    #[test]
    fn dataset_names_are_unique_and_non_blank() {
        let mut p = Project::new("fig");
        assert_eq!(p.add_dataset("OH").unwrap(), 0);
        assert_eq!(p.add_dataset("  H2O2 ").unwrap(), 1);
        assert_eq!(p.datasets[1].name, "H2O2");
        assert_eq!(p.add_dataset(""), Err(ProjectError::BlankName));
        assert_eq!(p.add_dataset("   \t"), Err(ProjectError::BlankName));
        assert_eq!(
            p.add_dataset("OH"),
            Err(ProjectError::DuplicateName("OH".into()))
        );
        assert_eq!(
            p.add_dataset(" OH "),
            Err(ProjectError::DuplicateName("OH".into()))
        );
        // Case differs: a different name.
        p.add_dataset("oh").unwrap();
        assert_eq!(p.datasets.len(), 3);
    }

    #[test]
    fn new_datasets_take_unused_palette_colours_then_cycle() {
        let mut p = Project::new("fig");
        for i in 0..9 {
            p.add_dataset(&format!("d{i}")).unwrap();
        }
        for (d, c) in p.datasets.iter().zip(PALETTE) {
            assert_eq!(d.colour, Some(c));
        }
        assert_eq!(p.datasets[8].colour, Some(PALETTE[0]));
        // Dataset 8 still holds PALETTE[0], so every palette colour is in use: cycle by count.
        p.set_dataset_colour(0, [1, 2, 3]).unwrap();
        p.add_dataset("x").unwrap();
        assert_eq!(p.datasets[9].colour, Some(PALETTE[1]));
        // A colour nobody holds any more is the first unused one.
        p.set_dataset_colour(8, [4, 5, 6]).unwrap();
        p.add_dataset("y").unwrap();
        assert_eq!(p.datasets[10].colour, Some(PALETTE[0]));
    }

    #[test]
    fn set_colour_is_refused_out_of_range_and_undoable() {
        use crate::history::History;
        let mut h = History::new(Project::new("fig"));
        h.edit(|p| p.add_dataset("A")).unwrap();
        assert_eq!(
            h.edit(|p| p.set_dataset_colour(3, [1, 2, 3])),
            Err(ProjectError::NoSuchDataset(3))
        );
        h.edit(|p| p.set_dataset_colour(0, [9, 8, 7])).unwrap();
        assert_eq!(h.project().datasets[0].colour, Some([9, 8, 7]));
        assert!(h.undo());
        assert_eq!(h.project().datasets[0].colour, Some(PALETTE[0]));
    }

    #[test]
    fn deleting_a_dataset_keeps_the_other_colours() {
        let mut p = Project::new("fig");
        for n in ["A", "B", "C"] {
            p.add_dataset(n).unwrap();
        }
        p.remove_dataset(0).unwrap();
        assert_eq!(p.datasets[0].colour, Some(PALETTE[1]));
        assert_eq!(p.datasets[1].colour, Some(PALETTE[2]));
        // The freed colour goes to the next new Dataset.
        p.add_dataset("D").unwrap();
        assert_eq!(p.datasets[2].colour, Some(PALETTE[0]));
    }

    #[test]
    fn missing_colours_are_filled_by_index() {
        let mut p: Project = serde_json::from_str(
            r#"{"name":"x","datasets":[{"name":"a","points":[]},{"name":"b","points":[],"colour":[5,6,7]},{"name":"c","points":[]}]}"#,
        )
        .unwrap();
        assert_eq!(p.datasets[0].colour, None);
        p.fill_missing_colours();
        assert_eq!(p.datasets[0].colour, Some(PALETTE[0]));
        assert_eq!(p.datasets[1].colour, Some([5, 6, 7]));
        assert_eq!(p.datasets[2].colour, Some(PALETTE[2]));
    }

    #[test]
    fn rename_keeps_the_rules() {
        let mut p = Project::new("fig");
        p.add_dataset("A").unwrap();
        p.add_dataset("B").unwrap();
        assert_eq!(
            p.rename_dataset(1, "A"),
            Err(ProjectError::DuplicateName("A".into()))
        );
        assert_eq!(p.rename_dataset(1, " "), Err(ProjectError::BlankName));
        p.rename_dataset(1, "B").unwrap(); // own name is fine
        p.rename_dataset(1, "C").unwrap();
        assert_eq!(p.datasets[1].name, "C");
        assert_eq!(
            p.rename_dataset(5, "D"),
            Err(ProjectError::NoSuchDataset(5))
        );
        assert_eq!(p.remove_dataset(0).unwrap().name, "A");
        assert_eq!(p.datasets.len(), 1);
    }

    #[test]
    fn points_are_pixels_and_values_need_a_complete_calibration() {
        let mut p = Project::new("fig");
        let d = p.add_dataset("OH").unwrap();
        let i = p.add_point(d, 200.0, 300.0).unwrap();
        assert_eq!(
            p.datasets[d].points[i],
            Point {
                px: 200.0,
                py: 300.0
            }
        );
        assert_eq!(
            p.point_value(d, i),
            Err(ProjectError::Calibration(CalibrationError::Incomplete))
        );
        assert!(p.dataset_values(d).is_err());
        calibrate(&mut p);
        assert_eq!(p.point_value(d, i), Ok((5.0, 50.0)));
        // Stored data is still pixels.
        assert_eq!(
            p.datasets[d].points[i],
            Point {
                px: 200.0,
                py: 300.0
            }
        );
        p.add_point(d, 300.0, 200.0).unwrap();
        assert_eq!(p.dataset_values(d), Ok(vec![(5.0, 50.0), (10.0, 100.0)]));
    }

    #[test]
    fn values_follow_a_recalibration() {
        let mut p = Project::new("fig");
        let d = p.add_dataset("OH").unwrap();
        p.add_point(d, 200.0, 300.0).unwrap();
        calibrate(&mut p);
        p.calibration.set_x_scale(AxisScale::Linear).unwrap();
        p.calibration.set_point(X2, cp(300.0, 400.0, 20.0)).unwrap();
        assert_eq!(p.point_value(d, 0), Ok((10.0, 50.0)));
    }

    #[test]
    fn move_and_remove_points() {
        let mut p = Project::new("fig");
        let d = p.add_dataset("OH").unwrap();
        p.add_point(d, 1.0, 2.0).unwrap();
        p.add_point(d, 3.0, 4.0).unwrap();
        p.move_point(d, 0, 9.0, 8.0).unwrap();
        assert_eq!(p.datasets[d].points[0], Point { px: 9.0, py: 8.0 });
        assert_eq!(
            p.move_point(d, 5, 0.0, 0.0),
            Err(ProjectError::NoSuchPoint {
                dataset: d,
                point: 5
            })
        );
        assert_eq!(
            p.move_point(d, 0, f64::NAN, 0.0),
            Err(ProjectError::NotFinite)
        );
        assert_eq!(p.remove_point(d, 0).unwrap(), Point { px: 9.0, py: 8.0 });
        assert_eq!(p.datasets[d].points.len(), 1);
        assert_eq!(
            p.add_point(3, 0.0, 0.0),
            Err(ProjectError::NoSuchDataset(3))
        );
        assert_eq!(
            p.add_point(d, f64::INFINITY, 0.0),
            Err(ProjectError::NotFinite)
        );
    }

    #[test]
    fn crop_region_is_a_full_image_rectangle() {
        let mut p = Project::new("fig");
        let c = CropRegion::new(10.0, 20.0, 300.0, 200.0).unwrap();
        p.set_crop(Some(c)).unwrap();
        assert_eq!(p.crop, Some(c));
        assert!(c.contains(10.0, 20.0) && c.contains(310.0, 220.0) && !c.contains(9.0, 30.0));
        assert_eq!(
            CropRegion::new(0.0, 0.0, 0.0, 5.0),
            Err(ProjectError::InvalidCrop)
        );
        assert_eq!(
            CropRegion::new(0.0, 0.0, 5.0, -1.0),
            Err(ProjectError::InvalidCrop)
        );
        assert_eq!(
            CropRegion::new(f64::NAN, 0.0, 5.0, 1.0),
            Err(ProjectError::InvalidCrop)
        );
        let bad = CropRegion {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 1.0,
        };
        assert_eq!(p.set_crop(Some(bad)), Err(ProjectError::InvalidCrop));
        assert_eq!(p.crop, Some(c));
        p.set_crop(None).unwrap();
        assert_eq!(p.crop, None);
    }

    #[test]
    fn project_serde_round_trip() {
        let mut p = Project::new("fig");
        calibrate(&mut p);
        p.calibration.set_y_scale(AxisScale::Linear).unwrap();
        let d = p.add_dataset("OH").unwrap();
        p.add_point(d, 150.5, 250.25).unwrap();
        p.set_crop(Some(CropRegion::new(1.0, 2.0, 3.0, 4.0).unwrap()))
            .unwrap();
        p.metadata.figure = Some("Fig. 35".into());
        let json = serde_json::to_string_pretty(&p).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p);
        // Only the name is required.
        let min: Project = serde_json::from_str(r#"{"name":"x"}"#).unwrap();
        assert_eq!(min, Project::new("x"));
    }
}
