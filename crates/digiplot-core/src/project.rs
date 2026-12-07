//! The Project model: Crop region, Calibration, Datasets of Points, Metadata.
//!
//! Disk I/O lives in `io`. Points are stored as pixels in the full image's space (y down); their data values
//! are computed from the Calibration, and only when it is complete.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::calibration::{Calibration, CalibrationError};
use crate::metadata::Metadata;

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

/// The picked Points of one curve, under one name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dataset {
    pub name: String,
    pub points: Vec<Point>,
}

impl Dataset {
    /// Data values (x, y) of every Point, in pick order.
    pub fn values(&self, calibration: &Calibration) -> Result<Vec<(f64, f64)>, CalibrationError> {
        self.points
            .iter()
            .map(|p| calibration.to_value(p.px, p.py))
            .collect()
    }
}

/// Why a Project edit was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectError {
    BlankName,
    DuplicateName(String),
    NoSuchDataset(usize),
    NoSuchPoint { dataset: usize, point: usize },
    InvalidCrop,
    NotFinite,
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
        let name = self.check_name(name, None)?;
        self.datasets.push(Dataset {
            name,
            points: Vec::new(),
        });
        Ok(self.datasets.len() - 1)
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
